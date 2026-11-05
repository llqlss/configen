//! schema 重载的运行期副作用:窗口/主题/标题必须跟着新 schema 走.
//!
//! 侧边栏右键「重载 schema」此前直接调 `reload_schema_from_disk`,成功后只弹
//! toast,不经过 `handle_schema_reload`;而菜单那条路虽然调了,`handle_schema_reload`
//! 在 legacy 模式直接 return,也没有更新标题.结果是:改了 `window` / `theme` /
//! `title` / `output.path` 后重载,内容变了,窗口和 watcher 却还是旧的.

use std::path::PathBuf;

use configen::app::{ConfigApp, LEGACY_SCHEMA_ID};
use configen::i18n::Lang;
use configen::io::SchemaSource;

fn write_schema(dir: &std::path::Path, title: &str) -> PathBuf {
    let path = dir.join("schema.json");
    std::fs::write(
        &path,
        format!(
            r#"{{"title":"{title}","configs":[
                {{"key":"demo","label":"Demo","type":"boolean","default":true}}
            ]}}"#
        ),
    )
    .unwrap();
    path
}

#[test]
fn reload_updates_title_and_theme_in_legacy_mode() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_schema(dir.path(), "New Title");

    let mut app = ConfigApp::new_for_test();
    let id = LEGACY_SCHEMA_ID.to_string();
    {
        let s = app.sessions.get_mut(&id).expect("legacy session");
        s.source = SchemaSource::File(path.clone());
    }
    app.previous_title = Some("Old Title".to_string());
    app.pending_viewport_cmds.clear();
    app.theme_applied = true;

    app.reload_schema_for(&id, Lang::Zh).expect("重载应成功");

    let s = app.sessions.get(&id).expect("legacy session");
    assert_eq!(
        s.schema.title.as_deref(),
        Some("New Title"),
        "schema 本体应已换代"
    );
    assert!(
        app.pending_viewport_cmds
            .iter()
            .any(|c| matches!(c, egui::ViewportCommand::Title(t) if t == "New Title")),
        "重载后应把新标题推给窗口:{:?}",
        app.pending_viewport_cmds
    );
    assert!(
        !app.theme_applied,
        "重载后应重新应用主题(legacy 模式也不例外)"
    );
}
