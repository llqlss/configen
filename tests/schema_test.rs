use configen::i18n::Lang;
use configen::schema::*;

#[test]
fn default_schema_is_valid() {
    // 与 schema.example.json + 设计文档 §5.2 同步:5 种类型全覆盖 + window + output + title
    // 增补了点号路径条目演示嵌套 JSON(server.* / network.tls.*)及 v0.0.11
    // 新样式字段(prefix/suffix color/size、description color/size、
    // divider_style/color/width、actions_align、accented preset).
    let s = default_schema();
    assert_eq!(s.configs.len(), 25);
    for item in &s.configs {
        assert!(validate_item(item).is_ok(), "项 {:?} 校验失败", item.key);
    }
    // 顶层字段也有回退
    assert!(s.title.is_some(), "默认 schema 应该有 title");
    assert!(s.window.is_some(), "默认 schema 应该有 window");
    assert!(s.output.is_some(), "默认 schema 应该有 output path");
}

#[test]
fn parse_minimal_schema() {
    let raw = r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":false}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
    assert_eq!(s.configs[0].key, "a");
    assert_eq!(
        s.window, None,
        "没写 window 段 → 保持 None(窗口几何交给上次会话);`validate_window(None)` \
         才是缺省尺寸的来源"
    );
}

#[test]
fn parse_window_custom() {
    let raw = r#"{"window":{"width":800,"height":600},"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.window.unwrap().width, 800.0);
}

#[test]
fn reject_string_enum_without_options() {
    let raw = r#"{"configs":[
        {"key":"x","label":"X","type":"string_enum","default":"a"}
    ]}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty());
}

#[test]
fn reject_string_enum_default_not_in_options() {
    let raw = r#"{"configs":[
        {"key":"x","label":"X","type":"string_enum","default":"z","options":["a","b"]}
    ]}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty());
}

// ============================================================================
// string_enum + option_values(可选 label→value 映射)
// ============================================================================

#[test]
fn accept_string_enum_with_option_values() {
    // keys == options 时通过校验
    let raw = r#"{"configs":[
        {"key":"c","label":"C","type":"string_enum","default":"灰色",
         "options":["灰色","蓝色","绿色"],
         "option_values":{"灰色":1,"蓝色":4,"绿色":3}}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1, "应通过校验并保留 1 项");
    let item = &s.configs[0];
    let map = item.option_values.as_ref().expect("option_values 应保留");
    assert_eq!(map.get("灰色"), Some(&serde_json::json!(1)));
    assert_eq!(map.get("蓝色"), Some(&serde_json::json!(4)));
    assert_eq!(map.get("绿色"), Some(&serde_json::json!(3)));
}

#[test]
fn reject_option_values_with_extra_keys() {
    // keys 多于 options → 整个 configs 被丢弃
    let raw = r#"{"configs":[
        {"key":"c","label":"C","type":"string_enum","default":"a",
         "options":["a","b"],
         "option_values":{"a":1,"b":2,"c":3}}
    ]}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty(), "option_values 多余 key 应被拒绝");
}

#[test]
fn reject_option_values_with_missing_keys() {
    // keys 少于 options → 整个 configs 被丢弃
    let raw = r#"{"configs":[
        {"key":"c","label":"C","type":"string_enum","default":"a",
         "options":["a","b","c"],
         "option_values":{"a":1,"b":2}}
    ]}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty(), "option_values 缺失 key 应被拒绝");
}

#[test]
fn accept_option_values_with_mixed_value_types() {
    // value 可以是 number / string / bool / null 任意 JSON scalar
    let raw = r#"{"configs":[
        {"key":"c","label":"C","type":"string_enum","default":"a",
         "options":["a","b","c","d"],
         "option_values":{"a":1,"b":"hello","c":true,"d":null}}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
    let map = s.configs[0].option_values.as_ref().unwrap();
    assert_eq!(map.get("a"), Some(&serde_json::json!(1)));
    assert_eq!(map.get("b"), Some(&serde_json::json!("hello")));
    assert_eq!(map.get("c"), Some(&serde_json::json!(true)));
    assert_eq!(map.get("d"), Some(&serde_json::json!(null)));
}

#[test]
fn option_values_default_still_validates_as_label() {
    // default 仍然是 label 字符串,不能等于 mapped value (e.g. 数字 1)
    let raw = r#"{"configs":[
        {"key":"c","label":"C","type":"string_enum","default":1,
         "options":["a","b"],
         "option_values":{"a":1,"b":2}}
    ]}"#;
    let s = parse_schema(raw);
    assert!(
        s.configs.is_empty(),
        "default=1(数字)应被 TypeMismatch 拒绝,即使 1 是 mapped value"
    );
}

#[test]
fn reject_unknown_type() {
    // 未知 type 让整个 JSON 反序列化失败 → parse_schema 回退到 default_schema().
    // 断言用 default_schema().configs.len() 跟默认 schema 长度解耦,
    // 默认改 N 项这里也不用动.
    let raw = r#"{"configs":[
        {"key":"x","label":"X","type":"foo","default":1}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), default_schema().configs.len());
}

#[test]
fn reject_number_with_string_default() {
    let item = ConfigItem {
        key: "n".into(),
        label: "N".into(),
        r#type: ConfigType::Number,
        default: serde_json::json!("not a number"),
        options: None,
        option_values: None,
        size: None,
        color: None,
        text_width: None,
        multiline_rows: None,
        actions: None,
        emphasis: None,
        accent: None,
        accent_width: None,
        accent_position: None,
        background: None,
        hover_background: None,
        hover_border_color: None,
        border_color: None,
        border_width: None,
        radius: None,
        padding: None,
        margin: None,
        align: None,
        width: None,
        preset: None,
        tooltip: None,
        disabled: false,
        hidden: false,
        group: None,
        description: None,
        prefix: None,
        suffix: None,
        divider: None,
        min: None,
        max: None,
        step: None,
        format: None,
        number_widget: None,
        show_when: None,
        placeholder: None,
        pattern: None,
        choices_style: None,
        alpha: None,
        path_kind: None,
        path_filter: None,
        secret: None,
        monospace: None,
        multiline_label: false,
        description_color: None,
        description_size: None,
        prefix_color: None,
        prefix_size: None,
        suffix_color: None,
        suffix_size: None,
        divider_style: None,
        divider_width: None,
        divider_color: None,
        actions_align: None,
        ..Default::default()
    };
    assert!(validate_item(&item).is_err());
}

#[test]
fn accept_number_finite() {
    let item = ConfigItem {
        key: "n".into(),
        label: "N".into(),
        r#type: ConfigType::Number,
        default: serde_json::json!(3.1),
        options: None,
        option_values: None,
        size: None,
        color: None,
        text_width: None,
        multiline_rows: None,
        actions: None,
        emphasis: None,
        accent: None,
        accent_width: None,
        accent_position: None,
        background: None,
        hover_background: None,
        hover_border_color: None,
        border_color: None,
        border_width: None,
        radius: None,
        padding: None,
        margin: None,
        align: None,
        width: None,
        preset: None,
        tooltip: None,
        disabled: false,
        hidden: false,
        group: None,
        description: None,
        prefix: None,
        suffix: None,
        divider: None,
        min: None,
        max: None,
        step: None,
        format: None,
        number_widget: None,
        show_when: None,
        placeholder: None,
        pattern: None,
        choices_style: None,
        alpha: None,
        path_kind: None,
        path_filter: None,
        secret: None,
        monospace: None,
        multiline_label: false,
        description_color: None,
        description_size: None,
        prefix_color: None,
        prefix_size: None,
        suffix_color: None,
        suffix_size: None,
        divider_style: None,
        divider_width: None,
        divider_color: None,
        actions_align: None,
        ..Default::default()
    };
    assert!(validate_item(&item).is_ok());
}

#[test]
fn reject_integer_with_fraction() {
    let raw = r#"{"configs":[
        {"key":"i","label":"I","type":"integer","default":1.5}
    ]}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty());
}

#[test]
fn accept_integer_whole() {
    let raw = r#"{"configs":[
        {"key":"i","label":"I","type":"integer","default":42}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
}

#[test]
fn accept_string_free_text() {
    let raw = r#"{"configs":[
        {"key":"s","label":"S","type":"string","default":"hello"}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
}

#[test]
fn reject_empty_key() {
    let raw = r#"{"configs":[
        {"key":"","label":"","type":"boolean","default":true}
    ]}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty());
}

#[test]
fn reject_duplicate_string_enum_options() {
    let raw = r#"{"configs":[
        {"key":"x","label":"X","type":"string_enum","default":"a","options":["a","a","b"]}
    ]}"#;
    let s = parse_schema(raw);
    assert!(s.configs.is_empty());
}

#[test]
fn invalid_window_falls_back() {
    let raw = r#"{"window":{"width":10,"height":10},"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.window, Some(DEFAULT_WINDOW));
}

#[test]
fn option_values_mapping_to_the_same_value_is_rejected() {
    use configen::schema::{ConfigItem, ConfigType, validate_item};
    use std::collections::BTreeMap;

    let mut map = BTreeMap::new();
    map.insert("甲".to_string(), serde_json::json!(1));
    map.insert("乙".to_string(), serde_json::json!(1));
    let item = ConfigItem::new("k", "K", ConfigType::StringEnum, serde_json::json!("甲"))
        .with_options(vec!["甲".into(), "乙".into()])
        .with_option_values(map);
    let err = validate_item(&item).expect_err("重复映射必须被拒绝");
    assert!(err.to_string().contains("歧义"), "{err}");
}

#[test]
fn schema_with_top_level_version_is_not_mistaken_for_manifest() {
    use configen::io::ConfigenFormat;
    use configen::schema::looks_like_manifest;

    // `version` 是 Manifest 的键,但用户手写 schema 时也可能顺手写一个.
    // 文件里有 schema 独有键(configs / output / window ...)就该按 schema 读.
    assert!(!looks_like_manifest(
        r#"{"version":1,"configs":[{"key":"k","label":"K","type":"string","default":"v"}]}"#,
        ConfigenFormat::Json,
    ));
    assert!(!looks_like_manifest(
        "version = 1\n[output]\npath = \"a.json\"\n",
        ConfigenFormat::Toml,
    ));
    // 真正的 manifest 仍然要认得出来.
    assert!(looks_like_manifest(
        r#"{"version":1,"schemas":[{"id":"a","name":"A","path":"./a.json"}]}"#,
        ConfigenFormat::Json,
    ));
}

#[test]
fn expand_tilde_resolves_home() {
    use std::path::Path;
    let home = dirs::home_dir().expect("home dir should exist on this machine");
    let expanded = configen::schema::expand_tilde(Path::new("~/Desktop/foo.json"));
    assert_eq!(expanded, home.join("Desktop/foo.json"));
}

#[test]
fn expand_tilde_alone_resolves_home() {
    use std::path::Path;
    if let Some(home) = dirs::home_dir() {
        let expanded = configen::schema::expand_tilde(Path::new("~"));
        assert_eq!(expanded, home);
    }
}

#[test]
fn expand_tilde_passes_through_absolute() {
    use std::path::Path;
    let p = Path::new("/absolute/path/file.json");
    let expanded = configen::schema::expand_tilde(p);
    assert_eq!(expanded, p);
}

#[test]
fn expand_tilde_passes_through_relative() {
    use std::path::Path;
    let p = Path::new("relative/file.json");
    let expanded = configen::schema::expand_tilde(p);
    assert_eq!(expanded, p);
}

/// manifest 条目里的相对路径要落在 **manifest 边上**,不是进程 CWD.
///
/// 与 `tests/multi_session_test.rs` 的 `relative_schema_path_resolves_against_manifest_dir`
/// 同源,但那条测的是**读盘**那一侧(`from_manifest_entry`).这条测的是显示 / 复制
/// 那一侧(侧边栏的 tooltip 与双击复制都走它)—— 两个出口必须给同一个答案,否则
/// 用户复制到的路径和程序实际读的不是同一个文件,而两边看起来都"对".
#[test]
fn manifest_entry_resolved_path_joins_relative_against_base_dir() {
    use std::path::{Path, PathBuf};
    let entry = configen::schema::ManifestEntry {
        id: "x".into(),
        name: "x".into(),
        path: PathBuf::from("./schema.example.json"),
    };

    // 期望值里没有 `./`:`dir.join("./x.json")` 原本拼出的是 `/ws/./schema.example.json`,
    // 而那个串如今会被原样显示、原样复制进剪贴板 —— 粘进终端能用,但看着像哪里写错了.
    assert_eq!(
        entry.resolved_path(Some(Path::new("/ws"))),
        PathBuf::from("/ws/schema.example.json")
    );
}

/// `..` 不能化简.
///
/// 化简要判断路径上有没有符号链接参与(`/a/link/../b` 未必等于 `/a/b`),猜错就把路径
/// 指到别处去了.所以这里只扔 `.` —— 那个是无条件可以扔的.
#[test]
fn manifest_entry_resolved_path_keeps_dotdot() {
    use std::path::{Path, PathBuf};
    let entry = configen::schema::ManifestEntry {
        id: "x".into(),
        name: "x".into(),
        path: PathBuf::from("../sibling/schema.json"),
    };

    assert_eq!(
        entry.resolved_path(Some(Path::new("/ws/here"))),
        PathBuf::from("/ws/here/../sibling/schema.json")
    );
}

#[test]
fn manifest_entry_resolved_path_keeps_absolute_untouched() {
    use std::path::{Path, PathBuf};
    let entry = configen::schema::ManifestEntry {
        id: "x".into(),
        name: "x".into(),
        path: PathBuf::from("/abs/other/schema.json"),
    };

    // 有基准目录也不该把绝对路径拼上去 —— 拼了就成了 /ws/abs/other/schema.json.
    assert_eq!(
        entry.resolved_path(Some(Path::new("/ws"))),
        PathBuf::from("/abs/other/schema.json")
    );
}

#[test]
fn manifest_entry_resolved_path_without_base_dir_stays_relative() {
    use std::path::PathBuf;
    let entry = configen::schema::ManifestEntry {
        id: "x".into(),
        name: "x".into(),
        path: PathBuf::from("./schema.json"),
    };

    // 没有基准目录就无从解析.这里刻意不假装能"猜"CWD —— 交出去的仍然是一条相对
    // 路径,由调用方决定怎么处理,总好过悄悄给出一个看起来像绝对路径的错路径.
    // (`.` 组件照样扔掉:`./schema.json` → `schema.json`,指的还是同一个文件.)
    assert_eq!(entry.resolved_path(None), PathBuf::from("schema.json"));
}

#[test]
fn manifest_entry_resolved_path_expands_tilde() {
    use std::path::PathBuf;
    let home = dirs::home_dir().expect("home dir should exist on this machine");
    let entry = configen::schema::ManifestEntry {
        id: "x".into(),
        name: "x".into(),
        path: PathBuf::from("~/configen/schema.json"),
    };

    assert_eq!(entry.resolved_path(None), home.join("configen/schema.json"));
}

#[test]
fn output_path_with_tilde_is_expanded() {
    let raw = r#"{"output":{"path":"~/foo.json"},"configs":[]}"#;
    let s = parse_schema(raw);
    let out = s.output.expect("output should be set");
    let home = dirs::home_dir().unwrap();
    assert_eq!(out.path, home.join("foo.json"));
}

#[test]
fn effective_title_returns_default_when_missing() {
    let s = parse_schema("{}");
    assert_eq!(configen::schema::effective_title(&s), "Configen");
}

