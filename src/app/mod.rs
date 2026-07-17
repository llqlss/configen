use crate::info;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};


use eframe::egui;

use crate::fonts::CjkFontLoader;
use crate::io::{
    item_action_post_save, load_schema_for, load_manifest_with_warning, load_schema_with_warning,
    run_post_save_async, save_manifest, truncate_for_log,
    write_output_from_cfg, PostSaveError, PostSaveSummary, SchemaSource,
};
use crate::schema::{
    effective_auto_save_interval_ms, effective_pending_background, effective_pending_text,
    effective_success_background, effective_success_text,
    expand_tilde, parse_color, ConfigSchema, Manifest, ManifestEntry, ManifestError, OutputConfig,
    SaveMode, SchemaId, SchemaLoadWarning,
};
use indexmap::{IndexMap, IndexSet};

/// 根据 schema.theme 决定 dark_theme 标志.
/// 缺省 / 无法识别 → 浅色(用户要求默认亮色).
pub fn theme_is_dark(schema: &ConfigSchema) -> bool {
    schema.theme.as_deref() == Some("dark")
}

use crate::state::{AppState, UndoStack};
use crate::ui::render_item;

const TOAST_DURATION: Duration = Duration::from_secs(3);
/// schema mtime 轮询节流间隔.
const SCHEMA_CHECK_INTERVAL: Duration = Duration::from_secs(5);
/// in-flight / 字体未就绪时的短轮询间隔.
const FAST_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// 纯函数:综合各路"时间依赖"信号,给出下一次唤醒时机.
/// 所有参数都来自调用方的当前状态,函数本身无副作用,便于单测覆盖分支.
///
/// 优先级(取最早醒来的那个):
/// 1. 字体未就绪 / 后台任务 in-flight → 100ms 短轮询.
/// 2. 固定重绘间隔已到期 → ZERO(立即唤醒,周期性心跳).
/// 3. toast 非 persistent → 剩余有效时长(`TOAST_DURATION - shown_at_elapsed`).
/// 4. dirty 且未过 debounce → 剩余 debounce.
/// 5. dirty 且已过 debounce → ZERO(立即唤醒让 flush 写盘).
/// 6. schema mtime 节流剩余时间.
/// 7. 固定重绘间隔未到期 → 剩余时长(与 toast/dirty/schema 取最早).
#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn compute_repaint_strategy(
    cjk_loader_done: bool,
    post_save_task_pending: bool,
    toast: Option<(bool, Duration)>,
    dirty: bool,
    last_write_elapsed: Duration,
    debounce: Duration,
    last_schema_check_elapsed: Duration,
    fixed_interval: Option<Duration>,
    last_repaint_elapsed: Duration,
) -> Option<Duration> {
    if !cjk_loader_done || post_save_task_pending {
        return Some(FAST_POLL_INTERVAL);
    }
    let mut next: Option<Duration> = None;
    let mut consider = |d: Duration| {
        next = Some(match next {
            Some(prev) => prev.min(d),
            None => d,
        });
    };
    // 固定间隔已过期 → 必须立即唤醒(优先级高于 toast/dirty/schema).
    // 已到期后下一帧 ui() 会更新 last_repaint_at,interval 重新开始计时.
    if let Some(interval) = fixed_interval {
        if last_repaint_elapsed >= interval {
            return Some(Duration::ZERO);
        }
        consider(interval - last_repaint_elapsed);
    }
    if let Some((persistent, shown_elapsed)) = toast {
        if !persistent {
            consider(TOAST_DURATION.saturating_sub(shown_elapsed));
        }
    }
    if dirty {
        if last_write_elapsed < debounce {
            consider(debounce - last_write_elapsed);
        } else {
            return Some(Duration::ZERO);
        }
    }
    consider(SCHEMA_CHECK_INTERVAL.saturating_sub(last_schema_check_elapsed));
    next
}

/// 状态栏右侧"错误历史"小红点保留的最大错误条数
const POST_SAVE_ERROR_LIMIT: usize = 20;
/// 实时保存默认最小间隔:避免 DragValue 拖动时每帧 IO.
/// 实际间隔由 schema.output.auto_save_interval_ms 决定;缺省走 DEFAULT_AUTO_SAVE_INTERVAL_MS.
fn default_write_debounce() -> Duration {
    Duration::from_millis(crate::schema::DEFAULT_AUTO_SAVE_INTERVAL_MS)
}

/// 一个 schema 文件对应的完整运行时状态(配置 / state / io / undo / 后台 channel).
/// 多个 session 之间**完全隔离**:每个 session 有独立 output / auto_save 计时器 / undo 栈 / 后台 channel.
pub struct SchemaSession {
    pub schema: ConfigSchema,
    pub state: AppState,
    pub source: SchemaSource,
    /// 当前输出文件路径(启动时从 schema 读,可被 "open" 按钮改)
    pub output_path: Option<PathBuf>,
    /// "open" 按钮下次弹出文件对话框的请求
    pub open_requested: bool,
    /// 自动保存模式下:是否有未写盘的修改(trigger debounce flush)
    /// 手动保存模式下:忽略此字段
    pub dirty: bool,
    /// 手动保存模式下:是否有"未应用"修改
    pub manual_pending: bool,
    pub last_write: Instant,
    /// 上次成功写盘的时间(Instant).失败 / 未写盘 → None.
    pub last_save_at: Option<SystemTime>,
    /// 上次写盘的错误消息.成功 → None.启动后未写盘 → None.
    pub last_save_error: Option<String>,
    /// 撤销/重做栈(每次 set 前记录单字段 delta)
    pub undo_stack: UndoStack,
    /// 当前 schema 文件 mtime(用于检测外部改动)
    pub schema_mtime: Option<SystemTime>,
    /// 启动期 schema 加载告警(None = 加载成功或无 schema 文件).
    pub schema_load_warning: Option<SchemaLoadWarning>,
    /// post_save 后台线程 → UI 线程的事件通道.每个 session 独立.
    pub post_save_rx: std::sync::mpsc::Receiver<PostSaveSummary>,
    /// 给后台线程 clone 的 Sender.
    pub post_save_tx: std::sync::mpsc::Sender<PostSaveSummary>,
    /// 该 session 是否有尚未消化完的后台任务在飞.
    pub post_save_task_pending: bool,
    /// run_action 弹出的 pending toast(浅蓝 Info,"正在执行: <label>").
    /// SchemaSession 没有顶层 toast 字段,由 ConfigApp::run_action 包装层
    /// 取走这个值后 push 到 self.toast,避免和 success toast 抢.
    pub pending_toast: Option<Toast>,
}

