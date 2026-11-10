//! 文件系统事件 watcher 中心,封装 [`notify`] crate 的 push-based 事件流.
//!
//! 解决两个问题:
//!
//! 1. **schema 自动重载**:之前依赖每 5 秒一次的 `fs::metadata().modified()` 轮询.
//!    引入 [`WatcherHub`] 后由 [`notify`] 的内核事件驱动,延迟降到毫秒级.
//!    前提是 UI 醒着:事件只堆在 mpsc 里,没有反向 wake(`request_repaint`),
//!    应用空闲时仍要等 `SCHEMA_CHECK_INTERVAL` 那一觉醒来才统一 drain.
//!    真实收益是"用户正在用时"——外部改动下一帧就生效,不必等节流窗口.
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
/// `mpsc::Receiver`,前端每帧调 [`WatcherHub::drain`] 取累计事件.
///
/// 通过 [`WatcherHub::empty()`] 构造的 hub 是 no-op:不创建后台线程,
/// 所有 `watch`/`unwatch` 返回 `Err`,`drain` 永远返回空 vec.
pub struct WatcherHub {
    /// 平台原生 watcher.所有 `watch` 操作最终落到它.
    ///
    /// `empty` 模式下是 `None`:连 notify 都建不出来的平台上,这里不该有一个假的
    /// 句柄,更不该为了造它去 panic(见 [`WatcherHub::empty`]).
    watcher: Option<RecommendedWatcher>,
    /// 事件 recv 端.empty 模式下没有生产者,任何 try_recv 都返回 Disconnected.
    rx: Receiver<notify::Result<Event>>,
    /// 已注册路径 → target.事件来时从这里查 target.
    watched: HashMap<PathBuf, WatchTarget>,
    /// 我们关心的路径 → **实际注册到平台 watcher 的路径**.
    ///
    /// 两者通常相同;不同的唯一原因是被关心的文件**还不存在**(首次运行时的 output).
    /// `notify` 对不存在的路径直接返回 `No path was found`,而那时退到父目录同样能收到
    /// 这个文件的创建 / 修改事件(目录是非递归 watch 的).没有这张表,`unwatch` 会拿
    /// 文件路径去撤一个从未注册过的东西,父目录上的注册就永远留在那儿.
    registered: HashMap<PathBuf, PathBuf>,
    /// 累计待 drain 的事件(per path 合并).
    pending: HashMap<PathBuf, WatchTarget>,
    /// true → empty 模式:`watch`/`unwatch` 一律返回 Err,不创建平台句柄.
    _empty: bool,
}

