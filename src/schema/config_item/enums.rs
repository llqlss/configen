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
use crate::i18n::{Lang, t, t_fmt};
use crate::schema::format::{DividerStyleKind, PresetKind, parse_color};
use crate::schema::impl_shared_style_accessors;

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

    /// `type: "color"` 是否启用 alpha 通道. 缺省 / `None` → false.
    ///
    /// 决定两件事:取色器是否显示 alpha 滑块、落盘写 `#RRGGBB` 还是 `#RRGGBBAA`.
    pub fn color_alpha_enabled(&self) -> bool {
        self.alpha.unwrap_or(false)
    }

    /// `path_kind` 字段 → [`PathKind`]. 缺省 / 非法 → [`PathKind::File`].
    pub fn path_kind_value(&self) -> PathKind {
        let Some(s) = self.path_kind.as_deref() else {
            return PathKind::File;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "directory" | "dir" | "folder" => PathKind::Directory,
            "save_file" | "save" | "savefile" => PathKind::SaveFile,
            _ => PathKind::File,
        }
    }

    /// `path_filter` 字段拆成扩展名列表(已 trim、去空项、去前导 `.`).
    /// 空 / 缺省 → 空列表,调用方跳过 `add_filter`.
    pub fn path_filter_exts(&self) -> Vec<String> {
        self.path_filter
            .as_deref()
            .unwrap_or("")
            .split(',')
            .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect()
    }

    /// `type: "string"` 是否渲染成掩码输入框. 缺省 / `None` → false.
    pub fn secret_enabled(&self) -> bool {
        self.secret.unwrap_or(false)
    }

    /// 文本框是否用等宽字体. 缺省 / `None` → false.
    pub fn monospace_enabled(&self) -> bool {
        self.monospace.unwrap_or(false)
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

    /// hover tooltip 文本. None → 默认 "key: `<key>`";Some("") → 关闭;Some(s) → 用 s.
    pub fn tooltip_text(&self) -> Option<String> {
        match &self.tooltip {
            None => Some(format!("key: {}", self.key)),
            Some(s) if s.is_empty() => None,
            Some(s) => Some(s.clone()),
        }
    }

    /// 字段被锁定(`disabled = true`)时 hover 显示的说明.
    ///
    /// 返回 `None` 有两层含义:字段本来就可编辑(不该显示锁定说明),
    /// 或 schema 作者用空字符串明确关掉了它.
    pub fn disabled_hover_text(&self, lang: Lang) -> Option<String> {
        if !self.disabled {
            return None;
        }
        match &self.disabled_tooltip {
            None => Some(t(lang, "form.locked_hover").to_string()),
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

    /// `bool_widget` 字段解析后的强类型. 未知 / 缺省 → [`BoolWidget::Checkbox`].
    pub fn bool_widget_kind(&self) -> BoolWidget {
        let Some(s) = self.bool_widget.as_deref() else {
            return BoolWidget::Checkbox;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "switch" | "toggle" => BoolWidget::Switch,
            "checkbox" | "" => BoolWidget::Checkbox,
            _ => BoolWidget::Checkbox,
        }
    }

    /// 返回 `description` 与 `pattern` 提示拼接后的完整辅助说明.
    /// 若两个都设置 → `<description>\n正则: <pattern>`;否则按情况拼接.
    ///
    /// 措辞用「正则」而非「格式」:pattern 是**子串匹配**的正则,写成「格式」容易被
    /// 理解成整串格式,而用户输入 `xxsk-abcyy` 其实是通过的.
    pub fn full_hint(&self, lang: Lang) -> Option<String> {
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
            (Some(d), Some(p)) => Some(format!(
                "{d}\n{}",
                t_fmt(lang, "form.pattern_hint", &[("pattern", p)])
            )),
            (Some(d), None) => Some(d.to_string()),
            (None, Some(p)) => Some(t_fmt(lang, "form.pattern_hint", &[("pattern", p)])),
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
    /// divider 宽度 (像素). None → 走 `resolve_divider_width` 推导.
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

impl_shared_style_accessors!(ConfigItem);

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
                    "right" => Ok(AccentPosition::Right),
                    "top" => Ok(AccentPosition::Top),
                    "bottom" => Ok(AccentPosition::Bottom),
                    // 文档承诺「缺省 / 非法值 → Left」:纯样式字段写错不该让
                    // 整份 schema 解析失败、界面回退内置示例.
                    _ => Ok(AccentPosition::Left),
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

/// 布尔字段在 UI 上的控件类型.见 [`ConfigItem::bool_widget_kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BoolWidget {
    /// egui 的 Checkbox(默认).历史行为.
    #[default]
    Checkbox,
    /// iOS 风格的滑动开关.
    Switch,
}

impl BoolWidget {
    /// 字符串表示 (小写),与 `bool_widget` 字段反序列化输入对齐.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Checkbox => "checkbox",
            Self::Switch => "switch",
        }
    }
}

/// `type: "path"` 的「浏览…」按钮打开哪种原生对话框.
/// 见 [`ConfigItem::path_kind_value`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PathKind {
    /// 选一个已存在的文件(默认).
    #[default]
    File,
    /// 选一个目录.
    Directory,
    /// 选一个保存位置(允许不存在,带覆盖确认).
    SaveFile,
}

impl PathKind {
    /// 显示在「浏览…」按钮上的图标.用文字而不是 emoji,避免字体缺失时出现豆腐块.
    pub fn button_label(&self, lang: Lang) -> &'static str {
        match self {
            Self::File | Self::SaveFile => t(lang, "form.pick_file"),
            Self::Directory => t(lang, "form.pick_directory"),
        }
    }
}
