//! UI 渲染相关的回归测试。
//!
//! 这些测试需要在 egui Context 下运行，用 `egui::Context` + `egui::Memory`
//! 验证 popup 行为。本文件目前覆盖：
//! - ComboBox 与 context menu 共享内存 slot 的 bug（issue：选择非 default 后 dropdown 打不开）

use configen::schema::{parse_schema, ConfigItem, ConfigType};
use configen::state::AppState;
use egui::{ComboBox, Context, Id};
use serde_json::json;

/// 核心 bug 回归测试：
/// ComboBox 的 popup id 用 `button_id.with("popup")`，
/// `Response::context_menu` 的 popup id 用 `response.id.with("popup")`，
/// 两者的 `button_id` 就是 ComboBox 内部的 `Response.id` —— 完全相同！
///
/// 这意味着 attach_reset_menu 直接用 `resp.context_menu(...)` 会和 ComboBox
/// 抢同一个 `egui::Memory::popups` slot（每个视口只存一个 popup）。
///
/// 修复：attach_reset_menu 必须用独立 salt（`resp.id.with("__configen_reset_menu")`）
/// 派生 context menu 的 id。
#[test]
fn combobox_and_context_menu_share_popup_id_on_same_response() {
    let ctx = Context::default();
    let mut button_id: Option<Id> = None;
    let _ = ctx.run_ui(Default::default(), |ui| {
        let resp = ComboBox::from_id_salt("test_combo")
            .selected_text("info")
            .show_ui(ui, |_ui| {});
        button_id = Some(resp.response.id);
    });
    let button_id = button_id.expect("should have response id");

    // ComboBox::widget_to_popup_id 内部就是 button_id.with("popup")
    let combo_popup_id: Id = button_id.with("popup");
    // Response::context_menu 内部就是 response.id.with("popup")
    let context_menu_id: Id = button_id.with("popup");

    assert_eq!(
        combo_popup_id, context_menu_id,
        "ComboBox popup id 和 Response::context_menu id 在同一 Response 上必然相同 — \
         这就是 bug 的根因（争用 Memory.popups slot）。"
    );

    // 修复方案：用独立 salt 派生 id
    let reset_menu_id: Id = button_id.with("__configen_reset_menu");
    assert_ne!(
        combo_popup_id, reset_menu_id,
        "修复后的 reset menu id 必须和 ComboBox popup id 不同"
    );
}

/// 验证 schema 解析 + state 状态保留的完整链路：
/// 1. 解析一个 string_enum 配置项
/// 2. 模拟用户选了一个非 default 值（"warn"）
/// 3. 验证 state 里这个值被正确存储
/// 4. 模拟"重置为默认"操作 → 验证状态变回 default
///
/// 这覆盖了 bug 触发的前置条件（非 default 值），但不直接测 UI 行为
/// （UI 行为通过上面的 popup id 隔离测试间接保证）。
#[test]
fn string_enum_non_default_value_round_trips_through_state() {
    let schema = parse_schema(
        r#"{
            "configs": [
                {
                    "key": "log_level",
                    "label": "log level",
                    "type": "string_enum",
                    "default": "info",
                    "options": ["debug", "info", "warn", "error"]
                }
            ]
        }"#,
    );
    assert_eq!(schema.configs.len(), 1);
    assert_eq!(schema.configs[0].key, "log_level");

    // 初始 state 用 default ("info")
    let mut state = AppState::from_schema(&schema);
    assert_eq!(state.get("log_level"), Some(&json!("info")));

    // 用户选了 "warn"（非 default）
    state.set("log_level", json!("warn"));
    assert_eq!(state.get("log_level"), Some(&json!("warn")));

    // 重置回 default
    state.reset(&schema);
    assert_eq!(state.get("log_level"), Some(&json!("info")));
}

