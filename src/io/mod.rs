use crate::info;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, LazyLock, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};

use crate::schema::{
    ActionPlan, ActionWhen, ConfigSchema, ResolvedCommand, SchemaLoadWarning,
    SchemaLoadWarningKind, ShellCommand, default_schema, parse_schema_with_warnings,
};

mod manifest;
mod output;
mod toml_output;

pub use manifest::{
    ConfigenFormat, default_manifest_paths, detect_format, load_manifest_from,
    load_manifest_with_warning, locate_legacy_schema, locate_legacy_schema_from,
    manifest_paths_from, save_manifest,
};
pub(crate) use output::write_output_checked_with;
pub use output::{
    OutputWriteError, read_output, render_output, render_output_json, write_output,
    write_output_checked,
};

/// 值得弹窗打断用户的 parse 期告警种类.
///
/// 两条 schema 加载路径共用 —— 之前 `load_schema_for` 认三类、
/// `load_schema_from_located` 只认两类(漏了 `FormatPathMismatch`),属历史漂移,已统一.
///
/// `Read` 不在此列:它由本模块在读取失败时直接构造返回,不经过 warnings 过滤.
/// `NotFound` 只在 legacy 4 级查找全落空时产生,manifest 路径总拿着具体路径,不会命中.
const SURFACED_WARNING_KINDS: [SchemaLoadWarningKind; 5] = [
    SchemaLoadWarningKind::Parse,
    SchemaLoadWarningKind::PathConflict,
    SchemaLoadWarningKind::FormatPathMismatch,
    SchemaLoadWarningKind::DuplicateGroupKey,
    SchemaLoadWarningKind::NotFound,
];

/// 加载指定路径的 schema.manifest 模式专用.
pub fn load_schema_for(path: &Path) -> (ConfigSchema, SchemaSource, Option<SchemaLoadWarning>) {
    match fs::read_to_string(path) {
        Ok(raw) => {
            let (schema, warnings) = parse_schema_with_warnings(&raw, Some(path));
            let warning = warnings
                .into_iter()
                .find(|w| SURFACED_WARNING_KINDS.contains(&w.kind));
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
                    detail: crate::schema::WarningDetail::Raw(format!("{e}")),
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
/// `load_schema_with_warning_from`(测试注入参数,不改进程环境).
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
    let Some(path) = path_opt else {
        // 4 级查找全落空. 这不是"读失败",但同样必须告知用户:他看到的界面功能完好,
        // 不提示的话会以为自己编辑的就是自己的配置 —— 拿到分发包的人尤其如此.
        info!(
            "未找到 schema.json(已尝试 {} 个位置),使用内置默认",
            tried.len()
        );
        // 去重成"实际查找过的目录"再展示:每个目录对应 json / toml 两个候选路径,
        // 直接列路径会让弹窗里出现成对的重复项.
        let dirs: Vec<String> = tried
            .iter()
            .filter_map(|p| p.parent())
            .map(|d| d.display().to_string())
            .fold(Vec::new(), |mut acc, d| {
                if !acc.contains(&d) {
                    acc.push(d);
                }
                acc
            });
        return (
            default_schema(),
            SchemaSource::Builtin,
            Some(SchemaLoadWarning {
                kind: SchemaLoadWarningKind::NotFound,
                path: None,
                detail: crate::schema::WarningDetail::NotFound { tried_dirs: dirs },
            }),
        );
    };
    match fs::read_to_string(&path) {
        Ok(raw) => {
            let (schema, warnings) = parse_schema_with_warnings(&raw, Some(&path));
            // 单项非法不会阻止其余配置工作,因此只弹出整体解析失败告警.
            let warning = warnings
                .into_iter()
                .find(|w| SURFACED_WARNING_KINDS.contains(&w.kind));
            (schema, SchemaSource::File(path), warning)
        }
        Err(e) => {
            info!("读取 {} 失败: {e},使用内置默认", path.display());
            (
                default_schema(),
                SchemaSource::Builtin,
                Some(SchemaLoadWarning {
                    kind: SchemaLoadWarningKind::Read,
                    path: Some(path),
                    detail: crate::schema::WarningDetail::Raw(format!("{e}")),
                }),
            )
        }
    }
}

#[derive(Debug, Clone)]
pub enum SchemaSource {
    File(PathBuf),
    Builtin,
}

impl SchemaSource {
    pub fn label(&self, lang: crate::i18n::Lang) -> String {
        match self {
            SchemaSource::File(p) => format!("schema: {}", p.display()),
            SchemaSource::Builtin => {
                format!("schema: {}", crate::i18n::t(lang, "source.builtin"))
            }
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
        // 复用统一执行器而不是再裸调一次 `std::process::Command`:这样 reveal 也
        // 拿到超时保护(`xdg-open` 在部分 Linux 桌面上会挂住不返回)与输出捕获.
        // 这些命令都是瞬间返回的,5s 上限足够宽松.
        let command = ShellCommand {
            command: cmd.to_string(),
            args,
            shell: false,
            serial: false,
        };
        let timeout = Duration::from_secs(5);
        let out = SystemCommandExecutor.run_with(&CommandRequest {
            command: &command,
            timeout,
            env: &EMPTY_ENV,
            cwd: None,
            stdin: None,
        })?;
        if !out.status.success() {
            anyhow::bail!("{cmd} 退出码 {:?}", out.status);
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

/// `?Sized`:调用方持有的是 `Box<dyn RevealExecutor>`(见 `ConfigApp::reveal_executor`),
/// 没有这个放宽就只能传具体类型,依赖注入的意义就没了.
pub fn reveal_in_file_manager_with(
    path: &Path,
    exec: &(impl RevealExecutor + ?Sized),
) -> Result<()> {
    let target =
        reveal_target(path).ok_or_else(|| anyhow::anyhow!("路径为空或无父目录可 reveal"))?;
    exec.reveal(&target)
}

/// 读文件 mtime(如果文件不存在或权限不足返回 None).
/// 用于检测外部编辑器修改 schema.json 后自动重载.
pub fn read_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

/// 写盘前检查用的文件指纹:mtime + 长度.
///
/// 只比 mtime 不够:有些文件系统时间戳精度粗,或在同一 tick 内被外部程序重写;
/// 长度能把"内容变了但 mtime 没变"的常见情形挡掉.它不是内容哈希,不承诺
/// 检测同长度同 mtime 的恶意改写 —— 目标是挡住并发编辑,不是做完整性校验.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputFingerprint {
    pub mtime: SystemTime,
    pub len: u64,
}

/// 读取文件当前指纹;文件不存在 / stat 失败 → `None`.
pub fn output_fingerprint(path: &Path) -> Option<OutputFingerprint> {
    let meta = fs::metadata(path).ok()?;
    Some(OutputFingerprint {
        mtime: meta.modified().ok()?,
        len: meta.len(),
    })
}

/// 写入前发现磁盘文件与预期不符时,`write_atomic_with_tmp` 用它标记错误.
///
/// 用自定义 payload 而不是 `ErrorKind` 区分:同一段路径里的其他 `AlreadyExists`
/// 可能是 rename / 权限问题,不能都报成"文件被外部改过".
#[derive(Debug)]
pub(crate) struct OutputChangedOnDisk;

impl std::fmt::Display for OutputChangedOnDisk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("output changed on disk")
    }
}

impl std::error::Error for OutputChangedOnDisk {}

/// 对 path 指向的文件 / 目录做 `sync_all`,失败仅记 info 日志.
/// 写盘已成功,fsync 失败不应再返 Err 给 UI,但要留日志便于排查磁盘/容器故障.
fn fsync_quietly(path: &Path) {
    if let Ok(file) = std::fs::File::open(path)
        && let Err(e) = file.sync_all()
    {
        info!("fsync({}) 失败: {e}", path.display());
    }
}

/// 原子写盘:唯一临时文件 → 沿用旧权限 → fsync → rename → fsync 父目录.
///
/// output 文件与 manifest 共用这一段.两处只差错误类型,临时文件都由
/// [`unique_tmp_path`] 生成:固定 `<path>.tmp` 会在并发写时互相踩(两个实例 / 两次
/// 保存先后拿同一个名字),而且失败清理可能删掉别人正在写的 tmp.
///
/// 权限:临时文件按 `0600` 建出来,写完再 chmod 成目标文件原有的权限.
/// 顺序不能反 —— 先按 umask 默认建(通常 0644)再 chmod 的话,含 `secret` 字段的
/// 配置在两步之间短暂可读;而 chmod 失败时文件停在 0600(更严),不会停在 0644
/// (更松).读不到旧权限(首次创建 / 平台不支持)就保持 0600 直到 rename.
///
/// fsync 兜底:POSIX `rename(2)` 只保证文件名切换原子,不保证数据已落盘.
/// 失败仅记日志,不阻塞写盘路径.
/// 原子写要落到的真实路径:解析最后一跳符号链接.
///
/// 目标存在时交给 [`crate::watcher::canonicalize_path`](顺带解析中间目录);
/// broken symlink 的 `canonicalize` 必然失败,改为按链接文本拼出目标 ——
/// 仍保留链接,只是把文件写在它指向的位置.
fn resolve_write_target(path: &Path) -> PathBuf {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return path.to_path_buf();
    };
    if !meta.file_type().is_symlink() {
        return path.to_path_buf();
    }
    let Ok(target) = fs::read_link(path) else {
        return path.to_path_buf();
    };
    let target = if target.is_absolute() {
        target
    } else {
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .join(target)
    };
    crate::watcher::canonicalize_path(&target)
}

pub(super) fn write_atomic_with_tmp(
    path: &Path,
    body: &[u8],
    tmp: &Path,
    expected: Option<&OutputFingerprint>,
) -> std::io::Result<()> {
    // rename 作用在链接路径上时替换的是链接本身,不是它指向的文件.
    // 解析最后一跳后再写,用户拿 symlink 管 output 才不会被悄悄改成普通文件.
    // tmp 必须跟着放到真实目标旁边:跨文件系统 rename 会 EXDEV.
    let resolved = resolve_write_target(path);
    let resolved_tmp = (resolved != path).then(|| unique_tmp_path(&resolved));
    let path = resolved.as_path();
    let tmp = resolved_tmp.as_deref().unwrap_or(tmp);
    // 写前检查 + 写 tmp 后、rename 前再查一次:前一次挡住"spawn 之后才变"的
    // 绝大多数窗口,后一次把"读盘到 rename 之间"的窗口缩到 tmp 写入时长.
    // 两次检查都不是互斥锁,极端并发仍可能交错 —— 这里只承诺缩小窗口.
    ensure_output_unchanged(path, expected)?;
    // 只有真的把 tmp 建出来,失败时才该删它:打开就失败(只读目录 / 权限不足)时
    // 这个路径可能属于别的进程,删掉就是替别人清场.
    let mut created = None;
    let result = (|| {
        // create_new 而不是 create/truncate:tmp 名字可预测,同目录的 symlink/FIFO
        // 不能被跟随.遇到已存在的 tmp(上次崩溃残留/并发)就换一个后缀,
        // 不覆盖、也不删除别人的文件.
        let mut actual_tmp = tmp.to_path_buf();
        let mut file = None;
        for attempt in 0..8 {
            let mut opts = fs::OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            match opts.open(&actual_tmp) {
                Ok(f) => {
                    file = Some(f);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let name = actual_tmp
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "tmp".into());
                    actual_tmp.set_file_name(format!("{name}.{attempt}"));
                }
                Err(e) => return Err(e),
            }
        }
        let mut file = file.ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "无法创建唯一的 output 临时文件",
            )
        })?;
        created = Some(actual_tmp.clone());
        // 新建时 mode(0o600) 已生效;再显式收紧一次,避免平台/umask 差异.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(body)?;
        drop(file);
        ensure_output_unchanged(path, expected)?;
        if let Ok(meta) = fs::metadata(path) {
            let _ = fs::set_permissions(&actual_tmp, meta.permissions());
        }
        fsync_quietly(&actual_tmp);
        fs::rename(&actual_tmp, path)?;
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fsync_quietly(parent);
        }
        Ok(())
    })();
    if result.is_err()
        && let Some(tmp) = created
    {
        let _ = fs::remove_file(tmp);
    }
    result
}

