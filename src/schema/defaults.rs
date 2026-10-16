//! 默认值常量.
//!
//! 集中托管 [`crate::schema::ConfigItem`] / [`crate::schema::ConfigGroup`]
//! 在样式字段缺省时回退的默认值(accent / radius / border_width).
//!
//! 抽出这些常量到这里的目的:
//! - 避免与 `ConfigGroup` struct 的 section header 形成"描述 X 但 X 不紧接着定义"的
//!   悬空注释(参见 5868eea 清理的反模式).
//! - 任何字段默认值变更都集中在一处,便于追责与 review.
//! - 后续新增默认尺寸常量时不再污染 `schema/mod.rs` 主体.
//!
//! preset 字符串的字面量故意留在 [`crate::schema::impl_shared_style_accessors!`] macro
//! 内部 —— 用户实际输入的字符串就是该字面量,抽到常量反而引入 indirection 且
//! 容易让"宏 body vs 常量"两者 drift.

/// 默认左侧色条宽度(像素).`accent` 设了颜色但没设宽度时使用.
pub const DEFAULT_ACCENT_WIDTH: f32 = 4.0;

/// 默认圆角半径(像素).`preset="card"` / `"bordered"` 未设 radius 时使用.
pub const DEFAULT_PRESET_RADIUS: f32 = 4.0;

/// 默认边框宽度(像素).预设使用.
pub const DEFAULT_PRESET_BORDER_WIDTH: f32 = 1.0;

// `disabled = true` 且没写 `disabled_tooltip` 时 hover 显示的那句说明,文案在
// `locales/*.toml` 的 `form.locked_hover` —— 它是要显示给用户的一句话,不是常量.
// (灰掉一个控件等于「你能看见但改不了」,不给理由用户只会以为是 bug.)
