//! 只读 MCP stdio server:把 schema / values / validation 暴露给 agent.
//!
//! 第一版明确只读、不执行 action、不写盘;secret 字段值在 `get_values` 中打码.

use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::{Value, json};

use crate::schema::{ConfigSchema, OutputFormat};

/// 处理一条 JSON-RPC 请求;通知返回 None.
pub fn handle_request(schema: &ConfigSchema, request: &Value) -> Option<Value> {
    handle_request_at(schema, None, request)
}

/// 与 `handle_request` 相同,但允许指定 schema 所在目录,用于解析相对 output 路径.
pub fn handle_request_at(
    schema: &ConfigSchema,
    base_dir: Option<&Path>,
    request: &Value,
) -> Option<Value> {
    let id = request.get("id")?.clone();
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "configen", "version": env!("CARGO_PKG_VERSION") }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => call_tool(
            schema,
            base_dir,
            request.get("params").unwrap_or(&Value::Null),
        ),
        _ => Err((-32601, format!("method not found: {method}"))),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    })
}

fn tools() -> Value {
    json!([
        {
            "name": "schema_summary",
            "description": "Return the schema title and declared fields (key/type/label/constraints). Read-only.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_values",
            "description": "Read current output values for the schema. secret fields are redacted. Read-only.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "validate_values",
            "description": "Validate a values object against the schema without writing. secret fields are redacted in errors.",
            "inputSchema": {
                "type": "object",
                "properties": { "values": { "type": "object" } },
                "required": ["values"]
            }
        }
    ])
}

fn call_tool(
    schema: &ConfigSchema,
    base_dir: Option<&Path>,
    params: &Value,
) -> Result<Value, (i32, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((-32602, "missing tool name".to_string()))?;
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    match name {
        "schema_summary" => Ok(tool_result(schema_summary(schema))),
        "get_values" => {
            let values = read_values(schema, base_dir).map_err(|e| (-32000, e))?;
            Ok(tool_result(json!({ "values": values })))
        }
        "validate_values" => {
            let values = args
                .get("values")
                .and_then(Value::as_object)
                .ok_or((-32602, "values must be an object".to_string()))?;
            let problems = validate_values(schema, values);
            Ok(tool_result(
                json!({ "ok": problems.is_empty(), "problems": problems }),
            ))
        }
        _ => Err((-32602, format!("unknown tool: {name}"))),
    }
}

fn tool_result(value: Value) -> Value {
    let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string());
    json!({ "content": [{ "type": "text", "text": text }], "isError": false })
}

