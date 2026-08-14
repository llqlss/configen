//! 主题 / UI 显隐 / 标题 / 重绘间隔相关 helpers:
//! - [`effective_title`] / [`effective_repaint_interval`] — 从 schema 派生运行时标题与重绘间隔.
//! - [`effective_title_with_manifest`] / [`effective_repaint_with_manifest`] /
//!   [`theme_is_dark_with_manifest`] — 合并 manifest 后的覆盖语义.
//! - [`theme_is_dark_inline`] / [`is_dark_theme`] — 主题识别底层.
//! - [`ui_hide_*`] / [`format_label`] — UI 显隐开关与 schema 路径标签.

#[allow(unused_imports)]
use super::*;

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

/// 判断主题字符串是否代表深色主题.
/// 白名单:`"dark"`、`"night"`.其余字符串一律浅色(向后兼容未知值).
/// 与 manifest 优先级无关 —— 仅负责单值解析,优先级由 `theme_is_dark_with_manifest` 处理.
pub(crate) fn is_dark_theme(theme: &str) -> bool {
    matches!(theme, "dark" | "night")
}

/// 计算当前生效的主题(深 / 浅).manifest 字段 `Some(t)` → 按 [`is_dark_theme`] 解析;
/// None → 走 schema.theme(同样白名单).无法识别字符串 → 浅色(用户默认).
pub fn theme_is_dark_with_manifest(manifest: Option<&Manifest>, schema: &ConfigSchema) -> bool {
    if let Some(m) = manifest
        && let Some(t) = m.theme.as_deref()
    {
        return is_dark_theme(t);
    }
    theme_is_dark_inline(schema)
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

/// 内部小工具:对 schema.theme 做深色判断(白名单 `"dark"` / `"night"`).
/// 与 `app::theme_is_dark` 共用 [`is_dark_theme`] 解析逻辑,
/// 仅留在这里以便 `theme_is_dark_with_manifest` 在不依赖 app 模块的前提下完成 fallback.
fn theme_is_dark_inline(schema: &ConfigSchema) -> bool {
    schema.theme.as_deref().is_some_and(is_dark_theme)
}

/// 读取 UI 显隐开关的小工具.统一封装 `Option<UiConfig>` 的拆包,
/// 避免在 UI 渲染点重复写 `as_ref().map().unwrap_or(false)`.None → 全部 false.
fn ui_hide(schema: &ConfigSchema, f: impl FnOnce(&UiConfig) -> bool) -> bool {
    schema.ui.as_ref().map(f).unwrap_or(false)
}

/// 顶部菜单 "Open" 按钮是否被隐藏.
pub fn ui_hide_open_button(schema: &ConfigSchema) -> bool {
    ui_hide(schema, |u| u.hide_open_button)
}

/// 中央面板顶部 "schema: <path>" 行是否被隐藏.
pub fn ui_hide_schema_path(schema: &ConfigSchema) -> bool {
    ui_hide(schema, |u| u.hide_schema_path)
}

/// 中央面板顶部 "output: <path>" 行是否被隐藏(不影响 Show in Finder 按钮).
pub fn ui_hide_output_path(schema: &ConfigSchema) -> bool {
    ui_hide(schema, |u| u.hide_output_path)
}

/// 中央面板顶部 "Show in Finder" 按钮是否被隐藏(与 `hide_output_path` 独立).
pub fn ui_hide_show_in_finder_button(schema: &ConfigSchema) -> bool {
    ui_hide(schema, |u| u.hide_show_in_finder_button)
}

/// 整个顶部菜单栏 (File / Edit / View) 是否被隐藏.
/// 隐藏后键盘快捷键仍生效(kbd 模块独立工作);help 弹窗也可触发对应动作.
pub fn ui_hide_menu_bar(schema: &ConfigSchema) -> bool {
    ui_hide(schema, |u| u.hide_menu_bar)
}

/// 顶部 tab 标签栏是否被隐藏(manifest 多 session 模式).
/// legacy 模式无效(tab bar 本来就不渲染).
/// 隐藏后用户仍可通过左侧 sidebar 激活 schema.
pub fn ui_hide_tab_bar(schema: &ConfigSchema) -> bool {
    ui_hide(schema, |u| u.hide_tab_bar)
}

// =============================================================================
// Manifest 覆盖层 helpers:优先级 manifest.ui > schema.ui > false.
// 与 `effective_title_with_manifest` / `theme_is_dark_with_manifest` /
// `effective_repaint_with_manifest` 同样的合并语义.
// 调用方在 legacy 模式传 `None` 表示 manifest 无作用.
// =============================================================================

/// 内部小工具:合并 manifest.ui 与 schema.ui 后读取单个 bool 字段.
/// 优先级:`manifest.ui == Some(u)` → 用之;否则 → 走 schema.ui;都没有 → false.
fn ui_hide_with_manifest(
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

/// 见 [`ui_hide_open_button`] —— 加 manifest 覆盖层.
pub fn ui_hide_open_button_with_manifest(
    manifest: Option<&Manifest>,
    schema: &ConfigSchema,
) -> bool {
    ui_hide_with_manifest(manifest, schema, |u| u.hide_open_button)
}

/// 见 [`ui_hide_schema_path`] —— 加 manifest 覆盖层.
pub fn ui_hide_schema_path_with_manifest(
    manifest: Option<&Manifest>,
    schema: &ConfigSchema,
) -> bool {
    ui_hide_with_manifest(manifest, schema, |u| u.hide_schema_path)
}

/// 见 [`ui_hide_output_path`] —— 加 manifest 覆盖层.
pub fn ui_hide_output_path_with_manifest(
    manifest: Option<&Manifest>,
    schema: &ConfigSchema,
) -> bool {
    ui_hide_with_manifest(manifest, schema, |u| u.hide_output_path)
}

/// 见 [`ui_hide_show_in_finder_button`] —— 加 manifest 覆盖层.
pub fn ui_hide_show_in_finder_button_with_manifest(
    manifest: Option<&Manifest>,
    schema: &ConfigSchema,
) -> bool {
    ui_hide_with_manifest(manifest, schema, |u| u.hide_show_in_finder_button)
}

/// 见 [`ui_hide_menu_bar`] —— 加 manifest 覆盖层.
pub fn ui_hide_menu_bar_with_manifest(
    manifest: Option<&Manifest>,
    schema: &ConfigSchema,
) -> bool {
    ui_hide_with_manifest(manifest, schema, |u| u.hide_menu_bar)
}

/// 见 [`ui_hide_tab_bar`] —— 加 manifest 覆盖层.
pub fn ui_hide_tab_bar_with_manifest(
    manifest: Option<&Manifest>,
    schema: &ConfigSchema,
) -> bool {
    ui_hide_with_manifest(manifest, schema, |u| u.hide_tab_bar)
}

/// 顶部 `schema: <path>` 一行后追加的 format 标签.
///
/// 当 schema 显式声明 `output.format = "toml"` 时返回 `Some("(format: toml)")`,
/// 缺省 / json 时返回 `Some("(format: json)")` 让用户始终看得到当前生效的格式.
/// 没有 `output` 配置时返回 None(schema 完全没有 output 概念,标签也无需展示).
pub fn format_label(schema: &ConfigSchema) -> Option<String> {
    let cfg = schema.output.as_ref()?;
    Some(format!("(format: {})", cfg.format.as_str()))
}
