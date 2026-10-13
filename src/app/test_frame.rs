//! 测试里跑一帧 egui 的入口.
//!
//! 它存在的唯一理由,是替 [`egui::Context::run_ui`] 补一句 `textures_delta.clear()`.
//!
//! epaint 0.36 起 `TexturesDelta` 带了 `#[must_use]`,并在 `Drop` 里加了 `debug_assert!`
//! (emilk/egui#8356):
//!
//! ```text
//! Dropped TexturesDelta with 1 unapplied deltas. Deltas need to be handled.
//! If you want to drop this intentionally call `clear` before dropping.
//! ```
//!
//! 这条断言防的是**集成方**(eframe,或者自己写 renderer 的人)把整帧的纹理更新吞掉 ——
//! 那会让字体图集永远传不到 GPU,症状是文字花屏,而"花屏"和"少画了一帧"在上层代码里
//! 看不出区别,不炸就只能靠肉眼发现.
//!
//! 测试里没有 painter,这些增量本来就无处可去,于是**帧帧都在析构时炸**;测试又跑在
//! debug 下,`debug_assert!` 一定生效 —— 升级到 0.36 后整套测试全红,根因就在这里.
//! `clear()` 是如实声明"这批增量我们确认不要",不是把问题掩盖过去:测试断言读的是
//! `FullOutput` 的 `shapes` 与 `platform_output`,与纹理无关.
//!
//! # 名字为什么这么绕
//!
//! - **不能叫 `run_ui`**:Rust 里**固有方法优先于 trait 方法**,同名的话 trait 里这份
//!   永远不会被调用到.那恰好是最坏的结果 —— 看着改好了,跑的却还是那条没 clear 的路.
//! - **不能叫 `run_frame`**:`tests/ui_test.rs` 与 `src/app/form.rs` 里已经有各自
//!   同名的本地助手(签名各不相同,干的是"跑一帧并顺便采集点东西").再塞一个同名的
//!   进来,`run_frame(...)` 和 `ctx.run_frame(...)` 混在同一文件里没人分得清.
//!
//! `headless` 是本仓库对"没有 painter 的 egui 帧"的一贯叫法(见 `test_support` 的
//! 模块文档),拿来区分于真正的 `run_ui` 正好.

use eframe::egui;

/// 与 [`egui::Context::run_ui`] 同义,只是跑完把纹理增量清掉再交出来.
///
/// 名字的由来见模块文档.
#[doc(hidden)]
pub trait RunUiHeadless {
    /// 见 [`RunUiHeadless`] 的说明.
    fn run_ui_headless(
        &self,
        new_input: egui::RawInput,
        run_ui: impl FnMut(&mut egui::Ui),
    ) -> egui::FullOutput;
}

impl RunUiHeadless for egui::Context {
    fn run_ui_headless(
        &self,
        new_input: egui::RawInput,
        run_ui: impl FnMut(&mut egui::Ui),
    ) -> egui::FullOutput {
        let mut out = self.run_ui(new_input, run_ui);
        out.textures_delta.clear();
        out
    }
}
