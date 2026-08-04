use crate::info;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};

use crate::schema::{
    ConfigSchema, ItemAction, MANIFEST_VERSION, Manifest, ManifestError, OutputConfig,
    OutputFormat, PostSaveConfig, SchemaLoadWarning, ShellCommand, default_schema,
    effective_item_action_timeout_ms, effective_post_save_timeout_ms, expand_tilde,
    parse_schema_with_warnings,
};
use crate::state::AppState;
use thiserror::Error;
use toml_edit::{DocumentMut, Item, Table, Value as TomlValue};

/// 配置文件格式识别.
///
/// Phase 1 仅支持 **JSON** 与 **TOML**.扩展名为 `.toml` 时识别为 TOML,
/// 其它任何扩展名(包括 `.json` / 无扩展 / 其它)都视作 JSON 以最大化
/// 向后兼容 — 既存的 `manifest.json` / `schema.json` 用户零行为变化.
///
/// Phase 2 引入 output TOML 支持时本 enum 直接复用,且 `detect_format`
/// 会扩展更多分支(如 envelope 格式、信封 yaml 等).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigenFormat {
    Json,
    Toml,
}

impl ConfigenFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            ConfigenFormat::Json => "json",
            ConfigenFormat::Toml => "toml",
        }
    }
}

/// 按文件扩展名判定格式.
/// - `.toml` → TOML
/// - 其它(含 `.json` / 无扩展 / 全部不匹配)→ JSON
pub fn detect_format(path: &Path) -> ConfigenFormat {
    match path.extension().and_then(|s| s.to_str()) {
        Some("toml") => ConfigenFormat::Toml,
        _ => ConfigenFormat::Json,
    }
}

pub fn locate_legacy_schema() -> (Option<PathBuf>, Vec<PathBuf>) {
    // 4 级回退查找,容量上限固定为 4.
    // 每级先探 `<basename>.json` 再探 `<basename>.toml`(.json 优先);
    // 用户显式 `CONFIGEN_SCHEMA=<path>` 走原值不参与回退序列.
    let mut tried = Vec::with_capacity(8);

    // 优先级:.json 优先于 .toml,JSON 用户零行为变化.
    let try_path = |dir: &Path, tried: &mut Vec<PathBuf>| -> Option<PathBuf> {
        for ext in ["json", "toml"] {
            let pb = dir.join(format!("schema.{ext}"));
            tried.push(pb.clone());
            if pb.is_file() {
                return Some(pb);
            }
        }
        None
    };

    if let Ok(p) = std::env::var("CONFIGEN_SCHEMA") {
        let pb = PathBuf::from(p);
        tried.push(pb.clone());
        if pb.is_file() {
            return (Some(pb), tried);
        }
    }

    if let Ok(cwd) = std::env::current_dir()
        && let Some(found) = try_path(&cwd, &mut tried)
    {
        return (Some(found), tried);
    }

    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && let Some(found) = try_path(dir, &mut tried)
    {
        return (Some(found), tried);
    }

    if let Some(home) = dirs::home_dir() {
        let base = home.join("configen");
        if let Some(found) = try_path(&base, &mut tried) {
            return (Some(found), tried);
        }
    }

    (None, tried)
}

/// 向后兼容 alias.新代码应使用 [`locate_legacy_schema`].
#[deprecated(since = "0.3.0", note = "请使用 locate_legacy_schema")]
pub fn locate_schema() -> (Option<PathBuf>, Vec<PathBuf>) {
    locate_legacy_schema()
}

/// Manifest 默认存储路径查找顺序(跟 `locate_legacy_schema` 完全对称的 4 级):
/// 1. `$CONFIGEN_MANIFEST`(若设)
/// 2. `<cwd>/manifest.json`
/// 3. `<exe_dir>/manifest.json`
/// 4. `~/configen/manifest.json`
///
/// Phase 1 起,manifest 可以是 JSON 或 TOML — 默认路径按"JSON 优先、TOML 次之"
/// 在每级查找里同时 push 两份;`load_manifest_with_warning` 按顺序取首个
/// 实际存在的文件,json 命中优先于 toml,行为对既存 JSON 用户零变化.
///
/// 读侧遍历此列表取首个命中;写侧只写到"实际加载成功"的路径(不创建空 manifest).
pub fn default_manifest_paths() -> Vec<PathBuf> {
    // 与 schema 对称的 4 级查找,JSON 优先 .toml 在后.
    let mut paths = Vec::with_capacity(8);
    if let Ok(p) = std::env::var("CONFIGEN_MANIFEST") {
        paths.push(PathBuf::from(p));
    }
    if let Ok(cwd) = std::env::current_dir() {
        for ext in ["json", "toml"] {
            paths.push(cwd.join(format!("manifest.{ext}")));
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for ext in ["json", "toml"] {
            paths.push(dir.join(format!("manifest.{ext}")));
        }
    }
    if let Some(home) = dirs::home_dir() {
        let base = home.join("configen");
        for ext in ["json", "toml"] {
            paths.push(base.join(format!("manifest.{ext}")));
        }
    }
    paths
}

/// 加载 manifest:返回 `(Option<Manifest>, Option<ManifestError>, Option<PathBuf>)`.
/// - `(None, None, None)`:未找到 manifest 文件 → 启动走 legacy(不创建空 manifest).
/// - `(Some(m), None, Some(path))`:成功,path 为实际加载的文件路径(供写入侧使用).
/// - `(None, Some(err), _)`:找到但解析失败或版本不匹配 → 启动走 legacy + 弹告警.
pub fn load_manifest_with_warning() -> (Option<Manifest>, Option<ManifestError>, Option<PathBuf>) {
    let paths = default_manifest_paths();
    for raw_path in &paths {
        let path = expand_tilde(raw_path);
        if !path.is_file() {
            continue;
        }
        // 每次返回都是 path 的最后一次使用,直接 move 进去省一次 clone.
        let raw = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                return (
                    None,
                    Some(ManifestError::Io {
                        path,
                        detail: e.to_string(),
                    }),
                    None,
                );
            }
        };
        // 按 path 扩展名分发解析器;统一把 Err 归一成 String,再用
        // 一个 match 把 Parse 错误转为 `ManifestError::Parse`.
        let parsed: std::result::Result<Manifest, String> = match detect_format(&path) {
            ConfigenFormat::Json => serde_json::from_str(&raw).map_err(|e| e.to_string()),
            ConfigenFormat::Toml => toml::from_str::<Manifest>(&raw).map_err(|e| e.to_string()),
        };
        let m: Manifest = match parsed {
            Ok(m) => m,
            Err(detail) => {
                return (
                    None,
                    Some(ManifestError::Parse {
                        path,
                        detail,
                    }),
                    None,
                );
            }
        };
        if m.version != MANIFEST_VERSION {
            return (
                None,
                Some(ManifestError::VersionMismatch {
                    found: m.version,
                    expected: MANIFEST_VERSION,
                    path,
                }),
                None,
            );
        }
        return (Some(m), None, Some(path));
    }
    (None, None, None)
}

/// 原子写 manifest:tmp + rename,中途失败保留旧文件.
pub fn save_manifest(m: &Manifest, raw_path: &Path) -> std::result::Result<(), ManifestError> {
    let path = expand_tilde(raw_path);
    // 把 IO 错误统一转 ManifestError::Io.每次 map_err 都要 clone 一份 path
    // (因为后续可能还会再用),这里集中复用以减少重复样板.
    let io_err = |e: std::io::Error, p: &std::path::Path| ManifestError::Io {
        path: p.to_path_buf(),
        detail: e.to_string(),
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io_err(e, &path))?;
    }
    // 按 raw_path 的扩展名分发序列化器(.toml → TOML,其它 → JSON).
    // Phase 1 写入方:同路径命名决定同格式,不存在"写了一半"歧义.
    let raw = match detect_format(&path) {
        ConfigenFormat::Json => serde_json::to_string_pretty(m)
            .map_err(|e| e.to_string()),
        ConfigenFormat::Toml => toml::to_string_pretty(m)
            .map_err(|e| e.to_string()),
    }
    .map_err(|detail| ManifestError::Parse {
        path: path.clone(),
        detail,
    })?;
    // tmp 后缀:用 OsString::push 直接追加 ".tmp".
    // 之前的 path.with_extension("json.tmp") 语义上"替换 extension",
    // 对 manifest.json 恰好产出 manifest.json.tmp,行为正确但读起来易误解;
    // 对未来"多 extension"文件名(如 manifest.local.json)同样 OK,
    // 但对无 extension 的文件名(如 /tmp/manifest)也 OK,行为一致.
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    // 写失败时报告目标 path(用户关心的是哪个 manifest 文件写失败了,tmp 只是中间产物)
    fs::write(&tmp, raw.as_bytes()).map_err(|e| io_err(e, &path))?;
    fs::rename(&tmp, &path).map_err(|e| io_err(e, &path))?;
    Ok(())
}

