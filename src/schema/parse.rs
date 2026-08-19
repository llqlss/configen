//! Schema 解析与去重:
//! - [`parse_schema`] / [`parse_schema_with_warnings`] 把 raw JSON / TOML 转为 [`ConfigSchema`].
//! - [`SchemaLoadWarning`] / [`SchemaLoadWarningKind`] 是解析过程中的告警(UI 弹窗用).
//! - [`deduplicate_keys`] 在解析后清理跨 group.items / 顶层 configs 重复的 key.

use std::path::PathBuf;

#[allow(unused_imports)]
use super::*; // parse 流程需要 schema 内的多个 helper (default_schema / validate_*)

/// `ConfigGroup` 不识别但 `ConfigItem` 识别的字段.出现在 `[[groups]]` 顶层时
/// 视为误用,解析阶段发 `info!` 警告.`ConfigItem` 增删字段时同步维护此列表.
///
/// 注意:`hidden` / `show_when` 也对 group 生效,不算误用 — 故不在此列表.
const GROUP_MISUSE_FIELDS: &[&str] = &[
    // widget / 控件类型
    "type", "default", "options", "format", "number_widget", "choices_style",
    // 验证
    "min", "max", "step", "pattern", "placeholder",
    // 布局
    "divider", "divider_style", "divider_width", "divider_color",
    // 交互
    "tooltip", "disabled", "multiline_label", "multiline_rows",
    // label 装饰
    "prefix", "prefix_color", "prefix_size", "suffix", "suffix_color", "suffix_size",
    "description_color", "description_size", "align", "text_width",
    // 引用 — group 不需要
    "group",
    // actions / emphasis — item 专属
    "actions", "actions_align", "emphasis", "hover_background", "hover_border_color",
    "size", "color", "accent_position",
];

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
    // 解析成功后再扫一遍 raw:group 顶层出现 item 专属字段时,发 info! 警告.
    // 软警告不进 SchemaLoadWarning(后者会触发回退默认 schema,过重).
    warn_group_field_misuse(raw, source_path, format);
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
        for item in schema.configs.iter().filter(|i| i.group.is_none()).cloned() {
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
    // 解析成功后,从 raw 文本扫描顶层 configs / groups 数组的相对出现顺序,
    // 渲染时按此顺序交错渲染(orphan 不再单独后置).`#[serde(skip)]` 字段,
    // 不影响序列化输出.失败 / 不可解析 → None → render 走 legacy fallback.
    schema.section_order = compute_section_order(&schema, raw, format);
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

/// 软警告 pass:`[[groups]]` 顶层出现 item 专属字段时,`info!` 输出警告.
///
/// serde 默认会静默忽略 group 不识别的字段;不警告的话,schema 作者写出
/// `show_when = { ... }` 后以为生效(历史上 group 上确实被忽略),排错成本高.
/// 解析失败(raw 不合法)直接返回;不做兜底.
fn warn_group_field_misuse(
    raw: &str,
    source_path: Option<&Path>,
    format: crate::io::ConfigenFormat,
) {
    let misuse: std::collections::HashSet<&'static str> =
        GROUP_MISUSE_FIELDS.iter().copied().collect();

    let emit = |group_idx: usize, group_key: &str, bad: &[&str]| {
        info!(
            "schema group 顶层误用 item 专属字段: group={:?} (index {}) 字段={:?} \
             (path={:?}); 这些字段只对 ConfigItem 生效,对 group 无效,请移到 items[] 内",
            group_key, group_idx, bad, source_path
        );
    };

    match format {
        crate::io::ConfigenFormat::Json => {
            let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
                return;
            };
            let Some(arr) = value.get("groups").and_then(|v| v.as_array()) else {
                return;
            };
            for (idx, g_val) in arr.iter().enumerate() {
                let Some(obj) = g_val.as_object() else { continue };
                let group_key = obj
                    .get("key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("<unknown>");
                let bad: Vec<&str> = obj
                    .keys()
                    .filter_map(|k| misuse.get(k.as_str()).copied())
                    .collect();
                if !bad.is_empty() {
                    emit(idx, group_key, &bad);
                }
            }
        }
        crate::io::ConfigenFormat::Toml => {
            let Ok(value) = toml::from_str::<toml::Value>(raw) else {
                return;
            };
            let Some(arr) = value.get("groups").and_then(|v| v.as_array()) else {
                return;
            };
            for (idx, g_val) in arr.iter().enumerate() {
                let Some(obj) = g_val.as_table() else { continue };
                let group_key = obj
                    .get("key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("<unknown>");
                let bad: Vec<&str> = obj
                    .keys()
                    .filter_map(|k| misuse.get(k.as_str()).copied())
                    .collect();
                if !bad.is_empty() {
                    emit(idx, group_key, &bad);
                }
            }
        }
    }
}

/// 从 raw 文本扫描顶层 `configs` / `groups` 数组的相对出现顺序,作为
/// `ConfigSchema::section_order` 的值.
///
/// - **TOML**:`toml::Value::Table`(内部 indexmap-like,iteration order
///   与文件次序一致)+ `as_array()` 返回的 `Vec` 自然保留文档顺序.
/// - **JSON**:`serde_json::Value::Object`(`preserve_order` feature 已开).
/// - raw 解析失败 / raw 不含 `configs` / `groups` 任一 → `None`,渲染走
///   legacy 3 阶段 fallback.
///
/// 同 key 同时出现在顶层 `configs` 与某 `group.items` 时,`SectionKind::Config`
/// 被丢弃 —— group.items 赢;与既有 `all_items()` 阶段 1→2 的优先级对齐.
fn compute_section_order(
    schema: &ConfigSchema,
    raw: &str,
    format: crate::io::ConfigenFormat,
) -> Option<SectionOrder> {
    use std::collections::HashSet;

    // 持有 owned String 的中间表示;`serde_json::Value` / `toml::Value` 是
    // owned tree,key 字段是 String,直接 clone 出 owned key 即可.
    enum Raw {
        ConfigItem(String),
        Group(String),
    }

    let raws: Vec<Raw> = match format {
        crate::io::ConfigenFormat::Json => {
            let v: serde_json::Value = serde_json::from_str(raw).ok()?;
            let obj = v.as_object()?;
            let mut out = Vec::new();
            for (k, val) in obj {
                match (k.as_str(), val.as_array()) {
                    ("configs", Some(arr)) => {
                        for entry in arr {
                            if let Some(key) = entry.get("key").and_then(|x| x.as_str()) {
                                out.push(Raw::ConfigItem(key.to_string()));
                            }
                        }
                    }
                    ("groups", Some(arr)) => {
                        for entry in arr {
                            if let Some(key) = entry.get("key").and_then(|x| x.as_str()) {
                                out.push(Raw::Group(key.to_string()));
                            }
                        }
                    }
                    _ => {}
                }
            }
            out
        }
        crate::io::ConfigenFormat::Toml => {
            let v: toml::Value = toml::from_str(raw).ok()?;
            let tbl = v.as_table()?;
            let mut out = Vec::new();
            for (k, val) in tbl {
                match (k.as_str(), val.as_array()) {
                    ("configs", Some(arr)) => {
                        for entry in arr {
                            if let Some(t) = entry.as_table()
                                && let Some(key) = t.get("key").and_then(|x| x.as_str())
                            {
                                out.push(Raw::ConfigItem(key.to_string()));
                            }
                        }
                    }
                    ("groups", Some(arr)) => {
                        for entry in arr {
                            if let Some(t) = entry.as_table()
                                && let Some(key) = t.get("key").and_then(|x| x.as_str())
                            {
                                out.push(Raw::Group(key.to_string()));
                            }
                        }
                    }
                    _ => {}
                }
            }
            out
        }
    };

    if raws.is_empty() {
        return None;
    }

    // group.items 已声明的 key → 与顶层 configs 同 key 时 group 版本赢.
    let group_item_keys: HashSet<String> = schema
        .groups
        .as_ref()
        .map(|gs| {
            gs.iter()
                .flat_map(|g| g.items.iter().map(|i| i.key.clone()))
                .collect()
        })
        .unwrap_or_default();

    let mut order: SectionOrder = Vec::with_capacity(raws.len());
    for r in raws {
        match r {
            Raw::ConfigItem(key) => {
                let exists_top = schema.configs.iter().any(|i| i.key == key);
                if !exists_top {
                    continue;
                }
                if group_item_keys.contains(&key) {
                    info!(
                        "section_order 跳过顶层 configs 条目:key={key} 已在 group.items 内声明,group 版本优先"
                    );
                    continue;
                }
                order.push(SectionKind::Config(key));
            }
            Raw::Group(key) => {
                let exists_group = schema
                    .groups
                    .as_ref()
                    .map(|gs| gs.iter().any(|g| g.key == key))
                    .unwrap_or(false);
                if !exists_group {
                    continue;
                }
                order.push(SectionKind::Group(key));
            }
        }
    }

    if order.is_empty() {
        None
    } else {
        Some(order)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_section_order_corrupt_raw_returns_none() {
        // 坏 raw → parse 失败 → 走 default_schema() fallback,section_order 为 None.
        let raw = "this is not toml {{";
        let (schema, _warn) = parse_schema_with_warnings(raw, None);
        assert!(schema.section_order.is_none());
    }

    #[test]
    fn compute_section_order_preserves_toml_array_of_tables_order() {
        // 顶层 [[groups]] g1, [[configs]] c1, [[groups]] g2 → 期望源序保留.
        let raw = r#"
[[groups]]
key = "g1"
label = "G1"
items = []

[[configs]]
key = "c1"
label = "C1"
type = "boolean"
default = false

[[groups]]
key = "g2"
label = "G2"
items = []
"#;
        let (schema, _warn) =
            parse_schema_with_warnings(raw, Some(std::path::Path::new("s.toml")));
        let order = schema
            .section_order
            .as_ref()
            .expect("toml 应得到 section_order");
        assert_eq!(order.len(), 3);
        assert!(matches!(&order[0], SectionKind::Group(k) if k == "g1"));
        assert!(matches!(&order[1], SectionKind::Group(k) if k == "g2"));
        assert!(matches!(&order[2], SectionKind::Config(k) if k == "c1"));
    }
}
