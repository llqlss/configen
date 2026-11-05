//! 回归:`format_duration_secs` 在毫秒四舍五入到 1000 时没有进位到秒.
//!
//! 现象:`0.9996` 秒显示成 `0.1000s` —— 读起来像 0.1 秒,实际接近 1 秒;
//! `1.9996` 秒显示成 `1.1000s`. `%03` 的毫秒位永远只该是 000..=999.
//!
//! 成因:小数部分 `× 1000` 之后 `round()` 得到 1000,代码把它原样拼进毫秒位,
//! 没有折进整秒.

use configen::schema::{NumberFormat, number_format_display};

/// 秒的进位边界:`999.5ms` 以上应当显示成整秒,而不是 `.1000s`.
#[test]
fn a_duration_that_rounds_to_the_next_second_carries_instead_of_printing_1000ms() {
    assert_eq!(
        number_format_display(0.9996, NumberFormat::DurationSeconds),
        "1s"
    );
    assert_eq!(
        number_format_display(1.9996, NumberFormat::DurationSeconds),
        "2s"
    );
}

/// 分钟 / 小时的边界同样要进位 —— 这是同一个毫秒位,只是外层单位不同.
#[test]
fn carrying_from_1000ms_also_rolls_over_minutes_and_hours() {
    assert_eq!(
        number_format_display(59.9996, NumberFormat::DurationSeconds),
        "1m0s"
    );
    assert_eq!(
        number_format_display(3599.9996, NumberFormat::DurationSeconds),
        "1h0m0s"
    );
}

/// `DurationMs` 走 `value / 1000.0` 后是同一个函数:`999.6ms` 也必须是 `1s`.
#[test]
fn duration_ms_uses_the_same_carry() {
    assert_eq!(number_format_display(999.6, NumberFormat::DurationMs), "1s");
    assert_eq!(
        number_format_display(1999.6, NumberFormat::DurationMs),
        "2s"
    );
}
