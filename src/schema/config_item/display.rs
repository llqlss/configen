//! `ConfigItem` 的展示层 getter.
//!
//! 把字符串字段 (`color` / `size` / `multiline_rows`) 解析为 UI 层直接消费的形式:
//! - 颜色 → `Option<Color32>` (走 `parse_color`)
//! - 多行 → `effective_multiline` / `effective_multiline_rows`
//!
//! 不涉及枚举类型 (对齐/强调等),见 `enums` 子模块.

use super::super::ConfigItem;
use crate::schema::format::parse_color;

impl ConfigItem {
    /// 返回 label 字号 (pt).None 表示"沿用主题默认".
    pub fn label_font_size(&self) -> Option<f32> {
        self.size
    }

    /// 解析后的实际多行模式.0 和 None 都是单行,只有 `multiline_rows > 0` 才算多行.
    pub fn effective_multiline(&self) -> bool {
        self.multiline_rows.map(|n| n > 0).unwrap_or(false)
    }

    /// 解析后的实际行数:仅在多行时调用.调用方保证 `effective_multiline() == true`,
    /// 这里 `.filter().unwrap_or(1)` 是安全的.
    pub fn effective_multiline_rows(&self) -> u32 {
        self.multiline_rows.filter(|&n| n > 0).unwrap_or(1)
    }

    /// `color` 字段 → `egui::Color32`.接受 hex `"#RRGGBB"` / `"#RGB"`,或 named color.
    /// 字段级 `color` 始终优先;`None` 时回退到 `fallback`
    /// (通常来自 `FontConfig::default_color`),仍为 `None` 则让 UI 用主题默认.
    pub fn label_color(&self, fallback: Option<egui::Color32>) -> Option<egui::Color32> {
        if let Some(raw) = self.color.as_deref() {
            return parse_color(raw);
        }
        fallback
    }
}
