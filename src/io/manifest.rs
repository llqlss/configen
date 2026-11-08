use std::fs;
use std::path::{Path, PathBuf};

use crate::info;
use crate::schema::{MANIFEST_VERSION, Manifest, ManifestError, expand_tilde};

/// 配置文件格式识别.
///
/// Phase 1 仅支持 **JSON** 与 **TOML**.扩展名为 `.toml` 时识别为 TOML,
/// 其它任何扩展名(包括 `.json` / 无扩展 / 其它)都视作 JSON 以最大化
/// 向后兼容 — 既存的 `manifest.json` / `schema.json` 用户零行为变化.
///
/// Phase 2 引入 output TOML 支持时本 enum 直接复用,且 `detect_format`
/// 会扩展更多分支(如 envelope 格式、信封 yaml 等).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigenFormat {
    Json,
    Toml,
}

/// 按文件扩展名判定格式(大小写不敏感,与 `parse_schema_with_warnings` 一致).
/// - `.toml` → TOML
/// - 其它(含 `.json` / 无扩展 / 全部不匹配)→ JSON
pub fn detect_format(path: &Path) -> ConfigenFormat {
    match path.extension().and_then(|s| s.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("toml") => ConfigenFormat::Toml,
        _ => ConfigenFormat::Json,
    }
}

/// 定位 legacy schema 文件.薄壳:唯一负责从进程环境取值,
/// 顺序逻辑在 [`locate_legacy_schema_from`] 里(测试注入参数,不改进程环境).
pub fn locate_legacy_schema() -> (Option<PathBuf>, Vec<PathBuf>) {
    locate_legacy_schema_from(
        std::env::var("CONFIGEN_SCHEMA").ok().map(PathBuf::from),
        std::env::current_dir().ok(),
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf)),
        dirs::home_dir(),
    )
}

/// [`locate_legacy_schema`] 的纯函数内核:所有外部输入都是参数,不读进程环境.
///
/// 返回 `(命中路径, 尝试过的全部路径)`.每级先探 `schema.json` 再探 `schema.toml`
/// (JSON 优先);`env_override` 例外 — 显式指定的路径原样使用,不参与扩展名回退.
pub fn locate_legacy_schema_from(
    env_override: Option<PathBuf>,
    cwd: Option<PathBuf>,
    exe_dir: Option<PathBuf>,
    home: Option<PathBuf>,
) -> (Option<PathBuf>, Vec<PathBuf>) {
    // 4 级回退查找,容量上限固定为 8.
    let mut tried = Vec::with_capacity(8);

    // 优先级:.json 优先于 .toml,JSON 用户零行为变化.
    let try_path = |dir: &Path, tried: &mut Vec<PathBuf>| -> Option<PathBuf> {
        for ext in ["json", "toml"] {
            let pb = dir.join(format!("schema.{ext}"));
            tried.push(pb.clone());
            if pb.is_file() {
                return Some(pb);
            }
        }
        None
    };

    if let Some(pb) = env_override {
        tried.push(pb.clone());
        if pb.is_file() {
            return (Some(pb), tried);
        }
    }

    for dir in [cwd, exe_dir, home.map(|h| h.join("configen"))]
        .into_iter()
        .flatten()
    {
        if let Some(found) = try_path(&dir, &mut tried) {
            return (Some(found), tried);
        }
    }

    (None, tried)
}

