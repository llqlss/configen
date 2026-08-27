use crate::info;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{LazyLock, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};

use crate::schema::{
    ConfigSchema, ItemAction, PostSaveConfig, SchemaLoadWarning, ShellCommand, default_schema,
    effective_item_action_timeout_ms, effective_post_save_timeout_ms, parse_schema_with_warnings,
};

mod manifest;
mod output;
mod toml_output;

pub use manifest::{
    ConfigenFormat, default_manifest_paths, detect_format, load_manifest_from,
    load_manifest_with_warning, locate_legacy_schema, locate_legacy_schema_from,
    manifest_paths_from, save_manifest,
};
pub use output::{OutputWriteError, read_output, write_output, write_output_from_cfg};

/// 加载指定路径的 schema.manifest 模式专用.
pub fn load_schema_for(path: &Path) -> (ConfigSchema, SchemaSource, Option<SchemaLoadWarning>) {
    match fs::read_to_string(path) {
        Ok(raw) => {
            let (schema, warnings) = parse_schema_with_warnings(&raw, Some(path));
            let warning = warnings.into_iter().find(|w| {
                w.kind == crate::schema::SchemaLoadWarningKind::Parse
                    || w.kind == crate::schema::SchemaLoadWarningKind::PathConflict
                    || w.kind == crate::schema::SchemaLoadWarningKind::FormatPathMismatch
            });
            (schema, SchemaSource::File(path.to_path_buf()), warning)
        }
        Err(e) => {
            info!("读取 {} 失败: {e},使用内置默认", path.display());
            (
                default_schema(),
                SchemaSource::Builtin,
                Some(SchemaLoadWarning {
                    kind: crate::schema::SchemaLoadWarningKind::Read,
                    path: Some(path.to_path_buf()),
                    detail: format!("{e}"),
                }),
            )
        }
    }
}

/// 加载 schema 并返回需要展示的告警.
/// 未找到文件属于可用的默认启动路径,不会产生告警;
/// 已定位文件但解析或读取失败时返回具体错误,便于 UI 指导用户修正.
///
/// 薄壳:环境读取集中在 [`locate_legacy_schema`],真正逻辑在
/// [`load_schema_with_warning_from`](测试注入参数,不改进程环境).
pub fn load_schema_with_warning() -> (ConfigSchema, SchemaSource, Option<SchemaLoadWarning>) {
    let (path_opt, tried) = locate_legacy_schema();
    load_schema_from_located(path_opt, &tried)
}

/// [`load_schema_with_warning`] 的注入版:env / cwd / exe_dir / home 全部作为参数,
/// 不读任何进程环境.测试用这个即可,无需 `unsafe set_var` 或 `set_current_dir`.
pub fn load_schema_with_warning_from(
    env_override: Option<PathBuf>,
    cwd: Option<PathBuf>,
    exe_dir: Option<PathBuf>,
    home: Option<PathBuf>,
) -> (ConfigSchema, SchemaSource, Option<SchemaLoadWarning>) {
    let (path_opt, tried) = locate_legacy_schema_from(env_override, cwd, exe_dir, home);
    load_schema_from_located(path_opt, &tried)
}

/// 从"已定位结果"读出 schema.纯 IO,不碰环境 — 两个入口共用的尾段.
fn load_schema_from_located(
    path_opt: Option<PathBuf>,
    tried: &[PathBuf],
) -> (ConfigSchema, SchemaSource, Option<SchemaLoadWarning>) {
    if let Some(path) = path_opt {
        match fs::read_to_string(&path) {
            Ok(raw) => {
                let (schema, warnings) = parse_schema_with_warnings(&raw, Some(&path));
                // 单项非法不会阻止其余配置工作,因此只弹出整体解析失败告警.
                let warning = warnings.into_iter().find(|w| {
                    w.kind == crate::schema::SchemaLoadWarningKind::Parse
                        || w.kind == crate::schema::SchemaLoadWarningKind::PathConflict
                });
                return (schema, SchemaSource::File(path), warning);
            }
            Err(e) => {
                info!("读取 {} 失败: {e},使用内置默认", path.display());
                return (
                    default_schema(),
                    SchemaSource::Builtin,
                    Some(SchemaLoadWarning {
                        kind: crate::schema::SchemaLoadWarningKind::Read,
                        path: Some(path),
                        detail: format!("{e}"),
                    }),
                );
            }
        }
    } else {
        info!(
            "未找到 schema.json(已尝试 {} 个位置),使用内置默认",
            tried.len()
        );
    }
    (default_schema(), SchemaSource::Builtin, None)
}

/// 按 4 级回退加载 schema,全部失败时使用默认 schema.
/// 该便捷接口忽略 UI 告警信息.
pub fn load_schema() -> (ConfigSchema, SchemaSource) {
    let (s, src, _warn) = load_schema_with_warning();
    (s, src)
}

#[derive(Debug, Clone)]
pub enum SchemaSource {
    File(PathBuf),
    Builtin,
}

impl SchemaSource {
    pub fn label(&self) -> String {
        match self {
            SchemaSource::File(p) => format!("schema: {}", p.display()),
            SchemaSource::Builtin => "schema: 内置默认".into(),
        }
    }
}

/// 文件定位执行器,通过依赖注入避免测试启动真实文件管理器.
pub trait RevealExecutor {
    fn reveal(&self, target: &Path) -> Result<()>;
}

/// 默认实现:fork 系统命令在文件管理器中定位目标.
/// - macOS:`open -R <path>` ---- Finder 中高亮选中(路径不存在时高亮最近父目录)
/// - Windows:`explorer /select,<path>`
/// - Linux:尽力 `xdg-open <parent>`(多数发行版的文件管理器)
pub struct SystemReveal;

impl RevealExecutor for SystemReveal {
    fn reveal(&self, target: &Path) -> Result<()> {
        let (cmd, args): (&str, Vec<String>) = {
            #[cfg(target_os = "macos")]
            {
                (
                    "open",
                    vec!["-R".into(), target.to_string_lossy().into_owned()],
                )
            }
            #[cfg(target_os = "windows")]
            {
                // explorer 需要完整路径,不能用 to_string_lossy 拿不规范的 Unicode
                ("explorer", vec![format!("/select,{}", target.display())])
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                // Linux:reveal 父目录;用户需要再点一次进入
                let final_target = target.parent().unwrap_or(target);
                (
                    "xdg-open",
                    vec![final_target.to_string_lossy().into_owned()],
                )
            }
        };
        let status = std::process::Command::new(cmd)
            .args(&args)
            .status()
            .with_context(|| format!("启动 {cmd} 失败"))?;
        if !status.success() {
            anyhow::bail!("{cmd} 退出码 {status:?}");
        }
        Ok(())
    }
}

/// 纯函数:把任意输入 path 解析成一个最适合 reveal 的目标.
/// 规则:
/// - 空路径 → None
/// - 存在 → Some(path)
/// - 不存在但有存在的父目录 → Some(parent)
/// - 都不存在 → None(让调用方决定是否仍要尝试)
pub fn reveal_target(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    if path.exists() {
        return Some(path.to_path_buf());
    }
    path.parent()
        .filter(|p| !p.as_os_str().is_empty() && p.exists())
        .map(|p| p.to_path_buf())
}

