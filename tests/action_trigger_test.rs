//! Round 8 触发点收敛:`SchemaSession::trigger_action` 的集成测试。
//!
//! 验证三条路径(保存 / 按钮 / 分组内按钮)确实走同一条执行链,并且新 DSL 的
//! `[actions.<name>]` 与旧写法 `[post_save]` / `[[configs.actions]]` 行为一致。

use std::fs;
use std::path::Path;
use std::time::Duration;

use configen::app::{SchemaSession, TriggerSource};
use configen::i18n::Lang;
use configen::schema::ManifestEntry;
use configen::schema::action::{ActionContext, ActionSpec};
use tempfile::tempdir;

/// 等启动期那次后台写盘落地。
///
/// `from_manifest_entry` 在 Auto 模式下会立刻 `flush_if_dirty()` 起一个后台写盘。
/// 它的状态快照是**构造时**的,且在另一个线程里 rename —— 若前台 `do_write` 先落地、
/// 后台那次后落地,磁盘会被旧快照覆盖回去。这是 `spawn_write` / `do_write` 之间
/// 既有的写序问题(与本次 action 统一无关),这里先把启动写盘等干净,
/// 让测试只验证「按钮点击前会先落盘最新值」这一条契约。
fn settle_startup_write(session: &mut SchemaSession) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while session.write_in_progress && std::time::Instant::now() < deadline {
        session.poll_write_results();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!session.write_in_progress, "启动期后台写盘未在 5s 内落地");
}

/// 写一个 `.toml` schema 并建 session(DSL 只在 TOML 下测)。
///
/// 结束前把**启动期那次写盘**消化干净:它同样是一次真实的 save 触发,会跑一遍
/// save action。测试想验证的是"我手动触发的那一次",所以先把它的痕迹排空
/// (启动期确实会触发 save action 这件事由 `startup_write_fires_save_actions` 单测锁定)。
///
/// `settle_startup_write` 只保证**写盘落地**,不保证 save action 跑完 ——
/// `poll_write_results` 先翻 `write_in_progress`,之后才 spawn save action。
/// 若在这里直接返回,启动期那次 action 仍在后台跑,会与测试自己触发的那一次
/// 并发写同一个输出文件:`recv` 拿到先完成那次的 summary 后立刻读文件,而另一
/// 次刚执行完 shell 的 `>` 截断、尚未写入 → 读到空内容。约 10~17% 概率复现。
/// 因此必须显式等到 `post_save_in_flight` 归位。
fn build_session(schema_toml: &str, dir: &Path) -> SchemaSession {
    let schema_path = dir.join("schema.toml");
    fs::write(&schema_path, schema_toml).unwrap();
    let entry = ManifestEntry {
        id: "test".into(),
        name: "test".into(),
        path: schema_path,
    };
    let (mut session, _warn) = SchemaSession::from_manifest_entry(&entry, None, Lang::Zh);
    settle_startup_write(&mut session);
    // 每条 save action 完成时送一条 summary;`post_save_in_flight` 只有收到
    // summary 才会被拉回 false(生产中由 `drain_post_save_summaries` 做)。
    while session.post_save_in_flight > 0 {
        session
            .post_save_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("启动期 save action 未在 10s 内完成");
        session.post_save_in_flight = 0;
    }
    // 收尾 drain:消掉等待期间可能多送来的 summary(一条 action 一个 shell 命令)。
    while session.post_save_rx.try_recv().is_ok() {}
    session
}

/// 不排空启动期痕迹 —— 给"启动写盘确实触发了 save action"这类测试用。
fn build_session_raw(schema_toml: &str, dir: &Path) -> SchemaSession {
    let schema_path = dir.join("schema.toml");
    fs::write(&schema_path, schema_toml).unwrap();
    let entry = ManifestEntry {
        id: "test".into(),
        name: "test".into(),
        path: schema_path,
    };
    let (mut session, _warn) = SchemaSession::from_manifest_entry(&entry, None, Lang::Zh);
    settle_startup_write(&mut session);
    session
}

fn recv(session: &SchemaSession) -> configen::io::PostSaveSummary {
    session
        .post_save_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("后台未送回 summary")
}

