//! action 执行条件(`when`).
//!
//! [`ActionWhen`] 与 [`crate::schema::ShowWhenSpec`] 是**并列关系**,不是替代:
//! `ShowWhenSpec` 只能表达 `state[key] == equals`,而 action 的 `when` 还需要
//! 「环境变量存在」「文件存在」这类**进程外部状态**。改 `ShowWhenSpec` 会破坏
//! `ConfigItem::show_when` / `ConfigGroup::show_when` 的全部构造点,所以这里新建
//! 一个类型,并把 `state` 子句**原样委托**给 [`crate::schema::evaluate_show_when`],
//! 保证两种 `state` 条件语义逐位一致。
//!
//! 刻意用「具名可选字段 + `all` / `any` / `not`」而**不是** untagged enum:
//! untagged + flatten 在 serde 里歧义多、报错信息差,而这个结构在 JSON / TOML
//! 两边都无歧义,校验失败也能给出明确的字段名。
//!
//! 本模块**不访问真实环境**:环境变量以闭包注入([`WhenEnv::env`]),便于单测
//! (与仓库既有的"注入式免 `set_var`"约定一致)。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::schema::ShowWhenSpec;
use crate::state::AppState;

use super::ActionContext;

/// 环境变量查询函数.生产传 [`system_env`];测试传一个 map 闭包.
pub type EnvLookup<'a> = &'a dyn Fn(&str) -> Option<String>;

/// 条件求值需要的外部状态.
///
/// 打包成结构体而不是散成参数,是因为它要一路穿过
/// `trigger` → `plan` → `resolve_commands` → `evaluate_action_when` 三层。
#[derive(Clone, Copy)]
pub struct WhenEnv<'a> {
    /// 字段状态快照,供 `state = {..}` 子句使用.
    ///
    /// `None` 表示调用方拿不到 `AppState`(只出现在历史兼容壳里):
    /// 此时带 `state = {..}` 的条件**一律不成立**,见
    /// [`evaluate_action_when`] 的 fail-closed 说明.
    pub state: Option<&'a AppState>,
    /// 环境变量查询(注入式,便于测试).
    pub env: EnvLookup<'a>,
    /// 相对路径的基准目录 —— 传 [`super::ActionSpec::resolve_cwd`] 的结果;
    /// `None` 时相对路径按进程 cwd 解释。
    pub base: Option<&'a Path>,
}

impl<'a> WhenEnv<'a> {
    /// 只带 state 的最小上下文(不查环境、无 base).
    pub fn new(state: &'a AppState) -> Self {
        Self {
            state: Some(state),
            env: &system_env,
            base: None,
        }
    }

    /// 没有 `state` 的上下文 —— 只给拿不到 `AppState` 的历史兼容壳用。
    pub fn without_state() -> Self {
        Self {
            state: None,
            env: &system_env,
            base: None,
        }
    }

    /// 换一个环境查询函数.
    pub fn with_env(mut self, env: EnvLookup<'a>) -> Self {
        self.env = env;
        self
    }

    /// 设置相对路径基准.
    pub fn with_base(mut self, base: Option<&'a Path>) -> Self {
        self.base = base;
        self
    }
}

/// 生产用环境查询.
pub fn system_env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// `env_equals` 的 `{ key, value }` 形态.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnvEquals {
    /// 环境变量名.
    pub key: String,
    /// 期望值(**精确匹配**,不做 trim / 大小写归一).
    pub value: String,
}

/// action 的执行条件.
///
/// **顶层多个字段之间是 AND**:写在一起的子条件必须全部成立。
/// 需要 OR 用 `any`,需要取反用 `not`。
///
/// ```toml
/// [actions.x.when]
/// file_exists = "${output_path}"                     # 输出文件存在
/// env_set     = "DEPLOY_KEY"                         # 环境变量已设置且非空
/// state       = { key = "enable", equals = true }    # 与 show_when 同语法
///
/// [actions.x.when.env_equals]
/// key   = "CONFIGEN_ENV"
/// value = "prod"
/// ```
///
/// 条件在**触发那一刻、UI 线程上**求值(不是命令跑起来时):`when` 描述的是
/// "此刻的界面状态",与 `show_when` 语义对齐;跳过对用户可见,也不会让
/// blocking 界面锁死。文档必须写清这一点,避免用户以为它是在执行期判断。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ActionWhen {
    /// 字段条件.语法与 [`crate::schema::ShowWhenSpec`] 完全一致,直接委托求值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<ShowWhenSpec>,
    /// 该路径存在(文件或目录).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_exists: Option<PathBuf>,
    /// 该路径不存在.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_missing: Option<PathBuf>,
    /// 该环境变量存在且非空.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_set: Option<String>,
    /// 该环境变量等于指定值.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_equals: Option<EnvEquals>,
    /// 全部子条件成立(空数组 = 成立).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all: Option<Vec<ActionWhen>>,
    /// 任一子条件成立(空数组 = 不成立).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub any: Option<Vec<ActionWhen>>,
    /// 子条件取反.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not: Option<Box<ActionWhen>>,
}

/// 对 `when` 求值.`None` → true(没有 when 就是永远执行).
///
/// `file_exists` / `file_missing` / `env_*` 里的值会先过
/// [`ActionContext::resolve`],所以 `file_exists = "${output_path}"` 这类写法成立。
pub fn evaluate_action_when(
    when: Option<&ActionWhen>,
    ctx: &ActionContext,
    env_ctx: &WhenEnv<'_>,
) -> bool {
    let Some(when) = when else {
        return true;
    };
    // 顶层字段之间 AND;任何一条不成立立即短路.
    if let Some(spec) = &when.state {
        // fail closed:拿不到 AppState 时条件无法验证,宁可不执行命令,
        // 也不要在没检查的情况下跑(兼容壳路径永远不会带 state 子句)。
        match env_ctx.state {
            Some(state) if crate::schema::evaluate_show_when(Some(spec), state) => {}
            _ => return false,
        }
    }
    for (path, expect_exists) in [
        (when.file_exists.as_deref(), true),
        (when.file_missing.as_deref(), false),
    ] {
        let Some(path) = path else { continue };
        let resolved = ctx.resolve(&path.to_string_lossy());
        let p = Path::new(&resolved);
        let p = match (env_ctx.base, p.is_absolute()) {
            (Some(b), false) => b.join(p),
            _ => p.to_path_buf(),
        };
        if p.exists() != expect_exists {
            return false;
        }
    }
    if let Some(name) = &when.env_set {
        let name = ctx.resolve(name);
        if (env_ctx.env)(&name).is_none_or(|v| v.is_empty()) {
            return false;
        }
    }
    if let Some(eq) = &when.env_equals {
        let name = ctx.resolve(&eq.key);
        let want = ctx.resolve(&eq.value);
        if (env_ctx.env)(&name).as_deref() != Some(want.as_str()) {
            return false;
        }
    }
    if let Some(all) = &when.all
        && !all
            .iter()
            .all(|w| evaluate_action_when(Some(w), ctx, env_ctx))
    {
        return false;
    }
    if let Some(any) = &when.any
        && !any
            .iter()
            .any(|w| evaluate_action_when(Some(w), ctx, env_ctx))
    {
        return false;
    }
    if let Some(not) = &when.not
        && evaluate_action_when(Some(not), ctx, env_ctx)
    {
        return false;
    }
    true
}
