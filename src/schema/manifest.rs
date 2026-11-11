use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::font::FontConfig;
use super::log_config::LogConfig;
use super::output::UiConfig;
use crate::i18n::{Lang, t_fmt};

// =============================================================================
// Manifest: 一个 Configen 实例管理多个 schema 的注册表.
// =============================================================================

/// Schema 在 manifest 里的稳定标识符;不依赖文件路径,避免用户移动文件后失效.
pub type SchemaId = String;

/// 当前 manifest 文件格式版本.读取到不识别的 version → io 层拒绝并告警.
pub const MANIFEST_VERSION: u32 = 1;

/// 默认 manifest 路径查找(跟 schema 的 4 级对称):
/// 1. `$CONFIGEN_MANIFEST` 2. `<cwd>/manifest.json` 3. `<exe_dir>/manifest.json` 4. `~/configen/manifest.json`
///    写到"读到哪的路径",全未找到不创建,直接走 legacy 单 schema 模式.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ManifestEntry {
    /// 稳定 id,用于 sessions / open_tabs 的键.
    pub id: SchemaId,
    /// 侧边栏 / tab 显示名.
    pub name: String,
    /// 实际 schema.json 的绝对或相对路径(读取时按需展开 ~ ).
    /// 相对路径按 **manifest 所在目录**解析,见 [`ManifestEntry::resolved_path`].
    pub path: PathBuf,
}

impl ManifestEntry {
    /// 这条 entry 指向的 schema 文件路径 —— 可直接拿去读盘 / 复制到剪贴板 /
    /// 在文件管理器里定位.
    ///
    /// `~` 展开;相对路径按 `base_dir`(manifest 文件所在目录)解析,而**不是**进程的
    /// CWD —— 示例 manifest 写的是 `./schema.example.json`,那个 `./` 指的是 manifest
    /// 边上.若按 CWD 解析,用户从别处启动(`CONFIGEN_MANIFEST=/abs/manifest.toml` 而
    /// CWD 在 `$HOME`)就会去找 `$HOME/schema.example.json`,读失败后静默回退内置示例.
    ///
    /// `base_dir` 为 `None`(legacy 启动 / 测试直接构造)时相对路径原样返回 —— 没有
    /// 基准目录就无从解析,只能留给调用方按 CWD 去碰运气.
    pub fn resolved_path(&self, base_dir: Option<&Path>) -> PathBuf {
        let expanded = crate::schema::expand_tilde(&self.path);
        let joined = match base_dir {
            Some(dir) if expanded.is_relative() => dir.join(expanded),
            _ => expanded,
        };
        drop_dot_components(&joined)
    }
}

/// 去掉路径里的 `.` 组件:`<ws>/./schema.json` → `<ws>/schema.json`.
///
/// 只做这一件事 —— **不化简 `..`,也不 `canonicalize`**:
///
/// - `..` 化简需要知道路径上有没有符号链接参与(`/a/link/../b` 未必等于 `/a/b`),
///   猜错就把路径指到别处去了.
/// - `canonicalize` 还要求文件存在,而且会把 `/tmp` 解析成 `/private/tmp` ——
///   显示出来、复制进剪贴板的那个路径会跟用户在 Finder / 终端里输入的不一样.
///
/// `.` 则是无条件可以扔的,扔完语义一分不差.之所以非扔不可:`dir.join("./x.json")`
/// 拼出来的 `<ws>/./x.json` 如今会被原样显示、原样复制进剪贴板 —— 粘进终端能用,
/// 但看着像哪里写错了.
fn drop_dot_components(path: &Path) -> PathBuf {
    // 绝大多数路径里没有 `.`,别为它们白建一遍.
    if !path.components().any(|c| c == Component::CurDir) {
        return path.to_path_buf();
    }
    path.components()
        .filter(|c| *c != Component::CurDir)
        .collect()
}

