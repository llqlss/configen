//! `configen test`:把 schema 的可见性/默认值/约束/输出变成可执行契约.
//!
//! 只读:不写 output、不执行 action(只判断 action 会不会被触发)、不打开 GUI.
//! 案例文件用 `version = 1` 固定格式;后续新增字段必须保持向后兼容.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::schema::{ActionContext, ActionSpec, ActionTrigger, WhenEnv, system_env};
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
    /// `when` 求值用的环境变量表.不写 → 真实进程环境;写了(含空表)→ 只用这张表.
    #[serde(default)]
    pub env: Option<BTreeMap<String, String>>,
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
    /// 精确集合:列出的 action 必须触发,没列出的可触发 action 必须不触发.
    /// 不写 = 不检查;写空数组 = 不允许任何 action 触发.
    #[serde(default)]
    pub expect_actions: Option<Vec<String>>,
}

#[derive(Debug)]
pub struct CaseFailure {
    pub case: String,
    pub message: String,
}

/// 跑一个案例;返回失败原因列表(空 = 通过).
///
/// `base_dir` 是案例文件目录(seed 与相对路径的基准),`schema_dir` 是 schema
/// 文件目录(解析相对 `output.path` 用).
pub fn run_case(
    schema: &crate::schema::ConfigSchema,
    case: &Case,
    exact_output: bool,
    base_dir: Option<&Path>,
    schema_dir: Option<&Path>,
) -> Vec<String> {
    let mut failures = Vec::new();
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
    if let Some(expected) = &case.expect_actions {
        failures.extend(action_failures(
            schema, &state, case, expected, &visible, base_dir, schema_dir,
        ));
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

/// 判断 `expect_actions` 是否成立;返回失败原因(空 = 通过).
///
/// 只做纯函数判定:不写盘、不 spawn 进程.名字只认 `ActionBook` 的 key
/// (DSL 表名 / `post_save` / `click:<item_key>#<idx>`).
fn action_failures(
    schema: &crate::schema::ConfigSchema,
    state: &AppState,
    case: &Case,
    expected: &[String],
    visible: &BTreeSet<String>,
    cases_dir: Option<&Path>,
    schema_dir: Option<&Path>,
) -> Vec<String> {
    let Some(book) = schema.actions.as_ref() else {
        if expected.is_empty() {
            return Vec::new();
        }
        return vec![format!(
            "未知 action: {}(schema 里没有已登记的 action:检查 enabled 是否省略、命令是否为空)",
            expected.join(", ")
        )];
    };

    // output.path 的文档语义是"绝对路径或相对 schema 目录";这里按同一规则展开.
    // 必须转成绝对路径: `when.file_exists` 会拿 `WhenEnv::base` 再拼一次相对路径,
    // 若这里保留相对路径, 就会出现 `schemas/schemas/out.json` 这种二次拼接.
    let output_path = schema.output.as_ref().map(|output| {
        let path = crate::schema::expand_tilde(&output.path);
        let path = if path.is_absolute() {
            path
        } else {
            schema_dir.map_or(path.clone(), |dir| dir.join(&path))
        };
        std::path::absolute(&path).unwrap_or(path)
    });

    // 不写 [case.env] → 真实进程环境;写了 → 只用这张表(空表也不回退).
    let env_map = case.env.as_ref();
    let env_lookup = move |name: &str| match env_map {
        Some(map) => map.get(name).cloned(),
        None => system_env(name),
    };

    let mut fireable: BTreeSet<&str> = BTreeSet::new();
    for spec in book.values() {
        if !spec.is_runnable() || !action_reachable(spec, visible, output_path.is_some()) {
            continue;
        }
        let ctx = action_ctx(spec, schema, state, output_path.as_deref());
        let base = action_base(spec, &ctx, cases_dir);
        let env_ctx = WhenEnv::new(state)
            .with_env(&env_lookup)
            .with_base(base.as_deref());
        if spec.skip_reason(&ctx, &env_ctx).is_none() {
            fireable.insert(spec.name.as_str());
        }
    }

    let expected_set: BTreeSet<&str> = expected.iter().map(String::as_str).collect();
    let all_names: BTreeSet<&str> = book.keys().map(String::as_str).collect();
    let mut failures = Vec::new();
    for name in &expected_set {
        if !all_names.contains(name) {
            failures.push(format!("未知 action: {name}"));
        } else if !fireable.contains(name) {
            failures.push(format!("期望触发但不会触发: {name}"));
        }
    }
    for name in &fireable {
        if !expected_set.contains(name) {
            failures.push(format!("未期望但会触发: {name}"));
        }
    }
    if !failures.is_empty() {
        let available = book
            .values()
            .map(|spec| format!("{} ({})", spec.name, trigger_label(spec.trigger)))
            .collect::<Vec<_>>()
            .join(", ");
        failures.push(format!("已登记 action: {available}"));
    }
    failures
}

/// 这次触发是否可能发生.`Click` 要求 schema 有 output 且目标字段可见;
/// `Save` 要求 schema 有 output;`Load` 不受可见性影响.
fn action_reachable(spec: &ActionSpec, visible: &BTreeSet<String>, has_output: bool) -> bool {
    match spec.trigger {
        ActionTrigger::Click => {
            has_output
                && spec
                    .item
                    .as_deref()
                    .is_some_and(|key| visible.contains(key))
        }
        ActionTrigger::Save => has_output,
        ActionTrigger::Load => true,
    }
}

/// 按运行时 `SchemaSession::action_context` 的同一口径造上下文.
fn action_ctx(
    spec: &ActionSpec,
    schema: &crate::schema::ConfigSchema,
    state: &AppState,
    output_path: Option<&Path>,
) -> ActionContext {
    let ctx =
        ActionContext::from_output_path(output_path).with_titles(None, schema.title.as_deref());
    if spec.trigger != ActionTrigger::Click {
        return ctx;
    }
    let Some(item) = schema
        .all_items()
        .into_iter()
        .find(|item| Some(item.key.as_str()) == spec.item.as_deref())
    else {
        return ctx;
    };
    ctx.with_item(&item.key, &item.label, state.get(&item.key))
        .with_item_secret(item.secret.unwrap_or(false))
}

/// 测试里相对路径的统一基准:案例文件目录.
///
/// 运行时的基准是 action cwd / 进程 cwd;测试固定到案例目录,让案例可以带着
/// 自己的 fixture 走.可移植案例请用绝对路径或 `${output_dir}`.
fn action_base(
    spec: &ActionSpec,
    ctx: &ActionContext,
    cases_dir: Option<&Path>,
) -> Option<PathBuf> {
    match spec.resolve_cwd(ctx) {
        Some(path) if path.is_absolute() => Some(path),
        Some(path) => cases_dir.map(|dir| dir.join(path)),
        None => cases_dir.map(Path::to_path_buf),
    }
}

fn trigger_label(trigger: ActionTrigger) -> &'static str {
    match trigger {
        ActionTrigger::Click => "click",
        ActionTrigger::Save => "save",
        ActionTrigger::Load => "load",
    }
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
