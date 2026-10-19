//! 路径文字上的统一手势.
//!
//! 四处共用 —— 侧边栏顶部的 `manifest:` 行、侧边栏每个 schema 行、中央面板的
//! `schema:` 行与 `output:` 行:
//!
//! - **hover** → 截断时出全文.这一条不需要这里做事:`.truncate()` 之后 egui 的
//!   `Label::show_tooltip_when_elided`(默认 true)自己会挂上 tooltip.
//! - **双击** → 复制路径到剪贴板.
//! - **⌘ 双击** → 在文件管理器中定位.
//!
//! 抽成一份的理由很直接:四处各写一遍的话,"⌘ 是定位还是复制"这类规则会长出四个
//! 版本,而它们之间的不一致只有在用户动手试的时候才暴露.

use std::path::Path;

use crate::i18n::t_fmt;

use eframe::egui;

use super::{ConfigApp, ToastKind, notifications};

/// 双击路径时的两种语义.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathGesture {
    /// 复制到剪贴板.
    Copy,
    /// 在文件管理器中定位.
    Reveal,
}

/// 双击该做什么:`⌘` 按住 → 定位,否则复制.
///
/// 判据取 `Modifiers::command` 而不是写死 cmd:它在 macOS 上是 ⌘,其他平台上是
/// Ctrl —— 与"复制 / 定位"在各自平台上的习惯修饰键一致,不必自己分平台判断.
pub fn classify_double_click(command: bool) -> PathGesture {
    if command {
        PathGesture::Reveal
    } else {
        PathGesture::Copy
    }
}

