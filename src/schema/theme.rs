//! 主题 / UI 显隐 / 标题 / 重绘间隔相关 helpers:
//! - [`effective_title`] / [`effective_repaint_interval`] — 从 schema 派生运行时标题与重绘间隔.
//! - [`effective_title_with_manifest`] / [`effective_repaint_with_manifest`] /
//!   [`theme_is_dark_with_manifest`] — 合并 manifest 后的覆盖语义.
//! - [`theme_is_dark`] (在 [`crate::schema::view`]) / [`is_dark_theme`] — 主题识别底层.
//! - [`ui_hide`] / [`ui_hide_with_manifest`] — UI 显隐开关.

#[allow(unused_imports)]
use super::*;

use crate::i18n::Lang;

/// 取 schema 标题,缺省回退 DEFAULT_TITLE
pub fn effective_title(schema: &ConfigSchema) -> &str {
    schema
        .title
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_TITLE)
}

/// 默认自动保存间隔(毫秒)
pub const DEFAULT_AUTO_SAVE_INTERVAL_MS: u64 = 150;
/// 自动保存间隔最大允许值(60s).超过视为非法 → 静默回退默认.
pub const MAX_AUTO_SAVE_INTERVAL_MS: u64 = 60_000;
/// 固定重绘间隔最大允许值(1 小时).超过视为非法 → 静默回退 None(不重绘).
pub const MAX_REPAINT_INTERVAL_MS: u64 = 3_600_000;

/// `Option<u64>` 在 `[1, max]` 范围内返回 Some(n),否则返回 None.
/// 用于 repaint_interval 这类"越界静默禁用"语义(区别于 `clamp_ms` 的 clamp).
fn in_range_or_none(ms: Option<u64>, max: u64) -> Option<u64> {
    ms.filter(|n| (1..=max).contains(n))
}

/// 校验 `repaint_interval_ms`:
/// - `None` 或 `Some(0)` → 返回 `None`,禁用固定重绘.
/// - `Some(n)` 范围 [1, MAX_REPAINT_INTERVAL_MS] → 原样返回.
/// - 越界 → 返回 `None`(静默禁用,不报错).
pub fn validate_repaint_interval(ms: Option<u64>) -> Option<u64> {
    in_range_or_none(ms, MAX_REPAINT_INTERVAL_MS)
}

/// 取 schema 配置的固定重绘间隔(已校验/归一化),None = 不做固定重绘.
pub fn effective_repaint_interval(schema: &ConfigSchema) -> Option<std::time::Duration> {
    schema
        .repaint_interval_ms
        .map(std::time::Duration::from_millis)
}

// -----------------------------------------------------------------------------
// Manifest 覆盖层 helper:优先级 manifest > schema > default.
// 三个 helper 签名一致:接收 `Option<&Manifest>`(legacy 模式等同 None),
// 永远有确定的回退路径,不返回 `Result`.用于 UI 渲染 / 主循环.
// -----------------------------------------------------------------------------

/// 计算当前生效的窗口标题(manifest.title > schema.title > DEFAULT_TITLE).
/// manifest 字段为 `Some("...")` 时用之;trim 后空串视为 None,回退 schema;
/// None → 走 schema.title;再 None → DEFAULT_TITLE.
/// `legacy_mode` 时调用方传 `None` 表示 manifest 无作用.
pub fn effective_title_with_manifest(manifest: Option<&Manifest>, schema: &ConfigSchema) -> String {
    if let Some(m) = manifest
        && let Some(s) = m.title.as_deref().map(str::trim).filter(|s| !s.is_empty())
    {
        return s.to_string();
    }
    effective_title(schema).to_string()
}

/// 认得的主题名,以及它是不是深色.**唯一一份清单**:「哪个名字算深色」与「有哪些
/// 名字」都从这里读,`--validate` 的拼写检查也从这里读 —— 分头写就会分头漏.
pub const THEMES: &[(&str, bool)] = &[("light", false), ("dark", true), ("night", true)];

