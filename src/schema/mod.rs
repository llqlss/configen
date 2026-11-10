use crate::info;
use crate::schema::spacing::SpacingScale;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

// 内部模块 — 见各子文件.重新导出保持 `use configen::schema::XXX` 路径不变.
pub mod action;
pub mod config_item;
pub mod contrast;
pub mod defaults;
pub mod font;
pub mod format;
pub mod log_config;
pub mod manifest;
pub mod meta;
pub mod motion;
pub mod output;
pub mod parse;
pub mod pattern;
pub mod search;
pub mod show_when;
pub mod spacing;
pub mod style;
pub mod test_case;
pub mod theme;
pub mod validate;
pub mod view;
// 把 ConfigItem 相关 enum (AccentPosition / Emphasis / AlignKind / ...) 提到 schema 顶层,
// 保持 `crate::schema::AccentPosition` 路径不变 — 见 config_item/enums.rs 注释.
// 把 schema → view 的纯函数也提到 schema 顶层,保持 `crate::schema::compute_item_views` 路径不变.
// 把样式预设 / 默认值常量提到 schema 顶层,保持 `crate::schema::DEFAULT_ACCENT_WIDTH` 等路径不变
// — 见 defaults.rs 注释.
// 把统一 action 抽象 (ActionSpec / ActionTrigger / ActionPolicy / ActionContext / ActionWhen)
// 提到 schema 顶层 — 见 action/mod.rs 注释.注意 ItemAction / PostSaveConfig / ShellCommand
// 的**类型定义仍留在本文件**(它们是稳定公开 API 且被大量 struct 字面量构造),
// action 模块只负责把它们归一化进 ActionSpec.
pub use action::*;
pub use config_item::enums::*;
pub use config_item::visibility::rendered_keys;
pub use contrast::*;
pub use defaults::*;
pub use font::*;
pub use format::*;
pub use log_config::*;
pub use manifest::*;
pub use motion::*;
pub use output::*;
pub use parse::*;
pub use pattern::*;
pub use search::*;
pub use show_when::*;
pub use style::*;
pub use theme::*;
pub use validate::*;
pub use view::*;

