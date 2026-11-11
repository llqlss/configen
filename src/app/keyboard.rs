//! 快捷键处理:每帧读取一次输入状态.

use eframe::egui;

use super::ConfigApp;
use super::commands::Direction;

/// 是否应切换帮助面板.
///
/// 抽成纯函数是为了让"焦点在文本框时不触发"这条规则可单测 —— 用户在 string 字段里
/// 打问号是常事,误弹出帮助会比不弹更烦人.
///
/// `?` 本身需要 Shift 才能打出,所以不能要求 `!shift`;但要排除 Cmd/Ctrl 组合
/// (macOS 上 Cmd+? 是系统级帮助快捷键,不该被这里吃掉).
pub(crate) fn should_toggle_help(
    pressed: bool,
    text_edit_focused: bool,
    modifiers: &egui::Modifiers,
) -> bool {
    pressed && !text_edit_focused && !modifiers.command && !modifiers.ctrl
}

/// 是否该由 app 层执行撤销/重做.
///
/// **焦点在输入框里时必须让位**:egui 的 `TextEdit` 自己带一个 undoer,并且同样
/// 监听 `Cmd/Ctrl+Z`(`text_edit/builder.rs:1147` 处理 `Key::Z` + COMMAND).
/// 两套历史各退一步,一次按键的效果就不确定了 —— 实测第二次按键会出现「文本框没动,
/// 但全局撤销栈被白白消耗一步」:全局栈里的那一步撤销被应用到了 state,而 TextEdit
/// 的 undoer 同时把它改回原样,净效果是零,历史却少了一条.
///
/// 与 `?` 帮助、`Cmd+C` 走同一条规矩:焦点在字段里时,该键属于字段.
pub fn should_apply_global_undo(pressed: bool, text_edit_focused: bool, can_undo: bool) -> bool {
    pressed && !text_edit_focused && can_undo
}

/// 重做同理,见 [`should_apply_global_undo`].
pub fn should_apply_global_redo(pressed: bool, text_edit_focused: bool, can_redo: bool) -> bool {
    pressed && !text_edit_focused && can_redo
}

