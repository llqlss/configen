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

impl Lang {
    /// 语言的稳定代码 —— 写进 manifest 示例与 `app.ron` 的就是它.
    ///
    /// 用 `zh` / `en` 而不是 `zh-CN` / `en-US`:这个软件只有一门中文、一门英文,
    /// 地区变体(简繁、英美拼写)一个都不区分 —— 写成 `zh-CN` 只是给未来留一个
    /// 兑现不了的承诺.
    pub fn code(self) -> &'static str {
        match self {
            Lang::Zh => "zh",
            Lang::En => "en",
        }
    }

    /// 解析 [`code`](Self::code) 写出的值,外加用户手写时的常见变体.
    ///
    /// 只按**第一段**判定(`-` / `_` 都算分隔符),所以 `zh-Hant-TW` 归中文、
    /// `en_US` 归英文.认不出时返回 `None` 而不是"默认中文"—— "写错了"和"没写"
    /// 是两回事:前者要在 `--validate` 里报出来.
    pub fn from_code(raw: &str) -> Option<Lang> {
        match raw.trim().to_ascii_lowercase().split(['-', '_']).next()? {
            "zh" => Some(Lang::Zh),
            "en" => Some(Lang::En),
            _ => None,
        }
    }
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

/// 取一条带占位符的文案,把 `{name}` 换成实参.
///
/// **整句连同占位符一起放在表里**,而不是在 Rust 侧拼"前半段 + 变量 + 后半段":
/// 那样译者看不到完整句子(中文的"个配置文件还有…"脱离前半截根本读不成话),而且
/// 语序一换就再也拼不出来.这里只做替换,算不上模板引擎.
///
/// 没传的占位符**原样留在串里** —— 与 [`t`] 缺 key 返回 key 同一个思路:让它在界面上
/// 显形(用户看得见 `{count}` 就知道这儿有问题),而不是悄悄变成空白.
///
/// 两个 `{}` 只是普通字符,不会被当成占位符 —— 占位符必须有名字.
pub fn t_fmt(lang: Lang, key: &'static str, args: &[(&str, &str)]) -> String {
    let mut out = t(lang, key).to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// 启动时该用哪门语言.
///
/// 三个输入分别是:**manifest 现在写的**、**用户上次手动选的**、**上次生效过的
/// manifest 值**(都记在 `app.ron` 里).规则一句话:**manifest 变了就听 manifest,
/// 没变就听用户**.
///
/// 为什么不是"manifest 永远赢":那等于用户的切换白做 —— 切完重启又弹回去.
/// 为什么不是"用户永远赢":用户改了 manifest 却看不到任何变化,会以为配置写错了.
/// 记住"上次生效的 manifest 值"才把两头都占住:作者改配置立刻见效,平时尊重读者.
///
/// 三格边界:manifest 里**删掉** language(从 `Some` 变 `None`)也算"变了",此时没有
/// 任何一方要求某门语言,退回用户上次的选择.
pub fn resolve_startup_lang(
    manifest: Option<Lang>,
    saved: Option<Lang>,
    saved_from_manifest: Option<Lang>,
) -> Lang {
    if manifest == saved_from_manifest {
        // manifest 一个字没动 —— 用户手动选的那门说了算.
        return saved.unwrap_or_default();
    }
    // manifest 变了(新增 / 改值 / 删掉).删掉时它是 `None`,没有任何一方要求某门
    // 语言,于是退回用户上次的选择 —— 而不是硬掰回默认中文.
    manifest.or(saved).unwrap_or_default()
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

    /// 带变量的文案:整句(含 `{count}` 这样的占位符)放在表里,变量由 [`t_fmt`] 填.
    ///
    /// 钉的是**整句进表**这件事本身 —— 把句子拆成"前半段 + 变量 + 后半段"三个片段
    /// 也能拼出同样的中文,但那样译者看不到完整句子,而且语序一换(变量该放句尾的
    /// 语言)就再也拼不出来.
    #[test]
    fn t_fmt_fills_in_the_placeholders() {
        assert_eq!(
            t_fmt(Lang::Zh, "confirm.close.body", &[("count", "3")]),
            "3 个配置文件还有未保存的修改,直接关闭会丢掉它们."
        );
        assert_eq!(
            t_fmt(Lang::En, "confirm.close.body", &[("count", "3")]),
            "3 config file(s) have unsaved changes. Quitting now will discard them."
        );
    }

    /// 同一个 key 在两张表里的占位符必须**一一对应**.
    ///
    /// 少写一个 `{name}`,那句英文就会永远缺一块 —— 而它在编译期完全隐形,查表也查
    /// 不出(两边都是合法的字符串).这类错误的唯一暴露时机是用户看到那句话的时候.
    ///
    /// 与 `both_tables_have_exactly_the_same_keys` 配对:那条管"有没有",这条管"对不对".
    #[test]
    fn both_tables_use_the_same_placeholders() {
        /// 抽出 `{...}` 里的名字,排序后返回.
        fn placeholders(s: &str) -> Vec<&str> {
            let mut out = Vec::new();
            let mut rest = s;
            while let Some(open) = rest.find('{')
                && let Some(close) = rest[open..].find('}')
            {
                out.push(&rest[open + 1..open + close]);
                rest = &rest[open + close + 1..];
            }
            out.sort_unstable();
            out
        }

        for (key, zh) in ZH.iter() {
            let en = EN.get(key).expect("两张表的 key 已经由另一条测试保证一致");
            assert_eq!(
                placeholders(zh),
                placeholders(en),
                "{key} 的占位符对不上 —— 中文 {zh:?} / 英文 {en:?}"
            );
        }
    }

    /// `code()` 与 `from_code()` 必须互为逆.
    ///
    /// 手写两份字符串表最容易出的错是"新加一门语言,只改了 `code()` 没改
    /// `from_code()`"—— 那会让**持久化的值读不回来**(用户重启后语言复位),而两边
    /// 各自的单元测试都还是绿的.遍历一遍才拦得住.
    #[test]
    fn code_and_from_code_round_trip_for_every_language() {
        for lang in [Lang::Zh, Lang::En] {
            assert_eq!(
                Lang::from_code(lang.code()),
                Some(lang),
                "{lang:?} 的 code 往返不回来"
            );
        }
    }

    /// `from_code` 认下这些写法:大小写、`-` / `_` 分隔的地区码与文字变体、首尾空白.
    ///
    /// 用户在 manifest 里手写 `"en-US"` 或 `"ZH_CN"` 是很自然的 —— 这些不该被算作
    /// "未知语言"然后静默回退中文,那正是"我明明写了 en 怎么还是中文"的成因.
    ///
    /// `zh-Hant-TW` 也归到中文:这个软件只有一门中文,不区分简繁 —— 与其拒绝,
    /// 不如认下来(用户想要的是"中文界面",我们给得出).
    #[test]
    fn from_code_accepts_the_common_spellings() {
        for (raw, want) in [
            ("zh", Lang::Zh),
            ("zh-CN", Lang::Zh),
            ("zh_CN", Lang::Zh),
            ("ZH", Lang::Zh),
            ("zh-Hans", Lang::Zh),
            ("zh-Hant-TW", Lang::Zh),
            ("en", Lang::En),
            ("en-US", Lang::En),
            ("En_GB", Lang::En),
            ("  en  ", Lang::En),
        ] {
            assert_eq!(Lang::from_code(raw), Some(want), "{raw:?} 该认成 {want:?}");
        }
    }

    /// 配对断言:`from_code` 不能**什么都认**.
    ///
    /// 一个 `unwrap_or(Lang::Zh)` 的实现能过上一条的每一格 —— 它只是把"未知"也
    /// 吞成了中文.这条钉住"未知就是未知":调用方要据此报 warning,而不是让用户
    /// 对着一个没生效的配置发呆.
    ///
    /// `"cn"` 在拒绝之列:它是**国家码**,不是语言码 —— 按语言码解析就认不出它,
    /// 而写错的人需要被告知,不是被猜中.
    #[test]
    fn from_code_rejects_anything_else() {
        for raw in ["", "  ", "fr", "zhh", "english", "cn", "中"] {
            assert_eq!(Lang::from_code(raw), None, "{raw:?} 不该被认成任何语言");
        }
    }

    /// 启动语言判定 —— 七种组合逐格穷举.
    ///
    /// 逐格而不是"挑几条关键的":这张表就是全部逻辑,而**每一格的错法都不同**
    /// (用户切了没保住 / 作者改了没生效 / 删了配置后回不去),只测中间那两格的话,
    /// 剩下五格的错都只在用户那边才暴露.
    #[test]
    fn resolve_startup_lang_covers_every_combination() {
        use Lang::{En, Zh};

        // (manifest 现在写的, 上次记录的 manifest 值, 用户的选择, 期望, 这格在说什么)
        let cases = [
            (None, None, None, Zh, "全新用户:没配置、没记录、没选过"),
            (None, None, Some(En), En, "用户切过英文,manifest 全程没意见"),
            (Some(En), None, None, En, "manifest 首次写 en"),
            (
                Some(En),
                None,
                Some(Zh),
                En,
                "manifest 新增 en —— 盖过用户上次选的 zh",
            ),
            (
                Some(En),
                Some(En),
                Some(Zh),
                Zh,
                "manifest 没变 —— 听用户的",
            ),
            (
                Some(Zh),
                Some(En),
                Some(Zh),
                Zh,
                "manifest 从 en 改到 zh —— 复位",
            ),
            (
                None,
                Some(En),
                Some(Zh),
                Zh,
                "manifest 删掉 language —— 回到用户的选择",
            ),
        ];

        for (manifest, from_manifest, saved, want, why) in cases {
            assert_eq!(
                resolve_startup_lang(manifest, saved, from_manifest),
                want,
                "{why}(manifest={manifest:?} 记录={from_manifest:?} 用户={saved:?})"
            );
        }
    }
}
