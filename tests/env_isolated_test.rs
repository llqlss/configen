//! 唯一一个**必须独占进程**的测试二进制.
//!
//! # 为什么单独一个文件
//!
//! 这个测试要验的是「`ConfigApp::default()` 不读真实 manifest、不碰用户 fs」.
//! 唯一的验法是把 `HOME` / `CONFIGEN_MANIFEST` / `CONFIGEN_SCHEMA` 指到空目录再跑
//! `ConfigApp::default()`,而这三个都是**进程级**全局状态(`set_current_dir` 也是).
//!
//! Cargo 给每个 `tests/*.rs` 单开一个进程,进程之间互不影响;libtest 在一个进程里
//! 默认**多线程**跑测试 —— 所以:
//!
//! - 放这儿:env 只污染本进程,外面 30 个测试二进制并行跑得飞快.
//! - 放回 `app_test.rs`:同文件里另外 30 条测试会并发读到假的 `HOME`/cwd,只能靠
//!   给**整个仓库**加 `cargo test -- --test-threads=1` 兜底 —— 那会让全部 ~1300 条
//!   测试陪跑(2026-07-05 到 2026-09-21 就是这么干的).
//!
//! **不要再把这类测试加回普通测试文件**,也**不要**把 `--test-threads=1` 加回 Makefile.
//! 需要改进程级 env/cwd 的测试,就新开一个 `tests/*.rs`.
//!
//! 本文件内若将来不止一条测试,它们之间要串行(共用同一份进程级 env)——
//! 那时再加一把 `static LOCK: Mutex<()>`.

use tempfile::tempdir;

#[test]
fn default_for_configapp_does_not_touch_fs() {
    use configen::app::ConfigApp;

    // 用一个完全空的 HOME 和 CONFIGEN_MANIFEST/SCHEMA,跑 default().
    // 如果 Default 走 Self::new(),它会读 manifest.json — 但因为所有 env 路径
    // 都不可达,会走 legacy + 用 default_schema(),所以即便触达 fs 也只是 stat
    // 几个不存在的路径.这里用 mock 临时 HOME 阻断 manifest 加载,验证 default()
    // 在隔离 fs 环境下能成功返回(走 legacy)+ 自带 default_schema().
    //
    // 这层隔离不只是"让测试更严格":没有它,default() 一旦退回 Self::new(),
    // 测试会去读(甚至写)**开发者真实的 ~/configen/manifest.json**.
    let dir = tempdir().unwrap();
    let fake_home = dir.path().join("home");
    std::fs::create_dir_all(&fake_home).unwrap();

    let original_home = std::env::var("HOME").ok();
    let original_manifest = std::env::var("CONFIGEN_MANIFEST").ok();
    let original_schema = std::env::var("CONFIGEN_SCHEMA").ok();
    unsafe {
        std::env::set_var("HOME", &fake_home);
        std::env::remove_var("CONFIGEN_MANIFEST");
        std::env::remove_var("CONFIGEN_SCHEMA");
    }
    std::env::set_current_dir(&fake_home).unwrap();

    // Default impl 现在调用的是 new_for_test(),所以不读 manifest、不 spawn 字体线程.
    let app = ConfigApp::default();

    // 还原 env 必须在断言前(防止 assert 失败时 env 留污染)
    if let Some(v) = original_home {
        unsafe { std::env::set_var("HOME", v) };
    } else {
        unsafe { std::env::remove_var("HOME") };
    }
    if let Some(v) = original_manifest.clone() {
        unsafe { std::env::set_var("CONFIGEN_MANIFEST", v) };
    } else {
        unsafe { std::env::remove_var("CONFIGEN_MANIFEST") };
    }
    if let Some(v) = original_schema.clone() {
        unsafe { std::env::set_var("CONFIGEN_SCHEMA", v) };
    } else {
        unsafe { std::env::remove_var("CONFIGEN_SCHEMA") };
    }

    // 断言 default() 产物是合规的 legacy ConfigApp
    assert!(app.legacy_mode, "default 走 legacy 模式");
    assert!(
        app.manifest_warning.is_none(),
        "default 不应产生 manifest 告警(已走 new_for_test)"
    );
    assert!(
        app.sessions.contains_key("legacy"),
        "default 应有 legacy session"
    );
}
