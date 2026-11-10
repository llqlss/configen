//! 动画原则 token.
//!
//! 提供 [`MotionConfig`] struct 与 [`EasingKind`] enum,配合 `ConfigSchema.motion`
//! 字段,让 schema 作者一行开启整套 hover / focus 过渡动画时长.
//!
//! 设计哲学(参见 `docs/style-guide.md` §11):
//! - 仅在 `ConfigSchema` 顶层暴露,与 `spacing_scale` 同级.
//! - 缺省全部 None → 不改变既有观感(见下条,`transition_ms` 的"缺省"不是 0).
//! - 不引入新依赖 — egui 0.35 自带 `AnimationManager` 足够.
//!
//! 三个时长的消费侧各不相同,别把它们当成同一个旋钮:
//! - `hover_ms` —— configen 自己实现的字段级 hover 颜色 lerp(`src/ui.rs`).
//! - `focus_ms` —— 侧边栏选中行的高亮过渡(`src/app/sidebar.rs`),同样是 configen
//!   自己画的.egui 内置的 `selectable_label` 选中态是瞬切的,tab 条那处没有注入口子.
//! - `transition_ms` —— 映射到 egui 的 `Style::animation_time`,管**容器**:group
//!   折叠、侧边栏/面板收放、滚动条与浮层淡入.
//!
//!   **但它不止管容器.** 写这段文档时核实过:egui 的 `animate_bool_responsive`
//!   读的就是同一个 `animation_time`,而 configen 自己在这两处调了它 ——
//!   `show_when` 字段的显隐补间与 switch 开关圆点的滑动(都在 `src/ui.rs`).
//!   于是 `transition_ms` 同时是这两个**交互反馈**的时长,与 `hover_ms` /
//!   `focus_ms` 的分工在这里是重叠的.
//!
//!   这是刻意的取舍,不是漏改:那两处走的是 egui 的公开 API,缓动写死 cubic_out
//!   (`easing` 喂不进去,见 [`MotionConfig::easing`]),只有时长能注入;而要绕开它
//!   就得自己调 `animate_bool_with_time`,那会让「没写 `transition_ms` 时保持内置
//!   0.2 s」这条零回归约束失守 —— 自己调就必须挑一个默认时长,挑哪个都是可见回归.
//!
//!   所以写大了的代价得说清楚:作者设 `transition_ms = 600` 想把折叠放慢,`show_when`
//!   字段的淡入和开关的滑动会一起变成 600 ms.
//!
//! `transition_ms` 缺省是 `None` 而**不是** 0:egui 内置值是 0.2 s,抹成 0 会让
//! 所有老 schema 的折叠动画从「有」变「无」.详见
//! [`MotionConfig::transition_ms_seconds`].

use serde::{Deserialize, Serialize};

/// 工作区级动画配置.4 个字段全部 `Option` + `#[serde(default)]`,
/// 100% 向后兼容 — 老 schema 零感知.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MotionConfig {
    /// hover 状态过渡时长(毫秒).`None` / `Some(0)` → 瞬切(历史行为).
    /// `Some(N)` with `N > 0` → N 毫秒内用 easing 缓动函数插值.
    #[serde(default)]
    pub hover_ms: Option<u32>,
    /// 焦点环 / 选中态过渡时长(毫秒).语义同 `hover_ms`.
    /// 作用于**侧边栏选中行的高亮** —— configen 自己绘制的那一处,
    /// 所以能拿到 0→1 的中间态做插值(`src/app/sidebar.rs`).
    /// 缺省 0 ms(瞬切),这也正是该字段此前从未被消费时的观感,零回归.
    /// 走 [`Self::focus_ms_seconds`] 做 ms→s 桥接.
    #[serde(default)]
    pub focus_ms: Option<u32>,
    /// 容器展开 / 折叠 / 主题切换时长(毫秒).
    /// 映射到 egui `Style::animation_time`:group 折叠、侧边栏/面板收放、滚动条与
    /// 浮层淡入.`None` → 不动这个值(沿用 egui 内置 0.2 s);`Some(0)` → 瞬切.
    /// 走 [`Self::transition_ms_seconds`] 做 ms→s 桥接.
    #[serde(default)]
    pub transition_ms: Option<u32>,
    /// 缓动函数.大小写不敏感,非法字符串 → `Linear`.
    /// 取值:`linear` / `ease_in` / `ease_out` / `ease_in_out` / `cubic`.
    ///
    /// **作用范围是 configen 自己插值的那几处**:字段的 hover 底色/描边
    /// (`src/ui.rs`)、侧边栏选中行的高亮(`src/app/sidebar.rs`)、toast 的淡入淡出
    /// (`src/app/notifications.rs`).egui 的 `animate_bool_with_time` 内部是线性
    /// 插值,这几处都是拿到进度后自己套一遍 —— 只喂给其中一部分会让同一个 `easing`
    /// 在不同地方观感不同,那是 bug 不是特性.
    ///
    /// 不覆盖 [`Self::transition_ms`] 管的那些:group 折叠 / 面板收放 / 浮层淡入是
    /// egui 自己画的,`show_when` 显隐与 switch 滑动虽然由 configen 调用,但走的是
    /// egui 的 `animate_bool_responsive` —— 五处缓动都写死在 egui 内部
    /// (前者各按各的,后者统一 cubic_out),外部喂不进去.
    #[serde(default)]
    pub easing: Option<String>,
}

