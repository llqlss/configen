use std::time::Instant;

use eframe::egui;

#[cfg(debug_assertions)]
use super::inspector;
use super::{
    ConfigApp, keyboard, menu, modals, notifications, preview, repaint, sidebar, status_bar,
    tab_bar,
};

/// eframe 存档里放界面语言的键.
///
/// 带 `configen.` 前缀:整个存档是一张扁平 map,eframe 自己用 `egui_memory` /
/// `window` 这类短键,前缀是这里唯一的命名空间.
const LANG_STORAGE_KEY: &str = "configen.lang";

/// eframe 存档里放"上次生效过的 manifest 语言"的键.
///
/// 不是给用户看的配置,只是回答"manifest 这次变了没有" —— 见
/// [`ConfigApp::lang_from_manifest`].
const LANG_FROM_MANIFEST_STORAGE_KEY: &str = "configen.lang_from_manifest";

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
        self.apply_pending_window_geometry(_frame);
        self.apply_pending_viewport_commands(ui.ctx());
        // 启动期 preset 位置:首帧 monitor_size 可用时把 preset 转 OuterPosition.
        // 注意要在 viewport cmd 消费之后,因为 startup_window_preset 走自己的入队路径.
        self.apply_startup_window_position(ui.ctx());

        // 关窗请求:auto 模式的未保存修改先同步落盘,manual 模式的未应用修改退回确认框.
        // 放在渲染循环之前,确认框才来得及在同一帧画出来.
        if ui.ctx().input(|i| i.viewport().close_requested()) && self.handle_close_request() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }

        // 焦点快照必须最先更新:键盘 / 剪贴板处理与本帧末尾的 flush 都读它.
        self.sync_text_focus(ui.ctx());
        keyboard::handle_keyboard_input(self, ui.ctx());
        // 系统剪贴板快捷键.必须与其它 keyboard 处理同段落 —— 它们都读本帧的
        // InputState 事件;焦点不在文本编辑器时 Cmd+C 复制整份配置 JSON.
        self.handle_clipboard_events(ui.ctx());
        self.apply_theme(ui.ctx());
        // 消化 spawn 在后台的写盘 / schema reload 结果(同步极快,只做 try_recv).
        // **必须在 drain_and_process_watcher_events 之前**:自动保存模式下, x86 Mac 上
        // FSEvents 推送 DataWrite 事件经常比 mpsc 后台写盘结果更早到达 UI 线程. 如果
        // drain 先跑, watcher 事件处理时 session.output_mtime 还是 spawn 前的旧值,
        // mtime 一致判断失败, 错误进入 dirty 分支 → 错误弹出「从磁盘重载」按钮.
        // poll 先跑能让 WriteResult 提前更新 output_mtime, drain 时 mtime 一致判断命中,
        // 正确识别为自写. (process_watcher_event 还有 write_in_progress 兜底判断,
        // 即使 mpsc 比 FSEvents 慢也能 cover, 见 BUG2 修复.)
        self.poll_write_results_all_sessions();
        self.poll_schema_reload_results();
        // 菜单「安装命令行工具…」的后台结果:与上面两条同属"后台任务消化",
        // osascript 在等用户输密码,结果只在这条通道回来.
        self.poll_cli_install();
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
            // 命令完成后 post_save_in_flight 被 drain_post_save_summaries 清除 → 自动解锁.
            // 文案 / 颜色 / 字号一次性解析好,这里只负责画.
            let blocking = self.blocking_overlay();
            if blocking.is_some() {
                ui.disable();
            }
            if show_menu_bar {
                menu::render_menu_bar(self, ui);
            }
            self.render_active_form(ui);
            if let Some(b) = blocking {
                egui::Area::new(egui::Id::unique("post_save_blocking"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .show(ui.ctx(), |ui| {
                        let mut text = egui::RichText::new(b.text).strong();
                        if let Some(color) = b.color {
                            text = text.color(color);
                        }
                        if let Some(size) = b.size {
                            text = text.size(size);
                        }
                        egui::Frame::default()
                            .fill(b.background.unwrap_or(egui::Color32::TRANSPARENT))
                            .inner_margin(egui::Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.label(text);
                            });
                    });
            }
        });

        self.poll_action_clicks(ui.ctx());
        self.poll_action_confirms(ui.ctx());
        // 必须在下面的 flush_if_dirty 之前:用户刚选中的路径要跟这一帧的
        // 其它改动一起落盘,而不是等到下一次触发.
        self.poll_path_picks(ui.ctx());
        notifications::drain_post_save_summaries(self);
        // form 模式:提交后等 save action 跑完再关窗,否则进程退出会截断后台线程.
        if self.form_ready_to_close() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.flush_if_dirty(ui.ctx());
        self.fire_deferred_save_actions(ui.ctx());
        notifications::expire_toast_if_needed(self);
        notifications::render_toast(self, ui.ctx());

        if self.show_help {
            modals::render_help(self, ui.ctx());
        }
        // 生成结果预览.与帮助窗口同档:不阻塞操作,用户会想边看边改.
        if self.show_preview {
            preview::render_preview(self, ui.ctx());
        }
        // action confirm 弹窗(危险 action 二次确认)
        if !self.pending_action_confirms.is_empty() {
            modals::render_action_confirm(self, ui.ctx());
        }
        if !self.pending_schema_reload.is_empty() {
            modals::render_schema_reload_confirm(self, ui.ctx());
        }
        // ROUND-3a UX-1:从 manifest 移除 schema 时的脏数据二次确认
        if !self.pending_schema_removals.is_empty() {
            modals::render_remove_schema_confirm(self, ui.ctx());
        }
        // 关窗时的未保存修改二次确认
        if self.pending_close_confirm {
            modals::render_close_confirm(self, ui.ctx());
        }
        // 关单个 tab 时的未保存修改二次确认
        if self.pending_close_tab_confirm.is_some() {
            modals::render_close_tab_confirm(self, ui.ctx());
        }
        // 「重置全部为默认」二次确认
        if self.pending_reset_all_confirm {
            modals::render_reset_all_confirm(self, ui.ctx());
        }
        // 「从磁盘重载」覆盖本地修改的二次确认
        if self.pending_reload_confirm.is_some() {
            modals::render_reload_confirm(self, ui.ctx());
        }

        // schema 加载告警弹窗(任意 session 失败 → 弹一次)
        if self.any_schema_load_warning() {
            modals::render_schema_warning(self, ui.ctx());
        }
        // manifest 加载告警弹窗(顶层)
        if self.manifest_warning.is_some() {
            modals::render_manifest_warning(self, ui.ctx());
        }

        if self.show_lint_window {
            modals::render_lint_window(self, ui.ctx());
        }
        if self.show_config_check {
            modals::render_config_check_window(self, ui.ctx());
        }

        // 开发者检查器(仅 debug 构建,菜单入口同款门禁).
        #[cfg(debug_assertions)]
        if self.show_inspector {
            inspector::render(self, ui.ctx());
        }

        if self.show_post_save_errors_window {
            notifications::render_post_save_errors_window(self, ui.ctx());
        }

        repaint::schedule_next_repaint(self, ui.ctx());
        self.capture_window_geometry(ui.ctx());
    }

    /// 界面状态是否落盘,由 `[ui] remember_ui_state` 决定(缺省不落盘).
    ///
    /// 这条同时管两份东西:egui 的 `Memory`(滚动位置 / 折叠 / 内部窗口几何),
    /// 以及**原生窗口的尺寸与位置**(schema 没写 `window` 段时,见
    /// [`super::window_geometry`]).窗口本身仍不走 eframe 的 `persist_window` ——
    /// `main.rs` 把它关成 `false`,因为那条路**读**不受开关控制,会在 app 构造之前
    /// 就用上次几何盖掉 schema 的 `window.*`.我们自己存,才控得住"谁说了算".
    fn persist_egui_memory(&self) -> bool {
        self.active_or_legacy_session().is_some_and(|s| {
            crate::schema::ui_show_with_manifest(Some(&self.manifest), &s.schema, |u| {
                u.remember_ui_state
            })
        })
    }

    /// 退出 / 自动存档时,把界面语言写进 eframe 存档.
    ///
    /// **走这条而不用 `persist_egui_memory`**:那个开关由 schema 的
    /// `remember_ui_state` 决定(缺省 false),管的是 egui `Memory` —— 滚动位置、
    /// 分组折叠、内部窗口几何.语言是用户显式按下来的偏好,不该被一个"记住滚动
    /// 位置"的开关捎带着关掉.eframe 调 `save()` 时并不看 `persist_egui_memory()`
    /// (见 `eframe::native::epi_integration` 里 `Frame::save` 的两段),所以这里
    /// 独立于它落盘.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(LANG_STORAGE_KEY, self.lang.code().to_string());
        storage.set_string(
            LANG_FROM_MANIFEST_STORAGE_KEY,
            // 没有 manifest 语言时存空串 —— 读回来是 `None`,与"没存过"等价.
            self.lang_from_manifest
                .map(crate::i18n::Lang::code)
                .unwrap_or_default()
                .to_string(),
        );
        // 窗口几何按本帧看到的存.拿不到(还没有一帧 / headless)就保持原样不动 ——
        // 用默认值覆盖等于把用户上次摆好的窗口抹掉.
        //
        // **开关关着就不写**(与 `restore_window_geometry` 对称):`remember_ui_state`
        // 缺省 false 的整个理由就是"别替所有人往用户目录写东西",只写不读同样违背它.
        if eframe::App::persist_egui_memory(self)
            && let Some(geo) = self.last_window_geometry
        {
            eframe::set_value(storage, super::window_geometry::WINDOW_GEOMETRY_KEY, &geo);
        }
    }
}

