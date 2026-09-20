//! 对比度:WCAG 相对亮度 + 由主题推出的次级文字色 / 控件填充色.
//!
//! 这一个模块存在的理由,是**同一个下限被两处依赖,而两处此前各说各话**:
//!
//! - `--validate` 拿 [`MIN_TEXT_CONTRAST`] 卡作者**手写**的颜色;
//! - 界面自己画的次级文字(description / hint / 状态栏那几行)用 egui 的
//!   `weak_text_color()`,**从来没跟那个下限对过**;
//! - 界面自己画的控件填充(checkbox 方框 / 单选圈 / 滑块轨道)同理 ——
//!   那是 egui 的 `widgets.inactive.bg_fill`,也没对过.
//!
//! 实测(从真机截图里量的像素值,不是算出来的):
//!
//! | 元素 | 主题 | 面板底色 | 实际颜色 | 对比度 |
//! |------|------|---------|---------|--------|
//! | 次级文字 | 浅色 | `#F8F8F8` | `#939393` | 2.89:1 |
//! | 次级文字 | 深色 | `#1B1B1B` | `#5F5F5F` | 2.70:1 |
//! | 控件填充 | 浅色 | `#F8F8F8` | `#E6E6E6` | **1.18:1** |
//! | 控件填充 | 深色 | `#1B1B1B` | `#3C3C3C` | **1.56:1** |
//!
//! 四行都**低于本仓库给作者定的 3:1**。于是出现一种自相矛盾的局面:作者显式写
//! `description_color = "#939393"` 会被 `--validate` 拦下来,而**不写**的时候,
//! 拿到的是同一个颜色 —— 连"界面自己画的那个灰方块"都不如作者手写的合法值.
//!
//! [`apply_readable_visuals`] 是这个模块的出口:一次把这两类都按目标反推到位.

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

/// 未交互控件填充色(checkbox 的方框 / 单选圈 / 滑块轨道)对面板底色的下限.
///
/// **不另起一个常量**:它和 [`MIN_TEXT_CONTRAST`] 是同一个数,说的也是同一件事
/// ——「看得出这里有东西」.分开定义迟早会漂移成 3.0 和 2.5,然后没人记得为什么.
pub fn visible_inactive_fill(visuals: &egui::Visuals) -> egui::Color32 {
    fill_at_contrast(visuals, MIN_TEXT_CONTRAST)
}

/// 三档交互状态的目标对比度:`[inactive, hovered, active]`。
///
/// 这是一条**单调**的梯度 —— 状态越"活动",离面板底色越远,看上去越明显。
/// egui 内置主题自己那条不是:深色下 `active`(gray 55) 比 `inactive`(gray 60)
/// **更暗**,`open` 干脆回到面板色(gray 27)。在暗色面板上"按下去更深"会掉到
/// 1.4:1 —— 那已经不是"沉下去",而是消失了。
///
/// 每档比上一档多要 0.6:够看出差别,又不至于让三个状态各是一种颜色。
const WIDGET_FILL_CONTRAST: [f32; 3] = [
    MIN_TEXT_CONTRAST,       // inactive:底线
    MIN_TEXT_CONTRAST + 0.6, // hovered:悬停要看得出来"碰上了"
    MIN_TEXT_CONTRAST + 1.2, // active:按下要看得出来"按到了"
];

/// 从 `panel_fill` 朝 `text_color` 混,停在**刚好够** `target` 对比度的那一步。
///
/// 方向天然正确:浅色主题的正文色是深的,深色的是浅的,两边都是"离面板越来越远",
/// 不需要为两套主题各写一套。256 次定值循环,切主题时跑一次,不值得为它写二分。
fn fill_at_contrast(visuals: &egui::Visuals, target: f32) -> egui::Color32 {
    let to = visuals.text_color();
    let from = visuals.panel_fill;
    for step in 1..=255u8 {
        let c = mix(from, to, f32::from(step) / 255.0);
        if contrast_ratio(c, from) >= target {
            return c;
        }
    }
    // 够不到(自定义主题可能出现):`text_color` 已经是这套主题的上限。
    to
}

