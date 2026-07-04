use std::fs;

use configen::io::{load_schema, write_output, SchemaSource};
use configen::schema::parse_schema;
use configen::state::AppState;
use serde_json::Value;
use tempfile::tempdir;

#[test]
fn write_output_creates_file_with_schema_keys_only() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("output.json");

    let schema = parse_schema(r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":true},
        {"key":"b","label":"B","type":"string","default":"x"}
    ]}"#);
    let mut state = AppState::from_schema(&schema);
    state.set("a", serde_json::json!(false));

    write_output(&path, &schema, &state).unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    let v: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(v["a"], serde_json::json!(false));
    assert_eq!(v["b"], serde_json::json!("x"));
    assert_eq!(v.as_object().unwrap().len(), 2);
}

#[test]
fn write_output_overwrites_existing() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("output.json");
    fs::write(&path, r#"{"old":"data","a":1}"#).unwrap();

    let schema = parse_schema(r#"{"configs":[
        {"key":"a","label":"A","type":"integer","default":1}
    ]}"#);
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state).unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    let v: Value = serde_json::from_str(&raw).unwrap();
    assert!(v.get("old").is_none());
    assert!(v.get("a").is_some());
}

#[test]
fn write_output_is_pretty() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("output.json");

    let schema = parse_schema(r#"{"configs":[
        {"key":"a","label":"A","type":"string","default":"x"}
    ]}"#);
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state).unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains('\n'));
}

#[test]
fn load_schema_uses_default_when_no_file() {
    let dir = tempdir().unwrap();
    let original = std::env::var("CONFIGEN_SCHEMA").ok();
    std::env::set_var("CONFIGEN_SCHEMA", dir.path().join("nope.json"));
    // 切到 tempdir 以避免误读 CWD 下的 schema.json
    let original_cwd = std::env::current_dir().unwrap();
    std::env::set_current_dir(dir.path()).unwrap();
    let (schema, source) = load_schema();
    std::env::set_current_dir(original_cwd).unwrap();
    if let Some(v) = original {
        std::env::set_var("CONFIGEN_SCHEMA", v);
    } else {
        std::env::remove_var("CONFIGEN_SCHEMA");
    }

    assert!(matches!(source, SchemaSource::Builtin));
    assert_eq!(schema.configs.len(), 2);
}

#[test]
fn load_schema_picks_env_var_path() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("my_schema.json");
    fs::write(
        &p,
        r#"{"configs":[{"key":"k","label":"K","type":"boolean","default":false}]}"#,
    )
    .unwrap();
    let original = std::env::var("CONFIGEN_SCHEMA").ok();
    std::env::set_var("CONFIGEN_SCHEMA", &p);
    let (schema, source) = load_schema();
    if let Some(v) = original {
        std::env::set_var("CONFIGEN_SCHEMA", v);
    } else {
        std::env::remove_var("CONFIGEN_SCHEMA");
    }
    assert!(matches!(source, SchemaSource::File(_)));
    assert_eq!(schema.configs[0].key, "k");
}
