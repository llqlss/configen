use std::time::Instant;

use super::{
    AppState, ConfigApp, MTIME_EQUAL_GRACE, ReloadPolicy, SchemaSource, WRITE_IN_PROGRESS_GRACE,
    WatchTarget, WatcherEvent,
};
use crate::i18n::t_fmt;
use crate::io::read_output;

use super::notifications;

impl ConfigApp {
    /// 为一个 session 注册其 schema 文件 + output 文件的 watcher.
    /// 重复注册由 `WatcherHub::watch` 内部按 (path, target) 幂等吸收 —— 不在这里
    /// 按路径判重:同一个文件可能既是 schema 又是 output,按路径跳过会让后一个
    /// target 永远注册不上,事件被派发成错的变体.
    ///
    /// output 这一侧会**先摘掉上次装的那个**(`SchemaSession::watched_output`),
    /// 再装当前的.调用点因此不必自己判断"路径变了没有" —— 那条判断在重载时
    /// 天然失效(重载已经把新旧写成同一个值了).
    pub fn register_session_watchers(&mut self, id: &str) {
        let Some(session) = self.sessions.get(id) else {
            return;
        };
        // schema 路径:只要来自 File 源就 watch.
        if let SchemaSource::File(p) = &session.source {
            let _ = self.watcher.watch(p, WatchTarget::Schema);
        }
        // output 路径:仅当 reload_policy = OnChange 才 watch.
        let policy = session
            .schema
            .output
            .as_ref()
            .map(|o| o.reload_policy)
            .unwrap_or_default();
        let desired = matches!(policy, ReloadPolicy::OnChange)
            .then(|| session.output_path.clone())
            .flatten();
        let previous = session.watched_output.clone();

        if previous != desired {
            if let Some(old) = previous
                && !self.other_session_watches_output(id, &old)
            {
                self.watcher.unwatch(&old);
            }
            if let Some(s) = self.sessions.get_mut(id) {
                s.watched_output = desired.clone();
            }
        }
        // 注册必须**无条件**试一次:`watch()` 自身幂等,而"上次失败"只体现在
        // `registered` 缺失上.塞进 `previous != desired` 里的话,一次注册失败
        // (首次运行 output 父目录还不存在)就会被 `watched_output` 记成已完成,
        // 之后每次 activate 都短路 —— 整个进程生命周期只剩 5s 兜底.
        if let Some(new) = &desired {
            let _ = self.watcher.watch(new, WatchTarget::Output);
        }
    }

    /// 除 `id` 之外,是否还有 session 把这个 output 文件当成自己的落点.
    ///
    /// watcher 的注册表按路径记(两份配置写同一个文件是合法的),所以摘监听前
    /// 得先问一句 —— 否则一份 schema 换路径会把另一份的监听一起摘掉.
    pub(super) fn other_session_watches_output(&self, id: &str, path: &std::path::Path) -> bool {
        self.sessions.iter().any(|(other, s)| {
            other != id
                && (s.output_path.as_deref() == Some(path)
                    || s.watched_output.as_deref() == Some(path))
        })
    }

    /// 处理一个 watcher 事件.返回 true 表示事件被路由到对应 session;
    /// false 表示没有匹配的 session(此时事件被静默丢弃).
    ///
    /// - `SchemaChanged`:直接驱动一次 mtime 比对 + 后台重载,不再等 5s 节流窗口.
    ///   判重与防重都在 `spawn_pending_schema_reloads` 里(见它的文档).
    /// - `OutputChanged`:找到匹配 output_path 的 session,根据 dirty 状态
    ///   决定 reseed 还是排队到 `pending_external_changes`.
    pub fn process_watcher_event(&mut self, ev: &WatcherEvent) -> bool {
        match ev {
            WatcherEvent::SchemaChanged(_p) => {
                self.spawn_pending_schema_reloads();
                true
            }
            WatcherEvent::OutputChanged(p) => {
                // `watch()` 注册时已 canonicalize 并存进 `watcher.watched`,
                // 这里同样先 canonicalize 一次;不再做 `op == &canonical || op == p` 的双向探测
                // (测试已验证 `notify` 在 macOS 给的路径就是注册时的 canonical 形式).
                let canonical = p.canonicalize().unwrap_or_else(|_| p.clone());
                // **所有**指向这个文件的 session 都要处理,不止第一个.
                //
                // 两份 schema 写同一个配置文件是合法的(见
                // `other_session_watches_output`),而这里原先 `find_map` 只挑一个 ——
                // 挑中哪个取决于 HashMap 的迭代顺序,于是另一个 session 的界面上的值
                // 永远是旧的:外部改了文件,那个开着的 tab 毫无反应,下一次在它里面
                // 保存就把外部改动盖回去.
                let target_ids: Vec<String> = self
                    .sessions
                    .iter()
                    .filter(|(_, s)| s.output_path.as_deref() == Some(canonical.as_path()))
                    .map(|(id, _)| id.clone())
                    .collect();
                if target_ids.is_empty() {
                    crate::info!(
                        "watcher: 收到 output 事件,但没有任何 session 注册 {} (canonical={})",
                        p.display(),
                        canonical.display(),
                    );
                    return false;
                }
                let mut handled = false;
                for id in target_ids {
                    handled |= self.apply_output_changed(&id, &canonical);
                }
                handled
            }
        }
    }

