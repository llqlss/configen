//! toast 优先级:成功 / 失败 / 持久错误三者的覆盖规则.
//!
//! 重绘调度的用例在 `tests/repaint_schedule_test.rs` —— 那边测的是生产代码真正
//! 调用的 `compute_next_repaint`,不是以前那个从不被调用的 9 参数纯函数.

// =============================================================================
// apply_summary_toast 优先级测试
// =============================================================================

use configen::app::ConfigApp;
use configen::io::PostSaveSummary;

/// 成功 toast 不应覆盖未确认的 persistent 错误 toast.
#[test]
fn success_summary_does_not_override_persistent_error_toast() {
    let mut app = ConfigApp::new_for_test();
    configen::app::notifications::show_toast_error(&mut app, "磁盘满了,无法保存");

    let success = PostSaveSummary {
        origin: "action:product_config.upload".into(),
        action_label: Some("上传".into()),
        success_text: Some("已上传".into()),
        success_background: None,
        total: 1,
        failed: 0,
        first_failure: None,
        errors: vec![],
        blocking_save: false,
    };
    configen::app::notifications::apply_summary_toast(&mut app, &success);

    let t = app.toast.as_ref().expect("persistent error toast 必须保留");
    assert!(t.persistent, "成功 toast 不应覆盖 persistent 错误 toast");
    assert!(t.text.contains("磁盘满"), "错误 toast 文本必须保留");
}

/// 失败 toast 应覆盖 success toast(错误优先级更高).
#[test]
fn failure_summary_overrides_success_toast() {
    let mut app = ConfigApp::new_for_test();
    configen::app::notifications::show_toast(
        &mut app,
        "操作成功",
        configen::app::ToastKind::Success,
    );

    let failure = PostSaveSummary {
        origin: "action:product_config.upload".into(),
        action_label: Some("上传".into()),
        success_text: None,
        success_background: None,
        total: 1,
        failed: 1,
        first_failure: Some("命令退出码 1".into()),
        errors: vec![],
        blocking_save: false,
    };
    configen::app::notifications::apply_summary_toast(&mut app, &failure);

    let t = app.toast.as_ref().expect("error toast 应当出现");
    assert!(t.persistent, "失败 toast 必须为 persistent");
    assert!(t.text.contains("action:product_config.upload"));
}

/// 失败 toast 写入错误历史窗口.
#[test]
fn failure_summary_appends_to_post_save_errors() {
    let mut app = ConfigApp::new_for_test();
    assert_eq!(configen::app::notifications::post_save_error_count(&app), 0);

    let failure = PostSaveSummary {
        origin: "post_save".into(),
        action_label: None,
        success_text: None,
        success_background: None,
        total: 2,
        failed: 1,
        first_failure: Some("exit 1".into()),
        errors: vec![configen::io::PostSaveError {
            origin: "post_save".into(),
            command: "false".into(),
            exit_code: Some(1),
            stderr: "boom".into(),
            stdout: String::new(),
            at: std::time::SystemTime::now(),
            log_path: None,
        }],
        blocking_save: false,
    };
    configen::app::notifications::apply_summary_toast(&mut app, &failure);
    assert_eq!(
        configen::app::notifications::post_save_error_count(&app),
        1,
        "失败 toast 必须把 PostSaveError 入错误历史"
    );
}

// ============================================================================
// Default for ConfigApp (#11 改动覆盖率):默认值不应触达真实 fs
// ----------------------------------------------------------------------------
// 测试在 `tests/env_isolated_test.rs` —— 它要改进程级 HOME/CONFIGEN_*/cwd,
// 只能独占一个进程.挪回来会让同文件里其他测试并发读到假 HOME,就得给全仓
// 重新加 `cargo test -- --test-threads=1`.详见那个文件顶部的说明.
// ============================================================================

// -----------------------------------------------------------------------------
// v0.0.15 action 二次确认调度
// -----------------------------------------------------------------------------