/// 带 output 段的最小 TOML 骨架。
fn schema_with_output(out: &Path, body: &str) -> String {
    format!("[output]\npath = \"{}\"\n\n{body}", out.display())
}

// =============================================================================
// Save 触发
// =============================================================================

#[test]
fn startup_write_fires_save_actions() {
    // 启动期那次 flush 是一次真实写盘,同样会触发 save action。
    // 这条顺带证明 trigger_action(Save) 确实接在 poll_write_results 上,
    // 而不是只在我手动调时才生效。
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let marker = dir.path().join("startup.txt");
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[actions.sync]
trigger = "save"

[[actions.sync.commands]]
command = "touch '{}'"
shell = true
"##,
            marker.display()
        ),
    );
    let session = build_session_raw(&session_toml, dir.path());

    let summary = recv(&session);
    assert_eq!(summary.origin, "action:sync");
    assert_eq!(summary.failed, 0, "{summary:?}");
    assert!(marker.exists(), "启动写盘应触发 save action");
}

#[test]
fn save_trigger_runs_dsl_action() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let marker = dir.path().join("ran.txt");
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[actions.sync]
trigger = "save"

[[actions.sync.commands]]
command = "touch '{}'"
shell = true
"##,
            marker.display()
        ),
    );
    let mut session = build_session(&session_toml, dir.path());
    assert!(session.post_save_in_flight == 0);

    let n = session
        .trigger_action(TriggerSource::Save { output_path: &out })
        .expect("Save 触发不应出错");
    assert_eq!(n, 1, "应提交 1 条 action");
    assert!(session.post_save_in_flight > 0);

    let summary = recv(&session);
    assert_eq!(summary.failed, 0, "{summary:?}");
    assert_eq!(summary.origin, "action:sync");
    assert!(marker.exists(), "命令应真的跑过");
}

#[test]
fn save_trigger_runs_legacy_post_save_with_historical_origin() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let marker = dir.path().join("legacy.txt");
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[post_save]
enabled = true

[[post_save.commands]]
command = "touch '{}'"
shell = true
"##,
            marker.display()
        ),
    );
    let mut session = build_session(&session_toml, dir.path());

    assert_eq!(
        session
            .trigger_action(TriggerSource::Save { output_path: &out })
            .unwrap(),
        1
    );
    let summary = recv(&session);
    assert_eq!(summary.failed, 0);
    assert_eq!(summary.origin, "post_save", "老标签必须逐字保留");
    assert!(summary.action_label.is_none(), "post_save 不弹\"已完成\"");
    assert!(marker.exists());
}

#[test]
fn save_trigger_with_nothing_configured_is_a_noop() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let session_toml = schema_with_output(&out, "");
    let mut session = build_session(&session_toml, dir.path());

    assert_eq!(
        session
            .trigger_action(TriggerSource::Save { output_path: &out })
            .unwrap(),
        0
    );
    assert!(
        session.post_save_in_flight == 0,
        "没东西可跑时不该置 pending(否则 blocking 会锁死)"
    );
}

#[test]
fn save_trigger_skips_action_whose_when_is_unsatisfied() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let marker = dir.path().join("should_not_exist");
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[actions.gated]
trigger = "save"
when = {{ env_set = "ROUND8_DEFINITELY_UNSET_VARIABLE" }}

[[actions.gated.commands]]
command = "touch '{}'"
shell = true
"##,
            marker.display()
        ),
    );
    let mut session = build_session(&session_toml, dir.path());

    assert_eq!(
        session
            .trigger_action(TriggerSource::Save { output_path: &out })
            .unwrap(),
        0,
        "when 不满足 → 不提交"
    );
    assert!(session.post_save_in_flight == 0);
    assert!(!marker.exists());
}

#[test]
fn save_trigger_skips_only_the_unsatisfied_command() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let ran = dir.path().join("ran");
    let skipped = dir.path().join("skipped");
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[actions.mixed]
trigger = "save"

[[actions.mixed.commands]]
command = "touch '{ran}'"
shell = true

