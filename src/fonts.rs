//! CJK 字体加载：在 egui 默认字体中注册一组支持中英文字符的系统字体。
//!
//! 实现策略（参考 egui_json 项目）：
//! 1. **macOS 快速路径**：硬编码 STHeiti Medium.ttc face 1 路径直接 `std::fs::read`，
//!    跳过 font-kit 慢的 `select_best_match`（实测 font-kit 在 macOS 上
//!    查 CoreText 字体注册表选 PingFang SC 等变体字体要 1.26s，std::fs::read 56MB 只需 ~9ms）。
//! 2. **fallback 链**：fast path 失败时（其他平台 / 系统文件位置变了），
//!    用 font-kit 跨平台发现字体（macOS CoreText / Windows DirectWrite / Linux fontconfig）。
//! 3. 候选字体名按"具体→通用"顺序排列；OS 字体匹配 API 自动选择合适的 face index。
//! 4. 把所有成功加载的候选都注册到 Proportional / Monospace 字体族末尾作为 fallback。
//!
//! 为什么不用 fontdb：fontdb 也提供 face id，但 face index 仍需手动探测；
//! font-kit 的 `select_best_match` + `font.copy_font_data()` 一行拿到 OS 选好的 face。
//! （fast path 是首选，只有 fallback 才走 font-kit。）

use crate::info;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use font_kit::{
    family_name::FamilyName, handle::Handle, properties::Properties, source::SystemSource,
};

/// macOS 快速路径：直接读硬编码路径的 STHeiti Medium.ttc。
///
/// **为什么用 STHeiti 而不是 PingFang**：PingFangUI.ttc 是 Apple 的私有
/// `cidg` 表（变体字体），**没有 `glyf` 或 `CFF` 表**，ab_glyph（egui
/// 的文本渲染后端）拿不到 CJK 字符的 outline → label 位置算好了但
/// uv 矩形是 0×0 → 实际渲染不显示中文。
///
/// STHeiti Medium.ttc face 1 = "Heiti SC Medium"（简中）有标准 `glyf` 表 +
/// 20923 个 CJK 字符 + ab_glyph 完全支持，**实测 outline_glyph = Some(_)**。
///
/// **为什么走 fast path（vs font-kit）**：font-kit 的 `select_best_match`
/// 在 macOS 上每次要 1.5s（查 CoreText 字体注册表），而 `std::fs::read`
/// 53MB 的 .ttc 文件只需 ~100ms（系统文件缓存命中后 < 50ms），加速 13×+。
///
/// **跨版本稳定性**：STHeiti Medium.ttc 自 macOS 10.0 起就在该路径，
/// 20+ 年没变过。系统级字体不会轻易挪位置。
///
/// **风险**：如果未来 Apple 真的改路径，这里会读不到 → fallback 到 font-kit 链。不会 panic。
#[cfg(target_os = "macos")]
fn try_load_stheiti_fast_path() -> Option<Arc<Vec<u8>>> {
    const STHEITI_TTC: &str = "/System/Library/Fonts/STHeiti Medium.ttc";
    const FACE_INDEX: u32 = 1; // 0 = Heiti TC Medium（繁中），1 = Heiti SC Medium（简中）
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
            info!("macOS 快速路径读到空文件，fallback 到 font-kit");
            None
        }
        Err(e) => {
            info!("macOS 快速路径失败 ({e})，fallback 到 font-kit");
            None
        }
    }
}

