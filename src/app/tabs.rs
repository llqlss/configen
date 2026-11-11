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
        let (mut session, warn) = SchemaSession::from_manifest_entry_with_policy(
            &entry,
            self.manifest_loaded_path
                .as_deref()
                .and_then(|p| p.parent()),
            self.lang,
            self.actions_trusted,
            self.actions_disabled,
        );
        session.manifest_title = self.manifest.title.clone();
        // 必须在把 pending_toast 搬到顶层之前跑:守卫的提示要靠它送出去.
        session.reject_protected_output(self.manifest_loaded_path.as_deref(), self.lang);
        // 懒创建同样要保留加载告警(不然后开的 tab 永远看不到),并把启动期
        // 产生的 toast(如 output 解析失败)搬到顶层.
        session.schema_load_warning = warn;
        if let Some(t) = session.pending_toast.take() {
            self.toast = Some(t);
        }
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
        // "最常用的 tab 最快"相反.重复调用由 `register_session_watchers` 内部的
        // `is_watching` 守卫吸收.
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

    /// `Cmd/Ctrl+1..9`:切到第 `number` 个 tab(1 起);9 恒为最后一个(浏览器惯例).
    ///
    /// 越界什么都不做 —— 切换 tab 是"顺手"的动作,按错了不该有副作用:不弹 toast,
    /// 也不把超出的数字当成最后一个(只有 9 这个数字有"最后一个"的约定).
    pub fn activate_tab_number(&mut self, number: usize) {
        if self.legacy_mode {
            return;
        }
        let index = if number == 9 {
            match self.open_tabs.len().checked_sub(1) {
                Some(last) => last,
                None => return,
            }
        } else {
            match number.checked_sub(1) {
                Some(n) => n,
                None => return,
            }
        };
        let Some(id) = self.open_tabs.get_index(index).cloned() else {
            return;
        };
        // 已经是这个 tab 就别再跑一遍 `activate`:它会重发窗口配置、重建 watcher,
        // 而用户只是按了一个已经在的 tab 的数字.
        if self.active.as_deref() == Some(id.as_str()) {
            return;
        }
        self.activate(&id);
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
        // 与 `handle_close_request` 同款:`state.dirty` 可能还没转移到 `session.dirty`
        // (路径选择在渲染之后写 state),只看后者会漏写并弹一个多余的确认框.
        if let Some(s) = self.sessions.get_mut(id)
            && s.has_unsaved_changes()
            && !s.is_manual_mode()
            && s.output_path.is_some()
        {
            s.force_flush_now_for_close(self.lang);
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
        self.forget_session(id);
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

    /// 让一个 session 彻底消失:tab / session 本体 / watcher 注册 / 排队的外部修改 /
    /// 在飞的 schema 重载 / 属于它的预览缓存与提示 toast.
    ///
    /// 关 tab 与移除 schema 都走这里.少摘一样都会留下能反咬的状态 —— 尤其是
    /// `schema_reload_rxs`:后台重载回来时 session 已经没了,结果要么落到重新打开的
    /// 同 id 新 session 上,要么被当成"已重载"弹一条假成功.而留着 watcher 注册会让
    /// 进程生命周期内注册表只增不减,事件到了却没有 session 认领.
    fn forget_session(&mut self, id: &str) {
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
        // 排队项描述的是"这个 session 的 output 在磁盘上被外部改了".session 都没了,
        // 它就不再指向任何东西;留着的话,重新打开同一个 id 时 `ensure_session` 会
        // 懒创建一个全新 session,而状态栏会凭这条残留画出「从磁盘重载」按钮 ——
        // 点下去读到的是关 tab 之前那份旧文件,还会顺手清掉新 session 的 dirty.
        let had_pending = self.pending_external_changes.remove(id).is_some();
        // 在飞的重载结果回来时已经没有归属,留着只会在重新打开时落到新 session 上.
        self.schema_reload_rxs.remove(id);
        // 已挂起的重载审查/action 确认/移除确认都绑定这个 session;不摘的话,
        // 弹窗会在关 tab 后继续出现,甚至对重新打开的同 id 新 session 执行旧决策.
        self.pending_schema_reload.retain(|p| p.id != id);
        self.pending_action_confirms.retain(|p| p.session_id != id);
        self.pending_schema_removals.retain(|p| p != id);
        // 预览缓存按 (session_id, schema_epoch) 记键,而新建 session 的 epoch 又从 0
        // 开始 —— 不清的话重新打开同一个 tab 可能命中关闭前那份渲染结果(例如 schema
        // 已把 output 格式从 json 改成 toml,预览里却还是旧格式的正文).
        if self
            .preview_cache
            .as_ref()
            .is_some_and(|c| c.belongs_to(id))
        {
            self.preview_cache = None;
        }
        // 和排队项一起生成的那条「output 被外部修改」提示,这时也已经没有可操作的对象.
        // 但 toast 槽是全局的、文案里没有 session id —— 按文案匹配就清会误伤:关掉一个
        // 无关 tab 时,另一个 tab 还没看完的警告会被一起吞掉(排队项却还在,而状态栏
        // 按钮只对激活 session 显示).只有"删的确实是本 session 的排队项、且删完再没有
        // 任何 session 排队"时才清.
        if had_pending
            && self.pending_external_changes.is_empty()
            && self.toast.as_ref().is_some_and(|t| {
                !t.persistent && t.text == crate::i18n::t(self.lang, "toast.output_changed")
            })
        {
            self.toast = None;
        }
    }

    /// 完全关闭一个 session.与 [`Self::close_tab`] 现在做同一件事 —— 区别只在
    /// 关闭后不为新激活的 tab 重排窗口尺寸.保留这个名字是因为 lifecycle / 测试
    /// 用它表达"彻底清理"的意图.
    pub fn close_session(&mut self, id: &str) {
        self.forget_session(id);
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
