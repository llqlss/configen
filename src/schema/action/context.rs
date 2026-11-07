//! Action 触发上下文与占位符解析.
//!
//! [`ActionContext`] 是**一次触发的快照**:在 UI 线程构造(那一刻的 output 路径 /
//! 字段值 / 标题),随 `ActionSpec` 一起 move 进后台线程,保证执行期看到的是同一份
//! 一致数据,不需要跨线程共享 `AppState`.
//!
//! [`ActionContext::resolve`] 是**全仓库唯一的占位符替换入口**.它取代了历史上
//! `io.rs` 里三个只认 `${output_path}` 的私有函数,并把 token 表从 1 个扩到 11 个
//! (补齐 `examples/schema.actions-gallery.toml` 早已宣称支持的
//! `${output_dir}` / `${output_stem}` / `${output_ext}` / `${manifest_title}`).
//!
//! 本模块**不依赖** `ConfigItem` / `Manifest`,只依赖 [`ShellCommand`];
//! 也不做任何 IO — 纯函数,可独立单测.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::schema::ShellCommand;

/// 上下文 token 全表(小写).顺序即文档顺序,供 `README` 表格与快照测试复用.
pub const CONTEXT_TOKENS: &[&str] = &[
    "output_path",
    "output_dir",
    "output_file",
    "output_stem",
    "output_ext",
    "manifest_title",
    "schema_title",
    "action_name",
    "item_key",
    "item_label",
    "item_value",
];

/// 一次 action 触发的上下文快照.
///
/// 所有字段都是 `Option`:不是每一种触发都能提供全部 token.已知 token 取到
/// `None` 时替换为**空串**(而不是保留原文)——"无值"和"拼错"语义不同:
/// 前者是此时确实没有值,后者见 [`ActionContext::resolve`] 的保留规则.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActionContext {
    /// output 文件路径.`${output_path}` 及四个派生 token 的来源.
    pub output_path: Option<PathBuf>,
    /// manifest 标题(工作区级);缺省回退到 [`ActionContext::schema_title`].
    pub manifest_title: Option<String>,
    /// schema 标题([`crate::schema::ConfigSchema::title`]).
    pub schema_title: Option<String>,
    /// 本次触发的 action 名([`super::ActionSpec::name`]).
    pub action_name: Option<String>,
    /// 触发字段的 key(只有 Click 触发有值).
    pub item_key: Option<String>,
    /// 触发字段的 label(只有 Click 触发有值).
    pub item_label: Option<String>,
    /// 触发字段当前值(只有 Click 触发有值).字符串化规则见 [`ActionContext::token`].
    pub item_value: Option<Value>,
    /// 触发字段是否带 `secret: true`.为 true 时,该字段值不得进入日志 / 错误历史 /
    /// 成功回执;命令本身仍拿到真实值(否则 action 没法用 secret 认证).
    pub item_secret: bool,
}

impl ActionContext {
    /// 只带 output 路径的最小上下文(Save 触发).
    pub fn from_output_path(path: Option<&Path>) -> Self {
        Self {
            output_path: path.map(Path::to_path_buf),
            ..Self::default()
        }
    }

    /// 补上标题.`manifest_title` 为 `None` 时 `${manifest_title}` 回退到 schema 标题.
    pub fn with_titles(mut self, manifest_title: Option<&str>, schema_title: Option<&str>) -> Self {
        self.manifest_title = manifest_title.map(str::to_string);
        self.schema_title = schema_title.map(str::to_string);
        self
    }

    /// 补上 action 名.
    pub fn with_action_name(mut self, name: &str) -> Self {
        self.action_name = Some(name.to_string());
        self
    }

    /// 补上字段级 token(Click 触发).
    pub fn with_item(mut self, key: &str, label: &str, value: Option<&Value>) -> Self {
        self.item_key = Some(key.to_string());
        self.item_label = Some(label.to_string());
        self.item_value = value.cloned();
        self
    }

    /// 标记触发字段是 secret.调用方在 `with_item` 之后、交给 action 执行之前设置.
    pub fn with_item_secret(mut self, secret: bool) -> Self {
        self.item_secret = secret;
        self
    }

