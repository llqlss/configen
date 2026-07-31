use crate::info;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use indexmap::IndexMap;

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

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ConfigItem {
    pub key: String,
    pub label: String,
    pub r#type: ConfigType,
    pub default: serde_json::Value,
    #[serde(default)]
    pub options: Option<Vec<String>>,
    /// string 类型专用:多行编辑器的默认显示行数.
    ///
    /// - `None` 或 `Some(0)` → 单行(`TextEdit::singleline`)
    /// - `Some(N)`,N > 0 → 多行,`TextEdit::multiline` 默认显示 N 行(可随用户输入扩展)
    /// - 负数无法反序列化为 u32,对应配置项会被丢弃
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
    /// 字段旁的命令按钮列表.每个按钮与控件同行,点击后先保存当前配置
    /// 再在后台执行该按钮的 commands,失败反馈复用 post_save 通道.
    /// None / 空 Vec → 不渲染按钮,行为等同未配置.
    #[serde(default)]
    pub actions: Option<Vec<ItemAction>>,
}

impl ConfigItem {
    /// 创建一个新 ConfigItem(options=None, multiline_rows=None, size=None, color=None,
    /// text_width=None, actions=None)
    /// 默认单行;设 `multiline_rows=Some(N>0)` 切到多行.
    /// 字段旁的命令按钮不在 `new` 里设置,通过 `with_actions` 链式追加.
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
            actions: None,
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

    /// 设置字段旁的命令按钮(链式).空 Vec 等同于不配置.
    pub fn with_actions(mut self, actions: Vec<ItemAction>) -> Self {
        self.actions = if actions.is_empty() {
            None
        } else {
            Some(actions)
        };
        self
    }
}

/// 字段旁的命令按钮.
///
/// - `label`:按钮显示文字(必填;trim 后空字符串会被 validate 过滤)
/// - `size`:按钮文字字号(pt 数字,缺省 None → 沿用控件默认)
/// - `color`:按钮文字色,hex "#RRGGBB" / named color(缺省 None → 主题默认)
/// - `background`:按钮填充色,hex / named color(缺省 None → 主题默认)
/// - `timeout_ms`:单条命令的最大执行时间,None / 0 / 越界 → DEFAULT_POST_SAVE_TIMEOUT_MS
/// - `stop_on_error`:失败时是否停止后续命令
/// - `commands`:顺序执行的命令列表,语法与 [`ShellCommand`] 相同,`${output_path}` 占位符同样会被替换
///
/// 没有 `enabled` 字段:按钮本身就是触发器,被点击即视为启用.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ItemAction {
    pub label: String,
    #[serde(default)]
    pub size: Option<f32>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub stop_on_error: bool,
    /// 点击瞬间 toast 文案;None → "正在执行: <label>"
    #[serde(default)]
    pub pending_text: Option<String>,
    /// 点击瞬间 toast 背景色(hex / named color);None → [DEFAULT_PENDING_BACKGROUND]
    #[serde(default)]
    pub pending_background: Option<String>,
    /// 全部成功 toast 文案;None → "已完成: <label>"
    #[serde(default)]
    pub success_text: Option<String>,
    /// 全部成功 toast 背景色(hex / named color);None → [DEFAULT_SUCCESS_BACKGROUND]
    #[serde(default)]
    pub success_background: Option<String>,
    pub commands: Vec<ShellCommand>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct WindowConfig {
    pub width: f32,
    pub height: f32,
}

/// 单条保存后命令.
///
/// - **普通模式(`shell: false`,默认)**:`command` 是可执行文件路径(绝对路径 / 相对 CWD
///   / `$PATH` 中的命令都行),`args` 是按顺序传入的参数列表(支持任意 Unicode,含空格
///   等特殊字符不需要额外转义).普通模式不经过 shell,因此参数边界更明确也更安全.
/// - **shell 模式(`shell: true`)**:把整个 `command` 字符串交给 shell 解释
///   (Unix: `/bin/sh -c`;Windows: `cmd /C`).此时 `args` 字段被忽略.
///   shell 模式适用于 `>` / `|` / `&&` / `~` 和 glob 等 shell 语法.
///
/// 两种模式下,args / command 里的 `${output_path}` 都会被替换为当前 output 文件的绝对路径.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShellCommand {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// 设为 `true` 时:把 `command` 整串交给 shell 执行(Unix → `sh -c`,Windows → `cmd /C`).
    /// 此时 `args` 字段被忽略.
    #[serde(default)]
    pub shell: bool,
}

/// 保存成功后顺序执行的命令集合.
///
/// - `enabled`:总开关;缺省 false(不启用).schema 里整段缺省也等同于禁用
/// - `commands`:顺序执行的命令列表;任一失败后行为由 `stop_on_error` 决定
/// - `timeout_ms`:单条命令的最大执行时间;None / 0 回退 DEFAULT_POST_SAVE_TIMEOUT_MS,
///   范围 [1, MAX_POST_SAVE_TIMEOUT_MS],超出静默回退默认.
/// - `stop_on_error`:true 时遇到失败立刻停止后续命令;false(默认)继续跑
///
/// post_save 与文件保存分离:命令失败不会回滚已写入的 output 文件,
/// 从而保证配置数据不会因外部工具故障而丢失.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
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
/// - `Auto` (默认):控件变化 → 按 `auto_save_interval_ms` 节流自动写盘
/// - `Manual`:控件变化只在状态栏显示"未应用";需要点 Apply 按钮才写盘
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SaveMode {
    #[default]
    Auto,
    Manual,
}

/// 反向 watch 策略:外部程序修改 output 文件时,Configen 是否要重新载入
/// 到内存 state.
///
/// - `None` (默认, opt-in):完全不监听外部修改,保持 Configen 的写者独占语义.
/// - `OnChange`:外部修改 → 走 mtime 兜底 + notify 推送双重检测;
///   `state.is_dirty()` 时挂起到 `pending_external_changes`,
///   `state` 干净时静默用 disk 内容重新覆盖.
///
/// 反序列化:缺失字段 / 未知字符串 / 类型不匹配 → 一律回退 `None`,
/// 保证对老配置和老 schema 零侵入。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReloadPolicy {
    #[default]
    None,
    OnChange,
}

impl serde::Serialize for ReloadPolicy {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match self {
            Self::None => "none",
            Self::OnChange => "on_change",
        })
    }
}

impl<'de> serde::Deserialize<'de> for ReloadPolicy {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // 任何无法识别 / 缺失 / 类型不匹配都视作 None,
        // 与文档"opt-in"语义对齐:出错的配置不应阻塞启动。
        let raw = String::deserialize(d).unwrap_or_default();
        Ok(match raw.as_str() {
            "on_change" => Self::OnChange,
            _ => Self::None,
        })
    }
}

/// 输出路径 + 保存行为
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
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
    /// 反向 watch 策略(opt-in).缺省 `None`,完全不监听外部对 output 文件的修改.
    /// 见 [`ReloadPolicy`] 的语义说明.
    #[serde(default)]
    pub reload_policy: ReloadPolicy,
}

