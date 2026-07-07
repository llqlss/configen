use configen::app::ConfigApp;
use configen::schema::{effective_title, validate_window};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const NAME: &str = env!("CARGO_PKG_NAME");

fn print_help() {
    println!("{NAME} {VERSION}");
    println!();
    println!("用法: {NAME} [选项]");
    println!();
    println!("选项:");
    println!("  -v, --version    显示版本号");
    println!("  -h, --help       显示本帮助");
    println!();
    println!("环境变量:");
    println!("  CONFIGEN_SCHEMA  指定 schema.json 路径");
    println!("  CONFIGEN_QUIET=1 抑制启动期日志");
    println!();
    println!("启动时按 4 级顺序查找 schema.json:");
    println!("  1. $CONFIGEN_SCHEMA");
    println!("  2. 当前目录的 schema.json");
    println!("  3. 可执行文件同目录的 schema.json");
    println!("  4. ~/configen/schema.json");
    println!();
    println!("快捷键: ? (在应用内打开帮助)");
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        match args[1].as_str() {
            "-v" | "--version" => {
                println!("{NAME} {VERSION}");
                return Ok(());
            }
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            other => {
                eprintln!("未知选项: {other}");
                eprintln!("试试 --help");
                std::process::exit(2);
            }
        }
    }

    let app = ConfigApp::new();
    let size = validate_window(app.schema.window);
    let title = effective_title(&app.schema).to_string();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([size.width as f32, size.height as f32])
            .with_title(title)
            // ⚠️ 必须显式设 IconData::default(),否则 eframe 会用内嵌的 egui 蓝 e
            // 调用 NSApplication.setApplicationIconImage,覆盖掉 .app 自带的 icon.icns。
            // 设为 default 后,eframe 内部转成 None,跳过覆盖 → macOS 走
            // Contents/Resources/icon.icns(Dock/cmd+Tab 显示我们自己设的图标)。
            // 证据:eframe-0.34.3/src/native/app_icon.rs:16-22 + epi.rs:328
            .with_icon(eframe::egui::IconData::default()),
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
