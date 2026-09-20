//! 单元测试专用的小工具.
//!
//! 只有 `#[cfg(test)]`,不进产物.放在这里而不是各测试模块里各写一份,是因为
//! [`rendered_texts`] 已经在 `form` / `modals` / `menu` 三处被抄过 —— 无头渲染的
//! 断言全靠它把画出来的文字捞出来,而"哪一层 Shape 要递归进去"这种细节一旦三份
//! 各写各的,就会出现某个模块的断言悄悄少看到一层的情况.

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