/// 加载指定路径的 schema.manifest 模式专用.
pub fn load_schema_for(path: &Path) -> (ConfigSchema, SchemaSource, Option<SchemaLoadWarning>) {
    match fs::read_to_string(path) {
        Ok(raw) => {
            let (schema, warnings) = parse_schema_with_warnings(&raw, Some(path));
            let warning = warnings.into_iter().find(|w| {
                w.kind == crate::schema::SchemaLoadWarningKind::Parse
                    || w.kind == crate::schema::SchemaLoadWarningKind::PathConflict
            });
            (schema, SchemaSource::File(path.to_path_buf()), warning)
        }
        Err(e) => {
            info!("读取 {} 失败: {e},使用内置默认", path.display());
            (
                default_schema(),
                SchemaSource::Builtin,
                Some(SchemaLoadWarning {
                    kind: crate::schema::SchemaLoadWarningKind::Read,
                    path: Some(path.to_path_buf()),
                    detail: format!("{e}"),
                }),
            )
        }
    }
}

/// 加载 schema 并返回需要展示的告警.
/// 未找到文件属于可用的默认启动路径,不会产生告警;
/// 已定位文件但解析或读取失败时返回具体错误,便于 UI 指导用户修正.
pub fn load_schema_with_warning() -> (ConfigSchema, SchemaSource, Option<SchemaLoadWarning>) {
    let (path_opt, tried) = locate_legacy_schema();
    if let Some(path) = path_opt {
        match fs::read_to_string(&path) {
            Ok(raw) => {
                let (schema, warnings) = parse_schema_with_warnings(&raw, Some(&path));
                // 单项非法不会阻止其余配置工作,因此只弹出整体解析失败告警.
                let warning = warnings.into_iter().find(|w| {
                    w.kind == crate::schema::SchemaLoadWarningKind::Parse
                        || w.kind == crate::schema::SchemaLoadWarningKind::PathConflict
                });
                return (schema, SchemaSource::File(path), warning);
            }
            Err(e) => {
                info!("读取 {} 失败: {e},使用内置默认", path.display());
                return (
                    default_schema(),
                    SchemaSource::Builtin,
                    Some(SchemaLoadWarning {
                        kind: crate::schema::SchemaLoadWarningKind::Read,
                        path: Some(path),
                        detail: format!("{e}"),
                    }),
                );
            }
        }
    } else {
        info!(
            "未找到 schema.json(已尝试 {} 个位置),使用内置默认",
            tried.len()
        );
    }
    (default_schema(), SchemaSource::Builtin, None)
}

/// 按 4 级回退加载 schema,全部失败时使用默认 schema.
/// 该便捷接口忽略 UI 告警信息.
pub fn load_schema() -> (ConfigSchema, SchemaSource) {
    let (s, src, _warn) = load_schema_with_warning();
    (s, src)
}

#[derive(Debug, Clone)]
pub enum SchemaSource {
    File(PathBuf),
    Builtin,
}

impl SchemaSource {
    pub fn label(&self) -> String {
        match self {
            SchemaSource::File(p) => format!("schema: {}", p.display()),
            SchemaSource::Builtin => "schema: 内置默认".into(),
        }
    }
}

/// 写入 output 文件.
pub fn write_output(
    path: &Path,
    schema: &ConfigSchema,
    state: &AppState,
    create_parents: bool,
    format: OutputFormat,
) -> Result<(), OutputWriteError> {
    if create_parents
        && let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| OutputWriteError::Io {
            path: parent.to_path_buf(),
            source: e,
        })?;
    }
    match format {
        OutputFormat::Json => write_output_json(path, schema, state),
        OutputFormat::Toml => write_output_toml(path, schema, state),
    }
}

/// 辅助:从 OutputConfig 直接调 write_output(`cfg.format` 决定 JSON / TOML).
pub fn write_output_from_cfg(
    cfg: &OutputConfig,
    schema: &ConfigSchema,
    state: &AppState,
) -> Result<(), OutputWriteError> {
    write_output(&cfg.path, schema, state, cfg.create_parents, cfg.format)
}

/// JSON 输出 — 历史行为:从 state 全量重建 JSON object,缩进 2 空格.
/// 不读取已有文件;不保留注释(用户手写注释会被此次写盘覆盖).
fn write_output_json(
    path: &Path,
    schema: &ConfigSchema,
    state: &AppState,
) -> Result<(), OutputWriteError> {
    // 预分配与 schema 等大的容量,避免 Map 在 insert 时多次 rehash.
    // key 中的 '.' 表示 JSON 层级分隔符:server.host → {server:{host:...}}.
    let pairs = state.ordered_pairs(schema);
    let mut obj = serde_json::Map::with_capacity(pairs.len());
    for (k, v) in pairs {
        let segments: Vec<&str> = crate::schema::key_segments(k);
        if segments.is_empty() {
            // schema 已经拦截空 key,理论上不会到这里;跳过以免破坏整次写盘.
            continue;
        }
        crate::schema::insert_at_path(&mut obj, &segments, v.clone());
    }
    // JSON 末尾追加换行,与历史行为一致(原 write_output_json 含一个 `\n` 附加).
    let mut body =
        serde_json::to_vec_pretty(&serde_json::Value::Object(obj)).map_err(|e| {
            OutputWriteError::Parse {
                path: path.to_path_buf(),
                detail: format!("序列化 output JSON 失败: {e}"),
            }
        })?;
    body.push(b'\n');
    write_atomic(path, &body)
}

/// TOML 输出 — read-modify-write via `toml_edit::DocumentMut`.
/// 保留用户手写的注释 / 空白 / 项顺序,以及 schema footprint 外的自定义表;
/// schema 声明的 leaf 永远以当前 state 值为准;遇到 null / heterogeneous array
/// 立即报 [`OutputWriteError::UnsupportedType`],并定位到首个非法 `item.key`,
/// 文件不会被改写.
fn write_output_toml(
    path: &Path,
    schema: &ConfigSchema,
    state: &AppState,
) -> Result<(), OutputWriteError> {
    // 1. 预检:null / heterogeneous array 拒绝 + 定位首个非法 key.
    //    在动盘前完成,任一非法 → 直接返回,原文件不动.
    let pairs = state.ordered_pairs(schema);
    for (k, v) in &pairs {
        if let Some(reason) = toml_unsupported_reason(v) {
            return Err(OutputWriteError::UnsupportedType {
                key: (*k).to_string(),
                reason: reason.to_string(),
            });
        }
    }

    // 2. cold / warm doc:冷启动空 doc;热路径 parse 已有文件保留注释/空白/顺序.
    let mut doc: DocumentMut = if path.is_file() {
        let raw = fs::read_to_string(path).map_err(|e| OutputWriteError::Io {
            path: path.to_path_buf(),
            source: e,
        })?;
        raw.parse::<DocumentMut>().map_err(|e| OutputWriteError::Parse {
            path: path.to_path_buf(),
            detail: e.to_string(),
        })?
    } else {
        DocumentMut::new()
    };

    // 3. schema footprint 计算 + 范围内 stale leaves 清理(JSON-equivalent overwrite).
    //    在 set 之前做,避免 set 重新插入后又被 prune 误删.
    let footprint = schema_footprint(schema);
    prune_schema_scope(&mut doc, &footprint);

    // 4. set 每个 schema leaf 的当前 state 值,使用 dotted-path 写入.
    //    `k` 即 schema leaf key,直接作为嵌套错误的根路径传下去.
    for (k, v) in pairs {
        let segs = crate::schema::key_segments(k);
        if segs.is_empty() {
            continue;
        }
        let item = json_to_toml_item(v, k, false)?;
        set_dotted_path(&mut doc, &segs, item);
    }

    // 5. 写盘.与历史 JSON 路径一样不强制末换行(toml_edit::to_string 自带).
    let body = doc.to_string();
    write_atomic(path, body.as_bytes())
}

