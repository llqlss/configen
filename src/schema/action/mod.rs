//! 统一 action 抽象.
//!
//! # 为什么存在这个模块
//!
//! 「调用外部脚本」在历史上是**两套平行的定义**:字段按钮 [`ItemAction`] 与保存钩子
//! [`PostSaveConfig`]。二者只在最底层复用同一个进程执行器,抽象层从未统一 ——
//! `io.rs::item_action_post_save` 就是在运行时把前者**临时翻译**成后者才能跑起来。
//!
//! 本模块把三种来源归一成同一个 [`ActionSpec`]:
//!
//! | 来源 | DSL | 归一化入口 |
//! |---|---|---|
//! | 字段按钮 | `[[configs.actions]]`(旧) / `[actions.<n>] trigger="click"`(新) | [`ActionSpec::from_item_action`] |
//! | 保存钩子 | `[post_save]`(旧) / `[actions.<n>] trigger="save"`(新) | [`ActionSpec::from_post_save`] |
//! | 加载钩子 | `[actions.<n>] trigger="load"`(新) | 反序列化直接得到 |
//!
//! **旧写法一个字段都没改**:`ItemAction` / `PostSaveConfig` / `ShellCommand` 保持原样
//! (三者在测试里有 87 处 struct 字面量,加字段的代价远高于收益),它们作为"别名"
//! 在 parse 阶段被翻译进 [`ActionBook`]。
//!
//! # 职责边界
//!
//! - 本模块是**纯函数 + 纯数据**,不做 IO、不起线程(执行在 `crate::io`)。
//! - 占位符解析在 [`context`],条件求值在 [`when`]。
//! - `super::mod.rs` 仍保留 `ItemAction` / `PostSaveConfig` / `ShellCommand` 的**类型定义**
//!   与 `validate_post_save` / `validate_actions`(公开 API 路径不变),只是它们的
//!   校验骨架改为转调本模块的 [`filter_commands`]。

pub mod context;
pub mod lower;
pub mod when;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::info;
use crate::schema::{
    DEFAULT_POST_SAVE_TIMEOUT_MS, ItemAction, MAX_POST_SAVE_TIMEOUT_MS, PostSaveConfig,
    ShellCommand,
};

pub use context::{ActionContext, CONTEXT_TOKENS};
pub use lower::build_action_book;
pub use when::{ActionWhen, EnvEquals, EnvLookup, WhenEnv, evaluate_action_when, system_env};

/// 重试次数上限(含首次).超过静默回退默认.
pub const MAX_RETRY_ATTEMPTS: u32 = 10;
/// 重试间隔上限(毫秒).超过静默回退默认.
pub const MAX_RETRY_DELAY_MS: u64 = 60_000;

/// action 的触发时机.
///
/// 三种来源在运行时归一为同一套执行模型,差异只在"谁来调 [`ActionSpec`]"
/// 以及反馈走哪条通道。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionTrigger {
    /// 字段旁的按钮(旧 `[[configs.actions]]` / 新 `trigger = "click"`).
    #[default]
    Click,
    /// output 写盘成功后(旧 `[post_save]` / 新 `trigger = "save"`).
    Save,
    /// schema 加载 / 会话启动后一次(新 `trigger = "load"`).
    Load,
}

impl ActionTrigger {
    /// DSL / 日志里用的字符串形态.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Click => "click",
            Self::Save => "save",
            Self::Load => "load",
        }
    }
}

/// 重试退避方式.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetryBackoff {
    /// 固定间隔 [`RetryPolicy::delay_ms`].
    #[default]
    None,
    /// 第 n 次重试等待 `delay_ms * n`.
    Linear,
    /// 第 n 次重试等待 `delay_ms * 2^(n-1)`.
    Exponential,
}

/// 失败重试策略.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryPolicy {
    /// 总尝试次数(含首次).`1` = 不重试.范围 [1, [`MAX_RETRY_ATTEMPTS`]].
    #[serde(default = "default_retry_attempts")]
    pub attempts: u32,
    /// 基准等待间隔(毫秒).默认 0(立即重试).
    #[serde(default)]
    pub delay_ms: u64,
    /// 退避方式.默认固定间隔.
    #[serde(default)]
    pub backoff: RetryBackoff,
}