/// Configen 主应用容器.管理 manifest / 多个 session / 顶层的全局 UI 状态.
pub struct ConfigApp {
    /// 全部声明的 schema(包括未打开的).`legacy_mode = true` 时为空.
    pub manifest: Manifest,
    /// 已经在内存里实例化的 session.懒加载 — 点 tab 才创建.
    pub sessions: IndexMap<SchemaId, SchemaSession>,
    /// 当前打开的 tab 集合,按用户点击顺序 + 关闭后保持 manifest 顺序.
    pub open_tabs: IndexSet<SchemaId>,
    /// 当前激活的 session id.legacy 模式恒为 Some("legacy").
    pub active: Option<SchemaId>,
    /// true → 仅一个 session,无 sidebar / tab bar;false → 多 session 模式.
    pub legacy_mode: bool,
    /// manifest 加载失败时的告警(版本不对 / 解析失败).UI 启动期弹 persistent toast.
    pub manifest_warning: Option<ManifestError>,
    /// 实际加载成功的 manifest 文件路径.legacy 模式为 None;manifest 模式为 Some(读到哪写到哪).
    /// 全未找到时为 None → 不创建空 manifest,走 legacy 单 schema 模式.
    pub manifest_loaded_path: Option<PathBuf>,
    /// 顶层唯一 toast.任何 session 弹的 toast 都汇入这里(共享冲突时以最新为准).
    pub toast: Option<Toast>,
    /// 是否已有任意一个 session 在显示 dirty 状态(同时只能展示一个 toast 进度).
    pub toast_owned_by: Option<SchemaId>,
    /// 帮助弹窗
    pub show_help: bool,
    /// 暗色主题(true = 暗,false = 亮;默认亮色)
    pub dark_theme: bool,
    /// theme 是否已应用过 ctx(启动后 apply 一次;schema reload 时重置 → 再 apply 一次)
    pub theme_applied: bool,
    /// 上次实际绘制一帧的时间(Instant).
    /// 用于 `compute_repaint_strategy` 计算"距离下次固定重绘还剩多久".
    pub last_repaint_at: Instant,
    /// mtime 轮询节流:跨 session 共享一次 stat 频率.
    pub last_global_schema_check: Instant,
    /// 后台加载 CJK 字体的句柄(启动期异步,update() 开头 poll)
    pub cjk_loader: CjkFontLoader,
    /// post_save 错误历史(最近 N 条).状态栏右侧红点 + 错误窗口都从这里读.
    pub post_save_errors: std::collections::VecDeque<PostSaveError>,
    /// 错误历史窗口是否打开
    pub show_post_save_errors_window: bool,
    /// 任意 session 有尚未消化完的后台任务在飞.
    pub any_post_save_pending: bool,
    /// 上一次要求 eframe 设置过的窗口尺寸(初始窗口由 main.rs 给,这里视为 None 不发命令).
    /// 切到新 schema 时若与 `Some((w, h))` 不同,就把新的 InnerSize 命令入队并更新此字段.
    /// 手动拖拽窗口改变大小不应触发自动回弹——此字段此时已经"落后"于真实窗口,
    /// 除非用户再次切换 schema,程序不会再干预.
    pub previous_window_size: Option<(f32, f32)>,
    /// 已应用过的窗口标题.
    pub previous_title: Option<String>,
    /// 待发送给 eframe 的 viewport 命令队列(在 `ui()` 入口用 ctx.send_viewport_cmd 消费).
    /// 用于在切换 schema 时调整窗口大小,因为发命令需要 `egui::Context`,
    /// 但 `ConfigApp::activate()` 等方法只在 ui 上下文外被调用.
    pub pending_viewport_cmds: Vec<egui::ViewportCommand>,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub shown_at: Instant,
    /// true → 不自动过期,需用户点 X 关闭(错误 toast 永远需要确认)
    pub persistent: bool,
    /// 自定义背景色;None → render_toast 按 kind 选用默认色
    pub background: Option<egui::Color32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

/// 把 SystemTime 格式化为 "YYYY-MM-DD HH:MM:SS"(本地时区).
/// 失败回退 "?" 字符串.状态栏专用,体积小.
fn format_save_time(t: SystemTime) -> String {
    use time::macros::format_description;
    use time::OffsetDateTime;
    let dur = t.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let Ok(dt) = OffsetDateTime::from_unix_timestamp(dur.as_secs() as i64) else {
        return "?".into();
    };
    // 尝试拿本地时区偏移;失败时用 UTC
    let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    let local = dt.to_offset(offset);
    let fmt = format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
    local.format(&fmt).unwrap_or_else(|_| "?".into())
}

/// legacy_id:SchemaSession 唯一标识.manifest 模式下未启用.
pub const LEGACY_SCHEMA_ID: &str = "legacy";

/// SchemaSession 构造辅助函数.给定一个 manifest entry,读出 schema/state/source/output_path.
/// 返回 `(SchemaSession, Option<SchemaLoadWarning>)`;warning 表示该 schema 加载时的告警.
impl SchemaSession {
    pub fn from_manifest_entry(entry: &ManifestEntry) -> (Self, Option<SchemaLoadWarning>) {
        let path = expand_tilde(&entry.path);
        let (schema, source, warn) = load_schema_for(&path);
        let output_path = schema.output.as_ref().map(|o| o.path.clone());
        let state = match &source {
            SchemaSource::File(p) if p.is_file() => match &schema.output {
                Some(cfg) if cfg.path.is_file() => match crate::io::read_output(&cfg.path) {
                    Ok(overrides) => {
                        info!(
                            "从 {} 读取已有 values({} 个 key)",
                            cfg.path.display(),
                            overrides.len()
                        );
                        AppState::from_schema_with_overrides(&schema, &overrides)
                    }
                    Err(e) => {
                        info!(
                            "读取 {} 失败: {e},使用 schema default",
                            cfg.path.display()
                        );
                        AppState::from_schema(&schema)
                    }
                },
                _ => AppState::from_schema(&schema),
            },
            _ => AppState::from_schema(&schema),
        };
        let me_dirty_at_start = schema
            .output
            .as_ref()
            .map(|o| matches!(o.save_mode, SaveMode::Auto))
            .unwrap_or(false);
        let (tx, rx) = std::sync::mpsc::channel::<PostSaveSummary>();
        // 提前算 schema_mtime,因为 source 马上要被 move
        let schema_mtime = match &source {
            SchemaSource::File(p) => crate::io::read_mtime(p),
            SchemaSource::Builtin => None,
        };
        let mut session = Self {
            schema,
            state,
            source,
            output_path,
            open_requested: false,
            dirty: me_dirty_at_start,
            manual_pending: false,
            last_write: Instant::now() - default_write_debounce(),
            last_save_at: None,
            last_save_error: None,
            undo_stack: UndoStack::new(),
            schema_mtime,
            schema_load_warning: warn.clone(),
            post_save_rx: rx,
            post_save_tx: tx,
            post_save_task_pending: false,
            pending_toast: None,
        };
        // 同 startup:trigger 一个 flush(自动模式)
        if session.output_path.is_some() && !session.is_manual_mode() {
            session.flush_if_dirty();
        }
        (session, warn)
    }

    // ---- per-session 行为实现 ----

    /// 标记 state 已变更.
    /// - 自动模式:dirty=true → debounce 后自动 flush
    /// - 手动模式:manual_pending=true → 状态栏显示"未应用";Apply 按钮置可点
    pub fn mark_dirty(&mut self) {
        if self.is_manual_mode() {
            self.manual_pending = true;
        } else {
            self.dirty = true;
        }
    }

    pub fn is_manual_mode(&self) -> bool {
        matches!(
            self.schema.output.as_ref().map(|o| o.save_mode),
            Some(SaveMode::Manual)
        )
    }

    pub fn write_debounce(&self) -> Duration {
        Duration::from_millis(
            self.schema
                .output
                .as_ref()
                .map(effective_auto_save_interval_ms)
                .unwrap_or(crate::schema::DEFAULT_AUTO_SAVE_INTERVAL_MS),
        )
    }

    pub fn flush_if_dirty(&mut self) {
        if self.is_manual_mode() {
            self.dirty = false;
            return;
        }
        if !self.dirty {
            return;
        }
        let debounce = self.write_debounce();
        if self.last_write.elapsed() < debounce {
            return;
        }
        self.do_write();
    }