/// schema 级 UI 显隐开关集合.所有字段缺省 `false`(即"显示"语义).
/// 在 [`ConfigSchema::ui`] 处使用,缺省 `None` 等价于全部 `false`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UiConfig {
    /// File 菜单中是否隐藏 "Open" 按钮(切换 output 路径).缺省 false.
    #[serde(default)]
    pub hide_open_button: bool,
    /// 中央面板顶部是否隐藏 "schema: <path>" 源码来源行.缺省 false.
    #[serde(default)]
    pub hide_schema_path: bool,
    /// 中央面板顶部是否隐藏 "output: <path>" 路径行(不影响 Show in Finder 按钮).缺省 false.
    #[serde(default)]
    pub hide_output_path: bool,
    /// 中央面板顶部是否隐藏 "Show in Finder" 按钮.缺省 false.
    /// 与 `hide_output_path` 独立,可单独控制.
    #[serde(default)]
    pub hide_show_in_finder_button: bool,
    /// 是否隐藏整个顶部菜单栏(File / Edit / View).缺省 false.
    /// 隐藏后快捷键仍然可用(撤销/重做/Apply/重置全部/帮助 仍然响应 Cmd+Z 等);
    /// 用户使用此开关时仍可通过键盘或帮助弹窗触发这些动作.
    #[serde(default)]
    pub hide_menu_bar: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ConfigSchema {
    /// 应用标题(heading + 窗口标题);缺省时使用 DEFAULT_TITLE
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub window: Option<WindowConfig>,
    #[serde(default)]
    pub output: Option<OutputConfig>,
    /// UI 主题.深色白名单:`"dark"`、`"night"`;浅色:`"light"` 或其他未识别字符串(向后兼容).
    /// 主题由 schema 唯一决定,确保界面与配置保持一致;manifest 顶层 `theme` 会优先于本字段.
    #[serde(default)]
    pub theme: Option<String>,
    /// 全局字体配置.同时支持 manifest 顶层覆盖(优先级更高,见 `Manifest::font`).
    /// 字段含义:
    /// - `family`:系统字体家族名(如 `"PingFang SC"` / `"Helvetica"`).
    ///   找不到时按 Configen 既有契约 warn + 自动 fallback,不阻断启动.
    /// - `style`:normal / italic / oblique.
    /// - `weight`:100..=900(CSS font-weight 数字),缺省由 family 自身 face 决定.
    /// - `path`:本地 .ttf/.otf 绝对路径;提供时优先级高于 family.
    /// - `default_size`:label 默认字号(pt),会应用到所有 TextStyle.
    /// - `default_color`:label 默认颜色(hex / named color);字段级 `color` 仍可覆盖.
    #[serde(default)]
    pub font: Option<FontConfig>,
    /// UI 显隐开关集合.见 [`UiConfig`].None / 缺省字段 = 全部显示.
    #[serde(default)]
    pub ui: Option<UiConfig>,
    /// 保存成功后执行的 shell 命令集合.None / 未启用 → 不执行任何命令.
    /// 见 [`PostSaveConfig`].
    #[serde(default)]
    pub post_save: Option<PostSaveConfig>,
    /// 固定重绘间隔(毫秒).None / 0 → 不做固定周期重绘(默认),
    /// 纯依赖输入事件和后台任务回收;正整数 → 每 N 毫秒强制唤醒一帧.
    /// 适用于:
    /// - 状态栏展示活动时钟 / 计时器
    /// - 轮询某个外部文件状态
    /// - 简单动画 / loading 旋转
    ///   范围 [1, MAX_REPAINT_INTERVAL_MS];越界静默回退 None.
    #[serde(default)]
    pub repaint_interval_ms: Option<u64>,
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

/// 内置默认 schema,核心字段与仓库根目录的 `schema.example.json` 保持一致.
/// 统一的默认内容既能提供可用的回退界面,也让示例文件可以直接作为起点.
pub fn default_schema() -> ConfigSchema {
    let mut schema = ConfigSchema {
        title: Some("Configen 示例配置".to_string()),
        window: Some(WindowConfig {
            width: 720.0,
            height: 560.0,
        }),
        output: Some(OutputConfig {
            path: PathBuf::from("~/.config/configen/example-output.json"),
            create_parents: true,
            save_mode: SaveMode::Auto,
            auto_save_interval_ms: Some(200),
            reload_policy: ReloadPolicy::None,
        }),
        theme: Some("light".to_string()),
        font: None,
        ui: None,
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
            .with_multiline_rows(4),
            ConfigItem::new(
                "server.host",
                "服务器地址",
                ConfigType::String,
                serde_json::json!("127.0.0.1"),
            ),
            ConfigItem::new(
                "server.port",
                "服务器端口",
                ConfigType::Integer,
                serde_json::json!(8080),
            ),
            ConfigItem::new(
                "network.tls.enabled",
                "启用 TLS",
                ConfigType::Boolean,
                serde_json::json!(true),
            ),
            ConfigItem::new(
                "network.tls.cert_path",
                "证书路径",
                ConfigType::String,
                serde_json::json!("~/.config/configen/cert.pem"),
            ),
            ConfigItem::new(
                "network.tls.verify",
                "校验证书",
                ConfigType::Boolean,
                serde_json::json!(true),
            ),
        ],
        // 外部命令必须由用户显式启用,避免默认配置产生系统副作用.
        post_save: None,
        // 默认不做固定重绘;用户按需在 schema.json 里开启.
        repaint_interval_ms: None,
    };

    // 内置配置与文件配置复用同一组归一化规则,保证路径展开和边界处理一致.
    schema.window = Some(validate_window(schema.window));
    schema.output = validate_output(schema.output);
    schema.post_save = validate_post_save(schema.post_save);
    schema.repaint_interval_ms = validate_repaint_interval(schema.repaint_interval_ms);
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
    #[error("text_width 非法:{value}(必须 >= 0;负数没意义)")]
    InvalidTextWidth { value: f32 },
}

/// 配置路径结构冲突(整个 schema 加载失败,不是单项丢弃).
///
/// - `key` 含 `.` 时按层级分隔符解释:`server.host` → `{server:{host:...}}`.
/// - 完整路径重复、叶子/对象冲突、空路径段都视为非法 schema.
#[derive(Debug, Error, PartialEq)]
pub enum SchemaPathError {
    #[error("配置路径 '{path}' 重复声明")]
    DuplicatePath { path: String },
    #[error("配置路径冲突:'{path}' 不能同时作为配置值和对象(与 '{other}' 冲突)")]
    LeafAndParentConflict { path: String, other: String },
    #[error("配置路径非法:'{raw}' 含有空路径段")]
    EmptySegment { raw: String },
}

/// 把配置 key 按 `.` 拆分成层级段.`host` → [`host`];`server.host` → [`server`, `host`].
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

