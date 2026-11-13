//! 重绘调度:什么时候该把应用叫醒.
//!
//! 只测真正在用的那一条:`compute_next_repaint(真实 app)`.以前这里测的是一个
//! 9 参数的纯函数 `compute_repaint_strategy`,而它的检查顺序与生产实现**恰好相反**
//! (`fixed → toast → dirty` 对 `dirty → toast → fixed`),生产代码从不调用它 ——
//! 于是测试一绿到底,行为却没人守着.
//!
//! schema mtime 轮询是"永远在跑"的 5s 心跳,即使 app 完全空闲也会 schedule 下一次
//! 检查;比较 toast/dirty 时得让 schema 剩余时间更大,否则会被它压过去.

use std::time::{Duration, Instant};

use configen::app::{
    ConfigApp,
    repaint::{FAST_POLL_INTERVAL, compute_next_repaint},
};

fn approx_eq(a: Duration, b: Duration, tol: Duration) -> bool {
    a.abs_diff(b) <= tol
}

/// 一个"没有别的事"的 app:字体已就绪、没有后台任务、两条 5s 心跳刚跑过、没有 toast.
///
/// 只留下唯一一个信号给用例去摆弄,免得某一个默认值把结论搅混.
fn idle_app() -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    app.cjk_loader = configen::fonts::FontLoader::done();
    app.any_post_save_pending = false;
    app.toast = None;
    app.last_global_schema_check = Instant::now();
    app.last_global_output_check = Instant::now();
    app.last_repaint_at = Instant::now();
    app
}

/// 给当前 session 设一个 `repaint_interval_ms`.
fn with_fixed_interval(app: &mut ConfigApp, interval: Duration) {
    for s in app.sessions.values_mut() {
        s.schema.repaint_interval_ms = Some(interval.as_millis() as u64);
    }
}

/// 静息时唯一的信号是 5 秒一次的心跳 —— 不是满帧空转.
#[test]
fn an_idle_app_wakes_only_for_the_schema_heartbeat() {
    let app = idle_app();
    let got = compute_next_repaint(&app, false).expect("心跳应当安排下一次唤醒");
    assert!(
        approx_eq(got, Duration::from_secs(5), Duration::from_millis(50)),
        "空闲时应当等到下一次心跳,实际 {got:?} —— 太短就是满帧空转"
    );
}

/// 安装命令行工具在飞时也短轮询 —— osascript 要等用户输密码,
/// 不盯着的话输完密码 toast 最坏要等一整个 5s 心跳才出现.
#[test]
fn a_pending_cli_install_polls_quickly() {
    let mut app = idle_app();
    let (_tx, rx) = std::sync::mpsc::channel();
    app.cli_install_rx = Some(rx);
    assert_eq!(
        compute_next_repaint(&app, false),
        Some(FAST_POLL_INTERVAL),
        "安装任务在飞时应当短轮询,而不是等 5s 心跳"
    );
}

/// 有后台任务在飞(字体 / 保存钩子)时短轮询.
#[test]
fn a_pending_post_save_task_polls_quickly() {
    let mut app = idle_app();
    app.any_post_save_pending = true;
    assert_eq!(
        compute_next_repaint(&app, false),
        Some(Duration::from_millis(100))
    );
}

#[test]
fn a_loading_font_polls_quickly() {
    let mut app = idle_app();
    // 用真实构造而不是字段直填:`is_done()` 看的是内部状态.
    app.cjk_loader = configen::fonts::FontLoader::spawn(None);
    assert_eq!(
        compute_next_repaint(&app, false),
        Some(Duration::from_millis(100))
    );
}

/// 有未保存改动且已过 debounce → 立即唤醒,好让 `flush_if_dirty` 真的写盘.
#[test]
fn dirty_past_the_debounce_wakes_immediately() {
    let mut app = idle_app();
    let id = app.active.clone().expect("legacy session");
    let s = app.sessions.get_mut(&id).unwrap();
    s.dirty = true;
    s.last_write = Instant::now() - Duration::from_secs(60);
    assert_eq!(compute_next_repaint(&app, false), Some(Duration::ZERO));
}

/// 还在 debounce 窗口里 → 只等到窗口结束.
#[test]
fn dirty_inside_the_debounce_waits_for_it_to_expire() {
    let mut app = idle_app();
    let id = app.active.clone().expect("legacy session");
    let debounce = app.sessions[&id].write_debounce();
    let s = app.sessions.get_mut(&id).unwrap();
    s.dirty = true;
    s.last_write = Instant::now();
    let got = compute_next_repaint(&app, false).expect("应当安排");
    assert!(
        approx_eq(got, debounce, Duration::from_millis(50)),
        "应等满 debounce {debounce:?},实际 {got:?}"
    );
}

/// 用户在打字、且写盘会弹 blocking 遮罩时,脏标记不再要求立即唤醒 ——
/// 否则每帧醒来都无事可做(写盘被推迟),应用满帧空转.
#[test]
fn a_deferred_write_does_not_demand_immediate_repaints() {
    let mut app = idle_app();
    let id = app.active.clone().expect("legacy session");
    let s = app.sessions.get_mut(&id).unwrap();
    s.dirty = true;
    s.last_write = Instant::now() - Duration::from_secs(60);

    assert_eq!(compute_next_repaint(&app, false), Some(Duration::ZERO));
    let deferred = compute_next_repaint(&app, true).expect("仍要留一个心跳");
    assert_ne!(
        deferred,
        Duration::ZERO,
        "推迟写盘期间不该每帧都醒 —— 那一帧除了再等一次什么也做不了"
    );
}

