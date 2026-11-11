//! 样式系统:
//! - [`ItemResolvedStyle`] / [`ItemResolvedView`] 是渲染层的中间表示.
//! - [`resolve_item_style`] / [`resolve_group_style`] 把 schema 字段
//!   + preset 字符串合并成 `ItemResolvedStyle`,UI 层直接拿来画 frame.
//! - 所有派生 enum (`PresetKind` / `Emphasis` / `AlignKind` 等) 见 mod.rs.

use super::{
    AccentPosition, ActionAlignKind, AlignKind, BoolWidget, ChoicesStyle, ConfigGroup, ConfigItem,
    DEFAULT_PRESET_BORDER_WIDTH, DEFAULT_PRESET_RADIUS, DividerStyleKind, EasingKind, Emphasis,
    NumberFormat, NumberWidget, PresetKind, WidthStrategy,
};
use crate::schema::spacing::SpacingScale;

// =============================================================================
// preset 展开:把 `preset` 字符串解析为完整的「样式默认」结构.
// -----------------------------------------------------------------------------
// UI 渲染层把 `ItemResolvedStyle::from_preset(p)` 与字段级细粒度属性合并:
//   - 字段级属性 → 一律覆盖 preset 提供的同名属性(细粒度优先)
//   - preset 未提供的属性 → 沿用 None(等同"未配置",继承父容器)
// 这样既支持"preset + 微调",也支持"完全不用 preset、只写细粒度属性".
// =============================================================================

/// 边框画在哪些边.egui 的 `Frame::stroke` 只能画 4 边,无法只画某一侧,
/// 所以"只画底边线"等场景需要显式声明 `Bottom` 并在 UI 层单独画 hline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BorderSides {
    /// 四边全画(`Frame::stroke` 默认).
    #[default]
    All,
    /// 仅底边.渲染时关闭 `Frame::stroke`,在 `Frame::paint` 之后用
    /// `Painter::hline` 在 frame 外缘下方画一条线.
    Bottom,
    /// 完全不画.与 `border_width == 0.0` 等价,但语义更明确(避免 egui
    /// `Frame::group` 的默认 stroke 漏出来).
    None,
}

