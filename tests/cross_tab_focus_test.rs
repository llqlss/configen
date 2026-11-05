//! 切 tab 后,上一个 tab 里聚焦的输入框不能把后续按键送进新 tab 的同名字段.
//!
//! 仓库在 `ui.rs` 的 `set_render_scope` 注释里已经写明:中央面板的内容 Ui
//! 对所有 tab 是同一个 scope,`ScrollArea` 的 `id_salt` 只作用于滚动状态.
//! 因此控件 id 必须自己带上 session 维度,否则 egui 按 Id 保留的焦点会原样
//! 落到另一个 tab 的同 key 控件上 —— 用户切完 tab 继续打字,写进的是另一份配置,
//! 而且 auto 模式会立刻落盘.

use std::time::{Duration, Instant};

use configen::app::{ConfigApp, SchemaSession};
use configen::io::SchemaSource;
use configen::schema::parse_schema;
use configen::state::AppState;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn app_with_two_same_key_tabs() -> ConfigApp {
    let schema = parse_schema(
        r#"{"configs":[{
            "key":"cache_dir","label":"缓存目录","type":"path",
            "path_kind":"save_file","default":"/tmp/"
        }]}"#,
    );

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.sessions.clear();
    app.open_tabs.clear();
    for id in ["a", "b"] {
        let state = AppState::from_schema(&schema);
        app.sessions.insert(
            id.to_string(),
            SchemaSession::new_with_state(schema.clone(), SchemaSource::Builtin, None, state),
        );
        app.open_tabs.insert(id.to_string());
    }
    app.active = Some("a".to_string());
    app
}

#[test]
fn typing_after_switching_tabs_does_not_edit_the_other_tab() {
    let mut harness = Harness::builder()
        .with_size([900.0, 600.0])
        .with_context_setup(|ctx| {
            ctx.add_font_provider(std::sync::Arc::new(
                egui_system_font_provider::SystemFontProvider::new(),
            ));
        })
        .allow_missing_glyphs()
        .build_eframe(|_cc| app_with_two_same_key_tabs());

    // 等字体装好(0.37 缺字形会 panic,后台线程要几帧).
    let deadline = Instant::now() + Duration::from_secs(15);
    while !harness.state().cjk_loader.is_done() {
        assert!(Instant::now() < deadline, "字体线程 15s 未完成");
        harness.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    harness.run();

    // 在 A 的 path 输入框里打字:这一段必须落进 A.
    let input = harness
        .query_all_by_role(egui::Role::TextInput)
        .next()
        .expect("path 字段应渲染成输入框");
    input.click();
    harness.run();
    harness.key_press(egui::Key::End);
    harness.run();
    harness
        .input_mut()
        .events
        .push(egui::Event::Text("a".into()));
    harness.run();
    assert!(
        harness
            .state()
            .sessions
            .get("a")
            .and_then(|s| s.state.get("cache_dir"))
            .and_then(|v| v.as_str())
            .is_some_and(|v| v.ends_with('a')),
        "前提:A 应收到输入"
    );

    // 切到 B,什么都不点,继续敲一个字符.
    harness.state_mut().activate("b");
    harness.run();
    harness
        .input_mut()
        .events
        .push(egui::Event::Text("b".into()));
    harness.run();

    let b = harness
        .state()
        .sessions
        .get("b")
        .and_then(|s| s.state.get("cache_dir"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    assert!(
        !b.ends_with('b'),
        "切 tab 后的按键不该写进 B 的 cache_dir:{b:?}"
    );
}
