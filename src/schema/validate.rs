//! Schema 校验与路径处理:
//! - [`validate_item`] / [`validate_window`] / [`validate_actions`] /
//!   `validate_string_enum` / [`validate_config_paths`] / [`validate_output`] —
//!   schema / item / action / output 各自的合法性校验.
//! - `matches_type` / [`value_matches_item_type`] — 类型匹配判定.
//! - [`ValidationError`] / [`SchemaPathError`] — 校验失败的 typed 错误.
//! - [`key_segments`] / [`insert_at_path`] / [`take_at_path`] /
//!   [`take_at_path_toml`] — dotted-path 操作.
//! - [`expand_tilde`] — `~/xxx` 路径展开.

use super::*;

use crate::i18n::{Lang, t, t_fmt};

/// 配置项自身非法 —— 这一项会被**丢弃**(其余配置照常工作),不是整份 schema 失败.
///
/// 文案只住在 `locales/*.toml`,`Display` 是它渲染成中文的那一份:写成 `#[error(...)]`
/// 的中文等于同一句话在代码和表里各存一份,改文案时必然漂移成"日志里说的"和"界面上
/// 说的"不是同一句.`Display` 固定中文是因为读它的是日志;界面走 [`Self::render`].
#[derive(Debug, Clone, PartialEq)]
pub enum ValidationError {
    EmptyKey,
    TypeMismatch {
        ty: ConfigType,
    },
    MissingOrEmptyOptions,
    DuplicateOptions,
    DefaultNotInOptions {
        default: String,
        options: Vec<String>,
    },
    OptionValuesKeyMismatch {
        options: Vec<String>,
        keys: Vec<String>,
    },
    OptionValuesDuplicateValue {
        value: String,
        first: String,
        second: String,
    },
    InvalidTextWidth {
        value: f32,
    },
    InvalidRange {
        min: f64,
        max: f64,
    },
    InvalidStep {
        step: f64,
    },
    /// 数值约束字段(`min` / `max` / `step`)写成 NaN / Infinity.
    ///
    /// JSON 表达不了这些值,但 TOML 可以(`min = nan`).放进运行时的话,
    /// egui 的 clamp 会算出非有限值,`serde_json` 再把它写成 `null` ——
    /// 用户一拖数字字段,配置里就多出一个 null.
    NonFiniteNumber {
        /// 出问题的字段名(`min` / `max` / `step`).
        field: &'static str,
    },
    /// `integer` 字段的 `min` / `max` 不是 i64 可精确表示的整数.
    ///
    /// clamp 走 f64 边界再 `as i64`:0.5 会截断成 0,1e19 会饱和成 `i64::MAX` ——
    /// clamp 后的默认值仍留在 `[min,max]` 外,而 lint / 日志报的「修正值」与
    /// 真正落盘的值不是同一个数.这种区间里没有任何整数可落,只能拒掉该项.
    NonIntegerBound {
        field: &'static str,
        value: f64,
    },
    InvalidPattern {
        detail: String,
    },
    InvalidColorDefault {
        value: String,
    },
    DuplicateSelection {
        value: String,
    },
    InvalidDateDefault {
        value: String,
    },
}

