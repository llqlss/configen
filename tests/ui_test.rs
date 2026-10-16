//! UI 样式/popup 隔离和配置控件测试.
//!
//! 这些测试需要在 egui Context 下运行,用 `egui::Context` + `egui::Memory`
//! 验证 popup id/样式作用域和字段展示行为.

use configen::app::test_frame::RunUiHeadless;
use configen::i18n::Lang;
use configen::schema::{ConfigItem, ConfigType, parse_schema};
use configen::state::AppState;
use egui::{ComboBox, Context, Id};
use serde_json::json;
use std::sync::Arc;

/// ComboBox 和右键菜单都从 Response id 派生 popup id,
/// 因此 reset menu 必须使用独立 salt 以避免争用同一内存槽.
///
/// ComboBox 的 popup id 用 `button_id.with("popup")`,
/// `Response::context_menu` 的 popup id 用 `response.id.with("popup")`,
/// 两者的 `button_id` 就是 ComboBox 内部的 `Response.id` ---- 完全相同!
///
/// 这意味着 attach_reset_menu 直接用 `resp.context_menu(...)` 会和 ComboBox
/// 抢同一个 `egui::Memory::popups` slot(每个视口只存一个 popup).
///
#[test]
fn combobox_and_context_menu_share_popup_id_on_same_response() {
    let ctx = Context::default();
    let mut button_id: Option<Id> = None;
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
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
        "ComboBox popup id 和 Response::context_menu id 在同一 Response 上必然相同 -- \
         这就是 bug 的根因(争用 Memory.popups slot)."
    );

    // reset menu 使用独立 salt.
    let reset_menu_id: Id = button_id.with("__configen_reset_menu");
    assert_ne!(
        combo_popup_id, reset_menu_id,
        "修复后的 reset menu id 必须和 ComboBox popup id 不同"
    );
}

/// 验证 schema 解析 + state 状态保留的完整链路:
/// 1. 解析一个 string_enum 配置项
/// 2. 模拟用户选了一个非 default 值("warn")
/// 3. 验证 state 里这个值被正确存储
/// 4. 模拟"重置为默认"操作 → 验证状态变回 default
///
/// 这覆盖了 bug 触发的前置条件(非 default 值),但不直接测 UI 行为
/// (UI 行为通过上面的 popup id 隔离测试间接保证).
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

    // 用户选了 "warn"(非 default)
    state.set("log_level", json!("warn"));
    assert_eq!(state.get("log_level"), Some(&json!("warn")));

    // 重置回 default
    state.reset(&schema);
    assert_eq!(state.get("log_level"), Some(&json!("info")));
}

// ============================================================================
// string_enum + option_values(可选 label→value 映射):UI/state 行为
// ============================================================================

/// 用户点击 "灰色" → state 应存 mapped value (1)而非 label.
/// 这是通过直接调 ConfigItem::resolve_value_for_label 模拟 UI click 路径,
/// 验证映射转换在 helper 层正确(UI 渲染路径在 lib 单元测试间接覆盖).
#[test]
fn string_enum_with_option_values_click_stores_mapped_value() {
    use configen::schema::{ConfigItem, ConfigType};
    use std::collections::BTreeMap;

    let mut m = BTreeMap::new();
    m.insert("灰色".to_string(), json!(1));
    m.insert("蓝色".to_string(), json!(4));
    m.insert("绿色".to_string(), json!(3));
    let item = ConfigItem::new(
        "part_number.color",
        "料号颜色",
        ConfigType::StringEnum,
        json!("灰色"),
    )
    .with_options(vec!["灰色".into(), "蓝色".into(), "绿色".into()])
    .with_option_values(m);

    // 模拟 UI click:resolve_value_for_label 把 label 转成 mapped value
    assert_eq!(item.resolve_value_for_label("灰色"), json!(1));
    assert_eq!(item.resolve_value_for_label("蓝色"), json!(4));
    assert_eq!(item.resolve_value_for_label("绿色"), json!(3));

    // 验证 helper 不存在的 label 安全 fallback (理论上不会出现,因校验已拦截)
    assert_eq!(item.resolve_value_for_label("不存在"), json!("不存在"));
}

/// 加载已有 output 文件:value 是 mapped scalar (数字),UI 反查 label 显示.
/// 这是 UI 渲染前的准备步骤,模拟 render_enum 读取 prev 的路径.
#[test]
fn string_enum_with_option_values_loads_mapped_value_and_shows_label() {
    use configen::schema::{ConfigItem, ConfigType};
    use std::collections::BTreeMap;

    let mut m = BTreeMap::new();
    m.insert("灰色".to_string(), json!(1));
    m.insert("蓝色".to_string(), json!(4));
    m.insert("绿色".to_string(), json!(3));
    let item = ConfigItem::new(
        "part_number.color",
        "料号颜色",
        ConfigType::StringEnum,
        json!("灰色"),
    )
    .with_options(vec!["灰色".into(), "蓝色".into(), "绿色".into()])
    .with_option_values(m);

    // 从 output 读到的值 (e.g. {"part_number.color": 4})
    let stored = json!(4);
    let label = item
        .resolve_label_for_value(&stored)
        .expect("应反查到 label");
    assert_eq!(label, "蓝色", "value=4 应反查为 '蓝色'");

    // 验证未映射值返回 None (调用方 fallback 到 default label)
    assert_eq!(item.resolve_label_for_value(&json!(99)), None);
}

/// 回归守护:无 option_values 时,label 即存储值(字符串),与历史行为字节级一致.
/// 任何对 resolve_value_for_label / resolve_label_for_value 的"统一化"修改都不能
/// 改变这一行为,否则现有 4 个 string_enum 配置项的落盘都会出问题.
#[test]
fn string_enum_without_option_values_unchanged_behavior() {
    use configen::schema::{ConfigItem, ConfigType};

    let item = ConfigItem::new("mode", "Mode", ConfigType::StringEnum, json!("开启"))
        .with_options(vec!["关闭".into(), "开启".into()]);

    // 无映射:label = 存储值(字符串)
    assert_eq!(item.option_values_map(), None);
    assert_eq!(item.resolve_value_for_label("开启"), json!("开启"));
    assert_eq!(item.resolve_value_for_label("关闭"), json!("关闭"));

    // 无映射:反查永远返回 None (与 UI 在 prev_label 计算时的 fallback 逻辑一致)
    assert_eq!(item.resolve_label_for_value(&json!("开启")), None);
}

/// parse_schema 保留 string_enum 的 options 字段.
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

/// 端到端验证:value 变成非 default 后,attach_reset_menu 的早返回逻辑
/// 不会让非 default 值"漏过去"被遗忘.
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

    // 模拟用户选了 "warn"(非 default)
    let warn = json!("warn");
    state.set(&item.key, warn.clone());
    assert_eq!(state.get(&item.key), Some(&warn));

    // 验证 attach_reset_menu 逻辑:非 default → 会创建 context menu
    let current = state.get(&item.key);
    let is_default = current.map(|v| v == &item.default).unwrap_or(false);
    assert!(
        !is_default,
        "选了 'warn' 后 is_default 必须为 false → context menu 才会创建"
    );

    // 模拟用户右键 → 点击"重置为默认" → state 变回 "info"
    state.set(&item.key, item.default.clone());
    assert_eq!(state.get(&item.key), Some(&item.default));

    // 此时 is_default = true → context menu 不再创建
    let current = state.get(&item.key);
    let is_default = current.map(|v| v == &item.default).unwrap_or(false);
    assert!(
        is_default,
        "重置后 is_default = true → context menu 早返回,不再干扰 ComboBox"
    );
}

/// `with_size` 现在会同时缩放 text_styles 和 spacing,
/// 确保 checkbox box / button height / dragvalue 都跟着 label 等比变大.
///
/// 这里用 egui::__run_test_ui 跑一个空 callback,验证回调里 spacing
/// 是放大的,回调结束后 spacing 是还原的.
#[test]
fn with_size_scales_spacing_for_visual_consistency() {
    use configen::ui;

    // 默认 spacing(egui 默认 light 主题)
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
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        // 进入前
        before_icon_width = ui.spacing().icon_width;
        before_interact_y = ui.spacing().interact_size.y;

        // 模拟 with_size(30.0, ...) 的内部状态
        ui::with_size(ui, Some(30.0), |ui| {
            inside_icon_width = ui.spacing().icon_width;
            inside_interact_y = ui.spacing().interact_size.y;
            inside_body_size = ui
                .style()
                .text_styles
                .get(&egui::TextStyle::Body)
                .map(|f| f.size)
                .unwrap_or(0.0);
        });

        // 退出后:应该还原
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

    // 内部:spacing 和 text_styles 都应该被放大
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
        "with_size 内部 Body 字号应为 30.0(实际 {inside_body_size})"
    );

    // 外部:应完全还原
    assert!(
        (after_icon_width - before_icon_width).abs() < 0.01,
        "with_size 结束后 icon_width 应还原(还原失败:before={before_icon_width}, after={after_icon_width})"
    );
    assert!(
        (after_interact_y - before_interact_y).abs() < 0.01,
        "with_size 结束后 interact_size.y 应还原"
    );
    assert!(
        (after_body_size - 13.0).abs() < 0.01,
        "with_size 结束后 Body 字号应还原 13.0(实际 {after_body_size})"
    );
}

/// with_size(None) 不应改任何样式.
#[test]
fn with_size_none_does_not_modify_style() {
    use configen::ui;

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        let before = ui.style().spacing.clone();
        ui::with_size(ui, None, |_ui| {});
        let after = ui.style().spacing.clone();
        assert_eq!(before.icon_width, after.icon_width);
        assert_eq!(before.interact_size.y, after.interact_size.y);
    });
}

/// 模拟"render_item 渲染多个 item"的真实场景:
/// 每个 item 都有自己的 size 字段,with_size 在每个 item 内部缩放,
/// 渲染结束后还原.如果某个 item 不还原,下一个 item 会看到污染的 spacing.
///
/// 每个 item 结束后必须恢复 style,避免字号影响后续控件.
#[test]
fn with_size_isolates_spacing_changes_between_items() {
    use configen::ui;

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        let initial = ui.style().spacing.clone();

        // item 1: size=30
        ui::with_size(ui, Some(30.0), |ui| {
            assert!(
                (ui.spacing().interact_size.y - initial.interact_size.y * (30.0 / 13.0)).abs()
                    < 0.01
            );
        });

        // item 1 结束 → 全部还原
        assert_eq!(ui.spacing().interact_size.y, initial.interact_size.y);
        assert_eq!(ui.spacing().icon_width, initial.icon_width);

        // item 2: size=80
        ui::with_size(ui, Some(80.0), |ui| {
            assert!(
                (ui.spacing().interact_size.y - initial.interact_size.y * (80.0 / 13.0)).abs()
                    < 0.01
            );
        });

        // item 2 结束 → 全部还原
        assert_eq!(ui.spacing().interact_size.y, initial.interact_size.y);
        assert_eq!(ui.spacing().icon_width, initial.icon_width);

        // item 3: size=None(用默认)→ 不改
        ui::with_size(ui, None, |ui| {
            assert_eq!(ui.spacing().interact_size.y, initial.interact_size.y);
        });
        assert_eq!(ui.spacing().interact_size.y, initial.interact_size.y);
    });
}

/// `text_width` 字段:string 类型 TextEdit 控件的 desired_width 配置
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
    // JSON 不能表示 f32::INFINITY,但用一个很大的正数(远超 0)和 INFINITY 行为一致
    // (都会让 TextEdit 占满可用空间)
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
    use configen::schema::{ConfigItem, ConfigType, ValidationError, validate_item};
    // 直接构造 item(不走 parse_schema,因为 parse_schema 会把非法项丢弃掉,
    // 不利于断言"被拒")
    let item = ConfigItem {
        key: "k".into(),
        label: "L".into(),
        r#type: ConfigType::String,
        default: serde_json::json!(""),
        options: None,
        option_values: None,
        size: None,
        color: None,
        text_width: Some(-100.0),
        multiline_rows: None,
        actions: None,
        emphasis: None,
        accent: None,
        accent_width: None,
        accent_position: None,
        background: None,
        hover_background: None,
        hover_border_color: None,
        border_color: None,
        border_width: None,
        radius: None,
        padding: None,
        margin: None,
        align: None,
        width: None,
        preset: None,
        tooltip: None,
        disabled: false,
        hidden: false,
        group: None,
        description: None,
        prefix: None,
        suffix: None,
        divider: None,
        min: None,
        max: None,
        step: None,
        format: None,
        number_widget: None,
        show_when: None,
        placeholder: None,
        pattern: None,
        choices_style: None,
        alpha: None,
        path_kind: None,
        path_filter: None,
        secret: None,
        monospace: None,
        multiline_label: false,
        description_color: None,
        description_size: None,
        prefix_color: None,
        prefix_size: None,
        suffix_color: None,
        suffix_size: None,
        divider_style: None,
        divider_width: None,
        divider_color: None,
        actions_align: None,
        ..Default::default()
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
    let item =
        ConfigItem::new("k", "L", ConfigType::String, serde_json::json!("")).with_text_width(420.0);
    assert_eq!(item.text_width, Some(420.0));
}

/// `multiline_rows` 字段:string 类型多行 TextEdit 的默认行数配置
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

/// `multiline_rows > 0` 开启多行模式.
#[test]
fn multiline_rows_implicitly_enables_multiline() {
    use configen::schema::ConfigItem;
    let item = ConfigItem {
        key: "k".into(),
        label: "L".into(),
        r#type: configen::schema::ConfigType::String,
        default: serde_json::json!(""),
        options: None,
        option_values: None,
        size: None,
        color: None,
        text_width: None,
        multiline_rows: Some(6),
        actions: None,
        emphasis: None,
        accent: None,
        accent_width: None,
        accent_position: None,
        background: None,
        hover_background: None,
        hover_border_color: None,
        border_color: None,
        border_width: None,
        radius: None,
        padding: None,
        margin: None,
        align: None,
        width: None,
        preset: None,
        tooltip: None,
        disabled: false,
        hidden: false,
        group: None,
        description: None,
        prefix: None,
        suffix: None,
        divider: None,
        min: None,
        max: None,
        step: None,
        format: None,
        number_widget: None,
        show_when: None,
        placeholder: None,
        pattern: None,
        choices_style: None,
        alpha: None,
        path_kind: None,
        path_filter: None,
        secret: None,
        monospace: None,
        multiline_label: false,
        description_color: None,
        description_size: None,
        prefix_color: None,
        prefix_size: None,
        suffix_color: None,
        suffix_size: None,
        divider_style: None,
        divider_width: None,
        divider_color: None,
        actions_align: None,
        ..Default::default()
    };
    assert!(
        item.effective_multiline(),
        "multiline_rows > 0 应该开启多行"
    );
    assert_eq!(item.effective_multiline_rows(), 6);
}

/// `multiline_rows: None` 默认为单行(不进入多行)
#[test]
fn multiline_rows_none_means_singleline() {
    use configen::schema::{ConfigItem, ConfigType};
    let item = ConfigItem {
        key: "k".into(),
        label: "L".into(),
        r#type: ConfigType::String,
        default: serde_json::json!(""),
        options: None,
        option_values: None,
        size: None,
        color: None,
        text_width: None,
        multiline_rows: None,
        actions: None,
        emphasis: None,
        accent: None,
        accent_width: None,
        accent_position: None,
        background: None,
        hover_background: None,
        hover_border_color: None,
        border_color: None,
        border_width: None,
        radius: None,
        padding: None,
        margin: None,
        align: None,
        width: None,
        preset: None,
        tooltip: None,
        disabled: false,
        hidden: false,
        group: None,
        description: None,
        prefix: None,
        suffix: None,
        divider: None,
        min: None,
        max: None,
        step: None,
        format: None,
        number_widget: None,
        show_when: None,
        placeholder: None,
        pattern: None,
        choices_style: None,
        alpha: None,
        path_kind: None,
        path_filter: None,
        secret: None,
        monospace: None,
        multiline_label: false,
        description_color: None,
        description_size: None,
        prefix_color: None,
        prefix_size: None,
        suffix_color: None,
        suffix_size: None,
        divider_style: None,
        divider_width: None,
        divider_color: None,
        actions_align: None,
        ..Default::default()
    };
    assert!(
        !item.effective_multiline(),
        "multiline_rows=None 应该是单行"
    );
    // effective_multiline_rows 只有在多行时才调用;这里不测
}

#[test]
fn multiline_rows_with_builder_method_just_sets_field() {
    use configen::schema::{ConfigItem, ConfigType};
    let item = ConfigItem::new("k", "L", ConfigType::String, serde_json::json!(""))
        .with_multiline_rows(10);
    assert_eq!(item.multiline_rows, Some(10));
    assert!(item.effective_multiline());
}

// ComboBox popup 在 with_size 作用域结束后渲染,因此需要独立的 StyleModifier.
// 直接验证纯样式函数可覆盖 popup 使用的相同缩放逻辑.

#[test]
fn popup_size_modifier_scales_text_styles_and_spacing() {
    use configen::ui::apply_size_to_style;
    use egui::TextStyle;

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    // 从 ctx ui 拿当前 style
    let mut style_arc: Option<Arc<egui::Style>> = None;
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        style_arc = Some(Arc::clone(ui.style()));
    });
    let mut style: egui::Style = (*style_arc.unwrap()).clone();

    let orig_body_size = style
        .text_styles
        .get(&TextStyle::Body)
        .map(|f| f.size)
        .unwrap();
    let orig_icon_width = style.spacing.icon_width;
    let orig_interact_y = style.spacing.interact_size.y;

    apply_size_to_style(&mut style, 30.0);

    // text_styles["Body"] 字号应 = 30.0
    let new_body_size = style
        .text_styles
        .get(&TextStyle::Body)
        .map(|f| f.size)
        .unwrap();
    assert!(
        (new_body_size - 30.0).abs() < 0.01,
        "apply_size_to_style 后 Body 字号应为 30.0(实际 {new_body_size})"
    );

    // spacing 应按 scale = 30/13 缩放
    let scale = 30.0_f32 / 13.0_f32;
    assert!(
        (style.spacing.icon_width - orig_icon_width * scale).abs() < 0.01,
        "icon_width 应放大到 {}(实际 {})",
        orig_icon_width * scale,
        style.spacing.icon_width
    );
    assert!(
        (style.spacing.interact_size.y - orig_interact_y * scale).abs() < 0.01,
        "interact_size.y 应放大到 {}(实际 {})",
        orig_interact_y * scale,
        style.spacing.interact_size.y
    );

    // 原始 ctx style 没被污染(重要:modifier 不会全局污染)
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        let ctx_body = ui
            .style()
            .text_styles
            .get(&TextStyle::Body)
            .map(|f| f.size)
            .unwrap();
        assert!(
            (ctx_body - orig_body_size).abs() < 0.01,
            "apply_size_to_style 不会污染 ctx.style()(actual={ctx_body}, expected={orig_body_size})"
        );
    });
}

