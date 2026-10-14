//! 启动期字体装配回归测试.
//!
//! 背景:[`docs/style-guide.md` §40.2](../../docs/style-guide.md) 承诺的优先级是
//! 「`manifest.font` > 首个 active session 的 `schema.font` > CJK fallback」,
//! 但装配顺序上字体线程在 **schema 读进来之前**就 spawn 了,而
//! `build_font_definitions` 全仓只在那个线程里被调一次 —— 于是 legacy 模式(以及
//! 没写 `manifest.font` 的 manifest 模式)下,`schema.font` 的
//! family / path / face / style / weight 一路被丢掉;只有 `default_size` 与
//! `default_color` 因为走 `ConfigApp::user_font` 而幸存.用户按文档写
//! `font.family` 得到的是一份「改了没反应」的配置,而且没有任何告警.
//!
//! 漏出去的原因:字体那些测试全打在纯函数上(`build_font_definitions` /
//! `load_user_font`),没有一条跨 boot 装配 —— 测试边界恰好停在出问题的那一侧.
//! 这里补的就是那一环.
//!
//! 断言的是**交给字体线程的入参**,不是字体构建的结果:后者取决于这台机器上真正
//! 装了哪些字体,拿它做断言就是给自己埋 flaky.所以 family 一律用不存在的名字.
//!
//! 不读环境 / 不改 cwd:两条启动路径都走显式路径(`--schema` / `--manifest`).

use configen::app::ConfigApp;
use configen::cli::StartupOptions;
use tempfile::tempdir;

const SCHEMA_FAMILY: &str = "Configen Test Family Schema";
const MANIFEST_FAMILY: &str = "Configen Test Family Manifest";

fn schema_with_font(family: &str) -> String {
    format!(
        r#"{{
  "font": {{ "family": "{family}" }},
  "output": {{ "path": "ignored.json", "save_mode": "manual" }},
  "configs": [{{ "key": "k", "label": "K", "type": "boolean", "default": false }}]
}}"#
    )
}

/// 字体线程实际拿到的 family.`None` 表示它拿到的是 `None`(即只走 CJK fallback).
fn spawned_family(app: &ConfigApp) -> Option<&str> {
    app.cjk_loader
        .spawned_with()
        .and_then(|f| f.family.as_deref())
}

/// legacy 模式(没有 manifest):`schema.font` 是文档承诺的第二优先级来源.
#[test]
fn legacy_schema_font_reaches_the_font_loader() {
    let dir = tempdir().unwrap();
    let schema_path = dir.path().join("s.json");
    std::fs::write(&schema_path, schema_with_font(SCHEMA_FAMILY)).unwrap();

    let app = ConfigApp::new_with(StartupOptions {
        schema: Some(schema_path),
        // 显式给 output:否则 schema 里那个相对路径会落到测试进程的 cwd(仓库根).
        output: Some(dir.path().join("out.json")),
        ..Default::default()
    });

    assert_eq!(
        spawned_family(&app),
        Some(SCHEMA_FAMILY),
        "legacy 模式下 schema.font 必须进字体线程(§40.2)"
    );
    // 这一条在修复前就是绿的 —— `user_font` 一直有人补,漏的是回灌不进字体线程.
    assert_eq!(
        app.user_font.as_ref().and_then(|f| f.family.as_deref()),
        Some(SCHEMA_FAMILY),
    );
}

/// manifest 模式,manifest 里写了 `font`:它压过 session 的 `schema.font`.
#[test]
fn manifest_font_wins_over_schema_font_in_the_font_loader() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("s.json"), schema_with_font(SCHEMA_FAMILY)).unwrap();
    std::fs::write(
        dir.path().join("m.json"),
        format!(
            r#"{{ "version": 1, "font": {{ "family": "{MANIFEST_FAMILY}" }},
                 "schemas": [{{ "id": "a", "name": "A", "path": "./s.json" }}] }}"#
        ),
    )
    .unwrap();

    let app = ConfigApp::new_with(StartupOptions {
        manifest: Some(dir.path().join("m.json")),
        ..Default::default()
    });

    assert_eq!(spawned_family(&app), Some(MANIFEST_FAMILY));
    // 同一个洞的另一半:运行时读 `user_font` 的 `default_size` / `default_color`
    // 也吃这份解析结果.修复前 manifest 模式下 `user_font` 压根没人写 ——
    // 只有当 session 的 schema 也带了 font 时才会被那个「补一次」填上,
    // 填进去的还恰恰是优先级更低的那份.
    assert_eq!(
        app.user_font.as_ref().and_then(|f| f.family.as_deref()),
        Some(MANIFEST_FAMILY),
    );
}

/// manifest 模式但 manifest 没写 `font`:回落到 session 的 `schema.font`.
///
/// 这是同一个洞的另一半入口 —— 修复前它也被丢掉,理由完全一样(解析时只能看到
/// `manifest.font`,而 schema 文件要到 `start_with_manifest` 里才读进来).
#[test]
fn manifest_without_font_falls_back_to_schema_font_in_the_font_loader() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("s.json"), schema_with_font(SCHEMA_FAMILY)).unwrap();
    std::fs::write(
        dir.path().join("m.json"),
        r#"{ "version": 1, "schemas": [{ "id": "a", "name": "A", "path": "./s.json" }] }"#,
    )
    .unwrap();

    let app = ConfigApp::new_with(StartupOptions {
        manifest: Some(dir.path().join("m.json")),
        ..Default::default()
    });

    assert_eq!(spawned_family(&app), Some(SCHEMA_FAMILY));
}
