use crate::info;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use crate::io::read_mtime;

use eframe::egui;

use crate::fonts::CjkFontLoader;
use crate::io::{
    load_schema_with_warning, run_post_save_async, truncate_for_log, write_output_from_cfg,
    PostSaveSummary, SchemaSource,
};
use crate::schema::SchemaLoadWarning;
use crate::schema::{effective_auto_save_interval_ms, ConfigSchema, OutputConfig, SaveMode};

/// 根据 schema.theme 决定 dark_theme 标志。
/// 缺省 / 无法识别 → 浅色（用户要求默认亮色）。
pub fn theme_is_dark(schema: &ConfigSchema) -> bool {
    schema.theme.as_deref() == Some("dark")
}
use crate::state::{AppState, UndoStack};
use crate::ui::render_item;

const TOAST_DURATION: Duration = Duration::from_secs(3);
/// 实时保存默认最小间隔：避免 DragValue 拖动时每帧 IO。
/// 实际间隔由 schema.output.auto_save_interval_ms 决定；缺省走 DEFAULT_AUTO_SAVE_INTERVAL_MS。
fn default_write_debounce() -> Duration {
    Duration::from_millis(crate::schema::DEFAULT_AUTO_SAVE_INTERVAL_MS)
}

pub struct ConfigApp {
    pub schema: ConfigSchema,
    pub state: AppState,
    pub source: SchemaSource,
    /// 当前输出文件路径（启动时从 schema 读，可被 "open" 按钮改）
    pub output_path: Option<PathBuf>,
    /// "open" 按钮下次弹出文件对话框的请求
    pub open_requested: bool,
    /// 自动保存模式下：是否有未写盘的修改（trigger debounce flush）
    /// 手动保存模式下：忽略此字段
    dirty: bool,
    /// 手动保存模式下：是否有"未应用"修改（影响状态栏 + Apply 按钮 enable）
    manual_pending: bool,
    last_write: Instant,
    /// 上次成功写盘的时间（Instant）。失败 / 未写盘 → None。
    last_save_at: Option<SystemTime>,
    /// 上次写盘的错误消息。成功 → None。启动后未写盘 → None。
    last_save_error: Option<String>,
    /// 帮助弹窗
    show_help: bool,
    /// 暗色主题（true = 暗，false = 亮；默认暗色）
    dark_theme: bool,
    /// 撤销/重做栈（每次 set 前 push 旧快照）
    undo_stack: UndoStack,
    /// 当前 schema 文件 mtime（用于检测外部改动）
    schema_mtime: Option<SystemTime>,
    /// 上次 check schema mtime 的时间（节流 2s）
    last_schema_check: Instant,
    pub toast: Option<Toast>,
    /// 后台加载 CJK 字体的句柄（启动期异步，update() 开头 poll）
    cjk_loader: CjkFontLoader,
    /// post_save 后台线程 → UI 线程的事件通道。保存成功后 fork 出去的
    /// "跑 shell 命令" 线程用这个把执行汇总发回来；update() 每帧 try_recv 一次。
    post_save_rx: std::sync::mpsc::Receiver<PostSaveSummary>,
    /// 给后台线程 clone 的 Sender（多线程共用一个 channel）。
    post_save_tx: std::sync::mpsc::Sender<PostSaveSummary>,
    /// 启动时 schema 加载告警（None = 加载成功或无 schema 文件；
    /// Some = 解析/读取失败，已 fallback 内置默认）。
    /// 渲染时弹窗显示，用户点 OK 后置 None。
    schema_load_warning: Option<SchemaLoadWarning>,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub shown_at: Instant,
}

#[derive(Clone, Copy)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

/// 把 SystemTime 格式化为 "YYYY-MM-DD HH:MM:SS"（本地时区）。
/// 失败回退 "?" 字符串。状态栏专用，体积小。
fn format_save_time(t: SystemTime) -> String {
    use time::macros::format_description;
    use time::OffsetDateTime;
    let dur = t.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let Ok(dt) = OffsetDateTime::from_unix_timestamp(dur.as_secs() as i64) else {
        return "?".into();
    };
    // 尝试拿本地时区偏移；失败时用 UTC
    let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    let local = dt.to_offset(offset);
    let fmt = format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
    local.format(&fmt).unwrap_or_else(|_| "?".into())
}

