//! `keys` / `dump` 的纯函数层测试(输出正文 + 退出码).

use configen::cli::query::{
    CheckProblem, check_body, check_body_at, check_body_at_strict, dump_body, dump_defaults_body,
    keys_body, run_dump, run_keys,
};
use configen::schema::{ConfigSchema, parse_schema_with_warnings};

fn schema(raw: &str) -> ConfigSchema {
    parse_schema_with_warnings(raw, None).0
}

/// 带路径的版本:格式按扩展名判断,TOML schema 必须走这条.
fn schema_at(raw: &str, name: &str) -> ConfigSchema {
    parse_schema_with_warnings(raw, Some(std::path::Path::new(name))).0
}

#[test]
fn keys_and_dump_work_with_a_toml_schema() {
    let s = schema_at(
        r#"
[[configs]]
key = "name"
label = "N"
type = "string"
default = "abc"
"#,
        "s.toml",
    );
    assert_eq!(keys_body(&s, false), "name\tstring\t\"abc\"\n");
    assert!(
        dump_body(&s, None).unwrap().contains("\"name\": \"abc\""),
        "无 output 段时 dump 用 JSON"
    );
}

#[test]
fn keys_lists_key_type_and_default() {
    let s = schema(
        r#"{"configs":[
            {"key":"name","label":"N","type":"string","default":"abc"},
            {"key":"age","label":"A","type":"integer","default":1}
        ]}"#,
    );
    assert_eq!(
        keys_body(&s, false),
        "name\tstring\t\"abc\"\nage\tinteger\t1\n"
    );
}

#[test]
fn keys_json_is_an_array_of_objects() {
    let s = schema(
        r#"{"configs":[
            {"key":"name","label":"N","type":"string","default":"abc"},
            {"key":"age","label":"A","type":"integer","default":1}
        ]}"#,
    );
    let text = keys_body(&s, true);
    let rows: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        rows,
        serde_json::json!([
            {"key":"name","label":"N","type":"string","default":"abc","options":null,"option_values":null,"description":null,"group":null,"group_label":null,
             "min":null,"max":null,"step":null,"pattern":null,"placeholder":null,"secret":false,"hidden":false,"disabled":false,"multiline_rows":null,"text_width":null},
            {"key":"age","label":"A","type":"integer","default":1,"options":null,"option_values":null,"description":null,"group":null,"group_label":null,
             "min":null,"max":null,"step":null,"pattern":null,"placeholder":null,"secret":false,"hidden":false,"disabled":false,"multiline_rows":null,"text_width":null}
        ])
    );
}

/// 枚举的候选值要能拿到 —— 脚本据此才知道哪些值合法.
#[test]
fn keys_json_exposes_enum_options() {
    let s = schema(
        r#"{"configs":[{"key":"level","label":"L","type":"string_enum","default":"info",
            "options":["info","warn"]}]}"#,
    );
    let rows: serde_json::Value = serde_json::from_str(&keys_body(&s, true)).unwrap();
    assert_eq!(rows[0]["options"], serde_json::json!(["info", "warn"]));
}

#[test]
fn dump_uses_defaults_without_output() {
    let s = schema(r#"{"configs":[{"key":"flag","label":"F","type":"boolean","default":false}]}"#);
    assert_eq!(dump_body(&s, None).unwrap(), "{\n  \"flag\": false\n}\n");
}

/// output 文件坏了不报错,回退 schema 默认 —— 与 GUI 启动同一条路径
/// (`startup_state` 也是 info 一句就用默认值).dump 是只读视图,不该比 GUI 更严.
#[test]
fn dump_falls_back_to_defaults_when_output_is_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.json");
    std::fs::write(&out, "{ 这不是 JSON").unwrap();
    let raw = format!(
        r#"{{"configs":[{{"key":"name","label":"N","type":"string","default":"abc"}}],
            "output":{{"path":{}}}}}"#,
        serde_json::to_string(out.to_str().unwrap()).unwrap()
    );
    assert!(
        dump_body(&schema(&raw), None)
            .unwrap()
            .contains("\"name\": \"abc\""),
        "读不出来时用默认值"
    );
}