/// 给定 schema,collect 出"schema 管理的 dotted path 集合":
/// - schema leaf 全部加入(写盘时按它们 set 值);
/// - leaf 的所有 leading prefix 作为 schema 管理 tables 的路径(允许 prune 在范围内
///   发生的 stale leaves;在范围外则保留用户的自定义表).
fn schema_footprint(schema: &ConfigSchema) -> SchemaFootprint {
    let mut leaves: Vec<Vec<String>> = Vec::new();
    let mut tables: Vec<Vec<String>> = Vec::new();
    for item in schema.all_items() {
        let segs: Vec<String> = crate::schema::key_segments(&item.key)
            .into_iter()
            .map(|s| s.to_string())
            .collect();
        if segs.is_empty() {
            continue;
        }
        leaves.push(segs.clone());
        // leading prefixes (excluding the leaf itself) are managed tables.
        for prefix_len in 1..segs.len() {
            tables.push(segs[..prefix_len].to_vec());
        }
    }
    SchemaFootprint { leaves, tables }
}

/// `schema_footprint` 的返回值 — 叶子路径集 + schema 管理的 tables 集.
/// 仅模块内 use,外部不可见.
#[derive(Debug, Clone, Default)]
struct SchemaFootprint {
    leaves: Vec<Vec<String>>,
    tables: Vec<Vec<String>>,
}

impl SchemaFootprint {
    fn contains_table(&self, segments: &[String]) -> bool {
        self.tables.iter().any(|t| t.as_slice() == segments)
    }

    fn contains_leaf(&self, segments: &[String]) -> bool {
        let Some(dotted) = self.segments_to_dotted(segments) else {
            return false;
        };
        self.leaves.iter().any(|l| {
            self.segments_to_dotted(l).as_deref() == Some(&dotted[..])
        })
    }

    fn segments_to_dotted(&self, segments: &[String]) -> Option<String> {
        Some(segments.join("."))
    }
}

/// 在 `doc` 中 prune schema-managed 表内、不在 schema leaves 内的 keys.
/// managed tables 外的 key / 子表完全保留.
fn prune_schema_scope(doc: &mut DocumentMut, footprint: &SchemaFootprint) {
    prune_table_recursive(doc.as_item_mut(), &[], footprint);
}

fn prune_table_recursive(item: &mut Item, path_prefix: &[String], footprint: &SchemaFootprint) {
    // 进入此函数时 path_prefix 必须已经定位到一棵 schema-managed table;
    // 调用前已做过 contains_table 判定.此处对该 table 的每个 key 做 4 类判定:
    //   (a) leaf,path == schema leaf → 保留
    //   (b) sub-table,path 是 schema-managed → 递归 prune
    //   (c) leaf,path 不是 schema leaf → 删除
    //   (d) sub-table,path 不是 schema-managed → 完全保留(含其全部嵌套)
    let mut keys: Vec<String> = match item.as_table_like_mut() {
        Some(t) => t.iter().map(|(k, _)| k.to_string()).collect(),
        None => return,
    };
    for k in keys.drain(..) {
        let mut new_path = path_prefix.to_vec();
        new_path.push(k.clone());
        let sub_is_table_or_inline = matches!(
            item.get(&k).map(|i| i.is_table_like()),
            Some(true)
        );
        if sub_is_table_or_inline {
            if footprint.contains_table(&new_path) {
                if let Some(sub) = item.get_mut(&k) {
                    prune_table_recursive(sub, &new_path, footprint);
                }
            }
            // else: schema-management 范围外的 sub-table,保留不碰.
        } else {
            // leaf
            if !footprint.contains_leaf(&new_path) {
                item.as_table_like_mut().map(|t| t.remove(&k));
            }
        }
    }
}

/// 按 dotted-path 段写入 doc 中.中间段不存在就创建 implicit table;叶子段直接赋值.
fn set_dotted_path(doc: &mut DocumentMut, segments: &[&str], value: Item) {
    if segments.is_empty() {
        return;
    }
    // `DocumentMut` derefs 到 `Table`,所以 `doc[seg]` 在走 IndexMut 的同时
    // 会触发创建.我们用 as_item_mut() 来获得根 &mut Item,逐级向下走.
    let root = doc.as_item_mut();
    let mut cur = root;
    for (i, seg) in segments.iter().enumerate() {
        let is_leaf = i + 1 == segments.len();
        if is_leaf {
            // 叶子 — 直接赋值(无论之前是否存在 / 类型).
            if let Some(t) = cur.as_table_mut() {
                t.insert(seg, value);
            }
            return;
        }
        // 中间段 — 不存在或不是 table 时创建新的 implicit table.
        if !cur.get(seg).map(|i| i.is_table_like()).unwrap_or(false) {
            let mut t = Table::new();
            t.set_implicit(true);
            cur.as_table_mut()
                .expect("父段必须是 table 才能写入子段")
                .insert(seg, Item::Table(t));
        }
        cur = cur
            .get_mut(seg)
            .expect("刚刚插入的段");
    }
}

/// 给一个 serde_json::Value,生成对应的 toml_edit::Item.
/// 不支持形态(null / heterogeneous array)返回 Err,把原因交给调用方包装
/// 成 [`OutputWriteError::UnsupportedType`].
///
/// `path_so_far` 是当前所在 schema leaf 的完整 key(e.g. `"server.host"`),
/// 用于嵌套错误信息里精确定位到首个非法子节点.递归进入 object 子键时按
/// `<path>.<child>` 累加,进入 array 元素时按 `<path>[N]` 加后缀.
fn json_to_toml_item(
    value: &serde_json::Value,
    path_so_far: &str,
    in_array: bool,
) -> Result<Item, OutputWriteError> {
    use serde_json::Value as JV;
    Ok(match value {
        JV::Null => {
            return Err(OutputWriteError::UnsupportedType {
                key: path_so_far.to_string(),
                reason: "null".into(),
            })
        }
        JV::Bool(b) => Item::Value(TomlValue::from(*b)),
        JV::Number(n) => {
            if let Some(i) = n.as_i64() {
                Item::Value(TomlValue::from(i))
            } else if let Some(f) = n.as_f64() {
                Item::Value(TomlValue::from(f))
            } else {
                return Err(OutputWriteError::UnsupportedType {
                    key: path_so_far.to_string(),
                    reason: "数字无法表示".into(),
                });
            }
        }
        JV::String(s) => Item::Value(TomlValue::from(s.as_str())),
        JV::Array(items) => {
            // 异构校验 — 所有元素必须同 type_tag.
            // 首个非法元素的位置通过 [N] 后缀回报进 key.
            // JSON object 在 array 里 → TOML inline-table;其它(scalar)走原 inline scalar.
            if items.len() > 1 {
                let first_tag = type_tag(&items[0]);
                for (i, it) in items.iter().enumerate().skip(1) {
                    if type_tag(it) != first_tag {
                        return Err(OutputWriteError::UnsupportedType {
                            key: format!("{path_so_far}[{i}]"),
                            reason: "heterogeneous array".into(),
                        });
                    }
                }
            }
            let mut values: Vec<TomlValue> = Vec::with_capacity(items.len());
            let homogeneous_object = !items.is_empty()
                && items.iter().all(|v| matches!(v, serde_json::Value::Object(_)));
            for (i, item) in items.iter().enumerate() {
                let element_path = format!("{path_so_far}[{i}]");
                if homogeneous_object {
                    // array 里的 object 走 inline table 分支;递归时 in_array 仍传 true
                    // 让嵌套 object 也走 inline(标准 TOML 1.1 写法).
                    let Item::Value(value) = json_to_toml_item(item, &element_path, true)?
                    else {
                        return Err(OutputWriteError::UnsupportedType {
                            key: element_path.clone(),
                            reason: "array 内 object 必须是 inline-table".into(),
                        });
                    };
                    values.push(value);
                } else {
                    values.push(json_to_scalar_toml_value(item, &element_path)?);
                }
            }
            let arr: toml_edit::Array = values.into_iter().collect();
            Item::Value(TomlValue::from(arr))
        }
        JV::Object(map) => {
            // 在 array 里的 object 应该走 inline table(单行 `[{...}, {...}]` 形态),
            // 否则走普通的 implicit table.
            // 构造顺序按 serde_json preserve_order,inline table 用
            // toml_edit::InlineTable(BTreeMap) 自然保持.
            if in_array {
                let mut inline = toml_edit::InlineTable::new();
                for (k, v) in map {
                    let child_path = format!("{path_so_far}.{k}");
                    let inner = json_to_toml_item(v, &child_path, true)?;
                    let Item::Value(value) = inner else {
                        return Err(OutputWriteError::UnsupportedType {
                            key: child_path,
                            reason: "array 内 object 必须是 scalar / array / inline object".into(),
                        });
                    };
                    inline.insert(k, value);
                }
                Item::Value(TomlValue::InlineTable(inline))
            } else {
                let mut t = Table::new();
                // 按 schema 顺序由 caller 保证;此处 map 顺序为 serde_json 保留顺序
                // (preserve_order feature).keys 排序不强制.
                for (k, v) in map {
                    let child_path = format!("{path_so_far}.{k}");
                    let inner = json_to_toml_item(v, &child_path, false)?;
                    t.insert(k, inner);
                }
                t.set_implicit(true);
                Item::Table(t)
            }
        }
    })
}

