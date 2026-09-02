//! 快速样式预设常量与默认值常量.
//!
//! 集中托管 [`crate::schema::ConfigItem`] / [`crate::schema::ConfigGroup`]
//! 的 `preset` 字段合法值,以及 accent / radius / border_width 在缺省时回退的默认值.
//!
//! 抽出这些常量到这里的目的:
//! - 避免与 `ConfigGroup` struct 的 section header 形成"描述 X 但 X 不紧接着定义"的
//!   悬空注释(参见 5868eea 清理的反模式).
//! - 任何字段默认值变更都集中在一处,便于追责与 review.
//! - 后续新增 preset 时不再污染 `schema/mod.rs` 主体.
//!
//! 与 `ConfigItem` / `ConfigGroup` 的语义对齐由 `impl_shared_style_accessors!`
//! macro 在两个 struct 上同时生成访问器保证(单 body 来源,零 drift 风险).

/// 快速样式预设常量(字符串字面量).解析时大小写不敏感,未知字符串静默忽略.
pub const PRESET_CARD: &str = "card";
pub const PRESET_FLAT: &str = "flat";
pub const PRESET_UNDERLINED: &str = "underlined";
pub const PRESET_BORDERED: &str = "bordered";
pub const PRESET_MINIMAL: &str = "minimal";

/// 默认左侧色条宽度(像素).`accent` 设了颜色但没设宽度时使用.
pub const DEFAULT_ACCENT_WIDTH: f32 = 4.0;

/// 默认圆角半径(像素).`preset="card"` / `"bordered"` 未设 radius 时使用.
pub const DEFAULT_PRESET_RADIUS: f32 = 4.0;

/// 默认边框宽度(像素).预设使用.
pub const DEFAULT_PRESET_BORDER_WIDTH: f32 = 1.0;
