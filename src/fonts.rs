//! 字体加载:用户配置的全局字体 + CJK fallback.
//!
//! 启动时通过 [`FontLoader::spawn`] 在后台线程构建 `FontDefinitions`,主线程
//! 在 `App::ui` 里 `try_take` 后调 `ctx.set_fonts(...)` 安装.用户可在 schema
//! 或 manifest 顶层声明 [`crate::schema::FontConfig`];`fonts` 模块按
//! 「用户字体(最高优先级) → CJK 自动 fallback」合并.字体文件本身通过
//! `font-kit`(`family` 路径)或直接 `std::fs::read`(`path` 路径)读取.
//!
//! macOS 直接读取 `/System/Library/Fonts/STHeiti Medium.ttc` 的简体中文
//! face,以缩短字体发现时间;其他平台或直接读取失败时由 font-kit 选择
//! 系统字体.整个字体构建放在后台线程,主线程只负责 `set_fonts`,兼顾启动
//! 响应和 egui 的线程约束.

use crate::info;
use crate::schema::FontConfig;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily, Theme};
use font_kit::{
    family_handle::FamilyHandle,
    family_name::FamilyName,
    handle::Handle,
    properties::{Properties, Style as KitStyle, Weight as KitWeight},
    source::{Source, SystemSource},
};

// =============================================================================
// CJK 自动发现(保留 macOS 快速路径 + 通用 fallback).
// =============================================================================

/// 直接读取 STHeiti Medium.ttc 的简体中文 face.
/// 该 face 提供 ab_glyph 可读取的标准轮廓,且绕过 CoreText 全量字体匹配;
/// 路径不可用时返回 None,由 font-kit fallback 保证程序继续运行.
#[cfg(target_os = "macos")]
fn try_load_stheiti_fast_path() -> Option<Arc<Vec<u8>>> {
    const STHEITI_TTC: &str = "/System/Library/Fonts/STHeiti Medium.ttc";
    const FACE_INDEX: u32 = 1; // Heiti SC Medium
    let t0 = Instant::now();
    match std::fs::read(STHEITI_TTC) {
        Ok(bytes) if !bytes.is_empty() => {
            info!(
                "macOS 快速路径命中: STHeiti Medium.ttc face {FACE_INDEX} (Heiti SC Medium, {} bytes, {:?})",
                bytes.len(),
                t0.elapsed()
            );
            Some(Arc::new(bytes))
        }
        Ok(_) => {
            info!("macOS 快速路径读到空文件,fallback 到 font-kit");
            None
        }
        Err(e) => {
            info!("macOS 快速路径失败 ({e}),fallback 到 font-kit");
            None
        }
    }
}

/// 非 macOS 平台交由 font-kit 发现字体.
#[cfg(not(target_os = "macos"))]
fn try_load_stheiti_fast_path() -> Option<Arc<Vec<u8>>> {
    None
}

/// 按具体字体到通用字体的顺序返回候选项.
/// OnceLock 用于容纳无法在 const 上下文构造的 `FamilyName::Title`.
fn cjk_families() -> &'static [FamilyName] {
    static CJK: std::sync::OnceLock<Vec<FamilyName>> = std::sync::OnceLock::new();
    CJK.get_or_init(|| {
        // 较短的候选链可控制字体匹配和复制成本.
        vec![
            // macOS 简体中文主力(覆盖 CJK Unified Ideographs 大部分 + 简中专用字 + 英文字符)
            FamilyName::Title("PingFang SC".into()),
            // 通用兜底:font-kit 内部映射到系统默认无衬线
            FamilyName::SansSerif,
        ]
    })
}

// =============================================================================
// 用户字体加载.
// =============================================================================

/// 加载用户在 `FontConfig` 里指定的字体.
/// 优先级:`path` > `family`(font-kit 系统匹配).
/// 找不到 / 路径不可读时按 Configen 契约 warn + 返回 `None`,由调用方继续 CJK fallback.
/// 返回 `(key, FontData)`,`key` 用作 `FontDefinitions::font_data` 的键,并会被
/// 放到 `Proportional` / `Monospace` 的首位.
pub fn load_user_font(cfg: &FontConfig) -> Option<(String, FontData)> {
    if cfg.is_empty() {
        return None;
    }
    // path 路径优先:用户显式给文件胜过 family 推断
    if let Some(path) = cfg.path.as_deref() {
        match std::fs::read(path) {
            Ok(bytes) if !bytes.is_empty() => {
                // 用 font-kit 的 handle.load() 验证字节是有效字体;
                // 任意 .ttf/.otf magic 缺失或结构损坏都会在这里失败.
                let handle = Handle::Memory {
                    bytes: Arc::new(bytes.clone()),
                    font_index: 0,
                };
                match handle.load() {
                    Ok(font) => {
                        let real = font.family_name();
                        let real_display = if real.is_empty() {
                            "<unknown>"
                        } else {
                            real.as_str()
                        };
                        info!(
                            "用户字体路径命中: {} → {real_display} ({} bytes)",
                            path.display(),
                            bytes.len()
                        );
                    }
                    Err(e) => {
                        info!(
                            "用户字体路径读取失败(非有效字体): {} ({e},fallback 到 family 或 CJK)",
                            path.display()
                        );
                        return None;
                    }
                }
                let key = format!(
                    "user_path_{}",
                    sanitize_key_component(path.to_string_lossy().as_ref())
                );
                return Some((key, FontData::from_owned(bytes)));
            }
            Ok(_) => {
                info!(
                    "用户字体路径存在但为空: {} (fallback 到 family 或 CJK)",
                    path.display()
                );
            }
            Err(e) => {
                info!(
                    "用户字体路径读取失败: {} ({e},fallback 到 family 或 CJK)",
                    path.display()
                );
            }
        }
    }
    // family 路径:用 font-kit 按 family/style/weight 选最佳 face.
    // `family_list()` 把逗号分隔的多字体拆成 fallback 链,按顺序逐个尝试.
    let families_str = cfg.family_list();
    if families_str.is_empty() {
        return None;
    }
    let mut props = Properties::new();
    if let Some(style) = cfg.style {
        props = *props.style(style.to_kit_style());
    }
    if let Some(w) = cfg.weight {
        // font-kit Weight 是一个 newtype(u16 直接构造);100..=900 已在外层 serde 校验过
        let weight = KitWeight(w as f32);
        props = *props.weight(weight);
    }
    let source = SystemSource::new();

    // 2a) face 关键字模糊匹配路径(优先级高于 best_match).
    // 用户写 "Bold" / "Bold Italic" 时,我们枚举 family 下的所有 face,
    // 按 (weight, style) 推导的 keyword 集合做 AND 匹配.
    // 失败回退到现有 best_match,不阻断启动.
    if let Some(face_q) = cfg.face.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let source_dyn: &dyn Source = &source;
        for family in &families_str {
            if let Ok(fam_handle) = source.select_family_by_name(family)
                && let Some((key_suffix, bytes)) =
                    try_face_keyword_match(source_dyn, &fam_handle, face_q)
            {
                info!(
                    "用户字体 face 命中: family={family} face='{face_q}' → {key_suffix} ({} bytes)",
                    bytes.len()
                );
                let key = format!("user_face_{}", sanitize_key_component(face_q));
                return Some((key, FontData::from_owned(bytes)));
            }
        }
        info!("face 关键字 '{face_q}' 在 {families_str:?} 中未命中,回退到 weight/style best_match");
    }

    // 2b) 现有 best_match 路径(weight/style)
    let family_names: Vec<FamilyName> = families_str
        .iter()
        .map(|n| FamilyName::Title(n.clone()))
        .collect();
    let handle = source.select_best_match(&family_names, &props).ok()?;
    let bytes = match handle.load() {
        Ok(font) => font.copy_font_data(),
        Err(_) => load_handle_bytes(&handle),
    }?;
    if bytes.is_empty() {
        info!(
            "用户字体 family 命中但字节为空: {}",
            families_str.join(", ")
        );
        return None;
    }
    let first_family = families_str.first().map(String::as_str).unwrap_or("?");
    let real = handle_real_name(&handle, first_family);
    info!(
        "用户字体 family 命中: [{}] → {real} ({} bytes)",
        families_str.join(", "),
        bytes.len()
    );
    // key 用所有 family 拼成,避免不同 fallback 链冲突(虽然不同链选出来的 font 可能一样)
    let key = format!(
        "user_family_{}",
        sanitize_key_component(&families_str.join(","))
    );
    Some((key, FontData::from_owned((*bytes).clone())))
}

