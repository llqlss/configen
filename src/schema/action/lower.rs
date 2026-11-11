//! 归一化降级 pass:三种来源 → [`ActionBook`],以及 DSL click action → [`ItemAction`].
//!
//! 这是"统一"真正落地的地方.parse 阶段跑一次,之后运行时**只有一条执行路径**
//! (查 `schema.actions`),`ItemAction` 退回成纯粹的"按钮渲染描述".
//!
//! # 两个方向
//!
//! 1. **旧 `[[configs.actions]]` → [`ActionSpec`]**:让老写法的按钮也走统一执行路径,
//!    从而自动获得 `env` / `cwd` / `retry` 等新能力(它们默认为空,行为不变).
//! 2. **DSL `trigger = "click"` → [`ItemAction`]**:降级成按钮后追加进目标字段的
//!    `actions` 数组,`ui.rs` 的渲染代码**零改动**.富策略留在 [`ActionBook`] 里,
//!    靠 [`ActionSpec::button_index`] 在触发时按"用户点了第几个按钮"取回.
//!
//! # 下标对齐
//!
//! `item.actions[i]` 必须严格对应 `book.click_specs(key)[i]`.做法是:旧写法按钮
//! 的 `button_index` 就是它在 `item.actions` 里的既有下标,DSL 按钮从
//! `legacy_count` 开始按名字序(BTreeMap 天然序)递增追加.顺序稳定、可复现.

use std::collections::BTreeMap;

use crate::info;
use crate::schema::{ActionTrigger, ConfigItem, ConfigSchema, ItemAction};

use super::{ActionBook, ActionSpec};

/// parse 阶段入口:把 `schema.actions`(DSL 产物)与字段上的 `actions`
/// (旧产物)合并成一本完整的注册表.
///
/// **前置条件**:`item.actions` 已经过 `validate_actions` 过滤 —— 否则下标会对不上.
pub fn build_action_book(schema: &mut ConfigSchema) {
    let mut book: ActionBook = schema.actions.take().unwrap_or_default();

    // ── 0. 旧 [post_save] → ActionSpec ──────────────────────────────────────
    // `from_post_save` 返回 None 表示"没东西可跑"(未启用 / 命令为空),这时什么
    // 都不登记 —— 与之等价的四份 `enabled && !commands.is_empty()` 判断一并收敛.
    if let Some(cfg) = schema.post_save.as_ref()
        && let Some(spec) = ActionSpec::from_post_save(cfg)
    {
        // 旧写法固定叫 `post_save`;新 DSL 可以起同名。显式写的新写法优先,
        // 否则会静默覆盖掉 DSL 的命令 / feedback / blocking.
        if book.contains_key(&spec.name) {
            info!(
                "旧 [post_save] 与新写法 actions.{} 同名,已保留新写法,旧块被忽略",
                spec.name
            );
        } else {
            book.insert(spec.name.clone(), spec);
        }
    }

    // ── 1. 旧 [[configs.actions]] → ActionSpec ───────────────────────────────
    // 用 all_items() 而不是 configs:渲染与 AppState 都用它,group.items 里的
    // 按钮必须同样被登记,否则点了会"找不到 item".
    let legacy: Vec<(String, Vec<ItemAction>)> = schema
        .all_items()
        .into_iter()
        .map(|i| (i.key.clone(), i.actions.clone().unwrap_or_default()))
        .collect();

    // 每个字段下一个可用按钮下标.旧写法先占位,DSL 按钮从后面接.
    let mut next_index: BTreeMap<String, usize> = BTreeMap::new();
    // 旧写法翻译出来的 spec 已经挂在 item.actions 上了,**不能再降级一次**
    // (它们的 trigger 同样是 Click,不过滤就会把按钮翻倍).
    let mut from_legacy: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (key, actions) in &legacy {
        next_index.insert(key.clone(), actions.len());
        for (idx, action) in actions.iter().enumerate() {
            let mut spec = ActionSpec::from_item_action(action, idx);
            spec.name = format!("click:{key}#{idx}");
            spec.item = Some(key.clone());
            from_legacy.insert(spec.name.clone());
            book.insert(spec.name.clone(), spec);
        }
    }

    // ── 2. DSL click action → ItemAction ────────────────────────────────────
    // 先只读地算出要追加什么,再统一落盘 —— 避免一边遍历 book 一边插 item.
    let mut pending: Vec<(String, String, usize, ItemAction)> = Vec::new();
    let mut drop_names: Vec<String> = Vec::new();
    let known_keys: std::collections::HashSet<String> = schema
        .all_items()
        .into_iter()
        .map(|i| i.key.clone())
        .collect();
    for (name, spec) in book.iter() {
        if spec.trigger != ActionTrigger::Click || from_legacy.contains(name) {
            continue;
        }
        let Some(item_key) = spec.item.clone() else {
            info!("action {name:?} 缺 item:click 触发必须用 item 指定按钮挂在哪个字段上,已丢弃");
            drop_names.push(name.clone());
            continue;
        };
        if !known_keys.contains(&item_key) {
            info!("action {name:?} 的 item={item_key:?} 在 schema 中不存在,已丢弃");
            drop_names.push(name.clone());
            continue;
        }
        let Some(item_action) = spec.to_item_action() else {
            info!("action {name:?} 缺 label:click 触发必须有按钮文字,已丢弃");
            drop_names.push(name.clone());
            continue;
        };
        let slot = next_index.entry(item_key.clone()).or_insert(0);
        let button_index = *slot;
        *slot += 1;
        pending.push((name.clone(), item_key, button_index, item_action));
    }
    for name in drop_names {
        book.0.remove(&name);
    }

    // ── 3. 落盘:追加按钮 + 回填 button_index ────────────────────────────────
    for (name, item_key, button_index, item_action) in pending {
        match find_item_mut(schema, &item_key) {
            Some(item) => item.actions.get_or_insert_with(Vec::new).push(item_action),
            // 上一步 (2) 已经确认过存在,走到这儿说明 schema 在两次查找之间被改了.
            // 不 panic:按钮渲染不出来比崩溃强.
            None => info!("action {name:?} 的目标字段 {item_key:?} 在追加阶段丢失,跳过渲染"),
        }
        if let Some(spec) = book.0.get_mut(&name) {
            spec.button_index = Some(button_index);
        }
    }

    schema.actions = if book.is_empty() { None } else { Some(book) };
}

