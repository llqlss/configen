//! 帮助弹窗 + schema 加载告警弹窗。

use eframe::egui;

use super::ConfigApp;

///
/// 性能注意：只克隆需要的字符串字段进 closure（egui label 要 owned），
/// 不克隆整个 `SchemaLoadWarning`。后者含 `Option<PathBuf>`，每帧 clone
/// 在大路径串下会触发几百字节拷贝。
pub fn render_schema_warning(app: &mut ConfigApp, ctx: &egui::Context) {
    let Some(warning) = app.schema_load_warning.as_ref() else {
        return;
    };
    let title = match warning.kind {
        crate::schema::SchemaLoadWarningKind::Parse => "schema 解析失败",
        crate::schema::SchemaLoadWarningKind::Read => "schema 读取失败",
    };
    // 提前把要显示的 owned 字符串算出来,避免 closure 内借用 self
    let detail = warning.detail.clone();
    let path_display = warning.path.as_ref().map(|p| p.display().to_string());
    let mut dismiss = false;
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
                ui.label(egui::RichText::new(&detail).color(err_color));
                // 路径
                if let Some(p) = &path_display {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(p).weak());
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
                        dismiss = true;
                    }
                });
            });
        });
    if dismiss {
        app.schema_load_warning = None;
    }
}

pub fn render_help(app: &mut ConfigApp, ctx: &egui::Context) {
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
                row(ui, "Esc", "关闭此弹窗（或 schema 加载告警弹窗）");
                // 注：已删除 Cmd+Y（避免冗余）和 ? 键（避免和文本框输入 ? 冲突）
                ui.add_space(4.0);
                row(ui, "右键控件", "重置该字段为默认");
                row(ui, &format!("{cmd} + Shift + R"), "重置全部为默认");
                if app.is_manual_mode() {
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
                        if app.is_manual_mode() {
                            "manual (Apply 触发写盘)"
                        } else {
                            "auto (实时写盘)"
                        }
                    ))
                    .weak(),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("关闭").clicked() {
                        app.show_help = false;
                    }
                });
            });
        });
}
