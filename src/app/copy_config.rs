//! 系统剪贴板快捷键(`Cmd+C` / `Ctrl+C`)的处理.
//!
//! 这里刻意**不自己实现剪贴板读写**,而是接进 egui 原生的那条链:
//!
//! ```text
//! 系统 Cmd+C
//!   -> winit 翻译成 egui::Event::Copy
//!      (egui-winit-0.35.0/src/lib.rs:1000-1015,注意那里是 `return` ——
//!       `Key::C` 的键击事件根本不会产生,监听 key_pressed(Key::C) 永远不触发)
//!   -> TextEdit 通过 `ui.input(|i| i.filtered_events(..))` 读到(只读,不消费)
//!   -> `ctx.copy_text(..)` -> eframe 后端写系统剪贴板
//! ```
//!
//! TextEdit 只在**自己有焦点**时才处理 `Event::Copy`,所以字段内的选中文本复制
//! 开箱即用;缺口是「焦点不在任何字段里时按 Cmd+C 什么都不会发生」——
//! Edit 菜单能做这件事,键盘做不到.本模块补的就是这一段.
//!
//! 同一份 `Event::Copy` 被两处读取是安全的:TextEdit 走 `filtered_events`(只读),
//! 我们走 `ctx.input`(只读),谁都不会把它从事件队列里取走.
//! `tests/cmd_c_copy_config_test.rs` 钉住了这个前提.

use eframe::egui;

use super::ConfigApp;

/// 是否该由 app 层接管这次复制.
///
/// `copy_event`:`本帧收到了 Event::Copy`(系统 Cmd+C / Ctrl+C,或
/// `ViewportCommand::RequestCopy` 注入的同名事件).
/// `text_edit_focused`:有文本编辑器正持有焦点 —— 此时选中文本的复制是它的职责,
/// 我们插手会让「选中一段文字按 Cmd+C」变成复制整份配置.
///
/// 读的是**上一帧**的焦点状态(egui memory),而本函数在当帧控件渲染之前调用,
/// 拿到的正是「按下快捷键那一刻」的焦点 —— 与实际交互一致.
pub fn should_copy_config(copy_event: bool, text_edit_focused: bool) -> bool {
    copy_event && !text_edit_focused
}

impl ConfigApp {
    /// 每帧调用一次:焦点不在文本编辑器时,`Cmd+C` 复制整份配置 JSON.
    ///
    /// 复用 [`ConfigApp::copy_config_json`] 的渲染口径,与 Edit 菜单的
    /// 「复制当前配置 (JSON)」是同一个动作、同一句 toast 反馈.
    pub fn handle_clipboard_events(&mut self, ctx: &egui::Context) {
        let copy_event = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
        crate::info!(
            "[剪贴板追踪] copy_event={copy_event} text_edit_focused={}",
            ctx.text_edit_focused()
        );
        if should_copy_config(copy_event, ctx.text_edit_focused()) {
            self.copy_config_json(ctx);
        }
    }
}