fn schema_summary(schema: &ConfigSchema) -> Value {
    let fields: Vec<Value> = schema
        .all_items()
        .iter()
        .map(|item| {
            json!({
                "key": item.key,
                "label": item.label,
                "type": crate::cli::type_name(item.r#type),
                "default": if item.secret.unwrap_or(false) { Value::Null } else { item.default.clone() },
                "secret": item.secret.unwrap_or(false),
                "hidden": item.hidden,
                "disabled": item.disabled,
                "min": item.min,
                "max": item.max,
                "step": item.step,
                "pattern": item.pattern,
                "options": item.options,
            })
        })
        .collect();
    json!({
        "title": schema.title,
        "field_count": fields.len(),
        "fields": fields,
        "output": schema.output.as_ref().map(|o| json!({
            "path": o.path,
            "format": match o.format { OutputFormat::Json => "json", OutputFormat::Toml => "toml" },
            "history": o.history,
        })),
    })
}

fn read_values(schema: &ConfigSchema, base_dir: Option<&Path>) -> Result<Value, String> {
    let Some(output) = schema.output.as_ref() else {
        return Ok(json!({}));
    };
    let expanded = crate::schema::expand_tilde(&output.path);
    let path = if expanded.is_absolute() {
        expanded
    } else if let Some(base) = base_dir {
        base.join(expanded)
    } else {
        expanded
    };
    let fmt = match output.format {
        OutputFormat::Json => crate::io::ConfigenFormat::Json,
        OutputFormat::Toml => crate::io::ConfigenFormat::Toml,
    };
    if !path.exists() {
        return Ok(json!({}));
    }
    let flat = crate::cli::diff::load_flat(&path.to_string_lossy(), Some(fmt))?;
    let secrets: std::collections::HashSet<&str> = schema
        .all_items()
        .iter()
        .filter(|i| i.secret.unwrap_or(false))
        .map(|i| i.key.as_str())
        .collect();
    let mut out = serde_json::Map::new();
    for (key, value) in flat {
        if secrets.contains(key.as_str()) {
            out.insert(key, Value::String("<redacted>".to_string()));
        } else {
            out.insert(key, value);
        }
    }
    Ok(Value::Object(out))
}

/// 精确 key 或 key_value 子键(`labels.a`)的归属 item.
/// 第二个返回值表示是否为子键.
fn find_owning_item<'a>(
    items: &[&'a crate::schema::ConfigItem],
    key: &str,
) -> Option<(&'a crate::schema::ConfigItem, bool)> {
    if let Some(item) = items.iter().find(|i| i.key == key) {
        return Some((*item, false));
    }
    items
        .iter()
        .find(|i| {
            i.r#type == crate::schema::ConfigType::KeyValue
                && key
                    .strip_prefix(&i.key)
                    .is_some_and(|rest| rest.starts_with('.'))
        })
        .map(|i| (*i, true))
}

fn validate_values(schema: &ConfigSchema, values: &serde_json::Map<String, Value>) -> Vec<Value> {
    let items = schema.all_items();
    let mut problems = Vec::new();
    for (key, value) in values {
        let Some((item, is_subkey)) = find_owning_item(&items, key) else {
            problems.push(json!({ "key": key, "kind": "unknown_key" }));
            continue;
        };
        // key_value 的子键只接受字符串;min/max/pattern 等字段级约束不适用.
        if is_subkey {
            if !value.is_string() {
                problems.push(json!({ "key": key, "kind": "wrong_type" }));
            }
            continue;
        }
        if !crate::schema::validate::value_matches_item_type(value, item) {
            problems.push(json!({ "key": key, "kind": "wrong_type" }));
            continue;
        }
        if let Some(min) = item.min
            && value.as_f64().is_some_and(|v| v < min)
        {
            problems.push(json!({ "key": key, "kind": "out_of_range", "min": min }));
        }
        if let Some(max) = item.max
            && value.as_f64().is_some_and(|v| v > max)
        {
            problems.push(json!({ "key": key, "kind": "out_of_range", "max": max }));
        }
        if let Some(step) = item.step.filter(|v| *v > 0.0)
            && let Some(n) = value.as_f64()
        {
            let base = item.min.unwrap_or(0.0);
            let rem = (n - base) / step;
            if (rem - rem.round()).abs() > 1e-6 {
                problems.push(json!({ "key": key, "kind": "step_mismatch", "step": step }));
            }
        }
        if let Some(pattern) = &item.pattern
            && let Some(text) = value.as_str()
            && !text.is_empty()
            && let Ok(re) = regex::Regex::new(pattern)
            && !re.is_match(text)
        {
            problems.push(json!({ "key": key, "kind": "pattern_mismatch", "pattern": pattern }));
        }
    }
    problems
}

/// 启动 stdio 循环;读到 EOF 退出.
pub fn run_mcp(schema_path: Option<&Path>) -> i32 {
    let schema_path = schema_path.map(crate::schema::expand_tilde);
    let schema = match schema_path.as_deref() {
        Some(path) => match crate::cli::query::load_schema_for_diff(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("mcp: {e}");
                return 2;
            }
        },
        None => crate::schema::default_schema(),
    };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<Value>(line) else {
            let err = json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "parse error" } });
            let _ = writeln!(stdout, "{err}");
            let _ = stdout.flush();
            continue;
        };
        if let Some(response) = handle_request_at(
            &schema,
            schema_path.as_deref().and_then(Path::parent),
            &request,
        ) {
            let _ = writeln!(stdout, "{response}");
            let _ = stdout.flush();
        }
    }
    0
}
