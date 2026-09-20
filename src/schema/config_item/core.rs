//! `ConfigItem` 的构造与链式 setter.
//!
//! 原 mod.rs 用 3 个 `macro_rules!` (`impl_with_option_string!` /
//! `impl_with_option_f32!` / `impl_color_value_getter!`) 自动展开 25+9+7
//! 个 setter/getter;Round 6 重构改为手写,字段集合稳定的前提下代码量持平,
//! 但读者不再需要理解宏展开就能看懂每个方法.
//!
//! 字段类型分布:
//! - `Option<String>` setter:25 个
//! - `Option<f32>` setter:9 个
//! - 特殊 setter:14 个 (`Vec` / `BTreeMap` / 枚举 / `bool` / 数组)

use super::super::{ConfigItem, ItemAction, ShowWhenSpec};
use super::enums::AccentPosition;
use crate::schema::format::DividerKind;

impl ConfigItem {
    /// 构造一个新 ConfigItem.所有样式字段默认 None,保持"未配置就走主题".
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        r#type: crate::schema::ConfigType,
        default: serde_json::Value,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            r#type,
            default,
            options: None,
            option_values: None,
            size: None,
            color: None,
            text_width: None,
            multiline_rows: None,
            actions: None,
            emphasis: None,
            accent: None,
            accent_width: None,
            accent_position: None,
            background: None,
            hover_background: None,
            hover_border_color: None,
            border_color: None,
            border_width: None,
            radius: None,
            padding: None,
            margin: None,
            align: None,
            width: None,
            preset: None,
            tooltip: None,
            disabled: false,
            disabled_tooltip: None,
            hidden: false,
            group: None,
            description: None,
            prefix: None,
            suffix: None,
            divider: None,
            min: None,
            max: None,
            step: None,
            format: None,
            number_widget: None,
            bool_widget: None,
            show_when: None,
            placeholder: None,
            pattern: None,
            choices_style: None,
            alpha: None,
            path_kind: None,
            path_filter: None,
            secret: None,
            monospace: None,
            multiline_label: false,
            description_color: None,
            description_size: None,
            prefix_color: None,
            prefix_size: None,
            suffix_color: None,
            suffix_size: None,
            divider_style: None,
            divider_width: None,
            divider_color: None,
            actions_align: None,
        }
    }

    // ============ Option<String> 字段 setter (25 个,原 macro 展开) ============

    /// 设置 label 文字色.
    pub fn with_color(mut self, value: impl Into<String>) -> Self {
        self.color = Some(value.into());
        self
    }
    /// 设置 actions 按钮对齐 (left/right).
    pub fn with_actions_align(mut self, value: impl Into<String>) -> Self {
        self.actions_align = Some(value.into());
        self
    }
    /// 设置 description 文字色.
    pub fn with_description_color(mut self, value: impl Into<String>) -> Self {
        self.description_color = Some(value.into());
        self
    }
    /// 设置 prefix 文字色.
    pub fn with_prefix_color(mut self, value: impl Into<String>) -> Self {
        self.prefix_color = Some(value.into());
        self
    }
    /// 设置 suffix 文字色.
    pub fn with_suffix_color(mut self, value: impl Into<String>) -> Self {
        self.suffix_color = Some(value.into());
        self
    }
    /// 设置 label 强调强度 (strong/weak/normal).
    pub fn with_emphasis(mut self, value: impl Into<String>) -> Self {
        self.emphasis = Some(value.into());
        self
    }
    /// 设置左侧色条颜色.
    pub fn with_accent(mut self, value: impl Into<String>) -> Self {
        self.accent = Some(value.into());
        self
    }
    /// 设置 hover 行背景色.
    pub fn with_hover_background(mut self, value: impl Into<String>) -> Self {
        self.hover_background = Some(value.into());
        self
    }
    /// 设置 hover 行边框色.
    pub fn with_hover_border_color(mut self, value: impl Into<String>) -> Self {
        self.hover_border_color = Some(value.into());
        self
    }
    /// 设置行背景色.
    pub fn with_background(mut self, value: impl Into<String>) -> Self {
        self.background = Some(value.into());
        self
    }
    /// 设置行边框色.
    pub fn with_border_color(mut self, value: impl Into<String>) -> Self {
        self.border_color = Some(value.into());
        self
    }
    /// 设置行内对齐 (left/center/right).
    pub fn with_align(mut self, value: impl Into<String>) -> Self {
        self.align = Some(value.into());
        self
    }
    /// 设置行宽度策略 (auto).
    pub fn with_width(mut self, value: impl Into<String>) -> Self {
        self.width = Some(value.into());
        self
    }
    /// 设置样式预设 (card/flat/...).
    pub fn with_preset(mut self, value: impl Into<String>) -> Self {
        self.preset = Some(value.into());
        self
    }
    /// 设置 hover tooltip 文本.
    pub fn with_tooltip(mut self, value: impl Into<String>) -> Self {
        self.tooltip = Some(value.into());
        self
    }
    /// 设置字段所属 group key.
    pub fn with_group(mut self, value: impl Into<String>) -> Self {
        self.group = Some(value.into());
        self
    }
    /// 设置字段说明文字.
    pub fn with_description(mut self, value: impl Into<String>) -> Self {
        self.description = Some(value.into());
        self
    }
    /// 设置值前缀 (如 "$", "https://").
    pub fn with_prefix(mut self, value: impl Into<String>) -> Self {
        self.prefix = Some(value.into());
        self
    }
    /// 设置值后缀 (如 "px", "ms").
    pub fn with_suffix(mut self, value: impl Into<String>) -> Self {
        self.suffix = Some(value.into());
        self
    }
    /// 设置 divider 视觉样式 (dashed/thick/double/dotted/solid).
    pub fn with_divider_style(mut self, value: impl Into<String>) -> Self {
        self.divider_style = Some(value.into());
        self
    }
    /// 设置 divider 颜色.
    pub fn with_divider_color(mut self, value: impl Into<String>) -> Self {
        self.divider_color = Some(value.into());
        self
    }
    /// 设置数字字段显示格式 (hex/bytes/...).
    pub fn with_format(mut self, value: impl Into<String>) -> Self {
        self.format = Some(value.into());
        self
    }
    /// 设置数字字段控件类型 (slider/stepper/drag).
    pub fn with_number_widget(mut self, value: impl Into<String>) -> Self {
        self.number_widget = Some(value.into());
        self
    }
    /// 设置布尔字段控件类型 (checkbox/switch).
    pub fn with_bool_widget(mut self, value: impl Into<String>) -> Self {
        self.bool_widget = Some(value.into());
        self
    }
    /// 设置输入占位符.
    pub fn with_placeholder(mut self, value: impl Into<String>) -> Self {
        self.placeholder = Some(value.into());
        self
    }
    /// 设置输入校验正则.
    pub fn with_pattern(mut self, value: impl Into<String>) -> Self {
        self.pattern = Some(value.into());
        self
    }
    /// 设置 string_enum 控件样式 (radio/segmented/dropdown).
    pub fn with_choices_style(mut self, value: impl Into<String>) -> Self {
        self.choices_style = Some(value.into());
        self
    }
    /// 设置 `type: "color"` 是否启用 alpha 通道(落盘 `#RRGGBBAA`).
    pub fn with_alpha(mut self, value: bool) -> Self {
        self.alpha = Some(value);
        self
    }
    /// 设置 `type: "path"` 的对话框类型(`file` / `directory` / `save_file`).
    pub fn with_path_kind(mut self, value: impl Into<String>) -> Self {
        self.path_kind = Some(value.into());
        self
    }
    /// 设置 `type: "path"` 的文件对话框扩展名过滤(逗号分隔).
    pub fn with_path_filter(mut self, value: impl Into<String>) -> Self {
        self.path_filter = Some(value.into());
        self
    }
    /// 设置 `type: "string"` 是否渲染成掩码(密码)输入框.
    pub fn with_secret(mut self, value: bool) -> Self {
        self.secret = Some(value);
        self
    }
    /// 设置文本框是否用等宽字体(`string` / `string_list`).
    pub fn with_monospace(mut self, value: bool) -> Self {
        self.monospace = Some(value);
        self
    }

    // ============ Option<f32> 字段 setter (9 个,原 macro 展开) ============

    /// 设置 label 字号.
    pub fn with_size(mut self, value: f32) -> Self {
        self.size = Some(value);
        self
    }
    /// 设置 string 类型 TextEdit 宽度.
    pub fn with_text_width(mut self, value: f32) -> Self {
        self.text_width = Some(value);
        self
    }
    /// 设置 description 字号.
    pub fn with_description_size(mut self, value: f32) -> Self {
        self.description_size = Some(value);
        self
    }
    /// 设置 prefix 字号.
    pub fn with_prefix_size(mut self, value: f32) -> Self {
        self.prefix_size = Some(value);
        self
    }
    /// 设置 suffix 字号.
    pub fn with_suffix_size(mut self, value: f32) -> Self {
        self.suffix_size = Some(value);
        self
    }
    /// 设置左侧色条宽度.
    pub fn with_accent_width(mut self, value: f32) -> Self {
        self.accent_width = Some(value);
        self
    }
    /// 设置边框宽度.
    pub fn with_border_width(mut self, value: f32) -> Self {
        self.border_width = Some(value);
        self
    }
    /// 设置圆角半径.
    pub fn with_radius(mut self, value: f32) -> Self {
        self.radius = Some(value);
        self
    }
    /// 设置 divider 宽度.
    pub fn with_divider_width(mut self, value: f32) -> Self {
        self.divider_width = Some(value);
        self
    }

    // ============ 特殊形态 setter (14 个) ============

    /// 设置 string_enum 的 options(链式).
    pub fn with_options(mut self, options: Vec<String>) -> Self {
        self.options = Some(options);
        self
    }

    /// 设置 string_enum 的 option_values 映射;调用方保证 keys == options
    /// (由 [`crate::schema::validate::validate_string_enum`] 在解析阶段校验).
    pub fn with_option_values(
        mut self,
        m: std::collections::BTreeMap<String, serde_json::Value>,
    ) -> Self {
        self.option_values = Some(m);
        self
    }

    /// 设置多行 TextEdit 行数.0 → 单行(等同 None);N>0 → 多行.
    pub fn with_multiline_rows(mut self, rows: u32) -> Self {
        self.multiline_rows = Some(rows);
        self
    }

    /// 设置字段旁的命令按钮.空 Vec 等同于不配置.
    pub fn with_actions(mut self, actions: Vec<ItemAction>) -> Self {
        self.actions = if actions.is_empty() {
            None
        } else {
            Some(actions)
        };
        self
    }

    /// 设置色条位置 (left/right/top/bottom).链式.
    pub fn with_accent_position(mut self, position: AccentPosition) -> Self {
        self.accent_position = Some(position);
        self
    }

    /// 设置 show_when 条件.链式.见 [`ConfigItem::show_when`].
    pub fn with_show_when(mut self, spec: ShowWhenSpec) -> Self {
        self.show_when = Some(spec);
        self
    }

    /// 设置 divider 位置.链式.
    pub fn with_divider(mut self, divider: DividerKind) -> Self {
        self.divider = Some(divider);
        self
    }

    /// 设置行内边距 [left, right, top, bottom].链式.
    pub fn with_padding(mut self, padding: [i8; 4]) -> Self {
        self.padding = Some(padding);
        self
    }

    /// 设置行外边距 [top, bottom].链式.
    pub fn with_margin(mut self, margin: [i8; 2]) -> Self {
        self.margin = Some(margin);
        self
    }

    /// 设置数字字段最小值.链式.
    pub fn with_min(mut self, min: f64) -> Self {
        self.min = Some(min);
        self
    }
    /// 设置数字字段最大值.链式.
    pub fn with_max(mut self, max: f64) -> Self {
        self.max = Some(max);
        self
    }
    /// 设置数字字段步长.链式.
    pub fn with_step(mut self, step: f64) -> Self {
        self.step = Some(step);
        self
    }

    /// 设置 disabled 标志.链式.
    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// 设置 hidden 标志.链式.
    pub fn with_hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }
    /// 设置 label 多行模式.链式.
    pub fn with_multiline_label(mut self, multiline: bool) -> Self {
        self.multiline_label = multiline;
        self
    }
}
