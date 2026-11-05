//! 路径补全的端到端验收:走真实启动路径 + 真实输入事件,不开窗口.
//!
//! 纯函数 `path_candidates` 已有单元测试;这里验的是**接线** —— 点进输入框、
//! 把光标放到结尾后,补全弹窗真的出现,候选是「目录名 + 分隔符」的样子.
//! 弹窗本身是 egui 的 `CompletionPopup`,出没出现只有驱动真实 UI 才看得见.

use std::time::{Duration, Instant};

use configen::app::ConfigApp;
use configen::cli::StartupOptions;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

/// 起一个走真实启动路径的 app,并等到字体装配完成 ——
/// 0.37 缺字形会 panic,而字体是后台线程装的,等条件比 sleep 可靠.
fn build_harness(tmp: &std::path::Path, schema: serde_json::Value) -> Harness<'static, ConfigApp> {
    let schema_path = tmp.join("schema.json");
    std::fs::write(&schema_path, schema.to_string()).unwrap();
    let opts = StartupOptions {
        schema: Some(schema_path),
        output: Some(tmp.join("out.json")),
        ..Default::default()
    };
    let mut harness = Harness::builder()
        .with_size([900.0, 600.0])
        // 与真机一致:系统字体 provider 兜底 CJK.
        .with_context_setup(|ctx| {
            ctx.add_font_provider(std::sync::Arc::new(
                egui_system_font_provider::SystemFontProvider::new(),
            ));
        })
        .allow_missing_glyphs()
        .build_eframe(|_cc| ConfigApp::new_with(opts));

    let deadline = Instant::now() + Duration::from_secs(15);
    while !harness.state().cjk_loader.is_done() {
        assert!(Instant::now() < deadline, "字体线程 15s 未完成");
        harness.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    harness.run();
    harness
}

/// 点进第一个输入框,再把光标放到结尾 —— 补全只在整值可被完整替换时给候选.
fn focus_first_input(harness: &mut Harness<'static, ConfigApp>) {
    let input = harness
        .query_all_by_role(egui::Role::TextInput)
        .next()
        .expect("schema 里至少有一个输入框");
    input.click();
    harness.run();
    harness.key_press(egui::Key::End);
    harness.run();
}

#[test]
fn a_path_field_offers_the_directories_of_the_typed_directory() {
    let tmp = tempfile::TempDir::new().unwrap();
    let pick = tmp.path().join("pick");
    std::fs::create_dir_all(pick.join("Documents")).unwrap();
    std::fs::create_dir_all(pick.join("Downloads")).unwrap();

    let schema = serde_json::json!({
        "title": "路径补全",
        "configs": [{
            "key": "doc",
            "label": "文档目录",
            "type": "path",
            "path_kind": "directory",
            // 结尾的分隔符让弹窗在光标到结尾时就有内容可列.
            "default": format!("{}/", pick.display()),
        }],
    });
    let mut harness = build_harness(tmp.path(), schema);
    focus_first_input(&mut harness);

    let documents = format!("{}/Documents/", pick.display());
    assert!(
        harness.query_by_label(&documents).is_some(),
        "补全弹窗里应出现 {documents}"
    );
    // `path_kind: "directory"` 只给目录 —— 目录候选必须带分隔符.
    assert!(
        harness
            .query_by_label(&format!("{}/Documents", pick.display()))
            .is_none(),
        "目录候选应带分隔符"
    );
}

#[test]
fn path_rows_inside_a_string_list_complete_too() {
    let tmp = tempfile::TempDir::new().unwrap();
    let pick = tmp.path().join("pick");
    std::fs::create_dir_all(pick.join("Documents")).unwrap();

    let schema = serde_json::json!({
        "title": "路径列表补全",
        "configs": [{
            "key": "roots",
            "label": "搜索根目录",
            "type": "string_list",
            "path_kind": "directory",
            "default": [format!("{}/", pick.display())],
        }],
    });
    let mut harness = build_harness(tmp.path(), schema);
    focus_first_input(&mut harness);

    let documents = format!("{}/Documents/", pick.display());
    assert!(
        harness.query_by_label(&documents).is_some(),
        "列表行也是路径,补全弹窗里应出现 {documents}"
    );
}

/// 两个 `string_list` + `path_kind` 字段的同一行不能共用 TextEdit id ——
/// 共用时一次按键会同时写进两个字段(egui 的两个同 id TextEdit 都认为有焦点).
#[test]
fn two_path_lists_do_not_write_the_same_keystroke_twice() {
    let tmp = tempfile::TempDir::new().unwrap();
    let pick = tmp.path().join("pick");
    std::fs::create_dir_all(pick.join("Documents")).unwrap();
    let seed = format!("{}/", pick.display());

    let schema = serde_json::json!({
        "title": "两个路径列表",
        "configs": [
            {
                "key": "include_dirs",
                "label": "包含目录",
                "type": "string_list",
                "path_kind": "directory",
                "default": [seed.clone()],
            },
            {
                "key": "exclude_dirs",
                "label": "排除目录",
                "type": "string_list",
                "path_kind": "directory",
                "default": [seed],
            },
        ],
    });
    let mut harness = build_harness(tmp.path(), schema);
    focus_first_input(&mut harness);

    // 在第一个列表第 0 行追加一个字符.
    harness
        .input_mut()
        .events
        .push(egui::Event::Text("x".into()));
    harness.run();

    let session = harness.state().sessions.values().next().expect("session");
    let row = |key: &str| -> String {
        session
            .state
            .get(key)
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    };
    assert!(
        row("include_dirs").ends_with('x'),
        "第一个列表应收到输入:{:?}",
        row("include_dirs")
    );
    assert!(
        !row("exclude_dirs").ends_with('x'),
        "第二个列表不该收到同一个按键:{:?}",
        row("exclude_dirs")
    );
}
