//! 帮助弹窗 + schema 加载告警 + manifest 加载告警.

use eframe::egui;

use super::ConfigApp;

/// 渲染 active session 的 schema 加载告警弹窗.
pub fn render_schema_warning(app: &mut ConfigApp, ctx: &egui::Context) {
    // 找第一个有 warning 的 session
    let Some(target_id) = app.sessions.iter().find_map(|(id, s)| {
        if s.schema_load_warning.is_some() {
            Some(id.clone())
        } else {
            None
        }
    }) else {
        return;
    };
    let Some(s) = app.sessions.get(&target_id) else {
        return;
    };
    let Some(warning) = s.schema_load_warning.as_ref() else {
        return;
    };
    let title = match warning.kind {
        crate::schema::SchemaLoadWarningKind::Parse => "schema 解析失败",
        crate::schema::SchemaLoadWarningKind::Read => "schema 读取失败",
    };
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
                let err_color = if ui.visuals().dark_mode {
                    egui::Color32::from_rgb(255, 150, 150)
                } else {
                    egui::Color32::from_rgb(180, 30, 30)
                };
                ui.label(egui::RichText::new(&detail).color(err_color));
                if let Some(p) = &path_display {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(p).weak());
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "已使用内置默认 schema 继续运行.\n修复文件后,可通过 File → 重载 schema 重试.",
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
    if dismiss && let Some(s) = app.sessions.get_mut(&target_id) {
        s.schema_load_warning = None;
    }
}

/// 渲染 manifest 加载告警(版本不匹配 / 解析失败).
pub fn render_manifest_warning(app: &mut ConfigApp, ctx: &egui::Context) {
    let Some(w) = app.manifest_warning.as_ref() else {
        return;
    };
    let title = "manifest 加载失败";
    let detail = w.short();
    let mut dismiss = false;
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.vertical(|ui| {
                ui.add_space(8.0);
                let err_color = if ui.visuals().dark_mode {
                    egui::Color32::from_rgb(255, 150, 150)
                } else {
                    egui::Color32::from_rgb(180, 30, 30)
                };
                ui.label(egui::RichText::new(&detail).color(err_color));
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "manifest 损坏或不兼容.已回退到单 schema 模式(查找 schema.json).",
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
        app.manifest_warning = None;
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
                row(ui, "Esc", "关闭此弹窗(或 schema / manifest 加载告警弹窗)");
                ui.add_space(4.0);
                row(ui, "右键控件", "重置该字段为默认");
                row(ui, &format!("{cmd} + Shift + R"), "重置全部为默认");
                if app.is_manual_mode() {
                    row(ui, "Apply ", "应用未保存的修改");
                }
                row(
                    ui,
                    "File → Open",
                    "切换 output 文件路径(需 schema.ui.hide_open_button = false)",
                );
                row(
                    ui,
                    "Show in Finder",
                    "在 Finder 中定位 output(可由 schema.ui.hide_show_in_finder_button 隐藏)",
                );
                if !app.legacy_mode {
                    ui.add_space(4.0);
                    row(
                        ui,
                        "侧边栏",
                        "点 schema 切换;侧栏 + 按钮 / 右键添加新 schema",
                    );
                    row(ui, "顶部 tab", "点切换激活;✕ 关闭");
                }
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "当前模式:{}",
                        if app.is_manual_mode() {
                            "manual (Apply 触发写盘)"
                        } else {
                            "auto (实时写盘)"
                        }
                    ))
                    .weak(),
                );
                ui.add_space(4.0);
                ui.separator();
                #[cfg(target_os = "macos")]
                ui.label(
                    egui::RichText::new(
                        "提示:macOS 12.x 带 Touch Bar 的机型(MacBookPro14,x 等)上,\
                         点红点关闭会触发 AppKit 已知 Bug 而崩溃(不生成 .ips).\
                         推荐改用 ⌘Q 退出.",
                    )
                    .weak()
                    .small(),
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
