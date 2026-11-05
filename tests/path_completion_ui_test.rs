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

#[test]
fn a_path_field_offers_the_directories_of_the_typed_directory() {
    let tmp = tempfile::TempDir::new().unwrap();
    let pick = tmp.path().join("pick");
    std::fs::create_dir_all(pick.join("Documents")).unwrap();
    std::fs::create_dir_all(pick.join("Downloads")).unwrap();

    let schema_path = tmp.path().join("schema.json");
    let schema = serde_json::json!({
        "title": "路径补全",
        "output": { "path": tmp.path().join("out.json"), "format": "json" },
        "configs": [{
            "key": "doc",
            "label": "文档目录",
            "type": "path",
            "path_kind": "directory",
            // 结尾的分隔符让弹窗在光标到结尾时就有内容可列.
            "default": format!("{}/", pick.display()),
        }],
    });
    std::fs::write(&schema_path, schema.to_string()).unwrap();

    let opts = StartupOptions {
        schema: Some(schema_path),
        output: Some(tmp.path().join("out.json")),
        ..Default::default()
    };
    let mut harness = Harness::builder()
        .with_size([900.0, 600.0])
        // 与真机一致:系统字体 provider 兜底 CJK,否则 0.37 会因为缺字形 panic.
        .with_context_setup(|ctx| {
            ctx.add_font_provider(std::sync::Arc::new(
                egui_system_font_provider::SystemFontProvider::new(),
            ));
        })
        .allow_missing_glyphs()
        .build_eframe(|_cc| ConfigApp::new_with(opts));

    // 字体在后台线程装配,等到位再交互 —— 判据同 offscreen_render_test.
    let deadline = Instant::now() + Duration::from_secs(15);
    while !harness.state().cjk_loader.is_done() {
        assert!(Instant::now() < deadline, "字体线程 15s 未完成");
        harness.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    harness.run();

    let input = harness
        .query_all_by_role(egui::Role::TextInput)
        .next()
        .expect("schema 里有一个 path 字段");
    input.click();
    harness.run();
    // 点进去光标可能落在路径中间;补全只在整值可被完整替换时给候选.
    harness.key_press(egui::Key::End);
    harness.run();

    let documents = format!("{}/Documents/", pick.display());
    assert!(
        harness.query_by_label(&documents).is_some(),
        "补全弹窗里应出现 {documents}"
    );
    // `path_kind: "directory"` 只给目录 —— 同一层的文件不该进候选.
    assert!(
        harness
            .query_by_label(&format!("{}/Documents", pick.display()))
            .is_none(),
        "目录候选应带分隔符"
    );
}