/// 在单个 `family_handle` 下,按用户提供的 `face` 关键字模糊匹配一个 face.
/// 返回 `(key_suffix, bytes)`,`key_suffix` 是选中 face 的 PostScript name(用于日志).
/// 匹配失败返回 `None`.
fn try_face_keyword_match(
    source: &dyn Source,
    fam: &FamilyHandle,
    query: &str,
) -> Option<(String, Vec<u8>)> {
    let descriptions = source.select_descriptions_in_family(fam).ok()?;
    let face_keywords: Vec<Vec<String>> = descriptions
        .iter()
        .map(|p| {
            let mut kws = vec![keyword_for_weight(p.weight.0 as u16).to_string()];
            let style_kw = keyword_for_style(p.style);
            if !style_kw.is_empty() {
                kws.push(style_kw.to_string());
            }
            kws
        })
        .collect();
    let idx = match_face_keyword(&face_keywords, query)?;
    let handles = fam.fonts();
    let handle = handles.get(idx)?;
    let bytes = match handle.load() {
        Ok(font) => font.copy_font_data(),
        Err(_) => load_handle_bytes(handle),
    }?;
    if bytes.is_empty() {
        return None;
    }
    let key_suffix = handle
        .load()
        .ok()
        .and_then(|f| f.postscript_name())
        .unwrap_or_else(|| format!("face@{idx}"));
    Some((key_suffix, (*bytes).clone()))
}

/// 纯函数:在 face 的 keyword 集合列表中找最佳匹配 query 的索引.
/// 算法:
/// - 用户 query 按空白拆词,转小写
/// - 每个 face 的 keywords 中必须全部包含用户 keyword(精确相等或 `f.contains(q)`)
/// - 全部命中 → 候选
/// - 得分 = `命中数 * 1000 - face_keywords.len()`(命中数多者优先;同命中数下 keyword 少者优先)
///
/// 返回 `Some(index)` 或 `None`(无命中 / 空 query)
fn match_face_keyword(face_keywords: &[Vec<String>], query: &str) -> Option<usize> {
    let query_keywords: Vec<String> = query
        .split_whitespace()
        .map(|w| w.to_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    if query_keywords.is_empty() {
        return None;
    }
    let mut best: Option<(usize, usize)> = None;
    for (idx, fk) in face_keywords.iter().enumerate() {
        let hits = query_keywords
            .iter()
            .filter(|q| {
                fk.iter().any(|f| {
                    f == q.as_str()
                        || f.contains(q.as_str())
                        || matches!(
                            (f.as_str(), q.as_str()),
                            ("oblique", "italic") | ("italic", "oblique")
                        )
                })
            })
            .count();
        if hits == query_keywords.len() {
            let score = hits * 1000 - fk.len();
            if best.map(|(_, s)| score > s).unwrap_or(true) {
                best = Some((idx, score));
            }
        }
    }
    best.map(|(idx, _)| idx)
}

/// 把 CSS font-weight 数字映射到关键字(对齐 CSS Fonts Level 4 weight names).
/// - thin: 0..=150
/// - extralight: 151..=250
/// - light: 251..=350
/// - regular: 351..=450
/// - medium: 451..=550
/// - semibold: 551..=650
/// - bold: 651..=750
/// - extrabold: 751..=850
/// - black: 851+
fn keyword_for_weight(weight: u16) -> &'static str {
    match weight {
        0..=150 => "thin",
        151..=250 => "extralight",
        251..=350 => "light",
        351..=450 => "regular",
        451..=550 => "medium",
        551..=650 => "semibold",
        651..=750 => "bold",
        751..=850 => "extrabold",
        _ => "black",
    }
}

/// 把 font-kit Style 映射到关键字字符串.
/// Normal 返回空串(不参与匹配 — 用户写 "Normal" 时一般不期望用 Normal 当 keyword).
/// Italic / Oblique 各返回自身关键字.
fn keyword_for_style(style: KitStyle) -> &'static str {
    match style {
        KitStyle::Italic => "italic",
        KitStyle::Oblique => "oblique",
        KitStyle::Normal => "",
    }
}

/// 把任意字符串变成安全的 `FontDefinitions` key(只允许 [A-Za-z0-9_]).
fn sanitize_key_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "default".to_string()
    } else {
        out
    }
}

fn handle_real_name(handle: &Handle, fallback: &str) -> String {
    match handle {
        Handle::Memory { .. } => match handle.load() {
            Ok(font) => {
                let n = font.family_name();
                if n.is_empty() {
                    fallback.to_string()
                } else {
                    n
                }
            }
            Err(_) => fallback.to_string(),
        },
        Handle::Path { path, .. } => path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| fallback.to_string()),
    }
}

// =============================================================================
// FontDefinitions 装配.
// =============================================================================