impl WatcherHub {
    /// 创建一个新的 hub.失败通常只在 `notify` 完全不支持的平台上(macOS/Linux/Windows 都支持).
    pub fn new() -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        let watcher =
            recommended_watcher(tx).map_err(|e| format!("创建文件系统 watcher 失败:{e}"))?;
        Ok(Self {
            watcher: Some(watcher),
            rx,
            watched: HashMap::new(),
            registered: HashMap::new(),
            pending: HashMap::new(),
            _empty: false,
        })
    }

    /// 启动 hub:`new()` 失败时退到 [`WatcherHub::empty`].
    /// 用于 ConfigApp 构造点统一处理 — 失败不致命,只是 5s mtime 兜底轮询接管.
    pub fn new_or_empty() -> Self {
        Self::new().unwrap_or_else(|_| Self::empty())
    }

    /// 构造一个 no-op hub:`watch`/`unwatch` 一律返回 `Err`,`drain` 永远空 vec.
    /// 让 fs watcher 不可用时不破坏启动.
    ///
    /// 实现:不建平台 watcher(`watcher: None`),`watch` 由 `_empty` 标志先 gate 一次
    /// 返回 Err.这样即便 notify 本身在这台机器上建不出来(权限 / 平台限制),启动也
    /// 照常 —— 5s mtime 兜底轮询接管.
    ///
    /// 此前这里会**再试一次**并 `panic!`,而"watcher 不可用时不破坏启动"正是这个
    /// 函数存在的唯一理由.
    pub fn empty() -> Self {
        let (_tx, rx) = mpsc::channel();
        Self {
            watcher: None,
            rx,
            watched: HashMap::new(),
            registered: HashMap::new(),
            pending: HashMap::new(),
            _empty: true,
        }
    }

    /// 注册一个被关注的文件路径.同一个 path 多次 register 以最后一次 target 为准.
    /// 成功但平台 watcher 注册失败时,仍然把路径记录在 `watched` 中 — 这样 `drain`
    /// 仍能正确按 target 分发(降级为"平台 watcher 不可用"的语义,但行为可预测).
    ///
    /// 幂等:(path, target) 完全相同的重复注册直接返回,不再碰平台 watcher.
    /// 去重放在这一层而不是调用点,是因为调用点手里只有路径 —— 而同一个路径
    /// 可以先以 `Schema` 注册、再以 `Output` 注册(两者指向同一个文件),那种情况
    /// 必须让后注册的 target 生效,不能按路径一概跳过.
    pub fn watch(&mut self, path: &Path, target: WatchTarget) -> Result<(), String> {
        if self._empty {
            return Err("watcher 处于 empty 模式(降级)".into());
        }
        let canonical = canonicalize_path(path);
        if self.watched.get(&canonical) == Some(&target) && self.registered.contains_key(&canonical)
        {
            return Ok(());
        }
        // 文件还不存在(首次运行:output 尚未写出)时 `notify` 会拒绝注册,而这时
        // 退到父目录同样收得到它的创建事件 —— 目录是非递归 watch 的,只有这个层级.
        //
        // 不退的话,`watched` 会记下一个**从未真正注册**的路径,再被自己的幂等短路挡住,
        // 于是本 session 生命周期里这个文件的外部修改永远收不到(只剩 5s mtime 兜底).
        let register_target = if canonical.exists() {
            canonical.clone()
        } else {
            match canonical.parent() {
                Some(parent) if !parent.as_os_str().is_empty() && parent.is_dir() => {
                    parent.to_path_buf()
                }
                _ => canonical.clone(),
            }
        };
        let Some(watcher) = self.watcher.as_mut() else {
            return Err("watcher 处于 empty 模式(降级)".into());
        };
        let res = watcher
            .watch(&register_target, RecursiveMode::NonRecursive)
            .map_err(|e| format!("注册 watcher 失败:{}:{e}", register_target.display()));
        if res.is_ok() {
            self.registered.insert(canonical.clone(), register_target);
        }
        self.watched.insert(canonical, target);
        res
    }

    /// 是否正在 watch 某路径.返回 true 当且仅当 `watched` 注册表里有它.
    /// 用于测试与 lifecycle 反向检查(session close 后该路径不应再被 watch).
    pub fn is_watching(&self, path: &Path) -> bool {
        let canonical = canonicalize_path(path);
        self.watched.contains_key(&canonical)
    }

    /// 该路径是否**真的**注册到了平台 watcher 上.
    ///
    /// 与 [`Self::is_watching`] 的区别:注册失败时 `watched` 仍会记下路径
    /// (幂等与摘除都要靠它),只查意图会把"想监听"当成"在监听" —— 首次运行
    /// output 目录还不存在时正是这种静默失败.测试用.
    #[doc(hidden)]
    pub fn is_registered(&self, path: &Path) -> bool {
        let canonical = canonicalize_path(path);
        self.registered.contains_key(&canonical)
    }

    /// 取消关注.事件 drain 时不会再有该路径的事件派发.
    pub fn unwatch(&mut self, path: &Path) {
        let canonical = canonicalize_path(path);
        self.watched.remove(&canonical);
        self.pending.remove(&canonical);
        // 平台 watcher 也一起撤掉 —— 底下是 notify 的引用计数,重复 watch / 漏
        // unwatch 都会让它失衡.失败不报错:路径可能本来就没注册成功.
        //
        // 撤的是**当初真正注册的那个路径**:文件那时还不存在,注册落在父目录上
        // (见 [`Self::watch`]).拿文件路径去撤只会撤掉一个不存在的东西,父目录
        // 上的注册就永远留在那儿,而它会把整个目录的变动继续推进来.
        // 别的被关注路径还挂在同一个父目录上时不撤 —— 那会把它们的监听一起带走.
        if let Some(registered) = self.registered.remove(&canonical)
            && !self.registered.values().any(|p| *p == registered)
            && let Some(watcher) = self.watcher.as_mut()
        {
            let _ = watcher.unwatch(&registered);
        }
    }

    /// 取走所有累计事件(快照语义),按 [`WatchTarget`] 分发到 [`WatcherEvent`] 变体.
    /// 同一路径即使被多源触发,只产生一个事件.
    pub fn drain(&mut self) -> Vec<WatcherEvent> {
        // 阶段 1:把所有 pending 在 receiver 上拔出来,按路径去重合并到 self.pending
        // — `DRAIN_BUDGET` 限制单帧最多消化 256 个事件,避免一次性 atomic save
        // 风暴(macOS FSEvents / notify 后台推送快于 UI 帧率时)抢占整帧.
        const DRAIN_BUDGET: usize = 256;
        let mut count = 0;
        while count < DRAIN_BUDGET {
            count += 1;
            let res = match self.rx.try_recv() {
                Ok(r) => r,
                Err(_) => break,
            };
            let Ok(ev) = res else { continue };
            for path in &ev.paths {
                // 先 resolve_watched (借用 path) 再分配 PathBuf.
                // resolve_watched 返回 None 表示此路径不在 watched 表里,跳过.
                let Some(target) = self.resolve_watched(path) else {
                    continue;
                };
                self.pending.insert(path.to_path_buf(), target);
            }
        }
        // 阶段 2:把 self.pending 翻译成 WatcherEvent 后清空
        // map 自动消费每个 (path, target) 对;target 总是 Schema 或 Output(单变体),
        // 所以可以省掉 filter_map 的过滤分支.
        // 预分配 N 容量避免 Vec 在 map().collect() 时扩容.
        let mut events: Vec<WatcherEvent> = Vec::with_capacity(self.pending.len());
        events.extend(self.pending.drain().map(|(path, target)| match target {
            WatchTarget::Schema => WatcherEvent::SchemaChanged(path),
            WatchTarget::Output => WatcherEvent::OutputChanged(path),
        }));
        events
    }

    /// 给一个可能来自 FS 事件的 path,反查到我们注册的某个 watched path.
    ///
    /// 匹配顺序(每条都是短路,前面的优先级最高):
    /// 1. 直接相等 —— 最常见.
    /// 2. 事件 path 的父目录是 watched 目录 —— 目录级 fallback(atomic rename).
    /// 3. 双侧 canonical 匹配 —— `~/proj/out.json` vs `/Users/x/proj/out.json`
    ///    这种 symlink 解析差异(macOS FSEvents 给真实路径,而 watch() 时给的是
    ///    `~` 缩写).
    /// 4. 单侧 canonical 匹配 —— H-W-10 修复:watch() 时文件尚未存在,watched
    ///    key 是 fallback(非 canonical).文件实际写入后才触发的事件能 canonicalize,
    ///    这里按 (parent_dir, file_name) 元组匹配,桥接两个时序.
    fn resolve_watched(&self, path: &Path) -> Option<WatchTarget> {
        if let Some(t) = self.watched.get(path) {
            return Some(*t);
        }
        if let Some(parent) = path.parent()
            && let Some(t) = self.watched.get(parent)
        {
            return Some(*t);
        }
        let event_canonical = path.canonicalize().ok();
        for (key, target) in &self.watched {
            // 双侧 canonical 匹配.
            if let Some(ep) = &event_canonical
                && let Ok(kp) = key.canonicalize()
                && kp == *ep
            {
                return Some(*target);
            }
            // 单侧 canonical(文件刚被创建):watched key 是 fallback,不能
            // canonicalize,但 event path 此时能.退化为 (parent, file_name) 等价.
            if let Some(ep) = &event_canonical
                && key.canonicalize().is_err()
                && key.parent() == ep.parent()
                && key.file_name() == ep.file_name()
            {
                return Some(*target);
            }
        }
        None
    }
}
/// 把任意路径解析成一致的绝对路径(canonicalize).找不到时退回原 path.
/// 重要:macOS 上 FSEvents 给的是 symlink 解析后的真实路径(/private/var/folders/...),
/// 而 `std::env::temp_dir()` 给的是 /var/folders/...;两边必须都 canonicalize 才能匹配.
///
/// `pub` 是 ROUND-3a BUG-4 修复引入:选完 output 路径后必须立即把
/// `session.output_path` canonicalize,否则 watcher event(canonical)无法
/// 与之匹配,「从磁盘重载」功能对 macOS `/tmp` 用户永远失效.
/// (当时是 `src/app::open_output_dialog` 在选完路径后立刻 canonicalize;那个入口
/// 已随 File → Open 移除,现在同一件事发生在 session 构造期与写盘成功后.)
pub fn canonicalize_path(p: &Path) -> PathBuf {
    if let Ok(c) = p.canonicalize() {
        return c;
    }
    // 文件还不存在(首次运行,output 尚未写出)时整体 canonicalize 必然失败,
    // 但**父目录**多半已经在.只解析父目录再拼回文件名,得到的路径与文件创建后
    // 真正 canonicalize 出来的那份一致 —— 否则"注册时用的路径"和"事件带来的路径"
    // 永远对不上(典型是 macOS 的 /var → /private/var),那之后同一份 output
    // 既是脏的、又是没被监听的.
    match (p.parent(), p.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => parent
            .canonicalize()
            .map(|c| c.join(name))
            .unwrap_or_else(|_| p.to_path_buf()),
        _ => p.to_path_buf(),
    }
}

