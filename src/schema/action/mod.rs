//! 统一 action 抽象.
//!
//! # 为什么存在这个模块
//!
//! 「调用外部脚本」在历史上是**两套平行的定义**:字段按钮 [`ItemAction`] 与保存钩子
//! [`PostSaveConfig`]。二者只在最底层复用同一个进程执行器,抽象层从未统一 ——
//! 当时要靠 `io.rs` 里一个翻译函数在运行时把前者临时转成后者才能跑起来。
//! (该翻译函数与另一套同步执行路径已随本模块落地一并删除,现在只剩一条路径。)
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
    ShellCommand, normalize_timeout_ms,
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

/// 一条 action 这次不跑的原因。见 [`ActionSpec::skip_reason`]。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionSkip {
    /// 未启用,或命令列表为空。
    NotRunnable,
    /// action 级 `when` 不成立。
    ActionWhenFalse,
    /// 每条命令的 `when` 都不成立。
    AllCommandsSkipped,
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
///
/// 这里**没有** `align`:按钮的水平位置是**字段级**属性
/// ([`crate::schema::ConfigItem::actions_align`]),egui 的一行布局无法让同一字段上
/// 的按钮各自左右分开.降级成 [`ItemAction`] 时本结构只提供 size / color /
/// background 三项,对齐方式由所在字段决定。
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
    /// 用于日志 origin 标签(`action:<name>`),**不参与 DSL 反序列化**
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
    /// 本条命令自身的生效 `when`(policy 级的并入 command 之前求值的那份)。
    /// 跳过诊断用:执行器据此在 `info!` 里报出引用到的环境变量名。
    pub when: Option<ActionWhen>,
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
    /// 展示名.非 None 时执行成功会弹"已完成: `<label>`"。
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
    /// 这份计划来自 `trigger = "save"` 且声明了 `blocking` 块.
    ///
    /// UI 的阻塞遮罩只认这一种在飞计划;字段按钮的普通 click action 不该把
    /// 整个界面锁住(它只是"正在上传"之类,不是保存钩子)。
    pub blocking_save: bool,
    /// Click 触发字段是 `secret: true` 时,这里存其字符串值;执行器在写日志 /
    /// 错误历史 / 成功回执前把它替换成掩码.命令本身仍用真实值执行.
    pub redact_value: Option<String>,
}