/// 判断主题字符串是否代表深色主题.
/// 白名单见 [`THEMES`].其余字符串一律浅色(向后兼容未知值).
/// 与 manifest 优先级无关 —— 仅负责单值解析,优先级由 `theme_is_dark_with_manifest` 处理.
///
/// **逐字符比较,不 trim、不转小写** —— 这是全项目唯一一个不归一的字符串枚举
/// (其余十来个都先 `trim().to_ascii_lowercase()`),所以 `theme: "Dark"` 落在浅色上.
/// 这里不去"顺手改成不敏感":行为变更会让现存配置换个主题,只该由用户决定;
/// 但**不能继续不吭声** —— `--validate` 会把这种写法报出来,见 `cli::lint_schema`.
pub(crate) fn is_dark_theme(theme: &str) -> bool {
    THEMES.iter().any(|(name, dark)| *dark && *name == theme)
}

/// 计算当前生效的主题(深 / 浅).manifest 字段 `Some(t)` → 按 [`is_dark_theme`] 解析;
/// None → 走 schema.theme(同样白名单).无法识别字符串 → 浅色(用户默认).
pub fn theme_is_dark_with_manifest(manifest: Option<&Manifest>, schema: &ConfigSchema) -> bool {
    if let Some(m) = manifest
        && let Some(t) = m.theme.as_deref()
    {
        return is_dark_theme(t);
    }
    theme_is_dark(schema)
}

/// 计算当前生效的固定重绘间隔.manifest.Some(ms) 且在合法范围 → 用之;
/// 否则 → 走 schema.repaint_interval_ms.越界值静默回退 None(不重绘).
pub fn effective_repaint_with_manifest(
    manifest: Option<&Manifest>,
    schema: &ConfigSchema,
) -> Option<std::time::Duration> {
    if let Some(m) = manifest
        && let Some(n) = in_range_or_none(m.repaint_interval_ms, MAX_REPAINT_INTERVAL_MS)
    {
        return Some(std::time::Duration::from_millis(n));
    }
    effective_repaint_interval(schema)
}

/// 读取 UI 显隐开关的小工具.统一封装 `Option<UiConfig>` 的拆包,
/// 避免在 UI 渲染点重复写 `as_ref().map().unwrap_or(false)`.None → 全部 false.
///
/// 调用方直接传闭包选择字段:`ui_hide(schema, |u| u.hide_schema_path)`.
pub fn ui_hide(schema: &ConfigSchema, f: impl FnOnce(&UiConfig) -> bool) -> bool {
    schema.ui.as_ref().map(f).unwrap_or(false)
}

/// [`ui_hide`] 的镜像,给方向相反的 `show_*` 开关用(目前只有 `show_modified_marker`).
///
/// **实现与它完全相同** —— 缺省归到 `false`,对 `hide_*` 是"显示",对 `show_*` 是
/// "不显示",两个方向各自都取默认.分开命名只为调用点读起来不别扭:
/// 写成 `ui_hide(schema, |u| u.show_modified_marker)` 的话,"hide 返回 true"
/// 表达的是"要显示",下一个人必然看反.
///
/// 带 manifest 覆盖的版本见 [`ui_show_with_manifest`].
pub fn ui_show(schema: &ConfigSchema, f: impl FnOnce(&UiConfig) -> bool) -> bool {
    ui_hide(schema, f)
}

// =============================================================================
// Manifest 覆盖层 helpers:优先级 manifest.ui > schema.ui > false.
// 与 `effective_title_with_manifest` / `theme_is_dark_with_manifest` /
// `effective_repaint_with_manifest` 同样的合并语义.
// 调用方在 legacy 模式传 `None` 表示 manifest 无作用.
// =============================================================================

/// 内部小工具:合并 manifest.ui 与 schema.ui 后读取单个 bool 字段.
/// 优先级:`manifest.ui == Some(u)` → 用之;否则 → 走 schema.ui;都没有 → false.
///
/// 调用方:`ui_hide_with_manifest(manifest, schema, |u| u.hide_schema_path)`.
pub fn ui_hide_with_manifest(
    manifest: Option<&Manifest>,
    schema: &ConfigSchema,
    f: impl FnOnce(&UiConfig) -> bool,
) -> bool {
    if let Some(m) = manifest
        && let Some(u) = m.ui.as_ref()
    {
        return f(u);
    }
    schema.ui.as_ref().map(f).unwrap_or(false)
}

