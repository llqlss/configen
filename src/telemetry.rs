//! 启动期分阶段 telemetry
//!
//! 拆分 R5 之前 `ConfigApp::new()` 末尾的 "总耗时" 一句话,
// 拆成 5 个阶段的耗时,让 dev / 调优时能定位慢在哪一环.
//!
//! ## 5 个阶段(以耗时占比从大到小排,见 `ConfigApp::new()`)
//!
//! | phase        | 内容                                       | 典型耗时(本机 dev)|
//! |--------------|-------------------------------------------|--------------------|
//! | `schema_load`  | 读 schema.json + 解析 + 校验 + fallback   | ~1-2 ms            |
//! | `state_init`   | from_schema_with_overrides + read_output   | ~0.5-1 ms          |
//! | `derived`      | dark_theme + schema_mtime + me_dirty 计算  | <0.1 ms            |
//! | `struct_init`  | `Self { ... }` 字面量 + mpsc channel        | <0.1 ms            |
//! | `first_flush`  | 启动期 `flush_if_dirty()` 主动写盘         | 0-1 ms             |
//! | `total`        | 上面 5 阶段 + 其他 init 间隙(channel 创建等)| ~2-5 ms           |
//!
//! ## 用法
//!
//! `ConfigApp::new()` 内部累计 5 个 phase,函数末尾打一条 log:
//!   `[启动 telemetry] schema=1.23ms state=0.45ms derived=0.02ms struct=0.01ms flush=0.00ms total=1.71ms`
//! `CONFIGEN_QUIET=1` 时被现有 `log::info!` 宏静默,不会打扰 .app GUI 启动.
//!
//! 测试覆盖见 `tests/telemetry_test.rs` ---- 测数据结构 + format 稳定性,
//! 启动期本身(CPU 时间测量)的测试覆盖有限.

use std::time::Duration;

/// 5 个启动阶段 + 总耗时.所有字段都是 `Duration`(u64 nanos),
/// `Duration::default()` / `Duration::ZERO` 都是 0ns.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StartupTimings {
    /// 阶段 1:读 `schema.json` + 解析 JSON + 校验 + fallback 到默认 schema
    pub schema_load: Duration,
    /// 阶段 2:`AppState::from_schema_with_overrides` 或 `from_schema` + 读 output 文件
    pub state_init: Duration,
    /// 阶段 3:`dark_theme` + `schema_mtime` + `me_dirty_at_start` 派生计算
    pub derived: Duration,
    /// 阶段 4:`Self { ... }` 字面量构造 + mpsc channel 创建
    pub struct_init: Duration,
    /// 阶段 5:启动期 `flush_if_dirty()`(仅当 output_path 已配置时)
    pub first_flush: Duration,
    /// 整个 `ConfigApp::new()` 耗时(5 阶段 + 其他 init 间隙)
    pub total: Duration,
}

impl StartupTimings {
    /// 格式化成单行字符串(grep 友好,易写监控脚本).
    ///
    /// 输出格式(单位 `Duration` 默认 = "1.23ms" / "456ns" / "1.5µs" 等):
    /// ```text
    /// schema=1.23ms state=0.45ms derived=120ns struct=80ns flush=200ns total=2.10ms
    /// ```
    pub fn format_summary(&self) -> String {
        // Duration 只有 Debug 没有 Display,所以不能直接用 {:.2}.
        // 改成显式 as_secs_f64() 转 ms,统一单位为 ms,精度 .2(微秒级).
        // 子 ms 的会显示 "0.12ms" 这种,>1s 的会显示 "1234.56ms".
        format!(
            "schema={:.2}ms state={:.2}ms derived={:.2}ms struct={:.2}ms flush={:.2}ms total={:.2}ms",
            self.schema_load.as_secs_f64() * 1000.0,
            self.state_init.as_secs_f64() * 1000.0,
            self.derived.as_secs_f64() * 1000.0,
            self.struct_init.as_secs_f64() * 1000.0,
            self.first_flush.as_secs_f64() * 1000.0,
            self.total.as_secs_f64() * 1000.0,
        )
    }
}
