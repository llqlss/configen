use std::collections::HashMap;

use configen::io::read_output;
use configen::schema::parse_schema;
use configen::state::AppState;
use serde_json::json;
use tempfile::tempdir;

#[test]
fn from_schema_initializes_defaults() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":true},
        {"key":"b","label":"B","type":"integer","default":7}
    ]}"#,
    );
    let s = AppState::from_schema(&schema);
    assert_eq!(s.get("a"), Some(&json!(true)));
    assert_eq!(s.get("b"), Some(&json!(7)));
}

#[test]
fn set_overwrites_value() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":false}
    ]}"#,
    );
    let mut s = AppState::from_schema(&schema);
    s.set("a", json!(true));
    assert_eq!(s.get("a"), Some(&json!(true)));
}

#[test]
fn reset_restores_defaults() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"string","default":"hi"}
    ]}"#,
    );
    let mut s = AppState::from_schema(&schema);
    s.set("a", json!("bye"));
    s.reset(&schema);
    assert_eq!(s.get("a"), Some(&json!("hi")));
}

#[test]
fn ordered_pairs_follow_schema_order() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"z","label":"Z","type":"string","default":"z"},
        {"key":"a","label":"A","type":"string","default":"a"}
    ]}"#,
    );
    let s = AppState::from_schema(&schema);
    let pairs = s.ordered_pairs(&schema);
    assert_eq!(pairs[0].0, "z");
    assert_eq!(pairs[1].0, "a");
}

#[test]
fn invalid_item_excluded_from_state() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"bad","label":"X","type":"string_enum","default":"z"}
    ]}"#,
    );
    let s = AppState::from_schema(&schema);
    assert!(s.values.is_empty());
}

// === from_schema_with_overrides 测试 ===

#[test]
fn overrides_take_precedence_when_type_matches() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"string","default":"default-a"},
        {"key":"b","label":"B","type":"integer","default":10}
    ]}"#,
    );
    let mut overrides = HashMap::new();
    overrides.insert("a".into(), json!("override-a"));
    overrides.insert("b".into(), json!(99));
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    assert_eq!(s.get("a"), Some(&json!("override-a")));
    assert_eq!(s.get("b"), Some(&json!(99)));
}

#[test]
fn overrides_with_wrong_type_fall_back_to_default() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"integer","default":10}
    ]}"#,
    );
    let mut overrides = HashMap::new();
    overrides.insert("a".into(), json!("not a number"));
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    assert_eq!(s.get("a"), Some(&json!(10)), "类型不匹配应回退 default");
}

#[test]
fn overrides_with_unknown_key_are_ignored() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":false}
    ]}"#,
    );
    let mut overrides = HashMap::new();
    overrides.insert("a".into(), json!(true));
    overrides.insert("unknown_key".into(), json!("ignored"));
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    assert_eq!(s.get("a"), Some(&json!(true)));
    assert!(s.get("unknown_key").is_none(), "schema 未声明的 key 应忽略");
}

#[test]
fn string_enum_override_must_be_in_options() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"lvl","label":"L","type":"string_enum","default":"info","options":["debug","info","warn"]}
    ]}"#,
    );
    let mut overrides = HashMap::new();
    overrides.insert("lvl".into(), json!("error")); // 不在 options 中
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    assert_eq!(
        s.get("lvl"),
        Some(&json!("info")),
        "不在 options 应回退 default"
    );
}

#[test]
fn overrides_preserve_schema_order() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"z","label":"Z","type":"string","default":"z"},
        {"key":"a","label":"A","type":"string","default":"a"}
    ]}"#,
    );
    let mut overrides = HashMap::new();
    overrides.insert("z".into(), json!("ZZ"));
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    let pairs = s.ordered_pairs(&schema);
    assert_eq!(pairs[0].0, "z");
    assert_eq!(pairs[0].1, &json!("ZZ"));
    assert_eq!(pairs[1].0, "a");
    assert_eq!(pairs[1].1, &json!("a")); // override 没设，用 default
}

// === read_output 测试 ===