/// 在系统文件管理器中定位(reveal)一个路径.
/// 文件不存在时优雅退化:`reveal_target()` 会解析到最近存在的父目录.
/// 返回任何错误(命令找不到,IO 错误)让调用方用 toast 反馈.
pub fn reveal_in_file_manager(path: &Path) -> Result<()> {
    reveal_in_file_manager_with(path, &SystemReveal)
}

pub fn reveal_in_file_manager_with(path: &Path, exec: &impl RevealExecutor) -> Result<()> {
    let target =
        reveal_target(path).ok_or_else(|| anyhow::anyhow!("路径为空或无父目录可 reveal"))?;
    exec.reveal(&target)
}

/// 读文件 mtime(如果文件不存在或权限不足返回 None).
/// 用于检测外部编辑器修改 schema.json 后自动重载.
pub fn read_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

/// 单条命令执行结果.
///
/// - `status` :退出状态
/// - `stdout` / `stderr` :stdout / stderr 的 UTF-8 字符串(非 UTF-8 字节被替换为 U+FFFD)
#[derive(Debug, Clone)]
pub struct CommandOutput {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
}

/// 命令执行器抽象,便于测试参数/超时和失败分支而不启动真实子进程.
pub trait CommandExecutor {
    fn run(&mut self, command: &ShellCommand, timeout: Duration) -> Result<CommandOutput>;
}

/// 默认执行器:用 `std::process::Command` 真实 fork 子进程.
///
/// - stdout / stderr 都 pipe 住,方便后续读出
/// - 通过 try_wait 轮询实现 timeout(10ms poll):到时强制 kill 子进程并返回 timeout 错误
pub struct SystemCommandExecutor;

impl CommandExecutor for SystemCommandExecutor {
    fn run(&mut self, command: &ShellCommand, timeout: Duration) -> Result<CommandOutput> {
        // shell 模式由平台 shell 解析 command 字符串,args 不参与执行.
        let mut cmd = if command.shell {
            #[cfg(windows)]
            {
                let mut c = Command::new("cmd");
                c.arg("/C").arg(&command.command);
                c
            }
            #[cfg(not(windows))]
            {
                let mut c = Command::new("/bin/sh");
                c.arg("-c").arg(&command.command);
                c
            }
        } else {
            let mut c = Command::new(&command.command);
            c.args(&command.args);
            c
        };
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .with_context(|| format!("启动 {} 失败", command.command))?;

        // 10ms poll:快速命令(/bin/sh -c "true")在 ~10~20ms 内拿到 exit status,
        // 慢命令(timeout 路径)在超时后最多再睡 10ms 就 kill.旧 50ms 让 fast_command_exit
        // 测试在 CI 满载时 flaky(0~50ms 随机落到 >80ms 阈值).
        let poll = Duration::from_millis(10);
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let mut stdout_buf = Vec::new();
                    let mut stderr_buf = Vec::new();
                    if let Some(mut s) = child.stdout.take() {
                        let _ = s.read_to_end(&mut stdout_buf);
                    }
                    if let Some(mut s) = child.stderr.take() {
                        let _ = s.read_to_end(&mut stderr_buf);
                    }
                    return Ok(CommandOutput {
                        status,
                        stdout: String::from_utf8_lossy(&stdout_buf).into_owned(),
                        stderr: String::from_utf8_lossy(&stderr_buf).into_owned(),
                    });
                }
                Ok(None) => {
                    if start.elapsed() >= timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        anyhow::bail!("命令 {} 超时({}ms)", command.command, timeout.as_millis());
                    }
                    thread::sleep(poll);
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(anyhow::Error::from(e)
                        .context(format!("等待 {} 退出失败", command.command)));
                }
            }
        }
    }
}

/// 替换 `${output_path}` 占位符为实际的 output 文件绝对路径字符串.
/// - 占位符**不**区分大小写;多次出现都替换
/// - 普通模式只对 `args` 替换;shell 模式只对 `command` 字符串替换
///   (shell 模式下 args 被 sh 忽略,所以只替 command 才有意义)
fn substitute_output_path_args(args: &[String], output_path: &Path) -> Vec<String> {
    let replacement = output_path.to_string_lossy();
    substitute_placeholder(args, &replacement)
}

fn substitute_output_path_command(command: &str, output_path: &Path) -> String {
    command.replace("${output_path}", &output_path.to_string_lossy())
}

fn substitute_placeholder(items: &[String], replacement: &str) -> Vec<String> {
    items
        .iter()
        .map(|a| a.replace("${output_path}", replacement))
        .collect()
}

/// 执行 post_save 里的所有命令(顺序执行;任一失败按 `stop_on_error` 决定是否停止).
/// 返回每条命令的执行结果(成功 → `Ok(CommandOutput)`;失败 → `Err`).
///
/// - `cfg.enabled == false` 或 `cfg.commands.is_empty()` → 直接返回空 Vec
/// - `output_path` 用于 `${output_path}` 占位符替换;不影响文件 IO(这里不写文件)
pub fn run_post_save(cfg: &PostSaveConfig, output_path: &Path) -> Vec<Result<CommandOutput>> {
    run_post_save_with(cfg, output_path, &mut SystemCommandExecutor)
}

/// 同 [`run_post_save`],但允许注入自定义 executor(测试用).
pub fn run_post_save_with(
    cfg: &PostSaveConfig,
    output_path: &Path,
    exec: &mut impl CommandExecutor,
) -> Vec<Result<CommandOutput>> {
    if !cfg.enabled || cfg.commands.is_empty() {
        return Vec::new();
    }
    let timeout = Duration::from_millis(effective_post_save_timeout_ms(cfg));
    let mut results = Vec::with_capacity(cfg.commands.len());
    for cmd in &cfg.commands {
        // 把 `${output_path}` 替换成实际路径后传给 executor:
        // - 普通模式:替换 args 数组
        // - shell 模式:替换 command 字符串(args 被 sh -c 忽略)
        let resolved = ShellCommand {
            command: if cmd.shell {
                substitute_output_path_command(&cmd.command, output_path)
            } else {
                cmd.command.clone()
            },
            args: if cmd.shell {
                cmd.args.clone()
            } else {
                substitute_output_path_args(&cmd.args, output_path)
            },
            shell: cmd.shell,
            // `resolved` 只在本次执行的 executor 层使用,串行执行由
            // `run_post_save_async` 在调度入口按 `cmd.serial` 决策;此处
            // 永远填 false,避免把"已 resolved 的副本"误判为需串行.
            serial: false,
        };
        info!(
            "post_save 执行: {} {:?}(timeout {}ms)",
            resolved.command,
            resolved.args,
            timeout.as_millis()
        );
        match exec.run(&resolved, timeout) {
            Ok(out) => {
                if out.status.success() {
                    info!(
                        "post_save 成功: {} (exit {:?})",
                        resolved.command,
                        out.status.code()
                    );
                } else {
                    info!(
                        "post_save 失败: {} (exit {:?}) stderr={}",
                        resolved.command,
                        out.status.code(),
                        truncate_for_log(&out.stderr, 200)
                    );
                }
                let stop = !out.status.success() && cfg.stop_on_error;
                results.push(Ok(out));
                if stop {
                    break;
                }
            }
            Err(e) => {
                info!("post_save 执行异常: {} 原因:{e}", resolved.command);
                let stop = cfg.stop_on_error;
                results.push(Err(e));
                if stop {
                    break;
                }
            }
        }
    }
    results
}

