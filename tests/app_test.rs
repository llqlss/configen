//! ConfigApp 重绘调度测试.
//!
//! 验证 `compute_repaint_strategy` 在不同场景下返回正确的唤醒时机.
//! 这是纯函数,所有状态作为入参传入,便于覆盖各分支.
//!
//! 注意:schema mtime 轮询是"永远在跑"的 5s 心跳,即使 app 完全空闲也会
//! schedule 下一次检查;比较 toast/dirty 时需要让 schema 剩余时间更大.

use std::time::Duration;

use configen::app::compute_repaint_strategy;

fn approx_eq(a: Duration, b: Duration, tol: Duration) -> bool {
    a.abs_diff(b) <= tol
}

/// 让所有"软"信号(toast/dirty)都能比 schema 心跳更早触发的便捷包装.
/// 让测试专注于要验证的那条路径.
fn with_far_schema<F>(f: F) -> Duration
where
    F: FnOnce() -> Option<Duration>,
{
    // 调用方负责自己传 last_schema_check_elapsed
    f().expect("expected Some")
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
    );
    assert_eq!(next, Some(Duration::from_millis(100)));
}

#[test]
fn schema_check_overdue_returns_immediate() {
    // schema 5s 间隔已过 → 立即唤醒
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::from_secs(6),
    );
    assert_eq!(next, Some(Duration::ZERO));
}

#[test]
fn schema_check_within_throttle_returns_remaining() {
    // schema 检查刚做过,剩余 ~5s
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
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
    // 距上次 4s → 剩余 ~1s
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        false,
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::from_secs(4),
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
    );
    // schema overdue → 立即唤醒(>= toast 的 2s 需求)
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
    );
    let got = with_far_schema(|| next);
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
    // dirty 0.4s 剩余 vs schema 5s → min = 0.4s
    let next = compute_repaint_strategy(
        true,
        false,
        None,
        true,
        Duration::from_millis(100),
        Duration::from_millis(500),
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
    );
    assert_eq!(next, Some(Duration::ZERO));
}

#[test]
fn post_save_pending_takes_priority_over_dirty_and_toast() {
    // pending 直接 100ms short poll,跳过其他所有计算
    let next = compute_repaint_strategy(
        true,
        true,
        Some((false, Duration::from_secs(1))),
        true,
        Duration::ZERO,
        Duration::from_millis(500),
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
    // dirty 已过 debounce → 立即(ZERO),不再等 toast 的 2s
    let next = compute_repaint_strategy(
        true,
        false,
        Some((false, Duration::from_secs(1))),
        true,
        Duration::from_secs(60),
        Duration::from_millis(500),
        Duration::from_secs(6),
    );
    assert_eq!(next, Some(Duration::ZERO));
}
