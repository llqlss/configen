use std::sync::Arc;
use egui::{ComboBox, DragValue, Response, TextEdit, Ui};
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
        ui.horizontal(|ui| match item.r#type {
            ConfigType::Boolean => render_bool(ui, state, undo_stack, item),
            ConfigType::StringEnum => render_enum(ui, state, undo_stack, item),
            ConfigType::Number => render_number(ui, state, undo_stack, item),
            ConfigType::Integer => render_integer(ui, state, undo_stack, item),
            ConfigType::String => render_string(ui, state, undo_stack, item),
        });
    });
}

/// 临时把 ui 的字体 + 相关 spacing 改成指定字号，闭包结束后还原。
///
/// 改两个东西：
/// 1. text_styles（Body/Button/Small/Monospace 等 FontId.size）—— 文字大小
/// 2. spacing（icon_width / icon_width_inner / interact_size.y / button_padding.y /
///    icon_spacing）—— 控件大小（checkbox box、button 高度、padding 等）
///
/// scale = sz / 13.0（13.0 是 egui 默认 Body 字号）。
/// spacing 按 scale 等比缩放，让 label 和控件（checkbox / ComboBox / DragValue / TextEdit）
/// 在视觉上**等比变大**。
///
/// 为什么用 text_styles 而不是 override_font_id：
/// override_font_id 会强制所有 widget 字号 → 大字号 + 默认 interact_size.y
/// 会让 widget 文字溢出 hitbox → 视觉'点不中'。
/// text_styles 让 widget 按自己 spacing 渲染，layout 稳定。
///
/// 为什么还要改 spacing：
/// egui 的 checkbox 框大小由 spacing.icon_width 决定（不是 text_styles），
/// button/combobox/dragvalue 的 min height 由 interact_size.y 决定。
/// 之前只改 text_styles → label 变大、控件本身大小不变 → 视觉不协调。
/// 暴露给测试用：直接调 with_size 验证 spacing/text_styles 缩放逻辑。
pub fn with_size_for_test<R>(ui: &mut Ui, size: Option<f32>, f: impl FnOnce(&mut Ui) -> R) -> R {
    with_size(ui, size, f)
}

fn with_size<R>(ui: &mut Ui, size: Option<f32>, f: impl FnOnce(&mut Ui) -> R) -> R {
    let Some(sz) = size else {
        return f(ui);
    };
    // 备份原 style（Arc<Style>，clone 廉价）并构造应用了 size 的新 style
    let saved_style = ui.style().clone();
    let mut new_style = (*saved_style).clone();
    apply_size_to_style(&mut new_style, sz);
    // 整个 style 替换（set_style 直接换 Arc，不触发 Arc::make_mut 多次 clone）
    ui.set_style(Arc::new(new_style));

    let r = f(ui);
    // 还原
    ui.set_style(saved_style);
    r
}

/// 把 style 的 text_styles 全部改成 sz，并把 spacing 按 scale 等比缩放。
///
/// 提取出来的纯函数：可以被 `with_size`（闭包内应用）、以及 ComboBox 的
/// `popup_style(StyleModifier)`（popup 渲染时 apply）共用。
///
/// **不**保存也不还原：调用方负责。原 style 中的非 scale 字段（item_spacing、
/// window_margin、override_text_style 等）保持不变。
pub fn apply_size_to_style(style: &mut egui::Style, sz: f32) {
    // 把所有 TextStyle 字号改成 sz
    for (_, font) in style.text_styles.iter_mut() {
        font.size = sz;
    }
    // 按 scale 缩放 spacing（默认 Body 字号 13.0）
    const DEFAULT_BODY_SIZE: f32 = 13.0;
    let scale = sz / DEFAULT_BODY_SIZE;
    let spacing = &mut style.spacing;
    spacing.icon_width *= scale;
    spacing.icon_width_inner *= scale;
    spacing.interact_size.y *= scale;
    spacing.button_padding.y *= scale;
    spacing.icon_spacing *= scale;
}

/// 在 label 上挂 hover 提示（显示字段 key，方便用户复制给代码引用）。
/// 应用 schema 配置的 size（label 字号）和 color（label 文字色）。
fn labelled_with_key(ui: &mut Ui, item: &ConfigItem) {
    // 字号：靠 with_size 改 text_styles["Body"] 自动生效（保持 widget 视觉一致）
    // 颜色：只 label 文字染色（不影响控件）
    let mut text = egui::RichText::new(&item.label);
    if let Some(c) = item.label_color() {
        text = text.color(c);
    }
    ui.label(text).on_hover_text(format!("key: {}", item.key));
}

/// 在 response 上挂"重置为默认"右键菜单。
/// 只在当前值 != default 时显示菜单项（否则没意义）。
///
/// ⚠️ 必须用独立 id 派生 context menu popup！
/// egui 0.35 的 `Memory` 每个视口只缓存 1 个 popup
/// （`Memory::open_popup` 走 `self.popups.insert(viewport_id, ...)`，
///  key 是 viewport 不是 popup_id —— 见 egui-0.35.0/src/memory/mod.rs:1083）。
/// `Response::context_menu` 内部用 `default_response_id(resp) = resp.id.with("popup")`，
/// 而 `ComboBox::widget_to_popup_id(button_id) = button_id.with("popup")`。
/// 当 attach_reset_menu 和 ComboBox 拿到**同一个** `Response`（button_id）时，
/// 两个 popup 共享同一内存 slot：
///   - 左键点击 → ComboBox toggle 打开 → context_menu 立刻关掉
///   - 用户视觉：dropdown 一闪而过 / 完全打不开
///
/// 修复：用 `resp.id.with("__configen_reset_menu")` 派生独立 popup id，
/// 让 context menu 走自己的内存 slot，不再和 ComboBox 抢。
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
    // 独立 id：和 ComboBox 的 `button_id.with("popup")` 区分
    let menu_id = resp.id.with("__configen_reset_menu");
    egui::Popup::context_menu(resp)
        .id(menu_id)
        .show(|ui| {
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

    // popup 候选项字号同步：ComboBox 的 popup 是延迟渲染的（点击后才在 Area 内
    // 打开），那时候 with_size 的 scope 已经退出、style 已经还原。
    // 解决办法：给 ComboBox 设 `popup_style(StyleModifier)`，让 popup 渲染时
    // 同步 apply size 到 popup 自己的 style（不影响外层 ctx style）。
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

fn render_number(ui: &mut Ui, state: &mut AppState, undo_stack: &mut UndoStack, item: &ConfigItem) {
    let prev = state.get(&item.key).and_then(Value::as_f64).unwrap_or(0.0);
    let mut f = prev;
    labelled_with_key(ui, item);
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
) {
    let prev = state.get(&item.key).and_then(Value::as_i64).unwrap_or(0);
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
    //
    // multiline 解析：
    //   - item.multiline = true  → 多行（向后兼容）
    //   - item.multiline_rows.is_some() → 也算多行（隐式开启）
    //
    // text_width：
    //   - None（缺省）→ f32::INFINITY（占满行内剩余空间，响应式跟随窗口宽度）。
    //     比 egui 默认 280.0 更适合 1000px+ 的现代窗口。
    //   - Some(0.0) → 紧贴文字（最小宽度）
    //   - Some(正数) → 固定宽度（被 available_width 截断）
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