/// 在嵌套 JSON Map 中沿路径查找.路径中途不是 object → 返回 None.
pub fn lookup_at_path<'a>(
    root: &'a serde_json::Map<String, serde_json::Value>,
    segments: &[&str],
) -> Option<&'a serde_json::Value> {
    let last_idx = segments.len().checked_sub(1)?;
    let mut cur: &'a serde_json::Map<String, serde_json::Value> = root;
    for (i, seg) in segments.iter().enumerate() {
        let v = cur.get(*seg)?;
        if i == last_idx {
            return Some(v);
        }
        cur = v.as_object()?;
    }
    None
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
        ConfigType::Boolean | ConfigType::Number | ConfigType::Integer | ConfigType::String => {
            if !matches_type(&item.default, item.r#type, item.options.as_deref()) {
                return Err(ValidationError::TypeMismatch { ty: item.r#type });
            }
            Ok(())
        }
    }?;
    // text_width 校验:负数没意义(0.0 表示尽可能小,正数表示固定像素,
    // f32::INFINITY 表示占满可用空间,都合法)
    if let Some(w) = item.text_width
        && w < 0.0
    {
        return Err(ValidationError::InvalidTextWidth { value: w });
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
    // HashSet<&str> 而非 &String:借用字符串内容,无需把 String 包装成 &String.
    let unique: std::collections::HashSet<&str> = opts.iter().map(String::as_str).collect();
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
        if let Some(s) = value.as_str()
            && let Some(opts) = &item.options
        {
            return opts.iter().any(|o| o == s);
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
/// 固定重绘间隔最大允许值(1 小时).超过视为非法 → 静默回退 None(不重绘).
pub const MAX_REPAINT_INTERVAL_MS: u64 = 3_600_000;

/// `Option<u64>` 在 `[1, max]` 范围内返回 Some(n),否则返回 None.
/// 用于 repaint_interval 这类"越界静默禁用"语义(区别于 `clamp_ms` 的 clamp).
fn in_range_or_none(ms: Option<u64>, max: u64) -> Option<u64> {
    ms.filter(|n| (1..=max).contains(n))
}

/// 校验 `repaint_interval_ms`:
/// - `None` 或 `Some(0)` → 返回 `None`,禁用固定重绘.
/// - `Some(n)` 范围 [1, MAX_REPAINT_INTERVAL_MS] → 原样返回.
/// - 越界 → 返回 `None`(静默禁用,不报错).
pub fn validate_repaint_interval(ms: Option<u64>) -> Option<u64> {
    in_range_or_none(ms, MAX_REPAINT_INTERVAL_MS)
}

/// 取 schema 配置的固定重绘间隔(已校验/归一化),None = 不做固定重绘.
pub fn effective_repaint_interval(schema: &ConfigSchema) -> Option<std::time::Duration> {
    schema
        .repaint_interval_ms
        .map(std::time::Duration::from_millis)
}

// -----------------------------------------------------------------------------
// Manifest 覆盖层 helper:优先级 manifest > schema > default.
// 三个 helper 签名一致:接收 `Option<&Manifest>`(legacy 模式等同 None),
// 永远有确定的回退路径,不返回 `Result`.用于 UI 渲染 / 主循环.
// -----------------------------------------------------------------------------

/// 计算当前生效的窗口标题(manifest.title > schema.title > DEFAULT_TITLE).
/// manifest 字段为 `Some("...")` 时用之;trim 后空串视为 None,回退 schema;
/// None → 走 schema.title;再 None → DEFAULT_TITLE.
/// `legacy_mode` 时调用方传 `None` 表示 manifest 无作用.
pub fn effective_title_with_manifest(manifest: Option<&Manifest>, schema: &ConfigSchema) -> String {
    if let Some(m) = manifest
        && let Some(s) = m.title.as_deref().map(str::trim).filter(|s| !s.is_empty())
    {
        return s.to_string();
    }
    effective_title(schema).to_string()
}

/// 判断主题字符串是否代表深色主题.
/// 白名单:`"dark"`、`"night"`.其余字符串一律浅色(向后兼容未知值).
/// 与 manifest 优先级无关 —— 仅负责单值解析,优先级由 `theme_is_dark_with_manifest` 处理.
pub(crate) fn is_dark_theme(theme: &str) -> bool {
    matches!(theme, "dark" | "night")
}

/// 计算当前生效的主题(深 / 浅).manifest 字段 `Some(t)` → 按 [`is_dark_theme`] 解析;
/// None → 走 schema.theme(同样白名单).无法识别字符串 → 浅色(用户默认).
pub fn theme_is_dark_with_manifest(manifest: Option<&Manifest>, schema: &ConfigSchema) -> bool {
    if let Some(m) = manifest
        && let Some(t) = m.theme.as_deref()
    {
        return is_dark_theme(t);
    }
    theme_is_dark_inline(schema)
}

/// 计算当前生效的固定重绘间隔.manifest.Some(ms) 且在合法范围 → 用之;
/// 否则 → 走 schema.repaint_interval_ms.越界值静默回退 None(不重绘).
pub fn effective_repaint_with_manifest(
    manifest: Option<&Manifest>,
    schema: &ConfigSchema,
) -> Option<std::time::Duration> {
    if let Some(m) = manifest
        && let Some(n) = in_range_or_none(m.repaint_interval_ms, MAX_REPAINT_INTERVAL_MS)
    {
        return Some(std::time::Duration::from_millis(n));
    }
    effective_repaint_interval(schema)
}

/// 内部小工具:对 schema.theme 做深色判断(白名单 `"dark"` / `"night"`).
/// 与 `app::theme_is_dark` 共用 [`is_dark_theme`] 解析逻辑,
/// 仅留在这里以便 `theme_is_dark_with_manifest` 在不依赖 app 模块的前提下完成 fallback.
fn theme_is_dark_inline(schema: &ConfigSchema) -> bool {
    schema.theme.as_deref().is_some_and(is_dark_theme)
}

/// 读取 UI 显隐开关的小工具.统一封装 `Option<UiConfig>` 的拆包,
/// 避免在 UI 渲染点重复写 `as_ref().map().unwrap_or(false)`.None → 全部 false.
fn ui_hide(schema: &ConfigSchema, f: impl FnOnce(&UiConfig) -> bool) -> bool {
    schema.ui.as_ref().map(f).unwrap_or(false)
}

/// 顶部菜单 "Open" 按钮是否被隐藏.
pub fn ui_hide_open_button(schema: &ConfigSchema) -> bool {
    ui_hide(schema, |u| u.hide_open_button)
}

/// 中央面板顶部 "schema: <path>" 行是否被隐藏.
pub fn ui_hide_schema_path(schema: &ConfigSchema) -> bool {
    ui_hide(schema, |u| u.hide_schema_path)
}

/// 中央面板顶部 "output: <path>" 行是否被隐藏(不影响 Show in Finder 按钮).
pub fn ui_hide_output_path(schema: &ConfigSchema) -> bool {
    ui_hide(schema, |u| u.hide_output_path)
}

/// 中央面板顶部 "Show in Finder" 按钮是否被隐藏(与 `hide_output_path` 独立).
pub fn ui_hide_show_in_finder_button(schema: &ConfigSchema) -> bool {
    ui_hide(schema, |u| u.hide_show_in_finder_button)
}

/// 整个顶部菜单栏 (File / Edit / View) 是否被隐藏.
/// 隐藏后键盘快捷键仍生效(kbd 模块独立工作);help 弹窗也可触发对应动作.
pub fn ui_hide_menu_bar(schema: &ConfigSchema) -> bool {
    ui_hide(schema, |u| u.hide_menu_bar)
}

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
    let timeout_ms = normalize_timeout_ms(
        cfg.timeout_ms,
        DEFAULT_POST_SAVE_TIMEOUT_MS,
        MAX_POST_SAVE_TIMEOUT_MS,
    );
    Some(PostSaveConfig {
        enabled: true,
        commands,
        timeout_ms: Some(timeout_ms),
        stop_on_error: cfg.stop_on_error,
    })
}

/// 把 `Option<u64>` clamp 到 [1, max],缺省 = default.
/// (此函数对"在范围外回退 default"的语义不适用 — 见 `normalize_timeout_ms`.)
fn clamp_ms(ms: Option<u64>, default: u64, max: u64) -> u64 {
    ms.unwrap_or(default).clamp(1, max)
}

/// 把 `Option<u64>` 归一化:None / 0 / > max 都视作"非法",返回 `default`;
/// 1..=max 范围原样返回.用于 validate 路径(out-of-range → 静默回退 default).
fn normalize_timeout_ms(ms: Option<u64>, default: u64, max: u64) -> u64 {
    match ms {
        Some(n) if (1..=max).contains(&n) => n,
        _ => default,
    }
}

/// 解析后的 post_save 单条命令超时(>= 1,<= MAX).
pub fn effective_post_save_timeout_ms(p: &PostSaveConfig) -> u64 {
    clamp_ms(
        p.timeout_ms,
        DEFAULT_POST_SAVE_TIMEOUT_MS,
        MAX_POST_SAVE_TIMEOUT_MS,
    )
}

/// 校验并归一化 [`ConfigItem`] 的命令按钮列表.
///
/// - `None` / 空 Vec → 返回 `None`(等同未配置,不渲染按钮)
/// - 空 `label`(trim 后)→ 丢弃该按钮
/// - 空 `commands`(每条 `command` 必须 trim 后非空)→ 丢弃该按钮
/// - `timeout_ms` None / 0 / 越界 → DEFAULT_POST_SAVE_TIMEOUT_MS
///
/// 错误只丢弃,不抛 Err,保证单条按钮配置错误不影响整个 item.
pub fn validate_actions(actions: Option<Vec<ItemAction>>) -> Option<Vec<ItemAction>> {
    let actions = actions?;
    let mut out: Vec<ItemAction> = Vec::with_capacity(actions.len());
    for mut a in actions {
        let trimmed_label = a.label.trim();
        if trimmed_label.is_empty() {
            continue;
        }
        a.label = trimmed_label.to_string();
        let commands: Vec<ShellCommand> = a
            .commands
            .into_iter()
            .filter(|c| !c.command.trim().is_empty())
            .collect();
        if commands.is_empty() {
            continue;
        }
        a.commands = commands;
        a.timeout_ms = Some(normalize_timeout_ms(
            a.timeout_ms,
            DEFAULT_POST_SAVE_TIMEOUT_MS,
            MAX_POST_SAVE_TIMEOUT_MS,
        ));
        out.push(a);
    }
    if out.is_empty() { None } else { Some(out) }
}

/// 解析后的 item action 单条命令超时.
pub fn effective_item_action_timeout_ms(a: &ItemAction) -> u64 {
    clamp_ms(
        a.timeout_ms,
        DEFAULT_POST_SAVE_TIMEOUT_MS,
        MAX_POST_SAVE_TIMEOUT_MS,
    )
}

/// 点击瞬间 toast 默认背景色:浅蓝色,白字可读.
pub const DEFAULT_PENDING_BACKGROUND: &str = "#82B4E6";
/// 全部成功 toast 默认背景色:中绿色,与已有的 ToastKind::Success 深绿区分,
/// 区分动作触发的"已完成"和通用 Save 成功提示.
pub const DEFAULT_SUCCESS_BACKGROUND: &str = "#4FA85F";

/// 文本回退共用:`Option<&str>` 整体 trim 后非空返回该字符串的 owned 副本,
/// 否则调 `fallback` 闭包构造默认值.
fn trimmed_or_default<F: FnOnce() -> String>(s: Option<&str>, fallback: F) -> String {
    s.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .unwrap_or_else(fallback)
}

/// 解析后的点击瞬间 toast 文案.空字符串回退默认.
pub fn effective_pending_text(a: &ItemAction) -> String {
    trimmed_or_default(a.pending_text.as_deref(), || {
        format!("正在执行: {}", a.label)
    })
}

/// 解析后的全部成功 toast 文案.空字符串回退默认.
pub fn effective_success_text(a: &ItemAction) -> String {
    trimmed_or_default(a.success_text.as_deref(), || format!("已完成: {}", a.label))
}

/// 解析后的点击瞬间 toast 背景色字符串.空字符串回退默认.
pub fn effective_pending_background(a: &ItemAction) -> String {
    trimmed_or_default(a.pending_background.as_deref(), || {
        DEFAULT_PENDING_BACKGROUND.to_string()
    })
}

/// 解析后的全部成功 toast 背景色字符串.空字符串回退默认.
pub fn effective_success_background(a: &ItemAction) -> String {
    trimmed_or_default(a.success_background.as_deref(), || {
        DEFAULT_SUCCESS_BACKGROUND.to_string()
    })
}

/// 校验 OutputConfig;path 必须非空;同时展开 `~`.
/// - `save_mode` 缺省 → Auto
/// - `auto_save_interval_ms` None / 0 / 越界 → DEFAULT_AUTO_SAVE_INTERVAL_MS
pub fn validate_output(o: Option<OutputConfig>) -> Option<OutputConfig> {
    o.and_then(|cfg| {
        if cfg.path.as_os_str().is_empty() {
            return None;
        }
        let interval = normalize_timeout_ms(
            cfg.auto_save_interval_ms,
            DEFAULT_AUTO_SAVE_INTERVAL_MS,
            MAX_AUTO_SAVE_INTERVAL_MS,
        );
        Some(OutputConfig {
            path: expand_tilde(&cfg.path),
            create_parents: cfg.create_parents,
            save_mode: cfg.save_mode,
            auto_save_interval_ms: Some(interval),
            reload_policy: cfg.reload_policy,
        })
    })
}

/// 解析后的自动保存间隔(毫秒).保证 >= 1,<= MAX_AUTO_SAVE_INTERVAL_MS.
pub fn effective_auto_save_interval_ms(o: &OutputConfig) -> u64 {
    clamp_ms(
        o.auto_save_interval_ms,
        DEFAULT_AUTO_SAVE_INTERVAL_MS,
        MAX_AUTO_SAVE_INTERVAL_MS,
    )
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
    /// 配置路径结构冲突(完整路径重复 / 叶子与对象冲突 / 空路径段).
    /// 整个 schema 加载失败,不是单项丢弃.
    PathConflict,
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
    (schema, Vec::new())
}

/// 校验 key 唯一性
pub fn deduplicate_keys(schema: &mut ConfigSchema) {
    use std::collections::HashSet;
    let mut seen: HashSet<String> = HashSet::new();
    schema.configs.retain(|item| seen.insert(item.key.clone()));
}

impl ConfigItem {
    /// 返回 label 字号,与其他展示属性保持统一的访问方式.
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
    /// 字段级 `color` 始终优先;`None` 时回退到 `fallback`(通常来自
    /// `FontConfig::default_color`),仍为 `None` 则让 UI 用主题默认.
    pub fn label_color(&self, fallback: Option<egui::Color32>) -> Option<egui::Color32> {
        if let Some(raw) = self.color.as_deref() {
            return parse_color(raw);
        }
        fallback
    }
}

// =============================================================================
// FontConfig: 全局字体配置(用户可在 schema / manifest 顶层声明).
// -----------------------------------------------------------------------------
// 字段都可选,所有字段缺失时等价于未配置字体,系统走 CJK 自动 fallback.
// 与 [`ConfigItem`] 上的 `size` / `color` 不同:本配置是「全局默认」,字段级
// 覆盖仍然生效;与 [`Manifest::theme`] / [`Manifest::title`] 一样属于
// 工作区级覆盖,manifest 优先于 schema.
// =============================================================================

/// 字体样式(对齐 CSS font-style).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FontStyle {
    #[default]
    Normal,
    Italic,
    Oblique,
}

impl FontStyle {
    /// 转 font-kit `Style`;`Normal`/`Italic` 一对一,`Oblique` 也对应 Italic.
    /// font-kit 内部对 oblique 的支持依赖具体 face,转换时统一按 Italic 处理.
    pub fn to_kit_style(self) -> font_kit::properties::Style {
        use font_kit::properties::Style as S;
        match self {
            FontStyle::Normal => S::Normal,
            FontStyle::Italic | FontStyle::Oblique => S::Italic,
        }
    }
}

/// 用户可配置的字体描述.任意字段缺失都允许(整体保持向后兼容).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct FontConfig {
    /// 系统字体家族名,逗号分隔可声明 fallback 链(如 `"Helvetica Neue, Helvetica, sans-serif"`).
    /// 与 `path` 同时给定时 `path` 优先.
    #[serde(default)]
    pub family: Option<String>,
    /// 字体样式:normal / italic / oblique.
    #[serde(default)]
    pub style: Option<FontStyle>,
    /// CSS font-weight 数字 100..=900.缺省 → 由 family 自身 face 决定.
    #[serde(default)]
    pub weight: Option<u16>,
    /// 本地 .ttf/.otf 绝对路径.提供时跳过 family 推断,优先级最高.
    #[serde(default)]
    pub path: Option<PathBuf>,
    /// 全局默认 label 字号(pt).会写入 ctx.style_mut().text_styles 所有 TextStyle.size.
    #[serde(default)]
    pub default_size: Option<f32>,
    /// 全局默认 label 颜色(hex "#RRGGBB" / named color).
    /// 字段级 `color` 仍可覆盖.
    #[serde(default)]
    pub default_color: Option<String>,
    /// 可选:精确选 family 下的某个 face,用关键字模糊匹配.
    /// 例 "Bold" / "Bold Italic" / "Light" / "Medium" / "Black".
    /// 匹配算法基于 weight + style 推导的关键词集合(不读 PostScript name),
    /// 不同厂商对同一 weight/style 的命名差异不影响匹配.
    /// 多关键字按 AND 语义:"Bold Italic" 要求 weight=700 + Italic 同时命中.
    /// 失败时回退到现有 weight/style best_match,不阻断启动.
    /// 仅对 family 路径生效,path 路径忽略本字段.
    #[serde(default)]
    pub face: Option<String>,
}

