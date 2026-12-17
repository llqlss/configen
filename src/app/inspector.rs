//! 开发者检查器窗口(View → 开发者检查器).
//!
//! 面向的问题只有改代码的人会问:「这个颜色到底解析成了什么」「这一行为什么把父 ui 撑宽了」.
//! 在这之前唯一的办法是渲一张离屏 PNG 用眼睛猜 —— 而这几个问题的答案 egui 自己就有
//! ([`egui::Context::style_ui`] / `inspection_ui` / `memory_ui`,都是公开方法、不需要 feature).
//!
//! 整个模块 `#[cfg(debug_assertions)]`:egui 的 `Style::debug` 字段本身带这个 cfg
//! (`egui-0.36/src/style.rs`),release 里根本不存在 → 不带 cfg 的 release 构建编不过.
//! 顺带也就把菜单项一并挡在产物之外.
//!
//! **不请求重绘.**检查器显示的是"当前这一帧"的状态,而它随用户的每次操作自然重绘 ——
//! 为它往 `repaint.rs` 那套精算里加一条"满帧重绘"的约束,代价远大于收益.

use eframe::egui;

use super::ConfigApp;
use crate::i18n::{Lang, t, t_fmt};

/// 渲染开发者检查器.没打开时是 no-op.
pub fn render(app: &mut ConfigApp, ctx: &egui::Context) {
    if !app.show_inspector {
        return;
    }
    let lang = app.lang;
    let mut open = true;
    egui::Window::new(t(lang, "inspector.title"))
        .open(&mut open)
        // 只设上限、按内容收缩,理由同「检查 schema」窗口(见 `modals.rs`).
        .max_height(560.0)
        .default_width(420.0)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(t(lang, "inspector.style")).strong());
                    ui.weak(t(lang, "inspector.style.tip"));
                    egui::CollapsingHeader::new("Style").show(ui, |ui| {
                        ctx.style_ui(ui, ctx.theme());
                    });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.label(egui::RichText::new(t(lang, "inspector.debug_overlay")).strong());
                    debug_overlays(lang, ctx, ui);

                    ui.add_space(6.0);
                    ui.separator();
                    ui.label(egui::RichText::new(t(lang, "inspector.repaint")).strong());
                    ui.weak(t(lang, "inspector.repaint.tip"));
                    repaint_causes(lang, ctx, ui);

                    ui.add_space(6.0);
                    ui.separator();
                    egui::CollapsingHeader::new(t(lang, "inspector.io")).show(ui, |ui| {
                        ctx.inspection_ui(ui);
                    });
                    egui::CollapsingHeader::new("Memory").show(ui, |ui| {
                        ctx.memory_ui(ui);
                    });
                });
        });
    app.show_inspector = open;
}

/// `Style::debug` 里的几个开关.
///
/// **每帧重设**:本项目每次 `apply_theme` / schema 重载 / 切 tab 都会重建整份 `Style`
/// (`src/app/mod.rs` 的 `apply_theme`),手工设进去的开关活不过下一帧.所以这里读当前值、
/// 变了才写回,而不是"开的时候设一次".
///
/// 只列这几个:`show_expand_width` 画的正是"哪个控件把父 ui 的 `max_rect` 撑宽了",
/// 对上 `ui.rs` 里 `flexible_width` 那段注释记着的老问题;另外几个同类叠加.
fn debug_overlays(lang: Lang, ctx: &egui::Context, ui: &mut egui::Ui) {
    // Copy,可以先把值拿出来再写 style,绕开 `ui.style()` 的借用.
    let mut debug = ui.style().debug;
    let before = debug;
    ui.checkbox(
        &mut debug.show_expand_width,
        t(lang, "inspector.expand_width"),
    );
    ui.checkbox(
        &mut debug.show_expand_height,
        t(lang, "inspector.expand_height"),
    );
    ui.checkbox(
        &mut debug.show_widget_hits,
        t(lang, "inspector.widget_hits"),
    );
    ui.checkbox(&mut debug.show_focused_widget, t(lang, "inspector.focused"));
    if debug != before {
        // 与 `apply_theme` 同款:两个主题槽都写,免得切主题后又变回去.
        ctx.all_styles_mut(|style| style.debug = debug);
    }
}

/// 上一趟 pass 里「谁请求了重绘」.
///
/// egui 的 `request_repaint` 带 `#[track_caller]`,记下调用点的 `file:line` 与理由 ——
/// 「为什么一直在重绘」最直接的答案就在这里.读的是**上一趟**:本趟的请求要等下一趟
/// 才汇总,而检查器看的本来就是"刚刚发生了什么".
/// 重绘原因最多占几行(含最后一行「还有 n 条」).egui 每趟可能记下十几条
/// (动画、悬停、主题重建各占一条),全画出来会把下面的段落挤出窗口 ——
/// 检查器自己不该成为"看不到底下"的原因.
const MAX_REPAINT_CAUSE_ROWS: usize = 4;

