//! 「错误历史」「帮助」「检查 schema」三个内嵌窗口共用的尺寸策略.
//!
//! 这三处此前各写各的:帮助按屏幕算 `max_w`/`max_h`,另两个只给
//! `default_width` + `max_height`,窗口尺寸还随 egui Memory 跨会话留存.
//! 同一个病于是有三种样子:
//!
//! - 错误历史:头部那一行用 `horizontal` 平铺,label 在非换行横排里是 `Extend`,
//!   长命令把内容撑到 999 点;窗口居中后左右各溢出一截(真机实测 -39..960),
//!   两侧边缘都被切.
//! - 帮助:窗口宽取自持久化的 `desired_size`(964 点,被屏幕钳到 921),内容宽却
//!   被 `set_max_width` 限制,`ScrollArea` 横向又 `auto_shrink`,滚动条于是贴在
//!   内容右缘(离窗口右缘 41 点);把应用窗口放大、内容铺满后才"恢复正常".
//! - 检查 schema:报告只有两行,窗口就真的只长两百来点高,和另外两个不是一个量级.
//!
//! 统一后的规则:
//!
//! - 窗口一律 `resizable(false)`,尺寸只由这里按屏幕算 —— 不读也不写跨帧的
//!   `desired_size`,从根上断掉"放大过的窗口缩不回去".
//! - 宽度:调用方给一个期望值,这里钳到「屏幕宽 - 两侧各 24 点 - 窗口 frame」,
//!   调用方再用 `ui.set_width` 把它钉死;**窗口与 ScrollArea 用同一个宽度**,
//!   滚动条才会落在窗口右缘,而不是贴着内容右缘.
//! - 高度:滚动区至少 [`MIN_BODY_HEIGHT`],最多把屏幕剩下的高度用满;短报告也有
//!   一个像样的体量,长报告在窗口内滚,窗口不会顶出屏幕.

use eframe::egui;

use crate::i18n::{Lang, t};

/// 窗口离屏幕边缘至少留这么多点.居中锚定 + 这个边距,标题栏不会被屏幕切掉.
const SCREEN_MARGIN: f32 = 24.0;

/// `egui::Window` frame 左右内边距之和(默认 `Margin::same(8)`,两侧共 16).
/// 这里只用来把"外框宽"换算成调用方 `set_width` 的内容宽.
const WINDOW_FRAME_WIDTH: f32 = 16.0;

/// 滚动区的最小高度.低到"只有一条错误"也不至于缩成一张窄条.
const MIN_BODY_HEIGHT: f32 = 260.0;

/// 三个窗口共用的尺寸,单位都是内容区的点(不含窗口 frame).
#[derive(Clone, Copy, Debug)]
pub(crate) struct DialogLayout {
    /// 内容区宽度.调用方要在根 `ui` 上 `ui.set_width(layout.width)`.
    pub(crate) width: f32,
    /// ScrollArea 的最小高度.内容短时窗口也保持这个体量.
    pub(crate) body_min_height: f32,
    /// ScrollArea 的最大高度.再长就在窗口内滚.
    pub(crate) body_max_height: f32,
}

impl DialogLayout {
    /// 传给 `Window::max_width` 的**外框**宽(内容宽 + 窗口 frame).
    ///
    /// 光在内容上 `ui.set_width` 不够:窗口标题栏会撑满 `Resize` 的可用宽度,
    /// 而那个宽度来自跨会话留存的 `desired_size`(真机上曾把帮助窗口钉在 921 宽,
    /// 内容只有 632,右侧空出一大块).必须同时把窗口自身的最大宽度也钳住.
    pub(crate) fn outer_width(&self) -> f32 {
        self.width + WINDOW_FRAME_WIDTH
    }
}

/// 按当前屏幕给三个窗口算一套统一尺寸.
///
/// `fixed_height` 是滚动区**之外**那部分的高度(标题栏、窗口 frame、固定表头、
/// 底部关闭行).三个窗口结构不同,各自报一个:**报小了窗口会顶出屏幕,报大了
/// 底部会多留白**.具体取值见各调用点的常量与注释.
pub(crate) fn layout(ctx: &egui::Context, preferred_width: f32, fixed_height: f32) -> DialogLayout {
    let screen = ctx.content_rect();
    let available_width = (screen.width() - 2.0 * SCREEN_MARGIN - WINDOW_FRAME_WIDTH).max(160.0);
    let width = preferred_width.min(available_width);
    let available_height = (screen.height() - 2.0 * SCREEN_MARGIN).max(160.0);
    // 80 是下限:再挤也得给滚动区留几行,不能算出负数.
    let body_max_height = (available_height - fixed_height).max(80.0);
    let body_min_height = MIN_BODY_HEIGHT.min(body_max_height);
    DialogLayout {
        width,
        body_min_height,
        body_max_height,
    }
}

/// 三个窗口共用的底部关闭行:分隔线 + 右对齐的「关闭」.返回是否点了它.
///
/// 用 `add_space` 把按钮推到右边,不用 `with_layout(right_to_left)`:后者放在
/// `ScrollArea` 后面会把窗口撑高(真机实测一条错误从 117 变 420 点),原因见
/// `notifications::render_post_save_errors_window` 里那段老注释.
pub(crate) fn close_footer(ui: &mut egui::Ui, lang: Lang) -> bool {
    ui.add_space(8.0);
    ui.separator();
    ui.horizontal(|ui| {
        ui.add_space((ui.available_width() - 64.0).max(0.0));
        ui.button(t(lang, "common.close")).clicked()
    })
    .inner
}
