//! `configen set`:无头改配置(默认不执行 action).
//!
//! 值解析按 schema 类型走:`true`/`1`/`1.5` 只对 boolean/integer/number;
//! 字符串保持原样;数组/对象用 `--set-json key=<json>` 明确 JSON 语义.
//! 未声明 key、类型不匹配都报错,不偷偷创建.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::cli::doctor::{nearest_existing_dir, parent_or_dot};
use crate::schema::{ConfigItem, ConfigSchema, OutputFormat};
use crate::state::AppState;

fn err(msg: impl Into<String>) -> i32 {
    crate::cli::write_stderr(&format!("{}\n", msg.into()));
    1
}

fn resolve_output(
    schema_path: &Path,
    schema: &ConfigSchema,
    file: Option<&Path>,
) -> Result<(PathBuf, OutputFormat), String> {
    let out = schema
        .output
        .as_ref()
        .ok_or_else(|| "schema 没有 output 段;用 --file 指定目标".to_string())?;
    let path = match file {
        Some(p) => crate::schema::expand_tilde(p),
        None => {
            let p = crate::schema::expand_tilde(&out.path);
            if p.is_absolute() {
                p
            } else {
                schema_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(p)
            }
        }
    };
    if crate::watcher::canonicalize_path(&path) == crate::watcher::canonicalize_path(schema_path) {
        return Err("输出路径不能与 schema 相同;那会把 schema 覆盖成配置".to_string());
    }
    let format = match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
    {
        Some(e) if e == "toml" => OutputFormat::Toml,
        Some(e) if e == "json" => OutputFormat::Json,
        _ => out.format,
    };
    Ok((path, format))
}

fn parse_scalar(item: &ConfigItem, raw: &str) -> Result<Value, String> {
    use crate::schema::ConfigType;
    let v = match item.r#type {
        ConfigType::Boolean => Value::Bool(match raw {
            "true" => true,
            "false" => false,
            _ => return Err(format!("{} 需要 true/false", item.key)),
        }),
        ConfigType::Integer => Value::Number(
            raw.parse::<i64>()
                .map_err(|_| format!("{} 需要整数", item.key))?
                .into(),
        ),
        ConfigType::Number => Value::Number(
            serde_json::Number::from_f64(
                raw.parse::<f64>()
                    .map_err(|_| format!("{} 需要数字", item.key))?,
            )
            .ok_or_else(|| format!("{} 不是有限数字", item.key))?,
        ),
        ConfigType::MultiEnum | ConfigType::StringList => {
            if raw.trim_start().starts_with('[') {
                serde_json::from_str::<Value>(raw)
                    .map_err(|e| format!("{} 的数组 JSON 非法:{e}", item.key))?
            } else {
                Value::Array(
                    raw.split(',')
                        .map(|s| Value::String(s.trim().to_string()))
                        .collect(),
                )
            }
        }
        ConfigType::KeyValue => serde_json::from_str::<Value>(raw)
            .map_err(|e| format!("{} 需要 JSON object:{e}", item.key))?,
        _ => Value::String(raw.to_string()),
    };
    Ok(v)
}

fn find_item<'a>(schema: &'a ConfigSchema, key: &str) -> Result<&'a ConfigItem, String> {
    schema
        .all_items()
        .into_iter()
        .find(|i| i.key == key)
        .ok_or_else(|| format!("schema 未声明 key:{key}"))
}

fn assignment_value(schema: &ConfigSchema, key: &str, raw: &str) -> Result<Value, String> {
    let item = find_item(schema, key)?;
    let value = parse_scalar(item, raw)?;
    if !crate::schema::value_matches_item_type(&value, item) {
        return Err(format!("{key} 的值类型与 schema 不符:{value}"));
    }
    Ok(value)
}

fn json_assignment(schema: &ConfigSchema, assignment: &str) -> Result<(String, Value), String> {
    let (key, raw) = assignment
        .split_once('=')
        .ok_or_else(|| format!("--set-json 需要 key=<json>:{assignment}"))?;
    let item = find_item(schema, key)?;
    let value: Value = serde_json::from_str(raw).map_err(|e| format!("{key} 的 JSON 非法:{e}"))?;
    if !crate::schema::value_matches_item_type(&value, item) {
        return Err(format!("{key} 的值类型与 schema 不符:{value}"));
    }
    Ok((key.to_string(), value))
}

