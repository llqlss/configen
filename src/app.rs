use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::io::{load_schema, write_output, SchemaSource};
use crate::schema::ConfigSchema;
use crate::state::AppState;
use crate::ui::render_item;

const TOAST_DURATION: Duration = Duration::from_secs(3);

pub struct ConfigApp {
    pub schema: ConfigSchema,
    pub state: AppState,
    pub source: SchemaSource,
    pub toast: Option<Toast>,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub shown_at: Instant,
}

#[derive(Clone, Copy)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

impl ConfigApp {
    pub fn new() -> Self {
        let (schema, source) = load_schema();
        let state = AppState::from_schema(&schema);
        Self {
            schema,
            state,
            source,
            toast: None,
        }
    }

    pub fn show_toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            shown_at: Instant::now(),
        });
    }

    fn render_toast(&self, ctx: &egui::Context) {
        if let Some(t) = &self.toast {
            let fill = match t.kind {
                ToastKind::Success => egui::Color32::from_rgb(40, 160, 80),
                ToastKind::Error => egui::Color32::from_rgb(200, 60, 60),
                ToastKind::Info => egui::Color32::from_rgb(60, 100, 180),
            };
            egui::Area::new(egui::Id::new("configen_toast"))
                .anchor(
                    egui::Align2::CENTER_BOTTOM,
                    egui::vec2(0.0, -40.0),
                )
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(fill)
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(&t.text)
                                    .color(egui::Color32::WHITE),
                            );
                        });
                });
        }
    }

    fn export(&mut self, path: PathBuf) {
        match write_output(&path, &self.schema, &self.state) {
            Ok(()) => {
                self.show_toast(
                    format!("已保存到 {}", path.display()),
                    ToastKind::Success,
                );
            }
            Err(e) => {
                eprintln!("[configen] 写入失败: {e:?}");
                self.show_toast(format!("保存失败：{e}"), ToastKind::Error);
            }
        }
    }
}

impl Default for ConfigApp {
    fn default() -> Self {
        Self::new()
    }
}

impl eframe::App for ConfigApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 快捷键 Cmd/Ctrl+S 导出
        let cmd = ctx.input(|i| i.modifiers.command);
        if cmd && ctx.input(|i| i.key_pressed(egui::Key::S)) {
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name("output.json")
                .add_filter("JSON", &["json"])
                .save_file()
            {
                self.export(path);
            }
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Configen");
            ui.label(
                egui::RichText::new(self.source.label())
                    .small()
                    .weak(),
            );
            ui.separator();

            egui::ScrollArea::vertical().show(ui, |ui| {
                let items: Vec<_> = self.schema.configs.clone();
                if items.is_empty() {
                    ui.weak("暂无配置项");
                } else {
                    for item in &items {
                        render_item(ui, &mut self.state, item);
                    }
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("重置为默认").clicked() {
                    self.state.reset(&self.schema);
                    self.show_toast("已重置为默认", ToastKind::Info);
                }
                if ui
                    .button(egui::RichText::new("导出配置").strong())
                    .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("output.json")
                        .add_filter("JSON", &["json"])
                        .save_file()
                    {
                        self.export(path);
                    }
                }
            });
        });

        // toast 过期
        if let Some(t) = &self.toast {
            if t.shown_at.elapsed() >= TOAST_DURATION {
                self.toast = None;
            }
        }
        self.render_toast(ctx);
    }
}