#[test]
fn poll_action_confirms_builds_modal_request_without_running_action() {
    use configen::app::ConfigApp;
    use configen::schema::{ItemAction, ShellCommand};

    let mut app = ConfigApp::new_for_test();
    let session = app.sessions.get_mut("legacy").expect("legacy session");
    let item = session.schema.configs.first_mut().expect("default item");
    let item_key = item.key.clone();
    item.actions = Some(vec![ItemAction {
        label: "危险重置".into(),
        size: None,
        color: None,
        background: None,
        timeout_ms: None,
        stop_on_error: false,
        pending_text: None,
        pending_background: None,
        success_text: None,
        success_background: None,
        confirm: true,
        confirm_message: Some("确认重置吗？".into()),
        commands: vec![ShellCommand {
            command: "echo".into(),
            args: vec![],
            shell: false,
            serial: false,
        }],
    }]);

    let ctx = egui::Context::default();
    let id = egui::Id::unique(configen::ui::ACTION_CONFIRM_KEY);
    ctx.memory_mut(|m| m.data.insert_temp(id, vec![(item_key.clone(), 0usize)]));

    assert!(app.toast.is_none());
    app.poll_action_confirms(&ctx);

    assert!(app.toast.is_none(), "弹窗确认前不能执行 action");
    assert_eq!(app.pending_action_confirms.len(), 1);
    let pending = &app.pending_action_confirms[0];
    assert_eq!(pending.item_key, item_key);
    assert_eq!(pending.action_idx, 0);
    assert_eq!(pending.action_label, "危险重置");
    assert_eq!(pending.message, "确认重置吗？");
    assert!(ctx.memory(|m| m.data.get_temp::<Vec<(String, usize)>>(id).is_none()));
}

#[test]
fn poll_action_confirms_uses_default_message_and_drops_stale_request() {
    use configen::app::ConfigApp;
    use configen::schema::{ItemAction, ShellCommand};

    let mut app = ConfigApp::new_for_test();
    let session = app.sessions.get_mut("legacy").expect("legacy session");
    let item = session.schema.configs.first_mut().expect("default item");
    let item_key = item.key.clone();
    item.actions = Some(vec![ItemAction {
        label: "部署".into(),
        size: None,
        color: None,
        background: None,
        timeout_ms: None,
        stop_on_error: false,
        pending_text: None,
        pending_background: None,
        success_text: None,
        success_background: None,
        confirm: true,
        confirm_message: None,
        commands: vec![ShellCommand {
            command: "echo".into(),
            args: vec![],
            shell: false,
            serial: false,
        }],
    }]);

    let ctx = egui::Context::default();
    let id = egui::Id::unique(configen::ui::ACTION_CONFIRM_KEY);
    ctx.memory_mut(|m| {
        m.data.insert_temp(
            id,
            vec![(item_key.clone(), 0usize), ("已删除字段".into(), 0usize)],
        )
    });
    app.poll_action_confirms(&ctx);

    assert_eq!(app.pending_action_confirms.len(), 1, "过期请求应静默丢弃");
    assert_eq!(
        app.pending_action_confirms[0].message,
        "确认要执行: 部署 吗?"
    );
}

/// schema 后台重载在飞的时候必须短轮询 —— 与 `post_save_in_flight` 同一档.
///
/// 重载跑在后台线程里(见 `schema_reload::check_schema_reload_all_sessions`),
/// 结果靠每帧 poll 回收.少了这个信号,下一次醒来只可能是「用户碰了键鼠」
/// 或 5 秒的 mtime 心跳 —— 期间界面停在旧内容上,而状态栏本来要显示的
/// "重载 schema…" spinner 也转不起来(它每帧都要被重画).
#[test]
fn schema_reload_in_flight_triggers_short_poll() {
    use configen::app::SchemaSession;
    use configen::app::repaint::{FAST_POLL_INTERVAL, single_session_repaint_strategy};
    use configen::io::SchemaSource;
    use configen::state::AppState;

    let build = || {
        let schema = configen::schema::default_schema();
        let state = AppState::from_schema(&schema);
        SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state)
    };

    // 对照组:没有在飞的任务时,这个 session 不该拖住重绘(否则应用永远不会 idle).
    let idle = build();
    assert_eq!(
        single_session_repaint_strategy(&idle, false),
        None,
        "空闲 session 不该要求唤醒"
    );

    let mut reloading = build();
    reloading.schema_reload_in_progress = true;
    assert_eq!(
        single_session_repaint_strategy(&reloading, false),
        Some(FAST_POLL_INTERVAL),
        "重载在飞却没要求短轮询:结果要等到下一次输入事件才收得到"
    );
}

