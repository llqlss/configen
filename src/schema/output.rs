//! Output 写盘配置 + UI 显隐开关:
//! - [`SaveMode`] / [`ReloadPolicy`] / [`OutputFormat`] / [`OutputConfig`] —
//!   output 写盘策略与路径配置.
//! - [`UiConfig`] — schema 级 UI 显隐开关(隐藏 Open / schema 路径 / 菜单栏等).
//! - 与 output 写入相关的常量、validate 函数后续可在此扩展.
//!
//! 注: ShellCommand / PostSaveConfig / `validate_post_save` 仍留在
//! mod.rs 中(与本模块同源但调用链更长,本轮不拆,以避免 mod.rs 出现空洞).

use super::*;

///
/// - `Auto` (默认):控件变化 → 按 `auto_save_interval_ms` 节流自动写盘
/// - `Manual`:控件变化只在状态栏显示"未应用";需要点 Apply 按钮才写盘
/// - `OnBlur`:文本输入框失焦时立刻写盘;同一输入框内连续打字不写.
///   带 `blocking` 的 save action 在文本输入焦点期间攒住,离开输入框后合并执行一次
///   —— 遮罩的 `ui.disable()` 会清掉刚拿到的焦点,见 `ConfigApp::sync_text_focus`.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SaveMode {
    #[default]
    Auto,
    Manual,
    OnBlur,
}

impl SaveMode {
    /// 是否为"自动"一档(auto / on_blur):改动会自己落盘,不需要点 Apply.
    pub fn is_auto(self) -> bool {
        !matches!(self, Self::Manual)
    }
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
/// 保证对老配置和老 schema 零侵入.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReloadPolicy {
    #[default]
    None,
    OnChange,
}

impl ReloadPolicy {
    /// 认得的写法(与序列化写出的字符串同一份).`validate` 拿它区分"写错"和"写对",
    /// 扫描见 `schema::parse::find_unknown_reload_policy`.
    ///
    /// 反序列化本身是宽容的(认不得照样回退 `None`,不阻塞启动),这份清单**不**
    /// 参与解析 —— 它只用来告诉作者他写的那个串不在里面.
    pub const NAMES: &'static [&'static str] = &["none", "on_change"];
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
        // 与文档"opt-in"语义对齐:出错的配置不应阻塞启动.
        let raw = String::deserialize(d).unwrap_or_default();
        Ok(match raw.as_str() {
            "on_change" => Self::OnChange,
            _ => Self::None,
        })
    }
}

/// 输出文件格式(写盘格式).缺省 = Json,完全向后兼容既有 schema.
///
/// - `Json`:保持历史行为 — 全量 overwrite 写盘,无注释保留语义.
/// - `Toml`:走 toml_edit 的 DocumentMut 做 read-modify-write,
///   保留文件里用户手写的注释 / 空白 / 项顺序 / schema footprint 外的自定义表;
///   null 字段与 heterogeneous array 拒绝并定位到首个非法 item.key.
///
/// 字段值用小写 `"json"` / `"toml"` 字符串;大小写不敏感由 serde 默认行为决定
/// (大写 / 拼错 → 解析失败 → 走顶层 Parse warning,旧 fallback 路径不变).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    #[default]
    Json,
    Toml,
}

impl OutputFormat {
    /// 字符串表示;UI 标签 / 日志用.
    pub fn as_str(self) -> &'static str {
        match self {
            OutputFormat::Json => "json",
            OutputFormat::Toml => "toml",
        }
    }
}

impl std::fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 输出路径 + 保存行为
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OutputConfig {
    /// 默认输出文件路径(绝对路径或相对 schema 所在目录的路径)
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
    /// 输出格式.json / toml.缺省 = Json,与既有行为完全一致.
    /// 详见 [`OutputFormat`].字段缺省 = Json,旧 schema 反序列化零侵入.
    #[serde(default)]
    pub format: OutputFormat,
    /// 是否在每次写盘前把旧文件备份到同目录 `.configen-history/`.
    /// 缺省 false(opt-in):备份会多留 secret 副本,默认不改变既有磁盘行为.
    #[serde(default)]
    pub history: bool,
    /// history 保留份数上限,范围 [1, 1000];缺省 20.
    #[serde(default = "default_history_limit")]
    pub history_limit: usize,
}

fn default_history_limit() -> usize {
    20
}

