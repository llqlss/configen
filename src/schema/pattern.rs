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
///
/// **空值不校验**(直接返回 `None`).空串在几乎所有正则下都不匹配 —— 不管作者写的是
/// `^sk-\w+$` 还是 `\d+` —— 于是"pattern 只作提示"的字段只要默认值写 `""`,一打开
/// 应用就在它下面挂一条红字「与格式不符」,而用户什么都还没做.那不是格式错,那是
/// "还没填";作者写 pattern 的本意是提示**填了之后**该长什么样.
///
/// 本仓库自己的 `examples/schema.example.toml` 就踩了这个:`api_token` 是
/// `default = ""` + `pattern = "^sk-[A-Za-z0-9_-]+$"`,那个 `sk-xxxx...` 是
/// `placeholder` —— 打开示例第一屏就有一条红色报错.
///
/// 真需要"必填"的话应该加 `required` 字段,而不是让 pattern 兼职:后者会让每个
/// 可选字段在填之前都显示成错误.
pub fn pattern_match_error(pattern: &str, value: &str, lang: crate::i18n::Lang) -> Option<String> {
    if value.is_empty() {
        return None;
    }
    with_compiled(pattern, |c| match c {
        Ok(re) if re.is_match(value) => None,
        Ok(_) => Some(crate::i18n::t_fmt(
            lang,
            "form.pattern_mismatch",
            &[("pattern", pattern)],
        )),
        Err(e) => Some(crate::i18n::t_fmt(
            lang,
            "form.pattern_invalid",
            &[("err", &e.to_string())],
        )),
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
        assert!(pattern_match_error(r"^[a-z]+$", "abc", crate::i18n::Lang::Zh).is_none());
    }

    #[test]
    fn non_matching_value_is_reported() {
        assert!(pattern_match_error(r"^[a-z]+$", "AB1", crate::i18n::Lang::Zh).is_some());
    }

    /// 空值不算「格式不符」:字段还没填,不是填错了.
    ///
    /// 四种 pattern 各钉一件事:锚定的 / 不锚定的(子串语义下空串照样不匹配)、
    /// `^$`(空值本来就匹配,用来防止有人把这条豁免误实现成"匹配才算过")、
    /// 以及连编译都过不了的 —— 后者走的是"空值直接返回 None",连正则都不碰,
    /// 所以一条 `(` 也能安全通过(它该由 `--validate` 在作者那一侧报出来).
    #[test]
    fn empty_value_is_not_an_error() {
        for pattern in [r"^[a-z]+$", r"[a-z]", r"^$", "("] {
            assert!(
                pattern_match_error(pattern, "", crate::i18n::Lang::Zh).is_none(),
                "{pattern:?} 对空值不该报错 —— 空是还没填,不是填错了"
            );
        }
    }

    /// 语义写死:**子串匹配**,不是整串匹配.
    ///
    /// 这条防的是以后有人「顺手」把它改成整串匹配 —— 那会静默改变所有既有 schema
    /// 的校验行为,而且不会有人发现.
    #[test]
    fn matching_is_substring_not_full_match() {
        assert!(pattern_match_error(r"\d+", "a1b", crate::i18n::Lang::Zh).is_none());
    }

    /// pattern 编译不了时,匹配一律判为不通过(而不是 panic).
    #[test]
    fn invalid_pattern_never_matches() {
        assert!(pattern_match_error("((", "anything", crate::i18n::Lang::Zh).is_some());
    }
}