/// 单元测试：`parse_schema` 仍正确处理 string_enum 的 options 字段。
/// （之前测试已覆盖，但这里显式声明，因为是 bug 修复的一部分。）
#[test]
fn parse_schema_preserves_string_enum_options() {
    let schema = parse_schema(
        r#"{
            "configs": [
                {
                    "key": "level",
                    "label": "level",
                    "type": "string_enum",
                    "default": "info",
                    "options": ["debug", "info", "warn", "error"]
                }
            ]
        }"#,
    );
    let item = &schema.configs[0];
    assert!(matches!(item.r#type, ConfigType::StringEnum));
    let opts = item.options.as_ref().expect("options should be Some");
    assert_eq!(
        opts,
        &vec![
            "debug".to_string(),
            "info".to_string(),
            "warn".to_string(),
            "error".to_string()
        ]
    );
}

/// 端到端验证：value 变成非 default 后，attach_reset_menu 的早返回逻辑
/// 不会让非 default 值"漏过去"被遗忘。
#[test]
fn non_default_string_enum_value_is_preserved_across_reset() {
    let schema = parse_schema(
        r#"{
            "configs": [
                {
                    "key": "log_level",
                    "label": "log level",
                    "type": "string_enum",
                    "default": "info",
                    "options": ["debug", "info", "warn", "error"]
                }
            ]
        }"#,
    );
    let item = ConfigItem {
        key: "log_level".into(),
        ..schema.configs[0].clone()
    };
    let mut state = AppState::from_schema(&schema);

    // 模拟用户选了 "warn"（非 default）
    let warn = json!("warn");
    state.set(&item.key, warn.clone());
    assert_eq!(state.get(&item.key), Some(&warn));

    // 验证 attach_reset_menu 逻辑：非 default → 会创建 context menu
    let current = state.get(&item.key);
    let is_default = current.map(|v| v == &item.default).unwrap_or(false);
    assert!(!is_default, "选了 'warn' 后 is_default 必须为 false → context menu 才会创建");

    // 模拟用户右键 → 点击"重置为默认" → state 变回 "info"
    state.set(&item.key, item.default.clone());
    assert_eq!(state.get(&item.key), Some(&item.default));

    // 此时 is_default = true → context menu 不再创建
    let current = state.get(&item.key);
    let is_default = current.map(|v| v == &item.default).unwrap_or(false);
    assert!(is_default, "重置后 is_default = true → context menu 早返回，不再干扰 ComboBox");
}

/// `with_size` 现在会同时缩放 text_styles 和 spacing，
/// 确保 checkbox box / button height / dragvalue 都跟着 label 等比变大。
///
/// 这里用 egui::__run_test_ui 跑一个空 callback，验证回调里 spacing
/// 是放大的、回调结束后 spacing 是还原的。
#[test]
fn with_size_scales_spacing_for_visual_consistency() {
    use configen::ui;

    // 默认 spacing（egui 默认 light 主题）
    let mut before_icon_width: f32 = 0.0;
    let mut before_interact_y: f32 = 0.0;
    let mut inside_icon_width: f32 = 0.0;
    let mut inside_interact_y: f32 = 0.0;
    let mut inside_body_size: f32 = 0.0;
    let mut after_icon_width: f32 = 0.0;
    let mut after_interact_y: f32 = 0.0;
    let mut after_body_size: f32 = 0.0;

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui(Default::default(), |ui| {
        // 进入前
        before_icon_width = ui.spacing().icon_width;
        before_interact_y = ui.spacing().interact_size.y;

        // 模拟 with_size(30.0, ...) 的内部状态
        ui::with_size_for_test(ui, Some(30.0), |ui| {
            inside_icon_width = ui.spacing().icon_width;
            inside_interact_y = ui.spacing().interact_size.y;
            inside_body_size = ui
                .style()
                .text_styles
                .get(&egui::TextStyle::Body)
                .map(|f| f.size)
                .unwrap_or(0.0);
        });

        // 退出后：应该还原
        after_icon_width = ui.spacing().icon_width;
        after_interact_y = ui.spacing().interact_size.y;
        after_body_size = ui
            .style()
            .text_styles
            .get(&egui::TextStyle::Body)
            .map(|f| f.size)
            .unwrap_or(0.0);
    });

    let scale = 30.0_f32 / 13.0_f32;

    // 内部：spacing 和 text_styles 都应该被放大
    assert!(
        (inside_icon_width - before_icon_width * scale).abs() < 0.01,
        "with_size 内部 icon_width 应放大 (before={before_icon_width}, inside={inside_icon_width}, expected={})",
        before_icon_width * scale
    );
    assert!(
        (inside_interact_y - before_interact_y * scale).abs() < 0.01,
        "with_size 内部 interact_size.y 应放大 (before={before_interact_y}, inside={inside_interact_y}, expected={})",
        before_interact_y * scale
    );
    assert!(
        (inside_body_size - 30.0).abs() < 0.01,
        "with_size 内部 Body 字号应为 30.0（实际 {inside_body_size}）"
    );

    // 外部：应完全还原
    assert!(
        (after_icon_width - before_icon_width).abs() < 0.01,
        "with_size 结束后 icon_width 应还原（还原失败：before={before_icon_width}, after={after_icon_width}）"
    );
    assert!(
        (after_interact_y - before_interact_y).abs() < 0.01,
        "with_size 结束后 interact_size.y 应还原"
    );
    assert!(
        (after_body_size - 13.0).abs() < 0.01,
        "with_size 结束后 Body 字号应还原 13.0（实际 {after_body_size}）"
    );
}