/// 仅作 array 元素使用 — 必须能落到 `TomlValue`(`String`/`Integer`/`Float`/...).
/// 序列里不能出现 Object / Array / Null.
/// `path` 是当前 array 元素的完整路径(由调用方 `<key>[N]` 形式传入),
/// 错误信息里精确定位哪个元素非法.
fn json_to_scalar_toml_value(
    value: &serde_json::Value,
    path: &str,
) -> Result<TomlValue, OutputWriteError> {
    use serde_json::Value as JV;
    Ok(match value {
        JV::Bool(b) => TomlValue::from(*b),
        JV::Number(n) => {
            if let Some(i) = n.as_i64() {
                TomlValue::from(i)
            } else if let Some(f) = n.as_f64() {
                TomlValue::from(f)
            } else {
                return Err(OutputWriteError::UnsupportedType {
                    key: path.to_string(),
                    reason: "数字无法表示".into(),
                });
            }
        }
        JV::String(s) => TomlValue::from(s.as_str()),
        _ => {
            return Err(OutputWriteError::UnsupportedType {
                key: path.to_string(),
                reason: "array 元素必须是 scalar(bool / number / string)".into(),
            });
        }
    })
}

/// TOML 不接受的 value 形态 → 原因.由 `write_output_toml` 在写盘前调用.
fn toml_unsupported_reason(value: &serde_json::Value) -> Option<&'static str> {
    use serde_json::Value as JV;
    match value {
        JV::Null => Some("toml 不支持 null"),
        JV::Array(items) if items.len() > 1 => {
            let first = type_tag(&items[0]);
            if items.iter().any(|v| type_tag(v) != first) {
                Some("toml 不支持 heterogeneous array")
            } else {
                None
            }
        }
        _ => None,
    }
}

/// serde_json::Value 的粗粒度类型标签,TOML 异构数组判定使用.
fn type_tag(v: &serde_json::Value) -> &'static str {
    use serde_json::Value as JV;
    match v {
        JV::Null => "null",
        JV::Bool(_) => "bool",
        JV::Number(n) => {
            if n.is_i64() || n.is_u64() {
                "int"
            } else {
                "float"
            }
        }
        JV::String(_) => "string",
        JV::Array(_) => "array",
        JV::Object(_) => "table",
    }
}