/// 多 schema 注册表.
/// 顺序即用户在 UI 看到的列表顺序;新增 append,删除不重排.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Manifest {
    /// manifest 格式版本号;与 [`MANIFEST_VERSION`] 不一致 → 拒绝.
    #[serde(default = "default_manifest_version")]
    pub version: u32,
    /// 所有声明的 schema,顺序与文件一致.
    #[serde(default)]
    pub schemas: Vec<ManifestEntry>,
    /// 锁定 manifest 编辑:true → UI 禁用侧边栏的 `+` 按钮 / 右键菜单
    /// "从 manifest 移除"(连同 separator 一起隐藏). 仍然允许 schema 重载 /
    /// tab 切换与关闭(属于运行时状态,不属于 manifest 内容改动).
    /// 缺省 false → 老用户行为不变. 顶层开关,不是 per-entry.
    #[serde(default)]
    pub lock_edits: bool,
    /// 工作区标题覆盖:`Some("xxx")` 时所有 session 的窗口标题、heading 用此值;
    /// `None` → 走激活 session 的 schema.title,与 legacy 模式行为一致.
    /// 与 `lock_edits` / `theme` / `repaint_interval_ms` 一样以 manifest 字段写出,
    /// 缺省时 `#[serde(default)]` 自动补 None,旧 manifest 文件不需要重写.
    #[serde(default)]
    pub title: Option<String>,
    /// UI 主题覆盖:深色白名单 `"dark"` / `"night"`,浅色 `"light"` 或未识别字符串一律浅色.
    /// `Some(_)` 时所有 session 用此主题;`None` → 走 schema.theme.
    #[serde(default)]
    pub theme: Option<String>,
    /// 固定重绘心跳覆盖:`Some(ms)` → 所有 session 用此间隔(ms);`None` → 走 schema.repaint_interval_ms.
    /// 范围 [1, MAX_REPAINT_INTERVAL_MS];越界值在 helper 里被静默忽略.
    #[serde(default)]
    pub repaint_interval_ms: Option<u64>,
    /// 工作区级字体配置覆盖:`Some(_)` → 所有 session 用此 font 配置,无视 schema.font.
    /// `None` → 走首个 active session 的 schema.font,都没有则保留 egui 内置字体.
    /// 与 `title` / `theme` / `repaint_interval_ms` 同样的工作区级覆盖语义.
    #[serde(default)]
    pub font: Option<FontConfig>,
    /// 工作区级 UI 显隐覆盖:`Some(_)` → 所有 session 用此 ui 配置覆盖 schema.ui;
    /// `None` → 走每个 session 自己的 schema.ui.
    /// 与 `theme` / `font` 同语义的工作区级覆盖.每个 bool 字段独立(参见
    /// [`crate::schema::UiConfig`]),缺省全为 false(全部显示).
    /// 合并优先级由 `schema/theme.rs` 的 `ui_hide` / `ui_hide_with_manifest` 统一处理.
    #[serde(default)]
    pub ui: Option<UiConfig>,
    /// 工作区级日志配置.`None` → 全走默认值(系统日志不开、post_save 照旧开启).
    ///
    /// 只放在 manifest 里,**不放 schema** —— sink 开得越早能落的日志越多,而
    /// manifest 读完后、schema 加载前就能开;放 schema 里那类解析告警就落不了盘.
    /// 详见 [`crate::schema::LogConfig`] 与 [`crate::log`] 的模块注释.
    #[serde(default)]
    pub log: Option<LogConfig>,
}

fn default_manifest_version() -> u32 {
    MANIFEST_VERSION
}

impl Manifest {
    /// 空 manifest(legacy 启动用).
    pub fn empty() -> Self {
        Self {
            version: MANIFEST_VERSION,
            schemas: Vec::new(),
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,
            ui: None,
            log: None,
        }
    }

    /// 是否允许在软件内修改 manifest(schema 列表的添加 / 移除).
    /// 当 [`Manifest::lock_edits`] 为 true 时返回 false,UI 应禁用相关入口.
    pub fn edits_allowed(&self) -> bool {
        !self.lock_edits
    }

    /// 按 id 查找 entry;O(n) 但 n 通常很小.
    pub fn find(&self, id: &str) -> Option<&ManifestEntry> {
        self.schemas.iter().find(|e| e.id == id)
    }

