//! 快捷键处理.
//!
//! 每帧读取一次输入状态,并使用组合键减少与 TextEdit 的冲突.

use eframe::egui;

use crate::state::UndoStack;

use super::{ConfigApp, ToastKind};

/// 每帧 poll 一次所有快捷键,触发对应动作.
pub fn handle_keyboard_input(app: &mut ConfigApp, ctx: &egui::Context) {
    // Esc 每次只关闭最上层临时 UI.TextEdit 获得焦点时会优先消费该按键.
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        if app.show_post_save_errors_window {
            app.show_post_save_errors_window = false;
        } else if let Some(t) = &app.toast {
            if t.persistent {
                app.toast = None;
            }
        } else if app.schema_load_warning.is_some() {
            app.schema_load_warning = None;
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
    // Cmd+Shift+Z 与菜单文案保持一致,减少同一动作的快捷键歧义.
    let redo_pressed = ctx.input(|i| {
        i.key_pressed(egui::Key::Z) && i.modifiers.contains(cmd_or_ctrl) && i.modifiers.shift
    });
    // Cmd+Shift+R / Ctrl+Shift+R:重置全部
    let reset_all_pressed = ctx.input(|i| {
        i.key_pressed(egui::Key::R) && i.modifiers.contains(cmd_or_ctrl) && i.modifiers.shift
    });
    // Cmd+Enter / Ctrl+Enter:Apply(manual 模式专用 / auto 模式无操作)
    let apply_pressed = ctx.input(|i| {
        i.key_pressed(egui::Key::Enter) && i.modifiers.contains(cmd_or_ctrl) && !i.modifiers.shift
    });
    if apply_pressed && app.is_manual_mode() {
        app.apply_now();
    }
    if reset_all_pressed {
        app.state.reset(&app.schema);
        app.undo_stack = UndoStack::new();
        app.mark_dirty();
        app.show_toast("已重置全部为默认", ToastKind::Info);
    }
    if undo_pressed && app.undo_stack.can_undo() {
        if let Some(prev) = app.undo_stack.undo(&app.state) {
            app.state.apply_undo_entry(prev);
            app.mark_dirty();
            app.show_toast("撤销", ToastKind::Info);
        }
    }
    if redo_pressed && app.undo_stack.can_redo() {
        if let Some(next) = app.undo_stack.redo(&app.state) {
            app.state.apply_undo_entry(next);
            app.mark_dirty();
            app.show_toast("重做", ToastKind::Info);
        }
    }
}
