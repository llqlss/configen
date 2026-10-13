//! 「生成结果预览」窗口 —— 当前配置**会写成什么**。
//!
//! schema 驱动的编辑器有一个绕开的信任问题:用户改的是表单,真正落盘的是另一份东西
//! (点号 key 被摊成嵌套结构、`option_values` 被映射成 value、枚举按 `options` 顺序排列)。
//! 在此之前,想确认「我改的到底写成了什么」只有两条路 —— 菜单里「复制当前配置」把 JSON
//! 丢进剪贴板,或者写盘之后跳出 app 用别的工具打开。
//!
//! 两条渲染路径都**复用写盘那条路**用的函数(`io::render_output`),所以这里显示的内容
//! 与真正落盘的逐字节相同。一个会说谎的预览比没有预览更糟 —— 用户会照着它去核对字段名。
//!
//! 顺带一个副作用是有用的:渲染失败(TOML 拒绝 `null` / 异构数组)在这里就会显示出来,
//! 而不用等到某次自动保存时才失败。

use eframe::egui;

use super::ConfigApp;

/// 预览窗口的初始尺寸.内容再长也不撑高窗口 —— 内部走 ScrollArea.
const PREVIEW_SIZE: [f32; 2] = [660.0, 480.0];

/// 渲染预览窗口(未打开时直接返回).
pub fn render_preview(app: &mut ConfigApp, ctx: &egui::Context) {
    if !app.show_preview {
        return;
    }
    // 先把要显示的东西取齐,再开窗口 —— `Window::show` 的闭包里要 `ctx.copy_text`,
    // 而渲染结果是从 `app` 借出来的,两处借用的生命周期不该缠在一起.
    let Some((text, target, dirty, has_output)) = app.preview_payload() else {
        // 没有打开的 session(比如 manifest 全部加载失败):窗口没有内容可显示,
        // 与其画一个空窗口,不如把它关掉.
        app.show_preview = false;
        return;
    };

    let mut open = true;
    let mut copy = false;
    egui::Window::new("生成结果预览")
        .open(&mut open)
        .collapsible(false)
        .default_size(PREVIEW_SIZE)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if has_output {
                    ui.label(egui::RichText::new("将写入").weak());
                    ui.label(egui::RichText::new(&target).monospace());
                } else {
                    ui.label(
                        egui::RichText::new(
                            "这份 schema 没有 output 段,不会写到任何文件;以下按 JSON 展示当前值.",
                        )
                        .weak(),
                    );
                }
                if dirty {
                    // 显示的是**当前表单**的值,而不是盘上那份.不说清楚的话,
                    // 「预览和文件对不上」会被当成 bug 报上来.
                    ui.label(
                        egui::RichText::new("(含未保存的修改)")
                            .color(egui::Color32::from_rgb(220, 170, 50)),
                    );
                }
            });
            ui.separator();

            match text {
                Ok(body) => {
                    ui.horizontal(|ui| {
                        if ui.button("复制").clicked() {
                            copy = true;
                        }
                        ui.label(
                            egui::RichText::new(format!("{} 行", body.lines().count())).weak(),
                        );
                    });
                    ui.add_space(4.0);
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            // 语法高亮的结果在 egui 内部按 (文本, 语言, 主题) 记忆化,
                            // 每帧重算不额外花钱 —— 所以这里不必自己缓存 LayoutJob.
                            let theme =
                                egui_extras::syntax_highlighting::CodeTheme::from_style(ui.style());
                            let lang = if body.trim_start().starts_with(['{', '[']) {
                                "json"
                            } else {
                                "toml"
                            };
                            let job = egui_extras::syntax_highlighting::highlight(
                                ui.ctx(),
                                ui.style(),
                                &theme,
                                &body,
                                lang,
                            );
                            ui.add(egui::Label::new(job).selectable(true));
                        });
                }
                Err(detail) => {
                    // 渲染不了就是**写盘会失败** —— 这是预览最有价值的一刻,别把它藏起来.
                    ui.add_space(8.0);
                    ui.colored_label(ui.visuals().error_fg_color, "这份配置写不出去:");
                    ui.add_space(4.0);
                    ui.colored_label(ui.visuals().error_fg_color, detail);
                }
            }
        });

    if copy && let Some((Ok(body), ..)) = app.preview_payload() {
        ctx.copy_text(body);
        super::notifications::show_toast(app, "已复制生成结果", super::ToastKind::Success);
    }
    if !open {
        app.show_preview = false;
    }
}

