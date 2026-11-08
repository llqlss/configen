use super::ConfigApp;
use super::notifications;
use crate::i18n::{Lang, t, t_fmt};
use eframe::egui;

use super::{PendingActionConfirm, Toast};

/// 从 egui memory 里取走一个待处理队列。
///
/// 两段式:先只读探测有没有 pending(`get_temp` 会克隆整个 Vec,别在空路径上
/// 付这个代价),确认非空才 `remove_temp` 取走。
/// action 点击队列(`(item_key, action_idx)`)与路径选择队列(纯 `item_key`)共用。
fn take_pending<T: Clone + Send + Sync + 'static>(ctx: &egui::Context, key: &str) -> Vec<T> {
    let id = egui::Id::unique(key);
    let has_pending = ctx.memory(|m| m.data.get_temp::<Vec<T>>(id).is_some_and(|v| !v.is_empty()));
    if !has_pending {
        return Vec::new();
    }
    ctx.memory_mut(|m| m.data.remove_temp(id))
        .unwrap_or_default()
}

impl ConfigApp {
    pub fn run_action(&mut self, item_key: &str, action_idx: usize) {
        if let Some(id) = self.active_or_legacy_id() {
            self.run_action_for(&id, item_key, action_idx);
        }
    }

    /// 在指定 session 上执行 action.确认框可能跨 tab 存活,执行时必须回到点击时
    /// 那个 session,不能重新取 active —— 两个 schema 可以有同名 key/action.
    pub fn run_action_for(&mut self, id: &str, item_key: &str, action_idx: usize) {
        let lang = self.lang;
        let outcome: (Result<(), String>, Option<Toast>) = match self.sessions.get_mut(id) {
            Some(s) => {
                let r = s.run_action(item_key, action_idx, lang);
                (r, s.pending_toast.take())
            }
            None => (Ok(()), None),
        };
        let (result, pending) = outcome;
        if let Err(e) = result {
            // session 层给的是诊断详情(未设置 output / 写入失败 / 找不到 item),
            // 这里套一句随界面语言走的外壳,免得英文界面上直接冒出中文.
            let msg = t_fmt(lang, "action.failed", &[("err", &e)]);
            notifications::show_toast_error(self, msg);
        }
        if let Some(t) = pending {
            // pending toast 会覆盖旧 toast(用户刚刚点了新按钮,旧的就没意义了).
            self.toast = Some(t);
        }
    }

    pub fn poll_action_clicks(&mut self, ctx: &egui::Context) {
        for (item_key, action_idx) in
            take_pending::<(String, usize)>(ctx, crate::ui::ACTION_CLICK_KEY)
        {
            self.run_action(&item_key, action_idx);
        }
    }

    /// 从 egui memory 读 `ACTION_CONFIRM_KEY` 队列,把 (item_key, action_idx)
    /// 转成 `PendingActionConfirm` 放到 `self.pending_action_confirms`,
    /// 之后由 `modals::render_action_confirm` 渲染成弹窗.
    /// 注意:只在内存里有 pending 时才触碰 state,避免每帧 Vec::new 分配.
    pub fn poll_action_confirms(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        for (item_key, action_idx) in
            take_pending::<(String, usize)>(ctx, crate::ui::ACTION_CONFIRM_KEY)
        {
            // 找 item + action 拿到 label / message.**只查 active session**:确认后
            // 的 `run_action` 执行的就是它;跨 session 按 key 反查,在「两份 schema
            // 共用同一个 key」时会取到另一个 tab 的 label / message —— 弹窗描述的
            // 与实际执行的不是同一条 action.理由与 `poll_path_picks` 相同.
            let Some(id) = self.active_or_legacy_id() else {
                continue;
            };
            let info = self.sessions.get(&id).and_then(|s| {
                let item = s
                    .schema
                    .all_items()
                    .into_iter()
                    .find(|it| it.key == item_key)?;
                let action = item.actions.as_ref()?.get(action_idx)?;
                let preview = s.preview_action_commands(&item_key, action_idx, lang);
                Some((
                    action.label.clone(),
                    action.confirm_message.clone().unwrap_or_else(|| {
                        t_fmt(
                            lang,
                            "confirm.action.default_message",
                            &[("label", &action.label)],
                        )
                    }),
                    preview,
                ))
            });
            // 拿不到 (item_key, action_idx) 关联信息时(item 已被删除/重命名),
            // 静默丢弃;不弹空弹窗.
            if let Some((label, msg, preview)) = info {
                self.pending_action_confirms.push(PendingActionConfirm {
                    session_id: id.clone(),
                    item_key,
                    action_idx,
                    message: msg,
                    action_label: label,
                    preview,
                });
            }
        }
    }

