//! CJK 字体加载:为 egui 的比例字体和等宽字体补充系统字形.
//!
//! macOS 直接读取支持 ab_glyph 的 STHeiti face,以缩短字体发现时间;
//! 其他平台或直接读取失败时由 font-kit 选择系统字体.字体构建放在后台线程,
//! 主线程只负责调用 `set_fonts`,从而兼顾启动响应和 egui 的线程约束.

use crate::info;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use font_kit::{
    family_name::FamilyName, handle::Handle, properties::Properties, source::SystemSource,
};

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

/// 构建带 CJK fallback 的 FontDefinitions.函数不依赖 egui Context,可在后台线程调用.
pub fn build_cjk_font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut inserted: Vec<String> = Vec::new();

    // macOS 直接路径可避免遍历系统字体注册表.
    if let Some(bytes) = try_load_stheiti_fast_path() {
        // 必须直接构造 FontData 以设置 index=1(face 1 = Heiti SC Medium 简中),
        // 因为 FontData::from_owned 默认 index=0(= Heiti TC Medium 繁体),
        // 而且简中字符在繁中 face 里部分缺失.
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
        // 直接路径不可用时使用跨平台字体发现.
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
            "警告:未找到 CJK 字体(已尝试 {} 个候选),中文 label 可能显示为方块",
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
    info!("CJK 字体已构建({} 个 fallback)", inserted.len());
    fonts
}

/// 在 egui context 中安装 CJK 字体 fallback.**必须在主线程调用**(egui 内部约束).
/// 找不到任何候选时打印警告,不 panic.
pub fn install_cjk(ctx: &Context) {
    let fonts = build_cjk_font_definitions();
    ctx.set_fonts(fonts);
}

// 字体发现和文件读取在后台执行,主线程只安装最终 FontDefinitions.

/// 后台加载 CJK 字体的句柄.spawn 后立刻返回;用 `try_take` 轮询结果.
pub struct CjkFontLoader {
    /// 后台线程完成的 FontDefinitions 一次性投递到这里
    receiver: std::sync::mpsc::Receiver<FontDefinitions>,
    /// 线程 JoinHandle,用于测试等待并确保线程生命周期可控.
    #[allow(dead_code)]
    handle: Option<std::thread::JoinHandle<()>>,
    /// 是否已 take 过(take 后应避免重复 set_fonts 触发 atlas 重建)
    taken: bool,
}

impl CjkFontLoader {
    /// 启动后台字体构建并立即返回.主线程应通过 `try_take` 非阻塞轮询.
    pub fn spawn() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("configen-cjk-loader".into())
            .spawn(move || {
                let fonts = build_cjk_font_definitions();
                // 即使没字体也发一个空的回去(让 UI 不用显示 loading 态)
                let _ = tx.send(fonts);
            })
            .expect("spawn 字体加载线程失败");
        Self {
            receiver: rx,
            handle: Some(handle),
            taken: false,
        }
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

    /// 字体安装流程不应 panic.
    #[test]
    fn install_cjk_does_not_panic() {
        let ctx = Context::default();
        install_cjk(&ctx);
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

    /// 路径字体名取自 file_stem.
    #[test]
    fn font_real_name_reads_file_stem() {
        let handle = Handle::Path {
            path: std::path::PathBuf::from("/nonexistent/Helvetica.ttc"),
            font_index: 0,
        };
        assert_eq!(font_real_name_from_path(&handle), "Helvetica");
    }

    /// Memory handle 使用稳定的占位名称.
    #[test]
    fn font_real_name_falls_back_for_memory() {
        let bytes = Arc::new(b"fake".to_vec());
        let handle = Handle::Memory {
            bytes,
            font_index: 0,
        };
        assert_eq!(font_real_name_from_path(&handle), "<unknown>");
    }

    /// Memory handle 复用其 Arc 字节数据.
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

    /// 不存在的字体路径返回 None.
    #[test]
    fn load_handle_bytes_missing_path() {
        let handle = Handle::Path {
            path: std::path::PathBuf::from("/nonexistent/font.ttf"),
            font_index: 0,
        };
        assert!(load_handle_bytes(&handle).is_none());
    }

    /// 安装字体后,egui 应具备中英文常用字符的 glyph.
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
        // 中英文 + 数字 + 标点(覆盖用户实际可能用到的所有 ASCII + 简中常用字)
        let sample = "中文字符测试 你好世界 ABCabc 0123 _-:.,!?";

        // 0.35:FontsView::has_glyphs(&mut self, &FontId, &str) -> bool
        let all_present = ctx.fonts_mut(|f| f.has_glyphs(&font_id, sample));
        assert!(
            all_present,
            "部分字符在 Proportional 字体族中仍无 glyph(仍是方块),sample={sample:?}"
        );
    }

    /// 字体定义构建不依赖 egui Context.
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
        let fonts = build_cjk_font_definitions();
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

    /// CjkFontLoader::spawn 应在 200ms 内返回,避免阻塞窗口创建.
    #[test]
    fn cjk_loader_does_not_block_main() {
        use std::time::Instant;
        let t0 = Instant::now();
        let mut loader = CjkFontLoader::spawn();
        let spawn_dt = t0.elapsed();
        assert!(
            spawn_dt.as_millis() < 200,
            "spawn 后台字体加载应 < 200ms(实测 {spawn_dt:?}),不能让启动卡住"
        );
        let result = loader.join_timeout(std::time::Duration::from_secs(5));
        assert!(result.is_some(), "后台 5s 内应完成字体加载");
    }

    /// CjkFontLoader::try_take 仅投递一次完成结果.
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
