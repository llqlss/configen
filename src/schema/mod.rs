use crate::info;
use crate::schema::spacing::SpacingScale;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

// 内部模块 — 见各子文件.重新导出保持 `use configen::schema::XXX` 路径不变.
pub mod font;
pub mod format;
pub mod manifest;
pub mod motion;
pub mod output;
pub mod parse;
pub mod show_when;
pub mod spacing;
pub mod style;
pub mod theme;
pub mod validate;
pub use font::*;
pub use format::*;
pub use manifest::*;
pub use motion::*;
pub use output::*;
pub use parse::*;
pub use show_when::*;
pub use style::*;
pub use theme::*;
pub use validate::*;

/// 给 `ConfigItem` / `ConfigGroup` 生成 `Option<Color32>` getter:
/// `self.<field>.as_deref().and_then(parse_color)`.所有 7 个 `_color_value`
/// 函数(以及未来同类字段)都用它替代,避免一个字段配一个手写 getter.
///
/// 调用方传字段名和"对外方法名(已带 _value 后缀)";macro 只拼接实现体,
/// 避开 stable Rust 不支持 `paste!` 的限制.
macro_rules! impl_color_value_getter {
    ($($field:ident => $method:ident),+ $(,)?) => {
        $(
            #[doc = concat!("解析 `", stringify!($field), "` 字段为 Color32.")]
            pub fn $method(&self) -> Option<egui::Color32> {
                self.$field.as_deref().and_then(parse_color)
            }
        )+
    };
}

/// 给 `ConfigItem` / `ConfigGroup` 生成 `with_<method>(value) -> Self`
/// 链式 setter,目标字段是 `Option<T>` 且 `T: Into<String>`.
/// 调用方传字段名与"对外方法名(已带 with_ 前缀)"(macro 展开稳定,
/// 不依赖 stable Rust 暂未支持的 `[< >]` fragment).
macro_rules! impl_with_option_string {
    ($($field:ident => $method:ident),+ $(,)?) => {
        $(
            #[doc = concat!("设置 ", stringify!($field), "(链式).")]
            pub fn $method(mut self, value: impl Into<String>) -> Self {
                self.$field = Some(value.into());
                self
            }
        )+
    };
}

/// 给 `ConfigItem` 生成 `with_<method>(value: f32) -> Self` 链式 setter,
/// 目标字段是 `Option<f32>`.
macro_rules! impl_with_option_f32 {
    ($($field:ident => $method:ident),+ $(,)?) => {
        $(
            #[doc = concat!("设置 ", stringify!($field), "(链式,f32).")]
            pub fn $method(mut self, value: f32) -> Self {
                self.$field = Some(value);
                self
            }
        )+
    };
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConfigType {
    #[default]
    Boolean,
    StringEnum,
    Number,
    Integer,
    String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ConfigItem {
    pub key: String,
    pub label: String,
    pub r#type: ConfigType,
    pub default: serde_json::Value,
    #[serde(default)]
    pub options: Option<Vec<String>>,
    /// string_enum 专属:把 UI 标签映射到写入 output 的实际值.
    /// keys 必须与 `options` 严格相等(校验阶段拦截 drift),
    /// value 可为任意 JSON scalar(number / string / bool / null).
    /// 缺省 None → 沿用旧行为(标签即存储值).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option_values: Option<BTreeMap<String, serde_json::Value>>,
    /// string 类型专用:多行编辑器的默认显示行数.
    ///
    /// - `None` 或 `Some(0)` → 单行(`TextEdit::singleline`)
    /// - `Some(N)`,N > 0 → 多行,`TextEdit::multiline` 默认显示 N 行(可随用户输入扩展)
    /// - 负数无法反序列化为 u32,对应配置项会被丢弃
    #[serde(default)]
    pub multiline_rows: Option<u32>,
    /// label 字号(pt 数字).缺省 None → 主题默认.
    #[serde(default)]
    pub size: Option<f32>,
    /// label 文字色:hex "#RRGGBB" / named color.缺省 None → 主题默认.
    #[serde(default)]
    pub color: Option<String>,
    /// string 类型专用:TextEdit 的 desired_width(像素).
    /// 缺省 None → 用 f32::INFINITY(占满行内剩余空间,响应式跟随窗口宽度).
    /// 设 0.0 → 尽可能小(让 TextEdit 紧贴文字).
    /// 设正数 → 固定宽度(被 available_width 截断).
    #[serde(default)]
    pub text_width: Option<f32>,
    /// 字段旁的命令按钮列表.每个按钮与控件同行,点击后先保存当前配置
    /// 再在后台执行该按钮的 commands,失败反馈复用 post_save 通道.
    /// None / 空 Vec → 不渲染按钮,行为等同未配置.
    #[serde(default)]
    pub actions: Option<Vec<ItemAction>>,

    /// label 强调强度,只影响 label 的视觉权重/字号微调,不改变类型字段:
    /// - `None` 或 `"normal"` → 默认(沿用 size / color)
    /// - `"strong"` → 字号放大到 1.10×,颜色不变(用于强调关键字段)
    /// - `"weak"` → 字号缩小到 0.92×,颜色 → 主题弱化色(用于次要/已弃用字段)
    ///   非法值(其他字符串)静默当作 normal,不阻断启动.
    #[serde(default)]
    pub emphasis: Option<String>,
    /// 行左侧色条颜色(hex "#RRGGBB" / named color).None → 不画色条.
    /// 用于让某个字段在长 schema 中一眼可辨(等价于 markdown 的"重点提示").
    #[serde(default)]
    pub accent: Option<String>,
    /// 左侧色条宽度(像素).None → 用 [DEFAULT_ACCENT_WIDTH] = 4.0.
    #[serde(default)]
    pub accent_width: Option<f32>,
    /// 色条位置:`left`(默认)/ `right` / `top` / `bottom`.
    /// 缺省 / 非法值 → `Left`(与历史行为兼容).
    #[serde(default)]
    pub accent_position: Option<AccentPosition>,
    /// 行背景色(hex / named color).None → 透明(沿用父容器).
    /// 与 border 组合可形成"卡片"效果(配合 preset="card").
    #[serde(default)]
    pub background: Option<String>,
    /// hover 时的行背景色(hex / named color).None → 不切换(沿用 `background`).
    /// 鼠标悬停到字段区域(不含控件)时切换到该颜色,松开后还原.
    #[serde(default)]
    pub hover_background: Option<String>,
    /// hover 时的边框颜色.语义同 hover_background.
    #[serde(default)]
    pub hover_border_color: Option<String>,
    /// 行边框颜色(hex / named color).None → 不画边框.
    /// 与 border_width / radius 组合绘制圆角矩形外框.
    #[serde(default)]
    pub border_color: Option<String>,
    /// 行边框宽度(像素).>0 时画边框;<0 视作 0.
    /// None / 0 → 不画边框(无论 border_color 是否设置).
    #[serde(default)]
    pub border_width: Option<f32>,
    /// 行圆角半径(像素).None → 0(直角).
    /// 仅在 border_width > 0 或 background 非空时视觉可见.
    #[serde(default)]
    pub radius: Option<f32>,
    /// 行内边距 [left, right, top, bottom](像素, i8 范围 -128..127).
    /// None → 全 0(等同 egui 默认).
    /// 负值会与父容器重叠(留给高级用户调位置用,语义保留).
    #[serde(default)]
    pub padding: Option<[i8; 4]>,
    /// 行外边距 [top, bottom](像素, i8 范围).
    /// 控制相邻字段之间的留白.只设一个维度时另一个保持 0.
    /// None → 全 0(等同 egui 默认 spacing).
    #[serde(default)]
    pub margin: Option<[i8; 2]>,
    /// 整行在容器内的对齐方式:
    /// - `None` 或 `"left"` → 默认左对齐
    /// - `"center"` → 居中
    /// - `"right"` → 右对齐
    ///   仅影响一行内部的 label/控件位置;不改变控件本身的交互范围.
    #[serde(default)]
    pub align: Option<String>,
    /// 行宽度策略:
    /// - `None` 或 `"fill"` → 占满父容器可用宽度(默认)
    /// - `"auto"` → 仅占实际内容宽度,留出空白
    #[serde(default)]
    pub width: Option<String>,
    /// 快速样式预设.为 None 时不应用任何预设,完全由细粒度属性控制.
    /// 预设等价于一组属性默认值,**细粒度属性仍可覆盖预设值**(先 preset 后覆盖).
    /// 支持:
    /// - `"card"` → 浅背景 + 1px 边框 + 圆角 4 + padding(12,8,12,8) + margin(4,4)
    /// - `"flat"` → 仅 padding(8,4,8,4),不画边框/背景
    /// - `"underlined"` → 1px 底边线 + padding(0,0,4,0)
    /// - `"bordered"` → 1px 灰边框 + radius 4 + padding(8,4,8,4)
    /// - `"minimal"` → 不加任何容器,只把 margin 调到 (2,2)
    ///   非法字符串静默忽略,等价于 None.
    #[serde(default)]
    pub preset: Option<String>,
    /// 自定义 hover tooltip 文案.为 None 时沿用默认"key: <key>".
    /// 设置空字符串 → 关闭 hover 提示.
    #[serde(default)]
    pub tooltip: Option<String>,
    /// 控件是否灰显.为 true 时控件仍渲染但用户不能改值(语义对齐 egui::Ui::disable).
    /// 默认 false.
    #[serde(default)]
    pub disabled: bool,
    /// 是否完全隐藏该字段(包括 label 和控件).默认 false.
    /// 适合按环境条件切换可见性(如某些 debug-only 字段).
    /// 隐藏后控件不会画、不响应交互,也不占布局空间.
    #[serde(default)]
    pub hidden: bool,
    /// 条件显示:仅当 other 字段的 state 值满足条件时才渲染本字段.
    /// 与 `hidden` 可以并存(同时为 true 时不渲染);`hidden = true` 永远不渲染.
    /// syntax:
    ///   * 单条件:`{"key": "enable_x", "equals": true}`
    ///   * AND(全部满足):`{"all": [{"key": "x", "equals": 1}, {"key": "y", "equals": "foo"}]}`
    ///   * OR(任一满足):`{"any": [{"key": "x", "equals": 1}, {"key": "y", "equals": "foo"}]}`
    ///
    /// 不存在的 key / 类型不匹配 → 等价为 false (不渲染).
    /// 注意:即使隐藏了,state 中仍有默认值;切换可见性时值不会被重置.
    #[serde(default)]
    pub show_when: Option<ShowWhenSpec>,
    /// 所属分组 key.仅在顶层 `groups` 数组存在时生效.
    /// 设置后该字段会被移入同名 group 的 `items` 列表渲染,顶层 configs 中
    /// 重复出现会被忽略(避免重复渲染).
    /// 与 `group` 字段不冲突,可以并存.
    #[serde(default)]
    pub group: Option<String>,
    /// 字段下方的辅助说明.与 label 不同:
    /// - label 在左,粗体或彩色,通常较短
    /// - description 在控件下方,小字号灰色,可长可多行
    ///   None → 不渲染.空字符串也按 None 处理.
    #[serde(default)]
    pub description: Option<String>,
    /// label 前缀文本.常用于 `[!]` / `[实验]` / `🔒` 等视觉标记.
    /// 与 label 之间留 1 个空格(若 prefix 不为空).None → 无前缀.
    #[serde(default)]
    pub prefix: Option<String>,
    /// label 后缀文本.常用于 `(只读)` / `(重启生效)` 等状态提示.
    /// 与 label 之间留 1 个空格(若 suffix 不为空).None → 无后缀.
    #[serde(default)]
    pub suffix: Option<String>,
    /// 行间分隔线:在该字段渲染之前画一条水平分隔线.
    /// - `None` 或 `false` → 不画分隔线(默认)
    /// - `true` → 画分隔线(主题默认样式)
    /// - `"above"` → 在该字段上方画分隔线(等价 true,语义明确)
    /// - `"below"` → 在该字段下方画分隔线(下一个字段渲染后画一条线)
    ///   分隔线颜色 / 宽度可在 [`ItemResolvedStyle::divider_color`] / `divider_width` 上覆盖,但目前走主题默认,只在用户希望"清晰分组"时用.
    #[serde(default)]
    pub divider: Option<DividerKind>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    /// 数字字段 (`number` / `integer`) 在 UI 上的"人类可读"显示格式.
    /// - `None` 或 `"raw"` → 直接显示数字
    /// - `"hex"` → 整数显示为十六进制(`0xFF`);非整数截断为 i64 后转换
    /// - `"bytes"` → 二进制 KB/MB/GB(`1024^n`),如 `5242880` → `5.0 MB`
    /// - `"si_bytes"` → 十进制 KB/MB/GB(`1000^n`),如 `1500000` → `1.5 MB`
    /// - `"duration_seconds"` → 秒数显示为 `1h30m15s` 这种格式
    /// - `"duration_ms"` → 毫秒数显示为 `1m30s`
    /// - `"percentage"` → 数字视为百分比 0-100;显示为 `50.0%`,同时拖动步长 * 0.1
    /// - `"seconds"` → 整数视为秒数,显示为 `1:30:45`(时:分:秒)
    ///   输出文件("raw values")不变,只有 UI 显示改变.
    ///   非法值静默回退到 `raw`.
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub number_widget: Option<String>,
    #[serde(default)]
    pub placeholder: Option<String>,
    #[serde(default)]
    pub pattern: Option<String>,
    #[serde(default)]
    pub choices_style: Option<String>,
    #[serde(default)]
    pub multiline_label: bool,

    // ========================================================================
    // 二级样式扩展(全部 opt-in;#[serde(default)] 保证老 schema 完全不动).
    // 命名约定:面向"控件细节"的小幅样式(颜色/字号/对齐/格式),
    // 与上方"主样式"字段保持一致风格(都是 Option,None → 沿用主题默认).
    // ========================================================================
    /// description 文字色(hex / named color),独立于 label 的 `color`.
    /// None → 沿用主题弱化色(等同 `.weak()`).设色后会丢失 `.weak()` 自动效果,
    /// 用 hex 字符串时仅颜色生效,不再做"自动弱化"以满足显式要求.
    #[serde(default)]
    pub description_color: Option<String>,
    /// description 字号(pt).None → 沿用主题 small 字号.
    /// 与 description_color 配合可让 description 与 label 完全独立.
    #[serde(default)]
    pub description_size: Option<f32>,
    /// `prefix` 文本的颜色.缺省继承 label 的 `color`.
    /// 与 prefix 的字符串值无关,仅控制视觉色.
    #[serde(default)]
    pub prefix_color: Option<String>,
    /// `prefix` 文本的字号(pt).None → 与 label `size` 相同.
    #[serde(default)]
    pub prefix_size: Option<f32>,
    /// `suffix` 文本的颜色.与 prefix_color 对称.
    #[serde(default)]
    pub suffix_color: Option<String>,
    /// `suffix` 文本的字号(pt).None → 与 label `size` 相同.
    #[serde(default)]
    pub suffix_size: Option<f32>,
    /// 行间分隔线视觉样式:
    /// - `None` 或 `"solid"` → 默认实线(主题 separator 颜色,1 px)
    /// - `"dashed"` → 虚线(像素点 4 px,空 4 px)
    /// - `"thick"` → 加粗实线(3 px)
    /// - `"double"` → 双线(两条 1 px 实线,中间 2 px 间隔)
    ///   非法值静默回退到 solid.
    #[serde(default)]
    pub divider_style: Option<String>,
    /// 行间分隔线宽度(像素).None → 走 `divider_style` 的默认(大多 1.0).
    #[serde(default)]
    pub divider_width: Option<f32>,
    /// 行间分隔线颜色(hex / named color).None → 走主题 separator 颜色.
    #[serde(default)]
    pub divider_color: Option<String>,

    /// actions 命令按钮的对齐方式:
    /// - `None` 或 `"right"` → 默认排在控件右侧(行为与历史一致)
    /// - `"left"` → 排在控件左侧,与 label 之间留出间距
    ///   非法值静默回退到 right.
    #[serde(default)]
    pub actions_align: Option<String>,
}

impl ConfigItem {
    /// 创建一个新 ConfigItem(options=None, multiline_rows=None, size=None, color=None,
    /// text_width=None, actions=None)
    /// 默认单行;设 `multiline_rows=Some(N>0)` 切到多行.
    /// 字段旁的命令按钮不在 `new` 里设置,通过 `with_actions` 链式追加.
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        r#type: ConfigType,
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
            show_when: None,
            placeholder: None,
            pattern: None,
            choices_style: None,
            multiline_label: false,
            // ---- 二级样式扩展(均为 None,保持未配置就完全不应用) ----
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

    // ============ 链式 setter ============
    // 25 个 `Option<String>` 字段统一生成:
    impl_with_option_string!(
        color => with_color,
        actions_align => with_actions_align,
        description_color => with_description_color,
        prefix_color => with_prefix_color,
        suffix_color => with_suffix_color,
        emphasis => with_emphasis,
        accent => with_accent,
        hover_background => with_hover_background,
        hover_border_color => with_hover_border_color,
        background => with_background,
        border_color => with_border_color,
        align => with_align,
        width => with_width,
        preset => with_preset,
        tooltip => with_tooltip,
        group => with_group,
        description => with_description,
        prefix => with_prefix,
        suffix => with_suffix,
        divider_style => with_divider_style,
        divider_color => with_divider_color,
        format => with_format,
        number_widget => with_number_widget,
        placeholder => with_placeholder,
        pattern => with_pattern,
        choices_style => with_choices_style,
    );

    // 9 个 `Option<f32>` 字段统一生成:
    impl_with_option_f32!(
        size => with_size,
        text_width => with_text_width,
        description_size => with_description_size,
        prefix_size => with_prefix_size,
        suffix_size => with_suffix_size,
        accent_width => with_accent_width,
        border_width => with_border_width,
        radius => with_radius,
        divider_width => with_divider_width,
    );

    // ============ 特殊形态 setter(保留手写) ============

    /// 设置 string_enum 的 options(链式)
    pub fn with_options(mut self, options: Vec<String>) -> Self {
        self.options = Some(options);
        self
    }

    /// 设置 string_enum 的 option_values 映射(链式).
    /// 调用方需保证 keys == options(由 [`validate_string_enum`] 在解析阶段校验).
    pub fn with_option_values(mut self, m: BTreeMap<String, serde_json::Value>) -> Self {
        self.option_values = Some(m);
        self
    }

    /// 设置多行 TextEdit 的行数(链式).
    /// - rows == 0:单行(等同于 None)
    /// - rows > 0:多行,默认显示 rows 行
    pub fn with_multiline_rows(mut self, rows: u32) -> Self {
        self.multiline_rows = Some(rows);
        self
    }

    /// 设置字段旁的命令按钮(链式).空 Vec 等同于不配置.
    pub fn with_actions(mut self, actions: Vec<ItemAction>) -> Self {
        self.actions = if actions.is_empty() {
            None
        } else {
            Some(actions)
        };
        self
    }

    /// 设置行色条位置(`left` / `right` / `top` / `bottom`).链式.
    pub fn with_accent_position(mut self, position: AccentPosition) -> Self {
        self.accent_position = Some(position);
        self
    }

    /// 设置 show_when 条件.链式.见 [`ConfigItem::show_when`].
    pub fn with_show_when(mut self, spec: crate::schema::ShowWhenSpec) -> Self {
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

/// 字段旁的命令按钮.
///
/// - `label`:按钮显示文字(必填;trim 后空字符串会被 validate 过滤)
/// - `size`:按钮文字字号(pt 数字,缺省 None → 沿用控件默认)
/// - `color`:按钮文字色,hex "#RRGGBB" / named color(缺省 None → 主题默认)
/// - `background`:按钮填充色,hex / named color(缺省 None → 主题默认)
/// - `timeout_ms`:单条命令的最大执行时间,None / 0 / 越界 → DEFAULT_POST_SAVE_TIMEOUT_MS
/// - `stop_on_error`:失败时是否停止后续命令
/// - `commands`:顺序执行的命令列表,语法与 [`ShellCommand`] 相同,`${output_path}` 占位符同样会被替换
///
/// 没有 `enabled` 字段:按钮本身就是触发器,被点击即视为启用.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ItemAction {
    pub label: String,
    #[serde(default)]
    pub size: Option<f32>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub stop_on_error: bool,
    /// 点击瞬间 toast 文案;None → "正在执行: <label>"
    #[serde(default)]
    pub pending_text: Option<String>,
    /// 点击瞬间 toast 背景色(hex / named color);None → [DEFAULT_PENDING_BACKGROUND]
    #[serde(default)]
    pub pending_background: Option<String>,
    /// 全部成功 toast 文案;None → "已完成: <label>"
    #[serde(default)]
    pub success_text: Option<String>,
    /// 全部成功 toast 背景色(hex / named color);None → [DEFAULT_SUCCESS_BACKGROUND]
    #[serde(default)]
    pub success_background: Option<String>,
    /// 点击后是否弹模态确认框.`true` 时点击不会立即执行,而是弹出 "确认/取消"
    /// 弹窗;用户点 "确认" 后才真正执行 commands.适合危险操作(删除/重置/部署).
    /// 默认 false(点击立即执行,与历史行为一致).
    #[serde(default)]
    pub confirm: bool,
    /// 确认弹窗的提示文本.None → "确认要执行: <label> 吗?"
    /// 推荐用一句话说明这个操作的**后果**,而不是"是否要执行?".
    #[serde(default)]
    pub confirm_message: Option<String>,
    pub commands: Vec<ShellCommand>,
}

// =============================================================================
// ConfigGroup: 把若干 ConfigItem 包成一个可折叠/可样式化的分组.
// -----------------------------------------------------------------------------
// schema 顶层 `groups: Option<Vec<ConfigGroup>>` 可选;None 时行为等同老版本,
// 仅按 `configs` 顺序渲染.
//
// 渲染顺序(见 ui.rs / app/mod.rs):
//   1. 顶层 `configs` 中 `group == None` 的项,按文件顺序渲染
//   2. 顶层 `groups` 按数组顺序渲染;每个 group 内部按 `items` 顺序渲染
//   3. 顶层 `configs` 中 `group == Some(k)` 的项:如果 k 对应 group 的 items
//      不包含该 key,则作为 group 末尾的"补充项"渲染;否则忽略以避免重复.
//
// 目的:让用户既能完全内联定义 group(类似 section 写法),
// 也能把跨 schema 复用的项抽到顶层 configs 再通过 `group` 字段归类.
// =============================================================================

/// 快速样式预设常量(字符串字面量).解析时大小写不敏感,未知字符串静默忽略.
pub const PRESET_CARD: &str = "card";
pub const PRESET_FLAT: &str = "flat";
pub const PRESET_UNDERLINED: &str = "underlined";
pub const PRESET_BORDERED: &str = "bordered";
pub const PRESET_MINIMAL: &str = "minimal";

/// 默认左侧色条宽度(像素).`accent` 设了颜色但没设宽度时使用.
pub const DEFAULT_ACCENT_WIDTH: f32 = 4.0;

/// 默认圆角半径(像素).`preset="card"` / `"bordered"` 未设 radius 时使用.
pub const DEFAULT_PRESET_RADIUS: f32 = 4.0;

/// 默认边框宽度(像素).预设使用.
pub const DEFAULT_PRESET_BORDER_WIDTH: f32 = 1.0;

/// 一组可折叠/可样式化的配置项集合.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ConfigGroup {
    /// 组内唯一 id,被顶层 configs 项的 `group` 字段引用.
    pub key: String,
    /// 显示在 CollapsingHeader 上的标题.
    pub label: String,
    /// 可选描述,展示在标题下方(CollapsingHeader 折叠时仍可见).
    #[serde(default)]
    pub description: Option<String>,
    /// 默认是否展开.缺省 true(用户体验上,折叠是"少用"操作).
    #[serde(default = "default_true")]
    pub default_open: bool,
    /// 是否可折叠.缺省 true;设 false 时该 group 永远展开(类似一个 section).
    #[serde(default = "default_true")]
    pub collapsible: bool,
    /// 永远不渲染该 group.优先级高于 show_when:hidden=true 时即使 show_when
    /// 满足也强制不渲染.缺省 false.
    #[serde(default)]
    pub hidden: bool,
    /// 条件显示.与 hidden 的组合规则:
    ///   * hidden=false + show_when=None            → 始终可见
    ///   * hidden=false + show_when={满足}          → 可见
    ///   * hidden=false + show_when={不满足}        → 不渲染(整段跳过)
    ///
    /// 详见 [`ConfigGroup::is_visible`].
    #[serde(default)]
    pub show_when: Option<ShowWhenSpec>,
    /// 组内嵌套的 ConfigItem,按数组顺序渲染.
    pub items: Vec<ConfigItem>,
    /// `items` 为空时显示的占位提示文本.常用于"该模块无可配置项"等场景.
    /// None / 空字符串 → 不显示占位,沿用空 group 的默认(留白).
    /// 仅当 `items.len() == 0` 时渲染;一项都没有的 group 视为"空".
    #[serde(default)]
    pub empty_message: Option<String>,
    // ---- 容器样式字段(语义与 ConfigItem 同名字段完全一致) ----
    /// 容器背景色(hex / named color).None → 透明.
    #[serde(default)]
    pub background: Option<String>,
    /// 容器边框颜色.None → 不画边框.
    #[serde(default)]
    pub border_color: Option<String>,
    /// 容器边框宽度(像素).
    #[serde(default)]
    pub border_width: Option<f32>,
    /// 容器圆角半径(像素).
    #[serde(default)]
    pub radius: Option<f32>,
    /// 容器内边距 [left, right, top, bottom].
    #[serde(default)]
    pub padding: Option<[i8; 4]>,
    /// 容器外边距 [top, bottom].
    #[serde(default)]
    pub margin: Option<[i8; 2]>,
    /// 容器宽度策略("fill" / "auto").
    #[serde(default)]
    pub width: Option<String>,
    /// 容器快速样式预设(语义与 ConfigItem.preset 一致).
    #[serde(default)]
    pub preset: Option<String>,
    /// 组标题左侧的色条颜色.与 ConfigItem.accent 同义,作用于 header 区域.
    #[serde(default)]
    pub accent: Option<String>,
    /// 组标题左侧色条宽度.
    #[serde(default)]
    pub accent_width: Option<f32>,
}

impl ConfigGroup {
    /// 创建一个最小可用的 group(key + label + items,其他全部 None).
    pub fn new(key: impl Into<String>, label: impl Into<String>, items: Vec<ConfigItem>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            description: None,
            default_open: true,
            collapsible: true,
            hidden: false,
            show_when: None,
            items,
            background: None,
            border_color: None,
            border_width: None,
            radius: None,
            padding: None,
            margin: None,
            width: None,
            preset: None,
            accent: None,
            accent_width: None,
            empty_message: None,
        }
    }

    /// 设置 default_open.链式.
    pub fn with_default_open(mut self, default_open: bool) -> Self {
        self.default_open = default_open;
        self
    }
    /// 设置 collapsible.链式.
    pub fn with_collapsible(mut self, collapsible: bool) -> Self {
        self.collapsible = collapsible;
        self
    }
    /// 设置 hidden.链式.
    pub fn with_hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }
    /// 设置 show_when.链式.
    pub fn with_show_when(mut self, spec: crate::schema::ShowWhenSpec) -> Self {
        self.show_when = Some(spec);
        self
    }

    impl_with_option_string!(
        empty_message => with_empty_message,
        description => with_description,
        background => with_background,
        border_color => with_border_color,
        preset => with_preset,
        accent => with_accent,
    );

    impl_with_option_f32!(
        border_width => with_border_width,
        radius => with_radius,
        accent_width => with_accent_width,
    );

    /// 设置容器 padding.链式.
    pub fn with_padding(mut self, padding: [i8; 4]) -> Self {
        self.padding = Some(padding);
        self
    }
    /// 设置容器 margin.链式.
    pub fn with_margin(mut self, margin: [i8; 2]) -> Self {
        self.margin = Some(margin);
        self
    }

    // ============ 样式访问器(与 ConfigItem 同名字段同语义) ============
    pub fn background_color(&self) -> Option<egui::Color32> {
        self.background.as_deref().and_then(parse_color)
    }
    impl_color_value_getter!(border_color => border_color_value);
    pub fn accent_color(&self) -> Option<egui::Color32> {
        self.accent.as_deref().and_then(parse_color)
    }
    pub fn accent_width(&self) -> f32 {
        self.accent_width
            .filter(|&w| w > 0.0)
            .unwrap_or(DEFAULT_ACCENT_WIDTH)
    }
    pub fn border_width_value(&self) -> f32 {
        self.border_width.filter(|&w| w > 0.0).unwrap_or(0.0)
    }
    pub fn radius_value(&self) -> f32 {
        self.radius.filter(|&r| r >= 0.0).unwrap_or(0.0)
    }
    pub fn padding_lr_tb(&self) -> [i8; 4] {
        self.padding.unwrap_or([0, 0, 0, 0])
    }
    pub fn margin_tb(&self) -> [i8; 2] {
        self.margin.unwrap_or([0, 0])
    }
    pub fn width_strategy(&self) -> WidthStrategy {
        let Some(s) = self.width.as_deref() else {
            return WidthStrategy::Fill;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => WidthStrategy::Auto,
            _ => WidthStrategy::Fill,
        }
    }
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
}