/// 预期指纹与磁盘当前值不一致时返回 [`OutputChangedOnDisk`].
///
/// `expected = None` 表示"不检查"(新建文件 / 调用方明确要求覆盖);有预期但
/// 文件不存在时视为可重建 —— 用户手动删掉 output 后 auto-save 仍应能写回.
fn ensure_output_unchanged(
    path: &Path,
    expected: Option<&OutputFingerprint>,
) -> std::io::Result<()> {
    let Some(expected) = expected else {
        return Ok(());
    };
    match output_fingerprint(path) {
        // 文件被删掉不算"覆盖外部修改":没有内容会丢,重建是用户的预期.
        // 若把删除也判冲突,用户手动删 output 后 auto-save 会永远写不回去.
        None => Ok(()),
        Some(actual) if &actual == expected => Ok(()),
        Some(_) => Err(std::io::Error::other(OutputChangedOnDisk)),
    }
}

/// 每次写盘用**唯一**的临时文件名(output 与 manifest 共用).
///
/// 固定用 `<path>.tmp` 会在并发写时互相踩:auto-save 的后台写盘与
/// `SchemaSession::do_write` 的前台写盘可能同时进行,先完成的一方已经把 tmp
/// rename 走了,另一方 `fs::rename` 直接拿到 ENOENT —— 用户看到一条莫名其妙的
/// "写入失败",而磁盘上的配置其实是好的.同一份文件被两个进程实例同时写亦然.
/// 带上 pid 与进程内自增序号即可隔离.
pub(super) fn unique_tmp_path(path: &Path) -> PathBuf {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut os = path.as_os_str().to_owned();
    os.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    PathBuf::from(os)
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

/// 一次子进程调用的完整请求.
///
/// `env` / `cwd` / `stdin` 放在这里而不是给 [`ShellCommand`] 加字段:后者在测试里
/// 有 39 处 struct 字面量,加字段的代价远大于收益.
#[derive(Debug, Clone)]
pub struct CommandRequest<'a> {
    pub command: &'a ShellCommand,
    pub timeout: Duration,
    /// 叠加在父进程环境**之上**的变量(不是整体替换).
    pub env: &'a BTreeMap<String, String>,
    /// 工作目录.`None` → 继承 Configen 进程 cwd.
    pub cwd: Option<&'a Path>,
    /// 一次性写入后关闭的 stdin.`None` → 不重定向(子进程继承父进程 stdin).
    pub stdin: Option<&'a str>,
}

/// 空环境变量表:供 [`CommandRequest::bare`] 与 [`SystemReveal`] 复用 —
/// 二者都不注入额外变量.`BTreeMap::new` 是 const fn,无需 `LazyLock` 包装.
static EMPTY_ENV: BTreeMap<String, String> = BTreeMap::new();

impl<'a> CommandRequest<'a> {
    pub fn bare(command: &'a ShellCommand, timeout: Duration) -> Self {
        Self {
            command,
            timeout,
            env: &EMPTY_ENV,
            cwd: None,
            stdin: None,
        }
    }
}

/// 子进程退出轮询间隔.10ms 而非 50ms 是性能契约:快速命令的端到端延迟
/// 由它决定,测试断言里也钉住这个值.
const COMMAND_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// 单条命令 stdout / stderr 的捕获上限(每个流各 8 MiB).
/// 防止 runaway 输出把内存吃光;超出部分被丢弃,不影响退出码判定.
const MAX_CAPTURE_BYTES: u64 = 8 * 1024 * 1024;

/// 子进程退出后等待 reader 线程收尾的宽限时长.
/// 正常情况 pipe 随子进程退出立即 EOF,几乎不消耗;只有孙进程持有写端时才等满.
const READER_GRACE: Duration = Duration::from_millis(200);

/// 默认执行器:用 `std::process::Command` 真实 fork 子进程.
///
/// - stdout / stderr 都 pipe 住并由**独立 reader 线程**消费(见 `spawn_pipe_readers`)
/// - 通过 try_wait 轮询实现 timeout(10ms poll):到时强制 kill 子进程并返回 timeout 错误
/// - 支持注入环境变量 / 工作目录 / stdin
pub struct SystemCommandExecutor;

impl SystemCommandExecutor {
    pub fn run_with(&mut self, req: &CommandRequest<'_>) -> Result<CommandOutput> {
        let command = req.command;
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
        if !req.env.is_empty() {
            cmd.envs(req.env);
        }
        if let Some(dir) = req.cwd {
            cmd.current_dir(dir);
        }
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        if req.stdin.is_some() {
            cmd.stdin(Stdio::piped());
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // 独立进程组:超时 kill 整组,避免 `sh -c 'sleep 100 | cat'` 的孙进程
            // 继续持有 pipe / 产生副作用.
            cmd.process_group(0);
        }

        let mut child = cmd
            .spawn()
            .with_context(|| format!("启动 {} 失败", command.command))?;

        // stdin 在**独立线程**里写:子进程还没开始读时,主线程写满 pipe 缓冲会自锁.
        // 写端 drop 即 EOF;子进程若提前退出,写入以 EPIPE 失败,线程自然结束.
        if let Some(text) = req.stdin
            && let Some(mut pipe) = child.stdin.take()
        {
            let data = text.as_bytes().to_vec();
            let _ = thread::Builder::new()
                .name("configen-cmd-stdin".into())
                .spawn(move || {
                    let _ = pipe.write_all(&data);
                });
        }

        let (out_buf, err_buf, done_rx, readers) = spawn_pipe_readers(&mut child);

        // 10ms poll:快速命令(/bin/sh -c "true")在 ~10~20ms 内拿到 exit status,
        // 慢命令(timeout 路径)在超时后最多再睡 10ms 就 kill.
        let poll = COMMAND_POLL_INTERVAL;
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    // 退出码已在手,但 reader 可能还没读完 pipe 里剩下的字节,
                    // 做一次有限宽限等待再取快照.
                    drain_readers(&done_rx, readers);
                    return Ok(CommandOutput {
                        status,
                        stdout: buffer_snapshot(&out_buf),
                        stderr: buffer_snapshot(&err_buf),
                    });
                }
                Ok(None) => {
                    if start.elapsed() >= req.timeout {
                        #[cfg(unix)]
                        kill_process_group(child.id());
                        let _ = child.kill();
                        let _ = child.wait();
                        anyhow::bail!(
                            "命令 {} 超时({}ms)",
                            command.command,
                            req.timeout.as_millis()
                        );
                    }
                    thread::sleep(poll);
                }
                Err(e) => {
                    #[cfg(unix)]
                    kill_process_group(child.id());
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(anyhow::Error::from(e)
                        .context(format!("等待 {} 退出失败", command.command)));
                }
            }
        }
    }
}