/// 从开头截断路径:保留 `prefix` 与结尾,开头用 `…` 代替.
///
/// egui 的 `Label::truncate()` 只在结尾省略,而路径的可辨识信息在结尾(文件名),
/// 长路径的开头往往是一串相同的父目录.返回 `(要显示的文本, 是否省略)` —— 后者为
/// `true` 时调用方得自己补 tooltip:文本这时是**真的**变短了,`Label` 不会再把它
/// 当成 elided,`show_tooltip_when_elided` 那条默认路径不会触发.
///
/// 二分按**字符边界**推进,不会切出半个 UTF-8 字符.宽度用与实际绘制相同的字体量,
/// 所以判断口径就是 Label 自己的 `truncate()` 口径.
pub fn truncate_path_start(
    ui: &egui::Ui,
    prefix: &str,
    path: &str,
    font_id: egui::FontId,
    max_width: f32,
) -> (String, bool) {
    let full = format!("{prefix}{path}");
    if !max_width.is_finite() {
        return (full, false);
    }
    let width = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font_id.clone(), egui::Color32::PLACEHOLDER)
            .size()
            .x
    };
    if width(&full) <= max_width {
        return (full, false);
    }
    let starts: Vec<usize> = path.char_indices().map(|(i, _)| i).collect();
    let (mut lo, mut hi) = (0, starts.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        let candidate = format!("{prefix}…{}", &path[starts[mid]..]);
        if width(&candidate) <= max_width {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    let suffix = starts.get(lo).map_or("", |&i| &path[i..]);
    (format!("{prefix}…{suffix}"), true)
}

impl ConfigApp {
    /// 给一个刚画好的路径控件接上双击手势.返回 `true` = 这次双击被这里消费了.
    ///
    /// 侧边栏靠返回值决定要不要跳过"激活":那边整行都可点,单击 = 激活.注意**第一击
    /// 仍然会激活它** —— 那是 egui 双击检测的顺序(第一次按下就算一次 click),拦不掉.
    /// 要拦只能给单击加延迟,那会让所有单击都变迟钝,不划算.
    pub fn handle_path_gesture(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        path: &Path,
    ) -> bool {
        if !response.double_clicked() {
            return false;
        }
        // 修饰键必须在**这一帧**读:`Response` 只带"有没有被双击",不带你按下手时
        // 按着什么键 —— egui 没把 modifiers 挂在 Response 上.
        let command = ui.input(|i| i.modifiers.command);
        match classify_double_click(command) {
            PathGesture::Copy => self.copy_path(ui.ctx(), path),
            PathGesture::Reveal => self.reveal_path(path),
        }
        true
    }

    /// 复制路径到剪贴板,并给一句反馈.
    ///
    /// 反馈不是装饰:双击是"手比脑子快"的操作,剪贴板又看不见,没有反馈用户会不确定
    /// 自己到底点中没有,然后去别处粘贴一下才知道 —— 那时已经覆盖掉原来剪贴板里的东西了.
    pub fn copy_path(&mut self, ctx: &egui::Context, path: &Path) {
        let text = path.display().to_string();
        ctx.copy_text(text.clone());
        notifications::show_toast(
            self,
            t_fmt(self.lang, "toast.copied_path", &[("path", &text)]),
            ToastKind::Success,
        );
    }

    /// 在文件管理器中定位,并给一句反馈.
    ///
    /// 走 [`ConfigApp::reveal_executor`] 而不是直接调系统命令:测试替换掉它,否则
    /// 每跑一次测试就弹一个 Finder 窗口.
    pub fn reveal_path(&mut self, path: &Path) {
        match crate::io::reveal_in_file_manager_with(path, self.reveal_executor.as_ref()) {
            Ok(()) => notifications::show_toast(
                self,
                t_fmt(
                    self.lang,
                    "toast.revealed",
                    &[("path", &path.display().to_string())],
                ),
                ToastKind::Info,
            ),
            Err(e) => {
                let msg = t_fmt(self.lang, "toast.reveal_failed", &[("err", &e.to_string())]);
                notifications::show_toast_error(self, msg)
            }
        }
    }
}

/// 画一行「标签: 路径」,并接上三件套.
///
/// 中央面板顶部那两行(`schema:` / `output:`)用它.`path` 为 `None` 时只画文字、
/// 不接手势 —— 内置 schema 没有源文件,output 未设置时那行写的是 `output: (未设置)`,
/// 两者都没有路径可复制、也没有地方可定位.
///
/// 这里加了 `.truncate()`:那两行以前不截断,长路径会换行占掉两行.截断前先按可用
/// 宽度从**开头**省略路径(保留结尾),前缀 `schema:` / `output:` 不动 —— 见
/// [`truncate_path_start`].省略后文本短了,`show_tooltip_when_elided` 不会触发,
/// 所以 hover 的全文提示要自己挂.
pub fn path_label(app: &mut ConfigApp, ui: &mut egui::Ui, text: &str, path: Option<&Path>) {
    let Some(path) = path else {
        ui.label(egui::RichText::new(text).weak());
        return;
    };
    let path_text = path.display().to_string();
    // 文本正常就是「前缀 + 路径」.对不上时(调用方传了别的文案)不猜前缀,
    // 退回 Label 自己的结尾截断,至少不会把整段文本换成只剩尾巴.
    let (shown, truncated) = match text.strip_suffix(&path_text) {
        Some(prefix) => truncate_path_start(
            ui,
            prefix,
            &path_text,
            egui::TextStyle::Body.resolve(ui.style()),
            ui.available_width(),
        ),
        None => (text.to_owned(), false),
    };
    let response = ui.add(
        egui::Label::new(egui::RichText::new(shown).weak())
            .truncate()
            // 理由同侧边栏那行:不参与文字选中,但要收点击(双击靠它).
            .selectable(false)
            .sense(egui::Sense::click()),
    );
    let response = if truncated {
        response.on_hover_text(text)
    } else {
        response
    };
    app.handle_path_gesture(ui, &response, path);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use super::*;
    use crate::app::test_frame::RunUiHeadless;
    use crate::app::test_support::{center_of_label, rendered_text_rects};

    /// 用一个**真实存在**的路径.
    ///
    /// 一是 `reveal_target` 对不存在的路径会一路回退到最近的存在的祖先目录,断言
    /// 就得跟着写那个祖先,而不是我们给的那个;二是用户手上的 manifest 本来就是存在
    /// 的文件 —— 拿 `/tmp/ws/...` 这种虚构路径测,测的是一个不会发生的状态.
    fn fixture_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/schema.example.json")
    }

    fn label_text() -> String {
        format!("manifest: {}", fixture_path().display())
    }

    /// 记录被 reveal 过哪些目标路径的假执行器.
    ///
    /// 真执行器会 fork `open -R`,跑一次测试就弹一个 Finder 窗口 —— 而且"弹没弹"
    /// 是没法断言的.`RevealExecutor` 这个 trait 本来就是为此留的口子.
    #[derive(Clone, Default)]
    struct RecordingReveal(Rc<RefCell<Vec<PathBuf>>>);

    impl crate::io::RevealExecutor for RecordingReveal {
        fn reveal(&self, target: &Path) -> anyhow::Result<()> {
            self.0.borrow_mut().push(target.to_path_buf());
            Ok(())
        }
    }

    /// 跑一帧:画一个接好手势的路径 Label,返回这一帧的完整输出.
    ///
    /// `command` 通过 `Event::ModifiersChanged` 送进去 —— 手势里读的是
    /// `ui.input(|i| i.modifiers)`,那是 InputState 上的字段,而它**只**由这个事件更新.
    ///
    /// egui 0.36 之前 `RawInput` 上有个 `modifiers` 字段,每帧直接喂进去就行;
    /// 0.36 把 `Modifiers` 收编成了 `Event`(emilk/egui#8336),`RawInput.modifiers`
    /// 被删掉.顺带一提,`Event::PointerButton` 里那份 `modifiers` 是**只读的**:
    /// 它描述"这一下点击是按着什么键发生的",不再反过来覆盖 InputState 的状态 ——
    /// 0.35 及更早会覆盖,所以老代码常把 command 挂在指针事件上蒙混过关,现在不灵了.
    ///
    /// 注意**每帧都要发**,`command == false` 时也发:旧的 `RawInput.modifiers` 是每帧
    /// 重给的,缺省即"什么都没按";而 `InputState.modifiers` 现在**跨帧保留** ——
    /// 只在按住时发,`⌘` 一松开就会残留成 true,后面所有帧都还在走 Reveal 分支.
    fn frame(
        ctx: &egui::Context,
        app: &mut ConfigApp,
        t: f64,
        events: Vec<egui::Event>,
        command: bool,
    ) -> egui::FullOutput {
        let mut events = events;
        events.insert(
            0,
            egui::Event::ModifiersChanged(egui::Modifiers {
                command,
                ..Default::default()
            }),
        );
        ctx.run_ui_headless(
            egui::RawInput {
                time: Some(t),
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(400.0, 200.0),
                )),
                ..Default::default()
            },
            |ui| {
                let response = ui.add(
                    egui::Label::new(label_text())
                        .truncate()
                        .selectable(false)
                        .sense(egui::Sense::click()),
                );
                let path = fixture_path();
                app.handle_path_gesture(ui, &response, &path);
            },
        )
    }

    /// 这一帧往剪贴板写了什么.
    fn copied(out: &egui::FullOutput) -> Vec<String> {
        out.platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(s) => Some(s.clone()),
                _ => None,
            })
            .collect()
    }

    /// 一次完整的指针按下 / 释放.
    ///
    /// 这里那份 `modifiers` 是事件自述("这一下是按着什么键点的"),egui 0.36 起**不再**
    /// 拿它覆盖 `InputState.modifiers` —— 修饰键状态只认 `Event::ModifiersChanged`,
    /// 那份由 `frame` 负责补上.
    fn pointer_event(pressed: bool, at: egui::Pos2, command: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers {
                command,
                ..Default::default()
            },
        }
    }

    /// 探出那行文字画在哪.坐标猜错的话下面几条断言会**因为没命中而全绿** ——
    /// 没命中就没有双击,也就没有复制,而"没复制"正是反向断言要的结果.
    fn probe(ctx: &egui::Context, app: &mut ConfigApp) -> egui::Pos2 {
        let out = frame(ctx, app, 1.0, Vec::new(), false);
        center_of_label(&rendered_text_rects(&out.shapes), &label_text())
            .expect("探测帧没画出那行路径")
    }

    /// 走完一次完整的双击(两下,间隔 0.02 s).返回**最后一帧**的输出 ——
    /// `double_clicked` 在第二下的 release 上置位,就是它.
    ///
    /// 分帧而不是把两组 press/release 塞进同一帧:egui 的点击计数按 pass 累计,
    /// 一帧内两次点击未必算成两下.0.02 s 远小于 `max_double_click_delay`(默认 0.3 s).
    fn double_click(
        ctx: &egui::Context,
        app: &mut ConfigApp,
        at: egui::Pos2,
        command: bool,
    ) -> egui::FullOutput {
        // 第一帧带上 PointerMoved:指针得先落到那行上,后面的 press/release 才认它.
        let mut last = frame(
            ctx,
            app,
            2.0,
            vec![
                egui::Event::PointerMoved(at),
                pointer_event(true, at, command),
            ],
            command,
        );
        for (i, pressed) in [false, true, false].into_iter().enumerate() {
            last = frame(
                ctx,
                app,
                2.02 + i as f64 * 0.02,
                vec![pointer_event(pressed, at, command)],
                command,
            );
        }
        last
    }

    /// 在给定宽度下调用一次截断辅助函数(它要 `&Ui` 量字宽).
    fn truncate_in(width: f32, prefix: &str, path: &str) -> (String, bool) {
        let ctx = egui::Context::default();
        let got = RefCell::new(None);
        ctx.run_ui_headless(egui::RawInput::default(), |ui| {
            *got.borrow_mut() = Some(truncate_path_start(
                ui,
                prefix,
                path,
                egui::TextStyle::Body.resolve(ui.style()),
                width,
            ));
        });
        got.into_inner().unwrap()
    }

    /// 放得下就原样返回,不要平白多个省略号.
    #[test]
    fn a_short_path_is_left_alone() {
        assert_eq!(
            truncate_in(10_000.0, "manifest: ", "/tmp/ws/m.json"),
            ("manifest: /tmp/ws/m.json".to_owned(), false)
        );
    }

    /// 放不下时省略的是**开头**,结尾的文件名与 `…` 前的空格外加前缀(若给)都在.
    ///
    /// 路径里放中文是为了顺带钉住字符边界:按字节二分会把 UTF-8 切坏(panic).
    #[test]
    fn a_long_path_keeps_the_tail() {
        let (shown, truncated) = truncate_in(
            200.0,
            "manifest: ",
            "/Users/someone/Local_Git/项目/很深的目录/config.json",
        );
        assert!(truncated);
        assert!(shown.starts_with("manifest: …"), "实际:{shown}");
        assert!(shown.ends_with("config.json"), "实际:{shown}");
    }

    /// 双击把路径写进剪贴板.
    #[test]
    fn double_click_copies_the_path() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        let at = probe(&ctx, &mut app);

        let out = double_click(&ctx, &mut app, at, false);

        assert_eq!(
            copied(&out),
            vec![fixture_path().display().to_string()],
            "双击应当把完整路径写进剪贴板"
        );
    }

    /// 反向:只按一下不该复制.
    ///
    /// 与上一条配对 —— 单看上一条的话,一个"每帧都往剪贴板塞路径"的实现也是绿的,
    /// 而那会把用户的剪贴板刷爆.
    #[test]
    fn a_single_click_copies_nothing() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        let at = probe(&ctx, &mut app);

        let mut t = 2.0;
        let down = frame(
            &ctx,
            &mut app,
            t,
            vec![
                egui::Event::PointerMoved(at),
                pointer_event(true, at, false),
            ],
            false,
        );
        t += 0.02;
        let up = frame(
            &ctx,
            &mut app,
            t,
            vec![pointer_event(false, at, false)],
            false,
        );

        assert!(copied(&down).is_empty(), "按下不该复制");
        assert!(copied(&up).is_empty(), "单击不该复制");
    }

    /// `⌘` 双击走"在文件管理器中定位",而且**不**再复制.
    #[test]
    fn command_double_click_reveals_instead_of_copying() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        let recorder = RecordingReveal::default();
        app.reveal_executor = Box::new(recorder.clone());
        let at = probe(&ctx, &mut app);

        let out = double_click(&ctx, &mut app, at, true);

        assert_eq!(
            recorder.0.borrow().as_slice(),
            [fixture_path()],
            "⌘ 双击应当在文件管理器中定位这条路径"
        );
        assert!(
            copied(&out).is_empty(),
            "⌘ 双击是定位,不该顺手把路径也塞进剪贴板"
        );
    }

    /// `⌘` 按住走定位,没按走复制.反向也要钉 —— 单测一支的话,一个恒返回 `Copy`
    /// 的实现也是绿的.
    #[test]
    fn command_switches_the_gesture_to_reveal() {
        assert_eq!(classify_double_click(false), PathGesture::Copy);
        assert_eq!(classify_double_click(true), PathGesture::Reveal);
    }
}
