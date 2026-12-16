//! `configen diff`:对比两份配置文件(只读,不写盘、不触发 action).
//!
//! 输入是**两个文件**,不是"编辑器内存值" —— CLI 没有 GUI state. GUI 的
//! "与磁盘对比"复用同一套拍平/比较逻辑,只是把左侧换成当前 state 的渲染值.
//! secret 字段只显示"变/没变",不打印明文.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use serde_json::Value;

use crate::io::ConfigenFormat;

/// 一条差异.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffEntry {
    pub key: String,
    pub kind: DiffKind,
    pub left: Option<Value>,
    pub right: Option<Value>,
    pub secret: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffKind {
    Added,
    Removed,
    Changed,
    TypeChanged,
}

/// 读文件/`-` → 拍平为 `BTreeMap<点号路径, Value>`.
pub(crate) fn load_flat(
    path: &str,
    format: Option<ConfigenFormat>,
) -> Result<BTreeMap<String, Value>, String> {
    let raw = if path == "-" {
        let mut buf = String::new();
        std::io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| format!("读取 stdin 失败:{e}"))?;
        buf
    } else {
        std::fs::read_to_string(path).map_err(|e| format!("读取 {path} 失败:{e}"))?
    };
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let fmt = format.unwrap_or_else(|| {
        let p = Path::new(path);
        match p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
        {
            Some(e) if e == "toml" => ConfigenFormat::Toml,
            _ => ConfigenFormat::Json,
        }
    });
    let value: Value = match fmt {
        ConfigenFormat::Json => {
            serde_json::from_str(raw).map_err(|e| format!("解析 {path} JSON 失败:{e}"))?
        }
        ConfigenFormat::Toml => {
            let t: toml::Value =
                toml::from_str(raw).map_err(|e| format!("解析 {path} TOML 失败:{e}"))?;
            serde_json::to_value(t).map_err(|e| format!("转换 {path} TOML 失败:{e}"))?
        }
    };
    if !value.is_object() {
        return Err(format!("{path} 顶层必须是 object/table"));
    }
    let mut out = BTreeMap::new();
    flatten("", &value, &mut out);
    Ok(out)
}