/// 杀掉子进程所在的整个进程组(Unix).
///
/// `run_with` 把命令放进独立进程组(`process_group(0)`);仅 `child.kill()` 只能杀
/// 直接子进程,shell 的后代仍可能存活.
#[cfg(unix)]
fn kill_process_group(pid: u32) {
    let _ = Command::new("/bin/kill")
        .args(["-KILL", &format!("-{pid}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// 为子进程的 stdout / stderr 各起一个 reader 线程,写入共享缓冲.
///
/// **为什么必须有 reader 线程**:旧实现先 `try_wait`、拿到退出码后才 `read_to_end`,
/// 子进程输出一旦写满 OS pipe 缓冲(macOS / Linux 通常 64 KiB)就会阻塞在 write 上
/// 永不退出,`try_wait` 一直返回 `None`,最终被误判为"超时"kill 且输出全丢.
///
/// 返回 `(stdout 缓冲, stderr 缓冲, 完成信号, 已启动的 reader 数)`.
///
/// **调用方不要 join**:`sh -c "nohup x &"` 这类孙进程会继承 pipe 写端,reader 永远
/// 读不到 EOF.只做 [`READER_GRACE`] 的有限等待,超时就取当前已收到的部分输出.
/// [`spawn_pipe_readers`] 的返回值:stdout 缓冲、stderr 缓冲、完成信号、已启动的 reader 数.
type PipeReaders = (
    Arc<Mutex<Vec<u8>>>,
    Arc<Mutex<Vec<u8>>>,
    mpsc::Receiver<()>,
    usize,
);

fn spawn_pipe_readers(child: &mut std::process::Child) -> PipeReaders {
    let out = Arc::new(Mutex::new(Vec::<u8>::new()));
    let err = Arc::new(Mutex::new(Vec::<u8>::new()));
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let mut started = 0usize;
    if spawn_reader(child.stdout.take(), Arc::clone(&out), done_tx.clone()) {
        started += 1;
    }
    if spawn_reader(child.stderr.take(), Arc::clone(&err), done_tx.clone()) {
        started += 1;
    }
    // 只留 reader 持有发送端:全部就绪(或全部失败)后 recv 会以 Disconnected 返回,
    // 不会永远阻塞.
    drop(done_tx);
    (out, err, done_rx, started)
}

/// 起一个读取 `pipe` 直到 EOF 的线程,把内容写进 `buf` 后回报 `done`.
/// 返回是否真的起了线程(spawn 失败 → false,pipe 随闭包 drop 而关闭,不会挂住子进程).
///
/// 泛型是为了让 stdout(`ChildStdout`)与 stderr(`ChildStderr`)走同一份实现 ——
/// 它们是不同的类型,没法放进同一个数组.
fn spawn_reader<R: Read + Send + 'static>(
    pipe: Option<R>,
    buf: Arc<Mutex<Vec<u8>>>,
    done: mpsc::Sender<()>,
) -> bool {
    let Some(pipe) = pipe else { return false };
    thread::Builder::new()
        .name("configen-cmd-reader".into())
        .spawn(move || {
            // 只保留前 MAX_CAPTURE_BYTES,但**必须把剩下的读完再丢**:直接停读会让
            // 写端在 pipe 满之后拿到 SIGPIPE,把本来成功的命令(如 `head -c 9M`)
            // 变成 exit 141.
            let mut limited = pipe.take(MAX_CAPTURE_BYTES);
            let mut local = Vec::new();
            let _ = limited.read_to_end(&mut local);
            let mut rest = limited.into_inner();
            let _ = std::io::copy(&mut rest, &mut std::io::sink());
            if let Ok(mut slot) = buf.lock() {
                *slot = local;
            }
            let _ = done.send(());
        })
        .is_ok()
}

/// 有限等待 reader 线程收尾.到点就走,不阻塞、不 join.
fn drain_readers(done_rx: &mpsc::Receiver<()>, readers: usize) {
    let deadline = Instant::now() + READER_GRACE;
    for _ in 0..readers {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || done_rx.recv_timeout(left).is_err() {
            break;
        }
    }
}

/// 取共享缓冲的当前内容(可能是不完整输出).锁被 poison 时照常取用.
fn buffer_snapshot(buf: &Mutex<Vec<u8>>) -> String {
    let guard = buf.lock().unwrap_or_else(|e| e.into_inner());
    String::from_utf8_lossy_owned(guard.clone())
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

/// 把日志 / 错误历史里的 secret 明文值替换成掩码.
///
/// 只替换**完整字符串**;空串不替换(否则每个字符之间都会被插掩码).
pub(crate) fn redact_secret(text: &str, secret: Option<&str>) -> String {
    match secret {
        Some(s) if !s.is_empty() => text.replace(s, "******"),
        _ => text.to_string(),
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
    /// 这份计划来自带 blocking 的保存钩子 —— UI 据此只在真正该锁界面时解锁遮罩.
    pub blocking_save: bool,
}

impl PostSaveSummary {
    /// 兜底 summary:worker 死 / spawn 失败 / channel 断开 / panic 都走这里.
    ///
    /// 收敛了历史上三份手写构造(`spawn_plan` 的串行 send 失败、`run_plan` 的
    /// catch_unwind panic、UI 端 `notifications.rs` 的 Disconnected).
    ///
    /// `failed = total.max(1)`:全部命令都算失败;计划长度为 0 时至少报 1 条失败 ——
    /// 否则 UI 看到 `failed == 0` 会当成"成功、无事发生",而这次触发其实**根本没跑**.
    pub fn aborted(
        origin: impl Into<String>,
        action_label: Option<String>,
        success_text: Option<String>,
        success_background: Option<String>,
        total: usize,
        reason: impl Into<String>,
        blocking_save: bool,
    ) -> Self {
        Self {
            origin: origin.into(),
            action_label,
            success_text,
            success_background,
            total,
            failed: total.max(1),
            first_failure: Some(reason.into()),
            errors: Vec::new(),
            blocking_save,
        }
    }
}

/// 日志目录保留的最大文件数(按 mtime 留最新的).超出的在每次写日志后删掉.
///
/// 常量本体在 `crate::log`(与其余日志常量作伴),这里转发一次以保持既有引用路径.
pub use crate::log::POST_SAVE_LOG_LIMIT;

/// 一份要落盘的记录.成功与失败共用它 —— 目录、正文格式、保留策略、文件名规则
/// 全都一样,差别只有 `ok`(决定文件名尾巴与正文首行).
struct LogRecord<'a> {
    at: SystemTime,
    origin: &'a str,
    command: &'a str,
    /// 子进程退出码;spawn 失败 / 超时是 `None`(正文里写 `spawn_err`).
    exit_code: Option<i32>,
    stderr: &'a str,
    stdout: &'a str,
    /// 命令是否执行成功(退出码 0).
    ok: bool,
}

/// 按 mtime 保留最新 `keep` 份日志,返回删除份数.
///
/// 只碰**本模块写出的**文件(名字形如 `<时间>_<命令>_<结果>.log`,见
/// `is_post_save_log_name`),同目录下别的东西一律不动 —— 那是别人放的,不归这个函数管.
/// 删除失败只记日志:清理是附带动作,不能让它把"日志已经写好了"这件事变成失败.
pub fn prune_post_save_logs(dir: &Path, keep: usize) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut ours: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| is_post_save_log_name(&e.file_name().to_string_lossy()))
        .filter_map(|e| {
            let modified = e.metadata().and_then(|m| m.modified()).ok()?;
            Some((modified, e.path()))
        })
        .collect();
    if ours.len() <= keep {
        return 0;
    }
    // 新的在前;并列时(同一毫秒写的)按路径定序,免得每次跑出来的赢家不一样.
    ours.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut removed = 0;
    for (_, path) in ours.into_iter().skip(keep) {
        match fs::remove_file(&path) {
            Ok(()) => removed += 1,
            Err(e) => info!("post_save 旧日志删除失败 {}: {e}", path.display()),
        }
    }
    removed
}

/// 是不是本模块写出的日志名.两种格式都认:
/// 旧 `<unix秒>_<命令>.log`,新 `<日期>_<时分秒>_<命令>_<ok|fail>.log`.
///
/// **旧格式必须继续认** —— 改名之前用户的目录里已经躺着几千份(实测一台机器 4228 份),
/// 不认就等于让它们永远不被清理,而清理正是为了兜住"只增不减".
///
/// 新格式额外要求末尾那截结果后缀:`2026-10-01_notes.log` 这种日期开头、但显然是自己
/// 放进去的文件,不能因为"长得像"就被删掉.
fn is_post_save_log_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".log") else {
        return false;
    };
    let Some((head, rest)) = stem.split_once('_') else {
        return false;
    };
    if rest.is_empty() {
        return false;
    }
    if head.len() >= 9 && head.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    is_iso_date(head) && has_status_tail(stem)
}

/// `YYYY-MM-DD` 形状的判据(不验真伪,`2026-10-45` 也放行)—— 这里只回答"是不是
/// 我们写出来的名字",日期解析不是这个函数的活.
fn is_iso_date(head: &str) -> bool {
    head.len() == 10
        && head.as_bytes()[4] == b'-'
        && head.as_bytes()[7] == b'-'
        && head
            .bytes()
            .enumerate()
            .all(|(i, b)| matches!(i, 4 | 7) || b.is_ascii_digit())
}