[[actions.mixed.commands]]
command = "touch '{skipped}'"
shell = true
when = {{ env_set = "ROUND8_DEFINITELY_UNSET_VARIABLE" }}
"##,
            ran = ran.display(),
            skipped = skipped.display()
        ),
    );
    let mut session = build_session(&session_toml, dir.path());

    assert_eq!(
        session
            .trigger_action(TriggerSource::Save { output_path: &out })
            .unwrap(),
        1
    );
    let summary = recv(&session);
    assert_eq!(summary.failed, 0);
    assert_eq!(summary.total, 1, "被 when 跳过的命令不进 total");
    assert!(ran.exists());
    assert!(!skipped.exists());
}

#[test]
fn save_trigger_substitutes_placeholders_in_dsl_action() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let captured = dir.path().join("captured.txt");
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[actions.sync]
trigger = "save"
cwd = "${{output_dir}}"

[[actions.sync.commands]]
command = "printf '%s' \"$PWD/${{output_file}}\" > '{captured}'"
shell = true
"##,
            captured = captured.display()
        ),
    );
    let mut session = build_session(&session_toml, dir.path());

    assert_eq!(
        session
            .trigger_action(TriggerSource::Save { output_path: &out })
            .unwrap(),
        1
    );
    let summary = recv(&session);
    assert_eq!(summary.failed, 0, "{summary:?}");
    let got = fs::read_to_string(&captured).unwrap();
    let want_dir = dir.path().canonicalize().unwrap();
    assert!(
        got.ends_with("/out.json"),
        "占位符应被替换:cwd=${{output_dir}} + ${{output_file}} → 实际 {got}"
    );
    assert!(
        got.starts_with(&*want_dir.to_string_lossy()),
        "占位符 output_dir 应解析到输出目录;实际 {got} 期望前缀 {want_dir:?}"
    );
}

// =============================================================================
// Load 触发
// =============================================================================

#[test]
fn startup_load_fires_load_trigger_actions() {
    // `trigger = "load"` 在 schema 就位后跑一次。
    // 这条 schema 只有 load action、没有 save action,所以启动期那次写盘不会产生
    // summary —— 收到的必定来自 load 触发。
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let marker = dir.path().join("onload.txt");
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[actions.onload]
trigger = "load"

[[actions.onload.commands]]
command = "touch '{}'"
shell = true
"##,
            marker.display()
        ),
    );
    let session = build_session_raw(&session_toml, dir.path());

    let summary = recv(&session);
    assert_eq!(summary.origin, "action:onload");
    assert_eq!(summary.failed, 0, "{summary:?}");
    assert!(marker.exists(), "schema 加载后应触发 load action");
}

#[test]
fn schema_reload_fires_load_trigger_actions() {
    // 运行时重载同样要跑 `trigger = "load"`:只接启动那一路的话,用户改完
    // schema 文件触发重载后,初始化动作不会重新执行。
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let marker = dir.path().join("reloaded.txt");
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[actions.onload]
trigger = "load"

[[actions.onload.commands]]
command = "touch '{}'"
shell = true
"##,
            marker.display()
        ),
    );
    let (schema, warnings) =
        configen::schema::parse_schema_with_warnings(&session_toml, Some(Path::new("t.toml")));
    assert!(warnings.is_empty(), "不该回退默认 schema:{warnings:?}");

    let mut app = configen::app::ConfigApp::new_for_test();
    let id = app.sessions.keys().next().expect("默认 session").clone();
    let (tx, rx) = std::sync::mpsc::channel();
    app.schema_reload_rxs.insert(id.clone(), rx);
    tx.send(configen::app::SchemaReloadResult {
        id: id.clone(),
        path: dir.path().join("schema.toml"),
        parsed_mtime: None,
        outcome: Ok(schema),
        // 这条测的是 `trigger = "load"` 在重载后重跑,与 lint 无关;
        // 直接注入的结果没有经过真线程,所以给不出报告(见
        // `tests/schema_lint_surface_test.rs` 里那条走真线程的).
        lint: None,
    })
    .expect("投递重载结果");

    app.poll_schema_reload_results();

    let session = app.sessions.get(&id).expect("session 仍在");
    let summary = recv(session);
    assert_eq!(summary.origin, "action:onload");
    assert_eq!(summary.failed, 0, "{summary:?}");
    assert!(marker.exists(), "schema 重载后应触发 load action");
}

