use std::fs;

use configen::i18n::Lang;
use configen::io::{
    SchemaSource, load_schema_for, load_schema_with_warning_from, read_output, render_output_json,
    write_output,
};
use configen::schema::{
    ConfigSchema, OutputConfig, OutputFormat, SaveMode, SchemaLoadWarningKind, default_schema,
    parse_schema,
};
use configen::state::AppState;
use serde_json::Value;
use tempfile::tempdir;

#[test]
fn write_output_creates_file_with_schema_keys_only() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("output.json");

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":true},
        {"key":"b","label":"B","type":"string","default":"x"}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("a", serde_json::json!(false));

    write_output(&path, &schema, &state, true, OutputFormat::Json).unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    let v: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(v["a"], serde_json::json!(false));
    assert_eq!(v["b"], serde_json::json!("x"));
    assert_eq!(v.as_object().unwrap().len(), 2);
}

/// 写盘 → 读回:string_list 里的逗号/引号/空串、i64 极值、极大浮点、
/// key_value 空值都不能在往返中变形;键顺序仍按 schema 声明.
#[test]
fn json_round_trip_preserves_field_shapes_and_extremes() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.json");
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"hosts","label":"H","type":"string_list","default":[]},
            {"key":"big","label":"B","type":"integer","default":0},
            {"key":"ratio","label":"R","type":"number","default":1.0},
            {"key":"env","label":"E","type":"key_value","default":{}},
            {"key":"tags","label":"T","type":"multi_enum","default":[],"options":["a","b"]}
        ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("hosts", serde_json::json!(["a,b", "say \"hi\"", ""]));
    state.set("big", serde_json::json!(i64::MAX));
    state.set("ratio", serde_json::json!(1e308));
    state.set("env", serde_json::json!({"EMPTY": "", "lower": "x"}));
    state.set("tags", serde_json::json!(["a", "b"]));

    write_output(&path, &schema, &state, true, OutputFormat::Json).unwrap();
    let back = read_output(&path, &schema, OutputFormat::Json).unwrap();

    // 写盘顺序跟随 schema 声明 —— 脚本会依赖这个稳定顺序.
    let raw = fs::read_to_string(&path).unwrap();
    let pos: Vec<usize> = ["hosts", "big", "ratio", "env", "tags"]
        .iter()
        .map(|k| raw.find(&format!("\"{k}\"")).expect("key 缺失"))
        .collect();
    assert!(
        pos.windows(2).all(|w| w[0] < w[1]),
        "写盘顺序应跟随 schema:{pos:?}"
    );

    for key in ["hosts", "big", "ratio", "env", "tags"] {
        assert_eq!(back.get(key), state.get(key), "{key} 往返后变了");
    }
}

#[test]
fn write_output_overwrites_existing() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("output.json");
    fs::write(&path, r#"{"old":"data","a":1}"#).unwrap();

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"integer","default":1}
    ]}"#,
    );
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    let v: Value = serde_json::from_str(&raw).unwrap();
    let obj = v.as_object().unwrap();
    assert!(!obj.contains_key("old"));
    assert!(obj.contains_key("a"));
}

#[test]
fn write_output_is_pretty() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("output.json");

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"string","default":"x"}
    ]}"#,
    );
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains('\n'));
}

#[test]
fn write_output_creates_parents() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("sub/dir/that/does/not/exist/output.json");

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":true}
    ]}"#,
    );
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).unwrap();

    assert!(path.is_file());
}

/// `write_output` 的 `create_parents` / `format` 直接来自调用方 —— 原先还有一个
/// `write_output_from_cfg` 只是把 `OutputConfig` 拆成这两个参数再转调,生产侧没有
/// 任何调用点,删掉之后这里直接用 `write_output` 守住同样的行为.
#[test]
fn write_output_creates_missing_parents() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("nested").join("out.json");
    let _cfg = OutputConfig {
        path: path.clone(),
        create_parents: true,
        reload_policy: configen::schema::ReloadPolicy::None,
        save_mode: SaveMode::Auto,
        auto_save_interval_ms: Some(150),
        format: OutputFormat::Json,
        history: false,
        history_limit: 20,
    };
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"x","label":"X","type":"string","default":"hello"}
    ]}"#,
    );
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains("hello"));
    assert!(path.parent().is_some_and(|p| p.is_dir()));
}

#[test]
fn load_schema_uses_default_when_no_file() {
    // 全部位置都指向空临时目录,不碰进程级 HOME / CONFIGEN_SCHEMA / cwd.
    let home_dir = tempdir().unwrap();
    let work_dir = tempdir().unwrap();
    let (schema, source, _warning) = load_schema_with_warning_from(
        Some(work_dir.path().join("nope.json")),
        Some(work_dir.path().to_path_buf()),
        None,
        Some(home_dir.path().to_path_buf()),
    );

    assert!(matches!(source, SchemaSource::Builtin));
    // 默认 schema 项数 = default_schema().configs.len()(避免以后加 multiline 例子又碎)
    assert_eq!(schema.configs.len(), default_schema().configs.len());
    assert!(
        schema.output.is_some(),
        "内置默认 schema 应该有 output path"
    );
}

#[test]
fn load_schema_picks_env_var_path() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("my_schema.json");
    fs::write(
        &p,
        r#"{"output":{"path":"/tmp/foo.json","create_parents":true},"configs":[{"key":"k","label":"K","type":"boolean","default":false}]}"#,
    )
    .unwrap();
    let (schema, source, _warning) =
        load_schema_with_warning_from(Some(p.clone()), None, None, None);
    assert!(matches!(source, SchemaSource::File(_)));
    assert_eq!(schema.configs[0].key, "k");
    assert_eq!(
        schema.output.unwrap().path.to_str().unwrap(),
        "/tmp/foo.json"
    );
}

// ============================================================================
// reveal_in_file_manager 测试
// 关键:使用 RecordingReveal mock,绝不真的去 fork `open -R` 弹 Finder.
// ============================================================================

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use configen::io::{RevealExecutor, reveal_in_file_manager_with, reveal_target};

#[derive(Default)]
struct RecordingReveal {
    targets: RefCell<Vec<PathBuf>>,
    fail: bool,
}

impl RevealExecutor for RecordingReveal {
    fn reveal(&self, target: &Path) -> anyhow::Result<()> {
        self.targets.borrow_mut().push(target.to_path_buf());
        if self.fail {
            anyhow::bail!("mock 故意失败")
        } else {
            Ok(())
        }
    }
}

#[test]
fn reveal_target_returns_path_for_existing() {
    // /tmp 在三大平台都存在
    let p = PathBuf::from("/tmp");
    assert_eq!(reveal_target(&p), Some(PathBuf::from("/tmp")));
}

#[test]
fn reveal_target_falls_back_to_existing_parent() {
    let p = PathBuf::from("/tmp/configen_definitely_does_not_exist_xyz_12345");
    let r = reveal_target(&p);
    assert_eq!(r, Some(PathBuf::from("/tmp")));
}

#[test]
fn reveal_target_returns_none_for_empty() {
    let p = PathBuf::from("");
    assert_eq!(reveal_target(&p), None);
}

#[test]
fn reveal_target_returns_none_for_rootless_garbage() {
    // 完全没有父目录且自身也不存在(这里手动构造一个怪路径)
    // 实际上一个 Path 总是有 parent(),所以这条只验证空 path
    let p = PathBuf::from("");
    assert!(reveal_target(&p).is_none());
}

#[test]
fn reveal_in_file_manager_uses_executor_for_existing_path() {
    // 不真的 fork open -R:用 mock
    let exec = RecordingReveal::default();
    let p = PathBuf::from("/tmp");
    let r = reveal_in_file_manager_with(&p, &exec);
    assert!(r.is_ok(), "mock 应成功:{r:?}");
    assert_eq!(*exec.targets.borrow(), vec![PathBuf::from("/tmp")]);
}

#[test]
fn reveal_in_file_manager_falls_back_to_existing_parent() {
    let exec = RecordingReveal::default();
    let p = PathBuf::from("/tmp/configen_no_such_file_xyz_99999");
    let r = reveal_in_file_manager_with(&p, &exec);
    assert!(r.is_ok());
    // 应回退到 /tmp
    assert_eq!(*exec.targets.borrow(), vec![PathBuf::from("/tmp")]);
}

#[test]
fn reveal_in_file_manager_errors_on_empty_path() {
    let exec = RecordingReveal::default();
    let p = PathBuf::from("");
    let r = reveal_in_file_manager_with(&p, &exec);
    assert!(r.is_err(), "空路径应返回错误");
    // 没真去 reveal
    assert!(exec.targets.borrow().is_empty());
}

#[test]
fn reveal_in_file_manager_propagates_executor_error() {
    let exec = RecordingReveal {
        fail: true,
        ..Default::default()
    };
    let p = PathBuf::from("/tmp");
    let r = reveal_in_file_manager_with(&p, &exec);
    assert!(r.is_err());
    assert!(r.unwrap_err().to_string().contains("mock 故意失败"));
}

// ============================================================================
// read_output 边界测试
// ============================================================================

#[test]
fn read_output_empty_object_returns_empty_map() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("empty.json");
    fs::write(&p, "{}").unwrap();
    let v = read_output(&p, &default_schema(), OutputFormat::Json).unwrap();
    assert!(v.is_empty());
}

/// 带 UTF-8 BOM 的文件要能读 —— 某些编辑器会写 BOM,serde_json / toml 都不跳它.
#[test]
fn read_output_strips_utf8_bom() {
    let dir = tempdir().unwrap();
    let schema =
        parse_schema(r#"{"configs":[{"key":"alpha","label":"A","type":"string","default":""}]}"#);

    let json_path = dir.path().join("bom.json");
    fs::write(&json_path, "\u{feff}{\"alpha\":\"x\"}").unwrap();
    let v = read_output(&json_path, &schema, OutputFormat::Json).expect("JSON 带 BOM 应能读");
    assert_eq!(v.get("alpha").and_then(|v| v.as_str()), Some("x"));

    let toml_path = dir.path().join("bom.toml");
    fs::write(&toml_path, "\u{feff}alpha = \"y\"\n").unwrap();
    let v = read_output(&toml_path, &schema, OutputFormat::Toml).expect("TOML 带 BOM 应能读");
    assert_eq!(v.get("alpha").and_then(|v| v.as_str()), Some("y"));
}

/// 已有 JSON 文件解析不了时,写盘必须拒绝而不是整文件覆盖 —— 否则用户改一个
/// 字段就会把读不懂的那份内容全部销毁(TOML 那条路早已是拒绝语义).
#[test]
fn write_output_refuses_to_overwrite_unparseable_json() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("broken.json");
    let broken = "{\"alpha\": \"x\", // 尾逗号不是合法 JSON\n";
    fs::write(&p, broken).unwrap();

    let schema = parse_schema(
        r#"{"configs":[{"key":"alpha","label":"A","type":"string","default":"default"}]}"#,
    );
    let state = AppState::from_schema(&schema);
    let result = write_output(&p, &schema, &state, true, OutputFormat::Json);

    assert!(result.is_err(), "解析不了的现有文件不该被覆盖");
    assert_eq!(
        fs::read_to_string(&p).unwrap(),
        broken,
        "原文件必须原样保留"
    );
}

/// 现有 JSON **读不出来**(非 UTF-8 / 无读权限)时也必须拒绝覆盖.
///
/// `read_to_string` 的 `.ok()?` 会把 EACCES / InvalidData 一起吞成「没问题」,
/// 而 JSON 写盘是全量重建 —— 一编辑就把看不见的那份内容整个销毁,
/// 界面还报「保存成功」.与上一条「读不懂」同等对待.
#[test]
fn write_output_refuses_to_overwrite_unreadable_json() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("binary.json");
    let raw = vec![0xff, 0xfe, 0x00, 0x41];
    fs::write(&p, &raw).unwrap();

    let schema = parse_schema(
        r#"{"configs":[{"key":"alpha","label":"A","type":"string","default":"default"}]}"#,
    );
    let state = AppState::from_schema(&schema);
    let result = write_output(&p, &schema, &state, true, OutputFormat::Json);

    assert!(result.is_err(), "读不出来的现有文件不该被覆盖");
    assert_eq!(fs::read(&p).unwrap(), raw, "原文件必须原样保留");
}

/// 空文件(或只有空白)没有内容可丢,照常写入.
#[test]
fn write_output_overwrites_empty_json_file() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("empty.json");
    fs::write(&p, "  \n").unwrap();

    let schema = parse_schema(
        r#"{"configs":[{"key":"alpha","label":"A","type":"string","default":"default"}]}"#,
    );
    let state = AppState::from_schema(&schema);
    write_output(&p, &schema, &state, true, OutputFormat::Json).expect("空文件应可写入");
    assert!(fs::read_to_string(&p).unwrap().contains("default"));
}

#[test]
fn read_output_with_null_values_parses_correctly() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("nulls.json");
    // 顶层 JSON 值类型必须与 schema 声明的 type 匹配;null 无法通过 string 校验,
    // 因此新版 read_output 不会把 null 装进 overrides HashMap(由调用方回退 default).
    // 这里保留 JSON 写入侧的合法性验证:能被解析为顶层 object 即可.
    fs::write(&p, r#"{"a": null, "b": null, "c": "not null"}"#).unwrap();
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"a","label":"A","type":"string","default":""},
            {"key":"b","label":"B","type":"string","default":""},
            {"key":"c","label":"C","type":"string","default":""}
        ]}"#,
    );
    let v = read_output(&p, &schema, OutputFormat::Json).unwrap();
    // 只有 string 值"not null"通过类型校验;两个 null 被过滤掉,后续 caller 会用 default.
    assert_eq!(v.len(), 1);
    assert!(!v.contains_key("a"));
    assert!(!v.contains_key("b"));
    assert!(v.get("c").unwrap().is_string());
}

#[test]
fn read_output_with_nested_objects_keeps_them() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("nested.json");
    fs::write(&p, r#"{"nested": {"a": 1, "b": [1,2,3]}, "top": "x"}"#).unwrap();
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"nested","label":"N","type":"string","default":""},
            {"key":"top","label":"T","type":"string","default":""}
        ]}"#,
    );
    let v = read_output(&p, &schema, OutputFormat::Json).unwrap();
    // 新 read_output 永远不把嵌套 object 存进 AppState.values.
    // "nested" 在盘上是 object,不匹配 schema 声明的 string → 跳过.
    // "top" 是 string,匹配 → 加载.
    assert_eq!(v.len(), 1);
    assert!(v.contains_key("top"));
    assert!(!v.contains_key("nested"));
}

#[test]
fn read_output_returns_all_keys() {
    use std::collections::HashMap;
    let dir = tempdir().unwrap();
    let p = dir.path().join("order.json");
    fs::write(&p, r#"{"z":1,"a":2,"m":3}"#).unwrap();
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"z","label":"Z","type":"integer","default":0},
            {"key":"a","label":"A","type":"integer","default":0},
            {"key":"m","label":"M","type":"integer","default":0}
        ]}"#,
    );
    let v = read_output(&p, &schema, OutputFormat::Json).unwrap();
    let mut expected: HashMap<String, i64> = HashMap::new();
    expected.insert("z".into(), 1);
    expected.insert("a".into(), 2);
    expected.insert("m".into(), 3);
    for (k, _) in v.iter() {
        assert!(expected.contains_key(k));
    }
}

#[test]
fn read_output_with_unicode_keys_works() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("unicode.json");
    fs::write(&p, r#"{"你好": "world", "café": "latte"}"#).unwrap();
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"你好","label":"N","type":"string","default":""},
            {"key":"café","label":"C","type":"string","default":""}
        ]}"#,
    );
    let v = read_output(&p, &schema, OutputFormat::Json).unwrap();
    assert_eq!(v.get("你好").unwrap().as_str(), Some("world"));
    assert_eq!(v.get("café").unwrap().as_str(), Some("latte"));
}

