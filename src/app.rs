use crate::info;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use crate::io::read_mtime;

use eframe::egui;

use crate::fonts::CjkFontLoader;
use crate::io::{
    load_schema, write_output_from_cfg, SchemaSource,
};
use crate::schema::{ConfigSchema, OutputConfig};
use crate::state::{AppState, UndoStack};
use crate::ui::render_item;

const TOAST_DURATION: Duration = Duration::from_secs(3);
/// 实时保存最小间隔：避免 DragValue 拖动时每帧 IO
const WRITE_DEBOUNCE: Duration = Duration::from_millis(150);

pub struct ConfigApp {
    pub schema: ConfigSchema,
    pub state: AppState,
    pub source: SchemaSource,
    /// 当前输出文件路径（启动时从 schema 读，可被 "open" 按钮改）
    pub output_path: Option<PathBuf>,
    /// "open" 按钮下次弹出文件对话框的请求
    pub open_requested: bool,
    /// 实时保存的 debounce
    dirty: bool,
    last_write: Instant,
    /// 快捷键帮助弹窗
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

impl ConfigApp {
    pub fn new() -> Self {
        let t_start = Instant::now();
        let (schema, source) = load_schema();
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
                        info!(
                            "读取 {} 失败: {e}，使用 schema default",
                            cfg.path.display()
                        );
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
        let mut me = Self {
            schema,
            state,
            source,
            output_path: output_path.clone(),
            open_requested: false,
            dirty: true, // 启动时立即写一次（创建文件 + 应用 default）
            last_write: Instant::now() - WRITE_DEBOUNCE,
            show_help: false,
            dark_theme: true,
            toast: None,
            cjk_loader: CjkFontLoader::spawn(),
            undo_stack: UndoStack::new(),
            schema_mtime,
            last_schema_check: Instant::now(),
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
                            ui.label(
                                egui::RichText::new(&t.text)
                                    .color(egui::Color32::WHITE),
                            );
                        });
                });
        }
    }

    /// 标记 state 已变更，下次 update 末尾会写盘
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// 实时保存：若 dirty 且距上次写入 ≥ WRITE_DEBOUNCE，则写盘
    fn flush_if_dirty(&mut self) {
        if !self.dirty {
            return;
        }
        if self.last_write.elapsed() < WRITE_DEBOUNCE {
            return;
        }
        let Some(path) = self.output_path.clone() else {
            // 没设输出路径 → 不写，只清 dirty
            self.dirty = false;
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
        };
        match write_output_from_cfg(&cfg, &self.schema, &self.state) {
            Ok(()) => {
                self.dirty = false;
                self.last_write = Instant::now();
            }
            Err(e) => {
                info!("自动保存失败 ({}): {e:?}", path.display());
                self.show_toast(format!("保存失败：{e}"), ToastKind::Error);
                // BUG 修复：不清 dirty → 下次 update 走完 debounce 后自动重试
                // （清 dirty 会让磁盘满 / 权限错 / 文件被锁 一次性失败后永远不再写，
                //   用户后续修改再也不会落盘）。last_write 不更新，让 debounce 重置生效。
            }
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
            // 重置 last_write 让 flush_if_dirty() 走完 if 分支直接写。
            self.last_write = Instant::now() - WRITE_DEBOUNCE;
            self.mark_dirty();
            self.show_toast(
                format!("输出已切换到 {}", path.display()),
                ToastKind::Info,
            );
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
        if !self.undo_stack.can_undo() { return; }
        let current = self.state.values.clone();
        if let Some(prev) = self.undo_stack.undo(current) {
            self.state.values = prev;
            self.mark_dirty();
            self.show_toast("撤销", ToastKind::Info);
        }
    }

    /// 菜单触发的重做（复用 cmd+shift+z 逻辑）
    fn redo_via_menu(&mut self) {
        if !self.undo_stack.can_redo() { return; }
        let current = self.state.values.clone();
        if let Some(next) = self.undo_stack.redo(current) {
            self.state.values = next;
            self.mark_dirty();
            self.show_toast("重做", ToastKind::Info);
        }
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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 后台 CJK 字体加载完成？若完成，set_fonts（必须在主线程调）
        if let Some(fonts) = self.cjk_loader.try_take() {
            ctx.set_fonts(fonts);
        }

        // 主题切换（应用 dark_theme 状态）
        self.apply_theme(ctx);

        // Schema 自动重载：每 2s 检查 mtime，变了就重载
        self.check_schema_reload();

        // 撤销/重做快捷键（macOS 用 cmd，其他平台用 ctrl）
        let cmd_or_ctrl = if cfg!(target_os = "macos") {
            egui::Modifiers::COMMAND
        } else {
            egui::Modifiers::CTRL
        };
        let undo_pressed = ctx.input(|i| {
            i.key_pressed(egui::Key::Z) && i.modifiers.contains(cmd_or_ctrl) && !i.modifiers.shift
        });
        let redo_pressed = ctx.input(|i| {
            i.key_pressed(egui::Key::Z) && i.modifiers.contains(cmd_or_ctrl) && i.modifiers.shift
        }) || ctx.input(|i| {
            i.key_pressed(egui::Key::Y) && i.modifiers.contains(cmd_or_ctrl)
        });
        // Cmd+Shift+R / Ctrl+Shift+R：重置全部
        let reset_all_pressed = ctx.input(|i| {
            i.key_pressed(egui::Key::R)
                && i.modifiers.contains(cmd_or_ctrl)
                && i.modifiers.shift
        });
        if reset_all_pressed {
            self.state.reset(&self.schema);
            self.undo_stack = UndoStack::new();
            self.mark_dirty();
            self.show_toast("已重置全部为默认", ToastKind::Info);
        }
        if undo_pressed && self.undo_stack.can_undo() {
            let current = self.state.values.clone();
            if let Some(prev) = self.undo_stack.undo(current) {
                self.state.values = prev;
                self.mark_dirty();
                self.show_toast("撤销", ToastKind::Info);
            }
        }
        if redo_pressed && self.undo_stack.can_redo() {
            let current = self.state.values.clone();
            if let Some(next) = self.undo_stack.redo(current) {
                self.state.values = next;
                self.mark_dirty();
                self.show_toast("重做", ToastKind::Info);
            }
        }


        // 顶部：不显示 heading（窗口标题栏已显示 title，避免重复）
        egui::CentralPanel::default().show(ctx, |ui| {
            // 顶部菜单栏（macOS / 跨平台通用样式）
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Open output 路径…").clicked() {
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
                    let undo_label = if self.undo_stack.can_undo() { "撤销" } else { "撤销 (无可用)" };
                    if ui.button(undo_label).clicked() {
                        self.undo_via_menu();
                        ui.close();
                    }
                    let redo_label = if self.undo_stack.can_redo() { "重做" } else { "重做 (无可用)" };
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
                ui.menu_button("View", |ui| {
                    let theme_label = if self.dark_theme { "切换到亮色" } else { "切换到暗色" };
                    if ui.button(theme_label).clicked() {
                        self.dark_theme = !self.dark_theme;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("快捷键帮助").clicked() {
                        self.show_help = !self.show_help;
                        ui.close();
                    }
                });
            });

            ui.horizontal(|ui| {
                // 字体稍大一点，让路径信息更醒目（不再 .small()）
                ui.label(egui::RichText::new(self.source.label()).weak());
            });

            // 当前 output 路径 + open 按钮
            ui.horizontal(|ui| {
                ui.label("output:");
                match &self.output_path {
                    Some(p) => {
                        // 路径字体稍大（去掉 .small()），让用户更容易看清当前 output 在哪
                        ui.label(
                            egui::RichText::new(p.display().to_string()).strong(),
                        );
                    }
                    None => {
                        ui.label(
                            egui::RichText::new("（未设置）").weak().italics(),
                        );
                    }
                }
                if ui.button("open").clicked() {
                    self.open_dialog();
                }
                let reveal_btn = ui.button("Show in Finder");
                if reveal_btn.clicked() {
                    self.reveal_in_finder();
                }
                // 没设 output 路径时按钮置灰，给视觉提示
                if self.output_path.is_none() {
                    reveal_btn
                        .on_disabled_hover_text("请先点 open 选择 output 路径");
                }
                // 重置全部：把 state 重建为 schema default
                // 注：走 state.reset 不经过 undo_stack（彻底重置，无 undo 价值）
                if ui.button("重置全部").clicked() {
                    self.state.reset(&self.schema);
                    self.undo_stack = UndoStack::new();
                    self.mark_dirty();
                    self.show_toast("已重置全部为默认", ToastKind::Info);
                }
            });

            ui.separator();

            // 状态栏
            ui.horizontal(|ui| {
                if self.dirty {
                    ui.label(
                        egui::RichText::new("● 未保存")
                            .color(egui::Color32::from_rgb(200, 150, 50))
                            .small(),
                    );
                } else if let Some(p) = &self.output_path {
                    ui.label(
                        egui::RichText::new(format!("✓ 已保存到 {}", p.display()))
                            .weak()
                            .small(),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let theme_label = if self.dark_theme { "☀ 亮色" } else { "☾ 暗色" };
                    if ui.button(theme_label).clicked() {
                        self.dark_theme = !self.dark_theme;
                    }
                    if self.undo_stack.can_undo() {
                        ui.label(egui::RichText::new("可以撤销").weak().small());
                    }
                    if self.undo_stack.can_redo() {
                        ui.label(egui::RichText::new("可以重做").weak().small());
                    }
                });
            });
            ui.separator();

            // 配置项
            egui::ScrollArea::vertical().show(ui, |ui| {
                let items: Vec<_> = self.schema.configs.clone();
                if items.is_empty() {
                    ui.weak("暂无配置项");
                } else {
                    for item in &items {
                        // render_item 内部用 set_with_undo 记录撤销快照；
                        // state.set_with_undo 不再单独 mark_dirty，由 app 在
                        // flush_if_dirty 之前显式 mark（避免重复 IO）。
                        render_item(ui, &mut self.state, &mut self.undo_stack, item);
                    }
                    // 配置项有变化 → 标记 dirty 让 flush_if_dirty 写盘
                    self.mark_dirty();
                }
            });
        });

        // 实时保存
        self.flush_if_dirty();

        // toast 过期
        if let Some(t) = &self.toast {
            if t.shown_at.elapsed() >= TOAST_DURATION {
                self.toast = None;
            }
        }
        self.render_toast(ctx);

        // ? 键：弹快捷键帮助
        let help_pressed = ctx.input(|i| i.key_pressed(egui::Key::Questionmark));
        if help_pressed {
            self.show_help = !self.show_help;
        }
        if self.show_help {
            self.render_help(ctx);
        }
    }
}

