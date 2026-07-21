//! 顶部标签页:列出当前 open 的 session,可激活/关闭.

use eframe::egui;

use super::ConfigApp;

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
    let entry = match app.manifest.schemas.iter().find(|e| e.id == id) {
        Some(e) => e,
        None => return, // 关闭过程中 / 找不到
    };
    let active = app.active.as_deref() == Some(id);
    let dirty = app
        .sessions
        .get(id)
        .map(|s| s.dirty || s.manual_pending)
        .unwrap_or(false);
    let title = entry.name.clone();
    let label = if dirty {
        format!("● {title}")
    } else {
        title.clone()
    };
    let close_hint = format!("关闭 {title}");

    let resp = ui.selectable_label(active, label);
    if resp.clicked() {
        app.activate(id);
    }
    // 关闭 × 按钮 — 紧贴 tab 右侧
    let close_resp = ui.add(
        egui::Button::new("X")
            .frame(false)
            .fill(egui::Color32::TRANSPARENT),
    );
    if close_resp.clicked() {
        app.close_tab(id);
        return;
    }
    close_resp.on_hover_text(close_hint);
}
