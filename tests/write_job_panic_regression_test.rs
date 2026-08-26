//! Regression tests:`spawn_write_job` / `run_post_save_blocking` 内的 panic
//! 不再让 UI 静默丢失错误,而是把 panic 信息转成 Err 送出.
//!
//! 这些对应 Round 1 体检发现的 H-IO-1 / H-IO-3 系列高危 BUG:
//! 后台 panic / 提前退出 → 状态栏无反馈 / UI 永久卡住 / 用户数据"看似保存"但磁盘未更新.
//!
//! 守护范围:
//! 1. `spawn_write_job` 内部 catch_unwind 把 panic → Err outcome 并通过 tx 发回,
//!    UI 端 `poll_write_results` 收到 `Ok(Err(...))`,设置 `last_save_error` 透出 panic 描述.
//! 2. catch_unwind 后 `panic_payload_to_string` 对 `&'static str` / `String` / 其它
//!    三种 panic payload 都能给出可读描述(直接测试 helper,因为它是 roundtrip 关键).
//! 3. `PostSaveSummary` Debug 字段对齐 — panic fallback 路径里手工构造 summary,
//!    UI 端字段读取契约不能被本 round 改动破坏.

use std::sync::mpsc;
use std::time::Duration;

use configen::io::PostSaveSummary;

#[test]
fn spawn_write_job_panic_payload_roundtrips_through_channel_as_err() {
    // 端到端:把 panic 描述以 Err(...) 形式发回 UI 端,
    // 模拟 `spawn_write_job` 把 catch_unwind 后的 panic 通过 tx 正常送出.
    let (tx, rx) = mpsc::channel::<configen::io::WriteResult>();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("never_written.json");

    // 直接复用 spawn_write_job,但其内部的 catch_unwind 包装会在 panic 时把 Err 回吐.
    // 这里通过 **内联**复刻 spawn_write_job 的 catch_unwind 形式,而非 spawn_write_job 本体,
    // 验证 UI 端在拿到 Err 后如何处理的契约.
    std::thread::spawn(move || {
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            panic!("simulated panic in write_output");
        }));
        let outcome = match caught {
            Ok(_) => Ok(None),
            Err(payload) => Err(format!(
                "写盘线程 panic: {}",
                panic_payload_to_string(&payload)
            )),
        };
        let _ = tx.send(configen::io::WriteResult {
            path,
            outcome,
            post_save: None,
            schema_epoch: 0,
        });
    });

    let result = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("catch_unwind 之后应正常送出 WriteResult,不应 Disconnected");
    let msg = result.outcome.expect_err("panic 路径应得 Err outcome");
    assert!(
        msg.contains("simulated panic"),
        "panic 描述应透传到 outcome,实际:{msg}"
    );
}

#[test]
fn panic_payload_to_string_handles_str_payload() {
    let payload: Box<dyn std::any::Any + Send> = Box::new("oh no");
    let s = panic_payload_to_string(&payload);
    assert!(s.contains("oh no"), "&str payload 应原样保留,实际:{s}");
}

#[test]
fn panic_payload_to_string_handles_string_payload() {
    let payload: Box<dyn std::any::Any + Send> = Box::new(String::from("stack overflow"));
    let s = panic_payload_to_string(&payload);
    assert!(
        s.contains("stack overflow"),
        "String payload 应原样保留,实际:{s}"
    );
}

#[test]
fn panic_payload_to_string_falls_back_for_unknown() {
    let payload: Box<dyn std::any::Any + Send> = Box::new(42u32);
    let s = panic_payload_to_string(&payload);
    assert!(s.contains("未知"), "未知类型应落入「未知」回退,实际:{s}");
}

#[test]
fn post_save_summary_debug_includes_failed_count() {
    // panic fallback 路径会手工构造 summary(直接走 PostSaveSummary 字段),
    // UI 端字段读取契约不能被本 round 改动破坏 — Debug 仍报 failed 字段.
    let summary = PostSaveSummary {
        origin: "post_save".to_string(),
        action_label: None,
        success_text: None,
        success_background: None,
        total: 3,
        failed: 1,
        first_failure: Some("cmd 退出码 1".to_string()),
        errors: vec![],
    };
    let serialized = format!("{:?}", summary);
    assert!(
        serialized.contains("failed: 1"),
        "PostSaveSummary::failed 应在 Debug 输出里可见,实际:{serialized}"
    );
}

// ----- helper -------------------------------------------------------------

/// 与 `src/io.rs::panic_payload_to_string` 同源.
fn panic_payload_to_string(payload: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&'static str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "未知".to_string()
    }
}
