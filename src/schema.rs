use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConfigType {
    Boolean,
    StringEnum,
    Number,
    Integer,
    String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigItem {
    pub key: String,
    pub label: String,
    pub r#type: ConfigType,
    pub default: serde_json::Value,
    #[serde(default)]
    pub options: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct WindowConfig {
    pub width: f32,
    pub height: f32,
}

/// 输出路径的可选附加配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputConfig {
    /// 默认输出文件路径（绝对路径或相对 CWD 的相对路径）
    pub path: PathBuf,
    /// 写入前是否创建父目录（默认 true）
    #[serde(default = "default_true")]
    pub create_parents: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConfigSchema {
    /// 应用标题（heading + 窗口标题）；缺省时使用 DEFAULT_TITLE
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub window: Option<WindowConfig>,
    #[serde(default)]
    pub output: Option<OutputConfig>,
    #[serde(default)]
    pub configs: Vec<ConfigItem>,
}

/// 默认应用标题
pub const DEFAULT_TITLE: &str = "Configen";

/// 默认窗口尺寸
pub const DEFAULT_WINDOW: WindowConfig = WindowConfig {
    width: 560.0,
    height: 460.0,
};

/// 内置默认 schema
pub fn default_schema() -> ConfigSchema {
    ConfigSchema {
        title: None,
        window: Some(DEFAULT_WINDOW),
        output: None,
        configs: vec![
            ConfigItem {
                key: "enable_logging".into(),
                label: "启用日志".into(),
                r#type: ConfigType::Boolean,
                default: serde_json::json!(true),
                options: None,
            },
            ConfigItem {
                key: "log_level".into(),
                label: "日志级别".into(),
                r#type: ConfigType::StringEnum,
                default: serde_json::json!("info"),
                options: Some(vec![
                    "debug".into(),
                    "info".into(),
                    "warn".into(),
                    "error".into(),
                ]),
            },
        ],
    }
}

/// 校验单个 ConfigItem；返回 None 表示应丢弃
pub fn validate_item(item: &ConfigItem) -> Option<()> {
    if item.key.is_empty() {
        return None;
    }
    if !matches_type(&item.default, item.r#type, item.options.as_deref()) {
        return None;
    }
    match item.r#type {
        ConfigType::StringEnum => match &item.options {
            Some(opts) if !opts.is_empty() => {
                let unique: std::collections::HashSet<&String> = opts.iter().collect();
                if unique.len() != opts.len() {
                    return None;
                }
                if !opts.iter().any(|o| Some(o.as_str()) == item.default.as_str()) {
                    return None;
                }
                Some(())
            }
            _ => None,
        },
        ConfigType::Boolean
        | ConfigType::Number
        | ConfigType::Integer
        | ConfigType::String => Some(()),
    }
}

/// 校验某个 value 是否与 item 的 type 兼容（type + options）。
/// 用于启动时从 output.json 加载已有 values：类型不匹配的 key 回退 default。
pub fn value_matches_item_type(value: &serde_json::Value, item: &ConfigItem) -> bool {
    if !matches_type(value, item.r#type, item.options.as_deref()) {
        return false;
    }
    if item.r#type == ConfigType::StringEnum {
        // matches_type 已检查类型，但还需检查 value ∈ options
        if let Some(s) = value.as_str() {
            if let Some(opts) = &item.options {
                return opts.iter().any(|o| o == s);
            }
        }
        return false;
    }
    true
}

fn matches_type(
    value: &serde_json::Value,
    ty: ConfigType,
    options: Option<&[String]>,
) -> bool {
    use serde_json::Value::*;
    match (ty, value) {
        (ConfigType::Boolean, Bool(_)) => true,
        (ConfigType::String, String(_)) => true,
        (ConfigType::StringEnum, String(s)) => options
            .map(|o| o.iter().any(|x| x == s))
            .unwrap_or(false),
        (ConfigType::Number, Number(n)) => n.as_f64().map(|f| f.is_finite()).unwrap_or(false),
        (ConfigType::Integer, Number(n)) => n
            .as_i64()
            .or_else(|| n.as_u64().and_then(|u| i64::try_from(u).ok()))
            .is_some(),
        _ => false,
    }
}

/// 校验 WindowConfig；返回有效值（无效时回退默认）
pub fn validate_window(w: Option<WindowConfig>) -> WindowConfig {
    const MIN: f32 = 320.0;
    const MAX: f32 = 8000.0;
    match w {
        Some(c)
            if c.width.is_finite()
                && c.height.is_finite()
                && c.width >= MIN
                && c.width <= MAX
                && c.height >= MIN
                && c.height <= MAX =>
        {
            c
        }
        _ => DEFAULT_WINDOW,
    }
}

/// 展开 `~` 和 `~/...` 为 home 目录。
/// 找不到 home 时回退原 path。`~user/...`（指定其他用户）不支持。
pub fn expand_tilde(path: &std::path::Path) -> std::path::PathBuf {
    use directories::UserDirs;
    let home = UserDirs::new().map(|u| u.home_dir().to_path_buf());
    let s = path.to_string_lossy();
    if s == "~" {
        return home.unwrap_or_else(|| path.to_path_buf());
    }
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(h) = home {
            return h.join(rest);
        }
    }
    path.to_path_buf()
}

/// 取 schema 标题，缺省回退 DEFAULT_TITLE
pub fn effective_title(schema: &ConfigSchema) -> &str {
    schema
        .title
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_TITLE)
}

/// 校验 OutputConfig；path 必须非空；同时展开 `~`。
pub fn validate_output(o: Option<OutputConfig>) -> Option<OutputConfig> {
    o.and_then(|cfg| {
        if cfg.path.as_os_str().is_empty() {
            None
        } else {
            Some(OutputConfig {
                path: expand_tilde(&cfg.path),
                create_parents: cfg.create_parents,
            })
        }
    })
}

/// 从原始 JSON 解析为 ConfigSchema，自动丢弃非法项。
/// 解析整体失败时返回 `default_schema()`。
pub fn parse_schema(raw: &str) -> ConfigSchema {
    let mut schema: ConfigSchema = match serde_json::from_str(raw) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[configen] schema 解析失败: {e}，使用内置默认");
            return default_schema();
        }
    };
    schema.window = Some(validate_window(schema.window));
    schema.output = validate_output(schema.output);
    schema.configs.retain(|item| {
        let ok = validate_item(item).is_some();
        if !ok {
            eprintln!("[configen] 丢弃非法配置项: key={:?}", item.key);
        }
        ok
    });
    schema
}

/// 校验 key 唯一性
pub fn deduplicate_keys(schema: &mut ConfigSchema) {
    use std::collections::HashSet;
    let mut seen: HashSet<String> = HashSet::new();
    schema.configs.retain(|item| seen.insert(item.key.clone()));
}
