//! Round 8 统一 action 抽象:占位符 / DSL 解析 / 归一化 / when 条件.
//!
//! 执行层(env/cwd/stdin/retry/parallel/pipe 死锁)的测试在 `tests/io_action_test.rs`.

use std::path::Path;

use configen::schema::{
    ActionContext, ActionSpec, ActionTrigger, ActionWhen, CONTEXT_TOKENS,
    DEFAULT_POST_SAVE_TIMEOUT_MS, EnvEquals, PostSaveConfig, RetryBackoff, RetryPolicy,
    ShellCommand, WhenEnv, evaluate_action_when, parse_schema_with_warnings,
};
use configen::state::AppState;
use serde_json::json;

// =============================================================================
// 辅助
// =============================================================================

fn parse_toml(raw: &str) -> configen::schema::ConfigSchema {
    let (s, warnings) = parse_schema_with_warnings(raw, Some(Path::new("test.toml")));
    assert!(
        warnings.is_empty(),
        "不应产生告警(会回退默认 schema):{warnings:?}"
    );
    s
}

fn shell_command(command: &str, args: &[&str], shell: bool) -> ShellCommand {
    ShellCommand {
        command: command.to_string(),
        args: args.iter().map(|s| s.to_string()).collect(),
        shell,
        serial: false,
    }
}

/// `PostSaveConfig` 没有 `Default`(它是稳定的公开 API,加 derive 会改变语义),
/// 测试里用这个 helper 建最小实例.
fn post_save_config(commands: Vec<ShellCommand>, enabled: bool) -> PostSaveConfig {
    PostSaveConfig {
        enabled,
        commands,
        timeout_ms: None,
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    }
}

/// 同上,`ItemAction` 也没有 `Default`.
fn item_action(label: &str, commands: Vec<ShellCommand>) -> configen::schema::ItemAction {
    configen::schema::ItemAction {
        label: label.to_string(),
        size: None,
        color: None,
        background: None,
        timeout_ms: None,
        stop_on_error: false,
        pending_text: None,
        pending_background: None,
        success_text: None,
        success_background: None,
        confirm: false,
        confirm_message: None,
        commands,
    }
}

fn minimal_state() -> AppState {
    AppState::from_schema(&configen::schema::ConfigSchema::default())
}

// =============================================================================
// 1. 占位符系统
// =============================================================================

#[test]
fn context_resolves_every_documented_token() {
    let ctx = ActionContext::from_output_path(Some(Path::new("/tmp/out/config.json")))
        .with_titles(Some("工作区"), Some("子标题"))
        .with_action_name("deploy")
        .with_item("k", "K 字段", Some(&json!("hello")));

    let text = CONTEXT_TOKENS
        .iter()
        .map(|t| format!("${{{t}}}"))
        .collect::<Vec<_>>()
        .join("|");
    assert_eq!(
        ctx.resolve(&text),
        // output_path|output_dir|output_file|output_stem|output_ext
        // |manifest_title|schema_title|action_name|item_key|item_label|item_value
        "/tmp/out/config.json|/tmp/out|config.json|config|.json|工作区|子标题|deploy|k|K 字段|hello"
    );
}

#[test]
fn context_token_names_are_case_insensitive() {
    // 这是 io.rs 老注释早就承诺、但 str::replace 实现从未做到的行为.
    let ctx = ActionContext::from_output_path(Some(Path::new("/tmp/a.json")));
    assert_eq!(ctx.resolve("${OUTPUT_PATH}"), "/tmp/a.json");
    assert_eq!(ctx.resolve("${Output_Path}"), "/tmp/a.json");
    assert_eq!(ctx.resolve("${output_FILE}"), "a.json");
}

#[test]
fn context_keeps_unrecognized_tokens_verbatim() {
    let ctx = ActionContext::from_output_path(Some(Path::new("/tmp/a.json")));
    // 未识别 ident → 原样保留
    assert_eq!(ctx.resolve("${nope}"), "${nope}");
    // 前缀不吃字符:${output} 不是 ${output_path}
    assert_eq!(ctx.resolve("${output}"), "${output}");
    // shell 位置参数 / 特殊参数天然不匹配 ident 规则
    assert_eq!(ctx.resolve("awk '{print ${1}}'"), "awk '{print ${1}}'");
    assert_eq!(ctx.resolve("${@}"), "${@}");
    // 空 ident / 未闭合
    assert_eq!(ctx.resolve("${}"), "${}");
    assert_eq!(ctx.resolve("${abc"), "${abc");
    assert_eq!(ctx.resolve("$output_path"), "$output_path");
}

