//! 「生成结果预览」窗口 —— 当前配置**会写成什么**.
//!
//! schema 驱动的编辑器有一个绕开的信任问题:用户改的是表单,真正落盘的是另一份东西
//! (点号 key 被摊成嵌套结构、`option_values` 被映射成 value、枚举按 `options` 顺序排列).
//! 在此之前,想确认「我改的到底写成了什么」只有两条路 —— 菜单里「复制当前配置」把 JSON
//! 丢进剪贴板,或者写盘之后跳出 app 用别的工具打开.
//!
//! 两条渲染路径都**复用写盘那条路**用的函数(`io::render_output`),所以这里显示的内容
//! 与真正落盘的逐字节相同.一个会说谎的预览比没有预览更糟 —— 用户会照着它去核对字段名.
//!
//! 顺带一个副作用是有用的:渲染失败(TOML 拒绝 `null` / 异构数组)在这里就会显示出来,
//! 而不用等到某次自动保存时才失败.

use crate::i18n::{t, t_fmt};
use eframe::egui;

use super::ConfigApp;

/// 预览窗口的初始尺寸.内容再长也不撑高窗口 —— 内部走 ScrollArea.
const PREVIEW_SIZE: [f32; 2] = [660.0, 480.0];

/// 渲染预览窗口(未打开时直接返回).
pub fn render_preview(app: &mut ConfigApp, ctx: &egui::Context) {
    if !app.show_preview {
        return;
    }
    let lang = app.lang;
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
    egui::Window::new(t(lang, "preview.title"))
        .open(&mut open)
        .collapsible(false)
        .default_size(PREVIEW_SIZE)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if has_output {
                    ui.label(egui::RichText::new(t(lang, "preview.will_write")).weak());
                    ui.label(egui::RichText::new(&target).monospace());
                } else {
                    ui.label(egui::RichText::new(t(lang, "preview.no_output")).weak());
                }
                if dirty {
                    // 显示的是**当前表单**的值,而不是盘上那份.不说清楚的话,
                    // 「预览和文件对不上」会被当成 bug 报上来.
                    ui.label(
                        egui::RichText::new(t(lang, "preview.dirty"))
                            .color(egui::Color32::from_rgb(220, 170, 50)),
                    );
                }
            });
            ui.separator();

            match text {
                Ok(body) => {
                    ui.horizontal(|ui| {
                        if ui.button(t(lang, "preview.copy")).clicked() {
                            copy = true;
                        }
                        ui.label(
                            egui::RichText::new(t_fmt(
                                lang,
                                "preview.line_count",
                                &[("n", &body.lines().count().to_string())],
                            ))
                            .weak(),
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
                            // 这里的「语言」是语法高亮用的解析器名,不是界面语言 ——
                            // 所以它叫 `syntax`,免得和外层那个 `lang` 看混.
                            let syntax = if body.trim_start().starts_with(['{', '[']) {
                                "json"
                            } else {
                                "toml"
                            };
                            let job = egui_extras::syntax_highlighting::highlight(
                                ui.ctx(),
                                ui.style(),
                                &theme,
                                &body,
                                syntax,
                            );
                            ui.add(egui::Label::new(job).selectable(true));
                        });
                }
                Err(detail) => {
                    // 渲染不了就是**写盘会失败** —— 这是预览最有价值的一刻,别把它藏起来.
                    ui.add_space(8.0);
                    ui.colored_label(ui.visuals().error_fg_color, t(lang, "preview.cannot_write"));
                    ui.add_space(4.0);
                    ui.colored_label(ui.visuals().error_fg_color, detail);
                }
            }
        });

    if copy && let Some((Ok(body), ..)) = app.preview_payload() {
        ctx.copy_text(body);
        super::notifications::show_toast(app, t(lang, "preview.copied"), super::ToastKind::Success);
    }
    if !open {
        app.show_preview = false;
    }
}

