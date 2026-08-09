use crate::info;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use indexmap::IndexMap;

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

    /// 设置 label 字号(链式,单位 pt)
    pub fn with_size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    /// 设置 label 文字色(链式):hex "#RRGGBB" 或 named color
    pub fn with_color(mut self, color: impl Into<String>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// 设置 string_enum 的 options(链式)
    pub fn with_options(mut self, options: Vec<String>) -> Self {
        self.options = Some(options);
        self
    }

    /// 设置 string 类型的 TextEdit desired_width(链式,单位像素)
    pub fn with_text_width(mut self, width: f32) -> Self {
        self.text_width = Some(width);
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
    /// 设置 actions 命令按钮的对齐方式(left/right).链式.默认 right.
    pub fn with_actions_align(mut self, align: impl Into<String>) -> Self {
        self.actions_align = Some(align.into());
        self
    }
    /// 设置 description 文字颜色.链式.
    pub fn with_description_color(mut self, color: impl Into<String>) -> Self {
        self.description_color = Some(color.into());
        self
    }
    /// 设置 description 字号(pt).链式.
    pub fn with_description_size(mut self, size: f32) -> Self {
        self.description_size = Some(size);
        self
    }
    /// 设置 prefix 文本颜色.链式.
    pub fn with_prefix_color(mut self, color: impl Into<String>) -> Self {
        self.prefix_color = Some(color.into());
        self
    }
    /// 设置 prefix 文本字号(pt).链式.
    pub fn with_prefix_size(mut self, size: f32) -> Self {
        self.prefix_size = Some(size);
        self
    }
    /// 设置 suffix 文本颜色.链式.
    pub fn with_suffix_color(mut self, color: impl Into<String>) -> Self {
        self.suffix_color = Some(color.into());
        self
    }
    /// 设置 suffix 文本字号(pt).链式.
    pub fn with_suffix_size(mut self, size: f32) -> Self {
        self.suffix_size = Some(size);
        self
    }

    // ============ 样式定制链式方法(链式 API 一致,便于 Rust 程序化构造 schema) ============

    /// 设置 label 强调强度("normal" / "strong" / "weak").链式.
    pub fn with_emphasis(mut self, emphasis: impl Into<String>) -> Self {
        self.emphasis = Some(emphasis.into());
        self
    }
    /// 设置行左侧色条颜色.链式.
    pub fn with_accent(mut self, color: impl Into<String>) -> Self {
        self.accent = Some(color.into());
        self
    }
    /// 设置行左侧色条宽度(像素).链式.
    pub fn with_accent_width(mut self, width: f32) -> Self {
        self.accent_width = Some(width);
        self
    }
    /// 设置行色条位置(`left` / `right` / `top` / `bottom`).链式.
    pub fn with_accent_position(mut self, position: AccentPosition) -> Self {
        self.accent_position = Some(position);
        self
    }
    /// 设置 hover 时的行背景色.链式.
    pub fn with_hover_background(mut self, color: impl Into<String>) -> Self {
        self.hover_background = Some(color.into());
        self
    }
    /// 设置 hover 时的边框颜色.链式.
    pub fn with_hover_border_color(mut self, color: impl Into<String>) -> Self {
        self.hover_border_color = Some(color.into());
        self
    }
    /// 设置行背景色.链式.
    pub fn with_background(mut self, color: impl Into<String>) -> Self {
        self.background = Some(color.into());
        self
    }
    /// 设置行边框颜色.链式.
    pub fn with_border_color(mut self, color: impl Into<String>) -> Self {
        self.border_color = Some(color.into());
        self
    }
    /// 设置行边框宽度(像素).链式.
    pub fn with_border_width(mut self, width: f32) -> Self {
        self.border_width = Some(width);
        self
    }
    /// 设置行圆角半径(像素).链式.
    pub fn with_radius(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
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
    /// 设置对齐方式("left" / "center" / "right").链式.
    pub fn with_align(mut self, align: impl Into<String>) -> Self {
        self.align = Some(align.into());
        self
    }
    /// 设置宽度策略("fill" / "auto").链式.
    pub fn with_width(mut self, width: impl Into<String>) -> Self {
        self.width = Some(width.into());
        self
    }
    /// 设置快速样式预设.链式.
    pub fn with_preset(mut self, preset: impl Into<String>) -> Self {
        self.preset = Some(preset.into());
        self
    }
    /// 设置自定义 hover tooltip.链式.空字符串关闭 hover.
    pub fn with_tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(tooltip.into());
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
    /// 设置 show_when 条件.链式.见 [`ConfigItem::show_when`].
    pub fn with_show_when(mut self, spec: crate::schema::ShowWhenSpec) -> Self {
        self.show_when = Some(spec);
        self
    }
    /// 设置所属分组 key.链式.
    pub fn with_group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }
    /// 设置 description.链式.
    pub fn with_description(mut self, desc: impl Into<String>) -> Self {
        self.description = Some(desc.into());
        self
    }
    /// 设置 label 前缀文本.链式.
    pub fn with_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }
    /// 设置 label 后缀文本.链式.
    pub fn with_suffix(mut self, suffix: impl Into<String>) -> Self {
        self.suffix = Some(suffix.into());
        self
    }
    /// 设置 divider 位置.链式.
    pub fn with_divider(mut self, divider: DividerKind) -> Self {
        self.divider = Some(divider);
        self
    }
    /// 设置 divider 视觉样式(solid/dashed/thick/double/dotted).链式.
    pub fn with_divider_style(mut self, style: impl Into<String>) -> Self {
        self.divider_style = Some(style.into());
        self
    }
    /// 设置 divider 像素宽度.链式.
    pub fn with_divider_width(mut self, width: f32) -> Self {
        self.divider_width = Some(width);
        self
    }
    /// 设置 divider 颜色.链式.
    pub fn with_divider_color(mut self, color: impl Into<String>) -> Self {
        self.divider_color = Some(color.into());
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
    /// 设置数字字段的 UI 显示格式(hex / bytes / si_bytes /
    /// duration_seconds / duration_ms / percentage / seconds / raw).链式.
    pub fn with_format(mut self, format: impl Into<String>) -> Self {
        self.format = Some(format.into());
        self
    }
    /// 设置数字字段的 UI 控件类型(drag / slider / stepper).链式.
    pub fn with_number_widget(mut self, kind: impl Into<String>) -> Self {
        self.number_widget = Some(kind.into());
        self
    }
    /// 设置 string 字段 hint_text.链式.
    pub fn with_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }
    /// 设置 string 字段格式正则提示.链式.
    pub fn with_pattern(mut self, pattern: impl Into<String>) -> Self {
        self.pattern = Some(pattern.into());
        self
    }
    /// 设置 string_enum 控件样式.链式.
    pub fn with_choices_style(mut self, style: impl Into<String>) -> Self {
        self.choices_style = Some(style.into());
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
    /// 设置空 group 的占位提示文本.链式.
    /// 仅当 `items.len() == 0` 时渲染;空字符串 / None 不显示.
    pub fn with_empty_message(mut self, msg: impl Into<String>) -> Self {
        self.empty_message = Some(msg.into());
        self
    }
    /// 设置 description.链式.
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
    /// 设置容器背景色.链式.
    pub fn with_background(mut self, color: impl Into<String>) -> Self {
        self.background = Some(color.into());
        self
    }
    /// 设置容器边框颜色.链式.
    pub fn with_border_color(mut self, color: impl Into<String>) -> Self {
        self.border_color = Some(color.into());
        self
    }
    /// 设置容器边框宽度.链式.
    pub fn with_border_width(mut self, width: f32) -> Self {
        self.border_width = Some(width);
        self
    }
    /// 设置容器圆角.链式.
    pub fn with_radius(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
        self
    }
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
    /// 设置容器 preset.链式.
    pub fn with_preset(mut self, preset: impl Into<String>) -> Self {
        self.preset = Some(preset.into());
        self
    }
    /// 设置容器 accent 色条颜色.链式.
    pub fn with_accent(mut self, color: impl Into<String>) -> Self {
        self.accent = Some(color.into());
        self
    }
    /// 设置容器 accent 色条宽度.链式.
    pub fn with_accent_width(mut self, width: f32) -> Self {
        self.accent_width = Some(width);
        self
    }

    // ============ 样式访问器(与 ConfigItem 同名字段同语义) ============
    pub fn background_color(&self) -> Option<egui::Color32> {
        self.background.as_deref().and_then(parse_color)
    }
    pub fn border_color_value(&self) -> Option<egui::Color32> {
        self.border_color.as_deref().and_then(parse_color)
    }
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
            _ => PresetKind::None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct WindowConfig {
    pub width: f32,
    pub height: f32,
}

// =============================================================================
// preset 展开:把 `preset` 字符串解析为完整的「样式默认」结构.
// -----------------------------------------------------------------------------
// UI 渲染层把 `ItemResolvedStyle::from_preset(p)` 与字段级细粒度属性合并:
//   - 字段级属性 → 一律覆盖 preset 提供的同名属性(细粒度优先)
//   - preset 未提供的属性 → 沿用 None(等同"未配置",继承父容器)
// 这样既支持"preset + 微调",也支持"完全不用 preset、只写细粒度属性".
// =============================================================================

/// 解析后的样式中间表示:preset 展开 + 字段级覆盖前的"默认值".
/// UI 层把 `ItemResolvedStyle::from_preset(p)` 与 `ConfigItem` 字段做合并.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ItemResolvedStyle {
    pub background: Option<egui::Color32>,
    pub border_color: Option<egui::Color32>,
    pub border_width: f32,
    pub radius: f32,
    pub padding: [i8; 4],
    pub margin: [i8; 2],
}

impl ItemResolvedStyle {
    /// preset → 样式默认值.缺省 / 非法 preset → 全 None / 0(等同未配置).
    pub fn from_preset(p: PresetKind) -> Self {
        match p {
            PresetKind::None => Self::default(),
            PresetKind::Card => Self {
                background: None,
                border_color: None,
                border_width: DEFAULT_PRESET_BORDER_WIDTH,
                radius: DEFAULT_PRESET_RADIUS,
                padding: [12, 8, 12, 8],
                margin: [4, 4],
            },
            PresetKind::Flat => Self {
                background: None,
                border_color: None,
                border_width: 0.0,
                radius: 0.0,
                padding: [8, 4, 8, 4],
                margin: [0, 0],
            },
            PresetKind::Underlined => Self {
                background: None,
                border_color: None,
                border_width: DEFAULT_PRESET_BORDER_WIDTH,
                radius: 0.0,
                padding: [0, 0, 4, 0],
                margin: [2, 6],
            },
            PresetKind::Bordered => Self {
                background: None,
                border_color: None,
                border_width: DEFAULT_PRESET_BORDER_WIDTH,
                radius: DEFAULT_PRESET_RADIUS,
                padding: [8, 4, 8, 4],
                margin: [2, 2],
            },
            PresetKind::Minimal => Self {
                background: None,
                border_color: None,
                border_width: 0.0,
                radius: 0.0,
                padding: [0, 0, 0, 0],
                margin: [2, 2],
            },
            // 幽灵:无背景无边框,只在垂直方向给点间距.适合"提示行 / 占位项".
            PresetKind::Ghost => Self {
                background: None,
                border_color: None,
                border_width: 0.0,
                radius: 0.0,
                padding: [0, 0, 0, 0],
                margin: [1, 1],
            },
            // 胶囊:大圆角 + 较宽 padding.适合"开关 / 单选"类视觉.
            PresetKind::Pill => Self {
                background: None,
                border_color: None,
                border_width: 0.0,
                radius: 12.0,
                padding: [12, 8, 12, 8],
                margin: [4, 4],
            },
            // 粗边框:2px 边框 + 圆角 4.比 bordered 更厚重.
            PresetKind::Outlined => Self {
                background: None,
                border_color: None,
                border_width: 2.0,
                radius: 4.0,
                padding: [10, 6, 10, 6],
                margin: [2, 2],
            },
            // "重点卡片":浅橙底色 + 圆角 4 + 较宽 padding,搭配 `accent` 字段形成视觉强调.
            // 仅容器样式(背景+圆角+padding+margin);色条仍由用户显式 `accent` 提供,
            // 避免隐式给颜色带来"不知道颜色从哪来"的困惑.
            PresetKind::Accented => Self {
                background: Some(egui::Color32::from_rgb(255, 250, 236)),
                border_color: None,
                border_width: 0.0,
                radius: 4.0,
                padding: [12, 8, 12, 8],
                margin: [6, 6],
            },
        }
    }

    /// 与 [`ConfigItem`] 字段级属性合并(字段级优先).
    /// 字段级 padding/margin 完全覆盖 preset 的同名属性(整组替换,不做按维度合并).
    pub fn merge_item(&self, item: &ConfigItem) -> Self {
        let mut out = *self;
        if let Some(c) = item.background_color() {
            out.background = Some(c);
        }
        if let Some(c) = item.border_color_value() {
            out.border_color = Some(c);
        }
        let bw = item.border_width_value();
        if bw > 0.0 {
            out.border_width = bw;
        }
        let r = item.radius_value();
        if r > 0.0 {
            out.radius = r;
        }
        if item.padding.is_some() {
            out.padding = item.padding_lr_tb();
        }
        if item.margin.is_some() {
            out.margin = item.margin_tb();
        }
        out
    }

    /// 与 [`ConfigGroup`] 字段级属性合并(语义同上).
    pub fn merge_group(&self, g: &ConfigGroup) -> Self {
        let mut out = *self;
        if let Some(c) = g.background_color() {
            out.background = Some(c);
        }
        if let Some(c) = g.border_color_value() {
            out.border_color = Some(c);
        }
        let bw = g.border_width_value();
        if bw > 0.0 {
            out.border_width = bw;
        }
        let r = g.radius_value();
        if r > 0.0 {
            out.radius = r;
        }
        if g.padding.is_some() {
            out.padding = g.padding_lr_tb();
        }
        if g.margin.is_some() {
            out.margin = g.margin_tb();
        }
        out
    }
}

/// 单字段渲染时所有"派生解析"的预计算结果.
///
/// `render_item` / `render_group` 每帧每项都会读 [`ConfigItem`] /
/// [`ConfigGroup`] 的若干字段(强调、对齐、宽度策略、preset、preset-merged
/// 容器样式、accent 颜色、hover 颜色等).这些字段的最终值要么需要走字符串
/// trim+lowercase+match(`*_kind()` 系列),要么需要 `parse_color`,
/// 在大 schema(几十个字段) × 60fps 下每帧会做几百次相同解析.
///
/// `ItemResolvedView` 把这些结果一次性算好(schema 加载/重载时),
/// 渲染期间从 `SchemaSession.views` 直接 lookup,渲染热路径只剩
/// `Copy` + 字段读,不再有字符串分配或 hex 解析.
///
/// `Copy` 是关键 — `ItemResolvedView` 的全部字段都是 Copy(enum +
/// `Option<Color32>` + 数值),所以热路径无堆分配.
#[derive(Debug, Clone, Copy, Default)]
pub struct ItemResolvedView {
    // 容器样式(preset + 字段级合并的结果).
    pub style: ItemResolvedStyle,
    // ---- 字符串→enum 解析(每帧每项被 *_kind() 调用一次) ----
    pub emphasis: Emphasis,
    pub align: AlignKind,
    pub width_strategy: WidthStrategy,
    pub accent_position: AccentPosition,
    pub preset: PresetKind,
    pub actions_align: ActionAlignKind,
    pub choices_style: ChoicesStyle,
    pub number_widget: NumberWidget,
    pub format: NumberFormat,
    pub divider_style: DividerStyleKind,
    // ---- 颜色(每次 parse_color 走一遍字符串 + 字符串分配) ----
    pub accent_color: Option<egui::Color32>,
    pub background_color: Option<egui::Color32>,
    pub border_color: Option<egui::Color32>,
    pub hover_background_color: Option<egui::Color32>,
    pub hover_border_color: Option<egui::Color32>,
    pub divider_color: Option<egui::Color32>,
    // ---- 其他每帧都被读的小计算 ----
    pub emphasis_scale: f32,
    pub label_font_size: Option<f32>,
    pub accent_width: f32,
    pub range_min: Option<f64>,
    pub range_max: Option<f64>,
    pub range_step: Option<f64>,
}

impl ItemResolvedView {
    /// 直接从 [`ConfigItem`] 算出 `ItemResolvedView`.为保持 `Copy` 约束,
    /// 内部不持有任何字符串/Vec,所有派生 enum 走 trim+lowercase+match.
    pub fn for_item(item: &ConfigItem) -> Self {
        Self {
            style: ItemResolvedStyle::from_preset(item.preset_kind()).merge_item(item),
            emphasis: item.emphasis_kind(),
            align: item.align_kind(),
            width_strategy: item.width_strategy(),
            accent_position: item.accent_position_kind(),
            preset: item.preset_kind(),
            actions_align: item.actions_align_kind(),
            choices_style: item.choices_style_kind(),
            number_widget: item.number_widget_kind(),
            format: item.format_kind(),
            divider_style: item.divider_style_kind(),
            accent_color: item.accent_color(),
            background_color: item.background_color(),
            border_color: item.border_color_value(),
            hover_background_color: item.hover_background_color(),
            hover_border_color: item.hover_border_color_value(),
            divider_color: item.divider_color_value(),
            emphasis_scale: item.emphasis_size_scale(),
            label_font_size: item.label_font_size(),
            accent_width: item.accent_width(),
            range_min: item.range_min(),
            range_max: item.range_max(),
            range_step: item.range_step(),
        }
    }

    /// 直接从 [`ConfigGroup`] 算出 `ItemResolvedView`.Container 样式从
    /// `resolve_group_style` 拿;其它字段对 group 来说不适用,留默认值.
    pub fn for_group(g: &ConfigGroup) -> Self {
        Self {
            style: ItemResolvedStyle::from_preset(g.preset_kind()).merge_group(g),
            accent_color: g.accent_color(),
            accent_width: g.accent_width(),
            ..Self::default()
        }
    }
}

/// 把 [`ConfigItem`] 的样式"展开"成可直接喂给 UI 的 [`ItemResolvedStyle`].
/// 一步合并:preset 默认 + 字段级覆盖.
pub fn resolve_item_style(item: &ConfigItem) -> ItemResolvedStyle {
    ItemResolvedStyle::from_preset(item.preset_kind()).merge_item(item)
}

/// 把 [`ConfigGroup`] 的容器样式展开.
pub fn resolve_group_style(g: &ConfigGroup) -> ItemResolvedStyle {
    ItemResolvedStyle::from_preset(g.preset_kind()).merge_group(g)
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
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShellCommand {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// 设为 `true` 时:把 `command` 整串交给 shell 执行(Unix → `sh -c`,Windows → `cmd /C`).
    /// 此时 `args` 字段被忽略.
    #[serde(default)]
    pub shell: bool,
}

/// 保存成功后顺序执行的命令集合.
///
/// - `enabled`:总开关;缺省 false(不启用).schema 里整段缺省也等同于禁用
/// - `commands`:顺序执行的命令列表;任一失败后行为由 `stop_on_error` 决定
/// - `timeout_ms`:单条命令的最大执行时间;None / 0 回退 DEFAULT_POST_SAVE_TIMEOUT_MS,
///   范围 [1, MAX_POST_SAVE_TIMEOUT_MS],超出静默回退默认.
/// - `stop_on_error`:true 时遇到失败立刻停止后续命令;false(默认)继续跑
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
}

/// 默认 post_save 单条命令超时(毫秒)
pub const DEFAULT_POST_SAVE_TIMEOUT_MS: u64 = 30_000;
/// post_save 单条命令超时上限(10 分钟).超过视为非法 → 静默回退默认.
pub const MAX_POST_SAVE_TIMEOUT_MS: u64 = 600_000;

/// 保存模式:自动 / 手动
///
/// - `Auto` (默认):控件变化 → 按 `auto_save_interval_ms` 节流自动写盘
/// - `Manual`:控件变化只在状态栏显示"未应用";需要点 Apply 按钮才写盘
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SaveMode {
    #[default]
    Auto,
    Manual,
}

/// 反向 watch 策略:外部程序修改 output 文件时,Configen 是否要重新载入
/// 到内存 state.
///
/// - `None` (默认, opt-in):完全不监听外部修改,保持 Configen 的写者独占语义.
/// - `OnChange`:外部修改 → 走 mtime 兜底 + notify 推送双重检测;
///   `state.is_dirty()` 时挂起到 `pending_external_changes`,
///   `state` 干净时静默用 disk 内容重新覆盖.
///
/// 反序列化:缺失字段 / 未知字符串 / 类型不匹配 → 一律回退 `None`,
/// 保证对老配置和老 schema 零侵入。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReloadPolicy {
    #[default]
    None,
    OnChange,
}

