//! 顶部菜单栏渲染(File / Edit / View).

use eframe::egui;

use super::ConfigApp;
use crate::i18n::{Lang, t};
use crate::io::SchemaSource;

/// 渲染顶部菜单栏并处理点击事件.
pub fn render_menu_bar(app: &mut ConfigApp, ui: &mut egui::Ui) {
    // 语言先落地成一个 copy:下面几个子菜单内容都拿 `&mut app`,而 `app.lang` 也是
    // app 的一部分 —— 在同一句里既借 app 又读它的字段,借用检查器不会答应.
    let lang = app.lang;
    egui::MenuBar::new().ui(ui, |ui| {
        // 先快照 active session 的少量只读字段,避免每个按钮都查一遍 HashMap.
        // mut 操作仍走 active_or_legacy_session_mut.
        let snapshot = app.active_or_legacy_session().map(|s| {
            (
                matches!(s.source, SchemaSource::File(_)),
                s.undo_stack.can_undo(),
                s.undo_stack.can_redo(),
            )
        });
        let (has_file_source, can_undo, can_redo) = snapshot.unwrap_or((false, false, false));

        // 这里曾经有一条 `Open` —— 选一个文件当 output 路径.它被移除了:那条路径
        // 是运行期唯一能改 `output_path` 的入口,而"菜单里选个文件"对 output 这种
        // 由 schema 声明的东西来说是个说不清含义的动作(选中的是新的写盘目标?
        // 还是换一份配置读?).现在 output 路径只在启动期从 `output.path` /
        // `--output` 读一次,要改就改 schema —— 那是它唯一的声明处.
        ui.menu_button(t(lang, "menu.file"), |ui| {
            file_menu_contents(app, ui, has_file_source)
        });
        ui.menu_button(t(lang, "menu.edit"), |ui| {
            // 这里曾经有一条 `Apply`(manual 模式专属,⌘S).它被移除了:同一个动作
            // 在界面上有三个入口(状态栏按钮 / ⌘S / ⌘Enter),而菜单里那一条是唯一
            // 不显示状态的一条 —— 它只能靠文案写「(无可用)」来表达"没什么可应用",
            // 而状态栏那个按钮是真的置灰.状态栏那个还在,而且挪到了右下角.
            let undo_label = if can_undo {
                t(lang, "menu.edit.undo")
            } else {
                t(lang, "menu.edit.undo_disabled")
            };
            if ui.button(undo_label).clicked() {
                app.undo_via_menu(ui.ctx());
                ui.close();
            }
            let redo_label = if can_redo {
                t(lang, "menu.edit.redo")
            } else {
                t(lang, "menu.edit.redo_disabled")
            };
            if ui.button(redo_label).clicked() {
                app.redo_via_menu(ui.ctx());
                ui.close();
            }
            ui.separator();
            // 与下面那条同源:一个把生成结果拿走,一个把生成结果看一眼.
            // 都放在 Edit 而不是 View —— View 管的是"表单怎么显示",这两条管的是"会写出什么".
            let preview_label = if app.show_preview {
                t(lang, "menu.edit.preview_hide")
            } else {
                t(lang, "menu.edit.preview_show")
            };
            if ui.button(preview_label).clicked() {
                app.show_preview = !app.show_preview;
                ui.close();
            }
            if ui.button(t(lang, "menu.edit.copy_config")).clicked() {
                app.copy_config(ui.ctx());
                ui.close();
            }
            if ui.button(t(lang, "menu.edit.reset_all")).clicked() {
                // 只挂确认框,真正动手在 `confirm_reset_all` —— 这条会清空撤销栈,
                // auto 模式下 debounce 一到就把默认值写进用户的配置文件.
                app.request_reset_all();
                ui.close();
            }
        });
        ui.menu_button(t(lang, "menu.view"), |ui| view_menu_contents(app, ui));
        ui.menu_button(t(lang, "menu.language"), |ui| {
            language_menu_contents(app, ui)
        });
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
    let lang = app.lang;
    if has_file_source {
        if ui.button(t(lang, "menu.file.reload_schema")).clicked() {
            app.reload_active_schema();
            ui.close();
        }
        ui.separator();
    }
    // 与「重载 schema」放一起:两条都是"把当前这份文件交给程序看一眼"——
    // 一条看它能不能解析,一条看它有没有会让运行时静默改掉/丢掉的东西.
    if ui.button(t(lang, "menu.file.check_schema")).clicked() {
        super::modals::open_lint_window(app);
        ui.close();
    }
    // 紧挨着放:同样是把"当前这份文件"交给程序看一眼,只是对象换成配置文件.
    if ui.button(t(lang, "menu.file.check_config")).clicked() {
        super::modals::open_config_check(app);
        ui.close();
    }
    // 最底部用分隔线隔开:这是改系统状态的一次性安装动作,与上面三条
    // "看一眼当前文件"不是一类.安装进行中(osascript 在等密码)置灰.
    ui.separator();
    let enabled = app.cli_install_rx.is_none();
    let response = ui.add_enabled(enabled, egui::Button::new(t(lang, "menu.file.install_cli")));
    if response.clicked() {
        app.start_cli_install();
        ui.close();
    }
}

/// View 子菜单的内容.
///
/// 从 `menu_button` 的闭包里抽出来,是为了让它**可被渲染测试直接调用** ——
/// 菜单内容要点击才展开,而点击注入在这台机器上被辅助功能权限挡住(macOS),
/// 内联在闭包里就等于这部分没有任何无头验证的手段.
fn view_menu_contents(app: &mut ConfigApp, ui: &mut egui::Ui) {
    let lang = app.lang;
    // 勾选态而不是普通按钮:这是「当前是否在过滤」的开关,用户需要一眼看出状态.
    if ui
        .checkbox(&mut app.only_modified, t(lang, "menu.view.only_modified"))
        .changed()
    {
        // 打开过滤时必须把过滤条一并显示出来 —— 它是关掉这个过滤的唯一入口,
        // 字段凭空消失而界面上没有任何提示是最糟的状态.
        if app.only_modified && app.search_query.is_none() {
            app.search_query = Some(String::new());
        }
        ui.close();
    }
    if ui.button(t(lang, "menu.view.expand_all")).clicked() {
        app.force_groups_open = Some(true);
        ui.close();
    }
    if ui.button(t(lang, "menu.view.collapse_all")).clicked() {
        app.force_groups_open = Some(false);
        ui.close();
    }
    let profiles: Vec<(String, String)> = app
        .active_or_legacy_session()
        .map(|s| {
            s.schema
                .profiles
                .iter()
                .map(|(name, p)| {
                    (
                        name.clone(),
                        p.label.clone().unwrap_or_else(|| name.clone()),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    if !profiles.is_empty() {
        ui.menu_button(t(lang, "menu.view.profiles"), |ui| {
            for (name, label) in &profiles {
                if ui.button(label).clicked() {
                    app.apply_profile(name);
                    ui.close();
                }
            }
        });
        ui.separator();
    }
    let recipes: Vec<(String, String)> = app
        .active_or_legacy_session()
        .map(|s| {
            s.schema
                .recipes
                .iter()
                .map(|(name, r)| {
                    (
                        name.clone(),
                        r.label.clone().unwrap_or_else(|| name.clone()),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    if !recipes.is_empty() {
        ui.menu_button(t(lang, "menu.view.recipes"), |ui| {
            for (name, label) in &recipes {
                if ui.button(label).clicked() {
                    app.apply_recipe(name);
                    ui.close();
                }
            }
        });
        ui.separator();
    }
    zoom_menu_buttons(ui, lang);
    ui.separator();
    // 只在 debug 构建里有这一项(整个 `inspector` 模块同款门禁):它给的是 egui 内部的
    // Style / 输入输出状态,面向"这个颜色解析成了什么"这类改代码的人才会问的问题.
    #[cfg(debug_assertions)]
    {
        if ui.button(t(lang, "menu.view.inspector")).clicked() {
            app.show_inspector = !app.show_inspector;
            ui.close();
        }
        ui.separator();
    }
    if ui.button(t(lang, "menu.view.help")).clicked() {
        app.show_help = !app.show_help;
        ui.close();
    }
}

/// Language 子菜单的内容.
///
/// 与 [`view_menu_contents`] 同款理由从闭包里抽出来:菜单内容要点击才展开,
/// 而点击注入被 macOS 辅助功能权限挡住 —— 不抽出来,这部分就没有任何无头验证手段.
fn language_menu_contents(app: &mut ConfigApp, ui: &mut egui::Ui) {
    // 两项都**用自己的语言**取词(`Lang::Zh` 取 "中文"、`Lang::En` 取 "English"),
    // 而不是当前语言:界面已经切到看不懂的那种语言时,用户靠这两行找回自己那一项 ——
    // 若「中文」跟着翻成 "Chinese",最需要它的人恰好找不到它.
    if ui
        .radio_value(&mut app.lang, Lang::Zh, t(Lang::Zh, "lang.zh"))
        .clicked()
    {
        ui.close();
    }
    if ui
        .radio_value(&mut app.lang, Lang::En, t(Lang::En, "lang.en"))
        .clicked()
    {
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
fn zoom_menu_buttons(ui: &mut egui::Ui, lang: Lang) {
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
    if button(ui, t(lang, "menu.view.zoom_in"), &kb_shortcuts::ZOOM_IN) {
        zoom_in(&ctx);
        ui.close();
    }
    if button(ui, t(lang, "menu.view.zoom_out"), &kb_shortcuts::ZOOM_OUT) {
        zoom_out(&ctx);
        ui.close();
    }
    if button(
        ui,
        t(lang, "menu.view.zoom_reset"),
        &kb_shortcuts::ZOOM_RESET,
    ) {
        ctx.set_zoom_factor(1.0);
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_frame::RunUiHeadless;
    use crate::app::test_support::{
        center_of_label, count_hlines, rendered_text_rects, rendered_texts, shows,
    };

    /// 渲染一次 File 子菜单,返回画出来的东西.
    fn render_file_menu(app: &mut ConfigApp, has_file_source: bool) -> egui::FullOutput {
        let ctx = egui::Context::default();
        ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            file_menu_contents(app, ui, has_file_source);
        })
    }

    /// 「检查配置文件…」不依赖有没有 schema 源文件 —— 有 output 段就查得动,
    /// 而内置 schema 也有 output 段(内置示例 schema 就配了一个).
    #[test]
    fn file_menu_always_offers_the_config_check() {
        let mut app = ConfigApp::new_for_test();
        for has_source in [true, false] {
            let out = render_file_menu(&mut app, has_source);
            let joined = rendered_texts(&out.shapes).join("\n");
            assert!(
                joined.contains("检查配置文件…"),
                "has_file_source={has_source} 时少了「检查配置文件…」:\n{joined}"
            );
        }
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
            2,
            "有「重载 schema」→ 两条分隔线(重载后一条 + 安装命令行工具前一条):\n{joined}"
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
            1,
            "没有「重载 schema」→ 只剩安装命令行工具前那一条,顶上不能挂孤零零的线:\n{joined}"
        );
    }

    /// 「安装命令行工具…」在两种模式下都要有 —— 它不依赖 schema 源文件,
    /// 反而最需要出现在首次启动(内置 schema)那一刻.
    #[test]
    fn file_menu_offers_install_cli() {
        let mut app = ConfigApp::new_for_test();
        for has_source in [true, false] {
            let out = render_file_menu(&mut app, has_source);
            let joined = rendered_texts(&out.shapes).join("\n");
            assert!(
                joined.contains("安装命令行工具…"),
                "has_file_source={has_source} 时少了「安装命令行工具…」:\n{joined}"
            );
        }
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
            "只看非默认值字段",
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
        // 开发者检查器只在 debug 构建里有入口(`inspector` 模块同款门禁)——
        // 这条断言也必须同款门禁,否则 release 下 `make ci` 会红.
        #[cfg(debug_assertions)]
        assert!(
            joined.contains("开发者检查器"),
            "View 菜单里少了开发者检查器:\n{joined}"
        );
    }

    // -------------------------------------------------------------------------
    // 界面语言
    // -------------------------------------------------------------------------

    /// 渲染一次顶层菜单栏,返回画出来的文字.
    ///
    /// 顶层那一排(文件 / 编辑 / 视图 / 语言)不用点击就画得出来;要点击才有内容的
    /// 子菜单另走 `*_menu_contents`,理由见 [`file_menu_contents`] 的文档.
    fn render_menu_bar_texts(app: &mut ConfigApp) -> Vec<String> {
        let ctx = egui::Context::default();
        let out = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_menu_bar(app, ui);
        });
        rendered_texts(&out.shapes)
    }

    /// 换语言时顶层四个标题全跟着走,而且**不留上一门语言的残字**.
    ///
    /// 只钉「英文画出来了」不够:一个把两种语言同时画上去的实现照样能过 ——
    /// 而「换了一半」正是漏改的形态(标题换了、某项忘了).两边一起钉才拦得住.
    #[test]
    fn top_level_menus_follow_the_app_language() {
        let mut app = ConfigApp::new_for_test();

        app.lang = Lang::Zh;
        let zh = render_menu_bar_texts(&mut app);
        for label in ["文件", "编辑", "视图", "语言"] {
            assert!(
                shows(&zh, label),
                "中文界面里顶层菜单没有「{label}」:{zh:?}"
            );
        }
        assert!(!shows(&zh, "File"), "中文界面里还留着英文标题:{zh:?}");

        app.lang = Lang::En;
        let en = render_menu_bar_texts(&mut app);
        for label in ["File", "Edit", "View", "Language"] {
            assert!(
                shows(&en, label),
                "英文界面里顶层菜单没有「{label}」:{en:?}"
            );
        }
        assert!(!shows(&en, "编辑"), "英文界面里还留着中文标题:{en:?}");
    }

    /// File 子菜单的每一项也跟着换语言.
    ///
    /// 顶层换了、子菜单没换是最容易漏的一档 —— 两者在不同的函数里.
    #[test]
    fn file_menu_contents_follow_the_app_language() {
        let mut app = ConfigApp::new_for_test();
        app.lang = Lang::En;

        let out = render_file_menu(&mut app, true);
        let joined = rendered_texts(&out.shapes).join("\n");
        for label in ["Reload Schema", "Check Schema…"] {
            assert!(
                joined.contains(label),
                "英文 File 菜单里没有「{label}」:\n{joined}"
            );
        }
        assert!(
            !joined.contains("重载"),
            "英文 File 菜单里还留着中文:\n{joined}"
        );
    }

    /// View 子菜单同理 —— 包括缩放那三项(它们的文案在另一个函数里).
    #[test]
    fn view_menu_contents_follow_the_app_language() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        app.lang = Lang::En;

        let out = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            view_menu_contents(&mut app, ui);
        });
        let joined = rendered_texts(&out.shapes).join("\n");
        for label in [
            "Only Non-default Fields",
            "Expand All Groups",
            "Collapse All Groups",
            "Zoom In",
            "Zoom Out",
            "Reset Zoom",
            "Help",
        ] {
            assert!(
                joined.contains(label),
                "英文 View 菜单里没有「{label}」:\n{joined}"
            );
        }
        assert!(
            !joined.contains("帮助"),
            "英文 View 菜单里还留着中文:\n{joined}"
        );
    }

    /// 语言菜单里两项**各自用自己的语言写**,切到哪边都不变.
    ///
    /// 这是界面上唯一一处不跟随当前语言的文案,而那正是它的用处:界面已经切到看不懂的
    /// 那种语言时,用户得靠这一行找回自己那一项 —— 若「中文」跟着翻成 "Chinese",
    /// 最需要它的人恰好找不到它.
    #[test]
    fn the_language_items_always_name_themselves_in_their_own_language() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        for lang in [Lang::Zh, Lang::En] {
            app.lang = lang;
            let out = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
                language_menu_contents(&mut app, ui);
            });
            let texts = rendered_texts(&out.shapes);
            assert!(
                shows(&texts, "中文"),
                "{lang:?} 界面里语言菜单没有「中文」:{texts:?}"
            );
            assert!(
                shows(&texts, "English"),
                "{lang:?} 界面里语言菜单没有「English」:{texts:?}"
            );
        }
    }

    /// 点「English」**真的切换语言** —— 断言的是 `app.lang` 变了,不是"画出来了".
    ///
    /// 它钉的是 `radio_value` → `app.lang` 这条接线:绑定写错或接错变量,
    /// 上面那些渲染断言一条都不会红(它们只证明"能按当前语言画对").
    #[test]
    fn clicking_a_language_item_switches_the_app_language() {
        let mut app = ConfigApp::new_for_test();
        app.lang = Lang::Zh;

        let input = |time: f64, events: Vec<egui::Event>| egui::RawInput {
            time: Some(time),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(400.0, 300.0),
            )),
            events,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let _ = ctx.run_ui_headless(input(1.0, vec![]), |ui| {
            language_menu_contents(&mut app, ui);
        });
        let out = ctx.run_ui_headless(input(1.1, vec![]), |ui| {
            language_menu_contents(&mut app, ui);
        });
        let at = center_of_label(&rendered_text_rects(&out.shapes), "English")
            .expect("上一帧里没有「English」这一项 —— 没法点它");

        let btn = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let _ = ctx.run_ui_headless(
            input(
                1.2,
                vec![egui::Event::PointerMoved(at), btn(true), btn(false)],
            ),
            |ui| {
                language_menu_contents(&mut app, ui);
            },
        );

        assert_eq!(app.lang, Lang::En, "点了「English」却没切过去");
    }
}
