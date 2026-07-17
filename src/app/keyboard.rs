//! 快捷键处理:每帧读取一次输入状态.

use eframe::egui;

use crate::state;

use super::{ConfigApp, ToastKind};

/// 每帧 poll 一次所有快捷键,触发对应动作.
pub fn handle_keyboard_input(app: &mut ConfigApp, ctx: &egui::Context) {
    // Esc 关闭最上层临时 UI.
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        if app.show_post_save_errors_window {
            app.show_post_save_errors_window = false;
        } else if let Some(t) = &app.toast {
            if t.persistent {
                app.toast = None;
            }
        } else if app.manifest_warning.is_some() {
            app.manifest_warning = None;
        } else if app.any_schema_load_warning() {
            // dismiss 任一 session 的 schema_load_warning
            for s in app.sessions.values_mut() {
                if s.schema_load_warning.is_some() {
                    s.schema_load_warning = None;
                    break;
                }
            }
        } else if app.show_help {
            app.show_help = false;
        }
    }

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
    });
    let reset_all_pressed = ctx.input(|i| {
        i.key_pressed(egui::Key::R) && i.modifiers.contains(cmd_or_ctrl) && i.modifiers.shift
    });
    let apply_pressed = ctx.input(|i| {
        i.key_pressed(egui::Key::Enter) && i.modifiers.contains(cmd_or_ctrl) && !i.modifiers.shift
    });
    if apply_pressed && app.is_manual_mode() {
        app.apply_now();
    }
    if reset_all_pressed {
        if let Some(s) = app.active_or_legacy_session_mut() {
            s.state.reset(&s.schema);
            s.undo_stack = state::UndoStack::new();
            s.mark_dirty();
        }
        app.show_toast("已重置全部为默认", ToastKind::Info);
    }
    if undo_pressed {
        if let Some(s) = app.active_or_legacy_session_mut() {
            if s.undo_stack.can_undo() {
                if let Some(prev) = s.undo_stack.undo(&s.state) {
                    s.state.apply_undo_entry(prev);
                    s.mark_dirty();
                    app.show_toast("撤销", ToastKind::Info);
                }
            }
        }
    }
    if redo_pressed {
        if let Some(s) = app.active_or_legacy_session_mut() {
            if s.undo_stack.can_redo() {
                if let Some(next) = s.undo_stack.redo(&s.state) {
                    s.state.apply_undo_entry(next);
                    s.mark_dirty();
                    app.show_toast("重做", ToastKind::Info);
                }
            }
        }
    }
}
