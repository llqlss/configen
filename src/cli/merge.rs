//! `configen merge`:按字段选择 mine / theirs 并写出合并结果.
//!
//! 这是字段级合并的 CLI 引擎;GUI 的「与磁盘对比」可以复用同一套 flat map 语义.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

/// 合并两份配置;冲突字段按 `prefer_mine` 选择.
pub fn run_merge(
    schema_path: &Path,
    left: &str,
    right: &str,
    prefer_mine: bool,
    output: Option<&Path>,
) -> i32 {
    let schema_path = &crate::schema::expand_tilde(schema_path);
    let output = output.map(crate::schema::expand_tilde);
    let left = crate::schema::expand_tilde(Path::new(left));
    let right = crate::schema::expand_tilde(Path::new(right));
    let left = left.to_string_lossy().into_owned();
    let right = right.to_string_lossy().into_owned();
    let schema = match crate::cli::query::load_schema_for_diff(schema_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("merge: {e}");
            return 2;
        }
    };
    if left == "-" && right == "-" {
        eprintln!("merge: left 和 right 不能同时读 stdin");
        return 2;
    }

    let left_map = match crate::cli::diff::load_flat(&left, None) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("merge: {e}");
            return 2;
        }
    };
    let right_map = match crate::cli::diff::load_flat(&right, None) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("merge: {e}");
            return 2;
        }
    };

    let items = schema.all_items();
    let keys: BTreeSet<&String> = left_map.keys().chain(right_map.keys()).collect();
    let mut merged: BTreeMap<String, Value> = BTreeMap::new();
    for key in keys {
        // key_value 是原子对象,拍平后会变成 `labels.a` 这样的子键 —— 归属到
        // 声明它的 `labels`;其余字段只认精确 key.
        let item = items.iter().find(|i| i.key == *key).copied().or_else(|| {
            items.iter().copied().find(|i| {
                i.r#type == crate::schema::ConfigType::KeyValue
                    && key
                        .strip_prefix(i.key.as_str())
                        .is_some_and(|rest| rest.starts_with('.'))
            })
        });
        if item.is_none() {
            continue;
        }
        let l = left_map.get(key);
        let r = right_map.get(key);
        let value = match (l, r) {
            (Some(a), Some(b)) if a == b => a.clone(),
            (Some(a), Some(b)) => {
                if prefer_mine {
                    a.clone()
                } else {
                    b.clone()
                }
            }
            (Some(a), None) => a.clone(),
            (None, Some(b)) => b.clone(),
            (None, None) => continue,
        };
        merged.insert(key.clone(), value);
    }

    // 合并结果必须仍是 schema 能解析的配置;否则用户拿到的是一份"看起来合并成功、
    // 启动时字段被静默回退"的文件.类型不符直接拒绝,不写半成品.
    for (key, value) in &merged {
        let Some(item) = items.iter().find(|i| i.key == *key).copied().or_else(|| {
            items.iter().copied().find(|i| {
                i.r#type == crate::schema::ConfigType::KeyValue
                    && key
                        .strip_prefix(i.key.as_str())
                        .is_some_and(|rest| rest.starts_with('.'))
            })
        }) else {
            continue;
        };
        // key_value 的子键是拍平后的字符串叶子,不是完整 object —— 单独校验.
        let matches = if item.r#type == crate::schema::ConfigType::KeyValue && key != &item.key {
            value.is_string()
        } else {
            crate::schema::value_matches_item_type(value, item)
        };
        if !matches {
            eprintln!("merge: {key} 的值与 schema 类型不符: {value}");
            return 2;
        }
    }
    let mut root = serde_json::Map::with_capacity(merged.len());
    for (key, value) in &merged {
        let segments = crate::schema::key_segments(key);
        crate::schema::insert_at_path(&mut root, &segments, value.clone());
    }
    let root = Value::Object(root);
    let format = output
        .as_ref()
        .and_then(|p| p.extension())
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("toml"))
        .map(|toml| {
            if toml {
                crate::schema::OutputFormat::Toml
            } else {
                crate::schema::OutputFormat::Json
            }
        })
        .unwrap_or(crate::schema::OutputFormat::Json);
    let body = match format {
        crate::schema::OutputFormat::Json => match serde_json::to_string_pretty(&root) {
            Ok(s) => format!("{s}\n"),
            Err(e) => {
                eprintln!("merge: 序列化失败: {e}");
                return 2;
            }
        },
        crate::schema::OutputFormat::Toml => match toml::to_string_pretty(&root) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("merge: TOML 序列化失败: {e}");
                return 2;
            }
        },
    };
    if let Some(path) = output.as_deref() {
        if crate::watcher::canonicalize_path(path) == crate::watcher::canonicalize_path(schema_path)
        {
            eprintln!("merge: --output 不能是 schema 文件");
            return 2;
        }
        for (name, input) in [("left", &left), ("right", &right)] {
            if input != "-"
                && crate::watcher::canonicalize_path(path)
                    == crate::watcher::canonicalize_path(std::path::Path::new(input))
            {
                eprintln!("merge: --output 不能是 {name} 输入文件");
                return 2;
            }
        }
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            eprintln!("merge: 建目录失败: {e}");
            return 2;
        }
        if let Err(e) = crate::io::write_bytes_atomic(path, body.as_bytes()) {
            eprintln!("merge: 写 {} 失败: {e}", path.display());
            return 2;
        }
        println!("merged {} fields into {}", merged.len(), path.display());
    } else {
        print!("{body}");
    }
    0
}