impl ValidationError {
    /// 按界面语言渲染这条诊断.
    pub fn render(&self, lang: Lang) -> String {
        match self {
            Self::EmptyKey => t(lang, "validate.err.empty_key").to_string(),
            Self::TypeMismatch { ty } => t_fmt(
                lang,
                "validate.err.type_mismatch",
                &[("ty", &format!("{ty:?}"))],
            ),
            Self::MissingOrEmptyOptions => t(lang, "validate.err.no_options").to_string(),
            Self::DuplicateOptions => t(lang, "validate.err.duplicate_options").to_string(),
            Self::DefaultNotInOptions { default, options } => t_fmt(
                lang,
                "validate.err.default_not_in_options",
                &[
                    ("default", &format!("{default:?}")),
                    ("options", &format!("{options:?}")),
                ],
            ),
            Self::OptionValuesKeyMismatch { options, keys } => t_fmt(
                lang,
                "validate.err.option_values_keys",
                &[
                    ("options", &format!("{options:?}")),
                    ("keys", &format!("{keys:?}")),
                ],
            ),
            Self::OptionValuesDuplicateValue {
                value,
                first,
                second,
            } => t_fmt(
                lang,
                "validate.err.option_values_duplicate_value",
                &[("value", value), ("first", first), ("second", second)],
            ),
            Self::InvalidTextWidth { value } => t_fmt(
                lang,
                "validate.err.text_width",
                &[("value", &value.to_string())],
            ),
            Self::InvalidRange { min, max } => t_fmt(
                lang,
                "validate.err.range",
                &[("min", &min.to_string()), ("max", &max.to_string())],
            ),
            Self::InvalidStep { step } => {
                t_fmt(lang, "validate.err.step", &[("step", &step.to_string())])
            }
            Self::NonFiniteNumber { field } => {
                t_fmt(lang, "validate.err.non_finite", &[("field", field)])
            }
            Self::NonIntegerBound { field, value } => t_fmt(
                lang,
                "validate.err.integer_bound",
                &[("field", field), ("value", &value.to_string())],
            ),
            Self::InvalidPattern { detail } => {
                t_fmt(lang, "validate.err.pattern", &[("detail", detail)])
            }
            Self::InvalidColorDefault { value } => {
                t_fmt(lang, "validate.err.color_default", &[("value", value)])
            }
            Self::DuplicateSelection { value } => t_fmt(
                lang,
                "validate.err.duplicate_selection",
                &[("value", &format!("{value:?}"))],
            ),
            Self::InvalidDateDefault { value } => {
                t_fmt(lang, "validate.err.date_default", &[("value", value)])
            }
        }
    }
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.render(Lang::Zh))
    }
}

impl std::error::Error for ValidationError {}

/// 配置路径结构冲突(整个 schema 加载失败,不是单项丢弃).
///
/// - `key` 含 `.` 时按层级分隔符解释:`server.host` → `{server:{host:...}}`.
/// - 完整路径重复、叶子/对象冲突、空路径段都视为非法 schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaPathError {
    DuplicatePath { path: String },
    LeafAndParentConflict { path: String, other: String },
    EmptySegment { raw: String },
}

impl SchemaPathError {
    /// 按界面语言渲染这条诊断.见 [`ValidationError::render`] 关于 `Display` 的说明.
    pub fn render(&self, lang: Lang) -> String {
        match self {
            Self::DuplicatePath { path } => {
                t_fmt(lang, "validate.path.duplicate", &[("path", path)])
            }
            Self::LeafAndParentConflict { path, other } => t_fmt(
                lang,
                "validate.path.leaf_conflict",
                &[("path", path), ("other", other)],
            ),
            Self::EmptySegment { raw } => {
                t_fmt(lang, "validate.path.empty_segment", &[("raw", raw)])
            }
        }
    }
}

impl std::fmt::Display for SchemaPathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.render(Lang::Zh))
    }
}

impl std::error::Error for SchemaPathError {}

/// 把配置 key 按 `.` 拆分成层级段.`host` → `["host"]`;`server.host` → `["server", "host"]`.
///
/// 空 key 直接返空 Vec,由调用方按 EmptyKey 处理.
pub fn key_segments(key: &str) -> Vec<&str> {
    if key.is_empty() {
        Vec::new()
    } else {
        key.split('.').collect()
    }
}

/// 把 value 沿路径段插入嵌套 JSON Map.非空段假设;空路径调用方应拦截.
///
/// 当中间节点不是 object(本应在 schema 校验阶段被拦截)时,会被覆盖为空 object,
/// 保证最终 JSON 结构与 schema 一致.
pub fn insert_at_path(
    root: &mut serde_json::Map<String, serde_json::Value>,
    segments: &[&str],
    value: serde_json::Value,
) {
    let (last, parents) = match segments.split_last() {
        Some(parts) => parts,
        None => return,
    };
    let mut cur = root;
    for p in parents {
        let entry = cur
            .entry((*p).to_string())
            .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
        if !entry.is_object() {
            *entry = serde_json::Value::Object(serde_json::Map::new());
        }
        // unwrap 安全:上面刚确保是 object
        cur = entry.as_object_mut().expect("just inserted as object");
    }
    cur.insert((*last).to_string(), value);
}