impl serde::Serialize for ReloadPolicy {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match self {
            Self::None => "none",
            Self::OnChange => "on_change",
        })
    }
}

impl<'de> serde::Deserialize<'de> for ReloadPolicy {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // 任何无法识别 / 缺失 / 类型不匹配都视作 None,
        // 与文档"opt-in"语义对齐:出错的配置不应阻塞启动。
        let raw = String::deserialize(d).unwrap_or_default();
        Ok(match raw.as_str() {
            "on_change" => Self::OnChange,
            _ => Self::None,
        })
    }
}

/// 输出文件格式(写盘格式).缺省 = Json,完全向后兼容既有 schema.
///
/// - `Json`:保持历史行为 — 全量 overwrite 写盘,无注释保留语义.
/// - `Toml`:走 toml_edit 的 DocumentMut 做 read-modify-write,
///   保留文件里用户手写的注释 / 空白 / 项顺序 / schema footprint 外的自定义表;
///   null 字段与 heterogeneous array 拒绝并定位到首个非法 item.key.
///
/// 字段值用小写 `"json"` / `"toml"` 字符串;大小写不敏感由 serde 默认行为决定
/// (大写 / 拼错 → 解析失败 → 走顶层 Parse warning,旧 fallback 路径不变).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    #[default]
    Json,
    Toml,
}