impl FontConfig {
    /// 是否所有字段都是 `None`/`0`/空,即视为「未配置字体」.
    /// 用于运行时判定是否需要走 CJK fallback.
    /// `family` 字段按 `family_list()` 判断 — 即 trim 后非空段才算配置.
    /// `face` 字段按 trim 后非空字符串判断.
    pub fn is_empty(&self) -> bool {
        self.family_list().is_empty()
            && self.style.is_none()
            && self.weight.is_none()
            && self.path.is_none()
            && self.default_size.is_none()
            && self.default_color.as_deref().map(str::is_empty).unwrap_or(true)
            && self.face.as_deref().map(str::trim).map(str::is_empty).unwrap_or(true)
    }

    /// 把 `family` 字段拆成多个字体名的 fallback 链.
    /// 约定(对齐 CSS font-family 习惯):
    /// - 按 `,` 拆分
    /// - 每段 trim 空白
    /// - 跳过空段(`""` / `"   "` / 连续逗号)
    /// - 返回时按用户声明顺序,前面的字体优先尝试
    ///
    /// 例:`"Helvetica Neue, Helvetica, sans-serif"` →
    /// `["Helvetica Neue", "Helvetica", "sans-serif"]`
    pub fn family_list(&self) -> Vec<String> {
        match &self.family {
            None => Vec::new(),
            Some(s) => s
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
        }
    }