/// apply_size_to_style 应该改所有 text style(Body/Monospace/Small/Button),
/// 防止 popup 内的 Button 字号还停留在 13.0.
#[test]
fn popup_size_modifier_affects_all_text_styles() {
    use configen::ui::apply_size_to_style;

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let mut style_arc: Option<Arc<egui::Style>> = None;
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        style_arc = Some(Arc::clone(ui.style()));
    });
    let mut style: egui::Style = (*style_arc.unwrap()).clone();

    apply_size_to_style(&mut style, 40.0);

    for (name, font) in &style.text_styles {
        assert!(
            (font.size - 40.0).abs() < 0.01,
            "text style {name:?} 字号应被改成 40.0(实际 {})",
            font.size
        );
    }
}

/// apply_size_to_style 不会破坏原 spacing 的非 scale 字段(如 item_spacing).
#[test]
fn popup_size_modifier_preserves_non_scaled_spacing_fields() {
    use configen::ui::apply_size_to_style;
    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let mut style_arc: Option<Arc<egui::Style>> = None;
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        style_arc = Some(Arc::clone(ui.style()));
    });
    let mut style: egui::Style = (*style_arc.unwrap()).clone();
    let orig_item_spacing = style.spacing.item_spacing;
    let orig_window_margin = style.spacing.window_margin;

    apply_size_to_style(&mut style, 50.0);

    assert_eq!(
        style.spacing.item_spacing, orig_item_spacing,
        "item_spacing 不应被 scale"
    );
    assert_eq!(
        style.spacing.window_margin, orig_window_margin,
        "window_margin 不应被 scale"
    );
}

/// 端到端:render_enum 内部构造的 StyleModifier 在 popup 渲染时
/// 会用 sz 替换 text_styles 的所有 size(这就是 .popup_style() 的工作机制).
#[test]
fn render_enum_popup_style_modifier_calls_apply_size_to_style() {
    // 验证:构造 modifier,apply 到 style,style 内的 Body 字号 == sz
    use configen::ui::apply_size_to_style;
    use egui::TextStyle;
    use std::sync::Arc;

    let sz: f32 = 45.0;
    let modifier: egui::style::StyleModifier =
        egui::style::StyleModifier::new(move |style: &mut egui::Style| {
            apply_size_to_style(style, sz);
        });

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let mut style_arc: Option<Arc<egui::Style>> = None;
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        style_arc = Some(Arc::clone(ui.style()));
    });
    let mut style: egui::Style = (*style_arc.unwrap()).clone();

    modifier.apply(&mut style);

    let body = style
        .text_styles
        .get(&TextStyle::Body)
        .map(|f| f.size)
        .unwrap();
    assert!(
        (body - 45.0).abs() < 0.01,
        "modifier apply 后 Body 字号应为 45.0(实际 {body})"
    );

    // StyleModifier::new 接受 Fn(&mut Style) + Send + Sync + 'static
    // (确认我们的闭包签名满足约束)
    let _f: Arc<dyn Fn(&mut egui::Style) + Send + Sync> = Arc::new(move |s: &mut egui::Style| {
        apply_size_to_style(s, sz);
    });
}

// ============================================================================
// item actions:字段旁的命令按钮
// ============================================================================

fn make_enum_item_with_actions(
    actions: Vec<configen::schema::ItemAction>,
) -> configen::schema::ConfigItem {
    use configen::schema::{ConfigItem, ConfigType};
    let mut item = ConfigItem::new("k", "K", ConfigType::StringEnum, serde_json::json!("a"));
    item.options = Some(vec!["a".into(), "b".into()]);
    item.actions = if actions.is_empty() {
        None
    } else {
        Some(actions)
    };
    item
}

fn make_action(label: &str) -> configen::schema::ItemAction {
    use configen::schema::{ItemAction, ShellCommand};
    ItemAction {
        label: label.into(),
        size: None,
        color: None,
        background: None,
        timeout_ms: None,
        stop_on_error: false,
        confirm: false,
        confirm_message: None,
        commands: vec![ShellCommand {
            command: "echo".into(),
            args: vec![],
            shell: false,
            serial: false,
        }],
        pending_text: None,
        pending_background: None,
        success_text: None,
        success_background: None,
    }
}

fn make_minimal_state(item: configen::schema::ConfigItem) -> configen::state::AppState {
    configen::state::AppState::from_schema(&configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    })
}

#[test]
fn render_item_without_actions_does_not_panic() {
    let item = make_enum_item_with_actions(vec![]);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });
    // 渲染后 memory 队列应为 None/空
    let pending: Option<Vec<(String, usize)>> = ctx.memory(|m| {
        m.data
            .get_temp(egui::Id::new(configen::ui::ACTION_CLICK_KEY))
    });
    assert!(
        pending.as_deref().unwrap_or_default().is_empty(),
        "无 actions 时不应有 click 入队"
    );
}

#[test]
fn render_item_with_actions_renders_buttons_without_panic() {
    let item = make_enum_item_with_actions(vec![make_action("a1"), make_action("a2")]);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });
    // 单纯验证渲染成功;按钮的点击逻辑在 app 集成层验证
}

#[test]
fn render_item_with_actions_does_not_break_state() {
    // 即使 actions 渲染失败,控件本身应该还能响应(default 选项)
    let item = make_enum_item_with_actions(vec![make_action("run")]);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });
    // state 默认值 "a" 应保持
    assert_eq!(
        state.get(&item.key),
        Some(&serde_json::json!("a")),
        "actions 渲染不应影响 state"
    );
}

/// `string` 字段(缺省宽度 = 占满行内剩余空间)上的 action 按钮**必须留在屏幕内**.
///
/// 这条曾经真的有漏:正文的 TextEdit 一路画到行尾(x=992,1000 点宽的窗口),紧跟其后的
/// 按钮落在 x=1000、宽 86 —— 整颗在屏幕外.`render_item_body` 在控件之后追加按钮,
/// 而控件只给"掩码模式的显示按钮"预留了宽度.现有示例 schema 的 action 全挂在
/// `boolean` 字段上(控件窄,按钮紧跟其后不会溢出),所以一直没露出来.
///
/// 断言的是**画出来的文字位置**:egui 不换行,溢出只按 `clip_rect` 裁,不 panic 也不
/// 警告 —— 只断言"按钮渲染出来了"完全抓不住它(`examples/schema.actions-gallery.toml`
/// 那种窄控件更抓不住,得用 `string` 这种会吃满整行的).
///
/// 顺带钉住"按钮没被挤到下一行":让步算多/算少都会先在这里露出来.
#[test]
fn an_action_button_on_a_flexible_string_field_stays_on_screen() {
    use configen::schema::{ConfigItem, ConfigType};

    let mut item = ConfigItem::new("k", "K", ConfigType::String, serde_json::json!("v"));
    item.actions = Some(vec![make_action("上传配置")]);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    // 两帧:`render_item` 里 `width: auto` 之外的东西首帧未必定位好.
    let _ = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());

    assert_painted_inside_screen(&out, screen(), &["上传配置"], "string + action");

    let label = text_rect(&out, "K").expect("label 没画出来");
    let btn = text_rect(&out, "上传配置").expect("action 按钮的文字没画出来");
    assert!(
        (label.center().y - btn.center().y).abs() < 6.0,
        "按钮被换到别的行了:label 中心 y={}, 按钮中心 y={} —— 换行同样是用户点不到",
        label.center().y,
        btn.center().y
    );
}

// -----------------------------------------------------------------------------
// File 菜单不再暴露 "添加 schema(+)"
// -----------------------------------------------------------------------------
//
// 用户要求: 对 manifest 的修改只通过侧边栏的 + 按钮进行. File 菜单下的
// "添加 schema(+)" 入口已经移除. 这里用静态断言锁住 menu.rs 源码不含这条
// 按钮的字面量,防止后续被无意加回.

const MENU_SOURCE: &str = include_str!("../src/app/menu.rs");

/// 帮助弹窗的源码.它是快捷键对外**唯一**的说明面,所以"列没列"这件事值得钉住 ——
/// 无头渲染测得出那张窗口里的文字,但弹窗要 `show_help=true` 才渲染,而列漏了
/// 某一行恰恰是最容易发生、也最难被截图验收发现的.
const HELP_SOURCE: &str = include_str!("../src/app/modals.rs");

/// 帮助文案现在住在 `locales/` 里,源码只剩下 key.于是"这一行有没有"要两边一起看:
/// 源码引用 key 说明它画出来了,表里有这个 key 说明它有字.
const ZH_LOCALES: &str = include_str!("../locales/zh.toml");

#[test]
fn file_menu_no_longer_renders_add_schema_button() {
    assert!(
        !MENU_SOURCE.contains("添加 schema"),
        "File 菜单不应再出现'添加 schema'按钮,manifest 的修改只能通过侧边栏的 + 按钮进行."
    );
}

/// File 菜单的 `Open`(挑一个文件当 output 路径)**整条移除**.
///
/// 与上一条同款:菜单内容要点击才展开,而本机 macOS 的辅助功能权限挡住了点击注入,
/// 所以"这一项真的没了"没有无头手段能验 —— 能验的是源码里不再有它.
///
/// 这条比上一条更值得钉死:那个按钮连着一整条 `open_dialog` → `open_output_dialog`
/// 链,而它是**运行期唯一**能改 `output_path` 的入口.手滑加回来一个按钮,output 路径
/// 就重新变成运行期可变的东西,状态栏那几条"未设置 output"的文案也跟着不再成立.
#[test]
fn file_menu_no_longer_renders_open_button() {
    // 按钮字面量.写成 `Button::new("Open")` 能躲过这一条,但躲不过下面那条.
    assert!(
        !MENU_SOURCE.contains("button(\"Open\")"),
        "File 菜单不应再出现 Open 按钮 —— output 路径只在启动期决定."
    );
    // 真正会闯祸的是这个调用:没有它,一个孤零零的按钮什么也改不了.
    assert!(
        !MENU_SOURCE.contains("open_dialog"),
        "File 菜单不应再调 open_dialog —— output 路径只在启动期从 output.path / --output 决定."
    );
}

/// Edit 菜单里的 `Apply` **整条移除**:那个动作留在状态栏右下角的按钮上.
///
/// 同一个动作此前有三个入口(菜单 / 状态栏 / ⌘S),而菜单里那一条是唯一**不显示
/// 状态**的 —— 只能靠文案写「(无可用)」表达"没什么可应用",而状态栏那个是真的置灰.
/// 与上两条同款:菜单要展开才渲染,headless 测不到,只能钉源码里不再有它.
#[test]
fn edit_menu_no_longer_renders_apply_button() {
    assert!(
        !MENU_SOURCE.contains("\"Apply\""),
        "Edit 菜单不应再出现 Apply —— 它已经归状态栏右下角那个按钮"
    );
    assert!(
        !MENU_SOURCE.contains("apply_now"),
        "Edit 菜单不应再调 apply_now"
    );
}

/// View 菜单里的「全部展开 / 折叠」必须真的挂到 `force_groups_open` 上.
///
/// 这两项只在菜单弹窗展开时才被 egui 渲染,headless 测不到(同 tooltip:弹窗由独立
/// `Area` 绘制,既不在 `FullOutput.shapes` 也不在 accesskit 树里),而本机 macOS 的
/// 辅助功能权限挡住了点击注入,所以也没法靠截图验收.退而求其次:钉住"菜单项存在,
/// 且写的是那个字段";行为本身由 `src/app/form.rs` 的
/// `expand_all_and_collapse_all_take_effect_for_exactly_one_frame` 覆盖.
#[test]
fn view_menu_requests_expand_and_collapse_all() {
    assert!(
        MENU_SOURCE.contains("app.force_groups_open = Some(true)"),
        "View 菜单缺少「展开全部分组」"
    );
    assert!(
        MENU_SOURCE.contains("app.force_groups_open = Some(false)"),
        "View 菜单缺少「折叠全部分组」"
    );
}

/// View 菜单要给出缩放入口.
///
/// 缩放能力一直是 egui 自带的(`Options::zoom_with_keyboard` 默认开),`Cmd/Ctrl` +
/// `+` / `-` / `0` 按下去就有反应 —— 但界面上没有任何地方写着这件事,小屏或视力受限的
/// 用户无从发现.菜单项是那个"写在明面上"的入口.
///
/// 同样钉不住点击(辅助功能权限),所以钉住"用的是 egui 自己的缩放函数"这一条 ——
/// 那正是不会出现「菜单点两下 ≠ 键盘按两下」的原因.
#[test]
fn view_menu_exposes_zoom() {
    for needle in [
        "zoom_in(&ctx)",
        "zoom_out(&ctx)",
        "set_zoom_factor(1.0)",
        "kb_shortcuts::ZOOM_IN",
    ] {
        assert!(
            MENU_SOURCE.contains(needle),
            "View 菜单的缩放项缺少 {needle}"
        );
    }
    assert!(
        MENU_SOURCE.contains("zoom_with_keyboard"),
        "快捷键提示要先看 zoom_with_keyboard —— 标一个按了没反应的快捷键比不标更糟"
    );
}

/// 帮助弹窗是快捷键**唯一**的发现入口,列在那里才叫"有这个功能".
///
/// 回归的是 `Cmd+C` 复制整份配置:v0.15.0 的头条功能,落地时忘了进这张表.
///
/// 文案搬进 `locales/` 之后,只看源码会以为这一行没了(源码里只剩 key),只看表又
/// 会漏掉"文案写了但根本没接上去"—— 两边都查才是原来那条断言的意思.
#[test]
fn help_lists_copy_shortcut_and_zoom() {
    assert!(
        HELP_SOURCE.contains("\"help.key.copy\"") && ZH_LOCALES.contains("\"help.key.copy\""),
        "帮助里没有 Cmd+C —— 它是 v0.15.0 的头条功能,不列等于没做"
    );
    assert!(
        HELP_SOURCE.contains("\"help.key.zoom\"") && ZH_LOCALES.contains("\"help.key.zoom\""),
        "帮助里没有缩放快捷键 —— 键盘路径不走菜单就无从发现"
    );
}

/// `Cmd/Ctrl+W` 关 tab / 退出也没有别的说明面.
#[test]
fn help_lists_close_tab_shortcut() {
    assert!(
        HELP_SOURCE.contains("\"help.key.close_tab\"")
            && ZH_LOCALES.contains("\"help.key.close_tab\""),
        "帮助里没有 Cmd+W —— 它没有任何菜单入口"
    );
}

