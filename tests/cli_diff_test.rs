use configen::cli::diff::{DiffKind, diff_flat};
use configen::schema::ConfigSchema;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn schema() -> ConfigSchema {
    serde_json::from_value(json!({
        "configs": [
            {"key": "server.port", "label": "Port", "type": "integer", "default": 8080},
            {"key": "token", "label": "Token", "type": "string", "default": "x", "secret": true},
            {"key": "mode", "label": "Mode", "type": "string", "default": "a"}
        ]
    }))
    .unwrap()
}

fn map(pairs: &[(&str, Value)]) -> BTreeMap<String, Value> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

#[test]
fn diff_reports_added_removed_and_changed() {
    let left = map(&[
        ("server.port", json!(8080)),
        ("mode", json!("a")),
        ("old", json!(1)),
    ]);
    let right = map(&[
        ("server.port", json!(9090)),
        ("mode", json!("a")),
        ("new", json!(2)),
    ]);
    let entries = diff_flat(&schema(), &left, &right);
    assert!(
        entries
            .iter()
            .any(|e| e.key == "server.port" && e.kind == DiffKind::Changed)
    );
    assert!(
        entries
            .iter()
            .any(|e| e.key == "old" && e.kind == DiffKind::Removed)
    );
    assert!(
        entries
            .iter()
            .any(|e| e.key == "new" && e.kind == DiffKind::Added)
    );
    assert!(!entries.iter().any(|e| e.key == "mode"));
}

#[test]
fn diff_reports_type_change() {
    let left = map(&[("server.port", json!("8080"))]);
    let right = map(&[("server.port", json!(8080))]);
    let entries = diff_flat(&schema(), &left, &right);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].kind, DiffKind::TypeChanged);
}

#[test]
fn diff_marks_secret_entries() {
    let left = map(&[("token", json!("old-secret"))]);
    let right = map(&[("token", json!("new-secret"))]);
    let entries = diff_flat(&schema(), &left, &right);
    assert_eq!(entries.len(), 1);
    assert!(entries[0].secret);
    // 值仍在结构里(供 JSON 输出打码),但不应被文本渲染器直接打印.
    let rendered = configen::cli::diff::render_text(&entries);
    assert!(rendered.contains("<redacted>"));
    assert!(!rendered.contains("old-secret"));
    assert!(!rendered.contains("new-secret"));
}

/// >2^53 的整数转 f64 会丢位:两个不同整数不能被判成相等.
#[test]
fn large_integers_compare_exactly() {
    let left = map(&[("server.port", json!(9007199254740993u64))]);
    let right = map(&[("server.port", json!(9007199254740992u64))]);
    let entries = diff_flat(&schema(), &left, &right);
    assert!(
        entries
            .iter()
            .any(|e| e.key == "server.port" && e.kind == DiffKind::Changed),
        "9007199254740993 与 9007199254740992 必须判为不同: {entries:?}"
    );
}
