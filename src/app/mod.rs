use crate::info;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use crate::io::read_mtime;

use eframe::egui;

use crate::fonts::CjkFontLoader;
use crate::io::{
    item_action_post_save, load_schema_with_warning, run_post_save_async, truncate_for_log,
    write_output_from_cfg, PostSaveSummary, SchemaSource,
};
use crate::schema::SchemaLoadWarning;
use crate::schema::{
    effective_auto_save_interval_ms, effective_pending_background, effective_pending_text,
    effective_success_background, effective_success_text, parse_color, ConfigSchema, OutputConfig,
    SaveMode,
};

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

pub struct ConfigApp {
    pub schema: ConfigSchema,
    pub state: AppState,
    pub source: SchemaSource,
    /// 当前输出文件路径(启动时从 schema 读,可被 "open" 按钮改)
    pub output_path: Option<PathBuf>,
    /// "open" 按钮下次弹出文件对话框的请求
    pub open_requested: bool,
    /// 自动保存模式下:是否有未写盘的修改(trigger debounce flush)
    /// 手动保存模式下:忽略此字段
    dirty: bool,
    /// 手动保存模式下:是否有"未应用"修改(影响状态栏 + Apply 按钮 enable)
    manual_pending: bool,
    last_write: Instant,
    /// 上次实际绘制一帧的时间(Instant).
    /// 用于 `compute_repaint_strategy` 计算"距离下次固定重绘还剩多久".
    last_repaint_at: Instant,
    /// 上次成功写盘的时间(Instant).失败 / 未写盘 → None.
    last_save_at: Option<SystemTime>,
    /// 上次写盘的错误消息.成功 → None.启动后未写盘 → None.
    last_save_error: Option<String>,
    /// 帮助弹窗
    show_help: bool,
    /// 暗色主题(true = 暗,false = 亮;默认亮色)
    dark_theme: bool,
    /// theme 是否已应用过 ctx(启动后 apply 一次;schema reload 时重置 → 再 apply 一次)
    theme_applied: bool,
    /// 撤销/重做栈(每次 set 前记录单字段 delta)
    undo_stack: UndoStack,
    /// 当前 schema 文件 mtime(用于检测外部改动)
    schema_mtime: Option<SystemTime>,
    /// 上次 check schema mtime 的时间(节流 2s)
    last_schema_check: Instant,
    pub toast: Option<Toast>,
    /// 后台加载 CJK 字体的句柄(启动期异步,update() 开头 poll)
    cjk_loader: CjkFontLoader,
    /// post_save 后台线程 → UI 线程的事件通道.保存成功后 fork 出去的
    /// "跑 shell 命令" 线程用这个把执行汇总发回来;update() 每帧 try_recv 一次.
    post_save_rx: std::sync::mpsc::Receiver<PostSaveSummary>,
    /// 给后台线程 clone 的 Sender(多线程共用一个 channel).
    post_save_tx: std::sync::mpsc::Sender<PostSaveSummary>,
    /// 启动时 schema 加载告警(None = 加载成功或无 schema 文件;
    /// Some = 解析/读取失败,已 fallback 内置默认).
    /// 渲染时弹窗显示,用户点 OK 后置 None.
    schema_load_warning: Option<SchemaLoadWarning>,
    /// post_save 错误历史(最近 N 条).状态栏右侧红点 + 错误窗口都从这里读.
    /// VecDeque 是 FIFO:超过 N 条时丢最老的.
    post_save_errors: std::collections::VecDeque<crate::io::PostSaveError>,
    /// 错误历史窗口是否打开
    show_post_save_errors_window: bool,
    /// 是否有尚未消化完的后台任务在飞.
    /// 由 spawn 处置 true,update 循环成功 drain 出 summary 后置 false.
    /// schedule_next_repaint 据此判断要不要继续做短间隔 repaint 轮询,
    /// 否则鼠标不动时后台执行结果永远卡在 channel 里.
    post_save_task_pending: bool,
}

