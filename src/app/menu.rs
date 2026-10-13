//! 顶部菜单栏渲染(File / Edit / View).

use eframe::egui;

use super::notifications;
use super::{ConfigApp, ToastKind};
use crate::io::SchemaSource;

/// 渲染顶部菜单栏并处理点击事件.
pub fn render_menu_bar(app: &mut ConfigApp, ui: &mut egui::Ui) {
    egui::MenuBar::new().ui(ui, |ui| {
        // 先快照 active session 的少量只读字段,避免每个按钮都查一遍 HashMap.
        // mut 操作仍走 active_or_legacy_session_mut.
        let snapshot = app.active_or_legacy_session().map(|s| {
            (
                matches!(s.source, SchemaSource::File(_)),
                app.is_manual_mode(),
                s.manual_pending,
                s.undo_stack.can_undo(),
                s.undo_stack.can_redo(),
            )
        });
        let (has_file_source, manual_mode, manual_pending, can_undo, can_redo) =
            snapshot.unwrap_or((false, false, false, false, false));

        // 这里曾经有一条 `Open` —— 选一个文件当 output 路径.它被移除了:那条路径
        // 是运行期唯一能改 `output_path` 的入口,而"菜单里选个文件"对 output 这种
        // 由 schema 声明的东西来说是个说不清含义的动作(选中的是新的写盘目标?
        // 还是换一份配置读?).现在 output 路径只在启动期从 `output.path` /
        // `--output` 读一次,要改就改 schema —— 那是它唯一的声明处.
        ui.menu_button("File", |ui| file_menu_contents(app, ui, has_file_source));
        ui.menu_button("Edit", |ui| {
            if manual_mode {
                let apply_label = if manual_pending {
                    "Apply"
                } else {
                    "Apply (无可用)"
                };
                let apply_shortcut = if cfg!(target_os = "macos") {
                    "⌘S"
                } else {
                    "Ctrl+S"
                };
                if ui
                    .add(egui::Button::new(apply_label).shortcut_text(apply_shortcut))
                    .clicked()
                {
                    app.apply_now();
                    ui.close();
                }
                ui.separator();
            }
            let undo_label = if can_undo {
                "撤销"
            } else {
                "撤销 (无可用)"
            };
            if ui.button(undo_label).clicked() {
                app.undo_via_menu();
                ui.close();
            }
            let redo_label = if can_redo {
                "重做"
            } else {
                "重做 (无可用)"
            };
            if ui.button(redo_label).clicked() {
                app.redo_via_menu();
                ui.close();
            }
            ui.separator();
            // 与下面那条同源:一个把生成结果拿走,一个把生成结果看一眼.
            // 都放在 Edit 而不是 View —— View 管的是"表单怎么显示",这两条管的是"会写出什么".
            let preview_label = if app.show_preview {
                "关闭生成结果预览"
            } else {
                "预览生成结果"
            };
            if ui.button(preview_label).clicked() {
                app.show_preview = !app.show_preview;
                ui.close();
            }
            if ui.button("复制当前配置 (JSON)").clicked() {
                app.copy_config_json(ui.ctx());
                ui.close();
            }
            if ui.button("重置全部为默认").clicked() {
                if let Some(s) = app.active_or_legacy_session_mut() {
                    s.state.reset(&s.schema);
                    s.undo_stack = crate::state::UndoStack::new();
                    s.mark_dirty();
                }
                notifications::show_toast(app, "已重置全部为默认", ToastKind::Info);
                ui.close();
            }
        });
        ui.menu_button("View", |ui| view_menu_contents(app, ui));
    });
}

