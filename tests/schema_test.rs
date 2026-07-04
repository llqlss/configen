use configen::schema::*;

#[test]
fn default_schema_is_valid() {
    // 与 schema.example.json + 设计文档 §5.2 同步：5 种类型全覆盖 + window + output + title
    let s = default_schema();
    assert_eq!(s.configs.len(), 5);
    for item in &s.configs {
        assert!(validate_item(item).is_ok(), "项 {:?} 校验失败", item.key);
    }
    // 顶层字段也有回退
    assert!(s.title.is_some(), "默认 schema 应该有 title");
    assert!(s.window.is_some(), "默认 schema 应该有 window");
    assert!(s.output.is_some(), "默认 schema 应该有 output path");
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
    // 未知 type 让整个 JSON 反序列化失败 → parse_schema 回退到 default_schema()。
    // 断言用 default_schema().configs.len() 跟默认 schema 长度解耦，
    // 默认改 N 项这里也不用动。
    let raw = r#"{"configs":[
        {"key":"x","label":"X","type":"foo","default":1}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), default_schema().configs.len());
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
    assert!(validate_item(&item).is_err());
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
    assert!(validate_item(&item).is_ok());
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

#[test]
fn expand_tilde_resolves_home() {
    use std::path::Path;
    let home = directories::UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .expect("home dir should exist on this machine");
    let expanded = configen::schema::expand_tilde(Path::new("~/Desktop/foo.json"));
    assert_eq!(expanded, home.join("Desktop/foo.json"));
}

#[test]
fn expand_tilde_alone_resolves_home() {
    use std::path::Path;
    if let Some(home) = directories::UserDirs::new().map(|u| u.home_dir().to_path_buf()) {
        let expanded = configen::schema::expand_tilde(Path::new("~"));
        assert_eq!(expanded, home);
    }
}

#[test]
fn expand_tilde_passes_through_absolute() {
    use std::path::Path;
    let p = Path::new("/absolute/path/file.json");
    let expanded = configen::schema::expand_tilde(p);
    assert_eq!(expanded, p);
}

#[test]
fn expand_tilde_passes_through_relative() {
    use std::path::Path;
    let p = Path::new("relative/file.json");
    let expanded = configen::schema::expand_tilde(p);
    assert_eq!(expanded, p);
}

#[test]
fn output_path_with_tilde_is_expanded() {
    let raw = r#"{"output":{"path":"~/foo.json"},"configs":[]}"#;
    let s = parse_schema(raw);
    let out = s.output.expect("output should be set");
    let home = directories::UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .unwrap();
    assert_eq!(out.path, home.join("foo.json"));
}

#[test]
fn effective_title_returns_default_when_missing() {
    let s = parse_schema("{}");
    assert_eq!(configen::schema::effective_title(&s), "Configen");
}

#[test]
fn effective_title_returns_schema_title() {
    let s = parse_schema(r#"{"title":"我的配置"}"#);
    assert_eq!(configen::schema::effective_title(&s), "我的配置");
}

#[test]
fn effective_title_falls_back_on_empty_or_whitespace() {
    let s = parse_schema(r#"{"title":"   "}"#);
    assert_eq!(configen::schema::effective_title(&s), "Configen");
}

#[test]
fn empty_key_returns_empty_key_error() {
    use configen::schema::{ConfigItem, ConfigType, ValidationError};
    let item = ConfigItem {
        key: "".into(),
        label: "".into(),
        r#type: ConfigType::Boolean,
        default: serde_json::json!(true),
        options: None,
    };
    assert_eq!(validate_item(&item), Err(ValidationError::EmptyKey));
}

#[test]
fn type_mismatch_returns_error() {
    use configen::schema::{ConfigItem, ConfigType, ValidationError};
    let item = ConfigItem {
        key: "a".into(),
        label: "A".into(),
        r#type: ConfigType::Boolean,
        default: serde_json::json!("not a bool"),
        options: None,
    };
    assert!(matches!(validate_item(&item), Err(ValidationError::TypeMismatch { .. })));
}

#[test]
fn string_enum_missing_options_errors() {
    use configen::schema::{ConfigItem, ConfigType, ValidationError};
    let item = ConfigItem {
        key: "a".into(),
        label: "A".into(),
        r#type: ConfigType::StringEnum,
        default: serde_json::json!("x"),
        options: None,
    };
    assert_eq!(validate_item(&item), Err(ValidationError::MissingOrEmptyOptions));
}

#[test]
fn string_enum_duplicate_options_errors() {
    use configen::schema::{ConfigItem, ConfigType, ValidationError};
    let item = ConfigItem {
        key: "a".into(),
        label: "A".into(),
        r#type: ConfigType::StringEnum,
        default: serde_json::json!("x"),
        options: Some(vec!["x".into(), "x".into(), "y".into()]),
    };
    assert_eq!(validate_item(&item), Err(ValidationError::DuplicateOptions));
}

#[test]
fn string_enum_default_not_in_options_errors() {
    use configen::schema::{ConfigItem, ConfigType, ValidationError};
    let item = ConfigItem {
        key: "a".into(),
        label: "A".into(),
        r#type: ConfigType::StringEnum,
        default: serde_json::json!("z"),
        options: Some(vec!["x".into(), "y".into()]),
    };
    assert!(matches!(
        validate_item(&item),
        Err(ValidationError::DefaultNotInOptions { .. })
    ));
}

#[test]
fn validation_error_display_messages_are_informative() {
    use configen::schema::ValidationError;
    assert_eq!(ValidationError::EmptyKey.to_string(), "key 为空");
    let err = ValidationError::DefaultNotInOptions {
        default: "z".into(),
        options: vec!["x".into(), "y".into()],
    };
    let msg = err.to_string();
    assert!(msg.contains("z"), "应包含 default: {msg}");
    assert!(msg.contains("x"), "应包含 options: {msg}");
}
