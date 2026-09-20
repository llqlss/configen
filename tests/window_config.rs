//! WindowConfig / WindowPositionPreset 校验测试.
//!
//! 覆盖:
//! - 默认值
//! - 字符串预设 + `centre` 别名
//! - 未知字符串静默回退 Center
//! - 同时给 position 和 x/y 时,以 position 为准
//! - 仅给 x/y 时走坐标模式
//! - 坐标为负或非有限 → None
//! - min_width / min_height 越界 → 静默回退默认
//! - 序列化 / 反序列化对称

use configen::schema::{WindowConfig, WindowPositionPreset, position_from_preset, validate_window};

/// 任意一个合法的窗口尺寸常量(通过校验的最小尺寸),供组合用例使用.
const VALID_W: f32 = 800.0;
const VALID_H: f32 = 600.0;

#[test]
fn defaults_when_input_is_none() {
    let w = validate_window(None);
    assert_eq!(w.width, 560.0);
    assert_eq!(w.height, 460.0);
    assert_eq!(w.min_width, 200.0);
    assert_eq!(w.min_height, 150.0);
    assert!(w.resizable);
    assert!(!w.always_on_top);
    assert_eq!(w.position, Some(WindowPositionPreset::Center));
    assert_eq!(w.x, None);
    assert_eq!(w.y, None);
}

#[test]
fn width_or_height_out_of_range_falls_back_to_default() {
    let w = validate_window(Some(WindowConfig {
        width: 100.0, // 低于下限 320
        height: VALID_H,
        min_width: 200.0,
        min_height: 150.0,
        resizable: true,
        always_on_top: false,
        position: Some(WindowPositionPreset::Center),
        x: None,
        y: None,
    }));
    assert_eq!(w.width, 560.0);
    assert_eq!(w.height, 460.0);
}

#[test]
fn width_and_height_within_range_kept() {
    let w = validate_window(Some(WindowConfig {
        width: VALID_W,
        height: VALID_H,
        min_width: 200.0,
        min_height: 150.0,
        resizable: true,
        always_on_top: false,
        position: Some(WindowPositionPreset::Center),
        x: None,
        y: None,
    }));
    assert_eq!(w.width, VALID_W);
    assert_eq!(w.height, VALID_H);
}

#[test]
fn position_accepts_all_named_presets() {
    let presets = [
        ("topleft", WindowPositionPreset::TopLeft),
        ("left", WindowPositionPreset::Left),
        ("bottomleft", WindowPositionPreset::BottomLeft),
        ("top", WindowPositionPreset::Top),
        ("center", WindowPositionPreset::Center),
        ("centre", WindowPositionPreset::Center), // 英美拼写别名
        ("bottom", WindowPositionPreset::Bottom),
        ("topright", WindowPositionPreset::TopRight),
        ("right", WindowPositionPreset::Right),
        ("bottomright", WindowPositionPreset::BottomRight),
    ];
    for (s, expected) in presets {
        let w = validate_window(Some(WindowConfig {
            width: VALID_W,
            height: VALID_H,
            min_width: 200.0,
            min_height: 150.0,
            resizable: true,
            always_on_top: false,
            position: Some(parse_position(s).expect(s)),
            x: None,
            y: None,
        }));
        assert_eq!(w.position, Some(expected), "preset string: {s}");
    }
}

#[test]
fn position_unknown_string_falls_back_to_center() {
    let w = validate_window(Some(WindowConfig {
        width: VALID_W,
        height: VALID_H,
        min_width: 200.0,
        min_height: 150.0,
        resizable: true,
        always_on_top: false,
        position: parse_position("not-a-real-preset"),
        x: None,
        y: None,
    }));
    assert_eq!(w.position, Some(WindowPositionPreset::Center));
}

#[test]
fn position_overrides_xy_when_both_provided() {
    let w = validate_window(Some(WindowConfig {
        width: VALID_W,
        height: VALID_H,
        min_width: 200.0,
        min_height: 150.0,
        resizable: true,
        always_on_top: false,
        position: Some(WindowPositionPreset::TopRight),
        x: Some(100.0),
        y: Some(200.0),
    }));
    assert_eq!(w.position, Some(WindowPositionPreset::TopRight));
    assert_eq!(w.x, None, "x 被 position 覆盖,应回退 None");
    assert_eq!(w.y, None);
}