    /// 第一个非空 family 名字(若有),用于日志输出.
    /// 返回 `Option<String>` 而非 `Option<&str>`,避免引用临时 Vec.
    pub fn first_family(&self) -> Option<String> {
        self.family_list().into_iter().next()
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
    // 命名色:用 eq_ignore_ascii_case 避免 to_ascii_lowercase 每次分配新 String.
    if s.eq_ignore_ascii_case("red") {
        return Some(egui::Color32::from_rgb(220, 80, 80));
    }
    if s.eq_ignore_ascii_case("green") {
        return Some(egui::Color32::from_rgb(80, 180, 80));
    }
    if s.eq_ignore_ascii_case("blue") {
        return Some(egui::Color32::from_rgb(80, 140, 220));
    }
    if s.eq_ignore_ascii_case("yellow") {
        return Some(egui::Color32::from_rgb(220, 200, 60));
    }
    if s.eq_ignore_ascii_case("orange") {
        return Some(egui::Color32::from_rgb(230, 150, 50));
    }
    if s.eq_ignore_ascii_case("purple") {
        return Some(egui::Color32::from_rgb(160, 90, 200));
    }
    if s.eq_ignore_ascii_case("gray") || s.eq_ignore_ascii_case("grey") {
        return Some(egui::Color32::from_rgb(140, 140, 140));
    }
    if s.eq_ignore_ascii_case("black") {
        return Some(egui::Color32::BLACK);
    }
    if s.eq_ignore_ascii_case("white") {
        return Some(egui::Color32::WHITE);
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

// =============================================================================
// Manifest: 一个 Configen 实例管理多个 schema 的注册表.
// =============================================================================

/// Schema 在 manifest 里的稳定标识符;不依赖文件路径,避免用户移动文件后失效.
pub type SchemaId = String;

/// 当前 manifest 文件格式版本.读取到不识别的 version → io 层拒绝并告警.
pub const MANIFEST_VERSION: u32 = 1;

/// 默认 manifest 路径查找(跟 schema 的 4 级对称):
/// 1. `$CONFIGEN_MANIFEST` 2. `<cwd>/manifest.json` 3. `<exe_dir>/manifest.json` 4. `~/configen/manifest.json`
///    写到"读到哪的路径",全未找到不创建,直接走 legacy 单 schema 模式.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ManifestEntry {
    /// 稳定 id,用于 sessions / open_tabs 的键.
    pub id: SchemaId,
    /// 侧边栏 / tab 显示名.
    pub name: String,
    /// 实际 schema.json 的绝对或相对路径(读取时按需展开 ~ ).
    pub path: PathBuf,
    /// 可选图标路径(相对或绝对),None → 用默认图标.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<PathBuf>,
}

/// 多 schema 注册表.
/// 顺序即用户在 UI 看到的列表顺序;新增 append,删除不重排.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Manifest {
    /// manifest 格式版本号;与 [`MANIFEST_VERSION`] 不一致 → 拒绝.
    #[serde(default = "default_manifest_version")]
    pub version: u32,
    /// 所有声明的 schema,顺序与文件一致.
    #[serde(default)]
    pub schemas: Vec<ManifestEntry>,
    /// 锁定 manifest 编辑:true → UI 禁用侧边栏的 `+` 按钮 / 右键菜单
    /// "从 manifest 移除"(连同 separator 一起隐藏). 仍然允许 schema 重载 /
    /// tab 切换与关闭(属于运行时状态,不属于 manifest 内容改动).
    /// 缺省 false → 老用户行为不变. 顶层开关,不是 per-entry.
    #[serde(default)]
    pub lock_edits: bool,
    /// 工作区标题覆盖:`Some("xxx")` 时所有 session 的窗口标题、heading 用此值;
    /// `None` → 走激活 session 的 schema.title,与 legacy 模式行为一致.
    /// 与 `lock_edits` / `theme` / `repaint_interval_ms` 一样以 manifest 字段写出,
    /// 缺省时 `#[serde(default)]` 自动补 None,旧 manifest 文件不需要重写.
    #[serde(default)]
    pub title: Option<String>,
    /// UI 主题覆盖:深色白名单 `"dark"` / `"night"`,浅色 `"light"` 或未识别字符串一律浅色.
    /// `Some(_)` 时所有 session 用此主题;`None` → 走 schema.theme.
    #[serde(default)]
    pub theme: Option<String>,
    /// 固定重绘心跳覆盖:`Some(ms)` → 所有 session 用此间隔(ms);`None` → 走 schema.repaint_interval_ms.
    /// 范围 [1, MAX_REPAINT_INTERVAL_MS];越界值在 helper 里被静默忽略.
    #[serde(default)]
    pub repaint_interval_ms: Option<u64>,
    /// 工作区级字体配置覆盖:`Some(_)` → 所有 session 用此 font 配置,无视 schema.font.
    /// `None` → 走首个 active session 的 schema.font,都没有则维持 CJK fallback.
    /// 与 `title` / `theme` / `repaint_interval_ms` 同样的工作区级覆盖语义.
    #[serde(default)]
    pub font: Option<FontConfig>,
}

fn default_manifest_version() -> u32 {
    MANIFEST_VERSION
}

impl Manifest {
    /// 空 manifest(legacy 启动用).
    pub fn empty() -> Self {
        Self {
            version: MANIFEST_VERSION,
            schemas: Vec::new(),
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,
        }
    }

