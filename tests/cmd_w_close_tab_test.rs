//! `Cmd/Ctrl+W` 的行为:关当前 tab,没有别的 tab 可关时等同于退出.
//!
//! 这条快捷键**不在任何菜单里**(macOS 上 eframe 没装原生菜单,⌘W 就是一颗普通
//! 键击),所以它只有两个出口:键盘处理本身,和帮助弹窗里那一行.
//! `tests/ui_test.rs` 钉住后者,这里钉前者.
//!
//! 「等同于退出」走的是 `ViewportCommand::Close` —— 与点窗口红点**完全同一条路**,
//! 所以关窗前的未保存确认框照样会弹.测试断言的正是"发的是这条命令",而不是
//! 在这里自己再实现一遍退出.

use configen::app::ConfigApp;
use configen::app::keyboard::handle_keyboard_input;
use configen::app::test_frame::RunUiHeadless;
use egui::{self, ViewportCommand};

/// 跑一帧,只做键盘处理,返回这一帧发出的 viewport 命令.
///
/// 修饰键必须走 `ModifiersChanged`:egui 0.36 的 `RawInput` 已经没有 `modifiers`
/// 字段,`InputState.modifiers` 只由这个事件改写(键盘事件自带的 modifiers 是随事件
/// 走的那一份,不更新全局态).
fn press(key: egui::Key, modifiers: egui::Modifiers, app: &mut ConfigApp) -> Vec<ViewportCommand> {
    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::ModifiersChanged(modifiers));
    input.events.push(egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    let ctx = egui::Context::default();
    let out = ctx.run_ui_headless(input, |ui| {
        handle_keyboard_input(app, ui.ctx());
    });
    out.viewport_output
        .values()
        .flat_map(|v| v.commands.iter().cloned())
        .collect()
}

fn is_close(cmds: &[ViewportCommand]) -> bool {
    cmds.iter().any(|c| matches!(c, ViewportCommand::Close))
}

/// 多 tab 模式 + 两个打开的 tab,当前激活 `b`.
fn app_with_two_tabs() -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    // new_for_test 起手就带一个"legacy" tab,而 legacy 模式下 ⌘W 只有退出一种含义.
    // 这条快捷键要的是多 tab 场景,先把那个清掉.
    app.legacy_mode = false;
    app.open_tabs.clear();
    app.open_tabs.insert("a".into());
    app.open_tabs.insert("b".into());
    app.active = Some("b".into());
    app
}

fn open_tabs(app: &ConfigApp) -> Vec<&str> {
    app.open_tabs.iter().map(String::as_str).collect()
}

#[test]
fn cmd_w_closes_the_active_tab() {
    let mut app = app_with_two_tabs();

    let cmds = press(egui::Key::W, egui::Modifiers::COMMAND, &mut app);

    assert_eq!(open_tabs(&app), vec!["a"], "应当关掉当前激活的 b");
    assert_eq!(app.active.as_deref(), Some("a"), "焦点应落到剩下的那个 tab");
    assert!(
        !is_close(&cmds),
        "还有 tab 可关时不该把窗口一起关掉:{cmds:?}"
    );
}

/// 只剩一个 tab(Cmd+W 之后没有 tab 可关了)→ 等同于退出.
#[test]
fn cmd_w_with_a_single_tab_quits() {
    let mut app = app_with_two_tabs();
    app.open_tabs.shift_remove("a");
    app.active = Some("b".into());

    let cmds = press(egui::Key::W, egui::Modifiers::COMMAND, &mut app);

    assert!(
        is_close(&cmds),
        "没有别的 tab 可关时应当退出(与点窗口红点同一条路):{cmds:?}"
    );
    assert_eq!(app.open_tabs.len(), 1, "退出前不该顺手把 tab 也删掉");
}

/// `Cmd+Shift+W`(macOS 上那是"关掉全部窗口")留给系统语义,这里不接管.
#[test]
fn cmd_shift_w_is_left_alone() {
    let mut app = app_with_two_tabs();

    let cmds = press(
        egui::Key::W,
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        &mut app,
    );

    assert_eq!(app.open_tabs.len(), 2, "Cmd+Shift+W 不该关 tab");
    assert!(!is_close(&cmds), "也不该退出:{cmds:?}");
}

/// 裸 `W`(没有 Cmd/Ctrl)什么都不做 —— 否则用户没法在表单里打字.
#[test]
fn plain_w_does_nothing() {
    let mut app = app_with_two_tabs();

    let cmds = press(egui::Key::W, egui::Modifiers::NONE, &mut app);

    assert_eq!(app.open_tabs.len(), 2);
    assert!(!is_close(&cmds), "裸 W 不该退出:{cmds:?}");
}
