//! 快捷键处理:每帧读取一次输入状态.

use super::notifications;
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
            // dismiss 任一 session 的 schema_load_warning (find 一次定位+清空)
            if let Some(s) = app
                .sessions
                .values_mut()
                .find(|s| s.schema_load_warning.is_some())
            {
                s.schema_load_warning = None;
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
    // 一次性读出所有快捷键状态,4 次 ctx.input() 合并为 1 次,
    // 避免每帧多次穿过 input 状态机的 rwlock.
    let (undo_pressed, redo_pressed, reset_all_pressed, save_pressed, legacy_apply_pressed) = ctx
        .input(|i| {
            let ctrl = i.modifiers.contains(cmd_or_ctrl);
            (
                ctrl && i.key_pressed(egui::Key::Z) && !i.modifiers.shift,
                ctrl && i.key_pressed(egui::Key::Z) && i.modifiers.shift,
                ctrl && i.key_pressed(egui::Key::R) && i.modifiers.shift,
                // Apply 触发:Cmd/Ctrl+S(主路径)或 Cmd/Ctrl+Enter(legacy).
                ctrl && i.key_pressed(egui::Key::S) && !i.modifiers.shift,
                ctrl && i.key_pressed(egui::Key::Enter) && !i.modifiers.shift,
            )
        });
    if (save_pressed || legacy_apply_pressed) && app.is_manual_mode() {
        // post_save blocking 模式下界面已禁用,忽略保存快捷键,避免并发触发第二个写盘.
        if !app.post_save_blocking_active() {
            app.apply_now();
        }
    }
    if reset_all_pressed {
        if let Some(s) = app.active_or_legacy_session_mut() {
            s.state.reset(&s.schema);
            s.undo_stack = state::UndoStack::new();
            s.mark_dirty();
        }
        notifications::show_toast(app, "已重置全部为默认", ToastKind::Info);
    }
    if undo_pressed
        && let Some(s) = app.active_or_legacy_session_mut()
        && s.undo_stack.can_undo()
        && let Some(prev) = s.undo_stack.undo(&s.state)
    {
        s.state.apply_undo_entry(prev);
        s.mark_dirty();
        notifications::show_toast(app, "撤销", ToastKind::Info);
    }
    if redo_pressed
        && let Some(s) = app.active_or_legacy_session_mut()
        && s.undo_stack.can_redo()
        && let Some(next) = s.undo_stack.redo(&s.state)
    {
        s.state.apply_undo_entry(next);
        s.mark_dirty();
        notifications::show_toast(app, "重做", ToastKind::Info);
    }
}