/// 构建合并后的 `FontDefinitions`.在后台线程调用,无 `egui::Context` 依赖.
///
/// 优先级(从高到低):
/// 1. `user_cfg` 用户字体(`family` / `path`,可能 None).
/// 2. macOS 快速路径 STHeiti Medium.ttc(若用户字体未命中).
/// 3. `cjk_families` font-kit 系统 fallback(若快速路径不可用).
///
/// 所有命中的字体依次放入 `Proportional` / `Monospace`;用户字体放在
/// 首位(最高优先级),CJK 始终作为尾部兜底,保证字符永不出现方块.
pub fn build_font_definitions(user_cfg: Option<&FontConfig>) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut inserted: Vec<String> = Vec::new();

    // 1) 用户字体(若命中则放到首位;不命中时 CJK 仍按原 extend 追加到末尾)
    let mut user_inserted: Option<String> = None;
    if let Some(cfg) = user_cfg
        && let Some((key, font_data)) = load_user_font(cfg)
    {
        // key 只在 inserted.push 时用;后面不再读,所以不必 clone
        fonts.font_data.insert(key.clone(), Arc::new(font_data));
        user_inserted = Some(key.clone());
        inserted.push(key);
    }

    // 2) macOS 快速路径 / CJK fallback(与原 build_cjk_font_definitions 行为一致)
    if let Some(bytes) = try_load_stheiti_fast_path() {
        const KEY: &str = "stheiti-sc-medium";
        const FACE_INDEX: u32 = 1;
        let font_data = FontData {
            font: std::borrow::Cow::Owned((*bytes).clone()),
            index: FACE_INDEX,
            tweak: Default::default(),
        };
        fonts.font_data.insert(KEY.into(), Arc::new(font_data));
        inserted.push(KEY.into());
    } else {
        let source = SystemSource::new();
        for fam in cjk_families() {
            if let Some((name, real, bytes)) = load_font_info(&source, fam) {
                if bytes.is_empty() {
                    continue;
                }
                fonts.font_data.insert(
                    name.clone(),
                    Arc::new(FontData::from_owned((*bytes).clone())),
                );
                inserted.push(name.clone());
                info!("CJK 字体命中: {real} ({} bytes)", bytes.len());
            }
        }
    }

    if inserted.is_empty() {
        info!(
            "警告:未找到任何字体(用户 + {} 个 CJK 候选),label 可能显示为方块",
            cjk_families().len()
        );
        return fonts;
    }

    // 把所有命中的字体放进 Proportional / Monospace.
    // - 用户字体命中 → prepend_unique 到最前,覆盖 egui 内置字体(英文也走用户字体)
    // - 用户未命中 / 未设置 → extend 追加到末尾(原行为),英文仍走 egui 内置
    //   (Ubuntu-Light),CJK 字符缺字时 fallback 到 STHeiti / font-kit 系统字体
    if user_inserted.is_some() {
        if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
            prepend_unique(prop, &inserted);
        }
        if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
            prepend_unique(mono, &inserted);
        }
    } else {
        if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
            prop.extend(inserted.iter().cloned());
        }
        if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
            mono.extend(inserted.iter().cloned());
        }
    }
    info!(
        "字体已构建(用户={}, CJK fallback={})",
        if user_inserted.is_some() { 1 } else { 0 },
        inserted
            .len()
            .saturating_sub(if user_inserted.is_some() { 1 } else { 0 })
    );
    fonts
}

/// 把 `inserted` 中的字体名按顺序放到 `family` 前面(已存在的不重复).
fn prepend_unique(family: &mut Vec<String>, inserted: &[String]) {
    // 先去掉已存在的同名(避免重复),再 prepend.
    family.retain(|k| !inserted.contains(k));
    // 反向 prepend 让 inserted[0] 排在最前.
    for k in inserted.iter().rev() {
        family.insert(0, k.clone());
    }
}

// =============================================================================
// 主线程安装 + 默认字号.
// =============================================================================

/// 应用 `default_size` 到所有 `TextStyle.size`.`None` 时不动 style,保持原行为.
/// 在 `App::ui` 里紧跟 `ctx.set_fonts(...)` 之后调用一次即可.
/// 同时按比例缩放 `spacing`(以 13.0 为基准 Body 字号),避免字号变大后按钮高度过小.
pub fn apply_default_size(ctx: &Context, size: Option<f32>) {
    let Some(sz) = size else {
        return;
    };
    if !sz.is_finite() || sz <= 0.0 {
        info!("default_size 非法 ({sz}),跳过");
        return;
    }
    let default_body: f32 = 13.0;
    let scale = sz / default_body;
    // egui 0.35 用 Theme 区分 dark/light 两个 style 槽;两者都改以覆盖应用运行时切换主题.
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| {
            for (_, font) in style.text_styles.iter_mut() {
                font.size = sz;
            }
            let spacing = &mut style.spacing;
            spacing.icon_width *= scale;
            spacing.icon_width_inner *= scale;
            spacing.interact_size.y *= scale;
            spacing.button_padding.y *= scale;
            spacing.icon_spacing *= scale;
        });
    }
}

// =============================================================================
// 后台加载器.
// =============================================================================

/// 后台加载字体的句柄.`spawn` 后立刻返回;用 `try_take` 轮询结果.
/// 内部仍然兼容老的 CJK fallback 路径,但已重命名为 `FontLoader` 以反映
/// 「用户字体 + CJK 兜底」双重职责.
pub struct FontLoader {
    /// 后台线程完成的 FontDefinitions 一次性投递到这里
    receiver: std::sync::mpsc::Receiver<FontDefinitions>,
    /// 线程 JoinHandle,用于测试等待并确保线程生命周期可控.
    #[allow(dead_code)]
    handle: Option<std::thread::JoinHandle<()>>,
    /// 是否已 take 过(take 后应避免重复 set_fonts 触发字体纹理重建)
    taken: bool,
    /// spawn 那一刻传进来的用户字体配置.
    ///
    /// 字体构建在**后台线程**里做,主线程只拿得到结果、拿不到入参 —— 于是
    /// 「解析出来的 `schema.font` 到底进没进字体线程」在装配之后就没有任何观察点。
    /// 这个字段补上它,见 [`FontLoader::spawned_with`].
    spawned_with: Option<FontConfig>,
}

impl FontLoader {
    /// 启动后台字体构建并立即返回.主线程应通过 `try_take` 非阻塞轮询.
    ///
    /// `user_cfg` 为 `None` 时按 CJK 默认行为加载;`Some` 时合并用户字体到
    /// `FontDefinitions` 的最高优先级.
    pub fn spawn(user_cfg: Option<FontConfig>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let thread_cfg = user_cfg.clone();
        let handle = std::thread::Builder::new()
            .name("configen-font-loader".into())
            .spawn(move || {
                let cfg_ref = thread_cfg.as_ref();
                let fonts = build_font_definitions(cfg_ref);
                // 即使没字体也发一个空的回去(让 UI 不用显示 loading 态)
                let _ = tx.send(fonts);
            })
            .expect("spawn 字体加载线程失败");
        Self {
            receiver: rx,
            handle: Some(handle),
            taken: false,
            spawned_with: user_cfg,
        }
    }

