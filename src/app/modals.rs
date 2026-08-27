//! 帮助弹窗 + schema 加载告警 + manifest 加载告警.

use eframe::egui;

use super::ConfigApp;

/// 告警 / 错误弹窗的标题颜色:深色模式浅红,浅色模式深红.
fn err_color(ui: &egui::Ui) -> egui::Color32 {
    if ui.visuals().dark_mode {
        egui::Color32::from_rgb(255, 150, 150)
    } else {
        egui::Color32::from_rgb(180, 30, 30)
    }
}

/// 渲染 active session 的 schema 加载告警弹窗.
pub fn render_schema_warning(app: &mut ConfigApp, ctx: &egui::Context) {
    // 找第一个有 warning 的 session
    let Some(target_id) = app.sessions.iter().find_map(|(id, s)| {
        if s.schema_load_warning.is_some() {
            Some(id.clone())
        } else {
            None
        }
    }) else {
        return;
    };
    let Some(s) = app.sessions.get(&target_id) else {
        return;
    };
    let Some(warning) = s.schema_load_warning.as_ref() else {
        return;
    };
    let title = match warning.kind {
        crate::schema::SchemaLoadWarningKind::Parse => "schema 解析失败",
        crate::schema::SchemaLoadWarningKind::Read => "schema 读取失败",
        crate::schema::SchemaLoadWarningKind::PathConflict => "schema 配置路径冲突",
        crate::schema::SchemaLoadWarningKind::FormatPathMismatch => "output 格式与扩展名不一致",
    };
    let detail = warning.detail.clone();
    let path_display = warning.path.as_ref().map(|p| p.display().to_string());
    let mut dismiss = false;
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.vertical(|ui| {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(&detail).color(err_color(ui)));
                if let Some(p) = &path_display {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(p).weak());
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "已使用内置默认 schema 继续运行.\n修复文件后,可通过 File → 重载 schema 重试.",
                    )
                    .weak(),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() {
                        dismiss = true;
                    }
                });
            });
        });
    if dismiss && let Some(s) = app.sessions.get_mut(&target_id) {
        s.schema_load_warning = None;
    }
}

/// 渲染 manifest 加载告警(版本不匹配 / 解析失败).
pub fn render_manifest_warning(app: &mut ConfigApp, ctx: &egui::Context) {
    let Some(w) = app.manifest_warning.as_ref() else {
        return;
    };
    let title = "manifest 加载失败";
    let detail = w.short();
    let mut dismiss = false;
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.vertical(|ui| {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(&detail).color(err_color(ui)));
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "manifest 损坏或不兼容.已回退到单 schema 模式(查找 schema.json).",
                    )
                    .weak(),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() {
                        dismiss = true;
                    }
                });
            });
        });
    if dismiss {
        app.manifest_warning = None;
    }
}

pub fn render_help(app: &mut ConfigApp, ctx: &egui::Context) {
    egui::Window::new("帮助")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.vertical(|ui| {
                ui.add_space(8.0);
                let cmd = if cfg!(target_os = "macos") {
                    "Cmd"
                } else {
                    "Ctrl"
                };
                let row = |ui: &mut egui::Ui, keys: &str, desc: &str| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(keys).strong().monospace());
                        ui.label(desc);
                    });
                };
                row(ui, &format!("{cmd} + Z"), "撤销");
                row(ui, &format!("{cmd} + Shift + Z"), "重做");
                row(ui, "Esc", "关闭此弹窗(或 schema / manifest 加载告警弹窗)");
                ui.add_space(4.0);
                row(ui, "右键控件", "重置该字段为默认");
                row(ui, &format!("{cmd} + Shift + R"), "重置全部为默认");
                if app.is_manual_mode() {
                    row(ui, "Apply ", "应用未保存的修改");
                }
                row(
                    ui,
                    "File → Open",
                    "切换 output 文件路径(需 schema.ui.hide_open_button = false)",
                );
                row(
                    ui,
                    "Show in Finder",
                    "在 Finder 中定位 output(可由 schema.ui.hide_show_in_finder_button 隐藏)",
                );
                if !app.legacy_mode {
                    ui.add_space(4.0);
                    row(
                        ui,
                        "侧边栏",
                        "点 schema 切换;侧栏 + 按钮 / 右键添加新 schema",
                    );
                    row(ui, "顶部 tab", "点切换激活;✕ 关闭");
                }
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "当前模式:{}",
                        if app.is_manual_mode() {
                            "manual (Apply 触发写盘)"
                        } else {
                            "auto (实时写盘)"
                        }
                    ))
                    .weak(),
                );
                ui.add_space(4.0);
                ui.separator();
                #[cfg(target_os = "macos")]
                ui.label(
                    egui::RichText::new(
                        "提示:macOS 12.x 带 Touch Bar 的机型(MacBookPro14,x 等)上,\
                         点红点关闭会触发 AppKit 已知 Bug 而崩溃(不生成 .ips).\
                         推荐改用 ⌘Q 退出.",
                    )
                    .weak()
                    .small(),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("关闭").clicked() {
                        app.show_help = false;
                    }
                });
            });
        });
}

