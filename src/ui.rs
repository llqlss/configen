use egui::{ComboBox, DragValue, Response, RichText, TextEdit, Ui};
use serde_json::Value;
use std::sync::Arc;

use crate::schema::{ConfigItem, ConfigType, parse_color};
use crate::state::{AppState, UndoStack};

/// 取 item 的当前 value(None 时返回 Value::Null)
pub fn current_value(state: &AppState, item: &ConfigItem) -> Value {
    state.get(&item.key).cloned().unwrap_or(Value::Null)
}

/// 字段命令按钮的待处理点击队列在 egui memory 里的 key.
///
/// `render_actions` 写入,app 在 update 循环里读出并清空.
/// 用 `Vec<(String, usize)>` 表示"按下时 item key + action index".
pub const ACTION_CLICK_KEY: &str = "configen_action_clicks";

/// 渲染单个配置项.
/// 控件变更时通过 `set_with_undo` 记录单字段撤销数据(无变化不入栈).
/// 每个控件都支持右键菜单"重置为默认".
/// 若 item 配置了 `actions`,在控件右侧追加命令按钮,与 `with_size` 作用域
/// 内其他控件共用同一字号栈,保证行内视觉一致.
pub fn render_item(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
) {
    with_size(ui, item.label_font_size(), |ui| {
        ui.horizontal(|ui| {
            match item.r#type {
                ConfigType::Boolean => render_bool(ui, state, undo_stack, item, label_color_fallback),
                ConfigType::StringEnum => render_enum(ui, state, undo_stack, item, label_color_fallback),
                ConfigType::Number => render_number(ui, state, undo_stack, item, label_color_fallback),
                ConfigType::Integer => render_integer(ui, state, undo_stack, item, label_color_fallback),
                ConfigType::String => render_string(ui, state, undo_stack, item, label_color_fallback),
            }
            render_actions(ui, item);
        });
    });
}

/// 在字段右侧渲染该 item 的命令按钮.无 actions 时直接返回.
/// 点击事件通过 egui memory 槽传给 app 层,避免改 render_item 签名.
fn render_actions(ui: &mut Ui, item: &ConfigItem) {
    let Some(actions) = &item.actions else {
        return;
    };
    let click_id = egui::Id::new(ACTION_CLICK_KEY);
    for (idx, action) in actions.iter().enumerate() {
        let mut text = RichText::new(&action.label);
        if let Some(sz) = action.size {
            text = text.size(sz);
        }
        if let Some(c) = action.color.as_deref().and_then(parse_color) {
            text = text.color(c);
        }
        let mut btn = egui::Button::new(text);
        if let Some(bg) = action.background.as_deref().and_then(parse_color) {
            btn = btn.fill(bg);
        }
        if ui.add(btn).clicked() {
            // 推一条 (item_key, action_idx) 到 egui memory 队列,app 层下一帧消费.
            // 用 insert_temp(id, ...) 整 Vec 覆盖;多按钮同帧点击会按顺序入队.
            let mut pending: Vec<(String, usize)> = ui
                .ctx()
                .memory(|m| m.data.get_temp(click_id).unwrap_or_default());
            pending.push((item.key.clone(), idx));
            ui.ctx().memory_mut(|m| {
                m.data.insert_temp(click_id, pending);
            });
        }
    }
}

/// 在闭包范围内同步缩放字体和控件 spacing,结束后恢复原样式.
///
/// 改两个东西:
/// 1. text_styles(Body/Button/Small/Monospace 等 FontId.size)---- 文字大小
/// 2. spacing(icon_width / icon_width_inner / interact_size.y / button_padding.y /
///    icon_spacing)---- 控件大小(checkbox box,button 高度,padding 等)
///
/// scale = sz / 13.0(13.0 是 egui 默认 Body 字号).
/// spacing 按 scale 等比缩放,让 label 和控件(checkbox / ComboBox / DragValue / TextEdit)
/// 在视觉上**等比变大**.
///
/// 使用 text_styles 而不是 override_font_id,可让不同 widget 保留各自的字体语义.
/// 同步缩放 spacing 是为了让点击区域/图标和文字保持一致比例.
/// 暴露给测试用:直接调 with_size 验证 spacing/text_styles 缩放逻辑.
pub fn with_size_for_test<R>(ui: &mut Ui, size: Option<f32>, f: impl FnOnce(&mut Ui) -> R) -> R {
    with_size(ui, size, f)
}

