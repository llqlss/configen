//! BUG 复现测试:
//! - BUG1: 拖动 integer 数值触发"output 被外部修改"误报
//! - BUG2: groups 内的项目无法出现在 state.values,导致显示和修改都异常

use configen::schema::parse_schema;
use configen::state::AppState;
use tempfile::tempdir;

const GROUP_BUG_SCHEMA: &str = r#"{
  "title": "test",
  "output": {"path": "/tmp/test-out.json"},
  "configs": [
    {"key": "top.a", "label": "Top A", "type": "integer", "default": 1}
  ],
  "groups": [
    {
      "key": "g1",
      "label": "Group 1",
      "items": [
        {"key": "grp.host", "label": "Host", "type": "string", "default": "127.0.0.1"},
        {"key": "grp.port", "label": "Port", "type": "integer", "default": 8080}
      ]
    }
  ]
}"#;

#[test]
fn bug2_group_items_missing_from_state() {
    let schema = parse_schema(GROUP_BUG_SCHEMA);
    let state = AppState::from_schema(&schema);
    assert!(
        state.get("grp.host").is_some(),
        "BUG2 confirmed: grp.host not in state.values, value={:?}",
        state.get("grp.host")
    );
    assert!(
        state.get("grp.port").is_some(),
        "BUG2 confirmed: grp.port not in state.values, value={:?}",
        state.get("grp.port")
    );
}

#[test]
fn bug2_group_items_missing_from_state_with_overrides() {
    let schema = parse_schema(GROUP_BUG_SCHEMA);
    let mut overrides = std::collections::HashMap::new();
    overrides.insert("grp.host".to_string(), serde_json::json!("10.0.0.1"));
    overrides.insert("grp.port".to_string(), serde_json::json!(9999));
    let state = AppState::from_schema_with_overrides(&schema, &overrides);
    assert_eq!(
        state.get("grp.host"),
        Some(&serde_json::json!("10.0.0.1")),
        "BUG2: overrides for grp.host should be applied"
    );
    assert_eq!(
        state.get("grp.port"),
        Some(&serde_json::json!(9999)),
        "BUG2: overrides for grp.port should be applied"
    );
}

// BUG1 修复测试:用户拖动 integer → 写盘 → 自己触发 watcher 事件,
// 不应触发"output 被外部修改,本地编辑待确认" toast.

use configen::app::ConfigApp;
use configen::i18n::Lang;
use configen::schema::OutputFormat;
use configen::watcher::WatcherEvent;
use std::fs;
use std::path::Path;
use std::time::Instant;

const BUG1_SCHEMA: &str = r##"{
  "title": "bug1 test",
  "output": {
    "path": "PLACEHOLDER_OUTPUT_PATH",
    "create_parents": true,
    "save_mode": "auto",
    "reload_policy": "on_change"
  },
  "configs": [
    {
      "key": "server.port",
      "label": "服务器端口",
      "type": "integer",
      "default": 8080,
      "accent": "#E69500"
    }
  ]
}"##;

