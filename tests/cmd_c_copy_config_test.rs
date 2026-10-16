//! 「系统默认 Cmd+C」这条链路的边界测试.
//!
//! 设计依据(egui 0.35 上游源码):
//!
//! ```text
//! 系统 Cmd+C
//!   -> winit 翻译成 egui::Event::Copy
//!      (egui-winit-0.35.0/src/lib.rs:1000-1015 —— 那里是 `return`,所以
//!       `Key::C` 的键击事件根本不会产生,监听 key_pressed(Key::C) 永远不触发)
//!   -> TextEdit 用 `ui.input(|i| i.filtered_events(..))` **非破坏性**读到它
//!   -> `ctx.copy_text(..)` -> `PlatformOutput::commands` 出现 `OutputCommand::CopyText`
//!   -> eframe 后端写系统剪贴板
//! ```
//!
//! 我们在这条链上只加一件事:焦点不在文本编辑器时复制整份配置.安全性前提是
//! **TextEdit 读事件而不消费事件** —— app 层再读一次不会把事件抢走.
//! `same_copy_event_is_visible_to_both_text_edit_and_app` 钉住了这个前提:
//! 同一帧里 TextEdit 与 app 层都能看到那个 `Event::Copy`.一旦 egui 改成
//! `consume_events`,这个测试会红,提示拦截式实现开始有吃掉字段复制的风险.

use configen::app::ConfigApp;
use configen::app::copy_config::should_copy_config;
use configen::app::test_frame::RunUiHeadless;
use configen::i18n::Lang;
use egui::Event;
use egui::output::OutputCommand;

/// 在配置里找一个必然存在的字段,避免硬编码 schema 细节.
fn first_item_key(app: &ConfigApp) -> String {
    let s = app
        .active_or_legacy_session()
        .expect("new_for_test 必须带一个 legacy session");
    s.schema
        .all_items()
        .first()
        .expect("内置 schema 至少有一个配置项")
        .key
        .clone()
}

fn copy_texts(commands: &[OutputCommand]) -> Vec<String> {
    commands
        .iter()
        .filter_map(|c| match c {
            OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

/// 前置:给一个 TextEdit 拿到焦点,并返回那个 id.
fn focus_a_text_edit(ctx: &egui::Context, scratch: &mut String) -> egui::Id {
    let id = egui::Id::new("focus_probe");
    let _ = ctx.run_ui_headless(Default::default(), |ui| {
        ui.add(egui::TextEdit::singleline(scratch).id(id))
            .request_focus();
    });
    assert!(
        ctx.memory(|m| m.has_focus(id)),
        "前置条件:TextEdit 应已取得焦点"
    );
    id
}

/// 焦点不在文本编辑器时,`Event::Copy` 应把整份配置复制出去(经系统剪贴板命令).
#[test]
fn copy_event_without_focus_copies_whole_config() {
    let mut app = ConfigApp::new_for_test();
    let item_key = first_item_key(&app);
    let mut scratch = String::from("字段里的内容");

    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    input.events.push(Event::Copy);

    let out = ctx.run_ui_headless(input, |ui| {
        // 没有焦点:只是被画出来
        ui.add(egui::TextEdit::singleline(&mut scratch));
        app.handle_clipboard_events(ui.ctx());
    });

    let copies = copy_texts(&out.platform_output.commands);
    assert_eq!(
        copies.len(),
        1,
        "无焦点时按 Cmd+C 应产出恰好一条写系统剪贴板的命令;实际 = {copies:?}"
    );
    assert!(
        copies[0].contains(&item_key),
        "复制出去的内容应是整份配置 JSON(应含字段 {item_key:?});实际 = {:?}",
        copies[0]
    );
}

/// 焦点在文本编辑器时,app 层必须放手 —— 复制选中文本是 TextEdit 的职责.
#[test]
fn copy_event_with_focus_does_not_copy_whole_config() {
    let mut app = ConfigApp::new_for_test();
    let mut scratch = String::from("选中我");
    let ctx = egui::Context::default();
    let id = focus_a_text_edit(&ctx, &mut scratch);

    let mut input = egui::RawInput::default();
    input.events.push(Event::Copy);
    let out = ctx.run_ui_headless(input, |ui| {
        ui.add(egui::TextEdit::singleline(&mut scratch).id(id));
        app.handle_clipboard_events(ui.ctx());
    });

    assert!(
        copy_texts(&out.platform_output.commands).is_empty(),
        "焦点在文本编辑器上时,整份配置复制必须让位给选中文本复制"
    );
}

/// 同一份 `Event::Copy` 必须对 TextEdit 与 app 层**同时可见**.
///
/// 这是「拦截式实现不会吃掉字段复制」的前提。两处都是只读读取
/// (`InputState::filtered_events` / `Context::input`),谁都不消费事件队列.
#[test]
fn same_copy_event_is_visible_to_both_text_edit_and_app() {
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    input.events.push(Event::Copy);

    let _ = ctx.run_ui_headless(input, |ui| {
        let evs = ui.input(|i| i.events.clone());
        assert!(
            evs.iter().any(|e| matches!(e, Event::Copy)),
            "app 层应能读到 Event::Copy;实际 = {evs:?}"
        );
        // TextEdit 走同一份 InputState 的 filtered_events,拿到的也是同一个事件
        let filtered = ui.input(|i| {
            i.filtered_events(&egui::EventFilter::default())
                .into_iter()
                .filter(|e| matches!(e, Event::Copy))
                .count()
        });
        assert_eq!(
            filtered, 1,
            "TextEdit 那条只读路径也必须看到同一个 Copy 事件"
        );
    });
}

// =============================================================================
// 字段内复制(egui 原生路径,我们只负责不干预)
// =============================================================================

fn screen() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))
}

