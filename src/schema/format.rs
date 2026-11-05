//! 格式化与解析辅助:
//! - `parse_color`: hex / 命名色 → egui::Color32
//! - `number_format_display` + format helpers: 数值的人类可读展示(Bytes / Duration / etc.)
//! - 这些 helper 在 render_* 函数中被 ItemResolvedView 引用.
//!
//! 注意: 这些函数**不依赖 ConfigItem / ConfigGroup / Manifest**,
//! 只依赖 egui 与少量内部 enum(NumberFormat).可独立测试.

use super::NumberFormat;

/// 把 `value` 按 `format` 格式化,返回 "人类可读" 展示字符串.
/// 用于在 DragValue 旁加 hint label.不会改变 output 文件的值.
/// - `format = Raw` → 直接原值显示(整数无小数点;浮点保留最少必要精度).
/// - `Bytes` / `SiBytes` → `5.0 MB` / `1.5 MB` 等(KB/MB/GB/TB 自动升级).
/// - `DurationSeconds` / `DurationMs` → `1h30m15s` / `45ms`.
/// - `Percentage` → `50%`.
/// - `Seconds` → `1:30:45`(整数秒,时:分:秒).
/// - `Hex` → `0xFF` / `-0x1`.
pub fn number_format_display(value: f64, format: NumberFormat) -> String {
    use NumberFormat::*;
    match format {
        Raw => {
            if value == (value as i64) as f64 && value.abs() < 1e18 {
                format!("{}", value as i64)
            } else {
                let s = format!("{:.6}", value);
                let trimmed = s.trim_end_matches('0').trim_end_matches('.');
                // 绝对值小于 5e-7 的值会被 6 位小数抹成 0.000000 —— 实际值不是 0,
                // 显示成 "0"/"-0" 就是说谎.回退到 Rust 的最短往返表示.
                if (trimmed.is_empty() || trimmed == "-" || trimmed == "0" || trimmed == "-0")
                    && value != 0.0
                {
                    return format!("{value}");
                }
                if trimmed.is_empty() || trimmed == "-" {
                    "0".to_string()
                } else {
                    trimmed.to_string()
                }
            }
        }
        Hex => {
            let v = value as i64;
            // `unsigned_abs` 而不是 `-v`:v = i64::MIN 时 `-v` 在 debug 构建里直接 panic
            // (release 静默绕成自身).溢出值只可能来自手写的极端配置,但显示函数不该因为
            // 它把整帧画崩.
            if v < 0 {
                format!("-0x{:X}", v.unsigned_abs())
            } else {
                format!("0x{:X}", v as u64)
            }
        }
        Bytes => format_bytes(value, 1024.0),
        SiBytes => format_bytes(value, 1000.0),
        DurationSeconds => format_duration_secs(value),
        DurationMs => format_duration_secs(value / 1000.0),
        Percentage => {
            // 整数时去掉 .0;非整数保留 1 位.
            if value == (value as i64) as f64 {
                format!("{}%", value as i64)
            } else {
                format!("{:.1}%", value)
            }
        }
        Seconds => format_seconds_hms(value),
    }
}

/// Bytes / SiBytes 共用:按 `base`(1024 或 1000)切分到合适的单位.
fn format_bytes(value: f64, base: f64) -> String {
    if !value.is_finite() {
        return "n/a".into();
    }
    let abs = value.abs();
    let sign = if value < 0.0 { "-" } else { "" };
    let (n, unit) = if abs < base {
        (value, "B")
    } else {
        let kb = base;
        let mb = base * base;
        let gb = base * base * base;
        let tb = base * base * base * base;
        if abs < mb {
            (value / kb, "KB")
        } else if abs < gb {
            (value / mb, "MB")
        } else if abs < tb {
            (value / gb, "GB")
        } else {
            (value / tb, "TB")
        }
    };
    // 智能精度:接近整数 → 0 位小数;>= 100 → 1 位;>= 10 → 2 位;否则 2 位.
    let abs_n = n.abs();
    let formatted = if (n - n.round()).abs() < 0.005 {
        format!("{}", n.round() as i64)
    } else if abs_n >= 100.0 {
        format!("{:.1}", n)
    } else {
        format!("{:.2}", n)
    };
    format!("{}{} {}", sign, formatted, unit)
}

