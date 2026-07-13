//! 启动阶段耗时统计.
//!
//! 独立记录 schema 加载/状态初始化/派生数据/结构体构造和首次写盘,
//! 便于定位启动瓶颈.设置 `CONFIGEN_QUIET=1` 可隐藏这类诊断日志.

use std::time::Duration;

/// 启动阶段及总耗时.所有字段使用 `Duration`,便于保持测量精度.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StartupTimings {
    /// 读取/解析并校验 schema.
    pub schema_load: Duration,
    /// 读取 output 并构造应用状态.
    pub state_init: Duration,
    /// 计算主题/mtime 和启动写盘条件.
    pub derived: Duration,
    /// 构造应用对象和线程通信通道.
    pub struct_init: Duration,
    /// 在需要时执行启动写盘.
    pub first_flush: Duration,
    /// 整个 `ConfigApp::new()` 的耗时.
    pub total: Duration,
}

impl StartupTimings {
    /// 格式化为固定字段顺序的单行毫秒数据,便于日志检索和性能对比.
    pub fn format_summary(&self) -> String {
        // 统一转为毫秒可避免 Duration 的 Debug 输出随数量级改变单位.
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
