//! 顶部菜单栏渲染(File / Edit / View).
//!
//! 把 MenuBar 闭包里的逻辑抽出来,便于代码审计 & 未来加新菜单项.

use eframe::egui;

use super::ConfigApp;

/// 渲染顶部菜单栏并处理点击事件.
pub fn render_menu_bar(app: &mut ConfigApp, ui: &mut egui::Ui) {
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("File", |ui| {
            // 是否显示 Open 由 schema.show_open_button 决定(默认 true)
            if app.schema.show_open_button.unwrap_or(true) && ui.button("Open").clicked() {
                app.open_dialog();
                ui.close();
            }
            if let crate::io::SchemaSource::File(_) = &app.source {
                if ui.button("重载 schema").clicked() {
                    // 强制重载(把 schema_mtime 设为 None 让下一次 check 立即生效)
                    app.schema_mtime = None;
                    ui.close();
                }
            }
        });
        ui.menu_button("Edit", |ui| {
            // Apply 仅在 manual 模式显示;disabled 时无意义
            if app.is_manual_mode() {
                let apply_label = if app.manual_pending {
                    "Apply"
                } else {
                    "Apply (无可用)"
                };
                if ui.button(apply_label).clicked() {
                    app.apply_now();
                    ui.close();
                }
                ui.separator();
            }
            let undo_label = if app.undo_stack.can_undo() {
                "撤销"
            } else {
                "撤销 (无可用)"
            };
            if ui.button(undo_label).clicked() {
                app.undo_via_menu();
                ui.close();
            }
            let redo_label = if app.undo_stack.can_redo() {
                "重做"
            } else {
                "重做 (无可用)"
            };
            if ui.button(redo_label).clicked() {
                app.redo_via_menu();
                ui.close();
            }
            ui.separator();
            if ui.button("重置全部为默认").clicked() {
                app.state.reset(&app.schema);
                app.undo_stack = crate::state::UndoStack::new();
                app.mark_dirty();
                app.show_toast("已重置全部为默认", super::ToastKind::Info);
                ui.close();
            }
        });
        // View 菜单:主题由 schema 决定,UI 不再提供切换;只保留帮助入口
        ui.menu_button("View", |ui| {
            if ui.button("帮助").clicked() {
                app.show_help = !app.show_help;
                ui.close();
            }
        });
    });
}
