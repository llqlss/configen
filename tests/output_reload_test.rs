use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};

use configen::app::{ConfigApp, PendingActionConfirm, SchemaSession};
use configen::schema::{ConfigSchema, OutputFormat, ReloadPolicy};
use configen::state::AppState;
use configen::watcher::WatcherEvent;
// postfix below: ensure unused stays clean

use tempfile::tempdir;

// ----- 测试 fixture helpers -------------------------------------------------

/// 写一个最小 schema + 同目录 output 文件,output.policy = OnChange.
/// 返回 (schema_path_canonical, output_path_canonical).
fn make_schema_with_reload_policy(
    dir: &tempfile::TempDir,
    policy: ReloadPolicy,
) -> (PathBuf, PathBuf) {
    let schema_raw = json!({
        "title": "Test",
        "output": {
            "path": dir.path().join("output.json").display().to_string(),
            "create_parents": true,
            "save_mode": "manual",
            "reload_policy": match policy {
                ReloadPolicy::None => "none",
                ReloadPolicy::OnChange => "on_change",
            }
        },
        "configs": [
            {"key":"name", "label":"Name", "type":"string", "default":"alpha"}
        ]
    });
    let schema_path = dir.path().join("schema.json");
    fs::write(
        &schema_path,
        serde_json::to_string_pretty(&schema_raw).unwrap(),
    )
    .unwrap();
    let output_path = dir.path().join("output.json");
    fs::write(&output_path, r#"{"name":"alpha"}"#).unwrap();
    (
        schema_path.canonicalize().unwrap(),
        output_path.canonicalize().unwrap(),
    )
}

/// 用一个独立的、可控的 SchemaSession 替代 new_for_test 里那个内置 schema 的 session.
/// 返回的 session 是干净的,可以直接 mutate 用于后续断言.
fn session_with_schema_and_output(
    schema_raw: &str,
    output_path: &Path,
) -> (SchemaSession, ConfigSchema) {
    let schema: ConfigSchema = serde_json::from_str(schema_raw).unwrap();
    let output_overrides: HashMap<String, Value> =
        configen::io::read_output(output_path, &schema, OutputFormat::Json).unwrap_or_default();
    let state = AppState::from_schema_with_overrides(&schema, &output_overrides);
    let mut session = SchemaSession::new_with_state(
        schema.clone(),
        configen::io::SchemaSource::File(output_path.to_path_buf()),
        Some(output_path.to_path_buf()),
        state,
    );
    session.schema_mtime = Some(SystemTime::now());
    session.output_mtime = None;
    session.last_write = Instant::now();
    (session, schema)
}

// ----- 单元层:SchemaSession::apply_external_overrides 行为 --------------------

#[test]
fn session_apply_external_overrides_clean_session_reseeds_state() {
    // clean 状态下应用 overrides → state 反映 overrides + 返回 true.
    let dir = tempdir().unwrap();
    let (_schema_path, output_path) = make_schema_with_reload_policy(&dir, ReloadPolicy::OnChange);

    let schema_raw = format!(
        r#"{{"title":"T","output":{{"path":"{}","create_parents":true,"save_mode":"manual"}},"configs":[
            {{"key":"name","label":"N","type":"string","default":"alpha"}}
        ]}}"#,
        output_path.display()
    );
    let (mut session, _schema) = session_with_schema_and_output(&schema_raw, &output_path);
    assert!(!session.state.is_dirty(), "fixture 应是干净的");
    assert_eq!(session.state.values.get("name").unwrap(), &json!("alpha"));

    let overrides = HashMap::from([("name".to_string(), json!("beta"))]);
    let applied = session.apply_external_overrides(&overrides);
    assert!(applied, "clean session 应该接受 overrides");
    assert_eq!(session.state.values.get("name").unwrap(), &json!("beta"));
}

#[test]
fn session_apply_external_overrides_dirty_session_keeps_state_returns_false() {
    // dirty 状态下应用 overrides → state 不变 + 返回 false.
    let dir = tempdir().unwrap();
    let (_schema_path, output_path) = make_schema_with_reload_policy(&dir, ReloadPolicy::OnChange);

    let schema_raw = format!(
        r#"{{"title":"T","output":{{"path":"{}","create_parents":true,"save_mode":"manual"}},"configs":[
            {{"key":"name","label":"N","type":"string","default":"alpha"}}
        ]}}"#,
        output_path.display()
    );
    let (mut session, _schema) = session_with_schema_and_output(&schema_raw, &output_path);
    // 改 state 里的值,同时把 SchemaSession.dirty 置 true(让 has_unsaved_changes 看到).
    session
        .state
        .values_mut()
        .insert("name".into(), json!("local-edit"));
    session.dirty = true;
    // 也让 AppState.dirty 触发 is_dirty=true
    // (见 set_with_undo,与 set 不同:这里直接 mutate values)
    // 实际上 AppState.dirty 需要 mark_dirty 类方法 — 走 has_unsaved_changes 即可.
    assert!(session.has_unsaved_changes(), "应有未保存修改");

    let overrides = HashMap::from([("name".to_string(), json!("beta"))]);
    let applied = session.apply_external_overrides(&overrides);
    assert!(!applied, "dirty session 应该拒绝覆盖");
    assert_eq!(
        session.state.values.get("name").unwrap(),
        &json!("local-edit"),
        "state 应保留本地编辑"
    );
}