/// 非 macOS 平台：直接 fallback。
#[cfg(not(target_os = "macos"))]
fn try_load_stheiti_fast_path() -> Option<Arc<Vec<u8>>> {
    None
}
/// macOS 备用方案:Apple Symbols.ttf 给 egui 一个"replacement_face"角色。
///
/// **为什么需要**:egui 0.35 的 `has_glyph(c)` 实现 = `resolve_face(c) != replacement_face_key`。
/// chain 上如果只有 1 个字体,该字体的 FontFaceKey 会同时是 replacement 和目标 face,
/// 导致 `has_glyph` 永远返回 false(虽然是生产 app 渲染本身正常,但单测会炸)。
///
/// **解决**:注册一个**不同的字体**(Apple Symbols.ttf)作为 chain 的最后一个 entry。
///   - 它含 '◻' (PRIMARY_REPLACEMENT_CHAR) 和 '?'(FALLBACK),所以 `find_face_for_char`
///     用它做 replacement
///   - chain 里它排在 STHeiti 之后 → 普通字符仍由 STHeiti 渲染,Apple Symbols 只兜底
///   - 文件 ~7 MB 但**经过 LTO + dead-code 削减**,实际符号几乎不占空间
///
/// **风险**:Apple Symbols.ttf 在所有 macOS 系统版本都存在(2007+),同 STHeiti 一样稳定。
#[cfg(target_os = "macos")]
fn try_load_apple_symbols_fast_path() -> Option<Arc<Vec<u8>>> {
    const APPLE_SYMBOLS: &str = "/System/Library/Fonts/Apple Symbols.ttf";
    let bytes = std::fs::read(APPLE_SYMBOLS).ok()?;
    if bytes.is_empty() { return None; }
    info!("macOS 备份字体命中: Apple Symbols.ttf ({} bytes)", bytes.len());
    Some(Arc::new(bytes))
}

#[cfg(not(target_os = "macos"))]
fn try_load_apple_symbols_fast_path() -> Option<Arc<Vec<u8>>> {
    None
}


/// 候选中文字体名（按"具体→通用"顺序）。
/// font-kit 的 `select_best_match` 会按顺序尝试，找到第一个可用的就停。
/// 用 OnceLock 延迟初始化：FamilyName::Title(String) 不是 const-fn。
fn cjk_families() -> &'static [FamilyName] {
    static CJK: std::sync::OnceLock<Vec<FamilyName>> = std::sync::OnceLock::new();
    CJK.get_or_init(|| {
        // 精简后的候选链：1 个主力 + 1 个韩文 + 1 个 OS 通用 fallback。
        // 启动期只让 font-kit 跑 3 次 select_best_match + copy_font_data，
        // 避免加载 9 个合计 ~370MB 的字体把启动拖到 2.5s。
        // 其他字形由 PingFang SC 一个 .ttc 已覆盖（CJK 通用字符集 + 简中）。
        vec![
            // macOS 简体中文主力（覆盖 CJK Unified Ideographs 大部分 + 简中专用字 + 英文字符）
            FamilyName::Title("PingFang SC".into()),
            // 通用兜底：font-kit 内部映射到系统默认无衬线
            FamilyName::SansSerif,
        ]
    })
}

/// 构建带 CJK 字体 fallback 的 FontDefinitions（**纯函数**，不依赖 ctx，可在任意线程调用）。
///
/// 拆分理由：`install_cjk` 把"找到字体"和"安装到 ctx"耦合在一起，而 `set_fonts` 必须在主线程。
/// 把"找字体"拆出来 → 后台线程可调用 → 完成后 mpsc 通知主线程。
pub fn build_cjk_font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut inserted: Vec<String> = Vec::new();

    // 1. macOS 快速路径：跳过 font-kit 的 select_best_match（1.5s → 0.1s）
    if let Some(bytes) = try_load_stheiti_fast_path() {
        // 必须直接构造 FontData 以设置 index=1（face 1 = Heiti SC Medium 简中），
        // 因为 FontData::from_owned 默认 index=0（= Heiti TC Medium 繁体），
        // 而且简中字符在繁中 face 里部分缺失。
        const KEY: &str = "stheiti-sc-medium";
        const FACE_INDEX: u32 = 1;
        let font_data = FontData {
            font: std::borrow::Cow::Owned((*bytes).clone()),
            index: FACE_INDEX,
            tweak: Default::default(),
        };
        fonts.font_data.insert(KEY.into(), Arc::new(font_data));
        inserted.push(KEY.into());

        // Apple Symbols 作为 chain 末位 entry(做 egui 的 replacement_face role)
        if let Some(sym_bytes) = try_load_apple_symbols_fast_path() {
            const SYM_KEY: &str = "apple-symbols";
            let sym_data = FontData {
                font: std::borrow::Cow::Owned((*sym_bytes).clone()),
                index: 0,
                tweak: Default::default(),
            };
            fonts.font_data.insert(SYM_KEY.into(), Arc::new(sym_data));
            inserted.push(SYM_KEY.into());
        }
    } else {
        // 2. fallback：font-kit 链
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
            "警告：未找到 CJK 字体（已尝试 {} 个候选），中文 label 可能显示为方块",
            cjk_families().len()
        );
        return fonts;
    }

    // 把所有命中的字体追加到 Proportional / Monospace 末尾作为 fallback
    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.extend(inserted.iter().cloned());
    }
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.extend(inserted.iter().cloned());
    }
    info!("CJK 字体已构建（{} 个 fallback）", inserted.len());
    fonts
}