#[test]
fn context_replaces_every_occurrence_in_one_pass() {
    let ctx = ActionContext::from_output_path(Some(Path::new("/tmp/a.json")));
    assert_eq!(
        ctx.resolve("${output_path} -> ${output_path}"),
        "/tmp/a.json -> /tmp/a.json"
    );
    // 替换结果里若恰好含 ${..} 形态,不会被二次替换(单趟线性扫描).
    let ctx2 = ActionContext::default().with_titles(Some("${output_path}"), None);
    assert_eq!(
        ctx2.resolve("${manifest_title}"),
        "${output_path}",
        "替换结果不应被再次展开"
    );
}

#[test]
fn context_output_ext_carries_leading_dot_and_empty_without_extension() {
    let with_ext = ActionContext::from_output_path(Some(Path::new("/tmp/a.json")));
    assert_eq!(with_ext.token("output_ext").unwrap(), ".json");

    let no_ext = ActionContext::from_output_path(Some(Path::new("/tmp/README")));
    assert_eq!(no_ext.token("output_ext").unwrap(), "");
    assert_eq!(no_ext.token("output_stem").unwrap(), "README");
    assert_eq!(no_ext.token("output_file").unwrap(), "README");
}

#[test]
fn context_known_token_is_empty_string_when_value_missing() {
    let ctx = ActionContext::default();
    // 已知 token 无值时是空串(与"未识别 → 保留原文"语义不同).
    assert_eq!(ctx.token("output_path").unwrap(), "");
    assert_eq!(ctx.resolve("[${output_path}]"), "[]");
    assert_eq!(ctx.token("no_such_token"), None);
}

#[test]
fn context_manifest_title_falls_back_to_schema_title() {
    let only_schema = ActionContext::default().with_titles(None, Some("Schema 标题"));
    assert_eq!(only_schema.token("manifest_title").unwrap(), "Schema 标题");

    let both = ActionContext::default().with_titles(Some("Manifest"), Some("Schema"));
    assert_eq!(both.token("manifest_title").unwrap(), "Manifest");
    assert_eq!(both.token("schema_title").unwrap(), "Schema");
}

#[test]
fn context_item_value_stringification() {
    let cases = [
        (json!("裸值"), "裸值"),
        (json!(42), "42"),
        (json!(true), "true"),
        (json!(null), ""),
        (json!([1, 2]), "[1,2]"),
    ];
    for (value, want) in cases {
        let ctx = ActionContext::default().with_item("k", "K", Some(&value));
        assert_eq!(ctx.token("item_value").unwrap(), want, "value={value}");
    }
}

#[test]
fn context_shell_command_respects_shell_mode() {
    let ctx = ActionContext::from_output_path(Some(Path::new("/tmp/a.json")));

    // shell = true:只替换 command 整串,args 原样(shell 模式下 args 被忽略).
    let sh = shell_command("cp ${output_path} /tmp/b", &["${output_path}"], true);
    let got = ctx.resolve_shell_command(&sh);
    assert_eq!(got.command, "cp /tmp/a.json /tmp/b");
    assert_eq!(got.args, vec!["${output_path}".to_string()]);

    // shell = false:只替换 args,command 原样(可执行文件路径不该被改写).
    let direct = shell_command("${output_path}", &["-f", "${output_path}"], false);
    let got = ctx.resolve_shell_command(&direct);
    assert_eq!(got.command, "${output_path}");
    assert_eq!(got.args, vec!["-f".to_string(), "/tmp/a.json".to_string()]);
}

#[test]
fn context_resolve_preserves_multibyte_text() {
    let ctx = ActionContext::default().with_titles(Some("标题"), None);
    assert_eq!(ctx.resolve("中文${manifest_title}中文"), "中文标题中文");
    assert_eq!(ctx.resolve("emoji 🚀 ${nope} 尾"), "emoji 🚀 ${nope} 尾");
}

// =============================================================================
// 2. DSL 解析:三种 trigger + 旧写法别名
// =============================================================================

