//! 顶部标签页:列出当前 open 的 session,可激活/关闭.

use eframe::egui;

use super::{ConfigApp, SAVE_ERROR_COLOR, SchemaSession, UNSAVED_COLOR};
use crate::i18n::{t, t_fmt};

/// session 的状态点(tab 与侧边栏共用).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum TabMarker {
    /// 上次写盘失败(状态栏的「保存失败」).
    SaveFailed,
    /// 手动模式下有没 Apply 的修改.
    Unapplied,
}

/// 一个 session 该标哪种点.写盘失败优先 —— 它需要用户处理,而未应用只是提醒.
pub(super) fn tab_marker(s: &SchemaSession) -> Option<TabMarker> {
    if s.last_save_error.is_some() {
        Some(TabMarker::SaveFailed)
    } else if s.has_unapplied_edits() {
        Some(TabMarker::Unapplied)
    } else {
        None
    }
}

/// 渲染顶部 tab 条.
pub fn render_tab_bar(app: &mut ConfigApp, ui: &mut egui::Ui) {
    egui::Panel::top("configen_tab_bar")
        .resizable(false)
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        // 收集 id 先,以避免 borrow conflict
                        let ids: Vec<String> = app.open_tabs.iter().cloned().collect();
                        for id in ids {
                            render_tab(app, ui, &id);
                        }
                    });
                });
        });
}

fn render_tab(app: &mut ConfigApp, ui: &mut egui::Ui, id: &str) {
    // 用 Manifest::find 而非内联 iter().find(),减少每个 tab 每帧一次全表扫描。
    // Manifest.schemas 是 Vec (规模小),O(M) 实际成本很低;但调用统一 helper
    // 让后续切到 HashMap-backed 实现时只需改一处。
    let Some(entry) = app.manifest.find(id) else {
        return; // 关闭过程中 / 找不到
    };
    let active = app.active.as_deref() == Some(id);
    let close_hint = t_fmt(app.lang, "tab.close_hint", &[("name", &entry.name)]);

    // 状态点:写盘失败(红)优先于未应用的修改(黄).
    // 多 tab 下状态栏只讲激活的那一个 —— 别的 tab 出问题只能靠这里看见.
    if let Some(marker) = app.sessions.get(id).and_then(tab_marker) {
        let (color, hint) = match marker {
            TabMarker::SaveFailed => {
                let err = app
                    .sessions
                    .get(id)
                    .and_then(|s| s.last_save_error.as_deref())
                    .unwrap_or_default();
                (
                    SAVE_ERROR_COLOR,
                    t_fmt(app.lang, "tab.save_failed_hint", &[("err", err)]),
                )
            }
            TabMarker::Unapplied => (UNSAVED_COLOR, t(app.lang, "tab.unsaved_hint").to_string()),
        };
        ui.label(egui::RichText::new("●").color(color).small())
            .on_hover_text(hint);
    }

    let resp = ui.selectable_label(active, &entry.name);
    if resp.clicked() {
        app.activate(id);
    }
    // 关闭 × 按钮 — 紧贴 tab 右侧.
    //
    // 可访问名复用 hover 提示("关闭 <名字>"):按钮画的是字母 `X`,读屏念出来只是一个
    // 孤零零的 "X".0.45.0 给 `↑` / `↓` / `×` / `+` 补可访问名时漏了这一个.
    let close_resp = ui
        .add(
            egui::Button::new("X")
                .frame(false)
                .fill(egui::Color32::TRANSPARENT),
        )
        .accessible_name(close_hint.clone());
    if close_resp.clicked() {
        app.request_close_tab(id);
        return;
    }
    close_resp.on_hover_text(close_hint);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_frame::RunUiHeadless;

    /// 关闭按钮画的是字母 `X`,读屏念出来只剩一个 "X" —— 可访问名要说清关的是哪个 tab.
    #[test]
    fn close_button_names_the_tab_it_closes() {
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

        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let out = ctx.run_ui_headless(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            },
            |ui| render_tab_bar(&mut app, ui),
        );
        let update = out
            .platform_output
            .accesskit_update
            .expect("enable_accesskit 之后应当有树");
        let labels: Vec<&str> = update.nodes.iter().filter_map(|(_, n)| n.label()).collect();
        assert!(
            labels.contains(&"关闭 Alpha"),
            "关闭按钮的可访问名里应带上 tab 名:{labels:?}"
        );
    }

    /// 多 tab + 手动保存模式:哪个 tab 有未应用的修改,不切过去也要看得出来.
    fn app_with_alpha(force_manual: bool, manual_pending: bool) -> ConfigApp {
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
        session.force_manual = force_manual;
        session.manual_pending = manual_pending;
        app.sessions.insert("alpha".into(), session);
        app
    }

    fn tab_texts(app: &mut ConfigApp) -> Vec<String> {
        let ctx = egui::Context::default();
        let out = ctx.run_ui_headless(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            },
            |ui| render_tab_bar(app, ui),
        );
        crate::app::test_support::rendered_texts(&out.shapes)
    }

    #[test]
    fn a_tab_with_unapplied_edits_shows_a_dot() {
        let mut app = app_with_alpha(true, true);
        let texts = tab_texts(&mut app);
        assert!(
            texts.iter().any(|t| t == "●"),
            "有未应用修改的 tab 应带一个圆点:{texts:?}"
        );
    }

    /// 没有待应用的修改就不该有圆点 —— 否则它只是每个 tab 上的一个装饰,
    /// 用户再也不会看第二眼.
    #[test]
    fn a_tab_with_nothing_pending_has_no_dot() {
        let mut app = app_with_alpha(true, false);
        let texts = tab_texts(&mut app);
        assert!(
            !texts.iter().any(|t| t == "●"),
            "没有待应用修改的 tab 不该带圆点:{texts:?}"
        );
    }

    /// auto 模式的 `dirty` 只是 debounce 窗口(≈150ms),标成圆点会变成打字时闪烁.
    #[test]
    fn auto_mode_dirty_is_not_marked() {
        let mut app = app_with_alpha(false, false);
        app.sessions.get_mut("alpha").unwrap().dirty = true;
        let texts = tab_texts(&mut app);
        assert!(
            !texts.iter().any(|t| t == "●"),
            "auto 模式的 debounce 不该让 tab 闪一个小圆点:{texts:?}"
        );
    }

    /// 写盘失败比"有未应用的修改"更需要用户处理 —— 两种同时存在时标红的那个.
    #[test]
    fn a_failed_write_outranks_the_unapplied_dot() {
        let mut app = app_with_alpha(true, true);
        app.sessions.get_mut("alpha").unwrap().last_save_error = Some("disk full".into());
        assert_eq!(
            tab_marker(app.sessions.get("alpha").unwrap()),
            Some(TabMarker::SaveFailed)
        );
    }

    #[test]
    fn a_clean_tab_has_no_marker() {
        let app = app_with_alpha(true, false);
        assert_eq!(tab_marker(app.sessions.get("alpha").unwrap()), None);
    }
}