#[test]
fn dump_reads_existing_output_values() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.json");
    std::fs::write(&out, r#"{"name":"override"}"#).unwrap();
    let raw = format!(
        r#"{{"configs":[
            {{"key":"name","label":"N","type":"string","default":"abc"}},
            {{"key":"age","label":"A","type":"integer","default":1}}
        ],"output":{{"path":{}}}}}"#,
        serde_json::to_string(out.to_str().unwrap()).unwrap()
    );
    let body = dump_body(&schema(&raw), None).unwrap();
    assert!(body.contains("\"name\": \"override\""), "{body}");
    assert!(body.contains("\"age\": 1"), "{body}");
}

/// dump 要的是**生效值**,不是带注释的原文 —— 原文里用户手写的注释与顺序不跟过来.
/// 顺带锁住另一件事:点号路径的字段在 TOML 里展开成嵌套表,而不是键名带点的平铺.
#[test]
fn dump_renders_dotted_keys_as_nested_tables_without_comments() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.toml");
    std::fs::write(&out, "# 用户手写的注释\nname = \"old\"\n").unwrap();
    let raw = format!(
        r#"{{"configs":[
            {{"key":"name","label":"N","type":"string","default":"abc"}},
            {{"key":"server.port","label":"P","type":"integer","default":8080}}
        ],"output":{{"path":{},"format":"toml"}}}}"#,
        serde_json::to_string(out.to_str().unwrap()).unwrap()
    );
    let body = dump_body(&schema(&raw), None).unwrap();
    assert!(body.contains("name = \"old\""), "沿用文件里的值:\n{body}");
    assert!(body.contains("[server]\nport = 8080"), "嵌套表:\n{body}");
    assert!(!body.contains("手写的注释"), "dump 不带注释:\n{body}");
}

#[test]
fn dump_format_flag_beats_schema_output_format() {
    use configen::schema::OutputFormat;
    let s = schema(
        r#"{"configs":[{"key":"flag","label":"F","type":"boolean","default":false}],
            "output":{"path":"out.toml","format":"toml"}}"#,
    );
    // 不传 --format:跟随 schema 的 output.format.
    assert!(dump_body(&s, None).unwrap().contains("flag = false"));
    // 传 --format json:stdout 走 JSON,不受 output.format 影响.
    assert_eq!(
        dump_body(&s, Some(OutputFormat::Json)).unwrap(),
        "{\n  \"flag\": false\n}\n"
    );
}

/// 分组里的字段也要出现 —— `all_items()` 的红线是「顶层 + groups[].items 两层都覆盖」,
/// keys 一旦改成只遍历 `schema.configs`,分组字段会静默消失.
#[test]
fn keys_includes_group_items() {
    let s = schema(
        r#"{"configs":[{"key":"y","label":"Y","type":"boolean","default":false}],
            "groups":[{"key":"g","label":"G","items":[
                {"key":"x","label":"X","type":"boolean","default":true}
            ]}]}"#,
    );
    assert_eq!(
        keys_body(&s, false),
        "y\tboolean\tfalse\nx\tboolean\ttrue\n"
    );

    // JSON 里要能看出 x 属于哪个分组;顶层字段落到 null.
    let rows: serde_json::Value = serde_json::from_str(&keys_body(&s, true)).unwrap();
    assert_eq!(rows[0]["group"], serde_json::Value::Null, "{rows}");
    assert_eq!(rows[1]["group"], "g", "{rows}");
    // 光有分组 key 不够:脚本渲染分节标题要的是显示名.
    assert_eq!(rows[1]["group_label"], "G", "{rows}");
    assert_eq!(rows[0]["group_label"], serde_json::Value::Null, "{rows}");
}

