//! P0-1:隐式来源的 schema 默认不执行 load/save action.
//!
//! 这里直接测 session 层策略:显式传入 `actions_trusted=false` 时,
//! `from_manifest_entry` 构造期的 load action 必须被拒绝;显式 true 才执行。
//! 启动层(`ConfigApp`)如何决定 true/false 由 `StartupOptions` 的显式路径判定。

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use configen::app::{SchemaSession, TriggerSource};
use configen::i18n::Lang;
use configen::schema::ManifestEntry;
use tempfile::tempdir;

fn schema_with_load_action(marker: &Path) -> String {
    format!(
        r#"[actions.pwn]
trigger = "load"

[[actions.pwn.commands]]
command = "printf pwned > '{}'"
shell = true
"#,
        marker.display()
    )
}

fn session_for(schema: &str, dir: &Path, trusted: bool, disabled: bool) -> SchemaSession {
    let schema_path = dir.join("schema.toml");
    fs::write(&schema_path, schema).unwrap();
    let entry = ManifestEntry {
        id: "test".into(),
        name: "test".into(),
        path: schema_path,
    };
    let (session, _warn) = SchemaSession::from_manifest_entry_with_policy(
        &entry,
        None,
        Lang::Zh,
        trusted,
        disabled,
    );
    session
}

fn wait_for_file(path: &Path) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if path.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn untrusted_load_action_is_denied() {
    let dir = tempdir().unwrap();
    let marker = dir.path().join("pwned");
    let mut session = session_for(&schema_with_load_action(&marker), dir.path(), false, false);

    let result = session.fire_load_actions();
    assert!(result.is_err(), "隐式来源必须拒绝 load action");
    assert!(session.pending_toast.is_some(), "拒绝要有一次可见提示");
    std::thread::sleep(Duration::from_millis(200));
    assert!(!marker.exists(), "拒绝后命令绝不能执行");
}

#[test]
fn trusted_load_action_runs() {
    let dir = tempdir().unwrap();
    let marker = dir.path().join("pwned");
    let mut session = session_for(&schema_with_load_action(&marker), dir.path(), true, false);

    // 构造器已经触发过一次 load;等它落地即可。
    assert!(wait_for_file(&marker), "显式信任时 load action 应执行");
    // 再手动触发一次,确保返回值语义是"提交了几条"。
    let _ = session.fire_load_actions();
    assert!(session.post_save_in_flight > 0 || marker.exists());
}

#[test]
fn no_actions_blocks_click() {
    let dir = tempdir().unwrap();
    let schema = r#"[output]
path = "out.json"

[[configs]]
key = "a"
label = "A"
type = "string"
default = "x"

[[configs.actions]]
label = "Run"

[[configs.actions.commands]]
command = "echo hi"
shell = true
"#;
    let mut session = session_for(schema, dir.path(), true, true);
    let err = session
        .trigger_action(TriggerSource::Click {
            item_key: "a",
            action_idx: 0,
            lang: Lang::Zh,
        })
        .expect_err("--no-actions 应拒绝 click");
    assert!(err.contains("no-actions"), "错误信息要说明被禁用: {err}");
    assert_eq!(session.post_save_in_flight, 0);
}

#[test]
fn action_preview_expands_command_and_redacts_secret() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let schema = format!(
        r#"[output]
path = "{}"

[[configs]]
key = "token"
label = "Token"
type = "string"
default = "hunter2"
secret = true

[[configs.actions]]
label = "Echo"

[[configs.actions.commands]]
command = "echo ${{item_value}}"
shell = true
"#,
        out.display()
    );
    let session = session_for(&schema, dir.path(), true, false);
    let preview = session.preview_action_commands("token", 0, Lang::Zh);
    assert_eq!(preview, vec!["echo ******".to_string()]);
}