#[test]
fn read_output_rejects_array_root() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("array.json");
    fs::write(&p, "[1,2,3]").unwrap();
    let r = read_output(&p, &default_schema(), OutputFormat::Json);
    assert!(r.is_err());
    let err = format!("{:#}", r.unwrap_err());
    assert!(err.contains("顶层必须是 object") || err.contains("object"));
}

#[test]
fn read_output_rejects_invalid_json() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("bad.json");
    fs::write(&p, "{ unclosed").unwrap();
    let r = read_output(&p, &default_schema(), OutputFormat::Json);
    assert!(r.is_err());
    let err = format!("{:#}", r.unwrap_err());
    assert!(err.contains("解析") || err.contains("parse"));
}

#[test]
fn read_output_rejects_empty_file() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("empty.json");
    fs::write(&p, "").unwrap();
    let r = read_output(&p, &default_schema(), OutputFormat::Json);
    assert!(r.is_err());
}

// ============================================================================
// load_schema_with_warning:返回 schema 加载告警
// ============================================================================

#[test]
fn load_schema_with_warning_returns_parse_warning_for_bad_json() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("bad.json");
    // trailing comma → serde parse fail
    fs::write(
        &p,
        r#"{"configs": [{"key":"x","label":"X","type":"boolean","default":true,},]}"#,
    )
    .unwrap();
    // 注入 env 覆盖值,不碰进程级 CONFIGEN_SCHEMA(并发安全).
    let (schema, source, warning) =
        load_schema_with_warning_from(Some(p.clone()), None, None, None);
    // 应该 fallback 到 default_schema
    assert_eq!(schema.configs.len(), default_schema().configs.len());
    // source 仍是 File(path 是用户实际配置文件,方便 UI 提示)
    assert!(matches!(source, SchemaSource::File(_)));
    // 1 个 Parse 告警
    let w = warning.expect("bad JSON 应产生 Parse 告警");
    assert_eq!(w.kind, SchemaLoadWarningKind::Parse);
    assert_eq!(w.path.as_deref(), Some(p.as_path()));
    assert!(!w.detail.render(Lang::Zh).is_empty());
}

#[test]
fn load_schema_with_warning_returns_none_warning_for_valid_json() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("good.json");
    fs::write(
        &p,
        r#"{"output":{"path":"/tmp/x.json"},"configs":[{"key":"k","label":"K","type":"boolean","default":false}]}"#,
    )
    .unwrap();
    let (_schema, source, warning) =
        load_schema_with_warning_from(Some(p.clone()), None, None, None);
    assert!(matches!(source, SchemaSource::File(_)));
    assert!(warning.is_none(), "合法 JSON 不应产生告警");
}

#[test]
fn load_schema_with_warning_reports_not_found_kind_when_no_file() {
    // 全部位置都指向空临时目录:env 指向不存在的文件,cwd/home 都是空目录.
    let home_dir = tempdir().unwrap();
    let work_dir = tempdir().unwrap();
    let (_schema, source, warning) = load_schema_with_warning_from(
        Some(work_dir.path().join("nope.json")),
        Some(work_dir.path().to_path_buf()),
        None,
        Some(home_dir.path().to_path_buf()),
    );
    assert!(matches!(source, SchemaSource::Builtin));
    // 这条行为被有意反转(旧行为:静默回退内置 schema,不弹窗).
    //
    // 旧注释的理由是「首次运行的正常路径,不打扰用户」—— 那个前提是使用者就是
    // 开发者本人,他知道自己在干什么.分发给别人之后前提就不成立了:对方看到一个
    // 功能完好的界面,无从知道自己在编辑内置示例、更不知道改动会写到哪去.
    // 现在必须产生 NotFound,由弹窗 + 面板常驻警示条两处告知.
    let warning = warning.expect("找不到 schema 必须产生告警");
    assert_eq!(warning.kind, SchemaLoadWarningKind::NotFound);
    assert!(
        warning.detail.render(Lang::Zh).contains("均未找到"),
        "detail 要说清是「没找到文件」而不是「读失败」,实际:{:?}",
        warning.detail
    );
}

// ============================================================================
// post_save:保存成功后执行的 shell 命令
// ============================================================================

use configen::io::{CommandRequest, PostSaveSummary, spawn_plan, truncate_for_log};
use configen::schema::{
    ActionContext, ActionPlan, ActionSpec, ItemAction, PostSaveConfig, ShellCommand, WhenEnv,
};
use std::time::Duration;

/// 把一份配置归一成执行计划 —— `plan.commands` 就是执行器最终看到的命令.
///
/// Round 8 之后 `run_post_save_with` 那套「注入 mock executor、再看它收到什么」
/// 的写法已随旧同步执行路径一起删除:`ActionSpec::plan` 产出的 `ResolvedCommand`
/// 是唯一的真相来源,直接断言它即可,不必真跑子进程.
fn plan_of_cfg(cfg: &PostSaveConfig, output_path: &Path) -> ActionPlan {
    let spec = ActionSpec::from_post_save(cfg).expect("配置应可归一化");
    let ctx = ActionContext::from_output_path(Some(output_path));
    spec.plan(&ctx, &WhenEnv::without_state(), Lang::Zh)
}

/// 把 post_save 日志的 sink 指到临时目录(进程级 `OnceLock`,只有第一次调用生效).
///
/// **不指的话失败命令的完整输出会写进用户真实的** `~/.configen/logs/post_save/`:
/// 目录里会混进 `exit 11` / `false` 这类测试垃圾,而每写一份还会按 200 份上限删掉
/// 最旧的一份 —— 用户的旧证据就这样被测试挤掉(实测 `make test` 一轮留下 4 份).
/// `io_action_test.rs` / `log_thread_tag_test.rs` 是同一个做法.
fn isolate_post_save_sink() {
    static SINK: std::sync::Once = std::sync::Once::new();
    SINK.call_once(|| {
        configen::log::configure_post_save(configen::log::PostSaveSink {
            dir: std::env::temp_dir().join(format!("configen-io-test-{}", std::process::id())),
            ..Default::default()
        });
    });
}

/// 同步跑完一份配置并等结果 —— 需要真起子进程看落盘效果的那几个测试用.
fn run_and_wait(cfg: PostSaveConfig) -> PostSaveSummary {
    isolate_post_save_sink();
    let (tx, rx) = std::sync::mpsc::channel::<PostSaveSummary>();
    spawn_plan(plan_of_cfg(&cfg, Path::new("/tmp/x.json")), tx);
    rx.recv_timeout(Duration::from_secs(10))
        .expect("应在 10s 内收到 summary")
}

/// 把一份 `PostSaveConfig` 冻结成计划,
/// 覆盖来源标签后丢给 [`spawn_plan`].
///
/// 生产侧早已只走 `SchemaSession::trigger_action`(它自己构造 `ActionSpec` 与
/// `ActionPlan`),这个兼容壳没有任何生产调用点 —— 留着只会让人以为它支持
/// `env` / `cwd` / `retry` / `when`(它不支持).
fn submit_post_save(
    cfg: PostSaveConfig,
    origin: &str,
    label: Option<String>,
    tx: std::sync::mpsc::Sender<PostSaveSummary>,
) {
    let mut plan = plan_of_cfg(&cfg, Path::new("/tmp/x.json"));
    plan.origin = origin.to_string();
    plan.label = label;
    spawn_plan(plan, tx);
}

/// 两条 `echo hello` / `echo world` 命令的配置(只用来断言计划,不执行).
fn cfg_two_commands() -> PostSaveConfig {
    PostSaveConfig {
        enabled: true,
        commands: vec![
            ShellCommand {
                command: "echo".into(),
                args: vec!["hello".into()],
                shell: false,
                serial: false,
            },
            ShellCommand {
                command: "echo".into(),
                args: vec!["world".into()],
                shell: false,
                serial: false,
            },
        ],
        timeout_ms: Some(5000),
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    }
}

#[test]
fn plan_preserves_command_order_and_arguments() {
    let plan = plan_of_cfg(&cfg_two_commands(), Path::new("/tmp/x.json"));
    assert_eq!(plan.total(), 2);
    assert!(plan.has_runnable());
    assert_eq!(plan.commands[0].shell.command, "echo");
    assert_eq!(plan.commands[0].shell.args, vec!["hello"]);
    assert_eq!(plan.commands[1].shell.command, "echo");
    assert_eq!(plan.commands[1].shell.args, vec!["world"]);
}

#[test]
fn plan_substitutes_output_path_in_args() {
    let cfg = PostSaveConfig {
        commands: vec![ShellCommand {
            command: "reload.sh".into(),
            args: vec!["--config".into(), "${output_path}".into()],
            shell: false,
            serial: false,
        }],
        ..cfg_two_commands()
    };
    let plan = plan_of_cfg(&cfg, Path::new("/tmp/some/output.json"));
    assert_eq!(plan.total(), 1);
    assert_eq!(
        plan.commands[0].shell.args,
        vec!["--config", "/tmp/some/output.json"]
    );
}

#[test]
fn disabled_or_empty_config_yields_no_spec() {
    // 历史上 `run_post_save` 的「未启用 / 空命令 → 什么都不跑」语义,
    // 现在收敛在 `from_post_save` 一处(它同时被保存钩子与按钮两条来源共用).
    assert!(
        ActionSpec::from_post_save(&PostSaveConfig {
            enabled: false,
            ..cfg_two_commands()
        })
        .is_none()
    );
    assert!(
        ActionSpec::from_post_save(&PostSaveConfig {
            commands: vec![],
            ..cfg_two_commands()
        })
        .is_none()
    );
}

#[test]
fn spawn_failure_is_reported_in_summary() {
    // 真跑一条不存在的命令:spawn 失败(而非"退出码非零")必须进 errors,不能被吞掉.
    let cfg = PostSaveConfig {
        commands: vec![ShellCommand {
            command: "/nonexistent/configen-no-such-binary".into(),
            args: vec![],
            shell: false,
            serial: false,
        }],
        ..cfg_two_commands()
    };
    let (tx, rx) = std::sync::mpsc::channel::<PostSaveSummary>();
    spawn_plan(plan_of_cfg(&cfg, Path::new("/tmp/x.json")), tx);
    let summary = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("应收到 summary");
    assert_eq!(summary.total, 1);
    assert_eq!(summary.failed, 1);
    assert!(
        summary.errors[0].exit_code.is_none(),
        "spawn 失败 → exit_code 为 None,实际:{:?}",
        summary.errors[0].exit_code
    );
    if let Some(p) = &summary.errors[0].log_path {
        let _ = std::fs::remove_file(p);
    }
}

#[test]
fn truncate_for_log_short_text_unchanged() {
    assert_eq!(truncate_for_log("hi", 10), "hi");
}

#[test]
fn truncate_for_log_long_text_truncated_with_ellipsis() {
    let s = "a".repeat(50);
    let out = truncate_for_log(&s, 10);
    assert!(out.ends_with("..."));
    // max=10 + 三点 "..." = 13 字符总长
    assert!(out.chars().count() <= 13, "应保留 10 字符 + ...");
}

#[test]
fn truncate_for_log_replaces_newlines() {
    let out = truncate_for_log("a\nb\rc", 10);
    assert_eq!(out, "a b c");
}

// ============================================================================
// shell 模式:把 command 整串交给 /bin/sh -c (Unix) / cmd /C (Windows) 执行
// ============================================================================

#[test]
fn shell_field_defaults_to_false() {
    // 没显式设 shell 时,validate 走普通模式
    let raw = r#"{"post_save":{"enabled":true,"commands":[{"command":"echo","args":["x"]}]},"configs":[]}"#;
    let s = configen::schema::parse_schema(raw);
    let ps = s.post_save.unwrap();
    assert!(!ps.commands[0].shell, "shell 缺省 → false");
}

#[test]
fn shell_field_parses_true() {
    let raw = r#"{"post_save":{"enabled":true,"commands":[{"command":"echo a > /tmp/x","shell":true}]},"configs":[]}"#;
    let s = configen::schema::parse_schema(raw);
    let ps = s.post_save.unwrap();
    assert!(ps.commands[0].shell);
    assert!(
        ps.commands[0].args.is_empty(),
        "shell 模式下 args 也合法但被忽略"
    );
}

#[test]
fn shell_mode_keeps_command_string_intact() {
    let cfg = PostSaveConfig {
        commands: vec![ShellCommand {
            command: "echo saved > /tmp/cfgtest.log".into(),
            args: vec!["ignored-by-sh".into()],
            shell: true,
            serial: false,
        }],
        ..cfg_two_commands()
    };
    let plan = plan_of_cfg(&cfg, Path::new("/tmp/out.json"));
    assert_eq!(
        plan.commands[0].shell.command,
        "echo saved > /tmp/cfgtest.log"
    );
    assert!(
        plan.commands[0].shell.shell,
        "shell 标记要原样透传给执行器(sh -c 包装发生在那里)"
    );
}

#[test]
fn shell_mode_substitutes_placeholders_in_command_string() {
    let cfg = PostSaveConfig {
        commands: vec![ShellCommand {
            command: "deploy ${output_path}".into(),
            args: vec![],
            shell: true,
            serial: false,
        }],
        ..cfg_two_commands()
    };
    let plan = plan_of_cfg(&cfg, Path::new("/var/tmp/cfg/x.json"));
    assert_eq!(plan.commands[0].shell.command, "deploy /var/tmp/cfg/x.json");
    assert!(
        plan.commands[0].shell.args.is_empty(),
        "shell 模式不动 args"
    );
}

#[test]
fn non_shell_mode_keeps_command_and_args_separate() {
    let cfg = PostSaveConfig {
        commands: vec![ShellCommand {
            command: "echo".into(),
            args: vec!["hello".into()],
            shell: false,
            serial: false,
        }],
        ..cfg_two_commands()
    };
    let plan = plan_of_cfg(&cfg, Path::new("/tmp/out.json"));
    assert_eq!(plan.commands[0].shell.command, "echo");
    assert_eq!(plan.commands[0].shell.args, vec!["hello"]);
    assert!(!plan.commands[0].shell.shell);
}

#[cfg(unix)]
#[test]
fn shell_mode_actually_redirects_output_to_file() {
    // 真起 sh -c 验证:echo ... > file 真的写到磁盘
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("out.log");
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: format!("echo hello-from-shell > {}", log.display()),
            args: vec![],
            shell: true,
            serial: false,
        }],
        timeout_ms: Some(5000),
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    let summary = run_and_wait(cfg);
    assert_eq!(summary.total, 1, "应跑一条命令");
    assert_eq!(summary.failed, 0, "{summary:?}");
    let content = fs::read_to_string(&log).expect("shell 重定向后文件应存在");
    assert!(
        content.contains("hello-from-shell"),
        "文件内容应包含 echo 的输出,实际:{content:?}"
    );
}

#[cfg(unix)]
#[test]
fn shell_mode_supports_pipe() {
    // shell 模式能用 | 管道
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("piped.log");
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: format!("echo 'a b c' | tr ' ' '\\n' | sort > {}", log.display()),
            args: vec![],
            shell: true,
            serial: false,
        }],
        timeout_ms: Some(5000),
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    let summary = run_and_wait(cfg);
    assert_eq!(summary.failed, 0, "{summary:?}");
    let content = fs::read_to_string(&log).unwrap();
    // sort 应该输出 a < b < c 各占一行
    let lines: Vec<&str> = content.lines().collect();
    assert_eq!(lines, vec!["a", "b", "c"]);
}

