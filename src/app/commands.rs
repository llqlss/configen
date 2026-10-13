use super::notifications;
use super::{ConfigApp, DoWriteOutcome, LEGACY_SCHEMA_ID, ToastKind, default_write_debounce};
use std::time::Duration;

impl ConfigApp {
    /// 代理层:per-session method 路由到当前激活 session.
    pub fn mark_dirty(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            s.mark_dirty();
        }
    }
    pub fn is_manual_mode(&self) -> bool {
        self.active_or_legacy_session()
            .map(|s| s.is_manual_mode())
            .unwrap_or(false)
    }

    /// 窗口关闭请求的处理.
    ///
    /// 返回 `true` = 已取消本次关闭(需要用户先确认,确认框见
    /// `modals::render_close_confirm`).
    ///
    /// auto 模式的未保存修改直接同步落盘 —— 它们本来就该写,只是 debounce 还没到,
    /// 不是用户的选择.manual 模式的未应用修改不能替用户决定,退回确认框.
    ///
    /// 已知边界:同步写盘会走 `do_write` 的完整路径,因此也会触发一次 `save` 触发的
    /// action(外部脚本).而关窗意味着进程即将退出,那个后台脚本不一定跑得完.
    /// 没在这里特殊处理 —— 「写盘就触发 save action」是一致语义,为关窗开例外反而
    /// 更难解释.
    pub fn handle_close_request(&mut self) -> bool {
        if self.close_confirmed {
            return false;
        }
        // auto 模式:把 debounce 还没到的那点尾巴补上.
        for s in self.sessions.values_mut() {
            if s.dirty && !s.is_manual_mode() && s.output_path.is_some() {
                s.force_flush_now();
            }
        }
        // 仍未落盘的一律拦下来.`last_save_error` 遗留也算 —— 那表示最近一次写盘失败,
        // 数据只在内存里.
        let unsaved = self
            .sessions
            .values()
            .any(|s| s.has_unsaved_changes() || s.last_save_error.is_some());
        if unsaved {
            self.pending_close_confirm = true;
            return true;
        }
        false
    }
    /// 把当前激活 session 的配置复制成 JSON 到剪贴板.
    ///
    /// 走 output 的渲染逻辑而不是扁平 state —— 贴出来要和文件里那份结构一致,
    /// 用户报问题、跟别人对比配置时才能直接用.
    ///
    /// 固定 JSON,不跟随 `output.format`:TOML 用户想贴给别人的通常也是 JSON.
    pub fn copy_config_json(&mut self, ctx: &eframe::egui::Context) {
        let rendered = match self.active_or_legacy_session() {
            Some(s) => crate::io::render_output_json(&s.schema, &s.state),
            None => Err("没有打开的 schema".to_string()),
        };
        match rendered {
            Ok(text) => {
                ctx.copy_text(text);
                notifications::show_toast(self, "已复制当前配置到剪贴板", ToastKind::Success);
            }
            Err(detail) => notifications::show_toast_error(self, detail),
        }
    }

    pub fn write_debounce(&self) -> Duration {
        self.active_or_legacy_session()
            .map(|s| s.write_debounce())
            .unwrap_or(default_write_debounce())
    }
    pub fn flush_if_dirty(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            s.flush_if_dirty();
        }
    }
    pub fn do_write(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut()
            && let DoWriteOutcome::Failed(e) = s.do_write()
        {
            notifications::show_toast_error(self, format!("保存失败:{e}"));
        }
    }
    pub fn apply_now(&mut self) {
        // 第 1 步:只读快照,避免嵌套 mut borrow.
        // H-IO-5:`has_unapplied` 之前用 `s.manual_pending || s.dirty`,
        // 漏掉了 `s.state.is_dirty()`(用户在同一帧内编辑 TextEdit + 按 Cmd+S 时,
        // `state.dirty` 已 true,但 `session.dirty` 还没在 `render_active_form` 末尾
        // 被 flush 过去,旧路径会误判 has_unapplied = false,弹"没有未应用的修改"
        // 把本帧编辑推迟到下一帧,键盘党会以为 Cmd+S 失效).
        // 现在用 `SchemaSession::has_unsaved_changes` 这个统一 dirty 三态判定.
        let (has_output, has_unapplied) = {
            let Some(s) = self.active_or_legacy_session() else {
                return;
            };
            (s.output_path.is_some(), s.has_unsaved_changes())
        };
        if !has_output {
            notifications::show_toast_error(self, "未设置 output 路径,请先通过 File → Open 选择");
            return;
        }
        if !has_unapplied {
            notifications::show_toast(self, "没有未应用的修改", ToastKind::Info);
            return;
        }
        // 第 2 步:写盘
        let last_err: Option<String> = {
            let s = self.active_or_legacy_session_mut();
            let Some(s) = s else { return };
            s.force_flush_now();
            s.last_save_error.clone()
        };
        match last_err {
            None => notifications::show_toast(self, "已应用修改", ToastKind::Success),
            Some(err) => notifications::show_toast_error(self, format!("保存失败:{err}")),
        }
    }
    pub fn open_dialog(&mut self) {
        // ROUND-3a BUG-3:在调 SchemaSession::open_output_dialog 之前先快照
        //   旧 output_path — 切完后用它告诉 watcher.unwatch,让旧路径不再被监听.
        //   session id 也提前 snapshot,避免后续 register 时和 mut borrow 冲突.
        let id_snapshot = self
            .active
            .clone()
            .unwrap_or_else(|| LEGACY_SCHEMA_ID.to_string());
        let old_output = self
            .sessions
            .get(&id_snapshot)
            .and_then(|s| s.output_path.clone());
        if let Some(s) = self.active_or_legacy_session_mut()
            && let Some(path) = s.open_output_dialog()
        {
            // 有地方可写了 → 撤掉状态栏那条"改动不会写盘".此后新的改动会连同当前
            // state 一起写出去,那条提示再说就是假的.
            s.write_dropped_no_output = false;
            // 旧 output watcher 必须解注册 — watcher 内部按 canonical 路径去重,
            // 如果不解注册,旧路径上的外部修改会触发已经过期的 session,产生误报 toast.
            if let Some(old) = old_output {
                self.watcher.unwatch(&old);
            }
            // 新 output 路径走 register_session_watchers(内部会按 reload_policy 决定
            // 是否 watch output 文件).schema 路径上 watch 是按 canonical 去重的,
            // 多次注册幂等,不影响.
            self.register_session_watchers(&id_snapshot);
            notifications::show_toast(
                self,
                format!("输出已切换到 {}", path.display()),
                ToastKind::Info,
            );
        }
    }
    pub fn reveal_in_finder(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            match s.reveal_in_finder() {
                Ok(()) => {
                    let p = s
                        .output_path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    notifications::show_toast(
                        self,
                        format!("已在文件管理器中定位 {p}"),
                        ToastKind::Info,
                    );
                }
                Err(e) => notifications::show_toast_error(self, format!("定位失败:{e}")),
            }
        }
    }
    pub fn reload_active_schema(&mut self) {
        let active_id_snapshot = self.active.clone();
        let r = if let Some(s) = self.active_or_legacy_session_mut() {
            s.reload_schema_from_disk()
        } else {
            Err("没有激活的 session".into())
        };
        match r {
            Ok(()) => {
                // 重载后,如果新 schema 的 window 与旧的不同,需要按新尺寸调整窗口.
                if let Some(id) = active_id_snapshot.as_deref() {
                    self.handle_schema_reload(id);
                }
                notifications::show_toast(self, "schema 已重新加载", ToastKind::Info)
            }
            Err(e) => notifications::show_toast_error(self, format!("schema 重载失败:{e}")),
        }
    }
    pub fn undo_via_menu(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            if !s.undo_stack.can_undo() {
                return;
            }
            if let Some(prev) = s.undo_stack.undo(&s.state) {
                s.state.apply_undo_entry(prev);
                s.mark_dirty();
                notifications::show_toast(self, "撤销", ToastKind::Info);
            }
        }
    }
    pub fn redo_via_menu(&mut self) {
        if let Some(s) = self.active_or_legacy_session_mut() {
            if !s.undo_stack.can_redo() {
                return;
            }
            if let Some(next) = s.undo_stack.redo(&s.state) {
                s.state.apply_undo_entry(next);
                s.mark_dirty();
                notifications::show_toast(self, "重做", ToastKind::Info);
            }
        }
    }
    /// 跨 sessions 调用 [`SchemaSession::poll_write_results`].
    /// auto-save 成功的反馈通过 `last_save_at` 反映到状态栏;失败(后台 panic /
    /// fs::write err / spawn WriteResult 被 drop)现在会通过 `show_toast_error`
    /// 弹一条 persistent 红色提示 — 与手动 Apply 路径行为对齐.
    pub fn poll_write_results_all_sessions(&mut self) {
        // 先收集失败信息再一次性 toast,避免在 self.sessions.iter_mut() 的活跃 borrow
        // 内调用 show_toast_error 引发 E0499 二次可变借用.
        let mut failures: Vec<String> = Vec::new();
        for (_, s) in self.sessions.iter_mut() {
            if let DoWriteOutcome::Failed(err) = s.poll_write_results() {
                failures.push(format!("保存失败: {err:#}"));
            }
        }
        for msg in failures {
            notifications::show_toast_error(self, msg);
        }
    }
}
