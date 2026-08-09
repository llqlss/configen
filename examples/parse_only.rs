//! 仅解析 schema,便于在不启动 GUI 的情况下检查配置.
//!
//! 用法: `cargo run --example parse_only -- path/to/schema.{json,toml}`
//! 文件扩展名决定走 JSON 还是 TOML;`.toml` 走 TOML,其它按 JSON(与运行时一致).

use std::path::PathBuf;

use configen::schema::{default_schema, parse_schema_with_warnings};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("用法: cargo run --example parse_only -- <schema.json|schema.toml>");
        std::process::exit(2);
    }
    let path = PathBuf::from(&args[1]);
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        eprintln!("读取 {} 失败: {e}", path.display());
        std::process::exit(1);
    });
    let (schema, warnings) = parse_schema_with_warnings(&raw, Some(&path));
    // Phase 2:整体解析失败时 parse_schema_with_warnings 已回退 default_schema;
    // 此处仍按是否有告警显示一行诊断,便于在 CI / debug 时定位.
    if !warnings.is_empty() {
        for w in &warnings {
            eprintln!("[warn] {}", w.detail);
        }
    }
    let same_as_default =
        schema.configs == default_schema().configs && schema.title == default_schema().title;
    if same_as_default && !raw.trim().is_empty() {
        eprintln!("注意:已回退到内置默认 schema (输入解析失败)");
    }
    println!("schema parse 成功(非法项已自动丢弃)");
    println!("configs 数量: {}", schema.configs.len());
    for item in &schema.configs {
        println!("  {} ({:?}) = {:?}", item.key, item.r#type, item.default);
    }
    if let Some(out) = &schema.output {
        println!(
            "output.format = {:?}, output.path = {}",
            out.format,
            out.path.display()
        );
    }
}