#[test]
fn effective_title_returns_schema_title() {
    let s = parse_schema(r#"{"title":"我的配置"}"#);
    assert_eq!(configen::schema::effective_title(&s), "我的配置");
}

#[test]
fn effective_title_falls_back_on_empty_or_whitespace() {
    let s = parse_schema(r#"{"title":"   "}"#);
    assert_eq!(configen::schema::effective_title(&s), "Configen");
}

#[test]
fn empty_key_returns_empty_key_error() {
    use configen::schema::{ConfigItem, ConfigType, ValidationError};
    let item = ConfigItem {
        key: "".into(),
        label: "".into(),
        r#type: ConfigType::Boolean,
        default: serde_json::json!(true),
        options: None,
        option_values: None,
        size: None,
        color: None,
        text_width: None,
        multiline_rows: None,
        actions: None,
        emphasis: None,
        accent: None,
        accent_width: None,
        accent_position: None,
        background: None,
        hover_background: None,
        hover_border_color: None,
        border_color: None,
        border_width: None,
        radius: None,
        padding: None,
        margin: None,
        align: None,
        width: None,
        preset: None,
        tooltip: None,
        disabled: false,
        hidden: false,
        group: None,
        description: None,
        prefix: None,
        suffix: None,
        divider: None,
        min: None,
        max: None,
        step: None,
        format: None,
        number_widget: None,
        show_when: None,
        placeholder: None,
        pattern: None,
        choices_style: None,
        alpha: None,
        path_kind: None,
        path_filter: None,
        secret: None,
        monospace: None,
        multiline_label: false,
        description_color: None,
        description_size: None,
        prefix_color: None,
        prefix_size: None,
        suffix_color: None,
        suffix_size: None,
        divider_style: None,
        divider_width: None,
        divider_color: None,
        actions_align: None,
        ..Default::default()
    };
    assert_eq!(validate_item(&item), Err(ValidationError::EmptyKey));
}

#[test]
fn type_mismatch_returns_error() {
    use configen::schema::{ConfigItem, ConfigType, ValidationError};
    let item = ConfigItem {
        key: "a".into(),
        label: "A".into(),
        r#type: ConfigType::Boolean,
        default: serde_json::json!("not a bool"),
        options: None,
        option_values: None,
        size: None,
        color: None,
        text_width: None,
        multiline_rows: None,
        actions: None,
        emphasis: None,
        accent: None,
        accent_width: None,
        accent_position: None,
        background: None,
        hover_background: None,
        hover_border_color: None,
        border_color: None,
        border_width: None,
        radius: None,
        padding: None,
        margin: None,
        align: None,
        width: None,
        preset: None,
        tooltip: None,
        disabled: false,
        hidden: false,
        group: None,
        description: None,
        prefix: None,
        suffix: None,
        divider: None,
        min: None,
        max: None,
        step: None,
        format: None,
        number_widget: None,
        show_when: None,
        placeholder: None,
        pattern: None,
        choices_style: None,
        alpha: None,
        path_kind: None,
        path_filter: None,
        secret: None,
        monospace: None,
        multiline_label: false,
        description_color: None,
        description_size: None,
        prefix_color: None,
        prefix_size: None,
        suffix_color: None,
        suffix_size: None,
        divider_style: None,
        divider_width: None,
        divider_color: None,
        actions_align: None,
        ..Default::default()
    };
    assert!(matches!(
        validate_item(&item),
        Err(ValidationError::TypeMismatch { .. })
    ));
}

#[test]
fn string_enum_missing_options_errors() {
    use configen::schema::{ConfigItem, ConfigType, ValidationError};
    let item = ConfigItem {
        key: "a".into(),
        label: "A".into(),
        r#type: ConfigType::StringEnum,
        default: serde_json::json!("x"),
        options: None,
        option_values: None,
        size: None,
        color: None,
        text_width: None,
        multiline_rows: None,
        actions: None,
        emphasis: None,
        accent: None,
        accent_width: None,
        accent_position: None,
        background: None,
        hover_background: None,
        hover_border_color: None,
        border_color: None,
        border_width: None,
        radius: None,
        padding: None,
        margin: None,
        align: None,
        width: None,
        preset: None,
        tooltip: None,
        disabled: false,
        hidden: false,
        group: None,
        description: None,
        prefix: None,
        suffix: None,
        divider: None,
        min: None,
        max: None,
        step: None,
        format: None,
        number_widget: None,
        show_when: None,
        placeholder: None,
        pattern: None,
        choices_style: None,
        alpha: None,
        path_kind: None,
        path_filter: None,
        secret: None,
        monospace: None,
        multiline_label: false,
        description_color: None,
        description_size: None,
        prefix_color: None,
        prefix_size: None,
        suffix_color: None,
        suffix_size: None,
        divider_style: None,
        divider_width: None,
        divider_color: None,
        actions_align: None,
        ..Default::default()
    };
    assert_eq!(
        validate_item(&item),
        Err(ValidationError::MissingOrEmptyOptions)
    );
}

#[test]
fn string_enum_duplicate_options_errors() {
    use configen::schema::{ConfigItem, ConfigType, ValidationError};
    let item = ConfigItem {
        key: "a".into(),
        label: "A".into(),
        r#type: ConfigType::StringEnum,
        default: serde_json::json!("x"),
        options: Some(vec!["x".into(), "x".into(), "y".into()]),
        option_values: None,
        size: None,
        color: None,
        text_width: None,
        multiline_rows: None,
        actions: None,
        emphasis: None,
        accent: None,
        accent_width: None,
        accent_position: None,
        background: None,
        hover_background: None,
        hover_border_color: None,
        border_color: None,
        border_width: None,
        radius: None,
        padding: None,
        margin: None,
        align: None,
        width: None,
        preset: None,
        tooltip: None,
        disabled: false,
        hidden: false,
        group: None,
        description: None,
        prefix: None,
        suffix: None,
        divider: None,
        min: None,
        max: None,
        step: None,
        format: None,
        number_widget: None,
        show_when: None,
        placeholder: None,
        pattern: None,
        choices_style: None,
        alpha: None,
        path_kind: None,
        path_filter: None,
        secret: None,
        monospace: None,
        multiline_label: false,
        description_color: None,
        description_size: None,
        prefix_color: None,
        prefix_size: None,
        suffix_color: None,
        suffix_size: None,
        divider_style: None,
        divider_width: None,
        divider_color: None,
        actions_align: None,
        ..Default::default()
    };
    assert_eq!(validate_item(&item), Err(ValidationError::DuplicateOptions));
}

#[test]
fn string_enum_default_not_in_options_errors() {
    use configen::schema::{ConfigItem, ConfigType, ValidationError};
    let item = ConfigItem {
        key: "a".into(),
        label: "A".into(),
        r#type: ConfigType::StringEnum,
        default: serde_json::json!("z"),
        options: Some(vec!["x".into(), "y".into()]),
        option_values: None,
        size: None,
        color: None,
        text_width: None,
        multiline_rows: None,
        actions: None,
        emphasis: None,
        accent: None,
        accent_width: None,
        accent_position: None,
        background: None,
        hover_background: None,
        hover_border_color: None,
        border_color: None,
        border_width: None,
        radius: None,
        padding: None,
        margin: None,
        align: None,
        width: None,
        preset: None,
        tooltip: None,
        disabled: false,
        hidden: false,
        group: None,
        description: None,
        prefix: None,
        suffix: None,
        divider: None,
        min: None,
        max: None,
        step: None,
        format: None,
        number_widget: None,
        show_when: None,
        placeholder: None,
        pattern: None,
        choices_style: None,
        alpha: None,
        path_kind: None,
        path_filter: None,
        secret: None,
        monospace: None,
        multiline_label: false,
        description_color: None,
        description_size: None,
        prefix_color: None,
        prefix_size: None,
        suffix_color: None,
        suffix_size: None,
        divider_style: None,
        divider_width: None,
        divider_color: None,
        actions_align: None,
        ..Default::default()
    };
    assert!(matches!(
        validate_item(&item),
        Err(ValidationError::DefaultNotInOptions { .. })
    ));
}

#[test]
fn validation_error_display_messages_are_informative() {
    use configen::schema::ValidationError;
    assert_eq!(ValidationError::EmptyKey.to_string(), "key 为空");
    let err = ValidationError::DefaultNotInOptions {
        default: "z".into(),
        options: vec!["x".into(), "y".into()],
    };
    let msg = err.to_string();
    assert!(msg.contains("z"), "应包含 default: {msg}");
    assert!(msg.contains("x"), "应包含 options: {msg}");
}

// schema 边界条件.

#[test]
fn empty_schema_is_legal() {
    let s = parse_schema(r#"{}"#);
    assert!(s.configs.is_empty());
    // 没写 `window` 段 → 保持 None:那表示"窗口几何不归 schema 管",启动时沿用
    // 上次会话的尺寸与位置.注意 Default 那个内置 schema 仍然写了,见
    // `default_schema_is_valid`.
    assert!(s.window.is_none());
    assert_eq!(validate_window(s.window), DEFAULT_WINDOW, "缺省尺寸照旧");
    assert!(s.title.is_none());
    assert!(s.output.is_none());
}

/// 一个纯样式枚举写错,不该让整份 schema 回退内置示例.
///
/// `accent_position` 的字段文档与枚举文档都写「非法值 → Left」,但自定义
/// Deserialize 返回 Err → `parse_schema` 整体失败,用户看到的是示例表单.
#[test]
fn an_unknown_accent_position_does_not_sink_the_whole_schema() {
    let raw = r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":true,"accent_position":"top_right"},
        {"key":"b","label":"B","type":"boolean","default":false}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(
        s.configs.len(),
        2,
        "样式字段写错不该让整份 schema 回退内置示例"
    );
    assert_eq!(s.configs[0].accent_position_kind(), AccentPosition::Left);
}

/// `divider = false` 是文档写明的合法写法(不画线),不能被当成解析错误.
#[test]
fn divider_false_means_no_divider() {
    let item: ConfigItem = serde_json::from_str(
        r#"{"key":"k","label":"K","type":"boolean","default":false,"divider":false}"#,
    )
    .expect("false 应当可解析");
    assert_eq!(item.divider_kind(), None);

    let item: ConfigItem = serde_json::from_str(
        r#"{"key":"k","label":"K","type":"boolean","default":false,"divider":"below"}"#,
    )
    .unwrap();
    assert_eq!(item.divider_kind(), Some(DividerKind::Below));

    // 拼错的字符串同样按"不画线"处理,而不是整份 schema 解析失败.
    let item: ConfigItem = serde_json::from_str(
        r#"{"key":"k","label":"K","type":"boolean","default":false,"divider":"beloww"}"#,
    )
    .expect("未知字符串不该让解析失败");
    assert_eq!(item.divider_kind(), None);
}

#[test]
fn duplicate_full_path_fails_whole_schema_load() {
    // 同一完整路径重复时,parse_schema_with_warnings 视为整个 schema 结构非法,
    // 返回默认 schema + PathConflict 告警(不静默保留第一项).
    let raw = r#"{"configs":[
        {"key":"x","label":"X1","type":"boolean","default":true},
        {"key":"x","label":"X2","type":"boolean","default":false}
    ]}"#;
    let (s, warnings) = parse_schema_with_warnings(raw, None);
    assert_eq!(
        s.configs.len(),
        default_schema().configs.len(),
        "整体 schema 失败,应回退默认"
    );
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].kind, SchemaLoadWarningKind::PathConflict);
    assert!(
        warnings[0].detail.render(Lang::Zh).contains("x"),
        "告警 detail 应包含冲突路径 'x': {}",
        warnings[0].detail
    );
}

#[test]
fn orphan_path_conflict_with_group_item_fails_whole_schema_load() {
    // orphan(顶层带 group 字段、但没进任何 group.items)此前完全不参与路径
    // 结构校验:它和 group 内的点号子路径冲突时 schema 照常加载,写盘时
    // `a` 会把 `{a:{b:...}}` 整个覆盖掉.现在必须判为整体非法.
    let raw = r#"{"configs":[
        {"key":"a","label":"A","type":"string","default":"x","group":"g"}
    ],"groups":[{"key":"g","label":"G","items":[
        {"key":"a.b","label":"B","type":"string","default":"y"}
    ]}]}"#;
    let (s, warnings) = parse_schema_with_warnings(raw, None);
    assert_eq!(
        s.configs.len(),
        default_schema().configs.len(),
        "路径冲突应让整个 schema 回退默认"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.kind == SchemaLoadWarningKind::PathConflict),
        "应给出 PathConflict 告警:{warnings:?}"
    );
}

#[test]
fn duplicate_key_across_scopes_keeps_the_group_definition() {
    // 同一 key 同时出现在顶层 configs 与 group.items:代码注释与文档都说
    // 「group 版本赢」,但 all_items 阶段 1 先收顶层、把 group 那份挡掉了,
    // 而渲染端走 section_order 时又是 group 赢 —— 两边各取一份.
    let raw = r#"{"configs":[
        {"key":"x","label":"Top","type":"integer","default":1}
    ],"groups":[{"key":"g","label":"G","items":[
        {"key":"x","label":"Group","type":"string","default":"hello"}
    ]}]}"#;
    let s = parse_schema(raw);
    let items = s.all_items();
    assert_eq!(items.len(), 1, "同一 key 在 state 里只能有一份");
    assert_eq!(items[0].r#type, ConfigType::String, "应保留 group 那份");
    let state = configen::state::AppState::from_schema(&s);
    assert_eq!(
        state.get("x"),
        Some(&serde_json::json!("hello")),
        "state 必须与渲染端取同一份(group)"
    );
}

#[test]
fn leaf_and_parent_conflict_fails_whole_schema_load() {
    // 'server' 与 'server.host' 互为严格前缀 → 整个 schema 加载失败.
    let raw = r#"{"configs":[
        {"key":"server","label":"Srv","type":"string","default":"x"},
        {"key":"server.host","label":"Host","type":"string","default":"y"}
    ]}"#;
    let (s, warnings) = parse_schema_with_warnings(raw, None);
    assert_eq!(s.configs.len(), default_schema().configs.len());
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].kind, SchemaLoadWarningKind::PathConflict);
    let d = warnings[0].detail.render(Lang::Zh);
    assert!(
        d.contains("server") && d.contains("server.host"),
        "告警应同时包含两条路径: {d}"
    );
}

#[test]
fn empty_path_segment_fails_whole_schema_load() {
    // ".host" / "server." / "server..host" 都被视为非法.
    for raw in [
        r#"{"configs":[{"key":".host","label":"H","type":"string","default":""}]}"#,
        r#"{"configs":[{"key":"server.","label":"S","type":"string","default":""}]}"#,
        r#"{"configs":[{"key":"server..host","label":"H","type":"string","default":""}]}"#,
    ] {
        let (s, warnings) = parse_schema_with_warnings(raw, None);
        assert_eq!(s.configs.len(), default_schema().configs.len(), "raw={raw}");
        assert_eq!(warnings.len(), 1, "raw={raw}");
        assert_eq!(
            warnings[0].kind,
            SchemaLoadWarningKind::PathConflict,
            "raw={raw}"
        );
    }
}

#[test]
fn sibling_paths_under_shared_parent_are_valid() {
    // "server.host" 与 "server.port" 共享父对象但不互为严格前缀 → 合法.
    let raw = r#"{"configs":[
        {"key":"server.host","label":"Host","type":"string","default":"a"},
        {"key":"server.port","label":"Port","type":"integer","default":80}
    ]}"#;
    let (s, warnings) = parse_schema_with_warnings(raw, None);
    assert!(
        warnings.is_empty(),
        "兄弟路径应通过校验,实际 warnings={warnings:?}"
    );
    assert_eq!(s.configs.len(), 2);
}

#[test]
fn options_containing_default_string_is_valid() {
    // 边界:default == options[0] 时不应该报 DefaultNotInOptions
    let raw = r#"{"configs":[
        {"key":"k","label":"K","type":"string_enum","default":"a","options":["a","b"]}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
}

#[test]
fn default_in_suboption_count_is_valid() {
    let raw = r#"{"configs":[
        {"key":"k","label":"K","type":"string_enum","default":"b","options":["a","b","c"]}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
}

#[test]
fn whitespace_only_title_falls_back_to_default() {
    let s = parse_schema(r#"{"title":"   ","configs":[]}"#);
    // effective_title 把空 / 纯空白 title 当 None
    assert_eq!(effective_title(&s), DEFAULT_TITLE);
}

#[test]
fn integer_default_4294967295_is_valid() {
    // u32::MAX 在 i64 范围内应被接受为 integer
    let raw = r#"{"configs":[
        {"key":"k","label":"K","type":"integer","default":4294967295}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
    assert_eq!(s.configs[0].default.as_i64(), Some(4294967295));
}

#[test]
fn integer_default_negative_is_valid() {
    let raw = r#"{"configs":[
        {"key":"k","label":"K","type":"integer","default":-100}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
}

#[test]
fn number_default_zero_is_valid() {
    let raw = r#"{"configs":[
        {"key":"k","label":"K","type":"number","default":0}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
}

#[test]
fn number_default_whole_number_is_valid() {
    // number 接受整数形式的 number
    let raw = r#"{"configs":[
        {"key":"k","label":"K","type":"number","default":42}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
}

#[test]
fn string_default_empty_is_valid() {
    let raw = r#"{"configs":[
        {"key":"k","label":"K","type":"string","default":""}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
}

#[test]
fn string_default_chinese_is_valid() {
    let raw = r#"{"configs":[
        {"key":"k","label":"K","type":"string","default":"你好世界"}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
}

#[test]
fn boolean_default_false_is_distinct_from_missing() {
    // boolean default=false 必须与"key 缺失"区分开
    // 通过 validate_item 看是否通过
    let item = ConfigItem {
        key: "k".into(),
        label: "K".into(),
        r#type: ConfigType::Boolean,
        default: serde_json::json!(false),
        options: None,
        option_values: None,
        size: None,
        color: None,
        text_width: None,
        multiline_rows: None,
        actions: None,
        emphasis: None,
        accent: None,
        accent_width: None,
        accent_position: None,
        background: None,
        hover_background: None,
        hover_border_color: None,
        border_color: None,
        border_width: None,
        radius: None,
        padding: None,
        margin: None,
        align: None,
        width: None,
        preset: None,
        tooltip: None,
        disabled: false,
        hidden: false,
        group: None,
        description: None,
        prefix: None,
        suffix: None,
        divider: None,
        min: None,
        max: None,
        step: None,
        format: None,
        number_widget: None,
        show_when: None,
        placeholder: None,
        pattern: None,
        choices_style: None,
        alpha: None,
        path_kind: None,
        path_filter: None,
        secret: None,
        monospace: None,
        multiline_label: false,
        description_color: None,
        description_size: None,
        prefix_color: None,
        prefix_size: None,
        suffix_color: None,
        suffix_size: None,
        divider_style: None,
        divider_width: None,
        divider_color: None,
        actions_align: None,
        ..Default::default()
    };
    assert!(validate_item(&item).is_ok());
}

#[test]
fn window_exactly_min_size_is_valid() {
    let raw = r#"{"window":{"width":320,"height":320},"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.window.unwrap().width, 320.0);
}

#[test]
fn window_exactly_max_size_is_valid() {
    let raw = r#"{"window":{"width":8000,"height":8000},"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.window.unwrap().width, 8000.0);
}

#[test]
fn window_above_max_falls_back() {
    let raw = r#"{"window":{"width":99999,"height":99999},"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.window.unwrap().width, DEFAULT_WINDOW.width);
}

#[test]
fn window_with_nan_falls_back() {
    let raw = r#"{"window":{"width":"NaN","height":600},"configs":[]}"#;
    // NaN 用字符串是 parse 失败 → 整个 schema fallback default_schema
    // 但 window 字段会被 serde 视为 invalid 类型
    let s = parse_schema(raw);
    // 整个 parse 失败 → default_schema
    assert_eq!(s.configs.len(), default_schema().configs.len());
}

#[test]
fn output_with_relative_path_kept_as_is() {
    let raw = r#"{"output":{"path":"./config.json","create_parents":true},"configs":[]}"#;
    let s = parse_schema(raw);
    let out = s.output.unwrap();
    assert_eq!(out.path.to_str().unwrap(), "./config.json");
}

#[test]
fn output_create_parents_default_is_true() {
    // 不写 create_parents → 默认 true
    let raw = r#"{"output":{"path":"./x.json"},"configs":[]}"#;
    let s = parse_schema(raw);
    assert!(s.output.unwrap().create_parents);
}

#[test]
fn output_create_parents_explicit_false() {
    let raw = r#"{"output":{"path":"./x.json","create_parents":false},"configs":[]}"#;
    let s = parse_schema(raw);
    assert!(!s.output.unwrap().create_parents);
}

// reload_policy:反向 watch 策略(opt-in;缺省 = None = 完全不反向读取 output 文件).

#[test]
fn output_reload_policy_default_is_none() {
    // 不写 reload_policy 字段 → 默认为 None(等价"不监听外部修改")
    let raw = r#"{"output":{"path":"./x.json"},"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.output.unwrap().reload_policy, ReloadPolicy::None);
}

#[test]
fn output_reload_policy_on_change() {
    // 显式 "on_change" → 启用反向 watch
    let raw = r#"{"output":{"path":"./x.json","reload_policy":"on_change"},"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.output.unwrap().reload_policy, ReloadPolicy::OnChange);
}

#[test]
fn output_reload_policy_none_explicit() {
    // "none" 与缺省等价(向后兼容 + 显式标注)
    let raw = r#"{"output":{"path":"./x.json","reload_policy":"none"},"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.output.unwrap().reload_policy, ReloadPolicy::None);
}

#[test]
fn output_reload_policy_garbage_falls_back_to_none() {
    // 未知字符串 → 静默回退 None(向后兼容未知值)
    let raw = r#"{"output":{"path":"./x.json","reload_policy":"wibble"},"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.output.unwrap().reload_policy, ReloadPolicy::None);
}

#[test]
fn validate_output_preserves_reload_policy() {
    // validate_output 不丢 reload_policy 字段
    let raw = r#"{"output":{"path":"~/x.json","reload_policy":"on_change"},"configs":[]}"#;
    let mut s = parse_schema(raw);
    s.output = validate_output(s.output);
    assert_eq!(s.output.unwrap().reload_policy, ReloadPolicy::OnChange);
}

// multiline_rows 字段.

#[test]
fn multiline_rows_default_is_none() {
    // 不写 multiline_rows → 默认 None(单行)
    let raw = r#"{"configs":[
        {"key":"k","label":"K","type":"string","default":""}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
    assert_eq!(s.configs[0].multiline_rows, None);
    assert!(!s.configs[0].effective_multiline());
}

#[test]
fn multiline_rows_zero_means_singleline() {
    // multiline_rows: 0 → 单行(不开启多行)
    let raw = r#"{"configs":[
        {"key":"k","label":"K","type":"string","default":"","multiline_rows":0}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
    assert_eq!(s.configs[0].multiline_rows, Some(0));
    assert!(!s.configs[0].effective_multiline());
}

#[test]
fn multiline_rows_positive_means_multiline() {
    // multiline_rows > 0 → 多行,默认显示 N 行
    let raw = r#"{"configs":[
        {"key":"k","label":"K","type":"string","default":"","multiline_rows":6}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
    assert_eq!(s.configs[0].multiline_rows, Some(6));
    assert!(s.configs[0].effective_multiline());
    assert_eq!(s.configs[0].effective_multiline_rows(), 6);
}

#[test]
fn multiline_rows_one_means_one_row_visible_but_growable() {
    // multiline_rows: 1 → 多行,默认显示 1 行(可随输入扩展)
    let raw = r#"{"configs":[
        {"key":"k","label":"K","type":"string","default":"","multiline_rows":1}
    ]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
    assert!(s.configs[0].effective_multiline());
    assert_eq!(s.configs[0].effective_multiline_rows(), 1);
}

// ============================================================================
// expand_tilde 边界测试
// ============================================================================

#[test]
fn expand_tilde_handles_tildeuser_as_literal() {
    // ~/other/... 不展开(user-specific 形式不支持)
    use configen::schema::expand_tilde;
    let p = std::path::Path::new("~other/foo");
    let expanded = expand_tilde(p);
    // 应该原样返回(因为不匹配 ~/ 模式)
    assert_eq!(expanded, p);
}

// ============================================================================
// 顶层可选字段:theme / ui
// ============================================================================

#[test]
fn parse_schema_default_theme_is_light_and_ui_unset() {
    // 不指定 theme / ui → 解析为 None,app 端按缺省走 light + 全部 UI 元素显示.
    let raw = r#"{
        "configs": [
            {"key":"k","label":"L","type":"boolean","default":true}
        ]
    }"#;
    let s = configen::schema::parse_schema(raw);
    assert_eq!(s.theme, None, "无 theme 字段时为 None");
    assert_eq!(s.ui, None, "无 ui 字段时为 None(全部 UI 元素按缺省显示)");
}

#[test]
fn parse_schema_explicit_dark_theme() {
    let raw = r#"{
        "theme": "dark",
        "configs": [
            {"key":"k","label":"L","type":"boolean","default":true}
        ]
    }"#;
    let s = configen::schema::parse_schema(raw);
    assert_eq!(s.theme.as_deref(), Some("dark"));
}

#[test]
fn default_schema_has_light_theme_and_all_ui_shown() {
    let s = configen::schema::default_schema();
    assert_eq!(s.theme.as_deref(), Some("light"), "默认 light");
    assert_eq!(s.ui, None, "默认 ui 字段为 None → 全部 UI 元素显示");
    assert!(
        !configen::schema::ui_hide(&s, |u| u.hide_open_button),
        "默认 hide_open_button = false(该键已废弃,这里只验缺省解析)"
    );
    assert!(
        !configen::schema::ui_hide(&s, |u| u.hide_schema_path),
        "默认显示 schema 行"
    );
    assert!(
        !configen::schema::ui_hide(&s, |u| u.hide_output_path),
        "默认显示 output 行"
    );
    // 这个键已废弃(它控制的按钮没了),但字段与默认值仍要保留 —— 删字段会让老
    // schema 撞上"未知键"那条 error.这条钉住的是**兼容性**,不再是界面行为.
    assert!(
        !configen::schema::ui_hide(&s, |u| u.hide_show_in_finder_button),
        "已废弃字段的默认值仍须是 false"
    );
    assert!(
        !configen::schema::ui_hide(&s, |u| u.hide_menu_bar),
        "默认显示菜单栏"
    );
    assert!(
        !configen::schema::ui_hide(&s, |u| u.hide_tab_bar),
        "默认显示 tab 标签栏"
    );
}

// ============================================================================
// ui 配置块 hide_* 字段解析 / round-trip / helper 行为
// ============================================================================