fn raw_input(events: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(screen()),
        events,
        ..Default::default()
    }
}

fn pointer_button(at: egui::Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

/// 用 `render_item` 画一个 string 字段,返回文本 galley 的屏幕矩形.
///
/// 走真实渲染路径而不是裸 `TextEdit`,这样测的是用户实际面对的那个控件.
/// **必须用与后续帧同一个 `screen_rect`** —— 否则量出来的坐标属于另一个视口,
/// 拿去点击会落在控件外面(踩过一次:默认 RawInput 是无限视口).
fn string_field_rect(text: &str) -> egui::Rect {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};

    let schema = parse_schema(&format!(
        r#"{{"configs":[{{"key":"greeting","label":"问候","type":"string","default":{text:?}}}]}}"#
    ));
    let item = schema
        .all_items()
        .into_iter()
        .next()
        .expect("至少一个配置项")
        .clone();
    let mut state = AppState::from_schema(&schema);
    let mut stack = UndoStack::new();
    let ctx = egui::Context::default();

    let out = ctx.run_ui_headless(raw_input(vec![]), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });

    fn find(shape: &egui::Shape, needle: &str, found: &mut Option<egui::Rect>) {
        match shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) => {
                *found = Some(egui::Rect::from_min_size(t.pos, t.galley.size()));
            }
            egui::Shape::Vec(v) => {
                for s in v {
                    find(s, needle, found);
                }
            }
            _ => {}
        }
    }
    let mut rect = None;
    for cs in &out.shapes {
        find(&cs.shape, text, &mut rect);
    }
    rect.expect("字段文本必须被画出来")
}

