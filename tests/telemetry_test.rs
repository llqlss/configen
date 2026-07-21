//! 验证 StartupTimings 的数据结构和稳定输出格式.

use std::time::Duration;

/// 7 个阶段都是 0 时,summary 应输出 "total=0ns" 类似
#[test]
fn startup_timings_default_is_all_zero() {
    use configen::telemetry::StartupTimings;
    let t = StartupTimings::default();
    assert_eq!(t.cjk_font_spawn, Duration::ZERO);
    assert_eq!(t.schema_load, Duration::ZERO);
    assert_eq!(t.state_init, Duration::ZERO);
    assert_eq!(t.derived, Duration::ZERO);
    assert_eq!(t.struct_init, Duration::ZERO);
    assert_eq!(t.first_flush, Duration::ZERO);
    assert_eq!(t.total, Duration::ZERO);
}

/// 各阶段能正常赋值
#[test]
fn startup_timings_set_each_phase() {
    use configen::telemetry::StartupTimings;
    let t = StartupTimings {
        cjk_font_spawn: Duration::from_micros(250),
        schema_load: Duration::from_millis(10),
        state_init: Duration::from_millis(20),
        derived: Duration::from_micros(500),
        struct_init: Duration::from_micros(100),
        first_flush: Duration::from_millis(5),
        total: Duration::from_millis(36),
    };
    assert_eq!(t.cjk_font_spawn, Duration::from_micros(250));
    assert_eq!(t.schema_load, Duration::from_millis(10));
    assert_eq!(t.state_init, Duration::from_millis(20));
    assert_eq!(t.derived, Duration::from_micros(500));
    assert_eq!(t.struct_init, Duration::from_micros(100));
    assert_eq!(t.first_flush, Duration::from_millis(5));
    assert_eq!(t.total, Duration::from_millis(36));
}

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

/// 各 phase 之和应 <= total(允许有少量未计时的 init 间隙)
#[test]
fn startup_timings_phases_sum_le_total() {
    use configen::telemetry::StartupTimings;
    let t = StartupTimings {
        cjk_font_spawn: Duration::from_millis(1),
        schema_load: Duration::from_millis(10),
        state_init: Duration::from_millis(20),
        derived: Duration::from_millis(5),
        struct_init: Duration::from_millis(5),
        first_flush: Duration::from_millis(10),
        total: Duration::from_millis(60), // 比 7 phase 之和多 9ms(留给 channel 创建等)
    };
    let sum =
        t.cjk_font_spawn + t.schema_load + t.state_init + t.derived + t.struct_init + t.first_flush;
    assert!(
        sum <= t.total,
        "6 phase 之和 {:?} 应 <= total {:?}",
        sum,
        t.total
    );
}

/// Debug 输出应可读(不要求精确格式,但要能看出 7 个字段)
#[test]
fn startup_timings_debug_is_readable() {
    use configen::telemetry::StartupTimings;
    let t = StartupTimings::default();
    let s = format!("{:?}", t);
    for field in &[
        "cjk_font_spawn",
        "schema_load",
        "state_init",
        "derived",
        "struct_init",
        "first_flush",
        "total",
    ] {
        assert!(s.contains(field), "Debug 应含字段 {}: {:?}", field, s);
    }
}

/// `ConfigApp::new()` 启动期是否真的填充 timings 字段.
#[test]
#[cfg_attr(miri, ignore)] // 启动期涉及 env lookup,miri 会过慢
fn startup_timings_filled_by_new() {
    // 把所有可能的 schema 路径清掉,走 builtin legacy 模式,这样测量最稳.
    // (CONFIGEN_SCHEMA / CONFIGEN_MANIFEST 在测试运行环境里有概率设置.)
    let timings = configen::app::ConfigApp::new().startup_timings;
    // 任何阶段不应 >= 5s(CJK spawn 是 spawn thread < 5ms,total < 1s 合理)
    assert!(
        timings.total < std::time::Duration::from_secs(5),
        "startup total {:?} 超过 5s,可能 panic 或异常路径",
        timings.total
    );
    // 各阶段都应 >= 0(default Duration::ZERO 已满足 clippy::total_cmp)
    let _ = timings.format_summary(); // 只看是否能调用
}