impl ConfigApp {
    pub fn new() -> Self {
        let t_start = Instant::now();
        let (post_save_tx, post_save_rx) = std::sync::mpsc::channel::<PostSaveSummary>();
        let (schema, source, schema_load_warning) = load_schema_with_warning();
        // 启动期解析/读取失败时弹窗提示（不影响使用，已经 fallback 内置默认）
        if let Some(w) = &schema_load_warning {
            info!(
                "[启动告警] schema {:?}: {}",
                w.kind,
                w.detail
            );
        }
        // 启动时若 output 文件存在，优先用其值（手动改 / 上次会话保留）；否则用 schema default
        let state = if let Some(cfg) = &schema.output {
            if cfg.path.is_file() {
                match crate::io::read_output(&cfg.path) {
                    Ok(overrides) => {
                        info!(
                            "从 {} 读取已有 values（{} 个 key）",
                            cfg.path.display(),
                            overrides.len()
                        );
                        AppState::from_schema_with_overrides(&schema, &overrides)
                    }
                    Err(e) => {
                        info!("读取 {} 失败: {e}，使用 schema default", cfg.path.display());
                        AppState::from_schema(&schema)
                    }
                }
            } else {
                info!(
                    "output 文件不存在（{}），使用 schema default 初始化",
                    cfg.path.display()
                );
                AppState::from_schema(&schema)
            }
        } else {
            AppState::from_schema(&schema)
        };
        let output_path = schema.output.as_ref().map(|o| o.path.clone());
        if let Some(p) = &output_path {
            info!("默认 output 路径: {}", p.display());
        } else {
            info!("schema 未指定 output 路径，启动后请点 open 选择");
        }
        // 提前算 schema_mtime（source 之后会被 move 进 struct）
        let schema_mtime = match &source {
            crate::io::SchemaSource::File(p) => read_mtime(p),
            crate::io::SchemaSource::Builtin => None,
        };
        // schema 马上要被 move 进 struct，先把 dark_theme 算出来
        let dark_theme = theme_is_dark(&schema);
        // 启动时是否需要立即写一次：仅当 output 存在且为自动模式
        let me_dirty_at_start = schema
            .output
            .as_ref()
            .map(|o| matches!(o.save_mode, SaveMode::Auto))
            .unwrap_or(false);
        let mut me = Self {
            schema,
            state,
            source,
            output_path: output_path.clone(),
            open_requested: false,
            // 自动模式 → 立即写一次；手动模式 → 不写（dirty=false，manual_pending=false）
            dirty: me_dirty_at_start,
            manual_pending: false,
            last_write: Instant::now() - default_write_debounce(),
            last_save_at: None,
            last_save_error: None,
            show_help: false,
            dark_theme,
            toast: None,
            cjk_loader: CjkFontLoader::spawn(),
            undo_stack: UndoStack::new(),
            schema_mtime,
            last_schema_check: Instant::now(),
            schema_load_warning,
            post_save_rx,
            post_save_tx,
        };
        // 启动时主动写一次（不依赖 update 循环）
        if output_path.is_some() {
            me.flush_if_dirty();
        }
        // 输出启动耗时（dev 模式实测 ~2ms）
        info!("ConfigApp::new() 总耗时: {:?}", t_start.elapsed());
        me
    }