    /// 是否允许在软件内修改 manifest(schema 列表的添加 / 移除).
    /// 当 [`Manifest::lock_edits`] 为 true 时返回 false,UI 应禁用相关入口.
    pub fn edits_allowed(&self) -> bool {
        !self.lock_edits
    }

    /// 按 id 查找 entry;O(n) 但 n 通常很小.
    pub fn find(&self, id: &str) -> Option<&ManifestEntry> {
        self.schemas.iter().find(|e| e.id == id)
    }

    /// 找下一个相邻 id(右侧优先,其次左侧);用于关闭 active tab 时回退目标.
    pub fn next_after(&self, id: &str) -> Option<&SchemaId> {
        let pos = self.schemas.iter().position(|e| e.id == id)?;
        if pos + 1 < self.schemas.len() {
            Some(&self.schemas[pos + 1].id)
        } else if pos > 0 {
            Some(&self.schemas[pos - 1].id)
        } else {
            None
        }
    }

    /// 按 id 计算稳定派生 id:使用 schema 文件路径哈希 + 名称,重复时追加序号.
    /// 嵌入 schema 里 `"id"` 字段优先(允许用户自定义稳定标识).
    pub fn derive_id(path: &Path, name: Option<&str>) -> SchemaId {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut h = DefaultHasher::new();
        path.hash(&mut h);
        let raw = format!("{:x}", h.finish());
        // 用前 8 位十六进制足够避免冲突,加上 human-readable 名称便于调试.
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("schema");
        let n = name.unwrap_or(stem);
        let sanitized_n = sanitize_id(n);
        // combine 后整串只含 [A-Za-z0-9_-](hex 段和分隔符都是 ASCII),所以可以省去
        // 第二次 sanitize_id.直接 push 避免中间 format! 的额外分配.
        let mut out = String::with_capacity(sanitized_n.len() + 1 + 8);
        out.push_str(&sanitized_n);
        out.push('-');
        out.push_str(&raw[..8]);
        out
    }

    /// 去重 id:同 id 已存在时追加 "-2" / "-3" …
    pub fn unique_id(&self, base: &str) -> SchemaId {
        if !self.schemas.iter().any(|e| e.id == base) {
            return base.to_string();
        }
        let mut i = 2usize;
        loop {
            let cand = format!("{base}-{i}");
            if !self.schemas.iter().any(|e| e.id == cand) {
                return cand;
            }
            i += 1;
        }
    }
}

/// id 仅允许 `[A-Za-z0-9_-]`,把空格和路径分隔符替换成 `-`,去掉首尾 `-_`.
fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    // 找首个非 -/_ 字符位置,作为修剪起点.
    // out 内只有 ASCII,所以 byte 索引 = char 索引.
    let start = out
        .find(|c: char| c != '-' && c != '_')
        .unwrap_or(out.len());
    let end = out
        .rfind(|c: char| c != '-' && c != '_')
        .map(|i| i + 1)
        .unwrap_or(0);
    // 原地 drain + truncate,避免 trim_matches().to_string() 多一次分配.
    let _ = out.drain(..start);
    out.truncate(end);
    if out.is_empty() {
        "schema".to_string()
    } else {
        out
    }
}

/// 解析错误:manifest 反序列化失败 / version 不匹配 / 致命 IO.
/// 每个 variant 都带 `path`,以便错误信息能明确指出是哪个文件出问题
/// (用户机器上可能同时存在多个 manifest 候选).
#[derive(Debug, Clone, Error)]
pub enum ManifestError {
    #[error("manifest ({path}) 版本 {found} 与期望 {expected} 不一致")]
    VersionMismatch {
        found: u32,
        expected: u32,
        path: PathBuf,
    },
    #[error("manifest ({path}) 解析失败:{detail}")]
    Parse { path: PathBuf, detail: String },
    #[error("manifest ({path}) IO 失败:{detail}")]
    Io { path: PathBuf, detail: String },
}

impl ManifestError {
    /// 出错的 manifest 文件路径.
    pub fn path(&self) -> &std::path::Path {
        match self {
            ManifestError::VersionMismatch { path, .. } => path,
            ManifestError::Parse { path, .. } => path,
            ManifestError::Io { path, .. } => path,
        }
    }

    /// 给 UI 用的简短描述(<= 1 行).
    pub fn short(&self) -> String {
        let p = self.path().display().to_string();
        match self {
            ManifestError::VersionMismatch {
                found, expected, ..
            } => {
                format!("manifest ({p}) 版本不匹配:{found} (期望 {expected})")
            }
            ManifestError::Parse { detail, .. } => {
                format!("manifest ({p}) 解析失败:{detail}")
            }
            ManifestError::Io { detail, .. } => {
                format!("manifest ({p}) IO 失败:{detail}")
            }
        }
    }
}

/// 启动期按 id 索引 active sessions 的便利 alias.
pub type SessionMap<V> = IndexMap<SchemaId, V>;

#[cfg(test)]
mod font_config_tests {
    //! `FontConfig` 的 JSON 解析、字段校验、Schema/Manifest 集成.
    use super::*;

    fn parse(raw: &str) -> serde_json::Result<FontConfig> {
        serde_json::from_str(raw)
    }

