//! 左侧 schema 列表.
//! 多 session 模式下显示.每行点击 → 激活;右键 → 关闭/重载/移除.

use eframe::egui;

use super::{ConfigApp, ToastKind};

/// 渲染侧边栏.必须在 ui() 中调用,且 panel 顺序早于 CentralPanel.
pub fn render_sidebar(app: &mut ConfigApp, ui: &mut egui::Ui) {
    egui::Panel::left("configen_sidebar")
        .resizable(true)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("schema");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // lock_edits=true 时直接隐藏 + 按钮(不显示锁图标占位,保持 UI 干净).
                    if app.manifest.edits_allowed() {
                        if ui
                            .button("+")
                            .on_hover_text("添加 schema.json 到 manifest")
                            .clicked()
                        {
                            app.add_schema_via_dialog();
                        }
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

            egui::ScrollArea::vertical().show(ui, |ui| {
                for (id, name, path) in ids {
                    render_entry(app, ui, &id, &name, &path);
                }
            });
        });
}

fn render_entry(app: &mut ConfigApp, ui: &mut egui::Ui, id: &str, name: &str, path: &std::path::Path) {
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

    let row_height = 48.0;
    let sense = egui::Sense::click();
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), row_height), sense);

    let bg = if active {
        ui.visuals().selection.bg_fill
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
    ui.painter().text(
        rect.left_top() + egui::vec2(8.0, 6.0),
        egui::Align2::LEFT_TOP,
        label_text,
        egui::FontId::default(),
        name_color,
    );
    ui.painter().text(
        rect.left_top() + egui::vec2(8.0, 26.0),
        egui::Align2::LEFT_TOP,
        sub_text,
        egui::FontId::default(),
        ui.visuals().weak_text_color(),
    );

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
                    Ok(()) => app.show_toast(format!("已重载 {name}"), ToastKind::Info),
                    Err(e) => app.show_toast_error(format!("重载失败:{e}")),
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
