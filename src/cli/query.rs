//! 只读的 `keys` / `dump` / `check` 子命令.
//!
//! 三者都**不写盘、不触发 action**:`keys` / `dump` 把 GUI 打开时那份「schema 默认值 +
//! output 文件回填」的合并状态拿出来看,复用 [`AppState::from_schema_with_overrides`]
//! 而不是另写一套合并逻辑,否则同一份配置在 GUI 和 CLI 里会出现两种值.
//!
//! `keys` 输出 TSV(`key<TAB>类型<TAB>默认值`),给脚本 / agent 发现字段用;
//! `dump` 输出完整配置,格式跟随 `schema.output.format`,没有 output 段时用 JSON;
//! `check` 反过来看**配置文件本身** —— GUI 读盘时认不得的键和类型对不上的值都是
//! 静默丢掉,用户不会知道自己写的那行没生效.

use std::path::Path;

use crate::schema::ConfigSchema;
use crate::state::AppState;

/// 读文件 → 确认是 schema → lint 无 error → 解析.
///
/// 用 `lint_file` 而不是裸 `serde` 有意的:顶层键拼错的文档也能反序列化成空
/// schema,那样 `keys` 会一声不吭输出零行.`looks_like_manifest` 则挡住把 manifest
/// 当 schema 传进来的情况——它 lint 得过,但一个字段都没有.
pub(crate) fn load_schema_for_diff(path: &Path) -> Result<ConfigSchema, String> {
    load_schema(path)
}

fn load_schema(path: &Path) -> Result<ConfigSchema, String> {
    let path = crate::schema::expand_tilde(path);
    // 拿目录当 schema 传进来时 OS 只给一句英文 "Is a directory",不说人话.
    if path.is_dir() {
        return Err(format!("{} 是目录,不是 schema 文件", path.display()));
    }
    let raw =
        std::fs::read_to_string(&path).map_err(|e| format!("无法读取 {}:{e}", path.display()))?;
    let format = crate::io::detect_format(&path);
    if crate::schema::looks_like_manifest(&raw, format) {
        return Err(manifest_hint(&path, &raw, format));
    }
    let report = crate::cli::lint_file(&raw, &path, crate::i18n::Lang::Zh);
    if !report.errors.is_empty() {
        // 这些是 lint 的行文(`配置项 "x":…`),本身不带文件名;命令只处理一个文件,
        // 但仍要在开头点明是哪个,免得把多终端里的一次报错记到别的文件头上.
        return Err(format!(
            "{} 校验失败:\n{}",
            path.display(),
            report.errors.join("\n")
        ));
    }
    let (schema, _warnings) = crate::schema::parse_schema_with_warnings(&raw, Some(&path));
    Ok(schema)
}

/// 把 manifest 当 schema 传进来时的报错:顺手列出里面声明的 schema,省得用户
/// 再回去翻文件找路径.解析不出来就只保留前半句——报错的目的是指路,不是炫技.
fn manifest_hint(path: &Path, raw: &str, format: crate::io::ConfigenFormat) -> String {
    let mut out = format!("{} 是 manifest,不是 schema", path.display());
    let manifest: Option<crate::schema::Manifest> = match format {
        crate::io::ConfigenFormat::Json => serde_json::from_str(raw).ok(),
        crate::io::ConfigenFormat::Toml => toml::from_str(raw).ok(),
    };
    let Some(manifest) = manifest.filter(|m| !m.schemas.is_empty()) else {
        return out;
    };
    out.push_str(";换成下面某个 schema 的路径再试:");
    let base = path.parent();
    for entry in &manifest.schemas {
        out.push_str(&format!(
            "\n  {} → {}",
            entry.id,
            entry.resolved_path(base).display()
        ));
    }
    out
}