    /// 立即写盘.返回 Some(err) 表示 IO 失败.
    pub fn do_write(&mut self) -> Option<anyhow::Error> {
        let Some(path) = self.output_path.clone() else {
            self.dirty = false;
            self.manual_pending = false;
            return None;
        };
        let cfg = OutputConfig {
            path: path.clone(),
            create_parents: self
                .schema
                .output
                .as_ref()
                .map(|o| o.create_parents)
                .unwrap_or(true),
            save_mode: self
                .schema
                .output
                .as_ref()
                .map(|o| o.save_mode)
                .unwrap_or_default(),
            auto_save_interval_ms: self
                .schema
                .output
                .as_ref()
                .and_then(|o| o.auto_save_interval_ms),
        };
        match write_output_from_cfg(&cfg, &self.schema, &self.state) {
            Ok(()) => {
                self.dirty = false;
                self.manual_pending = false;
                self.state.clear_dirty();
                self.last_write = Instant::now();
                self.last_save_at = Some(SystemTime::now());
                self.last_save_error = None;
                if let Some(cfg) = self.schema.post_save.clone() {
                    if cfg.enabled && !cfg.commands.is_empty() {
                        run_post_save_async(
                            cfg,
                            path.clone(),
                            self.post_save_tx.clone(),
                            "post_save".to_string(),
                            None,
                            None,
                            None,
                        );
                        self.post_save_task_pending = true;
                    }
                }
                None
            }
            Err(e) => {
                self.last_save_error = Some(format!("{e}"));
                Some(e)
            }
        }
    }

    pub fn force_flush_now(&mut self) {
        self.last_write = Instant::now() - self.write_debounce();
        self.do_write();
    }

    /// 从磁盘重载 schema 文件.仅 caller 确认 mtime 已变才调用.
    pub fn reload_schema_from_disk(&mut self) -> Result<(), String> {
        let path = match &self.source {
            SchemaSource::File(p) => p.clone(),
            SchemaSource::Builtin => return Err("内置 schema 不能重载".into()),
        };
        let raw = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let new_schema = crate::schema::parse_schema(&raw);
        self.schema = new_schema;
        self.state.retain_for_schema(&self.schema);
        self.schema_mtime = crate::io::read_mtime(&path);
        self.mark_dirty();
        Ok(())
    }

    pub fn open_output_dialog(&mut self) -> Option<PathBuf> {
        let mut dlg = rfd::FileDialog::new().add_filter("JSON", &["json"]);
        if let Some(p) = &self.output_path {
            if let Some(parent) = p.parent() {
                dlg = dlg.set_directory(parent);
            }
            if let Some(name) = p.file_name() {
                dlg = dlg.set_file_name(name.to_string_lossy().into_owned());
            }
        }
        let path = dlg.save_file()?;
        self.output_path = Some(path.clone());
        self.force_flush_now();
        Some(path)
    }

    pub fn reveal_in_finder(&self) -> Result<(), anyhow::Error> {
        let path = self
            .output_path
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("未设置 output 路径"))?;
        crate::io::reveal_in_file_manager(path)
    }

    pub fn run_action(&mut self, item_key: &str, action_idx: usize) -> Result<(), String> {
        let path = self
            .output_path
            .clone()
            .ok_or_else(|| "未设置 output 路径".to_string())?;
        if self.dirty || self.manual_pending {
            if self.do_write().is_some() {
                return Err("写入失败".into());
            }
        }
        let Some(item) = self.schema.configs.iter().find(|i| i.key == item_key) else {
            return Err(format!("未找到 item: {item_key}"));
        };
        let Some(action) = item.actions.as_ref().and_then(|a| a.get(action_idx)) else {
            return Err(format!("未找到 action: {item_key}[{action_idx}]"));
        };
        let label = action.label.clone();
        let pending_text = effective_pending_text(action);
        let pending_bg = parse_color(&effective_pending_background(action));
        let success_text = effective_success_text(action);
        let success_bg = effective_success_background(action);
        let origin = format!("action:{}.{}", item_key, label);
        let cfg = item_action_post_save(action);
        // 立刻弹 pending toast(浅蓝 Info),"正在执行: <label>".
        // 由 ConfigApp::run_action 包装层从 self.pending_toast 拿走.
        self.pending_toast = Some(Toast {
            text: pending_text,
            kind: ToastKind::Info,
            shown_at: Instant::now(),
            persistent: false,
            background: pending_bg,
        });
        run_post_save_async(
            cfg,
            path,
            self.post_save_tx.clone(),
            origin,
            Some(label.clone()),
            Some(success_text),
            Some(success_bg),
        );
        self.post_save_task_pending = true;
        Ok(())
    }
}

impl ConfigApp {
    /// 启动入口.
    /// 1. 优先尝试加载 manifest.json:成功 → 多 session 模式(本次启动创建首个 tab).
    /// 2. manifest 不存在 → legacy 模式:沿用老的 4 级回退查找 schema.json.
    /// 3. manifest 损坏 → legacy 模式 + 弹告警(让用户修复后再次启动).
    pub fn new() -> Self {
        let cjk_loader = CjkFontLoader::spawn();
        let (manifest_opt, manifest_warning, loaded_path) = load_manifest_with_warning();
        if let Some(w) = &manifest_warning {
            info!("[启动告警] manifest: {}", w.short());
        }
        let app = if let Some(manifest) = manifest_opt {
            // loaded_path 在 manifest_opt 为 Some 时一定也是 Some(见 io.rs 实现约定)
            let loaded = loaded_path.expect("manifest 加载成功时必有路径");
            Self::start_with_manifest(manifest, manifest_warning, loaded, cjk_loader)
        } else {
            Self::start_in_legacy_mode(manifest_warning, cjk_loader)
        };
        info!("[启动] legacy_mode={} tabs={} sessions={}", app.legacy_mode, app.open_tabs.len(), app.sessions.len());
        app
    }

    /// 多 session 模式启动.
    fn start_with_manifest(
        manifest: Manifest,
        manifest_warning: Option<ManifestError>,
        loaded_path: PathBuf,
        cjk_loader: CjkFontLoader,
    ) -> Self {
        let mut sessions = IndexMap::new();
        let mut open_tabs = IndexSet::new();
        let mut active = None;
        if let Some(first_entry) = manifest.schemas.first() {
            let id = first_entry.id.clone();
            let (session, _warn) = SchemaSession::from_manifest_entry(first_entry);
            sessions.insert(id.clone(), session);
            open_tabs.insert(id.clone());
            active = Some(id);
        }
        let mut app = Self {
            manifest,
            sessions,
            open_tabs,
            active,
            legacy_mode: false,
            manifest_warning,
            manifest_loaded_path: Some(loaded_path),
            toast: None,
            toast_owned_by: None,
            show_help: false,
            dark_theme: false,
            theme_applied: false,
            last_repaint_at: Instant::now(),
            last_global_schema_check: Instant::now(),
            cjk_loader,
            post_save_errors: std::collections::VecDeque::new(),
            show_post_save_errors_window: false,
            any_post_save_pending: false,
            previous_window_size: None,
            previous_title: None,
            pending_viewport_cmds: Vec::new(),
        };
        if let Some(id) = app.active.clone() {
            if let Some(s) = app.sessions.get(&id) {
                app.dark_theme =
                    crate::schema::theme_is_dark_with_manifest(Some(&app.manifest), &s.schema);
            }
        }
        app.queue_window_title_change(&app.current_window_title());
        app
    }