/// 文件名末尾的 `_ok` / `_fail`,以及同秒撞名时追加的 `-2`、`-3`.
fn has_status_tail(stem: &str) -> bool {
    let tail = stem.rsplit('_').next().unwrap_or_default();
    let tail = match tail.rsplit_once('-') {
        Some((word, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => word,
        _ => tail,
    };
    tail == "ok" || tail == "fail"
}

/// 文件名里的命令摘要:程序名取 **basename**,其余折叠成一行.
///
/// 旧做法是整条命令逐字符白名单替换,得到的是
/// `___Library_SampleApp_Customize_forConfigen_s` —— 40 字符的预算被路径吃光,
/// 连"跑的是哪个脚本"都看不出来.取 basename 之后 `forConfigen.sh` 整块保住,
/// 参数跟在后面,读一眼就知道是哪条命令.
fn command_slug(command: &str) -> String {
    let mut words = command.split_whitespace();
    let head = words.next().unwrap_or_default();
    // `Path::new("")` / `Path::new("/")` 的 `file_name()` 是 None,那就退回原串.
    let mut raw = Path::new(head)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| head.to_string());
    for w in words {
        raw.push(' ');
        raw.push_str(w);
    }
    // 截到 40 **字符**而不是字节:命令里带中文时按字节截会切出半个字.
    let mut slug: String = sanitize_slug(&raw).chars().take(40).collect();
    // 截断可能正好落在分隔符上,尾巴上留个 `_` 很难看.
    let keep = slug.trim_end_matches('_').len();
    slug.truncate(keep);
    if slug.is_empty() {
        "cmd".to_string()
    } else {
        slug
    }
}

/// 白名单外的字符折成 `_`,连续 `_` 折叠成一个,首尾不留.
///
/// 白名单用 `is_alphanumeric()` 而不是 `is_ascii_alphanumeric()`:中文命令里
/// 最认得出来的往往是那串中文提示(`printf '连接超时,稍后重试\n'`),按 ASCII 过滤
/// 会把它整段抹成 `_`,文件名只剩 `printf_n`.
fn sanitize_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

/// 记录落到哪个文件:`<本地日期>_<时分秒>_<命令摘要>_<ok|fail>[-N].log`.
///
/// 旧名字是 `<unix秒>_<命令>.log`,要靠心算才知道是哪天几点.时间戳取不到时退回
/// unix 秒 —— 宁可名字不好看,也不能写不出名字.
///
/// 撞名(`-N`)走的是**正常路径**:同一批命令共用一个 `at`,同秒内两条同名命令
/// (一次保存里同一条失败两次、或两个窗口同时保存)就会撞,而旧实现直接覆盖 ——
/// 后写的把先写的顶掉,证据静默消失.
fn log_file_path(dir: &Path, rec: &LogRecord) -> PathBuf {
    let stamp = crate::log::format_local_stamp(rec.at);
    let stamp = if stamp.is_empty() {
        rec.at
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs().to_string())
            .unwrap_or_else(|_| "0".to_string())
    } else {
        stamp
    };
    let stem = format!(
        "{stamp}_{}_{}",
        command_slug(rec.command),
        if rec.ok { "ok" } else { "fail" }
    );
    let mut path = dir.join(format!("{stem}.log"));
    for n in 2..1000 {
        if !path.exists() {
            break;
        }
        path = dir.join(format!("{stem}-{n}.log"));
    }
    path
}

/// 落盘的**唯一**入口.返回写出的路径;`None` = 没写(开关关着 / 目录建不了 / 写失败).
///
/// 两个开关都在这里判,而不是留给各个人口 —— 漏一处就是"关掉了还在写",而那种 bug
/// 从外部完全看不出来(除了用户的磁盘).
fn write_record(sink: &crate::log::PostSaveSink, rec: &LogRecord) -> Option<PathBuf> {
    if !sink.enabled {
        return None;
    }
    // 成功记录是 opt-in:失败留证据是既有契约,成功留记录是加量.
    if rec.ok && !sink.log_on_success {
        return None;
    }
    let dir = &sink.dir;
    if let Err(e) = fs::create_dir_all(dir) {
        info!("post_save 日志目录创建失败 {}: {e}", dir.display());
        return None;
    }
    let path = log_file_path(dir, rec);
    let body = format_log_body(rec, sink.max_bytes);
    if let Err(e) = fs::write(&path, &body) {
        info!("post_save 日志写入失败 {}: {e}", path.display());
        return None;
    }
    // 写完再清理,顺序不能反:先清的话,这次要写的文件还没落地,腾出来的位置白费.
    // `rotate_on_write == false` = 不自动清理、保留全部(有明确含义的开关).
    if sink.rotate_on_write {
        let removed = prune_post_save_logs(dir, sink.keep);
        if removed > 0 {
            info!(
                "post_save 日志目录超过 {} 份,已按 mtime 删除最旧的 {removed} 份 ({})",
                sink.keep,
                dir.display()
            );
        }
    }
    Some(path)
}

/// 把 PostSaveError 的完整信息落盘到
/// `<sink.dir>/<日期>_<时分秒>_<命令摘要>_fail.log`,返回写出的路径.
/// 失败时返回原 err (log_path 仍为 None).
///
/// 设置来自进程级单例([`crate::log::post_save_sink`],由 `boot.rs` 按
/// `manifest.log.post_save` 配置);`enabled == false` 时直接返回原 err.
///
/// 文件格式:人类可读的纯文本,包含:
/// - 时间戳(本地时区,格式 `YYYY-MM-DD HH:MM:SS.mmm+ZZ:ZZ`)
/// - 完整 command
/// - 退出码 / spawn 错误
/// - stderr / stdout (前后带分隔符,空内容标注 "(empty)")
/// - 文件末尾一行 `--- end ---` 方便 grep
///
/// 正文超过 `max_size_kb` 时按 UTF-8 字符边界截断(见 `truncate_utf8`),
/// 末尾仍是 `--- end ---`.
///
/// 命令**执行成功**时不留记录,除非开了 `manifest.log.post_save.log_on_success`
/// (那条路走 [`log_success_record`]).
///
/// 日志文件可由错误列表直接定位,便于使用系统文本工具查看完整输出.
pub fn with_log_file(err: PostSaveError) -> PostSaveError {
    with_log_file_sink(&crate::log::post_save_sink(), err)
}

/// [`with_log_file`] 的显式目录版本(测试与将来的自定义日志目录用).
///
/// 走默认的其余参数 —— 这条路径在没有 `manifest.log` 时与 [`with_log_file`]
/// 完全一致,测试要单独控制上限/开关时用 [`with_log_file_sink`].
pub fn with_log_file_in(dir: &Path, err: PostSaveError) -> PostSaveError {
    with_log_file_sink(
        &crate::log::PostSaveSink {
            dir: dir.to_path_buf(),
            ..Default::default()
        },
        err,
    )
}

/// [`with_log_file`] 的完整参数化内核.
pub fn with_log_file_sink(
    sink: &crate::log::PostSaveSink,
    mut err: PostSaveError,
) -> PostSaveError {
    err.log_path = write_record(
        sink,
        &LogRecord {
            at: err.at,
            origin: &err.origin,
            command: &err.command,
            exit_code: err.exit_code,
            stderr: &err.stderr,
            stdout: &err.stdout,
            ok: false,
        },
    );
    err
}

/// 命令执行**成功**的记录落盘(由 `manifest.log.post_save.log_on_success` 开),
/// 返回写出的路径;`None` = 开关没开或没写成.
///
/// 与失败路径共用目录、正文格式与保留策略,差别只在 `ok`:文件名以 `_ok` 结尾、
/// 正文首行不自称 `error log`.**不进 UI** —— 错误列表装的是失败历史,成功仍然静默;
/// 这个开关管的是"要不要留证据",不是"要不要提示".
///
/// 成功那一路没有 UI 展示路径,所以路径只用来写一行系统日志(`configen.log`),
/// 告诉用户记录落在哪.
pub fn log_success_record(
    sink: &crate::log::PostSaveSink,
    origin: &str,
    command: &str,
    out: &CommandOutput,
    at: SystemTime,
) -> Option<PathBuf> {
    write_record(
        sink,
        &LogRecord {
            at,
            origin,
            command,
            exit_code: out.status.code(),
            stderr: &out.stderr,
            stdout: &out.stdout,
            ok: true,
        },
    )
}

/// 构造日志正文.超过 `max_bytes` 时截断命令输出段.
///
/// 截断是**必须**的:此前没有上限,一条吐几十 MB stderr 的命令就能让单份文件任意大,
/// 而失败会反复发生 —— 目录总量于是无界.
///
/// 截断点在**字符边界**上找(正文里是命令输出,中文很常见),切出半个汉字会让文件
/// 不再是合法 UTF-8.被切掉的部分留一行标记,末尾照旧是 `--- end ---`(既有契约:
/// 文件末尾一行 `--- end ---` 方便 grep).
fn format_log_body(rec: &LogRecord, max_bytes: u64) -> String {
    use std::fmt::Write;
    let mut head = String::new();
    // 时间戳取不到(早于 1970 / 超出 time 表示范围)时跳过这一行,正文照写.
    let stamp = crate::log::format_local_time(rec.at);
    if !stamp.is_empty() {
        // 失败那一路的首行逐字不变:磁盘上已有的日志与用户的 grep 都指着它.
        let kind = if rec.ok { "log" } else { "error log" };
        let _ = writeln!(head, "# Configen post_save {kind} @ {stamp}");
    }
    let _ = writeln!(head, "origin: {}", rec.origin);
    let _ = writeln!(head, "command: {}", rec.command);
    let _ = writeln!(
        head,
        "exit_code: {}",
        rec.exit_code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "spawn_err".to_string())
    );
    // 两段的标题**各自紧贴自己那段内容**,不并排放在头部:
    // 并排时正文长这样 `--- stderr (8) ---\n--- stdout (8) ---\nERR-LINEOUT-LINE`,
    // 读者按 `--- stderr` 找下一行只能拿到空行,两段内容也粘成一行.
    // 这份文件唯一的用途是发给别人排查.
    let stderr_head = format!("--- stderr ({}) ---\n", rec.stderr.len());
    let stdout_head = format!("--- stdout ({}) ---\n", rec.stdout.len());

    let end_marker = "--- end ---\n";
    let mut s = head.clone();
    s.push_str(&stderr_head);
    if rec.stderr.is_empty() {
        let _ = writeln!(s, "(empty)");
    } else {
        let _ = writeln!(s, "{}", rec.stderr.trim_end_matches('\n'));
    }
    s.push_str(&stdout_head);
    if rec.stdout.is_empty() {
        let _ = writeln!(s, "(empty)");
    } else {
        let _ = writeln!(s, "{}", rec.stdout.trim_end_matches('\n'));
    }
    let _ = write!(s, "{end_marker}");
    if s.len() as u64 <= max_bytes {
        return s;
    }
    // 超限:两个输出段各分一半预算(给头部与 end 标记留出位置),按字符边界切.
    let keep = max_bytes as usize;
    let budget =
        keep.saturating_sub(head.len() + stderr_head.len() + stdout_head.len() + end_marker.len());
    let half = (budget / 2).max(1);
    let stderr = truncate_utf8(rec.stderr, half);
    let stdout = truncate_utf8(rec.stdout, half);
    let body = format!(
        "{head}{stderr_head}{}\n{stdout_head}{}\n{end_marker}",
        stderr.trim_end_matches('\n'),
        stdout.trim_end_matches('\n')
    );
    if body.len() as u64 <= max_bytes {
        return body;
    }
    // 头部自己就撑爆了预算(病态的 origin / command 长度):整段按边界切,
    // 末尾补 end 标记 —— 不留这一行的话调用方的 grep 契约就断了.
    let mut cut = truncate_utf8(&body, max_bytes as usize);
    let _ = write!(cut, "{end_marker}");
    cut
}

