//! 回归:点「从磁盘重载」接受外部修改后,`session.output_mtime` 没跟着同步.
//!
//! 现象:接受之后 5s 兜底轮询还会把**同一次**外部修改当成新变更再处理一遍.
//! 用户刚点完重载就会动手编辑(很自然),`apply_external_overrides` 于是因 dirty
//! 返回 false —— 界面弹出一条假冲突「output 已被外部修改」,状态栏重新挂上
//! 「从磁盘重载」按钮,而磁盘上那份内容用户刚刚才接受过.
//!
//! 修法:与其他所有"接受了磁盘内容"的路径一致(`do_write` / `apply_output_changed` /
//! `sync_output_path_from_schema`),把 `output_mtime` 记成磁盘当前值.

use configen::app::ConfigApp;
use configen::schema::{MANIFEST_VERSION, Manifest, ManifestEntry};
use configen::watcher::WatcherEvent;
use std::path::Path;
use std::time::{Duration, Instant};

fn manifest_with(schema_path: &Path) -> Manifest {
    Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![ManifestEntry {
            id: "s".into(),
            name: "S".into(),
            path: schema_path.to_path_buf(),
        }],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,
        log: None,
        ui: None,
    }
}

fn write_schema(path: &Path, output: &Path) {
    std::fs::write(
        path,
        format!(
            r#"{{"configs":[{{"key":"x","label":"X","type":"boolean","default":true}}],
                 "output":{{"path":"{}","reload_policy":"on_change","save_mode":"manual"}}}}"#,
            output.display()
        ),
    )
    .unwrap();
}

fn app_for(schema_path: &Path) -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = manifest_with(schema_path);
    app.sessions.shift_remove(configen::app::LEGACY_SCHEMA_ID);
    app.ensure_session("s").unwrap();
    app.open_tabs.insert("s".into());
    app.active = Some("s".into());
    app
}

fn edit(app: &mut ConfigApp, value: bool) {
    let s = app.sessions.get_mut("s").unwrap();
    let mut stack = configen::state::UndoStack::new();
    s.state
        .set_with_undo(&mut stack, "x", serde_json::json!(value));
    s.mark_dirty();
}

/// 前置:本地有编辑时外部改动会排队,用户点重载后接受成功.
fn queue_and_accept(app: &mut ConfigApp, out: &Path) {
    edit(app, false);
    app.sessions.get_mut("s").unwrap().last_write = Instant::now() - Duration::from_secs(60);
    // 与上一次写盘的 mtime 拉开距离:文件系统时间戳精度可能只有毫秒级.
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(out, r#"{"x":false}"#).unwrap();
    app.process_watcher_event(&WatcherEvent::OutputChanged(out.to_path_buf()));
    assert!(
        app.pending_external_changes.contains_key("s"),
        "前置:脏 session 遇到外部改动应先排队"
    );
    assert!(
        app.accept_external_output_for("s"),
        "前置:用户点「从磁盘重载」应成功"
    );
}

/// 接受之后,`output_mtime` 必须等于磁盘当前值 —— 这是"已同步"的唯一标记.
#[test]
fn accepting_an_external_output_records_the_disk_mtime() {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    let out = dir.path().join("out.json");
    write_schema(&schema_path, &out);
    std::fs::write(&out, r#"{"x":true}"#).unwrap();
    let mut app = app_for(&schema_path);

    queue_and_accept(&mut app, &out);

    assert_eq!(
        app.sessions.get("s").unwrap().output_mtime,
        configen::io::read_mtime(&out),
        "接受外部修改后必须把 mtime 记成磁盘当前值 — 否则兜底轮询会把它当新变更再处理一遍"
    );
}

/// 后果:接受后立刻编辑,5s 兜底轮询不该把同一次外部修改报成新冲突.
#[test]
fn a_just_accepted_change_is_not_reported_again_as_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    let out = dir.path().join("out.json");
    write_schema(&schema_path, &out);
    std::fs::write(&out, r#"{"x":true}"#).unwrap();
    let mut app = app_for(&schema_path);

    queue_and_accept(&mut app, &out);
    // 用户点完重载就开始改 —— 这是最自然的动作.
    edit(&mut app, true);

    // 把 5s 节流窗口拨到过去,让兜底轮询现在就跑.
    app.last_global_output_check = Instant::now() - Duration::from_secs(60);
    app.check_output_reload_all_sessions();

    assert!(
        !app.pending_external_changes.contains_key("s"),
        "刚接受过的同一次外部修改不该再被兜底轮询当成新冲突"
    );
}
