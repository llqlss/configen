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

use crate::i18n::{t, t_fmt};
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

/// toast 淡入 / 淡出时长(秒).
///
/// 淡出比淡入长:消失是最容易"没看见就没了"的一步 —— 错误提示刚读完一半就没了,
/// 比一开始画得慢一点糟得多.
const TOAST_FADE_IN_SECS: f32 = 0.15;
const TOAST_FADE_OUT_SECS: f32 = 0.30;

/// 渲染顶层 toast 框.无 toast 且淡出已走完时是 no-op.
pub fn render_toast(app: &mut ConfigApp, ctx: &egui::Context) {
    // **内容要比 `app.toast` 多活一会儿**。过期或点关闭的那一刻 `app.toast` 就成
    // `None` 了,若照着 `None` 直接 return,淡出根本没有机会发生 —— 屏幕上还是瞬切,
    // 等于白写。所以把最后画过的那条留在 egui 的临时内存里,淡出期间拿它继续画。
    let last_id = egui::Id::unique("configen_toast_last");
    // 叫 `toast` 而不是 `t`:本模块 import 了文案函数 `t()`,同名会让下面那句
    // `t(app.lang, ...)` 解析成对这个结构体的调用.
    let Some(toast) = app
        .toast
        .clone()
        .or_else(|| ctx.data(|d| d.get_temp::<Toast>(last_id)))
    else {
        return;
    };
    if app.toast.is_some() {
        ctx.data_mut(|d| d.insert_temp(last_id, toast.clone()));
    }

    // 注意 egui 动画管理器的**快路径**:某个 id 第一次出现时直接返回终值,所以
    // 打开应用后的**第一条** toast 不会淡入(之后每一条都会).这与侧边栏选中行首次
    // 不淡入是同一回事,是 egui 的既定行为,没有绕的必要 —— 而"消失"那一步每次都有,
    // 它才是原先最突兀的地方。
    let visible = app.toast.is_some();
    let secs = if visible {
        TOAST_FADE_IN_SECS
    } else {
        TOAST_FADE_OUT_SECS
    };
    // `motion.easing` 也要喂进来 —— 和字段 hover、侧边栏选中行一样,这也是
    // configen 自己插值的动画,而 `animate_bool_with_time` 内部是**线性**的.
    // 不写 `easing` 时是 `Linear`,与加这段之前逐帧一致,零回归.
    let easing = app
        .active_or_legacy_session()
        .map(|s| s.schema.motion_config().easing_kind())
        .unwrap_or(crate::schema::EasingKind::Linear);
    let opacity = easing.apply(ctx.animate_bool_with_time(
        egui::Id::unique("configen_toast_fade"),
        visible,
        secs,
    ));
    if opacity <= 0.0 {
        return;
    }

    let fill = toast.background.unwrap_or_else(|| match toast.kind {
        ToastKind::Success => egui::Color32::from_rgb(40, 160, 80),
        ToastKind::Error => egui::Color32::from_rgb(200, 60, 60),
        ToastKind::Info => egui::Color32::from_rgb(60, 100, 180),
    });
    let max_w = (ctx.viewport_rect().width() - 40.0).max(200.0);
    egui::Area::new(egui::Id::unique("configen_toast"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -40.0))
        .show(ctx, |ui| {
            ui.set_max_width(max_w);
            // 整块乘上淡入淡出进度 —— 底色、文字、关闭按钮一起淡,不用逐个改色。
            ui.set_opacity(opacity);
            egui::Frame::popup(ui.style())
                .fill(fill)
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(&toast.text).color(egui::Color32::WHITE));
                    });
                    if toast.persistent {
                        // 关闭口单独一行、贴 toast 右缘:原来跟在正文末尾的 "X" 太不显眼.
                        // 行宽取正文已经占出来的宽度,不能用 `with_layout` 直接铺开 ——
                        // 那会把整个 toast 撑满屏幕宽度.
                        let row_w = ui.min_rect().width();
                        ui.allocate_ui_with_layout(
                            egui::vec2(row_w, 0.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                // 0.37 的按钮即使 frame(false) 也保留 button_padding.x,
                                // 会让文字离右缘 8px;这里只去水平内边距,保持贴边.
                                ui.spacing_mut().button_padding.x = 0.0;
                                let close_btn = egui::Button::new(
                                    egui::RichText::new(t(app.lang, "common.close"))
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .frame(false)
                                .fill(egui::Color32::TRANSPARENT);
                                if ui.add(close_btn).clicked() {
                                    app.toast = None;
                                }
                            },
                        );
                    }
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
///   `post_save_in_flight > 0` 与一个永远不会到的 summary,
///   `post_save.blocking = true` 的 session 因此永久 UI 锁定.
pub fn drain_post_save_summaries(app: &mut ConfigApp) {
    // 循环里借了 `app.sessions`,循环外这段借的是 `app` —— 先把语言取出来,
    // 免得两句借用在同一段代码里缠在一起.
    let lang = app.lang;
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
                    s.post_save_in_flight = s.post_save_in_flight.saturating_sub(1);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    // 后台线程已死(panic / 提前退出 / spawn 失败).
                    // 清在飞计数并补发一条 "未知" summary 让 UI 端能解锁 blocking.
                    // 通道断开 = 所有 tx clone 都已 drop,即在飞任务一条都不会再回来.
                    if s.post_save_in_flight > 0 {
                        disconnects += 1;
                        summaries.push(PostSaveSummary::aborted(
                            "post_save",
                            None,
                            None,
                            None,
                            0,
                            t(lang, "errors.worker_gone"),
                        ));
                        s.post_save_in_flight = 0;
                    }
                    break;
                }
            }
        }
        any_pending |= s.post_save_in_flight > 0;
    }
    app.any_post_save_pending = any_pending;
    if disconnects > 0 {
        // 至少有一个 session 的 worker 异常断开 — 弹一条 persistent toast
        // (多个 session 共用一条,避免抖动).
        show_toast_error(
            app,
            t_fmt(
                lang,
                "errors.worker_disconnect_toast",
                &[("n", &disconnects.to_string())],
            ),
        );
    }
    // Phase 2:处理每条 summary(touch self.toast / post_save_errors)
    for summary in summaries {
        // form 模式提交后立刻关窗,toast 来不及看 —— 失败必须留一份在 stderr,
        // 并让 main 用非 0 退出码把"输出有效但 action 失败"告诉脚本调用方.
        if app.form_mode && summary.failed > 0 {
            if let Some(form) = &app.form_slot {
                form.action_failed
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
            crate::cli::report_form_action_failure(
                &summary.origin,
                summary.failed,
                summary.total,
                summary
                    .first_failure
                    .as_deref()
                    .unwrap_or(t(lang, "errors.unknown")),
            );
        }
        apply_summary_toast(app, &summary);
    }
}

