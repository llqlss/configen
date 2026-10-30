//! Regression tests for schema reload dirty-state guarding.
//!
//! BUG (H-IO-6):外部 `vim schema.json` 触发的自动重载会把 `retain_for_schema` 中
//! 被 evict 的字段值丢弃,然后 `mark_dirty` 触发 auto-flush 把用户的本地未保存编辑
//! 静默覆盖回磁盘.用户看不到任何提示.
//!
//! 修复:在 apply new_schema 前先 snapshot `state.is_dirty() || s.dirty || s.manual_pending`,
//! 若 apply 后 has_unsaved_edits 仍为 true,弹一条 persistent toast 明确告知
//! "本地未保存编辑被覆盖".
//!
//! 这些测试验证 `poll_schema_reload_results` 在收到 successful Outcome 时:
//! - dirty 为 false → 不弹 dirty 警告 toast(让 happy path 不引入噪声).
//! - dirty 为 true → 弹 dirty 警告 toast(persistent error,用户必须看到).

use std::path::PathBuf;
use std::time::Instant;

use configen::app::{ConfigApp, SchemaReloadResult};
use configen::schema::{ConfigSchema, ConfigType};

/// 简化构造器:返回最小可工作的 schema,带一个 `demo` boolean 字段.
fn tiny_schema() -> ConfigSchema {
    ConfigSchema {
        configs: vec![configen::schema::ConfigItem::new(
            "demo",
            "Demo",
            ConfigType::Boolean,
            serde_json::json!(true),
        )],
        ..Default::default()
    }
}

/// 直接调 `poll_schema_reload_results` 比较困难(它在 cfg(self) 里),
/// 这里走的是公开 API:`app.schema_reload_rxs` 是 `pub` HashMap — 直接 insert.
fn inject_reload(app: &mut ConfigApp, id: String, new_schema: ConfigSchema) {
    let path = PathBuf::from("/tmp/never_reloaded.json");
    let (tx, rx) = std::sync::mpsc::channel();
    let result = SchemaReloadResult {
        id: id.clone(),
        path,
        outcome: Ok(new_schema),
        // 直接注入的结果没有经过真线程,所以这里给不出 lint.这不是"查过且干净" ——
        // 要验 lint 真的被带回来,得走 `check_schema_reload_all_sessions` 那条真路径
        // (见 `tests/schema_lint_surface_test.rs`),注入式测试测不到它.
        lint: None,
    };
    tx.send(result).expect("send 应成功");
    drop(tx); // 让 UI 端的 rx 能在 try_recv 时拿到 Ok(r)
    app.schema_reload_rxs.insert(id, rx);
}

#[test]
fn poll_schema_reload_warns_when_local_edits_pending() {
    let mut app = configen::app::ConfigApp::new_for_test();
    // 默认 session id 是 `LEGACY_SCHEMA_ID`.直接拿到它的引用并设置 dirty 路径.
    let id = configen::app::LEGACY_SCHEMA_ID.to_string();
    {
        let s = app.sessions.get_mut(&id).expect("应有默认 session");
        // 模拟 dirty 状态:`poll_schema_reload_results` 用
        //   `state.is_dirty() || s.dirty || s.manual_pending`
        // 判定 has_unsaved_edits.设置 s.dirty = true 已足够覆盖这条断言路径.
        s.dirty = true;
    }
    // 不在 schema 路径上:空 schema. 但 reload result 路径不重要,
    // `poll_schema_reload_results` 不会 fs::write(tmp),只更新内存状态.
    let new_schema = tiny_schema();
    inject_reload(&mut app, id.clone(), new_schema);

    app.poll_schema_reload_results();

    // 期待:toast 是 persistent 的 dirty warning.
    let toast = app.toast.as_ref().expect("应弹一条 toast");
    assert!(
        toast.persistent,
        "dirty schema reload 必须弹 persistent toast,实际:{:?}",
        toast.text
    );
    assert!(
        toast.text.contains("本地未保存编辑被覆盖"),
        "toast 文案必须明确告知本地编辑被覆盖,实际:{}",
        toast.text
    );
}

#[test]
fn poll_schema_reload_does_not_warn_when_no_local_edits() {
    let mut app = configen::app::ConfigApp::new_for_test();
    let id = configen::app::LEGACY_SCHEMA_ID.to_string();
    // **不** 触发 dirty.
    let new_schema = tiny_schema();
    inject_reload(&mut app, id, new_schema);

    app.poll_schema_reload_results();

    // 期待:要么 toast 是 None,要么是非 persistent 的 "schema 已重新加载".
    // 关键断言:**没有** dirty 警告 toast.
    if let Some(t) = &app.toast {
        assert!(
            !t.text.contains("本地未保存编辑被覆盖"),
            "clean schema reload 绝不能弹 dirty 警告 toast,实际:{}",
            t.text
        );
        assert!(
            !t.persistent,
            "clean schema reload 弹 toast 也应非 persistent,实际:{:?}",
            t.text
        );
    }
    let _ = Instant::now();
}

/// session 在后台 reload 飞行期间被关掉,结果回来时不该弹「schema 已重载」.
///
/// `close_tab` 摘掉 `sessions` 里的条目,但 `schema_reload_rxs` 与后台线程都还在.
/// 结果到达时 `sessions.get_mut` 返回 `None`,什么也没应用 —— 而旧代码照样把 id
/// 推进 `reloaded` 并弹一条成功的 toast.用户看到"已重载",界面却没有任何变化.
#[test]
fn reload_result_for_a_closed_session_does_not_claim_success() {
    let mut app = configen::app::ConfigApp::new_for_test();
    let id = configen::app::LEGACY_SCHEMA_ID.to_string();
    inject_reload(&mut app, id.clone(), tiny_schema());

    // 后台线程还在跑的时候,这个 session 被关掉了.
    app.sessions.shift_remove(&id);
    app.open_tabs.shift_remove(&id);

    app.poll_schema_reload_results();

    match app.toast.as_ref() {
        None => {}
        Some(t) => assert!(
            !t.text.contains("重新加载") && !t.text.contains("reloaded"),
            "session 已关闭,不该报重载成功,实际:{:?}",
            t.text
        ),
    }
}
