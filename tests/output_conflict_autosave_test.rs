//! P0-3:外部改动未决时,auto / on_blur 不能在本帧自动保存覆盖它.
//!
//! 回归背景:session 级 `flush_if_dirty` 只看 dirty / debounce,不知道
//! `ConfigApp::pending_external_changes`;watcher 在 dirty 时只把路径入队,
//! 主循环随后照样 flush,于是本地值覆盖磁盘.这里锁住三件事:
//! 1) pending 存在时 app 级 flush 完全跳过该 session;
//! 2) 「保留我的修改」清 pending、保留 dirty、暂停后续自动保存;
//! 3) 下一次编辑恢复自动保存.
//!
//! 用 `auto` 保存模式,与现有只覆盖 `manual` 的冲突测试互补.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use configen::app::{ConfigApp, SchemaSession};
use configen::schema::{ConfigSchema, OutputFormat};
use configen::state::AppState;
use serde_json::json;
use tempfile::tempdir;

fn build_auto_session(dir: &tempfile::TempDir, output_path: &Path) -> SchemaSession {
    let schema_raw = json!({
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
    });
    let schema: ConfigSchema = serde_json::from_value(schema_raw).unwrap();
    let overrides: HashMap<String, serde_json::Value> =
        configen::io::read_output(output_path, &schema, OutputFormat::Json).unwrap_or_default();
    let state = AppState::from_schema_with_overrides(&schema, &overrides);
    let mut session = SchemaSession::new_with_state(
        schema,
        configen::io::SchemaSource::File(dir.path().join("schema.json")),
        Some(output_path.to_path_buf()),
        state,
    );
    session.output_mtime = configen::io::read_mtime(output_path);
    session.last_write = Instant::now() - session.write_debounce();
    session
}

fn build_app(dir: &tempfile::TempDir, output_path: &Path) -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    let session = build_auto_session(dir, output_path);
    app.sessions.shift_remove(configen::app::LEGACY_SCHEMA_ID);
    app.sessions.insert("s1".to_string(), session);
    app.open_tabs.shift_remove(configen::app::LEGACY_SCHEMA_ID);
    app.open_tabs.insert("s1".to_string());
    app.active = Some("s1".to_string());
    app
}

fn make_dirty_with_pending(app: &mut ConfigApp, output_path: &Path) {
    let session = app.sessions.get_mut("s1").unwrap();
    session
        .state
        .values_mut()
        .insert("name".into(), json!("local-edit"));
    session.dirty = true;
    app.pending_external_changes
        .insert("s1".to_string(), output_path.to_path_buf());
}

#[test]
fn pending_external_change_blocks_auto_flush() {
    let dir = tempdir().unwrap();
    let output_path = dir.path().join("output.json");
    fs::write(&output_path, r#"{"name":"alpha"}"#).unwrap();
    let mut app = build_app(&dir, &output_path);
    make_dirty_with_pending(&mut app, &output_path);

    let ctx = egui::Context::default();
    app.flush_if_dirty(&ctx);

    assert!(
        app.pending_external_changes.contains_key("s1"),
        "pending 不应在 flush 中被吞掉"
    );
    assert!(
        !app.sessions.get("s1").unwrap().write_in_progress,
        "pending 存在时不应发起写盘"
    );
    assert_eq!(
        fs::read_to_string(&output_path).unwrap().trim(),
        r#"{"name":"alpha"}"#,
        "pending 存在时磁盘必须保持外部值"
    );
}

#[test]
fn keep_local_edits_clears_pending_keeps_dirty_and_pauses_autosave() {
    let dir = tempdir().unwrap();
    let output_path = dir.path().join("output.json");
    fs::write(&output_path, r#"{"name":"alpha"}"#).unwrap();
    let mut app = build_app(&dir, &output_path);
    make_dirty_with_pending(&mut app, &output_path);

    assert!(app.keep_local_edits_for("s1"), "有 pending 时应成功");
    assert!(
        !app.pending_external_changes.contains_key("s1"),
        "保留我的修改后 pending 应清掉"
    );

    let session = app.sessions.get("s1").unwrap();
    assert_eq!(
        session.state.values.get("name").unwrap(),
        &json!("local-edit")
    );
    assert!(session.has_unsaved_changes(), "本地修改不能丢");
    assert!(session.auto_save_paused, "自动保存应暂停到下一次编辑");

    // 再 flush 一次:暂停标记必须挡住 dirty,否则「保留我的」等于没点.
    let ctx = egui::Context::default();
    app.flush_if_dirty(&ctx);
    assert!(!app.sessions.get("s1").unwrap().write_in_progress);
    assert_eq!(
        fs::read_to_string(&output_path).unwrap().trim(),
        r#"{"name":"alpha"}"#,
        "暂停期间不应把本地值写回磁盘"
    );

    // 下一次编辑恢复自动保存:只验证标记,不在测试里等 debounce 写盘.
    app.sessions.get_mut("s1").unwrap().mark_dirty();
    assert!(
        !app.sessions.get("s1").unwrap().auto_save_paused,
        "mark_dirty 应恢复自动保存"
    );
}

#[test]
fn accepting_external_output_clears_pause_after_keep() {
    let dir = tempdir().unwrap();
    let output_path = dir.path().join("output.json");
    fs::write(&output_path, r#"{"name":"alpha"}"#).unwrap();
    let mut app = build_app(&dir, &output_path);
    make_dirty_with_pending(&mut app, &output_path);

    assert!(app.keep_local_edits_for("s1"));
    assert!(app.sessions.get("s1").unwrap().auto_save_paused);

    fs::write(&output_path, r#"{"name":"gamma"}"#).unwrap();
    // 模拟 watcher 又发现一次外部改动(keep 已清掉上一条 pending).
    app.pending_external_changes
        .insert("s1".to_string(), output_path.clone());
    assert!(app.accept_external_output_for("s1"));
    let session = app.sessions.get("s1").unwrap();
    assert_eq!(session.state.values.get("name").unwrap(), &json!("gamma"));
    assert!(
        !session.auto_save_paused,
        "接受外部改动后应清掉暂停,否则后续保存被永久挡住"
    );
}