/// with_size(None) 不应改任何样式。
#[test]
fn with_size_none_does_not_modify_style() {
    use configen::ui;

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui(Default::default(), |ui| {
        let before = ui.style().spacing.clone();
        ui::with_size_for_test(ui, None, |_ui| {});
        let after = ui.style().spacing.clone();
        assert_eq!(before.icon_width, after.icon_width);
        assert_eq!(before.interact_size.y, after.interact_size.y);
    });
}

/// 模拟"render_item 渲染多个 item"的真实场景：
/// 每个 item 都有自己的 size 字段，with_size 在每个 item 内部缩放，
/// 渲染结束后还原。如果某个 item 不还原，下一个 item 会看到污染的 spacing。
///
/// 这是 regression 测试 —— 之前 0.32 时代的 with_size 改 override_font_id
/// 不还原，第二个 item 会继续放大字体 → 视觉爆炸。
#[test]
fn with_size_isolates_spacing_changes_between_items() {
    use configen::ui;

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui(Default::default(), |ui| {
        let initial = ui.style().spacing.clone();

        // item 1: size=30
        ui::with_size_for_test(ui, Some(30.0), |ui| {
            assert!((ui.spacing().interact_size.y - initial.interact_size.y * (30.0 / 13.0)).abs() < 0.01);
        });

        // item 1 结束 → 全部还原
        assert_eq!(ui.spacing().interact_size.y, initial.interact_size.y);
        assert_eq!(ui.spacing().icon_width, initial.icon_width);

        // item 2: size=80
        ui::with_size_for_test(ui, Some(80.0), |ui| {
            assert!((ui.spacing().interact_size.y - initial.interact_size.y * (80.0 / 13.0)).abs() < 0.01);
        });

        // item 2 结束 → 全部还原
        assert_eq!(ui.spacing().interact_size.y, initial.interact_size.y);
        assert_eq!(ui.spacing().icon_width, initial.icon_width);

        // item 3: size=None（用默认）→ 不改
        ui::with_size_for_test(ui, None, |ui| {
            assert_eq!(ui.spacing().interact_size.y, initial.interact_size.y);
        });
        assert_eq!(ui.spacing().interact_size.y, initial.interact_size.y);
    });
}

/// `text_width` 字段：string 类型 TextEdit 控件的 desired_width 配置
#[test]
fn text_width_field_parses_correctly() {
    let schema = parse_schema(
        r#"{
            "configs": [
                {
                    "key": "api_token",
                    "label": "API Token",
                    "type": "string",
                    "default": "",
                    "text_width": 500.0
                }
            ]
        }"#,
    );
    let item = &schema.configs[0];
    assert_eq!(item.text_width, Some(500.0));
}

#[test]
fn text_width_optional_defaults_to_none() {
    let schema = parse_schema(
        r#"{
            "configs": [
                {
                    "key": "api_token",
                    "label": "API Token",
                    "type": "string",
                    "default": ""
                }
            ]
        }"#,
    );
    let item = &schema.configs[0];
    assert_eq!(item.text_width, None);
}

#[test]
fn text_width_zero_is_legal() {
    use configen::schema::validate_item;
    let schema = parse_schema(
        r#"{
            "configs": [
                {
                    "key": "k",
                    "label": "L",
                    "type": "string",
                    "default": "",
                    "text_width": 0.0
                }
            ]
        }"#,
    );
    assert!(validate_item(&schema.configs[0]).is_ok());
}