#[derive(Clone)]
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub shown_at: Instant,
    /// true → 不自动过期,需用户点 X 关闭(错误 toast 永远需要确认)
    pub persistent: bool,
    /// 自定义背景色;None → render_toast 按 kind 选用默认色
    pub background: Option<egui::Color32>,
}

#[derive(Clone, Copy)]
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

impl ConfigApp {
    pub fn new() -> Self {
        // 分阶段统计启动耗时,便于直接定位 schema/状态或写盘瓶颈.
        let t_total = Instant::now();
        let mut timings = crate::telemetry::StartupTimings::default();
        let (post_save_tx, post_save_rx) = std::sync::mpsc::channel::<PostSaveSummary>();

        // ---- Phase 1: schema 加载 ----
        let t = Instant::now();
        let (schema, source, schema_load_warning) = load_schema_with_warning();
        // 启动期解析/读取失败时弹窗提示(不影响使用,已经 fallback 内置默认)
        if let Some(w) = &schema_load_warning {
            info!("[启动告警] schema {:?}: {}", w.kind, w.detail);
        }
        timings.schema_load = t.elapsed();

        // ---- Phase 2: state 初始化 ----
        let t = Instant::now();
        // 启动时若 output 文件存在,优先用其值(手动改 / 上次会话保留);否则用 schema default
        let state = if let Some(cfg) = &schema.output {
            if cfg.path.is_file() {
                match crate::io::read_output(&cfg.path) {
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
            } else {
                info!(
                    "output 文件不存在({}),使用 schema default 初始化",
                    cfg.path.display()
                );
                AppState::from_schema(&schema)
            }
        } else {
            AppState::from_schema(&schema)
        };
        timings.state_init = t.elapsed();

        // ---- Phase 3: derived 派生计算 ----
        let t = Instant::now();
        let output_path = schema.output.as_ref().map(|o| o.path.clone());
        if let Some(p) = &output_path {
            info!("默认 output 路径: {}", p.display());
        } else {
            info!("schema 未指定 output 路径,启动后请点 open 选择");
        }
        // 提前算 schema_mtime(source 之后会被 move 进 struct)
        let schema_mtime = match &source {
            crate::io::SchemaSource::File(p) => read_mtime(p),
            crate::io::SchemaSource::Builtin => None,
        };
        // schema 马上要被 move 进 struct,先把 dark_theme 算出来
        let dark_theme = theme_is_dark(&schema);
        // 启动时是否需要立即写一次:仅当 output 存在且为自动模式
        let me_dirty_at_start = schema
            .output
            .as_ref()
            .map(|o| matches!(o.save_mode, SaveMode::Auto))
            .unwrap_or(false);
        timings.derived = t.elapsed();

        // ---- Phase 4: struct 字面量 + channel 构造 ----
        let t = Instant::now();
        let mut me = Self {
            schema,
            state,
            source,
            output_path: output_path.clone(),
            open_requested: false,
            // 自动模式 → 立即写一次;手动模式 → 不写(dirty=false,manual_pending=false)
            dirty: me_dirty_at_start,
            manual_pending: false,
            last_write: Instant::now() - default_write_debounce(),
            last_repaint_at: Instant::now(),
            last_save_at: None,
            last_save_error: None,
            show_help: false,
            dark_theme,
            theme_applied: false,
            toast: None,
            cjk_loader: CjkFontLoader::spawn(),
            undo_stack: UndoStack::new(),
            schema_mtime,
            last_schema_check: Instant::now(),
            schema_load_warning,
            post_save_rx,
            post_save_tx,
            post_save_errors: std::collections::VecDeque::new(),
            show_post_save_errors_window: false,
            post_save_task_pending: false,
        };
        timings.struct_init = t.elapsed();

        // ---- Phase 5: 启动期 first flush ----
        let t = Instant::now();
        if output_path.is_some() {
            me.flush_if_dirty();
        }
        timings.first_flush = t.elapsed();

        // ---- 总耗时 + 输出 telemetry ----
        timings.total = t_total.elapsed();
        info!("[启动 telemetry] {}", timings.format_summary());
        me
    }

    /// 显示一个普通 toast(3 秒后自动消失).
    /// 不替换已经在显示的 persistent toast(避免错过错误信息).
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

    /// 同 `show_toast`,但允许指定自定义背景色.用于 action toast
    /// (浅蓝 = 进行中,绿色 = 已完成)等需要区分通用 kind 默认色的场景.
    pub fn show_toast_with_bg(
        &mut self,
        text: impl Into<String>,
        kind: ToastKind,
        background: Option<egui::Color32>,
    ) {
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
            background,
        });
    }

    /// 显示一个错误 toast.persistent=true:不会自动消失,需要用户点 X 关掉.
    /// 会替换任何现有的 toast(包括 persistent 错误 toast),让用户看到最新错误.
    pub fn show_toast_error(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            kind: ToastKind::Error,
            shown_at: Instant::now(),
            persistent: true,
            background: None,
        });
    }

    fn render_toast(&mut self, ctx: &egui::Context) {
        let Some(t) = self.toast.clone() else {
            return;
        };
        // 自定义背景色优先;None 时按 ToastKind 选用通用默认
        let fill = t.background.unwrap_or_else(|| match t.kind {
            ToastKind::Success => egui::Color32::from_rgb(40, 160, 80),
            ToastKind::Error => egui::Color32::from_rgb(200, 60, 60),
            ToastKind::Info => egui::Color32::from_rgb(60, 100, 180),
        });
        // 限制 toast 最大宽度 = 屏幕宽度 - 40px 边距,长文本自动换行不会超出屏幕
        // egui 0.35 用 ctx.viewport_rect() 拿视口大小;留 40px 左右边距避免贴边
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
                        // horizontal_wrapped: 横向排,空间不够时自动换到下一行
                        // (普通 ui.horizontal 不会换 → 长 toast 会撑出屏幕右边)
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new(&t.text).color(egui::Color32::WHITE));
                            if t.persistent {
                                ui.add_space(8.0);
                                // 关闭按钮:白字无边框,hover 时高亮.
                                // 用 ASCII "X" 而不是 "×"(U+00D7) 或 "✕"(U+2715),
                                // egui 默认 OpenSans 字体里这两个都不一定有 glyph,
                                // 渲染会变.notdef(豆腐块)."X" 100% 在所有字体里.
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

    /// 当前是否手动模式(schema.output.save_mode == Manual)
    pub fn is_manual_mode(&self) -> bool {
        matches!(
            self.schema.output.as_ref().map(|o| o.save_mode),
            Some(SaveMode::Manual)
        )
    }

    /// 实际生效的自动保存 debounce.
    /// schema.output.auto_save_interval_ms → 缺省 DEFAULT_AUTO_SAVE_INTERVAL_MS.
    pub fn write_debounce(&self) -> Duration {
        Duration::from_millis(
            self.schema
                .output
                .as_ref()
                .map(effective_auto_save_interval_ms)
                .unwrap_or(crate::schema::DEFAULT_AUTO_SAVE_INTERVAL_MS),
        )
    }

    /// 自动保存:自动模式下若 dirty 且距上次写入 >= debounce,则写盘.
    /// 手动模式下不做任何事(写盘由 Apply 按钮触发).
    fn flush_if_dirty(&mut self) {
        if self.is_manual_mode() {
            // 手动模式 → 不自动写;dirty 状态置灰(已被 mark_dirty 路由到 manual_pending)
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

    /// 立即写盘到当前 output_path.成功后更新 last_save_at / 清 last_save_error.
    /// 用于:
    /// 1. 自动模式的 debounce flush
    /// 2. 手动模式的 Apply 按钮
    /// 3. 启动期首次写
    /// 4. open_dialog 切路径后立即写
    fn do_write(&mut self) {
        let Some(path) = self.output_path.clone() else {
            // 没设输出路径 → 不写,只清 dirty / pending
            self.dirty = false;
            self.manual_pending = false;
            return;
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
                let now = Instant::now();
                self.last_write = now;
                // 用 SystemTime(绝对时间)给 status bar 显示;Instant 是相对启动时间
                self.last_save_at = Some(SystemTime::now());
                self.last_save_error = None;
                // 保存成功后:若 schema 配置了 post_save 且 enabled,
                // 在后台线程跑命令;汇总结果通过 channel 发回 UI 线程显示 toast.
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
                        // 标记有 in-flight 任务,让 schedule_next_repaint
                        // 在没有输入事件时也能短间隔唤醒去 drain 汇总.
                        self.post_save_task_pending = true;
                    }
                }
            }
            Err(e) => {
                info!("保存失败 ({}): {e:?}", path.display());
                self.last_save_error = Some(format!("{e}"));
                self.show_toast_error(format!("保存失败:{e}"));
                // 保留 dirty / manual_pending 且不更新 last_write,让临时 IO 故障可自动重试.
            }
        }
    }

    /// Apply 按钮回调:手动模式下立即写盘.
    /// 自动模式下也可调用(等价于 do_write).
    fn apply_now(&mut self) {
        if self.output_path.is_none() {
            self.show_toast_error("未设置 output 路径,请先通过 File → Open 选择");
            return;
        }
        if !self.manual_pending && !self.dirty {
            // 没东西可写
            self.show_toast("没有未应用的修改", ToastKind::Info);
            return;
        }
        // 强制立即写(绕过 debounce)
        self.last_write = Instant::now() - self.write_debounce();
        self.do_write();
        if self.last_save_error.is_none() {
            self.show_toast("已应用修改", ToastKind::Success);
        }
    }

    /// 读出 ui 层塞进 egui memory 的按钮点击队列,逐条转给 `run_action`.
    /// 每帧清空,避免重复触发.
    fn poll_action_clicks(&mut self, ctx: &egui::Context) {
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

    /// 处理单个字段命令按钮的点击:
    /// 1. 若有未保存修改,先 `do_write` 落盘(确保 `${output_path}` 替换的是最新文件)
    /// 2. 在后台线程跑该按钮的 `commands`
    ///
    /// 失败/缺路径/按钮找不到都通过 toast 反馈用户;成功则静默,与 post_save 一致.
    ///
    /// 注意:`do_write` 自身也会触发 `post_save`(若配置并启用),所以一次按钮点击可能
    /// 同时跑出"保存后钩子"和"按钮命令"两组 background 任务,这是预期行为:
    /// 按钮命令是 post_save 之外的补充,二者各自带独立 origin 标签.
    fn run_action(&mut self, item_key: &str, action_idx: usize) {
        let Some(path) = self.output_path.clone() else {
            self.show_toast_error("未设置 output 路径,请先通过 File -> Open 选择");
            return;
        };
        // 仅在有未落盘修改时才写,避免 auto 模式下文件本就最新时做无谓 IO
        if self.dirty || self.manual_pending {
            self.do_write();
            if self.last_save_error.is_some() {
                // do_write 内部已弹过 toast,不再重复
                return;
            }
        }
        let Some(item) = self.schema.configs.iter().find(|i| i.key == item_key) else {
            self.show_toast_error(format!("未找到 item: {item_key}"));
            return;
        };
        let Some(action) = item.actions.as_ref().and_then(|a| a.get(action_idx)) else {
            self.show_toast_error(format!("未找到 action: {item_key}[{action_idx}]"));
            return;
        };
        let label = action.label.clone();
        let pending_text = effective_pending_text(action);
        let pending_bg = parse_color(&effective_pending_background(action));
        let success_text = effective_success_text(action);
        let success_bg = effective_success_background(action);
        let origin = format!("action:{}.{}", item_key, label);
        let cfg = item_action_post_save(action);
        // 立即提示用户点击已生效,避免命令耗时长时无反馈.浅蓝色背景区分通用 Info toast.
        self.show_toast_with_bg(pending_text, ToastKind::Info, pending_bg);
        run_post_save_async(
            cfg,
            path,
            self.post_save_tx.clone(),
            origin,
            Some(label),
            Some(success_text),
            Some(success_bg),
        );
        // 同 do_write: 通知 update 循环有 in-flight 任务需要轮询.
        self.post_save_task_pending = true;
    }

    /// 打开文件对话框,让用户选新 output 路径
    fn open_dialog(&mut self) {
        let mut dlg = rfd::FileDialog::new().add_filter("JSON", &["json"]);
        if let Some(p) = &self.output_path {
            if let Some(parent) = p.parent() {
                dlg = dlg.set_directory(parent);
            }
            if let Some(name) = p.file_name() {
                dlg = dlg.set_file_name(name.to_string_lossy().into_owned());
            }
        }
        if let Some(path) = dlg.save_file() {
            self.output_path = Some(path.clone());
            // 立即写一次到新路径:用户期待"点 open → 文件立刻被创建"
            // 走 mark_dirty + debounce 150ms 后才写会有可感知的延迟.
            // 重置 last_write 让 do_write() 走完 if 分支直接写.
            self.last_write = Instant::now() - self.write_debounce();
            self.mark_dirty();
            // 强制立即 flush(不靠 update 循环)
            self.do_write();
            self.show_toast(format!("输出已切换到 {}", path.display()), ToastKind::Info);
        }
    }

    /// 每 5s 检查一次 schema 文件 mtime;变了就重载 + toast 提示
    fn check_schema_reload(&mut self) {
        // 节流:5s 一次(避免高频 stat 浪费 IO)
        if self.last_schema_check.elapsed() < Duration::from_secs(5) {
            return;
        }
        self.last_schema_check = Instant::now();

        // 内置默认 schema 没文件,不检查
        let schema_path = match &self.source {
            crate::io::SchemaSource::File(p) => p.clone(),
            crate::io::SchemaSource::Builtin => return,
        };

        // 读当前 mtime
        let current_mtime = match read_mtime(&schema_path) {
            Some(t) => t,
            None => {
                // 文件暂时不可读时保留内存中的 schema,避免界面失去可用配置.
                return;
            }
        };

        // 没变
        if Some(current_mtime) == self.schema_mtime {
            return;
        }

        // 变了 → 读 + parse
        match std::fs::read_to_string(&schema_path) {
            Ok(raw) => {
                let new_schema = crate::schema::parse_schema(&raw);
                // 重新评估 dark_theme(schema 的 theme 字段可能变了)
                self.dark_theme = theme_is_dark(&new_schema);
                // 让下一次 update() 自动把新 theme 应用到 ctx
                self.theme_applied = false;
                self.schema = new_schema;
                self.schema_mtime = Some(current_mtime);
                // 仅保留新 schema 仍声明的值,避免已删除字段重新写回 output.
                self.state.retain_for_schema(&self.schema);
                // 不重置 undo 栈(用户最近的改动可能仍可撤销)
                self.mark_dirty();
                self.show_toast("schema 已重新加载", ToastKind::Info);
            }
            Err(e) => {
                self.show_toast_error(format!("schema 重载失败:{e}"));
            }
        }
    }

    /// 应用 dark_theme 到 ctx 的 visuals.**幂等**:只有 theme_applied=false 时
    /// 才真正调 set_visuals.避免每帧重建 Visuals(Visuals::dark() 会克隆整个
    /// 默认 Style,大概 ~30+ 个嵌套结构,即使数据未变每帧都重做也是纯浪费).
    /// schema 重新加载时把 theme_applied 置 false → 下次调用自动重 apply.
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

    /// 菜单触发的撤销(复用 cmd+z 逻辑)
    fn undo_via_menu(&mut self) {
        if !self.undo_stack.can_undo() {
            return;
        }
        if let Some(prev) = self.undo_stack.undo(&self.state) {
            self.state.apply_undo_entry(prev);
            self.mark_dirty();
            self.show_toast("撤销", ToastKind::Info);
        }
    }

    /// 菜单触发的重做(复用 cmd+shift+z 逻辑)
    fn redo_via_menu(&mut self) {
        if !self.undo_stack.can_redo() {
            return;
        }
        if let Some(next) = self.undo_stack.redo(&self.state) {
            self.state.apply_undo_entry(next);
            self.mark_dirty();
            self.show_toast("重做", ToastKind::Info);
        }
    }

    /// 在系统文件管理器中定位当前 output 文件
    fn reveal_in_finder(&mut self) {
        let Some(path) = self.output_path.clone() else {
            self.show_toast("尚未设置 output 路径,请先点 open 选择", ToastKind::Info);
            return;
        };
        match crate::io::reveal_in_file_manager(&path) {
            Ok(()) => {
                self.show_toast(
                    format!("已在文件管理器中定位 {}", path.display()),
                    ToastKind::Info,
                );
            }
            Err(e) => {
                self.show_toast_error(format!("定位失败:{e}"));
            }
        }
    }
}

