use std::path::PathBuf;

use serde::{Deserialize, Serialize};

// =============================================================================
// FontConfig: 全局字体配置(用户可在 schema / manifest 顶层声明).
// -----------------------------------------------------------------------------
// 字段都可选,所有字段缺失时等价于未配置字体,系统走 CJK 自动 fallback.
// 与 [`ConfigItem`] 上的 `size` / `color` 不同:本配置是「全局默认」,字段级
// 覆盖仍然生效;与 [`Manifest::theme`] / [`Manifest::title`] 一样属于
// 工作区级覆盖,manifest 优先于 schema.
// =============================================================================

/// 字体样式(对齐 CSS font-style).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FontStyle {
    #[default]
    Normal,
    Italic,
    Oblique,
}

impl FontStyle {
    /// 转 font-kit `Style`;`Normal`/`Italic` 一对一,`Oblique` 也对应 Italic.
    /// font-kit 内部对 oblique 的支持依赖具体 face,转换时统一按 Italic 处理.
    pub fn to_kit_style(self) -> font_kit::properties::Style {
        use font_kit::properties::Style as S;
        match self {
            FontStyle::Normal => S::Normal,
            FontStyle::Italic | FontStyle::Oblique => S::Italic,
        }
    }
}

/// 用户可配置的字体描述.任意字段缺失都允许(整体保持向后兼容).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct FontConfig {
    /// 系统字体家族名,逗号分隔可声明 fallback 链(如 `"Helvetica Neue, Helvetica, sans-serif"`).
    /// 与 `path` 同时给定时 `path` 优先.
    #[serde(default)]
    pub family: Option<String>,
    /// 字体样式:normal / italic / oblique.
    #[serde(default)]
    pub style: Option<FontStyle>,
    /// CSS font-weight 数字 100..=900.缺省 → 由 family 自身 face 决定.
    #[serde(default)]
    pub weight: Option<u16>,
    /// 本地 .ttf/.otf 绝对路径.提供时跳过 family 推断,优先级最高.
    #[serde(default)]
    pub path: Option<PathBuf>,
    /// 全局默认 label 字号(pt).会写入 ctx.style_mut().text_styles 所有 TextStyle.size.
    #[serde(default)]
    pub default_size: Option<f32>,
    /// 全局默认 label 颜色(hex "#RRGGBB" / named color).
    /// 字段级 `color` 仍可覆盖.
    #[serde(default)]
    pub default_color: Option<String>,
    /// 可选:精确选 family 下的某个 face,用关键字模糊匹配.
    /// 例 "Bold" / "Bold Italic" / "Light" / "Medium" / "Black".
    /// 匹配算法基于 weight + style 推导的关键词集合(不读 PostScript name),
    /// 不同厂商对同一 weight/style 的命名差异不影响匹配.
    /// 多关键字按 AND 语义:"Bold Italic" 要求 weight=700 + Italic 同时命中.
    /// 失败时回退到现有 weight/style best_match,不阻断启动.
    /// 仅对 family 路径生效,path 路径忽略本字段.
    #[serde(default)]
    pub face: Option<String>,
}

impl FontConfig {
    /// 是否所有字段都是 `None`/`0`/空,即视为「未配置字体」.
    /// 用于运行时判定是否需要走 CJK fallback.
    /// `family` 字段按 `family_list()` 判断 — 即 trim 后非空段才算配置.
    /// `face` 字段按 trim 后非空字符串判断.
    pub fn is_empty(&self) -> bool {
        self.family_list().is_empty()
            && self.style.is_none()
            && self.weight.is_none()
            && self.path.is_none()
            && self.default_size.is_none()
            && self
                .default_color
                .as_deref()
                .map(str::is_empty)
                .unwrap_or(true)
            && self
                .face
                .as_deref()
                .map(str::trim)
                .map(str::is_empty)
                .unwrap_or(true)
    }

    /// 把 `family` 字段拆成多个字体名的 fallback 链.
    /// 约定(对齐 CSS font-family 习惯):
    /// - 按 `,` 拆分
    /// - 每段 trim 空白
    /// - 跳过空段(`""` / `"   "` / 连续逗号)
    /// - 返回时按用户声明顺序,前面的字体优先尝试
    ///
    /// 例:`"Helvetica Neue, Helvetica, sans-serif"` →
    /// `["Helvetica Neue", "Helvetica", "sans-serif"]`
    pub fn family_list(&self) -> Vec<String> {
        match &self.family {
            None => Vec::new(),
            Some(s) => s
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
        }
    }

    /// 第一个非空 family 名字(若有),用于日志输出.
    /// 返回 `Option<String>` 而非 `Option<&str>`,避免引用临时 Vec.
    pub fn first_family(&self) -> Option<String> {
        self.family_list().into_iter().next()
    }
}
