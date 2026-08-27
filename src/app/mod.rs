use crate::info;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui;

use crate::fonts::FontLoader;
use crate::io::{
    PostSaveError, PostSaveSummary, SchemaSource, item_action_post_save,
    load_manifest_with_warning, load_schema_for, load_schema_with_warning, read_output,
    run_post_save_async, save_manifest, write_output,
};
use crate::schema::{
    ConfigSchema, DividerKind, Manifest, ManifestEntry, ManifestError, ReloadPolicy, SaveMode,
    SchemaId, SchemaLoadWarning, SectionKind, effective_auto_save_interval_ms, expand_tilde,
    parse_color,
};
use crate::telemetry::StartupTimings;
use crate::watcher::{WatchTarget, WatcherEvent, WatcherHub};
use indexmap::{IndexMap, IndexSet};

/// 根据 schema.theme 决定 dark_theme 标志.
/// 深色白名单 `"dark"` / `"night"`,其余字符串(含缺省)→ 浅色(用户默认亮色).
pub fn theme_is_dark(schema: &ConfigSchema) -> bool {
    schema
        .theme
        .as_deref()
        .is_some_and(crate::schema::is_dark_theme)
}

use crate::schema::spacing::SpacingScale;

pub fn compute_item_views(
    schema: &ConfigSchema,
) -> std::collections::HashMap<String, crate::schema::ItemResolvedView> {
    let mut out = std::collections::HashMap::new();
    // spacing token:仅当 schema 顶层显式写 `spacing_scale` 时才应用工作区级 token.
    // 未设置(字段为 None)时用 `Md`(= 8 px)占位,但通过 `parse_spacing_scale` 把它降级
    // 为 `None` 走旧 `for_item` 路径,保持 `[0,0,0,0]` 历史行为,
    // 避免零配置用户的默认渲染突然被 8 px padding 撑开.
    let spacing = parse_spacing_scale(schema.spacing_scale.as_deref());
    // motion token 独立传播:`motion.hover_ms` / `easing` 总会进入 view;
    // 若用户未设 motion,hover_ms = 0 即「瞬切」,与历史行为一致.
    let motion = schema.motion_config();
    for item in schema.all_items() {
        let view = match spacing {
            Some(s) => crate::schema::ItemResolvedView::for_item_in_schema(
                item,
                s,
                motion.hover_ms_value(),
                motion.easing_kind(),
            ),
            // 即使 spacing 是 None,motion 也要进 view —— 走 for_item 的 motion_hover_ms=0
            // 路径会让 view 的 motion 字段丢失.这里复用 for_item_in_schema 传 motion,
            // 但 spacing 用 `Md` 占位 + 一个 `use_spacing` 判断来保持旧行为.
            None => crate::schema::ItemResolvedView::for_item_with_motion(
                item,
                motion.hover_ms_value(),
                motion.easing_kind(),
            ),
        };
        out.insert(item.key.clone(), view);
    }
    out
}

pub fn compute_group_views(
    schema: &ConfigSchema,
) -> std::collections::HashMap<String, crate::schema::ItemResolvedView> {
    let mut out = std::collections::HashMap::new();
    let spacing = parse_spacing_scale(schema.spacing_scale.as_deref());
    let motion = schema.motion_config();
    if let Some(groups) = schema.groups.as_ref() {
        for g in groups {
            let view = match spacing {
                Some(s) => crate::schema::ItemResolvedView::for_group_in_schema(
                    g,
                    s,
                    motion.hover_ms_value(),
                    motion.easing_kind(),
                ),
                None => crate::schema::ItemResolvedView::for_group_with_motion(
                    g,
                    motion.hover_ms_value(),
                    motion.easing_kind(),
                ),
            };
            out.insert(g.key.clone(), view);
        }
    }
    out
}

/// 把 schema 顶层 `spacing_scale` 字符串解析为 [`SpacingScale`].
/// 返回 `None` 表示用户未配置工作区级 token(应保留 `[0,0,0,0]` 历史行为).
/// 非法字符串一律静默忽略(返回 `None`),与「未设置」等价,避免零配置用户的
/// 默认渲染被意外撑开.
fn parse_spacing_scale(raw: Option<&str>) -> Option<SpacingScale> {
    let s = raw?.trim().to_ascii_lowercase();
    match s.as_str() {
        "xs" => Some(SpacingScale::Xs),
        "sm" => Some(SpacingScale::Sm),
        "md" => Some(SpacingScale::Md),
        "lg" => Some(SpacingScale::Lg),
        "xl" => Some(SpacingScale::Xl),
        _ => None,
    }
}

use crate::state::{AppState, UndoStack};
use crate::ui::{render_group, render_horizontal_separator, render_item};

/// 顶层 toast 屏幕停留时长(常驻错误 toast 由 `persistent=true` 单独标记,不受此限制).
pub const TOAST_DURATION: Duration = Duration::from_secs(3);

/// H-W-9 修复:`process_watcher_event` 中"自写识别"两个分支的最长保护窗口.
/// 之前 `write_in_progress=true` 期间任何 OutputChanged 事件都被无条件跳过 ——
/// 如果磁盘慢/文件大让 spawn_write 持续超过 30 秒,期间用户在外部编辑器里改 output
/// 文件,Configen 会**静默丢弃**外部修改.类似地,mtime 相等判定过去没有任何最近写盘
/// 时间窗,在 FAT32 / SMB / 其它低精度文件系统(以及 macOS APFS 上同一秒内两次写盘的
/// 巧合)上会把真正外部修改当成自写.
///
/// 30 秒远大于任何本地磁盘写盘在合理 schema 上的耗时(典型 < 1s);超过 30 秒时
/// `write_in_progress` 几乎肯定是被阻塞了,不再当作自写保护,而 log warning + 走
/// 正常 `apply_external_overrides` 路径.
pub const WRITE_IN_PROGRESS_GRACE: Duration = Duration::from_secs(30);

/// H-W-9 修复:同上,mtime 相等判定的最近写盘有效期.
/// 30 秒保证 SPAWN 写盘的窗口与正常用户编辑节奏区分得开 ——
/// 用户在保存几分钟后用编辑器改 output 文件,mtime 相等几乎肯定是真外部修改.
pub const MTIME_EQUAL_GRACE: Duration = Duration::from_secs(30);

/// H-SCHEMA-1 修复:`add_schema_via_dialog` 文件对话框允许的 schema 扩展名.
/// 后端 `parse_schema_with_warnings` 已支持 JSON + TOML(`src/schema/parse.rs:104-127`
/// 按 `source_path` 扩展名分发到 `serde_json::from_str` 或 `toml::from_str`),
/// UI 端 rfd filter 必须同步覆盖两种格式,否则用户在原生 dialog 里切不到 toml schema.
///
/// `pub` 让 `tests/multi_session_test.rs` 内的回归测试能引用同一常量,
/// 避免硬编码两份白名单导致漂移(`pub(crate)` 在 integration test 里不可见).
pub const SCHEMA_FILE_EXTS: &[&str] = &["json", "toml"];

/// 状态栏右侧"错误历史"小红点保留的最大错误条数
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
    /// 当前 schema 文件 mtime(用于检测外部改动).
    /// 启动期读取,每次 schema 自动重载后更新.
    pub schema_mtime: Option<SystemTime>,
    /// 当前 output 文件 mtime(用于兜底轮询检测 output 文件被外部改动).
    /// 启动期读取,Configen 每次成功写盘后更新.
    pub output_mtime: Option<SystemTime>,
    /// 启动期 schema 加载告警(None = 加载成功或无 schema 文件).
    pub schema_load_warning: Option<SchemaLoadWarning>,
    /// post_save 后台线程 → UI 线程的事件通道.每个 session 独立.
    pub post_save_rx: std::sync::mpsc::Receiver<PostSaveSummary>,
    /// 给后台线程 clone 的 Sender.
    pub post_save_tx: std::sync::mpsc::Sender<PostSaveSummary>,
    /// 该 session 是否有尚未消化完的后台任务在飞.
    pub post_save_task_pending: bool,
    /// auto-save 后台写盘任务在飞标记.为 true 时 `flush_if_dirty` 直接跳过,
    /// 等待 `poll_write_results` 消化完当前任务;同时 `last_write` 等
    /// 状态字段在结果回来前不会被修改,避免连续触发重复写盘.
    pub write_in_progress: bool,
    /// auto-save 后台写盘线程 → UI 线程的结果通道.None 表示无在飞任务.
    pub write_rx: Option<std::sync::mpsc::Receiver<crate::io::WriteResult>>,
    /// schema 5s mtime 兜底重载在飞标记.为 true 时不再 spawn 新 reload,
    /// 避免在同一个 mtime 变化点重复读盘 + parse.
    pub schema_reload_in_progress: bool,
    /// H-IO-4:`schema` 被成功 update(从 disk reload / open_schema_with_path 等)时
    /// 自增.spawn_write_job 在 spawn 时快照当时的 `schema_epoch` 写进 WriteResult;
    /// poll_write_results 收到 WriteResult 时若发现 `schema_epoch` 与当前不一致,
    /// 视为"重载 race"——丢弃该 WriteResult(不更新 `last_save_at` / `output_mtime` /
    /// 不跑 post_save),防止旧 schema state 把新 schema 期间用户编辑覆盖回磁盘.
    pub schema_epoch: u64,
    /// run_action 弹出的 pending toast(浅蓝 Info,"正在执行: <label>").
    /// SchemaSession 没有顶层 toast 字段,由 ConfigApp::run_action 包装层
    /// 取走这个值后 push 到 self.toast,避免和 success toast 抢.
    pub pending_toast: Option<Toast>,
    pub item_views: std::collections::HashMap<String, crate::schema::ItemResolvedView>,
    pub group_views: std::collections::HashMap<String, crate::schema::ItemResolvedView>,
}

/// 用户点过 `ItemAction.confirm = true` 按钮后,等待在弹窗里"确认"的请求.
/// 由 ui 层写入,app 在 `poll_action_confirms` 里搬到 `pending_action_confirms`
/// 然后由 modal 层渲染.
#[derive(Debug, Clone)]
pub struct PendingActionConfirm {
    pub item_key: String,
    pub action_idx: usize,
    /// 在弹窗里展示的提示文本(用户写入的 confirm_message 或默认).
    pub message: String,
    /// 按钮 label — 弹窗标题里用,让用户知道点的是哪个按钮.
    pub action_label: String,
}

/// schema 5s mtime 兜底重载后台线程 → UI 线程的结果.
/// `Ok(new_schema)` 包含重新 parse 后的 `ConfigSchema`;`Err(msg)` 是 IO 错误.
/// UI 线程 poll 时消化结果 → 写回 `session.schema` / `state` / `schema_mtime`,
/// 并按既有逻辑弹 "schema 已重新加载" toast.
#[derive(Debug)]
pub struct SchemaReloadResult {
    pub id: SchemaId,
    pub path: PathBuf,
    pub outcome: Result<ConfigSchema, String>,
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
    /// 待用户确认的危险 action 队列.每条 (item_key, action_idx, message)
    /// 都会被 `modals::render_action_confirm` 渲染为独立确认弹窗.
    /// 用户点"确认" → 调 `run_action`;点"取消" → 直接移除.
    pub pending_action_confirms: Vec<PendingActionConfirm>,
    /// ROUND-3a UX-1:从 manifest 移除 schema 时,如果对应 session 有未保存编辑,
    ///   不直接 close_tab + retain + save_manifest(会静默丢弃用户的本地输入),
    ///   而是把 schema id push 到这里 → `modals::render_remove_schema_confirm` 弹
    ///   二次确认.确认后调 `confirm_remove_schema_from_manifest` 才真正写盘.
    pub pending_schema_removals: Vec<SchemaId>,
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
    /// 与 `last_global_schema_check` 同节流窗口(5s),但独立计时:
    /// 防止 `check_schema_reload_all_sessions` 每 5s 重置时间戳,
    /// 抢走 `check_output_reload_all_sessions` 的 mtime 比对窗口.
    pub last_global_output_check: Instant,
    /// 后台加载字体的句柄(启动期异步,update() 开头 poll).
    /// 字段名沿用 `cjk_loader` 以最小化 git diff,内部实际承载用户字体 + CJK fallback.
    pub cjk_loader: FontLoader,
    /// 启动期从 `manifest.font` / 首个 schema 的 `schema.font` 解析出的用户字体配置.
    /// 同步用于传给 `FontLoader` 和在主循环里应用 `default_size` / `default_color`.
    pub user_font: Option<crate::schema::FontConfig>,
    /// `user_font.default_color` 经 `parse_color` 解析后的 `egui::Color32`,
    /// 在 `App::ui` 里被算一次后传给所有 `render_item` 调用.
    pub label_color_fallback: Option<egui::Color32>,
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
    /// 上一次要求 eframe 设置过的窗口最小尺寸.同 previous_window_size 的"首次不发"约定.
    pub previous_min_size: Option<(f32, f32)>,
    /// 上一次要求 eframe 设置过的窗口 resizable 状态.
    pub previous_resizable: Option<bool>,
    /// 上一次要求 eframe 设置过的窗口置顶状态.
    pub previous_always_on_top: Option<bool>,
    /// 已应用过的窗口标题.
    pub previous_title: Option<String>,
    /// 启动期 preset 位置(待首帧 monitor_size 推导屏幕坐标后塞进 pending_viewport_cmds).
    /// None 表示"启动期没有显式 preset"——可能是 xy 模式(已在 main.rs 处理)
    /// 或用 OS 默认(Center / 都不写).
    pub startup_window_preset: Option<crate::schema::WindowPositionPreset>,
    /// 待发送给 eframe 的 viewport 命令队列(在 `ui()` 入口用 ctx.send_viewport_cmd 消费).
    /// 用于在切换 schema 时调整窗口大小,因为发命令需要 `egui::Context`,
    /// 但 `ConfigApp::activate()` 等方法只在 ui 上下文外被调用.
    pub pending_viewport_cmds: Vec<egui::ViewportCommand>,
    /// 启动阶段各阶段耗时统计.普通用户不需要关心,主要用于性能回归对比.
    pub startup_timings: StartupTimings,
    /// [`WatcherHub`]:所有 FS 事件的唯一入口.持有一个 [`crate::watcher::WatcherHub`],
    /// 内部用 [`notify::RecommendedWatcher`] 在后台线程推送事件.
    pub watcher: WatcherHub,
    /// output 文件被外部改动、但当前 session 处于 dirty 状态时,等待用户在状态栏点
    /// "Reload from disk" 确认的 session 集合.键是 SchemaId,值是 output 文件路径(供后续读取).
    pub pending_external_changes: std::collections::HashMap<SchemaId, PathBuf>,
    /// schema 5s mtime 兜底重载在飞任务:键是 SchemaId,值是后台线程的结果通道.
    /// mtime 变化 spawn 一路 → 收到结果后从 map 中移除,并把结果应用到对应 session.
    pub schema_reload_rxs:
        std::collections::HashMap<SchemaId, std::sync::mpsc::Receiver<SchemaReloadResult>>,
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
///
/// 本地时区偏移通过 [`std::sync::OnceLock`] 缓存,避免每帧调
/// `current_local_offset()`(macOS/Linux 上是 fopen /etc/localtime 的 syscall).
/// TZ 在 app 启动后不会改变,缓存安全.
fn format_save_time(t: SystemTime) -> String {
    use time::OffsetDateTime;
    use time::macros::format_description;
    let dur = t.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let Ok(dt) = OffsetDateTime::from_unix_timestamp(dur.as_secs() as i64) else {
        return "?".into();
    };
    let offset = *LOCAL_OFFSET
        .get_or_init(|| time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC));
    let local = dt.to_offset(offset);
    let fmt = format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
    local.format(&fmt).unwrap_or_else(|_| "?".into())
}

