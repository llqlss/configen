//! `configen init`:从一份现有配置文件反推 schema.
//!
//! 只做保守推断:标量按 JSON 类型映射,字符串数组 → string_list,对象递归拍平;
//! 对象数组 / null / 混合数组不猜,跳过并把 key 写进结果.首段分组用 `groups[]`
//! 显式声明,key 仍是完整点号路径,所以写回时能还原嵌套结构.

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub fn run_init(
    config_path: &Path,
    output: Option<&Path>,
    force: bool,
    json_out: bool,
    defaults: &str,
) -> i32 {
    let config_path = &crate::schema::expand_tilde(config_path);
    let raw = match std::fs::read_to_string(config_path) {
        Ok(s) => s,
        Err(e) => return err(&format!("读取 {} 失败:{e}", config_path.display())),
    };
    let ext = config_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let value: Value = match if ext == "toml" {
        toml::from_str::<toml::Value>(&raw)
            .map_err(|e| e.to_string())
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
    } else {
        serde_json::from_str(&raw).map_err(|e| e.to_string())
    } {
        Ok(v) => v,
        Err(e) => return err(&format!("解析 {} 失败:{e}", config_path.display())),
    };
    let obj = match value {
        Value::Object(m) => m,
        _ => return err("配置文件顶层必须是 object"),
    };
    let mut flat = BTreeMap::new();
    let mut skipped = Vec::new();
    flatten(&obj, "", &mut flat, &mut skipped);
    let mut configs = Vec::new();
    let mut grouped = BTreeMap::<String, Vec<Value>>::new();
    for (key, val) in &flat {
        let Some(ty) = infer_type(val) else {
            skipped.push(key.clone());
            continue;
        };
        // 默认取类型零值,避免把现有配置里的 secret/环境值抄进 schema(会被提交、
        // 复制、分享).显式 `--defaults current` 才复制当前值.
        let default = if defaults == "current" {
            val.clone()
        } else {
            type_default(ty)
        };
        let label = key.rsplit('.').next().unwrap_or(key).to_string();
        let mut item = json!({
            "key": key,
            "label": label,
            "type": ty,
            "default": default,
        });
        if let Some((group, _)) = key.split_once('.') {
            item["group"] = Value::String(group.to_string());
            grouped.entry(group.to_string()).or_default().push(item);
        } else {
            configs.push(item);
        }
    }
    if configs.is_empty() && grouped.is_empty() {
        return err("没有可推断的字段(对象数组 / null / 混合数组不猜)");
    }
    let out_path = match output {
        Some(p) => {
            let p = crate::schema::expand_tilde(p);
            if same_path(&p, config_path) {
                return err("输出路径不能与输入配置相同;那会覆盖原配置");
            }
            p
        }
        None => {
            let candidate = config_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join("schema.json");
            // 输入本身就叫 schema.json 时,默认输出会覆盖输入.换一个名字.
            if same_path(&candidate, config_path) {
                config_path.with_extension("schema.json")
            } else {
                candidate
            }
        }
    };
    if out_path.exists() && !force {
        return err(&format!("{} 已存在;加 --force 覆盖", out_path.display()));
    }
    let format = if ext == "toml" { "toml" } else { "json" };
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        return err(&format!("创建目录 {} 失败:{e}", parent.display()));
    }
    let cfg_dir = config_path.parent().and_then(|p| p.canonicalize().ok());
    let out_dir = out_path.parent().and_then(|p| p.canonicalize().ok());
    let rel = if cfg_dir.is_some() && cfg_dir == out_dir {
        PathBuf::from(config_path.file_name().unwrap_or_default())
    } else {
        // output 指向 schema 目录之外时,用绝对路径;否则写回会解析到错误位置.
        config_path
            .canonicalize()
            .unwrap_or_else(|_| config_path.to_path_buf())
    };
    let mut schema = json!({
        "title": config_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("config"),
        "output": { "path": rel, "format": format },
        "configs": configs,
    });
    if !grouped.is_empty() {
        schema["groups"] = Value::Array(
            grouped
                .iter()
                .map(|(key, items)| json!({"key": key, "label": key, "items": items}))
                .collect(),
        );
    }
    let field_count = configs.len() + grouped.values().map(Vec::len).sum::<usize>();
    // 输出 schema 的格式按输出文件扩展名决定,而不是跟着输入配置走:
    // `configen init config.toml --output schema.toml` 应该得到 TOML schema.
    let out_ext = out_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let text = if out_ext == "toml" {
        match toml::to_string_pretty(&schema) {
            Ok(s) => s,
            Err(e) => return err(&format!("渲染 TOML schema 失败:{e}")),
        }
    } else {
        match serde_json::to_string_pretty(&schema) {
            Ok(mut s) => {
                s.push('\n');
                s
            }
            Err(e) => return err(&format!("渲染 schema 失败:{e}")),
        }
    };
    if let Err(e) = crate::io::write_bytes_atomic(&out_path, text.as_bytes()) {
        return err(&format!("写 {} 失败:{e}", out_path.display()));
    }
    if json_out {
        crate::cli::write_stdout(&format!(
            "{}\n",
            json!({
                "schema": out_path.display().to_string(),
                "fields": field_count,
                "skipped": skipped,
            })
        ));
    } else {
        crate::cli::write_stdout(&human_summary(&out_path, field_count, &skipped));
    }
    0
}