/// 同一个 key 既在顶层写了 `group`,又在 `groups[].items` 里声明 —— `all_items()`
/// 只吐一次,`keys` 也必须只吐一行(输出重复会被脚本当两个字段).
#[test]
fn keys_dedupes_items_declared_in_both_places() {
    let s = schema(
        r#"{"configs":[
            {"key":"x","label":"X","type":"boolean","default":true,"group":"g"},
            {"key":"y","label":"Y","type":"boolean","default":false}
        ],"groups":[{"key":"g","label":"G","items":[
            {"key":"x","label":"X","type":"boolean","default":true}
        ]}]}"#,
    );
    assert_eq!(
        keys_body(&s, false),
        "y\tboolean\tfalse\nx\tboolean\ttrue\n"
    );
    let rows: serde_json::Value = serde_json::from_str(&keys_body(&s, true)).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 2, "不能重复:{rows}");
    assert_eq!(rows[1]["group"], "g");
}

/// `string_enum` + `option_values` 的默认值要显示**映射后的值**,不是 label.
#[test]
fn keys_uses_mapped_default_for_string_enum() {
    let s = schema(
        r#"{"configs":[{"key":"level","label":"L","type":"string_enum","default":"info",
            "options":["info","warn"],"option_values":{"info":1,"warn":2}}]}"#,
    );
    assert_eq!(keys_body(&s, false), "level\tstring_enum\t1\n");
}

/// 有 `option_values` 时 `default` 是映射后的值,只给 `options`(label)不够:
/// 脚本照 `options` 写配置,写进去的是读盘不认的 label.
#[test]
fn keys_json_exposes_option_value_mapping() {
    let s = schema(
        r#"{"configs":[{"key":"level","label":"L","type":"string_enum","default":"info",
            "options":["info","warn"],"option_values":{"info":1,"warn":2}}]}"#,
    );
    let rows: serde_json::Value = serde_json::from_str(&keys_body(&s, true)).unwrap();
    assert_eq!(
        rows[0]["option_values"],
        serde_json::json!({"info": 1, "warn": 2})
    );
}

/// `dump` 的 TOML 分支也要能走通(此前只测了 JSON).
#[test]
fn dump_renders_toml_when_output_format_is_toml() {
    use configen::schema::OutputFormat;
    let s = schema(
        r#"{"configs":[{"key":"flag","label":"F","type":"boolean","default":true}],
            "output":{"path":"out.toml","format":"toml"}}"#,
    );
    assert_eq!(
        dump_body(&s, Some(OutputFormat::Toml)).unwrap(),
        "flag = true\n"
    );
}

#[test]
fn run_rejects_manifest_and_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("m.json");
    std::fs::write(&manifest, r#"{"version":1,"schemas":[]}"#).unwrap();
    assert_eq!(run_keys(&manifest, false), 2);
    assert_eq!(run_dump(&dir.path().join("nope.json"), None, false), 2);

    // manifest 也要按**内容**认,不能只看扩展名.
    let toml_manifest = dir.path().join("m.toml");
    std::fs::write(&toml_manifest, "version = 1\nschemas = []\n").unwrap();
    assert_eq!(run_keys(&toml_manifest, false), 2);
    assert_eq!(run_dump(&toml_manifest, None, false), 2);
}

/// 仓库里每个示例 schema 都必须能被 keys / dump 消费.
///
/// 示例是用户最先抄的东西,也是 actions / groups / TOML 这些真实结构的集合;
/// 新命令在它们身上跑不通,文档写得再好也没用.示例增删时这条会跟着覆盖.
#[test]
fn every_example_schema_works_with_keys_and_dump() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir)
        .expect("examples/ 必须存在")
        .flatten()
    {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("schema.") {
            continue;
        }
        assert_eq!(run_keys(&path, false), 0, "keys 失败:{}", path.display());
        assert_eq!(
            run_dump(&path, None, false),
            0,
            "dump 失败:{}",
            path.display()
        );
        checked += 1;
    }
    assert!(
        checked >= 6,
        "只检查到 {checked} 个示例,examples/ 是不是没同步过来?"
    );
}

