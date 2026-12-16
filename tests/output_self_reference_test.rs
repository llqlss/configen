//! output 指向 schema 或 manifest 自身时必须禁用写盘.
//!
//! CLI 在 `cli::set::resolve_output` 会拒绝这种路径,GUI 之前没有同样的检查:
//! 启动时把 schema 当配置读(未知键被忽略),用户改一个字段后自动保存就把
//! schema / manifest 覆盖成一份配置.

use std::fs;

use configen::app::{ConfigApp, SchemaSession};
use configen::cli::StartupOptions;
use configen::i18n::Lang;
use configen::schema::ManifestEntry;

fn schema_with_output(schema_path: &std::path::Path, output: &str) -> (ManifestEntry, String) {
    let raw = format!(
        r#"{{"output":{{"path":"{output}","format":"json","save_mode":"auto"}},"configs":[
            {{"key":"name","label":"Name","type":"string","default":"default"}}
        ]}}"#
    );
    fs::write(schema_path, &raw).unwrap();
    (
        ManifestEntry {
            id: "s".into(),
            name: "s".into(),
            path: schema_path.to_path_buf(),
        },
        raw,
    )
}

#[test]
fn output_pointing_at_schema_disables_writes() {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    let (entry, original) = schema_with_output(&schema_path, "schema.json");

    let (session, _) = SchemaSession::from_manifest_entry(&entry, None, Lang::Zh);

    assert!(
        session.output_path.is_none(),
        "output 与 schema 同文件时必须禁用写盘,否则首次编辑会覆盖 schema"
    );
    assert!(
        session.startup_read_error.is_some(),
        "必须记录原因,让用户知道为什么没有 output"
    );
    assert_eq!(
        fs::read_to_string(&schema_path).unwrap(),
        original,
        "启动阶段不能改动 schema 文件"
    );
}

/// manifest 模式:output 与 manifest 同文件时,启动层必须挡住写盘.
#[test]
fn app_boot_disables_output_equal_to_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    schema_with_output(&schema_path, "manifest.json");
    let manifest_path = dir.path().join("manifest.json");
    let original = r#"{"version":1,"schemas":[{"id":"s","name":"s","path":"schema.json"}]}"#;
    fs::write(&manifest_path, original).unwrap();

    let app = ConfigApp::new_with(StartupOptions {
        manifest: Some(manifest_path.clone()),
        ..Default::default()
    });

    let session = app
        .sessions
        .values()
        .next()
        .expect("manifest 里应有一个 session");
    assert!(
        session.output_path.is_none(),
        "output 与 manifest 同文件时必须禁用写盘,否则首次编辑会覆盖 manifest"
    );
    assert_eq!(
        fs::read_to_string(&manifest_path).unwrap(),
        original,
        "启动阶段不能改动 manifest"
    );
}

/// schema 重载把 output.path 改成 schema 自身时,同步逻辑必须重新挡住.
#[test]
fn schema_reload_reapplies_output_guard() {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    let (entry, _) = schema_with_output(&schema_path, "out.json");
    let (mut session, _) = SchemaSession::from_manifest_entry(&entry, None, Lang::Zh);
    assert!(session.output_path.is_some(), "初始 output 应正常");

    session.schema.output.as_mut().unwrap().path = "schema.json".into();
    session.sync_output_path_from_schema();

    assert!(
        session.output_path.is_none(),
        "schema 重载后 output 指向 schema 自身时也必须禁用写盘"
    );
    assert!(session.startup_read_error.is_some());
}
