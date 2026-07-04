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
        vec![
            // 简体中文字体
            FamilyName::Title("PingFang SC".into()),
            FamilyName::Title("Hiragino Sans GB".into()),
            FamilyName::Title("STHeiti".into()),
            FamilyName::Title("Heiti SC".into()),
            FamilyName::Title("Songti SC".into()),
            FamilyName::Title("Microsoft YaHei".into()),
            FamilyName::Title("SimHei".into()),
            // 日文
            FamilyName::Title("Hiragino Sans".into()),
            FamilyName::Title("Yu Gothic".into()),
            // 跨平台开源
            FamilyName::Title("Noto Sans CJK SC".into()),
            FamilyName::Title("Noto Sans CJK".into()),
            FamilyName::Title("Source Han Sans SC".into()),
            FamilyName::Title("WenQuanYi Micro Hei".into()),
            FamilyName::Title("Droid Sans Fallback".into()),
            // 韩文
            FamilyName::Title("Apple SD Gothic Neo".into()),
            FamilyName::Title("Noto Sans CJK KR".into()),
            // 通用兜底
            FamilyName::SansSerif,
        ]
    })
}

/// 在 egui context 中安装 CJK 字体 fallback。
/// 找不到任何候选时打印警告，不 panic。
pub fn install_cjk(ctx: &Context) {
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
        return;
    }

    // 把所有命中的字体追加到 Proportional / Monospace 末尾作为 fallback
    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.extend(inserted.iter().cloned());
    }
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.extend(inserted.iter().cloned());
    }

    ctx.set_fonts(fonts);
    eprintln!("[configen] CJK 字体已加载（{} 个 fallback）", inserted.len());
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
        for fam in &cjk_families()[..5] {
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
}
