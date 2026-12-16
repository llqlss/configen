use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui;

use crate::fonts::FontLoader;
use crate::i18n::{t, t_fmt};
use crate::io::{PostSaveError, PostSaveSummary, SchemaSource, load_schema_for};
use crate::schema::{
    ActionTrigger, ConfigSchema, Manifest, ManifestEntry, ManifestError, ReloadPolicy, SaveMode,
    SchemaId, SchemaLoadWarning, effective_auto_save_interval_ms, parse_color,
};
use crate::state::{AppState, UndoStack};
use crate::telemetry::StartupTimings;
use crate::watcher::{WatchTarget, WatcherEvent, WatcherHub};
use indexmap::{IndexMap, IndexSet};

/// 顶层 toast 屏幕停留时长(常驻错误 toast 由 `persistent=true` 单独标记,不受此限制).
pub const TOAST_DURATION: Duration = Duration::from_secs(3);

/// 「有东西没落盘」的统一黄色:状态栏的「● 未保存 / ● 未设置 output」与 tab 上的
/// 未应用圆点同色,用户不必分别学两套颜色.
pub(crate) const UNSAVED_COLOR: egui::Color32 = egui::Color32::from_rgb(220, 170, 50);

/// 写盘失败的红:状态栏「保存失败」与 tab 上那个红点同色.
pub(crate) const SAVE_ERROR_COLOR: egui::Color32 = egui::Color32::from_rgb(200, 70, 70);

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
    /// manifest 顶层 `title`(工作区级);legacy 模式与不带标题的构造为 `None`.
    ///
    /// `${manifest_title}` 的取值优先级:本字段 > `schema.title`.由 `ConfigApp` 在
    /// 创建 session 时灌入,不随 schema 重载变化 —— manifest 的标题在进程生命周期内不变.
    pub manifest_title: Option<String>,
    /// 当前输出文件路径(启动时从 schema 读,可被 "open" 按钮改)
    pub output_path: Option<PathBuf>,
    /// 上一次为这个 session 装上监听的那个 output 路径.
    ///
    /// 与 [`Self::output_path`] 分开是**必须**的:重载 schema 时两者会一起变成新值,
    /// 之后再比对"现在的 output_path 与刚才的"永远是同一个 —— 旧路径的监听就摘不掉,
    /// 新路径也装不上(`handle_schema_reload` 曾因此变成一段空转).
    /// 这里记的是"watcher 里实际有的那个",重载后由它决定该摘谁.
    pub watched_output: Option<PathBuf>,
    /// 自动保存模式下:是否有未写盘的修改(trigger debounce flush)
    /// 手动保存模式下:忽略此字段
    pub dirty: bool,
    /// 用户在外部改动冲突里选了「保留我的修改」后,自动保存暂停到下一次编辑.
    ///
    /// 只靠 `pending_external_changes` 不够:用户点「保留我的」会清掉 pending,
    /// 但 `dirty` 仍然为 true,下一次 `flush_if_dirty` 立刻又会把本地值写回去,
    /// 等于没保留.`mark_dirty()` 是用户编辑的统一入口,由它把暂停清掉;
    /// 显式保存 / 接受外部改动 / 清脏也都会清掉,避免暂停泄漏到下一轮.
    pub auto_save_paused: bool,
    /// `form` 模式:无论 schema 写的是不是 `auto`,都按 manual 处理.
    ///
    /// 一次性表单必须有一个明确的「提交」动作;auto 模式下输入即写盘,
    /// 没有「保存按钮」可言.
    pub force_manual: bool,
    /// 手动保存模式下:是否有"未应用"修改
    pub manual_pending: bool,
    pub last_write: Instant,
    /// 上次成功写盘的时间(Instant).失败 / 未写盘 → None.
    pub last_save_at: Option<SystemTime>,
    /// 上次写盘的错误消息.成功 → None.启动后未写盘 → None.
    pub last_save_error: Option<String>,
    /// 最近一次 load action 失败的错误文本;状态栏用它画红点.
    /// 与 `last_save_error` 分开:load 失败不代表有未落盘数据,不能拦关窗.
    pub last_action_error: Option<String>,
    /// 启动时读取已有 output 失败的错误文本.
    ///
    /// 不能只回退默认值继续自动保存:第一次编辑就会把磁盘上那份用户文件覆盖掉.
    /// 有值时 `flush_if_dirty` 停止自动写盘;用户显式保存成功后清除.
    pub startup_read_error: Option<String>,
    /// 已经弹过持久错误 toast 的那条错误文本(自动保存去重用).
    ///
    /// 写盘失败后 `dirty` 保留,自动保存会按 debounce 持续重试;若每次失败都
    /// 弹一条新的持久 toast,用户点「关闭」后下一条重试又把它弹回来 —— 表现
    /// 就是"关闭按钮点不了".同一条错误只弹一次,成功后清空.
    pub last_save_error_notified: Option<String>,
    /// 有过改动因为**没有 output 路径**而没能落盘(auto 模式).
    ///
    /// 与 [`Self::last_save_error`] 分开是**必须**的,不是洁癖:`handle_close_request`
    /// (`app::commands`)把 `last_save_error.is_some()` 当成"有未落盘数据"来拦关窗,
    /// 而这条状态没有任何东西会去清它 —— 复用它的话关窗确认框会**永远**弹出来,
    /// 且用户无从消除.
    ///
    /// 置位点只有一个:`SchemaSession::spawn_write` 里 `write_context()` 返回 `None`
    /// 那个分支.
    ///
    /// **没有清除点,而且这是对的**:以前清在 `open_output_dialog` 成功之后(用户从
    /// File → Open 另选了一个路径).那个入口已随菜单项移除,而 `output_path` 现在是
    /// 构造期定死的 —— schema 的 `output.path` 没写,就是永远没得写,这条提示也就
    /// 永远为真.真要改路径得改 schema 再重载,那是一条新 session 的生命周期.
    pub write_dropped_no_output: bool,
    /// 撤销/重做栈(每次 set 前记录单字段 delta)
    pub undo_stack: UndoStack,
    /// 当前 schema 文件 mtime(用于检测外部改动).
    /// 启动期读取,每次 schema 自动重载后更新.
    pub schema_mtime: Option<SystemTime>,
    /// 当前 output 文件 mtime(用于兜底轮询检测 output 文件被外部改动).
    /// 启动期读取,Configen 每次成功写盘后更新.
    pub output_mtime: Option<SystemTime>,
    /// 与 `output_mtime` 同时抓取的文件长度;两者一起构成写前检查指纹.
    /// 单 mtime 在粗粒度时间戳 / 同一 tick 重写下会漏检,长度补一道.
    pub output_len: Option<u64>,
    /// 启动期 schema 加载告警(None = 加载成功或无 schema 文件).
    ///
    /// 与 [`Self::lint`] 分工不同:这条**过重** —— 它会让整个 schema 回退成内置默认并弹模态,
    /// 只在文件根本没法用时才走.软警告(键名拼错、值认不得)走 `lint`,那条不动 schema.
    pub schema_load_warning: Option<SchemaLoadWarning>,
    /// 最近一次加载 / 重载 schema **源文件**时跑 lint 的结果.
    ///
    /// `None` = 没有可查的源文件(内置 schema)或还没查过 —— 与"查了,没问题"
    /// (Some 但两个列表都空)是两回事,状态栏指示器靠这个区分"不说"和"说没事".
    ///
    /// **必须与 `schema` 同时更新** —— 否则界面说的是上一份文件的问题.全仓库改
    /// `schema` 的点只有 `reload_schema_from_disk` 与 `poll_schema_reload_results` 两处,
    /// 加上三个构造点.
    pub lint: Option<crate::cli::LintReport>,
    /// post_save 后台线程 → UI 线程的事件通道.每个 session 独立.
    pub post_save_rx: std::sync::mpsc::Receiver<PostSaveSummary>,
    /// 给后台线程 clone 的 Sender.
    pub post_save_tx: std::sync::mpsc::Sender<PostSaveSummary>,
    /// 该 session 还有几条后台任务没消化完(summary 没回来).
    ///
    /// 必须是计数而不是 bool:一次保存可能提交多条 action,`form` 要等**全部**
    /// 跑完才关窗,否则进程退出会截断后几条.
    pub post_save_in_flight: usize,
    /// 在飞计划里来自「带 blocking 的 save 钩子」的条数.
    ///
    /// 阻塞遮罩只认这一种.`post_save_in_flight` 统计**所有** action(含字段
    /// 按钮的 click),拿它做遮罩会让普通按钮把整个界面锁住.
    pub blocking_save_in_flight: usize,
    /// auto-save 后台写盘任务在飞标记.为 true 时 `flush_if_dirty` 直接跳过,
    /// 等待 `poll_write_results` 消化完当前任务;同时 `last_write` 等
    /// 状态字段在结果回来前不会被修改,避免连续触发重复写盘.
    pub write_in_progress: bool,
    /// auto-save 后台写盘线程 → UI 线程的结果通道.None 表示无在飞任务.
    pub write_rx: Option<std::sync::mpsc::Receiver<crate::io::WriteResult>>,
    /// 这一次后台写盘是什么时候开始的.
    ///
    /// 自己写盘产生的事件要靠时间窗与"外部修改"区分,而窗口量的必须是**这次写盘**
    /// 持续了多久,不是"距上一次写盘多久" —— 后者在用户停手一分钟后敲第一个字时
    /// 已经超过任何合理窗口,于是自己刚写的文件会被当成外部改动.
    pub write_started_at: Instant,
    /// schema 5s mtime 兜底重载在飞标记.为 true 时不再 spawn 新 reload,
    /// 避免在同一个 mtime 变化点重复读盘 + parse.
    pub schema_reload_in_progress: bool,
    /// `save_mode = "on_blur"` 且文本输入框持有焦点:写盘后要跑的 **blocking**
    /// save action 先攒住,等离开输入框再合并执行.
    ///
    /// 遮罩的 `ui.disable()` 会清掉 TextEdit 焦点,若在用户从字段 A 点到字段 B 的
    /// 那一刻执行,被清掉的就是刚拿到的 B.
    pub defer_blocking_save: bool,
    /// 有被攒住的 blocking save action,等文本焦点消失后执行一次.
    pub pending_blocking_save: bool,
    /// H-IO-4:`schema` 被成功 update(从 disk reload / open_schema_with_path 等)时
    /// 自增.spawn_write_job 在 spawn 时快照当时的 `schema_epoch` 写进 WriteResult;
    /// poll_write_results 收到 WriteResult 时若发现 `schema_epoch` 与当前不一致,
    /// 视为"重载 race"——丢弃该 WriteResult(不更新 `last_save_at` / `output_mtime` /
    /// 不跑 post_save),防止旧 schema state 把新 schema 期间用户编辑覆盖回磁盘.
    pub schema_epoch: u64,
    /// run_action 弹出的 pending toast(浅蓝 Info,"正在执行: `<label>`").
    /// SchemaSession 没有顶层 toast 字段,由 ConfigApp::run_action 包装层
    /// 取走这个值后 push 到 self.toast,避免和 success toast 抢.
    pub pending_toast: Option<Toast>,
    /// 是否允许 schema 的 load / save action 自动执行.
    ///
    /// 显式 `--schema` / `--manifest` 默认 true;cwd 自动发现默认 false,
    /// 避免在不可信仓库打开配置就执行任意命令.click 不受此限(用户主动点).
    pub actions_trusted: bool,
    /// `--no-actions` / `CONFIGEN_NO_ACTIONS=1`:所有 action(含 click)一律拒绝.
    pub actions_disabled: bool,
    pub item_views: std::collections::HashMap<String, crate::schema::ItemResolvedView>,
    pub group_views: std::collections::HashMap<String, crate::schema::ItemResolvedView>,
    /// 顶层 configs 的 key → 下标,避免每帧为 section_order 重建 HashMap.
    pub config_index: std::collections::HashMap<String, usize>,
    /// groups 的 key → 下标,同上.
    pub group_index: std::collections::HashMap<String, usize>,
}

