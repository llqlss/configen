use std::path::PathBuf;
use std::time::Instant;

use super::notifications;
use super::repaint;
use super::{ConfigApp, ReloadPolicy, SchemaReloadResult, SchemaSource, ToastKind, WatcherEvent};
use crate::i18n::{t, t_fmt};

impl ConfigApp {
    /// schema 重载后,由 caller 主动通知 app 重新评估窗口尺寸 / 主题 / output watcher.
    pub fn handle_schema_reload(&mut self, id: &str) {
        // 1. window size —— 只对激活 session 生效:后台 schema 的 `window` 字段不该动
        //    前台窗口(否则外部改一下后台那份 schema,当前窗口就按它弹一下).
        //    切回该 tab 时 `activate` 会自己按新 schema 重排队.
        if self.active.as_deref() == Some(id) {
            let target_window = self
                .sessions
                .get(id)
                .and_then(|s| s.schema.window.as_ref())
                .cloned();
            self.queue_window_config_change(&target_window);
        }
        // 2. output 监听一律交给 `register_session_watchers`.
        //
        // 它比的是"上次实际装的那个路径"与"现在该装的",而不是"重载前 / 重载后" ——
        // 后者在重载里已经写成同一个值了,那样比只会永远相等(见
        // `SchemaSession::watched_output` 的文档).
        self.register_session_watchers(id);
        // 2b. 挂起的「外部改了 output」排队项,如果记的是**旧**路径就作废.
        //
        // 重载把 output 指到别处之后,那个路径已经不是本 session 的落点了:留着它,
        // 用户在状态栏点「从磁盘重载」会读到旧文件的值,还顺手清掉 dirty ——
        // 本地编辑就这么没了,而它连正确的目标文件都不是.
        if let Some(s) = self.sessions.get(id)
            && let Some(pending) = self.pending_external_changes.get(id)
            && Some(pending.as_path()) != s.output_path.as_deref()
        {
            self.pending_external_changes.remove(id);
        }
        // 3. 顺手修复:schema 自动 reload 后重算 dark_theme(老主题标记不再生效).
        if self.active.as_deref() == Some(id)
            && let Some(s) = self.sessions.get(id)
        {
            self.dark_theme =
                crate::schema::theme_is_dark_with_manifest(Some(&self.manifest), &s.schema);
            self.theme_applied = false;
            // 4. 标题也归 schema 管.此前只有 activate / close_tab 会比对下发,
            //    重载路径漏了 —— 改了 schema.title 后标题栏一直是旧的,直到切一次 tab.
            let title =
                crate::schema::effective_title_with_manifest(Some(&self.manifest), &s.schema);
            self.queue_window_title_change(&title);
        }
    }

    /// 把累积的 viewport 命令一次性推给 eframe.
    /// 在 `ui()` 入口被调用,因为发命令需要 `egui::Context`.
    pub fn apply_pending_viewport_commands(&mut self, ctx: &egui::Context) {
        let cmds = std::mem::take(&mut self.pending_viewport_cmds);
        for cmd in cmds {
            ctx.send_viewport_cmd(cmd);
        }
    }
    /// 跨 sessions 检查所有已 open session 的 schema mtime.
    /// 节流周期由 `last_global_schema_check` 控制(顶层共享),
    /// 避免 N session 同时 fs::metadata.
    ///
    /// 读盘 + `parse_schema` 已挪到 [`Self::poll_schema_reload_results`] 的后台线程:
    /// mtime 变化时这里只 spawn 一路重载任务,UI 帧不被 `fs::read_to_string` /
    /// 几 MB 的 JSON/TOML parse 阻塞.恶意/超大 schema 不会再让 UI 卡死数秒.
    #[doc(hidden)]
    pub fn check_schema_reload_all_sessions(&mut self) {
        if self.last_global_schema_check.elapsed() < repaint::SCHEMA_CHECK_INTERVAL {
            return;
        }
        self.last_global_schema_check = Instant::now();
        self.spawn_pending_schema_reloads();
    }