#[test]
fn parse_schema_ui_hide_tab_bar_true_hides_tab_bar() {
    let raw = r#"{
        "ui": { "hide_tab_bar": true },
        "configs": [
            {"key":"k","label":"L","type":"boolean","default":true}
        ]
    }"#;
    let s = configen::schema::parse_schema(raw);
    assert!(
        configen::schema::ui_hide(&s, |u| u.hide_tab_bar),
        "hide_tab_bar=true → 隐藏 tab 栏"
    );
}

#[test]
fn parse_schema_ui_hide_tab_bar_false_means_visible() {
    let raw = r#"{
        "ui": { "hide_tab_bar": false },
        "configs": [
            {"key":"k","label":"L","type":"boolean","default":true}
        ]
    }"#;
    let s = configen::schema::parse_schema(raw);
    assert!(
        !configen::schema::ui_hide(&s, |u| u.hide_tab_bar),
        "hide_tab_bar=false → tab 栏显示"
    );
}

#[test]
fn parse_schema_ui_hide_tab_bar_defaults_to_false_when_missing() {
    let raw = r#"{
        "configs": [
            {"key":"k","label":"L","type":"boolean","default":true}
        ]
    }"#;
    let s = configen::schema::parse_schema(raw);
    assert!(
        !configen::schema::ui_hide(&s, |u| u.hide_tab_bar),
        "未声明 ui 段 → 默认显示 tab 栏"
    );
}

#[test]
fn parse_schema_ui_default_is_all_visible() {
    // 缺失 ui 块 / ui 字段缺失 → 全部 false(显示)
    let raw = r#"{
        "configs": [
            {"key":"k","label":"L","type":"boolean","default":true}
        ]
    }"#;
    let s = configen::schema::parse_schema(raw);
    assert_eq!(s.ui, None);
    assert!(!configen::schema::ui_hide(&s, |u| u.hide_open_button));
    assert!(!configen::schema::ui_hide(&s, |u| u.hide_schema_path));
    assert!(!configen::schema::ui_hide(&s, |u| u.hide_output_path));
    assert!(!configen::schema::ui_hide(&s, |u| u.hide_show_in_finder_button));
    assert!(!configen::schema::ui_hide(&s, |u| u.hide_menu_bar));

    // 空 ui 块 → 同样全部 false
    let raw2 = r#"{
        "ui": {},
        "configs": [
            {"key":"k","label":"L","type":"boolean","default":true}
        ]
    }"#;
    let s2 = configen::schema::parse_schema(raw2);
    assert_eq!(s2.ui.as_ref().map(|u| u.hide_open_button), Some(false));
    assert_eq!(s2.ui.as_ref().map(|u| u.hide_menu_bar), Some(false));
}

#[test]
fn ui_config_round_trips_all_fields_preserved() {
    let raw = r#"{
        "ui": {
            "hide_open_button": true,
            "hide_schema_path": false,
            "hide_output_path": true,
            "hide_show_in_finder_button": false,
            "hide_menu_bar": true
        },
        "configs": [
            {"key":"k","label":"L","type":"boolean","default":true}
        ]
    }"#;
    let s = configen::schema::parse_schema(raw);
    let ui = s.ui.as_ref().expect("应解析出 ui");
    assert!(ui.hide_open_button);
    assert!(!ui.hide_schema_path);
    assert!(ui.hide_output_path);
    assert!(!ui.hide_show_in_finder_button);
    assert!(ui.hide_menu_bar);

    let json = serde_json::to_string(&s).expect("serialize");
    let s2 = configen::schema::parse_schema(&json);
    let ui2 = s2.ui.as_ref().expect("应再次解析出 ui");
    assert_eq!(ui, ui2, "5 字段序列化往返应一致");
}

#[test]
fn ui_config_partial_fields_use_defaults_for_missing() {
    // 仅声明 hide_menu_bar = true,其它字段缺省 false
    let raw = r#"{
        "ui": { "hide_menu_bar": true },
        "configs": [
            {"key":"k","label":"L","type":"boolean","default":true}
        ]
    }"#;
    let s = configen::schema::parse_schema(raw);
    let ui = s.ui.as_ref().unwrap();
    assert!(!ui.hide_open_button, "未声明字段缺省 false");
    assert!(!ui.hide_schema_path);
    assert!(!ui.hide_output_path);
    assert!(!ui.hide_show_in_finder_button);
    assert!(ui.hide_menu_bar);
}

#[test]
fn theme_is_dark_helper() {
    use configen::schema::theme_is_dark;
    let mut s = configen::schema::default_schema();
    assert!(!theme_is_dark(&s), "默认 light → false");
    s.theme = Some("dark".into());
    assert!(theme_is_dark(&s), "dark → true");
    s.theme = Some("light".into());
    assert!(!theme_is_dark(&s), "light → false");
    s.theme = Some("invalid".into()); // 任何非 "dark" 字符串都视作 light
    assert!(!theme_is_dark(&s), "未知值 → light");
    s.theme = None;
    assert!(!theme_is_dark(&s), "缺省 → light");
    s.theme = Some("night".into());
    assert!(theme_is_dark(&s), "night → true(深色白名单别名)");
    s.theme = Some("NIGHT".into());
    assert!(!theme_is_dark(&s), "大小写敏感:NIGHT 仍视作 light");
}

// ============================================================================
// 控件 label 样式:size + color
// ============================================================================

#[test]
fn parse_size_and_color_optional() {
    let raw = r#"{
        "configs": [
            {"key":"k","label":"L","type":"boolean","default":true}
        ]
    }"#;
    let s = configen::schema::parse_schema(raw);
    assert_eq!(s.configs[0].size, None);
    assert_eq!(s.configs[0].color, None);
    assert_eq!(s.configs[0].label_font_size(), None);
    assert_eq!(s.configs[0].label_color(None), None);
}

#[test]
fn parse_color_named() {
    let raw = r#"{
        "configs": [
            {"key":"a","label":"A","type":"boolean","default":true,"color":"red"},
            {"key":"b","label":"B","type":"boolean","default":true,"color":"blue"},
            {"key":"c","label":"C","type":"boolean","default":true,"color":"gray"}
        ]
    }"#;
    let s = configen::schema::parse_schema(raw);
    assert!(s.configs[0].label_color(None).is_some());
    assert!(s.configs[1].label_color(None).is_some());
    assert!(s.configs[2].label_color(None).is_some());
    let raw2 = r#"{
        "configs": [
            {"key":"k","label":"L","type":"boolean","default":true,"color":"RED"}
        ]
    }"#;
    let s2 = configen::schema::parse_schema(raw2);
    assert!(s2.configs[0].label_color(None).is_some(), "大写也解析");
}

#[test]
fn parse_color_hex_full() {
    // 用 format! 拼字符串避免 raw string 嵌套问题
    let raw = format!(
        r#"{{"configs":[{{"key":"k","label":"L","type":"boolean","default":true,"color":"{}"}}]}}"#,
        "#FF8040"
    );
    let s = configen::schema::parse_schema(&raw);
    let c = s.configs[0].label_color(None).unwrap();
    assert_eq!(c.to_tuple(), (255, 128, 64, 255));
}

#[test]
fn parse_color_hex_short() {
    let raw = format!(
        r#"{{"configs":[{{"key":"k","label":"L","type":"boolean","default":true,"color":"{}"}}]}}"#,
        "#f80"
    );
    let s = configen::schema::parse_schema(&raw);
    let c = s.configs[0].label_color(None).unwrap();
    assert_eq!(c.to_tuple(), (255, 136, 0, 255));
}

#[test]
fn parse_color_invalid_returns_none() {
    let raw = r#"{
        "configs": [
            {"key":"k","label":"L","type":"boolean","default":true,"color":"not-a-color"}
        ]
    }"#;
    let s = configen::schema::parse_schema(raw);
    assert_eq!(s.configs[0].label_color(None), None);
}

#[test]
fn config_item_builder_with_size_color() {
    use configen::schema::{ConfigItem, ConfigType};
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
        .with_size(18.0)
        .with_color("red");
    assert_eq!(item.size, Some(18.0));
    assert_eq!(item.color.as_deref(), Some("red"));
    assert_eq!(item.label_font_size(), Some(18.0));
    assert!(item.label_color(None).is_some());
}

// ============================================================================
// size 字段影响范围(已通过 UI 渲染层 with_size 覆盖所有 5 种 widget)
// 单元测试只验证 label_font_size() 返回值正确(其余需手动 cargo run 验证)
// ============================================================================

#[test]
fn size_field_is_passthrough_to_label_font_size() {
    // 保证 with_size 闭包能拿到正确的字号(不论是 11/14/18 或任意值)
    let raw = r#"{
        "configs": [
            {"key":"a","label":"A","type":"boolean","default":true,"size":11.0},
            {"key":"b","label":"B","type":"boolean","default":true,"size":24.5}
        ]
    }"#;
    let s = configen::schema::parse_schema(raw);
    assert_eq!(s.configs[0].label_font_size(), Some(11.0));
    assert_eq!(
        s.configs[1].label_font_size(),
        Some(24.5),
        "任意 pt 值都支持"
    );
}

// ============================================================================
// SaveMode:自动 / 手动保存模式(schema 决定 UI 行为)
// ============================================================================

#[test]
fn save_mode_default_is_auto() {
    // auto 默认值让简单 schema 无需额外字段即可实时保存.
    use configen::schema::{OutputConfig, SaveMode};
    use std::path::PathBuf;
    let cfg = OutputConfig {
        path: PathBuf::from("/tmp/x.json"),
        create_parents: true,
        reload_policy: configen::schema::ReloadPolicy::None,
        save_mode: SaveMode::default(),
        auto_save_interval_ms: None,
        format: OutputFormat::Json,
        history: false,
        history_limit: 20,
    };
    assert_eq!(cfg.save_mode, SaveMode::Auto);
}

#[test]
fn save_mode_parses_auto_string() {
    let raw = r#"{"output":{"path":"x.json","save_mode":"auto"},"configs":[]}"#;
    let s = configen::schema::parse_schema(raw);
    let cfg = s.output.expect("output should parse");
    assert_eq!(cfg.save_mode, configen::schema::SaveMode::Auto);
}

#[test]
fn save_mode_parses_manual_string() {
    let raw = r#"{"output":{"path":"x.json","save_mode":"manual"},"configs":[]}"#;
    let s = configen::schema::parse_schema(raw);
    let cfg = s.output.expect("output should parse");
    assert_eq!(cfg.save_mode, configen::schema::SaveMode::Manual);
}

#[test]
fn save_mode_unknown_value_falls_back_to_auto() {
    // 解析失败 → serde 给 default(Auto)-- 不报错,不丢整条 output
    let raw = r#"{"output":{"path":"x.json","save_mode":"nonsense"},"configs":[]}"#;
    let s = configen::schema::parse_schema(raw);
    let cfg = s
        .output
        .expect("output should still parse despite bad enum");
    assert_eq!(cfg.save_mode, configen::schema::SaveMode::Auto);
}

// ============================================================================
// auto_save_interval_ms:自动保存间隔(毫秒)+ 范围校验
// ============================================================================

#[test]
fn auto_save_interval_ms_parses_optional() {
    use configen::schema::{OutputConfig, SaveMode, effective_auto_save_interval_ms};
    use std::path::PathBuf;
    let cfg = OutputConfig {
        path: PathBuf::from("/tmp/x.json"),
        create_parents: true,
        reload_policy: configen::schema::ReloadPolicy::None,
        save_mode: SaveMode::Auto,
        auto_save_interval_ms: Some(500),
        format: OutputFormat::Json,
        history: false,
        history_limit: 20,
    };
    assert_eq!(effective_auto_save_interval_ms(&cfg), 500);
}

#[test]
fn auto_save_interval_ms_none_uses_default() {
    use configen::schema::{OutputConfig, SaveMode, effective_auto_save_interval_ms};
    use std::path::PathBuf;
    let cfg = OutputConfig {
        path: PathBuf::from("/tmp/x.json"),
        create_parents: true,
        reload_policy: configen::schema::ReloadPolicy::None,
        save_mode: SaveMode::Auto,
        auto_save_interval_ms: None,
        format: OutputFormat::Json,
        history: false,
        history_limit: 20,
    };
    assert_eq!(
        effective_auto_save_interval_ms(&cfg),
        configen::schema::DEFAULT_AUTO_SAVE_INTERVAL_MS
    );
}

#[test]
fn auto_save_interval_ms_zero_clamps_to_default() {
    // schema 里 0 应该被视为"未设置",回退 150ms
    let raw = r#"{"output":{"path":"x.json","auto_save_interval_ms":0},"configs":[]}"#;
    let s = configen::schema::parse_schema(raw);
    let cfg = s.output.unwrap();
    assert_eq!(
        cfg.auto_save_interval_ms,
        Some(configen::schema::DEFAULT_AUTO_SAVE_INTERVAL_MS)
    );
}

#[test]
fn auto_save_interval_ms_too_large_clamps_to_default() {
    // > 60_000 → 静默回退 150ms(不报错)
    let raw = r#"{"output":{"path":"x.json","auto_save_interval_ms":999999},"configs":[]}"#;
    let s = configen::schema::parse_schema(raw);
    let cfg = s.output.unwrap();
    assert_eq!(
        cfg.auto_save_interval_ms,
        Some(configen::schema::DEFAULT_AUTO_SAVE_INTERVAL_MS)
    );
}

#[test]
fn auto_save_interval_ms_in_range_preserved() {
    let raw = r#"{"output":{"path":"x.json","auto_save_interval_ms":1500},"configs":[]}"#;
    let s = configen::schema::parse_schema(raw);
    let cfg = s.output.unwrap();
    assert_eq!(cfg.auto_save_interval_ms, Some(1500));
}

#[test]
fn auto_save_interval_ms_missing_uses_default() {
    let raw = r#"{"output":{"path":"x.json"},"configs":[]}"#;
    let s = configen::schema::parse_schema(raw);
    let cfg = s.output.unwrap();
    assert_eq!(
        cfg.auto_save_interval_ms,
        Some(configen::schema::DEFAULT_AUTO_SAVE_INTERVAL_MS)
    );
}

// ============================================================================
// OutputConfig 与 default_schema 一致性:5 种类型 + save_mode 字段都覆盖
// ============================================================================

#[test]
fn default_schema_uses_auto_save_mode() {
    // 内置 schema 使用 auto,确保示例配置可直接展示实时保存行为.
    let s = configen::schema::default_schema();
    let cfg = s.output.expect("default schema must have output");
    assert_eq!(cfg.save_mode, configen::schema::SaveMode::Auto);
    assert_eq!(cfg.auto_save_interval_ms, Some(200));
}

// ============================================================================
// parse_schema_with_warnings:解析失败时返回告警
// ============================================================================

#[test]
fn parse_schema_with_warnings_returns_parse_warning_on_trailing_comma() {
    // trailing comma 让 serde_json 失败
    let raw = r#"{
        "configs": [
            {"key":"x","label":"X","type":"boolean","default":true,},
        ],
    }"#;
    let (schema, warnings) = configen::schema::parse_schema_with_warnings(raw, None);
    // fallback 到 default_schema
    assert_eq!(
        schema.configs.len(),
        configen::schema::default_schema().configs.len()
    );
    // 1 个 Parse 告警
    assert_eq!(warnings.len(), 1);
    assert_eq!(
        warnings[0].kind,
        configen::schema::SchemaLoadWarningKind::Parse
    );
    assert!(
        !warnings[0].detail.render(Lang::Zh).is_empty(),
        "detail 应含 serde 错误信息"
    );
}

#[test]
fn parse_schema_with_warnings_returns_empty_on_valid_input() {
    let raw = r#"{"configs":[{"key":"x","label":"X","type":"boolean","default":true}]}"#;
    let (schema, warnings) = configen::schema::parse_schema_with_warnings(raw, None);
    assert_eq!(schema.configs.len(), 1);
    assert!(warnings.is_empty(), "合法 JSON 不应产生告警");
}

#[test]
fn parse_schema_with_warnings_propagates_source_path() {
    // 用一个不存在的路径也行(仅是展示用)
    let raw = "not valid json";
    let path = std::path::Path::new("/tmp/should_not_be_read.json");
    let (_schema, warnings) = configen::schema::parse_schema_with_warnings(raw, Some(path));
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].path.as_deref(), Some(path));
}

// ============================================================================
// post_save:保存后执行的 shell 命令集合
// ============================================================================

#[test]
fn post_save_parses_full_config() {
    let raw = r#"{"post_save":{
        "enabled": true,
        "timeout_ms": 5000,
        "stop_on_error": true,
        "commands": [
            {"command": "echo", "args": ["hello", "world"]},
            {"command": "osascript", "args": ["-e", "display notification \"saved\""]}
        ]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    let ps = s.post_save.expect("post_save 应被解析");
    assert!(ps.enabled);
    assert_eq!(ps.timeout_ms, Some(5000));
    assert!(ps.stop_on_error);
    assert_eq!(ps.commands.len(), 2);
    assert_eq!(ps.commands[0].command, "echo");
    assert_eq!(ps.commands[0].args, vec!["hello", "world"]);
    assert_eq!(ps.commands[1].command, "osascript");
    assert_eq!(ps.commands[1].args.len(), 2);
}

#[test]
fn post_save_parses_minimal_with_defaults() {
    // 全部字段缺省 + enabled=true:只给 command,args=[],timeout=None, stop_on_error=false
    let raw = r#"{"post_save":{
        "enabled": true,
        "commands":[{"command":"echo"}]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    let ps = s.post_save.expect("post_save 应被解析");
    assert!(ps.enabled);
    // validate_post_save 把 timeout None / 0 / 越界统一成 DEFAULT,所以缺省也会被填默认.
    assert_eq!(
        ps.timeout_ms,
        Some(configen::schema::DEFAULT_POST_SAVE_TIMEOUT_MS)
    );
    // validate_post_save 把 timeout None / 0 / 越界统一成 DEFAULT,所以这里 None 会被填默认
    assert!(!ps.stop_on_error);
    assert_eq!(ps.commands.len(), 1);
    assert!(ps.commands[0].args.is_empty());
}

#[test]
fn post_save_blocking_defaults_false() {
    // blocking 字段缺省 → false(异步 fire-and-forget,历史行为)
    let raw = r#"{"post_save":{
        "enabled": true,
        "commands":[{"command":"echo"}]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    let ps = s.post_save.expect("post_save 应被解析");
    assert!(!ps.blocking, "blocking 缺省应为 false");
}

#[test]
fn post_save_blocking_true_preserved() {
    // blocking=true 显式配置 → validate_post_save 透传保留
    let raw = r#"{"post_save":{
        "enabled": true,
        "blocking": true,
        "commands":[{"command":"echo"}]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    let ps = s.post_save.expect("post_save 应被解析");
    assert!(ps.blocking, "blocking=true 应被透传保留");
}

#[test]
fn post_save_blocking_style_defaults_none() {
    // blocking 样式字段缺省 → 全部 None(渲染用默认)
    let raw = r#"{"post_save":{
        "enabled": true,
        "blocking": true,
        "commands":[{"command":"echo"}]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    let ps = s.post_save.expect("post_save 应被解析");
    assert!(ps.blocking_text.is_none());
    assert!(ps.blocking_background.is_none());
    assert!(ps.blocking_color.is_none());
    assert!(ps.blocking_size.is_none());
}

#[test]
fn post_save_blocking_style_fields_preserved() {
    // 显式配置样式字段 → validate_post_save 透传保留
    let raw = r##"{"post_save":{
        "enabled": true,
        "blocking": true,
        "blocking_text": "正在同步配置…",
        "blocking_background": "#1E1E2E",
        "blocking_color": "#CDD6F4",
        "blocking_size": 18,
        "commands":[{"command":"echo"}]
    },"configs":[]}"##;
    let s = parse_schema(raw);
    let ps = s.post_save.expect("post_save 应被解析");
    assert_eq!(ps.blocking_text.as_deref(), Some("正在同步配置…"));
    assert_eq!(ps.blocking_background.as_deref(), Some("#1E1E2E"));
    assert_eq!(ps.blocking_color.as_deref(), Some("#CDD6F4"));
    assert_eq!(ps.blocking_size, Some(18.0));
}

#[test]
fn post_save_enabled_false_disables() {
    // 显式 enabled=false → validate 后变 None
    let raw = r#"{"post_save":{
        "enabled": false,
        "commands":[{"command":"echo","args":["x"]}]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    assert!(
        s.post_save.is_none(),
        "enabled=false 时 validate 应返回 None"
    );
}

#[test]
fn post_save_missing_field_disables() {
    let raw = r#"{"configs":[]}"#;
    let s = parse_schema(raw);
    assert!(s.post_save.is_none(), "缺省 post_save → None");
}

#[test]
fn post_save_empty_commands_disables() {
    let raw = r#"{"post_save":{
        "enabled": true,
        "commands":[]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    assert!(
        s.post_save.is_none(),
        "commands 空数组 → validate 应返回 None"
    );
}

#[test]
fn post_save_empty_command_filtered_out() {
    // 单条命令 command 为空白 → 整条被过滤;过滤后空 → None
    let raw = r#"{"post_save":{
        "enabled": true,
        "commands":[{"command":"   ","args":[]}]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    assert!(s.post_save.is_none(), "只有空白命令 → 整体禁用");
}

