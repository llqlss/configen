use std::time::Instant;

use configen::app::ConfigApp;
use configen::info;
use configen::schema::{effective_title, validate_window};

fn main() -> eframe::Result<()> {
    let t_total = Instant::now();
    let app = ConfigApp::new();
    info!("总启动耗时: {:?}", t_total.elapsed());

    let size = validate_window(app.schema.window);
    let title = effective_title(&app.schema).to_string();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([size.width as f32, size.height as f32])
            .with_title(title),
        ..Default::default()
    };

    eframe::run_native(
        "Configen",
        options,
        Box::new(|_cc| {
            // CJK 字体改为后台线程异步加载（避免启动被 font-kit 的 copy_font_data 阻塞 1.5s+）。
            // 在 ConfigApp::update() 开头 poll 拿到结果后再 ctx.set_fonts()。
            Ok(Box::new(app))
        }),
    )
}
