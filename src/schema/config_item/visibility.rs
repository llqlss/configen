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
