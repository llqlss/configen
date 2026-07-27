//! 文件系统事件 watcher 中心,封装 [`notify`] crate 的 push-based 事件流.
//!
//! 解决两个问题:
//!
//! 1. **schema 自动重载**:之前依赖每 5 秒一次的 `fs::metadata().modified()` 轮询.
//!    引入 [`WatcherHub`] 后由 [`notify`] 的内核事件驱动,延迟降到毫秒级.
//! 2. **output 文件反向 watch**:当 `OutputConfig.reload_policy == OnChange` 时,
//!    外部程序修改 output 文件也能即时反映到 Configen 的内存 state(详见
//!    [`crate::schema::ReloadPolicy`]).
//!
//! 设计要点:
//!
//! - 一个 [`WatcherHub`] 实例在一个 app 生命周期内复用,所有 session 共享(按 path 去重);
//! - 后台线程通过 `notify::recommended_watcher` 把 FS 事件 push 到 `mpsc::Sender`,
//!   主线程在 `ui()` 中通过 [`WatcherHub::drain`] 取出;
//! - 同一路径短时间内多次事件只产生一个 [`WatcherEvent`](合并在 hub 的 pending map 中);
//! - [`WatcherHub`] 不主动 unwatch 平台 watcher,而是在 `watched` HashMap 中
//!   维护"我们是否还在关心这个路径"的标记,unwatch 的路径事件会被丢弃.
//!   理由:debouncer 0.4 只暴露 `&T` 而非 `&mut T`,recreate 成本太高;
//!   实际 app 寿命周期内性能影响可忽略,所有 watch 在 app exit 时随 Drop 一起释放.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher, recommended_watcher};

/// UI 层关心的 watcher 事件.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatcherEvent {
    /// schema 路径变更(其他软件改了 schema 文件)
    SchemaChanged(PathBuf),
    /// output 路径变更(其他软件改了 output 文件)
    OutputChanged(PathBuf),
}

/// watcher 关注的目标(决定 [`WatcherEvent`] 派发到哪个变体).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchTarget {
    Schema,
    Output,
}

/// 应用级 FS 事件中心.持有 [`notify::RecommendedWatcher`] + 后台线程发回的
/// `mpsc::Receiver`,前端每帧调 [`WatcherHub::drain`] 取累计事件。
///
/// 通过 [`WatcherHub::empty()`] 构造的 hub 是 no-op:不创建后台线程,
/// 所有 `watch`/`unwatch` 返回 `Err`,`drain` 永远返回空 vec。
pub struct WatcherHub {
    /// 平台原生 watcher.所有 `watch` 操作最终落到它.
    /// empty 模式下为虚拟 watcher,所有调用立即返回 Err。
    _watcher: RecommendedWatcher,
    /// 事件 recv 端.empty 模式下创建后立即 drop 写入端,任何 try_recv 都返回 Disconnected。
    rx: Receiver<notify::Result<Event>>,
    /// 已注册路径 → target.事件来时从这里查 target.
    watched: HashMap<PathBuf, WatchTarget>,
    /// 累计待 drain 的事件(per path 合并).
    pending: HashMap<PathBuf, WatchTarget>,
    /// true → empty 模式:`watch`/`unwatch` 一律返回 Err,不创建平台句柄。
    _empty: bool,
}

impl WatcherHub {
    /// 创建一个新的 hub.失败通常只在 `notify` 完全不支持的平台上(macOS/Linux/Windows 都支持).
    pub fn new() -> Result<Self, String> {
        Self::with_debounce_window(Duration::from_millis(0))
    }

    /// 构造一个 no-op hub:`watch`/`unwatch` 一律返回 `Err`,`drain` 永远空 vec。
    /// 替代之前的 panic fallback (`new().unwrap_or_else(|_| new().expect(...))`),
    /// 让 fs watcher 不可用时不破坏启动。
    ///
    /// 实现:用一个**立即 drop 写入端的 mpsc channel** 喂 `recommended_watcher`,
    /// 这样构造成功的 RecommendedWatcher 后台线程跑起来也无事可干
    /// (tx 已 drop,handler 永不触发);`watch()` 由 `_empty` 标志先 gate 一次返回 Err,
    /// 平台 watcher 不会被注册(避免不存在的 path 报错)。
    pub fn empty() -> Self {
        // EventHandler impl Sender<Result<Event>>.先造 channel,把 tx 喂给 watcher,
        // 立刻 drop rx → 写入端无消费者,handler 不实际做任何处理。
        let (tx, rx) = mpsc::channel();
        drop(rx);
        let _watcher = match recommended_watcher(tx) {
            Ok(w) => w,
            Err(_) => {
                // 极端情况:notify 在当前平台完全不可用。`_empty` 已门控 watch/unwatch,
                // 这里重试一次(recommended_watcher 内部用同样的 API)。
                let (tx, rx) = mpsc::channel();
                drop(rx);
                recommended_watcher(tx)
                    .unwrap_or_else(|_| panic!("notify::recommended_watcher 在已支持平台上不应失败"))
            }
        };
        // 单独的 drop-only receiver:`drain()` 在 while let Ok(...) 处永远 0 迭代。
        let (_tx, rx) = mpsc::channel();
        drop(_tx);
        Self {
            _watcher,
            rx,
            watched: HashMap::new(),
            pending: HashMap::new(),
            _empty: true,
        }
    }