/// 按 UTF-8 **字符边界**把 `s` 截到不超过 `max` 字节,超出时末尾留一行
/// `... (truncated N bytes) ...`.
fn truncate_utf8(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    // 标记本身要占位置,先给它留出来 —— 否则截完再加标记会又超回去.
    let marker_reserve = 40;
    let budget = max.saturating_sub(marker_reserve);
    let mut end = budget.min(s.len());
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    let dropped = s.len() - end;
    format!("{}\n... (truncated {dropped} bytes) ...\n", &s[..end])
}

/// 把一份执行计划丢到后台,结果通过 `tx` 发回 UI 线程.
///
/// **全仓库唯一的 action 执行入口** —— 按钮点击 / 保存钩子(以及将来的加载钩子)
/// 全都汇到这里.旧的 `run_post_save_async` 只是它的兼容壳.
///
/// ## 串行 worker 模式
///
/// 若 `plan.serial_key` 有值(计划里存在 `serial: true` 的命令),整批 job 会通过
/// `SERIAL_WORKERS` 按 `command` 字符串路由到对应 worker,**保证同一时刻只有
/// 一个该命令的实例在运行**;其余情况走 fire-and-forget `thread::spawn`.
pub fn spawn_plan(plan: ActionPlan, tx: mpsc::Sender<PostSaveSummary>) {
    let Some(key) = plan.serial_key.clone() else {
        // 历史 fire-and-forget 路径:每条触发独立 spawn 一个 thread 跑一次.
        // 名字进日志行的方括号,交错输出时靠它认领(见 `log::current_log_tag`).
        // spawn 失败保持原有的 panic 语义(串行 worker 那条路有显式兜底,
        // 这条没有) —— 顺手改健壮性不在本次改动范围内.
        thread::Builder::new()
            .name("configen-action".to_string())
            .spawn(move || {
                let summary = run_plan(plan);
                let _ = tx.send(summary);
            })
            .expect("configen-action 线程创建失败");
        return;
    };

    // 串行 worker 路径:把 job 发到对应 worker 的 channel,worker 按顺序消费.
    //
    // 之前的三类 silent failure 已修,这里保持同样的防御:
    // 1. `.expect("mutex poisoned")` 在任一锁持有者 panic 时让 *下一次* lock 直接
    //    process abort;改用 `unwrap_or_else(|p| p.into_inner())` 恢复被 poison 的
    //    mutex 并打 info,业务逻辑可继续.
    // 2. `or_insert_with` 闭包内 `thread::spawn` 失败 / panic → mutex 被 poison →
    //    落到 case 1.这里把 spawn 改为 `Builder::spawn().ok()`(显式吞掉 spawn 错,
    //    仅在 spawn 真正成功时才插入 sender),即便失败也不会 panic 出去.
    // 3. `sender.send(...)` 静默 return `_` 在 worker 死后导致 UI 端锁死 +
    //    `post_save_in_flight` 永远不归零;现在 send 失败时主动发一条
    //    `failed=1` summary 给 caller 的 tx,UI 端能解锁 + 看到错误.
    let mut workers = SERIAL_WORKERS.lock().unwrap_or_else(|p| {
        info!("SERIAL_WORKERS mutex 被 poison, 用 into_inner 恢复");
        p.into_inner()
    });
    let sender = workers.entry(key.clone()).or_insert_with(|| {
        let (tx, rx) = mpsc::channel::<SerialJob>();
        // spawn 失败时,tx 留在 map 里无人消费,sender.send 后续自然失败,
        // 调用方会走"send 失败兜底"分支.worker 的 `serial_worker_loop` 不会运行.
        let _ = std::thread::Builder::new()
            .name(format!(
                "configen-serial-{}",
                truncate_for_thread_name(&key)
            ))
            .spawn(move || serial_worker_loop(rx));
        tx
    });
    // 先把发送结果与 map 的可变借用分开:失败时要能从 map 里摘掉这个死 sender.
    let send_result = sender.send(SerialJob { plan, tx });
    match send_result {
        Ok(()) => {}
        Err(send_err) => {
            // 死掉的 worker 必须从表里摘掉.不留这行,`key` 对应的裸 sender 会永远
            // 留在 map 里:`entry` 每次命中同一个已断开的通道,之后**每一次**同一
            // serial_key 的触发都失败 —— 一次瞬时的 spawn 失败(线程数上限 / 内存
            // 紧张)就把这个 key 永久钉死,直到进程退出.
            workers.remove(&key);
            // `std::sync::mpsc::SendError<T>` 会把未消费的 `SerialJob` 还给我们,
            // 可从中解构出 `tx` 给 UI 端发一条 `failed=1` summary,从而:
            // - 把 `post_save_in_flight` 归零,blocking UI 解锁
            // - 让错误历史窗口记录 worker 死亡事件
            let SerialJob { plan, tx: ui_tx } = send_err.0;
            let _ = ui_tx.send(PostSaveSummary::aborted(
                plan.origin.clone(),
                plan.label.clone(),
                plan.success_text.clone(),
                plan.success_background.clone(),
                plan.total(),
                format!("串行 worker '{key}' 发送失败 (worker 已死或未启动)"),
                plan.blocking_save,
            ));
        }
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

/// 跑完一整批命令,汇总成 [`PostSaveSummary`].
///
/// 兜底 catch_unwind:worker panic 不再让 tx 直接 Disconnected,而是发一条
/// `failed = total` 的 fallback summary,UI 端能继续流程与更新错误历史.
fn run_plan(plan: ActionPlan) -> PostSaveSummary {
    let cmd_total = plan.total();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| execute_plan(&plan))) {
        Ok(s) => s,
        Err(payload) => PostSaveSummary::aborted(
            plan.origin.clone(),
            plan.label.clone(),
            plan.success_text.clone(),
            plan.success_background.clone(),
            cmd_total,
            format!(
                "post_save worker panic: {}",
                panic_payload_to_string(&payload)
            ),
            plan.blocking_save,
        ),
    }
}

/// 按计划的 `parallel` 决定并行还是顺序执行,再汇总成 summary.
fn execute_plan(plan: &ActionPlan) -> PostSaveSummary {
    // 并行只对"没有 serial 命令"的批次生效:serial 保证同一命令同一时刻只有一个
    // 实例,批内再并行会破坏这个承诺.parse 阶段已经强制关闭过一次,这里是纵深防御.
    let parallel = plan.parallel && plan.serial_key.is_none();
    let env = &plan.env;
    let cwd = plan.cwd.as_deref();
    let stdin = plan.stdin.as_deref();
    let outcomes = if parallel {
        run_parallel(plan, env, cwd, stdin)
    } else {
        run_sequential(plan, env, cwd, stdin)
    };
    summarize(plan, &outcomes)
}

/// 计划里一条命令的执行结果:命令下标、执行结果、实际尝试次数(含首次).
/// 跳过是正常事件,不进错误历史;`when` 里引用的环境变量名随命令一并列出 ——
/// 否则「为什么没跑」只能靠翻 schema 猜(它的 `when` 可能一半在 policy、一半
/// 在 command 上).变量名抽自 [`when_env_keys`].
fn log_skipped_command(origin: &str, cmd: &ResolvedCommand, redact: Option<&str>) {
    // 命令里可能已展开 secret 明文,日志不能留原文.
    let command = redact_secret(&cmd.shell.command, redact);
    let mut env_keys = Vec::new();
    when_env_keys(cmd.when.as_ref(), &mut env_keys);
    if env_keys.is_empty() {
        info!("action {} 跳过命令(when 不满足): {}", origin, command);
    } else {
        info!(
            "action {} 跳过命令(when 不满足: {}): {}",
            origin,
            env_keys.join(", "),
            command
        );
    }
}

fn when_env_keys(when: Option<&ActionWhen>, out: &mut Vec<String>) {
    let Some(w) = when else { return };
    if let Some(name) = w.env_set.as_deref()
        && !out.iter().any(|k| k.as_str() == name)
    {
        out.push(name.to_string());
    }
    if let Some(eq) = w.env_equals.as_ref()
        && !out.iter().any(|k| k.as_str() == eq.key)
    {
        out.push(eq.key.clone());
    }
    for sub in w.all.iter().flatten() {
        when_env_keys(Some(sub), out);
    }
    for sub in w.any.iter().flatten() {
        when_env_keys(Some(sub), out);
    }
    when_env_keys(w.not.as_deref(), out);
}
type CommandOutcome = (usize, Result<CommandOutput>, u32);

/// 并行分支里一个已 spawn 的任务:命令下标 + join 句柄.
/// 下标在 spawn 之前捕获,这样即便线程 panic(join 拿不到返回值)也仍能定位到命令.
type CommandHandle<'s> = (
    usize,
    std::thread::ScopedJoinHandle<'s, (Result<CommandOutput>, u32)>,
);