#[cfg(unix)]
#[test]
fn shell_mode_expands_tilde() {
    // shell 模式下 ~ / $HOME 由子 shell 自己解析.这里把 HOME 写在**命令串**里,
    // 只影响这一条命令 spawn 出来的 sh,不碰进程级 env —— 同一个测试二进制里其他
    // 测试是并发跑的,改 `std::env::set_var("HOME", ...)` 会串味到它们(2026-09-21
    // 去掉 `--test-threads=1` 时改的,原先正是这一处把全仓测试按成单线程).
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("tilde.log");
    let cmd = format!(
        "export HOME='{}'; echo tilde-works > \"$HOME/tilde_target.log\" \
         && cp \"$HOME/tilde_target.log\" {}",
        dir.path().display(),
        log.display()
    );
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: cmd,
            args: vec![],
            shell: true,
            serial: false,
        }],
        timeout_ms: Some(5000),
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    let summary = run_and_wait(cfg);
    assert_eq!(summary.failed, 0, "{summary:?}");
    assert!(log.is_file(), "文件应被 cp 到 {log:?}");
}

// ============================================================================
// PostSaveError / PostSaveSummary.errors 字段
// ============================================================================

#[cfg(unix)]
#[test]
fn post_save_summary_populates_error_details() {
    isolate_post_save_sink();
    // 真起一个 shell 跑失败的命令,验证执行计划后发回的 summary.errors
    // 含完整的 command / exit_code / stderr
    use std::time::Duration;
    let (tx, rx) = std::sync::mpsc::channel::<PostSaveSummary>();
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: "echo error-from-stderr 1>&2; exit 42".into(),
            args: vec![],
            shell: true,
            serial: false,
        }],
        timeout_ms: Some(5000),
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    spawn_plan(plan_of_cfg(&cfg, Path::new("/tmp/x.json")), tx);
    let summary = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("应在 10s 内收到 summary");
    assert_eq!(summary.total, 1);
    assert_eq!(summary.failed, 1);
    assert!(summary.first_failure.is_some());
    assert_eq!(summary.errors.len(), 1);
    let err = &summary.errors[0];
    assert!(err.command.contains("echo error-from-stderr"));
    assert_eq!(err.exit_code, Some(42));
    assert!(
        err.stderr.contains("error-from-stderr"),
        "stderr 应包含 echo 的输出,实际:{:?}",
        err.stderr
    );
}

#[cfg(unix)]
#[test]
fn post_save_summary_collects_multiple_failures() {
    isolate_post_save_sink();
    use std::time::Duration;
    let (tx, rx) = std::sync::mpsc::channel::<PostSaveSummary>();
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![
            ShellCommand {
                command: "exit 11".into(),
                args: vec![],
                shell: true,
                serial: false,
            },
            ShellCommand {
                command: "exit 22".into(),
                args: vec![],
                shell: true,
                serial: false,
            },
            ShellCommand {
                command: "echo ok".into(),
                args: vec![],
                shell: true,
                serial: false,
            },
        ],
        timeout_ms: Some(5000),
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    spawn_plan(plan_of_cfg(&cfg, Path::new("/tmp/x.json")), tx);
    let summary = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("应在 10s 内收到 summary");
    assert_eq!(summary.total, 3);
    assert_eq!(summary.failed, 2);
    assert_eq!(summary.errors.len(), 2);
    // errors 顺序对应 commands 顺序
    assert_eq!(summary.errors[0].exit_code, Some(11));
    assert_eq!(summary.errors[1].exit_code, Some(22));
}

#[cfg(unix)]
#[test]
fn post_save_summary_success_has_empty_errors() {
    use std::time::Duration;
    let (tx, rx) = std::sync::mpsc::channel::<PostSaveSummary>();
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: "echo hello".into(),
            args: vec![],
            shell: true,
            serial: false,
        }],
        timeout_ms: Some(5000),
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    spawn_plan(plan_of_cfg(&cfg, Path::new("/tmp/x.json")), tx);
    let summary = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("应在 10s 内收到 summary");
    assert_eq!(summary.failed, 0);
    assert!(summary.first_failure.is_none());
    assert!(summary.errors.is_empty());
}

// ============================================================================
// post_save 日志落盘:with_log_file_in + prune_post_save_logs
// ============================================================================

/// 日志写到**指定目录**,不碰用户的 `~/.configen/logs/post_save/`.
///
/// 这两条原先调 `with_log_file`,于是每次跑测试都往用户真实日志目录里写文件、再删掉它
/// —— 一边污染用户的家目录,一边埋了个雷:文件名当时精确到秒,同一秒里跑到的同名命令
/// 指向同一个文件,先跑完的那个把文件删了,后跑的那个 `read_to_string` 就扑空
/// (全量 `cargo test` 时偶发红过一次).现在同名撞车会追加 `-N`(见
/// `same_second_records_do_not_overwrite_each_other`),但测试仍然只碰临时目录.
#[cfg(unix)]
#[test]
fn with_log_file_writes_log_and_returns_path() {
    use configen::io::{PostSaveError, with_log_file_in};
    let dir = tempdir().unwrap();
    let err = PostSaveError {
        origin: "post_save".to_string(),
        command: "echo something-bad > /nonexistent 1>&2; exit 7".into(),
        exit_code: Some(7),
        stderr: "something bad happened\nline 2".into(),
        stdout: "before the fail".into(),
        at: std::time::SystemTime::now(),
        log_path: None,
    };
    let with_log = with_log_file_in(dir.path(), err);
    let path = with_log.log_path.expect("应写出日志路径");

    // 路径在给定目录下
    assert!(
        path.starts_with(dir.path()),
        "log 应在指定目录下, 实际: {path:?}"
    );
    // 文件存在
    let body = std::fs::read_to_string(&path).expect("log 文件应可读");
    // 内容包含关键字段
    assert!(body.contains("command:"), "应包含 command: 行");
    assert!(body.contains("exit_code: 7"), "应包含 exit_code: 7");
    assert!(
        body.contains("something bad happened"),
        "应包含 stderr 内容"
    );
    assert!(body.contains("before the fail"), "应包含 stdout 内容");
    assert!(body.contains("--- end ---"), "应以 --- end --- 结尾");
}

/// 两段输出各自带标题、各占自己的行.
///
/// 修复前两个标题并排放在头部,正文里长这样:
/// `--- stderr (8) ---\n--- stdout (8) ---\nERR-LINEOUT-LINE`.
/// 按 `--- stderr` 往下看只能拿到空行,两段内容也粘成一行 ——
/// 而这份文件的唯一用途就是发给别人排查.
#[test]
fn log_body_separates_stderr_from_stdout() {
    use configen::io::{PostSaveError, with_log_file_in};
    let dir = tempdir().unwrap();
    let err = PostSaveError {
        origin: "post_save".to_string(),
        command: "demo.sh".into(),
        exit_code: Some(3),
        stderr: "ERR-LINE".into(),
        stdout: "OUT-LINE".into(),
        at: std::time::SystemTime::now(),
        log_path: None,
    };
    let path = with_log_file_in(dir.path(), err)
        .log_path
        .expect("应写出日志路径");
    let body = std::fs::read_to_string(&path).unwrap();

    let stderr_at = body.find("--- stderr (8) ---").expect("应有 stderr 标题");
    let stdout_at = body.find("--- stdout (8) ---").expect("应有 stdout 标题");
    let err_at = body.find("ERR-LINE").expect("应有 stderr 内容");
    let out_at = body.find("OUT-LINE").expect("应有 stdout 内容");

    assert!(
        stderr_at < err_at && err_at < stdout_at && stdout_at < out_at,
        "顺序应是 stderr 标题 → stderr 内容 → stdout 标题 → stdout 内容,实际:\n{body}"
    );
    assert!(
        body.contains("ERR-LINE\n"),
        "stderr 之后要有换行,不能和下一段粘在一行:\n{body}"
    );
}

/// 目录不存在时会现建 —— 首次失败的那台机器上 `~/.configen` 可能还没有.
#[cfg(unix)]
#[test]
fn with_log_file_creates_missing_dir() {
    use configen::io::{PostSaveError, with_log_file_in};
    let root = tempdir().unwrap();
    let nested = root.path().join("a").join("b");
    let err = PostSaveError {
        origin: "post_save".to_string(),
        command: "true".into(),
        exit_code: Some(1),
        stderr: String::new(),
        stdout: String::new(),
        at: std::time::SystemTime::now(),
        log_path: None,
    };
    let with_log = with_log_file_in(&nested, err);
    assert!(with_log.log_path.is_some(), "嵌套目录应被现建出来");
}

#[cfg(unix)]
#[test]
fn with_log_file_handles_spawn_error() {
    use configen::io::{PostSaveError, with_log_file_in};
    let dir = tempdir().unwrap();
    let err = PostSaveError {
        origin: "post_save".to_string(),
        command: "/nonexistent/path/script.sh".into(),
        exit_code: None, // spawn 失败 → None
        stderr: "No such file or directory (os error 2)".into(),
        stdout: String::new(),
        at: std::time::SystemTime::now(),
        log_path: None,
    };
    let with_log = with_log_file_in(dir.path(), err);
    let path = with_log.log_path.expect("也应能写日志");
    let body = std::fs::read_to_string(&path).unwrap();
    assert!(body.contains("exit_code: spawn_err"));
    assert!(body.contains("No such file or directory"));
    assert!(body.contains("--- stdout (0) ---"));
    assert!(body.contains("(empty)"), "空 stdout 应标注 (empty)");
}

/// 超过上限时按 mtime 留最新,别的东西一律不动.
///
/// 上限本身是 `POST_SAVE_LOG_LIMIT`(200),这里用 `prune_post_save_logs` 直接给一个小
/// 的 keep —— 为了验策略去写 200 个文件,既慢又掩盖了"策略是什么".
#[test]
fn prune_keeps_newest_and_leaves_foreign_files_alone() {
    use configen::io::prune_post_save_logs;
    let dir = tempdir().unwrap();
    let base = std::time::SystemTime::now();

    // 5 份本模块写出的日志,mtime 依次递增(文件名故意与 mtime 反序:排序必须看 mtime,
    // 不能图省事按文件名排 —— 秒级时间戳在同一秒内会有多份).
    for i in 0..5u64 {
        let name = format!("{}_cmd{i}.log", 1_700_000_000 + (4 - i));
        let path = dir.path().join(name);
        fs::write(&path, "x").unwrap();
        let t = base - std::time::Duration::from_secs(100 - i);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }
    // 别人的文件:名字不合本模块的格式,再老也不能删.
    let foreign = dir.path().join("notes.txt");
    fs::write(&foreign, "keep me").unwrap();
    let no_secs = dir.path().join("backup.log");
    fs::write(&no_secs, "keep me too").unwrap();

    let removed = prune_post_save_logs(dir.path(), 2);
    assert_eq!(removed, 3, "5 份留 2 份,应删 3 份");

    let mut left: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(
        left,
        vec![
            "1700000000_cmd4.log".to_string(),
            "1700000001_cmd3.log".to_string(),
            "backup.log".to_string(),
            "notes.txt".to_string(),
        ],
        "留下的应是最新的两份(mtime 最大的),外加两份不属于本模块的文件"
    );
}

/// 没超过上限时一份都不删.
#[test]
fn prune_is_a_noop_below_the_limit() {
    use configen::io::prune_post_save_logs;
    let dir = tempdir().unwrap();
    for i in 0..3 {
        fs::write(dir.path().join(format!("170000000{i}_cmd.log")), "x").unwrap();
    }
    assert_eq!(prune_post_save_logs(dir.path(), 10), 0);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
}

/// 目录不存在时返回 0 而不是报错 —— 清理是附带动作,不能拖垮写日志.
#[test]
fn prune_tolerates_missing_dir() {
    use configen::io::prune_post_save_logs;
    let dir = tempdir().unwrap();
    let missing = dir.path().join("nope");
    assert_eq!(prune_post_save_logs(&missing, 1), 0);
}

/// 写日志时**真的**会执行保留策略.
///
/// 上面几条测的是那个纯函数;策略写对了但没接上去,和不写是一样的 —— 这一条走
/// `with_log_file_in` 的完整路径,把"写了一年"压缩成一轮循环.
#[cfg(unix)]
#[test]
fn writing_a_log_enforces_the_retention_limit() {
    use configen::io::{POST_SAVE_LOG_LIMIT, PostSaveError, with_log_file_in};
    let dir = tempdir().unwrap();
    for i in 0..POST_SAVE_LOG_LIMIT {
        fs::write(dir.path().join(format!("1700{i:06}_cmd.log")), "x").unwrap();
    }
    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        POST_SAVE_LOG_LIMIT
    );

    let err = PostSaveError {
        origin: "post_save".to_string(),
        command: "true".into(),
        exit_code: Some(1),
        stderr: String::new(),
        stdout: String::new(),
        at: std::time::SystemTime::now(),
        log_path: None,
    };
    let out = with_log_file_in(dir.path(), err);
    let path = out.log_path.expect("应写出日志");

    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        POST_SAVE_LOG_LIMIT,
        "写完应把总数压回上限"
    );
    assert!(path.exists(), "刚写的那一份不能被清理顺手删掉");
}

#[cfg(unix)]
#[test]
fn post_save_summary_attaches_log_path_to_errors() {
    isolate_post_save_sink();
    // 端到端:真起一个失败的命令,验证发回的 PostSaveError 含 log_path
    use configen::io::PostSaveSummary;
    use std::time::Duration;
    let (tx, rx) = std::sync::mpsc::channel::<PostSaveSummary>();
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: "echo boom 1>&2; exit 9".into(),
            args: vec![],
            shell: true,
            serial: false,
        }],
        timeout_ms: Some(5000),
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    spawn_plan(plan_of_cfg(&cfg, Path::new("/tmp/x.json")), tx);
    let summary = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("应在 10s 内收到 summary");
    assert_eq!(summary.errors.len(), 1);
    let err = &summary.errors[0];
    assert!(
        err.log_path.is_some(),
        "真实失败命令的 PostSaveError 应含 log_path"
    );
    // 验证文件真的写出了
    let path = err.log_path.as_ref().unwrap();
    assert!(path.is_file(), "log 文件应存在: {path:?}");
    let _ = std::fs::remove_file(path);
}

// ============================================================================
// ItemAction 归一化 + origin 字段传递
// ============================================================================

#[test]
fn item_action_normalizes_into_runnable_spec() {
    use configen::schema::{ItemAction, ShellCommand};
    let action = ItemAction {
        label: "upload".into(),
        size: Some(18.0),
        color: Some("#0066CC".into()),
        background: None,
        timeout_ms: Some(15000),
        stop_on_error: true,
        confirm: false,
        confirm_message: None,
        commands: vec![ShellCommand {
            command: "echo".into(),
            args: vec!["hi".into()],
            shell: false,
            serial: false,
        }],
        pending_text: None,
        pending_background: None,
        success_text: None,
        success_background: None,
    };
    let spec = ActionSpec::from_item_action(&action, 0);
    // 按钮本身就是触发器 —— 归一化后必须可跑,不经过 PostSaveConfig.enabled
    assert!(spec.is_runnable());
    assert_eq!(spec.trigger, configen::schema::ActionTrigger::Click);
    assert_eq!(spec.policy.timeout_ms, Some(15000));
    assert!(spec.policy.stop_on_error);
    assert_eq!(spec.commands.len(), 1);
    assert_eq!(spec.commands[0].shell.command, "echo");
    assert_eq!(spec.commands[0].shell.args, vec!["hi"]);
}

#[test]
fn item_action_timeout_falls_back_to_default_when_missing() {
    use configen::schema::{ItemAction, ShellCommand};
    let action = ItemAction {
        label: "x".into(),
        size: None,
        color: None,
        background: None,
        timeout_ms: None,
        stop_on_error: false,
        confirm: false,
        confirm_message: None,
        commands: vec![ShellCommand {
            command: "echo".into(),
            args: vec![],
            shell: false,
            serial: false,
        }],
        pending_text: None,
        pending_background: None,
        success_text: None,
        success_background: None,
    };
    let spec = ActionSpec::from_item_action(&action, 0);
    assert_eq!(
        spec.default_timeout_ms(),
        configen::schema::DEFAULT_POST_SAVE_TIMEOUT_MS,
        "没写 timeout_ms → 回退默认"
    );
}

