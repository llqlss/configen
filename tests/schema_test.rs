use configen::schema::*;

#[test]
fn default_schema_is_valid() {
    let s = default_schema();
    assert_eq!(s.configs.len(), 2);
    assert!(validate_item(&s.configs[0]).is_some());
    assert!(validate_item(&s.configs[1]).is_some());
}

#[test]
fn parse_minimal_schema() {
    let raw = r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":false}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
    assert_eq!(s.configs[0].key, "a");
    assert_eq!(s.window, Some(DEFAULT_WINDOW));
}

#[test]
fn parse_window_custom() {
    let raw = r#"{"window":{"width":800,"height":600},"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.window.unwrap().width, 800.0);
}

#[test]
fn reject_string_enum_without_options() {
    let raw = r#"{"configs":[
        {"key":"x","label":"X","type":"string_enum","default":"a"}
    ]}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty());
}

#[test]
fn reject_string_enum_default_not_in_options() {
    let raw = r#"{"configs":[
        {"key":"x","label":"X","type":"string_enum","default":"z","options":["a","b"]}
    ]}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty());
}

#[test]
fn reject_unknown_type() {
    let raw = r#"{"configs":[
        {"key":"x","label":"X","type":"foo","default":1}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 2);
}

#[test]
fn reject_number_with_string_default() {
    let item = ConfigItem {
        key: "n".into(),
        label: "N".into(),
        r#type: ConfigType::Number,
        default: serde_json::json!("not a number"),
        options: None,
    };
    assert!(validate_item(&item).is_none());
}

#[test]
fn accept_number_finite() {
    let item = ConfigItem {
        key: "n".into(),
        label: "N".into(),
        r#type: ConfigType::Number,
        default: serde_json::json!(3.14),
        options: None,
    };
    assert!(validate_item(&item).is_some());
}

#[test]
fn reject_integer_with_fraction() {
    let raw = r#"{"configs":[
        {"key":"i","label":"I","type":"integer","default":1.5}
    ]}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty());
}

#[test]
fn accept_integer_whole() {
    let raw = r#"{"configs":[
        {"key":"i","label":"I","type":"integer","default":42}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
}

#[test]
fn accept_string_free_text() {
    let raw = r#"{"configs":[
        {"key":"s","label":"S","type":"string","default":"hello"}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
}

#[test]
fn reject_empty_key() {
    let raw = r#"{"configs":[
        {"key":"","label":"","type":"boolean","default":true}
    ]}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty());
}

#[test]
fn reject_duplicate_string_enum_options() {
    let raw = r#"{"configs":[
        {"key":"x","label":"X","type":"string_enum","default":"a","options":["a","a","b"]}
    ]}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty());
}

#[test]
fn invalid_window_falls_back() {
    let raw = r#"{"window":{"width":10,"height":10},"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.window, Some(DEFAULT_WINDOW));
}

#[test]
fn empty_configs_is_legal() {
    let raw = r#"{}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty());
    assert_eq!(s.window, Some(DEFAULT_WINDOW));
}
