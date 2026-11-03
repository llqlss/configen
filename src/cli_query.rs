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
    let raw =
        std::fs::read_to_string(&path).map_err(|e| format!("无法读取 {}:{e}", path.display()))?;
    let format = crate::io::detect_format(&path);
    if crate::schema::looks_like_manifest(&raw, format) {
        return Err(manifest_hint(&path, &raw, format));
    }
    let report = crate::cli::lint_file(&raw, &path, crate::i18n::Lang::Zh);
    if !report.errors.is_empty() {
        return Err(report.errors.join("\n"));
    }
    let (schema, _warnings) = crate::schema::parse_schema_with_warnings(&raw, Some(&path));
    Ok(schema)
}

/// 把 manifest 当 schema 传进来时的报错:顺手列出里面声明的 schema,省得用户
/// 再回去翻文件找路径.解析不出来就只保留前半句——报错的目的是指路,不是炫技.
fn manifest_hint(path: &Path, raw: &str, format: crate::io::ConfigenFormat) -> String {
    let mut out = format!("{} 是 manifest,不是 schema", path.display());
    let manifest: Option<crate::schema::Manifest> = match format {
        crate::io::ConfigenFormat::Json => serde_json::from_str(raw).ok(),
        crate::io::ConfigenFormat::Toml => toml::from_str(raw).ok(),
    };
    let Some(manifest) = manifest.filter(|m| !m.schemas.is_empty()) else {
        return out;
    };
    out.push_str(";换成下面某个 schema 的路径再试:");
    let base = path.parent();
    for entry in &manifest.schemas {
        out.push_str(&format!(
            "\n  {} → {}",
            entry.id,
            entry.resolved_path(base).display()
        ));
    }
    out
}

/// output 文件存在就用它回填,否则纯默认值.读失败也回退默认——与 GUI 启动同一条
/// 路径(`startup_state`)。回退时带上原因,由调用方决定要不要说出去:GUI 写日志,
/// `dump` 打到 stderr —— 否则下游拿到的是默认值,却以为是文件里的生效值.
fn merged_state(schema: &ConfigSchema) -> (AppState, Option<String>) {
    let Some(cfg) = schema.output.as_ref().filter(|c| c.path.is_file()) else {
        return (AppState::from_schema(schema), None);
    };
    match crate::io::read_output(&cfg.path, schema, cfg.format) {
        Ok(overrides) => (
            AppState::from_schema_with_overrides(schema, &overrides),
            None,
        ),
        Err(e) => (
            AppState::from_schema(schema),
            Some(format!(
                "读取 {} 失败:{e};输出的是 schema 默认值",
                cfg.path.display()
            )),
        ),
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
                    // 合法候选值:脚本要生成一份合规配置,光有 key 和默认值不够.
                    // 只有 string_enum / multi_enum / combo 会带,其余落 null.
                    "options": item.options,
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
    render_dump(schema, format).map(|(body, _)| body)
}

/// 正文 + 回退警告(读 output 文件失败时).分开是因为纯函数层不该往 stderr 说话.
fn render_dump(
    schema: &ConfigSchema,
    format: Option<crate::schema::OutputFormat>,
) -> Result<(String, Option<String>), String> {
    let (state, warning) = merged_state(schema);
    let format = format.unwrap_or_else(|| schema.output_format());
    let body = crate::io::render_output(None, schema, &state, format)?;
    Ok((body, warning))
}

/// `configen keys <schema>`:每行一个字段.
///
/// 退出码:0 成功 / 2 读不到或 schema 非法.
pub fn run_keys(path: &Path, json: bool) -> i32 {
    let schema = match load_schema(path) {
        Ok(schema) => schema,
        Err(e) => {
            crate::cli::write_stderr(&format!("{e}\n"));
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
            crate::cli::write_stderr(&format!("{e}\n"));
            return 2;
        }
    };
    match render_dump(&schema, format) {
        Ok((body, warning)) => {
            if let Some(w) = warning {
                crate::cli::write_stderr(&format!("warning: {w}\n"));
            }
            crate::cli::write_stdout(&body);
            0
        }
        Err(e) => {
            crate::cli::write_stderr(&format!("{e}\n"));
            1
        }
    }
}