// ----- 集成层:ConfigApp::process_watcher_event 路由 -------------------------

fn build_app_with_single_session(schema_json: &str, output_path: &Path, id: &str) -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    let (mut session, _schema) = session_with_schema_and_output(schema_json, output_path);
    session.source = configen::io::SchemaSource::File(output_path.to_path_buf());
    // 替换掉 new_for_test 默认注入的 legacy session,塞入我们的测试 session.
    app.sessions.shift_remove(configen::app::LEGACY_SCHEMA_ID);
    app.sessions.insert(id.to_string(), session);
    app.open_tabs.shift_remove(configen::app::LEGACY_SCHEMA_ID);
    app.open_tabs.insert(id.to_string());
    app.active = Some(id.to_string());
    app
}

#[test]
fn app_process_watcher_event_output_clean_reseeds_state() {
    let dir = tempdir().unwrap();
    let (_schema_path, output_path) = make_schema_with_reload_policy(&dir, ReloadPolicy::OnChange);

    let schema_json = format!(
        r#"{{"title":"T","output":{{"path":"{}","create_parents":true,"save_mode":"manual","reload_policy":"on_change"}},"configs":[
            {{"key":"name","label":"N","type":"string","default":"alpha"}}
        ]}}"#,
        output_path.display()
    );

    let mut app = build_app_with_single_session(&schema_json, &output_path, "s1");
    app.pending_external_changes.clear();
    app.sessions.get_mut("s1").unwrap().last_save_error = Some("旧错误".into());
    // 修改 output 文件后再让 process 处理
    fs::write(&output_path, r#"{"name":"gamma"}"#).unwrap();
    let changed = app.process_watcher_event(&WatcherEvent::OutputChanged(output_path.clone()));
    assert!(changed, "clean session 应处理 OutputChanged 事件");
    let session = app.sessions.get("s1").unwrap();
    assert_eq!(session.state.values.get("name").unwrap(), &json!("gamma"));
    assert!(
        app.pending_external_changes.is_empty(),
        "clean session 不应有 pending_external_changes"
    );
    assert!(
        session.last_save_error.is_none(),
        "自动 reseed 后旧保存错误也应清掉"
    );
}

#[test]
fn app_process_watcher_event_output_dirty_queues_pending_external() {
    let dir = tempdir().unwrap();
    let (_schema_path, output_path) = make_schema_with_reload_policy(&dir, ReloadPolicy::OnChange);

    let schema_json = format!(
        r#"{{"title":"T","output":{{"path":"{}","create_parents":true,"save_mode":"manual","reload_policy":"on_change"}},"configs":[
            {{"key":"name","label":"N","type":"string","default":"alpha"}}
        ]}}"#,
        output_path.display()
    );

    let mut app = build_app_with_single_session(&schema_json, &output_path, "s1");
    {
        let s = app.sessions.get_mut("s1").unwrap();
        s.state
            .values_mut()
            .insert("name".into(), json!("local-edit"));
        s.dirty = true;
    }
    assert!(app.sessions.get("s1").unwrap().has_unsaved_changes());

    fs::write(&output_path, r#"{"name":"gamma"}"#).unwrap();
    let changed = app.process_watcher_event(&WatcherEvent::OutputChanged(output_path.clone()));
    assert!(changed, "事件被消费了(虽然没应用到 state)");
    let session = app.sessions.get("s1").unwrap();
    assert_eq!(
        session.state.values.get("name").unwrap(),
        &json!("local-edit")
    );
    assert!(session.has_unsaved_changes());
    assert!(app.pending_external_changes.contains_key("s1"));
    {
        let s = app.sessions.get_mut("s1").unwrap();
        s.last_save_error = Some("旧保存错误".into());
        s.write_dropped_no_output = true;
    }
    app.pending_action_confirms.push(PendingActionConfirm {
        session_id: "s1".into(),
        item_key: "name".into(),
        action_idx: 0,
        message: "确认?".into(),
        action_label: "危险操作".into(),
        preview: vec!["echo hi".into()],
    });

    // 状态栏点 "Reload from disk" → 应该清掉 dirty 并覆盖 state
    let accepted = app.accept_external_output_for("s1");
    assert!(accepted);
    let session = app.sessions.get("s1").unwrap();
    assert_eq!(session.state.values.get("name").unwrap(), &json!("gamma"));
    assert!(!app.pending_external_changes.contains_key("s1"));
    assert!(
        app.pending_action_confirms.is_empty(),
        "重载后旧值的待确认 action 必须清掉"
    );
    assert!(
        session.last_save_error.is_none(),
        "成功重载应清掉旧保存错误"
    );
    assert!(
        !session.write_dropped_no_output,
        "成功重载应清掉无 output 标记"
    );
}

