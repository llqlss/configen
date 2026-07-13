//! 状态栏渲染:底部一行显示当前 mode / 保存状态 / 时间,manual 模式额外显示 Apply 按钮.

use super::{format_save_time, ConfigApp};
use eframe::egui;

/// 渲染底部状态栏.**必须在 Panel::bottom 里调用**,确保贴底.
pub fn render_status_bar(app: &mut ConfigApp, ui: &mut egui::Ui) {
    // 浅灰背景 + 底部 panel 自带边框,让"状态栏"语义在视觉上明显.
    let is_dark = ui.visuals().dark_mode;
    let bg = if is_dark {
        egui::Color32::from_rgb(30, 30, 32)
    } else {
        egui::Color32::from_rgb(245, 245, 247)
    };
    egui::Frame::new()
        .fill(bg)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                // 模式指示
                // - auto:显示 (Xms) 节流间隔(给用户反馈多久写一次盘)
                // - manual:节流间隔不生效(Apply 立即写),不显示避免误导
                let mode_text = if app.is_manual_mode() {
                    "mode: manual".to_string()
                } else {
                    format!("mode: auto ({}ms)", app.write_debounce().as_millis())
                };
                ui.label(egui::RichText::new(mode_text).weak());
                ui.separator();

                // 保存状态 + 时间
                let (status_text, status_color) = status_summary(app);
                ui.colored_label(status_color, status_text);
                ui.separator();

                // 手动模式:显示 Apply 按钮
                if app.is_manual_mode() {
                    let can_apply = app.manual_pending && app.output_path.is_some();
                    let apply_btn = ui.add_enabled(can_apply, egui::Button::new("Apply"));
                    if apply_btn.clicked() {
                        app.apply_now();
                    }
                    if !can_apply {
                        apply_btn.on_disabled_hover_text(if app.output_path.is_none() {
                            "请先通过 File → Open 选择 output 路径"
                        } else {
                            "无未应用修改"
                        });
                    }
                }

                // post_save 错误红点(右对齐):有错误时显示,点开看错误历史
                let err_count = app.post_save_error_count();
                if err_count > 0 {
                    // 用 grow / right_to_left 推到右侧
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            let label = if err_count == 1 {
                                "● 1 error".to_string()
                            } else {
                                format!("● {err_count} errors")
                            };
                            let dot = ui.colored_label(
                                egui::Color32::from_rgb(200, 60, 60),
                                label,
                            );
                            if dot.clicked() {
                                app.show_post_save_errors_window = true;
                            }
                            dot.on_hover_text("点开查看 post_save 错误历史");
                        },
                    );
                }
            });
        });
}

/// 状态栏的"保存状态"摘要:颜色 + 文本
/// 返回 (text, color) -- 包含时间戳(如果已写成功)
pub fn status_summary(app: &ConfigApp) -> (String, egui::Color32) {
    // 1. 手动模式 + 有未应用 → 黄色
    if app.is_manual_mode() && app.manual_pending {
        return (
            "● unsaved changes".to_string(),
            egui::Color32::from_rgb(220, 170, 50),
        );
    }
    // 2. 最近一次写盘失败 → 红色(无论自动/手动)
    if let Some(err) = &app.last_save_error {
        let time = app
            .last_save_at
            .as_ref()
            .map(|t| format_save_time(*t))
            .unwrap_or_default();
        return (
            format!("● save failed ({time}): {err}"),
            egui::Color32::from_rgb(200, 70, 70),
        );
    }
    // 3. 成功写盘过 → 绿色 + 时间
    if let Some(t) = &app.last_save_at {
        return (
            format!("● saved at {}", format_save_time(*t)),
            egui::Color32::from_rgb(80, 170, 80),
        );
    }
    // 4. 启动后还没写 → 灰色
    ("○ not saved yet".to_string(), egui::Color32::from_gray(140))
}