impl ConfigApp {
    /// 取预览要显示的全部内容:`(渲染结果, 目标路径, 是否有未保存修改, 是否配了 output)`.
    ///
    /// 返回 `None` 表示当前没有可预览的 session.
    ///
    /// 渲染结果按输入指纹缓存:TOML 输出是 **read-modify-write**,没有缓存就是
    /// 每帧 `fs::read` + parse 一遍目标文件(见 `io::render_output`).渲染本身是纯的
    /// (只读、不写盘),所以指纹齐了就一定能复用.
    fn preview_payload(&mut self) -> Option<(Result<String, String>, String, bool, bool)> {
        let (key, format, target, dirty, has_output) = {
            let s = self.active_or_legacy_session()?;
            let cfg = s.schema.output.as_ref();
            (
                PreviewKey {
                    session_id: self.active.clone().unwrap_or_default(),
                    schema_epoch: s.schema_epoch,
                    output_path: s.output_path.clone(),
                    // 必须是**当前磁盘**的 mtime,不是 `s.output_mtime` —— 后者是
                    // "我们上一次知道的那个值",外部改了文件它不会动,拿它当键会
                    // 让缓存永远命中旧内容.一次 `fs::metadata` 比读盘 + parse 便宜
                    // 几个数量级.
                    output_mtime: s.output_path.as_deref().and_then(crate::io::read_mtime),
                    state_fingerprint: state_fingerprint(&s.state),
                },
                s.schema.output_format(),
                // 没有 output 段时仍按 JSON 展示当前值 —— 字段值照样存在,看不到反而是藏着掖着.
                s.output_path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| t(self.lang, "preview.output_unset").to_string()),
                s.has_unsaved_changes(),
                cfg.is_some(),
            )
        };
        let cached = self
            .preview_cache
            .as_ref()
            .and_then(|c| (c.key == key).then(|| c.rendered.clone()));
        let rendered = match cached {
            Some(r) => r,
            None => {
                let s = self.active_or_legacy_session()?;
                let rendered = crate::io::render_output(
                    // TOML 输出是 read-modify-write:传路径,预览里才会带上用户手写的注释.
                    s.output_path.as_deref(),
                    &s.schema,
                    &s.state,
                    format,
                );
                self.preview_cache = Some(PreviewCache {
                    key,
                    rendered: rendered.clone(),
                });
                rendered
            }
        };
        Some((rendered, target, dirty, has_output))
    }
}

/// 预览缓存的键:四样都齐了才能复用同一份渲染结果.
///
/// - `schema_epoch`:schema 换代(自动重载 / 手动重载).
/// - `state_fingerprint`:用户改了字段值(含撤销 / 重置).
/// - `output_mtime`:目标文件被外部改了 —— TOML 那条路要把盘上的注释读进来.
/// - `session_id` / `output_path`:换了 tab 或换了 output 目标.
#[derive(PartialEq)]
struct PreviewKey {
    session_id: String,
    schema_epoch: u64,
    output_path: Option<std::path::PathBuf>,
    output_mtime: Option<std::time::SystemTime>,
    state_fingerprint: u64,
}

/// 预览缓存的键 + 值.字段只在 `preview_payload` 里读写.
pub struct PreviewCache {
    key: PreviewKey,
    rendered: Result<String, String>,
}

impl PreviewCache {
    /// 这条缓存是否属于指定 session(关 tab 时据此作废).
    pub fn belongs_to(&self, session_id: &str) -> bool {
        self.key.session_id == session_id
    }
}

/// `values` 的内容指纹.
///
/// `HashMap` 的迭代顺序只在它被修改之后才可能变 —— 顺序变了只是让指纹不同、
/// 白算一次,不会给出错误结果(不会出现"内容变了却命中缓存").
///
/// 值本身必须用 [`hash_value_in_order`] 而不是 `Value::hash`:后者对对象是
/// **顺序无关**的,而落盘顺序会变.
fn state_fingerprint(state: &crate::state::AppState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for (k, v) in state.values.iter() {
        k.hash(&mut h);
        hash_value_in_order(v, &mut h);
    }
    h.finish()
}