// =============================================================================
// blocking 遮罩
// =============================================================================

/// 建一个只带我们这份 schema 的 app(替换 `new_for_test` 默认注入的 legacy session)。
fn app_with_schema(schema_toml: &str) -> configen::app::ConfigApp {
    let (schema, warnings) =
        configen::schema::parse_schema_with_warnings(schema_toml, Some(Path::new("t.toml")));
    assert!(warnings.is_empty(), "不该回退默认 schema:{warnings:?}");
    let mut app = configen::app::ConfigApp::new_for_test();
    let session = app.sessions.values_mut().next().expect("默认 session");
    session.schema = schema;
    // 模拟「一条 blocking save 计划在飞」:两个计数都要置位,
    // 遮罩只认 blocking_save_in_flight.
    session.post_save_in_flight = 1;
    session.blocking_save_in_flight = 1;
    app
}

#[test]
fn blocking_overlay_honors_legacy_post_save_blocking() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let app = app_with_schema(&schema_with_output(
        &out,
        r##"
[post_save]
enabled = true
blocking = true
blocking_text = "旧写法阻塞中"
blocking_background = "#112233"

[[post_save.commands]]
command = "echo"
"##,
    ));
    let overlay = app.blocking_overlay().expect("旧写法 blocking 应生效");
    assert_eq!(overlay.text, "旧写法阻塞中");
    assert_eq!(overlay.background, configen::schema::parse_color("#112233"));
    assert!(app.post_save_blocking_active());
}

#[test]
fn a_click_action_in_flight_does_not_show_the_blocking_overlay() {
    // schema 里有一个 blocking save 钩子,但当前在飞的是字段按钮的普通 click
    // action —— 它不该把整个界面锁住(旧实现只看 post_save_in_flight).
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let mut app = app_with_schema(&schema_with_output(
        &out,
        r##"
[actions.slow_sync]
trigger = "save"

[actions.slow_sync.blocking]
text = "保存钩子执行中"

[[actions.slow_sync.commands]]
command = "echo"

[actions.upload]
trigger = "click"
label = "上传"

[[actions.upload.commands]]
command = "echo"
"##,
    ));
    {
        let s = app.sessions.values_mut().next().expect("session");
        // clicking 的 action 在飞:总计数 1,但没有 blocking save 在飞.
        s.post_save_in_flight = 1;
        s.blocking_save_in_flight = 0;
    }

    assert!(
        app.blocking_overlay().is_none(),
        "普通 click action 不该触发保存钩子的阻塞遮罩"
    );
    assert!(!app.post_save_blocking_active());
}

#[test]
fn blocking_overlay_honors_new_dsl_blocking() {
    // 统一注册表之后,新写法配 [actions.x.blocking] 同样能锁界面 ——
    // 旧实现只读 schema.post_save,这条会静默失效。
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let app = app_with_schema(&schema_with_output(
        &out,
        r##"
[actions.slow_sync]
trigger = "save"

[actions.slow_sync.blocking]
text = "新写法阻塞中"
size = 20.0

[[actions.slow_sync.commands]]
command = "echo"
"##,
    ));
    let overlay = app.blocking_overlay().expect("新写法 blocking 应生效");
    assert_eq!(overlay.text, "新写法阻塞中");
    assert_eq!(overlay.size, Some(20.0));
    assert!(overlay.background.is_none(), "没写背景色 → 透明");
}

#[test]
fn blocking_overlay_defaults_text_and_yields_to_pending_flag() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let mut app = app_with_schema(&schema_with_output(
        &out,
        r##"
[post_save]
enabled = true
blocking = true

[[post_save.commands]]
command = "echo"
"##,
    ));
    assert_eq!(
        app.blocking_overlay().unwrap().text,
        "正在执行保存后命令…",
        "没写 blocking_text → 默认文案"
    );

    // 没有在飞任务 → 不阻塞
    for s in app.sessions.values_mut() {
        s.post_save_in_flight = 0;
        s.blocking_save_in_flight = 0;
    }
    assert!(app.blocking_overlay().is_none());
    assert!(!app.post_save_blocking_active());
}

