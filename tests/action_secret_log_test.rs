//! P0-2:secret 字段值不能进入 action 日志 / 错误历史.
//!
//! 回归背景:点击按钮的 `${item_value}` 会把 secret 明文展开进命令;失败时
//! `PostSaveError` / 日志正文 / toast 都原样保留 command + stderr.这里用一条
//! 故意失败的命令锁住:执行时拿到真实值(命令能 echo 出来),但**记录**里只有
//! 掩码.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use configen::app::{SchemaSession, TriggerSource};
use configen::i18n::Lang;
use configen::schema::ManifestEntry;
use tempfile::tempdir;

fn build_session(schema_toml: &str, dir: &Path) -> SchemaSession {
    let schema_path = dir.join("schema.toml");
    fs::write(&schema_path, schema_toml).unwrap();
    let entry = ManifestEntry {
        id: "test".into(),
        name: "test".into(),
        path: schema_path,
    };
    let (mut session, _warn) = SchemaSession::from_manifest_entry(&entry, None, Lang::Zh);
    // 消化启动期那次 auto 写盘与它触发的 save action.
    let deadline = Instant::now() + Duration::from_secs(5);
    while session.write_in_progress && Instant::now() < deadline {
        session.poll_write_results();
        std::thread::sleep(Duration::from_millis(5));
    }
    while session.post_save_in_flight > 0 {
        session
            .post_save_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("启动期 action 未完成");
        session.post_save_in_flight = 0;
    }
    while session.post_save_rx.try_recv().is_ok() {}
    session
}

#[test]
fn secret_value_is_redacted_in_action_logs_and_errors() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let schema_toml = format!(
        r##"[output]
path = "{}"

[[configs]]
key = "token"
label = "Token"
type = "string"
default = "hunter2"
secret = true

[[configs.actions]]
label = "Fail"

[[configs.actions.commands]]
command = "echo ${{item_value}} >&2; exit 1"
shell = true
"##,
        out.display()
    );
    let mut session = build_session(&schema_toml, dir.path());

    session
        .trigger_action(TriggerSource::Click {
            item_key: "token",
            action_idx: 0,
            lang: Lang::Zh,
        })
        .expect("click 应发起 action");
    let summary = session
        .post_save_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("action 应在 10s 内回包");
    assert_eq!(summary.failed, 1, "命令应失败: {summary:?}");
    let err = &summary.errors[0];
    assert!(
        !err.command.contains("hunter2") && !err.stderr.contains("hunter2"),
        "command/stderr 不应含 secret: {err:?}"
    );
    assert!(err.command.contains("******"), "command 应留掩码: {err:?}");
    if let Some(path) = err.log_path.as_deref() {
        let body = fs::read_to_string(path).unwrap();
        assert!(!body.contains("hunter2"), "日志正文不应含 secret: {body}");
        assert!(body.contains("******"), "日志正文应留掩码: {body}");
    }
}