    /// 从 egui memory 读 `PATH_PICK_KEY` 队列,为每个 key 弹原生对话框,
    /// 用户选中后写回该配置项.
    ///
    /// 在这里(而不是 `render_path`)弹窗有两个原因:`render_item` 拿不到 session,
    /// 以及 rfd 的对话框是阻塞的 —— 放在渲染路径里会把一帧拉长到用户关闭对话框为止.
    ///
    /// **目标 session 取 active,不取"第一个声明了这个 key 的 session"**:只有激活的
    /// session 会被渲染,所以出队时的 active 就是用户点按钮那一刻那个 tab.按 key 反查
    /// 全表的话,manifest 里挂了两份共用 key 的 schema(基础版 / 完整版这类典型用法)
    /// 时会写进**另一个** tab 的 state 与 output 文件,而用户眼前的字段一个字都不变.
    pub fn poll_path_picks(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        for (item_key, row) in take_pending::<crate::ui::PathPick>(ctx, crate::ui::PATH_PICK_KEY) {
            let Some(id) = self.active_or_legacy_id() else {
                continue;
            };
            let Some(session) = self.sessions.get_mut(&id) else {
                continue;
            };
            let Some(item) = session
                .schema
                .all_items()
                .into_iter()
                .find(|it| it.key == item_key)
            else {
                continue;
            };
            let kind = item.path_kind_value();
            let exts = item.path_filter_exts();
            let stored = session.state.get(&item_key).cloned().unwrap_or_default();
            let Some(current) = path_pick_seed(&stored, row) else {
                // 行下标越界(列表在点击与处理之间被改过)—— 静默丢弃.
                continue;
            };
            let Some(picked) = pick_path(kind, &exts, &current, lang) else {
                // 用户点了取消 —— 不动 state,不留撤销栈条目.
                continue;
            };
            let picked = picked.to_string_lossy().into_owned();
            let value = match row {
                None => serde_json::Value::String(picked),
                Some(i) => {
                    // 只动第 i 行,其余行原样保留.
                    let mut rows: Vec<serde_json::Value> = stored
                        .as_array()
                        .map(|a| a.iter().map(|v| v.as_str().unwrap_or("").into()).collect())
                        .unwrap_or_default();
                    rows[i] = serde_json::Value::String(picked);
                    serde_json::Value::Array(rows)
                }
            };
            session
                .state
                .set_with_undo(&mut session.undo_stack, &item_key, value);
        }
    }
}

/// 取对话框的起始值:列表行取该行字符串,单值字段取整个值.
/// 行下标越界 / 目标不是数组 / 元素不是字符串 → `None`(调用方丢弃这次请求).
fn path_pick_seed(stored: &serde_json::Value, row: Option<usize>) -> Option<String> {
    match row {
        None => Some(stored.as_str().unwrap_or("").to_string()),
        Some(i) => stored.as_array()?.get(i)?.as_str().map(str::to_string),
    }
}

/// 按 item 声明的 [`PathKind`] 打开原生对话框.用户取消 → `None`.
///
/// `current` 是字段现值,用来决定对话框的起始目录 / 预填文件名 ——
/// 否则连改几个路径每次都要从系统默认目录重新点进去.
fn pick_path(
    kind: crate::schema::PathKind,
    exts: &[String],
    current: &str,
    lang: Lang,
) -> Option<std::path::PathBuf> {
    use crate::schema::PathKind;
    let cur = crate::schema::expand_tilde(std::path::Path::new(current));
    let mut dlg = rfd::FileDialog::new();
    if let Some(dir) = cur.parent().filter(|d| d.is_dir()) {
        dlg = dlg.set_directory(dir);
    }
    if kind != PathKind::Directory && !exts.is_empty() {
        let refs: Vec<&str> = exts.iter().map(String::as_str).collect();
        dlg = dlg.add_filter(t(lang, "dialog.allowed_extensions"), &refs);
    }
    match kind {
        PathKind::Directory => dlg.pick_folder(),
        PathKind::File => dlg.pick_file(),
        PathKind::SaveFile => {
            if let Some(name) = cur.file_name() {
                dlg = dlg.set_file_name(name.to_string_lossy().into_owned());
            }
            dlg.save_file()
        }
    }
}

#[cfg(test)]
mod path_pick_seed_tests {
    use super::path_pick_seed;
    use serde_json::json;

    #[test]
    fn single_value_field_uses_the_whole_string() {
        assert_eq!(
            path_pick_seed(&json!("/etc/hosts"), None),
            Some("/etc/hosts".into())
        );
        // 非字符串(理论上不该出现)退化成空串,而不是丢弃 —— 对话框仍可打开.
        assert_eq!(path_pick_seed(&json!(42), None), Some(String::new()));
        assert_eq!(path_pick_seed(&json!(null), None), Some(String::new()));
    }

    #[test]
    fn list_row_uses_the_selected_row() {
        let v = json!(["/a", "/b", "/c"]);
        assert_eq!(path_pick_seed(&v, Some(0)), Some("/a".into()));
        assert_eq!(path_pick_seed(&v, Some(2)), Some("/c".into()));
    }

    #[test]
    fn out_of_range_row_is_dropped_rather_than_clamped() {
        // 点击与处理之间列表被改短了 —— 宁可丢弃这次请求,也不要改错行.
        let v = json!(["/a"]);
        assert_eq!(path_pick_seed(&v, Some(1)), None);
        assert_eq!(path_pick_seed(&v, Some(99)), None);
    }

    #[test]
    fn row_on_a_non_array_value_is_dropped() {
        assert_eq!(path_pick_seed(&json!("/a"), Some(0)), None);
        assert_eq!(path_pick_seed(&json!([1, 2]), Some(0)), None);
    }
}
