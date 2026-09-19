//! 「找不到 schema」的告知链路回归测试.
//!
//! 背景:分发给别人之后,「静默回退内置示例 schema」不再安全 —— 用户会看到一个
//! 功能完好的界面,却无从知道自己编辑的是内置示例、更不知道改动会写到哪去.
//!
//! 这组测试锁住两件事:
//! 1. 找不到必须报 `NotFound`,不能静默;
//! 2. 找到了就不能误报,坏了也不能被降级成「找不到」—— 两者对用户的指引完全不同.
//!
//! 内置 schema 自身的写盘缺陷(`~` 未展开 / 启动即写盘)另见
//! `builtin_schema_write_regression_test.rs`.

use configen::io::{SchemaSource, load_schema_with_warning_from};
use configen::schema::SchemaLoadWarningKind;
use tempfile::tempdir;

/// 空目录启动 → 必须报 NotFound,而不是静默回退.
#[test]
fn missing_schema_reports_not_found_instead_of_silent_fallback() {
    let home = tempdir().unwrap();
    let work = tempdir().unwrap();
    let (schema, source, warning) = load_schema_with_warning_from(
        None,
        Some(work.path().to_path_buf()),
        None,
        Some(home.path().to_path_buf()),
    );
    assert!(matches!(source, SchemaSource::Builtin));
    assert_eq!(
        warning.expect("找不到 schema 必须产生告警").kind,
        SchemaLoadWarningKind::NotFound
    );
    // 回退到内置示例后程序仍要可用 —— 这是「告知」不是「拒绝启动」.
    assert!(!schema.configs.is_empty(), "内置示例 schema 必须可用");
}

/// cwd 有合法 schema → 不能误报.
#[test]
fn existing_schema_does_not_report_not_found() {
    let home = tempdir().unwrap();
    let work = tempdir().unwrap();
    std::fs::write(
        work.path().join("schema.json"),
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    )
    .unwrap();
    let (_schema, source, warning) = load_schema_with_warning_from(
        None,
        Some(work.path().to_path_buf()),
        None,
        Some(home.path().to_path_buf()),
    );
    assert!(matches!(source, SchemaSource::File(_)));
    assert!(warning.is_none(), "合法 schema 不应产生告警");
}

/// cwd 有坏 schema → 必须是 Parse,不能被降级成 NotFound.
///
/// 两者对用户的指引完全不同:Parse 是「去修文件」,NotFound 是「去放文件」.
#[test]
fn broken_schema_reports_parse_not_not_found() {
    let home = tempdir().unwrap();
    let work = tempdir().unwrap();
    std::fs::write(work.path().join("schema.json"), "{ this is not json").unwrap();
    let (_schema, _source, warning) = load_schema_with_warning_from(
        None,
        Some(work.path().to_path_buf()),
        None,
        Some(home.path().to_path_buf()),
    );
    let warning = warning.expect("坏 schema 必须产生告警");
    assert_eq!(warning.kind, SchemaLoadWarningKind::Parse);
    assert!(
        warning.path.is_some(),
        "Parse 告警必须带出错文件路径,否则用户不知道该改哪个文件"
    );
}