/// 用户点过 `ItemAction.confirm = true` 按钮后,等待在弹窗里"确认"的请求.
/// 由 ui 层写入,app 在 `poll_action_confirms` 里搬到 `pending_action_confirms`
/// 然后由 modal 层渲染.
#[derive(Debug, Clone)]
pub struct PendingActionConfirm {
    /// 点按钮时所在的 session.确认框可能开着时用户切 tab/关 tab,
    /// 执行必须回到原 session,否则会拿 active 的同名 key/action 误执行.
    pub session_id: String,
    pub item_key: String,
    pub action_idx: usize,
    /// 在弹窗里展示的提示文本(用户写入的 confirm_message 或默认).
    pub message: String,
    /// 按钮 label — 弹窗标题里用,让用户知道点的是哪个按钮.
    pub action_label: String,
    /// 展开后的命令(secret 已打码),让用户在点「确认执行」前看清要跑什么.
    pub preview: Vec<String>,
}

/// [`ConfigApp::blocking_overlay`] 的解析结果:居中提示要画什么.
///
/// 颜色 / 字号已解析成 egui 类型 —— 调用方只负责画,不再碰 schema.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockingOverlayView {
    pub text: String,
    pub background: Option<egui::Color32>,
    pub color: Option<egui::Color32>,
    pub size: Option<f32>,
}