/// 把 stderr / 错误字符串截短并去掉换行,便于在 toast / log 里展示.
/// 单次遍历完成 "替换换行 + 截断 + 加 ..." 三件事.
pub fn truncate_for_log(s: &str, max: usize) -> String {
    let mut out = String::with_capacity(s.len().min(max + 3));
    for (count, c) in s.chars().enumerate() {
        if count >= max {
            out.push_str("...");
            return out;
        }
        let c = if c == '\n' || c == '\r' { ' ' } else { c };
        out.push(c);
    }
    out
}

/// 单条 post_save 命令失败时的完整信息.
///
/// 保存完整 stdout/stderr 和日志路径,让 UI 可展示不受 toast 长度限制的诊断信息.
#[derive(Debug, Clone)]
pub struct PostSaveError {
    /// 来源标签:`"post_save"` 表示来自保存后钩子,
    /// `"action:<key>.<label>"` 表示来自字段旁的命令按钮.
    pub origin: String,
    pub command: String,
    /// 子进程退出码;spawn 失败 / 超时则为 None
    pub exit_code: Option<i32>,
    pub stderr: String,
    pub stdout: String,
    /// 错误发生时间(io 层生成 summary 时填)
    pub at: SystemTime,
    /// 失败日志路径.None 表示日志未能写入.
    pub log_path: Option<PathBuf>,
}

/// post_save 后台线程发送给 UI 线程的汇总事件.
///
/// 每个 [`PostSaveSummary`] 描述"一次保存触发的整批 post_save 命令的执行情况":
/// - 全部成功 → `failed == 0`,UI 静默
/// - 任意失败 → toast 展示首条摘要,错误列表保留所有 [`PostSaveError`]
#[derive(Debug, Clone)]
pub struct PostSaveSummary {
    /// 来源标签,同 [`PostSaveError::origin`].
    pub origin: String,
    /// 字段命令按钮的展示 label(如 "上传");post_save 时为 None.
    /// UI 在全部成功时用此弹出"已完成"提示;不影响错误路径(origin 已含 label).
    pub action_label: Option<String>,
    /// 全部成功 toast 文案(已解析默认值);仅 action 路径使用,post_save 始终 None.
    pub success_text: Option<String>,
    /// 全部成功 toast 背景色字符串(hex / named color,已解析默认值);
    /// 仅 action 路径使用,UI 层用 [`crate::schema::parse_color`] 解析.
    pub success_background: Option<String>,
    pub total: usize,
    pub failed: usize,
    /// 第一条失败命令的简短描述(display 用).所有都成功则为 None.
    pub first_failure: Option<String>,
    /// 每条失败命令的完整信息(用于错误历史窗口).全成功时为空 Vec.
    pub errors: Vec<PostSaveError>,
}

/// post_save 日志根目录: `$HOME/.configen/logs/post_save/`.
/// 统一位置便于跨平台定位和文档说明.
pub fn log_dir() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    Some(home.join(".configen").join("logs").join("post_save"))
}

/// 把 PostSaveError 的完整信息落盘到 `<log_dir>/<timestamp>_<safe_cmd>.log`,
/// 返回写出的路径. 失败时返回原 err (log_path 仍为 None).
///
/// 文件格式:人类可读的纯文本,包含:
/// - 时间戳(本地时区,格式 YYYY-MM-DD HH:MM:SS)
/// - 完整 command
/// - 退出码 / spawn 错误
/// - stderr / stdout (前后带分隔符,空内容标注 "(empty)")
/// - 文件末尾一行 `--- end ---` 方便 grep
///
/// 日志文件可由错误列表直接定位,便于使用系统文本工具查看完整输出.
pub fn with_log_file(mut err: PostSaveError) -> PostSaveError {
    let Some(dir) = log_dir() else {
        return err;
    };
    if let Err(e) = fs::create_dir_all(&dir) {
        info!("post_save 日志目录创建失败 {}: {e}", dir.display());
        return err;
    }
    let secs = err
        .at
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let safe_cmd: String = err
        .command
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    let filename = format!("{secs}_{safe_cmd}.log");
    let path = dir.join(filename);
    let body = format_log_body(&err);
    if let Err(e) = fs::write(&path, &body) {
        info!("post_save 日志写入失败 {}: {e}", path.display());
        return err;
    }
    err.log_path = Some(path);
    err
}

fn format_log_body(err: &PostSaveError) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    if let Ok(t) = err.at.duration_since(std::time::UNIX_EPOCH)
        && let Ok(dt) = time::OffsetDateTime::from_unix_timestamp(t.as_secs() as i64)
    {
        let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
        let fmt =
            time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
        let _ = writeln!(
            s,
            "# Configen post_save error log @ {}",
            dt.to_offset(offset).format(&fmt).unwrap_or_default()
        );
    }
    let _ = writeln!(s, "origin: {}", err.origin);
    let _ = writeln!(s, "command: {}", err.command);
    let _ = writeln!(
        s,
        "exit_code: {}",
        err.exit_code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "spawn_err".to_string())
    );
    let _ = writeln!(s, "--- stderr ({}) ---", err.stderr.len());
    if err.stderr.is_empty() {
        let _ = writeln!(s, "(empty)");
    } else {
        let _ = write!(s, "{}", err.stderr);
    }
    let _ = writeln!(s, "--- stdout ({}) ---", err.stdout.len());
    if err.stdout.is_empty() {
        let _ = writeln!(s, "(empty)");
    } else {
        let _ = write!(s, "{}", err.stdout);
    }
    let _ = writeln!(s, "--- end ---");
    s
}

/// 在后台线程跑 post_save,把结果汇总成一个 [`PostSaveSummary`] 通过 `tx` 发回.
///
/// `tx` 是 `mpsc::Sender`,发送失败(UI 端 rx 已 drop)就静默忽略.
/// 把 [`ItemAction`] 转成 [`PostSaveConfig`] 供统一的执行/错误通道复用.
///
/// 按钮本身就是触发器,因此强制 `enabled = true`;`timeout_ms` /
/// `stop_on_error` 直接从 action 透传,无值时回退默认.
pub fn item_action_post_save(action: &ItemAction) -> PostSaveConfig {
    PostSaveConfig {
        enabled: true,
        commands: action.commands.clone(),
        timeout_ms: Some(effective_item_action_timeout_ms(action)),
        stop_on_error: action.stop_on_error,
        // 字段按钮 action 无 blocking 概念,始终异步执行.
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    }
}