#[test]
fn post_save_summary_propagates_origin() {
    isolate_post_save_sink();
    use configen::schema::{PostSaveConfig, ShellCommand};
    use std::sync::mpsc;

    // 起一个一定失败的命令,这样会同时有 summary.failed > 0 和一条 error.
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: "false".into(),
            args: vec![],
            shell: false,
            serial: false,
        }],
        timeout_ms: Some(5000),
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    let (tx, rx) = mpsc::channel();
    submit_post_save(cfg, "action:product_config.upload", None, tx);
    let summary = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("应在 10s 内收到 summary");
    assert_eq!(summary.origin, "action:product_config.upload");
    assert_eq!(summary.failed, 1);
    assert_eq!(summary.errors.len(), 1);
    assert_eq!(summary.errors[0].origin, "action:product_config.upload");
    // 清理日志
    if let Some(p) = &summary.errors[0].log_path {
        let _ = std::fs::remove_file(p);
    }
}

#[test]
fn post_save_summary_success_still_propagates_origin() {
    use configen::schema::{PostSaveConfig, ShellCommand};
    use std::sync::mpsc;

    // 跨平台成功的命令:echo 输出 0 退出码
    let cmd = if cfg!(target_os = "windows") {
        "cmd"
    } else {
        "true"
    };
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: cmd.into(),
            args: vec![],
            shell: false,
            serial: false,
        }],
        timeout_ms: Some(5000),
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    let (tx, rx) = mpsc::channel();
    spawn_plan(plan_of_cfg(&cfg, Path::new("/tmp/x.json")), tx);
    let summary = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("应在 10s 内收到 summary");
    assert_eq!(summary.origin, "post_save");
    assert_eq!(summary.failed, 0);
    assert!(summary.errors.is_empty());
}

#[test]
fn action_success_carries_label_to_summary() {
    use configen::schema::{PostSaveConfig, ShellCommand};
    use std::sync::mpsc;

    let cmd = if cfg!(target_os = "windows") {
        "cmd"
    } else {
        "true"
    };
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: cmd.into(),
            args: vec![],
            shell: false,
            serial: false,
        }],
        timeout_ms: Some(5000),
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    let (tx, rx) = mpsc::channel();
    submit_post_save(
        cfg,
        "action:product_config.upload",
        Some("upload".to_string()),
        tx,
    );
    let summary = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("应在 10s 内收到 summary");
    assert_eq!(summary.origin, "action:product_config.upload");
    assert_eq!(
        summary.action_label,
        Some("upload".to_string()),
        "action_label 应原样传给 summary,供 UI 弹'已完成'提示"
    );
    assert_eq!(summary.failed, 0);
    assert!(summary.errors.is_empty());
}

#[test]
fn post_save_success_has_none_label() {
    use configen::schema::{PostSaveConfig, ShellCommand};
    use std::sync::mpsc;

    let cmd = if cfg!(target_os = "windows") {
        "cmd"
    } else {
        "true"
    };
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: cmd.into(),
            args: vec![],
            shell: false,
            serial: false,
        }],
        timeout_ms: Some(5000),
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    let (tx, rx) = mpsc::channel();
    spawn_plan(plan_of_cfg(&cfg, Path::new("/tmp/x.json")), tx);
    let summary = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("应在 10s 内收到 summary");
    assert_eq!(summary.action_label, None);
    assert_eq!(summary.failed, 0);
}

// =============================================================================
// write_output 原子写入测试
// =============================================================================

/// 模拟 "写入中途失败":rename 失败时旧目标必须保持完整,tmp 必须清理.
///
/// 让目标 path 实际指向一个非空目录 → `fs::rename` 必失败.与旧版本不同:
/// 不再自己把旧内容写回去再断言(那断言恒真),而是直接检查目标目录与其中的
/// placeholder 原样还在;tmp 清理也改成扫描父目录里的 `*.tmp`,而不是查一个
/// 实现根本不会用的固定名字.
#[test]
fn write_output_keeps_target_intact_and_cleans_tmp_on_rename_failure() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("output.json");
    fs::create_dir(&path).expect("create dir at target path");
    fs::write(path.join("placeholder"), "x").expect("write placeholder");

    let cfg = default_schema();
    let state = AppState::from_schema(&cfg);
    let result = write_output(&path, &cfg, &state, false, OutputFormat::Json);

    assert!(
        result.is_err(),
        "当目标 path 是非空目录时,rename 必须失败,write_output 应返回 Err"
    );
    assert!(path.is_dir(), "失败后目标目录必须原样保留");
    assert_eq!(
        fs::read_to_string(path.join("placeholder")).unwrap(),
        "x",
        "目标目录里的内容不能被写盘过程破坏"
    );
    let leftovers = tmp_files(dir.path());
    assert!(
        leftovers.is_empty(),
        "写入失败后必须清掉自己的临时文件,实际残留:{leftovers:?}"
    );
}

/// 目录不可写(连 tmp 都建不出来)时,已有文件必须原样保留.
#[test]
fn write_output_keeps_existing_file_when_tmp_cannot_be_created() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("output.json");
    let old = r#"{"existing":"old"}"#;
    fs::write(&path, old).expect("write old");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).expect("chmod");
    }

    let cfg = default_schema();
    let state = AppState::from_schema(&cfg);
    let result = write_output(&path, &cfg, &state, false, OutputFormat::Json);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).expect("chmod back");
    }

    assert!(result.is_err(), "目录不可写时应当报错");
    assert_eq!(
        fs::read_to_string(&path).expect("旧文件应仍可读"),
        old,
        "写入失败后旧文件必须保持完整"
    );
    let leftovers = tmp_files(dir.path());
    assert!(leftovers.is_empty(), "不该留下临时文件:{leftovers:?}");
}

/// 原子写盘的可观察证据:成功写是 **rename 换 inode**,不是原地截断.
///
/// 没有这条,把实现换成 `fs::write(path, body)` 时其余用例都能通过 ——
/// 它们只看得见"最终内容对不对".inode 变化是"新文件整体换上去"的最小证据.
#[cfg(unix)]
#[test]
fn write_output_replaces_the_target_by_rename_not_in_place() {
    use std::os::unix::fs::MetadataExt;

    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("output.json");
    fs::write(&path, r#"{"a":1}"#).expect("seed");
    let before = fs::metadata(&path).expect("metadata").ino();

    let cfg = default_schema();
    let state = AppState::from_schema(&cfg);
    write_output(&path, &cfg, &state, false, OutputFormat::Json).expect("write");

    let after = fs::metadata(&path).expect("metadata").ino();
    assert_ne!(
        before, after,
        "目标文件的 inode 没变 —— 这是原地截断,不是 tmp + rename 的原子替换"
    );
}

/// 目录里所有以 `.tmp` 结尾的文件.
///
/// 实现的临时名是 `<path>.<pid>.<seq>.tmp`(见 `unique_tmp_path`),固定名
/// `<path>.json.tmp` 永远匹配不到 —— 旧测试就是这样在清理逻辑删空后仍然全绿.
fn tmp_files(dir: &std::path::Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .expect("read_dir")
        .filter_map(|e| {
            let p = e.ok()?.path();
            let name = p.file_name()?.to_string_lossy().into_owned();
            name.ends_with(".tmp").then_some(p)
        })
        .collect()
}

/// 写入成功后,不应残留任何 `*.tmp` 临时文件.
#[test]
fn write_output_cleans_up_tmp_after_success() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("output.json");
    let cfg = default_schema();
    let state = AppState::from_schema(&cfg);

    write_output(&path, &cfg, &state, false, OutputFormat::Json).expect("write should succeed");
    let leftovers = tmp_files(dir.path());
    assert!(
        leftovers.is_empty(),
        "成功 rename 后不应残留临时文件,实际:{leftovers:?}"
    );
    assert!(path.is_file(), "目标文件应当存在");
}

/// 写入成功产生的新内容应能 round-trip 回读,且 JSON 文件中 key 顺序与 schema 一致.
#[test]
fn write_output_atomic_writes_valid_json() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("output.json");
    let cfg = default_schema();
    let state = AppState::from_schema(&cfg);

    write_output(&path, &cfg, &state, true, OutputFormat::Json).expect("write should succeed");
    // 读原始 JSON 字符串以验证 key 顺序(read_output 返回 HashMap 不保留顺序).
    let raw = fs::read_to_string(&path).expect("read should succeed");
    let v: Value = serde_json::from_str(&raw).expect("parse should succeed");
    let actual_keys: Vec<String> = v
        .as_object()
        .expect("top-level object")
        .keys()
        .cloned()
        .collect();
    // 点号路径下,顶层 key 是每个 path 的首段(共享父对象按 schema 声明顺序首次出现).
    // 兄弟字段在父对象内部仍按 schema 顺序排列,这里只验证顶层顺序.
    let mut expected_top: Vec<String> = Vec::new();
    // 顶层 configs + 所有 group.items 中的 ConfigItem 都参与写盘;
    // 点号路径下,顶层 key 是每个 path 的首段(共享父对象按 schema 声明顺序首次出现).
    for c in cfg.all_items() {
        let head = c.key.split('.').next().unwrap_or(&c.key).to_string();
        if !expected_top.contains(&head) {
            expected_top.push(head);
        }
    }
    assert_eq!(
        actual_keys, expected_top,
        "顶层 key 顺序应与 schema 一致(点号路径按首段去重)"
    );
    // 验证读出值与 schema 默认值一致.
    let read = read_output(&path, &cfg, OutputFormat::Json).expect("read should succeed");
    for item in &cfg.configs {
        let written = read.get(&item.key).expect("key present");
        assert_eq!(
            written, &item.default,
            "key {} 写入值应等于 schema default",
            item.key
        );
    }
}

// =============================================================================
// 子进程轮询延迟测试 (4.1)
// =============================================================================

/// 快速命令应该在 < 30ms 内被检测到退出,而不是被 50ms 的旧 poll 间隔阻塞.
/// 此测试确保 fast poll 改进有效:旧 50ms poll 时,正常退出时间会在 0~50ms 之间;
/// 10ms poll 应让绝大多数 fast 命令在 10~20ms 内拿到 exit status.
///
/// 命令构造:`shell=true` + `command="true"` → executor 跑 `/bin/sh -c "true"`.
/// 之前用 `command="/bin/sh"` + `args=["-c", "true"]` 是错的——shell=true 时 args 被
/// executor 忽略,只把 command 字符串塞给 sh -c,实际执行的是嵌套 shell
/// `/bin/sh -c "/bin/sh"`,内层 sh 无参数读 stdin,在 cargo test 上下文里 100% hang
/// 到 timeout.对照组实测:正确写法 ~11ms 退出,错误写法 2s timeout.
#[test]
fn fast_command_exit_returns_quickly_with_10ms_poll() {
    use std::time::Instant;
    let start = Instant::now();
    let mut exec = configen::io::SystemCommandExecutor;
    let cmd = configen::schema::ShellCommand {
        command: "true".into(),
        args: vec![],
        shell: true,
        serial: false,
    };
    let out = exec
        .run_with(&CommandRequest::bare(&cmd, Duration::from_secs(2)))
        .expect("run should succeed");
    let elapsed = start.elapsed();
    assert!(out.status.success(), "true 应成功退出");
    // 只验"没等到 2s 超时/没有 50ms 级轮询";进程创建 + sh 启动在 debug /
    // 并行测试下波动很大,80ms 这种紧上界会假红.10ms 轮询本身由
    // src/io/mod.rs 的单测 `poll_interval_is_10ms` 钉住.
    assert!(
        elapsed < Duration::from_secs(1),
        "fast command 应在 1s 内完成,实际:{elapsed:?}"
    );
}

/// timeout kill 端到端验证:启动 sleep 子进程,timeout=100ms,
/// SystemCommandExecutor 必须在 ~100ms 时 kill 并返 Err.
/// 修复前的 bug:不 kill 的话测试会等到 sleep 跑完,耗时 5s.
#[test]
fn system_command_executor_kills_child_on_timeout() {
    use std::time::Instant;
    let start = Instant::now();
    let mut exec = configen::io::SystemCommandExecutor;
    // shell=true 时只有 command 字符串进 sh -c,args 被忽略.
    let cmd = configen::schema::ShellCommand {
        command: "sleep 5".into(),
        args: vec![],
        shell: true,
        serial: false,
    };
    let result = exec.run_with(&CommandRequest::bare(&cmd, Duration::from_millis(100)));
    let elapsed = start.elapsed();
    assert!(
        result.is_err(),
        "sleep 5 + 100ms timeout 必须 Err(被 kill);实际成功完成"
    );
    let err_msg = result.unwrap_err().to_string();
    assert!(
        err_msg.contains("超时") || err_msg.contains("timeout"),
        "错误消息应说明超时,实际: {err_msg}"
    );
    // 必须远早于 sleep 5 自身 5s 跑完 — kill 路径生效的强证据.
    assert!(
        elapsed < Duration::from_millis(2000),
        "kill 应在 ~100ms 触发,不等到 5s 自然结束;实际:{elapsed:?}"
    );
}

/// timeout 边界:timeout=0ms 时 try_wait 在第一次循环时立即触发超时分支.
#[test]
fn system_command_executor_timeout_zero_kills_immediately() {
    use std::time::Instant;
    let start = Instant::now();
    let mut exec = configen::io::SystemCommandExecutor;
    let cmd = configen::schema::ShellCommand {
        command: "sleep 1".into(),
        args: vec![],
        shell: true,
        serial: false,
    };
    let result = exec.run_with(&CommandRequest::bare(&cmd, Duration::from_millis(0)));
    let elapsed = start.elapsed();
    assert!(
        result.is_err(),
        "timeout=0 必须立即 kill + 报 Err;实际: {result:?}"
    );
    assert!(
        elapsed < Duration::from_millis(500),
        "timeout=0 应几乎立即返回;实际:{elapsed:?}"
    );
}

// ============================================================================
// 点号路径生成嵌套 JSON 的端到端测试.
// ============================================================================

#[test]
fn write_output_emits_nested_object_for_dotted_keys() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.json");
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"host","label":"Host","type":"string","default":"localhost"},
            {"key":"server.host","label":"SrvHost","type":"string","default":"127.0.0.1"},
            {"key":"server.port","label":"SrvPort","type":"integer","default":8080}
        ]}"#,
    );
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    let v: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(v["host"], "localhost");
    // 共享父对象 server 出现一次,内含两个兄弟字段,顺序按 schema 声明顺序.
    assert_eq!(v["server"]["host"], "127.0.0.1");
    assert_eq!(v["server"]["port"], 8080);
    assert!(v["server"].as_object().unwrap().contains_key("host"));
    assert!(v["server"].as_object().unwrap().contains_key("port"));
}

#[test]
fn write_output_emits_deeply_nested_paths() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.json");
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"a.b.c","label":"A","type":"integer","default":7}
        ]}"#,
    );
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, false, OutputFormat::Json).unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    let v: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(v["a"]["b"]["c"], 7);
}

#[test]
fn write_output_keeps_sibling_field_order_in_nested_object() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.json");
    // schema 顺序:server.port 在 server.host 之前 → 输出 key 也按这个顺序.
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"server.port","label":"P","type":"integer","default":80},
            {"key":"server.host","label":"H","type":"string","default":"x"}
        ]}"#,
    );
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, false, OutputFormat::Json).unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    let v: Value = serde_json::from_str(&raw).unwrap();
    let server_keys: Vec<&String> = v["server"].as_object().unwrap().keys().collect();
    assert_eq!(server_keys, &[&"port".to_string(), &"host".to_string()]);
}