/// 在嵌套 JSON Map 中沿路径**移出**叶子节点.owned 版本,避免 clone.
/// 中途节点不是 object → 返回 None 且不修改 Map.
pub fn take_at_path(
    root: &mut serde_json::Map<String, serde_json::Value>,
    segments: &[&str],
) -> Option<serde_json::Value> {
    let last_idx = segments.len().checked_sub(1)?;
    let mut cur: &mut serde_json::Map<String, serde_json::Value> = root;
    for (i, seg) in segments.iter().enumerate() {
        if i == last_idx {
            return cur.remove(*seg);
        }
        let next = cur.get_mut(*seg)?;
        cur = next.as_object_mut()?;
    }
    None
}

/// 与 [`take_at_path`] 同形,但输入是 `toml::Value::Table`(owned).
/// read_output_toml 用它把 schema 声明的 leaf 从 TOML 顶层 table 中取出;
/// 中途节点不是 table 时返回 None,且不会修改原 table.
///
/// # Example
///
/// ```
/// use configen::schema::take_at_path_toml;
/// use toml::value::Table;
///
/// // 构造 [server] table 嵌套场景:`server.host` leaf.
/// let mut root: Table = [
///     ("server".to_string(), toml::Value::Table([
///         ("host".to_string(), toml::Value::String("127.0.0.1".to_string())),
///     ].into_iter().collect())),
/// ].into_iter().collect();
///
/// let segments = ["server".to_string(), "host".to_string()];
/// let leaf = take_at_path_toml(&mut root, &segments);
/// assert_eq!(leaf, Some(toml::Value::String("127.0.0.1".to_string())));
/// // leaf 已被移出:[server] 现在是空的.
/// assert!(root.get("server").and_then(|v| v.as_table()).map_or(true, |t| t.is_empty()));
/// ```
pub fn take_at_path_toml(
    root: &mut toml::value::Table,
    segments: &[String],
) -> Option<toml::Value> {
    let last_idx = segments.len().checked_sub(1)?;
    let mut cur: &mut toml::value::Table = root;
    for (i, seg) in segments.iter().enumerate() {
        if i == last_idx {
            return cur.remove(seg.as_str());
        }
        let next = cur.get_mut(seg.as_str())?;
        cur = next.as_table_mut()?;
    }
    None
}

/// 校验一组 ConfigItem 的路径结构.
///
/// 检测:
/// - 空路径段(`.host` / `server.` / `server..host`)
/// - 完整路径重复
/// - 叶子与对象冲突(互为严格前缀的两条 key)
///
/// 检测顺序:先按 schema 声明顺序逐项检查空段和完整重复,再做 O(n^2) 严格前缀扫描.
pub fn validate_config_paths(configs: &[ConfigItem]) -> Result<(), SchemaPathError> {
    use std::collections::HashSet;
    // 第一遍:空段 + 完整路径重复.owned 列表同时给第二遍严格前缀扫描复用.
    let mut seen_full: HashSet<String> = HashSet::with_capacity(configs.len());
    let mut owned: Vec<Vec<String>> = Vec::with_capacity(configs.len());
    for item in configs {
        let segments = key_segments(&item.key);
        if segments.iter().any(|s| s.is_empty()) {
            return Err(SchemaPathError::EmptySegment {
                raw: item.key.clone(),
            });
        }
        let segs: Vec<String> = segments.into_iter().map(String::from).collect();
        if !seen_full.insert(item.key.clone()) {
            return Err(SchemaPathError::DuplicatePath {
                path: item.key.clone(),
            });
        }
        owned.push(segs);
    }
    // 第二遍:严格前缀扫描.
    // 排序后,任意两条 strict prefix 必然相邻(更短的字典序在更长之前),
    // 一次线性 windows(2) 扫描即可.整体 O(n log n).
    let mut order: Vec<usize> = (0..owned.len()).collect();
    order.sort_by(|&i, &j| owned[i].cmp(&owned[j]));
    for w in order.windows(2) {
        let (i, j) = (w[0], w[1]);
        let (si, sj) = (owned[i].len(), owned[j].len());
        if si == sj {
            continue;
        }
        let (short_i, long_i) = if si < sj { (i, j) } else { (j, i) };
        if owned[long_i].starts_with(&owned[short_i]) {
            let (path, other) = if si < sj {
                (owned[i].join("."), owned[j].join("."))
            } else {
                (owned[j].join("."), owned[i].join("."))
            };
            return Err(SchemaPathError::LeafAndParentConflict { path, other });
        }
    }
    Ok(())
}