impl OutputFormat {
    /// 字符串表示,与 ConfigenFormat::as_str 风格一致;UI 标签 / 日志用.
    pub fn as_str(self) -> &'static str {
        match self {
            OutputFormat::Json => "json",
            OutputFormat::Toml => "toml",
        }
    }
}

impl std::fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 输出路径 + 保存行为
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OutputConfig {
    /// 默认输出文件路径(绝对路径或相对 CWD 的相对路径)
    pub path: PathBuf,
    /// 写入前是否创建父目录(默认 true)
    #[serde(default = "default_true")]
    pub create_parents: bool,
    /// 保存模式:auto / manual.缺省 → auto(实时保存).
    #[serde(default)]
    pub save_mode: SaveMode,
    /// 自动保存模式下两次写盘的最小间隔(毫秒).
    /// None / 0 → 使用内置默认 150ms.
    /// 范围 [1, 60000];超出范围 → 静默回退 150ms(不报错).
    #[serde(default)]
    pub auto_save_interval_ms: Option<u64>,
    /// 反向 watch 策略(opt-in).缺省 `None`,完全不监听外部对 output 文件的修改.
    /// 见 [`ReloadPolicy`] 的语义说明.
    #[serde(default)]
    pub reload_policy: ReloadPolicy,
    /// 输出格式.json / toml.缺省 = Json,与既有行为完全一致.
    /// 详见 [`OutputFormat`].字段缺省 = Json,旧 schema 反序列化零侵入.
    #[serde(default)]
    pub format: OutputFormat,
}

/// schema 级 UI 显隐开关集合.所有字段缺省 `false`(即"显示"语义).
/// 在 [`ConfigSchema::ui`] 处使用,缺省 `None` 等价于全部 `false`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UiConfig {
    /// File 菜单中是否隐藏 "Open" 按钮(切换 output 路径).缺省 false.
    #[serde(default)]
    pub hide_open_button: bool,
    /// 中央面板顶部是否隐藏 "schema: <path>" 源码来源行.缺省 false.
    #[serde(default)]
    pub hide_schema_path: bool,
    /// 中央面板顶部是否隐藏 "output: <path>" 路径行(不影响 Show in Finder 按钮).缺省 false.
    #[serde(default)]
    pub hide_output_path: bool,
    /// 中央面板顶部是否隐藏 "Show in Finder" 按钮.缺省 false.
    /// 与 `hide_output_path` 独立,可单独控制.
    #[serde(default)]
    pub hide_show_in_finder_button: bool,
    /// 是否隐藏整个顶部菜单栏(File / Edit / View).缺省 false.
    /// 隐藏后快捷键仍然可用(撤销/重做/Apply/重置全部/帮助 仍然响应 Cmd+Z 等);
    /// 用户使用此开关时仍可通过键盘或帮助弹窗触发这些动作.
    #[serde(default)]
    pub hide_menu_bar: bool,
}