    /// 本次 `spawn` 实际拿到的那份用户字体配置.
    ///
    /// **这是「解析出的字体确实交给了字体线程」唯一的断言点**:`build_font_definitions`
    /// 跑在后台线程里,除了入参之外没有任何东西能证明配置进去过 —— 上一版
    /// `schema.font` 的 family/path/face 静默失效,正是从这儿漏的(装配期把
    /// `None` 交给了 spawn,后面再补 `user_font` 也回灌不进那条已开跑的线程).
    pub fn spawned_with(&self) -> Option<&FontConfig> {
        self.spawned_with.as_ref()
    }

    /// 非阻塞检查:若后台完成,返回 Some;否则 None.**只能成功 take 一次**.
    pub fn try_take(&mut self) -> Option<FontDefinitions> {
        if self.taken {
            return None;
        }
        match self.receiver.try_recv() {
            Ok(fonts) => {
                self.taken = true;
                Some(fonts)
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.taken = true; // 线程异常退出,停止 poll
                None
            }
        }
    }

    /// 后台加载是否已经结束(成功 take,或线程已退出).
    /// `true` 之后主循环就不必再为字体做短间隔 repaint 轮询.
    pub fn is_done(&self) -> bool {
        self.taken
    }

    /// 构造一个"已完成"的占位 loader,仅供测试避免 spawn 真实线程.
    /// `is_done() = true`,`try_take() = None`.
    #[doc(hidden)]
    pub fn done() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        drop(tx);
        Self {
            receiver: rx,
            handle: None,
            taken: true,
            // 占位 loader 从没接过任何配置,如实记 None —— 别在这里补一个假的.
            spawned_with: None,
        }
    }

    /// 带超时等待后台完成,仅供测试使用.
    #[cfg(test)]
    pub fn join_timeout(&mut self, timeout: std::time::Duration) -> Option<FontDefinitions> {
        use std::sync::mpsc::RecvTimeoutError;
        match self.receiver.recv_timeout(timeout) {
            Ok(fonts) => {
                self.taken = true;
                if let Some(h) = self.handle.take() {
                    let _ = h.join();
                }
                Some(fonts)
            }
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => None,
        }
    }
}

// =============================================================================
// font-kit 辅助函数(原 build_cjk_font_definitions 内部使用).
// =============================================================================

/// 纯函数:从 SystemSource 找一个 family 的字节.
/// 找不到返回 None;调用方应继续链里下一个.
pub fn load_font_info(
    source: &SystemSource,
    fam: &FamilyName,
) -> Option<(String, String, Arc<Vec<u8>>)> {
    let handle = source
        .select_best_match(std::slice::from_ref(fam), &Properties::new())
        .ok()?;
    let registered = format!("{fam:?}");

    // 主路径:load + copy_font_data(font-kit 解析后零拷贝返回 Arc)
    if let Ok(font) = handle.load() {
        let real = {
            let n = font.family_name();
            if n.is_empty() {
                "<unknown>".to_string()
            } else {
                n
            }
        };
        if let Some(bytes) = font.copy_font_data() {
            return Some((registered, real, bytes));
        }
    }

    // 兜底:从 Handle::Path 读文件
    let bytes = load_handle_bytes(&handle)?;
    // 原 load_font_info 是从已加载的 font 取 family_name 失败后才到这里,
    // 统一成 handle_real_name 后只是对 Memory 走了一次 (大概率失败的) load
    // 重试 — 若仍失败则按 Path file_stem / "<unknown>" 兜底,行为兼容.
    let real = handle_real_name(&handle, "<unknown>");
    Some((registered, real, bytes))
}

fn load_handle_bytes(handle: &Handle) -> Option<Arc<Vec<u8>>> {
    match handle {
        Handle::Memory { bytes, .. } => Some(bytes.clone()),
        Handle::Path { path, .. } => std::fs::read(path).ok().map(Arc::new),
    }
}