/// 校验单个 ConfigItem;返回 Err 表明应丢弃(err 携带具体原因).
pub fn validate_item(item: &ConfigItem) -> Result<(), ValidationError> {
    if item.key.is_empty() {
        return Err(ValidationError::EmptyKey);
    }
    match item.r#type {
        ConfigType::StringEnum => validate_string_enum(item),
        ConfigType::MultiEnum => validate_multi_enum(item),
        // color 单独报错:`TypeMismatch { ty: Color }` 的文案是
        // "期望的值类型不对",对着一串写错的 hex 等于没说.
        ConfigType::Color => {
            let ok = item
                .default
                .as_str()
                .is_some_and(|s| crate::schema::format::parse_color_rgba(s).is_some());
            if !ok {
                return Err(ValidationError::InvalidColorDefault {
                    value: item.default.to_string(),
                });
            }
            Ok(())
        }
        ConfigType::Date => {
            let ok = item
                .default
                .as_str()
                .is_some_and(|s| crate::schema::parse_date(s).is_some());
            if !ok {
                return Err(ValidationError::InvalidDateDefault {
                    value: item.default.to_string(),
                });
            }
            Ok(())
        }
        ConfigType::Boolean
        | ConfigType::Number
        | ConfigType::Integer
        | ConfigType::String
        | ConfigType::Path
        | ConfigType::StringList
        | ConfigType::KeyValue
        | ConfigType::Combo => {
            if !matches_type(&item.default, item.r#type, item.options.as_deref()) {
                return Err(ValidationError::TypeMismatch { ty: item.r#type });
            }
            Ok(())
        }
    }?;
    // text_width 校验:负数没意义(0.0 表示尽可能小,正数表示固定像素,
    // f32::INFINITY 表示占满可用空间,都合法).NaN 同样非法 —— 它既不 >= 0,
    // 又会让 egui 的宽度计算出非有限值.
    if let Some(w) = item.text_width
        && (w.is_nan() || w < 0.0)
    {
        return Err(ValidationError::InvalidTextWidth { value: w });
    }
    // min / max / step 校验:必须有限,min <= max,step > 0
    // (这些字段对其他类型无意义,但不阻断启动 —— 只在 number/integer 校验)
    if matches!(item.r#type, ConfigType::Number | ConfigType::Integer) {
        // 非有限值只有 TOML 写得出来(`min = nan` / `step = inf`),JSON 表达不了.
        // 放过去的话 DragValue 的 clamp 会得到 ±inf,`json!` 再把它变成 null ——
        // 用户拖一下滑块,数字字段就被写成 null 且界面上显示回 0.
        for (field, value) in [("min", item.min), ("max", item.max), ("step", item.step)] {
            if value.is_some_and(|v| !v.is_finite()) {
                return Err(ValidationError::NonFiniteNumber { field });
            }
        }
        // integer 的 clamp 用 f64 边界再 `as i64`(见 `parse::normalize_item`):
        // 边界不是可精确表示的整数时(0.5 截断、1e19 饱和),clamp 后的默认值
        // 仍会越界,而 lint / 日志报出的修正值也不是真正落盘的那个数.
        if item.r#type == ConfigType::Integer {
            for (field, value) in [("min", item.min), ("max", item.max)] {
                if let Some(v) = value
                    && (v.fract() != 0.0 || v < i64::MIN as f64 || v >= i64::MAX as f64)
                {
                    return Err(ValidationError::NonIntegerBound { field, value: v });
                }
            }
        }
        if let (Some(lo), Some(hi)) = (item.min, item.max)
            && lo > hi
        {
            return Err(ValidationError::InvalidRange { min: lo, max: hi });
        }
        if let Some(step) = item.step
            && step <= 0.0
        {
            return Err(ValidationError::InvalidStep { step });
        }
    }
    // pattern 校验:真正编译一次,非法正则直接拒绝该 item.
    //
    // 与 min/max/step 同级,走「单项非法 → 丢弃该配置项 + info 日志」的既有契约,
    // 不阻断整份 schema.
    //
    // 编译结果缓存在 `schema::pattern` 的进程级 memo 上,同一 pattern 只编一次.
    // 注意编译的是**原始**字符串而非 trim 过的 —— 正则里的空格是有意义的.
    if let Some(p) = item.pattern.as_deref() {
        if p.trim().is_empty() {
            return Err(ValidationError::InvalidPattern {
                detail: "pattern 不能为空字符串".to_string(),
            });
        }
        if let Err(detail) = crate::schema::compile_pattern(p) {
            return Err(ValidationError::InvalidPattern { detail });
        }
    }
    Ok(())
}

