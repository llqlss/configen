//! 撤销/重做的焦点让位回归.
//!
//! 背景:egui 的 `TextEdit` **自带一个 undoer** 并监听 `Cmd/Ctrl+Z`
//! (`egui-0.35.0/src/widgets/text_edit/builder.rs:1147` 处理 `Key::Z` + COMMAND),
//! 而 configen 自己也有一个全局撤销栈。两边都只读 `InputState`(谁都不消费事件),
//! 所以同一个按键会**同时**被两边处理。
//!
//! 实测症状(修前):焦点在字段里连按两次 `Cmd+Z`,第二次文本框内容没动,
//! 但全局撤销栈被白白消耗一步 —— 全局那一步被应用后又被 TextEdit 的 undoer
//! 改回原样,净效果为零,历史却少了一条。
//!
//! 修复:全局撤销/重做在焦点位于文本编辑器时让位(与 `?` 帮助、`Cmd+C` 同一条规矩)。

use configen::app::keyboard::{should_apply_global_redo, should_apply_global_undo};

/// 没有输入框持有焦点时,全局撤销照常工作 —— 让位规则不能把主路径一起关掉。
#[test]
fn global_undo_still_works_when_nothing_is_focused() {
    assert!(should_apply_global_undo(true, false, true));
    assert!(should_apply_global_redo(true, false, true));
}

/// 焦点在输入框里时,`Cmd/Ctrl+Z` 属于 TextEdit 自己的 undoer。
#[test]
fn global_undo_yields_when_a_text_editor_has_focus() {
    assert!(
        !should_apply_global_undo(true, true, true),
        "两边同时执行会让一次按键产生两次撤销,历史错位"
    );
    assert!(!should_apply_global_redo(true, true, true));
}

/// 没有按键、或没有可撤销内容时都不该动手。
#[test]
fn global_undo_requires_both_the_key_and_history() {
    assert!(!should_apply_global_undo(false, false, true));
    assert!(!should_apply_global_undo(true, false, false));
    assert!(!should_apply_global_redo(false, false, true));
    assert!(!should_apply_global_redo(true, false, false));
}
