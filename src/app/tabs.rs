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
            notifications::show_toast_error(self, e);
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

    pub fn close_tab(&mut self, id: &str) {
        if self.legacy_mode {
            return;
        }
        self.open_tabs.shift_remove(id);
        self.sessions.shift_remove(id);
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
    /// 与 [`Self::close_tab`] 的 UI 语义不同 — 后者只是隐藏 tab,保留 session 数据.
    /// 测试与 lifecycle 用前者.
    pub fn close_session(&mut self, id: &str) {
        self.open_tabs.shift_remove(id);
        if let Some(s) = self.sessions.shift_remove(id) {
            // unwatch 注册过的路径,避免后台线程持续往已死 session 发事件.
            if let SchemaSource::File(p) = &s.source {
                self.watcher.unwatch(p);
            }
            if let Some(p) = &s.output_path {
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