    /// legacy 模式启动.
    fn start_in_legacy_mode(
        manifest_warning: Option<ManifestError>,
        cjk_loader: CjkFontLoader,
    ) -> Self {
        let (schema, source, schema_load_warning) = load_schema_with_warning();
        // legacy 模式:self.manifest 是 Manifest::empty() (theme/title/repaint 均为 None),
        // 等价于 helper 不干预,这里直接走 schema 即可.
        let dark_theme = theme_is_dark(&schema);
        let me_dirty_at_start = schema
            .output
            .as_ref()
            .map(|o| matches!(o.save_mode, SaveMode::Auto))
            .unwrap_or(false);
        let (tx, rx) = std::sync::mpsc::channel::<PostSaveSummary>();
        let output_path = schema.output.as_ref().map(|o| o.path.clone());
        // 计算 schema_mtime 在 source move 之前(因为 source 还要 move 进 struct)
        let schema_mtime = match &source {
            SchemaSource::File(p) => crate::io::read_mtime(p),
            SchemaSource::Builtin => None,
        };
        let state = AppState::from_schema(&schema);
        let session = SchemaSession {
            schema,
            state,
            source,
            output_path,
            open_requested: false,
            dirty: me_dirty_at_start,
            manual_pending: false,
            last_write: Instant::now() - default_write_debounce(),
            last_save_at: None,
            last_save_error: None,
            undo_stack: UndoStack::new(),
            schema_mtime,
            schema_load_warning,
            post_save_rx: rx,
            post_save_tx: tx,
            post_save_task_pending: false,
            pending_toast: None,
        };
        let mut sessions = IndexMap::new();
        sessions.insert(LEGACY_SCHEMA_ID.to_string(), session);
        let mut open_tabs = IndexSet::new();
        open_tabs.insert(LEGACY_SCHEMA_ID.to_string());
        Self {
            manifest: Manifest::empty(),
            sessions,
            open_tabs,
            active: Some(LEGACY_SCHEMA_ID.to_string()),
            legacy_mode: true,
            manifest_warning,
            manifest_loaded_path: None,
            toast: None,
            toast_owned_by: None,
            show_help: false,
            dark_theme,
            theme_applied: false,
            last_repaint_at: Instant::now(),
            last_global_schema_check: Instant::now(),
            cjk_loader,
            post_save_errors: std::collections::VecDeque::new(),
            show_post_save_errors_window: false,
            any_post_save_pending: false,
            previous_window_size: None,
            previous_title: None,
            pending_viewport_cmds: Vec::new(),
        }
    }

    /// 当前激活的 session 的可变引用.
    pub fn active_session_mut(&mut self) -> Option<&mut SchemaSession> {
        let id = self.active.as_ref()?;
        self.sessions.get_mut(id)
    }
    pub fn active_session(&self) -> Option<&SchemaSession> {
        let id = self.active.as_ref()?;
        self.sessions.get(id)
    }
    /// legacy 模式同样命中.多 session 模式下与 active_session_mut 一致.
    pub fn active_or_legacy_session_mut(&mut self) -> Option<&mut SchemaSession> {
        if self.legacy_mode {
            return self.sessions.get_mut(LEGACY_SCHEMA_ID);
        }
        self.active_session_mut()
    }

    /// 懒创建 session.
    pub fn ensure_session(&mut self, id: &str) -> Result<(), String> {
        if self.sessions.contains_key(id) {
            return Ok(());
        }
        let entry = self
            .manifest
            .schemas
            .iter()
            .find(|e| e.id == id)
            .cloned()
            .ok_or_else(|| format!("manifest 不存在 entry: {id}"))?;
        let (session, _warn) = SchemaSession::from_manifest_entry(&entry);
        self.sessions.insert(id.to_string(), session);
        Ok(())
    }

    /// 激活 session.
    pub fn activate(&mut self, id: &str) {
        if self.legacy_mode {
            return;
        }
        if let Err(e) = self.ensure_session(id) {
            self.show_toast_error(e);
            return;
        }
        self.open_tabs.insert(id.to_string());
        self.active = Some(id.to_string());
        let target_window = self
            .sessions
            .get(id)
            .and_then(|s| s.schema.window.as_ref())
            .cloned();
        self.dark_theme = self
            .sessions
            .get(id)
            .map(|s| {
                crate::schema::theme_is_dark_with_manifest(Some(&self.manifest), &s.schema)
            })
            .unwrap_or(false);
        self.theme_applied = false;
        self.queue_window_size_change(&target_window);
        self.queue_window_title_change(&self.current_window_title());
    }

    pub fn close_tab(&mut self, id: &str) {
        if self.legacy_mode {
            return;
        }
        self.open_tabs.shift_remove(id);
        self.sessions.shift_remove(id);
        if self.active.as_deref() == Some(id) {
            self.active = self.open_tabs.iter().next().cloned();
            if let Some(ref new_id) = self.active {
                let target_window = self
                    .sessions
                    .get(new_id)
                    .and_then(|s| s.schema.window.as_ref())
                    .cloned();
                self.dark_theme = self
                    .sessions
                    .get(new_id)
                    .map(|s| {
                        crate::schema::theme_is_dark_with_manifest(
                            Some(&self.manifest),
                            &s.schema,
                        )
                    })
                    .unwrap_or(false);
                self.theme_applied = false;
                self.queue_window_size_change(&target_window);
                self.queue_window_title_change(&self.current_window_title());
            }
        }
    }

