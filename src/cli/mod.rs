//! 命令行参数解析与无 GUI 子命令.
//!
//! 参数结构由 clap 定义(多级子命令 + 每个命令自己的 `--help`);`parse_args` 做
//! 「clap matches → [`CliCommand`]」映射,并在启动前校验路径冲突.路径校验会读取
//! schema/manifest 来比对 `--log` 与声明的 `output.path`,因此这一步不是纯函数;
//! 映射本身没有副作用.`lint_schema` 仍是纯函数;`run_validate` 负责 IO 与退出码.
//!
//! 一条重要语义:**显式 schema 参数强制 legacy 单 schema 模式**,与 `CONFIGEN_SCHEMA`
//! 环境变量不同 —— 后者保留旧的「不强制」语义以零回归.理由是显式参数必须权威:
//! 如果 cwd 里存在 manifest.json 就能静默盖掉 `edit schema.json`,用户看到的是
//! 「我传了参数却没生效」,这类坑最难排查.

pub mod diff;
pub mod doctor;
pub mod history;
pub mod init;
pub mod install;
pub mod mcp;
pub mod merge;
pub mod meta;
pub mod query;
pub mod set;
pub mod test;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};

use crate::i18n::{Lang, t, t_fmt};
use crate::io::ConfigenFormat;
use crate::schema::{
    ActionAlignKind, AlignKind, BoolWidget, ChoicesStyle, ConfigItem, ConfigSchema, ConfigType,
    DEFAULT_POST_SAVE_TIMEOUT_MS, DividerStyleKind, Emphasis, MANIFEST_VERSION,
    MAX_AUTO_SAVE_INTERVAL_MS, MAX_POST_SAVE_TIMEOUT_MS, MIN_TEXT_CONTRAST, Manifest, NumberFormat,
    NumberWidget, OutputConfig, OutputFormat, PathKind, PostSaveConfig, PresetKind, ReloadPolicy,
    SaveMode, THEMES, WidthStrategy, contrast_ratio, validate_action_book, validate_actions,
    validate_config_paths, validate_item, validate_output, validate_post_save,
    validate_repaint_interval, validate_window,
};
// `spacing` 没有 `pub use` 到 schema 顶层(其余子模块都有),所以只能走全路径.
use crate::schema::spacing::SpacingScale;

/// GUI 启动选项,对应 `ConfigApp::new_with`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StartupOptions {
    /// 显式 schema 路径(强制 legacy 单 schema 模式).
    pub schema: Option<PathBuf>,
    /// 显式 manifest 路径.
    pub manifest: Option<PathBuf>,
    /// 覆盖 schema 的 output.path(强制 legacy 单 schema 模式).
    pub output: Option<PathBuf>,
    /// `--log <路径>`:把 `info!` 的启动/运行期日志同时落盘到这个文件.
    ///
    /// 覆盖 manifest 的 `log.system.path` 并强制开启.**不影响模式选择** ——
    /// 既不像 schema 参数那样强制 legacy,也不参与文件存在性校验(文件由日志
    /// sink 创建,本来就不存在).
    pub log: Option<PathBuf>,
    /// `form` 模式:一次性表单,提交后把结果写到 stdout 并退出.
    pub form: bool,
    /// `form --json`:stdout 强制 JSON(不改变写盘格式).
    pub json: bool,
    /// 抑制启动期日志(等价于 `CONFIGEN_QUIET=1`,优先级更高).
    pub quiet: bool,
    /// 允许隐式发现(cwd)的 schema 执行 load/save action.
    pub trust_actions: bool,
    /// 禁止执行任何 schema action(含 click / save / load).
    pub no_actions: bool,
}

/// 解析后的命令.
#[derive(Debug, Clone, PartialEq)]
pub enum CliCommand {
    Run(StartupOptions),
    PrintVersion,
    /// clap 渲染好的帮助文本(含 `configen help <cmd>` 的上下文).
    PrintHelp(String),
    Validate {
        paths: Vec<PathBuf>,
        json: bool,
        strict: bool,
    },
    Completion {
        shell: clap_complete::Shell,
    },
    /// 列出 schema 字段(只读).
    Keys {
        schema: PathBuf,
        json: bool,
        include_hidden: bool,
        show_secrets: bool,
    },
    /// 输出合并后的完整配置(只读).
    Dump {
        schema: PathBuf,
        /// None = 跟随 schema 的 `output.format`.
        format: Option<OutputFormat>,
        defaults: bool,
    },
    /// 无头修改配置.
    Set {
        schema: PathBuf,
        assignments: Vec<String>,
        set_json: Vec<String>,
        file: Option<PathBuf>,
        format: Option<String>,
        dry_run: bool,
        json: bool,
        run_actions: bool,
        force: bool,
        check: bool,
        create_parents: bool,
    },
    /// 跑 schema 案例文件(不写盘、不执行 action).
    TestCase {
        schema: PathBuf,
        cases: PathBuf,
        filter: Option<String>,
        list: bool,
        exact: bool,
        json: bool,
    },
    /// 从现有配置文件反推 schema.
    Init {
        config: PathBuf,
        output: Option<PathBuf>,
        force: bool,
        json: bool,
        defaults: String,
    },
    /// 输出 schema 文件的 meta-schema(JSON Schema 2020-12).
    MetaSchema {
        /// 写到文件;不传则输出到 stdout
        write: Option<PathBuf>,
        /// 覆盖已存在的、内容不同的文件
        force: bool,
    },
    /// 诊断 schema / manifest / output / action.
    Doctor {
        schema: Option<PathBuf>,
        json: bool,
        trust_actions: bool,
        no_actions: bool,
    },
    /// 对比两份配置文件(只读).
    Diff {
        schema: PathBuf,
        left: String,
        right: String,
        format: Option<String>,
        json: bool,
        exit_code: bool,
    },
    /// 按字段选择 mine / theirs 并写出合并结果
    Merge {
        schema: PathBuf,
        left: String,
        right: String,
        prefer_mine: bool,
        output: Option<PathBuf>,
    },
    /// 启动只读 MCP stdio server
    Mcp {
        schema: Option<PathBuf>,
    },
    /// 列出 / 恢复 output 的历史备份
    History {
        schema: PathBuf,
        json: bool,
        restore: Option<PathBuf>,
    },
    /// 报告配置文件里不会生效的键 / 值(只读).
    Check {
        schema: PathBuf,
        json: bool,
        file: Option<PathBuf>,
        strict: bool,
    },
    /// 把当前 App 二进制链接到 /usr/local/bin/configen
    InstallCli,
}
/// clap 的命令树.`parse_args` 与 `main` 共用这一份定义.
#[derive(Parser, Debug)]
#[command(
    name = "configen",
    about = "JSON schema 驱动的配置编辑器.",
    disable_version_flag = true,
    override_usage = "configen [OPTIONS] [COMMAND]\n       configen [OPTIONS]          无 COMMAND 时打开编辑器(等同 edit)",
    after_help = "常见任务:\n  首次写 schema: configen init config.json → 按打印的下一步运行 configen edit\n  校验 schema: configen validate schema.json\n  诊断问题: configen doctor schema.json\n  无头修改: configen set schema.json key=value --dry-run\n\n环境变量:\n  CONFIGEN_SCHEMA / CONFIGEN_MANIFEST  指定 schema / manifest 路径(查找顺序第 1 级)\n  CONFIGEN_TRUST_ACTIONS=1             显式信任隐式发现的 load/save action\n  CONFIGEN_QUIET=1                     抑制启动期日志(等价 -q)\n\nschema / manifest 按 4 级查找:\n  $CONFIGEN_* → 当前目录 → 可执行文件同目录 → ~/configen/\n\n显式 schema 参数 / --output 强制 legacy 单 schema 模式(忽略 manifest).\n\n退出码:\n  validate: 0 全部通过 / 1 有错误(或 --strict 下有警告) / 2 有文件读不到\n  form:     0 成功 / 1 取消 / 2 启动或参数错误 / 3 已输出但 save action 失败\n  keys:     0 成功 / 2 读不到或 schema 非法\n  dump:     0 成功 / 1 渲染失败 / 2 读不到或 schema 非法\n  check:    0 没有不会生效的键 / 1 有 / 2 读不到 schema 或配置文件
  diff:     0 无差异 / 1 有差异(仅 --exit-code) / 2 读不到或解析失败
  merge:    0 成功 / 2 读不到、参数错误或写出失败
  history:  0 成功 / 2 读不到、没有 output 或恢复失败
  mcp:      0 正常退出 / 2 schema 读不到
  doctor:   0 检查完成 / 2 读不到或解析失败
  test:     0 全过 / 1 有失败 / 2 文件或解析错误
  init:     0 成功 / 1 输入错误或拒绝覆盖
  meta-schema: 0 成功 / 2 写文件失败
  set:      0 成功 / 1 输入或校验错误 / 2 写冲突或 IO 错误 / 3 action 失败
  install-cli: 0 成功 / 1 取消或失败"
)]
struct Cli {
    /// 显示版本号
    #[arg(short = 'v', long = "version", global = true, action = clap::ArgAction::SetTrue)]
    version: bool,
    /// 抑制启动期日志(仅对默认启动 / edit / form 有效)
    //
    // 不是 global:validate / completion 没有日志可抑制,global 会让 --quiet
    // 出现在它们的 --help 里、却在传参时报错.只有 edit / form 各自声明一份.
    #[arg(short = 'q', long = "quiet")]
    quiet: bool,
    /// 允许 cwd 自动发现的 schema 执行 load/save action
    #[arg(long = "trust-actions", global = true)]
    trust_actions: bool,
    /// 禁止执行任何 schema action
    #[arg(long = "no-actions", global = true)]
    no_actions: bool,
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// 打开 GUI 编辑器(无参数时的默认命令)
    Edit(EditArgs),
    /// 一次性表单:填完提交,结果写到 stdout
    Form(FormArgs),
    /// 校验 schema / manifest 文件
    Validate(ValidateArgs),
    /// 生成 shell 补全
    Completion(CompletionArgs),
    /// 列出字段 key / 类型 / 默认值
    Keys(KeysArgs),
    /// 输出合并后的完整配置
    Dump(DumpArgs),
    /// 无头修改配置(默认不执行 action)
    Set(SetArgs),
    /// 跑 schema 案例文件
    #[command(name = "test")]
    TestCase(TestCaseArgs),
    /// 从现有配置文件反推 schema
    Init(InitArgs),
    /// 输出 schema 文件的 meta-schema
    MetaSchema(MetaSchemaArgs),
    /// 诊断 schema / manifest / output / action
    Doctor(DoctorArgs),
    /// 对比两份配置文件(只读)
    Diff(DiffArgs),
    /// 按字段选择 mine / theirs 并写出合并结果
    Merge(MergeArgs),
    /// 启动只读 MCP stdio server
    Mcp(McpArgs),
    /// 列出 / 恢复 output 的历史备份
    History(HistoryArgs),
    /// 报告配置文件里不会生效的键 / 值
    Check(CheckArgs),
    /// 把当前 App 二进制链接到 /usr/local/bin/configen
    InstallCli,
    /// 打印版本号
    Version,
}

#[derive(Args, Debug)]
struct EditArgs {
    /// schema 文件(JSON / TOML);不传则按 4 级顺序查找
    #[arg(conflicts_with = "manifest")]
    schema: Option<PathBuf>,
    /// manifest 文件
    #[arg(short = 'm', long, conflicts_with = "output")]
    manifest: Option<PathBuf>,
    /// 覆盖 schema 的 output 路径
    #[arg(short = 'o', long)]
    output: Option<PathBuf>,
    /// 运行日志落盘
    #[arg(long)]
    log: Option<PathBuf>,
    /// 抑制启动期日志
    #[arg(short = 'q', long)]
    quiet: bool,
}

#[derive(Args, Debug)]
struct FormArgs {
    /// schema 文件(JSON / TOML)
    schema: PathBuf,
    /// 覆盖 schema 的 output 路径
    #[arg(short = 'o', long)]
    output: Option<PathBuf>,
    /// stdout 强制输出 JSON(不改变写盘格式)
    #[arg(long)]
    json: bool,
    /// 运行日志落盘
    #[arg(long)]
    log: Option<PathBuf>,
    /// 抑制启动期日志
    #[arg(short = 'q', long)]
    quiet: bool,
}

#[derive(Args, Debug)]
struct ValidateArgs {
    /// 要校验的文件;schema 还是 manifest 由内容决定
    #[arg(required = true, num_args = 1..)]
    paths: Vec<PathBuf>,
    /// 结果以一行 JSON 写到 stdout
    #[arg(long)]
    json: bool,
    /// 有警告也算失败(warning 默认只打印,不影响退出码)
    #[arg(long)]
    strict: bool,
}

#[derive(Args, Debug)]
struct CompletionArgs {
    /// 目标 shell
    shell: clap_complete::Shell,
}

#[derive(Args, Debug)]
struct KeysArgs {
    /// schema 文件(JSON / TOML)
    schema: PathBuf,
    /// 结果以 JSON 数组写到 stdout(默认是 TSV)
    #[arg(long)]
    json: bool,
    /// 连 hidden: true 的字段也列出(默认隐藏)
    #[arg(long)]
    include_hidden: bool,
    /// 回显 secret 字段的默认值(默认输出 null)
    #[arg(long)]
    show_secrets: bool,
}

#[derive(Args, Debug)]
struct DumpArgs {
    /// schema 文件(JSON / TOML)
    schema: PathBuf,
    /// stdout 格式;不传则跟随 schema 的 output.format
    #[arg(long, value_parser = ["json", "toml"])]
    format: Option<String>,
    /// 只输出 schema 默认值,不读 output 文件(拿干净模板用)
    #[arg(long)]
    defaults: bool,
}

#[derive(Args, Debug)]
struct SetArgs {
    /// schema 文件(JSON / TOML)
    schema: PathBuf,
    /// key=value;可重复
    #[arg(value_name = "KEY=VALUE")]
    assignments: Vec<String>,
    /// key=<json>;可重复,显式按 JSON 解析
    #[arg(long = "set-json", value_name = "KEY=JSON")]
    set_json: Vec<String>,
    /// 目标文件;默认 schema.output.path
    #[arg(long, value_name = "PATH")]
    file: Option<PathBuf>,
    /// 目标格式;默认按扩展名 / schema.output.format
    #[arg(long, value_parser = ["json", "toml"])]
    format: Option<String>,
    /// 只打印将写入的内容,不落盘
    #[arg(long)]
    dry_run: bool,
    /// 结果以一行 JSON 写到 stdout
    #[arg(long)]
    json: bool,
    /// 保存成功后执行 save action(--no-actions / CONFIGEN_NO_ACTIONS 可压过)
    #[arg(long)]
    run_actions: bool,
    /// 忽略写前检查冲突
    #[arg(long)]
    force: bool,
    /// 只检查可写性/冲突,不落盘
    #[arg(long)]
    check: bool,
    /// 父目录不存在时创建
    #[arg(long)]
    create_parents: bool,
}

