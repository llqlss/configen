use super::ConfigApp;
use super::{LEGACY_SCHEMA_ID, SchemaSession, SchemaSource, notifications};

impl ConfigApp {
    /// 当前激活的 session 的可变引用.
    pub fn active_session_mut(&mut self) -> Option<&mut SchemaSession> {
        let id = self.active.as_ref()?;
        self.sessions.get_mut(id)
    }
    pub fn active_session(&self) -> Option<&SchemaSession> {
        let id = self.active.as_ref()?;
        self.sessions.get(id)
    }
    /// legacy 模式同样命中.多 session 模式下与 active_session_mut 一致.
    pub fn active_or_legacy_session_mut(&mut self) -> Option<&mut SchemaSession> {
        if self.legacy_mode {
            return self.sessions.get_mut(LEGACY_SCHEMA_ID);
        }
        self.active_session_mut()
    }

    /// 上面两个访问器命中的 session **id**(legacy 模式是 [`LEGACY_SCHEMA_ID`]).
    ///
    /// 给"出队时才需要找回是哪个 session"的场景用:ui 层的队列(`PATH_PICK_KEY` 等)
    /// 只能带 item key —— 渲染函数拿不到 app.只有激活的 session 会被渲染,所以出队时
    /// 的 active 就是用户按键 / 点击那一刻那个 tab.
    pub fn active_or_legacy_id(&self) -> Option<String> {
        if self.legacy_mode {
            return Some(LEGACY_SCHEMA_ID.to_string());
        }
        self.active.clone()
    }

    /// 懒创建 session.
    pub fn ensure_session(&mut self, id: &str) -> Result<(), String> {
        if self.sessions.contains_key(id) {
            return Ok(());
        }
        let entry = self
            .manifest
            .schemas
            .iter()
            .find(|e| e.id == id)
            .cloned()
            .ok_or_else(|| format!("manifest 不存在 entry: {id}"))?;
        let (session, _warn) = SchemaSession::from_manifest_entry(
            &entry,
            self.manifest_loaded_path
                .as_deref()
                .and_then(|p| p.parent()),
            self.lang,
        );
        self.sessions.insert(id.to_string(), session);
        self.register_session_watchers(id);
        Ok(())
    }

    /// 激活 session.
    pub fn activate(&mut self, id: &str) {
        if !self.legacy_mode
            && let Err(e) = self.ensure_session(id)
        {
            let msg = crate::i18n::t_fmt(self.lang, "toast.open_tab_failed", &[("err", &e)]);
            notifications::show_toast_error(self, msg);
            return;
        }
        // 无条件注册(在 `ensure_session` 的懒创建分支**之外**):启动时就已经 insert
        // 好的那条 session 走不到懒创建分支,漏了它就只剩 5s mtime 兜底 —— 恰好和
        // "最常用的 tab 最快"相反。重复调用由 `register_session_watchers` 内部的
        // `is_watching` 守卫吸收。
        self.register_session_watchers(id);
        if self.legacy_mode {
            return;
        }
        self.open_tabs.insert(id.to_string());
        self.active = Some(id.to_string());
        let target_window = self
            .sessions
            .get(id)
            .and_then(|s| s.schema.window.as_ref())
            .cloned();
        self.dark_theme = self
            .sessions
            .get(id)
            .map(|s| crate::schema::theme_is_dark_with_manifest(Some(&self.manifest), &s.schema))
            .unwrap_or(false);
        self.theme_applied = false;
        self.queue_window_config_change(&target_window);
        self.queue_window_title_change(&self.current_window_title());
    }