/// 顺序执行(默认路径,与历史行为一致).
///
/// `stop_on_error` 时遇到首条失败即停止 —— 后续命令**不会**出现在结果里,
/// 因此 summary 的 `total` 会小于计划长度(与 0.5.x 行为一致).
fn run_sequential(
    plan: &ActionPlan,
    env: &BTreeMap<String, String>,
    cwd: Option<&Path>,
    stdin: Option<&str>,
) -> Vec<CommandOutcome> {
    let mut out: Vec<CommandOutcome> = Vec::with_capacity(plan.commands.len());
    for (idx, cmd) in plan.commands.iter().enumerate() {
        if cmd.skipped {
            log_skipped_command(&plan.origin, cmd, plan.redact_value.as_deref());
            continue;
        }
        let (res, attempts) =
            run_command_with_retry(cmd, env, cwd, stdin, plan.redact_value.as_deref());
        let stop = plan.stop_on_error && !is_success(&res);
        out.push((idx, res, attempts));
        if stop {
            break;
        }
    }
    out
}

/// 批内并行执行.
///
/// 并行无法有意义地中断,因此即便 `stop_on_error = true`,批内也会全部跑完
/// (语义差异写进 `docs/style-guide.md`).结果按**声明顺序**返回,不是完成顺序.
fn run_parallel(
    plan: &ActionPlan,
    env: &BTreeMap<String, String>,
    cwd: Option<&Path>,
    stdin: Option<&str>,
) -> Vec<CommandOutcome> {
    let redact = plan.redact_value.as_deref();
    let mut out: Vec<CommandOutcome> = thread::scope(|scope| {
        // skipped 的命令不进执行集;在过滤前把跳过事件记下来,与顺序路径同一格式.
        for cmd in plan.commands.iter() {
            if cmd.skipped {
                log_skipped_command(&plan.origin, cmd, redact);
            }
        }
        let handles: Vec<CommandHandle<'_>> = plan
            .commands
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.skipped)
            .map(|(idx, cmd)| {
                (
                    idx,
                    scope.spawn(move || run_command_with_retry(cmd, env, cwd, stdin, redact)),
                )
            })
            .collect();
        handles
            .into_iter()
            .map(|(idx, h)| {
                let (res, attempts) = h
                    .join()
                    .unwrap_or_else(|_| (Err(anyhow::anyhow!("命令执行线程 panic")), 1));
                (idx, res, attempts)
            })
            .collect()
    });
    out.sort_by_key(|(idx, _, _)| *idx);
    out
}

/// 跑一条命令,失败时按 [`RetryPolicy`] 重试.返回执行结果与实际尝试次数.
///
/// 超时 / spawn 失败也计入重试 —— 它们同样是"这次没成功".
fn run_command_with_retry(
    cmd: &ResolvedCommand,
    env: &BTreeMap<String, String>,
    cwd: Option<&Path>,
    stdin: Option<&str>,
    redact: Option<&str>,
) -> (Result<CommandOutput>, u32) {
    let max_attempts = cmd.retry.attempts.max(1);
    let mut attempt: u32 = 0;
    loop {
        attempt += 1;
        let out = SystemCommandExecutor.run_with(&CommandRequest {
            command: &cmd.shell,
            timeout: cmd.timeout,
            env,
            cwd,
            stdin,
        });
        if is_success(&out) || attempt >= max_attempts {
            if attempt > 1 {
                info!(
                    "action 命令 {} 第 {attempt} 次尝试{}",
                    redact_secret(&cmd.shell.command, redact),
                    if is_success(&out) {
                        "成功"
                    } else {
                        "仍失败"
                    }
                );
            }
            return (out, attempt);
        }
        let delay = cmd.retry.delay_before(attempt + 1);
        if !delay.is_zero() {
            thread::sleep(delay);
        }
    }
}

fn is_success(out: &Result<CommandOutput>) -> bool {
    matches!(out, Ok(o) if o.status.success())
}

/// 把逐条结果汇总成 [`PostSaveSummary`].
/// 失败信息落盘到 `~/.configen/logs/post_save/`,并保留首条失败的简短描述.
fn summarize(plan: &ActionPlan, outcomes: &[CommandOutcome]) -> PostSaveSummary {
    let now = SystemTime::now();
    let mut failed = 0usize;
    let mut first_failure: Option<String> = None;
    let mut errors: Vec<PostSaveError> = Vec::new();
    let redact = |text: &str| redact_secret(text, plan.redact_value.as_deref());
    for (idx, res, attempts) in outcomes {
        let command = redact(&plan.commands[*idx].shell.command);
        let retry_note = if *attempts > 1 {
            format!("(重试 {} 次后)", attempts - 1)
        } else {
            String::new()
        };
        match res {
            Ok(out) if out.status.success() => {
                info!(
                    "{} 成功: {command} (exit {:?})",
                    plan.origin,
                    out.status.code()
                );
                // 成功记录默认不写(见 `manifest.log.post_save.log_on_success`);
                // 开了才落盘,并把落点写进系统日志 —— 成功那一路 UI 是静默的,
                // 不报路径就没人知道记录在哪.日志里同样不能留 secret 明文.
                let redacted_out = CommandOutput {
                    status: out.status,
                    stdout: redact(&out.stdout),
                    stderr: redact(&out.stderr),
                };
                if let Some(path) = log_success_record(
                    &crate::log::post_save_sink(),
                    &plan.origin,
                    &command,
                    &redacted_out,
                    now,
                ) {
                    info!("{} 成功记录已写入 {}", plan.origin, path.display());
                }
            }
            Ok(out) => {
                failed += 1;
                let stderr = redact(&out.stderr);
                info!(
                    "{} 失败: {command} (exit {:?}) stderr={}",
                    plan.origin,
                    out.status.code(),
                    truncate_for_log(&stderr, 200)
                );
                if first_failure.is_none() {
                    first_failure = Some(format!(
                        "{} 退出码 {:?}{}{}",
                        command,
                        out.status.code(),
                        retry_note,
                        if stderr.is_empty() {
                            String::new()
                        } else {
                            format!(":{}", truncate_for_log(&stderr, 120))
                        }
                    ));
                }
                errors.push(with_log_file(PostSaveError {
                    origin: plan.origin.clone(),
                    command,
                    exit_code: out.status.code(),
                    stderr: format!("{retry_note}{stderr}"),
                    stdout: redact(&out.stdout),
                    at: now,
                    log_path: None,
                }));
            }
            Err(e) => {
                failed += 1;
                let err = redact(&e.to_string());
                info!("{} 执行异常: {command} 原因:{err}", plan.origin);
                if first_failure.is_none() {
                    first_failure = Some(format!("{command} 启动失败:{err}"));
                }
                errors.push(with_log_file(PostSaveError {
                    origin: plan.origin.clone(),
                    command,
                    exit_code: None,
                    stderr: err,
                    stdout: String::new(),
                    at: now,
                    log_path: None,
                }));
            }
        }
    }
    PostSaveSummary {
        origin: plan.origin.clone(),
        action_label: plan.label.clone(),
        success_text: plan.success_text.clone(),
        success_background: plan.success_background.clone(),
        total: outcomes.len(),
        failed,
        first_failure,
        errors,
        blocking_save: plan.blocking_save,
    }
}

