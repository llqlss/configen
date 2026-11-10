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

/// 写盘成功后收掉「保存失败」那条 persistent toast.
///
/// 「不打断未读错误」仍然成立,但**同一次保存的重试成功**正是这条错误的解决事件:
/// 不清的话界面会同时说「保存失败」和「已保存」,而成功提示还会被 `show_toast`
/// 的 persistent 守卫丢弃 —— 用户只能手动点掉一条已经过期的红条.
///
/// 只认文本完全一致的那条:`err` 是失败时存进 `last_save_error` 的原文,toast 的
/// 本体就是 `toast.save_failed` 外壳 + 这段原文.期间若被别的错误(比如 schema
/// 重载失败)替换过,那条还没有解决,不能替用户消掉.
pub fn clear_resolved_save_error(app: &mut ConfigApp, err: &str) {
    let msg = t_fmt(app.lang, "toast.save_failed", &[("err", err)]);
    if let Some(t) = &app.toast
        && t.persistent
        && t.text == msg
    {
        app.toast = None;
    }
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
    // **内容要比 `app.toast` 多活一会儿**.过期或点关闭的那一刻 `app.toast` 就成
    // `None` 了,若照着 `None` 直接 return,淡出根本没有机会发生 —— 屏幕上还是瞬切,
    // 等于白写.所以把最后画过的那条留在 egui 的临时内存里,淡出期间拿它继续画.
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
    // 它才是原先最突兀的地方.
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
            // 整块乘上淡入淡出进度 —— 底色、文字、关闭按钮一起淡,不用逐个改色.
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
/// 这里不处理 `Disconnected`:每个 session 自己持有一个 `post_save_tx` 克隆
/// (`SchemaSession` 的生命周期内不释放),只要 session 还在 map 里,通道就不可能
/// 断开.防 worker 早退的是 `spawn_plan` 里的 catch_unwind + aborted summary.
pub fn drain_post_save_summaries(app: &mut ConfigApp) {
    // 循环里借了 `app.sessions`,循环外这段借的是 `app` —— 先把语言取出来,
    // 免得两句借用在同一段代码里缠在一起.
    let lang = app.lang;
    // Phase 1:drain 所有 channel + 顺便汇总 any_post_save_pending,
    // 省掉一次单独的 sessions.values().any() 全表扫描.
    let mut summaries: Vec<PostSaveSummary> = Vec::new();
    let mut any_pending = false;
    for s in app.sessions.values_mut() {
        // 通道不会 Disconnected(原因见函数文档),所以只关心 Ok / 空.
        while let Ok(summary) = s.post_save_rx.try_recv() {
            // 遮罩只认带 blocking 的 save 计划;普通 click action 的 summary
            // 只减少总在飞数,不碰 blocking 计数.
            if summary.blocking_save {
                s.blocking_save_in_flight = s.blocking_save_in_flight.saturating_sub(1);
            }
            summaries.push(summary);
            s.post_save_in_flight = s.post_save_in_flight.saturating_sub(1);
        }
        any_pending |= s.post_save_in_flight > 0;
    }
    app.any_post_save_pending = any_pending;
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

/// 错误历史窗口里滚动区**之外**的高度:标题栏 + frame(约 46 点)、顶部
/// 「清空 / ESC 关闭」行(约 24)、分隔线,以及底部「关闭」行(约 40).
const ERRORS_FIXED_HEIGHT: f32 = 120.0;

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
    let layout = super::dialog::layout(ctx, 780.0, ERRORS_FIXED_HEIGHT);
    egui::Window::new(t_fmt(lang, "errors.title", &[("n", &total.to_string())]))
        // 标题里带着条数,`Window` 默认拿标题当 id —— 条数一变就是一个"新窗口",
        // 位置/尺寸各存一份.钉一个固定 id,窗口始终是同一扇窗.
        .id(egui::Id::unique("post_save_errors"))
        .collapsible(false)
        // 尺寸交给 `dialog::layout`:宽度钉死、高度按屏幕与内容自适应.
        // 可缩放窗口的 `desired_size` 跨帧/跨会话留存且只增不减;上一版"长命令把
        // 窗口撑到 999 点、比屏幕还宽、两边边缘被切"就是它和横向 `Extend` 的
        // label 一起造成的.
        .resizable(false)
        // 同帮助窗口:标题栏会撑满持久化的宽度,外框必须一起钳住.
        .max_width(layout.outer_width())
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(layout.width);
            ui.horizontal(|ui| {
                if ui.button(t(lang, "errors.clear")).clicked() {
                    clear = true;
                }
                ui.weak(t(lang, "errors.esc_hint"));
            });
            ui.separator();
            // 空列表也走 ScrollArea:底下的最小高度对"暂无错误"同样成立,窗口不会
            // 因为没内容就塌成一条.底下那个 Close 按钮在两条路上都会画到.
            egui::ScrollArea::vertical()
                // 与另外两个窗口同款:最多 `body_max_height`.
                .max_height(layout.body_max_height)
                // 横向铺满,纵向跟着内容 —— 滚动条贴窗口右缘.
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    // 最小体量写在**内容**上:`auto_shrink` 的纵向 true 会把外框
                    // 收窄到内容高度,`min_scrolled_height` 会被这一步盖掉.
                    ui.set_min_height(layout.body_min_height);
                    if total == 0 {
                        ui.weak(t(lang, "errors.empty"));
                        return;
                    }
                    for (i, err) in app.post_save_errors.iter().rev().enumerate() {
                        let num = total - i;
                        ui.group(|ui| {
                            let row_w = ui.available_width();
                            let exit_text = match err.exit_code {
                                Some(c) => format!("exit {c}"),
                                None => "spawn err".to_string(),
                            };
                            let exit_color = egui::Color32::from_rgb(200, 60, 60);

                            // origin 截断到给定宽度,全文走悬浮提示.不截的话,
                            // 横向布局里的 label 不换行,长 origin 会把命令和按钮
                            // 一起往右推出窗口.
                            let origin = |ui: &mut egui::Ui, max_w: f32| {
                                ui.scope(|ui| {
                                    ui.set_max_width(max_w);
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(format!("[{}]", err.origin)).weak(),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(&err.origin);
                                });
                            };
                            // 右侧「打开日志 + 时间」.窄屏上挪到第二行,免得和
                            // origin 抢位置.
                            let mut trailing = |ui: &mut egui::Ui| {
                                if let Some(log_path) = &err.log_path {
                                    let btn = ui.button(t(lang, "errors.open_log"));
                                    if btn.clicked() {
                                        reveal_target = Some(log_path.clone());
                                    }
                                    btn.on_hover_text(log_path.display().to_string());
                                }
                                ui.weak(format_save_time(err.at));
                            };

                            if row_w >= 420.0 {
                                // 300 点留给右边:中英文的「打开日志 + 时间」都在
                                // 150 点上下,留一倍余量.origin 最多占四成半.
                                let origin_max = ((row_w - 300.0).max(40.0)).min(row_w * 0.45);
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(format!("#{num}")).strong());
                                    origin(ui, origin_max);
                                    ui.colored_label(exit_color, exit_text);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        trailing,
                                    );
                                });
                            } else {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(format!("#{num}")).strong());
                                    origin(ui, (row_w - 120.0).max(40.0));
                                    ui.colored_label(exit_color, exit_text);
                                });
                                ui.horizontal(|ui| {
                                    ui.add_space((ui.available_width() - 140.0).max(0.0));
                                    trailing(ui);
                                });
                            }
                            // 命令单独一行:以前和 origin / 按钮挤在同一个
                            // `horizontal` 里,长命令不换行,正是窗口被撑出屏幕的
                            // 直接原因.竖排里 label 默认换行,超长命令也会折.
                            ui.add(
                                egui::Label::new(egui::RichText::new(&err.command).monospace())
                                    .wrap(),
                            );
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
            // 标题栏那个小 × 太不显眼(真机验收时"找不到怎么关"),右下角给一个
            // 带字的按钮.位置与另外两个窗口统一.
            if super::dialog::close_footer(ui, lang) {
                close = true;
            }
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

    /// 跑一帧,返回这一帧画了几个 shape —— `render_toast` 不画时是 0.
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

    /// toast 消失要**淡出**,不是瞬切.
    ///
    /// 这一条测的是"内容比 `app.toast` 多活一会儿"那个机制:过期/点关闭的那一刻
    /// `app.toast` 就成了 `None`,若照着它直接 return,屏幕上仍是瞬切 —— 淡入淡出
    /// 写了等于没写.
    #[test]
    fn toast_fades_out_instead_of_disappearing_at_once() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        let dt = 1.0 / 60.0;
        // 时间从正数起步:`stable_dt` 是 `time - 上一帧 time`,往回拨会让它变负.
        let mut t = 10.0;

        // 第 1 帧推一条 —— 动画管理器走快路径直接给终值,所以本来就该画出来.
        show_toast(&mut app, "已保存", ToastKind::Info);
        assert!(paint(&ctx, &mut app, t) > 0, "刚推的 toast 就该画出来");

        for _ in 0..5 {
            t += dt;
            let _ = paint(&ctx, &mut app, t);
        }

        // 清掉它 —— 这就是"过期 / 点关闭"的那一刻.
        app.toast = None;
        t += dt;
        assert!(
            paint(&ctx, &mut app, t) > 0,
            "清掉之后的第一帧还该画着(淡出刚开始),实测已经不画了 —— 是瞬切"
        );

        // 0.30 s 的淡出走完之后才真的不画.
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

    /// 从来没推过 toast 时,一帧都不该画(别因为读"上一条"的内存而多画东西).
    #[test]
    fn no_toast_ever_means_nothing_is_painted() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        for i in 0..5 {
            assert_eq!(paint(&ctx, &mut app, 10.0 + f64::from(i) / 60.0), 0);
        }
    }

    /// 淡出途中又来了一条新 toast:应当**立刻回到不透明**并换成新内容,而不是
    /// 继续沿着旧的那条淡出曲线走到底.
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

        // 淡出还没走完就推新的.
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

    /// 只有一两条时也保住最小体量,长列表在窗口内滚.
    ///
    /// 历史:原来写死 `default_height(420)`,一条错误也是一块空板;后来改成贴着
    /// 内容走,又缩成 166 点。现在三个窗口共用 `dialog::layout`:内容短时保住
    /// 最小体量,内容长时到屏幕上限为止。最小体量必须写在 ScrollArea 的**内容**
    /// 上——`auto_shrink([false,true])` 会把外框收窄到内容高度,`min_scrolled_height`
    /// 在那一步会被盖掉(实测过)。
    #[test]
    fn a_short_error_history_keeps_a_comfortable_height() {
        let (_, short) = paint_history([err_at("make fmt")]);
        let (_, long) = paint_history((0..20).map(|i| err_at(&format!("cmd{i}"))));

        let short = crate::app::test_support::window_height_of(short, "「错误历史」");
        let long = crate::app::test_support::window_height_of(long, "「错误历史」");

        assert!(
            short >= 300.0,
            "只有一条错误,窗口只有 {short} 点高 —— 又缩成「小小的一个」了"
        );
        assert!(
            short < long,
            "窗口高度没跟着内容走:一条 {short} 点,20 条 {long} 点"
        );
        assert!(
            long <= 900.0 - 48.0,
            "长列表的窗口高 {long} 点,超出了 1200×900 的测试屏幕(上下要留 24 点)"
        );
    }

    /// 长命令不能把错误历史顶出屏幕.
    ///
    /// 真机上那条 action 错误的 origin/command 加起来 999 点宽,窗口在 `horizontal`
    /// 里被撑到比屏幕还宽,居中锚定导致左右同时被切,「打开日志」按钮整个跑到屏幕外.
    /// 现在 origin 截断(悬浮看全文)、command 单独一行换行,按钮留在窗口里.
    #[test]
    fn a_long_command_does_not_push_the_error_history_off_screen() {
        let mut err = err_at(
            "/Users/example/Library/SampleApp/Customize/forConfigen/shell_script/update_product_config.sh \
             --upload --part 819G-A928-K471",
        );
        err.origin = "action:product_config.确认上传成品料号".to_string();
        err.exit_code = Some(28);
        err.stderr = "curl: (28) Connection timed out after 1006 milliseconds".to_string();
        err.log_path = Some("/tmp/upload.log".into());

        let (_, rect) = paint_history([err.clone()]);
        let win = rect.expect("屏幕正中探不到错误历史窗口");
        assert!(
            win.left() >= 0.0 && win.right() <= 1200.0,
            "错误历史窗口 [{:.0}, {:.0}] 超出了 1200 点宽的屏幕",
            win.left(),
            win.right()
        );

        let rects = paint_history_rects([err]);
        let (_, btn) = rects
            .iter()
            .find(|(text, _)| text == "打开日志")
            .expect("长命令下「打开日志」按钮没画出来");
        assert!(
            btn.left() >= win.left() && btn.right() <= win.right(),
            "「打开日志」按钮 [{:.0}, {:.0}] 跑到了窗口 [{:.0}, {:.0}] 外面",
            btn.left(),
            btn.right(),
            win.left(),
            win.right()
        );
    }

    /// 旧版本把窗口撑宽后,新版本要能自己收回来.
    ///
    /// `Resize` 的 `desired_size` 跨会话留存,标题栏会按它铺满;只在内容上
    /// `set_width` 的话,窗口外框仍是旧的 900 点,边缘照样被切.
    #[test]
    fn a_stale_wide_error_history_window_shrinks_back_to_its_content_width() {
        use crate::app::test_frame::RunUiHeadless;

        let ctx = egui::Context::default();
        let input = |t: f64| egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(921.0, 611.0),
            )),
            ..Default::default()
        };

        // 模拟旧版本留下的 900 点宽窗口状态.
        for i in 0..4 {
            let _ = ctx.run_ui_headless(input(0.5 + i as f64 * 0.1), |ui| {
                egui::Window::new("seed")
                    .id(egui::Id::unique("post_save_errors"))
                    .show(ui.ctx(), |ui| {
                        ui.set_width(900.0);
                        ui.label("seed");
                    });
            });
        }

        let mut app = ConfigApp::new_for_test();
        app.post_save_errors = [err_at("make")].into_iter().collect();
        app.show_post_save_errors_window = true;
        for i in 0..4 {
            let _ = ctx.run_ui_headless(input(2.0 + i as f64 * 0.1), |ui| {
                render_post_save_errors_window(&mut app, ui.ctx());
            });
        }

        let win = ctx
            .layer_id_at(egui::pos2(921.0 / 2.0, 611.0 / 2.0))
            .and_then(|l| ctx.memory(|m| m.area_rect(l.id)))
            .expect("屏幕正中探不到错误历史窗口");
        assert!(
            win.width() <= 780.0 + 16.0 + 2.0,
            "错误历史窗口宽 {:.0} 点,没有从旧的 900 点收回到 780(+16 边框)",
            win.width()
        );
        assert!(
            win.left() >= 0.0 && win.right() <= 921.0,
            "错误历史窗口 [{:.0}, {:.0}] 超出了 921 点的屏幕",
            win.left(),
            win.right()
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
