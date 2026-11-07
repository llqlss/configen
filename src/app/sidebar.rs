//! 左侧 schema 列表.
//! 多 session 模式下显示.每行点击 → 激活;右键 → 关闭/重载/移除.

use super::notifications;
use eframe::egui;

use super::{ConfigApp, ToastKind};
use crate::i18n::{t, t_fmt};
use crate::schema::EasingKind;

const SIDEBAR_ROW_HEIGHT: f32 = 48.0;
const SIDEBAR_ROW_HORIZONTAL_PADDING: f32 = 8.0;
const SIDEBAR_ROW_VERTICAL_PADDING: f32 = 4.0;
/// 状态点的半径(像素).
const DOT_RADIUS: f32 = 3.5;
/// 状态点占用的左侧宽度(像素):圆点 + 与名字的间距.名字与路径整体右移这么多.
const DOT_INSET: f32 = 14.0;

/// 渲染侧边栏.必须在 ui() 中调用,且 panel 顺序早于 CentralPanel.
pub fn render_sidebar(app: &mut ConfigApp, ui: &mut egui::Ui) {
    egui::Panel::left("configen_sidebar")
        .resizable(true)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("schema");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // lock_edits=true 时直接隐藏 + 按钮(不显示锁图标占位,保持 UI 干净).
                    if app.manifest.edits_allowed()
                        && ui
                            .button("+")
                            .on_hover_text(t(app.lang, "sidebar.add_schema"))
                            // tooltip 只是视觉提示;屏幕阅读器要的是控件名.
                            .accessible_name(t(app.lang, "sidebar.add_schema"))
                            .clicked()
                    {
                        app.add_schema_via_dialog();
                    }
                });
            });
            // 本工作区挂在哪份 manifest 上.放在 heading 与 separator **之间**:
            // 它和"工作区标题"是一层,跟下面那串"这份工作区里有哪些 schema"不是.
            //
            // 路径不归一化成 `~`:`schema:` / `output:` 两行和条目 tooltip 都是原样
            // 绝对路径,这里破例只会让"为什么单单这行带波浪号"变成新的困惑.
            //
            // 超宽时从**开头**省略路径、保留结尾(文件名才是有用的部分):
            // `Label::truncate()` 只在结尾省略,这里先用 `truncate_path_start` 把开头
            // 换掉.前缀 `manifest: ` 不动.文本变短后 egui 不再认为它 elided,所以
            // 全文 tooltip 得自己挂 —— 不再是之前那条 `show_tooltip_when_elided` 默认路径.
            let manifest_line = app.manifest_loaded_path.as_deref().map(|path| {
                let full = manifest_path_label(Some(path)).expect("path is Some");
                let path_text = path.display().to_string();
                let (shown, truncated) = super::path_actions::truncate_path_start(
                    ui,
                    "manifest: ",
                    &path_text,
                    egui::TextStyle::Small.resolve(ui.style()),
                    ui.available_width(),
                );
                (full, shown, truncated)
            });
            if let Some((full, shown, truncated)) = manifest_line {
                let response = ui.add(
                    egui::Label::new(egui::RichText::new(shown).weak().small())
                        .truncate()
                        // 不参与文字选中.与下面条目里那两行路径同款(`render_sidebar_text`)
                        // —— 默认的 `selectable_labels` 会让它变成可拖选的文本,而这是
                        // 身份标识,不是给人复制的.
                        //
                        // 这**不是** hover 的前提:实测把 sense 换成 `Sense::empty()`,
                        // 截断的 tooltip 照样出 —— `show_tooltip_when_elided` 那条路
                        // 不看 sense.
                        .selectable(false)
                        // 但**要**收点击:下面那记双击得靠它.只留 `.selectable(false)`
                        // 的话 sense 停在 `Sense::hover()`,`double_clicked()` 永远 false.
                        .sense(egui::Sense::click()),
                );
                let response = if truncated {
                    response.on_hover_text(full)
                } else {
                    response
                };
                // 只在真双击那一帧 clone:`handle_path_gesture` 要 `&mut self`,
                // 同时又要一条借用自 `self` 的路径,先把借用结束掉.
                if response.double_clicked()
                    && let Some(path) = app.manifest_loaded_path.clone()
                {
                    app.handle_path_gesture(ui, &response, &path);
                }
            }
            ui.separator();

            // 先收集 ids,以避免 borrow conflict.
            //
            // 路径取**解析后**的绝对路径,而不是条目里那个原样写法:manifest 里常见
            // `./schema.example.json`,而侧边栏的 tooltip 与双击复制共用这一份 ——
            // 相对路径复制出去没法用(粘进终端指的是那个终端的 CWD).解析口径与读盘
            // 那条完全一致,见 `ManifestEntry::resolved_path`.
            let manifest_dir = app
                .manifest_loaded_path
                .as_deref()
                .and_then(std::path::Path::parent);
            let ids: Vec<(String, String, std::path::PathBuf)> = app
                .manifest
                .schemas
                .iter()
                .map(|e| (e.id.clone(), e.name.clone(), e.resolved_path(manifest_dir)))
                .collect();

            // motion.focus_ms 是**工作区级**的「选中态过渡时长」.侧边栏里所有行共用
            // 一份 —— 高亮的是"哪个 schema 当前激活",那是工作区级的单选,只能有一个值.
            // 取 active session 的 schema:跟 `transition_ms` 在 `apply_theme` 里按
            // active session 取是同一个口径(见 docs/style-guide.md §11.6).
            //
            // `easing` 同理跟着 `focus_ms` 一起取:egui 的 `animate_bool_with_time`
            // 内部是**线性**插值,不给缓动,得自己套(与 `ui.rs` 的 hover 那条路一致).
            let (focus_secs, easing) = app
                .active_or_legacy_session()
                .map(|s| {
                    let m = s.schema.motion_config();
                    (m.focus_ms_seconds(), m.easing_kind())
                })
                .unwrap_or((0.0, EasingKind::Linear));

            egui::ScrollArea::vertical().show(ui, |ui| {
                for (id, name, path) in ids {
                    render_entry(app, ui, &id, &name, &path, focus_secs, easing);
                }
            });
        });
}