    pub fn show_toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            shown_at: Instant::now(),
        });
    }

    fn render_toast(&self, ctx: &egui::Context) {
        if let Some(t) = &self.toast {
            let fill = match t.kind {
                ToastKind::Success => egui::Color32::from_rgb(40, 160, 80),
                ToastKind::Error => egui::Color32::from_rgb(200, 60, 60),
                ToastKind::Info => egui::Color32::from_rgb(60, 100, 180),
            };
            egui::Area::new(egui::Id::new("configen_toast"))
                .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -40.0))
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(fill)
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(&t.text).color(egui::Color32::WHITE));
                        });
                });
        }
    }

    /// 标记 state 已变更。
    /// - 自动模式：dirty=true → debounce 后自动 flush
    /// - 手动模式：manual_pending=true → 状态栏显示"未应用"；Apply 按钮置可点
    pub fn mark_dirty(&mut self) {
        if self.is_manual_mode() {
            self.manual_pending = true;
        } else {
            self.dirty = true;
        }
    }

    /// 当前是否手动模式（schema.output.save_mode == Manual）
    pub fn is_manual_mode(&self) -> bool {
        matches!(
            self.schema.output.as_ref().map(|o| o.save_mode),
            Some(SaveMode::Manual)
        )
    }

    /// 实际生效的自动保存 debounce。
    /// schema.output.auto_save_interval_ms → 缺省 DEFAULT_AUTO_SAVE_INTERVAL_MS。
    pub fn write_debounce(&self) -> Duration {
        Duration::from_millis(
            self.schema
                .output
                .as_ref()
                .map(effective_auto_save_interval_ms)
                .unwrap_or(crate::schema::DEFAULT_AUTO_SAVE_INTERVAL_MS),
        )
    }

    /// 自动保存：自动模式下若 dirty 且距上次写入 ≥ debounce，则写盘。
    /// 手动模式下不做任何事（写盘由 Apply 按钮触发）。
    fn flush_if_dirty(&mut self) {
        if self.is_manual_mode() {
            // 手动模式 → 不自动写；dirty 状态置灰（已被 mark_dirty 路由到 manual_pending）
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

    /// 立即写盘到当前 output_path。成功后更新 last_save_at / 清 last_save_error。
    /// 用于：
    ///   1. 自动模式的 debounce flush
    ///   2. 手动模式的 Apply 按钮
    ///   3. 启动期首次写
    ///   4. open_dialog 切路径后立即写
    fn do_write(&mut self) {
        let Some(path) = self.output_path.clone() else {
            // 没设输出路径 → 不写，只清 dirty / pending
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
                // 用 SystemTime（绝对时间）给 status bar 显示；Instant 是相对启动时间
                self.last_save_at = Some(SystemTime::now());
                self.last_save_error = None;
                // 保存成功后：若 schema 配置了 post_save 且 enabled，
                // 在后台线程跑命令；汇总结果通过 channel 发回 UI 线程显示 toast。
                if let Some(cfg) = self.schema.post_save.clone() {
                    if cfg.enabled && !cfg.commands.is_empty() {
                        run_post_save_async(cfg, path.clone(), self.post_save_tx.clone());
                    }
                }
            }
            Err(e) => {
                info!("保存失败 ({}): {e:?}", path.display());
                self.last_save_error = Some(format!("{e}"));
                self.show_toast(format!("保存失败：{e}"), ToastKind::Error);
                // BUG 修复：不清 dirty / manual_pending → 下次 update 走完 debounce 后自动重试
                // （清 dirty 会让磁盘满 / 权限错 / 文件被锁 一次性失败后永远不再写，
                //   用户后续修改再也不会落盘）。last_write 不更新，让 debounce 重置生效。
            }
        }
    }

    /// Apply 按钮回调：手动模式下立即写盘。
    /// 自动模式下也可调用（等价于 do_write）。
    fn apply_now(&mut self) {
        if self.output_path.is_none() {
            self.show_toast("未设置 output 路径，请先通过 File → Open 选择", ToastKind::Error);
            return;
        }
        if !self.manual_pending && !self.dirty {
            // 没东西可写
            self.show_toast("没有未应用的修改", ToastKind::Info);
            return;
        }
        // 强制立即写（绕过 debounce）
        self.last_write = Instant::now() - self.write_debounce();
        self.do_write();
        if self.last_save_error.is_none() {
            self.show_toast("已应用修改", ToastKind::Success);
        }
    }

    /// 打开文件对话框，让用户选新 output 路径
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
            // 立即写一次到新路径：用户期待"点 open → 文件立刻被创建"
            // 走 mark_dirty + debounce 150ms 后才写会有可感知的延迟。
            // 重置 last_write 让 do_write() 走完 if 分支直接写。
            self.last_write = Instant::now() - self.write_debounce();
            self.mark_dirty();
            // 强制立即 flush（不靠 update 循环）
            self.do_write();
            self.show_toast(format!("输出已切换到 {}", path.display()), ToastKind::Info);
        }
    }

    /// 每 5s 检查一次 schema 文件 mtime；变了就重载 + toast 提示
    fn check_schema_reload(&mut self) {
        // 节流：5s 一次（避免高频 stat 浪费 IO）
        if self.last_schema_check.elapsed() < Duration::from_secs(5) {
            return;
        }
        self.last_schema_check = Instant::now();

        // 内置默认 schema 没文件，不检查
        let schema_path = match &self.source {
            crate::io::SchemaSource::File(p) => p.clone(),
            crate::io::SchemaSource::Builtin => return,
        };

        // 读当前 mtime
        let current_mtime = match read_mtime(&schema_path) {
            Some(t) => t,
            None => {
                // 文件被删了 / 不可读 → 不动（保留旧 schema 继续工作）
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
                self.schema = new_schema;
                self.schema_mtime = Some(current_mtime);
                // 同步 state：保留同 key 旧值；新 key 用 default；旧 key 不在 schema 里 → 丢
                self.state.retain_for_schema(&self.schema);
                // 不重置 undo 栈（用户最近的改动可能仍可撤销）
                self.mark_dirty();
                self.show_toast("schema 已重新加载", ToastKind::Info);
            }
            Err(e) => {
                self.show_toast(format!("schema 重载失败：{e}"), ToastKind::Error);
            }
        }
    }

    /// 应用 dark_theme 到 ctx 的 visuals
    fn apply_theme(&self, ctx: &egui::Context) {
        if self.dark_theme {
            ctx.set_visuals(egui::Visuals::dark());
        } else {
            ctx.set_visuals(egui::Visuals::light());
        }
    }

    /// 菜单触发的撤销（复用 cmd+z 逻辑）
    fn undo_via_menu(&mut self) {
        if !self.undo_stack.can_undo() {
            return;
        }
        let current = self.state.values.clone();
        if let Some(prev) = self.undo_stack.undo(current) {
            self.state.apply_undo(prev);
            self.mark_dirty();
            self.show_toast("撤销", ToastKind::Info);
        }
    }

    /// 菜单触发的重做（复用 cmd+shift+z 逻辑）
    fn redo_via_menu(&mut self) {
        if !self.undo_stack.can_redo() {
            return;
        }
        let current = self.state.values.clone();
        if let Some(next) = self.undo_stack.redo(current) {
            self.state.apply_undo(next);
            self.mark_dirty();
            self.show_toast("重做", ToastKind::Info);
        }
    }

    /// 渲染底部状态栏：模式 + 保存状态 + 时间 [+ Apply 按钮（手动模式）]
    fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        // 浅灰背景 + 底部 panel 自带边框，让"状态栏"语义在视觉上明显。
        let is_dark = ui.visuals().dark_mode;
        let bg = if is_dark {
            egui::Color32::from_rgb(30, 30, 32)
        } else {
            egui::Color32::from_rgb(245, 245, 247)
        };
        egui::Frame::new()
            .fill(bg)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // 模式指示
                    // - auto：显示 (Xms) 节流间隔（给用户反馈多久写一次盘）
                    // - manual：节流间隔不生效（Apply 立即写），不显示避免误导
                    let mode_text = if self.is_manual_mode() {
                        "mode: manual".to_string()
                    } else {
                        format!("mode: auto ({}ms)", self.write_debounce().as_millis())
                    };
                    ui.label(egui::RichText::new(mode_text).weak());
                    ui.separator();

                    // 保存状态 + 时间
                    let (status_text, status_color) = self.status_summary();
                    ui.colored_label(status_color, status_text);
                    ui.separator();

                    // 手动模式：显示 Apply 按钮
                    if self.is_manual_mode() {
                        let can_apply = self.manual_pending && self.output_path.is_some();
                        let apply_btn = ui.add_enabled(can_apply, egui::Button::new("Apply"));
                        if apply_btn.clicked() {
                            self.apply_now();
                        }
                        if !can_apply {
                            apply_btn.on_disabled_hover_text(if self.output_path.is_none() {
                                "请先通过 File → Open 选择 output 路径"
                            } else {
                                "无未应用修改"
                            });
                        }
                    }
                });
            });
    }

    /// 状态栏的"保存状态"摘要：颜色 + 文本
    /// 返回 (text, color) — 包含时间戳（如果已写成功）
    fn status_summary(&self) -> (String, egui::Color32) {
        // 1. 手动模式 + 有未应用 → 黄色
        if self.is_manual_mode() && self.manual_pending {
            return (
                "● unsaved changes".to_string(),
                egui::Color32::from_rgb(220, 170, 50),
            );
        }
        // 2. 最近一次写盘失败 → 红色（无论自动/手动）
        if let Some(err) = &self.last_save_error {
            let time = self
                .last_save_at
                .as_ref()
                .map(|t| format_save_time(*t))
                .unwrap_or_default();
            return (
                format!("● save failed ({time}): {err}"),
                egui::Color32::from_rgb(200, 70, 70),
            );
        }
        // 3. 成功写盘过 → 绿色 + 时间
        if let Some(t) = &self.last_save_at {
            return (
                format!("● saved at {}", format_save_time(*t)),
                egui::Color32::from_rgb(80, 170, 80),
            );
        }
        // 4. 启动后还没写 → 灰色
        (
            "○ not saved yet".to_string(),
            egui::Color32::from_gray(140),
        )
    }

    /// 在系统文件管理器中定位当前 output 文件
    fn reveal_in_finder(&mut self) {
        let Some(path) = self.output_path.clone() else {
            self.show_toast("尚未设置 output 路径，请先点 open 选择", ToastKind::Info);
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
                self.show_toast(format!("定位失败：{e}"), ToastKind::Error);
            }
        }
    }
}