static LOCAL_OFFSET: std::sync::OnceLock<time::UtcOffset> = std::sync::OnceLock::new();

/// legacy_id:SchemaSession 唯一标识.manifest 模式下未启用.
pub const LEGACY_SCHEMA_ID: &str = "legacy";

/// SchemaSession 构造辅助函数.给定一个 manifest entry,读出 schema/state/source/output_path.
/// 返回 `(SchemaSession, Option<SchemaLoadWarning>)`;warning 表示该 schema 加载时的告警.
/// `do_write` 的执行结果 — 显式区分"没有 output_path"和"写盘失败"。
///
/// 之前用 `Option<anyhow::Error>` 表示,`None` 同时表达了"成功"和"无需写",
/// 调用方只能靠 `last_save_at` 推断,语义不清。
#[derive(Debug)]
pub enum DoWriteOutcome {
    /// 没有 output_path,本次什么都没做。
    NoPath,
    /// 成功写盘,落盘时间作为 payload。
    Wrote(SystemTime),
    /// 写盘失败,anyhow 错误作为 payload。
    Failed(anyhow::Error),
}

impl SchemaSession {
    /// 同时清空 `state.dirty` / `Session.dirty` / `manual_pending` 三个标志。
    /// 在 do_write 成功、external reseed、accept_external_output_for
    /// 等"清空所有未保存标记"的入口处统一调用,避免三态不一致。
    pub fn clear_all_dirty(&mut self) {
        self.state.clear_dirty();
        self.dirty = false;
        self.manual_pending = false;
    }
}

impl SchemaSession {
    /// 构造辅助函数:已知 schema + source + output_path + state,创建完整的 session。
    /// 集中 mtime / channel / dirty 初值等"启动期一次性"的设定,
    /// 让 `from_manifest_entry` 与 legacy 启动块共享同一构造逻辑。
    pub fn new_with_state(
        schema: ConfigSchema,
        source: SchemaSource,
        output_path: Option<PathBuf>,
        state: AppState,
    ) -> Self {
        let dirty_at_start = schema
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
        // output_mtime:启动期一次性读取(若有 output_path)。
        let output_mtime = output_path.as_ref().and_then(|p| crate::io::read_mtime(p));
        let item_views = compute_item_views(&schema);
        let group_views = compute_group_views(&schema);
        Self {
            schema,
            state,
            source,
            output_path,
            dirty: dirty_at_start,
            manual_pending: false,
            last_write: Instant::now() - default_write_debounce(),
            last_save_at: None,
            last_save_error: None,
            undo_stack: UndoStack::new(),
            schema_mtime,
            output_mtime,
            schema_load_warning: None,
            post_save_rx: rx,
            post_save_tx: tx,
            post_save_task_pending: false,
            write_in_progress: false,
            write_rx: None,
            schema_reload_in_progress: false,
            schema_epoch: 0,
            pending_toast: None,
            item_views,
            group_views,
        }
    }

    pub fn from_manifest_entry(entry: &ManifestEntry) -> (Self, Option<SchemaLoadWarning>) {
        let path = expand_tilde(&entry.path);
        let (schema, source, warn) = load_schema_for(&path);
        // ROUND-3a BUG-4:canonicalize 让后续 watcher event 匹配能命中.
        //   启动时 output.path 一般已存在 → canonicalize 成功;若文件尚不存在
        //   (用户第一次启动,还没写过 output),canonicalize 退回原 path,
        //   等 do_write 成功后会在 poll_write_results 里再 canonicalize 一次.
        let output_path = schema
            .output
            .as_ref()
            .map(|o| crate::watcher::canonicalize_path(&o.path));
        // state 计算:在磁盘存在 output 时优先用其 values,否则走 schema default.
        let state = match &source {
            SchemaSource::File(p) if p.is_file() => match &schema.output {
                Some(cfg) if cfg.path.is_file() => {
                    match crate::io::read_output(&cfg.path, &schema, cfg.format) {
                        Ok(overrides) => {
                            info!(
                                "从 {} 读取已有 values({} 个 key)",
                                cfg.path.display(),
                                overrides.len()
                            );
                            AppState::from_schema_with_overrides(&schema, &overrides)
                        }
                        Err(e) => {
                            info!("读取 {} 失败: {e},使用 schema default", cfg.path.display());
                            AppState::from_schema(&schema)
                        }
                    }
                }
                _ => AppState::from_schema(&schema),
            },
            _ => AppState::from_schema(&schema),
        };
        let mut session = Self::new_with_state(schema, source, output_path, state);
        session.schema_load_warning = warn.clone();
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
        // 已有后台写盘任务在飞:本次跳过,等 poll_write_results 消化.
        // 避免同 session 并发两路写盘,后启动的可能在前一个之前完成,
        // 导致 mtime / last_save_at 顺序错乱.
        if self.write_in_progress {
            return;
        }
        if !self.dirty {
            return;
        }
        let debounce = self.write_debounce();
        if self.last_write.elapsed() < debounce {
            return;
        }
        self.spawn_write();
    }

    /// 收集写盘所需的可克隆数据,在 std::thread 中跑 `write_output`,
    /// 通过 `write_rx` 把 [`crate::io::WriteResult`] 发回 UI 线程.
    /// 失败 / 没有 output_path 仍同步清 dirty,与原 `do_write` NoPath 行为一致.
    fn spawn_write(&mut self) {
        let Some(path) = self.output_path.clone() else {
            self.clear_all_dirty();
            return;
        };
        let create_parents = self
            .schema
            .output
            .as_ref()
            .map(|o| o.create_parents)
            .unwrap_or(true);
        let format = self
            .schema
            .output
            .as_ref()
            .map(|o| o.format)
            .unwrap_or_default();
        let post_save = self
            .schema
            .post_save
            .clone()
            .filter(|cfg| cfg.enabled && !cfg.commands.is_empty());
        let schema = self.schema.clone();
        // ROUND-4 PERF-3:state.values 现在是 Arc<HashMap>,`Arc::clone` 是
        //   原子引用计数,免去原 HashMap 深克隆.
        let state_values = std::sync::Arc::clone(&self.state.values);
        // H-IO-4:快照当前 schema_epoch,后台写盘完成后由 UI 端比对,
        // 若已被新 schema reload 顶掉则丢弃 WriteResult(防止旧 schema state
        // 写盘覆盖新 schema 期间的用户编辑).
        let schema_epoch = self.schema_epoch;
        let (tx, rx) = std::sync::mpsc::channel();
        crate::io::spawn_write_job(
            path,
            schema,
            state_values,
            create_parents,
            format,
            post_save,
            schema_epoch,
            tx,
        );
        self.write_rx = Some(rx);
        self.write_in_progress = true;
    }

