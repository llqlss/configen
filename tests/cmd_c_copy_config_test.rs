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
    let _ = ctx.run_ui(Default::default(), |ui| {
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

    let out = ctx.run_ui(input, |ui| {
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
    let out = ctx.run_ui(input, |ui| {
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

    let _ = ctx.run_ui(input, |ui| {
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
// 纯函数:焦点 / 事件判定
// =============================================================================

#[test]
fn copies_config_when_copy_event_arrives_without_text_focus() {
    assert!(should_copy_config(true, false));
}

#[test]
fn does_not_copy_config_while_a_text_editor_has_focus() {
    assert!(
        !should_copy_config(true, true),
        "焦点在字段里时,Cmd+C 属于 TextEdit"
    );
}

#[test]
fn does_not_copy_config_without_the_event() {
    assert!(!should_copy_config(false, false));
}