// =============================================================================
// 测试.
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::FontConfig;
    use eframe::egui::{FontFamily, FontId, TextStyle};
    use std::path::PathBuf;

    /// 「后台加载最终会完成」这件事的超时上限.
    ///
    /// 它要证的**不是性能**,而是"线程会结束、不会死锁" —— 死锁永远到不了这个上限,
    /// 所以放宽不减弱断言.原先三处各写各的 5s(两处 `join_timeout`,一处 `200 × 25ms`
    /// 循环),而字体扫描要读系统字体目录,冷缓存下实测 ~4.9s:**卡在超时线上**,满
    /// 负载跑 `cargo test` 时假红过两次.一个会随机变红的门等于没有门,它教会人的是
    /// 不信任测试结果.
    ///
    /// 顺带把"5s"这件事收成一份:三处各写一个数字,改的时候只会改掉一处.
    const BACKGROUND_LOAD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

    /// 用户字体 family 不存在 → load_user_font 返回 None(走 CJK fallback).
    #[test]
    fn user_font_missing_family_returns_none() {
        let cfg = FontConfig {
            family: Some("Definitely-Not-A-Real-Font-XYZ".into()),
            ..Default::default()
        };
        assert!(
            load_user_font(&cfg).is_none(),
            "不存在的 family 应返回 None"
        );
    }

    /// 用户字体 path 指向不存在的文件 → load_user_font 返回 None.
    #[test]
    fn user_font_missing_path_returns_none() {
        let cfg = FontConfig {
            path: Some(PathBuf::from("/this/path/should/not/exist/font.ttf")),
            ..Default::default()
        };
        assert!(load_user_font(&cfg).is_none(), "不存在的路径应返回 None");
    }

    /// 用户字体 path 指向空文件 → load_user_font 返回 None.
    #[test]
    fn user_font_empty_path_returns_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("empty.ttf");
        std::fs::write(&path, b"").expect("write empty");
        let cfg = FontConfig {
            path: Some(path),
            ..Default::default()
        };
        assert!(load_user_font(&cfg).is_none(), "空文件应返回 None");
    }

    /// path 不合法字节(非字体)→ load_user_font 返回 None,不 panic.
    #[test]
    fn user_font_invalid_path_bytes_returns_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("garbage.ttf");
        std::fs::write(&path, b"not a real font file").expect("write garbage");
        let cfg = FontConfig {
            path: Some(path),
            ..Default::default()
        };
        assert!(load_user_font(&cfg).is_none(), "非字体字节应返回 None");
    }

    /// is_empty 判断:全 None → 空;任意字段非 None → 非空.
    #[test]
    fn font_config_is_empty_detection() {
        assert!(FontConfig::default().is_empty());
        assert!(
            !FontConfig {
                family: Some("X".into()),
                ..Default::default()
            }
            .is_empty()
        );
        assert!(
            !FontConfig {
                default_size: Some(14.0),
                ..Default::default()
            }
            .is_empty()
        );
    }

    /// build_font_definitions 接受 None 时仍能返回有效结果(走 CJK fallback).
    #[test]
    fn build_font_definitions_with_none_uses_cjk_fallback() {
        let fonts = build_font_definitions(None);
        // macOS 上至少有一个字体;非 macOS 上由 font-kit 提供;最差为空但不应 panic.
        eprintln!(
            "[build_none] font_data keys: {:?}",
            fonts.font_data.keys().collect::<Vec<_>>()
        );
    }

    /// 回归测试:没设字体时(`user_cfg=None`),CJK fallback 应追加到 Proportional 末尾,
    /// 不覆盖 egui 内置字体(避免破坏原始视觉).
    /// 这是重构时容易踩坑的点 — 用户没设字体时,英文应仍走 egui 内置的 Ubuntu-Light,
    /// 中文字符 fallback 到 STHeiti 兜底.
    #[test]
    fn no_user_font_preserves_builtin_proportional_order() {
        let fonts = build_font_definitions(None);
        let prop = fonts
            .families
            .get(&FontFamily::Proportional)
            .expect("Proportional 必须存在");
        eprintln!("[no_user] prop={prop:?}");
        // egui 内置字体应排在 STHeiti 之前;若 STHeiti 在首位,说明 prepend 错误地作用于 CJK fallback
        if let Some(stheiti_pos) = prop.iter().position(|k| k == "stheiti-sc-medium") {
            // STHeiti 应该不是 Proportional 的首位
            assert!(
                stheiti_pos > 0,
                "STHeiti 不应排在 Proportional 首位(用户未设字体时);prop={prop:?}"
            );
        }
        // 至少有一个 egui 内置字体在 Proportional 里(前提:font_data 中应有)
        let builtin_keys: Vec<&String> = prop
            .iter()
            .filter(|k| !k.starts_with("user_") && *k != "stheiti-sc-medium")
            .collect();
        assert!(
            !builtin_keys.is_empty(),
            "没设字体时,egui 内置字体应在 Proportional 中;prop={prop:?}"
        );
    }

    /// 反向验证:设了字体时,用户字体应排到 Proportional 首位.
    #[test]
    fn with_user_font_prepends_to_proportional() {
        // 用一个真实存在的 family,确保命中
        #[cfg(target_os = "macos")]
        let family = "Helvetica";
        #[cfg(not(target_os = "macos"))]
        let family = "DejaVu Sans";

        let cfg = FontConfig {
            family: Some(family.into()),
            ..Default::default()
        };
        let fonts = build_font_definitions(Some(&cfg));
        let prop = fonts.families.get(&FontFamily::Proportional).unwrap();
        let first = prop.first().expect("Proportional 不应为空");
        assert!(
            first.starts_with("user_"),
            "用户字体应排首位;first={first:?} prop={prop:?}"
        );
    }

    /// 多 family fallback 链:第一个不存在时 font-kit 应顺延到下一个,
    /// 整个 chain 应命中并产生 user_family_* 字体键.
    #[test]
    fn user_font_multi_family_chain() {
        // 用一个 chain,前两个通常在 macOS / 多数 Linux 上都存在(任一命中即可)
        #[cfg(target_os = "macos")]
        let chain = "Helvetica, Arial";
        #[cfg(not(target_os = "macos"))]
        let chain = "DejaVu Sans, Liberation Sans";

        let cfg = FontConfig {
            family: Some(chain.into()),
            ..Default::default()
        };
        let fonts = build_font_definitions(Some(&cfg));
        let keys: Vec<&String> = fonts.font_data.keys().collect();
        eprintln!("[multi_family] keys={keys:?}");
        // 应至少有一个 user_family_* 字体键(chain 中至少一个能找到)
        let user_keys: Vec<&&String> = keys
            .iter()
            .filter(|k| k.starts_with("user_family_"))
            .collect();
        assert!(
            !user_keys.is_empty(),
            "chain 中至少一个 family 应命中,实际 keys={keys:?}"
        );
        // key 是用 `,` 连接的 families 经 sanitize 后得到(注意代码用 join(",") 而不是直接 sanitize 原 chain)
        let joined = chain
            .split(',')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(",");
        let expected_key = format!("user_family_{}", sanitize_key_component(&joined));
        assert!(
            fonts.font_data.contains_key(&expected_key),
            "key 应为 {expected_key},实际 keys={keys:?}"
        );
        // Proportional 首位应是 user_family_* 字体
        let prop = fonts.families.get(&FontFamily::Proportional).unwrap();
        assert!(
            prop.first().unwrap().starts_with("user_family_"),
            "prop={prop:?}"
        );
    }

    /// chain 中所有 family 都找不到时,font-kit 返回 None,函数走 CJK fallback.
    #[test]
    fn user_font_multi_family_all_missing() {
        let cfg = FontConfig {
            family: Some("Definitely-Not-A-Font-XYZ, Also-Not-A-Font-ABC, Totally-Made-Up".into()),
            ..Default::default()
        };
        let fonts = build_font_definitions(Some(&cfg));
        // 不会 panic;fonts 可以为空或仅含 CJK fallback
        eprintln!(
            "[multi_missing] keys={:?}",
            fonts.font_data.keys().collect::<Vec<_>>()
        );
    }

    // =============================================================================
    // face 关键字模糊匹配算法(纯函数单测)
    // =============================================================================

    #[test]
    fn match_face_keyword_bold_matches_weight_700() {
        let fks = vec![
            vec!["regular".to_string()],
            vec!["bold".to_string()],
            vec!["light".to_string()],
        ];
        assert_eq!(match_face_keyword(&fks, "Bold"), Some(1));
        assert_eq!(match_face_keyword(&fks, "bold"), Some(1));
    }

    #[test]
    fn match_face_keyword_bold_italic_matches_both() {
        let fks = vec![
            vec!["regular".to_string()],
            vec!["bold".to_string()],
            vec!["bold".to_string(), "italic".to_string()],
            vec!["italic".to_string()],
        ];
        assert_eq!(match_face_keyword(&fks, "Bold Italic"), Some(2));
        assert_eq!(match_face_keyword(&fks, "italic bold"), Some(2));
    }

    #[test]
    fn match_face_keyword_treats_italic_and_oblique_as_equivalent() {
        let fks = vec![vec!["bold".to_string(), "oblique".to_string()]];
        assert_eq!(match_face_keyword(&fks, "Bold Italic"), Some(0));
    }

    #[test]
    fn match_face_keyword_no_match_returns_none() {
        let fks = vec![vec!["regular".to_string()], vec!["bold".to_string()]];
        assert_eq!(match_face_keyword(&fks, "Black"), None);
        assert_eq!(match_face_keyword(&fks, "Italic"), None);
    }

    #[test]
    fn match_face_keyword_extra_keyword_filters_out() {
        let fks = vec![
            vec!["bold".to_string()],
            vec!["bold".to_string(), "italic".to_string()],
        ];
        assert_eq!(match_face_keyword(&fks, "Bold Italic"), Some(1));
    }

    #[test]
    fn match_face_keyword_picks_more_specific_when_tied() {
        let fks = vec![
            vec!["bold".to_string()],
            vec!["bold".to_string(), "italic".to_string()],
        ];
        // 只查 "Bold" → 两条都命中,keyword 少者优先(纯 face)
        assert_eq!(match_face_keyword(&fks, "Bold"), Some(0));
    }

    #[test]
    fn match_face_keyword_empty_query_returns_none() {
        let fks = vec![vec!["regular".to_string()]];
        assert_eq!(match_face_keyword(&fks, ""), None);
        assert_eq!(match_face_keyword(&fks, "   "), None);
    }

    #[test]
    fn keyword_for_weight_buckets() {
        assert_eq!(keyword_for_weight(100), "thin");
        assert_eq!(keyword_for_weight(150), "thin");
        assert_eq!(keyword_for_weight(200), "extralight");
        assert_eq!(keyword_for_weight(300), "light");
        assert_eq!(keyword_for_weight(400), "regular");
        assert_eq!(keyword_for_weight(500), "medium");
        assert_eq!(keyword_for_weight(600), "semibold");
        assert_eq!(keyword_for_weight(700), "bold");
        assert_eq!(keyword_for_weight(800), "extrabold");
        assert_eq!(keyword_for_weight(900), "black");
        assert_eq!(keyword_for_weight(0), "thin");
    }

    #[test]
    fn keyword_for_style_returns_correct() {
        use font_kit::properties::Style;
        assert_eq!(keyword_for_style(Style::Normal), "");
        assert_eq!(keyword_for_style(Style::Italic), "italic");
        assert_eq!(keyword_for_style(Style::Oblique), "oblique");
    }

    // =============================================================================
    // face 字段集成测试(依赖系统字体,跨平台安全)
    // =============================================================================

    /// face="Bold" 在 macOS Helvetica 上应命中 weight=700 的 face.
    #[cfg(target_os = "macos")]
    #[test]
    fn face_keyword_bold_resolves_on_macos_helvetica() {
        let cfg = FontConfig {
            family: Some("Helvetica".into()),
            face: Some("Bold".into()),
            ..Default::default()
        };
        let result = load_user_font(&cfg);
        assert!(result.is_some(), "macOS Helvetica Bold 应被命中");
        let (key, _) = result.unwrap();
        assert!(
            key.starts_with("user_face_Bold") || key.starts_with("user_family_Helvetica"),
            "应命中 Bold face 或回退到 Helvetica family,实际 {key}"
        );
    }

    /// face="Bold Italic" 应同时要求 weight=700 + italic.
    /// macOS Helvetica 有 Bold Italic face,style=Italic,应直接命中.
    #[cfg(target_os = "macos")]
    #[test]
    fn face_keyword_bold_italic_resolves_or_falls_back_on_helvetica() {
        let cfg = FontConfig {
            family: Some("Helvetica".into()),
            face: Some("Bold Italic".into()),
            ..Default::default()
        };
        let result = load_user_font(&cfg);
        assert!(result.is_some(), "Helvetica Bold Italic 应被命中");
        let (key, _) = result.unwrap();
        assert!(
            key.starts_with("user_face_Bold_Italic") || key.starts_with("user_family_Helvetica"),
            "系统字体元数据不可匹配时应回退到 Helvetica best_match,实际 key={key}"
        );
    }

    /// face 写不存在的关键字 → 回退到 best_match(不返回 None).
    #[cfg(target_os = "macos")]
    #[test]
    fn face_keyword_unknown_falls_back() {
        let cfg = FontConfig {
            family: Some("Helvetica".into()),
            face: Some("NonExistentStyleXYZ".into()),
            weight: Some(400),
            ..Default::default()
        };
        let result = load_user_font(&cfg);
        assert!(result.is_some(), "face 模糊失败应回退到 best_match");
        let (key, _) = result.unwrap();
        assert!(
            key.starts_with("user_family_"),
            "fallback 后 key 应是 user_family_*,实际 {key}"
        );
    }

    /// path 存在时 face 字段被忽略.
    #[test]
    fn face_field_ignored_when_path_set() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("face_test.ttf");
        std::fs::write(&path, b"").unwrap();
        let cfg = FontConfig {
            path: Some(path),
            face: Some("Bold".into()),
            ..Default::default()
        };
        assert!(
            load_user_font(&cfg).is_none(),
            "path 空文件应返回 None,不走 face 逻辑"
        );
    }

    /// face 是空白字符串 → 等同 None,走 weight/style 路径.
    #[cfg(target_os = "macos")]
    #[test]
    fn face_empty_string_treated_as_unset() {
        let cfg = FontConfig {
            family: Some("Helvetica".into()),
            face: Some("   ".into()),
            weight: Some(700),
            ..Default::default()
        };
        let result = load_user_font(&cfg);
        assert!(result.is_some(), "face=空应走 weight/style best_match");
        let (key, _) = result.unwrap();
        assert!(
            key.starts_with("user_family_"),
            "fallback 后 key 应是 user_family_*,实际 {key}"
        );
    }

    /// 用户字体 family 命中时,应被放到 families[Proportional] 的首位.
    /// 跨平台:用确实存在的 family(macOS Helvetica),其它平台用 CJK 兜底并跳过.
    #[test]
    fn user_font_prepended_to_proportional_family() {
        // macOS 几乎都有 Helvetica;其它平台用 SansSerif 兜底.
        #[cfg(target_os = "macos")]
        let family = "Helvetica";
        #[cfg(not(target_os = "macos"))]
        let family = "DejaVu Sans"; // 常见 Linux 字体,缺失时 font-kit 会回退到 SansSerif

        let cfg = FontConfig {
            family: Some(family.into()),
            ..Default::default()
        };
        let fonts = build_font_definitions(Some(&cfg));
        let prop = fonts
            .families
            .get(&FontFamily::Proportional)
            .expect("Proportional family 必须存在");
        eprintln!(
            "[user_font] prop={prop:?} font_data keys={:?}",
            fonts.font_data.keys().collect::<Vec<_>>()
        );
        // 至少有一个 user_ 开头的 key(用户字体或兜底被 sanitize 后的 key)
        let has_user_key = fonts.font_data.keys().any(|k| k.starts_with("user_"));
        assert!(
            has_user_key,
            "应有 user_* 字体键,实际 keys={:?}",
            fonts.font_data.keys().collect::<Vec<_>>()
        );
        // Proportional 家族首位应包含 user_ 字体名
        let first = prop.first().expect("Proportional 不应为空");
        assert!(
            first.starts_with("user_"),
            "用户字体应排在 Proportional 首位,实际 prop={prop:?}"
        );
    }

    /// apply_default_size 改变 Body 字号.
    #[test]
    fn apply_default_size_overrides_text_styles() {
        use eframe::egui::Theme;
        let ctx = Context::default();
        let original = ctx
            .style_of(Theme::Light)
            .text_styles
            .get(&TextStyle::Body)
            .map(|f| f.size)
            .unwrap_or(13.0);
        apply_default_size(&ctx, Some(20.0));
        let new_light = ctx
            .style_of(Theme::Light)
            .text_styles
            .get(&TextStyle::Body)
            .expect("Body 必须存在")
            .size;
        let new_dark = ctx
            .style_of(Theme::Dark)
            .text_styles
            .get(&TextStyle::Body)
            .expect("Body 必须存在")
            .size;
        assert!(
            (new_light - 20.0).abs() < 0.01,
            "Light Body 字号应被覆盖为 20.0,实际 {new_light}"
        );
        assert!(
            (new_dark - 20.0).abs() < 0.01,
            "Dark Body 字号应被覆盖为 20.0,实际 {new_dark}"
        );
        // 还原
        apply_default_size(&ctx, Some(original));
    }

    /// apply_default_size(None) 不修改 style.
    #[test]
    fn apply_default_size_none_is_noop() {
        use eframe::egui::Theme;
        let ctx = Context::default();
        let before_light: std::collections::HashMap<TextStyle, f32> = ctx
            .style_of(Theme::Light)
            .text_styles
            .iter()
            .map(|(k, v)| (k.clone(), v.size))
            .collect();
        apply_default_size(&ctx, None);
        let after_light: std::collections::HashMap<TextStyle, f32> = ctx
            .style_of(Theme::Light)
            .text_styles
            .iter()
            .map(|(k, v)| (k.clone(), v.size))
            .collect();
        assert_eq!(
            before_light, after_light,
            "apply_default_size(None) 不应改变 text_styles"
        );
    }

    /// apply_default_size 对非正 / NaN 输入跳过(不 panic).
    #[test]
    fn apply_default_size_rejects_invalid() {
        let ctx = Context::default();
        apply_default_size(&ctx, Some(0.0));
        apply_default_size(&ctx, Some(-1.0));
        apply_default_size(&ctx, Some(f32::NAN));
        // 不 panic 即通过
    }

    /// sanitize_key_component 把所有非 [A-Za-z0-9_] 替换为下划线.
    #[test]
    fn sanitize_key_component_basic() {
        assert_eq!(sanitize_key_component("PingFang SC"), "PingFang_SC");
        assert_eq!(sanitize_key_component("foo/bar.ttf"), "foo_bar_ttf");
        assert_eq!(sanitize_key_component(""), "default");
        assert_eq!(sanitize_key_component("中文"), "__");
    }

    /// prepend_unique 不重复插入.
    #[test]
    fn prepend_unique_no_duplicates() {
        let mut family: Vec<String> = vec!["Hack".into(), "Mono".into()];
        prepend_unique(&mut family, &["User1".into(), "User2".into()]);
        assert_eq!(family, vec!["User1", "User2", "Hack", "Mono"]);
        // 再次 prepend,不会重复
        prepend_unique(&mut family, &["User1".into()]);
        assert_eq!(family, vec!["User1", "User2", "Hack", "Mono"]);
    }

    /// 字体安装流程不应 panic.
    #[test]
    fn set_fonts_with_build_font_definitions_does_not_panic() {
        let ctx = Context::default();
        ctx.set_fonts(build_font_definitions(None));
    }

    /// macOS 上应能找到至少一个 CJK 字体.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_finds_cjk_font() {
        let source = SystemSource::new();
        for fam in cjk_families() {
            if let Some((_, real, bytes)) = load_font_info(&source, fam) {
                assert!(!bytes.is_empty(), "{real} 字节不应为空");
                assert!(
                    bytes.len() > 100_000,
                    "{real} 应 > 100KB(实际 {} bytes)",
                    bytes.len()
                );
                eprintln!("[macos] 命中 {real} ({} bytes)", bytes.len());
                return;
            }
        }
        eprintln!("[skip] macOS 上未在前 5 个候选中找到 CJK 字体");
    }

    /// 不存在的 family 返回 None,允许调用方继续尝试候选项.
    #[test]
    fn load_font_info_returns_none_for_missing_family() {
        let source = SystemSource::new();
        let result = load_font_info(
            &source,
            &FamilyName::Title("Definitely-Not-A-Font-XYZ".into()),
        );
        assert!(result.is_none());
    }

    /// 路径字体名取自 file_stem;Memory handle 在 load 失败时走 fallback.
    #[test]
    fn handle_real_name_extracts_from_path_or_falls_back() {
        let h_path_ok = Handle::Path {
            path: std::path::PathBuf::from("/tmp/some-font.ttf"),
            font_index: 0,
        };
        assert_eq!(handle_real_name(&h_path_ok, "<unknown>"), "some-font");

        let h_no_ext = Handle::Path {
            path: std::path::PathBuf::from("/no/extension"),
            font_index: 0,
        };
        assert_eq!(handle_real_name(&h_no_ext, "<unknown>"), "extension");

        let h_root = Handle::Path {
            path: std::path::PathBuf::from("/"),
            font_index: 0,
        };
        // Path file_stem 返回 None → 兜底到传入的 fallback
        assert_eq!(handle_real_name(&h_root, "<unknown>"), "<unknown>");

        // Memory 句柄 load() 在 cargo test 沙箱里大概率失败 → 也走 fallback.
        let h_mem = Handle::Memory {
            bytes: Arc::new(b"not a real font".to_vec()),
            font_index: 0,
        };
        assert_eq!(handle_real_name(&h_mem, "<unknown>"), "<unknown>");
    }

    /// load_handle_bytes 对 Path 句柄的兜底.
    #[test]
    fn load_handle_bytes_returns_bytes_for_existing_path() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("dummy.ttf");
        std::fs::write(&path, b"hello").expect("write");
        let handle = Handle::Path {
            path,
            font_index: 0,
        };
        let bytes = load_handle_bytes(&handle).expect("应读出");
        assert_eq!(&*bytes, b"hello");
    }

    /// 安装字体后,egui 应具备中英文常用字符的 glyph.
    #[test]
    fn installed_font_supports_zh_en_glyphs() {
        let ctx = Context::default();
        ctx.set_fonts(build_font_definitions(None));
        ctx.begin_pass(eframe::egui::RawInput {
            screen_rect: Some(eframe::egui::Rect::from_min_size(
                Default::default(),
                eframe::egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        });

        let font_id = FontId::new(14.0, FontFamily::Proportional);
        // 中英文 + 数字 + 标点(覆盖用户实际可能用到的所有 ASCII + 简中常用字)
        let sample = "中文字符测试 你好世界 ABCabc 0123 _-:.,!?";

        // 0.35:FontsView::has_glyphs(&mut self, &FontId, &str) -> bool
        let all_present = ctx.fonts_mut(|f| f.has_glyphs(&font_id, sample));
        assert!(
            all_present,
            "部分字符在 Proportional 字体族中仍无 glyph(仍是方块),sample={sample:?}"
        );
    }

    /// UI 里当图标用的符号必须有字形.
    ///
    /// 缺字形时 egui 画的是一个**豆腐块方框**,用户看到的是「这里有个坏掉的控件」,
    /// 而不是「点这里关闭」—— 上一轮日期字段的 `📆` 就是这么发现的(egui 内置字体
    /// 和系统 CJK 都没有).这条把当前用到的图标字符一次钉住,以后再加图标就有
    /// 回归保护,不用等截图才发现.
    #[test]
    fn ui_icon_glyphs_exist() {
        let ctx = Context::default();
        ctx.set_fonts(build_font_definitions(None));
        ctx.begin_pass(eframe::egui::RawInput {
            screen_rect: Some(eframe::egui::Rect::from_min_size(
                Default::default(),
                eframe::egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        });

        let font_id = FontId::new(14.0, FontFamily::Proportional);
        let missing: Vec<String> = [
            ("×", "过滤条的关闭按钮"),
            ("▼", "日期字段的可点提示"),
            ("↑", "string_list 的上移按钮"),
            ("↓", "string_list 的下移按钮"),
            ("↻", "「Reload from disk」按钮"),
            ("○", "状态栏的未保存标记"),
            ("●", "侧栏的已修改标记"),
            ("⌘", "菜单里的快捷键前缀"),
            ("※", "「未加载 schema 文件」警告"),
        ]
        .into_iter()
        .filter(|(chr, _)| !ctx.fonts_mut(|f| f.has_glyphs(&font_id, chr)))
        .map(|(chr, what)| format!("{chr} ({what})"))
        .collect();
        assert!(
            missing.is_empty(),
            "这些图标字符在字体链里没有字形,画出来是豆腐块: {missing:?}"
        );
    }

    /// 字体定义构建不依赖 egui Context.
    #[test]
    fn build_font_definitions_is_pure() {
        let fonts = build_font_definitions(None);
        let has_cjk = !fonts.font_data.is_empty();
        eprintln!(
            "[build_font_definitions] font_data keys: {:?}",
            fonts.font_data.keys().collect::<Vec<_>>()
        );
        #[cfg(target_os = "macos")]
        assert!(
            has_cjk,
            "macOS 上 build_font_definitions 应至少返回 1 个字体"
        );
    }

    /// macOS 直接路径应返回有效的 TTC 数据.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_fast_path_hits_stheiti_directly() {
        let bytes =
            try_load_stheiti_fast_path().expect("macOS 快速路径应能直接读到 STHeiti Medium.ttc");
        // .ttc magic: 'ttcf' (0x74746366)
        assert_eq!(&bytes[..4], b"ttcf", "文件应以 .ttc magic 开头");
        // STHeiti Medium.ttc 实测 53MB 左右
        assert!(
            bytes.len() > 10_000_000,
            "STHeiti Medium.ttc 应 > 10MB(实际 {} bytes),否则可能读错文件",
            bytes.len()
        );
        eprintln!("[fast_path] 直接读取 {} bytes ✓", bytes.len());
    }

    /// macOS 字体定义应注册简体中文 face 的稳定 key.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_build_uses_fast_path_key() {
        let fonts = build_font_definitions(None);
        let keys: Vec<&String> = fonts.font_data.keys().collect();
        eprintln!("[build_cjk] font_data keys: {keys:?}");
        assert!(
            keys.contains(&&"stheiti-sc-medium".to_string()),
            "macOS 上应使用 fast path 加载 STHeiti Medium.ttc,预期 key='stheiti-sc-medium',实际 keys={keys:?}"
        );
    }

    /// 系统文件缓存命中时,直接读取应保持在 100ms 内.
    /// 预热将磁盘速度差异排除在断言之外,使测试聚焦稳态路径开销.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_fast_path_warm_under_100ms() {
        use std::time::Instant;
        // 热身:把文件读进 OS 文件缓存(结果丢弃)
        let _ = try_load_stheiti_fast_path();
        // 正式测:第二次读应该命中 page cache
        let t0 = Instant::now();
        let bytes = try_load_stheiti_fast_path().expect("fast path 应命中");
        let dt = t0.elapsed();
        eprintln!(
            "[fast_path] warm cache 读 {} bytes 耗时 {dt:?}",
            bytes.len()
        );
        assert!(
            dt.as_millis() < 100,
            "fast path warm cache 应 < 100ms(实测 {dt:?}),如果失败说明 OS 文件缓存退化了"
        );
    }

    /// FontLoader::spawn 应在 200ms 内返回,避免阻塞窗口创建.
    #[test]
    fn font_loader_does_not_block_main() {
        use std::time::Instant;
        let t0 = Instant::now();
        let mut loader = FontLoader::spawn(None);
        let spawn_dt = t0.elapsed();
        assert!(
            spawn_dt.as_millis() < 200,
            "spawn 后台字体加载应 < 200ms(实测 {spawn_dt:?}),不能让启动卡住"
        );
        let result = loader.join_timeout(BACKGROUND_LOAD_TIMEOUT);
        assert!(result.is_some(), "后台加载应在超时前完成");
    }

    /// FontLoader::try_take 仅投递一次完成结果.
    #[test]
    fn font_loader_try_take_returns_when_ready() {
        let mut loader = FontLoader::spawn(None);
        let mut got = None;
        // 按**截止时刻**轮询,而不是"200 次 × 25ms" —— 后者是超时的第二份拷贝,
        // 改上面那个常量时不会跟着变.
        let deadline = std::time::Instant::now() + BACKGROUND_LOAD_TIMEOUT;
        while std::time::Instant::now() < deadline {
            if let Some(fonts) = loader.try_take() {
                got = Some(fonts);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(got.is_some(), "负载结束前应能从 loader 拿到 fonts");
        assert!(
            loader.try_take().is_none(),
            "take 后再次 try_take 应为 None"
        );
    }

    /// FontLoader::spawn(Some(cfg)) 也应正常工作.
    #[test]
    fn font_loader_spawn_with_user_config() {
        let cfg = FontConfig {
            family: Some("Definitely-Not-A-Real-Font-XYZ".into()),
            ..Default::default()
        };
        let mut loader = FontLoader::spawn(Some(cfg));
        let got = loader.join_timeout(BACKGROUND_LOAD_TIMEOUT);
        assert!(got.is_some(), "spawn(Some) 也应在超时前完成");
    }

    /// FontLoader::done() 占位 loader 不 spawn 线程.
    #[test]
    fn font_loader_done_placeholder() {
        let mut loader = FontLoader::done();
        assert!(loader.is_done());
        assert!(loader.try_take().is_none());
    }
}
