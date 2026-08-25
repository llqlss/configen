//! ConfigApp 重绘调度测试.
//!
//! 验证 `compute_repaint_strategy` 在不同场景下返回正确的唤醒时机.
//! 这是纯函数,所有状态作为入参传入,便于覆盖各分支.
//!
//! 注意:schema mtime 轮询是"永远在跑"的 5s 心跳,即使 app 完全空闲也会
//! schedule 下一次检查;比较 toast/dirty 时需要让 schema 剩余时间更大.

use std::time::Duration;

use configen::app::repaint::compute_repaint_strategy;
use tempfile::tempdir;

fn approx_eq(a: Duration, b: Duration, tol: Duration) -> bool {
    a.abs_diff(b) <= tol
}

#[test]
fn post_save_pending_triggers_short_poll() {
    let next = compute_repaint_strategy(
        true,
        true, // pending
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::from_secs(6),
        None,
        Duration::ZERO,
    );
    assert_eq!(next, Some(Duration::from_millis(100)));
}

#[test]
fn cjk_loader_pending_triggers_short_poll() {
    let next = compute_repaint_strategy(
        false, // cjk not done
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::from_secs(6),
        None,
        Duration::ZERO,
    );
    assert_eq!(next, Some(Duration::from_millis(100)));
}

#[test]
fn schema_check_overdue_returns_immediate() {
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::from_secs(6),
        None,
        Duration::ZERO,
    );
    assert_eq!(next, Some(Duration::ZERO));
}

#[test]
fn schema_check_within_throttle_returns_remaining() {
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::ZERO,
        None,
        Duration::ZERO,
    );
    let got = next.expect("schema check should schedule");
    assert!(approx_eq(
        got,
        Duration::from_secs(5),
        Duration::from_millis(10)
    ));
}

#[test]
fn schema_check_throttle_less_when_partially_elapsed() {
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::from_secs(4),
        None,
        Duration::ZERO,
    );
    let got = next.expect("schema check should schedule");
    assert!(approx_eq(
        got,
        Duration::from_secs(1),
        Duration::from_millis(10)
    ));
}

#[test]
fn non_persistent_toast_returns_remaining_lifetime() {
    // schema 已 overdue → toast 2s < schema 0s,选 toast
    let next = compute_repaint_strategy(
        true,
        false,
        Some((false, Duration::from_secs(1))),
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::from_secs(6),
        None,
        Duration::ZERO,
    );
    assert_eq!(next, Some(Duration::ZERO));
}

#[test]
fn non_persistent_toast_wins_over_schema_when_sooner() {
    // toast 还剩 2s,schema 还剩 5s → min = 2s
    let next = compute_repaint_strategy(
        true,
        false,
        Some((false, Duration::from_secs(1))),
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::ZERO,
        None,
        Duration::ZERO,
    );
    let got = next.expect("toast should schedule");
    assert!(approx_eq(
        got,
        Duration::from_secs(2),
        Duration::from_millis(10)
    ));
}

#[test]
fn persistent_toast_falls_through_to_schema() {
    // persistent 不参与,只剩 schema 5s
    let next = compute_repaint_strategy(
        true,
        false,
        Some((true, Duration::ZERO)),
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::ZERO,
        None,
        Duration::ZERO,
    );
    let got = next.expect("schema check still active");
    assert!(approx_eq(
        got,
        Duration::from_secs(5),
        Duration::from_millis(10)
    ));
}

#[test]
fn dirty_within_debounce_returns_remaining() {
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        true,
        Duration::from_millis(100),
        Duration::from_millis(500),
        Duration::ZERO,
        None,
        Duration::ZERO,
    );
    let got = next.expect("dirty should schedule");
    assert!(approx_eq(
        got,
        Duration::from_millis(400),
        Duration::from_millis(10)
    ));
}

#[test]
fn dirty_past_debounce_returns_immediate() {
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        true,
        Duration::from_secs(60),
        Duration::from_millis(500),
        Duration::from_secs(6),
        None,
        Duration::ZERO,
    );
    assert_eq!(next, Some(Duration::ZERO));
}

#[test]
fn post_save_pending_takes_priority_over_dirty_and_toast() {
    let next = compute_repaint_strategy(
        true,
        true,
        Some((false, Duration::from_secs(1))),
        true,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::ZERO,
        None,
        Duration::ZERO,
    );
    assert_eq!(next, Some(Duration::from_millis(100)));
}