impl ActionPlan {
    /// 什么都不跑的空计划.
    ///
    /// 用在"未启用 / 命令为空时仍要回一条 summary"的场景:UI 端的
    /// `post_save_in_flight` 只有收到 summary 才会归零,少回一条
    /// 就会让 `blocking = true` 的 session 永久锁死.
    pub fn empty(origin: String) -> Self {
        Self {
            origin,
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
            blocking_save: false,
            redact_value: None,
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

/// 单条命令是否被自己的 `when` 过滤掉。
///
/// [`ActionSpec::resolve_commands`] 与 [`ActionSpec::skip_reason`] 共用这一份判断,
/// 避免「运行时跳过了、测试却算触发」这种两处漂移。
fn command_skipped(cmd: &ActionCommand, ctx: &ActionContext, env_ctx: &WhenEnv<'_>) -> bool {
    !evaluate_action_when(cmd.when.as_ref(), ctx, env_ctx)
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

    /// 这条 action 这次会不会真的跑:返回 `None` = 会跑,`Some(_)` = 不会跑及原因。
    ///
    /// 判定与运行时的 `SchemaSession::plan_for` 语义一致:
    /// 1. 未启用 / 没有命令;
    /// 2. action 级 `when` 不成立;
    /// 3. 所有命令的 `when` 都不成立。
    ///
    /// 运行时为了不把命令级 `when` 求值两次,先调 [`Self::pre_command_skip_reason`]
    /// 处理 1/2,再用 `ActionPlan::has_runnable` 处理 3;结果与本方法相同。
    ///
    /// 调用方负责把 `env_ctx.base` 设成本次触发时相对路径的基准
    /// (运行时是 action cwd;`configen test` 是案例文件目录)。
    /// 本方法不解析 cwd,也不访问真实环境 —— `env` 由 `env_ctx` 注入。
    pub fn skip_reason(&self, ctx: &ActionContext, env_ctx: &WhenEnv<'_>) -> Option<ActionSkip> {
        if let Some(reason) = self.pre_command_skip_reason(ctx, env_ctx) {
            return Some(reason);
        }
        if self
            .commands
            .iter()
            .all(|cmd| command_skipped(cmd, ctx, env_ctx))
        {
            return Some(ActionSkip::AllCommandsSkipped);
        }
        None
    }

    /// 只检查 action 级门(启用/命令非空 + action `when`),不逐条求命令 `when`.
    ///
    /// 运行时 `plan_for` 用它排除明显不可触发的 action,再由
    /// [`ActionPlan::has_runnable`] 判断命令级 `when`.这样 `file_exists` 这类
    /// 外部条件在一次触发里只求值一次,不会出现「第一遍通过、第二遍文件消失」
    /// 导致空计划被当成触发成功.
    pub(crate) fn pre_command_skip_reason(
        &self,
        ctx: &ActionContext,
        env_ctx: &WhenEnv<'_>,
    ) -> Option<ActionSkip> {
        if !self.is_runnable() {
            return Some(ActionSkip::NotRunnable);
        }
        if !evaluate_action_when(self.policy.when.as_ref(), ctx, env_ctx) {
            return Some(ActionSkip::ActionWhenFalse);
        }
        None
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
            .map(|cmd| ResolvedCommand {
                shell: ctx.resolve_shell_command(&cmd.shell),
                timeout: self.timeout_for(cmd),
                retry: self.retry_for(cmd),
                skipped: command_skipped(cmd, ctx, &env_ctx),
                when: cmd.when.clone(),
            })
            .collect()
    }

    /// 解析后的工作目录(已替换占位符).
    pub fn resolve_cwd(&self, ctx: &ActionContext) -> Option<PathBuf> {
        self.policy.cwd.as_ref().map(|p| {
            // 执行层不走 shell,`~/...` 不会被替我们展开;doctor 会先展开再检查,
            // 两边必须同语义,否则诊断通过、真正执行却找不到目录。
            crate::schema::expand_tilde(&PathBuf::from(ctx.resolve(&p.to_string_lossy())))
        })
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
    pub fn plan(
        &self,
        ctx: &ActionContext,
        env_ctx: &WhenEnv<'_>,
        lang: crate::i18n::Lang,
    ) -> ActionPlan {
        ActionPlan {
            origin: self.origin(),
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
                    || {
                        crate::i18n::t_fmt(
                            lang,
                            "action.done",
                            &[("label", self.label.clone().unwrap_or_default().as_str())],
                        )
                    },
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
            // 只有保存钩子 + 声明了 blocking 的计划才该锁界面。字段按钮的
            // click action 走同一个在飞计数,不能把整个 UI 一起禁掉。
            blocking_save: self.trigger == ActionTrigger::Save && self.blocking.is_some(),
            redact_value: if ctx.item_secret && ctx.item_value.is_some() {
                let value = ctx.token("item_value").unwrap_or_default();
                (!value.is_empty()).then_some(value)
            } else {
                None
            },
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

/// 过滤掉 `command` 为空白(trim 后)的命令,并去掉首尾空白。
///
/// `validate_post_save` / `validate_actions` / [`validate_action_book`] 共用同一份
/// 规则 —— 这是三者校验骨架里唯一有实质内容的一步,其余都是 clamp 重建。
///
/// trim 是**行为修正**,不只是清理:`Command::new(" echo ")` 会 ENOENT,而 DSL
/// 侧 [`validate_action_book`] 一直 trim —— 不在这里统一,同一条命令换个写法
/// 就从一个能跑变成另一个跑不起来,lint 还一个字不说。
pub fn filter_commands(commands: Vec<ShellCommand>) -> Vec<ShellCommand> {
    commands
        .into_iter()
        .filter_map(|mut c| {
            let command = c.command.trim();
            if command.is_empty() {
                return None;
            }
            c.command = command.to_string();
            Some(c)
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(json: &str) -> ActionSpec {
        serde_json::from_str(json).expect("valid action spec")
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn skip_reason_distinguishes_each_gate() {
        let ctx = ActionContext::default();
        let env_ctx = WhenEnv::without_state().with_env(&no_env);

        assert_eq!(
            spec(r#"{"trigger":"load","commands":[{"command":"echo ok"}]}"#)
                .skip_reason(&ctx, &env_ctx),
            None
        );

        assert_eq!(
            spec(r#"{"trigger":"load","commands":[]}"#).skip_reason(&ctx, &env_ctx),
            Some(ActionSkip::NotRunnable)
        );

        assert_eq!(
            spec(
                r#"{"trigger":"load","when":{"env_set":"MISSING"},"commands":[{"command":"echo ok"}]}"#
            )
            .skip_reason(&ctx, &env_ctx),
            Some(ActionSkip::ActionWhenFalse)
        );

        assert_eq!(
            spec(
                r#"{"trigger":"load","commands":[{"command":"echo a","when":{"env_set":"MISSING"}}]}"#
            )
            .skip_reason(&ctx, &env_ctx),
            Some(ActionSkip::AllCommandsSkipped)
        );

        assert_eq!(
            spec(
                r#"{"trigger":"load","commands":[{"command":"echo a","when":{"env_set":"MISSING"}},{"command":"echo b"}]}"#
            )
            .skip_reason(&ctx, &env_ctx),
            None
        );
    }
}
