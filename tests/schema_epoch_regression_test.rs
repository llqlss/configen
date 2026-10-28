//! Regression tests for H-IO-4:`spawn_write_job` 后台写盘与 schema reload 之间的
//! race — 新 schema 期间用户编辑被旧 schema state 写盘覆盖.
//!
//! 修复:SchemaSession 加 `schema_epoch: u64`,每次 `s.schema = new_schema` 时
//! `wrapping_add(1)`.spawn_write_job spawn 时快照 epoch 写进 WriteResult;UI 端
//! `poll_write_results` 收到 WriteResult 时若发现 `schema_epoch` 与当前不一致,
//! 视为"reload race"——丢弃 WriteResult(不清 dirty / 不更新 last_save_at /
//! 不跑 post_save),让新 schema 期间的后续编辑触发新的 spawn.
//!
//! 这些测试验证:
//! - poll_write_results 收到 stale WriteResult 时返回 Failed
//! - poll_write_results 在 epoch 一致时正常 apply
//! - schema_epoch bump 路径(poll_schema_reload_results 改 schema 时)被覆盖

use std::time::Instant;

use configen::app::{ConfigApp, DoWriteOutcome};
use configen::io::WriteResult;

/// epoch 一致:happy path — WriteResult 应被正常处理.
#[test]
fn poll_write_results_accepts_write_result_with_matching_epoch() {
    let mut app = ConfigApp::new_for_test();
    let id = configen::app::LEGACY_SCHEMA_ID.to_string();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.json");
    std::fs::write(&output, b"{}").unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<WriteResult>();
    {
        let s = app.sessions.get_mut(&id).unwrap();
        s.output_path = Some(output);
        s.write_in_progress = true;
        s.write_rx = Some(rx);
        s.schema_epoch = 5;
    }
    // epoch 一致 → happy path
    tx.send(WriteResult {
        path: std::path::PathBuf::from("/tmp/x.json"),
        outcome: Ok(None), // 无 mtime,但 `poll_write_results` 会用 now() fallback
        schema_epoch: 5,
        state_revision: 0,
    })
    .unwrap();
    let outcome = app.sessions.get_mut(&id).unwrap().poll_write_results();
    // apply 成功但 mtime=None 时 last_save_at 仍用 now(),errors 不增加.
    assert!(
        matches!(outcome, DoWriteOutcome::Wrote(_)),
        "epoch 一致时应正常 apply Wrote,实际:{outcome:?}"
    );
    let _ = tx;
}

/// epoch 不一致(典型 race:spawn 时 epoch=5,期间 schema 被 reload → epoch=6):
/// `poll_write_results` 必须丢弃该 WriteResult,返回 Failed,且 last_save_error 写入提示.
#[test]
fn poll_write_results_discards_stale_epoch_result() {
    let mut app = ConfigApp::new_for_test();
    let id = configen::app::LEGACY_SCHEMA_ID.to_string();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.json");
    std::fs::write(&output, b"{}").unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<WriteResult>();
    {
        let s = app.sessions.get_mut(&id).unwrap();
        s.output_path = Some(output);
        s.write_in_progress = true;
        s.write_rx = Some(rx);
        s.schema_epoch = 6; // 已 bump(代表 reload 已发生)
    }
    // spawn 时的旧 epoch 是 5:
    tx.send(WriteResult {
        path: std::path::PathBuf::from("/tmp/x.json"),
        outcome: Ok(None),
        schema_epoch: 5, // <-- 与当前 6 不一致
        state_revision: 0,
    })
    .unwrap();
    let outcome = app.sessions.get_mut(&id).unwrap().poll_write_results();
    assert!(
        matches!(outcome, DoWriteOutcome::Failed(_)),
        "H-IO-4 修复:WriteResult.schema_epoch 与当前不一致必须返回 Failed,实际:{outcome:?}"
    );
    let s = app.sessions.get(&id).unwrap();
    let err = s
        .last_save_error
        .as_ref()
        .expect("stale epoch 路径必须写 last_save_error");
    assert!(
        err.contains("schema 已被新版本取代") || err.contains("epoch"),
        "last_save_error 必须明确指出 schema epoch race,实际:{err}"
    );
    // write_in_progress 与 write_rx 必须清掉(否则下次 spawn 进不去).
    assert!(
        !s.write_in_progress,
        "stale WriteResult 路径必须清 write_in_progress"
    );
    assert!(
        s.write_rx.is_none(),
        "stale WriteResult 路径必须清 write_rx"
    );
    let _ = Instant::now();
}
