//! `configen test`:把 schema 的可见性/默认值/约束/输出变成可执行契约.
//!
//! 只读:不写 output、不执行 action、不打开 GUI.案例文件用 `version = 1`
//! 固定格式;后续新增字段必须保持向后兼容.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::Value;

use crate::state::AppState;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseFile {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(rename = "case", default)]
    pub cases: Vec<Case>,
}

fn default_version() -> u32 {
    1
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub name: String,
    #[serde(default)]
    pub set: BTreeMap<String, Value>,
    #[serde(default)]
    pub seed: Option<String>,
    #[serde(default)]
    pub expect_visible: Vec<String>,
    #[serde(default)]
    pub expect_hidden: Vec<String>,
    #[serde(default)]
    pub expect_output: Option<Value>,
    #[serde(default)]
    pub expect_warnings: Vec<String>,
    #[serde(default)]
    pub expect_errors: Vec<String>,
    #[serde(default)]
    pub expect_actions: Vec<String>,
}

#[derive(Debug)]
pub struct CaseFailure {
    pub case: String,
    pub message: String,
}

/// 跑一个案例;返回失败原因列表(空 = 通过).
pub fn run_case(
    schema: &crate::schema::ConfigSchema,
    case: &Case,
    exact_output: bool,
    base_dir: Option<&std::path::Path>,
) -> Vec<String> {
    let mut failures = Vec::new();
    if !case.expect_actions.is_empty() {
        failures.push("expect_actions 尚未实现".into());
    }
    let mut overrides = std::collections::HashMap::new();
    if let Some(seed) = &case.seed {
        let seed_path = match base_dir {
            Some(dir) => dir.join(seed),
            None => std::path::PathBuf::from(seed),
        };
        match load_seed(&seed_path.to_string_lossy()) {
            Ok(v) => overrides = v,
            Err(e) => {
                failures.push(format!("读取 seed {seed} 失败:{e}"));
                return failures;
            }
        }
    }
    let mut state = AppState::from_schema_with_overrides(schema, &overrides);
    for (key, value) in &case.set {
        if schema.all_items().iter().all(|i| i.key != *key) {
            failures.push(format!("未知字段 {key}"));
            continue;
        }
        state.set(key.clone(), value.clone());
    }
    let (visible, hidden) = visible_keys(schema, &state);
    for key in &case.expect_visible {
        if !visible.contains(key) {
            failures.push(format!("期望可见但被隐藏:{key}"));
        }
    }
    for key in &case.expect_hidden {
        if !hidden.contains(key) {
            failures.push(format!("期望隐藏但可见:{key}"));
        }
    }
    if let Some(expected) = &case.expect_output {
        let actual = match crate::io::render_output_json(schema, &state) {
            Ok(text) => serde_json::from_str::<Value>(&text).unwrap_or(Value::Null),
            Err(e) => {
                failures.push(format!("渲染输出失败:{e}"));
                Value::Null
            }
        };
        if exact_output {
            if actual != *expected {
                failures.push(format!("输出不完全匹配:\n期望 {expected}\n实际 {actual}"));
            }
        } else if !subset_eq(expected, &actual) {
            failures.push(format!("输出不匹配:\n期望(子集) {expected}\n实际 {actual}"));
        }
    }
    let (warnings, errors) = value_findings(schema, &state);
    for expected in &case.expect_warnings {
        if !warnings.contains(expected) {
            failures.push(format!("缺少 warning {expected}(实际 {warnings:?})"));
        }
    }
    for expected in &case.expect_errors {
        if !errors.contains(expected) {
            failures.push(format!("缺少 error {expected}(实际 {errors:?})"));
        }
    }
    failures
}