#[derive(Args, Debug)]
struct TestCaseArgs {
    /// schema 文件
    schema: PathBuf,
    /// 案例文件(TOML,version = 1)
    #[arg(long)]
    cases: PathBuf,
    /// 只跑名字包含该子串的案例
    #[arg(long)]
    filter: Option<String>,
    /// 只列出案例名,不执行
    #[arg(long)]
    list: bool,
    /// expect_output 全量比较(默认子集)
    #[arg(long)]
    exact: bool,
    /// 以 JSON 输出结果
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct InitArgs {
    /// 现有配置文件(JSON / TOML)
    config: PathBuf,
    /// schema 输出路径;默认在配置文件旁生成 schema.json(输入同名时是 schema.schema.json)
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// 覆盖已存在的 schema 文件
    #[arg(long)]
    force: bool,
    /// 以 JSON 输出结果摘要
    #[arg(long)]
    json: bool,
    /// default 取值:type(类型零值,安全)/ current(现有配置值,可能含 secret)
    #[arg(long, default_value = "type", value_parser = ["type", "current"])]
    defaults: String,
}

#[derive(Args, Debug)]
struct MetaSchemaArgs {
    /// 写到文件;不传则输出到 stdout
    #[arg(short, long)]
    write: Option<PathBuf>,
    /// 覆盖已存在的、内容不同的文件
    #[arg(long)]
    force: bool,
}

#[derive(Args, Debug)]
struct DoctorArgs {
    /// schema 文件(JSON / TOML);不传则按 4 级顺序查找
    schema: Option<PathBuf>,
    /// 结果以一行 JSON 写到 stdout
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct MergeArgs {
    /// schema 文件(JSON / TOML)
    schema: PathBuf,
    /// 左侧配置(通常是本地编辑)
    left: String,
    /// 右侧配置(通常是磁盘 / 外部改动)
    right: String,
    /// 冲突字段选 mine 还是 theirs
    #[arg(long, value_parser = ["mine", "theirs"], default_value = "mine")]
    prefer: String,
    /// 写到文件;不传则输出到 stdout(JSON)
    #[arg(short, long)]
    output: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct McpArgs {
    /// schema 文件(JSON / TOML);不传则用内置示例 schema
    #[arg(short, long)]
    schema: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct HistoryArgs {
    /// schema 文件(JSON / TOML)
    schema: PathBuf,
    /// 输出 JSON
    #[arg(long)]
    json: bool,
    /// 用指定备份恢复 output
    #[arg(long)]
    restore: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct DiffArgs {
    /// schema 文件(JSON / TOML),用于识别 secret 字段
    schema: PathBuf,
    /// 左侧配置文件;`-` 表示 stdin
    left: String,
    /// 右侧配置文件;`-` 表示 stdin
    right: String,
    /// 强制输入格式;默认按扩展名
    #[arg(long, value_parser = ["json", "toml"])]
    format: Option<String>,
    /// 结果以一行 JSON 写到 stdout
    #[arg(long)]
    json: bool,
    /// 有差异时退出 1(默认 0)
    #[arg(long)]
    exit_code: bool,
}

#[derive(Args, Debug)]
struct CheckArgs {
    /// schema 文件(JSON / TOML);默认检查它 output 段指向的配置文件
    schema: PathBuf,
    /// 改查指定的配置文件(格式按扩展名判断)
    #[arg(long, value_name = "PATH")]
    file: Option<PathBuf>,
    /// 结果以一行 JSON 写到 stdout
    #[arg(long)]
    json: bool,
    /// 额外报 min/max 超界与 pattern 不匹配(默认只报不会生效的键/值)
    #[arg(long)]
    strict: bool,
}

/// 读取布尔型环境变量:`1` / `true` / `TRUE` / `yes` / `YES` 为真,其余为假.
///
/// `CONFIGEN_NO_ACTIONS` 与 `CONFIGEN_TRUST_ACTIONS` 共用这一套真值,
/// 避免 GUI 和 `doctor` 对同一个变量给出不同解释.
pub(crate) fn env_truthy(name: &str) -> bool {
    std::env::var(name)
        .map(|v| matches!(v.as_str(), "1" | "true" | "TRUE" | "yes" | "YES"))
        .unwrap_or(false)
}

/// clap 命令树.`parse_args` 与 `main` 共用这一份定义.
///
/// 统一在这里改内置文案:`parse_args` 若直接用 `Cli::command()`,补全那边看到的
/// 和帮助里显示的就是两棵不同的树.
pub fn build_cli() -> clap::Command {
    // 这三个是 global 参数,clap 默认会印进每个子命令的 help;只有实际读取
    // 它们的子命令才展示(set 只认 --no-actions). 在 build() 前改:build 后
    // mut_arg 会让 clap 的参数索引缓存失效.
    let shown = ["edit", "form", "doctor"];
    let mut cmd = Cli::command();
    let hide_global = |id: &str| {
        cmd.get_arguments()
            .find(|a| a.get_id() == id)
            .unwrap_or_else(|| panic!("{id} 在顶层定义"))
            .clone()
            .hide(true)
    };
    let hidden_trust = hide_global("trust_actions");
    let hidden_no = hide_global("no_actions");
    // -v 只需在顶层展示. 每个子命令都重复一遍会挤掉真正的选项; 同样的
    // hidden clone 保留它可被接受,只是不出现在子命令 help 里.
    let hidden_version = hide_global("version");
    cmd = cmd.mut_subcommands(move |sub| {
        let name = sub.get_name().to_string();
        let sub = if shown.contains(&name.as_str()) {
            sub
        } else if name == "set" {
            sub.arg(hidden_trust.clone())
        } else {
            sub.arg(hidden_trust.clone()).arg(hidden_no.clone())
        };
        sub.arg(hidden_version.clone())
    });
    cmd.build();
    // 内置 `--help` / `help` 子命令是 build 时才注入的,所以先 build 再改.
    let chinese_help =
        |c: clap::Command| c.mut_arg("help", |a| a.help("打印帮助").long_help("打印帮助"));
    chinese_help(cmd)
        .mut_subcommands(|sub| {
            if sub.get_name() == "help" {
                sub
            } else {
                chinese_help(sub)
            }
        })
        .mut_subcommand("help", |h| h.about("打印帮助,或某个子命令的帮助"))
}

/// 启动前路径守卫:`--output` 不能指向 schema / manifest 本身,`--log` 不能
/// 指向 schema / manifest / output.
///
/// 会读环境、cwd,并 best-effort 预读 schema/manifest 检查 `--log` 与声明
/// `output.path` 的冲突;不是纯函数.
///
/// CLI 的其它写命令(`set`/`merge`/`init`)各自有同样的守卫;GUI 的 `--output`
/// 走 startup 路径,也必须在这里挡一次,而不是等自动保存把 schema 写没.
fn validate_startup_paths(opts: &StartupOptions) -> Result<(), String> {
    let cwd = std::env::current_dir().unwrap_or_default();
    // 相对路径先按 cwd 绝对化,并**词法归一化** `.` / `..`.
    //
    // 只做 canonicalize 不够:父目录尚不存在时 canonicalize 会原样返回,
    // `newdir/../schema.json` 与 `schema.json` 就被判成两个路径;而写盘会
    // `create_dir_all(newdir/..)` 后 rename 到 schema.json,守卫形同虚设.
    let normalize = |p: &std::path::Path| {
        let p = crate::schema::expand_tilde(p);
        let p = if p.is_absolute() { p } else { cwd.join(p) };
        let mut out = std::path::PathBuf::new();
        for comp in p.components() {
            match comp {
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    // 根上的 `..` 忽略;普通目录弹出上一级.
                    let _ = out.pop();
                }
                other => out.push(other.as_os_str()),
            }
        }
        crate::watcher::canonicalize_path(&out)
    };
    // 词法归一化会把 `link/../schema.json` 折成 `schema.json`,但内核解析时
    // `link` 是符号链接、`..` 会先回到链接目标再退一级.只比较词法结果会漏掉
    // 这条路径.因此再按**原始路径** canonicalize 一次,两者任一相同即拒绝.
    let canonical = |p: &std::path::Path| {
        let p = crate::schema::expand_tilde(p);
        let p = if p.is_absolute() { p } else { cwd.join(p) };
        crate::watcher::canonicalize_path(&p)
    };
    let same = |a: &std::path::Path, b: &std::path::Path| {
        canonical(a) == canonical(b) || normalize(a) == normalize(b)
    };
    if let (Some(schema), Some(output)) = (opts.schema.as_deref(), opts.output.as_deref())
        && same(schema, output)
    {
        return Err("--output 不能与 schema 文件相同;那会把 schema 覆盖成配置".into());
    }
    // 只传 `--output` 时 schema 走隐式发现;此时 `opts.schema` 是 None,
    // 但真正会被覆盖的 schema.json 可能就在 cwd / env / exe_dir / home 里.
    // 比较的是**全部候选路径**,不只是已存在的那个 —— 在空目录里
    // `--output schema.json` 会创建文件,下次启动就会被当成 schema.
    if opts.schema.is_none()
        && let Some(output) = opts.output.as_deref()
    {
        let (_, candidates) = crate::io::locate_legacy_schema();
        if let Some(schema) = candidates.iter().find(|schema| same(schema, output)) {
            return Err(format!(
                "--output 不能与自动发现的 schema 相同:{};那会把 schema 覆盖成配置",
                schema.display()
            ));
        }
    }
    if let (Some(manifest), Some(output)) = (opts.manifest.as_deref(), opts.output.as_deref())
        && same(manifest, output)
    {
        return Err("--output 不能与 manifest 文件相同;那会把 manifest 覆盖成配置".into());
    }
    // `--output` 与显式 `--manifest` 在 clap 层互斥,但默认/环境 manifest 仍可能
    // 被 --output 覆盖;`--output` 会强制 legacy,manifest 内容不会被读取,正好
    // 让「写成功」的错觉持续到第一次自动保存.
    if let Some(output) = opts.output.as_deref() {
        // 即使显式 --schema / --manifest 让本次不读默认 manifest,同名 output
        // 仍可能被下一次启动当成 manifest;这里保持保守拒绝.
        for manifest in crate::io::default_manifest_paths() {
            if same(&manifest, output) {
                return Err(format!(
                    "--output 不能与自动发现的 manifest 相同:{};那会把 manifest 覆盖成配置",
                    manifest.display()
                ));
            }
        }
    }
    // 日志 sink 会创建 / 轮转目标文件;指到 schema / manifest / output 上同样是数据事故.
    if let Some(log) = opts.log.as_deref() {
        if let Some(schema) = opts.schema.as_deref()
            && same(log, schema)
        {
            return Err("--log 不能与 schema 文件相同;日志写入会破坏 schema".into());
        }
        if let Some(manifest) = opts.manifest.as_deref()
            && same(log, manifest)
        {
            return Err("--log 不能与 manifest 文件相同;日志写入会破坏 manifest".into());
        }
        if let Some(output) = opts.output.as_deref()
            && same(log, output)
        {
            return Err("--log 不能与 output 文件相同;日志与配置会互相覆盖".into());
        }
        if opts.schema.is_none() {
            let (_, candidates) = crate::io::locate_legacy_schema();
            if let Some(schema) = candidates.iter().find(|schema| same(schema, log)) {
                return Err(format!(
                    "--log 不能与自动发现的 schema 相同:{};日志写入会破坏 schema",
                    schema.display()
                ));
            }
        }
        if opts.manifest.is_none() {
            for manifest in crate::io::default_manifest_paths() {
                if same(&manifest, log) {
                    return Err(format!(
                        "--log 不能与自动发现的 manifest 相同:{};日志写入会破坏 manifest",
                        manifest.display()
                    ));
                }
            }
        }
        // schema 里的 output.path 也可能就是 --log 目标.--log 在 schema 加载前
        // 就 open + 写 header,等启动后再发现就晚了.这里只做 best-effort 预读:
        // 文件读不了/解析失败就跳过,真正的加载仍由 boot 负责报错.
        let mut schema_paths: Vec<PathBuf> = Vec::new();
        if let Some(schema) = opts.schema.as_ref() {
            schema_paths.push(schema.clone());
        }
        if let Some(manifest_path) = opts.manifest.as_ref()
            && let (Some(manifest), _, Some(base)) =
                crate::io::load_manifest_from(std::slice::from_ref(manifest_path))
        {
            for entry in &manifest.schemas {
                schema_paths.push(entry.resolved_path(Some(
                    base.parent().unwrap_or_else(|| std::path::Path::new("")),
                )));
            }
        }
        if opts.schema.is_none() && opts.manifest.is_none() {
            // 默认 manifest 里的 schema 也可能是 --log 目标;boot 稍后才会读取它,
            // 这里先 best-effort 预读,读失败就跳过(真正的加载仍由 boot 报错).
            let (manifest, _, base) = crate::io::load_manifest_with_warning();
            if let (Some(manifest), Some(base)) = (manifest, base) {
                for entry in &manifest.schemas {
                    schema_paths.push(entry.resolved_path(Some(
                        base.parent().unwrap_or_else(|| std::path::Path::new("")),
                    )));
                }
            }
            // 把全部候选都纳入检查:boot 只取首个命中,但 --log 一旦 open 就晚了;
            // 检查不存在的候选没有副作用(下面 read_to_string 会跳过).
            let (_, candidates) = crate::io::locate_legacy_schema();
            schema_paths.extend(candidates);
        }
        for schema_path in schema_paths {
            // `parse_args` 早于 `expand_option_paths`,`--schema ~/x.json` 这里还是
            // 字面 `~`;不展开会跳过预读,`--log` 就能写进它的 output.
            let schema_path = crate::schema::expand_tilde(&schema_path);
            let Ok(raw) = std::fs::read_to_string(&schema_path) else {
                continue;
            };
            let schema = crate::schema::parse_schema(&raw);
            let Some(cfg) = schema.output.as_ref() else {
                continue;
            };
            let mut output = crate::schema::expand_tilde(std::path::Path::new(&cfg.path));
            if output.is_relative() {
                let Some(parent) = schema_path.parent() else {
                    continue;
                };
                output = parent.join(output);
            }
            if same(&output, log) {
                return Err(format!(
                    "--log 不能与 schema 声明的 output 相同:{};日志与配置会互相覆盖",
                    output.display()
                ));
            }
        }
    }
    Ok(())
}

/// argv(不含 `argv[0]`)→ 命令,并做启动前路径校验.
///
/// clap 映射本身没有 IO;`Run` 分支的 `validate_startup_paths` 会读 schema/
/// manifest,见该函数说明.
pub fn parse_args(args: &[String]) -> Result<CliCommand, String> {
    let argv = std::iter::once("configen".to_string()).chain(args.iter().cloned());
    let cli = match build_cli().try_get_matches_from(argv) {
        Ok(m) => match Cli::from_arg_matches(&m) {
            Ok(cli) => cli,
            Err(e) => return Err(e.render().to_string()),
        },
        Err(e) => {
            use clap::error::ErrorKind;
            return match e.kind() {
                // `-h` / `help <cmd>` / 缺子命令时的帮助,统一交给 main 原样打印.
                ErrorKind::DisplayHelp | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
                    Ok(CliCommand::PrintHelp(e.render().to_string()))
                }
                _ => Err(e.render().to_string()),
            };
        }
    };
    if cli.version {
        return Ok(CliCommand::PrintVersion);
    }
    let quiet = cli.quiet;
    // 子命令后面的 `-q` 由 clap 在参数层拒绝(它只声明在 edit / form 上);这里
    // 拦住写在子命令**前面**的那种.两处判据是同一句话.
    if quiet
        && matches!(
            cli.command,
            Some(
                Cmd::Validate(_)
                    | Cmd::Completion(_)
                    | Cmd::Keys(_)
                    | Cmd::Dump(_)
                    | Cmd::Set(_)
                    | Cmd::TestCase(_)
                    | Cmd::Init(_)
                    | Cmd::MetaSchema(_)
                    | Cmd::Doctor(_)
                    | Cmd::Diff(_)
                    | Cmd::History(_)
                    | Cmd::Mcp(_)
                    | Cmd::Merge(_)
                    | Cmd::Check(_)
                    | Cmd::InstallCli
                    | Cmd::Version
            )
        )
    {
        return Err("-q/--quiet 只对 edit / form 有作用".to_string());
    }
    Ok(match cli.command {
        // 无子命令 = 打开编辑器,保持既有「双击即 GUI」的行为.
        None => CliCommand::Run(StartupOptions {
            quiet,
            trust_actions: cli.trust_actions,
            no_actions: cli.no_actions,
            ..Default::default()
        }),
        Some(Cmd::Edit(a)) => {
            let opts = StartupOptions {
                schema: a.schema,
                manifest: a.manifest,
                output: a.output,
                log: a.log,
                form: false,
                json: false,
                quiet: quiet || a.quiet,
                trust_actions: cli.trust_actions,
                no_actions: cli.no_actions,
            };
            validate_startup_paths(&opts)?;
            CliCommand::Run(opts)
        }
        Some(Cmd::Form(a)) => {
            // form 自带 schema,强制 legacy;manifest 不参与.
            let opts = StartupOptions {
                schema: Some(a.schema),
                manifest: None,
                output: a.output,
                log: a.log,
                form: true,
                json: a.json,
                quiet: quiet || a.quiet,
                trust_actions: cli.trust_actions,
                no_actions: cli.no_actions,
            };
            validate_startup_paths(&opts)?;
            CliCommand::Run(opts)
        }
        Some(Cmd::Validate(a)) => CliCommand::Validate {
            paths: a.paths,
            json: a.json,
            strict: a.strict,
        },
        Some(Cmd::Completion(a)) => CliCommand::Completion { shell: a.shell },
        Some(Cmd::Keys(a)) => CliCommand::Keys {
            schema: a.schema,
            json: a.json,
            include_hidden: a.include_hidden,
            show_secrets: a.show_secrets,
        },
        Some(Cmd::Dump(a)) => CliCommand::Dump {
            schema: a.schema,
            format: a.format.map(|s| match s.as_str() {
                "toml" => OutputFormat::Toml,
                _ => OutputFormat::Json,
            }),
            defaults: a.defaults,
        },
        Some(Cmd::Set(a)) => CliCommand::Set {
            schema: a.schema,
            assignments: a.assignments,
            set_json: a.set_json,
            file: a.file,
            format: a.format,
            dry_run: a.dry_run,
            json: a.json,
            // `--no-actions` 是全局最高优先级:显式 `--run-actions` 也不能翻案.
            run_actions: a.run_actions && !cli.no_actions,
            force: a.force,
            check: a.check,
            create_parents: a.create_parents,
        },
        Some(Cmd::TestCase(a)) => CliCommand::TestCase {
            schema: a.schema,
            cases: a.cases,
            filter: a.filter,
            list: a.list,
            exact: a.exact,
            json: a.json,
        },
        Some(Cmd::Init(a)) => CliCommand::Init {
            config: a.config,
            output: a.output,
            force: a.force,
            json: a.json,
            defaults: a.defaults,
        },
        Some(Cmd::MetaSchema(a)) => CliCommand::MetaSchema {
            write: a.write,
            force: a.force,
        },
        Some(Cmd::Doctor(a)) => CliCommand::Doctor {
            schema: a.schema,
            json: a.json,
            trust_actions: cli.trust_actions,
            no_actions: cli.no_actions,
        },
        Some(Cmd::Merge(a)) => CliCommand::Merge {
            schema: a.schema,
            left: a.left,
            right: a.right,
            prefer_mine: a.prefer == "mine",
            output: a.output,
        },
        Some(Cmd::Mcp(a)) => CliCommand::Mcp { schema: a.schema },
        Some(Cmd::History(a)) => CliCommand::History {
            schema: a.schema,
            json: a.json,
            restore: a.restore,
        },
        Some(Cmd::Diff(a)) => CliCommand::Diff {
            schema: a.schema,
            left: a.left,
            right: a.right,
            format: a.format,
            json: a.json,
            exit_code: a.exit_code,
        },
        Some(Cmd::Check(a)) => CliCommand::Check {
            schema: a.schema,
            json: a.json,
            file: a.file,
            strict: a.strict,
        },
        Some(Cmd::InstallCli) => CliCommand::InstallCli,
        Some(Cmd::Version) => CliCommand::PrintVersion,
    })
}

/// 把 CLI 给的路径统一展开 `~`.
///
/// 单独一层:路径展开依赖 `$HOME`,放在命令映射之后、启动之前统一做,
/// 不把环境语义散进每个子命令分支.
///
/// 只处理 schema 路径 —— `--manifest` 由 `load_manifest_from` 内部展开,
/// `--output` 由 [`apply_output_override`] 内部展开.`--log` 没有那些下游,
/// 所以在这里展开.
pub fn expand_option_paths(mut opts: StartupOptions) -> StartupOptions {
    if let Some(p) = opts.schema.take() {
        opts.schema = Some(crate::schema::expand_tilde(&p));
    }
    if let Some(p) = opts.manifest.take() {
        opts.manifest = Some(crate::schema::expand_tilde(&p));
    }
    if let Some(p) = opts.log.take() {
        opts.log = Some(crate::schema::expand_tilde(&p));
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
    // `--output` 是显式 CLI 参数,按调用者的 cwd 解释,与 schema 里的相对 output.path
    // (按 schema 目录)区分.转成绝对路径后再交给 session,避免两套语义混在一起.
    let path = if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(&path))
            .unwrap_or(path)
    };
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
        history: false,
        history_limit: 20,
    });
    cfg.path = path;
    cfg.format = format;
    schema.output = Some(cfg);
}

