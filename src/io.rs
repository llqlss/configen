use crate::info;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result};
use directories::UserDirs;

use crate::schema::{
    default_schema, parse_schema_with_warnings, ConfigSchema, OutputConfig, SchemaLoadWarning,
};
use crate::state::AppState;

/// 4 级回退查找 schema 路径。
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

/// 加载 schema（带告警）。
///
/// 行为与 `load_schema` 一致，但额外返回 `Option<SchemaLoadWarning>`，
/// 让 UI 能在启动时弹窗提示用户 schema 解析/读取失败。
/// - 找不到任何 schema.json → `None`（首次运行正常路径，不打扰用户）
/// - 找到了但 JSON 解析失败 → `Some(Parse)`（用户最关心的场景）
/// - 找到了但 IO 失败（权限等）→ `Some(Read)`
pub fn load_schema_with_warning() -> (ConfigSchema, SchemaSource, Option<SchemaLoadWarning>) {
    let (path_opt, tried) = locate_schema();
    if let Some(path) = path_opt {
        match fs::read_to_string(&path) {
            Ok(raw) => {
                let (schema, warnings) = parse_schema_with_warnings(&raw, Some(&path));
                // 只挑"整体解析失败"的告警；单项丢弃的继续走 log，不弹窗
                let warning = warnings
                    .into_iter()
                    .find(|w| w.kind == crate::schema::SchemaLoadWarningKind::Parse);
                return (schema, SchemaSource::File(path), warning);
            }
            Err(e) => {
                info!("读取 {} 失败: {e}，使用内置默认", path.display());
                return (
                    default_schema(),
                    SchemaSource::Builtin,
                    Some(SchemaLoadWarning {
                        kind: crate::schema::SchemaLoadWarningKind::Read,
                        path: Some(path),
                        detail: format!("{e}"),
                    }),
                );
            }
        }
    } else {
        info!(
            "未找到 schema.json（已尝试 {} 个位置），使用内置默认",
            tried.len()
        );
    }
    (default_schema(), SchemaSource::Builtin, None)
}

/// 加载 schema：按 4 级回退；全部失败时使用默认 schema。
/// 不返回告警（保留旧 API；新代码用 `load_schema_with_warning`）。
pub fn load_schema() -> (ConfigSchema, SchemaSource) {
    let (s, src, _warn) = load_schema_with_warning();
    (s, src)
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

/// 写入 output 文件：缩进 2 空格；按 schema 顺序输出 key；必要时创建父目录。
pub fn write_output(
    path: &Path,
    schema: &ConfigSchema,
    state: &AppState,
    create_parents: bool,
) -> Result<()> {
    if create_parents {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("创建父目录 {} 失败", parent.display()))?;
            }
        }
    }

    let mut obj = serde_json::Map::new();
    for (k, v) in state.ordered_pairs(schema) {
        obj.insert(k.to_string(), v.clone());
    }
    let body = serde_json::to_vec_pretty(&serde_json::Value::Object(obj))
        .context("序列化 output JSON 失败")?;
    let mut f = fs::File::create(path).with_context(|| format!("创建 {} 失败", path.display()))?;
    f.write_all(&body)
        .with_context(|| format!("写入 {} 失败", path.display()))?;
    f.write_all(b"\n").ok();
    Ok(())
}

/// 辅助：从 OutputConfig 直接调 write_output
pub fn write_output_from_cfg(
    cfg: &OutputConfig,
    schema: &ConfigSchema,
    state: &AppState,
) -> Result<()> {
    write_output(&cfg.path, schema, state, cfg.create_parents)
}

/// 从 output 文件读出已存在的 values（HashMap）。
/// 顶层必须是 object；非 object 返回错误。
/// **不**校验 key 是否在 schema 中——由调用方（from_schema_with_overrides）过滤。
pub fn read_output(path: &Path) -> Result<std::collections::HashMap<String, serde_json::Value>> {
    let raw = fs::read_to_string(path).with_context(|| format!("读取 {} 失败", path.display()))?;
    let v: serde_json::Value = serde_json::from_str(&raw).context("解析 output JSON 失败")?;
    let obj = v
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("output 顶层必须是 object"))?;
    Ok(obj.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}

/// 抽象的 reveal 执行器，让测试可以注入 mock（不真的去 fork `open -R` 弹 Finder）。
pub trait RevealExecutor {
    fn reveal(&self, target: &Path) -> Result<()>;
}

/// 默认实现：fork 系统命令在文件管理器中定位目标。
/// - macOS：`open -R <path>` —— Finder 中高亮选中（路径不存在时高亮最近父目录）
/// - Windows：`explorer /select,<path>`
/// - Linux：尽力 `xdg-open <parent>`（多数发行版的文件管理器）
pub struct SystemReveal;

impl RevealExecutor for SystemReveal {
    fn reveal(&self, target: &Path) -> Result<()> {
        let (cmd, args): (&str, Vec<String>) = {
            #[cfg(target_os = "macos")]
            {
                (
                    "open",
                    vec!["-R".into(), target.to_string_lossy().into_owned()],
                )
            }
            #[cfg(target_os = "windows")]
            {
                // explorer 需要完整路径，不能用 to_string_lossy 拿不规范的 Unicode
                ("explorer", vec![format!("/select,{}", target.display())])
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                // Linux：reveal 父目录；用户需要再点一次进入
                let final_target = target.parent().unwrap_or(target);
                (
                    "xdg-open",
                    vec![final_target.to_string_lossy().into_owned()],
                )
            }
        };
        let status = std::process::Command::new(cmd)
            .args(&args)
            .status()
            .with_context(|| format!("启动 {cmd} 失败"))?;
        if !status.success() {
            anyhow::bail!("{cmd} 退出码 {status:?}");
        }
        Ok(())
    }
}

/// 纯函数：把任意输入 path 解析成一个最适合 reveal 的目标。
/// 规则：
/// - 空路径 → None
/// - 存在 → Some(path)
/// - 不存在但有存在的父目录 → Some(parent)
/// - 都不存在 → None（让调用方决定是否仍要尝试）
pub fn reveal_target(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    if path.exists() {
        return Some(path.to_path_buf());
    }
    path.parent()
        .filter(|p| !p.as_os_str().is_empty() && p.exists())
        .map(|p| p.to_path_buf())
}

/// 在系统文件管理器中定位（reveal）一个路径。
/// 文件不存在时优雅退化：`reveal_target()` 会解析到最近存在的父目录。
/// 返回任何错误（命令找不到、IO 错误）让调用方用 toast 反馈。
pub fn reveal_in_file_manager(path: &Path) -> Result<()> {
    reveal_in_file_manager_with(path, &SystemReveal)
}

pub fn reveal_in_file_manager_with(path: &Path, exec: &impl RevealExecutor) -> Result<()> {
    let target =
        reveal_target(path).ok_or_else(|| anyhow::anyhow!("路径为空或无父目录可 reveal"))?;
    exec.reveal(&target)
}

/// 读文件 mtime（如果文件不存在或权限不足返回 None）。
/// 用于检测外部编辑器修改 schema.json 后自动重载。
pub fn read_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}