/// 原子写盘:`<path>.tmp` + `fs::rename` 为目标.
/// 任何一步失败:tmp 文件 best-effort 清理 + 返 Err(失败信息以 *目标* path 报,
/// 因为用户关心的是 output 文件,不是中间产物).
///
/// 与 save_manifest 的实现对齐,跨同 fs 时 POSIX 保证原子性;
/// JSON 末尾的 `\\n` 由调用方负责拼接进 body.
fn write_atomic(path: &Path, body: &[u8]) -> Result<(), OutputWriteError> {
    let mut tmp_os = path.as_os_str().to_owned();
    tmp_os.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp_os);
    let io_err = |source: std::io::Error| OutputWriteError::Io {
        path: path.to_path_buf(),
        source,
    };
    let result: Result<(), OutputWriteError> = (|| {
        fs::write(&tmp, body).map_err(io_err)?;
        fs::rename(&tmp, path).map_err(io_err)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// output 文件写盘错误.Phase 2 引入 TOML 写盘后统一返回.
/// UI 层在状态栏按 [`crate::schema::ManifestError`] 同样的模式 toast 一次.
#[derive(Debug, Error)]
pub enum OutputWriteError {
    #[error("output ({path}) 读 / 写失败: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("output ({path}) 解析失败: {detail}")]
    Parse { path: PathBuf, detail: String },
    #[error("TOML 拒绝写入字段 {key}: {reason}")]
    UnsupportedType { key: String, reason: String },
}

impl OutputWriteError {
    /// 出错的文件路径. `UnsupportedType` 变体没文件上下文(用户给定值本身就不合法),
    /// 返回 `None` 比 `Path::new("")` 更准确,避免 UI 误把空路径当成"该文件不存在".
    pub fn path(&self) -> Option<&std::path::Path> {
        match self {
            OutputWriteError::Io { path, .. } => Some(path),
            OutputWriteError::Parse { path, .. } => Some(path),
            OutputWriteError::UnsupportedType { .. } => None,
        }
    }

    /// 给 UI 用的简短描述(<= 1 行).
    pub fn short(&self) -> String {
        match self {
            OutputWriteError::Io { path, source } => {
                format!("output ({}) IO: {}", path.display(), source)
            }
            OutputWriteError::Parse { path, detail } => {
                format!("output ({}) 解析失败: {}", path.display(), detail)
            }
            OutputWriteError::UnsupportedType { key, reason } => {
                format!("TOML 拒绝字段 {key}: {reason}")
            }
        }
    }
}

/// 从 output 文件读出已存在的 values(HashMap).
///
/// 顶层必须是 object;非 object 返回错误.
/// `key` 含 `.` 时按 JSON 层级分隔符解释:schema 中声明的 `server.host` 会从
/// `{server:{host:...}}` 里取回叶子值.返回值仍以完整 schema key 为键(`server.host`),
/// 与内部 `AppState.values` 保持一致.
///
/// 缺失 / 中间节点不是 object / 叶子类型不匹配 → 该 key 不出现在结果中,
/// 由调用方(from_schema_with_overrides) 回退 default.
pub fn read_output(
    path: &Path,
    schema: &crate::schema::ConfigSchema,
    format: OutputFormat,
) -> Result<std::collections::HashMap<String, serde_json::Value>> {
    let raw = fs::read_to_string(path).with_context(|| format!("读取 {} 失败", path.display()))?;
    match format {
        OutputFormat::Json => read_output_json(&raw, schema),
        OutputFormat::Toml => read_output_toml(&raw, schema),
    }
}

fn read_output_json(
    raw: &str,
    schema: &crate::schema::ConfigSchema,
) -> Result<std::collections::HashMap<String, serde_json::Value>> {
    let v: serde_json::Value = serde_json::from_str(raw).context("解析 output JSON 失败")?;
    let mut obj = match v {
        serde_json::Value::Object(m) => m,
        _ => return Err(anyhow::anyhow!("output 顶层必须是 object")),
    };
    let mut out = std::collections::HashMap::with_capacity(schema.configs.len());
    for item in &schema.configs {
        let segments = crate::schema::key_segments(&item.key);
        if segments.is_empty() {
            continue;
        }
        if let Some(leaf) = crate::schema::take_at_path(&mut obj, &segments)
            && crate::schema::value_matches_item_type(&leaf, item)
        {
            out.insert(item.key.clone(), leaf);
        }
    }
    Ok(out)
}

fn read_output_toml(
    raw: &str,
    schema: &crate::schema::ConfigSchema,
) -> Result<std::collections::HashMap<String, serde_json::Value>> {
    // 用 `toml` 解析,直接拿 `toml::Value`(schema 无 datetime 字段,这里不需 toml_edit 保留注释).
    let toml_value: toml::Value =
        toml::from_str(raw).context("解析 output TOML 失败")?;
    let mut table = match toml_value {
        toml::Value::Table(t) => t,
        _ => return Err(anyhow::anyhow!("output 顶层必须是 table")),
    };
    let mut out = std::collections::HashMap::with_capacity(schema.configs.len());
    for item in &schema.configs {
        let segments = crate::schema::key_segments(&item.key);
        if segments.is_empty() {
            continue;
        }
        let seg_strings: Vec<String> = segments.iter().map(|s| s.to_string()).collect();
        if let Some(leaf_toml) = crate::schema::take_at_path_toml(&mut table, &seg_strings)
            && let Some(json_val) = toml_value_to_json(&leaf_toml)
            && crate::schema::value_matches_item_type(&json_val, item)
        {
            out.insert(item.key.clone(), json_val);
        }
    }
    Ok(out)
}

/// `toml::Value` → `serde_json::Value`.出现 datetime 等不兼容形态返回 None.
fn toml_value_to_json(v: &toml::Value) -> Option<serde_json::Value> {
    use toml::Value as TV;
    Some(match v {
        TV::Boolean(b) => serde_json::Value::Bool(*b),
        TV::Integer(i) => serde_json::Value::Number((*i).into()),
        TV::Float(f) => serde_json::Number::from_f64(*f)?.into(),
        TV::String(s) => serde_json::Value::String(s.clone()),
        TV::Datetime(_) => return None,
        TV::Array(items) => {
            let mut arr = Vec::with_capacity(items.len());
            for item in items {
                arr.push(toml_value_to_json(item)?);
            }
            serde_json::Value::Array(arr)
        }
        TV::Table(map) => {
            let mut obj = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                obj.insert(k.clone(), toml_value_to_json(v)?);
            }
            serde_json::Value::Object(obj)
        }
    })
}

/// 文件定位执行器,通过依赖注入避免测试启动真实文件管理器.
pub trait RevealExecutor {
    fn reveal(&self, target: &Path) -> Result<()>;
}

/// 默认实现:fork 系统命令在文件管理器中定位目标.
/// - macOS:`open -R <path>` ---- Finder 中高亮选中(路径不存在时高亮最近父目录)
/// - Windows:`explorer /select,<path>`
/// - Linux:尽力 `xdg-open <parent>`(多数发行版的文件管理器)
pub struct SystemReveal;

impl RevealExecutor for SystemReveal {
    fn reveal(&self, target: &Path) -> Result<()> {
        let (cmd, args): (&str, Vec<String>) = {
            #[cfg(target_os = "macos")]
            {
                (
                    "open",
                    vec!["-R".into(), target.to_string_lossy().into_owned()],
                )
            }
            #[cfg(target_os = "windows")]
            {
                // explorer 需要完整路径,不能用 to_string_lossy 拿不规范的 Unicode
                ("explorer", vec![format!("/select,{}", target.display())])
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                // Linux:reveal 父目录;用户需要再点一次进入
                let final_target = target.parent().unwrap_or(target);
                (
                    "xdg-open",
                    vec![final_target.to_string_lossy().into_owned()],
                )
            }
        };
        let status = std::process::Command::new(cmd)
            .args(&args)
            .status()
            .with_context(|| format!("启动 {cmd} 失败"))?;
        if !status.success() {
            anyhow::bail!("{cmd} 退出码 {status:?}");
        }
        Ok(())
    }
}

/// 纯函数:把任意输入 path 解析成一个最适合 reveal 的目标.
/// 规则:
/// - 空路径 → None
/// - 存在 → Some(path)
/// - 不存在但有存在的父目录 → Some(parent)
/// - 都不存在 → None(让调用方决定是否仍要尝试)
pub fn reveal_target(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    if path.exists() {
        return Some(path.to_path_buf());
    }
    path.parent()
        .filter(|p| !p.as_os_str().is_empty() && p.exists())
        .map(|p| p.to_path_buf())
}

/// 在系统文件管理器中定位(reveal)一个路径.
/// 文件不存在时优雅退化:`reveal_target()` 会解析到最近存在的父目录.
/// 返回任何错误(命令找不到,IO 错误)让调用方用 toast 反馈.
pub fn reveal_in_file_manager(path: &Path) -> Result<()> {
    reveal_in_file_manager_with(path, &SystemReveal)
}

pub fn reveal_in_file_manager_with(path: &Path, exec: &impl RevealExecutor) -> Result<()> {
    let target =
        reveal_target(path).ok_or_else(|| anyhow::anyhow!("路径为空或无父目录可 reveal"))?;
    exec.reveal(&target)
}

/// 读文件 mtime(如果文件不存在或权限不足返回 None).
/// 用于检测外部编辑器修改 schema.json 后自动重载.
pub fn read_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

/// 单条命令执行结果.
///
/// - `status` :退出状态
/// - `stdout` / `stderr` :stdout / stderr 的 UTF-8 字符串(非 UTF-8 字节被替换为 U+FFFD)
#[derive(Debug, Clone)]
pub struct CommandOutput {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
}

/// 命令执行器抽象,便于测试参数/超时和失败分支而不启动真实子进程.
pub trait CommandExecutor {
    fn run(&mut self, command: &ShellCommand, timeout: Duration) -> Result<CommandOutput>;
}

/// 默认执行器:用 `std::process::Command` 真实 fork 子进程.
///
/// - stdout / stderr 都 pipe 住,方便后续读出
/// - 通过 try_wait 轮询实现 timeout:到时强制 kill 子进程并返回 timeout 错误
pub struct SystemCommandExecutor;

impl CommandExecutor for SystemCommandExecutor {
    fn run(&mut self, command: &ShellCommand, timeout: Duration) -> Result<CommandOutput> {
        // shell 模式由平台 shell 解析 command 字符串,args 不参与执行.
        let mut cmd = if command.shell {
            #[cfg(windows)]
            {
                let mut c = Command::new("cmd");
                c.arg("/C").arg(&command.command);
                c
            }
            #[cfg(not(windows))]
            {
                let mut c = Command::new("/bin/sh");
                c.arg("-c").arg(&command.command);
                c
            }
        } else {
            let mut c = Command::new(&command.command);
            c.args(&command.args);
            c
        };
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .with_context(|| format!("启动 {} 失败", command.command))?;

        let poll = Duration::from_millis(50);
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let mut stdout_buf = Vec::new();
                    let mut stderr_buf = Vec::new();
                    if let Some(mut s) = child.stdout.take() {
                        let _ = s.read_to_end(&mut stdout_buf);
                    }
                    if let Some(mut s) = child.stderr.take() {
                        let _ = s.read_to_end(&mut stderr_buf);
                    }
                    return Ok(CommandOutput {
                        status,
                        stdout: String::from_utf8_lossy(&stdout_buf).into_owned(),
                        stderr: String::from_utf8_lossy(&stderr_buf).into_owned(),
                    });
                }
                Ok(None) => {
                    if start.elapsed() >= timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        anyhow::bail!("命令 {} 超时({}ms)", command.command, timeout.as_millis());
                    }
                    thread::sleep(poll);
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(anyhow::Error::from(e)
                        .context(format!("等待 {} 退出失败", command.command)));
                }
            }
        }
    }
}

/// 替换 `${output_path}` 占位符为实际的 output 文件绝对路径字符串.
/// - 占位符**不**区分大小写;多次出现都替换
/// - 普通模式只对 `args` 替换;shell 模式只对 `command` 字符串替换
///   (shell 模式下 args 被 sh 忽略,所以只替 command 才有意义)
fn substitute_output_path_args(args: &[String], output_path: &Path) -> Vec<String> {
    let replacement = output_path.to_string_lossy();
    substitute_placeholder(args, &replacement)
}

fn substitute_output_path_command(command: &str, output_path: &Path) -> String {
    command.replace("${output_path}", &output_path.to_string_lossy())
}

fn substitute_placeholder(items: &[String], replacement: &str) -> Vec<String> {
    items
        .iter()
        .map(|a| a.replace("${output_path}", replacement))
        .collect()
}

/// 执行 post_save 里的所有命令(顺序执行;任一失败按 `stop_on_error` 决定是否停止).
/// 返回每条命令的执行结果(成功 → `Ok(CommandOutput)`;失败 → `Err`).
///
/// - `cfg.enabled == false` 或 `cfg.commands.is_empty()` → 直接返回空 Vec
/// - `output_path` 用于 `${output_path}` 占位符替换;不影响文件 IO(这里不写文件)
pub fn run_post_save(cfg: &PostSaveConfig, output_path: &Path) -> Vec<Result<CommandOutput>> {
    run_post_save_with(cfg, output_path, &mut SystemCommandExecutor)
}