    /// 按 id 计算稳定派生 id:使用 schema 文件路径哈希 + 名称,重复时追加序号.
    /// 嵌入 schema 里 `"id"` 字段优先(允许用户自定义稳定标识).
    pub fn derive_id(path: &Path, name: Option<&str>) -> SchemaId {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut h = DefaultHasher::new();
        path.hash(&mut h);
        let raw = id_hash_prefix(h.finish());
        // 用前 8 位十六进制足够避免冲突,加上 human-readable 名称便于调试.
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("schema");
        let n = name.unwrap_or(stem);
        let sanitized_n = sanitize_id(n);
        // combine 后整串只含 [A-Za-z0-9_-](hex 段和分隔符都是 ASCII),所以可以省去
        // 第二次 sanitize_id.直接 push 避免中间 format! 的额外分配.
        let mut out = String::with_capacity(sanitized_n.len() + 1 + 8);
        out.push_str(&sanitized_n);
        out.push('-');
        out.push_str(&raw);
        out
    }

    /// 去重 id:同 id 已存在时追加 "-2" / "-3" …
    pub fn unique_id(&self, base: &str) -> SchemaId {
        let mut taken: std::collections::HashSet<SchemaId> =
            self.schemas.iter().map(|e| e.id.clone()).collect();
        unique_suffixed(base, &mut taken)
    }

    /// 把重复 id 的**后续**条目改名成 `id-2` / `id-3` …,返回 `(原名, 新名)` 列表(按出现顺序).
    ///
    /// session 是按 id 索引的,而侧栏会列出 manifest 里**每一条** entry —— 两个条目同 id
    /// 时,后一条永远打不开(点它命中第一个 session),两行还会一起高亮.
    /// 手写 manifest 复制粘贴时很容易撞上,所以加载期直接修掉并告警.
    /// 编号规则与 UI 里 `+` 新增走的 [`Self::unique_id`] 同源(都是 `unique_suffixed`).
    pub fn dedupe_ids(&mut self) -> Vec<(SchemaId, SchemaId)> {
        let mut taken: std::collections::HashSet<SchemaId> = std::collections::HashSet::new();
        let mut renames = Vec::new();
        for e in &mut self.schemas {
            let fresh = unique_suffixed(&e.id, &mut taken);
            if fresh != e.id {
                let old = std::mem::replace(&mut e.id, fresh.clone());
                renames.push((old, fresh));
            }
        }
        renames
    }
}

/// 在「已被占用的名字」集合里给 `base` 找一个空位:没被占就原样返回,否则
/// `base-2` / `base-3` …;找到的那个会**立刻占住**(写进 `taken`).
///
/// 抽成自由函数是因为它有三个调用点(manifest 的 `+` 新增、manifest 去重、schema 的
/// 分组 key 去重),而编号规则必须一致.分散成三份拷贝的话,哪天改了一处就会出现
/// 「同一个名字,两条路径给出两个后缀」—— 这种漂移只在真撞名时才暴露.
pub(crate) fn unique_suffixed(
    base: &str,
    taken: &mut std::collections::HashSet<SchemaId>,
) -> SchemaId {
    if taken.insert(base.to_string()) {
        return base.to_string();
    }
    let mut i = 2usize;
    loop {
        let cand = format!("{base}-{i}");
        if taken.insert(cand.clone()) {
            return cand;
        }
        i += 1;
    }
}

/// id 仅允许 `[A-Za-z0-9_-]`,把空格和路径分隔符替换成 `-`,去掉首尾 `-_`.
fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    // 找首个非 -/_ 字符位置,作为修剪起点.
    // out 内只有 ASCII,所以 byte 索引 = char 索引.
    let start = out
        .find(|c: char| c != '-' && c != '_')
        .unwrap_or(out.len());
    let end = out
        .rfind(|c: char| c != '-' && c != '_')
        .map(|i| i + 1)
        .unwrap_or(0);
    // 原地 drain + truncate,避免 trim_matches().to_string() 多一次分配.
    // `end` 是按 drain **之前**的串算的,左移了 start 位之后要同步减掉,
    // 否则前导有非法字符时会留下多余的尾部 `-` / `_`.
    let _ = out.drain(..start);
    out.truncate(end.saturating_sub(start));
    if out.is_empty() {
        "schema".to_string()
    } else {
        out
    }
}