/// 写盘在飞时同样只能短轮询,不能给 ZERO.
///
/// `dirty` 要等后台 `WriteResult` 回来才清,而这段时间 `flush_if_dirty` 一律被
/// `write_in_progress` 挡回 —— 此时返回 ZERO(立即重绘)就是纯忙等:每帧醒来,
/// 每帧无事可做,一直持续到写盘完成.
#[test]
fn write_in_flight_triggers_short_poll() {
    use configen::app::SchemaSession;
    use configen::app::repaint::{FAST_POLL_INTERVAL, single_session_repaint_strategy};
    use configen::io::SchemaSource;
    use configen::state::AppState;

    let schema = configen::schema::default_schema();
    let state = AppState::from_schema(&schema);
    let mut writing = SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state);
    // 造「debounce 早过了,但还在写盘」这一态.
    writing.dirty = true;
    writing.write_in_progress = true;

    assert_eq!(
        single_session_repaint_strategy(&writing, false),
        Some(FAST_POLL_INTERVAL),
        "写盘在飞却要求立即重绘:这一帧除了再等一次什么也做不了"
    );
}

/// 写盘**失败**后必须按 debounce 节流重试,不能每帧重来.
///
/// 失败时 `dirty` 不会清(数据还没落盘),`last_write` 若仍停在很久以前,
/// `flush_if_dirty` 每帧都会重新 spawn 一次写盘,而每次失败又会弹一条持久
/// 错误 toast:CPU 满转,toast 每 150ms 重生一次,用户点「关闭」等于没点.
#[test]
fn failed_write_is_throttled_by_debounce() {
    use configen::app::SchemaSession;
    use configen::app::repaint::single_session_repaint_strategy;
    use configen::io::SchemaSource;
    use configen::schema::{OutputFormat, parse_schema_with_warnings};
    use configen::state::AppState;
    use std::time::{Duration, Instant};

    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.toml");
    // 扩展名是 .toml、内容是 JSON —— TOML 的 read-modify-write 会在解析这一步失败.
    std::fs::write(&out, "{\n  \"flag\": true\n}\n").unwrap();
    let schema_path = dir.path().join("schema.toml");
    let raw = format!(
        "[output]\nformat = \"toml\"\npath = \"{}\"\nsave_mode = \"auto\"\n\
         auto_save_interval_ms = 60000\n\n\
         [[configs]]\nkey = \"flag\"\nlabel = \"F\"\ntype = \"boolean\"\ndefault = true\n",
        out.display()
    );
    std::fs::write(&schema_path, &raw).unwrap();
    let (schema, warnings) = parse_schema_with_warnings(&raw, Some(&schema_path));
    assert!(warnings.is_empty(), "测试 schema 应零告警: {warnings:?}");
    assert_eq!(schema.output.as_ref().unwrap().format, OutputFormat::Toml);
    let state = AppState::from_schema(&schema);
    let mut s =
        SchemaSession::new_with_state(schema, SchemaSource::File(schema_path), Some(out), state);

    // 造「有未落盘改动 + debounce 早过了」这一态,跑一次自动写盘并等结果.
    s.dirty = true;
    s.last_write = Instant::now() - Duration::from_secs(120);
    let before = s.last_write;
    s.flush_if_dirty();
    assert!(s.write_in_progress, "debounce 早过了却没有 spawn 写盘");
    let deadline = Instant::now() + Duration::from_secs(5);
    while s.write_in_progress && Instant::now() < deadline {
        s.poll_write_results();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!s.write_in_progress, "后台写盘未在 5s 内返回");
    assert!(s.last_save_error.is_some(), "坏 TOML 应导致写盘失败");
    assert!(s.dirty, "写盘失败必须保留 dirty,数据还没落盘");

    // 失败后立刻再 flush:还在 debounce 窗口内,不该再 spawn.
    // 比 Instant 而不是 elapsed < debounce():后者在慢机器/并行测试下,
    // 断言执行前被抢占一次就假红.
    assert!(
        s.last_write > before,
        "失败没有推进 last_write,下一帧会再次重试"
    );
    s.flush_if_dirty();
    assert!(
        !s.write_in_progress,
        "失败后仍在 debounce 窗口内,却立刻重试了写盘"
    );
    assert_ne!(
        single_session_repaint_strategy(&s, false),
        Some(Duration::ZERO),
        "失败后要求立即重绘 = 每帧重试一次写盘"
    );

    // 同一条错误只允许弹一次 toast:自动重试会反复拿到同一个失败.
    let msg = s.last_save_error.clone().expect("失败应有错误信息");
    assert!(s.should_notify_save_error(&msg), "首次失败应弹 toast");
    assert!(
        !s.should_notify_save_error(&msg),
        "同一条错误重试不应再次弹 toast,否则用户关不掉"
    );
}