fn default_true() -> bool {
    true
}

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
    #[serde(default)]
    pub configs: Vec<ConfigItem>,
    /// 可选:把若干 ConfigItem 包成可折叠/可样式化的分组.
    /// 渲染顺序见 [`ConfigGroup`] 文档.缺省 None → 仅按 `configs` 顺序渲染.
    #[serde(default)]
    pub groups: Option<Vec<ConfigGroup>>,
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
    /// 这一份清单同时供:
    /// - `AppState::from_schema[_with_overrides]` 初始化 values
    /// - `AppState::ordered_pairs` 写盘顺序
    /// - `AppState::retain_for_schema` schema 切换后的清理
    ///
    /// 重复 key(同一 key 出现在顶层 configs 与某 group.items)在初始化阶段由
    /// `parse_schema` 校验阶段归一化:顶层那一份 group=Some(_)+ 出现在 group.items
    /// 中的 key 会被忽略,只有 group.items 内的那一份进入 values.
    pub fn all_items(&self) -> Vec<&ConfigItem> {
        let mut out: Vec<&ConfigItem> = Vec::new();
        // 1) 顶层 configs 中无 group 归属的项
        for item in self.configs.iter().filter(|i| i.group.is_none()) {
            out.push(item);
        }
        // 收集 group.items 已声明的 key(用于第 3 步去重)
        let grouped_keys: std::collections::HashSet<&str> = self
            .groups
            .as_ref()
            .map(|gs| {
                gs.iter()
                    .flat_map(|g| g.items.iter().map(|i| i.key.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        // 2) 所有 group.items
        if let Some(groups) = self.groups.as_ref() {
            for g in groups {
                for item in &g.items {
                    out.push(item);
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
            out.push(item);
        }
        out
    }
}

/// 默认应用标题
pub const DEFAULT_TITLE: &str = "Configen";

/// 默认窗口尺寸
pub const DEFAULT_WINDOW: WindowConfig = WindowConfig {
    width: 560.0,
    height: 460.0,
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
        };

    // 内置配置与文件配置复用同一组归一化规则,保证路径展开和边界处理一致.
    schema.window = Some(validate_window(schema.window));
    schema.output = validate_output(schema.output);
    schema.post_save = validate_post_save(schema.post_save);
    schema.repaint_interval_ms = validate_repaint_interval(schema.repaint_interval_ms);
    schema
}

/// 单个 ConfigItem 校验失败的具体原因
#[derive(Debug, Error, PartialEq)]
pub enum ValidationError {
    #[error("key 为空")]
    EmptyKey,
    #[error("default 与 type 不匹配({ty:?} 期望的值类型不对)")]
    TypeMismatch { ty: ConfigType },
    #[error("string_enum 必须有非空 options")]
    MissingOrEmptyOptions,
    #[error("string_enum options 含重复值")]
    DuplicateOptions,
    #[error("string_enum default {default:?} 不在 options 中(options = {options:?})")]
    DefaultNotInOptions {
        default: String,
        options: Vec<String>,
    },
    #[error("text_width 非法:{value}(必须 >= 0;负数没意义)")]
    InvalidTextWidth { value: f32 },
    #[error("min 必须 <= max(当前 min={min}, max={max})")]
    InvalidRange { min: f64, max: f64 },
    #[error("step 必须 > 0(当前 step={step})")]
    InvalidStep { step: f64 },
    #[error("pattern 不是合法正则表达式:{detail}")]
    InvalidPattern { detail: String },
}

/// 配置路径结构冲突(整个 schema 加载失败,不是单项丢弃).
///
/// - `key` 含 `.` 时按层级分隔符解释:`server.host` → `{server:{host:...}}`.
/// - 完整路径重复、叶子/对象冲突、空路径段都视为非法 schema.
#[derive(Debug, Error, PartialEq)]
pub enum SchemaPathError {
    #[error("配置路径 '{path}' 重复声明")]
    DuplicatePath { path: String },
    #[error("配置路径冲突:'{path}' 不能同时作为配置值和对象(与 '{other}' 冲突)")]
    LeafAndParentConflict { path: String, other: String },
    #[error("配置路径非法:'{raw}' 含有空路径段")]
    EmptySegment { raw: String },
}

/// 把配置 key 按 `.` 拆分成层级段.`host` → [`host`];`server.host` → [`server`, `host`].
///
/// 空 key 直接返空 Vec,由调用方按 EmptyKey 处理.
pub fn key_segments(key: &str) -> Vec<&str> {
    if key.is_empty() {
        Vec::new()
    } else {
        key.split('.').collect()
    }
}

/// 把 value 沿路径段插入嵌套 JSON Map.非空段假设;空路径调用方应拦截.
///
/// 当中间节点不是 object(本应在 schema 校验阶段被拦截)时,会被覆盖为空 object,
/// 保证最终 JSON 结构与 schema 一致.
pub fn insert_at_path(
    root: &mut serde_json::Map<String, serde_json::Value>,
    segments: &[&str],
    value: serde_json::Value,
) {
    let (last, parents) = match segments.split_last() {
        Some(parts) => parts,
        None => return,
    };
    let mut cur = root;
    for p in parents {
        let entry = cur
            .entry((*p).to_string())
            .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
        if !entry.is_object() {
            *entry = serde_json::Value::Object(serde_json::Map::new());
        }
        // unwrap 安全:上面刚确保是 object
        cur = entry.as_object_mut().expect("just inserted as object");
    }
    cur.insert((*last).to_string(), value);
}

/// 在嵌套 JSON Map 中沿路径查找.路径中途不是 object → 返回 None.
pub fn lookup_at_path<'a>(
    root: &'a serde_json::Map<String, serde_json::Value>,
    segments: &[&str],
) -> Option<&'a serde_json::Value> {
    let last_idx = segments.len().checked_sub(1)?;
    let mut cur: &'a serde_json::Map<String, serde_json::Value> = root;
    for (i, seg) in segments.iter().enumerate() {
        let v = cur.get(*seg)?;
        if i == last_idx {
            return Some(v);
        }
        cur = v.as_object()?;
    }
    None
}

/// 在嵌套 JSON Map 中沿路径**移出**叶子节点.owned 版本,避免 clone.
/// 中途节点不是 object → 返回 None 且不修改 Map.
pub fn take_at_path(
    root: &mut serde_json::Map<String, serde_json::Value>,
    segments: &[&str],
) -> Option<serde_json::Value> {
    let last_idx = segments.len().checked_sub(1)?;
    let mut cur: &mut serde_json::Map<String, serde_json::Value> = root;
    for (i, seg) in segments.iter().enumerate() {
        if i == last_idx {
            return cur.remove(*seg);
        }
        let next = cur.get_mut(*seg)?;
        cur = next.as_object_mut()?;
    }
    None
}

/// 与 [`take_at_path`] 同形,但输入是 `toml::Value::Table`(owned).
/// read_output_toml 用它把 schema 声明的 leaf 从 TOML 顶层 table 中取出;
/// 中途节点不是 table 时返回 None,且不会修改原 table.
///
/// # Example
///
/// ```
/// use configen::schema::take_at_path_toml;
/// use toml::value::Table;
///
/// // 构造 [server] table 嵌套场景:`server.host` leaf.
/// let mut root: Table = [
///     ("server".to_string(), toml::Value::Table([
///         ("host".to_string(), toml::Value::String("127.0.0.1".to_string())),
///     ].into_iter().collect())),
/// ].into_iter().collect();
///
/// let segments = ["server".to_string(), "host".to_string()];
/// let leaf = take_at_path_toml(&mut root, &segments);
/// assert_eq!(leaf, Some(toml::Value::String("127.0.0.1".to_string())));
/// // leaf 已被移出:[server] 现在是空的.
/// assert!(root.get("server").and_then(|v| v.as_table()).map_or(true, |t| t.is_empty()));
/// ```
pub fn take_at_path_toml(
    root: &mut toml::value::Table,
    segments: &[String],
) -> Option<toml::Value> {
    let last_idx = segments.len().checked_sub(1)?;
    let mut cur: &mut toml::value::Table = root;
    for (i, seg) in segments.iter().enumerate() {
        if i == last_idx {
            return cur.remove(seg.as_str());
        }
        let next = cur.get_mut(seg.as_str())?;
        cur = next.as_table_mut()?;
    }
    None
}

/// 校验一组 ConfigItem 的路径结构.
///
/// 检测:
/// - 空路径段(`.host` / `server.` / `server..host`)
/// - 完整路径重复
/// - 叶子与对象冲突(互为严格前缀的两条 key)
///
/// 检测顺序:先按 schema 声明顺序逐项检查空段和完整重复,再做 O(n^2) 严格前缀扫描.
pub fn validate_config_paths(configs: &[ConfigItem]) -> Result<(), SchemaPathError> {
    use std::collections::HashSet;
    // 第一遍:空段 + 完整路径重复.owned 列表同时给第二遍严格前缀扫描复用.
    let mut seen_full: HashSet<String> = HashSet::with_capacity(configs.len());
    let mut owned: Vec<Vec<String>> = Vec::with_capacity(configs.len());
    for item in configs {
        let segments = key_segments(&item.key);
        if segments.iter().any(|s| s.is_empty()) {
            return Err(SchemaPathError::EmptySegment {
                raw: item.key.clone(),
            });
        }
        let segs: Vec<String> = segments.into_iter().map(String::from).collect();
        if !seen_full.insert(item.key.clone()) {
            return Err(SchemaPathError::DuplicatePath {
                path: item.key.clone(),
            });
        }
        owned.push(segs);
    }
    // 第二遍:严格前缀扫描.
    // 排序后,任意两条 strict prefix 必然相邻(更短的字典序在更长之前),
    // 一次线性 windows(2) 扫描即可.整体 O(n log n).
    let mut order: Vec<usize> = (0..owned.len()).collect();
    order.sort_by(|&i, &j| owned[i].cmp(&owned[j]));
    for w in order.windows(2) {
        let (i, j) = (w[0], w[1]);
        let (si, sj) = (owned[i].len(), owned[j].len());
        if si == sj {
            continue;
        }
        let (short_i, long_i) = if si < sj { (i, j) } else { (j, i) };
        if owned[long_i].starts_with(&owned[short_i]) {
            let (path, other) = if si < sj {
                (owned[i].join("."), owned[j].join("."))
            } else {
                (owned[j].join("."), owned[i].join("."))
            };
            return Err(SchemaPathError::LeafAndParentConflict { path, other });
        }
    }
    Ok(())
}

/// 校验单个 ConfigItem;返回 Err 表明应丢弃(err 携带具体原因).
pub fn validate_item(item: &ConfigItem) -> Result<(), ValidationError> {
    if item.key.is_empty() {
        return Err(ValidationError::EmptyKey);
    }
    match item.r#type {
        ConfigType::StringEnum => validate_string_enum(item),
        ConfigType::Boolean | ConfigType::Number | ConfigType::Integer | ConfigType::String => {
            if !matches_type(&item.default, item.r#type, item.options.as_deref()) {
                return Err(ValidationError::TypeMismatch { ty: item.r#type });
            }
            Ok(())
        }
    }?;
    // text_width 校验:负数没意义(0.0 表示尽可能小,正数表示固定像素,
    // f32::INFINITY 表示占满可用空间,都合法)
    if let Some(w) = item.text_width
        && w < 0.0
    {
        return Err(ValidationError::InvalidTextWidth { value: w });
    }
    // min / max / step 校验:min <= max;step > 0
    // (这些字段对其他类型无意义,但不阻断启动 —— 只在 number/integer 校验)
    if matches!(item.r#type, ConfigType::Number | ConfigType::Integer) {
        if let (Some(lo), Some(hi)) = (item.min, item.max)
            && lo > hi
        {
            return Err(ValidationError::InvalidRange { min: lo, max: hi });
        }
        if let Some(step) = item.step
            && step <= 0.0
        {
            return Err(ValidationError::InvalidStep { step });
        }
    }
    // pattern 校验:为避免引入正则引擎依赖,我们仅检查"trim 后非空"的格式合法性.
    // 真正的 regex 编译错误会推迟到运行时(用户在 TextEdit 中输入时不会强制匹配,
    // 但 description 旁会显示"格式: <pattern>"作为提示).
    // 想严格校验可以扩展引入 regex-lite 依赖;目前保持依赖最小.
    if let Some(p) = item.pattern.as_deref()
        && p.trim().is_empty()
    {
        return Err(ValidationError::InvalidPattern {
            detail: "pattern 不能为空字符串".to_string(),
        });
    }
    Ok(())
}

/// 校验 string_enum 类型项:必填 options,非空,不重复,default ∈ options
fn validate_string_enum(item: &ConfigItem) -> Result<(), ValidationError> {
    let opts = item
        .options
        .as_ref()
        .filter(|o| !o.is_empty())
        .ok_or(ValidationError::MissingOrEmptyOptions)?;
    if !item.default.is_string() {
        return Err(ValidationError::TypeMismatch { ty: item.r#type });
    }
    // HashSet<&str> 而非 &String:借用字符串内容,无需把 String 包装成 &String.
    let unique: std::collections::HashSet<&str> = opts.iter().map(String::as_str).collect();
    if unique.len() != opts.len() {
        return Err(ValidationError::DuplicateOptions);
    }
    if !opts
        .iter()
        .any(|o| Some(o.as_str()) == item.default.as_str())
    {
        return Err(ValidationError::DefaultNotInOptions {
            default: item.default.as_str().unwrap_or("").to_string(),
            options: opts.clone(),
        });
    }
    Ok(())
}

/// 校验某个 value 是否与 item 的 type 兼容(type + options).
/// 用于启动时从 output.json 加载已有 values:类型不匹配的 key 回退 default.
pub fn value_matches_item_type(value: &serde_json::Value, item: &ConfigItem) -> bool {
    if !matches_type(value, item.r#type, item.options.as_deref()) {
        return false;
    }
    if item.r#type == ConfigType::StringEnum {
        // matches_type 已检查类型,但还需检查 value ∈ options
        if let Some(s) = value.as_str()
            && let Some(opts) = &item.options
        {
            return opts.iter().any(|o| o == s);
        }
        return false;
    }
    true
}

fn matches_type(value: &serde_json::Value, ty: ConfigType, options: Option<&[String]>) -> bool {
    use serde_json::Value::*;
    match (ty, value) {
        (ConfigType::Boolean, Bool(_)) => true,
        (ConfigType::String, String(_)) => true,
        (ConfigType::StringEnum, String(s)) => {
            options.map(|o| o.iter().any(|x| x == s)).unwrap_or(false)
        }
        (ConfigType::Number, Number(n)) => n.as_f64().map(|f| f.is_finite()).unwrap_or(false),
        (ConfigType::Integer, Number(n)) => n
            .as_i64()
            .or_else(|| n.as_u64().and_then(|u| i64::try_from(u).ok()))
            .is_some(),
        _ => false,
    }
}

/// 校验 WindowConfig;返回有效值(无效时回退默认)
pub fn validate_window(w: Option<WindowConfig>) -> WindowConfig {
    const MIN: f32 = 320.0;
    const MAX: f32 = 8000.0;
    match w {
        Some(c)
            if c.width.is_finite()
                && c.height.is_finite()
                && c.width >= MIN
                && c.width <= MAX
                && c.height >= MIN
                && c.height <= MAX =>
        {
            c
        }
        _ => DEFAULT_WINDOW,
    }
}

/// 展开 `~` 和 `~/...` 为 home 目录.
/// 找不到 home 时回退原 path.`~user/...`(指定其他用户)不支持.
pub fn expand_tilde(path: &std::path::Path) -> std::path::PathBuf {
    let home = dirs::home_dir();
    let s = path.to_string_lossy();
    if s == "~" {
        return home.unwrap_or_else(|| path.to_path_buf());
    }
    if let Some(rest) = s.strip_prefix("~/")
        && let Some(h) = home
    {
        return h.join(rest);
    }
    path.to_path_buf()
}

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

/// 顶部 `schema: <path>` 一行后追加的 format 标签.
///
/// 当 schema 显式声明 `output.format = "toml"` 时返回 `Some("(format: toml)")`,
/// 缺省 / json 时返回 `Some("(format: json)")` 让用户始终看得到当前生效的格式.
/// 没有 `output` 配置时返回 None(schema 完全没有 output 概念,标签也无需展示).
pub fn format_label(schema: &ConfigSchema) -> Option<String> {
    let cfg = schema.output.as_ref()?;
    Some(format!("(format: {})", cfg.format.as_str()))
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
fn trimmed_or_default<F: FnOnce() -> String>(s: Option<&str>, fallback: F) -> String {
    s.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .unwrap_or_else(fallback)
}

/// 解析后的点击瞬间 toast 文案.空字符串回退默认.
pub fn effective_pending_text(a: &ItemAction) -> String {
    trimmed_or_default(a.pending_text.as_deref(), || {
        format!("正在执行: {}", a.label)
    })
}

/// 解析后的全部成功 toast 文案.空字符串回退默认.
pub fn effective_success_text(a: &ItemAction) -> String {
    trimmed_or_default(a.success_text.as_deref(), || format!("已完成: {}", a.label))
}

/// 解析后的点击瞬间 toast 背景色字符串.空字符串回退默认.
pub fn effective_pending_background(a: &ItemAction) -> String {
    trimmed_or_default(a.pending_background.as_deref(), || {
        DEFAULT_PENDING_BACKGROUND.to_string()
    })
}

/// 解析后的全部成功 toast 背景色字符串.空字符串回退默认.
pub fn effective_success_background(a: &ItemAction) -> String {
    trimmed_or_default(a.success_background.as_deref(), || {
        DEFAULT_SUCCESS_BACKGROUND.to_string()
    })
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

/// Schema 加载/解析过程中的告警(用于 UI 弹窗).
///
/// 目前 UI 只在启动时弹"Parse"(整体 JSON 解析失败)这一类;
/// 单项丢弃的走 log,不打扰用户.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaLoadWarning {
    pub kind: SchemaLoadWarningKind,
    pub path: Option<PathBuf>,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaLoadWarningKind {
    /// 整体 JSON 反序列化失败(trailing comma,缺括号等).
    Parse,
    /// 文件存在但读不出来(权限,IO 错).
    Read,
    /// 配置路径结构冲突(完整路径重复 / 叶子与对象冲突 / 空路径段).
    /// 整个 schema 加载失败,不是单项丢弃.
    PathConflict,
    /// output.format 与 output.path 扩展名不一致,仅提示不阻止运行.
    FormatPathMismatch,
    // NotFound 也属于告警的一种,但 io 层选择不弹窗(首次运行正常路径)
}

/// 从原始 JSON 解析为 ConfigSchema,自动丢弃非法项.
/// 整体解析失败时返回 `default_schema()`;需要错误详情时使用
/// `parse_schema_with_warnings`.
pub fn parse_schema(raw: &str) -> ConfigSchema {
    let (s, _warnings) = parse_schema_with_warnings(raw, None);
    s
}

/// 带告警的 schema 解析.
///
/// Phase 1 起支持 JSON + TOML:`source_path` 的扩展名为 `.toml` 时走 TOML 解析,
/// 其余情况(含 `path == None`)按 JSON 走 — 保留旧调用方(常见于内嵌默认 schema
/// 与单元测试)零行为变化.
///
/// - 整体解析失败 → 返回 `(default_schema(), vec![Parse warning])`
/// - 成功 → 返回 `(schema, vec![])`;单项非法仍然丢弃(走 log)
pub fn parse_schema_with_warnings(
    raw: &str,
    source_path: Option<&Path>,
) -> (ConfigSchema, Vec<SchemaLoadWarning>) {
    // path 为空或扩展名不是 .toml 时按 JSON 处理.
    let format = match source_path {
        Some(p)
            if p.extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("toml"))
                .unwrap_or(false) =>
        {
            crate::io::ConfigenFormat::Toml
        }
        _ => crate::io::ConfigenFormat::Json,
    };

    // 先 dispatch 解析器;失败时统一构造告警并走默认 schema,与原行为一致.
    let parse_result: std::result::Result<ConfigSchema, String> = match format {
        crate::io::ConfigenFormat::Json => serde_json::from_str(raw).map_err(|e| format!("{e}")),
        crate::io::ConfigenFormat::Toml => {
            toml::from_str::<ConfigSchema>(raw).map_err(|e| format!("{e}"))
        }
    };
    let mut schema: ConfigSchema = match parse_result {
        Ok(s) => s,
        Err(detail) => {
            info!("schema 解析失败: {detail},使用内置默认");
            let warning = SchemaLoadWarning {
                kind: SchemaLoadWarningKind::Parse,
                path: source_path.map(|p| p.to_path_buf()),
                detail,
            };
            return (default_schema(), vec![warning]);
        }
    };
    schema.window = Some(validate_window(schema.window));
    schema.output = validate_output(schema.output);
    let mut output_format_warning = schema.output.as_ref().and_then(output_format_path_warning);
    schema.post_save = validate_post_save(schema.post_save);
    schema.repaint_interval_ms = validate_repaint_interval(schema.repaint_interval_ms);
    schema.configs.retain(|item| match validate_item(item) {
        Ok(()) => true,
        Err(err) => {
            info!("丢弃非法配置项: key={:?} 原因:{err}", item.key);
            false
        }
    });
    // 归一化每个保留 item 的 actions(空 label / 空 commands 静默丢弃,timeout clamp 到默认)
    for item in &mut schema.configs {
        item.actions = validate_actions(item.actions.take());
        // 数字字段 default 越界时静默 clamp 到 [min, max] 范围内,
        // 避免渲染期 DragValue 一直显示越界值.
        if let Some(corrected) = item.clamped_default() {
            info!(
                "默认 schema 中 default 越界: key={} {} → {}",
                item.key, item.default, corrected
            );
            if matches!(item.r#type, ConfigType::Integer) {
                item.default = serde_json::json!(corrected as i64);
            } else {
                item.default = serde_json::json!(corrected);
            }
        }
    }
    // 路径结构校验:任何冲突都让整个 schema 加载失败,回到内置默认并弹告警.
    // 单项非法已经在上面 retain 阶段丢弃,这里只看整体结构.
    if let Err(err) = validate_config_paths(&schema.configs) {
        let detail = format!("{err}");
        info!("schema 配置路径结构非法: {detail},使用内置默认");
        let warning = SchemaLoadWarning {
            kind: SchemaLoadWarningKind::PathConflict,
            path: source_path.map(|p| p.to_path_buf()),
            detail,
        };
        return (default_schema(), vec![warning]);
    }
    // 归一化 + 校验 groups:
    //   1) group.key 唯一
    //   2) items 各自走 validate_item + actions 归一化
    //   3) group 内 items 与顶层 configs 整体走 validate_config_paths(防止 group.items
    //      和顶层 configs 在路径上冲突)
    if let Some(groups) = schema.groups.as_mut() {
        let mut seen_group_keys: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        groups.retain(|g| seen_group_keys.insert(g.key.clone()));
        for g in groups.iter_mut() {
            g.items.retain(|item| match validate_item(item) {
                Ok(()) => true,
                Err(err) => {
                    info!(
                        "丢弃 group={} 内非法配置项: key={:?} 原因:{err}",
                        g.key, item.key
                    );
                    false
                }
            });
            for item in g.items.iter_mut() {
                item.actions = validate_actions(item.actions.take());
            }
        }
        // 收集 group 内所有 key,与顶层 configs 一起做路径冲突校验.
        let mut all_paths: Vec<ConfigItem> = schema.configs.clone();
        for g in groups.iter() {
            all_paths.extend(g.items.iter().cloned());
        }
        if let Err(err) = validate_config_paths(&all_paths) {
            let detail = format!("{err}");
            info!("schema group/items 配置路径结构非法: {detail},使用内置默认");
            let warning = SchemaLoadWarning {
                kind: SchemaLoadWarningKind::PathConflict,
                path: source_path.map(|p| p.to_path_buf()),
                detail,
            };
            return (default_schema(), vec![warning]);
        }
    }
    let warnings = output_format_warning
        .take()
        .map(|detail| SchemaLoadWarning {
            kind: SchemaLoadWarningKind::FormatPathMismatch,
            path: source_path.map(|p| p.to_path_buf()),
            detail,
        })
        .into_iter()
        .collect();
    (schema, warnings)
}

/// 校验 key 唯一性
pub fn deduplicate_keys(schema: &mut ConfigSchema) {
    use std::collections::HashSet;
    let mut seen: HashSet<String> = HashSet::new();
    schema.configs.retain(|item| seen.insert(item.key.clone()));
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

    /// 解析边框色为 Color32.
    pub fn border_color_value(&self) -> Option<egui::Color32> {
        self.border_color.as_deref().and_then(parse_color)
    }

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
    /// hover 时的边框颜色(若有).
    pub fn hover_border_color_value(&self) -> Option<egui::Color32> {
        self.hover_border_color.as_deref().and_then(parse_color)
    }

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

    /// 把 prefix + label + suffix 拼接成完整 label 文本,带间隔空格.
    /// `prefix=None` / 空字符串 / 只含空白 → 不加前缀.
    pub fn composed_label(&self) -> String {
        let mut parts = Vec::new();
        if let Some(p) = self.prefix.as_deref() {
            let trimmed = p.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed.to_string());
            }
        }
        parts.push(self.label.clone());
        if let Some(s) = self.suffix.as_deref() {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed.to_string());
            }
        }
        parts.join(" ")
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

    /// description 文字色(hex / named color).
    pub fn description_color_value(&self) -> Option<egui::Color32> {
        self.description_color.as_deref().and_then(parse_color)
    }
    /// description 字号(pt).None → 走主题 small 字号(由调用方 .small() 处理).
    pub fn description_size_value(&self) -> Option<f32> {
        self.description_size.filter(|&s| s > 0.0)
    }
    /// prefix 文本颜色.
    pub fn prefix_color_value(&self) -> Option<egui::Color32> {
        self.prefix_color.as_deref().and_then(parse_color)
    }
    /// prefix 文本字号(pt).
    pub fn prefix_size_value(&self) -> Option<f32> {
        self.prefix_size.filter(|&s| s > 0.0)
    }
    /// suffix 文本颜色.
    pub fn suffix_color_value(&self) -> Option<egui::Color32> {
        self.suffix_color.as_deref().and_then(parse_color)
    }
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
    /// divider 颜色(若设置).
    pub fn divider_color_value(&self) -> Option<egui::Color32> {
        self.divider_color.as_deref().and_then(parse_color)
    }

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

/// `show_when` 条件的顶层包装.untagged enum 让 JSON 多种形态都被接受.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum ShowWhenSpec {
    /// 单条:`{ "key": "x", "equals": true }` — 等价于 AND([..]).
    Single(ShowWhenClause),
    /// 复合:`{ "all": [...] }` 或 `{ "any": [...] }`.
    Compound(ShowWhenCompound),
}

/// `show_when` 多条件容器.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum ShowWhenCompound {
    /// AND:全部子条件满足时显示.
    All { all: Vec<ShowWhenClause> },
    /// OR:任一子条件满足时显示.
    Any { any: Vec<ShowWhenClause> },
}

/// 单条 `show_when` 子条件:`state[key]` 强类型等于 `equals` 时成立.
/// `equals` 支持任何 JSON 值(bool / number / string / null / array / object).
/// 比较时严格 JSON 值匹配(`serde_json::Value::eq`),不支持模糊匹配.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShowWhenClause {
    pub key: String,
    pub equals: serde_json::Value,
}