/// Manifest 默认存储路径查找顺序(跟 `locate_legacy_schema` 完全对称的 4 级):
/// 1. `$CONFIGEN_MANIFEST`(若设)
/// 2. `<cwd>/manifest.json`
/// 3. `<exe_dir>/manifest.json`
/// 4. `~/configen/manifest.json`
///
/// Phase 1 起,manifest 可以是 JSON 或 TOML — 默认路径按"JSON 优先、TOML 次之"
/// 在每级查找里同时 push 两份;`load_manifest_with_warning` 按顺序取首个
/// 实际存在的文件,json 命中优先于 toml,行为对既存 JSON 用户零变化.
///
/// 读侧遍历此列表取首个命中;写侧只写到"实际加载成功"的路径(不创建空 manifest).
///
/// 本函数是薄壳:唯一负责从进程环境(env / cwd / exe / home)取值,
/// 真正的顺序逻辑在纯函数 [`manifest_paths_from`] 里 — 测试注入参数即可,
/// 无需 `unsafe set_var` 改进程级环境(那在多线程测试进程里是数据竞争).
pub fn default_manifest_paths() -> Vec<PathBuf> {
    manifest_paths_from(
        std::env::var("CONFIGEN_MANIFEST").ok().map(PathBuf::from),
        std::env::current_dir().ok(),
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf)),
        dirs::home_dir(),
    )
}

/// [`default_manifest_paths`] 的纯函数内核:所有外部输入都是参数,不读进程环境.
///
/// 每级传 `None` 表示该级不可用(跳过);每级都先 push `.json` 再 push `.toml`
/// (JSON 优先),`env_override` 例外 — 用户显式指定的路径原样使用,不加扩展名.
pub fn manifest_paths_from(
    env_override: Option<PathBuf>,
    cwd: Option<PathBuf>,
    exe_dir: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Vec<PathBuf> {
    // 与 schema 对称的 4 级查找,JSON 优先 .toml 在后.
    let mut paths = Vec::with_capacity(8);
    if let Some(p) = env_override {
        paths.push(p);
    }
    for dir in [cwd, exe_dir, home.map(|h| h.join("configen"))]
        .into_iter()
        .flatten()
    {
        for ext in ["json", "toml"] {
            paths.push(dir.join(format!("manifest.{ext}")));
        }
    }
    paths
}

/// 加载 manifest:返回 `(Option<Manifest>, Option<ManifestError>, Option<PathBuf>)`.
/// - `(None, None, None)`:未找到 manifest 文件 → 启动走 legacy(不创建空 manifest).
/// - `(Some(m), None, Some(path))`:成功,path 为实际加载的文件路径(供写入侧使用).
/// - `(Some(m), Some(err), Some(path))`:**加载成功但已修正**(目前只有重复 id 改名)
///   → 照常走 manifest 模式 + 弹非致命告警.调用方用 [`ManifestError::is_fatal`] 区分.
/// - `(None, Some(err), _)`:找到但解析失败或版本不匹配 → 启动走 legacy + 弹告警.
pub fn load_manifest_with_warning() -> (Option<Manifest>, Option<ManifestError>, Option<PathBuf>) {
    load_manifest_from(&default_manifest_paths())
}

/// [`load_manifest_with_warning`] 的纯函数内核:在给定的候选路径列表上查找并加载,
/// 不读任何进程环境.测试直接构造 `paths` 即可,无需改 env / cwd.
pub fn load_manifest_from(
    paths: &[PathBuf],
) -> (Option<Manifest>, Option<ManifestError>, Option<PathBuf>) {
    for raw_path in paths {
        let path = expand_tilde(raw_path);
        if !path.is_file() {
            continue;
        }
        // 每次返回都是 path 的最后一次使用,直接 move 进去省一次 clone.
        let raw = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                return (
                    None,
                    Some(ManifestError::Io {
                        path,
                        detail: e.to_string(),
                    }),
                    None,
                );
            }
        };
        // 按 path 扩展名分发解析器;统一把 Err 归一成 String,再用
        // 一个 match 把 Parse 错误转为 `ManifestError::Parse`.
        let parsed: std::result::Result<Manifest, String> = match detect_format(&path) {
            ConfigenFormat::Json => serde_json::from_str(&raw).map_err(|e| e.to_string()),
            ConfigenFormat::Toml => toml::from_str::<Manifest>(&raw).map_err(|e| e.to_string()),
        };
        let mut m: Manifest = match parsed {
            Ok(m) => m,
            Err(detail) => {
                return (None, Some(ManifestError::Parse { path, detail }), None);
            }
        };
        if m.version != MANIFEST_VERSION {
            return (
                None,
                Some(ManifestError::VersionMismatch {
                    found: m.version,
                    expected: MANIFEST_VERSION,
                    path,
                }),
                None,
            );
        }
        // 同一份 schema 文件被写了两条(如 `./a.toml` 与 `a.toml`):两个 session
        // 会写同一个 output,谁最后保存谁赢,另一边界面不会跟着变.加载期只保留
        // 先出现的那条(判据与 UI「添加 schema」的 canonical path 查重一致);
        // `lint_manifest` 另外会把重复路径报成 error,让作者改源头.
        let base = path.parent();
        let mut seen_paths: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
        let before = m.schemas.len();
        m.schemas.retain(|e| {
            let resolved = crate::watcher::canonicalize_path(&e.resolved_path(base));
            if seen_paths.insert(resolved) {
                true
            } else {
                info!(
                    "manifest 忽略重复的 schema path: id={} path={}",
                    e.id,
                    e.path.display()
                );
                false
            }
        });
        if m.schemas.len() != before {
            info!(
                "manifest 里有 {} 条重复指向同一 schema 文件的条目,已忽略后出现的那几条",
                before - m.schemas.len()
            );
        }
        // 去重要在路径去重之后:被丢掉的那几条不该再出现在 id 改名告警里.
        let renames = m.dedupe_ids();
        let warn = renames
            .first()
            .map(|(id, renamed_to)| ManifestError::DuplicateId {
                path: path.clone(),
                id: id.clone(),
                renamed_to: renamed_to.clone(),
                extra: renames.len() - 1,
            });
        return (Some(m), warn, Some(path));
    }
    (None, None, None)
}