/// 把一套 `Visuals` 调到 configen 要的样子.
///
/// **这里是「修正 egui 默认视觉」的唯一入口.** 逐个在调用点补是补不干净的:
/// 同一个默认值会被好几处读到(而且 `apply_theme` 里那句 `all_styles_mut` 会把
/// 每个主题槽各来一遍),漏一处就是漏一处.
///
/// 目前修两类,都是"egui 挑的默认值对不上本仓库给作者定的那条 3:1":
///
/// 1. **次级文字**(`weak_text_color`)—— 实测浅色 2.89:1 / 深色 2.70:1;
/// 2. **控件填充**(`widgets.*.bg_fill`)—— checkbox 方框、单选圈、滑块轨道,
///    实测浅色 **1.18:1** / 深色 **1.56:1**,而它上面的 `bg_stroke` 是
///    `Stroke::default()`(**没有描边**),于是未勾选的 checkbox 就是一坨和背景
///    差不多的灰 —— 用户看不出那里有个能点的方框(真机截图确认过).
///
/// 第 2 类要修的是**三档**(见 `WIDGET_FILL_CONTRAST`),不能只修 `inactive`:
/// 只把静止态抬到 3:1,而悬停态还是 egui 那个比它暗的值,鼠标一碰上方块反而
/// **变暗** —— 那就是修出来的新毛病。
pub fn apply_readable_visuals(visuals: &mut egui::Visuals) {
    apply_secondary_text_color(visuals);
    // 只动 `bg_fill`,**不碰 `weak_bg_fill`**:后者是 Button / ComboBox /
    // CollapsingHeader 的底色,那些控件靠文字和布局定位自己,不在这一条的范围里.
    // 用 `bg_fill` 的正好是"自己就是一块可点区域"的那几个:checkbox / radio /
    // slider 轨道.两个字段在内置主题里默认同值,顺手一起改了很容易,所以专门
    // 留了一条断言钉住它.
    let [inactive, hovered, active] = WIDGET_FILL_CONTRAST;
    visuals.widgets.inactive.bg_fill = fill_at_contrast(visuals, inactive);
    visuals.widgets.hovered.bg_fill = fill_at_contrast(visuals, hovered);
    visuals.widgets.active.bg_fill = fill_at_contrast(visuals, active);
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

    /// 两个**内置**主题下,未交互控件的填充都要过线 —— 这是"checkbox 那个方框
    /// 看得见"的全部依据。
    ///
    /// 修之前实测:浅色 `#E6E6E6` 对 `#F8F8F8` 是 **1.18:1**,深色 `#3C3C3C` 对
    /// `#1B1B1B` 是 **1.56:1**,而它上面的 `bg_stroke` 是 `Stroke::default()`
    /// (没有描边)—— 未勾选的 checkbox 于是就是一坨和背景差不多的灰。
    #[test]
    fn builtin_themes_get_an_inactive_fill_that_clears_the_bar() {
        for (name, mut v) in [
            ("浅色", egui::Visuals::light()),
            ("深色", egui::Visuals::dark()),
        ] {
            let before = v.widgets.inactive.bg_fill;
            apply_readable_visuals(&mut v);
            let after = v.widgets.inactive.bg_fill;
            assert_ne!(before, after, "{name}:未交互填充色没被换掉");

            let ratio = contrast_ratio(after, v.panel_fill);
            assert!(
                ratio >= MIN_TEXT_CONTRAST - 0.01,
                "{name}:控件填充 {after:?} 对面板 {:?} 只有 {ratio:.2}:1,没到 {MIN_TEXT_CONTRAST}",
                v.panel_fill
            );
        }
    }

    /// 三档填充必须是**单调**的:状态越活动,离面板底色越远。
    ///
    /// 这条是"修一处漏两处"的正面表述 —— 只把 `inactive` 抬到 3:1、不管另外两档时,
    /// 深色下 `hovered`(gray 70) 反而比抬完的 `inactive`(gray 102) 更暗:鼠标一碰
    /// 上方块就变暗。三档一起改才拦得住这类问题。
    #[test]
    fn widget_fill_states_are_monotonic() {
        for (name, mut v) in [
            ("浅色", egui::Visuals::light()),
            ("深色", egui::Visuals::dark()),
        ] {
            apply_readable_visuals(&mut v);
            let r = |c: egui::Color32| contrast_ratio(c, v.panel_fill);
            let (i, h, a) = (
                r(v.widgets.inactive.bg_fill),
                r(v.widgets.hovered.bg_fill),
                r(v.widgets.active.bg_fill),
            );
            assert!(
                i >= MIN_TEXT_CONTRAST - 0.01,
                "{name}:静止态只有 {i:.2}:1,没到底线"
            );
            assert!(
                h > i,
                "{name}:悬停 {h:.2}:1 不比静止 {i:.2}:1 明显 —— 鼠标碰上去是变暗的"
            );
            assert!(a > h, "{name}:按下 {a:.2}:1 不比悬停 {h:.2}:1 明显");
        }
    }

    /// 但也不能一路混到正文色 —— 那样 checkbox 方框会跟字段名一样抢眼。
    #[test]
    fn inactive_fill_stays_weaker_than_the_body_text() {
        for (name, mut v) in [
            ("浅色", egui::Visuals::light()),
            ("深色", egui::Visuals::dark()),
        ] {
            apply_readable_visuals(&mut v);
            // 拿三档里最抢眼的 `active` 去比 —— 它都弱于正文,另两档自然更弱。
            let fill = v.widgets.active.bg_fill;
            assert!(
                contrast_ratio(fill, v.panel_fill) < contrast_ratio(v.text_color(), v.panel_fill),
                "{name}:控件填充 {fill:?} 不比正文 {:?} 弱 —— 方框会跟文字抢眼",
                v.text_color()
            );
        }
    }

    /// **只动 `inactive.bg_fill`,不碰 `weak_bg_fill`**。
    ///
    /// 后者是 Button / ComboBox / CollapsingHeader 的底色 —— 那些控件靠文字和布局
    /// 定位自己,本就不该被这条规矩管。两个字段在内置主题里默认同值,顺手一起改了
    /// 是很容易犯的错,而且按钮变深了单看也不难解释,只有这条断言拦得住。
    #[test]
    fn the_fix_leaves_weak_bg_fill_alone() {
        for (name, mut v) in [
            ("浅色", egui::Visuals::light()),
            ("深色", egui::Visuals::dark()),
        ] {
            let before = v.widgets.inactive.weak_bg_fill;
            apply_readable_visuals(&mut v);
            assert_eq!(
                v.widgets.inactive.weak_bg_fill, before,
                "{name}:Button / ComboBox / CollapsingHeader 的底色被顺手改了"
            );
        }
    }

    /// 正文色本身就够不到目标时,别往更远处混 —— 那是这套主题的上限,`text_color`
    /// 已经是最远的了。
    #[test]
    fn a_theme_whose_body_text_is_already_dim_gives_back_the_text_color() {
        let mut v = egui::Visuals::light();
        // 浅色面板上写一个几乎看不见的正文色。
        v.override_text_color = Some(egui::Color32::from_rgb(240, 240, 240));
        assert_eq!(
            visible_inactive_fill(&v),
            egui::Color32::from_rgb(240, 240, 240)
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
