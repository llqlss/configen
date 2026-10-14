//! 轻量启动日志.
//!
//! 默认写入 stderr,设置 `CONFIGEN_QUIET=1` 可让 GUI 启动保持安静.
//! 落盘是 opt-in 的:见 [`resolve_log_target`]。

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static QUIET: OnceLock<bool> = OnceLock::new();

pub fn is_quiet() -> bool {
    *QUIET.get_or_init(|| {
        std::env::var("CONFIGEN_QUIET")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

/// 默认日志位置的相对部分(`$HOME/<这个>`)。
///
/// 单独抽成常量而不是在函数里内联字符串:文档、`--help` 与测试都要说到它,
/// 抄成几份就是 docs_sync 那类"同一事实多个副本"的老毛病。
pub const DEFAULT_LOG_RELATIVE: &str = ".configen/logs/configen.log";

/// [`resolve_log_target_from_env`] 的纯函数内核:所有外部输入都是参数,不读进程环境。
///
/// 优先级:`cli` > `env` > 关闭。`env` 取哨兵值(`1` / `true`,忽略大小写)时用
/// `$HOME/<DEFAULT_LOG_RELATIVE>`;其它非空值原样当路径。空串 / 纯空白视为未设。
///
/// 拿不到 `home` 时哨兵值退化为关闭,而不是拿相对路径去 CWD 建文件 —— 日志是
/// 诊断用的附属品,不该在任何情况下往当前目录扔东西。
pub fn resolve_log_target(
    cli: Option<&Path>,
    env: Option<&str>,
    home: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(p) = cli {
        return Some(p.to_path_buf());
    }
    let raw = env.map(str::trim).filter(|s| !s.is_empty())?;
    if raw == "1" || raw.eq_ignore_ascii_case("true") {
        return home.map(|h| h.join(DEFAULT_LOG_RELATIVE));
    }
    Some(PathBuf::from(raw))
}

/// 薄壳:唯一负责从进程环境取值,顺序逻辑在 [`resolve_log_target`] 里
/// (测试注入参数即可,不改进程级环境 —— 那在多线程测试进程里是数据竞争)。
pub fn resolve_log_target_from_env(cli: Option<&Path>) -> Option<PathBuf> {
    resolve_log_target(
        cli,
        std::env::var("CONFIGEN_LOG").ok().as_deref(),
        dirs::home_dir().as_deref(),
    )
}

/// 把 `SystemTime` 格式化为本地时区的 `YYYY-MM-DD HH:MM:SS`。
///
/// 取不到本地偏移时回退 UTC 而不是报错 —— 时区信息缺失不该让日志写不出来。
/// 时间戳前缀超出 `time` 的表示范围时返回空串,调用方照常写这一行(宁可少个前缀,
/// 也不能因为时间戳异常把整条日志吞掉)。
pub fn format_local_time(t: std::time::SystemTime) -> String {
    use std::fmt::Write;
    let Ok(d) = t.duration_since(std::time::UNIX_EPOCH) else {
        return String::new();
    };
    let Ok(dt) = time::OffsetDateTime::from_unix_timestamp(d.as_secs() as i64) else {
        return String::new();
    };
    let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    let fmt = time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
    let mut s = String::with_capacity(19);
    let _ = write!(
        s,
        "{}",
        dt.to_offset(offset).format(&fmt).unwrap_or_default()
    );
    s
}

/// 文件 sink。`None` = 未开启(默认)。
///
/// 存 `(路径, File)` 而不是只存 `File`:`File` 不记得自己是从哪打开的,
/// 而 `main.rs` 要打一行"日志写入 <路径>"来自报家门。
///
/// 用 `Mutex<Option<File>>` 而不是 `BufWriter`:release profile 是 `panic = "abort"`,
/// 缓冲里的内容在 abort 时直接没了 —— 而崩溃前那几行恰恰是最值钱的。
/// 每行一次 `write_all`,量级是"一次启动十几行",不值得为它引入缓冲或异步。
static LOG_SINK: OnceLock<Mutex<Option<(PathBuf, File)>>> = OnceLock::new();

/// 初始化日志 sink。只生效一次,重复调用静默忽略。
///
/// 任何失败(目录建不了 / 文件开不了)都退回"未开启"并保持 stderr 输出不变 ——
/// 日志是诊断的附属品,它自己的故障不该影响 app。
///
/// **必须在 app 构造之前调用**,否则启动期那十几行 `info!` 会先于 sink 就位而丢失。
pub fn init(target: Option<PathBuf>) {
    let opened = target.and_then(|p| {
        // 先归档再打开:打开之后句柄就指向老 inode 了,再改名字写入会落到
        // "没人认识的文件"上 —— 顺序反了会丢日志。
        archive_if_oversized(&p, LOG_SIZE_LIMIT, LOG_ARCHIVE_KEEP);
        open_log_file(&p).map(|f| (p, f))
    });
    // 已初始化过时 set 失败,丢弃即可(进程内只认第一次)。
    let _ = LOG_SINK.set(Mutex::new(opened));
}

/// 单个日志文件的大小上限(字节).超过就在下次启动时归档。
///
/// 1 MiB 对得上约 700 次启动 —— 这个 app 的日志只有"启动十几行 + 运行期零星几行",
/// 正常使用大概一年才触发一次。留着它是为了兜住"某个 bug 刷屏"这种意外。
pub const LOG_SIZE_LIMIT: u64 = 1024 * 1024;

/// 归档文件保留份数(`.1` ~ `.N`),更旧的删掉。
pub const LOG_ARCHIVE_KEEP: usize = 3;

/// 超过 `limit` 就把 `path` 轮转成 `<stem>.1.<ext>`,旧归档依次后移,超出 `keep` 的删除。
/// 返回归档次数(0 或 1)。任何 IO 失败都静默跳过 —— 清理是附带动作,
/// 不能让它把"日志已经写好了"这件事变成失败(与 `prune_post_save_logs` 同一条原则)。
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
    LOG_SINK
        .get()
        .and_then(|m| m.try_lock().ok().map(|g| g.is_some()))
        .unwrap_or(false)
}

/// 实际打开的日志文件路径(未开启时为 `None`)。
pub fn log_file_path() -> Option<PathBuf> {
    let m = LOG_SINK.get()?;
    let g = m.try_lock().ok()?;
    g.as_ref().map(|(p, _)| p.clone())
}

/// 把一行写进 sink。未开启 / 锁忙 / 写失败一律静默返回。
///
/// **锁一律 `try_lock`**:写日志的线程可能正持有别的锁,而日志锁是所有线程都会碰的
/// 那把 —— 阻塞在这里就是给死锁留门。日志锁的持有时间是一次 `write_all`(微秒级),
/// 抢不到的代价只是丢一行,远比挂住好。
pub fn write_line(args: std::fmt::Arguments<'_>) {
    let Some(m) = LOG_SINK.get() else {
        return;
    };
    let Ok(mut guard) = m.try_lock() else {
        return;
    };
    let Some(entry) = guard.as_mut() else {
        return;
    };
    let _ = write_line_to(&mut entry.1, std::time::SystemTime::now(), args);
}

/// [`write_line`] 的参数化内核:文件、时刻、内容都是参数,不碰任何全局状态。
/// 测试直接用它,绕开"`OnceLock` 只能初始化一次"的限制。
pub fn write_line_to(
    f: &mut File,
    at: std::time::SystemTime,
    args: std::fmt::Arguments<'_>,
) -> std::io::Result<()> {
    use std::io::Write;
    let stamp = format_local_time(at);
    if stamp.is_empty() {
        writeln!(f, "[configen] {args}")
    } else {
        writeln!(f, "{stamp} [configen] {args}")
    }
}

#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => {{
        if !$crate::log::is_quiet() {
            eprintln!("[configen] {}", format_args!($($arg)*));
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

    /// CLI 旗标 > 环境变量 > 关闭.三者都不给时必须是 `None`(opt-in).
    #[test]
    fn cli_flag_wins_over_env() {
        let got = resolve_log_target(
            Some(Path::new("/tmp/cli.log")),
            Some("/tmp/env.log"),
            Some(Path::new("/home/u")),
        );
        assert_eq!(got, Some(PathBuf::from("/tmp/cli.log")));
    }

    #[test]
    fn env_path_used_when_no_cli_flag() {
        let got = resolve_log_target(None, Some("/tmp/env.log"), Some(Path::new("/home/u")));
        assert_eq!(got, Some(PathBuf::from("/tmp/env.log")));
    }

    /// `CONFIGEN_LOG=1` / `=true`(忽略大小写) 是"用默认位置"的哨兵值,
    /// 与 `is_quiet()` 对 `CONFIGEN_QUIET` 的判定风格保持对称.
    #[test]
    fn env_sentinel_means_default_path() {
        for v in ["1", "true", "TRUE", "True"] {
            let got = resolve_log_target(None, Some(v), Some(Path::new("/home/u")));
            assert_eq!(
                got,
                Some(Path::new("/home/u").join(DEFAULT_LOG_RELATIVE)),
                "值 {v} 应走默认路径"
            );
        }
    }

    /// 默认路径是**用户可见的事实**(写进 README 和 `--help`),所以在这里断死字面值。
    /// 其余测试一律用 `DEFAULT_LOG_RELATIVE` 拼,让这个字面值在仓库里只有一处。
    #[test]
    fn default_relative_path_is_stable() {
        assert_eq!(DEFAULT_LOG_RELATIVE, ".configen/logs/configen.log");
    }

    /// 拿不到 home 又给了哨兵值时,只能关闭 —— 不能拼出一个相对路径写到 CWD.
    #[test]
    fn sentinel_without_home_disables_logging() {
        assert_eq!(resolve_log_target(None, Some("1"), None), None);
    }

    #[test]
    fn nothing_set_means_disabled() {
        assert_eq!(
            resolve_log_target(None, None, Some(Path::new("/home/u"))),
            None
        );
    }

    /// 空串 / 全空白不是路径,按"没设"处理 —— 否则会在 CWD 建一个名为空的怪文件.
    #[test]
    fn blank_env_is_treated_as_unset() {
        assert_eq!(resolve_log_target(None, Some(""), None), None);
        assert_eq!(resolve_log_target(None, Some("   "), None), None);
    }

    /// 只验形状,不验具体日期 —— 后者会让测试在跨天/跨时区时假红.
    #[test]
    fn timestamp_has_expected_shape() {
        let s = format_local_time(std::time::SystemTime::now());
        assert_eq!(s.len(), 19, "YYYY-MM-DD HH:MM:SS 应为 19 字符:{s}");
        let b = s.as_bytes();
        assert_eq!(b[4], b'-');
        assert_eq!(b[7], b'-');
        assert_eq!(b[10], b' ');
        assert_eq!(b[13], b':');
        assert_eq!(b[16], b':');
        assert!(
            s.chars()
                .enumerate()
                .all(|(i, c)| matches!(i, 4 | 7 | 10 | 13 | 16) || c.is_ascii_digit()),
            "除分隔符外必须全是数字:{s}"
        );
    }

    /// sink 内部逻辑用参数化入口测,不碰 `OnceLock` ——
    /// 那个只能初始化一次,进程内多个测试抢它必然互相干扰.
    #[test]
    fn write_line_to_appends_timestamped_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.log");
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        write_line_to(
            &mut f,
            std::time::SystemTime::now(),
            format_args!("hello {}", 42),
        )
        .unwrap();
        drop(f);
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(body.ends_with("[configen] hello 42\n"), "{body:?}");
        assert_eq!(body.len(), 19 + 1 + "[configen] hello 42".len() + 1);
    }

    /// 时间戳取不到时也不能吞掉整行 —— 少个前缀好过丢一条日志.
    #[test]
    fn write_line_to_survives_bad_timestamp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.log");
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        // UNIX_EPOCH 之前的时间 → format_local_time 返回空串.
        let before_epoch = std::time::UNIX_EPOCH - std::time::Duration::from_secs(1);
        write_line_to(&mut f, before_epoch, format_args!("still here")).unwrap();
        drop(f);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[configen] still here\n"
        );
    }

    /// 未 init 时 `is_enabled()` 必须是 false,而且 `write_line` 不能 panic.
    ///
    /// 依赖"本测试进程里没人调用过 `init(Some(..))`"—— 这是真的:`init` 只在
    /// `main.rs` 被调,而 lib 测试不跑 `main`。**别**在这个文件里加调用 `init` 的测试。
    #[test]
    fn write_line_is_noop_when_disabled() {
        assert!(!is_enabled());
        write_line(format_args!("nobody {}", "listens"));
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
}