/// 普通文本输出:列出跳过的字段名,避免用户只看 "skipped 2" 却不知道漏了什么.
fn human_summary(out_path: &Path, field_count: usize, skipped: &[String]) -> String {
    let skipped_note = if skipped.is_empty() {
        String::new()
    } else {
        format!(", skipped {}", skipped.len())
    };
    let mut out = format!(
        "wrote {} ({} fields{})\n",
        out_path.display(),
        field_count,
        skipped_note
    );
    if !skipped.is_empty() {
        out.push_str(&format!("未推断的字段(需手写): {}\n", skipped.join(", ")));
    }
    out.push_str(&format!(
        "下一步: configen edit {}\n",
        shell_quote(&out_path.display().to_string())
    ));
    out
}

fn shell_quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-+:@~".contains(c))
    {
        return value.to_string();
    }
    super::install::shell_quote(value)
}

fn flatten(
    obj: &serde_json::Map<String, Value>,
    prefix: &str,
    out: &mut BTreeMap<String, Value>,
    skipped: &mut Vec<String>,
) {
    for (k, v) in obj {
        let key = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        match v {
            Value::Object(m) => flatten(m, &key, out, skipped),
            Value::Array(items) => {
                if items.iter().all(|x| x.is_string()) {
                    out.insert(key, v.clone());
                } else {
                    skipped.push(key);
                }
            }
            Value::Null => skipped.push(key),
            _ => {
                out.insert(key, v.clone());
            }
        }
    }
}

fn infer_type(value: &Value) -> Option<&'static str> {
    match value {
        Value::Bool(_) => Some("boolean"),
        Value::Number(n) if n.is_i64() || n.is_u64() => Some("integer"),
        Value::Number(_) => Some("number"),
        Value::String(_) => Some("string"),
        Value::Array(items) if items.iter().all(|x| x.is_string()) => Some("string_list"),
        _ => None,
    }
}

fn type_default(ty: &str) -> Value {
    match ty {
        "boolean" => json!(false),
        "integer" => json!(0),
        "number" => json!(0.0),
        "string_list" => json!([]),
        _ => json!(""),
    }
}

/// 两个路径是否指向同一个文件.输出可能尚不存在,`canonicalize_path` 会解析父目录.
fn same_path(a: &Path, b: &Path) -> bool {
    crate::watcher::canonicalize_path(a) == crate::watcher::canonicalize_path(b)
}