    /// 对每个 mtime 与记录不符的 session spawn 一路后台重载.没有就走开.
    ///
    /// 两条路径共用:5s 兜底轮询([`Self::check_schema_reload_all_sessions`])与
    /// watcher 的 `SchemaChanged` 事件.事件路径**不需要**再等 5s 节流窗口 ——
    /// 报告过的顾虑("事件先 reload、兜底又 reload 一次")早已被下面两道守卫解决:
    /// mtime 比对挡住"没变也 reload",`schema_reload_in_progress` 挡住同一个变化点
    /// 被 spawn 两路.
    pub(super) fn spawn_pending_schema_reloads(&mut self) {
        // Phase 1+2:收集 (id, path) 对 + 同步 mtime 比对.纯 fs::metadata,极快.
        // 已有 in-flight reload 的 session 跳过,避免同一个 mtime 变化点 spawn 多路.
        let mut to_spawn: Vec<(String, std::path::PathBuf, std::time::SystemTime)> =
            Vec::with_capacity(self.sessions.len());
        for (id, s) in self.sessions.iter() {
            if s.schema_reload_in_progress {
                continue;
            }
            let SchemaSource::File(p) = &s.source else {
                continue;
            };
            let cur = match crate::io::read_mtime(p) {
                Some(t) => t,
                None => continue,
            };
            if Some(cur) != s.schema_mtime {
                to_spawn.push((id.clone(), p.clone(), cur));
            }
        }
        if to_spawn.is_empty() {
            return;
        }
        // Phase 3:每条 spawn 一路后台读盘 + parse,结果通过 mpsc 发回.
        // 语言在 spawn 时**快照**进线程:lint 报告是渲染用的字符串,而线程跑完之前
        // 用户可能已经切了语言 —— 那一份就按切之前的那次算,下次重载自然跟上.
        let lang = self.lang;
        for (id, path, parsed_mtime) in to_spawn {
            let (tx, rx) = std::sync::mpsc::channel();
            self.schema_reload_rxs.insert(id.clone(), rx);
            if let Some(s) = self.sessions.get_mut(&id) {
                s.schema_reload_in_progress = true;
            }
            let id_for_thread = id.clone();
            // 名字进日志行的方括号 —— 这条线程跑 schema 解析,而解析告警正是
            // 日志里最大的一类,交错时必须能认出它们来自重载而不是启动.
            let _ = std::thread::Builder::new()
                .name("configen-reload".to_string())
                .spawn(move || {
                    // 必须传 path: parse_schema_with_warnings 仅在 .toml 扩展名时走 TOML
                    // 分派.否则 TOML schema 会被当 JSON 解析失败,后台线程静默返回
                    // default_schema(),UI 线程把它当成 "重载成功但内容是 default",用户
                    // 完全感知不到,只会看到 UI 不更新.
                    //
                    // lint 与 parse 吃**同一份 raw**:`lint_file` 是纯函数(只用 path 判格式),
                    // 结论与 `configen validate` 逐字相同.它搭这趟车而不是另起一趟 ——
                    // 这条线程本来就存在,而 lint 会 stat 文件系统(查 `font.path` 指不指得到
                    // 文件),放 UI 帧上在网络盘 / 慢盘会卡帧.
                    let (outcome, lint) = match std::fs::read_to_string(&path) {
                        Ok(raw) => (
                            // 与手动重载同一个门禁:解析失败不能把内置示例 schema
                            // 当成"重载成功"交出去,否则用户字段与 output 路径一起被换掉.
                            crate::schema::parse_schema_for_reload(&raw, &path, lang),
                            Some(crate::cli::lint_file(&raw, &path, lang)),
                        ),
                        // 读不到 / 解析不了:raw 不在手里,lint 说不出比这更多的东西.
                        Err(e) => (Err(format!("{e}")), None),
                    };
                    let _ = tx.send(SchemaReloadResult {
                        id: id_for_thread,
                        path,
                        parsed_mtime: Some(parsed_mtime),
                        outcome,
                        lint,
                    });
                });
        }
    }