// =============================================================================
// Esc 梯子
// =============================================================================

/// Esc 关掉「检查配置文件」窗口.
///
/// 帮助与结果预览都在那条梯子上,只有 0.44.0 新加的检查窗口漏了 —— 开着它按 Esc
/// 毫无反应,用户只能去点标题栏的 ×.
#[test]
fn esc_closes_the_config_check_window() {
    use configen::app::keyboard::handle_keyboard_input;
    use configen::app::test_frame::RunUiHeadless;

    let mut app = ConfigApp::new_for_test();
    app.show_config_check = true;
    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    });
    let ctx = egui::Context::default();
    let _ = ctx.run_ui_headless(input, |ui| {
        handle_keyboard_input(&mut app, ui.ctx());
    });
    assert!(!app.show_config_check, "Esc 应关掉检查配置文件窗口");
}

/// 同步写盘(`force_flush_now` / ⌘S)失败后同样要按 debounce 节流.
///
/// 它先把 `last_write` 拨到 debounce 之前来强行写一次;失败分支若不把它拨回来,
/// 下一帧 `flush_if_dirty` 会立刻再 spawn 一次——同一个磁盘错误重试两遍.
#[test]
fn failed_sync_write_also_throttles_the_next_retry() {
    use configen::app::SchemaSession;
    use configen::io::SchemaSource;
    use configen::schema::parse_schema_with_warnings;
    use configen::state::AppState;

    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.toml");
    // 扩展名 .toml、内容是 JSON:TOML 的 read-modify-write 在解析这一步失败.
    std::fs::write(&out, "{\n  \"flag\": true\n}\n").unwrap();
    let schema_path = dir.path().join("schema.toml");
    let raw = format!(
        "[output]\nformat = \"toml\"\npath = \"{}\"\nsave_mode = \"auto\"\n\
         auto_save_interval_ms = 60000\n\n\
         [[configs]]\nkey = \"flag\"\nlabel = \"F\"\ntype = \"boolean\"\ndefault = true\n",
        out.display()
    );
    std::fs::write(&schema_path, &raw).unwrap();
    let (schema, _warnings) = parse_schema_with_warnings(&raw, Some(&schema_path));
    let state = AppState::from_schema(&schema);
    let mut s =
        SchemaSession::new_with_state(schema, SchemaSource::File(schema_path), Some(out), state);

    s.dirty = true;
    let before = s.last_write;
    s.force_flush_now(configen::i18n::Lang::Zh);
    assert!(s.last_save_error.is_some(), "坏 TOML 应导致同步写盘失败");
    assert!(s.dirty, "失败必须保留 dirty");
    assert!(
        s.last_write > before,
        "同步写失败没有推进 last_write,下一帧会立刻再试一次"
    );
    s.flush_if_dirty();
    assert!(
        !s.write_in_progress,
        "失败后仍在 debounce 窗口内,却立刻重试了写盘"
    );
}

/// Esc 关掉「检查 schema」窗口 —— 键盘梯子上唯一漏掉的顶层临时窗口.
///
/// 帮助 / 预览 / 检查配置文件都能 Esc 关,唯独它只能点标题栏的 ×;
/// egui 0.37 的 Window 不消费 Esc,所以必须进这条梯子.
#[test]
fn esc_closes_the_lint_window() {
    use configen::app::keyboard::handle_keyboard_input;
    use configen::app::test_frame::RunUiHeadless;

    let mut app = ConfigApp::new_for_test();
    app.show_lint_window = true;
    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    });
    let ctx = egui::Context::default();
    let _ = ctx.run_ui_headless(input, |ui| {
        handle_keyboard_input(&mut app, ui.ctx());
    });
    assert!(!app.show_lint_window, "Esc 应关掉检查 schema 窗口");
}