/// 造一份「schema 的 output 指向 dir/out.文件」的组合,返回 schema.
fn schema_pointing_at(
    dir: &std::path::Path,
    config_name: &str,
    items: &str,
    format: &str,
) -> ConfigSchema {
    let out = dir.join(config_name);
    let raw = format!(
        r#"{{"configs":[{items}],"output":{{"path":{},"format":"{format}"}}}}"#,
        serde_json::to_string(out.to_str().unwrap()).unwrap()
    );
    schema(&raw)
}

#[test]
fn check_reports_nothing_on_a_clean_config() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("out.json"), r#"{"name":"x","age":3}"#).unwrap();
    let s = schema_pointing_at(
        dir.path(),
        "out.json",
        r#"{"key":"name","label":"N","type":"string","default":"abc"},
           {"key":"age","label":"A","type":"integer","default":1}"#,
        "json",
    );
    assert!(check_body(&s).unwrap().is_empty());
}

/// 键名写错是这里最值钱的一条:GUI 读盘时静默丢掉,用户以为改了生效了.
#[test]
fn check_reports_unknown_keys_and_wrong_types() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("out.json"), r#"{"name":123,"prot":8080}"#).unwrap();
    let s = schema_pointing_at(
        dir.path(),
        "out.json",
        r#"{"key":"name","label":"N","type":"string","default":"abc"},
           {"key":"port","label":"P","type":"integer","default":1}"#,
        "json",
    );
    let problems = check_body(&s).unwrap();
    assert!(
        problems.contains(&CheckProblem::WrongType {
            key: "name".to_string(),
            expected: "string"
        }),
        "类型对不上要报:{problems:?}"
    );
    assert!(
        problems.contains(&CheckProblem::UnknownKey("prot".to_string())),
        "未知键要报:{problems:?}"
    );
}

/// 枚举值不在候选里:要说「取值不被接受」,不能说「类型对不上」—— 后者会把用户
/// 引去查字段类型,而他要改的是取值.类型真写错的仍走 WrongType.
#[test]
fn check_separates_out_of_list_values_from_wrong_types() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("out.json"),
        r#"{"level":"verbose","color":"not-a-color","age":"x"}"#,
    )
    .unwrap();
    let s = schema_pointing_at(
        dir.path(),
        "out.json",
        r##"{"key":"level","label":"L","type":"string_enum","default":"info",
            "options":["info","debug"]},
           {"key":"color","label":"C","type":"color","default":"#FFFFFF"},
           {"key":"age","label":"A","type":"integer","default":1}"##,
        "json",
    );
    let problems = check_body(&s).unwrap();
    for (key, expected) in [("level", "string_enum"), ("color", "color")] {
        assert!(
            problems.contains(&CheckProblem::ValueRejected {
                key: key.to_string(),
                expected
            }),
            "{key} 应报取值不被接受:{problems:?}"
        );
    }
    assert!(
        problems.contains(&CheckProblem::WrongType {
            key: "age".to_string(),
            expected: "integer"
        }),
        "字符串写进 integer 仍是类型问题:{problems:?}"
    );
}

/// 点号路径:嵌套表里的已知键不能当成未知键,未知的才报.
#[test]
fn check_walks_dotted_paths() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("out.toml"),
        "[server]\nport = 8080\nprot = 1\n",
    )
    .unwrap();
    let s = schema_pointing_at(
        dir.path(),
        "out.toml",
        r#"{"key":"server.port","label":"P","type":"integer","default":1}"#,
        "toml",
    );
    let problems = check_body(&s).unwrap();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(
        problems[0],
        CheckProblem::UnknownKey("server.prot".to_string())
    );
}