/// 把重复的请求合并成一条并计数(保持首次出现的顺序).
///
/// egui 会把同一处请求记多次(动画、主题重建每帧都请求),展示名额不该被同一条占满
/// —— 实测一帧 4 条原因里有 2 条是同一个 `src/context.rs:4570`.
fn dedup_causes(causes: &[egui::RepaintCause]) -> Vec<(&egui::RepaintCause, usize)> {
    let mut out: Vec<(&egui::RepaintCause, usize)> = Vec::new();
    for cause in causes {
        match out.iter_mut().find(|(seen, _)| {
            seen.file == cause.file && seen.line == cause.line && seen.reason == cause.reason
        }) {
            Some((_, count)) => *count += 1,
            None => out.push((cause, 1)),
        }
    }
    out
}

/// 一条原因画成一行:路径只留末两段(registry 里的绝对路径一百多字符,原样画会把
/// 窗口撑宽),理由跟在后面.
fn short_cause(cause: &egui::RepaintCause) -> String {
    let mut segs = cause.file.rsplit('/');
    let file = segs.next().unwrap_or(cause.file);
    let dir = segs.next().unwrap_or("");
    let where_ = if dir.is_empty() {
        format!("{file}:{}", cause.line)
    } else {
        format!("{dir}/{file}:{}", cause.line)
    };
    if cause.reason.is_empty() {
        where_
    } else {
        format!("{where_} {}", cause.reason)
    }
}

fn cause_label(cause: &egui::RepaintCause, count: usize) -> String {
    let short = short_cause(cause);
    if count > 1 {
        format!("{short} ×{count}")
    } else {
        short
    }
}