#[test]
fn blocking_overlay_absent_when_no_action_blocks() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let app = app_with_schema(&schema_with_output(
        &out,
        r##"
[actions.quiet]
trigger = "save"

[[actions.quiet.commands]]
command = "echo"
"##,
    ));
    assert!(
        app.blocking_overlay().is_none(),
        "没有 blocking 声明的 action 不该锁界面"
    );
    assert!(!app.post_save_blocking_active());
}

// =============================================================================
// Click 触发
// =============================================================================

#[test]
fn click_trigger_runs_new_dsl_action_through_lowered_button() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let marker = dir.path().join("clicked.txt");
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[[configs]]
key = "enabled"
label = "Enabled"
type = "boolean"
default = true

[actions.ping]
trigger = "click"
item = "enabled"
label = "Ping"
success_text = "Pong"

[[actions.ping.commands]]
command = "touch '{}'"
shell = true
"##,
            marker.display()
        ),
    );
    let mut session = build_session(&session_toml, dir.path());

    // 降级产物:字段上真的多了按钮
    let item = session.schema.all_items()[0];
    assert_eq!(item.actions.as_ref().map(Vec::len), Some(1));
    assert_eq!(item.actions.as_ref().unwrap()[0].label, "Ping");

    session
        .run_action("enabled", 0, Lang::Zh)
        .expect("按钮应能跑");
    let pending = session.pending_toast.as_ref().expect("pending toast");
    assert_eq!(pending.text, "正在执行: Ping");
    assert!(session.post_save_in_flight > 0);

    let summary = recv(&session);
    assert_eq!(summary.failed, 0, "{summary:?}");
    assert_eq!(summary.origin, "action:enabled.Ping");
    assert_eq!(summary.action_label.as_deref(), Some("Ping"));
    assert_eq!(summary.success_text.as_deref(), Some("Pong"));
    assert!(marker.exists());
}

#[test]
fn click_trigger_works_for_button_inside_group_items() {
    // 回归:历史上 run_action 用 schema.configs 直查,groups[].items 里的按钮
    // 点了会报"未找到 item"。统一入口改走 all_items() 后必须能跑。
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let marker = dir.path().join("group_clicked.txt");
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[[groups]]
key = "adv"
label = "Advanced"

[[groups.items]]
key = "inner"
label = "Inner"
type = "boolean"
default = true

[actions.group_ping]
trigger = "click"
item = "inner"
label = "GroupPing"

[[actions.group_ping.commands]]
command = "touch '{}'"
shell = true
"##,
            marker.display()
        ),
    );
    let mut session = build_session(&session_toml, dir.path());

    let inner = &session.schema.groups.as_ref().unwrap()[0].items[0];
    assert_eq!(
        inner.actions.as_ref().map(Vec::len),
        Some(1),
        "group 内字段的按钮应被降级出来"
    );

    session
        .run_action("inner", 0, Lang::Zh)
        .expect("group.items 里的按钮必须能跑(历史 bug)");
    let summary = recv(&session);
    assert_eq!(summary.failed, 0, "{summary:?}");
    assert_eq!(summary.origin, "action:inner.GroupPing");
    assert!(marker.exists());
}

#[test]
fn click_trigger_runs_legacy_item_action() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let marker = dir.path().join("legacy_clicked.txt");
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[[configs]]
key = "k"
label = "K"
type = "boolean"
default = true

[[configs.actions]]
label = "old"

[[configs.actions.commands]]
command = "touch '{}'"
shell = true
"##,
            marker.display()
        ),
    );
    let mut session = build_session(&session_toml, dir.path());

    session
        .run_action("k", 0, Lang::Zh)
        .expect("旧写法按钮必须继续可用");
    let summary = recv(&session);
    assert_eq!(summary.failed, 0, "{summary:?}");
    assert_eq!(summary.origin, "action:k.old");
    assert!(marker.exists());
}

#[test]
fn click_trigger_with_unknown_item_reports_error() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let session_toml = schema_with_output(
        &out,
        r##"
[[configs]]
key = "k"
label = "K"
type = "boolean"
default = true
"##,
    );
    let mut session = build_session(&session_toml, dir.path());
    let err = session.run_action("nope", 0, Lang::Zh).unwrap_err();
    assert!(err.contains("未找到 item"), "实际:{err}");
}

