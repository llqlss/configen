use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::schema::{ConfigSchema, OutputFormat};
use crate::state::AppState;

use super::toml_output::{render_output_toml, write_output_toml};
use crate::i18n::{Lang, t_fmt};

/// 写入 output 文件(不检查磁盘是否被外部改过).
pub fn write_output(
    path: &Path,
    schema: &ConfigSchema,
    state: &AppState,
    create_parents: bool,
    format: OutputFormat,
) -> Result<(), OutputWriteError> {
    write_output_checked(path, schema, state, create_parents, format, None)
}

/// 写入 output 文件;`expected` 非空时,写前与 rename 前各检查一次磁盘指纹.
///
/// 旧 [`write_output`] 保留 5 参数签名,40+ 个测试不用改;只有 session / 将来
/// 的 CLI `set` 走这条 checked 路径。
pub fn write_output_checked(
    path: &Path,
    schema: &ConfigSchema,
    state: &AppState,
    create_parents: bool,
    format: OutputFormat,
    expected: Option<&crate::io::OutputFingerprint>,
) -> Result<(), OutputWriteError> {
    write_output_checked_with(path, schema, state, create_parents, format, expected, false)
}

/// 同 [`write_output_checked`],但允许显式覆盖「存在却解析不了」的旧文件.
///
/// 只给用户显式保存用:启动读失败时自动保存已暂停,用户看到警告后点 Apply,
/// 才允许把这份无法解析的文件重建。自动保存永远不能传 `true`.
pub(crate) fn write_output_checked_with(
    path: &Path,
    schema: &ConfigSchema,
    state: &AppState,
    create_parents: bool,
    format: OutputFormat,
    expected: Option<&crate::io::OutputFingerprint>,
    allow_unparsable_existing: bool,
) -> Result<(), OutputWriteError> {
    // 启动时挡过的目录/FIFO/设备,可能在运行期间被换进来。写前再查一次:
    // 否则 JSON 的 read_to_string / rename 可能阻塞或覆盖非普通文件.
    if path.exists() && !path.is_file() {
        return Err(OutputWriteError::Io {
            path: path.to_path_buf(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "output 路径不是普通文件",
            ),
        });
    }
    if create_parents
        && let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| OutputWriteError::Io {
            path: parent.to_path_buf(),
            source: e,
        })?;
    }
    // 先做一次轻量冲突检查再备份:失败的写入不应把"没写成的旧文件"记进历史.
    if let Some(expected) = expected
        && let Some(actual) = crate::io::output_fingerprint(path)
        && actual != *expected
    {
        return Err(OutputWriteError::Conflict {
            path: path.to_path_buf(),
        });
    }
    match format {
        OutputFormat::Json => {
            write_output_json(path, schema, state, expected, allow_unparsable_existing)
        }
        OutputFormat::Toml => {
            write_output_toml(path, schema, state, expected, allow_unparsable_existing)
        }
    }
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
        OutputFormat::Toml => {
            render_output_toml(path, schema, state, false).map_err(|e| e.to_string())
        }
    }
}

/// JSON 输出 — 历史行为:从 state 全量重建 JSON object,缩进 2 空格.
/// 不读取已有文件;不保留注释(用户手写注释会被此次写盘覆盖).
fn write_output_json(
    path: &Path,
    schema: &ConfigSchema,
    state: &AppState,
    expected: Option<&crate::io::OutputFingerprint>,
    allow_unparsable_existing: bool,
) -> Result<(), OutputWriteError> {
    // 已有文件读不懂时默认拒绝覆盖:启动期读失败只会回退默认值(用户看不到内容),
    // 而 JSON 写盘是全量重建 —— 一编辑就会把读不懂的那份内容整个销毁.
    // 用户显式保存(启动错误已有 toast/状态栏警告)时才放行.
    if !allow_unparsable_existing && let Some(detail) = existing_json_problem(path) {
        return Err(OutputWriteError::Parse {
            path: path.to_path_buf(),
            detail,
        });
    }
    let body = render_output_json(schema, state).map_err(|detail| OutputWriteError::Parse {
        path: path.to_path_buf(),
        detail,
    })?;
    if let Some(cfg) = schema.output.as_ref()
        && cfg.history
    {
        crate::io::backup_output_checked(path, cfg.history_limit).map_err(|source| {
            OutputWriteError::HistoryBackup {
                path: path.to_path_buf(),
                source,
            }
        })?;
    }
    write_atomic(path, body.as_bytes(), expected)
}

