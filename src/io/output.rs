use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::info;
use crate::schema::{ConfigSchema, OutputConfig, OutputFormat};
use crate::state::AppState;

use super::toml_output::{render_output_toml, write_output_toml};
use crate::i18n::{Lang, t_fmt};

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

/// 把当前 state 渲染成 output JSON 文本(不写盘).
///
/// 与写盘拆开是为了让「复制当前配置到剪贴板」复用同一段渲染 —— 否则贴出来的
/// 结构与文件里那份会各写一套,迟早对不上.
///
/// 错误用 `String` 而非 [`OutputWriteError`]:后者要求带文件路径,而渲染阶段还没有
/// 路径,调用方拿到 detail 后自己补.
pub fn render_output_json(schema: &ConfigSchema, state: &AppState) -> Result<String, String> {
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
    let mut body = serde_json::to_string_pretty(&serde_json::Value::Object(obj))
        .map_err(|e| format!("{e}"))?;
    // JSON 末尾追加换行,与历史行为一致(原 write_output_json 含一个 `\n` 附加).
    body.push('\n');
    Ok(body)
}

/// 把当前 state 渲染成 output 文本(不写盘),格式由 `format` 决定.
///
/// 两条路各自复用**写盘那条路**用的渲染函数,所以预览 / 复制出来的东西与真正落盘的
/// 内容逐字节相同 —— 一个会说谎的预览比没有预览更糟:用户会照着它去核对字段名。
///
/// `path` 只用于 TOML 那条路(它是 read-modify-write,得知道去读哪个文件);
/// 纯展示时传 `None` 即可,那时按"目标文件还不存在"渲染。
pub fn render_output(
    path: Option<&Path>,
    schema: &ConfigSchema,
    state: &AppState,
    format: OutputFormat,
) -> Result<String, String> {
    match format {
        OutputFormat::Json => render_output_json(schema, state),
        // `path = None` 的语义是"目标文件还不存在":TOML 那条路会读到空文档,
        // 渲染出没有用户注释 / 自定义表的版本 —— 正是新建文件时会写下的内容。
        OutputFormat::Toml => render_output_toml(path, schema, state).map_err(|e| e.to_string()),
    }
}

/// JSON 输出 — 历史行为:从 state 全量重建 JSON object,缩进 2 空格.
/// 不读取已有文件;不保留注释(用户手写注释会被此次写盘覆盖).
fn write_output_json(
    path: &Path,
    schema: &ConfigSchema,
    state: &AppState,
) -> Result<(), OutputWriteError> {
    let body = render_output_json(schema, state).map_err(|detail| OutputWriteError::Parse {
        path: path.to_path_buf(),
        detail,
    })?;
    write_atomic(path, body.as_bytes())
}

/// output 文件写盘错误.Phase 2 引入 TOML 写盘后统一返回.
/// UI 层在状态栏按 [`crate::schema::ManifestError`] 同样的模式 toast 一次.
///
/// `Display` 由 [`Self::short`] 实现,中文那一份 —— 读它的是日志;界面走
/// [`Self::short`] 自己带语言的那个版本.这样文案只住在 `locales/*.toml` 一处.
#[derive(Debug)]
pub enum OutputWriteError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Parse {
        path: PathBuf,
        detail: String,
    },
    UnsupportedType {
        key: String,
        reason: TomlUnsupported,
    },
}

/// TOML 表达不了某个 JSON 值 —— 逐种情形写成枚举,渲染时才定稿成一句话.
///
/// 存结构而不是成品文本:`write_output` 的两条消费者(界面 toast、日志)要两种语言,
/// 而这个枚举是在**递归下降途中**造出来的,那里没有、也不该有"界面语言"这个东西.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TomlUnsupported {
    Null,
    HeterogeneousArray,
    UnrepresentableNumber,
    NestedTableInArray,
    NestedObjectInInlineTable,
    NonScalarArrayElement,
}

impl TomlUnsupported {
    pub fn render(&self, lang: Lang) -> String {
        crate::i18n::t(
            lang,
            match self {
                Self::Null => "io.toml.null",
                Self::HeterogeneousArray => "io.toml.heterogeneous_array",
                Self::UnrepresentableNumber => "io.toml.unrepresentable_number",
                Self::NestedTableInArray => "io.toml.nested_table_in_array",
                Self::NestedObjectInInlineTable => "io.toml.nested_object_in_inline_table",
                Self::NonScalarArrayElement => "io.toml.non_scalar_array_element",
            },
        )
        .to_string()
    }
}

