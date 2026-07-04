use configen::app::ConfigApp;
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
        Box::new(|_cc| Ok(Box::new(app))),
    )
}