#[test]
fn post_save_mixed_commands_keeps_valid() {
    // 一条空 + 一条正常 → 留下正常那条
    let raw = r#"{"post_save":{
        "enabled": true,
        "commands":[
            {"command":""},
            {"command":"echo","args":["ok"]}
        ]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    let ps = s.post_save.expect("应保留");
    assert_eq!(ps.commands.len(), 1);
    assert_eq!(ps.commands[0].command, "echo");
    assert_eq!(ps.commands[0].args, vec!["ok"]);
}

#[test]
fn post_save_timeout_zero_uses_default() {
    let raw = r#"{"post_save":{
        "enabled": true,
        "timeout_ms": 0,
        "commands":[{"command":"x"}]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    let ps = s.post_save.unwrap();
    assert_eq!(
        ps.timeout_ms,
        Some(configen::schema::DEFAULT_POST_SAVE_TIMEOUT_MS)
    );
}

#[test]
fn post_save_timeout_too_large_clamps_to_default() {
    let raw = r#"{"post_save":{
        "enabled": true,
        "timeout_ms": 999999,
        "commands":[{"command":"x"}]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    let ps = s.post_save.unwrap();
    assert_eq!(
        ps.timeout_ms,
        Some(configen::schema::DEFAULT_POST_SAVE_TIMEOUT_MS)
    );
}

#[test]
fn post_save_timeout_in_range_preserved() {
    let raw = r#"{"post_save":{
        "enabled": true,
        "timeout_ms": 1500,
        "commands":[{"command":"x"}]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    let ps = s.post_save.unwrap();
    assert_eq!(ps.timeout_ms, Some(1500));
}

#[test]
fn post_save_timeout_none_uses_default() {
    let raw = r#"{"post_save":{
        "enabled": true,
        "commands":[{"command":"x"}]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    let ps = s.post_save.unwrap();
    assert_eq!(
        ps.timeout_ms,
        Some(configen::schema::DEFAULT_POST_SAVE_TIMEOUT_MS)
    );
}

#[test]
fn validate_post_save_normalizes_timeout() {
    use configen::schema::{
        DEFAULT_POST_SAVE_TIMEOUT_MS, MAX_POST_SAVE_TIMEOUT_MS, PostSaveConfig, ShellCommand,
        validate_post_save,
    };
    let cfg = |ms: Option<u64>| PostSaveConfig {
        enabled: true,
        commands: vec![ShellCommand {
            command: "x".into(),
            args: vec![],
            shell: false,
            serial: false,
        }],
        timeout_ms: ms,
        stop_on_error: false,
        blocking: false,
        blocking_text: None,
        blocking_background: None,
        blocking_color: None,
        blocking_size: None,
    };
    let timeout = |ms| {
        validate_post_save(Some(cfg(ms)))
            .expect("enabled + 非空命令应保留")
            .timeout_ms
    };
    // 0 / None / 越界都回默认 —— 这是运行期语义(不是夹到上限).
    assert_eq!(timeout(Some(0)), Some(DEFAULT_POST_SAVE_TIMEOUT_MS));
    assert_eq!(timeout(None), Some(DEFAULT_POST_SAVE_TIMEOUT_MS));
    assert_eq!(
        timeout(Some(MAX_POST_SAVE_TIMEOUT_MS + 1)),
        Some(DEFAULT_POST_SAVE_TIMEOUT_MS)
    );
    assert_eq!(timeout(Some(15_000)), Some(15_000));
}

#[test]
fn post_save_default_schema_disables_it() {
    // 外部命令默认禁用,避免内置配置产生系统副作用.
    let s = default_schema();
    assert!(
        s.post_save.is_none(),
        "默认 schema 应保持 post_save=None(不启用)"
    );
}

// ============================================================================
// item actions:字段旁的命令按钮
// ============================================================================

#[test]
fn item_action_parses_full_config() {
    let raw = r##"{"configs":[{
        "key":"k","label":"K","type":"string_enum","default":"a","options":["a","b"],
        "actions":[
            {
                "label":"upload",
                "size":18.0,
                "color":"#0066CC",
                "background":"#E6F2FF",
                "timeout_ms":15000,
                "stop_on_error":false,
                "commands":[
                    {"command":"~/Library/Application Support/Configen/upload.sh","shell":true}
                ]
            }
        ]
    }]}"##;
    let s = parse_schema(raw);
    let item = &s.configs[0];
    let actions = item.actions.as_ref().expect("actions 应被解析");
    assert_eq!(actions.len(), 1);
    let a = &actions[0];
    assert_eq!(a.label, "upload");
    assert_eq!(a.size, Some(18.0));
    assert_eq!(a.color.as_deref(), Some("#0066CC"));
    assert_eq!(a.background.as_deref(), Some("#E6F2FF"));
    assert_eq!(a.timeout_ms, Some(15000));
    assert!(!a.stop_on_error);
    assert_eq!(a.commands.len(), 1);
    assert_eq!(
        a.commands[0].command,
        "~/Library/Application Support/Configen/upload.sh"
    );
    assert!(a.commands[0].shell);
}

#[test]
fn item_action_minimal_defaults_are_applied() {
    let raw = r##"{"configs":[{
        "key":"k","label":"K","type":"boolean","default":true,
        "actions":[{"label":"Run","commands":[{"command":"echo","shell":false}]}]
    }]}"##;
    let s = parse_schema(raw);
    let a = &s.configs[0].actions.as_ref().unwrap()[0];
    assert_eq!(a.label, "Run");
    assert_eq!(a.size, None);
    assert_eq!(a.color, None);
    assert_eq!(a.background, None);
    assert_eq!(
        a.timeout_ms,
        Some(configen::schema::DEFAULT_POST_SAVE_TIMEOUT_MS)
    );
    assert!(!a.stop_on_error);
}

#[test]
fn item_action_empty_label_is_dropped() {
    let raw = r##"{"configs":[{
        "key":"k","label":"K","type":"boolean","default":true,
        "actions":[
            {"label":"   ","commands":[{"command":"echo"}]},
            {"label":"keep","commands":[{"command":"echo"}]}
        ]
    }]}"##;
    let s = parse_schema(raw);
    let actions = s.configs[0].actions.as_ref().expect("至少保留 1 条");
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].label, "keep");
}

#[test]
fn item_action_empty_commands_is_dropped() {
    let raw = r##"{"configs":[{
        "key":"k","label":"K","type":"boolean","default":true,
        "actions":[
            {"label":"empty","commands":[]},
            {"label":"with-args-but-no-cmd","commands":[{"command":""}]},
            {"label":"ok","commands":[{"command":"echo"}]}
        ]
    }]}"##;
    let s = parse_schema(raw);
    let actions = s.configs[0].actions.as_ref().unwrap();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].label, "ok");
}

#[test]
fn item_action_all_invalid_results_in_none() {
    let raw = r##"{"configs":[{
        "key":"k","label":"K","type":"boolean","default":true,
        "actions":[
            {"label":"","commands":[]},
            {"label":"   ","commands":[{"command":""}]}
        ]
    }]}"##;
    let s = parse_schema(raw);
    assert!(
        s.configs[0].actions.is_none(),
        "全部非法 → actions 应为 None"
    );
}

#[test]
fn item_action_timeout_is_clamped_to_default() {
    let raw = r##"{"configs":[{
        "key":"k","label":"K","type":"boolean","default":true,
        "actions":[
            {"label":"zero","timeout_ms":0,"commands":[{"command":"echo"}]},
            {"label":"huge","timeout_ms":99999999,"commands":[{"command":"echo"}]},
            {"label":"normal","timeout_ms":15000,"commands":[{"command":"echo"}]}
        ]
    }]}"##;
    let s = parse_schema(raw);
    let actions = s.configs[0].actions.as_ref().unwrap();
    assert_eq!(actions.len(), 3);
    assert_eq!(
        actions[0].timeout_ms,
        Some(configen::schema::DEFAULT_POST_SAVE_TIMEOUT_MS)
    );
    assert_eq!(
        actions[1].timeout_ms,
        Some(configen::schema::DEFAULT_POST_SAVE_TIMEOUT_MS)
    );
    assert_eq!(actions[2].timeout_ms, Some(15000));
}

#[test]
fn item_action_with_actions_builder_round_trip() {
    use configen::schema::{ConfigItem, ConfigType, ItemAction, ShellCommand};
    let item = ConfigItem::new("k", "K", ConfigType::StringEnum, serde_json::json!("a"))
        .with_options(vec!["a".into(), "b".into()])
        .with_actions(vec![ItemAction {
            label: "Run".into(),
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
        }]);
    let json = serde_json::to_string(&item).unwrap();
    assert!(json.contains("\"actions\""));
    assert!(json.contains("\"Run\""));
}

#[test]
fn item_action_default_schema_has_no_actions() {
    let s = default_schema();
    for item in &s.configs {
        assert!(
            item.actions.is_none(),
            "默认 schema 的 item {} 不应预置 actions",
            item.key
        );
    }
}

#[test]
fn item_action_works_for_any_type() {
    let raw = r##"{"configs":[
        {"key":"b","label":"B","type":"boolean","default":true,
         "actions":[{"label":"t","commands":[{"command":"echo"}]}]},
        {"key":"n","label":"N","type":"integer","default":1,
         "actions":[{"label":"t","commands":[{"command":"echo"}]}]},
        {"key":"s","label":"S","type":"string","default":"x",
         "actions":[{"label":"t","commands":[{"command":"echo"}]}]},
        {"key":"e","label":"E","type":"string_enum","default":"a","options":["a","b"],
         "actions":[{"label":"t","commands":[{"command":"echo"}]}]}
    ]}"##;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 4);
    for item in &s.configs {
        assert!(
            item.actions.is_some(),
            "类型 {:?} 应允许 actions",
            item.r#type
        );
    }
}

#[test]
fn validate_actions_returns_none_for_none_input() {
    let result = configen::schema::validate_actions(None);
    assert!(result.is_none());
}

#[test]
fn validate_actions_drops_all_invalid_then_returns_none() {
    use configen::schema::{ItemAction, ShellCommand};
    let actions = vec![
        ItemAction {
            label: "".into(),
            size: None,
            color: None,
            background: None,
            timeout_ms: None,
            stop_on_error: false,
            confirm: false,
            confirm_message: None,
            commands: vec![],
            pending_text: None,
            pending_background: None,
            success_text: None,
            success_background: None,
        },
        ItemAction {
            label: "  ".into(),
            size: None,
            color: None,
            background: None,
            timeout_ms: None,
            stop_on_error: false,
            confirm: false,
            confirm_message: None,
            commands: vec![ShellCommand {
                command: "".into(),
                args: vec![],
                shell: false,
                serial: false,
            }],
            pending_text: None,
            pending_background: None,
            success_text: None,
            success_background: None,
        },
    ];
    let result = configen::schema::validate_actions(Some(actions));
    assert!(result.is_none());
}

#[test]
fn validate_actions_trims_label_whitespace() {
    use configen::schema::{ItemAction, ShellCommand};
    let actions = vec![ItemAction {
        label: "  hello  ".into(),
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
    }];
    let result = configen::schema::validate_actions(Some(actions)).unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].label, "hello");
}

#[test]
fn validate_actions_normalizes_timeout() {
    use configen::schema::{
        DEFAULT_POST_SAVE_TIMEOUT_MS, ItemAction, MAX_POST_SAVE_TIMEOUT_MS, ShellCommand,
        validate_actions,
    };
    let mk = |ms: Option<u64>| ItemAction {
        label: "x".into(),
        size: None,
        color: None,
        background: None,
        timeout_ms: ms,
        stop_on_error: false,
        confirm: false,
        confirm_message: None,
        commands: vec![ShellCommand {
            command: "x".into(),
            args: vec![],
            shell: false,
            serial: false,
        }],
        pending_text: None,
        pending_background: None,
        success_text: None,
        success_background: None,
    };
    let timeout = |ms| validate_actions(Some(vec![mk(ms)])).expect("合法按钮应保留")[0].timeout_ms;
    assert_eq!(timeout(Some(0)), Some(DEFAULT_POST_SAVE_TIMEOUT_MS));
    assert_eq!(timeout(None), Some(DEFAULT_POST_SAVE_TIMEOUT_MS));
    assert_eq!(
        timeout(Some(MAX_POST_SAVE_TIMEOUT_MS + 1)),
        Some(DEFAULT_POST_SAVE_TIMEOUT_MS)
    );
    assert_eq!(timeout(Some(15_000)), Some(15_000));
}

#[test]
fn with_actions_empty_vec_treated_as_none() {
    use configen::schema::{ConfigItem, ConfigType};
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
        .with_actions(vec![]);
    assert!(item.actions.is_none(), "空 Vec 应被 with_actions 转成 None");
}

#[test]
fn item_action_effective_pending_text_defaults() {
    use configen::schema::{ItemAction, trimmed_or_default};
    let mk = |pt: Option<&str>| ItemAction {
        label: "upload".into(),
        size: None,
        color: None,
        background: None,
        timeout_ms: None,
        stop_on_error: false,
        pending_text: pt.map(String::from),
        pending_background: None,
        success_text: None,
        success_background: None,
        confirm: false,
        confirm_message: None,
        commands: vec![],
    };
    let f = |a: &ItemAction| {
        trimmed_or_default(a.pending_text.as_deref(), || {
            format!("正在执行: {}", a.label)
        })
    };
    assert_eq!(f(&mk(None)), "正在执行: upload");
    assert_eq!(f(&mk(Some(""))), "正在执行: upload");
    assert_eq!(f(&mk(Some("   "))), "正在执行: upload");
    assert_eq!(f(&mk(Some("上传中..."))), "上传中...");
}

#[test]
fn item_action_effective_success_text_defaults() {
    use configen::schema::{ItemAction, trimmed_or_default};
    let mk = |st: Option<&str>| ItemAction {
        label: "upload".into(),
        size: None,
        color: None,
        background: None,
        timeout_ms: None,
        stop_on_error: false,
        pending_text: None,
        pending_background: None,
        success_text: st.map(String::from),
        success_background: None,
        confirm: false,
        confirm_message: None,
        commands: vec![],
    };
    let f = |a: &ItemAction| {
        trimmed_or_default(a.success_text.as_deref(), || format!("已完成: {}", a.label))
    };
    assert_eq!(f(&mk(None)), "已完成: upload");
    assert_eq!(f(&mk(Some(""))), "已完成: upload");
    assert_eq!(f(&mk(Some("上传成功!"))), "上传成功!");
}

#[test]
fn item_action_effective_pending_background_defaults() {
    use configen::schema::{DEFAULT_PENDING_BACKGROUND, ItemAction, trimmed_or_default};
    let mk = |bg: Option<&str>| ItemAction {
        label: "x".into(),
        size: None,
        color: None,
        background: None,
        timeout_ms: None,
        stop_on_error: false,
        pending_text: None,
        pending_background: bg.map(String::from),
        success_text: None,
        success_background: None,
        confirm: false,
        confirm_message: None,
        commands: vec![],
    };
    let f = |a: &ItemAction| {
        trimmed_or_default(a.pending_background.as_deref(), || {
            DEFAULT_PENDING_BACKGROUND.to_string()
        })
    };
    assert_eq!(f(&mk(None)), DEFAULT_PENDING_BACKGROUND);
    assert_eq!(f(&mk(Some(""))), DEFAULT_PENDING_BACKGROUND);
    assert_eq!(f(&mk(Some("   "))), DEFAULT_PENDING_BACKGROUND);
    assert_eq!(f(&mk(Some("#FF0000"))), "#FF0000");
}

#[test]
fn item_action_effective_success_background_defaults() {
    use configen::schema::{DEFAULT_SUCCESS_BACKGROUND, ItemAction, trimmed_or_default};
    let mk = |bg: Option<&str>| ItemAction {
        label: "x".into(),
        size: None,
        color: None,
        background: None,
        timeout_ms: None,
        stop_on_error: false,
        pending_text: None,
        pending_background: None,
        success_text: None,
        success_background: bg.map(String::from),
        confirm: false,
        confirm_message: None,
        commands: vec![],
    };
    let f = |a: &ItemAction| {
        trimmed_or_default(a.success_background.as_deref(), || {
            DEFAULT_SUCCESS_BACKGROUND.to_string()
        })
    };
    assert_eq!(f(&mk(None)), DEFAULT_SUCCESS_BACKGROUND);
    assert_eq!(f(&mk(Some("#00FF00"))), "#00FF00");
}

#[test]
fn item_action_round_trips_toast_fields() {
    let raw = r##"{"configs":[{
        "key":"k","label":"K","type":"boolean","default":true,
        "actions":[{
            "label":"upload",
            "pending_text":"uploading",
            "pending_background":"#82B4E6",
            "success_text":"upload done",
            "success_background":"#4FA85F",
            "commands":[{"command":"echo"}]
        }]
    }]}"##;
    let s = parse_schema(raw);
    let a = &s.configs[0].actions.as_ref().expect("actions should parse")[0];
    assert_eq!(a.pending_text.as_deref(), Some("uploading"));
    assert_eq!(a.pending_background.as_deref(), Some("#82B4E6"));
    assert_eq!(a.success_text.as_deref(), Some("upload done"));
    assert_eq!(a.success_background.as_deref(), Some("#4FA85F"));
}

// =============================================================================
// repaint_interval_ms 校验测试
// =============================================================================

#[test]
fn repaint_interval_none_disables() {
    let raw = r#"{"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.repaint_interval_ms, None);
}

#[test]
fn repaint_interval_zero_disables() {
    // 0 等价于"禁用"
    let raw = r#"{"repaint_interval_ms":0,"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.repaint_interval_ms, None);
}

#[test]
fn repaint_interval_normal_kept() {
    let raw = r#"{"repaint_interval_ms":1000,"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.repaint_interval_ms, Some(1000));
}

#[test]
fn repaint_interval_min_kept() {
    let raw = r#"{"repaint_interval_ms":1,"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.repaint_interval_ms, Some(1));
}

#[test]
fn repaint_interval_max_kept() {
    let raw = r#"{"repaint_interval_ms":3600000,"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.repaint_interval_ms, Some(3_600_000));
}

#[test]
fn repaint_interval_above_max_disables() {
    // 超过 1 小时视为非法 → 静默禁用
    let raw = r#"{"repaint_interval_ms":3600001,"configs":[]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.repaint_interval_ms, None);
}

#[test]
fn effective_repaint_interval_returns_duration() {
    let mut schema = default_schema();
    schema.repaint_interval_ms = Some(500);
    assert_eq!(
        effective_repaint_interval(&schema),
        Some(std::time::Duration::from_millis(500))
    );
    schema.repaint_interval_ms = None;
    assert_eq!(effective_repaint_interval(&schema), None);
}

// ============================================================================
// 二级样式扩展(v0.0.11)字段解析 / helper 测试
// ============================================================================

#[test]
fn deserializes_secondary_style_fields_with_defaults() {
    // 老 schema 不带新字段 -> 所有 Option 字段默认 None.
    let raw =
        "{\"configs\":[{\"key\":\"k\",\"label\":\"K\",\"type\":\"boolean\",\"default\":true}]}";
    let s = parse_schema(raw);
    let item = &s.configs[0];
    assert_eq!(item.description_color, None);
    assert_eq!(item.description_size, None);
    assert_eq!(item.prefix_color, None);
    assert_eq!(item.prefix_size, None);
    assert_eq!(item.suffix_color, None);
    assert_eq!(item.suffix_size, None);
    assert_eq!(item.divider_style, None);
    assert_eq!(item.divider_width, None);
    assert_eq!(item.divider_color, None);
    assert_eq!(item.actions_align, None);
}

#[test]
fn deserializes_explicit_secondary_style_fields() {
    let raw = "{\"configs\":[{\"key\":\"k\",\"label\":\"K\",\"type\":\"boolean\",\"default\":true,\"description_color\":\"#0066CC\",\"description_size\":14.0,\"prefix_color\":\"red\",\"prefix_size\":16.0,\"suffix_color\":\"green\",\"suffix_size\":12.0,\"divider_style\":\"dashed\",\"divider_width\":2.0,\"divider_color\":\"#888888\",\"actions_align\":\"left\"}]}";
    let s = parse_schema(raw);
    let item = &s.configs[0];
    assert_eq!(item.description_color.as_deref(), Some("#0066CC"));
    assert_eq!(item.description_size, Some(14.0));
    assert_eq!(item.prefix_color.as_deref(), Some("red"));
    assert_eq!(item.prefix_size, Some(16.0));
    assert_eq!(item.suffix_color.as_deref(), Some("green"));
    assert_eq!(item.suffix_size, Some(12.0));
    assert_eq!(item.divider_style.as_deref(), Some("dashed"));
    assert_eq!(item.divider_width, Some(2.0));
    assert_eq!(item.divider_color.as_deref(), Some("#888888"));
    assert_eq!(item.actions_align.as_deref(), Some("left"));
}