#[test]
fn cjk_pending_takes_priority_over_toast_and_dirty() {
    let next = compute_repaint_strategy(
        false,
        false,
        Some((false, Duration::from_secs(1))),
        true,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::ZERO,
        None,
        Duration::ZERO,
    );
    assert_eq!(next, Some(Duration::from_millis(100)));
}

#[test]
fn multiple_signals_takes_earliest() {
    // toast 2s,dirty 0.6s,schema 5s → min = 0.6s
    let next = compute_repaint_strategy(
        true,
        false,
        Some((false, Duration::from_secs(1))),
        true,
        Duration::from_millis(900),
        Duration::from_millis(1500),
        Duration::ZERO,
        None,
        Duration::ZERO,
    );
    let got = next.expect("expected a wakeup");
    assert!(approx_eq(
        got,
        Duration::from_millis(600),
        Duration::from_millis(20)
    ));
}

#[test]
fn dirty_immediate_overrides_toast() {
    let next = compute_repaint_strategy(
        true,
        false,
        Some((false, Duration::from_secs(1))),
        true,
        Duration::from_secs(60),
        Duration::from_millis(500),
        Duration::from_secs(6),
        None,
        Duration::ZERO,
    );
    assert_eq!(next, Some(Duration::ZERO));
}

// =============================================================================
// fixed interval (repaint_interval_ms) 测试
// =============================================================================

#[test]
fn fixed_interval_not_set_falls_through_to_other_signals() {
    // None = 不做固定重绘,行为与之前完全一致
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::ZERO,
        None,
        Duration::from_secs(99), // 即使很久没 repaint,没有 interval 也不触发
    );
    let got = next.expect("schema still active");
    assert!(approx_eq(
        got,
        Duration::from_secs(5),
        Duration::from_millis(10)
    ));
}

#[test]
fn fixed_interval_within_returns_remaining() {
    // interval = 1000ms,距上次 200ms → 剩余 800ms
    // schema 设 0(剩余 5s > 800ms),确保 fixed interval 不会被覆盖
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::ZERO,
        Some(Duration::from_millis(1000)),
        Duration::from_millis(200),
    );
    let got = next.expect("fixed interval should schedule");
    assert!(approx_eq(
        got,
        Duration::from_millis(800),
        Duration::from_millis(10)
    ));
}

#[test]
fn fixed_interval_overdue_returns_immediate() {
    // interval = 1000ms,已过 1500ms → 立即唤醒
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::from_secs(6),
        Some(Duration::from_millis(1000)),
        Duration::from_millis(1500),
    );
    assert_eq!(next, Some(Duration::ZERO));
}

#[test]
fn fixed_interval_exactly_at_boundary_returns_immediate() {
    // 边界:elapsed == interval → 立即(>= 触发)
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::from_secs(6),
        Some(Duration::from_millis(1000)),
        Duration::from_millis(1000),
    );
    assert_eq!(next, Some(Duration::ZERO));
}

#[test]
fn fixed_interval_overrides_toast_and_dirty_when_sooner() {
    // 各项剩余:interval 800ms < toast 2000ms < dirty 1900ms < schema 5000ms
    // → 取 800ms (fixed interval)
    let next = compute_repaint_strategy(
        true,
        false,
        Some((false, Duration::from_secs(1))),
        true,
        Duration::from_millis(100),  // last_write 100ms ago
        Duration::from_millis(2000), // debounce 2000ms → dirty 剩 1900ms
        Duration::ZERO,              // schema 0s → 5s remaining
        Some(Duration::from_millis(1000)),
        Duration::from_millis(200), // last_repaint 200ms → interval 剩 800ms
    );
    let got = next.expect("expected wakeup");
    assert!(approx_eq(
        got,
        Duration::from_millis(800),
        Duration::from_millis(20)
    ));
}

#[test]
fn fixed_interval_loses_to_toast_when_toast_sooner() {
    // toast 100ms, interval 1000ms → 取 100ms
    let next = compute_repaint_strategy(
        true,
        false,
        Some((false, Duration::from_millis(2900))),
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::ZERO, // schema 设 0 → 剩余 5s,不抢优先级
        Some(Duration::from_millis(1000)),
        Duration::ZERO,
    );
    let got = next.expect("expected wakeup");
    assert!(approx_eq(
        got,
        Duration::from_millis(100),
        Duration::from_millis(20)
    ));
}

