//! Regression tests for the `output 反向 watch + 兜底轮询` feature.
//!
//! These tests pin down *both* layers of the original feature
//! (commit f3bd965 "feat(app): output 反向 watch + 状态栏 Reload from disk"):
//!
//! 1. **notify layer** — `ConfigApp::register_session_watchers` must actually
//!    register the output path on the `WatcherHub`, not silently succeed
//!    in empty mode. If the hub is empty, `watcher.is_watching(output_path)`
//!    returns false and the user never sees "Reload from disk".
//!
//! 2. **5s mtime fallback layer** — even if notify fails (FS unsupported /
//!    sandbox), `check_output_reload_all_sessions` must independently walk
//!    every session's `output_path` mtime and react to disk-side divergence.
//!    The previous implementation shared `last_global_schema_check` with
//!    `check_schema_reload_all_sessions`, which reset the timestamp every 5s
//!    and starved the output check.

use std::fs;
use std::time::{Duration, Instant};

use configen::app::{ConfigApp, SchemaSession};
use configen::io::SchemaSource;
use configen::schema::OutputFormat;
use configen::state::AppState;
use tempfile::tempdir;

// ----- helpers --------------------------------------------------------------

fn make_output_dir() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempdir().unwrap();
    let output_path = dir.path().join("output.json");
    fs::write(&output_path, r#"{"name":"alpha"}"#).unwrap();
    (dir, output_path.canonicalize().unwrap())
}

fn schema_json_for(output_path: &std::path::Path) -> String {
    format!(
        r#"{{"title":"T","output":{{"path":"{}","create_parents":true,"save_mode":"manual","reload_policy":"on_change"}},"configs":[
            {{"key":"name","label":"N","type":"string","default":"alpha"}}
        ]}}"#,
        output_path.display()
    )
}

fn build_app_with_output_session(
    schema_json: &str,
    output_path: &std::path::Path,
    id: &str,
) -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    let schema: configen::schema::ConfigSchema = serde_json::from_str(schema_json).unwrap();
    let overrides =
        configen::io::read_output(output_path, &schema, OutputFormat::Json).unwrap_or_default();
    let state = AppState::from_schema_with_overrides(&schema, &overrides);
    let mut session = SchemaSession::new_with_state(
        schema,
        SchemaSource::File(output_path.to_path_buf()),
        Some(output_path.to_path_buf()),
        state,
    );
    session.schema_mtime = Some(std::time::SystemTime::now());
    session.output_mtime = Some(std::time::SystemTime::now());
    session.last_write = Instant::now();
    app.sessions.shift_remove(configen::app::LEGACY_SCHEMA_ID);
    app.sessions.insert(id.to_string(), session);
    app.open_tabs.shift_remove(configen::app::LEGACY_SCHEMA_ID);
    app.open_tabs.insert(id.to_string());
    app.active = Some(id.to_string());
    app
}

// ----- Test 1: notify layer -------------------------------------------------
//
// Regression for "ConfigApp watcher 永远是 empty(), watch() 立即返回 Err".
// The feat commit f3bd965 promises that when the user manually edits the
// output.json file, the change is reflected in the UI within milliseconds
// via notify. But construct-empty-hub broke that promise.

#[test]
fn register_session_watchers_actually_watches_output_path() {
    let (_dir, output_path) = make_output_dir();
    let mut app = build_app_with_output_session(&schema_json_for(&output_path), &output_path, "s1");
    app.register_session_watchers("s1");

    assert!(
        app.watcher.is_watching(&output_path),
        "register_session_watchers 后, watcher.is_watching(output_path) 必须为 true. \
         当前 ConfigApp 把 watcher 字段硬编码为 WatcherHub::empty(), 导致 watch() \
         立即返回 Err, notify 后台线程从未启动, f3bd965 引入的 output 反向 watch 失效。"
    );
}

// ----- Test 2: 5s mtime fallback layer (clean session 自动 reseed) -----------
//
// 用户场景: 用户没在 UI 里编辑, 外部程序修改了 output.json.
// 期望: 5s 兜底轮询出来后, app 应自动 reseed, 状态栏不需要按钮.
//
// 之前 bug: check_output_reload_all_sessions 复用了 last_global_schema_check,
// 被 check_schema_reload_all_sessions 抢走 throttle 窗口, 永远进不去 mtime 比对.