fn default_retry_attempts() -> u32 {
    1
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            attempts: 1,
            delay_ms: 0,
            backoff: RetryBackoff::None,
        }
    }
}

impl RetryPolicy {
    /// 是否值得重试(超过 1 次).
    pub fn is_enabled(&self) -> bool {
        self.attempts > 1
    }

    /// 第 `attempt`(从 1 开始)次失败之后要等多久.
    pub fn delay_before(&self, next_attempt: u32) -> Duration {
        if self.delay_ms == 0 || next_attempt <= 1 {
            return Duration::ZERO;
        }
        let mul = match self.backoff {
            RetryBackoff::None => 1,
            RetryBackoff::Linear => u64::from(next_attempt - 1),
            // 2^(n-2),n=2 → 1 倍
            RetryBackoff::Exponential => 1u64 << (next_attempt - 2).min(10),
        };
        Duration::from_millis(self.delay_ms.saturating_mul(mul).min(MAX_RETRY_DELAY_MS))
    }
}

/// 一条命令 + 它自己的执行覆盖.
///
/// [`ShellCommand`] 用 `#[serde(flatten)]` 平铺进来,所以 TOML 写法与旧
/// `[[post_save.commands]]` **逐字相同**,新字段只是多出来的可选键。
///
/// 不给 `ShellCommand` 本身加字段是有意的:它在测试里有 39 处 struct 字面量。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionCommand {
    #[serde(flatten)]
    pub shell: ShellCommand,
    /// 单条命令的超时覆盖.`None` → 用 [`ActionPolicy::timeout_ms`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// 单条命令的执行条件.`None` → 无条件.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<ActionWhen>,
    /// 单条命令的重试覆盖.`None` → 用 [`ActionPolicy::retry`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<RetryPolicy>,
}

impl ActionCommand {
    /// 无条件、无覆盖的浅包装(旧写法翻译用).
    pub fn from_shell_command(c: &ShellCommand) -> Self {
        Self {
            shell: c.clone(),
            timeout_ms: None,
            when: None,
            retry: None,
        }
    }
}

/// 跨命令的执行策略.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ActionPolicy {
    /// 默认超时.`None` / 0 / 越界 → [`DEFAULT_POST_SAVE_TIMEOUT_MS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// 某条失败后是否停止后续命令.默认 false(继续跑).
    #[serde(default)]
    pub stop_on_error: bool,
    /// 是否并行跑这批命令.默认 false(顺序执行,历史行为).
    ///
    /// **与 `serial` 互斥**:任一条命令 `serial = true` 时,本字段在 parse 阶段被强制
    /// 回 false 并 `info!` 警告 —— serial 的整批 job 已经在一个专用 worker 里顺序消费,
    /// 批内再并行会与"同一命令同一时刻只有一个实例"的承诺冲突。
    #[serde(default)]
    pub parallel: bool,
    /// 整批的执行条件.`None` → 无条件.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<ActionWhen>,
    /// 默认重试策略.`None` → 每条只跑一次.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<RetryPolicy>,
    /// 注入的环境变量(叠加在父进程环境之上).空 = 不注入.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// 工作目录.`None` → 继承 Configen 进程 cwd.支持占位符(如 `"${output_dir}"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathBuf>,
    /// 写入子进程 stdin 的内容(写完即关闭).`None` → 不重定向 stdin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdin: Option<String>,
}

/// 执行反馈(文案 / 二次确认).
///
/// 是 [`ItemAction`] 的 `pending_*` / `success_*` / `confirm*` 与
/// [`PostSaveConfig`] 的 `blocking_*` 之外的并集 —— 后者单独放
/// [`ActionSpec::blocking`],因为它只在 Save 触发时有意义。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ActionFeedback {
    /// 触发瞬间的 toast 文案;`None` → `"正在执行: <label>"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_text: Option<String>,
    /// 触发瞬间 toast 背景色;`None` → `DEFAULT_PENDING_BACKGROUND`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_background: Option<String>,
    /// 全部成功后的 toast 文案;`None` → `"已完成: <label>"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub success_text: Option<String>,
    /// 全部成功后 toast 背景色;`None` → `DEFAULT_SUCCESS_BACKGROUND`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub success_background: Option<String>,
}