/// 校验 string_enum 类型项:必填 options,非空,不重复,default ∈ options.
/// 若声明了 option_values,还要求其 keys 与 options 严格相等(消除 drift).
fn validate_string_enum(item: &ConfigItem) -> Result<(), ValidationError> {
    let opts = non_empty_unique_options(item)?;
    if !item.default.is_string() {
        return Err(ValidationError::TypeMismatch { ty: item.r#type });
    }
    // option_values 若声明,keys 必须与 options 严格相等.
    // 用 set 相等(而非各自 ⊃/⊂)同时拦截"额外 key"与"缺失 key"两类 drift.
    if let Some(map) = &item.option_values {
        let key_set: std::collections::HashSet<&str> = map.keys().map(String::as_str).collect();
        let unique: std::collections::HashSet<&str> = opts.iter().map(String::as_str).collect();
        if key_set != unique {
            return Err(ValidationError::OptionValuesKeyMismatch {
                options: opts.to_vec(),
                keys: map.keys().cloned().collect(),
            });
        }
        // 两个 label 映射到同一个落盘值时,`resolve_label_for_value` 反查只能取第一个,
        // 界面会把用户选中的另一个 label 悄悄换掉.
        let mut seen: std::collections::HashMap<String, &str> = std::collections::HashMap::new();
        for (label, value) in map {
            if let Some(first) = seen.insert(value.to_string(), label.as_str()) {
                return Err(ValidationError::OptionValuesDuplicateValue {
                    value: value.to_string(),
                    first: first.to_string(),
                    second: label.clone(),
                });
            }
        }
    }
    if !opts
        .iter()
        .any(|o| Some(o.as_str()) == item.default.as_str())
    {
        return Err(ValidationError::DefaultNotInOptions {
            default: item.default.as_str().unwrap_or("").to_string(),
            options: opts.to_vec(),
        });
    }
    Ok(())
}

/// 多选枚举:`default` 是字符串数组,每个元素都得在 `options` 里且互不重复.
///
/// 不支持 `option_values` —— 那需要把每个选中项映射成任意 scalar,而落盘值是
/// 数组,读回时还得反查,收益不抵复杂度.写在 multi_enum 上会被 `validate` 报出来.
fn validate_multi_enum(item: &ConfigItem) -> Result<(), ValidationError> {
    let opts = non_empty_unique_options(item)?;
    let Some(values) = item.default.as_array() else {
        return Err(ValidationError::TypeMismatch { ty: item.r#type });
    };
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for v in values {
        let Some(s) = v.as_str() else {
            return Err(ValidationError::TypeMismatch { ty: item.r#type });
        };
        if !opts.iter().any(|o| o == s) {
            return Err(ValidationError::DefaultNotInOptions {
                default: s.to_string(),
                options: opts.to_vec(),
            });
        }
        if !seen.insert(s) {
            return Err(ValidationError::DuplicateSelection {
                value: s.to_string(),
            });
        }
    }
    Ok(())
}

/// `options` 必须非空且无重复;返回它供调用方继续比对.
/// `string_enum` / `multi_enum` 共用 —— 两者对候选表的要求完全一样.
fn non_empty_unique_options(item: &ConfigItem) -> Result<&[String], ValidationError> {
    let opts = item
        .options
        .as_deref()
        .filter(|o| !o.is_empty())
        .ok_or(ValidationError::MissingOrEmptyOptions)?;
    // HashSet<&str> 而非 &String:借用字符串内容,无需把 String 包装成 &String.
    let unique: std::collections::HashSet<&str> = opts.iter().map(String::as_str).collect();
    if unique.len() != opts.len() {
        return Err(ValidationError::DuplicateOptions);
    }
    Ok(opts)
}

/// 校验某个 value 是否与 item 的 type 兼容(type + options).
/// 用于启动时从 output.json 加载已有 values:类型不匹配的 key 回退 default.
///
/// string_enum 优先级:
/// 1. 有 option_values → value 类型不限(任意 JSON scalar),只要在 mapped values 集合中
/// 2. 无 option_values → value 必须是字符串且 ∈ options labels(旧行为)
/// 3. 非 string_enum → 用通用类型校验
pub fn value_matches_item_type(value: &serde_json::Value, item: &ConfigItem) -> bool {
    if item.r#type == ConfigType::StringEnum {
        if let Some(map) = &item.option_values {
            // 有映射:不经 matches_type(它只接受 String),直接对 mapped values 做包含检查
            return map.values().any(|v| v == value);
        }
        // 无映射:必须既是字符串又是 options 之一
        return value.as_str().is_some_and(|s| {
            item.options
                .as_deref()
                .is_some_and(|opts| opts.iter().any(|o| o == s))
        });
    }
    matches_type(value, item.r#type, item.options.as_deref())
}

/// 运行时值是否满足 item 的完整约束:类型/options、数值 min/max、字符串 pattern.
///
/// `value_matches_item_type` 只回答问题“类型对不对”;profile/recipe 绕过 UI 直接写
/// state,所以这里把 UI 拖拽时会做的范围/格式检查也补上。空字符串仍按 UI 语义不报
/// pattern 错误(见 `pattern_match_error`),由各字段自己的必填语义决定。
pub fn value_satisfies_item(value: &serde_json::Value, item: &ConfigItem) -> bool {
    if !value_matches_item_type(value, item) {
        return false;
    }
    if let Some(n) = value.as_f64()
        && (item.min.is_some_and(|min| n < min) || item.max.is_some_and(|max| n > max))
    {
        return false;
    }
    if let Some(pattern) = item.pattern.as_deref()
        && let Some(text) = value.as_str()
        && crate::schema::pattern_match_error(pattern, text, Lang::Zh).is_some()
    {
        return false;
    }
    true
}

fn matches_type(value: &serde_json::Value, ty: ConfigType, options: Option<&[String]>) -> bool {
    use serde_json::Value::*;
    match (ty, value) {
        (ConfigType::Boolean, Bool(_)) => true,
        (ConfigType::String, String(_)) => true,
        (ConfigType::StringEnum, String(s)) => {
            options.map(|o| o.iter().any(|x| x == s)).unwrap_or(false)
        }
        (ConfigType::Number, Number(n)) => n.as_f64().map(|f| f.is_finite()).unwrap_or(false),
        (ConfigType::Integer, Number(n)) => n
            .as_i64()
            .or_else(|| n.as_u64().and_then(|u| i64::try_from(u).ok()))
            .is_some(),
        // color 的 default 是颜色字符串,必须真能解析出颜色 ——
        // 否则控件会静默显示成兜底色,用户以为 schema 生效了.
        (ConfigType::Color, String(s)) => crate::schema::format::parse_color_rgba(s).is_some(),
        // path 对内容不做约束:任何字符串(含空串 / `~` 开头 / 相对路径)都是合法路径.
        // 是否存在由 action 的 `file_exists` 条件去管,不是 schema 的职责.
        (ConfigType::Path, String(_)) => true,
        // multi_enum 的值是字符串数组,且每个元素都得是候选之一.
        // 用于启动时从 output 文件读回存量值:不在候选里的元素会让整项回退 default.
        (ConfigType::MultiEnum, Array(items)) => items.iter().all(|v| {
            v.as_str()
                .is_some_and(|s| options.is_some_and(|o| o.iter().any(|x| x == s)))
        }),
        // string_list 只要求元素都是字符串 —— 内容不受约束,空串也放行
        // (用户新建一行还没来得及输入时就是空串).
        (ConfigType::StringList, Array(items)) => items.iter().all(|v| v.is_string()),
        // key_value 要求键与值都是字符串 —— 空串放行的理由同 string_list.
        (ConfigType::KeyValue, Object(map)) => map.values().all(|v| v.is_string()),
        // combo 的值是自由字符串,不校验是否在 options 里 —— 那正是它与
        // string_enum 的区别.存量值只要是个字符串就接受.
        (ConfigType::Combo, String(_)) => true,
        // date 的值必须是能解析出来的 `YYYY-MM-DD` —— 不只是「一个字符串」.
        // 这条决定从 output 文件读回存量值时,垃圾日期会让整项回退 default,
        // 而不是把一个 DatePickerButton 渲染不出来的值塞进 state.
        (ConfigType::Date, String(s)) => crate::schema::parse_date(s).is_some(),
        _ => false,
    }
}

/// 校验 WindowConfig;返回有效值(无效时回退默认)
///
/// 校验规则(均沿用项目既有契约 — 无效字段静默回退,不阻断启动):
/// - `width` / `height` ∈ `[320, 8000]` 且有限.不在范围或缺省 → 整段回退 [`DEFAULT_WINDOW`].
/// - `min_width` ∈ `[200, width]` 且有限;否则回退 [`DEFAULT_WINDOW_MIN_WIDTH`].
/// - `min_height` ∈ `[150, height]` 且有限;否则回退 [`DEFAULT_WINDOW_MIN_HEIGHT`].
/// - `resizable` / `always_on_top` 是 bool,缺省保持默认.
/// - `position`:字符串不识别 → 静默回退 `Some(Center)`.
/// - `position` 与 `x` / `y` 同时给出 → 按需求以 `position` 为准,`x` / `y` 改写为 `None`.
/// - `x` / `y` 负数或非有限 → 视为非法,改写为 `None`.
pub fn validate_window(w: Option<WindowConfig>) -> WindowConfig {
    const MIN_DIM: f32 = 320.0;
    const MAX_DIM: f32 = 8000.0;
    const MIN_MIN_WIDTH: f32 = DEFAULT_WINDOW_MIN_WIDTH;
    const MIN_MIN_HEIGHT: f32 = DEFAULT_WINDOW_MIN_HEIGHT;
    let Some(c) = w else {
        return DEFAULT_WINDOW;
    };
    if !c.width.is_finite()
        || !c.height.is_finite()
        || c.width < MIN_DIM
        || c.width > MAX_DIM
        || c.height < MIN_DIM
        || c.height > MAX_DIM
    {
        return DEFAULT_WINDOW;
    }
    // min_width 校验:[MIN_MIN_WIDTH, width]
    let min_width =
        if c.min_width.is_finite() && c.min_width >= MIN_MIN_WIDTH && c.min_width <= c.width {
            c.min_width
        } else {
            MIN_MIN_WIDTH
        };
    // min_height 校验:[MIN_MIN_HEIGHT, height]
    let min_height =
        if c.min_height.is_finite() && c.min_height >= MIN_MIN_HEIGHT && c.min_height <= c.height {
            c.min_height
        } else {
            MIN_MIN_HEIGHT
        };
    // position 优先级高于 x/y. 同时给出 → 忽略 x/y.
    // c.position == None + x/y **都给全** → 坐标模式(保留 x/y).
    // c.position == None + 只给了半边 / 都没给 → 默认 Center.
    // c.position == None 但字符串非法(serde 已归一为 None)→ 同上,默认 Center.
    //
    // 「半边」也算没给:坐标模式要求成对,`x` 单给无法推出 y.原先的判定是
    // `x.is_some() || y.is_some()`,会产出 `position: None, x: Some(_), y: None`
    // 这种**没有任何消费者能用**的中间态 —— `main.rs` 要求 `(Some, Some)` 才发
    // `with_position`,preset 路径又要求 `position` 是 `Some`,两边都不接,
    // 窗口位置于是完全听凭系统,而 README 写着的缺省是 center.
    let x = sanitize_xy(c.x);
    let y = sanitize_xy(c.y);
    let (position, x, y) = if let Some(p) = c.position {
        (Some(p), None, None)
    } else if x.is_some() && y.is_some() {
        (None, x, y)
    } else {
        (Some(WindowPositionPreset::Center), None, None)
    };
    WindowConfig {
        width: c.width,
        height: c.height,
        min_width,
        min_height,
        resizable: c.resizable,
        always_on_top: c.always_on_top,
        position,
        x,
        y,
    }
}

/// 把 `Option<f32>` 坐标过滤为合法值:负数或非有限 → None.
fn sanitize_xy(v: Option<f32>) -> Option<f32> {
    match v {
        Some(f) if f.is_finite() && f >= 0.0 => Some(f),
        _ => None,
    }
}

/// 按 preset + 窗口尺寸 + monitor 尺寸推导窗口左上角的屏幕坐标.
pub fn position_from_preset(
    preset: WindowPositionPreset,
    win_w: f32,
    win_h: f32,
    monitor_size: egui::Vec2,
) -> egui::Pos2 {
    let (mx, my) = (monitor_size.x, monitor_size.y);
    // 用 saturating_sub 保证结果非负(罕见:窗口比 monitor 还大).
    let x = match preset {
        WindowPositionPreset::TopLeft
        | WindowPositionPreset::Left
        | WindowPositionPreset::BottomLeft => 0.0,
        WindowPositionPreset::TopRight
        | WindowPositionPreset::Right
        | WindowPositionPreset::BottomRight => (mx - win_w).max(0.0),
        WindowPositionPreset::Top | WindowPositionPreset::Center | WindowPositionPreset::Bottom => {
            ((mx - win_w) * 0.5).max(0.0)
        }
    };
    let y = match preset {
        WindowPositionPreset::TopLeft
        | WindowPositionPreset::Top
        | WindowPositionPreset::TopRight => 0.0,
        WindowPositionPreset::Left | WindowPositionPreset::Center | WindowPositionPreset::Right => {
            ((my - win_h) * 0.5).max(0.0)
        }
        WindowPositionPreset::BottomLeft
        | WindowPositionPreset::Bottom
        | WindowPositionPreset::BottomRight => (my - win_h).max(0.0),
    };
    egui::pos2(x, y)
}

/// 展开 `~` 和 `~/...` 为 home 目录.
/// 找不到 home 时回退原 path.`~user/...`(指定其他用户)不支持.
pub fn expand_tilde(path: &std::path::Path) -> std::path::PathBuf {
    let home = dirs::home_dir();
    let s = path.to_string_lossy();
    if s == "~" {
        return home.unwrap_or_else(|| path.to_path_buf());
    }
    if let Some(rest) = s.strip_prefix("~/")
        && let Some(h) = home
    {
        return h.join(rest);
    }
    path.to_path_buf()
}
