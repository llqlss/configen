//! 只 parse schema 不启动 GUI 的 demo
//!
//! 用法：cargo run --example parse_only -- path/to/schema.json

use std::path::PathBuf;

use configen::schema::parse_schema;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("用法: cargo run --example parse_only -- <schema.json>");
        std::process::exit(2);
    }
    let path = PathBuf::from(&args[1]);
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| {
            eprintln!("读取 {} 失败: {e}", path.display());
            std::process::exit(1);
        });
    let schema = parse_schema(&raw);
    println!("schema parse 成功（非法项已自动丢弃）");
    println!("configs 数量: {}", schema.configs.len());
    for item in &schema.configs {
        println!("  {} ({:?}) = {:?}", item.key, item.r#type, item.default);
    }
}