/// 缓动函数枚举.所有变体都是 `Copy`,渲染热路径零分配.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EasingKind {
    /// 匀速.t=0.5 → 0.5.
    #[default]
    Linear,
    /// 慢开始,快结束.t=0.5 → 0.25.
    EaseIn,
    /// 快开始,慢结束.t=0.5 → 0.75.hover / focus 推荐.
    EaseOut,
    /// 两端慢,中间快.t=0.5 → 0.5.容器展开推荐.
    EaseInOut,
    /// smoothstep 近似 cubic-bezier(0.4, 0, 0.2, 1).Material Design 风格.
    /// t=0.5 → 0.5.
    Cubic,
}

impl EasingKind {
    /// 把线性进度 `t ∈ [0, 1]` 应用缓动后输出.公式见每支 match.
    /// 不传外部依赖,5 行实现覆盖全部 5 种缓动.
    pub fn apply(self, t: f32) -> f32 {
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t,
            Self::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                }
            }
            // smoothstep: 3t² − 2t³,与 cubic-bezier(0.4, 0, 0.2, 1) 视觉接近.
            Self::Cubic => t * t * (3.0 - 2.0 * t),
        }
    }

    /// 把 `easing` 字符串解析为 [`EasingKind`],大小写不敏感 + trim.
    /// 非法字符串静默 → `Linear`.
    pub fn from_str_kind(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("ease_in") => Self::EaseIn,
            Some("ease_out") => Self::EaseOut,
            Some("ease_in_out") => Self::EaseInOut,
            Some("cubic") => Self::Cubic,
            _ => Self::Linear,
        }
    }
}

impl MotionConfig {
    /// `hover_ms` 的归一化值:`None` 或 `Some(0)` 都视为 0(瞬切).
    pub fn hover_ms_value(&self) -> u32 {
        self.hover_ms.unwrap_or(0)
    }

    /// `hover_ms` 转秒(供 egui `animate_bool_with_time` 消费).
    /// egui 0.35 `Style::animation_time` 注释明确单位是"seconds";若直接把
    /// 毫秒值传过去(例如 150),egui 会当作 150 秒——动画永远完不成而看似瞬切.
    /// 渲染层调用本 getter 即可拿到正确的秒值.`None` / `Some(0)` → 0.0,
    /// `Some(N)` → `N / 1000`.
    pub fn hover_ms_seconds(&self) -> f32 {
        self.hover_ms_value() as f32 / 1000.0
    }

    /// `focus_ms` 的归一化值.
    pub fn focus_ms_value(&self) -> u32 {
        self.focus_ms.unwrap_or(0)
    }

    /// `focus_ms` 转秒(供 egui `animate_bool_with_time` 消费).
    ///
    /// 与 [`Self::transition_ms_seconds`] 不同,这里**不需要** `Option`:
    /// `focus_ms` 此前从未被任何渲染代码消费过,所以「缺省瞬切」不是回归,而正是
    /// 既有观感 —— 直接返回 0.0 即可.单位桥接同 [`Self::hover_ms_seconds`].
    pub fn focus_ms_seconds(&self) -> f32 {
        self.focus_ms_value() as f32 / 1000.0
    }

    /// `transition_ms` 转秒,供 egui `Style::animation_time` 消费.
    ///
    /// 返回 `Option` 而不是 `f32`,是因为「没写」与「写了 0」语义不同:
    /// - `None` → 调用方**不要动** `animation_time`,沿用 egui 内置的 0.2 s.
    ///   折叠动画 / 滚动条淡入 / 浮层淡入都挂在这个值上,抹成 0 会让整个界面
    ///   从「有过渡」变成「瞬切」—— 那是所有老 schema 的可见回归.
    /// - `Some(0)` → 显式要求瞬切,调用方设 0.0.
    /// - `Some(N)` → `N / 1000` 秒(单位桥接同 [`Self::hover_ms_seconds`]).
    pub fn transition_ms_seconds(&self) -> Option<f32> {
        self.transition_ms.map(|ms| ms as f32 / 1000.0)
    }

