//! Regression test: x86 Mac 自动保存模式下, 状态栏错误弹出 "Reload from disk" 按钮.
//!
//! BUG 触发时序(x86 Mac 上 FSEvents 推送比 mpsc 更早到达 UI 线程):
//!
//! 用户在 UI 里编辑 item, 触发 mark_dirty, state.dirty = true.
//! 200ms debounce 后, flush_if_dirty 调 spawn_write_job 启动后台线程写盘,
//! session.write_in_progress = true.
//! 后台 fs::write 完成后, FSEvents 推 DataWrite 事件, 走 notify tx.push.
//! 后台线程 read_mtime 后 tx.send(WriteResult) 给 UI 线程的 write_rx.
//!
//! UI 帧进入 ui():
//! drain_and_process_watcher_events 先跑: FSEvents 已先到, 输出 OutputChanged
//! 事件. session.output_mtime 还是 spawn 前的旧值(WriteResult 还没回来),
//! prev_mtime != cur_mtime, 不被识别为自写, has_unsaved_changes() = true,
//! 错误进入 dirty 分支: pending_external_changes.insert + toast + 状态栏
//! "Reload from disk" 按钮.
//! poll_write_results_all_sessions 后跑: WriteResult 到达, 更新 output_mtime,
//! 但已晚, 按钮已显示.
//!
//! 期望行为(修复后):
//! session.write_in_progress = true 时, process_watcher_event 应识别为自写盘
//! 事件, 跳过 apply_external_overrides, 不进 pending_external_changes, 不弹 toast.
//! session.write_in_progress = false 且 mtime 真变了时, 仍应正确识别为外部修改,
//! 排队到 pending_external_changes(行为不变).
//!
//! 实际行为(修复前): 错误进入 dirty 分支, 弹 toast, 进 pending_external_changes.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};

use configen::app::{ConfigApp, SchemaSession};
use configen::schema::{ConfigSchema, OutputFormat, ReloadPolicy};
use configen::state::AppState;
use configen::watcher::WatcherEvent;
use tempfile::tempdir;

// ----- fixtures ------------------------------------------------------------

fn make_schema_with_reload_policy(
    dir: &tempfile::TempDir,
    policy: ReloadPolicy,
) -> (PathBuf, PathBuf) {
    let schema_raw = json!({
        "title": "Test",
        "output": {
            "path": dir.path().join("output.json").display().to_string(),
            "create_parents": true,
            "save_mode": "auto",
            "auto_save_interval_ms": 200,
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

fn build_app(schema_json: &str, output_path: &Path, id: &str) -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    let schema: ConfigSchema = serde_json::from_str(schema_json).unwrap();
    let overrides: HashMap<String, Value> =
        configen::io::read_output(output_path, &schema, OutputFormat::Json).unwrap_or_default();
    let state = AppState::from_schema_with_overrides(&schema, &overrides);
    let session = SchemaSession {
        schema: schema.clone(),
        state,
        source: configen::io::SchemaSource::File(output_path.to_path_buf()),
        output_path: Some(output_path.to_path_buf()),
        dirty: false,
        manual_pending: false,
        last_write: Instant::now(),
        last_save_at: None,
        last_save_error: None,
        undo_stack: configen::state::UndoStack::new(),
        schema_mtime: Some(SystemTime::now()),
        output_mtime: None,
        schema_load_warning: None,
        post_save_rx: std::sync::mpsc::channel::<configen::io::PostSaveSummary>().1,
        post_save_tx: std::sync::mpsc::channel::<configen::io::PostSaveSummary>().0,
        post_save_task_pending: false,
        write_in_progress: false,
        write_rx: None,
        schema_reload_in_progress: false,
        pending_toast: None,
        item_views: Default::default(),
        group_views: Default::default(),
    };
    app.sessions.shift_remove(configen::app::LEGACY_SCHEMA_ID);
    app.sessions.insert(id.to_string(), session);
    app.open_tabs.shift_remove(configen::app::LEGACY_SCHEMA_ID);
    app.open_tabs.insert(id.to_string());
    app.active = Some(id.to_string());
    app
}

// ----- 核心 BUG 修复测试 ----------------------------------------------------

#[test]
fn process_watcher_event_skips_output_change_when_write_in_progress() {
    // 场景: 自动保存模式, 后台写盘在飞, FSEvents 推送 OutputChanged 事件
    // (session.write_in_progress=true, session.dirty=true, mtime 已变但
    // session.output_mtime 还没被 poll 更新, prev != cur).
    // 期望: 识别为自写盘, 跳过 apply_external_overrides, 不进 pending_external_changes.

    let dir = tempdir().unwrap();
    let (_schema_path, output_path) = make_schema_with_reload_policy(&dir, ReloadPolicy::OnChange);

    let schema_json = format!(
        r#"{{"title":"T","output":{{"path":"{}","create_parents":true,"save_mode":"auto","reload_policy":"on_change"}},"configs":[
            {{"key":"name","label":"N","type":"string","default":"alpha"}}
        ]}}"#,
        output_path.display()
    );

    let mut app = build_app(&schema_json, &output_path, "s1");
    {
        let s = app.sessions.get_mut("s1").unwrap();
        // 用户编辑: state.dirty = true.
        s.state.values.insert("name".into(), json!("local-edit"));
        s.dirty = true;
        // spawn_write_job 已发出: write_in_progress = true.
        s.write_in_progress = true;
        // session.output_mtime 还是 spawn 前的旧值(WriteResult 还没回来),
        // 但磁盘 mtime 已是新值(fs::write 已被 FSEvents 检测).
    }

    // 模拟 FSEvents 已先于 mpsc 到达 UI 线程的 drain 阶段.
    // process_watcher_event 此时不应该进 dirty 分支.
    let changed = app.process_watcher_event(&WatcherEvent::OutputChanged(output_path.clone()));
    assert!(
        changed,
        "事件应被识别为自写并消费(返回 true 表示路由到对应 session)"
    );

    assert!(
        !app.pending_external_changes.contains_key("s1"),
        "write_in_progress=true 时应识别为自写, 不应进入 pending_external_changes. \
         修复前 BUG: FSEvents 在 x86 Mac 上比 mpsc 先到 UI 线程, drain 时 \
         output_mtime 还是旧值, prev_mtime != cur_mtime, 触发 '外部修改' 误判, \
         状态栏错误弹出 'Reload from disk' 按钮, 提示用户覆盖本地编辑(实际上 \
         Configen 自己正在自动保存, 不应弹此提示)."
    );

    if let Some(toast) = app.toast.as_ref() {
        assert!(
            !toast.text.contains("外部修改"),
            "write_in_progress=true 时不应弹 'output 被外部修改' toast, \
             当前 toast: {:?}",
            toast.text
        );
    }

    let s = app.sessions.get("s1").unwrap();
    assert!(
        s.dirty,
        "state.dirty 不应被自写事件清掉(自写 ≠ 外部修改, dirty 由 poll_write_results 清)"
    );
    assert_eq!(
        s.state.values.get("name").unwrap(),
        &json!("local-edit"),
        "本地编辑不应被覆盖"
    );
}