/// 非持久 toast 不能白吃一次 Esc:它自己不响应,后面的帮助窗口必须能关.
#[test]
fn esc_falls_through_a_transient_toast_to_close_help() {
    use configen::app::keyboard::handle_keyboard_input;
    use configen::app::test_frame::RunUiHeadless;
    use configen::app::{Toast, ToastKind};

    let mut app = ConfigApp::new_for_test();
    app.toast = Some(Toast {
        text: "saved".into(),
        kind: ToastKind::Success,
        shown_at: std::time::Instant::now(),
        persistent: false,
        background: None,
    });
    app.show_help = true;
    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    });
    let ctx = egui::Context::default();
    let _ = ctx.run_ui_headless(input, |ui| {
        handle_keyboard_input(&mut app, ui.ctx());
    });
    assert!(!app.show_help, "瞬时 toast 不应吃掉 Esc,帮助窗口应关闭");
}

// =============================================================================
// 「安装命令行工具」:后台线程 → 结果通道 → toast
// =============================================================================

use configen::app::ToastKind;
use configen::cli::install::{InstallError, Outcome};

/// 成功:清掉在飞状态,推 success toast,文案带落点路径.
#[test]
fn poll_cli_install_success_shows_toast_and_clears_pending() {
    let mut app = ConfigApp::new_for_test();
    let (tx, rx) = std::sync::mpsc::channel();
    app.cli_install_rx = Some(rx);
    tx.send(Ok(Outcome::Linked { previous: None })).unwrap();

    app.poll_cli_install();

    assert!(app.cli_install_rx.is_none(), "结果收到后必须在飞状态应清空");
    let toast = app.toast.expect("应推一条成功 toast");
    assert_eq!(toast.kind, ToastKind::Success);
    assert!(
        toast.text.contains("/usr/local/bin/configen"),
        "文案应说明链接落点: {}",
        toast.text
    );
}

/// 已是当前版本:同样是成功 toast(用户点了菜单要有反馈),但文案不同.
#[test]
fn poll_cli_install_up_to_date_is_success() {
    let mut app = ConfigApp::new_for_test();
    let (tx, rx) = std::sync::mpsc::channel();
    app.cli_install_rx = Some(rx);
    tx.send(Ok(Outcome::UpToDate)).unwrap();

    app.poll_cli_install();

    assert!(app.cli_install_rx.is_none());
    let toast = app.toast.expect("应推一条 toast");
    assert_eq!(toast.kind, ToastKind::Success);
}

/// 用户取消不是错误:静默返回,不弹任何 toast.
#[test]
fn poll_cli_install_cancel_is_silent() {
    let mut app = ConfigApp::new_for_test();
    let (tx, rx) = std::sync::mpsc::channel();
    app.cli_install_rx = Some(rx);
    tx.send(Ok(Outcome::Cancelled)).unwrap();

    app.poll_cli_install();

    assert!(app.cli_install_rx.is_none());
    assert!(app.toast.is_none(), "用户主动取消不该再打扰");
}

/// 失败:持久错误 toast,且带原因.
#[test]
fn poll_cli_install_error_is_persistent() {
    let mut app = ConfigApp::new_for_test();
    let (tx, rx) = std::sync::mpsc::channel();
    app.cli_install_rx = Some(rx);
    tx.send(Err(InstallError::OnVolume)).unwrap();

    app.poll_cli_install();

    assert!(app.cli_install_rx.is_none());
    let toast = app.toast.expect("失败应弹 toast");
    assert_eq!(toast.kind, ToastKind::Error);
    assert!(toast.persistent, "错误 toast 需用户确认");
}

/// 后台线程异常退出(通道断开):不能永久置灰菜单,也要告诉用户.
#[test]
fn poll_cli_install_disconnected_clears_pending_and_warns() {
    let mut app = ConfigApp::new_for_test();
    let (tx, rx) = std::sync::mpsc::channel();
    app.cli_install_rx = Some(rx);
    drop(tx);

    app.poll_cli_install();

    assert!(
        app.cli_install_rx.is_none(),
        "断开后必须清空,否则菜单永久禁用"
    );
    let toast = app.toast.expect("应告知安装线程异常");
    assert_eq!(toast.kind, ToastKind::Error);
}