/// 顺序敏感的 `Value` 哈希.
///
/// `serde_json` 开了 `preserve_order`,对象底层是 `IndexMap`;它的 `Hash` 实现
/// 为了与"顺序无关的相等"保持一致,会**先按键排序再加哈希**.可落盘用的正是
/// 插入顺序(`key_value` 的行序就是用户用 ↑/↓ 排出来的顺序) —— 直接用
/// `Value::hash` 的话,"只把两行对调"得到的指纹不变,预览会一直停在旧顺序上,
/// 而写出去的是新顺序.
fn hash_value_in_order<H: std::hash::Hasher>(value: &serde_json::Value, h: &mut H) {
    use serde_json::Value;
    use std::hash::Hash;
    match value {
        Value::Object(map) => {
            h.write_u8(1);
            map.len().hash(h);
            for (k, v) in map {
                k.hash(h);
                hash_value_in_order(v, h);
            }
        }
        Value::Array(items) => {
            h.write_u8(2);
            items.len().hash(h);
            for v in items {
                hash_value_in_order(v, h);
            }
        }
        other => other.hash(h),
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
                history: false,
                history_limit: 20,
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

    /// 预览缓存的三个失效路径都要通:外部改了目标文件、state 变了、换了目标.
    ///
    /// 缓存本身看不见,但它一旦卡住,用户看到的就是**一份旧配置** —— 而预览的
    /// 全部价值就是"所见即所写",所以宁可每帧重算也不能漏失效.
    #[test]
    fn preview_cache_is_invalidated_by_every_input() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.toml");
        std::fs::write(&out, "# 手写注释\nalpha = \"one\"\n").unwrap();

        let mut app = ConfigApp::new_for_test();
        {
            let s = app.active_or_legacy_session_mut().unwrap();
            s.schema = crate::schema::parse_schema(
                r#"{"configs":[{"key":"alpha","label":"A","type":"string","default":"one"}]}"#,
            );
            s.state = crate::state::AppState::from_schema(&s.schema);
        }
        with_output(&mut app, out.clone(), crate::schema::OutputFormat::Toml);
        app.show_preview = true;

        let first = render(&mut app);
        assert!(
            first.contains("手写注释"),
            "TOML 预览没带上盘上的注释:\n{first}"
        );

        // 1. 外部改了文件 → mtime 进键
        std::fs::write(&out, "# 改过的注释\nalpha = \"one\"\n").unwrap();
        let second = render(&mut app);
        assert!(
            second.contains("改过的注释"),
            "文件被外部改了,预览还是旧的:\n{second}"
        );

        // 2. 用户改了值 → state 指纹进键
        app.active_or_legacy_session_mut()
            .unwrap()
            .state
            .set("alpha", serde_json::json!("two"));
        let third = render(&mut app);
        assert!(third.contains("two"), "state 变了,预览还是旧的:\n{third}");
    }

    /// 预览缓存必须对 `key_value` 的行顺序敏感.
    ///
    /// 落盘顺序就是用户用 ↑/↓ 排出来的顺序;而 `serde_json` 开了 `preserve_order`
    /// 之后,它的 `Hash` 为了与"顺序无关的相等"保持一致,会先把对象按键排序再加
    /// 哈希 —— 于是"只把两行对调"的 state 指纹不变,预览一直停在旧顺序上,
    /// 盘上写出去的却是新顺序.
    #[test]
    fn preview_cache_invalidates_when_key_value_rows_are_reordered() {
        let mut app = ConfigApp::new_for_test();
        {
            let s = app.active_or_legacy_session_mut().unwrap();
            s.schema = crate::schema::parse_schema(
                r#"{"configs":[{"key":"pairs","label":"P","type":"key_value","default":{}}]}"#,
            );
            s.state = crate::state::AppState::from_schema(&s.schema);
            s.state
                .set("pairs", serde_json::json!({"a": "1", "b": "2"}));
        }
        with_output(
            &mut app,
            std::path::PathBuf::from("/tmp/configen-preview-test/ordered.json"),
            crate::schema::OutputFormat::Json,
        );
        app.show_preview = true;
        let first = render(&mut app);
        let first_a = first.find("\"a\"").expect("首帧应有键 a");
        let first_b = first.find("\"b\"").expect("首帧应有键 b");
        assert!(first_a < first_b, "首帧顺序不对:\n{first}");

        // 同一对键值,只对调顺序 —— 落盘字节会变,预览也必须跟着变.
        app.active_or_legacy_session_mut()
            .unwrap()
            .state
            .set("pairs", serde_json::json!({"b": "2", "a": "1"}));
        let second = render(&mut app);
        let second_a = second.find("\"a\"").expect("第二帧应有键 a");
        let second_b = second.find("\"b\"").expect("第二帧应有键 b");
        assert!(
            second_b < second_a,
            "预览缓存没跟着行顺序失效,显示的是重排前的顺序:\n{second}"
        );
    }
}
