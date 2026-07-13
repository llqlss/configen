use crate::info;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConfigType {
    #[default]
    Boolean,
    StringEnum,
    Number,
    Integer,
    String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConfigItem {
    pub key: String,
    pub label: String,
    pub r#type: ConfigType,
    pub default: serde_json::Value,
    #[serde(default)]
    pub options: Option<Vec<String>>,
    /// string 类型专用:是否多行 + 多行时的默认显示行数(合并 `multiline: true`).
    ///
    /// - `None` 或 `Some(0)` → 单行(`TextEdit::singleline`)
    /// - `Some(N)`,N > 0 → 多行,`TextEdit::multiline` 默认显示 N 行(可随用户输入扩展)
    /// - 0 在 egui 内部 `.at_least(1)` 兜底 → 至少 1 行
    /// - serde 不允许 u32 负数;负数会让整条 item 解析失败被丢弃
    #[serde(default)]
    pub multiline_rows: Option<u32>,
    /// label 字号(pt 数字).缺省 None → 主题默认.
    #[serde(default)]
    pub size: Option<f32>,
    /// label 文字色:hex "#RRGGBB" / named color.缺省 None → 主题默认.
    #[serde(default)]
    pub color: Option<String>,
    /// string 类型专用:TextEdit 的 desired_width(像素).
    /// 缺省 None → 用 f32::INFINITY(占满行内剩余空间,响应式跟随窗口宽度).
    /// 设 0.0 → 尽可能小(让 TextEdit 紧贴文字).
    /// 设正数 → 固定宽度(被 available_width 截断).
    #[serde(default)]
    pub text_width: Option<f32>,
}

impl ConfigItem {
    /// 创建一个新 ConfigItem(options=None, multiline_rows=None, size=None, color=None,
    /// text_width=None)
    /// 默认单行;设 `multiline_rows=Some(N>0)` 切到多行.
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        r#type: ConfigType,
        default: serde_json::Value,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            r#type,
            default,
            options: None,
            size: None,
            color: None,
            text_width: None,
            multiline_rows: None,
        }
    }

    /// 设置 label 字号(链式,单位 pt)
    pub fn with_size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    /// 设置 label 文字色(链式):hex "#RRGGBB" 或 named color
    pub fn with_color(mut self, color: impl Into<String>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// 设置 string_enum 的 options(链式)
    pub fn with_options(mut self, options: Vec<String>) -> Self {
        self.options = Some(options);
        self
    }

    /// 设置 string 类型的 TextEdit desired_width(链式,单位像素)
    pub fn with_text_width(mut self, width: f32) -> Self {
        self.text_width = Some(width);
        self
    }

    /// 设置多行 TextEdit 的行数(链式).
    /// - rows == 0:单行(等同于 None)
    /// - rows > 0:多行,默认显示 rows 行
    pub fn with_multiline_rows(mut self, rows: u32) -> Self {
        self.multiline_rows = Some(rows);
        self
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct WindowConfig {
    pub width: f32,
    pub height: f32,
}

/// 单条 shell 命令
///
/// - **普通模式(`shell: false`,默认)**:`command` 是可执行文件路径
///   (绝对路径 / 相对 CWD / `$PATH` 中的命令都行),`args` 是按顺序传入的参数列表
///   (支持任意 Unicode,含空格等特殊字符不需要额外转义).
/// - **shell 模式(`shell: true`)**:把整个 `command` 字符串交给 shell 解释
///   (Unix: `/bin/sh -c`;Windows: `cmd /C`).此时 `args` 字段被忽略.
///   shell 模式能用 `>` 重定向,`|` 管道,`&&` 串联,`~` 展开,glob 等 shell 功能,
///   这些在普通模式下做不到(因为 `std::process::Command` 不解析 shell 语法).
///
/// 两种模式下,args / command 里的 `${output_path}` 都会被替换为当前 output 文件的绝对路径.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellCommand {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// 设为 `true` 时:把 `command` 整串交给 shell 执行(Unix → `sh -c`,Windows → `cmd /C`).
    /// 此时 `args` 字段被忽略.
    #[serde(default)]
    pub shell: bool,
}

/// 保存成功后执行的 shell 命令集合
///
/// - `enabled`       :总开关;缺省 false(不启用).schema 里整段缺省也等同于禁用
/// - `commands`      :顺序执行的命令列表;任一失败后行为由 `stop_on_error` 决定
/// - `timeout_ms`    :单条命令的最大执行时间;None / 0 → DEFAULT_POST_SAVE_TIMEOUT_MS
///   范围 [1, MAX_POST_SAVE_TIMEOUT_MS];超出 → 静默回退默认
/// - `stop_on_error` :true 时遇到失败立刻停止后续命令;false(默认)继续跑
///
/// 注意:post_save 命令的执行结果独立于 save 本身----即使全部失败也不会回滚
/// 已写入的 output 文件;UI 用 toast 提示哪条命令失败.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostSaveConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub commands: Vec<ShellCommand>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub stop_on_error: bool,
}

