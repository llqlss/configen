//! 外部 reseed / schema 重载之后,撤销栈必须清空.
//!
//! state 被另一份数据整体替换后,旧 undo 条目指向替换前的值:用户按一次
//! `Cmd+Z`,auto 模式会把这个旧值写回磁盘,静默覆盖掉外部刚写入的新值.
//! 与「重置全部为默认」同一处理 —— 那一步也不可撤销,撤销栈一并清空.

use std::collections::HashMap;

use configen::app::{ConfigApp, SchemaSession};
use configen::io::SchemaSource;
use configen::schema::parse_schema;
use configen::state::AppState;
use serde_json::json;

const SCHEMA: &str = r#"{"configs":[
    {"key":"port","label":"Port","type":"integer","default":8080}
]}"#;

fn session_with_undo() -> SchemaSession {
    let schema = parse_schema(SCHEMA);
    let mut s = SchemaSession::new_with_state(
        schema.clone(),
        SchemaSource::Builtin,
        None,
        AppState::from_schema(&schema),
    );
    s.state
        .set_with_undo(&mut s.undo_stack, "port", json!(9000));
    // 模拟这一笔已经落盘:外部 reseed 只会发生在"没有未保存修改"时.
    s.clear_all_dirty();
    assert!(s.undo_stack.can_undo(), "前提:撤销栈里有一条");
    s
}

#[test]
fn external_reseed_clears_undo_history() {
    let mut s = session_with_undo();
    assert!(
        s.apply_external_overrides(&HashMap::new()),
        "干净状态应接受 reseed"
    );
    assert!(
        !s.undo_stack.can_undo(),
        "reseed 之后不该还能撤销到替换前的值"
    );
}

#[test]
fn schema_reload_clears_undo_history() {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    std::fs::write(&schema_path, SCHEMA).unwrap();

    let mut s = session_with_undo();
    s.source = SchemaSource::File(schema_path);
    s.reload_schema_from_disk(configen::i18n::Lang::Zh)
        .expect("reload ok");
    assert!(
        !s.undo_stack.can_undo(),
        "schema 重载之后不该还能撤销到旧 schema 下的值"
    );
}

#[test]
fn accepting_external_output_clears_undo_history() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.json");
    std::fs::write(&out, r#"{"port":7000}"#).unwrap();

    let schema = parse_schema(SCHEMA);
    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.sessions.clear();
    app.open_tabs.clear();
    let id = "s".to_string();
    let session = SchemaSession::new_with_state(
        schema,
        SchemaSource::Builtin,
        Some(out.clone()),
        AppState::from_schema(&parse_schema(SCHEMA)),
    );
    app.sessions.insert(id.clone(), session);
    app.open_tabs.insert(id.clone());
    app.active = Some(id.clone());

    {
        let s = app.sessions.get_mut(&id).unwrap();
        s.state
            .set_with_undo(&mut s.undo_stack, "port", json!(9000));
        s.clear_all_dirty();
        assert!(s.undo_stack.can_undo(), "前提:撤销栈里有一条");
    }
    app.pending_external_changes.insert(id.clone(), out.clone());

    assert!(
        app.accept_external_output_for(&id),
        "磁盘内容可解析,应接受外部修改"
    );
    let s = app.sessions.get(&id).unwrap();
    assert!(
        !s.undo_stack.can_undo(),
        "接受外部修改后不该还能撤销到旧值(会把 7000 静默覆盖)"
    );
}