/// 遍历**所有**配置项,并带上它所属的分组(顶层项为 `None`).
///
/// 存在的理由不是省几行,而是让「顶层 + `groups[].items` 两层都覆盖」变成结构性的:
/// 逐项检查一件件各写各的循环时,漏掉一层是静默的 —— clamp 和 action 丢弃都这么漏过,
/// 表现都是"同一份字段定义放进分组就换了个行为,而校验器一声不吭".
fn all_items_with_scope(
    schema: &ConfigSchema,
) -> impl Iterator<Item = (&ConfigItem, Option<&str>)> {
    schema.configs.iter().map(|item| (item, None)).chain(
        schema
            .groups
            .iter()
            .flatten()
            .flat_map(|g| g.items.iter().map(move |item| (item, Some(g.key.as_str())))),
    )
}

/// 报错/告警的定位前缀,与 [`all_items_with_scope`] 的分组信息配套.
///
/// 整个前缀是**一个** key 而不是"前缀 + detail 拼接":中文是「分组 "g" 的配置项 "k":detail」,
/// 英文是「field "k" in group "g": detail」—— 语序不同,拼不出来.
fn scoped_label(lang: Lang, group: Option<&str>, key: &str, detail: &str) -> String {
    let quoted_key = format!("{key:?}");
    match group {
        Some(g) => {
            let quoted_group = format!("{g:?}");
            t_fmt(
                lang,
                "lint.scoped.group",
                &[
                    ("group", quoted_group.as_str()),
                    ("key", quoted_key.as_str()),
                    ("detail", detail),
                ],
            )
        }
        None => t_fmt(
            lang,
            "lint.scoped.item",
            &[("key", quoted_key.as_str()), ("detail", detail)],
        ),
    }
}

/// 越界 `default` 会被 `parse::normalize_item` 就地 clamp 到 `[min, max]` ——
/// 作者写进文件的值不作数.两处是同一件事的两个视角:**那边执行,这边告诉作者**.
///
/// 归 warning 不归 error:值被改了而不是被丢了,与 `repaint_interval_ms` /
/// `window` 的越界同一档.
fn clamped_default_warning(lang: Lang, item: &ConfigItem, group: Option<&str>) -> Option<String> {
    let corrected = item.clamped_default()?;
    let detail = t_fmt(
        lang,
        "lint.item.clamped_default",
        &[
            ("default", format!("{}", item.default).as_str()),
            ("corrected", format!("{corrected}").as_str()),
        ],
    );
    Some(scoped_label(lang, group, &item.key, &detail))
}

/// 空 label / 空命令的 action 会被 `validate_actions` 就地丢弃 —— 按钮在界面上凭空
/// 少一个,不说的话作者只会以为是自己看漏了.
fn dropped_actions_warning(lang: Lang, item: &ConfigItem, group: Option<&str>) -> Option<String> {
    let before = item.actions.as_ref()?.len();
    if before == 0 {
        return None;
    }
    let after = validate_actions(item.actions.clone())
        .map(|a| a.len())
        .unwrap_or(0);
    (after < before).then(|| {
        let detail = t_fmt(
            lang,
            "lint.item.dropped_actions",
            &[("n", (before - after).to_string().as_str())],
        );
        scoped_label(lang, group, &item.key, &detail)
    })
}

/// action 的 `timeout_ms` 越界会被 `validate_actions` **重置为默认**(走的是
/// `normalize_timeout_ms` 那条语义,不是夹到上限)—— 写 `0` 的人多半想说"别等超时",
/// 拿到手的却是 30s,而按钮外观上没有任何变化.
///
/// 与 [`dropped_actions_warning`] 是同一处归一化的两半:那条管**被丢掉**的 action,
/// 这条管**被改值**的 action.两者都源自 `validate_actions` 跑的那一次.
fn action_timeout_warning(lang: Lang, item: &ConfigItem, group: Option<&str>) -> Option<String> {
    let out_of_range: Vec<String> = item
        .actions
        .as_ref()?
        .iter()
        .filter_map(|a| {
            a.timeout_ms
                .filter(|n| !(1..=MAX_POST_SAVE_TIMEOUT_MS).contains(n))
                .map(|n| format!("{:?}: {n}", a.label))
        })
        .collect();
    if out_of_range.is_empty() {
        return None;
    }
    let detail = t_fmt(
        lang,
        "lint.item.action_timeout",
        &[
            ("max", MAX_POST_SAVE_TIMEOUT_MS.to_string().as_str()),
            ("default", DEFAULT_POST_SAVE_TIMEOUT_MS.to_string().as_str()),
            ("list", out_of_range.join("; ").as_str()),
        ],
    );
    Some(scoped_label(lang, group, &item.key, &detail))
}

/// 一行 = 一个字符串枚举字段.字段名直接取自 schema 的 key,好让作者能拿它去搜.
#[derive(Clone, Copy)]
struct EnumRow<'a> {
    name: &'a str,
    raw: Option<&'a str>,
    /// 访问器是否回退到了缺省值 —— 判据,取自访问器自身.
    fell_back: bool,
    /// 缺省值自己的写法(含别名),回退到它不算写错.
    absent: &'a [&'a str],
    /// 提示文案里列出的合法值.
    legal: &'a [&'a str],
    /// 回退成什么.这句话必须与运行时一致,否则提示会说反.
    fallback: &'a str,
}

/// 判定这一行要不要报;文案交给 [`unparsed_value_warning`].
fn row_warning(lang: Lang, row: &EnumRow<'_>) -> Option<String> {
    let raw = row.raw?;
    let s = raw.trim();
    // 空串与「没写」同义(访问器也这么当),不该报.
    if s.is_empty() || !row.fell_back {
        return None;
    }
    if row.absent.iter().any(|a| a.eq_ignore_ascii_case(s)) {
        return None;
    }
    Some(unparsed_value_warning(
        lang,
        row.name,
        raw,
        row.legal,
        row.fallback,
    ))
}

/// `preset` 与 `width` 在**配置项和分组上都能写**(`impl_shared_style_accessors!` 把
/// 同名访问器同时挂在两个类型上),这两行因此只在这里建一次、两边共用 ——
/// 同一件事写两份,迟早只有一份被改.
///
/// 分组没有 `emphasis` / `align` 那八个字段:它们写在 `[[groups]]` 顶层属于误用,
/// 另有 `find_group_field_misuse` 报(清单由 `group_misuse_fields()` 从两个 struct
/// 的字段集合现算).
fn shared_style_rows<'a>(
    lang: Lang,
    preset: Option<&'a str>,
    preset_kind: PresetKind,
    width: Option<&'a str>,
    width_strategy: WidthStrategy,
    preset_names: &'a [&'a str],
) -> [EnumRow<'a>; 2] {
    [
        EnumRow {
            name: "preset",
            raw: preset,
            fell_back: preset_kind == PresetKind::None,
            // 字面量而不是 `PresetKind::None.as_str()`:那是个 fn,借出来的临时数组
            // 活不过这个返回值.写法本身由 `preset_none_spelling_is_none` 钉住.
            absent: &["none"],
            legal: preset_names,
            fallback: t(lang, "lint.fallback.preset_none"),
        },
        EnumRow {
            name: "width",
            raw: width,
            fell_back: width_strategy == WidthStrategy::Fill,
            absent: &["fill"],
            legal: &["fill", "auto"],
            fallback: t(lang, "lint.fallback.fill"),
        },
    ]
}

/// 写错的字符串枚举值会被对应的 `*_kind()` **静默**当成缺省值 —— 界面照常打开,
/// 只是长得跟作者想的不一样,而他以为写下的那句生效了.
///
/// 每一行问的都是同一件事:解析器认这个字符串吗.判据**不是**把 `match` 重抄一遍,
/// 而是看访问器的返回值 —— 回退到缺省值了就说明它没认.这样新增一个别名(比如
/// `dir` / `combobox` / `save`)不会让校验器开始误报,校验器也不需要跟着改.
///
/// 于是唯一必须写死的列是 `absent`:「缺省值自己的写法」.`emphasis: "normal"` 明明
/// 合法,但它和写错的结果一模一样,不列出来就会被报成错的 —— 这一列写错的代价是
/// **误报**,所以它有专门的测试逐个串验证"这些值确实回退到缺省".
///
/// `legal` 只进提示文案,**不参与判定**:这份清单漏了新值,最坏情况是提示少列一个,
/// 绝不会把合法值报成错的.
fn unknown_enum_value_warnings(
    lang: Lang,
    item: &ConfigItem,
    group: Option<&str>,
    preset_names: &[&str],
) -> Vec<String> {
    let mut rows = shared_style_rows(
        lang,
        item.preset.as_deref(),
        item.preset_kind(),
        item.width.as_deref(),
        item.width_strategy(),
        preset_names,
    )
    .to_vec();
    rows.extend([
        EnumRow {
            name: "emphasis",
            raw: item.emphasis.as_deref(),
            fell_back: item.emphasis_kind() == Emphasis::Normal,
            absent: &["normal"],
            legal: &["normal", "strong", "weak"],
            fallback: t(lang, "lint.fallback.normal"),
        },
        EnumRow {
            name: "align",
            raw: item.align.as_deref(),
            fell_back: item.align_kind() == AlignKind::Left,
            absent: &["left"],
            legal: &["left", "center", "right"],
            fallback: t(lang, "lint.fallback.left"),
        },
        EnumRow {
            name: "actions_align",
            raw: item.actions_align.as_deref(),
            fell_back: item.actions_align_kind() == ActionAlignKind::Right,
            absent: &["right"],
            legal: &["left", "right"],
            fallback: t(lang, "lint.fallback.right"),
        },
        EnumRow {
            name: "divider_style",
            raw: item.divider_style.as_deref(),
            fell_back: item.divider_style_kind() == DividerStyleKind::Solid,
            absent: &["solid"],
            legal: &["solid", "dashed", "thick", "double", "dotted"],
            fallback: t(lang, "lint.fallback.solid"),
        },
        EnumRow {
            name: "choices_style",
            raw: item.choices_style.as_deref(),
            fell_back: item.choices_style_kind() == ChoicesStyle::Dropdown,
            // 别名必须一起列:访问器认 combobox / select 为 dropdown,漏在 absent
            // 里就等于把合法写法报成未知值(见 `choices_style_kind`).
            absent: &["dropdown", "combobox", "select"],
            legal: &["dropdown", "radio", "segmented"],
            fallback: t(lang, "lint.fallback.dropdown"),
        },
        EnumRow {
            name: "number_widget",
            raw: item.number_widget.as_deref(),
            fell_back: item.number_widget_kind() == NumberWidget::Drag,
            // 同 choices_style:访问器认 `default` 为 drag,别报成未知值.
            absent: &["drag", "default"],
            legal: &["drag", "slider", "stepper"],
            fallback: t(lang, "lint.fallback.drag"),
        },
        EnumRow {
            name: "bool_widget",
            raw: item.bool_widget.as_deref(),
            fell_back: item.bool_widget_kind() == BoolWidget::Checkbox,
            absent: &["checkbox"],
            legal: &["checkbox", "switch"],
            fallback: t(lang, "lint.fallback.checkbox"),
        },
        EnumRow {
            name: "format",
            raw: item.format.as_deref(),
            fell_back: item.format_kind() == NumberFormat::Raw,
            absent: &["raw"],
            legal: &[
                "raw",
                "hex",
                "bytes",
                "si_bytes",
                "duration_seconds",
                "duration_ms",
                "percentage",
                "seconds",
            ],
            fallback: t(lang, "lint.fallback.raw"),
        },
        EnumRow {
            name: "path_kind",
            raw: item.path_kind.as_deref(),
            fell_back: item.path_kind_value() == PathKind::File,
            absent: &["file"],
            legal: &["file", "directory", "save_file"],
            fallback: t(lang, "lint.fallback.file"),
        },
    ]);
    rows.iter()
        .filter_map(|r| row_warning(lang, r).map(|d| scoped_label(lang, group, &item.key, &d)))
        .collect()
}

/// 分组自己也能写 `preset` / `width`,写错一样静默回退 —— 上面那张表只走配置项,
/// 这一层要在外面补.两行都来自 [`shared_style_rows`],说法与配置项逐字一致.
fn group_style_warnings(
    lang: Lang,
    g: &crate::schema::ConfigGroup,
    preset_names: &[&str],
) -> Vec<String> {
    shared_style_rows(
        lang,
        g.preset.as_deref(),
        g.preset_kind(),
        g.width.as_deref(),
        g.width_strategy(),
        preset_names,
    )
    .iter()
    .filter_map(|r| {
        row_warning(lang, r).map(|d| {
            let key = format!("{:?}", g.key);
            t_fmt(
                lang,
                "lint.scoped.group_raw",
                &[("group", key.as_str()), ("detail", d.as_str())],
            )
        })
    })
    .collect()
}

/// 「你写的这个字符串我没认,实际会…….」—— 项目级 / 字段级 / 输出策略几处共用同一句
/// 话,免得同一个意思被写成四种措辞(其中一种迟早会说反).
///
/// 判定不在这里:调用方已经确认这串没被认下来,这里只负责说清楚.
fn unparsed_value_warning(
    lang: Lang,
    name: &str,
    raw: &str,
    known: &[&str],
    fallback: &str,
) -> String {
    t_fmt(
        lang,
        "lint.unparsed_value",
        &[
            ("name", name),
            ("raw", format!("{raw:?}").as_str()),
            ("fallback", fallback),
            ("legal", known.join(" / ").as_str()),
        ],
    )
}

