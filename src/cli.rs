//! 命令行参数解析与无 GUI 子命令(`--validate`).
//!
//! `parse_args` / `lint_schema` 是纯函数(不读环境、不碰文件系统),便于表驱动测试;
//! `run_validate` 负责 IO 与退出码.
//!
//! 一条重要语义:**显式 CLI 旗标强制 legacy 单 schema 模式**,与 `CONFIGEN_SCHEMA`
//! 环境变量不同 —— 后者保留旧的「不强制」语义以零回归.理由是显式旗标必须权威:
//! 如果 cwd 里存在 manifest.json 就能静默盖掉 `--schema`,用户看到的是「我传了参数
//! 却没生效」,这类坑最难排查.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::io::ConfigenFormat;
use crate::schema::{
    ConfigItem, ConfigSchema, OutputConfig, OutputFormat, ReloadPolicy, SaveMode,
    validate_config_paths, validate_item, validate_output, validate_post_save,
    validate_repaint_interval, validate_window,
};

/// GUI 启动选项,对应 `ConfigApp::new_with`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StartupOptions {
    /// 显式 schema 路径(强制 legacy 单 schema 模式).
    pub schema: Option<PathBuf>,
    /// 显式 manifest 路径.
    pub manifest: Option<PathBuf>,
    /// 覆盖 schema 的 output.path(强制 legacy 单 schema 模式).
    pub output: Option<PathBuf>,
}

/// 解析后的命令.
#[derive(Debug, Clone, PartialEq)]
pub enum CliCommand {
    Run(StartupOptions),
    PrintVersion,
    PrintHelp,
    Validate { schema: PathBuf },
}

/// 纯函数:argv(不含 argv[0])→ 命令.不读环境、不做 IO.
///
/// 文件存在性检查不在这里(那要 IO),放在 `main` 里启动前做 —— 这样本函数
/// 可以纯表驱动测试.
pub fn parse_args(args: &[String]) -> Result<CliCommand, String> {
    let mut opts = StartupOptions::default();
    let mut validate: Option<PathBuf> = None;
    let mut want_version = false;
    let mut want_help = false;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        // 需要值的旗标统一走这里:取下一项,缺了就报错(而不是把旗标本身当成值).
        let value = |i: &mut usize, name: &str| -> Result<PathBuf, String> {
            *i += 1;
            args.get(*i)
                .map(PathBuf::from)
                .ok_or_else(|| format!("{name} 缺少参数值"))
        };
        match arg {
            "-v" | "--version" => want_version = true,
            "-h" | "--help" => want_help = true,
            "--schema" => opts.schema = Some(value(&mut i, "--schema")?),
            "--manifest" => opts.manifest = Some(value(&mut i, "--manifest")?),
            "--output" => opts.output = Some(value(&mut i, "--output")?),
            "--validate" => validate = Some(value(&mut i, "--validate")?),
            other => return Err(format!("未知选项: {other}")),
        }
        i += 1;
    }

    // --help / --version 优先于其余组合(与多数 CLI 一致).
    if want_help {
        return Ok(CliCommand::PrintHelp);
    }
    if want_version {
        return Ok(CliCommand::PrintVersion);
    }

    if let Some(schema) = validate {
        if opts.schema.is_some() {
            return Err("--validate 自带路径,不要再给 --schema".to_string());
        }
        if opts.manifest.is_some() || opts.output.is_some() {
            return Err("--validate 不能与 --manifest / --output 同时使用".to_string());
        }
        return Ok(CliCommand::Validate { schema });
    }

    if opts.schema.is_some() && opts.manifest.is_some() {
        return Err("--schema 与 --manifest 不能同时使用".to_string());
    }
    if opts.output.is_some() && opts.manifest.is_some() {
        return Err("--output 只作用于单 schema 模式,不能与 --manifest 同时使用".to_string());
    }
    Ok(CliCommand::Run(opts))
}

/// 把 CLI 给的路径统一展开 `~`.
///
/// 单独一层而不塞进 `parse_args`:这一步要读 `$HOME`,而 `parse_args` 是纯函数
/// (便于表驱动测试、不依赖环境).
///
/// 只处理 `--schema` —— `--manifest` 由 `load_manifest_from` 内部展开,
/// `--output` 由 [`apply_output_override`] 内部展开.
pub fn expand_option_paths(mut opts: StartupOptions) -> StartupOptions {
    if let Some(p) = opts.schema.take() {
        opts.schema = Some(crate::schema::expand_tilde(&p));
    }
    opts
}

/// 用 `--output` 覆盖 schema 的 output 段.
///
/// 覆盖 `schema.output` 而不是事后塞 `session.output_path`:`output_path`、
/// 写盘用的 `format` / `create_parents` 全都是从 `schema.output` 派生的,
/// 改一处三处自动一致.
///
/// 格式由扩展名决定 —— 否则 `--output a.toml` 会写出 JSON 内容.
pub fn apply_output_override(schema: &mut ConfigSchema, out: &Path) {
    let path = crate::schema::expand_tilde(out);
    let format = match crate::io::detect_format(&path) {
        ConfigenFormat::Toml => OutputFormat::Toml,
        ConfigenFormat::Json => OutputFormat::Json,
    };
    let mut cfg = schema.output.clone().unwrap_or(OutputConfig {
        path: path.clone(),
        create_parents: true,
        save_mode: SaveMode::Auto,
        auto_save_interval_ms: None,
        reload_policy: ReloadPolicy::None,
        format,
    });
    cfg.path = path;
    cfg.format = format;
    schema.output = Some(cfg);
}