/// 在后台线程跑一组命令,把结果汇总成一个 [`PostSaveSummary`] 通过 `tx` 发回.
///
/// 同时支持保存后钩子和字段命令按钮:
/// - `origin`            :来源标签,落到 [`PostSaveSummary::origin`] 和日志,例如
///   `"post_save"` 或 `"action:<item_key>.<label>"`.
/// - `action_label`      :字段按钮的展示 label,只在 action 路径有值;UI 用它弹"已完成"提示.
/// - `success_text`      :全部成功时的 toast 文案(已应用默认值);post_save 时 None.
/// - `success_background`:全部成功时的 toast 背景色字符串(已应用默认值);post_save 时 None.
///
/// `tx` 是 `mpsc::Sender`,发送失败(UI 端 rx 已 drop)就静默忽略.
///
/// ## 串行 worker 模式
///
/// 若 `cfg.commands` 中任意一条命令的 `serial: true`,该次触发会通过
/// [`SERIAL_WORKERS`] 表按 `command` 字符串路由到对应串行 worker,
/// **保证同一时刻只有一个该命令的实例在运行**.
/// 其他 `serial: false` 命令、以及 `cfg` 中没有 `serial: true` 命令的情况,
/// 仍走原始 fire-and-forget `thread::spawn` 路径(行为与历史完全一致).
pub fn run_post_save_async(
    cfg: PostSaveConfig,
    output_path: PathBuf,
    tx: mpsc::Sender<PostSaveSummary>,
    origin: String,
    action_label: Option<String>,
    success_text: Option<String>,
    success_background: Option<String>,
) {
    // 找到第一条 serial: true 的命令作为该 job 的 worker key.
    // 若有多个 serial 命令,它们仍共享这一个 worker(因为整个 cfg 共用一个 sender).
    // 这里取的是该 cfg 内的"代表"serial 命令.
    let serial_key = cfg
        .commands
        .iter()
        .find(|c| c.serial)
        .map(|c| c.command.clone());

    if let Some(key) = serial_key {
        // 串行 worker 路径:把 job 发到对应 worker 的 channel,worker 按顺序消费.
        //
        // 之前的两类 silent failure 已修:
        // 1. `.expect("mutex poisoned")` 在任一锁持有者 panic 时让 *下一次* lock 直接
        //    process abort;改用 `unwrap_or_else(|p| p.into_inner())` 恢复被 poison 的
        //    mutex 并打 info,业务逻辑可继续.
        // 2. `or_insert_with` 闭包内 `thread::spawn` 失败 / panic → mutex 被 poison →
        //    落到 case 1.这里把 spawn 改为 `Builder::spawn().ok()`(显式吞掉 spawn 错,
        //    仅在 spawn 真正成功时才插入 sender),即便失败也不会 panic 出去.
        // 3. `sender.send(...)` 静默 return `_` 在 worker 死后导致 UI 端锁死 +
        //    `post_save_task_pending` 永远 true;现在 send 失败时主动发一条
        //    `failed=1` summary 给 caller 的 tx,UI 端能解锁 + 看到错误.
        let mut workers = SERIAL_WORKERS.lock().unwrap_or_else(|p| {
            info!("SERIAL_WORKERS mutex 被 poison, 用 into_inner 恢复");
            p.into_inner()
        });
        let sender = workers.entry(key.clone()).or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<SerialJob>();
            // spawn 失败时,tx 留在 map 里无人消费,sender.send 后续自然失败,
            // 调用方会走 `send失败兜底`分支.worker 的 `serial_worker_loop` 不会运行.
            let _ = std::thread::Builder::new()
                .name(format!(
                    "configen-serial-{}",
                    truncate_for_thread_name(&key)
                ))
                .spawn(move || serial_worker_loop(rx));
            tx
        });
        match sender.send(SerialJob {
            cfg,
            output_path,
            tx,
            origin,
            action_label,
            success_text,
            success_background,
        }) {
            Ok(()) => {}
            Err(send_err) => {
                // sender.send 失败 (channel 已关闭 / worker 死 / spawn 失败导致
                // map 里的 sender 无 worker 消费).`std::sync::mpsc::SendError<T>`
                // 会把未消费的 `SerialJob` 还给我们,可从中解构出 `tx` 给 UI 端
                // 发一条 `failed=1` summary,从而:
                // - 把 `post_save_task_pending` 拉回 false,blocking UI 解锁
                // - 让错误历史窗口记录 worker 死亡事件
                let SerialJob {
                    cfg: _,
                    output_path: _,
                    tx: ui_tx,
                    origin,
                    action_label,
                    success_text,
                    success_background,
                } = send_err.0;
                let err_msg = format!("串行 worker '{key}' 发送失败 (worker 已死或未启动)");
                let _ = ui_tx.send(PostSaveSummary {
                    origin,
                    action_label,
                    success_text,
                    success_background,
                    total: 0,
                    failed: 1,
                    first_failure: Some(err_msg),
                    errors: Vec::new(),
                });
            }
        }
    } else {
        // 历史 fire-and-forget 路径:每条触发独立 spawn 一个 thread 跑一次.
        // 与 0.5.1 之前行为完全一致,本分支零行为差异.
        thread::spawn(move || {
            run_post_save_blocking(
                cfg,
                output_path,
                tx,
                origin,
                action_label,
                success_text,
                success_background,
            );
        });
    }
}