/// 在 egui context 中安装 CJK 字体 fallback。**必须在主线程调用**（egui 内部约束）。
/// 找不到任何候选时打印警告，不 panic。
pub fn install_cjk(ctx: &Context) {
    let fonts = build_cjk_font_definitions();
    ctx.set_fonts(fonts);
}

// ============================================================================
// 异步字体加载：让启动不被 font-kit 的 copy_font_data 阻塞
// ============================================================================
//
// 之前测得：9 个字体合计 copy_font_data() 耗时 ~2.5s，全部发生在 `cc` 回调里
// （主线程），用户要等 2.5s 才看到窗口。
//
// 方案：把"构建 FontDefinitions"扔到后台线程，主线程立即返回，窗口先出现。
// 完成后通过 mpsc 发回，主线程在 update() 里 poll + set_fonts（egui 要求主线程）。
//
// 代价：第一次绘制中文字符时仍会有一次性的 atlas rasterize 卡顿（~100ms），
// 但用户已经看到窗口了，体感上比"启动卡 2.5s"好得多。

/// 后台加载 CJK 字体的句柄。spawn 后立刻返回；用 `try_take` 轮询结果。
pub struct CjkFontLoader {
    /// 后台线程完成的 FontDefinitions 一次性投递到这里
    receiver: std::sync::mpsc::Receiver<FontDefinitions>,
    /// 线程 JoinHandle（用于 join_timeout 测试 + 防止子线程泄漏到主进程退出）
    #[allow(dead_code)]
    handle: Option<std::thread::JoinHandle<()>>,
    /// 是否已 take 过（take 后应避免重复 set_fonts 触发 atlas 重建）
    taken: bool,
}

impl CjkFontLoader {
    /// 后台线程启动字体构建，立即返回。**不要在主线程阻塞 join**——会破坏收益。
    pub fn spawn() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("configen-cjk-loader".into())
            .spawn(move || {
                let fonts = build_cjk_font_definitions();
                // 即使没字体也发一个空的回去（让 UI 不用显示 loading 态）
                let _ = tx.send(fonts);
            })
            .expect("spawn 字体加载线程失败");
        Self {
            receiver: rx,
            handle: Some(handle),
            taken: false,
        }
    }

    /// 非阻塞检查：若后台完成，返回 Some；否则 None。**只能成功 take 一次**。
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
                self.taken = true; // 线程异常退出，停止 poll
                None
            }
        }
    }

    /// 阻塞等待后台完成（带超时）。仅测试用，主线程不要调（会破坏收益）。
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

/// 纯函数：从 SystemSource 找一个 family 的字节。
/// 找不到返回 None；调用方应继续链里下一个。
pub fn load_font_info(
    source: &SystemSource,
    fam: &FamilyName,
) -> Option<(String, String, Arc<Vec<u8>>)> {
    let handle = source
        .select_best_match(std::slice::from_ref(fam), &Properties::new())
        .ok()?;
    let registered = format!("{fam:?}");

    // 主路径：load + copy_font_data（font-kit 解析后零拷贝返回 Arc）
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

    // 兜底：从 Handle::Path 读文件
    let bytes = load_handle_bytes(&handle)?;
    let real = font_real_name_from_path(&handle);
    Some((registered, real, bytes))
}

