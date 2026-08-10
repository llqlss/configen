//! 条件显示 (show_when):
//! - [`ShowWhenSpec`] / [`ShowWhenClause`] / [`ShowWhenCompound`] 是 schema 字段类型.
//! - [`evaluate_show_when`] 在 `ConfigItem::is_visible` 中调用,根据 AppState 决定
//!   字段是否在 UI 中渲染.
//!
//! 不依赖 ConfigItem / ConfigGroup / Manifest.

use serde::{Deserialize, Serialize};

// AppState 类型通过 evaluate_show_when 的参数访问, 不需要直接引用;
// 但保留 use 以表明该文件依赖 state 模块, 方便后续添加 type 注解.
#[allow(unused_imports)]
use crate::state::AppState;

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
