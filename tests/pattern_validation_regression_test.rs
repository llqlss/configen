//! `pattern` 字段真正生效后的回归测试.
//!
//! 背景:在此之前 pattern 只被检查「trim 后非空」,连「是不是合法正则」都不查,
//! 而 `ValidationError` 里却写着「pattern 不是合法正则表达式」—— 名不副实.
//! 现在它真的编译、真的校验输入,并在字段下方给出不匹配提示.
//!
//! 这组测试锁住三件事:
//! 1. 非法正则在加载期丢弃该配置项(与 min/max/step 同级的「单项非法」契约);
//! 2. `--validate` 能报出来 —— 否则 schema 作者在 CI 里发现不了;
//! 3. **不匹配不阻断写盘** —— 这是一个有意的设计决定,理由见下.

use std::path::Path;

use configen::cli::lint_schema;
use configen::i18n::Lang;
use configen::io::write_output;
use configen::schema::{OutputFormat, parse_schema_with_warnings, pattern_match_error};
use configen::state::AppState;
use tempfile::tempdir;

const TOKEN_PATTERN: &str = "^sk-[A-Za-z0-9_-]+$";

const PATTERN_SCHEMA: &str = r#"{"configs":[
    {"key":"token","label":"令牌","type":"string","default":"","pattern":"^sk-[A-Za-z0-9_-]+$"},
    {"key":"name","label":"名称","type":"string","default":"x"}
]}"#;

/// 非法正则只丢弃它自己那一项,不牵连同 schema 的其他项.
#[test]
fn invalid_regex_drops_only_that_item() {
    let raw = r#"{"configs":[
        {"key":"good","label":"G","type":"boolean","default":true},
        {"key":"bad","label":"B","type":"string","default":"","pattern":"(("}
    ]}"#;
    let (schema, _) = parse_schema_with_warnings(raw, None);
    assert_eq!(schema.configs.len(), 1, "非法 pattern 的项应被丢弃");
    assert_eq!(schema.configs[0].key, "good", "其余项必须保留");
}

#[test]
fn valid_regex_keeps_item_and_pattern() {
    let (schema, _) = parse_schema_with_warnings(PATTERN_SCHEMA, None);
    assert_eq!(schema.configs.len(), 2);
    let token = schema
        .configs
        .iter()
        .find(|i| i.key == "token")
        .expect("token 项应在");
    assert_eq!(token.pattern.as_deref(), Some(TOKEN_PATTERN));
}

/// `--validate` 必须报得出来 —— 这是 schema 作者在 CI 里唯一的发现渠道.
#[test]
fn lint_reports_invalid_regex() {
    let raw =
        r#"{"configs":[{"key":"bad","label":"B","type":"string","default":"","pattern":"(("}]}"#;
    let r = lint_schema(raw, Path::new("s.json"), Lang::Zh);
    assert!(r.errors.iter().any(|e| e.contains("bad")), "{:?}", r.errors);
}

/// 值不满足 pattern 时**仍然要能写盘**.
///
/// 有意为之:项目对非法值的统一契约是「提示但不阻断」(min/max 只夹紧、theme 非法
/// 回退浅色、window 非法回退默认).而且 auto 模式下若在写盘处拦截,用户会被卡在
/// 「读得进来、写不出去」的状态里,错因却只是某个字段的正则.
///
/// 这条测试防的是以后有人「顺手」在 `write_output` 里补一道 pattern 校验 ——
/// 那会静默改变行为,而且很难联想到是这里.
#[test]
fn mismatched_value_does_not_block_writing() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let (schema, _) = parse_schema_with_warnings(PATTERN_SCHEMA, None);
    let mut state = AppState::from_schema(&schema);
    state.set("token", serde_json::json!("not-a-token"));

    // 前提:这个值确实不匹配.
    assert!(pattern_match_error(TOKEN_PATTERN, "not-a-token", Lang::Zh).is_some());

    write_output(&out, &schema, &state, true, OutputFormat::Json)
        .expect("pattern 不匹配不应阻断写盘");
    assert!(out.is_file(), "文件应当已写出");
}

/// 匹配语义写死:**子串匹配**.要整串匹配请在 pattern 里自己写 `^...$`.
///
/// 这是 schema 作者最容易踩的坑,所以既在 README 写明,也用测试锁住.
#[test]
fn matching_semantics_is_substring() {
    assert!(
        pattern_match_error(r"\d+", "a1b", Lang::Zh).is_none(),
        "子串匹配"
    );
    assert!(
        pattern_match_error(r"^\d+$", "a1b", Lang::Zh).is_some(),
        "锚定后才是整串匹配"
    );
}