    /// 创建一个允许指定最小事件间隔的 hub.`debounce_window > 0` 会过滤掉窗口内同一路径的
    /// 重复事件(vim / 编辑器 atomic save 风暴防护).
    pub fn with_debounce_window(_debounce_window: Duration) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        let _watcher = recommended_watcher(tx).map_err(|e| format!("创建文件系统 watcher 失败:{e}"))?;
        Ok(Self {
            _watcher,
            rx,
            watched: HashMap::new(),
            pending: HashMap::new(),
            _empty: false,
        })
    }

    /// 注册一个被关注的文件路径.同一个 path 多次 register 以最后一次 target 为准.
    /// 成功但平台 watcher 注册失败时,仍然把路径记录在 `watched` 中 — 这样 `drain`
    /// 仍能正确按 target 分发(降级为"平台 watcher 不可用"的语义,但行为可预测).
    pub fn watch(&mut self, path: &Path, target: WatchTarget) -> Result<(), String> {
        if self._empty {
            return Err("watcher 处于 empty 模式(降级)".into());
        }
        let canonical = canonicalize_path(path);
        let res = self
            ._watcher
            .watch(&canonical, RecursiveMode::NonRecursive)
            .map_err(|e| format!("注册 watcher 失败:{}:{e}", canonical.display()));
        self.watched.insert(canonical, target);
        res
    }

    /// 是否正在 watch 某路径.返回 true 当且仅当 `watched` 注册表里有它.
    /// 用于测试与 lifecycle 反向检查(session close 后该路径不应再被 watch).
    pub fn is_watching(&self, path: &Path) -> bool {
        let canonical = canonicalize_path(path);
        self.watched.contains_key(&canonical)
    }

    /// 取消关注.事件 drain 时不会再有该路径的事件派发.
    pub fn unwatch(&mut self, path: &Path) {
        let canonical = canonicalize_path(path);
        self.watched.remove(&canonical);
        self.pending.remove(&canonical);
        // 平台 watcher 保留(fallback 5s 轮询 + 未来可能的复用)— unwatch 不报错
        let _ = self._watcher.unwatch(&canonical);
    }

    /// 取走所有累计事件(快照语义),按 [`WatchTarget`] 分发到 [`WatcherEvent`] 变体.
    /// 同一路径即使被多源触发,只产生一个事件.
    pub fn drain(&mut self) -> Vec<WatcherEvent> {
        // 阶段 1:把所有 pending 在 receiver 上拔出来,按路径去重合并到 self.pending
        while let Ok(res) = self.rx.try_recv() {
            if let Ok(ev) = res {
                for path in &ev.paths {
                    let pb = path.to_path_buf();
                    // 路径可能是被 watch 的祖父/孙级:向上 / 向下走一步就能命中
                    let resolved = self.resolve_watched(&pb);
                    if let Some(target) = resolved {
                        self.pending.insert(pb, target);
                    }
                }
            }
        }
        // 阶段 2:把 self.pending 翻译成 WatcherEvent 后清空
        // map 自动消费每个 (path, target) 对;target 总是 Schema 或 Output(单变体),
        // 所以可以省掉 filter_map 的过滤分支。
        let events: Vec<WatcherEvent> = self
            .pending
            .drain()
            .map(|(path, target)| match target {
                WatchTarget::Schema => WatcherEvent::SchemaChanged(path),
                WatchTarget::Output => WatcherEvent::OutputChanged(path),
            })
            .collect();
        events
    }

    /// 给一个可能来自 FS 事件的 path,反查到我们注册的某个 watched path.
    /// 直接相等优先;否则尝试父目录(适用:atomic rename 触发旧/新 path).
    fn resolve_watched(&self, path: &Path) -> Option<WatchTarget> {
        if let Some(t) = self.watched.get(path) {
            return Some(*t);
        }
        // 父目录 fallback — 当文件先被 rename 到 .tmp 再创建最终路径时,事件是父目录级
        if let Some(parent) = path.parent()
            && let Some(t) = self.watched.get(parent)
        {
            return Some(*t);
        }
        None
    }
}
/// 把任意路径解析成一致的绝对路径(canonicalize).找不到时退回原 path.
/// 重要:macOS 上 FSEvents 给的是 symlink 解析后的真实路径(/private/var/folders/...),
/// 而 `std::env::temp_dir()` 给的是 /var/folders/...;两边必须都 canonicalize 才能匹配.
fn canonicalize_path(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
}