/// schema 级 UI 显隐开关集合.所有字段缺省 `false`(即"显示"语义).
/// 在 [`ConfigSchema::ui`] 处使用,缺省 `None` 等价于全部 `false`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UiConfig {
    /// **已废弃,不再有任何效果** —— 保留只是为了让老 schema 不撞上"未知键"那条 error.
    ///
    /// 它控制的 File 菜单 "Open" 按钮(运行期另选一个 output 路径)已整条移除:
    /// 那个动作的真实含义是"把写盘目标换到另一个文件",而 output 路径本就该由 schema
    /// 声明,菜单里挑一个文件既不声明什么也留不下来.现在路径只在启动期从
    /// `output.path` / `--output` 读一次.
    /// 于是 `true` 与 `false` 现在的结果完全相同.`validate` 会就此报一条 warning.
    #[serde(default)]
    pub hide_open_button: bool,
    /// 中央面板顶部是否隐藏 "schema: `<path>`" 源码来源行.缺省 false.
    #[serde(default)]
    pub hide_schema_path: bool,
    /// 中央面板顶部是否隐藏 "output: `<path>`" 路径行.缺省 false.
    #[serde(default)]
    pub hide_output_path: bool,
    /// **已废弃,不再有任何效果** —— 保留只是为了让老 schema 不撞上"未知键"那条 error.
    ///
    /// 它控制的 "Show in Finder" 按钮已从中央面板移除,路径改走四处通用的手势:
    /// 双击复制 / `⌘` 双击在文件管理器中定位(见 `app::path_actions`).
    /// 于是 `true` 与 `false` 现在的结果完全相同.`validate` 会就此报一条 warning.
    #[serde(default)]
    pub hide_show_in_finder_button: bool,
    /// 是否隐藏整个顶部菜单栏(File / Edit / View).缺省 false.
    /// 隐藏后快捷键仍然可用(撤销/重做/Apply/重置全部/帮助 仍然响应 Cmd+Z 等);
    /// 用户使用此开关时仍可通过键盘或帮助弹窗触发这些动作.
    #[serde(default)]
    pub hide_menu_bar: bool,
    /// 顶部 tab 标签栏是否被隐藏(manifest 多 session 模式).
    /// legacy 模式无效(tab bar 本来就不渲染).
    /// 隐藏后用户仍可通过左侧 sidebar 激活 schema;
    /// 切换 schema 的 UX 退化到单 schema 体验,适合高级用户的极简面板.
    /// 与 manifest 模式下的"非空 schemas 才渲染"是 AND 关系:
    /// `hide_tab_bar = true` 在 schemas 非空时也强制隐藏整个 top tab bar.
    #[serde(default)]
    pub hide_tab_bar: bool,
    /// 是否在值 ≠ `default` 的字段 label 末尾追加 `*`.缺省 `false` = **关闭**.
    ///
    /// **方向与上面 6 个 `hide_*` 相反**:那些的 `false` 是"显示",本字段的 `false`
    /// 是"不显示".所以它不叫 `hide_modified_marker` —— 那样默认值必须是 `true` 才
    /// 符合"默认关闭",而本结构是 `#[derive(Default)]`,serde 默认值与
    /// `Default::default()` 会给出相反的结果,迟早有人踩.
    ///
    /// 关掉只影响这个 `*`:右键「重置为默认」照常可用(只是少了指向它的视觉线索),
    /// 「只看非默认值」过滤也不受影响 —— 那两处走 `is_at_default`,与本开关无关.
    #[serde(default)]
    pub show_modified_marker: bool,
    /// 是否把界面状态落盘、下次启动恢复.缺省 `false` = **不落盘**.
    ///
    /// 覆盖的是 egui 自己记的那份 `Memory`:各 `ScrollArea` 的滚动位置、分组折叠、
    /// 内部窗口(预览 / 错误历史 / 帮助)的尺寸与位置.原生窗口的尺寸与位置**不在此列**
    /// —— 那由 schema 的 `window.*` 说了算,eframe 那条落盘路径已由
    /// `persist_window: false` 关掉(见 `docs/decisions/0004-window-extensions.md`).
    ///
    /// 缺省**不落盘**是有意的:打开它意味着应用开始往用户目录写文件
    /// (`~/Library/Application Support/Configen/app.ron`),而那该由工作区作者明说.
    /// 这条与上面几个 `hide_*` 的"缺省 = 不加修饰"是同一个方向.
    ///
    /// 多 session 模式下取**当前活动 session** 的 schema;要全工作区统一就写在
    /// `manifest.ui` 里(优先级 `manifest.ui > schema.ui`).
    #[serde(default)]
    pub remember_ui_state: bool,
    /// **界面语言**:`"zh"` / `"en"`,也认 `zh-CN` / `en-US` 这类带地区码的写法
    /// (解析见 [`crate::i18n::Lang::from_code`]).缺省 `None` = 中文.
    ///
    /// **只有 `manifest.ui.language` 会生效.** schema 里写它不报错(免得老文件撞上
    /// "未知键"那条 error),但一个字都不会被读 —— `validate` 会就此报一条 warning.
    ///
    /// 为什么语言不像 `hide_*` 那样按 schema 走:菜单栏是**全局的**,不属于任何
    /// session.若各 schema 各写一门语言,切 tab 时整条菜单栏会跟着跳;而 `hide_*`
    /// 只影响各自 session 内部画什么,没有这个问题.
    ///
    /// 存 `String` 而不是 [`crate::i18n::Lang`]:与本结构里显隐开关一样走"宽松解析 +
    /// 运行期回退",写错的值不该让整个 manifest 反序列化失败(那会把一份小笔误放大成
    /// "工作区打不开").
    #[serde(default)]
    pub language: Option<String>,
}