/// 按钮外观(只有 [`ActionTrigger::Click`] 用).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ActionButton {
    /// 按钮文字字号(pt).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
    /// 按钮文字色(hex / named color).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// 按钮填充色(hex / named color).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// `"left"` / `"right"`;`None` / 非法值 → 右侧(与
    /// [`crate::schema::ConfigItem::actions_align`] 同语义).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
}

impl ActionButton {
    /// 解析后的强类型对齐方式.
    pub fn align_kind(&self) -> crate::schema::ActionAlignKind {
        match self
            .align
            .as_deref()
            .map(str::trim)
            .map(str::to_ascii_lowercase)
        {
            Some(ref s) if s == "left" => crate::schema::ActionAlignKind::Left,
            _ => crate::schema::ActionAlignKind::Right,
        }
    }
}

/// 执行期间的全屏遮罩(只有 [`ActionTrigger::Save`] 用).
///
/// 存在 `Some(_)` 即等价于旧的 `PostSaveConfig.blocking = true`。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BlockingOverlay {
    /// 居中提示文案;`None` → `"正在执行保存后命令…"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// 提示背景色;`None` → 无背景.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// 提示文字色;`None` → 主题前景色.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// 提示字号(像素);`None` → 主题默认.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
}

/// 统一后的 action 规格.三种来源全部归一到这里。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionSpec {
    /// 稳定名字.DSL 里是 `[actions.<name>]` 的表名;旧写法由 parse 阶段合成。
    ///
    /// 用于日志 origin 标签(`action:<name>`)与执行历史分组,**不参与 DSL 反序列化**
    /// (由 map key 注入,见 [`validate_action_book`])。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// 触发时机.
    #[serde(default)]
    pub trigger: ActionTrigger,
    /// 展示名.Click 触发时同时是按钮文字。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Click 专用的归属字段 key.Save / Load 触发为 None。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// 该 Click action 在目标 `item.actions` 里的下标.由 parse 阶段回填,
    /// 运行时用它把"用户点的第几个按钮"映射回这份 spec。
    #[serde(skip)]
    pub button_index: Option<usize>,
    /// 触发前是否弹模态二次确认.默认 false(点击立即执行).
    ///
    /// 放在 spec 顶层而**不是** [`ActionFeedback`] 里:`confirm` 控制的是
    /// "执行前要不要拦一下"(控制流),而 `pending_*` / `success_*` 是
    /// "执行中/执行后的状态文案"(反馈)。语义不同,不混在一个表里。
    #[serde(default)]
    pub confirm: bool,
    /// 确认弹窗提示文本;`None` → `"确认要执行: <label> 吗?"`.
    /// 推荐用一句话说明这个操作的**后果**,而不是"是否要执行?".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm_message: Option<String>,
    /// 命令列表(parse 阶段已过滤空 command).
    #[serde(default)]
    pub commands: Vec<ActionCommand>,
    /// 执行策略.`#[serde(flatten)]` 让 DSL 写成平铺形态:
    /// `[actions.x]` 下直接写 `timeout_ms` / `stop_on_error` / `parallel` /
    /// `cwd` / `stdin`,子表写 `[actions.x.env]` / `[actions.x.when]` /
    /// `[actions.x.retry]`。
    #[serde(flatten)]
    pub policy: ActionPolicy,
    /// 反馈文案 / 二次确认.
    ///
    /// `#[serde(flatten)]` 让这些键**平铺在 `[actions.x]` 下**:`pending_text` /
    /// `success_text` / `size` / `color` / `background` / `align` 的写法与旧
    /// `[[configs.actions]]` 逐字相同,所以一块旧按钮配置改个 `trigger` / `item`
    /// 就是等价的新写法,不需要重新分组。
    #[serde(flatten)]
    pub feedback: ActionFeedback,
    /// 按钮外观.
    #[serde(flatten)]
    pub button: ActionButton,
    /// `Some(_)` → 本次触发期间禁用整个界面.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocking: Option<BlockingOverlay>,
    /// 缺省启用.`false` 时 parse 阶段直接丢弃
    /// (与 `[post_save] enabled = false` 对齐).
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