/// `post_save` 是**整段**被丢掉的:`validate_post_save` 在命令被过滤空之后返回
/// `None`,用户写了 `enabled: true` 却看不到任何保存后行为,也没有任何提示.
///
/// 这条一直在 `lint_schema` 的盲区里 —— 而它的文档注释开头就写着它要覆盖
/// 「window / output / post_save 静默归一化」,提了 `post_save`,但代码里只有
/// window 和 output.文档承诺与实际覆盖面对不上时,**要么补代码要么删承诺**,
/// 这里选补代码.
///
/// `enabled: false` 不报:那是明确的"关掉",不是丢失.`timeout_ms` 的兜底填默认
/// 也不报 —— 本文件的口径是只报「用户写的东西被丢掉了」.
fn post_save_warnings(lang: Lang, p: &PostSaveConfig) -> Vec<String> {
    if !p.enabled {
        return Vec::new();
    }
    let Some(after) = validate_post_save(Some(p.clone())) else {
        return vec![t_fmt(
            lang,
            "lint.post_save.all_invalid",
            &[("n", p.commands.len().to_string().as_str())],
        )];
    };
    let mut out = Vec::new();
    if after.commands.len() < p.commands.len() {
        out.push(t_fmt(
            lang,
            "lint.post_save.dropped",
            &[(
                "n",
                (p.commands.len() - after.commands.len())
                    .to_string()
                    .as_str(),
            )],
        ));
    }
    // Some(v) 越界才算丢:None → 默认值属于"没写的字段被填上默认值",不报.
    if let Some(v) = p.timeout_ms
        && !(1..=crate::schema::MAX_POST_SAVE_TIMEOUT_MS).contains(&v)
    {
        out.push(t_fmt(
            lang,
            "lint.post_save.timeout_range",
            &[
                ("v", v.to_string().as_str()),
                (
                    "default",
                    crate::schema::DEFAULT_POST_SAVE_TIMEOUT_MS
                        .to_string()
                        .as_str(),
                ),
            ],
        ));
    }
    out
}

/// `ui.hide_show_in_finder_button` / `ui.hide_open_button` 已废弃:它们控制的按钮
/// 都已移除,字段保留只是为了让老 schema 不撞上未知键那条 error.
/// 任何取值都不再生效 —— "写了一个不生效的键"正是 lint 存在的理由,不能静默.
///
/// manifest 顶层同样能写这两个键(它是工作区级覆盖层),两条路径共用这一份.
fn deprecated_ui_key_warnings(
    raw: &str,
    format: crate::io::ConfigenFormat,
    lang: Lang,
    warnings: &mut Vec<String>,
) {
    for key in ["hide_show_in_finder_button", "hide_open_button"] {
        if crate::schema::ui_section_key_present(raw, format, key) {
            warnings.push(
                t(
                    lang,
                    match key {
                        "hide_show_in_finder_button" => "lint.deprecated.hide_show_in_finder",
                        _ => "lint.deprecated.hide_open",
                    },
                )
                .to_string(),
            );
        }
    }
}

