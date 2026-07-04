use egui::{ComboBox, DragValue, TextEdit, Ui};
use serde_json::Value;

use crate::schema::{ConfigItem, ConfigType};
use crate::state::AppState;

/// 渲染单个配置项。
/// 控件变更时调用 `on_change` 回调（通常是 `mark_dirty`）。
pub fn render_item(ui: &mut Ui, state: &mut AppState, item: &ConfigItem, mut on_change: impl FnMut()) {
    ui.horizontal(|ui| {
        match item.r#type {
            ConfigType::Boolean => render_bool(ui, state, item, &mut on_change),
            ConfigType::StringEnum => render_enum(ui, state, item, &mut on_change),
            ConfigType::Number => render_number(ui, state, item, &mut on_change),
            ConfigType::Integer => render_integer(ui, state, item, &mut on_change),
            ConfigType::String => render_string(ui, state, item, &mut on_change),
        }
    });
}

fn render_bool(ui: &mut Ui, state: &mut AppState, item: &ConfigItem, on_change: &mut dyn FnMut()) {
    let mut b = state
        .get(&item.key)
        .and_then(Value::as_bool)
        .unwrap_or(false);
    // label 在左、checkbox 在右，与其他类型保持一致
    // （Checkbox widget 自带的 label 画在勾选框右侧，破坏布局对齐）
    ui.label(&item.label);
    if ui.checkbox(&mut b, "").changed() {
        state.set(&item.key, Value::Bool(b));
        on_change();
    }
}

fn render_enum(ui: &mut Ui, state: &mut AppState, item: &ConfigItem, on_change: &mut dyn FnMut()) {
    let options = item.options.clone().unwrap_or_default();
    let prev = state
        .get(&item.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut cur = prev.clone();
    ui.label(&item.label);
    ComboBox::from_id_salt(&item.key)
        .selected_text(cur.clone())
        .show_ui(ui, |ui| {
            for opt in &options {
                ui.selectable_value(&mut cur, opt.clone(), opt);
            }
        });
    if cur != prev {
        state.set(&item.key, Value::String(cur));
        on_change();
    }
}

fn render_number(ui: &mut Ui, state: &mut AppState, item: &ConfigItem, on_change: &mut dyn FnMut()) {
    let prev = state
        .get(&item.key)
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let mut f = prev;
    ui.label(&item.label);
    if ui.add(DragValue::new(&mut f)).changed() {
        state.set(&item.key, serde_json::json!(f));
        on_change();
    }
}

fn render_integer(ui: &mut Ui, state: &mut AppState, item: &ConfigItem, on_change: &mut dyn FnMut()) {
    let prev = state
        .get(&item.key)
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let mut i = prev;
    ui.label(&item.label);
    if ui.add(DragValue::new(&mut i)).changed() {
        state.set(&item.key, serde_json::json!(i));
        on_change();
    }
}

fn render_string(ui: &mut Ui, state: &mut AppState, item: &ConfigItem, on_change: &mut dyn FnMut()) {
    let mut s = state
        .get(&item.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let prev = s.clone();
    ui.label(&item.label);
    // 不设 hint_text：左侧 label 已说明字段含义；空内容时不再用 placeholder
    // 重复显示 label（之前会和 label 形成两处相同文字的视觉干扰）
    let resp = ui.add(TextEdit::singleline(&mut s));
    if s != prev {
        state.set(&item.key, Value::String(s));
        on_change();
    }
    let _ = resp;
}