fn repaint_causes(lang: Lang, ctx: &egui::Context, ui: &mut egui::Ui) {
    // 上一帧的原因数每帧都在变(0 到十几条),不预留高度的话下面整段会跟着上下跳.
    // 按最多四行 small 文字留固定高度;末行之后没有 item spacing,所以首行不加它,
    // 其余行各加一个.
    let row_height = ui.text_style_height(&egui::TextStyle::Small) + ui.spacing().item_spacing.y;
    let reserved = ui.text_style_height(&egui::TextStyle::Small)
        + (MAX_REPAINT_CAUSE_ROWS - 1) as f32 * row_height;
    ui.scope(|ui| {
        ui.set_min_height(reserved);
        let causes = ctx.repaint_causes();
        if causes.is_empty() {
            ui.weak(t(lang, "inspector.repaint.none"));
            return;
        }
        let distinct = dedup_causes(&causes);
        // 超限时把最后一行让给「还有 n 条」,总共仍只占 MAX_REPAINT_CAUSE_ROWS 行.
        let shown = if distinct.len() > MAX_REPAINT_CAUSE_ROWS {
            MAX_REPAINT_CAUSE_ROWS - 1
        } else {
            distinct.len()
        };
        for (cause, count) in distinct.iter().take(shown) {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(cause_label(cause, *count))
                        .monospace()
                        .small(),
                )
                .truncate()
                .selectable(false),
            )
            .on_hover_text(cause.to_string());
        }
        if distinct.len() > MAX_REPAINT_CAUSE_ROWS {
            let hidden = &distinct[shown..];
            let hidden_text = hidden
                .iter()
                .map(|(cause, count)| cause_label(cause, *count))
                .collect::<Vec<_>>()
                .join("\n");
            ui.add(
                egui::Label::new(
                    egui::RichText::new(t_fmt(
                        lang,
                        "inspector.repaint.more",
                        &[("n", &hidden.len().to_string())],
                    ))
                    .small(),
                )
                .selectable(false),
            )
            .on_hover_text(hidden_text);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_frame::RunUiHeadless;
    use crate::app::test_support::rendered_texts;

    /// 打开时真的把三段画出来 —— 光有 `style_ui` 的调用不够,`main_loop` 里那句
    /// `if self.show_inspector` 漏掉的话屏幕上照样什么都没有.
    #[test]
    fn the_inspector_paints_all_three_sections() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        app.show_inspector = true;
        for _ in 0..2 {
            let _ = ctx.run_ui_headless(egui::RawInput::default(), |_ui| render(&mut app, &ctx));
        }
        let out = ctx.run_ui_headless(egui::RawInput::default(), |_ui| render(&mut app, &ctx));
        let joined = rendered_texts(&out.shapes).join("\n");

        for want in ["样式解析", "调试叠加", "本帧输入 / 输出", "Memory"] {
            assert!(joined.contains(want), "检查器里没有「{want}」:{joined}");
        }
        assert!(
            app.show_inspector,
            "画了一帧就把自己关掉了 —— 这个窗口会一闪而过"
        );
    }

    /// egui 会把同一处请求记多次(动画 / 主题重建每帧都请求).展示名额不该被
    /// 同一条占满 —— 实测一帧 4 条原因里就有 2 条是同一个 `src/context.rs:4570`.
    #[test]
    fn repeated_repaint_causes_collapse_into_one_row() {
        let same = || egui::RepaintCause {
            file: "src/app/x.rs",
            line: 7,
            reason: "anim".into(),
        };
        let three = [same(), same(), same()];
        let merged = dedup_causes(&three);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].1, 3);

        let other = egui::RepaintCause {
            file: "src/app/x.rs",
            line: 8,
            reason: "anim".into(),
        };
        let pair = [same(), other];
        assert_eq!(dedup_causes(&pair).len(), 2);
    }

    /// 没打开时一帧都不画,而且不会把开关自己打开.
    #[test]
    fn a_closed_inspector_paints_nothing() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        let out = ctx.run_ui_headless(egui::RawInput::default(), |_ui| render(&mut app, &ctx));
        assert!(rendered_texts(&out.shapes).is_empty());
        assert!(!app.show_inspector, "关着的检查器被渲染路径自己打开了");
    }

    /// 「为什么一直在重绘」是这个窗口该回答的问题之一.egui 0.37 的
    /// `Context::repaint_causes` 记着**上一趟 pass** 的请求来源(`#[track_caller]`
    /// 记下的 file:line),检查器把它摆出来.
    #[test]
    fn the_inspector_lists_the_previous_pass_repaint_causes() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        app.show_inspector = true;
        // 头两趟:布局稳定 + 在**上一趟**留下一条「本文件请求了重绘」的记录.
        // 检查器读的是上一趟的 `prev_causes`,所以断言要等第三趟.
        for _ in 0..2 {
            let _ = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
                ui.ctx().request_repaint();
                render(&mut app, &ctx);
            });
        }
        let out = ctx.run_ui_headless(egui::RawInput::default(), |_ui| render(&mut app, &ctx));
        let joined = rendered_texts(&out.shapes).join("\n");
        assert!(
            joined.contains("inspector.rs"),
            "重绘原因里应指出请求来自哪个文件:{joined}"
        );
    }

    /// 「重绘原因」的行数逐帧在变时,下面的「本帧输入 / 输出」不能跟着上下跳.
    #[test]
    fn the_repaint_causes_block_keeps_a_constant_height() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        app.show_inspector = true;
        let mut tops = Vec::new();
        let mut counts = std::collections::BTreeSet::new();
        // 每个闭包里的调用点各占一行,所以 take(i) 能造出 i 条不同的原因.
        let request: [fn(&egui::Context); 8] = [
            |ctx| ctx.request_repaint(),
            |ctx| ctx.request_repaint(),
            |ctx| ctx.request_repaint(),
            |ctx| ctx.request_repaint(),
            |ctx| ctx.request_repaint(),
            |ctx| ctx.request_repaint(),
            |ctx| ctx.request_repaint(),
            |ctx| ctx.request_repaint(),
        ];
        for i in 0..12 {
            let out = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
                for request in request.iter().take(i % request.len()) {
                    request(ui.ctx());
                }
                render(&mut app, &ctx);
            });
            let tops_this_frame = crate::app::test_support::rendered_text_tops(&out.shapes);
            if let Some(top) = crate::app::test_support::top_of(&tops_this_frame, "本帧输入 / 输出")
            {
                let count = dedup_causes(&ctx.repaint_causes()).len();
                counts.insert(count);
                if count > MAX_REPAINT_CAUSE_ROWS {
                    let joined = rendered_texts(&out.shapes).join("\n");
                    assert!(
                        joined.contains("还有"),
                        "超限时应显示「还有 n 条」:{joined}"
                    );
                }
                tops.push((i, top));
            }
        }
        assert!(counts.len() > 1, "测试应覆盖不同的原因条数:{counts:?}");
        assert!(
            counts.iter().any(|&n| n > MAX_REPAINT_CAUSE_ROWS),
            "测试应覆盖溢出帧:{counts:?}"
        );
        let expected = tops[0].1;
        for (i, top) in tops {
            assert_eq!(
                top, expected,
                "第 {i} 帧条数变了(见 counts={counts:?}),「本帧输入 / 输出」的 top 从 {expected} 变成了 {top}"
            );
        }
    }
}