#[test]
fn only_xy_uses_coords_mode() {
    let w = validate_window(Some(WindowConfig {
        width: VALID_W,
        height: VALID_H,
        min_width: 200.0,
        min_height: 150.0,
        resizable: true,
        always_on_top: false,
        position: None,
        x: Some(100.0),
        y: Some(200.0),
    }));
    assert_eq!(w.position, None);
    assert_eq!(w.x, Some(100.0));
    assert_eq!(w.y, Some(200.0));
}

#[test]
fn negative_xy_becomes_none() {
    let w = validate_window(Some(WindowConfig {
        width: VALID_W,
        height: VALID_H,
        min_width: 200.0,
        min_height: 150.0,
        resizable: true,
        always_on_top: false,
        position: None,
        x: Some(-50.0),
        y: Some(-1.0),
    }));
    assert_eq!(w.x, None);
    assert_eq!(w.y, None);
}

#[test]
fn non_finite_xy_becomes_none() {
    let w = validate_window(Some(WindowConfig {
        width: VALID_W,
        height: VALID_H,
        min_width: 200.0,
        min_height: 150.0,
        resizable: true,
        always_on_top: false,
        position: None,
        x: Some(f32::NAN),
        y: Some(f32::INFINITY),
    }));
    assert_eq!(w.x, None);
    assert_eq!(w.y, None);
}

#[test]
fn min_width_below_200_falls_back_to_default() {
    let w = validate_window(Some(WindowConfig {
        width: VALID_W,
        height: VALID_H,
        min_width: 100.0, // 低于 200
        min_height: 150.0,
        resizable: true,
        always_on_top: false,
        position: Some(WindowPositionPreset::Center),
        x: None,
        y: None,
    }));
    assert_eq!(w.min_width, 200.0);
}

#[test]
fn min_width_above_width_falls_back_to_default() {
    let w = validate_window(Some(WindowConfig {
        width: VALID_W, // 800
        height: VALID_H,
        min_width: 1000.0, // > width
        min_height: 150.0,
        resizable: true,
        always_on_top: false,
        position: Some(WindowPositionPreset::Center),
        x: None,
        y: None,
    }));
    assert_eq!(w.min_width, 200.0);
}

#[test]
fn min_height_below_150_falls_back_to_default() {
    let w = validate_window(Some(WindowConfig {
        width: VALID_W,
        height: VALID_H,
        min_width: 200.0,
        min_height: 50.0, // 低于 150
        resizable: true,
        always_on_top: false,
        position: Some(WindowPositionPreset::Center),
        x: None,
        y: None,
    }));
    assert_eq!(w.min_height, 150.0);
}

#[test]
fn min_height_above_height_falls_back_to_default() {
    let w = validate_window(Some(WindowConfig {
        width: VALID_W,
        height: VALID_H, // 600
        min_width: 200.0,
        min_height: 1000.0, // > height
        resizable: true,
        always_on_top: false,
        position: Some(WindowPositionPreset::Center),
        x: None,
        y: None,
    }));
    assert_eq!(w.min_height, 150.0);
}

#[test]
fn resizable_and_always_on_top_passthrough() {
    let w = validate_window(Some(WindowConfig {
        width: VALID_W,
        height: VALID_H,
        min_width: 200.0,
        min_height: 150.0,
        resizable: false,
        always_on_top: true,
        position: Some(WindowPositionPreset::Center),
        x: None,
        y: None,
    }));
    assert!(!w.resizable);
    assert!(w.always_on_top);
}

#[test]
fn serde_round_trip_with_all_fields() {
    let original = WindowConfig {
        width: VALID_W,
        height: VALID_H,
        min_width: 400.0,
        min_height: 300.0,
        resizable: false,
        always_on_top: true,
        position: Some(WindowPositionPreset::TopRight),
        x: Some(50.0),
        y: Some(60.0),
    };
    let json = serde_json::to_string(&original).unwrap();
    let parsed: WindowConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, original);
}