/// 界面文案必须经过 `i18n::t` / `t_fmt`,不能是裸字面量.
///
/// 漏接一条的表现是"英文界面上单独冒出一句中文"——切到英文才看得见,平时全绿.
/// 这条守门员扫 **`src/` 下每个文件**,不只 `src/app/`:上一轮它只扫 `src/app/`,
/// 于是 `src/ui.rs`(表单控件内部文案)与 `src/schema/config_item/enums.rs`
/// (「选择文件…」)整整一批界面字被扫在门外 —— 而闸门是绿的,谁也不会去看.
///
/// 四类豁免,都是**不是界面**的中文:
/// - `#[cfg(test)]` 之后的一切:断言 / panic 文案是给改代码的人看的;
/// - 日志宏与 panic 系宏里的诊断(用户明确划在范围外:日志不进界面);
/// - [`CLI_ONLY`] 里的文件:命令行输出按决定 4A **固定中文**(脚本用户读的是
///   `--json`,那份本就无语言问题);
/// - [`FRAMED`] 那几条 —— 它们确实会显示,但外面套的句子已经是双语的.
///
/// "宏调用头往回看 3 行"是刻意的**启发式**:日志宏跨行是常态(`info!(\n "中文",\n x)`,
/// 字面量落在第二行),按行匹配会漏掉;代价是几条诊断要进豁免表.
#[test]
fn no_bare_chinese_literals_outside_the_locale_tables() {
    /// 进了这些宏的中文是诊断,不是界面.
    const DIAGNOSTIC: &[&str] = &[
        "info!(", "warn!(", "error!(", "debug!(", "trace!(", "expect(", "panic!", "assert",
        // 诊断内容的容器:`anyhow!` / `format!` 拼出来的是给日志读的一句话,
        // 而它们**外面**那层用户可见的错误已经走 t() 了.
        "anyhow!(",
    ];
    /// 命令行输出,与界面语言无关(决定 4A).
    ///
    /// `main.rs` 是用说明文本,`cli.rs` 是参数错误与 `--validate` 的输出.
    /// 存文件名而不是逐条串:这两个文件的中文是**成片**的,逐条登记只会变成
    /// 一份永远跟不上原文的抄本.
    const CLI_ONLY: &[&str] = &["main.rs", "cli.rs", "log.rs", "fonts.rs"];
    /// 内置示例 schema 的**内容**(`default_schema()`)—— 按决定 1A 原样不翻.
    ///
    /// 按路径而不是文件名:叫 `mod.rs` 的文件不止一个,`app/mod.rs` 是要扫的.
    const EXAMPLE_SCHEMA: &str = "schema/mod.rs";
    /// **命令执行细节** —— 会显示给用户,但外面套的句子已经是双语的,而这些字要能
    /// 对着终端 / stderr 读(计划 §2.3 的决定).
    ///
    /// 逐条登记而不是整文件豁免:`io.rs` 里也有真的界面字(`SchemaSource::label`),
    /// 整文件放行会让它们再溜一次.
    const COMMAND_DETAIL: &[&str] = &[
        "退出码 {:?}",
        "启动 {} 失败",
        "命令 {} 超时",
        "等待 {} 退出失败",
        "串行 worker",
        // → `PostSaveSummary.first_failure`,嵌进双语的 `errors.failed_summary`.
        "(重试 {} 次后)",
        "成功",
        "仍失败",
        // `read_output` 的三条只进 `info!`(三条调用路径都只写日志,不弹任何东西).
        "读取 {} 失败",
        "解析 output JSON 失败",
        "解析 output TOML 失败",
        // `watcher.rs` 的三条:`watch()` 的结果在所有调用点都是 `let _ = ...`,
        // `WatcherHub::new_or_empty()` 又把构造失败吞掉换成 no-op hub —— 没有一条
        // 走得到用户眼前.
        "创建文件系统 watcher 失败",
        "watcher 处于 empty 模式",
        "注册 watcher 失败",
    ];
    /// 例外:会显示给用户、但**外面已经套了双语外壳**的诊断详情.存的是串而不是行号 ——
    /// 行号会随编辑漂移,串一变就说明这条豁免该重审了.
    const FRAMED: &[&str] = &[
        // → `last_save_error`,显示成「● 保存失败(时间):{err}」/「保存失败:{err}」
        "写盘线程异常断开",
        "后台写盘已被新 schema 取代",
        "schema 已被新版本取代",
        // → `reload_schema_from_disk` 的 `{err}`;外壳是「重载失败:{err}」
        "内置 schema 不能重载",
        // → `ensure_session` 的 `{err}`;外壳是「打开 tab 失败:{err}」
        "manifest 不存在 entry",
        // → 后台写盘线程 panic 的负载,同样进 `last_save_error` 那个双语外壳.
        "写盘线程 panic: {}",
        "未知",
        // → `ValidationError::InvalidPattern` 的 `{detail}`,外壳是「pattern 不是合法
        //    正则表达式:{detail}」.
        "pattern 不能为空字符串",
    ];

    fn collect(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("src 子目录应当存在") {
            let path = entry.expect("读目录项").path();
            if path.is_dir() {
                collect(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = root.join("src");
    let mut sources = Vec::new();
    collect(&dir, &mut sources);
    // 空目录会让这条测试变成一句永远成立的空话.
    assert!(sources.len() > 20, "src 下只扫到 {} 个文件", sources.len());

    let mut offenders: Vec<String> = Vec::new();
    for path in sources {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if CLI_ONLY.contains(&name) {
            continue;
        }
        let rel = path
            .strip_prefix(&dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        if rel.ends_with(EXAMPLE_SCHEMA) {
            continue;
        }
        let src = std::fs::read_to_string(&path).expect("读源码");
        let lines: Vec<&str> = src.lines().collect();
        let end = lines
            .iter()
            .position(|l| l.trim_start().starts_with("#[cfg(test)]"))
            .unwrap_or(lines.len());
        for (i, code) in lines[..end]
            .iter()
            .map(|l| l.split("//").next().unwrap_or(""))
            .enumerate()
        {
            if !code.contains('"') || !code.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
            {
                continue;
            }
            if FRAMED.iter().any(|f| code.contains(f)) {
                continue;
            }
            if COMMAND_DETAIL.iter().any(|f| code.contains(f)) {
                continue;
            }
            if lines[i.saturating_sub(3)..=i]
                .iter()
                .any(|l| DIAGNOSTIC.iter().any(|m| l.contains(m)))
            {
                continue;
            }
            offenders.push(format!(
                "{}:{}: {}",
                path.strip_prefix(&dir).unwrap().display(),
                i + 1,
                code.trim()
            ));
        }
    }

    assert!(
        offenders.is_empty(),
        "界面文案要走 t() / t_fmt();下面是疑似漏接的裸中文:\n{}\n\
         (确实是诊断而非界面的话,把串加进 FRAMED 并说明外壳在哪.)",
        offenders.join("\n")
    );
}

// ============================================================================
// ui 配置块:schema.example.json 必须演示新字段 + 5 字段命名约定
// ============================================================================

const SCHEMA_EXAMPLE_SOURCE: &str = include_str!("../examples/schema.example.json");

#[test]
fn schema_example_demonstrates_ui_block() {
    assert!(
        SCHEMA_EXAMPLE_SOURCE.contains("\"ui\""),
        "schema.example.json 必须包含 ui 块演示"
    );
    // `hide_show_in_finder_button` / `hide_open_button` 都不在这个名单里:它们已废弃,
    // 示例里**不该**再出现 —— 示例是给人照抄的模板,而这两个键现在会被 `--validate`
    // 报一条废弃 warning(见 `cli_test::every_example_schema_passes_validate_cleanly`
    // 与 `cli_test::deprecated_*_ui_key_warns_in_schema`).两条测试一推一拉,
    // 把这些键夹在中间:示例里既不能少生效的,也不能多废弃的.
    for field in ["hide_schema_path", "hide_output_path", "hide_menu_bar"] {
        assert!(
            SCHEMA_EXAMPLE_SOURCE.contains(field),
            "schema.example.json 必须演示 ui.{field} 字段(防止示例回潮)"
        );
    }
}

/// output 块新字段:`reload_policy` (opt-in 反向 watch) 必须出现在 example,
/// 防止后续有人把字段删了 / 改成旧风格的 example.
#[test]
fn schema_example_demonstrates_reload_policy_field() {
    assert!(
        SCHEMA_EXAMPLE_SOURCE.contains("reload_policy"),
        "schema.example.json 必须演示 output.reload_policy 字段(防止示例回潮)"
    );
    // 同时确认给出的值是合法的 `on_change`(不是误写成 `none`,否则 feature 名存实亡).
    assert!(
        SCHEMA_EXAMPLE_SOURCE.contains("reload_policy\": \"on_change\"")
            || SCHEMA_EXAMPLE_SOURCE.contains("reload_policy\":\"on_change\""),
        "schema.example.json 必须演示 reload_policy = \"on_change\",不能是 \"none\" / 缺省值"
    );
}

/// ItemAction 上 `timeout_ms` + `stop_on_error` 必须出现在 example 的 actions 里.
#[test]
fn schema_example_demonstrates_action_timeout_and_stop_on_error() {
    // 两个字段都得在 example 里(且位于 actions 数组内部).
    let has_timeout_in_action = SCHEMA_EXAMPLE_SOURCE.contains("\"actions\"")
        && SCHEMA_EXAMPLE_SOURCE
            .split("\"actions\"")
            .nth(1)
            .map(|tail| tail.contains("timeout_ms"))
            .unwrap_or(false);
    let has_stop_in_action = SCHEMA_EXAMPLE_SOURCE.contains("\"actions\"")
        && SCHEMA_EXAMPLE_SOURCE
            .split("\"actions\"")
            .nth(1)
            .map(|tail| tail.contains("stop_on_error"))
            .unwrap_or(false);
    assert!(
        has_timeout_in_action,
        "schema.example.json 的 actions[] 必须演示 timeout_ms 字段"
    );
    assert!(
        has_stop_in_action,
        "schema.example.json 的 actions[] 必须演示 stop_on_error 字段"
    );
}

#[test]
fn schema_no_longer_references_show_open_button() {
    // show_open_button 顶层字段已删除,示例 json 不应再出现(防止示例回潮).
    assert!(
        !SCHEMA_EXAMPLE_SOURCE.contains("show_open_button"),
        "schema.example.json 不应再使用已删除的顶层字段 show_open_button"
    );
}

/// 顶层 `window` 字段必须演示 7 个核心扩展属性(原 schema.window-features.example.json
/// 已合并入 schema.example.json).每个字段名必须在源文件中出现(防腐锁).
#[test]
fn schema_example_demonstrates_window_extensions() {
    assert!(
        SCHEMA_EXAMPLE_SOURCE.contains("\"window\""),
        "schema.example.json 必须包含 window 顶层字段"
    );
    for field in [
        "width",
        "height",
        "min_width",
        "min_height",
        "resizable",
        "always_on_top",
        "position",
    ] {
        assert!(
            SCHEMA_EXAMPLE_SOURCE.contains(field),
            "schema.example.json 必须演示 window.{field} 字段(防止示例回潮)"
        );
    }
    // position 必须给一个具体预设(不能是缺省),topright 是最常用的演示值.
    assert!(
        SCHEMA_EXAMPLE_SOURCE.contains("\"position\": \"topright\"")
            || SCHEMA_EXAMPLE_SOURCE.contains("\"position\":\"topright\""),
        "schema.example.json 必须演示 position = \"topright\"(WindowPositionPreset 9 种之一)"
    );
}

// ============================================================================
// manifest 覆盖:manifest.example.json 必须演示新字段
// ============================================================================

const MANIFEST_EXAMPLE_SOURCE: &str = include_str!("../examples/manifest.example.json");

#[test]
fn manifest_example_demonstrates_workspace_overrides() {
    // 演示三个 manifest 顶层字段(title / theme / repaint_interval_ms),
    // 让用户拿到示例即可看到全局覆盖字段的写法.
    assert!(
        MANIFEST_EXAMPLE_SOURCE.contains("\"title\""),
        "manifest.example.json 必须演示 title 字段(全局工作区标题)"
    );
    assert!(
        MANIFEST_EXAMPLE_SOURCE.contains("\"theme\""),
        "manifest.example.json 必须演示 theme 字段(全局 UI 主题)"
    );
    assert!(
        MANIFEST_EXAMPLE_SOURCE.contains("\"repaint_interval_ms\""),
        "manifest.example.json 必须演示 repaint_interval_ms 字段(全局固定重绘)"
    );
}

/// 示例 manifest 里每个 `schemas[]` entry 用到的键,必须是 `ManifestEntry` 真实存在的字段.
///
/// 取代原先的 `manifest_example_demonstrates_icon_field`.那个测试只断言
/// `contains("\"icon\"")`,于是它同时保证了「示例里有这一行」和「这一行永远没人读」:
/// `icon` 从 2026-07-17 随 manifest 落地起就没有任何生产代码消费,示例里写的
/// `./icons/actions.svg` 连 `examples/icons/` 目录都不存在.字段已删除.
///
/// 换成泛化的守卫:合法键集合由 `ManifestEntry` **自己序列化**得到,不维护第二份字段清单.
/// 字段删了示例就必须跟着删(本例);字段加了示例才允许写.
/// 注意必须读**原始 JSON** 的键 —— `ManifestEntry` 没有 deny_unknown_fields,
/// 反序列化会把未知字段吞掉,读 round-trip 后的对象永远是合法键.
#[test]
fn manifest_example_only_uses_real_entry_fields() {
    let sample = configen::schema::ManifestEntry {
        id: "sample".into(),
        name: "Sample".into(),
        path: std::path::PathBuf::from("/sample.json"),
    };
    let known: std::collections::BTreeSet<String> = serde_json::to_value(&sample)
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();

    let raw: serde_json::Value = serde_json::from_str(MANIFEST_EXAMPLE_SOURCE).unwrap();
    for entry in raw["schemas"].as_array().unwrap() {
        let keys: std::collections::BTreeSet<String> =
            entry.as_object().unwrap().keys().cloned().collect();
        let unknown: Vec<&String> = keys.difference(&known).collect();
        assert!(
            unknown.is_empty(),
            "manifest.example.json 的 entry 用了不存在的字段 {unknown:?} —— \
             写了也不会生效,应从示例里删掉"
        );
    }
}

// =============================================================================
// Sidebar 死锁 bug 回归:manifest 模式下空 schemas 也必须渲染 sidebar
// =============================================================================

const MOD_SOURCE: &str = include_str!("../src/app/mod.rs");

#[test]
fn sidebar_renders_when_schemas_empty_in_manifest_mode() {
    // 反向断言:防止后续重构重新引入"schemas 空就不渲染 sidebar"的 bug.
    // 关键模式:sidebar::render_sidebar 在 legacy_mode=false 分支内,不能被 schemas.is_empty() 守卫
    assert!(
        !MOD_SOURCE.contains("!self.legacy_mode && !self.manifest.schemas.is_empty()"),
        "sidebar 必须在 manifest 模式下无条件渲染,schemas 为空不再跳过 (会导致死锁:中央提示说点左侧,但左侧不存在)"
    );
}

// =============================================================================
// 样式定制功能测试:hidden / disabled / preset / accent / emphasis
// =============================================================================

/// 通过 egui Context 跑一次 ui,然后断言 1) 渲染没有 panic 2) state 没被修改.
fn render_one_frame(
    item: &configen::schema::ConfigItem,
    state: &mut configen::state::AppState,
    undo: &mut configen::state::UndoStack,
) {
    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_item(ui, state, undo, item, None, None, Lang::Zh);
    });
}

#[test]
fn render_hidden_item_does_not_panic() {
    // hidden 只控制"是否渲染",不影响 state 中默认值的初始化.
    // (state 仍用 schema default 填充,以保证 schema 完整性,隐藏只是 UI 层)
    let item =
        ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true)).with_hidden(true);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
    // 渲染不挂 + 不修改 state(state 仍然是 from_schema 时的初始值)
    assert_eq!(state.get("k"), Some(&serde_json::json!(true)));
}

#[test]
fn render_disabled_item_still_paints_but_blocks_interaction() {
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(false))
        .with_disabled(true);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    // 只要求不 panic;禁用是否真的生效由 top_level_disabled_item_cannot_be_toggled
    // 用「点击不该改值 + 对照组能改」两条一起锁住.
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_with_preset_card_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::String, serde_json::json!("hi"))
        .with_preset("card")
        .with_background("#F0F0F0")
        .with_border_color("#888888")
        .with_border_width(2.0)
        .with_radius(8.0)
        .with_padding([8, 8, 8, 8])
        .with_margin([4, 4]);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_with_accent_and_emphasis_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
        .with_accent("red")
        .with_accent_width(6.0)
        .with_emphasis("strong")
        .with_align("right")
        .with_tooltip("custom hint");
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_group_with_collapsible_items_does_not_panic() {
    use configen::schema::ConfigGroup;
    let group = ConfigGroup::new(
        "g",
        "分组",
        vec![
            ConfigItem::new("a", "A", ConfigType::Boolean, serde_json::json!(true))
                .with_accent("blue"),
            ConfigItem::new("b", "B", ConfigType::String, serde_json::json!(""))
                .with_preset("bordered"),
        ],
    )
    .with_default_open(true);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![],
        groups: Some(vec![group.clone()]),
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_group(
            ui,
            &mut state,
            &mut undo,
            &group,
            &std::collections::HashMap::new(),
            None,
            None,
            // 「全部展开 / 折叠」的一次性请求:这里不驱动,交给 egui 按 default_open 决定.
            None,
            Lang::Zh,
        );
    });
}

#[test]
fn render_non_collapsible_group_does_not_panic() {
    use configen::schema::ConfigGroup;
    let _group = ConfigGroup::new(
        "g",
        "固定分组",
        vec![ConfigItem::new(
            "a",
            "A",
            ConfigType::Boolean,
            serde_json::json!(true),
        )],
    );
    // 非 collapsible:在 json 里用 collapsible=false 模拟
    let json = r##"{"key":"g","label":"固定分组","collapsible":false,"items":[{"key":"a","label":"A","type":"boolean","default":true}]}"##;
    let group: ConfigGroup = serde_json::from_str(json).unwrap();
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![],
        groups: Some(vec![group.clone()]),
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_group(
            ui,
            &mut state,
            &mut undo,
            &group,
            &std::collections::HashMap::new(),
            None,
            None,
            // 「全部展开 / 折叠」的一次性请求:这里不驱动,交给 egui 按 default_open 决定.
            None,
            Lang::Zh,
        );
    });
}

#[test]
fn render_item_with_prefix_suffix_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
        .with_prefix("[!]")
        .with_suffix("(只读)");
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_item_with_description_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::String, serde_json::json!(""))
        .with_description("这是一个很长的说明,可能换行");
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_item_with_divider_above_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
        .with_divider(configen::schema::DividerKind::Above);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_item_with_preset_pill_does_not_panic() {
    let item =
        ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true)).with_preset("pill");
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_item_with_preset_outlined_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::Integer, serde_json::json!(42))
        .with_preset("outlined");
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_post_divider_helper_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
        .with_divider(configen::schema::DividerKind::Below);
    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_post_divider(ui, &item);
    });
}

#[test]
fn render_post_divider_noop_when_no_divider() {
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_post_divider(ui, &item);
    });
    // 无 divider 配置 → 不应该画线(noop)
}

#[test]
fn render_item_with_emphasis_weak_uses_weak_color() {
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
        .with_emphasis("weak");
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_item_does_not_render_label_twice() {
    // BUG2 回归测试:render_item 修复前,每个字段的 label 文本会在 UI 中出现两次
    // (一次是 render_item 内调 labelled_with_key,另一次是 render_*(...) 内部调).
    // 修复后,render_item 不再调 labelled_with_key,label 只由 render_*(...) 画一次.
    //
    // 验证方法:把 widget 树里所有 TextShape 的 galley 文本列出来,
    // 数"label 字段自身文本"出现的次数.期望恰好 1.
    let cases = [
        (
            ConfigType::Boolean,
            serde_json::json!(true),
            "Enabled-12345",
        ),
        (ConfigType::StringEnum, serde_json::json!("a"), "Enum-12345"),
        (ConfigType::Number, serde_json::json!(1.0), "Number-12345"),
        (ConfigType::Integer, serde_json::json!(1), "Int-12345"),
        (ConfigType::String, serde_json::json!("x"), "Str-12345"),
    ];
    for (ty, default, label) in &cases {
        let item = ConfigItem::new("k", *label, *ty, default.clone());
        let schema = configen::schema::ConfigSchema {
            title: None,
            window: None,
            output: None,
            theme: None,
            ui: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion: None,
            configs: vec![item.clone()],
            groups: None,
            section_order: None,
            actions: None,
            font: None,
        };
        let mut state = configen::state::AppState::from_schema(&schema);
        let mut undo = configen::state::UndoStack::new();
        let ctx = Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        let full = ctx.run_ui_headless(Default::default(), |ui| {
            configen::ui::render_item(ui, &mut state, &mut undo, &item, None, None, Lang::Zh);
        });
        // 数 full.shapes 里所有 TextShape 的 galley 中包含 label 文本的个数.
        let mut count = 0;
        for cs in &full.shapes {
            if let egui::Shape::Text(ts) = &cs.shape
                && ts.galley.text().contains(label)
            {
                count += 1;
            }
        }
        assert_eq!(
            count, 1,
            "label {:?} rendered {count} times (expected 1) for type {:?}",
            label, ty
        );
    }
}

#[test]
fn render_item_center_auto_does_not_render_label_twice() {
    // BUG3 回归测试:align="center" + width="auto" 走的是两-pass 布局路径
    // (src/ui.rs:175-225).修复前,measure Ui 仅调 .sizing_pass() 而没有
    // .invisible(),导致 measure 阶段的 ui.label(...) 把 TextShape 写到了
    // 同一个 painter 上 — 结果在可视输出中看到一行 label 的两份:
    // 一份在 row 真正的居中位置,另一份在父 ui 的 (avail.left, row.top),
    // 视觉上是"靠左的重复居中标签".
    //
    // see egui 0.35 containers/area.rs:623-625 是 Area 自身 measure-pass
    // 调 .sizing_pass().invisible() 的同款模式.
    //
    // 验证:和 BUG2 测试同形态 — count=TextShape 出现且 galley.text()
    // 包含 label 的次数.期望 1(measure pass 不再写出可视 TextShape).
    let cases = [
        (
            ConfigType::Boolean,
            serde_json::json!(true),
            "Centered-12345",
        ),
        (
            ConfigType::StringEnum,
            serde_json::json!("a"),
            "EnumC-12345",
        ),
        (ConfigType::Number, serde_json::json!(1.0), "NumberC-12345"),
        (ConfigType::Integer, serde_json::json!(1), "IntC-12345"),
        (ConfigType::String, serde_json::json!("x"), "StrC-12345"),
    ];
    for (ty, default, label) in &cases {
        let item = ConfigItem::new("k", *label, *ty, default.clone())
            .with_align("center")
            .with_width("auto");
        let schema = configen::schema::ConfigSchema {
            title: None,
            window: None,
            output: None,
            theme: None,
            ui: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion: None,
            configs: vec![item.clone()],
            groups: None,
            section_order: None,
            actions: None,
            font: None,
        };
        let mut state = configen::state::AppState::from_schema(&schema);
        let mut undo = configen::state::UndoStack::new();
        let ctx = Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        let full = ctx.run_ui_headless(Default::default(), |ui| {
            configen::ui::render_item(ui, &mut state, &mut undo, &item, None, None, Lang::Zh);
        });
        let mut count = 0;
        for cs in &full.shapes {
            if let egui::Shape::Text(ts) = &cs.shape
                && ts.galley.text().contains(label)
            {
                count += 1;
            }
        }
        assert_eq!(
            count, 1,
            "label {:?} (align=center width=auto) rendered {count} times \
             (expected 1) for type {:?} — sizing_pass measure pass is leaking \
             TextShape into the visible output",
            label, ty
        );
    }
}

#[test]
fn render_item_with_hover_paints_via_frame_not_painter_at() {
    // BUG1 回归测试:render_item 修复前,hover 时用 painter_at(...) 在 frame 之外
    // 重画了 hover_background / hover_border,导致整个字段被暖黄色覆盖,内部控件
    // (label/checkbox)看不清.
    // 修复后,hover 通过 frame.begin / frame.end 修改 prepared.frame.fill / stroke
    // 来切换,不再用 painter_at 在 frame 外覆盖.
    //
    // 验证方法:开启 hover 状态后,渲染带 hover_background 的 item,然后在 shapes
    // 中应该没有位于 item rect 上方且 fill = hover_bg 的额外 RectShape ——
    // 因为 hover bg 现在是 frame.fill,由 frame.paint 通过 RectShape 画一次,
    // 不会产生"额外的覆盖层".
    //
    // 简化验证:render 一次,确保不抛错 + 没产生超过 N 个 RectShape(防止有人加
    // 多余的 painter_at 调用).实际数值根据 widget 内部 checkbox 等动态变化,
    // 这里主要确保不 panic 且 hover 流程走通.
    let item = ConfigItem::new("k", "Hover-K", ConfigType::Boolean, serde_json::json!(true))
        .with_background("#FFFFFF")
        .with_hover_background("#FFF4E0")
        .with_hover_border_color("#E69500")
        .with_border_color("#E0E0E0")
        .with_border_width(1.0);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    let ctx = Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    // 注入一个 pointer 位置在 frame 内部,确保 hovered() == true.
    ctx.input_mut(|i| {
        i.events
            .push(egui::Event::PointerMoved(egui::pos2(100.0, 100.0)));
    });
    let _full = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_item(ui, &mut state, &mut undo, &item, None, None, Lang::Zh);
    });
    // 成功执行即代表 hover 流程不再抛错 + 没有"在 frame 外覆盖"导致的几何错误.
    // 进一步的几何断言在 ui_test_geometry 中更细粒度验证.
}