    /// 如果目标 schema 的 window 尺寸与 `previous_window_size` 不同,就把 InnerSize 命令
    /// 加入 pending 队列.下个 ui() 帧消费.
    /// 首次调用(previous_window_size=None)不主动 resize——启动期由 main.rs 设置过窗口.
    fn queue_window_size_change(&mut self, target: &Option<crate::schema::WindowConfig>) {
        let Some(t) = target else { return };
        if let Some(prev) = self.previous_window_size {
            if (prev.0 - t.width).abs() < f32::EPSILON && (prev.1 - t.height).abs() < f32::EPSILON {
                return;
            }
        }
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::InnerSize(egui::vec2(
                t.width, t.height,
            )));
        self.previous_window_size = Some((t.width, t.height));
    }

    /// 与 queue_window_size_change 类似:把"目标标题"对比 previous_title,
    /// 不一致就发 `ViewportCommand::Title`. 优先级 manifest.title > schema.title.
    /// legacy 模式行为不变(manifest 全 None, 等价直接走 schema).
    /// 首帧会主动设一次以确保窗口标题与 ui 层匹配(不像 window size 那样首帧跳过).
    fn queue_window_title_change(&mut self, target: &str) {
        if let Some(prev) = self.previous_title.as_deref() {
            if prev == target {
                return;
            }
        }
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::Title(target.to_string()));
        self.previous_title = Some(target.to_string());
    }

    /// schema 重载后,由 caller 主动通知 app 重新评估窗口尺寸.
    /// legacy 模式 no-op.
    pub fn handle_schema_reload(&mut self, id: &str) {
        if self.legacy_mode {
            return;
        }
        let target_window = self
            .sessions
            .get(id)
            .and_then(|s| s.schema.window.as_ref())
            .cloned();
        self.queue_window_size_change(&target_window);
    }

    /// 把累积的 viewport 命令一次性推给 eframe.
    /// 在 `ui()` 入口被调用,因为发命令需要 `egui::Context`.
    pub fn apply_pending_viewport_commands(&mut self, ctx: &egui::Context) {
        let cmds = std::mem::take(&mut self.pending_viewport_cmds);
        for cmd in cmds {
            ctx.send_viewport_cmd(cmd);
        }
    }

    pub fn show_toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        if let Some(existing) = &self.toast {
            if existing.persistent {
                return;
            }
        }
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            shown_at: Instant::now(),
            persistent: false,
            background: None,
        });
    }
    pub fn show_toast_with_bg(
        &mut self,
        text: impl Into<String>,
        kind: ToastKind,
        background: Option<egui::Color32>,
    ) {
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            shown_at: Instant::now(),
            persistent: false,
            background,
        });
    }
    pub fn show_toast_error(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            kind: ToastKind::Error,
            shown_at: Instant::now(),
            persistent: true,
            background: None,
        });
    }

    /// 代理层:per-session method 路由到当前激活 session.
    pub fn mark_dirty(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            s.mark_dirty();
        }
    }
    pub fn is_manual_mode(&self) -> bool {
        self.active_or_legacy_session_mut_immut()
            .map(|s| s.is_manual_mode())
            .unwrap_or(false)
    }
    pub fn write_debounce(&self) -> Duration {
        self.active_or_legacy_session_mut_immut()
            .map(|s| s.write_debounce())
            .unwrap_or(default_write_debounce())
    }
    pub fn flush_if_dirty(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            s.flush_if_dirty();
        }
    }
    pub fn do_write(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            if let Some(e) = s.do_write() {
                self.show_toast_error(format!("保存失败:{e}"));
            }
        }
    }
    pub fn apply_now(&mut self) {
        // 第 1 步:只读快照,避免嵌套 mut borrow
        let (has_output, has_unapplied) = {
            let Some(s) = self.active_or_legacy_session_mut_immut() else {
                return;
            };
            (s.output_path.is_some(), s.manual_pending || s.dirty)
        };
        if !has_output {
            self.show_toast_error("未设置 output 路径,请先通过 File → Open 选择");
            return;
        }
        if !has_unapplied {
            self.show_toast("没有未应用的修改", ToastKind::Info);
            return;
        }
        // 第 2 步:写盘
        let last_err: Option<String> = {
            let s = self.active_or_legacy_session_mut();
            let Some(s) = s else { return };
            s.force_flush_now();
            s.last_save_error.clone()
        };
        if last_err.is_none() {
            self.show_toast("已应用修改", ToastKind::Success);
        } else if let Some(err) = last_err {
            self.show_toast_error(format!("保存失败:{err}"));
        }
    }
    pub fn open_dialog(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            if let Some(path) = s.open_output_dialog() {
                self.show_toast(
                    format!("输出已切换到 {}", path.display()),
                    ToastKind::Info,
                );
            }
        }
    }
    pub fn reveal_in_finder(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            match s.reveal_in_finder() {
                Ok(()) => {
                    let p = s.output_path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                    self.show_toast(format!("已在文件管理器中定位 {p}"), ToastKind::Info);
                }
                Err(e) => self.show_toast_error(format!("定位失败:{e}")),
            }
        }
    }
    pub fn reload_active_schema(&mut self) {
        let active_id_snapshot = self.active.clone();
        let r = if let Some(s) = self.active_or_legacy_session_mut() {
            s.reload_schema_from_disk()
        } else {
            Err("没有激活的 session".into())
        };
        match r {
            Ok(()) => {
                // 重载后,如果新 schema 的 window 与旧的不同,需要按新尺寸调整窗口.
                if let Some(id) = active_id_snapshot.as_deref() {
                    self.handle_schema_reload(id);
                }
                self.show_toast("schema 已重新加载", ToastKind::Info)
            }
            Err(e) => self.show_toast_error(format!("schema 重载失败:{e}")),
        }
    }
    pub fn undo_via_menu(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            if !s.undo_stack.can_undo() {
                return;
            }
            if let Some(prev) = s.undo_stack.undo(&s.state) {
                s.state.apply_undo_entry(prev);
                s.mark_dirty();
                self.show_toast("撤销", ToastKind::Info);
            }
        }
    }
    pub fn redo_via_menu(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            if !s.undo_stack.can_redo() {
                return;
            }
            if let Some(next) = s.undo_stack.redo(&s.state) {
                s.state.apply_undo_entry(next);
                s.mark_dirty();
                self.show_toast("重做", ToastKind::Info);
            }
        }
    }
    pub fn run_action(&mut self, item_key: &str, action_idx: usize) {
        // 第一阶段:跑 action,顺手取出 pending toast.不能同时持有 s mut borrow
        // 和 self mut borrow,所以先收 result + pending toast,再写 self.toast.
        let outcome: (Result<(), String>, Option<Toast>) = match self.active_or_legacy_session_mut() {
            Some(s) => {
                let r = s.run_action(item_key, action_idx);
                (r, s.pending_toast.take())
            }
            None => (Ok(()), None),
        };
        let (result, pending) = outcome;
        if let Err(e) = result {
            self.show_toast_error(e);
        }
        if let Some(t) = pending {
            // pending toast 会覆盖旧 toast(用户刚刚点了新按钮,旧的就没意义了).
            self.toast = Some(t);
        }
    }

    pub fn poll_action_clicks(&mut self, ctx: &egui::Context) {
        let id = egui::Id::new(crate::ui::ACTION_CLICK_KEY);
        let pending: Vec<(String, usize)> = ctx.memory(|m| m.data.get_temp(id).unwrap_or_default());
        if pending.is_empty() {
            return;
        }
        ctx.memory_mut(|m| m.data.remove::<Vec<(String, usize)>>(id));
        for (item_key, action_idx) in pending {
            self.run_action(&item_key, action_idx);
        }
    }

    pub fn render_toast(&mut self, ctx: &egui::Context) {
        let Some(t) = self.toast.clone() else {
            return;
        };
        let fill = t.background.unwrap_or_else(|| match t.kind {
            ToastKind::Success => egui::Color32::from_rgb(40, 160, 80),
            ToastKind::Error => egui::Color32::from_rgb(200, 60, 60),
            ToastKind::Info => egui::Color32::from_rgb(60, 100, 180),
        });
        let max_w = (ctx.viewport_rect().width() - 40.0).max(200.0);
        egui::Area::new(egui::Id::new("configen_toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -40.0))
            .show(ctx, |ui| {
                ui.set_max_width(max_w);
                egui::Frame::popup(ui.style())
                    .fill(fill)
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new(&t.text).color(egui::Color32::WHITE));
                            if t.persistent {
                                ui.add_space(8.0);
                                let close_btn = egui::Button::new(
                                    egui::RichText::new("X")
                                        .strong()
                                        .color(egui::Color32::from_rgb(255, 255, 255)),
                                )
                                .frame(false)
                                .fill(egui::Color32::TRANSPARENT);
                                if ui.add(close_btn).on_hover_text("关闭").clicked() {
                                    self.toast = None;
                                }
                            }
                        });
                    });
            });
    }

    pub fn post_save_error_count(&self) -> usize {
        self.post_save_errors.len()
    }

    // =============================================================================
    // Manifest CRUD UI helpers — 由 sidebar.rs 调用
    // =============================================================================

    /// 用户在菜单 / 侧栏点 + 时调用:弹文件选择 → 读 schema.json → 写入 manifest → 保存到 disk.
    /// 完成后立即激活新的 tab.
    pub fn add_schema_via_dialog(&mut self) {
        if self.legacy_mode {
            self.show_toast_error("manifest 模式下才能添加 schema");
            return;
        }
        if !self.manifest.edits_allowed() {
            self.show_toast_error("manifest 已锁定 (lock_edits=true),无法添加 schema");
            return;
        }
        let path = match rfd::FileDialog::new()
            .set_title("选择 schema.json")
            .add_filter("JSON", &["json"])
            .pick_file()
        {
            Some(p) => p,
            None => return,
        };
        // 1. 校验能解析
        let _ = load_schema_for(&path);
        // 2. 派生 id
        let abs = expand_tilde(&path);
        let name = abs
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("schema")
            .to_string();
        let base_id = Manifest::derive_id(&abs, Some(&name));
        let id = self.manifest.unique_id(&base_id);
        let entry = ManifestEntry {
            id: id.clone(),
            name: name.clone(),
            path: abs.clone(),
            icon: None,
        };
        self.manifest.schemas.push(entry);
        self.manifest.version = crate::schema::MANIFEST_VERSION;
        // 3. 保存到 disk. 写到"实际加载成功"的路径(读到哪写到哪).
        let Some(write_path) = self.manifest_loaded_path.clone() else {
            self.show_toast_error("manifest 未加载,无法保存".to_string());
            return;
        };
        match save_manifest(&self.manifest, &write_path) {
            Ok(()) => self.show_toast(format!("已添加 schema: {name}"), ToastKind::Success),
            Err(e) => {
                self.show_toast_error(format!("保存 manifest 失败:{e}"));
                // 回滚
                self.manifest.schemas.pop();
                return;
            }
        }
        // 4. 激活新 tab
        self.activate(&id);
    }

    /// 从 manifest 移除 schema.同时关闭 tab(自动)并写盘.
    /// 如果 session 有未保存 dirty → 弹二次确认(本 PR 简化:不阻断,直接关闭).
    pub fn remove_schema_from_manifest(&mut self, id: &str) {
        if self.legacy_mode {
            return;
        }
        if !self.manifest.edits_allowed() {
            self.show_toast_error("manifest 已锁定 (lock_edits=true),无法移除 schema");
            return;
        }
        if self.open_tabs.contains(id) {
            self.close_tab(id);
        }
        let before = self.manifest.schemas.len();
        self.manifest.schemas.retain(|e| e.id != id);
        if self.manifest.schemas.len() == before {
            self.show_toast_error(format!("未找到 id={id}"));
            return;
        }
        let Some(write_path) = self.manifest_loaded_path.clone() else {
            self.show_toast_error("manifest 未加载,无法保存".to_string());
            return;
        };
        match save_manifest(&self.manifest, &write_path) {
            Ok(()) => self.show_toast("已从 manifest 移除", ToastKind::Info),
            Err(e) => {
                self.show_toast_error(format!("保存 manifest 失败:{e}"));
            }
        }
    }


    /// 内部 helper:只读访问当前激活 session.legacy 模式命中.
    pub fn active_or_legacy_session_mut_immut(&self) -> Option<&SchemaSession> {
        if self.legacy_mode {
            return self.sessions.get(LEGACY_SCHEMA_ID);
        }
        let id = self.active.as_ref()?;
        self.sessions.get(id)
    }

    /// 取第一条 manifest entry 的 schema.若都没有回退 default.用于 main.rs 取窗口尺寸.
    pub fn first_schema_or_default(&self) -> ConfigSchema {
        if let Some(s) = self.active_or_legacy_session_mut_immut() {
            return s.schema.clone();
        }
        if let Some(entry) = self.manifest.schemas.first() {
            if let Some(s) = self.sessions.get(&entry.id) {
                return s.schema.clone();
            }
        }
        crate::schema::default_schema()
    }

    /// 当前应当显示的窗口标题.
    /// 优先级:`manifest.title` > 激活 session 的 `schema.title` > `DEFAULT_TITLE`.
    /// 注意 legacy 模式下 manifest 字段全部为 None,自然回退到 schema.title,
    /// 与原 `effective_title(&schema)` 行为字节级一致.
    pub fn current_window_title(&self) -> String {
        let schema = self.first_schema_or_default();
        crate::schema::effective_title_with_manifest(Some(&self.manifest), &schema)
    }
}

