//! 验证 StartupTimings 的数据结构和稳定输出格式.

use std::time::Duration;

/// format_summary 应包含所有 7 个阶段名 + duration 字符串
/// (用户/GPT 调优时第一眼能看到的格式)
#[test]
fn startup_timings_format_summary_includes_all_phases() {
    use configen::telemetry::StartupTimings;
    let t = StartupTimings {
        cjk_font_spawn: Duration::from_micros(200),
        schema_load: Duration::from_millis(2),
        state_init: Duration::from_millis(3),
        derived: Duration::from_micros(100),
        struct_init: Duration::from_micros(50),
        first_flush: Duration::from_millis(1),
        total: Duration::from_millis(7),
    };
    let s = t.format_summary();
    // 7 个 phase 名都应出现
    assert!(s.contains("cjk_spawn="), "应含 cjk_spawn= prefix: {s}");
    assert!(s.contains("schema="), "应含 schema= prefix: {s}");
    assert!(s.contains("state="), "应含 state= prefix: {s}");
    assert!(s.contains("derived="), "应含 derived= prefix: {s}");
    assert!(s.contains("struct="), "应含 struct= prefix: {s}");
    assert!(s.contains("flush="), "应含 flush= prefix: {s}");
    assert!(s.contains("total="), "应含 total= prefix: {s}");
}

/// format_summary 输出稳定(grep 友好,易写监控脚本)
#[test]
fn startup_timings_format_summary_is_stable() {
    use configen::telemetry::StartupTimings;
    let t = StartupTimings {
        cjk_font_spawn: Duration::from_micros(1),
        schema_load: Duration::from_millis(1),
        state_init: Duration::from_millis(1),
        derived: Duration::from_micros(1),
        struct_init: Duration::from_micros(1),
        first_flush: Duration::from_millis(1),
        total: Duration::from_millis(1),
    };
    let s = t.format_summary();
    // 不要有 \n(单行输出,log 分析友好)
    assert!(!s.contains('\n'), "format_summary 应是单行: {s:?}");
}