/// 把 [`ShowWhenSpec`] 在 `state` 上 evaluate;返回 true → 字段应该渲染.
///
/// 规则:
/// - `None` → true(没有 show_when 时永远显示).
/// - `Single(c)` → state[c.key] == c.equals.
/// - `Compound::All { all }` → 所有 clause 满足.
/// - `Compound::Any { any }` → 任一 clause 满足.
/// - state 中不存在的 key → 视为 JSON `Null`,与 `equals` 是 `null` 时匹配.
pub fn evaluate_show_when(spec: Option<&ShowWhenSpec>, state: &crate::state::AppState) -> bool {
    let Some(spec) = spec else {
        return true;
    };
    let clause_match = |c: &ShowWhenClause| -> bool {
        state
            .get(&c.key)
            .map(|v| v == &c.equals)
            .unwrap_or_else(|| {
                // 不存在的 key 视为 Null;只有 equals 严格是 null 时才匹配.
                c.equals.is_null()
            })
    };
    match spec {
        ShowWhenSpec::Single(c) => clause_match(c),
        ShowWhenSpec::Compound(ShowWhenCompound::All { all }) => all.iter().all(clause_match),
        ShowWhenSpec::Compound(ShowWhenCompound::Any { any }) => any.iter().any(clause_match),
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

/// 把 `value` 按 `format` 格式化,返回 "人类可读" 展示字符串.
/// 用于在 DragValue 旁加 hint label.不会改变 output 文件的值.
/// - `format = Raw` → 直接原值显示(整数无小数点;浮点保留最少必要精度).
/// - `Bytes` / `SiBytes` → `5.0 MB` / `1.5 MB` 等(KB/MB/GB/TB 自动升级).
/// - `DurationSeconds` / `DurationMs` → `1h30m15s` / `45ms`.
/// - `Percentage` → `50%`.
/// - `Seconds` → `1:30:45`(整数秒,时:分:秒).
/// - `Hex` → `0xFF` / `-0x1`.
pub fn number_format_display(value: f64, format: NumberFormat) -> String {
    use NumberFormat::*;
    match format {
        Raw => {
            if value == (value as i64) as f64 && value.abs() < 1e18 {
                format!("{}", value as i64)
            } else {
                let s = format!("{:.6}", value);
                let trimmed = s.trim_end_matches('0').trim_end_matches('.');
                if trimmed.is_empty() || trimmed == "-" {
                    "0".to_string()
                } else {
                    trimmed.to_string()
                }
            }
        }
        Hex => {
            let v = value as i64;
            if v < 0 {
                format!("-0x{:X}", (-v) as u64)
            } else {
                format!("0x{:X}", v as u64)
            }
        }
        Bytes => format_bytes(value, 1024.0),
        SiBytes => format_bytes(value, 1000.0),
        DurationSeconds => format_duration_secs(value),
        DurationMs => format_duration_secs(value / 1000.0),
        Percentage => {
            // 整数时去掉 .0;非整数保留 1 位.
            if value == (value as i64) as f64 {
                format!("{}%", value as i64)
            } else {
                format!("{:.1}%", value)
            }
        }
        Seconds => format_seconds_hms(value),
    }
}

/// Bytes / SiBytes 共用:按 `base`(1024 或 1000)切分到合适的单位.
fn format_bytes(value: f64, base: f64) -> String {
    if !value.is_finite() {
        return "n/a".into();
    }
    let abs = value.abs();
    let sign = if value < 0.0 { "-" } else { "" };
    let (n, unit) = if abs < base {
        (value, "B")
    } else {
        let kb = base;
        let mb = base * base;
        let gb = base * base * base;
        let tb = base * base * base * base;
        if abs < mb {
            (value / kb, "KB")
        } else if abs < gb {
            (value / mb, "MB")
        } else if abs < tb {
            (value / gb, "GB")
        } else {
            (value / tb, "TB")
        }
    };
    // 智能精度:接近整数 → 0 位小数;>= 100 → 1 位;>= 10 → 2 位;否则 2 位.
    let abs_n = n.abs();
    let formatted = if (n - n.round()).abs() < 0.005 {
        format!("{}", n.round() as i64)
    } else if abs_n >= 100.0 {
        format!("{:.1}", n)
    } else {
        format!("{:.2}", n)
    };
    format!("{}{} {}", sign, formatted, unit)
}

/// DurationSeconds / DurationMs 共用:把秒数分段为 XhYmZs / XmY.Ys / Ys / Xms.
fn format_duration_secs(value: f64) -> String {
    if !value.is_finite() {
        return "n/a".into();
    }
    let secs = value.max(0.0);
    let total_ms = (secs.fract() * 1000.0).round() as u64;
    let total_s = secs as u64;
    let h = total_s / 3600;
    let m = (total_s % 3600) / 60;
    let s = total_s % 60;
    if h > 0 {
        if total_ms == 0 {
            return format!("{}h{}m{}s", h, m, s);
        }
        return format!("{}h{}m{}.{:03}s", h, m, s, total_ms);
    }
    if m > 0 {
        if total_ms == 0 {
            return format!("{}m{}s", m, s);
        }
        return format!("{}m{}.{:03}s", m, s, total_ms);
    }
    if total_ms > 0 {
        if secs < 0.001 {
            // 不足 1ms:向上取整到 1ms 显示.
            return format!("{}ms", total_ms.max(1));
        }
        return format!("{}.{:03}s", s, total_ms);
    }
    format!("{}s", s)
}

/// Seconds: 整数秒数格式化为 X:YY:ZZ;小时为 0 时简化为 M:SS.
fn format_seconds_hms(value: f64) -> String {
    if !value.is_finite() || value < 0.0 {
        return "0:00".into();
    }
    let total = value as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, s)
    } else {
        format!("{}:{:02}", m, s)
    }
}

