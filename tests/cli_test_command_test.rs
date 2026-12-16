use std::path::Path;

use configen::cli::test::run_test;
use configen::schema::parse_schema_with_warnings;
use configen::schema::test_case::{CaseFile, run_case};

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

// ── expect_actions ──────────────────────────────────────────────────────────

fn run_cases(schema_raw: &str, cases_raw: &str, dir: &Path) -> Vec<(String, Vec<String>)> {
    let (schema, _) = parse_schema_with_warnings(schema_raw, None);
    let file: CaseFile = toml::from_str(cases_raw).unwrap();
    file.cases
        .iter()
        .map(|case| {
            (
                case.name.clone(),
                run_case(&schema, case, false, Some(dir), Some(dir)),
            )
        })
        .collect()
}

fn case_failures<'a>(rows: &'a [(String, Vec<String>)], name: &str) -> &'a [String] {
    let (_, failures) = rows
        .iter()
        .find(|(case, _)| case == name)
        .unwrap_or_else(|| panic!("missing case {name}"));
    failures
}

fn assert_empty(rows: &[(String, Vec<String>)], name: &str) {
    let failures = case_failures(rows, name);
    assert!(
        failures.is_empty(),
        "{name}: unexpected failures: {failures:?}"
    );
}

fn assert_has(rows: &[(String, Vec<String>)], name: &str, needle: &str) {
    let failures = case_failures(rows, name);
    assert!(
        failures.iter().any(|f| f.contains(needle)),
        "{name}: expected {needle:?} in {failures:?}"
    );
}

fn assert_absent(rows: &[(String, Vec<String>)], name: &str, exact: &str) {
    let failures = case_failures(rows, name);
    assert!(
        !failures.iter().any(|f| f == exact),
        "{name}: unexpected failure {exact:?} in {failures:?}"
    );
}

#[test]
fn expect_actions_is_an_exact_set() {
    let dir = tempfile::tempdir().unwrap();
    let schema = r#"{
      "output": {"path": "out.json"},
      "post_save": {"enabled": true, "commands": [{"command": "echo saved"}]},
      "configs": [{"key": "x", "label": "X", "type": "string", "default": ""}]
    }"#;
    let rows = run_cases(
        schema,
        r#"
version = 1

[[case]]
name = "omitted"

[[case]]
name = "empty"
expect_actions = []

[[case]]
name = "listed"
expect_actions = ["post_save"]
"#,
        dir.path(),
    );
    assert_empty(&rows, "omitted");
    assert_has(&rows, "empty", "未期望但会触发: post_save");
    assert_empty(&rows, "listed");
}

#[test]
fn save_action_needs_output_and_names_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let schema = r#"{
      "post_save": {"enabled": true, "commands": [{"command": "echo saved"}]},
      "configs": [{"key": "x", "label": "X", "type": "string", "default": ""}]
    }"#;
    let rows = run_cases(
        schema,
        r#"
version = 1

[[case]]
name = "empty is fine"
expect_actions = []

[[case]]
name = "save without output"
expect_actions = ["post_save"]

[[case]]
name = "typo"
expect_actions = ["nope"]
"#,
        dir.path(),
    );
    assert_empty(&rows, "empty is fine");
    assert_has(
        &rows,
        "save without output",
        "期望触发但不会触发: post_save",
    );
    assert_has(&rows, "typo", "未知 action: nope");
    assert_has(&rows, "typo", "已登记 action: post_save (save)");
}

#[test]
fn disabled_post_save_says_registered_not_missing() {
    let dir = tempfile::tempdir().unwrap();
    let schema = r#"{
      "configs": [{"key": "x", "label": "X", "type": "string", "default": ""}],
      "post_save": {"commands": [{"command": "echo saved"}]}
    }"#;
    let rows = run_cases(
        schema,
        r#"
version = 1

[[case]]
name = "disabled hook"
expect_actions = ["post_save"]
"#,
        dir.path(),
    );
    assert_has(
        &rows,
        "disabled hook",
        "schema 里没有已登记的 action:检查 enabled 是否省略、命令是否为空",
    );
}

