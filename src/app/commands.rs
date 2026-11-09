use super::notifications;
use super::{ConfigApp, DoWriteOutcome, ToastKind, default_write_debounce};
use crate::i18n::{t, t_fmt};
use serde_json::Value;
use std::time::Duration;

/// 撤销 / 重做的方向.`undo_step` 两条路只差这一格,不写两份.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Undo,
    Redo,
}

/// 值在 toast 文案里的写法:紧凑 JSON,超过 24 个字符就截断.
///
/// 按**字符**而不是字节截断 —— 中文 / 路径里按字节切会切出半个字.
/// 24 这个数:toast 只有一行,几百字符的路径会把整条撑满.
fn toast_value(v: &Value) -> String {
    const MAX_CHARS: usize = 24;
    let raw = v.to_string();
    if raw.chars().count() <= MAX_CHARS {
        return raw;
    }
    format!("{}…", raw.chars().take(MAX_CHARS).collect::<String>())
}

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
        // form 模式:提交前关窗 = 取消填写,不弹「未保存」确认 —— 用户已经明确放弃.
        // 提交后窗口还开着,是在等 `trigger = "save"` 的后台 action 跑完
        // (`form_ready_to_close`);此刻放行会让进程立刻退出、后台线程被截断,
        // 而退出码仍是 0 —— 调用方脚本会误判成功.先取消这次关闭,交给自动关窗收尾.
        if self.form_mode {
            return self.form_submitted && !self.form_ready_to_close();
        }
        if self.close_confirmed {
            return false;
        }
        // auto 模式:把 debounce 还没到的那点尾巴补上.
        //
        // 用 `has_unsaved_changes()` 而不是 `dirty`:路径选择等操作在渲染**之后**
        // 才 `set_with_undo`,下一帧关窗时 `state.dirty` 已置位而 `session.dirty`
        // 还没转移 —— 只看后者会漏写,随后又因为 state 脏弹出一个没有保存出口
        // 的确认框.
        for s in self.sessions.values_mut() {
            if s.has_unsaved_changes() && !s.is_manual_mode() && s.output_path.is_some() {
                s.force_flush_now_for_close(self.lang);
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
                let format = s.schema.output_format();
                crate::io::render_output(s.output_path.as_deref(), &s.schema, &s.state, format)
            }
            None => Err(t(self.lang, "toast.no_open_schema").to_string()),
        };
        match rendered {
            Ok(text) => {
                ctx.copy_text(text);
                notifications::show_toast(
                    self,
                    t(self.lang, "toast.copied_config"),
                    ToastKind::Success,
                );
            }
            Err(detail) => notifications::show_toast_error(self, detail),
        }
    }

    pub fn write_debounce(&self) -> Duration {
        self.active_or_legacy_session()
            .map(|s| s.write_debounce())
            .unwrap_or(default_write_debounce())
    }
    /// auto 模式下按 `Cmd/Ctrl+S`(或 `Cmd+Enter`):立刻把 debounce 还没到的那点改动
    /// 写下去,并回一句.
    ///
    /// 此前这个键的判定里写着 `&& app.is_manual_mode()`,auto 模式连一个分支都没有 ——
    /// 按下去是**绝对沉默**:没有 toast、菜单里没有对应项(Edit 里那条已移除)、状态栏
    /// 也不动.而 `Cmd+S` 是条件反射,沉默只会让人怀疑自己漏了什么.
    /// 按一下就立刻落盘,正好是他按这个键时想要的那件事.
    ///
    /// 没有待保存的改动时**不写盘**:`do_write` 不看 dirty 有没有变化就直接重写文件,
    /// 而"写盘"还会触发 `trigger = "save"` 的 action —— 空按键不该惊动用户的脚本.
    pub fn flush_auto_now(&mut self) {
        let (has_output, has_unapplied) = {
            let Some(s) = self.active_or_legacy_session() else {
                return;
            };
            (s.output_path.is_some(), s.has_unsaved_changes())
        };
        if !has_output {
            notifications::show_toast_error(self, t(self.lang, "toast.no_output"));
            return;
        }
        if !has_unapplied {
            notifications::show_toast(self, t(self.lang, "toast.nothing_to_save"), ToastKind::Info);
            return;
        }
        let lang = self.lang;
        let (prev_err, err) = {
            let Some(s) = self.active_or_legacy_session_mut() else {
                return;
            };
            let prev_err = s.last_save_error.clone();
            s.force_flush_now(lang);
            (prev_err, s.last_save_error.clone())
        };
        match err {
            None => {
                // 上一次失败的红条是同一次保存的旧账,成功即解决 —— 先收掉再报成功,
                // 否则成功提示会被 persistent 守卫丢弃,界面停在「保存失败」.
                if let Some(prev) = prev_err {
                    notifications::clear_resolved_save_error(self, &prev);
                }
                // 盘上已经是我们的版本,排队的「外部改动」被这次写盘覆盖了 ——
                // 不清的话状态栏的「从磁盘重载」会长期挂着,点下去还会把刚写的
                // 内容当成外部改动强行 reseed(清 dirty + 清撤销栈).
                if let Some(id) = self.active_or_legacy_id() {
                    self.pending_external_changes.remove(&id);
                }
                notifications::show_toast(self, t(self.lang, "toast.saved"), ToastKind::Success)
            }
            Some(e) => {
                let msg = t_fmt(self.lang, "toast.save_failed", &[("err", &e)]);
                notifications::show_toast_error(self, msg)
            }
        }
    }

    /// 把所有 session 的待写改动推到落盘(manual 模式只清 `dirty` 标志,不写).
    ///
    /// 覆盖**所有** session 而不是只 active 那个:后台 tab 停在 dirty 时,
    /// `single_session_repaint_strategy` 每帧都给 `ZERO`(立即重绘),却没人 flush
    /// —— 于是应用永久满帧重绘,而"auto 保存"对后台 tab 又名不副实
    /// (改动要等切回去或关窗才落盘).
    ///
    /// 用户正在输入框里打字、且保存会锁界面时本次跳过(见
    /// [`ConfigApp::autosave_deferred`]):否则写盘触发的 blocking 遮罩会清掉焦点.
    /// 失焦后的下一帧会照常写盘.
    pub fn flush_if_dirty(&mut self, ctx: &egui::Context) {
        // 仍在打字、且本帧没有"离开上一个输入框"的事件 → 不写.
        // 换字段(A → B)时文本焦点仍在,但 A 的编辑已经结束,要写.
        if self.autosave_deferred(ctx) && !self.text_focus_lost {
            return;
        }
        // 文本焦点刚离开:on_blur 的改动不等 debounce,当帧就写.
        let lost = self.text_focus_lost;
        // 有未决外部改动的 session 暂停自动保存:先把 id 收成快照,避免一边
        // 可变遍历 sessions 一边查同一张 map,也避免循环里查两次.
        // 手动保存不受影响 —— `flush_if_dirty` 在 manual 模式本来就不写.
        let blocked: std::collections::HashSet<String> =
            self.pending_external_changes.keys().cloned().collect();
        for (id, s) in self.sessions.iter_mut() {
            if blocked.contains(id) {
                continue;
            }
            if lost && s.save_mode() == crate::schema::SaveMode::OnBlur {
                s.last_write = std::time::Instant::now() - s.write_debounce();
            }
            s.flush_if_dirty();
        }
    }

    /// 执行 `on_blur` 模式攒住的 blocking save action(离开输入框后合并跑一次).
    pub fn fire_deferred_save_actions(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() && ctx.input(|i| i.focused) {
            return;
        }
        for s in self.sessions.values_mut() {
            // 写盘在飞:等结果回来,`trigger_action` 会带上欠下的 hook 一起跑.
            if s.write_in_progress {
                continue;
            }
            s.fire_deferred_save_actions();
        }
    }
    pub fn do_write(&mut self) {
        let lang = self.lang;
        if let Some(s) = self.active_or_legacy_session_mut()
            && let DoWriteOutcome::Failed(e) = s.do_write(lang)
        {
            // `{e:#}` 而不是 `{e}`:anyhow 的 alternate 会把整条错误链打出来,
            // 只取最外层的话"保存失败:xxx"往往只剩一句最泛的上下文.
            let detail = format!("{e:#}");
            let msg = t_fmt(self.lang, "toast.save_failed", &[("err", &detail)]);
            notifications::show_toast_error(self, msg);
        }
    }
    pub fn apply_now(&mut self) {
        // form 模式:Apply = 提交并输出,不看 dirty(没改动也能提交).
        if self.form_mode {
            self.submit_form();
            return;
        }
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
            notifications::show_toast_error(self, t(self.lang, "toast.no_output"));
            return;
        }
        if !has_unapplied {
            notifications::show_toast(self, t(self.lang, "toast.no_unapplied"), ToastKind::Info);
            return;
        }
        // 第 2 步:写盘
        let lang = self.lang;
        let (prev_err, last_err): (Option<String>, Option<String>) = {
            let s = self.active_or_legacy_session_mut();
            let Some(s) = s else { return };
            let prev_err = s.last_save_error.clone();
            s.force_flush_now(lang);
            (prev_err, s.last_save_error.clone())
        };
        match last_err {
            None => {
                if let Some(prev) = prev_err {
                    notifications::clear_resolved_save_error(self, &prev);
                }
                // 同 flush_auto_now:写盘成功后排队的外部改动已作废.
                if let Some(id) = self.active_or_legacy_id() {
                    self.pending_external_changes.remove(&id);
                }
                notifications::show_toast(self, t(self.lang, "toast.applied"), ToastKind::Success)
            }
            Some(err) => {
                let msg = t_fmt(self.lang, "toast.save_failed", &[("err", &err)]);
                notifications::show_toast_error(self, msg)
            }
        }
    }
    /// form 模式的提交:有 output 就同步写盘(顺带触发 save action),再渲染结果.
    ///
    /// 渲染结果先放进 slot,由 `main_loop` 等 save action 结束后再关窗;
    /// 这里不直接发 `Close`,否则后台 action 线程会被进程退出截断.
    fn submit_form(&mut self) {
        let lang = self.lang;
        let force_json = self.form_json;
        let rendered = {
            let Some(s) = self.active_or_legacy_session_mut() else {
                return;
            };
            // 没改动也提交:用户点 Apply 就是明确的提交动作,不看 dirty.
            let wrote = if s.output_path.is_some() {
                match s.do_write(lang) {
                    DoWriteOutcome::Failed(e) => Err(format!("{e:#}")),
                    _ => Ok(()),
                }
            } else {
                Ok(())
            };
            wrote.and_then(|()| {
                if force_json {
                    crate::io::render_output_json(&s.schema, &s.state)
                } else {
                    crate::io::render_output(
                        s.output_path.as_deref(),
                        &s.schema,
                        &s.state,
                        s.schema.output_format(),
                    )
                }
            })
        };
        match rendered {
            Ok(body) => {
                if let Some(slot) = &self.form_slot {
                    *slot.body.lock().unwrap_or_else(|p| p.into_inner()) = Some(body);
                }
                self.form_submitted = true;
            }
            Err(detail) => {
                let msg = t_fmt(lang, "toast.save_failed", &[("err", &detail)]);
                notifications::show_toast_error(self, msg);
            }
        }
    }

    /// form 提交后是否已经可以关窗(所有 save action 都跑完).
    pub fn form_ready_to_close(&self) -> bool {
        self.form_mode
            && self.form_submitted
            && !self.sessions.values().any(|s| s.post_save_in_flight > 0)
    }

    /// 同步重载指定 session 的 schema.成功后来时要连同运行期副作用一起应用
    /// (窗口 / 主题 / watcher / 标题) —— 菜单与侧边栏两个入口共用这一条.
    pub fn reload_schema_for(&mut self, id: &str, lang: crate::i18n::Lang) -> Result<(), String> {
        // 先取消更早 spawn 的后台那一路,否则它回来时会用旧内容覆盖这次读到的版本.
        self.cancel_schema_reload(id);
        let s = self
            .sessions
            .get(id)
            .ok_or_else(|| t(lang, "toast.no_active_session").to_string())?;
        let path = match &s.source {
            crate::io::SchemaSource::File(p) => p.clone(),
            crate::io::SchemaSource::Builtin => {
                return Err(t(lang, "toast.schema_builtin_no_reload").to_string());
            }
        };
        let raw = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let new_schema = crate::schema::parse_schema_for_reload(&raw, &path, lang)?;
        let lint = Some(crate::cli::lint_file(&raw, &path, lang));
        let parsed_mtime = crate::io::read_mtime(&path);
        let diff = super::schema_reload::diff_schemas(&s.schema, &new_schema);
        // 与自动重载同一策略:有未保存编辑且结构会删值/重置类型时才先审查.
        // 手动点「重载」本身就表示要看新内容;干净 session 不必多一步确认.
        if s.has_unsaved_changes() && diff.drops_values() {
            let s = self.sessions.get_mut(id).expect("checked above");
            // 记下已读版本,避免后台 5s 轮询在用户读 diff 时反复覆盖 pending.
            s.schema_mtime = parsed_mtime;
            self.pending_schema_reload.retain(|p| p.id != id);
            self.pending_schema_reload.push(super::PendingSchemaReload {
                id: id.to_string(),
                schema: new_schema,
                lint,
                parsed_mtime,
                diff,
            });
            return Ok(());
        }
        // 立即应用必须把本条放到队首:队列里可能已有别的 session 的待确认项,
        // `apply_pending_schema_reload` 只会取第一项.同一 session 的旧 pending
        // 要先摘掉,否则新旧两份候选会排队,应用第二份时用的是过期内容.
        self.pending_schema_reload.retain(|p| p.id != id);
        self.pending_schema_reload.insert(
            0,
            super::PendingSchemaReload {
                id: id.to_string(),
                schema: new_schema,
                lint,
                parsed_mtime,
                diff,
            },
        );
        self.apply_pending_schema_reload(false);
        Ok(())
    }

    /// 对当前 session 应用命名 profile.
    pub fn apply_profile(&mut self, name: &str) {
        let lang = self.lang;
        let Some(id) = self.active_or_legacy_id() else {
            notifications::show_toast_error(self, t(lang, "toast.no_active_session"));
            return;
        };
        let result = self
            .sessions
            .get_mut(&id)
            .map(|s| s.apply_profile_with_lang(name, lang));
        match result {
            Some(Ok(n)) => {
                let msg = t_fmt(
                    lang,
                    "toast.profile_applied",
                    &[("name", name), ("n", &n.to_string())],
                );
                notifications::show_toast(self, msg, ToastKind::Info);
            }
            Some(Err(e)) => {
                let msg = t_fmt(lang, "toast.profile_failed", &[("err", &e)]);
                notifications::show_toast_error(self, msg);
            }
            None => notifications::show_toast_error(self, t(lang, "toast.no_active_session")),
        }
    }

    /// 对当前 session 应用命名 recipe.
    pub fn apply_recipe(&mut self, name: &str) {
        let lang = self.lang;
        let Some(id) = self.active_or_legacy_id() else {
            notifications::show_toast_error(self, t(lang, "toast.no_active_session"));
            return;
        };
        let result = self
            .sessions
            .get_mut(&id)
            .map(|s| s.apply_recipe_with_lang(name, lang));
        match result {
            Some(Ok(n)) => {
                let msg = t_fmt(
                    lang,
                    "toast.recipe_applied",
                    &[("name", name), ("n", &n.to_string())],
                );
                notifications::show_toast(self, msg, ToastKind::Info);
            }
            Some(Err(e)) => {
                let msg = t_fmt(lang, "toast.recipe_failed", &[("err", &e)]);
                notifications::show_toast_error(self, msg);
            }
            None => notifications::show_toast_error(self, t(lang, "toast.no_active_session")),
        }
    }

    pub fn reload_active_schema(&mut self) {
        let lang = self.lang;
        let r = match self.active_or_legacy_id() {
            Some(id) => self.reload_schema_for(&id, lang),
            None => Err(t(lang, "toast.no_active_session").to_string()),
        };
        match r {
            Ok(()) => {
                let id = self.active_or_legacy_id();
                let deferred = id
                    .as_deref()
                    .is_some_and(|id| self.pending_schema_reload.iter().any(|p| p.id == id));
                let key = if deferred {
                    "toast.schema_reload_pending"
                } else {
                    "toast.schema_reloaded"
                };
                notifications::show_toast(self, t(self.lang, key), ToastKind::Info)
            }
            Err(e) => {
                let msg = t_fmt(self.lang, "toast.schema_reload_failed", &[("err", &e)]);
                notifications::show_toast_error(self, msg)
            }
        }
    }
    /// 启动读 output 失败后,从状态栏按钮手动重试一次.
    pub fn retry_startup_output_read(&mut self) {
        let lang = self.lang;
        let Some(id) = self.active_or_legacy_id() else {
            notifications::show_toast_error(self, t(lang, "toast.no_active_session"));
            return;
        };
        if let Some(s) = self.sessions.get(&id) {
            if s.has_unsaved_changes() {
                notifications::show_toast_error(self, t(lang, "toast.output_retry_dirty"));
                return;
            }
            if s.output_path.is_none() {
                notifications::show_toast_error(self, t(lang, "toast.output_retry_no_output"));
                return;
            }
        }
        let has_retryable_error = self
            .sessions
            .get(&id)
            .is_some_and(|s| s.startup_read_error.is_some());
        if !has_retryable_error {
            // 错误已被其它路径解决(例如外部 reload);不要再报“已重新读取”.
            return;
        }
        let result = match self.sessions.get_mut(&id) {
            Some(s) => s.retry_startup_output_read(),
            None => Err(t(lang, "toast.no_active_session").to_string()),
        };
        match result {
            Ok(()) => {
                // 这次读取已经接受了磁盘上的内容,旧的外部变更提示不能再挂起.
                self.pending_external_changes.remove(&id);
                // 待确认 action 绑定的是替换前的值;保留会让用户确认后执行到新值上.
                self.pending_action_confirms.retain(|p| p.session_id != id);
                notifications::show_toast(
                    self,
                    t(lang, "toast.output_reloaded"),
                    ToastKind::Success,
                );
            }
            Err(e) => {
                let msg = t_fmt(lang, "toast.output_reload_failed", &[("err", &e)]);
                notifications::show_toast_error(self, msg)
            }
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
        notifications::show_toast(self, t(self.lang, "toast.reset_all"), ToastKind::Info);
    }

    pub fn undo_via_menu(&mut self, ctx: &eframe::egui::Context) {
        self.undo_step(Direction::Undo, ctx);
    }
    pub fn redo_via_menu(&mut self, ctx: &eframe::egui::Context) {
        self.undo_step(Direction::Redo, ctx);
    }

    /// 走一步撤销 / 重做,并把**改了哪个字段、从什么变成什么**说出来.
    ///
    /// 撤销的实际效果是"某个字段的值悄悄变了",而那个字段很可能在视野之外(大 schema
    /// 里滚到下面改了两处,再按 `Cmd+Z`):此前只弹一句「撤销」,用户看到的是屏幕毫无
    /// 变化 + 一个通用词,既不知道刚动了什么,也不知道该不该再按一次.
    /// `UndoEntry` 里一直就有 `key` 与 `old_value`,label 也能从 schema 查出来 ——
    /// 信息一直是齐的,只是没人用.
    ///
    /// 顺带把那个字段滚进视野(`ui::arm_scroll_to_item`):"看得见"比"读得到"快.
    pub fn undo_step(&mut self, dir: Direction, ctx: &eframe::egui::Context) {
        // 见下面截断提示那段:persistent 错误 toast 在屏时 `show_toast` 会丢消息.
        let toast_blocks = self.toast.as_ref().is_some_and(|t| t.persistent);
        let Some(s) = self.active_or_legacy_session_mut() else {
            return;
        };
        let entry = match dir {
            Direction::Undo => s.undo_stack.undo(&s.state),
            Direction::Redo => s.undo_stack.redo(&s.state),
        };
        let Some(entry) = entry else {
            // 撤到底了.若此前因容量上限丢过最旧的一步,这时候说一句,否则用户
            // 按下去毫无反应,只会以为按键坏了(界面完全没变).
            //
            // `toast_blocks` 先探:persistent 错误 toast 在屏时 `show_toast` 会
            // 直接丢弃消息(见 notifications::show_toast).若先 take 再 show,
            // 标志被清掉、文案被吞掉,用户就永远收不到这条提示了 —— 保留标志,
            // 等错误 toast 被关掉后的下一次撤销再提示.
            if dir == Direction::Undo && !toast_blocks && s.undo_stack.take_truncated_notice() {
                notifications::show_toast(
                    self,
                    t_fmt(
                        self.lang,
                        "toast.undo_truncated",
                        &[("limit", &crate::state::UNDO_LIMIT.to_string())],
                    ),
                    ToastKind::Info,
                );
            }
            return;
        };
        // `apply_undo_entry` 消费 entry,而下面要拿 key 去查 label 和值.
        let key = entry.key.clone();
        let before = s.state.get(&key).cloned().unwrap_or(Value::Null);
        s.state.apply_undo_entry(entry);
        let after = s.state.get(&key).cloned().unwrap_or(Value::Null);
        s.mark_dirty();
        // label 查不到就退回 key(字段刚被 schema 重载删掉之类的边缘情况)——
        // 报一个 key 也比报一个通用词强.
        let item = s.schema.all_items().into_iter().find(|i| i.key == key);
        // secret 字段的掩码只在输入框那一层生效(ui::render_masked_singleline);
        // 这里若不拦,一次撤销就把刚敲的密码前 24 个字符念到屏幕上 —— 掩码控件
        // 存在的意义当场作废.固定长度的圆点也不泄露长度.
        let secret = item.as_ref().is_some_and(|i| i.secret_enabled());
        let display_value = |v: &Value| -> String {
            if secret {
                "••••••".to_string()
            } else {
                toast_value(v)
            }
        };
        let name = item.map(|i| i.label.clone()).unwrap_or_else(|| key.clone());
        // 菜单项与这里**共用同一对 key** —— 同一个动作在两处叫两个名字,是这类
        // 界面最容易养出来的不一致.
        let verb = match dir {
            Direction::Undo => t(self.lang, "menu.edit.undo"),
            Direction::Redo => t(self.lang, "menu.edit.redo"),
        };
        crate::ui::arm_scroll_to_item(ctx, &key);
        notifications::show_toast(
            self,
            t_fmt(
                self.lang,
                "toast.undo_step",
                &[
                    ("verb", verb),
                    ("name", &name),
                    ("before", &display_value(&before)),
                    ("after", &display_value(&after)),
                ],
            ),
            ToastKind::Info,
        );
    }
    /// 跨 sessions 调用 `SchemaSession::poll_write_results`.
    /// auto-save 成功的反馈通过 `last_save_at` 反映到状态栏;失败(后台 panic /
    /// fs::write err / spawn WriteResult 被 drop)现在会通过 `show_toast_error`
    /// 弹一条 persistent 红色提示 — 与手动 Apply 路径行为对齐.
    pub fn poll_write_results_all_sessions(&mut self) {
        // 先收集失败信息再一次性 toast,避免在 self.sessions.iter_mut() 的活跃 borrow
        // 内调用 show_toast_error 引发 E0499 二次可变借用.
        let mut failures: Vec<String> = Vec::new();
        // 后台重试成功 = 之前那条「保存失败」的解决事件,同样要收掉红条.
        let mut recovered: Vec<String> = Vec::new();
        // 自己写盘成功 → 排队的外部改动已被覆盖,一并作废.
        let mut written: Vec<String> = Vec::new();
        let lang = self.lang;
        for (id, s) in self.sessions.iter_mut() {
            let prev_err = s.last_save_error.clone();
            match s.poll_write_results() {
                DoWriteOutcome::Failed(err) => {
                    let detail = format!("{err:#}");
                    // 自动保存会按 debounce 持续重试同一次失败:同一条错误只弹一次,
                    // 否则关闭 toast 后下一条重试立刻又弹回来(看起来关不掉).
                    if s.should_notify_save_error(&detail) {
                        failures.push(t_fmt(lang, "toast.save_failed", &[("err", &detail)]));
                    }
                }
                DoWriteOutcome::Wrote(_) => {
                    written.push(id.clone());
                    if let Some(prev) = prev_err
                        && s.last_save_error.is_none()
                    {
                        recovered.push(prev);
                    }
                }
                DoWriteOutcome::NoPath => {}
            }
        }
        for id in written {
            self.pending_external_changes.remove(&id);
        }
        // 先清旧账再报新错:反过来的话,一次轮询里同时出现"恢复"和"失败"时,
        // 清理可能把刚弹出的那条失败 toast 当成旧账收掉.
        for prev in recovered {
            notifications::clear_resolved_save_error(self, &prev);
        }
        for msg in failures {
            notifications::show_toast_error(self, msg);
        }
    }
}