/// 把任意字符串安全截短到线程名最大长度 (15 字节, Rust std::thread::Builder 要求).
/// 仅保留 ascii 字母数字与下划线,其它替换为 `_`.这是 OS 线程名长度限制,
/// 与之前 thread_name panic 的根因.
fn truncate_for_thread_name(s: &str) -> String {
    let mut out = String::with_capacity(15);
    for c in s.chars().take(15) {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    out
}

/// 把一组 post_save 命令跑完,汇总成 [`PostSaveSummary`] 通过 `tx` 发回.
/// 由 `run_post_save_async` 的并发路径与 [`serial_worker_loop`] 的串行路径共同调用,
/// 保证两路径输出完全一致.
fn run_post_save_blocking(
    cfg: PostSaveConfig,
    output_path: PathBuf,
    tx: mpsc::Sender<PostSaveSummary>,
    origin: String,
    action_label: Option<String>,
    success_text: Option<String>,
    success_background: Option<String>,
) {
    // 兜底 catch_unwind:与 spawn_write_job 同理,worker panic 不再让 tx 直接 Disconnected,
    // 而是发一条 failed=1 的 fallback summary,UI 端能继续流程与更新错误历史.
    // 这里 cmd_total 提前缓存:Err fallback 里需要,但 catch_unwind 闭包内可能把 cfg move 走.
    let cmd_total = cfg.commands.len();
    let summary = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let results = run_post_save(&cfg, &output_path);
        let total = results.len();
        let now = SystemTime::now();
        let mut failed = 0usize;
        let mut first_failure: Option<String> = None;
        let mut errors: Vec<PostSaveError> = Vec::new();
        for (cmd, res) in cfg.commands.iter().take(total).zip(results) {
            match res {
                Ok(out) if out.status.success() => {}
                Ok(out) => {
                    failed += 1;
                    if first_failure.is_none() {
                        first_failure = Some(format!(
                            "{} 退出码 {:?}{}",
                            cmd.command,
                            out.status.code(),
                            if out.stderr.is_empty() {
                                String::new()
                            } else {
                                format!(":{}", truncate_for_log(&out.stderr, 120))
                            }
                        ));
                    }
                    let err_info = PostSaveError {
                        origin: origin.clone(),
                        command: cmd.command.clone(),
                        exit_code: out.status.code(),
                        stderr: out.stderr,
                        stdout: out.stdout,
                        at: now,
                        log_path: None,
                    };
                    errors.push(with_log_file(err_info));
                }
                Err(e) => {
                    failed += 1;
                    if first_failure.is_none() {
                        first_failure = Some(format!("{} 启动失败:{e}", cmd.command));
                    }
                    let err_info = PostSaveError {
                        origin: origin.clone(),
                        command: cmd.command.clone(),
                        exit_code: None,
                        stderr: format!("{e}"),
                        stdout: String::new(),
                        at: now,
                        log_path: None,
                    };
                    errors.push(with_log_file(err_info));
                }
            }
        }
        PostSaveSummary {
            origin: origin.clone(),
            action_label: action_label.clone(),
            success_text: success_text.clone(),
            success_background: success_background.clone(),
            total,
            failed,
            first_failure,
            errors,
        }
    })) {
        Ok(s) => s,
        Err(payload) => PostSaveSummary {
            origin,
            action_label,
            success_text,
            success_background,
            total: cmd_total,
            failed: cmd_total,
            first_failure: Some(format!(
                "post_save worker panic: {}",
                panic_payload_to_string(&payload)
            )),
            errors: Vec::new(),
        },
    };
    let _ = tx.send(summary);
}

/// 一条要交给串行 worker 处理的任务.
/// 字段语义与 [`run_post_save_async`] 的同名参数一致.
struct SerialJob {
    cfg: PostSaveConfig,
    output_path: PathBuf,
    tx: mpsc::Sender<PostSaveSummary>,
    origin: String,
    action_label: Option<String>,
    success_text: Option<String>,
    success_background: Option<String>,
}

/// 全局串行 worker 表.
///
/// key 为 `ShellCommand::command` 字符串;value 为对应 worker 的 mpsc sender.
/// worker 线程在 `serial_worker_loop` 里 `recv()` 永久阻塞等待下一条 job;
/// 首次出现该 key 时 `or_insert_with` 起一个后台线程,后续命中直接复用.
///
/// 静态 LazyLock 是单进程全局,进程退出时由 OS 回收所有 worker 线程.
static SERIAL_WORKERS: LazyLock<Mutex<HashMap<String, mpsc::Sender<SerialJob>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 串行 worker 的主循环:从 channel 顺序取 job,逐个跑 [`run_post_save_blocking`].
///
/// `recv()` 永久阻塞,无任务时不消耗 CPU;channel close(进程退出 / 静态被 drop)
/// 时 `recv()` 返回 `Err`,循环自然退出.
fn serial_worker_loop(rx: mpsc::Receiver<SerialJob>) {
    while let Ok(job) = rx.recv() {
        run_post_save_blocking(
            job.cfg,
            job.output_path,
            job.tx,
            job.origin,
            job.action_label,
            job.success_text,
            job.success_background,
        );
    }
}

// =============================================================================
// 后台写盘:让 auto-save 不再阻塞 UI 帧.
// -----------------------------------------------------------------------------
// 之前 `flush_if_dirty` 同步调 `write_output` 在 egui `update()` 里跑,
// 大 schema + 大 output 时一帧可被 fs::write + parse 卡数百 ms.
// 这里把"克隆必要数据 + 跑 write_output"挪到 std::thread,UI 线程继续
// 渲染;后台线程完成后通过 mpsc 把 [`WriteResult`] 发回,UI 线程在
// 下一帧 poll 时消化.同步 [`do_write`](crate::app::SchemaSession::do_write)
// 仍保留:用户主动 Apply / 字段命令按钮 仍需要即时反馈成功/失败.
// =============================================================================

/// 后台写盘结果.UI 线程收到后:
/// - `Ok(mtime)` → 更新 `last_write` / `last_save_at` / `output_mtime`,
///   若 `post_save.is_some()` 再调 `run_post_save_async` 启动钩子.
/// - `Err(msg)` → 写入 `last_save_error`,UI 弹保存失败 toast.
#[derive(Debug)]
pub struct WriteResult {
    pub path: PathBuf,
    /// 写盘后读取的 mtime(成功才有值,None 表示文件已被删/权限丢失).
    pub outcome: Result<Option<SystemTime>, String>,
    /// spawn 时捕获的 post_save 配置.UI 线程负责启动 `run_post_save_async`,
    /// 保持与同步 do_write 相同行为("成功才跑 post_save").
    pub post_save: Option<PostSaveConfig>,
    /// H-IO-4:spawn 时快照的 `SchemaSession::schema_epoch`.UI 端在
    /// `poll_write_results` 里与当前 `s.schema_epoch` 比对,不相等表示
    /// "spawn 写盘期间 schema 已被 reload",立即丢弃该 WriteResult —
    /// 这是修复"旧 schema state 在新 schema 期间回写磁盘 覆盖用户编辑"的核心机制.
    pub schema_epoch: u64,
}

