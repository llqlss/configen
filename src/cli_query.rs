//! 只读的 `keys` / `dump` 子命令.
//!
//! 两者都**不写盘、不触发 action**:它们只是把 GUI 打开时那份「schema 默认值 +
//! output 文件回填」的合并状态拿出来看.复用 [`AppState::from_schema_with_overrides`]
//! 而不是另写一套合并逻辑,否则同一份配置在 GUI 和 CLI 里会出现两种值.
//!
//! `keys` 输出 TSV(`key<TAB>类型<TAB>默认值`),给脚本 / agent 发现字段用;
//! `dump` 输出完整配置,格式跟随 `schema.output.format`,没有 output 段时用 JSON.

use std::path::Path;

use crate::schema::ConfigSchema;
use crate::state::AppState;

/// 读文件 → 确认是 schema → lint 无 error → 解析.
///
/// 用 `lint_file` 而不是裸 `serde` 有意的:顶层键拼错的文档也能反序列化成空
/// schema,那样 `keys` 会一声不吭输出零行.`looks_like_manifest` 则挡住把 manifest
/// 当 schema 传进来的情况——它 lint 得过,但一个字段都没有.
fn load_schema(path: &Path) -> Result<ConfigSchema, String> {
    let path = crate::schema::expand_tilde(path);
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("无法读取 {}:{e}", path.display()))?;
    if crate::schema::looks_like_manifest(&raw, crate::io::detect_format(&path)) {
        return Err(format!("{} 是 manifest,不是 schema", path.display()));
    }
    let report = crate::cli::lint_file(&raw, &path, crate::i18n::Lang::Zh);
    if !report.errors.is_empty() {
        return Err(report.errors.join("\n"));
    }
    let (schema, _warnings) = crate::schema::parse_schema_with_warnings(&raw, Some(&path));
    Ok(schema)
}

/// output 文件存在就用它回填,否则纯默认值.读失败也静默回退默认——与 GUI 启动
/// 同一条路径(`startup_state`)。
fn merged_state(schema: &ConfigSchema) -> AppState {
    let Some(cfg) = schema.output.as_ref().filter(|c| c.path.is_file()) else {
        return AppState::from_schema(schema);
    };
    match crate::io::read_output(&cfg.path, schema, cfg.format) {
        Ok(overrides) => AppState::from_schema_with_overrides(schema, &overrides),
        Err(_) => AppState::from_schema(schema),
    }
}

/// 配置项 key → 所属分组 key.
///
/// 与 `all_items()` 的去重方向一致:同一个 key 在顶层 `group = Some(_)` 与
/// `groups[].items` 两处声明时指向同一个分组,谁后写都一样.顶层无分组的项不进表,
/// 输出时落到 `null`.
fn group_map(schema: &ConfigSchema) -> std::collections::HashMap<&str, &str> {
    let mut map = std::collections::HashMap::new();
    for g in schema.groups.iter().flatten() {
        for item in &g.items {
            map.insert(item.key.as_str(), g.key.as_str());
        }
    }
    for item in &schema.configs {
        if let Some(g) = item.group.as_deref() {
            map.insert(item.key.as_str(), g);
        }
    }
    map
}

/// `keys` 的正文.抽成纯函数是为了让测试直接断言输出,不必捕获取进程 stdout.
///
/// 默认 TSV(脚本可直接 `cut`),`--json` 给需要一次性解析整表的调用方.
pub fn keys_body(schema: &ConfigSchema, json: bool) -> String {
    if json {
        let groups = group_map(schema);
        let rows: Vec<serde_json::Value> = schema
            .all_items()
            .iter()
            .map(|item| {
                serde_json::json!({
                    "key": item.key.as_str(),
                    "label": item.label.as_str(),
                    "type": crate::cli::type_name(item.r#type),
                    "default": item.effective_default_value(),
                    "group": groups.get(item.key.as_str()).copied(),
                })
            })
            .collect();
        let mut out = serde_json::to_string_pretty(&rows).unwrap_or_else(|_| "[]".to_string());
        out.push('\n');
        return out;
    }
    let mut out = String::new();
    for item in schema.all_items() {
        let default = serde_json::to_string(&item.effective_default_value()).unwrap_or_default();
        out.push_str(&format!(
            "{}\t{}\t{}\n",
            item.key,
            crate::cli::type_name(item.r#type),
            default
        ));
    }
    out
}

/// `dump` 的正文.`render_output(None, …)` 让 TOML 走「目标文件还不存在」的纯渲染,
/// 不去读 output 文件里的注释——dump 要的是生效值,不是带注释的原文.
///
/// `format` 为 `None` 时跟随 schema 的 `output.format`.
pub fn dump_body(
    schema: &ConfigSchema,
    format: Option<crate::schema::OutputFormat>,
) -> Result<String, String> {
    let state = merged_state(schema);
    let format = format.unwrap_or_else(|| schema.output_format());
    crate::io::render_output(None, schema, &state, format)
}

/// `configen keys <schema>`:每行一个字段.
///
/// 退出码:0 成功 / 2 读不到或 schema 非法.
pub fn run_keys(path: &Path, json: bool) -> i32 {
    let schema = match load_schema(path) {
        Ok(schema) => schema,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    crate::cli::write_stdout(&keys_body(&schema, json));
    0
}

/// `configen dump <schema>`:把合并后的完整配置写到 stdout.
///
/// 退出码:0 成功 / 1 渲染失败 / 2 读不到或 schema 非法.
pub fn run_dump(path: &Path, format: Option<crate::schema::OutputFormat>) -> i32 {
    let schema = match load_schema(path) {
        Ok(schema) => schema,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    match dump_body(&schema, format) {
        Ok(body) => {
            crate::cli::write_stdout(&body);
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}
