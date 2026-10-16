use super::notifications;
use super::{ConfigApp, DoWriteOutcome, ToastKind, default_write_debounce};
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
    /// 把当前激活 session 的配置复制成 output 文本到剪贴板.
    ///
    /// 走 output 的渲染逻辑而不是扁平 state —— 贴出来要和文件里那份结构一致,
    /// 用户报问题、跟别人对比配置时才能直接用.
    ///
    /// **格式跟随 `output.format`**:TOML 用户贴给对方的通常也是 TOML,而且这条路与
    /// 写盘共用 `io::render_output`,贴出去的就是落盘那份(含 read-modify-write 保留的
    /// 用户注释).没有 `output` 段的 schema 按 JSON —— 那种 schema 本来就没有别的格式可谈.
    pub fn copy_config(&mut self, ctx: &eframe::egui::Context) {
        let rendered = match self.active_or_legacy_session() {
            Some(s) => {
                let format = s
                    .schema
                    .output
                    .as_ref()
                    .map(|o| o.format)
                    .unwrap_or(crate::schema::OutputFormat::Json);
                crate::io::render_output(s.output_path.as_deref(), &s.schema, &s.state, format)
            }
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
    /// 把所有 session 的待写改动推到落盘(manual 模式只清 `dirty` 标志,不写).
    ///
    /// 覆盖**所有** session 而不是只 active 那个:后台 tab 停在 dirty 时,
    /// `single_session_repaint_strategy` 每帧都给 `ZERO`(立即重绘),却没人 flush
    /// —— 于是应用永久满帧重绘,而"auto 保存"对后台 tab 又名不副实
    /// (改动要等切回去或关窗才落盘).
    pub fn flush_if_dirty(&mut self) {
        for s in self.sessions.values_mut() {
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
            notifications::show_toast_error(
                self,
                "未设置 output 路径,改动无处可写 —— 在 schema 的 output.path 里指定",
            );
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
    /// 「重置全部为默认」的入口(Edit 菜单 / `Cmd+Shift+R`):只挂上确认框,不动数据.
    pub fn request_reset_all(&mut self) {
        self.pending_reset_all_confirm = true;
    }

    /// 用户在确认框里点了「重置为默认」:整份 state 清成 schema 默认值.
    ///
    /// 撤销栈一并清空 —— 旧 delta 记的是"重置前那一刻某个字段的旧值",逐条回放只会
    /// 得到"一个字段回到旧值、其余仍是默认"的混合态,那不是用户以为的那个"撤销重置".
    /// 代价是这一步不可逆,所以两个入口都必须先过 [`Self::request_reset_all`].
    pub fn confirm_reset_all(&mut self) {
        self.pending_reset_all_confirm = false;
        if let Some(s) = self.active_or_legacy_session_mut() {
            s.state.reset(&s.schema);
            s.undo_stack = crate::state::UndoStack::new();
            s.mark_dirty();
        }
        notifications::show_toast(self, "已重置全部为默认", ToastKind::Info);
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
