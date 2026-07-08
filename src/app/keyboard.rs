//! 快捷键处理。
//!
//! 每帧 poll 一次 `ctx.input(|i| ...)` 检查 key_pressed。
//! 焦点在 app 上时（不论是不是文本框）都会触发——
//! 所以 Ctrl+R/Enter 等可能和 TextEdit 输入冲突。

use eframe::egui;

use crate::state::UndoStack;

use super::{ConfigApp, ToastKind};

/// 每帧 poll 一次所有快捷键,触发对应动作。
pub fn handle_keyboard_input(app: &mut ConfigApp, ctx: &egui::Context) {
    // Esc：关闭最上层 modal。优先级：schema 告警 > 帮助（schema 告警更紧急,
    // 用户可能想尽快确认后重试 reload schema）。TextEdit 没有焦点时才会触发
    // —— egui 的 TextEdit 在 focus 状态下会消费 Esc 自己用。
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        if app.schema_load_warning.is_some() {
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
    // 重做只走 Cmd+Shift+Z（之前还有 Cmd+Y 兼容 Windows，已删除）
    let redo_pressed = ctx.input(|i| {
        i.key_pressed(egui::Key::Z) && i.modifiers.contains(cmd_or_ctrl) && i.modifiers.shift
    });
    // Cmd+Shift+R / Ctrl+Shift+R：重置全部
    let reset_all_pressed = ctx.input(|i| {
        i.key_pressed(egui::Key::R) && i.modifiers.contains(cmd_or_ctrl) && i.modifiers.shift
    });
    // Cmd+Enter / Ctrl+Enter：Apply（manual 模式专用 / auto 模式无操作）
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
