//! 左侧 schema 列表.
//! 多 session 模式下显示.每行点击 → 激活;右键 → 关闭/重载/移除.

use super::notifications;
use eframe::egui;

use super::{ConfigApp, ToastKind};
use crate::schema::EasingKind;

const SIDEBAR_ROW_HEIGHT: f32 = 48.0;
const SIDEBAR_ROW_HORIZONTAL_PADDING: f32 = 8.0;
const SIDEBAR_ROW_VERTICAL_PADDING: f32 = 4.0;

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
                            .on_hover_text("添加 schema 文件到 manifest")
                            .clicked()
                    {
                        app.add_schema_via_dialog();
                    }
                });
            });
            ui.separator();

            // 先收集 ids,以避免 borrow conflict
            let ids: Vec<(String, String, std::path::PathBuf)> = app
                .manifest
                .schemas
                .iter()
                .map(|e| (e.id.clone(), e.name.clone(), e.path.clone()))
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
    content_ui.set_clip_rect(content_rect);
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
    content_ui.place(
        egui::Rect::from_min_size(
            content_rect.min + egui::vec2(0.0, line_height),
            egui::vec2(content_rect.width(), content_rect.height() - line_height),
        ),
        egui::Label::new(egui::RichText::new(sub_text).color(path_color))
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
    let active = app.active.as_deref() == Some(id);
    let dirty = app
        .sessions
        .get(id)
        .map(|s| s.dirty || s.manual_pending)
        .unwrap_or(false);

    let label_text = if dirty {
        format!("● {name}")
    } else {
        name.to_string()
    };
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

    // 文字只在高亮行的内容区域内布局.路径过长时由 Label 截断并显示省略号.
    let content_rect = sidebar_content_rect(rect);
    let path_color = ui.visuals().weak_text_color();
    // render_sidebar_text 已改为 &str 入参,sub_text / label_text 不再需要 clone.
    render_sidebar_text(
        ui,
        content_rect,
        &label_text,
        &sub_text,
        name_color,
        path_color,
    );
    let response = response.on_hover_text(&sub_text);

    if response.clicked() {
        app.activate(id);
    }
    response.context_menu(|ui| {
        if ui.button("激活").clicked() {
            app.activate(id);
            ui.close();
        }
        if ui.button("关闭 tab").clicked() {
            app.close_tab(id);
            ui.close();
        }
        if ui.button("重载 schema").clicked() {
            if let Some(s) = app.sessions.get_mut(id) {
                match s.reload_schema_from_disk() {
                    Ok(()) => {
                        notifications::show_toast(app, format!("已重载 {name}"), ToastKind::Info)
                    }
                    Err(e) => notifications::show_toast_error(app, format!("重载失败:{e}")),
                }
            }
            ui.close();
        }
        // lock_edits=true 时整段隐藏(连同分隔符),不留禁用项占位.
        if app.manifest.edits_allowed() {
            ui.separator();
            if ui.button("从 manifest 移除").clicked() {
                app.remove_schema_from_manifest(id);
                ui.close();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{
        EasingKind, SIDEBAR_ROW_HEIGHT, render_sidebar_text, selected_row_fill,
        sidebar_content_rect,
    };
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
        let _ = ctx.run_ui(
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
        let _ = ctx.run_ui(Default::default(), |ui| {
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
            let _ = ctx.run_ui(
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

                let _ = ctx.run_ui(input, |ui| {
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
}