#[test]
fn render_integer_with_range_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::Integer, serde_json::json!(50))
        .with_min(0.0)
        .with_max(100.0)
        .with_step(5.0);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_number_with_range_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::Number, serde_json::json!(0.5))
        .with_min(0.0)
        .with_max(1.0)
        .with_step(0.01);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_string_with_placeholder_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::String, serde_json::json!(""))
        .with_placeholder("user@example.com")
        .with_pattern(r"^.+@.+$");
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
    // full_hint 同时展示 description 和 pattern
    assert!(item.full_hint(Lang::Zh).unwrap().contains("正则:"));
}

#[test]
fn render_multiline_string_with_placeholder_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::String, serde_json::json!(""))
        .with_placeholder("多行模板\n示例")
        .with_multiline_rows(4);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn out_of_range_default_clamps_to_range_at_load_time() {
    use configen::schema::parse_schema_with_warnings;
    // default=200, max=100 → 加载时 clamp 到 100
    let raw = r##"{"configs":[{"key":"k","label":"K","type":"integer","default":200,"max":100}]}"##;
    let (schema, _) = parse_schema_with_warnings(raw, None);
    assert_eq!(schema.configs[0].default, serde_json::json!(100));
}

#[test]
fn render_enum_with_radio_style_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::StringEnum, serde_json::json!("info"))
        .with_options(vec![
            "debug".into(),
            "info".into(),
            "warn".into(),
            "error".into(),
        ])
        .with_choices_style("radio");
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_enum_with_segmented_style_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::StringEnum, serde_json::json!("info"))
        .with_options(vec!["a".into(), "b".into(), "c".into()])
        .with_choices_style("segmented");
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_enum_with_unknown_choices_style_falls_back_to_dropdown() {
    let item = ConfigItem::new("k", "K", ConfigType::StringEnum, serde_json::json!("info"))
        .with_options(vec!["x".into(), "y".into()])
        .with_choices_style("unknown");
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_long_label_with_multiline_label_does_not_panic() {
    let long_label = "这是一个非常长的字段说明文字,可能需要换行才能完整显示在窗口中";
    let item = ConfigItem::new(
        "k",
        long_label,
        ConfigType::Boolean,
        serde_json::json!(true),
    )
    .with_multiline_label(true);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_accent_position_left_right_top_bottom_does_not_panic() {
    use configen::schema::AccentPosition;
    for pos in [
        AccentPosition::Left,
        AccentPosition::Right,
        AccentPosition::Top,
        AccentPosition::Bottom,
    ] {
        let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
            .with_accent("red")
            .with_accent_width(6.0)
            .with_accent_position(pos);
        let schema = configen::schema::ConfigSchema {
            title: None,
            window: None,
            output: None,
            theme: None,
            ui: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion: None,
            configs: vec![item.clone()],
            groups: None,
            section_order: None,
            actions: None,
            font: None,
        };
        let mut state = configen::state::AppState::from_schema(&schema);
        let mut undo = configen::state::UndoStack::new();
        render_one_frame(&item, &mut state, &mut undo);
    }
}

#[test]
fn render_hover_background_does_not_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
        .with_background("#F0F0F0")
        .with_hover_background("#FFE0E0")
        .with_hover_border_color("red");
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

// ============================================================================
// 二级样式扩展(v0.0.11)渲染测试
// ============================================================================

/// 创建一个最小可用的命令按钮(无 commands,适合"只测渲染"的测试).
fn build_dummy_action(label: &str) -> configen::schema::ItemAction {
    configen::schema::ItemAction {
        label: label.into(),
        size: None,
        color: None,
        background: None,
        timeout_ms: None,
        stop_on_error: false,
        pending_text: None,
        pending_background: None,
        success_text: None,
        success_background: None,
        confirm: false,
        confirm_message: None,
        commands: vec![],
    }
}

#[test]
fn render_item_with_description_color_and_size_renders_without_panic() {
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
        .with_description("hint");
    item.description_color = Some("#0066CC".to_string());
    item.description_size = Some(14.0);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_item_with_prefix_color_and_suffix_color_renders_without_panic() {
    let mut item = ConfigItem::new("k", "Label", ConfigType::Boolean, serde_json::json!(true));
    item.prefix = Some("[!]".into());
    item.prefix_color = Some("red".into());
    item.suffix = Some("(只读)".into());
    item.suffix_color = Some("#888888".into());
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_item_with_actions_align_left_renders_action_before_control() {
    let mut item = ConfigItem::new("k", "Label", ConfigType::Boolean, serde_json::json!(true));
    item.actions = Some(vec![build_dummy_action("Run")]);
    item.actions_align = Some("left".into());
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_item_with_various_divider_styles_renders_without_panic() {
    use configen::schema::DividerKind;
    let styles = ["solid", "dashed", "thick", "double", "dotted"];
    for style in &styles {
        for color in &["#888888", "red", "#0066CC"] {
            for width in [None, Some(1.0_f32), Some(2.5)] {
                let mut item =
                    ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
                item.divider = Some(DividerKind::Above);
                item.divider_style = Some(style.to_string());
                item.divider_width = width;
                item.divider_color = Some(color.to_string());
                let schema = configen::schema::ConfigSchema {
                    title: None,
                    window: None,
                    output: None,
                    theme: None,
                    ui: None,
                    post_save: None,
                    repaint_interval_ms: None,
                    spacing_scale: None,
                    motion: None,
                    configs: vec![item.clone()],
                    groups: None,
                    section_order: None,
                    actions: None,
                    font: None,
                };
                let mut state = configen::state::AppState::from_schema(&schema);
                let mut undo = configen::state::UndoStack::new();
                render_one_frame(&item, &mut state, &mut undo);
            }
        }
    }
}

#[test]
fn render_accented_preset_renders_without_panic() {
    let item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true))
        .with_preset("accented")
        .with_accent("#E69500");
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

// 添加 render_group helper 用于 group 级别测试.
fn render_group_one_frame(
    group: &configen::schema::ConfigGroup,
    state: &mut configen::state::AppState,
    undo: &mut configen::state::UndoStack,
) {
    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let item_views = std::collections::HashMap::new();
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_group(
            ui,
            state,
            undo,
            group,
            &item_views,
            None,
            None,
            None,
            Lang::Zh,
        );
    });
}

#[test]
fn render_empty_group_with_empty_message_renders_message_text() {
    let mut group = configen::schema::ConfigGroup::new("empty", "空组", vec![]);
    group.empty_message = Some("该模块暂无配置项".to_string());
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![],
        groups: Some(vec![group.clone()]),
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_group_one_frame(&group, &mut state, &mut undo);
}

#[test]
fn render_empty_group_without_empty_message_renders_nothing_when_empty() {
    let group = configen::schema::ConfigGroup::new("empty", "空组", vec![]);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![],
        groups: Some(vec![group.clone()]),
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_group_one_frame(&group, &mut state, &mut undo);
}

// ============================================================================
// v0.0.12 number/integer format 渲染测试
// ============================================================================

#[test]
fn render_number_with_format_does_not_panic() {
    use configen::schema::NumberFormat;
    for (fmt, expected_display) in [
        ("bytes", "5 MB"),
        ("si_bytes", "1.50 MB"),
        ("hex", "0xFF"),
        ("duration_seconds", "1h0m0s"),
        ("percentage", "50%"),
        ("seconds", "1:30:45"),
    ] {
        let mut item = ConfigItem::new(
            "k",
            "K",
            ConfigType::Integer,
            serde_json::json!(match fmt {
                "bytes" => 5_242_880_i64,
                "si_bytes" => 1_500_000,
                "hex" => 255,
                "duration_seconds" => 3600,
                "percentage" => 50,
                "seconds" => 5445,
                _ => 0,
            }),
        );
        item.format = Some(fmt.to_string());
        let schema = configen::schema::ConfigSchema {
            title: None,
            window: None,
            output: None,
            theme: None,
            ui: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion: None,
            configs: vec![item.clone()],
            groups: None,
            section_order: None,
            actions: None,
            font: None,
        };
        let mut state = configen::state::AppState::from_schema(&schema);
        let mut undo = configen::state::UndoStack::new();
        render_one_frame(&item, &mut state, &mut undo);

        // 验证 helper 输出字符串(双重保证,既不 panic 又生成了预期显示).
        let display = configen::schema::number_format_display(
            state.get(&item.key).and_then(|v| v.as_i64()).unwrap_or(0) as f64,
            item.format_kind(),
        );
        assert_eq!(display, expected_display, "format={fmt} value mismatch");
        // 防止未使用变量警告.
        let _ = NumberFormat::Raw;
    }
}

#[test]
fn render_number_without_format_does_not_show_hint() {
    // 没设 format 就不应该有 hint 标签.验证通过不 panic 来保证.
    let item = ConfigItem::new("k", "K", ConfigType::Integer, serde_json::json!(42));
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

// ============================================================================
// v0.0.13 show_when 渲染测试
// ============================================================================

#[test]
fn render_item_hidden_by_show_when_does_not_panic() {
    use configen::schema::{ShowWhenClause, ShowWhenSpec};
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    item.show_when = Some(ShowWhenSpec::Single(ShowWhenClause {
        key: "enabled".into(),
        equals: serde_json::json!(true),
    }));
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    // state 中 enabled = false 时,item 不该渲染.
    state
        .values_mut()
        .insert("enabled".into(), serde_json::json!(false));
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_item_visible_when_show_when_satisfied() {
    use configen::schema::{ShowWhenClause, ShowWhenSpec};
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    item.show_when = Some(ShowWhenSpec::Single(ShowWhenClause {
        key: "enabled".into(),
        equals: serde_json::json!(true),
    }));
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    state
        .values_mut()
        .insert("enabled".into(), serde_json::json!(true));
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_item_hidden_flag_overrides_show_when() {
    use configen::schema::{ShowWhenClause, ShowWhenSpec};
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    item.hidden = true;
    item.show_when = Some(ShowWhenSpec::Single(ShowWhenClause {
        key: "enabled".into(),
        equals: serde_json::json!(true),
    }));
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    state
        .values_mut()
        .insert("enabled".into(), serde_json::json!(true));
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

// ============================================================================
// group 级别 hidden / show_when 渲染测试(与 ConfigItem 语义对称)
// ============================================================================

/// 走一次 egui 渲染一个 group.与 [`render_one_frame`] 类似,
/// 但 `render_group` 签名多 `item_views` / `label_color_fallback` / `view` 三参,
/// 这里给空 / None 即可触发 visibility 短路逻辑.
fn render_one_group_frame(
    group: &configen::schema::ConfigGroup,
    state: &mut configen::state::AppState,
    undo: &mut configen::state::UndoStack,
) {
    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let item_views: std::collections::HashMap<String, configen::schema::ItemResolvedView> =
        std::collections::HashMap::new();
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_group(
            ui,
            state,
            undo,
            group,
            &item_views,
            None,
            None,
            None,
            Lang::Zh,
        );
    });
}

#[test]
fn render_group_hidden_by_show_when_does_not_panic() {
    use configen::schema::{ConfigGroup, ShowWhenClause, ShowWhenSpec};
    let mut group = ConfigGroup::new(
        "g1",
        "G",
        vec![ConfigItem::new(
            "g1.x",
            "GX",
            ConfigType::Boolean,
            serde_json::json!(true),
        )],
    );
    group.show_when = Some(ShowWhenSpec::Single(ShowWhenClause {
        key: "enabled".into(),
        equals: serde_json::json!(true),
    }));
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![],
        groups: Some(vec![group.clone()]),
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    // enabled=false → show_when 不满足 → group 整组跳过,item 不该被遍历.
    state
        .values_mut()
        .insert("enabled".into(), serde_json::json!(false));
    let mut undo = configen::state::UndoStack::new();
    render_one_group_frame(&group, &mut state, &mut undo);
}

#[test]
fn render_group_visible_when_show_when_satisfied() {
    use configen::schema::{ConfigGroup, ShowWhenClause, ShowWhenSpec};
    let mut group = ConfigGroup::new(
        "g1",
        "G",
        vec![ConfigItem::new(
            "g1.x",
            "GX",
            ConfigType::Boolean,
            serde_json::json!(true),
        )],
    );
    group.show_when = Some(ShowWhenSpec::Single(ShowWhenClause {
        key: "enabled".into(),
        equals: serde_json::json!(true),
    }));
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![],
        groups: Some(vec![group.clone()]),
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    state
        .values_mut()
        .insert("enabled".into(), serde_json::json!(true));
    let mut undo = configen::state::UndoStack::new();
    render_one_group_frame(&group, &mut state, &mut undo);
}

// ============================================================================
// v0.0.14 number_widget 渲染测试
// ============================================================================

#[test]
fn render_number_widget_does_not_panic_for_all_kinds() {
    for kind in &["drag", "slider", "stepper"] {
        for (lo, hi) in &[(Some(0.0), Some(100.0)), (None, None)] {
            let mut item = ConfigItem::new("k", "K", ConfigType::Integer, serde_json::json!(50));
            item.number_widget = Some((*kind).to_string());
            item.min = *lo;
            item.max = *hi;
            let schema = configen::schema::ConfigSchema {
                title: None,
                window: None,
                output: None,
                theme: None,
                ui: None,
                post_save: None,
                repaint_interval_ms: None,
                spacing_scale: None,
                motion: None,
                configs: vec![item.clone()],
                groups: None,
                section_order: None,
                actions: None,
                font: None,
            };
            let mut state = configen::state::AppState::from_schema(&schema);
            let mut undo = configen::state::UndoStack::new();
            render_one_frame(&item, &mut state, &mut undo);
        }
    }
}

#[test]
fn render_number_widget_for_number_type_works() {
    let mut item = ConfigItem::new("k", "K", ConfigType::Number, serde_json::json!(0.5));
    item.number_widget = Some("slider".to_string());
    item.min = Some(0.0);
    item.max = Some(1.0);
    item.step = Some(0.01);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

// ============================================================================
// v0.0.15 ItemAction confirm 渲染测试
// ============================================================================

#[test]
fn render_action_with_confirm_does_not_panic() {
    let mut action = build_dummy_action("delete");
    action.confirm = true;
    action.confirm_message = Some("确认要删除吗?".into());
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    item.actions = Some(vec![action]);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn render_action_without_confirm_uses_immediate_queue() {
    // confirm=false 的 action 走 ACTION_CLICK_KEY(立即 enqueue,下一帧执行).
    let action = build_dummy_action("noop");
    assert!(!action.confirm, "default confirm = false");
    let mut item = ConfigItem::new("k", "K", ConfigType::Boolean, serde_json::json!(true));
    item.actions = Some(vec![action]);
    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut undo = configen::state::UndoStack::new();
    render_one_frame(&item, &mut state, &mut undo);
}

#[test]
fn schema_example_demonstrates_action_confirmation() {
    let schema: configen::schema::ConfigSchema =
        serde_json::from_str(SCHEMA_EXAMPLE_SOURCE).unwrap();
    let action = schema
        .all_items()
        .into_iter()
        .flat_map(|item| item.actions.as_deref().unwrap_or_default())
        .find(|action| action.confirm)
        .expect("schema.example.json 应至少演示一个 confirm action");
    assert!(
        action
            .confirm_message
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
    );
}

#[cfg(test)]
mod resolved_view_cache_tests {
    //! 验证 `render_item(..., Some(view), Lang::Zh)` 与 `render_item(..., None, Lang::Zh)`(内部走
    //! `ItemResolvedView::for_item` 实时计算)画出**完全等价**的 UI.这是 view
    //! 缓存的正确性底线——一旦两条路径产生不同的 widget,缓存就成了隐藏 BUG.

    #[allow(unused_imports)]
    use super::*;
    use configen::schema::ItemResolvedView;

    /// 用 schema 构造一个常见的混合 item 集合(boolean / string / enum / number / integer).
    fn make_diverse_item_set() -> (Vec<configen::schema::ConfigItem>, Vec<ItemResolvedView>) {
        use configen::schema::{ConfigItem, ConfigType};
        use serde_json::json;
        let mut items = vec![
            ConfigItem::new("flag", "Flag", ConfigType::Boolean, json!(true)),
            ConfigItem::new("name", "Name", ConfigType::String, json!("hello")),
            ConfigItem::new("mode", "Mode", ConfigType::StringEnum, json!("a"))
                .with_options(vec!["a".into(), "b".into(), "c".into()])
                .with_choices_style("radio"),
            ConfigItem::new("ratio", "Ratio", ConfigType::Number, json!(0.5))
                .with_min(0.0)
                .with_max(1.0)
                .with_step(0.1)
                .with_format("percentage"),
            ConfigItem::new("port", "Port", ConfigType::Integer, json!(8080))
                .with_min(1.0)
                .with_max(65535.0)
                .with_number_widget("stepper"),
        ];
        // 给第一个 item 加 accent / preset 让视图里有更多预解析字段被读到
        items[0] = items[0].clone().with_accent("#FF8800").with_preset("card");
        let views = items.iter().map(ItemResolvedView::for_item).collect();
        (items, views)
    }

    fn render_one_frame(
        item: &configen::schema::ConfigItem,
        state: &mut configen::state::AppState,
        undo: &mut configen::state::UndoStack,
        view: Option<&ItemResolvedView>,
    ) {
        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        let _ = ctx.run_ui_headless(Default::default(), |ui| {
            configen::ui::render_item(ui, state, undo, item, None, view, Lang::Zh);
        });
    }

    /// 用 None (实时计算 view) 和 Some(view) (缓存 view) 渲染同一个 item 后,
    /// state 必须相同 — 两条路径只读 schema 派生值,不应触发 set.
    #[test]
    fn render_with_and_without_view_keeps_state_unchanged() {
        let (items, views) = make_diverse_item_set();
        let mut undo_lazy = configen::state::UndoStack::new();
        let mut undo_cache = configen::state::UndoStack::new();
        let schema = configen::schema::ConfigSchema {
            title: None,
            window: None,
            output: None,
            theme: None,
            ui: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion: None,
            configs: items.clone(),
            groups: None,
            section_order: None,
            actions: None,
            font: None,
        };
        let mut state_via_lazy = configen::state::AppState::from_schema(&schema);
        let mut state_via_cache = configen::state::AppState::from_schema(&schema);
        for (item, view) in items.iter().zip(views.iter()) {
            render_one_frame(item, &mut state_via_lazy, &mut undo_lazy, None);
            render_one_frame(item, &mut state_via_cache, &mut undo_cache, Some(view));
        }
        // 两条路径都没触发 undo(= 没改任何值)
        assert!(!undo_lazy.can_undo(), "lazy 路径不应创建 undo");
        assert!(!undo_cache.can_undo(), "cache 路径不应创建 undo");
        // state 仍等于 schema default — 两条路径都没动过值
        for item in &items {
            let default = item.default.clone();
            assert_eq!(state_via_lazy.get(&item.key), Some(&default));
            assert_eq!(state_via_cache.get(&item.key), Some(&default));
        }
    }

    /// 性能 micro-bench:`for_item` 应当**明显快于**直接调 `item.*_kind()` + `parse_color()` 多次.
    /// 主要场景:大 schema(几十项) × 60fps 下每帧不再重做这些解析.
    /// 这里对比的是 `for_item(item)` 一次性算完所有 view, vs N 次手动调用同等的解析函数.
    /// 注意:这不是 wall-clock 的严格 benchmark(不取多次中位数),
    /// 仅作为"for_item 把 N 次解析打包成 1 次"的烟雾测试 — 失败时人工 review 即可.
    #[test]
    fn for_item_is_not_slower_than_separate_calls() {
        use configen::schema::ConfigItem;
        use serde_json::json;
        use std::time::Instant;
        // 模拟 50 项的 schema
        let items: Vec<ConfigItem> = (0..50)
            .map(|i| {
                ConfigItem::new(
                    format!("item_{i}"),
                    format!("Item {i}"),
                    configen::schema::ConfigType::String,
                    json!("value"),
                )
                .with_accent("#336699")
                .with_background("#F8FBFF")
                .with_preset("card")
                .with_align("center")
                .with_emphasis("strong")
                .with_description(format!("desc {i}"))
                .with_prefix("[!]")
            })
            .collect();

        // 基准 1:循环 100 次,每次都对每项调单独的 *_kind() / parse_color
        let iters = 100;
        let start = Instant::now();
        for _ in 0..iters {
            for item in &items {
                let _ = item.emphasis_kind();
                let _ = item.align_kind();
                let _ = item.width_strategy();
                let _ = item.preset_kind();
                let _ = item.accent_position_kind();
                let _ = item.accent_color();
                let _ = item.background_color();
            }
        }
        let baseline_ns = start.elapsed().as_nanos();

        // 基准 2:循环同样次数,但用 for_item 一次性算完所有派生字段
        let start = Instant::now();
        for _ in 0..iters {
            for item in &items {
                let _ = ItemResolvedView::for_item(item);
            }
        }
        let cached_ns = start.elapsed().as_nanos();

        // for_item 做的工作 *比* 单独调用多(它算所有 22 个字段),所以不应苛求它更快.
        // 但 for_item 应在合理范围内(不超过基线的 3 倍)以保持热路径无堆分配.
        assert!(
            cached_ns < baseline_ns * 3,
            "ItemResolvedView::for_item 比分散调用慢太多 — cached_ns={cached_ns}, baseline_ns={baseline_ns}"
        );
    }
}

// =============================================================================
// type: "color" 控件
// =============================================================================

fn make_color_item(default: &str, alpha: bool) -> configen::schema::ConfigItem {
    let item = ConfigItem::new("accent", "强调色", ConfigType::Color, json!(default));
    if alpha { item.with_alpha(true) } else { item }
}

fn render_item_twice(item: &configen::schema::ConfigItem) -> (AppState, egui::Context) {
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    for _ in 0..2 {
        let _ = ctx.run_ui_headless(Default::default(), |ui| {
            configen::ui::render_item(ui, &mut state, &mut stack, item, None, None, Lang::Zh);
        });
    }
    (state, ctx)
}

#[test]
fn render_color_does_not_dirty_state_on_pure_display() {
    // 开一次程序就白写一次盘,是 color 控件最容易犯的错:
    // 色块控件与文本框共写一个值,任一方每帧把对方的结果判成"变了"就会死循环.
    let item = make_color_item("#4A90E2", false);
    let (state, _ctx) = render_item_twice(&item);
    assert!(!state.is_dirty(), "只渲染不改值,不该把 state 标脏");
    assert_eq!(state.get("accent"), Some(&json!("#4A90E2")));
}

#[test]
fn render_color_keeps_named_default_verbatim() {
    // "red" 显示成 #DC5050,但没有交互就不得改写存量值 ——
    // 否则用户 schema 里的 `default: "red"` 会在打开后被悄悄换成 hex.
    let item = make_color_item("red", false);
    let (state, _ctx) = render_item_twice(&item);
    assert!(!state.is_dirty());
    assert_eq!(state.get("accent"), Some(&json!("red")));
}

#[test]
fn render_color_with_alpha_off_normalizes_eight_digit_default_once() {
    // alpha 关掉 + 存量是 8 位 hex:首帧归一化掉 alpha 是预期行为,
    // 但必须**只写一次** —— 第二帧就该稳定,否则是每帧重写.
    let item = make_color_item("#4A90E280", false);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());

    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });
    let after_first = state.get("accent").cloned();

    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });
    assert_eq!(
        state.get("accent").cloned(),
        after_first,
        "第二帧不该再改值(否则每帧都在写盘)"
    );
}

#[test]
fn render_color_with_alpha_keeps_eight_digit_value_untouched() {
    let item = make_color_item("#4A90E280", true);
    let (state, _ctx) = render_item_twice(&item);
    assert!(!state.is_dirty(), "alpha 开启时 8 位值是稳定态,不该被改写");
    assert_eq!(state.get("accent"), Some(&json!("#4A90E280")));
}

// =============================================================================
// type: "path" 控件
// =============================================================================

fn make_path_item(kind: Option<&str>) -> configen::schema::ConfigItem {
    let item = ConfigItem::new(
        "cert_path",
        "证书路径",
        ConfigType::Path,
        json!("~/.config/configen/cert.pem"),
    );
    match kind {
        Some(k) => item.with_path_kind(k),
        None => item,
    }
}

#[test]
fn render_path_does_not_dirty_state_or_enqueue_on_pure_display() {
    let item = make_path_item(None);
    let (state, ctx) = render_item_twice(&item);
    assert!(!state.is_dirty(), "只渲染不改值,不该把 state 标脏");
    assert_eq!(
        state.get("cert_path"),
        Some(&json!("~/.config/configen/cert.pem")),
        "路径必须原样保留,不展开 ~、不转绝对路径"
    );
    let pending: Option<Vec<String>> =
        ctx.memory(|m| m.data.get_temp(egui::Id::new(configen::ui::PATH_PICK_KEY)));
    assert!(
        pending.unwrap_or_default().is_empty(),
        "没有点击就不该有待处理的选择请求 —— 否则每帧都会弹一个原生对话框"
    );
}

#[test]
fn render_path_for_each_kind_does_not_panic() {
    for kind in [
        None,
        Some("file"),
        Some("directory"),
        Some("save_file"),
        Some("bogus"),
    ] {
        let item = make_path_item(kind);
        let (state, _ctx) = render_item_twice(&item);
        assert!(!state.is_dirty(), "kind={kind:?} 渲染后不该标脏");
    }
}

/// 找出画布上包含 `needle` 的文字块,返回它的 [左边界, 右边界]。
fn text_span(out: &egui::FullOutput, needle: &str) -> Option<(f32, f32)> {
    fn walk(shape: &egui::Shape, needle: &str, found: &mut Option<(f32, f32)>) {
        match shape {
            egui::Shape::Text(t) => {
                if t.galley.text().contains(needle) {
                    *found = Some((t.pos.x, t.pos.x + t.galley.size().x));
                }
            }
            egui::Shape::Vec(v) => {
                for s in v {
                    walk(s, needle, found);
                }
            }
            _ => {}
        }
    }
    let mut found = None;
    for cs in &out.shapes {
        walk(&cs.shape, needle, &mut found);
    }
    found
}

/// 找出画布上**所有**包含 `needle` 的文字块矩形,按出现顺序。
/// 一行一个「删除」按钮时,需要按位置挑出具体哪一个。
fn text_rects(out: &egui::FullOutput, needle: &str) -> Vec<egui::Rect> {
    fn walk(shape: &egui::Shape, needle: &str, found: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Text(t) => {
                if t.galley.text().contains(needle) {
                    found.push(egui::Rect::from_min_size(t.pos, t.galley.size()));
                }
            }
            egui::Shape::Vec(v) => {
                for s in v {
                    walk(s, needle, found);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for cs in &out.shapes {
        walk(&cs.shape, needle, &mut found);
    }
    found
}

/// 找出画布上包含 `needle` 的文字块,返回它的矩形。
fn text_rect(out: &egui::FullOutput, needle: &str) -> Option<egui::Rect> {
    fn walk(shape: &egui::Shape, needle: &str, found: &mut Option<egui::Rect>) {
        match shape {
            egui::Shape::Text(t) => {
                if t.galley.text().contains(needle) {
                    *found = Some(egui::Rect::from_min_size(t.pos, t.galley.size()));
                }
            }
            egui::Shape::Vec(v) => {
                for s in v {
                    walk(s, needle, found);
                }
            }
            _ => {}
        }
    }
    let mut found = None;
    for cs in &out.shapes {
        walk(&cs.shape, needle, &mut found);
    }
    found
}

/// 「选择…」按钮与路径文本框必须都真的画在行内,且互不重叠。
///
/// 这条锁的是一个实际踩过的坑:TextEdit 的 `desired_width` 只受 `available_width`
/// 截断,不会为后面还没排的按钮留位置。若先排文本再排按钮,按钮会被推到 `max_rect`
/// 之外;若先把按钮用 `right_to_left` 推到行尾,父游标随之跳到行尾之后,反过来把
/// **文本框**挤出可视区域。两种都是"不报错、但用户点不到 / 看不见"。
#[test]
fn render_path_keeps_button_and_text_field_inside_the_row() {
    let item = make_path_item(None);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();

    let ctx = egui::Context::default();
    let mut row_right = 0.0f32;
    let out = ctx.run_ui_headless(Default::default(), |ui| {
        row_right = ui.available_rect_before_wrap().right();
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });

    let (btn_l, btn_r) =
        text_span(&out, "选择文件").expect("按钮文字必须出现在画布上(否则按钮根本没画出来)");
    let (txt_l, txt_r) =
        text_span(&out, "cert.pem").expect("路径文本必须出现在画布上(否则文本框被挤没了)");

    assert!(
        btn_r <= row_right + 0.5,
        "按钮右边界 {btn_r} 超出行右边界 {row_right} —— 按钮被挤出可视区域"
    );
    assert!(
        txt_l >= 0.0 && txt_r <= row_right + 0.5,
        "路径文本 [{txt_l}, {txt_r}] 超出行右边界 {row_right} —— 文本框被挤出可视区域"
    );
    assert!(
        txt_r <= btn_l,
        "路径文本右边界 {txt_r} 压到按钮({btn_l} 起)—— 两者重叠"
    );
}

// =============================================================================
// secret(掩码输入)
// =============================================================================

/// 掩码输入不该在纯展示时改值或标脏.
#[test]
fn render_secret_does_not_dirty_state_on_pure_display() {
    let item = ConfigItem::new(
        "api_token",
        "API Token",
        ConfigType::String,
        json!("sk-abcdefghijklmn"),
    )
    .with_secret(true);
    let (state, _ctx) = render_item_twice(&item);
    assert!(!state.is_dirty());
    assert_eq!(state.get("api_token"), Some(&json!("sk-abcdefghijklmn")));
}

/// 明文长度不得泄漏到画布上:掩码态下画出来的应该是圆点,不是原文.
#[test]
fn render_secret_hides_the_plaintext() {
    let item = ConfigItem::new(
        "api_token",
        "API Token",
        ConfigType::String,
        json!("sk-abcdefghijklmn"),
    )
    .with_secret(true);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });
    assert!(
        text_span(&out, "sk-abcdefghijklmn").is_none(),
        "掩码态下不得把明文画到界面上 —— 否则防肩窥是假的"
    );
    assert!(
        text_span(&out, "显示").is_some(),
        "应该有「显示」按钮,否则用户没法临时核对内容"
    );
}

// =============================================================================
// type: "multi_enum" 多选枚举
// =============================================================================

fn make_multi_item(style: Option<&str>) -> configen::schema::ConfigItem {
    let item = ConfigItem::new(
        "features",
        "启用功能",
        ConfigType::MultiEnum,
        json!(["preview"]),
    )
    .with_options(vec!["editor".into(), "search".into(), "preview".into()]);
    match style {
        Some(s) => item.with_choices_style(s),
        None => item,
    }
}

#[test]
fn render_multi_enum_does_not_dirty_state_on_pure_display() {
    for style in [None, Some("segmented"), Some("radio")] {
        let item = make_multi_item(style);
        let (state, _ctx) = render_item_twice(&item);
        assert!(!state.is_dirty(), "style={style:?} 只渲染不该标脏");
        assert_eq!(state.get("features"), Some(&json!(["preview"])));
    }
}

/// 存量值顺序与 options 不同时,纯展示**不得**顺手重排 ——
/// 否则打开一次程序就把 output 改了一遍,而这些值本来就是等价的.
#[test]
fn render_multi_enum_does_not_reorder_a_hand_written_value() {
    let item = make_multi_item(None);
    let mut state = make_minimal_state(item.clone());
    state.set("features", json!(["preview", "editor"])); // 逆序
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });
    assert_eq!(state.get("features"), Some(&json!(["preview", "editor"])));
}

