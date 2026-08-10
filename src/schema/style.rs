//! 样式系统:
//! - [`ItemResolvedStyle`] / [`ItemResolvedView`] 是渲染层的中间表示.
//! - [`resolve_item_style`] / [`resolve_group_style`] 把 schema 字段
//!   + preset 字符串合并成 `ItemResolvedStyle`,UI 层直接拿来画 frame.
//! - 所有派生 enum (`PresetKind` / `Emphasis` / `AlignKind` 等) 见 mod.rs.

use super::{
    AccentPosition, ActionAlignKind, AlignKind, ChoicesStyle, ConfigGroup, ConfigItem,
    DEFAULT_PRESET_BORDER_WIDTH, DEFAULT_PRESET_RADIUS, DividerStyleKind, Emphasis, NumberFormat,
    NumberWidget, PresetKind, WidthStrategy,
};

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
