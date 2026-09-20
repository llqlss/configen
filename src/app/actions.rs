use super::ConfigApp;
use super::notifications;
use eframe::egui;

use super::{PendingActionConfirm, Toast};

/// 从 egui memory 里取走一个待处理队列。
///
/// 两段式:先只读探测有没有 pending(`get_temp` 会克隆整个 Vec,别在空路径上
/// 付这个代价),确认非空才 `remove_temp` 取走。
/// action 点击队列(`(item_key, action_idx)`)与路径选择队列(纯 `item_key`)共用。
fn take_pending<T: Clone + Send + Sync + 'static>(ctx: &egui::Context, key: &str) -> Vec<T> {
    let id = egui::Id::new(key);
    let has_pending = ctx.memory(|m| m.data.get_temp::<Vec<T>>(id).is_some_and(|v| !v.is_empty()));
    if !has_pending {
        return Vec::new();
    }
    ctx.memory_mut(|m| m.data.remove_temp(id))
        .unwrap_or_default()
}

impl ConfigApp {
    pub fn run_action(&mut self, item_key: &str, action_idx: usize) {
        // 第一阶段:跑 action,顺手取出 pending toast.不能同时持有 s mut borrow
        // 和 self mut borrow,所以先收 result + pending toast,再写 self.toast.
        let outcome: (Result<(), String>, Option<Toast>) = match self.active_or_legacy_session_mut()
        {
            Some(s) => {
                let r = s.run_action(item_key, action_idx);
                (r, s.pending_toast.take())
            }
            None => (Ok(()), None),
        };
        let (result, pending) = outcome;
        if let Err(e) = result {
            notifications::show_toast_error(self, e);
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
        for (item_key, action_idx) in
            take_pending::<(String, usize)>(ctx, crate::ui::ACTION_CONFIRM_KEY)
        {
            // 找 item + action 拿到 label / message.
            let mut message: Option<String> = None;
            let mut action_label: Option<String> = None;
            'outer: for session in self.sessions.values() {
                if let Some(item) = session
                    .schema
                    .all_items()
                    .into_iter()
                    .find(|it| it.key == item_key)
                    && let Some(actions) = &item.actions
                    && let Some(action) = actions.get(action_idx)
                {
                    action_label = Some(action.label.clone());
                    message = action
                        .confirm_message
                        .clone()
                        .or_else(|| Some(format!("确认要执行: {} 吗?", action.label)));
                    break 'outer;
                }
            }
            // 拿不到 (item_key, action_idx) 关联信息时(item 已被删除/重命名),
            // 静默丢弃;不弹空弹窗.
            if let (Some(label), Some(msg)) = (action_label, message) {
                self.pending_action_confirms.push(PendingActionConfirm {
                    item_key,
                    action_idx,
                    message: msg,
                    action_label: label,
                });
            }
        }
    }

    /// 从 egui memory 读 `PATH_PICK_KEY` 队列,为每个 key 弹原生对话框,
    /// 用户选中后写回该配置项.
    ///
    /// 在这里(而不是 `render_path`)弹窗有两个原因:`render_item` 拿不到 session,
    /// 以及 rfd 的对话框是阻塞的 —— 放在渲染路径里会把一帧拉长到用户关闭对话框为止.
    pub fn poll_path_picks(&mut self, ctx: &egui::Context) {
        for item_key in take_pending::<String>(ctx, crate::ui::PATH_PICK_KEY) {
            for session in self.sessions.values_mut() {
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
                let current = session
                    .state
                    .get(&item_key)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let Some(picked) = pick_path(kind, &exts, &current) else {
                    // 用户点了取消 —— 不动 state,不留撤销栈条目.
                    break;
                };
                let value = serde_json::Value::String(picked.to_string_lossy().into_owned());
                session
                    .state
                    .set_with_undo(&mut session.undo_stack, &item_key, value);
                break;
            }
        }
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
) -> Option<std::path::PathBuf> {
    use crate::schema::PathKind;
    let cur = crate::schema::expand_tilde(std::path::Path::new(current));
    let mut dlg = rfd::FileDialog::new();
    if let Some(dir) = cur.parent().filter(|d| d.is_dir()) {
        dlg = dlg.set_directory(dir);
    }
    if kind != PathKind::Directory && !exts.is_empty() {
        let refs: Vec<&str> = exts.iter().map(String::as_str).collect();
        dlg = dlg.add_filter("允许的扩展名", &refs);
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
