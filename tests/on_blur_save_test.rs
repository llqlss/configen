//! `save_mode = "on_blur"`:文本输入框失焦时写盘.
//!
//! 两条规则:
//! - 同一个输入框里连续打字不写盘;焦点离开(换字段 / 点按钮 / 窗口失活)立刻写.
//! - 带 blocking 的 save action 在文本焦点期间攒住,离开后合并执行一次 ——
//!   遮罩的 `ui.disable()` 会清掉用户刚要去的那个输入框的焦点.

use configen::app::ConfigApp;
use configen::app::test_frame::RunUiHeadless;
use configen::cli::StartupOptions;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn probe_id() -> egui::Id {
    egui::Id::unique("on_blur_probe")
}

/// 写一份 on_blur schema.`save_action` 是追加在 `output` 后面的顶层 TOML 片段.
fn write_schema(dir: &Path, save_action: &str) -> (PathBuf, PathBuf) {
    let output = dir.join("out.json");
    let schema_path = dir.join("schema.json");
    std::fs::write(
        &schema_path,
        format!(
            r#"{{"configs":[
                 {{"key":"a","label":"A","type":"string","default":""}},
                 {{"key":"b","label":"B","type":"string","default":""}}
               ],
               "output":{{"path":"{}","save_mode":"on_blur"}}{save_action}}}"#,
            output.display()
        ),
    )
    .unwrap();
    (schema_path, output)
}

const BLOCKING_SAVE: &str = r#","actions":{"sync":{
    "trigger":"save",
    "blocking":{"text":"syncing"},
    "commands":[{"command":"echo"}]}}"#;

const PLAIN_SAVE: &str = r#","actions":{"log":{
    "trigger":"save",
    "commands":[{"command":"echo"}]}}"#;

fn app_for(dir: &Path, save_action: &str) -> (ConfigApp, PathBuf) {
    let (schema_path, output) = write_schema(dir, save_action);
    let mut app = ConfigApp::new_with(StartupOptions {
        schema: Some(schema_path),
        output: Some(output.clone()),
        ..Default::default()
    });
    // 启动期首次写盘不属于本测试:等它落地再清掉现场.
    wait_until_idle(&mut app);
    let _ = std::fs::remove_file(&output);
    (app, output)
}

fn wait_until_idle(app: &mut ConfigApp) {
    for _ in 0..300 {
        for s in app.sessions.values_mut() {
            let _ = s.poll_write_results();
            // 启动写盘 / 手动写盘都会派发 save action;排空 summary 才能看到干净的 pending.
            while s.post_save_rx.try_recv().is_ok() {}
            s.post_save_in_flight = 0;
        }
        if !app.sessions.values().any(|s| s.write_in_progress) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("后台任务没有在 3 秒内结束");
}

/// 让一个 TextEdit 拿到焦点,并让 app 记录这个焦点.
fn focus_text_edit(app: &mut ConfigApp, ctx: &egui::Context) {
    let mut scratch = String::new();
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        ui.add(egui::TextEdit::singleline(&mut scratch).id(probe_id()))
            .request_focus();
    });
    app.sync_text_focus(ctx);
    assert_eq!(cted(ctx), Some(probe_id()), "前置:TextEdit 应持有焦点");
}

fn cted(ctx: &egui::Context) -> Option<egui::Id> {
    ctx.memory(|m| m.focused())
}

fn mark_dirty_past_debounce(app: &mut ConfigApp) {
    for s in app.sessions.values_mut() {
        s.dirty = true;
        s.last_write = Instant::now() - Duration::from_secs(60);
    }
}

fn session(app: &ConfigApp) -> &configen::app::SchemaSession {
    app.sessions.values().next().unwrap()
}

#[test]
fn on_blur_parses_as_a_save_mode() {
    let schema = configen::schema::parse_schema(
        r#"{"output":{"path":"x.json","save_mode":"on_blur"},"configs":[]}"#,
    );
    assert_eq!(
        schema.output.unwrap().save_mode,
        configen::schema::SaveMode::OnBlur
    );
}

#[test]
fn typing_does_not_write_until_focus_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, out) = app_for(dir.path(), "");
    let ctx = egui::Context::default();

    focus_text_edit(&mut app, &ctx);
    mark_dirty_past_debounce(&mut app);

    app.flush_if_dirty(&ctx);
    assert!(
        !out.exists(),
        "同一个输入框里连续打字期间不该写盘 —— 这正是 on_blur 的定义"
    );

    // 焦点离开(点空白 / 换到别的非输入控件).
    ctx.memory_mut(|m| m.surrender_focus(probe_id()));
    app.sync_text_focus(&ctx);
    app.flush_if_dirty(&ctx);
    wait_until_idle(&mut app);
    assert!(out.exists(), "失焦后必须立刻补写,而不是等 debounce");
}