/// 一次 action 触发的来源.
///
/// [`SchemaSession::trigger_action`] 是**全仓库唯一的 action 派发入口** —— 按钮点击、
/// 保存成功后、(下一轮的) schema 加载后,三种来源最终都走同一条
/// 「查注册表 → 冻结成 `ActionPlan` → `spawn_plan`」的路径,差别只在"谁来调它".
#[derive(Debug, Clone, Copy)]
pub enum TriggerSource<'a> {
    /// output 写盘成功后(旧 `[post_save]` / 新 `trigger = "save"`).
    Save { output_path: &'a std::path::Path },
    /// 字段旁的按钮被点击(旧 `[[configs.actions]]` / 新 `trigger = "click"`).
    Click {
        item_key: &'a str,
        action_idx: usize,
        /// 只有这一条会产出用户可见文案("正在执行"/"条件不满足"两条 toast、
        /// 找不到 item 之类的错误详情),所以只有它带语言.
        /// Save / Load 的产物进日志与 `last_save_error`,不经过这里.
        lang: crate::i18n::Lang,
    },
    /// schema 加载 / 会话启动后一次(`trigger = "load"`).
    /// 调用点排在下一轮,枚举先就位以免 `[actions.x] trigger = "load"` 无法解析.
    Load,
}

/// schema 5s mtime 兜底重载后台线程 → UI 线程的结果.
/// `Ok(new_schema)` 包含重新 parse 后的 `ConfigSchema`;`Err(msg)` 是 IO 错误.
/// UI 线程 poll 时消化结果 → 写回 `session.schema` / `state` / `schema_mtime`,
/// 并按既有逻辑弹 "schema 已重新加载" toast.
/// 一次被暂停的 schema 重载:新 schema 已解析,但本地有未保存编辑且新 schema
/// 会删除/改类型字段.用户确认前不碰 `session.schema` / `state`.
#[derive(Debug, Clone)]
pub struct PendingSchemaReload {
    pub id: String,
    pub schema: ConfigSchema,
    pub lint: Option<crate::cli::LintReport>,
    pub parsed_mtime: Option<std::time::SystemTime>,
    pub diff: crate::app::schema_reload::SchemaDiff,
}