/// 默认 post_save 单条命令超时(毫秒)
pub const DEFAULT_POST_SAVE_TIMEOUT_MS: u64 = 30_000;
/// post_save 单条命令超时上限(10 分钟).超过视为非法 → 静默回退默认.
pub const MAX_POST_SAVE_TIMEOUT_MS: u64 = 600_000;

/// 保存模式:自动 / 手动
///
/// - `Auto`  (默认):控件变化 → 按 `auto_save_interval_ms` 节流自动写盘
/// - `Manual`           :控件变化只在状态栏显示"未应用";需要点 Apply 按钮才写盘
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SaveMode {
    #[default]
    Auto,
    Manual,
}

/// 输出路径 + 保存行为
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputConfig {
    /// 默认输出文件路径(绝对路径或相对 CWD 的相对路径)
    pub path: PathBuf,
    /// 写入前是否创建父目录(默认 true)
    #[serde(default = "default_true")]
    pub create_parents: bool,
    /// 保存模式:auto / manual.缺省 → auto(实时保存).
    #[serde(default)]
    pub save_mode: SaveMode,
    /// 自动保存模式下两次写盘的最小间隔(毫秒).
    /// None / 0 → 使用内置默认 150ms.
    /// 范围 [1, 60000];超出范围 → 静默回退 150ms(不报错).
    #[serde(default)]
    pub auto_save_interval_ms: Option<u64>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConfigSchema {
    /// 应用标题(heading + 窗口标题);缺省时使用 DEFAULT_TITLE
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub window: Option<WindowConfig>,
    #[serde(default)]
    pub output: Option<OutputConfig>,
    /// UI 主题:"light" 或 "dark".缺省 "light".
    /// 主题由 schema 决定,UI 不再提供切换入口.
    #[serde(default)]
    pub theme: Option<String>,
    /// File 菜单是否显示 "Open" 按钮(切换 output 路径).None = 显示.
    #[serde(default)]
    pub show_open_button: Option<bool>,
    /// 保存成功后执行的 shell 命令集合.None / 未启用 → 不执行任何命令.
    /// 见 [`PostSaveConfig`].
    #[serde(default)]
    pub post_save: Option<PostSaveConfig>,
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

/// 内置默认 schema:与仓库根 `schema.example.json` 完全对齐.
///
/// 设计目的:让"模版"和"内置回退"等价.
///   - 用户首次体验:`cp schema.example.json schema.json && cargo run` → 与内置默认行为一致
///   - 用户删了 schema.json:自动回退到这份内容,UI 立刻能展示 5 种类型
///
/// 同步维护规则(见 docs/superpowers/specs/2026-07-04-configen-design.md §5.2):
///   - 增加了新 `type` / 新顶层字段 → 同步更新本函数和 `schema.example.json`
///   - 改了 `schema.example.json` 的 label / key / default → 同步更新本函数
pub fn default_schema() -> ConfigSchema {
    let mut schema = ConfigSchema {
        title: Some("标题名称".to_string()),
        window: Some(WindowConfig {
            width: 600.0,
            height: 500.0,
        }),
        output: Some(OutputConfig {
            path: PathBuf::from("~/default_config.json"),
            create_parents: true,
            save_mode: SaveMode::Auto,
            auto_save_interval_ms: Some(150),
        }),
        theme: Some("light".to_string()),
        show_open_button: Some(true),
        configs: vec![
            ConfigItem::new(
                "enable_logging",
                "启用日志",
                ConfigType::Boolean,
                serde_json::json!(true),
            ),
            ConfigItem::new(
                "log_level",
                "日志级别",
                ConfigType::StringEnum,
                serde_json::json!("info"),
            )
            .with_options(vec![
                "debug".into(),
                "info".into(),
                "warn".into(),
                "error".into(),
            ]),
            ConfigItem::new(
                "max_connections",
                "最大连接数",
                ConfigType::Integer,
                serde_json::json!(100),
            ),
            ConfigItem::new(
                "timeout_secs",
                "超时(秒)",
                ConfigType::Number,
                serde_json::json!(30.5),
            ),
            ConfigItem::new(
                "api_token",
                "API Token",
                ConfigType::String,
                serde_json::json!(""),
            ),
            ConfigItem::new(
                "custom_template",
                "自定义模板",
                ConfigType::String,
                serde_json::json!(""),
            )
            .with_multiline_rows(4), // 默认多行 4 行
        ],
        // 默认不启用 post_save(用户显式配置后再执行 shell 命令)
        post_save: None,
    };

    // 归一化:跟 schema.example.json 走 parse_schema_with_warnings 路径走过的
    // 同一组校验函数(windows/output/post_save 三个),保证 default_schema() 和
    // "用户自带 schema.json" 在 app 看到时是等价的:
    //   - expand_tilde(`~/...`) → /Users/example/...   ← 不归一化会导致
    //     fs::File::create("~/...") 在 CWD 创建一个字面 `~` 文件
    //   - validate_window 兜底非法尺寸
    //   - validate_post_save 清空 disabled/empty
    schema.window = Some(validate_window(schema.window));
    schema.output = validate_output(schema.output);
    schema.post_save = validate_post_save(schema.post_save);
    schema
}

/// 单个 ConfigItem 校验失败的具体原因
#[derive(Debug, Error, PartialEq)]
pub enum ValidationError {
    #[error("key 为空")]
    EmptyKey,
    #[error("default 与 type 不匹配({ty:?} 期望的值类型不对)")]
    TypeMismatch { ty: ConfigType },
    #[error("string_enum 必须有非空 options")]
    MissingOrEmptyOptions,
    #[error("string_enum options 含重复值")]
    DuplicateOptions,
    #[error("string_enum default {default:?} 不在 options 中(options = {options:?})")]
    DefaultNotInOptions {
        default: String,
        options: Vec<String>,
    },
    #[error("text_width 非法:{value}(必须 ≥ 0;负数没意义)")]
    InvalidTextWidth { value: f32 },
}

/// 校验单个 ConfigItem;返回 Err 表明应丢弃(err 携带具体原因).
pub fn validate_item(item: &ConfigItem) -> Result<(), ValidationError> {
    if item.key.is_empty() {
        return Err(ValidationError::EmptyKey);
    }
    match item.r#type {
        ConfigType::StringEnum => validate_string_enum(item),
        ConfigType::Boolean | ConfigType::Number | ConfigType::Integer | ConfigType::String => {
            if !matches_type(&item.default, item.r#type, item.options.as_deref()) {
                return Err(ValidationError::TypeMismatch { ty: item.r#type });
            }
            Ok(())
        }
    }?;
    // text_width 校验:负数没意义(0.0 表示尽可能小,正数表示固定像素,
    // f32::INFINITY 表示占满可用空间,都合法)
    if let Some(w) = item.text_width {
        if w < 0.0 {
            return Err(ValidationError::InvalidTextWidth { value: w });
        }
    }
    Ok(())
}

/// 校验 string_enum 类型项:必填 options,非空,不重复,default ∈ options
fn validate_string_enum(item: &ConfigItem) -> Result<(), ValidationError> {
    let opts = item
        .options
        .as_ref()
        .filter(|o| !o.is_empty())
        .ok_or(ValidationError::MissingOrEmptyOptions)?;
    if !item.default.is_string() {
        return Err(ValidationError::TypeMismatch { ty: item.r#type });
    }
    let unique: std::collections::HashSet<&String> = opts.iter().collect();
    if unique.len() != opts.len() {
        return Err(ValidationError::DuplicateOptions);
    }
    if !opts
        .iter()
        .any(|o| Some(o.as_str()) == item.default.as_str())
    {
        return Err(ValidationError::DefaultNotInOptions {
            default: item.default.as_str().unwrap_or("").to_string(),
            options: opts.clone(),
        });
    }
    Ok(())
}

/// 校验某个 value 是否与 item 的 type 兼容(type + options).
/// 用于启动时从 output.json 加载已有 values:类型不匹配的 key 回退 default.
pub fn value_matches_item_type(value: &serde_json::Value, item: &ConfigItem) -> bool {
    if !matches_type(value, item.r#type, item.options.as_deref()) {
        return false;
    }
    if item.r#type == ConfigType::StringEnum {
        // matches_type 已检查类型,但还需检查 value ∈ options
        if let Some(s) = value.as_str() {
            if let Some(opts) = &item.options {
                return opts.iter().any(|o| o == s);
            }
        }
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
        _ => false,
    }
}

/// 校验 WindowConfig;返回有效值(无效时回退默认)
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

/// 展开 `~` 和 `~/...` 为 home 目录.
/// 找不到 home 时回退原 path.`~user/...`(指定其他用户)不支持.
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

/// 取 schema 标题,缺省回退 DEFAULT_TITLE
pub fn effective_title(schema: &ConfigSchema) -> &str {
    schema
        .title
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_TITLE)
}

/// 默认自动保存间隔(毫秒)
pub const DEFAULT_AUTO_SAVE_INTERVAL_MS: u64 = 150;
/// 自动保存间隔最大允许值(60s).超过视为非法 → 静默回退默认.
pub const MAX_AUTO_SAVE_INTERVAL_MS: u64 = 60_000;

/// 校验 PostSaveConfig:
/// - `enabled == false` → 返回 None(按"未启用"处理)
/// - `commands` 为空 → 返回 None(没东西可执行)
/// - 每条命令的 `command` 必须非空(trim 后);空命令会被丢弃
/// - `timeout_ms` None / 0 / 越界 → DEFAULT_POST_SAVE_TIMEOUT_MS
pub fn validate_post_save(p: Option<PostSaveConfig>) -> Option<PostSaveConfig> {
    let cfg = p?;
    if !cfg.enabled {
        return None;
    }
    let commands: Vec<ShellCommand> = cfg
        .commands
        .into_iter()
        .filter(|c| !c.command.trim().is_empty())
        .collect();
    if commands.is_empty() {
        return None;
    }
    let timeout_ms = match cfg.timeout_ms {
        None | Some(0) => DEFAULT_POST_SAVE_TIMEOUT_MS,
        Some(n) if n > MAX_POST_SAVE_TIMEOUT_MS => DEFAULT_POST_SAVE_TIMEOUT_MS,
        Some(n) => n,
    };
    Some(PostSaveConfig {
        enabled: true,
        commands,
        timeout_ms: Some(timeout_ms),
        stop_on_error: cfg.stop_on_error,
    })
}

/// 解析后的 post_save 单条命令超时.保证 ≥ 1,≤ MAX_POST_SAVE_TIMEOUT_MS.
pub fn effective_post_save_timeout_ms(p: &PostSaveConfig) -> u64 {
    p.timeout_ms
        .unwrap_or(DEFAULT_POST_SAVE_TIMEOUT_MS)
        .clamp(1, MAX_POST_SAVE_TIMEOUT_MS)
}

/// 校验 OutputConfig;path 必须非空;同时展开 `~`.
///  - `save_mode` 缺省 → Auto
///  - `auto_save_interval_ms` None / 0 / 越界 → DEFAULT_AUTO_SAVE_INTERVAL_MS
pub fn validate_output(o: Option<OutputConfig>) -> Option<OutputConfig> {
    o.and_then(|cfg| {
        if cfg.path.as_os_str().is_empty() {
            return None;
        }
        let interval = match cfg.auto_save_interval_ms {
            None | Some(0) => DEFAULT_AUTO_SAVE_INTERVAL_MS,
            Some(n) if n > MAX_AUTO_SAVE_INTERVAL_MS => DEFAULT_AUTO_SAVE_INTERVAL_MS,
            Some(n) => n,
        };
        Some(OutputConfig {
            path: expand_tilde(&cfg.path),
            create_parents: cfg.create_parents,
            save_mode: cfg.save_mode,
            auto_save_interval_ms: Some(interval),
        })
    })
}

/// 解析后的自动保存间隔(毫秒).保证 ≥ 1,≤ MAX_AUTO_SAVE_INTERVAL_MS.
pub fn effective_auto_save_interval_ms(o: &OutputConfig) -> u64 {
    o.auto_save_interval_ms
        .unwrap_or(DEFAULT_AUTO_SAVE_INTERVAL_MS)
        .clamp(1, MAX_AUTO_SAVE_INTERVAL_MS)
}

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
    // NotFound 也属于告警的一种,但 io 层选择不弹窗(首次运行正常路径)
}

/// 从原始 JSON 解析为 ConfigSchema,自动丢弃非法项.
/// 解析整体失败时返回 `default_schema()`(不返回告警;新代码用
/// `parse_schema_with_warnings`).
pub fn parse_schema(raw: &str) -> ConfigSchema {
    let (s, _warnings) = parse_schema_with_warnings(raw, None);
    s
}

/// 带告警的 schema 解析.
///
/// - 整体 JSON 失败 → 返回 `(default_schema(), vec![Parse warning])`
/// - 成功 → 返回 `(schema, vec![])`;单项非法仍然丢弃(走 log)
pub fn parse_schema_with_warnings(
    raw: &str,
    source_path: Option<&Path>,
) -> (ConfigSchema, Vec<SchemaLoadWarning>) {
    let mut schema: ConfigSchema = match serde_json::from_str(raw) {
        Ok(s) => s,
        Err(e) => {
            let warning = SchemaLoadWarning {
                kind: SchemaLoadWarningKind::Parse,
                path: source_path.map(|p| p.to_path_buf()),
                detail: format!("{e}"),
            };
            info!("schema 解析失败: {e},使用内置默认");
            return (default_schema(), vec![warning]);
        }
    };
    schema.window = Some(validate_window(schema.window));
    schema.output = validate_output(schema.output);
    schema.post_save = validate_post_save(schema.post_save);
    schema.configs.retain(|item| match validate_item(item) {
        Ok(()) => true,
        Err(err) => {
            info!("丢弃非法配置项: key={:?} 原因:{err}", item.key);
            false
        }
    });
    (schema, Vec::new())
}

/// 校验 key 唯一性
pub fn deduplicate_keys(schema: &mut ConfigSchema) {
    use std::collections::HashSet;
    let mut seen: HashSet<String> = HashSet::new();
    schema.configs.retain(|item| seen.insert(item.key.clone()));
}

impl ConfigItem {
    /// 直接返回 size(已经是 f32).保留为方法是为了和 label_color 风格统一.
    pub fn label_font_size(&self) -> Option<f32> {
        self.size
    }

    /// 解析后的实际多行模式:multiline_rows > 0 时才算多行
    /// 0 和 None 都是单行
    pub fn effective_multiline(&self) -> bool {
        self.multiline_rows.map(|n| n > 0).unwrap_or(false)
    }

    /// 解析后的实际行数:仅在多行时调用;0 在调用方已被过滤,所以这里直接 unwrap
    pub fn effective_multiline_rows(&self) -> u32 {
        // 调用方保证 effective_multiline() == true,所以这里 unwrap_or 是安全的
        self.multiline_rows.filter(|&n| n > 0).unwrap_or(1)
    }

    /// color 字符串 → egui::Color32.
    /// 接受 hex "#RRGGBB" / "#RGB"(缩写),或 named color.
    /// 解析失败 / 缺省 → None(让 UI 用主题默认)
    pub fn label_color(&self) -> Option<egui::Color32> {
        let raw = self.color.as_deref()?;
        parse_color(raw)
    }
}

/// 解析颜色字符串为 egui::Color32.
/// - hex "#RRGGBB" / "#RGB" / 不带 # 的 hex
/// - named: red / green / blue / yellow / orange / purple / gray / black / white
pub fn parse_color(s: &str) -> Option<egui::Color32> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    // 命名色
    match s.to_ascii_lowercase().as_str() {
        "red" => return Some(egui::Color32::from_rgb(220, 80, 80)),
        "green" => return Some(egui::Color32::from_rgb(80, 180, 80)),
        "blue" => return Some(egui::Color32::from_rgb(80, 140, 220)),
        "yellow" => return Some(egui::Color32::from_rgb(220, 200, 60)),
        "orange" => return Some(egui::Color32::from_rgb(230, 150, 50)),
        "purple" => return Some(egui::Color32::from_rgb(160, 90, 200)),
        "gray" | "grey" => return Some(egui::Color32::from_rgb(140, 140, 140)),
        "black" => return Some(egui::Color32::BLACK),
        "white" => return Some(egui::Color32::WHITE),
        _ => {}
    }
    // hex
    let hex = s.strip_prefix('#').unwrap_or(s);
    let parse_byte = |pair: &str| u8::from_str_radix(pair, 16).ok();
    let bytes = match hex.len() {
        3 => {
            // #RGB → #RRGGBB
            let mut chars = hex.chars();
            let r = chars.next()?.to_digit(16)?;
            let g = chars.next()?.to_digit(16)?;
            let b = chars.next()?.to_digit(16)?;
            Some((r as u8 * 17, g as u8 * 17, b as u8 * 17))
        }
        6 => {
            let r = parse_byte(&hex[0..2])?;
            let g = parse_byte(&hex[2..4])?;
            let b = parse_byte(&hex[4..6])?;
            Some((r, g, b))
        }
        _ => None,
    }?;
    Some(egui::Color32::from_rgb(bytes.0, bytes.1, bytes.2))
}

#[cfg(test)]
mod default_schema_sync_tests {
    //! 防止 `default_schema()` 与 `schema.example.json` 在 CI 静默漂移.
    //!
    //! 背景:CHANGELOG / Cargo 注释都说 "用户首次体验:cp schema.example.json
    //! schema.json && cargo run → 与内置默认行为一致".但没有任何测试保证两边
    //! 同步 ---- 改了一边忘了另一边,silent drift,CI 通过但用户拿到的内置默认
    //! 跟 README 里写的不一样.
    //!
    //! 这个测试只校验"用户实际能看到的"几个关键字段(configs / title / window /
    //! output / theme),不强制 post_save 一致(默认 None vs 示例的 enabled=false
    //! 行为等价,没必要锁).

    use super::*;

    fn load_example_schema() -> ConfigSchema {
        // CARGO_MANIFEST_DIR 在 cargo test 时指向当前 crate 的根
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("schema.example.json");
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("读取 {} 失败: {e}", path.display()));
        parse_schema(&raw)
    }

    #[test]
    fn default_schema_configs_match_example() {
        let example = load_example_schema();
        let default = default_schema();
        assert_eq!(
            default.configs.len(),
            example.configs.len(),
            "configs 数量不一致:default={} vs example={}",
            default.configs.len(),
            example.configs.len()
        );
        // 逐项比对 key + type + default + label
        for (d, e) in default.configs.iter().zip(example.configs.iter()) {
            assert_eq!(d.key, e.key, "configs 顺序或 key 不一致");
            assert_eq!(d.r#type, e.r#type, "key={} 的 type 不一致", d.key);
            assert_eq!(d.label, e.label, "key={} 的 label 不一致", d.key);
            assert_eq!(
                d.default, e.default,
                "key={} 的 default 不一致(default={:?} vs example={:?})",
                d.key, d.default, e.default
            );
        }
    }

    #[test]
    fn default_schema_top_level_matches_example() {
        let example = load_example_schema();
        let default = default_schema();
        assert_eq!(default.title, example.title, "title 不一致");
        assert_eq!(default.window, example.window, "window 不一致");
        assert_eq!(
            default.output.as_ref().map(|o| &o.path),
            example.output.as_ref().map(|o| &o.path),
            "output.path 不一致"
        );
        assert_eq!(
            default.output.as_ref().map(|o| o.save_mode),
            example.output.as_ref().map(|o| o.save_mode),
            "output.save_mode 不一致"
        );
        assert_eq!(default.theme, example.theme, "theme 不一致");
        assert_eq!(
            default.show_open_button, example.show_open_button,
            "show_open_button 不一致"
        );
    }
}