#[test]
fn dsl_save_action_parses_full_policy() {
    let s = parse_toml(
        r##"
[actions.sync]
trigger = "save"
timeout_ms = 5000
stop_on_error = true
cwd = "${output_dir}"
stdin = "y\n"
success_text = "同步完成"

[actions.sync.env]
TARGET = "prod"

[actions.sync.when]
file_exists = "${output_path}"

[actions.sync.retry]
attempts = 3
delay_ms = 100
backoff = "exponential"

[actions.sync.blocking]
text = "同步中…"

[[actions.sync.commands]]
command = "rsync"
args = ["-a", "${output_path}", "nas:/b/"]
serial = true
timeout_ms = 1500
retry = { attempts = 2, delay_ms = 50 }

[[actions.sync.commands]]
command = "echo done"
shell = true
"##,
    );
    let book = s.actions.as_ref().expect("应有 action 注册表");
    let a = &book["sync"];

    assert_eq!(a.name, "sync", "name 由表名注入");
    assert_eq!(a.trigger, ActionTrigger::Save);
    assert!(a.label.is_none());
    assert!(a.enabled);
    assert_eq!(a.policy.timeout_ms, Some(5000));
    assert!(a.policy.stop_on_error);
    assert!(!a.policy.parallel, "未声明 → 顺序执行");
    assert_eq!(a.policy.cwd.as_deref(), Some(Path::new("${output_dir}")));
    assert_eq!(a.policy.stdin.as_deref(), Some("y\n"));
    assert_eq!(a.policy.env.get("TARGET").map(String::as_str), Some("prod"));
    assert_eq!(
        a.policy.retry.as_ref().map(|r| r.attempts),
        Some(3),
        "整批 retry"
    );
    assert_eq!(
        a.policy.retry.as_ref().map(|r| r.backoff),
        Some(RetryBackoff::Exponential)
    );
    assert!(a.policy.when.is_some());
    assert_eq!(a.feedback.success_text.as_deref(), Some("同步完成"));
    assert_eq!(
        a.blocking.as_ref().and_then(|b| b.text.as_deref()),
        Some("同步中…")
    );

    assert_eq!(a.commands.len(), 2);
    // flatten:ShellCommand 的字段与 ActionCommand 自己的字段平铺在同一层.
    assert_eq!(a.commands[0].shell.command, "rsync");
    assert_eq!(a.commands[0].shell.args.len(), 3);
    assert!(a.commands[0].shell.serial);
    assert!(!a.commands[0].shell.shell);
    assert_eq!(a.commands[0].timeout_ms, Some(1500));
    assert_eq!(a.commands[0].retry.as_ref().map(|r| r.attempts), Some(2));
    assert!(a.commands[1].shell.shell);
    assert_eq!(
        a.commands[1].timeout_ms,
        Some(DEFAULT_POST_SAVE_TIMEOUT_MS),
        "未声明 → validate 阶段归一化填默认值"
    );
}

#[test]
fn dsl_click_action_is_lowered_to_field_button() {
    let s = parse_toml(
        r##"
[[configs]]
key = "log_level"
label = "日志级别"
type = "string_enum"
default = "info"
options = ["debug", "info"]

[actions.reset]
trigger = "click"
item = "log_level"
label = "重置"
confirm = true
confirm_message = "确认重置?"
size = 14.0
color = "#0066CC"
pending_text = "正在重置…"

[[actions.reset.commands]]
command = "echo"
args = ["reset"]
"##,
    );
    // 降级产物:字段上真的多了一个按钮,ui.rs 零改动.
    let actions = s.configs[0].actions.as_ref().expect("按钮应被降级出来");
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].label, "重置");
    assert_eq!(actions[0].size, Some(14.0));
    assert_eq!(actions[0].color.as_deref(), Some("#0066CC"));
    assert!(actions[0].confirm);
    assert_eq!(actions[0].confirm_message.as_deref(), Some("确认重置?"));
    assert_eq!(actions[0].pending_text.as_deref(), Some("正在重置…"));
    assert_eq!(actions[0].commands.len(), 1);
    assert_eq!(actions[0].commands[0].command, "echo");

    // 富策略留在注册表里,靠 button_index 对回用户点的是第几个按钮.
    let book = s.actions.as_ref().unwrap();
    let spec = &book["reset"];
    assert_eq!(spec.trigger, ActionTrigger::Click);
    assert_eq!(spec.item.as_deref(), Some("log_level"));
    assert_eq!(spec.button_index, Some(0));

    // 下标对齐:book 的按钮序与 item.actions 逐位对应.
    let listed = book.click_specs("log_level");
    assert_eq!(listed.len(), actions.len());
    assert_eq!(listed[0].name, "reset");
}

/// DSL click 按钮必须追加到 `all_items()` 取的那一份字段上.
///
/// 同一 key 同时出现在顶层 `configs` 与 `group.items` 时"group 版本赢" ——
/// 渲染、state、落盘都取 group 那份.降级阶段若按"先找顶层"定位,按钮会挂到
/// 不参与渲染的那一份,界面上凭空少一个按钮.
#[test]
fn dsl_click_button_lands_on_the_item_all_items_picks() {
    let (s, warnings) = parse_schema_with_warnings(
        r##"{
            "configs":[{"key":"x","label":"Top","type":"integer","default":1}],
            "groups":[{"key":"g","label":"G","items":[
                {"key":"x","label":"Group","type":"string","default":"hello"}
            ]}],
            "actions":{"b":{
                "trigger":"click","item":"x","label":"Run",
                "commands":[{"command":"true","shell":false}]
            }}
        }"##,
        None,
    );
    assert!(warnings.is_empty(), "不该有解析告警:{warnings:?}");

    let rendered = s
        .all_items()
        .into_iter()
        .find(|i| i.key == "x")
        .expect("x 该保留");
    assert_eq!(
        rendered.actions.as_ref().map_or(0, Vec::len),
        1,
        "DSL 按钮该挂在 all_items 取的那一份(group)上"
    );
    assert_eq!(
        s.actions.as_ref().expect("注册表")["b"].button_index,
        Some(0)
    );
}