#[derive(Debug)]
pub struct SchemaReloadResult {
    pub id: SchemaId,
    pub path: PathBuf,
    /// spawn 那一刻从磁盘读到的 mtime.写回 `schema_mtime` 时**用这个**,不要重新读盘:
    /// 重新读会把"解析期间文件又被改过"这件事一起盖掉,5s 兜底轮询再也看不到漂移,
    /// 新内容要等到下一次文件变动才会被加载.
    pub parsed_mtime: Option<std::time::SystemTime>,
    pub outcome: Result<ConfigSchema, String>,
    /// 对**同一份 raw** 跑 `lint_file` 的结果.搭这趟后台车算,UI 帧零开销
    /// (lint 会 stat 文件系统 —— 查 `font.path` 指不指得到文件 —— 放 UI 线程上
    /// 在网络盘 / 慢盘会卡帧).解析失败时为 `None`:raw 不合法,lint 说不出更多.
    pub lint: Option<crate::cli::LintReport>,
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
    /// 「安装命令行工具」后台线程的结果通道.
    /// `Some` = 安装进行中（osascript 在等用户输密码），菜单项置灰.
    pub cli_install_rx: Option<
        std::sync::mpsc::Receiver<
            Result<crate::cli::install::Outcome, crate::cli::install::InstallError>,
        >,
    >,
    /// 当前启动的 action 信任策略(新建 tab 时继承).
    pub actions_trusted: bool,
    /// `--no-actions` / `CONFIGEN_NO_ACTIONS=1`.
    pub actions_disabled: bool,
    /// 待用户确认的危险 action 队列.每条 (item_key, action_idx, message)
    /// 都会被 `modals::render_action_confirm` 渲染为独立确认弹窗.
    /// 用户点"确认" → 调 `run_action`;点"取消" → 直接移除.
    pub pending_action_confirms: Vec<PendingActionConfirm>,
    /// 结构变化会丢值时,等用户确认的 schema 重载(按 session 排队).
    pub pending_schema_reload: Vec<PendingSchemaReload>,
    /// ROUND-3a UX-1:从 manifest 移除 schema 时,如果对应 session 有未保存编辑,
    ///   不直接 close_tab + retain + save_manifest(会静默丢弃用户的本地输入),
    ///   而是把 schema id push 到这里 → `modals::render_remove_schema_confirm` 弹
    ///   二次确认.确认后调 `confirm_remove_schema_from_manifest` 才真正写盘.
    pub pending_schema_removals: Vec<SchemaId>,
    /// 帮助弹窗
    pub show_help: bool,
    /// 界面语言(中 / 英).
    ///
    /// **默认中文** —— 现有界面全是中文写死的,默认它才能让既有观感与既有测试
    /// 一个字都不变.
    ///
    /// 是 `ConfigApp` 的**字段**而不是全局状态:egui 每帧重建界面,切语言只是改这个
    /// 字段 + 请求重绘,不需要任何通知机制;而进程级全局状态会让并行跑的测试互相污染
    /// (本仓库有二十来处断言直接钉中文文案).详见 [`crate::i18n`].
    pub lang: crate::i18n::Lang,
    /// 上次启动时 manifest 里写的语言 —— 只用于回答"manifest 这次变了吗".
    ///
    /// 判定规则(见 [`crate::i18n::resolve_startup_lang`]):manifest 的值与它**相同**
    /// → 说明用户改的是界面上的开关,听用户的;不同 → manifest 刚被人编辑过,
    /// 按新的来.没有这个字段就分不清"manifest 一直写着 en"和"manifest 刚从 zh 改成 en".
    ///
    /// 跟着 [`Self::lang`] 一起存进 eframe 存档,重启时由 [`Self::restore_lang`] 读回.
    pub lang_from_manifest: Option<crate::i18n::Lang>,
    /// 暗色主题(true = 暗,false = 亮;默认亮色)
    pub dark_theme: bool,
    /// theme 是否已应用过 ctx(启动后 apply 一次;schema reload 时重置 → 再 apply 一次)
    pub theme_applied: bool,
    /// 上次实际绘制一帧的时间(Instant).
    /// 用于 [`crate::app::repaint::compute_next_repaint`] 计算"距离下次固定重绘还剩多久".
    pub last_repaint_at: Instant,
    /// mtime 轮询节流:跨 session 共享一次 stat 频率.
    pub last_global_schema_check: Instant,
    /// 与 `last_global_schema_check` 同节流窗口(5s),但独立计时:
    /// 防止 `check_schema_reload_all_sessions` 每 5s 重置时间戳,
    /// 抢走 `check_output_reload_all_sessions` 的 mtime 比对窗口.
    pub last_global_output_check: Instant,
    /// 后台加载字体的句柄(启动期异步,update() 开头 poll).
    /// 字段名沿用 `cjk_loader` 以最小化 git diff;现在只承载用户字体(缺字形由 egui
    /// 的系统字体 provider 兜底,不经这里).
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
    /// 「检查 schema」窗口是否打开(File 菜单里那一项).
    pub show_lint_window: bool,
    /// 那一次检查的**快照**:`(被检查的文件, 报告)`.
    ///
    /// 存快照而不是每帧重跑:每帧读一遍文件 + 跑一遍全部检查是白费,而且结果会在
    /// 作者改文件时自己变 —— 那样看不出这条结论是"什么时候得出的".
    /// 报告是 `Option`:内置 schema 是从字符串编出来的,没有源文件可查 ——
    /// 那时是 `None`,与"查了,没问题"是**两回事**,渲染时要分得开.
    pub lint_snapshot: Option<(String, Option<crate::cli::LintReport>)>,
    /// 「检查配置文件」窗口是否打开(File 菜单里那一项).
    ///
    /// 与 [`Self::lint_snapshot`] 是两件事:那个查 **schema**,这个查 output 文件里
    /// 有没有不会生效的键 / 值(与 `configen check` 同一套判定).
    pub show_config_check: bool,
    /// 那一次检查的快照:`(被检查的文件, 结果)`.同样存快照而不是每帧重跑.
    /// `Err` = 检查根本没跑成(没有 output 段、文件读不到),与"查了没问题"要分得开.
    pub config_check_snapshot: Option<(
        String,
        Result<Vec<crate::cli::query::CheckProblem>, crate::cli::query::CheckError>,
    )>,
    /// 「生成结果预览」窗口是否打开
    pub show_preview: bool,
    /// 开发者检查器窗口是否打开(View 菜单里那一项,仅 debug 构建有入口).
    pub show_inspector: bool,
    /// 预览渲染结果的缓存.键 = schema 世代 + state 内容指纹 + 目标文件 mtime,
    /// 见 `preview::preview_payload` —— TOML 输出是 read-modify-write,没有它
    /// 每帧都要 `fs::read` + parse 一遍目标文件.
    pub preview_cache: Option<preview::PreviewCache>,
    /// 关窗确认框是否开着.有「未应用的修改」时,关闭请求先退到这里.
    pub pending_close_confirm: bool,
    /// 关**单个 tab** 的确认框:待关闭的 session id.`None` = 没在问.
    ///
    /// 与 `pending_close_confirm` 分开:那条问的是整个窗口,这条问的是一个 tab,
    /// 而且多一个「应用并关闭」的出口.
    pub pending_close_tab_confirm: Option<String>,
    /// 「重置全部为默认」的确认框是否开着.
    ///
    /// 必须问一句:它会清空撤销栈,而 auto 模式下确认后不到 debounce 就把 schema
    /// 默认值写进用户的配置文件 —— 一次误触 = 不可逆地毁掉那份配置.
    pub pending_reset_all_confirm: bool,
    /// 「从磁盘重载(接受外部改动)」的确认框:待确认的 session id.
    ///
    /// 只有 session 有未保存修改时才问 —— 那时接受会覆盖本地值并清空撤销栈,
    /// 与 reset-all 同级;clean session 直接 reseed,不需要多一步.
    pub pending_reload_confirm: Option<String>,
    /// 用户已在关窗确认框里选了「丢弃并退出」.
    ///
    /// 必须与 `pending_close_confirm` 分开:否则发出 `ViewportCommand::Close` 之后,
    /// 下一帧的 `close_requested` 会重新触发检查、又把这次关闭取消掉.
    pub close_confirmed: bool,
    /// `form` 模式:一次性表单,提交后把结果写到 stdout 并退出.
    pub form_mode: bool,
    /// `form --json`:stdout 强制 JSON(不改变写盘格式).
    pub form_json: bool,
    /// form 模式:提交结果与失败标记.`main` 在 eframe 返回后读取.
    pub form_slot: Option<std::sync::Arc<crate::cli::FormResult>>,
    /// 已提交,等 save action 结束后关窗.
    pub form_submitted: bool,
    /// 字段搜索词.`None` = 搜索没激活(不画搜索条,也不过滤任何项).
    pub search_query: Option<String>,
    /// 搜索条本帧刚打开,需要抢一次键盘焦点.
    pub search_focus_pending: bool,
    /// 只显示值不等于 `default` 的字段(以及含此类字段的整组).
    ///
    /// 与 `search_query` 是**并列**的两个过滤条件,可同时生效.
    /// 打开时一定会画出过滤条 —— 字段凭空消失而界面上没有任何提示是最糟的状态.
    pub only_modified: bool,
    /// 上一帧结束时持有键盘焦点的控件(仅当它是文本编辑控件).
    ///
    /// 与当前帧比较得出"文本焦点刚离开"——`save_mode = "on_blur"` 靠它决定何时写盘.
    /// 存 id 而不是 bool:从字段 A 点到字段 B 也是失焦,两者要区分开.
    pub text_focus_prev: Option<egui::Id>,
    /// 本帧开头检测到文本焦点离开(供同一帧末尾的 flush 使用).
    pub text_focus_lost: bool,
    /// 一次性的「全部展开 / 全部折叠」请求:`Some(true)` 展开,`Some(false)` 折叠.
    ///
    /// 菜单写入,`render_active_form` **开头**就 `take()` 掉(不是渲染完再清)——
    /// 那样三条提前 return 的分支也各自消费掉它,不会漏到下一帧去把用户手动折叠的
    /// 分组又弹开,也不需要 `main_loop` 那边再配一句清理.
    ///
    /// 只影响**本帧真的被渲染出来的**分组:被搜索/「只看非默认值」过滤掉的、以及
    /// 非 active tab 的分组都不在其列.这是有意为之 —— 一次点击不该改动用户看不见
    /// 的东西.代价是分组多时"全部展开"看起来只展开了一部分,所以菜单项在
    /// 过滤条开着时不做特殊提示,靠用户自己看.
    ///
    /// 过滤条件变化时,`form.rs` 也会用它下发一次展开(见 `filter_snapshot`).
    pub force_groups_open: Option<bool>,
    /// 上一次为它下发过「命中所在分组强制展开」的过滤条件快照:
    /// `(search_query, only_modified, active_session)`.
    ///
    /// 见 `form.rs` 里下发那一处的注释.要点:**只在过滤条件变化时下发一次**,
    /// 不是每帧都下发 —— 每帧下发的话用户在搜索期间根本折叠不了分组.
    ///
    /// 第三个槽是 active session:查询词是 app 级的,切 tab 不会清掉它;而折叠状态
    /// 按 session 各存一份.不把 session 算进快照,从 A 切到 B 后 B 里命中的字段
    /// 就藏在 B 自己那份折叠状态里 —— 搜索条说命中了,正文却什么都没有.
    pub filter_snapshot: (Option<String>, bool, Option<String>),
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
    /// 存档里读回来的窗口几何,等首帧用显示器信息夹一遍再发出去.
    ///
    /// 只在 schema 没写 `window` 段时有值 —— 写了就整段归 schema.见
    /// [`window_geometry`] 模块文档.
    pub pending_window_geometry: Option<window_geometry::WindowGeometry>,
    /// 本帧看到的窗口几何(逻辑点),每次 `ui()` 覆盖,退出时写进存档.
    pub last_window_geometry: Option<window_geometry::WindowGeometry>,
    /// 启动阶段各阶段耗时统计.普通用户不需要关心,主要用于性能回归对比.
    pub startup_timings: StartupTimings,
    /// [`WatcherHub`]:所有 FS 事件的唯一入口.持有一个 [`crate::watcher::WatcherHub`],
    /// 内部用 [`notify::RecommendedWatcher`] 在后台线程推送事件.
    pub watcher: WatcherHub,
    /// output 文件被外部改动、但当前 session 处于 dirty 状态时,等待用户在状态栏点
    /// "从磁盘重载" 确认的 session 集合.键是 SchemaId,值是 output 文件路径(供后续读取).
    pub pending_external_changes: std::collections::HashMap<SchemaId, PathBuf>,
    /// schema 5s mtime 兜底重载在飞任务:键是 SchemaId,值是后台线程的结果通道.
    /// mtime 变化 spawn 一路 → 收到结果后从 map 中移除,并把结果应用到对应 session.
    pub schema_reload_rxs:
        std::collections::HashMap<SchemaId, std::sync::mpsc::Receiver<SchemaReloadResult>>,
    /// 「在文件管理器中定位」的执行器(路径双击 / `⌘` 双击用的那一条).
    ///
    /// 默认是 [`crate::io::SystemReveal`](fork `open -R` / `explorer /select,` /
    /// `xdg-open`).做成字段而不是直接调系统命令,是为了让测试替换掉它 ——
    /// 否则跑一次测试就弹一个 Finder 窗口,而"弹没弹"是没法断言的.
    /// 这个 trait 本来就是为此留的口子(见 `tests/io_test.rs`),只是此前只有 io 层用.
    pub reveal_executor: Box<dyn crate::io::RevealExecutor>,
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
/// 失败回退 "?" 字符串.状态栏专用.
///
/// 时区与转换复用 [`crate::log::local_zoned`] 的缓存,别在这里另取一次系统时区.
fn format_save_time(t: SystemTime) -> String {
    let Some(zoned) = crate::log::local_zoned(t) else {
        return "?".into();
    };
    zoned.strftime("%Y-%m-%d %H:%M:%S").to_string()
}

/// legacy_id:SchemaSession 唯一标识.manifest 模式下未启用.
pub const LEGACY_SCHEMA_ID: &str = "legacy";

/// SchemaSession 构造辅助函数.给定一个 manifest entry,读出 schema/state/source/output_path.
/// 返回 `(SchemaSession, Option<SchemaLoadWarning>)`;warning 表示该 schema 加载时的告警.
/// `do_write` 的执行结果 — 显式区分"没有 output_path"和"写盘失败".
///
/// 之前用 `Option<anyhow::Error>` 表示,`None` 同时表达了"成功"和"无需写",
/// 调用方只能靠 `last_save_at` 推断,语义不清.
#[derive(Debug)]
pub enum DoWriteOutcome {
    /// 没有 output_path,本次什么都没做.
    NoPath,
    /// 成功写盘,落盘时间作为 payload.
    Wrote(SystemTime),
    /// 写盘失败,anyhow 错误作为 payload.
    Failed(anyhow::Error),
}

impl ConfigApp {
    /// 菜单点击「安装命令行工具…」:osascript 会阻塞到用户输完密码,放后台线程.
    ///
    /// 进行中再次点击直接忽略(菜单项本来也置灰了);线程起不来时要立刻清掉
    /// 在飞状态并报错,否则菜单会永远停在置灰上.
    pub fn start_cli_install(&mut self) {
        if self.cli_install_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("cli-install".into())
            .spawn(move || {
                let _ = tx.send(crate::cli::install::install());
            });
        match spawned {
            Ok(_) => self.cli_install_rx = Some(rx),
            Err(e) => {
                notifications::show_toast_error(
                    self,
                    format!("{}: {e}", t(self.lang, "toast.cli_install.crashed")),
                );
            }
        }
    }

