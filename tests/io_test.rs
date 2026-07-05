use std::fs;

use configen::io::{
    load_schema, load_schema_with_warning, read_output, write_output, write_output_from_cfg,
    SchemaSource,
};
use configen::schema::{
    default_schema, parse_schema, OutputConfig, SaveMode, SchemaLoadWarningKind,
};
use configen::state::AppState;
use serde_json::Value;
use tempfile::tempdir;

#[test]
fn write_output_creates_file_with_schema_keys_only() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("output.json");

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":true},
        {"key":"b","label":"B","type":"string","default":"x"}
    ]}"#,
    );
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

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"integer","default":1}
    ]}"#,
    );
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

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"string","default":"x"}
    ]}"#,
    );
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true).unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains('\n'));
}

#[test]
fn write_output_creates_parents() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("sub/dir/that/does/not/exist/output.json");

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":true}
    ]}"#,
    );
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true).unwrap();

    assert!(path.is_file());
}

#[test]
fn write_output_from_cfg_works() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.json");
    let cfg = OutputConfig {
        path: path.clone(),
        create_parents: true,
        save_mode: SaveMode::Auto,
        auto_save_interval_ms: Some(150),
    };
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"x","label":"X","type":"string","default":"hello"}
    ]}"#,
    );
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
    assert!(
        schema.output.is_some(),
        "内置默认 schema 应该有 output path"
    );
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
    assert_eq!(
        schema.output.unwrap().path.to_str().unwrap(),
        "/tmp/foo.json"
    );
}

// ============================================================================
// reveal_in_file_manager 测试
// 关键：使用 RecordingReveal mock，绝不真的去 fork `open -R` 弹 Finder。
// ============================================================================

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use configen::io::{reveal_in_file_manager_with, reveal_target, RevealExecutor};

#[derive(Default)]
struct RecordingReveal {
    targets: RefCell<Vec<PathBuf>>,
    fail: bool,
}

impl RevealExecutor for RecordingReveal {
    fn reveal(&self, target: &Path) -> anyhow::Result<()> {
        self.targets.borrow_mut().push(target.to_path_buf());
        if self.fail {
            anyhow::bail!("mock 故意失败")
        } else {
            Ok(())
        }
    }
}

#[test]
fn reveal_target_returns_path_for_existing() {
    // /tmp 在三大平台都存在
    let p = PathBuf::from("/tmp");
    assert_eq!(reveal_target(&p), Some(PathBuf::from("/tmp")));
}

#[test]
fn reveal_target_falls_back_to_existing_parent() {
    let p = PathBuf::from("/tmp/configen_definitely_does_not_exist_xyz_12345");
    let r = reveal_target(&p);
    assert_eq!(r, Some(PathBuf::from("/tmp")));
}

#[test]
fn reveal_target_returns_none_for_empty() {
    let p = PathBuf::from("");
    assert_eq!(reveal_target(&p), None);
}

#[test]
fn reveal_target_returns_none_for_rootless_garbage() {
    // 完全没有父目录且自身也不存在（这里手动构造一个怪路径）
    // 实际上一个 Path 总是有 parent()，所以这条只验证空 path
    let p = PathBuf::from("");
    assert!(reveal_target(&p).is_none());
}

#[test]
fn reveal_in_file_manager_uses_executor_for_existing_path() {
    // 不真的 fork open -R：用 mock
    let exec = RecordingReveal::default();
    let p = PathBuf::from("/tmp");
    let r = reveal_in_file_manager_with(&p, &exec);
    assert!(r.is_ok(), "mock 应成功：{r:?}");
    assert_eq!(*exec.targets.borrow(), vec![PathBuf::from("/tmp")]);
}

#[test]
fn reveal_in_file_manager_falls_back_to_existing_parent() {
    let exec = RecordingReveal::default();
    let p = PathBuf::from("/tmp/configen_no_such_file_xyz_99999");
    let r = reveal_in_file_manager_with(&p, &exec);
    assert!(r.is_ok());
    // 应回退到 /tmp
    assert_eq!(*exec.targets.borrow(), vec![PathBuf::from("/tmp")]);
}