/// preset 解析结果.见 [`ConfigItem::preset_kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresetKind {
    /// 不应用预设(细粒度属性优先).
    #[default]
    None,
    /// 浅背景 + 1px 边框 + 圆角 4 + padding + margin.
    Card,
    /// 仅 padding,不画边框/背景.
    Flat,
    /// 1px 底边线 + 紧凑 padding.
    Underlined,
    /// 1px 灰边框 + 圆角 4 + padding.
    Bordered,
    /// 不加任何容器,只调 margin.
    Minimal,
    /// 完全透明,无任何装饰,仅在 margin 上加一点点间距.用于"幽灵"占位项.
    Ghost,
    /// 大圆角胶囊样式:12px 圆角 + padding(12, 8, 12, 8) + margin(4, 4).
    /// 适合"开关 / 单选按钮"类视觉.
    Pill,
    /// 粗边框样式:2px 灰边框 + 圆角 4 + padding(10, 6, 10, 6).
    /// 比 `bordered` 更"厚重".
    Outlined,
    /// "重点卡片":浅色背景 + 左侧 4px 色条(默认 `#E69500`) + padding(12, 8, 12, 8) +
    /// margin(6, 6).适合"需要一眼被注意"的关键字段.
    /// 注意:此预设会同时给一个默认的 accent 色,如需其他颜色,
    /// 细粒度 `accent` 字段会自动覆盖预设值.
    Accented,
}

