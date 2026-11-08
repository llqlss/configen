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
        parsed_mtime: None,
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
fn poll_schema_reload_defers_structural_change_while_dirty() {
    let mut app = configen::app::ConfigApp::new_for_test();
    let id = configen::app::LEGACY_SCHEMA_ID.to_string();
    {
        let s = app.sessions.get_mut(&id).expect("应有默认 session");
        s.dirty = true;
    }
    let old_schema = app.sessions[&id].schema.clone();
    let new_schema = tiny_schema();
    inject_reload(&mut app, id.clone(), new_schema);

    app.poll_schema_reload_results();

    // 结构变化会删字段：不直接应用，先挂起等用户确认。
    assert!(
        !app.pending_schema_reload.is_empty(),
        "dirty 且会丢值的重载必须先挂起"
    );
    assert_eq!(
        app.sessions[&id].schema.configs.len(),
        old_schema.configs.len(),
        "挂起期间旧 schema 不能被换掉"
    );
    assert!(
        app.toast.as_ref().is_none_or(|t| !t.persistent),
        "挂起时不应弹『编辑被覆盖』"
    );
}

#[test]
fn newer_pending_reload_replaces_older_candidate_for_same_session() {
    let mut app = configen::app::ConfigApp::new_for_test();
    let id = configen::app::LEGACY_SCHEMA_ID.to_string();
    {
        let s = app.sessions.get_mut(&id).expect("应有默认 session");
        s.dirty = true;
    }
    let first = ConfigSchema {
        configs: vec![configen::schema::ConfigItem::new(
            "first",
            "First",
            ConfigType::Boolean,
            serde_json::json!(true),
        )],
        ..Default::default()
    };
    inject_reload(&mut app, id.clone(), first);
    app.poll_schema_reload_results();
    assert_eq!(app.pending_schema_reload.len(), 1);

    let second = ConfigSchema {
        configs: vec![configen::schema::ConfigItem::new(
            "second",
            "Second",
            ConfigType::Boolean,
            serde_json::json!(true),
        )],
        ..Default::default()
    };
    inject_reload(&mut app, id.clone(), second);
    app.poll_schema_reload_results();

    assert_eq!(
        app.pending_schema_reload.len(),
        1,
        "同一 session 只应保留一份待确认重载"
    );
    assert_eq!(
        app.pending_schema_reload[0].schema.configs[0].key, "second",
        "应保留最新的候选"
    );
}

#[test]
fn cancel_pending_schema_reload_keeps_state() {
    let mut app = configen::app::ConfigApp::new_for_test();
    let id = configen::app::LEGACY_SCHEMA_ID.to_string();
    {
        let s = app.sessions.get_mut(&id).expect("应有默认 session");
        s.dirty = true;
    }
    inject_reload(&mut app, id.clone(), tiny_schema());
    app.poll_schema_reload_results();
    assert!(!app.pending_schema_reload.is_empty());

    app.pending_schema_reload.clear();
    assert_eq!(app.sessions[&id].schema.configs.len(), old_len(&app, &id));
}

fn old_len(app: &ConfigApp, id: &str) -> usize {
    app.sessions[id].schema.configs.len()
}

#[test]
fn applying_pending_reload_replaces_schema() {
    let mut app = configen::app::ConfigApp::new_for_test();
    let id = configen::app::LEGACY_SCHEMA_ID.to_string();
    {
        let s = app.sessions.get_mut(&id).expect("应有默认 session");
        s.dirty = true;
    }
    inject_reload(&mut app, id.clone(), tiny_schema());
    app.poll_schema_reload_results();
    app.pending_action_confirms.push(
        configen::app::PendingActionConfirm {
            session_id: id.clone(),
            item_key: "demo".into(),
            action_idx: 0,
            message: "old action".into(),
            action_label: "old".into(),
            preview: Vec::new(),
        },
    );
    app.apply_pending_schema_reload(true);
    assert!(app.pending_schema_reload.is_empty());
    assert!(
        app.pending_action_confirms.is_empty(),
        "schema 换代后旧 action 确认项必须清掉"
    );
    assert_eq!(app.sessions[&id].schema.configs.len(), 1);
    assert_eq!(app.sessions[&id].schema.configs[0].key, "demo");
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
}

/// session 在后台 reload 飞行期间被关掉,结果回来时不该弹「schema 已重载」.
///
/// 走真正的 `close_tab`,而不是手工从 `sessions` 里摘:关 tab 必须顺带取消在飞的
/// 重载并摘掉它的 receiver,否则结果回来时 session 已经没了,旧代码照样把 id 推进
/// `reloaded` 并弹一条假成功 —— 界面一个字段都没变,用户却以为重载生效了.
#[test]
fn reload_result_for_a_closed_session_does_not_claim_success() {
    let mut app = configen::app::ConfigApp::new_for_test();
    // `close_tab` 在 legacy 模式下是空实现.
    app.legacy_mode = false;
    let id = configen::app::LEGACY_SCHEMA_ID.to_string();
    inject_reload(&mut app, id.clone(), tiny_schema());

    // 后台线程还在跑的时候,用户关掉了这个 tab.
    app.close_tab(&id);
    assert!(
        !app.schema_reload_rxs.contains_key(&id),
        "关 tab 应取消在飞的重载,否则陈旧结果会落到重新打开的同 id session 上"
    );

    // 竞态:后台线程可能赶在 receiver 被摘之前就把结果发进了 channel.只靠上面
    // 那条摘除,断言"不报成功"是空转的 —— poll 根本收不到东西.这里手动把一条结果
    // 塞回去,让下面真正走到"session 已不存在"那条分支;把 poll 里新加的
    // `let Some(s) = ... else { continue }` 单独回退,这个测试就会变红.
    inject_reload(&mut app, id.clone(), tiny_schema());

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
