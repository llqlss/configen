//! 编译期注入的元数据常量.
//!
//! - `VERSION`:`build.rs` 从仓库根 `VERSION` 文件读取并通过 `cargo:rustc-env=CONFIGEN_VERSION=...`
//!   注入,源码与 Makefile / CI / 文档共用同一个真相源.
//! - `NAME`:`env!("CARGO_PKG_NAME")` 由 Cargo 自动注入,来自 `[package].name`.
//!
//! 发布流程必须同步更新两个文件:`VERSION`(供 build.rs / tooling 读)与
//! `Cargo.toml` 的 `[package].version`(供 `cargo publish` / crates.io 读).

/// 编译期注入的版本字符串,来源 `VERSION` 文件.
pub const VERSION: &str = env!("CONFIGEN_VERSION");

/// 编译期注入的 crate 名称,来源 `Cargo.toml` 的 `[package].name`.
pub const NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
    use super::*;

    /// 编译期注入的 VERSION 字符串必须非空,且与 `VERSION` 文件一致.
    // 测试本身是 `const` 值验证 — 编译能过即代表 env! 解析成功,运行时再校
    // 对一次防止 `build.rs` 意外返回空串 / 多余空白.
    #[test]
    fn version_matches_version_file() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("VERSION");
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("读取 {} 失败: {err}", path.display()));
        let expected = raw.trim();
        assert_eq!(VERSION, expected);
        assert!(!VERSION.is_empty(), "VERSION 字符串不能为空");
    }

    #[test]
    fn name_injected_from_cargo() {
        assert_eq!(NAME, "configen");
    }
}