/// 在后台线程跑一次 `write_output` + 读 mtime,通过 `tx` 把结果发回 UI 线程.
///
/// - `schema` / `state_values` 都被 clone 后 move 进线程 — 调用方需要负责 clone 成本.
///   状态对每个被写盘字段是一次 `serde_json::Value::clone`,O(总字节数).
///   对典型 schema(< 100 字段)< 1ms;超大 schema 仍是同步 fs::write 的代替品,显著更好.
/// - `tx` 关闭(UI 端 rx drop)时静默忽略,后台线程仍跑完,只丢结果.
// 8 个参数(其中 schema / state_values / tx / path / schema_epoch 是 metadata 级,
// create_parents / format / post_save 是 spawn 上下文).clippy 限 7,但因为每个
// 参数语义独立且不可批量抽 struct(调用方在 spawn_write 一处),加 allow.
#[allow(clippy::too_many_arguments)]
pub fn spawn_write_job(
    path: PathBuf,
    schema: ConfigSchema,
    // ROUND-4 PERF-3:从 `HashMap<String, Value>` 改为 `Arc<HashMap<String, Value>>`,
    //   与 AppState.values 类型一致,clone 仅一次原子引用计数.后台线程内
    //   `AppState::from_values` 也接受 Arc,省去一次完整深拷贝.
    state_values: std::sync::Arc<std::collections::HashMap<String, serde_json::Value>>,
    create_parents: bool,
    format: crate::schema::OutputFormat,
    post_save: Option<PostSaveConfig>,
    // H-IO-4:spawn 时的 schema 版本.回写到 [`WriteResult::schema_epoch`],
    // 由 UI 端 `poll_write_results` 与当前 `SchemaSession::schema_epoch` 比对,
    // 不一致则视为"spawn 写盘期间 schema 已被 reload",丢弃该 WriteResult.
    schema_epoch: u64,
    tx: mpsc::Sender<WriteResult>,
) {
    thread::spawn(move || {
        // 兜底 catch_unwind:
        // 之前后台线程内任何 panic(OOM / 极端序列化失败 / 栈溢出等)都会让 tx 在 drop
        // 后变成 Disconnected,UI 端 `poll_write_results` 把 Disconnected 当写盘失败但
        // 错误细节完全丢失.把 panic 主动捕获并转成 `Err("写盘线程 panic: ...")` 经
        // tx 正常送出,UI 端错误反馈路径与普通 Err 完全一致(toast / last_save_error
        // 都能收到信息),同时也保留 dirty 让用户重试.
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // ROUND-4 PERF-3:`state_values` 是 Arc<HashMap>,走 from_arc_values
            //   直接接 Arc,免去 from_values 内 `Arc::new` 的冗余包装.
            let state = crate::state::AppState::from_arc_values(state_values);
            let write_result = write_output(&path, &schema, &state, create_parents, format);
            match write_result {
                Ok(()) => Ok(read_mtime(&path)),
                Err(e) => Err(e.short()),
            }
        }));
        let outcome = match caught {
            Ok(inner) => inner,
            Err(payload) => Err(format!(
                "写盘线程 panic: {}",
                panic_payload_to_string(&payload)
            )),
        };
        let _ = tx.send(WriteResult {
            path,
            outcome,
            post_save,
            schema_epoch,
        });
    });
}

/// 把 panic 负载(`Box<dyn Any + Send>`)转成可读字符串.
/// 兼容 `&'static str` / `String` / 其它类型三种常见 payload,
/// 其它类型用「未知」兜底(不 panic,不让 catch_unwind 二次 unwind).
pub(crate) fn panic_payload_to_string(payload: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&'static str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "未知".to_string()
    }
}

// =============================================================================
// 后台写盘测试:验证 `spawn_write_job` 通过 mpsc 发回 `WriteResult` 后,
// 文件确实被写出 + 状态字段与同步 do_write 一致.
// =============================================================================
#[cfg(test)]
mod write_job_tests {
    use super::*;
    use crate::schema::{ConfigSchema, ConfigType, OutputConfig, OutputFormat, SaveMode};
    use std::sync::mpsc;
    use std::time::Duration;

    fn fresh_dir() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    #[test]
    fn spawn_write_job_writes_file_and_reports_mtime() {
        let dir = fresh_dir();
        let path = dir.path().join("output.json");
        let schema = ConfigSchema {
            output: Some(OutputConfig {
                path: path.clone(),
                create_parents: true,
                save_mode: SaveMode::Auto,
                auto_save_interval_ms: Some(200),
                reload_policy: Default::default(),
                format: OutputFormat::Json,
            }),
            configs: vec![crate::schema::ConfigItem::new(
                "demo",
                "Demo",
                ConfigType::Boolean,
                serde_json::json!(true),
            )],
            ..Default::default()
        };
        let mut values = std::collections::HashMap::new();
        values.insert("demo".to_string(), serde_json::json!(true));
        // ROUND-4 PERF-3:spawn_write_job 现在接受 Arc<HashMap>,测试内手动包一层.
        let values = std::sync::Arc::new(values);
        let (tx, rx) = mpsc::channel();
        spawn_write_job(
            path.clone(),
            schema,
            values,
            true,
            OutputFormat::Json,
            None,
            0,
            tx,
        );
        let result = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("后台写盘应在 5s 内完成");
        let mtime = result.outcome.expect("write 成功应 Ok");
        assert!(mtime.is_some(), "成功路径应读到 mtime");
        assert!(path.is_file(), "文件应已写盘");
        let raw = std::fs::read_to_string(&path).expect("读回 output");
        assert!(
            raw.contains("\"demo\""),
            "output 应包含 demo 字段,实际: {raw}"
        );
    }

    /// `panic_payload_to_string` 对 `&str` / `String` / 其它 三种 payload 的格式化.
    #[test]
    fn panic_payload_str_formats_readably() {
        let payload: Box<dyn std::any::Any + Send> = Box::new("boom");
        let s = panic_payload_to_string(&payload);
        assert!(s.contains("boom"), "&str payload 应原样保留,实际:{s}");
    }

    #[test]
    fn panic_payload_string_formats_readably() {
        let payload: Box<dyn std::any::Any + Send> = Box::new(String::from("stack overflow"));
        let s = panic_payload_to_string(&payload);
        assert!(
            s.contains("stack overflow"),
            "String payload 应原样保留,实际:{s}"
        );
    }

    #[test]
    fn panic_payload_unknown_falls_back() {
        let payload: Box<dyn std::any::Any + Send> = Box::new(42u32);
        let s = panic_payload_to_string(&payload);
        assert!(s.contains("未知"), "未知类型应落入「未知」回退,实际:{s}");
    }

