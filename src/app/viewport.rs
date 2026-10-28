use eframe::egui;

use super::ConfigApp;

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
        let Some(preset) = self.startup_window_preset.take() else {
            return;
        };
        // 取当前 monitor 尺寸.拿不到(沙盒 / headless 测试)时静默放弃,启动期跳过该命令.
        let Some(monitor_size) = ctx.input(|i| i.viewport().monitor_size) else {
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
        self.last_window_geometry = Some(super::window_geometry::WindowGeometry {
            inner_size: (size.x, size.y),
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

    /// 运行时 API:设置窗口最小尺寸(像素).立刻发 MinInnerSize 命令,下次 ui() 帧消费.
    pub fn set_window_min_size(&mut self, w: f32, h: f32) {
        if w.is_finite() && h.is_finite() && w >= 0.0 && h >= 0.0 {
            self.pending_viewport_cmds
                .push(egui::ViewportCommand::MinInnerSize(egui::vec2(w, h)));
            self.previous_min_size = Some((w, h));
        }
    }

    /// 运行时 API:设置窗口是否可缩放.立刻发 Resizable 命令.
    pub fn set_window_resizable(&mut self, resizable: bool) {
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::Resizable(resizable));
        self.previous_resizable = Some(resizable);
    }

    /// 运行时 API:设置窗口是否始终置顶.立刻发 WindowLevel 命令.
    pub fn set_window_always_on_top(&mut self, on_top: bool) {
        let level = if on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        self.pending_viewport_cmds
            .push(egui::ViewportCommand::WindowLevel(level));
        self.previous_always_on_top = Some(on_top);
    }

    /// 运行时 API:设置窗口位置.走 [`crate::schema::WindowPositionUpdate`] 枚举:
    /// - `Preset(p)` → 需要 monitor_size,启动期推导;运行时调用时若 monitor_size 不可用,
    ///   退化为 OS 默认(仍发 OuterPosition(0,0),行为由 OS 决定).
    /// - `Coords(x, y)` → 屏幕坐标,直接发 OuterPosition.
    /// - `MonitorDefault` → 不发命令,让 OS / WM 处理.
    pub fn set_window_position(&mut self, position: crate::schema::WindowPositionUpdate) {
        match position {
            crate::schema::WindowPositionUpdate::MonitorDefault => {}
            crate::schema::WindowPositionUpdate::Coords(x, y) => {
                if x.is_finite() && y.is_finite() && x >= 0.0 && y >= 0.0 {
                    self.pending_viewport_cmds
                        .push(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
                }
            }
            crate::schema::WindowPositionUpdate::Preset(preset) => {
                // 运行时 monitor_size 用 ctx.input 拿;但 set_window_position 不在 ui 上下文,
                // 拿不到 ctx.退化为"在 ui() 头部由 apply_startup_window_position 兜底",
                // 即把 preset 塞回 startup_window_preset,等下次 ui() 首帧生效.
                self.startup_window_preset = Some(preset);
            }
        }
    }
}