/// 解析错误:manifest 反序列化失败 / version 不匹配 / 致命 IO.
/// 每个 variant 都带 `path`,以便错误信息能明确指出是哪个文件出问题
/// (用户机器上可能同时存在多个 manifest 候选).
#[derive(Debug, Clone)]
pub enum ManifestError {
    VersionMismatch {
        found: u32,
        expected: u32,
        path: PathBuf,
    },
    Parse {
        path: PathBuf,
        detail: String,
    },
    Io {
        path: PathBuf,
        detail: String,
    },
    /// 非致命:加载成功,但重复 id 被 [`Manifest::dedupe_ids`] 改名了.
    /// `extra` 是除 `id` 之外还有多少处同类改名.
    DuplicateId {
        path: PathBuf,
        id: SchemaId,
        renamed_to: SchemaId,
        extra: usize,
    },
}

/// 固定中文那一份 —— 读它的是日志(与 [`ManifestError::short`] 同一个源,只是语言写死).
impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.short(Lang::Zh))
    }
}

impl std::error::Error for ManifestError {}

impl ManifestError {
    /// 出错的 manifest 文件路径.
    pub fn path(&self) -> &std::path::Path {
        match self {
            ManifestError::VersionMismatch { path, .. } => path,
            ManifestError::Parse { path, .. } => path,
            ManifestError::Io { path, .. } => path,
            ManifestError::DuplicateId { path, .. } => path,
        }
    }

    /// 是否让启动回退到 legacy 单 schema 模式.
    /// [`ManifestError::DuplicateId`] 是**加载成功之后**的修正告警,manifest 照常生效,
    /// UI 不能拿"加载失败 / 已回退"的文案套它.
    pub fn is_fatal(&self) -> bool {
        !matches!(self, ManifestError::DuplicateId { .. })
    }

    /// 给 UI 用的简短描述(<= 1 行).
    ///
    /// 语言是参数而不是在这里定稿:同一个告警可能一直挂在 `app.manifest_warning`
    /// 上等到某一帧才画,那时用户可能已经切过语言.日志那一侧固定传 [`Lang::Zh`].
    pub fn short(&self, lang: Lang) -> String {
        let path = self.path().display().to_string();
        match self {
            ManifestError::VersionMismatch {
                found, expected, ..
            } => {
                let (found, expected) = (found.to_string(), expected.to_string());
                t_fmt(
                    lang,
                    "manifest_warn.short.version",
                    &[("path", &path), ("found", &found), ("expected", &expected)],
                )
            }
            ManifestError::Parse { detail, .. } => t_fmt(
                lang,
                "manifest_warn.short.parse",
                &[("path", &path), ("detail", detail)],
            ),
            ManifestError::Io { detail, .. } => t_fmt(
                lang,
                "manifest_warn.short.io",
                &[("path", &path), ("detail", detail)],
            ),
            ManifestError::DuplicateId {
                id,
                renamed_to,
                extra,
                ..
            } => {
                let (id, renamed_to) = (id.to_string(), renamed_to.to_string());
                let more = if *extra == 0 {
                    String::new()
                } else {
                    t_fmt(
                        lang,
                        "manifest_warn.short.and_more",
                        &[("n", &extra.to_string())],
                    )
                };
                t_fmt(
                    lang,
                    "manifest_warn.short.duplicate_id",
                    &[
                        ("path", &path),
                        ("id", &id),
                        ("renamed_to", &renamed_to),
                        ("more", &more),
                    ],
                )
            }
        }
    }
}

/// 哈希的低位前缀,固定 8 位十六进制.
/// `format!("{:x}")` 不补零,哈希 < 0x1000_0000 时直接 `[..8]` 会越界 panic.
fn id_hash_prefix(hash: u64) -> String {
    let raw = format!("{hash:x}");
    let padded = format!("{raw:0>8}");
    padded[..8].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 哈希可能不足 8 位十六进制;直接 `raw[..8]` 会越界 panic.
    #[test]
    fn short_hash_ids_are_zero_padded_instead_of_panicking() {
        assert_eq!(id_hash_prefix(0xabc), "00000abc");
        assert_eq!(id_hash_prefix(0x1234_5678_9abc_def0), "12345678");
    }
}
