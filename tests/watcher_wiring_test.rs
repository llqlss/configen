//! 启动接线测试:真实启动路径跑完之后,该被 watch 的文件必须真的在 watcher 表里。
//!
//! 背景:仓库里所有关心 watcher 的测试都**自己手动**调 `register_session_watchers`
//! (`tests/output_reverse_watch_regression_test.rs` / `tests/output_reload_test.rs`),
//! 于是"真实启动路径有没有接上这根线"没有任何断言守着 —— 启动时那条 session
//! 从来没接上过,只能靠 5s mtime 兜底轮询,而它恰恰是用户一直在用的那条。
//!
//! 这里只管接线,不管事件语义(`tests/watcher_test.rs` 那侧的事)。
//! 不读环境 / 不改 cwd:两条启动路径都走显式 `--schema` / `--manifest`。

use configen::app::ConfigApp;
use configen::cli::StartupOptions;
use configen::io::save_manifest;
use configen::schema::{MANIFEST_VERSION, Manifest, ManifestEntry};
use tempfile::tempdir;

/// schema 文本。`reload_policy = on_change` 让 output 也进 watch 表。
/// `save_mode = manual` 让启动期不往磁盘写任何东西。
fn schema_text(output: &std::path::Path) -> String {
    format!(
        r#"{{"configs":[{{"key":"k","label":"K","type":"boolean","default":false}}],
             "output":{{"path":"{}","save_mode":"manual","reload_policy":"on_change"}}}}"#,
        output.display()
    )
}

fn write_manifest(
    dir: &std::path::Path,
    entries: &[(&str, &std::path::Path)],
) -> std::path::PathBuf {
    let m = Manifest {
        version: MANIFEST_VERSION,
        schemas: entries
            .iter()
            .map(|(id, path)| ManifestEntry {
                id: (*id).into(),
                name: (*id).into(),
                path: path.to_path_buf(),
            })
            .collect(),
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,
        log: None,
        ui: None,
    };
    let path = dir.join("manifest.json");
    save_manifest(&m, &path).unwrap();
    path
}

#[test]
fn legacy_startup_watches_schema_and_output() {
    let dir = tempdir().unwrap();
    let schema = dir.path().join("s.json");
    let output = dir.path().join("out.json");
    std::fs::write(&schema, schema_text(&output)).unwrap();

    let app = ConfigApp::new_with(StartupOptions {
        schema: Some(schema.clone()),
        output: None,
        manifest: None,
        log: None,
        ..Default::default()
    });

    assert!(
        app.watcher.is_watching(&schema),
        "legacy 启动后 schema 文件没进 watch 表 —— 这类用户永远只有 5s 兜底轮询:{}",
        schema.display()
    );
    assert!(
        app.watcher.is_watching(&output),
        "legacy 启动后 output(reload_policy=on_change)没进 watch 表:{}",
        output.display()
    );
}

#[test]
fn manifest_startup_watches_first_session() {
    let dir = tempdir().unwrap();
    let schema = dir.path().join("a.json");
    let output = dir.path().join("a-out.json");
    std::fs::write(&schema, schema_text(&output)).unwrap();
    let manifest = write_manifest(dir.path(), &[("a", &schema)]);

    let app = ConfigApp::new_with(StartupOptions {
        manifest: Some(manifest),
        schema: None,
        output: None,
        log: None,
        ..Default::default()
    });

    assert!(
        app.watcher.is_watching(&schema),
        "manifest 启动的第一条 session 没挂 watcher —— 它不走懒创建分支,漏了就只剩 5s 兜底:{}",
        schema.display()
    );
    assert!(
        app.watcher.is_watching(&output),
        "manifest 启动的首条 session 的 output 没进 watch 表:{}",
        output.display()
    );
}

#[test]
fn activating_another_tab_registers_its_watchers() {
    let dir = tempdir().unwrap();
    let a = dir.path().join("a.json");
    let b = dir.path().join("b.json");
    std::fs::write(&a, schema_text(&dir.path().join("a-out.json"))).unwrap();
    std::fs::write(&b, schema_text(&dir.path().join("b-out.json"))).unwrap();
    let manifest = write_manifest(dir.path(), &[("a", &a), ("b", &b)]);

    let mut app = ConfigApp::new_with(StartupOptions {
        manifest: Some(manifest),
        schema: None,
        output: None,
        log: None,
        ..Default::default()
    });
    assert!(!app.watcher.is_watching(&b), "b 还没被打开过");

    app.activate("b");
    assert!(
        app.watcher.is_watching(&b),
        "activate 之后 b 的 schema 必须进 watch 表:{}",
        b.display()
    );
    // 幂等:重复 activate 不该把平台 watcher 再注册一遍(is_watching 守卫吸收)
    app.activate("b");
    assert!(app.watcher.is_watching(&b));
}