impl PresetKind {
    /// 与 [`ConfigItem::preset_kind`] 对照:已知预设字符串(小写).
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Card => "card",
            Self::Flat => "flat",
            Self::Underlined => "underlined",
            Self::Bordered => "bordered",
            Self::Minimal => "minimal",
            Self::Ghost => "ghost",
            Self::Pill => "pill",
            Self::Outlined => "outlined",
            Self::Accented => "accented",
        }
    }
}

/// 行间分隔线位置.
/// 序列化仅输出小写字符串 `"above"` / `"below"`,反序列化宽容接受 `true` / `"above"` / `"below"`.
/// `false` / 空字符串 / 数字等不合规输入会触发 serde 错误,由上层 schema 解析静默丢弃.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DividerKind {
    /// 在字段上方画分隔线(`true` / `"above"`).
    Above,
    /// 在字段下方画分隔线(`"below"`).
    Below,
}

impl serde::Serialize for DividerKind {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match self {
            Self::Above => "above",
            Self::Below => "below",
        })
    }
}

impl<'de> serde::Deserialize<'de> for DividerKind {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::{self, Visitor};
        use std::fmt;
        struct DividerVisitor;
        impl<'de> Visitor<'de> for DividerVisitor {
            type Value = DividerKind;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("`true` / `above` / `below`")
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                if v {
                    Ok(DividerKind::Above)
                } else {
                    Err(E::custom("divider: false 等同于不画,直接省略字段"))
                }
            }
            fn visit_str<E: de::Error>(self, s: &str) -> Result<Self::Value, E> {
                match s.trim().to_ascii_lowercase().as_str() {
                    "above" | "true" | "yes" | "1" => Ok(DividerKind::Above),
                    "below" => Ok(DividerKind::Below),
                    other => Err(E::custom(format!("divider 未知值:{other}"))),
                }
            }
        }
        d.deserialize_any(DividerVisitor)
    }
}

/// 行间分隔线的视觉样式.见 [`ConfigItem::divider_style`].
///
/// 与 [`DividerKind`] 不同:本枚举只控制"长什么样",不影响"画在哪".
/// 字符串宽容接受 `"solid"` / `"dashed"` / `"thick"` / `"double"` / `"dotted"`,
/// 非法值静默回退到 [`DividerStyleKind::Solid`](等价 None).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DividerStyleKind {
    /// 实线 1 px(默认).
    #[default]
    Solid,
    /// 虚线(4 px 实 + 4 px 空交替).
    Dashed,
    /// 加粗实线 3 px.
    Thick,
    /// 双线(两条 1 px 实线,中间 2 px 间隔).
    Double,
    /// 点线(2 px 实 + 3 px 空交替).
    Dotted,
}

impl DividerStyleKind {
    /// 字符串表示(小写),与 [ConfigItem::divider_style] 反序列化输入对齐.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Dashed => "dashed",
            Self::Thick => "thick",
            Self::Double => "double",
            Self::Dotted => "dotted",
        }
    }

    /// 该样式对应的"默认"像素宽度.
    /// - `Solid` → 1 px(主题 separator 默认)
    /// - `Thick` → 3 px(加粗实线)
    /// - `Double` → 1 px(双线中单条实线的宽度;两条之间的间隔固定 2 px)
    /// - `Dashed` / `Dotted` → 1 px(虚线本身的"笔触"宽度)
    pub fn default_width(&self) -> f32 {
        match self {
            Self::Solid => 1.0,
            Self::Dashed => 1.0,
            Self::Dotted => 1.0,
            Self::Thick => 3.0,
            Self::Double => 1.0,
        }
    }
}

/// 计算 divider 最终宽度:先看字段级 [ConfigItem::divider_width_value],
/// 否则用 [DividerStyleKind::default_width] 推导.整个结果限定为 `> 0.0`.
pub fn resolve_divider_width(explicit: Option<f32>, style: DividerStyleKind) -> f32 {
    explicit
        .filter(|&w| w > 0.0)
        .unwrap_or_else(|| style.default_width())
        .max(0.5)
}

/// 解析颜色字符串为 egui::Color32.
/// - hex "#RRGGBB" / "#RGB" / 不带 # 的 hex
/// - named: red / green / blue / yellow / orange / purple / gray / black / white
pub fn parse_color(s: &str) -> Option<egui::Color32> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    // 命名色:用 eq_ignore_ascii_case 避免 to_ascii_lowercase 每次分配新 String.
    if s.eq_ignore_ascii_case("red") {
        return Some(egui::Color32::from_rgb(220, 80, 80));
    }
    if s.eq_ignore_ascii_case("green") {
        return Some(egui::Color32::from_rgb(80, 180, 80));
    }
    if s.eq_ignore_ascii_case("blue") {
        return Some(egui::Color32::from_rgb(80, 140, 220));
    }
    if s.eq_ignore_ascii_case("yellow") {
        return Some(egui::Color32::from_rgb(220, 200, 60));
    }
    if s.eq_ignore_ascii_case("orange") {
        return Some(egui::Color32::from_rgb(230, 150, 50));
    }
    if s.eq_ignore_ascii_case("purple") {
        return Some(egui::Color32::from_rgb(160, 90, 200));
    }
    if s.eq_ignore_ascii_case("gray") || s.eq_ignore_ascii_case("grey") {
        return Some(egui::Color32::from_rgb(140, 140, 140));
    }
    if s.eq_ignore_ascii_case("black") {
        return Some(egui::Color32::BLACK);
    }
    if s.eq_ignore_ascii_case("white") {
        return Some(egui::Color32::WHITE);
    }
    // hex
    let hex = s.strip_prefix('#').unwrap_or(s);
    let parse_byte = |pair: &str| u8::from_str_radix(pair, 16).ok();
    let bytes = match hex.len() {
        3 => {
            // #RGB → #RRGGBB
            let mut chars = hex.chars();
            let r = chars.next()?.to_digit(16)?;
            let g = chars.next()?.to_digit(16)?;
            let b = chars.next()?.to_digit(16)?;
            Some((r as u8 * 17, g as u8 * 17, b as u8 * 17))
        }
        6 => {
            let r = parse_byte(&hex[0..2])?;
            let g = parse_byte(&hex[2..4])?;
            let b = parse_byte(&hex[4..6])?;
            Some((r, g, b))
        }
        _ => None,
    }?;
    Some(egui::Color32::from_rgb(bytes.0, bytes.1, bytes.2))
}

// =============================================================================
// Manifest: 一个 Configen 实例管理多个 schema 的注册表.
// =============================================================================

/// Schema 在 manifest 里的稳定标识符;不依赖文件路径,避免用户移动文件后失效.
pub type SchemaId = String;

/// 当前 manifest 文件格式版本.读取到不识别的 version → io 层拒绝并告警.
pub const MANIFEST_VERSION: u32 = 1;

