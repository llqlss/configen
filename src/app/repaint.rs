//! 重绘调度策略.
//!
//! 所有"多久之后需要醒一次"的信号都在这里汇总:
//! - 用户字体的后台加载是否就绪(`cjk_loader` 这个字段名是历史包袱,见 `app::mod`)
//! - 任意 session 的 post_save 后台任务是否 in-flight
//! - 任意 session 的 schema 后台重载 / 写盘是否 in-flight
//! - 顶层 toast 剩余有效时长
//! - 任意 session 的 dirty / debounce
//! - 顶层 fixed interval(manifest.repaint_interval_ms > schema.repaint_interval_ms)
//! - 全局 schema mtime 轮询节流
//!
//! 只有一条实现:`compute_next_repaint`(从真实 app 聚合)与它的
//! `schedule_next_repaint`(发出去)代理.此前另有一个 9 参数的纯函数版本,
//! 检查顺序与生产实现相反、且生产从不调用 —— 测试守着一份不生效的代码.
//! 现在用例直接喂 `compute_next_repaint`(见 `tests/repaint_schedule_test.rs`).

use std::time::Duration;

use eframe::egui;

use crate::schema::effective_repaint_with_manifest;

use super::{ConfigApp, SchemaSession, TOAST_DURATION};

/// schema mtime 轮询节流间隔.
pub const SCHEMA_CHECK_INTERVAL: Duration = Duration::from_secs(5);
/// in-flight / 字体未就绪时的短轮询间隔.
pub const FAST_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// 把 `d` 与 `next` 取 min 后写回.纯函数式的"考虑"操作,3 处聚合策略共用.
fn consider_min(next: &mut Option<Duration>, d: Duration) {
    match next {
        Some(prev) => *prev = (*prev).min(d),
        None => *next = Some(d),
    }
}

/// 单 session 的 repaint 策略:`None` 表示该 session 当前无待办,可暂时 idle.
/// 多 session 模式下,调用方遍历所有 session 取 min.
///
/// `defer_write` 为 true 时(用户正在打字,而写盘会触发 blocking 遮罩),dirty
/// 不再要求立即唤醒 —— 否则每帧醒来都无事可做,应用满帧空转.失焦那次输入事件
/// 会自然带来下一帧,届时不带 defer,写盘照常发生.
///
/// `#[doc(hidden)] pub`:这个函数是 per-session 信号的收口处,单测要直接喂一个
/// session 进去,不必搭一整个 `ConfigApp`.
#[doc(hidden)]
pub fn single_session_repaint_strategy(s: &SchemaSession, defer_write: bool) -> Option<Duration> {
    let mut next: Option<Duration> = None;
    if s.post_save_in_flight > 0 {
        consider_min(&mut next, FAST_POLL_INTERVAL);
    }
    // schema 重载也是后台线程(见 `schema_reload::check_schema_reload_all_sessions`),
    // 与 post_save 同一档:任务在飞就得短轮询,否则结果要等到下一次输入事件
    // 或 `SCHEMA_CHECK_INTERVAL` 那一觉醒来才被 poll 到 —— 用户会看到界面停在
    // 旧内容上不动.状态栏那个 spinner 同理,它也得每帧被重画才转得起来.
    if s.schema_reload_in_progress {
        consider_min(&mut next, FAST_POLL_INTERVAL);
    }
    // 写盘在飞:`dirty` 要等后台结果回来(poll_write_results)才清,这期间
    // `flush_if_dirty` 一律被 `write_in_progress` 挡回.若照旧返回 ZERO,每帧
    // 醒来都无事可做 → 满帧忙等到写盘完成.与 post_save / 重载同档短轮询.
    if s.write_in_progress {
        consider_min(&mut next, FAST_POLL_INTERVAL);
    } else if s.dirty && s.last_write.elapsed() < s.write_debounce() {
        consider_min(&mut next, s.write_debounce() - s.last_write.elapsed());
    } else if s.dirty && !defer_write {
        return Some(Duration::ZERO);
    }
    // session 内不去管全局 toast / 字体 / schema mtime 节流 —— 均由 compute_next_repaint 顶层处理.
    next
}

/// 计算所有 session 中最早需要醒来的时刻.
/// 综合:
/// - 顶层用户字体 loader 是否就绪
/// - 任意 session 的 dirty / debounce / schema mtime
/// - 顶层 toast 剩余时长
/// - 任意 session 的 repaint_interval
///
pub fn compute_next_repaint(app: &ConfigApp, defer_write: bool) -> Option<Duration> {
    // form 模式提交后必须再醒一次才能发 Close;有 action 在飞时按短轮询等它结束.
    if app.form_mode && app.form_submitted {
        return Some(if app.form_ready_to_close() {
            Duration::ZERO
        } else {
            FAST_POLL_INTERVAL
        });
    }
    // cli_install_rx: osascript 静默等用户输密码,结果只能下一帧 poll 到,
    // 不盯着就是最坏一整个心跳后才弹 toast.
    if !app.cjk_loader.is_done() || app.any_post_save_pending || app.cli_install_rx.is_some() {
        return Some(FAST_POLL_INTERVAL);
    }
    let mut next: Option<Duration> = None;
    // 取最早需要醒来的任意 session
    for s in app.sessions.values() {
        if let Some(d) = single_session_repaint_strategy(s, defer_write) {
            consider_min(&mut next, d);
        }
    }
    // 顶层 toast
    if let Some(t) = &app.toast
        && !t.persistent
    {
        consider_min(
            &mut next,
            TOAST_DURATION.saturating_sub(t.shown_at.elapsed()),
        );
    }
    // 顶层 fixed interval. 直接借用 active session 的 schema,避免 clone 整个 ConfigSchema
    // (包含 configs / output / ui 等大字段).
    if let Some(s) = app.active_session() {
        // manifest.repaint_interval_ms > session.schema.repaint_interval_ms:
        // 用 helper 统一处理.legacy 模式 app.manifest.repaint_interval_ms = None,
        // 行为等同直接走 schema,所以无副作用.
        if let Some(interval) = effective_repaint_with_manifest(Some(&app.manifest), &s.schema) {
            if app.last_repaint_at.elapsed() >= interval {
                return Some(Duration::ZERO);
            }
            consider_min(&mut next, interval - app.last_repaint_at.elapsed());
        }
    }
    // 全局 mtime 检查节流(跨 session 共享一次)
    consider_min(
        &mut next,
        SCHEMA_CHECK_INTERVAL.saturating_sub(app.last_global_schema_check.elapsed()),
    );
    // output 反向 watch 的兜底轮询有**自己的** 5s 窗口(见
    // `schema_reload::check_output_reload_all_sessions`).只按 schema 窗口排唤醒的话,
    // 两个窗口各走各的,空闲时 output 兜底实际是 5~10s 才跑一轮;把它的窗口一并纳入
    // min,兜底才是真的 5s 一轮.
    consider_min(
        &mut next,
        SCHEMA_CHECK_INTERVAL.saturating_sub(app.last_global_output_check.elapsed()),
    );
    next
}

/// 把聚合结果转成 eframe 的 repaint 命令.
pub fn schedule_next_repaint(app: &ConfigApp, ctx: &egui::Context) {
    match compute_next_repaint(app, app.autosave_deferred(ctx)) {
        Some(Duration::ZERO) => ctx.request_repaint(),
        Some(d) => ctx.request_repaint_after(d),
        None => {} // 完全 idle
    }
}