#[test]
fn config_group_deserializes_empty_message_explicit() {
    let raw = "{\"configs\":[],\"groups\":[{\"key\":\"empty\",\"label\":\"空组\",\"items\":[],\"empty_message\":\"该模块暂无配置项\"}]}";
    let s = parse_schema(raw);
    let g = &s.groups.as_ref().unwrap()[0];
    assert_eq!(g.empty_message.as_deref(), Some("该模块暂无配置项"));
}

#[test]
fn description_color_value_parses_hex_and_named() {
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
        .with_description("hint");
    item.description_color = Some("#0066CC".to_string());
    let c = item.description_color_value().unwrap();
    assert_eq!(c, egui::Color32::from_rgb(0x00, 0x66, 0xCC));
    item.description_color = Some("red".to_string());
    assert_eq!(
        item.description_color_value().unwrap(),
        egui::Color32::from_rgb(220, 80, 80)
    );
    item.description_color = Some("#nope".to_string());
    assert_eq!(item.description_color_value(), None);
}

#[test]
fn description_size_value_filters_non_positive() {
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    item.description_size = Some(0.0);
    assert_eq!(item.description_size_value(), None);
    item.description_size = Some(-3.0);
    assert_eq!(item.description_size_value(), None);
    item.description_size = Some(14.0);
    assert_eq!(item.description_size_value(), Some(14.0));
}

#[test]
fn divider_style_kind_resolves_known_and_falls_back_on_unknown() {
    use configen::schema::DividerStyleKind;
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    item.divider_style = Some("solid".into());
    assert_eq!(item.divider_style_kind(), DividerStyleKind::Solid);
    item.divider_style = Some("dashed".into());
    assert_eq!(item.divider_style_kind(), DividerStyleKind::Dashed);
    item.divider_style = Some("thick".into());
    assert_eq!(item.divider_style_kind(), DividerStyleKind::Thick);
    item.divider_style = Some("double".into());
    assert_eq!(item.divider_style_kind(), DividerStyleKind::Double);
    item.divider_style = Some("dotted".into());
    assert_eq!(item.divider_style_kind(), DividerStyleKind::Dotted);
    item.divider_style = Some("wiggly".into());
    assert_eq!(item.divider_style_kind(), DividerStyleKind::Solid);
    item.divider_style = None;
    assert_eq!(item.divider_style_kind(), DividerStyleKind::Solid);
}

#[test]
fn resolve_divider_width_uses_explicit_when_positive() {
    use configen::schema::{DividerStyleKind, resolve_divider_width};
    assert_eq!(
        resolve_divider_width(Some(5.0), DividerStyleKind::Solid),
        5.0
    );
    assert_eq!(resolve_divider_width(None, DividerStyleKind::Solid), 1.0);
    assert_eq!(resolve_divider_width(None, DividerStyleKind::Thick), 3.0);
    assert_eq!(resolve_divider_width(None, DividerStyleKind::Dashed), 1.0);
    // 显式给 0 / 负数 -> 视为"未配置",走 style 默认(Solid=1.0, Thick=3.0).
    assert_eq!(
        resolve_divider_width(Some(0.0), DividerStyleKind::Solid),
        1.0
    );
    assert_eq!(
        resolve_divider_width(Some(-1.0), DividerStyleKind::Thick),
        3.0
    );
}

#[test]
fn actions_align_kind_resolves_left_right_and_default() {
    use configen::schema::ActionAlignKind;
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    assert_eq!(item.actions_align_kind(), ActionAlignKind::Right);
    item.actions_align = Some("left".into());
    assert_eq!(item.actions_align_kind(), ActionAlignKind::Left);
    item.actions_align = Some("right".into());
    assert_eq!(item.actions_align_kind(), ActionAlignKind::Right);
    item.actions_align = Some("weird".into());
    assert_eq!(item.actions_align_kind(), ActionAlignKind::Right);
}

#[test]
fn accent_preset_kind_round_trip() {
    use configen::schema::{ConfigItem, ConfigType, PresetKind};
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    item.preset = Some("accented".to_string());
    let p = item.preset_kind();
    assert_eq!(p, PresetKind::Accented);
    assert_eq!(p.as_str(), "accented");
}

/// `"none"` 是 [`PresetKind::None`] 的字符串写法,也就是"没设预设".
///
/// `cli` 的字符串枚举校验把它列进「缺省值自己的写法」那一列(写 `preset: "none"`
/// 不算写错),而那一列是写死的字面量 —— 这条把它钉回 `as_str`,免得哪天改了写法,
/// 校验器开始把合法配置报成错的.
#[test]
fn preset_none_spelling_is_none() {
    use configen::schema::{ConfigItem, ConfigType, PresetKind};
    assert_eq!(PresetKind::None.as_str(), "none");
    let item =
        ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true)).with_preset("none");
    assert_eq!(item.preset_kind(), PresetKind::None);
}

#[test]
fn accent_preset_resolves_background_padding_margin() {
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
        .with_preset("accented");
    let resolved = configen::schema::resolve_item_style(&item);
    assert!(
        resolved.background.is_some(),
        "Accented preset 应提供背景色"
    );
    assert_eq!(resolved.radius, 4.0);
    assert_eq!(resolved.padding, [12, 8, 12, 8]);
    assert_eq!(resolved.margin, [6, 6]);
    assert_eq!(resolved.border_width, 0.0);
}

// ============================================================================
// v0.0.12 number/integer format 字段
// ============================================================================

#[test]
fn deserializes_format_field_explicit() {
    let raw = "{\"configs\":[{\"key\":\"k\",\"label\":\"K\",\"type\":\"integer\",\"default\":42,\"format\":\"hex\"}]}";
    let s = parse_schema(raw);
    assert_eq!(s.configs[0].format.as_deref(), Some("hex"));
}

#[test]
fn format_kind_resolves_all_known_and_falls_back_on_unknown() {
    use configen::schema::NumberFormat;
    let mut item = ConfigItem::new("k", "K", ConfigType::Integer, serde_json::json!(0));
    assert_eq!(item.format_kind(), NumberFormat::Raw, "None -> Raw");
    for (s, expected) in [
        ("raw", NumberFormat::Raw),
        ("hex", NumberFormat::Hex),
        ("bytes", NumberFormat::Bytes),
        ("si_bytes", NumberFormat::SiBytes),
        ("duration_seconds", NumberFormat::DurationSeconds),
        ("duration", NumberFormat::DurationSeconds),
        ("duration_ms", NumberFormat::DurationMs),
        ("percentage", NumberFormat::Percentage),
        ("percent", NumberFormat::Percentage),
        ("seconds", NumberFormat::Seconds),
        ("time", NumberFormat::Seconds),
    ] {
        item.format = Some(s.into());
        assert_eq!(item.format_kind(), expected, "format = {s}");
    }
    item.format = Some("bogus".into());
    assert_eq!(item.format_kind(), NumberFormat::Raw, "未知值 -> Raw");
}

#[test]
fn number_format_display_bytes_binary_units() {
    use configen::schema::{NumberFormat, number_format_display};
    // bytes: 1024^n
    assert_eq!(number_format_display(0.0, NumberFormat::Bytes), "0 B");
    assert_eq!(number_format_display(512.0, NumberFormat::Bytes), "512 B");
    assert_eq!(number_format_display(1024.0, NumberFormat::Bytes), "1 KB");
    assert_eq!(
        number_format_display(1536.0, NumberFormat::Bytes),
        "1.50 KB"
    );
    assert_eq!(
        number_format_display(1_048_576.0, NumberFormat::Bytes),
        "1 MB"
    );
    assert_eq!(
        number_format_display(5_242_880.0, NumberFormat::Bytes),
        "5 MB"
    );
    assert_eq!(
        number_format_display(1_073_741_824.0, NumberFormat::Bytes),
        "1 GB"
    );
}

#[test]
fn number_format_display_bytes_negative_value_has_single_minus() {
    use configen::schema::{NumberFormat, number_format_display};
    // 负数只该有一个符号:格式化内部已经带负号,外面不能再拼一个.
    assert_eq!(
        number_format_display(-1536.0, NumberFormat::Bytes),
        "-1.50 KB"
    );
    assert_eq!(
        number_format_display(-1_500_000.0, NumberFormat::SiBytes),
        "-1.50 MB"
    );
}

#[test]
fn number_format_display_bytes_si_units() {
    use configen::schema::{NumberFormat, number_format_display};
    // si_bytes: 1000^n
    assert_eq!(number_format_display(1000.0, NumberFormat::SiBytes), "1 KB");
    assert_eq!(
        number_format_display(1_500_000.0, NumberFormat::SiBytes),
        "1.50 MB"
    );
    assert_eq!(
        number_format_display(1_000_000_000.0, NumberFormat::SiBytes),
        "1 GB"
    );
}

#[test]
fn number_format_display_hex_handles_negative() {
    use configen::schema::{NumberFormat, number_format_display};
    assert_eq!(number_format_display(255.0, NumberFormat::Hex), "0xFF");
    assert_eq!(number_format_display(4096.0, NumberFormat::Hex), "0x1000");
    assert_eq!(number_format_display(-1.0, NumberFormat::Hex), "-0x1");
    // i64::MIN:取负会溢出,旧写法在 debug 构建里直接 panic(release 绕成自身).
    assert_eq!(
        number_format_display(-9_223_372_036_854_775_808.0, NumberFormat::Hex),
        "-0x8000000000000000"
    );
}

#[test]
fn number_format_display_duration_humanizes() {
    use configen::schema::{NumberFormat, number_format_display};
    assert_eq!(
        number_format_display(0.0, NumberFormat::DurationSeconds),
        "0s"
    );
    assert_eq!(
        number_format_display(45.0, NumberFormat::DurationSeconds),
        "45s"
    );
    assert_eq!(
        number_format_display(125.0, NumberFormat::DurationSeconds),
        "2m5s"
    );
    assert_eq!(
        number_format_display(3661.0, NumberFormat::DurationSeconds),
        "1h1m1s"
    );
    // duration_ms: 1500 ms = 1.5 s
    assert_eq!(
        number_format_display(1500.0, NumberFormat::DurationMs),
        "1.500s"
    );
    // duration_ms: <1ms 显示为 1ms (向上取整)
    assert_eq!(number_format_display(0.5, NumberFormat::DurationMs), "1ms");
}

#[test]
fn number_format_display_seconds_hms_format() {
    use configen::schema::{NumberFormat, number_format_display};
    assert_eq!(number_format_display(45.0, NumberFormat::Seconds), "0:45");
    assert_eq!(number_format_display(125.0, NumberFormat::Seconds), "2:05");
    assert_eq!(
        number_format_display(3661.0, NumberFormat::Seconds),
        "1:01:01"
    );
    assert_eq!(number_format_display(0.0, NumberFormat::Seconds), "0:00");
}

#[test]
fn number_format_display_percentage_trims() {
    use configen::schema::{NumberFormat, number_format_display};
    assert_eq!(number_format_display(50.0, NumberFormat::Percentage), "50%");
    assert_eq!(
        number_format_display(33.3, NumberFormat::Percentage),
        "33.3%"
    );
    assert_eq!(number_format_display(0.0, NumberFormat::Percentage), "0%");
    assert_eq!(
        number_format_display(100.0, NumberFormat::Percentage),
        "100%"
    );
}

#[test]
fn number_format_display_raw_strips_trailing_zeros() {
    use configen::schema::{NumberFormat, number_format_display};
    assert_eq!(number_format_display(42.0, NumberFormat::Raw), "42");
    assert_eq!(number_format_display(42.5, NumberFormat::Raw), "42.5");
    assert_eq!(
        number_format_display(42.123456789, NumberFormat::Raw),
        "42.123457"
    );
    assert_eq!(number_format_display(-3.125, NumberFormat::Raw), "-3.125");
}

// ============================================================================
// v0.0.13 show_when 字段
// ============================================================================

fn make_test_state(pairs: &[(&str, serde_json::Value)]) -> configen::state::AppState {
    let schema = default_schema();
    let mut state = configen::state::AppState::from_schema(&schema);
    for (k, v) in pairs {
        state.values_mut().insert((*k).into(), v.clone());
    }
    state
}

#[test]
fn deserializes_show_when_single_form() {
    let raw = "{\"configs\":[{\"key\":\"k\",\"label\":\"K\",\"type\":\"boolean\",\"default\":true,\"show_when\":{\"key\":\"enable_advanced\",\"equals\":true}}]}";
    let s = parse_schema(raw);
    match s.configs[0].show_when.as_ref().unwrap() {
        configen::schema::ShowWhenSpec::Single(c) => {
            assert_eq!(c.key, "enable_advanced");
            assert_eq!(c.equals, serde_json::json!(true));
        }
        _ => panic!("期望 Single 形态"),
    }
}

#[test]
fn deserializes_show_when_all_form() {
    let raw = "{\"configs\":[{\"key\":\"k\",\"label\":\"K\",\"type\":\"boolean\",\"default\":true,\"show_when\":{\"all\":[{\"key\":\"mode\",\"equals\":\"advanced\"},{\"key\":\"flag\",\"equals\":true}]}}]}";
    let s = parse_schema(raw);
    let cfg = &s.configs[0];
    match cfg.show_when.as_ref().unwrap() {
        configen::schema::ShowWhenSpec::Compound(configen::schema::ShowWhenCompound::All {
            all,
        }) => {
            assert_eq!(all.len(), 2);
            assert_eq!(all[0].key, "mode");
        }
        _ => panic!("期望 All 形态"),
    }
}

#[test]
fn deserializes_show_when_any_form() {
    let raw = "{\"configs\":[{\"key\":\"k\",\"label\":\"K\",\"type\":\"boolean\",\"default\":true,\"show_when\":{\"any\":[{\"key\":\"a\",\"equals\":1},{\"key\":\"b\",\"equals\":2}]}}]}";
    let s = parse_schema(raw);
    match s.configs[0].show_when.as_ref().unwrap() {
        configen::schema::ShowWhenSpec::Compound(configen::schema::ShowWhenCompound::Any {
            any,
        }) => {
            assert_eq!(any.len(), 2);
        }
        _ => panic!("期望 Any 形态"),
    }
}

#[test]
fn evaluate_show_when_single_truthy_and_falsy() {
    use configen::schema::{ShowWhenClause, ShowWhenSpec, evaluate_show_when};
    let spec = ShowWhenSpec::Single(ShowWhenClause {
        key: "enabled".into(),
        equals: serde_json::json!(true),
    });
    let state_true = make_test_state(&[("enabled", serde_json::json!(true))]);
    let state_false = make_test_state(&[("enabled", serde_json::json!(false))]);
    let state_missing = make_test_state(&[]);
    assert!(evaluate_show_when(Some(&spec), &state_true));
    assert!(!evaluate_show_when(Some(&spec), &state_false));
    // key 缺失 → false(default).
    assert!(!evaluate_show_when(Some(&spec), &state_missing));
}

/// `equals: 1` 与 state 里的 `1.0` 是同一个数 —— 数字控件写回的就是浮点.
///
/// `serde_json` 把整数和浮点放在 `Number` 的不同分支,直接 `Value::eq` 会判不等.
/// 于是 `show_when` 依赖某个数字字段的配置会在用户碰一下数字控件之后整块消失:
/// 值明明没变,只是换成了 `1.0` 的写法.
#[test]
fn evaluate_show_when_compares_numbers_by_value_not_spelling() {
    use configen::schema::{ShowWhenClause, ShowWhenSpec, evaluate_show_when};
    let spec = ShowWhenSpec::Single(ShowWhenClause {
        key: "mode".into(),
        equals: serde_json::json!(1),
    });
    // 控件写回的是浮点.
    let float_state = make_test_state(&[("mode", serde_json::json!(1.0))]);
    assert!(
        evaluate_show_when(Some(&spec), &float_state),
        "1 和 1.0 是同一个数,依赖它的字段不该消失"
    );

    // 反向也一样:作者写 `equals: 1.0`,state 里是默认值的整数写法.
    let float_spec = ShowWhenSpec::Single(ShowWhenClause {
        key: "mode".into(),
        equals: serde_json::json!(1.0),
    });
    let int_state = make_test_state(&[("mode", serde_json::json!(1))]);
    assert!(evaluate_show_when(Some(&float_spec), &int_state));

    // 对照组:真的不是同一个数时仍判 false.
    let other = make_test_state(&[("mode", serde_json::json!(2.0))]);
    assert!(!evaluate_show_when(Some(&spec), &other));
}

#[test]
fn evaluate_show_when_all_and_any_compounds() {
    use configen::schema::{ShowWhenClause, ShowWhenCompound, ShowWhenSpec, evaluate_show_when};
    let all = ShowWhenSpec::Compound(ShowWhenCompound::All {
        all: vec![
            ShowWhenClause {
                key: "a".into(),
                equals: serde_json::json!(1),
            },
            ShowWhenClause {
                key: "b".into(),
                equals: serde_json::json!("x"),
            },
        ],
    });
    // a=1, b=x → all true
    let state_both = make_test_state(&[("a", serde_json::json!(1)), ("b", serde_json::json!("x"))]);
    assert!(evaluate_show_when(Some(&all), &state_both));
    // a=1, b=y → all false
    let state_one = make_test_state(&[("a", serde_json::json!(1)), ("b", serde_json::json!("y"))]);
    assert!(!evaluate_show_when(Some(&all), &state_one));

    let any = ShowWhenSpec::Compound(ShowWhenCompound::Any {
        any: vec![
            ShowWhenClause {
                key: "a".into(),
                equals: serde_json::json!(1),
            },
            ShowWhenClause {
                key: "b".into(),
                equals: serde_json::json!("x"),
            },
        ],
    });
    // a=1 即使 b 不是 x → 任一满足
    let state_a = make_test_state(&[("a", serde_json::json!(1)), ("b", serde_json::json!("y"))]);
    assert!(evaluate_show_when(Some(&any), &state_a));
    // 都缺 → false
    let state_none = make_test_state(&[]);
    assert!(!evaluate_show_when(Some(&any), &state_none));
}

#[test]
fn is_visible_respects_hidden_true_overriding_show_when() {
    use configen::schema::{ShowWhenClause, ShowWhenSpec};
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    item.hidden = true;
    item.show_when = Some(ShowWhenSpec::Single(ShowWhenClause {
        key: "anything".into(),
        equals: serde_json::json!(true),
    }));
    let state = make_test_state(&[("anything", serde_json::json!(true))]);
    // hidden = true → 永远不渲染,即使 show_when 满足.
    assert!(!item.is_visible(&state));
}

#[test]
fn is_visible_uses_show_when_when_not_hidden() {
    use configen::schema::{ShowWhenClause, ShowWhenSpec};
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    item.show_when = Some(ShowWhenSpec::Single(ShowWhenClause {
        key: "enabled".into(),
        equals: serde_json::json!(true),
    }));
    let true_state = make_test_state(&[("enabled", serde_json::json!(true))]);
    let false_state = make_test_state(&[("enabled", serde_json::json!(false))]);
    assert!(item.is_visible(&true_state));
    assert!(!item.is_visible(&false_state));
}

#[test]
fn is_visible_returns_true_when_show_when_is_none_and_not_hidden() {
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    let state = make_test_state(&[]);
    assert!(item.is_visible(&state));
}

// ============================================================================
// group 级别 hidden / show_when 字段(与 ConfigItem 语义对称)
// ============================================================================

#[test]
fn group_deserializes_show_when_single_form() {
    let raw = r#"{"configs":[],"groups":[{"key":"g1","label":"G","items":[],
        "show_when":{"key":"parent","equals":true}}]}"#;
    let s = parse_schema(raw);
    let g = &s.groups.as_ref().expect("groups 应被解析")[0];
    match g.show_when.as_ref().expect("show_when 应被反序列化") {
        configen::schema::ShowWhenSpec::Single(c) => {
            assert_eq!(c.key, "parent");
            assert_eq!(c.equals, serde_json::json!(true));
        }
        _ => panic!("应是 Single 形态"),
    }
}

#[test]
fn group_is_visible_respects_hidden_true_overriding_show_when() {
    use configen::schema::{ShowWhenClause, ShowWhenSpec};
    let mut g = ConfigGroup::new("g1", "G", vec![]);
    g.hidden = true;
    g.show_when = Some(ShowWhenSpec::Single(ShowWhenClause {
        key: "anything".into(),
        equals: serde_json::json!(true),
    }));
    let state = make_test_state(&[("anything", serde_json::json!(true))]);
    // hidden=true → 永远不可见,即使 show_when 满足.
    assert!(!g.is_visible(&state));
}

#[test]
fn group_is_visible_uses_show_when_when_not_hidden() {
    use configen::schema::{ShowWhenClause, ShowWhenSpec};
    let mut g = ConfigGroup::new("g1", "G", vec![]);
    g.show_when = Some(ShowWhenSpec::Single(ShowWhenClause {
        key: "enabled".into(),
        equals: serde_json::json!(true),
    }));
    let true_state = make_test_state(&[("enabled", serde_json::json!(true))]);
    let false_state = make_test_state(&[("enabled", serde_json::json!(false))]);
    assert!(g.is_visible(&true_state));
    assert!(!g.is_visible(&false_state));
}

#[test]
fn group_is_visible_true_when_both_default() {
    let g = ConfigGroup::new("g1", "G", vec![]);
    let state = make_test_state(&[]);
    assert!(g.is_visible(&state));
}

