//! 轻量启动日志.
//!
//! 默认写入 stderr,设置 `CONFIGEN_QUIET=1` 可让 GUI 启动保持安静.
//!
//! # 两条正交通道
//!
//! `info!` 一次调用写两个**正交**的通道:stderr(默认开,`CONFIGEN_QUIET=1` 关)
//! 与文件 sink(opt-in)。两者互不影响 —— `QUIET` 管的是"别刷终端",落盘是另一件事。
//! 这也决定了行格式刻意不对称:文件那侧带 `YYYY-MM-DD HH:MM:SS.mmm+ZZ:ZZ [线程名]`
//! 前缀,stderr 那侧只有 `[configen] 正文`(终端看的是"刚才发生了什么",绝对时间是噪音)。
//!
//! # 配置来源:只有 manifest
//!
//! 系统日志的开关与路径来自 `manifest.log.system`,post_save 来自
//! `manifest.log.post_save`;**schema 里的 `log` 段不会被读取**。
//!
//! 这不是随手定的:sink 开得越早,能落盘的日志越多。manifest 模式下的顺序是
//! 「读 manifest → **开 sink** → 加载 schema」,所以 schema 解析告警(全部 `info!`
//! 里最大的一类,~18 条)能落盘;若配置放 schema 里,就必须等首个 session 读完
//! schema 才知道开不开,那一整类诊断全丢。代价是 manifest 自身的加载期日志落不了盘
//! (那一刻还不知道要不要开日志),想要兜底就显式给 `--log`。
//!
//! legacy 模式(无 manifest)行为与从前一致:只有 `--log` 能开日志,参数全走默认值。
//!
//! # 轮换
//!
//! 两套机制完全不同,`keep_archives` 在两节里语义也不同:
//!
//! | | 系统日志 | post_save 日志 |
//! |---|---|---|
//! | 触发 | 大小超限 | 写完后按 mtime 清理 |
//! | 归档 | 改名 `.1` ~ `.N`,旧的后移 | 直接删最旧的 |
//! | `keep_archives` | 归档**份数** | 目录里保留的**文件数** |
//!
//! 系统日志的检查点由 `rotate_on_write` 决定:false = 只在启动时查一次(旧行为),
//! true = 每次写之前也查(兜住"某个 bug 在长跑期间刷屏"—— 那正是启动时查不到的窗口)。

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::schema::{PostSaveLogConfig, SystemLogConfig};

static QUIET: OnceLock<bool> = OnceLock::new();
/// `--quiet` 的 CLI 覆盖.解析参数后、`init` 之前由 `main` 写入.
static QUIET_CLI: AtomicBool = AtomicBool::new(false);

pub fn set_quiet(quiet: bool) {
    QUIET_CLI.store(quiet, Ordering::Relaxed);
}

pub fn is_quiet() -> bool {
    QUIET_CLI.load(Ordering::Relaxed)
        || *QUIET.get_or_init(|| {
            std::env::var("CONFIGEN_QUIET")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false)
        })
}

/// 默认日志位置的相对部分(`$HOME/<这个>`)。单独抽成常量而不是在函数里内联字符串:
/// 文档、`--help` 与测试都要说到它,抄成几份就是 docs_sync 那类"同一事实多个副本"的老毛病。
pub const DEFAULT_LOG_RELATIVE: &str = ".configen/logs/configen.log";

/// 默认 post_save 日志目录的相对部分(`$HOME/<这个>`)。
pub const DEFAULT_POST_SAVE_DIR_REL: &str = ".configen/logs/post_save";

/// 系统日志单文件的大小上限(字节).超过就轮转。
///
/// 1 MiB 对得上约 700 次启动 —— 这个 app 的日志只有"启动十几行 + 运行期零星几行",
/// 正常使用大概一年才触发一次。留着它是为了兜住"某个 bug 刷屏"这种意外。
pub const LOG_SIZE_LIMIT: u64 = 1024 * 1024;

/// 系统日志归档文件保留份数(`.1` ~ `.N`),更旧的删掉。
pub const LOG_ARCHIVE_KEEP: usize = 3;

/// post_save 日志目录保留的最大文件数(按 mtime 留最新的).超出的在每次写日志后删掉。
///
/// 为什么需要有这个:每条失败命令都会留一份完整 stderr/stdout,而失败是**会反复发生**
/// 的(网断了、凭据过期了、目标主机没起来),一次自动保存就能写一份.没有上限时这个目录
/// 只增不减 —— 实测一台机器上攒了 4228 份.文档原先写着「无自动清理/轮转,长期使用可手动
/// `rm -rf`」,把清理责任推给用户,而用户不会知道有这个东西存在.
///
/// 取 200 而不是与内存里错误历史同量级(50):内存里的 50 条是本次会话的,磁盘上留更多
/// 是为了"上次启动那次失败"还能翻出来对照.
pub const POST_SAVE_LOG_LIMIT: usize = 200;

/// post_save 单份日志的写入上限(字节).此前**无上限** —— 一条吐几十 MB stderr 的命令
/// 就能让单份文件任意大,200 份 × 未知大小 = 目录总量无界。
///
/// 与系统日志的 `LOG_SIZE_LIMIT` 数值相同但语义不同:那个是**轮换阈值**(超了就换文件),
/// 这个是**截断上限**(超了就把正文切掉,仍是同一个文件)。
pub const POST_SAVE_LOG_SIZE_LIMIT: u64 = 1024 * 1024;

/// 系统日志的**生效**设置(已合并 CLI / manifest / 默认,不含 `Option`)。
#[derive(Debug, Clone, PartialEq)]
pub struct SystemSink {
    /// 日志**文件**路径(不是目录)。支持 `~`。
    pub path: PathBuf,
    /// 单文件大小上限(字节)。
    pub max_bytes: u64,
    /// 归档保留份数。
    pub keep: usize,
    /// 是否在每次写日志前也检查大小(而不是只在启动时)。
    pub rotate_on_write: bool,
}

impl Default for SystemSink {
    fn default() -> Self {
        Self {
            path: default_system_path(),
            max_bytes: LOG_SIZE_LIMIT,
            keep: LOG_ARCHIVE_KEEP,
            rotate_on_write: true,
        }
    }
}

/// post_save 日志的**生效**设置.进程级单例(见 [`configure_post_save`])。
#[derive(Debug, Clone, PartialEq)]
pub struct PostSaveSink {
    /// 是否落盘。
    pub enabled: bool,
    /// 日志**目录**(不是文件)。
    pub dir: PathBuf,
    /// 单份日志的截断上限(字节)。
    pub max_bytes: u64,
    /// 目录里保留多少个最新文件。
    pub keep: usize,
    /// 是否在每次写完后按 mtime 清理。
    pub rotate_on_write: bool,
    /// 命令执行**成功**时是否也留一份日志(失败照写,不受这个开关影响)。
    pub log_on_success: bool,
}

impl Default for PostSaveSink {
    fn default() -> Self {
        Self {
            // 现状就是一直在写,默认 true 是零回归(与 system 的 opt-in 相反)。
            enabled: true,
            dir: default_log_home().join("post_save"),
            max_bytes: POST_SAVE_LOG_SIZE_LIMIT,
            keep: POST_SAVE_LOG_LIMIT,
            rotate_on_write: true,
            // 成功记录默认关:与 `enabled` 相反,这个方向才是零回归 ——
            // 默认开着的话,升级一次就凭空多出一堆成功日志。
            log_on_success: false,
        }
    }
}