/// 启动期窗口设置:`width`/`height` 控制初始尺寸,其余 6 个字段控制行为与位置.
///
/// 字段缺失或非法时由 [`crate::schema::validate_window`] 静默回退默认值.
/// 详见 `docs/decisions/0005-window-extensions.md`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WindowConfig {
    pub width: f32,
    pub height: f32,
    /// 最小宽度(像素).范围 `[200, width]`,越界静默回退 [`DEFAULT_WINDOW_MIN_WIDTH`].
    pub min_width: f32,
    /// 最小高度(像素).范围 `[150, height]`,越界静默回退 [`DEFAULT_WINDOW_MIN_HEIGHT`].
    pub min_height: f32,
    /// 用户是否可以通过拖拽窗口边缘/角改变窗口大小.
    /// `false` 时窗口固定初始大小;最大化/还原按钮不受本字段影响(由 OS 决定).
    pub resizable: bool,
    /// 窗口是否始终置顶.启动期通过 `ViewportBuilder::with_always_on_top`,
    /// 运行时通过 `ConfigApp::set_window_always_on_top` 走
    /// [`egui::ViewportCommand::AlwaysOnTop`].
    pub always_on_top: bool,
    /// 启动期窗口位置预设.见 [`WindowPositionPreset`].
    /// 与 `x` / `y` 同时给出时,按需求以本字段为准,`x` / `y` 被忽略.
    /// 字符串不识别 → serde 静默归一为 `None`,由 [`crate::schema::validate_window`]
    /// 在既无 preset 又无坐标时回退 [`WindowPositionPreset::Center`].
    #[serde(deserialize_with = "deserialize_position_opt")]
    pub position: Option<WindowPositionPreset>,
    /// 启动期窗口左上角 X 坐标(像素,屏幕坐标).负数或非有限值视为非法,自动改为 `None`.
    /// 仅在 `position` 为 `None` 时生效.
    pub x: Option<f32>,
    /// 启动期窗口左上角 Y 坐标(像素,屏幕坐标).负数或非有限值视为非法,自动改为 `None`.
    /// 仅在 `position` 为 `None` 时生效.
    pub y: Option<f32>,
}

impl Default for WindowConfig {
    fn default() -> Self {
        WindowConfig {
            width: 560.0,
            height: 460.0,
            min_width: DEFAULT_WINDOW_MIN_WIDTH,
            min_height: DEFAULT_WINDOW_MIN_HEIGHT,
            resizable: true,
            always_on_top: false,
            position: Some(WindowPositionPreset::Center),
            x: None,
            y: None,
        }
    }
}

/// 把 JSON `position` 字段解析为 `Option<WindowPositionPreset>`:
/// - 字符串命中(含 `centre` 别名) → `Some(preset)`.
/// - 字符串不识别 → `None`(不报错,由 `validate_window` 决定是否回退默认).
/// - 字段缺失 → `None`.
fn deserialize_position_opt<'de, D>(
    deserializer: D,
) -> Result<Option<WindowPositionPreset>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let opt = Option::<String>::deserialize(deserializer)?;
    Ok(opt.and_then(|s| WindowPositionPreset::from_str_compat(&s)))
}

/// 默认窗口最小宽度
pub const DEFAULT_WINDOW_MIN_WIDTH: f32 = 200.0;
/// 默认窗口最小高度
pub const DEFAULT_WINDOW_MIN_HEIGHT: f32 = 150.0;

/// 启动期窗口预设位置.字符串不识别时由 [`crate::schema::validate_window`] 静默回退 [`WindowPositionPreset::Center`].
///
/// `serde(rename_all = "kebab-case")` 与 README 中 `position` 字符串字面值一致.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum WindowPositionPreset {
    TopLeft,
    Left,
    BottomLeft,
    Top,
    Center,
    Bottom,
    TopRight,
    Right,
    BottomRight,
}

impl WindowPositionPreset {
    /// 所有合法预设字符串清单,用于启动期日志 / 错误提示.
    pub const ALL: &'static [&'static str] = &[
        "topleft",
        "left",
        "bottomleft",
        "top",
        "center",
        "centre",
        "bottom",
        "topright",
        "right",
        "bottomright",
    ];

    /// 兼容英美拼写:`centre` ≡ `Center`.返回 `Some` 即命中.
    pub fn from_str_compat(s: &str) -> Option<Self> {
        Some(match s {
            "topleft" => WindowPositionPreset::TopLeft,
            "left" => WindowPositionPreset::Left,
            "bottomleft" => WindowPositionPreset::BottomLeft,
            "top" => WindowPositionPreset::Top,
            "center" | "centre" => WindowPositionPreset::Center,
            "bottom" => WindowPositionPreset::Bottom,
            "topright" => WindowPositionPreset::TopRight,
            "right" => WindowPositionPreset::Right,
            "bottomright" => WindowPositionPreset::BottomRight,
            _ => return None,
        })
    }
}

/// 运行时窗口位置变更请求.见
/// [`crate::app::ConfigApp::set_window_position`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowPositionUpdate {
    /// 让 OS / WM 决定(等价不调用 ViewportCommand::OuterPosition).
    MonitorDefault,
    /// 屏幕坐标.
    Coords(f32, f32),
    /// 按 preset 推导(需要 monitor_size).
    Preset(WindowPositionPreset),
}

/// 单条保存后命令.
///
/// - **普通模式(`shell: false`,默认)**:`command` 是可执行文件路径(绝对路径 / 相对 CWD
///   / `$PATH` 中的命令都行),`args` 是按顺序传入的参数列表(支持任意 Unicode,含空格
///   等特殊字符不需要额外转义).普通模式不经过 shell,因此参数边界更明确也更安全.
/// - **shell 模式(`shell: true`)**:把整个 `command` 字符串交给 shell 解释
///   (Unix: `/bin/sh -c`;Windows: `cmd /C`).此时 `args` 字段被忽略.
///   shell 模式适用于 `>` / `|` / `&&` / `~` 和 glob 等 shell 语法.
///
/// 两种模式下,args / command 里的 `${output_path}` 都会被替换为当前 output 文件的绝对路径.
///
/// **串行执行(`serial: true`)**:
/// 把命令标记为「串行执行」后,所有相同 `command` 字符串的触发
/// (无论是 auto-save / manual-save / ItemAction 点击 / 外部 reload 引起的 post_save)
/// 都通过一个共享的后台 worker 按顺序消费,**保证同一时刻只有一个该命令的实例在运行**.
/// 适用于会与自身产生 race condition 的命令(如 rsync 同步同一文件:并发多个 rsync 会让远端
/// 拿到不一致的快照).
///
/// - 默认 `false`(并发 spawn,与历史行为一致),向后兼容所有现有 schema.
/// - `serial: true` 的命令走串行 worker;同一 `[[post_save.commands]]` 或 `[[configs.actions.commands]]`
///   列表中其他 `serial: false` 的命令**仍按 fire-and-forget 并发**.
/// - 跨 post_save 与 ItemAction 共享同一 `command` 字符串的 worker(这是有意设计:同一 shell
///   命令的多次触发天然应该串行).
/// - 永久阻塞 worker,空闲时不消耗 CPU;进程退出时由 OS 回收.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShellCommand {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// 设为 `true` 时:把 `command` 整串交给 shell 执行(Unix → `sh -c`,Windows → `cmd /C`).
    /// 此时 `args` 字段被忽略.
    #[serde(default)]
    pub shell: bool,
    /// 把命令标记为「串行执行」.详见 [`ShellCommand`] 文档注释的"串行执行"段.
    /// 默认 `false`(并发 spawn,历史行为).
    #[serde(default)]
    pub serial: bool,
}

