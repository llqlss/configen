//! 顶部菜单栏渲染(File / Edit / View).

use eframe::egui;

use super::notifications;
use super::{ConfigApp, ToastKind};
use crate::io::SchemaSource;

/// 渲染顶部菜单栏并处理点击事件.
pub fn render_menu_bar(app: &mut ConfigApp, ui: &mut egui::Ui) {
    egui::MenuBar::new().ui(ui, |ui| {
        // 先快照 active session 的少量只读字段,避免每个按钮都查一遍 HashMap.
        // mut 操作仍走 active_or_legacy_session_mut.
        let snapshot = app.active_or_legacy_session().map(|s| {
            (
                !crate::schema::ui_hide_with_manifest(Some(&app.manifest), &s.schema, |u| {
                    u.hide_open_button
                }),
                matches!(s.source, SchemaSource::File(_)),
                app.is_manual_mode(),
                s.manual_pending,
                s.undo_stack.can_undo(),
                s.undo_stack.can_redo(),
            )
        });
        let (show_open, has_file_source, manual_mode, manual_pending, can_undo, can_redo) =
            snapshot.unwrap_or((true, false, false, false, false, false));

        ui.menu_button("File", |ui| {
            if show_open && ui.button("Open").clicked() {
                app.open_dialog();
                ui.close();
            }
            if has_file_source && ui.button("重载 schema").clicked() {
                app.reload_active_schema();
                ui.close();
            }
        });
        ui.menu_button("Edit", |ui| {
            if manual_mode {
                let apply_label = if manual_pending {
                    "Apply"
                } else {
                    "Apply (无可用)"
                };
                let apply_shortcut = if cfg!(target_os = "macos") {
                    "⌘S"
                } else {
                    "Ctrl+S"
                };
                if ui
                    .add(egui::Button::new(apply_label).shortcut_text(apply_shortcut))
                    .clicked()
                {
                    app.apply_now();
                    ui.close();
                }
                ui.separator();
            }
            let undo_label = if can_undo {
                "撤销"
            } else {
                "撤销 (无可用)"
            };
            if ui.button(undo_label).clicked() {
                app.undo_via_menu();
                ui.close();
            }
            let redo_label = if can_redo {
                "重做"
            } else {
                "重做 (无可用)"
            };
            if ui.button(redo_label).clicked() {
                app.redo_via_menu();
                ui.close();
            }
            ui.separator();
            if ui.button("复制当前配置 (JSON)").clicked() {
                app.copy_config_json(ui.ctx());
                ui.close();
            }
            if ui.button("重置全部为默认").clicked() {
                if let Some(s) = app.active_or_legacy_session_mut() {
                    s.state.reset(&s.schema);
                    s.undo_stack = crate::state::UndoStack::new();
                    s.mark_dirty();
                }
                notifications::show_toast(app, "已重置全部为默认", ToastKind::Info);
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
