//! 启动阶段耗时统计.
//!
//! 独立记录各阶段耗时,便于定位启动瓶颈.设置 `CONFIGEN_QUIET=1` 可隐藏这类诊断日志.
//! 字段使用 `Duration` 而不是 `Instant`,方便测量后聚合到单一 struct.
//!
//! `cjk_font_spawn` 在 `start_with_manifest` / `start_in_legacy_mode` 里测量,
//! 晚于 schema 加载 —— 字体配置的第二个来源就是 `schema.font`,schema 没读进来
//! 就没有它(见 `docs/style-guide.md` §40.2).故这一栏与 schema_load 是串行的,
//! 其余字段同样按调用顺序串行累加.

use std::time::Duration;

/// 启动阶段及总耗时.所有字段使用 `Duration`,便于保持测量精度.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StartupTimings {
    /// 后台 CJK 字体加载线程的 spawn 耗时.异步,与其他阶段并行.
    pub cjk_font_spawn: Duration,
    /// 读取/解析 manifest 或 schema(根据 manifest 是否存在分流).
    pub schema_load: Duration,
    /// 读取 output 并构造 `AppState`(legacy 模式)或仅在内存做 derive(manifest 模式).
    pub state_init: Duration,
    /// 计算 dark_theme / previous_window_size / pending_viewport_cmds 等派生值.
    pub derived: Duration,
    /// 构造 ConfigApp struct 及填充内部容器(IndexMap / IndexSet).
    pub struct_init: Duration,
    /// 在需要时执行启动写盘(legacy + auto 模式 + output 已配置).
    pub first_flush: Duration,
    /// 整个 `ConfigApp::new()` 流程的 wall-clock 耗时.
    pub total: Duration,
}

impl StartupTimings {
    /// 格式化为固定字段顺序的单行毫秒数据,便于日志检索和性能对比.
    pub fn format_summary(&self) -> String {
        // 统一转为毫秒可避免 Duration 的 Debug 输出随数量级改变单位.
        format!(
            "cjk_spawn={:.2}ms schema={:.2}ms state={:.2}ms derived={:.2}ms struct={:.2}ms flush={:.2}ms total={:.2}ms",
            self.cjk_font_spawn.as_secs_f64() * 1000.0,
            self.schema_load.as_secs_f64() * 1000.0,
            self.state_init.as_secs_f64() * 1000.0,
            self.derived.as_secs_f64() * 1000.0,
            self.struct_init.as_secs_f64() * 1000.0,
            self.first_flush.as_secs_f64() * 1000.0,
            self.total.as_secs_f64() * 1000.0,
        )
    }
}
