//! `schema.schema.json` 的生成器.
//!
//! 这里只描述 **schema 本身的形状**(给编辑器 / 生成器用),不替代运行时校验:
//! 类型门控、`option_values` 的 label 映射、`when` 的求值都仍然由 Rust 侧负责.
//! 字段集合从 [`crate::schema::parse::config_item_keys`] / `schema_top_level_keys`
//! 现取,避免手写清单与 serde 结构各走一套.

use serde_json::{Value, json};

/// 生成 Draft 2020-12 meta-schema.
pub fn meta_schema() -> Value {
    let top_keys = crate::schema::parse::schema_top_level_keys();
    let mut top_props = serde_json::Map::new();
    for key in &top_keys {
        top_props.insert(key.clone(), top_property(key));
    }
    top_props.insert("$schema".into(), json!({ "type": "string" }));

    let item_keys = crate::schema::parse::config_item_keys();
    let mut item_props = serde_json::Map::new();
    for key in &item_keys {
        item_props.insert(key.clone(), item_property(key));
    }

    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://raw.githubusercontent.com/llqlss/configen/main/schema.schema.json",
        "title": "Configen schema",
        "description": "Configen schema file; field semantics are documented in docs/schema.md.",
        "type": "object",
        "additionalProperties": false,
        "properties": top_props,
        "required": ["configs"],
        "$defs": {
            "item": {
                "type": "object",
                "additionalProperties": false,
                "required": ["key", "label", "type"],
                "properties": item_props
            }
        }
    })
}

/// 稳定的两空格缩进 + 末尾换行;`--write` 与 stdout 用同一份文本.
pub fn meta_schema_json() -> String {
    let mut s = serde_json::to_string_pretty(&meta_schema()).expect("meta schema is serializable");
    s.push('\n');
    s
}

fn top_property(key: &str) -> Value {
    match key {
        "title" => json!({ "type": "string" }),
        "theme" => json!({ "type": ["string", "object"] }),
        "window" => json!({ "type": "object" }),
        "ui" => json!({ "type": "object" }),
        "font" => json!({ "type": "object" }),
        "output" => json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "format": { "enum": ["json", "toml"] },
                "reload_policy": { "enum": ["none", "on_change"] },
                "auto_save_interval_ms": { "type": "integer" },
                "history": { "type": "boolean" },
                "history_limit": { "type": "integer", "minimum": 1, "maximum": 1000 }
            },
            "required": ["path"]
        }),
        "configs" => json!({
            "type": "array",
            "items": { "$ref": "#/$defs/item" }
        }),
        "recipes" => json!({
            "type": "object",
            "additionalProperties": {
                "type": "object",
                "properties": {
                    "label": { "type": "string" },
                    "ops": { "type": "array", "items": { "type": "object" } }
                },
                "required": ["ops"]
            }
        }),
        "extends" => json!({
            "type": "string",
            "description": "Base schema path; relative paths resolve from the current schema directory"
        }),
        "profiles" => json!({
            "type": "object",
            "additionalProperties": {
                "type": "object",
                "properties": {
                    "label": { "type": "string" },
                    "values": { "type": "object" }
                },
                "required": ["values"],
                "additionalProperties": false
            }
        }),
        "groups" => json!({ "type": "array", "items": { "type": "object" } }),
        "post_save" => json!({ "type": ["object", "boolean"] }),
        "actions" => json!({ "type": "object" }),
        "repaint_interval_ms" => json!({ "type": "integer", "minimum": 1 }),
        "spacing_scale" => json!({ "type": "number", "exclusiveMinimum": 0 }),
        "motion" => json!({ "type": "object" }),
        _ => json!({}),
    }
}

fn item_property(key: &str) -> Value {
    match key {
        "key" | "label" => json!({ "type": "string" }),
        "type" => json!({
            "enum": [
                "boolean", "string_enum", "integer", "number", "string", "color",
                "path", "multi_enum", "string_list", "key_value", "combo", "date"
            ]
        }),
        "default" => json!({}),
        "options" => json!({ "type": "array", "items": { "type": "string" }, "minItems": 1 }),
        "option_values" => json!({ "type": "object" }),
        "min" | "max" | "step" | "text_width" => json!({ "type": "number" }),
        "multiline_rows" => json!({ "type": "integer", "minimum": 1 }),
        "pattern" => json!({ "type": "string" }),
        "secret" | "monospace" | "disabled" | "hidden" => json!({ "type": "boolean" }),
        "placeholder" | "description" | "prefix" | "suffix" | "tooltip" | "group"
        | "disabled_tooltip" | "preset" => json!({ "type": "string" }),
        "actions" => json!({ "type": "array", "items": { "type": "object" } }),
        _ => json!({}),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn meta_schema_covers_every_item_key() {
        let schema = super::meta_schema();
        let top = schema["properties"].as_object().expect("top properties");
        for key in crate::schema::parse::schema_top_level_keys() {
            assert!(top.contains_key(&key), "meta-schema 漏了顶层键 {key}");
        }
        let props = schema["$defs"]["item"]["properties"]
            .as_object()
            .expect("item properties");
        for key in crate::schema::parse::config_item_keys() {
            assert!(props.contains_key(&key), "meta-schema 漏了字段 {key}");
        }
    }

    #[test]
    fn checked_in_meta_schema_matches_generator() {
        let checked: serde_json::Value =
            serde_json::from_str(include_str!("../../schema.schema.json"))
                .expect("schema.schema.json 必须是合法 JSON");
        assert_eq!(
            checked,
            super::meta_schema(),
            "schema.schema.json 与生成器不一致,请运行 `configen meta-schema --write schema.schema.json`"
        );
    }

    #[test]
    fn meta_schema_allows_dollar_schema_at_top_level() {
        let schema = super::meta_schema();
        assert!(schema["properties"]["$schema"].is_object());
        assert_eq!(schema["additionalProperties"], serde_json::json!(false));
    }
}