/// 按 [`ConfigSchema::all_items`] 的优先级找到字段的可变引用.
///
/// 顺序必须一致:顶层无 group 的项 → `groups[].items` → 兜底的顶层 orphan 项.
/// 不一致的话,同一 key 在顶层与 group.items 里重复声明时,`all_items()` 取的那份
/// 和这里改的那份会不是同一个,按钮就渲染不出来.
fn find_item_mut<'a>(schema: &'a mut ConfigSchema, key: &str) -> Option<&'a mut ConfigItem> {
    // 与 `all_items()` 同一优先级:group.items 里已经声明过的 key,顶层那份让位.
    let grouped = schema
        .groups
        .as_ref()
        .is_some_and(|groups| groups.iter().any(|g| g.items.iter().any(|i| i.key == key)));
    if !grouped
        && let Some(pos) = schema
            .configs
            .iter()
            .position(|i| i.key == key && i.group.is_none())
    {
        return schema.configs.get_mut(pos);
    }
    if let Some(groups) = schema.groups.as_mut() {
        for g in groups.iter_mut() {
            if let Some(pos) = g.items.iter().position(|i| i.key == key) {
                return g.items.get_mut(pos);
            }
        }
    }
    schema.configs.iter_mut().find(|i| i.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 旧 `[post_save]` 与新 DSL 同名 `post_save` 冲突时,DSL 不能静默丢失.
    #[test]
    fn dsl_save_action_wins_over_legacy_post_save_on_name_collision() {
        let mut schema: ConfigSchema = serde_json::from_value(serde_json::json!({
            "post_save": {"enabled": true, "commands": [{"command": "legacy-cmd"}]},
            "actions": {
                "post_save": {
                    "trigger": "save",
                    "commands": [{"command": "dsl-cmd"}]
                }
            },
            "configs": [{"key": "a", "label": "A", "type": "string", "default": ""}]
        }))
        .unwrap();
        build_action_book(&mut schema);
        let book = schema.actions.take().unwrap_or_default();
        let spec = book.0.get("post_save").expect("post_save spec 必须存在");
        assert_eq!(
            spec.commands[0].shell.command, "dsl-cmd",
            "同名时显式 DSL 必须压过旧 [post_save]"
        );
    }
}