/// 渲染所有 `pending_action_confirms` 弹窗.
/// 每条都弹一个独立的 `egui::Window`(多弹窗可同时存在).
/// 用户点"确认" → 调 `run_action` 并从 pending 移除;
/// 点"取消" → 直接从 pending 移除.
pub fn render_action_confirm(app: &mut ConfigApp, ctx: &egui::Context) {
    if app.pending_action_confirms.is_empty() {
        return;
    }
    // 用一个不变的引用循环里只做"读 + 收集决策",之后一次性 apply 决策.
    // 避免和 run_action 的 &mut self 冲突.
    let pending_snapshot: Vec<(usize, String, String, String)> = app
        .pending_action_confirms
        .iter()
        .enumerate()
        .map(|(i, p)| {
            (
                i,
                p.action_label.clone(),
                p.message.clone(),
                p.item_key.clone(),
            )
        })
        .collect();
    let mut confirmed: Vec<(String, usize)> = Vec::new();
    let mut cancelled: Vec<usize> = Vec::new();
    for (i, label, message, item_key) in pending_snapshot {
        let window_title = format!("确认: {}", label);
        let mut open = true;
        egui::Window::new(window_title)
            .id(egui::Id::new(("action_confirm", &item_key, i)))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(&message).color(err_color(ui)));
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("确认后将立即执行 commands.")
                            .weak()
                            .small(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("确认执行").clicked() {
                            // 找到原 entry 的 (item_key, action_idx)
                            if let Some(p) = app.pending_action_confirms.get(i) {
                                confirmed.push((p.item_key.clone(), p.action_idx));
                            }
                        }
                        if ui.button("取消").clicked() {
                            cancelled.push(i);
                        }
                    });
                });
            });
        if !open {
            // 关闭窗口的 × 按钮也视作取消.
            cancelled.push(i);
        }
    }
    // 优先处理确认:跑 action,再移除 entry.
    for (item_key, action_idx) in confirmed {
        // 先移除 entry,避免 run_action 内 toast 期间模态又触发新的确认.
        app.pending_action_confirms
            .retain(|p| !(p.item_key == item_key && p.action_idx == action_idx));
        app.run_action(&item_key, action_idx);
    }
    // 处理取消:按 index 升序移除,避免 shift.
    cancelled.sort_unstable();
    cancelled.dedup();
    for i in cancelled.into_iter().rev() {
        if i < app.pending_action_confirms.len() {
            app.pending_action_confirms.remove(i);
        }
    }
}

/// ROUND-3a UX-1:`pending_schema_removals` 里的每个 id 弹一个二次确认弹窗.
/// 提示用户"该 schema 有未保存编辑,确认移除会丢弃本地输入".
/// 确认 → `confirm_remove_schema_from_manifest` 真正写盘;取消或关窗 → 仅出队.
pub fn render_remove_schema_confirm(app: &mut ConfigApp, ctx: &egui::Context) {
    if app.pending_schema_removals.is_empty() {
        return;
    }
    // 提前 snapshot:每条 id 渲染时需要决定 confirm/cancel,统一最后 apply.
    let snapshot: Vec<(usize, String, String)> = app
        .pending_schema_removals
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let name = app
                .manifest
                .schemas
                .iter()
                .find(|e| &e.id == id)
                .map(|e| e.name.clone())
                .unwrap_or_else(|| id.clone());
            (i, id.clone(), name)
        })
        .collect();
    let mut confirmed: Vec<String> = Vec::new();
    let mut cancelled: Vec<usize> = Vec::new();
    for (i, id, name) in snapshot {
        let window_title = format!("确认从 manifest 移除: {name}");
        let mut open = true;
        egui::Window::new(window_title)
            .id(egui::Id::new(("remove_schema", &id)))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "schema \"{}\" 有未保存的本地编辑,移除后将无法恢复.",
                            name
                        ))
                        .color(err_color(ui)),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "确认前建议先 Apply 或 Reload from disk;取消则保留 schema 与本地编辑.",
                        )
                        .weak()
                        .small(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("确认移除").clicked() {
                            confirmed.push(id.clone());
                        }
                        if ui.button("取消").clicked() {
                            cancelled.push(i);
                        }
                    });
                });
            });
        if !open {
            cancelled.push(i);
        }
    }
    // 先处理确认(真正写盘),再处理取消.中间不再迭代 Vec 避免 shift 错位.
    for id in confirmed {
        app.confirm_remove_schema_from_manifest(&id);
    }
    cancelled.sort_unstable();
    cancelled.dedup();
    for i in cancelled.into_iter().rev() {
        if i < app.pending_schema_removals.len() {
            app.pending_schema_removals.remove(i);
        }
    }
}