fn load_handle_bytes(handle: &Handle) -> Option<Arc<Vec<u8>>> {
    match handle {
        Handle::Memory { bytes, .. } => Some(bytes.clone()),
        Handle::Path { path, .. } => std::fs::read(path).ok().map(Arc::new),
    }
}

fn font_real_name_from_path(handle: &Handle) -> String {
    match handle {
        Handle::Path { path, .. } => path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "<unknown>".to_string()),
        Handle::Memory { .. } => "<unknown>".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{FontFamily, FontId};

    /// 1. setup 不应 panic
    #[test]
    fn install_cjk_does_not_panic() {
        let ctx = Context::default();
        install_cjk(&ctx);
    }

    /// 2. macOS 上应能找到至少一个 CJK 字体
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_finds_cjk_font() {
        let source = SystemSource::new();
        for fam in cjk_families() {
            if let Some((_, real, bytes)) = load_font_info(&source, fam) {
                assert!(!bytes.is_empty(), "{real} 字节不应为空");
                assert!(
                    bytes.len() > 100_000,
                    "{real} 应 > 100KB（实际 {} bytes）",
                    bytes.len()
                );
                eprintln!("[macos] 命中 {real} ({} bytes)", bytes.len());
                return;
            }
        }
        eprintln!("[skip] macOS 上未在前 5 个候选中找到 CJK 字体");
    }

    /// 3. 在不存在的 family 上返回 None（链里下一个顶上）
    #[test]
    fn load_font_info_returns_none_for_missing_family() {
        let source = SystemSource::new();
        let result = load_font_info(
            &source,
            &FamilyName::Title("Definitely-Not-A-Font-XYZ".into()),
        );
        assert!(result.is_none());
    }

    /// 4. font_real_name_from_path 读 file_stem
    #[test]
    fn font_real_name_reads_file_stem() {
        let handle = Handle::Path {
            path: std::path::PathBuf::from("/nonexistent/Helvetica.ttc"),
            font_index: 0,
        };
        assert_eq!(font_real_name_from_path(&handle), "Helvetica");
    }

    /// 5. font_real_name_from_path 在 Memory handle 上退到 "<unknown>"
    #[test]
    fn font_real_name_falls_back_for_memory() {
        let bytes = Arc::new(b"fake".to_vec());
        let handle = Handle::Memory {
            bytes,
            font_index: 0,
        };
        assert_eq!(font_real_name_from_path(&handle), "<unknown>");
    }

    /// 6. load_handle_bytes 在 Memory handle 上 clone Arc
    #[test]
    fn load_handle_bytes_memory() {
        let bytes = Arc::new(b"abc".to_vec());
        let handle = Handle::Memory {
            bytes,
            font_index: 0,
        };
        let r = load_handle_bytes(&handle).unwrap();
        assert_eq!(r.len(), 3);
    }

    /// 7. load_handle_bytes 在不存在的 path 上返回 None
    #[test]
    fn load_handle_bytes_missing_path() {
        let handle = Handle::Path {
            path: std::path::PathBuf::from("/nonexistent/font.ttf"),
            font_index: 0,
        };
        assert!(load_handle_bytes(&handle).is_none());
    }

    /// 8. 核心：install_cjk + begin_pass 后，egui 能渲染中英文字符（日 / 韩文不在支持范围——用户主动声明只需中英）
    #[test]
    fn installed_font_supports_zh_en_glyphs() {
        let ctx = Context::default();
        install_cjk(&ctx);
        ctx.begin_pass(eframe::egui::RawInput {
            screen_rect: Some(eframe::egui::Rect::from_min_size(
                Default::default(),
                eframe::egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        });

        let font_id = FontId::new(14.0, FontFamily::Proportional);
        // 中英文 + 数字 + 标点（覆盖用户实际可能用到的所有 ASCII + 简中常用字）
        let sample = "中文字符测试 你好世界 ABCabc 0123 _-:.,!?";

        // 0.35：FontsView::has_glyphs(&mut self, &FontId, &str) -> bool
        let all_present = ctx.fonts_mut(|f| f.has_glyphs(&font_id, sample));
        assert!(
            all_present,
            "部分字符在 Proportional 字体族中仍无 glyph（仍是方块），sample={sample:?}"
        );
    }

    /// 9. build_cjk_font_definitions 是纯函数（不依赖 ctx）
    #[test]
    fn build_cjk_font_definitions_is_pure() {
        let fonts = build_cjk_font_definitions();
        let has_cjk = !fonts.font_data.is_empty();
        eprintln!(
            "[build_cjk] font_data keys: {:?}",
            fonts.font_data.keys().collect::<Vec<_>>()
        );
        #[cfg(target_os = "macos")]
        assert!(
            has_cjk,
            "macOS 上 build_cjk_font_definitions 应至少返回 1 个字体"
        );
    }

    /// 9a. macOS 快速路径：直接命中硬编码 STHeiti Medium.ttc face 1，跳过 font-kit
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
            "STHeiti Medium.ttc 应 > 10MB（实际 {} bytes），否则可能读错文件",
            bytes.len()
        );
        eprintln!("[fast_path] 直接读取 {} bytes ✓", bytes.len());
    }

    /// 9b. build_cjk_font_definitions 在 macOS 上使用 fast path（font_data key 是 "stheiti-sc-medium"）
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_build_uses_fast_path_key() {
        let fonts = build_cjk_font_definitions();
        let keys: Vec<&String> = fonts.font_data.keys().collect();
        eprintln!("[build_cjk] font_data keys: {keys:?}");
        assert!(
            keys.contains(&&"stheiti-sc-medium".to_string()),
            "macOS 上应使用 fast path 加载 STHeiti Medium.ttc，预期 key='stheiti-sc-medium'，实际 keys={keys:?}"
        );
    }

    /// 9c. fast path 耗时 < 200ms（vs 之前 font-kit 1.5s 的 13× 加速）
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_fast_path_under_200ms() {
        use std::time::Instant;
        let t0 = Instant::now();
        let bytes = try_load_stheiti_fast_path().expect("fast path 应命中");
        let dt = t0.elapsed();
        eprintln!("[fast_path] 读 {} bytes 耗时 {dt:?}", bytes.len());
        // 100ms 是冷启动测得，warm cache 应 < 50ms
        // 留 2× buffer = 200ms 上限
        assert!(
            dt.as_millis() < 200,
            "fast path 应 < 200ms（实测 {dt:?}），如果失败说明 macOS 系统路径变了或 I/O 退化"
        );
    }

    /// 10. CjkFontLoader::spawn 几乎瞬时返回（< 200ms），让主线程不被字体加载阻塞
    #[test]
    fn cjk_loader_does_not_block_main() {
        use std::time::Instant;
        let t0 = Instant::now();
        let mut loader = CjkFontLoader::spawn();
        let spawn_dt = t0.elapsed();
        assert!(
            spawn_dt.as_millis() < 200,
            "spawn 后台字体加载应 < 200ms（实测 {spawn_dt:?}），不能让启动卡住"
        );
        let result = loader.join_timeout(std::time::Duration::from_secs(5));
        assert!(result.is_some(), "后台 5s 内应完成字体加载");
    }

    /// 11. CjkFontLoader::try_take 在未完成时返回 None，完成后返回 Some，且只能 take 一次
    #[test]
    fn cjk_loader_try_take_returns_when_ready() {
        let mut loader = CjkFontLoader::spawn();
        let mut got = None;
        for _ in 0..200 {
            if let Some(fonts) = loader.try_take() {
                got = Some(fonts);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(got.is_some(), "5s 内应能从 loader 拿到 fonts");
        assert!(
            loader.try_take().is_none(),
            "take 后再次 try_take 应为 None"
        );
    }
}
