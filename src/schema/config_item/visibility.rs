//! `ConfigItem` / `ConfigGroup` 在 UI 中是否应该渲染.
//!
//! `is_visible(state)` 集中处理两类"不该渲染"的情况:
//! 1. `hidden = true` → 永远不渲染 (字段 / 容器都不画、不占布局空间).
//! 2. `show_when` 不满足 → 条件渲染,依赖 [`crate::schema::show_when::evaluate_show_when`].
//!
//! `ConfigItem` / `ConfigGroup` 的 `is_visible` 语义完全对称,所以放在同一个文件里.

use super::super::{ConfigGroup, ConfigItem};
use crate::schema::show_when::evaluate_show_when;

impl ConfigItem {
    /// 字段是否应该在 UI 中渲染. `hidden = true` 永远不渲染;
    /// 否则看 show_when 是否满足 (`show_when = None` 时永远显示).
    pub fn is_visible(&self, state: &crate::state::AppState) -> bool {
        if self.hidden {
            return false;
        }
        evaluate_show_when(self.show_when.as_ref(), state)
    }
}

impl ConfigGroup {
    /// group 是否应该在 UI 中渲染. 隐藏时整个容器
    /// (header / accent / description / items / empty_message) 都不绘制、不占布局空间.
    /// 与 [`ConfigItem::is_visible`] 语义完全对称.
    pub fn is_visible(&self, state: &crate::state::AppState) -> bool {
        if self.hidden {
            return false;
        }
        evaluate_show_when(self.show_when.as_ref(), state)
    }
}

/// 当前**真的会画到屏幕上**的字段 key 与分组 key.
///
/// [`ConfigItem::is_visible`] 只管字段自己:分组不可见时组内字段一个都不画,
/// 而它们的 `is_visible` 仍然可以是 true.搜索的「命中 N 个字段」与「只看非默认值」
/// 都按"屏幕上真的有它"来算 —— 不这么算,数字与眼前的正文就会对不上
/// (明明写着命中,正文却一片空白,而「没有匹配的字段」那句也不会出现).
pub fn rendered_keys<'a>(
    schema: &'a super::super::ConfigSchema,
    state: &crate::state::AppState,
) -> (
    std::collections::HashSet<&'a str>,
    std::collections::HashSet<&'a str>,
) {
    let groups = schema.groups.as_deref().unwrap_or(&[]);
    let visible_groups: std::collections::HashSet<&str> = groups
        .iter()
        .filter(|g| g.is_visible(state))
        .map(|g| g.key.as_str())
        .collect();
    // 字段所属的分组以 `group.items` 的声明为准 —— 与 `all_items()` 的去重方向一致.
    let mut item_group: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
    for g in groups {
        for i in &g.items {
            item_group.insert(i.key.as_str(), g.key.as_str());
        }
    }
    let items = schema
        .all_items()
        .into_iter()
        .filter(|i| i.is_visible(state))
        .filter(|i| {
            item_group
                .get(i.key.as_str())
                .is_none_or(|gk| visible_groups.contains(*gk))
        })
        .map(|i| i.key.as_str())
        .collect();
    (items, visible_groups)
}
