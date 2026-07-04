use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use directories::UserDirs;

use crate::schema::{default_schema, parse_schema, ConfigSchema};
use crate::state::AppState;

/// 4 级回退查找 schema 路径。返回 (path, found)。
pub fn locate_schema() -> (Option<PathBuf>, Vec<PathBuf>) {
    let mut tried = Vec::new();

    if let Ok(p) = std::env::var("CONFIGEN_SCHEMA") {
        let pb = PathBuf::from(p);
        tried.push(pb.clone());
        if pb.is_file() {
            return (Some(pb), tried);
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        let pb = cwd.join("schema.json");
        tried.push(pb.clone());
        if pb.is_file() {
            return (Some(pb), tried);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let pb = dir.join("schema.json");
            tried.push(pb.clone());
            if pb.is_file() {
                return (Some(pb), tried);
            }
        }
    }

    if let Some(home) = UserDirs::new().map(|u| u.home_dir().to_path_buf()) {
        let pb = home.join("configen").join("schema.json");
        tried.push(pb.clone());
        if pb.is_file() {
            return (Some(pb), tried);
        }
    }

    (None, tried)
}

/// 加载 schema：按 4 级回退；全部失败时使用默认 schema 并把过程报告到 stderr。
pub fn load_schema() -> (ConfigSchema, SchemaSource) {
    let (path_opt, tried) = locate_schema();
    if let Some(path) = path_opt {
        match fs::read_to_string(&path) {
            Ok(raw) => {
                let schema = parse_schema(&raw);
                return (schema, SchemaSource::File(path));
            }
            Err(e) => {
                eprintln!("[configen] 读取 {} 失败: {e}，使用内置默认", path.display());
            }
        }
    } else {
        eprintln!(
            "[configen] 未找到 schema.json（已尝试 {} 个位置），使用内置默认",
            tried.len()
        );
    }
    (default_schema(), SchemaSource::Builtin)
}

#[derive(Debug, Clone)]
pub enum SchemaSource {
    File(PathBuf),
    Builtin,
}

impl SchemaSource {
    pub fn label(&self) -> String {
        match self {
            SchemaSource::File(p) => format!("schema: {}", p.display()),
            SchemaSource::Builtin => "schema: 内置默认".into(),
        }
    }
}

/// 写入 output.json：缩进 2 空格；按 schema 顺序输出 key。
pub fn write_output(
    path: &Path,
    schema: &ConfigSchema,
    state: &AppState,
) -> Result<()> {
    let mut obj = serde_json::Map::new();
    for (k, v) in state.ordered_pairs(schema) {
        obj.insert(k.to_string(), v.clone());
    }
    let body = serde_json::to_vec_pretty(&serde_json::Value::Object(obj))
        .context("序列化 output JSON 失败")?;
    let mut f = fs::File::create(path)
        .with_context(|| format!("创建 {} 失败", path.display()))?;
    f.write_all(&body)
        .with_context(|| format!("写入 {} 失败", path.display()))?;
    f.write_all(b"\n").ok();
    Ok(())
}
