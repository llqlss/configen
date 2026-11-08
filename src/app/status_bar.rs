//! 底部状态栏.

use super::notifications;
use super::{ConfigApp, SAVE_ERROR_COLOR, SchemaSession, UNSAVED_COLOR, format_save_time};
use crate::i18n::{Lang, t, t_fmt};
use eframe::egui;

/// 渲染底部状态栏.
pub fn render_status_bar(app: &mut ConfigApp, ui: &mut egui::Ui) {
    let is_dark = ui.visuals().dark_mode;
    let bg = if is_dark {
        egui::Color32::from_rgb(30, 30, 32)
    } else {
        egui::Color32::from_rgb(245, 245, 247)
    };

    // 语言先落地成一个 copy:下面那个闭包借的是 `app` 的不可变引用,
    // 而 `app.lang` 也是 app 的一部分.
    let lang = app.lang;

    // 收集只读快照,避免 callback 内 mut borrow
    let snapshot = app.active_or_legacy_session().map(|s| {
        let pending = s.manual_pending;
        let output_set = s.output_path.is_some();
        let status = status_summary_for(s, lang);
        (
            s.is_manual_mode(),
            s.write_debounce(),
            pending,
            output_set,
            status,
            s.schema_reload_in_progress,
            schema_lint_badge(s.lint.as_ref(), lang),
        )
    });

    // 收集"是否有 pending external reload"快照,决定要不要在状态栏多画一个按钮.
    // 这一行的开销 = 一次 HashMap 查询,可忽略.
    let active_id = app.active.clone();
    let has_pending_external = active_id
        .as_ref()
        .map(|id| app.pending_external_changes.contains_key(id))
        .unwrap_or(false);
    let action_error = app
        .active_or_legacy_session()
        .and_then(|s| s.last_action_error.clone());
    // 启动读失败且本地没有编辑时,给一个不需要重启的恢复入口.
    // 有编辑时不能重读:apply_external_overrides 会整体替换 state 并清空 undo.
    let retry_startup_read = app.active_or_legacy_session().is_some_and(|s| {
        s.startup_read_error.is_some() && s.output_path.is_some() && !s.has_unsaved_changes()
    });

    // Apply 住在右端,而它的可点性来自 snapshot —— 在 snapshot 被消费之前先取出这几格.
    // 元组里那几位在 `if let` 里用不上(它们只服务于按钮),所以下面按 `_` 忽略.
    let is_manual = snapshot.as_ref().is_some_and(|s| s.0);
    let apply_enabled = app.form_mode || snapshot.as_ref().is_some_and(|s| s.0 && s.2 && s.3);
    let apply_disabled_hint = if snapshot.as_ref().is_some_and(|s| s.3) {
        t(lang, "status.apply_disabled.no_pending")
    } else {
        t(lang, "status.apply_disabled.no_output")
    };

    egui::Frame::new()
        .fill(bg)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(err) = &action_error {
                    ui.colored_label(SAVE_ERROR_COLOR, "⚠").on_hover_text(t_fmt(
                        lang,
                        "status.action_error",
                        &[("err", err)],
                    ));
                }
                if retry_startup_read {
                    let btn = egui::Button::new(t(lang, "status.retry_startup_read"));
                    if ui
                        .add(btn)
                        .on_hover_text(t(lang, "status.retry_startup_read.hover"))
                        .clicked()
                    {
                        app.retry_startup_output_read();
                    }
                    ui.separator();
                }
                if has_pending_external {
                    // 「从磁盘重载」按钮:hover 告知用户为什么会出现这按钮.
                    let btn = egui::Button::new(t(lang, "status.reload_from_disk"));
                    if ui
                        .add(btn)
                        .on_hover_text(t(lang, "status.reload_from_disk.hover"))
                        .clicked()
                        && let Some(id) = active_id.clone()
                    {
                        // 有未保存修改时,接受外部改动会覆盖本地值并清空撤销栈:
                        // 与 reset-all 同级,先问一句。clean session 不用多一步。
                        let dirty = app
                            .sessions
                            .get(&id)
                            .is_some_and(SchemaSession::has_unsaved_changes);
                        if dirty {
                            app.pending_reload_confirm = Some(id);
                        } else {
                            app.accept_external_output_for(&id);
                        }
                    }
                    // 「保留我的」不清 state、不清 undo:只把这次外部改动标记为
                    // 已看过,并暂停自动保存到用户下一次编辑.否则用户点完之后
                    // 下一个 debounce 就把本地值写回去,按钮等于没作用.
                    let keep = egui::Button::new(t(lang, "status.keep_mine"));
                    if ui
                        .add(keep)
                        .on_hover_text(t(lang, "status.keep_mine.hover"))
                        .clicked()
                        && let Some(id) = active_id.clone()
                    {
                        app.keep_local_edits_for(&id);
                    }
                    ui.separator();
                }
                if let Some((
                    _is_manual,
                    debounce,
                    _pending,
                    _output_set,
                    (status_text, status_color),
                    reloading,
                    lint_badge,
                )) = snapshot
                {
                    // schema 重载在后台线程里跑(大 schema 要读盘 + 解析).此前这个
                    // 状态只被写入、没有任何 UI 消费 —— 用户在外部编辑器存了 schema,
                    // 界面上要等一两秒才悄悄换掉,期间没有任何迹象说明"正在重载".
                    if reloading {
                        ui.spinner();
                        ui.label(egui::RichText::new(t(lang, "status.reloading_schema")).weak());
                        ui.separator();
                    }
                    let mode_text = if is_manual {
                        t(lang, "status.mode.manual").to_string()
                    } else {
                        format!(
                            "{} ({}ms)",
                            t(lang, "status.mode.auto"),
                            debounce.as_millis()
                        )
                    };
                    ui.label(egui::RichText::new(mode_text).weak());
                    ui.separator();
                    ui.colored_label(status_color, status_text);
                    // schema 文件本身的问题.放在左端「本 session 状态」这一串的尾巴上,
                    // 与右端那个 Apply 隔开 —— 两者语义完全不同.
                    //
                    // `Label` 默认是 inert 的,这里显式 `sense` 是为了让"它可点"这件事
                    // 写在代码里,而不是靠 `interaction.selectable_labels` 那个
                    // 默认开着、但用途是"允许选中文字"的副作用 —— 哪天有人为了别的原因
                    // 关掉它,这里会跟着一起失去点击,而没有人会想到是这边的问题.
                    // (顺带也拿到了按钮式的 hover 反馈.)
                    if let Some((text, color)) = lint_badge {
                        ui.separator();
                        let badge = ui.add(
                            egui::Label::new(egui::RichText::new(text).color(color))
                                .sense(egui::Sense::click()),
                        );
                        if badge.clicked() {
                            super::modals::open_lint_window(app);
                        }
                        badge.on_hover_text(t(lang, "status.lint.tip"));
                    }
                } else {
                    ui.label(egui::RichText::new(t(lang, "status.no_session")).weak());
                }

                // post_save 错误红点:跟在 schema 诊断之后.
                // 位置换过一次 —— 它原本在右端,那里现在住着 Apply,而 Apply 是
                // **动作**、红点是**状态**,动作不该被状态挤来挤去.
                let err_count = notifications::post_save_error_count(app);
                if err_count > 0 {
                    ui.separator();
                    let label = if err_count == 1 {
                        t(lang, "status.errors.one").to_string()
                    } else {
                        format!("● {err_count} {}", t(lang, "status.errors.unit"))
                    };
                    let dot = ui.colored_label(egui::Color32::from_rgb(200, 60, 60), label);
                    if dot.clicked() {
                        app.show_post_save_errors_window = true;
                    }
                    dot.on_hover_text(t(lang, "status.errors.hover"));
                }

                // 右下角:manual 模式的 Apply.它是手动保存下最该一眼看到的动作,
                // 而左端那一串全是"现在是什么状态" —— 把它和状态混在一排里,
                // 用户要在状态文字里找那个唯一的按钮.
                if is_manual {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let apply_btn = ui.add_enabled(apply_enabled, egui::Button::new("Apply"));
                        if apply_btn.clicked() {
                            app.apply_now();
                        }
                        if !apply_enabled {
                            apply_btn.on_disabled_hover_text(apply_disabled_hint);
                        }
                    });
                }
            });
        });
}

