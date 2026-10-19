//! 打字期间推迟自动保存.
//!
//! 背景:auto 模式每 150ms 写盘,保存成功会派发 `trigger = "save"` 的 action.
//! 若那条 action 带 blocking 子表,写盘后的 `ui.disable()` 会让 egui 清掉 TextEdit
//! 焦点 —— 用户每敲一个字符就被踢出输入框.所以这种 schema 在输入框有焦点时
//! 先不写盘,失焦后的第一帧再写.

use configen::app::ConfigApp;
use configen::app::test_frame::RunUiHeadless;
use configen::cli::StartupOptions;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn probe_id() -> egui::Id {
    egui::Id::new("autosave_defer_probe")
}

/// 写一份 auto 模式 schema;`blocking` 决定保存后是否锁界面.
fn write_schema(dir: &std::path::Path, blocking: bool) -> (PathBuf, PathBuf) {
    let output = dir.join("out.json");
    let schema_path = dir.join("schema.json");
    let post_save = if blocking {
        r#","post_save":{"enabled":true,"blocking":true,"commands":[{"command":"echo"}]}"#
    } else {
        ""
    };
    std::fs::write(
        &schema_path,
        format!(
            r#"{{"configs":[{{"key":"cache_dir","label":"缓存目录","type":"string","default":"/tmp/a"}}],
                 "output":{{"path":"{}"}}{post_save}}}"#,
            output.display()
        ),
    )
    .unwrap();
    (schema_path, output)
}

fn app_for(dir: &std::path::Path, blocking: bool) -> ConfigApp {
    let (schema_path, output) = write_schema(dir, blocking);
    let mut app = ConfigApp::new_with(StartupOptions {
        schema: Some(schema_path),
        output: Some(output),
        ..Default::default()
    });
    // 启动期的首次写盘不属于本测试:等它落地,然后清掉现场.
    for _ in 0..300 {
        for s in app.sessions.values_mut() {
            let _ = s.poll_write_results();
        }
        if !app.sessions.values().any(|s| s.write_in_progress) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = std::fs::remove_file(dir.join("out.json"));
    app
}

/// 让一个 TextEdit 拿到焦点 —— 与用户在字段里打字时的焦点状态一致.
fn focus_a_text_edit(ctx: &egui::Context) {
    let mut scratch = String::new();
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        ui.add(egui::TextEdit::singleline(&mut scratch).id(probe_id()))
            .request_focus();
    });
    assert_eq!(ctx.memory(|m| m.focused()), Some(probe_id()));
}

fn mark_dirty_past_debounce(app: &mut ConfigApp) {
    for s in app.sessions.values_mut() {
        s.dirty = true;
        s.last_write = Instant::now() - Duration::from_secs(60);
    }
}

fn wait_for_write(app: &mut ConfigApp, out: &std::path::Path) {
    for _ in 0..300 {
        for s in app.sessions.values_mut() {
            let _ = s.poll_write_results();
        }
        if out.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("写盘没有在 3 秒内完成");
}

#[test]
fn typing_defers_autosave_when_save_locks_the_ui() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_for(dir.path(), true);
    let ctx = egui::Context::default();

    focus_a_text_edit(&ctx);
    assert!(app.autosave_deferred(&ctx), "前提:该 schema 的保存会锁界面");

    mark_dirty_past_debounce(&mut app);
    app.flush_if_dirty(&ctx);
    assert!(
        !dir.path().join("out.json").exists(),
        "输入框有焦点时不该写盘 —— 写盘后的 blocking 遮罩会把焦点清掉"
    );

    // 失焦 → 下一帧照常落盘.
    ctx.memory_mut(|m| m.surrender_focus(probe_id()));
    assert!(!app.autosave_deferred(&ctx));
    app.flush_if_dirty(&ctx);
    wait_for_write(&mut app, &dir.path().join("out.json"));
    assert!(
        dir.path().join("out.json").exists(),
        "失焦后必须补上这次写盘"
    );
}

#[test]
fn typing_does_not_defer_autosave_without_blocking() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_for(dir.path(), false);
    let ctx = egui::Context::default();

    focus_a_text_edit(&ctx);
    assert!(
        !app.autosave_deferred(&ctx),
        "保存不锁界面的 schema 保持 150ms 实时落盘,不受打字影响"
    );
}

#[test]
fn deferred_dirty_session_does_not_busy_repaint() {
    use configen::app::repaint::single_session_repaint_strategy;

    let dir = tempfile::tempdir().unwrap();
    let mut app = app_for(dir.path(), true);
    {
        let session = app.sessions.values_mut().next().unwrap();
        // 启动期那次写盘 already 触发了 save action,等它不算本测试的信号.
        session.post_save_task_pending = false;
        session.write_in_progress = false;
        session.dirty = true;
        session.last_write = Instant::now() - Duration::from_secs(60);
    }
    let session = app.sessions.values().next().unwrap();

    assert_eq!(
        single_session_repaint_strategy(session, true),
        None,
        "推迟写盘时不能再要求立即唤醒,否则打字期间满帧空转"
    );
    assert_eq!(
        single_session_repaint_strategy(session, false),
        Some(Duration::ZERO),
        "没有推迟时,脏 session 仍然要求立即醒来写盘"
    );
}