/// 焦点在 TextEdit 上时,`Event::Copy` 必须**真的**把选中文本写进剪贴板.
///
/// 这条测的是「我们没动的那一半」:egui 原生链路本身是通的.
/// 前面几条只证明了「我们不干预」,不证明「干预之外确实有效果」——
/// 若 egui 哪天不再处理 `Event::Copy`,那几条仍会绿,这条会红.
#[test]
fn drag_selection_then_copy_writes_selection_to_clipboard() {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};

    let value = "hello world foo";
    let schema = parse_schema(&format!(
        r#"{{"configs":[{{"key":"greeting","label":"问候","type":"string","default":{value:?}}}]}}"#
    ));
    let item = schema.all_items().into_iter().next().unwrap().clone();
    let mut state = AppState::from_schema(&schema);
    let mut stack = UndoStack::new();

    let ctx = egui::Context::default();
    let rect = string_field_rect(value);
    let y = rect.center().y;

    // 帧 0:空帧,让本 context 先落一帧(与 render_item_twice 的既有惯例一致)
    let _ = ctx.run_ui_headless(raw_input(vec![]), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });

    // 帧 1:按下(此时指针已在框内)
    let press_at = egui::pos2(rect.left() + 1.0, y);
    let _ = ctx.run_ui_headless(
        raw_input(vec![
            Event::PointerMoved(press_at),
            pointer_button(press_at, true),
        ]),
        |ui| {
            configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
        },
    );

    // 帧 2:拖到 "hello" 之后
    let drag_to = egui::pos2(rect.left() + 45.0, y);
    let _ = ctx.run_ui_headless(raw_input(vec![Event::PointerMoved(drag_to)]), |ui| {
        configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
    });

    // 帧 3:抬起完成选区 + 注入 Cmd+C 等价事件
    let out = ctx.run_ui_headless(
        raw_input(vec![pointer_button(drag_to, false), Event::Copy]),
        |ui| {
            configen::ui::render_item(ui, &mut state, &mut stack, &item, None, None, Lang::Zh);
        },
    );

    let copies = copy_texts(&out.platform_output.commands);
    assert!(
        !copies.is_empty(),
        "选中文本后按 Cmd+C 必须产出写系统剪贴板的命令 —— 这是 egui 原生链,\
         我们没动它;若这里为空,说明上游行为变了,需要重新审视整个方案"
    );
    // 不写死选中了几个字(那取决于字体度量):断言它是原文的**真前缀**,
    // 既能证明「选区非空且来自这个字段」,又不会因字体变化而脆断.
    assert!(
        !copies[0].is_empty() && value.starts_with(&copies[0]) && copies[0] != value,
        "复制出去的应是该字段里被选中的那一段(原文的真前缀);实际 = {:?}",
        copies[0]
    );
}

// =============================================================================
// 复制跟随 output.format
// =============================================================================

/// 给 active session 装一个 output 段(路径指向一个**不存在**的文件 ——
/// TOML 那条路是 read-modify-write,只会去读,不会写).
fn with_output(app: &mut ConfigApp, path: &str, format: configen::schema::OutputFormat) {
    let p = std::path::PathBuf::from(path);
    let s = app
        .active_or_legacy_session_mut()
        .expect("new_for_test 必须带一个 legacy session");
    s.schema.output = Some(configen::schema::OutputConfig {
        path: p.clone(),
        create_parents: true,
        save_mode: configen::schema::SaveMode::Manual,
        auto_save_interval_ms: None,
        reload_policy: configen::schema::ReloadPolicy::None,
        format,
    });
    s.output_path = Some(p);
}

fn copied_text(app: &mut ConfigApp) -> String {
    let ctx = egui::Context::default();
    let out = ctx.run_ui_headless(Default::default(), |ui| {
        app.copy_config(ui.ctx());
    });
    let copies = copy_texts(&out.platform_output.commands);
    assert_eq!(copies.len(), 1, "应当恰好复制一份;实际 = {copies:?}");
    copies.into_iter().next().unwrap()
}

/// `output.format = toml` 的 schema,复制出来必须是 TOML.
///
/// 以前固定复制 JSON,理由是"TOML 用户想贴给别人的通常也是 JSON" —— 贴出来的东西
/// 与落盘那份对不上,而用户正是照着它核对字段名的.
#[test]
fn copy_follows_a_toml_output_format() {
    let mut app = ConfigApp::new_for_test();
    with_output(
        &mut app,
        "/tmp/configen-copy-format-test/out.toml",
        configen::schema::OutputFormat::Toml,
    );
    let item_key = first_item_key(&app);

    let text = copied_text(&mut app);

    assert!(
        !text.trim_start().starts_with('{'),
        "复制出来的还是 JSON:{text}"
    );
    assert!(
        text.contains(&item_key) && text.contains(" = "),
        "TOML 该是 `key = value` 形态,且带上字段 {item_key:?};实际 = {text}"
    );
}

/// JSON 输出的 schema 仍然复制 JSON(默认路径不能因为上面那条而漂移).
#[test]
fn copy_follows_a_json_output_format() {
    let mut app = ConfigApp::new_for_test();
    with_output(
        &mut app,
        "/tmp/configen-copy-format-test/out.json",
        configen::schema::OutputFormat::Json,
    );
    let item_key = first_item_key(&app);

    let text = copied_text(&mut app);

    assert!(
        text.trim_start().starts_with('{'),
        "JSON 输出的 schema 该复制 JSON:{text}"
    );
    assert!(
        text.contains(&format!("\"{item_key}\"")),
        "少了字段 {item_key:?}"
    );
}

// =============================================================================
// 纯函数:焦点 / 事件判定
// =============================================================================