/// 后台汇总转 toast:
/// - 失败:始终覆盖当前 toast(persistent=true 的红色错误优先级最高),并入错误历史
/// - 成功:仅当当前 toast 不是 persistent(错误 toast)时才覆盖,避免打断用户未确认的错误
pub fn apply_summary_toast(app: &mut ConfigApp, summary: &PostSaveSummary) {
    let lang = app.lang;
    if summary.failed > 0 {
        let detail = summary
            .first_failure
            .as_deref()
            .unwrap_or(t(lang, "errors.unknown"));
        let msg = truncate_for_log(
            &t_fmt(
                lang,
                "errors.failed_summary",
                &[
                    ("origin", &summary.origin),
                    ("failed", &summary.failed.to_string()),
                    ("total", &summary.total.to_string()),
                    ("detail", detail),
                ],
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
        if app.toast.as_ref().is_some_and(|toast| toast.persistent) {
            return;
        }
        let text = summary
            .success_text
            .clone()
            .unwrap_or_else(|| t_fmt(lang, "errors.action_done", &[("label", label)]));
        let bg = summary.success_background.as_deref().and_then(parse_color);
        app.toast = Some(build_toast(text, ToastKind::Success, false, bg));
    }
}

/// 渲染 post_save 错误历史窗口.
pub fn render_post_save_errors_window(app: &mut ConfigApp, ctx: &egui::Context) {
    let lang = app.lang;
    let total = app.post_save_errors.len();
    let mut open = true;
    let mut clear = false;
    // 右下角那个 Close.不能直接写 `open = false` —— `.open(&mut open)` 已经把
    // `open` 借走了,闭包里再碰它就是二次可变借用.
    let mut close = false;
    let mut reveal_target: Option<std::path::PathBuf> = None;
    egui::Window::new(t_fmt(lang, "errors.title", &[("n", &total.to_string())]))
        .collapsible(false)
        .resizable(true)
        .default_width(720.0)
        // **高度只设上限,不设默认值**.
        //
        // `Window` 的 `Resize` 对可缩放的窗口取 `desired_size = 默认高度.max(内容高度)`,
        // 而且这个值会跨帧留存 —— 所以 `default_height(420)` 的效果是"永远至少 420 点高",
        // 哪怕只有一条 `(暂无错误)`.宽度不受影响:它取的是内容的宽度,这正是我们想要的.
        //
        // 同一处写法的另一个实例是「检查 schema」窗口(见 `app::modals`),那边有渲染
        // 测试盯着高度;这里补了一条同形的.
        .max_height(520.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button(t(lang, "errors.clear")).clicked() {
                    clear = true;
                }
                ui.weak(t(lang, "errors.esc_hint"));
            });
            ui.separator();
            // 分支而不是提前 `return`:底下那个 Close 按钮是**唯一**显眼的关闭口,
            // 空列表这条路上漏掉它,窗口就只剩下标题栏那个小 × 可点 —— 正是这次
            // 要修的东西.
            if total == 0 {
                ui.weak(t(lang, "errors.empty"));
            } else {
                egui::ScrollArea::vertical()
                    // 高度自适应(第二项 `true`):配合 `max_height`,几条错误时窗口
                    // 贴着内容,多了才撑到上限并滚动.写成 `false` 会让它撑满可用高度,把
                    // 上面那句"不设默认高度"整个抵消掉 —— 两处必须一起改.
                    .auto_shrink([false, true])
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
                                    ui.colored_label(
                                        egui::Color32::from_rgb(200, 60, 60),
                                        exit_text,
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if let Some(log_path) = &err.log_path {
                                                let btn = ui.button(t(lang, "errors.open_log"));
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
            }
            // 标题栏那个小 × 太不显眼(真机验收时"找不到怎么关"),右下角给一个
            // 带字的按钮.右对齐是这类"确认型"窗口的惯例位置.
            //
            // 右对齐用 `add_space` 挪,不用 `with_layout(right_to_left)`:后者放在
            // `ScrollArea` 后面会把窗口撑高到 420 点(实测:一条错误也从 117 变 420,
            // 上面那条"贴着内容"的断言正是盯着这个的).
            ui.separator();
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 64.0).max(0.0));
                if ui.button(t(lang, "common.close")).clicked() {
                    close = true;
                }
            });
        });
    if close {
        open = false;
    }
    if let Some(path) = reveal_target
        && let Err(e) = crate::io::reveal_in_file_manager(&path)
    {
        show_toast_error(
            app,
            t_fmt(lang, "errors.reveal_failed", &[("err", &e.to_string())]),
        );
    }
    if clear {
        app.post_save_errors.clear();
    }
    app.show_post_save_errors_window = open;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_frame::RunUiHeadless;

    /// 跑一帧,返回这一帧画了几个 shape —— `render_toast` 不画时是 0。
    fn paint(ctx: &egui::Context, app: &mut ConfigApp, t: f64) -> usize {
        let input = egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        ctx.run_ui_headless(input, |ui| render_toast(app, ui.ctx()))
            .shapes
            .len()
    }

    /// toast 消失要**淡出**,不是瞬切。
    ///
    /// 这一条测的是"内容比 `app.toast` 多活一会儿"那个机制:过期/点关闭的那一刻
    /// `app.toast` 就成了 `None`,若照着它直接 return,屏幕上仍是瞬切 —— 淡入淡出
    /// 写了等于没写。
    #[test]
    fn toast_fades_out_instead_of_disappearing_at_once() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        let dt = 1.0 / 60.0;
        // 时间从正数起步:`stable_dt` 是 `time - 上一帧 time`,往回拨会让它变负。
        let mut t = 10.0;

        // 第 1 帧推一条 —— 动画管理器走快路径直接给终值,所以本来就该画出来。
        show_toast(&mut app, "已保存", ToastKind::Info);
        assert!(paint(&ctx, &mut app, t) > 0, "刚推的 toast 就该画出来");

        for _ in 0..5 {
            t += dt;
            let _ = paint(&ctx, &mut app, t);
        }

        // 清掉它 —— 这就是"过期 / 点关闭"的那一刻。
        app.toast = None;
        t += dt;
        assert!(
            paint(&ctx, &mut app, t) > 0,
            "清掉之后的第一帧还该画着(淡出刚开始),实测已经不画了 —— 是瞬切"
        );

        // 0.30 s 的淡出走完之后才真的不画。
        for _ in 0..25 {
            t += dt;
            let _ = paint(&ctx, &mut app, t);
        }
        t += dt;
        assert_eq!(
            paint(&ctx, &mut app, t),
            0,
            "淡出早该走完,却还在画 —— 内容一直留着不放"
        );
    }

    /// 从来没推过 toast 时,一帧都不该画(别因为读"上一条"的内存而多画东西)。
    #[test]
    fn no_toast_ever_means_nothing_is_painted() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        for i in 0..5 {
            assert_eq!(paint(&ctx, &mut app, 10.0 + f64::from(i) / 60.0), 0);
        }
    }

    /// 淡出途中又来了一条新 toast:应当**立刻回到不透明**并换成新内容,而不是
    /// 继续沿着旧的那条淡出曲线走到底。
    #[test]
    fn a_new_toast_while_fading_out_comes_back_to_full() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        let dt = 1.0 / 60.0;
        let mut t = 10.0;

        show_toast(&mut app, "旧", ToastKind::Info);
        for _ in 0..5 {
            t += dt;
            let _ = paint(&ctx, &mut app, t);
        }
        app.toast = None;
        t += dt;
        let _ = paint(&ctx, &mut app, t);

        // 淡出还没走完就推新的。
        show_toast(&mut app, "新", ToastKind::Success);
        for _ in 0..20 {
            t += dt;
            let _ = paint(&ctx, &mut app, t);
        }
        assert!(
            paint(&ctx, &mut app, t + dt) > 0,
            "淡出途中推的新 toast 被打断了 —— 它不该继承上一条的淡出进度"
        );
    }

    /// 常驻错误 toast 的关闭口是**带字的「关闭」**,在正文下方靠右.
    ///
    /// 原先的 "X" 跟在正文末尾 —— 正文一换行,它就跑到行的中间去了,真机上不好找.
    #[test]
    fn a_persistent_toast_has_a_labelled_close_button_at_the_bottom_right() {
        use crate::app::test_support::{click_label, rendered_text_rects};

        let close_label = t(crate::i18n::Lang::Zh, "common.close");
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        show_toast_error(&mut app, "make test 失败");
        let input = |t: f64| egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui_headless(input(1.0), |ui| render_toast(&mut app, ui.ctx()));
        let out = ctx.run_ui_headless(input(1.1), |ui| render_toast(&mut app, ui.ctx()));
        let rects = rendered_text_rects(&out.shapes);
        let close = rects
            .iter()
            .find(|(text, _)| text == close_label)
            .expect("常驻 toast 上没有「关闭」按钮")
            .1;
        let body = rects
            .iter()
            .find(|(text, _)| text.contains("make test"))
            .expect("正文没画出来")
            .1;
        assert!(close.center().y > body.bottom(), "关闭按钮还在正文那一行");
        assert!(
            close.right() >= body.right() - 1.0,
            "关闭按钮没靠右:关闭右缘 x={} / 正文右缘 x={}",
            close.right(),
            body.right()
        );

        // 点了真能关.
        let mut app = ConfigApp::new_for_test();
        show_toast_error(&mut app, "make test 失败");
        let _ = click_label(|ctx| render_toast(&mut app, ctx), close_label);
        assert!(app.toast.is_none(), "点了「关闭」toast 还在");
    }

    /// 跑两帧画一次「错误历史」,返回(画出来的文字, 窗口外框).
    fn paint_history(
        errors: impl IntoIterator<Item = crate::io::PostSaveError>,
    ) -> (Vec<String>, Option<egui::Rect>) {
        use crate::app::test_support::paint_two_frames;

        let mut app = ConfigApp::new_for_test();
        app.post_save_errors = errors.into_iter().collect();
        app.show_post_save_errors_window = true;
        paint_two_frames(|ctx| render_post_save_errors_window(&mut app, ctx))
    }

    /// 跑两帧,返回第二帧画出来的文字矩形 —— 要比较两个控件位置时用
    /// ([`paint_history`] 只给文字和外框).
    fn paint_history_rects(
        errors: impl IntoIterator<Item = crate::io::PostSaveError>,
    ) -> Vec<(String, egui::Rect)> {
        use crate::app::test_support::rendered_text_rects;

        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        app.post_save_errors = errors.into_iter().collect();
        app.show_post_save_errors_window = true;
        let input = |t: f64| egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1200.0, 900.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui_headless(input(1.0), |ui| {
            render_post_save_errors_window(&mut app, ui.ctx());
        });
        let out = ctx.run_ui_headless(input(1.1), |ui| {
            render_post_save_errors_window(&mut app, ui.ctx());
        });
        rendered_text_rects(&out.shapes)
    }

    fn err_at(command: &str) -> crate::io::PostSaveError {
        crate::io::PostSaveError {
            origin: "post_save".to_string(),
            command: command.to_string(),
            exit_code: Some(1),
            stderr: String::new(),
            stdout: String::new(),
            at: std::time::SystemTime::UNIX_EPOCH,
            log_path: None,
        }
    }

    /// 错误历史窗口真的把条目画出来.
    ///
    /// 这个窗口此前**一条渲染测试都没有** —— `main_loop` 里那句调用漏掉、或者某条
    /// 内容的画法写错,都没有任何无头手段能发现.
    #[test]
    fn the_error_history_window_paints_its_entries() {
        use crate::app::test_support::shows;

        let (texts, _) = paint_history(vec![err_at("make fmt"), err_at("make test")]);
        assert!(shows(&texts, "make fmt"), "第一条没画出来:{texts:?}");
        assert!(shows(&texts, "make test"), "第二条没画出来:{texts:?}");
        assert!(
            shows(&texts, "共 2 条"),
            "标题里没带上条数 —— 窗口标题是关掉重开后唯一的条数来源:{texts:?}"
        );

        let (empty, _) = paint_history(Vec::new());
        assert!(shows(&empty, "暂无错误"), "{empty:?}");
    }

    /// 只有一两条时,窗口要贴着内容,别留一大片空白.
    ///
    /// `Window` 的 `Resize` 对可缩放窗口取 `desired_size = 默认高度.max(内容高度)`
    /// 且跨帧留存 —— 原来写死的 `default_height(420)` 于是成了"永远至少 420 点高",
    /// 配一行错误就是一块空板.
    ///
    /// 用**一条**错误,不能用空历史:空那条压根不经过 ScrollArea(内容只有一行
    /// `(暂无错误)`),而撑高的正是 ScrollArea —— 拿空的那份测,改不改都是绿的
    /// (实测踩到过,和「检查 schema」窗口是同一个坑).
    #[test]
    fn a_short_error_history_does_not_leave_a_tall_empty_window() {
        let (_, short) = paint_history([err_at("make fmt")]);
        let (_, long) = paint_history((0..20).map(|i| err_at(&format!("cmd{i}"))));

        let short = crate::app::test_support::window_height_of(short, "「错误历史」");
        let long = crate::app::test_support::window_height_of(long, "「错误历史」");

        assert!(
            short < 200.0,
            "只有一条错误,窗口却高 {short} 点 —— 底下全是空白(原来高 420 点)"
        );
        assert!(
            short < long,
            "窗口高度没跟着内容走:一条 {short} 点,20 条 {long} 点"
        );
    }

    /// 点「清空」真的把错误清掉,而不是只画了个按钮.
    ///
    /// 这是一条**破坏性**动作,而且是这个窗口里唯一改数据的入口:按钮画出来、点了没
    /// 反应的话,用户会以为清掉了 —— 下次保存再看,"早就清掉的"错误还在那儿,
    /// 越看越奇怪.按文字断言完全看不出来(「清空」两个字照样画着).
    #[test]
    fn clicking_clear_wipes_the_error_history() {
        let mut app = ConfigApp::new_for_test();
        app.post_save_errors = [err_at("make fmt")].into_iter().collect();
        app.show_post_save_errors_window = true;

        let _ = crate::app::test_support::click_label(
            |ctx| render_post_save_errors_window(&mut app, ctx),
            "清空",
        );

        assert!(
            app.post_save_errors.is_empty(),
            "点了「清空」错误还在:{} 条",
            app.post_save_errors.len()
        );
    }

    /// 关掉「错误历史」的口子是右下角那个**带字的** Close.
    ///
    /// 此前唯一的口子是标题栏上那个小 ×(窗口里那句提示还写着"点 X 或 ESC 关闭"),
    /// 而命令行失败给的是红字 + 一屏 stderr —— 真机上找不到怎么关.位置也钉一下:
    /// 混进顶上那行、跟「清空」并排,就又变回一个小按钮了.
    #[test]
    fn the_error_history_has_a_close_button_at_the_bottom_right() {
        use crate::app::test_support::center_of_label;

        let rects = paint_history_rects([err_at("make fmt")]);
        // 按 key 取,不按字面量 —— 文案搬进 locales 之后,写死「Close」等于把这条
        // 测试钉在某个语言的某个译法上(而它想说的是"右下角有个带字的关闭按钮").
        let close = center_of_label(&rects, t(crate::i18n::Lang::Zh, "common.close"))
            .expect("没有 Close 按钮");
        let clear = center_of_label(&rects, t(crate::i18n::Lang::Zh, "errors.clear"))
            .expect("没有 清空 按钮");

        assert!(
            close.y > clear.y,
            "Close 跑到顶上那行去了:Close y={} / 清空 y={}",
            close.y,
            clear.y
        );
        assert!(
            close.x > clear.x,
            "Close 不在右边:Close x={} / 清空 x={}",
            close.x,
            clear.x
        );
    }

    /// 点 Close 真的关掉窗口.空列表那条也要走一遍 —— 那里原本是从 `total == 0`
    /// 提前 `return` 的,按钮写在后面就只剩标题栏那个小 × 了.
    #[test]
    fn clicking_close_dismisses_the_error_history() {
        use crate::app::test_support::click_label;

        for errors in [vec![err_at("make fmt")], Vec::new()] {
            let mut app = ConfigApp::new_for_test();
            app.post_save_errors = errors.into_iter().collect();
            app.show_post_save_errors_window = true;

            // 按钮没画出来的话 `click_label` 自己就 panic 了,不用另写一条断言.
            let _ = click_label(
                |ctx| render_post_save_errors_window(&mut app, ctx),
                t(crate::i18n::Lang::Zh, "common.close"),
            );

            assert!(!app.show_post_save_errors_window, "点了 Close 窗口还开着");
        }
    }
}