/// 渲染快捷键帮助 modal
impl ConfigApp {
    fn render_help(&mut self, ctx: &egui::Context) {
        egui::Window::new("快捷键")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.add_space(8.0);
                    let cmd = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
                    let row = |ui: &mut egui::Ui, keys: &str, desc: &str| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(keys).strong().monospace());
                            ui.label(desc);
                        });
                    };
                    row(ui, &format!("{cmd} + Z"),        "撤销");
                    row(ui, &format!("{cmd} + Shift + Z"),"重做");
                    row(ui, &format!("{cmd} + Y"),        "重做（Windows 习惯）");
                    row(ui, "?",                          "打开 / 关闭本帮助");
                    ui.add_space(4.0);
                    row(ui, "右键控件",                    "重置该字段为默认");
                    row(ui, &format!("{cmd} + Shift + R"),"重置全部为默认");
                    row(ui, "重置全部按钮",                "重置全部为默认");
                    row(ui, "open 按钮",                   "切换 output 文件路径");
                    row(ui, "Show in Finder",              "在 Finder 中定位 output");
                    row(ui, "☀/☾ 按钮",                    "切换亮 / 暗主题");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("关闭").clicked() {
                            self.show_help = false;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new("按 ? 也可关闭").weak());
                        });
                    });
                });
            });
    }
}

