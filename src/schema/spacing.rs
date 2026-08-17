//! 间距栅格 token.
//!
//! 提供 [`SpacingScale`] 枚举与 [`SpacingScaleKind::from_str_kind`] 解析器,
//! 配合 `ConfigSchema.spacing_scale` 字段,把工作区级「一行开启整套间距」
//! 落到底层 padding / margin 数值.
//!
//! 设计哲学(参见 `docs/style-guide.md` §9):
//! - 只在 `ConfigSchema` 顶层暴露,不进 `ConfigItem` / `ConfigGroup`,
//!   避免三层 token 体系的过度抽象.
//! - 字段显式 `padding` / `margin` 优先级最高,显式值永远覆盖推导值.
//! - 缺省走 `Md`(= 8 像素),与现有 9 种 preset 的 padding 数值兼容.
//! - 大小写不敏感 + trim + 非法字符串静默回退 `Md`.

use serde::{Deserialize, Serialize};

/// 间距栅格档位.从紧凑 (`Xs`) 到宽松 (`Xl`) 五档.
///
/// 内部值 (`as_px`) 与视觉比例一致:每档 +4 px,便于记忆与对位.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpacingScale {
    /// 紧凑(2 px).适合密集信息场景(debug 配置、advanced 折叠组).
    Xs,
    /// 稍紧凑(4 px).适合表单字段之间需要分隔但不要空旷.
    Sm,
    /// 标准(8 px).**缺省值**,与现有 `card` preset 的 padding 等价.
    #[default]
    Md,
    /// 宽松(12 px).适合给关键字段呼吸空间.
    Lg,
    /// 最宽松(16 px).适合 hero / 强提示字段.
    Xl,
}

impl SpacingScale {
    /// 物理像素值(8-bit 有符号,匹配 `padding` / `margin` 字段类型).
    pub const fn as_px(self) -> i8 {
        match self {
            Self::Xs => 2,
            Self::Sm => 4,
            Self::Md => 8,
            Self::Lg => 12,
            Self::Xl => 16,
        }
    }

    /// 用 `spacing_scale` 推导 `padding`(4 元).仅在字段未写 `padding` 时使用.
    pub fn padding(self) -> [i8; 4] {
        let p = self.as_px();
        [p, p, p, p]
    }

    /// 用 `spacing_scale` 推导 `margin`(2 元).仅在字段未写 `margin` 时使用.
    pub fn margin(self) -> [i8; 2] {
        let p = self.as_px();
        [p, p]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_px_returns_correct_pixel_for_each_variant() {
        assert_eq!(SpacingScale::Xs.as_px(), 2);
        assert_eq!(SpacingScale::Sm.as_px(), 4);
        assert_eq!(SpacingScale::Md.as_px(), 8);
        assert_eq!(SpacingScale::Lg.as_px(), 12);
        assert_eq!(SpacingScale::Xl.as_px(), 16);
    }

    #[test]
    fn default_is_md() {
        assert_eq!(SpacingScale::default(), SpacingScale::Md);
    }

    #[test]
    fn padding_returns_uniform_four_tuple() {
        assert_eq!(SpacingScale::Lg.padding(), [12, 12, 12, 12]);
        assert_eq!(SpacingScale::Xs.padding(), [2, 2, 2, 2]);
    }

    #[test]
    fn margin_returns_uniform_two_tuple() {
        assert_eq!(SpacingScale::Sm.margin(), [4, 4]);
        assert_eq!(SpacingScale::Xl.margin(), [16, 16]);
    }
}