// ============================================================================
// v0.0.14 number_widget 字段
// ============================================================================

#[test]
fn deserializes_number_widget_field_explicit() {
    let raw = "{\"configs\":[{\"key\":\"k\",\"label\":\"K\",\"type\":\"integer\",\"default\":42,\"number_widget\":\"slider\"}]}";
    let s = parse_schema(raw);
    assert_eq!(s.configs[0].number_widget.as_deref(), Some("slider"));
}

#[test]
fn number_widget_kind_resolves_all_known_and_falls_back_on_unknown() {
    use configen::schema::NumberWidget;
    let mut item = ConfigItem::new("k", "K", ConfigType::Integer, serde_json::json!(0));
    assert_eq!(
        item.number_widget_kind(),
        NumberWidget::Drag,
        "None -> Drag"
    );
    for (s, expected) in [
        ("drag", NumberWidget::Drag),
        ("slider", NumberWidget::Slider),
        ("stepper", NumberWidget::Stepper),
        ("default", NumberWidget::Drag),
        ("", NumberWidget::Drag),
    ] {
        item.number_widget = Some(s.into());
        assert_eq!(item.number_widget_kind(), expected, "number_widget = {s}");
    }
    item.number_widget = Some("circular".into());
    assert_eq!(
        item.number_widget_kind(),
        NumberWidget::Drag,
        "未知 -> Drag"
    );
}

#[test]
fn number_widget_kind_uses_default_when_field_missing() {
    use configen::schema::NumberWidget;
    let item = ConfigItem::new("k", "K", ConfigType::Integer, serde_json::json!(0));
    assert_eq!(item.number_widget_kind(), NumberWidget::Drag);
}

// ============================================================================
// v0.0.15 ItemAction confirm 字段
// ============================================================================

#[test]
fn deserializes_action_confirm_field_explicit() {
    let raw = "{\"configs\":[{\"key\":\"k\",\"label\":\"K\",\"type\":\"boolean\",\"default\":true,\"actions\":[{\"label\":\"delete\",\"commands\":[{\"command\":\"rm\"}],\"confirm\":true,\"confirm_message\":\"确认删除?\"}]}]}";
    let s = parse_schema(raw);
    let actions = s.configs[0].actions.as_ref().expect("actions 缺失");
    let action = &actions[0];
    assert!(action.confirm);
    assert_eq!(action.confirm_message.as_deref(), Some("确认删除?"));
}

#[test]
fn old_schema_without_confirm_still_works() {
    // 老 schema 完全没声明 confirm / confirm_message 字段 → 默认 false / None
    let raw = "{\"configs\":[{\"key\":\"k\",\"label\":\"K\",\"type\":\"boolean\",\"default\":true,\"actions\":[{\"label\":\"old\",\"commands\":[{\"command\":\"echo\"}]}]}]}";
    let s = parse_schema(raw);
    let actions = s.configs[0].actions.as_ref().expect("actions 缺失");
    let action = &actions[0];
    assert!(!action.confirm);
    assert_eq!(action.confirm_message, None);
}

// =============================================================================
// Phase 1 · TOML schema 解析
// =============================================================================

#[test]
fn parse_schema_with_warnings_accepts_toml_dotted_keys() {
    // TOML 的 inline-table + 普通 key 应该正常解析到 ConfigSchema;
    // 解析路径要带 .toml 扩展名才会触发 TOML dispatcher.
    let raw = r#"
title = "TOML 示例"
[output]
path = "/tmp/toml-out.json"
create_parents = true

[[configs]]
key = "feature.flag"
label = "功能开关"
type = "boolean"
default = true

[[configs]]
key = "log.level"
label = "日志级别"
type = "string_enum"
default = "info"
options = ["debug", "info", "warn", "error"]
"#;
    let path = std::path::Path::new("/tmp/whatever.toml");
    let (schema, warnings) = configen::schema::parse_schema_with_warnings(raw, Some(path));
    assert!(warnings.is_empty(), "合法 TOML 不应产生告警: {warnings:?}");
    assert_eq!(schema.title.as_deref(), Some("TOML 示例"));
    let out = schema.output.expect("output 配置缺失");
    assert_eq!(out.path.to_str().unwrap(), "/tmp/toml-out.json");
    assert!(out.create_parents);
    assert_eq!(schema.configs.len(), 2);
    assert_eq!(schema.configs[0].key, "feature.flag");
    assert_eq!(schema.configs[1].key, "log.level");
    // string_enum options 解析为 String 列表.
    let opts = schema.configs[1].options.as_ref().expect("options 缺失");
    assert_eq!(opts.len(), 4);
    assert_eq!(opts[2], "warn");
}

#[test]
fn parse_schema_with_warnings_falls_back_to_json_when_path_has_no_extension() {
    // 不带扩展名的 path 应走 JSON 解析,显式保留旧行为.
    let raw =
        r#"{"title":"json","configs":[{"key":"k","label":"K","type":"boolean","default":true}]}"#;
    let path = std::path::Path::new("/tmp/no_extension");
    let (schema, warnings) = configen::schema::parse_schema_with_warnings(raw, Some(path));
    assert!(warnings.is_empty(), "合法 JSON 应无告警");
    assert_eq!(schema.title.as_deref(), Some("json"));
    assert_eq!(schema.configs[0].key, "k");
}

/// Phase 1 集成测试:`examples/schema.example.toml` 必须能用 `parse_schema_with_warnings`
/// 解析成功(零告警),且解析结果与 `examples/schema.example.json` 等价 —
/// 任何结构差异都会让两份示例走向不同的 schema,对用户误导.
///
/// 关键点:`validate_post_save` 在 `enabled == false` 时返回 `None`,
/// 因此无论 JSON 还是 TOML,enabled=false 的 post_save 都会被归一为 None.
#[test]
fn example_schema_toml_and_json_parse_equivalent() {
    let toml_path = std::path::Path::new("examples/schema.example.toml");
    let json_path = std::path::Path::new("examples/schema.example.json");

    let toml_raw = std::fs::read_to_string(toml_path).expect("examples/schema.example.toml 缺失");
    let json_raw = std::fs::read_to_string(json_path).expect("examples/schema.example.json 缺失");

    let (toml_schema, toml_warnings) =
        configen::schema::parse_schema_with_warnings(&toml_raw, Some(toml_path));
    let (json_schema, json_warnings) =
        configen::schema::parse_schema_with_warnings(&json_raw, Some(json_path));

    assert!(
        toml_warnings.is_empty(),
        "examples/schema.example.toml 解析应零告警,实际: {toml_warnings:?}"
    );
    assert!(
        json_warnings.is_empty(),
        "examples/schema.example.json 解析应零告警,实际: {json_warnings:?}"
    );

    // === 顶层字段对齐 ===
    assert_eq!(toml_schema.title, json_schema.title);
    assert_eq!(toml_schema.theme, json_schema.theme);
    assert_eq!(toml_schema.window, json_schema.window);
    // examples/schema.example.toml 现在承担 Phase 2 的"output-toml 演示"职责,
    // 与 JSON 版的 output (Json + .json path) 故意不同.此处只比较其余字段.
    let toml_out = toml_schema.output.as_ref().expect("toml output");
    let json_out = json_schema.output.as_ref().expect("json output");
    assert_eq!(toml_out.create_parents, json_out.create_parents);
    assert_eq!(toml_out.save_mode, json_out.save_mode);
    assert_eq!(
        toml_out.auto_save_interval_ms,
        json_out.auto_save_interval_ms
    );
    assert_eq!(toml_out.reload_policy, json_out.reload_policy);
    // 演示 TOML 输出:format 与 path 故意不一致.
    assert_eq!(toml_out.format, configen::schema::OutputFormat::Toml);
    assert_eq!(json_out.format, configen::schema::OutputFormat::Json);
    assert!(toml_out.path.to_string_lossy().ends_with(".toml"));
    assert!(json_out.path.to_string_lossy().ends_with(".json"));
    assert_eq!(toml_schema.font, json_schema.font);
    assert_eq!(toml_schema.ui, json_schema.ui);
    assert_eq!(
        toml_schema.repaint_interval_ms,
        json_schema.repaint_interval_ms
    );
    // post_save:enabled=false 时两边都归一为 None,与 `validate_post_save` 行为一致.
    assert_eq!(
        toml_schema.post_save.is_some(),
        json_schema.post_save.is_some()
    );
    // profiles 是主参考里的「第五块」;两边都写同一组开发/生产预设.
    assert_eq!(
        toml_schema.profiles, json_schema.profiles,
        "examples/schema.example.toml 与 .json 的 profiles 不一致"
    );

    // === configs 字段集对齐 ===
    assert_eq!(
        toml_schema.configs.len(),
        json_schema.configs.len(),
        "configs 数量不一致"
    );
    let toml_keys: std::collections::BTreeSet<&str> =
        toml_schema.configs.iter().map(|c| c.key.as_str()).collect();
    let json_keys: std::collections::BTreeSet<&str> =
        json_schema.configs.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(toml_keys, json_keys, "configs key 集合不一致");

    // === groups 字段集对齐 ===
    let t_groups = toml_schema.groups.as_ref().expect("groups 必须存在");
    let j_groups = json_schema.groups.as_ref().expect("groups 必须存在");
    assert_eq!(t_groups.len(), j_groups.len(), "groups 数量不一致");
    let t_gkeys: std::collections::BTreeSet<&str> =
        t_groups.iter().map(|g| g.key.as_str()).collect();
    let j_gkeys: std::collections::BTreeSet<&str> =
        j_groups.iter().map(|g| g.key.as_str()).collect();
    assert_eq!(t_gkeys, j_gkeys, "groups key 集合不一致");
}

/// 单元测试:TOML 的 [post_save] + [[post_save.commands]] 嵌套结构能正确解析.
#[test]
fn toml_post_save_with_commands_parses() {
    let raw = r#"
[post_save]
enabled = true
timeout_ms = 30000
stop_on_error = false

[[post_save.commands]]
command = "echo"
args = ["hi", "${output_path}"]

[[post_save.commands]]
command = "/bin/sh"
shell = false
"#;
    let path = std::path::Path::new("/tmp/x.toml");
    let (schema, warnings) = configen::schema::parse_schema_with_warnings(raw, Some(path));
    assert!(
        warnings.is_empty(),
        "post_save toml 应零告警,实际 {warnings:?}"
    );
    let ps = schema
        .post_save
        .expect("[post_save] 应产生 Some(PostSaveConfig)");
    assert!(ps.enabled);
    assert_eq!(ps.timeout_ms, Some(30000));
    assert!(!ps.stop_on_error);
    assert_eq!(ps.commands.len(), 2);
    assert_eq!(ps.commands[0].command, "echo");
    assert_eq!(ps.commands[0].args, vec!["hi", "${output_path}"]);
    assert_eq!(ps.commands[1].command, "/bin/sh");
    assert!(!ps.commands[1].shell);
}

// =============================================================================
// OutputFormat enum 字段反序列化(Phase 2)
// =============================================================================

/// JSON schema 写明 format="toml" → 反序列化后 cfg.format == Toml.
#[test]
fn output_format_field_parses_from_json_schema() {
    let raw = r#"{"output":{"path":"x.toml","format":"toml"},"configs":[]}"#;
    let s = parse_schema(raw);
    let cfg = s.output.expect("output");
    assert_eq!(cfg.format, configen::schema::OutputFormat::Toml);
}

/// TOML schema 写 `[output]\nformat = "toml"` → 反序列化同上.
#[test]
fn output_format_field_parses_from_toml_schema() {
    let raw = "output = { path = \"x.toml\", format = \"toml\" }\nconfigs = []\n";
    let (s, _) = parse_schema_with_warnings(raw, Some(std::path::Path::new("s.toml")));
    let cfg = s.output.expect("output");
    assert_eq!(cfg.format, configen::schema::OutputFormat::Toml);
}

/// 旧 schema 没 format 字段 → cfg.format 默认 Json,与历史行为一致.
#[test]
fn output_format_field_defaults_to_json_when_missing() {
    let raw = r#"{"output":{"path":"x.json"},"configs":[]}"#;
    let s = parse_schema(raw);
    let cfg = s.output.expect("output");
    assert_eq!(cfg.format, configen::schema::OutputFormat::Json);
}

/// ValidateOutput 透传 format 不做归一化(enum Copy,无需展开).
#[test]
fn validate_output_preserves_format_field() {
    let raw = r#"{"output":{"path":"x.toml","format":"toml"},"configs":[]}"#;
    let s = parse_schema(raw);
    let v = validate_output(s.output);
    assert_eq!(v.unwrap().format, configen::schema::OutputFormat::Toml);
}

#[test]
fn output_format_path_mismatch_warns_without_changing_format() {
    use configen::schema::{OutputFormat, SchemaLoadWarningKind};
    let (toml_schema, toml_warnings) = parse_schema_with_warnings(
        r#"{"output":{"path":"out.json","format":"toml"},"configs":[]}"#,
        Some(std::path::Path::new("schema.json")),
    );
    assert_eq!(toml_schema.output.unwrap().format, OutputFormat::Toml);
    assert_eq!(toml_warnings.len(), 1);
    assert_eq!(
        toml_warnings[0].kind,
        SchemaLoadWarningKind::FormatPathMismatch
    );

    let (json_schema, json_warnings) = parse_schema_with_warnings(
        "output = { path = \"out.toml\", format = \"json\" }\nconfigs = []\n",
        Some(std::path::Path::new("schema.toml")),
    );
    assert_eq!(json_schema.output.unwrap().format, OutputFormat::Json);
    assert_eq!(
        json_warnings[0].kind,
        SchemaLoadWarningKind::FormatPathMismatch
    );
}

#[test]
fn output_format_matching_or_unknown_extension_has_no_warning() {
    for raw in [
        r#"{"output":{"path":"out.json","format":"json"},"configs":[]}"#,
        r#"{"output":{"path":"out.toml","format":"toml"},"configs":[]}"#,
        r#"{"output":{"path":"out.conf","format":"toml"},"configs":[]}"#,
        r#"{"output":{"path":"out","format":"json"},"configs":[]}"#,
    ] {
        let (_, warnings) =
            parse_schema_with_warnings(raw, Some(std::path::Path::new("schema.json")));
        assert!(warnings.is_empty(), "不应告警: {raw}: {warnings:?}");
    }
}

#[test]
fn output_format_display_and_as_str_are_stable_lowercase() {
    use configen::schema::OutputFormat;
    for (format, expected) in [(OutputFormat::Json, "json"), (OutputFormat::Toml, "toml")] {
        assert_eq!(format.as_str(), expected);
        assert_eq!(format.to_string(), expected);
    }
}

#[test]
fn output_format_unknown_value_is_parse_warning() {
    use configen::schema::SchemaLoadWarningKind;
    let (_, warnings) = parse_schema_with_warnings(
        r#"{"output":{"path":"out.conf","format":"yaml"},"configs":[]}"#,
        Some(std::path::Path::new("schema.json")),
    );
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].kind, SchemaLoadWarningKind::Parse);
}

// =============================================================================
// Gallery 示例:examples/ 下所有"画廊 / 场景"示例必须能用
// parse_schema_with_warnings 解析成功(零告警).
//
// 这一组测试是"防腐":任何人删了字段 / 改了解析逻辑 / 改了类型签名,
// 都能在这组测试里立刻发现,而不是等到用户自己跑 example 才报错.
//
// 范围:任何 examples/schema.<topic>.{toml,json} 都视为画廊成员(除了
// 锁定的 schema.example.{json,toml},它们另有 default_schema_configs_match_example
// 和 example_schema_toml_and_json_parse_equivalent 守护).
// =============================================================================

fn parse_gallery(path: &str) -> (ConfigSchema, Vec<configen::schema::SchemaLoadWarning>) {
    use std::path::Path;
    let raw = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("读取 {path} 失败: {e}"));
    let p = Path::new(path);
    configen::schema::parse_schema_with_warnings(&raw, Some(p))
}

#[test]
fn gallery_style_gallery_toml_parses_without_warnings() {
    // 合并了原 theme-gallery.toml + spacing-demo.{json,toml} + motion-demo.{json,toml}.
    let (schema, warnings) = parse_gallery("examples/schema.style-gallery.toml");
    assert!(
        warnings.is_empty(),
        "schema.style-gallery.toml 解析应零告警,实际: {warnings:?}"
    );
    // 顶层 token:spacing_scale = "xl" 必须被反序列化.
    assert_eq!(
        schema.spacing_scale.as_deref(),
        Some("xl"),
        "spacing_scale 字段应原样保留 \"xl\""
    );
    // 顶层 token:motion = { hover_ms = 500, easing = "ease_out" }(hover_ms 提到
    // 500 ms 让 demo 里的 hover 过渡肉眼可见,与 examples/schema.style-gallery.toml 同步).
    let m = schema.motion.as_ref().expect("motion 字段应被反序列化");
    assert_eq!(m.hover_ms, Some(500));
    assert_eq!(m.easing.as_deref(), Some("ease_out"));
    assert!(m.has_hover_animation());
    // 至少 1 个 group;至少 1 个 item 演示 hover_background / emphasis / accent /
    // divider / preset 这五类样式字段.
    assert!(
        schema.groups.as_ref().is_some_and(|g| !g.is_empty()),
        "style-gallery 应至少有一个 group"
    );
    let all_items: Vec<_> = schema
        .groups
        .as_ref()
        .map(|gs| gs.iter().flat_map(|g| g.items.iter()).collect::<Vec<_>>())
        .unwrap_or_default();
    assert!(
        all_items
            .iter()
            .any(|c| c.hover_background.is_some() || c.hover_border_color.is_some()),
        "应至少 1 个 item 演示 hover_background / hover_border_color"
    );
    assert!(
        all_items.iter().any(|c| c.emphasis.is_some()),
        "应至少 1 个 item 演示 emphasis"
    );
    assert!(
        all_items.iter().any(|c| c.accent.is_some()),
        "应至少 1 个 item 演示 accent"
    );
    assert!(
        all_items
            .iter()
            .any(|c| c.divider_style.is_some() || c.divider.is_some()),
        "应至少 1 个 item 演示 divider / divider_style"
    );
    assert!(
        all_items.iter().any(|c| c.preset.is_some()),
        "应至少 1 个 item 演示 preset"
    );
}

#[test]
fn gallery_actions_gallery_toml_parses_without_warnings() {
    let (schema, warnings) = parse_gallery("examples/schema.actions-gallery.toml");
    assert!(
        warnings.is_empty(),
        "schema.actions-gallery.toml 解析应零告警,实际: {warnings:?}"
    );
    // actions 画廊的所有演示项都放在 group.items 里(顶层 configs 允许为空).
    assert!(
        schema
            .groups
            .as_ref()
            .map(|g| !g.is_empty())
            .unwrap_or(false),
        "schema.actions-gallery.toml 应至少有一个 group"
    );
    // actions 画廊的核心:至少 3 个不同 key 上挂 actions(顶层 + group.items 都算).
    let top_with_actions = schema
        .configs
        .iter()
        .filter(|item| item.actions.as_ref().is_some_and(|a| !a.is_empty()))
        .count();
    let group_with_actions = schema
        .groups
        .as_ref()
        .map(|gs| {
            gs.iter()
                .flat_map(|g| g.items.iter())
                .filter(|item| item.actions.as_ref().is_some_and(|a| !a.is_empty()))
                .count()
        })
        .unwrap_or(0);
    let with_actions = top_with_actions + group_with_actions;
    assert!(
        with_actions >= 3,
        "actions-gallery 应演示至少 3 个带 actions 的字段,实际 {with_actions} (top={top_with_actions}, group_items={group_with_actions})"
    );
}

