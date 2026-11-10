//! 条件显示 (show_when):
//! - [`ShowWhenSpec`] / [`ShowWhenClause`] / [`ShowWhenCompound`] 是 schema 字段类型.
//! - [`evaluate_show_when`] 在 `ConfigItem::is_visible` 中调用,根据 AppState 决定
//!   字段是否在 UI 中渲染.
//!
//! 不依赖 ConfigItem / ConfigGroup / Manifest.

use serde::{Deserialize, Serialize};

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
/// 数字按**数值**比(`1` 与 `1.0` 相等,见 [`json_eq`]);其余严格 JSON 值匹配,
/// 不支持模糊匹配.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShowWhenClause {
    pub key: String,
    pub equals: serde_json::Value,
}

/// 与 `equals` 的相等判断.
///
/// 除了数字,语义与 `serde_json::Value::eq` 完全一致(对象比较不看键序、数组看元素顺序).
/// 数字这一格必须单独处理:`serde_json` 把整数与浮点放在 `Number` 的不同分支,
/// `1 != 1.0`,而数字控件写回 state 的一律是浮点(`ui::commit_number_value`).
/// 不单独比较的话,`show_when` 依赖某个数字字段的配置会在用户碰一下数字控件之后
/// 整块消失 —— 值明明没变,只是换了写法.
fn json_eq(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    use serde_json::Value;
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => crate::state::number_eq(x, y),
        // `Map::get` 按 key 取,比较不看插入顺序 —— 与 `Value::eq` 一致.
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| json_eq(v, w)))
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(v, w)| json_eq(v, w))
        }
        _ => a == b,
    }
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
            .map(|v| json_eq(v, &c.equals))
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
