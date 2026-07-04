//! 启动期日志工具
//!
//! 默认通过 stderr 输出（开发期友好）。
//! 设置 `CONFIGEN_QUIET=1` 可抑制所有 info 日志（适合 .app GUI 启动）。
//!
//! 用法：
//!   `use crate::log;` 然后 `log::info!("foo {}", bar);`

use std::sync::OnceLock;

static QUIET: OnceLock<bool> = OnceLock::new();

pub(crate) fn is_quiet() -> bool {
    *QUIET.get_or_init(|| {
        std::env::var("CONFIGEN_QUIET")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

macro_rules! info {
    ($($arg:tt)*) => {{
        if !$crate::log::is_quiet() {
            eprintln!("[configen] {}", format_args!($($arg)*));
        }
    }};
}

pub(crate) use info;
