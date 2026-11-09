//! 回归:相对 output.path 必须按 schema 所在目录解析.
//!
//! 此前 GUI 用进程 cwd 解析 —— 同一份 schema 从不同目录启动会写不同文件,而
//! CLI (set/history/doctor) 用的是 schema 目录,两边给出两个答案.

use configen::app::SchemaSession;
use configen::i18n::Lang;
use configen::schema::ManifestEntry;

#[test]
fn relative_output_resolves_against_schema_directory() {
    let dir = tempfile::tempdir().unwrap();
    let schema_dir = dir.path().join("schemas");
    std::fs::create_dir_all(&schema_dir).unwrap();
    let schema_path = schema_dir.join("schema.json");
    std::fs::write(
        &schema_path,
        r#"{"output":{"path":"out.json","format":"json"},"configs":[
            {"key":"name","label":"Name","type":"string","default":"x"}
        ]}"#,
    )
    .unwrap();
    std::fs::write(schema_dir.join("out.json"), r#"{"name":"persisted"}"#).unwrap();
    let entry = ManifestEntry {
        id: "s".into(),
        name: "s".into(),
        path: schema_path,
    };

    let (session, _) = SchemaSession::from_manifest_entry(&entry, None, Lang::Zh);
    assert_eq!(
        session.state.get("name"),
        Some(&serde_json::json!("persisted")),
        "启动读取也必须按 schema 目录解析 output,否则会无视已有配置"
    );
    let expected = schema_dir.canonicalize().unwrap().join("out.json");
    assert_eq!(
        session.output_path.as_deref(),
        Some(expected.as_path()),
        "相对 output 必须落在 schema 目录,而不是进程 cwd"
    );
}

#[test]
fn relative_toml_output_resolves_against_schema_directory() {
    let dir = tempfile::tempdir().unwrap();
    let schema_dir = dir.path().join("schemas");
    std::fs::create_dir_all(&schema_dir).unwrap();
    let schema_path = schema_dir.join("schema.toml");
    std::fs::write(
        &schema_path,
        r#"output = { path = "out.toml", format = "toml" }

[[configs]]
key = "name"
label = "Name"
type = "string"
default = "x"
"#,
    )
    .unwrap();
    std::fs::write(schema_dir.join("out.toml"), "name = \"persisted-toml\"\n").unwrap();
    let entry = ManifestEntry {
        id: "s".into(),
        name: "s".into(),
        path: schema_path,
    };

    let (session, _) = SchemaSession::from_manifest_entry(&entry, None, Lang::Zh);
    assert_eq!(
        session.state.get("name"),
        Some(&serde_json::json!("persisted-toml")),
        "TOML output 的启动回填也必须按 schema 目录解析"
    );
}