#[test]
fn dsl_load_action_parses() {
    let s = parse_toml(
        r##"
[actions.bootstrap]
trigger = "load"
timeout_ms = 1000

[[actions.bootstrap.commands]]
command = "git"
args = ["pull", "--ff-only"]
"##,
    );
    let a = &s.actions.as_ref().unwrap()["bootstrap"];
    assert_eq!(a.trigger, ActionTrigger::Load);
    assert_eq!(a.commands[0].shell.command, "git");
    // 没有任何字段被降级成按钮.
    assert!(s.configs.is_empty());
}

#[test]
fn legacy_post_save_is_registered_in_book() {
    let s = parse_toml(
        r##"
[post_save]
enabled = true
timeout_ms = 7000
stop_on_error = true
blocking = true
blocking_text = "执行中…"

[[post_save.commands]]
command = "echo"
args = ["saved"]
"##,
    );
    let book = s.actions.as_ref().expect("旧 post_save 必须也进注册表");
    let a = &book["post_save"];
    assert_eq!(a.trigger, ActionTrigger::Save);
    assert_eq!(a.commands.len(), 1);
    assert_eq!(a.commands[0].shell.command, "echo");
    assert!(a.policy.stop_on_error);
    assert_eq!(
        a.blocking.as_ref().and_then(|b| b.text.as_deref()),
        Some("执行中…")
    );
}

#[test]
fn legacy_item_actions_get_stable_button_indices() {
    let s = parse_toml(
        r##"
[[configs]]
key = "k"
label = "K"
type = "boolean"
default = true

[[configs.actions]]
label = "a0"
[[configs.actions.commands]]
command = "echo"

[[configs.actions]]
label = "a1"
[[configs.actions.commands]]
command = "echo"

[actions.dsl_click]
trigger = "click"
item = "k"
label = "dsl"
[[actions.dsl_click.commands]]
command = "echo"
"##,
    );
    let actions = s.configs[0].actions.as_ref().unwrap();
    // 旧写法两个 + DSL 一个,DSL 追加在末尾.
    assert_eq!(actions.len(), 3);
    assert_eq!(actions[0].label, "a0");
    assert_eq!(actions[1].label, "a1");
    assert_eq!(actions[2].label, "dsl");

    let book = s.actions.as_ref().unwrap();
    let listed = book.click_specs("k");
    assert_eq!(listed.len(), 3);
    // 逐位对齐:click_specs[i] 就是 item.actions[i].
    for (i, spec) in listed.iter().enumerate() {
        assert_eq!(
            spec.button_index,
            Some(i),
            "click_specs 顺序必须与 item.actions 下标一致"
        );
        assert_eq!(spec.label.as_deref(), Some(actions[i].label.as_str()));
    }
}

#[test]
fn dsl_click_with_unknown_item_is_dropped_without_panic() {
    let s = parse_toml(
        r##"
[[configs]]
key = "k"
label = "K"
type = "boolean"
default = true

[actions.orphan]
trigger = "click"
item = "no_such_key"
label = "B"
[[actions.orphan.commands]]
command = "echo"
"##,
    );
    assert!(
        s.configs[0].actions.as_ref().is_none_or(|a| a.is_empty()),
        "指向不存在字段的按钮不应被渲染"
    );
    assert!(
        s.actions.as_ref().is_none_or(|b| !b.contains_key("orphan")),
        "非法条目应从注册表移除"
    );
}

#[test]
fn dsl_click_without_item_is_dropped() {
    let s = parse_toml(
        r##"
[[configs]]
key = "k"
label = "K"
type = "boolean"
default = true

[actions.no_item]
trigger = "click"
label = "B"
[[actions.no_item.commands]]
command = "echo"
"##,
    );
    assert!(s.configs[0].actions.as_ref().is_none_or(|a| a.is_empty()));
}

#[test]
fn dsl_click_without_label_is_dropped() {
    let s = parse_toml(
        r##"
[[configs]]
key = "k"
label = "K"
type = "boolean"
default = true

[actions.no_label]
trigger = "click"
item = "k"
[[actions.no_label.commands]]
command = "echo"
"##,
    );
    assert!(s.configs[0].actions.as_ref().is_none_or(|a| a.is_empty()));
}

