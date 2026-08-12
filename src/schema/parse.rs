//! Schema 解析与去重:
//! - [`parse_schema`] / [`parse_schema_with_warnings`] 把 raw JSON / TOML 转为 [`ConfigSchema`].
//! - [`SchemaLoadWarning`] / [`SchemaLoadWarningKind`] 是解析过程中的告警(UI 弹窗用).
//! - [`deduplicate_keys`] 在解析后清理跨 group.items / 顶层 configs 重复的 key.

use std::path::PathBuf;

#[allow(unused_imports)]
use super::*; // parse 流程需要 schema 内的多个 helper (default_schema / validate_*)

/// Schema 加载/解析过程中的告警(用于 UI 弹窗).
///
/// 目前 UI 只在启动时弹"Parse"(整体 JSON 解析失败)这一类;
/// 单项丢弃的走 log,不打扰用户.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaLoadWarning {
    pub kind: SchemaLoadWarningKind,
    pub path: Option<PathBuf>,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaLoadWarningKind {
    /// 整体 JSON 反序列化失败(trailing comma,缺括号等).
    Parse,
    /// 文件存在但读不出来(权限,IO 错).
    Read,
    /// 配置路径结构冲突(完整路径重复 / 叶子与对象冲突 / 空路径段).
    /// 整个 schema 加载失败,不是单项丢弃.
    PathConflict,
    /// output.format 与 output.path 扩展名不一致,仅提示不阻止运行.
    FormatPathMismatch,
    // NotFound 也属于告警的一种,但 io 层选择不弹窗(首次运行正常路径)
}

/// 从原始 JSON 解析为 ConfigSchema,自动丢弃非法项.
/// 整体解析失败时返回 `default_schema()`;需要错误详情时使用
/// `parse_schema_with_warnings`.
pub fn parse_schema(raw: &str) -> ConfigSchema {
    let (s, _warnings) = parse_schema_with_warnings(raw, None);
    s
}