#[test]
fn app_session_close_unwatches_output_path() {
    // 关闭 session 后,watcher 表里那个 output 路径应被 unwatch.
    let dir = tempdir().unwrap();
    let (_schema_path, output_path) = make_schema_with_reload_policy(&dir, ReloadPolicy::OnChange);

    let schema_json = format!(
        r#"{{"title":"T","output":{{"path":"{}","create_parents":true,"save_mode":"manual","reload_policy":"on_change"}},"configs":[
            {{"key":"name","label":"N","type":"string","default":"alpha"}}
        ]}}"#,
        output_path.display()
    );

    let mut app = build_app_with_single_session(&schema_json, &output_path, "s1");
    app.register_session_watchers("s1");

    // 关闭 session
    app.close_session("s1");

    let still_watching = app.watcher.is_watching(&output_path);
    assert!(
        !still_watching,
        "close_session 后 output 路径不应再被 watch"
    );
}

// ----- 集成层:刷新逻辑不要求实际跑背景线程,所以额外加一个 watcher-level 测试,---
// ----- 验证真实文件事件也能驱动 app.process_watcher_event 上层逻辑.---------------

#[test]
fn watcher_drive_clean_session_app() {
    use configen::watcher::{WatchTarget, WatcherHub};

    let dir = tempdir().unwrap();
    let output_path = dir.path().join("output.json");
    fs::write(&output_path, r#"{"name":"alpha"}"#).unwrap();
    let output_path = output_path.canonicalize().unwrap();

    let schema_json = format!(
        r#"{{"title":"T","output":{{"path":"{}","create_parents":true,"save_mode":"manual","reload_policy":"on_change"}},"configs":[
            {{"key":"name","label":"N","type":"string","default":"alpha"}}
        ]}}"#,
        output_path.display()
    );

    let mut app = build_app_with_single_session(&schema_json, &output_path, "s1");
    // 注册 watcher 让 hub 能接收事件(直接走 register_session_watchers 跟 schema 内置路径)
    app.register_session_watchers("s1");

    let mut hub = WatcherHub::new().unwrap();
    hub.watch(&output_path, WatchTarget::Output).unwrap();
    std::thread::sleep(Duration::from_millis(150));

    // 外部写文件 → drain → process 事件
    fs::write(&output_path, r#"{"name":"delta"}"#).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut changed = false;
    while Instant::now() < deadline {
        let events = hub.drain();
        for ev in &events {
            if app.process_watcher_event(ev) {
                changed = true;
            }
        }
        if changed {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    assert!(changed, "real notify event 应被 process_watcher_event 处理");
    let session = app.sessions.get("s1").unwrap();
    assert_eq!(session.state.values.get("name").unwrap(), &json!("delta"));
}

// ============================================================================
// ROUND-3a BUG-1 回归:`process_watcher_event` 必须用 schema 的 output.format,
//   不能写死 JSON.修复前 TOML output 文件的外部修改永远失败被静默丢弃.
// ============================================================================

#[test]
fn app_process_watcher_event_toml_output_reseeds_state() {
    let dir = tempdir().unwrap();
    // 用 helper 写 schema(声明 output.format = "toml") + canonical 后的 output 路径.
    let schema_path = dir.path().join("schema.json");
    let output_path = dir.path().join("output.toml");
    fs::write(&output_path, "name = \"alpha\"\n").unwrap();
    let schema_raw = json!({
        "title": "T",
        "output": {
            "path": output_path.display().to_string(),
            "create_parents": true,
            "save_mode": "manual",
            "reload_policy": "on_change",
            "format": "toml",
        },
        "configs": [
            {"key":"name", "label":"Name", "type":"string", "default":"alpha"}
        ]
    });
    fs::write(
        &schema_path,
        serde_json::to_string_pretty(&schema_raw).unwrap(),
    )
    .unwrap();
    let _schema_path_canon = schema_path.canonicalize().unwrap();
    let output_path_canon = output_path.canonicalize().unwrap();

    let schema_json_str = serde_json::to_string(&schema_raw).unwrap();
    let mut app = build_app_with_single_session(&schema_json_str, &output_path_canon, "s1");
    app.pending_external_changes.clear();
    // 外部把 TOML 改成 "delta"
    fs::write(&output_path_canon, "name = \"delta\"\n").unwrap();
    let changed =
        app.process_watcher_event(&WatcherEvent::OutputChanged(output_path_canon.clone()));
    assert!(
        changed,
        "TOML output 的 OutputChanged 事件应被处理(修复前会被错误格式丢弃)"
    );
    let session = app.sessions.get("s1").unwrap();
    assert_eq!(
        session.state.values.get("name").unwrap(),
        &json!("delta"),
        "state 应被 TOML 解析结果 reseed,修复前因写死 JSON 解析失败而丢弃"
    );
    assert!(
        app.pending_external_changes.is_empty(),
        "clean session 不应有 pending_external_changes"
    );
    assert!(
        session.last_save_error.is_none(),
        "自动 reseed 后旧保存错误也应清掉"
    );
}
