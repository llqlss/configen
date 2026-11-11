use eframe::egui;

use super::ConfigApp;

/// 显示器尺寸可用时才取走启动期 preset;拿不到就留到下一帧再试.
///
/// 顺序不能反:先 `take()` 再判断,第一帧没拿到显示器信息(窗口尚未上屏 /
/// 平台延迟上报)时 preset 就被永久丢掉了 —— 窗口停在 OS 默认位置,而 schema
/// 明明写了 `position = "center"`.
fn take_preset_for_monitor(
    preset: &mut Option<crate::schema::WindowPositionPreset>,
    monitor_size: Option<egui::Vec2>,
) -> Option<(crate::schema::WindowPositionPreset, egui::Vec2)> {
    let size = monitor_size?;
    preset.take().map(|p| (p, size))
}

impl ConfigApp {
    /// 如果目标 schema 的 window 尺寸与 `previous_window_size` 不同,就把 InnerSize 命令
    /// 加入 pending 队列.下个 ui() 帧消费.
    /// 首次调用(previous_window_size=None)不主动 resize——启动期由 main.rs 设置过窗口.
    pub(super) fn queue_window_size_change(
        &mut self,
        target: &Option<crate::schema::WindowConfig>,
    ) {
        let Some(t) = target else { return };
        if let Some(prev) = self.previous_window_size
            && (prev.0 - t.width).abs() < f32::EPSILON
            && (prev.1 - t.height).abs() < f32::EPSILON
        {
            return;
        }
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::InnerSize(egui::vec2(
                t.width, t.height,
            )));
        self.previous_window_size = Some((t.width, t.height));
    }

    /// 与 queue_window_size_change 类似:把"目标标题"对比 previous_title,
    /// 不一致就发 `ViewportCommand::Title`. 优先级 manifest.title > schema.title.
    /// legacy 模式行为不变(manifest 全 None, 等价直接走 schema).
    /// 首帧会主动设一次以确保窗口标题与 ui 层匹配(不像 window size 那样首帧跳过).
    pub(super) fn queue_window_title_change(&mut self, target: &str) {
        if let Some(prev) = self.previous_title.as_deref()
            && prev == target
        {
            return;
        }
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::Title(target.to_string()));
        self.previous_title = Some(target.to_string());
    }

    /// 与 queue_window_size_change 同款:目标最小尺寸与 `previous_min_size` 不同则发 MinInnerSize.
    /// 首帧不发(由 main.rs 在 NativeOptions 阶段 with_min_inner_size 处理过).
    pub(super) fn queue_window_min_size_change(
        &mut self,
        target: &Option<crate::schema::WindowConfig>,
    ) {
        let Some(t) = target else { return };
        let (w, h) = (t.min_width, t.min_height);
        if let Some(prev) = self.previous_min_size
            && (prev.0 - w).abs() < f32::EPSILON
            && (prev.1 - h).abs() < f32::EPSILON
        {
            return;
        }
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::MinInnerSize(egui::vec2(w, h)));
        self.previous_min_size = Some((w, h));
    }

    /// 与 queue_window_size_change 同款:目标 resizable 与 `previous_resizable` 不同则发 Resizable.
    /// 首帧不发(由 main.rs 在 NativeOptions 阶段 with_resizable 处理过).
    pub(super) fn queue_window_resizable_change(
        &mut self,
        target: &Option<crate::schema::WindowConfig>,
    ) {
        let Some(t) = target else { return };
        if let Some(prev) = self.previous_resizable
            && prev == t.resizable
        {
            return;
        }
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::Resizable(t.resizable));
        self.previous_resizable = Some(t.resizable);
    }

    /// 与 queue_window_size_change 同款:目标 always_on_top 与 `previous_always_on_top` 不同则发 WindowLevel.
    /// 首帧不发(由 main.rs 在 NativeOptions 阶段 with_always_on_top 处理过).
    /// egui 0.35 没有 `AlwaysOnTop` 变体,通过 `WindowLevel(WindowLevel::AlwaysOnTop|Normal)` 切换.
    pub(super) fn queue_window_always_on_top_change(
        &mut self,
        target: &Option<crate::schema::WindowConfig>,
    ) {
        let Some(t) = target else { return };
        if let Some(prev) = self.previous_always_on_top
            && prev == t.always_on_top
        {
            return;
        }
        let level = if t.always_on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::WindowLevel(level));
        self.previous_always_on_top = Some(t.always_on_top);
    }

    /// 4 字段合一:把 window size / min_size / resizable / always_on_top 一次性按
    /// `target` 比对 previous_* 后入队.3 处调用源(activate / close_tab /
    /// handle_schema_reload)原本是 4 行连调,新增 window 字段时只改这一个入口.
    /// title 与位置命令仍单独调用 — 二者的输入形状(`&str` / preset)与其他 4 个不同.
    pub(super) fn queue_window_config_change(
        &mut self,
        target: &Option<crate::schema::WindowConfig>,
    ) {
        self.queue_window_size_change(target);
        self.queue_window_min_size_change(target);
        self.queue_window_resizable_change(target);
        self.queue_window_always_on_top_change(target);
    }

    /// 启动期 preset 位置首帧应用:把 `startup_window_preset` 按 monitor_size
    /// 推导为屏幕坐标,塞进 pending_viewport_cmds,然后清空字段.
    /// 仅在 Some(preset) 时执行;None / xy(已在 main.rs NativeOptions 阶段处理过)
    /// / 都不写(用 OS 默认) → 不发命令.
    pub(super) fn apply_startup_window_position(&mut self, ctx: &egui::Context) {
        let monitor_size = ctx.input(|i| i.viewport().monitor_size);
        let Some((preset, monitor_size)) =
            take_preset_for_monitor(&mut self.startup_window_preset, monitor_size)
        else {
            return;
        };
        // 用当前激活 session 的 window.width / height 作为窗口尺寸推导坐标;
        // 拿不到就 fallback 到 DEFAULT_WINDOW.
        let win = self
            .first_schema_or_default()
            .window
            .unwrap_or(crate::schema::DEFAULT_WINDOW);
        let pos = crate::schema::position_from_preset(preset, win.width, win.height, monitor_size);
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::OuterPosition(pos));
    }

    /// 每帧记下窗口当前几何(逻辑点),退出时由 `App::save` 写进存档.
    ///
    /// 读的是 egui 上报的视口矩形,不是我们发过的命令 —— 用户手动拖过之后命令早
    /// 就过期了,只有这一份是"真实窗口".
    ///
    /// **不该记的时候有两种**:窗口还没上过屏(`outer_rect` 是 `None`,首帧就可能
    /// 这样),以及用户把窗口缩成了 Dock 图标(`minimized`).记下缩略尺寸再恢复,
    /// 下次启动就是一个 90×120 的小窗口 —— 比不记更糟.
    pub(super) fn capture_window_geometry(&mut self, ctx: &egui::Context) {
        let (inner, outer, minimized) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.minimized)
        });
        let (Some(inner), Some(outer)) = (inner, outer) else {
            return;
        };
        if minimized.unwrap_or(false) {
            return;
        }
        let size = inner.size();
        let outer_size = outer.size();
        self.last_window_geometry = Some(super::window_geometry::WindowGeometry {
            inner_size: (size.x, size.y),
            outer_size: Some((outer_size.x, outer_size.y)),
            position: (outer.min.x, outer.min.y),
        });
    }

    /// 首帧把存档里的窗口几何收进显示器范围后发出去,然后清空.
    ///
    /// 只在 schema **没写 `window` 段**时执行:写了就整段归 schema,启动期已经由
    /// `main.rs` 的 `NativeOptions` 定好,这里再发一遍只会把它盖掉.
    pub(super) fn apply_pending_window_geometry(&mut self, frame: &eframe::Frame) {
        let Some(geo) = self.pending_window_geometry.take() else {
            return;
        };
        let schema_owns_window = self
            .active_or_legacy_session()
            .is_some_and(|s| s.schema.window.is_some());
        if schema_owns_window {
            return;
        }
        // 显示器信息拿不到(离屏测试 / 异常环境)时按"不判断"处理,原样恢复.
        // 每块屏用自己的缩放比换算 —— 副屏与主屏 DPI 不同时,套用窗口自己那个
        // 会把那块屏的矩形算错,进而误判"窗口在屏幕外".
        let monitors: Vec<egui::Rect> = frame
            .winit_window()
            .map(|w| {
                w.available_monitors()
                    .map(|m| {
                        let scale = m.scale_factor();
                        let pos = m.position().to_logical::<f32>(scale);
                        let size = m.size().to_logical::<f32>(scale);
                        egui::Rect::from_min_size(
                            egui::pos2(pos.x, pos.y),
                            egui::vec2(size.width, size.height),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let Some((size, pos)) = super::window_geometry::fit_into_monitors(geo, &monitors) else {
            return;
        };
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::InnerSize(size));
        if let Some(pos) = pos {
            self.pending_viewport_cmds
                .push(egui::ViewportCommand::OuterPosition(pos));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::WindowPositionPreset;

    /// 第一帧拿不到显示器尺寸时,preset 必须留着等下一帧 ——
    /// 先 take 再判断会让 `position = "center"` 这类声明静默失效.
    #[test]
    fn preset_is_kept_until_the_monitor_size_is_known() {
        let mut preset = Some(WindowPositionPreset::Center);
        assert!(take_preset_for_monitor(&mut preset, None).is_none());
        assert_eq!(
            preset,
            Some(WindowPositionPreset::Center),
            "显示器信息缺失时不能把 preset 丢掉"
        );

        let (got, size) =
            take_preset_for_monitor(&mut preset, Some(egui::vec2(800.0, 600.0))).expect("该取出");
        assert_eq!(got, WindowPositionPreset::Center);
        assert_eq!(size, egui::vec2(800.0, 600.0));
        assert_eq!(preset, None, "取走之后下一帧不该重复发同一条命令");
    }

    /// 直接钉住 `apply_startup_window_position` 的行为:显示器尺寸缺失的那一帧
    /// 调用它,preset 仍要留着(而不是被 take 顺手清掉).
    #[test]
    fn apply_keeps_the_preset_until_the_monitor_size_arrives() {
        use crate::app::test_frame::RunUiHeadless;

        let mut app = crate::app::ConfigApp::new_for_test();
        app.startup_window_preset = Some(WindowPositionPreset::Center);
        let ctx = egui::Context::default();
        // 没有 viewport 信息 → `monitor_size` 为 None.
        let _ = ctx.run_ui_headless(egui::RawInput::default(), |_ui| {});

        app.apply_startup_window_position(&ctx);

        assert_eq!(
            app.startup_window_preset,
            Some(WindowPositionPreset::Center),
            "显示器尺寸还没上报时就把 preset 吃了,窗口会停在 OS 默认位置"
        );
    }
}