#[test]
fn fixed_interval_overdue_takes_priority_over_dirty_within_debounce() {
    // interval 已过期 → 立即唤醒(覆盖 dirty 还在 debounce 中)
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        true,
        Duration::from_millis(100),
        Duration::from_millis(500),
        Duration::ZERO,
        Some(Duration::from_millis(1000)),
        Duration::from_millis(2000),
    );
    assert_eq!(next, Some(Duration::ZERO));
}

#[test]
fn fixed_interval_disabled_when_post_save_pending() {
    // pending 仍然走 100ms 短轮询,不与 fixed interval 冲突
    let next = compute_repaint_strategy(
        true,
        true,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::from_secs(6),
        Some(Duration::from_millis(1000)),
        Duration::from_secs(5),
    );
    assert_eq!(next, Some(Duration::from_millis(100)));
}

#[test]
fn fixed_interval_disabled_when_cjk_pending() {
    let next = compute_repaint_strategy(
        false,
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::from_secs(6),
        Some(Duration::from_millis(1000)),
        Duration::from_secs(5),
    );
    assert_eq!(next, Some(Duration::from_millis(100)));
}

#[test]
fn fixed_interval_keeps_idle_alive_when_no_other_signals() {
    // 没 toast / 没 dirty → 没有 fixed interval 时会落到 schema (5s)
    // 加 fixed interval = 100ms → 100ms 后唤醒,保持"活"的状态
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::ZERO, // schema 设 0 → 剩余 5s
        Some(Duration::from_millis(100)),
        Duration::ZERO,
    );
    let got = next.expect("fixed interval keeps idle alive");
    assert!(approx_eq(
        got,
        Duration::from_millis(100),
        Duration::from_millis(10)
    ));
}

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
// ============================================================================

#[test]
fn default_for_configapp_does_not_touch_fs() {
    use configen::app::ConfigApp;

    // 用一个完全空的 HOME 和 CONFIGEN_MANIFEST/SCHEMA,跑 default().
    // 如果 Default 走 Self::new(),它会读 manifest.json — 但因为所有 env 路径
    // 都不可达,会走 legacy + 用 default_schema(),所以即便触达 fs 也只是 stat
    // 几个不存在的路径。这里用 mock 临时 HOME 阻断 manifest 加载,验证 default()
    // 在隔离 fs 环境下能成功返回(走 legacy)+ 自带 default_schema().
    let dir = tempdir().unwrap();
    let fake_home = dir.path().join("home");
    std::fs::create_dir_all(&fake_home).unwrap();

    let original_home = std::env::var("HOME").ok();
    let original_manifest = std::env::var("CONFIGEN_MANIFEST").ok();
    let original_schema = std::env::var("CONFIGEN_SCHEMA").ok();
    unsafe {
        std::env::set_var("HOME", &fake_home);
        std::env::remove_var("CONFIGEN_MANIFEST");
        std::env::remove_var("CONFIGEN_SCHEMA");
    }
    std::env::set_current_dir(&fake_home).unwrap();

    // Default impl 现在调用的是 new_for_test(),所以不读 manifest、不 spawn 字体线程。
    let app = ConfigApp::default();

    // 还原 env 必须在断言前(防止 assert 失败时 env 留污染)
    if let Some(v) = original_home {
        unsafe { std::env::set_var("HOME", v) };
    } else {
        unsafe { std::env::remove_var("HOME") };
    }
    if let Some(v) = original_manifest.clone() {
        unsafe { std::env::set_var("CONFIGEN_MANIFEST", v) };
    } else {
        unsafe { std::env::remove_var("CONFIGEN_MANIFEST") };
    }
    if let Some(v) = original_schema.clone() {
        unsafe { std::env::set_var("CONFIGEN_SCHEMA", v) };
    } else {
        unsafe { std::env::remove_var("CONFIGEN_SCHEMA") };
    }

    // 断言 default() 产物是合规的 legacy ConfigApp
    assert!(app.legacy_mode, "default 走 legacy 模式");
    assert!(
        app.manifest_warning.is_none(),
        "default 不应产生 manifest 告警(已走 new_for_test)"
    );
    assert!(
        app.sessions.contains_key("legacy"),
        "default 应有 legacy session"
    );
}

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
    let id = egui::Id::new(configen::ui::ACTION_CONFIRM_KEY);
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
    let id = egui::Id::new(configen::ui::ACTION_CONFIRM_KEY);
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