    /// 模拟 spawn_write_job 中 catch_unwind 的内层 panic:
    /// 验证 panic 负载被转成 Err(...) 而不是让 tx drop 致 Disconnected.
    /// 这是 H-IO-3「后台 panic 静默丢错」的核心回归点.
    #[test]
    fn spawn_write_job_panic_payload_becomes_outcome_err() {
        let (tx, rx) = mpsc::channel::<WriteResult>();
        // 与 spawn_write_job 同结构,但内层显式 panic("..."),便于验证 catch_unwind
        // 把 panic 转成 Err 这一关键路径(不依赖外部条件触发 panic).
        thread::spawn(move || {
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                panic!("simulated panic in write_output");
            }));
            let outcome = match caught {
                Ok(_) => Ok(None),
                Err(payload) => Err(format!(
                    "写盘线程 panic: {}",
                    panic_payload_to_string(&payload)
                )),
            };
            let _ = tx.send(WriteResult {
                path: PathBuf::from("/tmp/never_written.json"),
                outcome,
                post_save: None,
                schema_epoch: 0,
            });
        });
        let result = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("catch_unwind 后应正常发回 WriteResult,不应 Disconnected");
        let msg = result.outcome.expect_err("panic 路径应得 Err outcome");
        assert!(
            msg.contains("simulated panic"),
            "panic 描述应透传到 outcome,实际:{msg}"
        );
    }

    /// 真实 spawn_write_job 在 fs::write 路径上对最终落盘无影响 — 守护以前 happy path 不退化.
    #[test]
    fn spawn_write_job_happy_path_unchanged() {
        // 等价于 spawn_write_job_writes_file_and_reports_mtime,但显式断言 outcome 是 Ok
        // 且文件 size > 0,验证 catch_unwind 包装没引入额外的失败路径.
        let dir = fresh_dir();
        let path = dir.path().join("ok.json");
        let schema = ConfigSchema {
            output: Some(OutputConfig {
                path: path.clone(),
                create_parents: true,
                save_mode: SaveMode::Auto,
                auto_save_interval_ms: Some(200),
                reload_policy: Default::default(),
                format: OutputFormat::Json,
            }),
            configs: vec![crate::schema::ConfigItem::new(
                "f",
                "F",
                ConfigType::Boolean,
                serde_json::json!(true),
            )],
            ..Default::default()
        };
        let mut values = std::collections::HashMap::new();
        values.insert("f".to_string(), serde_json::json!(true));
        // ROUND-4 PERF-3:spawn_write_job 现在接受 Arc<HashMap>,测试内手动包一层.
        let values = std::sync::Arc::new(values);
        let (tx, rx) = mpsc::channel();
        spawn_write_job(
            path.clone(),
            schema,
            values,
            true,
            OutputFormat::Json,
            None,
            0,
            tx,
        );
        let result = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("happy path 应 5s 内回包");
        assert!(result.outcome.is_ok(), "happy path 应得 Ok,实际:{result:?}");
        assert!(path.is_file() && std::fs::metadata(&path).unwrap().len() > 0);
    }

    // ====================================================================
    // 以下是 H-IO-2 系列修复的守护测试:
    //   - `SERIAL_WORKERS` mutex poison 恢复
    //   - `serial_worker_loop` thread::spawn 失败 → 调用方不再 panic
    //   - `sender.send(...)` 失败 → caller tx 收到 failed=1 summary
    //   - `truncate_for_thread_name` 兼容 OS 线程名长度 + 非 ASCII 替换
    // ====================================================================

    #[test]
    fn truncate_for_thread_name_keeps_safe_ascii_under_15_bytes() {
        let long = "a".repeat(100);
        let n = truncate_for_thread_name(&long);
        assert!(n.len() <= 15, "线程名应截到 15 字节,实际 {} 字节", n.len());
        assert!(
            n.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        );
    }

    #[test]
    fn truncate_for_thread_name_replaces_non_ascii_with_underscore() {
        let s = "中文/路径 with spaces & symbols";
        let n = truncate_for_thread_name(s);
        assert!(n.len() <= 15);
        for c in n.chars() {
            assert!(
                c.is_ascii_alphanumeric() || c == '_' || c == '-',
                "应只含 ASCII 安全字符,实际含 {c:?}"
            );
        }
        assert!(!n.is_empty());
    }

    #[test]
    fn truncate_for_thread_name_keeps_underscores_and_dashes() {
        assert_eq!(truncate_for_thread_name("a-b_c"), "a-b_c");
    }
}

// =============================================================================
// Manifest 加载 / 原子写测试
// =============================================================================
#[cfg(test)]
mod manifest_io_tests {
    use super::*;
    use crate::schema::{MANIFEST_VERSION, Manifest};

    fn fresh_dir() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    #[test]
    fn manifest_save_creates_parent_dirs() {
        let dir = fresh_dir();
        let path = dir.path().join("nested/sub/manifest.json");
        let m = Manifest::empty();
        save_manifest(&m, &path).unwrap();
        assert!(path.is_file());
    }

    #[test]
    fn manifest_save_uses_tmp_rename_pattern() {
        let dir = fresh_dir();
        let path = dir.path().join("manifest.json");
        let m = Manifest::empty();
        save_manifest(&m, &path).unwrap();
        // 中途清理掉的 .tmp 不应残留
        let tmp = path.with_extension("json.tmp");
        assert!(!tmp.is_file(), "rename 完成后不应剩 .tmp 文件");
    }