    /// 用户可见的关 tab 入口(tab 上的 ×、侧边栏右键、`Cmd/Ctrl+W`).
    ///
    /// 与 [`Self::close_tab`] 分开:那条是"把 session 从内存里摘掉",manifest 移除
    /// schema 时也要用它 —— 那条路自己有二次确认,不能在这里再插一道.对用户可见的
    /// 入口一律走这一条.
    ///
    /// 两件事:
    /// 1. auto 模式先补上 debounce 还没到的那点尾巴(与 `handle_close_request` 同款);
    /// 2. 还有没落盘的改动就问一句 —— 状态栏写着"未保存",却在关掉时一声不吭,
    ///    那是最难查的那种丢数据.
    pub fn request_close_tab(&mut self, id: &str) {
        if let Some(s) = self.sessions.get_mut(id)
            && s.dirty
            && !s.is_manual_mode()
            && s.output_path.is_some()
        {
            s.force_flush_now(self.lang);
        }
        let unsaved = self
            .sessions
            .get(id)
            .is_some_and(|s| s.has_unsaved_changes() || s.last_save_error.is_some());
        if unsaved {
            self.pending_close_tab_confirm = Some(id.to_string());
        } else {
            self.close_tab(id);
        }
    }

    pub fn close_tab(&mut self, id: &str) {
        if self.legacy_mode {
            return;
        }
        self.open_tabs.shift_remove(id);
        self.sessions.shift_remove(id);
        // 排队项描述的是"这个 session 的 output 在磁盘上被外部改了".session 都没了,
        // 它就不再指向任何东西;留着的话,重新打开同一个 id 时 `ensure_session` 会
        // 懒创建一个全新 session,而状态栏会凭这条残留画出「从磁盘重载」按钮 ——
        // 点下去读到的是关 tab 之前那份旧文件,还会顺手清掉新 session 的 dirty.
        self.pending_external_changes.remove(id);
        if self.active.as_deref() == Some(id) {
            self.active = self.open_tabs.iter().next().cloned();
            if let Some(ref new_id) = self.active {
                let target_window = self
                    .sessions
                    .get(new_id)
                    .and_then(|s| s.schema.window.as_ref())
                    .cloned();
                self.dark_theme = self
                    .sessions
                    .get(new_id)
                    .map(|s| {
                        crate::schema::theme_is_dark_with_manifest(Some(&self.manifest), &s.schema)
                    })
                    .unwrap_or(false);
                self.theme_applied = false;
                self.queue_window_config_change(&target_window);
                self.queue_window_title_change(&self.current_window_title());
            }
        }
    }

    /// 完全关闭一个 session:同时移除 tab / sessions / 注册的 watcher / 待处理 pending.
    ///
    /// 与 [`Self::close_tab`] 的区别是**也摘掉 watcher 与 pending**(那条只摘前两者);
    /// 两者都是"session 从此消失",保留内存数据的是另一条路 —— 想留住用户输入就别调
    /// 这里的任何一个,`activate` 只会懒创建一个从文件重新读的空 session.
    /// 测试与 lifecycle 用这一条做彻底清理.
    pub fn close_session(&mut self, id: &str) {
        self.open_tabs.shift_remove(id);
        if let Some(s) = self.sessions.shift_remove(id) {
            // unwatch 注册过的路径,避免后台线程持续往已死 session 发事件.
            //
            // 摘之前先问一句:两份 schema 写同一个 output 是合法的(那是它们各自的
            // 配置文件),而 watcher 注册表按路径记 —— 不看别人就会把另一份 session
            // 的监听一起摘掉,它从此只剩 5s 兜底轮询.
            if let SchemaSource::File(p) = &s.source
                && !self
                    .sessions
                    .values()
                    .any(|o| matches!(&o.source, SchemaSource::File(q) if q == p))
            {
                self.watcher.unwatch(p);
            }
            if let Some(p) = &s.output_path
                && !self.other_session_watches_output(id, p)
            {
                self.watcher.unwatch(p);
            }
        }
        if self.active.as_deref() == Some(id) {
            self.active = self.open_tabs.iter().next().cloned();
            if let Some(new_id) = self.active.clone()
                && let Some(s) = self.sessions.get(&new_id)
            {
                self.dark_theme =
                    crate::schema::theme_is_dark_with_manifest(Some(&self.manifest), &s.schema);
                self.theme_applied = false;
            }
        }
        self.pending_external_changes.remove(id);
    }
    /// 内部 helper:只读访问当前激活 session.legacy 模式命中.
    pub fn active_or_legacy_session(&self) -> Option<&SchemaSession> {
        if self.legacy_mode {
            return self.sessions.get(LEGACY_SCHEMA_ID);
        }
        let id = self.active.as_ref()?;
        self.sessions.get(id)
    }
}