    /// 取单个 token 的值.
    ///
    /// - **大小写不敏感**:`${OUTPUT_PATH}` 与 `${output_path}` 等价.
    ///   (这是历史注释已经承诺、但旧实现 `str::replace` 从未做到的行为.)
    /// - 已知 token → 永远 `Some`:没有值时是空串.
    /// - 未识别 token → `None`,由 [`ActionContext::resolve`] 决定怎么处理.
    ///
    /// `item_value` 的字符串化规则:字符串 → 裸值(不加引号);数字 / 布尔 →
    /// 字面量;`null` → 空串;数组 / 对象 → 紧凑 JSON.
    pub fn token(&self, name: &str) -> Option<String> {
        let v = match name.to_ascii_lowercase().as_str() {
            "output_path" => self.output_path_string(),
            "output_dir" => self
                .output_path
                .as_deref()
                .and_then(Path::parent)
                .map(path_to_string)
                .unwrap_or_default(),
            "output_file" => self
                .output_path
                .as_deref()
                .and_then(Path::file_name)
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            "output_stem" => self
                .output_path
                .as_deref()
                .and_then(Path::file_stem)
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            // 带点(`.json`);无扩展名 → 空串.
            "output_ext" => self
                .output_path
                .as_deref()
                .and_then(Path::extension)
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default(),
            // manifest 标题优先,缺席回退 schema 标题.
            "manifest_title" => self
                .manifest_title
                .clone()
                .or_else(|| self.schema_title.clone())
                .unwrap_or_default(),
            "schema_title" => self.schema_title.clone().unwrap_or_default(),
            "action_name" => self.action_name.clone().unwrap_or_default(),
            "item_key" => self.item_key.clone().unwrap_or_default(),
            "item_label" => self.item_label.clone().unwrap_or_default(),
            "item_value" => self
                .item_value
                .as_ref()
                .map(value_to_string)
                .unwrap_or_default(),
            _ => return None,
        };
        Some(v)
    }

    /// `output_path` 的字符串形态.
    pub fn output_path_string(&self) -> String {
        self.output_path
            .as_deref()
            .map(path_to_string)
            .unwrap_or_default()
    }

    /// 把 `text` 里所有 `${token}` 替换掉.
    ///
    /// 规则:
    /// - 只认**完整** `${ident}`,`ident` = `[A-Za-z_][A-Za-z0-9_]*`.
    ///   因此 `${1}` / `${@}` / `${#x}` 这类 shell 位置参数天然不匹配、原样保留.
    /// - 未识别的 ident **原样保留**(不报错、不置空):既不误伤
    ///   `awk '{print ${1}}'` 这类合法 shell 片段,也保证 `${output}` 不会被
    ///   `${output_path}` 的规则吃掉前几个字符.
    /// - 单次线性扫描,不做多轮 `str::replace` —— 替换结果里若恰好含 `${...}`
    ///   不会被二次替换.
    pub fn resolve(&self, text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'$'
                && let Some((name, end)) = scan_token(text, i)
                && let Some(value) = self.token(name)
            {
                out.push_str(&value);
                i = end;
                continue;
            }
            // 按 char 边界推进,避免切坏多字节 UTF-8.
            let step = utf8_len(bytes[i]);
            out.push_str(&text[i..i + step]);
            i += step;
        }
        out
    }

    /// 按 [`ShellCommand`] 的模式做字段级替换,保留既有语义:
    /// - `shell = true`  → 只替换 `command` 整串,`args` 原样(shell 模式下 args 被忽略)
    /// - `shell = false` → 只替换 `args` 每一项,`command` 原样(可执行文件路径不该被改写)
    pub fn resolve_shell_command(&self, cmd: &ShellCommand) -> ShellCommand {
        let mut out = cmd.clone();
        if cmd.shell {
            out.command = self.resolve(&cmd.command);
        } else {
            out.args = cmd.args.iter().map(|a| self.resolve(a)).collect();
        }
        out
    }
}

/// 路径 → 字符串.非 UTF-8 路径走 lossy(与历史 `${output_path}` 行为一致).
fn path_to_string(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// JSON 值 → 命令里可用的字符串.
///
/// 字符串**不加引号**:用户自己决定要不要在 shell 里包引号
/// (如 `-d '${item_value}'`),由 schema 作者控制转义,这儿不越俎代庖.
fn value_to_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

/// 从 `start`(指向 `$`)开始尝试读一个 `${ident}`.
/// 命中 → `(ident, 结束位置)`(结束位置指向 `}` 之后);否则 `None`.
fn scan_token(text: &str, start: usize) -> Option<(&str, usize)> {
    // 前置条件由调用方保证:bytes[start] == b'$'
    if text.as_bytes().get(start + 1) != Some(&b'{') {
        return None;
    }
    let rest = &text[start + 2..];
    let mut end_rel: Option<usize> = None;
    for (idx, c) in rest.char_indices() {
        if c == '}' {
            end_rel = Some(idx);
            break;
        }
        let ok = if idx == 0 {
            c.is_ascii_alphabetic() || c == '_'
        } else {
            c.is_ascii_alphanumeric() || c == '_'
        };
        if !ok {
            return None;
        }
    }
    // `${}`(空 ident)与未闭合的 `${abc` 都不算 token.
    let end_rel = end_rel?;
    Some((&rest[..end_rel], start + 2 + end_rel + 1))
}

/// UTF-8 首字节 → 该字符字节数.非法首字节退化为 1,保证循环一定前进.
fn utf8_len(b: u8) -> usize {
    match b {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    }
}