/// File 子菜单的内容.
///
/// 与 [`view_menu_contents`] 同款理由从 `menu_button` 的闭包里抽出来:菜单内容要点击
/// 才展开,而点击注入在这台机器上被辅助功能权限挡住(macOS),内联在闭包里等于这部分
/// 没有任何无头验证的手段.分隔线尤其如此 —— 它不产生任何 `Shape::Text`,
/// [`crate::app::test_support::rendered_texts`] 对它是完全无感的.
///
/// `has_file_source` 由调用方传进来(而不是在这里现查 session):它决定的是
/// **菜单顶上要不要先画一行**,而这件事有两个必须同时发生的后果 —— 少一项、
/// 少一条分隔线.以前写成 `if has_file_source && button(...)` 再接一条无条件的
/// `ui.separator()`:菜单里还有 `Open` 时那条线上面总归有东西,`Open` 移除之后,
/// 内置 schema(找不到 schema 文件时的首次启动)就成了"菜单顶上孤零零一条横线".
fn file_menu_contents(app: &mut ConfigApp, ui: &mut egui::Ui, has_file_source: bool) {
    if has_file_source {
        if ui.button("重载 schema").clicked() {
            app.reload_active_schema();
            ui.close();
        }
        ui.separator();
    }
    // 与「重载 schema」放一起:两条都是"把当前这份文件交给程序看一眼"——
    // 一条看它能不能解析,一条看它有没有会让运行时静默改掉/丢掉的东西.
    if ui.button("检查 schema…").clicked() {
        super::modals::open_lint_window(app);
        ui.close();
    }
}

/// View 子菜单的内容.
///
/// 从 `menu_button` 的闭包里抽出来,是为了让它**可被渲染测试直接调用** ——
/// 菜单内容要点击才展开,而点击注入在这台机器上被辅助功能权限挡住(macOS),
/// 内联在闭包里就等于这部分没有任何无头验证的手段.
fn view_menu_contents(app: &mut ConfigApp, ui: &mut egui::Ui) {
    // 勾选态而不是普通按钮:这是「当前是否在过滤」的开关,用户需要一眼看出状态.
    if ui
        .checkbox(&mut app.only_modified, "只看已修改字段")
        .changed()
    {
        // 打开过滤时必须把过滤条一并显示出来 —— 它是关掉这个过滤的唯一入口,
        // 字段凭空消失而界面上没有任何提示是最糟的状态.
        if app.only_modified && app.search_query.is_none() {
            app.search_query = Some(String::new());
        }
        ui.close();
    }
    if ui.button("展开全部分组").clicked() {
        app.force_groups_open = Some(true);
        ui.close();
    }
    if ui.button("折叠全部分组").clicked() {
        app.force_groups_open = Some(false);
        ui.close();
    }
    ui.separator();
    zoom_menu_buttons(ui);
    ui.separator();
    if ui.button("帮助").clicked() {
        app.show_help = !app.show_help;
        ui.close();
    }
}