/// 保存成功后顺序执行的命令集合.
///
/// - `enabled`:总开关;缺省 false(不启用).schema 里整段缺省也等同于禁用
/// - `commands`:顺序执行的命令列表;任一失败后行为由 `stop_on_error` 决定
/// - `timeout_ms`:单条命令的最大执行时间;None / 0 回退 DEFAULT_POST_SAVE_TIMEOUT_MS,
///   范围 [1, MAX_POST_SAVE_TIMEOUT_MS],超出静默回退默认.
/// - `stop_on_error`:true 时遇到失败立刻停止后续命令;false(默认)继续跑
/// - `blocking`:true 时命令执行期间禁止整个界面操作(控件禁用 + 居中提示),
///   直到所有命令执行完毕才解锁;false(默认)异步 fire-and-forget,界面不阻塞
/// - `blocking_text` / `blocking_background` / `blocking_color` / `blocking_size`:
///   blocking 居中提示的自定义文案 / 背景色 / 文字颜色 / 字号;缺省用默认
///
/// post_save 与文件保存分离:命令失败不会回滚已写入的 output 文件,
/// 从而保证配置数据不会因外部工具故障而丢失.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PostSaveConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub commands: Vec<ShellCommand>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub stop_on_error: bool,
    /// 设为 `true` 时:post_save 命令执行期间禁止整个界面操作(控件禁用 + 居中提示),
    /// 直到所有命令执行完毕才解锁。默认 `false`(异步 fire-and-forget,界面不阻塞)。
    #[serde(default)]
    pub blocking: bool,
    /// blocking 居中提示文案;None → "正在执行保存后命令…"
    #[serde(default)]
    pub blocking_text: Option<String>,
    /// blocking 居中提示背景色(hex / named color);None → 无背景
    #[serde(default)]
    pub blocking_background: Option<String>,
    /// blocking 居中提示文字颜色(hex / named color);None → 主题前景色
    #[serde(default)]
    pub blocking_color: Option<String>,
    /// blocking 居中提示字号(像素);None → 主题默认字号
    #[serde(default)]
    pub blocking_size: Option<f32>,
}

/// 默认 post_save 单条命令超时(毫秒)
pub const DEFAULT_POST_SAVE_TIMEOUT_MS: u64 = 30_000;
/// post_save 单条命令超时上限(10 分钟).超过视为非法 → 静默回退默认.
pub const MAX_POST_SAVE_TIMEOUT_MS: u64 = 600_000;

/// 保存模式:自动 / 手动
fn default_true() -> bool {
    true
}

/// 顶层 render 区段的轻量引用.
///
/// 纯解析产物;`#[serde(skip)]` 不进入 schema 文本.用 key (`String`) 而非
/// index 引用特定 item / group,经得起 validate / retain / clamped_default
/// 等下游 pass 删 key 后仍稳定.详见 [`ConfigSchema::section_order`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectionKind {
    /// 顶层 `configs` 中 `key` 指定的那一项
    Config(String),
    /// 顶层 `groups` 中 `key` 指定的那一个组(整组,内含 items)
    Group(String),
}

/// [`ConfigSchema::section_order`] 的便捷别名.
pub type SectionOrder = Vec<SectionKind>;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ConfigSchema {
    /// 应用标题(heading + 窗口标题);缺省时使用 DEFAULT_TITLE
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub window: Option<WindowConfig>,
    #[serde(default)]
    pub output: Option<OutputConfig>,
    /// UI 主题.深色白名单:`"dark"`、`"night"`;浅色:`"light"` 或其他未识别字符串(向后兼容).
    /// 主题由 schema 唯一决定,确保界面与配置保持一致;manifest 顶层 `theme` 会优先于本字段.
    #[serde(default)]
    pub theme: Option<String>,
    /// 全局字体配置.同时支持 manifest 顶层覆盖(优先级更高,见 `Manifest::font`).
    /// 字段含义:
    /// - `family`:系统字体家族名(如 `"PingFang SC"` / `"Helvetica"`).
    ///   找不到时按 Configen 既有契约 warn + 自动 fallback,不阻断启动.
    /// - `style`:normal / italic / oblique.
    /// - `weight`:100..=900(CSS font-weight 数字),缺省由 family 自身 face 决定.
    /// - `path`:本地 .ttf/.otf 绝对路径;提供时优先级高于 family.
    /// - `default_size`:label 默认字号(pt),会应用到所有 TextStyle.
    /// - `default_color`:label 默认颜色(hex / named color);字段级 `color` 仍可覆盖.
    #[serde(default)]
    pub font: Option<FontConfig>,
    /// UI 显隐开关集合.见 [`UiConfig`].None / 缺省字段 = 全部显示.
    #[serde(default)]
    pub ui: Option<UiConfig>,
    /// 保存成功后执行的 shell 命令集合.None / 未启用 → 不执行任何命令.
    /// 见 [`PostSaveConfig`].
    #[serde(default)]
    pub post_save: Option<PostSaveConfig>,
    /// 固定重绘间隔(毫秒).None / 0 → 不做固定周期重绘(默认),
    /// 纯依赖输入事件和后台任务回收;正整数 → 每 N 毫秒强制唤醒一帧.
    /// 适用于:
    /// - 状态栏展示活动时钟 / 计时器
    /// - 轮询某个外部文件状态
    /// - 简单动画 / loading 旋转
    ///   范围 [1, MAX_REPAINT_INTERVAL_MS];越界静默回退 None.
    #[serde(default)]
    pub repaint_interval_ms: Option<u64>,
    /// 工作区级间距栅格 token.接受 `xs` / `sm` / `md` / `lg` / `xl`(大小写不敏感),
    /// 对应 2 / 4 / 8 / 12 / 16 像素,作为未显式写 `padding` / `margin` 的项的归一化默认值.
    /// 字段级 `padding` / `margin` 显式值优先级高于本字段推导值.
    /// 缺省 / 非法字符串 → `Md` (8 px).
    /// 详见 [`crate::schema::spacing::SpacingScale`] 与 `docs/style-guide.md` §9.
    #[serde(default)]
    pub spacing_scale: Option<String>,
    /// 工作区级动画 token.见 [`crate::schema::motion::MotionConfig`].
    /// 4 个字段全部 `Option` + `#[serde(default)]`,缺省 / 全部 None → 0 ms(瞬切,历史行为).
    /// v0.2.0 仅 `hover_ms` + `easing` 消费(hover 背景色 / 边框色 lerp);
    /// `focus_ms` / `transition_ms` 留作后续 PR.
    /// 详见 `docs/style-guide.md` §11.
    #[serde(default)]
    pub motion: Option<MotionConfig>,
    #[serde(default)]
    pub configs: Vec<ConfigItem>,
    /// 可选:把若干 ConfigItem 包成可折叠/可样式化的分组.
    /// 渲染顺序见 [`ConfigGroup`] 文档.缺省 None → 仅按 `configs` 顺序渲染.
    #[serde(default)]
    pub groups: Option<Vec<ConfigGroup>>,
    /// 可选:解析阶段从 raw 文本扫描出的"顶层 configs / groups 数组在源文
    /// 件中的出现顺序",`None` 时回退 legacy 3 阶段渲染.
    ///
    /// - `#[serde(skip)]` 防止 schema 作者误写;始终由 parse 阶段填充.
    /// - `default_schema()` / 程序内直接构造的 `ConfigSchema` 都设 `None`,
    ///   走 fallback,与历史行为逐位等价.
    /// - parse 后 validate / retain 可能丢弃 key;若某 `SectionKind` 引用
    ///   的 key 在最终 schema 中不存在,render 时 `info!` 静默 skip.
    #[serde(skip)]
    pub section_order: Option<SectionOrder>,
}