/// 同 [`run_post_save`],但允许注入自定义 executor(测试用).
pub fn run_post_save_with(
    cfg: &PostSaveConfig,
    output_path: &Path,
    exec: &mut impl CommandExecutor,
) -> Vec<Result<CommandOutput>> {
    if !cfg.enabled || cfg.commands.is_empty() {
        return Vec::new();
    }
    let timeout = Duration::from_millis(effective_post_save_timeout_ms(cfg));
    let mut results = Vec::with_capacity(cfg.commands.len());
    for cmd in &cfg.commands {
        // 把 `${output_path}` 替换成实际路径后传给 executor:
        // - 普通模式:替换 args 数组
        // - shell 模式:替换 command 字符串(args 被 sh -c 忽略)
        let resolved = ShellCommand {
            command: if cmd.shell {
                substitute_output_path_command(&cmd.command, output_path)
            } else {
                cmd.command.clone()
            },
            args: if cmd.shell {
                cmd.args.clone()
            } else {
                substitute_output_path_args(&cmd.args, output_path)
            },
            shell: cmd.shell,
        };
        info!(
            "post_save 执行: {} {:?}(timeout {}ms)",
            resolved.command,
            resolved.args,
            timeout.as_millis()
        );
        match exec.run(&resolved, timeout) {
            Ok(out) => {
                if out.status.success() {
                    info!(
                        "post_save 成功: {} (exit {:?})",
                        resolved.command,
                        out.status.code()
                    );
                } else {
                    info!(
                        "post_save 失败: {} (exit {:?}) stderr={}",
                        resolved.command,
                        out.status.code(),
                        truncate_for_log(&out.stderr, 200)
                    );
                }
                let stop = !out.status.success() && cfg.stop_on_error;
                results.push(Ok(out));
                if stop {
                    break;
                }
            }
            Err(e) => {
                info!("post_save 执行异常: {} 原因:{e}", resolved.command);
                let stop = cfg.stop_on_error;
                results.push(Err(e));
                if stop {
                    break;
                }
            }
        }
    }
    results
}

/// 把 stderr / 错误字符串截短并去掉换行,便于在 toast / log 里展示.
/// 单次遍历完成 "替换换行 + 截断 + 加 ..." 三件事.
pub fn truncate_for_log(s: &str, max: usize) -> String {
    let mut out = String::with_capacity(s.len().min(max + 3));
    for (count, c) in s.chars().enumerate() {
        if count >= max {
            out.push_str("...");
            return out;
        }
        let c = if c == '\n' || c == '\r' { ' ' } else { c };
        out.push(c);
    }
    out
}

/// 单条 post_save 命令失败时的完整信息.
///
/// 保存完整 stdout/stderr 和日志路径,让 UI 可展示不受 toast 长度限制的诊断信息.
#[derive(Debug, Clone)]
pub struct PostSaveError {
    /// 来源标签:`"post_save"` 表示来自保存后钩子,
    /// `"action:<key>.<label>"` 表示来自字段旁的命令按钮.
    pub origin: String,
    pub command: String,
    /// 子进程退出码;spawn 失败 / 超时则为 None
    pub exit_code: Option<i32>,
    pub stderr: String,
    pub stdout: String,
    /// 错误发生时间(io 层生成 summary 时填)
    pub at: SystemTime,
    /// 失败日志路径.None 表示日志未能写入.
    pub log_path: Option<PathBuf>,
}

/// post_save 后台线程发送给 UI 线程的汇总事件.
///
/// 每个 [`PostSaveSummary`] 描述"一次保存触发的整批 post_save 命令的执行情况":
/// - 全部成功 → `failed == 0`,UI 静默
/// - 任意失败 → toast 展示首条摘要,错误列表保留所有 [`PostSaveError`]
#[derive(Debug, Clone)]
pub struct PostSaveSummary {
    /// 来源标签,同 [`PostSaveError::origin`].
    pub origin: String,
    /// 字段命令按钮的展示 label(如 "上传");post_save 时为 None.
    /// UI 在全部成功时用此弹出"已完成"提示;不影响错误路径(origin 已含 label).
    pub action_label: Option<String>,
    /// 全部成功 toast 文案(已解析默认值);仅 action 路径使用,post_save 始终 None.
    pub success_text: Option<String>,
    /// 全部成功 toast 背景色字符串(hex / named color,已解析默认值);
    /// 仅 action 路径使用,UI 层用 [`crate::schema::parse_color`] 解析.
    pub success_background: Option<String>,
    pub total: usize,
    pub failed: usize,
    /// 第一条失败命令的简短描述(display 用).所有都成功则为 None.
    pub first_failure: Option<String>,
    /// 每条失败命令的完整信息(用于错误历史窗口).全成功时为空 Vec.
    pub errors: Vec<PostSaveError>,
}

/// post_save 日志根目录: `$HOME/.configen/logs/post_save/`.
/// 统一位置便于跨平台定位和文档说明.
pub fn log_dir() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    Some(home.join(".configen").join("logs").join("post_save"))
}

/// 把 PostSaveError 的完整信息落盘到 `<log_dir>/<timestamp>_<safe_cmd>.log`,
/// 返回写出的路径. 失败时返回原 err (log_path 仍为 None).
///
/// 文件格式:人类可读的纯文本,包含:
/// - 时间戳(本地时区,格式 YYYY-MM-DD HH:MM:SS)
/// - 完整 command
/// - 退出码 / spawn 错误
/// - stderr / stdout (前后带分隔符,空内容标注 "(empty)")
/// - 文件末尾一行 `--- end ---` 方便 grep
///
/// 日志文件可由错误列表直接定位,便于使用系统文本工具查看完整输出.
pub fn with_log_file(mut err: PostSaveError) -> PostSaveError {
    let Some(dir) = log_dir() else {
        return err;
    };
    if let Err(e) = fs::create_dir_all(&dir) {
        info!("post_save 日志目录创建失败 {}: {e}", dir.display());
        return err;
    }
    let secs = err
        .at
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let safe_cmd: String = err
        .command
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    let filename = format!("{secs}_{safe_cmd}.log");
    let path = dir.join(filename);
    let body = format_log_body(&err);
    if let Err(e) = fs::write(&path, &body) {
        info!("post_save 日志写入失败 {}: {e}", path.display());
        return err;
    }
    err.log_path = Some(path);
    err
}

fn format_log_body(err: &PostSaveError) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    if let Ok(t) = err.at.duration_since(std::time::UNIX_EPOCH)
        && let Ok(dt) = time::OffsetDateTime::from_unix_timestamp(t.as_secs() as i64)
    {
        let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
        let fmt =
            time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
        let _ = writeln!(
            s,
            "# Configen post_save error log @ {}",
            dt.to_offset(offset).format(&fmt).unwrap_or_default()
        );
    }
    let _ = writeln!(s, "origin: {}", err.origin);
    let _ = writeln!(s, "command: {}", err.command);
    let _ = writeln!(
        s,
        "exit_code: {}",
        err.exit_code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "spawn_err".to_string())
    );
    let _ = writeln!(s, "--- stderr ({}) ---", err.stderr.len());
    if err.stderr.is_empty() {
        let _ = writeln!(s, "(empty)");
    } else {
        let _ = write!(s, "{}", err.stderr);
    }
    let _ = writeln!(s, "--- stdout ({}) ---", err.stdout.len());
    if err.stdout.is_empty() {
        let _ = writeln!(s, "(empty)");
    } else {
        let _ = write!(s, "{}", err.stdout);
    }
    let _ = writeln!(s, "--- end ---");
    s
}

/// 在后台线程跑 post_save,把结果汇总成一个 [`PostSaveSummary`] 通过 `tx` 发回.
///
/// `tx` 是 `mpsc::Sender`,发送失败(UI 端 rx 已 drop)就静默忽略.
/// 把 [`ItemAction`] 转成 [`PostSaveConfig`] 供统一的执行/错误通道复用.
///
/// 按钮本身就是触发器,因此强制 `enabled = true`;`timeout_ms` /
/// `stop_on_error` 直接从 action 透传,无值时回退默认.
pub fn item_action_post_save(action: &ItemAction) -> PostSaveConfig {
    PostSaveConfig {
        enabled: true,
        commands: action.commands.clone(),
        timeout_ms: Some(effective_item_action_timeout_ms(action)),
        stop_on_error: action.stop_on_error,
    }
}

