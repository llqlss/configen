//! 左侧 schema 列表.
//! 多 session 模式下显示.每行点击 → 激活;右键 → 关闭/重载/移除.

use super::notifications;
use eframe::egui;

use super::{ConfigApp, ToastKind};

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
                            .on_hover_text("添加 schema.json 到 manifest")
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

            egui::ScrollArea::vertical().show(ui, |ui| {
                for (id, name, path) in ids {
                    render_entry(app, ui, &id, &name, &path);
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
    label_text: String,
    sub_text: String,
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

fn render_entry(
    app: &mut ConfigApp,
    ui: &mut egui::Ui,
    id: &str,
    name: &str,
    path: &std::path::Path,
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

    // 文字只在高亮行的内容区域内布局.路径过长时由 Label 截断并显示省略号.
    let content_rect = sidebar_content_rect(rect);
    let path_color = ui.visuals().weak_text_color();
    let full_path = sub_text.clone();
    render_sidebar_text(
        ui,
        content_rect,
        label_text,
        sub_text,
        name_color,
        path_color,
    );
    let response = response.on_hover_text(full_path);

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
    use super::{SIDEBAR_ROW_HEIGHT, render_sidebar_text, sidebar_content_rect};
    use egui::{Rect, pos2, vec2};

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
                        "schema name".to_string(),
                        "/a/very/long/path/to/schema.json".to_string(),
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
                        "schema name".to_string(),
                        "/a/very/long/path/to/schema.json".to_string(),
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