/// DurationSeconds / DurationMs 共用:把秒数分段为 XhYmZs / XmY.Ys / Ys / Xms.
fn format_duration_secs(value: f64) -> String {
    if !value.is_finite() {
        return "n/a".into();
    }
    let secs = value.max(0.0);
    let total_ms = (secs.fract() * 1000.0).round() as u64;
    let total_s = secs as u64;
    let h = total_s / 3600;
    let m = (total_s % 3600) / 60;
    let s = total_s % 60;
    if h > 0 {
        if total_ms == 0 {
            return format!("{}h{}m{}s", h, m, s);
        }
        return format!("{}h{}m{}.{:03}s", h, m, s, total_ms);
    }
    if m > 0 {
        if total_ms == 0 {
            return format!("{}m{}s", m, s);
        }
        return format!("{}m{}.{:03}s", m, s, total_ms);
    }
    if total_ms > 0 {
        if secs < 0.001 {
            // 不足 1ms:向上取整到 1ms 显示.
            return format!("{}ms", total_ms.max(1));
        }
        return format!("{}.{:03}s", s, total_ms);
    }
    format!("{}s", s)
}

/// Seconds: 整数秒数格式化为 X:YY:ZZ;小时为 0 时简化为 M:SS.
fn format_seconds_hms(value: f64) -> String {
    if !value.is_finite() || value < 0.0 {
        return "0:00".into();
    }
    let total = value as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, s)
    } else {
        format!("{}:{:02}", m, s)
    }
}

/// preset 解析结果.见 `ConfigItem::preset_kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresetKind {
    /// 不应用预设(细粒度属性优先).
    #[default]
    None,
    /// 浅背景 + 1px 边框 + 圆角 4 + padding + margin.
    Card,
    /// 仅 padding,不画边框/背景.
    Flat,
    /// 1px 底边线 + 紧凑 padding.
    Underlined,
    /// 1px 灰边框 + 圆角 4 + padding.
    Bordered,
    /// 不加任何容器,只调 margin.
    Minimal,
    /// 完全透明,无任何装饰,仅在 margin 上加一点点间距.用于"幽灵"占位项.
    Ghost,
    /// 大圆角胶囊样式:12px 圆角 + padding(12, 8, 12, 8) + margin(4, 4).
    /// 适合"开关 / 单选按钮"类视觉.
    Pill,
    /// 粗边框样式:2px 灰边框 + 圆角 4 + padding(10, 6, 10, 6).
    /// 比 `bordered` 更"厚重".
    Outlined,
    /// "重点卡片":浅色背景 + 左侧 4px 色条(默认 `#E69500`) + padding(12, 8, 12, 8) +
    /// margin(6, 6).适合"需要一眼被注意"的关键字段.
    /// 注意:此预设会同时给一个默认的 accent 色,如需其他颜色,
    /// 细粒度 `accent` 字段会自动覆盖预设值.
    Accented,
}

impl PresetKind {
    /// 全部预设(**不含 [`Self::None`]** —— 那不是预设,是"没设").
    ///
    /// 新增预设时**只改这一处清单**:字符串往返测试与文档守卫都从它派生.
    /// 在这之前,「有哪些预设」这件事被抄了至少四份(解析 match、`as_str`、
    /// 往返测试的表、style-guide 的表格),`accented` 落地时前两份跟上了、
    /// 后两份没有 —— 于是文档里同时写着「支持 5 个」「7 种」「8 种」「9 种」.
    pub const ALL: &'static [PresetKind] = &[
        Self::Card,
        Self::Flat,
        Self::Underlined,
        Self::Bordered,
        Self::Minimal,
        Self::Ghost,
        Self::Pill,
        Self::Outlined,
        Self::Accented,
    ];

    /// 与 `ConfigItem::preset_kind` 对照:已知预设字符串(小写).
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Card => "card",
            Self::Flat => "flat",
            Self::Underlined => "underlined",
            Self::Bordered => "bordered",
            Self::Minimal => "minimal",
            Self::Ghost => "ghost",
            Self::Pill => "pill",
            Self::Outlined => "outlined",
            Self::Accented => "accented",
        }
    }
}