fn err(msg: &str) -> i32 {
    crate::cli::write_stderr(&format!("{msg}\n"));
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_json(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn human_summary_names_skipped_fields_and_next_command() {
        let text = human_summary(
            Path::new("schema.json"),
            1,
            &["servers".into(), "maybe".into()],
        );
        assert!(text.contains("skipped 2"));
        assert!(text.contains("未推断的字段(需手写): servers, maybe"));
        assert!(text.contains("下一步: configen edit schema.json"));
        let clean = human_summary(Path::new("schema.json"), 2, &[]);
        assert!(!clean.contains("未推断"), "没有跳过字段时不要提: {clean}");
        assert_eq!(shell_quote("sub dir/schema.json"), "'sub dir/schema.json'");
        assert_eq!(shell_quote("it's.json"), "'it'\\''s.json'");
        assert!(
            human_summary(Path::new("sub dir/schema.json"), 1, &[])
                .contains("下一步: configen edit 'sub dir/schema.json'")
        );
    }

    #[test]
    fn init_infers_nested_keys_and_groups() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("config.json");
        std::fs::write(
            &cfg,
            r#"{"server":{"port":9090,"host":"x"},"name":"n","tags":["a","b"]}"#,
        )
        .unwrap();
        let schema = dir.path().join("schema.json");
        assert_eq!(run_init(&cfg, Some(&schema), false, false, "type"), 0);
        let v = read_json(&schema);
        assert_eq!(v["output"]["path"], "config.json");
        let groups = v["groups"].as_array().unwrap();
        let total = v["configs"].as_array().unwrap().len()
            + groups
                .iter()
                .map(|g| g["items"].as_array().unwrap().len())
                .sum::<usize>();
        assert_eq!(total, 4);
        assert!(groups.iter().any(|g| {
            g["key"] == "server"
                && g["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|i| i["key"] == "server.port" && i["type"] == "integer")
        }));
    }

    #[test]
    fn init_skips_objects_inside_arrays() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("config.json");
        std::fs::write(&cfg, r#"{"a":1,"rows":[{"x":1}]}"#).unwrap();
        let schema = dir.path().join("schema.json");
        assert_eq!(run_init(&cfg, Some(&schema), false, false, "type"), 0);
        let v = read_json(&schema);
        assert_eq!(v["configs"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn init_defaults_to_type_zero_values_not_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("config.json");
        std::fs::write(
            &cfg,
            r#"{"api_key":"hunter2","port":9090,"enabled":true,"tags":["a"]}"#,
        )
        .unwrap();
        let typed = dir.path().join("typed.json");
        assert_eq!(run_init(&cfg, Some(&typed), false, false, "type"), 0);
        let v = read_json(&typed);
        let defaults: serde_json::Map<String, Value> = v["configs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| (i["key"].as_str().unwrap().to_string(), i["default"].clone()))
            .collect();
        assert_eq!(defaults["api_key"], json!(""));
        assert_eq!(defaults["port"], json!(0));
        assert_eq!(defaults["enabled"], json!(false));
        assert_eq!(defaults["tags"], json!([]));

        let current = dir.path().join("current.json");
        assert_eq!(run_init(&cfg, Some(&current), false, false, "current"), 0);
        let v = read_json(&current);
        assert_eq!(v["configs"][0]["default"], json!("hunter2"));
    }

    #[test]
    fn init_writes_toml_schema_for_toml_output() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("config.json");
        std::fs::write(&cfg, r#"{"server":{"port":9090},"tags":["a"]}"#).unwrap();
        let schema = dir.path().join("schema.toml");
        assert_eq!(run_init(&cfg, Some(&schema), false, false, "type"), 0);
        let text = std::fs::read_to_string(&schema).unwrap();
        let parsed: crate::schema::ConfigSchema = toml::from_str(&text).unwrap();
        assert_eq!(
            parsed.output.as_ref().unwrap().path,
            std::path::PathBuf::from("config.json")
        );
        assert_eq!(parsed.groups.as_ref().map(Vec::len), Some(1));
    }

    #[test]
    fn init_refuses_to_overwrite_its_input_config() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("app.json");
        std::fs::write(&cfg, r#"{"port":8080}"#).unwrap();
        let before = std::fs::read_to_string(&cfg).unwrap();
        assert_eq!(run_init(&cfg, Some(&cfg), true, false, "type"), 1);
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), before);
    }

    #[test]
    fn init_default_output_does_not_collide_with_schema_named_input() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("schema.json");
        std::fs::write(&cfg, r#"{"port":8080}"#).unwrap();
        let before = std::fs::read_to_string(&cfg).unwrap();
        assert_eq!(run_init(&cfg, None, false, false, "type"), 0);
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), before);
        assert!(dir.path().join("schema.schema.json").is_file());
    }

    #[test]
    fn init_refuses_to_overwrite_without_force() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("config.json");
        std::fs::write(&cfg, r#"{"a":1}"#).unwrap();
        let schema = dir.path().join("schema.json");
        std::fs::write(&schema, "x").unwrap();
        assert_eq!(run_init(&cfg, Some(&schema), false, false, "type"), 1);
        assert_eq!(std::fs::read_to_string(&schema).unwrap(), "x");
        assert_eq!(run_init(&cfg, Some(&schema), true, false, "type"), 0);
    }
}

#[cfg(test)]
mod nested_only_tests {
    use super::*;

    #[test]
    fn init_accepts_nested_only_config() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("config.json");
        std::fs::write(&cfg, r#"{"server":{"port":9090,"host":"x"}}"#).unwrap();
        let schema = dir.path().join("schema.json");
        assert_eq!(run_init(&cfg, Some(&schema), false, false, "type"), 0);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&schema).unwrap()).unwrap();
        assert!(v["configs"].as_array().unwrap().is_empty());
        assert_eq!(v["groups"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn init_output_outside_schema_dir_stays_resolvable() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_dir = dir.path().join("configs");
        let schema_dir = dir.path().join("schemas");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        std::fs::create_dir_all(&schema_dir).unwrap();
        let cfg = cfg_dir.join("app.json");
        std::fs::write(&cfg, r#"{"port":8080}"#).unwrap();
        let schema = schema_dir.join("app.schema.json");
        assert_eq!(run_init(&cfg, Some(&schema), false, false, "type"), 0);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&schema).unwrap()).unwrap();
        let declared = std::path::Path::new(v["output"]["path"].as_str().unwrap());
        let resolved = if declared.is_absolute() {
            declared.to_path_buf()
        } else {
            schema_dir.join(declared)
        };
        assert_eq!(
            resolved.canonicalize().unwrap(),
            cfg.canonicalize().unwrap()
        );
    }
}
