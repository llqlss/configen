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

/// 重载读到语法错误的 schema 时必须报错并保留旧 schema.
///
/// `parse_schema_with_warnings` 解析失败时返回**内置示例 schema** + Parse 告警;
/// 重载路径只取 `.0` 丢掉告警,一次笔误就等于用示例 schema 顶掉用户那份 ——
/// 字段消失、output 路径被切到示例文件,紧接着的 `mark_dirty` 还会把默认值
/// 写进用户的 output.重载失败时旧 schema / state / output 路径必须原样保留.
#[test]
fn reloading_a_broken_schema_keeps_the_old_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("schema.json");
    let out = dir.path().join("out.json");
    std::fs::write(
        &path,
        format!(
            r#"{{"title":"Good Title","configs":[{{"key":"demo","label":"Demo","type":"boolean","default":true}}],"output":{{"path":"{}","save_mode":"manual"}}}}"#,
            out.display()
        ),
    )
    .unwrap();

    let mut app = ConfigApp::new_for_test();
    let id = LEGACY_SCHEMA_ID.to_string();
    {
        let s = app.sessions.get_mut(&id).expect("legacy session");
        s.source = SchemaSource::File(path.clone());
    }
    app.reload_schema_for(&id, Lang::Zh)
        .expect("合法 schema 应能重载");
    {
        let s = app.sessions.get_mut(&id).expect("legacy session");
        s.state.set("demo", serde_json::json!(false));
    }
    let output_before = app.sessions.get(&id).unwrap().output_path.clone();

    // 外部编辑器把文件存成半截 JSON.
    std::fs::write(&path, r#"{"title":"Broken","configs":[{"key":"demo""#).unwrap();
    assert!(
        app.reload_schema_for(&id, Lang::Zh).is_err(),
        "坏 schema 不该重载成功"
    );

    let s = app.sessions.get(&id).expect("legacy session");
    assert_eq!(
        s.schema.title.as_deref(),
        Some("Good Title"),
        "旧 schema 必须原样留着"
    );
    assert_eq!(
        s.state.get("demo"),
        Some(&serde_json::json!(false)),
        "用户值不能被清成默认"
    );
    assert_eq!(s.output_path, output_before, "output 路径不能被切走");
}
