//! 对比度:WCAG 相对亮度 + 由主题推出的次级文字色.
//!
//! 这一个模块存在的理由,是**同一个下限被两处依赖,而两处此前各说各话**:
//!
//! - `--validate` 拿 [`MIN_TEXT_CONTRAST`] 卡作者**手写**的颜色;
//! - 界面自己画次级文字(description / hint / 状态栏那几行)时,用的是 egui 的
//!   `weak_text_color()`,**从来没跟那个下限对过**.
//!
//! 实测(从真机截图里量的像素值,不是算出来的):
//!
//! | 主题 | 面板底色 | description 实际颜色 | 对比度 |
//! |------|---------|--------------------|--------|
//! | 浅色 | `#F8F8F8` | `#939393` | 2.89:1 |
//! | 深色 | `#1B1B1B` | `#5F5F5F` | 2.70:1 |
//!
//! 两个主题都**低于本仓库给作者定的 3:1**。于是出现一种自相矛盾的局面:
//! 作者显式写 `description_color = "#939393"` 会被 `--validate` 拦下来,
//! 而**不写**的时候,拿到的是一模一样的颜色。
//!
//! [`secondary_text_color`] 把这个下限补到界面这一侧:在 `text_color` 与
//! `panel_fill` 之间找那个刚好够 [`SECONDARY_TEXT_CONTRAST`] 的点。

/// 文字色的**门口槛**。低于它的文字色视为读不了。
///
/// 取 3.0 而不是正文标准的 4.5:configen 是工具界面,label 字号小、配色留白也大,
/// 按 4.5 卡会把正常配色一并报出来 —— 一条总会误报的检查等于没有检查。
pub const MIN_TEXT_CONTRAST: f32 = 3.0;

/// 次级文字(description / hint / 状态栏)的目标对比度。
///
/// 比 [`MIN_TEXT_CONTRAST`] 高一档:那个数是"别把字写成看不见"的底线,而这里是
/// "真的读得下去"。同时**低于** egui 深色主题正文色自己那档(5.1:1)——
/// 次级文字放大到跟 label 一样抢眼,等于把主次关系抹平了。
pub const SECONDARY_TEXT_CONTRAST: f32 = 4.0;

/// WCAG 相对亮度。
pub fn relative_luminance(c: egui::Color32) -> f32 {
    fn channel(v: u8) -> f32 {
        let v = v as f32 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

/// WCAG 对比度,1.0(同色)~ 21.0(纯黑对纯白)。
pub fn contrast_ratio(a: egui::Color32, b: egui::Color32) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// 把 `a` 往 `b` 混 `t`(0 = 全 `a`,1 = 全 `b`),返回**不透明**色。
fn mix(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let f = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t).round() as u8;
    egui::Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// 算出一套主题下"够读、又不抢眼"的次级文字色。
///
/// 从 `text_color` 出发,一点点往 `panel_fill` 方向退,退到**刚好还够**
/// [`SECONDARY_TEXT_CONTRAST`] 就停。不写死混合比例是有原因的:浅色的正文色本来
/// 只比目标高一点点(7.6 → 4.0),退得少;深色退得多(5.1 → 4.0)。一个固定的
/// 比例做不到两边都对 —— egui 自己那个 `gamma_multiply(0.6)` 就是栽在这里,
/// 它在深色面板上退过头了。
///
/// `text_color` 本身就够不到目标时(自定义主题可能出现)原样返回:那是这套主题的
/// 上限,再"退"只会更糟。
pub fn secondary_text_color(visuals: &egui::Visuals) -> egui::Color32 {
    let fg = visuals.text_color();
    let bg = visuals.panel_fill;
    let mut best = fg;
    // 256 次定值循环,切主题时跑一次;比二分好读,也不值得为它写二分。
    for step in 1..=255u8 {
        let c = mix(fg, bg, f32::from(step) / 255.0);
        if contrast_ratio(c, bg) < SECONDARY_TEXT_CONTRAST {
            break;
        }
        best = c;
    }
    best
}

/// 把 `visuals` 调成 configen 要的样子:**覆盖掉 egui 默认的 weak 文字色**。
///
/// 覆盖字段(`Visuals::weak_text_color`)而不是逐个改 `.weak()` 调用点:后者散在
/// 几十处,漏一处就漏一处,而且新写的 `.weak()` 又会把问题带回来。
pub fn apply_secondary_text_color(visuals: &mut egui::Visuals) {
    visuals.weak_text_color = Some(secondary_text_color(visuals));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两个**内置**主题下,次级文字都要过线 —— 这是本轮修的东西本身。
    #[test]
    fn builtin_themes_get_secondary_text_that_clears_the_bar() {
        for (name, mut v) in [
            ("浅色", egui::Visuals::light()),
            ("深色", egui::Visuals::dark()),
        ] {
            let before = v.weak_text_color();
            apply_secondary_text_color(&mut v);
            let after = v.weak_text_color();
            assert_ne!(before, after, "{name}:weak 文字色没被换掉");

            let ratio = contrast_ratio(after, v.panel_fill);
            assert!(
                ratio >= SECONDARY_TEXT_CONTRAST - 0.01,
                "{name}:次级文字色 {after:?} 对面板 {:?} 只有 {ratio:.2}:1,没到 {SECONDARY_TEXT_CONTRAST}",
                v.panel_fill
            );
        }
    }

    /// 但也不能退成正文色 —— 那样 description 就和字段标签一样抢眼,主次关系没了。
    #[test]
    fn secondary_text_stays_weaker_than_the_body_text() {
        for (name, v) in [
            ("浅色", egui::Visuals::light()),
            ("深色", egui::Visuals::dark()),
        ] {
            let secondary = secondary_text_color(&v);
            assert!(
                contrast_ratio(secondary, v.panel_fill)
                    < contrast_ratio(v.text_color(), v.panel_fill),
                "{name}:次级文字 {secondary:?} 不比正文 {:?} 弱 —— description 会跟 label 抢眼",
                v.text_color()
            );
        }
    }

    /// 正文色本身就够不到目标时,别把它"退"得更糟 —— 那是这套主题的上限。
    #[test]
    fn a_theme_whose_body_text_is_already_dim_is_left_alone() {
        let mut v = egui::Visuals::light();
        // 浅色面板上写一个几乎看不见的正文色.
        v.override_text_color = Some(egui::Color32::from_rgb(220, 220, 220));
        assert_eq!(
            secondary_text_color(&v),
            egui::Color32::from_rgb(220, 220, 220)
        );
    }

    /// 对比度公式本身:`relative_luminance` 与 `mix` 的边界。
    #[test]
    fn contrast_math_matches_the_wcag_endpoints() {
        let black = egui::Color32::BLACK;
        let white = egui::Color32::WHITE;
        assert!((contrast_ratio(black, white) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(white, white) - 1.0).abs() < 0.01);
        // 对称.
        assert!((contrast_ratio(black, white) - contrast_ratio(white, black)).abs() < 1e-6);
        // 混色的两个端点.
        assert_eq!(mix(black, white, 0.0), black);
        assert_eq!(mix(black, white, 1.0), white);
    }
}