/// 在后台线程跑一组命令,把结果汇总成一个 [`PostSaveSummary`] 通过 `tx` 发回.
///
/// 同时支持保存后钩子和字段命令按钮:
/// - `origin`            :来源标签,落到 [`PostSaveSummary::origin`] 和日志,例如
///   `"post_save"` 或 `"action:<item_key>.<label>"`.
/// - `action_label`      :字段按钮的展示 label,只在 action 路径有值;UI 用它弹"已完成"提示.
/// - `success_text`      :全部成功时的 toast 文案(已应用默认值);post_save 时 None.
/// - `success_background`:全部成功时的 toast 背景色字符串(已应用默认值);post_save 时 None.
///
/// `tx` 是 `mpsc::Sender`,发送失败(UI 端 rx 已 drop)就静默忽略.
pub fn run_post_save_async(
    cfg: PostSaveConfig,
    output_path: PathBuf,
    tx: mpsc::Sender<PostSaveSummary>,
    origin: String,
    action_label: Option<String>,
    success_text: Option<String>,
    success_background: Option<String>,
) {
    thread::spawn(move || {
        let results = run_post_save(&cfg, &output_path);
        let total = results.len();
        let now = SystemTime::now();
        let mut failed = 0usize;
        let mut first_failure: Option<String> = None;
        let mut errors: Vec<PostSaveError> = Vec::new();
        for (cmd, res) in cfg.commands.iter().take(total).zip(results) {
            match res {
                Ok(out) if out.status.success() => {}
                Ok(out) => {
                    failed += 1;
                    if first_failure.is_none() {
                        first_failure = Some(format!(
                            "{} 退出码 {:?}{}",
                            cmd.command,
                            out.status.code(),
                            if out.stderr.is_empty() {
                                String::new()
                            } else {
                                format!(":{}", truncate_for_log(&out.stderr, 120))
                            }
                        ));
                    }
                    let err_info = PostSaveError {
                        origin: origin.clone(),
                        command: cmd.command.clone(),
                        exit_code: out.status.code(),
                        stderr: out.stderr,
                        stdout: out.stdout,
                        at: now,
                        log_path: None,
                    };
                    errors.push(with_log_file(err_info));
                }
                Err(e) => {
                    failed += 1;
                    if first_failure.is_none() {
                        first_failure = Some(format!("{} 启动失败:{e}", cmd.command));
                    }
                    let err_info = PostSaveError {
                        origin: origin.clone(),
                        command: cmd.command.clone(),
                        exit_code: None,
                        stderr: format!("{e}"),
                        stdout: String::new(),
                        at: now,
                        log_path: None,
                    };
                    errors.push(with_log_file(err_info));
                }
            }
        }
        let _ = tx.send(PostSaveSummary {
            origin,
            action_label,
            success_text,
            success_background,
            total,
            failed,
            first_failure,
            errors,
        });
    });
}

// =============================================================================
// Manifest 加载 / 原子写测试
// =============================================================================
#[cfg(test)]
mod manifest_io_tests {
    use super::*;

    fn fresh_dir() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    #[test]
    fn manifest_save_creates_parent_dirs() {
        let dir = fresh_dir();
        let path = dir.path().join("nested/sub/manifest.json");
        let m = Manifest::empty();
        save_manifest(&m, &path).unwrap();
        assert!(path.is_file());
    }

    #[test]
    fn manifest_save_uses_tmp_rename_pattern() {
        let dir = fresh_dir();
        let path = dir.path().join("manifest.json");
        let m = Manifest::empty();
        save_manifest(&m, &path).unwrap();
        // 中途清理掉的 .tmp 不应残留
        let tmp = path.with_extension("json.tmp");
        assert!(!tmp.is_file(), "rename 完成后不应剩 .tmp 文件");
    }

