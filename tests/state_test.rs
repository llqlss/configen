use configen::schema::parse_schema;
use configen::state::AppState;
use serde_json::json;

#[test]
fn from_schema_initializes_defaults() {
    let schema = parse_schema(r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":true},
        {"key":"b","label":"B","type":"integer","default":7}
    ]}"#);
    let s = AppState::from_schema(&schema);
    assert_eq!(s.get("a"), Some(&json!(true)));
    assert_eq!(s.get("b"), Some(&json!(7)));
}

#[test]
fn set_overwrites_value() {
    let schema = parse_schema(r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":false}
    ]}"#);
    let mut s = AppState::from_schema(&schema);
    s.set("a", json!(true));
    assert_eq!(s.get("a"), Some(&json!(true)));
}

#[test]
fn reset_restores_defaults() {
    let schema = parse_schema(r#"{"configs":[
        {"key":"a","label":"A","type":"string","default":"hi"}
    ]}"#);
    let mut s = AppState::from_schema(&schema);
    s.set("a", json!("bye"));
    s.reset(&schema);
    assert_eq!(s.get("a"), Some(&json!("hi")));
}

#[test]
fn ordered_pairs_follow_schema_order() {
    let schema = parse_schema(r#"{"configs":[
        {"key":"z","label":"Z","type":"string","default":"z"},
        {"key":"a","label":"A","type":"string","default":"a"}
    ]}"#);
    let s = AppState::from_schema(&schema);
    let pairs = s.ordered_pairs(&schema);
    assert_eq!(pairs[0].0, "z");
    assert_eq!(pairs[1].0, "a");
}

#[test]
fn invalid_item_excluded_from_state() {
    let schema = parse_schema(r#"{"configs":[
        {"key":"bad","label":"X","type":"string_enum","default":"z"}
    ]}"#);
    let s = AppState::from_schema(&schema);
    assert!(s.values.is_empty());
}