impl ConfigSchema {
    /// 返回 schema 中所有"应该被 state 跟踪"的 ConfigItem,按声明顺序.
    ///
    /// 包含:
    /// 1. 顶层 `configs` 中 `group == None` 的项(按文件顺序)
    /// 2. 所有 `groups[*].items`(按 groups 数组顺序 + 各组内 items 顺序)
    /// 3. 顶层 `configs` 中 `group == Some(_)` 但 key 未在任何 `groups[*].items`
    ///    出现的项(orphan,按文件顺序追加)
    ///
    /// 同一 key 在多处出现时,按上述顺序保留先出现的(顶层 `group == None` 优先,
    /// 之后是 group.items,最后是 orphan 顶层项).这同时修复了 `default_schema()`
    /// 早期版本中 `experimental.cache_size_mb` 在顶层 + group.items 重复声明导致
    /// 自身违反 `validate_config_paths` 的回退自相矛盾:即使将来再出现重复声明,
    /// `all_items()` 仍能给出去重的稳定结果.
    ///
    /// 这一份清单同时供:
    /// - `AppState::from_schema[_with_overrides]` 初始化 values
    /// - `AppState::ordered_pairs` 写盘顺序
    /// - `AppState::retain_for_schema` schema 切换后的清理
    ///
    /// 重复 key(同一 key 出现在顶层 configs 与某 group.items)在初始化阶段由
    /// `parse_schema` 校验阶段归一化:顶层那一份 group=Some(_)+ 出现在 group.items
    /// 中的 key 会被忽略,只有 group.items 内的那一份进入 values.
    pub fn all_items(&self) -> Vec<&ConfigItem> {
        use std::collections::HashSet;
        let mut out: Vec<&ConfigItem> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        // 1) 顶层 configs 中无 group 归属的项
        for item in self.configs.iter().filter(|i| i.group.is_none()) {
            if seen.insert(item.key.as_str()) {
                out.push(item);
            }
        }
        // 收集 group.items 已声明的 key(用于第 3 步去重)
        let grouped_keys: HashSet<&str> = self
            .groups
            .as_ref()
            .map(|gs| {
                gs.iter()
                    .flat_map(|g| g.items.iter().map(|i| i.key.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        // 2) 所有 group.items(去重避免 group 内部自身重复)
        if let Some(groups) = self.groups.as_ref() {
            for g in groups {
                for item in &g.items {
                    if seen.insert(item.key.as_str()) {
                        out.push(item);
                    }
                }
            }
        }
        // 3) 顶层 configs 中带 group 字段但 key 未在 group.items 出现的项(orphan)
        for item in self
            .configs
            .iter()
            .filter(|i| i.group.is_some())
            .filter(|i| !grouped_keys.contains(i.key.as_str()))
        {
            if seen.insert(item.key.as_str()) {
                out.push(item);
            }
        }
        out
    }

    /// 解析 `spacing_scale` 字符串到 [`SpacingScale`] 枚举.
    ///
    /// 大小写不敏感 + trim;非法值静默回退 `Md`(缺省),与字段缺省行为一致.
    /// 返回 `Copy`,渲染热路径零分配.
    pub fn spacing_scale_kind(&self) -> SpacingScale {
        match self
            .spacing_scale
            .as_deref()
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("xs") => SpacingScale::Xs,
            Some("sm") => SpacingScale::Sm,
            Some("lg") => SpacingScale::Lg,
            Some("xl") => SpacingScale::Xl,
            _ => SpacingScale::Md,
        }
    }

    /// 返回 schema 顶层 `motion` 配置的克隆;`None` → 全 `None` 默认值.
    /// 调用方可安全地 `.unwrap_or_default()` 链式取值.
    pub fn motion_config(&self) -> MotionConfig {
        self.motion.clone().unwrap_or_default()
    }
}

/// 默认应用标题
pub const DEFAULT_TITLE: &str = "Configen";

/// 默认窗口尺寸
pub const DEFAULT_WINDOW: WindowConfig = WindowConfig {
    width: 560.0,
    height: 460.0,
    min_width: DEFAULT_WINDOW_MIN_WIDTH,
    min_height: DEFAULT_WINDOW_MIN_HEIGHT,
    resizable: true,
    always_on_top: false,
    position: Some(WindowPositionPreset::Center),
    x: None,
    y: None,
};

/// 内置默认 schema,核心字段与仓库根目录的 `schema.example.json` 保持一致.
/// 统一的默认内容既能提供可用的回退界面,也让示例文件可以直接作为起点.
///
/// 字段数量与顺序必须与 `schema.example.json` 的顶层 `configs` 一致
/// (见 `default_schema_configs_match_example` 测试).
pub fn default_schema() -> ConfigSchema {
    let mut schema =
        ConfigSchema {
            title: Some("Configen 示例配置".to_string()),
            window: Some(WindowConfig {
                width: 1000.0,
                height: 800.0,
                min_width: DEFAULT_WINDOW_MIN_WIDTH,
                min_height: DEFAULT_WINDOW_MIN_HEIGHT,
                resizable: true,
                always_on_top: false,
                position: Some(WindowPositionPreset::Center),
                x: None,
                y: None,
            }),
            output: Some(OutputConfig {
                path: PathBuf::from("~/.config/configen/example-output.json"),
                create_parents: true,
                save_mode: SaveMode::Auto,
                auto_save_interval_ms: Some(200),
                reload_policy: ReloadPolicy::None,
                format: OutputFormat::Json,
            }),
            theme: Some("light".to_string()),
            font: None,
            ui: None,
            configs: vec![
            ConfigItem::new(
                "enable_logging",
                "启用日志",
                ConfigType::Boolean,
                serde_json::json!(true),
            )
            .with_size(18.0)
            .with_color("blue")
            .with_emphasis("strong")
            .with_accent("#4A90E2")
            .with_accent_width(4.0)
            .with_tooltip("全局日志开关(强调示例:strong + 左侧蓝色色条)"),
            // 演示 v0.0.13 show_when:本字段决定下面 timeout_ms 是否显示.
            ConfigItem::new(
                "enable_experimental_timeouts",
                "启用实验性超时控制",
                ConfigType::Boolean,
                serde_json::json!(false),
            )
            .with_description("开启后,下方 \"请求超时(毫秒)\" 字段才会出现."),
            // 本次新增:演示 group 级别 show_when — 控制 experimental_block
            // group 整体可见性.
            ConfigItem::new(
                "enable_experimental",
                "启用实验性功能",
                ConfigType::Boolean,
                serde_json::json!(false),
            )
            .with_description("开启后显示下方的 实验性功能区 整组."),
            ConfigItem::new(
                "log_level",
                "日志级别",
                ConfigType::StringEnum,
                serde_json::json!("info"),
            )
            .with_options(vec![
                "debug".into(),
                "info".into(),
                "warn".into(),
                "error".into(),
            ])
            .with_size(16.0)
            .with_color("#4A90E2")
            .with_accent("#82B4E6")
            .with_preset("card")
            .with_choices_style("radio"),
            // 演示 v0.0.14 number_widget=slider:横向 slider + percentage format 提示.
            ConfigItem::new(
                "ui.volume",
                "主音量",
                ConfigType::Integer,
                serde_json::json!(70),
            )
            .with_min(0.0)
            .with_max(100.0)
            .with_step(5.0)
            .with_number_widget("slider")
            .with_format("percentage")
            .with_description("slider 控件 + percentage 格式提示,UI 上拖动条 + \"= 70%\" 提示."),
            ConfigItem::new(
                "max_connections",
                "最大连接数",
                ConfigType::Integer,
                serde_json::json!(100),
            )
            .with_color("green")
            .with_emphasis("weak")
            .with_preset("minimal")
            .with_min(1.0)
            .with_max(10_000.0)
            .with_step(10.0),
            ConfigItem::new(
                "timeout_secs",
                "超时(秒)",
                ConfigType::Number,
                serde_json::json!(30.5),
            )
            .with_color("orange"),
            ConfigItem::new(
                "api_token",
                "API Token",
                ConfigType::String,
                serde_json::json!(""),
            )
            .with_text_width(480.0)
            .with_color("gray")
            .with_tooltip("复制后请妥善保管")
            .with_placeholder("sk-xxxxxxxxxxxxxxxx")
            .with_pattern(r"^sk-[A-Za-z0-9_-]+$"),
            ConfigItem::new(
                "custom_template",
                "自定义模板",
                ConfigType::String,
                serde_json::json!(""),
            )
            .with_text_width(640.0)
            .with_multiline_rows(8)
            .with_preset("underlined"),
            ConfigItem::new(
                "deprecated_legacy_flag",
                "[已弃用] 旧版兼容开关",
                ConfigType::Boolean,
                serde_json::json!(false),
            )
            .with_hidden(true)
            .with_tooltip("仅在迁移期使用,新部署可忽略"),
            ConfigItem::new(
                "maintenance_mode",
                "维护模式(只读):开启后所有用户操作都将暂停,直至重启进程",
                ConfigType::Boolean,
                serde_json::json!(false),
            )
            .with_disabled(true)
            .with_accent("#999999")
            .with_tooltip("需要重启进程才能切换")
            .with_multiline_label(true),
            // 演示新能力:prefix/suffix/description/divider/pill preset
            ConfigItem::new(
                "experimental.cache_size_mb",
                "缓存大小(MB)",
                ConfigType::Integer,
                serde_json::json!(64),
            )
            .with_prefix("[实验]")
            .with_suffix("(重启生效)")
            .with_description("较大的缓存能减少 I/O,但会占用更多内存;建议 32-256 MB.")
            .with_divider(crate::schema::DividerKind::Above)
            .with_preset("pill")
            .with_format("bytes"),
            // 演示新能力(v0.0.12):format=duration_ms,UI 旁显示 `5.000s` 等人类可读 hint.
            ConfigItem::new(
                "experimental.timeout_ms",
                "请求超时(毫秒)",
                ConfigType::Integer,
                serde_json::json!(5000),
            )
            .with_format("duration_ms")
            .with_number_widget("stepper")
            .with_min(100.0)
            .with_max(60000.0)
            .with_step(100.0)
            .with_description("拖动时旁边会显示 `5.000s` 这样的人类可读 hint. number_widget=stepper 演示 [-][+] 按钮.")
            // v0.0.13:show_when 演示 — 仅当上面"启用实验性超时控制"为 true 时显示.
            .with_show_when(crate::schema::ShowWhenSpec::Single(
                crate::schema::ShowWhenClause {
                    key: "enable_experimental_timeouts".into(),
                    equals: serde_json::json!(true),
                },
            )),
            // 演示新能力(v0.0.10):accent_position=top + hover_background/hover_border_color
            ConfigItem::new(
                "experimental.bypass_cache",
                "跳过缓存(实验)",
                ConfigType::Boolean,
                serde_json::json!(false),
            )
            .with_accent("#E69500")
            .with_accent_position(crate::schema::AccentPosition::Top)
            .with_accent_width(2.0)
            .with_preset("card")
            .with_background("#FFFFFF")
            .with_hover_background("#FFF4E0")
            .with_hover_border_color("#E69500")
            .with_border_width(1.0)
            .with_border_color("#E0E0E0")
            .with_description(
                "鼠标悬停时整个字段从白色变为暖黄色,边框同步切换为强调色;色条在顶部,色条宽度 2px.",
            ),
            // 演示新能力(v0.0.11):prefix/suffix/description 独立颜色 + 字号
            // + actions_align=left + divider_style=dashed.
            ConfigItem::new(
                "experimental.advanced_format",
                "高级输出格式",
                ConfigType::StringEnum,
                serde_json::json!("json"),
            )
            .with_options(vec!["json".into(), "yaml".into(), "toml".into(), "msgpack".into()])
            .with_prefix("[!]")
            .with_prefix_color("#E69500")
            .with_prefix_size(11.0)
            .with_suffix("(实验)")
            .with_suffix_color("#888888")
            .with_suffix_size(11.0)
            .with_description(
                "切换后下次保存生效.可在 description / prefix / suffix 上独立设置颜色和字号.",
            )
            .with_description_color("#336699")
            .with_description_size(11.0)
            // 注:故意不给这个 item 加 actions,保留默认 schema "无外部命令" 的安全语义.
            // actions_align 仍设置以演示属性解析;运行时没有 actions → 不渲染按钮.
            .with_actions_align("left")
            .with_divider_style("dashed")
            .with_divider_width(1.0)
            .with_divider_color("#E69500"),
            // 演示新能力(v0.0.11):accented preset = 浅色卡片 + 左侧重点色条;divider_style=thick.
            ConfigItem::new(
                "experimental.accent_demo",
                "重点字段示例(accented preset)",
                ConfigType::Boolean,
                serde_json::json!(true),
            )
            .with_preset("accented")
            .with_accent("#E69500")
            .with_description(
                "本字段用 preset=\"accented\" 一行快速获得「浅色卡片 + 左侧重点色条」效果.",
            )
            .with_divider_style("thick")
            .with_divider_color("#E69500"),
        ],
            groups: Some(vec![
                ConfigGroup::new(
                    "server",
                    "服务器连接",
                    vec![
                        ConfigItem::new(
                            "server.host",
                            "服务器地址",
                            ConfigType::String,
                            serde_json::json!("127.0.0.1"),
                        ),
                        ConfigItem::new(
                            "server.port",
                            "服务器端口",
                            ConfigType::Integer,
                            serde_json::json!(8080),
                        )
                        .with_accent("#E69500"),
                    ],
                )
                .with_description("客户端与服务器之间的网络设置")
                .with_default_open(true)
                .with_collapsible(true)
                .with_preset("card")
                .with_background("#F8FBFF")
                .with_border_color("#C8DCEC")
                .with_border_width(1.0)
                .with_radius(6.0)
                .with_padding([12, 8, 12, 8])
                .with_margin([6, 6]),
                ConfigGroup::new(
                    "tls",
                    "TLS 安全选项",
                    vec![
                        ConfigItem::new(
                            "network.tls.enabled",
                            "启用 TLS",
                            ConfigType::Boolean,
                            serde_json::json!(true),
                        )
                        .with_emphasis("strong"),
                        ConfigItem::new(
                            "network.tls.cert_path",
                            "证书路径",
                            ConfigType::String,
                            serde_json::json!("~/.config/configen/cert.pem"),
                        )
                        .with_text_width(480.0),
                        ConfigItem::new(
                            "network.tls.verify",
                            "校验证书",
                            ConfigType::Boolean,
                            serde_json::json!(true),
                        ),
                    ],
                )
                .with_description("留空证书路径 = 不启用 TLS")
                .with_default_open(false)
                .with_collapsible(true)
                .with_accent("#C83232")
                .with_accent_width(4.0),
                // 本次新增:演示 group 级别 show_when — experimental_block 整组由
                // enable_experimental 控制可见性.
                ConfigGroup::new(
                    "experimental_block",
                    "实验性功能区(整组条件隐藏)",
                    vec![
                        ConfigItem::new(
                            "experimental_block.timeout_ms",
                            "请求超时",
                            ConfigType::Integer,
                            serde_json::json!(5000),
                        ),
                        ConfigItem::new(
                            "experimental_block.retries",
                            "重试次数",
                            ConfigType::Integer,
                            serde_json::json!(3),
                        ),
                    ],
                )
                .with_description("由 enable_experimental 全局开关控制整组可见")
                .with_default_open(true)
                .with_collapsible(true)
                .with_show_when(crate::schema::ShowWhenSpec::Single(
                    crate::schema::ShowWhenClause {
                        key: "enable_experimental".into(),
                        equals: serde_json::json!(true),
                    },
                )),
                ConfigGroup::new(
                    "experimental",
                    "实验性功能",
                    vec![
                        ConfigItem::new(
                            "experimental.cache_size_mb",
                            "缓存大小(MB)",
                            ConfigType::Integer,
                            serde_json::json!(64),
                        )
                        .with_align("left"),
                    ],
                )
                .with_description("下列选项可能在未来版本调整或移除")
                .with_default_open(true)
                .with_collapsible(false)
                .with_preset("minimal")
                .with_margin([8, 8])
                // 注:这里 items 不空;with_empty_message 只是 demo builder 用法.
                // 若把 items 改回 vec![] 即可看到 "该模块暂无配置项" 占位提示.
                .with_empty_message("该模块暂无配置项"),
            ]),
            // 外部命令必须由用户显式启用,避免默认配置产生系统副作用.
            post_save: None,
            // 默认不做固定重绘;用户按需在 schema.json 里开启.
            repaint_interval_ms: None,
            // 默认走 Md(8 px),与现有 card preset 的 padding 等价.
            spacing_scale: None,
            // 默认无动画,hover 颜色瞬切(egui 默认行为).
            motion: None,
            // 内置默认不走 source-order 渲染:用 legacy 3 阶段路径,既与历史
            // 行为逐位等价,又避开 25+ 个 with_* chain 重组引入的顺序歧义.
            section_order: None,
        };

    // 内置配置与文件配置复用同一组归一化规则,保证路径展开和边界处理一致.
    schema.window = Some(validate_window(schema.window));
    schema.output = validate_output(schema.output);
    schema.post_save = validate_post_save(schema.post_save);
    schema.repaint_interval_ms = validate_repaint_interval(schema.repaint_interval_ms);
    schema
}

/// 校验 PostSaveConfig:
/// - `enabled == false` → 返回 None(按"未启用"处理)
/// - `commands` 为空 → 返回 None(没东西可执行)
/// - 每条命令的 `command` 必须非空(trim 后);空命令会被丢弃
/// - `timeout_ms` None / 0 / 越界 → DEFAULT_POST_SAVE_TIMEOUT_MS
pub fn validate_post_save(p: Option<PostSaveConfig>) -> Option<PostSaveConfig> {
    let cfg = p?;
    if !cfg.enabled {
        return None;
    }
    let commands: Vec<ShellCommand> = cfg
        .commands
        .into_iter()
        .filter(|c| !c.command.trim().is_empty())
        .collect();
    if commands.is_empty() {
        return None;
    }
    let timeout_ms = normalize_timeout_ms(
        cfg.timeout_ms,
        DEFAULT_POST_SAVE_TIMEOUT_MS,
        MAX_POST_SAVE_TIMEOUT_MS,
    );
    Some(PostSaveConfig {
        enabled: true,
        commands,
        timeout_ms: Some(timeout_ms),
        stop_on_error: cfg.stop_on_error,
        blocking: cfg.blocking,
        blocking_text: cfg.blocking_text,
        blocking_background: cfg.blocking_background,
        blocking_color: cfg.blocking_color,
        blocking_size: cfg.blocking_size,
    })
}

/// 把 `Option<u64>` clamp 到 [1, max],缺省 = default.
/// (此函数对"在范围外回退 default"的语义不适用 — 见 `normalize_timeout_ms`.)
fn clamp_ms(ms: Option<u64>, default: u64, max: u64) -> u64 {
    ms.unwrap_or(default).clamp(1, max)
}

/// 把 `Option<u64>` 归一化:None / 0 / > max 都视作"非法",返回 `default`;
/// 1..=max 范围原样返回.用于 validate 路径(out-of-range → 静默回退 default).
fn normalize_timeout_ms(ms: Option<u64>, default: u64, max: u64) -> u64 {
    match ms {
        Some(n) if (1..=max).contains(&n) => n,
        _ => default,
    }
}

/// 解析后的 post_save 单条命令超时(>= 1,<= MAX).
pub fn effective_post_save_timeout_ms(p: &PostSaveConfig) -> u64 {
    clamp_ms(
        p.timeout_ms,
        DEFAULT_POST_SAVE_TIMEOUT_MS,
        MAX_POST_SAVE_TIMEOUT_MS,
    )
}

/// 校验并归一化 [`ConfigItem`] 的命令按钮列表.
///
/// - `None` / 空 Vec → 返回 `None`(等同未配置,不渲染按钮)
/// - 空 `label`(trim 后)→ 丢弃该按钮
/// - 空 `commands`(每条 `command` 必须 trim 后非空)→ 丢弃该按钮
/// - `timeout_ms` None / 0 / 越界 → DEFAULT_POST_SAVE_TIMEOUT_MS
///
/// 错误只丢弃,不抛 Err,保证单条按钮配置错误不影响整个 item.
pub fn validate_actions(actions: Option<Vec<ItemAction>>) -> Option<Vec<ItemAction>> {
    let actions = actions?;
    let mut out: Vec<ItemAction> = Vec::with_capacity(actions.len());
    for mut a in actions {
        let trimmed_label = a.label.trim();
        if trimmed_label.is_empty() {
            continue;
        }
        a.label = trimmed_label.to_string();
        let commands: Vec<ShellCommand> = a
            .commands
            .into_iter()
            .filter(|c| !c.command.trim().is_empty())
            .collect();
        if commands.is_empty() {
            continue;
        }
        a.commands = commands;
        a.timeout_ms = Some(normalize_timeout_ms(
            a.timeout_ms,
            DEFAULT_POST_SAVE_TIMEOUT_MS,
            MAX_POST_SAVE_TIMEOUT_MS,
        ));
        out.push(a);
    }
    if out.is_empty() { None } else { Some(out) }
}

/// 解析后的 item action 单条命令超时.
pub fn effective_item_action_timeout_ms(a: &ItemAction) -> u64 {
    clamp_ms(
        a.timeout_ms,
        DEFAULT_POST_SAVE_TIMEOUT_MS,
        MAX_POST_SAVE_TIMEOUT_MS,
    )
}

/// 点击瞬间 toast 默认背景色:浅蓝色,白字可读.
pub const DEFAULT_PENDING_BACKGROUND: &str = "#82B4E6";
/// 全部成功 toast 默认背景色:中绿色,与已有的 ToastKind::Success 深绿区分,
/// 区分动作触发的"已完成"和通用 Save 成功提示.
pub const DEFAULT_SUCCESS_BACKGROUND: &str = "#4FA85F";

/// 文本回退共用:`Option<&str>` 整体 trim 后非空返回该字符串的 owned 副本,
/// 否则调 `fallback` 闭包构造默认值.
pub fn trimmed_or_default<F: FnOnce() -> String>(s: Option<&str>, fallback: F) -> String {
    s.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .unwrap_or_else(fallback)
}

/// 校验 OutputConfig;path 必须非空;同时展开 `~`.
/// - `save_mode` 缺省 → Auto
/// - `auto_save_interval_ms` None / 0 / 越界 → DEFAULT_AUTO_SAVE_INTERVAL_MS
///
/// 检查显式输出格式与路径扩展名是否矛盾。返回提示文本但不改变配置。
pub fn output_format_path_warning(o: &OutputConfig) -> Option<String> {
    let extension = o.path.extension().and_then(|s| s.to_str())?;
    let extension = extension.to_ascii_lowercase();
    let expected = match o.format {
        OutputFormat::Json => "json",
        OutputFormat::Toml => "toml",
    };
    if (expected == "json" && extension == "toml") || (expected == "toml" && extension == "json") {
        Some(format!(
            "输出格式配置为 {}，但输出路径扩展名为 .{}；实际仍按 {} 处理。",
            o.format.as_str().to_ascii_uppercase(),
            extension,
            o.format.as_str().to_ascii_uppercase()
        ))
    } else {
        None
    }
}

pub fn validate_output(o: Option<OutputConfig>) -> Option<OutputConfig> {
    o.and_then(|cfg| {
        if cfg.path.as_os_str().is_empty() {
            return None;
        }
        let interval = normalize_timeout_ms(
            cfg.auto_save_interval_ms,
            DEFAULT_AUTO_SAVE_INTERVAL_MS,
            MAX_AUTO_SAVE_INTERVAL_MS,
        );
        Some(OutputConfig {
            path: expand_tilde(&cfg.path),
            create_parents: cfg.create_parents,
            save_mode: cfg.save_mode,
            auto_save_interval_ms: Some(interval),
            reload_policy: cfg.reload_policy,
            format: cfg.format,
        })
    })
}

/// 解析后的自动保存间隔(毫秒).保证 >= 1,<= MAX_AUTO_SAVE_INTERVAL_MS.
pub fn effective_auto_save_interval_ms(o: &OutputConfig) -> u64 {
    clamp_ms(
        o.auto_save_interval_ms,
        DEFAULT_AUTO_SAVE_INTERVAL_MS,
        MAX_AUTO_SAVE_INTERVAL_MS,
    )
}

impl ConfigItem {
    /// 返回 label 字号,与其他展示属性保持统一的访问方式.
    pub fn label_font_size(&self) -> Option<f32> {
        self.size
    }

    /// 解析后的实际多行模式:multiline_rows > 0 时才算多行
    /// 0 和 None 都是单行
    pub fn effective_multiline(&self) -> bool {
        self.multiline_rows.map(|n| n > 0).unwrap_or(false)
    }

    /// 解析后的实际行数:仅在多行时调用;0 在调用方已被过滤,所以这里直接 unwrap
    pub fn effective_multiline_rows(&self) -> u32 {
        // 调用方保证 effective_multiline() == true,所以这里 unwrap_or 是安全的
        self.multiline_rows.filter(|&n| n > 0).unwrap_or(1)
    }

    /// color 字符串 → egui::Color32.
    /// 接受 hex "#RRGGBB" / "#RGB"(缩写),或 named color.
    /// 字段级 `color` 始终优先;`None` 时回退到 `fallback`(通常来自
    /// `FontConfig::default_color`),仍为 `None` 则让 UI 用主题默认.
    pub fn label_color(&self, fallback: Option<egui::Color32>) -> Option<egui::Color32> {
        if let Some(raw) = self.color.as_deref() {
            return parse_color(raw);
        }
        fallback
    }
}

impl ConfigItem {
    /// 强调强度枚举:返回 None 表示 None/"normal"(默认).
    /// 字符串不区分大小写;非法值返回 None(静默容错).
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

    /// emphasis 应用于 label 字号的乘数(对 `size` 字段再缩放一次).
    /// strong=1.10,weak=0.92,normal=1.0.
    pub fn emphasis_size_scale(&self) -> f32 {
        match self.emphasis_kind() {
            Emphasis::Strong => 1.10,
            Emphasis::Weak => 0.92,
            Emphasis::Normal => 1.0,
        }
    }

    /// 解析背景色为 Color32.None / 非法字符串 → None.
    pub fn background_color(&self) -> Option<egui::Color32> {
        self.background.as_deref().and_then(parse_color)
    }

    impl_color_value_getter!(border_color => border_color_value);

    /// 解析左侧色条颜色.
    pub fn accent_color(&self) -> Option<egui::Color32> {
        self.accent.as_deref().and_then(parse_color)
    }

    /// 左侧色条宽度.缺省走 [DEFAULT_ACCENT_WIDTH].
    pub fn accent_width(&self) -> f32 {
        self.accent_width
            .filter(|&w| w > 0.0)
            .unwrap_or(DEFAULT_ACCENT_WIDTH)
    }
    /// accent 色条相对字段内容的位置.缺省 [`AccentPosition::Left`].
    pub fn accent_position_kind(&self) -> AccentPosition {
        self.accent_position.unwrap_or_default()
    }
    /// hover 时的行背景色(若有).
    pub fn hover_background_color(&self) -> Option<egui::Color32> {
        self.hover_background.as_deref().and_then(parse_color)
    }
    impl_color_value_getter!(hover_border_color => hover_border_color_value);

    /// 边框宽度.<= 0 视为无边框.
    pub fn border_width_value(&self) -> f32 {
        self.border_width.filter(|&w| w > 0.0).unwrap_or(0.0)
    }

    /// 圆角半径(像素).None / 负值 → 0.
    pub fn radius_value(&self) -> f32 {
        self.radius.filter(|&r| r >= 0.0).unwrap_or(0.0)
    }

    /// 解析 padding 字段 → [left, right, top, bottom].
    /// 缺省 → 全 0.
    pub fn padding_lr_tb(&self) -> [i8; 4] {
        self.padding.unwrap_or([0, 0, 0, 0])
    }

    /// 解析 margin 字段 → [top, bottom].
    /// 缺省 → 全 0.
    pub fn margin_tb(&self) -> [i8; 2] {
        self.margin.unwrap_or([0, 0])
    }

    /// 对齐方式.缺省 / 非法字符串 → Left.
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

    /// 宽度策略.缺省 / 非法 → Fill.
    pub fn width_strategy(&self) -> WidthStrategy {
        let Some(s) = self.width.as_deref() else {
            return WidthStrategy::Fill;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => WidthStrategy::Auto,
            _ => WidthStrategy::Fill,
        }
    }

    /// preset 字符串 → PresetKind.非法 / 缺省 → None(不应用预设).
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

    /// divider 字段 → DividerKind.缺省 / 非法 → None.
    pub fn divider_kind(&self) -> Option<DividerKind> {
        self.divider
    }

    /// choices_style 字段 → ChoicesStyle.缺省 / 非法 → Dropdown.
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
    /// 主要服务于 UI 与 state 的双向映射.
    pub fn option_values_map(&self) -> Option<&BTreeMap<String, serde_json::Value>> {
        self.option_values.as_ref()
    }

    /// 给定 UI 标签,返回其在 option_values 中的映射值;
    /// 无映射或缺省 → 退回 `Value::String(label)`(与历史行为一致).
    /// 校验已保证 label ∈ options,即使无映射也安全.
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
    /// BTreeMap 通常 ≤ 10 项,线性扫描足够,无需维护反向索引.
    pub fn resolve_label_for_value(&self, value: &serde_json::Value) -> Option<String> {
        let map = self.option_values.as_ref()?;
        map.iter()
            .find_map(|(k, v)| if v == value { Some(k.clone()) } else { None })
    }

    /// 推导"应存入 AppState 的 default 值".
    ///
    /// string_enum + option_values 场景:把 label 通过 [`resolve_value_for_label`] 转成 mapped
    /// value(否则 state 会持有 label 字符串而非 mapped scalar,落盘类型与 schema 不一致,
    /// 且反查/回退逻辑产生 type mismatch).
    ///
    /// 其他情况:直接克隆 `self.default`,保持原行为.
    /// 类型守卫避免对非字符串 default(如 Number 的 0.0)误走映射路径.
    pub fn effective_default_value(&self) -> serde_json::Value {
        match (&self.option_values, self.default.as_str()) {
            (Some(_), Some(label)) => self.resolve_value_for_label(label),
            _ => self.default.clone(),
        }
    }

    /// hover tooltip 文本:None → 默认"key: <key>";Some("") → 关闭;
    /// Some(s) → 用 s.
    pub fn tooltip_text(&self) -> Option<String> {
        match &self.tooltip {
            None => Some(format!("key: {}", self.key)),
            Some(s) if s.is_empty() => None,
            Some(s) => Some(s.clone()),
        }
    }

    /// 数字字段最小值.<= None 表示无下限.
    pub fn range_min(&self) -> Option<f64> {
        self.min
    }
    /// 数字字段最大值.<= None 表示无上限.
    pub fn range_max(&self) -> Option<f64> {
        self.max
    }
    /// 数字字段步长.None → 走 egui 内置默认.
    pub fn range_step(&self) -> Option<f64> {
        self.step.filter(|&s| s > 0.0)
    }

    /// `format` 字段解析后的强类型.未知 / 缺省 → [NumberFormat::Raw].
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

    /// `number_widget` 字段解析后的强类型.未知 / 缺省 → [NumberWidget::Drag].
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
    /// 若两个都设置,会拼成 `<description>\n格式: <pattern>`.
    /// 仅 description:返回 description;仅 pattern:返回 `格式: <pattern>`;都缺省:None.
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
    /// 当前仅对 `number` / `integer` 类型生效.返回 `Some(corrected)` 表示越界,
    /// `None` 表示无需修正.
    pub fn clamped_default(&self) -> Option<f64> {
        if !matches!(self.r#type, ConfigType::Number | ConfigType::Integer) {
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
    // 二级样式 helper(对应 [`ConfigItem`] 上新加的字段).
    // 设计原则:
    //   - 字段是 `Option<String>` / `Option<f32>` 时,直接返回 `Color32` / `f32`,
    //     parse_color 已处理"非法值静默返回 None".
    //   - 不引入新的 [Default] 行为,以保持现有"未配置就走主题"的语义.
    // ========================================================================

    impl_color_value_getter!(description_color => description_color_value);
    /// description 字号(pt).None → 走主题 small 字号(由调用方 .small() 处理).
    pub fn description_size_value(&self) -> Option<f32> {
        self.description_size.filter(|&s| s > 0.0)
    }
    impl_color_value_getter!(prefix_color => prefix_color_value);
    /// prefix 文本字号(pt).
    pub fn prefix_size_value(&self) -> Option<f32> {
        self.prefix_size.filter(|&s| s > 0.0)
    }
    impl_color_value_getter!(suffix_color => suffix_color_value);
    /// suffix 文本字号(pt).
    pub fn suffix_size_value(&self) -> Option<f32> {
        self.suffix_size.filter(|&s| s > 0.0)
    }
    /// divider 视觉样式.未知/缺省 → [DividerStyleKind::Solid](默认实线).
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
    /// divider 宽度(像素).None → 走 [resolve_divider_width] 推导.
    pub fn divider_width_value(&self) -> Option<f32> {
        self.divider_width.filter(|&w| w > 0.0)
    }
    impl_color_value_getter!(divider_color => divider_color_value);

    /// actions 按钮的对齐方式.未知/缺省 → Right(保持历史行为).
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
    /// 控件右侧(默认,与历史行为兼容).
    #[default]
    Right,
    /// 控件左侧(label 与 actions 按钮位置互换).
    Left,
}

/// 色条相对字段内容的位置.见 [`ConfigItem::accent_position`].
/// 序列化输出小写字符串 `"left"` / `"right"` / `"top"` / `"bottom"`.
/// 反序列化宽容接受以上 4 个值,大小写不敏感;非法值返回 `Left`(与历史行为兼容).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AccentPosition {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}

impl AccentPosition {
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
    /// 占满父容器可用宽度(默认).
    #[default]
    Fill,
    /// 仅占实际内容宽度.
    Auto,
}

/// `string_enum` 控件样式.见 [`ConfigItem::choices_style`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChoicesStyle {
    /// 下拉框 ComboBox(默认;适合 >= 5 选项).
    #[default]
    Dropdown,
    /// 单选按钮组 RadioButton(适合 <= 4 选项,且需要全展示).
    Radio,
    /// 分段按钮 SelectableLabel group(适合 <= 5 选项,视觉强调).
    Segmented,
}

/// `number` / `integer` 字段的 UI 显示格式.
/// 控制 "拖动控件 + label" 旁边或内部的人类可读展示,**不改变 output 文件的值**.
/// 见 [`ConfigItem::format_kind`] 与 [`number_format_display`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NumberFormat {
    /// 原样显示数字(默认).`f64` 直接 `{}` 或 `integer` 直接显示.
    #[default]
    Raw,
    /// 整数十六进制(`0xFF`).非整数先截断为 i64.
    Hex,
    /// 二进制字节(KB/MB/GB, 1024^n).`5242880` → `"5.0 MB"`.
    Bytes,
    /// 十进制字节(KB/MB/GB, 1000^n).`1500000` → `"1.5 MB"`.
    SiBytes,
    /// 秒数视为时长,显示为 `1h30m15s` / `45s`.
    DurationSeconds,
    /// 毫秒数视为时长,显示为 `1m30.5s`.
    DurationMs,
    /// 数字视为百分比 0-100,显示为 `50.0%`.
    Percentage,
    /// 整数秒数显示为 `1:30:45`(时分秒).
    Seconds,
}

impl NumberFormat {
    /// 字符串表示,用于序列化(`"hex"` / `"bytes"` 等).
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
    /// DragValue 数字框 + 拖动(默认).历史行为.
    #[default]
    Drag,
    /// 横向 slider;需要 `min` / `max` 配对,否则回退到 drag.
    /// 输出 `min`/`max` 区间内的连续值;支持 `step` 步进.
    Slider,
    /// 三段 stepper:`[-] 数字 [+]`,点击 ± step 调整.
    /// 与 drag 同样可点编辑;但提供显式 ± 按钮,触屏/键盘场景更友好.
    Stepper,
}

impl NumberWidget {
    /// 字符串表示(小写),与 `number_widget` 字段反序列化输入对齐.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Drag => "drag",
            Self::Slider => "slider",
            Self::Stepper => "stepper",
        }
    }
}

/// `ConfigItem::is_visible(state)` 便捷 helper:除 `hidden = true` 外,
/// 还把 `show_when` 检查算进去.
impl ConfigItem {
    /// 字段是否应该在 UI 中渲染.hidden = true 永远不渲染;
    /// 否则看 show_when 是否满足(show_when = None 时永远显示).
    pub fn is_visible(&self, state: &crate::state::AppState) -> bool {
        if self.hidden {
            return false;
        }
        evaluate_show_when(self.show_when.as_ref(), state)
    }
}

/// `ConfigGroup` 的可见性判断:`hidden = true` 永远不渲染,
/// 否则看 `show_when` 是否满足(同 [`ConfigItem::is_visible`] 语义).
impl ConfigGroup {
    /// group 是否应该在 UI 中渲染.隐藏时整个容器(header / accent /
    /// description / items / empty_message)都不绘制、不占布局空间.
    /// 与 [`ConfigItem::is_visible`] 语义完全对称.
    pub fn is_visible(&self, state: &crate::state::AppState) -> bool {
        if self.hidden {
            return false;
        }
        evaluate_show_when(self.show_when.as_ref(), state)
    }
}
#[cfg(test)]
mod font_config_tests {
    //! `FontConfig` 的 JSON 解析、字段校验、Schema/Manifest 集成.
    use super::*;