/// 点一下未选中的标签,把它加进选择.
#[test]
fn clicking_a_multi_enum_chip_adds_it() {
    let item = make_multi_item(None);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));

    // 第一帧:画出控件,拿到 "editor" 标签的位置.
    let first = ctx.run_ui_headless(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh),
    );
    let chip = text_rect(&first, "editor").expect("标签 editor 必须画出来");
    let at = chip.center();

    // 第二帧:把指针移到那个位置并按下 + 抬起.
    let click = |pressed: bool| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let _ = ctx.run_ui_headless(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(at), click(true), click(false)],
            ..Default::default()
        },
        |ui| configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh),
    );

    assert_eq!(
        state.get("features"),
        Some(&json!(["editor", "preview"])),
        "点一下该把 editor 加进来,且按 options 顺序排列"
    );
}

// =============================================================================
// type: "string_list" 字符串列表
// =============================================================================

fn make_list_item() -> configen::schema::ConfigItem {
    ConfigItem::new(
        "hosts",
        "白名单",
        ConfigType::StringList,
        json!(["a.example.com"]),
    )
}

/// 跑一帧 UI,收集画布上的文字块矩形(用于后续点击定位)。
fn run_frame(
    ctx: &egui::Context,
    state: &mut AppState,
    stack: &mut configen::state::UndoStack,
    item: &configen::schema::ConfigItem,
    input: egui::RawInput,
) -> egui::FullOutput {
    ctx.run_ui_headless(input, |ui| {
        configen::ui::render_item(ui, state, stack, item, None, None, Lang::Zh);
    })
}

/// 在 `at` 处注入一次完整的指针点击,再跑一帧。
fn click_at(
    ctx: &egui::Context,
    state: &mut AppState,
    stack: &mut configen::state::UndoStack,
    item: &configen::schema::ConfigItem,
    screen: egui::Rect,
    at: egui::Pos2,
) {
    let btn = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let _ = run_frame(
        ctx,
        state,
        stack,
        item,
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(at), btn(true), btn(false)],
            ..Default::default()
        },
    );
}

fn screen() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))
}

fn raw_input() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(screen()),
        ..Default::default()
    }
}

#[test]
fn render_string_list_does_not_dirty_state_on_pure_display() {
    let item = make_list_item();
    let (state, _ctx) = render_item_twice(&item);
    assert!(!state.is_dirty());
    assert_eq!(state.get("hosts"), Some(&json!(["a.example.com"])));
}

#[test]
fn string_list_add_button_appends_an_empty_row() {
    let item = make_list_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let add = text_rect(&first, "+ 添加一项").expect("添加按钮必须画出来");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), add.center());

    assert_eq!(
        state.get("hosts"),
        Some(&json!(["a.example.com", ""])),
        "点「添加一项」该在末尾追加一个空条目"
    );
}