/// action 的命令串里只有两类能机判的非法形态:**空串**与**含 NUL**.
///
/// 空串在启动侧会被静默丢(`filter_commands`,三条来源同一行为),数量化的
/// `lint.actions.dropped` 只报总数、说到哪一条;含 NUL 的要等到 `spawn` 才
/// `InvalidInput`,而报错文本是「启动 …失败」,与真正原因毫无关系.
/// 两者都报 error:没有一个合法空命令的用例,NUL 在任何 shell 下都不可执行.
/// 「超长」交由 shell 自己决定——限值没有语义锚点,只会在某天误杀合法长命令.
///
/// 覆盖三条命令来源:DSL `schema.actions`、item 的 `[[actions]]`、顶层 `[post_save]`.
fn action_command_errors(lang: Lang, schema: &crate::schema::ConfigSchema) -> Vec<String> {
    fn nth_visible(lang: Lang, where_: &str, idx0: usize) -> String {
        t_fmt(
            lang,
            "lint.action.command_nth",
            &[("where", where_), ("n", (idx0 + 1).to_string().as_str())],
        )
        .to_string()
    }

    fn scan(
        out: &mut Vec<String>,
        lang: Lang,
        where_: &str,
        idx0: usize,
        c: &crate::schema::ShellCommand,
    ) {
        let where_ = &nth_visible(lang, where_, idx0);
        if c.command.trim().is_empty() {
            out.push(t_fmt(
                lang,
                "lint.action.command_empty",
                &[("where", where_.as_str())],
            ));
        } else if c.command.contains('\0') {
            out.push(t_fmt(
                lang,
                "lint.action.command_nul",
                &[("where", where_.as_str())],
            ));
        }
    }

    let mut out = Vec::new();
    if let Some(book) = &schema.actions {
        for (name, spec) in book.0.iter() {
            for (n, c) in spec.commands.iter().enumerate() {
                scan(
                    &mut out,
                    lang,
                    &format!(r#"actions["{name}"]"#),
                    n,
                    &c.shell,
                );
            }
        }
    }
    for (item, group) in all_items_with_scope(schema) {
        for (i, a) in item.actions.iter().flatten().enumerate() {
            let where_ = scoped_label(
                lang,
                group,
                &item.key,
                &t_fmt(
                    lang,
                    "lint.action.item_nth",
                    &[("n", (i + 1).to_string().as_str())],
                ),
            );
            for (n, c) in a.commands.iter().enumerate() {
                scan(&mut out, lang, where_.as_ref(), n, c);
            }
        }
    }
    if let Some(p) = &schema.post_save {
        for (n, c) in p.commands.iter().enumerate() {
            scan(&mut out, lang, "post_save", n, c);
        }
    }
    out
}

/// `validate` 的报告.`errors` 非空 → 退出码 1.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LintReport {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// `validate` 认文件类型,不认旗标:manifest 走 [`lint_manifest`],其余走 [`lint_schema`].
///
/// 判据与运行时**同一份**(`looks_like_manifest`):文件里出现 `Manifest` 读而
/// `ConfigSchema` 不读的键(`version` / `schemas` / `lock_edits`)就当 manifest.
/// 合成一个入口是有意的 —— `validate` 的语义是"检查这个文件",用户手里拿的是哪一份
/// 文件他自己清楚,没必要为此再记一个旗标.
pub fn lint_file(raw: &str, path: &Path, lang: Lang) -> LintReport {
    if crate::schema::looks_like_manifest(raw, crate::io::detect_format(path)) {
        lint_manifest(raw, path, lang)
    } else {
        lint_schema(raw, path, lang)
    }
}

/// 校验一份 manifest 文本.**纯函数**:只读 `raw`,`path` 仅用于判格式与解析相对路径.
///
/// 与 schema 那边同一套道理,只是换了个文件类型:`Manifest` 的字段都带
/// `#[serde(default)]`,`ManifestEntry` 也没有 `deny_unknown_fields`,所以**写错的键会被
/// serde 默默丢掉**.早年被删掉的 `icon` 至今留在老 manifest 里(实测 `~/configen/manifest.toml`
/// 就有一份)—— 加载一切正常,只是那一项少个图标,谁也不会往 manifest 上想.
///
/// 另一类只有这里查得了:`path` 指不到文件.运行时那条路是"这个 tab 打不开内容,
/// 回退内置默认 schema 并弹窗",用户看得见 —— 但 `validate` 能在他开窗口之前就说,
/// 而且**它知道 manifest 在哪**,能把相对路径解析后的绝对路径一并打出来:相对路径按
/// manifest 所在目录解析这件事,光看文件内容是看不出来的.
pub fn lint_manifest(raw: &str, path: &Path, lang: Lang) -> LintReport {
    let mut report = LintReport::default();
    let format = crate::io::detect_format(path);
    let parsed: Result<Manifest, String> = match format {
        ConfigenFormat::Toml => toml::from_str(raw).map_err(|e| e.to_string()),
        ConfigenFormat::Json => serde_json::from_str(raw).map_err(|e| e.to_string()),
    };
    let manifest = match parsed {
        Ok(m) => m,
        Err(detail) => {
            report
                .errors
                .push(t_fmt(lang, "lint.parse_failed", &[("detail", &detail)]));
            return report;
        }
    };

    // 与 `lint_schema` 同款闸门:解析成功 ≠ 看懂了.`Manifest` 的字段全有默认值,
    // 空文件 / 别人的 TOML 一样能"解析成功".
    let keys = crate::schema::top_level_keys(raw, format);
    if keys.is_empty() {
        report
            .errors
            .push(t_fmt(lang, "lint.empty_document", &[("kind", "manifest")]));
        return report;
    }
    let unknown = crate::schema::unknown_manifest_top_level_keys(raw, format);
    if !unknown.is_empty() {
        let listed = format!("{unknown:?}");
        if unknown.len() == keys.len() {
            report.errors.push(t_fmt(
                lang,
                "lint.top_keys_unrecognized",
                &[("keys", &listed), ("kind", "manifest")],
            ));
            return report;
        }
        report
            .errors
            .push(t_fmt(lang, "lint.top_keys_unknown", &[("keys", &listed)]));
    }

    // `[font]` / `[ui]` / `[log.*]` 段内的键名:serde 同样默默忽略,而 schema 侧
    // 早就报了 —— manifest 这边此前是明确的缺口(`[font] faimly` 拿到 OK).
    for (at, key) in crate::schema::unknown_manifest_section_keys(raw, format) {
        report.errors.push(t_fmt(
            lang,
            "lint.unknown_field_in_section",
            &[("at", at.as_str()), ("key", key.as_str())],
        ));
    }

    if manifest.version != MANIFEST_VERSION {
        report.errors.push(t_fmt(
            lang,
            "lint.manifest.version",
            &[
                ("found", manifest.version.to_string().as_str()),
                ("expected", MANIFEST_VERSION.to_string().as_str()),
            ],
        ));
    }

    // 工作区级覆盖层:manifest 上的 `theme` / `repaint_interval_ms` / `font` 会**盖住**
    // 每个 schema 自己的同名设置.于是同一个错写在这些位置的后果不一样 ——
    // 写进 schema 只影响那一份,写进 manifest 影响全部.而此前 `validate` 只查
    // schema 那一侧,manifest 这侧一个字都不说.
    //
    // 三个一起查,别只补其中一两个:`theme` 和 `repaint_interval_ms` 是分两轮补上的,
    // 补完第二处时 `font` 又漏了 —— 覆盖层就这么几个字段,列全了就不会再漏.
    // (`ui` 也是覆盖层,但它此前全是 `bool`,没有"写错了"这一档可查 —— 直到
    // `ui.language` 加进来,见本节末尾.)
    if let Some(theme) = manifest.theme.as_deref() {
        let known: Vec<&str> = THEMES.iter().map(|(name, _)| *name).collect();
        if !known.contains(&theme) {
            report.warnings.push(t_fmt(
                lang,
                "lint.manifest.theme_unknown",
                &[
                    ("theme", format!("{theme:?}").as_str()),
                    ("known", known.join(" / ").as_str()),
                ],
            ));
        }
    }
    if validate_repaint_interval(manifest.repaint_interval_ms) != manifest.repaint_interval_ms {
        report
            .warnings
            .push(t(lang, "lint.manifest.repaint_range").to_string());
    }
    if let Some(font) = manifest.font.as_ref() {
        push_font_warnings(&mut report.warnings, lang, font);
    }
    // 覆盖层里唯一一个非 `bool` 的字段,于是也是唯一一个"值可能写错"的.
    //
    // 判据必须与运行期是**同一份**(`Lang::from_code`):两处各写一遍解析,迟早漂移成
    // "lint 说合法,界面却不理它" —— 而那种不一致比两处都写错更难查.
    if let Some(raw_lang) = manifest.ui.as_ref().and_then(|u| u.language.as_deref())
        && crate::i18n::Lang::from_code(raw_lang).is_none()
    {
        report.warnings.push(t_fmt(
            lang,
            "lint.manifest.language_unknown",
            &[("value", format!("{raw_lang:?}").as_str())],
        ));
    }

    // 废弃的 `ui` 键:manifest 顶层一样能写(它是工作区级覆盖层),同一份说明在此复用.
    // 与 `font` / `theme` 那几条不同,这条查的不是"值写错了" —— 是"这个键整个不作数了",
    // 而用户从示例里抄下来时,键和值看上去都很正常.
    deprecated_ui_key_warnings(raw, format, lang, &mut report.warnings);

    // 条目上多写的键(`icon` 这种早年被删掉的字段).报 `schemas[N].key` —— 第几条
    // 是 raw 里的下标,与用户数 manifest 的顺序一致.
    //
    // 与未知键同档报 error:这类键**一定是错的**(`icon` 是历史遗留,其余是拼错),
    // 没有"写对了但当前不该写"这一档.报 warning 的话 CI 一路绿灯,而那一项少个图标
    // 谁也不会往 manifest 上想 —— 正是 `icon` 这类键能潜伏好几年的原因.
    for (i, key) in crate::schema::unknown_manifest_entry_keys(raw, format) {
        report.errors.push(t_fmt(
            lang,
            "lint.manifest.entry_unknown_key",
            &[("i", i.to_string().as_str()), ("key", key.as_str())],
        ));
    }

    let mut seen: Vec<&str> = Vec::new();
    for e in &manifest.schemas {
        if seen.contains(&e.id.as_str()) {
            report.warnings.push(t_fmt(
                lang,
                "lint.manifest.duplicate_id",
                &[("id", format!("{:?}", e.id).as_str())],
            ));
        }
        seen.push(&e.id);
    }

    let base = path.parent();
    // 重复指向同一 schema 文件的条目:两个 session 写同一个 output,谁最后保存
    // 谁赢,另一边界面不会跟着变.加载期会忽略后出现的条目,但作者应当改源头.
    let mut seen_paths: std::collections::HashSet<std::path::PathBuf> =
        std::collections::HashSet::new();
    for e in &manifest.schemas {
        let p = crate::schema::expand_tilde(&e.path);
        let p = match base {
            Some(dir) if p.is_relative() => dir.join(&p),
            _ => p,
        };
        if !seen_paths.insert(crate::watcher::canonicalize_path(&p)) {
            report.errors.push(t_fmt(
                lang,
                "lint.manifest.duplicate_path",
                &[
                    ("id", e.id.as_str()),
                    ("path", p.display().to_string().as_str()),
                ],
            ));
        }
        if !p.is_file() {
            report.errors.push(t_fmt(
                lang,
                "lint.manifest.path_missing",
                &[
                    ("id", e.id.as_str()),
                    ("path", p.display().to_string().as_str()),
                ],
            ));
        }
        // 条目又指回另一份 manifest(也可能是本文件自己)是最容易踩的混用:
        // `lint_manifest` 甚至还会判 OK —— 结构上合法,但启动后那一项退化成
        // 「空 schema + 警告」.schema 永远没有顶层 `schemas` 键,而非空
        // `schemas` 一定在 manifest 身上,用它区分两物种最稳.
        if p.is_file()
            && let Ok(inner) = std::fs::read_to_string(&p)
        {
            let parses_as_manifest = match crate::io::detect_format(&p) {
                ConfigenFormat::Toml => toml::from_str::<Manifest>(&inner)
                    .map(|m| !m.schemas.is_empty())
                    .unwrap_or(false),
                ConfigenFormat::Json => serde_json::from_str::<Manifest>(&inner)
                    .map(|m| !m.schemas.is_empty())
                    .unwrap_or(false),
            };
            if parses_as_manifest {
                report.warnings.push(t_fmt(
                    lang,
                    "lint.manifest.path_is_manifest",
                    &[
                        ("id", e.id.as_str()),
                        ("path", p.display().to_string().as_str()),
                    ],
                ));
            }
        }
    }

    report
}

/// 解析 + 校验一份 schema 文本.纯函数,不碰文件系统.
///
/// **为什么不直接用 `parse_schema_with_warnings`**:那条路径面向「让程序跑起来」,
/// 于是把单项非法的 item 直接 `retain` 丢弃、把 window / output / post_save 静默
/// 归一化 —— 这些都不进 warnings.对一个校验器来说,那恰恰是最该报出来的东西.
///
/// 覆盖面要跟 `parse_schema_with_warnings` 的归一化清单**逐条**对齐.这份注释本身
/// 就漏过一次:它写着覆盖 post_save,而代码里根本没有 —— 文档承诺和实际覆盖面
/// 对不上时,读者会以为某条已被检查,比不写还糟.改动任一侧时请同步这一句.
///
/// 目前**有意不报**的只剩两类,都是"没写的字段被填上默认值"而非"写了的被丢掉":
/// command 级 `timeout_ms` 的兜底(DSL 侧另有 `validate_action_book` 把关),
/// 以及 `post_save.enabled = false`(那是明确的"关掉").
///
/// 开头那道「这文件到底是不是 schema」的闸门是后加的,理由见那里:解析成功 ≠ 看懂了,
/// 而下面每一条检查都只在**看懂了**的前提下才有意义.
pub fn lint_schema(raw: &str, path: &Path, lang: Lang) -> LintReport {
    let mut report = LintReport::default();

    let format = crate::io::detect_format(path);
    let parsed: Result<ConfigSchema, String> = match format {
        ConfigenFormat::Toml => toml::from_str(raw).map_err(|e| e.to_string()),
        ConfigenFormat::Json => serde_json::from_str(raw).map_err(|e| e.to_string()),
    };
    let schema = match parsed {
        Ok(s) => s,
        Err(detail) => {
            report.errors.push(t_fmt(
                lang,
                "lint.parse_failed",
                &[("detail", detail.as_str())],
            ));
            return report;
        }
    };

    // 「解析成功」≠「这是 schema」.`ConfigSchema` 每个字段都有 `#[serde(default)]`,
    // 于是**空文件 / 别人的 TOML / manifest / 顶层键全拼错的文档全都能解析成功**,
    // 然后下面每一条检查都不触发 —— 校验器对着一个自己完全没看懂的文件说 OK.
    // 实测这几种在修之前全是 `OK` + 退出码 0.
    //
    // 前两种情况在这里**就地结束**:文件都不是 schema 了,后面那些字段级检查报什么
    // 都是噪音.
    //
    // manifest 在 [`lint_file`] 那一层就被分走了 —— 那条命令能校验 manifest,不必
    // 在这里只说一句"这不是 schema".绕过 `lint_file` 直接拿 manifest 调本函数时,
    // 它会落到下面「顶层键一个都不会被读取」那条错误上,那句话对这种情况同样成立.
    let keys = crate::schema::top_level_keys(raw, format);
    if keys.is_empty() {
        report.errors.push(t_fmt(
            lang,
            "lint.empty_document",
            &[("kind", "Configen schema")],
        ));
        return report;
    }

    let unknown_keys = crate::schema::unknown_top_level_keys(raw, format);
    if !unknown_keys.is_empty() {
        let listed = format!("{unknown_keys:?}");
        if unknown_keys.len() == keys.len() {
            report.errors.push(t_fmt(
                lang,
                "lint.top_keys_unrecognized",
                &[("keys", listed.as_str()), ("kind", "Configen schema")],
            ));
            return report;
        }
        report.errors.push(t_fmt(
            lang,
            "lint.top_keys_unknown",
            &[("keys", listed.as_str())],
        ));
    }

    // 配置项 / 分组自己的键名(比顶层更常拼错:字段多,而且要写好几遍).
    // 报 error —— 认不得的键被丢掉,那一项少的东西界面上一声不吭,只有退出码能说话.
    for (at, key) in crate::schema::unknown_item_and_group_keys(raw, format) {
        report.errors.push(t_fmt(
            lang,
            "lint.unknown_field_dotted",
            &[("at", at.as_str()), ("key", key.as_str())],
        ));
    }

    // `[font]` / `[window]` 这些**表段内部**的键名.与上一条同一类问题,只是坐标
    // 不同 —— 此前这里是个明确的缺口(见 `unknown_top_level_keys` 的文档),
    // 实测 `[font]` 里写 `faimly = "X"` 拿到的还是 `OK` + 退出码 0.
    for (at, key) in crate::schema::unknown_section_keys(raw, format) {
        report.errors.push(t_fmt(
            lang,
            "lint.unknown_field_in_section",
            &[("at", at.as_str()), ("key", key.as_str())],
        ));
    }

    // 逐项检查统一走这一条循环.**不要再写第二个只跑 `schema.configs` 的循环** ——
    // 历史上 clamp 和 action 丢弃各自只跑了顶层,同一份字段定义放进 `groups[].items`
    // 就换了个行为,而校验器一声不吭.收成一个迭代器之后,"两层都覆盖"是结构性的.
    //
    // 分组**自己**的字段(只有 `preset` / `width` 两个共享样式字段)在这条循环外,
    // 因为 `all_items_with_scope` 迭代的是配置项 —— 见下面的 `group_style_warnings`.
    let preset_names: Vec<&str> = PresetKind::ALL.iter().map(|k| k.as_str()).collect();
    // TOML 没有 null:option_values 里映射成 null 的值一旦被选中,写盘必然失败
    // (`json_to_toml_item` 的 UnsupportedType::Null).validate 要在这里提前报.
    let toml_output = schema.output.as_ref().map(|o| o.format) == Some(OutputFormat::Toml);
    for (item, group) in all_items_with_scope(&schema) {
        if let Err(e) = validate_item(item) {
            report
                .errors
                .push(scoped_label(lang, group, &item.key, &e.to_string()));
        }
        if toml_output
            && let Some(map) = &item.option_values
            && let Some(label) = map.iter().find(|(_, v)| v.is_null()).map(|(k, _)| k)
        {
            report.errors.push(scoped_label(
                lang,
                group,
                &item.key,
                &t_fmt(
                    lang,
                    "lint.option_values.null_toml",
                    &[("label", label.as_str())],
                ),
            ));
        }
        if let Some(w) = clamped_default_warning(lang, item, group) {
            report.warnings.push(w);
        }
        if let Some(w) = dropped_actions_warning(lang, item, group) {
            report.warnings.push(w);
        }
        if let Some(w) = action_timeout_warning(lang, item, group) {
            report.warnings.push(w);
        }
        report.warnings.extend(unknown_enum_value_warnings(
            lang,
            item,
            group,
            &preset_names,
        ));
    }
    for g in schema.groups.iter().flatten() {
        report
            .warnings
            .extend(group_style_warnings(lang, g, &preset_names));
    }
    if let Some(groups) = &schema.groups {
        // 分组 key 重复.运行时会把它改名成 `key-2` 保住内容(见
        // `parse_schema_with_warnings`),所以这里**不是**「东西被丢了」—— 但文件从此
        // 与运行时对不上:作者写的两个 key 有一个不作数,而他没法从界面上看出来.
        // 判 error 而不是 warning,理由就是这条:CI 放过它,作者就永远不知道.
        let mut seen_group_keys: HashSet<&str> = HashSet::new();
        let mut dup: Vec<&str> = Vec::new();
        for g in groups {
            if !seen_group_keys.insert(g.key.as_str()) && !dup.contains(&g.key.as_str()) {
                dup.push(g.key.as_str());
            }
        }
        if !dup.is_empty() {
            report.errors.push(t_fmt(
                lang,
                "lint.duplicate_group_key",
                &[("keys", dup.join(", ").as_str())],
            ));
        }
        // 同一配置项 key 在 group.items 里重复声明(同一个组内或跨组).
        // 顶层重复由下面 `validate_config_paths(&schema.configs)` 报 error;group 内
        // 的那一份在收集冲突时也按 key 去重了,所以只能单独扫.
        //
        // 只在**类型或默认值不一致**时报:两份声明相同时,同一个值在两组里展示
        // (示例 schema 里的 `cache_dir`)是可用写法;不一致时运行期 `all_items()`
        // 只保留第一份,后面的 default / type 被静默忽略 —— 作者从界面上看不出.
        let mut first_item: HashMap<&str, &ConfigItem> = HashMap::new();
        let mut first_group: HashMap<&str, &str> = HashMap::new();
        let mut dup_items: Vec<(String, String)> = Vec::new();
        let mut reported: HashSet<&str> = HashSet::new();
        for g in groups {
            for item in &g.items {
                match first_item.get(item.key.as_str()) {
                    None => {
                        first_item.insert(item.key.as_str(), item);
                        first_group.insert(item.key.as_str(), g.key.as_str());
                    }
                    Some(first) => {
                        // 比 effective_default_value 而不是裸 default:`option_values`
                        // 会把标签映射成落盘值,两处 default 标签相同、映射不同时
                        // 后一份的默认值仍然会被忽略.
                        if (first.r#type != item.r#type
                            || first.effective_default_value() != item.effective_default_value())
                            && reported.insert(item.key.as_str())
                        {
                            let first_g = first_group[item.key.as_str()];
                            let at = if first_g == g.key.as_str() {
                                first_g.to_string()
                            } else {
                                format!("{first_g} / {}", g.key)
                            };
                            dup_items.push((item.key.clone(), at));
                        }
                    }
                }
            }
        }
        dup_items.sort();
        for (key, at) in dup_items {
            report.warnings.push(t_fmt(
                lang,
                "lint.duplicate_group_item",
                &[("key", key.as_str()), ("at", at.as_str())],
            ));
        }
    }

    // 路径冲突.收集方式必须与 `parse_schema_with_warnings` 一致,否则同一份 schema
    // 在 lint 与运行时会有两种结论.
    //
    // 分两步,不能用 `all_items()`:那个方法会按 key 去重,于是顶层重复 key 检测不出来.
    //   1) 顶层 configs 原样传(不去重)—— 重复 key 靠这一步抓;
    //   2) 有 groups 时再按「顶层 configs + group.items、按 key 去重」收集一遍 ——
    //      捕捉 group.items 与顶层之间的路径冲突.顶层**不能过滤 `group.is_none()`**:
    //      写了 group 但没进 group.items 的 orphan 同样会参与 parse 的合并校验,
    //      漏掉它 lint 就会说 OK,而运行时整份 schema 被丢弃、回退内置默认.
    //      判定只看 key,收集顺序不影响结论.
    if let Err(e) = validate_config_paths(&schema.configs) {
        report.errors.push(t_fmt(
            lang,
            "lint.path_conflict",
            &[("detail", e.to_string().as_str())],
        ));
    }
    if let Some(groups) = &schema.groups {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut all: Vec<ConfigItem> = Vec::with_capacity(schema.configs.len());
        for item in &schema.configs {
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
            let msg = t_fmt(
                lang,
                "lint.path_conflict",
                &[("detail", e.to_string().as_str())],
            );
            if !report.errors.contains(&msg) {
                report.errors.push(msg);
            }
        }
    }

    // ---- 归一化差异检测 ----
    //
    // 口径:**只报「用户写的东西被丢掉了」,不报「没写的字段被填上默认值」**.
    //
    // 后者用「归一化前后整体是否相等」来判断会全军覆没:`validate_output` 会把
    // `auto_save_interval_ms: None` 填成默认、`validate_actions` 会给每条 action
    // 补 `timeout_ms`……于是每个正常 schema 都报一堆警告.警告一旦变成噪音,
    // 作者就会彻底无视它,那比不报更糟.

    // output.path 为空 → 整段 output 被忽略.这是真的失效,报 error.
    let normalized_output = validate_output(schema.output.clone());
    if schema.output.is_some() && normalized_output.is_none() {
        report
            .errors
            .push(t(lang, "lint.output.empty_path").to_string());
    }

    // auto_save_interval_ms 越界 → 被**重置为默认**(不是夹到上限,走的是
    // `normalize_timeout_ms` 那条语义).运行时不吭声,而后果不小:写 0 的人多半想说
    // "别自动保存",拿到手的却是 150ms —— 全套设置里最激进的那个.
    if let Some(raw) = schema.output.as_ref().and_then(|o| o.auto_save_interval_ms)
        && let Some(after) = normalized_output
            .as_ref()
            .and_then(|o| o.auto_save_interval_ms)
        && raw != after
    {
        report.warnings.push(t_fmt(
            lang,
            "lint.output.autosave_range",
            &[
                ("raw", raw.to_string().as_str()),
                ("max", MAX_AUTO_SAVE_INTERVAL_MS.to_string().as_str()),
                ("default", after.to_string().as_str()),
            ],
        ));
    }

    // repaint_interval_ms 越界 → 被禁用.只有越界才会变,整体比较无假阳性.
    if validate_repaint_interval(schema.repaint_interval_ms) != schema.repaint_interval_ms {
        report
            .warnings
            .push(t(lang, "lint.schema.repaint_range").to_string());
    }

    // schema 顶层那两个字符串枚举.字段本身是 `Option<String>`(原文还在),所以直接查;
    // `output.reload_policy` 连原文都没了,只能回 raw 文本上扫(见下面的 scanner 区).
    //
    // 这里**不** trim / 转小写:`theme` 是全项目唯一逐字符比较的字符串字段
    // (见 `schema::theme::is_dark_theme`),归一之后再查就会把 `"Dark"` 放过去,
    // 而那正是运行时认不得、界面照浅色显示的那个写法.
    if let Some(raw) = schema.theme.as_deref() {
        // 空串与「没写」同义(都落浅色),不该报 —— trim 只用在这里,不参与上面的比较.
        if !raw.trim().is_empty() && !THEMES.iter().any(|(name, _)| name == &raw) {
            let known: Vec<&str> = THEMES.iter().map(|(name, _)| *name).collect();
            report.warnings.push(unparsed_value_warning(
                lang,
                "theme",
                raw,
                &known,
                t(lang, "lint.fallback.theme_light"),
            ));
        }
    }
    // 判据同样取自访问器(回退到缺省 `Md` = 没认这个串),合法值清单只进文案:
    // 这份清单漏了新值最多是提示少列一个,不会把合法值报成错的.
    if let Some(raw) = schema.spacing_scale.as_deref() {
        let s = raw.trim();
        if !s.is_empty()
            && !s.eq_ignore_ascii_case("md")
            && schema.spacing_scale_kind() == SpacingScale::Md
        {
            report.warnings.push(unparsed_value_warning(
                lang,
                "spacing_scale",
                raw,
                &["xs", "sm", "md", "lg", "xl"],
                t(lang, "lint.fallback.spacing_md"),
            ));
        }
    }

    // window 的越界值会被 clamp 回默认 —— 但要**逐字段**比对,不能整体 `!=`.
    // 整体比较会把「没写的 `position` 被填成 Center」也算成问题(见下),那是
    // 「没写的字段被填上默认值」,按本文件的口径不报.
    if let Some(w) = schema.window {
        let v = validate_window(Some(w));
        // 下面两种都不是「越界」,是**写法冲突**,得用各自准确的文案报;
        // 混进几何比对里会让它们顶着「有越界值」的错文案多报一遍 —— 坐标本身完全合法.
        let xy_ignored = w.position.is_some() && (w.x.is_some() || w.y.is_some());
        let xy_half = w.position.is_none() && (w.x.is_some() != w.y.is_some());
        // 逐字段点名**变了哪些**以及改成了什么 —— 笼统一句「有越界值」在 window 有
        // 8 个字段时等于没说:作者知道有东西被改了,但不知道是哪个.
        let unset = t(lang, "lint.window.unset");
        let show = |v: Option<f32>| v.map_or_else(|| unset.to_string(), |f| f.to_string());
        let mut fixed: Vec<String> = Vec::new();
        for (name, from, to) in [
            ("width", w.width, v.width),
            ("height", w.height, v.height),
            ("min_width", w.min_width, v.min_width),
            ("min_height", w.min_height, v.min_height),
        ] {
            if from != to {
                fixed.push(format!("{name}: {from} → {to}"));
            }
        }
        // 坐标只在**没有**被上面那两条写法冲突接管时才比,否则会把"压根没生效的
        // x / y"再按几何报一遍.
        if !xy_ignored && !xy_half {
            for (name, from, to) in [("x", w.x, v.x), ("y", w.y, v.y)] {
                if from != to {
                    fixed.push(format!("{name}: {} → {}", show(from), show(to)));
                }
            }
        }
        if !fixed.is_empty() {
            report.warnings.push(t_fmt(
                lang,
                "lint.window.out_of_range",
                &[("list", fixed.join("; ").as_str())],
            ));
        }
        // 同时给了 position 和 x / y:按文档以 position 为准,**x / y 会被丢掉** ——
        // 这属于「用户写的东西不作数」,得说一声.
        if xy_ignored {
            report
                .warnings
                .push(t(lang, "lint.window.xy_ignored").to_string());
        }
        // 只给了一个坐标:坐标模式要求成对(缺的那一半推不出来),位置会回退 center.
        if xy_half {
            report
                .warnings
                .push(t(lang, "lint.window.xy_half").to_string());
        }
    }

    // actions 表:只比对**条目数** —— 条目被丢弃(空 label / 空命令)是真问题,
    // timeout 兜底填默认不是.
    if let Some(book) = &schema.actions {
        let after = validate_action_book(schema.actions.clone())
            .map(|b| b.0.len())
            .unwrap_or(0);
        if after < book.0.len() {
            report.warnings.push(t_fmt(
                lang,
                "lint.actions.dropped",
                &[("n", (book.0.len() - after).to_string().as_str())],
            ));
        }
    }
    // 逐项 action 丢弃的检查已并入上面的 `all_items_with_scope` 循环 —— 原先这里
    // 另有一个只跑 `schema.configs` 的循环,分组里被丢掉的 action 因此永远不报.
    report.errors.extend(action_command_errors(lang, &schema));
    if let Some(p) = &schema.post_save {
        report.warnings.extend(post_save_warnings(lang, p));
    }
    if let Some(o) = &schema.output
        && let Some(mismatch) = crate::schema::output_format_path_warning(o)
    {
        report.warnings.push(mismatch.render(lang));
    }

    // `ui.hide_show_in_finder_button` / `ui.hide_open_button` 已废弃:它们控制的那个
    // 按钮都已经不存在了(前者换成「⌘ 双击」在文件管理器中定位,后者随 File → Open
    // 整条移除).字段本身保留(删掉的话老 schema 会撞上未知键那条 error),但任何取值
    // 都不再影响界面 —— 而"写了一个不生效的键"正是这个 lint 存在的理由,所以这里必须
    // 说话,不能让它静默失效.
    deprecated_ui_key_warnings(raw, format, lang, &mut report.warnings);

    // `ui.language` 在 schema 里**不生效** —— 与上面两个废弃键不同,这个键本身没有
    // 废弃、在 manifest 里写完全正常;不生效的只是"写在这儿"这一件事.
    //
    // 原因不是实现偷懒:界面语言跟着**读者**走,不跟着配置文件走.菜单栏是全局的、
    // 不属于任何 session,若各 schema 各写一门语言,切 tab 时整条菜单栏会跟着跳.
    //
    // 字段保留在 `UiConfig` 里只是为了不让老文件撞上"未知键"那条 error —— 而
    // "写了一个不生效的键"正是这个 lint 存在的理由,所以这里必须说话.
    if crate::schema::ui_section_key_present(raw, format, "language") {
        report
            .warnings
            .push(t(lang, "lint.ui_language_in_schema").to_string());
    }

    // group 顶层误用 item 专属字段:serde 会静默忽略这些字段,作者写完以为生效,
    // 实际完全没有作用.运行时只打 info! 日志,这里报给作者.
    let fmt = crate::io::detect_format(path);
    for m in crate::schema::find_group_field_misuse(raw, fmt) {
        report.warnings.push(t_fmt(
            lang,
            "lint.group_field_misuse",
            &[
                ("group", format!("{:?}", m.group_key).as_str()),
                ("field", m.fields.join(", ").as_str()),
            ],
        ));
    }

    // `window.position` 写了不认识的字符串:反序列化把它当成"没写"(两者都是 `None`),
    // 于是这一句被静默忽略.运行时只打 info!,这里报给作者.
    //
    // 后果得说准:`position` 落空**不等于**回退 center —— 要是 `x` / `y` 也在,
    // 落空反而激活了坐标模式,与 README 那句「以 position 为准,`x`/`y` 被忽略」
    // 正好相反.所以按 schema 里 x / y 的实际写法分三种说法.
    if let Some(bad) = crate::schema::find_unknown_window_position(raw, fmt) {
        let tail = match schema.window.as_ref() {
            Some(w) if w.x.is_some() && w.y.is_some() => "lint.window.pos_tail_xy_both",
            Some(w) if w.x.is_some() || w.y.is_some() => "lint.window.pos_tail_xy_half",
            _ => "lint.window.pos_tail_center",
        };
        report.warnings.push(t_fmt(
            lang,
            "lint.window.pos_unknown",
            &[
                ("value", format!("{bad:?}").as_str()),
                ("tail", t(lang, tail)),
                (
                    "legal",
                    crate::schema::WindowPositionPreset::ALL
                        .join(" / ")
                        .as_str(),
                ),
            ],
        ));
    }
    // 同样是 raw 扫描(`ReloadPolicy` 的 `Deserialize` 会把原文吃掉).宽容照旧 ——
    // 这条只让作者知道"你写的那个串我没认",不回退成硬错误.
    if let Some(bad) = crate::schema::find_unknown_reload_policy(raw, fmt) {
        report.warnings.push(unparsed_value_warning(
            lang,
            "output.reload_policy",
            &bad,
            ReloadPolicy::NAMES,
            t(lang, "lint.fallback.reload_none"),
        ));
    }

    // 「只对某些 type 生效」的字段:写在别的类型上 serde 照样收下,渲染路径却
    // 永远读不到 —— 作者写完以为生效,实际什么都没发生.加新控件时往
    // [`TYPE_GATED_FIELDS`] 里加一行,而不是再加一个循环.
    for item in schema.all_items() {
        for (is_set, field, owners) in TYPE_GATED_FIELDS {
            if is_set(item) && !owners.contains(&item.r#type) {
                let names: Vec<&str> = owners.iter().map(|t| type_name(*t)).collect();
                report.warnings.push(t_fmt(
                    lang,
                    "lint.type_gated_field",
                    &[
                        ("key", format!("{:?}", item.key).as_str()),
                        ("field", field),
                        ("types", names.join("\" / \"").as_str()),
                    ],
                ));
            }
        }
    }

    // path_kind 的**值**本身由 `unknown_enum_value_warnings` 统一查(那张表里有一行),
    // 这里只管 path_kind 生效之后的组合:string_list 的每一行也走同一个按钮,所以一并纳入.
    for item in schema.all_items() {
        if !matches!(item.r#type, ConfigType::Path | ConfigType::StringList) {
            continue;
        }
        if item.path_filter.is_some()
            && item.path_kind_value() == crate::schema::PathKind::Directory
        {
            report.warnings.push(t_fmt(
                lang,
                "lint.path_filter_on_directory",
                &[("key", format!("{:?}", item.key).as_str())],
            ));
        }
    }

    // 颜色:解析不了 / 在另一个主题下与面板糊在一起.
    report.warnings.extend(color_warnings(lang, &schema));

    // 条件表达式指向了不存在的 key —— 那条子句永远不成立,而界面上什么都看不出来.
    report
        .warnings
        .extend(show_when_target_warnings(lang, &schema));

    // 全部检查都跑完了,最后统一给告警里的 `配置项 "foo"` / `分组 "foo"` 补上行号.
    // **放在出口而不是逐个检查点**是刻意的:检查点有几十处,给每处都传一遍行号既要
    // 改几十个签名,以后新加的检查也一定会忘.在出口改写,新的检查自动带上.
    annotate_with_lines(&mut report, &item_lines(raw, format), lang);
    // 补完行号才排得了序 —— 顺序取自刚写进去的那个 N.
    sort_by_line(&mut report, lang);

    report
}

/// TOML 里每个 `key = "..."` 的**值** → 它所在的行号(从 1 起).
///
/// 认的是**值**而不是路径:配置项与分组都用 `key = "..."` 标身份,而一层层跟着
/// `configs` / `groups[].items` 去走要多写一份"schema 长什么样"的知识 —— 那份知识
/// 会过期.重名时取**先**出现的那个.
///
/// JSON 那边没有 span,返回空表:告警保持原样,这个功能安静地退化掉,不报错.
fn item_lines(raw: &str, format: ConfigenFormat) -> HashMap<String, usize> {
    use toml_edit::{Item, Table, Value};

    /// 把一个"值 → 行号"装进表里.`key = "foo"` 里的 `foo` 就是我们要找的.
    fn take(name: &str, value: &Value, raw: &str, out: &mut HashMap<String, usize>) {
        if name != "key" {
            return;
        }
        if let Value::String(s) = value
            && let Some(span) = s.span()
        {
            // span 是**字节**偏移,而且只覆盖带引号的字面量;数它前面有几个换行即可.
            let line = raw[..span.start].bytes().filter(|b| *b == b'\n').count() + 1;
            out.entry(s.value().clone()).or_insert(line);
        }
    }

    fn walk_table(t: &Table, raw: &str, out: &mut HashMap<String, usize>) {
        for (k, item) in t.iter() {
            if let Item::Value(v) = item {
                take(k, v, raw, out);
            }
            walk_item(item, raw, out);
        }
    }

    fn walk_item(item: &Item, raw: &str, out: &mut HashMap<String, usize>) {
        match item {
            Item::Table(t) => walk_table(t, raw, out),
            Item::ArrayOfTables(a) => a.iter().for_each(|t| walk_table(t, raw, out)),
            // 行内表也要走:`configs = [{ key = "foo", ... }]` 是合法 TOML,而那种
            // 写法下 `key` 藏在一个 `Value` 里 —— 两层都要:`Array` 是
            // `items = [{...}]`,直接 `InlineTable` 是 `items = { key = ... }`.
            Item::Value(Value::Array(a)) => {
                for v in a.iter() {
                    if let Value::InlineTable(t) = v {
                        for (k, v) in t.iter() {
                            take(k, v, raw, out);
                        }
                    }
                }
            }
            Item::Value(Value::InlineTable(t)) => {
                for (k, v) in t.iter() {
                    take(k, v, raw, out);
                }
            }
            _ => {}
        }
    }

    if format != ConfigenFormat::Toml {
        return HashMap::new();
    }
    // **必须走 `Document`(不可变)而不是 `DocumentMut`**:后者是给"改文档"用的,
    // 里面的值**不带 span**(实测 `Value::span()` 一律 `None`),照着它写的行号会
    // 一条都拿不到 —— 而且不会报错,只是这个功能安静地什么都不做.
    let Ok(doc) = raw.parse::<toml_edit::Document<String>>() else {
        return HashMap::new();
    };
    let mut out = HashMap::new();
    walk_table(doc.as_table(), raw, &mut out);
    out
}

/// 把告警里的 `配置项 "foo"` / `分组 "foo"` 改写成 `配置项 "foo"(第 3 行)`.
///
/// 作者拿到「配置项 "foo" 的 color 不是合法颜色」之后,还得自己 grep 找 `foo` 在哪 ——
/// 长 schema 里这是实打实的一步;而 `foo` 在某个分组的 `items` 底下时更麻烦,得先知道
/// 是哪个分组.
///
/// 只认真实存在的表项名,查不到就原样留着:一条挂着**不存在**的行号的告警比没有行号
/// 更糟 —— 作者会照着它翻到一行无关的内容,然后开始怀疑校验器.
fn annotate_with_lines(report: &mut LintReport, lines: &HashMap<String, usize>, lang: Lang) {
    if lines.is_empty() {
        return;
    }
    // 前缀与后缀都随语言走.这里**必须**与 `lint.where.item` / `lint.where.group` 的
    // 开头一致 —— 认不出来就整条消息原样留下,行号不出现(而不是错上加错).
    let item_prefix = t_fmt(lang, "lint.where.item", &[("name", "\"")]);
    let group_prefix = t_fmt(lang, "lint.where.group", &[("name", "\"")]);
    let item_prefix = item_prefix.as_str();
    let group_prefix = group_prefix.as_str();
    let fix = |msg: &str| -> String {
        let mut out = String::with_capacity(msg.len() + 16);
        let mut rest = msg;
        while let Some((at, prefix)) = [item_prefix, group_prefix]
            .into_iter()
            .filter_map(|p| rest.find(p).map(|i| (i, p)))
            .min_by_key(|(i, _)| *i)
        {
            out.push_str(&rest[..at + prefix.len()]);
            let after = &rest[at + prefix.len()..];
            let Some(end) = after.find('"') else {
                out.push_str(after);
                return out;
            };
            // 名字连**收尾的那个引号**一起写出去,行号落在引号外面:
            // `配置项 "beta"(第 12 行) 的 color`,不是 `配置项 "beta(第 12 行)"`.
            out.push_str(&after[..=end]);
            if let Some(n) = lines.get(&after[..end]) {
                out.push_str(&t_fmt(
                    lang,
                    "lint.line_suffix",
                    &[("n", n.to_string().as_str())],
                ));
            }
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        out
    };
    for msg in report.errors.iter_mut().chain(report.warnings.iter_mut()) {
        *msg = fix(msg);
    }
}

/// 一条消息里那个行号标记的 N.
fn line_of(msg: &str, lang: Lang) -> Option<usize> {
    // 标记从表里那句**按 `{n}` 拆开**得到,而不是照抄一份 "(第 " —— 抄一份就等于
    // 两处各写一遍,改文案时必然漂移成"写出去的和认不出的不是同一个".
    let pattern = t(lang, "lint.line_suffix");
    let (open, close) = pattern.split_once("{n}")?;
    let at = msg.find(open)?;
    let after = &msg[at + open.len()..];
    let end = after.find(close)?;
    after[..end].trim().parse().ok()
}

/// 把带行号的告警按行号排好 —— 作者从上往下顺着文件改一遍就完事了.
///
/// 此前顺序是**检查的执行顺序**,与文件里的顺序无关:先报第 40 行那条 clamp,再报
/// 第 3 行那个坏颜色,最后又回到第 25 行.作者得在文件里来回跳.
///
/// 没有行号的(JSON / 顶层键 / `show_when` 指向虚拟 key 的)一律排**最后**并保持
/// 它们原本的相对顺序 —— 那些说不清在哪,插进中间只会打乱阅读.用的是稳定排序,
/// 同类之间不乱.
fn sort_by_line(report: &mut LintReport, lang: Lang) {
    let key = |m: &String| line_of(m, lang).unwrap_or(usize::MAX);
    report.errors.sort_by_key(key);
    report.warnings.sort_by_key(key);
}

/// 会被 `parse_color_rgba` 解析的字段:(取值, 字段名, 是否当**文字**用).
///
/// 两条检查的力度不一样,分界线就是 `as_text`:
///
/// - **文字**要能读,门口槛(见 [`MIN_TEXT_CONTRAST`]);
/// - **装饰**(色条/边框/分隔线/背景)可以是刻意的低对比 —— `divider_color = "#E0E0E0"`
///   配浅色面板正是画细线的手法,拿文字的尺子去量它只会满屏假警告.这里只在
///   **跟面板一模一样**时报一句:那个颜色等于没写.
type ColorField = (
    fn(&crate::schema::ConfigItem) -> Option<&str>,
    &'static str,
    bool,
);
const COLOR_FIELDS: &[ColorField] = &[
    (|i| i.color.as_deref(), "color", true),
    (
        |i| i.description_color.as_deref(),
        "description_color",
        true,
    ),
    (|i| i.prefix_color.as_deref(), "prefix_color", true),
    (|i| i.suffix_color.as_deref(), "suffix_color", true),
    (|i| i.accent.as_deref(), "accent", false),
    (|i| i.background.as_deref(), "background", false),
    (|i| i.hover_background.as_deref(), "hover_background", false),
    (|i| i.border_color.as_deref(), "border_color", false),
    (
        |i| i.hover_border_color.as_deref(),
        "hover_border_color",
        false,
    ),
    (|i| i.divider_color.as_deref(), "divider_color", false),
];

/// `COLOR_FIELDS` 里所有字段名.给"新增 `*color` 字段没归类"那条守卫用.
pub fn color_field_names() -> Vec<&'static str> {
    COLOR_FIELDS.iter().map(|(_, name, _)| *name).collect()
}

/// 文字的对比度门槛:WCAG 对大号文字与非文字 UI 组件要求的 3:1.
///
/// 不取正文标准的 4.5:configen 是工具界面,label 字号小、配色留白也大,按 4.5
/// 去卡会把 egui 自己 `weak_text_color` 那种正常配色也报出来 —— 一条总会误报的
/// 检查等于没有检查.3 刚好把"和背景糊在一起"这档挑出来:实测 egui 深色主题的
/// `text_color`(#8C8C8C)对面板 #1B1B1B 是 5.3:1,而示例里那个 #333333 是 1.4:1.
/// 主题名 → 它的面板底色.两个主题都查,是因为 **manifest 顶层的 `theme` 会覆盖
/// schema 自己的 `theme`**(见 `ConfigSchema::theme` 的文档)—— 作者按浅色挑的颜色,
/// 用户一个全局深色主题就能让它整片看不见.
fn theme_panels() -> [(&'static str, egui::Color32); 2] {
    [
        ("lint.theme.light", egui::Visuals::light().panel_fill),
        ("lint.theme.dark", egui::Visuals::dark().panel_fill),
    ]
}

fn hex_of(c: egui::Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// `font` 段的检查.**schema 侧与 manifest 侧共用同一份**.
///
/// 为什么必须共用:manifest 上的 `font` 是**工作区级覆盖** —— `Some(_)` 时
/// `load_user_font` 直接拿它,`schema.font` 连读都不读(见 `Manifest::font` 的文档).
/// 于是同一个错写在这两处的后果差得很远:写进 schema 只毁那一份,写进 manifest
/// 毁全部.两侧各查各的,迟早会漏掉一侧 —— `theme` / `repaint_interval_ms` 就是这么
/// 漏的(`lint_manifest` 里那两条注释),`font` 是同一批的第三个,当时没跟上.
fn push_font_warnings(out: &mut Vec<String>, lang: Lang, font: &crate::schema::FontConfig) {
    // 两侧说的是同一句 `font 的 xxx` —— 不带作用域前缀.加前缀反而要读者先知道
    // "manifest 的 font" 和 "schema 的 font" 有什么区别,而结论(会被忽略 / 会盖住
    // 全部)在具体那句文案里已经说清了.
    let where_ = t(lang, "lint.where.font");
    if let Some(raw) = font.default_color.as_deref() {
        push_color_warnings(
            out,
            lang,
            where_,
            "default_color",
            raw,
            true,
            TextBase::Panel,
        );
    }

    // `font.path` 指不到文件时 `fonts::load_user_font` 只打一行 `info!` 就回落 ——
    // 屏幕上一个字不说.用户看到的是"配了字体但没变样",接着会去怀疑别的东西.
    //
    // **只查绝对路径**.相对路径按进程 cwd 解析(`std::fs::read` 的语义),而 `validate`
    // 未必从用户启动 app 的那个目录跑 —— 查了就是误报,而一条会误报的检查很快就会被
    // 人忽略.`FontConfig::path` 的文档本来就写着"绝对路径",所以这个取舍不误伤正常用法.
    if let Some(p) = font.path.as_deref() {
        let expanded = crate::schema::expand_tilde(p);
        if expanded.is_absolute() && !expanded.is_file() {
            out.push(t_fmt(
                lang,
                "lint.font.path_missing",
                &[
                    ("where", where_),
                    ("path", format!("{:?}", p.display().to_string()).as_str()),
                ],
            ));
        }
    }
}

/// 这段文字**画在什么底色上**.光有颜色不够 —— 告警里那句「在 X 上几乎看不见」
/// 得指对地方.
///
/// 三个来源按优先级往下找:字段自己的 `background` > preset 自带的背景 > 面板.
/// 只认后者的后果实测过两回:先是 `background = "#1E1E2E"` + `color = "#CDD6F4"`
/// 被判成"与面板只有 1.4:1"(实际 12:1,作者按提示把字改暗才是真的看不见了);
/// 再是 `preset = "accented"`(底 `#FFFAEC`)那种,指着面板说话,作者改面板,
/// 卡片上的字一点没动.
#[derive(Clone, Copy)]
enum TextBase {
    /// 没有自定义底色 —— 就是面板(要分两个主题各查一遍).
    Panel,
    /// 字段自己的 `background`.
    Field(egui::Color32),
    /// preset 自带的背景,附上 preset 名好让告警指得准.
    Preset(&'static str, egui::Color32),
}

/// 一个颜色值查一遍:解析得了吗?在某个主题下看得见吗?
///
/// `where_` 是给人看的位置描述(已经拼好的 `配置项 "x" 的` / `font 的`).
/// `on` 见 [`TextBase`].
fn push_color_warnings(
    out: &mut Vec<String>,
    lang: Lang,
    where_: &str,
    field: &str,
    raw_value: &str,
    as_text: bool,
    on: TextBase,
) {
    let Some(rgba) = crate::schema::parse_color_rgba(raw_value) else {
        out.push(t_fmt(
            lang,
            "lint.color.unparsed",
            &[
                ("where", where_),
                ("field", field),
                ("value", format!("{raw_value:?}").as_str()),
            ],
        ));
        return;
    };
    let c = egui::Color32::from_rgb(rgba[0], rgba[1], rgba[2]);
    let quoted = format!("{raw_value:?}");
    // 值是 `String` 而不是 `&str`:好几个是现场 `format!` 出来的,而 `t_fmt` 要的是
    // 引用切片 —— 借用它们就得先有个地方存.末尾统一转一次引用视图.
    let mut args: Vec<(&str, String)> = vec![
        ("where", where_.to_string()),
        ("field", field.to_string()),
        ("value", quoted),
        ("min", format!("{MIN_TEXT_CONTRAST:.1}")),
    ];
    let render = |lang: Lang, key: &'static str, args: &[(&str, String)]| {
        let refs: Vec<(&str, &str)> = args.iter().map(|(k, v)| (*k, v.as_str())).collect();
        t_fmt(lang, key, &refs)
    };

    // 有自定义底色时只跟它比一次,不分主题 —— 那是个具体颜色,与系统深浅色无关.
    // 装饰字段(`as_text = false`)不走这条:`background` 是不是跟面板同色,仍然是
    // 相对面板才说得清.
    if as_text
        && let Some((key, preset, bg)) = match on {
            TextBase::Field(bg) => Some(("lint.color.invisible_on_own_bg", "", bg)),
            TextBase::Preset(name, bg) => Some(("lint.color.invisible_on_preset_bg", name, bg)),
            TextBase::Panel => None,
        }
    {
        let ratio = contrast_ratio(c, bg);
        if ratio < MIN_TEXT_CONTRAST {
            args.push(("preset", preset.to_string()));
            args.push(("bg", hex_of(bg)));
            args.push(("ratio", format!("{ratio:.1}")));
            out.push(render(lang, key, &args));
        }
        return;
    }

    for (theme_key, panel) in theme_panels() {
        let ratio = contrast_ratio(c, panel);
        if as_text {
            if ratio < MIN_TEXT_CONTRAST {
                args.push(("theme", t(lang, theme_key).to_string()));
                args.push(("bg", hex_of(panel)));
                args.push(("ratio", format!("{ratio:.1}")));
                out.push(render(lang, "lint.color.invisible_on_theme", &args));
            }
        } else if ratio <= 1.0 {
            args.push(("theme", t(lang, theme_key).to_string()));
            args.push(("bg", hex_of(panel)));
            out.push(render(lang, "lint.color.same_as_panel", &args));
        }
    }
}

/// `[actions.x]` 上的颜色.全是装饰或装饰性文字,统一走"只查解析不了 + 跟面板同色".
fn action_spec_colors(
    action: &crate::schema::action::ActionSpec,
) -> [(&'static str, Option<&str>); 5] {
    [
        ("color", action.button.color.as_deref()),
        ("background", action.button.background.as_deref()),
        (
            "success_background",
            action.feedback.success_background.as_deref(),
        ),
        (
            "blocking.color",
            action.blocking.as_ref().and_then(|b| b.color.as_deref()),
        ),
        (
            "blocking.background",
            action
                .blocking
                .as_ref()
                .and_then(|b| b.background.as_deref()),
        ),
    ]
}

/// 旧写法 `[[configs.actions]]` 上的颜色.字段名与 [`action_spec_colors`] 有一段
/// 重叠但结构完全不同,不能合成一个 —— 合并要靠 `build_action_book`,而它会把
/// `schema.actions` **移走**([[`crate::schema::action::build_action_book`]] 里那句
/// `take()`),校验器只是读文件,不该付那个代价.
fn item_action_colors(action: &crate::schema::ItemAction) -> [(&'static str, Option<&str>); 4] {
    [
        ("color", action.color.as_deref()),
        ("background", action.background.as_deref()),
        ("pending_background", action.pending_background.as_deref()),
        ("success_background", action.success_background.as_deref()),
    ]
}

/// 一段文字和它**自己的**底色完全同色时点名.没有底色就无事可做.
///
/// 判据故意比 `ConfigItem` 那条轻:那边按 3:1 卡(`on` 参数),这边只卡"一模一样".
/// 按钮与遮罩层是配色自由度最高的地方 —— `background = "#E69500"` 配白字是常见样式,
/// 对橙底只有 2.2:1,拿 3:1 去量会满屏假警告.而"同一个颜色画在同一个颜色上"没有
/// 任何设计理由,报出来零误报空间.
///
/// 半透明的底不参与:它最终是什么颜色取决于叠在什么上,不该拿它的 RGB 当底.
fn push_same_color_warning(
    out: &mut Vec<String>,
    lang: Lang,
    where_: &str,
    text_field: &str,
    text_raw: &str,
    bg_field: &str,
    bg_raw: &str,
) {
    let (Some(t), Some(b)) = (
        crate::schema::parse_color_rgba(text_raw),
        crate::schema::parse_color_rgba(bg_raw),
    ) else {
        // 解析不了的那一半已经有"不是合法颜色"那条告警了,这里不重复报.
        return;
    };
    if b[3] == 255 && t[..3] == b[..3] {
        out.push(t_fmt(
            lang,
            "lint.color.same_as_own_bg",
            &[
                ("where", where_),
                ("text_field", text_field),
                ("text_value", format!("{text_raw:?}").as_str()),
                ("bg_field", bg_field),
                ("bg_value", format!("{bg_raw:?}").as_str()),
            ],
        ));
    }
}

/// 颜色相关的全部告警.
fn color_warnings(lang: Lang, schema: &crate::schema::ConfigSchema) -> Vec<String> {
    let mut out = Vec::new();

    if let Some(font) = schema.font.as_ref() {
        push_font_warnings(&mut out, lang, font);
    }

    // DSL 写法:名字取 **map key** 而不是 `spec.name` —— 后者由 `validate_action_book`
    // 在启动时回填,校验阶段还是空的,写进告警里就是 `action "" 的`.
    for (name, spec) in schema.actions.iter().flat_map(|b| b.0.iter()) {
        let where_ = t_fmt(
            lang,
            "lint.where.action",
            &[("name", format!("{name:?}").as_str())],
        );
        for (field, raw) in action_spec_colors(spec) {
            if let Some(raw) = raw {
                push_color_warnings(&mut out, lang, &where_, field, raw, false, TextBase::Panel);
            }
        }
        // 按钮上的字画在按钮自己的底上;`blocking` 遮罩层上的字画在它自己的底上.
        // 两对都得配起来看 —— 上面那张表是逐字段查的,字段之间的搭配它看不见.
        if let (Some(fg), Some(bg)) = (
            spec.button.color.as_deref(),
            spec.button.background.as_deref(),
        ) {
            push_same_color_warning(&mut out, lang, &where_, "color", fg, "background", bg);
        }
        if let Some(b) = spec.blocking.as_ref()
            && let (Some(fg), Some(bg)) = (b.color.as_deref(), b.background.as_deref())
        {
            push_same_color_warning(
                &mut out,
                lang,
                &where_,
                "blocking.color",
                fg,
                "blocking.background",
                bg,
            );
        }
    }

    for item in schema.all_items() {
        let where_ = t_fmt(
            lang,
            "lint.where.item",
            &[("name", format!("{:?}", item.key).as_str())],
        );
        // 这个字段上的文字(label / description / prefix / suffix)**画在它自己的
        // `background` 上**,不是面板上 —— 见 `push_color_warnings` 的 `on`.
        //
        // 底有**三个**来源,按优先级往下找:字段级 `background` > preset 自带的
        // 背景 > 面板.漏掉中间那个就会出现这种告警:`preset = "accented"`(底是
        // `#FFFAEC`)配 `color = "#FFFAEC"`,被判成「与面板底色 #F8F8F8 的对比度
        // 只有 1.0:1」—— 结论碰巧对,理由完全错;而换个主题那条理由连结论都保不住.
        //
        // 只认**不透明**的字段级 `background`:`#RRGGBBAA` 半透明时最终颜色取决于
        // 它叠在什么上,拿那个值本身当底算出来的对比度是错的.注意这里**不能**写
        // 成 `filter(...).or(preset_bg)` —— 半透明的字段级背景已经把 preset 的底
        // 盖掉了,那时该退回的是面板,不是 preset.
        let on = if item.background.is_some() {
            item.background
                .as_deref()
                .and_then(crate::schema::parse_color_rgba)
                .filter(|rgba| rgba[3] == 255)
                .map(|rgba| TextBase::Field(egui::Color32::from_rgb(rgba[0], rgba[1], rgba[2])))
                .unwrap_or(TextBase::Panel)
        } else {
            // preset 自带的背景是硬编码的不透明色(目前只有 `accented` 有).
            match crate::schema::ItemResolvedStyle::from_preset(item.preset_kind()).background {
                Some(bg) => TextBase::Preset(item.preset_kind().as_str(), bg),
                None => TextBase::Panel,
            }
        };
        for (get, name, as_text) in COLOR_FIELDS {
            if let Some(raw) = get(item) {
                push_color_warnings(&mut out, lang, &where_, name, raw, *as_text, on);
            }
        }
        // 旧写法:字段上挂的 `actions`.与上面那本注册表是**两个来源**,各查各的.
        for action in item.actions.as_deref().unwrap_or_default() {
            let btn = t_fmt(
                lang,
                "lint.where.item_button",
                &[
                    ("where", where_.as_str()),
                    ("name", format!("{:?}", action.label).as_str()),
                ],
            );
            for (field, raw) in item_action_colors(action) {
                if let Some(raw) = raw {
                    push_color_warnings(&mut out, lang, &btn, field, raw, false, TextBase::Panel);
                }
            }
            if let (Some(fg), Some(bg)) = (action.color.as_deref(), action.background.as_deref()) {
                push_same_color_warning(&mut out, lang, &btn, "color", fg, "background", bg);
            }
        }
    }

    // 分组自己也有三个颜色字段,而且是**容器级**的:写错的话整个组的边框 / 底色 / 色条
    // 一起静默消失(`merge_group` 里解析失败即 `None`,那一段就不画).
    //
    // 这三项一直没查,而 `validate` 对外承诺的是「所有颜色字段都查」.漏掉的原因是
    // 上面那张 `COLOR_FIELDS` 表签名收 `&ConfigItem`,group 套不进去 —— 上一轮补
    // `preset` / `width` 的 group 检查时(`group_style_warnings`)也没跟上颜色.
    //
    // 三个都按**装饰**查(不是文字):它们画在面板上,低对比是合法手法,只在"跟面板
    // 一模一样"时才提一句.组里没有标题色字段,所以底就是面板,不存在 item 那边
    // 「字段 background > preset 背景 > 面板」的三级查找.
    for group in schema.groups.iter().flatten() {
        let where_ = t_fmt(
            lang,
            "lint.where.group",
            &[("name", format!("{:?}", group.key).as_str())],
        );
        for (raw, field) in [
            (group.background.as_deref(), "background"),
            (group.border_color.as_deref(), "border_color"),
            (group.accent.as_deref(), "accent"),
        ] {
            if let Some(raw) = raw {
                push_color_warnings(&mut out, lang, &where_, field, raw, false, TextBase::Panel);
            }
        }
    }
    out
}

/// 一条 `show_when` 表达式里出现的全部 key(复合形态摊平,顺序即书写顺序).
fn show_when_keys<'a>(spec: &'a crate::schema::ShowWhenSpec, out: &mut Vec<&'a str>) {
    use crate::schema::{ShowWhenCompound, ShowWhenSpec};
    match spec {
        ShowWhenSpec::Single(c) => out.push(&c.key),
        ShowWhenSpec::Compound(ShowWhenCompound::All { all }) => {
            out.extend(all.iter().map(|c| c.key.as_str()));
        }
        ShowWhenSpec::Compound(ShowWhenCompound::Any { any }) => {
            out.extend(any.iter().map(|c| c.key.as_str()));
        }
    }
}

/// 一条表达式里的每个 key 都必须在 schema 里存在,否则报出来.
///
/// `consequence` 说明这条子句永远不成立时**用户会看到什么** —— 三种挂载点后果不同,
/// 合成一句"条件不生效"读者体会不到严重程度.
fn check_show_when_targets(
    out: &mut Vec<String>,
    lang: Lang,
    known: &HashSet<&str>,
    where_: &str,
    field: &str,
    spec: Option<&crate::schema::ShowWhenSpec>,
    consequence: &str,
) {
    let Some(spec) = spec else { return };
    let mut keys = Vec::new();
    show_when_keys(spec, &mut keys);
    let mut reported: Vec<&str> = Vec::new();
    for key in keys {
        if known.contains(key) || reported.contains(&key) {
            continue;
        }
        reported.push(key);
        out.push(t_fmt(
            lang,
            "lint.show_when_missing_key",
            &[
                ("where", where_),
                ("field", field),
                ("key", format!("{key:?}").as_str()),
                ("consequence", consequence),
            ],
        ));
    }
}

/// 取一条 `ActionWhen` 里的 `state` 子句.
///
/// 只有它引用 schema key —— 同一个结构上另外几种子句(`file_exists` / `file_missing`
/// / `env_set` / `env_equals`)引用的是文件系统与环境变量,没有 key 可查.
fn action_when_state(
    when: Option<&crate::schema::ActionWhen>,
) -> Option<&crate::schema::ShowWhenSpec> {
    when.and_then(|w| w.state.as_ref())
}

/// `show_when` / 动作 `when.state` 指向了一个 schema 里**不存在**的 key.
///
/// 运行时把"key 不存在"当成 JSON `null` 来比([`crate::schema::show_when`] 里那条
/// `unwrap_or_else`),于是 `equals = true` / `equals = "prod"` 这类子句**永远不成立**
/// —— 字段永远不显示、按钮永远不出现、动作永远不执行,而在此之前 `validate`
/// 一个字都不说.
///
/// 这与种子大小写拼错、颜色值拼错是同一类问题:作者以为生效了,实际静默按"没有值"
/// 处理.区别是后果更隐蔽 —— 拼错 key 不会报错,只会**少一个字段**,而少的那一个
/// 往往正是他没盯着看的那一个.作者只能对着 schema 反复读,读不出来.
///
/// 可以拿 state 的 key 集合当准绳:state 由 [`crate::state::AppState::from_schema`]
/// 建立,而读盘那条路(`io::read_output`)也要传 schema —— 两处都只产出 schema 里
/// 声明的 key,不存在"盘上有、schema 没有"的合法引用.
fn show_when_target_warnings(lang: Lang, schema: &crate::schema::ConfigSchema) -> Vec<String> {
    let items = schema.all_items();
    let known: HashSet<&str> = items.iter().map(|i| i.key.as_str()).collect();
    let mut out = Vec::new();

    for item in &items {
        let where_ = t_fmt(
            lang,
            "lint.where.item",
            &[("name", format!("{:?}", item.key).as_str())],
        );
        check_show_when_targets(
            &mut out,
            lang,
            &known,
            &where_,
            "show_when",
            item.show_when.as_ref(),
            t(lang, "lint.consequence.field_hidden"),
        );
    }

    for group in schema.groups.iter().flatten() {
        check_show_when_targets(
            &mut out,
            lang,
            &known,
            &t_fmt(
                lang,
                "lint.where.group",
                &[("name", format!("{:?}", group.key).as_str())],
            ),
            "show_when",
            group.show_when.as_ref(),
            t(lang, "lint.consequence.group_hidden"),
        );
    }

    // 名字同样取 map key:`spec.name` 要等 `validate_action_book` 回填,这里还是空的.
    //
    // 两处 `when` 都要查:整批一个(`policy.when`),每条命令一个(`command.when`).
    // 后者漏掉的话,恰好是"按钮点了、能跑的那几条跑了、不跑的那条不吭声"——
    // 用户看到的是命令少跑了一条,而没有任何地方说得出为什么.
    for (name, spec) in schema.actions.iter().flat_map(|b| b.0.iter()) {
        let where_ = t_fmt(
            lang,
            "lint.where.action",
            &[("name", format!("{name:?}").as_str())],
        );
        // `policy` 是 `#[serde(flatten)]` 进来的 —— DSL 里写的是 `[actions.x.when]`,
        // 不在 `[actions.x.policy.when]` 下面.告警按用户**写文件时**会用的路径写.
        check_show_when_targets(
            &mut out,
            lang,
            &known,
            &where_,
            "when.state",
            action_when_state(spec.policy.when.as_ref()),
            t(lang, "lint.consequence.action_batch_dead"),
        );
        for (n, cmd) in spec.commands.iter().enumerate() {
            check_show_when_targets(
                &mut out,
                lang,
                &known,
                &t_fmt(
                    lang,
                    "lint.where.command_nth",
                    &[
                        ("where", where_.as_str()),
                        ("n", (n + 1).to_string().as_str()),
                    ],
                ),
                "when.state",
                action_when_state(cmd.when.as_ref()),
                t(lang, "lint.consequence.command_dead"),
            );
        }
    }

    out
}

/// `validate` 的 IO 层:读文件 → lint → 诊断打到 stderr.
///
/// 退出码:0 通过 / 1 文件非法 / 2 文件读不到.
/// (用法错误的 2 由 `main` 在 `parse_args` 失败时返回,与这里同码但语义不同 ——
/// 两者都是「没法校验」,调用方只需判非 0.)
/// `--json` 写成 stdout 的那一行.字段名是给脚本 / pre-commit 读的**契约**,
/// 改名就是破坏兼容 —— 所以单独抽出来,由测试钉住.
#[doc(hidden)]
pub fn validate_payload(path: &Path, report: &LintReport, strict: bool) -> serde_json::Value {
    serde_json::json!({
        "path": path.display().to_string(),
        "ok": report.errors.is_empty() && (report.warnings.is_empty() || !strict),
        "errors": report.errors,
        "warnings": report.warnings,
    })
}

/// form 模式的共享结果:`main` 与 app 各持一份 `Arc`,提交与 action 结果都写这里.
#[derive(Default)]
pub struct FormResult {
    /// 提交成功后的正文;`None` = 还没提交(取消 / 关窗).
    pub body: std::sync::Mutex<Option<String>>,
    /// 有 save action 失败过.提交后异步发生,所以与 `body` 分开.
    pub action_failed: std::sync::atomic::AtomicBool,
}

/// form 收尾:从结果槽取正文并决定退出码.
///
/// `0` 成功 / `1` 取消(没提交)/ `3` 已输出但 save action 失败.
/// 写 stdout 留给 `main`;这里只做判定,便于直接测退出码.
pub fn form_result(result: &FormResult) -> (Option<String>, i32) {
    let body = result.body.lock().unwrap_or_else(|p| p.into_inner()).take();
    match body {
        Some(body)
            if result
                .action_failed
                .load(std::sync::atomic::Ordering::Relaxed) =>
        {
            (Some(body), 3)
        }
        Some(body) => (Some(body), 0),
        None => (None, 1),
    }
}

/// form 模式有 save action 失败时的 stderr 诊断.
///
/// 诊断固定中文:与 `validate` 一样属于命令行输出,不跟界面语言走.
/// 放在 `cli.rs` 而不是 `notifications.rs`,是为了让"命令行输出"集中在一处.
pub fn report_form_action_failure(origin: &str, failed: usize, total: usize, detail: &str) {
    write_stderr(&format!(
        "save action {origin} 失败({failed}/{total}):{detail}\n"
    ));
}

/// 写 stdout 并忽略 EPIPE.
///
/// `configen dump big.json | head` 是正常用法:读端提前关闭后,`println!` 会 panic
/// (退出码 101 + stderr 刷一屏).命令行工具不该因为下游不读了就崩.
pub fn write_stdout(body: &str) {
    use std::io::Write;
    let mut out = std::io::stdout();
    ignore_broken_pipe(out.write_all(body.as_bytes()).and_then(|()| out.flush()));
}

/// 写 stderr 并对 EPIPE 免疫.`eprintln!` 在管道读端提前关闭时会 panic
/// (`failed printing to stderr`),诊断信息再多也不该让工具崩掉——下游不读就算了.
pub fn write_stderr(body: &str) {
    use std::io::Write;
    let mut err = std::io::stderr();
    ignore_broken_pipe(err.write_all(body.as_bytes()).and_then(|()| err.flush()));
}

/// 只吞 EPIPE;其余写失败(满盘、stdout 已关闭)必须报错,否则命令退出 0,
/// 调用方会以为产物已经写出来了.
fn ignore_broken_pipe(result: std::io::Result<()>) {
    match result {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => {}
        Err(e) => panic!("写输出失败:{e}"),
    }
}

/// `validate [--json]`:校验一个或多个文件,返回进程退出码.
///
/// 退出码取最坏:0 全部通过 / 1 至少一个文件有 error / 2 至少一个文件读不到.
///
/// `json = true` 时单文件走 **stdout 的一行 JSON**(保持旧的
/// `{"path":…,"ok":…,"errors":[…],"warnings":[…]}` 契约);多文件走同样对象组成的
/// JSON 数组.人类读的那版照旧走 stderr,多文件时最后在 stdout 补一行总账.
pub fn run_validate(paths: &[PathBuf], json: bool, strict: bool) -> i32 {
    let mut worst = 0;
    let (mut passed, mut failed, mut unreadable) = (0usize, 0usize, 0usize);
    let mut payloads = Vec::with_capacity(paths.len());
    for raw_path in paths {
        // `validate "~/x.json"`:带引号的 `~` shell 不会展开,这里补上.
        let path = crate::schema::expand_tilde(raw_path);
        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(e) => {
                // `validate <目录>` 是常见手滑,而 OS 只给一句英文 "Is a directory";
                // 与 `cli::query::load_schema` 对目录的判据同一句话.
                let why = if path.is_dir() {
                    "是目录,不是文件".to_string()
                } else {
                    e.to_string()
                };
                // 读不到也吐一份合法 JSON:调用方只看 stdout 的话,空输出比错误信息更难查.
                if json {
                    payloads.push(serde_json::json!({
                        "path": path.display().to_string(),
                        "ok": false,
                        "errors": [format!("无法读取:{why}")],
                        "warnings": [],
                    }));
                } else {
                    write_stderr(&format!("无法读取 {}:{why}\n", path.display()));
                }
                worst = 2;
                unreadable += 1;
                continue;
            }
        };
        // schema 还是 manifest 由**内容**决定,与启动时的判据同源.
        //
        // 语言**写死中文**:`validate` 是命令行输出,与界面语言无关(界面那侧走
        // `lint_file` 的另一个调用点,传的是当前语言).脚本用户读的是 `--json`,
        // 那份输出本就无语言问题.
        let report = lint_file(&raw, &path, Lang::Zh);
        let ok = report.errors.is_empty() && (report.warnings.is_empty() || !strict);
        if ok {
            passed += 1;
        } else {
            failed += 1;
        }
        if !ok && worst < 1 {
            worst = 1;
        }
        if json {
            payloads.push(validate_payload(&path, &report, strict));
        } else {
            // 诊断攒成一段一次写:既少几次系统调用,也避免半路 EPIPE 把后面的行吞掉.
            let mut diag = String::new();
            for w in &report.warnings {
                diag.push_str(&format!("warning: {w}\n"));
            }
            if ok {
                write_stdout(&format!("OK  {}\n", path.display()));
            } else if report.errors.is_empty() {
                // --strict 才可能走到这里:没有 error,但警告按失败算.
                diag.push_str(&format!(
                    "{} 校验失败:{} 项警告(--strict)\n",
                    path.display(),
                    report.warnings.len()
                ));
            } else {
                for e in &report.errors {
                    diag.push_str(&format!("error: {e}\n"));
                }
                diag.push_str(&format!(
                    "{} 校验失败:{} 项错误\n",
                    path.display(),
                    report.errors.len()
                ));
            }
            if !diag.is_empty() {
                write_stderr(&diag);
            }
        }
    }
    if json {
        // 单文件保持对象形状,避免打断已有脚本;多文件才是数组.
        if payloads.len() == 1 {
            write_stdout(&format!("{}\n", payloads[0]));
        } else {
            write_stdout(&format!("{}\n", serde_json::Value::Array(payloads)));
        }
    } else if paths.len() > 1 {
        // 一次校验十来个文件时,零散的行读到最后不知道整体过了没有 —— 给一行收尾.
        let mut parts = vec![format!("{passed} 通过")];
        if failed > 0 {
            parts.push(format!("{failed} 失败"));
        }
        if unreadable > 0 {
            parts.push(format!("{unreadable} 读不到"));
        }
        write_stdout(&format!(
            "共 {} 个文件:{}\n",
            paths.len(),
            parts.join(" / ")
        ));
    }
    worst
}

/// 见 [`lint_schema`]:`(该字段是否被写了, 字段名, 该字段生效的 type)`.
/// 所有者可以是多个:比如 `path_kind` 既服务于单值 `path`,也服务于 `string_list` 的每一行.
type TypeGatedField = (fn(&ConfigItem) -> bool, &'static str, &'static [ConfigType]);

const TYPE_GATED_FIELDS: &[TypeGatedField] = &[
    (|i| i.alpha.is_some(), "alpha", &[ConfigType::Color]),
    (|i| i.secret.is_some(), "secret", &[ConfigType::String]),
    (
        |i| i.monospace.is_some(),
        "monospace",
        &[ConfigType::String, ConfigType::StringList],
    ),
    (
        |i| i.path_kind.is_some(),
        "path_kind",
        &[ConfigType::Path, ConfigType::StringList],
    ),
    (
        |i| i.path_filter.is_some(),
        "path_filter",
        &[ConfigType::Path, ConfigType::StringList],
    ),
    // option_values 需要把 label 映射成任意 scalar,而 multi_enum 落盘的是数组,
    // 读回时还得反查 —— 不支持,写在 multi_enum 上会被这条拦下来.
    (
        |i| i.option_values.is_some(),
        "option_values",
        &[ConfigType::StringEnum],
    ),
    // options 是候选表,由三条渲染路径消费:string_enum 的 segmented / 下拉、
    // multi_enum 的勾选组、combo 的建议列表(自由文本,不强制).
    // 写在别的 type 上没有任何代码会读它 —— 作者以为「给 boolean 配个是/否」,
    // 实际渲染的还是勾选框.
    (
        |i| i.options.is_some(),
        "options",
        &[
            ConfigType::StringEnum,
            ConfigType::MultiEnum,
            ConfigType::Combo,
        ],
    ),
    // `format` / `number_widget` 只被 `render_number` / `render_integer` 读
    // (ui.rs 各两处,再无别处引用,见 `ConfigItem::format_kind` 的消费点).
    // 写在 string 上,作者以为能按 hex / bytes 显示,实际还是原样数字.
    (
        |i| i.format.is_some(),
        "format",
        &[ConfigType::Number, ConfigType::Integer],
    ),
    (
        |i| i.number_widget.is_some(),
        "number_widget",
        &[ConfigType::Number, ConfigType::Integer],
    ),
    // `bool_widget` 只被 `render_bool` 读.写在 string 上不报的话,作者会以为
    // 拿到了一个开关,实际还是输入框.
    (
        |i| i.bool_widget.is_some(),
        "bool_widget",
        &[ConfigType::Boolean],
    ),
    // `choices_style` 只被 `render_enum`(string_enum)与 `render_multi_enum` 读.
    // 写在 number 上不报的话,作者会以为 `"radio"` 生效了,而拿到的是数字框.
    (
        |i| i.choices_style.is_some(),
        "choices_style",
        &[ConfigType::StringEnum, ConfigType::MultiEnum],
    ),
    // `min` / `max` / `step` 只被 `render_number` / `render_integer` 读(以及它们调用的
    // slider / stepper helper).写在 `string` 上作者以为限了长度,实际输入框一个字符
    // 都不拦 —— 实测 `validate` 对 `{"type":"string","min":1,"max":9}` 一个字不说.
    (
        |i| i.range_min().is_some(),
        "min",
        &[ConfigType::Number, ConfigType::Integer],
    ),
    (
        |i| i.range_max().is_some(),
        "max",
        &[ConfigType::Number, ConfigType::Integer],
    ),
    (
        |i| i.range_step().is_some(),
        "step",
        &[ConfigType::Number, ConfigType::Integer],
    ),
    // `multiline_rows` 只在 `render_string` 的**多行分支**里被读
    // (`effective_multiline_rows` 的全部消费点就这一处).写在 boolean 上等于没写.
    (
        |i| i.multiline_rows.is_some(),
        "multiline_rows",
        &[ConfigType::String],
    ),
    // `text_width` 有六个消费点:string / color(hex 输入框)/ path / string_list(每行)
    // / combo / key_value(键那一列).其余类型没有"输入框宽度"这个概念 —— 写在
    // boolean 或 date 上不报的话,作者会以为宽度生效了.
    (
        |i| i.text_width.is_some(),
        "text_width",
        &[
            ConfigType::String,
            ConfigType::Color,
            ConfigType::Path,
            ConfigType::StringList,
            ConfigType::Combo,
            ConfigType::KeyValue,
        ],
    ),
    // `placeholder` 同理,五个消费点:string / path / string_list / combo / key_value,
    // 都是"把 hint_text 传给某个输入框".数字框、勾选框、日期按钮都没有 hint 这个概念.
    (
        |i| i.placeholder.is_some(),
        "placeholder",
        &[
            ConfigType::String,
            ConfigType::Path,
            ConfigType::StringList,
            ConfigType::Combo,
            ConfigType::KeyValue,
        ],
    ),
];

/// `TYPE_GATED_FIELDS` 里那些字段的名字.
///
/// 给守卫测试用:`tests/cli_test.rs` 要求每个 `ConfigItem` 键要么在这张表里、要么在
/// 测试自己那张「对**所有**类型都生效」的清单里 —— 新加字段时必须做个决定.
/// 名字从表里现取,不另抄一份.
pub fn type_gated_field_names() -> Vec<&'static str> {
    TYPE_GATED_FIELDS.iter().map(|(_, name, _)| *name).collect()
}

/// [`ConfigType`] 在 schema 里写的字面量(与 `#[serde(rename_all = "snake_case")]` 一致).
pub(crate) fn type_name(ty: ConfigType) -> &'static str {
    match ty {
        ConfigType::Boolean => "boolean",
        ConfigType::StringEnum => "string_enum",
        ConfigType::Number => "number",
        ConfigType::Integer => "integer",
        ConfigType::String => "string",
        ConfigType::Color => "color",
        ConfigType::Path => "path",
        ConfigType::MultiEnum => "multi_enum",
        ConfigType::StringList => "string_list",
        ConfigType::KeyValue => "key_value",
        ConfigType::Combo => "combo",
        ConfigType::Date => "date",
    }
}

#[cfg(test)]
mod write_helpers_tests {
    use super::ignore_broken_pipe;

    /// 只放行 EPIPE(读端提前关闭是正常用法);满盘之类的写失败不能被当成成功.
    #[test]
    fn only_broken_pipe_is_ignored() {
        ignore_broken_pipe(Ok(()));
        ignore_broken_pipe(Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe)));
        let panicked = std::panic::catch_unwind(|| {
            ignore_broken_pipe(Err(std::io::Error::other("disk full")))
        });
        assert!(panicked.is_err(), "非 EPIPE 的写失败要报错,不能静默退出 0");
    }
}

#[cfg(test)]
mod startup_path_guard_tests {
    use super::*;

    #[test]
    fn output_guard_resolves_symlink_before_dotdot() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        std::fs::create_dir_all(real.join("sub")).unwrap();
        let schema = real.join("schema.json");
        std::fs::write(
            &schema,
            r#"{"configs":[{"key":"name","label":"Name","type":"string","default":"x"}]}"#,
        )
        .unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(real.join("sub"), &link).unwrap();

        let opts = StartupOptions {
            schema: Some(schema),
            // link -> real/sub,link/.. 是 real;这个路径实际就指向 schema.
            output: Some(link.join("..").join("schema.json")),
            ..Default::default()
        };
        let err = validate_startup_paths(&opts).expect_err("symlink + .. 必须被识别为同一文件");
        assert!(err.contains("schema"), "{err}");
    }
}
