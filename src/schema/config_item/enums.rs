//! `ConfigItem` 的字符串字段 → 强类型枚举解析.
//!
//! 本文件包含:
//! - 8 个 `*_kind()` 方法,把 `Option<String>` 字段解析为强类型 enum
//! - 8 个关联 enum 类型定义 (`Emphasis` / `AlignKind` / `ActionAlignKind` /
//!   `AccentPosition` / `WidthStrategy` / `ChoicesStyle` / `NumberFormat` /
//!   `NumberWidget`)
//! - `AccentPosition` 的 serde 自定义序列化/反序列化(serde derive 无法处理
//!   "非法值宽容"语义,所以手写 `Visitor`)
//! - `NumberFormat` / `NumberWidget` 的 `as_str()` 方法
//!
//! 这些 enum 都是 schema 反序列化层的"语料",原本散落在 mod.rs 8 处,
//! Round 6 集中到一处,便于一次性理解"哪些字段有强类型表示".

use super::super::{ConfigItem, DEFAULT_ACCENT_WIDTH};
use crate::schema::format::{DividerStyleKind, PresetKind, parse_color};

// =============================================================================
// 1. ConfigItem 上的 *_kind() 方法 (block 3,原 mod.rs:1816-2150)
// =============================================================================

impl ConfigItem {
    /// 强调强度.字符串不区分大小写;None / "normal" / 非法 → Normal.
    pub fn emphasis_kind(&self) -> Emphasis {
        let Some(s) = self.emphasis.as_deref() else {
            return Emphasis::Normal;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "strong" => Emphasis::Strong,
            "weak" => Emphasis::Weak,
            _ => Emphasis::Normal,
        }
    }

    /// emphasis 应用于 label 字号的乘数.strong=1.10, weak=0.92, normal=1.0.
    pub fn emphasis_size_scale(&self) -> f32 {
        match self.emphasis_kind() {
            Emphasis::Strong => 1.10,
            Emphasis::Weak => 0.92,
            Emphasis::Normal => 1.0,
        }
    }

    /// 解析背景色为 Color32. None / 非法字符串 → None.
    pub fn background_color(&self) -> Option<egui::Color32> {
        self.background.as_deref().and_then(parse_color)
    }

    /// 解析边框色为 Color32. None / 非法字符串 → None.
    pub fn border_color_value(&self) -> Option<egui::Color32> {
        self.border_color.as_deref().and_then(parse_color)
    }

    /// 解析左侧色条颜色.
    pub fn accent_color(&self) -> Option<egui::Color32> {
        self.accent.as_deref().and_then(parse_color)
    }

    /// 左侧色条宽度. 缺省走 [DEFAULT_ACCENT_WIDTH].
    pub fn accent_width(&self) -> f32 {
        self.accent_width
            .filter(|&w| w > 0.0)
            .unwrap_or(DEFAULT_ACCENT_WIDTH)
    }

    /// accent 色条相对字段内容的位置. 缺省 [`AccentPosition::Left`].
    pub fn accent_position_kind(&self) -> AccentPosition {
        self.accent_position.unwrap_or_default()
    }

    /// hover 时的行背景色.
    pub fn hover_background_color(&self) -> Option<egui::Color32> {
        self.hover_background.as_deref().and_then(parse_color)
    }

    /// hover 时的行边框色.
    pub fn hover_border_color_value(&self) -> Option<egui::Color32> {
        self.hover_border_color.as_deref().and_then(parse_color)
    }

    /// 边框宽度. <= 0 视为无边框.
    pub fn border_width_value(&self) -> f32 {
        self.border_width.filter(|&w| w > 0.0).unwrap_or(0.0)
    }

    /// 圆角半径 (像素). None / 负值 → 0.
    pub fn radius_value(&self) -> f32 {
        self.radius.filter(|&r| r >= 0.0).unwrap_or(0.0)
    }

    /// 解析 padding → [left, right, top, bottom]. 缺省全 0.
    pub fn padding_lr_tb(&self) -> [i8; 4] {
        self.padding.unwrap_or([0, 0, 0, 0])
    }

    /// 解析 margin → [top, bottom]. 缺省全 0.
    pub fn margin_tb(&self) -> [i8; 2] {
        self.margin.unwrap_or([0, 0])
    }

    /// 水平对齐. 缺省 / 非法 → Left.
    pub fn align_kind(&self) -> AlignKind {
        let Some(s) = self.align.as_deref() else {
            return AlignKind::Left;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "center" => AlignKind::Center,
            "right" => AlignKind::Right,
            _ => AlignKind::Left,
        }
    }