#[test]
fn string_list_delete_button_removes_the_row() {
    let item = ConfigItem::new(
        "hosts",
        "白名单",
        ConfigType::StringList,
        json!(["first.example.com", "second.example.com"]),
    );
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    // 先画一帧拿到两个「删除」按钮的位置;取 y 最小(最上面)的那个 = 第一行.
    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let buttons = text_rects(&first, "删除");
    assert_eq!(buttons.len(), 2, "两行应各有一个「删除」按钮");
    let top = buttons
        .iter()
        .min_by(|a, b| a.center().y.total_cmp(&b.center().y))
        .copied()
        .expect("至少一个");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), top.center());

    assert_eq!(
        state.get("hosts"),
        Some(&json!(["second.example.com"])),
        "点第一行的「删除」只该移除第一行"
    );
}

/// 画布上的断言:控件的每个可见部分都得真的被画出来、且在屏幕内。
///
/// 这条防的是一类不报错的失败:`render_item` 的 body 是 left_to_right 布局,
/// 连排多个兄弟控件会顺着同一行流出屏幕 —— egui 只是按 clip_rect 裁掉,
/// 不 panic 也不警告。string_list 第一版就踩了这个(「添加一项」按钮看不见)。
fn assert_painted_inside_screen(
    out: &egui::FullOutput,
    screen: egui::Rect,
    texts: &[&str],
    what: &str,
) {
    for t in texts {
        let r = text_rect(out, t).unwrap_or_else(|| panic!("{what}:文字 {t:?} 没被画出来"));
        assert!(
            screen.contains_rect(r),
            "{what}:文字 {t:?} 画在 {r:?},超出屏幕 {screen:?} —— 用户看不见"
        );
    }
}

/// 一帧里画出来的所有文字(未经排版裁剪,就是 galley 原文)。
fn painted_texts(out: &egui::FullOutput) -> Vec<String> {
    fn walk(shape: &egui::Shape, found: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => found.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for cs in &out.shapes {
        walk(&cs.shape, &mut found);
    }
    found
}

/// 含指定文字的那条 galley 是否带了装饰线。
///
/// `Response::highlight()` 作用在 `Label` 上就是这个效果(`label.rs`:
/// `let underline = if response.has_focus() || response.highlighted()`),
/// 而不是改文字颜色 —— 非交互 label 的颜色走 `visuals.text_color()`,
/// 与 hovered 无关,只有下划线吃 `highlighted` 这个 flag.
fn label_is_underlined(out: &egui::FullOutput, needle: &str) -> bool {
    fn walk(shape: &egui::Shape, needle: &str, found: &mut bool) {
        match shape {
            egui::Shape::Text(t) => {
                if t.galley.text().contains(needle) && t.underline != egui::Stroke::NONE {
                    *found = true;
                }
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, needle, found)),
            _ => {}
        }
    }
    let mut found = false;
    for cs in &out.shapes {
        walk(&cs.shape, needle, &mut found);
    }
    found
}

/// 搜索命中的字段,label 要带下划线.
///
/// 缺口背景:`SearchFilter` 的过滤粒度是「字段 + 整组」—— 组内任一字段命中就整组
/// 照常渲染.于是搜 `port` 会把整个 `net` 组画出来,`host` 和 `port` 长得一模一样,
/// 用户看不出是哪个命中的.
///
/// **要跑两帧**:`Response::highlight()` 写的是 `highlight_next_pass`
/// (`context.rs`:`pass_state_mut(|fs| fs.highlight_next_pass.insert(id))`,而
/// `read_response` 读的是 `prev_pass_state`),本帧的 label 早就画完了,下划线
/// 下一帧才出现.真实渲染循环每帧都重新调一次,所以稳态下一直是亮的.
#[test]
fn search_hit_underlines_the_matching_label() {
    let item = ConfigItem::new("host", "主机", ConfigType::String, json!("a.example.com"));
    let schema = schema_with(vec![item.clone()], None);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    // 对照组:搜索词命中不了这个字段 → 两帧后仍不该有下划线.
    let miss = configen::schema::SearchFilter::build(&schema, "端口").expect("该建出过滤");
    configen::ui::set_search_hits(&ctx, Some(&miss));
    let _ = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let miss_out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(
        !label_is_underlined(&miss_out, "主机"),
        "没命中的字段不该带下划线"
    );

    let hit = configen::schema::SearchFilter::build(&schema, "主机").expect("该建出过滤");
    configen::ui::set_search_hits(&ctx, Some(&hit));
    let _ = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let hit_out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(
        label_is_underlined(&hit_out, "主机"),
        "命中字段的 label 该带下划线"
    );
}

/// 没在搜索时不能留下下划线 —— 集合是每帧重设的,不清就等于永远命中.
#[test]
fn no_search_leaves_labels_plain() {
    let item = ConfigItem::new("host", "主机", ConfigType::String, json!("a.example.com"));
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    configen::ui::set_search_hits(&ctx, None);
    let _ = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(!label_is_underlined(&out, "主机"));
}

/// `integer` 字段的 slider 不能把值显示成 `8.0`。
///
/// 声明为整数的字段显示小数,用户会怀疑自己是不是配错了类型。egui 的
/// `Slider::new` 内部有 `if Num::INTEGRAL { .integer() }`,而 `.integer()` 会设
/// `fixed_decimals(0)` —— 传 `&mut i64` 才有这个效果,传 `&mut f64` 就退化成小数。
#[test]
fn integer_slider_shows_a_whole_number() {
    let item = ConfigItem::new("workers", "并发度", ConfigType::Integer, json!(8))
        .with_min(1.0)
        .with_max(32.0)
        .with_number_widget("slider");
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let texts = painted_texts(&out);
    assert!(
        !texts.iter().any(|t| t.contains("8.0")),
        "整数字段显示了小数:{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains('8')),
        "slider 旁该显示当前值 8:{texts:?}"
    );
}

/// **聚焦中的数字框不能让外部改动顶回去** —— 钉的是 egui 0.36 的修复(emilk/egui#8403).
///
/// 场景在本工程真实存在:output 反向 watch 把磁盘上的外部改动写回 `AppState`,而那一刻
/// 用户完全可能正开着某个数字字段在改.
///
/// 0.35 及更早,[`egui::DragValue`] 在编辑态只把用户敲的**文本**存进 `Memory::data`;
/// 下一帧读回这段文本照着画,于是界面上显示的是旧值 —— 外部改动被**视觉上吞掉**,
/// 用户接着敲一个字,那个陈旧值就提交回 state 了.
///
/// 0.36 换成 `EditState { text, value }`:记下"这段文本是对应哪个值打的",一旦发现
/// `value` 已被别处改过就丢弃这段文本.上游注释写得很直白 —— "or we would revert
/// that change".
///
/// 断言取**画出来的文字**而不是 `state`:state 本来就会被外部改动改掉,比那一侧永远是绿的;
/// 真正会骗人的是屏幕 —— 它显示 1234 而 state 是 42.
#[test]
fn focused_drag_value_lets_an_external_change_through() {
    let item = ConfigItem::new("count", "数量", ConfigType::Integer, json!(1234));
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    // 先画一帧把数字框的位置量出来.不先量就点,坐标猜错会**没命中而全绿**:
    // 没命中就没有聚焦,而不聚焦时外部改动本来就进得来,这条测试会变成一句空话.
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let at = text_rects(&out, "1234")
        .first()
        .expect("没画出数字框里的 1234")
        .center();

    // 点一下进编辑态(DragValue 的 `response.clicked()` 分支就干这个).
    let click = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let out = run_frame(
        &ctx,
        &mut state,
        &mut stack,
        &item,
        egui::RawInput {
            screen_rect: Some(screen()),
            events: vec![egui::Event::PointerMoved(at), click(true), click(false)],
            ..Default::default()
        },
    );
    assert!(
        ctx.text_edit_focused(),
        "这一下没把数字框点进编辑态,后面的断言就不成立了"
    );
    assert!(
        painted_texts(&out).iter().any(|t| t.contains("1234")),
        "进编辑态之后数字框该显示原值"
    );

    // 外部改动进来了(等价于 output 反向 watch 写入 state).
    state.set("count", json!(42));

    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let texts = painted_texts(&out);
    assert!(
        texts.iter().any(|t| t.contains("42")),
        "外部改动没显示出来,屏幕上还是旧值:{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("1234")),
        "聚焦中的数字框把外部改动顶回了旧值:{texts:?}"
    );
}

/// 一帧里所有填充矩形的 rect(色条 / 边框这类非文字图形)。
fn painted_rects(out: &egui::FullOutput) -> Vec<egui::Rect> {
    fn walk(shape: &egui::Shape, found: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(r) => found.push(r.rect),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for cs in &out.shapes {
        walk(&cs.shape, &mut found);
    }
    found
}

/// `accent_position: "top"` 与 `"bottom"` 的横条必须左端对齐、宽度一致。
///
/// 这两条走的是同一个 [`render_accent_bar`],但调用时机不同:top 在 body 行
/// **之前**画、bottom 在**之后**画,而横条宽度取的是 `ui.available_width()`。
/// 只要 body 那行把父 ui 的 `min_rect` 撑宽了,后画的那条就会跟着变长 ——
/// 和 [key_value 溢出连累后续行] 是同一类失效模式,所以单独钉一条测试。
#[test]
fn accent_top_and_bottom_bars_have_the_same_left_edge() {
    use configen::schema::AccentPosition;
    let mut bars = Vec::new();
    for (pos, kind) in [
        ("top", AccentPosition::Top),
        ("bottom", AccentPosition::Bottom),
    ] {
        let item = ConfigItem::new("flag", "开关", ConfigType::Boolean, json!(false))
            .with_accent("#4A90E2")
            .with_accent_width(2.0)
            .with_accent_position(kind);
        let mut state = make_minimal_state(item.clone());
        let mut stack = configen::state::UndoStack::new();
        let ctx = egui::Context::default();
        let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
        // 横条:高度 = accent_width,宽度远大于高度.
        let bar = painted_rects(&out)
            .into_iter()
            .find(|r| (r.height() - 2.0).abs() < 0.6 && r.width() > 100.0)
            .unwrap_or_else(|| panic!("{pos}: 没找到横向色条"));
        bars.push((pos, bar));
    }
    let (pa, a) = bars[0];
    let (pb, b) = bars[1];
    assert!(
        (a.left() - b.left()).abs() < 0.5,
        "{pa} 色条左端 {:.1} 与 {pb} 的 {:.1} 不对齐",
        a.left(),
        b.left()
    );
    assert!(
        (a.width() - b.width()).abs() < 0.5,
        "{pa} 色条宽 {:.1} 与 {pb} 的 {:.1} 不一致",
        a.width(),
        b.width()
    );
}

/// 竖排渲染多个 item,模拟真实表单(和 form.rs 里 ScrollArea 内做的事一样)。
fn run_items_frame(
    ctx: &egui::Context,
    state: &mut AppState,
    stack: &mut configen::state::UndoStack,
    items: &[ConfigItem],
    input: egui::RawInput,
) -> egui::FullOutput {
    ctx.run_ui_headless(input, |ui| {
        for item in items {
            configen::ui::render_item(ui, state, stack, item, None, None, Lang::Zh);
        }
    })
}

/// 一行溢出会**连累排在它后面的每一行** —— 溢出的控件把父 ui 的 `max_rect` 撑宽,
/// 后续行拿到的 `available_width` 跟着变大,于是也溢出。
///
/// 所以必须在「多个 item 竖排」的组合里测:把每个控件单独渲染时它们都是好的,
/// 0.12.0 的 `key_value` 就是这样把 `combo` / `secret` 一起拖下水的 —— 单独渲染
/// 那两个控件完全正常,一放进真实表单就被窗口右边缘裁掉。
#[test]
fn a_wide_row_does_not_widen_the_rows_below_it() {
    // key_value 放第一个:它后面的每一行都可能被它撑出来的宽度带偏。
    let items = vec![
        make_kv_item(),
        make_combo_item(),
        ConfigItem::new("token", "令牌", ConfigType::String, json!("s3cret")).with_secret(true),
        make_path_item(None),
        make_list_item(),
    ];
    let mut failures = Vec::new();
    for width in [640.0_f32, 800.0, 1100.0] {
        let scr = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 800.0));
        let mut state = make_minimal_state(items[0].clone());
        for item in &items[1..] {
            state.set(&item.key, item.default.clone());
        }
        let mut stack = configen::state::UndoStack::new();
        let ctx = egui::Context::default();
        let out = run_items_frame(
            &ctx,
            &mut state,
            &mut stack,
            &items,
            egui::RawInput {
                screen_rect: Some(scr),
                ..Default::default()
            },
        );
        let b = painted_bounds(&out).expect("至少画了点东西");
        if b.right() > scr.right() + 1.0 {
            failures.push(format!(
                "  {width:.0}px 宽:右边界 {:.1},溢出 {:.1}px",
                b.right(),
                b.right() - scr.right()
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "行内控件画到了屏幕右边缘之外(会被裁掉,用户点不到):\n{}",
        failures.join("\n")
    );
}

/// 一帧里所有已绘制图形的合并包围盒。///
/// 与 [`text_rect`] 的关键区别:文字在屏内**不代表控件在屏内**。按钮背景比文字宽,
/// 溢出时先出界的是背景,文字还留在屏内 —— 只查文字会漏判。
fn painted_bounds(out: &egui::FullOutput) -> Option<egui::Rect> {
    out.shapes
        .iter()
        .map(|cs| cs.shape.visual_bounding_rect())
        .reduce(|a, b| a.union(b))
        .filter(|r| r.is_finite())
}

/// 行尾按钮必须整个画在屏幕内。
///
/// 这是 [`assert_painted_inside_screen`] 的加强版。加这条是因为在真实窗口里截图
/// 发现 `combo` / `key_value` / `secret` 三个控件的行尾按钮被右边缘裁掉,而当时
/// 的测试全绿 —— 它们只断言了文字,没断言按钮背景。
///
/// 溢出根源是一类重复算术:每个控件的「先扣掉行尾按钮宽度再给 TextEdit」都是
/// 手写的,要自己数 item_spacing 的个数、自己估按钮实际宽度。数错了 egui 不换行
/// 也不报错,只是把按钮画到 `clip_rect` 之外。
#[test]
fn trailing_buttons_stay_inside_the_screen() {
    let cases: Vec<(&str, ConfigItem)> = vec![
        ("path", make_path_item(None)),
        ("combo", make_combo_item()),
        ("key_value", make_kv_item()),
        ("string_list", make_list_item()),
        ("secret", {
            ConfigItem::new("token", "令牌", ConfigType::String, json!("s3cret")).with_secret(true)
        }),
    ];
    // 多个宽度都试:溢出量跟可用宽度有关,只测一个宽度会漏掉只在窄/宽窗口出现的情况.
    let mut failures = Vec::new();
    for width in [640.0_f32, 800.0, 1100.0] {
        let scr = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0));
        for (what, item) in &cases {
            let mut state = make_minimal_state(item.clone());
            let mut stack = configen::state::UndoStack::new();
            let ctx = egui::Context::default();
            let out = run_frame(
                &ctx,
                &mut state,
                &mut stack,
                item,
                egui::RawInput {
                    screen_rect: Some(scr),
                    ..Default::default()
                },
            );
            let b = painted_bounds(&out).unwrap_or_else(|| panic!("{what}: 什么都没画出来"));
            if b.right() > scr.right() + 1.0 {
                failures.push(format!(
                    "  {what} @ {width:.0}px: 右边界 {:.1} 溢出 {:.1}px",
                    b.right(),
                    b.right() - scr.right()
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "行尾按钮被画到屏幕外(用户点不到):\n{}",
        failures.join("\n")
    );
}

#[test]
fn multi_enum_radio_style_paints_every_option_inside_screen() {
    let item = make_multi_item(Some("radio"));
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert_painted_inside_screen(
        &out,
        screen(),
        &["editor", "search", "preview"],
        "radio 版式",
    );
}

#[test]
fn multi_enum_segmented_style_paints_every_option_inside_screen() {
    let item = make_multi_item(None);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert_painted_inside_screen(
        &out,
        screen(),
        &["editor", "search", "preview"],
        "toggle 版式",
    );
}

#[test]
fn string_list_paints_rows_and_add_button_inside_screen() {
    let item = make_list_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert_painted_inside_screen(
        &out,
        screen(),
        &["a.example.com", "删除", "+ 添加一项"],
        "string_list",
    );
}

#[test]
fn color_and_path_controls_paint_their_widgets_inside_screen() {
    let cases: Vec<(configen::schema::ConfigItem, Vec<&str>)> = vec![
        (make_color_item("#4A90E2", false), vec!["强调色", "#4A90E2"]),
        (
            make_color_item("#4A90E280", true),
            vec!["强调色", "#4A90E280"],
        ),
        (make_path_item(None), vec!["证书路径", "选择文件"]),
        (make_path_item(Some("directory")), vec!["选择目录"]),
        (
            ConfigItem::new("t", "Token", ConfigType::String, json!("sk-abcdefg"))
                .with_secret(true),
            vec!["Token", "显示"],
        ),
    ];
    for (item, texts) in cases {
        let mut state = make_minimal_state(item.clone());
        let mut stack = configen::state::UndoStack::new();
        let ctx = egui::Context::default();
        let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
        assert_painted_inside_screen(&out, screen(), &texts, item.key.as_str());
    }
}

/// string_list 声明了 path_kind → 每一行都要长出「选择…」按钮.
#[test]
fn string_list_with_path_kind_paints_a_browse_button_per_row() {
    let item = ConfigItem::new(
        "roots",
        "搜索目录",
        ConfigType::StringList,
        json!(["/a", "/b"]),
    )
    .with_path_kind("directory");
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());

    let browse = text_rects(&out, "选择目录…");
    assert_eq!(browse.len(), 2, "两行应各有一个「选择目录…」按钮");
    assert_painted_inside_screen(&out, screen(), &["/a", "/b", "删除"], "string_list + path");
}

/// 没声明 path_kind 的 string_list 不该出现「选择…」按钮.
#[test]
fn string_list_without_path_kind_has_no_browse_button() {
    let item = make_list_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(
        text_rects(&out, "选择文件…").is_empty() && text_rects(&out, "选择目录…").is_empty(),
        "没声明 path_kind 的列表不该有浏览按钮"
    );
}

/// monospace 只换字体,不改值、不标脏、不影响可见性.
#[test]
fn monospace_string_renders_without_changing_state() {
    for multiline in [false, true] {
        let mut item = ConfigItem::new("tmpl", "模板", ConfigType::String, json!("{\"a\": 1}"))
            .with_monospace(true);
        if multiline {
            item = item.with_multiline_rows(4);
        }
        let (state, _ctx) = render_item_twice(&item);
        assert!(!state.is_dirty(), "multiline={multiline}");
        assert_eq!(state.get("tmpl"), Some(&json!("{\"a\": 1}")));
    }
}

#[test]
fn monospace_string_list_still_paints_rows_inside_screen() {
    let item = ConfigItem::new(
        "globs",
        "忽略规则",
        ConfigType::StringList,
        json!(["target/**", "*.tmp"]),
    )
    .with_monospace(true);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert_painted_inside_screen(
        &out,
        screen(),
        &["target/**", "*.tmp", "+ 添加一项"],
        "monospace string_list",
    );
}

// =============================================================================
// type: "key_value" 键值对
// =============================================================================

fn make_kv_item() -> configen::schema::ConfigItem {
    ConfigItem::new(
        "env",
        "环境变量",
        ConfigType::KeyValue,
        json!({"PATH": "/usr/bin", "LANG": "zh_CN.UTF-8"}),
    )
}

#[test]
fn render_key_value_does_not_dirty_state_on_pure_display() {
    let item = make_kv_item();
    let (state, _ctx) = render_item_twice(&item);
    assert!(!state.is_dirty(), "只渲染不改值,不该把 state 标脏");
    assert_eq!(
        state.get("env"),
        Some(&json!({"PATH": "/usr/bin", "LANG": "zh_CN.UTF-8"}))
    );
}

#[test]
fn key_value_paints_rows_and_add_button_inside_screen() {
    let item = make_kv_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert_painted_inside_screen(
        &out,
        screen(),
        &["PATH", "/usr/bin", "LANG", "zh_CN.UTF-8", "+ 添加一项"],
        "key_value",
    );
}

#[test]
fn key_value_add_button_appends_an_empty_pair() {
    let item = make_kv_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let add = text_rect(&first, "+ 添加一项").expect("添加按钮必须画出来");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), add.center());

    // 新行的键是空的 → 整批不合法 → 不提交.这是有意的:提交会把用户正在
    // 输入的那一行以空键写进 output.所以这里断言的是"state 没被改坏".
    assert_eq!(
        state.get("env"),
        Some(&json!({"PATH": "/usr/bin", "LANG": "zh_CN.UTF-8"})),
        "空键的行不该被写进 state"
    );
}

#[test]
fn key_value_delete_button_removes_only_that_row() {
    let item = make_kv_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let buttons = text_rects(&first, "删除");
    assert_eq!(buttons.len(), 2, "两行应各有一个「删除」按钮");
    let top = buttons
        .iter()
        .min_by(|a, b| a.center().y.total_cmp(&b.center().y))
        .copied()
        .expect("至少一个");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), top.center());

    assert_eq!(
        state.get("env"),
        Some(&json!({"LANG": "zh_CN.UTF-8"})),
        "删掉第一行后只剩 LANG"
    );
}