    /// 每帧检查后台安装结果,推 toast.见 [`Self::start_cli_install`].
    pub fn poll_cli_install(&mut self) {
        let Some(rx) = self.cli_install_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(crate::cli::install::Outcome::UpToDate)) => {
                notifications::show_toast(
                    self,
                    t(self.lang, "toast.cli_install.up_to_date"),
                    ToastKind::Success,
                );
            }
            Ok(Ok(crate::cli::install::Outcome::Linked { .. })) => {
                let text = t_fmt(
                    self.lang,
                    "toast.cli_install.installed",
                    &[("path", crate::cli::install::CLI_LINK)],
                );
                notifications::show_toast(self, text, ToastKind::Success);
            }
            // 用户主动取消:静默返回,不再打扰.
            Ok(Ok(crate::cli::install::Outcome::Cancelled)) => {}
            Ok(Err(e)) => {
                let text = crate::cli::install::error_text(self.lang, &e);
                notifications::show_toast_error(self, text);
            }
            // 还没出结果,放回去下一帧再看.
            Err(std::sync::mpsc::TryRecvError::Empty) => self.cli_install_rx = Some(rx),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                notifications::show_toast_error(self, t(self.lang, "toast.cli_install.crashed"));
            }
        }
    }

    /// post_save blocking 模式是否生效:当前 session 有未完成的后台任务且配置了 blocking.
    /// 生效期间 UI 层禁用整个界面,键盘保存快捷键也短路,直到命令完成自动解锁.
    pub fn post_save_blocking_active(&self) -> bool {
        self.blocking_overlay().is_some()
    }

    /// 每帧开头同步文本焦点,并把 `on_blur` 的推迟标志分发给各 session.
    ///
    /// 必须在渲染之前调用:焦点状态是**上一帧**渲染的结果,而本帧末尾的
    /// `flush_if_dirty` / action 派发要用它.
    ///
    /// 窗口失去激活(`i.focused == false`)也算离开输入框 —— 用户切到别的 app
    /// 时 `memory` 里的焦点不一定被清掉,只看 `text_edit_focused()` 会漏掉这一半.
    pub fn sync_text_focus(&mut self, ctx: &egui::Context) {
        let window_focused = ctx.input(|i| i.focused);
        let text_focused = ctx.text_edit_focused() && window_focused;
        let focused_id = text_focused.then(|| ctx.memory(|m| m.focused())).flatten();

        self.text_focus_lost = self.text_focus_prev.is_some() && focused_id != self.text_focus_prev;
        self.text_focus_prev = focused_id;

        let on_blur = self
            .active_or_legacy_session()
            .is_some_and(|s| s.save_mode() == crate::schema::SaveMode::OnBlur);
        for s in self.sessions.values_mut() {
            s.defer_blocking_save = on_blur && focused_id.is_some();
        }
    }

    /// 当前是否应把自动写盘推迟(文本输入框持有焦点).
    ///
    /// 两种情况:
    /// - `save_mode = "on_blur"` —— 本来就是这么设计的;
    /// - auto 模式的 schema 带 blocking save action —— blocking 遮罩那一帧的
    ///   `ui.disable()` 会清掉 TextEdit 焦点,边打字边保存就是把用户踢出输入框.
    pub fn autosave_deferred(&self, ctx: &egui::Context) -> bool {
        if !ctx.text_edit_focused() || !ctx.input(|i| i.focused) {
            return false;
        }
        self.active_or_legacy_session().is_some_and(|s| {
            s.save_mode() == crate::schema::SaveMode::OnBlur || s.has_blocking_save_action()
        })
    }

    /// 本次触发的 blocking 遮罩参数.`None` → 不阻塞.
    ///
    /// 一个返回值同时回答两件事:"要不要 `ui.disable()`"与"居中画什么".
    /// 原先这两件事散在 `post_save_blocking_active`(只查 `post_save.blocking`)
    /// 与 `main_loop`(再解析一遍文案 / 颜色 / 字号)两处,各读一边 schema.
    ///
    /// 判定走统一的 action 注册表,**不再只看旧 `[post_save]`** —— 新写法
    /// `[actions.x] trigger = "save"` 配 `[actions.x.blocking]` 现在同样生效
    /// (parse 阶段已把旧 `PostSaveConfig.blocking` 归一成 `ActionSpec.blocking`).
    pub fn blocking_overlay(&self) -> Option<BlockingOverlayView> {
        let session = self.active_or_legacy_session()?;
        // 只认「带 blocking 的 save 钩子」在飞.`post_save_in_flight` 统计所有
        // action(含字段按钮的普通 click),拿它做遮罩会让点一个普通按钮就把
        // 整个界面锁住.
        if session.blocking_save_in_flight == 0 {
            return None;
        }
        let spec = session
            .schema
            .actions
            .as_ref()?
            .specs_for(ActionTrigger::Save)
            .into_iter()
            .find(|s| s.blocking.is_some())?;
        let overlay = spec.blocking.as_ref()?;
        Some(BlockingOverlayView {
            text: crate::schema::trimmed_or_default(overlay.text.as_deref(), || {
                crate::i18n::t(self.lang, "overlay.running_post_save").to_string()
            }),
            background: overlay.background.as_deref().and_then(parse_color),
            color: overlay.color.as_deref().and_then(parse_color),
            size: overlay.size,
        })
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
    /// 测试专用 Default:走 `new_for_test()`,不走 `new()`.
    /// `new()` 会 spawn 字体后台线程 + 读 manifest,默认构造值不应触达真实 fs.
    fn default() -> Self {
        Self::new_for_test()
    }
}