#[test]
fn read_output_parses_object() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("out.json");
    std::fs::write(&p, r#"{"a":1,"b":"x"}"#).unwrap();
    let m = read_output(&p).unwrap();
    assert_eq!(m.get("a"), Some(&json!(1)));
    assert_eq!(m.get("b"), Some(&json!("x")));
}

#[test]
fn read_output_rejects_non_object() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("out.json");
    std::fs::write(&p, r#"[1,2,3]"#).unwrap();
    assert!(read_output(&p).is_err());
}

#[test]
fn read_output_missing_file_errors() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("nope.json");
    assert!(read_output(&p).is_err());
}

// ============================================================================
// UndoStack 测试（R1.1 新增功能）
// ============================================================================

use configen::state::UndoStack;

fn snapshot(pairs: &[(&str, &str)]) -> HashMap<String, serde_json::Value> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), serde_json::Value::String(v.to_string())))
        .collect()
}

#[test]
fn undo_stack_starts_empty() {
    let s = UndoStack::new();
    assert!(!s.can_undo());
    assert!(!s.can_redo());
}

#[test]
fn push_enables_undo_clears_redo() {
    let mut s = UndoStack::new();
    s.push(snapshot(&[("a", "1")]));
    s.push(snapshot(&[("a", "2")]));
    assert!(s.can_undo());
    s.push(snapshot(&[("a", "3")]));
    // redo 应该已被 push 清空
    assert!(!s.can_redo());
}

#[test]
fn undo_returns_previous_snapshot() {
    let mut s = UndoStack::new();
    let s1 = snapshot(&[("a", "1")]);
    let s2 = snapshot(&[("a", "2")]);
    s.push(s1.clone());
    let current = s2.clone();
    let prev = s.undo(current).unwrap();
    assert_eq!(prev.get("a").unwrap().as_str(), Some("1"));
    assert!(s.can_redo());
}

#[test]
fn redo_restores_next_snapshot() {
    let mut s = UndoStack::new();
    let s1 = snapshot(&[("a", "1")]);
    let s2 = snapshot(&[("a", "2")]);
    s.push(s1.clone());
    let current = s2.clone();
    let prev = s.undo(current.clone()).unwrap();
    let next = s.redo(current).unwrap();
    assert_eq!(prev.get("a").unwrap().as_str(), Some("1"));
    assert_eq!(next.get("a").unwrap().as_str(), Some("2"));
}

#[test]
fn undo_on_empty_returns_none() {
    let mut s = UndoStack::new();
    let current = snapshot(&[("a", "1")]);
    assert!(s.undo(current).is_none());
}

#[test]
fn redo_on_empty_returns_none() {
    let mut s = UndoStack::new();
    let current = snapshot(&[("a", "1")]);
    assert!(s.redo(current).is_none());
}

#[test]
fn undo_caps_at_limit() {
    use configen::state::UNDO_LIMIT;
    let mut s = UndoStack::new();
    for i in 0..UNDO_LIMIT + 10 {
        s.push(snapshot(&[("a", &i.to_string())]));
    }
    // 容量限制后栈深度应 == UNDO_LIMIT
    // 测：连续 undo 超过 UNDO_LIMIT 次，第二次开始返回 None
    let mut count = 0;
    let mut current = snapshot(&[("a", "999")]);
    while let Some(_prev) = s.undo(current.clone()) {
        count += 1;
        current = snapshot(&[("a", "x")]);
        if count > UNDO_LIMIT + 5 {
            panic!("undo 超过 UNDO_LIMIT + 5 次没停止：count={count}");
        }
    }
    assert_eq!(count, UNDO_LIMIT);
}

#[test]
fn new_push_clears_redo_stack() {
    let mut s = UndoStack::new();
    s.push(snapshot(&[("a", "1")]));
    s.push(snapshot(&[("a", "2")]));
    // undo 一次让 redo 可用
    let _ = s.undo(snapshot(&[("a", "3")]));
    assert!(s.can_redo());
    // 新 push 清 redo
    s.push(snapshot(&[("a", "4")]));
    assert!(!s.can_redo());
}
