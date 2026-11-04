//! 顶部标签页:列出当前 open 的 session,可激活/关闭.

use eframe::egui;

use super::ConfigApp;
use crate::i18n::t_fmt;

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
}
