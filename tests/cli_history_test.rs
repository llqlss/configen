use configen::cli::history::run_history;
use configen::io::write_output;
use configen::schema::{OutputFormat, parse_schema};
use configen::state::AppState;

#[test]
fn lists_and_restores_backups() {
    let dir = tempfile::tempdir().expect("tempdir");
    let output = dir.path().join("settings.json");
    let schema_path = dir.path().join("schema.json");
    let schema_text = format!(
        r#"{{
            "configs": [{{"key":"value","label":"Value","type":"integer","default":1}}],
            "output": {{"path":{:?},"format":"json","history":true,"history_limit":5}}
        }}"#,
        output.display().to_string()
    );
    std::fs::write(&schema_path, schema_text).expect("schema");
    let schema = parse_schema(&std::fs::read_to_string(&schema_path).unwrap());
    let mut state = AppState::from_schema(&schema);
    write_output(&output, &schema, &state, true, OutputFormat::Json).expect("write");
    let first = std::fs::read_to_string(&output).unwrap();
    state.set("value", serde_json::json!(2));
    write_output(&output, &schema, &state, true, OutputFormat::Json).expect("write");
    let backups = configen::io::list_history(&output);
    assert_eq!(backups.len(), 1);

    assert_eq!(run_history(&schema_path, false, None), 0);
    assert_eq!(
        run_history(&schema_path, false, Some(&backups[0].backup)),
        0
    );
    assert_eq!(std::fs::read_to_string(&output).unwrap(), first);
}

/// schema 的 output.path 指回 schema 自身时,恢复会直接覆盖 schema;
/// 必须在写之前拒绝,而不是靠用户先读 doctor.
#[test]
fn restore_refuses_when_output_is_the_schema() {
    let dir = tempfile::tempdir().expect("tempdir");
    let schema_path = dir.path().join("schema.json");
    let schema_text = r#"{
        "configs": [{"key":"value","label":"Value","type":"integer","default":1}],
        "output": {"path":"schema.json","format":"json","history":true}
    }"#;
    std::fs::write(&schema_path, schema_text).expect("schema");
    let backup = dir.path().join("old.bak");
    std::fs::write(&backup, r#"{"value":9}"#).expect("backup");

    assert_eq!(run_history(&schema_path, false, Some(&backup)), 2);
    assert_eq!(
        std::fs::read_to_string(&schema_path).unwrap(),
        schema_text,
        "拒绝恢复时 schema 必须保持原样"
    );
}