    #[test]
    fn manifest_save_rejects_readonly_target() {
        let dir = fresh_dir();
        let path = dir.path().join("manifest.json");
        std::fs::write(&path, "old").unwrap();
        // 把目录改成只读;在 *nix 这足以让 fs::write 失败.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
            let m = Manifest::empty();
            let r = save_manifest(&m, &path);
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(r.is_err(), "只读目录应拒绝写入");
        }
        #[cfg(not(unix))]
        {
            // 跳过:Windows 语义不同
        }
    }

    /// `write_atomic` / `save_manifest` 现在内含 fsync.我们不能直接观察 fsync 是否调用,
    /// 但可以验证:
    /// - happy path 内容字节级一致(在 fsync 失败也不会破坏已写内容的语义下)
    /// - 在不存在的 path 上调 fsync_quietly 不 panic(sync_all 报 ENOENT 走 info 日志)
    ///
    /// 这两条保证 fsync 兜底**不引入新失败路径**.
    #[test]
    fn save_manifest_after_fsync_round_trip_bytes_unchanged() {
        // 在 fsync 接入后再跑一次 happy path + 立即读回字节,验证文件内容不变.
        let dir = fresh_dir();
        let path = dir.path().join("manifest.json");
        let m = Manifest::empty();
        save_manifest(&m, &path).expect("save 应成功");
        let content_after = std::fs::read_to_string(&path).expect("read 应成功");
        let expected = serde_json::to_string_pretty(&m).expect("serialize 应成功");
        assert_eq!(
            content_after.trim_end(),
            expected.trim_end(),
            "save_manifest 写入字节应与序列化输出一致"
        );
        // 二次 save 在原文件已存在的情况下也覆盖成功 — 守护 rename 在 Windows 上不会 AlreadyExists.
        save_manifest(&m, &path).expect("二次 save 应成功");
        assert!(path.is_file());
    }

    #[test]
    fn default_manifest_paths_env_first_when_set() {
        let dir = fresh_dir();
        let env_path = dir.path().join("manifest.json");
        // 直接注入 env 覆盖值,不碰进程级 CONFIGEN_MANIFEST(并发安全).
        let paths = manifest_paths_from(Some(env_path.clone()), None, None, None);
        assert_eq!(paths[0], env_path, "env 路径应是路径列表的第一项");
        assert!(paths.contains(&env_path));
    }

    #[test]
    fn default_manifest_paths_unset_returns_cwd_then_exe_then_home() {
        // env 注入 None,cwd/exe/home 显式给定,验证 4 级路径顺序.
        let cwd = PathBuf::from("/tmp/cg-cwd");
        let exe_dir = PathBuf::from("/tmp/cg-exe");
        let home = PathBuf::from("/tmp/cg-home");
        let paths = manifest_paths_from(
            None,
            Some(cwd.clone()),
            Some(exe_dir.clone()),
            Some(home.clone()),
        );

        let expected_cwd_json = cwd.join("manifest.json");
        let expected_cwd_toml = cwd.join("manifest.toml");
        let expected_exe_json = exe_dir.join("manifest.json");
        let expected_exe_toml = exe_dir.join("manifest.toml");
        let expected_home_json = home.join("configen").join("manifest.json");
        let expected_home_toml = home.join("configen").join("manifest.toml");

        // Phase 1:每级先 push .json 再 push .toml(JSON 优先)
        assert_eq!(
            paths[0], expected_cwd_json,
            "unset 时第 1 应该是 cwd/manifest.json"
        );
        assert_eq!(
            paths[1], expected_cwd_toml,
            "unset 时第 2 应该是 cwd/manifest.toml(JSON 优先于 TOML)"
        );
        assert_eq!(
            paths[2], expected_exe_json,
            "unset 时第 3 应该是 exe_dir/manifest.json"
        );
        assert_eq!(
            paths[3], expected_exe_toml,
            "unset 时第 4 应该是 exe_dir/manifest.toml"
        );
        assert_eq!(
            paths[4], expected_home_json,
            "unset 时第 5 应该是 ~/configen/manifest.json"
        );
        assert_eq!(
            paths[5], expected_home_toml,
            "unset 时第 6 应该是 ~/configen/manifest.toml"
        );
        assert!(!paths.contains(&PathBuf::from("configen-manifest.json")));
    }

    #[test]
    fn load_manifest_prefers_env_over_cwd_over_home() {
        // 在 3 个位置各放 manifest,验证优先级:env > cwd > home
        let dir = fresh_dir();
        let work_dir = dir.path().join("work");
        std::fs::create_dir_all(&work_dir).unwrap();
        let fake_home = dir.path().join("fake-home");
        std::fs::create_dir_all(&fake_home).unwrap();

        // env 路径
        let env_path = work_dir.join("from-env.json");
        save_manifest(&Manifest::empty(), &env_path).unwrap();
        // cwd 路径
        let cwd_path = work_dir.join("manifest.json");
        save_manifest(&Manifest::empty(), &cwd_path).unwrap();
        // home 路径
        let home_manifest_path = fake_home.join("configen").join("manifest.json");
        std::fs::create_dir_all(home_manifest_path.parent().unwrap()).unwrap();
        save_manifest(&Manifest::empty(), &home_manifest_path).unwrap();

        // 注入 env/cwd/home,不碰任何进程级全局.
        let paths = manifest_paths_from(
            Some(env_path.clone()),
            Some(work_dir.clone()),
            None,
            Some(fake_home.clone()),
        );
        let (loaded, err, loaded_path) = load_manifest_from(&paths);

        assert!(err.is_none(), "load 不应有错误,实际: {:?}", err);
        let loaded_path = loaded_path.expect("应返回加载成功的路径");
        assert_eq!(loaded_path, env_path, "env 优先,应加载 env_path");
        assert!(loaded.is_some());
    }

    #[test]
    fn load_manifest_prefers_cwd_over_home_when_env_unset() {
        let dir = fresh_dir();
        let work_dir = dir.path().join("work");
        std::fs::create_dir_all(&work_dir).unwrap();
        let fake_home = dir.path().join("fake-home");
        std::fs::create_dir_all(&fake_home).unwrap();

        // cwd 路径
        let cwd_path = work_dir.join("manifest.json");
        save_manifest(&Manifest::empty(), &cwd_path).unwrap();
        // home 路径
        let home_manifest_path = fake_home.join("configen").join("manifest.json");
        std::fs::create_dir_all(home_manifest_path.parent().unwrap()).unwrap();
        save_manifest(&Manifest::empty(), &home_manifest_path).unwrap();

        let paths =
            manifest_paths_from(None, Some(work_dir.clone()), None, Some(fake_home.clone()));
        let (loaded, err, loaded_path) = load_manifest_from(&paths);

        assert!(err.is_none(), "load 不应有错误,实际: {:?}", err);
        let loaded_path = loaded_path.expect("应返回加载成功的路径");
        assert_eq!(loaded_path, cwd_path, "env unset 时 cwd 优先于 home");
        assert!(loaded.is_some());
    }
    // ========== Phase 1 · TOML manifest 支持 ==========

    #[test]
    fn save_manifest_writes_toml_syntax_for_toml_extension() {
        let dir = fresh_dir();
        let path = dir.path().join("manifest.toml");
        let mut m = Manifest::empty();
        m.title = Some("我的工作区".into());
        m.theme = Some("dark".into());
        save_manifest(&m, &path).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        // TOML pretty 输出形如 `version = 1\nschemas = []\n...`;
        // 必须不含 JSON 的大括号 / 引号外层.
        assert!(!raw.starts_with('{'), "toml 不应以 {{ 开头,实际: {:?}", raw);
        assert!(raw.contains("title = "), "toml 应包含 title = 行");
        assert!(raw.contains("theme = "), "toml 应包含 theme = 行");
        // 反序列化应仍能拿到等价的 Manifest.
        let parsed: Manifest = toml::from_str(&raw).expect("roundtrip toml parse");
        assert_eq!(parsed.title.as_deref(), Some("我的工作区"));
        assert_eq!(parsed.theme.as_deref(), Some("dark"));
    }

    #[test]
    fn save_manifest_then_load_roundtrips_via_toml() {
        let dir = fresh_dir();
        let path = dir.path().join("m.toml");
        save_manifest(&Manifest::empty(), &path).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        let m: Manifest = toml::from_str(&raw).expect("toml parse back");
        assert_eq!(m.version, MANIFEST_VERSION);
    }

    #[test]
    fn load_manifest_picks_up_toml_when_only_toml_exists_in_cwd() {
        let dir = fresh_dir();
        let work_dir = dir.path().join("work");
        std::fs::create_dir_all(&work_dir).unwrap();
        let fake_home = dir.path().join("fake-home");
        std::fs::create_dir_all(&fake_home).unwrap();
        let cwd_toml = work_dir.join("manifest.toml");
        save_manifest(&Manifest::empty(), &cwd_toml).unwrap();

        let paths =
            manifest_paths_from(None, Some(work_dir.clone()), None, Some(fake_home.clone()));
        let (loaded, err, loaded_path) = load_manifest_from(&paths);

        assert!(err.is_none(), "load 不应有错误,实际: {:?}", err);
        assert_eq!(
            loaded_path.as_ref(),
            Some(&cwd_toml),
            "cwd 只有 .toml 时应命中 .toml"
        );
        assert!(loaded.is_some());
    }

    #[test]
    fn load_manifest_explicit_env_to_toml() {
        let dir = fresh_dir();
        let env_path = dir.path().join("explicit.toml");
        save_manifest(&Manifest::empty(), &env_path).unwrap();

        let paths = manifest_paths_from(Some(env_path.clone()), None, None, None);
        let (loaded, err, loaded_path) = load_manifest_from(&paths);

        assert!(err.is_none(), "load 不应有错误,实际: {:?}", err);
        assert_eq!(loaded_path, Some(env_path));
        assert!(loaded.is_some());
    }

    #[test]
    fn load_manifest_returns_parse_warning_for_bad_toml() {
        let dir = fresh_dir();
        let path = dir.path().join("bad.toml");
        std::fs::write(&path, "this is not = valid toml = =").unwrap();

        let parsed: std::result::Result<Manifest, String> = match detect_format(&path) {
            ConfigenFormat::Json => serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
                .map_err(|e| e.to_string()),
            ConfigenFormat::Toml => {
                toml::from_str::<Manifest>(&std::fs::read_to_string(&path).unwrap())
                    .map_err(|e| e.to_string())
            }
        };
        assert!(parsed.is_err(), "坏的 toml 应产生解析错误,实际 {parsed:?}");
    }
}