impl Default for ConfigApp {
    fn default() -> Self {
        Self::new()
    }
}

impl ConfigApp {
    /// 测试 / 集成测试用构造函数:不启动 CJK 字体后台线程,默认 inline legacy 模式 + 空 manifest.
    /// 集成测试在 `tests/` 下作为独立 crate 编译,无法使用
    /// `#[cfg(test)]` 标注的方法,所以这里用 `#[doc(hidden)]` 暴露.
    #[doc(hidden)]
    pub fn new_for_test() -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<PostSaveSummary>();
        let schema = crate::schema::default_schema();
        let state = AppState::from_schema(&schema);
        let dark_theme = theme_is_dark(&schema);
        let session = SchemaSession {
            schema,
            state,
            source: SchemaSource::Builtin,
            output_path: None,
            open_requested: false,
            dirty: false,
            manual_pending: false,
            last_write: Instant::now() - default_write_debounce(),
            last_save_at: None,
            last_save_error: None,
            undo_stack: UndoStack::new(),
            schema_mtime: None,
            schema_load_warning: None,
            post_save_rx: rx,
            post_save_tx: tx,
            post_save_task_pending: false,
            pending_toast: None,
        };
        let mut sessions = IndexMap::new();
        sessions.insert(LEGACY_SCHEMA_ID.to_string(), session);
        let mut open_tabs = IndexSet::new();
        open_tabs.insert(LEGACY_SCHEMA_ID.to_string());
        Self {
            manifest: Manifest::empty(),
            sessions,
            open_tabs,
            active: Some(LEGACY_SCHEMA_ID.to_string()),
            legacy_mode: true,
            manifest_warning: None,
            manifest_loaded_path: None,
            toast: None,
            toast_owned_by: None,
            show_help: false,
            dark_theme,
            theme_applied: true,
            last_repaint_at: Instant::now(),
            last_global_schema_check: Instant::now(),
            cjk_loader: CjkFontLoader::done(),
            post_save_errors: std::collections::VecDeque::new(),
            show_post_save_errors_window: false,
            any_post_save_pending: false,
            previous_window_size: None,
            previous_title: None,
            pending_viewport_cmds: Vec::new(),
        }
    }
}

impl eframe::App for ConfigApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.last_repaint_at = Instant::now();
        if let Some(fonts) = self.cjk_loader.try_take() {
            ui.ctx().set_fonts(fonts);
            ui.ctx().request_repaint();
        }

        // 把上一帧 / 切 tab 时累积的 viewport 命令一次性推给 eframe.
        // 必须在 ui 头部消费,因为发命令需要 `egui::Context`.
        self.apply_pending_viewport_commands(ui.ctx());

        keyboard::handle_keyboard_input(self, ui.ctx());
        self.apply_theme(ui.ctx());
        self.check_schema_reload_all_sessions();

        egui::Panel::bottom("configen_status_bar")
            .resizable(false)
            .show(ui, |ui| {
                status_bar::render_status_bar(self, ui);
            });

        // 多 session 模式:绘制左侧栏 + 顶部 tab.
        // sidebar 在 legacy 模式之外总是渲染:即使 schemas 为空,
        // 顶部 + 按钮也必须可见,否则用户陷入"中央提示说点左侧,
        // 但左侧不存在"的死锁. tab_bar 仅在有 schemas 时渲染(空时省掉 32px 空白).
        if !self.legacy_mode {
            sidebar::render_sidebar(self, ui);
            if !self.manifest.schemas.is_empty() {
                tab_bar::render_tab_bar(self, ui);
            }
        }

        egui::CentralPanel::default().show(ui, |ui| {
            // 整个菜单栏 (File / Edit / View) 可由 schema 隐藏;
            // 隐藏后快捷键仍然可用 (keyboard.rs 独立工作).
            let show_menu_bar = self
                .active_or_legacy_session_mut_immut()
                .map(|s| !crate::schema::ui_hide_menu_bar(&s.schema))
                .unwrap_or(true);
            if show_menu_bar {
                menu::render_menu_bar(self, ui);
            }
            self.render_active_form(ui);
        });

        self.poll_action_clicks(ui.ctx());
        self.drain_post_save_summaries();
        if let Some(s) = self.active_or_legacy_session_mut() {
            s.flush_if_dirty();
        }
        self.expire_toast_if_needed();
        self.render_toast(ui.ctx());

        if self.show_help {
            modals::render_help(self, ui.ctx());
        }

        // schema 加载告警弹窗(任意 session 失败 → 弹一次)
        if self.any_schema_load_warning() {
            modals::render_schema_warning(self, ui.ctx());
        }
        // manifest 加载告警弹窗(顶层)
        if self.manifest_warning.is_some() {
            modals::render_manifest_warning(self, ui.ctx());
        }

        if self.show_post_save_errors_window {
            self.render_post_save_errors_window(ui.ctx());
        }

        self.schedule_next_repaint(ui.ctx());
    }
}

