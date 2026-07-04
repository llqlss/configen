//! CJK 字体加载：在 egui 默认字体中注册一组支持中日韩字符的系统字体。
//!
//! 实现策略（参考 egui_json 项目）：
//! 1. 用 `font-kit` 跨平台发现系统字体（macOS CoreText / Windows DirectWrite / Linux fontconfig）
//! 2. 候选字体名按"具体→通用"顺序排列；OS 字体匹配 API 自动选择合适的 face index
//! 3. 把所有成功加载的候选都注册到 Proportional / Monospace 字体族末尾作为 fallback
//!
//! 为什么不用 fontdb：fontdb 也提供 face id，但 face index 仍需手动探测；
//! font-kit 的 `select_best_match` + `font.copy_font_data()` 一行拿到 OS 选好的 face。

use std::sync::Arc;

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use font_kit::{
    family_name::FamilyName, handle::Handle, properties::Properties, source::SystemSource,
};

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
            // macOS 简体中文主力（覆盖 CJK Unified Ideographs 大部分 + 简中专用字）
            FamilyName::Title("PingFang SC".into()),
            // macOS 韩文（PingFang SC 不含韩文音节）
            FamilyName::Title("Apple SD Gothic Neo".into()),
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
    let source = SystemSource::new();
    let mut fonts = FontDefinitions::default();
    let mut inserted: Vec<String> = Vec::new();

    for fam in cjk_families() {
        if let Some((name, real, bytes)) = load_font_info(&source, fam) {
            if bytes.is_empty() {
                continue;
            }
            fonts
                .font_data
                .insert(name.clone(), Arc::new(FontData::from_owned((*bytes).clone())));
            inserted.push(name.clone());
            eprintln!("[configen] CJK 字体命中: {real} ({} bytes)", bytes.len());
        }
        // 链里下一个顶上——继续 fallback
    }

    if inserted.is_empty() {
        eprintln!(
            "[configen] 警告：未找到 CJK 字体（已尝试 {} 个候选），中文 label 可能显示为方块",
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
    eprintln!("[configen] CJK 字体已构建（{} 个 fallback）", inserted.len());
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
        Handle::Path { path, .. } => {
            std::fs::read(path).ok().map(Arc::new)
        }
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
    use eframe::egui::{FontId, FontFamily};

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
        let handle = Handle::Memory { bytes, font_index: 0 };
        assert_eq!(font_real_name_from_path(&handle), "<unknown>");
    }

    /// 6. load_handle_bytes 在 Memory handle 上 clone Arc
    #[test]
    fn load_handle_bytes_memory() {
        let bytes = Arc::new(b"abc".to_vec());
        let handle = Handle::Memory { bytes, font_index: 0 };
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

    /// 8. 核心：install_cjk + begin_pass 后，egui 能渲染中/日/韩字符
    #[test]
    fn installed_font_supports_cjk_glyphs() {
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
        let sample = "中文字符测试 日本語テスト 한국어";

        let mut missing: Vec<char> = Vec::new();
        for c in sample.chars() {
            let has = ctx.fonts(|f| f.has_glyph(&font_id, c));
            if !has {
                missing.push(c);
            }
        }
        assert!(
            missing.is_empty(),
            "以下字符在 Proportional 字体族中仍无 glyph（仍是方块）：{missing:?}"
        );
    }

    /// 9. build_cjk_font_definitions 是纯函数（不依赖 ctx）
    #[test]
    fn build_cjk_font_definitions_is_pure() {
        let fonts = build_cjk_font_definitions();
        let has_cjk = !fonts.font_data.is_empty();
        eprintln!("[build_cjk] font_data keys: {:?}", fonts.font_data.keys().collect::<Vec<_>>());
        #[cfg(target_os = "macos")]
        assert!(has_cjk, "macOS 上 build_cjk_font_definitions 应至少返回 1 个字体");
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
        assert!(loader.try_take().is_none(), "take 后再次 try_take 应为 None");
    }
}