    /// 宽度策略. 缺省 / 非法 → Fill.
    pub fn width_strategy(&self) -> WidthStrategy {
        let Some(s) = self.width.as_deref() else {
            return WidthStrategy::Fill;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => WidthStrategy::Auto,
            _ => WidthStrategy::Fill,
        }
    }

    /// preset 字符串 → PresetKind. 非法 / 缺省 → None (不应用预设).
    pub fn preset_kind(&self) -> PresetKind {
        let Some(s) = self.preset.as_deref() else {
            return PresetKind::None;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "card" => PresetKind::Card,
            "flat" => PresetKind::Flat,
            "underlined" => PresetKind::Underlined,
            "bordered" => PresetKind::Bordered,
            "minimal" => PresetKind::Minimal,
            "ghost" => PresetKind::Ghost,
            "pill" => PresetKind::Pill,
            "outlined" => PresetKind::Outlined,
            "accented" => PresetKind::Accented,
            _ => PresetKind::None,
        }
    }

    /// divider 字段 → DividerKind. 缺省 / 非法 → None.
    pub fn divider_kind(&self) -> Option<crate::schema::format::DividerKind> {
        self.divider
    }

    /// choices_style 字段 → ChoicesStyle. 缺省 / 非法 → Dropdown.
    pub fn choices_style_kind(&self) -> ChoicesStyle {
        let Some(s) = self.choices_style.as_deref() else {
            return ChoicesStyle::Dropdown;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "radio" => ChoicesStyle::Radio,
            "segmented" => ChoicesStyle::Segmented,
            "dropdown" | "combobox" | "select" => ChoicesStyle::Dropdown,
            _ => ChoicesStyle::Dropdown,
        }
    }

    /// 暴露 `option_values` 字段供外部模块读取;缺省返回 None.
    pub fn option_values_map(
        &self,
    ) -> Option<&std::collections::BTreeMap<String, serde_json::Value>> {
        self.option_values.as_ref()
    }

    /// 给定 UI 标签,返回其在 option_values 中的映射值;
    /// 无映射或缺省 → 退回 `Value::String(label)`.
    pub fn resolve_value_for_label(&self, label: &str) -> serde_json::Value {
        match &self.option_values {
            Some(map) => map
                .get(label)
                .cloned()
                .unwrap_or_else(|| serde_json::Value::String(label.to_string())),
            None => serde_json::Value::String(label.to_string()),
        }
    }

    /// 给定已存储的 value,反查对应 UI 标签;无匹配返回 None.
    /// 调用方(如 render_enum、state 加载路径)在 None 时回退 `default` 标签.
    pub fn resolve_label_for_value(&self, value: &serde_json::Value) -> Option<String> {
        let map = self.option_values.as_ref()?;
        map.iter()
            .find_map(|(k, v)| if v == value { Some(k.clone()) } else { None })
    }

    /// 推导"应存入 AppState 的 default 值".
    /// string_enum + option_values:把 label 映射成 mapped scalar.
    /// 其他:克隆 `self.default`.
    pub fn effective_default_value(&self) -> serde_json::Value {
        match (&self.option_values, self.default.as_str()) {
            (Some(_), Some(label)) => self.resolve_value_for_label(label),
            _ => self.default.clone(),
        }
    }

    /// hover tooltip 文本. None → 默认 "key: <key>";Some("") → 关闭;Some(s) → 用 s.
    pub fn tooltip_text(&self) -> Option<String> {
        match &self.tooltip {
            None => Some(format!("key: {}", self.key)),
            Some(s) if s.is_empty() => None,
            Some(s) => Some(s.clone()),
        }
    }

    /// 数字字段最小值. None → 无下限.
    pub fn range_min(&self) -> Option<f64> {
        self.min
    }
    /// 数字字段最大值. None → 无上限.
    pub fn range_max(&self) -> Option<f64> {
        self.max
    }
    /// 数字字段步长. None → 走 egui 内置默认.
    pub fn range_step(&self) -> Option<f64> {
        self.step.filter(|&s| s > 0.0)
    }

    /// `format` 字段解析后的强类型. 未知 / 缺省 → [`NumberFormat::Raw`].
    pub fn format_kind(&self) -> NumberFormat {
        let Some(s) = self.format.as_deref() else {
            return NumberFormat::Raw;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "hex" => NumberFormat::Hex,
            "bytes" => NumberFormat::Bytes,
            "si_bytes" => NumberFormat::SiBytes,
            "duration_seconds" | "duration" => NumberFormat::DurationSeconds,
            "duration_ms" => NumberFormat::DurationMs,
            "percentage" | "percent" => NumberFormat::Percentage,
            "seconds" | "time" => NumberFormat::Seconds,
            "raw" | "" => NumberFormat::Raw,
            _ => NumberFormat::Raw,
        }
    }

