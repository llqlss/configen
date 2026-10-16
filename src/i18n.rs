//! 界面文案的中英双语查表.
//!
//! **语言是参数,不是全局状态** —— 这是本模块唯一的设计决定,两个理由:
//!
//! 1. **测试并行跑**.仓库里有二十来处断言直接钉中文文案(`shows(&texts, "未保存")`),
//!    而进程级的 `set_locale("en")` 会让**别的**测试里的同一句话忽然变成英文 ——
//!    一种只在调度顺序恰好踩中时才红的 flaky,而它的成因离症状很远.
//!    语言挂在 `ConfigApp` 上、当参数传下去,就没有这个共享状态.
//! 2. **egui 是即时模式**,界面每帧重建.于是切语言 = 改一个字段 + 请求重绘,
//!    不需要任何通知/订阅机制 —— 那种机制存在的意义是让已经建好的控件更新,
//!    而这里每帧都是新建的.
//!
//! 文案放在 `locales/*.toml`,由 `include_str!` 在编译期嵌进来:没有运行期文件 IO,
//! 也就没有"语言文件找不到"这种启动期失败.

use std::collections::HashMap;
use std::sync::LazyLock;

/// 界面语言.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    /// 中文.**默认值** —— 现有界面全是中文写死的,默认它才能让既有测试与既有观感
    /// 一个字都不变.
    #[default]
    Zh,
    /// 英文.
    En,
}

/// 中文表.
///
/// `include_str!` 在编译期把文件内容嵌进二进制 —— 没有运行期文件 IO,也就没有
/// "语言文件找不到 / 被删了"这种启动期失败.本程序是分发的 `.app`,那正是最容易
/// 发生的环境.
static ZH: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| parse_table(include_str!("../locales/zh.toml")));

/// 英文表.
static EN: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| parse_table(include_str!("../locales/en.toml")));

/// 解析一张编译期嵌进来的表.
///
/// `expect` 而不是把 `Result` 往上递:这里唯一能失败的是 TOML 语法写错了,而那句
/// 话在改文案的当下就该炸 —— 表在第一次查表时解析,而下一条测试跑一次就会撞上.
/// 递出去只会让"文案少个引号"变成用户那边的一次启动崩溃.
fn parse_table(src: &str) -> HashMap<String, String> {
    toml::from_str(src).expect("locales/*.toml 解析失败 —— 语法写错了")
}

/// 取一条文案.
///
/// `key` 不存在时**原样返回 key** —— 界面上会直接冒出 `menu.file` 这样一行字,
/// 一眼就能看出漏了哪条,而不是悄悄显示成空白(那是用户没法报告、我们也无从发现的形态).
///
/// `key` 收 `&'static str` 而不是 `&str`:文案的 key 就该是写在代码里的常量,
/// 这条签名让"拼接出来的 key"在编译期就过不去.
pub fn t(lang: Lang, key: &'static str) -> &'static str {
    let table = match lang {
        Lang::Zh => &*ZH,
        Lang::En => &*EN,
    };
    table.get(key).map(String::as_str).unwrap_or(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 同一条 key 在两种语言下各取各的.
    ///
    /// 钉的是「按 `lang` 分流」这件事:一个忽略参数、永远返回中文的实现能过前一半,
    /// 两边一起钉才拦得住.
    #[test]
    fn t_returns_the_text_of_the_requested_language() {
        assert_eq!(t(Lang::Zh, "menu.file"), "文件");
        assert_eq!(t(Lang::En, "menu.file"), "File");
    }

    /// 表里没有的 key **原样返回 key**,不是空串、也不是 panic.
    ///
    /// 两者都是"静默"的形态:空串让界面缺一块,panic 让整个程序退出 ——
    /// 而用户面对的只是"漏了一条文案"这种小事.
    #[test]
    fn a_missing_key_falls_back_to_the_key_itself() {
        assert_eq!(t(Lang::Zh, "no.such.key"), "no.such.key");
        assert_eq!(t(Lang::En, "no.such.key"), "no.such.key");
    }

    /// 两张表的 key 必须**一模一样**.
    ///
    /// Rust 的类型系统看不见 TOML 里少了一行 —— 漏翻在编译期是隐形的,只能靠这条守着.
    ///
    /// 同时钉**非空**:两边都是空表时"key 集合相等"恒真,这条测试就成了一句永远成立的
    /// 空话.仓库里那些「噪音闸门」断言是同款理由 —— 只断言"没画错"的测试,
    /// 一个什么都不画的实现也能过.
    #[test]
    fn both_tables_have_exactly_the_same_keys() {
        fn sorted_keys(table: &HashMap<String, String>) -> Vec<&str> {
            let mut k: Vec<&str> = table.keys().map(String::as_str).collect();
            k.sort_unstable();
            k
        }

        let (zh, en) = (sorted_keys(&ZH), sorted_keys(&EN));
        assert!(
            !zh.is_empty(),
            "中文表是空的 —— 编译期嵌入那份根本没被读进来"
        );
        assert_eq!(zh, en, "两张表的 key 对不上 —— 有一边漏了");
    }
}