#[test]
fn copies_config_when_copy_event_arrives_without_text_focus() {
    assert!(should_copy_config(true, false, false));
}

#[test]
fn does_not_copy_config_while_a_text_editor_has_focus() {
    assert!(
        !should_copy_config(true, true, false),
        "焦点在字段里时,Cmd+C 属于 TextEdit"
    );
}

/// 有标签选区时同样让位.
///
/// 这一格是**假提示**的来源:标签选区由 egui 在帧末才写进剪贴板,而 app 层写得早,
/// 后端按顺序应用后剪贴板里是选中文字 —— 用户复制对了,toast 却说"已复制当前配置".
#[test]
fn does_not_copy_config_while_a_label_selection_exists() {
    assert!(
        !should_copy_config(true, false, true),
        "有选中文字时,Cmd+C 属于那段文字"
    );
}

#[test]
fn does_not_copy_config_without_the_event() {
    assert!(!should_copy_config(false, false, false));
}

// =============================================================================
// 标签选区:假提示的真实复现
// =============================================================================

/// 在标签里拖出一段选中文字,再按 Cmd+C —— 必须**只有**那一份复制,且不能弹 toast.
///
/// 复现的是这条链:app 层先 `ctx.copy_text(整份配置)`,标签选区由
/// `LabelSelectionState` 在 `on_end_pass` 时又塞进去一条 —— 后端按顺序应用,
/// 剪贴板里最终是选中文字,而 toast 已经在说"已复制当前配置到剪贴板".
///
/// 之前只看 `ctx.text_edit_focused()` 是拦不住的:egui 的标签选区**不取焦点**.
#[test]
fn a_label_selection_wins_over_copying_the_whole_config() {
    let mut app = ConfigApp::new_for_test();
    let text = "hello world foo bar";
    let ctx = egui::Context::default();

    // 帧 1:量出标签的位置(必须与后续帧用同一个 screen_rect).
    let out = ctx.run_ui_headless(raw_input(vec![]), |ui| {
        ui.add(egui::Label::new(text).selectable(true));
    });
    let rect = rendered_text_rect(&out, text).expect("标签该被画出来");
    let y = rect.center().y;

    // 帧 2~3:从行首按下,拖过 "hello wo".
    let press_at = egui::pos2(rect.left() + 1.0, y);
    let _ = ctx.run_ui_headless(
        raw_input(vec![
            Event::PointerMoved(press_at),
            pointer_button(press_at, true),
        ]),
        |ui| {
            ui.add(egui::Label::new(text).selectable(true));
        },
    );
    let drag_to = egui::pos2(rect.left() + 45.0, y);
    let _ = ctx.run_ui_headless(raw_input(vec![Event::PointerMoved(drag_to)]), |ui| {
        ui.add(egui::Label::new(text).selectable(true));
    });

    // 帧 4:抬手 + Cmd+C,并跑 app 层的剪贴板处理(与真实帧顺序一致:
    // 它在控件渲染之前,但标签的那一份要等帧末才入队).
    let out = ctx.run_ui_headless(
        raw_input(vec![pointer_button(drag_to, false), Event::Copy]),
        |ui| {
            ui.add(egui::Label::new(text).selectable(true));
            app.handle_clipboard_events(ui.ctx());
        },
    );

    let copies = copy_texts(&out.platform_output.commands);
    assert_eq!(
        copies.len(),
        1,
        "有选中文字时只该复制那一份;实际 = {copies:?}"
    );
    assert!(
        !copies[0].is_empty() && text.starts_with(&copies[0]) && copies[0] != text,
        "复制出去的应是标签里被选中的那一段(原文的真前缀);实际 = {:?}",
        copies[0]
    );
    assert!(
        app.toast.is_none(),
        "复制的是选中文字,不该弹「已复制当前配置」"
    );
}

/// 找一段文本在帧里被画出来的位置.
fn rendered_text_rect(out: &egui::FullOutput, needle: &str) -> Option<egui::Rect> {
    fn find(shape: &egui::Shape, needle: &str, found: &mut Option<egui::Rect>) {
        match shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) => {
                *found = Some(egui::Rect::from_min_size(t.pos, t.galley.size()));
            }
            egui::Shape::Vec(v) => {
                for s in v {
                    find(s, needle, found);
                }
            }
            _ => {}
        }
    }
    let mut rect = None;
    for cs in &out.shapes {
        find(&cs.shape, needle, &mut rect);
    }
    rect
}