/// 行间分隔线位置.
/// 序列化仅输出小写字符串 `"above"` / `"below"`,反序列化宽容接受 `true` / `"above"` / `"below"`.
/// **字段层**(`ConfigItem::divider`)走 [`deserialize_divider`]:`false` / null /
/// 未知字符串一律当成"不画线",不会让整份 schema 解析失败.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DividerKind {
    /// 在字段上方画分隔线(`true` / `"above"`).
    Above,
    /// 在字段下方画分隔线(`"below"`).
    Below,
}

impl serde::Serialize for DividerKind {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match self {
            Self::Above => "above",
            Self::Below => "below",
        })
    }
}

impl<'de> serde::Deserialize<'de> for DividerKind {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::{self, Visitor};
        use std::fmt;
        struct DividerVisitor;
        impl<'de> Visitor<'de> for DividerVisitor {
            type Value = DividerKind;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("`true` / `above` / `below`")
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                if v {
                    Ok(DividerKind::Above)
                } else {
                    Err(E::custom(
                        "divider: false means \"do not draw\", so the field is omitted",
                    ))
                }
            }
            fn visit_str<E: de::Error>(self, s: &str) -> Result<Self::Value, E> {
                match s.trim().to_ascii_lowercase().as_str() {
                    "above" | "true" | "yes" | "1" => Ok(DividerKind::Above),
                    "below" => Ok(DividerKind::Below),
                    other => Err(E::custom(format!("divider 未知值:{other}"))),
                }
            }
        }
        d.deserialize_any(DividerVisitor)
    }
}

/// `divider` 字段的宽容反序列化.
///
/// 字段文档写的是「`None` 或 `false` → 不画分隔线」,而 [`DividerKind`] 自身
/// 没有"无"这一档;直接 `Option<DividerKind>` 会让 `divider = false` 变成
/// **整份 schema 解析失败**(界面回退内置示例).这里在字段层接住:
/// `false` / null / 未知字符串 → `None`,其余按原语义映射.
pub(crate) fn deserialize_divider<'de, D>(d: D) -> Result<Option<DividerKind>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Bool(bool),
        Str(String),
    }

    let raw = <Option<Raw> as serde::Deserialize>::deserialize(d)?;
    Ok(match raw {
        None => None,
        Some(Raw::Bool(true)) => Some(DividerKind::Above),
        Some(Raw::Bool(false)) => None,
        Some(Raw::Str(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "above" | "true" | "yes" | "1" => Some(DividerKind::Above),
            "below" => Some(DividerKind::Below),
            _ => None,
        },
    })
}

/// 行间分隔线的视觉样式.见 `ConfigItem::divider_style`.
///
/// 与 [`DividerKind`] 不同:本枚举只控制"长什么样",不影响"画在哪".
/// 字符串宽容接受 `"solid"` / `"dashed"` / `"thick"` / `"double"` / `"dotted"`,
/// 非法值静默回退到 [`DividerStyleKind::Solid`](等价 None).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DividerStyleKind {
    /// 实线 1 px(默认).
    #[default]
    Solid,
    /// 虚线(4 px 实 + 4 px 空交替).
    Dashed,
    /// 加粗实线 3 px.
    Thick,
    /// 双线(两条 1 px 实线,中间 2 px 间隔).
    Double,
    /// 点线(2 px 实 + 3 px 空交替).
    Dotted,
}

impl DividerStyleKind {
    /// 字符串表示(小写),与 `ConfigItem::divider_style` 反序列化输入对齐.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Dashed => "dashed",
            Self::Thick => "thick",
            Self::Double => "double",
            Self::Dotted => "dotted",
        }
    }

    /// 该样式对应的"默认"像素宽度.
    /// - `Solid` → 1 px(主题 separator 默认)
    /// - `Thick` → 3 px(加粗实线)
    /// - `Double` → 1 px(双线中单条实线的宽度;两条之间的间隔固定 2 px)
    /// - `Dashed` / `Dotted` → 1 px(虚线本身的"笔触"宽度)
    pub fn default_width(&self) -> f32 {
        match self {
            Self::Solid => 1.0,
            Self::Dashed => 1.0,
            Self::Dotted => 1.0,
            Self::Thick => 3.0,
            Self::Double => 1.0,
        }
    }
}