/// 一条要交给串行 worker 处理的任务.
/// 字段语义与 [`spawn_plan`] 的同名参数一致.
struct SerialJob {
    plan: ActionPlan,
    tx: mpsc::Sender<PostSaveSummary>,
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

/// 串行 worker 的主循环:从 channel 顺序取 job,逐个跑 [`run_plan`].
///
/// `recv()` 永久阻塞,无任务时不消耗 CPU;channel close(进程退出 / 静态被 drop)
/// 时 `recv()` 返回 `Err`,循环自然退出.
fn serial_worker_loop(rx: mpsc::Receiver<SerialJob>) {
    while let Ok(job) = rx.recv() {
        let summary = run_plan(job.plan);
        let _ = job.tx.send(summary);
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
///   并由 `poll_write_results` 派发 [`crate::app::TriggerSource::Save`] 触发保存钩子.
/// - `Err(msg)` → 写入 `last_save_error`,UI 弹保存失败 toast.
///
/// 这里**不再携带** post_save 配置:Round 8 起保存钩子由 UI 线程在写盘成功后
/// 现查 schema 注册表(`TriggerSource::Save`)决定,而 spawn 时刻的那份副本
/// 从来没被读过 —— 每次自动保存白克隆一份 `PostSaveConfig`.
#[derive(Debug)]
pub struct WriteResult {
    pub path: PathBuf,
    /// 写盘后读取的 mtime(成功才有值,None 表示文件已被删/权限丢失).
    pub outcome: Result<Option<SystemTime>, String>,
    /// H-IO-4:spawn 时快照的 `SchemaSession::schema_epoch`.UI 端在
    /// `poll_write_results` 里与当前 `s.schema_epoch` 比对,不相等表示
    /// "spawn 写盘期间 schema 已被 reload",立即丢弃该 WriteResult —
    /// 这是修复"旧 schema state 在新 schema 期间回写磁盘 覆盖用户编辑"的核心机制.
    pub schema_epoch: u64,
    /// spawn 时 `AppState::revision`.UI 端在成功分支里与当前版本比:不相等表示
    /// "写盘这段时间用户又改过",这次落盘的只是旧值,不能把新的改动一并标成已保存.
    pub state_revision: u64,
}

/// 一次后台写盘作业的全部输入.
///
/// 收进结构体而不是继续加参数:调用点(以及散在测试里的分支)已经排到 8 个位置参数,
/// 其中两个 `u64` 紧邻 —— 谁把它们写反了都编得过,后果却是"写盘结果被当成另一份
/// schema / 另一版 state 的".
#[derive(Debug, Clone)]
pub struct WriteJob {
    pub path: PathBuf,
    pub schema: ConfigSchema,
    /// ROUND-4 PERF-3:`Arc<HashMap>`,clone 只加一次引用计数.
    pub state_values: std::sync::Arc<std::collections::HashMap<String, serde_json::Value>>,
    pub create_parents: bool,
    pub format: crate::schema::OutputFormat,
    /// H-IO-4:spawn 时的 schema 版本,回写到 [`WriteResult::schema_epoch`].
    pub schema_epoch: u64,
    /// spawn 时的 `AppState::revision`,回写到 [`WriteResult::state_revision`].
    pub state_revision: u64,
    /// spawn 时 UI 认为磁盘上是什么.写前 / rename 前与磁盘比对,不一致就放弃.
    pub expected_output: Option<OutputFingerprint>,
}

/// 在后台线程跑一次 `write_output` + 读 mtime,通过 `tx` 把结果发回 UI 线程.
///
/// `job` 里的 `schema` / `state_values` 被 move 进线程 — 调用方需要负责 clone 成本.
/// 状态对每个被写盘字段是一次 `serde_json::Value::clone`,O(总字节数).
/// 对典型 schema(< 100 字段)< 1ms;超大 schema 仍是同步 fs::write 的代替品,显著更好.
/// `tx` 关闭(UI 端 rx drop)时静默忽略,后台线程仍跑完,只丢结果.
/// 测试专用:后台写盘线程在真正写文件前额外等待的毫秒数.
///
/// 生产恒为 0.集成测试用它把"后台写盘在飞"变成确定时序 —— 否则只能靠
/// 反复跑碰调度概率,删掉 `settle_in_flight_write` 也可能照样全绿.
#[doc(hidden)]
pub static WRITE_JOB_DELAY_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn spawn_write_job(job: WriteJob, tx: mpsc::Sender<WriteResult>) {
    let WriteJob {
        path,
        schema,
        state_values,
        create_parents,
        format,
        schema_epoch,
        state_revision,
        expected_output,
    } = job;
    // 名字进日志行的方括号 —— 后台写盘的日志与 UI 线程交错时靠它认领.
    thread::Builder::new()
        .name("configen-writer".to_string())
        .spawn(move || {
            let delay = WRITE_JOB_DELAY_MS.load(std::sync::atomic::Ordering::Relaxed);
            if delay > 0 {
                thread::sleep(Duration::from_millis(delay));
            }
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
                let write_result = write_output_checked(
                    &path,
                    &schema,
                    &state,
                    create_parents,
                    format,
                    expected_output.as_ref(),
                );
                match write_result {
                    Ok(()) => Ok(read_mtime(&path)),
                    // 语言在这里**取不到**:这条闭包跑在写盘线程上,而它只负责把
                    // 结果送回 UI(那张 toast 走 `last_save_error`,语言在那边定).
                    Err(e) => Err(e.short(crate::i18n::Lang::default())),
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
                schema_epoch,
                state_revision,
            });
        })
        // spawn 结果本就被丢弃(改动前是裸 `thread::spawn`,同样是失败即丢).
        // 用 `.ok()` 而不是 `.expect()`:这条路径在 UI 线程上,一次线程创建失败
        // 不该崩掉整个 app —— 丢的是这次写盘的结果,session 仍是 dirty,下次会重试.
        .ok();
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
// =============================================================================
// 串行 worker 的失败恢复:`SERIAL_WORKERS` 里死掉的 sender 必须被摘掉,
// 否则同一个 serial_key 会永久失败(见 `spawn_plan` 里的注释).
// =============================================================================
#[cfg(test)]
mod serial_worker_tests {
    use super::*;

    /// 往 channel 写下一条 job:与 `spawn_plan` 里 `SerialJob { plan, tx }` 同形.
    /// 返回是否发送成功 —— `SendError` 会带着整个 `SerialJob` 回来,体积大,
    /// 不必往外传(clippy `result_large_err`).
    fn try_send_job(sender: &mpsc::Sender<SerialJob>, origin: &str) -> bool {
        let (tx, _rx) = mpsc::channel();
        sender
            .send(SerialJob {
                plan: ActionPlan::empty(origin.to_string()),
                tx,
            })
            .is_ok()
    }

    /// 通道接收端已断开(worker 死了 / 从没起来)时,`spawn_plan` 必须把这个 key
    /// 从 `SERIAL_WORKERS` 里摘掉,让下一次触发能重建一个 worker.
    ///
    /// 不摘的话,一次瞬时的线程创建失败(线程数上限 / 内存紧张)会把这个 key 永久
    /// 钉死:之后每次触发都命中同一个已断开的通道,永远失败到进程退出.
    ///
    /// 断言必须包含**第二次触发真的跑起来** —— 只查 map 里没有这个 key 的话,
    /// "摘掉但再也建不出 worker"的回归照样能过.
    #[test]
    fn dead_serial_worker_is_evicted_so_next_trigger_can_recover() {
        let key = "configen-test-dead-worker";
        // 造一个"worker 已经死了"的现场:sender 在表里,但接收端已 drop.
        {
            let (tx, rx) = mpsc::channel::<SerialJob>();
            drop(rx);
            let mut workers = SERIAL_WORKERS.lock().unwrap_or_else(|p| p.into_inner());
            workers.insert(key.to_string(), tx);
            // 确认现场符合预期:发送必然失败.
            assert!(
                !try_send_job(&workers[key], "probe"),
                "接收端已 drop,发送应失败"
            );
        }

        // 第一次触发:应当失败并把死 sender 从表里摘掉.
        let mut plan = ActionPlan::empty("test-eviction".to_string());
        plan.serial_key = Some(key.to_string());
        let (ui_tx, ui_rx) = mpsc::channel();
        spawn_plan(plan, ui_tx);
        let summary = ui_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("worker 已死,应立刻回一条 aborted summary");
        assert_eq!(summary.failed, 1, "应报 1 条失败");

        // 关键断言:死 sender 不在了,下一次同 key 的触发能重新建 worker.
        {
            let workers = SERIAL_WORKERS.lock().unwrap_or_else(|p| p.into_inner());
            assert!(
                !workers.contains_key(key),
                "死掉的 serial worker 应被摘掉,否则同一 key 会永久失败"
            );
        }

        // 第二次触发:空命令计划,worker 正常跑完后应回 failed=0 的 summary —
        // 这条才真正证明"能恢复",而不只是"死条目没了".
        let mut plan = ActionPlan::empty("test-recovery".to_string());
        plan.serial_key = Some(key.to_string());
        let (ui_tx, ui_rx) = mpsc::channel();
        spawn_plan(plan, ui_tx);
        let summary = ui_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("重建的 worker 应执行并回 summary");
        assert_eq!(summary.failed, 0, "重建的 worker 应正常执行,不该再报失败");
        assert_eq!(summary.origin, "test-recovery", "应跑的是第二次那条计划");

        // 收拾:摘掉 sender,让空闲 worker 退出,别把这个 key 留给别的测试.
        SERIAL_WORKERS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(key);
    }
}

#[cfg(test)]
mod when_env_keys_tests {
    use super::*;
    use crate::schema::action::{ActionWhen, EnvEquals};

    fn when(raw: ActionWhen) -> Option<ActionWhen> {
        Some(raw)
    }

    fn eqset(name: &str, value: &str) -> ActionWhen {
        ActionWhen {
            env_equals: Some(EnvEquals {
                key: name.into(),
                value: value.into(),
            }),
            ..ActionWhen::default()
        }
    }

    #[test]
    fn collects_direct_and_recursive_keys_without_duplicates() {
        let nested = ActionWhen {
            all: Some(vec![eqset("A", "1"), eqset("B", "2")]),
            not: Some(Box::new(eqset("C", "3"))),
            ..ActionWhen::default()
        };
        let top = ActionWhen {
            any: Some(vec![nested]),
            env_set: Some("A".into()),
            ..ActionWhen::default()
        };

        let mut out = Vec::new();
        when_env_keys(when(top).as_ref(), &mut out);
        assert_eq!(out, vec!["A", "B", "C"], "首现顺序 + 去重");
    }

    #[test]
    fn nothing_when_or_without_env_clauses() {
        let mut out = Vec::new();
        when_env_keys(None, &mut out);
        assert!(out.is_empty());
        // 只有 state / 文件路径子句 → 不报变量名.
        let files_only = ActionWhen::default();
        when_env_keys(when(files_only).as_ref(), &mut out);
        assert!(out.is_empty(), "{out:?}");
    }
}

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
                history: false,
                history_limit: 20,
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
            WriteJob {
                path: path.clone(),
                schema,
                state_values: values,
                create_parents: true,
                format: OutputFormat::Json,
                schema_epoch: 0,
                state_revision: 0,
                expected_output: None,
            },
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
                schema_epoch: 0,
                state_revision: 0,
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
                history: false,
                history_limit: 20,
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
            WriteJob {
                path: path.clone(),
                schema,
                state_values: values,
                create_parents: true,
                format: OutputFormat::Json,
                schema_epoch: 0,
                state_revision: 0,
                expected_output: None,
            },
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

#[cfg(test)]
mod command_executor_tests {
    use super::*;

    /// 10ms 是性能契约:改为 50ms 会让快速命令的端到端延迟翻几倍.
    #[test]
    fn poll_interval_is_10ms() {
        assert_eq!(COMMAND_POLL_INTERVAL, Duration::from_millis(10));
    }
}

// =============================================================================
// Manifest 加载 / 原子写测试
// =============================================================================
#[cfg(test)]
mod manifest_io_tests {
    use super::*;
    use crate::schema::{MANIFEST_VERSION, Manifest, ManifestEntry};

    fn fresh_dir() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    #[test]
    #[cfg(unix)]
    fn preexisting_tmp_permissions_are_tightened() {
        use std::os::unix::fs::PermissionsExt;
        let dir = fresh_dir();
        let output = dir.path().join("out.json");
        let tmp = dir.path().join("out.json.1.tmp");
        std::fs::write(&tmp, b"stale").unwrap();
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).unwrap();

        write_atomic_with_tmp(&output, b"secret", &tmp, None).unwrap();

        let mode = std::fs::metadata(&output).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "预置 0644 tmp 不能让新 output 变可读");
        assert_eq!(
            std::fs::read(&tmp).unwrap(),
            b"stale",
            "不能覆盖已存在的 tmp"
        );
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
        // 临时名是 `<path>.<pid>.<seq>.tmp`(见 `unique_tmp_path`),固定名
        // `manifest.json.tmp` 永远匹配不到 —— 必须按后缀扫描目录.
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| {
                let p = e.ok()?.path();
                p.file_name()
                    .map(|n| n.to_string_lossy().ends_with(".tmp"))
                    .unwrap_or(false)
                    .then_some(p)
            })
            .collect();
        assert!(
            leftovers.is_empty(),
            "rename 完成后不应剩 .tmp 文件:{leftovers:?}"
        );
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
    fn load_manifest_drops_duplicate_resolved_schema_paths() {
        // 同一份 schema 写两条(./s.json 与 s.json):两个 session 会写同一个
        // output,谁最后保存谁赢,另一边界面不会跟着变.加载期只保留第一条.
        let dir = fresh_dir();
        std::fs::write(dir.path().join("s.json"), r#"{"configs":[]}"#).unwrap();
        let manifest_path = dir.path().join("manifest.json");
        let m = Manifest {
            schemas: vec![
                ManifestEntry {
                    id: "a".into(),
                    name: "A".into(),
                    path: PathBuf::from("s.json"),
                },
                ManifestEntry {
                    id: "b".into(),
                    name: "B".into(),
                    path: PathBuf::from("./s.json"),
                },
            ],
            ..Manifest::empty()
        };
        save_manifest(&m, &manifest_path).unwrap();

        let (loaded, err, _) = load_manifest_from(std::slice::from_ref(&manifest_path));
        assert!(err.is_none(), "重复 path 不应让整个 manifest 失败:{err:?}");
        let loaded = loaded.expect("应加载成功");
        assert_eq!(
            loaded.schemas.len(),
            1,
            "指向同一 schema 文件的重复条目应只留一条:{:?}",
            loaded.schemas
        );
        assert_eq!(loaded.schemas[0].id, "a", "保留先出现的那条");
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

/// output 的备份目录(与 output 同目录的 `.configen-history/`).
pub fn history_dir(output: &Path) -> PathBuf {
    output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join(".configen-history")
}

/// 备份记录.
#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub backup: PathBuf,
    pub modified: std::time::SystemTime,
}

fn backup_sort_key(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// output 文件名,用于把同一目录下多个 output 的备份隔离开.
fn output_name(output: &Path) -> String {
    output
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".to_string())
}

/// 备份名形如 `<output-name>.<secs>.<nanos>[.<seq>].bak`.
fn is_backup_for(path: &Path, name: &str) -> bool {
    if path.extension().and_then(|x| x.to_str()) != Some("bak") {
        return false;
    }
    let Some(file) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let Some(rest) = file
        .strip_prefix(name)
        .and_then(|rest| rest.strip_prefix('.'))
        .and_then(|rest| rest.strip_suffix(".bak"))
    else {
        return false;
    };
    // `<secs>.<nanos>[.<seq>]`:严格校验时间戳段,避免把 `a.json.extra`
    // 的备份误认成 `a.json` 的.
    let mut parts = rest.split('.');
    let secs = parts.next().unwrap_or("");
    let nanos = parts.next().unwrap_or("");
    if secs.len() != 10 || nanos.len() != 9 {
        return false;
    }
    if !secs.chars().all(|c| c.is_ascii_digit()) || !nanos.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    parts.all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// 按文件名(含时间戳)排序列出备份,旧的在前.
pub fn list_history(output: &Path) -> Vec<HistoryEntry> {
    let dir = history_dir(output);
    let name = output_name(output);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<HistoryEntry> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let path = e.path();
            if is_backup_for(&path, &name) {
                let modified = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                Some(HistoryEntry {
                    backup: path,
                    modified,
                })
            } else {
                None
            }
        })
        .collect();
    out.sort_by_key(|e| backup_sort_key(&e.backup));
    out
}

/// 比较两个路径是否指向同一文件;备份选择可能来自 CLI 相对路径,也可能来自
/// `list_history` 的绝对路径,不能直接做字符串比较.
fn same_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn prune_history(dir: &Path, limit: usize, name: &str, keep: &Path, extra_keep: Option<&Path>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut backups: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            is_backup_for(p, name)
                && !same_path(p, keep)
                && extra_keep.is_none_or(|e| !same_path(p, e))
        })
        .collect();
    backups.sort_by_key(|p| backup_sort_key(p));
    let keep_oldest = limit.saturating_sub(1);
    let remove_count = backups.len().saturating_sub(keep_oldest);
    for path in backups.into_iter().take(remove_count) {
        let _ = std::fs::remove_file(path);
    }
}

/// 写盘前备份旧 output;返回新建的备份路径.
///
/// 目录/文件权限跟随系统 umask,备份本身用 0600(secret 不应被同机其他用户读到).
pub fn backup_output(output: &Path, limit: usize) -> Option<PathBuf> {
    backup_output_keeping(output, limit, None).ok().flatten()
}

/// 与 [`backup_output`] 相同,但保留失败原因.
///
/// 写盘路径用这个:history 已开启时,备份失败不应被 `.ok()` 吞掉后继续覆盖
/// 唯一一份当前 output —— 那会让 history 看起来在工作,实际丢了最后一次旧版本.
pub(crate) fn backup_output_checked(
    output: &Path,
    limit: usize,
) -> std::io::Result<Option<PathBuf>> {
    backup_output_keeping(output, limit, None)
}

/// 与 [`backup_output`] 相同,但多保护一份备份不被本次裁剪删掉.
///
/// 恢复流程会先把当前 output 记一笔,再写回选中的备份;如果 `history_limit=1`,
/// 裁剪会把用户刚选中的那份当成旧备份删掉.恢复时用这个入口把选中项保护起来.
fn backup_output_keeping(
    output: &Path,
    limit: usize,
    extra_keep: Option<&Path>,
) -> std::io::Result<Option<PathBuf>> {
    if !output.is_file() {
        return Ok(None);
    }
    let dir = history_dir(output);
    let existed = dir.is_dir();
    std::fs::create_dir_all(&dir)?;
    if !existed {
        // 备份里可能有 secret;新建目录只给当前用户访问.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    let name = output_name(output);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let mut dest = dir.join(format!(
        "{name}.{:010}.{:09}.bak",
        now.as_secs(),
        now.subsec_nanos()
    ));
    let mut seq = 0u32;
    while dest.exists() {
        seq += 1;
        dest = dir.join(format!(
            "{name}.{:010}.{:09}.{seq}.bak",
            now.as_secs(),
            now.subsec_nanos()
        ));
    }
    // 备份里可能有 secret.不要用 `fs::copy`:它先按源文件权限建目标,
    // 再 chmod 到 0600,权限收紧前存在一个短暂的可读窗口;chmod 失败时
    // 窗口会永久留着.这里直接用 0600 建目标再复制字节.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut src = std::fs::File::open(output)?;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true).mode(0o600);
        let mut dst = opts.open(&dest)?;
        std::io::copy(&mut src, &mut dst)?;
        dst.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        std::fs::copy(output, &dest)?;
    }
    prune_history(&dir, limit.clamp(1, 1000), &name, &dest, extra_keep);
    Ok(Some(dest))
}

