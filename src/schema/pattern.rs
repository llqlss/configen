//! `pattern` 字段的正则编译与匹配.schema 层纯函数(不依赖 egui / 用户输入事件).
//!
//! 每个 pattern 字符串只编译一次,缓存在进程级 memo 上.缓存放进程而不是挂到
//! schema 结构体上,是因为两条路都不通:
//! - [`ItemResolvedView`](crate::schema::style::ItemResolvedView) 是 `Copy` 结构
//!   (渲染热路径按值复制),装不下非 `Copy` 的 `Regex`;
//! - 给 `ConfigSchema` / `SchemaSession` 加字段的代价远大于收益 —— 它们的 struct
//!   字面量在仓库里有几十处,见 `docs/development.md` 里的说明.
//!
//! 项目里已有两个同款先例:`io::SERIAL_WORKERS` 与 `app::LOCAL_OFFSET`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use regex::Regex;

use super::ConfigSchema;

/// pattern 原文 → 编译结果.`Ok` 是可用的 `Regex`,`Err` 是 regex crate 的错误文本.
///
/// poison 恢复沿用 `io::SERIAL_WORKERS` 的写法:缓存内容不会因为某个线程 panic
/// 而失效,没必要把 poison 传染给后续所有调用.
static PATTERN_CACHE: LazyLock<Mutex<HashMap<String, Result<Regex, String>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn with_compiled<R>(pattern: &str, f: impl FnOnce(&Result<Regex, String>) -> R) -> R {
    let mut cache = PATTERN_CACHE.lock().unwrap_or_else(|p| p.into_inner());
    let slot = cache
        .entry(pattern.to_string())
        .or_insert_with(|| Regex::new(pattern).map_err(|e| e.to_string()));
    f(slot)
}

/// pattern 本身是不是合法正则.`Err` 里是 regex crate 的错误文本.
pub fn compile_pattern(pattern: &str) -> Result<(), String> {
    with_compiled(pattern, |c| c.as_ref().map(|_| ()).map_err(|e| e.clone()))
}

/// 值是否满足 pattern.
///
/// 返回 `None` = 通过;`Some(msg)` = 不匹配,或 pattern 本身编译不了.
///
/// **匹配语义是「子串匹配」**,与 `Regex::is_match` 一致 —— 要整串匹配请自己在
/// pattern 里写 `^...$`.这条语义必须写进 README:它是 schema 作者最容易踩的坑.
pub fn pattern_match_error(pattern: &str, value: &str) -> Option<String> {
    with_compiled(pattern, |c| match c {
        Ok(re) if re.is_match(value) => None,
        Ok(_) => Some(format!("与格式不符:{pattern}")),
        Err(e) => Some(format!("pattern 无法编译:{e}")),
    })
}

/// load 期预热:把 schema 里每个非空 pattern 编译一次.
///
/// 预热只是把编译成本从「第一次画这一帧」挪到加载期,不承担正确性 —— memo 是
/// 惰性的,不预热结果也一样.
pub fn warm_pattern_cache(schema: &ConfigSchema) {
    for item in schema.all_items() {
        let Some(p) = item
            .pattern
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let _ = compile_pattern(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_pattern_compiles() {
        assert!(compile_pattern(r"^[a-z]+$").is_ok());
    }

    #[test]
    fn invalid_pattern_reports_error() {
        let err = compile_pattern("((").unwrap_err();
        assert!(!err.is_empty(), "非法正则应给出 regex crate 的错误文本");
    }

    #[test]
    fn matching_value_passes() {
        assert!(pattern_match_error(r"^[a-z]+$", "abc").is_none());
    }

    #[test]
    fn non_matching_value_is_reported() {
        assert!(pattern_match_error(r"^[a-z]+$", "AB1").is_some());
    }

    /// 语义写死:**子串匹配**,不是整串匹配.
    ///
    /// 这条防的是以后有人「顺手」把它改成整串匹配 —— 那会静默改变所有既有 schema
    /// 的校验行为,而且不会有人发现.
    #[test]
    fn matching_is_substring_not_full_match() {
        assert!(pattern_match_error(r"\d+", "a1b").is_none());
    }

    /// pattern 编译不了时,匹配一律判为不通过(而不是 panic).
    #[test]
    fn invalid_pattern_never_matches() {
        assert!(pattern_match_error("((", "anything").is_some());
    }
}