#[test]
fn disabled_action_is_dropped() {
    let s = parse_toml(
        r##"
[actions.off]
trigger = "save"
enabled = false
[[actions.off.commands]]
command = "echo"
"##,
    );
    assert!(s.actions.is_none(), "enabled=false 应整条丢弃");
}

#[test]
fn parallel_with_serial_command_is_forced_off() {
    let s = parse_toml(
        r##"
[actions.x]
trigger = "save"
parallel = true
[[actions.x.commands]]
command = "rsync"
serial = true
"##,
    );
    let a = &s.actions.as_ref().unwrap()["x"];
    assert!(
        !a.policy.parallel,
        "含 serial 命令时 parallel 必须被强制关闭(serial 优先)"
    );
    assert!(a.has_serial_command());
    assert_eq!(a.serial_key().as_deref(), Some("rsync"));
}

#[test]
fn group_item_click_action_works() {
    // 回归:历史上 SchemaSession::run_action 用 schema.configs 直查,
    // groups[].items 里的按钮点了会报"未找到 item".降级 pass 必须走 all_items().
    let s = parse_toml(
        r##"
[[groups]]
key = "g"
label = "G"

[[groups.items]]
key = "inner"
label = "内部字段"
type = "boolean"
default = true

[actions.inner_click]
trigger = "click"
item = "inner"
label = "跑一下"
[[actions.inner_click.commands]]
command = "echo"
"##,
    );
    let items = &s.groups.as_ref().unwrap()[0].items;
    assert_eq!(
        items[0].actions.as_ref().map(Vec::len),
        Some(1),
        "group 内字段的按钮必须被降级出来"
    );
    let book = s.actions.as_ref().unwrap();
    assert_eq!(book.click_specs("inner").len(), 1);
}

#[test]
fn dsl_click_accepts_legacy_action_keys_verbatim() {
    // 新写法是旧 [[configs.actions]] 的**严格超集**:同一块配置只多 trigger / item
    // 两行,其余键逐字照抄.这条性质是 DSL 设计的核心承诺,不能悄悄退化.
    let legacy = r##"
[[configs]]
key = "k"
label = "K"
type = "boolean"
default = true

[[configs.actions]]
label = "upload"
size = 18.0
color = "#0066CC"
background = "#E6F2FF"
timeout_ms = 15000
stop_on_error = true
pending_text = "上传中…"
pending_background = "#82B4E6"
success_text = "上传完成"
success_background = "#4FA85F"
confirm = true
confirm_message = "确认上传?"

[[configs.actions.commands]]
command = "echo"
args = ["hi"]
"##;
    let dsl = legacy
        .replace(
            "[[configs.actions]]",
            "[actions.upload]\ntrigger = \"click\"\nitem = \"k\"",
        )
        .replace(
            "[[configs.actions.commands]]",
            "[[actions.upload.commands]]",
        );

    let legacy_schema = parse_toml(legacy);
    let dsl_schema = parse_toml(&dsl);
    let l = &legacy_schema.configs[0].actions.as_ref().unwrap()[0];
    let d = &dsl_schema.configs[0].actions.as_ref().unwrap()[0];

    assert_eq!(l.label, d.label);
    assert_eq!(l.size, d.size);
    assert_eq!(l.color, d.color);
    assert_eq!(l.background, d.background);
    assert_eq!(l.timeout_ms, d.timeout_ms);
    assert_eq!(l.stop_on_error, d.stop_on_error);
    assert_eq!(l.pending_text, d.pending_text);
    assert_eq!(l.pending_background, d.pending_background);
    assert_eq!(l.success_text, d.success_text);
    assert_eq!(l.success_background, d.success_background);
    assert_eq!(l.confirm, d.confirm);
    assert_eq!(l.confirm_message, d.confirm_message);
    assert_eq!(l.commands, d.commands);
    assert_eq!(*l, *d, "两种写法必须产生逐字段相同的按钮");
}

#[test]
fn empty_dsl_book_stays_none() {
    let s = parse_toml(
        r##"
[[configs]]
key = "k"
label = "K"
type = "boolean"
default = true
"##,
    );
    assert!(s.actions.is_none(), "没有 action 时不应留下空表");
}

// =============================================================================
// 3. 归一化等价性
// =============================================================================

#[test]
fn from_post_save_rejects_disabled_and_empty() {
    let disabled = post_save_config(vec![shell_command("echo", &[], false)], false);
    assert!(ActionSpec::from_post_save(&disabled).is_none());

    let empty = post_save_config(vec![], true);
    assert!(ActionSpec::from_post_save(&empty).is_none());

    let blank = post_save_config(vec![shell_command("   ", &[], false)], true);
    assert!(
        ActionSpec::from_post_save(&blank).is_none(),
        "空白命令等于没命令"
    );
}