/// 带 manifest 覆盖的 [`ui_show`].优先级与 [`ui_hide_with_manifest`] 相同
/// (`manifest.ui > schema.ui > false`),实现直接委托给它.
///
/// 命名理由见 [`ui_show`]:读 `show_*` 的字段却调一个叫 `hide` 的函数,
/// "返回 true"表达的是"要显示",下一个人必然看反.
pub fn ui_show_with_manifest(
    manifest: Option<&Manifest>,
    schema: &ConfigSchema,
    f: impl FnOnce(&UiConfig) -> bool,
) -> bool {
    ui_hide_with_manifest(manifest, schema, f)
}

/// 界面语言 —— **只读 manifest**,schema 那份永远不生效.
///
/// 这是本文件里唯一不吃 `schema` 参数的取值函数,而签名里没有它正是重点:
/// 界面语言跟着**读者**走,不跟着配置文件走.菜单栏是全局的、不属于任何 session,
/// 若各 schema 各写一门语言,切 tab 时整条菜单栏会跟着跳.
///
/// [`UiConfig::language`] 在 schema 里仍然写得下(不留这个字段的话,老文件会撞上
/// "未知键"那条 error),只是不会被读 —— schema 里写了会有 `--validate` warning 提醒.
///
/// 返回 `None` 有三种来源:没有 manifest、manifest 没有 `ui` 段、值认不出来.
/// 前两种是"没人提要求",第三种是"写错了" —— 区分它们由 `--validate` 负责,
/// 这里只管"读得出就读,读不出就没有".
pub fn ui_language_with_manifest(manifest: Option<&Manifest>) -> Option<Lang> {
    let raw = manifest?.ui.as_ref()?.language.as_deref()?;
    Lang::from_code(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 造一份只带 `language` 的 manifest.
    fn manifest_with_language(raw: &str) -> Manifest {
        let mut m = Manifest::empty();
        m.ui = Some(UiConfig {
            language: Some(raw.to_string()),
            ..Default::default()
        });
        m
    }

    /// manifest 写了就读得出来,且认常见写法(地区码 / 大小写).
    ///
    /// 这条同时钉住**拼错不猜**:`"fr"` 回 `None` 而不是回退中文 —— 调用方要据此
    /// 报 warning,而不是让用户对着一个"写了却没生效"的配置发呆.
    #[test]
    fn ui_language_reads_what_the_manifest_says() {
        let lang = |raw: &str| ui_language_with_manifest(Some(&manifest_with_language(raw)));

        assert_eq!(lang("en"), Some(Lang::En));
        assert_eq!(lang("zh"), Some(Lang::Zh));
        assert_eq!(lang("en-US"), Some(Lang::En));
        assert_eq!(lang("ZH_CN"), Some(Lang::Zh));
        assert_eq!(lang("fr"), None, "认不出的值不该被猜成任何语言");
    }

    /// 三种"没人提要求"都给 `None`:没有 manifest、manifest 没有 `ui` 段、
    /// `ui` 段里没写 `language`.
    ///
    /// 与上一条配对 —— 缺了这一条,一个永远返回 `Some(Lang::En)` 的实现也能全绿.
    #[test]
    fn ui_language_is_silent_when_nobody_asked_for_one() {
        assert_eq!(ui_language_with_manifest(None), None, "没有 manifest");

        let mut no_ui = Manifest::empty();
        no_ui.ui = None;
        assert_eq!(
            ui_language_with_manifest(Some(&no_ui)),
            None,
            "manifest 没有 ui 段"
        );

        let mut no_lang = Manifest::empty();
        no_lang.ui = Some(UiConfig::default());
        assert_eq!(
            ui_language_with_manifest(Some(&no_lang)),
            None,
            "ui 段里没写 language"
        );
    }
}