/// 返回退出码.`assignments` 是位置参数 `key=value`.
#[allow(clippy::too_many_arguments)]
pub fn run_set(
    schema_path: &Path,
    assignments: &[String],
    set_json: &[String],
    file: Option<&Path>,
    format_arg: Option<OutputFormat>,
    dry_run: bool,
    json_out: bool,
    run_actions: bool,
    force: bool,
    check_only: bool,
    create_parents: bool,
) -> i32 {
    let schema_path = &crate::schema::expand_tilde(schema_path);
    let schema = match crate::cli::query::load_schema_for_diff(schema_path) {
        Ok(s) => s,
        Err(e) => return err(e),
    };
    // schema.output.create_parents 本身是写盘约定,默认 true;--create-parents 只是
    // 额外的显式开关,不能把 schema 已经允许的默认当成 false.
    let create_parents = create_parents || schema.output.as_ref().is_some_and(|o| o.create_parents);
    let expanded_schema = schema_path.clone();
    let (path, mut format) = match resolve_output(&expanded_schema, &schema, file) {
        Ok(v) => v,
        Err(e) => return err(e),
    };
    if let Some(f) = format_arg {
        format = f;
    }
    // 必须在读取旧值之前捕获指纹:若先 read、再在渲染后 capture,期间外部
    // 写入会被当成基线,set 会用旧 state 静默覆盖它.
    let expected = if force {
        None
    } else {
        crate::io::output_fingerprint(&path)
    };
    let existing = if path.exists() {
        match crate::io::read_output(&path, &schema, format) {
            Ok(v) => v,
            Err(e) => return err(format!("读取 {} 失败:{e}", path.display())),
        }
    } else {
        HashMap::new()
    };
    let mut state = AppState::from_schema_with_overrides(&schema, &existing);
    for a in assignments {
        let Some((key, raw)) = a.split_once('=') else {
            return err(format!("赋值需要 key=value:{a}"));
        };
        let value = match assignment_value(&schema, key, raw) {
            Ok(v) => v,
            Err(e) => return err(e),
        };
        state.values_mut().insert(key.to_string(), value);
    }
    for a in set_json {
        let (key, value) = match json_assignment(&schema, a) {
            Ok(v) => v,
            Err(e) => return err(e),
        };
        state.values_mut().insert(key, value);
    }
    let rendered = match crate::io::render_output(
        if path.exists() { Some(&path) } else { None },
        &schema,
        &state,
        format,
    ) {
        Ok(s) => s,
        Err(e) => return err(format!("渲染失败:{e}")),
    };
    if dry_run {
        crate::cli::write_stdout(&rendered);
        return 0;
    }
    if check_only {
        let parent = parent_or_dot(&path);
        if path.is_dir() {
            return 2;
        }
        let probe_dir = if parent.is_dir() {
            parent
        } else if create_parents {
            nearest_existing_dir(parent)
        } else {
            return 2;
        };
        // `--check` 的承诺是「现在写会不会在路径层失败」;父目录存在不等于可写,
        // 用一个唯一探测文件验证 create_new / 删除权限,不触碰 output 本身.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let probe = probe_dir.join(format!(
            ".configen-set-check-{}-{stamp}.tmp",
            std::process::id()
        ));
        if let Err(e) = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&probe)
        {
            if json_out {
                crate::cli::write_stdout(&format!(
                    "{}\n",
                    serde_json::json!({"path": path.display().to_string(), "ok": false, "error": e.to_string()})
                ));
            } else {
                crate::cli::write_stderr(&format!("not writable: {}\n", probe_dir.display()));
            }
            return 2;
        }
        let _ = std::fs::remove_file(&probe);
        if json_out {
            crate::cli::write_stdout(&format!(
                "{}\n",
                serde_json::json!({"path": path.display().to_string(), "ok": true})
            ));
        } else {
            crate::cli::write_stdout(&format!("ok: {}\n", path.display()));
        }
        return 0;
    }
    match crate::io::write_output_checked(
        &path,
        &schema,
        &state,
        create_parents,
        format,
        expected.as_ref(),
    ) {
        Ok(()) => {
            // 环境变量与 `--no-actions` 同义且优先级最高:docs/actions.md 明确
            // 「--no-actions / CONFIGEN_NO_ACTIONS 压过一切」.
            if run_actions
                && !crate::cli::env_truthy("CONFIGEN_NO_ACTIONS")
                && !dry_run
                && let Err(e) = run_save_actions(&schema, &state, &path)
            {
                crate::cli::write_stderr(&format!("{e}\n"));
                return 3;
            }
            if json_out {
                crate::cli::write_stdout(&format!(
                    "{}\n",
                    serde_json::json!({"path": path.display().to_string(), "written": true})
                ));
            } else {
                crate::cli::write_stdout(&format!("wrote {}\n", path.display()));
            }
            0
        }
        Err(e) => {
            let msg = e.short(crate::i18n::Lang::Zh);
            crate::cli::write_stderr(&format!("{}\n", msg));
            2
        }
    }
}

fn run_save_actions(
    schema: &crate::schema::ConfigSchema,
    state: &AppState,
    output_path: &Path,
) -> Result<(), String> {
    let Some(book) = schema.actions.as_ref() else {
        return Ok(());
    };
    let specs: Vec<crate::schema::ActionSpec> = book
        .specs_for(crate::schema::ActionTrigger::Save)
        .into_iter()
        .cloned()
        .collect();
    if specs.is_empty() {
        return Ok(());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let mut submitted = 0usize;
    let mut first_error = None;
    for spec in specs {
        let ctx = crate::schema::ActionContext::from_output_path(Some(output_path))
            .with_titles(None, schema.title.as_deref())
            .with_action_name(&spec.name);
        let base = spec.resolve_cwd(&ctx);
        let env_ctx = match base.as_deref() {
            Some(b) => crate::schema::WhenEnv::new(state).with_base(Some(b)),
            None => crate::schema::WhenEnv::new(state),
        };
        if !crate::schema::evaluate_action_when(spec.policy.when.as_ref(), &ctx, &env_ctx) {
            continue;
        }
        let plan = spec.plan(&ctx, &env_ctx, crate::i18n::Lang::Zh);
        if !plan.has_runnable() {
            continue;
        }
        crate::io::spawn_plan(plan, tx.clone());
        submitted += 1;
    }
    drop(tx);
    for _ in 0..submitted {
        match rx.recv_timeout(std::time::Duration::from_secs(300)) {
            Ok(summary) if summary.failed == 0 => {}
            Ok(summary) => {
                if first_error.is_none() {
                    first_error = Some(
                        summary
                            .first_failure
                            .clone()
                            .unwrap_or_else(|| format!("{} 执行失败", summary.origin)),
                    );
                }
            }
            Err(e) => return Err(format!("等待 save action 结果失败: {e}")),
        }
    }
    match first_error {
        Some(e) => Err(format!("save action 失败: {e}")),
        None => Ok(()),
    }
}