#[test]
fn from_post_save_preserves_timeout_and_blocking() {
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![shell_command("echo", &[], false)],
        timeout_ms: Some(1234),
        stop_on_error: true,
        blocking: true,
        blocking_text: Some("等着".into()),
        blocking_background: Some("#000".into()),
        blocking_color: Some("#fff".into()),
        blocking_size: Some(20.0),
    };
    let spec = ActionSpec::from_post_save(&cfg).expect("应可归一化");
    assert_eq!(spec.default_timeout_ms(), 1234);
    assert!(spec.policy.stop_on_error);
    let b = spec.blocking.as_ref().expect("blocking=true → Some");
    assert_eq!(b.text.as_deref(), Some("等着"));
    assert_eq!(b.size, Some(20.0));
}

#[test]
fn timeout_precedence_is_command_then_policy_then_default() {
    let cfg = PostSaveConfig {
        timeout_ms: Some(5000),
        ..post_save_config(vec![shell_command("echo", &[], false)], true)
    };
    let spec = ActionSpec::from_post_save(&cfg).unwrap();

    let cmd_override = configen::schema::ActionCommand {
        shell: shell_command("echo", &[], false),
        timeout_ms: Some(1500),
        when: None,
        retry: None,
    };
    let cmd_plain =
        configen::schema::ActionCommand::from_shell_command(&shell_command("echo", &[], false));

    assert_eq!(spec.timeout_for(&cmd_override).as_millis(), 1500);
    assert_eq!(spec.timeout_for(&cmd_plain).as_millis(), 5000);

    // 全缺省 → DEFAULT
    let bare = ActionSpec::from_item_action(
        &item_action("x", vec![shell_command("echo", &[], false)]),
        0,
    );
    assert_eq!(
        bare.timeout_for(&cmd_plain).as_millis() as u64,
        DEFAULT_POST_SAVE_TIMEOUT_MS
    );

    // 越界值静默回退默认.
    let bogus = ActionSpec::from_item_action(
        &configen::schema::ItemAction {
            timeout_ms: Some(0),
            ..item_action("x", vec![shell_command("echo", &[], false)])
        },
        0,
    );
    assert_eq!(
        bogus.timeout_for(&cmd_plain).as_millis() as u64,
        DEFAULT_POST_SAVE_TIMEOUT_MS
    );
}

#[test]
fn retry_precedence_is_command_then_policy_then_none() {
    let mut spec = ActionSpec::from_item_action(
        &item_action("x", vec![shell_command("echo", &[], false)]),
        0,
    );
    let plain =
        configen::schema::ActionCommand::from_shell_command(&shell_command("echo", &[], false));
    assert_eq!(spec.retry_for(&plain).attempts, 1, "缺省不重试");

    spec.policy.retry = Some(RetryPolicy {
        attempts: 3,
        delay_ms: 10,
        backoff: RetryBackoff::Linear,
    });
    assert_eq!(spec.retry_for(&plain).attempts, 3);

    let mut with_override = plain.clone();
    with_override.retry = Some(RetryPolicy {
        attempts: 5,
        ..RetryPolicy::default()
    });
    assert_eq!(spec.retry_for(&with_override).attempts, 5, "单条覆盖优先");
}

#[test]
fn retry_backoff_schedule() {
    let none = RetryPolicy {
        attempts: 3,
        delay_ms: 100,
        backoff: RetryBackoff::None,
    };
    assert_eq!(none.delay_before(2).as_millis(), 100);
    assert_eq!(none.delay_before(3).as_millis(), 100);

    let linear = RetryPolicy {
        backoff: RetryBackoff::Linear,
        ..none.clone()
    };
    assert_eq!(linear.delay_before(2).as_millis(), 100);
    assert_eq!(linear.delay_before(3).as_millis(), 200);

    let exp = RetryPolicy {
        backoff: RetryBackoff::Exponential,
        ..none
    };
    assert_eq!(exp.delay_before(2).as_millis(), 100);
    assert_eq!(exp.delay_before(3).as_millis(), 200);
    assert_eq!(exp.delay_before(4).as_millis(), 400);

    // 首次执行不等待.
    assert_eq!(exp.delay_before(1).as_millis(), 0);
}