fn visible_keys(
    schema: &crate::schema::ConfigSchema,
    state: &AppState,
) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut visible = BTreeSet::new();
    let mut hidden = BTreeSet::new();
    let groups: BTreeMap<&str, &crate::schema::ConfigGroup> = schema
        .groups
        .as_ref()
        .map(|gs| gs.iter().map(|g| (g.key.as_str(), g)).collect())
        .unwrap_or_default();
    for item in schema.all_items() {
        let mut shown = !item.hidden && !item.disabled;
        if shown {
            shown = crate::schema::evaluate_show_when(item.show_when.as_ref(), state);
        }
        if let Some(group) = item.group.as_deref().and_then(|g| groups.get(g)) {
            if group.hidden {
                shown = false;
            } else if shown {
                shown = crate::schema::evaluate_show_when(group.show_when.as_ref(), state);
            }
        }
        if shown {
            visible.insert(item.key.clone());
        } else {
            hidden.insert(item.key.clone());
        }
    }
    (visible, hidden)
}

fn value_findings(
    schema: &crate::schema::ConfigSchema,
    state: &AppState,
) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut warnings = BTreeSet::new();
    let mut errors = BTreeSet::new();
    for item in schema.all_items() {
        let Some(value) = state.get(&item.key) else {
            continue;
        };
        if !crate::schema::value_matches_item_type(value, item) {
            errors.insert(format!("WrongType:{}", item.key));
            continue;
        }
        if range_violation(item, value) {
            warnings.insert(format!("OutOfRange:{}", item.key));
        }
        if step_violation(item, value) {
            warnings.insert(format!("StepMismatch:{}", item.key));
        }
        if pattern_violation(item, value) {
            warnings.insert(format!("PatternMismatch:{}", item.key));
        }
    }
    (warnings, errors)
}

fn range_violation(item: &crate::schema::ConfigItem, value: &Value) -> bool {
    let Some(n) = value.as_f64() else {
        return false;
    };
    let below = item.min.is_some_and(|min| n < min);
    let above = item.max.is_some_and(|max| n > max);
    below || above
}

fn step_violation(item: &crate::schema::ConfigItem, value: &Value) -> bool {
    let (Some(step), Some(n)) = (item.step.filter(|v| *v > 0.0), value.as_f64()) else {
        return false;
    };
    let base = item.min.unwrap_or(0.0);
    let rem = (n - base) / step;
    (rem - rem.round()).abs() > 1e-6
}

fn pattern_violation(item: &crate::schema::ConfigItem, value: &Value) -> bool {
    let (Some(pattern), Some(text)) = (item.pattern.as_deref(), value.as_str()) else {
        return false;
    };
    if text.is_empty() {
        return false;
    }
    regex::Regex::new(pattern)
        .map(|re| !re.is_match(text))
        .unwrap_or(false)
}

fn subset_eq(expected: &Value, actual: &Value) -> bool {
    match (expected, actual) {
        (Value::Object(a), Value::Object(b)) => a
            .iter()
            .all(|(k, v)| b.get(k).is_some_and(|bv| subset_eq(v, bv))),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| subset_eq(x, y))
        }
        (Value::Number(a), Value::Number(b)) => a
            .as_f64()
            .zip(b.as_f64())
            .is_some_and(|(x, y)| (x - y).abs() < 1e-9),
        _ => expected == actual,
    }
}

fn load_seed(path: &str) -> Result<std::collections::HashMap<String, Value>, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let value: Value = if path.ends_with(".toml") {
        let t: toml::Value = toml::from_str(&raw).map_err(|e| e.to_string())?;
        serde_json::to_value(t).map_err(|e| e.to_string())?
    } else {
        serde_json::from_str(&raw).map_err(|e| e.to_string())?
    };
    let mut out = std::collections::HashMap::new();
    flatten(&value, "", &mut out);
    Ok(out)
}

fn flatten(value: &Value, prefix: &str, out: &mut std::collections::HashMap<String, Value>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten(v, &key, out);
            }
        }
        _ => {
            out.insert(prefix.to_string(), value.clone());
        }
    }
}
