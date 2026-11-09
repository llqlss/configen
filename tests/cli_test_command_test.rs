use std::path::Path;

use configen::cli_test::run_test;

fn write_schema(dir: &Path) -> std::path::PathBuf {
    let p = dir.join("schema.json");
    std::fs::write(
        &p,
        r#"{
          "output": {"path": "out.json"},
          "configs": [
            {"key":"mode","label":"Mode","type":"string_enum","default":"plain",
             "options":["plain","secure"]},
            {"key":"cert","label":"Cert","type":"string","default":"",
             "show_when":{"key":"mode","equals":"secure"}},
            {"key":"port","label":"Port","type":"integer","default":80,
             "min":0,"max":65535,"step":5}
          ]
        }"#,
    )
    .unwrap();
    p
}

#[test]
fn cases_pass_for_visibility_and_output() {
    let dir = tempfile::tempdir().unwrap();
    let schema = write_schema(dir.path());
    let cases = dir.path().join("cases.toml");
    std::fs::write(
        &cases,
        r#"
version = 1
[[case]]
name = "cert visible"
set = { mode = "secure", cert = "/tmp/c.pem" }
expect_visible = ["cert"]
expect_output = { mode = "secure", cert = "/tmp/c.pem" }

[[case]]
name = "plain hides cert"
set = { mode = "plain" }
expect_hidden = ["cert"]

[[case]]
name = "step grid"
set = { port = 81 }
expect_warnings = ["StepMismatch:port"]
"#,
    )
    .unwrap();
    assert_eq!(run_test(&schema, &cases, None, false, false, false), 0);
}

#[test]
fn cases_report_failures_and_list() {
    let dir = tempfile::tempdir().unwrap();
    let schema = write_schema(dir.path());
    let cases = dir.path().join("cases.toml");
    std::fs::write(
        &cases,
        r#"
version = 1
[[case]]
name = "bad"
set = { mode = "plain" }
expect_visible = ["cert"]
"#,
    )
    .unwrap();
    assert_eq!(run_test(&schema, &cases, None, false, false, false), 1);
    assert_eq!(
        run_test(&schema, &cases, Some("bad"), true, false, false),
        0
    );
}

#[test]
fn zero_filter_matches_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let schema = write_schema(dir.path());
    let cases = dir.path().join("cases.toml");
    std::fs::write(
        &cases,
        r#"
version = 1
[[case]]
name = "kept"
set = { mode = "plain" }
"#,
    )
    .unwrap();
    assert_eq!(
        run_test(&schema, &cases, Some("typo"), false, false, false),
        2,
        "filter 拼错时 CI 不能假绿"
    );
    assert_eq!(
        run_test(&schema, &cases, Some("typo"), true, false, false),
        0,
        "--list 是查询,零匹配只输出空列表"
    );
}

#[test]
fn unknown_case_field_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let schema = write_schema(dir.path());
    let cases = dir.path().join("cases.toml");
    std::fs::write(
        &cases,
        r#"
version = 1
[[case]]
name = "typo"
expect_visble = ["cert"]
"#,
    )
    .unwrap();
    assert_eq!(run_test(&schema, &cases, None, false, false, false), 2);
}
