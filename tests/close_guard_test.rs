//! 关窗保护回归测试.
//!
//! 背景:此前全仓库没有任何 `close_requested` 处理 —— manual 模式下改完不点 Apply
//! 直接关窗,编辑内容静默消失;auto 模式下 debounce(默认 150ms)还没到就关窗,
//! 最后一笔改动同样丢.
//!
//! 现在的策略分两路:
//! - auto 模式:关窗时同步落盘.那些改动本来就该写,只是 debounce 没到,不是用户的选择.
//! - manual 模式:退回确认框,由用户决定丢不丢 —— 不能替用户做这个决定.
//!
//! 纯逻辑测试在 `ConfigApp::handle_close_request` 这一层,不驱动真实窗口.

use configen::app::ConfigApp;
use configen::cli::StartupOptions;
use serde_json::json;
use tempfile::tempdir;

/// `save_mode = auto`:改完等 debounce 自动写盘.
const AUTO_SCHEMA: &str = r#"{
    "output":{"path":"ignored.json","save_mode":"auto"},
    "configs":[{"key":"k","label":"K","type":"boolean","default":false}]
}"#;

/// `save_mode = manual`:改完要点 Apply 才写盘.
const MANUAL_SCHEMA: &str = r#"{
    "output":{"path":"ignored.json","save_mode":"manual"},
    "configs":[{"key":"k","label":"K","type":"boolean","default":false}]
}"#;

/// 构造一个 legacy 单 schema 模式的 app.
///
/// 必须显式给 `--output`:否则 schema 里的相对路径 `ignored.json` 会被写到
/// 测试进程的 cwd(也就是仓库根目录)里去.
fn app_with(dir: &std::path::Path, schema_body: &str) -> ConfigApp {
    let schema_path = dir.join("s.json");
    std::fs::write(&schema_path, schema_body).unwrap();
    ConfigApp::new_with(StartupOptions {
        schema: Some(schema_path),
        output: Some(dir.join("out.json")),
        ..Default::default()
    })
}

fn set_and_mark(app: &mut ConfigApp) {
    let s = app.sessions.values_mut().next().expect("必有 session");
    s.state.set("k", json!(true));
    s.mark_dirty();
}

#[test]
fn close_without_changes_is_allowed() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), MANUAL_SCHEMA);
    assert!(!app.pending_close_confirm);
    assert!(
        !app.handle_close_request(),
        "没有未保存的修改时不该拦截关闭"
    );
    assert!(!app.pending_close_confirm, "也不该弹确认框");
}

/// auto 模式:关窗时把 debounce 还没到的那点尾巴同步写下去.
#[test]
fn close_writes_pending_auto_changes() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), AUTO_SCHEMA);
    set_and_mark(&mut app);

    assert!(
        !app.handle_close_request(),
        "auto 模式的改动已经落盘,应当放行"
    );

    let out = dir.path().join("out.json");
    assert!(out.is_file(), "关窗时应把未保存的改动写下去");
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(written["k"], json!(true), "写下去的应是关窗那一刻的值");
}

/// manual 模式:未 Apply 的修改不能替用户丢,必须拦下来问一次.
#[test]
fn close_blocks_on_manual_pending_changes() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), MANUAL_SCHEMA);
    set_and_mark(&mut app);

    assert!(app.handle_close_request(), "manual 未应用必须拦下来");
    assert!(app.pending_close_confirm, "并弹出确认框");
    assert!(
        !dir.path().join("out.json").is_file(),
        "manual 模式不该被关窗顺手写盘 —— 那违背了 manual 的语义"
    );
}

/// 用户点了「丢弃并退出」之后再进来的关闭请求必须放行.
///
/// 否则会死循环:我们发出 `ViewportCommand::Close` → 下一帧 `close_requested` 又
/// 为真 → 检查发现仍有未保存修改 → 又把这次关闭取消掉.
#[test]
fn confirmed_discard_is_never_blocked_again() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), MANUAL_SCHEMA);
    set_and_mark(&mut app);

    assert!(app.handle_close_request(), "第一次要拦");
    app.pending_close_confirm = false;
    app.close_confirmed = true;
    assert!(!app.handle_close_request(), "用户已确认丢弃,不该再拦第二次");
}

/// 写盘失败留下的数据也算「未落盘」,同样要拦.
#[test]
fn close_blocks_when_last_save_failed() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), AUTO_SCHEMA);
    let s = app.sessions.values_mut().next().unwrap();
    s.last_save_error = Some("磁盘满了".to_string());

    assert!(
        app.handle_close_request(),
        "上次写盘失败的数据只在内存里,不能静默关掉"
    );
}