    /// 把一个 output 文件变更应用到单个 session:自写识别 → 读盘 → reseed 或排队.
    /// 返回是否算处理过(自写的跳过也算 —— 事件确实属于我们).
    fn apply_output_changed(&mut self, id: &str, canonical: &std::path::Path) -> bool {
        let Some(schema_ref) = self.sessions.get(id).map(|s| s.schema.clone()) else {
            return false;
        };
        // ---- BUG1 修复:自我写盘识别 ----
        // 我们自己写盘后会立刻触发 notify,这个事件不能当作"外部修改"处理.
        // 否则:用户拖动 DragValue → state.dirty=true(在 mark_dirty 清 dirty 之前
        // 帧处理 watcher 事件)→ has_unsaved_changes() 返回 true → 误报 toast.
        // 解决:do_write 成功后会把 session.output_mtime 更新为新 mtime;
        // watcher 事件到达时如果磁盘 mtime 与 session.output_mtime 一致,说明是
        // 自己刚写盘触发的,直接跳过 apply_external_overrides 即可.
        //
        // ---- BUG2 修复:write_in_progress 检查 ----
        // x86 Mac 上 FSEvents 推送 DataWrite 事件经常比 mpsc(后台写盘结果)更早
        // 到达 UI 线程. 此时 session.output_mtime 还是 spawn 前的旧值,cur_mtime
        // 是磁盘新值, mtime 一致判断失败 → 进入 dirty 分支 → 错误弹出
        // 「从磁盘重载」按钮. 解决:在 spawn_write_job() 设置
        // write_in_progress=true 后,任何 OutputChanged 事件都视为自写,
        // 等 poll_write_results 回来再统一更新 output_mtime. 这个窗口覆盖
        // fs::write 中、 fs::write 完成但 read_mtime 未到、 mpsc 未到达 UI
        // 三个阶段, 比 mtime 一致判断更早且更可靠.
        //
        // 两阶段自写识别都是 immutable borrow, 后续 mut borrow(apply /
        // reseed)才能编译过.
        let (cur_mtime, prev_mtime, write_in_progress, write_elapsed, last_write_elapsed) = {
            let s = self
                .sessions
                .get(id)
                .expect("调用方已确认 session 存在, 它不应在处理途中消失");
            (
                crate::io::read_mtime(canonical),
                s.output_mtime,
                s.write_in_progress,
                s.write_started_at.elapsed(),
                s.last_write.elapsed(),
            )
        };
        // ---- H-W-9 修复:`write_in_progress` 与 mtime 相等 都加最近写盘时长保护 ----
        //
        // 旧的"自写识别 1"(mtime 相等)与"自写识别 2"(`write_in_progress=true`)
        // 都没有时间窗,导致两类静默丢外部修改:
        // 1. 慢 spawn_write 期间(> 30s)的外部修改 — `write_in_progress` 一律吞掉.
        // 2. 写盘刚完成不久,外部在同一秒内再次写盘(APFS / FAT32 mtime 精度退化,
        //    或 macOS 上两次写盘巧合在同一秒),mtime 相等把外部也吞掉.
        //
        // 修复:`WRITE_IN_PROGRESS_GRACE` / `MTIME_EQUAL_GRACE` 两个常量卡死
        // 自写识别的有效期,超过时间窗的事件不再被默认跳过,而是走正常
        // `apply_external_overrides` 路径 — 可能 roundtrip 一次用户编辑.
        //
        // 量的是**这次写盘**多久了(`write_started_at`),不是距上次写盘多久:
        // 用户停手一分钟后敲第一个字,`last_write.elapsed()` 已经超过任何合理
        // 窗口,于是自己刚写的文件会被当成外部修改,弹一条假冲突并挂起本地编辑.
        let mtime_match_recent = cur_mtime.is_some()
            && prev_mtime == cur_mtime
            && last_write_elapsed < MTIME_EQUAL_GRACE;
        let write_in_progress_recent = write_in_progress && write_elapsed < WRITE_IN_PROGRESS_GRACE;
        if mtime_match_recent {
            // 自写识别 1(mtime 相等 + 最近写盘):do_write 已成功 + output_mtime
            // 已被 poll 更新 + 与磁盘 mtime 匹配 + 在最近写盘窗口内.把 mtime 同步
            // 到 cur_mtime 防止兜底轮询重复处理.
            if let Some(s) = self.sessions.get_mut(id) {
                s.note_output_on_disk(canonical);
            }
            return true;
        }
        if write_in_progress_recent {
            // 自写识别 2(write_in_progress + 在最近写盘窗口):Configen 自己刚启动
            // 的写盘. 不需要现在更新 cur_mtime, 因为兜底轮询比较的是 session.output_mtime
            crate::info!(
                "watcher: 跳过 write_in_progress 中的 output 事件 \
                 (id={}, path={}, 本次写盘已持续={:?}, 距上次写盘={:?})",
                id,
                canonical.display(),
                write_elapsed,
                last_write_elapsed
            );
            return true;
        }
        // H-W-9 兜底保护 — 异常超长 write_in_progress:
        //   write_in_progress=true 但 elapsed 已超 GRACE,几乎肯定是被卡了
        //   (panic / 资源耗尽 / 极端磁盘慢). 记 warning 并把事件当外部处理:
        //   让用户继续编辑 output 文件时,UI 端能看到 dirty toast 与 reload 选项,
        //   而不是无限期静默.
        if write_in_progress {
            crate::info!(
                "watcher: write_in_progress=true 已持续 {:?}(超 GRACE),\
                 本事件按外部修改处理 (id={}, path={}). \
                 后台写盘可能已被阻塞.",
                write_elapsed,
                id,
                canonical.display(),
            );
        }
        // 读磁盘失败:之前静默返回 false,改为至少留一行诊断,
        // 便于上线后排查 atomic save 风暴 / 权限问题.
        // ROUND-3a BUG-1:`OutputFormat::default()` 会让 TOML output schema
        //   的外部 reload 永远走 JSON 解析 → 失败 → 静默丢弃,用户看到的
        //   「从磁盘重载」功能对 TOML 文件永远失效.改成读取 schema 自己的
        //   `output.format`,与兄弟函数 `accept_external_output_for` 行为一致.
        let output_format = schema_ref.output_format();
        let overrides = match read_output(canonical, &schema_ref, output_format) {
            Ok(v) => v,
            Err(e) => {
                crate::info!(
                    "watcher: 读 output {} 失败:{e}(已丢弃本次外部变更事件)",
                    canonical.display()
                );
                return false;
            }
        };
        // dirty guard:让 schema-session 决定能否 reseed
        let Some(session) = self.sessions.get_mut(id) else {
            return false;
        };
        if session.apply_external_overrides(&overrides) {
            // reseed 成功 → 把 mtime + len 同步更新到当前值,避免下次 notify 重复触发.
            session.note_output_on_disk(canonical);
            self.pending_action_confirms.retain(|p| p.session_id != id);
            true
        } else {
            self.pending_external_changes
                .insert(id.to_string(), canonical.to_path_buf());
            // 直接覆盖而非 show_toast():output 变更通知需要抢在 persistent 错误 toast 之上展示,
            // 避免用户漏掉 schema 反向 reload.
            self.toast = Some(crate::app::Toast {
                text: crate::i18n::t(self.lang, "toast.output_changed").into(),
                kind: crate::app::ToastKind::Info,
                persistent: false,
                background: None,
                shown_at: Instant::now(),
            });
            true
        }
    }

