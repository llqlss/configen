//! `form` 模式的 headless 测试:不真开窗口,直接走 app 的提交路径.
//!
//! 真实窗口 + 退出码的验收在手工 / `background-gui-acceptance` 那条线;
//! 这里覆盖的是最容易回归的三件事:有 output 写盘、无 output 不写盘、没改动也能提交.

use configen::app::ConfigApp;
use configen::cli::StartupOptions;
use configen::schema::SaveMode;
use tempfile::tempdir;

fn schema_with_output(output: Option<&std::path::Path>) -> String {
    let output = output
        .map(|p| {
            format!(
                r#","output":{{"path":"{}","save_mode":"auto"}}"#,
                p.display()
            )
        })
        .unwrap_or_default();
    format!(
        r#"{{"configs":[{{"key":"name","label":"Name","type":"string","default":"hello"}},{{"key":"count","label":"Count","type":"integer","default":3}}]{output}}}"#
    )
}

fn app_for(schema_text: &str, form_json: bool) -> (tempfile::TempDir, ConfigApp) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("schema.json");
    std::fs::write(&path, schema_text).unwrap();
    let app = ConfigApp::new_with(StartupOptions {
        schema: Some(path),
        form: true,
        json: form_json,
        quiet: true,
        ..Default::default()
    });
    (dir, app)
}

fn slot_body(app: &ConfigApp) -> Option<String> {
    app.form_result_slot()?.lock().unwrap().clone()
}

#[test]
fn form_forces_manual_even_when_schema_says_auto() {
    let dir = tempdir().unwrap();
    let (_schema_dir, app) = app_for(
        &schema_with_output(Some(&dir.path().join("out.json"))),
        false,
    );
    let session = app.sessions.values().next().expect("应有一个 session");
    assert_eq!(session.save_mode(), SaveMode::Manual);
    assert!(app.is_manual_mode());
}

#[test]
fn submit_with_output_writes_the_file_and_emits_it() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let (dir2, mut app) = app_for(&schema_with_output(Some(&out)), false);

    // 没改动也能提交.
    app.apply_now();

    assert!(app.form_submitted, "提交后应进入等待关窗状态");
    let body = slot_body(&app).expect("slot 应有内容");
    let on_disk = std::fs::read_to_string(&out).expect("有 output 时应写盘");
    assert_eq!(body, on_disk, "stdout 必须与落盘内容逐字节一致");
    assert!(body.contains("\"name\": \"hello\""), "{body}");
    drop((dir, dir2));
}

#[test]
fn submit_without_output_does_not_write_anything() {
    let (dir, mut app) = app_for(&schema_with_output(None), false);

    app.apply_now();

    let body = slot_body(&app).expect("无 output 也要输出");
    assert!(body.contains("\"count\": 3"), "{body}");
    let written: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name() != "schema.json")
        .collect();
    assert!(written.is_empty(), "无 output 时不该写任何文件");
}

#[test]
fn cancel_leaves_the_slot_empty() {
    let (_dir, app) = app_for(&schema_with_output(None), false);
    assert!(slot_body(&app).is_none(), "没提交时应为空");
    assert!(!app.form_submitted);
}

#[test]
fn form_json_is_emitted_for_a_toml_output_schema() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.toml");
    let schema = format!(
        r#"{{"configs":[{{"key":"name","label":"Name","type":"string","default":"hi"}}],"output":{{"path":"{}","format":"toml"}}}}"#,
        out.display()
    );
    let (_dir2, mut app) = app_for(&schema, true);

    app.apply_now();

    let body = slot_body(&app).expect("应有输出");
    assert!(body.trim_start().starts_with('{'), "应强制 JSON:{body}");
    assert!(
        std::fs::read_to_string(&out).unwrap().contains("name = "),
        "写盘仍按 output.format"
    );
}

#[test]
fn form_result_maps_slot_to_exit_code() {
    use std::sync::{Arc, Mutex};
    let filled = Arc::new(Mutex::new(Some("body".to_string())));
    assert_eq!(
        configen::cli::form_result(&filled),
        (Some("body".to_string()), 0)
    );
    let empty = Arc::new(Mutex::new(None));
    assert_eq!(configen::cli::form_result(&empty), (None, 1));
}

/// egui 官方验收套件:Harness 跑真实帧循环,不开窗口.
#[test]
fn harness_submits_then_becomes_ready_to_close() {
    use egui_kittest::Harness;

    let (_dir, app) = app_for(&schema_with_output(None), false);
    let mut harness = Harness::builder()
        .with_size([600.0, 400.0])
        .build_eframe(|_cc| app);

    harness.step();
    assert!(!harness.state().form_ready_to_close(), "还没提交");

    harness.state_mut().apply_now();
    harness.step();

    assert!(harness.state().form_submitted);
    assert!(slot_body(harness.state()).is_some());
    assert!(
        harness.state().form_ready_to_close(),
        "无 save action 时提交后应立即满足关窗条件"
    );
}

#[test]
fn pending_save_action_blocks_close() {
    let (_dir, mut app) = app_for(&schema_with_output(None), false);
    app.apply_now();
    assert!(app.form_ready_to_close());

    app.sessions
        .values_mut()
        .next()
        .expect("应有一个 session")
        .post_save_task_pending = true;
    assert!(!app.form_ready_to_close(), "action 在飞时不能关窗");
}