/// `$HOME/.configen/logs`。拿不到 home 时退化成相对路径 —— 只用于拼默认值,
/// 最终是否真去那里写由 [`resolve_system`] / [`resolve_post_save`] 的 home 判定把关。
fn default_log_home() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".configen/logs")
}

fn default_system_path() -> PathBuf {
    default_log_home().join("configen.log")
}

/// `~` 展开;展开不出结果(拿不到 home)时返回 `None`。
///
/// 与 [`crate::schema::expand_tilde`] 的差别只在这一点:那个找不到 home 时**原样返回**,
/// 于是 `~/x.log` 会变成进程 CWD 下的 `~/x.log` 目录 —— 对日志是不可接受的(日志是
/// 诊断用的附属品,不该在任何情况下往当前目录扔东西),这里宁可当作"没配"。
fn expand_dir_target(p: &Path) -> Option<PathBuf> {
    let s = p.to_string_lossy();
    if s == "~" || s.starts_with("~/") {
        let home = dirs::home_dir()?;
        let rest = s.strip_prefix("~/").unwrap_or("");
        return Some(if rest.is_empty() {
            home
        } else {
            home.join(rest)
        });
    }
    if s.trim().is_empty() {
        return None;
    }
    Some(p.to_path_buf())
}

/// 越界值回退默认 + 记一行日志(沿用 `repaint_interval_ms` 的既有风格)。
/// 日志配置自身的错误不该阻断启动,所以一律不报错、不 panic。
fn valid_size(size_kb: Option<u64>, default_bytes: u64) -> u64 {
    match size_kb {
        None => default_bytes,
        Some(0) => {
            log_config_warn("max_size_kb", 0);
            default_bytes
        }
        Some(kb) => kb.saturating_mul(1024),
    }
}

fn valid_keep(keep: Option<usize>, default: usize) -> usize {
    match keep {
        None => default,
        Some(0) => {
            log_config_warn("keep_archives", 0);
            default
        }
        Some(n) => n,
    }
}

/// 用 info! 而不是 eprintln!:配置来自 manifest,而 manifest 模式下 sink 此刻已经
/// 就位(或即将就位),这行应当能落进日志文件。stderr 那一路照旧。
fn log_config_warn(field: &str, value: u64) {
    crate::info!("manifest.log: {field}={value} 非法,已回退默认值");
}

/// [`SystemSink`] 的纯函数内核:所有外部输入都是参数,不读进程环境。
///
/// 优先级:`cli` 路径 > `manifest.path` > 默认路径;`enabled` 的判定见下。
/// 返回 `None` = 不开日志。判定顺序:
///
/// 1. `cli` 给了路径 → 一定开,用该路径(其余参数仍从 manifest 合并 ——
///    "把日志开到别处但保留我配的 10 MB 上限"必须成立)
/// 2. `manifest.enabled == true` → 开,路径取 `manifest.path` 或默认值
/// 3. 其余(未设 / `enabled == false`) → 不开
///
/// `home` 为 `None` 时只有"需要默认路径"的分支会退化为不开 —— 不能拼相对路径写到 CWD。
pub fn resolve_system(
    cli: Option<&Path>,
    manifest: Option<&SystemLogConfig>,
    home: Option<&Path>,
) -> Option<SystemSink> {
    let max_bytes = valid_size(
        manifest.and_then(|m| m.max_size_kb),
        SystemSink::default().max_bytes,
    );
    let keep = valid_keep(
        manifest.and_then(|m| m.keep_archives),
        SystemSink::default().keep,
    );
    let rotate_on_write = manifest.and_then(|m| m.rotate_on_write).unwrap_or(true);

    // CLI `--log` 是显式请求:无条件开启,路径优先于 manifest.
    if let Some(p) = cli {
        return Some(SystemSink {
            path: crate::schema::expand_tilde(p),
            max_bytes,
            keep,
            rotate_on_write,
        });
    }
    // manifest 的 `enabled` 是总开关(缺省 false),`path` 只决定"开到哪里".
    // 先判 path 再判 enabled 会让「enabled=false + path=...」照样落盘 ——
    // 仓库自带的 examples/manifest.example.toml 正是这个组合.
    if manifest.and_then(|m| m.enabled) != Some(true) {
        return None;
    }
    // 空串按文档视为"未设"(落到默认位置),而不是拿去 open("") 后静默关闭.
    if let Some(p) = manifest
        .and_then(|m| m.path.clone())
        .filter(|p| !p.as_os_str().is_empty())
    {
        return Some(SystemSink {
            path: crate::schema::expand_tilde(&p),
            max_bytes,
            keep,
            rotate_on_write,
        });
    }
    // 开了但没给路径 → 默认位置;拿不到 home 就关(见函数注释)。
    Some(SystemSink {
        path: home?.join(DEFAULT_LOG_RELATIVE),
        max_bytes,
        keep,
        rotate_on_write,
    })
}

/// [`PostSaveSink`] 的纯函数内核。没有 CLI 对应项 —— post_save 只由 manifest 配。
///
/// 与系统日志的关键差别:`enabled` 缺省是 **true**(现状一直在写),所以「没配过日志
/// 的用户」与「配了别的字段的用户」都必须落到开启状态。
pub fn resolve_post_save(
    manifest: Option<&PostSaveLogConfig>,
    home: Option<&Path>,
) -> PostSaveSink {
    let d = PostSaveSink::default();
    let enabled = manifest.and_then(|m| m.enabled).unwrap_or(d.enabled);
    let max_bytes = valid_size(
        manifest.and_then(|m| m.max_size_kb),
        POST_SAVE_LOG_SIZE_LIMIT,
    );
    let keep = valid_keep(manifest.and_then(|m| m.keep_archives), POST_SAVE_LOG_LIMIT);
    let rotate_on_write = manifest.and_then(|m| m.rotate_on_write).unwrap_or(true);
    let dir = match manifest
        .and_then(|m| m.dir.as_deref())
        .and_then(expand_dir_target)
    {
        Some(p) => p,
        // 没给 dir:走默认位置;拿不到 home 时退回默认值(与系统日志不同 —— 这里不
        // 关闭,因为 enabled=false 才是关闭的语义,而目录拿不到 home 时
        // `default_log_home()` 已经是退化值,由调用方的写盘失败路径静默兜底)。
        None => home
            .map(|h| h.join(DEFAULT_POST_SAVE_DIR_REL))
            .unwrap_or_else(|| d.dir.clone()),
    };
    PostSaveSink {
        enabled,
        dir,
        max_bytes,
        keep,
        rotate_on_write,
        log_on_success: manifest
            .and_then(|m| m.log_on_success)
            .unwrap_or(d.log_on_success),
    }
}

/// 薄壳:唯一负责从进程环境取值,顺序逻辑在 [`resolve_system`] 里
/// (测试注入参数即可,不改进程级环境 —— 那在多线程测试进程里是数据竞争)。
pub fn resolve_system_from_env(
    cli: Option<&Path>,
    manifest: Option<&SystemLogConfig>,
) -> Option<SystemSink> {
    resolve_system(cli, manifest, dirs::home_dir().as_deref())
}