#[test]
fn serde_missing_fields_fall_back_to_defaults() {
    // 仅写 width / height,其他缺省.
    let parsed: WindowConfig = serde_json::from_str(r#"{"width":720,"height":560}"#).unwrap();
    assert_eq!(parsed.width, 720.0);
    assert_eq!(parsed.height, 560.0);
    assert_eq!(parsed.min_width, 200.0);
    assert_eq!(parsed.min_height, 150.0);
    assert!(parsed.resizable);
    assert!(!parsed.always_on_top);
    // **反序列化阶段必须是 `None`**,不是 `Some(Center)`.
    //
    // 这里曾经断言 `Some(Center)` —— 那正是 `window.x` / `window.y` 彻底失效的原因:
    // `WindowConfig` 结构体上挂着 `#[serde(default)]`,缺字段时取的是
    // `WindowConfig::default()`(position = Some(Center)),而 `validate_window` 里
    // position 优先于坐标,于是**只要不写 position,x / y 就永远被丢掉** —— 写了等于
    // 没写。给 `position` 单独挂一个字段级 `#[serde(default)]`(取 `Option::default`)
    // 才区分得开「没写」和「写了 center」。
    assert_eq!(parsed.position, None);
    assert_eq!(parsed.x, None);
    assert_eq!(parsed.y, None);
    // 真正的 Center 兜底发生在 `validate_window`,那里才区分得开有没有坐标.
    assert_eq!(
        validate_window(Some(parsed)).position,
        Some(WindowPositionPreset::Center)
    );
}

/// 不写 `position` 而写了 `x` / `y` 时,坐标必须活下来 —— 这是 `window.x` / `window.y`
/// 唯一能生效的路径.
#[test]
fn serde_xy_without_position_survives_validate() {
    let parsed: WindowConfig =
        serde_json::from_str(r#"{"width":720,"height":560,"x":120,"y":340}"#).unwrap();
    let v = validate_window(Some(parsed));
    assert_eq!(v.x, Some(120.0), "坐标被 position 的缺省值吃掉了");
    assert_eq!(v.y, Some(340.0));
    assert_eq!(
        v.position, None,
        "坐标模式下不该有 preset,否则 main.rs 走另一条分支"
    );
}

/// 只给半边坐标 → 整个坐标模式作废,回退 center.
///
/// 不能产出 `position: None, x: Some(_), y: None` 这种中间态:`main.rs` 要
/// `(Some, Some)` 才发 `with_position`,preset 路径又要求 `position` 是 `Some`,
/// 两边都不接,窗口位置就成了「听凭系统」—— 而 README 写的缺省是 center.
#[test]
fn lone_coordinate_falls_back_to_center() {
    for json in [
        r#"{"width":720,"height":560,"x":120}"#,
        r#"{"width":720,"height":560,"y":340}"#,
    ] {
        let parsed: WindowConfig = serde_json::from_str(json).unwrap();
        let v = validate_window(Some(parsed));
        assert_eq!(v.x, None, "半边坐标不该留下:{json}");
        assert_eq!(v.y, None, "半边坐标不该留下:{json}");
        assert_eq!(v.position, Some(WindowPositionPreset::Center), "{json}");
    }
}

#[test]
fn serde_position_accepts_centre_alias() {
    let parsed: WindowConfig =
        serde_json::from_str(r#"{"width":720,"height":560,"position":"centre"}"#).unwrap();
    assert_eq!(parsed.position, Some(WindowPositionPreset::Center));
}

#[test]
fn serde_unknown_position_normalizes_to_none_then_validate_uses_center() {
    // 未知字符串不报错,反序列化归一为 None.
    let parsed: WindowConfig =
        serde_json::from_str(r#"{"width":720,"height":560,"position":"totally-bogus"}"#).unwrap();
    assert_eq!(parsed.position, None);
    // 走 validate_window 后,既无 preset 又无坐标,默认 Center.
    let validated = validate_window(Some(parsed));
    assert_eq!(validated.position, Some(WindowPositionPreset::Center));
}

/// 公共 helper:把字符串解析成 WindowPositionPreset,验证函数直接接受 None 的字符串语义.
fn parse_position(s: &str) -> Option<WindowPositionPreset> {
    Some(match s {
        "topleft" => WindowPositionPreset::TopLeft,
        "left" => WindowPositionPreset::Left,
        "bottomleft" => WindowPositionPreset::BottomLeft,
        "top" => WindowPositionPreset::Top,
        "center" | "centre" => WindowPositionPreset::Center,
        "bottom" => WindowPositionPreset::Bottom,
        "topright" => WindowPositionPreset::TopRight,
        "right" => WindowPositionPreset::Right,
        "bottomright" => WindowPositionPreset::BottomRight,
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// position_from_preset:9 个 preset 各自的坐标推导.
// ---------------------------------------------------------------------------

const MONITOR: egui::Vec2 = egui::vec2(1920.0, 1080.0);
const WIN_W: f32 = 800.0;
const WIN_H: f32 = 600.0;

#[test]
fn position_from_preset_corners() {
    // 左上角 / 左下角 / 右上角 / 右下角.
    let p = position_from_preset(WindowPositionPreset::TopLeft, WIN_W, WIN_H, MONITOR);
    assert_eq!(p, egui::pos2(0.0, 0.0));
    let p = position_from_preset(WindowPositionPreset::BottomLeft, WIN_W, WIN_H, MONITOR);
    assert_eq!(p, egui::pos2(0.0, 1080.0 - 600.0));
    let p = position_from_preset(WindowPositionPreset::TopRight, WIN_W, WIN_H, MONITOR);
    assert_eq!(p, egui::pos2(1920.0 - 800.0, 0.0));
    let p = position_from_preset(WindowPositionPreset::BottomRight, WIN_W, WIN_H, MONITOR);
    assert_eq!(p, egui::pos2(1920.0 - 800.0, 1080.0 - 600.0));
}

#[test]
fn position_from_preset_edges() {
    // 左中 / 右中 / 上中 / 下中.
    let p = position_from_preset(WindowPositionPreset::Left, WIN_W, WIN_H, MONITOR);
    assert_eq!(p, egui::pos2(0.0, (1080.0 - 600.0) / 2.0));
    let p = position_from_preset(WindowPositionPreset::Right, WIN_W, WIN_H, MONITOR);
    assert_eq!(p, egui::pos2(1920.0 - 800.0, (1080.0 - 600.0) / 2.0));
    let p = position_from_preset(WindowPositionPreset::Top, WIN_W, WIN_H, MONITOR);
    assert_eq!(p, egui::pos2((1920.0 - 800.0) / 2.0, 0.0));
    let p = position_from_preset(WindowPositionPreset::Bottom, WIN_W, WIN_H, MONITOR);
    assert_eq!(p, egui::pos2((1920.0 - 800.0) / 2.0, 1080.0 - 600.0));
}

#[test]
fn position_from_preset_center() {
    let p = position_from_preset(WindowPositionPreset::Center, WIN_W, WIN_H, MONITOR);
    assert_eq!(
        p,
        egui::pos2((1920.0 - 800.0) / 2.0, (1080.0 - 600.0) / 2.0)
    );
}

#[test]
fn position_from_preset_clamps_to_zero_when_window_bigger_than_monitor() {
    // 异常场景:窗口大于 monitor,左上角 saturating 到 0,不产生负坐标.
    let small_monitor = egui::vec2(400.0, 300.0);
    let big_win_w = 800.0;
    let big_win_h = 600.0;
    let p = position_from_preset(
        WindowPositionPreset::BottomRight,
        big_win_w,
        big_win_h,
        small_monitor,
    );
    // 400 - 800 = -400,clamp 到 0
    assert_eq!(p, egui::pos2(0.0, 0.0));
}

// ---------------------------------------------------------------------------
// 运行时 API(不发 GUI,直接看 pending_viewport_cmds).
// ---------------------------------------------------------------------------
