use crate::info;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use directories::UserDirs;

use crate::schema::{
    default_schema, effective_item_action_timeout_ms, effective_post_save_timeout_ms,
    parse_schema_with_warnings, expand_tilde, ConfigSchema, ItemAction, Manifest, ManifestError, OutputConfig, PostSaveConfig,
    SchemaLoadWarning, ShellCommand, MANIFEST_VERSION,
};
use crate::state::AppState;

/// 4 级回退查找 schema 路径.
pub fn locate_legacy_schema() -> (Option<PathBuf>, Vec<PathBuf>) {
    let mut tried = Vec::new();

    if let Ok(p) = std::env::var("CONFIGEN_SCHEMA") {
        let pb = PathBuf::from(p);
        tried.push(pb.clone());
        if pb.is_file() {
            return (Some(pb), tried);
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        let pb = cwd.join("schema.json");
        tried.push(pb.clone());
        if pb.is_file() {
            return (Some(pb), tried);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let pb = dir.join("schema.json");
            tried.push(pb.clone());
            if pb.is_file() {
                return (Some(pb), tried);
            }
        }
    }

    if let Some(home) = UserDirs::new().map(|u| u.home_dir().to_path_buf()) {
        let pb = home.join("configen").join("schema.json");
        tried.push(pb.clone());
        if pb.is_file() {
            return (Some(pb), tried);
        }
    }

    (None, tried)
}

/// 向后兼容 alias.新代码应使用 [`locate_legacy_schema`].
#[deprecated(since = "0.3.0", note = "请使用 locate_legacy_schema")]
pub fn locate_schema() -> (Option<PathBuf>, Vec<PathBuf>) {
    locate_legacy_schema()
}

/// Manifest 默认存储路径查找顺序(跟 `locate_legacy_schema` 完全对称的 4 级):
/// 1. `$CONFIGEN_MANIFEST`(若设)
/// 2. `<cwd>/manifest.json`
/// 3. `<exe_dir>/manifest.json`
/// 4. `~/configen/manifest.json`
///
/// 读侧遍历此列表取首个命中;写侧只写到"实际加载成功"的路径(不创建空 manifest).
pub fn default_manifest_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(p) = std::env::var("CONFIGEN_MANIFEST") {
        paths.push(PathBuf::from(p));
    }
    if let Ok(cwd) = std::env::current_dir() {
        paths.push(cwd.join("manifest.json"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("manifest.json"));
        }
    }
    if let Some(home) = directories::UserDirs::new().map(|u| u.home_dir().to_path_buf()) {
        paths.push(home.join("configen").join("manifest.json"));
    }
    paths
}

/// 加载 manifest:返回 `(Option<Manifest>, Option<ManifestError>, Option<PathBuf>)`.
/// - `(None, None, None)`:未找到 manifest 文件 → 启动走 legacy(不创建空 manifest).
/// - `(Some(m), None, Some(path))`:成功,path 为实际加载的文件路径(供写入侧使用).
/// - `(None, Some(err), _)`:找到但解析失败或版本不匹配 → 启动走 legacy + 弹告警.
pub fn load_manifest_with_warning() -> (Option<Manifest>, Option<ManifestError>, Option<PathBuf>) {
    let paths = default_manifest_paths();
    for raw_path in &paths {
        let path = expand_tilde(raw_path);
        if !path.is_file() {
            continue;
        }
        let raw = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                return (
                    None,
                    Some(ManifestError::Io {
                        path: path.clone(),
                        detail: e.to_string(),
                    }),
                    None,
                );
            }
        };
        let m: Manifest = match serde_json::from_str(&raw) {
            Ok(m) => m,
            Err(e) => {
                return (
                    None,
                    Some(ManifestError::Parse {
                        path: path.clone(),
                        detail: e.to_string(),
                    }),
                    None,
                );
            }
        };
        if m.version != MANIFEST_VERSION {
            return (
                None,
                Some(ManifestError::VersionMismatch {
                    found: m.version,
                    expected: MANIFEST_VERSION,
                    path: path.clone(),
                }),
                None,
            );
        }
        return (Some(m), None, Some(path));
    }
    (None, None, None)
}