    /// 取消某个 session 在飞的后台重载.
    ///
    /// 手动重载("File → 重载 schema" / 侧栏右键)是同步读盘的,它落地之后,更早
    /// spawn 的那份后台结果就成了陈旧数据:若让它回来覆盖,`retain_for_schema` 会把
    /// 新 schema 独有的字段丢掉,紧接着的 `mark_dirty` 还可能把这份旧状态写进 output.
    /// 丢 receiver 即可 —— 后台线程 send 失败后自然结束.
    pub fn cancel_schema_reload(&mut self, id: &str) {
        if self.schema_reload_rxs.remove(id).is_some()
            && let Some(s) = self.sessions.get_mut(id)
        {
            s.schema_reload_in_progress = false;
        }
    }

    /// 消化 [`Self::check_schema_reload_all_sessions`] spawn 的后台 reload 任务.
    /// 成功路径写回 `session.schema` / `state` / `schema_mtime` 并弹 "schema 已重新加载" toast;
    /// 失败路径弹错误 toast.与原同步实现行为完全一致,只是不再阻塞 UI 帧.
    pub fn poll_schema_reload_results(&mut self) {
        let mut completed: Vec<SchemaReloadResult> = Vec::new();
        let mut disconnected: Vec<String> = Vec::new();
        self.schema_reload_rxs.retain(|id, rx| match rx.try_recv() {
            Ok(result) => {
                completed.push(result);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                disconnected.push(id.clone());
                false
            }
        });
        for id in disconnected {
            if let Some(s) = self.sessions.get_mut(&id) {
                s.schema_reload_in_progress = false;
            }
        }
        if completed.is_empty() {
            return;
        }
        let mut reloaded: Vec<String> = Vec::with_capacity(completed.len());
        let mut deferred: Vec<super::PendingSchemaReload> = Vec::new();
        for result in completed {
            // session 在后台 reload 飞行期间被关掉了(`close_tab` 会同时摘 session 与
            // 在飞的重载).此时下面拿不到 session,若仍然把这个 id 推进 `reloaded`,
            // 用户会看到一句"schema 已重新加载",而界面上一个字段都没变 ——
            // 成功提示必须对应真的发生了的事.
            let Some(s) = self.sessions.get_mut(&result.id) else {
                continue;
            };
            s.schema_reload_in_progress = false;
            match result.outcome {
                Ok(new_schema) => {
                    let diff = diff_schemas(&s.schema, &new_schema);
                    let had_unsaved_edits = s.has_unsaved_changes();
                    // 结构变化会删值/重置类型时不直接应用:先让用户看 diff 再决定.
                    // 纯新增/默认值变化不影响已有值,仍走原来的直接应用路径.
                    if had_unsaved_edits && diff.drops_values() {
                        s.schema_reload_in_progress = false;
                        // 记下已看到的版本,避免弹窗期间 5s 轮询反复解析、反复覆盖
                        // 同一份 pending(用户正在读 diff,行号/计数却每 5s 变一次).
                        s.schema_mtime = result.parsed_mtime;
                        deferred.push(super::PendingSchemaReload {
                            id: result.id.clone(),
                            schema: new_schema,
                            lint: result.lint,
                            parsed_mtime: result.parsed_mtime,
                            diff,
                        });
                        continue;
                    }
                    // 修复 H-IO-6:schema 重载前先检查用户是否有未保存编辑.
                    //   `retain_for_schema` 会 discard 新 schema 中不再存在的字段,
                    //   紧接 `mark_dirty` 自动 flush 把"retain 后的 state + 旧字段被 evict 的值"
                    //   写回磁盘 → 用户在外部编辑器改 schema 期间手输的字段值被静默覆盖.
                    //   这里在 evict 前 snapshot dirty 状态,如有未保存编辑,apply schema 后
                    //   弹一条 persistent toast 明确告知用户"本地编辑已被 schema 覆盖".
                    //   不主动 defer apply(那会引入更复杂的确认 UI),但提示必须存在.
                    s.schema = new_schema;
                    // output.path 跟着换代.漏了这一步,自动重载(外部编辑器改了
                    // schema 的 output.path)之后:界面写着新路径、写盘还落旧文件,
                    // 而 `handle_schema_reload` 去监听新路径 —— 一个永远不会动的位置.
                    s.sync_output_path_from_schema();
                    // 与 `schema` 同时换代 —— 分成两步写会让界面有整整一帧
                    // 用新 schema 配旧报告(指示器上的数字说的是上一份文件).
                    s.lint = result.lint;
                    // H-IO-4:`schema` 一变就 bump schema_epoch.
                    // 后台飞行的 spawn_write_job 在 poll_write_results 会发现
                    // WriteResult.schema_epoch 与当前不一致,自动丢弃结果,
                    // 防止旧 schema state 覆盖回磁盘.
                    s.schema_epoch = s.schema_epoch.wrapping_add(1);
                    s.state.retain_for_schema(&s.schema);
                    // 与同步重载同一处理:旧 undo 条目可能指向被 evict 的字段
                    // 或改类型前的值,一键撤销会把旧值写回.
                    s.undo_stack = crate::state::UndoStack::new();
                    // 用**解析那份 raw 时**的 mtime,不要重新读盘:重新读会把"解析期间
                    // 文件又被改过"一起盖掉,5s 兜底轮询从此看不到漂移.
                    s.schema_mtime = result.parsed_mtime;
                    // ROUND-3a PERF-6:`schema` 已替换,`item_views` / `group_views`
                    //   的 key 集合与新 schema 不再匹配 — 新字段会走
                    //   `ItemResolvedView::for_item` fallback,每帧重新 `parse_color`
                    //   + 解析 preset.显式 refresh_views 让新字段立刻用上预设样式.
                    s.refresh_views();
                    s.mark_dirty();
                    // schema 已换代 → 派发 `trigger = "load"`.与启动加载走同一条
                    // 入口,所以外部编辑器改完 schema 重载后,初始化动作会重跑一遍.
                    if let Err(err) = s.fire_load_actions() {
                        let msg = t_fmt(self.lang, "action.failed", &[("err", &err)]);
                        notifications::show_toast_error(self, msg);
                    }
                    if had_unsaved_edits {
                        let msg = t_fmt(
                            self.lang,
                            "toast.schema_reload_overwrote",
                            &[("id", &result.id)],
                        );
                        notifications::show_toast_error(self, msg);
                    }
                    reloaded.push(result.id);
                }
                Err(e) => {
                    let msg = t_fmt(
                        self.lang,
                        "toast.schema_reload_failed",
                        &[("err", &e.to_string())],
                    );
                    notifications::show_toast_error(self, msg);
                }
            }
        }
        // 同一 session 只保留最新候选:弹窗期间文件又变过一次时,旧候选不能
        // 排在后面等着被应用,否则用户确认的是新 diff,落下的却是旧 schema.
        for pending in deferred {
            self.pending_schema_reload.retain(|p| p.id != pending.id);
            self.pending_schema_reload.push(pending);
        }
        if !reloaded.is_empty() {
            notifications::show_toast(self, t(self.lang, "toast.schema_reloaded"), ToastKind::Info);
            // 确认框里的 action 是旧 schema 的 (key, index);schema 换代后同一下标
            // 可能指向另一条命令.预览与真正执行的必须是同一条,所以换代时清掉.
            for id in &reloaded {
                self.pending_action_confirms.retain(|p| p.session_id != *id);
            }
            // 自动 mtime 重载也可能改 window 字段:对每个被重载的 id 重新评估窗口大小.
            for id in &reloaded {
                self.handle_schema_reload(id);
            }
        }
    }