/// 原子写 manifest:tmp + rename,中途失败保留旧文件.
pub fn save_manifest(m: &Manifest, raw_path: &Path) -> std::result::Result<(), ManifestError> {
    let path = expand_tilde(raw_path);
    // 目标是符号链接时写到它**指向的真实文件**:tmp + rename 替换的是链接本身,
    // 链接会变成普通文件,dotfiles 仓库里的原文件从此不再更新,`git status` 也看不到.
    // 解析失败(目标是新建文件 / 悬空链接)就按原路径写 —— 那正是新建的情形.
    // output 那条路没这个问题:session 构造时已经 canonicalize 过.
    let path = fs::canonicalize(&path).unwrap_or(path);
    // 把 IO 错误统一转 ManifestError::Io.每次 map_err 都要 clone 一份 path
    // (因为后续可能还会再用),这里集中复用以减少重复样板.
    let io_err = |e: std::io::Error, p: &std::path::Path| ManifestError::Io {
        path: p.to_path_buf(),
        detail: e.to_string(),
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io_err(e, &path))?;
    }
    // 按 raw_path 的扩展名分发序列化器(.toml → TOML,其它 → JSON).
    // Phase 1 写入方:同路径命名决定同格式,不存在"写了一半"歧义.
    let raw = match detect_format(&path) {
        ConfigenFormat::Json => serde_json::to_string_pretty(m).map_err(|e| e.to_string()),
        ConfigenFormat::Toml => toml::to_string_pretty(m).map_err(|e| e.to_string()),
    }
    .map_err(|detail| ManifestError::Parse {
        path: path.clone(),
        detail,
    })?;
    // 临时名与 output 共用 `unique_tmp_path`:固定 `<path>.tmp` 在两个进程实例
    // 同时保存时会互相踩(一个 rename 走,另一个拿到 ENOENT),失败清理也可能删掉
    // 对方正在写的文件.写盘序列(权限 / fsync / rename / 失败清理)同样共用
    // `write_atomic_with_tmp`.
    let tmp = super::unique_tmp_path(&path);
    // 写失败时报告目标 path(用户关心的是哪个 manifest 文件写失败了,tmp 只是中间产物)
    super::write_atomic_with_tmp(&path, raw.as_bytes(), &tmp, None)
        .map_err(|e| io_err(e, &path))?;
    Ok(())
}