impl Default for ConfigApp {
    fn default() -> Self {
        Self::new()
    }
}

impl eframe::App for ConfigApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // 后台 CJK 字体加载完成？若完成，set_fonts（必须在主线程调）
        if let Some(fonts) = self.cjk_loader.try_take() {
            ui.ctx().set_fonts(fonts);
        }

        // 主题切换（应用 dark_theme 状态）
        self.apply_theme(ui.ctx());

        // Schema 自动重载：每 2s 检查 mtime，变了就重载
        self.check_schema_reload();

        // 撤销/重做快捷键（macOS 用 cmd，其他平台用 ctrl）
        let cmd_or_ctrl = if cfg!(target_os = "macos") {
            egui::Modifiers::COMMAND
        } else {
            egui::Modifiers::CTRL
        };
        let undo_pressed = ui.ctx().input(|i| {
            i.key_pressed(egui::Key::Z) && i.modifiers.contains(cmd_or_ctrl) && !i.modifiers.shift
        });
        // 重做只走 Cmd+Shift+Z（之前还有 Cmd+Y 兼容 Windows，已删除）
        let redo_pressed = ui.ctx().input(|i| {
            i.key_pressed(egui::Key::Z) && i.modifiers.contains(cmd_or_ctrl) && i.modifiers.shift
        });
        // Cmd+Shift+R / Ctrl+Shift+R：重置全部
        let reset_all_pressed = ui.ctx().input(|i| {
            i.key_pressed(egui::Key::R) && i.modifiers.contains(cmd_or_ctrl) && i.modifiers.shift
        });
        // Cmd+Enter / Ctrl+Enter：Apply（manual 模式专用 / auto 模式无操作）
        let apply_pressed = ui.ctx().input(|i| {
            i.key_pressed(egui::Key::Enter) && i.modifiers.contains(cmd_or_ctrl) && !i.modifiers.shift
        });
        if apply_pressed && self.is_manual_mode() {
            self.apply_now();
        }
        if reset_all_pressed {
            self.state.reset(&self.schema);
            self.undo_stack = UndoStack::new();
            self.mark_dirty();
            self.show_toast("已重置全部为默认", ToastKind::Info);
        }
        if undo_pressed && self.undo_stack.can_undo() {
            let current = self.state.values.clone();
            if let Some(prev) = self.undo_stack.undo(current) {
                self.state.apply_undo(prev);
                self.mark_dirty();
                self.show_toast("撤销", ToastKind::Info);
            }
        }
        if redo_pressed && self.undo_stack.can_redo() {
            let current = self.state.values.clone();
            if let Some(next) = self.undo_stack.redo(current) {
                self.state.apply_undo(next);
                self.mark_dirty();
                self.show_toast("重做", ToastKind::Info);
            }
        }

        // 顶部：不显示 heading（窗口标题栏已显示 title，避免重复）
        // ⚠ 顺序：side panel 必须在 CentralPanel 之前（egui 0.35 强制）
        egui::Panel::bottom("configen_status_bar")
            .resizable(false)
            .show(ui, |ui| {
                self.render_status_bar(ui);
            });
        egui::CentralPanel::default().show(ui, |ui| {
            // 顶部菜单栏（macOS / 跨平台通用样式）
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    // 是否显示 Open 由 schema.show_open_button 决定（默认 true）
                    if self.schema.show_open_button.unwrap_or(true) && ui.button("Open").clicked() {
                        self.open_dialog();
                        ui.close();
                    }
                    if let crate::io::SchemaSource::File(_) = &self.source {
                        if ui.button("重载 schema").clicked() {
                            // 强制重载（把 schema_mtime 设为 None 让下一次 check 立即生效）
                            self.schema_mtime = None;
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Edit", |ui| {
                    // Apply 仅在 manual 模式显示；disabled 时无意义
                    if self.is_manual_mode() {
                        let apply_label = if self.manual_pending {
                            "Apply"
                        } else {
                            "Apply (无可用)"
                        };
                        if ui.button(apply_label).clicked() {
                            self.apply_now();
                            ui.close();
                        }
                        ui.separator();
                    }
                    let undo_label = if self.undo_stack.can_undo() {
                        "撤销"
                    } else {
                        "撤销 (无可用)"
                    };
                    if ui.button(undo_label).clicked() {
                        self.undo_via_menu();
                        ui.close();
                    }
                    let redo_label = if self.undo_stack.can_redo() {
                        "重做"
                    } else {
                        "重做 (无可用)"
                    };
                    if ui.button(redo_label).clicked() {
                        self.redo_via_menu();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("重置全部为默认").clicked() {
                        self.state.reset(&self.schema);
                        self.undo_stack = UndoStack::new();
                        self.mark_dirty();
                        self.show_toast("已重置全部为默认", ToastKind::Info);
                        ui.close();
                    }
                });
                // View 菜单：主题由 schema 决定，UI 不再提供切换；只保留帮助入口
                ui.menu_button("View", |ui| {
                    if ui.button("帮助").clicked() {
                        self.show_help = !self.show_help;
                        ui.close();
                    }
                });
            });

            ui.horizontal(|ui| {
                // 字体稍大一点，让路径信息更醒目（不再 .small()）
                ui.label(egui::RichText::new(self.source.label()).weak());
            });

            // 当前 output 路径 + Show in Finder
            // 渲染方式跟 schema 那行完全一致：整段 .weak()，label 和 value 同色
            ui.horizontal(|ui| {
                let output_text = match &self.output_path {
                    Some(p) => format!("output: {}", p.display()),
                    None => "output: （未设置）".to_string(),
                };
                ui.label(egui::RichText::new(output_text).weak());
                let reveal_btn = ui.button("Show in Finder");
                if reveal_btn.clicked() {
                    self.reveal_in_finder();
                }
                // 没设 output 路径时按钮置灰，给视觉提示
                if self.output_path.is_none() {
                    reveal_btn.on_disabled_hover_text("请通过 File → Open 菜单项选择");
                }
            });

            // 配置项
            // ScrollArea 自动填满剩余空间（CentralPanel 已被 TopBottomPanel::bottom 挤压）
            egui::ScrollArea::vertical().show(ui, |ui| {
                let items: Vec<_> = self.schema.configs.clone();
                if items.is_empty() {
                    ui.weak("暂无配置项");
                } else {
                    for item in &items {
                        // render_item 内部用 set_with_undo 记录撤销快照；
                        // set_with_undo 会更新 state.dirty。
                        render_item(ui, &mut self.state, &mut self.undo_stack, item);
                    }
                }
                // **只有 state 真有未保存修改时才 mark**——避免每帧无脑 mark
                // 把 manual 模式刚 Apply 清掉的 manual_pending 立刻置回 true。
                if self.state.is_dirty() {
                    self.mark_dirty();
                    self.state.clear_dirty();
                }
            });
        });

        // post_save 后台线程 → UI：try_recv 所有待处理汇总（非阻塞）。
        // 失败 ≥ 1 条时弹一个 toast（合并多条失败成一次提示，避免连刷）。
        while let Ok(summary) = self.post_save_rx.try_recv() {
            if summary.failed > 0 {
                let detail = summary
                    .first_failure
                    .unwrap_or_else(|| "(未知错误)".to_string());
                let msg = truncate_for_log(
                    &format!(
                        "post_save：{}/{} 条失败（首条：{}）",
                        summary.failed, summary.total, detail
                    ),
                    240,
                );
                self.show_toast(msg, ToastKind::Error);
            }
            // 全部成功时保持静默，不打扰用户
        }

        // 自动保存（手动模式下 noop）
        self.flush_if_dirty();

        // toast 过期
        if let Some(t) = &self.toast {
            if t.shown_at.elapsed() >= TOAST_DURATION {
                self.toast = None;
            }
        }
        self.render_toast(ui.ctx());

        // 帮助弹窗：只能通过顶部 "帮助" 按钮手动打开/关闭（避免和文本框输入 ? 冲突）
        if self.show_help {
            self.render_help(ui.ctx());
        }

        // schema 加载告警弹窗：启动期解析/读取失败时显示，OK 关闭
        if self.schema_load_warning.is_some() {
            self.render_schema_warning(ui.ctx());
        }
    }
}