#[test]
fn action_level_when_uses_case_state() {
    let dir = tempfile::tempdir().unwrap();
    let schema = r#"{
      "configs": [
        {"key": "mode", "label": "Mode", "type": "string_enum", "default": "plain",
         "options": ["plain", "secure"]}
      ],
      "actions": {
        "deploy": {
          "trigger": "load",
          "when": {"state": {"key": "mode", "equals": "secure"}},
          "commands": [{"command": "echo deploy"}]
        }
      }
    }"#;
    let rows = run_cases(
        schema,
        r#"
version = 1

[[case]]
name = "plain blocks"
set = { mode = "plain" }
expect_actions = ["deploy"]

[[case]]
name = "secure fires"
set = { mode = "secure" }
expect_actions = ["deploy"]

[[case]]
name = "secure unexpected"
set = { mode = "secure" }
expect_actions = []
"#,
        dir.path(),
    );
    assert_has(&rows, "plain blocks", "期望触发但不会触发: deploy");
    assert_empty(&rows, "secure fires");
    assert_has(&rows, "secure unexpected", "未期望但会触发: deploy");
}

#[test]
fn command_when_partial_skip_and_env_injection() {
    let dir = tempfile::tempdir().unwrap();
    let schema = r#"{
      "configs": [{"key": "x", "label": "X", "type": "string", "default": ""}],
      "actions": {
        "partial": {
          "trigger": "load",
          "commands": [
            {"command": "echo a", "when": {"env_set": "TOKEN"}},
            {"command": "echo b"}
          ]
        },
        "all_skipped": {
          "trigger": "load",
          "commands": [
            {"command": "echo c", "when": {"env_equals": {"key": "MODE", "value": "prod"}}}
          ]
        }
      }
    }"#;
    let rows = run_cases(
        schema,
        r#"
version = 1

[[case]]
name = "partial still fires"
env = {}
expect_actions = ["partial"]

[[case]]
name = "injected env"
env = { TOKEN = "x", MODE = "prod" }
expect_actions = ["partial", "all_skipped"]

[[case]]
name = "all commands skipped"
env = { MODE = "dev" }
expect_actions = ["all_skipped"]
"#,
        dir.path(),
    );
    assert_empty(&rows, "partial still fires");
    assert_empty(&rows, "injected env");
    assert_has(
        &rows,
        "all commands skipped",
        "期望触发但不会触发: all_skipped",
    );
}

#[test]
fn click_action_requires_visible_item() {
    let dir = tempfile::tempdir().unwrap();
    let schema = r#"{
      "output": {"path": "out.json"},
      "configs": [
        {"key": "mode", "label": "Mode", "type": "string_enum", "default": "plain",
         "options": ["plain", "secure"]},
        {"key": "cert", "label": "Cert", "type": "string", "default": "",
         "show_when": {"key": "mode", "equals": "secure"}}
      ],
      "actions": {
        "cert.reload": {"trigger": "click", "item": "cert", "label": "Reload",
                        "commands": [{"command": "echo reload"}]}
      }
    }"#;
    let rows = run_cases(
        schema,
        r#"
version = 1

[[case]]
name = "hidden means unreachable"
set = { mode = "plain" }
expect_actions = []

[[case]]
name = "visible fires"
set = { mode = "secure" }
expect_actions = ["cert.reload"]

[[case]]
name = "hidden expected"
set = { mode = "plain" }
expect_actions = ["cert.reload"]

[[case]]
name = "visible unexpected"
set = { mode = "secure" }
expect_actions = []
"#,
        dir.path(),
    );
    assert_empty(&rows, "hidden means unreachable");
    assert_empty(&rows, "visible fires");
    assert_has(&rows, "hidden expected", "期望触发但不会触发: cert.reload");
    assert_has(&rows, "visible unexpected", "未期望但会触发: cert.reload");
}