/// 解析后的样式中间表示:preset 展开 + 字段级覆盖前的"默认值".
/// UI 层把 `ItemResolvedStyle::from_preset(p)` 与 `ConfigItem` 字段做合并.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ItemResolvedStyle {
    pub background: Option<egui::Color32>,
    pub border_color: Option<egui::Color32>,
    pub border_width: f32,
    /// 边框绘制位置(`All` / `Bottom` / `None`).`None` 是显式 no-border,
    /// 防止 `Frame::group` 的默认 stroke 漏出.
    pub border_sides: BorderSides,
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
                border_sides: BorderSides::All,
                radius: DEFAULT_PRESET_RADIUS,
                padding: [12, 8, 12, 8],
                margin: [4, 4],
            },
            // flat:无背景 / 无边框 / 紧凑 padding.
            // border_sides=None 显式告诉 UI 层不要画任何 stroke(避免
            // `Frame::group` 的默认 1px 灰边漏出来).
            PresetKind::Flat => Self {
                background: None,
                border_color: None,
                border_width: 0.0,
                border_sides: BorderSides::None,
                radius: 0.0,
                padding: [6, 4, 6, 4],
                margin: [2, 2],
            },
            // underlined:仅画底边线.渲染层关掉 frame.stroke,在 paint 之后
            // 用 Painter::hline 在 frame 外缘下方单独画一条线.
            PresetKind::Underlined => Self {
                background: None,
                border_color: None,
                border_width: DEFAULT_PRESET_BORDER_WIDTH,
                border_sides: BorderSides::Bottom,
                radius: 0.0,
                padding: [2, 0, 6, 0],
                margin: [4, 6],
            },
            // bordered:1px 锐利边框(无圆角).与 card(radius=4)形成"硬 vs 软"对照.
            PresetKind::Bordered => Self {
                background: None,
                border_color: None,
                border_width: DEFAULT_PRESET_BORDER_WIDTH,
                border_sides: BorderSides::All,
                radius: 0.0,
                padding: [8, 4, 8, 4],
                margin: [2, 2],
            },
            // minimal:纯文字,无任何装饰(连 padding 都不要,只有 1px margin 隔开相邻项).
            PresetKind::Minimal => Self {
                background: None,
                border_color: None,
                border_width: 0.0,
                border_sides: BorderSides::None,
                radius: 0.0,
                padding: [0, 0, 0, 0],
                margin: [1, 1],
            },
            // ghost:完全透明 + 1px margin.hover 时的背景由 UI 层自动注入
            // 主题的 hovered.bg_fill(用户不需显式配 hover_background 也能看到反馈).
            PresetKind::Ghost => Self {
                background: None,
                border_color: None,
                border_width: 0.0,
                border_sides: BorderSides::None,
                radius: 0.0,
                padding: [2, 4, 2, 4],
                margin: [0, 0],
            },
            // pill:大圆角胶囊(适合开关 / 单选).
            PresetKind::Pill => Self {
                background: None,
                border_color: None,
                border_width: 0.0,
                border_sides: BorderSides::None,
                radius: 12.0,
                padding: [12, 8, 12, 8],
                margin: [4, 4],
            },
            // outlined:2px 粗边框 + radius 4.比 bordered 更厚重.
            PresetKind::Outlined => Self {
                background: None,
                border_color: None,
                border_width: 2.0,
                border_sides: BorderSides::All,
                radius: 4.0,
                padding: [10, 6, 10, 6],
                margin: [2, 2],
            },
            // accented:浅橙底 + 圆角 + 较宽 padding.色条由用户显式 accent 提供.
            PresetKind::Accented => Self {
                background: Some(egui::Color32::from_rgb(255, 250, 236)),
                border_color: None,
                border_width: 0.0,
                border_sides: BorderSides::None,
                radius: 4.0,
                padding: [12, 8, 12, 8],
                margin: [6, 6],
            },
        }
    }

    /// 与 [`ConfigItem`] 字段级属性合并(字段级优先).
    /// 字段级 padding/margin 完全覆盖 preset 的同名属性(整组替换,不做按维度合并).
    ///
    /// 旧 API 行为:**不应用工作区级 spacing_scale**,保持「未写 spacing_scale 字段
    /// 时 padding/margin 沿用 preset 默认 / 0」的历史行为,100% 向后兼容.
    /// 新代码需工作区级 spacing 推导,请改用 [`Self::merge_item_with_spacing`].
    pub fn merge_item(&self, item: &ConfigItem) -> Self {
        let mut out = *self;
        if let Some(c) = item.background_color() {
            out.background = Some(c);
        }
        if let Some(c) = item.border_color_value() {
            out.border_color = Some(c);
        }
        // 显式 0 必须能关掉 preset 的边框 / 圆角:用 `> 0.0` 判断会把 `Some(0)` 与
        // `None`(未写)混成同一档,于是 `preset="card" + border_width=0` 仍画着 1px
        // (docs/style-guide §2.2 承诺「border_width <= 0 等同无边框」).负值按 0 处理.
        if let Some(w) = item.border_width {
            out.border_width = w.max(0.0);
        }
        if let Some(r) = item.radius {
            out.radius = r.max(0.0);
        }
        if item.padding.is_some() {
            out.padding = item.padding_lr_tb();
        }
        if item.margin.is_some() {
            out.margin = item.margin_tb();
        }
        out
    }

    /// 把工作区级 [`SpacingScale`] 推导值注入 padding/margin,
    /// 再与 [`ConfigItem`] 字段级属性合并.
    ///
    /// 优先级(从高到低):
    /// 1. 字段级 `padding` / `margin` 显式值(若 Some)
    /// 2. `spacing_scale` 推导值(若字段级未设)
    /// 3. preset 默认值(若前两者都未设)
    ///
    /// 只有调用方**显式传入非默认 `spacing_scale`** 时,padding/margin 才会
    /// 被工作区级 token 推导——避免污染老 schema 与旧调用路径的渲染结果.
    pub fn merge_item_with_spacing(&self, item: &ConfigItem, spacing_scale: SpacingScale) -> Self {
        let mut out = *self;
        if let Some(c) = item.background_color() {
            out.background = Some(c);
        }
        if let Some(c) = item.border_color_value() {
            out.border_color = Some(c);
        }
        // 显式 0 必须能关掉 preset 的边框 / 圆角:用 `> 0.0` 判断会把 `Some(0)` 与
        // `None`(未写)混成同一档,于是 `preset="card" + border_width=0` 仍画着 1px
        // (docs/style-guide §2.2 承诺「border_width <= 0 等同无边框」).负值按 0 处理.
        if let Some(w) = item.border_width {
            out.border_width = w.max(0.0);
        }
        if let Some(r) = item.radius {
            out.radius = r.max(0.0);
        }
        if item.padding.is_some() {
            out.padding = item.padding_lr_tb();
        } else {
            out.padding = spacing_scale.padding();
        }
        if item.margin.is_some() {
            out.margin = item.margin_tb();
        } else {
            out.margin = spacing_scale.margin();
        }
        out
    }

    /// 与 [`ConfigGroup`] 字段级属性合并(语义同上).
    ///
    /// 旧 API 行为:不应用 spacing_scale.新代码请用 [`Self::merge_group_with_spacing`].
    pub fn merge_group(&self, g: &ConfigGroup) -> Self {
        let mut out = *self;
        if let Some(c) = g.background_color() {
            out.background = Some(c);
        }
        if let Some(c) = g.border_color_value() {
            out.border_color = Some(c);
        }
        // 同 [`Self::merge_item`]:显式 0 要能关掉 preset 的边框 / 圆角.
        if let Some(w) = g.border_width {
            out.border_width = w.max(0.0);
        }
        if let Some(r) = g.radius {
            out.radius = r.max(0.0);
        }
        if g.padding.is_some() {
            out.padding = g.padding_lr_tb();
        }
        if g.margin.is_some() {
            out.margin = g.margin_tb();
        }
        out
    }

    /// group 版本的工作区级 spacing_scale 合并.优先级同 [`Self::merge_item_with_spacing`].
    pub fn merge_group_with_spacing(&self, g: &ConfigGroup, spacing_scale: SpacingScale) -> Self {
        let mut out = *self;
        if let Some(c) = g.background_color() {
            out.background = Some(c);
        }
        if let Some(c) = g.border_color_value() {
            out.border_color = Some(c);
        }
        // 同 [`Self::merge_item`]:显式 0 要能关掉 preset 的边框 / 圆角.
        if let Some(w) = g.border_width {
            out.border_width = w.max(0.0);
        }
        if let Some(r) = g.radius {
            out.radius = r.max(0.0);
        }
        if g.padding.is_some() {
            out.padding = g.padding_lr_tb();
        } else {
            out.padding = spacing_scale.padding();
        }
        if g.margin.is_some() {
            out.margin = g.margin_tb();
        } else {
            out.margin = spacing_scale.margin();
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
    pub bool_widget: BoolWidget,
    pub format: NumberFormat,
    pub divider_style: DividerStyleKind,
    // ---- 工作区级 token(由 ConfigSchema 顶层传入,影响未显式 padding/margin 的项) ----
    pub spacing_scale: SpacingScale,
    // ---- 工作区级 motion token(由 ConfigSchema 顶层传入,影响 hover 颜色 lerp) ----
    /// `motion.hover_ms` 的归一化值.0 = 瞬切,>0 = 用 easing 缓动 N 毫秒.
    pub motion_hover_ms: u32,
    /// `motion.easing` 解析后的 `EasingKind`.`Linear` 是缺省.
    pub motion_easing: EasingKind,
    // ---- 颜色(每次 parse_color 走一遍字符串 + 字符串分配) ----
    pub accent_color: Option<egui::Color32>,
    pub background_color: Option<egui::Color32>,
    pub border_color: Option<egui::Color32>,
    pub hover_background_color: Option<egui::Color32>,
    pub hover_border_color: Option<egui::Color32>,
    pub divider_color: Option<egui::Color32>,
    // ---- prefix / suffix 派生(每帧每项被 `labelled_with_key` 用一次) ----
    // ROUND-4 PERF-5:`prefix` / `suffix` 是 `Option<String>`,旧实现每帧每项
    //   都要跑 `as_deref().map(str::trim).map(|s| !s.is_empty())` 判断 has,
    //   + `prefix_color_value` / `suffix_color_value` 每次都跑 `parse_color` 走
    //   字符串 trim+lowercase+match + 可能的字符串分配.预计算进 view 后,
    //   渲染时直接读 bool + Color32,免去 per-frame 字符串操作.
    pub has_prefix: bool,
    pub has_suffix: bool,
    pub prefix_color: Option<egui::Color32>,
    pub suffix_color: Option<egui::Color32>,
    // ---- 预构建 Frame ----
    // ROUND-4 PERF-6:`build_item_frame` 旧实现每帧每 item 都要构造一次
    //   `Frame`(`Frame::new()` + 链式 `.fill().stroke().corner_radius().inner_margin()`).
    //   `egui::Frame` 是 Copy + 所有字段是 Copy(`Margin` / `Color32` /
    //   `Stroke` / `CornerRadius`),把它存进 view 不破坏 `Copy` 约束.
    //   预构建后,渲染层直接读 `view.item_frame`,跳过链式构造.
    //   注意:**不带 outer_margin**——render_item 在拿到 frame 后才 `.outer_margin(outer)`
    //   设置 margin[top, bottom],这两条路径分离避免每次 render 都覆盖 view 里的 frame.
    pub item_frame: egui::Frame,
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
    ///
    /// 旧 API 行为:**不应用工作区级 spacing_scale**,保持「未写 spacing_scale
    /// 字段时 padding/margin 沿用 preset 默认 / 0」的历史行为.
    /// 新代码需工作区级 spacing 推导,请改用 [`Self::for_item_in_schema`].
    /// `spacing_scale` 字段填充为 [`SpacingScale::default()`] (= `Md`),仅作元数据.
    ///
    /// motion 参数仍可显式传入(`motion_hover_ms` / `motion_easing`);调用方不传时
    /// 走 0 ms + Linear(瞬切,历史行为).
    pub fn for_item(item: &ConfigItem) -> Self {
        Self::for_item_inner(
            item,
            SpacingScale::default(),
            0,
            EasingKind::default(),
            false,
        )
    }

    /// 内部共享实现,被 `for_item` / `for_item_in_schema` 复用.
    ///
    /// `apply_spacing` 必须由调用方显式给出:「显式写了 spacing_scale=md」与
    /// 「没写」的值都是 `Md`,不能靠 `!= default` 推断.
    fn for_item_inner(
        item: &ConfigItem,
        spacing_scale: SpacingScale,
        motion_hover_ms: u32,
        motion_easing: EasingKind,
        apply_spacing: bool,
    ) -> Self {
        let style = if apply_spacing {
            ItemResolvedStyle::from_preset(item.preset_kind())
                .merge_item_with_spacing(item, spacing_scale)
        } else {
            ItemResolvedStyle::from_preset(item.preset_kind()).merge_item(item)
        };
        Self {
            style,
            emphasis: item.emphasis_kind(),
            align: item.align_kind(),
            width_strategy: item.width_strategy(),
            accent_position: item.accent_position_kind(),
            preset: item.preset_kind(),
            actions_align: item.actions_align_kind(),
            choices_style: item.choices_style_kind(),
            number_widget: item.number_widget_kind(),
            bool_widget: item.bool_widget_kind(),
            format: item.format_kind(),
            divider_style: item.divider_style_kind(),
            spacing_scale,
            motion_hover_ms,
            motion_easing,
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
            // ROUND-4 PERF-5:预计算 prefix/suffix 是否非空 + 颜色.与 view
            //   其它字段一起在 schema reload 时算一次,渲染时直接读.
            has_prefix: item
                .prefix
                .as_deref()
                .map(str::trim)
                .map(|s| !s.is_empty())
                .unwrap_or(false),
            has_suffix: item
                .suffix
                .as_deref()
                .map(str::trim)
                .map(|s| !s.is_empty())
                .unwrap_or(false),
            prefix_color: item.prefix_color_value(),
            suffix_color: item.suffix_color_value(),
            // ROUND-4 PERF-6:从 style 派生 egui::Frame.逻辑与 ui.rs 原
            //   `build_item_frame` 等价,迁移过来以便 view 一次性预构建,
            //   渲染时跳过链式 Frame 构造.
            item_frame: build_item_frame_from_style(&style),
        }
    }

    /// 把 [`ConfigItem`] + 工作区级 [`SpacingScale`] 一起算出 `ItemResolvedView`.
    ///
    /// `spacing_scale` 字段会被缓存进 `ItemResolvedView` 供渲染层读取,
    /// 让 `build_item_frame` 在字段未显式写 padding/margin 时按工作区 token 推导.
    /// 字段级显式 padding/margin 优先级仍最高 — 由 `merge_item_with_spacing` 判定后覆盖 token 推导值.
    ///
    /// 与 [`Self::for_item`] 的差异:本方法把工作区级 spacing 注入 padding/margin,
    /// 因此 `view.style.padding` 在字段未显式写时不再是 `[0,0,0,0]` 而是 spacing 推导值.
    pub fn for_item_in_schema(
        item: &ConfigItem,
        spacing_scale: SpacingScale,
        motion_hover_ms: u32,
        motion_easing: EasingKind,
    ) -> Self {
        Self::for_item_inner(item, spacing_scale, motion_hover_ms, motion_easing, true)
    }

    /// 仅传 motion(不应用 spacing_scale)的便捷方法.用于「未设 spacing_scale
    /// 但设了 motion」的场景 — motion 走真实值,padding/margin 沿用旧 `[0,0,0,0]` 行为.
    pub fn for_item_with_motion(
        item: &ConfigItem,
        motion_hover_ms: u32,
        motion_easing: EasingKind,
    ) -> Self {
        Self::for_item_inner(
            item,
            SpacingScale::default(),
            motion_hover_ms,
            motion_easing,
            false,
        )
    }

    /// 直接从 [`ConfigGroup`] 算出 `ItemResolvedView`.Container 样式从
    /// `resolve_group_style` 拿;其它字段对 group 来说不适用,留默认值.
    ///
    /// 旧 API 行为:不应用 spacing_scale.新代码请用 [`Self::for_group_in_schema`].
    pub fn for_group(g: &ConfigGroup) -> Self {
        Self {
            style: ItemResolvedStyle::from_preset(g.preset_kind()).merge_group(g),
            accent_color: g.accent_color(),
            accent_width: g.accent_width(),
            ..Self::default()
        }
    }

    /// group 版本的工作区级 spacing_scale 推导.语义同 [`Self::for_item_in_schema`],
    /// 但只走 group 自己的容器样式字段(`background` / `border_*` / `padding` /
    /// `margin` / `accent`),不复制 `emphasis` 等单字段专属 enum.
    pub fn for_group_in_schema(
        g: &ConfigGroup,
        spacing_scale: SpacingScale,
        motion_hover_ms: u32,
        motion_easing: EasingKind,
    ) -> Self {
        Self::for_group_inner(g, spacing_scale, motion_hover_ms, motion_easing, true)
    }

    /// 内部共享实现:`apply_spacing` 的理由同 [`Self::for_item_inner`].
    fn for_group_inner(
        g: &ConfigGroup,
        spacing_scale: SpacingScale,
        motion_hover_ms: u32,
        motion_easing: EasingKind,
        apply_spacing: bool,
    ) -> Self {
        let style = if apply_spacing {
            ItemResolvedStyle::from_preset(g.preset_kind())
                .merge_group_with_spacing(g, spacing_scale)
        } else {
            ItemResolvedStyle::from_preset(g.preset_kind()).merge_group(g)
        };
        Self {
            style,
            spacing_scale,
            motion_hover_ms,
            motion_easing,
            accent_color: g.accent_color(),
            accent_width: g.accent_width(),
            ..Self::default()
        }
    }

    /// group 版本,仅传 motion 不应用 spacing_scale.
    pub fn for_group_with_motion(
        g: &ConfigGroup,
        motion_hover_ms: u32,
        motion_easing: EasingKind,
    ) -> Self {
        Self::for_group_inner(
            g,
            SpacingScale::default(),
            motion_hover_ms,
            motion_easing,
            false,
        )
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

// =============================================================================
// ROUND-4 PERF-6:从 ItemResolvedStyle 派生 egui::Frame,与 ui.rs 原
//   `build_item_frame` 逻辑等价.搬到 schema 层以便 ItemResolvedView 一次性
//   预构建,渲染层直接读 `view.item_frame`,省掉每帧每 item 的链式 Frame 构造.
//
// 注意:与 ui.rs 原版本不同 — 此处**不**设置 outer_margin.渲染层 render_item
//   在拿到 frame 后才 `.outer_margin(margin[0], margin[1])` 设置行间距,
//   两条路径分离避免 view.frame 总是带 outer_margin 后又被 render_item 覆盖.
//
// 同时不依赖任何 ui/theme(`Stroke::NONE` / `Color32::TRANSPARENT` 全是常量),
//   适合 schema 层纯函数调用.
// =============================================================================
pub(crate) fn build_item_frame_from_style(resolved: &ItemResolvedStyle) -> egui::Frame {
    use egui::{Margin, Stroke};
    let mut frame = egui::Frame::new();
    if let Some(bg) = resolved.background {
        frame = frame.fill(bg);
    }
    if resolved.border_sides == BorderSides::All && resolved.border_width > 0.0 {
        // 边框未指定颜色时退化到灰.原 ui.rs 版本用 `Color32::from_rgb(200, 200, 200)`,
        // 此处保持完全等价避免视觉差异.
        let color = resolved
            .border_color
            .unwrap_or_else(|| egui::Color32::from_rgb(200, 200, 200));
        frame = frame.stroke(Stroke::new(resolved.border_width, color));
    } else {
        // All 以外的 border_sides 显式关 stroke,避免 egui 主题默认 1px 灰边漏出.
        frame = frame.stroke(Stroke::NONE);
    }
    if resolved.radius > 0.0 {
        // egui 0.35 `Frame::corner_radius` 接受 `impl Into<CornerRadius>`,
        // f32 即可直接传(实现 From<f32>).
        frame = frame.corner_radius(resolved.radius);
    }
    let [pl, pr, pt, pb] = resolved.padding;
    if pl != 0 || pr != 0 || pt != 0 || pb != 0 {
        frame = frame.inner_margin(Margin {
            left: pl,
            right: pr,
            top: pt,
            bottom: pb,
        });
    }
    frame
}

#[cfg(test)]
mod perf6_item_frame_tests {
    //! ROUND-4 PERF-6:确保 `ItemResolvedView::item_frame` 与
    //! `build_item_frame_from_style` 在关键字段上语义一致 — 至少 fill / stroke /
    //! inner_margin 三个分支都被覆盖,防止 view 预构建与手算的 Frame 漂移.

    use super::{ItemResolvedView, build_item_frame_from_style};
    use crate::schema::{BorderSides, ConfigItem, ConfigType, ItemResolvedStyle, PresetKind};
    use egui::{Color32, Margin, Stroke};

    fn item_with_preset(p: PresetKind, key: &str) -> ConfigItem {
        let mut item = ConfigItem::new(key, key, ConfigType::String, serde_json::json!("x"));
        item.preset = Some(format!("{:?}", p).to_ascii_lowercase());
        item
    }

    #[test]
    fn item_frame_matches_build_for_card_preset() {
        let item = item_with_preset(PresetKind::Card, "k1");
        let view = ItemResolvedView::for_item(&item);
        let expected = build_item_frame_from_style(&view.style);
        assert_eq!(view.item_frame.fill, expected.fill);
        assert_eq!(view.item_frame.stroke, expected.stroke);
        assert_eq!(view.item_frame.inner_margin, expected.inner_margin);
        assert_eq!(view.item_frame.corner_radius, expected.corner_radius);
        // outer_margin 必须在 view.item_frame 上是 ZERO(由 render_item 单独设).
        assert_eq!(view.item_frame.outer_margin, Margin::ZERO);
    }

    #[test]
    fn item_frame_stroke_is_none_for_flat_preset() {
        let item = item_with_preset(PresetKind::Flat, "k1");
        let view = ItemResolvedView::for_item(&item);
        // flat preset:border_sides=None,预构建必须把 stroke 关掉,避免 egui 主题
        // 默认 1px 灰边漏出.
        assert_eq!(view.item_frame.stroke, Stroke::NONE);
    }

    #[test]
    fn item_frame_falls_back_to_gray_border_color_when_unset() {
        let mut style = ItemResolvedStyle::from_preset(PresetKind::Card);
        style.border_color = None;
        let frame = build_item_frame_from_style(&style);
        assert_eq!(frame.stroke.color, Color32::from_rgb(200, 200, 200));
        assert!(frame.stroke.width > 0.0);
    }

    #[test]
    fn item_frame_skips_inner_margin_when_all_zero() {
        let style = ItemResolvedStyle {
            padding: [0, 0, 0, 0],
            ..ItemResolvedStyle::from_preset(PresetKind::Flat)
        };
        let frame = build_item_frame_from_style(&style);
        assert_eq!(frame.inner_margin, Margin::ZERO);
    }

    #[test]
    fn item_frame_preserves_explicit_padding() {
        let style = ItemResolvedStyle {
            padding: [12, 8, 6, 4],
            border_sides: BorderSides::None,
            ..ItemResolvedStyle::default()
        };
        let frame = build_item_frame_from_style(&style);
        assert_eq!(
            frame.inner_margin,
            Margin {
                left: 12,
                right: 8,
                top: 6,
                bottom: 4
            }
        );
    }
}
