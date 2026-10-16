use std::path::PathBuf;
use std::time::Instant;

use super::notifications;
use super::repaint;
use super::{
    ConfigApp, ReloadPolicy, SchemaReloadResult, SchemaSource, ToastKind, WatchTarget, WatcherEvent,
};
use crate::i18n::{t, t_fmt};

impl ConfigApp {
    /// schema 重载后,由 caller 主动通知 app 重新评估窗口尺寸 / 主题 / output watcher.
    /// legacy 模式 no-op.
    pub fn handle_schema_reload(&mut self, id: &str) {
        if self.legacy_mode {
            return;
        }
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
        // 2. output.path 变更:如有,unwatch 旧路径 + watch 新路径(若 policy 仍为 OnChange).
        let old_output = self
            .sessions
            .get(id)
            .and_then(|s| s.output_path.clone())
            .unwrap_or_default();
        let new_output = self
            .sessions
            .get(id)
            .and_then(|s| {
                s.schema
                    .output
                    .as_ref()
                    .map(|o| crate::schema::expand_tilde(&o.path))
            })
            .unwrap_or_default();
        if old_output != new_output {
            if !old_output.as_os_str().is_empty() {
                self.watcher.unwatch(&old_output);
            }
            if !new_output.as_os_str().is_empty()
                && let Some(s) = self.sessions.get(id)
                && matches!(
                    s.schema.output.as_ref().map(|o| o.reload_policy),
                    Some(ReloadPolicy::OnChange)
                )
            {
                let _ = self.watcher.watch(&new_output, WatchTarget::Output);
            }
        }
        // 3. 顺手修复:schema 自动 reload 后重算 dark_theme(老主题标记不再生效).
        if self.active.as_deref() == Some(id)
            && let Some(s) = self.sessions.get(id)
        {
            self.dark_theme =
                crate::schema::theme_is_dark_with_manifest(Some(&self.manifest), &s.schema);
            self.theme_applied = false;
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

    /// 对每个 mtime 与记录不符的 session spawn 一路后台重载。没有就走开。
    ///
    /// 两条路径共用:5s 兜底轮询([`Self::check_schema_reload_all_sessions`])与
    /// watcher 的 `SchemaChanged` 事件。事件路径**不需要**再等 5s 节流窗口 ——
    /// 报告过的顾虑("事件先 reload、兜底又 reload 一次")早已被下面两道守卫解决:
    /// mtime 比对挡住"没变也 reload",`schema_reload_in_progress` 挡住同一个变化点
    /// 被 spawn 两路。
    pub(super) fn spawn_pending_schema_reloads(&mut self) {
        // Phase 1+2:收集 (id, path) 对 + 同步 mtime 比对.纯 fs::metadata,极快.
        // 已有 in-flight reload 的 session 跳过,避免同一个 mtime 变化点 spawn 多路.
        let mut to_spawn: Vec<(String, std::path::PathBuf)> =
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
                to_spawn.push((id.clone(), p.clone()));
            }
        }
        if to_spawn.is_empty() {
            return;
        }
        // Phase 3:每条 spawn 一路后台读盘 + parse,结果通过 mpsc 发回.
        // 语言在 spawn 时**快照**进线程:lint 报告是渲染用的字符串,而线程跑完之前
        // 用户可能已经切了语言 —— 那一份就按切之前的那次算,下次重载自然跟上.
        let lang = self.lang;
        for (id, path) in to_spawn {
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
                    // 结论与 `configen --validate` 逐字相同.它搭这趟车而不是另起一趟 ——
                    // 这条线程本来就存在,而 lint 会 stat 文件系统(查 `font.path` 指不指得到
                    // 文件),放 UI 帧上在网络盘 / 慢盘会卡帧.
                    let (outcome, lint) = match std::fs::read_to_string(&path) {
                        Ok(raw) => (
                            Ok(crate::schema::parse_schema_with_warnings(&raw, Some(&path)).0),
                            Some(crate::cli::lint_file(&raw, &path, lang)),
                        ),
                        // 读不到 / 解析不了:raw 不在手里,lint 说不出比这更多的东西.
                        Err(e) => (Err(format!("{e}")), None),
                    };
                    let _ = tx.send(SchemaReloadResult {
                        id: id_for_thread,
                        path,
                        outcome,
                        lint,
                    });
                });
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
        for result in completed {
            if let Some(s) = self.sessions.get_mut(&result.id) {
                s.schema_reload_in_progress = false;
            }
            match result.outcome {
                Ok(new_schema) => {
                    // 修复 H-IO-6:schema 重载前先检查用户是否有未保存编辑.
                    //   `retain_for_schema` 会 discard 新 schema 中不再存在的字段,
                    //   紧接 `mark_dirty` 自动 flush 把"retain 后的 state + 旧字段被 evict 的值"
                    //   写回磁盘 → 用户在外部编辑器改 schema 期间手输的字段值被静默覆盖.
                    //   这里在 evict 前 snapshot dirty 状态,如有未保存编辑,apply schema 后
                    //   弹一条 persistent toast 明确告知用户"本地编辑已被 schema 覆盖".
                    //   不主动 defer apply(那会引入更复杂的确认 UI),但提示必须存在.
                    let had_unsaved_edits = self
                        .sessions
                        .get(&result.id)
                        .map(|s| s.state.is_dirty() || s.dirty || s.manual_pending)
                        .unwrap_or(false);
                    if let Some(s) = self.sessions.get_mut(&result.id) {
                        s.schema = new_schema;
                        // 与 `schema` 同时换代 —— 分成两步写会让界面有整整一帧
                        // 用新 schema 配旧报告(指示器上的数字说的是上一份文件).
                        s.lint = result.lint;
                        // H-IO-4:`schema` 一变就 bump schema_epoch.
                        // 后台飞行的 spawn_write_job 在 poll_write_results 会发现
                        // WriteResult.schema_epoch 与当前不一致,自动丢弃结果,
                        // 防止旧 schema state 覆盖回磁盘.
                        s.schema_epoch = s.schema_epoch.wrapping_add(1);
                        s.state.retain_for_schema(&s.schema);
                        s.schema_mtime = crate::io::read_mtime(&result.path);
                        // ROUND-3a PERF-6:`schema` 已替换,`item_views` / `group_views`
                        //   的 key 集合与新 schema 不再匹配 — 新字段会走
                        //   `ItemResolvedView::for_item` fallback,每帧重新 `parse_color`
                        //   + 解析 preset.显式 refresh_views 让新字段立刻用上预设样式.
                        s.refresh_views();
                        s.mark_dirty();
                        // schema 已换代 → 派发 `trigger = "load"`.与启动加载走同一条
                        // 入口,所以外部编辑器改完 schema 重载后,初始化动作会重跑一遍。
                        s.fire_load_actions();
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
        if !reloaded.is_empty() {
            notifications::show_toast(self, t(self.lang, "toast.schema_reloaded"), ToastKind::Info);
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
            self.process_watcher_event(&WatcherEvent::OutputChanged(path.clone()));
            // 把 mtime 记录到对应 session 的 output_mtime 字段里(防止下次兜底把同一个事件再塞一次).
            if let Some(s) = self.sessions.get_mut(&id) {
                s.output_mtime = crate::io::read_mtime(&path);
            }
        }
    }
}