fn status_summary_for(s: &SchemaSession, lang: Lang) -> (String, egui::Color32) {
    // 启动读 output 失败后自动保存被暂停;即使错误 toast 被关掉,状态栏也要
    // 一直显示,否则用户会以为改动仍在自动落盘.
    if let Some(err) = &s.startup_read_error {
        return (
            t_fmt(lang, "status.startup_read_failed", &[("err", err)]),
            SAVE_ERROR_COLOR,
        );
    }
    if s.has_unapplied_edits() {
        return (t(lang, "status.unsaved").to_string(), UNSAVED_COLOR);
    }
    // auto 模式 + 没有 output 路径:改动**不会**落盘,而用户以为在自动保存.
    // 用黄而不是灰 —— 它顶掉的正是下面那句 `○ 尚未保存`,而那些改动作废了.
    // 补救办法直接写在文案里,不必悬停才看得到:这一条的场景是"用户根本不知道
    // 有东西需要补救",藏起来的指引等于没有.
    //
    // 与 `manual_pending` 互补:manual 模式走的是 `apply_now` 那条路
    // (`flush_if_dirty` 对它早返回,根本不会走到置位点).
    if s.write_dropped_no_output {
        return (t(lang, "status.no_output").to_string(), UNSAVED_COLOR);
    }
    if let Some(err) = &s.last_save_error {
        let time = s
            .last_save_at
            .as_ref()
            .map(|at| format_save_time(*at))
            .unwrap_or_default();
        return (
            format!("{}({time}):{err}", t(lang, "status.save_failed")),
            SAVE_ERROR_COLOR,
        );
    }
    // 绑成 `at` 而不是历史上那个 `t`:这个模块现在从 `crate::i18n` 导入了同名函数,
    // 一个局部 `t` 会把每一处 `t(lang, …)` 变成"调用一个 Instant".
    if let Some(at) = &s.last_save_at {
        return (
            format!("{} {}", t(lang, "status.saved"), format_save_time(*at)),
            egui::Color32::from_rgb(80, 170, 80),
        );
    }
    (
        t(lang, "status.not_yet_saved").to_string(),
        egui::Color32::from_gray(140),
    )
}

