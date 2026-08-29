//! schema → 视图层的纯函数.
//!
//! 这些函数只读 `ConfigSchema`,产出 UI 层直接消费的中间表示
//! (`ItemResolvedView` / theme 标志 / spacing token),不涉及任何应用状态机.
//! 原寄养在 `app/mod.rs` 是因为 Round 5 拆 app 时没有"view 层"模块可放,
//! Round 6 单独抽出,让 `app/` 只剩状态机与命令流.

use crate::schema::spacing::SpacingScale;
use crate::schema::{ConfigSchema, ItemResolvedView};

/// 根据 schema.theme 决定 dark_theme 标志.
/// 深色白名单 `"dark"` / `"night"`,其余字符串(含缺省)→ 浅色(用户默认亮色).
pub fn theme_is_dark(schema: &ConfigSchema) -> bool {
    schema
        .theme
        .as_deref()
        .is_some_and(crate::schema::is_dark_theme)
}

/// 推导每个 item 的 [`ItemResolvedView`] (含 spacing token + motion token).
///
/// spacing token:仅当 schema 顶层显式写 `spacing_scale` 时才应用工作区级 token.
/// 未设置(字段为 None)时用 `Md`(= 8 px)占位,但通过 [`parse_spacing_scale`]
/// 把它降级为 `None` 走旧 `for_item` 路径,保持 `[0,0,0,0]` 历史行为,
/// 避免零配置用户的默认渲染突然被 8 px padding 撑开.
///
/// motion token 独立传播:`motion.hover_ms` / `easing` 总会进入 view;
/// 若用户未设 motion,hover_ms = 0 即「瞬切」,与历史行为一致.
pub fn compute_item_views(
    schema: &ConfigSchema,
) -> std::collections::HashMap<String, ItemResolvedView> {
    let mut out = std::collections::HashMap::new();
    let spacing = parse_spacing_scale(schema.spacing_scale.as_deref());
    let motion = schema.motion_config();
    for item in schema.all_items() {
        let view = match spacing {
            Some(s) => ItemResolvedView::for_item_in_schema(
                item,
                s,
                motion.hover_ms_value(),
                motion.easing_kind(),
            ),
            // 即使 spacing 是 None,motion 也要进 view —— 走 for_item 的 motion_hover_ms=0
            // 路径会让 view 的 motion 字段丢失.这里复用 for_item_in_schema 传 motion,
            // 但 spacing 用 `Md` 占位 + 一个 `use_spacing` 判断来保持旧行为.
            None => ItemResolvedView::for_item_with_motion(
                item,
                motion.hover_ms_value(),
                motion.easing_kind(),
            ),
        };
        out.insert(item.key.clone(), view);
    }
    out
}

/// 推导每个 group 的 [`ItemResolvedView`] (含 spacing + motion).
///
/// 语义与 [`compute_item_views`] 对称,只是遍历 `schema.groups` 而不是
/// `schema.all_items`.
pub fn compute_group_views(
    schema: &ConfigSchema,
) -> std::collections::HashMap<String, ItemResolvedView> {
    let mut out = std::collections::HashMap::new();
    let spacing = parse_spacing_scale(schema.spacing_scale.as_deref());
    let motion = schema.motion_config();
    if let Some(groups) = schema.groups.as_ref() {
        for g in groups {
            let view = match spacing {
                Some(s) => ItemResolvedView::for_group_in_schema(
                    g,
                    s,
                    motion.hover_ms_value(),
                    motion.easing_kind(),
                ),
                None => ItemResolvedView::for_group_with_motion(
                    g,
                    motion.hover_ms_value(),
                    motion.easing_kind(),
                ),
            };
            out.insert(g.key.clone(), view);
        }
    }
    out
}

/// 把 schema 顶层 `spacing_scale` 字符串解析为 [`SpacingScale`].
///
/// 返回 `None` 表示用户未配置工作区级 token (应保留 `[0,0,0,0]` 历史行为).
/// 非法字符串一律静默忽略(返回 `None`),与「未设置」等价,
/// 避免零配置用户的默认渲染被意外撑开.
fn parse_spacing_scale(raw: Option<&str>) -> Option<SpacingScale> {
    let s = raw?.trim().to_ascii_lowercase();
    match s.as_str() {
        "xs" => Some(SpacingScale::Xs),
        "sm" => Some(SpacingScale::Sm),
        "md" => Some(SpacingScale::Md),
        "lg" => Some(SpacingScale::Lg),
        "xl" => Some(SpacingScale::Xl),
        _ => None,
    }
}