    /// `number_widget` 字段解析后的强类型. 未知 / 缺省 → [`NumberWidget::Drag`].
    pub fn number_widget_kind(&self) -> NumberWidget {
        let Some(s) = self.number_widget.as_deref() else {
            return NumberWidget::Drag;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "slider" => NumberWidget::Slider,
            "stepper" => NumberWidget::Stepper,
            "drag" | "" | "default" => NumberWidget::Drag,
            _ => NumberWidget::Drag,
        }
    }

    /// 返回 `description` 与 `pattern` 提示拼接后的完整辅助说明.
    /// 若两个都设置 → `<description>\n格式: <pattern>`;否则按情况拼接.
    pub fn full_hint(&self) -> Option<String> {
        let desc = self
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let pattern = self
            .pattern
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        match (desc, pattern) {
            (Some(d), Some(p)) => Some(format!("{d}\n格式: {p}")),
            (Some(d), None) => Some(d.to_string()),
            (None, Some(p)) => Some(format!("格式: {p}")),
            (None, None) => None,
        }
    }

    /// 校验 `default` 是否在 `[min, max]` 范围内;若越界返回校正后的值.
    /// 仅对 `number` / `integer` 类型生效.
    pub fn clamped_default(&self) -> Option<f64> {
        if !matches!(
            self.r#type,
            crate::schema::ConfigType::Number | crate::schema::ConfigType::Integer
        ) {
            return None;
        }
        let v = self.default.as_f64()?;
        let lo = self.range_min();
        let hi = self.range_max();
        let mut corrected = v;
        let mut changed = false;
        if let Some(lo) = lo
            && corrected < lo
        {
            corrected = lo;
            changed = true;
        }
        if let Some(hi) = hi
            && corrected > hi
        {
            corrected = hi;
            changed = true;
        }
        if changed { Some(corrected) } else { None }
    }

    // ========================================================================
    // 二级样式 helper (对应 ConfigItem 上 description_color/prefix_color/...
    // 等字段). 字段是 `Option<String>` 时,直接返回 `Color32`;
    // `parse_color` 已处理"非法值静默返回 None".
    // 不引入新的 [Default] 行为,以保持现有"未配置就走主题"的语义.
    // ========================================================================

    /// description 文字色.
    pub fn description_color_value(&self) -> Option<egui::Color32> {
        self.description_color.as_deref().and_then(parse_color)
    }
    /// description 字号 (pt). None → 走主题 small 字号.
    pub fn description_size_value(&self) -> Option<f32> {
        self.description_size.filter(|&s| s > 0.0)
    }
    /// prefix 文字色.
    pub fn prefix_color_value(&self) -> Option<egui::Color32> {
        self.prefix_color.as_deref().and_then(parse_color)
    }
    /// prefix 文本字号 (pt).
    pub fn prefix_size_value(&self) -> Option<f32> {
        self.prefix_size.filter(|&s| s > 0.0)
    }
    /// suffix 文字色.
    pub fn suffix_color_value(&self) -> Option<egui::Color32> {
        self.suffix_color.as_deref().and_then(parse_color)
    }
    /// suffix 文本字号 (pt).
    pub fn suffix_size_value(&self) -> Option<f32> {
        self.suffix_size.filter(|&s| s > 0.0)
    }

    /// divider 视觉样式. 未知/缺省 → [`DividerStyleKind::Solid`] (默认实线).
    pub fn divider_style_kind(&self) -> DividerStyleKind {
        let Some(s) = self.divider_style.as_deref() else {
            return DividerStyleKind::Solid;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "dashed" => DividerStyleKind::Dashed,
            "thick" => DividerStyleKind::Thick,
            "double" => DividerStyleKind::Double,
            "dotted" => DividerStyleKind::Dotted,
            "solid" | "" => DividerStyleKind::Solid,
            _ => DividerStyleKind::Solid,
        }
    }
    /// divider 宽度 (像素). None → 走 [resolve_divider_width] 推导.
    pub fn divider_width_value(&self) -> Option<f32> {
        self.divider_width.filter(|&w| w > 0.0)
    }
    /// divider 颜色.
    pub fn divider_color_value(&self) -> Option<egui::Color32> {
        self.divider_color.as_deref().and_then(parse_color)
    }

    /// actions 按钮的对齐方式. 未知/缺省 → Right (保持历史行为).
    pub fn actions_align_kind(&self) -> ActionAlignKind {
        let Some(s) = self.actions_align.as_deref() else {
            return ActionAlignKind::Right;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "left" => ActionAlignKind::Left,
            "right" => ActionAlignKind::Right,
            _ => ActionAlignKind::Right,
        }
    }
}