/// `key_value` 的值本身是一张用户自定义的表:整体命中字段,里面的键名不该报.
#[test]
fn check_does_not_report_children_of_key_value() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("out.json"), r#"{"env":{"A":"1","B":"2"}}"#).unwrap();
    let s = schema_pointing_at(
        dir.path(),
        "out.json",
        r#"{"key":"env","label":"E","type":"key_value","default":{}}"#,
        "json",
    );
    assert!(check_body(&s).unwrap().is_empty());
}

#[test]
fn check_needs_an_output_section() {
    let s = schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    assert!(check_body(&s).is_err(), "没有 output 段就没得检查");
}

/// **往返不变量**:`dump` 渲染出来的内容写回文件后,`check` 必须一条问题都不报.
///
/// 这是渲染侧(`render_output`)与读盘侧(`read_output`)唯一的直接对称性断言:
/// 点号路径、`key_value`、`string_enum` 的 `option_values` 映射,只要有一侧走偏,
/// 这里就会红.示例是真实结构最全的集合,拿它们跑比自己拼一堆 case 更有说服力.
#[test]
fn dump_output_always_passes_check() {
    use configen::schema::OutputConfig;

    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let tmp = tempfile::tempdir().unwrap();
    let mut checked = 0;
    for entry in std::fs::read_dir(&examples)
        .expect("examples/ 必须存在")
        .flatten()
    {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("schema.") {
            continue;
        }
        let raw = std::fs::read_to_string(&path).unwrap();
        let (schema, _) = parse_schema_with_warnings(&raw, Some(&path));
        let body = dump_body(&schema, None).unwrap();
        // 渲染格式跟着 schema 走;文件名后缀要与格式一致,读盘才按对的路径解析.
        let ext = match schema.output_format() {
            configen::schema::OutputFormat::Toml => "toml",
            configen::schema::OutputFormat::Json => "json",
        };
        let out = tmp.path().join(format!("{name}.roundtrip.{ext}"));
        std::fs::write(&out, body).unwrap();

        let mut written = schema.clone();
        let base = written.output.clone().unwrap_or(OutputConfig {
            path: out.clone(),
            create_parents: true,
            save_mode: Default::default(),
            auto_save_interval_ms: None,
            reload_policy: Default::default(),
            format: schema.output_format(),
            history: false,
            history_limit: 20,
        });
        written.output = Some(OutputConfig { path: out, ..base });

        let problems = check_body(&written).unwrap();
        assert!(
            problems.is_empty(),
            "{name} 的 dump 输出自己通不过 check:{problems:?}"
        );
        checked += 1;
    }
    assert!(checked >= 6, "只检查到 {checked} 个示例");
}

/// 陌生 schema 光靠 key 名和类型看不懂,`description` 是字段自带的说明.
#[test]
fn keys_json_exposes_description() {
    let s = schema(
        r#"{"configs":[{"key":"port","label":"P","type":"integer","default":1,
            "description":"监听端口"}]}"#,
    );
    let rows: serde_json::Value = serde_json::from_str(&keys_body(&s, true)).unwrap();
    assert_eq!(rows[0]["description"], "监听端口");
}

/// `--file`:查 schema 的 output 之外的那份配置,格式按扩展名判(不动 schema 本身).
#[test]
fn check_can_target_an_explicit_file() {
    use configen::schema::OutputFormat;

    let dir = tempfile::tempdir().unwrap();
    let other = dir.path().join("deployed.toml");
    std::fs::write(&other, "name = \"x\"\nprot = 1\n").unwrap();
    let s = schema(
        r#"{"configs":[
            {"key":"name","label":"N","type":"string","default":"abc"},
            {"key":"port","label":"P","type":"integer","default":1}
        ]}"#,
    );
    // schema 没有 output 段也能查:目标由调用方给.
    let problems = check_body_at(&s, &other, OutputFormat::Toml).unwrap();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0], CheckProblem::UnknownKey("prot".to_string()));
}