    fn parse(raw: &str) -> serde_json::Result<FontConfig> {
        serde_json::from_str(raw)
    }

    #[test]
    fn parses_full_json() {
        let raw = r##"{
            "family": "PingFang SC",
            "style": "italic",
            "weight": 600,
            "path": "/tmp/font.ttf",
            "default_size": 16.0,
            "default_color": "#336699"
        }"##;
        let cfg = parse(raw).expect("full json 应被解析");
        assert_eq!(cfg.family.as_deref(), Some("PingFang SC"));
        assert_eq!(cfg.style, Some(FontStyle::Italic));
        assert_eq!(cfg.weight, Some(600));
        assert_eq!(cfg.path.as_deref(), Some(Path::new("/tmp/font.ttf")));
        assert_eq!(cfg.default_size, Some(16.0));
        assert_eq!(cfg.default_color.as_deref(), Some("#336699"));
        assert!(!cfg.is_empty());
    }

    #[test]
    fn parses_partial_json() {
        let cfg = parse(r#"{ "family": "Helvetica" }"#).expect("partial json 应被解析");
        assert_eq!(cfg.family.as_deref(), Some("Helvetica"));
        assert_eq!(cfg.style, None);
        assert_eq!(cfg.weight, None);
        assert_eq!(cfg.path, None);
        assert_eq!(cfg.default_size, None);
        assert_eq!(cfg.default_color, None);
        assert!(!cfg.is_empty());
    }

    #[test]
    fn parses_empty_object() {
        let cfg = parse("{}").expect("空对象应被解析");
        assert!(cfg.is_empty(), "空对象应视为未配置字体");
    }

    #[test]
    fn style_oblique_maps_to_italic() {
        let cfg = parse(r#"{ "style": "oblique" }"#).expect("oblique 应被解析");
        assert_eq!(cfg.style, Some(FontStyle::Oblique));
        use font_kit::properties::Style as S;
        assert_eq!(cfg.style.unwrap().to_kit_style(), S::Italic);
    }

    #[test]
    fn rejects_invalid_weight() {
        // u16 上限 65535;65536 / 负数 / 浮点 都应被 serde 拒绝.
        assert!(
            parse(r#"{ "weight": 65536 }"#).is_err(),
            "65536 超出 u16 应失败"
        );
        assert!(parse(r#"{ "weight": -1 }"#).is_err(), "负数应失败");
        assert!(
            parse(r#"{ "weight": 1.5 }"#).is_err(),
            "浮点应失败(serde u16 不接受小数)"
        );
        // 合法值 100..=900 应被接受
        assert!(parse(r#"{ "weight": 100 }"#).is_ok());
        assert!(parse(r#"{ "weight": 900 }"#).is_ok());
        assert!(parse(r#"{ "weight": 1000 }"#).is_ok(), "1000 也是合法 u16");
    }

    #[test]
    fn rejects_unknown_style() {
        assert!(
            parse(r#"{ "style": "wavy" }"#).is_err(),
            "未知 style 应失败"
        );
    }

    #[test]
    fn label_color_uses_field_then_fallback() {
        let item = ConfigItem::new("k", "l", ConfigType::String, serde_json::json!(""));
        assert_eq!(
            item.label_color(Some(egui::Color32::RED)),
            Some(egui::Color32::RED)
        );
        assert_eq!(item.label_color(None), None);
        let item2 = ConfigItem {
            color: Some("red".into()),
            ..item.clone()
        };
        assert_eq!(
            item2.label_color(Some(egui::Color32::BLUE)),
            Some(egui::Color32::from_rgb(220, 80, 80))
        );
    }

    #[test]
    fn schema_with_font_block_roundtrips() {
        let raw = r##"{
            "title": "T",
            "font": { "family": "PingFang SC", "default_size": 14.0 },
            "configs": []
        }"##;
        let s: ConfigSchema = serde_json::from_str(raw).expect("schema 解析");
        let f = s.font.as_ref().expect("font 应被解析");
        assert_eq!(f.family.as_deref(), Some("PingFang SC"));
        assert_eq!(f.default_size, Some(14.0));

        let json = serde_json::to_string(&s).expect("serialize");
        let s2: ConfigSchema = serde_json::from_str(&json).expect("roundtrip deserialize");
        assert_eq!(s, s2);
    }

    #[test]
    fn manifest_with_font_block_roundtrips() {
        let raw = r#"{
            "version": 1,
            "schemas": [],
            "font": { "family": "Helvetica", "default_color": "blue" }
        }"#;
        let m: Manifest = serde_json::from_str(raw).expect("manifest 解析");
        let f = m.font.as_ref().expect("font 应被解析");
        assert_eq!(f.family.as_deref(), Some("Helvetica"));
        assert_eq!(f.default_color.as_deref(), Some("blue"));

        let json = serde_json::to_string(&m).expect("serialize");
        let m2: Manifest = serde_json::from_str(&json).expect("roundtrip deserialize");
        assert_eq!(m, m2);
    }

    #[test]
    fn font_field_is_optional_in_schema_and_manifest() {
        let s: ConfigSchema = serde_json::from_str(r#"{ "configs": [] }"#).unwrap();
        assert!(s.font.is_none());
        let m: Manifest = serde_json::from_str(r#"{ "version": 1, "schemas": [] }"#).unwrap();
        assert!(m.font.is_none());
    }

    #[test]
    fn family_list_splits_comma_separated() {
        // 基本拆分
        let cfg = parse(r#"{ "family": "Helvetica, Arial, sans-serif" }"#).unwrap();
        assert_eq!(
            cfg.family_list(),
            vec![
                "Helvetica".to_string(),
                "Arial".to_string(),
                "sans-serif".to_string()
            ]
        );

        // trim 空白
        let cfg = parse(r#"{ "family": "  Helvetica ,  Arial  ,sans-serif " }"#).unwrap();
        assert_eq!(
            cfg.family_list(),
            vec![
                "Helvetica".to_string(),
                "Arial".to_string(),
                "sans-serif".to_string()
            ]
        );

        // 跳过空段(连续逗号 / 头尾逗号)
        let cfg = parse(r#"{ "family": ",, Helvetica ,, Arial ,," }"#).unwrap();
        assert_eq!(
            cfg.family_list(),
            vec!["Helvetica".to_string(), "Arial".to_string()]
        );

        // 单个 family 不拆分
        let cfg = parse(r#"{ "family": "PingFang SC" }"#).unwrap();
        assert_eq!(cfg.family_list(), vec!["PingFang SC".to_string()]);

        // family 缺失 / 空 → 空 Vec
        let cfg = parse(r#"{}"#).unwrap();
        assert!(cfg.family_list().is_empty());
        let cfg = parse(r#"{ "family": "" }"#).unwrap();
        assert!(cfg.family_list().is_empty());
        let cfg = parse(r#"{ "family": "   " }"#).unwrap();
        assert!(cfg.family_list().is_empty());
        let cfg = parse(r#"{ "family": ", , ," }"#).unwrap();
        assert!(cfg.family_list().is_empty());

        // 含空格的 family 名正确保留
        let cfg = parse(r#"{ "family": "Helvetica Neue, Helvetica" }"#).unwrap();
        assert_eq!(
            cfg.family_list(),
            vec!["Helvetica Neue".to_string(), "Helvetica".to_string()]
        );
    }

    #[test]
    fn family_list_first_family_and_is_empty() {
        // 多 family → first_family 返回第一个
        let cfg = parse(r#"{ "family": "Helvetica Neue, Arial" }"#).unwrap();
        assert_eq!(cfg.first_family().as_deref(), Some("Helvetica Neue"));

        // 单 family
        let cfg = parse(r#"{ "family": "PingFang SC" }"#).unwrap();
        assert_eq!(cfg.first_family().as_deref(), Some("PingFang SC"));

        // 空 → is_empty() 与 first_family() 一致
        let cfg = parse(r#"{}"#).unwrap();
        assert!(cfg.is_empty());
        assert!(cfg.first_family().is_none());

        // 全是空白 → 视为未配置
        let cfg = parse(r#"{ "family": "  , , " }"#).unwrap();
        assert!(cfg.is_empty());
        assert!(cfg.first_family().is_none());

        // 其他字段都为 None,仅 family 有内容 → 非空
        let cfg = parse(r#"{ "family": "X" }"#).unwrap();
        assert!(!cfg.is_empty());
    }

    #[test]
    fn face_field_parses_and_roundtrips() {
        let cfg = parse(r#"{ "face": "Bold Italic" }"#).unwrap();
        assert_eq!(cfg.face.as_deref(), Some("Bold Italic"));
        let json = serde_json::to_string(&cfg).unwrap();
        let cfg2: FontConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(cfg, cfg2);
    }

    #[test]
    fn face_field_is_optional() {
        let cfg = parse(r#"{}"#).unwrap();
        assert!(cfg.face.is_none());
        let s: ConfigSchema = serde_json::from_str(r#"{ "configs": [] }"#).unwrap();
        assert!(s.font.is_none());
    }

    #[test]
    fn is_empty_considers_face() {
        let cfg = parse(r#"{ "face": "Bold" }"#).unwrap();
        assert!(!cfg.is_empty());
        let cfg = parse(r#"{ "face": "" }"#).unwrap();
        assert!(cfg.is_empty());
        let cfg = parse(r#"{ "face": "   " }"#).unwrap();
        assert!(cfg.is_empty());
    }
}

#[cfg(test)]
mod default_schema_sync_tests {
    //! 保证内置回退与示例 schema 的可见核心字段一致.
    //!
    //! post_save 不参与比较,因为 `None` 与 `enabled: false` 都不会执行外部命令.

    use super::*;

    fn load_example_schema() -> ConfigSchema {
        // CARGO_MANIFEST_DIR 在 cargo test 时指向当前 crate 的根
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/schema.example.json");
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("读取 {} 失败: {e}", path.display()));
        parse_schema(&raw)
    }

    #[test]
    fn default_schema_configs_match_example() {
        let example = load_example_schema();
        let default = default_schema();
        assert_eq!(
            default.configs.len(),
            example.configs.len(),
            "configs 数量不一致:default={} vs example={}",
            default.configs.len(),
            example.configs.len()
        );
        // 逐项比对 key + type + default + label
        for (d, e) in default.configs.iter().zip(example.configs.iter()) {
            assert_eq!(d.key, e.key, "configs 顺序或 key 不一致");
            assert_eq!(d.r#type, e.r#type, "key={} 的 type 不一致", d.key);
            assert_eq!(d.label, e.label, "key={} 的 label 不一致", d.key);
            assert_eq!(
                d.default, e.default,
                "key={} 的 default 不一致(default={:?} vs example={:?})",
                d.key, d.default, e.default
            );
        }
    }

    #[test]
    fn default_schema_top_level_matches_example() {
        let example = load_example_schema();
        let default = default_schema();
        assert_eq!(default.title, example.title, "title 不一致");
        // window 字段在 example 中演示了完整的 9 字段扩展(resizable/always_on_top/
        // min_width/min_height/position 都被显式设置),而 default_schema() 的回退窗口
        // 故意保持"用户友好默认"(resizable=true, always_on_top=false, position=Center).
        // 因此仅断言 width/height 一致——这两个字段是 UI 层的强约束.
        let dw = default.window.as_ref().expect("default window 应存在");
        let ew = example.window.as_ref().expect("example window 应存在");
        assert_eq!(
            dw.width, ew.width,
            "window.width 不一致(default={} vs example={})",
            dw.width, ew.width
        );
        assert_eq!(
            dw.height, ew.height,
            "window.height 不一致(default={} vs example={})",
            dw.height, ew.height
        );
        assert_eq!(
            default.output.as_ref().map(|o| &o.path),
            example.output.as_ref().map(|o| &o.path),
            "output.path 不一致"
        );
        assert_eq!(
            default.output.as_ref().map(|o| o.save_mode),
            example.output.as_ref().map(|o| o.save_mode),
            "output.save_mode 不一致"
        );
        assert_eq!(default.theme, example.theme, "theme 不一致");
        // ui 字段在 default 中为 None,example 中显式给出 ui 块;
        // 比对 helper 行为以验证二者都是"全部显示"语义.
        assert_eq!(default.ui, None, "default_schema().ui 应为 None");
        for f in [
            |s: &ConfigSchema| crate::schema::ui_hide(s, |u| u.hide_open_button),
            |s: &ConfigSchema| crate::schema::ui_hide(s, |u| u.hide_schema_path),
            |s: &ConfigSchema| crate::schema::ui_hide(s, |u| u.hide_output_path),
            |s: &ConfigSchema| crate::schema::ui_hide(s, |u| u.hide_show_in_finder_button),
            |s: &ConfigSchema| crate::schema::ui_hide(s, |u| u.hide_menu_bar),
            |s: &ConfigSchema| crate::schema::ui_hide(s, |u| u.hide_tab_bar),
        ] {
            assert_eq!(f(&default), f(&example), "ui hide 行为不一致");
        }
    }

    /// schema.example.json 必须在 window 顶层字段演示 WindowConfig 9 个字段的精确值
    /// (原 gallery_window_features_* 的诉求,迁移到这里,因为独立 file 已合并).
    #[test]
    fn example_schema_window_matches_window_features_demo() {
        let example = load_example_schema();
        let w = example.window.as_ref().expect("window 字段应存在");
        assert_eq!(w.width, 1000.0, "example.window.width 应为 1000");
        assert_eq!(w.height, 800.0, "example.window.height 应为 800");
        assert_eq!(w.min_width, 480.0, "example.window.min_width 应为 480");
        assert_eq!(w.min_height, 360.0, "example.window.min_height 应为 360");
        assert!(!w.resizable, "example.window.resizable 应为 false");
        assert!(w.always_on_top, "example.window.always_on_top 应为 true");
        assert_eq!(
            w.position,
            Some(crate::schema::WindowPositionPreset::TopRight),
            "example.window.position 应为 TopRight"
        );
        assert_eq!(w.x, None, "example.window.x 应为 None");
        assert_eq!(w.y, None, "example.window.y 应为 None");
    }

    /// `experimental.cache_size_mb` 在顶层 `configs` 与 `groups[experimental].items`
    /// 各声明了一份.修复前: `all_items()` 返回两次,触发 `validate_config_paths`
    /// `DuplicatePath` → 回退默认 → 默认自己也过不了 → 自相矛盾.
    /// 修复后: `all_items()` 去重返回 1 份, validate 通过.
    #[test]
    fn all_items_dedupes_default_schema_duplicate() {
        let default = default_schema();
        let items = default.all_items();
        let key = "experimental.cache_size_mb";
        let count = items.iter().filter(|i| i.key == key).count();
        assert_eq!(count, 1, "all_items() 应去重 {key},实际出现 {count} 次");
    }

    /// 序列化 `default_schema()` → JSON → 再 `parse_schema_with_warnings` 读回,
    /// 不应产生 PathConflict 告警.这是「默认 schema 不违反自己的 validate」的直接证明.
    #[test]
    fn default_schema_roundtrips_through_parse_without_path_conflict() {
        let default = default_schema();
        let raw = serde_json::to_string(&default).expect("default_schema 序列化");
        let (parsed, warnings) = parse_schema_with_warnings(&raw, None);
        let path_conflicts: Vec<_> = warnings
            .iter()
            .filter(|w| w.kind == crate::schema::SchemaLoadWarningKind::PathConflict)
            .collect();
        assert!(
            path_conflicts.is_empty(),
            "default_schema() 不应触发 PathConflict 告警,实际: {warnings:?}"
        );
        // 顺带确认 roundtrip 后 all_items 仍去重.
        let parsed_count = parsed
            .all_items()
            .iter()
            .filter(|i| i.key == "experimental.cache_size_mb")
            .count();
        assert_eq!(parsed_count, 1, "roundtrip 后 all_items 仍应去重");
    }
}

// =============================================================================
// Manifest 单元测试: serde / 派生 id / 去重 / 版本错误
// =============================================================================
#[cfg(test)]
mod manifest_tests {
    use super::*;

    #[test]
    fn manifest_serde_roundtrip() {
        let m = Manifest {
            version: MANIFEST_VERSION,
            schemas: vec![ManifestEntry {
                id: "configen2".into(),
                name: "Configen2 主配置".into(),
                path: PathBuf::from("~/Library/Application Support/Configen/schema.json"),
                icon: None,
            }],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,
            ui: None,
        };
        let raw = serde_json::to_string(&m).unwrap();
        let back: Manifest = serde_json::from_str(&raw).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn manifest_serde_omits_none_icon() {
        let raw = serde_json::to_string(&ManifestEntry {
            id: "x".into(),
            name: "X".into(),
            path: PathBuf::from("/x.json"),
            icon: None,
        })
        .unwrap();
        assert!(!raw.contains("icon"), "None icon 必须 omit: {raw}");
    }

    #[test]
    fn manifest_legacy_missing_version_defaults_to_current() {
        // 老用户写 manifest 但忘了写 version:应当默认当前版本.
        let raw = r#"{"schemas":[]}"#;
        let m: Manifest = serde_json::from_str(raw).unwrap();
        assert_eq!(m.version, MANIFEST_VERSION);
    }

    #[test]
    fn manifest_version_mismatch_detected() {
        let raw = r#"{"version":99,"schemas":[]}"#;
        let m: Result<Manifest, _> = serde_json::from_str(raw);
        // 字段类型对得上 → 反序列化成功;version 语义校验交给 io 层(load_manifest 拒绝).
        assert!(m.is_ok());
        let m = m.unwrap();
        assert_ne!(m.version, MANIFEST_VERSION);
    }

    #[test]
    fn manifest_derive_id_is_stable() {
        let p = PathBuf::from("/some/where/schema.json");
        let a = Manifest::derive_id(&p, Some("Configen 主配置"));
        let b = Manifest::derive_id(&p, Some("Configen 主配置"));
        assert_eq!(a, b, "同路径必须派生稳定 id");
        // 不允许未替换的路径分隔符或空格
        assert!(
            a.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
    }

    #[test]
    fn manifest_derive_id_replaces_unsafe_chars() {
        let p = PathBuf::from("/x.json");
        let id = Manifest::derive_id(&p, Some("hello world/foo"));
        assert!(!id.contains(' '), "空格已被替换: {id}");
        assert!(!id.contains('/'), "斜杠已被替换: {id}");
    }

    #[test]
    fn manifest_unique_id_dedupes() {
        let m = Manifest {
            version: MANIFEST_VERSION,
            schemas: vec![ManifestEntry {
                id: "configen".into(),
                name: "Configen".into(),
                path: PathBuf::from("/a.json"),
                icon: None,
            }],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,
            ui: None,
        };
        assert_eq!(m.unique_id("configen"), "configen-2");
        let m2 = Manifest {
            version: MANIFEST_VERSION,
            schemas: vec![
                m.schemas[0].clone(),
                ManifestEntry {
                    id: "configen-2".into(),
                    name: "Configen 2".into(),
                    path: PathBuf::from("/b.json"),
                    icon: None,
                },
            ],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,
            ui: None,
        };
        assert_eq!(m2.unique_id("configen"), "configen-3");
    }

    #[test]
    fn manifest_next_after_prefers_right() {
        let m = Manifest {
            version: MANIFEST_VERSION,
            schemas: vec![
                ManifestEntry {
                    id: "a".into(),
                    name: "A".into(),
                    path: PathBuf::from("/a.json"),
                    icon: None,
                },
                ManifestEntry {
                    id: "b".into(),
                    name: "B".into(),
                    path: PathBuf::from("/b.json"),
                    icon: None,
                },
                ManifestEntry {
                    id: "c".into(),
                    name: "C".into(),
                    path: PathBuf::from("/c.json"),
                    icon: None,
                },
            ],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,
            ui: None,
        };
        // 关闭 b → 优先切到右侧 c,再回退左侧 a.
        assert_eq!(m.next_after("b").unwrap(), "c");
        assert_eq!(m.next_after("a").unwrap(), "b");
        assert_eq!(m.next_after("c").unwrap(), "b");
        assert!(Manifest::empty().next_after("x").is_none());
    }

    #[test]
    fn manifest_lock_edits_defaults_to_false() {
        let raw = r#"{"version":1,"schemas":[]}"#;
        let m: Manifest = serde_json::from_str(raw).unwrap();
        assert!(
            !m.lock_edits,
            "未指定 lock_edits 时应默认为 false (允许编辑)"
        );
        assert!(m.edits_allowed());
    }

    #[test]
    fn manifest_lock_edits_roundtrips() {
        let m = Manifest {
            version: MANIFEST_VERSION,
            schemas: Vec::new(),
            lock_edits: true,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,
            ui: None,
        };
        let raw = serde_json::to_string(&m).unwrap();
        assert!(
            raw.contains("\"lock_edits\":true"),
            "序列化必须含 lock_edits:true: {raw}"
        );
        let back: Manifest = serde_json::from_str(&raw).unwrap();
        assert_eq!(back, m);
        assert!(
            !back.edits_allowed(),
            "lock_edits=true → edits_allowed 应返回 false"
        );
    }

    #[test]
    fn manifest_lock_edits_false_roundtrips() {
        let m = Manifest {
            version: MANIFEST_VERSION,
            schemas: Vec::new(),
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,
            ui: None,
        };
        let raw = serde_json::to_string(&m).unwrap();
        // false 也应被序列化出来,确保 round-trip 一致
        let back: Manifest = serde_json::from_str(&raw).unwrap();
        assert_eq!(back, m);
        assert!(back.edits_allowed());
    }

    #[test]
    fn manifest_empty_has_edits_allowed() {
        assert!(
            Manifest::empty().edits_allowed(),
            "空 manifest 默认允许编辑"
        );
    }
}

#[cfg(test)]
mod style_tests {
    use super::*;
    use serde_json::json;

    fn make_bool_item() -> ConfigItem {
        ConfigItem::new("k", "K", ConfigType::Boolean, json!(false))
    }

    #[test]
    fn preset_none_resolves_to_empty_style() {
        let item = make_bool_item();
        let s = resolve_item_style(&item);
        assert_eq!(s.background, None);
        assert_eq!(s.border_color, None);
        assert_eq!(s.border_width, 0.0);
        assert_eq!(s.radius, 0.0);
        assert_eq!(s.padding, [0, 0, 0, 0]);
        assert_eq!(s.margin, [0, 0]);
    }

    #[test]
    fn preset_card_provides_sane_defaults() {
        let item = make_bool_item().with_preset("card");
        let s = resolve_item_style(&item);
        assert_eq!(s.border_width, DEFAULT_PRESET_BORDER_WIDTH);
        assert_eq!(s.radius, DEFAULT_PRESET_RADIUS);
        assert_eq!(s.padding, [12, 8, 12, 8]);
        assert_eq!(s.margin, [4, 4]);
    }

    #[test]
    fn preset_string_case_insensitive() {
        let item = make_bool_item().with_preset("CARD");
        assert_eq!(item.preset_kind(), PresetKind::Card);
    }

    #[test]
    fn preset_unknown_falls_back_to_none() {
        let item = make_bool_item().with_preset("nonexistent");
        assert_eq!(item.preset_kind(), PresetKind::None);
    }

    #[test]
    fn field_level_overrides_preset() {
        let mut item = make_bool_item();
        item.preset = Some("card".into());
        item.border_width = Some(3.0);
        item.padding = Some([1, 2, 3, 4]);
        let s = resolve_item_style(&item);
        // 字段级覆盖
        assert_eq!(s.border_width, 3.0);
        assert_eq!(s.padding, [1, 2, 3, 4]);
        // preset 仍然提供的部分未被覆盖
        assert_eq!(s.radius, DEFAULT_PRESET_RADIUS);
    }

    #[test]
    fn emphasis_string_normalizes_case() {
        let mut item = make_bool_item();
        item.emphasis = Some("STRONG".into());
        assert_eq!(item.emphasis_kind(), Emphasis::Strong);
        item.emphasis = Some("WeAk".into());
        assert_eq!(item.emphasis_kind(), Emphasis::Weak);
        item.emphasis = Some("garbage".into());
        assert_eq!(item.emphasis_kind(), Emphasis::Normal);
    }

    #[test]
    fn emphasis_size_scale_matches_spec() {
        let mut item = make_bool_item();
        assert!((item.emphasis_size_scale() - 1.0).abs() < 1e-6);
        item.emphasis = Some("strong".into());
        assert!((item.emphasis_size_scale() - 1.10).abs() < 1e-6);
        item.emphasis = Some("weak".into());
        assert!((item.emphasis_size_scale() - 0.92).abs() < 1e-6);
    }

    #[test]
    fn align_kind_normalizes_garbage_to_left() {
        let mut item = make_bool_item();
        item.align = Some("GARBAGE".into());
        assert_eq!(item.align_kind(), AlignKind::Left);
        item.align = Some("right".into());
        assert_eq!(item.align_kind(), AlignKind::Right);
    }

    #[test]
    fn width_strategy_defaults_to_fill() {
        let mut item = make_bool_item();
        assert_eq!(item.width_strategy(), WidthStrategy::Fill);
        item.width = Some("auto".into());
        assert_eq!(item.width_strategy(), WidthStrategy::Auto);
    }

    #[test]
    fn tooltip_text_default_uses_key() {
        let item = make_bool_item();
        assert_eq!(item.tooltip_text().as_deref(), Some("key: k"));
    }

    #[test]
    fn tooltip_empty_string_disables_hover() {
        let mut item = make_bool_item();
        item.tooltip = Some(String::new());
        assert_eq!(item.tooltip_text(), None);
        item.tooltip = Some("custom hint".into());
        assert_eq!(item.tooltip_text().as_deref(), Some("custom hint"));
    }

    #[test]
    fn border_width_zero_or_negative_means_no_border() {
        let mut item = make_bool_item();
        item.border_width = Some(0.0);
        assert_eq!(item.border_width_value(), 0.0);
        item.border_width = Some(-3.0);
        assert_eq!(item.border_width_value(), 0.0);
        item.border_width = Some(2.5);
        assert_eq!(item.border_width_value(), 2.5);
    }

    #[test]
    fn accent_color_uses_default_width_when_omitted() {
        let mut item = make_bool_item();
        item.accent = Some("#FF0000".into());
        assert_eq!(item.accent_width(), DEFAULT_ACCENT_WIDTH);
        item.accent_width = Some(8.0);
        assert_eq!(item.accent_width(), 8.0);
    }

    #[test]
    fn background_color_parses_hex_and_named() {
        let mut item = make_bool_item();
        item.background = Some("#00FF00".into());
        assert_eq!(
            item.background_color(),
            Some(egui::Color32::from_rgb(0, 255, 0))
        );
        item.background = Some("red".into());
        // red named color = from_rgb(220, 80, 80) per parse_color
        let c = item.background_color().expect("named red should parse");
        assert_eq!(c, egui::Color32::from_rgb(220, 80, 80));
    }

    #[test]
    fn hidden_flag_serdes_correctly() {
        let item = make_bool_item();
        let serialized = serde_json::to_string(&item).unwrap();
        // 显式 hidden=false 应在 serde 中保留(因为 #[serde(default)] 但字段总有值)
        let round: ConfigItem = serde_json::from_str(&serialized).unwrap();
        assert!(!round.hidden);
        assert!(!round.disabled);
    }

    #[test]
    fn chain_methods_produce_expected_struct() {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(false))
            .with_emphasis("strong")
            .with_accent("red")
            .with_background("#F0F0F0")
            .with_border_color("#333333")
            .with_border_width(2.0)
            .with_radius(6.0)
            .with_padding([4, 4, 4, 4])
            .with_margin([2, 2])
            .with_align("right")
            .with_width("auto")
            .with_preset("card")
            .with_tooltip("hi")
            .with_disabled(true)
            .with_hidden(true)
            .with_group("g");
        assert_eq!(item.emphasis.as_deref(), Some("strong"));
        assert_eq!(item.accent.as_deref(), Some("red"));
        assert_eq!(item.background.as_deref(), Some("#F0F0F0"));
        assert_eq!(item.border_color.as_deref(), Some("#333333"));
        assert_eq!(item.border_width, Some(2.0));
        assert_eq!(item.radius, Some(6.0));
        assert_eq!(item.padding, Some([4, 4, 4, 4]));
        assert_eq!(item.margin, Some([2, 2]));
        assert_eq!(item.align.as_deref(), Some("right"));
        assert_eq!(item.width.as_deref(), Some("auto"));
        assert_eq!(item.preset.as_deref(), Some("card"));
        assert_eq!(item.tooltip.as_deref(), Some("hi"));
        assert!(item.disabled);
        assert!(item.hidden);
        assert_eq!(item.group.as_deref(), Some("g"));
    }

    #[test]
    fn config_group_with_items_serdes_correctly() {
        let group = ConfigGroup::new(
            "network",
            "网络设置",
            vec![ConfigItem::new(
                "host",
                "Host",
                ConfigType::String,
                json!("localhost"),
            )],
        );
        let json = serde_json::to_string(&group).unwrap();
        let back: ConfigGroup = serde_json::from_str(&json).unwrap();
        assert_eq!(back.key, "network");
        assert_eq!(back.label, "网络设置");
        assert_eq!(back.items.len(), 1);
        assert_eq!(back.items[0].key, "host");
        assert!(back.default_open);
        assert!(back.collapsible);
    }

    #[test]
    fn config_schema_with_groups_roundtrips() {
        let json = r##"{
            "title": "demo",
            "configs": [
                {"key":"a","label":"A","type":"boolean","default":false}
            ],
            "groups": [
                {
                    "key":"sec",
                    "label":"Section",
                    "default_open":false,
                    "collapsible":true,
                    "items":[
                        {"key":"b","label":"B","type":"boolean","default":true,"accent":"red"}
                    ],
                    "background":"#FAFAFA",
                    "border_color":"#888888",
                    "border_width":1.0,
                    "radius":4.0,
                    "padding":[8,8,8,8],
                    "margin":[4,4],
                    "preset":"card"
                }
            ]
        }"##;
        let s: ConfigSchema = serde_json::from_str(json).unwrap();
        assert_eq!(s.configs.len(), 1);
        let groups = s.groups.as_ref().unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].key, "sec");
        assert_eq!(groups[0].items.len(), 1);
        assert_eq!(groups[0].items[0].accent.as_deref(), Some("red"));
        assert!(!groups[0].default_open);
        assert!(groups[0].collapsible);
        // group 容器样式正确反序列化
        assert_eq!(groups[0].background.as_deref(), Some("#FAFAFA"));
        assert_eq!(groups[0].border_width, Some(1.0));
        assert_eq!(groups[0].radius, Some(4.0));
        assert_eq!(groups[0].padding, Some([8, 8, 8, 8]));
        assert_eq!(groups[0].margin, Some([4, 4]));
        assert_eq!(groups[0].preset.as_deref(), Some("card"));
    }

    #[test]
    fn parse_schema_with_warnings_drops_invalid_group_items_but_keeps_group() {
        let raw = r#"{
            "groups": [
                {
                    "key": "g",
                    "label": "G",
                    "items": [
                        {"key":"","label":"x","type":"boolean","default":false},
                        {"key":"y","label":"Y","type":"boolean","default":true}
                    ]
                }
            ]
        }"#;
        let (schema, _warn) = parse_schema_with_warnings(raw, None);
        let groups = schema.groups.expect("groups should parse");
        assert_eq!(groups.len(), 1);
        // empty key 项被丢弃,合法项保留
        assert_eq!(groups[0].items.len(), 1);
        assert_eq!(groups[0].items[0].key, "y");
    }

    #[test]
    fn config_schema_without_groups_key_defaults_to_none() {
        let raw = r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":false}]}"#;
        let s: ConfigSchema = serde_json::from_str(raw).unwrap();
        assert!(s.groups.is_none());
    }

    #[test]
    fn item_with_group_field_only_serdes_correctly() {
        let item = ConfigItem::new("a", "A", ConfigType::Boolean, json!(true)).with_group("sec");
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("\"group\":\"sec\""));
        let back: ConfigItem = serde_json::from_str(&json).unwrap();
        assert_eq!(back.group.as_deref(), Some("sec"));
    }
}

#[cfg(test)]
mod style_extension_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn divider_kind_accepts_bool_true() {
        let json = r##"{"key":"k","label":"K","type":"boolean","default":false,"divider":true}"##;
        let item: ConfigItem = serde_json::from_str(json).unwrap();
        assert_eq!(item.divider_kind(), Some(DividerKind::Above));
    }

    #[test]
    fn divider_kind_accepts_string_above() {
        let json =
            r##"{"key":"k","label":"K","type":"boolean","default":false,"divider":"above"}"##;
        let item: ConfigItem = serde_json::from_str(json).unwrap();
        assert_eq!(item.divider_kind(), Some(DividerKind::Above));
    }

    #[test]
    fn divider_kind_accepts_string_below() {
        let json =
            r##"{"key":"k","label":"K","type":"boolean","default":false,"divider":"below"}"##;
        let item: ConfigItem = serde_json::from_str(json).unwrap();
        assert_eq!(item.divider_kind(), Some(DividerKind::Below));
    }

    #[test]
    fn divider_kind_none_when_omitted() {
        let json = r##"{"key":"k","label":"K","type":"boolean","default":false}"##;
        let item: ConfigItem = serde_json::from_str(json).unwrap();
        assert_eq!(item.divider_kind(), None);
    }

    #[test]
    fn divider_kind_serializes_to_string() {
        let json_above = serde_json::to_string(&DividerKind::Above).unwrap();
        let json_below = serde_json::to_string(&DividerKind::Below).unwrap();
        assert_eq!(json_above, "\"above\"");
        assert_eq!(json_below, "\"below\"");
    }

    #[test]
    fn preset_ghost_pill_outlined_resolve_correctly() {
        let ghost =
            ConfigItem::new("g", "G", ConfigType::Boolean, json!(true)).with_preset("ghost");
        assert_eq!(ghost.preset_kind(), PresetKind::Ghost);
        let pill = ConfigItem::new("p", "P", ConfigType::Boolean, json!(true)).with_preset("pill");
        assert_eq!(pill.preset_kind(), PresetKind::Pill);
        let outlined =
            ConfigItem::new("o", "O", ConfigType::Boolean, json!(true)).with_preset("outlined");
        assert_eq!(outlined.preset_kind(), PresetKind::Outlined);
    }

    #[test]
    fn preset_pill_has_large_radius() {
        let item = ConfigItem::new("p", "P", ConfigType::Boolean, json!(true)).with_preset("pill");
        let s = resolve_item_style(&item);
        assert!(
            s.radius >= 10.0,
            "pill radius should be large, got {}",
            s.radius
        );
    }

    #[test]
    fn preset_outlined_has_thicker_border() {
        let item =
            ConfigItem::new("o", "O", ConfigType::Boolean, json!(true)).with_preset("outlined");
        let s = resolve_item_style(&item);
        assert!(
            s.border_width >= 2.0,
            "outlined border should be thick, got {}",
            s.border_width
        );
    }

    #[test]
    fn description_field_serializes_correctly() {
        let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(true));
        item.description = Some("这是一个说明".into());
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("\"description\":\"这是一个说明\""));
        let back: ConfigItem = serde_json::from_str(&json).unwrap();
        assert_eq!(back.description.as_deref(), Some("这是一个说明"));
    }

    #[test]
    fn preset_string_roundtrip_through_known_values() {
        for (s, expected) in [
            ("card", PresetKind::Card),
            ("flat", PresetKind::Flat),
            ("underlined", PresetKind::Underlined),
            ("bordered", PresetKind::Bordered),
            ("minimal", PresetKind::Minimal),
            ("ghost", PresetKind::Ghost),
            ("pill", PresetKind::Pill),
            ("outlined", PresetKind::Outlined),
        ] {
            let item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(true)).with_preset(s);
            assert_eq!(item.preset_kind(), expected, "preset={}", s);
            assert_eq!(expected.as_str(), s, "preset as_str mismatch");
        }
    }

    #[test]
    fn accent_position_default_is_left() {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
        assert_eq!(item.accent_position_kind(), AccentPosition::Left);
    }

    #[test]
    fn accent_position_roundtrips_via_serde() {
        let json = r#"{"key":"k","label":"K","type":"boolean","default":false,"accent":"red","accent_position":"right"}"#;
        let item: ConfigItem = serde_json::from_str(json).unwrap();
        assert_eq!(item.accent_position_kind(), AccentPosition::Right);
        let serialized = serde_json::to_string(&item).unwrap();
        assert!(
            serialized.contains("\"accent_position\":\"right\""),
            "serialized: {serialized}"
        );
    }

    #[test]
    fn accent_position_lowercase_normalization() {
        let json =
            r#"{"key":"k","label":"K","type":"boolean","default":false,"accent_position":"TOP"}"#;
        let item: ConfigItem = serde_json::from_str(json).unwrap();
        assert_eq!(item.accent_position_kind(), AccentPosition::Top);
    }

    #[test]
    fn accent_position_unknown_string_fails_serde() {
        let json = r#"{"key":"k","label":"K","type":"boolean","default":false,"accent_position":"diagonal"}"#;
        let res: Result<ConfigItem, _> = serde_json::from_str(json);
        assert!(res.is_err(), "非法 accent_position 必须触发 serde 错误");
    }

    #[test]
    fn accent_position_with_accent_method() {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
            .with_accent("#FF0000")
            .with_accent_position(AccentPosition::Bottom)
            .with_accent_width(6.0);
        assert_eq!(item.accent_position_kind(), AccentPosition::Bottom);
        assert_eq!(item.accent_width(), 6.0);
    }

    #[test]
    fn hover_background_default_is_none() {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
        assert!(item.hover_background_color().is_none());
        assert!(item.hover_border_color_value().is_none());
    }

    #[test]
    fn hover_background_roundtrips_via_serde() {
        let json = r##"{"key":"k","label":"K","type":"boolean","default":false,"hover_background":"#FFE0E0","hover_border_color":"red"}"##;
        let item: ConfigItem = serde_json::from_str(json).unwrap();
        assert!(item.hover_background_color().is_some());
        assert!(item.hover_border_color_value().is_some());
    }

    #[test]
    fn hover_background_with_methods() {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
            .with_hover_background("#FFE0E0")
            .with_hover_border_color("blue");
        assert!(item.hover_background_color().is_some());
        assert!(item.hover_border_color_value().is_some());
    }
}

#[cfg(test)]
mod validation_extension_tests {
    use super::*;
    use serde_json::json;

    fn make_int_item(default: serde_json::Value) -> ConfigItem {
        ConfigItem::new("k", "K", ConfigType::Integer, default)
    }

    #[test]
    fn validate_item_accepts_min_max_step() {
        let item = make_int_item(json!(10))
            .with_min(0.0)
            .with_max(100.0)
            .with_step(5.0);
        assert!(validate_item(&item).is_ok());
    }

    #[test]
    fn validate_item_rejects_min_greater_than_max() {
        let item = make_int_item(json!(10)).with_min(100.0).with_max(0.0);
        assert!(matches!(
            validate_item(&item),
            Err(ValidationError::InvalidRange { .. })
        ));
    }

    #[test]
    fn validate_item_rejects_zero_or_negative_step() {
        let item = make_int_item(json!(10)).with_step(0.0);
        assert!(matches!(
            validate_item(&item),
            Err(ValidationError::InvalidStep { .. })
        ));
        let item = make_int_item(json!(10)).with_step(-1.0);
        assert!(matches!(
            validate_item(&item),
            Err(ValidationError::InvalidStep { .. })
        ));
    }

    #[test]
    fn validate_item_min_max_ignored_for_non_numeric_types() {
        // min/max 在 string / boolean 类型上不报错(无效字段值,不阻断启动)
        let mut item = ConfigItem::new("k", "K", ConfigType::String, json!(""));
        item.min = Some(0.0);
        item.max = Some(100.0);
        // min > max 但不是 numeric,合法(被忽略)
        item.min = Some(100.0);
        item.max = Some(0.0);
        assert!(validate_item(&item).is_ok());
    }

    #[test]
    fn validate_item_rejects_empty_pattern() {
        let mut item = ConfigItem::new("k", "K", ConfigType::String, json!(""));
        item.pattern = Some("   ".into());
        assert!(matches!(
            validate_item(&item),
            Err(ValidationError::InvalidPattern { .. })
        ));
    }

    #[test]
    fn validate_item_accepts_non_empty_pattern() {
        let mut item = ConfigItem::new("k", "K", ConfigType::String, json!(""));
        item.pattern = Some(r"^[a-z]+$".into());
        assert!(validate_item(&item).is_ok());
    }

    #[test]
    fn clamped_default_returns_corrected_when_below_min() {
        let item = make_int_item(json!(5)).with_min(10.0);
        assert_eq!(item.clamped_default(), Some(10.0));
    }

    #[test]
    fn clamped_default_returns_corrected_when_above_max() {
        let item = make_int_item(json!(200)).with_max(100.0);
        assert_eq!(item.clamped_default(), Some(100.0));
    }

    #[test]
    fn clamped_default_returns_none_when_within_range() {
        let item = make_int_item(json!(50)).with_min(0.0).with_max(100.0);
        assert_eq!(item.clamped_default(), None);
    }

    #[test]
    fn clamped_default_returns_none_for_non_numeric_type() {
        let mut item = ConfigItem::new("k", "K", ConfigType::String, json!("x"));
        item.min = Some(0.0);
        item.max = Some(100.0);
        assert_eq!(item.clamped_default(), None);
    }

    #[test]
    fn range_step_filters_zero_or_negative() {
        let mut item = make_int_item(json!(0));
        item.step = Some(0.0);
        assert_eq!(item.range_step(), None);
        item.step = Some(-1.0);
        assert_eq!(item.range_step(), None);
        item.step = Some(2.0);
        assert_eq!(item.range_step(), Some(2.0));
    }

    #[test]
    fn full_hint_concatenates_description_and_pattern() {
        let mut item = ConfigItem::new("k", "K", ConfigType::String, json!(""));
        item.description = Some("邮箱地址".into());
        item.pattern = Some(r"^.+@.+$".into());
        assert_eq!(item.full_hint().as_deref(), Some("邮箱地址\n格式: ^.+@.+$"));
    }

    #[test]
    fn full_hint_returns_only_pattern_when_no_description() {
        let mut item = ConfigItem::new("k", "K", ConfigType::String, json!(""));
        item.pattern = Some(r"^\d+$".into());
        assert_eq!(item.full_hint().as_deref(), Some("格式: ^\\d+$"));
    }

    #[test]
    fn full_hint_returns_none_when_both_empty_or_missing() {
        let item = ConfigItem::new("k", "K", ConfigType::String, json!(""));
        assert_eq!(item.full_hint(), None);
        let mut item2 = item.clone();
        item2.description = Some("   ".into());
        assert_eq!(item2.full_hint(), None);
    }

    #[test]
    fn parse_schema_with_warnings_clamps_default_to_range() {
        // 顶层 configs 中 default=200,但 max=100 → 加载后 default 应被 clamp 到 100
        let raw =
            r##"{"configs":[{"key":"k","label":"K","type":"integer","default":200,"max":100}]}"##;
        let (schema, _warn) = parse_schema_with_warnings(raw, None);
        assert_eq!(schema.configs.len(), 1);
        assert_eq!(schema.configs[0].default, serde_json::json!(100));
    }

    #[test]
    fn parse_schema_with_warnings_keeps_default_when_within_range() {
        let raw = r##"{"configs":[{"key":"k","label":"K","type":"integer","default":50,"min":0,"max":100}]}"##;
        let (schema, _) = parse_schema_with_warnings(raw, None);
        assert_eq!(schema.configs[0].default, serde_json::json!(50));
    }
}

#[cfg(test)]
mod choices_style_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn choices_style_kind_defaults_to_dropdown() {
        let item = ConfigItem::new("k", "K", ConfigType::StringEnum, json!("x"));
        assert_eq!(item.choices_style_kind(), ChoicesStyle::Dropdown);
    }

    #[test]
    fn choices_style_kind_recognizes_radio() {
        let item = ConfigItem::new("k", "K", ConfigType::StringEnum, json!("x"))
            .with_choices_style("radio");
        assert_eq!(item.choices_style_kind(), ChoicesStyle::Radio);
    }

    #[test]
    fn choices_style_kind_recognizes_segmented() {
        let item = ConfigItem::new("k", "K", ConfigType::StringEnum, json!("x"))
            .with_choices_style("segmented");
        assert_eq!(item.choices_style_kind(), ChoicesStyle::Segmented);
    }

    #[test]
    fn choices_style_kind_case_insensitive() {
        let item = ConfigItem::new("k", "K", ConfigType::StringEnum, json!("x"))
            .with_choices_style("RADIO");
        assert_eq!(item.choices_style_kind(), ChoicesStyle::Radio);
    }

    #[test]
    fn choices_style_kind_unknown_falls_back_to_dropdown() {
        let item = ConfigItem::new("k", "K", ConfigType::StringEnum, json!("x"))
            .with_choices_style("garbage");
        assert_eq!(item.choices_style_kind(), ChoicesStyle::Dropdown);
    }

    #[test]
    fn multiline_label_default_false() {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(true));
        assert!(!item.multiline_label);
    }

    #[test]
    fn multiline_label_serdes_correctly() {
        let item =
            ConfigItem::new("k", "K", ConfigType::Boolean, json!(true)).with_multiline_label(true);
        let serialized = serde_json::to_string(&item).unwrap();
        assert!(serialized.contains("\"multiline_label\":true"));
        let back: ConfigItem = serde_json::from_str(&serialized).unwrap();
        assert!(back.multiline_label);
    }
}

#[cfg(test)]
mod option_values_tests {
    //! `option_values` 字段的三个 helper 方法的纯逻辑测试.
    //! 校验由 [`validate_string_enum`] 单独覆盖.

    use super::*;
    use serde_json::json;

    fn item_with_mapping() -> ConfigItem {
        let mut m = BTreeMap::new();
        m.insert("灰色".to_string(), json!(1));
        m.insert("蓝色".to_string(), json!(4));
        m.insert("绿色".to_string(), json!(3));
        ConfigItem::new(
            "part_number.color",
            "料号颜色",
            ConfigType::StringEnum,
            json!("灰色"),
        )
        .with_options(vec!["灰色".into(), "蓝色".into(), "绿色".into()])
        .with_option_values(m)
    }

    #[test]
    fn option_values_map_exposes_inner_btreemap() {
        let item = item_with_mapping();
        let map = item.option_values_map().expect("应存在");
        assert_eq!(map.get("蓝色"), Some(&json!(4)));
        assert_eq!(map.len(), 3);
    }

    #[test]
    fn option_values_map_returns_none_when_unset() {
        let item = ConfigItem::new("k", "K", ConfigType::StringEnum, json!("a"))
            .with_options(vec!["a".into(), "b".into()]);
        assert!(item.option_values_map().is_none());
    }

    #[test]
    fn resolve_value_for_label_returns_mapped_scalar() {
        let item = item_with_mapping();
        assert_eq!(item.resolve_value_for_label("灰色"), json!(1));
        assert_eq!(item.resolve_value_for_label("蓝色"), json!(4));
        assert_eq!(item.resolve_value_for_label("绿色"), json!(3));
    }

    #[test]
    fn resolve_value_for_label_falls_back_to_string_when_mapping_unset() {
        let item = ConfigItem::new("k", "K", ConfigType::StringEnum, json!("a"))
            .with_options(vec!["a".into(), "b".into()]);
        assert_eq!(item.resolve_value_for_label("a"), json!("a"));
        assert_eq!(item.resolve_value_for_label("b"), json!("b"));
    }

    #[test]
    fn resolve_value_for_label_falls_back_to_string_for_missing_label() {
        // 校验已保证 keys == options,理论上不会出现;但 helper 仍需安全 fallback
        // (防止 schema 被外部代码绕过校验直接构造).
        let item = item_with_mapping();
        assert_eq!(item.resolve_value_for_label("未定义"), json!("未定义"));
    }

    #[test]
    fn resolve_label_for_value_round_trips() {
        let item = item_with_mapping();
        assert_eq!(item.resolve_label_for_value(&json!(1)), Some("灰色".into()));
        assert_eq!(item.resolve_label_for_value(&json!(4)), Some("蓝色".into()));
        assert_eq!(item.resolve_label_for_value(&json!(3)), Some("绿色".into()));
    }

    #[test]
    fn resolve_label_for_value_returns_none_when_no_mapping() {
        let item = ConfigItem::new("k", "K", ConfigType::StringEnum, json!("a"))
            .with_options(vec!["a".into()]);
        assert!(item.resolve_label_for_value(&json!("a")).is_none());
    }

    #[test]
    fn resolve_label_for_value_returns_none_for_unmapped_scalar() {
        // 不会因为 stored value 是数字就凑数匹配——必须严格相等.
        let item = item_with_mapping();
        assert_eq!(item.resolve_label_for_value(&json!(99)), None);
        assert_eq!(item.resolve_label_for_value(&json!("蓝色")), None); // 字符串与整数不同类型
    }

    #[test]
    fn effective_default_value_runs_label_through_mapping() {
        let item = item_with_mapping();
        assert_eq!(item.effective_default_value(), json!(1));
    }

    #[test]
    fn effective_default_value_passthrough_without_mapping() {
        let item = ConfigItem::new("k", "K", ConfigType::StringEnum, json!("info"))
            .with_options(vec!["info".into()]);
        assert_eq!(item.effective_default_value(), json!("info"));
    }

    #[test]
    fn effective_default_value_handles_non_string_default() {
        // 类型守卫:非 string default(如 Number 0.0)不应走映射路径(否则 as_str()=None → fallback)
        let item = ConfigItem::new("n", "N", ConfigType::Number, json!(0.0));
        assert_eq!(item.effective_default_value(), json!(0.0));
    }
}

#[cfg(test)]
mod resolved_view_tests {
    //! `ItemResolvedView` 的预解析结果与 `ConfigItem` 的实时 `*_kind()` / `parse_color`
    //! 必须**完全等价**,否则 `render_item(..., Some(view))` 会画出与回退路径
    //! 不同的 UI.这里确保两端语义对齐.

    #[allow(unused_imports)]
    use super::*;
    use serde_json::json;

    #[test]
    fn for_item_matches_individual_kind_calls_for_default_item() {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(false));
        let v = ItemResolvedView::for_item(&item);
        assert_eq!(v.emphasis, item.emphasis_kind());
        assert_eq!(v.align, item.align_kind());
        assert_eq!(v.width_strategy, item.width_strategy());
        assert_eq!(v.accent_position, item.accent_position_kind());
        assert_eq!(v.preset, item.preset_kind());
        assert_eq!(v.actions_align, item.actions_align_kind());
        assert_eq!(v.choices_style, item.choices_style_kind());
        assert_eq!(v.number_widget, item.number_widget_kind());
        assert_eq!(v.format, item.format_kind());
        assert_eq!(v.divider_style, item.divider_style_kind());
        assert_eq!(v.accent_color, item.accent_color());
        assert_eq!(v.background_color, item.background_color());
        assert_eq!(v.border_color, item.border_color_value());
        assert_eq!(v.hover_background_color, item.hover_background_color());
        assert_eq!(v.hover_border_color, item.hover_border_color_value());
        assert_eq!(v.divider_color, item.divider_color_value());
        assert_eq!(v.emphasis_scale, item.emphasis_size_scale());
        assert_eq!(v.label_font_size, item.label_font_size());
        assert_eq!(v.accent_width, item.accent_width());
        assert_eq!(v.range_min, item.range_min());
        assert_eq!(v.range_max, item.range_max());
        assert_eq!(v.range_step, item.range_step());
        assert_eq!(v.style, resolve_item_style(&item));
    }

    #[test]
    fn for_item_parses_all_string_fields() {
        let raw = r##"{
            "configs": [{
            "key": "k",
            "label": "L",
            "type": "integer",
            "default": 5,
            "emphasis": "strong",
            "accent": "#FF0000",
            "accent_width": 6.0,
            "accent_position": "right",
            "background": "#112233",
            "hover_background": "#222222",
            "hover_border_color": "#333333",
            "border_color": "#444444",
            "border_width": 2.0,
            "radius": 3.0,
            "padding": [1, 2, 3, 4],
            "margin": [5, 6],
            "align": "center",
            "width": "auto",
            "preset": "card",
            "min": 1.0,
            "max": 10.0,
            "step": 0.5,
            "format": "bytes",
            "number_widget": "slider",
            "placeholder": "hint",
            "pattern": "d+",
            "choices_style": "radio",
            "multiline_label": true,
            "description": "desc",
            "prefix": "[!]",
            "suffix": "(R)",
            "divider": "above",
            "description_color": "#555555",
            "description_size": 10.0,
            "prefix_color": "#666666",
            "prefix_size": 11.0,
            "suffix_color": "#777777",
            "suffix_size": 12.0,
            "divider_style": "dashed",
            "divider_width": 2.0,
            "divider_color": "#888888",
            "actions_align": "left"
        }]}"##;
        let schema = parse_schema(raw);
        let item = schema
            .all_items()
            .into_iter()
            .next()
            .expect("test schema 必须有 1 个 item");
        let v = ItemResolvedView::for_item(item);
        assert_eq!(v.emphasis, Emphasis::Strong);
        assert_eq!(v.align, AlignKind::Center);
        assert_eq!(v.width_strategy, WidthStrategy::Auto);
        assert_eq!(v.accent_position, AccentPosition::Right);
        assert_eq!(v.preset, PresetKind::Card);
        assert_eq!(v.actions_align, ActionAlignKind::Left);
        assert_eq!(v.choices_style, ChoicesStyle::Radio);
        assert_eq!(v.number_widget, NumberWidget::Slider);
        assert_eq!(v.format, NumberFormat::Bytes);
        assert_eq!(v.divider_style, DividerStyleKind::Dashed);
        assert_eq!(v.accent_color, parse_color("#FF0000"));
        assert_eq!(v.background_color, parse_color("#112233"));
        assert_eq!(v.border_color, parse_color("#444444"));
        assert_eq!(v.hover_background_color, parse_color("#222222"));
        assert_eq!(v.hover_border_color, parse_color("#333333"));
        assert_eq!(v.divider_color, parse_color("#888888"));
        assert!((v.emphasis_scale - 1.10).abs() < 1e-6);
        assert!((v.accent_width - 6.0).abs() < 1e-6);
        assert_eq!(v.range_min, Some(1.0));
        assert_eq!(v.range_max, Some(10.0));
        assert_eq!(v.range_step, Some(0.5));
    }

    #[test]
    fn for_group_returns_default_view_for_group_specific_fields() {
        let g = ConfigGroup::new("server", "服务器", vec![]);
        let v = ItemResolvedView::for_group(&g);
        assert_eq!(v.accent_color, None);
        assert_eq!(v.preset, PresetKind::None);
        assert_eq!(v.style, resolve_group_style(&g));
        assert_eq!(v.emphasis, Emphasis::default());
        assert_eq!(v.choices_style, ChoicesStyle::default());
        assert_eq!(v.number_widget, NumberWidget::default());
    }

    #[test]
    fn view_is_copy_and_zero_sized_after_resolution() {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(true));
        let v = ItemResolvedView::for_item(&item);
        let _copy: ItemResolvedView = v;
    }

    #[test]
    fn for_item_in_schema_with_lg_uses_12px_padding() {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(true));
        let v = ItemResolvedView::for_item_in_schema(
            &item,
            SpacingScale::Lg,
            0,
            crate::schema::EasingKind::default(),
        );
        assert_eq!(v.spacing_scale, SpacingScale::Lg);
        assert_eq!(v.style.padding, [12, 12, 12, 12]);
        assert_eq!(v.style.margin, [12, 12]);
    }

    #[test]
    fn for_item_in_schema_does_not_override_explicit_padding() {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(true))
            .with_padding([20, 20, 20, 20]);
        let v = ItemResolvedView::for_item_in_schema(
            &item,
            SpacingScale::Lg,
            0,
            crate::schema::EasingKind::default(),
        );
        assert_eq!(v.style.padding, [20, 20, 20, 20]);
    }

    #[test]
    fn for_item_default_still_keeps_zero_padding_for_backward_compat() {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(true));
        let v = ItemResolvedView::for_item(&item);
        assert_eq!(v.style.padding, [0, 0, 0, 0]);
        assert_eq!(v.style.margin, [0, 0]);
    }

    #[test]
    fn illegal_strings_silently_fall_back_to_defaults() {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(false))
            .with_emphasis("garbage")
            .with_align("not-a-thing")
            .with_width("invalid")
            .with_choices_style("???")
            .with_actions_align("???");
        let v = ItemResolvedView::for_item(&item);
        assert_eq!(v.emphasis, Emphasis::Normal);
        assert_eq!(v.align, AlignKind::Left);
        assert_eq!(v.width_strategy, WidthStrategy::Fill);
        assert_eq!(v.choices_style, ChoicesStyle::Dropdown);
        assert_eq!(v.actions_align, ActionAlignKind::Right);
    }

    #[test]
    fn compute_views_caches_one_entry_per_distinct_key() {
        // 确保 compute_item_views 覆盖 all_items(顶层 + group 内 + orphan),不丢不重.
        let mut g = ConfigGroup::new(
            "server",
            "服务器",
            vec![ConfigItem::new(
                "server.host",
                "Host",
                ConfigType::String,
                json!("127.0.0.1"),
            )],
        );
        g.items.push(ConfigItem::new(
            "server.port",
            "Port",
            ConfigType::Integer,
            json!(8080),
        ));
        let schema = ConfigSchema {
            title: None,
            window: None,
            output: None,
            theme: None,
            ui: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion: None,
            configs: vec![],
            groups: Some(vec![g]),
            section_order: None,
            font: None,
        };
        let views = super::super::app::compute_item_views(&schema);
        assert_eq!(views.len(), 2);
        assert!(views.contains_key("server.host"));
        assert!(views.contains_key("server.port"));
        let group_views = super::super::app::compute_group_views(&schema);
        assert_eq!(group_views.len(), 1);
        assert!(group_views.contains_key("server"));
    }
}

#[cfg(test)]
mod spacing_scale_tests {
    use super::*;

    fn schema_with_spacing(value: Option<&str>) -> ConfigSchema {
        ConfigSchema {
            title: None,
            window: None,
            output: None,
            theme: None,
            font: None,
            ui: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: value.map(str::to_string),
            motion: None,
            configs: vec![],
            groups: None,
            section_order: None,
        }
    }

    #[test]
    fn parses_all_five_values() {
        for (raw, expected) in [
            ("xs", SpacingScale::Xs),
            ("sm", SpacingScale::Sm),
            ("md", SpacingScale::Md),
            ("lg", SpacingScale::Lg),
            ("xl", SpacingScale::Xl),
        ] {
            let s = schema_with_spacing(Some(raw));
            assert_eq!(s.spacing_scale_kind(), expected, "raw={raw}");
        }
    }

    #[test]
    fn case_insensitive() {
        for raw in ["XS", "Lg", "XL", "Md", "sM"] {
            let s = schema_with_spacing(Some(raw));
            assert!(
                s.spacing_scale_kind() != SpacingScale::default() || raw.eq_ignore_ascii_case("md")
            );
        }
    }

    #[test]
    fn defaults_to_md_on_missing() {
        let s = schema_with_spacing(None);
        assert_eq!(s.spacing_scale_kind(), SpacingScale::Md);
    }

    #[test]
    fn defaults_to_md_on_illegal() {
        for raw in ["", "huge", "  ", "xxl"] {
            let s = schema_with_spacing(Some(raw));
            assert_eq!(s.spacing_scale_kind(), SpacingScale::Md, "raw={raw:?}");
        }
    }

    #[test]
    fn trims_whitespace() {
        let s = schema_with_spacing(Some("  lg  "));
        assert_eq!(s.spacing_scale_kind(), SpacingScale::Lg);
    }

    #[test]
    fn as_px_returns_correct_pixel_for_each_variant() {
        assert_eq!(SpacingScale::Xs.as_px(), 2);
        assert_eq!(SpacingScale::Sm.as_px(), 4);
        assert_eq!(SpacingScale::Md.as_px(), 8);
        assert_eq!(SpacingScale::Lg.as_px(), 12);
        assert_eq!(SpacingScale::Xl.as_px(), 16);
    }

    #[test]
    fn full_schema_roundtrip_via_toml() {
        let original = schema_with_spacing(Some("lg"));
        let serialized = toml::to_string(&original).expect("serialize");
        assert!(serialized.contains("spacing_scale = \"lg\""));
        let parsed: ConfigSchema = toml::from_str(&serialized).expect("deserialize");
        assert_eq!(parsed.spacing_scale_kind(), SpacingScale::Lg);
    }

    #[test]
    fn compute_item_views_propagates_spacing_to_views() {
        let mut schema = schema_with_spacing(Some("xl"));
        schema.configs = vec![ConfigItem::new(
            "k",
            "K",
            ConfigType::Boolean,
            serde_json::json!(false),
        )];
        let views = super::super::app::compute_item_views(&schema);
        let v = views.get("k").expect("view");
        assert_eq!(v.spacing_scale, SpacingScale::Xl);
        assert_eq!(v.style.padding, [16, 16, 16, 16]);
        assert_eq!(v.style.margin, [16, 16]);
    }

    #[test]
    fn compute_item_views_with_default_spacing_keeps_zero_padding() {
        let mut schema = schema_with_spacing(None);
        schema.configs = vec![ConfigItem::new(
            "k",
            "K",
            ConfigType::Boolean,
            serde_json::json!(false),
        )];
        let views = super::super::app::compute_item_views(&schema);
        let v = views.get("k").expect("view");
        // 未设 spacing_scale 字段,保持 [0,0,0,0] 历史行为.
        assert_eq!(v.style.padding, [0, 0, 0, 0]);
    }
}

#[cfg(test)]
mod motion_tests {
    use super::*;

    fn schema_with_motion(motion: Option<MotionConfig>) -> ConfigSchema {
        ConfigSchema {
            title: None,
            window: None,
            output: None,
            theme: None,
            font: None,
            ui: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion,
            configs: vec![],
            groups: None,
            section_order: None,
        }
    }

    #[test]
    fn motion_default_is_all_none_and_zero_ms() {
        let m = MotionConfig::default();
        assert_eq!(m.hover_ms_value(), 0);
        assert_eq!(m.focus_ms_value(), 0);
        assert!(!m.has_hover_animation());
        assert_eq!(m.easing_kind(), EasingKind::Linear);
    }

    #[test]
    fn parses_full_motion_config_from_toml() {
        #[derive(Deserialize)]
        struct Wrapper {
            motion: MotionConfig,
        }
        let raw = r##"motion = { hover_ms = 150, focus_ms = 80, transition_ms = 200, easing = "ease_out" }"##;
        let parsed: Wrapper = toml::from_str(raw).expect("parse");
        let m = parsed.motion;
        assert_eq!(m.hover_ms, Some(150));
        assert_eq!(m.focus_ms, Some(80));
        assert_eq!(m.transition_ms, Some(200));
        assert_eq!(m.easing.as_deref(), Some("ease_out"));
        assert!(m.has_hover_animation());
        assert_eq!(m.easing_kind(), EasingKind::EaseOut);
    }

    #[test]
    fn parses_partial_motion_config_with_missing_fields() {
        #[derive(Deserialize)]
        struct Wrapper {
            motion: MotionConfig,
        }
        let raw = r##"motion = { hover_ms = 100 }"##;
        let parsed: Wrapper = toml::from_str(raw).expect("parse");
        let m = parsed.motion;
        assert_eq!(m.hover_ms, Some(100));
        assert_eq!(m.focus_ms, None);
        assert_eq!(m.transition_ms, None);
        assert_eq!(m.easing, None);
    }

    #[test]
    fn motion_config_getter_falls_back_to_default_when_none() {
        let s = schema_with_motion(None);
        assert_eq!(s.motion_config().hover_ms, None);
        assert!(!s.motion_config().has_hover_animation());
    }

    #[test]
    fn compute_item_views_propagates_motion_to_views() {
        let m = MotionConfig::default()
            .with_hover_ms(200)
            .with_easing("cubic");
        let mut schema = schema_with_motion(Some(m));
        schema.configs = vec![ConfigItem::new(
            "k",
            "K",
            ConfigType::Boolean,
            serde_json::json!(false),
        )];
        let views = super::super::app::compute_item_views(&schema);
        let v = views.get("k").expect("view");
        assert_eq!(v.motion_hover_ms, 200);
        assert_eq!(v.motion_easing, EasingKind::Cubic);
    }

    #[test]
    fn compute_item_views_with_no_motion_keeps_zero_hover_ms() {
        let mut schema = schema_with_motion(None);
        schema.configs = vec![ConfigItem::new(
            "k",
            "K",
            ConfigType::Boolean,
            serde_json::json!(false),
        )];
        let views = super::super::app::compute_item_views(&schema);
        let v = views.get("k").expect("view");
        // 未设 motion 字段,保持 0 ms(瞬切,历史行为).
        assert_eq!(v.motion_hover_ms, 0);
        assert_eq!(v.motion_easing, EasingKind::Linear);
    }

    #[test]
    fn hover_ms_zero_is_treated_as_disabled() {
        let m = MotionConfig {
            hover_ms: Some(0),
            ..MotionConfig::default()
        };
        assert!(!m.has_hover_animation());
        assert_eq!(m.hover_ms_value(), 0);
    }

    #[test]
    fn easing_kind_recognizes_all_five_values() {
        for (raw, expected) in [
            ("linear", EasingKind::Linear),
            ("ease_in", EasingKind::EaseIn),
            ("ease_out", EasingKind::EaseOut),
            ("ease_in_out", EasingKind::EaseInOut),
            ("cubic", EasingKind::Cubic),
        ] {
            assert_eq!(EasingKind::from_str_kind(Some(raw)), expected, "raw={raw}");
        }
    }

    #[test]
    fn easing_kind_is_case_insensitive_and_trims() {
        assert_eq!(
            EasingKind::from_str_kind(Some("EASE_OUT")),
            EasingKind::EaseOut
        );
        assert_eq!(
            EasingKind::from_str_kind(Some("  Cubic  ")),
            EasingKind::Cubic
        );
    }

    #[test]
    fn easing_kind_falls_back_to_linear_on_illegal() {
        assert_eq!(
            EasingKind::from_str_kind(Some("bouncy")),
            EasingKind::Linear
        );
        assert_eq!(EasingKind::from_str_kind(Some("")), EasingKind::Linear);
    }
}