/// 带告警的 schema 解析.
///
/// Phase 1 起支持 JSON + TOML:`source_path` 的扩展名为 `.toml` 时走 TOML 解析,
/// 其余情况(含 `path == None`)按 JSON 走 — 保留旧调用方(常见于内嵌默认 schema
/// 与单元测试)零行为变化.
///
/// - 整体解析失败 → 返回 `(default_schema(), vec![Parse warning])`
/// - 成功 → 返回 `(schema, vec![])`;单项非法仍然丢弃(走 log)
pub fn parse_schema_with_warnings(
    raw: &str,
    source_path: Option<&Path>,
) -> (ConfigSchema, Vec<SchemaLoadWarning>) {
    // path 为空或扩展名不是 .toml 时按 JSON 处理.
    let format = match source_path {
        Some(p)
            if p.extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("toml"))
                .unwrap_or(false) =>
        {
            crate::io::ConfigenFormat::Toml
        }
        _ => crate::io::ConfigenFormat::Json,
    };

    // 先 dispatch 解析器;失败时统一构造告警并走默认 schema,与原行为一致.
    let parse_result: std::result::Result<ConfigSchema, String> = match format {
        crate::io::ConfigenFormat::Json => serde_json::from_str(raw).map_err(|e| format!("{e}")),
        crate::io::ConfigenFormat::Toml => {
            toml::from_str::<ConfigSchema>(raw).map_err(|e| format!("{e}"))
        }
    };
    let mut schema: ConfigSchema = match parse_result {
        Ok(s) => s,
        Err(detail) => {
            info!("schema 解析失败: {detail},使用内置默认");
            let warning = SchemaLoadWarning {
                kind: SchemaLoadWarningKind::Parse,
                path: source_path.map(|p| p.to_path_buf()),
                detail,
            };
            return (default_schema(), vec![warning]);
        }
    };
    schema.window = Some(validate_window(schema.window));
    schema.output = validate_output(schema.output);
    let mut output_format_warning = schema.output.as_ref().and_then(output_format_path_warning);
    schema.post_save = validate_post_save(schema.post_save);
    schema.repaint_interval_ms = validate_repaint_interval(schema.repaint_interval_ms);
    schema.configs.retain(|item| match validate_item(item) {
        Ok(()) => true,
        Err(err) => {
            info!("丢弃非法配置项: key={:?} 原因:{err}", item.key);
            false
        }
    });
    // 归一化每个保留 item 的 actions(空 label / 空 commands 静默丢弃,timeout clamp 到默认)
    for item in &mut schema.configs {
        item.actions = validate_actions(item.actions.take());
        // 数字字段 default 越界时静默 clamp 到 [min, max] 范围内,
        // 避免渲染期 DragValue 一直显示越界值.
        if let Some(corrected) = item.clamped_default() {
            info!(
                "默认 schema 中 default 越界: key={} {} → {}",
                item.key, item.default, corrected
            );
            if matches!(item.r#type, ConfigType::Integer) {
                item.default = serde_json::json!(corrected as i64);
            } else {
                item.default = serde_json::json!(corrected);
            }
        }
    }
    // 路径结构校验:任何冲突都让整个 schema 加载失败,回到内置默认并弹告警.
    // 单项非法已经在上面 retain 阶段丢弃,这里只看整体结构.
    if let Err(err) = validate_config_paths(&schema.configs) {
        let detail = format!("{err}");
        info!("schema 配置路径结构非法: {detail},使用内置默认");
        let warning = SchemaLoadWarning {
            kind: SchemaLoadWarningKind::PathConflict,
            path: source_path.map(|p| p.to_path_buf()),
            detail,
        };
        return (default_schema(), vec![warning]);
    }
    // 归一化 + 校验 groups:
    //   1) group.key 唯一
    //   2) items 各自走 validate_item + actions 归一化
    //   3) group 内 items 与顶层 configs 整体走 validate_config_paths(防止 group.items
    //      和顶层 configs 在路径上冲突)
    if let Some(groups) = schema.groups.as_mut() {
        let mut seen_group_keys: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        groups.retain(|g| seen_group_keys.insert(g.key.clone()));
        for g in groups.iter_mut() {
            g.items.retain(|item| match validate_item(item) {
                Ok(()) => true,
                Err(err) => {
                    info!(
                        "丢弃 group={} 内非法配置项: key={:?} 原因:{err}",
                        g.key, item.key
                    );
                    false
                }
            });
            for item in g.items.iter_mut() {
                item.actions = validate_actions(item.actions.take());
            }
        }
        // 收集 group 内所有 key,与顶层 configs 一起做路径冲突校验.
        // 收集顺序与 [`ConfigSchema::all_items`] 一致(顶层 group==None 优先,然后
        // group.items),相同 key 跳过,保证 validate 与运行时去重语义对齐 —
        // 避免出现 "default_schema() 自身违反 validate_config_paths" 的回退自相矛盾.
        let mut seen_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut all_paths: Vec<ConfigItem> = Vec::with_capacity(schema.configs.len());
        for item in schema
            .configs
            .iter()
            .filter(|i| i.group.is_none())
            .cloned()
        {
            if seen_keys.insert(item.key.clone()) {
                all_paths.push(item);
            }
        }
        for g in groups.iter() {
            for item in g.items.iter().cloned() {
                if seen_keys.insert(item.key.clone()) {
                    all_paths.push(item);
                }
            }
        }
        if let Err(err) = validate_config_paths(&all_paths) {
            let detail = format!("{err}");
            info!("schema group/items 配置路径结构非法: {detail},使用内置默认");
            let warning = SchemaLoadWarning {
                kind: SchemaLoadWarningKind::PathConflict,
                path: source_path.map(|p| p.to_path_buf()),
                detail,
            };
            return (default_schema(), vec![warning]);
        }
    }
    let warnings = output_format_warning
        .take()
        .map(|detail| SchemaLoadWarning {
            kind: SchemaLoadWarningKind::FormatPathMismatch,
            path: source_path.map(|p| p.to_path_buf()),
            detail,
        })
        .into_iter()
        .collect();
    (schema, warnings)
}

/// 校验 key 唯一性
pub fn deduplicate_keys(schema: &mut ConfigSchema) {
    use std::collections::HashSet;
    let mut seen: HashSet<String> = HashSet::new();
    schema.configs.retain(|item| seen.insert(item.key.clone()));
}
