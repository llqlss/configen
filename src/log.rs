//! 轻量启动日志.
//!
//! 默认写入 stderr,设置 `CONFIGEN_QUIET=1` 可让 GUI 启动保持安静.

use std::sync::OnceLock;

static QUIET: OnceLock<bool> = OnceLock::new();

pub fn is_quiet() -> bool {
    *QUIET.get_or_init(|| {
        std::env::var("CONFIGEN_QUIET")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => {{
        if !$crate::log::is_quiet() {
            eprintln!("[configen] {}", format_args!($($arg)*));
        }
    }};
}
