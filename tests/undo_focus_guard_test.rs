//! 撤销/重做的焦点让位回归.
//!
//! 背景:egui 的 `TextEdit` **自带一个 undoer** 并监听 `Cmd/Ctrl+Z`
//! (`egui-0.37.0/src/widgets/text_edit/builder.rs:1352-1368` 处理 `Key::Z` + COMMAND),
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

// ============================================================================
// 撤销 / 重做要把"改了哪个字段"说出来
// ============================================================================
//
// 撤销的实际效果是"某个字段的值悄悄变了",而那个字段很可能在视野之外(大 schema 里
// 滚到下面改了两处,再按 `Cmd+Z`)。此前只弹一句「撤销」,用户看到的是屏幕毫无变化
// + 一个通用词,既不知道刚动了什么,也不知道该不该再按一次。

use configen::app::ConfigApp;
use configen::cli::StartupOptions;

/// 一个字段 app,并把 `port` 从默认 8080 改成 9000(入撤销栈).
fn app_with_one_undo_step() -> (ConfigApp, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("s.json");
    std::fs::write(
        &schema_path,
        r#"{
            "output":{"path":"ignored.json","save_mode":"manual"},
            "configs":[{"key":"port","label":"端口","type":"integer","default":8080}]
        }"#,
    )
    .unwrap();
    let mut app = ConfigApp::new_with(StartupOptions {
        schema: Some(schema_path),
        output: Some(dir.path().join("out.json")),
        ..Default::default()
    });
    let s = app.sessions.values_mut().next().expect("必有 session");
    s.state
        .set_with_undo(&mut s.undo_stack, "port", serde_json::json!(9000));
    (app, dir)
}

#[test]
fn undo_says_which_field_and_both_values() {
    let (mut app, _dir) = app_with_one_undo_step();
    // 传一个空 ctx:`undo_via_menu` 只用它的帧号武装"滚到那个字段"的标记,
    // 这里不渲染,所以标记没人消费.
    app.undo_via_menu(&egui::Context::default());
    let t = app.toast.as_ref().expect("撤销必须有反馈");
    assert!(t.text.starts_with("撤销"), "实际 toast:{}", t.text);
    assert!(t.text.contains("端口"), "没说是哪个字段:{}", t.text);
    assert!(
        t.text.contains("9000") && t.text.contains("8080"),
        "没说是从什么变成什么(用户据此判断该不该再按一次):{}",
        t.text
    );
}

#[test]
fn redo_says_which_field_too() {
    let (mut app, _dir) = app_with_one_undo_step();
    let ctx = egui::Context::default();
    app.undo_via_menu(&ctx);
    app.redo_via_menu(&ctx);
    let t = app.toast.as_ref().expect("重做必须有反馈");
    assert!(t.text.starts_with("重做"), "实际 toast:{}", t.text);
    assert!(t.text.contains("端口"), "没说是哪个字段:{}", t.text);
}

// ============================================================================
// 撤销历史被容量截断时,撤到底要告诉用户一声
// ============================================================================
//
// 撤销栈只保留最近 `UNDO_LIMIT` 步.超出的最旧一步被静默丢掉,用户撤到底时界面
// 毫无反应 —— 看起来像按键坏了.提示必须真的弹出来,而不只是把一个内部标志置位.

#[test]
fn undo_past_the_cap_says_the_history_was_truncated() {
    use configen::state::UNDO_LIMIT;
    let mut app = ConfigApp::new_for_test();
    let ctx = egui::Context::default();
    {
        let s = app.sessions.values_mut().next().expect("默认 session");
        // 用不同 key 绕过同一字段的合并窗口,把栈真的压到容量上限之外.
        for i in 0..UNDO_LIMIT + 5 {
            s.undo_stack.record(format!("k{i}"), serde_json::json!(i));
        }
    }
    // 撤到底(多按一次,触发"没有可撤销的"那条路径).
    for _ in 0..UNDO_LIMIT + 6 {
        app.undo_via_menu(&ctx);
    }
    let t = app.toast.as_ref().expect("撤到底应有截断提示");
    assert!(
        t.text.contains(&UNDO_LIMIT.to_string()),
        "提示里应说明只保留了多少步,实际:{}",
        t.text
    );
}