#[test]
fn read_output_walks_nested_json_for_dotted_keys() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("nested_in.json");
    fs::write(
        &path,
        r#"{"server":{"host":"example.com","port":443},"name":"alpha"}"#,
    )
    .unwrap();
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"name","label":"N","type":"string","default":""},
            {"key":"server.host","label":"H","type":"string","default":""},
            {"key":"server.port","label":"P","type":"integer","default":0}
        ]}"#,
    );
    let m = read_output(&path, &schema, OutputFormat::Json).unwrap();
    assert_eq!(m.get("name").unwrap().as_str(), Some("alpha"));
    assert_eq!(m.get("server.host").unwrap().as_str(), Some("example.com"));
    assert_eq!(m.get("server.port").unwrap().as_i64(), Some(443));
}

#[test]
fn read_output_skips_missing_or_mismatched_nested_values() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("partial.json");
    // 缺失 server.host,server.port 类型不对(是 string 而非 integer),top 缺省.
    fs::write(&path, r#"{"server":{"port":"oops"}}"#).unwrap();
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"server.host","label":"H","type":"string","default":""},
            {"key":"server.port","label":"P","type":"integer","default":0},
            {"key":"top","label":"T","type":"string","default":""}
        ]}"#,
    );
    let m = read_output(&path, &schema, OutputFormat::Json).unwrap();
    assert!(!m.contains_key("server.host"));
    assert!(!m.contains_key("server.port")); // 类型不匹配
    assert!(!m.contains_key("top")); // 缺失
    assert!(m.is_empty());
}

#[test]
fn write_read_roundtrip_preserves_dotted_values() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("roundtrip.json");
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"host","label":"Host","type":"string","default":"h0"},
            {"key":"server.host","label":"SH","type":"string","default":"sh0"},
            {"key":"server.port","label":"SP","type":"integer","default":80}
        ]}"#,
    );
    let state = AppState::from_schema(&schema);
    // 改一些值,模拟用户输入.
    let mut state = state;
    state.set("host", Value::String("changed".into()));
    state.set("server.host", Value::String("srv.changed".into()));
    state.set("server.port", Value::from(9000));
    write_output(&path, &schema, &state, true, OutputFormat::Json).unwrap();

    let loaded = read_output(&path, &schema, OutputFormat::Json).unwrap();
    assert_eq!(
        loaded.get("host").unwrap(),
        &Value::String("changed".into())
    );
    assert_eq!(
        loaded.get("server.host").unwrap(),
        &Value::String("srv.changed".into())
    );
    assert_eq!(loaded.get("server.port").unwrap(), &Value::from(9000));
}

#[test]
fn schema_with_path_conflict_triggers_warning_and_default_schema() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("bad.json");
    fs::write(
        &path,
        r#"{"configs":[
        {"key":"server","label":"Srv","type":"string","default":""},
        {"key":"server.host","label":"H","type":"string","default":""}
    ]}"#,
    )
    .unwrap();
    let (schema, _source, warning) = load_schema_for(&path);
    let w = warning.expect("PathConflict 应产生告警");
    assert_eq!(w.kind, SchemaLoadWarningKind::PathConflict);
    assert_eq!(schema.configs.len(), default_schema().configs.len());
}

/// 分组 key 重复的告警必须真的送到 UI,而不是停在 `parse_schema_with_warnings` 的返回值里.
///
/// 这里拦的是 `io::SURFACED_WARNING_KINDS` 那道白名单 `.find` —— 漏登记一个 kind,
/// 解析层测试照样全绿,用户却什么都看不到(告警种类是**静默**失效的).
#[test]
fn duplicate_group_key_warning_survives_the_surfaced_filter() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("dup.json");
    fs::write(
        &path,
        r#"{"configs":[],"groups":[
            {"key":"net","label":"网络","items":[
              {"key":"net.host","label":"主机","type":"string","default":"a"}]},
            {"key":"net","label":"端口","items":[
              {"key":"net.port","label":"端口","type":"integer","default":80}]}
        ]}"#,
    )
    .unwrap();
    let (schema, _source, warning) = load_schema_for(&path);
    let w = warning.expect("分组重名应弹窗 —— 否则作者永远不知道自己写重了");
    assert_eq!(w.kind, SchemaLoadWarningKind::DuplicateGroupKey);
    assert!(
        w.detail.render(Lang::Zh).contains("net-2"),
        "告警要说清新名字,实际:{}",
        w.detail
    );
    // schema 照常生效,不回落内置默认 —— 这是它与 PathConflict 的关键差别,
    // 弹窗文案也因此不能写「已使用内置默认 schema 继续运行」.
    assert_eq!(schema.groups.as_ref().unwrap().len(), 2);
    assert_eq!(schema.configs.len(), 0);
}

// =============================================================================
// TOML 输出 (Phase 2 · toml_edit preserve-on-rewrite)
// =============================================================================

/// 用户手写一份 output TOML 含注释 / 自定义表;
/// 我们改一个 schema 字段并保存,验证用户的注释 + 自定义表保留,
/// schema 字段值被覆盖.
#[test]
fn write_output_with_format_toml_preserves_user_comments_and_order() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.toml");
    fs::write(
        &path,
        r#"# User header comment
# this file is hand-edited
[server]
host = "old"
port = 1234

[user_added_table]
# this stays
my_custom = true
"#,
    )
    .unwrap();

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"server.host","label":"H","type":"string","default":"127.0.0.1"},
        {"key":"server.port","label":"P","type":"integer","default":8080}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("server.host", serde_json::json!("newhost.example.com"));
    state.set("server.port", serde_json::json!(8080));

    write_output(&path, &schema, &state, true, OutputFormat::Toml).expect("write should succeed");

    let content = fs::read_to_string(&path).unwrap();
    // 用户注释必须保留
    assert!(content.contains("# User header comment"));
    assert!(content.contains("# this file is hand-edited"));
    assert!(content.contains("# this stays"));
    // schema 字段被覆盖为新值
    assert!(content.contains("newhost.example.com"));
    assert!(content.contains("8080"));
    // 自定义表完全不动
    assert!(content.contains("[user_added_table]"));
    assert!(content.contains("my_custom = true"));
}

/// schema-managed 范围内的 stale leaf 会被删除(JSON-overwrite-equivalent).
#[test]
fn write_output_with_format_toml_prunes_schema_scope_stale_keys() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.toml");
    fs::write(
        &path,
        r#"[server]
host = "x"
port = 8080
debug = true
"#,
    )
    .unwrap();

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"server.host","label":"H","type":"string","default":"x"}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("server.host", serde_json::json!("updated"));

    write_output(&path, &schema, &state, true, OutputFormat::Toml).expect("write should succeed");

    let content = fs::read_to_string(&path).unwrap();
    assert!(content.contains("updated"));
    // server.port 和 server.debug 都被 prune 掉
    assert!(!content.contains("port = 8080"));
    assert!(!content.contains("debug = true"));
}

/// schema footprint 外的 table 不动(用户完全自定义的内容原样保留).
#[test]
fn write_output_with_format_toml_does_not_touch_outside_schema_tables() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.toml");
    fs::write(
        &path,
        r#"[server]
host = "x"

[other_module]
foo = "bar"
"#,
    )
    .unwrap();

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"server.host","label":"H","type":"string","default":"x"}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("server.host", serde_json::json!("changed"));

    write_output(&path, &schema, &state, true, OutputFormat::Toml).expect("write should succeed");

    let content = fs::read_to_string(&path).unwrap();
    assert!(content.contains("changed"));
    // [other_module] 完全保留
    assert!(content.contains("[other_module]"));
    assert!(content.contains("foo = \"bar\""));
}

/// 根级(不在任何表里)的用户 key 也必须保留 —— README 承诺"顶层 key 全部保留".
///
/// 回归:prune 从文档根开始递归,把根层不在 schema footprint 里的标量 / 数组
/// 当成 stale leaf 删掉了(自定义**表**反而没事,所以很容易漏).
#[test]
fn write_output_with_format_toml_preserves_root_level_user_keys() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.toml");
    fs::write(
        &path,
        r#"custom_flag = true
tags = ["a", "b"]

[server]
host = "x"
"#,
    )
    .unwrap();

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"server.host","label":"H","type":"string","default":"x"}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("server.host", serde_json::json!("changed"));

    write_output(&path, &schema, &state, true, OutputFormat::Toml).expect("write should succeed");

    let content = fs::read_to_string(&path).unwrap();
    assert!(content.contains("changed"));
    assert!(
        content.contains("custom_flag = true"),
        "根级标量被删了:\n{content}"
    );
    assert!(
        content.contains(r#"tags = ["a", "b"]"#),
        "根级数组被删了:\n{content}"
    );
}

/// 空对象 leaf(例如把 `key_value` 的所有行删光)必须写出来,不能整个 key 消失.
///
/// 对象值被标成 `implicit = true` 时,toml_edit 对"没有子值的 implicit table"
/// 不输出任何内容 —— 文件里 key 没了,重启读不到又回退默认值,用户的清空操作被撤销.
#[test]
fn write_output_with_format_toml_keeps_empty_object_leaf() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.toml");

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"env","label":"E","type":"key_value","default":{"A":"1"}}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("env", serde_json::json!({}));

    write_output(&path, &schema, &state, true, OutputFormat::Toml).expect("write should succeed");

    let content = fs::read_to_string(&path).unwrap();
    assert!(
        content.contains("env"),
        "空对象 leaf 被整个省略了:\n{content}"
    );
    let read = read_output(&path, &schema, OutputFormat::Toml).expect("read back");
    assert_eq!(
        read.get("env"),
        Some(&serde_json::json!({})),
        "读回应是空对象,而不是缺失(缺失会回退默认值)"
    );
}

/// TOML 拒绝 null 字段.检查错误信息含 item.key.
#[test]
fn write_output_with_format_toml_rejects_null_field_with_item_key() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.toml");

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"server.maybe","label":"M","type":"boolean","default":false}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("server.maybe", serde_json::Value::Null);

    let result = write_output(&path, &schema, &state, true, OutputFormat::Toml);
    let err = result.expect_err("null should fail");
    let msg = err.short(Lang::Zh);
    assert!(msg.contains("server.maybe"), "错误应含 key,实际:{msg}");
    // 文件不应被创建(冷启动)
    assert!(!path.exists());
}

/// TOML 拒绝 heterogeneous array.
#[test]
fn write_output_with_format_toml_rejects_heterogeneous_array_with_item_key() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.toml");

    // 用 string 类型 schema,但塞入数组值模拟异构数组.
    // (schema 校验本身不一定允许 list,这里只测写盘的预检.)
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"server.tags","label":"T","type":"string","default":"x"}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set(
        "server.tags",
        serde_json::json!(["1", 2, "three"]), // string + int + string = heterogeneous
    );

    let result = write_output(&path, &schema, &state, true, OutputFormat::Toml);
    let err = result.expect_err("异构数组应失败");
    let msg = err.short(Lang::Zh);
    assert!(msg.contains("server.tags"), "错误应含 key,实际:{msg}");
}

/// 冷启动:目标文件不存在时,依然能成功写出合法 TOML.
#[test]
fn write_output_with_format_toml_cold_start_when_file_missing() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("cold.toml");

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"name","label":"N","type":"string","default":"alice"},
        {"key":"port","label":"P","type":"integer","default":80}
    ]}"#,
    );
    let state = AppState::from_schema(&schema);

    write_output(&path, &schema, &state, true, OutputFormat::Toml)
        .expect("cold start write should succeed");
    assert!(path.is_file());
    let raw = fs::read_to_string(&path).unwrap();
    // 反向 parse 验证确实是合法 TOML
    let _v: toml::Value = toml::from_str(&raw).expect("应为合法 TOML");
    assert!(raw.contains("alice"));
}

/// 默认 format = JSON:旧 schema(没 format 字段)零行为变化.
#[test]
fn write_output_default_is_json_when_format_field_missing() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("legacy.json");
    let schema_json = r#"{"configs":[
        {"key":"x","label":"X","type":"string","default":"hello"}
    ]}"#;
    let schema = parse_schema(schema_json);
    let state = AppState::from_schema(&schema);

    // 不出现 format 字段 → 反序列化默认值 = Json → 写 JSON
    write_output(&path, &schema, &state, true, OutputFormat::Json).unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    // JSON 顶层是 object
    assert!(v.is_object());
    assert_eq!(v["x"], "hello");
}

/// TOML 读端:dotted-path scalar 正确反序列化.
#[test]
fn read_output_with_format_toml_returns_typed_overrides() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("rt.toml");
    fs::write(
        &path,
        r#"[server]
host = "x.example.com"
port = 8080
"#,
    )
    .unwrap();

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"server.host","label":"H","type":"string","default":""},
        {"key":"server.port","label":"P","type":"integer","default":0}
    ]}"#,
    );

    let m = read_output(&path, &schema, OutputFormat::Toml).unwrap();
    assert_eq!(
        m.get("server.host").and_then(|v| v.as_str()),
        Some("x.example.com")
    );
    assert_eq!(m.get("server.port").and_then(|v| v.as_i64()), Some(8080));
}

// =============================================================================
// Phase 2.5: Commit 1 — 嵌套 UnsupportedType 错误保留完整 item.key 路径
// =============================================================================

/// 嵌套对象里含 null 时,错误 key 应该是 schema leaf + 子路径,
/// 而非空字符串.
#[test]
fn write_output_with_format_toml_nested_null_error_carries_full_key() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("nested.toml");
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a.b.c","label":"C","type":"string","default":"x"}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    // schema leaf 是 a.b.c,但 inner null 应能精确定位到 .b.c
    state.set("a.b.c", serde_json::json!({"b": {"c": null}}));
    let r = write_output(&path, &schema, &state, true, OutputFormat::Toml);
    let err = r.expect_err("null should fail");
    let msg = err.short(Lang::Zh);
    // 子路径必须可见,而非空 key
    assert!(
        msg.contains("a.b.c") && msg.contains("b") && msg.contains("c"),
        "错误应含完整路径 a.b.c 子节点,实际:{msg}"
    );
}

// =============================================================================
// Phase 2.5: Commit 2 — TOML 1.1 数组里 inline table 写入支持
// =============================================================================

/// `defaults = [{k = "x"}, {k = "y"}]` 这种全 inline-table-of-objects 的形态
/// 应当被序列化为单行 `[{k="x"}, {k="y"}]`,不再是 "array 元素必须是 scalar" 错误.
#[test]
fn write_output_with_format_toml_supports_array_of_inline_tables() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("arr.toml");
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"defaults","label":"D","type":"string","default":"x"}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set(
        "defaults",
        serde_json::json!([{"k": "alpha"}, {"k": "beta"}]),
    );

    write_output(&path, &schema, &state, true, OutputFormat::Toml)
        .expect("array of inline tables should write successfully");
    let content = fs::read_to_string(&path).unwrap();
    // 序列化形态:`defaults = [{ k = "alpha" }, { k = "beta" }]`
    // toml_edit 接受 inline-table 渲染为紧凑或带空格,我们只锁信息等价.
    assert!(content.contains("alpha"));
    assert!(content.contains("beta"));
    assert!(content.contains("defaults"));
    // 验证反读:toml 解析器接受这个文件,且拿到 array-of-tables 形数据.
    let parsed: toml::Value = toml::from_str(&content).unwrap();
    let arr = parsed
        .get("defaults")
        .and_then(|v| v.as_array())
        .expect("defaults array");
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0].get("k").and_then(|v| v.as_str()), Some("alpha"));
    assert_eq!(arr[1].get("k").and_then(|v| v.as_str()), Some("beta"));
}

/// 数组里混合 object 和 scalar 仍然被 heterogeneous 检查拒绝.
#[test]
fn write_output_with_format_toml_rejects_mixed_object_scalar_in_array() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("mix.toml");
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"defaults","label":"D","type":"string","default":"x"}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set(
        "defaults",
        serde_json::json!([{"k":"alpha"}, "scalar"]), // object then scalar → heterogeneous
    );
    let r = write_output(&path, &schema, &state, true, OutputFormat::Toml);
    let err = r.expect_err("mixed should fail");
    let msg = err.short(Lang::Zh);
    assert!(
        msg.contains("defaults"),
        "错误应包含 schema leaf key: {msg}"
    );
}

