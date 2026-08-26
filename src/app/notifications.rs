//! 顶层 toast 与 post_save 编排.
//!
//! 所有"显示/清除一条 toast"和"消化后台 post_save 汇总、写入错误历史"
//! 都在这里汇总.`ConfigApp` 上的 toast / post_save_errors / show_post_save_errors_window
//! 字段保持原位(避免拆 struct),本模块以 free function 形式操作它们,便于:
//! - 单测覆盖(不依赖 `ConfigApp` 实例构造)
//! - 内部代码路径一目了然(toast 三条 / post_save 三条)
//!
//! 与 `repaint.rs` 风格保持一致:模块文档列出职责边界.

use std::time::Instant;

use eframe::egui;

use crate::io::{PostSaveSummary, truncate_for_log};
use crate::schema::parse_color;

use super::{ConfigApp, TOAST_DURATION, Toast, ToastKind, format_save_time};

/// 错误历史最大保留条数.超出时按 FIFO 丢弃最早条目.
pub const POST_SAVE_ERROR_LIMIT: usize = 50;

// =============================================================================
// Toast — 顶层唯一 toast 槽(persistent 错误优先级最高)
// =============================================================================

/// 构造一个 Toast(统一设置 shown_at 等公共字段).
fn build_toast(
    text: impl Into<String>,
    kind: ToastKind,
    persistent: bool,
    background: Option<egui::Color32>,
) -> Toast {
    Toast {
        text: text.into(),
        kind,
        shown_at: Instant::now(),
        persistent,
        background,
    }
}

/// 推一条普通 toast.若当前已有 persistent 错误 toast,则本次调用直接丢弃,
/// 避免成功消息打断用户尚未确认的失败提示.
pub fn show_toast(app: &mut ConfigApp, text: impl Into<String>, kind: ToastKind) {
    if let Some(existing) = &app.toast
        && existing.persistent
    {
        return;
    }
    app.toast = Some(build_toast(text, kind, false, None));
}

/// 推一条带自定义背景色的 toast(覆盖默认 kind 配色).同样遵守 persistent 规则.
pub fn show_toast_with_bg(
    app: &mut ConfigApp,
    text: impl Into<String>,
    kind: ToastKind,
    background: Option<egui::Color32>,
) {
    app.toast = Some(build_toast(text, kind, false, background));
}

/// 推一条红色错误 toast(persistent=true,需用户主动关闭).
/// 与普通 toast 不同:**总是替换**当前 toast,即便之前是另一个错误
/// (LRU 替换,确保最新错误能及时被看到).
pub fn show_toast_error(app: &mut ConfigApp, text: impl Into<String>) {
    app.toast = Some(build_toast(text, ToastKind::Error, true, None));
}

/// 按 duration 过期非 persistent toast.persistent 错误 toast 不会自动消失.
pub fn expire_toast_if_needed(app: &mut ConfigApp) {
    if let Some(t) = &app.toast
        && !t.persistent
        && t.shown_at.elapsed() >= TOAST_DURATION
    {
        app.toast = None;
    }
}

/// 渲染顶层 toast 框.无 toast 时是 no-op.
pub fn render_toast(app: &mut ConfigApp, ctx: &egui::Context) {
    let Some(t) = app.toast.clone() else {
        return;
    };
    let fill = t.background.unwrap_or_else(|| match t.kind {
        ToastKind::Success => egui::Color32::from_rgb(40, 160, 80),
        ToastKind::Error => egui::Color32::from_rgb(200, 60, 60),
        ToastKind::Info => egui::Color32::from_rgb(60, 100, 180),
    });
    let max_w = (ctx.viewport_rect().width() - 40.0).max(200.0);
    egui::Area::new(egui::Id::new("configen_toast"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -40.0))
        .show(ctx, |ui| {
            ui.set_max_width(max_w);
            egui::Frame::popup(ui.style())
                .fill(fill)
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(&t.text).color(egui::Color32::WHITE));
                        if t.persistent {
                            ui.add_space(8.0);
                            let close_btn = egui::Button::new(
                                egui::RichText::new("X")
                                    .strong()
                                    .color(egui::Color32::from_rgb(255, 255, 255)),
                            )
                            .frame(false)
                            .fill(egui::Color32::TRANSPARENT);
                            if ui.add(close_btn).on_hover_text("关闭").clicked() {
                                app.toast = None;
                            }
                        }
                    });
                });
        });
}

// =============================================================================
// Post-save summary drain + 错误历史维护
// =============================================================================

/// 当前错误历史条数(状态栏红点用).
pub fn post_save_error_count(app: &ConfigApp) -> usize {
    app.post_save_errors.len()
}