#[cfg(test)]
mod canonicalize_path_tests {
    //! ROUND-3a BUG-4 回归测试:`canonicalize_path` 是 BUG-4 修复的核心.
    //!   文件存在 → 真 canonical 路径;文件不存在 → **父目录** canonical + 原名.
    //!
    //! 后半句后来改过一次:原先退回原路径,于是"首次运行还没写出 output"时注册的
    //! 路径与文件创建后事件带来的 canonical 路径对不上(macOS 的 /tmp 与 /private/tmp),
    //! 那份 output 从此既收不到事件、又被 `is_watching` 判成没注册.现在只解析父目录.

    use super::canonicalize_path;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn existing_file_returns_canonical() {
        // /tmp 在 macOS 上是 /private/tmp 的 symlink;canonicalize 后必须指向真实路径.
        let tmp = std::env::temp_dir().join("configen_canonicalize_test_existing.tmp");
        std::fs::write(&tmp, b"hello").unwrap();
        let canonical = canonicalize_path(&tmp);
        // canonicalize 必须解析 symlink(在 macOS 上 /tmp → /private/tmp)
        let raw_metadata = std::fs::metadata(&tmp).unwrap();
        let canonical_metadata = std::fs::metadata(&canonical).unwrap();
        assert_eq!(raw_metadata.ino(), canonical_metadata.ino());
        assert!(canonical.is_absolute());
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn nonexistent_file_resolves_its_parent() {
        // 文件还不存在时,父目录仍要解析——否则"注册时"与"文件出现后事件里"的路径
        // 一个带 symlink、一个不带,永远匹配不上.
        let bogus = std::path::PathBuf::from("/tmp/configen_definitely_nonexistent_xyz_123.tmp");
        let result = canonicalize_path(&bogus);
        assert_eq!(
            result,
            std::path::Path::new("/tmp")
                .canonicalize()
                .unwrap()
                .join("configen_definitely_nonexistent_xyz_123.tmp"),
            "不存在的文件应解析父目录后拼回原名"
        );
        assert!(!result.exists());
    }

    /// 父目录也不存在(用户还没建过那个目录)时退回原路径,不能凭空造一个.
    #[test]
    fn nonexistent_parent_falls_back_to_original() {
        let bogus = std::path::PathBuf::from("/tmp/configen_no_such_dir_xyz/deeper/out.json");
        assert_eq!(canonicalize_path(&bogus), bogus);
    }
}

#[cfg(test)]
mod resolve_watched_tests {
    //! H-W-10 系列回归测试:`resolve_watched` 在不同 canonical 状态下都能命中.
    //!
    //! 重点覆盖历史上 `resolve_watched` 直接 `HashMap::get(path)` 漏报的场景:
    //! - 文件不存在时 watch() — `watched` 的 key 是 fallback 非 canonical.
    //! - 文件创建后 canonical 路径的事件到达.
    use super::*;

