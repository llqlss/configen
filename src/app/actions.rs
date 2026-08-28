use super::ConfigApp;
use super::notifications;
use eframe::egui;

use super::{PendingActionConfirm, Toast};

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
        let id = egui::Id::new(crate::ui::ACTION_CLICK_KEY);
        // 先看一眼是否有 pending:这里 get_temp 会克隆 Vec,但只在非空路径才付出代价.
        let has_pending = ctx.memory(|m| {
            m.data
                .get_temp::<Vec<(String, usize)>>(id)
                .is_some_and(|v| !v.is_empty())
        });
        if !has_pending {
            return;
        }
        // remove_temp 取代之前的 remove + unwrap_or_default,省掉一次 Option 包装.
        let pending: Vec<(String, usize)> = ctx
            .memory_mut(|m| m.data.remove_temp(id))
            .unwrap_or_default();
        for (item_key, action_idx) in pending {
            self.run_action(&item_key, action_idx);
        }
    }

    /// 从 egui memory 读 `ACTION_CONFIRM_KEY` 队列,把 (item_key, action_idx)
    /// 转成 `PendingActionConfirm` 放到 `self.pending_action_confirms`,
    /// 之后由 `modals::render_action_confirm` 渲染成弹窗.
    /// 注意:只在内存里有 pending 时才触碰 state,避免每帧 Vec::new 分配.
    pub fn poll_action_confirms(&mut self, ctx: &egui::Context) {
        let id = egui::Id::new(crate::ui::ACTION_CONFIRM_KEY);
        let has_pending = ctx.memory(|m| {
            m.data
                .get_temp::<Vec<(String, usize)>>(id)
                .is_some_and(|v| !v.is_empty())
        });
        if !has_pending {
            return;
        }
        let pending: Vec<(String, usize)> = ctx
            .memory_mut(|m| m.data.remove_temp(id))
            .unwrap_or_default();
        for (item_key, action_idx) in pending {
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
}