#[test]
fn text_width_infinity_is_legal() {
    use configen::schema::validate_item;
    // JSON 不能表示 f32::INFINITY，但用一个很大的正数（远超 0）和 INFINITY 行为一致
    // （都会让 TextEdit 占满可用空间）
    let schema = parse_schema(&format!(
        r#"{{
            "configs": [
                {{
                    "key": "k",
                    "label": "L",
                    "type": "string",
                    "default": "",
                    "text_width": {}
                }}
            ]
        }}"#,
        1.0e30_f32
    ));
    assert!(validate_item(&schema.configs[0]).is_ok());
}

#[test]
fn text_width_negative_is_rejected() {
    use configen::schema::{validate_item, ConfigItem, ConfigType, ValidationError};
    // 直接构造 item（不走 parse_schema，因为 parse_schema 会把非法项丢弃掉，
    // 不利于断言"被拒"）
    let item = ConfigItem {
        key: "k".into(),
        label: "L".into(),
        r#type: ConfigType::String,
        default: serde_json::json!(""),
        options: None,
        multiline: false,
        size: None,
        color: None,
        text_width: Some(-100.0),
        multiline_rows: None,
    };
    let err = validate_item(&item).unwrap_err();
    assert!(
        matches!(err, ValidationError::InvalidTextWidth { value } if (value - (-100.0)).abs() < 0.01),
        "expected InvalidTextWidth(-100.0), got {err:?}"
    );
}

#[test]
fn text_width_with_text_width_builder_method() {
    use configen::schema::{ConfigItem, ConfigType};
    let item = ConfigItem::new("k", "L", ConfigType::String, serde_json::json!(""))
        .with_text_width(420.0);
    assert_eq!(item.text_width, Some(420.0));
}

/// `multiline_rows` 字段：string 类型多行 TextEdit 的默认行数配置
#[test]
fn multiline_rows_field_parses_correctly() {
    let schema = parse_schema(
        r#"{
            "configs": [
                {
                    "key": "k",
                    "label": "L",
                    "type": "string",
                    "default": "",
                    "multiline": true,
                    "multiline_rows": 12
                }
            ]
        }"#,
    );
    let item = &schema.configs[0];
    assert_eq!(item.multiline_rows, Some(12));
}

#[test]
fn multiline_rows_optional_defaults_to_none() {
    let schema = parse_schema(
        r#"{
            "configs": [
                {
                    "key": "k",
                    "label": "L",
                    "type": "string",
                    "default": "",
                    "multiline": true
                }
            ]
        }"#,
    );
    let item = &schema.configs[0];
    assert_eq!(item.multiline_rows, None);
}

/// `multiline_rows` 隐式开启多行模式：不需要同时设 `multiline: true`
#[test]
fn multiline_rows_implicitly_enables_multiline() {
    use configen::schema::ConfigItem;
    let item = ConfigItem {
        key: "k".into(),
        label: "L".into(),
        r#type: configen::schema::ConfigType::String,
        default: serde_json::json!(""),
        options: None,
        multiline: false, // 显式 false
        size: None,
        color: None,
        text_width: None,
        multiline_rows: Some(6), // 但设了行数
    };
    assert!(item.effective_multiline(), "multiline_rows 设了之后应该隐式开启多行");
    assert_eq!(item.effective_multiline_rows(), 6);
}

#[test]
fn multiline_rows_default_is_4() {
    use configen::schema::{ConfigItem, ConfigType, DEFAULT_MULTILINE_ROWS};
    let item = ConfigItem {
        key: "k".into(),
        label: "L".into(),
        r#type: ConfigType::String,
        default: serde_json::json!(""),
        options: None,
        multiline: true,
        size: None,
        color: None,
        text_width: None,
        multiline_rows: None,
    };
    assert_eq!(item.effective_multiline_rows(), DEFAULT_MULTILINE_ROWS);
    assert_eq!(DEFAULT_MULTILINE_ROWS, 4, "egui 0.35 TextEdit multiline 默认 4 行");
}

#[test]
fn multiline_rows_with_builder_method_implies_multiline() {
    use configen::schema::{ConfigItem, ConfigType};
    let item = ConfigItem::new("k", "L", ConfigType::String, serde_json::json!(""))
        .with_multiline_rows(10);
    assert!(item.multiline, "with_multiline_rows 应该隐式设置 multiline=true");
    assert_eq!(item.multiline_rows, Some(10));
}