#[test]
fn gallery_actions_unified_toml_parses_without_warnings() {
    let (schema, warnings) = parse_gallery("examples/schema.actions-unified.toml");
    assert!(
        warnings.is_empty(),
        "schema.actions-unified.toml 解析应零告警,实际: {warnings:?}"
    );

    let book = schema
        .actions
        .as_ref()
        .expect("统一 Action 表画廊应产出 action 注册表");

    // ── 三种触发时机都应有样例(save / click;load 不在画廊里,它还没派发)──
    assert!(
        book.specs_for(ActionTrigger::Save).len() >= 2,
        "应有 save 触发样例(新写法 sync_after_save + 旧写法 post_save)"
    );
    assert!(
        !book.specs_for(ActionTrigger::Click).is_empty(),
        "应有 click 触发样例"
    );
    // 旧写法被翻译进同一本注册表,且名字固定 `post_save`(保证 origin 逐字不变).
    assert!(
        book.contains_key("post_save"),
        "旧 [post_save] 也应登记进统一注册表"
    );

    // ── click action 必须降级成真的按钮,挂在正确的字段上 ──
    let env_name = schema
        .all_items()
        .into_iter()
        .find(|i| i.key == "env_name")
        .expect("env_name 字段应存在");
    let buttons = env_name
        .actions
        .as_ref()
        .expect("env_name 应渲染出按钮(3 个 DSL click action)");
    assert_eq!(buttons.len(), 3, "env_name 应有 3 个 DSL 按钮");
    // DSL 按钮之间按 action 名字典序:audit < refresh_env < switch_env.
    assert_eq!(
        buttons.iter().map(|b| b.label.as_str()).collect::<Vec<_>>(),
        vec!["审计", "刷新", "切换"],
        "同字段 DSL 按钮按表名字典序排列"
    );

    // ── 混用组的旧写法按钮排在新写法之前 ──
    let mixed = schema
        .all_items()
        .into_iter()
        .find(|i| i.key == "mixed_demo")
        .expect("mixed_demo 字段应存在");
    assert_eq!(
        mixed
            .actions
            .as_ref()
            .map(|a| a.iter().map(|b| b.label.as_str()).collect::<Vec<_>>()),
        Some(vec!["旧写法按钮", "新写法按钮"]),
        "旧写法按钮先占位,DSL 按钮追加在后"
    );

    // ── 画廊要真的把新能力摆出来,否则文档会与示例脱节 ──
    let sync_to = &book["sync_to"];
    assert_eq!(
        sync_to.policy.cwd.as_deref(),
        Some(std::path::Path::new("${item_value}"))
    );
    assert_eq!(
        sync_to.policy.env.get("SYNC_ROOT").map(String::as_str),
        Some("${item_value}")
    );
    assert_eq!(sync_to.policy.timeout_ms, Some(60000));

    let copy_note = &book["copy_note"];
    assert_eq!(copy_note.policy.stdin.as_deref(), Some("${item_value}"));

    let ping = &book["ping"];
    let retry = ping.policy.retry.as_ref().expect("整批 retry 应被解析");
    assert_eq!(retry.attempts, 3);
    assert_eq!(retry.backoff, RetryBackoff::Exponential);
    assert_eq!(
        ping.commands[1].retry.as_ref().map(|r| r.attempts),
        Some(5),
        "单条 retry 覆盖整批"
    );

    let probe = &book["probe"];
    assert!(probe.policy.parallel, "parallel 应被解析");
    assert!(
        probe.commands.iter().any(|c| c.when.is_some()),
        "应有单条 when"
    );

    let rsync = &book["rsync_out"];
    assert_eq!(
        rsync.serial_key().as_deref(),
        Some("echo rsync -a ${output_path} ${item_value}:/backup/"),
        "serial 命令应产出 worker key"
    );

    let build = &book["build"];
    assert!(build.policy.stop_on_error);
    assert_eq!(
        build.commands[1].timeout_ms,
        Some(5000),
        "单条 timeout 覆盖整批"
    );
    assert_eq!(build.commands[0].timeout_ms, Some(30000), "整批超时");

    let audit = &book["audit"];
    let when = audit.policy.when.as_ref().expect("整批 when 应被解析");
    assert!(when.file_exists.is_some());
    assert_eq!(when.any.as_ref().map(Vec::len), Some(2));
    assert!(when.not.is_some());

    let deploy = &book["deploy"];
    assert!(deploy.confirm);
    assert!(deploy.policy.when.is_some(), "state 子句");

    let sync_after_save = &book["sync_after_save"];
    assert!(
        sync_after_save.blocking.is_some(),
        "blocking 子表存在即生效"
    );

    // ── 画廊要覆盖占位符全表:命令里出现 CONTEXT_TOKENS 的每一个 ──
    let dump = &book["dump_context"];
    let dump_cmd = &dump.commands[0].shell.command;
    for token in configen::schema::CONTEXT_TOKENS {
        assert!(
            dump_cmd.contains(&format!("${{{token}}}")),
            "占位符画廊缺少 ${{{token}}}"
        );
    }
}

#[test]
fn gallery_scenario_gallery_toml_parses_without_warnings() {
    // 合并了原 cli.{json,toml} + dev-server.toml.
    let (schema, warnings) = parse_gallery("examples/schema.scenario-gallery.toml");
    assert!(
        warnings.is_empty(),
        "schema.scenario-gallery.toml 解析应零告警,实际: {warnings:?}"
    );
    // 至少 2 个 group(cli_tool + dev_server).
    assert!(
        schema.groups.as_ref().is_some_and(|g| g.len() >= 2),
        "scenario-gallery 应至少有 2 个 group (cli_tool + dev_server)"
    );
    // 至少 1 个 item 演示 post_save 顶层字段(由 group.items 内 actions 替代 CLI 场景的
    // post_save 后,scenario-gallery 的 post_save 仅由 dev_server 演示).
    // 注:[post_save].enabled = false 时 validate_post_save 会把它规范化为 None
    // (这是设计意图:disabled 的 post_save 在运行时无效果).所以这里不强断言 is_some(),
    // 而是通过 [[post_save.commands]] 在解析时被读到、零告警来验证 schema 是有效的.
    // 不再断言 post_save.is_some() — 由 validate_post_save 在 enabled=false 时丢弃,
    // 这是正确的安全语义.我们已用零 warnings 验证 [post_save] 块解析无误.
    // 至少 1 个 item 演示 show_when(原 dev-server 的核心).
    let all_items: Vec<_> = schema
        .groups
        .as_ref()
        .map(|gs| gs.iter().flat_map(|g| g.items.iter()).collect::<Vec<_>>())
        .unwrap_or_default();
    assert!(
        all_items.iter().any(|c| c.show_when.is_some()),
        "scenario-gallery 应至少 1 个 item 演示 show_when"
    );
}

// ============================================================================
// output_format_path_warning — 此前 0 测试覆盖.补 3 个 case:
// mismatch(json 配 .toml)、mismatch(toml 配 .json)、match(无 warning).
// ============================================================================

#[test]
fn output_format_path_warning_detects_json_format_with_toml_extension() {
    use configen::schema::{OutputConfig, OutputFormat, output_format_path_warning};
    let cfg = OutputConfig {
        path: std::path::PathBuf::from("/tmp/out.toml"),
        create_parents: true,
        save_mode: Default::default(),
        auto_save_interval_ms: None,
        reload_policy: Default::default(),
        format: OutputFormat::Json,
        history: false,
        history_limit: 20,
    };
    let warning = output_format_path_warning(&cfg);
    assert!(
        warning.is_some(),
        "format=Json + .toml 扩展名应产生 warning"
    );
    let s = warning.unwrap().render(configen::i18n::Lang::Zh);
    assert!(s.contains("JSON"), "warning 应提到 JSON: {s}");
    assert!(s.contains(".toml"), "warning 应提到 .toml 扩展名: {s}");
}

#[test]
fn output_format_path_warning_detects_toml_format_with_json_extension() {
    use configen::schema::{OutputConfig, OutputFormat, output_format_path_warning};
    let cfg = OutputConfig {
        path: std::path::PathBuf::from("/tmp/out.json"),
        create_parents: true,
        save_mode: Default::default(),
        auto_save_interval_ms: None,
        reload_policy: Default::default(),
        format: OutputFormat::Toml,
        history: false,
        history_limit: 20,
    };
    let warning = output_format_path_warning(&cfg);
    assert!(
        warning.is_some(),
        "format=Toml + .json 扩展名应产生 warning"
    );
    let s = warning.unwrap().render(configen::i18n::Lang::Zh);
    assert!(s.contains("TOML"), "warning 应提到 TOML: {s}");
    assert!(s.contains(".json"), "warning 应提到 .json 扩展名: {s}");
}

#[test]
fn output_format_path_warning_returns_none_when_extension_matches_format() {
    use configen::schema::{OutputConfig, OutputFormat, output_format_path_warning};
    let cfg = OutputConfig {
        path: std::path::PathBuf::from("/tmp/out.json"),
        create_parents: true,
        save_mode: Default::default(),
        auto_save_interval_ms: None,
        reload_policy: Default::default(),
        format: OutputFormat::Json,
        history: false,
        history_limit: 20,
    };
    assert!(
        output_format_path_warning(&cfg).is_none(),
        "format=Json + .json 扩展名应无 warning"
    );
}

#[test]
fn output_format_path_warning_returns_none_when_path_has_no_extension() {
    use configen::schema::{OutputConfig, OutputFormat, output_format_path_warning};
    let cfg = OutputConfig {
        path: std::path::PathBuf::from("/tmp/out"),
        create_parents: true,
        save_mode: Default::default(),
        auto_save_interval_ms: None,
        reload_policy: Default::default(),
        format: OutputFormat::Json,
        history: false,
        history_limit: 20,
    };
    assert!(
        output_format_path_warning(&cfg).is_none(),
        "无扩展名不应触发 warning(无扩展名视为合法,format 仍按配置生效)"
    );
}

// =============================================================================
// Regression: TOML schema 重载必须生效
// -----------------------------------------------------------------------------
// 旧 reload 路径 (app/mod.rs::reload_schema_from_disk 和
// check_schema_reload_all_sessions) 调用无 path 的 parse_schema(raw),
// 永远按 JSON 解析 → TOML schema 被静默退化为 default_schema(),
// 用户看不到任何错误, 只看到 UI 不更新.
//
// 本测试模拟修复后的 reload 路径: 必须显式传 Some(&toml_path),
// parse_schema_with_warnings 才会按 .toml 扩展名走 TOML 分派.
// 同时验证旧 parse_schema(raw) 路径对 TOML 文档不可用 — 防止有人误用.
#[test]
fn reload_via_toml_path_returns_real_toml_schema_not_default() {
    let dir = tempfile::tempdir().expect("tempdir");
    let toml_path = dir.path().join("schema.toml");
    let toml_src = r#"title = "TOML 重载测试"

[output]
path = "/tmp/out.json"
format = "json"

[[configs]]
key = "demo"
label = "Demo"
type = "boolean"
default = true
"#;
    std::fs::write(&toml_path, toml_src).expect("write toml");

    // 修复后路径: 模拟 app/mod.rs:593 已修复成传 Some(&path) 的行为.
    let raw = std::fs::read_to_string(&toml_path).expect("read toml");
    let (schema, warnings) = parse_schema_with_warnings(&raw, Some(&toml_path));
    assert!(
        warnings.is_empty(),
        "TOML 解析不应产生告警,实际: {warnings:?}"
    );
    assert_eq!(schema.title.as_deref(), Some("TOML 重载测试"));
    assert_eq!(schema.configs.len(), 1);
    assert_eq!(schema.configs[0].key, "demo");

    // 反向断言: 旧 parse_schema(raw) (path=None) 对这份 TOML 文档必然解析失败,
    // 退回 default_schema().这是 bug 的根因,留作防御性注释,防止误用.
    let bad = parse_schema(&raw);
    assert_ne!(
        bad.title.as_deref(),
        Some("TOML 重载测试"),
        "parse_schema(raw) 不传 path 时 TOML 必然被当 JSON 解析失败退回 default; \
         任何把 reload 路径换回 parse_schema(&raw) 的改动会触发这条断言"
    );
}

#[test]
fn reload_via_toml_path_handles_dotted_keys_and_array_of_tables() {
    // 复盖 examples/schema.example.toml 的真实结构: [[groups]] 嵌套 + 顶层字段
    // + [post_save] 三种 TOML 特性同时出现. 修复后必须零告警.
    let dir = tempfile::tempdir().expect("tempdir");
    let toml_path = dir.path().join("schema.toml");
    let toml_src = r#"title = "复杂 TOML"

[output]
path = "/tmp/x.json"
format = "json"

[[configs]]
key = "a.b"
label = "AB"
type = "integer"
default = 1

[[groups]]
key = "g1"
label = "G1"
default_open = true
items = [
  { key = "g1.x", label = "GX", type = "string", default = "v" }
]
"#;
    std::fs::write(&toml_path, toml_src).expect("write toml");

    let raw = std::fs::read_to_string(&toml_path).expect("read toml");
    let (schema, warnings) = parse_schema_with_warnings(&raw, Some(&toml_path));
    assert!(
        warnings.is_empty(),
        "复杂 TOML 解析应零告警,实际: {warnings:?}"
    );
    assert_eq!(schema.title.as_deref(), Some("复杂 TOML"));
    assert_eq!(schema.configs.len(), 1);
    assert_eq!(schema.configs[0].key, "a.b");
    let groups = schema.groups.as_ref().expect("groups 应被解析");
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].key, "g1");
    assert_eq!(groups[0].items.len(), 1);
    assert_eq!(groups[0].items[0].key, "g1.x");
}

// =============================================================================
// section_order:解析阶段从 raw 文本扫描顶层 configs / groups 相对出现顺序
// =============================================================================

#[test]
fn section_order_populated_for_toml_with_groups_before_configs() {
    // 模拟用户的实际痛点例:experimental_block group 在前,enable_experimental
    // config 在后 —— 期望 section_order 还原源序.
    let toml_src = r#"
[[groups]]
key = "experimental_block"
label = "实验性功能区"
items = [
  { key = "experimental_block.timeout_ms", label = "超时", type = "integer", default = 5000 }
]

[[configs]]
key = "enable_experimental"
label = "启用实验性功能"
type = "boolean"
default = false
"#;
    let (schema, _warn) =
        parse_schema_with_warnings(toml_src, Some(std::path::Path::new("s.toml")));
    let order = schema
        .section_order
        .as_ref()
        .expect("toml 应得到 section_order");
    assert_eq!(order.len(), 2);
    assert!(matches!(&order[0], SectionKind::Group(k) if k == "experimental_block"));
    assert!(matches!(&order[1], SectionKind::Config(k) if k == "enable_experimental"));
}

#[test]
fn section_order_populated_for_json_with_groups_before_configs() {
    // JSON 顶层 object key 顺序由 preserve_order 保留.
    let json_raw = r#"{
        "groups": [
            {"key": "g1", "label": "G1", "items": []}
        ],
        "configs": [
            {"key": "c1", "label": "C1", "type": "boolean", "default": false}
        ]
    }"#;
    let (schema, _warn) = parse_schema_with_warnings(json_raw, None);
    let order = schema
        .section_order
        .as_ref()
        .expect("json 应得到 section_order");
    assert_eq!(order.len(), 2);
    assert!(matches!(order[0], SectionKind::Group(ref k) if k == "g1"));
    assert!(matches!(order[1], SectionKind::Config(ref k) if k == "c1"));
}

#[test]
fn section_order_none_for_default_schema() {
    // default_schema() 不走 parse,必须保留 None 让渲染走 legacy 3 阶段.
    let s = default_schema();
    assert!(s.section_order.is_none());
}

#[test]
fn section_order_dedup_drops_top_config_when_key_in_group_items() {
    // 顶层 configs 有 key="x" 同时 group.items 也有 key="x":
    // group.items 赢,SectionKind::Config("x") 被丢弃.
    let toml_src = r#"
[[groups]]
key = "g1"
label = "G1"
items = [
  { key = "x", label = "X-in-group", type = "string", default = "from-group" }
]

[[configs]]
key = "x"
label = "X-top"
type = "string"
default = "from-top"
"#;
    let (schema, _warn) =
        parse_schema_with_warnings(toml_src, Some(std::path::Path::new("s.toml")));
    let order = schema
        .section_order
        .as_ref()
        .expect("toml 应得到 section_order");
    // 不应含 SectionKind::Config("x"),只含 SectionKind::Group("g1")
    assert_eq!(order.len(), 1);
    assert!(matches!(&order[0], SectionKind::Group(k) if k == "g1"));
    // 反向断言:确实没有 SectionKind::Config("x")
    assert!(
        !order
            .iter()
            .any(|s| matches!(s, SectionKind::Config(k) if k == "x"))
    );
}

#[test]
fn section_order_drops_keys_dropped_by_validate_item() {
    // 顶层 config 通过 serde 但被 validate_item 拒绝(min > max):
    // 该 item 被 drop → section_order 不应再引用该 key.
    let toml_src = r#"
[[configs]]
key = "valid_a"
label = "A"
type = "boolean"
default = false

[[configs]]
key = "bad_range"
label = "B"
type = "integer"
default = 5
min = 100
max = 10
# min > max → validate_item 拒绝 → drop

[[groups]]
key = "g1"
label = "G1"
items = []
"#;
    let (schema, _warn) =
        parse_schema_with_warnings(toml_src, Some(std::path::Path::new("s.toml")));
    assert_eq!(schema.configs.len(), 1);
    assert_eq!(schema.configs[0].key, "valid_a");
    let order = schema
        .section_order
        .as_ref()
        .expect("toml 应得到 section_order");
    assert_eq!(order.len(), 2);
    assert!(matches!(&order[0], SectionKind::Config(k) if k == "valid_a"));
    assert!(matches!(&order[1], SectionKind::Group(k) if k == "g1"));
}

#[test]
fn section_order_empty_returns_none() {
    // raw 完全不含 configs / groups 顶层 key → None(空 schema 无意义走
    // source order;渲染走 legacy fallback 即可).
    let raw = r#"{"title": "Empty"}"#;
    let (schema, _warn) = parse_schema_with_warnings(raw, None);
    assert!(schema.section_order.is_none());
}

// =============================================================================
// type: "color" 控件
// =============================================================================

fn parse_color_item(extra: &str) -> ConfigItem {
    let raw = format!(
        r##"{{"configs":[{{"key":"accent","label":"强调色","type":"color","default":"#4A90E2"{extra}}}]}}"##
    );
    parse_schema(&raw).configs.remove(0)
}

#[test]
fn color_item_is_parsed_with_alpha_off_by_default() {
    let item = parse_color_item("");
    assert_eq!(item.r#type, ConfigType::Color);
    assert!(
        !item.color_alpha_enabled(),
        "未写 alpha 时必须是 false —— 否则存量 schema 的落盘值会从 6 位变 8 位"
    );
}

#[test]
fn color_item_reads_alpha_flag() {
    assert!(parse_color_item(r#","alpha":true"#).color_alpha_enabled());
    assert!(!parse_color_item(r#","alpha":false"#).color_alpha_enabled());
}

#[test]
fn color_default_is_preserved_verbatim_not_normalized() {
    // default 原样进 state:只有用户真的动了控件才落盘规范化值.
    // 加载期改写会让"打开一次程序,output 就被重写一遍".
    let named_raw = r##"{"configs":[
        {"key":"accent","label":"强调色","type":"color","default":"red"}
    ]}"##;
    let named = &parse_schema(named_raw).configs[0];
    assert_eq!(
        named.effective_default_value(),
        serde_json::json!("red"),
        "颜色名不该在加载期被改写成 #DC5050"
    );
}

#[test]
fn color_default_accepts_hex_and_named_forms() {
    for good in ["#4A90E2", "abc", "#abc", "red", "#4A90E280"] {
        let item = ConfigItem::new("k", "K", ConfigType::Color, serde_json::json!(good));
        assert!(validate_item(&item).is_ok(), "{good} 是合法颜色,不该被拒");
    }
}

#[test]
fn color_default_rejects_unparseable_value() {
    for bad in ["#4A90E", "紫红色", "", "not-a-color"] {
        let item = ConfigItem::new("k", "K", ConfigType::Color, serde_json::json!(bad));
        assert_eq!(
            validate_item(&item),
            Err(ValidationError::InvalidColorDefault {
                value: serde_json::json!(bad).to_string()
            }),
            "{bad} 不是合法颜色,必须报 InvalidColorDefault"
        );
    }
}

#[test]
fn color_default_rejects_non_string() {
    // default 写成数字时必须报错:render_color 只读 as_str,数字会静默退化成黑色.
    let item = ConfigItem::new("k", "K", ConfigType::Color, serde_json::json!(255));
    assert!(matches!(
        validate_item(&item),
        Err(ValidationError::InvalidColorDefault { .. })
    ));
}

#[test]
fn color_item_survives_schema_roundtrip() {
    // alpha 字段必须能序列化回去,否则 validate / manifest 往返会丢配置.
    let item =
        ConfigItem::new("k", "K", ConfigType::Color, serde_json::json!("#4A90E2")).with_alpha(true);
    let json = serde_json::to_string(&item).expect("serialize");
    let back: ConfigItem = serde_json::from_str(&json).expect("deserialize");
    assert!(back.color_alpha_enabled());
    assert_eq!(back.r#type, ConfigType::Color);
}

// =============================================================================
// type: "path" 控件
// =============================================================================

#[test]
fn path_kind_defaults_to_file() {
    let item = ConfigItem::new("p", "P", ConfigType::Path, serde_json::json!(""));
    assert_eq!(item.path_kind_value(), configen::schema::PathKind::File);
}

#[test]
fn path_kind_accepts_documented_spellings_and_aliases() {
    use configen::schema::PathKind;
    for (raw, want) in [
        ("file", PathKind::File),
        ("FILE", PathKind::File),
        ("directory", PathKind::Directory),
        ("dir", PathKind::Directory),
        ("folder", PathKind::Directory),
        ("save_file", PathKind::SaveFile),
        ("save", PathKind::SaveFile),
        // 非法值静默回退 file,而不是丢字段 —— 与其它 *_kind 的宽容策略一致.
        ("nonsense", PathKind::File),
    ] {
        let item =
            ConfigItem::new("p", "P", ConfigType::Path, serde_json::json!("")).with_path_kind(raw);
        assert_eq!(item.path_kind_value(), want, "path_kind={raw:?}");
    }
}

#[test]
fn path_filter_splits_trims_and_strips_dots() {
    let item = ConfigItem::new("p", "P", ConfigType::Path, serde_json::json!(""))
        .with_path_filter(" .json , toml,, .PNG ");
    assert_eq!(item.path_filter_exts(), vec!["json", "toml", "png"]);
}

#[test]
fn path_filter_empty_yields_no_extensions() {
    let bare = ConfigItem::new("p", "P", ConfigType::Path, serde_json::json!(""));
    assert!(bare.path_filter_exts().is_empty());
    assert!(bare.with_path_filter("  ").path_filter_exts().is_empty());
}

#[test]
fn path_default_must_be_a_string() {
    let ok = ConfigItem::new("p", "P", ConfigType::Path, serde_json::json!("~/a.json"));
    assert!(validate_item(&ok).is_ok());

    // 空串也是合法路径:field 的"有没有填"由 pattern/action 去管,不是 schema 的职责.
    assert!(
        validate_item(&ConfigItem::new(
            "p",
            "P",
            ConfigType::Path,
            serde_json::json!("")
        ))
        .is_ok()
    );

    let bad = ConfigItem::new("p", "P", ConfigType::Path, serde_json::json!(42));
    assert!(matches!(
        validate_item(&bad),
        Err(ValidationError::TypeMismatch { .. })
    ));
}

#[test]
fn path_item_survives_schema_roundtrip() {
    let item = ConfigItem::new("p", "P", ConfigType::Path, serde_json::json!("~/a.json"))
        .with_path_kind("directory")
        .with_path_filter("json,toml");
    let json = serde_json::to_string(&item).expect("serialize");
    let back: ConfigItem = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back.r#type, ConfigType::Path);
    assert_eq!(
        back.path_kind_value(),
        configen::schema::PathKind::Directory
    );
    assert_eq!(back.path_filter_exts(), vec!["json", "toml"]);
}

// =============================================================================
// secret(掩码输入)
// =============================================================================

#[test]
fn secret_defaults_to_false() {
    let item = ConfigItem::new("k", "K", ConfigType::String, serde_json::json!(""));
    assert!(!item.secret_enabled());
    assert!(item.clone().with_secret(true).secret_enabled());
    assert!(!item.with_secret(false).secret_enabled());
}

#[test]
fn secret_survives_schema_roundtrip() {
    let raw = r#"{"configs":[{"key":"k","label":"K","type":"string","default":"","secret":true}]}"#;
    let schema = parse_schema(raw);
    assert!(schema.configs[0].secret_enabled());

    let json = serde_json::to_string(&schema.configs[0]).expect("serialize");
    let back: ConfigItem = serde_json::from_str(&json).expect("deserialize");
    assert!(back.secret_enabled(), "secret 必须在序列化往返中保留");
}

#[test]
fn secret_does_not_change_the_stored_value() {
    // secret 只影响显示.落盘仍是明文 —— 它防肩窥,不保密.
    let item = ConfigItem::new("k", "K", ConfigType::String, serde_json::json!("sk-abc"))
        .with_secret(true);
    assert_eq!(item.effective_default_value(), serde_json::json!("sk-abc"));
    assert!(validate_item(&item).is_ok());
}

// =============================================================================
// type: "multi_enum" 多选枚举
// =============================================================================

fn multi_enum_raw(default: &str) -> String {
    format!(
        r#"{{"configs":[{{"key":"features","label":"启用功能","type":"multi_enum",
           "options":["editor","search","preview"],"default":{default}}}]}}"#
    )
}