    /// 用户在状态栏点「保留我的修改」时调用.
    ///
    /// 不把本地值写盘:只清掉这条未决外部改动,并把 session 已见 mtime 推进到
    /// 磁盘当前值,避免 5s 兜底立刻把同一次外部改动重新排队.`dirty` 保持 true
    /// (未保存标记与关窗保护不能丢),`auto_save_paused` 让自动保存停到下一次编辑.
    /// 手动保存不受影响;显式 Apply / ⌘S 走 `do_write`,成功后清脏并恢复暂停.
    pub fn keep_local_edits_for(&mut self, id: &str) -> bool {
        let Some(path) = self.pending_external_changes.get(id).cloned() else {
            return false;
        };
        let Some(session) = self.sessions.get_mut(id) else {
            return false;
        };
        self.pending_external_changes.remove(id);
        session.note_output_on_disk(&path);
        session.auto_save_paused = true;
        // 磁盘上的文件此刻已经能成功读取(watcher 刚读通过),旧启动错误
        // 不再成立;否则用户后续编辑永远被 `flush_if_dirty` 挡住.
        session.startup_read_error = None;
        self.toast = Some(crate::app::Toast {
            text: crate::i18n::t(self.lang, "toast.conflict_kept_mine").into(),
            kind: crate::app::ToastKind::Info,
            persistent: false,
            background: None,
            shown_at: Instant::now(),
        });
        true
    }