fn with_size<R>(ui: &mut Ui, size: Option<f32>, f: impl FnOnce(&mut Ui) -> R) -> R {
    let Some(sz) = size else {
        return f(ui);
    };
    // Arc clone 成本低,并可在闭包结束后完整恢复样式.
    let saved_style = ui.style().clone();
    let mut new_style = (*saved_style).clone();
    apply_size_to_style(&mut new_style, sz);
    // 一次替换整个 style,避免多次触发 Arc::make_mut.
    ui.set_style(Arc::new(new_style));

    let r = f(ui);
    ui.set_style(saved_style);
    r
}

/// 把 style 的 text_styles 全部改成 sz,并把 spacing 按 scale 等比缩放.
///
/// 纯函数可同时用于普通控件和延迟渲染的 ComboBox popup.
///
/// 本函数不保存或还原 style,由调用方管理.非缩放字段(item_spacing,
/// window_margin,override_text_style 等)保持不变.
pub fn apply_size_to_style(style: &mut egui::Style, sz: f32) {
    // 把所有 TextStyle 字号改成 sz
    for (_, font) in style.text_styles.iter_mut() {
        font.size = sz;
    }
    // 按 scale 缩放 spacing(默认 Body 字号 13.0)
    const DEFAULT_BODY_SIZE: f32 = 13.0;
    let scale = sz / DEFAULT_BODY_SIZE;
    let spacing = &mut style.spacing;
    spacing.icon_width *= scale;
    spacing.icon_width_inner *= scale;
    spacing.interact_size.y *= scale;
    spacing.button_padding.y *= scale;
    spacing.icon_spacing *= scale;
}

/// 在 label 上挂 hover 提示(显示字段 key,方便用户复制给代码引用).
/// 应用 schema 配置的 size(label 字号)和 color(label 文字色).
/// `label_color_fallback` 通常来自 `FontConfig::default_color`,字段级 `color` 始终优先.
fn labelled_with_key(ui: &mut Ui, item: &ConfigItem, label_color_fallback: Option<egui::Color32>) {
    // 字号:靠 with_size 改 text_styles["Body"] 自动生效(保持 widget 视觉一致)
    // 颜色:只 label 文字染色(不影响控件)
    let mut text = egui::RichText::new(&item.label);
    if let Some(c) = item.label_color(label_color_fallback) {
        text = text.color(c);
    }
    ui.label(text).on_hover_text(format!("key: {}", item.key));
}

/// 在 response 上挂"重置为默认"右键菜单.
/// 仅在当前值与 default 不同时显示,并使用独立 popup id,
/// 避免与 ComboBox 的 popup 共享 egui 内存槽.
fn attach_reset_menu(
    resp: &Response,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
) {
    let current = state.get(&item.key);
    let is_default = current.map(|v| v == &item.default).unwrap_or(false);
    if is_default {
        return;
    }
    // 独立 salt 保证右键菜单和下拉列表可同时正确管理开关状态.
    let menu_id = resp.id.with("__configen_reset_menu");
    egui::Popup::context_menu(resp).id(menu_id).show(|ui| {
        if ui.button("重置为默认").clicked() {
            state.set_with_undo(undo_stack, &item.key, item.default.clone());
        }
    });
}