impl ConfigApp {
    /// 应用 dark_theme 到 ctx 的 visuals.幂等(只在 theme_applied=false 时真正调用 set_visuals).
    fn apply_theme(&mut self, ctx: &egui::Context) {
        if self.theme_applied {
            return;
        }
        // 次级文字(description / hint / 状态栏那几行)取 egui 的默认值,而那个默认值
        // 在**两套主题上都低于本仓库自己的 3:1 下限** —— 实测浅色 2.89:1 / 深色
        // 2.70:1. 明细见 `crate::schema::contrast` 的模块文档.
        //
        // 覆盖 `Visuals` 上的**字段**而不是逐个改调用点:后者散在几十处,而且新写的
        // 调用会把问题带回来.`apply_readable_visuals` 是这件事的唯一入口.
        //
        // **控件填充不在这里**,理由见那个模块的模块文档 —— 简单说:3:1 是文字的门槛,
        // 拿它卡 checkbox 的方框色,浅色主题下会得到一排像被禁用的深灰方块.
        // 主题偏好必须**先**钉住,再写 visuals —— `set_visuals` 写的是 `ctx.theme()`
        // 解析出来的那个槽,而 `ctx.theme()` 就读这里设的值.
        //
        // 为什么不跟随系统,有三层理由:
        //
        // 1. 这是本仓库自己的规矩.`docs/style-guide.md` §10.4 写着 configen 不使用
        //    `ThemePreference::System`,切换必须显式 —— 主题由 schema 的 `dark_theme`
        //    一处决定.此前代码里从没设过这个字段,它一直停在 egui 的默认值 `System` 上,
        //    文档说的和代码做的是两回事.
        //
        // 2. 跟随系统有个看得见的后果:系统切一次深浅色,egui 就换到另一个槽,而那个槽里
        //    只有 `apply_readable_visuals` 刷过的 **egui 默认**配色.用户看到界面自己变了样,
        //    schema 里的 `dark_theme` 却纹丝没动.下面 `all_styles_mut` 之所以要把两个槽
        //    都刷一遍,根子也在这里.
        //
        // 3. egui 0.36 起这里还多接了一层:默认开启的 `Options::sync_window_theme` 按
        //    `theme_preference` 给原生窗口发 `ViewportCommand::SetTheme`(emilk/egui#8299).
        //    钉住之后 macOS 的标题栏也跟着 schema 的主题走,不再跟着系统走.
        ctx.options_mut(|o| {
            o.theme_preference = if self.dark_theme {
                egui::ThemePreference::Dark
            } else {
                egui::ThemePreference::Light
            };
        });
        let mut visuals = if self.dark_theme {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        crate::schema::apply_readable_visuals(&mut visuals);
        ctx.set_visuals(visuals);
        // `set_visuals` 只写**当前**那一个主题槽(`style_mut_of(ctx.theme(), …)`).
        // 上面钉住了偏好,`ctx.theme()` 从此不会跟着系统跑;但另一个槽仍可能被别处读到
        // (比如取 `style_of(Theme::Light)` 做对比),所以两个槽都刷一遍:
        // `all_styles_mut` 逐个递进各自的 `visuals`,每个槽都按**它自己的**面板底色算.
        ctx.all_styles_mut(|style| crate::schema::apply_readable_visuals(&mut style.visuals));
        // motion.transition_ms → egui `Style::animation_time`.这是 configen 里唯一
        // 一个「工作区级、且必须写进 ctx 全局 style」的 motion 槽位 —— egui 只在四处
        // 读它(collapsing_header / panel / scroll_area / area),全是**容器**:
        // group 折叠、侧边栏与面板收放、滚动条淡入、菜单/提示浮层淡入.
        // 换句话说这条就是文档里说的「容器展开 / 折叠 / 主题切换时长」.
        //
        // 字段级 hover 那条路(`hover_ms`)走 `ItemResolvedView`,与这里互不影响.
        //
        // 没写 transition_ms 时**保持 egui 内置的 0.2 s**,不抹成 0:老 schema 不会
        // 因为这次改动突然失去折叠动画.详见 `MotionConfig::transition_ms_seconds`.
        let transition = self
            .active_or_legacy_session()
            .and_then(|s| s.schema.motion_config().transition_ms_seconds())
            .unwrap_or_else(|| egui::Style::default().animation_time);
        ctx.all_styles_mut(|style| style.animation_time = transition);
        self.theme_applied = true;
    }
}

mod actions;
mod boot;
mod commands;
pub mod copy_config;
mod dialog;
mod form;
/// 开发者检查器.`Style::debug` 只在 debug 构建里存在,故整模块同款门禁.
#[cfg(debug_assertions)]
mod inspector;
pub mod keyboard;
mod main_loop;
mod manifest_ops;
mod menu;
mod modals;
pub mod notifications;
mod path_actions;
mod preview;
pub mod repaint;
mod schema_reload;
mod session;
mod sidebar;
mod status_bar;
mod tab_bar;
mod tabs;
/// 测试里跑一帧 egui 的入口.集成测试在 `tests/` 下作为独立 crate 编译,看不到
/// `#[cfg(test)]` 的东西,所以这里用 `#[doc(hidden)]` 暴露(同 `ConfigApp::new_for_test`).
#[doc(hidden)]
pub mod test_frame;
/// 单元测试专用工具,不进产物.
#[cfg(test)]
mod test_support;
mod viewport;
mod watcher_dispatch;
pub mod window_geometry;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_frame::RunUiHeadless;
    use crate::schema::{MotionConfig, parse_schema};
    use crate::state::AppState;