#[test]
fn resolve_commands_filters_by_when_and_substitutes() {
    let s = parse_toml(
        r##"
[actions.x]
trigger = "save"

[[actions.x.commands]]
command = "echo"
args = ["always"]

[[actions.x.commands]]
command = "echo"
args = ["conditional"]
when = { env_set = "SHOULD_NOT_BE_SET_12345" }
"##,
    );
    let spec = &s.actions.as_ref().unwrap()["x"];
    let ctx = ActionContext::from_output_path(Some(Path::new("/tmp/a.json")));
    let state = minimal_state();
    let lookup = |_: &str| None;
    let env_ctx = WhenEnv::new(&state).with_env(&lookup);

    let resolved = spec.resolve_commands(&ctx, &env_ctx);
    assert_eq!(resolved.len(), 2);
    assert!(!resolved[0].skipped);
    assert!(resolved[1].skipped, "when 不满足 → 标记 skipped");
    // 未 skipped 的那条命令照常可用.
    assert_eq!(resolved[0].shell.command, "echo");
}

#[test]
fn resolve_env_cwd_stdin_substitute_placeholders() {
    let s = parse_toml(
        r##"
[actions.x]
trigger = "save"
cwd = "${output_dir}"
stdin = "path=${output_file}"

[actions.x.env]
OUT = "${output_path}"

[[actions.x.commands]]
command = "echo"
"##,
    );
    let spec = &s.actions.as_ref().unwrap()["x"];
    let ctx = ActionContext::from_output_path(Some(Path::new("/tmp/out/a.json")));

    assert_eq!(
        spec.resolve_cwd(&ctx).as_deref(),
        Some(Path::new("/tmp/out"))
    );
    assert_eq!(spec.resolve_stdin(&ctx).as_deref(), Some("path=a.json"));
    assert_eq!(
        spec.resolve_env(&ctx).get("OUT").map(String::as_str),
        Some("/tmp/out/a.json")
    );
}

// =============================================================================
// 4. when 条件
// =============================================================================

#[test]
fn when_none_is_always_true() {
    let state = minimal_state();
    let ctx = ActionContext::default();
    let env_ctx = WhenEnv::new(&state);
    assert!(evaluate_action_when(None, &ctx, &env_ctx));
}

#[test]
fn when_state_delegates_to_show_when() {
    let state = minimal_state();
    let ctx = ActionContext::default();
    let env_ctx = WhenEnv::new(&state);

    // equals 一个不存在的 key 且非 null → false
    let miss = ActionWhen {
        state: Some(configen::schema::ShowWhenSpec::Single(
            configen::schema::ShowWhenClause {
                key: "nope".into(),
                equals: json!(1),
            },
        )),
        ..ActionWhen::default()
    };
    assert!(!evaluate_action_when(Some(&miss), &ctx, &env_ctx));

    // equals null 且 key 不存在 → true(与 show_when 的"不存在视为 Null"一致)
    let null_ok = ActionWhen {
        state: Some(configen::schema::ShowWhenSpec::Single(
            configen::schema::ShowWhenClause {
                key: "nope".into(),
                equals: json!(null),
            },
        )),
        ..ActionWhen::default()
    };
    assert!(evaluate_action_when(Some(&null_ok), &ctx, &env_ctx));
}

#[test]
fn when_env_set_and_equals() {
    let state = minimal_state();
    let ctx = ActionContext::default();
    let present = |k: &str| (k == "HAS").then(|| "v".to_string());
    let empty = |k: &str| (k == "EMPTY").then(String::new);
    let none = |_: &str| None;

    let set_has = ActionWhen {
        env_set: Some("HAS".into()),
        ..ActionWhen::default()
    };
    assert!(evaluate_action_when(
        Some(&set_has),
        &ctx,
        &WhenEnv::new(&state).with_env(&present)
    ));

    // 空串不算"已设置"
    let set_empty = ActionWhen {
        env_set: Some("EMPTY".into()),
        ..ActionWhen::default()
    };
    assert!(!evaluate_action_when(
        Some(&set_empty),
        &ctx,
        &WhenEnv::new(&state).with_env(&empty)
    ));
    assert!(!evaluate_action_when(
        Some(&set_has),
        &ctx,
        &WhenEnv::new(&state).with_env(&none)
    ));

    let eq = ActionWhen {
        env_equals: Some(EnvEquals {
            key: "HAS".into(),
            value: "v".into(),
        }),
        ..ActionWhen::default()
    };
    assert!(evaluate_action_when(
        Some(&eq),
        &ctx,
        &WhenEnv::new(&state).with_env(&present)
    ));

    let eq_wrong = ActionWhen {
        env_equals: Some(EnvEquals {
            key: "HAS".into(),
            value: "other".into(),
        }),
        ..ActionWhen::default()
    };
    assert!(!evaluate_action_when(
        Some(&eq_wrong),
        &ctx,
        &WhenEnv::new(&state).with_env(&present)
    ));
}