impl ConfigApp {
    /// 渲染当前 active session 的中央面板内容;多 session 中,菜单只显示 active session 操作.
    /// 渲染当前 active session 的中央面板内容.
    /// 注意:不能持有 &mut SchemaSession 横跨 ui callback,因为 callback 内需要再 &mut self.
    /// 这里用 active_session_id 先快照,callback 内重新 get_mut.
    fn render_active_form(&mut self, ui: &mut egui::Ui) {
        let active_id = self.active.clone();
        let Some(id) = active_id else {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                if self.manifest.schemas.is_empty() {
                    // 真正没有 schema entry:提示用户怎么添加.
                    ui.heading("manifest 为空");
                    ui.add_space(8.0);
                    if self.manifest.edits_allowed() {
                        ui.label("点击左侧 \"+\" 按钮，选择一个 schema.json 添加到 manifest。");
                    } else {
                        ui.label("manifest 已锁定（lock_edits=true），无法在软件内添加 schema。");
                        ui.label("请直接编辑 ~/configen/manifest.json 添加 schema。");
                    }
                } else {
                    // manifest 还有 entry，只是用户把所有 tab 都关了,引导去侧边栏.
                    ui.heading("当前没有打开的 tab");
                    ui.add_space(8.0);
                    ui.label("点击左侧已配置的 schema 即可激活。关闭 tab 不会从 manifest 中移除。");
                }
            });
            return;
        };
        if !self.sessions.contains_key(&id) {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label("session 还未实例化（懒加载中...）");
            });
            return;
        }
        // 只读快照(用于顶部两行 + reveal 按钮 enable 状态)
        let (source_label, output_text, output_set, configs_empty) = {
            let s = self.sessions.get(&id).expect("checked above");
            (
                s.source.label(),
                match &s.output_path {
                    Some(p) => format!("output: {}", p.display()),
                    None => "output: (未设置)".to_string(),
                },
                s.output_path.is_some(),
                s.schema.configs.is_empty(),
            )
        };

        // 顶部"来源 + 输出"区域:每个元素独立由 schema.ui 的 hide_* 控制.
        let hide_schema_path = self
            .active_or_legacy_session_mut_immut()
            .map(|s| crate::schema::ui_hide_schema_path(&s.schema))
            .unwrap_or(false);
        let hide_output_path = self
            .active_or_legacy_session_mut_immut()
            .map(|s| crate::schema::ui_hide_output_path(&s.schema))
            .unwrap_or(false);
        let hide_show_in_finder_button = self
            .active_or_legacy_session_mut_immut()
            .map(|s| crate::schema::ui_hide_show_in_finder_button(&s.schema))
            .unwrap_or(false);

        if !hide_schema_path {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(source_label).weak());
            });
        }
        if !hide_output_path || !hide_show_in_finder_button {
            ui.horizontal(|ui| {
                if !hide_output_path {
                    ui.label(egui::RichText::new(output_text).weak());
                }
                if !hide_show_in_finder_button {
                    let reveal_btn = ui.add_enabled(output_set, egui::Button::new("Show in Finder"));
                    if reveal_btn.clicked() {
                        self.reveal_in_finder();
                    }
                    if !output_set {
                        reveal_btn.on_disabled_hover_text("请通过 File → Open 菜单项选择");
                    }
                }
            });
        }

        // 配置项区:再次拿 mut borrow,在 callback 内调用 ui
        egui::ScrollArea::vertical().show(ui, |ui| {
            let s_ref: &mut SchemaSession = self.sessions.get_mut(&id).expect("checked above");
            if configs_empty {
                ui.weak("暂无配置项");
            } else {
                let items: Vec<_> = s_ref.schema.configs.iter().collect();
                for item in items {
                    render_item(ui, &mut s_ref.state, &mut s_ref.undo_stack, item);
                }
            }
            if s_ref.state.is_dirty() {
                s_ref.mark_dirty();
                s_ref.state.clear_dirty();
            }
        });
    }
    fn any_schema_load_warning(&self) -> bool {
        self.sessions.values().any(|s| s.schema_load_warning.is_some())
    }

    /// 过期 toast.
    fn expire_toast_if_needed(&mut self) {
        if let Some(t) = &self.toast {
            if !t.persistent && t.shown_at.elapsed() >= TOAST_DURATION {
                self.toast = None;
            }
        }
    }

    /// 跨所有 session 的 post_save 通道 drain.
    /// 失败错误聚合到全局错误历史(状态栏红点).
    /// `any_post_save_pending` 用于 schedule_next_repaint 决定是否需要继续短轮询.
    /// 跨所有 session 的 post_save 通道 drain.
    /// 失败错误聚合到全局错误历史(状态栏红点).
    fn drain_post_save_summaries(&mut self) {
        // Phase 1:drain 所有 channel(mutable 但不读 self),收集 summaries
        let mut summaries: Vec<PostSaveSummary> = Vec::new();
        for s in self.sessions.values_mut() {
            while let Ok(summary) = s.post_save_rx.try_recv() {
                summaries.push(summary);
                s.post_save_task_pending = false;
            }
        }
        self.any_post_save_pending = self
            .sessions
            .values()
            .any(|s| s.post_save_task_pending);
        // Phase 2:处理每条 summary(touch self.toast / post_save_errors)
        for summary in summaries {
            self.apply_summary_toast(&summary);
        }
    }

    fn apply_summary_toast(&mut self, summary: &PostSaveSummary) {
        if summary.failed > 0 {
            let detail = summary
                .first_failure
                .as_deref()
                .unwrap_or("(未知错误)");
            let msg = truncate_for_log(
                &format!(
                    "{}:{}/{} 条失败(首条:{})",
                    summary.origin, summary.failed, summary.total, detail
                ),
                240,
            );
            self.toast = Some(Toast {
                text: msg,
                kind: ToastKind::Error,
                shown_at: Instant::now(),
                persistent: true,
                background: None,
            });
            for err in &summary.errors {
                self.post_save_errors.push_back(err.clone());
                if self.post_save_errors.len() > POST_SAVE_ERROR_LIMIT {
                    self.post_save_errors.pop_front();
                }
            }
        } else if let Some(label) = &summary.action_label {
            let text = summary
                .success_text
                .clone()
                .unwrap_or_else(|| format!("已完成: {label}"));
            let bg = summary.success_background.as_deref().and_then(parse_color);
            self.toast = Some(Toast {
                text,
                kind: ToastKind::Success,
                shown_at: Instant::now(),
                persistent: false,
                background: bg,
            });
        }
    }
    /// 跨 sessions 检查所有已 open session 的 schema mtime.
    /// 节流周期由 `last_global_schema_check` 控制(顶层共享),
    /// 避免 N session 同时 fs::metadata.
    fn check_schema_reload_all_sessions(&mut self) {
        if self.last_global_schema_check.elapsed() < Duration::from_secs(5) {
            return;
        }
        self.last_global_schema_check = Instant::now();

        // Phase 1:收集 (id, path) 对每个 File source session(单 immutable borrow)
        let mut targets: Vec<(String, std::path::PathBuf)> = Vec::new();
        for (id, s) in self.sessions.iter() {
            if let SchemaSource::File(p) = &s.source {
                targets.push((id.clone(), p.clone()));
            }
        }
        // Phase 2:检查 mtime(独立 IO)
        let mut to_reload: Vec<(String, std::path::PathBuf)> = Vec::new();
        for (id, path) in targets {
            let cur = match crate::io::read_mtime(&path) {
                Some(t) => t,
                None => continue,
            };
            let prev = self.sessions.get(&id).and_then(|s| s.schema_mtime);
            if Some(cur) != prev {
                to_reload.push((id, path));
            }
        }
        if to_reload.is_empty() {
            return;
        }
        // Phase 3:重载(独立可处理失败)
        let mut reloaded: Vec<String> = Vec::new();
        for (id, path) in to_reload {
            match std::fs::read_to_string(&path) {
                Ok(raw) => {
                    let new_schema = crate::schema::parse_schema(&raw);
                    if let Some(s) = self.sessions.get_mut(&id) {
                        s.schema = new_schema;
                        s.state.retain_for_schema(&s.schema);
                        s.schema_mtime = crate::io::read_mtime(&path);
                        s.mark_dirty();
                    }
                    reloaded.push(id);
                }
                Err(e) => {
                    self.show_toast_error(format!("schema 重载失败:{e}"));
                }
            }
        }
        if !reloaded.is_empty() {
            self.show_toast("schema 已重新加载", ToastKind::Info);
            // 自动 mtime 重载也可能改 window 字段:对每个被重载的 id 重新评估窗口大小.
            for id in &reloaded {
                self.handle_schema_reload(id);
            }
        }
    }
    /// 应用 dark_theme 到 ctx 的 visuals.幂等(只在 theme_applied=false 时真正调用 set_visuals).
    fn apply_theme(&mut self, ctx: &egui::Context) {
        if self.theme_applied {
            return;
        }
        if self.dark_theme {
            ctx.set_visuals(egui::Visuals::dark());
        } else {
            ctx.set_visuals(egui::Visuals::light());
        }
        self.theme_applied = true;
    }

    /// 渲染 post_save 错误历史窗口.
    fn render_post_save_errors_window(&mut self, ctx: &egui::Context) {
        let total = self.post_save_errors.len();
        let mut open = true;
        let mut clear = false;
        let mut reveal_target: Option<std::path::PathBuf> = None;
        egui::Window::new(format!("错误历史(共 {total} 条)"))
            .collapsible(false)
            .resizable(true)
            .default_width(720.0)
            .default_height(420.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("清空").clicked() {
                        clear = true;
                    }
                    ui.weak("点 X 或 ESC 关闭");
                });
                ui.separator();
                if total == 0 {
                    ui.weak("(暂无错误)");
                    return;
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (i, err) in self.post_save_errors.iter().rev().enumerate() {
                            let num = total - i;
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(format!("#{num}")).strong());
                                    ui.weak(format!("[{}]", err.origin));
                                    ui.label(&err.command);
                                    let exit_text = match err.exit_code {
                                        Some(c) => format!("exit {c}"),
                                        None => "spawn err".to_string(),
                                    };
                                    ui.colored_label(
                                        egui::Color32::from_rgb(200, 60, 60),
                                        exit_text,
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if let Some(log_path) = &err.log_path {
                                                let btn = ui.button("Open log");
                                                if btn.clicked() {
                                                    reveal_target = Some(log_path.clone());
                                                }
                                                btn.on_hover_text(log_path.display().to_string());
                                            }
                                            ui.weak(format_save_time(err.at));
                                        },
                                    );
                                });
                                if !err.stderr.is_empty() {
                                    ui.label(
                                        egui::RichText::new(&err.stderr)
                                            .monospace()
                                            .color(egui::Color32::from_rgb(180, 80, 80)),
                                    );
                                }
                                if !err.stdout.is_empty() {
                                    ui.label(egui::RichText::new(&err.stdout).monospace().weak());
                                }
                            });
                            ui.add_space(4.0);
                        }
                    });
            });
        if let Some(path) = reveal_target {
            if let Err(e) = crate::io::reveal_in_file_manager(&path) {
                self.show_toast_error(format!("打开日志位置失败: {e}"));
            }
        }
        if clear {
            self.post_save_errors.clear();
        }
        self.show_post_save_errors_window = open;
    }

    /// 计算所有 session 中最早需要醒来的时刻.
    /// 综合:
    /// - 顶层 CJK loader 是否就绪
    /// - 任意 session 的 dirty / debounce / schema mtime
    /// - 顶层 toast 剩余时长
    /// - 任意 session 的 repaint_interval
    fn compute_next_repaint(&self) -> Option<Duration> {
        if !self.cjk_loader.is_done() || self.any_post_save_pending {
            return Some(FAST_POLL_INTERVAL);
        }
        let mut next: Option<Duration> = None;
        let mut consider = |d: Duration| {
            next = Some(match next {
                Some(prev) => prev.min(d),
                None => d,
            });
        };
        // 取最早需要醒来的任意 session
        for s in self.sessions.values() {
            if let Some(d) = single_session_repaint_strategy(s) {
                consider(d);
            }
        }
        // 顶层 toast
        if let Some(t) = &self.toast {
            if !t.persistent {
                consider(TOAST_DURATION.saturating_sub(t.shown_at.elapsed()));
            }
        }
        // 顶层 fixed interval
        let active_schema = self.active_session().map(|s| s.schema.clone());
        if let Some(s) = active_schema.as_ref() {
            // manifest.repaint_interval_ms > session.schema.repaint_interval_ms:
            // 用 helper 统一处理.legacy 模式 self.manifest.repaint_interval_ms = None,
            // 行为等同直接走 schema,所以无副作用.
            if let Some(interval) =
                crate::schema::effective_repaint_with_manifest(Some(&self.manifest), s)
            {
                if self.last_repaint_at.elapsed() >= interval {
                    return Some(Duration::ZERO);
                }
                consider(interval - self.last_repaint_at.elapsed());
            }
        }
        // 全局 mtime 检查节流(跨 session 共享一次)
        consider(SCHEMA_CHECK_INTERVAL.saturating_sub(self.last_global_schema_check.elapsed()));
        next
    }

    fn schedule_next_repaint(&self, ctx: &egui::Context) {
        match self.compute_next_repaint() {
            Some(Duration::ZERO) => ctx.request_repaint(),
            Some(d) => ctx.request_repaint_after(d),
            None => {} // 完全 idle
        }
    }
}