/// 计算 divider 最终宽度:先看字段级 `ConfigItem::divider_width_value`,
/// 否则用 [DividerStyleKind::default_width] 推导.整个结果限定为 `> 0.0`.
pub fn resolve_divider_width(explicit: Option<f32>, style: DividerStyleKind) -> f32 {
    explicit
        .filter(|&w| w > 0.0)
        .unwrap_or_else(|| style.default_width())
        .max(0.5)
}

/// 颜色名表(大小写不敏感).返回 `[r, g, b, a]`,named color 恒为不透明.
///
/// [`parse_color`] 与 [`parse_color_rgba`] 共用同一张表 —— 分头维护会让
/// 同一 schema 里的 `accent: "red"` 与 `type:"color", default:"red"` 显示成两种红.
fn named_color(s: &str) -> Option<[u8; 4]> {
    let opaque = |r, g, b| Some([r, g, b, 0xFF]);
    if s.eq_ignore_ascii_case("red") {
        opaque(220, 80, 80)
    } else if s.eq_ignore_ascii_case("green") {
        opaque(80, 180, 80)
    } else if s.eq_ignore_ascii_case("blue") {
        opaque(80, 140, 220)
    } else if s.eq_ignore_ascii_case("yellow") {
        opaque(220, 200, 60)
    } else if s.eq_ignore_ascii_case("orange") {
        opaque(230, 150, 50)
    } else if s.eq_ignore_ascii_case("purple") {
        opaque(160, 90, 200)
    } else if s.eq_ignore_ascii_case("gray") || s.eq_ignore_ascii_case("grey") {
        opaque(140, 140, 140)
    } else if s.eq_ignore_ascii_case("black") {
        opaque(0, 0, 0)
    } else if s.eq_ignore_ascii_case("white") {
        opaque(255, 255, 255)
    } else {
        None
    }
}

/// 解析 hex 颜色体(已去掉 `#`)为 `[r, g, b, a]`.
///
/// - 3 位 `RGB` → 每个 nibble 双写(`f` → `0xFF`),alpha 补满.
/// - 6 位 `RRGGBB` → alpha 补满.
/// - `with_alpha = true` 时额外接受 8 位 `RRGGBBAA`.
///
/// 调用方必须保证 `hex` 是纯 ASCII:下面的 `&hex[0..2]` 按字节切片,
/// 含多字节 UTF-8 时会切到非字符边界 panic.
fn parse_hex_bytes(hex: &str, with_alpha: bool) -> Option<[u8; 4]> {
    let parse_byte = |pair: &str| u8::from_str_radix(pair, 16).ok();
    match hex.len() {
        3 => {
            let mut chars = hex.chars();
            let r = chars.next()?.to_digit(16)? as u8 * 17;
            let g = chars.next()?.to_digit(16)? as u8 * 17;
            let b = chars.next()?.to_digit(16)? as u8 * 17;
            Some([r, g, b, 0xFF])
        }
        6 => Some([
            parse_byte(&hex[0..2])?,
            parse_byte(&hex[2..4])?,
            parse_byte(&hex[4..6])?,
            0xFF,
        ]),
        8 if with_alpha => Some([
            parse_byte(&hex[0..2])?,
            parse_byte(&hex[2..4])?,
            parse_byte(&hex[4..6])?,
            parse_byte(&hex[6..8])?,
        ]),
        _ => None,
    }
}

