//! `ConfigItem` / `ConfigGroup` 的方法实现按职责拆分到 4 个文件.
//!
//! 类型定义(`struct ConfigItem` / `struct ConfigGroup`)仍留在父级 `crate::schema`,
//! 因为它们还伴随 `WindowConfig` / `ShellCommand` / `ConfigSchema` 等一同被序列化,
//! 保留在 mod.rs 可让 schema 的"类型集合"集中可见.
//!
//! 模块划分:
//! - [`core`]:       `new()` + 链式 setter(`with_*`).
//! - [`display`]:    展示层 getter:`label_color` / `effective_multiline*` 等.
//! - [`enums`]:      字符串字段 → 强类型枚举(`*_kind` 方法 + 关联 enum 定义).
//! - [`visibility`]: `is_visible(state)` — 字段/容器在 UI 中是否应该渲染.

pub mod core;
pub mod display;
pub mod enums;
pub mod visibility;
