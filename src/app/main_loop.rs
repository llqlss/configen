use std::time::Instant;

use eframe::egui;

use super::{
    ConfigApp, keyboard, menu, modals, notifications, repaint, sidebar, status_bar, tab_bar,
};

impl eframe::App for ConfigApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.last_repaint_at = Instant::now();
        if let Some(fonts) = self.cjk_loader.try_take() {
            ui.ctx().set_fonts(fonts);
            // 用户字体的 default_size 一次性写入所有 TextStyle.size;
            // 不存在时按 None 视作「不动 style」,保持原行为.
            crate::fonts::apply_default_size(
                ui.ctx(),
                self.user_font.as_ref().and_then(|f| f.default_size),
            );
            // default_color 解析为 Color32 缓存起来,渲染每行 label 时透传给 ConfigItem.label_color.
            self.label_color_fallback = self
                .user_font
                .as_ref()
                .and_then(|f| f.default_color.as_deref())
                .and_then(crate::schema::parse_color);
            ui.ctx().request_repaint();
        }

        // 把上一帧 / 切 tab 时累积的 viewport 命令一次性推给 eframe.
        // 必须在 ui 头部消费,因为发命令需要 `egui::Context`.
        self.apply_pending_viewport_commands(ui.ctx());
        // 启动期 preset 位置:首帧 monitor_size 可用时把 preset 转 OuterPosition.
        // 注意要在 viewport cmd 消费之后,因为 startup_window_preset 走自己的入队路径.
        self.apply_startup_window_position(ui.ctx());

        keyboard::handle_keyboard_input(self, ui.ctx());
        self.apply_theme(ui.ctx());
        // 消化 spawn 在后台的写盘 / schema reload 结果(同步极快,只做 try_recv).
        // **必须在 drain_and_process_watcher_events 之前**:自动保存模式下, x86 Mac 上
        // FSEvents 推送 DataWrite 事件经常比 mpsc 后台写盘结果更早到达 UI 线程. 如果
        // drain 先跑, watcher 事件处理时 session.output_mtime 还是 spawn 前的旧值,
        // mtime 一致判断失败, 错误进入 dirty 分支 → 错误弹出 "Reload from disk" 按钮.
        // poll 先跑能让 WriteResult 提前更新 output_mtime, drain 时 mtime 一致判断命中,
        // 正确识别为自写. (process_watcher_event 还有 write_in_progress 兜底判断,
        // 即使 mpsc 比 FSEvents 慢也能 cover, 见 BUG2 修复.)
        self.poll_write_results_all_sessions();
        self.poll_schema_reload_results();
        // 走 notify watcher:每帧 drain 后台推送的事件,按 type 路由.
        self.drain_and_process_watcher_events();
        // 5s mtime 兜底轮询:处理 notify 漏事件 / 沙盒 / 网络 FS 等边缘场景.
        self.check_schema_reload_all_sessions();
        self.check_output_reload_all_sessions();

        egui::Panel::bottom("configen_status_bar")
            .resizable(false)
            .show(ui, |ui| {
                status_bar::render_status_bar(self, ui);
            });

        // 多 session 模式:绘制左侧栏 + 顶部 tab.
        // sidebar 在 legacy 模式之外总是渲染:即使 schemas 为空,
        // 顶部 + 按钮也必须可见,否则用户陷入"中央提示说点左侧,
        // 但左侧不存在"的死锁. tab_bar 仅在有 schemas 且未通过
        // manifest.ui.hide_tab_bar / schema.ui.hide_tab_bar 隐藏时渲染.
        if !self.legacy_mode {
            sidebar::render_sidebar(self, ui);
            if !self.manifest.schemas.is_empty() {
                let show_tab_bar = self
                    .active_or_legacy_session()
                    .map(|s| {
                        !crate::schema::ui_hide_with_manifest(
                            Some(&self.manifest),
                            &s.schema,
                            |u| u.hide_tab_bar,
                        )
                    })
                    .unwrap_or(true);
                if show_tab_bar {
                    tab_bar::render_tab_bar(self, ui);
                }
            }
        }

        egui::CentralPanel::default().show(ui, |ui| {
            // 整个菜单栏 (File / Edit / View) 可由 schema.ui.hide_menu_bar 或
            // manifest.ui.hide_menu_bar 隐藏;manifest 优先.
            // 隐藏后快捷键仍然可用 (keyboard.rs 独立工作).
            let show_menu_bar = self
                .active_or_legacy_session()
                .map(|s| {
                    !crate::schema::ui_hide_with_manifest(Some(&self.manifest), &s.schema, |u| {
                        u.hide_menu_bar
                    })
                })
                .unwrap_or(true);
            // post_save blocking 模式:命令执行期间禁用整个界面(控件变灰 + 居中提示).
            // 命令完成后 post_save_task_pending 被 drain_post_save_summaries 清除 → 自动解锁.
            let ui_blocked = self.post_save_blocking_active();
            if ui_blocked {
                ui.disable();
            }
            if show_menu_bar {
                menu::render_menu_bar(self, ui);
            }
            self.render_active_form(ui);
            if ui_blocked {
                let ps = self
                    .active_or_legacy_session()
                    .and_then(|s| s.schema.post_save.as_ref());
                let blocking_text = crate::schema::trimmed_or_default(
                    ps.and_then(|c| c.blocking_text.as_deref()),
                    || "正在执行保存后命令…".to_string(),
                );
                let blocking_bg = ps
                    .and_then(|c| c.blocking_background.as_deref())
                    .and_then(crate::schema::parse_color);
                let blocking_color = ps
                    .and_then(|c| c.blocking_color.as_deref())
                    .and_then(crate::schema::parse_color);
                let blocking_size = ps.and_then(|c| c.blocking_size);
                egui::Area::new(egui::Id::new("post_save_blocking"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .show(ui.ctx(), |ui| {
                        let mut text = egui::RichText::new(blocking_text).strong();
                        if let Some(color) = blocking_color {
                            text = text.color(color);
                        }
                        if let Some(size) = blocking_size {
                            text = text.size(size);
                        }
                        egui::Frame::default()
                            .fill(blocking_bg.unwrap_or(egui::Color32::TRANSPARENT))
                            .inner_margin(egui::Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.label(text);
                            });
                    });
            }
        });

        self.poll_action_clicks(ui.ctx());
        self.poll_action_confirms(ui.ctx());
        notifications::drain_post_save_summaries(self);
        if let Some(s) = self.active_or_legacy_session_mut() {
            s.flush_if_dirty();
        }
        notifications::expire_toast_if_needed(self);
        notifications::render_toast(self, ui.ctx());

        if self.show_help {
            modals::render_help(self, ui.ctx());
        }
        // action confirm 弹窗(危险 action 二次确认)
        if !self.pending_action_confirms.is_empty() {
            modals::render_action_confirm(self, ui.ctx());
        }
        // ROUND-3a UX-1:从 manifest 移除 schema 时的脏数据二次确认
        if !self.pending_schema_removals.is_empty() {
            modals::render_remove_schema_confirm(self, ui.ctx());
        }

        // schema 加载告警弹窗(任意 session 失败 → 弹一次)
        if self.any_schema_load_warning() {
            modals::render_schema_warning(self, ui.ctx());
        }
        // manifest 加载告警弹窗(顶层)
        if self.manifest_warning.is_some() {
            modals::render_manifest_warning(self, ui.ctx());
        }

        if self.show_post_save_errors_window {
            notifications::render_post_save_errors_window(self, ui.ctx());
        }

        repaint::schedule_next_repaint(self, ui.ctx());
    }
}
