//! 轻量启动日志.
//!
//! 默认写入 stderr,设置 `CONFIGEN_QUIET=1` 可让 GUI 启动保持安静.
//! 落盘是 opt-in 的:见 [`resolve_log_target`]。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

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

#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => {{
        if !$crate::log::is_quiet() {
            eprintln!("[configen] {}", format_args!($($arg)*));
        }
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
}