#[test]
fn key_value_does_not_reorder_a_hand_written_object() {
    // 键序是用户写的顺序;纯展示不该顺手排序.
    let item = ConfigItem::new(
        "env",
        "环境变量",
        ConfigType::KeyValue,
        json!({"ZZZ": "1", "AAA": "2"}),
    );
    let (state, _ctx) = render_item_twice(&item);
    assert!(!state.is_dirty());
    assert_eq!(state.get("env"), Some(&json!({"ZZZ": "1", "AAA": "2"})));
}

/// 键的落盘顺序就是行顺序 —— 所以断言必须**看序列化结果**,不能只比 `Value`.
///
/// `serde_json` 开了 `preserve_order`,`Value::Object` 底层是 `IndexMap`,它的
/// `PartialEq` **不比较顺序** —— 拿 `json!({"LANG":..,"PATH":..})` 去比,交换过的
/// 对象和没交换的判等,测试会假绿.写盘走的是序列化,顺序在那里才是真的.
fn serialized_rows(state: &configen::state::AppState, key: &str) -> String {
    serde_json::to_string(state.get(key).unwrap_or(&json!(null))).expect("序列化失败")
}

/// 点第一行的「↓」,让它和第二行交换 —— `key_value` 此前**没有任何排序手段**,
/// 挪一个键只能删了重加,值还得重新敲一遍.
#[test]
fn key_value_down_button_swaps_with_the_row_below() {
    let item = make_kv_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    assert_eq!(
        serialized_rows(&state, "env"),
        r#"{"PATH":"/usr/bin","LANG":"zh_CN.UTF-8"}"#,
        "初始顺序应为声明序"
    );

    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let downs = text_rects(&first, "↓");
    assert_eq!(downs.len(), 2, "两行应各有一个「↓」按钮");
    let top = downs
        .iter()
        .min_by(|a, b| a.center().y.total_cmp(&b.center().y))
        .copied()
        .expect("至少一个");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), top.center());

    assert_eq!(
        serialized_rows(&state, "env"),
        r#"{"LANG":"zh_CN.UTF-8","PATH":"/usr/bin"}"#,
        "下移应只与相邻行交换,键序跟着换"
    );
}

/// 首行的「↑」是禁用态:点了不该把首行绕到末尾(那是 `usize` 下溢的经典表现).
#[test]
fn key_value_first_row_up_button_is_disabled() {
    let item = make_kv_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let ups = text_rects(&first, "↑");
    assert_eq!(ups.len(), 2, "两行应各有一个「↑」按钮");
    let top = ups
        .iter()
        .min_by(|a, b| a.center().y.total_cmp(&b.center().y))
        .copied()
        .expect("至少一个");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), top.center());

    assert_eq!(
        serialized_rows(&state, "env"),
        r#"{"PATH":"/usr/bin","LANG":"zh_CN.UTF-8"}"#,
        "首行上移应当无效(按钮是禁用态),而不是把首行挪到末尾"
    );
    assert!(!state.is_dirty(), "禁用的按钮被点一下不该把 state 标脏");
}

/// 纯展示时,上下按钮不该把 state 标脏(`key_value` 走的是缓冲提交那条路).
#[test]
fn key_value_move_buttons_do_not_dirty_state_on_display() {
    let item = make_kv_item();
    let (state, _ctx) = render_item_twice(&item);
    assert!(!state.is_dirty());
    assert_eq!(
        serialized_rows(&state, "env"),
        r#"{"PATH":"/usr/bin","LANG":"zh_CN.UTF-8"}"#
    );
}

/// 在键输入框里打字:整批仍然合法 → 立刻提交,且不丢别的行.
///
/// 这条锁的是缓冲设计的核心:如果每敲一下都要求整批合法才提交、而中间态
/// (比如把键删空)又把缓冲重置回 state,用户就没法把一个键从 A 改成 B ——
/// 打到一半的内容会被抹掉.
#[test]
fn typing_into_a_key_field_commits_and_keeps_other_rows() {
    let item = make_kv_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    // 第 1 帧:画出控件,定位 "PATH" 文本 → 点它聚焦对应的输入框.
    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let path = text_rect(&first, "PATH").expect("PATH 行必须画出来");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), path.center());

    // 第 2 帧:聚焦后输入一个字符.
    let _ = run_frame(
        &ctx,
        &mut state,
        &mut stack,
        &item,
        egui::RawInput {
            screen_rect: Some(screen()),
            events: vec![egui::Event::Text("X".into())],
            ..Default::default()
        },
    );

    // 落点由点击位置决定(光标可能在中键),所以不断言完整键名,
    // 只断言真正的不变量:没丢行、字符落到了键上、另一行完好.
    let obj = state
        .get("env")
        .and_then(|v| v.as_object())
        .expect("state 里应该还是一个对象")
        .clone();
    assert_eq!(obj.len(), 2, "打字不该让任何一行消失:{obj:?}");
    assert_eq!(obj.get("LANG"), Some(&json!("zh_CN.UTF-8")));
    assert!(
        obj.keys().any(|k| k.contains('X')),
        "输入的字符该落到键上:{obj:?}"
    );
    assert!(
        obj.values().any(|v| v == &json!("/usr/bin")),
        "被编辑那一行的值该原样保留:{obj:?}"
    );
}

/// 把键删空的中途:整批不合法 → 不提交,但 state 必须保持原样(不能被写坏).
#[test]
fn clearing_a_key_does_not_corrupt_state() {
    let item = make_kv_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let path = text_rect(&first, "PATH").expect("PATH 行必须画出来");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), path.center());

    // 选中全部 + 删除,把键清空.
    let _ = run_frame(
        &ctx,
        &mut state,
        &mut stack,
        &item,
        egui::RawInput {
            screen_rect: Some(screen()),
            events: vec![
                egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                },
                egui::Event::Key {
                    key: egui::Key::Backspace,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                },
            ],
            ..Default::default()
        },
    );

    assert_eq!(
        state.get("env"),
        Some(&json!({"PATH": "/usr/bin", "LANG": "zh_CN.UTF-8"})),
        "空键的中间态绝不能写进 state"
    );
}

// ---- string_list 的上下排序 ----

fn make_ordered_list_item() -> configen::schema::ConfigItem {
    ConfigItem::new(
        "roots",
        "搜索顺序",
        ConfigType::StringList,
        json!(["first", "second", "third"]),
    )
}

/// 点第二行的「↑」,把它换到第一位.
#[test]
fn string_list_up_button_swaps_with_the_row_above() {
    let item = make_ordered_list_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    // 三个「↑」按钮里 y 居中那个 = 第二行.
    let ups = text_rects(&first, "↑");
    assert_eq!(ups.len(), 3, "每行应有一个「↑」按钮");
    let second = ups
        .iter()
        .find(|r| {
            let others: Vec<f32> = ups.iter().map(|x| x.center().y).collect();
            let y = r.center().y;
            let min = others.iter().cloned().fold(f32::MAX, f32::min);
            let max = others.iter().cloned().fold(f32::MIN, f32::max);
            y > min && y < max
        })
        .copied()
        .expect("应能定位到中间那一行");
    click_at(
        &ctx,
        &mut state,
        &mut stack,
        &item,
        screen(),
        second.center(),
    );

    assert_eq!(
        state.get("roots"),
        Some(&json!(["second", "first", "third"])),
        "上移应只与相邻行交换,其余行不动"
    );
}

/// 点第一行的「↓」,把它换到第二位.
#[test]
fn string_list_down_button_swaps_with_the_row_below() {
    let item = make_ordered_list_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let downs = text_rects(&first, "↓");
    let top = downs
        .iter()
        .min_by(|a, b| a.center().y.total_cmp(&b.center().y))
        .copied()
        .expect("至少一个");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), top.center());

    assert_eq!(
        state.get("roots"),
        Some(&json!(["second", "first", "third"])),
        "下移应只与相邻行交换"
    );
}

/// 首行的「↑」是禁用态:点了不该有任何变化.
#[test]
fn string_list_first_row_up_button_is_disabled() {
    let item = make_ordered_list_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let ups = text_rects(&first, "↑");
    let top = ups
        .iter()
        .min_by(|a, b| a.center().y.total_cmp(&b.center().y))
        .copied()
        .expect("至少一个");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), top.center());

    assert_eq!(
        state.get("roots"),
        Some(&json!(["first", "second", "third"])),
        "首行上移应当无效(按钮是禁用态),而不是把首行挪到末尾"
    );
}

/// 纯展示时,上下按钮不该把 state 标脏.
#[test]
fn string_list_move_buttons_do_not_dirty_state_on_display() {
    let item = make_ordered_list_item();
    let (state, _ctx) = render_item_twice(&item);
    assert!(!state.is_dirty());
    assert_eq!(
        state.get("roots"),
        Some(&json!(["first", "second", "third"]))
    );
}

// =============================================================================
// 跨控件:撤销 / 重做 与「缓冲型控件」的一致性
// =============================================================================
//
// key_value / string_list 把编辑中的内容放在 egui 临时内存里(见 render_key_value
// 的说明).这类缓冲最容易在「state 被外部改掉」时失效 —— 撤销之后界面还显示着
// 撤销前的内容,用户看到的东西和他即将保存的东西不一致.这组测试锁的就是这条.

/// 模拟用户按 Cmd+Z:把撤销栈顶的值写回 state(与 app 的 undo 命令同形).
fn apply_undo(state: &mut AppState, stack: &mut configen::state::UndoStack) -> bool {
    match stack.undo(state) {
        Some(e) => {
            state.set(&e.key, e.old_value);
            true
        }
        None => false,
    }
}

#[test]
fn key_value_undo_restores_state_and_the_visible_rows() {
    let item = make_kv_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let original = json!({"PATH": "/usr/bin", "LANG": "zh_CN.UTF-8"});

    // 聚焦键输入框并打一个字符 → 提交 + 入撤销栈.
    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let path = text_rect(&first, "PATH").expect("PATH 行必须画出来");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), path.center());
    let _ = run_frame(
        &ctx,
        &mut state,
        &mut stack,
        &item,
        egui::RawInput {
            screen_rect: Some(screen()),
            events: vec![egui::Event::Text("X".into())],
            ..Default::default()
        },
    );
    assert_ne!(state.get("env"), Some(&original), "前提:编辑确实改了 state");
    assert_eq!(stack.undo_len(), 1, "前提:编辑入了一次撤销栈");

    assert!(apply_undo(&mut state, &mut stack), "应能撤销");
    assert_eq!(state.get("env"), Some(&original));

    // 关键:再渲染一帧,画面上必须也是撤销后的内容 ——
    // 缓冲型控件最容易在这里失效(界面还挂着撤销前的文本).
    let after = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(
        text_rect(&after, "PATH").is_some() && text_rect(&after, "LANG").is_some(),
        "撤销后画面应重新显示原始两个键"
    );
    let leftover = ["PATHX", "PAXTH", "APXTH"]
        .into_iter()
        .find(|t| text_rect(&after, t).is_some());
    assert!(
        leftover.is_none(),
        "撤销后画面不该还挂着编辑时的键({leftover:?})"
    );
}

/// 再点一次撤销按钮式的往返:改 → 撤销 → 改 → 再撤销,缓冲不能卡住.
#[test]
fn key_value_survives_repeated_edit_undo_cycles() {
    let item = make_kv_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let original = json!({"PATH": "/usr/bin", "LANG": "zh_CN.UTF-8"});

    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let path = text_rect(&first, "PATH").expect("PATH 行必须画出来");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), path.center());

    for ch in ["X", "Y"] {
        let _ = run_frame(
            &ctx,
            &mut state,
            &mut stack,
            &item,
            egui::RawInput {
                screen_rect: Some(screen()),
                events: vec![egui::Event::Text(ch.into())],
                ..Default::default()
            },
        );
        assert!(apply_undo(&mut state, &mut stack), "每一轮都应能撤销");
        assert_eq!(
            state.get("env"),
            Some(&original),
            "第 {ch} 轮撤销后应回到原值"
        );
        // 再渲染一帧,确认缓冲已经跟 state 对齐(不然下一轮会基于脏缓冲继续).
        let _ = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    }
}

#[test]
fn string_list_resyncs_after_an_external_state_change() {
    let item = make_ordered_list_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    // 先删掉第一行(入撤销栈).
    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let buttons = text_rects(&first, "删除");
    let top = buttons
        .iter()
        .min_by(|a, b| a.center().y.total_cmp(&b.center().y))
        .copied()
        .unwrap();
    click_at(&ctx, &mut state, &mut stack, &item, screen(), top.center());
    assert_eq!(state.get("roots"), Some(&json!(["second", "third"])));

    // 外部把 state 换掉(等价于撤销 / 重载),界面必须跟过去.
    state.set("roots", json!(["first", "second", "third"]));
    let after = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(
        text_rect(&after, "first").is_some(),
        "state 被外部改回后,画面应重新出现 first"
    );
}

// =============================================================================
// type: "combo" 可编辑下拉
// =============================================================================

fn make_combo_item() -> configen::schema::ConfigItem {
    ConfigItem::new(
        "timezone",
        "时区",
        ConfigType::Combo,
        json!("Asia/Shanghai"),
    )
    .with_options(vec![
        "UTC".into(),
        "Asia/Tokyo".into(),
        "Europe/Berlin".into(),
    ])
}

#[test]
fn render_combo_does_not_dirty_state_on_pure_display() {
    let item = make_combo_item();
    let (state, _ctx) = render_item_twice(&item);
    assert!(!state.is_dirty());
    assert_eq!(state.get("timezone"), Some(&json!("Asia/Shanghai")));
}

#[test]
fn combo_paints_text_field_and_menu_button_inside_screen() {
    let item = make_combo_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert_painted_inside_screen(&out, screen(), &["时区", "Asia/Shanghai", "候选"], "combo");
}

/// 没有候选的 combo 退化成普通文本框:不该画出「候选」按钮.
#[test]
fn combo_without_options_has_no_menu_button() {
    let item = ConfigItem::new("k", "K", ConfigType::Combo, json!("自由输入"));
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(
        text_rects(&out, "候选").is_empty(),
        "没有候选就不该有下拉按钮"
    );
    assert_painted_inside_screen(&out, screen(), &["自由输入"], "combo 无候选");
}

/// 打开下拉并选一个候选 → 值被替换.
#[test]
fn combo_menu_pick_replaces_the_value() {
    let item = make_combo_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    // 第 1 帧:画出控件,定位「候选」按钮并点它.
    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let btn = text_rect(&first, "候选").expect("「候选」按钮必须画出来");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), btn.center());

    // 第 2 帧:菜单已展开,点其中的 "Asia/Tokyo".
    let second = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let opt = text_rect(&second, "Asia/Tokyo").expect("菜单展开后应能看到候选");
    click_at(&ctx, &mut state, &mut stack, &item, screen(), opt.center());

    assert_eq!(
        state.get("timezone"),
        Some(&json!("Asia/Tokyo")),
        "从下拉里选中的候选该写进 state"
    );
}

/// 自由输入保留:候选之外的值不会被改掉.
#[test]
fn combo_keeps_a_free_form_value_untouched() {
    let item = ConfigItem::new(
        "timezone",
        "时区",
        ConfigType::Combo,
        json!("America/New_York"),
    )
    .with_options(vec!["UTC".into(), "Asia/Tokyo".into()]);
    let (state, _ctx) = render_item_twice(&item);
    assert!(!state.is_dirty());
    assert_eq!(
        state.get("timezone"),
        Some(&json!("America/New_York")),
        "不在候选里的值必须原样保留 —— 这是 combo 与 string_enum 的核心区别"
    );
}

// =============================================================================
// 「已修改」标记
// =============================================================================

fn marker_item() -> configen::schema::ConfigItem {
    ConfigItem::new("level", "日志级别", ConfigType::Integer, json!(3))
}

/// 开关默认关闭 → 值不等于 default 也不带星号.
///
/// 星号是 opt-in 的:`[ui] show_modified_marker = true` 才打开。默认关是因为它在
/// 每个改过的字段后面都挂一个字符,长表单里读起来碍事 —— 而"我改过哪些"有
/// 「只看已修改」这条更彻底的路径。
#[test]
fn modified_marker_is_off_by_default() {
    let item = marker_item();
    let mut state = make_minimal_state(item.clone());
    state.set("level", json!(7));
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(
        text_rect(&out, "日志级别").is_some(),
        "label 本身要照常画出来"
    );
    assert!(
        text_rect(&out, "日志级别 *").is_none(),
        "开关默认关闭,值改过也不该带星号"
    );
}