/// 校验 / 归一化后的 action 注册表.名字 → spec。
///
/// 用 newtype 而不是 `type ActionBook = BTreeMap<..>`:后者是类型别名,
/// Rust 的孤儿规则不允许给它写 inherent `impl`(查询辅助方法就落不下来)。
/// `Deref` 到 `BTreeMap` 让 `iter()` / `values()` / 下标访问照常可用,
/// `#[serde(transparent)]` 保证 TOML / JSON 形态就是一个普通表。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ActionBook(pub BTreeMap<String, ActionSpec>);

impl std::ops::Deref for ActionBook {
    type Target = BTreeMap<String, ActionSpec>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for ActionBook {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl FromIterator<(String, ActionSpec)> for ActionBook {
    fn from_iter<T: IntoIterator<Item = (String, ActionSpec)>>(iter: T) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for ActionBook {
    type Item = (String, ActionSpec);
    type IntoIter = std::collections::btree_map::IntoIter<String, ActionSpec>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// 占位符替换 + 条件过滤之后、准备交给执行器的一条命令。
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedCommand {
    /// 已完成 `${...}` 替换的命令.
    pub shell: ShellCommand,
    /// 本条命令的生效超时.
    pub timeout: Duration,
    /// 本条命令的生效重试策略.
    pub retry: RetryPolicy,
    /// 被 `when` 过滤掉 → true.执行器跳过它并在结果里记一条 skipped。
    pub skipped: bool,
}

/// 一次触发的完整执行计划。
///
/// UI 线程构造(那一刻的 `AppState` / output 路径都在这里被读掉),然后 move 进
/// 后台线程。执行层只认这个结构 —— 它不依赖 `ActionSpec` / `AppState`,
/// 因此 retry / parallel / env / cwd / stdin 全部可独立单测。
#[derive(Debug, Clone, PartialEq)]
pub struct ActionPlan {
    /// 日志与错误历史里的来源标签.见 [`ActionSpec::plan`] 的合成规则。
    pub origin: String,
    /// 注册表里的稳定名(`[actions.<name>]` 的表名)。
    pub action_name: String,
    /// 展示名.非 None 时执行成功会弹"已完成: <label>"。
    pub label: Option<String>,
    pub success_text: Option<String>,
    pub success_background: Option<String>,
    /// 已完成替换与 `when` 过滤的命令列表。
    pub commands: Vec<ResolvedCommand>,
    /// 批内并行.与 `serial_key` 同时存在时以 `serial_key` 优先。
    pub parallel: bool,
    pub stop_on_error: bool,
    pub cwd: Option<PathBuf>,
    pub env: BTreeMap<String, String>,
    pub stdin: Option<String>,
    /// 第一条 `serial: true` 命令的 `command` 字符串;`None` → 不走串行 worker。
    pub serial_key: Option<String>,
}

impl ActionPlan {
    /// 什么都不跑的空计划.
    ///
    /// 用在"未启用 / 命令为空时仍要回一条 summary"的场景:UI 端的
    /// `post_save_task_pending` 只有收到 summary 才会拉回 false,少回一条
    /// 就会让 `blocking = true` 的 session 永久锁死.
    pub fn empty(origin: String) -> Self {
        Self {
            origin,
            action_name: String::new(),
            label: None,
            success_text: None,
            success_background: None,
            commands: Vec::new(),
            parallel: false,
            stop_on_error: false,
            cwd: None,
            env: BTreeMap::new(),
            stdin: None,
            serial_key: None,
        }
    }

    /// 有没有至少一条真正要跑的命令(全被 `when` 跳过 → false)。
    /// 调用方据此决定"要不要起后台线程 / 要不要弹 pending 提示"。
    pub fn has_runnable(&self) -> bool {
        self.commands.iter().any(|c| !c.skipped)
    }

    /// 计划里的命令总数(含被跳过的)。
    pub fn total(&self) -> usize {
        self.commands.len()
    }
}

impl ActionSpec {
    /// 旧 [`ItemAction`] → [`ActionSpec`].
    ///
    /// `idx` 只用于生成稳定的 `name`。`item` / `button_index` 由 parse 阶段的
    /// 降级 pass 回填(那儿才知道它挂在哪个字段上)。
    pub fn from_item_action(action: &ItemAction, idx: usize) -> Self {
        Self {
            name: format!("click:{idx}"),
            trigger: ActionTrigger::Click,
            label: Some(action.label.clone()),
            item: None,
            button_index: Some(idx),
            confirm: action.confirm,
            confirm_message: action.confirm_message.clone(),
            commands: action
                .commands
                .iter()
                .map(ActionCommand::from_shell_command)
                .collect(),
            policy: ActionPolicy {
                timeout_ms: action.timeout_ms,
                stop_on_error: action.stop_on_error,
                ..ActionPolicy::default()
            },
            feedback: ActionFeedback {
                pending_text: action.pending_text.clone(),
                pending_background: action.pending_background.clone(),
                success_text: action.success_text.clone(),
                success_background: action.success_background.clone(),
            },
            button: ActionButton {
                size: action.size,
                color: action.color.clone(),
                background: action.background.clone(),
                align: None,
            },
            blocking: None,
            enabled: true,
        }
    }

    /// 旧 [`PostSaveConfig`] → [`ActionSpec`].
    ///
    /// `None` 表示"没有东西可跑":未启用、或过滤后命令为空。这一处判断同时收敛了
    /// 散落在 `io.rs` / `app/session.rs` 的四份 `enabled && !commands.is_empty()`。
    pub fn from_post_save(cfg: &PostSaveConfig) -> Option<Self> {
        if !cfg.enabled {
            return None;
        }
        let commands: Vec<ActionCommand> = cfg
            .commands
            .iter()
            .filter(|c| !c.command.trim().is_empty())
            .map(ActionCommand::from_shell_command)
            .collect();
        if commands.is_empty() {
            return None;
        }
        Some(Self {
            name: "post_save".to_string(),
            trigger: ActionTrigger::Save,
            label: None,
            item: None,
            button_index: None,
            confirm: false,
            confirm_message: None,
            commands,
            policy: ActionPolicy {
                timeout_ms: cfg.timeout_ms,
                stop_on_error: cfg.stop_on_error,
                ..ActionPolicy::default()
            },
            feedback: ActionFeedback::default(),
            button: ActionButton::default(),
            blocking: cfg.blocking.then(|| BlockingOverlay {
                text: cfg.blocking_text.clone(),
                background: cfg.blocking_background.clone(),
                color: cfg.blocking_color.clone(),
                size: cfg.blocking_size,
            }),
            enabled: true,
        })
    }

    /// 可选 → 这条 action 现在能不能跑。
    pub fn is_runnable(&self) -> bool {
        self.enabled && !self.commands.is_empty()
    }

    /// 本条命令的生效超时:单条覆盖优先,其次整批,最后默认。
    pub fn timeout_for(&self, cmd: &ActionCommand) -> Duration {
        let ms = cmd.timeout_ms.or(self.policy.timeout_ms);
        let ms = match ms {
            Some(n) if (1..=MAX_POST_SAVE_TIMEOUT_MS).contains(&n) => n,
            _ => DEFAULT_POST_SAVE_TIMEOUT_MS,
        };
        Duration::from_millis(ms)
    }

    /// 本条命令的生效重试策略:单条覆盖优先,其次整批,最后"不重试"。
    pub fn retry_for(&self, cmd: &ActionCommand) -> RetryPolicy {
        cmd.retry
            .clone()
            .or_else(|| self.policy.retry.clone())
            .unwrap_or_default()
    }

    /// 第一条 `serial: true` 命令的 `command` 字符串。
    ///
    /// 与历史上 `io.rs` 的 worker key 选取规则逐位相同:相同 `command` 字符串的
    /// 所有触发跨 post_save / ItemAction 共享同一个串行 worker。
    pub fn serial_key(&self) -> Option<String> {
        self.commands
            .iter()
            .find(|c| c.shell.serial)
            .map(|c| c.shell.command.clone())
    }

    /// 是否含 `serial` 命令(parse 阶段用来和 `parallel` 互斥).
    pub fn has_serial_command(&self) -> bool {
        self.commands.iter().any(|c| c.shell.serial)
    }

    /// 解析成可执行命令列表:占位符替换 + 逐条 `when` 过滤。
    ///
    /// `cwd` / `env` 的值**自身**也过一遍占位符,所以
    /// `cwd = "${output_dir}"` / `env.X = "${item_value}"` 都成立。
    pub fn resolve_commands(
        &self,
        ctx: &ActionContext,
        env_ctx: &WhenEnv<'_>,
    ) -> Vec<ResolvedCommand> {
        // 相对路径的基准就是本 action 的 cwd(已解析占位符);没写 cwd 时按进程 cwd 解释.
        let base = self.resolve_cwd(ctx);
        let env_ctx = match base.as_deref() {
            Some(b) => env_ctx.with_base(Some(b)),
            None => *env_ctx,
        };
        self.commands
            .iter()
            .map(|cmd| {
                let skipped = !evaluate_action_when(cmd.when.as_ref(), ctx, &env_ctx);
                ResolvedCommand {
                    shell: ctx.resolve_shell_command(&cmd.shell),
                    timeout: self.timeout_for(cmd),
                    retry: self.retry_for(cmd),
                    skipped,
                }
            })
            .collect()
    }

    /// 解析后的工作目录(已替换占位符).
    pub fn resolve_cwd(&self, ctx: &ActionContext) -> Option<PathBuf> {
        self.policy
            .cwd
            .as_ref()
            .map(|p| PathBuf::from(ctx.resolve(&p.to_string_lossy())))
    }

    /// 解析后的环境变量(已替换占位符).
    pub fn resolve_env(&self, ctx: &ActionContext) -> BTreeMap<String, String> {
        self.policy
            .env
            .iter()
            .map(|(k, v)| (k.clone(), ctx.resolve(v)))
            .collect()
    }

    /// 解析后的 stdin(已替换占位符).
    pub fn resolve_stdin(&self, ctx: &ActionContext) -> Option<String> {
        self.policy.stdin.as_deref().map(|s| ctx.resolve(s))
    }

    /// 在 UI 线程把这份 spec 冻结成可执行的 [`ActionPlan`]。
    ///
    /// 这一步做完之后,执行层不再需要 `AppState` / `Schema` —— `when` 的求值、
    /// 占位符替换、env / cwd / stdin 的解析全部在触发那一刻完成。
    pub fn plan(&self, ctx: &ActionContext, env_ctx: &WhenEnv<'_>) -> ActionPlan {
        ActionPlan {
            origin: self.origin(),
            action_name: self.name.clone(),
            // 只有按钮触发会在成功时弹"已完成: <label>";保存钩子保持静默。
            label: (self.trigger == ActionTrigger::Click)
                .then(|| self.label.clone())
                .flatten(),
            // 按钮触发的成功反馈有专属默认值(文案 + 中绿底色),与通用 Save 成功的
            // 深绿区分。缺省值必须在 schema 层补齐 —— UI 只按 summary 里拿到的值画,
            // 拿不到就退回通用成功样式,视觉上是个回归。
            success_text: match self.trigger {
                ActionTrigger::Click => Some(crate::schema::trimmed_or_default(
                    self.feedback.success_text.as_deref(),
                    || format!("已完成: {}", self.label.clone().unwrap_or_default()),
                )),
                _ => self.feedback.success_text.clone(),
            },
            success_background: match self.trigger {
                ActionTrigger::Click => Some(crate::schema::trimmed_or_default(
                    self.feedback.success_background.as_deref(),
                    || crate::schema::DEFAULT_SUCCESS_BACKGROUND.to_string(),
                )),
                _ => self.feedback.success_background.clone(),
            },
            commands: self.resolve_commands(ctx, env_ctx),
            parallel: self.policy.parallel,
            stop_on_error: self.policy.stop_on_error,
            cwd: self.resolve_cwd(ctx),
            env: self.resolve_env(ctx),
            stdin: self.resolve_stdin(ctx),
            serial_key: self.serial_key(),
        }
    }

    /// 日志 / 错误历史里的来源标签。
    ///
    /// 保持与历史标签逐字一致,老用户的日志与错误历史不会因为这次重构而变样:
    /// - 旧 `[post_save]` → `"post_save"`
    /// - 字段按钮(新旧都一样)→ `"action:<item_key>.<label>"`
    /// - 具名的新写法 → `"action:<name>"`
    pub fn origin(&self) -> String {
        if self.trigger == ActionTrigger::Save && self.name == "post_save" {
            return "post_save".to_string();
        }
        match (self.item.as_deref(), self.label.as_deref()) {
            (Some(key), Some(label)) if self.trigger == ActionTrigger::Click => {
                format!("action:{key}.{label}")
            }
            _ => format!("action:{}", self.name),
        }
    }

    /// 降级回 [`PostSaveConfig`],供历史兼容壳使用。
    ///
    /// **有损**:`env` / `cwd` / `stdin` / `retry` / `when` / `parallel` 在
    /// `PostSaveConfig` 里没有对应字段,会被丢弃。只给"继续支持旧签名"的兼容壳用,
    /// 新代码一律走 [`crate::io::spawn_action`]。
    pub fn to_post_save_config(&self) -> PostSaveConfig {
        PostSaveConfig {
            enabled: true,
            commands: self.commands.iter().map(|c| c.shell.clone()).collect(),
            timeout_ms: Some(self.default_timeout_ms()),
            stop_on_error: self.policy.stop_on_error,
            blocking: self.blocking.is_some(),
            blocking_text: self.blocking.as_ref().and_then(|b| b.text.clone()),
            blocking_background: self.blocking.as_ref().and_then(|b| b.background.clone()),
            blocking_color: self.blocking.as_ref().and_then(|b| b.color.clone()),
            blocking_size: self.blocking.as_ref().and_then(|b| b.size),
        }
    }

    /// 整批默认超时的毫秒形态(已归一化).
    pub fn default_timeout_ms(&self) -> u64 {
        match self.policy.timeout_ms {
            Some(n) if (1..=MAX_POST_SAVE_TIMEOUT_MS).contains(&n) => n,
            _ => DEFAULT_POST_SAVE_TIMEOUT_MS,
        }
    }

    /// 降级回 [`ItemAction`](parse 阶段把 DSL 的 click action 变成可渲染的按钮).
    ///
    /// `None` → 缺 `label`(按钮必须有文字).
    pub fn to_item_action(&self) -> Option<ItemAction> {
        let label = self.label.clone()?;
        Some(ItemAction {
            label,
            size: self.button.size,
            color: self.button.color.clone(),
            background: self.button.background.clone(),
            timeout_ms: Some(self.default_timeout_ms()),
            stop_on_error: self.policy.stop_on_error,
            pending_text: self.feedback.pending_text.clone(),
            pending_background: self.feedback.pending_background.clone(),
            success_text: self.feedback.success_text.clone(),
            success_background: self.feedback.success_background.clone(),
            confirm: self.confirm,
            confirm_message: self.confirm_message.clone(),
            commands: self.commands.iter().map(|c| c.shell.clone()).collect(),
        })
    }
}

impl ActionBook {
    /// 按触发时机取所有可跑的 spec,保持稳定顺序。
    ///
    /// - `Click` / `Load`:按 `name` 排序(BTreeMap 天然序)—— 调用方应改用
    ///   [`ActionBook::click_specs`] 按按钮下标取,别用这个。
    /// - `Save`:`post_save`(旧写法)排在同名新写法之后,保证老用户既有行为顺序。
    pub fn specs_for(&self, trigger: ActionTrigger) -> Vec<&ActionSpec> {
        self.values()
            .filter(|s| s.trigger == trigger && s.is_runnable())
            .collect()
    }

    /// 某个字段上的按钮 spec,按 `button_index` 升序 —— 与 `item.actions` 下标一一对应。
    pub fn click_specs(&self, item_key: &str) -> Vec<&ActionSpec> {
        let mut out: Vec<&ActionSpec> = self
            .values()
            .filter(|s| {
                s.trigger == ActionTrigger::Click
                    && s.item.as_deref() == Some(item_key)
                    && s.is_runnable()
            })
            .collect();
        out.sort_by_key(|s| s.button_index.unwrap_or(usize::MAX));
        out
    }
}

/// 过滤掉 `command` 为空白(trim 后)的命令。
///
/// `validate_post_save` / `validate_actions` / [`validate_action_book`] 共用同一份
/// 规则 —— 这是三者校验骨架里唯一有实质内容的一步,其余都是 clamp 重建。
pub fn filter_commands(commands: Vec<ShellCommand>) -> Vec<ShellCommand> {
    commands
        .into_iter()
        .filter(|c| !c.command.trim().is_empty())
        .collect()
}

/// 归一化重试策略:越界值静默回退默认。
pub fn normalize_retry(r: Option<RetryPolicy>) -> Option<RetryPolicy> {
    let mut r = r?;
    if r.attempts == 0 || r.attempts > MAX_RETRY_ATTEMPTS {
        r.attempts = 1;
    }
    if r.delay_ms > MAX_RETRY_DELAY_MS {
        r.delay_ms = 0;
    }
    Some(r)
}

/// 校验 / 归一化一整本 action 注册表(DSL 来源)。
///
/// - `name` 由 map key 注入(DSL 里不写 `name`).
/// - 空 `label` 的 Click action、空命令列表的 action → 整条丢弃。
/// - `timeout_ms` / `retry` 越界 → 静默回退默认。
/// - `parallel = true` 且含 `serial` 命令 → 强制回 false + `info!` 警告。
/// - `enabled = false` → 丢弃(与 `[post_save] enabled = false` 对齐)。
pub fn validate_action_book(book: Option<ActionBook>) -> Option<ActionBook> {
    let book = book?;
    let mut out: ActionBook = ActionBook::default();
    for (name, mut spec) in book {
        if !spec.enabled {
            continue;
        }
        spec.name = name.clone();
        spec.commands = spec
            .commands
            .into_iter()
            .filter_map(|mut c| {
                if c.shell.command.trim().is_empty() {
                    return None;
                }
                c.shell.command = c.shell.command.trim().to_string();
                c.timeout_ms = Some(normalize_timeout_ms(
                    c.timeout_ms,
                    DEFAULT_POST_SAVE_TIMEOUT_MS,
                    MAX_POST_SAVE_TIMEOUT_MS,
                ));
                c.retry = normalize_retry(c.retry);
                Some(c)
            })
            .collect();
        if spec.commands.is_empty() {
            info!("丢弃无命令的 action: name={name:?}");
            continue;
        }
        if spec.trigger == ActionTrigger::Click
            && spec.label.as_deref().unwrap_or("").trim().is_empty()
        {
            info!("丢弃无 label 的 click action: name={name:?}");
            continue;
        }
        spec.policy.timeout_ms = Some(normalize_timeout_ms(
            spec.policy.timeout_ms,
            DEFAULT_POST_SAVE_TIMEOUT_MS,
            MAX_POST_SAVE_TIMEOUT_MS,
        ));
        spec.policy.retry = normalize_retry(spec.policy.retry);
        if spec.policy.parallel && spec.has_serial_command() {
            info!(
                "action {name:?} 同时声明 parallel=true 与 serial 命令,serial 优先:\
                 parallel 已强制回 false(serial 保证同一命令同一时刻只有一个实例)"
            );
            spec.policy.parallel = false;
        }
        out.insert(name, spec);
    }
    if out.is_empty() { None } else { Some(out) }
}

/// 把 `Option<u64>` 归一化:None / 0 / > max 都视作"非法",返回 `default`;
/// 1..=max 范围原样返回.
///
/// 与 `super::normalize_timeout_ms` 同语义 —— 后者是 `schema::mod` 内的私有版本,
/// 只能在同文件内用;本模块需要一个自己的副本。
fn normalize_timeout_ms(ms: Option<u64>, default: u64, max: u64) -> u64 {
    match ms {
        Some(n) if (1..=max).contains(&n) => n,
        _ => default,
    }
}