/// 解析 `YYYY-MM-DD` 形式的日期.
///
/// **严格匹配**:不接受 `2027/01/01`、`27-1-1`、带时间的 `2027-01-01T00:00`,
/// 也不接受 jiff 的「友好格式」(`Jan 1, 2027`)。schema 里写的格式就是 output 里
/// 写的格式 —— 放宽解析会让 `default` 与实际落盘值长得不一样。
///
/// 日期的合法性(闰年、月长)由 jiff 判定,不自己算:`2027-02-30` 会被拒绝。
pub fn parse_date(s: &str) -> Option<jiff::civil::Date> {
    let s = s.trim();
    let d = jiff::civil::Date::strptime("%Y-%m-%d", s).ok()?;
    // jiff 的 `%Y` 是**变宽**的:`"27-12-31"` 会解析成公元 27 年,而写回去是
    // `"0027-12-31"`。值与格式都跟 schema 里写的不一样 —— 那等于「打开程序就
    // 改了配置文件」,本项目最忌讳的一类问题。
    //
    // 与其逐条枚举要拒绝的写法(斜杠 / 两位年 / 不补零 / 带时间 …),不如要求
    // **往返逐字相等**:解析结果重新格式化必须与输入完全相同。一条判据覆盖全部。
    (format_date(d) == s).then_some(d)
}

/// 把日期格式化为 `YYYY-MM-DD`.与 [`parse_date`] 互逆.
pub fn format_date(d: jiff::civil::Date) -> String {
    d.to_string()
}

/// 解析颜色字符串为 egui::Color32.
/// - hex "#RRGGBB" / "#RGB" / 不带 # 的 hex
/// - named: red / green / blue / yellow / orange / purple / gray / black / white
pub fn parse_color(s: &str) -> Option<egui::Color32> {
    let [r, g, b, _] = parse_color_rgba(s)?;
    Some(egui::Color32::from_rgb(r, g, b))
}

/// 解析颜色字符串为 `[r, g, b, a]`,供 `type: "color"` 控件使用.
///
/// 相比 [`parse_color`] 额外接受 8 位 hex(`#RRGGBBAA`);
/// 其余输入(3/6 位 hex、颜色名)行为完全一致.
/// 非 ASCII 输入一律返回 `None`,不 panic.
pub fn parse_color_rgba(s: &str) -> Option<[u8; 4]> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if !s.is_ascii() {
        // 含非 ASCII 字符(中文 / emoji / 全角空格等),不可能是合法颜色,直接 None.
        // 同时避免 hex 分支在 `&hex[0..2]` 处切到非 UTF-8 字符边界导致 panic.
        return None;
    }
    if let Some(rgba) = named_color(s) {
        return Some(rgba);
    }
    let hex = s.strip_prefix('#').unwrap_or(s);
    parse_hex_bytes(hex, true)
}