    /// 对 output 文件做 mtime 比对,5s 兜底轮询.
    /// 兜底场景:notify 在 sandbox / 网络 FS / 启动竞态下漏事件时,这里仍然能在 5s
    /// 内恢复对 output 反向修改的检测.
    ///
    /// 使用独立的 `last_global_output_check` 时间戳,**不与 schema check 共享** —
    /// 之前共用 `last_global_schema_check` 时, `check_schema_reload_all_sessions` 每 5s
    /// 都会重置时间戳, 抢走 output check 的 5s 窗口, 让兜底轮询永远进不去 mtime 比对.
    #[doc(hidden)]
    pub fn check_output_reload_all_sessions(&mut self) {
        if self.last_global_output_check.elapsed() < repaint::SCHEMA_CHECK_INTERVAL {
            return;
        }
        // 进入 mtime 比对前重新打点 — 独立 throttle, 不被 schema check 重置.
        self.last_global_output_check = Instant::now();
        let mut to_reload: Vec<(String, PathBuf)> = Vec::with_capacity(self.sessions.len());
        for (id, s) in self.sessions.iter() {
            // 只对 reload_policy=OnChange 的 session 做兜底.
            let policy = s
                .schema
                .output
                .as_ref()
                .map(|o| o.reload_policy)
                .unwrap_or_default();
            if !matches!(policy, ReloadPolicy::OnChange) {
                continue;
            }
            let Some(p) = &s.output_path else { continue };
            let cur = match crate::io::read_mtime(p) {
                Some(t) => t,
                None => continue,
            };
            if Some(cur) != s.output_mtime {
                to_reload.push((id.clone(), p.clone()));
            }
        }
        for (id, path) in to_reload {
            // 只有真的处理成功才记账:读失败时 `process_watcher_event` 返回 false,
            // 这时把 mtime 记成"已处理"会让这次外部变更永久不再被比较 ——
            // UI 停在旧值、没有 toast、也没有「从磁盘重载」入口.兜底的意义是重试.
            if self.process_watcher_event(&WatcherEvent::OutputChanged(path.clone()))
                && let Some(s) = self.sessions.get_mut(&id)
            {
                s.note_output_on_disk(&path);
            }
        }
    }
}

