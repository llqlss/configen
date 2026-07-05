use egui::{ComboBox, DragValue, FontId, Response, TextEdit, Ui};
use serde_json::Value;

use crate::schema::{ConfigItem, ConfigType};
use crate::state::{AppState, UndoStack};

/// 取 item 的当前 value（None 时返回 Value::Null）
pub fn current_value(state: &AppState, item: &ConfigItem) -> Value {
    state.get(&item.key).cloned().unwrap_or(Value::Null)
}

/// 渲染单个配置项。
/// 控件变更时通过 `set_with_undo` 自动记录撤销快照（无变化不入栈）。
/// 每个控件都支持右键菜单"重置为默认"。
pub fn render_item(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
) {
    with_size(ui, item.label_font_size(), |ui| {
        ui.horizontal(|ui| {
            match item.r#type {
                ConfigType::Boolean => render_bool(ui, state, undo_stack, item),
                ConfigType::StringEnum => render_enum(ui, state, undo_stack, item),
                ConfigType::Number => render_number(ui, state, undo_stack, item),
                ConfigType::Integer => render_integer(ui, state, undo_stack, item),
                ConfigType::String => render_string(ui, state, undo_stack, item),
            }
        });
    });
}

/// 临时把 ui 的字体 + 控件高度改成指定字号，闭包结束后还原。
/// - size=None → 不改 style（等同普通调用）
/// - size=Some(sz) → override_font_id = FontId::proportional(sz)
///   + interact_size.y 按比例放大（保持视觉协调）
/// 临时把 ui 的字体改成指定字号，闭包结束后还原。
/// 只改 override_font_id，不动 interact_size.y（之前改过 height 引发 layout 不稳定问题）。
/// - size=None → 不改 style（等同普通调用）
/// - size=Some(sz) → override_font_id = FontId::proportional(sz)
fn with_size<R>(ui: &mut Ui, size: Option<f32>, f: impl FnOnce(&mut Ui) -> R) -> R {
    let Some(sz) = size else {
        return f(ui);
    };
    let font = FontId::proportional(sz);
    let saved_font = ui.style().override_font_id.clone();
    ui.style_mut().override_font_id = Some(font);
    let r = f(ui);
    ui.style_mut().override_font_id = saved_font;
    r
}


/// 在 label 上挂 hover 提示（显示字段 key，方便用户复制给代码引用）。
/// 应用 schema 配置的 size（label 字号）和 color（label 文字色）。
fn labelled_with_key(ui: &mut Ui, item: &ConfigItem) {
    let mut text = egui::RichText::new(&item.label);
    if let Some(sz) = item.label_font_size() {
        text = text.size(sz);
    }
    if let Some(c) = item.label_color() {
        text = text.color(c);
    }
    ui.label(text).on_hover_text(format!("key: {}", item.key));
}

/// 在 response 上挂"重置为默认"右键菜单。
/// 只在当前值 != default 时显示菜单项（否则没意义）。
fn attach_reset_menu(resp: &Response, state: &mut AppState, undo_stack: &mut UndoStack, item: &ConfigItem) {
    let current = state.get(&item.key);
    let is_default = current.map(|v| v == &item.default).unwrap_or(false);
    if is_default {
        return;
    }
    resp.context_menu(|ui| {
        if ui.button("重置为默认").clicked() {
            state.set_with_undo(undo_stack, &item.key, item.default.clone());
        }
    });
}

fn render_bool(ui: &mut Ui, state: &mut AppState, undo_stack: &mut UndoStack, item: &ConfigItem) {
    let mut b = state
        .get(&item.key)
        .and_then(Value::as_bool)
        .unwrap_or(false);
    // label 在左、checkbox 在右，与其他类型保持一致
    // （Checkbox widget 自带的 label 画在勾选框右侧，破坏布局对齐）
    labelled_with_key(ui, item);
    let resp = ui.checkbox(&mut b, "");
    if resp.changed() {
        state.set_with_undo(undo_stack, &item.key, Value::Bool(b));
    }
    attach_reset_menu(&resp, state, undo_stack, item);
}

fn render_enum(ui: &mut Ui, state: &mut AppState, undo_stack: &mut UndoStack, item: &ConfigItem) {
    let options = item.options.clone().unwrap_or_default();
    let prev = state
        .get(&item.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut cur = prev.clone();
    labelled_with_key(ui, item);
    let resp = ComboBox::from_id_salt(&item.key)
        .selected_text(cur.clone())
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

fn render_number(ui: &mut Ui, state: &mut AppState, undo_stack: &mut UndoStack, item: &ConfigItem) {
    let prev = state
        .get(&item.key)
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let mut f = prev;
    labelled_with_key(ui, item);
    let resp = ui.add(DragValue::new(&mut f));
    if resp.changed() {
        state.set_with_undo(undo_stack, &item.key, serde_json::json!(f));
    }
    attach_reset_menu(&resp, state, undo_stack, item);
}

fn render_integer(ui: &mut Ui, state: &mut AppState, undo_stack: &mut UndoStack, item: &ConfigItem) {
    let prev = state
        .get(&item.key)
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let mut i = prev;
    labelled_with_key(ui, item);
    let resp = ui.add(DragValue::new(&mut i));
    if resp.changed() {
        state.set_with_undo(undo_stack, &item.key, serde_json::json!(i));
    }
    attach_reset_menu(&resp, state, undo_stack, item);
}

fn render_string(ui: &mut Ui, state: &mut AppState, undo_stack: &mut UndoStack, item: &ConfigItem) {
    let mut s = state
        .get(&item.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let prev = s.clone();
    labelled_with_key(ui, item);
    // 不设 hint_text：左侧 label 已说明字段含义；空内容时不再用 placeholder
    // 重复显示 label（之前会和 label 形成两处相同文字的视觉干扰）
    // multiline → 多行 TextEdit（适合大段文本，如配置 JSON / 模板）
    let resp = if item.multiline {
        ui.add(TextEdit::multiline(&mut s).desired_rows(4))
    } else {
        ui.add(TextEdit::singleline(&mut s))
    };
    if s != prev {
        state.set_with_undo(undo_stack, &item.key, Value::String(s));
    }
    attach_reset_menu(&resp, state, undo_stack, item);
}
