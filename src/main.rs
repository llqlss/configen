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
    println!("      --json            配合 --validate:结果以一行 JSON 写到 stdout");
    println!(
        "                        形如 {{\"path\":…,\"ok\":…,\"errors\":[…],\"warnings\":[…]}}"
    );
    println!("      --log <路径>      把启动/运行期日志同时写入该文件");
    println!("                        覆盖 manifest 里的日志路径并强制开启;");
    println!("                        max_size_kb / keep_archives 仍从 manifest 合并");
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
        Ok(CliCommand::Validate { schema, json }) => {
            std::process::exit(run_validate(&schema, json))
        }
        Err(e) => {
            eprintln!("{e}");
            eprintln!("用 --help 查看用法");
            std::process::exit(2);
        }
    };
    // 日志 sink 在"显式文件存在性校验"之前就位,理由有两条:
    //   1. 它是启动期最早该生效的设施 —— 后面任何一条早期诊断都该落盘.
    //   2. `--log` 指定的文件本来就不存在(sink 的职责就是创建它),所以它
    //      **绝不能**进下面那个存在性校验循环,否则开日志这个动作自己会 exit(2).
    //
    // 这里只处理 `--log`:配置文件里的日志配置(manifest.log)要等 manifest 读完
    // 才知道,由 `boot.rs` 在 schema 加载前调 `configure` 接上。自报家门的那行也
    // 跟着挪到那边 —— 在这里打的话,manifest 配的路径永远不出现在日志文件里。
    configen::log::init(opts.log.as_deref());
    // `CONFIGEN_LOG` 已废弃(与 `--log` 功能完全重叠)。**不能静默忽略** ——
    // 否则用户的日志会毫无解释地消失。只在 sink 真的没开时提示,免得在
    // `--log` 也给了的情况下误导他以为日志没生效。
    if std::env::var("CONFIGEN_LOG").is_ok() && configen::log::log_file_path().is_none() {
        eprintln!("警告:环境变量 CONFIGEN_LOG 已废弃,请改用 --log,或在 manifest 里配 log.system");
    }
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
        // 窗口几何归 schema 管(`window.width` / `height` / `x` / `y`,ADR 0004),
        // **不归上次会话管**.eframe 的 `persist_window` 默认 true:只要有存下来的
        // `WindowSettings`,下次启动就优先采用它的尺寸与位置,压过上面刚设好的
        // `viewport` —— 那样第二次启动起 schema 里的 `window` 就再也不生效了.
        // 关掉之后 eframe 既不写那个键,也读不到它(见 `epi_integration::save` 的
        // gating).UI 状态(滚动位置 / 折叠 / 侧边栏宽度)不受影响,照常保留.
        persist_window: false,
        ..Default::default()
    };

    // 界面语言的恢复只能在拿到 `CreationContext` 之后做:存档从它身上来,而
    // `ConfigApp::new_with` 的签名不带它(离屏渲染测试与若干集成测试直接调那个
    // 函数),为一条恢复路径改它会牵动一片.放在这里还保证语言在第一帧之前定下来.
    eframe::run_native(
        "Configen",
        options,
        Box::new(|cc| {
            let mut app = app;
            app.restore_lang(cc.storage);
            app.restore_window_geometry(cc.storage);
            Ok(Box::new(app))
        }),
    )
}