/// output 文件存在就用它回填,否则纯默认值.读失败也回退默认——与 GUI 启动同一条
/// 路径(`startup_state`).回退时带上原因,由调用方决定要不要说出去:GUI 写日志,
/// `dump` 打到 stderr —— 否则下游拿到的是默认值,却以为是文件里的生效值.
fn merged_state(schema: &ConfigSchema) -> (AppState, Option<String>) {
    // 目录也要走「读失败 → warning」那一支:`is_file()` 会把它当成"没有文件",
    // 于是 dump 静默输出默认值,与 check 对同一份 schema 的结论相反.
    let Some(cfg) = schema
        .output
        .as_ref()
        .filter(|c| c.path.is_file() || c.path.is_dir())
    else {
        return (AppState::from_schema(schema), None);
    };
    match crate::io::read_output(&cfg.path, schema, cfg.format) {
        Ok(overrides) => (
            AppState::from_schema_with_overrides(schema, &overrides),
            None,
        ),
        Err(e) => (
            AppState::from_schema(schema),
            Some(format!(
                "读取 {} 失败:{e};输出的是 schema 默认值",
                cfg.path.display()
            )),
        ),
    }
}

/// 配置项 key → (所属分组 key, 分组标题).
///
/// 去重方向与 `all_items()` / `section_order` 一致:**group.items 赢**.同一个 key
/// 在 `groups[].items` 与顶层 `configs` 两处声明时,label 与 group 必须来自同一份,
/// 否则输出的那一行不属于任何一处声明.顶层无分组的项不进表,输出时落到 `null`.
///
/// 标题取不到(`group` 引用了一个 `groups[]` 里没声明的 key)时给 `None` ——
/// 那种 schema 本来就会被 lint 拦下,这里不替它编一个.
fn group_map(schema: &ConfigSchema) -> std::collections::HashMap<&str, (&str, Option<&str>)> {
    let labels: std::collections::HashMap<&str, &str> = schema
        .groups
        .iter()
        .flatten()
        .map(|g| (g.key.as_str(), g.label.as_str()))
        .collect();
    let grouped_keys: std::collections::HashSet<&str> = schema
        .groups
        .iter()
        .flatten()
        .flat_map(|g| g.items.iter().map(|i| i.key.as_str()))
        .collect();
    let mut map = std::collections::HashMap::new();
    // group.items 先收:同名项以先出现的 group 为准(与 all_items 的 seen 一致).
    for g in schema.groups.iter().flatten() {
        for item in &g.items {
            map.entry(item.key.as_str())
                .or_insert((g.key.as_str(), Some(g.label.as_str())));
        }
    }
    // 顶层项只收 group.items 没声明的(orphan);group=None 的重复项已让位.
    for item in &schema.configs {
        if grouped_keys.contains(item.key.as_str()) {
            continue;
        }
        let Some(g) = item.group.as_deref() else {
            continue;
        };
        map.entry(item.key.as_str())
            .or_insert((g, labels.get(g).copied()));
    }
    map
}

/// `keys` 的正文.抽成纯函数是为了让测试直接断言输出,不必捕获取进程 stdout.
///
/// 默认 TSV(脚本可直接 `cut`),`--json` 给需要一次性解析整表的调用方.
pub fn keys_body(schema: &ConfigSchema, json: bool) -> String {
    keys_body_opts(schema, json, true, false)
}

