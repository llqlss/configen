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
    let dirty = app
        .sessions
        .get(id)
        .map(|s| s.dirty || s.manual_pending)
        .unwrap_or(false);
    // 直接借用 entry.name,不再 .clone() 一份 `title` 中间变量.
    let label = if dirty {
        format!("● {}", entry.name)
    } else {
        entry.name.clone()
    };
    let close_hint = t_fmt(app.lang, "tab.close_hint", &[("name", &entry.name)]);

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
        app.request_close_tab(id);
        return;
    }
    close_resp.on_hover_text(close_hint);
}
