//! 重绘调度策略.
//!
//! 所有"多久之后需要醒一次"的信号都在这里汇总:
//! - CJK 字体后台加载是否就绪
//! - 任意 session 的 post_save 后台任务是否 in-flight
//! - 任意 session 的 schema 后台重载是否 in-flight
//! - 顶层 toast 剩余有效时长
//! - 任意 session 的 dirty / debounce / schema mtime
//! - 顶层 fixed interval(manifest.repaint_interval_ms > schema.repaint_interval_ms)
//! - 全局 schema mtime 轮询节流
//!
//! `compute_repaint_strategy` 是纯函数版本,所有参数都来自调用方,
//! 便于单测覆盖优先级和边界分支.签名固定 9 参数 — tests/app_test.rs 26 处
//! 测试用例按"单一信号来源"逐字段验证,不依赖 ConfigApp 状态.
//!
//! `compute_next_repaint` / `schedule_next_repaint` 是 `ConfigApp` 实例的代理,
//! 负责从 app 状态聚合所有信号后决定下一次 `request_repaint` 时机.
//!
//! ⚠️ 两套优先级语义不同源:compute_repaint_strategy 检查顺序是
//! `fixed → toast → dirty`(fixed 早返回 ZERO 胜过 toast 显示),
//! compute_next_repaint 因为先走 per_session(dirty) → toast → fixed 聚合,
//! 实际语义是 `dirty → toast → fixed`(dirty 早返回 ZERO 胜过 fixed 心跳).
//! 改动任一侧优先级前必须同步另一侧 + 补全 tests/app_test.rs 覆盖.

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

/// 纯函数:综合各路"时间依赖"信号,给出下一次唤醒时机.
/// 所有参数都来自调用方的当前状态,函数本身无副作用,便于单测覆盖分支.
///
/// 优先级(取最早醒来的那个):
/// 1. 字体未就绪 / 后台任务 in-flight → 100ms 短轮询.
/// 2. 固定重绘间隔已到期 → ZERO(立即唤醒,周期性心跳).
/// 3. toast 非 persistent → 剩余有效时长(`TOAST_DURATION - shown_at_elapsed`).
/// 4. dirty 且未过 debounce → 剩余 debounce.
/// 5. dirty 且已过 debounce → ZERO(立即唤醒让 flush 写盘).
/// 6. schema mtime 节流剩余时间.
/// 7. 固定重绘间隔未到期 → 剩余时长(与 toast/dirty/schema 取最早).
#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn compute_repaint_strategy(
    cjk_loader_done: bool,
    post_save_task_pending: bool,
    toast: Option<(bool, Duration)>,
    dirty: bool,
    last_write_elapsed: Duration,
    debounce: Duration,
    last_schema_check_elapsed: Duration,
    fixed_interval: Option<Duration>,
    last_repaint_elapsed: Duration,
) -> Option<Duration> {
    if !cjk_loader_done || post_save_task_pending {
        return Some(FAST_POLL_INTERVAL);
    }
    let mut next: Option<Duration> = None;
    // 固定间隔已过期 → 必须立即唤醒(优先级高于 toast/dirty/schema).
    // 已到期后下一帧 ui() 会更新 last_repaint_at,interval 重新开始计时.
    if let Some(interval) = fixed_interval {
        if last_repaint_elapsed >= interval {
            return Some(Duration::ZERO);
        }
        consider_min(&mut next, interval - last_repaint_elapsed);
    }
    if let Some((persistent, shown_elapsed)) = toast
        && !persistent
    {
        consider_min(&mut next, TOAST_DURATION.saturating_sub(shown_elapsed));
    }
    if dirty && last_write_elapsed < debounce {
        consider_min(&mut next, debounce - last_write_elapsed);
    } else if dirty {
        return Some(Duration::ZERO);
    }
    consider_min(
        &mut next,
        SCHEMA_CHECK_INTERVAL.saturating_sub(last_schema_check_elapsed),
    );
    next
}

/// 单 session 的 repaint 策略:`None` 表示该 session 当前无待办,可暂时 idle.
/// 多 session 模式下,调用方遍历所有 session 取 min.
///
/// `defer_write` 为 true 时(用户正在打字,而写盘会触发 blocking 遮罩),dirty
/// 不再要求立即唤醒 —— 否则每帧醒来都无事可做,应用满帧空转.失焦那次输入事件
/// 会自然带来下一帧,届时不带 defer,写盘照常发生.
///
/// `#[doc(hidden)] pub` 与 [`compute_repaint_strategy`] 同理:这个函数是 per-session
/// 信号的收口处,单测要直接喂一个 session 进去,不必搭一整个 `ConfigApp`.
#[doc(hidden)]
pub fn single_session_repaint_strategy(s: &SchemaSession, defer_write: bool) -> Option<Duration> {
    let mut next: Option<Duration> = None;
    if s.post_save_task_pending {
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
/// - 顶层 CJK loader 是否就绪
/// - 任意 session 的 dirty / debounce / schema mtime
/// - 顶层 toast 剩余时长
/// - 任意 session 的 repaint_interval
///
/// ⚠️ 优先级顺序与 [`compute_repaint_strategy`] **不一致**(见模块 doc),
/// 改动此处前必须同步上面那个纯函数.
pub fn compute_next_repaint(app: &ConfigApp, defer_write: bool) -> Option<Duration> {
    if !app.cjk_loader.is_done() || app.any_post_save_pending {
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