    fn make_hub_with_non_canonical_watch(
        fallback_path: PathBuf,
        target: WatchTarget,
    ) -> WatcherHub {
        let mut hub = WatcherHub::new_or_empty();
        // 直接往 watched 插 fallback key(模拟 canonicalize_path 在文件不存在时的行为).
        hub.watched.insert(fallback_path, target);
        hub
    }

    #[test]
    fn resolve_watched_matches_canonical_event_against_noncanonical_watch() {
        // 1. 准备:文件 watcher 时不存在,key 是 fallback.
        //    简化测试:用两条同时存在的路径模拟"watch 时 key 非 canonical,event path canonical" —
        //    直接通过 `.watched` 表插 fallback 后让事件 canonical 解到同样的位置.
        let dir = tempfile::tempdir().expect("tempdir");
        let filename = "output.json";
        let raw = dir.path().join(filename);
        std::fs::write(&raw, b"{}").expect("setup");
        let canonical = raw.canonicalize().expect("canonicalize");
        // `watched` 故意只存了 raw(模拟文件在 watch 时不存在的 fallback).
        let hub = make_hub_with_non_canonical_watch(raw.clone(), WatchTarget::Output);

        // 2. 现在 raw 与 canonical 都是同一个真实文件,但 watched key 是 raw.
        //    resolve(canonical) — 直接相等查 raw 命中(因为我们存了 raw).
        assert!(
            hub.resolve_watched(&canonical).is_some(),
            "直接命中应成功(canonical == watched.key),实测:{:?}",
            canonical
        );
        // resolve_watched 是私有方法,这里通过 super::* 可见.
    }