    /// 轮询后台写盘线程的完成事件.返回 `DoWriteOutcome`:
    /// - `NoPath` 表示当前没有在飞任务,或任务还在跑(没结果).
    /// - `Wrote` / `Failed` 表示任务已完成,状态已更新.
    ///
    /// 调用方在 UI 帧里 poll 一次即可.同一 session 同一时刻最多一个在飞任务.
    pub fn poll_write_results(&mut self) -> DoWriteOutcome {
        if !self.write_in_progress {
            return DoWriteOutcome::NoPath;
        }
        let Some(rx) = self.write_rx.as_ref() else {
            self.write_in_progress = false;
            return DoWriteOutcome::NoPath;
        };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return DoWriteOutcome::NoPath,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                // 后台线程异常退出(panic / 早退).视作一次失败,
                // 让 dirty 保留以便下次 retry;但 in_progress 必须清掉.
                //
                // 之前只有 `Failed` 一条返回路径,Disconnected 默默吞错:
                // 用户在 UI 上看不到任何"已尝试写盘但失败"的反馈.
                // 这里把"写盘线程异常断开"也写进 `last_save_error`,
                // 让 `poll_write_results_all_sessions` 拿到 Failed 后能弹持久 toast.
                // spawn_write_job 现在用 catch_unwind 把 panic 转成正常 Err 送出,
                // 大部分 panic 不会走到这里;走这里只剩 catch_unwind 没覆盖的边缘退出.
                self.write_in_progress = false;
                self.write_rx = None;
                let msg = "写盘线程异常断开(后台未送出结果)".to_string();
                self.last_save_error = Some(msg.clone());
                return DoWriteOutcome::Failed(anyhow::anyhow!(msg));
            }
        };
        self.write_in_progress = false;
        self.write_rx = None;
        let now = SystemTime::now();
        // H-IO-4 修复:schema epoch race.
        //   spawn_write_job 在 spawn 时快照 `self.schema_epoch` 写进 WriteResult.
        //   若后台写盘飞行的同时 schema 已被新版本 reload(外部编辑器 / 重载按钮),
        //   self.schema_epoch 已自增,该 WriteResult 对应的旧 schema state 与当前
        //   UI 不一致 — 若继续 apply 它的 outcome,会把旧 state 写回磁盘覆盖
        //   用户编辑过的字段.直接丢弃:不清 dirty(让新 schema 期间的后续编辑触发
        //   新的 spawn),不更新 output_mtime,不跑 post_save.
        if result.schema_epoch != self.schema_epoch {
            crate::info!(
                "poll_write_results: 丢弃 schema_epoch 不一致的 WriteResult \
                 (spawn={}, current={}). 后台写盘期间 schema 已被 reload,\
                 apply 该结果会把旧 schema state 覆盖到磁盘.",
                result.schema_epoch,
                self.schema_epoch,
            );
            self.last_save_error = Some(format!(
                "后台写盘已被新 schema 取代(epoch {} != {}),不覆盖磁盘",
                result.schema_epoch, self.schema_epoch
            ));
            // ROUND-3a BUG-5:即使 epoch 不一致,后台的写盘本身已经成功落盘,
            //   磁盘上的 mtime 就是我们刚写入的版本.如果不更新 self.output_mtime,
            //   下一帧 check_output_reload_all_sessions 会发现磁盘 mtime != session.output_mtime
            //   → 触发一个"output 被外部修改"的伪报警.
            //   从 result.outcome 里 peek 出 Ok 的 mtime 同步即可,不读盘,免一次 syscall.
            if let Ok(Some(mtime)) = result.outcome.as_ref() {
                self.output_mtime = Some(*mtime);
            }
            return DoWriteOutcome::Failed(anyhow::anyhow!(
                "schema 已被新版本取代,后台写盘不覆盖磁盘"
            ));
        }
        match result.outcome {
            Ok(mtime) => {
                self.clear_all_dirty();
                self.last_write = Instant::now();
                self.last_save_at = Some(mtime.unwrap_or(now));
                self.last_save_error = None;
                self.output_mtime = mtime;
                if let Some(cfg) = result.post_save {
                    run_post_save_async(
                        cfg,
                        result.path.clone(),
                        self.post_save_tx.clone(),
                        "post_save".to_string(),
                        None,
                        None,
                        None,
                    );
                    self.post_save_task_pending = true;
                }
                DoWriteOutcome::Wrote(mtime.unwrap_or(now))
            }
            Err(msg) => {
                self.last_save_error = Some(msg.clone());
                DoWriteOutcome::Failed(anyhow::anyhow!(msg))
            }
        }
    }

    /// 立即写盘。返回 `DoWriteOutcome` 显式区分 NoPath / Wrote / Failed 三种结果。
    pub fn do_write(&mut self) -> DoWriteOutcome {
        let Some(path) = self.output_path.clone() else {
            // 没有 output_path 时清 dirty:之前 mark_dirty 把它置位,现在无目标可写,
            // 与"写成功"语义不同,但 UI 不再显示"未保存"标记。
            self.clear_all_dirty();
            return DoWriteOutcome::NoPath;
        };
        // 直接调 write_output,不再构建一次性 OutputConfig(原代码为了传
        // create_parents 而拼一个完整 OutputConfig 再丢掉,4 次 schema.output
        // map/unwrap_or 在每帧调用时浪费)。save_mode / auto_save_interval_ms
        // / reload_policy 在构造期已固化到 schema.output,无需再次读取。
        let create_parents = self
            .schema
            .output
            .as_ref()
            .map(|o| o.create_parents)
            .unwrap_or(true);
        let format = self
            .schema
            .output
            .as_ref()
            .map(|o| o.format)
            .unwrap_or_default();
        match write_output(&path, &self.schema, &self.state, create_parents, format) {
            Ok(()) => {
                self.clear_all_dirty();
                self.last_write = Instant::now();
                self.last_save_at = Some(SystemTime::now());
                self.last_save_error = None;
                // 写盘后立刻读 mtime,避免后续轮询误把"我们自己写的"当成"外部改动".
                self.output_mtime = crate::io::read_mtime(&path);
                // ROUND-3a BUG-4 续:首次写盘后文件才在磁盘上"真正存在",
                //   启动期 canonicalize 会失败(文件尚不存在 → 退回原 path).
                //   现在文件存在了,重新 canonicalize 让 watcher event 与
                //   session.output_path 严格匹配,避免后续 5s mtime 兜底。
                let canonical = crate::watcher::canonicalize_path(&path);
                if canonical != path {
                    self.output_path = Some(canonical);
                }
                if let Some(cfg) = self.schema.post_save.clone()
                    && cfg.enabled
                    && !cfg.commands.is_empty()
                {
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
                DoWriteOutcome::Wrote(SystemTime::now())
            }
            Err(e) => {
                self.last_save_error = Some(format!("{e}"));
                DoWriteOutcome::Failed(anyhow::anyhow!(e.short()))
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
        // 必须传 path:仅当扩展名是 .toml 时 parse_schema_with_warnings 才会走 TOML
        // 分派.无 path 的便捷包装 parse_schema 永远按 JSON 解析,会让 TOML 重载
        // 退化为 default_schema().详见 plan/schema-json-toml-bug.
        let new_schema = crate::schema::parse_schema_with_warnings(&raw, Some(&path)).0;
        self.schema = new_schema;
        self.state.retain_for_schema(&self.schema);
        self.schema_mtime = crate::io::read_mtime(&path);
        self.mark_dirty();
        Ok(())
    }

    /// 重建 [`Self::item_views`] 与 [`Self::group_views`],直接由 `schema` 重新计算.
    /// 公开是为了让测试 / 外部调用在 schema 改动后强制 refresh,避免脏读.
    /// 正常路径:schema 重载走 `reload_schema_from_disk`,初始化走 `new_with_state`,
    /// 都不需要显式调用.
    pub fn refresh_views(&mut self) {
        self.item_views = compute_item_views(&self.schema);
        self.group_views = compute_group_views(&self.schema);
    }

    /// 是否有未保存的修改(auto_save / manual 任一模式都算).
    /// `apply_external_overrides` 与 UI 上"Reload from disk"按钮都看这个 flag.
    pub fn has_unsaved_changes(&self) -> bool {
        self.state.is_dirty() || self.dirty || self.manual_pending
    }

    /// 把 `overrides` 应用到内存 state(用于反向 reload).
    /// - `has_unsaved_changes() == false`:直接 reseed state 并返回 true.
    /// - 本地有未保存编辑:不改 state,返回 false(调用方应排队到
    ///   `ConfigApp::pending_external_changes`,由用户在状态栏点"
    ///   Reload from disk" 按钮确认).
    pub fn apply_external_overrides(
        &mut self,
        overrides: &std::collections::HashMap<String, serde_json::Value>,
    ) -> bool {
        if self.has_unsaved_changes() {
            return false;
        }
        self.state = AppState::from_schema_with_overrides(&self.schema, overrides);
        // Reseed 视为"已同步到磁盘",统一清三态避免下次外部变更误判 dirty.
        self.clear_all_dirty();
        true
    }

    pub fn open_output_dialog(&mut self) -> Option<PathBuf> {
        // ROUND-3a BUG-2:`add_filter` 写死 JSON 会让 schema 声明 `output.format = "toml"`
        //   时,用户在原生 dialog 切不到 toml,只能键入 toml 名字但 filter 显示的是 JSON
        //   label — 错位且与 schema intent 不一致.沿用 SCHEMA_FILE_EXTS 的同款思路,
        //   按 schema 的 output.format 动态选 filter.
        let format = self
            .schema
            .output
            .as_ref()
            .map(|o| o.format)
            .unwrap_or_default();
        let (filter_name, filter_exts): (&str, &[&str]) = match format {
            crate::schema::OutputFormat::Toml => ("TOML", &["toml"]),
            crate::schema::OutputFormat::Json => ("JSON", &["json"]),
        };
        let mut dlg = rfd::FileDialog::new().add_filter(filter_name, filter_exts);
        if let Some(p) = &self.output_path {
            if let Some(parent) = p.parent() {
                dlg = dlg.set_directory(parent);
            }
            if let Some(name) = p.file_name() {
                dlg = dlg.set_file_name(name.to_string_lossy().into_owned());
            }
        }
        let path = dlg.save_file()?;
        // ROUND-3a BUG-4:canonicalize 选中的路径,使后续 `process_watcher_event` 的
        //   `op == canonical` 匹配能命中(FSEvents 给的是 canonical 形式).
        //   文件不存在时 canonicalize 失败(用户可能正在新建),退回原路径 —
        //   这种情况下 watcher 匹配本来就退化到 5s mtime 兜底,不影响功能.
        let canonical = crate::watcher::canonicalize_path(&path);
        self.output_path = Some(canonical);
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
        if (self.dirty || self.manual_pending)
            && let DoWriteOutcome::Failed(_) = self.do_write()
        {
            return Err("写入失败".into());
        }
        let Some(item) = self.schema.configs.iter().find(|i| i.key == item_key) else {
            return Err(format!("未找到 item: {item_key}"));
        };
        let Some(action) = item.actions.as_ref().and_then(|a| a.get(action_idx)) else {
            return Err(format!("未找到 action: {item_key}[{action_idx}]"));
        };
        let label = action.label.clone();
        let pending_text =
            crate::schema::trimmed_or_default(action.pending_text.as_deref(), || {
                format!("正在执行: {}", action.label)
            });
        let pending_bg = parse_color(&crate::schema::trimmed_or_default(
            action.pending_background.as_deref(),
            || crate::schema::DEFAULT_PENDING_BACKGROUND.to_string(),
        ));
        let success_text =
            crate::schema::trimmed_or_default(action.success_text.as_deref(), || {
                format!("已完成: {}", action.label)
            });
        let success_bg =
            crate::schema::trimmed_or_default(action.success_background.as_deref(), || {
                crate::schema::DEFAULT_SUCCESS_BACKGROUND.to_string()
            });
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
        let t_total_start = Instant::now();
        let mut timings = StartupTimings::default();

        // Stage 2:加载 manifest(或在 legacy 模式下加载 schema).
        // 耗时主要来自磁盘 IO + JSON 解析,5kB schema 通常 < 5ms 但首次冷启动可达 50ms+.
        // 必须先拿到 manifest 才能确定用户字体配置(`manifest.font` 或首个 schema.font).
        let t_schema_start = Instant::now();
        let (manifest_opt, manifest_warning, loaded_path) = load_manifest_with_warning();
        if let Some(w) = &manifest_warning {
            info!("[启动告警] manifest: {}", w.short());
        }
        timings.schema_load = t_schema_start.elapsed();

        // Stage 1(逻辑上后置):根据 manifest / 首个 schema 解析 user_font.
        // 优先级:`manifest.font` > 首个 active session 的 `schema.font` > None.
        // 注意:这里只在 manifest 模式下能拿到 schema 列表;legacy 模式要等
        // start_in_legacy_mode 拿到 schema 后再设置.为统一处理,我们在两路
        // 启动后再用 `resolve_user_font` 在 ConfigApp 上覆盖一次.
        let user_font = resolve_user_font_from_manifest(&manifest_opt);

        // Stage 1 真正发生:后台字体 spawn(异步,与其他阶段并行).
        let t_font_start = Instant::now();
        let cjk_loader = FontLoader::spawn(user_font);
        timings.cjk_font_spawn = t_font_start.elapsed();

        // Stage 3~6:分流到 start_with_manifest / start_in_legacy_mode,
        // 它们内部继续填 timings(state_init / derived / struct_init / first_flush).
        let mut app = if let Some(manifest) = manifest_opt {
            // loaded_path 在 manifest_opt 为 Some 时一定也是 Some(见 io.rs 实现约定)
            let loaded = loaded_path.expect("manifest 加载成功时必有路径");
            Self::start_with_manifest(manifest, manifest_warning, loaded, cjk_loader, &mut timings)
        } else {
            Self::start_in_legacy_mode(manifest_warning, cjk_loader, &mut timings)
        };
        // legacy 模式下首 schema 在 start_in_legacy_mode 内部加载,
        // 如果还没解析到 user_font(manifest 不存在 + legacy),这里补一次.
        if app.user_font.is_none()
            && let Some(s) = app.sessions.values().next()
            && let Some(f) = s.schema.font.clone()
        {
            app.user_font = Some(f.clone());
            app.label_color_fallback = f
                .default_color
                .as_deref()
                .and_then(crate::schema::parse_color);
        }
        timings.total = t_total_start.elapsed();
        app.startup_timings = timings;

        /// 解析启动期 user_font.优先级:
        /// 1. `manifest.font` (Some 直接覆盖)
        /// 2. manifest 中第一个 schema 路径对应的 `schema.font`(异步加载才能拿到,
        ///    这里只能看 manifest 列表里是否已 inline 有 font 字段).
        ///
        /// 注意:此函数只能拿到 manifest 顶层信息和 manifest 内嵌的 `ManifestEntry`,
        /// 真实 schema 文件的 `font` 字段在 start_with_manifest / start_in_legacy_mode
        /// 异步加载完 schema 文件后才会被解析,因此这里只能取「manifest 自身」的 font.
        fn resolve_user_font_from_manifest(
            manifest_opt: &Option<crate::schema::Manifest>,
        ) -> Option<crate::schema::FontConfig> {
            let m = manifest_opt.as_ref()?;
            if let Some(f) = m.font.clone() {
                return Some(f);
            }
            // 注:这里只能解析 manifest 自身的 font;真实 schema 文件的 font
            // 字段在 start_with_manifest / start_in_legacy_mode 异步加载完后,
            // 由调用方再补一次(见 ConfigApp::new 末尾的 legacy 补全逻辑).
            None
        }

        info!(
            "[启动] legacy_mode={} tabs={} sessions={} timings=[{}]",
            app.legacy_mode,
            app.open_tabs.len(),
            app.sessions.len(),
            app.startup_timings.format_summary(),
        );
        app
    }

    /// 多 session 模式启动.
    fn start_with_manifest(
        manifest: Manifest,
        manifest_warning: Option<ManifestError>,
        loaded_path: PathBuf,
        cjk_loader: FontLoader,
        timings: &mut StartupTimings,
    ) -> Self {
        // state_init 在 manifest 模式下基本为 0(只有 IndexMap / IndexSet 的空分配),
        // 与 legacy 模式合并到 struct_init 里更直观.
        let t_state_start = Instant::now();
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
        timings.state_init = t_state_start.elapsed();
        let t_struct_start = Instant::now();
        let mut app = Self {
            manifest,
            sessions,
            open_tabs,
            active,
            legacy_mode: false,
            manifest_warning,
            manifest_loaded_path: Some(loaded_path),
            toast: None,
            pending_action_confirms: Vec::new(),
            pending_schema_removals: Vec::new(),
            show_help: false,
            dark_theme: false,
            theme_applied: false,
            last_repaint_at: Instant::now(),
            last_global_schema_check: Instant::now(),
            last_global_output_check: Instant::now(),
            cjk_loader,
            user_font: None,
            label_color_fallback: None,
            post_save_errors: std::collections::VecDeque::new(),
            show_post_save_errors_window: false,
            any_post_save_pending: false,
            previous_window_size: None,
            previous_min_size: None,
            previous_resizable: None,
            previous_always_on_top: None,
            previous_title: None,
            pending_viewport_cmds: Vec::new(),
            startup_window_preset: None,
            // 失败一律走 empty():不创建 notify 后台线程,所有 watch/unwatch 返回 Err,
            // 但 UI 的 5s mtime 兜底轮询仍能 reload schema.
            // 启动 watcher hub(失败退化到 empty 模式,5s mtime 兜底轮询接管).
            watcher: WatcherHub::new_or_empty(),
            pending_external_changes: std::collections::HashMap::new(),
            schema_reload_rxs: std::collections::HashMap::new(),
            // manifest 模式构造时其他阶段已先并行填好;只有 struct_init 真正串行写入.
            startup_timings: *timings,
        };
        timings.struct_init = t_struct_start.elapsed();
        // derived:dark_theme / window title 是从已构造好的 app 派生,放最后.
        let t_derived_start = Instant::now();
        if let Some(id) = app.active.clone()
            && let Some(s) = app.sessions.get(&id)
        {
            app.dark_theme =
                crate::schema::theme_is_dark_with_manifest(Some(&app.manifest), &s.schema);
        }
        app.queue_window_title_change(&app.current_window_title());
        // 启动期 preset 位置:首帧 monitor_size 可用时再发 OuterPosition.
        // 仅当 schema 显式给出 preset 时记录;xy 模式由 main.rs 在 NativeOptions 阶段处理.
        app.startup_window_preset = app
            .first_schema_or_default()
            .window
            .as_ref()
            .and_then(|w| w.position);
        timings.derived = t_derived_start.elapsed();
        // manifest 模式不在启动期写盘:first_flush 保持 0.
        timings.first_flush = Duration::ZERO;
        app.startup_timings = *timings;
        app
    }

    /// legacy 模式启动.
    fn start_in_legacy_mode(
        manifest_warning: Option<ManifestError>,
        cjk_loader: FontLoader,
        timings: &mut StartupTimings,
    ) -> Self {
        // state_init 涵盖 schema 应用 → AppState → theme 判断 / mtime 检查 / channel 创建.
        let t_state_start = Instant::now();
        let (schema, source, schema_load_warning) = load_schema_with_warning();
        // legacy 模式:self.manifest 是 Manifest::empty() (theme/title/repaint 均为 None),
        // 等价于 helper 不干预,这里直接走 schema 即可.
        let dark_theme = theme_is_dark(&schema);
        // ROUND-3a BUG-4:见 `from_manifest_entry` 同款注释 — canonicalize 让
        //   watcher event 匹配能命中.
        let output_path = schema
            .output
            .as_ref()
            .map(|o| crate::watcher::canonicalize_path(&o.path));
        let state = AppState::from_schema(&schema);
        let mut session = SchemaSession::new_with_state(schema, source, output_path, state);
        session.schema_load_warning = schema_load_warning;
        timings.state_init = t_state_start.elapsed();
        let t_struct_start = Instant::now();
        let mut sessions = IndexMap::new();
        sessions.insert(LEGACY_SCHEMA_ID.to_string(), session);
        let mut open_tabs = IndexSet::new();
        open_tabs.insert(LEGACY_SCHEMA_ID.to_string());
        let app = Self {
            manifest: Manifest::empty(),
            sessions,
            open_tabs,
            active: Some(LEGACY_SCHEMA_ID.to_string()),
            legacy_mode: true,
            manifest_warning,
            manifest_loaded_path: None,
            toast: None,
            pending_action_confirms: Vec::new(),
            pending_schema_removals: Vec::new(),
            show_help: false,
            dark_theme,
            theme_applied: false,
            last_repaint_at: Instant::now(),
            last_global_schema_check: Instant::now(),
            last_global_output_check: Instant::now(),
            cjk_loader,
            user_font: None,
            label_color_fallback: None,
            post_save_errors: std::collections::VecDeque::new(),
            show_post_save_errors_window: false,
            any_post_save_pending: false,
            previous_window_size: None,
            previous_min_size: None,
            previous_resizable: None,
            previous_always_on_top: None,
            previous_title: None,
            pending_viewport_cmds: Vec::new(),
            startup_window_preset: None,
            // 失败一律走 empty():不创建 notify 后台线程,所有 watch/unwatch 返回 Err,
            // 但 UI 的 5s mtime 兜底轮询仍能 reload schema.
            // 启动 watcher hub(失败退化到 empty 模式,5s mtime 兜底轮询接管).
            watcher: WatcherHub::new_or_empty(),
            pending_external_changes: std::collections::HashMap::new(),
            schema_reload_rxs: std::collections::HashMap::new(),
            startup_timings: *timings,
        };
        timings.struct_init = t_struct_start.elapsed();
        // legacy 模式下派生计算只有 dark_theme,已在 state_init 内一并完成,
        // 这里仍测一次以保证 format_summary 字段稳定.
        let t_derived_start = Instant::now();
        timings.derived = t_derived_start.elapsed();
        // 启动期 preset 位置:首帧 monitor_size 可用时再发 OuterPosition.
        let mut app = app;
        app.startup_window_preset = app
            .first_schema_or_default()
            .window
            .as_ref()
            .and_then(|w| w.position);
        // first_flush:legacy + auto 模式 + output 已配置 → 启动期立即写盘.
        let t_flush_start = Instant::now();
        if let Some(s) = app.sessions.get_mut(LEGACY_SCHEMA_ID)
            && s.dirty
            && s.output_path.is_some()
        {
            s.force_flush_now();
        }
        timings.first_flush = t_flush_start.elapsed();
        app.startup_timings = *timings;
        app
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
        self.register_session_watchers(id);
        Ok(())
    }

    /// 激活 session.
    pub fn activate(&mut self, id: &str) {
        if self.legacy_mode {
            return;
        }
        if let Err(e) = self.ensure_session(id) {
            notifications::show_toast_error(self, e);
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
            .map(|s| crate::schema::theme_is_dark_with_manifest(Some(&self.manifest), &s.schema))
            .unwrap_or(false);
        self.theme_applied = false;
        self.queue_window_size_change(&target_window);
        self.queue_window_min_size_change(&target_window);
        self.queue_window_resizable_change(&target_window);
        self.queue_window_always_on_top_change(&target_window);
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
                        crate::schema::theme_is_dark_with_manifest(Some(&self.manifest), &s.schema)
                    })
                    .unwrap_or(false);
                self.theme_applied = false;
                self.queue_window_size_change(&target_window);
                self.queue_window_min_size_change(&target_window);
                self.queue_window_resizable_change(&target_window);
                self.queue_window_always_on_top_change(&target_window);
                self.queue_window_title_change(&self.current_window_title());
            }
        }
    }

    /// 完全关闭一个 session:同时移除 tab / sessions / 注册的 watcher / 待处理 pending.
    /// 与 [`Self::close_tab`] 的 UI 语义不同 — 后者只是隐藏 tab,保留 session 数据.
    /// 测试与 lifecycle 用前者.
    pub fn close_session(&mut self, id: &str) {
        self.open_tabs.shift_remove(id);
        if let Some(s) = self.sessions.shift_remove(id) {
            // unwatch 注册过的路径,避免后台线程持续往已死 session 发事件.
            if let SchemaSource::File(p) = &s.source {
                self.watcher.unwatch(p);
            }
            if let Some(p) = &s.output_path {
                self.watcher.unwatch(p);
            }
        }
        if self.active.as_deref() == Some(id) {
            self.active = self.open_tabs.iter().next().cloned();
            if let Some(new_id) = self.active.clone()
                && let Some(s) = self.sessions.get(&new_id)
            {
                self.dark_theme =
                    crate::schema::theme_is_dark_with_manifest(Some(&self.manifest), &s.schema);
                self.theme_applied = false;
            }
        }
        self.pending_external_changes.remove(id);
    }

    /// 为一个 session 注册其 schema 文件 + output 文件的 watcher.
    /// 任何已经 watch 过的路径不会重复注册(我们的 watcher 内部按路径去重).
    /// 启动期或 reload_schema 后若 output.path 发生变化,应在本方法返回后
    /// unwatch 旧 output path 再 watch 新 path.
    pub fn register_session_watchers(&mut self, id: &str) {
        let Some(session) = self.sessions.get(id) else {
            return;
        };
        // schema 路径:只要来自 File 源就 watch.
        if let SchemaSource::File(p) = &session.source {
            let _ = self.watcher.watch(p, WatchTarget::Schema);
        }
        // output 路径:仅当 reload_policy = OnChange 才 watch.
        let policy = session
            .schema
            .output
            .as_ref()
            .map(|o| o.reload_policy)
            .unwrap_or_default();
        if matches!(policy, ReloadPolicy::OnChange)
            && let Some(p) = &session.output_path
        {
            let _ = self.watcher.watch(p, WatchTarget::Output);
        }
    }

    /// 处理一个 watcher 事件.返回 true 表示事件被路由到对应 session;
    /// false 表示没有匹配的 session(此时事件被静默丢弃).
    ///
    /// - `SchemaChanged`:本版本仍走 mtime 兜底(`check_schema_reload_all_sessions`),
    ///   notify 只负责"提前提示",不直接 reapplies schema(避免与兜底竞争).
    /// - `OutputChanged`:找到匹配 output_path 的 session,根据 dirty 状态
    ///   决定 reseed 还是排队到 `pending_external_changes`.
    pub fn process_watcher_event(&mut self, ev: &WatcherEvent) -> bool {
        match ev {
            WatcherEvent::SchemaChanged(_p) => {
                // 留给 check_schema_reload_all_sessions 的兜底 mtime 比对统一做 reload.
                // 这避免了"事件来了先 reload,马上又被兜底 reload 一次"的双重写盘.
                true
            }
            WatcherEvent::OutputChanged(p) => {
                // `watch()` 注册时已 canonicalize 并存进 `watcher.watched`,
                // 这里同样先 canonicalize 一次;不再做 `op == &canonical || op == p` 的双向探测
                // (测试已验证 `notify` 在 macOS 给的路径就是注册时的 canonical 形式)。
                let canonical = p.canonicalize().unwrap_or_else(|_| p.clone());
                let target_id = self
                    .sessions
                    .iter()
                    .find_map(|(id, s)| match &s.output_path {
                        Some(op) if op.as_path() == canonical.as_path() => Some(id.clone()),
                        _ => None,
                    });
                let Some(id) = target_id else {
                    crate::info!(
                        "watcher: 收到 output 事件,但没有任何 session 注册 {} (canonical={})",
                        p.display(),
                        canonical.display(),
                    );
                    return false;
                };
                // session 可能中途被关闭;取 schema 需要 borrow,与读盘分两次,避免借用冲突.
                let schema_clone = self.sessions.get(&id).map(|s| s.schema.clone());
                let Some(schema_ref) = schema_clone.as_ref() else {
                    return false;
                };
                // ---- BUG1 修复:自我写盘识别 ----
                // 我们自己写盘后会立刻触发 notify,这个事件不能当作"外部修改"处理.
                // 否则:用户拖动 DragValue → state.dirty=true(在 mark_dirty 清 dirty 之前
                // 帧处理 watcher 事件)→ has_unsaved_changes() 返回 true → 误报 toast.
                // 解决:do_write 成功后会把 session.output_mtime 更新为新 mtime;
                // watcher 事件到达时如果磁盘 mtime 与 session.output_mtime 一致,说明是
                // 自己刚写盘触发的,直接跳过 apply_external_overrides 即可.
                //
                // ---- BUG2 修复:write_in_progress 检查 ----
                // x86 Mac 上 FSEvents 推送 DataWrite 事件经常比 mpsc(后台写盘结果)更早
                // 到达 UI 线程. 此时 session.output_mtime 还是 spawn 前的旧值,cur_mtime
                // 是磁盘新值, mtime 一致判断失败 → 进入 dirty 分支 → 错误弹出
                // "Reload from disk" 按钮. 解决:在 spawn_write_job() 设置
                // write_in_progress=true 后,任何 OutputChanged 事件都视为自写,
                // 等 poll_write_results 回来再统一更新 output_mtime. 这个窗口覆盖
                // fs::write 中、 fs::write 完成但 read_mtime 未到、 mpsc 未到达 UI
                // 三个阶段, 比 mtime 一致判断更早且更可靠.
                //
                // 两阶段自写识别都是 immutable borrow, 后续 mut borrow(apply /
                // reseed)才能编译过.
                let (cur_mtime, prev_mtime, write_in_progress, last_write_elapsed) = {
                    let s = self
                        .sessions
                        .get(&id)
                        .expect("target_id 已确认存在, session 不应消失");
                    (
                        crate::io::read_mtime(&canonical),
                        s.output_mtime,
                        s.write_in_progress,
                        s.last_write.elapsed(),
                    )
                };
                // ---- H-W-9 修复:`write_in_progress` 与 mtime 相等 都加最近写盘时长保护 ----
                //
                // 旧的"自写识别 1"(mtime 相等)与"自写识别 2"(`write_in_progress=true`)
                // 都没有时间窗,导致两类静默丢外部修改:
                // 1. 慢 spawn_write 期间(> 30s)的外部修改 — `write_in_progress` 一律吞掉.
                // 2. 写盘刚完成不久,外部在同一秒内再次写盘(APFS / FAT32 mtime 精度退化,
                //    或 macOS 上两次写盘巧合在同一秒),mtime 相等把外部也吞掉.
                //
                // 修复:`WRITE_IN_PROGRESS_GRACE` / `MTIME_EQUAL_GRACE` 两个常量卡死
                // 自写识别的有效期,超过时间窗的事件不再被默认跳过,而是走正常
                // `apply_external_overrides` 路径 — 可能 roundtrip 一次用户编辑.
                let mtime_match_recent = cur_mtime.is_some()
                    && prev_mtime == cur_mtime
                    && last_write_elapsed < MTIME_EQUAL_GRACE;
                let write_in_progress_recent =
                    write_in_progress && last_write_elapsed < WRITE_IN_PROGRESS_GRACE;
                if mtime_match_recent {
                    // 自写识别 1(mtime 相等 + 最近写盘):do_write 已成功 + output_mtime
                    // 已被 poll 更新 + 与磁盘 mtime 匹配 + 在最近写盘窗口内.把 mtime 同步
                    // 到 cur_mtime 防止兜底轮询重复处理.
                    if let Some(s) = self.sessions.get_mut(&id) {
                        s.output_mtime = cur_mtime;
                    }
                    return true;
                }
                if write_in_progress_recent {
                    // 自写识别 2(write_in_progress + 在最近写盘窗口):Configen 自己刚启动
                    // 的写盘. 不需要现在更新 cur_mtime, 因为兜底轮询比较的是 session.output_mtime
                    crate::info!(
                        "watcher: 跳过 write_in_progress 中的 output 事件 \
                         (id={}, path={}, elapsed={:?})",
                        id,
                        canonical.display(),
                        last_write_elapsed
                    );
                    return true;
                }
                // H-W-9 兜底保护 — 异常超长 write_in_progress:
                //   write_in_progress=true 但 elapsed 已超 GRACE,几乎肯定是被卡了
                //   (panic / 资源耗尽 / 极端磁盘慢). 记 warning 并把事件当外部处理:
                //   让用户继续编辑 output 文件时,UI 端能看到 dirty toast 与 reload 选项,
                //   而不是无限期静默.
                if write_in_progress {
                    crate::info!(
                        "watcher: write_in_progress=true 但 elapsed={:?} 已超 GRACE,\
                         本事件按外部修改处理 (id={}, path={}). \
                         后台写盘可能已被阻塞.",
                        last_write_elapsed,
                        id,
                        canonical.display(),
                    );
                }
                // 读磁盘失败:之前静默返回 false,改为至少留一行诊断,
                // 便于上线后排查 atomic save 风暴 / 权限问题。
                // ROUND-3a BUG-1:`OutputFormat::default()` 会让 TOML output schema
                //   的外部 reload 永远走 JSON 解析 → 失败 → 静默丢弃,用户看到的
                //   "Reload from disk" 功能对 TOML 文件永远失效.改成读取 schema 自己的
                //   `output.format`,与兄弟函数 `accept_external_output_for` 行为一致.
                let output_format = schema_ref
                    .output
                    .as_ref()
                    .map(|o| o.format)
                    .unwrap_or_default();
                let overrides = match read_output(&canonical, schema_ref, output_format) {
                    Ok(v) => v,
                    Err(e) => {
                        crate::info!(
                            "watcher: 读 output {} 失败:{e}(已丢弃本次外部变更事件)",
                            canonical.display()
                        );
                        return false;
                    }
                };
                // dirty guard:让 schema-session 决定能否 reseed
                let Some(session) = self.sessions.get_mut(&id) else {
                    return false;
                };
                if session.apply_external_overrides(&overrides) {
                    // reseed 成功 → 把 mtime 同步更新到当前值,避免下次 notify 重复触发.
                    session.output_mtime = cur_mtime;
                    true
                } else {
                    self.pending_external_changes.insert(id.clone(), canonical);
                    // 直接覆盖而非 show_toast():output 变更通知需要抢在 persistent 错误 toast 之上展示,
                    // 避免用户漏掉 schema 反向 reload.
                    self.toast = Some(crate::app::Toast {
                        text: "output 被外部修改,本地编辑待确认".into(),
                        kind: crate::app::ToastKind::Info,
                        persistent: false,
                        background: None,
                        shown_at: Instant::now(),
                    });
                    true
                }
            }
        }
    }

    /// 用户在状态栏点 "Reload from disk" 时调用.把 `id` 对应的 pending change
    /// 强制应用到 state.无 pending 时返回 false.
    pub fn accept_external_output_for(&mut self, id: &str) -> bool {
        let Some(path) = self.pending_external_changes.remove(id) else {
            return false;
        };
        let Some(session) = self.sessions.get_mut(id) else {
            return false;
        };
        let overrides = match read_output(
            &path,
            &session.schema,
            session
                .schema
                .output
                .as_ref()
                .map(|o| o.format)
                .unwrap_or_default(),
        ) {
            Ok(m) => m,
            Err(_) => return false,
        };
        // 强制 reseed(忽略 dirty)。统一清三态,避免下一次外部变更误判 dirty.
        session.state = AppState::from_schema_with_overrides(&session.schema, &overrides);
        session.clear_all_dirty();
        // 顺手修复:重算 dark_theme + 让 ui() 下帧重 apply.
        if self.active.as_deref() == Some(id) {
            self.dark_theme =
                crate::schema::theme_is_dark_with_manifest(Some(&self.manifest), &session.schema);
            self.theme_applied = false;
        }
        true
    }

    /// 如果目标 schema 的 window 尺寸与 `previous_window_size` 不同,就把 InnerSize 命令
    /// 加入 pending 队列.下个 ui() 帧消费.
    /// 首次调用(previous_window_size=None)不主动 resize——启动期由 main.rs 设置过窗口.
    fn queue_window_size_change(&mut self, target: &Option<crate::schema::WindowConfig>) {
        let Some(t) = target else { return };
        if let Some(prev) = self.previous_window_size
            && (prev.0 - t.width).abs() < f32::EPSILON
            && (prev.1 - t.height).abs() < f32::EPSILON
        {
            return;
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
        if let Some(prev) = self.previous_title.as_deref()
            && prev == target
        {
            return;
        }
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::Title(target.to_string()));
        self.previous_title = Some(target.to_string());
    }

    /// 与 queue_window_size_change 同款:目标最小尺寸与 `previous_min_size` 不同则发 MinInnerSize.
    /// 首帧不发(由 main.rs 在 NativeOptions 阶段 with_min_inner_size 处理过).
    fn queue_window_min_size_change(&mut self, target: &Option<crate::schema::WindowConfig>) {
        let Some(t) = target else { return };
        let (w, h) = (t.min_width, t.min_height);
        if let Some(prev) = self.previous_min_size
            && (prev.0 - w).abs() < f32::EPSILON
            && (prev.1 - h).abs() < f32::EPSILON
        {
            return;
        }
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::MinInnerSize(egui::vec2(w, h)));
        self.previous_min_size = Some((w, h));
    }

    /// 与 queue_window_size_change 同款:目标 resizable 与 `previous_resizable` 不同则发 Resizable.
    /// 首帧不发(由 main.rs 在 NativeOptions 阶段 with_resizable 处理过).
    fn queue_window_resizable_change(&mut self, target: &Option<crate::schema::WindowConfig>) {
        let Some(t) = target else { return };
        if let Some(prev) = self.previous_resizable
            && prev == t.resizable
        {
            return;
        }
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::Resizable(t.resizable));
        self.previous_resizable = Some(t.resizable);
    }

    /// 与 queue_window_size_change 同款:目标 always_on_top 与 `previous_always_on_top` 不同则发 WindowLevel.
    /// 首帧不发(由 main.rs 在 NativeOptions 阶段 with_always_on_top 处理过).
    /// egui 0.35 没有 `AlwaysOnTop` 变体,通过 `WindowLevel(WindowLevel::AlwaysOnTop|Normal)` 切换.
    fn queue_window_always_on_top_change(&mut self, target: &Option<crate::schema::WindowConfig>) {
        let Some(t) = target else { return };
        if let Some(prev) = self.previous_always_on_top
            && prev == t.always_on_top
        {
            return;
        }
        let level = if t.always_on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::WindowLevel(level));
        self.previous_always_on_top = Some(t.always_on_top);
    }

    /// 启动期 preset 位置首帧应用:把 `startup_window_preset` 按 monitor_size
    /// 推导为屏幕坐标,塞进 pending_viewport_cmds,然后清空字段.
    /// 仅在 Some(preset) 时执行;None / xy(已在 main.rs NativeOptions 阶段处理过)
    /// / 都不写(用 OS 默认) → 不发命令.
    fn apply_startup_window_position(&mut self, ctx: &egui::Context) {
        let Some(preset) = self.startup_window_preset.take() else {
            return;
        };
        // 取当前 monitor 尺寸.拿不到(沙盒 / headless 测试)时静默放弃,启动期跳过该命令.
        let Some(monitor_size) = ctx.input(|i| i.viewport().monitor_size) else {
            return;
        };
        // 用当前激活 session 的 window.width / height 作为窗口尺寸推导坐标;
        // 拿不到就 fallback 到 DEFAULT_WINDOW.
        let win = self
            .first_schema_or_default()
            .window
            .unwrap_or(crate::schema::DEFAULT_WINDOW);
        let pos = crate::schema::position_from_preset(preset, win.width, win.height, monitor_size);
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::OuterPosition(pos));
    }

    /// 运行时 API:设置窗口最小尺寸(像素).立刻发 MinInnerSize 命令,下次 ui() 帧消费.
    pub fn set_window_min_size(&mut self, w: f32, h: f32) {
        if w.is_finite() && h.is_finite() && w >= 0.0 && h >= 0.0 {
            self.pending_viewport_cmds
                .push(egui::ViewportCommand::MinInnerSize(egui::vec2(w, h)));
            self.previous_min_size = Some((w, h));
        }
    }

    /// 运行时 API:设置窗口是否可缩放.立刻发 Resizable 命令.
    pub fn set_window_resizable(&mut self, resizable: bool) {
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::Resizable(resizable));
        self.previous_resizable = Some(resizable);
    }

    /// 运行时 API:设置窗口是否始终置顶.立刻发 WindowLevel 命令.
    pub fn set_window_always_on_top(&mut self, on_top: bool) {
        let level = if on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::WindowLevel(level));
        self.previous_always_on_top = Some(on_top);
    }

    /// 运行时 API:设置窗口位置.走 [`crate::schema::WindowPositionUpdate`] 枚举:
    /// - `Preset(p)` → 需要 monitor_size,启动期推导;运行时调用时若 monitor_size 不可用,
    ///   退化为 OS 默认(仍发 OuterPosition(0,0),行为由 OS 决定).
    /// - `Coords(x, y)` → 屏幕坐标,直接发 OuterPosition.
    /// - `MonitorDefault` → 不发命令,让 OS / WM 处理.
    pub fn set_window_position(&mut self, position: crate::schema::WindowPositionUpdate) {
        match position {
            crate::schema::WindowPositionUpdate::MonitorDefault => {}
            crate::schema::WindowPositionUpdate::Coords(x, y) => {
                if x.is_finite() && y.is_finite() && x >= 0.0 && y >= 0.0 {
                    self.pending_viewport_cmds
                        .push(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
                }
            }
            crate::schema::WindowPositionUpdate::Preset(preset) => {
                // 运行时 monitor_size 用 ctx.input 拿;但 set_window_position 不在 ui 上下文,
                // 拿不到 ctx.退化为"在 ui() 头部由 apply_startup_window_position 兜底",
                // 即把 preset 塞回 startup_window_preset,等下次 ui() 首帧生效.
                self.startup_window_preset = Some(preset);
            }
        }
    }

    /// schema 重载后,由 caller 主动通知 app 重新评估窗口尺寸 / 主题 / output watcher.
    /// legacy 模式 no-op.
    pub fn handle_schema_reload(&mut self, id: &str) {
        if self.legacy_mode {
            return;
        }
        // 1. window size
        let target_window = self
            .sessions
            .get(id)
            .and_then(|s| s.schema.window.as_ref())
            .cloned();
        self.queue_window_size_change(&target_window);
        self.queue_window_min_size_change(&target_window);
        self.queue_window_resizable_change(&target_window);
        self.queue_window_always_on_top_change(&target_window);
        // 2. output.path 变更:如有,unwatch 旧路径 + watch 新路径(若 policy 仍为 OnChange).
        let old_output = self
            .sessions
            .get(id)
            .and_then(|s| s.output_path.clone())
            .unwrap_or_default();
        let new_output = self
            .sessions
            .get(id)
            .and_then(|s| {
                s.schema
                    .output
                    .as_ref()
                    .map(|o| crate::schema::expand_tilde(&o.path))
            })
            .unwrap_or_default();
        if old_output != new_output {
            if !old_output.as_os_str().is_empty() {
                self.watcher.unwatch(&old_output);
            }
            if !new_output.as_os_str().is_empty()
                && let Some(s) = self.sessions.get(id)
                && matches!(
                    s.schema.output.as_ref().map(|o| o.reload_policy),
                    Some(ReloadPolicy::OnChange)
                )
            {
                let _ = self.watcher.watch(&new_output, WatchTarget::Output);
            }
        }
        // 3. 顺手修复:schema 自动 reload 后重算 dark_theme(老主题标记不再生效).
        if self.active.as_deref() == Some(id)
            && let Some(s) = self.sessions.get(id)
        {
            self.dark_theme =
                crate::schema::theme_is_dark_with_manifest(Some(&self.manifest), &s.schema);
            self.theme_applied = false;
        }
    }

    /// 把累积的 viewport 命令一次性推给 eframe.
    /// 在 `ui()` 入口被调用,因为发命令需要 `egui::Context`.
    pub fn apply_pending_viewport_commands(&mut self, ctx: &egui::Context) {
        let cmds = std::mem::take(&mut self.pending_viewport_cmds);
        for cmd in cmds {
            ctx.send_viewport_cmd(cmd);
        }
    }
    /// 代理层:per-session method 路由到当前激活 session.
    pub fn mark_dirty(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            s.mark_dirty();
        }
    }
    pub fn is_manual_mode(&self) -> bool {
        self.active_or_legacy_session()
            .map(|s| s.is_manual_mode())
            .unwrap_or(false)
    }
    pub fn write_debounce(&self) -> Duration {
        self.active_or_legacy_session()
            .map(|s| s.write_debounce())
            .unwrap_or(default_write_debounce())
    }
    pub fn flush_if_dirty(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            s.flush_if_dirty();
        }
    }
    pub fn do_write(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut()
            && let DoWriteOutcome::Failed(e) = s.do_write()
        {
            notifications::show_toast_error(self, format!("保存失败:{e}"));
        }
    }
    pub fn apply_now(&mut self) {
        // 第 1 步:只读快照,避免嵌套 mut borrow.
        // H-IO-5:`has_unapplied` 之前用 `s.manual_pending || s.dirty`,
        // 漏掉了 `s.state.is_dirty()`(用户在同一帧内编辑 TextEdit + 按 Cmd+S 时,
        // `state.dirty` 已 true,但 `session.dirty` 还没在 `render_active_form` 末尾
        // 被 flush 过去,旧路径会误判 has_unapplied = false,弹"没有未应用的修改"
        // 把本帧编辑推迟到下一帧,键盘党会以为 Cmd+S 失效).
        // 现在用 `SchemaSession::has_unsaved_changes` 这个统一 dirty 三态判定.
        let (has_output, has_unapplied) = {
            let Some(s) = self.active_or_legacy_session() else {
                return;
            };
            (s.output_path.is_some(), s.has_unsaved_changes())
        };
        if !has_output {
            notifications::show_toast_error(self, "未设置 output 路径,请先通过 File → Open 选择");
            return;
        }
        if !has_unapplied {
            notifications::show_toast(self, "没有未应用的修改", ToastKind::Info);
            return;
        }
        // 第 2 步:写盘
        let last_err: Option<String> = {
            let s = self.active_or_legacy_session_mut();
            let Some(s) = s else { return };
            s.force_flush_now();
            s.last_save_error.clone()
        };
        match last_err {
            None => notifications::show_toast(self, "已应用修改", ToastKind::Success),
            Some(err) => notifications::show_toast_error(self, format!("保存失败:{err}")),
        }
    }
    pub fn open_dialog(&mut self) {
        // ROUND-3a BUG-3:在调 SchemaSession::open_output_dialog 之前先快照
        //   旧 output_path — 切完后用它告诉 watcher.unwatch,让旧路径不再被监听.
        //   session id 也提前 snapshot,避免后续 register 时和 mut borrow 冲突.
        let id_snapshot = self
            .active
            .clone()
            .unwrap_or_else(|| LEGACY_SCHEMA_ID.to_string());
        let old_output = self
            .sessions
            .get(&id_snapshot)
            .and_then(|s| s.output_path.clone());
        if let Some(s) = self.active_or_legacy_session_mut()
            && let Some(path) = s.open_output_dialog()
        {
            // 旧 output watcher 必须解注册 — watcher 内部按 canonical 路径去重,
            // 如果不解注册,旧路径上的外部修改会触发已经过期的 session,产生误报 toast.
            if let Some(old) = old_output {
                self.watcher.unwatch(&old);
            }
            // 新 output 路径走 register_session_watchers(内部会按 reload_policy 决定
            // 是否 watch output 文件).schema 路径上 watch 是按 canonical 去重的,
            // 多次注册幂等,不影响.
            self.register_session_watchers(&id_snapshot);
            notifications::show_toast(
                self,
                format!("输出已切换到 {}", path.display()),
                ToastKind::Info,
            );
        }
    }
    pub fn reveal_in_finder(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            match s.reveal_in_finder() {
                Ok(()) => {
                    let p = s
                        .output_path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    notifications::show_toast(
                        self,
                        format!("已在文件管理器中定位 {p}"),
                        ToastKind::Info,
                    );
                }
                Err(e) => notifications::show_toast_error(self, format!("定位失败:{e}")),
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
                notifications::show_toast(self, "schema 已重新加载", ToastKind::Info)
            }
            Err(e) => notifications::show_toast_error(self, format!("schema 重载失败:{e}")),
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
                notifications::show_toast(self, "撤销", ToastKind::Info);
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
                notifications::show_toast(self, "重做", ToastKind::Info);
            }
        }
    }
    pub fn run_action(&mut self, item_key: &str, action_idx: usize) {
        // 第一阶段:跑 action,顺手取出 pending toast.不能同时持有 s mut borrow
        // 和 self mut borrow,所以先收 result + pending toast,再写 self.toast.
        let outcome: (Result<(), String>, Option<Toast>) = match self.active_or_legacy_session_mut()
        {
            Some(s) => {
                let r = s.run_action(item_key, action_idx);
                (r, s.pending_toast.take())
            }
            None => (Ok(()), None),
        };
        let (result, pending) = outcome;
        if let Err(e) = result {
            notifications::show_toast_error(self, e);
        }
        if let Some(t) = pending {
            // pending toast 会覆盖旧 toast(用户刚刚点了新按钮,旧的就没意义了).
            self.toast = Some(t);
        }
    }

    pub fn poll_action_clicks(&mut self, ctx: &egui::Context) {
        let id = egui::Id::new(crate::ui::ACTION_CLICK_KEY);
        // 先看一眼是否有 pending:这里 get_temp 会克隆 Vec,但只在非空路径才付出代价.
        let has_pending = ctx.memory(|m| {
            m.data
                .get_temp::<Vec<(String, usize)>>(id)
                .is_some_and(|v| !v.is_empty())
        });
        if !has_pending {
            return;
        }
        // remove_temp 取代之前的 remove + unwrap_or_default,省掉一次 Option 包装.
        let pending: Vec<(String, usize)> = ctx
            .memory_mut(|m| m.data.remove_temp(id))
            .unwrap_or_default();
        for (item_key, action_idx) in pending {
            self.run_action(&item_key, action_idx);
        }
    }

    /// 从 egui memory 读 `ACTION_CONFIRM_KEY` 队列,把 (item_key, action_idx)
    /// 转成 `PendingActionConfirm` 放到 `self.pending_action_confirms`,
    /// 之后由 `modals::render_action_confirm` 渲染成弹窗.
    /// 注意:只在内存里有 pending 时才触碰 state,避免每帧 Vec::new 分配.
    pub fn poll_action_confirms(&mut self, ctx: &egui::Context) {
        let id = egui::Id::new(crate::ui::ACTION_CONFIRM_KEY);
        let has_pending = ctx.memory(|m| {
            m.data
                .get_temp::<Vec<(String, usize)>>(id)
                .is_some_and(|v| !v.is_empty())
        });
        if !has_pending {
            return;
        }
        let pending: Vec<(String, usize)> = ctx
            .memory_mut(|m| m.data.remove_temp(id))
            .unwrap_or_default();
        for (item_key, action_idx) in pending {
            // 找 item + action 拿到 label / message.
            let mut message: Option<String> = None;
            let mut action_label: Option<String> = None;
            'outer: for session in self.sessions.values() {
                if let Some(item) = session
                    .schema
                    .all_items()
                    .into_iter()
                    .find(|it| it.key == item_key)
                    && let Some(actions) = &item.actions
                    && let Some(action) = actions.get(action_idx)
                {
                    action_label = Some(action.label.clone());
                    message = action
                        .confirm_message
                        .clone()
                        .or_else(|| Some(format!("确认要执行: {} 吗?", action.label)));
                    break 'outer;
                }
            }
            // 拿不到 (item_key, action_idx) 关联信息时(item 已被删除/重命名),
            // 静默丢弃;不弹空弹窗.
            if let (Some(label), Some(msg)) = (action_label, message) {
                self.pending_action_confirms.push(PendingActionConfirm {
                    item_key,
                    action_idx,
                    message: msg,
                    action_label: label,
                });
            }
        }
    }

    // =============================================================================
    // Manifest CRUD UI helpers — 由 sidebar.rs 调用
    // =============================================================================

    /// 用户在菜单 / 侧栏点 + 时调用:弹文件选择 → 调 `add_schema_path` 添加 → 保存到 disk.
    /// 完成后立即激活新的 tab.
    pub fn add_schema_via_dialog(&mut self) {
        if self.legacy_mode {
            notifications::show_toast_error(self, "manifest 模式下才能添加 schema");
            return;
        }
        if !self.manifest.edits_allowed() {
            notifications::show_toast_error(
                self,
                "manifest 已锁定 (lock_edits=true),无法添加 schema",
            );
            return;
        }
        let path = match rfd::FileDialog::new()
            .set_title("选择 schema 文件")
            .add_filter("Schema", SCHEMA_FILE_EXTS)
            .pick_file()
        {
            Some(p) => p,
            None => return,
        };
        self.add_schema_path(path);
    }

    /// 给定路径添加 schema 到 manifest.
    ///
    /// 与 `add_schema_via_dialog` 拆分的目的:把"弹文件选择"这一 native dialog
    /// 调用与"添加 + 校验 + 写盘"逻辑分离,后者是纯 Rust,可在 integration test
    /// 里直接调用验证 H-SCHEMA-2 修复(坏 schema 不再被静默添加).
    ///
    /// 前置条件:`!self.legacy_mode` 且 `manifest.edits_allowed()`.
    /// 违反前置时静默 no-op,调用方应先检查或自行处理 toast.
    pub fn add_schema_path(&mut self, path: PathBuf) {
        if self.legacy_mode || !self.manifest.edits_allowed() {
            return;
        }
        // 1. 校验能解析 — H-SCHEMA-2 修复:之前 `let _ = load_schema_for(&path)`
        // 完全丢弃结果,坏 schema(整体 JSON/TOML 反序列化失败 / 路径冲突 /
        // 文件不可读)会被静默添加进 manifest,等 activate 后 UI 才弹警告,
        // 用户体验灾难 — 选了坏文件后"成功"提示,但 tab 激活看到 default schema.
        //
        // 现在拦截致命警告(Parse / Read / PathConflict).FormatPathMismatch
        // 是用户故意写的不匹配(output.format vs path 扩展名),继续允许,
        // UI 路径(`schema_load_warning`)会自己弹软警告.
        let (_schema, _source, load_warning) = load_schema_for(&path);
        if let Some(w) = load_warning.as_ref() {
            use crate::schema::SchemaLoadWarningKind as K;
            if matches!(w.kind, K::Parse | K::Read | K::PathConflict) {
                notifications::show_toast_error(
                    self,
                    format!(
                        "schema 加载失败 ({:?}), 已拒绝添加到 manifest: {}",
                        w.kind, w.detail
                    ),
                );
                return;
            }
        }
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
            notifications::show_toast_error(self, "manifest 未加载,无法保存".to_string());
            return;
        };
        match save_manifest(&self.manifest, &write_path) {
            Ok(()) => notifications::show_toast(
                self,
                format!("已添加 schema: {name}"),
                ToastKind::Success,
            ),
            Err(e) => {
                notifications::show_toast_error(self, format!("保存 manifest 失败:{e}"));
                // 回滚
                self.manifest.schemas.pop();
                return;
            }
        }
        // 4. 激活新 tab
        self.activate(&id);
    }

    /// 从 manifest 移除 schema.同时关闭 tab(自动)并写盘.
    ///
    /// ROUND-3a UX-1:对应 session 有未保存编辑时,不再静默 close_tab 后丢弃 —
    ///   把 id push 到 `pending_schema_removals`,由 `modals::render_remove_schema_confirm`
    ///   弹二次确认.用户点"确认"才调 `confirm_remove_schema_from_manifest` 真正写盘;
    ///   "取消"则只把 pending 项移除,不动 manifest.
    ///   legacy 模式只有一个 schema,根本进不了这个路径,无需考虑.
    pub fn remove_schema_from_manifest(&mut self, id: &str) {
        if self.legacy_mode {
            return;
        }
        if !self.manifest.edits_allowed() {
            notifications::show_toast_error(
                self,
                "manifest 已锁定 (lock_edits=true),无法移除 schema",
            );
            return;
        }
        let has_unsaved = self
            .sessions
            .get(id)
            .map(|s| s.has_unsaved_changes())
            .unwrap_or(false);
        if has_unsaved && !self.pending_schema_removals.iter().any(|p| p == id) {
            self.pending_schema_removals.push(id.to_string());
            return;
        }
        // 没有未保存编辑,或者已经在 pending 队列里(重复点击幂等).
        if has_unsaved {
            return;
        }
        self.do_remove_schema_from_manifest(id);
    }

    /// 用户在确认弹窗里点了"确认移除"后调用,真正执行 close_tab + retain + save_manifest.
    /// 与 `remove_schema_from_manifest` 的差异:不再二次弹确认.
    pub fn confirm_remove_schema_from_manifest(&mut self, id: &str) {
        self.pending_schema_removals.retain(|p| p != id);
        if self.legacy_mode || !self.manifest.edits_allowed() {
            return;
        }
        self.do_remove_schema_from_manifest(id);
    }

    /// 取消 pending schema 移除确认(用户点弹窗的"取消"按钮或 × 关闭).
    pub fn cancel_remove_schema_from_manifest(&mut self, id: &str) {
        self.pending_schema_removals.retain(|p| p != id);
    }

    /// 实际执行 schema 移除:close_tab → retain → save_manifest → toast.
    /// `remove_schema_from_manifest` 与 `confirm_remove_schema_from_manifest` 共用.
    fn do_remove_schema_from_manifest(&mut self, id: &str) {
        if self.open_tabs.contains(id) {
            self.close_tab(id);
        }
        let before = self.manifest.schemas.len();
        self.manifest.schemas.retain(|e| e.id != id);
        if self.manifest.schemas.len() == before {
            notifications::show_toast_error(self, format!("未找到 id={id}"));
            return;
        }
        let Some(write_path) = self.manifest_loaded_path.clone() else {
            notifications::show_toast_error(self, "manifest 未加载,无法保存".to_string());
            return;
        };
        match save_manifest(&self.manifest, &write_path) {
            Ok(()) => notifications::show_toast(self, "已从 manifest 移除", ToastKind::Info),
            Err(e) => {
                notifications::show_toast_error(self, format!("保存 manifest 失败:{e}"));
            }
        }
    }

    /// 内部 helper:只读访问当前激活 session.legacy 模式命中.
    pub fn active_or_legacy_session(&self) -> Option<&SchemaSession> {
        if self.legacy_mode {
            return self.sessions.get(LEGACY_SCHEMA_ID);
        }
        let id = self.active.as_ref()?;
        self.sessions.get(id)
    }

    /// post_save blocking 模式是否生效:当前 session 有未完成的后台任务且配置了 blocking.
    /// 生效期间 UI 层禁用整个界面,键盘保存快捷键也短路,直到命令完成自动解锁.
    pub fn post_save_blocking_active(&self) -> bool {
        self.active_or_legacy_session()
            .map(|s| {
                s.post_save_task_pending
                    && s.schema
                        .post_save
                        .as_ref()
                        .map(|c| c.blocking)
                        .unwrap_or(false)
            })
            .unwrap_or(false)
    }

    /// 取第一条 manifest entry 的 schema.若都没有回退 default.用于 main.rs 取窗口尺寸.
    pub fn first_schema_or_default(&self) -> ConfigSchema {
        if let Some(s) = self.active_or_legacy_session() {
            return s.schema.clone();
        }
        if let Some(entry) = self.manifest.schemas.first()
            && let Some(s) = self.sessions.get(&entry.id)
        {
            return s.schema.clone();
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
    /// 测试专用 Default:走 `new_for_test()`,不走 `new()`。
    /// `new()` 会 spawn 字体后台线程 + 读 manifest,默认构造值不应触达真实 fs。
    fn default() -> Self {
        Self::new_for_test()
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
        let item_views = compute_item_views(&schema);
        let group_views = compute_group_views(&schema);
        let session = SchemaSession {
            schema,
            state,
            source: SchemaSource::Builtin,
            output_path: None,
            dirty: false,
            manual_pending: false,
            last_write: Instant::now() - default_write_debounce(),
            last_save_at: None,
            last_save_error: None,
            undo_stack: UndoStack::new(),
            schema_mtime: None,
            output_mtime: None,
            schema_load_warning: None,
            post_save_rx: rx,
            post_save_tx: tx,
            post_save_task_pending: false,
            write_in_progress: false,
            write_rx: None,
            schema_reload_in_progress: false,
            schema_epoch: 0,
            pending_toast: None,
            item_views,
            group_views,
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
            pending_action_confirms: Vec::new(),
            pending_schema_removals: Vec::new(),
            show_help: false,
            dark_theme,
            theme_applied: true,
            last_repaint_at: Instant::now(),
            last_global_schema_check: Instant::now(),
            last_global_output_check: Instant::now(),
            cjk_loader: FontLoader::done(),
            user_font: None,
            label_color_fallback: None,
            post_save_errors: std::collections::VecDeque::new(),
            show_post_save_errors_window: false,
            any_post_save_pending: false,
            previous_window_size: None,
            previous_min_size: None,
            previous_resizable: None,
            previous_always_on_top: None,
            previous_title: None,
            pending_viewport_cmds: Vec::new(),
            startup_window_preset: None,
            // 失败一律走 empty():不创建 notify 后台线程,所有 watch/unwatch 返回 Err,
            // 但 UI 的 5s mtime 兜底轮询仍能 reload schema.
            // 启动 watcher hub(失败退化到 empty 模式,5s mtime 兜底轮询接管).
            watcher: WatcherHub::new_or_empty(),
            pending_external_changes: std::collections::HashMap::new(),
            schema_reload_rxs: std::collections::HashMap::new(),
            startup_timings: StartupTimings::default(),
        }
    }
}
impl eframe::App for ConfigApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.last_repaint_at = Instant::now();
        if let Some(fonts) = self.cjk_loader.try_take() {
            ui.ctx().set_fonts(fonts);
            // 用户字体的 default_size 一次性写入所有 TextStyle.size;
            // 不存在时按 None 视作「不动 style」,保持原行为.
            crate::fonts::apply_default_size(
                ui.ctx(),
                self.user_font.as_ref().and_then(|f| f.default_size),
            );
            // default_color 解析为 Color32 缓存起来,渲染每行 label 时透传给 ConfigItem.label_color.
            self.label_color_fallback = self
                .user_font
                .as_ref()
                .and_then(|f| f.default_color.as_deref())
                .and_then(crate::schema::parse_color);
            ui.ctx().request_repaint();
        }

        // 把上一帧 / 切 tab 时累积的 viewport 命令一次性推给 eframe.
        // 必须在 ui 头部消费,因为发命令需要 `egui::Context`.
        self.apply_pending_viewport_commands(ui.ctx());
        // 启动期 preset 位置:首帧 monitor_size 可用时把 preset 转 OuterPosition.
        // 注意要在 viewport cmd 消费之后,因为 startup_window_preset 走自己的入队路径.
        self.apply_startup_window_position(ui.ctx());

        keyboard::handle_keyboard_input(self, ui.ctx());
        self.apply_theme(ui.ctx());
        // 消化 spawn 在后台的写盘 / schema reload 结果(同步极快,只做 try_recv).
        // **必须在 drain_and_process_watcher_events 之前**:自动保存模式下, x86 Mac 上
        // FSEvents 推送 DataWrite 事件经常比 mpsc 后台写盘结果更早到达 UI 线程. 如果
        // drain 先跑, watcher 事件处理时 session.output_mtime 还是 spawn 前的旧值,
        // mtime 一致判断失败, 错误进入 dirty 分支 → 错误弹出 "Reload from disk" 按钮.
        // poll 先跑能让 WriteResult 提前更新 output_mtime, drain 时 mtime 一致判断命中,
        // 正确识别为自写. (process_watcher_event 还有 write_in_progress 兜底判断,
        // 即使 mpsc 比 FSEvents 慢也能 cover, 见 BUG2 修复.)
        self.poll_write_results_all_sessions();
        self.poll_schema_reload_results();
        // 走 notify watcher:每帧 drain 后台推送的事件,按 type 路由.
        self.drain_and_process_watcher_events();
        // 5s mtime 兜底轮询:处理 notify 漏事件 / 沙盒 / 网络 FS 等边缘场景.
        self.check_schema_reload_all_sessions();
        self.check_output_reload_all_sessions();

        egui::Panel::bottom("configen_status_bar")
            .resizable(false)
            .show(ui, |ui| {
                status_bar::render_status_bar(self, ui);
            });

        // 多 session 模式:绘制左侧栏 + 顶部 tab.
        // sidebar 在 legacy 模式之外总是渲染:即使 schemas 为空,
        // 顶部 + 按钮也必须可见,否则用户陷入"中央提示说点左侧,
        // 但左侧不存在"的死锁. tab_bar 仅在有 schemas 且未通过
        // manifest.ui.hide_tab_bar / schema.ui.hide_tab_bar 隐藏时渲染.
        if !self.legacy_mode {
            sidebar::render_sidebar(self, ui);
            if !self.manifest.schemas.is_empty() {
                let show_tab_bar = self
                    .active_or_legacy_session()
                    .map(|s| {
                        !crate::schema::ui_hide_with_manifest(
                            Some(&self.manifest),
                            &s.schema,
                            |u| u.hide_tab_bar,
                        )
                    })
                    .unwrap_or(true);
                if show_tab_bar {
                    tab_bar::render_tab_bar(self, ui);
                }
            }
        }

        egui::CentralPanel::default().show(ui, |ui| {
            // 整个菜单栏 (File / Edit / View) 可由 schema.ui.hide_menu_bar 或
            // manifest.ui.hide_menu_bar 隐藏;manifest 优先.
            // 隐藏后快捷键仍然可用 (keyboard.rs 独立工作).
            let show_menu_bar = self
                .active_or_legacy_session()
                .map(|s| {
                    !crate::schema::ui_hide_with_manifest(Some(&self.manifest), &s.schema, |u| {
                        u.hide_menu_bar
                    })
                })
                .unwrap_or(true);
            // post_save blocking 模式:命令执行期间禁用整个界面(控件变灰 + 居中提示).
            // 命令完成后 post_save_task_pending 被 drain_post_save_summaries 清除 → 自动解锁.
            let ui_blocked = self.post_save_blocking_active();
            if ui_blocked {
                ui.disable();
            }
            if show_menu_bar {
                menu::render_menu_bar(self, ui);
            }
            self.render_active_form(ui);
            if ui_blocked {
                let ps = self
                    .active_or_legacy_session()
                    .and_then(|s| s.schema.post_save.as_ref());
                let blocking_text = crate::schema::trimmed_or_default(
                    ps.and_then(|c| c.blocking_text.as_deref()),
                    || "正在执行保存后命令…".to_string(),
                );
                let blocking_bg = ps
                    .and_then(|c| c.blocking_background.as_deref())
                    .and_then(crate::schema::parse_color);
                let blocking_color = ps
                    .and_then(|c| c.blocking_color.as_deref())
                    .and_then(crate::schema::parse_color);
                let blocking_size = ps.and_then(|c| c.blocking_size);
                egui::Area::new(egui::Id::new("post_save_blocking"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .show(ui.ctx(), |ui| {
                        let mut text = egui::RichText::new(blocking_text).strong();
                        if let Some(color) = blocking_color {
                            text = text.color(color);
                        }
                        if let Some(size) = blocking_size {
                            text = text.size(size);
                        }
                        egui::Frame::default()
                            .fill(blocking_bg.unwrap_or(egui::Color32::TRANSPARENT))
                            .inner_margin(egui::Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.label(text);
                            });
                    });
            }
        });

        self.poll_action_clicks(ui.ctx());
        self.poll_action_confirms(ui.ctx());
        notifications::drain_post_save_summaries(self);
        if let Some(s) = self.active_or_legacy_session_mut() {
            s.flush_if_dirty();
        }
        notifications::expire_toast_if_needed(self);
        notifications::render_toast(self, ui.ctx());

        if self.show_help {
            modals::render_help(self, ui.ctx());
        }
        // action confirm 弹窗(危险 action 二次确认)
        if !self.pending_action_confirms.is_empty() {
            modals::render_action_confirm(self, ui.ctx());
        }
        // ROUND-3a UX-1:从 manifest 移除 schema 时的脏数据二次确认
        if !self.pending_schema_removals.is_empty() {
            modals::render_remove_schema_confirm(self, ui.ctx());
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
            notifications::render_post_save_errors_window(self, ui.ctx());
        }

        repaint::schedule_next_repaint(self, ui.ctx());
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
        // 一次性快照:把同一帧内所需的所有只读 session 字段(包括 ui hide 三态)
        // 收集到一个 tuple,避免 4 次 self.active_or_legacy_session() 重复查询。
        let (
            source_label,
            output_text,
            output_set,
            hide_schema_path,
            hide_output_path,
            hide_show_in_finder_button,
        ) = {
            let s = self.sessions.get(&id).expect("checked above");
            let source_label = s.source.label();
            (
                source_label,
                match &s.output_path {
                    Some(p) => format!("output: {}", p.display()),
                    None => "output: (未设置)".to_string(),
                },
                s.output_path.is_some(),
                crate::schema::ui_hide_with_manifest(Some(&self.manifest), &s.schema, |u| {
                    u.hide_schema_path
                }),
                crate::schema::ui_hide_with_manifest(Some(&self.manifest), &s.schema, |u| {
                    u.hide_output_path
                }),
                crate::schema::ui_hide_with_manifest(Some(&self.manifest), &s.schema, |u| {
                    u.hide_show_in_finder_button
                }),
            )
        };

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
                    let reveal_btn =
                        ui.add_enabled(output_set, egui::Button::new("Show in Finder"));
                    if reveal_btn.clicked() {
                        self.reveal_in_finder();
                    }
                    if !output_set {
                        reveal_btn.on_disabled_hover_text("请通过 File → Open 菜单项选择");
                    }
                }
            });
        }

        // 配置项区:再次拿 mut borrow,在 callback 内调用 ui.
        // 直接 iter configs.items(),无需先 collect 到 Vec(原版 collect 是为绕过
        // render_item callback 持有 mut borrow 时再次 self.sessions.get_mut 的假冲突,
        // 但 iter 本就是不可变借用,直接拿来迭代即可).
        //
        // 渲染顺序:
        //   1) 顶层 `configs` 中 `group == None` 的项,按文件顺序渲染
        //   2) 顶层 `groups`(按数组顺序)用 render_group 渲染,组内 items 由它自己迭代
        //   3) 顶层 `configs` 中 `group == Some(_)` 的项会被去重:已在任何 group.items
        //      出现过的 key 不再单独渲染,避免重复.
        egui::ScrollArea::vertical().show(ui, |ui| {
            let s_ref: &mut SchemaSession = self.sessions.get_mut(&id).expect("checked above");
            let total = s_ref.schema.configs.len()
                + s_ref.schema.groups.as_ref().map(|g| g.len()).unwrap_or(0);
            if total == 0 {
                ui.weak("暂无配置项");
            } else {
                // source-order 渲染:parse 阶段从 raw 文本扫描顶层 configs /
                // groups 的相对出现顺序,渲染按此顺序交错.仅当 `section_order`
                // 被设置(从 raw 文件解析得到)时走新路径;`None` 时走既有
                // legacy 3 阶段(原代码逐位搬过来),保证 default_schema() 与
                // 程序构造的 schema 行为不变.
                if let Some(section_order) = s_ref.schema.section_order.as_ref() {
                    for sec in section_order {
                        match sec {
                            SectionKind::Config(key) => {
                                let Some(item) =
                                    s_ref.schema.configs.iter().find(|i| i.key == *key)
                                else {
                                    info!("section_order 跳过缺失的顶层 config:key={key}");
                                    continue;
                                };
                                // 顶层 configs 中 group=Some 但 key 不在 group.items
                                // 的项(orphan)在 source 位置渲染;同 key 已在
                                // group.items 内的项在 parse 阶段已被 dedup,不会
                                // 出现在 section_order 中.
                                render_item(
                                    ui,
                                    &mut s_ref.state,
                                    &mut s_ref.undo_stack,
                                    item,
                                    self.label_color_fallback,
                                    s_ref.item_views.get(&item.key),
                                );
                                // ROUND-4 PERF-4:内联判断,省一次 fn call + matches!.
                                if matches!(item.divider_kind(), Some(DividerKind::Below)) {
                                    render_horizontal_separator(ui, item);
                                }
                            }
                            SectionKind::Group(key) => {
                                let Some(g) = s_ref
                                    .schema
                                    .groups
                                    .as_ref()
                                    .and_then(|gs| gs.iter().find(|g| g.key == *key))
                                else {
                                    info!("section_order 跳过缺失的 group:key={key}");
                                    continue;
                                };
                                render_group(
                                    ui,
                                    &mut s_ref.state,
                                    &mut s_ref.undo_stack,
                                    g,
                                    &s_ref.item_views,
                                    self.label_color_fallback,
                                    s_ref.group_views.get(&g.key),
                                );
                            }
                        }
                    }
                } else {
                    // Legacy 3 阶段:从 v0.5.0 行为逐位搬过来,作为 fallback.
                    // 仅在 section_order 为 None(default_schema / 程序构造 /
                    // raw 解析失败)时执行.

                    // 收集所有 group.items 已包含的 key,用于顶层 configs 去重.
                    let grouped_keys: std::collections::HashSet<&str> = s_ref
                        .schema
                        .groups
                        .as_ref()
                        .map(|gs| {
                            gs.iter()
                                .flat_map(|g| g.items.iter().map(|i| i.key.as_str()))
                                .collect()
                        })
                        .unwrap_or_default();

                    // 1) 顶层 configs 中无 group 归属的项
                    for item in s_ref.schema.configs.iter().filter(|i| i.group.is_none()) {
                        render_item(
                            ui,
                            &mut s_ref.state,
                            &mut s_ref.undo_stack,
                            item,
                            self.label_color_fallback,
                            s_ref.item_views.get(&item.key),
                        );
                        // ROUND-4 PERF-4:内联判断,省一次 fn call + matches!.
                        if matches!(item.divider_kind(), Some(DividerKind::Below)) {
                            render_horizontal_separator(ui, item);
                        }
                    }

                    // 2) groups(按数组顺序)
                    if let Some(groups) = s_ref.schema.groups.as_ref() {
                        for g in groups {
                            render_group(
                                ui,
                                &mut s_ref.state,
                                &mut s_ref.undo_stack,
                                g,
                                &s_ref.item_views,
                                self.label_color_fallback,
                                s_ref.group_views.get(&g.key),
                            );
                        }
                    }

                    // 3) 顶层 configs 中带 group 字段但未在任何 group.items 出现的项:
                    //    作为该 group 的"末尾补充项"渲染,保持 schema 文件声明顺序.
                    //    当前实现仅按文件顺序追加到所有 group 之后;若用户用 group 字段
                    //    想精确控制位置,推荐把项直接放进 group.items.
                    let orphan_grouped: Vec<&crate::schema::ConfigItem> = s_ref
                        .schema
                        .configs
                        .iter()
                        .filter(|i| i.group.is_some())
                        .filter(|i| !grouped_keys.contains(i.key.as_str()))
                        .collect();
                    for item in orphan_grouped {
                        // 用一个"无容器"的标记渲染(调用方不会复用 orphan 的样式,但
                        // item 自身的 preset/style 仍生效).
                        render_item(
                            ui,
                            &mut s_ref.state,
                            &mut s_ref.undo_stack,
                            item,
                            self.label_color_fallback,
                            s_ref.item_views.get(&item.key),
                        );
                        // ROUND-4 PERF-4:内联判断,省一次 fn call + matches!.
                        if matches!(item.divider_kind(), Some(DividerKind::Below)) {
                            render_horizontal_separator(ui, item);
                        }
                    }
                }
            }
            if s_ref.state.is_dirty() {
                s_ref.mark_dirty();
                s_ref.state.clear_dirty();
            }
        });
    }
    fn any_schema_load_warning(&self) -> bool {
        self.sessions
            .values()
            .any(|s| s.schema_load_warning.is_some())
    }
    /// 每帧把 WatcherHub 累计的事件取出,按 type 分发到对应 session.
    /// - `OutputChanged`:经 [`Self::process_watcher_event`] 走 dirty 守护 / reseed.
    /// - `SchemaChanged`:暂不直接 reload schema,留给
    ///   [`Self::check_schema_reload_all_sessions`] 的 5s mtime 兜底统一处理;
    ///   避免"事件先 reload → 兜底又 reload"的双重写盘.
    fn drain_and_process_watcher_events(&mut self) {
        let events = self.watcher.drain();
        if events.is_empty() {
            return;
        }
        for ev in events {
            self.process_watcher_event(&ev);
        }
    }

    /// 跨 sessions 调用 [`SchemaSession::poll_write_results`].
    /// auto-save 成功的反馈通过 `last_save_at` 反映到状态栏;失败(后台 panic /
    /// fs::write err / spawn WriteResult 被 drop)现在会通过 `show_toast_error`
    /// 弹一条 persistent 红色提示 — 与手动 Apply 路径行为对齐.
    pub fn poll_write_results_all_sessions(&mut self) {
        // 先收集失败信息再一次性 toast,避免在 self.sessions.iter_mut() 的活跃 borrow
        // 内调用 show_toast_error 引发 E0499 二次可变借用.
        let mut failures: Vec<String> = Vec::new();
        for (_, s) in self.sessions.iter_mut() {
            if let DoWriteOutcome::Failed(err) = s.poll_write_results() {
                failures.push(format!("保存失败: {err:#}"));
            }
        }
        for msg in failures {
            notifications::show_toast_error(self, msg);
        }
    }

    /// 跨 sessions 检查所有已 open session 的 schema mtime.
    /// 节流周期由 `last_global_schema_check` 控制(顶层共享),
    /// 避免 N session 同时 fs::metadata.
    ///
    /// 读盘 + `parse_schema` 已挪到 [`Self::poll_schema_reload_results`] 的后台线程:
    /// mtime 变化时这里只 spawn 一路重载任务,UI 帧不被 `fs::read_to_string` /
    /// 几 MB 的 JSON/TOML parse 阻塞.恶意/超大 schema 不会再让 UI 卡死数秒.
    #[doc(hidden)]
    pub fn check_schema_reload_all_sessions(&mut self) {
        if self.last_global_schema_check.elapsed() < repaint::SCHEMA_CHECK_INTERVAL {
            return;
        }
        self.last_global_schema_check = Instant::now();

        // Phase 1+2:收集 (id, path) 对 + 同步 mtime 比对.纯 fs::metadata,极快.
        // 已有 in-flight reload 的 session 跳过,避免同一个 mtime 变化点 spawn 多路.
        let mut to_spawn: Vec<(String, std::path::PathBuf)> =
            Vec::with_capacity(self.sessions.len());
        for (id, s) in self.sessions.iter() {
            if s.schema_reload_in_progress {
                continue;
            }
            let SchemaSource::File(p) = &s.source else {
                continue;
            };
            let cur = match crate::io::read_mtime(p) {
                Some(t) => t,
                None => continue,
            };
            if Some(cur) != s.schema_mtime {
                to_spawn.push((id.clone(), p.clone()));
            }
        }
        if to_spawn.is_empty() {
            return;
        }
        // Phase 3:每条 spawn 一路后台读盘 + parse,结果通过 mpsc 发回.
        for (id, path) in to_spawn {
            let (tx, rx) = std::sync::mpsc::channel();
            self.schema_reload_rxs.insert(id.clone(), rx);
            if let Some(s) = self.sessions.get_mut(&id) {
                s.schema_reload_in_progress = true;
            }
            let id_for_thread = id.clone();
            std::thread::spawn(move || {
                // 必须传 path: parse_schema_with_warnings 仅在 .toml 扩展名时走 TOML
                // 分派.否则 TOML schema 会被当 JSON 解析失败,后台线程静默返回
                // default_schema(),UI 线程把它当成 "重载成功但内容是 default",用户
                // 完全感知不到,只会看到 UI 不更新.
                let outcome = match std::fs::read_to_string(&path) {
                    Ok(raw) => Ok(crate::schema::parse_schema_with_warnings(&raw, Some(&path)).0),
                    Err(e) => Err(format!("{e}")),
                };
                let _ = tx.send(SchemaReloadResult {
                    id: id_for_thread,
                    path,
                    outcome,
                });
            });
        }
    }

    /// 消化 [`Self::check_schema_reload_all_sessions`] spawn 的后台 reload 任务.
    /// 成功路径写回 `session.schema` / `state` / `schema_mtime` 并弹 "schema 已重新加载" toast;
    /// 失败路径弹错误 toast.与原同步实现行为完全一致,只是不再阻塞 UI 帧.
    pub fn poll_schema_reload_results(&mut self) {
        let mut completed: Vec<SchemaReloadResult> = Vec::new();
        let mut disconnected: Vec<String> = Vec::new();
        self.schema_reload_rxs.retain(|id, rx| match rx.try_recv() {
            Ok(result) => {
                completed.push(result);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                disconnected.push(id.clone());
                false
            }
        });
        for id in disconnected {
            if let Some(s) = self.sessions.get_mut(&id) {
                s.schema_reload_in_progress = false;
            }
        }
        if completed.is_empty() {
            return;
        }
        let mut reloaded: Vec<String> = Vec::with_capacity(completed.len());
        for result in completed {
            if let Some(s) = self.sessions.get_mut(&result.id) {
                s.schema_reload_in_progress = false;
            }
            match result.outcome {
                Ok(new_schema) => {
                    // 修复 H-IO-6:schema 重载前先检查用户是否有未保存编辑.
                    //   `retain_for_schema` 会 discard 新 schema 中不再存在的字段,
                    //   紧接 `mark_dirty` 自动 flush 把"retain 后的 state + 旧字段被 evict 的值"
                    //   写回磁盘 → 用户在外部编辑器改 schema 期间手输的字段值被静默覆盖.
                    //   这里在 evict 前 snapshot dirty 状态,如有未保存编辑,apply schema 后
                    //   弹一条 persistent toast 明确告知用户"本地编辑已被 schema 覆盖".
                    //   不主动 defer apply(那会引入更复杂的确认 UI),但提示必须存在.
                    let had_unsaved_edits = self
                        .sessions
                        .get(&result.id)
                        .map(|s| s.state.is_dirty() || s.dirty || s.manual_pending)
                        .unwrap_or(false);
                    if let Some(s) = self.sessions.get_mut(&result.id) {
                        s.schema = new_schema;
                        // H-IO-4:`schema` 一变就 bump schema_epoch.
                        // 后台飞行的 spawn_write_job 在 poll_write_results 会发现
                        // WriteResult.schema_epoch 与当前不一致,自动丢弃结果,
                        // 防止旧 schema state 覆盖回磁盘.
                        s.schema_epoch = s.schema_epoch.wrapping_add(1);
                        s.state.retain_for_schema(&s.schema);
                        s.schema_mtime = crate::io::read_mtime(&result.path);
                        // ROUND-3a PERF-6:`schema` 已替换,`item_views` / `group_views`
                        //   的 key 集合与新 schema 不再匹配 — 新字段会走
                        //   `ItemResolvedView::for_item` fallback,每帧重新 `parse_color`
                        //   + 解析 preset.显式 refresh_views 让新字段立刻用上预设样式.
                        s.refresh_views();
                        s.mark_dirty();
                    }
                    if had_unsaved_edits {
                        notifications::show_toast_error(
                            self,
                            format!("schema 已重载,本地未保存编辑被覆盖 (id={})", result.id),
                        );
                    }
                    reloaded.push(result.id);
                }
                Err(e) => {
                    notifications::show_toast_error(self, format!("schema 重载失败:{e}"));
                }
            }
        }
        if !reloaded.is_empty() {
            notifications::show_toast(self, "schema 已重新加载", ToastKind::Info);
            // 自动 mtime 重载也可能改 window 字段:对每个被重载的 id 重新评估窗口大小.
            for id in &reloaded {
                self.handle_schema_reload(id);
            }
        }
    }

    /// 对 output 文件做 mtime 比对,5s 兜底轮询.
    /// 兜底场景:notify 在 sandbox / 网络 FS / 启动竞态下漏事件时,这里仍然能在 5s
    /// 内恢复对 output 反向修改的检测.
    ///
    /// 使用独立的 `last_global_output_check` 时间戳,**不与 schema check 共享** —
    /// 之前共用 `last_global_schema_check` 时, `check_schema_reload_all_sessions` 每 5s
    /// 都会重置时间戳, 抢走 output check 的 5s 窗口, 让兜底轮询永远进不去 mtime 比对.
    #[doc(hidden)]
    pub fn check_output_reload_all_sessions(&mut self) {
        if self.last_global_output_check.elapsed() < repaint::SCHEMA_CHECK_INTERVAL {
            return;
        }
        // 进入 mtime 比对前重新打点 — 独立 throttle, 不被 schema check 重置.
        self.last_global_output_check = Instant::now();
        let mut to_reload: Vec<(String, PathBuf)> = Vec::with_capacity(self.sessions.len());
        for (id, s) in self.sessions.iter() {
            // 只对 reload_policy=OnChange 的 session 做兜底.
            let policy = s
                .schema
                .output
                .as_ref()
                .map(|o| o.reload_policy)
                .unwrap_or_default();
            if !matches!(policy, ReloadPolicy::OnChange) {
                continue;
            }
            let Some(p) = &s.output_path else { continue };
            let cur = match crate::io::read_mtime(p) {
                Some(t) => t,
                None => continue,
            };
            if Some(cur) != s.output_mtime {
                to_reload.push((id.clone(), p.clone()));
            }
        }
        for (id, path) in to_reload {
            self.process_watcher_event(&WatcherEvent::OutputChanged(path.clone()));
            // 把 mtime 记录到对应 session 的 output_mtime 字段里(防止下次兜底把同一个事件再塞一次).
            if let Some(s) = self.sessions.get_mut(&id) {
                s.output_mtime = crate::io::read_mtime(&path);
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
}

mod keyboard;
mod menu;
mod modals;
pub mod notifications;
pub mod repaint;
mod sidebar;
mod status_bar;
mod tab_bar;