/// schema 诊断指示器的文案与颜色.**有东西要说才返回 `Some`**.
///
/// 三种情况都不说,这是它能不能长期留在界面上的关键 —— 一个总在的图标很快就会
/// 变成背景噪音,而状态栏只有一行:
///
/// - `None`:没有可查的源文件(内置 schema)或还没查过 —— 与"查了,没问题"是两回事
/// - 错误和警告都为空:查了,没问题
/// - 没有激活的 session:调用方走另一条分支,这里根本不会被问到
///
/// 抽成纯函数是为了让上面这张表能**逐格穷举单测** —— 渲染测试要搭 egui 上下文、
/// 只能抽点看,而"什么时候不该出现"恰恰是这个控件最容易写错的地方.
///
/// `schema:` 前缀和 `⚠` 都是**必需的**,不是装饰:状态栏左端已经有一个
/// `● N 项错误`(说的是 post_save 命令执行失败),两者可能同时是红的.位置(左/右)、
/// 符号(`●` / `⚠`)、前缀(`schema:`)三重分开,才不会让人以为是同一件事.
fn schema_lint_badge(
    report: Option<&crate::cli::LintReport>,
    lang: Lang,
) -> Option<(String, egui::Color32)> {
    let report = report?;
    let (e, w) = (report.errors.len(), report.warnings.len());
    if e == 0 && w == 0 {
        return None;
    }
    // 数词留在这三行 `format!` 里,只有单位进表 —— 于是英文可以写 `error(s)` 而中文
    // 写「项错误」,两种语言各自成句.真正的复数规则(俄语那种)不在这条路上.
    let text = match (e, w) {
        (0, w) => format!("⚠ schema: {w} {}", t(lang, "status.lint.unit")),
        (e, 0) => format!("⚠ schema: {e} {}", t(lang, "status.errors.unit")),
        (e, w) => format!(
            "⚠ schema: {e} {} / {w} {}",
            t(lang, "status.errors.unit"),
            t(lang, "status.lint.unit")
        ),
    };
    // 只有 `warnings` 时用灰而不是黄:那一档是"能用,但有些写法没生效",
    // 拿告警色喊它会让正常的配色 / 调参工作满屏是"问题".
    // 至于和右端红点同色:位置与文案已经分得够开,而 error 就该显眼.
    let color = if e > 0 {
        egui::Color32::from_rgb(200, 60, 60)
    } else {
        egui::Color32::from_gray(140)
    };
    Some((text, color))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::LEGACY_SCHEMA_ID;
    use crate::app::test_frame::RunUiHeadless;
    use crate::app::test_support::{center_of_label, rendered_text_rects, rendered_texts, shows};
    use crate::cli::LintReport;

    /// 有错也有警告的报告 —— 渲染类断言一律喂**有内容**的样本.
    ///
    /// 空报告会让「画出来了」退化成一句恒真的空话:什么都画不出来的实现照样绿.
    fn dirty_report() -> LintReport {
        LintReport {
            errors: vec![r#"configs[0] ("a").lable 不会被读取 —— 没有这个字段名"#.to_string()],
            warnings: vec![
                r#"配置项 "a"(第 3 行) 的 color = "nope" 不是合法颜色"#.to_string(),
                r#"配置项 "b"(第 9 行) 的 align = "centre" 不是合法值"#.to_string(),
            ],
        }
    }

    fn app_with_lint(report: LintReport) -> ConfigApp {
        let mut app = ConfigApp::new_for_test();
        let id = LEGACY_SCHEMA_ID.to_string();
        app.sessions.get_mut(&id).expect("默认 session 该在").lint = Some(report);
        app
    }

    /// 三种「什么都不说」的情况逐格穷举.
    ///
    /// `None` 那格尤其要紧:内置 schema 没有源文件可查,它和「查了,没问题」
    /// 必须表现一致地**沉默**,但不能是同一个值 —— 后者在数据层是
    /// `Some(空报告)`,见 [`schema_lint_badge_counts_errors_and_warnings`].
    #[test]
    fn schema_lint_badge_is_silent_when_there_is_nothing_to_say() {
        assert!(
            schema_lint_badge(None, Lang::Zh).is_none(),
            "没有可查的源文件时不该说话"
        );
        assert!(
            schema_lint_badge(Some(&LintReport::default()), Lang::Zh).is_none(),
            "查了没问题时不该说话 —— 一个总在的图标很快就会变成背景噪音"
        );
    }

    /// 三种「有东西可说」的组合,连颜色一起钉死.
    #[test]
    fn schema_lint_badge_counts_errors_and_warnings() {
        let with = |e: usize, w: usize| LintReport {
            errors: (0..e).map(|i| format!("err {i}")).collect(),
            warnings: (0..w).map(|i| format!("warn {i}")).collect(),
        };

        let (text, color) = schema_lint_badge(Some(&with(1, 0)), Lang::Zh).expect("有 1 项错误");
        assert_eq!(text, "⚠ schema: 1 项错误");
        assert_eq!(color, egui::Color32::from_rgb(200, 60, 60), "有错误该用红");

        let (text, color) = schema_lint_badge(Some(&with(0, 2)), Lang::Zh).expect("有 2 项警告");
        assert_eq!(text, "⚠ schema: 2 项警告");
        assert_eq!(color, egui::Color32::from_gray(140), "只有警告该用灰,不喊");

        let (text, color) = schema_lint_badge(Some(&with(1, 2)), Lang::Zh).expect("两者都有");
        assert_eq!(text, "⚠ schema: 1 项错误 / 2 项警告");
        assert_eq!(color, egui::Color32::from_rgb(200, 60, 60), "有错误该用红");
    }

    /// 状态栏真的把指示器画出来了 —— 断言的是**渲染结果**,不是 `session.lint` 有没有值.
    #[test]
    fn the_status_bar_paints_the_badge_when_the_schema_has_findings() {
        let ctx = egui::Context::default();
        let mut app = app_with_lint(dirty_report());
        let _ = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_status_bar(&mut app, ui);
        });
        let out = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_status_bar(&mut app, ui);
        });
        let texts = rendered_texts(&out.shapes);
        assert!(
            shows(&texts, "⚠ schema: 1 项错误 / 2 项警告"),
            "schema 有问题却没在状态栏上画出来:{texts:?}"
        );
    }

    /// 噪音闸门:干净的报告**一个字符都不许出现**.与上一条配对才有意义 ——
    /// 单看这一条的话,一个永远不画指示器的实现也是绿的.
    #[test]
    fn a_clean_schema_paints_no_badge() {
        let ctx = egui::Context::default();
        let mut app = app_with_lint(LintReport::default());
        let _ = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_status_bar(&mut app, ui);
        });
        let out = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_status_bar(&mut app, ui);
        });
        let texts = rendered_texts(&out.shapes);
        assert!(
            !shows(&texts, "schema:"),
            "干净的 schema 上不该有指示器:{texts:?}"
        );
    }

    /// 改动没落盘这件事要**真的画在状态栏上**.
    ///
    /// 这是第 5 步唯一的出口:标志位置了却没人读,等于还是静默.
    #[test]
    fn a_dropped_write_without_an_output_path_says_so() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        app.sessions
            .get_mut(&LEGACY_SCHEMA_ID.to_string())
            .expect("默认 session 该在")
            .write_dropped_no_output = true;

        let _ = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_status_bar(&mut app, ui);
        });
        let out = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_status_bar(&mut app, ui);
        });
        let texts = rendered_texts(&out.shapes);
        assert!(
            shows(&texts, "未设置 output"),
            "改动没落盘,状态栏却什么都没说:{texts:?}"
        );
    }

    /// 噪音闸门:没发生过这事的时候,那句话**一个字符都不许出现**.
    ///
    /// 与上一条配对 —— 单看这条的话,一个永远显示"未设置 output"的实现也是绿的.
    #[test]
    fn a_session_without_a_dropped_write_does_not_show_that_line() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();

        let _ = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_status_bar(&mut app, ui);
        });
        let out = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_status_bar(&mut app, ui);
        });
        let texts = rendered_texts(&out.shapes);
        assert!(
            !shows(&texts, "未设置 output"),
            "什么都没发生却在喊\"改动不会写盘\":{texts:?}"
        );
        // 顺带钉住它顶掉的那一格还在 —— 一句普通的"还没保存过"。
        assert!(
            shows(&texts, "尚未保存"),
            "状态摘要整条都没画出来:{texts:?}"
        );
    }

    /// 点指示器要**打开窗口** —— 断言状态变了,不是"画出来了".
    ///
    /// 它钉的是 `clicked()` → `open_lint_window` 这条接线(删掉那两行就会红).
    /// **不是**钉 `.sense(Sense::click())` —— 实测把那行去掉这条测试照样过:
    /// `Label` 在默认的 `interaction.selectable_labels` 下也能收到点击.
    /// 那行是有意写死的意图声明,不是运行的必要条件,别把这条测试当成它的守卫.
    #[test]
    fn clicking_the_badge_opens_the_lint_window() {
        let ctx = egui::Context::default();
        let mut app = app_with_lint(dirty_report());
        assert!(!app.show_lint_window, "起点该是没打开的");

        let input = |t: f64, events: Vec<egui::Event>| egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1200.0, 900.0),
            )),
            events,
            ..Default::default()
        };

        let _ = ctx.run_ui_headless(input(1.0, vec![]), |ui| {
            render_status_bar(&mut app, ui);
        });
        let out = ctx.run_ui_headless(input(1.1, vec![]), |ui| {
            render_status_bar(&mut app, ui);
        });
        let at = center_of_label(
            &rendered_text_rects(&out.shapes),
            "⚠ schema: 1 项错误 / 2 项警告",
        )
        .expect("上一帧里没找到指示器 —— 没法点它");

        let btn = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let _ = ctx.run_ui_headless(
            input(
                1.2,
                vec![egui::Event::PointerMoved(at), btn(true), btn(false)],
            ),
            |ui| {
                render_status_bar(&mut app, ui);
            },
        );

        assert!(
            app.show_lint_window,
            "点了指示器却没打开「检查 schema」窗口"
        );
    }

    // -------------------------------------------------------------------------
    // 横向位置:Apply 在右端,错误红点在 schema 诊断之后
    // -------------------------------------------------------------------------

    /// 三样东西同屏时,从左到右必须是:
    /// schema 诊断 → post_save 错误红点 → (右端)Apply.
    ///
    /// 只断言"都画出来了"是不够的 —— 这次改的正是**谁在哪**:
    /// Apply 从左边那一串状态文字里搬到了右下角,红点从右端搬到了诊断之后.
    /// 文字一个不少、位置全错,`rendered_texts` 那种断言一个字都不会说.
    #[test]
    fn apply_is_rightmost_and_the_error_dot_follows_the_schema_badge() {
        use crate::app::LEGACY_SCHEMA_ID;
        use crate::io::PostSaveError;
        use crate::schema::{OutputConfig, OutputFormat, ReloadPolicy, SaveMode};

        /// 量横向位置必须先框定画布 —— 默认 RawInput 是无限视口,
        /// 「贴着右边缘」在那上面没有意义.
        const CANVAS_W: f32 = 1200.0;
        let input = |t: f64| egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(CANVAS_W, 900.0),
            )),
            ..Default::default()
        };

        let ctx = egui::Context::default();
        let mut app = app_with_lint(dirty_report());
        let id = LEGACY_SCHEMA_ID.to_string();
        {
            let s = app.sessions.get_mut(&id).expect("默认 session 该在");
            s.schema.output = Some(OutputConfig {
                path: std::path::PathBuf::from("/tmp/configen-statusbar-test/out.json"),
                create_parents: true,
                save_mode: SaveMode::Manual,
                auto_save_interval_ms: None,
                reload_policy: ReloadPolicy::None,
                format: OutputFormat::Json,
                history: false,
                history_limit: 20,
            });
            s.output_path = Some(std::path::PathBuf::from(
                "/tmp/configen-statusbar-test/out.json",
            ));
            s.manual_pending = true;
        }
        app.post_save_errors.push_back(PostSaveError {
            origin: "post_save".into(),
            command: "false".into(),
            exit_code: Some(1),
            stderr: String::new(),
            stdout: String::new(),
            at: std::time::SystemTime::now(),
            log_path: None,
        });

        let _ = ctx.run_ui_headless(input(1.0), |ui| {
            render_status_bar(&mut app, ui);
        });
        let out = ctx.run_ui_headless(input(1.1), |ui| {
            render_status_bar(&mut app, ui);
        });
        let rects = rendered_text_rects(&out.shapes);
        let x_of = |label: &str| {
            center_of_label(&rects, label)
                .unwrap_or_else(|| {
                    panic!("状态栏上没有「{label}」:{:?}", rendered_texts(&out.shapes))
                })
                .x
        };
        let x_badge = x_of("⚠ schema: 1 项错误 / 2 项警告");
        let x_dot = x_of("● 1 项错误");
        let x_apply = x_of("Apply");

        assert!(
            x_badge < x_dot,
            "post_save 错误红点该跟在 schema 诊断之后(badge {x_badge} vs dot {x_dot})"
        );
        assert!(
            x_dot < x_apply,
            "Apply 该在最右端(红点 {x_dot} vs Apply {x_apply})"
        );
        // 「右下角」不只是"在红点右边" —— 它得真的贴着窗口右缘,
        // 否则夹在中间也算是"右边",而那不是用户要的.
        assert!(
            x_apply > CANVAS_W - 60.0,
            "Apply 该贴着右边缘(画布 {CANVAS_W} 宽,它却在 {x_apply})"
        );
    }

    // -------------------------------------------------------------------------
    // 界面语言
    // -------------------------------------------------------------------------

    /// 启动读 output 失败时,状态栏必须压过普通的"未保存"提示:
    /// 这时自动保存被暂停,用户需要知道"不是等一会就会自己写下去".
    #[test]
    fn startup_read_error_takes_priority_over_unsaved_status() {
        let mut app = ConfigApp::new_for_test();
        let s = app
            .sessions
            .get_mut(LEGACY_SCHEMA_ID)
            .expect("默认 session 该在");
        s.startup_read_error = Some("解析 output JSON 失败".into());
        s.dirty = true;
        let (text, color) = status_summary_for(s, Lang::Zh);
        assert!(text.contains("自动保存已暂停"), "{text}");
        assert!(text.contains("解析 output JSON 失败"), "{text}");
        assert_eq!(color, SAVE_ERROR_COLOR);
    }

    /// 启动读失败且没有本地编辑时,状态栏给「重新读取」入口;
    /// 一旦有编辑,按钮必须消失,否则整体重读会覆盖输入.
    #[test]
    fn retry_startup_read_button_hides_when_there_are_unsaved_edits() {
        let mut app = ConfigApp::new_for_test();
        let s = app
            .sessions
            .get_mut(LEGACY_SCHEMA_ID)
            .expect("默认 session 该在");
        s.output_path = Some(std::path::PathBuf::from("/nonexistent/out.json"));
        s.startup_read_error = Some("解析 output JSON 失败".into());
        let texts = render_status_bar_texts(&mut app);
        assert!(
            texts.iter().any(|t| t.contains("重新读取")),
            "干净状态应出现重试按钮:{texts:?}"
        );

        let s = app
            .sessions
            .get_mut(LEGACY_SCHEMA_ID)
            .expect("默认 session 该在");
        s.dirty = true;
        let texts = render_status_bar_texts(&mut app);
        assert!(
            !texts.iter().any(|t| t.contains("重新读取")),
            "有未保存编辑时不应出现重试按钮:{texts:?}"
        );
    }

    /// 渲染一次状态栏,返回画出来的文字.两帧,与这一组里其余渲染断言一致.
    fn render_status_bar_texts(app: &mut ConfigApp) -> Vec<String> {
        let input = |time: f64| egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let _ = ctx.run_ui_headless(input(1.0), |ui| {
            render_status_bar(app, ui);
        });
        let out = ctx.run_ui_headless(input(1.1), |ui| {
            render_status_bar(app, ui);
        });
        rendered_texts(&out.shapes)
    }

    /// 英文界面下状态摘要是英文,而且**不留中文残字**.
    ///
    /// 配对断言:只钉「英文画出来了」的话,一个中英都画的实现照样绿 ——
    /// 而「漏改某一格」正是这么漏出去的.
    #[test]
    fn the_status_summary_follows_the_app_language() {
        let mut app = ConfigApp::new_for_test();
        app.lang = Lang::En;

        let texts = render_status_bar_texts(&mut app);
        assert!(
            shows(&texts, "Not saved yet"),
            "英文界面里状态摘要还是中文:{texts:?}"
        );
        assert!(
            !shows(&texts, "尚未保存"),
            "英文界面里还留着中文状态:{texts:?}"
        );
    }

    /// 模式文字也跟着走 —— 它和状态摘要在同一个 `if let` 里的不同分支上.
    #[test]
    fn the_mode_label_follows_the_app_language() {
        use crate::schema::{OutputConfig, OutputFormat, ReloadPolicy, SaveMode};

        let mut app = ConfigApp::new_for_test();
        app.lang = Lang::En;
        app.sessions
            .get_mut(&LEGACY_SCHEMA_ID.to_string())
            .expect("默认 session 该在")
            .schema
            .output = Some(OutputConfig {
            path: std::path::PathBuf::from("/tmp/configen-statusbar-i18n/out.json"),
            create_parents: true,
            save_mode: SaveMode::Manual,
            auto_save_interval_ms: None,
            reload_policy: ReloadPolicy::None,
            format: OutputFormat::Json,
            history: false,
            history_limit: 20,
        });

        let texts = render_status_bar_texts(&mut app);
        assert!(
            shows(&texts, "Manual mode"),
            "英文界面里模式文字还是中文:{texts:?}"
        );
        assert!(
            !shows(&texts, "手动模式"),
            "英文界面里还留着中文模式:{texts:?}"
        );
    }

    /// post_save 错误红点在英文下也是英文 —— 它是独立一格,不在摘要那个函数里.
    #[test]
    fn the_post_save_error_dot_follows_the_app_language() {
        use crate::io::PostSaveError;

        let mut app = ConfigApp::new_for_test();
        app.lang = Lang::En;
        app.post_save_errors.push_back(PostSaveError {
            origin: "post_save".into(),
            command: "false".into(),
            exit_code: Some(1),
            stderr: String::new(),
            stdout: String::new(),
            at: std::time::SystemTime::now(),
            log_path: None,
        });

        let texts = render_status_bar_texts(&mut app);
        assert!(
            shows(&texts, "● 1 error"),
            "英文界面里红点还是中文:{texts:?}"
        );
        assert!(
            !shows(&texts, "项错误"),
            "英文界面里还留着中文红点:{texts:?}"
        );
    }

    /// 诊断指示器在英文下的三种组合 —— 中文那一组见
    /// [`schema_lint_badge_counts_errors_and_warnings`].
    ///
    /// 单位(「项错误」/ "error(s)")单独占一条 key,所以两种语言各自拼出来的句子
    /// 可以不同 —— 见 `schema_lint_badge` 里那三行 `format!`.
    #[test]
    fn schema_lint_badge_follows_the_language() {
        let with = |e: usize, w: usize| LintReport {
            errors: (0..e).map(|i| format!("err {i}")).collect(),
            warnings: (0..w).map(|i| format!("warn {i}")).collect(),
        };
        let text = |e: usize, w: usize| {
            schema_lint_badge(Some(&with(e, w)), Lang::En)
                .expect("有内容")
                .0
        };

        assert_eq!(text(1, 0), "⚠ schema: 1 error(s)");
        assert_eq!(text(0, 2), "⚠ schema: 2 warning(s)");
        assert_eq!(text(1, 2), "⚠ schema: 1 error(s) / 2 warning(s)");
    }
}