#[test]
fn click_action_requires_output() {
    let dir = tempfile::tempdir().unwrap();
    let schema = r#"{
      "configs": [{"key": "cert", "label": "Cert", "type": "string", "default": ""}],
      "actions": {
        "cert.reload": {"trigger": "click", "item": "cert", "label": "Reload",
                        "commands": [{"command": "echo reload"}]}
      }
    }"#;
    let rows = run_cases(
        schema,
        r#"
version = 1

[[case]]
name = "no output"
expect_actions = ["cert.reload"]
"#,
        dir.path(),
    );
    assert_has(&rows, "no output", "期望触发但不会触发: cert.reload");
}

#[test]
fn legacy_click_names_and_hidden_items() {
    let dir = tempfile::tempdir().unwrap();
    let schema = r#"{
      "output": {"path": "out.json"},
      "configs": [
        {"key": "port", "label": "Port", "type": "integer", "default": 80,
         "actions": [{"label": "Ping", "commands": [{"command": "echo ping"}]}]},
        {"key": "hidden_port", "label": "Hidden", "type": "integer", "default": 90,
         "hidden": true,
         "actions": [{"label": "Hidden Ping", "commands": [{"command": "echo hidden"}]}]}
      ]
    }"#;
    let rows = run_cases(
        schema,
        r#"
version = 1

[[case]]
name = "legacy name works"
expect_actions = ["click:port#0"]

[[case]]
name = "hidden legacy is unreachable"
expect_actions = ["click:hidden_port#0"]
"#,
        dir.path(),
    );
    assert_empty(&rows, "legacy name works");
    assert_has(
        &rows,
        "hidden legacy is unreachable",
        "期望触发但不会触发: click:hidden_port#0",
    );
}

#[test]
fn file_conditions_are_relative_to_case_dir() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    let schema = r#"{
      "configs": [{"key": "x", "label": "X", "type": "string", "default": ""}],
      "actions": {
        "ready": {"trigger": "load", "when": {"file_exists": "ready.flag"},
                  "commands": [{"command": "echo ready"}]},
        "ready_in_sub": {"trigger": "load", "cwd": "sub",
                         "when": {"file_exists": "ready.flag"},
                         "commands": [{"command": "echo ready"}]}
      }
    }"#;
    let cases = r#"
version = 1

[[case]]
name = "file check"
expect_actions = ["ready", "ready_in_sub"]
"#;
    let before = run_cases(schema, cases, dir.path());
    assert_has(&before, "file check", "期望触发但不会触发: ready");
    assert_has(&before, "file check", "期望触发但不会触发: ready_in_sub");

    // 只放案例目录: ready 触发, ready_in_sub 的 cwd=sub 里没有文件.
    std::fs::write(dir.path().join("ready.flag"), "").unwrap();
    let dir_only = run_cases(schema, cases, dir.path());
    assert_absent(&dir_only, "file check", "期望触发但不会触发: ready");
    assert_has(&dir_only, "file check", "期望触发但不会触发: ready_in_sub");

    // 只放 sub: 反过来.如果 action_base 忽略 cwd,这里会同时找不到/找到错误的一份.
    std::fs::remove_file(dir.path().join("ready.flag")).unwrap();
    std::fs::write(dir.path().join("sub/ready.flag"), "").unwrap();
    let sub_only = run_cases(schema, cases, dir.path());
    assert_has(&sub_only, "file check", "期望触发但不会触发: ready");
    assert_absent(&sub_only, "file check", "期望触发但不会触发: ready_in_sub");
}

#[test]
fn empty_expect_actions_with_no_actions_passes() {
    let dir = tempfile::tempdir().unwrap();
    let schema = r#"{
      "configs": [{"key": "x", "label": "X", "type": "string", "default": ""}]
    }"#;
    let rows = run_cases(
        schema,
        r#"
version = 1

[[case]]
name = "nothing to fire"
expect_actions = []

[[case]]
name = "typo without book"
expect_actions = ["x"]
"#,
        dir.path(),
    );
    assert_empty(&rows, "nothing to fire");
    assert_has(&rows, "typo without book", "未知 action: x");
}