// =============================================================================
// Phase 2.5: Commit 3 — output 走 .tmp + rename 原子写盘
// =============================================================================

/// TOML 写盘也走原子写.把 target 改成目录后,rename 会失败,旧文件应保留不动.
#[test]
fn write_output_with_format_toml_cleans_tmp_on_rename_failure() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("out.toml");

    // 让目标是非空目录 → rename 必然失败(目录里有 placeholder).
    fs::create_dir(&path).expect("create dir at target path");
    fs::write(path.join("placeholder"), "x").expect("write placeholder");

    let cfg = default_schema();
    let state = AppState::from_schema(&cfg);
    let result = write_output(&path, &cfg, &state, false, OutputFormat::Toml);

    assert!(result.is_err(), "rename 失败应让 write_output 报错");
    assert!(path.is_dir(), "失败后目标目录必须原样保留");
    assert_eq!(
        fs::read_to_string(path.join("placeholder")).unwrap(),
        "x",
        "目标目录里的内容不能被写盘过程破坏"
    );
    let leftovers = tmp_files(dir.path());
    assert!(
        leftovers.is_empty(),
        "TOML 写盘失败后必须清理自己的临时文件:{leftovers:?}"
    );
}

/// atomic 路径正常时,用户手写注释与自定义表应仍在(沿用 preserve-on-rewrite).
/// 验证我们没有意外切回 overwrite 语义.
#[test]
fn write_output_atomic_path_preserves_comments_and_user_tables() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("atomic.toml");
    fs::write(
        &path,
        "# User header\n[user_added_table]\nmy_custom = true\n",
    )
    .unwrap();

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"x","label":"X","type":"string","default":"old"}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("x", serde_json::json!("new"));

    write_output(&path, &schema, &state, true, OutputFormat::Toml).unwrap();
    let content = fs::read_to_string(&path).unwrap();
    assert!(content.contains("# User header"));
    assert!(content.contains("[user_added_table]"));
    assert!(content.contains("my_custom = true"));
    assert!(content.contains("\"new\"") || content.contains("'new'"));
}

// =============================================================================
// Phase 2.5: Commit 5 — dotted-key + 深嵌套 edge cases
// =============================================================================

/// 初文件用 dotted-key 写法(`a.b = 1`)也被读-改-写保留.
#[test]
fn write_output_with_format_toml_preserves_dotted_key_root_form() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("dotted.toml");
    // 初文件混合两种 dotted 写法:toplevel 用 dotted,嵌套用 table — 都应被解析.
    fs::write(
        &path,
        r#"# keep me
server.host = ""
server.port = 8080
"#,
    )
    .unwrap();

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"server.host","label":"H","type":"string","default":"x"},
        {"key":"server.port","label":"P","type":"integer","default":0}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("server.host", serde_json::json!("x.example"));
    state.set("server.port", serde_json::json!(8080));

    write_output(&path, &schema, &state, true, OutputFormat::Toml).unwrap();
    let content = fs::read_to_string(&path).unwrap();
    // dotted-key 形态写盘后,toml_edit 0.25 会归一化(可能把 a.b = 1 渲染成
    // [a]\nb = 1 形式).Phase 2 的 preserve-on-rewrite 是"在 [a] table 内"严格
    // 保留;dotted-key 初形态被归一化是 by design.
    // 本测只锁:
    //   1. 写盘不丢失数据(反读等价)
    //   2. 不抛错
    // (注释保留行为由 preserves_user_comments_and_order 覆盖 table 形态.)
    assert!(content.contains("x.example"));
    assert!(content.contains("8080"));
    let parsed: toml::Value = toml::from_str(&content).unwrap();
    assert_eq!(
        parsed
            .get("server")
            .and_then(|v| v.get("host"))
            .and_then(|v| v.as_str()),
        Some("x.example"),
    );
    assert_eq!(
        parsed
            .get("server")
            .and_then(|v| v.get("port"))
            .and_then(|v| v.as_integer()),
        Some(8080),
    );
    // 渲染形态:dotted 和 table 都允许.
    assert!(
        content.contains("server.host") || content.contains("[server]\nhost"),
        "渲染应包含 server.host 信息,实际:\n{content}"
    );
}

/// 4 层嵌套的 schema 应能正确走读 - 改 - 写.
#[test]
fn write_output_with_format_toml_supports_4_level_nesting() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("deep.toml");
    // 冷启动 4 层 schema,看 toml_edit 的 implicit table 渲染能否生成 `[a.b.c]` 之类.
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a.b.c.d","label":"D","type":"string","default":"old"}
    ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("a.b.c.d", serde_json::json!("deep-value"));

    write_output(&path, &schema, &state, true, OutputFormat::Toml).unwrap();
    let content = fs::read_to_string(&path).unwrap();
    let parsed: toml::Value = toml::from_str(&content).expect("应该解析合法");
    assert_eq!(
        parsed
            .get("a")
            .and_then(|v| v.get("b"))
            .and_then(|v| v.get("c"))
            .and_then(|v| v.get("d"))
            .and_then(|v| v.as_str()),
        Some("deep-value"),
        "4 层嵌套 leaf 必须正确写入并能被 toml::from_str 反读"
    );
}
#[test]
fn toml_parse_failure_keeps_original_and_removes_tmp() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("broken.toml");
    let original = "[server\nhost = \"broken\"\n";
    fs::write(&path, original).unwrap();
    let schema = parse_schema(
        r#"{"configs":[{"key":"server.host","label":"Host","type":"string","default":"new"}]}"#,
    );
    let state = AppState::from_schema(&schema);

    let err = write_output(&path, &schema, &state, true, OutputFormat::Toml)
        .expect_err("非法 TOML 必须拒绝覆盖");
    assert!(matches!(err, configen::io::OutputWriteError::Parse { .. }));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    // 临时文件名带 pid + 序号(并发写隔离),所以这里断言"目录里不留任何 .tmp".
    let leftovers: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "遗留临时文件:{leftovers:?}");
}

#[test]
fn toml_heterogeneous_array_reports_first_bad_index() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.toml");
    let schema = parse_schema(
        r#"{"configs":[{"key":"server.options","label":"Options","type":"string","default":"x"}]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("server.options", serde_json::json!(["fast", 1]));

    let err = write_output(&path, &schema, &state, true, OutputFormat::Toml)
        .expect_err("异构数组必须拒绝");
    match err {
        configen::io::OutputWriteError::UnsupportedType { key, .. } => {
            assert_eq!(key, "server.options[1]");
        }
        other => panic!("错误类型不符: {other:?}"),
    }
    assert!(!path.exists());
}

#[test]
fn toml_preserves_array_of_tables_outside_schema_and_is_idempotent() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.toml");
    let original = r#"[server]
host = "old"

# 用户维护的数组表
[[user_entries]]
name = "custom"

[[user_entries]]
name = "another"
"#;
    fs::write(&path, original).unwrap();
    let schema = parse_schema(
        r#"{"configs":[{"key":"server.host","label":"Host","type":"string","default":"new"}]}"#,
    );
    let state = AppState::from_schema(&schema);

    write_output(&path, &schema, &state, true, OutputFormat::Toml).unwrap();
    let once = fs::read_to_string(&path).unwrap();
    write_output(&path, &schema, &state, true, OutputFormat::Toml).unwrap();
    let twice = fs::read_to_string(&path).unwrap();
    assert_eq!(once, twice, "重复保存应稳定");
    assert!(twice.contains("# 用户维护的数组表"));
    let edit_doc: toml_edit::DocumentMut = twice.parse().unwrap();
    assert_eq!(
        edit_doc["user_entries"].as_array_of_tables().unwrap().len(),
        2
    );
    let parsed: toml::Value = toml::from_str(&twice).unwrap();
    assert_eq!(parsed["user_entries"].as_array().unwrap().len(), 2);
}

#[test]
fn toml_writes_integer_and_float_with_distinct_types() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("numbers.toml");
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"count","label":"Count","type":"integer","default":7},
        {"key":"ratio","label":"Ratio","type":"number","default":1.5}
    ]}"#,
    );
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Toml).unwrap();
    let parsed: toml::Value = toml::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert!(parsed["count"].is_integer());
    assert!(parsed["ratio"].is_float());
}

// === read_output + groups.items(嵌套路径) 覆盖 ===
// 历史上 read_output 只遍历 schema.configs(顶层),对 groups.items 路径永远读不到,
// 引发"冷启动丢值 / reload_policy on_change 失效" BUG.
// 这组测试守护:无论字段藏在顶层 configs 还是 groups.items,JSON/TOML 都能正确读出.

#[test]
fn read_output_json_picks_up_groups_items_nested_keys() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("nested.json");
    fs::write(
        &path,
        r#"{"top":{"a":"alpha"},"part_number":{"color":"3","diode":"2"}}"#,
    )
    .unwrap();
    let schema_raw = r#"{
        "title":"t","output":{"path":"x.json"},
        "configs":[
            {"key":"top.a","label":"Top A","type":"string","default":"alpha"}
        ],
        "groups":[{
            "key":"g1","label":"G1","items":[
                {"key":"part_number.color","label":"Color","type":"string","default":"蓝色"},
                {"key":"part_number.diode","label":"Diode","type":"string","default":"1"}
            ]
        }]
    }"#;
    let schema: ConfigSchema = serde_json::from_str(schema_raw).unwrap();
    let v = read_output(&path, &schema, OutputFormat::Json).unwrap();

    // 顶层 + groups.items 都被读到
    assert_eq!(v.get("top.a"), Some(&serde_json::json!("alpha")));
    assert_eq!(v.get("part_number.color"), Some(&serde_json::json!("3")));
    assert_eq!(v.get("part_number.diode"), Some(&serde_json::json!("2")));
    assert_eq!(v.len(), 3, "应读到全部 3 个 key,got={:?}", v);
}

#[test]
fn read_output_toml_picks_up_groups_items_nested_keys() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("nested.toml");
    fs::write(
        &path,
        r#"
top = { a = "alpha" }

[part_number]
color = "3"
diode = "2"
"#,
    )
    .unwrap();
    let schema_raw = r#"{
        "title":"t","output":{"path":"x.toml"},
        "configs":[
            {"key":"top.a","label":"Top A","type":"string","default":"alpha"}
        ],
        "groups":[{
            "key":"g1","label":"G1","items":[
                {"key":"part_number.color","label":"Color","type":"string","default":"蓝色"},
                {"key":"part_number.diode","label":"Diode","type":"string","default":"1"}
            ]
        }]
    }"#;
    let schema: ConfigSchema = serde_json::from_str(schema_raw).unwrap();
    let v = read_output(&path, &schema, OutputFormat::Toml).unwrap();

    assert_eq!(v.get("top.a"), Some(&serde_json::json!("alpha")));
    assert_eq!(v.get("part_number.color"), Some(&serde_json::json!("3")));
    assert_eq!(v.get("part_number.diode"), Some(&serde_json::json!("2")));
    assert_eq!(v.len(), 3, "TOML 也应读到全部 3 个 key,got={:?}", v);
}

#[test]
fn read_output_json_picks_up_groups_items_with_option_values() {
    // 复现用户实际场景:group.items + option_values (string → string 映射)
    let dir = tempdir().unwrap();
    let path = dir.path().join("ov.json");
    fs::write(&path, r#"{"part_number":{"color":"3"}}"#).unwrap();

    let schema_raw = r#"{
        "title":"t","output":{"path":"x.json"},
        "groups":[{
            "key":"g1","label":"G1","items":[{
                "key":"part_number.color","label":"Color","type":"string_enum",
                "default":"蓝色",
                "options":["灰色","蓝色","绿色"],
                "option_values":{"灰色":"1","蓝色":"4","绿色":"3"}
            }]
        }]
    }"#;
    let schema: ConfigSchema = serde_json::from_str(schema_raw).unwrap();
    let v = read_output(&path, &schema, OutputFormat::Json).unwrap();

    // value_matches_item_type 在 option_values 场景下检查 map.values() 集合;
    // map.values() = ["1","4","3"],"3" ∈ 该集合 → 通过校验
    assert_eq!(
        v.get("part_number.color"),
        Some(&serde_json::json!("3")),
        "mapped value 字符串应通过校验并进入 overrides"
    );

    // 进一步:把它喂进 from_schema_with_overrides,state 应当读到 "3" 而非 default "4"
    let state = AppState::from_schema_with_overrides(&schema, &v);
    let item = schema
        .all_items()
        .into_iter()
        .find(|i| i.key == "part_number.color")
        .expect("item exists");
    assert_eq!(
        state.get("part_number.color"),
        Some(&serde_json::json!("3")),
        "state 应是 override '3' 而非 effective default '4'"
    );
    let label = item.resolve_label_for_value(state.get("part_number.color").unwrap());
    assert_eq!(
        label,
        Some("绿色".to_string()),
        "反查应回到 '绿色',got={:?}",
        label
    );
}

#[test]
fn read_output_key_at_top_level_can_look_like_group_path() {
    // 反例防御:schema 顶层声明 `a.b`(没有 group),JSON 写 `{"a":{"b":"v"}}`,
    // 仍应被正确读到.这是 take_at_path 已有的能力,只验证未被引入的回归.
    let dir = tempdir().unwrap();
    let path = dir.path().join("t.json");
    fs::write(&path, r#"{"a":{"b":"v"}}"#).unwrap();
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"a.b","label":"X","type":"string","default":"d"}
        ]}"#,
    );
    let v = read_output(&path, &schema, OutputFormat::Json).unwrap();
    assert_eq!(v.get("a.b"), Some(&serde_json::json!("v")));
}

// =============================================================================
// ShellCommand.serial 字段 + 串行 worker 守护测试
// ----------------------------------------------------------------------------
// Bug 背景:用户快速切换 string_enum 选项时,多个 rsync 进程并发跑同一文件,
// 远端可能拿到不一致的快照.新增 `serial: true` 字段后,相同 command 字符串
// 的触发应通过共享 worker 串行执行.
// =============================================================================

/// 缺省:ShellCommand 的 serial 字段反序列化默认为 false.
#[test]
fn shell_command_serial_field_defaults_to_false() {
    let toml = r#"
command = "echo"
args = []
shell = false
"#;
    let cmd: ShellCommand = toml::from_str(toml).unwrap();
    assert!(!cmd.serial, "未指定 serial 字段时应默认为 false");

    // 反过来:也可以构造并显式置 true,然后断言被读回
    let cmd_with = ShellCommand {
        command: "echo".into(),
        args: vec![],
        shell: false,
        serial: true,
    };
    assert!(cmd_with.serial);
}

/// PostSaveConfig 的 commands 列表能正确解析 serial = true.
#[test]
fn post_save_commands_serial_field_is_parsed() {
    let toml = r#"
enabled = true

[[commands]]
command = "/tmp/rsync.sh"
shell = true
serial = true

[[commands]]
command = "/tmp/local-notify.sh"
shell = true
serial = false
"#;
    let cfg: PostSaveConfig = toml::from_str(toml).unwrap();
    assert_eq!(cfg.commands.len(), 2);
    assert!(cfg.commands[0].serial, "rsync 命令应被标记为 serial");
    assert!(!cfg.commands[1].serial, "本地通知应保持 false");
    assert!(cfg.commands[0].shell);
}

/// ItemAction 的 commands 列表也能正确解析 serial = true(共用 ShellCommand).
#[test]
fn item_action_commands_serial_field_is_parsed() {
    let toml = r#"
label = "同步"

[[commands]]
command = "/tmp/rsync.sh"
shell = true
serial = true
"#;
    let action: ItemAction = toml::from_str(toml).unwrap();
    assert_eq!(action.commands.len(), 1);
    assert!(action.commands[0].serial, "ItemAction 也应支持 serial");
}

