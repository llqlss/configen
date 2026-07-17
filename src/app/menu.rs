//! 顶部菜单栏渲染(File / Edit / View).

use eframe::egui;

use super::{ConfigApp, ToastKind};
use crate::io::SchemaSource;

/// 渲染顶部菜单栏并处理点击事件.
pub fn render_menu_bar(app: &mut ConfigApp, ui: &mut egui::Ui) {
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("File", |ui| {
            // Open:仅当前 active session 决定是否显示
            let show_open = app
                .active_or_legacy_session_mut_immut()
                .map(|s| s.schema.show_open_button.unwrap_or(true))
                .unwrap_or(true);
            if show_open && ui.button("Open").clicked() {
                app.open_dialog();
                ui.close();
            }
            // 重载 schema(从磁盘重读)
            let has_file_source = app
                .active_or_legacy_session_mut_immut()
                .map(|s| matches!(s.source, SchemaSource::File(_)))
                .unwrap_or(false);
            if has_file_source && ui.button("重载 schema").clicked() {
                app.reload_active_schema();
                ui.close();
            }
            // legacy 模式不显示 manifest 相关菜单
            if !app.legacy_mode && app.manifest.edits_allowed() {
                ui.separator();
                if ui.button("添加 schema(+)").clicked() {
                    app.add_schema_via_dialog();
                    ui.close();
                }
            }
        });
        ui.menu_button("Edit", |ui| {
            if app.is_manual_mode() {
                let pending = app
                    .active_or_legacy_session_mut_immut()
                    .map(|s| s.manual_pending)
                    .unwrap_or(false);
                let apply_label = if pending {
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
            let can_undo = app
                .active_or_legacy_session_mut_immut()
                .map(|s| s.undo_stack.can_undo())
                .unwrap_or(false);
            let undo_label = if can_undo { "撤销" } else { "撤销 (无可用)" };
            if ui.button(undo_label).clicked() {
                app.undo_via_menu();
                ui.close();
            }
            let can_redo = app
                .active_or_legacy_session_mut_immut()
                .map(|s| s.undo_stack.can_redo())
                .unwrap_or(false);
            let redo_label = if can_redo { "重做" } else { "重做 (无可用)" };
            if ui.button(redo_label).clicked() {
                app.redo_via_menu();
                ui.close();
            }
            ui.separator();
            if ui.button("重置全部为默认").clicked() {
                if let Some(s) = app.active_or_legacy_session_mut() {
                    s.state.reset(&s.schema);
                    s.undo_stack = crate::state::UndoStack::new();
                    s.mark_dirty();
                }
                app.show_toast("已重置全部为默认", ToastKind::Info);
                ui.close();
            }
        });
        ui.menu_button("View", |ui| {
            if ui.button("帮助").clicked() {
                app.show_help = !app.show_help;
                ui.close();
            }
        });
    });
}