impl Default for ConfigApp {
    fn default() -> Self {
        Self::new()
    }
}

impl ConfigApp {
    /// 测试 / 集成测试用构造函数:不启动 CJK 字体后台线程,
    /// 跳过 telemetry 计时,默认不脏、不挂 toast.
    /// 集成测试在 `tests/` 下作为独立 crate 编译,无法使用
    /// `#[cfg(test)]` 标注的方法,所以这里用 `#[doc(hidden)]` 暴露.
    #[doc(hidden)]
    pub fn new_for_test() -> Self {
        let (post_save_tx, post_save_rx) = std::sync::mpsc::channel();
        let schema = crate::schema::default_schema();
        let dark_theme = theme_is_dark(&schema);
        let state = AppState::from_schema(&schema);
        Self {
            schema,
            state,
            source: crate::io::SchemaSource::Builtin,
            output_path: None,
            open_requested: false,
            dirty: false,
            manual_pending: false,
            last_write: Instant::now(),
            last_repaint_at: Instant::now(),
            last_save_at: None,
            last_save_error: None,
            show_help: false,
            dark_theme,
            theme_applied: true,
            toast: None,
            cjk_loader: CjkFontLoader::done(),
            undo_stack: UndoStack::new(),
            schema_mtime: None,
            last_schema_check: Instant::now(),
            schema_load_warning: None,
            post_save_rx,
            post_save_tx,
            post_save_errors: std::collections::VecDeque::new(),
            show_post_save_errors_window: false,
            post_save_task_pending: false,
        }
    }
}

