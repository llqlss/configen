//! 撤销 toast 不得绕过 `secret` 字段的掩码.
//!
//! 掩码只在表单控件那一层生效(`ui::render_masked_singleline` 用密码框遮住),
//! 而撤销/重做会弹一条"从 X 变成 Y"的 toast —— 输入框把这些改动记录下来,
//! toast 直接念出来,密码就当着屏幕上所有人(投屏 / 录屏 / 旁边的人)的面明文路过一次.
//!
//! 钉两件事:
//! 1. `secret: true` 的字段,toast 一个字都不能带原值;
//! 2. 普通字段的 toast 仍照旧报出前后值(掩码规则不能把主路径一起关掉).

use configen::app::ConfigApp;
use configen::schema::parse_schema;
use configen::state::AppState;

/// 一个只有 `password`(secret)与 `port`(普通)两个字段的 legacy app.
fn app_with(secret_key: &str, value: &str) -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    let s = app.sessions.values_mut().next().expect("默认 session");
    s.schema = parse_schema(
        r#"{
            "configs":[
                {"key":"password","label":"密码","type":"string","default":"","secret":true},
                {"key":"port","label":"端口","type":"integer","default":8080}
            ]
        }"#,
    );
    s.state = AppState::from_schema(&s.schema);
    s.state
        .set_with_undo(&mut s.undo_stack, secret_key, serde_json::json!(value));
    app
}

#[test]
fn undo_toast_does_not_reveal_a_secret_value() {
    let mut app = app_with("password", "hunter2-typo");
    app.undo_via_menu(&egui::Context::default());

    let t = app.toast.as_ref().expect("撤销必须有反馈");
    assert!(
        !t.text.contains("hunter2"),
        "撤销 toast 把 secret 字段的明文念了出来:{}\n\
         (掩码控件存在的前提就是:除了那个输入框,任何界面文字都不该出现原值)",
        t.text
    );
    assert!(t.text.contains("密码"), "仍要说清是哪个字段:{}", t.text);
    assert!(
        t.text.contains("••••••"),
        "secret 字段的取值位置应显示掩码,而不是空白(空白与\"没有值\"分不开):{}",
        t.text
    );
}

#[test]
fn redo_toast_does_not_reveal_a_secret_value() {
    let mut app = app_with("password", "hunter2-typo");
    let ctx = egui::Context::default();
    app.undo_via_menu(&ctx);
    app.redo_via_menu(&ctx);

    let t = app.toast.as_ref().expect("重做必须有反馈");
    assert!(
        !t.text.contains("hunter2"),
        "重做 toast 泄露了原值:{}",
        t.text
    );
    assert!(
        t.text.contains("••••••"),
        "重做 toast 应显示掩码:{}",
        t.text
    );
}

/// 掩码规则只能落在 secret 字段上 —— 普通字段的"从什么变成什么"是撤销体验的核心,
/// 一起掩掉等于把功能删了.
#[test]
fn undo_toast_still_shows_values_for_ordinary_fields() {
    let mut app = app_with("port", "9000");
    app.undo_via_menu(&egui::Context::default());

    let t = app.toast.as_ref().expect("撤销必须有反馈");
    assert!(
        t.text.contains("9000") && t.text.contains("8080"),
        "普通字段的前后值仍应显示:{}",
        t.text
    );
}