    #[test]
    fn parses_full_json() {
        let raw = r##"{
            "family": "PingFang SC",
            "style": "italic",
            "weight": 600,
            "path": "/tmp/font.ttf",
            "default_size": 16.0,
            "default_color": "#336699"
        }"##;
        let cfg = parse(raw).expect("full json 应被解析");
        assert_eq!(cfg.family.as_deref(), Some("PingFang SC"));
        assert_eq!(cfg.style, Some(FontStyle::Italic));
        assert_eq!(cfg.weight, Some(600));
        assert_eq!(cfg.path.as_ref().map(|p| p.as_path()), Some(Path::new("/tmp/font.ttf")));
        assert_eq!(cfg.default_size, Some(16.0));
        assert_eq!(cfg.default_color.as_deref(), Some("#336699"));
        assert!(!cfg.is_empty());
    }

    #[test]
    fn parses_partial_json() {
        let cfg = parse(r#"{ "family": "Helvetica" }"#).expect("partial json 应被解析");
        assert_eq!(cfg.family.as_deref(), Some("Helvetica"));
        assert_eq!(cfg.style, None);
        assert_eq!(cfg.weight, None);
        assert_eq!(cfg.path, None);
        assert_eq!(cfg.default_size, None);
        assert_eq!(cfg.default_color, None);
        assert!(!cfg.is_empty());
    }

    #[test]
    fn parses_empty_object() {
        let cfg = parse("{}").expect("空对象应被解析");
        assert!(cfg.is_empty(), "空对象应视为未配置字体");
    }

    #[test]
    fn style_oblique_maps_to_italic() {
        let cfg = parse(r#"{ "style": "oblique" }"#).expect("oblique 应被解析");
        assert_eq!(cfg.style, Some(FontStyle::Oblique));
        use font_kit::properties::Style as S;
        assert_eq!(cfg.style.unwrap().to_kit_style(), S::Italic);
    }

    #[test]
    fn rejects_invalid_weight() {
        // u16 上限 65535;65536 / 负数 / 浮点 都应被 serde 拒绝.
        assert!(parse(r#"{ "weight": 65536 }"#).is_err(), "65536 超出 u16 应失败");
        assert!(parse(r#"{ "weight": -1 }"#).is_err(), "负数应失败");
        assert!(parse(r#"{ "weight": 1.5 }"#).is_err(), "浮点应失败(serde u16 不接受小数)");
        // 合法值 100..=900 应被接受
        assert!(parse(r#"{ "weight": 100 }"#).is_ok());
        assert!(parse(r#"{ "weight": 900 }"#).is_ok());
        assert!(parse(r#"{ "weight": 1000 }"#).is_ok(), "1000 也是合法 u16");
    }

    #[test]
    fn rejects_unknown_style() {
        assert!(parse(r#"{ "style": "wavy" }"#).is_err(), "未知 style 应失败");
    }

    #[test]
    fn label_color_uses_field_then_fallback() {
        let item = ConfigItem::new("k", "l", ConfigType::String, serde_json::json!(""));
        assert_eq!(item.label_color(Some(egui::Color32::RED)), Some(egui::Color32::RED));
        assert_eq!(item.label_color(None), None);
        let item2 = ConfigItem {
            color: Some("red".into()),
            ..item.clone()
        };
        assert_eq!(item2.label_color(Some(egui::Color32::BLUE)), Some(egui::Color32::from_rgb(220, 80, 80)));
    }

    #[test]
    fn schema_with_font_block_roundtrips() {
        let raw = r##"{
            "title": "T",
            "font": { "family": "PingFang SC", "default_size": 14.0 },
            "configs": []
        }"##;
        let s: ConfigSchema = serde_json::from_str(raw).expect("schema 解析");
        let f = s.font.as_ref().expect("font 应被解析");
        assert_eq!(f.family.as_deref(), Some("PingFang SC"));
        assert_eq!(f.default_size, Some(14.0));

        let json = serde_json::to_string(&s).expect("serialize");
        let s2: ConfigSchema = serde_json::from_str(&json).expect("roundtrip deserialize");
        assert_eq!(s, s2);
    }

    #[test]
    fn manifest_with_font_block_roundtrips() {
        let raw = r#"{
            "version": 1,
            "schemas": [],
            "font": { "family": "Helvetica", "default_color": "blue" }
        }"#;
        let m: Manifest = serde_json::from_str(raw).expect("manifest 解析");
        let f = m.font.as_ref().expect("font 应被解析");
        assert_eq!(f.family.as_deref(), Some("Helvetica"));
        assert_eq!(f.default_color.as_deref(), Some("blue"));

        let json = serde_json::to_string(&m).expect("serialize");
        let m2: Manifest = serde_json::from_str(&json).expect("roundtrip deserialize");
        assert_eq!(m, m2);
    }

    #[test]
    fn font_field_is_optional_in_schema_and_manifest() {
        let s: ConfigSchema = serde_json::from_str(r#"{ "configs": [] }"#).unwrap();
        assert!(s.font.is_none());
        let m: Manifest = serde_json::from_str(r#"{ "version": 1, "schemas": [] }"#).unwrap();
        assert!(m.font.is_none());
    }

    #[test]
    fn family_list_splits_comma_separated() {
        // 基本拆分
        let cfg = parse(r#"{ "family": "Helvetica, Arial, sans-serif" }"#).unwrap();
        assert_eq!(
            cfg.family_list(),
            vec!["Helvetica".to_string(), "Arial".to_string(), "sans-serif".to_string()]
        );

        // trim 空白
        let cfg = parse(r#"{ "family": "  Helvetica ,  Arial  ,sans-serif " }"#).unwrap();
        assert_eq!(
            cfg.family_list(),
            vec!["Helvetica".to_string(), "Arial".to_string(), "sans-serif".to_string()]
        );

        // 跳过空段(连续逗号 / 头尾逗号)
        let cfg = parse(r#"{ "family": ",, Helvetica ,, Arial ,," }"#).unwrap();
        assert_eq!(cfg.family_list(), vec!["Helvetica".to_string(), "Arial".to_string()]);

        // 单个 family 不拆分
        let cfg = parse(r#"{ "family": "PingFang SC" }"#).unwrap();
        assert_eq!(cfg.family_list(), vec!["PingFang SC".to_string()]);

        // family 缺失 / 空 → 空 Vec
        let cfg = parse(r#"{}"#).unwrap();
        assert!(cfg.family_list().is_empty());
        let cfg = parse(r#"{ "family": "" }"#).unwrap();
        assert!(cfg.family_list().is_empty());
        let cfg = parse(r#"{ "family": "   " }"#).unwrap();
        assert!(cfg.family_list().is_empty());
        let cfg = parse(r#"{ "family": ", , ," }"#).unwrap();
        assert!(cfg.family_list().is_empty());

        // 含空格的 family 名正确保留
        let cfg = parse(r#"{ "family": "Helvetica Neue, Helvetica" }"#).unwrap();
        assert_eq!(
            cfg.family_list(),
            vec!["Helvetica Neue".to_string(), "Helvetica".to_string()]
        );
    }

    #[test]
    fn family_list_first_family_and_is_empty() {
        // 多 family → first_family 返回第一个
        let cfg = parse(r#"{ "family": "Helvetica Neue, Arial" }"#).unwrap();
        assert_eq!(cfg.first_family().as_deref(), Some("Helvetica Neue"));

        // 单 family
        let cfg = parse(r#"{ "family": "PingFang SC" }"#).unwrap();
        assert_eq!(cfg.first_family().as_deref(), Some("PingFang SC"));

        // 空 → is_empty() 与 first_family() 一致
        let cfg = parse(r#"{}"#).unwrap();
        assert!(cfg.is_empty());
        assert!(cfg.first_family().is_none());

        // 全是空白 → 视为未配置
        let cfg = parse(r#"{ "family": "  , , " }"#).unwrap();
        assert!(cfg.is_empty());
        assert!(cfg.first_family().is_none());

        // 其他字段都为 None,仅 family 有内容 → 非空
        let cfg = parse(r#"{ "family": "X" }"#).unwrap();
        assert!(!cfg.is_empty());
    }

    #[test]
    fn face_field_parses_and_roundtrips() {
        let cfg = parse(r#"{ "face": "Bold Italic" }"#).unwrap();
        assert_eq!(cfg.face.as_deref(), Some("Bold Italic"));
        let json = serde_json::to_string(&cfg).unwrap();
        let cfg2: FontConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(cfg, cfg2);
    }

    #[test]
    fn face_field_is_optional() {
        let cfg = parse(r#"{}"#).unwrap();
        assert!(cfg.face.is_none());
        let s: ConfigSchema = serde_json::from_str(r#"{ "configs": [] }"#).unwrap();
        assert!(s.font.is_none());
    }

    #[test]
    fn is_empty_considers_face() {
        let cfg = parse(r#"{ "face": "Bold" }"#).unwrap();
        assert!(!cfg.is_empty());
        let cfg = parse(r#"{ "face": "" }"#).unwrap();
        assert!(cfg.is_empty());
        let cfg = parse(r#"{ "face": "   " }"#).unwrap();
        assert!(cfg.is_empty());
    }
}

#[cfg(test)]
mod default_schema_sync_tests {
    //! 保证内置回退与示例 schema 的可见核心字段一致.
    //!
    //! post_save 不参与比较,因为 `None` 与 `enabled: false` 都不会执行外部命令.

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
        // ui 字段在 default 中为 None,example 中显式给出 ui 块;
        // 比对 helper 行为以验证二者都是"全部显示"语义.
        assert_eq!(default.ui, None, "default_schema().ui 应为 None");
        for f in [
            |s: &ConfigSchema| crate::schema::ui_hide_open_button(s),
            |s: &ConfigSchema| crate::schema::ui_hide_schema_path(s),
            |s: &ConfigSchema| crate::schema::ui_hide_output_path(s),
            |s: &ConfigSchema| crate::schema::ui_hide_show_in_finder_button(s),
            |s: &ConfigSchema| crate::schema::ui_hide_menu_bar(s),
        ] {
            assert_eq!(f(&default), f(&example), "ui hide 行为不一致");
        }
    }
}

// =============================================================================
// Manifest 单元测试: serde / 派生 id / 去重 / 版本错误
// =============================================================================
#[cfg(test)]
mod manifest_tests {
    use super::*;

    #[test]
    fn manifest_serde_roundtrip() {
        let m = Manifest {
            version: MANIFEST_VERSION,
            schemas: vec![ManifestEntry {
                id: "configen2".into(),
                name: "Configen2 主配置".into(),
                path: PathBuf::from("~/Library/Application Support/Configen/schema.json"),
                icon: None,
            }],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,};
        let raw = serde_json::to_string(&m).unwrap();
        let back: Manifest = serde_json::from_str(&raw).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn manifest_serde_omits_none_icon() {
        let raw = serde_json::to_string(&ManifestEntry {
            id: "x".into(),
            name: "X".into(),
            path: PathBuf::from("/x.json"),
            icon: None,
        })
        .unwrap();
        assert!(!raw.contains("icon"), "None icon 必须 omit: {raw}");
    }

    #[test]
    fn manifest_legacy_missing_version_defaults_to_current() {
        // 老用户写 manifest 但忘了写 version:应当默认当前版本.
        let raw = r#"{"schemas":[]}"#;
        let m: Manifest = serde_json::from_str(raw).unwrap();
        assert_eq!(m.version, MANIFEST_VERSION);
    }

    #[test]
    fn manifest_version_mismatch_detected() {
        let raw = r#"{"version":99,"schemas":[]}"#;
        let m: Result<Manifest, _> = serde_json::from_str(raw);
        // 字段类型对得上 → 反序列化成功;version 语义校验交给 io 层(load_manifest 拒绝).
        assert!(m.is_ok());
        let m = m.unwrap();
        assert_ne!(m.version, MANIFEST_VERSION);
    }

    #[test]
    fn manifest_derive_id_is_stable() {
        let p = PathBuf::from("/some/where/schema.json");
        let a = Manifest::derive_id(&p, Some("Configen 主配置"));
        let b = Manifest::derive_id(&p, Some("Configen 主配置"));
        assert_eq!(a, b, "同路径必须派生稳定 id");
        // 不允许未替换的路径分隔符或空格
        assert!(
            a.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
    }

    #[test]
    fn manifest_derive_id_replaces_unsafe_chars() {
        let p = PathBuf::from("/x.json");
        let id = Manifest::derive_id(&p, Some("hello world/foo"));
        assert!(!id.contains(' '), "空格已被替换: {id}");
        assert!(!id.contains('/'), "斜杠已被替换: {id}");
    }

    #[test]
    fn manifest_unique_id_dedupes() {
        let m = Manifest {
            version: MANIFEST_VERSION,
            schemas: vec![ManifestEntry {
                id: "configen".into(),
                name: "Configen".into(),
                path: PathBuf::from("/a.json"),
                icon: None,
            }],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,};
        assert_eq!(m.unique_id("configen"), "configen-2");
        let m2 = Manifest {
            version: MANIFEST_VERSION,
            schemas: vec![
                m.schemas[0].clone(),
                ManifestEntry {
                    id: "configen-2".into(),
                    name: "Configen 2".into(),
                    path: PathBuf::from("/b.json"),
                    icon: None,
                },
            ],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,};
        assert_eq!(m2.unique_id("configen"), "configen-3");
    }

    #[test]
    fn manifest_next_after_prefers_right() {
        let m = Manifest {
            version: MANIFEST_VERSION,
            schemas: vec![
                ManifestEntry {
                    id: "a".into(),
                    name: "A".into(),
                    path: PathBuf::from("/a.json"),
                    icon: None,
                },
                ManifestEntry {
                    id: "b".into(),
                    name: "B".into(),
                    path: PathBuf::from("/b.json"),
                    icon: None,
                },
                ManifestEntry {
                    id: "c".into(),
                    name: "C".into(),
                    path: PathBuf::from("/c.json"),
                    icon: None,
                },
            ],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,};
        // 关闭 b → 优先切到右侧 c,再回退左侧 a.
        assert_eq!(m.next_after("b").unwrap(), "c");
        assert_eq!(m.next_after("a").unwrap(), "b");
        assert_eq!(m.next_after("c").unwrap(), "b");
        assert!(Manifest::empty().next_after("x").is_none());
    }

    #[test]
    fn manifest_lock_edits_defaults_to_false() {
        let raw = r#"{"version":1,"schemas":[]}"#;
        let m: Manifest = serde_json::from_str(raw).unwrap();
        assert!(
            !m.lock_edits,
            "未指定 lock_edits 时应默认为 false (允许编辑)"
        );
        assert!(m.edits_allowed());
    }

    #[test]
    fn manifest_lock_edits_roundtrips() {
        let m = Manifest {
            version: MANIFEST_VERSION,
            schemas: Vec::new(),
            lock_edits: true,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,
        };
        let raw = serde_json::to_string(&m).unwrap();
        assert!(
            raw.contains("\"lock_edits\":true"),
            "序列化必须含 lock_edits:true: {raw}"
        );
        let back: Manifest = serde_json::from_str(&raw).unwrap();
        assert_eq!(back, m);
        assert!(
            !back.edits_allowed(),
            "lock_edits=true → edits_allowed 应返回 false"
        );
    }

    #[test]
    fn manifest_lock_edits_false_roundtrips() {
        let m = Manifest {
            version: MANIFEST_VERSION,
            schemas: Vec::new(),
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,
        };
        let raw = serde_json::to_string(&m).unwrap();
        // false 也应被序列化出来,确保 round-trip 一致
        let back: Manifest = serde_json::from_str(&raw).unwrap();
        assert_eq!(back, m);
        assert!(back.edits_allowed());
    }

    #[test]
    fn manifest_empty_has_edits_allowed() {
        assert!(
            Manifest::empty().edits_allowed(),
            "空 manifest 默认允许编辑"
        );
    }
}