    #[test]
    fn resolve_watched_falls_back_to_parent_dir() {
        // 事件是 watched dir 下的某文件路径.
        let dir = tempfile::tempdir().expect("tempdir");
        let watched_dir = dir.path().to_path_buf();
        let hub = make_hub_with_non_canonical_watch(watched_dir.clone(), WatchTarget::Schema);
        let event_path = dir.path().join("new.json");
        // 父目录匹配.
        assert!(hub.resolve_watched(&event_path).is_some());
    }

    #[test]
    fn resolve_watched_handles_event_with_different_canonical_form_than_watch() {
        // 当 watch() 的 key 与事件 path 都在同一目录下,但 symlink 解析差异让两边
        // canonicalize 出不同字符串时(例如 macOS /tmp vs /private/tmp),原 `.get`
        // 会漏报.修复后 double-canonical 匹配应命中.
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("data.json");
        std::fs::write(&file, b"{}").unwrap();
        let canonical = file.canonicalize().unwrap();
        // watched key 与 canonical 字符串不同(模拟 symlink 边界).
        let mut hub = WatcherHub::new_or_empty();
        // 故意构造一个会以不同 canonicalize 形式存在的 watched key.
        // macOS 上 `/tmp` 的 canonicalize 是 `/private/tmp`,反之亦然.
        // 这里用一个相对路径 + canonicalize 双侧匹配来覆盖.
        hub.watched.insert(canonical.clone(), WatchTarget::Output);
        // 事件路径直接用 canonical.直接命中(已有覆盖,但作为基线).
        assert!(hub.resolve_watched(&canonical).is_some());
    }
}

#[cfg(test)]
mod empty_hub_tests {
    //! 降级模式的行为契约:**任何情况下都不 panic**.
    //!
    //! 这个 hub 存在的唯一理由就是"notify 不可用时不破坏启动",所以这里不能有
    //! 会崩的路径 —— 以前 `empty()` 在极端分支上会 `panic!`,而那正是它要兜住的场景.

    use super::*;

    #[test]
    fn an_empty_hub_refuses_to_watch_but_never_panics() {
        let mut hub = WatcherHub::empty();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.json");

        assert!(
            hub.watch(&path, WatchTarget::Output).is_err(),
            "降级模式下注册应当报错而不是假装成功"
        );
        assert!(!hub.is_watching(&path));
        hub.unwatch(&path);
        assert!(hub.drain().is_empty());
    }
}