/// 现有 JSON 文件是否"有内容但读不懂".空文件 / 只有空白 → `None`(可以照常写).
///
/// 顶层不是 object 也算读不懂:启动期 `read_output_json` 会拒绝它,写盘这边
/// 若放行,同样是一次静默覆盖.
fn existing_json_problem(path: &Path) -> Option<String> {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        // 不存在 = 新建文件,照常写.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        // 读不出来(权限 / 非 UTF-8)和"读不懂"同等对待:写盘是全量重建,
        // 放行就等于把看不见的那份内容整个销毁,界面还会报"保存成功".
        Err(e) => return Some(format!("现有文件无法读取:{e}")),
    };
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    if raw.trim().is_empty() {
        return None;
    }
    match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(serde_json::Value::Object(_)) => None,
        Ok(_) => Some("现有文件顶层不是 object".to_string()),
        Err(e) => Some(format!("现有文件无法解析:{e}")),
    }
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
    /// 写前检查发现磁盘指纹与预期不符:外部程序改过这个文件.
    Conflict {
        path: PathBuf,
    },
    /// history 已开启,但写前备份失败;写盘被取消,避免没有备份就覆盖当前文件.
    HistoryBackup {
        path: PathBuf,
        source: std::io::Error,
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
            OutputWriteError::Conflict { path } => Some(path),
            OutputWriteError::HistoryBackup { path, .. } => Some(path),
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
            OutputWriteError::Conflict { path } => t_fmt(
                lang,
                "io.output.changed_on_disk",
                &[("path", &path.display().to_string())],
            ),
            OutputWriteError::HistoryBackup { path, source } => t_fmt(
                lang,
                "io.output.history_backup_failed",
                &[
                    ("path", &path.display().to_string()),
                    ("err", &source.to_string()),
                ],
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
    // 带 UTF-8 BOM 的文件很常见(Windows 编辑器 / 脚本),而 serde_json 与 toml
    // 都不会跳过它 —— 不剥掉就会被当成语法错误,启动期回退默认值.
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    match format {
        OutputFormat::Json => read_output_json(raw, schema),
        OutputFormat::Toml => read_output_toml(raw, schema),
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
pub(crate) fn toml_value_to_json(v: &toml::Value) -> Option<serde_json::Value> {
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

/// 原子写盘:`<path>.<pid>.<seq>.tmp` + `fs::rename` 为目标.
/// 任何一步失败:tmp 文件 best-effort 清理 + 返 Err(失败信息以 *目标* path 报,
/// 因为用户关心的是 output 文件,不是中间产物).
///
/// 与 save_manifest 共用 [`super::write_atomic_with_tmp`] 的写盘序列;
/// output 这一侧只负责给出唯一临时名 + 把 io 错误包成 [`OutputWriteError`].
/// JSON 末尾的 `\n` 由调用方负责拼接进 body.
pub(super) fn write_atomic(
    path: &Path,
    body: &[u8],
    expected: Option<&crate::io::OutputFingerprint>,
) -> Result<(), OutputWriteError> {
    let tmp = super::unique_tmp_path(path);
    super::write_atomic_with_tmp(path, body, &tmp, expected).map_err(|source| {
        if source
            .get_ref()
            .is_some_and(|e| e.is::<crate::io::OutputChangedOnDisk>())
        {
            OutputWriteError::Conflict {
                path: path.to_path_buf(),
            }
        } else {
            OutputWriteError::Io {
                path: path.to_path_buf(),
                source,
            }
        }
    })
}