fn setup_app_with_output(output_path: &Path) -> ConfigApp {
    // 用 canonicalize 后的路径,让 process_watcher_event 中 op.as_path() == canonical.as_path() 比对成功
    let canonical = output_path
        .canonicalize()
        .unwrap_or_else(|_| output_path.to_path_buf());
    let schema_json =
        BUG1_SCHEMA.replace("PLACEHOLDER_OUTPUT_PATH", &canonical.display().to_string());
    fs::write(&canonical, r#"{"server":{"port":8080}}"#).unwrap();
    let mut app = ConfigApp::new_for_test();
    let (mut session, _schema) = session_with_schema_and_output(&schema_json, &canonical);
    session.output_mtime = Some(std::time::SystemTime::now());
    app.sessions.shift_remove(configen::app::LEGACY_SCHEMA_ID);
    app.sessions.insert("s1".to_string(), session);
    app.open_tabs.shift_remove(configen::app::LEGACY_SCHEMA_ID);
    app.open_tabs.insert("s1".to_string());
    app.active = Some("s1".to_string());
    app
}

fn session_with_schema_and_output(
    schema_raw: &str,
    output_path: &Path,
) -> (configen::app::SchemaSession, configen::schema::ConfigSchema) {
    let schema: configen::schema::ConfigSchema = serde_json::from_str(schema_raw).unwrap();
    let output_overrides: std::collections::HashMap<String, serde_json::Value> =
        configen::io::read_output(output_path, &schema, OutputFormat::Json).unwrap_or_default();
    let state = configen::state::AppState::from_schema_with_overrides(&schema, &output_overrides);
    let session = configen::app::SchemaSession {
        schema: schema.clone(),
        state,
        source: configen::io::SchemaSource::File(output_path.to_path_buf()),
        output_path: Some(output_path.to_path_buf()),
        dirty: false,
        manual_pending: false,
        last_write: Instant::now(),
        last_save_at: None,
        last_save_error: None,
        write_dropped_no_output: false,
        undo_stack: configen::state::UndoStack::new(),
        schema_mtime: Some(std::time::SystemTime::now()),
        output_mtime: None,
        schema_load_warning: None,
        lint: None,
        post_save_rx: std::sync::mpsc::channel::<configen::io::PostSaveSummary>().1,
        post_save_tx: std::sync::mpsc::channel::<configen::io::PostSaveSummary>().0,
        post_save_task_pending: false,
        write_in_progress: false,
        write_rx: None,
        schema_reload_in_progress: false,
        schema_epoch: 0,
        pending_toast: None,
        item_views: Default::default(),
        group_views: Default::default(),
    };
    (session, schema)
}

#[test]
fn bug1_self_write_does_not_trigger_external_modify_toast() {
    let dir = tempdir().unwrap();
    let output_path = dir.path().join("out.json");
    fs::write(&output_path, r#"{"server":{"port":8080}}"#).unwrap();
    let mut app = setup_app_with_output(&output_path);

    // 模拟用户拖动 integer:state.dirty 设为 true(session.dirty 还没更新)
    {
        let s = app.sessions.get_mut("s1").unwrap();
        s.state
            .set_with_undo(&mut s.undo_stack, "server.port", serde_json::json!(8081));
        assert!(s.state.is_dirty(), "拖动后 state.dirty 必须为 true");
        // 不调 mark_dirty,模拟"在 mark_dirty 清 dirty 之前到达 watcher 事件"的时序
    }

    // 模拟 do_write 写盘成功(把 mtime 更新成新值)
    {
        let s = app.sessions.get_mut("s1").unwrap();
        assert!(
            matches!(
                s.do_write(Lang::Zh),
                configen::app::DoWriteOutcome::Wrote(_)
            ),
            "write should succeed"
        );
        assert!(
            s.output_mtime.is_some(),
            "do_write 后 output_mtime 必须被更新"
        );
    }

    let prev_mtime = app.sessions.get("s1").unwrap().output_mtime;
    let canonical = output_path
        .canonicalize()
        .unwrap_or_else(|_| output_path.clone());
    let changed = app.process_watcher_event(&WatcherEvent::OutputChanged(canonical));
    assert!(changed, "process_watcher_event 应返回 true(被路由)");

    // BUG1 验证:不应有 toast
    assert!(
        app.toast.is_none(),
        "BUG1: 自己写盘触发的事件不应弹 toast,实际 toast = {:?}",
        app.toast.as_ref().map(|t| &t.text)
    );
    assert!(
        app.pending_external_changes.is_empty(),
        "BUG1: 自己写盘触发的事件不应排队到 pending_external_changes"
    );

    // mtime 应被刷新到当前值
    let new_mtime = app.sessions.get("s1").unwrap().output_mtime;
    assert!(
        new_mtime.is_some(),
        "BUG1: 处理完事件后 output_mtime 应保持"
    );
    assert_eq!(new_mtime, prev_mtime, "BUG1: 自己的写盘后 mtime 应该一致");
}

#[test]
fn bug1_real_external_modification_still_triggers_toast() {
    let dir = tempdir().unwrap();
    let output_path = dir.path().join("out.json");
    fs::write(&output_path, r#"{"server":{"port":8080}}"#).unwrap();
    let mut app = setup_app_with_output(&output_path);

    // 设置 last_write 较早 + 写盘成功 → mtime 已更新
    {
        let s = app.sessions.get_mut("s1").unwrap();
        assert!(
            matches!(
                s.do_write(Lang::Zh),
                configen::app::DoWriteOutcome::Wrote(_)
            ),
            "write should succeed"
        );
    }
    let mtime_before_external = app.sessions.get("s1").unwrap().output_mtime;

    // 让 mtime 推进:等待 50ms 或直接修改文件触发 mtime 改变
    std::thread::sleep(std::time::Duration::from_millis(50));
    let canonical = output_path
        .canonicalize()
        .unwrap_or_else(|_| output_path.clone());
    fs::write(&canonical, r#"{"server":{"port":9999}}"#).unwrap();

    // 模拟 state dirty(用户在编辑) → dirty guard 应触发 toast
    {
        let s = app.sessions.get_mut("s1").unwrap();
        s.state
            .set_with_undo(&mut s.undo_stack, "server.port", serde_json::json!(8081));
    }

    let canonical = output_path
        .canonicalize()
        .unwrap_or_else(|_| output_path.clone());
    let changed = app.process_watcher_event(&WatcherEvent::OutputChanged(canonical));
    assert!(changed, "process_watcher_event 应返回 true");
    assert!(
        app.toast.is_some(),
        "真实的外部修改(用户有未保存编辑)应触发 toast"
    );
    assert!(
        app.pending_external_changes.contains_key("s1"),
        "真实外部修改应排队到 pending_external_changes"
    );
    let _ = mtime_before_external; // 仅用于表明 mtime 是变化的起点
}

// 端到端测试:examples/schema.example.json 中 groups 内的 server.host / server.port 应能正确加载.
// 直接用仓库根目录的 examples/schema.example.json 来验证 BUG2 修复.

#[test]
fn bug2_schema_example_groups_load_into_state() {
    use std::fs;
    let schema_raw = fs::read_to_string(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/schema.example.json"),
    )
    .expect("examples/schema.example.json 应存在");
    let schema = parse_schema(&schema_raw);
    let state = AppState::from_schema(&schema);

    // 顶层 configs 项仍然在 state
    assert!(
        state.get("enable_logging").is_some(),
        "顶层 enable_logging 应在 state"
    );

    // group.items 必须也在 state(这正是 BUG2 修复的核心)
    assert!(
        state.get("server.host").is_some(),
        "BUG2: server.host 必须从 group.items 进入 state"
    );
    assert!(
        state.get("server.port").is_some(),
        "BUG2: server.port 必须从 group.items 进入 state"
    );
    assert_eq!(
        state.get("server.host"),
        Some(&serde_json::json!("127.0.0.1")),
        "server.host 应取 default"
    );
    assert_eq!(
        state.get("server.port"),
        Some(&serde_json::json!(8080)),
        "server.port 应取 default"
    );

    // 第二组(tls)的 items 同样要进入 state
    assert!(
        state.get("network.tls.enabled").is_some(),
        "BUG2: network.tls.enabled 必须从 group.items 进入 state"
    );
    assert!(
        state.get("network.tls.cert_path").is_some(),
        "BUG2: network.tls.cert_path 必须从 group.items 进入 state"
    );
    assert!(
        state.get("network.tls.verify").is_some(),
        "BUG2: network.tls.verify 必须从 group.items 进入 state"
    );

    // 第三组(experimental)也包含一个 item
    assert!(
        state.get("experimental.cache_size_mb").is_some(),
        "BUG2: experimental.cache_size_mb 必须从 group.items 进入 state"
    );

    // 写盘后应包含 group.items 的 key
    use configen::io::write_output;
    let tmp = std::env::temp_dir().join("configen-bug2-e2e.json");
    write_output(&tmp, &schema, &state, true, OutputFormat::Json).expect("write should succeed");
    let raw = fs::read_to_string(&tmp).expect("read should succeed");
    let v: serde_json::Value = serde_json::from_str(&raw).expect("parse should succeed");
    let obj = v.as_object().expect("object");
    // 顶层必须有 server、network、experimental 三个 group 的根 key
    assert!(
        obj.contains_key("server"),
        "写盘后顶层必须有 server 节点,实际 keys: {:?}",
        obj.keys().collect::<Vec<_>>()
    );
    assert!(
        obj.contains_key("network"),
        "写盘后顶层必须有 network 节点,实际 keys: {:?}",
        obj.keys().collect::<Vec<_>>()
    );
    assert!(
        obj.contains_key("experimental"),
        "写盘后顶层必须有 experimental 节点,实际 keys: {:?}",
        obj.keys().collect::<Vec<_>>()
    );
    let server = obj
        .get("server")
        .and_then(|s| s.as_object())
        .expect("server 应为 object");
    assert_eq!(
        server.get("host").and_then(|v| v.as_str()),
        Some("127.0.0.1")
    );
    assert_eq!(server.get("port").and_then(|v| v.as_i64()), Some(8080));
    let _ = std::fs::remove_file(&tmp);
}