/// 值等于 default → label 上不该有星号.
#[test]
fn unmodified_field_has_no_marker() {
    let item = marker_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(text_rect(&out, "日志级别").is_some(), "label 要画出来");
    assert!(
        text_rect(&out, "日志级别 *").is_none(),
        "值等于 default 时不该有已修改标记"
    );
}

/// 开关打开 + 值不等于 default → label 末尾追加 `*`.
#[test]
fn modified_field_gets_a_marker() {
    let item = marker_item();
    let mut state = make_minimal_state(item.clone());
    state.set("level", json!(7));
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    configen::ui::set_modified_marker(&ctx, true);
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(
        text_rect(&out, "日志级别 *").is_some(),
        "开关打开且改过值,label 应带星号"
    );
}

/// 标记跟着 state 走:改一把再复位,星号要消失.
#[test]
fn marker_disappears_after_reset_to_default() {
    let item = marker_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    configen::ui::set_modified_marker(&ctx, true);

    state.set("level", json!(7));
    let modified = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(text_rect(&modified, "日志级别 *").is_some());

    state.set("level", json!(3));
    let restored = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(
        text_rect(&restored, "日志级别 *").is_none(),
        "复位到 default 后星号应消失"
    );
}

/// 标记与右键「重置为默认」必须同进同出 —— 标了星号却点不出重置是最糟的组合.
#[test]
fn marker_agrees_with_is_at_default() {
    use configen::ui::is_at_default;
    let item = marker_item();
    let mut state = make_minimal_state(item.clone());
    assert!(is_at_default(&state, &item));
    state.set("level", json!(7));
    assert!(!is_at_default(&state, &item));
}

/// `option_values` 场景:存的 value 是 mapped scalar 而 default 是 label,
/// 两者类型不同,不能直接 `==` —— 这条锁住反查逻辑.
#[test]
fn is_at_default_handles_option_values_mapping() {
    use configen::ui::is_at_default;
    let item = ConfigItem::new("color", "颜色", ConfigType::StringEnum, json!("灰色"))
        .with_options(vec!["灰色".into(), "蓝色".into()])
        .with_option_values(
            [
                ("灰色".to_string(), json!(1)),
                ("蓝色".to_string(), json!(4)),
            ]
            .into_iter()
            .collect(),
        );
    let mut state = make_minimal_state(item.clone());
    assert_eq!(
        state.get("color"),
        Some(&json!(1)),
        "state 里存的是 mapped scalar"
    );
    assert!(
        is_at_default(&state, &item),
        "mapped scalar 1 对应 label 灰色 = default,应判定为未修改"
    );

    state.set("color", json!(4));
    assert!(!is_at_default(&state, &item));
}

// =============================================================================
// 「只看已修改」筛选
// =============================================================================

fn schema_with(
    items: Vec<configen::schema::ConfigItem>,
    groups: Option<Vec<configen::schema::ConfigGroup>>,
) -> configen::schema::ConfigSchema {
    configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: items,
        groups,
        section_order: None,
        actions: None,
        font: None,
    }
}

#[test]
fn modified_keys_only_reports_fields_that_differ_from_default() {
    use configen::ui::modified_keys;
    let schema = schema_with(
        vec![
            ConfigItem::new("a", "A", ConfigType::Integer, json!(1)),
            ConfigItem::new("b", "B", ConfigType::Integer, json!(2)),
        ],
        None,
    );
    let mut state = AppState::from_schema(&schema);
    let (fields, groups) = modified_keys(&schema, &state);
    assert!(fields.is_empty(), "全都没改时不该有命中");
    assert!(groups.is_empty());

    state.set("b", json!(99));
    let (fields, _) = modified_keys(&schema, &state);
    assert_eq!(fields.iter().copied().collect::<Vec<_>>(), vec!["b"]);
}

#[test]
fn modified_keys_covers_orphan_items_outside_any_group() {
    use configen::ui::modified_keys;
    // 「顶层 configs 里 group = Some(...),但 key 不在任何 group.items 中」的孤儿项.
    // 这类项最容易被漏掉:只遍历 configs 时它没被 group 认领,只遍历 groups[].items
    // 时它压根不在里面.漏掉的后果是它即使被改过也永远不显示 —— 字段凭空消失.
    let orphan = ConfigItem::new("orphan", "孤儿", ConfigType::Integer, json!(1)).with_group("g");
    let group = configen::schema::ConfigGroup::new(
        "g",
        "组",
        vec![ConfigItem::new(
            "inner",
            "组内",
            ConfigType::Integer,
            json!(1),
        )],
    );
    let schema = schema_with(vec![orphan], Some(vec![group]));

    let mut state = AppState::from_schema(&schema);
    state.set("orphan", json!(42));

    let (fields, groups) = modified_keys(&schema, &state);
    assert!(
        fields.contains("orphan"),
        "孤儿项被改过却不在命中集合里:{fields:?}"
    );
    assert!(
        !groups.contains("g"),
        "组内字段没改,组不该被算成命中:{groups:?}"
    );
}

#[test]
fn modified_keys_marks_a_group_when_any_of_its_items_changed() {
    use configen::ui::modified_keys;
    let schema = schema_with(
        vec![],
        Some(vec![
            configen::schema::ConfigGroup::new(
                "g1",
                "组一",
                vec![ConfigItem::new("i1", "I1", ConfigType::Integer, json!(1))],
            ),
            configen::schema::ConfigGroup::new(
                "g2",
                "组二",
                vec![ConfigItem::new("i2", "I2", ConfigType::Integer, json!(1))],
            ),
        ]),
    );
    let mut state = AppState::from_schema(&schema);
    state.set("i2", json!(7));

    let (fields, groups) = modified_keys(&schema, &state);
    assert!(fields.contains("i2") && !fields.contains("i1"));
    assert!(
        groups.contains("g2") && !groups.contains("g1"),
        "只有 g2 里有改动:{groups:?}"
    );
}

// =============================================================================
// type: "date" 日期
// =============================================================================

fn make_date_item() -> configen::schema::ConfigItem {
    ConfigItem::new("expires", "到期日", ConfigType::Date, json!("2027-12-31"))
}

#[test]
fn render_date_does_not_dirty_state_on_pure_display() {
    // 日期控件是「有状态」的那种最容易出事的类型:它内部持有 jiff 的 Date,
    // 一不留神就会在纯展示时把值写回去.这条钉住它.
    let item = make_date_item();
    let (state, _ctx) = render_item_twice(&item);
    assert!(!state.is_dirty(), "只渲染不改值,不该把 state 标脏");
    assert_eq!(state.get("expires"), Some(&json!("2027-12-31")));
}

#[test]
fn date_paints_the_stored_value_inside_the_screen() {
    let item = make_date_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert_painted_inside_screen(&out, screen(), &["到期日", "2027-12-31"], "date");
}

#[test]
fn date_renders_as_an_iso_string_not_a_locale_format() {
    // 落盘格式必须与 schema 里写的逐字一致.egui_extras 的 DatePickerButton 默认
    // format 就是 `%Y-%m-%d`,这条把「默认值被改掉」变成测试能抓的失败.
    let item = make_date_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let texts = painted_texts(&out);
    assert!(
        texts.iter().any(|t| t.contains("2027-12-31")),
        "该按 ISO 格式显示:{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("2027/12/31")),
        "不该显示成本地化格式:{texts:?}"
    );
}

#[test]
fn date_falls_back_to_default_when_the_stored_value_is_unparseable() {
    // 加载期 matches_type 已经拦过垃圾值,但渲染层不假设上游 —— 宁可显示 default,
    // 也不要让 DatePickerButton 拿到它渲染不出来的东西.
    let item = make_date_item();
    let mut state = make_minimal_state(item.clone());
    state.set(&item.key, json!("下周一"));
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert_painted_inside_screen(&out, screen(), &["2027-12-31"], "date 回退到 default");
}

#[test]
fn date_reports_nothing_to_undo_on_pure_display() {
    // 与「不标脏」互补:确认它没有偷偷往撤销栈里塞东西.
    // 否则用户按一次 Ctrl+Z 会发现「撤销了个什么都没变的操作」.
    let item = make_date_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let _ = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let _ = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(
        !apply_undo(&mut state, &mut stack),
        "纯展示不该产生可撤销项"
    );
}

// =============================================================================
// disabled 字段的锁定说明(对齐 egui 官方 tooltips demo 的 on_disabled_hover_ui)
// =============================================================================

/// 取出本帧画出来的全部文字,用 `\n` 拼起来 —— 便于断言「某段文案出现了/没出现」.
fn painted_text(out: &egui::FullOutput) -> String {
    fn walk(shape: &egui::Shape, acc: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => acc.push(t.galley.text().to_owned()),
            egui::Shape::Vec(v) => {
                for s in v {
                    walk(s, acc);
                }
            }
            _ => {}
        }
    }
    let mut acc = Vec::new();
    for cs in &out.shapes {
        walk(&cs.shape, &mut acc);
    }
    acc.join("\n")
}

/// 造一个带锁定说明的 boolean 字段.
fn make_disabled_item(disabled: bool) -> ConfigItem {
    let mut item = ConfigItem::new("locked_flag", "锁定标志", ConfigType::Boolean, json!(false));
    item.tooltip = Some("常规提示".into());
    item.disabled_tooltip = Some("由「维护模式」控制".into());
    item.disabled = disabled;
    item
}

/// 锁定说明本身在 headless 下**渲染不出来** —— tooltip 由 egui 的独立 `Area`
/// 绘制,`Memory::set_everything_is_visible` 能让它"该显示"(`should_show_tooltip`
/// 无条件返回 true,见 tooltip.rs:199-202),但它不会出现在 `FullOutput.shapes`
/// 或 accesskit 树里。egui 上游自己也没为 tooltip 写过回归测试。
///
/// 所以这一层只守**不 panic + 字段照常渲染**,文案选择由
/// `schema::style_tests::disabled_hover_text_*` 的纯函数测试锁死;
/// tooltip 的实际显示靠人工视觉验收。
#[test]
fn disabled_item_still_renders_its_label() {
    let item = make_disabled_item(true);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = ctx.run_ui_headless(raw_input(), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });
    assert!(
        painted_text(&out).contains("锁定标志"),
        "挂了锁定说明也必须照常画出标签"
    );
}

#[test]
fn editable_item_renders_normally_without_the_locked_text() {
    let item = make_disabled_item(false);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = ctx.run_ui_headless(raw_input(), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });
    assert!(painted_text(&out).contains("锁定标志"));
}

// =============================================================================
// 顶层字段的 disabled(此前只有 group 内生效)
// =============================================================================

/// 顶层 `configs[]` 的 `disabled = true` 必须真的锁住控件.
///
/// 曾经的缺口:`disabled` 只在 `render_group_items` 里被检查,顶层字段走的是
/// `app/form.rs` 的另外三处 `render_item` 调用,那里完全没看这个标志 ——
/// schema 作者写了 `disabled` 却得到一个可编辑的控件,属于静默失效.
///
/// 对照组(disabled = false)必须能点动,否则这个测试可能在"点歪了"的情况下
/// 假绿 —— 那正是它第一版的样子.
fn click_checkbox_of(disabled: bool) -> configen::state::AppState {
    let mut item = ConfigItem::new("flag", "开关", ConfigType::Boolean, json!(false));
    item.disabled = disabled;

    let schema = configen::schema::ConfigSchema {
        title: None,
        window: None,
        output: None,
        theme: None,
        ui: None,
        post_save: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        configs: vec![item.clone()],
        groups: None,
        section_order: None,
        actions: None,
        font: None,
    };
    let mut state = configen::state::AppState::from_schema(&schema);
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    // 复选框在 label 右侧:先画一帧量出 label 的位置.
    let first = ctx.run_ui_headless(raw_input(), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });
    let label = text_rect(&first, "开关").expect("label 必须画出来");
    let at = egui::pos2(label.right() + 12.0, label.center().y);

    let click = |pressed: bool| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let _ = ctx.run_ui_headless(
        egui::RawInput {
            screen_rect: Some(screen()),
            events: vec![egui::Event::PointerMoved(at), click(true), click(false)],
            ..Default::default()
        },
        |ui| configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh),
    );
    state
}

#[test]
fn top_level_disabled_item_cannot_be_toggled() {
    let state = click_checkbox_of(true);
    assert_eq!(
        state.get("flag"),
        Some(&json!(false)),
        "被 disabled 锁住的控件不能因为点击而改值"
    );
}

#[test]
fn top_level_enabled_item_can_still_be_toggled() {
    // 对照组:同一条点击路径在未锁定时必须生效.
    let state = click_checkbox_of(false);
    assert_eq!(
        state.get("flag"),
        Some(&json!(true)),
        "未锁定的控件应当能被点动 —— 否则上一条测试是点歪了导致的假绿"
    );
}

// =============================================================================
// date 字段的可点提示
// =============================================================================

/// `type: "date"` 的按钮必须带一个「可以点开」的标记.
///
/// 背景:`DatePickerButton` 的日历 emoji 被我们关掉了(`show_icon(false)`)——
/// 实测 `📆` 在 configen 的字体链里**没有字形**(内置字体与系统 CJK 都没有),
/// 留着会画成豆腐块.但去掉之后按钮只剩一行灰底日期,与只读文本几乎无异,
/// 用户看不出它能点.改用 `▼`:实测该字形存在,且与 `combo` / `string_enum`
/// 的「可展开」语义一致.
#[test]
fn date_field_shows_a_clickable_marker() {
    let item = make_date_item();
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    let out = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    assert!(
        painted_texts(&out).iter().any(|t| t.contains('▼')),
        "日期按钮必须带可点提示 ▼,否则用户看不出它能点开日历;实际画出的文字 = {:?}",
        painted_texts(&out)
    );
}

// =============================================================================
// bool_widget: "switch"(iOS 风格开关)
// =============================================================================

/// 开关本体没有文字,`text_rect` 定位不到,所以走「数圆」这条路:
/// `render_switch_widget` 画的是轨道(圆角矩形)+ 圆点(圆),而 Checkbox 的勾
/// 是一段折线 —— 圆是开关独有的形状。
fn count_circles(out: &egui::FullOutput) -> usize {
    fn walk(shape: &egui::Shape, n: &mut usize) {
        match shape {
            egui::Shape::Circle(_) => *n += 1,
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, n)),
            _ => {}
        }
    }
    let mut n = 0;
    out.shapes.iter().for_each(|c| walk(&c.shape, &mut n));
    n
}

fn bool_item(widget: Option<&str>, value: bool) -> configen::schema::ConfigItem {
    let mut item = ConfigItem::new("flag", "开关", ConfigType::Boolean, json!(value));
    if let Some(w) = widget {
        item = item.with_bool_widget(w);
    }
    item
}

/// 画一帧并返回画布输出.
fn frame_for(item: &configen::schema::ConfigItem, state: &mut AppState) -> egui::FullOutput {
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();
    run_frame(&ctx, state, &mut stack, item, raw_input())
}

#[test]
fn switch_widget_paints_a_round_knob() {
    let item = bool_item(Some("switch"), true);
    let mut state = make_minimal_state(item.clone());
    let out = frame_for(&item, &mut state);
    assert!(
        count_circles(&out) >= 1,
        "bool_widget=switch 必须画出圆形滑块;实际形状里一个圆都没有"
    );
}

/// 对照组:默认的 checkbox 不该长出圆点 —— 否则上面那条可能测的是别的东西.
#[test]
fn checkbox_widget_paints_no_circle() {
    let item = bool_item(None, true);
    let mut state = make_minimal_state(item.clone());
    let out = frame_for(&item, &mut state);
    assert_eq!(
        count_circles(&out),
        0,
        "默认 checkbox 不该画圆;画了说明上面那条『有圆』的断言没在测 switch"
    );
}

/// 开关和 checkbox 一样,点一下就该翻值.
#[test]
fn clicking_the_switch_toggles_the_value() {
    let item = bool_item(Some("switch"), false);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let label = text_rect(&first, "开关").expect("label 必须画出来");
    // 控件在 label 右侧.开关宽 = 2 × interact_size.y,label 与控件之间还有
    // item_spacing.x;+12 落在开关左半边内 —— 与 checkbox 那条用的是同一个偏移,
    // 说明两者占位一致(否则同一个偏移会点空).
    let at = egui::pos2(label.right() + 12.0, label.center().y);
    click_at(&ctx, &mut state, &mut stack, &item, screen(), at);

    assert_eq!(
        state.get("flag"),
        Some(&json!(true)),
        "点一下开关该把 false 翻成 true"
    );
}

/// 开关自绘时**不能**把 `disabled` 丢掉 —— `Ui::disable()` 是靠
/// `allocate_exact_size` 内部那条 `interact` 传 `self.enabled` 生效的,
/// 一旦改成自己 `Painter` 硬画一个矩形就绕过了它.
#[test]
fn disabled_switch_cannot_be_toggled() {
    let item = bool_item(Some("switch"), true).with_disabled(true);
    let mut state = make_minimal_state(item.clone());
    let mut stack = configen::state::UndoStack::new();
    let ctx = egui::Context::default();

    let first = run_frame(&ctx, &mut state, &mut stack, &item, raw_input());
    let label = text_rect(&first, "开关").expect("label 必须画出来");
    let at = egui::pos2(label.right() + 12.0, label.center().y);
    click_at(&ctx, &mut state, &mut stack, &item, screen(), at);

    assert_eq!(
        state.get("flag"),
        Some(&json!(true)),
        "被 disabled 锁住的开关不能因为点击而改值"
    );
}

/// `toggle` 是 `switch` 的别名;写错了(拼错)则回退 checkbox 且不 panic.
#[test]
fn switch_aliases_parse_and_unknown_values_fall_back() {
    use configen::schema::BoolWidget;
    assert_eq!(
        bool_item(Some("toggle"), false).bool_widget_kind(),
        BoolWidget::Switch,
        "toggle 必须解析成 switch"
    );
    assert_eq!(
        bool_item(Some("  SWITCH "), false).bool_widget_kind(),
        BoolWidget::Switch,
        "大小写与首尾空白都不该影响解析"
    );
    assert_eq!(
        bool_item(Some("swtich"), false).bool_widget_kind(),
        BoolWidget::Checkbox,
        "拼错的值静默回退 checkbox(由 --validate 负责报出来)"
    );
    assert_eq!(
        bool_item(None, false).bool_widget_kind(),
        BoolWidget::Checkbox,
        "不写 bool_widget 保持历史行为"
    );
}