    /// 用户在状态栏点「从磁盘重载」时调用.把 `id` 对应的 pending change
    /// 强制应用到 state.无 pending 时返回 false.
    ///
    /// 排队项**读成功之后**才摘:编辑器可能正写到一半、权限也可能瞬时不可用,
    /// 先摘再读的话,一次读失败就把这条外部改动和状态栏那个按钮一起悄悄丢掉,
    /// 用户点了一下什么也没发生,之后也再没有入口去取它.
    pub fn accept_external_output_for(&mut self, id: &str) -> bool {
        let Some(path) = self.pending_external_changes.get(id).cloned() else {
            return false;
        };
        let Some(session) = self.sessions.get(id) else {
            return false;
        };
        let overrides = match read_output(&path, &session.schema, session.schema.output_format()) {
            Ok(m) => m,
            Err(e) => {
                // 排队项保留,按钮继续在,用户稍后可以再点一次.
                let msg = t_fmt(self.lang, "toast.reload_failed", &[("err", &e.to_string())]);
                notifications::show_toast_error(self, msg);
                return false;
            }
        };
        self.pending_external_changes.remove(id);
        let Some(session) = self.sessions.get_mut(id) else {
            return false;
        };
        // 强制 reseed(忽略 dirty).统一清三态,避免下一次外部变更误判 dirty.
        session.state = AppState::from_schema_with_overrides(&session.schema, &overrides);
        // 旧 undo 条目指向 reseed 前的值;留着的话 Cmd+Z 会把旧值写回磁盘,
        // 静默覆盖刚刚接受的外部修改.
        session.undo_stack = crate::state::UndoStack::new();
        session.clear_all_dirty();
        // 与 `do_write` / `apply_output_changed` / `sync_output_path_from_schema` 同一个
        // 理由:接受之后这份磁盘内容就是"已同步"的.不记 mtime 的话,5s 兜底会把同一次
        // 外部修改当新变更再处理一遍 —— 用户此时若已开始编辑,就会收到一条假冲突提示.
        session.note_output_on_disk(&path);
        // 用户主动接受这份磁盘内容,且它已经解析成功:解除启动读失败留下的暂停标记.
        session.startup_read_error = None;
        // 与 `apply_external_overrides` 同款:旧保存错误 / 无 output 标记属于 reseed 前的状态.
        session.last_save_error = None;
        session.write_dropped_no_output = false;
        // 待确认 action 的参数来自替换前的 state,不能跨这次 reseed 继续用.
        self.pending_action_confirms.retain(|p| p.session_id != id);
        // 顺手修复:重算 dark_theme + 让 ui() 下帧重 apply.
        if self.active.as_deref() == Some(id) {
            self.dark_theme =
                crate::schema::theme_is_dark_with_manifest(Some(&self.manifest), &session.schema);
            self.theme_applied = false;
        }
        true
    }

    /// 每帧把 WatcherHub 累计的事件取出,按 type 分发到对应 session.
    /// - `OutputChanged`:经 [`Self::process_watcher_event`] 走 dirty 守护 / reseed.
    /// - `SchemaChanged`:直接驱动后台重载(毫秒级),不必等 5s mtime 兜底那一觉.
    ///   兜底轮询仍然保留 —— notify 在 sandbox / 网络 FS 下会漏事件.
    pub(super) fn drain_and_process_watcher_events(&mut self) {
        let events = self.watcher.drain();
        if events.is_empty() {
            return;
        }
        for ev in events {
            self.process_watcher_event(&ev);
        }
    }
}
