use egui::{ComboBox, DragValue, TextEdit, Ui};
use serde_json::Value;

use crate::schema::{ConfigItem, ConfigType};
use crate::state::AppState;

pub fn render_item(ui: &mut Ui, state: &mut AppState, item: &ConfigItem) {
    ui.horizontal(|ui| {
        match item.r#type {
            ConfigType::Boolean => render_bool(ui, state, item),
            ConfigType::StringEnum => render_enum(ui, state, item),
            ConfigType::Number => render_number(ui, state, item),
            ConfigType::Integer => render_integer(ui, state, item),
            ConfigType::String => render_string(ui, state, item),
        }
    });
}

fn render_bool(ui: &mut Ui, state: &mut AppState, item: &ConfigItem) {
    let mut b = state
        .get(&item.key)
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if ui.checkbox(&mut b, &item.label).changed() {
        state.set(&item.key, Value::Bool(b));
    }
}

fn render_enum(ui: &mut Ui, state: &mut AppState, item: &ConfigItem) {
    let options = item.options.clone().unwrap_or_default();
    let mut cur = state
        .get(&item.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    ui.label(&item.label);
    ComboBox::from_id_salt(&item.key)
        .selected_text(cur.clone())
        .show_ui(ui, |ui| {
            for opt in &options {
                ui.selectable_value(&mut cur, opt.clone(), opt);
            }
        });
    // ComboBox 直接修改了 cur；每帧同步到 state
    state.set(&item.key, Value::String(cur));
}

fn render_number(ui: &mut Ui, state: &mut AppState, item: &ConfigItem) {
    let mut f = state
        .get(&item.key)
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    ui.label(&item.label);
    if ui.add(DragValue::new(&mut f)).changed() {
        state.set(&item.key, serde_json::json!(f));
    }
}

fn render_integer(ui: &mut Ui, state: &mut AppState, item: &ConfigItem) {
    let mut i = state
        .get(&item.key)
        .and_then(Value::as_i64)
        .unwrap_or(0);
    ui.label(&item.label);
    if ui.add(DragValue::new(&mut i)).changed() {
        state.set(&item.key, serde_json::json!(i));
    }
}

fn render_string(ui: &mut Ui, state: &mut AppState, item: &ConfigItem) {
    let mut s = state
        .get(&item.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let resp = ui.add(TextEdit::singleline(&mut s).hint_text(&item.label));
    ui.label(&item.label);
    if resp.lost_focus()
        || resp.ctx.input(|i| i.key_pressed(egui::Key::Enter))
    {
        state.set(&item.key, Value::String(s.clone()));
    }
    // 持续同步：TextEdit 直接修改 &mut String
    state.set(&item.key, Value::String(s));
}
