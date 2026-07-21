//! 重绘调度策略.
//!
//! 所有"多久之后需要醒一次"的信号都在这里汇总:
//! - CJK 字体后台加载是否就绪
//! - 任意 session 的 post_save 后台任务是否 in-flight
//! - 顶层 toast 剩余有效时长
//! - 任意 session 的 dirty / debounce / schema mtime
//! - 顶层 fixed interval(manifest.repaint_interval_ms > schema.repaint_interval_ms)
//! - 全局 schema mtime 轮询节流
//!
//! `compute_repaint_strategy` 是纯函数版本,所有参数都来自调用方,
//! 便于单测覆盖优先级和边界分支.
//!
//! `compute_next_repaint` / `schedule_next_repaint` 是 `ConfigApp` 实例的代理,
//! 负责从 app 状态聚合所有信号后决定下一次 `request_repaint` 时机.

use std::time::Duration;

use eframe::egui;

use crate::schema::effective_repaint_with_manifest;

use super::{ConfigApp, SchemaSession, TOAST_DURATION};

/// schema mtime 轮询节流间隔.
pub const SCHEMA_CHECK_INTERVAL: Duration = Duration::from_secs(5);
/// in-flight / 字体未就绪时的短轮询间隔.
pub const FAST_POLL_INTERVAL: Duration = Duration::from_millis(100);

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
    let mut consider = |d: Duration| {
        next = Some(match next {
            Some(prev) => prev.min(d),
            None => d,
        });
    };
    // 固定间隔已过期 → 必须立即唤醒(优先级高于 toast/dirty/schema).
    // 已到期后下一帧 ui() 会更新 last_repaint_at,interval 重新开始计时.
    if let Some(interval) = fixed_interval {
        if last_repaint_elapsed >= interval {
            return Some(Duration::ZERO);
        }
        consider(interval - last_repaint_elapsed);
    }
    if let Some((persistent, shown_elapsed)) = toast
        && !persistent
    {
        consider(TOAST_DURATION.saturating_sub(shown_elapsed));
    }
    if dirty && last_write_elapsed < debounce {
        consider(debounce - last_write_elapsed);
    } else if dirty {
        return Some(Duration::ZERO);
    }
    consider(SCHEMA_CHECK_INTERVAL.saturating_sub(last_schema_check_elapsed));
    next
}

/// 单 session 的 repaint 策略:`None` 表示该 session 当前无待办,可暂时 idle.
/// 多 session 模式下,调用方遍历所有 session 取 min.
fn single_session_repaint_strategy(s: &SchemaSession) -> Option<Duration> {
    let mut next: Option<Duration> = None;
    let mut consider = |d: Duration| {
        next = Some(match next {
            Some(prev) => prev.min(d),
            None => d,
        });
    };
    if s.post_save_task_pending {
        consider(FAST_POLL_INTERVAL);
    }
    if s.dirty && s.last_write.elapsed() < s.write_debounce() {
        consider(s.write_debounce() - s.last_write.elapsed());
    } else if s.dirty {
        return Some(Duration::ZERO);
    }
    // session 内不去管全局 toast / 字体 —— 由 compute_next_repaint 顶层处理.
    consider(SCHEMA_CHECK_INTERVAL.saturating_sub(
        // 这里故意用 0 作 placeholder,因为 mtime 节流由顶层统一节流.
        Duration::ZERO,
    ));
    next
}

/// 计算所有 session 中最早需要醒来的时刻.
/// 综合:
/// - 顶层 CJK loader 是否就绪
/// - 任意 session 的 dirty / debounce / schema mtime
/// - 顶层 toast 剩余时长
/// - 任意 session 的 repaint_interval
pub fn compute_next_repaint(app: &ConfigApp) -> Option<Duration> {
    if !app.cjk_loader.is_done() || app.any_post_save_pending {
        return Some(FAST_POLL_INTERVAL);
    }
    let mut next: Option<Duration> = None;
    let mut consider = |d: Duration| {
        next = Some(match next {
            Some(prev) => prev.min(d),
            None => d,
        });
    };
    // 取最早需要醒来的任意 session
    for s in app.sessions.values() {
        if let Some(d) = single_session_repaint_strategy(s) {
            consider(d);
        }
    }
    // 顶层 toast
    if let Some(t) = &app.toast
        && !t.persistent
    {
        consider(TOAST_DURATION.saturating_sub(t.shown_at.elapsed()));
    }
    // 顶层 fixed interval
    let active_schema = app.active_session().map(|s| s.schema.clone());
    if let Some(s) = active_schema.as_ref() {
        // manifest.repaint_interval_ms > session.schema.repaint_interval_ms:
        // 用 helper 统一处理.legacy 模式 app.manifest.repaint_interval_ms = None,
        // 行为等同直接走 schema,所以无副作用.
        if let Some(interval) = effective_repaint_with_manifest(Some(&app.manifest), s) {
            if app.last_repaint_at.elapsed() >= interval {
                return Some(Duration::ZERO);
            }
            consider(interval - app.last_repaint_at.elapsed());
        }
    }
    // 全局 mtime 检查节流(跨 session 共享一次)
    consider(SCHEMA_CHECK_INTERVAL.saturating_sub(app.last_global_schema_check.elapsed()));
    next
}

/// 把聚合结果转成 eframe 的 repaint 命令.
pub fn schedule_next_repaint(app: &ConfigApp, ctx: &egui::Context) {
    match compute_next_repaint(app) {
        Some(Duration::ZERO) => ctx.request_repaint(),
        Some(d) => ctx.request_repaint_after(d),
        None => {} // 完全 idle
    }
}