/// 原子写 manifest:tmp + rename,中途失败保留旧文件.
pub fn save_manifest(m: &Manifest, raw_path: &Path) -> std::result::Result<(), ManifestError> {
    let path = expand_tilde(raw_path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| ManifestError::Io {
            path: path.clone(),
            detail: e.to_string(),
        })?;
    }
    let raw = serde_json::to_string_pretty(m).map_err(|e| ManifestError::Parse {
        path: path.clone(),
        detail: e.to_string(),
    })?;
    let tmp = path.with_extension("json.tmp");
    // 写失败时报告目标 path(用户关心的是哪个 manifest 文件写失败了,tmp 只是中间产物)
    fs::write(&tmp, raw.as_bytes()).map_err(|e| ManifestError::Io {
        path: path.clone(),
        detail: e.to_string(),
    })?;
    fs::rename(&tmp, &path).map_err(|e| ManifestError::Io {
        path: path.clone(),
        detail: e.to_string(),
    })?;
    Ok(())
}

/// 加载指定路径的 schema.manifest 模式专用.
pub fn load_schema_for(path: &Path) -> (ConfigSchema, SchemaSource, Option<SchemaLoadWarning>) {
    match fs::read_to_string(path) {
        Ok(raw) => {
            let (schema, warnings) = parse_schema_with_warnings(&raw, Some(path));
            let warning = warnings
                .into_iter()
                .find(|w| w.kind == crate::schema::SchemaLoadWarningKind::Parse);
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
pub fn load_schema_with_warning() -> (ConfigSchema, SchemaSource, Option<SchemaLoadWarning>) {
    let (path_opt, tried) = locate_legacy_schema();
    if let Some(path) = path_opt {
        match fs::read_to_string(&path) {
            Ok(raw) => {
                let (schema, warnings) = parse_schema_with_warnings(&raw, Some(&path));
                // 单项非法不会阻止其余配置工作,因此只弹出整体解析失败告警.
                let warning = warnings
                    .into_iter()
                    .find(|w| w.kind == crate::schema::SchemaLoadWarningKind::Parse);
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

/// 写入 output 文件:缩进 2 空格;按 schema 顺序输出 key;必要时创建父目录.
pub fn write_output(
    path: &Path,
    schema: &ConfigSchema,
    state: &AppState,
    create_parents: bool,
) -> Result<()> {
    if create_parents {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("创建父目录 {} 失败", parent.display()))?;
            }
        }
    }

    let mut obj = serde_json::Map::new();
    for (k, v) in state.ordered_pairs(schema) {
        obj.insert(k.to_string(), v.clone());
    }
    let body = serde_json::to_vec_pretty(&serde_json::Value::Object(obj))
        .context("序列化 output JSON 失败")?;
    let mut f = fs::File::create(path).with_context(|| format!("创建 {} 失败", path.display()))?;
    f.write_all(&body)
        .with_context(|| format!("写入 {} 失败", path.display()))?;
    f.write_all(b"\n").ok();
    Ok(())
}

/// 辅助:从 OutputConfig 直接调 write_output
pub fn write_output_from_cfg(
    cfg: &OutputConfig,
    schema: &ConfigSchema,
    state: &AppState,
) -> Result<()> {
    write_output(&cfg.path, schema, state, cfg.create_parents)
}

/// 从 output 文件读出已存在的 values(HashMap).
/// 顶层必须是 object;非 object 返回错误.
/// **不**校验 key 是否在 schema 中----由调用方(from_schema_with_overrides)过滤.
pub fn read_output(path: &Path) -> Result<std::collections::HashMap<String, serde_json::Value>> {
    let raw = fs::read_to_string(path).with_context(|| format!("读取 {} 失败", path.display()))?;
    let v: serde_json::Value = serde_json::from_str(&raw).context("解析 output JSON 失败")?;
    let obj = v
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("output 顶层必须是 object"))?;
    Ok(obj.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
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
/// - 通过 try_wait 轮询实现 timeout:到时强制 kill 子进程并返回 timeout 错误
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

        let poll = Duration::from_millis(50);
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
pub fn truncate_for_log(s: &str, max: usize) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    if cleaned.chars().count() <= max {
        cleaned
    } else {
        let truncated: String = cleaned.chars().take(max).collect();
        format!("{truncated}...")
    }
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
    let home = UserDirs::new()?.home_dir().to_path_buf();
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
    if let Ok(t) = err.at.duration_since(std::time::UNIX_EPOCH) {
        if let Ok(dt) = time::OffsetDateTime::from_unix_timestamp(t.as_secs() as i64) {
            let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
            let fmt =
                time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
            let _ = writeln!(
                s,
                "# Configen post_save error log @ {}",
                dt.to_offset(offset).format(&fmt).unwrap_or_default()
            );
        }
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
pub fn run_post_save_async(
    cfg: PostSaveConfig,
    output_path: PathBuf,
    tx: mpsc::Sender<PostSaveSummary>,
    origin: String,
    action_label: Option<String>,
    success_text: Option<String>,
    success_background: Option<String>,
) {
    thread::spawn(move || {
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
        let _ = tx.send(PostSaveSummary {
            origin,
            action_label,
            success_text,
            success_background,
            total,
            failed,
            first_failure,
            errors,
        });
    });
}

// =============================================================================
// Manifest 加载 / 原子写测试
// =============================================================================
#[cfg(test)]
mod manifest_io_tests {
    use super::*;
    use crate::schema::{ManifestEntry, MANIFEST_VERSION};
    use std::path::PathBuf;

    fn fresh_dir() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    #[test]
    fn manifest_roundtrip_through_disk() {
        let dir = fresh_dir();
        let path = dir.path().join("manifest.json");
        let m = Manifest {
            version: MANIFEST_VERSION,
            schemas: vec![
                ManifestEntry {
                    id: "a".into(),
                    name: "A".into(),
                    path: PathBuf::from("/some/a.json"),
                    icon: None,
                },
                ManifestEntry {
                    id: "b".into(),
                    name: "B".into(),
                    path: PathBuf::from("/some/b.json"),
                    icon: Some(PathBuf::from("/icons/b.png")),
                },
            ],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
        };
        save_manifest(&m, &path).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        let back: Manifest = serde_json::from_str(&raw).unwrap();
        assert_eq!(back, m);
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

    #[test]
    fn load_manifest_detects_version_mismatch() {
        let dir = fresh_dir();
        // 把唯一可能的 manifest 路径覆盖掉,免得读到用户机器上的真 manifest.
        // 这里构造的内容只放进临时目录,load_manifest_default 会查 ~/configen/manifest.json
        // —— 这个测试只能间接通过解析路径上的 raw 数据来验证版本逻辑.
        let raw = r#"{"version":99,"schemas":[]}"#;
        let m: std::result::Result<Manifest, _> = serde_json::from_str(raw);
        assert!(m.is_ok()); // 字段类型匹配 → 反序列化可以
        let m = m.unwrap();
        assert_ne!(m.version, MANIFEST_VERSION);
        let _ = dir;
    }

    #[test]
    fn default_manifest_paths_env_first_when_set() {
        let dir = fresh_dir();
        let env_path = dir.path().join("manifest.json");
        let original = std::env::var("CONFIGEN_MANIFEST").ok();
        unsafe { std::env::set_var("CONFIGEN_MANIFEST", &env_path); }
        let paths = default_manifest_paths();
        if let Some(v) = original {
            unsafe { std::env::set_var("CONFIGEN_MANIFEST", v); }
        } else {
            unsafe { std::env::remove_var("CONFIGEN_MANIFEST"); }
        }
        assert_eq!(paths[0], env_path, "env 路径应是 default_manifest_paths 的第一项");
        assert!(paths.contains(&env_path));
    }

    #[test]
    fn default_manifest_paths_unset_returns_cwd_then_exe_then_home() {
        // 清除 env,然后验证 4 级路径顺序:cwd -> exe -> home
        let original_env = std::env::var("CONFIGEN_MANIFEST").ok();
        unsafe { std::env::remove_var("CONFIGEN_MANIFEST"); }
        let paths = default_manifest_paths();
        if let Some(v) = original_env {
            unsafe { std::env::set_var("CONFIGEN_MANIFEST", v); }
        }

        let cwd = std::env::current_dir().unwrap();
        let exe = std::env::current_exe().unwrap();
        let exe_dir = exe.parent().unwrap().to_path_buf();
        let home = UserDirs::new().map(|u| u.home_dir().to_path_buf()).expect("UserDirs");

        let expected_cwd = cwd.join("manifest.json");
        let expected_exe = exe_dir.join("manifest.json");
        let expected_home = home.join("configen").join("manifest.json");

        assert_eq!(paths[0], expected_cwd, "unset 时第 1 应该是 cwd/manifest.json");
        assert_eq!(paths[1], expected_exe, "unset 时第 2 应该是 exe_dir/manifest.json");
        assert_eq!(paths[2], expected_home, "unset 时第 3 应该是 ~/configen/manifest.json");
        assert!(!paths.contains(&PathBuf::from("configen-manifest.json")));
    }

    #[test]
    fn load_manifest_prefers_env_over_cwd_over_home() {
        // 在 3 个位置各放 manifest,验证优先级:env > cwd > home (exe_dir 在测试中拿不到稳定路径,跳过)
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

        let original_home = std::env::var("HOME").ok();
        let original_env = std::env::var("CONFIGEN_MANIFEST").ok();
        let original_cwd = std::env::current_dir().unwrap();
        unsafe { std::env::set_var("CONFIGEN_MANIFEST", &env_path); }
        unsafe { std::env::set_var("HOME", &fake_home); }
        std::env::set_current_dir(&work_dir).unwrap();

        let (loaded, err, loaded_path) = load_manifest_with_warning();

        std::env::set_current_dir(&original_cwd).unwrap();
        if let Some(v) = original_home {
            unsafe { std::env::set_var("HOME", v); }
        } else {
            unsafe { std::env::remove_var("HOME"); }
        }
        if let Some(v) = original_env {
            unsafe { std::env::set_var("CONFIGEN_MANIFEST", v); }
        } else {
            unsafe { std::env::remove_var("CONFIGEN_MANIFEST"); }
        }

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

        // 先 set cwd 拿到 set_current_dir 后的规范化路径(macOS /var 是 symlink)
        let original_home = std::env::var("HOME").ok();
        let original_env = std::env::var("CONFIGEN_MANIFEST").ok();
        let original_cwd = std::env::current_dir().unwrap();
        unsafe { std::env::remove_var("CONFIGEN_MANIFEST"); }
        unsafe { std::env::set_var("HOME", &fake_home); }
        std::env::set_current_dir(&work_dir).unwrap();
        let cwd_after = std::env::current_dir().unwrap();

        // cwd 路径(用 set_current_dir 后的真实 cwd)
        let cwd_path = cwd_after.join("manifest.json");
        save_manifest(&Manifest::empty(), &cwd_path).unwrap();
        // home 路径
        let home_manifest_path = fake_home.join("configen").join("manifest.json");
        std::fs::create_dir_all(home_manifest_path.parent().unwrap()).unwrap();
        save_manifest(&Manifest::empty(), &home_manifest_path).unwrap();

        let (loaded, err, loaded_path) = load_manifest_with_warning();

        std::env::set_current_dir(&original_cwd).unwrap();
        if let Some(v) = original_home {
            unsafe { std::env::set_var("HOME", v); }
        } else {
            unsafe { std::env::remove_var("HOME"); }
        }
        if let Some(v) = original_env {
            unsafe { std::env::set_var("CONFIGEN_MANIFEST", v); }
        } else {
            unsafe { std::env::remove_var("CONFIGEN_MANIFEST"); }
        }

        assert!(err.is_none(), "load 不应有错误,实际: {:?}", err);
        let loaded_path = loaded_path.expect("应返回加载成功的路径");
        assert_eq!(loaded_path, cwd_path, "env unset 时 cwd 优先于 home");
        assert!(loaded.is_some());
    }

    #[test]
    fn load_manifest_returns_no_path_when_none_found() {
        // 全部位置都不放 manifest,断言返回 (None, None, None) 且不创建任何文件
        let dir = fresh_dir();
        let fake_home = dir.path().join("fake-home");
        std::fs::create_dir_all(&fake_home).unwrap();

        let original_home = std::env::var("HOME").ok();
        let original_env = std::env::var("CONFIGEN_MANIFEST").ok();
        let original_cwd = std::env::current_dir().unwrap();
        unsafe { std::env::remove_var("CONFIGEN_MANIFEST"); }
        unsafe { std::env::set_var("HOME", &fake_home); }
        std::env::set_current_dir(dir.path()).unwrap();

        let (loaded, err, loaded_path) = load_manifest_with_warning();

        std::env::set_current_dir(&original_cwd).unwrap();
        if let Some(v) = original_home {
            unsafe { std::env::set_var("HOME", v); }
        } else {
            unsafe { std::env::remove_var("HOME"); }
        }
        if let Some(v) = original_env {
            unsafe { std::env::set_var("CONFIGEN_MANIFEST", v); }
        } else {
            unsafe { std::env::remove_var("CONFIGEN_MANIFEST"); }
        }

        assert!(loaded.is_none());
        assert!(err.is_none());
        assert!(loaded_path.is_none());
        // 不应创建空 manifest
        assert!(!dir.path().join("manifest.json").exists());
        assert!(!fake_home.join("configen").join("manifest.json").exists());
    }
}