/// [`resolve_post_save`] 的环境薄壳。
pub fn resolve_post_save_from_env(manifest: Option<&PostSaveLogConfig>) -> PostSaveSink {
    resolve_post_save(manifest, dirs::home_dir().as_deref())
}

/// 把 `SystemTime` 格式化为本地时区的 `YYYY-MM-DD HH:MM:SS.mmm+ZZ:ZZ`(29 字符)。
///
/// 时区偏移是**刻意**带上的:取不到本地偏移时回退 UTC 而不是报错(时区信息缺失
/// 不该让日志写不出来),而带上偏移之后这个回退就**看得见**了 —— 回退时是 `+00:00`,
/// 一眼能认出来。没有偏移的话,同一个文件里混着本地时间的行和 UTC 的行,读者完全
/// 无从分辨,把日志发给别人排查时这个歧义无解。
///
/// 毫秒让同一秒内的先后可辨。**注意必须走 `from_unix_timestamp_nanos`** ——
/// 旧的 `from_unix_timestamp(d.as_secs())` 在这一步就把亚秒丢了,只改格式化串
/// 会让毫秒恒为 `.000`。
///
/// 时间戳超出 `time` 的表示范围时返回空串,调用方照常写这一行(宁可少个前缀,
/// 也不能因为时间戳异常把整条日志吞掉)。
pub fn format_local_time(t: std::time::SystemTime) -> String {
    use std::fmt::Write;
    let Some(dt) = local_datetime(t) else {
        return String::new();
    };
    let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    let fmt = time::macros::format_description!(
        "[year]-[month]-[day] [hour]:[minute]:[second].[subsecond digits:3]\
         [offset_hour sign:mandatory]:[offset_minute]"
    );
    let mut s = String::with_capacity(29);
    let _ = write!(
        s,
        "{}",
        dt.to_offset(offset).format(&fmt).unwrap_or_default()
    );
    s
}

/// 文件名用的紧凑时间戳 `YYYY-MM-DD_HHMMSS`(本地时区,16 字符)。
///
/// 与 [`format_local_time`] 分开写而不是切那个字符串:切法靠的是"第 11 个字符是空格"
/// 这种没写进类型里的约定,改一处格式串就静默错位 —— 而错位的表现是文件名安静地变成
/// 垃圾.两者共用 `local_datetime`,日期不会各说各的.
///
/// 分隔符换成 `_`:文件名里有空格就要处处加引号,`:` 在部分工具链上是路径分隔符.
/// 拿不到时间(早于 1970 / 超出 `time` 表示范围)时返回空串,由调用方退回 unix 秒命名.
pub fn format_local_stamp(t: std::time::SystemTime) -> String {
    let Some(dt) = local_datetime(t) else {
        return String::new();
    };
    let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    let fmt = time::macros::format_description!("[year]-[month]-[day]_[hour][minute][second]");
    dt.to_offset(offset).format(&fmt).unwrap_or_default()
}

/// `SystemTime` → 本地时区视角的 `OffsetDateTime`(还带着 UTC 偏移,由调用方
/// `to_offset` 换过去)。早于 1970 或超出 `time` 表示范围时 `None`。
fn local_datetime(t: std::time::SystemTime) -> Option<time::OffsetDateTime> {
    let d = t.duration_since(std::time::UNIX_EPOCH).ok()?;
    let nanos = i128::from(d.as_secs()) * 1_000_000_000 + i128::from(d.subsec_nanos());
    time::OffsetDateTime::from_unix_timestamp_nanos(nanos).ok()
}

/// 日志行的方括号标签 = 当前线程名,主线程显示 `"configen"`。
///
/// 每线程惰性算一次,避免每行日志都 format。**直接用线程名,不额外拼 `configen:`
/// 前缀** —— 后台线程名本来就以 `configen-` 开头(`configen-action` / `configen-writer`
/// / `configen-serial-*` / `configen-font-loader`),再拼一次会得到
/// `[configen:configen-font-loader]` 这种冗余。
///
/// `"main"` 也映射成 `"configen"`:计划里假设"主线程无名",实测 rustc 1.96 已经给主线程
/// 起了名字 `main`(见单测)。统一成 `configen` 是为了跟 stderr 那一路的固定前缀对齐 ——
/// 同一条日志在两个 sink 里标签不一致,按 tag 过滤就会漏。
pub fn current_log_tag() -> String {
    thread_local! {
        static LOG_TAG: String = match std::thread::current().name() {
            None | Some("main") => "configen".to_string(),
            Some(name) => name.to_string(),
        };
    }
    LOG_TAG.with(String::clone)
}

/// 文件 sink。`None` = 未开启(默认)。
///
/// 用 `Mutex<Option<OpenLog>>` 而不是 `BufWriter`:release profile 是 `panic = "abort"`,
/// 缓冲里的内容在 abort 时直接没了 —— 而崩溃前那几行恰恰是最值钱的。
/// 每行一次 `write_all`,量级是"一次启动十几行",不值得为它引入缓冲或异步。
///
/// 取锁策略见 [`lock_sink_when_busy`]:抢不到会**阻塞**而不是丢行,所以慢盘上轮换
/// (rename + open)会拖住调用线程.代价换来的是诊断锚点行不丢;唯一不可越的红线是
/// **持锁期间不得再调用任何日志函数**(`Mutex` 不可重入,会直接死锁).
static LOG_SINK: OnceLock<Mutex<Option<OpenLog>>> = OnceLock::new();

/// 取(必要时创建)那把锁。
///
/// **必须惰性创建而不是只在 [`init`] 里 `set`** —— 不经过 `main.rs` 的入口
/// (测试直接调 `ConfigApp::new_with`、将来别的宿主)从没跑过 `init`,那时
/// `LOG_SINK.get()` 是 `None`,`configure` 会静默什么都不做。这个坑很隐蔽:
/// sink 没打开,日志文件一个字节都不写,而所有调用点看起来都正常。
fn lock_sink() -> &'static Mutex<Option<OpenLog>> {
    LOG_SINK.get_or_init(|| Mutex::new(None))
}

/// 一个打开的文件 sink。字段私有 —— 外部只经 [`write_line_to`] 用它(那是给测试
/// 注入参数的入口,绕开"`OnceLock` 只能初始化一次"的限制)。
pub struct OpenLog {
    path: PathBuf,
    /// 轮换时要先 `take()` 掉才能改名(见 [`rotate_now`]),所以是 `Option`。
    /// 只有 `None` 是"归档改名失败且新文件也开不出来"这一个内部状态,`write_line_to`
    /// 遇到它按 0 字节处理,不外泄。
    file: Option<File>,
    /// 累计写入字节,启动时初始化为现有文件大小(append 模式)。
    written: u64,
    max_bytes: u64,
    keep: usize,
    rotate_on_write: bool,
}

