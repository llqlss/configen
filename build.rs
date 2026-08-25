//! 把仓库根 `VERSION` 文件的内容作为 `CONFIGEN_VERSION` 环境变量注入到编译期.
//!
//! 设计:VERSION 文件是版本号的**单一真相源**(供 Makefile / CI / 文档 / release 脚本读取).
//! `Cargo.toml` 的 `[package].version` 字段由 release 流程同步更新(Cargo 强制要求,
//! `cargo build` / `cargo publish` / crates.io 都不会读 build.rs 也不会读 VERSION 文件).
//!
//! 调用方通过 `env!("CONFIGEN_VERSION")` 在 `src/info.rs` 拿到值,无需运行时 IO.
use std::fs;
use std::path::Path;

fn main() {
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    let version_path = Path::new(manifest_dir).join("VERSION");
    // 改 VERSION 时触发增量重建,无需清缓存.
    println!("cargo:rerun-if-changed={}", version_path.display());

    let raw = fs::read_to_string(&version_path).unwrap_or_else(|err| {
        panic!(
            "build.rs: 读取 VERSION 文件失败 ({}): {err}.\n\
             VERSION 文件必须位于 package 根目录,内容为单行 semver 字符串 (例: 0.2.0).",
            version_path.display()
        )
    });
    let version = raw.trim();
    if version.is_empty() {
        panic!(
            "build.rs: VERSION 文件为空 ({}).\n\
             请写入 semver 字符串,例如 `0.2.0`.",
            version_path.display()
        );
    }
    println!("cargo:rustc-env=CONFIGEN_VERSION={version}");
}