#[test]
fn multi_enum_parses_and_validates() {
    let s = parse_schema(&multi_enum_raw(r#"["editor","preview"]"#));
    assert_eq!(s.configs.len(), 1);
    assert_eq!(s.configs[0].r#type, ConfigType::MultiEnum);
    assert_eq!(
        s.configs[0].effective_default_value(),
        serde_json::json!(["editor", "preview"])
    );
}

#[test]
fn multi_enum_accepts_empty_selection() {
    // 全不选是合法状态 —— 不能用"空数组"来表示"没配".
    let s = parse_schema(&multi_enum_raw("[]"));
    assert_eq!(s.configs.len(), 1);
    assert_eq!(
        s.configs[0].effective_default_value(),
        serde_json::json!([])
    );
}

#[test]
fn multi_enum_rejects_non_array_default() {
    for bad in [r#""editor""#, "1", "true", "null", r#"{"a":1}"#] {
        let s = parse_schema(&multi_enum_raw(bad));
        assert!(s.configs.is_empty(), "default={bad} 不是数组,该项应被丢弃");
    }
}

#[test]
fn multi_enum_rejects_element_outside_options() {
    let s = parse_schema(&multi_enum_raw(r#"["editor","nope"]"#));
    assert!(s.configs.is_empty(), "不在 options 里的元素应让整项被丢弃");
}

#[test]
fn multi_enum_rejects_non_string_element() {
    let s = parse_schema(&multi_enum_raw(r#"["editor",42]"#));
    assert!(s.configs.is_empty());
}

#[test]
fn multi_enum_rejects_duplicate_selection() {
    let s = parse_schema(&multi_enum_raw(r#"["editor","editor"]"#));
    assert!(
        s.configs.is_empty(),
        "重复项在勾选框里表达不了,应直接判非法"
    );
}

#[test]
fn multi_enum_requires_options() {
    let raw = r#"{"configs":[{"key":"k","label":"K","type":"multi_enum","default":[]}]}"#;
    assert!(parse_schema(raw).configs.is_empty());
}

#[test]
fn multi_enum_rejects_duplicate_options() {
    let raw = r#"{"configs":[{"key":"k","label":"K","type":"multi_enum",
        "options":["a","a"],"default":[]}]}"#;
    assert!(parse_schema(raw).configs.is_empty());
}

#[test]
fn multi_enum_value_from_output_must_be_known_labels() {
    use configen::schema::value_matches_item_type;
    let item = ConfigItem::new("k", "K", ConfigType::MultiEnum, serde_json::json!([]))
        .with_options(vec!["a".into(), "b".into()]);
    assert!(value_matches_item_type(&serde_json::json!(["a"]), &item));
    assert!(value_matches_item_type(&serde_json::json!([]), &item));
    assert!(!value_matches_item_type(&serde_json::json!(["c"]), &item));
    assert!(!value_matches_item_type(&serde_json::json!("a"), &item));
}

// =============================================================================
// type: "string_list" 字符串列表
// =============================================================================

fn string_list_raw(default: &str) -> String {
    format!(
        r#"{{"configs":[{{"key":"hosts","label":"白名单","type":"string_list","default":{default}}}]}}"#
    )
}

#[test]
fn string_list_parses_and_keeps_order() {
    let s = parse_schema(&string_list_raw(r#"["b.example.com","a.example.com"]"#));
    assert_eq!(s.configs.len(), 1);
    assert_eq!(s.configs[0].r#type, ConfigType::StringList);
    assert_eq!(
        s.configs[0].effective_default_value(),
        serde_json::json!(["b.example.com", "a.example.com"]),
        "列表顺序是用户的选择,不能在加载期被排序"
    );
}

#[test]
fn string_list_accepts_empty_list_and_empty_entries() {
    // 空列表 + 空条目都合法:用户点「添加一项」后还没来得及输入就是空串.
    assert_eq!(parse_schema(&string_list_raw("[]")).configs.len(), 1);
    assert_eq!(
        parse_schema(&string_list_raw(r#"["","x"]"#)).configs.len(),
        1
    );
}

#[test]
fn string_list_rejects_non_array_default_and_non_string_items() {
    for bad in [r#""a""#, "42", r#"["a",1]"#, r#"[["a"]]"#, r#"[{"a":1}]"#] {
        assert!(
            parse_schema(&string_list_raw(bad)).configs.is_empty(),
            "default={bad} 应让该项被丢弃"
        );
    }
}

#[test]
fn string_list_does_not_need_options() {
    // 与 string_enum / multi_enum 不同:列表元素不受候选表约束.
    let s = parse_schema(&string_list_raw(r#"["anything"]"#));
    assert!(s.configs[0].options.is_none());
    assert!(validate_item(&s.configs[0]).is_ok());
}

#[test]
fn string_list_value_from_output_must_be_string_array() {
    use configen::schema::value_matches_item_type;
    let item = ConfigItem::new("k", "K", ConfigType::StringList, serde_json::json!([]));
    assert!(value_matches_item_type(
        &serde_json::json!(["a", "b"]),
        &item
    ));
    assert!(value_matches_item_type(&serde_json::json!([]), &item));
    assert!(!value_matches_item_type(&serde_json::json!("a"), &item));
    assert!(!value_matches_item_type(&serde_json::json!([1]), &item));
}

// =============================================================================
// monospace 与 string_list 上的 path 选择
// =============================================================================

#[test]
fn monospace_defaults_to_false_and_roundtrips() {
    let raw =
        r#"{"configs":[{"key":"k","label":"K","type":"string","default":"","monospace":true}]}"#;
    let schema = parse_schema(raw);
    assert!(schema.configs[0].monospace_enabled());
    assert!(
        !parse_schema(r#"{"configs":[{"key":"k","label":"K","type":"string","default":""}]}"#)
            .configs[0]
            .monospace_enabled()
    );

    let json = serde_json::to_string(&schema.configs[0]).expect("serialize");
    let back: ConfigItem = serde_json::from_str(&json).expect("deserialize");
    assert!(back.monospace_enabled());
}

#[test]
fn string_list_accepts_path_kind_independently_of_type_path() {
    // path_kind 在 string_list 上表示"每一行都是路径",不需要 type 改成 path.
    let raw = r#"{"configs":[{"key":"k","label":"K","type":"string_list",
        "default":["/a"],"path_kind":"directory"}]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
    assert_eq!(
        s.configs[0].path_kind_value(),
        configen::schema::PathKind::Directory
    );
    assert_eq!(s.configs[0].r#type, ConfigType::StringList);
}

// =============================================================================
// type: "key_value" 键值对
// =============================================================================

fn key_value_raw(default: &str) -> String {
    format!(
        r#"{{"configs":[{{"key":"env","label":"环境变量","type":"key_value","default":{default}}}]}}"#
    )
}

#[test]
fn key_value_parses_and_keeps_key_order() {
    let s = parse_schema(&key_value_raw(r#"{"ZED":"1","ALPHA":"2"}"#));
    assert_eq!(s.configs.len(), 1);
    assert_eq!(s.configs[0].r#type, ConfigType::KeyValue);
    assert_eq!(
        s.configs[0].effective_default_value(),
        serde_json::json!({"ZED": "1", "ALPHA": "2"}),
        "键序是用户写的顺序,不能在加载期被排序"
    );
}

#[test]
fn key_value_accepts_empty_object_and_empty_values() {
    assert_eq!(parse_schema(&key_value_raw("{}")).configs.len(), 1);
    assert_eq!(parse_schema(&key_value_raw(r#"{"A":""}"#)).configs.len(), 1);
}

#[test]
fn key_value_rejects_non_object_and_non_string_values() {
    for bad in [
        r#""a""#,
        "42",
        r#"[["a","b"]]"#,
        r#"{"A":1}"#,
        r#"{"A":null}"#,
        r#"{"A":{"b":"c"}}"#,
    ] {
        assert!(
            parse_schema(&key_value_raw(bad)).configs.is_empty(),
            "default={bad} 应让该项被丢弃"
        );
    }
}

#[test]
fn key_value_value_from_output_must_be_string_map() {
    use configen::schema::value_matches_item_type;
    let item = ConfigItem::new("k", "K", ConfigType::KeyValue, serde_json::json!({}));
    assert!(value_matches_item_type(
        &serde_json::json!({"a": "1"}),
        &item
    ));
    assert!(value_matches_item_type(&serde_json::json!({}), &item));
    assert!(!value_matches_item_type(
        &serde_json::json!({"a": 1}),
        &item
    ));
    assert!(!value_matches_item_type(&serde_json::json!(["a"]), &item));
}

// =============================================================================
// type: "combo" 可编辑下拉
// =============================================================================

#[test]
fn combo_accepts_a_default_outside_the_suggestions() {
    // 候选只是建议 —— default 不在 options 里是正常用法,不是错误.
    let raw = r#"{"configs":[{"key":"tz","label":"时区","type":"combo",
        "options":["UTC","Asia/Shanghai"],"default":"Europe/Berlin"}]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
    assert_eq!(s.configs[0].r#type, ConfigType::Combo);
    assert_eq!(
        s.configs[0].effective_default_value(),
        serde_json::json!("Europe/Berlin")
    );
}

#[test]
fn combo_works_without_any_suggestions() {
    // 没有候选时退化成普通文本框,而不是把整项丢掉 —— 与 string_enum 不同,
    // 后者没有 options 就根本渲染不出来.
    let raw = r#"{"configs":[{"key":"k","label":"K","type":"combo","default":"x"}]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
    assert!(s.configs[0].options.is_none());
}

#[test]
fn combo_rejects_non_string_default() {
    for bad in ["1", "true", "[]", "{}", "null"] {
        let raw =
            format!(r#"{{"configs":[{{"key":"k","label":"K","type":"combo","default":{bad}}}]}}"#);
        assert!(parse_schema(&raw).configs.is_empty(), "default={bad}");
    }
}

#[test]
fn combo_value_from_output_accepts_any_string() {
    use configen::schema::value_matches_item_type;
    let item = ConfigItem::new("k", "K", ConfigType::Combo, serde_json::json!(""))
        .with_options(vec!["a".into(), "b".into()]);
    assert!(value_matches_item_type(&serde_json::json!("a"), &item));
    assert!(
        value_matches_item_type(&serde_json::json!("不在候选里也行"), &item),
        "combo 的自由输入不该被候选表挡回去"
    );
    assert!(!value_matches_item_type(&serde_json::json!(42), &item));
}

// =============================================================================
// type: "date" 日期
// =============================================================================

#[test]
fn date_accepts_an_iso_default() {
    let raw = r#"{"configs":[{"key":"d","label":"到期日","type":"date","default":"2027-12-31"}]}"#;
    let s = parse_schema(raw);
    assert_eq!(s.configs.len(), 1);
    assert_eq!(s.configs[0].r#type, ConfigType::Date);
    assert_eq!(
        s.configs[0].effective_default_value(),
        serde_json::json!("2027-12-31")
    );
}

#[test]
fn date_rejects_a_default_that_is_not_a_real_date() {
    // 「写了等于没写」的反面:写了但解析不出来,整个控件就渲染不出东西.
    // 这类 default 直接丢项 + 报错,而不是让它带着非法值进渲染层.
    for bad in ["2027-02-30", "2027/12/31", "今天", "2027-1-1"] {
        let raw =
            format!(r#"{{"configs":[{{"key":"d","label":"D","type":"date","default":"{bad}"}}]}}"#);
        let s = parse_schema(&raw);
        assert!(s.configs.is_empty(), "{bad:?} 不该被接受");
    }
}

#[test]
fn date_rejects_non_string_default() {
    for bad in ["42", "true", "null", r#"["2027-01-01"]"#] {
        let raw =
            format!(r#"{{"configs":[{{"key":"d","label":"D","type":"date","default":{bad}}}]}}"#);
        let s = parse_schema(&raw);
        assert!(s.configs.is_empty(), "{bad} 不该被接受");
    }
}

#[test]
fn date_value_from_output_must_parse_not_just_be_a_string() {
    // 读回存量值时,「是个字符串」不够 —— DatePickerButton 渲染不出垃圾日期.
    // 这条决定垃圾值会让整项回退 default,而不是进 state 把界面搞坏.
    let raw = r#"{"configs":[{"key":"d","label":"D","type":"date","default":"2027-01-01"}]}"#;
    let s = parse_schema(raw);
    let item = &s.configs[0];
    assert!(value_matches_item_type(
        &serde_json::json!("2030-06-15"),
        item
    ));
    assert!(!value_matches_item_type(
        &serde_json::json!("2030-02-30"),
        item
    ));
    assert!(!value_matches_item_type(&serde_json::json!("下周一"), item));
    assert!(!value_matches_item_type(&serde_json::json!(20270101), item));
}

#[test]
fn example_schemas_date_item_is_present() {
    // 三份示例必须同步:default_schema / example.json / example.toml.
    let s = default_schema();
    let item = s
        .configs
        .iter()
        .find(|i| i.r#type == ConfigType::Date)
        .expect("default_schema 该有一个 date 演示项");
    assert_eq!(item.key, "license_expires_at");
    assert!(validate_item(item).is_ok());
}

/// 派生 id 去首尾 `-_` 时必须把 drain 掉的长度算进去.
///
/// 旧实现用 drain 前的下标做 truncate:前导有空格的名称会留下多余尾横线
/// (`"  my schema  "` → `my-schema---<hash>`).id 只用来索引,不影响功能,
/// 但它会原样写进 manifest,用户看到的就是一串难看的名字.
#[test]
fn derive_id_trims_leading_and_trailing_separators() {
    use configen::schema::Manifest;
    use std::path::Path;

    let id = Manifest::derive_id(Path::new("/tmp/x.json"), Some("  my schema  "));
    let (name, hash) = id.rsplit_once('-').expect("id 形如 <name>-<hash>");
    assert_eq!(name, "my-schema", "id 里不该留尾部横线:{id}");
    assert_eq!(hash.len(), 8, "hash 段长度不变:{id}");

    let id = Manifest::derive_id(Path::new("/tmp/x.json"), Some(" -_x_- "));
    let (name, _) = id.rsplit_once('-').expect("id 形如 <name>-<hash>");
    assert_eq!(name, "x", "首尾的 - / _ 都要去掉:{id}");

    // 全是分隔符 → 回退成 "schema"(与旧行为一致).
    let id = Manifest::derive_id(Path::new("/tmp/x.json"), Some("  "));
    assert!(id.starts_with("schema-"), "空名该回退:{id}");
}

/// `option_values` 只对 `string_enum` 生效 —— 文档与 lint 都这么承诺.
///
/// 实现此前只看「有 option_values 且 default 是字符串」,于是 `string` / `path` /
/// `color` / `combo` / `date` 的 default 也会被换成映射值:lint 说「会被忽略」,
/// 实际 AppState 里存的是数字,控件 `as_str` 取不到 → 空输入框,自动保存把数字
/// 写进 output —— 用户被告知没生效,落盘类型却被静默改掉.
#[test]
fn option_values_are_ignored_outside_string_enum() {
    let s = parse_schema(
        r#"{"configs":[{"key":"mode","label":"M","type":"string","default":"a","option_values":{"a":1}}]}"#,
    );
    assert_eq!(
        s.configs[0].effective_default_value(),
        serde_json::json!("a"),
        "非 string_enum 上 option_values 必须被忽略,default 原样保留"
    );
}

/// 旧写法(`[post_save]` / `[[configs.actions]]`)的命令串要 trim,与 DSL 写法一致.
///
/// DSL 侧 `validate_action_book` 一直 trim;旧写法只检查 `trim().is_empty()`,
/// 于是 `" echo "` 能过 validate,运行时 `Command::new(" echo ")` 却 spawn 失败
/// (ENOENT)—— 同一条命令换个写法结果不同,而 lint 一个字都不说.
#[test]
fn post_save_trims_command_whitespace_like_the_dsl_does() {
    let raw = r#"{"post_save":{
        "enabled": true,
        "commands":[{"command":"  echo  ","args":["hi"]}]
    },"configs":[]}"#;
    let s = parse_schema(raw);
    let ps = s.post_save.expect("post_save 应被解析");
    assert_eq!(ps.commands[0].command, "echo", "命令首尾空白必须被去掉");
}

/// 整数字段的 `min`/`max` 必须落在 i64 可精确表示的整数上,否则整项丢弃.
///
/// clamp 走 f64 边界再 `as i64`:0.5 截断成 0、1e19 饱和成 `i64::MAX` ——
/// clamp 后的默认值仍留在 `[min,max]` 外,而 lint / 日志报的「修正值」与真正
/// 落盘的值不是同一个数.既然没有哪个整数能落在这种区间里,只能拒掉.
#[test]
fn integer_bounds_must_be_exactly_representable_integers() {
    for (min, max) in [("0.5", "10"), ("0", "1e19")] {
        let raw = format!(
            r#"{{"configs":[{{"key":"n","label":"N","type":"integer","default":0,"min":{min},"max":{max}}}]}}"#
        );
        let s = parse_schema(&raw);
        assert!(
            s.configs.is_empty(),
            "min={min}, max={max} 不是可精确表示的整数边界,该项应被丢弃"
        );
    }
    // 对照组:整数边界照常保留.
    let s = parse_schema(
        r#"{"configs":[{"key":"n","label":"N","type":"integer","default":5,"min":-10,"max":10}]}"#,
    );
    assert_eq!(s.configs.len(), 1);
    assert_eq!(s.configs[0].default, serde_json::json!(5));
}

/// 显式写 `spacing_scale = "md"` 与「未设置」必须区分开:
/// Md 是默认档,但显式写了就该套 8 px token.
#[test]
fn explicit_md_spacing_scale_applies_padding() {
    let s = parse_schema(
        r#"{"spacing_scale":"md","configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    );
    let views = compute_item_views(&s);
    assert_eq!(
        views["a"].style.padding,
        [8, 8, 8, 8],
        "显式 spacing_scale=md 必须应用 8px padding"
    );
}