/// 启动最早阶段初始化:只认 `--log`。没给就什么都不做,把 sink 留给 [`configure`]。
///
/// 任何失败(目录建不了 / 文件开不了)都退回"未开启"并保持 stderr 输出不变 ——
/// 日志是诊断的附属品,它自己的故障不该影响 app。
///
/// **必须在 app 构造之前调用**(`main.rs` 的存在性校验循环之前),否则启动期那十几行
/// `info!` 会先于 sink 就位而丢失。
pub fn init(cli_path: Option<&Path>) {
    // 先建出锁再解析:没配日志时也要留下一个"锁存在但为空"的状态,
    // 这样后面的 `configure` 才进得来(见 `lock_sink` 的注释)。
    let _ = lock_sink();
    let Some(sink) = resolve_system(cli_path, None, dirs::home_dir().as_deref()) else {
        return;
    };
    open_system(sink);
}

/// manifest 读完后、schema 加载**之前**调用。
///
/// - sink 未开 → 按 `system` 打开
/// - sink 已开(`--log` 打开的)→ **只更新运行期参数,绝不换文件** ——
///   把日志挪到 manifest 配的路径上会让一个进程写出两个文件,诊断时上下文就断了
/// - `None` → 不动(没配就是没配,不能把 `--log` 开着的 sink 顺手关掉)
pub fn configure(system: Option<SystemSink>) {
    let Some(sink) = system else {
        return;
    };
    let already_open = {
        let Ok(mut guard) = lock_sink().lock() else {
            return;
        };
        match guard.as_mut() {
            Some(open) => {
                open.max_bytes = sink.max_bytes;
                open.keep = sink.keep;
                open.rotate_on_write = sink.rotate_on_write;
                true
            }
            None => false,
        }
    };
    if !already_open {
        open_system(sink);
    }
}

/// 按生效设置归档 + 打开,并记下运行期参数。失败静默降级为"未开启"。
fn open_system(sink: SystemSink) {
    // 先归档再打开:打开之后句柄就指向老 inode 了,再改名字写入会落到
    // "没人认识的文件"上 —— 顺序反了会丢日志。
    archive_if_oversized(&sink.path, sink.max_bytes, sink.keep);
    let Some(file) = open_log_file(&sink.path) else {
        return;
    };
    let written = std::fs::metadata(&sink.path).map(|m| m.len()).unwrap_or(0);
    let mut guard = lock_sink().lock().unwrap_or_else(|p| p.into_inner());
    *guard = Some(OpenLog {
        path: sink.path,
        file: Some(file),
        written,
        max_bytes: sink.max_bytes,
        keep: sink.keep,
        rotate_on_write: sink.rotate_on_write,
    });
}

/// 自报家门:sink 开着就打一行「日志写入 <路径> (来源: <source>)」。
///
/// 这是给"文件到底写哪去了"的唯一答案,所以 `source` 必须带上 —— 用户可能同时在
/// `--log` 和 manifest 里配了路径,只有这行能告诉他谁赢了。
///
/// sink 未开时不打这一行(那会改变现有 stderr 输出)。
pub fn report_active_sink(source: &str) {
    if !is_enabled() {
        return;
    }
    let path = log_file_path()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    crate::info!("日志写入 {path} (来源: {source})");
}

/// 超限时把 `path` 轮转成 `<stem>.1.<ext>`,旧归档依次后移,超出 `keep` 的删除。
/// 返回归档次数(0 或 1)。任何 IO 失败都静默跳过 —— 清理是附带动作,
/// 不能让它把"日志已经写好了"这件事变成失败。
pub fn archive_if_oversized(path: &Path, limit: u64, keep: usize) -> usize {
    let Ok(meta) = std::fs::metadata(path) else {
        return 0;
    };
    if meta.len() <= limit {
        return 0;
    }
    // 从最旧往新挪:先删越界的,再 N → N+1 ... 1 → 2,最后原文件 → 1。
    // 顺序不能反 —— 顺着挪会把上一轮刚搬过去的内容再覆盖掉。
    let _ = std::fs::remove_file(archive_path(path, keep));
    for n in (1..keep).rev() {
        let from = archive_path(path, n);
        if from.exists() {
            let _ = std::fs::rename(&from, archive_path(path, n + 1));
        }
    }
    match std::fs::rename(path, archive_path(path, 1)) {
        Ok(()) => 1,
        Err(_) => 0,
    }
}

/// `<dir>/<stem>.<n>.<ext>`;无扩展名时省略末段(`bare` → `bare.1`)。
fn archive_path(base: &Path, n: usize) -> PathBuf {
    let stem = base
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("configen");
    let name = match base.extension().and_then(|e| e.to_str()) {
        Some(ext) => format!("{stem}.{n}.{ext}"),
        None => format!("{stem}.{n}"),
    };
    base.with_file_name(name)
}

/// 建父目录并 append 打开。失败返回 `None`(调用方降级)。
fn open_log_file(path: &Path) -> Option<File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok()?;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok()
}

pub fn is_enabled() -> bool {
    lock_sink_when_busy().is_some()
}

/// 实际打开的日志文件路径(未开启时为 `None`)。
pub fn log_file_path() -> Option<PathBuf> {
    lock_sink_when_busy().as_ref().map(|o| o.path.clone())
}

/// 取日志锁:`try_lock` 快路径,抢不到再阻塞。
///
/// 读(`is_enabled` / `log_file_path`)与写(`write_line`)共用这一条:此前读路径也
/// 是"抢不到就当未开启",于是后台线程持锁时 `report_active_sink` 会误判并整行不写。
///
/// **持有者不得再调用日志函数**(`Mutex` 不可重入)。目前锁内只有字段赋值 /
/// `write_all` / 轮换时的 fs 操作,没有嵌套调用。
fn lock_sink_when_busy() -> std::sync::MutexGuard<'static, Option<OpenLog>> {
    match lock_sink().try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::WouldBlock) => match lock_sink().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        },
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
    }
}

/// 把一行写进 sink。未开启 / 写失败一律静默返回。
///
/// **快路径 `try_lock`,抢不到才阻塞**:日志锁的持有时间是一次 `write_all`(微秒级),
/// 绝大多数调用走不到慢路径;但后台线程(字体加载 / watcher)写日志时可能正好在
/// `rotate_now` 的 fs 操作里,而启动期的「启动完成」这类锚点行丢了,诊断就分不清
/// 日志断在哪。此前"抢不到就丢"在并行全量测试里实测会丢行。
///
/// 死锁风险的边界:**持有日志锁的线程不得再调用 `info!`**。锁内只有字段赋值 /
/// 一次 `write_all` / 轮换时的 rename,没有任何嵌套加锁 —— 改动这几处时保持这条。
/// 锁中毒时取回内部值继续写:一行日志不值得让整个进程的日志通道永久变哑。
pub fn write_line(args: std::fmt::Arguments<'_>) {
    let mut guard = lock_sink_when_busy();
    let Some(open) = guard.as_mut() else {
        return;
    };
    let _ = write_line_to(open, std::time::SystemTime::now(), &current_log_tag(), args);
}