pub fn keys_body_opts(
    schema: &ConfigSchema,
    json: bool,
    include_hidden: bool,
    show_secrets: bool,
) -> String {
    let items: Vec<&crate::schema::ConfigItem> = schema
        .all_items()
        .iter()
        .filter(|i| include_hidden || !i.hidden)
        .copied()
        .collect();
    if json {
        let groups = group_map(schema);
        let rows: Vec<serde_json::Value> = items
            .iter()
            .copied()
            .map(|item| {
                serde_json::json!({
                    "key": item.key.as_str(),
                    "label": item.label.as_str(),
                    "type": crate::cli::type_name(item.r#type),
                    // secret 字段的默认值不再回显;脚本应把 secret 当 write-only.
                    "default": if item.secret.unwrap_or(false) && !show_secrets {
                        serde_json::Value::Null
                    } else {
                        item.effective_default_value()
                    },
                    // 合法候选值:脚本要生成一份合规配置,光有 key 和默认值不够.
                    // 只有 string_enum / multi_enum / combo 会带,其余落 null.
                    "options": item.options,
                    // label → 落盘值的映射.有它时 `default` 是映射后的值,只给 label
                    // 会让脚本写出读盘不认的值.
                    "option_values": item.option_values,
                    // 字段下方的辅助说明.agent / 脚本要理解一个陌生 schema 时,
                    // 只靠 key 名和类型经常不够.
                    "description": item.description,
                    // 分组信息成对给:key 用于归属判断,label 用于渲染分节标题.
                    "group": groups.get(item.key.as_str()).map(|(key, _)| *key),
                    "group_label": groups
                        .get(item.key.as_str())
                        .and_then(|(_, label)| *label),
                    // 约束:生成一份"能通过校验"的配置需要这些,只有 key/type/default 不够.
                    "min": item.min,
                    "max": item.max,
                    "step": item.step,
                    "pattern": item.pattern,
                    "placeholder": item.placeholder,
                    "secret": item.secret.unwrap_or(false),
                    "hidden": item.hidden,
                    "disabled": item.disabled,
                    "multiline_rows": item.multiline_rows,
                    "text_width": item.text_width,
                })
            })
            .collect();
        let mut out = serde_json::to_string_pretty(&rows).unwrap_or_else(|_| "[]".to_string());
        out.push('\n');
        return out;
    }
    let mut out = String::new();
    for item in schema.all_items() {
        // TSV 也不回显 secret 默认值:CI / 脚本常把整表贴进日志.
        let default_value = if item.secret.unwrap_or(false) {
            serde_json::Value::Null
        } else {
            item.effective_default_value()
        };
        let default = serde_json::to_string(&default_value).unwrap_or_default();
        out.push_str(&format!(
            "{}\t{}\t{}\n",
            item.key,
            crate::cli::type_name(item.r#type),
            default
        ));
    }
    out
}

/// `dump` 的正文.`render_output(None, …)` 让 TOML 走「目标文件还不存在」的纯渲染,
/// 不去读 output 文件里的注释——dump 要的是生效值,不是带注释的原文.
///
/// `format` 为 `None` 时跟随 schema 的 `output.format`.
pub fn dump_body(
    schema: &ConfigSchema,
    format: Option<crate::schema::OutputFormat>,
) -> Result<String, String> {
    render_dump(schema, format, false).map(|(body, _)| body)
}

/// 只取 schema 默认值的正文(`--defaults`):不读 output 文件,也谈不上回退警告.
///
/// 用途是拿一份干净模板(`configen dump s.json --defaults > config.toml`);
/// 想看成"当前生效值"就该用 [`dump_body`].
pub fn dump_defaults_body(
    schema: &ConfigSchema,
    format: Option<crate::schema::OutputFormat>,
) -> Result<String, String> {
    render_dump(schema, format, true).map(|(body, _)| body)
}

/// 正文 + 回退警告(读 output 文件失败时).分开是因为纯函数层不该往 stderr 说话.
fn render_dump(
    schema: &ConfigSchema,
    format: Option<crate::schema::OutputFormat>,
    defaults: bool,
) -> Result<(String, Option<String>), String> {
    let (state, warning) = if defaults {
        (AppState::from_schema(schema), None)
    } else {
        merged_state(schema)
    };
    let format = format.unwrap_or_else(|| schema.output_format());
    let body = crate::io::render_output(None, schema, &state, format)?;
    Ok((body, warning))
}

/// `configen keys <schema>`:每行一个字段.
///
/// 退出码:0 成功 / 2 读不到或 schema 非法.
pub fn run_keys(path: &Path, json: bool) -> i32 {
    run_keys_with_opts(path, json, false, false)
}

pub fn run_keys_with_opts(
    path: &Path,
    json: bool,
    include_hidden: bool,
    show_secrets: bool,
) -> i32 {
    let schema = match load_schema(path) {
        Ok(schema) => schema,
        Err(e) => {
            crate::cli::write_stderr(&format!("{e}\n"));
            return 2;
        }
    };
    crate::cli::write_stdout(&keys_body_opts(&schema, json, include_hidden, show_secrets));
    0
}

/// `configen dump <schema>`:把合并后的完整配置写到 stdout.
///
/// 退出码:0 成功 / 1 渲染失败 / 2 读不到或 schema 非法.
/// `dump` 读 output 文件时,相对路径也按 schema 所在目录解析.
///
/// 和 `set`/`check`/`doctor`/`history` 保持一致;否则从别的 cwd 调 `configen dump
/// sub/schema.json` 会去 cwd 找 `out.json`,静默输出默认值.
fn resolve_schema_output_path(schema: &mut crate::schema::ConfigSchema, schema_path: &Path) {
    let Some(cfg) = schema.output.as_mut() else {
        return;
    };
    let path = crate::schema::expand_tilde(&cfg.path);
    let path = if path.is_absolute() {
        path
    } else {
        schema_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(path)
    };
    cfg.path = path;
}

pub fn run_dump(path: &Path, format: Option<crate::schema::OutputFormat>, defaults: bool) -> i32 {
    let mut schema = match load_schema(path) {
        Ok(schema) => schema,
        Err(e) => {
            crate::cli::write_stderr(&format!("{e}\n"));
            return 2;
        }
    };
    resolve_schema_output_path(&mut schema, path);
    match render_dump(&schema, format, defaults) {
        Ok((body, warning)) => {
            if let Some(w) = warning {
                crate::cli::write_stderr(&format!("warning: {w}\n"));
            }
            crate::cli::write_stdout(&body);
            0
        }
        Err(e) => {
            crate::cli::write_stderr(&format!("{e}\n"));
            1
        }
    }
}

/// `check` 发现的一条问题.存**结构化**数据而不是拼好的中文句子:同一套判定要同时
/// 喂给命令行(固定中文)和界面(跟随语言),在底层拼死中文就只能在一种语言里成立.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckProblem {
    /// 键在 schema 里不存在 —— 这一行永远不会生效.
    UnknownKey(String),
    /// 值与字段类型对不上 —— 读盘时会被静默忽略.
    WrongType {
        key: String,
        /// 字段类型的名字(`string_enum` 这类 schema 词汇,不翻译).
        expected: &'static str,
    },
    /// 形状对了,但超出字段声明的 min/max(--strict 才报).
    OutOfRange { key: String, detail: String },
    /// 形状对了,但不匹配字段声明的 pattern(--strict 才报).
    PatternMismatch { key: String, pattern: String },
    /// 形状对了,但不在 step 网格上(--strict 才报).
    StepMismatch {
        key: String,
        step: String,
        detail: String,
    },
    /// 形状对了,但取值不被该字段接受(枚举候选之外 / 颜色解析不了).
    ///
    /// 与 [`Self::WrongType`] 分开报:写了个不在候选里的枚举值时,告诉用户
    /// 「对不上字段类型 string_enum」会把他引去查类型,而他要改的是取值.
    ValueRejected { key: String, expected: &'static str },
}

impl CheckProblem {
    /// 命令行 / `--json` 用的中文句子(脚本靠 `--json` 的字段结构,不靠文案).
    pub fn render_zh(&self) -> String {
        match self {
            CheckProblem::UnknownKey(key) => format!("「{key}」不在 schema 里,这行不会生效"),
            CheckProblem::WrongType { key, expected } => {
                format!("「{key}」的值对不上字段类型 {expected},读盘时会被忽略")
            }
            CheckProblem::OutOfRange { key, detail } => {
                format!("「{key}」的值超出范围({detail}),界面会夹紧/提示")
            }
            CheckProblem::PatternMismatch { key, pattern } => {
                format!("「{key}」的值不匹配 pattern {pattern}")
            }
            CheckProblem::StepMismatch { key, step, detail } => {
                format!("「{key}」的值不在 step={step} 的网格上({detail})")
            }
            CheckProblem::ValueRejected { key, expected } => {
                format!("「{key}」的值不在 {expected} 允许的取值里,读盘时会被忽略")
            }
        }
    }
}

/// 检查本身跑不起来的原因.同样分类型,理由见 [`CheckProblem`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckError {
    /// schema 没写 `output` 段,又没有显式给文件.
    NoOutput,
    Read(String),
    Parse(String),
}

impl CheckError {
    /// 命令行固定中文;界面按当前语言渲染(与 [`CheckProblem`] 同一条理由).
    pub fn render(&self, lang: crate::i18n::Lang) -> String {
        match self {
            CheckError::NoOutput => crate::i18n::t(lang, "check.no_output").to_string(),
            CheckError::Read(detail) => {
                crate::i18n::t_fmt(lang, "check.error_read", &[("detail", detail)])
            }
            CheckError::Parse(detail) => {
                crate::i18n::t_fmt(lang, "check.error_parse", &[("detail", detail)])
            }
        }
    }

    pub fn render_zh(&self) -> String {
        self.render(crate::i18n::Lang::Zh)
    }
}

/// `configen check <schema>` 的正文:配置文件里那些**不会生效**的东西.
///
/// 只报两类,都是 GUI 读盘时静默丢掉的:
/// - 类型对不上的值(`read_output` 拿 `value_matches_item_type` 过滤,不匹配就不用);
/// - schema 里没有的键(压根没人去看).
///
/// 走树而不是平铺比对,是为了照顾 `key_value`:它的值本身是个对象,里面的键名由用户
/// 随便起 —— 一条路径只要**整体**是 schema 里的字段,就不再往下看它的子键.
pub fn check_body(schema: &ConfigSchema) -> Result<Vec<CheckProblem>, CheckError> {
    let Some(cfg) = schema.output.as_ref() else {
        return Err(CheckError::NoOutput);
    };
    check_body_at(schema, &crate::schema::expand_tilde(&cfg.path), cfg.format)
}

/// 指定文件版的正文.格式由调用方给(CLI 传 `--file` 时按扩展名判).
pub fn check_body_at(
    schema: &ConfigSchema,
    path: &Path,
    format: crate::schema::OutputFormat,
) -> Result<Vec<CheckProblem>, CheckError> {
    check_body_at_strict(schema, path, format, false)
}

/// `check --strict`:除「不会生效」外,再报 min/max 超界与 pattern 不匹配.
pub fn check_body_at_strict(
    schema: &ConfigSchema,
    path: &Path,
    format: crate::schema::OutputFormat,
    strict: bool,
) -> Result<Vec<CheckProblem>, CheckError> {
    let raw = std::fs::read_to_string(path).map_err(|e| {
        // `check --file <目录>` 同样是手滑重灾区,OS 只给一句英文 "Is a directory".
        let why = if path.is_dir() {
            "是目录,不是文件".to_string()
        } else {
            e.to_string()
        };
        CheckError::Read(format!("{}:{why}", path.display()))
    })?;
    let parsed = match format {
        crate::schema::OutputFormat::Json => serde_json::from_str::<serde_json::Value>(&raw)
            .map_err(|e| CheckError::Parse(format!("{}:{e}", path.display())))?,
        crate::schema::OutputFormat::Toml => {
            let value: toml::Value = toml::from_str(&raw)
                .map_err(|e| CheckError::Parse(format!("{}:{e}", path.display())))?;
            toml_to_json_for_check(&value)
        }
    };
    if !parsed.is_object() {
        return Err(CheckError::Parse(format!(
            "{} 顶层必须是对象",
            path.display()
        )));
    }

    let items = schema.all_items();
    let mut problems = Vec::new();
    walk_value(&KeyNode::build(&items), "", &parsed, &mut problems, strict);
    Ok(problems)
}

/// 检查用的 TOML → JSON:datetime / nan / inf 在 JSON 里没有对应形态,换成 `null`.
///
/// 这些值本来就写不进配置(读盘时 `toml_value_to_json` 返回 `None`,整项跳过),
/// 报「不生效」是对的;但不能因此让整份检查变成「解析失败」,旁边的拼写错误也得报.
fn toml_to_json_for_check(v: &toml::Value) -> serde_json::Value {
    use toml::Value as TV;
    match v {
        TV::Boolean(b) => (*b).into(),
        TV::Integer(i) => (*i).into(),
        TV::Float(f) => serde_json::Number::from_f64(*f)
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        TV::String(s) => s.clone().into(),
        TV::Datetime(_) => serde_json::Value::Null,
        TV::Array(items) => {
            serde_json::Value::Array(items.iter().map(toml_to_json_for_check).collect())
        }
        TV::Table(map) => serde_json::Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), toml_to_json_for_check(v)))
                .collect(),
        ),
    }
}