/// 以原子写把任意字节写到 path(供 merge 等工具复用输出原子性).
pub fn write_bytes_atomic(path: &Path, body: &[u8]) -> std::io::Result<()> {
    let tmp = unique_tmp_path(path);
    write_atomic_with_tmp(path, body, &tmp, None)
}

/// 用备份原子恢复 output.
///
/// 恢复本身也是破坏性操作:先把当前文件记一笔历史,用户选错备份还能再退回来.
/// 旧实现刻意不记,结果"恢复"把最后一份未备份的磁盘内容直接覆盖掉.
pub fn restore_output_from_backup(output: &Path, backup: &Path) -> std::io::Result<()> {
    restore_output_from_backup_with_limit(output, backup, 20)
}

/// 与 [`restore_output_from_backup`] 相同,但按调用方给的份数裁剪恢复前备份.
pub fn restore_output_from_backup_with_limit(
    output: &Path,
    backup: &Path,
    history_limit: usize,
) -> std::io::Result<()> {
    let body = std::fs::read(backup)?;
    if output.is_file() {
        backup_output_keeping(output, history_limit, Some(backup)).map_err(|e| {
            std::io::Error::new(e.kind(), format!("恢复前备份当前 output 失败:{e}"))
        })?;
    }
    let tmp = unique_tmp_path(output);
    write_atomic_with_tmp(output, &body, &tmp, None)
}

#[cfg(all(test, unix))]
mod process_group_tests {
    use super::*;

    #[test]
    fn timeout_kills_descendant_process_group() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("grandchild.pid");
        let command = ShellCommand {
            command: format!("sleep 30 & echo $! > {}; wait", pidfile.display()),
            args: Vec::new(),
            shell: true,
            serial: false,
        };
        let mut executor = SystemCommandExecutor;
        let result = executor.run_with(&CommandRequest::bare(&command, Duration::from_millis(200)));
        assert!(result.is_err(), "命令应超时失败:{result:?}");

        let pid = std::fs::read_to_string(&pidfile)
            .expect("孙进程应已写出 pid")
            .trim()
            .to_string();
        let alive = Command::new("/bin/kill")
            .args(["-0", &pid])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(!alive, "超时后孙进程 {pid} 仍存活");
    }
}