impl ConfigApp {
    /// 从 eframe 存档恢复上次的界面语言.
    ///
    /// 在**第一帧画出来之前**调,否则会先闪一下中文再跳成英文.
    ///
    /// 谁说了算交给 [`crate::i18n::resolve_startup_lang`](manifest 变了听
    /// manifest、没变听用户),这里只负责把它的三个输入凑齐:manifest 里现在写的、
    /// 上次存下的用户选择、上次存下的 manifest 值.
    ///
    /// `storage` 为 `None`(eframe 拿不到存档目录)时等同于全新用户,走默认中文.
    pub fn restore_lang(&mut self, storage: Option<&dyn eframe::Storage>) {
        let read = |key: &str| storage.and_then(|s| s.get_string(key));
        let manifest = crate::schema::ui_language_with_manifest(Some(&self.manifest));

        self.lang = crate::i18n::resolve_startup_lang(
            manifest,
            read(LANG_STORAGE_KEY)
                .as_deref()
                .and_then(crate::i18n::Lang::from_code),
            read(LANG_FROM_MANIFEST_STORAGE_KEY)
                .as_deref()
                .and_then(crate::i18n::Lang::from_code),
        );
        // 记下这一刻的 manifest 值:下次启动才分得清"manifest 一直写着 en"和
        // "manifest 刚被人从 zh 改成 en" —— 前者听用户的,后者才复位.
        self.lang_from_manifest = manifest;
    }

    /// 从 eframe 存档恢复上次的窗口尺寸与位置(等首帧再发出去).
    ///
    /// 两个条件都满足才读:开了 `remember_ui_state`,且 schema **没写** `window` 段.
    /// 后者是关键 —— 写了就整段归 schema,存档里那份不该插一脚.
    ///
    /// 与 [`Self::restore_lang`] 同一时机(`main.rs` 拿到 `CreationContext` 之后):
    /// 那时还没出帧,存档里的 `egui` 记忆也刚被 eframe 应用过.
    pub fn restore_window_geometry(&mut self, storage: Option<&dyn eframe::Storage>) {
        if !eframe::App::persist_egui_memory(self) {
            return;
        }
        if self
            .active_or_legacy_session()
            .is_some_and(|s| s.schema.window.is_some())
        {
            return;
        }
        self.pending_window_geometry =
            storage.and_then(|s| eframe::get_value(s, super::window_geometry::WINDOW_GEOMETRY_KEY));
    }
}