fn render_bool(ui: &mut Ui, state: &mut AppState, undo_stack: &mut UndoStack, item: &ConfigItem, label_color_fallback: Option<egui::Color32>) {
    let mut b = state
        .get(&item.key)
        .and_then(Value::as_bool)
        .unwrap_or(false);
    // label 在左,checkbox 在右,与其他类型保持一致
    // (Checkbox widget 自带的 label 画在勾选框右侧,破坏布局对齐)
    labelled_with_key(ui, item, label_color_fallback);
    let resp = ui.checkbox(&mut b, "");
    if resp.changed() {
        state.set_with_undo(undo_stack, &item.key, Value::Bool(b));
    }
    attach_reset_menu(&resp, state, undo_stack, item);
}

fn render_enum(ui: &mut Ui, state: &mut AppState, undo_stack: &mut UndoStack, item: &ConfigItem, label_color_fallback: Option<egui::Color32>) {
    let options = item.options.clone().unwrap_or_default();
    let prev = state
        .get(&item.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut cur = prev.clone();
    labelled_with_key(ui, item, label_color_fallback);

    // ComboBox popup 延迟渲染,因此单独应用同样的字号缩放,且不污染外层 style.
    let popup_style = item.label_font_size().map(|sz| {
        egui::style::StyleModifier::new(move |style: &mut egui::Style| {
            apply_size_to_style(style, sz);
        })
    });

    let resp = ComboBox::from_id_salt(&item.key)
        .selected_text(cur.clone())
        .popup_style(popup_style.unwrap_or_default())
        .show_ui(ui, |ui| {
            for opt in &options {
                ui.selectable_value(&mut cur, opt.clone(), opt);
            }
        });
    if cur != prev {
        state.set_with_undo(undo_stack, &item.key, Value::String(cur));
    }
    attach_reset_menu(&resp.response, state, undo_stack, item);
}

fn render_number(ui: &mut Ui, state: &mut AppState, undo_stack: &mut UndoStack, item: &ConfigItem, label_color_fallback: Option<egui::Color32>) {
    let prev = state.get(&item.key).and_then(Value::as_f64).unwrap_or(0.0);
    let mut f = prev;
    labelled_with_key(ui, item, label_color_fallback);
    let resp = ui.add(DragValue::new(&mut f));
    if resp.changed() {
        state.set_with_undo(undo_stack, &item.key, serde_json::json!(f));
    }
    attach_reset_menu(&resp, state, undo_stack, item);
}

fn render_integer(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
) {
    let prev = state.get(&item.key).and_then(Value::as_i64).unwrap_or(0);
    let mut i = prev;
    labelled_with_key(ui, item, label_color_fallback);
    let resp = ui.add(DragValue::new(&mut i));
    if resp.changed() {
        state.set_with_undo(undo_stack, &item.key, serde_json::json!(i));
    }
    attach_reset_menu(&resp, state, undo_stack, item);
}

fn render_string(ui: &mut Ui, state: &mut AppState, undo_stack: &mut UndoStack, item: &ConfigItem, label_color_fallback: Option<egui::Color32>) {
    let mut s = state
        .get(&item.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let prev = s.clone();
    labelled_with_key(ui, item, label_color_fallback);
    // 左侧 label 已说明字段含义,因此 TextEdit 不重复显示 placeholder.
    // text_width:
    //   - None(缺省)→ f32::INFINITY(占满行内剩余空间,响应式跟随窗口宽度).
    //     比 egui 默认 280.0 更适合 1000px+ 的现代窗口.
    //   - Some(0.0) → 紧贴文字(最小宽度)
    //   - Some(正数) → 固定宽度(被 available_width 截断)
    let desired_width = item.text_width.unwrap_or(f32::INFINITY);
    let resp = if item.effective_multiline() {
        let rows = item.effective_multiline_rows();
        ui.add(
            TextEdit::multiline(&mut s)
                .desired_rows(rows as usize)
                .desired_width(desired_width),
        )
    } else {
        ui.add(TextEdit::singleline(&mut s).desired_width(desired_width))
    };
    if s != prev {
        state.set_with_undo(undo_stack, &item.key, Value::String(s));
    }
    attach_reset_menu(&resp, state, undo_stack, item);
}