impl ConfigApp {
    /// 取预览要显示的全部内容:`(渲染结果, 目标路径, 是否有未保存修改, 是否配了 output)`.
    ///
    /// 返回 `None` 表示当前没有可预览的 session.
    fn preview_payload(&self) -> Option<(Result<String, String>, String, bool, bool)> {
        let s = self.active_or_legacy_session()?;
        let cfg = s.schema.output.as_ref();
        // 没有 output 段时仍按 JSON 展示当前值 —— 字段值照样存在,看不到反而是藏着掖着.
        let format = cfg
            .map(|o| o.format)
            .unwrap_or(crate::schema::OutputFormat::Json);
        let target = s
            .output_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(未指定 output 路径)".to_string());
        let rendered = crate::io::render_output(
            // TOML 输出是 read-modify-write:传路径,预览里才会带上用户手写的注释.
            s.output_path.as_deref(),
            &s.schema,
            &s.state,
            format,
        );
        Some((rendered, target, s.has_unsaved_changes(), cfg.is_some()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_frame::RunUiHeadless;
    use crate::app::test_support::rendered_texts;

    /// 跑一帧,把预览窗口画出来的**文字**收集起来.
    ///
    /// **推两帧再收**:`egui::Window` 是 `Area`,首帧还在定位 / 定尺寸,画不出东西 ——
    /// 只跑一帧的话断言会变成"窗口里什么都没有",而那是测试自己造成的假象.
    fn render(app: &mut ConfigApp) -> String {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_preview(app, ui.ctx());
        });
        let out = ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            render_preview(app, ui.ctx());
        });
        rendered_texts(&out.shapes).join("\n")
    }

    /// 给 legacy session 配一个确定的 output 路径与格式.
    fn with_output(
        app: &mut ConfigApp,
        path: std::path::PathBuf,
        format: crate::schema::OutputFormat,
    ) {
        let s = app.active_or_legacy_session_mut().unwrap();
        let cfg = s
            .schema
            .output
            .get_or_insert_with(|| crate::schema::OutputConfig {
                path: path.clone(),
                create_parents: true,
                save_mode: crate::schema::SaveMode::Manual,
                auto_save_interval_ms: None,
                reload_policy: crate::schema::ReloadPolicy::None,
                format,
            });
        cfg.path = path.clone();
        cfg.format = format;
        s.output_path = Some(path);
    }

    #[test]
    fn nothing_is_drawn_until_the_window_is_opened() {
        let mut app = ConfigApp::new_for_test();
        assert!(!app.show_preview);
        assert!(
            render(&mut app).is_empty(),
            "没打开预览却画了东西 —— 那会盖在表单上"
        );
    }

    /// 窗口要同时给出**内容**和**落到哪里** —— 只说"这是生成结果"而不说写去哪个文件,
    /// 用户没法对着它去核对盘上那份.
    #[test]
    fn opened_window_shows_the_target_path_and_the_rendered_body() {
        let mut app = ConfigApp::new_for_test();
        let target = std::path::PathBuf::from("/tmp/configen-preview-test/out.json");
        with_output(&mut app, target.clone(), crate::schema::OutputFormat::Json);

        // 正文取 schema 第一个字段的叶子名,它必然出现在序列化结果里.
        let leaf = {
            let s = app.active_or_legacy_session().unwrap();
            let key = s.schema.all_items()[0].key.clone();
            key.rsplit('.').next().unwrap_or(&key).to_string()
        };

        app.show_preview = true;
        let text = render(&mut app);

        assert!(text.contains("生成结果预览"), "窗口标题没画出来:\n{text}");
        assert!(
            text.contains(&target.display().to_string()),
            "没告诉用户会写到哪个文件:\n{text}"
        );
        assert!(
            text.contains(&leaf),
            "正文里没有 `{leaf}`,窗口可能是空的:\n{text}"
        );
    }

    /// 渲染失败 = **写盘会失败**.预览最该说话的就是这一刻,不能画成一个空窗口.
    #[test]
    fn a_value_toml_rejects_is_reported_instead_of_shown_as_empty() {
        let mut app = ConfigApp::new_for_test();
        with_output(
            &mut app,
            std::path::PathBuf::from("/tmp/configen-preview-test/out.toml"),
            crate::schema::OutputFormat::Toml,
        );
        let key = app.active_or_legacy_session().unwrap().schema.all_items()[0]
            .key
            .clone();
        // TOML 没有 null 这个值,写盘那条路会直接拒.
        app.active_or_legacy_session_mut()
            .unwrap()
            .state
            .set(key, serde_json::Value::Null);

        app.show_preview = true;
        let text = render(&mut app);
        assert!(
            text.contains("写不出去"),
            "渲染失败却什么都没说 —— 用户要到某次自动保存才发现:\n{text}"
        );
    }
}