#[test]
fn click_trigger_with_out_of_range_index_reports_error() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let session_toml = schema_with_output(
        &out,
        r##"
[[configs]]
key = "k"
label = "K"
type = "boolean"
default = true

[[configs.actions]]
label = "only"

[[configs.actions.commands]]
command = "echo"
"##,
    );
    let mut session = build_session(&session_toml, dir.path());
    let err = session.run_action("k", 5, Lang::Zh).unwrap_err();
    assert!(err.contains("未找到 action"), "实际:{err}");
}

#[test]
fn click_trigger_with_unsatisfied_when_shows_reason_and_submits_nothing() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let session_toml = schema_with_output(
        &out,
        r##"
[[configs]]
key = "k"
label = "K"
type = "boolean"
default = true

[actions.gated]
trigger = "click"
item = "k"
label = "Gated"
when = { env_set = "ROUND8_DEFINITELY_UNSET_VARIABLE" }

[[actions.gated.commands]]
command = "echo"
"##,
    );
    let mut session = build_session(&session_toml, dir.path());

    session
        .run_action("k", 0, Lang::Zh)
        .expect("点击本身不该报错");
    assert!(session.post_save_in_flight == 0, "没提交就不该置 pending");
    let toast = session.pending_toast.as_ref().expect("应给出可见反馈");
    assert!(
        toast.text.contains("条件不满足"),
        "应说明为什么没跑,实际:{}",
        toast.text
    );
}

#[test]
fn click_trigger_writes_dirty_state_before_running() {
    // 历史行为:按钮触发前先落盘,命令看到的是最新配置。
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let captured = dir.path().join("value.txt");
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[[configs]]
key = "name"
label = "Name"
type = "string"
default = "initial"

[actions.snapshot]
trigger = "click"
item = "name"
label = "Snapshot"

[[actions.snapshot.commands]]
command = "cp '${{output_path}}' '{captured}'"
shell = true
"##,
            captured = captured.display()
        ),
    );
    let mut session = build_session(&session_toml, dir.path());
    session.state.set("name", serde_json::json!("edited"));
    session.mark_dirty();

    session.run_action("name", 0, Lang::Zh).expect("按钮应能跑");
    let summary = recv(&session);
    assert_eq!(summary.failed, 0, "{summary:?}");

    let written = fs::read_to_string(&captured).unwrap();
    assert!(
        written.contains("edited"),
        "按钮触发前应先落盘最新值,实际内容:{written}"
    );
    assert!(out.exists());
}

#[test]
fn click_trigger_does_not_rebuild_unparsable_output() {
    // 启动读 output 失败后,cron 的显式保存权限不能被按钮点击借走:
    // 否则用户点一个普通 action 就会把坏文件重建成默认值.
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let captured = dir.path().join("value.txt");
    std::fs::write(&out, "=not valid json").unwrap();
    let session_toml = schema_with_output(
        &out,
        &format!(
            r##"
[[configs]]
key = "name"
label = "Name"
type = "string"
default = "initial"

[actions.snapshot]
trigger = "click"
item = "name"
label = "Snapshot"

[[actions.snapshot.commands]]
command = "cp '${{output_path}}' '{captured}'"
shell = true
"##,
            captured = captured.display()
        ),
    );
    let mut session = build_session(&session_toml, dir.path());
    assert!(
        session.startup_read_error.is_some(),
        "前置:启动读取必须失败"
    );
    session.state.set("name", serde_json::json!("edited"));
    session.mark_dirty();

    let err = session
        .run_action("name", 0, Lang::Zh)
        .expect_err("坏 output 不应被按钮点击重建");
    assert!(err.contains("写入"), "{err}");
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        "=not valid json",
        "坏 output 必须原样保留"
    );
    assert!(!captured.exists(), "写盘失败后 action 不应运行");
}

#[test]
fn action_cwd_expands_tilde_like_doctor() {
    let spec: ActionSpec = toml::from_str(r#"cwd = "~/configen-test""#).unwrap();
    let expected = dirs::home_dir().expect("home").join("configen-test");
    assert_eq!(spec.resolve_cwd(&ActionContext::default()), Some(expected));
}