#[test]
fn check_output_reload_reseeds_clean_session_after_throttle_window() {
    let (_dir, output_path) = make_output_dir();
    let mut app = build_app_with_output_session(&schema_json_for(&output_path), &output_path, "s1");
    app.register_session_watchers("s1");
    app.pending_external_changes.clear();

    // 拨 output check 的 throttle 戳 — 模拟下一个 5s 周期抵达.
    app.last_global_output_check = Instant::now() - Duration::from_secs(6);

    // mtime 未变化时, 第一次调用必须 noop.
    app.check_output_reload_all_sessions();
    assert!(
        app.pending_external_changes.is_empty(),
        "mtime 未变化时不应进入 pending_external_changes"
    );

    // 等 mtime 精度跨过 1s, 写新内容让 mtime 必然递增.
    let original_mtime = fs::metadata(&output_path).unwrap().modified().unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    fs::write(&output_path, r#"{"name":"beta"}"#).unwrap();
    let new_mtime = fs::metadata(&output_path).unwrap().modified().unwrap();
    assert!(
        new_mtime > original_mtime,
        "测试前提: mtime 必须递增 (新={:?}, 旧={:?})",
        new_mtime,
        original_mtime
    );

    // 重新拨 throttle 戳, 模拟下一个 5s 周期再次抵达.
    app.last_global_output_check = Instant::now() - Duration::from_secs(6);

    app.check_output_reload_all_sessions();

    // 关键断言: clean session 时 mtime 变化应被自动 reseed 到 state.
    // (用户场景: 改 output.json 后, UI 应反映新值, 不需要手动点 Reload from disk.)
    let name_after = app
        .sessions
        .get("s1")
        .expect("s1 session 应存在")
        .state
        .values
        .get("name")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    assert_eq!(
        name_after,
        serde_json::json!("beta"),
        "5s 兜底轮询应在 mtime 变化时把磁盘新内容 reseed 进 session.state. \
         当前实现复用了 last_global_schema_check, 被 check_schema_reload_all_sessions \
         抢走 throttle 窗口, 永远进不去 mtime 比对, 这条 reseed 路径从未执行."
    );
    // clean session 直接 reseed, 不应进入 pending_external_changes.
    assert!(
        app.pending_external_changes.is_empty(),
        "clean session 应直接 reseed, 不应进入 pending_external_changes"
    );
}

// ----- Test 3: 5s mtime fallback layer (dirty session 排队 pending) ---------
//
// 用户场景: 用户在 UI 里编辑了某个字段, 然后外部又修改了 output.json.
// 期望: 状态栏出现 'Reload from disk' 按钮, 等用户确认要不要覆盖.
//
// 同样依赖 check_output_reload_all_sessions 能正常运行 mtime 比对.

#[test]
fn check_output_reload_queues_pending_when_session_is_dirty() {
    let (_dir, output_path) = make_output_dir();
    let mut app = build_app_with_output_session(&schema_json_for(&output_path), &output_path, "s1");
    app.register_session_watchers("s1");
    app.pending_external_changes.clear();

    // 模拟 session 进入 dirty 状态 (用户在 UI 里改了一个字段).
    // manual save mode → mark_dirty 会设 manual_pending=true; save_mode=auto
    // 会设 dirty=true. 两条路都让 has_unsaved_changes() 返回 true.
    if let Some(s) = app.sessions.get_mut("s1") {
        s.mark_dirty();
    }

    // 拨 output check 的 throttle 戳.
    app.last_global_output_check = Instant::now() - Duration::from_secs(6);

    // 等 mtime 精度跨过 1s, 外部修改 output.json.
    let original_mtime = fs::metadata(&output_path).unwrap().modified().unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    fs::write(&output_path, r#"{"name":"gamma"}"#).unwrap();
    let new_mtime = fs::metadata(&output_path).unwrap().modified().unwrap();
    assert!(new_mtime > original_mtime, "mtime 必须递增");

    // 重新拨 throttle 戳.
    app.last_global_output_check = Instant::now() - Duration::from_secs(6);

    app.check_output_reload_all_sessions();

    // dirty session 时 mtime 变化应排队到 pending_external_changes, 等待用户在
    // 状态栏点 'Reload from disk' 按钮.
    assert!(
        !app.pending_external_changes.is_empty(),
        "dirty session 时 mtime 变化应排队到 pending_external_changes. \
         当前实现复用了 last_global_schema_check, 被 check_schema_reload_all_sessions \
         抢走 throttle 窗口, 永远进不去 mtime 比对."
    );
}

// ----- Test 4: end-to-end FS event → app state ------------------------------
//
// 模拟真实用户场景: 用真实 WatcherHub::new() 启动 notify 后台线程, 真实 watch
// output_path, 真实修改文件, 验证整个 notify 链路打通. 这个测试是 Bug 1 修复
// 的最强证据 (建立在前 3 个单元/集成测试之上).
//
// 这个测试也作为 `cargo run` GUI 验证的代理: GUI 跑时也是这个链路.

#[test]
fn end_to_end_fs_change_drives_app_state_reseed() {
    let (_dir, output_path) = make_output_dir();
    let mut app = build_app_with_output_session(&schema_json_for(&output_path), &output_path, "s1");
    app.register_session_watchers("s1");

    // 真实修改磁盘文件, 让 notify 后台线程推送事件.
    // 不用"睡 200ms 等注册"这种固定等待:慢机器上不够、快机器上白等.
    // 改成反复写 + 轮询, 由事件本身证明监听已就绪.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut got_event = false;
    while Instant::now() < deadline && !got_event {
        fs::write(&output_path, r#"{"name":"delta"}"#).unwrap();
        let poll_until = Instant::now() + Duration::from_millis(100);
        while Instant::now() < poll_until && !got_event {
            for ev in app.watcher.drain() {
                if matches!(ev, configen::watcher::WatcherEvent::OutputChanged(_)) {
                    // 把事件喂给 app 处理 (走 ui() 同样的 drain 路径).
                    app.process_watcher_event(&ev);
                    got_event = true;
                }
            }
            if !got_event {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    assert!(
        got_event,
        "5s 内没收到 OutputChanged 事件, notify 链路整体没工作. \
         候选原因: (a) WatcherHub 又退化到 empty/ (b) canonicalize 路径不匹配/ \
         (c) notify 在测试环境的 sandbox 受限."
    );

    // 验证 state 已反映磁盘新内容.
    let name_after = app
        .sessions
        .get("s1")
        .expect("s1 session")
        .state
        .values
        .get("name")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    assert_eq!(
        name_after,
        serde_json::json!("delta"),
        "end-to-end: FS event 应该驱动 session.state 由 alpha → delta"
    );
}

// ============================================================================
// 点号路径生成嵌套 JSON:外部修改嵌套 output 时,反向 watch 必须能正确 reseed.
// 这是 read_output 升级为 schema-aware 后的关键回归.
// ============================================================================

#[test]
fn external_modify_to_nested_output_reseeds_state() {
    let dir = tempdir().unwrap();
    let output_path = dir.path().join("nested_out.json");
    // 初始空文件,然后再 canonicalize(macOS 上 canonicalize 要求路径存在).
    fs::write(&output_path, "{}").unwrap();
    let canonical = output_path.canonicalize().unwrap();
    let schema_raw = format!(
        r#"{{"title":"T","output":{{"path":"{}","create_parents":true,"save_mode":"manual","reload_policy":"on_change"}},"configs":[
            {{"key":"name","label":"N","type":"string","default":"alpha"}},
            {{"key":"server.host","label":"SH","type":"string","default":"h0"}},
            {{"key":"server.port","label":"SP","type":"integer","default":80}}
        ]}}"#,
        canonical.display()
    );
    let mut app = build_app_with_output_session(&schema_raw, &canonical, "n1");

    // 模拟外部工具把嵌套值改了.
    fs::write(
        &canonical,
        r#"{"name":"beta","server":{"host":"external.example.com","port":443}}"#,
    )
    .unwrap();
    // mtime 必须比 session.output_mtime 更新一点.
    std::thread::sleep(Duration::from_millis(50));
    app.sessions.get_mut("n1").unwrap().output_mtime =
        Some(std::time::SystemTime::now() - Duration::from_secs(60));

    // 触发 5s mtime 兜底扫描.该函数返回 (),由 process_watcher_event 内部更新 session.state.
    let before = Instant::now();
    let mut handled = false;
    while before.elapsed() < Duration::from_secs(8) {
        // 第一次进入前跳过 throttle.
        app.check_output_reload_all_sessions();
        let sess = app.sessions.get("n1").expect("session 仍在");
        if sess.state.values.get("server.host") == Some(&serde_json::json!("external.example.com"))
        {
            handled = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(handled, "外部修改嵌套 output 必须在兜底扫描内被发现");

    let sess = app.sessions.get("n1").expect("session 仍在");
    assert_eq!(
        sess.state.values.get("name").unwrap(),
        &serde_json::json!("beta")
    );
    assert_eq!(
        sess.state.values.get("server.host").unwrap(),
        &serde_json::json!("external.example.com")
    );
    assert_eq!(
        sess.state.values.get("server.port").unwrap(),
        &serde_json::json!(443)
    );
}

/// 兜底轮询读 output 失败时不能把 mtime 记成「已处理」.
///
/// 外部把 output 写成非法 JSON / 不可读权限时,notify 与兜底两次 `read_output`
/// 都会失败.兜底末尾若无条件 `output_mtime = read_mtime(path)`,这次外部变更就
/// 永久不再被比较 —— UI 永远停在旧值,也没有「从磁盘重载」入口;兜底的意义就是
/// 重试,记账恰好销毁了重试机会.
#[test]
fn fallback_keeps_retrying_an_unreadable_output() {
    let (_dir, output_path) = make_output_dir();
    let mut app = build_app_with_output_session(&schema_json_for(&output_path), &output_path, "s1");
    let old = Some(std::time::UNIX_EPOCH + Duration::from_secs(1));
    app.sessions.get_mut("s1").unwrap().output_mtime = old;

    // 外部把文件改坏,且 mtime 与 session 记的不一致.
    fs::write(&output_path, "{ not json").unwrap();
    app.last_global_output_check = Instant::now() - Duration::from_secs(6);

    app.check_output_reload_all_sessions();

    assert_eq!(
        app.sessions.get("s1").unwrap().output_mtime,
        old,
        "读失败不能记账,否则这次外部变更永远不再重试"
    );
}