/// 把 `[r, g, b, a]` 格式化为 `#RRGGBB`(`alpha = false`)或 `#RRGGBBAA`(`alpha = true`).
///
/// 输出恒为大写,与 [`parse_color_rgba`] 构成往返:
/// `parse_color_rgba(&format_color_hex(c, a)) == Some(c)`(alpha 位被丢弃时仍成立).
pub fn format_color_hex(rgba: [u8; 4], alpha: bool) -> String {
    let [r, g, b, a] = rgba;
    if alpha {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}

#[cfg(test)]
mod parse_date_tests {
    use super::{format_date, parse_date};

    #[test]
    fn format_and_parse_round_trip() {
        // 落盘格式必须与 schema 里写的格式逐字一致,否则「打开程序就改了配置文件」.
        for s in ["2027-12-31", "2000-01-01", "2024-02-29", "1970-01-01"] {
            let d = parse_date(s).unwrap_or_else(|| panic!("{s} 应该能解析"));
            assert_eq!(format_date(d), s, "{s} 往返后变了样");
        }
    }

    #[test]
    fn leading_trailing_whitespace_is_tolerated() {
        // TOML / 手写 schema 里前后带空格很常见,这类空白不该让整项被丢弃.
        assert_eq!(
            parse_date("  2027-12-31 ").map(format_date).as_deref(),
            Some("2027-12-31")
        );
    }

    #[test]
    fn only_the_iso_dash_format_is_accepted() {
        // 放宽解析会让 schema 里的写法和 output 里的落地格式长得不一样,
        // 所以这里**故意**只认一种.逐条钉住,免得日后有人「顺手兼容一下」.
        for s in [
            "2027/12/31",       // 斜杠
            "27-12-31",         // 两位年
            "2027-1-1",         // 不补零
            "20271231",         // 无分隔
            "2027-12-31T00:00", // 带时间
            "2027-12-31 00:00", // 带时间(空格)
            "Dec 31, 2027",     // 友好格式
            "2027-12",          // 只有年月
            "",
            "   ",
            "今天",
        ] {
            assert!(parse_date(s).is_none(), "{s:?} 不该被接受");
        }
    }

    #[test]
    fn impossible_calendar_dates_are_rejected() {
        // 合法性交给 jiff 判定,不自己算月长 —— 这正是选现成日期库而不是手写日历的理由.
        for s in [
            "2027-02-29", // 平年没有 2/29
            "2027-02-30",
            "2027-04-31", // 4 月只有 30 天
            "2027-13-01", // 没有 13 月
            "2027-00-10", // 没有 0 月
            "2027-01-00", // 没有 0 日
        ] {
            assert!(parse_date(s).is_none(), "{s:?} 不是真实存在的日期");
        }
        // 闰年的 2/29 必须放行 —— 上面那条不能靠「一律拒绝 2/29」蒙混过去.
        assert!(parse_date("2024-02-29").is_some());
    }
}

#[cfg(test)]
mod color_rgba_tests {
    //! `color` 控件用的 RGBA 解析与格式化.
    //! 与 [`parse_color`] 的关系:后者只认 3/6 位 hex 且丢弃 alpha,
    //! 前者额外认 8 位 hex(`#RRGGBBAA`),供 `type: "color"` 的 `alpha = true` 使用.

    use super::{format_color_hex, parse_color_rgba};

    #[test]
    fn parses_six_digit_hex_as_opaque() {
        assert_eq!(parse_color_rgba("#4A90E2"), Some([0x4A, 0x90, 0xE2, 0xFF]));
        assert_eq!(parse_color_rgba("4A90E2"), Some([0x4A, 0x90, 0xE2, 0xFF]));
    }

    #[test]
    fn parses_three_digit_hex_by_doubling_each_nibble() {
        assert_eq!(parse_color_rgba("#abc"), Some([0xAA, 0xBB, 0xCC, 0xFF]));
    }

    #[test]
    fn parses_eight_digit_hex_keeping_alpha() {
        assert_eq!(
            parse_color_rgba("#4A90E280"),
            Some([0x4A, 0x90, 0xE2, 0x80])
        );
    }

    #[test]
    fn rejects_other_digit_counts() {
        for bad in ["#4", "#4A90", "#4A90E", "#4A90E2F0FF"] {
            assert_eq!(parse_color_rgba(bad), None, "{bad} 不该被接受");
        }
    }

    #[test]
    fn rejects_non_ascii_without_panicking() {
        // 与 parse_color 同一类回归:多字节 UTF-8 不能在切 hex 字节时 panic.
        for bad in ["紫红色", "#紫红", "红", "#4A90E2红"] {
            assert_eq!(parse_color_rgba(bad), None, "{bad} 不该被接受");
        }
    }

    #[test]
    fn named_colors_are_opaque() {
        assert_eq!(parse_color_rgba("red"), Some([220, 80, 80, 0xFF]));
        assert_eq!(parse_color_rgba("WHITE"), Some([255, 255, 255, 0xFF]));
        assert_eq!(parse_color_rgba("  grey  "), Some([140, 140, 140, 0xFF]));
    }

    #[test]
    fn named_color_table_matches_parse_color() {
        // 两处颜色名表必须给出同一 RGB,否则同一 schema 里 `accent: "red"`
        // 与 `type:"color", default:"red"` 会显示成两种红.
        for name in [
            "red", "green", "blue", "yellow", "orange", "purple", "gray", "grey", "black", "white",
        ] {
            let rgba = parse_color_rgba(name).expect(name);
            let c32 = super::parse_color(name).expect(name);
            assert_eq!(
                [c32.r(), c32.g(), c32.b(), 0xFF],
                rgba,
                "{name} 在两个解析器下不一致"
            );
        }
    }

    #[test]
    fn formats_opaque_hex_without_alpha_channel() {
        assert_eq!(format_color_hex([0x4A, 0x90, 0xE2, 0xFF], false), "#4A90E2");
    }

    #[test]
    fn formats_alpha_hex_with_alpha_channel() {
        assert_eq!(
            format_color_hex([0x4A, 0x90, 0xE2, 0x80], true),
            "#4A90E280"
        );
    }

    #[test]
    fn format_is_uppercase_and_zero_padded() {
        assert_eq!(format_color_hex([0, 15, 255, 5], true), "#000FFF05");
    }

    #[test]
    fn round_trip_through_format_and_parse() {
        for rgba in [
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            [0x4A, 0x90, 0xE2, 0x80],
            [1, 2, 3, 4],
        ] {
            let s = format_color_hex(rgba, true);
            assert_eq!(parse_color_rgba(&s), Some(rgba), "{s} 往返失败");
        }
    }

    #[test]
    fn opaque_round_trip_forces_full_alpha() {
        // alpha=false 的输出里没有 alpha 通道,解析回来必然补满 —— 这是契约,
        // 不是缺陷:勾了 alpha=false 的形状下 alpha 本就不可表达.
        for rgba in [[0x4A, 0x90, 0xE2, 0x80], [1, 2, 3, 4]] {
            let s = format_color_hex(rgba, false);
            let expect = [rgba[0], rgba[1], rgba[2], 0xFF];
            assert_eq!(parse_color_rgba(&s), Some(expect), "{s} 往返失败");
        }
    }

    #[test]
    fn alpha_flag_does_not_leak_into_opaque_output() {
        // alpha=false 时丢弃 alpha 通道,但 RGB 必须原样保留.
        assert_eq!(format_color_hex([0x4A, 0x90, 0xE2, 0x00], false), "#4A90E2");
    }
}

#[cfg(test)]
mod parse_color_tests {
    //! ROUND-3a BUG-6 回归测试:`parse_color` 之前在多字节 UTF-8 输入下 panic —
    //!   `&hex[0..2]` 可能切到非字符边界,导致 UI 线程崩溃.
    //! 修复后非 ASCII 输入一律返回 None,且 hex 分支只对纯 ASCII 工作.

    use super::parse_color;

    #[test]
    fn chinese_color_name_returns_none_without_panic() {
        // 模拟用户把颜色名"红"或随机中文字符粘到 color 字段.
        // 修复前:`hex.len() == 6` 分支按字节切 6 个 hex 字符可能切到 CJK
        //   字符中间触发 "byte index N is not a char boundary" panic.
        assert!(parse_color("紫红色").is_none());
        assert!(parse_color("红色").is_none());
        assert!(parse_color("#紫红").is_none());
    }

    #[test]
    fn emoji_input_returns_none_without_panic() {
        // emoji 占 4 字节,如果进入 hex 分支 `&hex[0..2]` 必 panic.
        assert!(parse_color("🎨").is_none());
        assert!(parse_color("#🎨🎨🎨").is_none());
    }

    #[test]
    fn mixed_ascii_and_cjk_returns_none() {
        // "abc紫" 长度 6 字节,但只有 3 个 ASCII + 1 CJK — 老代码会进 6 分支并 panic.
        assert!(parse_color("abc紫").is_none());
    }

    #[test]
    fn full_width_space_returns_none() {
        // 全角空格是常见误输入,不应 panic 也不应误判为合法颜色.
        assert!(parse_color("\u{3000}").is_none());
    }

    #[test]
    fn ascii_named_colors_still_work() {
        // 修复不应影响正常 ASCII 路径.
        assert_eq!(
            parse_color("red"),
            Some(egui::Color32::from_rgb(220, 80, 80))
        );
        assert_eq!(
            parse_color("Gray"),
            Some(egui::Color32::from_rgb(140, 140, 140))
        );
        assert_eq!(
            parse_color("#FF8800"),
            Some(egui::Color32::from_rgb(0xFF, 0x88, 0x00))
        );
        assert_eq!(
            parse_color("#F80"),
            Some(egui::Color32::from_rgb(0xFF, 0x88, 0x00))
        );
    }
}
