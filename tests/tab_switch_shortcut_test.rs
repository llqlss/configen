//! `Cmd/Ctrl+1..9` 切换 tab:数字 n 切到第 n 个,9 = 最后一个(浏览器惯例).
//!
//! 与 `cmd_w_close_tab_test` 同一条路:只跑键盘处理那一帧,断言 app 的激活 tab.
//! 这条快捷键同样不在菜单里,所以只有两个出口:处理本身,和帮助弹窗里那一行.

use configen::app::keyboard::handle_keyboard_input;
use configen::app::test_frame::RunUiHeadless;
use configen::app::{ConfigApp, SchemaSession};
use configen::io::SchemaSource;
use configen::schema::default_schema;
use configen::state::AppState;

fn press(key: egui::Key, modifiers: egui::Modifiers, app: &mut ConfigApp) {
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
    ctx.run_ui_headless(input, |ui| {
        handle_keyboard_input(app, ui.ctx());
    });
}

/// 多 tab 模式 + 每个 tab 都有真实 session —— `activate` 会走 `ensure_session`,
/// 缺 session 时会弹错误 toast 并原地不动,那样测的就不是切换逻辑了.
fn app_with_tabs(ids: &[&str], active: &str) -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.open_tabs.clear();
    for id in ids {
        let schema = default_schema();
        let state = AppState::from_schema(&schema);
        app.sessions.insert(
            (*id).to_string(),
            SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state),
        );
        app.open_tabs.insert((*id).to_string());
    }
    app.active = Some(active.to_string());
    app
}

#[test]
fn cmd_2_activates_the_second_tab() {
    let mut app = app_with_tabs(&["a", "b", "c"], "a");

    press(egui::Key::Num2, egui::Modifiers::COMMAND, &mut app);

    assert_eq!(app.active.as_deref(), Some("b"));
}

/// 9 永远是最后一个,不管有几个 tab —— 浏览器里按惯了 Cmd+9 的人不用数.
#[test]
fn cmd_9_activates_the_last_tab() {
    let mut app = app_with_tabs(&["a", "b", "c"], "a");

    press(egui::Key::Num9, egui::Modifiers::COMMAND, &mut app);

    assert_eq!(app.active.as_deref(), Some("c"));
}

/// 数字超过 tab 数:什么都不做,而不是切到最后一个.
#[test]
fn a_number_past_the_last_tab_is_a_no_op() {
    let mut app = app_with_tabs(&["a", "b"], "a");

    press(egui::Key::Num5, egui::Modifiers::COMMAND, &mut app);

    assert_eq!(app.active.as_deref(), Some("a"));
}

/// 裸数字必须留给输入框 —— 用户正在 string 字段里敲 "2".
#[test]
fn a_plain_digit_does_not_switch_tabs() {
    let mut app = app_with_tabs(&["a", "b"], "a");

    press(egui::Key::Num2, egui::Modifiers::NONE, &mut app);

    assert_eq!(app.active.as_deref(), Some("a"));
}

/// 决策弹窗开着时,快捷键必须冻结 —— 否则「在 A 上弹出重置确认 → Cmd+2 切到 B
/// → 点确认」会把 B 重置掉,而弹窗问的是 A.
#[test]
fn a_decision_modal_freezes_tab_shortcuts() {
    let mut app = app_with_tabs(&["a", "b"], "a");
    app.pending_reset_all_confirm = true;

    press(egui::Key::Num2, egui::Modifiers::COMMAND, &mut app);

    assert_eq!(app.active.as_deref(), Some("a"), "弹窗期间不该切 tab");
}

/// 同理:弹窗开着时 Cmd+W 不能把底下的 tab 关掉.
#[test]
fn a_decision_modal_freezes_close_tab_shortcut() {
    let mut app = app_with_tabs(&["a", "b"], "a");
    app.pending_reset_all_confirm = true;

    press(egui::Key::W, egui::Modifiers::COMMAND, &mut app);

    assert!(app.open_tabs.contains("a"), "弹窗期间不该关 tab");
    assert_eq!(app.open_tabs.len(), 2);
}