/// schema 键的嵌套树.
///
/// `check` 必须像 `read_output` 的 `take_at_path` 那样**逐段**走配置:配置里字面写着
/// `"ui.volume"` 与 schema 的 `ui.volume` 只是字符串相同,读盘时永远取不到 ——
/// 按拼出来的完整路径查表会把它判成 OK.
#[derive(Default)]
struct KeyNode<'a> {
    item: Option<&'a crate::schema::ConfigItem>,
    children: std::collections::HashMap<&'a str, KeyNode<'a>>,
}

impl<'a> KeyNode<'a> {
    fn build(items: &[&'a crate::schema::ConfigItem]) -> Self {
        let mut root = Self::default();
        for item in items {
            let item: &'a crate::schema::ConfigItem = item;
            let mut node = &mut root;
            for seg in crate::schema::key_segments(&item.key) {
                node = node.children.entry(seg).or_default();
            }
            node.item = Some(item);
        }
        root
    }
}

/// 值的 JSON 形状与该字段类型相符,只是取值不被接受.
///
/// 只覆盖「形状对、取值错」的三种:`string_enum` / `multi_enum` 的候选表,以及
/// `color` 的色值解析.其余类型对不上就是类型问题.
fn value_shape_matches(value: &serde_json::Value, ty: crate::schema::ConfigType) -> bool {
    use crate::schema::ConfigType as T;
    match ty {
        T::StringEnum | T::Color => value.is_string(),
        T::MultiEnum => value
            .as_array()
            .is_some_and(|items| items.iter().all(|v| v.is_string())),
        _ => false,
    }
}

/// 递归比对一条路径.见 [`check_body`]:整体命中字段就不再往下看子键.
fn walk_value(
    node: &KeyNode<'_>,
    path: &str,
    value: &serde_json::Value,
    problems: &mut Vec<CheckProblem>,
    strict: bool,
) {
    if let Some(item) = node.item {
        if strict && crate::schema::value_matches_item_type(value, item) {
            if let Some(n) = value.as_f64() {
                if item.min.is_some_and(|min| n < min) {
                    problems.push(CheckProblem::OutOfRange {
                        key: path.to_string(),
                        detail: format!("min={}", item.min.unwrap()),
                    });
                }
                if item.max.is_some_and(|max| n > max) {
                    problems.push(CheckProblem::OutOfRange {
                        key: path.to_string(),
                        detail: format!("max={}", item.max.unwrap()),
                    });
                }
                if let Some(step) = item.step.filter(|v| *v > 0.0) {
                    let base = item.min.unwrap_or(0.0);
                    let rem = (n - base) / step;
                    if (rem - rem.round()).abs() > 1e-6 {
                        problems.push(CheckProblem::StepMismatch {
                            key: path.to_string(),
                            step: step.to_string(),
                            detail: format!("min={base},step={step}"),
                        });
                    }
                }
            }
            if let (Some(pattern), Some(text)) = (item.pattern.as_deref(), value.as_str())
                && !text.is_empty()
                && regex::Regex::new(pattern)
                    .map(|re| !re.is_match(text))
                    .unwrap_or(false)
            {
                problems.push(CheckProblem::PatternMismatch {
                    key: path.to_string(),
                    pattern: pattern.to_string(),
                });
            }
        }
        if !crate::schema::value_matches_item_type(value, item) {
            let expected = crate::cli::type_name(item.r#type);
            problems.push(if value_shape_matches(value, item.r#type) {
                CheckProblem::ValueRejected {
                    key: path.to_string(),
                    expected,
                }
            } else {
                CheckProblem::WrongType {
                    key: path.to_string(),
                    expected,
                }
            });
        }
        return;
    }
    let serde_json::Value::Object(map) = value else {
        problems.push(CheckProblem::UnknownKey(path.to_string()));
        return;
    };
    for (k, v) in map {
        let child_path = if path.is_empty() {
            k.clone()
        } else {
            format!("{path}.{k}")
        };
        match node.children.get(k.as_str()) {
            Some(child) => walk_value(child, &child_path, v, problems, strict),
            None => problems.push(CheckProblem::UnknownKey(child_path)),
        }
    }
}

/// `configen check <schema>`:报告配置文件里不会生效的键 / 值.
///
/// 退出码:0 没有发现问题 / 1 有 / 2 读不到 schema 或配置文件、schema 非法.
///
/// `--json` 的形状与 `validate --json` 对齐(`path` / `ok` + 明细),CI 不必解析
/// 人类可读的中文行:`{"path":…,"ok":…,"problems":[…],"error":null}`.
/// 检查本身跑不起来时 `ok=false`、`error` 带原因、`problems` 为空,退出码仍是 2.
pub fn run_check(path: &Path, json: bool, file: Option<&Path>, strict: bool) -> i32 {
    let schema_path = crate::schema::expand_tilde(path);
    let schema = match load_schema(&schema_path) {
        Ok(schema) => schema,
        Err(e) => {
            if json {
                crate::cli::write_stdout(&format!(
                    "{}\n",
                    check_payload(None, false, &[], Some(&e))
                ));
            } else {
                crate::cli::write_stderr(&format!("{e}\n"));
            }
            return 2;
        }
    };
    // 给了 `--file` 就查它(格式按扩展名),否则查 schema 的 output 段指向的那个.
    let target: Option<(std::path::PathBuf, crate::schema::OutputFormat)> = match file {
        Some(f) => {
            let f = crate::schema::expand_tilde(f);
            let format = match crate::io::detect_format(&f) {
                crate::io::ConfigenFormat::Toml => crate::schema::OutputFormat::Toml,
                crate::io::ConfigenFormat::Json => crate::schema::OutputFormat::Json,
            };
            Some((f, format))
        }
        None => schema.output.as_ref().map(|cfg| {
            let p = crate::schema::expand_tilde(&cfg.path);
            let p = if p.is_absolute() {
                p
            } else {
                schema_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(p)
            };
            (p, cfg.format)
        }),
    };
    let target_path = target.as_ref().map(|(p, _)| p.as_path());
    let result = match &target {
        Some((p, format)) => check_body_at_strict(&schema, p, *format, strict),
        None => check_body(&schema),
    };
    match result {
        Ok(problems) if problems.is_empty() => {
            if json {
                crate::cli::write_stdout(&format!(
                    "{}\n",
                    check_payload(target_path, true, &[], None)
                ));
            } else {
                crate::cli::write_stdout(&format!(
                    "OK  {}\n",
                    target_path.unwrap_or(path).display()
                ));
            }
            0
        }
        Ok(problems) => {
            if json {
                let rendered: Vec<String> = problems.iter().map(|p| p.render_zh()).collect();
                crate::cli::write_stdout(&format!(
                    "{}\n",
                    check_payload(target_path, false, &rendered, None)
                ));
            } else {
                let mut body = String::new();
                for p in &problems {
                    body.push_str(&format!("{}\n", p.render_zh()));
                }
                body.push_str(&format!("{} 项不会生效\n", problems.len()));
                crate::cli::write_stdout(&body);
            }
            1
        }
        Err(e) => {
            let detail = e.render_zh();
            if json {
                crate::cli::write_stdout(&format!(
                    "{}\n",
                    check_payload(target_path, false, &[], Some(&detail))
                ));
            } else {
                crate::cli::write_stderr(&format!("{detail}\n"));
            }
            2
        }
    }
}

/// `check --json` 的载荷.`error` 恒在(没有就是 `null`),省得调用方判字段存在性.
fn check_payload(
    target: Option<&Path>,
    ok: bool,
    problems: &[String],
    error: Option<&str>,
) -> serde_json::Value {
    serde_json::json!({
        "path": target.map(|p| p.display().to_string()),
        "ok": ok,
        "problems": problems,
        "error": error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dump_resolves_relative_output_against_schema_dir() {
        let mut schema = crate::schema::ConfigSchema::default();
        schema.output = Some(crate::schema::OutputConfig {
            path: std::path::PathBuf::from("out.json"),
            create_parents: true,
            save_mode: Default::default(),
            auto_save_interval_ms: None,
            reload_policy: Default::default(),
            format: Default::default(),
            history: false,
            history_limit: 20,
        });
        resolve_schema_output_path(&mut schema, std::path::Path::new("/tmp/pack/schema.json"));
        let out = &schema.output.as_ref().unwrap().path;
        assert_eq!(out, std::path::Path::new("/tmp/pack/out.json"));
    }
}