/// [`write_line`] 的参数化内核:文件、时刻、标签、内容全是参数,不碰任何全局状态。
/// 测试直接用它,绕开"`OnceLock` 只能初始化一次"的限制。
///
/// 返回真正写出去的字节数(含前缀与换行),供 [`write_line`] 累加计数决定何时轮换。
/// 调用方要复刻这个计数(见 `open_log_file` 的调用点)时以返回值为准 ——
/// 时间戳取不到时行会短一截,自己算长度会算错。
pub fn write_line_to(
    open: &mut OpenLog,
    at: std::time::SystemTime,
    tag: &str,
    args: std::fmt::Arguments<'_>,
) -> std::io::Result<usize> {
    use std::io::Write;
    // 上一次轮换归档成功、重开却失败时 `file` 会是 None.没有这句的话计数已被清零,
    // `rotate_now` 不会再进来,这个 sink 就永久哑了 —— 每次写入都重试一次打开.
    if open.file.is_none() {
        open.file = open_log_file(&open.path);
    }
    // 写之前看一眼:累计超限就当场归档。`rotate_on_write == false` 时只在启动时查过,
    // 这正是那个开关的语义(长跑期间的刷屏不再被兜住)。
    if open.rotate_on_write {
        rotate_now(open);
    }
    let stamp = format_local_time(at);
    let prefix = if stamp.is_empty() {
        String::new()
    } else {
        format!("{stamp} ")
    };
    let line = format!("{prefix}[{tag}] {args}\n");
    // 归档失败且新文件也开不出来时 `file` 是 None —— 这一行只能丢(仍返回 0 字节,
    // 调用方的计数不会凭空涨到触发下一次无用的轮换)。
    let Some(file) = open.file.as_mut() else {
        return Ok(0);
    };
    file.write_all(line.as_bytes())?;
    open.written += line.len() as u64;
    Ok(line.len())
}

/// 累计超限时当场轮换。顺序与 [`init`] 一致:先放句柄再改名,反了会丢日志
/// (句柄指向老 inode,改名之后继续写就落到"没人认识的文件"上)。
fn rotate_now(open: &mut OpenLog) {
    if open.max_bytes == 0 || open.written <= open.max_bytes {
        return;
    }
    // 先放掉句柄再改名。改名失败时不清零计数(下次写之前再试),但**句柄必须开回来**,
    // 否则一次改名失败就永久静音了整个日志 sink。
    let closed = open.file.take();
    let rotated = archive_if_oversized(&open.path, open.max_bytes, open.keep);
    drop(closed);
    if let Some(f) = open_log_file(&open.path) {
        open.file = Some(f);
    }
    if rotated > 0 {
        open.written = 0;
    }
}

/// post_save 日志的生效设置。进程级单例。
///
/// 为什么是全局而不是透传:写日志发生在 `io.rs` 深处的 `summarize` 里,调用链是
/// `spawn_plan → run_plan → execute_plan → summarize`(`spawn_plan` 是全仓唯一的
/// action 执行入口)。把配置沿这条链透传要改一串签名,包括 pub 的 `spawn_plan`。
/// 而 post_save 日志目录本来就是全局唯一的(与是哪个 session 无关),它天生就是
/// 进程级配置,放全局不算妥协。
static POST_SAVE_SINK: OnceLock<PostSaveSink> = OnceLock::new();

/// 配置 post_save sink。只生效一次,重复调用静默忽略。
pub fn configure_post_save(sink: PostSaveSink) {
    let _ = POST_SAVE_SINK.set(sink);
}

/// 当前生效的 post_save 设置。未配置时返回默认值(post_save 默认开启,
/// 行为与配置功能引入之前一致)。
pub fn post_save_sink() -> PostSaveSink {
    POST_SAVE_SINK.get().cloned().unwrap_or_default()
}