/// 串行路径:serial=true 的命令经 `spawn_plan` 触发后,应能收到正常的
/// PostSaveSummary(不丢失 summary 字段,语义与并发路径一致).
#[test]
fn serial_true_command_runs_through_serial_worker_and_emits_summary() {
    use std::sync::mpsc;
    use std::time::Duration;

    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: "true".into(),
            args: vec![],
            shell: true,
            serial: true,
        }],
        timeout_ms: Some(2000),
        stop_on_error: true,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    let (tx, rx) = mpsc::channel();
    submit_post_save(cfg, "post_save", None, tx);
    // 等到 worker 处理完成(worker 在另一线程)
    let summary = rx
        .recv_timeout(Duration::from_secs(3))
        .expect("串行 worker 应当在 3s 内返回 summary");
    assert_eq!(summary.origin, "post_save");
    assert_eq!(summary.total, 1);
    assert_eq!(summary.failed, 0);
    assert!(summary.first_failure.is_none());
}

/// 串行路径:同一 command 字符串多次触发时,共享 worker → 总耗时 ≈ N × 单次.
#[test]
fn serial_commands_with_same_command_share_worker() {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    const N: usize = 4;
    const SLEEP_MS: u64 = 200;

    // shell 模式 sleep ${SLEEP_MS} 毫秒,然后退出 0.
    let sleep_cmd = format!("sleep 0.{}", SLEEP_MS);
    let cfg = PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: sleep_cmd.clone(),
            args: vec![],
            shell: true,
            serial: true,
        }],
        timeout_ms: Some(10_000),
        stop_on_error: true,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    let (tx, rx) = mpsc::channel();
    let start = Instant::now();
    for _ in 0..N {
        submit_post_save(cfg.clone(), "post_save", None, tx.clone());
    }
    for _ in 0..N {
        let _ = rx
            .recv_timeout(Duration::from_secs(15))
            .expect("serial worker 应在 15s 内返回 N 个 summary");
    }
    let elapsed = start.elapsed();

    // 串行:N 次 × SLEEP_MS.给 50% 的下限避免 CI 抖动,但仍必须显著大于单次.
    let min_serial = Duration::from_millis(SLEEP_MS * N as u64 - 50);
    assert!(
        elapsed >= min_serial,
        "serial=true 同名命令应串行执行:elapsed={:?}, 至少 {:?}",
        elapsed,
        min_serial
    );
}

/// 不同 command 字符串各自独立 worker:并发触发应并行,总耗时 ≈ 1 × 单次.
#[test]
fn serial_commands_with_different_command_run_in_parallel() {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    const N: usize = 4;
    const SLEEP_MS: u64 = 200;

    let (tx, rx) = mpsc::channel();
    let start = Instant::now();
    for i in 0..N {
        // 每个 i 用不同的 command 路径,触发不同 worker(或并发路径)
        let sleep_cmd = format!("sleep 0.{} #{}", SLEEP_MS, i);
        let cfg = PostSaveConfig {
            enabled: true,
            commands: vec![ShellCommand {
                command: sleep_cmd,
                args: vec![],
                shell: true,
                serial: true, // 即便标 serial,不同 command 字符串仍并行
            }],
            timeout_ms: Some(10_000),
            stop_on_error: true,
            blocking: false,
            blocking_text: None,
            blocking_background: None,
            blocking_color: None,
            blocking_size: None,
        };
        submit_post_save(cfg, "post_save", None, tx.clone());
    }
    for _ in 0..N {
        let _ = rx
            .recv_timeout(Duration::from_secs(15))
            .expect("并行触发应在 15s 内收到 N 个 summary");
    }
    let elapsed = start.elapsed();

    // 并行:4 个不同 worker → 总耗时 ≈ 1 × SLEEP_MS(再加调度抖动)
    let max_parallel = Duration::from_millis(SLEEP_MS + 800);
    assert!(
        elapsed < max_parallel,
        "不同 command 字符串应并行执行:elapsed={:?}, 应小于 {:?}",
        elapsed,
        max_parallel
    );
}

/// 回归保护:serial=false 仍走并发路径,总耗时 ≈ 1 × 单次.
/// 不允许本次重构把"并发"路径错误地串行化.
#[test]
fn serial_false_command_still_runs_concurrently_as_before() {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    const N: usize = 4;
    const SLEEP_MS: u64 = 200;

    let (tx, rx) = mpsc::channel();
    let start = Instant::now();
    for i in 0..N {
        let sleep_cmd = format!("sleep 0.{} #{}", SLEEP_MS, i);
        let cfg = PostSaveConfig {
            enabled: true,
            commands: vec![ShellCommand {
                command: sleep_cmd,
                args: vec![],
                shell: true,
                serial: false,
            }],
            timeout_ms: Some(10_000),
            stop_on_error: true,
            blocking: false,
            blocking_text: None,
            blocking_background: None,
            blocking_color: None,
            blocking_size: None,
        };
        submit_post_save(cfg, "post_save", None, tx.clone());
    }
    for _ in 0..N {
        let _ = rx
            .recv_timeout(Duration::from_secs(15))
            .expect("serial=false 应保持并发,15s 内收到 N 个 summary");
    }
    let elapsed = start.elapsed();

    // 并发:总耗时 ≈ 1 × SLEEP_MS(给 800ms 调度抖动上限)
    let max_parallel = Duration::from_millis(SLEEP_MS + 800);
    assert!(
        elapsed < max_parallel,
        "serial=false 必须保持并发(回归保护):elapsed={:?}, 应小于 {:?}",
        elapsed,
        max_parallel
    );
}

// ============================================================================
// render_output_json:剪贴板复制与写盘必须共用同一份渲染
// ============================================================================

/// 复制到剪贴板的文本必须与写进文件的内容逐字一致.
///
/// 抽 `render_output_json` 就是为了让这两条路共用一份实现 —— 这条测试锁住它们不会
/// 各自漂移.(在此之前只有 `write_output_json` 一个消费者,「复制配置」这个需求
/// 本来会逼出第二份渲染代码.)
#[test]
fn render_output_json_matches_written_file() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("out.json");
    let schema = parse_schema(
        r#"{"configs":[
            {"key":"k","label":"K","type":"boolean","default":false},
            {"key":"server.host","label":"主机","type":"string","default":"localhost"}
        ]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    state.set("k", serde_json::json!(true));

    let rendered = render_output_json(&schema, &state).expect("渲染不应失败");
    write_output(&path, &schema, &state, true, OutputFormat::Json).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();

    assert_eq!(rendered, written, "剪贴板内容与文件内容必须一致");
}

/// 点号路径要展开成嵌套对象,与 output 文件的形状一致.
#[test]
fn render_output_json_expands_dotted_keys() {
    let schema = parse_schema(
        r#"{"configs":[{"key":"server.host","label":"主机","type":"string","default":"localhost"}]}"#,
    );
    let state = AppState::from_schema(&schema);
    let rendered = render_output_json(&schema, &state).unwrap();
    let v: serde_json::Value = serde_json::from_str(&rendered).unwrap();
    assert_eq!(v["server"]["host"], serde_json::json!("localhost"));
}

// ---------------------------------------------------------------------------
// render_output —— 预览面板用的那条路
// ---------------------------------------------------------------------------

/// 预览渲染出来的东西必须和**真正落盘的字节**完全一致.
///
/// 这是预览面板全部的信用所在:用户会照着它核对字段名、点号 key 摊平后的层级、
/// `option_values` 的映射结果.渲染若另写一套,它迟早与写盘漂移,而一个会说谎的
/// 预览比没有预览更糟 —— 没有预览时用户至少知道自己没看到.
///
/// 所以这里不逐字抄期望值,而是「先真写一次,再拿渲染结果与之逐字节比」:
/// 期望值从写盘那条路现取,漂移必然被抓.
#[test]
fn render_output_matches_what_write_output_puts_on_disk() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"server.host","label":"Host","type":"string","default":"127.0.0.1"},
        {"key":"server.port","label":"Port","type":"integer","default":8080},
        {"key":"debug","label":"Debug","type":"boolean","default":false}
    ]}"#,
    );

    for (name, format) in [
        ("out.json", OutputFormat::Json),
        ("out.toml", OutputFormat::Toml),
    ] {
        let dir = tempdir().unwrap();
        let path = dir.path().join(name);
        let mut state = AppState::from_schema(&schema);
        state.set("server.port", serde_json::json!(9090));

        // 先埋一份"用户在盘上已有的东西"再写:没有这一步,读不读已有文件渲染出来的
        // 字节是一样的,这条测试就抓不到"预览忽略了盘上那份"这一类漂移.
        if format == OutputFormat::Toml {
            fs::write(
                &path,
                "# 用户手写的文件头\n\n[custom]\n# 自定义表里的注释\nkeep = 1\n",
            )
            .unwrap();
        }
        write_output(&path, &schema, &state, true, format).expect("写盘应成功");
        let on_disk = fs::read_to_string(&path).unwrap();
        let rendered =
            configen::io::render_output(Some(&path), &schema, &state, format).expect("渲染应成功");
        assert_eq!(
            rendered, on_disk,
            "{name}:预览渲染与实际落盘不一致 —— 预览面板显示的东西会骗人"
        );
    }
}

/// TOML 是 read-modify-write:预览必须把**用户手写的注释**也带上.
///
/// 这是最容易漂移的一处 —— 只序列化当前 state 的实现(比如直接 `toml::to_string`)
/// 会扔掉已有文件里的东西,而盘上那份是带着的.用 JSON 那份做对照验不出来,所以单独钉.
///
/// 这里覆盖的是**文件头注释**与 **schema 不管的自定义表里的注释**;挂在被改写的那
/// 一行本身的两种注释(上方 / 行尾)由 `comments_on_the_rewritten_line_itself_survive`
/// 单独钉.
#[test]
fn render_output_toml_keeps_user_comments_like_the_real_writer() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("keep.toml");
    // 文件头注释 + 一个 schema 不管的自定义表 —— 两者写盘后都该留着.
    fs::write(
        &path,
        "# 这行注释不能被写没\n\n[custom]\n# 自定义表里的注释\nx = 1\n\n[server]\nport = 1\n",
    )
    .unwrap();

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"host","label":"Host","type":"string","default":"0.0.0.0"},
        {"key":"server.port","label":"Port","type":"integer","default":8080}
    ]}"#,
    );
    let state = AppState::from_schema(&schema);

    let rendered =
        configen::io::render_output(Some(&path), &schema, &state, OutputFormat::Toml).unwrap();
    for keep in ["这行注释不能被写没", "# 自定义表里的注释"] {
        assert!(
            rendered.contains(keep),
            "预览没带上「{keep}」,而盘上那份会带:\n{rendered}"
        );
    }
    assert!(rendered.contains("x = 1"), "自定义表应留着:\n{rendered}");

    // 再真写一次,两者仍逐字节相同 —— 这才是"预览不说谎"的判据.
    write_output(&path, &schema, &state, true, OutputFormat::Toml).unwrap();
    let on_disk = fs::read_to_string(&path).unwrap();
    assert_eq!(rendered, on_disk, "预览与落盘不一致");
}

/// 挂在**被改写的那一行**上的注释也必须活下来.
///
/// 与上一条不同,这里钉的是注释的位置:`toml_edit` 里一行 `port = 8080 # 说明`
/// 的装饰分散在两处 —— 上方那几行注释挂在 `Key::leaf_decor`,
/// 行尾注释挂在 `Value` 的 suffix.此前写盘走 `Table::insert`,它把 `Key` 连同
/// decor 一起换掉,于是文件头注释活着、自定义表活着,**唯独挂在字段正上方的那句
/// 说明每存一次少一句**.而那句话恰恰是用户最当回事的一句("这个端口别乱改").
#[test]
fn comments_on_the_rewritten_line_itself_survive() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("inline-comment.toml");
    fs::write(
        &path,
        "# 文件头\n\
         [server]\n\
         # 这台机器的监听地址,别改成 0.0.0.0\n\
         port = 8080 # 行尾也要留着\n\
         host = \"0.0.0.0\"\n",
    )
    .unwrap();

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"server.host","label":"Host","type":"string","default":"127.0.0.1"},
        {"key":"server.port","label":"Port","type":"integer","default":9090}
    ]}"#,
    );
    let state = AppState::from_schema(&schema);

    write_output(&path, &schema, &state, true, OutputFormat::Toml).unwrap();
    let content = fs::read_to_string(&path).unwrap();

    for keep in [
        "# 文件头",
        "# 这台机器的监听地址,别改成 0.0.0.0",
        "# 行尾也要留着",
    ] {
        assert!(
            content.contains(keep),
            "保存一次就把「{keep}」写没了:\n{content}"
        );
    }
    // 值仍然按 state 更新 —— 保注释不能变成"干脆不写了".
    // host 盘上是 0.0.0.0 而 schema 缺省是 127.0.0.1,state 以缺省起步,所以写回 127.0.0.1.
    assert!(content.contains("port = 9090"), "值没更新:\n{content}");
    assert!(
        content.contains("host = \"127.0.0.1\""),
        "值没更新:\n{content}"
    );
}

/// 用户把父表写成**行内表**(`server = { port = 8080 }`)时,叶子也必须写得进去.
///
/// `set_dotted_path` 逐段向下走,到叶子那一步要 `as_table_mut()` 拿到父表 ——
/// 而行内表是 `Item::Value(Value::InlineTable)`,那个 `as_table_mut()` 返回 `None`,
/// 于是整个写入**静默跳过**:用户改了、界面显示改了、盘上那一行纹丝不动,
/// 没有任何报错.行内表是 TOML 里很常见的写法,这条不能靠"用户别那么写"绕过.
#[test]
fn leaf_under_an_inline_table_still_gets_written() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("inline-table.toml");
    fs::write(&path, "[server]\nhost = \"127.0.0.1\"\n").unwrap();
    // 先写一次,再把 server 表改写成行内表形式(模拟用户手工整理过的文件).
    fs::write(&path, "server = { host = \"0.0.0.0\", port = 1 }\n").unwrap();

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"server.host","label":"Host","type":"string","default":"127.0.0.1"},
        {"key":"server.port","label":"Port","type":"integer","default":9090}
    ]}"#,
    );
    let state = AppState::from_schema(&schema);

    write_output(&path, &schema, &state, true, OutputFormat::Toml).unwrap();
    let content = fs::read_to_string(&path).unwrap();
    assert!(
        content.contains("port = 9090"),
        "行内表里的叶子没被写入 —— 用户改了但盘上没变,且无声:\n{content}"
    );
    assert!(
        content.contains("host = \"127.0.0.1\""),
        "值没更新:\n{content}"
    );
}

/// 行内表里**没有**这个叶子时,写入要能落下去 —— 这条路上踩空会 panic.
///
/// 与上一条是同一个 `None` 的两种后果:`get_mut` 拿不到已有叶子就走"新建中间段"
/// 分支,那里 `as_table_mut()` 对行内表同样返回 `None`,接着一个 `.expect` 当场炸.
/// 写盘跑在后台任务里,炸在那里的表现是"保存失败",比静默丢写容易看见,但仍然
/// 是用户手写一份合法 TOML 就能触发.
#[test]
fn leaf_missing_from_an_inline_table_is_added_instead_of_panicking() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("inline-table-new-leaf.toml");
    fs::write(&path, "server = { host = \"0.0.0.0\" }\n").unwrap();

    let schema = parse_schema(
        r#"{"configs":[
        {"key":"server.host","label":"Host","type":"string","default":"127.0.0.1"},
        {"key":"server.port","label":"Port","type":"integer","default":9090}
    ]}"#,
    );
    let state = AppState::from_schema(&schema);

    write_output(&path, &schema, &state, true, OutputFormat::Toml).unwrap();
    let content = fs::read_to_string(&path).unwrap();
    assert!(
        content.contains("port = 9090"),
        "新叶子没写进行内表:\n{content}"
    );
    assert!(
        content.contains("host = \"127.0.0.1\""),
        "值没更新:\n{content}"
    );
}