/// 默认 manifest 路径查找(跟 schema 的 4 级对称):
/// 1. `$CONFIGEN_MANIFEST` 2. `<cwd>/manifest.json` 3. `<exe_dir>/manifest.json` 4. `~/configen/manifest.json`
///    写到"读到哪的路径",全未找到不创建,直接走 legacy 单 schema 模式.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ManifestEntry {
    /// 稳定 id,用于 sessions / open_tabs 的键.
    pub id: SchemaId,
    /// 侧边栏 / tab 显示名.
    pub name: String,
    /// 实际 schema.json 的绝对或相对路径(读取时按需展开 ~ ).
    pub path: PathBuf,
    /// 可选图标路径(相对或绝对),None → 用默认图标.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<PathBuf>,
}

/// 多 schema 注册表.
/// 顺序即用户在 UI 看到的列表顺序;新增 append,删除不重排.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Manifest {
    /// manifest 格式版本号;与 [`MANIFEST_VERSION`] 不一致 → 拒绝.
    #[serde(default = "default_manifest_version")]
    pub version: u32,
    /// 所有声明的 schema,顺序与文件一致.
    #[serde(default)]
    pub schemas: Vec<ManifestEntry>,
    /// 锁定 manifest 编辑:true → UI 禁用侧边栏的 `+` 按钮 / 右键菜单
    /// "从 manifest 移除"(连同 separator 一起隐藏). 仍然允许 schema 重载 /
    /// tab 切换与关闭(属于运行时状态,不属于 manifest 内容改动).
    /// 缺省 false → 老用户行为不变. 顶层开关,不是 per-entry.
    #[serde(default)]
    pub lock_edits: bool,
    /// 工作区标题覆盖:`Some("xxx")` 时所有 session 的窗口标题、heading 用此值;
    /// `None` → 走激活 session 的 schema.title,与 legacy 模式行为一致.
    /// 与 `lock_edits` / `theme` / `repaint_interval_ms` 一样以 manifest 字段写出,
    /// 缺省时 `#[serde(default)]` 自动补 None,旧 manifest 文件不需要重写.
    #[serde(default)]
    pub title: Option<String>,
    /// UI 主题覆盖:深色白名单 `"dark"` / `"night"`,浅色 `"light"` 或未识别字符串一律浅色.
    /// `Some(_)` 时所有 session 用此主题;`None` → 走 schema.theme.
    #[serde(default)]
    pub theme: Option<String>,
    /// 固定重绘心跳覆盖:`Some(ms)` → 所有 session 用此间隔(ms);`None` → 走 schema.repaint_interval_ms.
    /// 范围 [1, MAX_REPAINT_INTERVAL_MS];越界值在 helper 里被静默忽略.
    #[serde(default)]
    pub repaint_interval_ms: Option<u64>,
    /// 工作区级字体配置覆盖:`Some(_)` → 所有 session 用此 font 配置,无视 schema.font.
    /// `None` → 走首个 active session 的 schema.font,都没有则维持 CJK fallback.
    /// 与 `title` / `theme` / `repaint_interval_ms` 同样的工作区级覆盖语义.
    #[serde(default)]
    pub font: Option<FontConfig>,
}

fn default_manifest_version() -> u32 {
    MANIFEST_VERSION
}

impl Manifest {
    /// 空 manifest(legacy 启动用).
    pub fn empty() -> Self {
        Self {
            version: MANIFEST_VERSION,
            schemas: Vec::new(),
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,
        }
    }

    /// 是否允许在软件内修改 manifest(schema 列表的添加 / 移除).
    /// 当 [`Manifest::lock_edits`] 为 true 时返回 false,UI 应禁用相关入口.
    pub fn edits_allowed(&self) -> bool {
        !self.lock_edits
    }

    /// 按 id 查找 entry;O(n) 但 n 通常很小.
    pub fn find(&self, id: &str) -> Option<&ManifestEntry> {
        self.schemas.iter().find(|e| e.id == id)
    }

    /// 找下一个相邻 id(右侧优先,其次左侧);用于关闭 active tab 时回退目标.
    pub fn next_after(&self, id: &str) -> Option<&SchemaId> {
        let pos = self.schemas.iter().position(|e| e.id == id)?;
        if pos + 1 < self.schemas.len() {
            Some(&self.schemas[pos + 1].id)
        } else if pos > 0 {
            Some(&self.schemas[pos - 1].id)
        } else {
            None
        }
    }

    /// 按 id 计算稳定派生 id:使用 schema 文件路径哈希 + 名称,重复时追加序号.
    /// 嵌入 schema 里 `"id"` 字段优先(允许用户自定义稳定标识).
    pub fn derive_id(path: &Path, name: Option<&str>) -> SchemaId {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut h = DefaultHasher::new();
        path.hash(&mut h);
        let raw = format!("{:x}", h.finish());
        // 用前 8 位十六进制足够避免冲突,加上 human-readable 名称便于调试.
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("schema");
        let n = name.unwrap_or(stem);
        let sanitized_n = sanitize_id(n);
        // combine 后整串只含 [A-Za-z0-9_-](hex 段和分隔符都是 ASCII),所以可以省去
        // 第二次 sanitize_id.直接 push 避免中间 format! 的额外分配.
        let mut out = String::with_capacity(sanitized_n.len() + 1 + 8);
        out.push_str(&sanitized_n);
        out.push('-');
        out.push_str(&raw[..8]);
        out
    }

    /// 去重 id:同 id 已存在时追加 "-2" / "-3" …
    pub fn unique_id(&self, base: &str) -> SchemaId {
        if !self.schemas.iter().any(|e| e.id == base) {
            return base.to_string();
        }
        let mut i = 2usize;
        loop {
            let cand = format!("{base}-{i}");
            if !self.schemas.iter().any(|e| e.id == cand) {
                return cand;
            }
            i += 1;
        }
    }
}

/// id 仅允许 `[A-Za-z0-9_-]`,把空格和路径分隔符替换成 `-`,去掉首尾 `-_`.
fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    // 找首个非 -/_ 字符位置,作为修剪起点.
    // out 内只有 ASCII,所以 byte 索引 = char 索引.
    let start = out
        .find(|c: char| c != '-' && c != '_')
        .unwrap_or(out.len());
    let end = out
        .rfind(|c: char| c != '-' && c != '_')
        .map(|i| i + 1)
        .unwrap_or(0);
    // 原地 drain + truncate,避免 trim_matches().to_string() 多一次分配.
    let _ = out.drain(..start);
    out.truncate(end);
    if out.is_empty() {
        "schema".to_string()
    } else {
        out
    }
}

/// 解析错误:manifest 反序列化失败 / version 不匹配 / 致命 IO.
/// 每个 variant 都带 `path`,以便错误信息能明确指出是哪个文件出问题
/// (用户机器上可能同时存在多个 manifest 候选).
#[derive(Debug, Clone, Error)]
pub enum ManifestError {
    #[error("manifest ({path}) 版本 {found} 与期望 {expected} 不一致")]
    VersionMismatch {
        found: u32,
        expected: u32,
        path: PathBuf,
    },
    #[error("manifest ({path}) 解析失败:{detail}")]
    Parse { path: PathBuf, detail: String },
    #[error("manifest ({path}) IO 失败:{detail}")]
    Io { path: PathBuf, detail: String },
}

impl ManifestError {
    /// 出错的 manifest 文件路径.
    pub fn path(&self) -> &std::path::Path {
        match self {
            ManifestError::VersionMismatch { path, .. } => path,
            ManifestError::Parse { path, .. } => path,
            ManifestError::Io { path, .. } => path,
        }
    }

    /// 给 UI 用的简短描述(<= 1 行).
    pub fn short(&self) -> String {
        let p = self.path().display().to_string();
        match self {
            ManifestError::VersionMismatch {
                found, expected, ..
            } => {
                format!("manifest ({p}) 版本不匹配:{found} (期望 {expected})")
            }
            ManifestError::Parse { detail, .. } => {
                format!("manifest ({p}) 解析失败:{detail}")
            }
            ManifestError::Io { detail, .. } => {
                format!("manifest ({p}) IO 失败:{detail}")
            }
        }
    }
}

/// 启动期按 id 索引 active sessions 的便利 alias.
pub type SessionMap<V> = IndexMap<SchemaId, V>;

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
        assert_eq!(default.window, example.window, "window 不一致");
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
            |s: &ConfigSchema| crate::schema::ui_hide_open_button(s),
            |s: &ConfigSchema| crate::schema::ui_hide_schema_path(s),
            |s: &ConfigSchema| crate::schema::ui_hide_output_path(s),
            |s: &ConfigSchema| crate::schema::ui_hide_show_in_finder_button(s),
            |s: &ConfigSchema| crate::schema::ui_hide_menu_bar(s),
        ] {
            assert_eq!(f(&default), f(&example), "ui hide 行为不一致");
        }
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
    fn composed_label_concatenates_prefix_label_suffix_with_spaces() {
        let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(true));
        item.prefix = Some("[!]".into());
        item.suffix = Some("(只读)".into());
        assert_eq!(item.composed_label(), "[!] K (只读)");
    }

    #[test]
    fn composed_label_skips_empty_or_whitespace_only_parts() {
        let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(true));
        item.prefix = Some("   ".into());
        item.suffix = Some(String::new());
        assert_eq!(item.composed_label(), "K");
    }

    #[test]
    fn composed_label_uses_label_only_when_no_prefix_or_suffix() {
        let item = ConfigItem::new("k", "My Key", ConfigType::Boolean, json!(true));
        assert_eq!(item.composed_label(), "My Key");
    }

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
            configs: vec![],
            groups: Some(vec![g]),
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
