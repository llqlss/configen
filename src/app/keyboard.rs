//! 快捷键处理.
//!
//! 每帧 poll 一次 `ctx.input(|i| ...)` 检查 key_pressed.
//! 焦点在 app 上时(不论是不是文本框)都会触发----
//! 所以 Ctrl+R/Enter 等可能和 TextEdit 输入冲突.

use eframe::egui;

use crate::state::UndoStack;

use super::{ConfigApp, ToastKind};

/// 每帧 poll 一次所有快捷键,触发对应动作.
pub fn handle_keyboard_input(app: &mut ConfigApp, ctx: &egui::Context) {
    // Esc:关闭最上层 modal/窗口/toast.优先级(从最想优先关闭的开始):
    //   1. post_save 错误历史窗口(用户已经看完了,主动关掉)
    //   2. persistent 错误 toast(红框用户已经看完了)
    //   3. schema 加载告警弹窗(启动期弹的,用户确认后想重试 reload)
    //   4. 帮助弹窗
    // TextEdit 没有焦点时才会触发 ---- egui 的 TextEdit 在 focus 状态下
    // 会消费 Esc 自己用(取消输入).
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
    // 重做只走 Cmd+Shift+Z(之前还有 Cmd+Y 兼容 Windows,已删除)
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
