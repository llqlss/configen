//! 底部状态栏.

use super::notifications;
use super::{ConfigApp, SchemaSession, format_save_time};
use eframe::egui;

/// 渲染底部状态栏.
pub fn render_status_bar(app: &mut ConfigApp, ui: &mut egui::Ui) {
    let is_dark = ui.visuals().dark_mode;
    let bg = if is_dark {
        egui::Color32::from_rgb(30, 30, 32)
    } else {
        egui::Color32::from_rgb(245, 245, 247)
    };

    // 收集只读快照,避免 callback 内 mut borrow
    let snapshot = app.active_or_legacy_session().map(|s| {
        let pending = s.manual_pending;
        let output_set = s.output_path.is_some();
        let status = status_summary_for(s);
        (
            s.is_manual_mode(),
            s.write_debounce(),
            pending,
            output_set,
            status,
            s.schema_reload_in_progress,
        )
    });

    // 收集"是否有 pending external reload"快照,决定要不要在状态栏多画一个按钮.
    // 这一行的开销 = 一次 HashMap 查询,可忽略.
    let active_id = app.active.clone();
    let has_pending_external = active_id
        .as_ref()
        .map(|id| app.pending_external_changes.contains_key(id))
        .unwrap_or(false);

    egui::Frame::new()
        .fill(bg)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if has_pending_external {
                    // Reload from disk 按钮:hover 告知用户为什么会出现这按钮.
                    let btn = egui::Button::new("↻ Reload from disk");
                    if ui.add(btn).on_hover_text("output 文件被外部修改,但 Configen 里有未保存修改。点此接受外部改动覆盖当前编辑").clicked()
                        && let Some(id) = active_id.clone()
                    {
                        app.accept_external_output_for(&id);
                    }
                    ui.separator();
                }
                if let Some((
                    is_manual,
                    debounce,
                    pending,
                    output_set,
                    (status_text, status_color),
                    reloading,
                )) = snapshot
                {
                    // schema 重载在后台线程里跑(大 schema 要读盘 + 解析).此前这个
                    // 状态只被写入、没有任何 UI 消费 —— 用户在外部编辑器存了 schema,
                    // 界面上要等一两秒才悄悄换掉,期间没有任何迹象说明"正在重载".
                    if reloading {
                        ui.spinner();
                        ui.label(egui::RichText::new("重载 schema…").weak());
                        ui.separator();
                    }
                    let mode_text = if is_manual {
                        "mode: manual".to_string()
                    } else {
                        format!("mode: auto ({}ms)", debounce.as_millis())
                    };
                    ui.label(egui::RichText::new(mode_text).weak());
                    ui.separator();
                    ui.colored_label(status_color, status_text);
                    ui.separator();
                    if is_manual {
                        let can_apply = pending && output_set;
                        let apply_btn = ui.add_enabled(can_apply, egui::Button::new("Apply"));
                        if apply_btn.clicked() {
                            app.apply_now();
                        }
                        if !can_apply {
                            apply_btn.on_disabled_hover_text(if !output_set {
                                "请先通过 File → Open 选择 output 路径"
                            } else {
                                "无未应用修改"
                            });
                        }
                    }
                } else {
                    ui.label(egui::RichText::new("无激活的 session").weak());
                }

                let err_count = notifications::post_save_error_count(app);
                if err_count > 0 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if err_count == 1 {
                            "● 1 error".to_string()
                        } else {
                            format!("● {err_count} errors")
                        };
                        let dot = ui.colored_label(egui::Color32::from_rgb(200, 60, 60), label);
                        if dot.clicked() {
                            app.show_post_save_errors_window = true;
                        }
                        dot.on_hover_text("点开查看 post_save 错误历史");
                    });
                }
            });
        });
}

fn status_summary_for(s: &SchemaSession) -> (String, egui::Color32) {
    if s.is_manual_mode() && s.manual_pending {
        return (
            "● unsaved changes".to_string(),
            egui::Color32::from_rgb(220, 170, 50),
        );
    }
    if let Some(err) = &s.last_save_error {
        let time = s
            .last_save_at
            .as_ref()
            .map(|t| format_save_time(*t))
            .unwrap_or_default();
        return (
            format!("● save failed ({time}): {err}"),
            egui::Color32::from_rgb(200, 70, 70),
        );
    }
    if let Some(t) = &s.last_save_at {
        return (
            format!("● saved at {}", format_save_time(*t)),
            egui::Color32::from_rgb(80, 170, 80),
        );
    }
    ("○ not saved yet".to_string(), egui::Color32::from_gray(140))
}
