//! 单元测试专用的小工具.
//!
//! 只有 `#[cfg(test)]`,不进产物.放在这里而不是各测试模块里各写一份,是因为
//! [`rendered_texts`] 已经在 `form` / `modals` / `menu` 三处被抄过 —— 无头渲染的
//! 断言全靠它把画出来的文字捞出来,而"哪一层 Shape 要递归进去"这种细节一旦三份
//! 各写各的,就会出现某个模块的断言悄悄少看到一层的情况.

use crate::app::test_frame::RunUiHeadless;

/// 把一次渲染产出的所有文本抽出来.
///
/// `Shape::Vec` 必须递归:egui 会把同一层的内容打包成 Vec 再塞进 `ClippedShape`,
/// 漏掉这一支会静默地「什么都看不到」—— 断言于是变成一句永远成立的空话.
pub(crate) fn rendered_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
    fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|c| collect(&c.shape, &mut out));
    out
}

/// [`rendered_texts`] 的结果里是否出现了 `needle`(子串匹配).
pub(crate) fn shows(texts: &[String], needle: &str) -> bool {
    texts.iter().any(|t| t.contains(needle))
}

/// 把一次渲染产出的所有文本连同**顶边 y 坐标**抽出来.
///
/// 布局类断言(某一行被前一行的高度推到了哪)只能靠坐标,光有文字不够 ——
/// 高度补间做错时,文字一个不少地画出来,只是挤在一起或者被裁掉一截,
/// [`rendered_texts`] 对这种错误完全无感.
///
/// 递归方式必须与 [`rendered_texts`] 一致,理由见文件头.
pub(crate) fn rendered_text_tops(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, f32)> {
    fn collect(shape: &egui::Shape, out: &mut Vec<(String, f32)>) {
        match shape {
            egui::Shape::Text(t) => out.push((t.galley.text().to_owned(), t.pos.y)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|c| collect(&c.shape, &mut out));
    out
}

/// `needle` 出现的那些文本里最靠上的那个顶边 y.没有则 `None`.
pub(crate) fn top_of(tops: &[(String, f32)], needle: &str) -> Option<f32> {
    tops.iter()
        .filter(|(t, _)| t.contains(needle))
        .map(|(_, y)| *y)
        .reduce(f32::min)
}

/// 把一次渲染产出的所有文本连同**外接矩形**抽出来.
///
/// 要往某个控件上注入点击时,光知道文字内容不够 —— 得知道它的坐标.
/// [`rendered_text_tops`] 只给 y,横向位置拿不到.
///
/// 递归方式必须与 [`rendered_texts`] 一致,理由见文件头.
pub(crate) fn rendered_text_rects(
    shapes: &[egui::epaint::ClippedShape],
) -> Vec<(String, egui::Rect)> {
    fn collect(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => out.push((
                t.galley.text().to_owned(),
                egui::Rect::from_min_size(t.pos, t.galley.size()),
            )),
            egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|c| collect(&c.shape, &mut out));
    out
}

/// 文字等于 `label` 的那个控件的中心点 —— 想点它,点这儿.没有则 `None`.
///
/// 用**全等**而不是子串:按子串找 "OK",第一个命中的可能是 "OK 但……" 之类的邻行,
/// 点下去位置就错了.按钮标签是短而确定的,全等更稳.
pub(crate) fn center_of_label(rects: &[(String, egui::Rect)], label: &str) -> Option<egui::Pos2> {
    rects
        .iter()
        .find(|(t, _)| t == label)
        .map(|(_, r)| r.center())
}

/// 在一张 [`CANVAS`] 画布上点名叫 `label` 的按钮,返回**注入点击那一帧**的输出.
///
/// 前两帧只铺底:`egui::Window` 第一帧只量尺寸、第二帧才把内容摆进去,坐标得从后者量.
/// 按钮是"按了一下才生效"的东西,只断言它画出来了(文字在)证明不了接对了地方.
pub(crate) fn click_label(mut paint: impl FnMut(&egui::Context), label: &str) -> egui::FullOutput {
    let input = |t: f64, events: Vec<egui::Event>| egui::RawInput {
        time: Some(t),
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(CANVAS[0], CANVAS[1]),
        )),
        events,
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let _ = ctx.run_ui_headless(input(1.0, vec![]), |ui| paint(ui.ctx()));
    let out = ctx.run_ui_headless(input(1.1, vec![]), |ui| paint(ui.ctx()));
    let at = center_of_label(&rendered_text_rects(&out.shapes), label)
        .unwrap_or_else(|| panic!("这一帧里没有「{label}」这个按钮 —— 没法点它"));
    let btn = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    ctx.run_ui_headless(
        input(
            1.2,
            vec![egui::Event::PointerMoved(at), btn(true), btn(false)],
        ),
        |ui| paint(ui.ctx()),
    )
}

/// 画布尺寸.取一个够大的值,免得窗口被屏幕边缘裁到 —— 裁过之后量出来的外框是假的.
const CANVAS: [f32; 2] = [1200.0, 900.0];

/// 在一张 [`CANVAS`] 画布上跑**两帧** `paint`,返回(画出来的文字, 屏幕正中那个窗口的外框).
///
/// **两帧是必须的**:`egui::Window` 第一帧只量尺寸、第二帧才把内容摆进去.一帧就断言,
/// 量到的是一块空画布 —— 这类断言于是变成永远成立的空话(踩过).
///
/// **量外框而不是内容的包围盒**:「窗口比内容高出一截」是窗口特有的毛病,留白正好在
/// 内容包围盒之外,量内容永远量不出来.
///
/// 外框是 `Option`:正中那块如果压根不是窗口(比如窗口没打开),就是 `None` ——
/// 断言里 `.expect(...)` 一句比对着一个假的 `0.0` 去比大小可靠得多.
///
/// `paint` 只在正中的窗口**居中锚定**时量得到.项目的弹窗都 `.anchor(CENTER_CENTER)`,
/// 改了锚点的窗口用不了这个.
pub(crate) fn paint_two_frames(
    paint: impl FnMut(&egui::Context),
) -> (Vec<String>, Option<egui::Rect>) {
    paint_two_frames_on(CANVAS, paint)
}

/// 同 [`paint_two_frames`],但画布尺寸自己给 —— 测"窗口比屏幕还大"这类毛病时
/// 需要一张**小**屏幕,而 [`CANVAS`] 存在的意义正是"大到裁不到窗口".
pub(crate) fn paint_two_frames_on(
    size: [f32; 2],
    paint: impl FnMut(&egui::Context),
) -> (Vec<String>, Option<egui::Rect>) {
    paint_frames_on(size, 2, paint)
}

/// 跑够帧数、等布局收敛之后再看窗口 —— 需要量**真实**尺寸时用这个.
///
/// 两帧对多数窗口够,对帮助窗口不够:它是 `ScrollArea` 套两个 `Grid`,而 egui 要先把
/// 内容量一帧才知道滚动区多高.两帧下量到的是半成品窗口,它比真窗口**小** —— 于是
/// "塞不进屏幕"这种断言会反过来失效:半成品当然塞得下,真正的窗口未必.
///
/// 帧数取 6:目前见过最多的是帮助窗口的 4 帧,留一倍余量.多跑几帧没有代价(纯 CPU,
/// 无 IO),而少跑了只会让断言悄悄说谎.
pub(crate) fn paint_settled_on(
    size: [f32; 2],
    paint: impl FnMut(&egui::Context),
) -> (Vec<String>, Option<egui::Rect>) {
    paint_frames_on(size, 6, paint)
}

/// [`paint_two_frames_on`] / [`paint_settled_on`] 的共同实现.
fn paint_frames_on(
    size: [f32; 2],
    frames: usize,
    mut paint: impl FnMut(&egui::Context),
) -> (Vec<String>, Option<egui::Rect>) {
    let input = |t: f64| egui::RawInput {
        time: Some(t),
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(size[0], size[1]),
        )),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui_headless(input(1.0), |ui| paint(ui.ctx()));
    for i in 1..frames {
        out = ctx.run_ui_headless(input(1.0 + i as f64 * 0.1), |ui| paint(ui.ctx()));
    }
    // 窗口的 id 不自己拼.`Window::new(title)` 内部的 `Area::new(Id::new(title.text()))`
    // 看着像 `Id::new("标题")`,实际不是 —— `Atoms::text()` 返回的是 `Option<&str>`,
    // id 其实是 `Id::new(Some("标题"))`;而且标题带动态内容(如条数)时还会变.
    // `layer_id_at` 是公开 API,问的也正是这里要问的那句话:"正中这一块归哪个窗口".
    let rect = ctx
        .layer_id_at(egui::pos2(size[0] / 2.0, size[1] / 2.0))
        .and_then(|l| ctx.memory(|m| m.area_rect(l.id)));
    (rendered_texts(&out.shapes), rect)
}