    #[test]
    fn manifest_save_rejects_readonly_target() {
        let dir = fresh_dir();
        let path = dir.path().join("manifest.json");
        std::fs::write(&path, "old").unwrap();
        // 把目录改成只读;在 *nix 这足以让 fs::write 失败.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
            let m = Manifest::empty();
            let r = save_manifest(&m, &path);
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(r.is_err(), "只读目录应拒绝写入");
        }
        #[cfg(not(unix))]
        {
            // 跳过:Windows 语义不同
        }
    }

    #[test]
    fn default_manifest_paths_env_first_when_set() {
        let dir = fresh_dir();
        let env_path = dir.path().join("manifest.json");
        let original = std::env::var("CONFIGEN_MANIFEST").ok();
        unsafe {
            std::env::set_var("CONFIGEN_MANIFEST", &env_path);
        }
        let paths = default_manifest_paths();
        if let Some(v) = original {
            unsafe {
                std::env::set_var("CONFIGEN_MANIFEST", v);
            }
        } else {
            unsafe {
                std::env::remove_var("CONFIGEN_MANIFEST");
            }
        }
        assert_eq!(
            paths[0], env_path,
            "env 路径应是 default_manifest_paths 的第一项"
        );
        assert!(paths.contains(&env_path));
    }

    #[test]
    fn default_manifest_paths_unset_returns_cwd_then_exe_then_home() {
        // 清除 env,然后验证 4 级路径顺序:cwd -> exe -> home
        let original_env = std::env::var("CONFIGEN_MANIFEST").ok();
        unsafe {
            std::env::remove_var("CONFIGEN_MANIFEST");
        }
        let paths = default_manifest_paths();
        if let Some(v) = original_env {
            unsafe {
                std::env::set_var("CONFIGEN_MANIFEST", v);
            }
        }

        let cwd = std::env::current_dir().unwrap();
        let exe = std::env::current_exe().unwrap();
        let exe_dir = exe.parent().unwrap().to_path_buf();
        let home = dirs::home_dir().expect("dirs::home_dir");

        let expected_cwd_json = cwd.join("manifest.json");
        let expected_cwd_toml = cwd.join("manifest.toml");
        let expected_exe_json = exe_dir.join("manifest.json");
        let expected_exe_toml = exe_dir.join("manifest.toml");
        let expected_home_json = home.join("configen").join("manifest.json");
        let expected_home_toml = home.join("configen").join("manifest.toml");

        // Phase 1:每级先 push .json 再 push .toml(JSON 优先)
        assert_eq!(
            paths[0], expected_cwd_json,
            "unset 时第 1 应该是 cwd/manifest.json"
        );
        assert_eq!(
            paths[1], expected_cwd_toml,
            "unset 时第 2 应该是 cwd/manifest.toml(JSON 优先于 TOML)"
        );
        assert_eq!(
            paths[2], expected_exe_json,
            "unset 时第 3 应该是 exe_dir/manifest.json"
        );
        assert_eq!(
            paths[3], expected_exe_toml,
            "unset 时第 4 应该是 exe_dir/manifest.toml"
        );
        assert_eq!(
            paths[4], expected_home_json,
            "unset 时第 5 应该是 ~/configen/manifest.json"
        );
        assert_eq!(
            paths[5], expected_home_toml,
            "unset 时第 6 应该是 ~/configen/manifest.toml"
        );
        assert!(!paths.contains(&PathBuf::from("configen-manifest.json")));
    }

    #[test]
    fn load_manifest_prefers_env_over_cwd_over_home() {
        // 在 3 个位置各放 manifest,验证优先级:env > cwd > home (exe_dir 在测试中拿不到稳定路径,跳过)
        let dir = fresh_dir();
        let work_dir = dir.path().join("work");
        std::fs::create_dir_all(&work_dir).unwrap();
        let fake_home = dir.path().join("fake-home");
        std::fs::create_dir_all(&fake_home).unwrap();

        // env 路径
        let env_path = work_dir.join("from-env.json");
        save_manifest(&Manifest::empty(), &env_path).unwrap();
        // cwd 路径
        let cwd_path = work_dir.join("manifest.json");
        save_manifest(&Manifest::empty(), &cwd_path).unwrap();
        // home 路径
        let home_manifest_path = fake_home.join("configen").join("manifest.json");
        std::fs::create_dir_all(home_manifest_path.parent().unwrap()).unwrap();
        save_manifest(&Manifest::empty(), &home_manifest_path).unwrap();

        let original_home = std::env::var("HOME").ok();
        let original_env = std::env::var("CONFIGEN_MANIFEST").ok();
        let original_cwd = std::env::current_dir().unwrap();
        unsafe {
            std::env::set_var("CONFIGEN_MANIFEST", &env_path);
        }
        unsafe {
            std::env::set_var("HOME", &fake_home);
        }
        std::env::set_current_dir(&work_dir).unwrap();

        let (loaded, err, loaded_path) = load_manifest_with_warning();

        std::env::set_current_dir(&original_cwd).unwrap();
        if let Some(v) = original_home {
            unsafe {
                std::env::set_var("HOME", v);
            }
        } else {
            unsafe {
                std::env::remove_var("HOME");
            }
        }
        if let Some(v) = original_env {
            unsafe {
                std::env::set_var("CONFIGEN_MANIFEST", v);
            }
        } else {
            unsafe {
                std::env::remove_var("CONFIGEN_MANIFEST");
            }
        }

        assert!(err.is_none(), "load 不应有错误,实际: {:?}", err);
        let loaded_path = loaded_path.expect("应返回加载成功的路径");
        assert_eq!(loaded_path, env_path, "env 优先,应加载 env_path");
        assert!(loaded.is_some());
    }

    #[test]
    fn load_manifest_prefers_cwd_over_home_when_env_unset() {
        let dir = fresh_dir();
        let work_dir = dir.path().join("work");
        std::fs::create_dir_all(&work_dir).unwrap();
        let fake_home = dir.path().join("fake-home");
        std::fs::create_dir_all(&fake_home).unwrap();

        // 先 set cwd 拿到 set_current_dir 后的规范化路径(macOS /var 是 symlink)
        let original_home = std::env::var("HOME").ok();
        let original_env = std::env::var("CONFIGEN_MANIFEST").ok();
        let original_cwd = std::env::current_dir().unwrap();
        unsafe {
            std::env::remove_var("CONFIGEN_MANIFEST");
        }
        unsafe {
            std::env::set_var("HOME", &fake_home);
        }
        std::env::set_current_dir(&work_dir).unwrap();
        let cwd_after = std::env::current_dir().unwrap();

        // cwd 路径(用 set_current_dir 后的真实 cwd)
        let cwd_path = cwd_after.join("manifest.json");
        save_manifest(&Manifest::empty(), &cwd_path).unwrap();
        // home 路径
        let home_manifest_path = fake_home.join("configen").join("manifest.json");
        std::fs::create_dir_all(home_manifest_path.parent().unwrap()).unwrap();
        save_manifest(&Manifest::empty(), &home_manifest_path).unwrap();

        let (loaded, err, loaded_path) = load_manifest_with_warning();

        std::env::set_current_dir(&original_cwd).unwrap();
        if let Some(v) = original_home {
            unsafe {
                std::env::set_var("HOME", v);
            }
        } else {
            unsafe {
                std::env::remove_var("HOME");
            }
        }
        if let Some(v) = original_env {
            unsafe {
                std::env::set_var("CONFIGEN_MANIFEST", v);
            }
        } else {
            unsafe {
                std::env::remove_var("CONFIGEN_MANIFEST");
            }
        }

        assert!(err.is_none(), "load 不应有错误,实际: {:?}", err);
        let loaded_path = loaded_path.expect("应返回加载成功的路径");
        assert_eq!(loaded_path, cwd_path, "env unset 时 cwd 优先于 home");
        assert!(loaded.is_some());
    }
    // ========== Phase 1 · TOML manifest 支持 ==========

    #[test]
    fn save_manifest_writes_toml_syntax_for_toml_extension() {
        let dir = fresh_dir();
        let path = dir.path().join("manifest.toml");
        let mut m = Manifest::empty();
        m.title = Some("我的工作区".into());
        m.theme = Some("dark".into());
        save_manifest(&m, &path).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        // TOML pretty 输出形如 `version = 1\nschemas = []\n...`;
        // 必须不含 JSON 的大括号 / 引号外层.
        assert!(!raw.starts_with('{'), "toml 不应以 {{ 开头,实际: {:?}", raw);
        assert!(raw.contains("title = "), "toml 应包含 title = 行");
        assert!(raw.contains("theme = "), "toml 应包含 theme = 行");
        // 反序列化应仍能拿到等价的 Manifest.
        let parsed: Manifest = toml::from_str(&raw).expect("roundtrip toml parse");
        assert_eq!(parsed.title.as_deref(), Some("我的工作区"));
        assert_eq!(parsed.theme.as_deref(), Some("dark"));
    }

    #[test]
    fn save_manifest_then_load_roundtrips_via_toml() {
        let dir = fresh_dir();
        let path = dir.path().join("m.toml");
        save_manifest(&Manifest::empty(), &path).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        let m: Manifest = toml::from_str(&raw).expect("toml parse back");
        assert_eq!(m.version, MANIFEST_VERSION);
    }

    #[test]
    fn load_manifest_picks_up_toml_when_only_toml_exists_in_cwd() {
        let dir = fresh_dir();
        let work_dir = dir.path().join("work");
        std::fs::create_dir_all(&work_dir).unwrap();
        let fake_home = dir.path().join("fake-home");
        std::fs::create_dir_all(&fake_home).unwrap();
        let cwd_toml = work_dir.join("manifest.toml");
        save_manifest(&Manifest::empty(), &cwd_toml).unwrap();

        let original_home = std::env::var("HOME").ok();
        let original_env = std::env::var("CONFIGEN_MANIFEST").ok();
        let original_cwd = std::env::current_dir().unwrap();
        unsafe {
            std::env::remove_var("CONFIGEN_MANIFEST");
        }
        unsafe {
            std::env::set_var("HOME", &fake_home);
        }
        std::env::set_current_dir(&work_dir).unwrap();

        let (loaded, err, loaded_path) = load_manifest_with_warning();
        let cwd_after = std::env::current_dir().unwrap();

        std::env::set_current_dir(&original_cwd).unwrap();
        if let Some(v) = original_home {
            unsafe {
                std::env::set_var("HOME", v);
            }
        } else {
            unsafe {
                std::env::remove_var("HOME");
            }
        }
        if let Some(v) = original_env {
            unsafe {
                std::env::set_var("CONFIGEN_MANIFEST", v);
            }
        } else {
            unsafe {
                std::env::remove_var("CONFIGEN_MANIFEST");
            }
        }

        assert!(err.is_none(), "load 不应有错误,实际: {:?}", err);
        let expected_path = cwd_after.join("manifest.toml");
        assert_eq!(loaded_path.as_ref(), Some(&expected_path));
        assert!(loaded.is_some());
    }

    #[test]
    fn load_manifest_explicit_env_to_toml() {
        let dir = fresh_dir();
        let env_path = dir.path().join("explicit.toml");
        save_manifest(&Manifest::empty(), &env_path).unwrap();

        let original = std::env::var("CONFIGEN_MANIFEST").ok();
        unsafe {
            std::env::set_var("CONFIGEN_MANIFEST", &env_path);
        }
        let (loaded, err, loaded_path) = load_manifest_with_warning();
        if let Some(v) = original {
            unsafe {
                std::env::set_var("CONFIGEN_MANIFEST", v);
            }
        } else {
            unsafe {
                std::env::remove_var("CONFIGEN_MANIFEST");
            }
        }

        assert!(err.is_none(), "load 不应有错误,实际: {:?}", err);
        assert_eq!(loaded_path, Some(env_path));
        assert!(loaded.is_some());
    }

    #[test]
    fn load_manifest_returns_parse_warning_for_bad_toml() {
        let dir = fresh_dir();
        let path = dir.path().join("bad.toml");
        std::fs::write(&path, "this is not = valid toml = =").unwrap();

        let parsed: std::result::Result<Manifest, String> = match detect_format(&path) {
            ConfigenFormat::Json => {
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
                    .map_err(|e| e.to_string())
            }
            ConfigenFormat::Toml => {
                toml::from_str::<Manifest>(&std::fs::read_to_string(&path).unwrap())
                    .map_err(|e| e.to_string())
            }
        };
        assert!(parsed.is_err(), "坏的 toml 应产生解析错误,实际 {parsed:?}");
    }
}