impl eframe::App for ConfigApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // 记录本次实际绘制时间;`compute_repaint_strategy` 用来算
        // "距离下次固定重绘(若配置)还剩多久".
        self.last_repaint_at = Instant::now();
        // 后台 CJK 字体加载完成?若完成,set_fonts(必须在主线程调).
        // set_fonts 标记字体需要重建,当前帧仍用旧字;立即 request_repaint
        // 让下一帧以新字体渲染,避免中文豆腐块在鼠标不动时持续可见.
        if let Some(fonts) = self.cjk_loader.try_take() {
            ui.ctx().set_fonts(fonts);
            ui.ctx().request_repaint();
        }

        // 快捷键处理(undo/redo/reset/apply)
        keyboard::handle_keyboard_input(self, ui.ctx());

        // 主题切换(应用 dark_theme 状态)
        self.apply_theme(ui.ctx());

        // Schema 自动重载:每 2s 检查 mtime,变了就重载
        self.check_schema_reload();

        // Panel 必须先于 CentralPanel 创建,以符合 egui 的布局约束.
        egui::Panel::bottom("configen_status_bar")
            .resizable(false)
            .show(ui, |ui| {
                status_bar::render_status_bar(self, ui);
            });
        egui::CentralPanel::default().show(ui, |ui| {
            // 顶部菜单栏(macOS / 跨平台通用样式)
            menu::render_menu_bar(self, ui);

            ui.horizontal(|ui| {
                // schema 来源使用弱化颜色,同时保持足够字号便于定位路径.
                ui.label(egui::RichText::new(self.source.label()).weak());
            });

            // 当前 output 路径 + Show in Finder
            // 渲染方式跟 schema 那行完全一致:整段.weak(),label 和 value 同色
            ui.horizontal(|ui| {
                let output_text = match &self.output_path {
                    Some(p) => format!("output: {}", p.display()),
                    None => "output: (未设置)".to_string(),
                };
                ui.label(egui::RichText::new(output_text).weak());
                // 缺路径时按钮禁用(不只是 hover 提示)----视觉上明显是 disabled 状态
                let reveal_btn = ui.add_enabled(
                    self.output_path.is_some(),
                    egui::Button::new("Show in Finder"),
                );
                if reveal_btn.clicked() {
                    self.reveal_in_finder();
                }
                if self.output_path.is_none() {
                    reveal_btn.on_disabled_hover_text("请通过 File → Open 菜单项选择");
                }
            });

            // 配置项
            // ScrollArea 自动填满剩余空间(CentralPanel 已被 TopBottomPanel::bottom 挤压)
            egui::ScrollArea::vertical().show(ui, |ui| {
                // 直接 iter &self.schema.configs ---- ConfigItem 实现了 Clone 但这里只读
                // 不需要 clone.每帧 clone 整个 Vec(ConfigItem 字段含 String/Option/Value)
                // 在 50+ 项 schema 下是几百 KB 的栈分配 + 深拷贝,纯浪费.
                if self.schema.configs.is_empty() {
                    ui.weak("暂无配置项");
                } else {
                    for item in &self.schema.configs {
                        // render_item 内部用 set_with_undo 记录撤销快照;
                        // set_with_undo 会更新 state.dirty.
                        render_item(ui, &mut self.state, &mut self.undo_stack, item);
                    }
                }
                // **只有 state 真有未保存修改时才 mark**----避免每帧无脑 mark
                // 把 manual 模式刚 Apply 清掉的 manual_pending 立刻置回 true.
                if self.state.is_dirty() {
                    self.mark_dirty();
                    self.state.clear_dirty();
                }
            });
        });

        // 字段命令按钮点击 -> 先保存再后台跑命令(与 post_save 走同一条通道).
        // 每条点击独立处理,避免一次保存后按钮被丢弃.
        self.poll_action_clicks(ui.ctx());

        // post_save 后台线程 → UI:try_recv 所有待处理汇总(非阻塞).
        // 失败 >= 1 条时弹一个 toast(合并多条失败成一次提示,避免连刷).
        // 成功 drain 至少一条 → 之前的 spawn 已经完成,可以摘掉 pending 标记.
        // Empty 时不动 flag:同帧内可能刚 spawn,绝不能误清.
        let mut post_save_drained_any = false;
        while let Ok(summary) = self.post_save_rx.try_recv() {
            post_save_drained_any = true;
            if summary.failed > 0 {
                // 1. 弹一个 persistent 红色 toast(带 X 按钮),用户必须主动关掉
                let detail = summary
                    .first_failure
                    .unwrap_or_else(|| "(未知错误)".to_string());
                let msg = truncate_for_log(
                    &format!(
                        "{}:{}/{} 条失败(首条:{})",
                        summary.origin, summary.failed, summary.total, detail
                    ),
                    240,
                );
                self.show_toast_error(msg);
                // 2. 写错误历史(供状态栏红点 + 错误窗口用;保留完整 stderr/stdout)
                for err in summary.errors {
                    self.post_save_errors.push_back(err);
                    if self.post_save_errors.len() > POST_SAVE_ERROR_LIMIT {
                        self.post_save_errors.pop_front();
                    }
                }
            } else if let Some(label) = &summary.action_label {
                // 字段命令按钮全部成功 → 弹 Success toast(绿色背景),3s 自动消失.
                let text = summary
                    .success_text
                    .clone()
                    .unwrap_or_else(|| format!("已完成: {label}"));
                let bg = summary.success_background.as_deref().and_then(parse_color);
                self.show_toast_with_bg(text, ToastKind::Success, bg);
            }
            // post_save 全部成功时保持静默,不打扰用户(沿用旧行为).
        }
        if post_save_drained_any {
            self.post_save_task_pending = false;
        }

        // 自动保存(手动模式下 noop)
        self.flush_if_dirty();

        // toast 过期(非 persistent 才自动消失;persistent 错误 toast 由用户 X 关闭)
        if let Some(t) = &self.toast {
            if !t.persistent && t.shown_at.elapsed() >= TOAST_DURATION {
                self.toast = None;
            }
        }
        self.render_toast(ui.ctx());

        // 帮助弹窗:只能通过顶部 "帮助" 按钮手动打开/关闭(避免和文本框输入? 冲突)
        if self.show_help {
            modals::render_help(self, ui.ctx());
        }

        // schema 加载告警弹窗:启动期解析/读取失败时显示,OK 关闭
        if self.schema_load_warning.is_some() {
            modals::render_schema_warning(self, ui.ctx());
        }

        // post_save 错误历史窗口:状态栏红点点击触发
        if self.show_post_save_errors_window {
            self.render_post_save_errors_window(ui.ctx());
        }

        // egui 默认只在收到输入事件时才重绘.但 configen 几条路径
        // (CJK 字体加载、后台任务回收、toast 自动消失、debounce 写盘、
        // schema mtime 轮询)依赖时间推进,不主动唤醒就"鼠标不动就卡住".
        // 在 update 末尾统一次性 schedule 下次必要的唤醒时刻.
        self.schedule_next_repaint(ui.ctx());
    }
}