/// `--validate` 的报告.`errors` 非空 → 退出码 1.
#[derive(Debug, Default, PartialEq)]
pub struct LintReport {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// 解析 + 校验一份 schema 文本.纯函数,不碰文件系统.
///
/// **为什么不直接用 `parse_schema_with_warnings`**:那条路径面向「让程序跑起来」,
/// 于是把单项非法的 item 直接 `retain` 丢弃、把 window / output / post_save 静默
/// 归一化 —— 这些都不进 warnings.对一个校验器来说,那恰恰是最该报出来的东西.
///
/// 覆盖面要跟 `parse_schema_with_warnings` 的校验清单保持同步.`actions` 的归一化
/// (空 label / 空 commands 丢弃、timeout clamp)暂未纳入 —— 那是良性修正,
/// 且 DSL 侧另有 `validate_action_book` 把关.
pub fn lint_schema(raw: &str, path: &Path) -> LintReport {
    let mut report = LintReport::default();

    let parsed: Result<ConfigSchema, String> = match crate::io::detect_format(path) {
        ConfigenFormat::Toml => toml::from_str(raw).map_err(|e| e.to_string()),
        ConfigenFormat::Json => serde_json::from_str(raw).map_err(|e| e.to_string()),
    };
    let schema = match parsed {
        Ok(s) => s,
        Err(detail) => {
            report.errors.push(format!("解析失败:{detail}"));
            return report;
        }
    };

    for item in &schema.configs {
        if let Err(e) = validate_item(item) {
            report.errors.push(format!("配置项 {:?}:{e}", item.key));
        }
    }
    if let Some(groups) = &schema.groups {
        for g in groups {
            for item in &g.items {
                if let Err(e) = validate_item(item) {
                    report
                        .errors
                        .push(format!("分组 {:?} 的配置项 {:?}:{e}", g.key, item.key));
                }
            }
        }
    }

    // 路径冲突.收集方式必须与 `parse_schema_with_warnings` 一致,否则同一份 schema
    // 在 lint 与运行时会有两种结论.
    //
    // 分两步,不能用 `all_items()`:那个方法会按 key 去重,于是顶层重复 key 检测不出来.
    //   1) 顶层 configs 原样传(不去重)—— 重复 key 靠这一步抓;
    //   2) 有 groups 时再按「顶层 group==None 优先、按 key 去重」收集一遍 —— 捕捉
    //      group.items 与顶层之间的路径冲突.
    if let Err(e) = validate_config_paths(&schema.configs) {
        report.errors.push(format!("配置路径冲突:{e}"));
    }
    if let Some(groups) = &schema.groups {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut all: Vec<ConfigItem> = Vec::with_capacity(schema.configs.len());
        for item in schema.configs.iter().filter(|i| i.group.is_none()) {
            if seen.insert(item.key.as_str()) {
                all.push(item.clone());
            }
        }
        for g in groups {
            for item in &g.items {
                if seen.insert(item.key.as_str()) {
                    all.push(item.clone());
                }
            }
        }
        if let Err(e) = validate_config_paths(&all) {
            // 可能与上一步报的是同一个冲突,去重一次.
            let msg = format!("配置路径冲突:{e}");
            if !report.errors.contains(&msg) {
                report.errors.push(msg);
            }
        }
    }

    // 归一化差异:validate_* 家族对非法值是静默修正的,这里用「修正结果 ≠ 原值」
    // 把被悄悄改掉的地方报成 warning —— 不必新写任何校验逻辑.
    if let Some(w) = schema.window
        && validate_window(Some(w)) != w
    {
        report
            .warnings
            .push("window 有非法值,运行时会回退默认".to_string());
    }
    if validate_output(schema.output.clone()) != schema.output {
        report
            .warnings
            .push("output 有非法值,运行时会回退默认".to_string());
    }
    if validate_post_save(schema.post_save.clone()) != schema.post_save {
        report
            .warnings
            .push("post_save 有非法值,运行时会回退默认".to_string());
    }
    if validate_repaint_interval(schema.repaint_interval_ms) != schema.repaint_interval_ms {
        report
            .warnings
            .push("repaint_interval_ms 越界,运行时会禁用固定重绘".to_string());
    }
    if let Some(o) = &schema.output
        && let Some(msg) = crate::schema::output_format_path_warning(o)
    {
        report.warnings.push(msg);
    }

    report
}

/// `--validate` 的 IO 层:读文件 → lint → 诊断打到 stderr.
///
/// 退出码:0 通过 / 1 schema 非法 / 2 文件读不到.
/// (用法错误的 2 由 `main` 在 `parse_args` 失败时返回,与这里同码但语义不同 ——
/// 两者都是「没法校验」,调用方只需判非 0.)
pub fn run_validate(path: &Path) -> i32 {
    // `--validate "~/x.json"`:带引号的 `~` shell 不会展开,这里补上.
    let path = crate::schema::expand_tilde(path);
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(e) => {
            eprintln!("无法读取 {}:{e}", path.display());
            return 2;
        }
    };
    let report = lint_schema(&raw, &path);
    for w in &report.warnings {
        eprintln!("warning: {w}");
    }
    if report.errors.is_empty() {
        println!("OK  {}", path.display());
        return 0;
    }
    for e in &report.errors {
        eprintln!("error: {e}");
    }
    eprintln!("{} 校验失败:{} 项错误", path.display(), report.errors.len());
    1
}