#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => {{
        if !$crate::log::is_quiet() {
            // 不用 eprintln!:stderr 被关掉或下游 `2>&1 | head` 读端先走时它会 panic,
            // 日志没打出来不该让进程崩.
            use std::io::Write;
            let _ = writeln!(std::io::stderr(), "[configen] {}", format_args!($($arg)*));
        }
        // 与 stderr 正交:QUIET 管的是"别刷终端",文件是另一件事.
        // 未开启日志时这是一次 OnceLock::get + 判空,参数连格式化都不会发生.
        $crate::log::write_line(format_args!($($arg)*));
    }};
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// 造一个只用于测试的 sink。`write_line_to` 的参数化入口不接受裸 `File` ——
    /// 轮换需要路径与计数,这些正是被测的部分。
    fn test_sink(path: &Path, max_bytes: u64, keep: usize, rotate_on_write: bool) -> OpenLog {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        let written = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        OpenLog {
            path: path.to_path_buf(),
            file: Some(file),
            written,
            max_bytes,
            keep,
            rotate_on_write,
        }
    }

    fn body_of(open: &OpenLog) -> String {
        std::fs::read_to_string(&open.path).unwrap()
    }

    // ------------------------------------------------------------------
    // 生效值解析:CLI > manifest > 默认
    // ------------------------------------------------------------------

    /// 三档优先级逐字段验。重点是最后一条:**CLI 只覆盖路径**,
    /// max_size_kb / keep_archives 照常从 manifest 合并 ——
    /// "把日志开到别处但保留我配的 10 MB 上限"必须能成立。
    #[test]
    fn cli_wins_on_path_but_manifest_still_supplies_other_fields() {
        let home = Path::new("/home/u");
        let m = SystemLogConfig {
            enabled: Some(true),
            path: Some(PathBuf::from("/var/log/m.log")),
            max_size_kb: Some(10_240),
            keep_archives: Some(9),
            rotate_on_write: Some(false),
        };

        // 只给 manifest
        let a = resolve_system(None, Some(&m), Some(home)).unwrap();
        assert_eq!(a.path, PathBuf::from("/var/log/m.log"));
        assert_eq!(a.max_bytes, 10 * 1024 * 1024);
        assert_eq!(a.keep, 9);
        assert!(!a.rotate_on_write);

        // CLI 也给了 → 只换路径,其余原样
        let b = resolve_system(Some(Path::new("/tmp/cli.log")), Some(&m), Some(home)).unwrap();
        assert_eq!(b.path, PathBuf::from("/tmp/cli.log"));
        assert_eq!(b.max_bytes, 10 * 1024 * 1024, "CLI 不该覆盖大小上限");
        assert_eq!(b.keep, 9, "CLI 不该覆盖保留份数");
        assert!(!b.rotate_on_write, "CLI 不该覆盖轮换开关");
    }

    /// `--log` 给了就强制开,哪怕 manifest 里写了 `enabled: false` ——
    /// CLI 是配置文件本身写坏时的救命绳。
    #[test]
    fn cli_forces_enabled_even_when_manifest_says_off() {
        let m = SystemLogConfig {
            enabled: Some(false),
            ..Default::default()
        };
        assert!(resolve_system(Some(Path::new("/tmp/x.log")), Some(&m), None).is_some());
        assert!(resolve_system(None, Some(&m), Some(Path::new("/home/u"))).is_none());
    }

    /// 没给路径但 `enabled: true` → 默认位置(即 opt-in 只需一个 bool)。
    #[test]
    fn enabled_without_path_falls_back_to_default_location() {
        let m = SystemLogConfig {
            enabled: Some(true),
            ..Default::default()
        };
        let s = resolve_system(None, Some(&m), Some(Path::new("/home/u"))).unwrap();
        assert_eq!(s.path, Path::new("/home/u").join(DEFAULT_LOG_RELATIVE));
        assert_eq!(s.max_bytes, LOG_SIZE_LIMIT);
        assert_eq!(s.keep, LOG_ARCHIVE_KEEP);
        assert!(s.rotate_on_write, "默认应在每次写时检查");
    }

    /// 全未设 → 关闭(opt-in)。这是零回归的底线。
    #[test]
    fn nothing_configured_means_disabled() {
        assert!(resolve_system(None, None, Some(Path::new("/home/u"))).is_none());
        assert!(resolve_system(None, Some(&SystemLogConfig::default()), None).is_none());
    }

    /// 拿不到 home 且要默认路径 → 关闭,不能拼相对路径写到 CWD。
    /// 显式路径则不受影响(不依赖 home)。
    #[test]
    fn default_path_without_home_disables_logging() {
        let m = SystemLogConfig {
            enabled: Some(true),
            ..Default::default()
        };
        assert!(resolve_system(None, Some(&m), None).is_none());
        let with_path = SystemLogConfig {
            enabled: Some(true),
            path: Some(PathBuf::from("/tmp/explicit.log")),
            ..Default::default()
        };
        assert_eq!(
            resolve_system(None, Some(&with_path), None).unwrap().path,
            PathBuf::from("/tmp/explicit.log")
        );
    }

    /// `~` 在 CLI 与 manifest 两侧都要展开。
    #[test]
    fn tilde_is_expanded_on_both_sides() {
        let home = dirs::home_dir().expect("测试机必有 home");
        let m = SystemLogConfig {
            enabled: Some(true),
            path: Some(PathBuf::from("~/x.log")),
            ..Default::default()
        };
        let s = resolve_system(None, Some(&m), None).unwrap();
        assert_eq!(s.path, home.join("x.log"));
        let c = resolve_system(Some(Path::new("~/y.log")), None, None).unwrap();
        assert_eq!(c.path, home.join("y.log"));
    }

    /// manifest 的 `path` 只是"开到哪里",不是开关本身:enabled 缺省 false 时
    /// 即使写了 path 也不能开日志(自带示例 manifest 正是 `enabled = false` + path).
    #[test]
    fn manifest_path_does_not_enable_logging_by_itself() {
        let home = Path::new("/home/u");
        for enabled in [None, Some(false)] {
            let m = SystemLogConfig {
                enabled,
                path: Some(PathBuf::from("/tmp/x.log")),
                ..Default::default()
            };
            assert!(
                resolve_system(None, Some(&m), Some(home)).is_none(),
                "enabled={enabled:?} 时写了 path 也不该开启"
            );
        }
    }

    /// 空串 path 按文档视为"未设":enabled=true 时落到默认位置,而不是 open("").
    #[test]
    fn empty_manifest_path_falls_back_to_the_default_location() {
        let home = Path::new("/home/u");
        let m = SystemLogConfig {
            enabled: Some(true),
            path: Some(PathBuf::from("")),
            ..Default::default()
        };
        let s = resolve_system(None, Some(&m), Some(home)).expect("应当开启");
        assert_eq!(s.path, home.join(DEFAULT_LOG_RELATIVE));
    }

    /// 越界值回退默认,不 panic、不阻断启动。
    #[test]
    fn out_of_range_values_fall_back_to_defaults() {
        let m = SystemLogConfig {
            enabled: Some(true),
            max_size_kb: Some(0),
            keep_archives: Some(0),
            ..Default::default()
        };
        let s = resolve_system(None, Some(&m), Some(Path::new("/home/u"))).unwrap();
        assert_eq!(s.max_bytes, LOG_SIZE_LIMIT);
        assert_eq!(s.keep, LOG_ARCHIVE_KEEP);
    }

    /// post_save 的默认值必须**等于**今天的常量:enabled / 200 份 / 1 MiB。
    /// 这条是「没配日志的用户零回归」的守卫。
    #[test]
    fn post_save_defaults_match_the_old_constants() {
        let s = resolve_post_save(None, Some(Path::new("/home/u")));
        assert!(s.enabled, "不配也必须照旧落盘");
        assert_eq!(s.keep, POST_SAVE_LOG_LIMIT);
        assert_eq!(s.max_bytes, POST_SAVE_LOG_SIZE_LIMIT);
        assert!(s.rotate_on_write);
        assert_eq!(s.dir, Path::new("/home/u").join(DEFAULT_POST_SAVE_DIR_REL));
        // 只配了别的字段时 enabled 仍是 true
        let partial = PostSaveLogConfig {
            keep_archives: Some(5),
            ..Default::default()
        };
        assert!(resolve_post_save(Some(&partial), Some(Path::new("/home/u"))).enabled);
    }

    /// `log_on_success` 默认 **false**:成功记录是加量,不是既有行为 —— 默认开着的话
    /// 每个用旧 manifest 的用户都会突然多出一堆成功日志.
    #[test]
    fn success_log_is_off_by_default() {
        assert!(!resolve_post_save(None, Some(Path::new("/home/u"))).log_on_success);
        let m = PostSaveLogConfig {
            log_on_success: Some(true),
            ..Default::default()
        };
        assert!(resolve_post_save(Some(&m), Some(Path::new("/home/u"))).log_on_success);
    }

    /// `enabled: false` 与显式 `dir` / 上限都要生效。
    #[test]
    fn post_save_honours_explicit_settings() {
        let m = PostSaveLogConfig {
            enabled: Some(false),
            dir: Some(PathBuf::from("/tmp/ps")),
            max_size_kb: Some(2),
            keep_archives: Some(7),
            rotate_on_write: Some(false),
            log_on_success: Some(true),
        };
        let s = resolve_post_save(Some(&m), Some(Path::new("/home/u")));
        assert!(!s.enabled);
        assert_eq!(s.dir, PathBuf::from("/tmp/ps"));
        assert_eq!(s.max_bytes, 2048);
        assert_eq!(s.keep, 7);
        assert!(!s.rotate_on_write);
        assert!(s.log_on_success);
    }

    /// 默认路径是**用户可见的事实**(写进 README 和 `--help`),所以在这里断死字面值。
    /// 其余测试一律用 `DEFAULT_LOG_RELATIVE` 拼,让这个字面值在仓库里只有一处。
    #[test]
    fn default_relative_path_is_stable() {
        assert_eq!(DEFAULT_LOG_RELATIVE, ".configen/logs/configen.log");
        assert_eq!(DEFAULT_POST_SAVE_DIR_REL, ".configen/logs/post_save");
    }

    // ------------------------------------------------------------------
    // 时间戳
    // ------------------------------------------------------------------

    /// 文件名用的紧凑时间戳:`YYYY-MM-DD_HHMMSS`,17 字符,不含空格与冒号
    /// (文件名里有空格就得处处加引号,`:` 在部分工具链上是路径分隔符)。
    /// 与 `format_local_time` 同源 —— 同一条记录的文件名与正文不能各说各的日期。
    #[test]
    fn file_stamp_has_expected_shape() {
        let at = std::time::SystemTime::now();
        let s = format_local_stamp(at);
        assert_eq!(s.len(), 17, "YYYY-MM-DD_HHMMSS 应为 17 字符:{s}");
        let b = s.as_bytes();
        for (i, c) in [(4, b'-'), (7, b'-'), (10, b'_')] {
            assert_eq!(b[i], c, "位置 {i} 应是 {}:{s}", c as char);
        }
        assert!(
            s.chars()
                .enumerate()
                .all(|(i, c)| matches!(i, 4 | 7 | 10) || c.is_ascii_digit()),
            "除分隔符外必须全是数字:{s}"
        );
        // 与正文时间戳逐段对:2026-10-15_143012 ↔ 2026-10-15 14:30:12
        let t = format_local_time(at);
        assert_eq!(&s[..10], &t[..10], "日期必须一致:{s} vs {t}");
        assert_eq!(&s[11..13], &t[11..13], "小时必须一致:{s} vs {t}");
        assert_eq!(&s[13..15], &t[14..16], "分钟必须一致:{s} vs {t}");
        assert_eq!(&s[15..17], &t[17..19], "秒必须一致:{s} vs {t}");
    }

    /// 只验形状,不验具体日期 —— 后者会让测试在跨天/跨时区时假红。
    /// 29 字符 = `YYYY-MM-DD HH:MM:SS.mmm+ZZ:ZZ`。
    #[test]
    fn timestamp_has_expected_shape() {
        let s = format_local_time(std::time::SystemTime::now());
        assert_eq!(
            s.len(),
            29,
            "YYYY-MM-DD HH:MM:SS.mmm+ZZ:ZZ 应为 29 字符:{s}"
        );
        let b = s.as_bytes();
        for (i, c) in [
            (4, b'-'),
            (7, b'-'),
            (10, b' '),
            (13, b':'),
            (16, b':'),
            (19, b'.'),
            (23, b'+'),
            (26, b':'),
        ] {
            assert_eq!(b[i], c, "位置 {i} 应是 {}:{s}", c as char);
        }
        assert!(
            s.chars().enumerate().all(|(i, c)| matches!(
                i,
                4 | 7 | 10 | 13 | 16 | 19 | 23 | 26 | 28
            ) || c.is_ascii_digit()),
            "除分隔符与偏移符号外必须全是数字:{s}"
        );
    }

    /// **毫秒必须真的取自时间源**:喂一个确定的 `UNIX_EPOCH + 1.234s`,断言 `.234`。
    ///
    /// 这条守住时间源的替换 —— 只改格式化串而不换 `from_unix_timestamp` 的话,
    /// 亚秒会静默恒为 `.000`,而形状测试查不出来(长度与分隔符都对)。
    #[test]
    fn milliseconds_come_from_the_time_source() {
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1234);
        let s = format_local_time(t);
        assert!(s.contains(".234"), "亚秒必须来自时间源,不能恒为 .000:{s}");
        // 秒也要对得上(1970-01-01 00:00:01,本地时区偏移算在内)
        assert!(s.contains(":01."), "{s}");
    }

    /// 时间戳取不到时也不能吞掉整行 —— 少个前缀好过丢一条日志.
    #[test]
    fn bad_timestamp_still_writes_the_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.log");
        let mut open = test_sink(&path, u64::MAX, 3, true);
        // UNIX_EPOCH 之前的时间 → format_local_time 返回空串.
        let before_epoch = std::time::UNIX_EPOCH - std::time::Duration::from_secs(1);
        let n = write_line_to(
            &mut open,
            before_epoch,
            "configen",
            format_args!("still here"),
        )
        .unwrap();
        drop(open);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[configen] still here\n"
        );
        assert_eq!(n, "[configen] still here\n".len());
    }

    /// 返回的字节数必须与实际写入一致 —— `write_line` 靠它累加计数决定何时轮换,
    /// 算少了就是不轮换(文件悄悄涨过上限)。
    #[test]
    fn write_line_to_reports_the_bytes_it_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.log");
        let mut open = test_sink(&path, u64::MAX, 3, false);

        let n1 = write_line_to(
            &mut open,
            std::time::SystemTime::now(),
            "configen",
            format_args!("hello {}", 42),
        )
        .unwrap();
        let len1 = std::fs::metadata(&path).unwrap().len();
        assert_eq!(n1 as u64, len1);
        assert_eq!(open.written, len1);

        // 中文正文:字节数与字符数不同,更能验出"算的是字节"
        let n2 = write_line_to(
            &mut open,
            std::time::SystemTime::now(),
            "configen-action",
            format_args!("命令 {}", "失败"),
        )
        .unwrap();
        let len2 = std::fs::metadata(&path).unwrap().len();
        assert_eq!(open.written, len2);
        assert_eq!(n1 + n2, len2 as usize);
    }

    /// 标签进方括号;主线程那档由 `current_log_tag` 保证。
    #[test]
    fn tag_appears_in_brackets() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.log");
        let mut open = test_sink(&path, u64::MAX, 3, false);
        write_line_to(
            &mut open,
            std::time::SystemTime::now(),
            "configen-serial-save",
            format_args!("boom"),
        )
        .unwrap();
        drop(open);
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(body.ends_with("[configen-serial-save] boom\n"), "{body:?}");
    }

    /// 具名线程用自己的名字;无名线程与主线程都回落到 `"configen"`。
    ///
    /// **必须在显式创建的无名线程里验** —— `cargo test` 把每个测试跑在以它自己名字
    /// 命名的线程上,测试主线程既不是"无名线程"、也不叫 `main`。
    #[test]
    fn current_log_tag_follows_the_thread_name() {
        let named = std::thread::Builder::new()
            .name("configen-action".into())
            .spawn(current_log_tag)
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(named, "configen-action");

        let unnamed = std::thread::spawn(current_log_tag).join().unwrap();
        assert_eq!(unnamed, "configen");

        // 真主线程在 rustc 1.96 上叫 "main"(`Some("main")`,不是 `None`)——
        // 用同名线程复现这条,否则真机上主线程标签会漂成 `[main]` 而单测照绿。
        let main_named = std::thread::Builder::new()
            .name("main".into())
            .spawn(current_log_tag)
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(main_named, "configen");
    }

    // ------------------------------------------------------------------
    // 运行期轮换
    // ------------------------------------------------------------------

    /// 跨过上限后原文件被重开且只含新行,老行落进 `.1`。
    ///
    /// 用一条特别长的行把上限一次顶爆:时间戳(29 字符)与行数都算在预算里,所以
    /// 用"每行固定字节"的假设写断言会在毫秒位数变化时假红。
    #[test]
    fn write_time_rotation_archives_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.log");
        let mut open = test_sink(&path, 200, 3, true);
        let big = "x".repeat(500);
        write_line_to(
            &mut open,
            std::time::SystemTime::now(),
            "configen",
            format_args!("{big}"),
        )
        .unwrap();
        write_line_to(
            &mut open,
            std::time::SystemTime::now(),
            "configen",
            format_args!("after"),
        )
        .unwrap();

        let archived = dir.path().join("c.1.log");
        assert!(archived.exists(), "跨过上限应出现 .1 归档");
        let old = std::fs::read_to_string(&archived).unwrap();
        assert!(old.contains(&big), "老内容应落进归档");
        let live = body_of(&open);
        assert!(live.ends_with("[configen] after\n"), "{live:?}");
        assert!(!live.contains(&big), "归档之后活动文件必须是干净的");
    }

    /// 轮换时重开失败(这里模拟成 `file: None`)后,下一次写入要自己把句柄开回来.
    ///
    /// 否则归档已经把计数清零,`rotate_now` 不再触发,这个 sink 会永久静音 ——
    /// 连 post_save 的记录也一起消失.
    #[test]
    fn a_lost_handle_is_reopened_on_the_next_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.log");
        let mut open = test_sink(&path, 0, 3, false);
        open.file = None;
        std::fs::remove_file(&path).unwrap();

        let n = write_line_to(
            &mut open,
            std::time::SystemTime::now(),
            "configen",
            format_args!("back"),
        )
        .unwrap();
        assert!(n > 0, "重开后应真的写出去");
        assert!(open.file.is_some(), "句柄必须被重新打开");
        assert!(body_of(&open).contains("back"));
    }

    /// `rotate_on_write: false` = 只在启动时查一次 —— 长跑期间涨过上限也**不**轮换。
    /// 这条守住开关真的有效(否则它就是个死旋钮)。
    #[test]
    fn rotation_disabled_lets_the_file_grow() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.log");
        let mut open = test_sink(&path, 200, 3, false);
        let big = "x".repeat(500);
        write_line_to(
            &mut open,
            std::time::SystemTime::now(),
            "configen",
            format_args!("{big}"),
        )
        .unwrap();
        write_line_to(
            &mut open,
            std::time::SystemTime::now(),
            "configen",
            format_args!("{big}"),
        )
        .unwrap();
        assert!(!dir.path().join("c.1.log").exists(), "关掉就不该有归档");
        assert!(body_of(&open).len() > 200, "文件应继续增长");
    }

    /// 归档后计数归零,再写满一轮要能**再**归档一次(不能只转一次就失灵),
    /// 且 `.1` 会被上一轮挤到 `.2` / `.3`,超出 `keep` 的直接丢。
    #[test]
    fn rotation_repeats_across_multiple_rounds() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.log");
        let mut open = test_sink(&path, 200, 3, true);
        for i in 0..5 {
            let big = format!("{i}:{}", "x".repeat(500));
            write_line_to(
                &mut open,
                std::time::SystemTime::now(),
                "configen",
                format_args!("{big}"),
            )
            .unwrap();
            write_line_to(
                &mut open,
                std::time::SystemTime::now(),
                "configen",
                format_args!("tick {i}"),
            )
            .unwrap();
        }
        assert!(dir.path().join("c.1.log").exists());
        assert!(dir.path().join("c.2.log").exists(), "第二轮应把它推到 .2");
        assert!(dir.path().join("c.3.log").exists(), "第三轮应把它推到 .3");
        assert!(!dir.path().join("c.4.log").exists(), "keep=3,不该有第四份");
    }

    /// 转了很多轮之后,最老的内容会被 keep 挤出去 —— 这是有意的上限,不是丢日志 bug。
    #[test]
    fn rotation_drops_content_beyond_keep() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.log");
        let mut open = test_sink(&path, 200, 3, true);
        let big = "x".repeat(500);
        write_line_to(
            &mut open,
            std::time::SystemTime::now(),
            "configen",
            format_args!("oldest {big}"),
        )
        .unwrap();
        for _ in 0..3 {
            write_line_to(
                &mut open,
                std::time::SystemTime::now(),
                "configen",
                format_args!("{big}"),
            )
            .unwrap();
            write_line_to(
                &mut open,
                std::time::SystemTime::now(),
                "configen",
                format_args!("tick"),
            )
            .unwrap();
        }
        let all: String = ["c.1.log", "c.2.log", "c.3.log"]
            .iter()
            .filter_map(|n| std::fs::read_to_string(dir.path().join(n)).ok())
            .collect();
        assert!(
            !all.contains("oldest"),
            "四轮之后最老的那份应被 keep=3 挤出去"
        );
    }

    #[test]
    fn oversized_log_is_rotated_to_dot_one() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("c.log");
        std::fs::write(&base, vec![b'x'; 2048]).unwrap();

        let n = archive_if_oversized(&base, 1024, 3);
        assert_eq!(n, 1);
        assert!(!base.exists(), "原文件应已让位");
        assert_eq!(
            std::fs::read(dir.path().join("c.1.log")).unwrap().len(),
            2048
        );
    }

    #[test]
    fn small_log_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("c.log");
        std::fs::write(&base, b"tiny").unwrap();
        assert_eq!(archive_if_oversized(&base, 1024, 3), 0);
        assert!(base.exists());
        assert!(!dir.path().join("c.1.log").exists());
    }

    /// 已有 `c.1.log` 时必须先把它挪到 `c.2.log`,不能直接覆盖 ——
    /// 否则阈值一到,上一次的日志会被静默吃掉.
    #[test]
    fn rotation_shifts_existing_archives_and_drops_oldest() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("c.log");
        std::fs::write(&base, vec![b'x'; 2048]).unwrap();
        std::fs::write(dir.path().join("c.1.log"), "middle").unwrap();
        std::fs::write(dir.path().join("c.2.log"), "oldest").unwrap();
        std::fs::write(dir.path().join("c.3.log"), "ancient").unwrap();

        assert_eq!(archive_if_oversized(&base, 1024, 3), 1);
        // c.3 越界被删;c.2 → c.3;c.1 → c.2;原 c.log → c.1
        assert!(!dir.path().join("c.4.log").exists());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("c.1.log"))
                .unwrap()
                .len(),
            2048
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("c.2.log")).unwrap(),
            "middle"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("c.3.log")).unwrap(),
            "oldest"
        );
    }

    /// 文件不存在(首次启动)时不该创建任何东西,也不该报错.
    #[test]
    fn missing_log_file_is_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            archive_if_oversized(&dir.path().join("nope.log"), 1024, 3),
            0
        );
    }

    #[test]
    fn archive_names_respect_extensionless_paths() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("bare");
        std::fs::write(&base, vec![b'x'; 2048]).unwrap();
        assert_eq!(archive_if_oversized(&base, 1024, 3), 1);
        assert!(dir.path().join("bare.1").exists());
    }

    /// **别**在这个文件里加调用 `init` / `configure` / `configure_post_save` 的测试:
    /// 它们动的是进程级 `OnceLock`,只能初始化一次,多个测试抢它必然互相干扰。
    /// 改动全局 sink 的端到端验证在 `tests/log_config_e2e_test.rs`(独占一个进程)。
    #[test]
    fn write_line_is_noop_when_disabled() {
        assert!(!is_enabled());
        write_line(format_args!("nobody {}", "listens"));
        assert_eq!(log_file_path(), None);
        // 未开 sink 时自报家门也不该打任何东西(靠 is_enabled 早退,不会 panic)
        report_active_sink("--log");
    }

    /// 未配置时 `post_save_sink()` 必须是默认值 —— post_save 默认开启,
    /// 所以「没人配过日志」这个进程状态下它照样要写。
    #[test]
    fn post_save_sink_defaults_when_unconfigured() {
        let s = post_save_sink();
        assert!(s.enabled);
        assert_eq!(s.keep, POST_SAVE_LOG_LIMIT);
        assert_eq!(s.max_bytes, POST_SAVE_LOG_SIZE_LIMIT);
    }
}
