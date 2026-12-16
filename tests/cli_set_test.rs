use configen::cli::set::run_set;
use configen::schema::OutputFormat;
use std::path::Path;

fn schema(dir: &Path) -> std::path::PathBuf {
    let p = dir.join("schema.json");
    std::fs::write(
        &p,
        r#"{"output":{"path":"out.json","format":"json"},"configs":[
            {"key":"server.port","label":"P","type":"integer","default":8080},
            {"key":"mode","label":"M","type":"string","default":"a"},
            {"key":"tags","label":"T","type":"string_list","default":[]}
        ]}"#,
    )
    .unwrap();
    p
}

fn set(
    schema: &Path,
    args: &[&str],
    set_json: &[&str],
    dry_run: bool,
    check: bool,
    force: bool,
) -> i32 {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let j: Vec<String> = set_json.iter().map(|s| s.to_string()).collect();
    run_set(
        schema, &a, &j, None, None, dry_run, true, false, force, check, false,
    )
}

#[test]
fn set_writes_typed_values_and_nested_keys() {
    let dir = tempfile::tempdir().unwrap();
    let s = schema(dir.path());
    assert_eq!(
        set(
            &s,
            &["server.port=9090", "mode=b"],
            &["tags=[\"x\",\"y\"]"],
            false,
            false,
            false
        ),
        0
    );
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join("out.json")).unwrap())
            .unwrap();
    assert_eq!(v["server"]["port"], 9090);
    assert_eq!(v["mode"], "b");
    assert_eq!(v["tags"], serde_json::json!(["x", "y"]));
}

#[test]
fn set_refuses_to_overwrite_the_schema_itself() {
    let dir = tempfile::tempdir().unwrap();
    let s = schema(dir.path());
    let before = std::fs::read_to_string(&s).unwrap();
    let rc = run_set(
        &s,
        &["mode=b".to_string()],
        &[],
        Some(&s),
        None,
        false,
        true,
        false,
        true,
        false,
        false,
    );
    assert_eq!(rc, 1);
    assert_eq!(std::fs::read_to_string(&s).unwrap(), before);
}

#[test]
fn set_rejects_unknown_key_and_wrong_type() {
    let dir = tempfile::tempdir().unwrap();
    let s = schema(dir.path());
    assert_eq!(set(&s, &["nope=1"], &[], false, false, false), 1);
    assert_eq!(set(&s, &["server.port=abc"], &[], false, false, false), 1);
    assert!(!dir.path().join("out.json").exists());
}

#[test]
fn set_dry_run_and_check_do_not_write() {
    let dir = tempfile::tempdir().unwrap();
    let s = schema(dir.path());
    assert_eq!(set(&s, &["mode=z"], &[], true, false, false), 0);
    assert!(!dir.path().join("out.json").exists());
    assert_eq!(set(&s, &["mode=z"], &[], false, true, false), 0);
    assert!(!dir.path().join("out.json").exists());
}

#[test]
fn set_toml_roundtrip_preserves_comment() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.toml");
    std::fs::write(&out, "# keep me\nmode = \"old\"\n").unwrap();
    let s = dir.path().join("schema.json");
    std::fs::write(
        &s,
        r#"{"output":{"path":"out.toml","format":"toml"},"configs":[
            {"key":"mode","label":"M","type":"string","default":"a"}
        ]}"#,
    )
    .unwrap();
    let a = vec!["mode=new".to_string()];
    assert_eq!(
        run_set(
            &s,
            &a,
            &[],
            None,
            Some(OutputFormat::Toml),
            false,
            true,
            false,
            false,
            false,
            false
        ),
        0
    );
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.contains("# keep me"));
    assert!(text.contains("mode = \"new\""));
}

fn set_run_actions(schema: &Path) -> i32 {
    run_set(
        schema,
        &["mode=x".to_string()],
        &[],
        None,
        None,
        false,
        false,
        true,
        false,
        false,
        false,
    )
}

#[test]
fn set_run_actions_executes_save_hook() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran.txt");
    let s = dir.path().join("schema.json");
    std::fs::write(
        &s,
        format!(
            r#"{{"output":{{"path":"out.json","format":"json"}},"configs":[
                {{"key":"mode","label":"M","type":"string","default":"a"}}
            ],"actions":{{"save":{{"trigger":"save","commands":[
                {{"command":"sh","args":["-c","echo ran > {}"]}}
            ]}}}}}}"#,
            marker.display()
        ),
    )
    .unwrap();
    assert_eq!(set_run_actions(&s), 0);
    assert_eq!(std::fs::read_to_string(&marker).unwrap().trim(), "ran");
}

#[test]
fn set_run_actions_fails_with_exit_3() {
    let dir = tempfile::tempdir().unwrap();
    let s = dir.path().join("schema.json");
    std::fs::write(
        &s,
        r#"{"output":{"path":"out.json","format":"json"},"configs":[
            {"key":"mode","label":"M","type":"string","default":"a"}
        ],"actions":{"save":{"trigger":"save","commands":[
            {"command":"sh","args":["-c","exit 1"]}
        ]}}}"#,
    )
    .unwrap();
    assert_eq!(set_run_actions(&s), 3);
}

#[test]
fn set_check_rejects_output_whose_parent_is_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, "not a directory").unwrap();
    let s = dir.path().join("schema.json");
    std::fs::write(
        &s,
        r#"{"output":{"path":"blocker/out.json","format":"json"},"configs":[
            {"key":"mode","label":"M","type":"string","default":"a"}
        ]}"#,
    )
    .unwrap();
    assert_eq!(set(&s, &["mode=z"], &[], false, true, false), 2);
    assert!(!dir.path().join("blocker/out.json").exists());
}

#[test]
fn set_honors_schema_create_parents_without_cli_flag() {
    let dir = tempfile::tempdir().unwrap();
    let s = dir.path().join("schema.json");
    std::fs::write(
        &s,
        r#"{"output":{"path":"nested/dir/out.json","format":"json","create_parents":true},"configs":[
            {"key":"mode","label":"M","type":"string","default":"a"}
        ]}"#,
    )
    .unwrap();
    assert_eq!(set(&s, &["mode=z"], &[], false, true, false), 0);
    assert!(!dir.path().join("nested").exists(), "--check 不应创建目录");
    assert_eq!(set(&s, &["mode=z"], &[], false, false, false), 0);
    assert!(dir.path().join("nested/dir/out.json").is_file());
}
