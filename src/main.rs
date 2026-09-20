use configen::app::ConfigApp;
use configen::cli::{CliCommand, expand_option_paths, parse_args, run_validate};
use configen::info::{NAME, VERSION};
use configen::schema::{effective_title, validate_window};

fn print_help() {
    println!("{NAME} {VERSION}");
    println!();
    println!("用法: {NAME} [选项]");
    println!();
    println!("选项:");
    println!("  -v, --version        显示版本号");
    println!("  -h, --help           显示本帮助");
    println!("      --schema <路径>   指定 schema 文件(JSON / TOML)");
    println!("      --manifest <路径> 指定 manifest 文件");
    println!("      --output <路径>   覆盖 schema 里写的 output 路径");
    println!("      --validate <路径> 只校验 schema / manifest 文件、不开窗口");
    println!("                        传的是哪种由文件内容决定");
    println!("                        退出码:0 通过 / 1 文件非法 / 2 读不到文件");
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
    println!("  全部落空 → 使用内置示例 schema,并在启动时弹出提示.");
    println!();
    println!("manifest.json 按相同的 4 级顺序查找(CONFIGEN_MANIFEST 优先):");
    println!("  1. $CONFIGEN_MANIFEST");
    println!("  2. 当前目录的 manifest.json");
    println!("  3. 可执行文件同目录的 manifest.json");
    println!("  4. ~/configen/manifest.json");
    println!("  未找到 → 走 legacy 单 schema 模式,不创建空 manifest.");
    println!();
    println!("注意:--schema / --output 强制走 legacy 单 schema 模式并忽略 manifest;");
    println!("      CONFIGEN_SCHEMA 没有这个强制语义(manifest 仍然优先),保持向后兼容.");
    println!();
    println!("快捷键: ? (在应用内打开帮助)");
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse_args(&args) {
        Ok(CliCommand::Run(opts)) => expand_option_paths(opts),
        Ok(CliCommand::PrintVersion) => {
            println!("{NAME} {VERSION}");
            return Ok(());
        }
        Ok(CliCommand::PrintHelp) => {
            print_help();
            return Ok(());
        }
        Ok(CliCommand::Validate { schema }) => std::process::exit(run_validate(&schema)),
        Err(e) => {
            eprintln!("{e}");
            eprintln!("用 --help 查看用法");
            std::process::exit(2);
        }
    };
    // 显式指定的文件在启动 eframe 之前先校验存在性.
    // 否则路径打错会静默回退到内置示例 schema —— 用户又一次不知道自己在编辑什么.
    for (flag, path) in [("--schema", &opts.schema), ("--manifest", &opts.manifest)] {
        if let Some(p) = path
            && !p.is_file()
        {
            eprintln!("{flag} 指定的文件不存在: {}", p.display());
            std::process::exit(2);
        }
    }

    let app = ConfigApp::new_with(opts);
    // 兼容 legacy 模式:必有 active;多 session 模式可能为空(空 manifest).
    let schema_for_size = app.first_schema_or_default();
    let size = validate_window(schema_for_size.window);
    let title = effective_title(&schema_for_size).to_string();

    // 启动期视口:`inner_size` / `min_inner_size` / `resizable` / `always_on_top`
    // 都是已知信息,直接塞进 NativeOptions.
    //
    // `position` 例外:preset 模式需要 monitor 尺寸推导屏幕坐标,而 eframe 在
    // `run_native` 调用前拿不到 monitor 信息;preset 推迟到首帧,由 ConfigApp
    // 用 `pending_viewport_cmds` 发 `ViewportCommand::OuterPosition`.
    // 坐标模式(x, y)在本段直接 with_position(屏幕坐标,无需 monitor).
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([size.width, size.height])
        .with_min_inner_size([size.min_width, size.min_height])
        .with_resizable(size.resizable)
        .with_title(title)
        // 空 IconData 会阻止 eframe 注入默认图标,让 macOS 使用 .app 内的 icon.icns.
        .with_icon(eframe::egui::IconData::default());

    // 启动期:`with_always_on_top()` 在 egui 0.35 是无参数方法(总是开启),
    // 所以只能"开 / 不开"二选一.always_on_top=false 时不调用即可.
    if size.always_on_top {
        viewport = viewport.with_always_on_top();
    }

    if let (Some(x), Some(y)) = (size.x, size.y) {
        viewport = viewport.with_position(egui::pos2(x, y));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native("Configen", options, Box::new(|_cc| Ok(Box::new(app))))
}