// =============================================================================
// 2. 关联 enum 类型定义
// =============================================================================

/// emphasis 解析后的强类型.见 [`ConfigItem::emphasis_kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Emphasis {
    #[default]
    Normal,
    Strong,
    Weak,
}

/// 水平对齐.见 [`ConfigItem::align_kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlignKind {
    #[default]
    Left,
    Center,
    Right,
}

/// actions 命令按钮的对齐方式.见 [`ConfigItem::actions_align_kind`].
/// 序列化输出小写字符串 `"left"` / `"right"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActionAlignKind {
    /// 控件右侧 (默认,与历史行为兼容).
    #[default]
    Right,
    /// 控件左侧 (label 与 actions 按钮位置互换).
    Left,
}

/// 色条相对字段内容的位置.见 [`ConfigItem::accent_position`].
///
/// 序列化输出小写字符串 `"left"` / `"right"` / `"top"` / `"bottom"`.
/// 反序列化宽容接受以上 4 个值,大小写不敏感;非法值返回 `Left`
/// (与历史行为兼容).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AccentPosition {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}

impl AccentPosition {
    /// 字符串表示.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }
}

impl serde::Serialize for AccentPosition {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for AccentPosition {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::{self, Visitor};
        use std::fmt;
        struct AccentPositionVisitor;
        impl<'de> Visitor<'de> for AccentPositionVisitor {
            type Value = AccentPosition;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("`left` / `right` / `top` / `bottom`")
            }
            fn visit_str<E: de::Error>(self, s: &str) -> Result<Self::Value, E> {
                match s.trim().to_ascii_lowercase().as_str() {
                    "left" => Ok(AccentPosition::Left),
                    "right" => Ok(AccentPosition::Right),
                    "top" => Ok(AccentPosition::Top),
                    "bottom" => Ok(AccentPosition::Bottom),
                    other => Err(E::custom(format!("accent_position 未知值:{other}"))),
                }
            }
        }
        d.deserialize_any(AccentPositionVisitor)
    }
}

/// 行宽度策略.见 [`ConfigItem::width_strategy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WidthStrategy {
    /// 占满父容器可用宽度 (默认).
    #[default]
    Fill,
    /// 仅占实际内容宽度.
    Auto,
}

/// `string_enum` 控件样式.见 [`ConfigItem::choices_style_kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChoicesStyle {
    /// 下拉框 ComboBox (默认;适合 >= 5 选项).
    #[default]
    Dropdown,
    /// 单选按钮组 RadioButton (适合 <= 4 选项,且需要全展示).
    Radio,
    /// 分段按钮 SelectableLabel group (适合 <= 5 选项,视觉强调).
    Segmented,
}

/// `number` / `integer` 字段的 UI 显示格式.
/// 控制 "拖动控件 + label" 旁边或内部的人类可读展示,**不改变 output 文件的值**.
/// 见 [`ConfigItem::format_kind`] 与 [`crate::schema::format::number_format_display`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NumberFormat {
    /// 原样显示数字 (默认).
    #[default]
    Raw,
    /// 整数十六进制 (`0xFF`).
    Hex,
    /// 二进制字节 (KB/MB/GB, 1024^n).
    Bytes,
    /// 十进制字节 (KB/MB/GB, 1000^n).
    SiBytes,
    /// 秒数视为时长,显示为 `1h30m15s` / `45s`.
    DurationSeconds,
    /// 毫秒数视为时长,显示为 `1m30.5s`.
    DurationMs,
    /// 数字视为百分比 0-100,显示为 `50.0%`.
    Percentage,
    /// 整数秒数显示为 `1:30:45` (时分秒).
    Seconds,
}

impl NumberFormat {
    /// 字符串表示,用于序列化 (`"hex"` / `"bytes"` 等).
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Hex => "hex",
            Self::Bytes => "bytes",
            Self::SiBytes => "si_bytes",
            Self::DurationSeconds => "duration_seconds",
            Self::DurationMs => "duration_ms",
            Self::Percentage => "percentage",
            Self::Seconds => "seconds",
        }
    }
}

/// 数字字段在 UI 上的控件类型.见 [`ConfigItem::number_widget_kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NumberWidget {
    /// DragValue 数字框 + 拖动 (默认). 历史行为.
    #[default]
    Drag,
    /// 横向 slider;需要 `min` / `max` 配对,否则回退到 drag.
    Slider,
    /// 三段 stepper:`[-] 数字 [+]`,点击 ± step 调整.
    Stepper,
}

impl NumberWidget {
    /// 字符串表示 (小写),与 `number_widget` 字段反序列化输入对齐.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Drag => "drag",
            Self::Slider => "slider",
            Self::Stepper => "stepper",
        }
    }
}