/// 渲染帮助 modal
impl ConfigApp {
/// 渲染 schema 加载告警弹窗。
/// 启动期 schema 解析/读取失败时显示，OK 按钮关闭（不影响使用）。
fn render_schema_warning(&mut self, ctx: &egui::Context) {
    let Some(warning) = self.schema_load_warning.clone() else {
        return;
    };
    let title = match warning.kind {
        crate::schema::SchemaLoadWarningKind::Parse => "schema 解析失败",
        crate::schema::SchemaLoadWarningKind::Read => "schema 读取失败",
    };
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.vertical(|ui| {
                ui.add_space(8.0);
                // 错误信息（红色高亮）
                let err_color = if ui.visuals().dark_mode {
                    egui::Color32::from_rgb(255, 150, 150)
                } else {
                    egui::Color32::from_rgb(180, 30, 30)
                };
                ui.label(egui::RichText::new(&warning.detail).color(err_color));
                // 路径
                if let Some(p) = &warning.path {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(p.display().to_string()).weak());
                }
                ui.add_space(6.0);
                // 行为说明（两行：fallback + 重载提示）
                ui.label(
                    egui::RichText::new(
                        "已使用内置默认 schema 继续运行。\n修复文件后，可通过 File → 重载 schema 重试。",
                    )
                    .weak(),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() {
                        self.schema_load_warning = None;
                    }
                });
            });
        });
}

    fn render_help(&mut self, ctx: &egui::Context) {
        egui::Window::new("帮助")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.add_space(8.0);
                    let cmd = if cfg!(target_os = "macos") {
                        "Cmd"
                    } else {
                        "Ctrl"
                    };
                    let row = |ui: &mut egui::Ui, keys: &str, desc: &str| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(keys).strong().monospace());
                            ui.label(desc);
                        });
                    };
                    row(ui, &format!("{cmd} + Z"), "撤销");
                    row(ui, &format!("{cmd} + Shift + Z"), "重做");
                    // 注：已删除 Cmd+Y（避免冗余）和 ? 键（避免和文本框输入 ? 冲突）
                    ui.add_space(4.0);
                    row(ui, "右键控件", "重置该字段为默认");
                    row(ui, &format!("{cmd} + Shift + R"), "重置全部为默认");
                    if self.is_manual_mode() {
                        row(ui, "Apply (菜单/状态栏)", "应用未保存的修改");
                    }
                    row(
                        ui,
                        "File → Open",
                        "切换 output 文件路径（需 schema.show_open_button）",
                    );
                    row(ui, "Show in Finder", "在 Finder 中定位 output");
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "当前模式：{}",
                            if self.is_manual_mode() { "manual (Apply 触发写盘)" } else { "auto (实时写盘)" }
                        )).weak(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("关闭").clicked() {
                            self.show_help = false;
                        }
                    });
                });
            });
    }
}