    /// 解析后的 [`EasingKind`].`easing` 字段为 `None` / 非法值时回退 [`EasingKind::Linear`].
    pub fn easing_kind(&self) -> EasingKind {
        EasingKind::from_str_kind(self.easing.as_deref())
    }

    /// `motion` 字段是否启用了任何 hover 动画.
    /// 即 `hover_ms > 0`(`focus_ms` v0.2.0 不消费,只看 hover).
    pub fn has_hover_animation(&self) -> bool {
        self.hover_ms_value() > 0
    }

    // ---- 链式 builder ----

    pub fn with_hover_ms(mut self, ms: u32) -> Self {
        self.hover_ms = Some(ms);
        self
    }

    pub fn with_focus_ms(mut self, ms: u32) -> Self {
        self.focus_ms = Some(ms);
        self
    }

    pub fn with_transition_ms(mut self, ms: u32) -> Self {
        self.transition_ms = Some(ms);
        self
    }

    pub fn with_easing(mut self, easing: impl Into<String>) -> Self {
        self.easing = Some(easing.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_apply_linear_is_identity() {
        assert_eq!(EasingKind::Linear.apply(0.0), 0.0);
        assert_eq!(EasingKind::Linear.apply(0.5), 0.5);
        assert_eq!(EasingKind::Linear.apply(1.0), 1.0);
    }

    #[test]
    fn easing_apply_ease_in_slows_start() {
        assert!(EasingKind::EaseIn.apply(0.5) < 0.5);
        assert_eq!(EasingKind::EaseIn.apply(0.0), 0.0);
        assert_eq!(EasingKind::EaseIn.apply(1.0), 1.0);
    }

    #[test]
    fn easing_apply_ease_out_speeds_start() {
        assert!(EasingKind::EaseOut.apply(0.5) > 0.5);
        assert_eq!(EasingKind::EaseOut.apply(0.0), 0.0);
        assert_eq!(EasingKind::EaseOut.apply(1.0), 1.0);
    }

    #[test]
    fn easing_apply_ease_in_out_passes_through_half() {
        assert!((EasingKind::EaseInOut.apply(0.5) - 0.5).abs() < 0.01);
        assert_eq!(EasingKind::EaseInOut.apply(0.0), 0.0);
        assert_eq!(EasingKind::EaseInOut.apply(1.0), 1.0);
    }

    #[test]
    fn easing_apply_cubic_is_smoothstep() {
        assert!((EasingKind::Cubic.apply(0.5) - 0.5).abs() < 0.01);
        assert_eq!(EasingKind::Cubic.apply(0.0), 0.0);
        assert_eq!(EasingKind::Cubic.apply(1.0), 1.0);
    }

    #[test]
    fn easing_from_str_recognizes_all_values() {
        assert_eq!(
            EasingKind::from_str_kind(Some("linear")),
            EasingKind::Linear
        );
        assert_eq!(
            EasingKind::from_str_kind(Some("ease_in")),
            EasingKind::EaseIn
        );
        assert_eq!(
            EasingKind::from_str_kind(Some("ease_out")),
            EasingKind::EaseOut
        );
        assert_eq!(
            EasingKind::from_str_kind(Some("ease_in_out")),
            EasingKind::EaseInOut
        );
        assert_eq!(EasingKind::from_str_kind(Some("cubic")), EasingKind::Cubic);
    }

    #[test]
    fn easing_from_str_is_case_insensitive_and_trims() {
        assert_eq!(
            EasingKind::from_str_kind(Some("EASE_OUT")),
            EasingKind::EaseOut
        );
        assert_eq!(
            EasingKind::from_str_kind(Some("  Cubic  ")),
            EasingKind::Cubic
        );
    }

    #[test]
    fn easing_from_str_falls_back_to_linear_on_invalid() {
        assert_eq!(
            EasingKind::from_str_kind(Some("bouncy")),
            EasingKind::Linear
        );
        assert_eq!(EasingKind::from_str_kind(Some("")), EasingKind::Linear);
        assert_eq!(EasingKind::from_str_kind(None), EasingKind::Linear);
    }

    #[test]
    fn motion_default_is_all_none() {
        let m = MotionConfig::default();
        assert_eq!(m.hover_ms, None);
        assert_eq!(m.focus_ms, None);
        assert_eq!(m.transition_ms, None);
        assert_eq!(m.easing, None);
        assert_eq!(m.hover_ms_value(), 0);
        assert_eq!(m.focus_ms_value(), 0);
        assert!(!m.has_hover_animation());
        assert_eq!(m.easing_kind(), EasingKind::Linear);
    }

    #[test]
    fn motion_builder_chains_correctly() {
        let m = MotionConfig::default()
            .with_hover_ms(150)
            .with_focus_ms(80)
            .with_transition_ms(200)
            .with_easing("ease_out");
        assert_eq!(m.hover_ms, Some(150));
        assert_eq!(m.focus_ms, Some(80));
        assert_eq!(m.transition_ms, Some(200));
        assert_eq!(m.easing.as_deref(), Some("ease_out"));
        assert!(m.has_hover_animation());
        assert_eq!(m.easing_kind(), EasingKind::EaseOut);
    }

    #[test]
    fn has_hover_animation_only_when_ms_positive() {
        assert!(!MotionConfig::default().has_hover_animation());
        assert!(
            !MotionConfig {
                hover_ms: Some(0),
                ..MotionConfig::default()
            }
            .has_hover_animation()
        );
        assert!(
            MotionConfig {
                hover_ms: Some(1),
                ..MotionConfig::default()
            }
            .has_hover_animation()
        );
    }

    #[test]
    fn hover_ms_seconds_converts_ms_to_seconds_for_egui() {
        // 关键桥接测试:egui 0.35 `Style::animation_time` 单位是"seconds",
        // configen 配置 hover_ms 单位是毫秒.若忘记 /1000,150 ms 的过渡
        // 在 egui 看来就是 150 秒,看起来像瞬切.本测试钉死这条单位转换.
        assert_eq!(MotionConfig::default().hover_ms_seconds(), 0.0);
        assert_eq!(
            MotionConfig {
                hover_ms: None,
                ..MotionConfig::default()
            }
            .hover_ms_seconds(),
            0.0
        );
        assert_eq!(
            MotionConfig {
                hover_ms: Some(0),
                ..MotionConfig::default()
            }
            .hover_ms_seconds(),
            0.0
        );
        assert_eq!(
            MotionConfig {
                hover_ms: Some(150),
                ..MotionConfig::default()
            }
            .hover_ms_seconds(),
            0.15
        );
        assert_eq!(
            MotionConfig {
                hover_ms: Some(1000),
                ..MotionConfig::default()
            }
            .hover_ms_seconds(),
            1.0
        );
    }

    /// `focus_ms` 的 ms→s 桥接.**缺省是 0.0(瞬切),不是 `Option`** —— 这个字段
    /// 此前从未被任何渲染代码消费过,所以「缺省瞬切」就是既有观感,不存在需要保留的
    /// egui 内置值(那是 `transition_ms` 独有的情况).
    #[test]
    fn focus_ms_seconds_defaults_to_instant() {
        assert_eq!(MotionConfig::default().focus_ms_seconds(), 0.0);
        assert_eq!(
            MotionConfig {
                focus_ms: None,
                ..MotionConfig::default()
            }
            .focus_ms_seconds(),
            0.0
        );
        assert_eq!(
            MotionConfig {
                focus_ms: Some(0),
                ..MotionConfig::default()
            }
            .focus_ms_seconds(),
            0.0
        );
        assert_eq!(
            MotionConfig {
                focus_ms: Some(80),
                ..MotionConfig::default()
            }
            .focus_ms_seconds(),
            0.08
        );
    }

    /// `transition_ms` 的 ms→s 桥接,以及**「没写」与「写了 0」必须区分开**.
    ///
    /// 前者要原样保留 egui 内置的 `Style::animation_time`(0.2 s),后者才设 0.
    /// 合二为一(比如都返回 0.0)会让所有老 schema 的折叠动画从「有」变「无」——
    /// 这条就是那个回归的守卫.
    #[test]
    fn transition_ms_seconds_distinguishes_absent_from_zero() {
        assert_eq!(MotionConfig::default().transition_ms_seconds(), None);
        assert_eq!(
            MotionConfig {
                transition_ms: None,
                ..MotionConfig::default()
            }
            .transition_ms_seconds(),
            None
        );
        assert_eq!(
            MotionConfig {
                transition_ms: Some(0),
                ..MotionConfig::default()
            }
            .transition_ms_seconds(),
            Some(0.0)
        );
        assert_eq!(
            MotionConfig {
                transition_ms: Some(250),
                ..MotionConfig::default()
            }
            .transition_ms_seconds(),
            Some(0.25)
        );
        assert_eq!(
            MotionConfig {
                transition_ms: Some(1000),
                ..MotionConfig::default()
            }
            .transition_ms_seconds(),
            Some(1.0)
        );
    }
}