impl std::fmt::Display for TomlUnsupported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.render(Lang::Zh))
    }
}

impl std::fmt::Display for OutputWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.short(Lang::Zh))
    }
}

impl std::error::Error for OutputWriteError {}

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
    pub fn short(&self, lang: Lang) -> String {
        match self {
            OutputWriteError::Io { path, source } => t_fmt(
                lang,
                "io.output.io_failed",
                &[
                    ("path", &path.display().to_string()),
                    ("err", &source.to_string()),
                ],
            ),
            OutputWriteError::Parse { path, detail } => t_fmt(
                lang,
                "io.output.parse_failed",
                &[("path", &path.display().to_string()), ("detail", detail)],
            ),
            OutputWriteError::UnsupportedType { key, reason } => t_fmt(
                lang,
                "io.output.toml_unsupported",
                &[("key", key), ("reason", &reason.render(lang))],
            ),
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
    let items = schema.all_items();
    let mut out = std::collections::HashMap::with_capacity(items.len());
    for item in items {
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
    let toml_value: toml::Value = toml::from_str(raw).context("解析 output TOML 失败")?;
    let mut table = match toml_value {
        toml::Value::Table(t) => t,
        _ => return Err(anyhow::anyhow!("output 顶层必须是 table")),
    };
    let items = schema.all_items();
    let mut out = std::collections::HashMap::with_capacity(items.len());
    for item in items {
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

// =============================================================================
// 原子写盘 helper(原 io/atomic.rs 内容,合并到此文件以减少 module 数).
// =============================================================================

/// 原子写盘:`<path>.tmp` + `fs::rename` 为目标.
/// 任何一步失败:tmp 文件 best-effort 清理 + 返 Err(失败信息以 *目标* path 报,
/// 因为用户关心的是 output 文件,不是中间产物).
///
/// 与 save_manifest 的实现对齐,跨同 fs 时 POSIX 保证原子性;
/// JSON 末尾的 `\n` 由调用方负责拼接进 body.
///
/// **fsync 兜底**:写 tmp → fsync(tmp) → rename → fsync(parent).
/// 应对"用户按 Apply 后立刻断电"导致的 metadata 与内容错位 — POSIX `rename(2)`
/// 只保证文件名切换原子,不保证数据已落盘.失败仅记日志,不阻塞写盘路径.
pub(super) fn write_atomic(path: &Path, body: &[u8]) -> Result<(), OutputWriteError> {
    let tmp = unique_tmp_path(path);
    let io_err = |source: std::io::Error| OutputWriteError::Io {
        path: path.to_path_buf(),
        source,
    };
    let result: Result<(), OutputWriteError> = (|| {
        fs::write(&tmp, body).map_err(io_err)?;
        fsync_quietly(&tmp);
        fs::rename(&tmp, path).map_err(io_err)?;
        // rename 后 fsync 父目录,确保新文件名 entry 也持久化.
        // (空 path 在 read_output 等价路径里是 None.parent,这里跳过.)
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fsync_quietly(parent);
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// 每次写盘用**唯一**的临时文件名.
///
/// 固定用 `<path>.tmp` 会在并发写时互相踩:auto-save 的后台写盘与
/// `SchemaSession::do_write` 的前台写盘可能同时进行,先完成的一方已经把 tmp
/// rename 走了,另一方 `fs::rename` 直接拿到 ENOENT —— 用户看到一条莫名其妙的
/// "写入失败",而磁盘上的配置其实是好的。带上 pid 与进程内自增序号即可隔离。
fn unique_tmp_path(path: &Path) -> PathBuf {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut os = path.as_os_str().to_owned();
    os.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    PathBuf::from(os)
}

/// 对 path 指向的文件 / 目录做 `sync_all`,失败仅记 info 日志.
/// 用于写盘 fsync 兜底:写盘已经成功,fsync 失败不应再返 Err 给 UI,
/// 但要写日志便于排查磁盘/容器故障.
fn fsync_quietly(path: &Path) {
    if let Ok(file) = std::fs::File::open(path)
        && let Err(e) = file.sync_all()
    {
        info!("fsync({}) 失败: {e}", path.display());
    }
}
