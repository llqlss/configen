use configen::app::ConfigApp;
use configen::fonts::install_cjk;
use configen::schema::validate_window;

fn main() -> eframe::Result<()> {
    let app = ConfigApp::new();
    let size = validate_window(app.schema.window);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([size.width as f32, size.height as f32])
            .with_title("Configen"),
        ..Default::default()
    };

    eframe::run_native(
        "Configen",
        options,
        Box::new(|cc| {
            // 在 ctx 创建后、首次渲染前设置 CJK 字体
            install_cjk(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}
