//! P0-5:写盘前检查磁盘指纹,防止把外部修改静默覆盖.
//!
//! 两个用例:
//! 1) `write_output_checked` 在磁盘内容变化后返回 `Conflict`,且**不写入**;
//! 2) auto 模式 session 在写盘前发现外部改动,后台写盘失败、dirty 保留、盘上
//!    仍是外部版本.
//!
//! 指纹是 mtime + len,不是内容哈希;测试用不同长度避开粗粒度 mtime.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use configen::app::SchemaSession;
use configen::io::{OutputWriteError, output_fingerprint, read_output, write_output_checked};
use configen::schema::{ConfigSchema, OutputFormat};
use configen::state::AppState;
use serde_json::json;
use tempfile::tempdir;

fn schema_for(output_path: &Path) -> ConfigSchema {
    serde_json::from_value(json!({
        "title": "T",
        "output": {
            "path": output_path.display().to_string(),
            "create_parents": true,
            "save_mode": "auto",
            "reload_policy": "on_change"
        },
        "configs": [
            {"key": "name", "label": "Name", "type": "string", "default": "alpha"}
        ]
    }))
    .unwrap()
}

#[test]
fn checked_write_rejects_stale_fingerprint() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("output.json");
    fs::write(&path, r#"{"name":"alpha"}"#).unwrap();
    let schema = schema_for(&path);
    let mut state = AppState::from_schema_with_overrides(&schema, &HashMap::new());
    state
        .values_mut()
        .insert("name".into(), json!("local-edit"));

    let expected = output_fingerprint(&path).expect("文件存在应有指纹");
    // 外部写入一个更长的版本,避开 mtime 精度.
    fs::write(&path, r#"{"name":"external-longer"}"#).unwrap();

    let err = write_output_checked(
        &path,
        &schema,
        &state,
        true,
        OutputFormat::Json,
        Some(&expected),
    )
    .expect_err("旧指纹应被拒绝");
    assert!(
        matches!(err, OutputWriteError::Conflict { .. }),
        "应为 Conflict: {err:?}"
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        r#"{"name":"external-longer"}"#,
        "冲突时不能覆盖磁盘"
    );
}

#[test]
fn auto_flush_detects_external_change_before_write() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("output.json");
    fs::write(&path, r#"{"name":"alpha"}"#).unwrap();
    let schema = schema_for(&path);
    let overrides: HashMap<String, serde_json::Value> =
        read_output(&path, &schema, OutputFormat::Json).unwrap();
    let state = AppState::from_schema_with_overrides(&schema, &overrides);
    let mut session = SchemaSession::new_with_state(
        schema,
        configen::io::SchemaSource::File(dir.path().join("schema.json")),
        Some(path.clone()),
        state,
    );
    session
        .state
        .values_mut()
        .insert("name".into(), json!("local-edit"));
    session.mark_dirty();
    session.last_write = Instant::now() - Duration::from_secs(1);

    // 外部改动发生在 session 抓取指纹之后、flush 之前.
    fs::write(&path, r#"{"name":"external-longer"}"#).unwrap();
    session.flush_if_dirty();
    assert!(session.write_in_progress, "应已发起后台写盘");

    let deadline = Instant::now() + Duration::from_secs(5);
    while session.write_in_progress && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
        session.poll_write_results();
    }
    assert!(!session.write_in_progress, "后台写盘应在 5s 内结束");
    assert!(session.dirty, "冲突后必须保留 dirty,让用户重试/处理");
    assert!(
        session
            .last_save_error
            .as_deref()
            .is_some_and(|e| e.contains("changed_on_disk") || e.contains("外部修改")),
        "应留下冲突错误,实际:{:?}",
        session.last_save_error
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        r#"{"name":"external-longer"}"#,
        "auto flush 不能覆盖外部改动"
    );
}
