//! 控件的无障碍名:字段 label 必须与它的控件建立 `labelled_by` 关系.
//!
//! 背景:label 与控件是**两个**独立 widget(`ui.checkbox(&mut b, "")`、`TextEdit`、
//! `ComboBox`…),控件自己没有任何名字 —— VoiceOver 会念出一串无名的复选框 / 输入框,
//! `make dev-inspect`(egui-mcp 读的就是这棵 AccessKit 树)也只能按坐标定位字段.
//!
//! 为什么单独一个测试文件:这类断言要自己开一帧 accesskit 树
//! (`Context::enable_accesskit` + `platform_output.accesskit_update`),
//! 不是 `rendered_texts` 那条看 shape 的路子.
//!
//! **egui 把 label 的文字放在节点的 `value` 上、把控件自己的名字放在 `label` 上**
//! (实测:字段 label 那个节点是 `role=Label, value=Some("开关甲")`,`label` 为 None),
//! 所以断言要读 `value` 而不是 `label`.

use configen::app::test_frame::RunUiHeadless;
use configen::i18n::Lang;
use configen::schema::parse_schema;
use configen::state::{AppState, UndoStack};

/// 一个字段一条:类型名 + schema 片段 + 该片段的 label.
const CASES: &[(&str, &str, &str)] = &[
    (
        "boolean",
        r#"{"key":"b","label":"开关甲","type":"boolean","default":false}"#,
        "开关甲",
    ),
    (
        "string",
        r#"{"key":"s","label":"路径乙","type":"string","default":""}"#,
        "路径乙",
    ),
    (
        "integer",
        r#"{"key":"n","label":"端口丙","type":"integer","default":1}"#,
        "端口丙",
    ),
    (
        "string_enum",
        r#"{"key":"e","label":"模式丁","type":"string_enum","options":["a","b"],"default":"a"}"#,
        "模式丁",
    ),
    (
        "path",
        r#"{"key":"p","label":"目录戊","type":"path","path_kind":"directory","default":""}"#,
        "目录戊",
    ),
    (
        "multi_enum",
        r#"{"key":"m","label":"多选己","type":"multi_enum","options":["a","b"],"default":[]}"#,
        "多选己",
    ),
    (
        "number",
        r#"{"key":"f","label":"浮点辛","type":"number","default":1.5}"#,
        "浮点辛",
    ),
    (
        "color",
        r##"{"key":"c","label":"颜色壬","type":"color","default":"#ffffff"}"##,
        "颜色壬",
    ),
    (
        "date",
        r#"{"key":"d","label":"日期癸","type":"date","default":"2026-01-01"}"#,
        "日期癸",
    ),
    (
        "combo",
        r#"{"key":"z","label":"时区子","type":"combo","options":["UTC","Asia/Tokyo"],"default":"UTC"}"#,
        "时区子",
    ),
    (
        "string_list",
        // 给一行:空列表一个控件都不画(也没有可关联的控件),
        // 右键菜单与 `labelled_by` 都挂在最后一行上(`render_string_list` 的既有做法).
        r#"{"key":"l","label":"列表庚","type":"string_list","default":["x"]}"#,
        "列表庚",
    ),
];

/// 渲染单个字段一帧,返回控件 `labelled_by` 指过去的那几个节点的文字.
///
/// `None` 表示这一帧里没有任何节点建立 labelled_by 关系.
fn label_relation(schema_json: &str, key: &str) -> Option<Vec<String>> {
    let schema = parse_schema(schema_json);
    let item = schema
        .all_items()
        .into_iter()
        .find(|i| i.key == key)
        .expect("schema 里没有这个字段")
        .clone();
    let mut state = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    let ctx = egui::Context::default();
    // 不开这一个,`platform_output.accesskit_update` 恒为 None.
    ctx.enable_accesskit();
    let out = ctx.run_ui_headless(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1200.0, 900.0),
            )),
            ..Default::default()
        },
        |ui| {
            configen::ui::render_item(ui, &mut state, &mut undo, &item, None, None, Lang::Zh);
        },
    );

    let update = out
        .platform_output
        .accesskit_update
        .expect("enable_accesskit 之后应当有树");
    let (_, node) = update
        .nodes
        .iter()
        .find(|(_, n)| !n.labelled_by().is_empty())?;
    let names = node
        .labelled_by()
        .iter()
        .filter_map(|t| {
            update
                .nodes
                .iter()
                .find(|(id, _)| id == t)
                .and_then(|(_, n)| n.value())
                .map(str::to_string)
        })
        .collect();
    Some(names)
}

#[test]
fn every_control_carries_its_field_label() {
    for (ty, item_json, label) in CASES {
        let json = format!(r#"{{"configs":[{item_json}]}}"#);
        let key = parse_schema(&json).all_items()[0].key.clone();
        let names = label_relation(&json, &key)
            .unwrap_or_else(|| panic!("{ty}:控件没有 labelled_by —— 读屏读到的是无名控件"));
        assert!(
            names.iter().any(|n| n == label),
            "{ty}:labelled_by 指向的节点里没有字段名 {label:?},实际 {names:?}"
        );
    }
}