/// 每帧 poll 一次所有快捷键,触发对应动作.
pub fn handle_keyboard_input(app: &mut ConfigApp, ctx: &egui::Context) {
    // Esc 关闭最上层临时 UI.
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        // 决策弹窗(`egui::Modal`:告警 / 各确认框)自己消费 Esc —— 这条梯子跑在渲染
        // 之前,必须先让路.不让的话同一次按键会被梯子后面的某一层也接走,变成
        // "Esc 一下关掉两个东西"(例如一并把搜索条收掉).
        if app.any_decision_modal_open() {
            // 交给 `ModalResponse::should_close`.
        } else if app.show_post_save_errors_window {
            app.show_post_save_errors_window = false;
        } else if app.toast.as_ref().is_some_and(|t| t.persistent) {
            // 只有持久 toast 需要 Esc 确认;瞬时 toast 会自动消失,
            // 不能占住梯子的一格 —— 否则它身后的帮助 / 预览要按两次 Esc.
            app.toast = None;
        } else if app.show_help {
            app.show_help = false;
        } else if app.show_preview {
            app.show_preview = false;
        } else if app.show_config_check {
            // 0.44.0 加的「检查配置文件」窗口漏进了这条梯子:帮助 / 预览都能 Esc 关,
            // 唯独它只能去点标题栏的 ×.
            app.show_config_check = false;
        } else if app.show_lint_window {
            // 同款遗漏第二遍:「检查 schema」也是 egui::Window,不消费 Esc.
            app.show_lint_window = false;
        } else if app.search_query.is_some() {
            // 注意:输入框有焦点时,第一下 Esc 会被 egui 的 TextEdit 吃掉(失焦),
            // 第二下才走到这里.这是 egui 的既有行为,不额外处理.
            //
            // 「只看非默认值」必须一起清掉:过滤条是控制它的唯一入口,Esc 收掉过滤条
            // 却留着这个开关,字段就会凭空消失而用户找不到恢复的地方.
            app.search_query = None;
            app.only_modified = false;
        } else if app.form_mode && !app.form_submitted {
            // form 模式:Esc = 取消(关窗),与点标题栏关闭同义.文档承诺了这个入口.
            // 提交后不接:那一侧在等 save action 跑完,提前关会截断后台线程.
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    // 决策弹窗开着时冻结其余快捷键.`egui::Modal` 只消费 Esc,而这段处理跑在渲染
    // 之前、读的是原始 InputState —— 不拦的话,Cmd+1..9 / Cmd+W 会在弹窗背后生效:
    // 在 A 上弹出「重置全部为默认」,切到 B 再点确认,被重置的是 B,而弹窗问的是 A.
    if app.any_decision_modal_open() {
        return;
    }

    let cmd_or_ctrl = if cfg!(target_os = "macos") {
        egui::Modifiers::COMMAND
    } else {
        egui::Modifiers::CTRL
    };
    // 一次性读出所有快捷键状态,多次 ctx.input() 合并为 1 次,
    // 避免每帧多次穿过 input 状态机的 rwlock.
    let (
        undo_pressed,
        redo_pressed,
        reset_all_pressed,
        save_pressed,
        legacy_apply_pressed,
        help_pressed,
        search_pressed,
        close_tab_pressed,
        tab_number,
        modifiers,
    ) = ctx.input(|i| {
        let ctrl = i.modifiers.contains(cmd_or_ctrl);
        (
            ctrl && i.key_pressed(egui::Key::Z) && !i.modifiers.shift,
            ctrl && i.key_pressed(egui::Key::Z) && i.modifiers.shift,
            ctrl && i.key_pressed(egui::Key::R) && i.modifiers.shift,
            // Apply 触发:Cmd/Ctrl+S(主路径)或 Cmd/Ctrl+Enter(legacy).
            ctrl && i.key_pressed(egui::Key::S) && !i.modifiers.shift,
            ctrl && i.key_pressed(egui::Key::Enter) && !i.modifiers.shift,
            // `?` 开 / 关帮助.焦点判定不在这里 —— InputState 拿不到焦点信息.
            i.key_pressed(egui::Key::Questionmark),
            // Cmd/Ctrl+F 开搜索框.已开着就重新聚焦(用户可能刚在字段里点过).
            ctrl && i.key_pressed(egui::Key::F) && !i.modifiers.shift,
            // Cmd/Ctrl+W 关当前 tab / 退出.`!shift` 让出 Cmd+Shift+W
            // (macOS 上那是"关掉全部窗口",留给系统语义).
            ctrl && i.key_pressed(egui::Key::W) && !i.modifiers.shift,
            // Cmd/Ctrl+1..9 切 tab:数字键按下的那一个,1 起.
            // `!shift` 的理由同上:带 Shift 的数字键留给别的用途.
            [
                egui::Key::Num1,
                egui::Key::Num2,
                egui::Key::Num3,
                egui::Key::Num4,
                egui::Key::Num5,
                egui::Key::Num6,
                egui::Key::Num7,
                egui::Key::Num8,
                egui::Key::Num9,
            ]
            .iter()
            .position(|k| ctrl && !i.modifiers.shift && i.key_pressed(*k))
            .map(|n| n + 1),
            i.modifiers,
        )
    });
    // 焦点判定用 `text_edit_focused()` 而非 `egui_wants_keyboard_input()`:后者把
    // "焦点在按钮上"也一并排除,会导致用户在按钮上按 `?` 毫无反应.
    // 它读的是上一帧的焦点,而本函数在当帧控件之前调用,所以拿到的正是"按 `?` 那一刻"
    // 的焦点状态.
    if should_toggle_help(help_pressed, ctx.text_edit_focused(), &modifiers) {
        app.show_help = !app.show_help;
    }
    if search_pressed {
        // 已开着就只重新聚焦 —— 用户按 Cmd/Ctrl+F 通常是想回到搜索框继续输入,
        // 而不是关掉它.
        app.search_query.get_or_insert_with(String::new);
        app.search_focus_pending = true;
    }
    if close_tab_pressed {
        // 还有别的 tab 可关就只关这一个(与侧边栏 × / 右键「关闭 tab」同一条路);
        // 只剩一个(或没有 tab,legacy 模式)时等同于 Cmd/Ctrl+Q —— 走
        // `ViewportCommand::Close`,和点窗口红点完全同一条路,所以关窗前的
        // 未保存确认框照样会弹,这里不自己再做一遍确认.
        match app.active.clone() {
            Some(id) if app.open_tabs.len() > 1 => app.request_close_tab(&id),
            _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }
    if let Some(n) = tab_number {
        app.activate_tab_number(n);
    }
    if (save_pressed || legacy_apply_pressed) && !app.post_save_blocking_active() {
        // post_save blocking 模式下界面已禁用,忽略保存快捷键,避免并发触发第二个写盘.
        if app.is_manual_mode() {
            app.apply_now();
        } else {
            // auto 模式也必须给个反应 —— 沉默是这个键最糟的回应(见 `flush_auto_now`).
            app.flush_auto_now();
        }
    }
    if reset_all_pressed {
        // 不直接动手:这一步会清空撤销栈,auto 模式下 debounce 一到就把默认值写进
        // 用户的配置文件 —— 确认框见 `modals::render_reset_all_confirm`.
        app.request_reset_all();
    }
    let text_edit_focused = ctx.text_edit_focused();
    // 两条路都走 `undo_step`:它自己判"有没有可撤销的",并把改了哪个字段说出来.
    if should_apply_global_undo(undo_pressed, text_edit_focused, true) {
        app.undo_step(Direction::Undo, ctx);
    }
    if should_apply_global_redo(redo_pressed, text_edit_focused, true) {
        app.undo_step(Direction::Redo, ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(command: bool, ctrl: bool) -> egui::Modifiers {
        egui::Modifiers {
            command,
            ctrl,
            ..Default::default()
        }
    }

    #[test]
    fn help_toggles_on_plain_question_mark() {
        assert!(should_toggle_help(true, false, &mods(false, false)));
    }

    /// 焦点在文本框里时不能触发 —— 用户在 string 字段里打问号是常事,
    /// 误弹帮助比不弹更烦人.
    #[test]
    fn help_does_not_toggle_while_typing() {
        assert!(!should_toggle_help(true, true, &mods(false, false)));
    }

    /// Cmd+? / Ctrl+? 是系统级帮助快捷键,不该被这里吃掉.
    #[test]
    fn help_does_not_steal_command_question_mark() {
        assert!(!should_toggle_help(true, false, &mods(true, false)));
        assert!(!should_toggle_help(true, false, &mods(false, true)));
    }

    #[test]
    fn help_does_not_toggle_without_the_key() {
        assert!(!should_toggle_help(false, false, &mods(false, false)));
    }

    // ---- 撤销/重做的焦点让位 ----

    #[test]
    fn global_undo_applies_when_no_text_editor_has_focus() {
        assert!(should_apply_global_undo(true, false, true));
    }

    /// 焦点在输入框里时,`Cmd/Ctrl+Z` 属于 TextEdit 自己的 undoer.
    ///
    /// 两边同时执行会让「一次按键」的效果变成「全局栈退一步 + 字段退一步」,
    /// 实测第二次按键时文本框不动、全局历史却少一条.
    #[test]
    fn global_undo_yields_to_a_focused_text_editor() {
        assert!(!should_apply_global_undo(true, true, true));
    }

    #[test]
    fn global_undo_needs_both_the_key_and_something_to_undo() {
        assert!(!should_apply_global_undo(false, false, true));
        assert!(!should_apply_global_undo(true, false, false));
    }

    #[test]
    fn global_redo_yields_to_a_focused_text_editor() {
        assert!(should_apply_global_redo(true, false, true));
        assert!(!should_apply_global_redo(true, true, true));
        assert!(!should_apply_global_redo(true, false, false));
    }
}