/// 渲染帮助 modal
// =============================================================================
// =============================================================================
mod keyboard;
mod menu;
mod modals;
mod status_bar;

impl ConfigApp {
    /// 计算并安排下一次必要的 UI 重绘.
    ///
    /// 取以下路径中最早需要醒来的时刻,统一用 `request_repaint_after` 安排:
    /// 1. **CJK 字体未就绪**:100ms 轮询直到 `set_fonts` 完成.
    /// 2. **后台任务 in-flight**(`post_save_task_pending`):100ms 轮询
    ///    直到 drain 出汇总;否则后台结果永远卡在 channel 里.
    /// 3. **toast 非 persistent**:剩余有效时长(`TOAST_DURATION - elapsed`).
    /// 4. **auto save debounce**:dirty 时距离可写盘的剩余时间.
    /// 5. **schema mtime 节流**:距离下次检查的剩余时间(5s).
    ///
    /// 空闲时只用一次 schedule 覆盖所有待办;最坏延迟就是这里算出来的间隔.
    /// 计算下一次必要的 repaint 间隔.
    ///
    /// 约定:
    /// - `None`            :无待办,可以完全 idle,不安排唤醒.
    /// - `Some(ZERO)`      :有任务已到期(如 debounce),应立即唤醒.
    /// - `Some(d > 0)`     :d 毫秒后唤醒.
    ///
    /// 实际计算委托给纯函数 [`compute_repaint_strategy`],此处只收集状态.
    fn compute_next_repaint(&self) -> Option<Duration> {
        compute_repaint_strategy(
            self.cjk_loader.is_done(),
            self.post_save_task_pending,
            self.toast
                .as_ref()
                .map(|t| (t.persistent, t.shown_at.elapsed())),
            self.dirty,
            self.last_write.elapsed(),
            self.write_debounce(),
            self.last_schema_check.elapsed(),
            crate::schema::effective_repaint_interval(&self.schema),
            self.last_repaint_at.elapsed(),
        )
    }

    fn schedule_next_repaint(&self, ctx: &egui::Context) {
        match self.compute_next_repaint() {
            Some(Duration::ZERO) => ctx.request_repaint(),
            Some(d) => ctx.request_repaint_after(d),
            None => {} // 完全 idle,不唤醒
        }
    }

    /// 当前累积的 post_save 错误数(供状态栏红点显示)
    pub fn post_save_error_count(&self) -> usize {
        self.post_save_errors.len()
    }

    /// 渲染 post_save 错误历史窗口.
    /// - 可滚动列表,按时间倒序展示(最新在最上)
    /// - 每条显示:编号 + command + exit code + 时间;stderr / stdout 用 monospace 红色展示
    /// - 顶栏:清空按钮 + 错误总数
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
                        // 倒序:最新的在上面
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
                                    // 右上角:Open log 按钮 + 时间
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
        // 关闭后(或仍开着)统一处理 reveal:复用已有的 reveal_in_file_manager
        // (macOS open -R / Windows explorer / Linux xdg-open)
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
}
