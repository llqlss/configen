use configen::app::ConfigApp;
use configen::cli::{CliCommand, build_cli, expand_option_paths, parse_args, run_validate};
use configen::info::{NAME, VERSION};
use configen::schema::{effective_title, validate_window};

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse_args(&args) {
        Ok(CliCommand::Run(opts)) => expand_option_paths(opts),
        Ok(CliCommand::PrintVersion) => {
            configen::cli::write_stdout(&format!("{NAME} {VERSION}\n"));
            return Ok(());
        }
        Ok(CliCommand::PrintHelp(text)) => {
            configen::cli::write_stdout(&text);
            return Ok(());
        }
        Ok(CliCommand::InstallCli) => std::process::exit(configen::cli::install::run_cli()),
        Ok(CliCommand::Validate {
            paths,
            json,
            strict,
        }) => std::process::exit(run_validate(&paths, json, strict)),
        Ok(CliCommand::Completion { shell }) => {
            // 先生成到内存再写:让补全也走 `write_stdout`,与其他 stdout 出口同一条
            // EPIPE 防御(输出变大时不会再踩 `print!` 的 panic).
            let mut buf = Vec::new();
            clap_complete::generate(shell, &mut build_cli(), NAME, &mut buf);
            configen::cli::write_stdout(&String::from_utf8_lossy(&buf));
            return Ok(());
        }
        Ok(CliCommand::Keys {
            schema,
            json,
            include_hidden,
            show_secrets,
        }) => std::process::exit(configen::cli::query::run_keys_with_opts(
            &schema,
            json,
            include_hidden,
            show_secrets,
        )),
        Ok(CliCommand::Dump {
            schema,
            format,
            defaults,
        }) => std::process::exit(configen::cli::query::run_dump(&schema, format, defaults)),
        Ok(CliCommand::Set {
            schema,
            assignments,
            set_json,
            file,
            format,
            dry_run,
            json,
            run_actions,
            force,
            check,
            create_parents,
        }) => std::process::exit(configen::cli::set::run_set(
            &schema,
            &assignments,
            &set_json,
            file.as_deref(),
            format.map(|s| match s.as_str() {
                "toml" => configen::schema::OutputFormat::Toml,
                _ => configen::schema::OutputFormat::Json,
            }),
            dry_run,
            json,
            run_actions,
            force,
            check,
            create_parents,
        )),
        Ok(CliCommand::TestCase {
            schema,
            cases,
            filter,
            list,
            exact,
            json,
        }) => std::process::exit(configen::cli::test::run_test(
            &schema,
            &cases,
            filter.as_deref(),
            list,
            exact,
            json,
        )),
        Ok(CliCommand::Init {
            config,
            output,
            force,
            json,
            defaults,
        }) => std::process::exit(configen::cli::init::run_init(
            &config,
            output.as_deref(),
            force,
            json,
            &defaults,
        )),
        Ok(CliCommand::MetaSchema { write, force }) => std::process::exit(
            configen::cli::meta::run_meta_schema(write.as_deref(), force),
        ),
        Ok(CliCommand::Doctor {
            schema,
            json,
            trust_actions,
            no_actions,
        }) => std::process::exit(configen::cli::doctor::run_doctor(
            schema.as_deref(),
            json,
            trust_actions,
            no_actions,
        )),
        Ok(CliCommand::Diff {
            schema,
            left,
            right,
            format,
            json,
            exit_code,
        }) => std::process::exit(configen::cli::diff::run_diff(
            &schema,
            &left,
            &right,
            format.map(|s| match s.as_str() {
                "toml" => configen::io::ConfigenFormat::Toml,
                _ => configen::io::ConfigenFormat::Json,
            }),
            json,
            exit_code,
        )),
        Ok(CliCommand::Merge {
            schema,
            left,
            right,
            prefer_mine,
            output,
        }) => std::process::exit(configen::cli::merge::run_merge(
            &schema,
            &left,
            &right,
            prefer_mine,
            output.as_deref(),
        )),
        Ok(CliCommand::Mcp { schema }) => {
            std::process::exit(configen::cli::mcp::run_mcp(schema.as_deref()))
        }
        Ok(CliCommand::History {
            schema,
            json,
            restore,
        }) => std::process::exit(configen::cli::history::run_history(
            &schema,
            json,
            restore.as_deref(),
        )),
        Ok(CliCommand::Check {
            schema,
            json,
            file,
            strict,
        }) => std::process::exit(configen::cli::query::run_check(
            &schema,
            json,
            file.as_deref(),
            strict,
        )),
        Err(e) => {
            configen::cli::write_stderr(&format!("{e}\n"));
            std::process::exit(2);
        }
    };
    configen::log::set_quiet(opts.quiet);
    // 日志 sink 在"显式文件存在性校验"之前就位,理由有两条:
    //   1. 它是启动期最早该生效的设施 —— 后面任何一条早期诊断都该落盘.
    //   2. `--log` 指定的文件本来就不存在(sink 的职责就是创建它),所以它
    //      **绝不能**进下面那个存在性校验循环,否则开日志这个动作自己会 exit(2).
    //
    // 这里只处理 `--log`:配置文件里的日志配置(manifest.log)要等 manifest 读完
    // 才知道,由 `boot.rs` 在 schema 加载前调 `configure` 接上.自报家门的那行也
    // 跟着挪到那边 —— 在这里打的话,manifest 配的路径永远不出现在日志文件里.
    configen::log::init(opts.log.as_deref());
    // 显式指定的文件在启动 eframe 之前先校验存在性与可读性.
    // 否则路径打错会静默回退到内置示例 schema —— 用户又一次不知道自己在编辑什么.
    // 只查 is_file 不够:存在但读不了(无权限 / 非 UTF-8)会被 `load_schema_for`
    // 的读错误回退接住,照样开窗 —— 脚本把窗口当终点就永远挂住.
    // `form` 模式对读失败早已在开窗前 exit(2),这里把 `edit` / `--manifest`
    // 补成同一契约:错误含路径 + 非零退出,绝不静默开 GUI.
    for (what, path) in [("schema", &opts.schema), ("manifest", &opts.manifest)] {
        if let Some(p) = path {
            if !p.is_file() {
                // 目录和「不存在」分开说:`is_file` 对两者都是 false,而它们该怎么修完全不同.
                let why = if p.is_dir() {
                    "路径是目录,不是文件"
                } else {
                    "路径不存在"
                };
                configen::cli::write_stderr(&format!("{what} {why}: {}\n", p.display()));
                std::process::exit(2);
            }
            if let Err(e) = std::fs::read_to_string(p) {
                configen::cli::write_stderr(&format!("无法读取 {what}: {}:{e}\n", p.display()));
                std::process::exit(2);
            }
        }
    }

    // form 模式先把坏 schema 拦在窗口之外:脚本调用者拿不到「示例表单」这种假数据.
    if opts.form {
        let path = opts.schema.as_ref().expect("form 模式必有 schema");
        match std::fs::read_to_string(path) {
            Ok(raw) => {
                let report = configen::cli::lint_file(&raw, path, configen::i18n::Lang::Zh);
                if !report.errors.is_empty() {
                    let mut diag = String::new();
                    for e in &report.errors {
                        diag.push_str(&format!("error: {e}\n"));
                    }
                    configen::cli::write_stderr(&diag);
                    std::process::exit(2);
                }
                if !report.warnings.is_empty() {
                    let mut diag = String::new();
                    for w in &report.warnings {
                        diag.push_str(&format!("warning: {w}\n"));
                    }
                    configen::cli::write_stderr(&diag);
                }
            }
            Err(e) => {
                configen::cli::write_stderr(&format!("无法读取 {}:{e}\n", path.display()));
                std::process::exit(2);
            }
        }
    }

    let app = ConfigApp::new_with(opts);
    // form 模式:app 被 move 进 eframe 之后就拿不到结果槽了,先取 clone.
    let form_slot = app.form_result_slot();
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
        // 窗口几何归 schema 管(`window.width` / `height` / `x` / `y`,ADR 0004);
        // schema 没写 `window` 段时归 `configen.window`(ADR 0005,首帧发
        // `ViewportCommand`),两份都不走 eframe 的 `WindowSettings`.
        // `persist_window` 只 gate **写**(`epi_integration::save`);读是无条件的、
        // 发生在 app 构造之前,所以这里关掉它只是不再由 eframe 写一份.
        // UI 状态(滚动位置 / 折叠 / 侧边栏宽度)不受影响,照常保留.
        persist_window: false,
        ..Default::default()
    };

    // 界面语言的恢复只能在拿到 `CreationContext` 之后做:存档从它身上来,而
    // `ConfigApp::new_with` 的签名不带它(离屏渲染测试与若干集成测试直接调那个
    // 函数),为一条恢复路径改它会牵动一片.放在这里还保证语言在第一帧之前定下来.
    let result = eframe::run_native(
        "Configen",
        options,
        Box::new(|cc| {
            let mut app = app;
            app.restore_lang(cc.storage);
            app.restore_window_geometry(cc.storage);
            Ok(Box::new(app))
        }),
    );

    // form 模式:提交成功才写 stdout;关窗 / 取消的槽仍是 None.
    if let Some(slot) = form_slot {
        match result {
            Ok(()) => {
                let (body, code) = configen::cli::form_result(&slot);
                if let Some(body) = body {
                    // 与其他 stdout 出口同一条 EPIPE 防御:管道下游提前关闭不算失败,
                    // 其余写失败必须报出来 —— 静默吞掉等于让脚本拿着空结果当成功.
                    configen::cli::write_stdout(&body);
                }
                std::process::exit(code);
            }
            Err(e) => {
                configen::cli::write_stderr(&format!("{e}\n"));
                std::process::exit(2);
            }
        }
    }
    result
}