#[test]
fn switching_between_two_text_fields_counts_as_leaving() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, out) = app_for(dir.path(), "");
    let ctx = egui::Context::default();

    focus_text_edit(&mut app, &ctx);
    mark_dirty_past_debounce(&mut app);
    app.flush_if_dirty(&ctx);
    assert!(!out.exists());

    // A → B:焦点换了 id,仍然在文本输入里,但 A 的编辑已经结束.
    let other = egui::Id::unique("on_blur_probe_b");
    let mut scratch = String::new();
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        ui.add(egui::TextEdit::singleline(&mut scratch).id(other))
            .request_focus();
    });
    app.sync_text_focus(&ctx);
    assert_eq!(cted(&ctx), Some(other));
    app.flush_if_dirty(&ctx);
    wait_until_idle(&mut app);
    assert!(out.exists(), "从字段 A 换到 B 时,A 的改动应当落盘");
}

#[test]
fn without_text_focus_writes_on_debounce() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, out) = app_for(dir.path(), "");
    let ctx = egui::Context::default();

    // 没有输入框:勾选框 / 下拉框这类改动.
    mark_dirty_past_debounce(&mut app);
    app.sync_text_focus(&ctx);
    app.flush_if_dirty(&ctx);
    wait_until_idle(&mut app);
    assert!(
        out.exists(),
        "没有文本焦点时,on_blur 与 auto 一样按 debounce 落盘"
    );
}

#[test]
fn blocking_save_action_waits_until_focus_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _out) = app_for(dir.path(), BLOCKING_SAVE);
    let ctx = egui::Context::default();

    focus_text_edit(&mut app, &ctx);
    assert!(session(&app).defer_blocking_save);

    // 直接同步写盘:保存成功后派发 save action.
    let lang = app.lang;
    let s = app.sessions.values_mut().next().unwrap();
    s.dirty = true;
    s.do_write(lang);

    let s = session(&app);
    assert!(
        s.pending_blocking_save,
        "blocking 钩子应攒住,而不是在用户刚从 A 点到 B 时弹遮罩抢焦点"
    );
    assert!(
        s.post_save_in_flight == 0,
        "攒住期间不应有命令在跑 —— 一跑就会锁界面"
    );

    // 离开输入框 → 合并执行一次.
    ctx.memory_mut(|m| m.surrender_focus(probe_id()));
    app.sync_text_focus(&ctx);
    app.fire_deferred_save_actions(&ctx);
    assert!(!session(&app).pending_blocking_save);
    assert!(
        session(&app).post_save_in_flight > 0,
        "离开输入框后攒住的 blocking 钩子应当执行"
    );
}

#[test]
fn plain_save_action_runs_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _out) = app_for(dir.path(), PLAIN_SAVE);
    let ctx = egui::Context::default();

    focus_text_edit(&mut app, &ctx);
    assert!(session(&app).defer_blocking_save);

    let lang = app.lang;
    let s = app.sessions.values_mut().next().unwrap();
    s.dirty = true;
    s.do_write(lang);

    let s = session(&app);
    assert!(!s.pending_blocking_save, "不锁界面的钩子没有推迟的必要");
    assert!(
        s.post_save_in_flight > 0,
        "非 blocking 的 save action 照常每次写盘后执行"
    );
}

#[test]
fn pending_blocking_action_is_merged_into_the_next_save() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _out) = app_for(dir.path(), BLOCKING_SAVE);
    let lang = app.lang;

    // 攒一次.
    {
        let s = app.sessions.values_mut().next().unwrap();
        s.defer_blocking_save = true;
        s.dirty = true;
        s.do_write(lang);
        assert!(s.pending_blocking_save);
    }

    // 下一次保存不再推迟:欠下的 hook 跟着这一起跑,并清掉欠账.
    {
        let s = app.sessions.values_mut().next().unwrap();
        s.defer_blocking_save = false;
        s.dirty = true;
        s.do_write(lang);
        assert!(!s.pending_blocking_save, "合并后欠账要清掉");
        assert!(s.post_save_in_flight > 0);
    }
}

#[test]
fn explicit_save_ignores_the_deferral() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _out) = app_for(dir.path(), BLOCKING_SAVE);
    let ctx = egui::Context::default();

    focus_text_edit(&mut app, &ctx);
    let lang = app.lang;
    let s = app.sessions.values_mut().next().unwrap();
    s.dirty = true;
    // Cmd/Ctrl+S 与关窗前补写都走这条.
    s.force_flush_now(lang);

    let s = session(&app);
    assert!(!s.defer_blocking_save, "显式保存要清掉推迟标志");
    assert!(!s.pending_blocking_save);
    assert!(
        s.post_save_in_flight > 0,
        "用户明确要求保存时,blocking 钩子也一起跑"
    );
}