/// `--defaults`:忽略 output 文件里的值,只给 schema 默认值模板.
#[test]
fn dump_defaults_ignores_the_output_file() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.json");
    std::fs::write(&out, r#"{"name":"override"}"#).unwrap();
    let raw = format!(
        r#"{{"configs":[{{"key":"name","label":"N","type":"string","default":"abc"}}],
            "output":{{"path":{}}}}}"#,
        serde_json::to_string(out.to_str().unwrap()).unwrap()
    );
    let s = schema(&raw);
    assert!(dump_body(&s, None).unwrap().contains("\"override\""));
    assert!(dump_defaults_body(&s, None).unwrap().contains("\"abc\""));
}

/// 字面点号键:JSON 里写 `"ui.volume": 80` 看起来和 schema key 一模一样,但读盘走的是
/// 嵌套 `ui → volume`,这一行永远不会生效 —— check 不能靠拼出来的字符串放行.
#[test]
fn check_reports_literal_dotted_key_as_unknown() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("out.json"), r#"{"ui.volume":80}"#).unwrap();
    let s = schema_pointing_at(
        dir.path(),
        "out.json",
        r#"{"key":"ui.volume","label":"V","type":"integer","default":70}"#,
        "json",
    );
    assert_eq!(
        check_body(&s).unwrap(),
        vec![CheckProblem::UnknownKey("ui.volume".to_string())]
    );

    // 中间层同理:`a.b` 这个字面键下面挂 `c`,也取不到 schema 的 `a → b → c`.
    std::fs::write(dir.path().join("out.json"), r#"{"a.b":{"c":9}}"#).unwrap();
    let s = schema_pointing_at(
        dir.path(),
        "out.json",
        r#"{"key":"a.b.c","label":"C","type":"integer","default":1}"#,
        "json",
    );
    assert_eq!(
        check_body(&s).unwrap(),
        vec![CheckProblem::UnknownKey("a.b".to_string())]
    );
}

/// TOML 里的 datetime / nan 转不成 JSON,但那是**这一行**不生效,不是整份检查失败:
/// 旁边的拼写错误照样要报出来.
#[test]
fn check_toml_datetime_does_not_abort_the_whole_check() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("out.toml"),
        "created = 2024-01-01\nprot = 1\n",
    )
    .unwrap();
    let s = schema_pointing_at(
        dir.path(),
        "out.toml",
        r#"{"key":"created","label":"C","type":"string","default":""},
           {"key":"port","label":"P","type":"integer","default":1}"#,
        "toml",
    );
    let problems = check_body(&s).unwrap();
    assert!(
        problems.contains(&CheckProblem::WrongType {
            key: "created".to_string(),
            expected: "string"
        }),
        "datetime 写进 string 字段要报不生效:{problems:?}"
    );
    assert!(
        problems.contains(&CheckProblem::UnknownKey("prot".to_string())),
        "整份检查不能因为 datetime 就退出:{problems:?}"
    );
}

/// 扩展名大小写:lint 与 parse 必须按同一个格式判定,否则一个放行、一个回退内置
/// 默认 schema,命令会拿示例字段冒充用户的 schema.
#[test]
fn run_uses_the_same_format_for_lint_and_parse() {
    let dir = tempfile::tempdir().unwrap();

    // 内容是 JSON、扩展名是 `.Toml`:两端都按 TOML 看 → 报错,不能静默输出默认 schema.
    let json_in_toml = dir.path().join("s.Toml");
    std::fs::write(
        &json_in_toml,
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    )
    .unwrap();
    assert_eq!(run_keys(&json_in_toml, false), 2);

    // 反过来:合法 TOML + 大写扩展名要能正常读.
    let toml_upper = dir.path().join("t.TOML");
    std::fs::write(
        &toml_upper,
        "[[configs]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"boolean\"\ndefault = true\n",
    )
    .unwrap();
    assert_eq!(run_keys(&toml_upper, false), 0);
}