/// 单 session 的 repaint 策略:`None` 表示该 session 当前无待办,可暂时 idle.
/// 多 session 模式下,调用方遍历所有 session 取 min.
fn single_session_repaint_strategy(s: &SchemaSession) -> Option<Duration> {
    let mut next: Option<Duration> = None;
    let mut consider = |d: Duration| {
        next = Some(match next {
            Some(prev) => prev.min(d),
            None => d,
        });
    };
    if s.post_save_task_pending {
        consider(FAST_POLL_INTERVAL);
    }
    if s.dirty {
        if s.last_write.elapsed() < s.write_debounce() {
            consider(s.write_debounce() - s.last_write.elapsed());
        } else {
            return Some(Duration::ZERO);
        }
    }
    // session 内不去管全局 toast / 字体 —— 由 ConfigApp::compute_next_repaint 顶层处理.
    consider(SCHEMA_CHECK_INTERVAL.saturating_sub(
        // 这里故意用 0 作 placeholder,因为 mtime 节流由顶层统一节流.
        Duration::ZERO,
    ));
    next
}

/// 渲染帮助 modal
// =============================================================================
// =============================================================================
mod keyboard;
mod menu;
mod modals;
mod sidebar;
mod status_bar;
mod tab_bar;

// (重写后的 compute_next_repaint / schedule_next_repaint / render_post_save_errors_window
//  已在更早的 impl ConfigApp 块内定义 —— 这里是 file 末尾的占位).