/// 写盘在飞:短轮询(等结果回来),不是 ZERO.
#[test]
fn a_write_in_flight_polls_quickly() {
    let mut app = idle_app();
    let id = app.active.clone().expect("legacy session");
    let s = app.sessions.get_mut(&id).unwrap();
    s.dirty = true;
    s.write_in_progress = true;
    assert_eq!(
        compute_next_repaint(&app, false),
        Some(Duration::from_millis(100)),
        "写盘在飞却要求立即重绘:这一帧除了再等一次什么也做不了"
    );
}

/// schema 后台重载在飞同理.
#[test]
fn a_schema_reload_in_flight_polls_quickly() {
    let mut app = idle_app();
    let id = app.active.clone().expect("legacy session");
    app.sessions.get_mut(&id).unwrap().schema_reload_in_progress = true;
    assert_eq!(
        compute_next_repaint(&app, false),
        Some(Duration::from_millis(100))
    );
}

/// 非持久 toast 按剩余寿命安排唤醒,让它在到点时消失.
#[test]
fn a_toast_wakes_for_its_remaining_lifetime() {
    let mut app = idle_app();
    app.toast = Some(configen::app::Toast {
        text: "已保存".into(),
        kind: configen::app::ToastKind::Success,
        persistent: false,
        background: None,
        shown_at: Instant::now(),
    });
    let got = compute_next_repaint(&app, false).expect("toast 应当安排");
    assert!(
        approx_eq(
            got,
            configen::app::TOAST_DURATION,
            Duration::from_millis(50)
        ),
        "应等到 toast 到期({:?}),实际 {got:?}",
        configen::app::TOAST_DURATION
    );
}

/// 持久 toast(错误)不会自己消失,不参与调度.
#[test]
fn a_persistent_toast_does_not_schedule_a_wakeup() {
    let mut app = idle_app();
    app.toast = Some(configen::app::Toast {
        text: "保存失败".into(),
        kind: configen::app::ToastKind::Error,
        persistent: true,
        background: None,
        shown_at: Instant::now(),
    });
    let got = compute_next_repaint(&app, false).expect("心跳仍在");
    assert!(
        approx_eq(got, Duration::from_secs(5), Duration::from_millis(50)),
        "持久 toast 不该参与调度,实际 {got:?}"
    );
}

/// 固定重绘间隔:schema 要求每 500ms 醒一次时按它来,而不是等 5 秒心跳.
#[test]
fn a_fixed_repaint_interval_keeps_the_app_awake() {
    let mut app = idle_app();
    with_fixed_interval(&mut app, Duration::from_millis(500));
    let got = compute_next_repaint(&app, false).expect("应当安排");
    assert!(
        approx_eq(got, Duration::from_millis(500), Duration::from_millis(50)),
        "应按固定间隔 500ms,实际 {got:?}"
    );
}

/// 固定间隔已过期 → 立即.
#[test]
fn an_overdue_fixed_interval_wakes_immediately() {
    let mut app = idle_app();
    with_fixed_interval(&mut app, Duration::from_millis(500));
    app.last_repaint_at = Instant::now() - Duration::from_secs(5);
    assert_eq!(compute_next_repaint(&app, false), Some(Duration::ZERO));
}

/// 多个信号时取最早的.
#[test]
fn the_earliest_signal_wins() {
    let mut app = idle_app();
    with_fixed_interval(&mut app, Duration::from_secs(3));
    app.toast = Some(configen::app::Toast {
        text: "x".into(),
        kind: configen::app::ToastKind::Info,
        persistent: false,
        background: None,
        shown_at: Instant::now(),
    });
    // toast 剩约 3s、固定间隔剩约 3s、心跳 5s —— 取约 3s.
    let got = compute_next_repaint(&app, false).expect("应当安排");
    assert!(
        approx_eq(got, Duration::from_secs(3), Duration::from_millis(100)),
        "应取最早的信号(约 3s),实际 {got:?}"
    );
}

/// output 反向 watch 的兜底轮询有**自己的** 5s 窗口(`last_global_output_check`),
/// 调度必须按它的剩余时间醒来,不能只等 schema 心跳那 5s 一刀切 —— 否则空闲时
/// 它实际是 5~10s 才跑一轮,notify 假死时的恢复时间白白翻倍.
#[test]
fn the_output_heartbeat_gets_its_own_wakeup() {
    let mut app = idle_app();
    // schema 心跳刚跑过(还剩 5s),output 兜底已经走过 4s(还剩 1s).
    app.last_global_output_check = Instant::now() - Duration::from_secs(4);
    let got = compute_next_repaint(&app, false).expect("应当安排");
    assert!(
        approx_eq(got, Duration::from_secs(1), Duration::from_millis(50)),
        "output 兜底的 5s 窗口也该参与调度,实际 {got:?}"
    );
}