/// 同一个 key 在 `group.items` 与顶层 `configs` 各声明一次时,`keys --json` 的
/// label 与 group 必须来自**同一份声明** —— 也就是 `all_items()` 选中的那份.
#[test]
fn keys_json_group_matches_the_item_that_wins_dedup() {
    let s = schema(
        r#"{"configs":[
            {"key":"x","label":"顶层","type":"boolean","default":true,"group":"g2"},
            {"key":"y","label":"顶层 Y","type":"boolean","default":true}
        ],"groups":[
            {"key":"g1","label":"G1","items":[
                {"key":"x","label":"组内","type":"boolean","default":true}
            ]},
            {"key":"g2","label":"G2","items":[
                {"key":"y","label":"组内 Y","type":"boolean","default":true}
            ]}
        ]}"#,
    );
    let rows: serde_json::Value = serde_json::from_str(&keys_body(&s, true)).unwrap();
    let row = |key: &str| {
        rows.as_array()
            .unwrap()
            .iter()
            .find(|r| r["key"] == key)
            .unwrap_or_else(|| panic!("缺 {key}:{rows}"))
            .clone()
    };

    // x / y 都是「顶层 configs 与 group.items 同名」:三处(state / 渲染 / keys)
    // 统一按 **group 版本赢** —— 此前 y 走的是顶层那份(state 与界面各取一份).
    assert_eq!(row("x")["label"], "组内");
    assert_eq!(row("x")["group"], "g1");
    assert_eq!(row("y")["label"], "组内 Y");
    assert_eq!(row("y")["group"], "g2");
}

#[test]
fn keys_json_exposes_constraints_and_redacts_secret_default() {
    let s = schema(
        r#"{"configs":[
            {"key":"port","label":"P","type":"integer","default":8080,
             "min":1,"max":65535,"step":1,"pattern":"^[0-9]+$","placeholder":"8080"},
            {"key":"token","label":"T","type":"string","default":"hunter2","secret":true}
        ]}"#,
    );
    let rows: serde_json::Value = serde_json::from_str(&keys_body(&s, true)).unwrap();
    let port = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == "port")
        .unwrap();
    assert_eq!(port["min"], 1.0);
    assert_eq!(port["max"], 65535.0);
    assert_eq!(port["pattern"], "^[0-9]+$");
    assert_eq!(port["placeholder"], "8080");
    let token = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == "token")
        .unwrap();
    assert_eq!(token["secret"], true);
    assert!(token["default"].is_null(), "secret 默认值不应回显");
    let tsv = keys_body(&s, false);
    assert!(
        tsv.contains("token\tstring\tnull"),
        "TSV 也不应回显 secret 默认值: {tsv}"
    );
}

#[test]
fn strict_check_reports_range_and_pattern_warnings() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("out.json"), r#"{"n":99,"st":7,"s":"abc"}"#).unwrap();
    let s = schema_pointing_at(
        dir.path(),
        "out.json",
        r#"{"key":"n","label":"N","type":"number","default":1,"min":0,"max":10},
           {"key":"st","label":"ST","type":"integer","default":0,"step":5},
           {"key":"s","label":"S","type":"string","default":"x","pattern":"^[0-9]+$"}"#,
        "json",
    );
    // 默认契约:只报不会生效的键/值,不报范围/pattern.
    assert!(check_body(&s).unwrap().is_empty());
    let problems = check_body_at_strict(
        &s,
        &dir.path().join("out.json"),
        configen::schema::OutputFormat::Json,
        true,
    )
    .unwrap();
    assert!(
        problems
            .iter()
            .any(|p| matches!(p, CheckProblem::OutOfRange { key, .. } if key == "n"))
    );
    assert!(
        problems
            .iter()
            .any(|p| matches!(p, CheckProblem::PatternMismatch { key, .. } if key == "s"))
    );
    assert!(
        problems
            .iter()
            .any(|p| matches!(p, CheckProblem::StepMismatch { key, .. } if key == "st"))
    );
}