/// 预览**只读**:渲染 TOML 时会去读目标文件,但不能顺手把它改了.
#[test]
fn render_output_does_not_touch_the_target_file() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("untouched.toml");
    let original = "# 用户的东西\nhost = \"1.1.1.1\"\n";
    fs::write(&path, original).unwrap();

    let schema = parse_schema(
        r#"{"configs":[{"key":"host","label":"Host","type":"string","default":"0.0.0.0"}]}"#,
    );
    let state = AppState::from_schema(&schema);
    let _ = configen::io::render_output(Some(&path), &schema, &state, OutputFormat::Toml);

    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original,
        "看一眼预览就把用户的文件改了"
    );
}

// ============================================================================
// post_save 日志的 manifest 配置:上限截断 / 开关 / 保留策略
// ============================================================================
//
// 走 `with_log_file_sink` 显式传 sink,而不是 `configure_post_save` ——
// 那个是进程级 `OnceLock`,只能初始化一次,同文件里并发跑的测试抢它必然互相干扰
// (见 `src/log.rs` 末尾那条注释).不碰全局状态的测试留在本文件即可.

fn err_with(stderr: String, stdout: String) -> configen::io::PostSaveError {
    configen::io::PostSaveError {
        origin: "post_save".to_string(),
        command: "true".into(),
        exit_code: Some(1),
        stderr,
        stdout,
        at: std::time::SystemTime::now(),
        log_path: None,
    }
}

fn sink_at(dir: &std::path::Path, max_bytes: u64) -> configen::log::PostSaveSink {
    configen::log::PostSaveSink {
        dir: dir.to_path_buf(),
        max_bytes,
        ..Default::default()
    }
}

/// 正文超过上限时必须**真的**被切短,且末尾仍是 `--- end ---` ——
/// 调用方按这一行 grep 定位日志,少了它日志就找不到了.
#[test]
fn oversized_post_save_body_is_truncated_and_keeps_end_marker() {
    use configen::io::with_log_file_sink;
    let dir = tempdir().unwrap();
    let err = err_with("e".repeat(20_000), "o".repeat(20_000));
    let out = with_log_file_sink(&sink_at(dir.path(), 4_096), err);
    let path = out.log_path.expect("应写出日志");
    let body = fs::read_to_string(&path).unwrap();

    assert!(
        body.len() <= 4_096,
        "单份日志不能超过上限,实际 {}",
        body.len()
    );
    assert!(body.contains("truncated"), "截断处要有标记:\n{body}");
    assert!(
        body.trim_end().ends_with("--- end ---"),
        "末尾必须保留 end 标记:\n{}",
        &body[body.len().saturating_sub(200)..]
    );
}

/// 截断必须落在 UTF-8 **字符边界**上:正文是命令输出,中文很常见,
/// 切出半个汉字会让整个文件不再是合法 UTF-8.
#[test]
fn truncation_never_splits_a_multibyte_char() {
    use configen::io::with_log_file_sink;
    let dir = tempdir().unwrap();
    // 全中文 + 每字节都可能被切到的长度,逼出边界问题
    let err = err_with("中".repeat(3_000), "文".repeat(3_000));
    for max in [100u64, 101, 103, 1_000, 4_001] {
        let out = with_log_file_sink(&sink_at(dir.path(), max), err.clone());
        let path = out.log_path.expect("应写出日志");
        let raw = fs::read(&path).unwrap();
        let body = String::from_utf8(raw)
            .unwrap_or_else(|e| panic!("max={max} 时切出了非法 UTF-8(切在汉字中间):{e}"));
        assert!(body.contains("--- end ---"), "max={max}:\n{body}");
    }
}

/// `enabled: false` → 一个文件都不写,`log_path` 保持 None.
#[test]
fn disabled_post_save_sink_writes_nothing() {
    use configen::io::with_log_file_sink;
    let dir = tempdir().unwrap();
    let sink = configen::log::PostSaveSink {
        enabled: false,
        dir: dir.path().to_path_buf(),
        ..Default::default()
    };
    let out = with_log_file_sink(&sink, err_with("boom".into(), String::new()));
    assert!(out.log_path.is_none(), "关掉之后不该有 log_path");
    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        0,
        "关掉之后连目录都不该建"
    );
}

/// `rotate_on_write: false` → 不自动清理,份数可以超过 keep.
/// 这条守住开关真的有效(否则它就是个死旋钮).
#[test]
fn rotation_disabled_keeps_every_file() {
    use configen::io::with_log_file_sink;
    let dir = tempdir().unwrap();
    let sink = configen::log::PostSaveSink {
        dir: dir.path().to_path_buf(),
        keep: 2,
        rotate_on_write: false,
        ..Default::default()
    };
    for i in 0..5 {
        // 命令各不相同,时间戳再错开一秒 —— 这份日志要的是 5 个互不相同的文件
        let mut e = err_with("x".into(), String::new());
        e.command = format!("cmd{i}");
        e.at = std::time::SystemTime::now() + std::time::Duration::from_secs(i);
        let out = with_log_file_sink(&sink, e);
        assert!(out.log_path.is_some());
    }
    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        5,
        "关掉清理就不该删任何一份"
    );
}

/// 开关打开时照旧按 keep 清理 —— 与上面那条成对,证明差别确实来自开关本身.
#[test]
fn rotation_enabled_still_prunes() {
    use configen::io::with_log_file_sink;
    let dir = tempdir().unwrap();
    let sink = configen::log::PostSaveSink {
        dir: dir.path().to_path_buf(),
        keep: 2,
        rotate_on_write: true,
        ..Default::default()
    };
    for i in 0..5 {
        let mut e = err_with("x".into(), String::new());
        e.command = format!("cmd{i}");
        e.at = std::time::SystemTime::now() + std::time::Duration::from_secs(i);
        with_log_file_sink(&sink, e);
    }
    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        2,
        "开着清理就该压回 keep 份"
    );
}

// ============================================================================
// post_save 日志:文件名可读性 + 成功记录
// ============================================================================

/// 文件名以**本地日期时间**开头,而不是 unix 秒.
///
/// 旧名字长这样:`1792037955___Library_SampleApp_Customize_forConfigen_s.log` ——
/// 1792037955 是哪天几点要靠心算,而路径里的 `/` 全折成 `_` 之后,40 字符预算被
/// 路径吃光,连"跑的是什么"都看不出来.现在:日期时间 + 程序名(basename)+ 参数 + 结果.
#[test]
fn post_save_log_name_is_readable() {
    use configen::io::with_log_file_sink;
    let dir = tempdir().unwrap();
    let at = std::time::SystemTime::now();
    let mut e = err_with("boom".into(), String::new());
    e.command = "/Library/SampleApp/Customize/forConfigen.sh --sync".into();
    e.at = at;
    let out = with_log_file_sink(&sink_at(dir.path(), 4_096), e);
    let name = out
        .log_path
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();

    assert_eq!(
        name,
        format!(
            "{}_forConfigen.sh_--sync_fail.log",
            configen::log::format_local_stamp(at)
        ),
        "文件名应为 <本地日期>_<时分秒>_<程序名+参数>_<结果>.log"
    );
}

/// 同一秒里的同名记录不能互相覆盖.
///
/// 时间戳精度是秒、同一批命令共用同一个 `at`,所以撞名是**正常情况**而不是意外:
/// 一次保存里同一个命令失败两次(或两个 session 同时保存)就会走到这里.
/// 旧名字 `<秒>_<命令>.log` 在这种时候后写的把先写的顶掉 —— 证据静默消失.
#[test]
fn same_second_records_do_not_overwrite_each_other() {
    use configen::io::with_log_file_sink;
    let dir = tempdir().unwrap();
    let at = std::time::SystemTime::now();
    let mut paths = Vec::new();
    for _ in 0..3 {
        let mut e = err_with("boom".into(), String::new());
        e.command = "upload.sh".into();
        e.at = at;
        paths.push(
            with_log_file_sink(&sink_at(dir.path(), 4_096), e)
                .log_path
                .unwrap(),
        );
    }
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), 3, "三份记录必须是三个文件:{paths:?}");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
}

/// 改名之后保留策略必须照样认领新名字.
///
/// 认不出就等于把 200 份上限废掉了 —— 目录只增不减(旧实现曾经攒到 4228 份).
/// 同时**不能**顺手把别人的文件当自己的删掉:名字得同时满足"日期形状"和"结果后缀".
#[test]
fn prune_recognizes_readable_names_and_only_its_own() {
    use configen::io::prune_post_save_logs;
    let dir = tempdir().unwrap();
    let base = std::time::SystemTime::now();
    // 新格式 5 份,mtime 递增
    for i in 0..5u64 {
        let name = format!("2026-10-1{}_{}_cmd_fail.log", i, 100_000 + i);
        let path = dir.path().join(name);
        fs::write(&path, "x").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(base - std::time::Duration::from_secs(100 - i))
            .unwrap();
    }
    // 长得像但不属于本模块的:日期形状对了,后缀不是结果 —— 再老也不能删.
    for name in [
        "2026-10-01_notes.log",
        "2026-10-01_100000_release-notes.log",
    ] {
        fs::write(dir.path().join(name), "keep me").unwrap();
    }

    assert_eq!(
        prune_post_save_logs(dir.path(), 2),
        3,
        "5 份留 2 份应删 3 份"
    );
    let left: Vec<String> = {
        let mut v: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        left,
        vec![
            "2026-10-01_100000_release-notes.log",
            "2026-10-01_notes.log",
            "2026-10-13_100003_cmd_fail.log",
            "2026-10-14_100004_cmd_fail.log",
        ],
        "留下的应是最新两份 + 两份别人的文件"
    );
}

/// 成功记录由 `manifest.log.post_save.log_on_success` 控制,默认**关**:
/// 失败留证据是既有契约,成功留记录是加量(每条成功的 post_save 都写一份,
/// 目录消耗与写盘次数都会上去).
#[test]
fn success_records_follow_the_log_on_success_switch() {
    use configen::io::{CommandOutput, log_success_record};
    let dir = tempdir().unwrap();
    let out = CommandOutput {
        status: std::process::Command::new("true").status().unwrap(),
        stdout: "上传完成:3 个文件\n".into(),
        stderr: String::new(),
    };

    let off = sink_at(dir.path(), 4_096);
    assert!(
        log_success_record(
            &off,
            "post_save",
            "upload.sh",
            &out,
            std::time::SystemTime::now()
        )
        .is_none(),
        "开关关着不该写"
    );
    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        0,
        "关着不该留下任何文件"
    );

    let on = configen::log::PostSaveSink {
        log_on_success: true,
        ..off
    };
    let at = std::time::SystemTime::now();
    let path =
        log_success_record(&on, "post_save", "upload.sh", &out, at).expect("打开后应写成功记录");
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(
        name,
        format!("{}_upload.sh_ok.log", configen::log::format_local_stamp(at)),
        "成功记录以 _ok 结尾,与失败记录区分"
    );
    let body = fs::read_to_string(&path).unwrap();
    assert!(body.contains("exit_code: 0"), "正文要有退出码:\n{body}");
    assert!(
        body.contains("上传完成:3 个文件"),
        "正文要含 stdout:\n{body}"
    );
    assert!(body.contains("post_save"), "正文要有来源标签:\n{body}");
    assert!(
        body.ends_with("--- end ---\n"),
        "末尾仍是 end 标记:\n{body}"
    );
    assert!(
        !body.contains("error log"),
        "成功记录不该自称 error log:\n{body}"
    );
}

/// 命令里的**中文**要留在文件名里.
///
/// 这个 app 的用户写的是中文(输出提示、上传脚本的参数),而旧白名单只认 ASCII,
/// 于是 `printf '连接超时,稍后重试\n' 1>&2; exit 3` 折成 `printf_1_2_exit_3` ——
/// 最能一眼认出"是哪条命令"的那段字正好被抹掉.标点(全角逗号、引号、`\`)仍然折成 `_`.
#[test]
fn post_save_log_name_keeps_non_ascii_command_words() {
    use configen::io::with_log_file_sink;
    let dir = tempdir().unwrap();
    let mut e = err_with("boom".into(), String::new());
    e.command = r"printf '连接超时,稍后重试\n' 1>&2; exit 3".into();
    let out = with_log_file_sink(&sink_at(dir.path(), 4_096), e);
    let name = out
        .log_path
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();

    assert!(
        name.contains("连接超时_稍后重试"),
        "中文必须原样留在文件名里:{name}"
    );
    assert!(name.ends_with("_fail.log"), "{name}");
}

/// 保存**不能**偷偷放宽 output 文件的权限.
///
/// 原子写盘走 `tmp + rename`,tmp 是新文件(权限由创建方式决定),rename 后目标就
/// 换上了 tmp 的权限 —— 用户把含 `secret` 字段的配置收紧成 0600,每保存一次被放宽
/// 一次,而内容与界面都没有任何变化提示.
#[cfg(unix)]
#[test]
fn saving_keeps_the_existing_output_file_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let path = dir.path().join("secret.json");
    fs::write(&path, r#"{"x":"old"}"#).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

    let schema =
        parse_schema(r#"{"configs":[{"key":"x","label":"X","type":"string","default":"new"}]}"#);
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).unwrap();

    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        mode, 0o600,
        "保存后权限被改成 {mode:o} —— 用户收紧过的权限被静默放宽了"
    );
}

/// manifest 写盘同理.
#[cfg(unix)]
#[test]
fn saving_keeps_the_existing_manifest_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let path = dir.path().join("manifest.json");
    fs::write(&path, "{}").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();

    configen::io::save_manifest(&configen::schema::Manifest::empty(), &path).unwrap();

    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o640, "manifest 权限被改成 {mode:o}");
}

/// **首次创建**的文件必须落在 0600:含 `secret` 的配置不该对同机其他用户可读.
///
/// 上面两条测的是"沿用旧权限",目标不存在时没有旧权限可抄 —— 临时文件的创建模式
/// 就是最终权限.删掉 `io::write_atomic_with_tmp` 里的 `opts.mode(0o600)`(它看起来
/// 像冗余,后面反正要 chmod),上面两条仍然全绿,新建文件却回到 umask 默认的 0644,
/// 而这个测试会变红.
#[cfg(unix)]
#[test]
fn new_output_file_is_created_as_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let path = dir.path().join("fresh.json");
    assert!(!path.exists(), "前提:目标是首次创建");

    let schema =
        parse_schema(r#"{"configs":[{"key":"x","label":"X","type":"string","default":"new"}]}"#);
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).unwrap();

    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        mode, 0o600,
        "新建文件权限是 {mode:o},应只有属主可读写(0600)"
    );
}

/// manifest 是符号链接时,写盘要落到它指向的真实文件,不能把链接换成普通文件.
///
/// dotfiles 用户常把 `~/configen/manifest.json` 链到仓库里;`tmp + rename`
/// 替换的是**链接本身** —— 仓库那份永远不更新,`git status` 也看不到,界面却报成功.
/// output 那条路没这个问题(session 构造时已 canonicalize),manifest 只 expand_tilde.
#[cfg(unix)]
#[test]
fn saving_a_symlinked_manifest_writes_through_the_link() {
    let dir = tempdir().unwrap();
    let real = dir.path().join("real-manifest.json");
    fs::write(&real, "{}").unwrap();
    let link = dir.path().join("manifest.json");
    std::os::unix::fs::symlink(&real, &link).unwrap();

    configen::io::save_manifest(&configen::schema::Manifest::empty(), &link).unwrap();

    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "符号链接必须保留,不能被 rename 换成普通文件"
    );
    let body = fs::read_to_string(&real).unwrap();
    assert_ne!(body, "{}", "更新应写进链接指向的真实文件");
}