/// 新旧 schema 的结构差异.只描述"重载会让 state 怎么变",不涉及样式/文案.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SchemaDiff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// (key, old_type, new_type)
    pub retyped: Vec<(String, String, String)>,
    /// 同类型但候选值/映射变了:旧值可能不再合法,会被 retain 重置.
    pub options_changed: Vec<String>,
    pub default_changed: Vec<String>,
}

impl SchemaDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.removed.is_empty()
            && self.retyped.is_empty()
            && self.options_changed.is_empty()
            && self.default_changed.is_empty()
    }

    /// 会让用户值丢失的差异:删除字段、改类型,或候选值变化.
    pub fn drops_values(&self) -> bool {
        !self.removed.is_empty() || !self.retyped.is_empty() || !self.options_changed.is_empty()
    }
}

/// 对比两份 schema 的字段集合.键按 key 对齐(点号路径就是扁平 key).
pub fn diff_schemas(
    old: &crate::schema::ConfigSchema,
    new: &crate::schema::ConfigSchema,
) -> SchemaDiff {
    use std::collections::BTreeMap;
    let old_items: BTreeMap<&str, &crate::schema::ConfigItem> = old
        .all_items()
        .into_iter()
        .map(|i| (i.key.as_str(), i))
        .collect();
    let new_items: BTreeMap<&str, &crate::schema::ConfigItem> = new
        .all_items()
        .into_iter()
        .map(|i| (i.key.as_str(), i))
        .collect();
    let mut diff = SchemaDiff::default();
    for (key, new_item) in &new_items {
        match old_items.get(key) {
            None => diff.added.push((*key).to_string()),
            Some(old_item) => {
                let old_ty = crate::cli::type_name(old_item.r#type);
                let new_ty = crate::cli::type_name(new_item.r#type);
                if old_ty != new_ty {
                    diff.retyped
                        .push(((*key).to_string(), old_ty.to_string(), new_ty.to_string()));
                } else if old_item.effective_default_value() != new_item.effective_default_value() {
                    diff.default_changed.push((*key).to_string());
                }
                if old_ty == new_ty
                    && (old_item.options != new_item.options
                        || old_item.option_values != new_item.option_values)
                {
                    diff.options_changed.push((*key).to_string());
                }
            }
        }
    }
    for key in old_items.keys() {
        if !new_items.contains_key(key) {
            diff.removed.push((*key).to_string());
        }
    }
    diff.added.sort();
    diff.removed.sort();
    diff.retyped.sort();
    diff.options_changed.sort();
    diff.default_changed.sort();
    diff
}

impl ConfigApp {
    /// 用户确认后应用被暂停的 schema 重载.
    ///
    /// `reset_values = true` 时丢弃全部本地值并重建 state;否则保留兼容值,
    /// 只删除新 schema 不存在的字段、把改类型字段恢复默认值.
    pub fn apply_pending_schema_reload(&mut self, reset_values: bool) {
        if self.pending_schema_reload.is_empty() {
            return;
        }
        let pending = self.pending_schema_reload.remove(0);
        if !self.sessions.contains_key(&pending.id) {
            return;
        }
        // 旧 schema 的 action 确认项不能跨代执行.
        self.pending_action_confirms
            .retain(|p| p.session_id != pending.id);
        let Some(s) = self.sessions.get_mut(&pending.id) else {
            return;
        };
        s.schema = pending.schema;
        s.sync_output_path_from_schema();
        s.lint = pending.lint;
        s.schema_epoch = s.schema_epoch.wrapping_add(1);
        if reset_values {
            s.state = crate::state::AppState::from_schema(&s.schema);
        } else {
            s.state.retain_for_schema(&s.schema);
        }
        s.undo_stack = crate::state::UndoStack::new();
        s.schema_mtime = pending.parsed_mtime;
        s.refresh_views();
        s.mark_dirty();
        if let Err(err) = s.fire_load_actions() {
            let msg = t_fmt(self.lang, "action.failed", &[("err", &err)]);
            notifications::show_toast_error(self, msg);
        }
        let id = pending.id;
        self.handle_schema_reload(&id);
        notifications::show_toast(self, t(self.lang, "toast.schema_reloaded"), ToastKind::Info);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema(body: &str) -> crate::schema::ConfigSchema {
        crate::schema::parse::parse_schema(body)
    }

    #[test]
    fn diff_reports_removed_and_retyped_items() {
        let old = schema(
            r#"{"configs":[{"key":"a","label":"A","type":"string","default":""},{"key":"b","label":"B","type":"integer","default":1}]}"#,
        );
        let new = schema(
            r#"{"configs":[{"key":"a","label":"A","type":"integer","default":2},{"key":"c","label":"C","type":"string","default":""}]}"#,
        );
        let d = diff_schemas(&old, &new);
        assert_eq!(d.removed, vec!["b"]);
        assert_eq!(d.added, vec!["c"]);
        assert_eq!(d.retyped.len(), 1);
        assert_eq!(d.retyped[0].0, "a");
        assert!(d.drops_values());
    }

    #[test]
    fn diff_flags_changed_options_as_dropping_values() {
        let old = schema(
            r#"{"configs":[{"key":"mode","label":"M","type":"string_enum","default":"a","options":["a","b"]}]}"#,
        );
        let new = schema(
            r#"{"configs":[{"key":"mode","label":"M","type":"string_enum","default":"a","options":["a","c"]}]}"#,
        );
        let d = diff_schemas(&old, &new);
        assert_eq!(d.options_changed, vec!["mode"]);
        assert!(d.drops_values());
    }

    #[test]
    fn diff_of_pure_addition_does_not_drop_values() {
        let old = schema(r#"{"configs":[{"key":"a","label":"A","type":"string","default":""}]}"#);
        let new = schema(
            r#"{"configs":[{"key":"a","label":"A","type":"string","default":""},{"key":"b","label":"B","type":"string","default":"x"}]}"#,
        );
        let d = diff_schemas(&old, &new);
        assert_eq!(d.added, vec!["b"]);
        assert!(!d.drops_values());
    }
}