    /// 状态栏保存时间只用到秒;形状固定成 `YYYY-MM-DD HH:MM:SS`(19 字符).
    #[test]
    fn format_save_time_has_expected_shape() {
        let s = format_save_time(std::time::SystemTime::now());
        assert_eq!(s.len(), 19, "YYYY-MM-DD HH:MM:SS 应为 19 字符:{s}");
        let b = s.as_bytes();
        for (i, c) in [(4, b'-'), (7, b'-'), (10, b' '), (13, b':'), (16, b':')] {
            assert_eq!(b[i], c, "位置 {i} 应是 {}:{s}", c as char);
        }
    }

    /// 只有一个 boolean 字段的 schema —— 本模块的测试只看 `motion`,不看渲染.
    fn schema_with_transition(transition_ms: Option<u32>) -> crate::schema::ConfigSchema {
        let motion = transition_ms.map(|ms| MotionConfig::default().with_transition_ms(ms));
        let mut schema = parse_schema(
            r#"{"configs":[{"key":"k","label":"K","type":"boolean","default":false}]}"#,
        );
        schema.motion = motion;
        schema
    }

    fn install_session(app: &mut ConfigApp, id: &str, transition_ms: Option<u32>) {
        let schema = schema_with_transition(transition_ms);
        let state = AppState::from_schema(&schema);
        app.sessions.insert(
            id.to_string(),
            SchemaSession::new_with_state(schema, crate::io::SchemaSource::Builtin, None, state),
        );
        app.open_tabs.insert(id.to_string());
    }

    /// 界面缩放不该被 `apply_theme` 吃掉.
    ///
    /// View 菜单现在把缩放摆到了明面上(`zoom_menu_buttons`),键盘路径 `Cmd/Ctrl` +
    /// `+` / `-` / `0` 是 egui 自带的.这两条都要求缩放值能活过主题刷新 ——
    /// `apply_theme` 用 `all_styles_mut` 改 `animation_time`,最容易顺手把别的
    /// ctx 级状态也一起重置了.
    #[test]
    fn apply_theme_does_not_reset_zoom() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        install_session(&mut app, LEGACY_SCHEMA_ID, Some(250));
        app.active = Some(LEGACY_SCHEMA_ID.to_string());
        app.theme_applied = false;

        egui::gui_zoom::zoom_in(&ctx);
        // `set_zoom_factor` 是下一帧才落到 `zoom_factor` 上的(egui 的语义),
        // 所以要先推一帧再读.
        let _ = ctx.run_ui_headless(egui::RawInput::default(), |_| {});
        let zoomed = ctx.zoom_factor();
        assert!(zoomed > 1.0, "前提:缩放确实生效了,实际 {zoomed}");