/// 给 [`ConfigItem`] / [`ConfigGroup`] 同时生成 10 个共享的样式 / preset 访问器.
///
/// 两者字段名 + 语义一致(都是 `Option<String>` → 派生类型);Round 6 god file 拆分时
/// 把原本的 `impl_color_value_getter!` macro 删了,留下 20 段手写重复(10 访问器 ×
/// 2 struct,body 完全一致,仅 `self` 类型不同).重新引入 macro 保证 body 单一来源
/// —— 改一处同时改两个类型,杜绝 drift.
///
/// 调用点需要 `parse_color` / `DEFAULT_ACCENT_WIDTH` / `WidthStrategy` / `PresetKind`
/// 在 scope(schema 顶层都通过 `pub use *` 暴露,自然满足).
macro_rules! impl_shared_style_accessors {
    ($T:ty) => {
        impl $T {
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
            /// 左侧色条宽度. 缺省走 [`DEFAULT_ACCENT_WIDTH`].
            pub fn accent_width(&self) -> f32 {
                self.accent_width
                    .filter(|&w| w > 0.0)
                    .unwrap_or(DEFAULT_ACCENT_WIDTH)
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
        }
    };
}
pub(crate) use impl_shared_style_accessors;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConfigType {
    #[default]
    Boolean,
    StringEnum,
    Number,
    Integer,
    String,
    /// 颜色值.`default` 是颜色字符串(hex 或颜色名),落盘为规范化后的 `#RRGGBB`.
    /// 设 `alpha = true` 后落盘为 `#RRGGBBAA`.
    Color,
    /// 文件 / 目录路径.`default` 是字符串,落盘原样保留(不展开 `~`、不转绝对路径).
    /// `path_kind` 决定「浏览…」按钮打开哪种原生对话框.
    Path,
    /// 多选枚举.`default` 是字符串数组,每个元素必须在 `options` 中且不重复;
    /// 落盘为字符串数组,顺序恒与 `options` 一致(而不是点击顺序).
    MultiEnum,
    /// 字符串列表.`default` 是字符串数组,元素不受任何候选表约束;
    /// 落盘顺序即用户看到的顺序(只支持增删,不支持拖动排序).
    StringList,
    /// 字符串键值对.`default` 是 JSON 对象,键与值都必须是字符串;
    /// 落盘顺序即用户看到的顺序(serde_json 开了 `preserve_order`).
    KeyValue,
    /// 可编辑下拉:文本框 + 候选列表.`options` 可以是任意字符串(不做候选校验),
    /// 用户也能输入不在候选里的值 —— 与 `string_enum` 的区别正在于此.
    Combo,
    /// 日期.`default` 是 `YYYY-MM-DD` 字符串,落盘原样保留同一格式.
    /// 渲染走 `egui_extras::DatePickerButton`(年 / 月下拉 + 日历网格).
    ///
    /// 存字符串而不是某种日期对象:schema 与 output 都是给人读的文本,
    /// `"2027-01-01"` 比一个序列化后的结构体自解释得多,`git diff` 也干净.
    Date,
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
    /// 自定义 hover tooltip 文案.为 None 时沿用默认"key: `<key>`".
    /// 设置空字符串 → 关闭 hover 提示.
    #[serde(default)]
    pub tooltip: Option<String>,
    /// 控件是否灰显.为 true 时控件仍渲染但用户不能改值(语义对齐 egui::Ui::disable).
    /// 默认 false.
    #[serde(default)]
    pub disabled: bool,
    /// 字段灰显时 hover 显示的说明.缺省 → "此字段已锁定,不可编辑".
    /// 设空字符串 → 关闭这条 hover(与 `tooltip` 同款约定).
    ///
    /// 只在 `disabled = true` 时生效 —— 字段可编辑时它不出现,否则
    /// 「有时能用有时不能用」会让人困惑.
    #[serde(default)]
    pub disabled_tooltip: Option<String>,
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
    /// label 前缀文本.常用于 `[!]` / `[实验]` / `[必填]` 等视觉标记.
    /// 与 label 之间留 1 个空格(若 prefix 不为空).None → 无前缀.
    ///
    /// **别拿 emoji 当标记**:缺字形由系统字体兜底,能不能画出彩色 emoji 取决于
    /// 目标机器装了什么字体,换个平台就可能变成空心方框.ASCII 与中文标点安全;
    /// 已验证可用的符号见 `fonts::tests::ui_icon_glyphs_exist`.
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
    ///   分隔线颜色 / 宽度可在 `ItemResolvedStyle::divider_color` / `divider_width` 上覆盖,但目前走主题默认,只在用户希望"清晰分组"时用.
    #[serde(default, deserialize_with = "format::deserialize_divider")]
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
    /// `type: "boolean"` 专用:勾选框还是开关.
    ///
    /// - `None` 或 `"checkbox"` → egui 的 Checkbox(历史行为,默认)
    /// - `"switch"`(别名 `"toggle"`)→ iOS 风格的滑动开关
    ///
    /// 两者落盘的都是 JSON bool,**只改外观**.开关更贵在"开关状态一眼可辨",
    /// 适合 `enabled` / `auto_save` 这类"整个功能开不开"的总闸,
    /// 而勾选框在一列同类选项里更省纵向空间.
    ///
    /// 非法值静默回退 `checkbox`,由 `validate` 报出来.
    #[serde(default)]
    pub bool_widget: Option<String>,
    #[serde(default)]
    pub placeholder: Option<String>,
    #[serde(default)]
    pub pattern: Option<String>,
    #[serde(default)]
    pub choices_style: Option<String>,
    /// `type: "color"` 专用:是否让取色器显示 alpha 滑块,并把落盘值写成
    /// `#RRGGBBAA`.缺省 `false` → 只编辑 RGB,落盘 `#RRGGBB`.
    ///
    /// 落盘位数由本字段决定,而不是"看用户有没有动过 alpha" —— 否则同一个
    /// schema 会写出两种形状的值,下游解析要同时兼容.
    #[serde(default)]
    pub alpha: Option<bool>,
    /// 「浏览…」按钮打开哪种原生对话框:`"file"`(默认)/ `"directory"` / `"save_file"`.
    /// 非法值静默回退 `file`,由 `validate` 报出来.
    ///
    /// 适用于 `type: "path"`(整个字段一个路径)与 `type: "string_list"`
    /// (列表的每一行都是路径,行尾同样长出「选择…」按钮).
    #[serde(default)]
    pub path_kind: Option<String>,
    /// 文件对话框的扩展名过滤,逗号分隔(如 `"json,toml"`).
    /// 仅对 `file` / `save_file` 有意义;目录对话框忽略.
    #[serde(default)]
    pub path_filter: Option<String>,
    /// `type: "string"` 专用:把输入框渲染成掩码(密码)模式,并提供「显示 / 隐藏」切换.
    ///
    /// **只影响显示**:落盘仍是明文,不会被加密或遮蔽.它的作用是防肩窥,
    /// 不是保密 —— 要真保密请用 action 把值写进钥匙串.
    #[serde(default)]
    pub secret: Option<bool>,
    /// 用等宽字体渲染文本框内容.适用于 `string`(单行 / 多行)与 `string_list` 的每一行.
    ///
    /// 只改字体,不改内容与落盘格式 —— 给 JSON 片段、正则、路径这类"按字符对齐才有用"
    /// 的字段用.
    #[serde(default)]
    pub monospace: Option<bool>,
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
    /// 点击瞬间 toast 文案;None → "正在执行: `<label>`"
    #[serde(default)]
    pub pending_text: Option<String>,
    /// 点击瞬间 toast 背景色(hex / named color);None → [DEFAULT_PENDING_BACKGROUND]
    #[serde(default)]
    pub pending_background: Option<String>,
    /// 全部成功 toast 文案;None → "已完成: `<label>`"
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
    /// 确认弹窗的提示文本.None → "确认要执行: `<label>` 吗?"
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
//
// 共享样式常量(PRESET_* / DEFAULT_ACCENT_WIDTH / DEFAULT_PRESET_RADIUS /
// DEFAULT_PRESET_BORDER_WIDTH)见 [`defaults`];访问器由 [`impl_shared_style_accessors`]
// 统一生成,与 ConfigItem 共用同一 body 来源.
// =============================================================================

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

    /// 设置空状态展示文本.
    pub fn with_empty_message(mut self, value: impl Into<String>) -> Self {
        self.empty_message = Some(value.into());
        self
    }
    /// 设置容器说明文字.
    pub fn with_description(mut self, value: impl Into<String>) -> Self {
        self.description = Some(value.into());
        self
    }
    /// 设置容器背景色.
    pub fn with_background(mut self, value: impl Into<String>) -> Self {
        self.background = Some(value.into());
        self
    }
    /// 设置容器边框色.
    pub fn with_border_color(mut self, value: impl Into<String>) -> Self {
        self.border_color = Some(value.into());
        self
    }
    /// 设置样式预设 (card/flat/...).
    pub fn with_preset(mut self, value: impl Into<String>) -> Self {
        self.preset = Some(value.into());
        self
    }
    /// 设置左侧色条颜色.
    pub fn with_accent(mut self, value: impl Into<String>) -> Self {
        self.accent = Some(value.into());
        self
    }

    /// 设置容器边框宽度.
    pub fn with_border_width(mut self, value: f32) -> Self {
        self.border_width = Some(value);
        self
    }
    /// 设置容器圆角半径.
    pub fn with_radius(mut self, value: f32) -> Self {
        self.radius = Some(value);
        self
    }
    /// 设置左侧色条宽度.
    pub fn with_accent_width(mut self, value: f32) -> Self {
        self.accent_width = Some(value);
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

    // ============ 样式访问器(由 macro 统一生成,见 schema/mod.rs 顶部) ============
}

impl_shared_style_accessors!(ConfigGroup);

/// 启动期窗口设置:`width`/`height` 控制初始尺寸,其余 6 个字段控制行为与位置.
///
/// 字段缺失或非法时由 [`crate::schema::validate_window`] 静默回退默认值.
/// 详见 `docs/decisions/0004-window-extensions.md`.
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
    /// 窗口是否始终置顶.启动期通过 `ViewportBuilder::with_always_on_top`
    /// 交给 OS(egui 没有独立的 `AlwaysOnTop` 命令变体).
    pub always_on_top: bool,
    /// 启动期窗口位置预设.见 [`WindowPositionPreset`].
    /// 与 `x` / `y` 同时给出时,按需求以本字段为准,`x` / `y` 被忽略.
    /// 字符串不识别 → serde 静默归一为 `None`,由 [`crate::schema::validate_window`]
    /// 在既无 preset 又无坐标时回退 [`WindowPositionPreset::Center`].
    ///
    /// **字段级 `default` 不能省**(`#[serde(default)]` 标记在结构体上,缺字段时取的是
    /// [`WindowConfig::default`] 而不是 `Option::default`)—— 少了它,不写 `position`
    /// 的 schema 会拿到 `Some(Center)`,而 [`crate::schema::validate_window`] 里
    /// position 优先于坐标,于是 `x` / `y` **永远进不了坐标模式**:写了等于没写,
    /// 作者还只看到一句莫名其妙的「window 有越界值」.
    #[serde(default, deserialize_with = "deserialize_position_opt")]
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
    /// 直到所有命令执行完毕才解锁.默认 `false`(异步 fire-and-forget,界面不阻塞).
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

/// 一条 recipe 操作.多个操作在同一事务中校验,任一失败则整体不应用.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum RecipeOp {
    /// 批量设置字段.
    Set {
        set: std::collections::BTreeMap<String, serde_json::Value>,
    },
    /// 把字段重置为 schema 默认值.
    Reset { reset: Vec<String> },
    /// 翻转布尔字段.
    Toggle { toggle: Vec<String> },
    /// 从一个字段复制值到另一个字段.
    Copy { copy: RecipeCopy },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RecipeCopy {
    pub from: String,
    pub to: String,
}

/// 一组可复用的多字段操作.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Recipe {
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub ops: Vec<RecipeOp>,
}

/// 一组命名预设值.切换 profile 只覆盖它声明的 key,其余字段保持当前值.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    /// 菜单 / UI 上显示的名字;缺省用 map 的 key.
    #[serde(default)]
    pub label: Option<String>,
    /// key → 值.key 必须对应 schema 中已声明的字段.
    #[serde(default)]
    pub values: std::collections::BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ConfigSchema {
    /// 应用标题(heading + 窗口标题);缺省时使用 DEFAULT_TITLE
    #[serde(default)]
    pub title: Option<String>,
    /// 窗口几何.**文件里没写这一整段时保持 `None`** —— 那不是"用默认尺寸",而是
    /// "这一项不由 schema 管",启动时沿用上次会话的窗口几何(见
    /// `remember_ui_state`).写了这段(哪怕只写一个 `resizable`)就整段归 schema.
    ///
    /// 解析阶段**不要**把它归一化成 `Some(DEFAULT_WINDOW)`:那会把"没写"抹成
    /// "写了默认值",上面那条优先级就再也分不出来了.需要尺寸的消费方自己
    /// `validate_window(None)` 拿默认值.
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
    /// 统一 action 注册表:`[actions.<name>]` 表解析后的产物,名字 → [`ActionSpec`].
    ///
    /// 三种触发时机(click / save / load)共用同一套规格.旧写法
    /// `[post_save]` 与 `[[configs.actions]]` **不需要改**:parse 阶段会把它们
    /// 归一化后一并登记进来(见 `parse::build_action_book`),所以运行时
    /// **只有这一条执行路径**.
    ///
    /// 缺省 `None` → 旧 schema 行为逐位不变.
    #[serde(default)]
    pub actions: Option<ActionBook>,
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
    /// 4 个字段全部 `Option` + `#[serde(default)]`.
    /// 消费侧:`hover_ms` + `easing` 走字段级颜色 lerp(`src/ui.rs`);
    /// `focus_ms` 走侧边栏选中行高亮(`src/app/sidebar.rs`);
    /// `transition_ms` 写进 ctx 全局 `Style::animation_time`(`ConfigApp::apply_theme`),
    /// **缺省不覆盖 egui 内置的 0.2 s**.
    /// 详见 `docs/style-guide.md` §11.
    #[serde(default)]
    pub motion: Option<MotionConfig>,
    /// 命名预设值组.键是 profile 名,值为该组的值表.
    /// 缺省空表;不参与 output 写盘,只在用户显式切换时应用.
    #[serde(default)]
    pub profiles: std::collections::BTreeMap<String, Profile>,
    /// 命名 recipe:一组 set / reset / toggle / copy 操作.
    #[serde(default)]
    pub recipes: std::collections::BTreeMap<String, Recipe>,
    /// 可选的基础 schema 路径;子 schema 的字段 / configs / groups / profiles
    /// 按 key 覆盖基础 schema.相对路径按当前 schema 文件目录解析.
    #[serde(default)]
    pub extends: Option<std::path::PathBuf>,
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
    /// 本 schema 的 output 文件格式;没写 `output` 段时按 JSON.
    ///
    /// 单独成方法是因为读 / 写 / 监听三条路径都要它,而它们此前各自拼
    /// `schema.output.as_ref().map(|o| o.format).unwrap_or_default()`.其中一处
    /// 曾误写成 `OutputFormat::default()`(ROUND-3a BUG-1),TOML 的外部重载于是
    /// 永远走 JSON 解析 —— 收敛到一处就没法再只错一边.
    pub fn output_format(&self) -> crate::schema::OutputFormat {
        self.output.as_ref().map(|o| o.format).unwrap_or_default()
    }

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
    /// 重复 key(同一 key 出现在顶层 configs 与某 group.items)按 **group 版本赢**
    /// 归一化:顶层那一份被忽略,只有 group.items 内的那一份进入 values.这与
    /// `section_order` 的渲染优先级、以及 parse 阶段的路径校验去重方向一致 ——
    /// 三处必须取同一份,否则界面画的和 state / 落盘的不是同一个 item.
    pub fn all_items(&self) -> Vec<&ConfigItem> {
        use std::collections::HashSet;
        let mut out: Vec<&ConfigItem> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        // group.items 已声明的 key:顶层同 key 一律让位(group 赢).
        let grouped_keys: HashSet<&str> = self
            .groups
            .as_ref()
            .map(|gs| {
                gs.iter()
                    .flat_map(|g| g.items.iter().map(|i| i.key.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        // 1) 顶层 configs 中无 group 归属的项(已在 group.items 声明的跳过)
        for item in self.configs.iter().filter(|i| i.group.is_none()) {
            if grouped_keys.contains(item.key.as_str()) {
                continue;
            }
            if seen.insert(item.key.as_str()) {
                out.push(item);
            }
        }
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
            // 经 `validate_output` 而非直接构造:它内部做 `expand_tilde`.
            // 直接构造会让 `~/.config/...` 保持字面量,而 `io::write_output` 的
            // `create_dir_all` 不认 `~`,会在进程 cwd 下建出一个字面 `~` 目录.
            output: validate_output(Some(OutputConfig {
                path: PathBuf::from("~/.config/configen/example-output.json"),
                create_parents: true,
                save_mode: SaveMode::Auto,
                auto_save_interval_ms: Some(200),
                reload_policy: ReloadPolicy::None,
                format: OutputFormat::Json,
                history: false,
                history_limit: 20,
            })),
            theme: Some("light".to_string()),
            font: None,
            ui: None,
            profiles: Default::default(),
            recipes: Default::default(),
            extends: None,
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
            .with_text_width(640.0)
            .with_color("gray")
            .with_tooltip("复制后请妥善保管")
            .with_placeholder("sk-xxxxxxxxxxxxxxxx")
            .with_secret(true)
            .with_description("secret = true → 掩码显示,右侧「显示 / 隐藏」只是本屏预览,落盘仍是明文.")
            .with_pattern(r"^sk-[A-Za-z0-9_-]+$"),
            ConfigItem::new(
                "custom_template",
                "自定义模板",
                ConfigType::String,
                serde_json::json!(""),
            )
            .with_text_width(640.0)
            .with_multiline_rows(8)
            .with_monospace(true)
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
                "缓存大小",
                ConfigType::Integer,
                serde_json::json!(67108864),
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
            // 演示 color 控件:色块按钮 + hex 输入框共写一个值.
            ConfigItem::new(
                "theme.accent",
                "主题强调色",
                ConfigType::Color,
                serde_json::json!("#4A90E2"),
            )
            .with_description("点色块展开取色器,也可以直接在右边粘贴 #RRGGBB.")
            .with_text_width(90.0),
            // 演示 alpha = true:取色器多一个透明度滑块,落盘值多两位.
            ConfigItem::new(
                "theme.overlay",
                "遮罩色(含透明度)",
                ConfigType::Color,
                serde_json::json!("#00000080"),
            )
            .with_alpha(true)
            .with_description("alpha = true → 取色器带透明度滑块,落盘写成 #RRGGBBAA.")
            .with_text_width(100.0),
            // 演示 path 控件:save_file 类型 + 扩展名过滤.
            ConfigItem::new(
                "paths.export_file",
                "导出文件",
                ConfigType::Path,
                serde_json::json!("~/Documents/configen-export.json"),
            )
            .with_path_kind("save_file")
            .with_path_filter("json,toml")
            .with_description("path_kind=save_file 允许选不存在的文件;path_filter 限定可选扩展名.")
            .with_text_width(480.0),
            // 演示 multi_enum 控件:横向 toggle 标签,值为数组.
            ConfigItem::new(
                "features",
                "启用功能",
                ConfigType::MultiEnum,
                serde_json::json!(["editor", "preview"]),
            )
            .with_options(vec![
                "editor".into(),
                "search".into(),
                "preview".into(),
                "sync".into(),
            ])
            .with_description("点标签多选;落盘是数组,顺序恒与 options 一致.")
            .with_divider(crate::schema::DividerKind::Above),
            // 演示 string_list 控件:一行一条,可增删.
            ConfigItem::new(
                "allowed_hosts",
                "允许的主机",
                ConfigType::StringList,
                serde_json::json!(["localhost", "127.0.0.1"]),
            )
            .with_text_width(360.0)
            .with_description("一行一条,行尾「删除」,底部「+ 添加一项」;落盘是字符串数组.")
            .with_placeholder("example.com"),
            // 演示 string_list + path_kind:每一行都是路径,行尾多一个「选择目录…」.
            ConfigItem::new(
                "search_roots",
                "搜索根目录",
                ConfigType::StringList,
                serde_json::json!(["~/projects", "~/work"]),
            )
            .with_path_kind("directory")
            .with_monospace(true)
            .with_text_width(320.0)
            .with_description("path_kind = directory → 每行都能开目录选择器;monospace 让路径按字符对齐.")
            .with_divider(crate::schema::DividerKind::Above),
            // 演示 key_value 控件:一行一对键值.
            ConfigItem::new(
                "extra_env",
                "额外环境变量",
                ConfigType::KeyValue,
                serde_json::json!({"LANG": "zh_CN.UTF-8", "TZ": "Asia/Shanghai"}),
            )
            .with_description("一行一对;键不能为空、不能重复,值可以先留空.")
            .with_placeholder("/usr/local/bin"),
            // 演示 combo 控件:候选只是建议,也可以自己敲一个.
            ConfigItem::new(
                "timezone",
                "时区",
                ConfigType::Combo,
                serde_json::json!("Asia/Shanghai"),
            )
            .with_options(vec![
                "UTC".into(),
                "Asia/Shanghai".into(),
                "Asia/Tokyo".into(),
                "Europe/Berlin".into(),
            ])
            .with_description("候选只是建议:可以下拉挑,也可以直接敲一个不在列表里的时区.")
            .with_placeholder("America/New_York"),
            // 演示 date 控件:点开是年 / 月下拉 + 日历网格.
            ConfigItem::new(
                "license_expires_at",
                "许可证到期日",
                ConfigType::Date,
                serde_json::json!("2027-12-31"),
            )
            .with_description("落盘为 YYYY-MM-DD;合法日期由日历判定,写不出 2 月 30 日."),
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
                            ConfigType::Path,
                            serde_json::json!("~/.config/configen/cert.pem"),
                        )
                        .with_text_width(480.0)
                        .with_description("不写 path_kind 就是选文件;旁边的「选择文件…」开系统对话框."),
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
                            "缓存大小",
                            ConfigType::Integer,
                            serde_json::json!(67108864),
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
            actions: None,
        };

    // 内置配置与文件配置复用同一组归一化规则,保证路径展开和边界处理一致.
    // `window` 例外:没写就保持 `None`(= 交给上次会话的几何),见字段文档.
    schema.window = schema.window.map(|w| validate_window(Some(w)));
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
    let commands: Vec<ShellCommand> = action::filter_commands(cfg.commands);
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
///
/// `pub(crate)` 因为 `schema::action` 的 DSL 校验要复用同一份规则
/// (超时归一化的语义只有一处定义,避免两个副本各自漂移).
pub(crate) fn normalize_timeout_ms(ms: Option<u64>, default: u64, max: u64) -> u64 {
    match ms {
        Some(n) if (1..=max).contains(&n) => n,
        _ => default,
    }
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
        let commands: Vec<ShellCommand> = action::filter_commands(a.commands);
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
/// output 的显式格式与路径扩展名对不上.
///
/// 存结构而不是成品文本:`output_format_path_warning` 有两条消费者 —— 弹窗(要按界面
/// 语言渲染)和 `validate`(固定中文).渲染成字符串再交出去,两者只能满足一个.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatPathMismatch {
    /// 显式配置的格式,大写(`JSON` / `TOML`).
    pub format: &'static str,
    /// 路径上的扩展名,已小写化.
    pub extension: String,
}

impl FormatPathMismatch {
    pub fn render(&self, lang: crate::i18n::Lang) -> String {
        crate::i18n::t_fmt(
            lang,
            "warn.detail.format_mismatch",
            &[("format", self.format), ("extension", &self.extension)],
        )
    }
}

/// 检查显式输出格式与路径扩展名是否矛盾.返回提示但不改变配置.
pub fn output_format_path_warning(o: &OutputConfig) -> Option<FormatPathMismatch> {
    let extension = o.path.extension().and_then(|s| s.to_str())?;
    let extension = extension.to_ascii_lowercase();
    let expected = match o.format {
        OutputFormat::Json => "json",
        OutputFormat::Toml => "toml",
    };
    if (expected == "json" && extension == "toml") || (expected == "toml" && extension == "json") {
        Some(FormatPathMismatch {
            format: match o.format {
                OutputFormat::Json => "JSON",
                OutputFormat::Toml => "TOML",
            },
            extension,
        })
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
            history: cfg.history,
            history_limit: cfg.history_limit.clamp(1, 1000),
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
            |s: &ConfigSchema| crate::schema::ui_show(s, |u| u.show_modified_marker),
            |s: &ConfigSchema| crate::schema::ui_show(s, |u| u.remember_ui_state),
        ] {
            assert_eq!(f(&default), f(&example), "ui 开关行为不一致");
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
            }],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,

            log: None,
            ui: None,
        };
        let raw = serde_json::to_string(&m).unwrap();
        let back: Manifest = serde_json::from_str(&raw).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn duplicate_id_warning_is_not_fatal_but_others_are() {
        let dup = ManifestError::DuplicateId {
            path: PathBuf::from("/m.json"),
            id: "a".into(),
            renamed_to: "a-2".into(),
            extra: 0,
        };
        // 加载成功,manifest 照常生效 —— UI 弹窗据此选文案,不能报"已回退到单 schema 模式".
        assert!(!dup.is_fatal());
        for fatal in [
            ManifestError::VersionMismatch {
                found: 9,
                expected: MANIFEST_VERSION,
                path: PathBuf::from("/m.json"),
            },
            ManifestError::Parse {
                path: PathBuf::from("/m.json"),
                detail: "x".into(),
            },
            ManifestError::Io {
                path: PathBuf::from("/m.json"),
                detail: "x".into(),
            },
        ] {
            assert!(fatal.is_fatal(), "{fatal:?} 应判为致命");
        }
        assert!(
            dup.short(crate::i18n::Lang::Zh).contains("a-2"),
            "{}",
            dup.short(crate::i18n::Lang::Zh)
        );
    }

    #[test]
    fn dedupe_ids_is_idempotent() {
        let mut m = Manifest {
            schemas: vec![
                ManifestEntry {
                    id: "x".into(),
                    name: "A".into(),
                    path: PathBuf::from("/a.json"),
                },
                ManifestEntry {
                    id: "x".into(),
                    name: "B".into(),
                    path: PathBuf::from("/b.json"),
                },
            ],
            ..Default::default()
        };
        assert_eq!(m.dedupe_ids(), vec![("x".into(), "x-2".into())]);
        // 第二次跑没有重复可改,也不该再追加序号.
        assert!(m.dedupe_ids().is_empty());
        assert_eq!(m.schemas[1].id, "x-2");
    }

    #[test]
    fn manifest_ignores_the_removed_icon_field() {
        // `icon` 字段曾是只声明不实现的空壳(没有任何 UI 代码读它),已删除.
        // 老用户的 manifest 里可能还留着这一行,反序列化必须照常成功 ——
        // 结构化字段的删除是**读兼容**的,只要没有 deny_unknown_fields.
        let raw = r#"{"schemas":[{"id":"x","name":"X","path":"/x.json","icon":"./i.svg"}]}"#;
        let m: Manifest = serde_json::from_str(raw).expect("带 icon 的老 manifest 必须能读");
        assert_eq!(m.schemas[0].id, "x");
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
            }],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,

            log: None,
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
                },
            ],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,

            log: None,
            ui: None,
        };
        assert_eq!(m2.unique_id("configen"), "configen-3");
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

            log: None,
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

            log: None,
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
    fn disabled_hover_text_explains_why_the_item_is_locked() {
        let mut item = make_bool_item();
        item.disabled = true;
        assert_eq!(
            item.disabled_hover_text(crate::i18n::Lang::Zh),
            Some("此字段已锁定,不可编辑".to_string()),
            "禁用字段至少要说明「为什么改不了」,否则用户只会看到灰掉的控件"
        );
        item.disabled_tooltip = Some("由「维护模式」控制".into());
        assert_eq!(
            item.disabled_hover_text(crate::i18n::Lang::Zh),
            Some("由「维护模式」控制".to_string()),
            "schema 作者写了 disabled_tooltip 就顶掉默认文案"
        );
    }

    #[test]
    fn disabled_hover_text_is_absent_when_the_item_is_editable() {
        let mut item = make_bool_item();
        item.disabled_tooltip = Some("只在锁定时才该出现".into());
        assert_eq!(
            item.disabled_hover_text(crate::i18n::Lang::Zh),
            None,
            "字段可用时,禁用提示必须消失 —— 否则「有时能用有时不能」会让人困惑"
        );
    }

    #[test]
    fn empty_disabled_tooltip_turns_the_escalation_off() {
        let mut item = make_bool_item();
        item.disabled = true;
        item.disabled_tooltip = Some(String::new());
        assert_eq!(
            item.disabled_hover_text(crate::i18n::Lang::Zh),
            None,
            "与 tooltip 同款约定:空字符串 = 明确关闭"
        );
    }

    #[test]
    fn disabled_tooltip_survives_serde_round_trip() {
        let mut item = make_bool_item();
        item.disabled = true;
        item.disabled_tooltip = Some("维护期间只读".into());
        let json = serde_json::to_string(&item).expect("应能序列化");
        let back: ConfigItem = serde_json::from_str(&json).expect("应能反序列化");
        assert_eq!(back.disabled_tooltip.as_deref(), Some("维护期间只读"));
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

    /// 每个预设的字符串都要能双向对上.
    ///
    /// 清单从 [`PresetKind::ALL`] 派生,不再在本测试里另抄一份 —— 之前抄的那份漏了
    /// `accented`(它是后加的),而漏掉的表现只是"少测一个",不会红.
    #[test]
    fn preset_string_roundtrip_through_known_values() {
        for &expected in PresetKind::ALL {
            let s = expected.as_str();
            let item = ConfigItem::new("k", "K", ConfigType::Boolean, json!(true)).with_preset(s);
            assert_eq!(item.preset_kind(), expected, "preset={s}");
            assert_eq!(expected.as_str(), s, "preset as_str mismatch");
        }
        // 反过来的方向:解析出来的字符串必须都在 ALL 里 —— 上面那条循环是**从 ALL 出发**
        // 的,`ALL` 自己漏了一项它只会少测一个,不会报错,而 `ALL` 正是本轮所有守卫的
        // 承重假设.
        //
        // 这份 9 个字符串是**故意抄的第三份**:Rust 稳定版没有 `variant_count`,想穷尽
        // 一个 enum 就必然要有人手写一份清单,编译器替不了.抄在这里的价值是能逮住
        // 「加了变体、改了 `as_str` 和解析 match、忘了 `ALL`」这一种漏法;代价是它自己
        // 也会过期 —— 只是过期后表现为"少测一个新变体",而漏项本身由 `PresetKind::ALL`
        // 定义处的注释兜着.
        for item in [
            "card",
            "flat",
            "underlined",
            "bordered",
            "minimal",
            "ghost",
            "pill",
            "outlined",
            "accented",
        ] {
            let parsed = ConfigItem::new("k", "K", ConfigType::Boolean, json!(true))
                .with_preset(item)
                .preset_kind();
            assert!(
                PresetKind::ALL.contains(&parsed),
                "{item} 能解析成 {parsed:?},但它不在 PresetKind::ALL 里"
            );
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
    fn accent_position_unknown_string_falls_back_to_left() {
        let json = r#"{"key":"k","label":"K","type":"boolean","default":false,"accent_position":"diagonal"}"#;
        let item: ConfigItem = serde_json::from_str(json)
            .expect("纯样式字段的非法值不该让整项(乃至整份 schema)解析失败");
        assert_eq!(item.accent_position_kind(), AccentPosition::Left);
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

    /// TOML 能写 `nan` / `inf`,JSON 不能.这些值不能让运行时算出非有限数,
    /// 否则 serde_json 会把它写成 `null`.
    #[test]
    fn validate_item_rejects_non_finite_number_bounds() {
        for (which, field) in [(0u8, "min"), (1, "max"), (2, "step")] {
            let mut item = make_int_item(json!(0));
            match which {
                0 => item.min = Some(f64::NAN),
                1 => item.max = Some(f64::INFINITY),
                _ => item.step = Some(f64::INFINITY),
            }
            assert!(
                matches!(
                    validate_item(&item),
                    Err(ValidationError::NonFiniteNumber { field: f }) if f == field
                ),
                "{field} 写成非有限数应被拒绝"
            );
        }
    }

    #[test]
    fn validate_item_rejects_nan_text_width() {
        let mut item = ConfigItem::new("k", "K", ConfigType::String, json!(""));
        item.text_width = Some(f32::NAN);
        assert!(matches!(
            validate_item(&item),
            Err(ValidationError::InvalidTextWidth { .. })
        ));
    }

    /// 端到端:TOML 里的 `min = nan` 只丢弃那一项,兄弟项照常加载.
    #[test]
    fn toml_nan_bound_drops_only_that_item() {
        let raw = r#"
[[configs]]
key = "bad"
label = "Bad"
type = "number"
default = 1.0
min = nan

[[configs]]
key = "good"
label = "Good"
type = "number"
default = 1.0
"#;
        let (schema, _warn) = parse_schema_with_warnings(raw, Some(std::path::Path::new("t.toml")));
        assert_eq!(schema.configs.len(), 1);
        assert_eq!(schema.configs[0].key, "good");
    }

    #[test]
    fn full_hint_concatenates_description_and_pattern() {
        let mut item = ConfigItem::new("k", "K", ConfigType::String, json!(""));
        item.description = Some("邮箱地址".into());
        item.pattern = Some(r"^.+@.+$".into());
        assert_eq!(
            item.full_hint(crate::i18n::Lang::Zh).as_deref(),
            Some("邮箱地址\n正则: ^.+@.+$")
        );
    }

    #[test]
    fn full_hint_returns_only_pattern_when_no_description() {
        let mut item = ConfigItem::new("k", "K", ConfigType::String, json!(""));
        item.pattern = Some(r"^\d+$".into());
        assert_eq!(
            item.full_hint(crate::i18n::Lang::Zh).as_deref(),
            Some("正则: ^\\d+$")
        );
    }

    #[test]
    fn full_hint_returns_none_when_both_empty_or_missing() {
        let item = ConfigItem::new("k", "K", ConfigType::String, json!(""));
        assert_eq!(item.full_hint(crate::i18n::Lang::Zh), None);
        let mut item2 = item.clone();
        item2.description = Some("   ".into());
        assert_eq!(item2.full_hint(crate::i18n::Lang::Zh), None);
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
        assert_eq!(v.bool_widget, item.bool_widget_kind());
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
            profiles: Default::default(),
            recipes: Default::default(),
            extends: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion: None,
            configs: vec![],
            groups: Some(vec![g]),
            section_order: None,
            actions: None,
            font: None,
        };
        let views = super::view::compute_item_views(&schema);
        assert_eq!(views.len(), 2);
        assert!(views.contains_key("server.host"));
        assert!(views.contains_key("server.port"));
        let group_views = super::view::compute_group_views(&schema);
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
            profiles: Default::default(),
            recipes: Default::default(),
            extends: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: value.map(str::to_string),
            motion: None,
            configs: vec![],
            groups: None,
            section_order: None,
            actions: None,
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
        let views = super::view::compute_item_views(&schema);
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
        let views = super::view::compute_item_views(&schema);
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
            profiles: Default::default(),
            recipes: Default::default(),
            extends: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion,
            configs: vec![],
            groups: None,
            section_order: None,
            actions: None,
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
        let views = super::view::compute_item_views(&schema);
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
        let views = super::view::compute_item_views(&schema);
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