#[test]
fn when_file_exists_and_missing_honor_base_dir() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("here.txt"), b"x").unwrap();

    let state = minimal_state();
    let ctx = ActionContext::default();
    let env_ctx = WhenEnv::new(&state).with_base(Some(dir.path()));

    let exists = ActionWhen {
        file_exists: Some("here.txt".into()),
        ..ActionWhen::default()
    };
    assert!(evaluate_action_when(Some(&exists), &ctx, &env_ctx));

    let missing = ActionWhen {
        file_missing: Some("nope.txt".into()),
        ..ActionWhen::default()
    };
    assert!(evaluate_action_when(Some(&missing), &ctx, &env_ctx));

    let wrong = ActionWhen {
        file_exists: Some("nope.txt".into()),
        ..ActionWhen::default()
    };
    assert!(!evaluate_action_when(Some(&wrong), &ctx, &env_ctx));
}

#[test]
fn when_file_path_substitutes_output_placeholder() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.json");
    std::fs::write(&out, b"{}").unwrap();

    let state = minimal_state();
    let ctx = ActionContext::from_output_path(Some(&out));

    let w = ActionWhen {
        file_exists: Some("${output_path}".into()),
        ..ActionWhen::default()
    };
    assert!(evaluate_action_when(Some(&w), &ctx, &WhenEnv::new(&state)));

    let gone = ActionWhen {
        file_exists: Some("${output_dir}/nope.json".into()),
        ..ActionWhen::default()
    };
    assert!(!evaluate_action_when(
        Some(&gone),
        &ctx,
        &WhenEnv::new(&state)
    ));
}

#[test]
fn when_top_level_fields_are_anded() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"x").unwrap();

    let state = minimal_state();
    let ctx = ActionContext::default();

    let both_ok = ActionWhen {
        file_exists: Some("a.txt".into()),
        env_set: Some("HAS".into()),
        ..ActionWhen::default()
    };
    let present = |k: &str| (k == "HAS").then(|| "1".to_string());
    let none = |_: &str| None;

    assert!(evaluate_action_when(
        Some(&both_ok),
        &ctx,
        &WhenEnv::new(&state)
            .with_env(&present)
            .with_base(Some(dir.path()))
    ));
    // 一个不成立 → 整条不成立
    assert!(!evaluate_action_when(
        Some(&both_ok),
        &ctx,
        &WhenEnv::new(&state)
            .with_env(&none)
            .with_base(Some(dir.path()))
    ));
}

#[test]
fn when_all_any_not() {
    let state = minimal_state();
    let ctx = ActionContext::default();
    let present = |k: &str| (k == "A").then(|| "1".to_string());
    let env_ctx = WhenEnv::new(&state).with_env(&present);

    let a_ok = ActionWhen {
        env_set: Some("A".into()),
        ..ActionWhen::default()
    };
    let b_missing = ActionWhen {
        env_set: Some("B".into()),
        ..ActionWhen::default()
    };

    let all_fail = ActionWhen {
        all: Some(vec![a_ok.clone(), b_missing.clone()]),
        ..ActionWhen::default()
    };
    assert!(!evaluate_action_when(Some(&all_fail), &ctx, &env_ctx));

    let any_ok = ActionWhen {
        any: Some(vec![a_ok.clone(), b_missing.clone()]),
        ..ActionWhen::default()
    };
    assert!(evaluate_action_when(Some(&any_ok), &ctx, &env_ctx));

    let not_ok = ActionWhen {
        not: Some(Box::new(b_missing.clone())),
        ..ActionWhen::default()
    };
    assert!(evaluate_action_when(Some(&not_ok), &ctx, &env_ctx));

    // 空 all = 成立;空 any = 不成立
    let empty_all = ActionWhen {
        all: Some(vec![]),
        ..ActionWhen::default()
    };
    assert!(evaluate_action_when(Some(&empty_all), &ctx, &env_ctx));
    let empty_any = ActionWhen {
        any: Some(vec![]),
        ..ActionWhen::default()
    };
    assert!(!evaluate_action_when(Some(&empty_any), &ctx, &env_ctx));
}

#[test]
fn when_deserializes_from_toml_nested_forms() {
    let s = parse_toml(
        r##"
[actions.x]
trigger = "save"
[[actions.x.commands]]
command = "echo"
when = { any = [ { env_set = "A" }, { file_exists = "/nope" } ] }
"##,
    );
    let w = s.actions.as_ref().unwrap()["x"].commands[0]
        .when
        .as_ref()
        .expect("嵌套 when 应能解析");
    assert!(w.any.is_some());
    assert_eq!(w.any.as_ref().unwrap().len(), 2);
}