        app.theme_applied = false;
        app.apply_theme(&ctx);
        let _ = ctx.run_ui_headless(egui::RawInput::default(), |_| {});
        assert_eq!(ctx.zoom_factor(), zoomed, "apply_theme 不该动界面缩放");
    }

    /// `apply_theme` 必须在**两套主题**下都把次级文字色换成过线的那一个.
    ///
    /// egui 默认的 `weak_text_color()` 落地后是浅色 2.89:1 / 深色 2.70:1(真机截图
    /// 里量的像素值),都低于本仓库给作者定的 3:1 —— 而 `validate` 会拦住作者显式
    /// 写下的同色值.这条钉住"界面自己也不能破自己定的规矩".
    ///
    /// 走 `ctx` 而不是直接调 `secondary_text_color`:真正要保证的是**它被接上了**,
    /// 纯函数自己的正确性由 `schema::contrast` 的测试管.
    #[test]
    fn apply_theme_installs_a_readable_secondary_text_color() {
        let ctx = egui::Context::default();
        for dark in [false, true] {
            let mut app = ConfigApp::new_for_test();
            app.dark_theme = dark;
            app.theme_applied = false;
            app.apply_theme(&ctx);

            let visuals = ctx.style_of(egui::Theme::Dark).visuals.clone();
            let weak = visuals.weak_text_color();
            let ratio = crate::schema::contrast_ratio(weak, visuals.panel_fill);
            assert!(
                ratio >= crate::schema::SECONDARY_TEXT_CONTRAST - 0.01,
                "深色主题:次级文字 {weak:?} 对面板只有 {ratio:.2}:1"
            );

            let visuals = ctx.style_of(egui::Theme::Light).visuals.clone();
            let weak = visuals.weak_text_color();
            let ratio = crate::schema::contrast_ratio(weak, visuals.panel_fill);
            assert!(
                ratio >= crate::schema::SECONDARY_TEXT_CONTRAST - 0.01,
                "浅色主题:次级文字 {weak:?} 对面板只有 {ratio:.2}:1"
            );
        }
    }

    /// **schema 的主题不能被系统深浅色顶掉**.
    ///
    /// `docs/style-guide.md` §10.4 写着「configen **当前未使用** `ThemePreference::System`,
    /// 切换必须显式」—— 但那是**意图**:代码里从没设过 `theme_preference`,它一直停在
    /// egui 的默认值 `System` 上.于是 `ctx.theme()` 跟着系统走,而 `set_visuals` 只写
    /// **当前**那个槽(`style_mut_of(ctx.theme(), …)`).
    ///
    /// 后果是:系统切一次深浅色,egui 就换去另一个槽,那边只有 `apply_readable_visuals`
    /// 刷过的 **egui 默认**配色 —— 用户看到界面自己变了样,而 schema 里的 `dark_theme`
    /// 纹丝没动.上面的 `apply_theme_installs_a_readable_secondary_text_color` 为什么
    /// 要把两个槽都刷一遍,根子也在这里.
    ///
    /// 断言取 `ctx.theme()` 而不是 `style_of(..)`:前者是「接下来用哪个槽」的唯一判据,
    /// 也是 0.36 里 `sync_window_theme` 拿去同步原生窗口标题栏的同一个值.
    #[test]
    fn schema_theme_is_not_overridden_by_the_system_theme() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        app.dark_theme = false;
        app.theme_applied = false;

        // 首帧系统是浅色 —— 真实启动就是这个次序:winit 先把 `system_theme` 交进来,
        // `ui()` 里才轮到 `apply_theme`.
        let input = |t: egui::Theme| egui::RawInput {
            system_theme: Some(t),
            ..Default::default()
        };
        let _ = ctx.run_ui_headless(input(egui::Theme::Light), |_| {});
        app.apply_theme(&ctx);
        assert_eq!(ctx.theme(), egui::Theme::Light);

        // 系统切到深色.schema 没动,界面必须纹丝不动.
        let out = ctx.run_ui_headless(input(egui::Theme::Dark), |_| {});
        assert_eq!(
            ctx.theme(),
            egui::Theme::Light,
            "系统换了深浅色,schema 的 dark_theme = false 应当纹丝不动"
        );

        // 「标题栏也跟着走」这半句得单独钉:0.36 默认开了 `Options::sync_window_theme`,
        // 它按 `theme_preference` 给原生窗口发 `SetTheme`(emilk/egui#8299).只断言
        // `ctx.theme()` 的话,把 `sync_window_theme` 关掉也照样绿 —— 而用户看见的恰恰
        // 是标题栏,不是 `ctx.theme()`.
        let sent: Vec<egui::SystemTheme> = out
            .viewport_output
            .values()
            .flat_map(|v| v.commands.iter())
            .filter_map(|c| match c {
                egui::ViewportCommand::SetTheme(t) => Some(*t),
                _ => None,
            })
            .collect();
        assert!(
            matches!(sent.last(), Some(egui::SystemTheme::Light)),
            "窗口标题栏该收到 SetTheme(Light),实收 {sent:?}"
        );
    }

    /// `motion.transition_ms` 必须真的落到 `Style::animation_time` 上.
    /// 这条字段从 v0.2.0 起就在 schema 里、文档里也写着,但渲染层**从没读过** ——
    /// 写了等于没写.这个测试是它「不再是个哑字段」的证据.
    #[test]
    fn transition_ms_lands_on_style_animation_time() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        install_session(&mut app, LEGACY_SCHEMA_ID, Some(250));
        app.active = Some(LEGACY_SCHEMA_ID.to_string());
        app.theme_applied = false;

        app.apply_theme(&ctx);

        assert_eq!(
            ctx.global_style().animation_time,
            0.25,
            "transition_ms = 250 应换算成 0.25 s"
        );
    }

    /// **回归守卫**:没写 `transition_ms` 时必须保持 egui 内置值.
    ///
    /// egui 自带 0.2 s,group 折叠 / 滚动条淡入 / 侧边栏收放都挂在它上面.若把
    /// 「没写」当成 0,所有老 schema 的折叠动画会从「有」变「无」—— 那是可见回归.
    #[test]
    fn absent_transition_ms_keeps_egui_builtin() {
        let ctx = egui::Context::default();
        let builtin = egui::Style::default().animation_time;
        let mut app = ConfigApp::new_for_test();
        install_session(&mut app, LEGACY_SCHEMA_ID, None);
        app.active = Some(LEGACY_SCHEMA_ID.to_string());
        app.theme_applied = false;

        app.apply_theme(&ctx);

        assert_eq!(
            ctx.global_style().animation_time,
            builtin,
            "没写 transition_ms 时不该动 egui 的内置动画时长"
        );
    }

    /// `Some(0)` 是**显式**要求瞬切,与「没写」不是一回事.
    #[test]
    fn transition_ms_zero_means_instant() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        install_session(&mut app, LEGACY_SCHEMA_ID, Some(0));
        app.active = Some(LEGACY_SCHEMA_ID.to_string());
        app.theme_applied = false;

        app.apply_theme(&ctx);

        assert_eq!(ctx.global_style().animation_time, 0.0);
    }

    /// 切 tab 要跟着换 —— 否则 A 的动画时长会一直管着 B.
    ///
    /// 复用现成的机制:切 tab(`activate` / `close_tab`)会把 `theme_applied` 置回
    /// false,下一帧 `apply_theme` 重跑.这里直接照着那个前提测.
    #[test]
    fn animation_time_follows_the_active_tab() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        // 必须关掉 legacy:`active_or_legacy_session` 在 legacy 模式下恒返回
        // LEGACY_SCHEMA_ID 那个 session,`self.active` 会被无视.
        app.legacy_mode = false;
        install_session(&mut app, LEGACY_SCHEMA_ID, Some(100));
        install_session(&mut app, "other", None);
        app.active = Some(LEGACY_SCHEMA_ID.to_string());
        app.theme_applied = false;
        app.apply_theme(&ctx);
        assert_eq!(ctx.global_style().animation_time, 0.1);

        // 切到没写 transition_ms 的 "other".
        app.active = Some("other".to_string());
        app.theme_applied = false;
        app.apply_theme(&ctx);

        assert_eq!(
            ctx.global_style().animation_time,
            egui::Style::default().animation_time,
            "切到没配置的 tab 后应回到 egui 内置值,而不是留着上一个 tab 的 0.1"
        );
    }
}