// ----- 控制组: write_in_progress=false 时行为不变 ----------------------------

#[test]
fn process_watcher_event_still_queues_when_write_in_progress_false_and_mtime_changed() {
    // 控制组: write_in_progress=false 且 mtime 真变了 → 仍应正确识别为外部修改,
    // 排队到 pending_external_changes. 这个行为必须保留, 不能被新逻辑误伤.

    let dir = tempdir().unwrap();
    let (_schema_path, output_path) = make_schema_with_reload_policy(&dir, ReloadPolicy::OnChange);

    let schema_json = format!(
        r#"{{"title":"T","output":{{"path":"{}","create_parents":true,"save_mode":"manual","reload_policy":"on_change"}},"configs":[
            {{"key":"name","label":"N","type":"string","default":"alpha"}}
        ]}}"#,
        output_path.display()
    );

    let mut app = build_app(&schema_json, &output_path, "s1");
    {
        let s = app.sessions.get_mut("s1").unwrap();
        s.state.values.insert("name".into(), json!("local-edit"));
        s.dirty = true;
        // session.output_mtime 显式设为 60s 前, 与新 mtime 一定不一致.
        s.output_mtime = Some(SystemTime::now() - Duration::from_secs(60));
        s.write_in_progress = false;
    }

    fs::write(&output_path, r#"{"name":"external-edit"}"#).unwrap();

    let changed = app.process_watcher_event(&WatcherEvent::OutputChanged(output_path.clone()));
    assert!(changed, "事件被消费(虽然 dirty 时没应用到 state)");
    assert!(
        app.pending_external_changes.contains_key("s1"),
        "write_in_progress=false 且 mtime 真变了 → 仍应排队到 pending_external_changes"
    );
}

// ----- 自写识别(mtime 一致) 行为不变 ---------------------------------------

#[test]
fn process_watcher_event_treats_mtime_match_as_self_write() {
    // BUG1 修复(pre-existing): mtime 一致 = 自写, 跳过.
    // write_in_progress=false + mtime 一致, 仍应正确识别为自写.

    let dir = tempdir().unwrap();
    let (_schema_path, output_path) = make_schema_with_reload_policy(&dir, ReloadPolicy::OnChange);

    let schema_json = format!(
        r#"{{"title":"T","output":{{"path":"{}","create_parents":true,"save_mode":"auto","reload_policy":"on_change"}},"configs":[
            {{"key":"name","label":"N","type":"string","default":"alpha"}}
        ]}}"#,
        output_path.display()
    );

    let mut app = build_app(&schema_json, &output_path, "s1");
    {
        let s = app.sessions.get_mut("s1").unwrap();
        s.state.values.insert("name".into(), json!("local-edit"));
        s.dirty = true;
        // 模拟"do_write 已成功 + output_mtime 已被 poll 更新":
        //   session.output_mtime = 磁盘当前 mtime → 一致.
        s.output_mtime = fs::metadata(&output_path).unwrap().modified().ok();
        s.write_in_progress = false;
    }

    let changed = app.process_watcher_event(&WatcherEvent::OutputChanged(output_path.clone()));
    assert!(changed);
    assert!(
        !app.pending_external_changes.contains_key("s1"),
        "mtime 一致时仍应被识别为自写, 不进 pending"
    );
}