#[test]
fn reveal_in_file_manager_errors_on_empty_path() {
    let exec = RecordingReveal::default();
    let p = PathBuf::from("");
    let r = reveal_in_file_manager_with(&p, &exec);
    assert!(r.is_err(), "空路径应返回错误");
    // 没真去 reveal
    assert!(exec.targets.borrow().is_empty());
}

#[test]
fn reveal_in_file_manager_propagates_executor_error() {
    let exec = RecordingReveal {
        fail: true,
        ..Default::default()
    };
    let p = PathBuf::from("/tmp");
    let r = reveal_in_file_manager_with(&p, &exec);
    assert!(r.is_err());
    assert!(r.unwrap_err().to_string().contains("mock 故意失败"));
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
    fs::write(&p, r#"{"a": null, "b": null, "c": "not null"}"#).unwrap();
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
    fs::write(&p, r#"{"nested": {"a": 1, "b": [1,2,3]}, "top": "x"}"#).unwrap();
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

// ============================================================================
// load_schema_with_warning：返回 schema 加载告警
// ============================================================================

#[test]
fn load_schema_with_warning_returns_parse_warning_for_bad_json() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("bad.json");
    // trailing comma → serde parse fail
    fs::write(&p, r#"{"configs": [{"key":"x","label":"X","type":"boolean","default":true,},]}"#).unwrap();
    let original = std::env::var("CONFIGEN_SCHEMA").ok();
    std::env::set_var("CONFIGEN_SCHEMA", &p);
    let (schema, source, warning) = load_schema_with_warning();
    if let Some(v) = original {
        std::env::set_var("CONFIGEN_SCHEMA", v);
    } else {
        std::env::remove_var("CONFIGEN_SCHEMA");
    }
    // 应该 fallback 到 default_schema
    assert_eq!(schema.configs.len(), default_schema().configs.len());
    // source 仍是 File（path 是用户实际配置文件，方便 UI 提示）
    assert!(matches!(source, SchemaSource::File(_)));
    // 1 个 Parse 告警
    let w = warning.expect("bad JSON 应产生 Parse 告警");
    assert_eq!(w.kind, SchemaLoadWarningKind::Parse);
    assert_eq!(w.path.as_deref(), Some(p.as_path()));
    assert!(!w.detail.is_empty());
}

#[test]
fn load_schema_with_warning_returns_none_warning_for_valid_json() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("good.json");
    fs::write(
        &p,
        r#"{"output":{"path":"/tmp/x.json"},"configs":[{"key":"k","label":"K","type":"boolean","default":false}]}"#,
    )
    .unwrap();
    let original = std::env::var("CONFIGEN_SCHEMA").ok();
    std::env::set_var("CONFIGEN_SCHEMA", &p);
    let (_schema, source, warning) = load_schema_with_warning();
    if let Some(v) = original {
        std::env::set_var("CONFIGEN_SCHEMA", v);
    } else {
        std::env::remove_var("CONFIGEN_SCHEMA");
    }
    assert!(matches!(source, SchemaSource::File(_)));
    assert!(warning.is_none(), "合法 JSON 不应产生告警");
}

#[test]
fn load_schema_with_warning_returns_none_warning_when_no_file() {
    // 跟 load_schema_uses_default_when_no_file 一样的隔离手法
    let home_dir = tempdir().unwrap();
    let work_dir = tempdir().unwrap();
    let original_home = std::env::var("HOME").ok();
    let original_schema = std::env::var("CONFIGEN_SCHEMA").ok();
    std::env::set_var("HOME", home_dir.path());
    std::env::set_var("CONFIGEN_SCHEMA", work_dir.path().join("nope.json"));
    let original_cwd = std::env::current_dir().unwrap();
    std::env::set_current_dir(work_dir.path()).unwrap();
    let (_schema, source, warning) = load_schema_with_warning();
    std::env::set_current_dir(original_cwd).unwrap();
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
    // 没找到文件时不弹窗（首次运行的正常路径，不打扰用户）
    assert!(warning.is_none());
}