/// 侧边栏顶部那行「本工作区挂在哪份 manifest 上」的文字.
///
/// `None` → 这行整个不画.没有 manifest 文件时(legacy 模式,或启动时 4 级查找全
/// 落空)就没有"哪一份"可言 —— 画个 `manifest: (无)` 出来只会占掉本来就不宽的
/// 侧边栏,还容易被误读成"加载失败了".
///
/// 前缀不能省:侧边栏里到处都是路径,不带前缀的那行会跟某个 schema 的路径混成一片.
/// 前缀用字面 `manifest` 而不是 "工作区",是因为它标的就是这份文件本身.
fn manifest_path_label(path: Option<&std::path::Path>) -> Option<String> {
    Some(format!("manifest: {}", path?.display()))
}

fn sidebar_content_rect(row: egui::Rect) -> egui::Rect {
    row.shrink2(egui::vec2(
        SIDEBAR_ROW_HORIZONTAL_PADDING,
        SIDEBAR_ROW_VERTICAL_PADDING,
    ))
}

fn render_sidebar_text(
    ui: &mut egui::Ui,
    content_rect: egui::Rect,
    label_text: &str,
    sub_text: &str,
    name_color: egui::Color32,
    path_color: egui::Color32,
) {
    let line_height = (content_rect.height() / 2.0).max(1.0);
    let mut content_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(content_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    // 必须与父级(ScrollArea 视口)求交:set_clip_rect 是**覆盖**不是追加,
    // 只给 content_rect 会让滚动到视口外的半行文字画到状态栏上.
    content_ui.set_clip_rect(content_rect.intersect(ui.clip_rect()));
    content_ui.place(
        egui::Rect::from_min_size(
            content_rect.min,
            egui::vec2(content_rect.width(), line_height),
        ),
        // 文字是整行的视觉内容,不能成为上层命中控件,否则会拦截整行点击.
        egui::Label::new(egui::RichText::new(label_text).color(name_color))
            .truncate()
            .selectable(false)
            .sense(egui::Sense::empty()),
    );
    // 路径超出内容宽度时从**开头**省略,保留结尾:父目录成片重复,文件名才是
    // 辨认这一行的依据.全文本来就能从整行的 hover tooltip 看到,这里不必再挂.
    let (sub_shown, _) = super::path_actions::truncate_path_start(
        &content_ui,
        "",
        sub_text,
        egui::TextStyle::Body.resolve(content_ui.style()),
        content_rect.width(),
    );
    content_ui.place(
        egui::Rect::from_min_size(
            content_rect.min + egui::vec2(0.0, line_height),
            egui::vec2(content_rect.width(), content_rect.height() - line_height),
        ),
        egui::Label::new(egui::RichText::new(sub_shown).color(path_color))
            .truncate()
            .selectable(false)
            .sense(egui::Sense::empty()),
    );
}

/// 选中行背景色.
///
/// `focus_secs = 0`(没配 `motion.focus_ms`)时进度直接取 0 / 1 —— **瞬切**,
/// 与这个字段此前从未被消费时的观感完全一致,零回归.
/// `focus_secs > 0` 时交给 egui 的 `animate_bool_with_time` 在 N 秒内插值.
///
/// 插值出来的是**线性**进度,还要过一道 `easing` —— `animate_bool_with_time` 内部
/// 不做缓动,不套的话 `motion.easing` 只对字段的 hover 生效、对侧边栏这行没作用
/// (同一个配置项两处观感不同).这里与 `ui.rs` 的 hover 那条路是同一个写法.
///
/// 注意 egui `AnimationManager::animate_bool` 的首次调用是**快路径**:某个 id 第一次
/// 出现时直接返回终值,不做过渡.所以启动时已经激活的那一行不会「淡入」,这是想要的.
fn selected_row_fill(
    ui: &egui::Ui,
    id: &str,
    active: bool,
    focus_secs: f32,
    easing: EasingKind,
) -> egui::Color32 {
    let progress = if focus_secs > 0.0 {
        let raw = ui.ctx().animate_bool_with_time(
            ui.make_persistent_id(("configen_sidebar_selected", id)),
            active,
            focus_secs,
        );
        easing.apply(raw)
    } else if active {
        1.0
    } else {
        0.0
    };
    crate::ui::lerp_color32(
        egui::Color32::TRANSPARENT,
        ui.visuals().selection.bg_fill,
        progress,
    )
}

fn render_entry(
    app: &mut ConfigApp,
    ui: &mut egui::Ui,
    id: &str,
    name: &str,
    path: &std::path::Path,
    focus_secs: f32,
    easing: EasingKind,
) {
    let lang = app.lang;
    let active = app.active.as_deref() == Some(id);
    let sub_text = format!("{}", path.display());

    let row_height = SIDEBAR_ROW_HEIGHT;
    let sense = egui::Sense::click();
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), row_height), sense);

    // 选中 / 悬停 / 无 三态.
    //
    // 淡出期间(active 已 false 但进度还没到 0)继续走高亮那条分支,而不是立刻跳到
    // 悬停色 —— 否则刚被取消选中的那一行在鼠标恰好在它上面时会「啪」地跳色.
    let selected_fill = selected_row_fill(ui, id, active, focus_secs, easing);
    let bg = if active || selected_fill != egui::Color32::TRANSPARENT {
        selected_fill
    } else if response.hovered() {
        ui.visuals().widgets.hovered.bg_fill
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 4.0, bg);

    let name_color = if active {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().text_color()
    };

    // 文字只在高亮行的内容区域内布局.路径过长时从开头省略(见
    // `render_sidebar_text`),名字那行仍按 egui 默认在结尾省略.
    let marker = app.sessions.get(id).and_then(super::tab_bar::tab_marker);
    let marker_err = app.sessions.get(id).and_then(|s| s.last_save_error.clone());
    let mut content_rect = sidebar_content_rect(rect);
    if let Some(marker) = marker {
        // 与 tab 上那个点同色同义:状态栏只讲激活的 session,其余行只能靠这里看见.
        let color = match marker {
            super::tab_bar::TabMarker::SaveFailed => super::SAVE_ERROR_COLOR,
            super::tab_bar::TabMarker::Unapplied => super::UNSAVED_COLOR,
        };
        let line_height = content_rect.height() / 2.0;
        ui.painter().circle_filled(
            egui::pos2(
                content_rect.min.x + DOT_RADIUS + 1.0,
                content_rect.min.y + line_height / 2.0,
            ),
            DOT_RADIUS,
            color,
        );
        // 名字与路径整体右移,别压在圆点上.
        content_rect.min.x += DOT_INSET;
    }
    let path_color = ui.visuals().weak_text_color();
    render_sidebar_text(ui, content_rect, name, &sub_text, name_color, path_color);
    // 没有解释的圆点只能靠猜 —— 悬停提示把原因补上(路径本身也在这里).
    let response = response.on_hover_text(match marker {
        Some(super::tab_bar::TabMarker::SaveFailed) => format!(
            "{sub_text}\n{}",
            t_fmt(
                lang,
                "tab.save_failed_hint",
                &[("err", marker_err.as_deref().unwrap_or_default())]
            )
        ),
        Some(super::tab_bar::TabMarker::Unapplied) => {
            format!("{sub_text}\n{}", t(lang, "tab.unsaved_hint"))
        }
        None => sub_text.clone(),
    });

    // 双击:复制路径 / ⌘双击在文件管理器中定位.被它消费掉就不再激活 —— 否则双击
    // 同一行时那一记会顺手再切一次.**双击的第一击仍然会激活本行**,那是 egui 双击
    // 检测的顺序(第一次按下就算一次 click),拦不掉;要拦只能给单击加延迟,那会让
    // 所有单击都变迟钝.
    if !app.handle_path_gesture(ui, &response, path) && response.clicked() {
        app.activate(id);
    }
    response.context_menu(|ui| {
        if ui.button(t(lang, "sidebar.activate")).clicked() {
            app.activate(id);
            ui.close();
        }
        if ui.button(t(lang, "sidebar.close_tab")).clicked() {
            app.request_close_tab(id);
            ui.close();
        }
        if ui.button(t(lang, "sidebar.reload_schema")).clicked() {
            // 与菜单入口共用同一条路:重载成功后还要应用窗口 / 主题 / watcher /
            // 标题.此前这里只调 `reload_schema_from_disk`,这些副作用全漏掉了.
            match app.reload_schema_for(id, lang) {
                Ok(()) => {
                    // 先把文案算出来再传给 `show_toast`:两个参数都要 `app`,
                    // 一个读 `app.lang`、一个可变借用整个 `app`,同一次调用里会打架.
                    let deferred = app.pending_schema_reload.iter().any(|p| p.id == id);
                    let msg = if deferred {
                        t(lang, "toast.schema_reload_pending").to_string()
                    } else {
                        t_fmt(lang, "sidebar.reloaded", &[("name", name)])
                    };
                    notifications::show_toast(app, msg, ToastKind::Info)
                }
                Err(e) => {
                    let msg = t_fmt(lang, "sidebar.reload_failed", &[("err", &e)]);
                    notifications::show_toast_error(app, msg)
                }
            }
            ui.close();
        }
        // lock_edits=true 时整段隐藏(连同分隔符),不留禁用项占位.
        if app.manifest.edits_allowed() {
            ui.separator();
            if ui.button(t(lang, "sidebar.remove_from_manifest")).clicked() {
                app.remove_schema_from_manifest(id);
                ui.close();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{
        EasingKind, SIDEBAR_ROW_HEIGHT, manifest_path_label, render_sidebar, render_sidebar_text,
        selected_row_fill, sidebar_content_rect,
    };
    use crate::app::ConfigApp;
    use crate::app::test_frame::RunUiHeadless;
    use crate::app::test_support::rendered_texts;
    use egui::{Rect, pos2, vec2};

    /// 跑一帧,返回这一行被涂成什么颜色.`t` 显式给,动画进度才可复现.
    fn fill_at(
        ctx: &egui::Context,
        t: f64,
        active: bool,
        focus_secs: f32,
        easing: EasingKind,
    ) -> egui::Color32 {
        let mut fill = egui::Color32::TRANSPARENT;
        let _ = ctx.run_ui_headless(
            egui::RawInput {
                time: Some(t),
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 200.0))),
                ..Default::default()
            },
            |ui| {
                fill = selected_row_fill(ui, "row", active, focus_secs, easing);
            },
        );
        fill
    }

    fn full_fill(ctx: &egui::Context) -> egui::Color32 {
        let mut full = egui::Color32::TRANSPARENT;
        let _ = ctx.run_ui_headless(Default::default(), |ui| {
            full = ui.visuals().selection.bg_fill;
        });
        full
    }

    /// 没配 `motion.focus_ms` 时**瞬切** —— 这就是该字段此前从未被消费时的观感,
    /// 零回归.选中立刻满色,取消立刻透明,中间不出现任何过渡色.
    #[test]
    fn focus_ms_zero_snaps_the_selection_highlight() {
        let ctx = egui::Context::default();
        let full = full_fill(&ctx);

        let lin = EasingKind::Linear;
        assert_eq!(fill_at(&ctx, 1.0, true, 0.0, lin), full);
        assert_eq!(
            fill_at(&ctx, 2.0, false, 0.0, lin),
            egui::Color32::TRANSPARENT
        );
        assert_eq!(fill_at(&ctx, 3.0, true, 0.0, lin), full);
    }

    /// 配了 `motion.focus_ms` 时取消选中要**淡出**,不是瞬切.
    ///
    /// egui 的 `AnimationManager::animate_bool` 首次见到某个 id 会走快路径直接返回
    /// 终值,所以先让这个 id 以「选中」状态出场,再取消,才看得到中间态.
    #[test]
    fn focus_ms_animates_the_selection_highlight_out() {
        let ctx = egui::Context::default();
        let full = full_fill(&ctx);
        let secs = 0.25;
        let dt = 1.0 / 60.0;
        let lin = EasingKind::Linear;

        // 时间从一个正数起步:`InputState::stable_dt` 是 `time - 上一帧 time`,若第一帧
        // 把时间往回拨(比如从 0 开始,而 ctx 已经跑过帧),dt 会变成负数,
        // `AnimationManager` 拿到的 elapsed 就成了 0,动画看起来"不动".
        let mut t = 10.0;

        // 第 1 帧:该 id 首次出现,快路径 → 满色(启动时已激活的那行不淡入).
        assert_eq!(fill_at(&ctx, t, true, secs, lin), full);

        // 第 2 帧起取消选中:进度按 1/60 s 递减,应当停在中间态.
        t += dt;
        let mid = fill_at(&ctx, t, false, secs, lin);
        assert_ne!(mid, full, "取消选中的第一帧不该还是满色");
        assert_ne!(
            mid,
            egui::Color32::TRANSPARENT,
            "取消选中的第一帧也不该已经透明 —— 说明根本没做过渡"
        );

        // 走完 0.25 s 后回到透明.
        for _ in 0..20 {
            t += dt;
            let _ = fill_at(&ctx, t, false, secs, lin);
        }
        assert_eq!(
            fill_at(&ctx, t + dt, false, secs, lin),
            egui::Color32::TRANSPARENT,
            "过渡走完后应停在透明"
        );
    }

    /// `motion.easing` 也要走到侧边栏这条路上.
    ///
    /// 此前它只喂给了字段的 hover(`ui.rs` 那条路自己套了缓动),而侧边栏直接拿
    /// `animate_bool_with_time` 的返回值 —— 那个函数内部是**线性**的.于是同一个
    /// `easing` 配置在两处观感不同.
    ///
    /// 用 `EaseOut`(=`1-(1-t)²`,t<1 时恒 > t)做判据:淡出早期它把进度留在高位,
    /// 所以同一帧上底色比 `Linear` 更接近满色.
    #[test]
    fn focus_easing_changes_the_fade_curve() {
        let secs = 0.25;
        let dt = 1.0 / 60.0;
        // 该 id 首次出场必须是「选中」:animate_bool 的快路径只在第一次返回终值,
        // 这样第二帧取消选中才拿得到中间态.
        let first = 10.0;
        let second = first + dt;

        let run = |easing: EasingKind| {
            let ctx = egui::Context::default();
            let _ = fill_at(&ctx, first, true, secs, easing);
            fill_at(&ctx, second, false, secs, easing)
        };
        let linear = run(EasingKind::Linear);
        let ease_out = run(EasingKind::EaseOut);

        assert_ne!(
            linear, ease_out,
            "换了 easing 但底色一模一样 —— easing 没走到侧边栏这条路上"
        );
        let full = full_fill(&egui::Context::default());
        assert_ne!(
            ease_out, full,
            "两个都成了满色的话,上面的不等号说明不了任何事"
        );
        assert!(
            ease_out.a() > linear.a(),
            "EaseOut 在淡出早期应停在更接近满色的位置:{ease_out:?} vs {linear:?}"
        );
    }

    /// 同一个 id 上「先 EaseOut 再 Linear」不该被 egui 的记忆串味 —— 缓动是我们
    /// 自己套的,不进 `AnimationManager` 的状态.
    #[test]
    fn easing_is_applied_outside_the_animation_state() {
        let secs = 0.25;
        let dt = 1.0 / 60.0;
        let ctx = egui::Context::default();
        let _ = fill_at(&ctx, 10.0, true, secs, EasingKind::EaseOut);
        // 换回 Linear,同一帧序列上应当拿到与「一开始就是 Linear」相同的值.
        let after = fill_at(&ctx, 10.0 + dt, false, secs, EasingKind::Linear);

        let fresh = egui::Context::default();
        let _ = fill_at(&fresh, 10.0, true, secs, EasingKind::Linear);
        let expected = fill_at(&fresh, 10.0 + dt, false, secs, EasingKind::Linear);

        assert_eq!(after, expected, "easing 被写进了动画状态里,换个值就串味");
    }

    #[test]
    fn sidebar_content_rect_stays_inside_row_with_horizontal_padding() {
        let row = Rect::from_min_size(pos2(16.0, 10.0), vec2(368.0, 48.0));
        let content = sidebar_content_rect(row);

        assert!(content.min.x > row.min.x);
        assert!(content.max.x < row.max.x);
        assert_eq!(content.min.y, row.min.y + 4.0);
        assert_eq!(content.max.y, row.max.y - 4.0);
    }

    #[test]
    fn sidebar_row_remains_clickable_over_text_content() {
        for pointer_pos in [pos2(100.0, 14.0), pos2(100.0, 34.0)] {
            let ctx = egui::Context::default();
            let mut clicked = false;

            // 先建立一帧 widget 注册表,模拟真实窗口已运行后的点击.
            let _ = ctx.run_ui_headless(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(240.0, 100.0))),
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    let (row, _response) = ui
                        .allocate_exact_size(vec2(200.0, SIDEBAR_ROW_HEIGHT), egui::Sense::click());
                    render_sidebar_text(
                        ui,
                        sidebar_content_rect(row),
                        "schema name",
                        "/a/very/long/path/to/schema.json",
                        egui::Color32::WHITE,
                        egui::Color32::GRAY,
                    );
                },
            );

            for pressed in [true, false] {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(240.0, 100.0))),
                    focused: true,
                    events: vec![
                        egui::Event::PointerMoved(pointer_pos),
                        egui::Event::PointerButton {
                            pos: pointer_pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::default(),
                        },
                    ],
                    ..Default::default()
                };

                let _ = ctx.run_ui_headless(input, |ui| {
                    let (row, response) = ui
                        .allocate_exact_size(vec2(200.0, SIDEBAR_ROW_HEIGHT), egui::Sense::click());
                    render_sidebar_text(
                        ui,
                        sidebar_content_rect(row),
                        "schema name",
                        "/a/very/long/path/to/schema.json",
                        egui::Color32::WHITE,
                        egui::Color32::GRAY,
                    );
                    clicked |= response.clicked();
                });
            }

            assert!(
                clicked,
                "click at {pointer_pos:?} should activate the whole row"
            );
        }
    }

    /// 条目里那行路径放不下时,省略的是**开头**、保留文件名 —— 父目录成片重复,
    /// 文件名才是辨认这一行的依据.名字那行不受影响.
    #[test]
    fn entry_path_is_truncated_at_the_start() {
        let full = "/a/very/long/path/to/schema.json";
        let ctx = egui::Context::default();
        let out = ctx.run_ui_headless(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(240.0, 100.0))),
                ..Default::default()
            },
            |ui| {
                let (row, _response) =
                    ui.allocate_exact_size(vec2(200.0, SIDEBAR_ROW_HEIGHT), egui::Sense::click());
                render_sidebar_text(
                    ui,
                    sidebar_content_rect(row),
                    "schema name",
                    full,
                    egui::Color32::WHITE,
                    egui::Color32::GRAY,
                );
            },
        );
        let texts = rendered_texts(&out.shapes);
        let shown = texts
            .iter()
            .find(|t| t.ends_with("schema.json"))
            .unwrap_or_else(|| panic!("没画出路径行:{texts:?}"));
        assert!(shown.starts_with('…'), "应从开头省略,实际:{shown}");
        assert!(!texts.iter().any(|t| t == full), "放不下时不该原样画出全文");
    }

    /// 没有 manifest 文件时不画这一行.
    ///
    /// legacy 模式下侧边栏本来就不渲染,但那条判断在 `main_loop` 里 —— 单测这个函数
    /// 时它不在场,得自己保证"没有路径就没有文字",而不是画一个 `manifest: (无)`
    /// 出来占掉本来就不宽的侧边栏.
    #[test]
    fn no_manifest_file_means_no_label() {
        assert_eq!(manifest_path_label(None), None);
    }

    /// 有 manifest 时前缀 + 完整路径.
    ///
    /// 前缀不能省:侧边栏里到处都是路径,不带前缀的那行会跟某个 schema 的路径混成
    /// 一片.路径也不归一化成 `~` —— `schema:` / `output:` 两行和条目 tooltip 都是
    /// 原样绝对路径,这里破例只会让"为什么单单这行带波浪号"变成新的困惑.
    #[test]
    fn manifest_label_carries_prefix_and_full_path() {
        let path = std::path::Path::new("/Users/example/configen/manifest.json");
        assert_eq!(
            manifest_path_label(Some(path)).as_deref(),
            Some("manifest: /Users/example/configen/manifest.json")
        );
    }

    /// 这一行**真的画进了侧边栏**.
    ///
    /// 上面两条测的是纯函数;"函数对了但压根没人调用它"是它们看不见的那类错误 ——
    /// 跑一帧真渲染,从画出来的 Shape 里把那串字捞出来看.
    #[test]
    fn sidebar_shows_the_manifest_path() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        // new_for_test 造的是 legacy app:路径为 None 且 legacy_mode 为 true.
        // 要验的是 manifest 模式那一支,两个字段都得掰过来.
        app.legacy_mode = false;
        app.manifest_loaded_path = Some(std::path::PathBuf::from("/tmp/ws/manifest.json"));

        let out = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_sidebar(&mut app, ui);
        });
        let joined = rendered_texts(&out.shapes).join("\n");
        assert!(
            joined.contains("manifest: /tmp/ws/manifest.json"),
            "侧边栏里没画 manifest 路径:\n{joined}"
        );
    }

    /// 反向:没有 manifest 路径时,带 `manifest:` 字样的那行一个字都不该出现.
    ///
    /// 与上一条配对 —— 单看上一条的话,一个"永远画 `manifest: ` 后面跟空串"的
    /// 实现也是绿的.
    #[test]
    fn sidebar_omits_the_line_without_a_manifest_path() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        app.legacy_mode = false;
        assert!(
            app.manifest_loaded_path.is_none(),
            "前置条件:new_for_test 不带 manifest 路径"
        );

        let out = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_sidebar(&mut app, ui);
        });
        let joined = rendered_texts(&out.shapes).join("\n");
        // 先钉住"这一帧确实画了东西".不钉的话,上面那句 `!contains` 在"侧边栏整个
        // 没渲染出来"的实现下照样是绿的 —— 而"什么都没画"正是它要防的那个 bug 的
        // 另一种形态,只是从"多了一行"变成了"一行都没有".
        assert!(
            joined.contains("schema"),
            "这一帧什么都没画出来,下面的断言说明不了任何事:\n{joined}"
        );
        assert!(
            !joined.contains("manifest:"),
            "没有 manifest 路径却画出了这一行:\n{joined}"
        );
    }

    /// 路径被截断时,hover 要能出全文.
    ///
    /// 侧边栏默认约 200 pt 宽,`manifest: ` 之后放不下几个字符 —— 真机上那行十有八九
    /// 是截断的,全文只有 hover 一条路.这条链路断掉的话,这行就退化成"只显示个结尾".
    ///
    /// 截断是**我们自己**做的(`truncate_path_start`,从开头省略),文本因此真的变短,
    /// `Label` 不会再把它标成 elided —— 所以 tooltip 也是自己挂的.会把它踩响的是:
    /// 忘了挂 `on_hover_text`、把 `truncated` 判反、或者把那段文本换短到放得下.
    ///
    /// 判据是**条目数**而不是"出现过完整路径":不截断时主行自己就能匹配上完整串,
    /// 直接 `contains` 的话,有没有 tooltip 都是绿的,等于没测.
    #[test]
    fn elided_manifest_path_shows_the_full_path_on_hover() {
        let full = "/tmp/some/deep/workspace/manifest.json";
        let mut app = ConfigApp::new_for_test();
        app.legacy_mode = false;
        app.manifest_loaded_path = Some(std::path::PathBuf::from(full));

        let ctx = egui::Context::default();
        // 200 pt 是侧边栏的默认宽度.取真机上的宽度 —— 画布放宽了就不会截断,
        // 那这条测的就成了"没截断时也没有 tooltip"这个相反的事实.
        let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 400.0));
        let count = |texts: &[String]| texts.iter().filter(|t| t.contains(full)).count();

        // 帧 1:无指针.顺便量出那行画在哪 —— 显示的已经是省略后的文本,只能按
        // 前缀找.
        let out = ctx.run_ui_headless(
            egui::RawInput {
                screen_rect: Some(narrow),
                time: Some(1.0),
                ..Default::default()
            },
            |ui| {
                render_sidebar(&mut app, ui);
            },
        );
        let baseline = count(&rendered_texts(&out.shapes));
        assert_eq!(
            baseline, 0,
            "前置:主行应当是截断的(全文只在 tooltip 里).不是 0 的话,下面的 +1 说明不了任何事"
        );
        let at = crate::app::test_support::rendered_text_rects(&out.shapes)
            .iter()
            .find(|(t, _)| t.starts_with("manifest:"))
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("侧边栏里没画出 manifest 行"));

        // 帧 2 起:把指针放到那行上,然后**停止注入事件、只推进时间**.
        //
        // egui 默认 `show_tooltips_only_when_still = true`,且 `tooltip_delay` 是
        // 0.5 s —— 每帧都喂 `PointerMoved` 的话指针永远在动,提示永远不出(第一版
        // 就是这么写的,拿到的条目数一直是 1).浮层又首帧只量尺寸、次帧才画内容
        // (与 `test_support::paint_two_frames` 同一个道理),所以停下来之后还要多跑一帧.
        let mut hovered = baseline;
        for (t, move_pointer) in [(1.1, true), (1.8, false), (1.9, false)] {
            let events = if move_pointer {
                vec![egui::Event::PointerMoved(at)]
            } else {
                Vec::new()
            };
            let out = ctx.run_ui_headless(
                egui::RawInput {
                    screen_rect: Some(narrow),
                    time: Some(t),
                    events,
                    ..Default::default()
                },
                |ui| {
                    render_sidebar(&mut app, ui);
                },
            );
            hovered = count(&rendered_texts(&out.shapes));
        }

        assert!(
            hovered > baseline,
            "hover 到那行上之后没有多出全文 tooltip(条目数 {baseline} → {hovered}),\
             截断的路径就没有第二处能看到全文了"
        );
    }

    /// 列表滚出视口的那半行不许画到面板外面(真机上就是压在状态栏上).
    ///
    /// `render_sidebar_text` 里的 `set_clip_rect` 是**覆盖**语义:只给行内容矩形的话,
    /// 半行会被放大到视口之外.判据是**裁剪矩形**,不是文字坐标 —— 文字本来就在
    /// 行矩形里,出问题的是它允许画到哪里.
    #[test]
    fn rows_past_the_viewport_are_clipped_to_the_panel() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        app.legacy_mode = false;
        app.manifest.schemas = (0..10)
            .map(|i| crate::schema::ManifestEntry {
                id: format!("s{i}"),
                name: format!("schema-{i}.json"),
                path: std::path::PathBuf::from(format!("/tmp/s{i}.json")),
            })
            .collect();

        let bottom = 160.0;
        let out = ctx.run_ui_headless(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, bottom))),
                ..Default::default()
            },
            |ui| render_sidebar(&mut app, ui),
        );

        let texts = out
            .shapes
            .iter()
            .filter(|s| matches!(s.shape, egui::Shape::Text(_)));
        let mut checked = 0;
        for shape in texts {
            checked += 1;
            assert!(
                shape.clip_rect.max.y <= bottom,
                "文字被允许画到 {:.1}(面板底部 {bottom}),越界部分会压到状态栏上",
                shape.clip_rect.max.y
            );
        }
        assert!(checked > 0, "这一帧没有画出任何文字,上面的断言等于没测");
    }

    /// 侧边栏顶部这行也接了双击 —— 双击它复制的就是这条 manifest 路径.
    ///
    /// 与 `form::tests::the_output_path_line_copies_on_double_click` 同款.两处是
    /// **两条不同的接线**,一处绿推不出另一处也绿 —— 而这正是"四处一致"最容易漏的一环.
    #[test]
    fn the_manifest_line_copies_on_double_click() {
        let ctx = egui::Context::default();
        let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("examples/manifest.example.json");
        let mut app = ConfigApp::new_for_test();
        app.legacy_mode = false;
        app.manifest_loaded_path = Some(manifest.clone());

        let at = {
            let out =
                ctx.run_ui_headless(egui::RawInput::default(), |ui| render_sidebar(&mut app, ui));
            // 默认侧边栏宽度下这行是截断的,画出来的文本不再是完整路径 —— 按前缀找.
            crate::app::test_support::rendered_text_rects(&out.shapes)
                .iter()
                .find(|(t, _)| t.starts_with("manifest:"))
                .map(|(_, r)| r.center())
                .expect("侧边栏里没画出那行 manifest 路径")
        };

        // 两下点击,间隔 0.02 s(远小于 `max_double_click_delay`).
        let mut copied = Vec::new();
        for (t, pressed) in [(1.0, true), (1.02, false), (1.04, true), (1.06, false)] {
            let out = ctx.run_ui_headless(
                egui::RawInput {
                    time: Some(t),
                    events: vec![
                        egui::Event::PointerMoved(at),
                        egui::Event::PointerButton {
                            pos: at,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::default(),
                        },
                    ],
                    ..Default::default()
                },
                |ui| render_sidebar(&mut app, ui),
            );
            copied.extend(out.platform_output.commands.iter().filter_map(|c| match c {
                egui::OutputCommand::CopyText(s) => Some(s.clone()),
                _ => None,
            }));
        }

        assert_eq!(
            copied,
            vec![manifest.display().to_string()],
            "双击 manifest 行应当把该路径复制到剪贴板"
        );
    }

    /// 侧边栏里所有圆形填充的颜色 —— 状态点是侧边栏唯一的圆.
    fn circle_fills(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Color32> {
        fn collect(shape: &egui::Shape, out: &mut Vec<egui::Color32>) {
            match shape {
                egui::Shape::Circle(c) => out.push(c.fill),
                egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in shapes {
            collect(&clipped.shape, &mut out);
        }
        out
    }

    /// 一行 schema + 一个 session;`manual_pending` 决定它有没有未应用的修改.
    fn app_with_one_entry(manual_pending: bool) -> ConfigApp {
        let mut app = ConfigApp::new_for_test();
        app.legacy_mode = false;
        app.manifest.schemas = vec![crate::schema::ManifestEntry {
            id: "alpha".into(),
            name: "Alpha".into(),
            path: std::path::PathBuf::from("/tmp/configen-missing-schema.json"),
        }];
        app.open_tabs.clear();
        app.open_tabs.insert("alpha".into());
        app.active = Some("alpha".into());
        let schema = crate::schema::default_schema();
        let state = crate::state::AppState::from_schema(&schema);
        let mut session = crate::app::SchemaSession::new_with_state(
            schema,
            crate::io::SchemaSource::Builtin,
            None,
            state,
        );
        session.force_manual = true;
        session.manual_pending = manual_pending;
        app.sessions.insert("alpha".into(), session);
        app
    }

    /// 侧边栏是 manifest 模式下的主切换入口:状态栏只讲激活的那个 session,
    /// 其余行的「没落盘 / 写盘失败」只能靠这里看见.
    #[test]
    fn a_pending_session_gets_a_dot_in_the_sidebar() {
        let mut app = app_with_one_entry(true);
        let ctx = egui::Context::default();
        let out = ctx.run_ui_headless(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 200.0))),
                ..Default::default()
            },
            |ui| render_sidebar(&mut app, ui),
        );
        assert!(
            circle_fills(&out.shapes).contains(&crate::app::UNSAVED_COLOR),
            "有未应用修改的 schema 行应带一个黄点:{:?}",
            circle_fills(&out.shapes)
        );
    }

    #[test]
    fn a_clean_session_has_no_dot_in_the_sidebar() {
        let mut app = app_with_one_entry(false);
        let ctx = egui::Context::default();
        let out = ctx.run_ui_headless(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 200.0))),
                ..Default::default()
            },
            |ui| render_sidebar(&mut app, ui),
        );
        assert!(
            circle_fills(&out.shapes).is_empty(),
            "没有待应用修改的行不该带圆点:{:?}",
            circle_fills(&out.shapes)
        );
    }
}