/// 跨所有 session 的 post_save 通道 drain.
/// `any_post_save_pending` 用于 schedule_next_repaint 决定是否需要继续短轮询.
///
/// `post_save_rx` 现在也会处理 `Err(Disconnected)` 兜底:
/// - `run_post_save_blocking` 已用 catch_unwind 把 panic 转成 summary,
///   但仍存在两个会 Disconnected 的路径:`thread::spawn` 自身失败
///   (资源耗尽,JoinHandle 拿不到,closure 没运行,tx 直接 drop)和
///   串行 worker panic 后通道 Send 失败的链式 fallback.
/// - 之前 while-let-Ok 把 Disconnected 当 "Empty" 静默放过,留下
///   `post_save_task_pending = true` 与一个永远不会到的 summary,
///   `post_save.blocking = true` 的 session 因此永久 UI 锁定.
pub fn drain_post_save_summaries(app: &mut ConfigApp) {
    // Phase 1:drain 所有 channel + 顺便汇总 any_post_save_pending,
    // 省掉一次单独的 sessions.values().any() 全表扫描.
    let mut summaries: Vec<PostSaveSummary> = Vec::new();
    let mut any_pending = false;
    let mut disconnects: usize = 0;
    for s in app.sessions.values_mut() {
        // 一次循环最多消化一个 Disconnected;UI 线程下一帧继续 drain
        // 时若该 session 已重新 spawn,会走 Ok 分支正常路径.
        loop {
            match s.post_save_rx.try_recv() {
                Ok(summary) => {
                    summaries.push(summary);
                    s.post_save_task_pending = false;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    // 后台线程已死(panic / 提前退出 / spawn 失败).
                    // 清 pending 并补发一条 "未知" summary 让 UI 端能解锁 blocking.
                    if s.post_save_task_pending {
                        disconnects += 1;
                        summaries.push(PostSaveSummary {
                            origin: "post_save".to_string(),
                            action_label: None,
                            success_text: None,
                            success_background: None,
                            total: 0,
                            failed: 1,
                            first_failure: Some(
                                "post_save worker 异常断开(后台未送出结果)".to_string(),
                            ),
                            errors: Vec::new(),
                        });
                        s.post_save_task_pending = false;
                    }
                    break;
                }
            }
        }
        any_pending |= s.post_save_task_pending;
    }
    app.any_post_save_pending = any_pending;
    if disconnects > 0 {
        // 至少有一个 session 的 worker 异常断开 — 弹一条 persistent toast
        // (多个 session 共用一条,避免抖动).
        show_toast_error(
            app,
            format!("post_save 后台异常断开 {disconnects} 个 session,UI 已解锁但命令可能未执行"),
        );
    }
    // Phase 2:处理每条 summary(touch self.toast / post_save_errors)
    for summary in summaries {
        apply_summary_toast(app, &summary);
    }
}

/// 后台汇总转 toast:
/// - 失败:始终覆盖当前 toast(persistent=true 的红色错误优先级最高),并入错误历史
/// - 成功:仅当当前 toast 不是 persistent(错误 toast)时才覆盖,避免打断用户未确认的错误
pub fn apply_summary_toast(app: &mut ConfigApp, summary: &PostSaveSummary) {
    if summary.failed > 0 {
        let detail = summary.first_failure.as_deref().unwrap_or("(未知错误)");
        let msg = truncate_for_log(
            &format!(
                "{}:{}/{} 条失败(首条:{})",
                summary.origin, summary.failed, summary.total, detail
            ),
            240,
        );
        app.toast = Some(build_toast(msg, ToastKind::Error, true, None));
        for err in &summary.errors {
            app.post_save_errors.push_back(err.clone());
            if app.post_save_errors.len() > POST_SAVE_ERROR_LIMIT {
                app.post_save_errors.pop_front();
            }
        }
    } else if let Some(label) = &summary.action_label {
        // 成功 toast 不应打断未确认的错误:用户需要先看到失败原因再处理.
        if app.toast.as_ref().is_some_and(|t| t.persistent) {
            return;
        }
        let text = summary
            .success_text
            .clone()
            .unwrap_or_else(|| format!("已完成: {label}"));
        let bg = summary.success_background.as_deref().and_then(parse_color);
        app.toast = Some(build_toast(text, ToastKind::Success, false, bg));
    }
}

/// 渲染 post_save 错误历史窗口.
pub fn render_post_save_errors_window(app: &mut ConfigApp, ctx: &egui::Context) {
    let total = app.post_save_errors.len();
    let mut open = true;
    let mut clear = false;
    let mut reveal_target: Option<std::path::PathBuf> = None;
    egui::Window::new(format!("错误历史(共 {total} 条)"))
        .collapsible(false)
        .resizable(true)
        .default_width(720.0)
        .default_height(420.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("清空").clicked() {
                    clear = true;
                }
                ui.weak("点 X 或 ESC 关闭");
            });
            ui.separator();
            if total == 0 {
                ui.weak("(暂无错误)");
                return;
            }
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (i, err) in app.post_save_errors.iter().rev().enumerate() {
                        let num = total - i;
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("#{num}")).strong());
                                ui.weak(format!("[{}]", err.origin));
                                ui.label(&err.command);
                                let exit_text = match err.exit_code {
                                    Some(c) => format!("exit {c}"),
                                    None => "spawn err".to_string(),
                                };
                                ui.colored_label(egui::Color32::from_rgb(200, 60, 60), exit_text);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if let Some(log_path) = &err.log_path {
                                            let btn = ui.button("Open log");
                                            if btn.clicked() {
                                                reveal_target = Some(log_path.clone());
                                            }
                                            btn.on_hover_text(log_path.display().to_string());
                                        }
                                        ui.weak(format_save_time(err.at));
                                    },
                                );
                            });
                            if !err.stderr.is_empty() {
                                ui.label(
                                    egui::RichText::new(&err.stderr)
                                        .monospace()
                                        .color(egui::Color32::from_rgb(180, 80, 80)),
                                );
                            }
                            if !err.stdout.is_empty() {
                                ui.label(egui::RichText::new(&err.stdout).monospace().weak());
                            }
                        });
                        ui.add_space(4.0);
                    }
                });
        });
    if let Some(path) = reveal_target
        && let Err(e) = crate::io::reveal_in_file_manager(&path)
    {
        show_toast_error(app, format!("打开日志位置失败: {e}"));
    }
    if clear {
        app.post_save_errors.clear();
    }
    app.show_post_save_errors_window = open;
}