/// View 菜单里的缩放三项.
///
/// 键盘路径(`Cmd/Ctrl` + `+` / `-` / `0`)是 egui 自带的,`Options::zoom_with_keyboard`
/// 默认就开着 —— 也就是说这个能力**一直存在,只是界面上没有任何入口**,小屏或视力
/// 受限的用户无从发现.
///
/// 动作直接调 [`egui::gui_zoom::zoom_in`] / [`egui::gui_zoom::zoom_out`],不自己写
/// `zoom_factor + 0.1`:增量、钳制范围(0.2~5.0)、保留一位小数这些规则 egui 里只有
/// 一份实现,自己抄一遍就会出现「菜单点两下 ≠ 键盘按两下」这种只在边界上暴露的漂移.
///
/// 快捷键提示从 [`egui::gui_zoom::kb_shortcuts`] 取,同样是"显示的就是实际绑定的那个".
/// `zoom_with_keyboard` 若被关掉,提示就不再画 —— 标着一个按了没反应的快捷键比不标更糟.
fn zoom_menu_buttons(ui: &mut egui::Ui) {
    use egui::gui_zoom::{kb_shortcuts, zoom_in, zoom_out};
    let ctx = ui.ctx().clone();
    let show_shortcut = ctx.options(|o| o.zoom_with_keyboard);
    let button = |ui: &mut egui::Ui, label: &str, sc: &egui::KeyboardShortcut| {
        let btn = egui::Button::new(label);
        let btn = if show_shortcut {
            btn.shortcut_text(ctx.format_shortcut(sc))
        } else {
            btn
        };
        ui.add(btn).clicked()
    };
    if button(ui, "放大", &kb_shortcuts::ZOOM_IN) {
        zoom_in(&ctx);
        ui.close();
    }
    if button(ui, "缩小", &kb_shortcuts::ZOOM_OUT) {
        zoom_out(&ctx);
        ui.close();
    }
    if button(ui, "重置缩放", &kb_shortcuts::ZOOM_RESET) {
        ctx.set_zoom_factor(1.0);
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_frame::RunUiHeadless;
    use crate::app::test_support::{count_hlines, rendered_texts};

    /// 渲染一次 File 子菜单,返回画出来的东西.
    fn render_file_menu(app: &mut ConfigApp, has_file_source: bool) -> egui::FullOutput {
        let ctx = egui::Context::default();
        ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            file_menu_contents(app, ui, has_file_source);
        })
    }

    /// File 子菜单:两项画得出来,而且**分隔线的条数跟着上面那一项走**.
    ///
    /// 只断言文字是不够的 —— 分隔线不产生任何 `Shape::Text`,文字全对而菜单顶上多一条
    /// 孤零零的横线,`rendered_texts` 一个字都不会说.`Open` 移除之后那正是真实发生过的
    /// 样子:内置 schema(找不到 schema 文件时的首次启动)没有「重载 schema」,
    /// 而无条件的 `ui.separator()` 照画.
    #[test]
    fn file_menu_separator_follows_the_reload_item() {
        let mut app = ConfigApp::new_for_test();

        // File 来源:两项都在,线在「重载 schema」下面.
        let out = render_file_menu(&mut app, true);
        let joined = rendered_texts(&out.shapes).join("\n");
        assert!(
            joined.contains("重载 schema"),
            "少了「重载 schema」:\n{joined}"
        );
        assert!(
            joined.contains("检查 schema…"),
            "少了「检查 schema…」:\n{joined}"
        );
        assert_eq!(
            count_hlines(&out.shapes),
            1,
            "有「重载 schema」→ 正好一条分隔线:\n{joined}"
        );

        // 内置 schema:没有「重载 schema」,也就不能留下一条线挂在菜单顶上.
        let out = render_file_menu(&mut app, false);
        let joined = rendered_texts(&out.shapes).join("\n");
        assert!(
            !joined.contains("重载 schema"),
            "内置 schema 没有源文件可重载:\n{joined}"
        );
        assert!(joined.contains("检查 schema…"), "哪一项都不该少:\n{joined}");
        assert_eq!(
            count_hlines(&out.shapes),
            0,
            "没有「重载 schema」→ 顶上不能挂一条孤零零的分隔线:\n{joined}"
        );
    }

    /// View 子菜单里那几项**真的画出来了**.
    ///
    /// 菜单内容要点击才展开,而点击注入被 macOS 辅助功能权限挡住,所以这部分只能靠
    /// 直接渲染子菜单内容来验 —— 这正是把 `view_menu_contents` 从闭包里抽出来的原因.
    /// 抽出来之前,"菜单项名字写错 / 某项根本没 add" 这类问题是没有任何无头手段能发现的.
    #[test]
    fn view_menu_contents_render_their_labels() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        let out = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            view_menu_contents(&mut app, ui);
        });
        let joined = rendered_texts(&out.shapes).join("\n");
        for label in [
            "只看已修改字段",
            "展开全部分组",
            "折叠全部分组",
            "放大",
            "缩小",
            "重置缩放",
            "帮助",
        ] {
            assert!(
                joined.contains(label),
                "View 菜单里没有「{label}」:\n{joined}"
            );
        }
    }
}