/// [`paint_two_frames`] 量到的外框高度,探不到窗口就带着 `what` 报出来.
pub(crate) fn window_height_of(rect: Option<egui::Rect>, what: &str) -> f32 {
    rect.unwrap_or_else(|| panic!("屏幕正中探不到{what}的窗口 —— 它是不是不再居中锚定了?"))
        .height()
}

/// 画面里所有**细长竖直矩形**,也就是 egui 的滚动条/滚动条手柄.
///
/// 判据取得很宽(宽 ≤16 点、高 >80 点):滚动条本身约 8 点宽,手柄更短;
/// 窗口边框、按钮底色都到不了这个高宽比.真机上「滚动条缩在内容右缘、
/// 没贴窗口右缘」这类毛病,只有量这个矩形才看得出来.
pub(crate) fn vertical_scrollbar_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Rect> {
    fn collect(shape: &egui::Shape, out: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(r) => {
                if r.rect.width() <= 16.0 && r.rect.height() > 80.0 {
                    out.push(r.rect);
                }
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|c| collect(&c.shape, &mut out));
    out
}

/// 一次渲染里画了几条**横线**(两端 y 相同的 `Shape::LineSegment`).
///
/// `ui.separator()` 画的就是这个,而且它不产生任何 `Shape::Text` ——
/// [`rendered_texts`] 对它是完全无感的.菜单里多一条 / 少一条分隔线,只看文字的断言
/// 一个字都不会说,而"菜单顶上挂一条孤零零的横线"正是这么漏出去的.
///
/// 递归方式必须与 [`rendered_texts`] 一致,理由见文件头.
pub(crate) fn count_hlines(shapes: &[egui::epaint::ClippedShape]) -> usize {
    fn collect(shape: &egui::Shape, n: &mut usize) {
        match shape {
            egui::Shape::LineSegment { points, .. } => {
                if (points[0].y - points[1].y).abs() < f32::EPSILON {
                    *n += 1;
                }
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, n)),
            _ => {}
        }
    }
    let mut n = 0;
    shapes.iter().for_each(|c| collect(&c.shape, &mut n));
    n
}