fn flatten(prefix: &str, value: &Value, out: &mut BTreeMap<String, Value>) {
    match value {
        Value::Object(map) => {
            // 空对象是原子值(key_value 字段允许 {}),展开循环不会产出任何条目;
            // 不在这里收住,merge 会把「字段存在但为空」静默变成「字段不存在」.
            if map.is_empty() && !prefix.is_empty() {
                out.insert(prefix.to_string(), value.clone());
                return;
            }
            for (k, v) in map {
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten(&key, v, out);
            }
        }
        Value::Array(_) => {
            // 数组作为整体比较 / 合并:展开成 [i] 会逼 merge 去重建数组边界,
            // 而配置里的数组(标签、多选)本来就是原子值.
            out.insert(prefix.to_string(), value.clone());
        }
        _ => {
            out.insert(prefix.to_string(), value.clone());
        }
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    // 先按整数精确比较:>2^53 的值转 f64 会丢位,两个不同整数会被判等.
    // 正整数在 JSON 里是 u64、TOML 里是 i64,`as_i64` 对能装下的 u64 也成功,
    // 所以跨格式同值仍判等;装不下的 u64 再走 u64 分支.
    if let (Some(x), Some(y)) = (a.as_i64(), b.as_i64()) {
        return x == y;
    }
    if let (Some(x), Some(y)) = (a.as_u64(), b.as_u64()) {
        return x == y;
    }
    if let (Some(x), Some(y)) = (a.as_f64(), b.as_f64()) {
        return x == y;
    }
    a == b
}

fn kind_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// 对比两份已拍平的配置.key 并集按字典序输出.
pub fn diff_flat(
    schema: &crate::schema::ConfigSchema,
    left: &BTreeMap<String, Value>,
    right: &BTreeMap<String, Value>,
) -> Vec<DiffEntry> {
    let secret_keys: std::collections::HashSet<&str> = schema
        .all_items()
        .into_iter()
        .filter(|i| i.secret.unwrap_or(false))
        .map(|i| i.key.as_str())
        .collect();
    let mut keys: std::collections::BTreeSet<&String> = std::collections::BTreeSet::new();
    keys.extend(left.keys());
    keys.extend(right.keys());
    let mut out = Vec::new();
    for key in keys {
        let l = left.get(key);
        let r = right.get(key);
        let secret = secret_keys.contains(key.as_str());
        match (l, r) {
            (None, Some(v)) => out.push(DiffEntry {
                key: key.clone(),
                kind: DiffKind::Added,
                left: None,
                right: Some(v.clone()),
                secret,
            }),
            (Some(v), None) => out.push(DiffEntry {
                key: key.clone(),
                kind: DiffKind::Removed,
                left: Some(v.clone()),
                right: None,
                secret,
            }),
            (Some(a), Some(b)) if values_equal(a, b) => {}
            (Some(a), Some(b)) => {
                let kind = if kind_name(a) != kind_name(b) {
                    DiffKind::TypeChanged
                } else {
                    DiffKind::Changed
                };
                out.push(DiffEntry {
                    key: key.clone(),
                    kind,
                    left: Some(a.clone()),
                    right: Some(b.clone()),
                    secret,
                });
            }
            (None, None) => {}
        }
    }
    out
}

fn show_value(v: &Value, secret: bool) -> String {
    if secret {
        return "<redacted>".to_string();
    }
    serde_json::to_string(v).unwrap_or_else(|_| "<invalid>".to_string())
}

pub fn render_text(entries: &[DiffEntry]) -> String {
    let mut out = String::new();
    for e in entries {
        let left = e.left.as_ref().map(|v| show_value(v, e.secret));
        let right = e.right.as_ref().map(|v| show_value(v, e.secret));
        match e.kind {
            DiffKind::Added => {
                out.push_str(&format!("+ {}: {}\n", e.key, right.unwrap_or_default()))
            }
            DiffKind::Removed => {
                out.push_str(&format!("- {}: {}\n", e.key, left.unwrap_or_default()))
            }
            DiffKind::Changed => out.push_str(&format!(
                "~ {}: {} -> {}\n",
                e.key,
                left.unwrap_or_default(),
                right.unwrap_or_default()
            )),
            DiffKind::TypeChanged => out.push_str(&format!(
                "! {}: {} ({}) -> {} ({})\n",
                e.key,
                left.unwrap_or_default(),
                e.left.as_ref().map(kind_name).unwrap_or("?"),
                right.unwrap_or_default(),
                e.right.as_ref().map(kind_name).unwrap_or("?")
            )),
        }
    }
    out
}

fn render_json(entries: &[DiffEntry]) -> String {
    let rows: Vec<Value> = entries
        .iter()
        .map(|e| {
            serde_json::json!({
                "key": e.key,
                "kind": match e.kind {
                    DiffKind::Added => "added",
                    DiffKind::Removed => "removed",
                    DiffKind::Changed => "changed",
                    DiffKind::TypeChanged => "type_changed",
                },
                "left": if e.secret { Value::String("<redacted>".into()) } else { e.left.clone().unwrap_or(Value::Null) },
                "right": if e.secret { Value::String("<redacted>".into()) } else { e.right.clone().unwrap_or(Value::Null) },
                "secret": e.secret,
            })
        })
        .collect();
    serde_json::json!({ "changed": rows }).to_string()
}

/// CLI 入口.返回进程退出码.
pub fn run_diff(
    schema_path: &Path,
    left: &str,
    right: &str,
    format: Option<ConfigenFormat>,
    json: bool,
    exit_code: bool,
) -> i32 {
    if left == "-" && right == "-" {
        crate::cli::write_stderr("left 与 right 不能同时是 -\n");
        return 2;
    }
    let schema =
        match crate::cli::query::load_schema_for_diff(&crate::schema::expand_tilde(schema_path)) {
            Ok(s) => s,
            Err(e) => {
                crate::cli::write_stderr(&format!("{e}\n"));
                return 2;
            }
        };
    let left_path = if left == "-" {
        left.to_string()
    } else {
        crate::schema::expand_tilde(Path::new(left))
            .display()
            .to_string()
    };
    let right_path = if right == "-" {
        right.to_string()
    } else {
        crate::schema::expand_tilde(Path::new(right))
            .display()
            .to_string()
    };
    let l = match load_flat(&left_path, format) {
        Ok(v) => v,
        Err(e) => {
            crate::cli::write_stderr(&format!("{e}\n"));
            return 2;
        }
    };
    let r = match load_flat(&right_path, format) {
        Ok(v) => v,
        Err(e) => {
            crate::cli::write_stderr(&format!("{e}\n"));
            return 2;
        }
    };
    let entries = diff_flat(&schema, &l, &r);
    if json {
        crate::cli::write_stdout(&format!("{}\n", render_json(&entries)));
    } else if entries.is_empty() {
        crate::cli::write_stdout("no differences\n");
    } else {
        crate::cli::write_stdout(&render_text(&entries));
    }
    if exit_code && !entries.is_empty() {
        1
    } else {
        0
    }
}
