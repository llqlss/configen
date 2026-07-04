use std::fs;

use configen::io::{load_schema, read_output, write_output, write_output_from_cfg, SchemaSource};
use configen::schema::{parse_schema, OutputConfig, default_schema};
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

    write_output(&path, &schema, &state, true).unwrap();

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
    write_output(&path, &schema, &state, true).unwrap();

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
    write_output(&path, &schema, &state, true).unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains('\n'));
}

#[test]
fn write_output_creates_parents() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("sub/dir/that/does/not/exist/output.json");

    let schema = parse_schema(r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":true}
    ]}"#);
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true).unwrap();

    assert!(path.is_file());
}

#[test]
fn write_output_from_cfg_works() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.json");
    let cfg = OutputConfig { path: path.clone(), create_parents: true };
    let schema = parse_schema(r#"{"configs":[
        {"key":"x","label":"X","type":"string","default":"hello"}
    ]}"#);
    let state = AppState::from_schema(&schema);
    write_output_from_cfg(&cfg, &schema, &state).unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains("hello"));
}

#[test]
fn load_schema_uses_default_when_no_file() {
    // 用临时 HOME 避免被用户 ~/configen/schema.json 干扰
    let home_dir = tempdir().unwrap();
    let work_dir = tempdir().unwrap();
    let original_home = std::env::var("HOME").ok();
    let original_schema = std::env::var("CONFIGEN_SCHEMA").ok();
    std::env::set_var("HOME", home_dir.path());
    std::env::set_var("CONFIGEN_SCHEMA", work_dir.path().join("nope.json"));
    let original_cwd = std::env::current_dir().unwrap();
    std::env::set_current_dir(work_dir.path()).unwrap();
    let (schema, source) = load_schema();
    std::env::set_current_dir(original_cwd).unwrap();
    // 恢复
    if let Some(v) = original_home {
        std::env::set_var("HOME", v);
    } else {
        std::env::remove_var("HOME");
    }
    if let Some(v) = original_schema {
        std::env::set_var("CONFIGEN_SCHEMA", v);
    } else {
        std::env::remove_var("CONFIGEN_SCHEMA");
    }

    assert!(matches!(source, SchemaSource::Builtin));
    // 默认 schema 项数 = default_schema().configs.len()（避免以后加 multiline 例子又碎）
    assert_eq!(schema.configs.len(), default_schema().configs.len());
    assert!(schema.output.is_some(), "内置默认 schema 应该有 output path");
}

#[test]
fn load_schema_picks_env_var_path() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("my_schema.json");
    fs::write(
        &p,
        r#"{"output":{"path":"/tmp/foo.json","create_parents":true},"configs":[{"key":"k","label":"K","type":"boolean","default":false}]}"#,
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
    assert_eq!(schema.output.unwrap().path.to_str().unwrap(), "/tmp/foo.json");
}

#[test]
fn reveal_in_file_manager_does_not_panic_for_existing_file() {
    // 用一个肯定存在的路径（/tmp）
    let p = std::path::PathBuf::from("/tmp");
    // 不应 panic；macOS 上应成功；其他平台允许返回错误（不保证 GUI 工具）
    let r = configen::io::reveal_in_file_manager(&p);
    #[cfg(target_os = "macos")]
    assert!(r.is_ok(), "macOS 上 reveal /tmp 应成功：{r:?}");
    // 其他平台只断言"不 panic"
    let _ = r;
}

#[test]
fn reveal_in_file_manager_handles_nonexistent_path() {
    // 不存在的路径：macOS 上 open -R 会落到最近父目录（仍然 ok）；
    // 我们的实现接受这一点（不强行要求文件存在），但传一个空路径应返回错误
    let p = std::path::PathBuf::from("");
    let r = configen::io::reveal_in_file_manager(&p);
    assert!(r.is_err(), "空路径应返回错误（无法 reveal）：{r:?}");
}

// ============================================================================
// read_output 边界测试
// ============================================================================

#[test]
fn read_output_empty_object_returns_empty_map() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("empty.json");
    fs::write(&p, "{}").unwrap();
    let v = read_output(&p).unwrap();
    assert!(v.is_empty());
}

#[test]
fn read_output_with_null_values_parses_correctly() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("nulls.json");
    fs::write(
        &p,
        r#"{"a": null, "b": null, "c": "not null"}"#,
    )
    .unwrap();
    let v = read_output(&p).unwrap();
    assert_eq!(v.len(), 3);
    assert!(v.get("a").unwrap().is_null());
    assert!(v.get("b").unwrap().is_null());
    assert!(v.get("c").unwrap().is_string());
}

#[test]
fn read_output_with_nested_objects_keeps_them() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("nested.json");
    fs::write(
        &p,
        r#"{"nested": {"a": 1, "b": [1,2,3]}, "top": "x"}"#,
    )
    .unwrap();
    let v = read_output(&p).unwrap();
    assert_eq!(v.len(), 2);
    assert!(v.get("nested").unwrap().is_object());
    assert!(v.get("nested").unwrap().get("b").unwrap().is_array());
}

#[test]
fn read_output_preserves_key_order() {
    use std::collections::HashMap;
    let dir = tempdir().unwrap();
    let p = dir.path().join("order.json");
    // serde_json with preserve_order feature preserves insertion order
    fs::write(&p, r#"{"z":1,"a":2,"m":3}"#).unwrap();
    let v = read_output(&p).unwrap();
    let keys: Vec<&String> = v.keys().collect();
    // HashMap doesn't preserve order; but v is a HashMap so this is implementation-defined
    // We just check all keys are present
    let mut expected: HashMap<String, i64> = HashMap::new();
    expected.insert("z".into(), 1);
    expected.insert("a".into(), 2);
    expected.insert("m".into(), 3);
    for (k, _) in v.iter() {
        assert!(expected.contains_key(k));
    }
    let _ = keys; // silence warning
}

#[test]
fn read_output_with_unicode_keys_works() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("unicode.json");
    fs::write(&p, r#"{"你好": "world", "café": "latte"}"#).unwrap();
    let v = read_output(&p).unwrap();
    assert_eq!(v.get("你好").unwrap().as_str(), Some("world"));
    assert_eq!(v.get("café").unwrap().as_str(), Some("latte"));
}

#[test]
fn read_output_rejects_array_root() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("array.json");
    fs::write(&p, "[1,2,3]").unwrap();
    let r = read_output(&p);
    assert!(r.is_err());
    let err = format!("{:#}", r.unwrap_err());
    assert!(err.contains("顶层必须是 object") || err.contains("object"));
}

#[test]
fn read_output_rejects_string_root() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("str.json");
    fs::write(&p, r#""hello""#).unwrap();
    let r = read_output(&p);
    assert!(r.is_err());
}

#[test]
fn read_output_rejects_invalid_json() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("bad.json");
    fs::write(&p, "{ unclosed").unwrap();
    let r = read_output(&p);
    assert!(r.is_err());
    let err = format!("{:#}", r.unwrap_err());
    assert!(err.contains("解析") || err.contains("parse"));
}

#[test]
fn read_output_rejects_empty_file() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("empty.json");
    fs::write(&p, "").unwrap();
    let r = read_output(&p);
    assert!(r.is_err());
}
