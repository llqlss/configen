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
    println!("  CONFIGEN_SCHEMA    指定 schema.json 路径");
    println!("  CONFIGEN_MANIFEST  指定 manifest.json 路径(最高优先级,override home/cwd)");
    println!("  CONFIGEN_QUIET=1 抑制启动期日志");
    println!();
    println!("启动时按 4 级顺序查找 schema.json:");
    println!("  1. $CONFIGEN_SCHEMA");
    println!("  2. 当前目录的 schema.json");
    println!("  3. 可执行文件同目录的 schema.json");
    println!("  4. ~/configen/schema.json");
    println!();
    println!("manifest.json 按相同的 4 级顺序查找(CONFIGEN_MANIFEST 优先):");
    println!("  1. $CONFIGEN_MANIFEST");
    println!("  2. 当前目录的 manifest.json");
    println!("  3. 可执行文件同目录的 manifest.json");
    println!("  4. ~/configen/manifest.json");
    println!("  未找到 → 走 legacy 单 schema 模式,不创建空 manifest.");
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
    // 兼容 legacy 模式:必有 active;多 session 模式可能为空(空 manifest).
    let schema_for_size = app.first_schema_or_default();
    let size = validate_window(schema_for_size.window.clone());
    let title = effective_title(&schema_for_size).to_string();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([size.width as f32, size.height as f32])
            .with_title(title)
            // 空 IconData 会阻止 eframe 注入默认图标,让 macOS 使用 .app 内的 icon.icns.
            .with_icon(eframe::egui::IconData::default()),
        ..Default::default()
    };

    eframe::run_native("Configen", options, Box::new(|_cc| Ok(Box::new(app))))
}
