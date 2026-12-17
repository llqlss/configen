//! 帮助弹窗 + schema 加载告警 + manifest 加载告警.

use eframe::egui;

use super::{ConfigApp, notifications};

use crate::i18n::{Lang, t, t_fmt};
use crate::schema::SchemaLoadWarningKind;

impl ConfigApp {
    /// 有没有开着的「要用户做决定」模态弹窗(即本文件里那几个 [`egui::Modal`]).
    ///
    /// [`egui::Modal`] 自己消费 Esc(`ModalResponse::should_close`,只在它是 topmost 时
    /// `consume_key`),而 `keyboard::handle_keyboard_input` 那条 Esc 梯子跑在渲染**之前**
    /// —— 不让路的话,同一次按键会既关掉弹窗、又顺手关掉梯子上排在它后面的那一层
    /// (比如把搜索条一起收掉).
    ///
    /// **加一个新的决策弹窗时这里也要加一条.**漏了不会 panic、也不会红测试:
    /// 症状是"Esc 一下关掉两个东西",只能靠真机发现.
    pub(super) fn any_decision_modal_open(&self) -> bool {
        self.pending_close_confirm
            || self.pending_close_tab_confirm.is_some()
            || self.pending_reset_all_confirm
            || self.pending_reload_confirm.is_some()
            || !self.pending_schema_reload.is_empty()
            || !self.pending_action_confirms.is_empty()
            || !self.pending_schema_removals.is_empty()
            || self.manifest_warning.is_some()
            || self.any_schema_load_warning()
    }
}

/// 告警 / 错误弹窗的标题颜色:深色模式浅红,浅色模式深红.
fn err_color(ui: &egui::Ui) -> egui::Color32 {
    if ui.visuals().dark_mode {
        egui::Color32::from_rgb(255, 150, 150)
    } else {
        egui::Color32::from_rgb(180, 30, 30)
    }
}

/// 告警种类 → 弹窗标题.纯函数,便于单测锁住每个 kind 都有专属标题.
pub(crate) fn warning_title(kind: SchemaLoadWarningKind, lang: Lang) -> &'static str {
    t(
        lang,
        match kind {
            SchemaLoadWarningKind::Parse => "warn.title.parse",
            SchemaLoadWarningKind::Read => "warn.title.read",
            SchemaLoadWarningKind::PathConflict => "warn.title.path_conflict",
            SchemaLoadWarningKind::FormatPathMismatch => "warn.title.format_mismatch",
            SchemaLoadWarningKind::DuplicateGroupKey => "warn.title.duplicate_group_key",
            SchemaLoadWarningKind::NotFound => "warn.title.not_found",
        },
    )
}

/// 告警种类 → 弹窗底部行动指引.
///
/// `NotFound` 必须单独成文:其余几种都是"文件读到了但有问题",说"修复文件"成立;
/// 而 `NotFound` 根本没有文件可修,照搬会给出一个用户做不到的指引.
///
/// `DuplicateGroupKey` 同理,而且是**同一个坑的第二遍**:它属于"文件读到了、也修正了"
/// —— 说"已使用内置默认 schema 继续运行"会把用户引去查一个根本不存在的问题.分组
/// 改名只发生在内存里(schema 是只读的,不像 manifest 会写回),所以这条提示每次启动
/// 都会出现,直到作者把 schema 改对.
///
/// 重载入口那一条里的菜单名**从菜单自己的 key 取**,不另抄一份:抄的那份会随着菜单
/// 改名而漂移,最后变成一句指向不存在菜单项的指引 —— 比不翻译更糟.
fn warning_footer(kind: SchemaLoadWarningKind, lang: Lang) -> String {
    match kind {
        SchemaLoadWarningKind::Parse
        | SchemaLoadWarningKind::Read
        | SchemaLoadWarningKind::PathConflict
        | SchemaLoadWarningKind::FormatPathMismatch => t_fmt(
            lang,
            "warn.footer.repair",
            &[
                ("menu", t(lang, "menu.file")),
                ("item", t(lang, "menu.file.reload_schema")),
            ],
        ),
        SchemaLoadWarningKind::DuplicateGroupKey => {
            t(lang, "warn.footer.duplicate_group_key").to_string()
        }
        SchemaLoadWarningKind::NotFound => t(lang, "warn.footer.not_found").to_string(),
    }
}

/// 渲染 schema 加载告警弹窗:取**第一个**带告警的 session,关掉后下一帧轮到下一个.
///
/// 不限于 active session:告警可能来自后台打开的 tab,而用户当时正在看别的 tab ——
/// 不弹出来就永远没人知道那个 schema 没读进来.弹窗里带路径,能认出手上这份是哪个.
pub fn render_schema_warning(app: &mut ConfigApp, ctx: &egui::Context) {
    let lang = app.lang;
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
    let title = warning_title(warning.kind, lang);
    let detail = warning.detail.render(lang);
    let path_display = warning.path.as_ref().map(|p| p.display().to_string());
    let modal =
        egui::Modal::new(egui::Id::unique(("schema_warning", &target_id))).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.heading(title);
            ui.add_space(8.0);
            ui.label(egui::RichText::new(&detail).color(err_color(ui)));
            if let Some(p) = &path_display {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(p).weak());
            }
            ui.add_space(6.0);
            ui.label(egui::RichText::new(warning_footer(warning.kind, lang)).weak());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
                    ui.close();
                }
            });
        });
    if modal.should_close()
        && let Some(s) = app.sessions.get_mut(&target_id)
    {
        s.schema_load_warning = None;
    }
}

/// 渲染 manifest 加载告警(版本不匹配 / 解析失败 / 重复 id 改名).
pub fn render_manifest_warning(app: &mut ConfigApp, ctx: &egui::Context) {
    let lang = app.lang;
    let Some(w) = app.manifest_warning.as_ref() else {
        return;
    };
    // 致命 = 启动会回退到 legacy 单 schema 模式.重复 id 是加载成功之后的修正告警,
    // manifest 照常生效 —— 拿"加载失败 / 已回退"的文案套上去会把用户引去查一个
    // 根本不存在的问题.
    let fatal = w.is_fatal();
    let title = if fatal {
        t(lang, "manifest_warn.title.fatal")
    } else {
        t(lang, "manifest_warn.title.fixed")
    };
    let detail = w.short(lang);
    let hint = if fatal {
        t(lang, "manifest_warn.hint.fatal")
    } else {
        t(lang, "manifest_warn.hint.fixed")
    };
    let modal = egui::Modal::new(egui::Id::unique("manifest_warning")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.heading(title);
        ui.add_space(8.0);
        let color = if fatal {
            err_color(ui)
        } else {
            ui.visuals().warn_fg_color
        };
        ui.label(egui::RichText::new(&detail).color(color));
        ui.add_space(6.0);
        ui.label(egui::RichText::new(hint).weak());
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("OK").clicked() {
                ui.close();
            }
        });
    });
    if modal.should_close() {
        app.manifest_warning = None;
    }
}

/// 帮助窗口里滚动区**之外**的高度:标题栏 + 窗口上下 frame(约 46 点)、
/// 底部「关闭」行(约 40 点),再留几点的余量.
const HELP_FIXED_HEIGHT: f32 = 90.0;

pub fn render_help(app: &mut ConfigApp, ctx: &egui::Context) {
    let lang = app.lang;
    // 阈值**按语言给**,不写死一个数:英文说明比中文长得多,同一张表英文的自然宽度
    // 约 800 点、中文约 610(实测,含键位列与列间距).沿用中文那个阈值的话,
    // 640 宽的屏幕上切到英文,窗口会撑到 800 宽 —— 而它是居中锚定的,两头各切掉一大块,
    // 用户看不出自己少读了什么.
    let natural_w = match lang {
        Lang::Zh => 620.0,
        Lang::En => 820.0,
    };
    // `+ 12` 是给纵向滚动条和右缘留的余量:滚动条占的是内容宽,不留的话它会压住
    // 说明列最后一两个字.
    let layout = crate::app::dialog::layout(ctx, natural_w + 12.0, HELP_FIXED_HEIGHT);
    // 横着也塞不下时,给说明列一个宽度上限让它折行.
    //
    // `Grid` 的列宽上限**一旦有限**,egui 就切进"先量宽度再摆放"的折行模式,布局要
    // 好几帧才收敛 —— 常见宽度下平白开这个模式,帮助窗口每开一次都先抖一下.所以
    // 只在内容真的撑不下时才开.
    let grid = |id: &str| {
        let g = egui::Grid::new(id).num_columns(2).spacing([18.0, 6.0]);
        // 200 = 键位列(等宽字体,最长那条「Cmd + + / - / 0」约 150 点)加列间距.
        if layout.width < natural_w {
            g.max_col_width((layout.width - 200.0).max(100.0))
        } else {
            g
        }
    };
    egui::Window::new(t(lang, "help.title"))
        .collapsible(false)
        .resizable(false)
        // 窗口外框也要钳宽:标题栏会撑满 Resize 的可用宽度,而那个宽度来自
        // 跨会话留存的 desired_size.只 set_width 内容,窗口本身仍是旧宽,
        // 滚动条就会停在内容右缘、离窗口右缘一大截.
        .max_width(layout.outer_width())
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            // 宽度钉死:窗口和滚动区共用一个宽度,滚动条才会贴着窗口右缘.
            ui.set_width(layout.width);
            ui.vertical(|ui| {
                let cmd = if cfg!(target_os = "macos") {
                    "Cmd"
                } else {
                    "Ctrl"
                };
                // 两列 `Grid` 而不是每行一个 `horizontal`:键位长短不一(「Z」对
                // 「+ 双击路径」),横排会让右边的说明参差不齐,十几行下来没法扫.
                // 抽成 `section` + `rows` 是为了让"哪些行归哪一组"一眼可见 ——
                // 这张表是这些**没有别的说明面**的入口唯一的发现处,加一行忘一行
                // 比不写更糟.
                let section = |ui: &mut egui::Ui, title: &str| {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(title).strong());
                    ui.add_space(2.0);
                };
                let keys = |ui: &mut egui::Ui, keys: &str, desc: &str| {
                    ui.label(egui::RichText::new(keys).strong().monospace());
                    ui.label(desc);
                    ui.end_row();
                };

                // 表格本体进滚动区.高度上下限由 `dialog::layout` 按屏幕算:至少
                // `body_min_height`,最多把屏幕剩下的高度用满.
                // 横向**不收窄**(第一项 false):滚动区铺满 `set_width` 钉死的内容宽,
                // 滚动条才会落在窗口右缘;收窄到内容宽就是内缩 bug 的另一半.
                egui::ScrollArea::vertical()
                    .max_height(layout.body_max_height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        // `auto_shrink` 的第二项 true 会把外框收窄到**内容**高度,
                        // 所以最小体量得写在内容身上(`min_scrolled_height` 只在
                        // 第一帧有效,收窄那一步会把它盖掉).
                        ui.set_min_height(layout.body_min_height);
                        section(ui, t(lang, "help.section.shortcuts"));
                        grid("help_shortcuts").show(ui, |ui| {
                            keys(ui, &format!("{cmd} + Z"), t(lang, "menu.edit.undo"));
                            keys(ui, &format!("{cmd} + Shift + Z"), t(lang, "menu.edit.redo"));
                            keys(
                                ui,
                                &format!("{cmd} + Shift + R"),
                                t(lang, "menu.edit.reset_all"),
                            );
                            if app.is_manual_mode() {
                                keys(ui, &format!("{cmd} + S"), t(lang, "help.key.apply"));
                            }
                            keys(ui, &format!("{cmd} + F"), t(lang, "help.key.search"));
                            // 焦点在字段里 / 有选中文字时该键归那一处(走系统复制).
                            keys(ui, &format!("{cmd} + C"), t(lang, "help.key.copy"));
                            keys(ui, &format!("{cmd} + W"), t(lang, "help.key.close_tab"));
                            // 9 恒为最后一个,与浏览器一致 —— 多 schema(manifest)用户
                            // 不用数自己开到了第几个.
                            keys(
                                ui,
                                &format!("{cmd} + 1 … 9"),
                                t(lang, "help.key.switch_tab"),
                            );
                            // 缩放由 egui 自带(`Options::zoom_with_keyboard` 默认开),configen 侧
                            // 只有 View 菜单那三个按钮.列出来是因为键盘路径不走菜单就无从发现.
                            keys(ui, &format!("{cmd} + + / - / 0"), t(lang, "help.key.zoom"));
                            keys(ui, "?", t(lang, "help.key.help"));
                            keys(ui, "Esc", t(lang, "help.key.esc"));
                        });

                        // 没有快捷键的入口只能靠这张表被发现:右键 / 双击这些手势在界面上
                        // 不留任何痕迹(「Show in Finder」按钮就是因此被换成双击路径的).
                        // 已经在屏幕上画着的控件(菜单项、侧边栏 + 按钮、tab 上的 ×)不列 ——
                        // 那些看得见,复述一遍只会把真正需要记的东西埋掉.
                        section(ui, t(lang, "help.section.mouse"));
                        grid("help_mouse").show(ui, |ui| {
                            keys(
                                ui,
                                t(lang, "help.mouse.right_click.keys"),
                                t(lang, "help.mouse.right_click"),
                            );
                            // 确认框 / 告警是模态的(`egui::Modal`):它们挡着的时候背景点不动,
                            // 而"点外面 = 取消"这条在这类弹窗上是通用预期,列出来免得用户
                            // 专门去找那个「取消」按钮.
                            keys(
                                ui,
                                t(lang, "help.mouse.click_outside.keys"),
                                t(lang, "help.mouse.click_outside"),
                            );
                            keys(
                                ui,
                                t(lang, "help.mouse.double_click.keys"),
                                t(lang, "help.mouse.double_click"),
                            );
                            keys(
                                ui,
                                &t_fmt(lang, "help.mouse.cmd_double_click.keys", &[("cmd", cmd)]),
                                t(lang, "help.mouse.cmd_double_click"),
                            );
                            // 预览与「复制配置」是同一件事的"看一眼"与"拿走",都从菜单进.
                            // 菜单名从菜单自己的 key 取 —— 与上面那条指引同理,抄一份会漂移.
                            keys(
                                ui,
                                &format!(
                                    "{} → {}",
                                    t(lang, "menu.edit"),
                                    t(lang, "menu.edit.preview_show")
                                ),
                                t(lang, "help.mouse.preview"),
                            );
                            keys(
                                ui,
                                &format!(
                                    "{} → {}",
                                    t(lang, "menu.view"),
                                    t(lang, "menu.view.only_modified")
                                ),
                                t(lang, "help.mouse.only_modified"),
                            );
                        });

                        if !app.legacy_mode {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(t(lang, "help.sidebar_hint")).weak());
                        }

                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(t_fmt(
                                lang,
                                "help.mode",
                                &[(
                                    "mode",
                                    if app.is_manual_mode() {
                                        t(lang, "help.mode.manual")
                                    } else {
                                        t(lang, "help.mode.auto")
                                    },
                                )],
                            ))
                            .weak(),
                        );
                        ui.add_space(4.0);
                        ui.separator();
                        #[cfg(target_os = "macos")]
                        ui.label(egui::RichText::new(t(lang, "help.touchbar")).weak().small());
                    });
                // 「关闭」留在滚动区**外面**:它得永远看得见,滚到底才能找到的关闭
                // 按钮比标题栏那个 × 还难找.位置与其他两个窗口统一成右下角.
                if super::dialog::close_footer(ui, lang) {
                    app.show_help = false;
                }
            });
        });
}

/// 渲染所有 `pending_action_confirms` 弹窗.
/// 每条都弹一个独立的 `egui::Window`(多弹窗可同时存在).
/// 用户点"确认" → 调 `run_action` 并从 pending 移除;
/// 结构变化会丢值时,schema 重载先停在这里,由用户决定保留还是重置.
pub fn render_schema_reload_confirm(app: &mut ConfigApp, ctx: &egui::Context) {
    let Some(pending) = app.pending_schema_reload.first().cloned() else {
        return;
    };
    let lang = app.lang;
    let id = pending.id.clone();
    let added = pending.diff.added.len();
    let removed = pending.diff.removed.len();
    let retyped = pending.diff.retyped.len();
    let options_changed = pending.diff.options_changed.len();
    let default_changed = pending.diff.default_changed.len();
    let removed_keys = pending
        .diff
        .removed
        .iter()
        .take(8)
        .cloned()
        .collect::<Vec<_>>();
    let retyped_keys = pending
        .diff
        .retyped
        .iter()
        .take(8)
        .map(|(k, old, new)| format!("{k}: {old} → {new}"))
        .collect::<Vec<_>>();
    let mut apply_keep = false;
    let mut apply_reset = false;
    let mut cancel = false;
    egui::Modal::new(egui::Id::unique(("schema_reload_confirm", &id))).show(ctx, |ui| {
        ui.set_width(520.0);
        ui.heading(t(lang, "confirm.schema_reload.title"));
        ui.add_space(4.0);
        ui.label(t_fmt(
            lang,
            "confirm.schema_reload.summary",
            &[
                ("added", &added.to_string()),
                ("removed", &removed.to_string()),
                ("retyped", &retyped.to_string()),
                ("options", &options_changed.to_string()),
                ("defaults", &default_changed.to_string()),
            ],
        ));
        if !removed_keys.is_empty() {
            ui.add_space(4.0);
            ui.label(t(lang, "confirm.schema_reload.removed"));
            ui.label(
                egui::RichText::new(removed_keys.join(", "))
                    .monospace()
                    .small(),
            );
        }
        if !retyped_keys.is_empty() {
            ui.add_space(4.0);
            ui.label(t(lang, "confirm.schema_reload.retyped"));
            ui.label(
                egui::RichText::new(retyped_keys.join(", "))
                    .monospace()
                    .small(),
            );
        }
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(t(lang, "confirm.schema_reload.note"))
                .weak()
                .small(),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(t(lang, "confirm.schema_reload.keep")).clicked() {
                apply_keep = true;
            }
            if ui.button(t(lang, "confirm.schema_reload.reset")).clicked() {
                apply_reset = true;
            }
            if ui.button(t(lang, "common.cancel")).clicked() {
                cancel = true;
            }
        });
    });
    if apply_keep || apply_reset {
        app.apply_pending_schema_reload(apply_reset);
    } else if cancel {
        // 记下这次看到的 mtime,避免 5s 兜底轮询把同一个弹窗反复弹出来.
        // 用户仍可用「重载 schema」手动再来一次.
        if let Some(p) = app.pending_schema_reload.first().cloned()
            && let Some(s) = app.sessions.get_mut(&p.id)
        {
            s.schema_mtime = p.parsed_mtime;
        }
        app.pending_schema_reload.remove(0);
    }
}

/// 点"取消" → 直接从 pending 移除.
pub fn render_action_confirm(app: &mut ConfigApp, ctx: &egui::Context) {
    let lang = app.lang;
    if app.pending_action_confirms.is_empty() {
        return;
    }
    // 用一个不变的引用循环里只做"读 + 收集决策",之后一次性 apply 决策.
    // 避免和 run_action 的 &mut self 冲突.
    struct ConfirmView {
        index: usize,
        session_id: String,
        label: String,
        message: String,
        item_key: String,
        action_idx: usize,
        preview: Vec<String>,
    }
    let pending_snapshot: Vec<ConfirmView> = app
        .pending_action_confirms
        .iter()
        .enumerate()
        .map(|(index, p)| ConfirmView {
            index,
            session_id: p.session_id.clone(),
            label: p.action_label.clone(),
            message: p.message.clone(),
            item_key: p.item_key.clone(),
            action_idx: p.action_idx,
            preview: p.preview.clone(),
        })
        .collect();
    let mut confirmed: Vec<(String, String, usize)> = Vec::new();
    let mut cancelled: Vec<(String, String, usize)> = Vec::new();
    for ConfirmView {
        index: i,
        session_id,
        label,
        message,
        item_key,
        action_idx,
        preview,
    } in pending_snapshot
    {
        let modal =
            egui::Modal::new(egui::Id::unique(("action_confirm", &item_key, i))).show(ctx, |ui| {
                ui.set_width(420.0);
                ui.heading(t_fmt(lang, "confirm.action.title", &[("label", &label)]));
                ui.add_space(4.0);
                ui.label(egui::RichText::new(&message).color(err_color(ui)));
                if !preview.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(t(lang, "confirm.action.preview"))
                            .weak()
                            .small(),
                    );
                    for line in &preview {
                        ui.label(egui::RichText::new(line).monospace().small());
                    }
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(t(lang, "confirm.action.note"))
                        .weak()
                        .small(),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(t(lang, "confirm.action.ok")).clicked() {
                        // 找到原 entry 的 (item_key, action_idx)
                        if let Some(p) = app.pending_action_confirms.get(i) {
                            confirmed.push((
                                p.session_id.clone(),
                                p.item_key.clone(),
                                p.action_idx,
                            ));
                        }
                    }
                    if ui.button(t(lang, "common.cancel")).clicked() {
                        if let Some(p) = app.pending_action_confirms.get(i) {
                            cancelled.push((
                                p.session_id.clone(),
                                p.item_key.clone(),
                                p.action_idx,
                            ));
                        }
                        ui.close();
                    }
                });
            });
        // 点 backdrop(弹窗外)与 Esc 都视作取消 —— 与原来的窗口 × 同一条语义.
        if modal.should_close() {
            cancelled.push((session_id, item_key, action_idx));
        }
    }
    // 用 (session, key, action) 身份移除,不再用快照下标:先确认一条会让
    // 后面的 index 整体前移,原来"按 index 倒序删"会把取消错位成另一条.
    app.pending_action_confirms.retain(|p| {
        !cancelled.iter().any(|(sid, key, idx)| {
            p.session_id == *sid && p.item_key == *key && p.action_idx == *idx
        })
    });
    for (session_id, item_key, action_idx) in confirmed {
        // 先移除 entry,避免 action 内 toast 期间模态又触发新的确认.
        app.pending_action_confirms.retain(|p| {
            !(p.session_id == session_id && p.item_key == item_key && p.action_idx == action_idx)
        });
        app.run_action_for(&session_id, &item_key, action_idx);
    }
}

/// ROUND-3a UX-1:`pending_schema_removals` 里的每个 id 弹一个二次确认弹窗.
/// 提示用户"该 schema 有未保存编辑,确认移除会丢弃本地输入".
/// 确认 → `confirm_remove_schema_from_manifest` 真正写盘;取消或关窗 → 仅出队.
pub fn render_remove_schema_confirm(app: &mut ConfigApp, ctx: &egui::Context) {
    let lang = app.lang;
    if app.pending_schema_removals.is_empty() {
        return;
    }
    // 提前 snapshot:每条 id 渲染时需要决定 confirm/cancel,统一最后 apply.
    let snapshot: Vec<(String, String)> = app
        .pending_schema_removals
        .iter()
        .map(|id| {
            let name = app
                .manifest
                .schemas
                .iter()
                .find(|e| &e.id == id)
                .map(|e| e.name.clone())
                .unwrap_or_else(|| id.clone());
            (id.clone(), name)
        })
        .collect();
    let mut confirmed: Vec<String> = Vec::new();
    let mut cancelled: Vec<String> = Vec::new();
    for (id, name) in snapshot {
        let modal = egui::Modal::new(egui::Id::unique(("remove_schema", &id))).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.heading(t_fmt(
                lang,
                "confirm.remove_schema.title",
                &[("name", &name)],
            ));
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(t_fmt(
                    lang,
                    "confirm.remove_schema.body",
                    &[("name", &name)],
                ))
                .color(err_color(ui)),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(t(lang, "confirm.remove_schema.note"))
                    .weak()
                    .small(),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(t(lang, "confirm.remove_schema.ok")).clicked() {
                    confirmed.push(id.clone());
                }
                if ui.button(t(lang, "common.cancel")).clicked() {
                    ui.close();
                }
            });
        });
        // 点 backdrop / Esc 都视作取消 —— 与原来的窗口 × 同一条语义.
        if modal.should_close() {
            cancelled.push(id.clone());
        }
    }
    // 先处理确认(真正写盘),再处理取消 —— 一律**按 id**,理由见
    // [`ConfigApp::apply_remove_decisions`]:`confirm_*` 会让队列变短,弹窗快照里
    // 的下标届时已经错位,`[A, B]` 里确认 A、取消 B 就会什么都删不掉.
    cancelled.sort();
    cancelled.dedup();
    app.apply_remove_decisions(&confirmed, &cancelled);
}

/// 关窗确认:有未保存的修改时,关闭前问一次.
///
/// 走到这里说明 auto 模式的尾巴已经由 `ConfigApp::handle_close_request` 同步落盘了;
/// 剩下的是 manual 模式没 Apply 的修改,或最近一次写盘失败留下的数据 —— 都不能
/// 替用户决定丢不丢.
pub fn render_close_confirm(app: &mut ConfigApp, ctx: &egui::Context) {
    let lang = app.lang;
    if !app.pending_close_confirm {
        return;
    }
    let count = app
        .sessions
        .values()
        .filter(|s| s.has_unsaved_changes() || s.last_save_error.is_some())
        .count();
    let manual = app.is_manual_mode();

    let mut discard = false;
    let modal = egui::Modal::new(egui::Id::unique("close_confirm")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.heading(t(lang, "confirm.close.title"));
        ui.add_space(4.0);
        ui.label(t_fmt(
            lang,
            "confirm.close.body",
            &[("count", &count.to_string())],
        ));
        if manual {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(t(lang, "confirm.close_tab.manual_note")).weak());
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button(t(lang, "common.back")).clicked() {
                ui.close();
            }
            if ui.button(t(lang, "confirm.close.discard")).clicked() {
                discard = true;
            }
        });
    });

    if discard {
        app.pending_close_confirm = false;
        // 置位后 handle_close_request 会直接放行 —— 否则我们刚发出的 Close 命令
        // 会在下一帧又被自己取消掉.
        app.close_confirmed = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    } else if modal.should_close() {
        // 返回按钮 / Esc / 点弹窗外,三条都是"不退出".
        app.pending_close_confirm = false;
    }
}

/// 关单个 tab 的确认:这个 tab 还有没落盘的改动.
///
/// 「应用并关闭」是这里最常用的那一个 —— manual 模式下没有它,用户只能"返回 → 点
/// Apply → 再关一次".写盘失败时**不关**:失败会留在弹窗后面(红了的状态栏 + toast),
/// 用户还能改走「丢弃并关闭」.
pub fn render_close_tab_confirm(app: &mut ConfigApp, ctx: &egui::Context) {
    let lang = app.lang;
    let Some(id) = app.pending_close_tab_confirm.clone() else {
        return;
    };
    // tab 可能已经被别的路径关掉了(manifest 移除 schema / 一记 `Cmd+Q` 之外的路),
    // 那就没什么可确认的.
    if !app.open_tabs.contains(&id) {
        app.pending_close_tab_confirm = None;
        return;
    }
    // tab 名取 manifest 里的名字,拿不到就退回 id —— 弹窗不能空着标题.
    let name = app
        .manifest
        .find(&id)
        .map(|e| e.name.clone())
        .unwrap_or_else(|| id.clone());
    let has_error = app
        .sessions
        .get(&id)
        .is_some_and(|s| s.last_save_error.is_some());

    let mut apply_and_close = false;
    let mut discard_and_close = false;
    let modal = egui::Modal::new(egui::Id::unique("close_tab_confirm")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.heading(t(lang, "confirm.close_tab.title"));
        ui.add_space(4.0);
        ui.label(t_fmt(lang, "confirm.close_tab.body", &[("name", &name)]));
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(if has_error {
                t(lang, "confirm.close_tab.error_note")
            } else {
                t(lang, "confirm.close_tab.manual_note")
            })
            .weak(),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button(t(lang, "common.back")).clicked() {
                ui.close();
            }
            if ui.button(t(lang, "confirm.close_tab.ok")).clicked() {
                apply_and_close = true;
            }
            if ui.button(t(lang, "confirm.close_tab.discard")).clicked() {
                discard_and_close = true;
            }
        });
    });

    if apply_and_close {
        enum ApplyOutcome {
            SessionGone,
            NoOutput,
            Ok,
            Failed(String),
        }
        // 「应用并关闭」不能只看 `last_save_error`:`do_write` 在没有 output 路径时
        // 会 `clear_all_dirty()` 后返回 `NoPath`,error 仍是 None —— 于是"应用"
        // 变成了静默丢弃.先判有没有可写目标,与 Cmd+S / Apply 两条路一致.
        let outcome = match app.sessions.get_mut(&id) {
            None => ApplyOutcome::SessionGone,
            Some(s) if s.output_path.is_none() => ApplyOutcome::NoOutput,
            Some(s) => {
                s.force_flush_now(app.lang);
                match s.last_save_error.clone() {
                    None => ApplyOutcome::Ok,
                    Some(e) => ApplyOutcome::Failed(e),
                }
            }
        };
        match outcome {
            ApplyOutcome::SessionGone => {
                app.pending_close_tab_confirm = None;
                app.close_tab(&id);
            }
            ApplyOutcome::NoOutput => {
                // 弹窗留着:用户还能选「丢弃并关闭」或先设置 output.
                notifications::show_toast_error(app, t(lang, "toast.no_output"));
            }
            ApplyOutcome::Ok => {
                app.pending_close_tab_confirm = None;
                app.close_tab(&id);
            }
            ApplyOutcome::Failed(e) => {
                let msg = t_fmt(lang, "toast.save_failed", &[("err", &e)]);
                notifications::show_toast_error(app, msg)
            }
        }
    } else if discard_and_close {
        app.pending_close_tab_confirm = None;
        app.close_tab(&id);
    } else if modal.should_close() {
        // 返回 / Esc / 点弹窗外,三条都是"不关".
        app.pending_close_tab_confirm = None;
    }
}

/// 「重置全部为默认」的确认.
///
/// 文案要把三个后果都说清:改回默认值、撤销栈清空、auto 模式立刻落盘 —— 因为
/// 确认之后没有任何回头路(撤销栈正是被这一步清掉的).
pub fn render_reset_all_confirm(app: &mut ConfigApp, ctx: &egui::Context) {
    let lang = app.lang;
    if !app.pending_reset_all_confirm {
        return;
    }
    let count = app
        .active_or_legacy_session()
        .map(|s| {
            s.schema
                .all_items()
                .into_iter()
                .filter(|i| !crate::ui::is_at_default(&s.state, i))
                .count()
        })
        .unwrap_or(0);
    // 只有 auto 模式才需要提醒"立刻写盘":manual 模式重置后什么都不会落盘.
    let auto_target = app.active_or_legacy_session().and_then(|s| {
        (!s.is_manual_mode())
            .then(|| s.output_path.clone())
            .flatten()
    });

    let mut confirm = false;
    let modal = egui::Modal::new(egui::Id::unique("reset_all_confirm")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.heading(t(lang, "confirm.reset.title"));
        ui.add_space(4.0);
        ui.label(t_fmt(
            lang,
            "confirm.reset.body",
            &[("count", &count.to_string())],
        ));
        if let Some(p) = &auto_target {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(t_fmt(
                    lang,
                    "confirm.reset.auto_note",
                    &[("path", &p.display().to_string())],
                ))
                .color(err_color(ui)),
            );
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button(t(lang, "common.back")).clicked() {
                ui.close();
            }
            if ui.button(t(lang, "confirm.reset.ok")).clicked() {
                confirm = true;
            }
        });
    });

    if confirm {
        app.confirm_reset_all();
    } else if modal.should_close() {
        app.pending_reset_all_confirm = false;
    }
}

/// 「从磁盘重载」在本地有未保存修改时的二次确认.
///
/// 与 reset-all 同级:接受外部改动会 reseed state 并清空撤销栈,一次误触
/// 就把用户正在编辑的内容换成磁盘上的旧值.
pub fn render_reload_confirm(app: &mut ConfigApp, ctx: &egui::Context) {
    let lang = app.lang;
    let Some(id) = app.pending_reload_confirm.clone() else {
        return;
    };
    // pending 可能已经被 accept / 自动 flush / 关 tab 消化掉.
    if !app.pending_external_changes.contains_key(&id) {
        app.pending_reload_confirm = None;
        return;
    }
    let name = app
        .sessions
        .get(&id)
        .and_then(|s| s.manifest_title.as_deref().or(s.schema.title.as_deref()))
        .map(str::to_string)
        .unwrap_or_else(|| id.clone());

    let mut accept = false;
    let mut keep = false;
    let modal = egui::Modal::new(egui::Id::unique("reload_confirm")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(t(lang, "confirm.reload.title"));
        ui.add_space(4.0);
        ui.label(t_fmt(lang, "confirm.reload.body", &[("name", &name)]));
        ui.add_space(6.0);
        ui.label(egui::RichText::new(t(lang, "confirm.reload.note")).weak());
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button(t(lang, "confirm.reload.cancel")).clicked() {
                ui.close();
            }
            if ui.button(t(lang, "status.keep_mine")).clicked() {
                keep = true;
            }
            if ui.button(t(lang, "confirm.reload.ok")).clicked() {
                accept = true;
            }
        });
    });

    if accept {
        app.pending_reload_confirm = None;
        app.accept_external_output_for(&id);
    } else if keep {
        app.pending_reload_confirm = None;
        app.keep_local_edits_for(&id);
    } else if modal.should_close() {
        app.pending_reload_confirm = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_frame::RunUiHeadless;
    use crate::app::test_support::rendered_texts;

    /// NotFound 的指引不能说「修复文件」—— 那时根本没有文件可修,
    /// 照搬其余种类的文案会给出一个用户做不到的指引.
    #[test]
    fn not_found_footer_does_not_ask_user_to_fix_a_file() {
        let footer = warning_footer(SchemaLoadWarningKind::NotFound, Lang::Zh);
        assert!(
            !footer.contains("修复文件"),
            "NotFound 没有文件可修,文案必须换一套,实际:{footer}"
        );
        for hint in [
            "configen init",
            "https://github.com/llqlss/configen/blob/main/examples/schema.example.json",
            "https://github.com/llqlss/configen/blob/main/docs/schema.md",
            "~/configen/schema.json",
        ] {
            assert!(
                footer.contains(hint),
                "NotFound 指引缺少可执行下一步 {hint}:{footer}"
            );
        }
    }

    /// 其余种类的告警都是「文件读到了但有问题」,指引要保留重载入口.
    #[test]
    fn broken_file_footers_still_point_at_reload() {
        for kind in [
            SchemaLoadWarningKind::Parse,
            SchemaLoadWarningKind::Read,
            SchemaLoadWarningKind::PathConflict,
            SchemaLoadWarningKind::FormatPathMismatch,
        ] {
            assert!(
                warning_footer(kind, Lang::Zh).contains("重载 schema"),
                "{kind:?} 的指引丢了重载入口"
            );
        }
    }

    /// `DuplicateGroupKey` 是「同一个坑的第二遍」:它也是加载**成功之后**的修正告警,
    /// 说「已使用内置默认 schema 继续运行」会把用户引去查一个根本不存在的问题
    /// —— 和 `NotFound` 那次一模一样.
    #[test]
    fn duplicate_group_key_footer_does_not_claim_a_fallback() {
        let footer = warning_footer(SchemaLoadWarningKind::DuplicateGroupKey, Lang::Zh);
        assert!(
            !footer.contains("内置默认"),
            "分组重名不改用内置 schema,文案照搬会误导,实际:{footer}"
        );
        assert!(
            footer.contains("改名"),
            "文案得说清处置方式(自动改名),实际:{footer}"
        );
    }

    #[test]
    fn every_kind_has_a_title() {
        for kind in [
            SchemaLoadWarningKind::Parse,
            SchemaLoadWarningKind::Read,
            SchemaLoadWarningKind::PathConflict,
            SchemaLoadWarningKind::FormatPathMismatch,
            SchemaLoadWarningKind::DuplicateGroupKey,
            SchemaLoadWarningKind::NotFound,
        ] {
            assert!(!warning_title(kind, Lang::Zh).is_empty());
        }
    }

    /// schema 告警弹窗真的把标题/正文/指引三段都画出来.
    ///
    /// 上面几条测的是 [`warning_title`] / [`warning_footer`] 这两个**纯函数** ——
    /// 它们对了,只说明文案写对了;`render_schema_warning` 里少 `ui.label` 一句、
    /// 或者整个函数没接到 `main_loop` 上,屏幕上照样什么都没有,而纯函数测试全绿.
    ///
    /// 这条是用户最容易撞上的那种失败:schema 写坏了,启动后该看到一句"错在哪/
    /// 怎么办",结果静悄悄用内置 schema 跑起来了 —— 他改的是自己的文件,看到的却是
    /// 示例配置,越改越糊涂.
    #[test]
    fn the_schema_warning_window_paints_all_three_parts() {
        use crate::app::test_support::{paint_two_frames, shows};

        let mut app = schema_warning_app();
        let (texts, _) = paint_two_frames(|ctx| render_schema_warning(&mut app, ctx));

        assert!(
            shows(
                &texts,
                warning_title(SchemaLoadWarningKind::NotFound, Lang::Zh)
            ),
            "标题没画出来:{texts:?}"
        );
        assert!(
            shows(&texts, "三个候选目录里都没有 schema.json"),
            "detail 没画出来 —— 用户看不到具体错在哪:{texts:?}"
        );
        assert!(
            shows(&texts, "已有配置: 运行 configen init"),
            "底部指引没画出来 —— 用户不知道下一步做什么:{texts:?}"
        );
    }

    /// 切到英文之后,告警弹窗的标题与底部指引都是英文.
    ///
    /// 与上一条配对:那条只证明"中文下画对了" —— 一个把 `lang` 参数丢在地上、永远读
    /// 中文表的实现照样全绿.这条钉的是另一半.
    ///
    /// 正文(`detail`)不参与断言:它是从 schema 文件里读来的**数据**,不是界面文案,
    /// 中文环境下写的中文 detail 就该原样显示.
    #[test]
    fn the_schema_warning_window_speaks_english_when_asked_to() {
        use crate::app::test_support::{paint_two_frames, shows};

        let mut app = schema_warning_app();
        app.lang = Lang::En;
        let (texts, _) = paint_two_frames(|ctx| render_schema_warning(&mut app, ctx));

        let title_en = warning_title(SchemaLoadWarningKind::NotFound, Lang::En);
        assert!(shows(&texts, title_en), "标题没跟着切:{texts:?}");
        assert!(
            !shows(
                &texts,
                warning_title(SchemaLoadWarningKind::NotFound, Lang::Zh)
            ),
            "英文界面里画了中文标题:{texts:?}"
        );
        assert!(
            shows(&texts, "built-in example schema"),
            "底部指引没跟着切:{texts:?}"
        );
    }

    /// **英文**的两条告警弹窗也塞得进矮屏幕.
    ///
    /// 与帮助窗口那条同源:英文比中文长,而这两条弹窗的底部指引是**多行**的(中文两行,
    /// 英文两行但每行长得多).宽度固定在 420 点,长出来的部分只能往高度走 —— 而它居中
    /// 锚定,高出屏幕的部分上下两头一起被切,切的正是底部那句"下一步做什么".
    ///
    /// 屏高取 500:比项目里那份 manifest 的默认窗口高度还矮一点,属于"用户真的会碰到".
    #[test]
    fn the_english_warning_modals_fit_a_short_screen() {
        use crate::app::test_support::paint_settled_on;

        // 两条 `warn.footer.*` 都是多行的那两种告警.
        for kind in [
            SchemaLoadWarningKind::NotFound,
            SchemaLoadWarningKind::Parse,
            SchemaLoadWarningKind::Read,
        ] {
            for screen in [[640.0, 500.0], [1200.0, 400.0]] {
                let mut app = schema_warning_app();
                app.lang = Lang::En;
                app.sessions
                    .get_mut("s")
                    .expect("上面刚插进去的")
                    .schema_load_warning
                    .as_mut()
                    .expect("fixture 里挂着告警")
                    .kind = kind;

                let (_, rect) =
                    paint_settled_on(screen, |ctx| render_schema_warning(&mut app, ctx));
                let rect = rect.expect("屏幕正中探不到告警弹窗");
                // 别只满足"塞得下":塌成一条也算塞得下.
                assert!(
                    rect.height() > 100.0,
                    "英文 {kind:?} 告警弹窗只剩 {:.0} 点高,内容没画出来",
                    rect.height()
                );
                assert!(
                    rect.height() <= screen[1] && rect.width() <= screen[0],
                    "英文 {:?} 告警弹窗 {:.0}×{:.0} 塞不进 {:.0}×{:.0} 的屏幕",
                    kind,
                    rect.width(),
                    rect.height(),
                    screen[0],
                    screen[1]
                );
            }
        }

        // manifest 那条没有多行指引,但它与上面两条共用同一套弹窗骨架 —— 顺手一起量.
        let mut app = schema_warning_app();
        app.lang = Lang::En;
        app.manifest_warning = Some(crate::schema::ManifestError::Parse {
            path: std::path::PathBuf::from("/tmp/manifest.json"),
            detail: "bad json".into(),
        });
        let (_, rect) =
            paint_settled_on([640.0, 500.0], |ctx| render_manifest_warning(&mut app, ctx));
        let rect = rect.expect("屏幕正中探不到 manifest 告警弹窗");
        assert!(
            rect.height() > 100.0,
            "英文 manifest 告警弹窗只剩 {:.0} 点高,内容没画出来",
            rect.height()
        );
        assert!(
            rect.height() <= 500.0 && rect.width() <= 640.0,
            "英文 manifest 告警弹窗 {:.0}×{:.0} 塞不进 640×500 的屏幕",
            rect.width(),
            rect.height()
        );
    }

    /// 帮助窗口在英文下整张表都是英文.
    ///
    /// 这张表是快捷键**唯一**的发现入口,而它的文案量在本次改动里最大.漏接一行的
    /// 形态是那一行原样画出 key(`t()` 查不到就返回 key),用户分不清那是漏翻还是
    /// 某个功能名 —— 所以最后那条断言专门找 `help.` 开头的残字.
    ///
    /// **不用 `paint_two_frames`**:这张表是 ScrollArea 套两个 Grid,egui 要好几帧
    /// 才把高度收敛(`render_help` 自己的注释里写着这件事),两帧下尾部几行还没排出来.
    /// 那是多画一帧就自愈的正常 egui 行为,不是缺陷 —— 但断言它就得先让它排完.
    #[test]
    fn the_help_window_speaks_english_when_asked_to() {
        let mut app = lint_window_tests::app_with(crate::io::SchemaSource::Builtin);
        app.lang = Lang::En;

        let ctx = egui::Context::default();
        let render = |t: f64| egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1200.0, 2400.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui_headless(render(1.0), |ui| render_help(&mut app, ui.ctx()));
        for i in 1..6 {
            out = ctx.run_ui_headless(render(1.0 + i as f64 * 0.1), |ui| {
                render_help(&mut app, ui.ctx())
            });
        }
        let texts = crate::app::test_support::rendered_texts(&out.shapes);

        for needle in [
            "Keyboard Shortcuts",
            "Mouse & Menus",
            "Undo",
            "Reset All to Defaults",
            "Reveal in the file manager",
            "Current mode:",
            "Close",
        ] {
            assert!(
                crate::app::test_support::shows(&texts, needle),
                "英文帮助里缺 {needle:?}:{texts:?}"
            );
        }
        assert!(
            !texts.iter().any(|s| s.starts_with("help.")),
            "帮助里画出了没接上的 key:{texts:?}"
        );
    }

    /// 弹窗里挂着 `NotFound` 告警的 app.
    fn schema_warning_app() -> ConfigApp {
        let mut app = lint_window_tests::app_with(crate::io::SchemaSource::Builtin);
        let target = app.sessions.get_mut("s").expect("上面刚插进去的");
        target.schema_load_warning = Some(crate::schema::SchemaLoadWarning {
            kind: SchemaLoadWarningKind::NotFound,
            path: None,
            detail: crate::schema::WarningDetail::Raw(
                "三个候选目录里都没有 schema.json".to_string(),
            ),
        });
        app
    }

    /// 点 OK 之后告警**真的被清掉**,下次启动不再弹.
    ///
    /// `dismiss` 那条支路是"弹窗能不能关掉"的全部实现:按钮画出来、点了没反应的话,
    /// 这个弹窗会一直压在界面上挡住所有操作 —— 而纯文本断言完全看不出来(OK 那两个字
    /// 照样画着).
    ///
    /// 点击注入走的是 `tests/ui_test.rs` 里那套:`PointerMoved` + 按下 + 抬起,
    /// 三件事在同一帧里.坐标从**上一帧画出来的 OK 文字外接矩形**取,不写死 ——
    /// 窗口宽度随文案变,写死的坐标下文案一改就点到别处去了.
    #[test]
    fn clicking_ok_dismisses_the_schema_warning() {
        use crate::app::test_support::{center_of_label, rendered_text_rects};

        let ctx = egui::Context::default();
        let mut app = schema_warning_app();
        let input = |t: f64, events: Vec<egui::Event>| egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1200.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        let paint = |app: &mut ConfigApp, ui: &mut egui::Ui| render_schema_warning(app, ui.ctx());

        // 两帧:第一帧量尺寸,第二帧才把内容摆进去.
        let _ = ctx.run_ui_headless(input(1.0, vec![]), |ui| paint(&mut app, ui));
        let out = ctx.run_ui_headless(input(1.1, vec![]), |ui| paint(&mut app, ui));
        let at = center_of_label(&rendered_text_rects(&out.shapes), "OK")
            .expect("上一帧里没找到 OK 按钮 —— 没法点它");

        let btn = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let _ = ctx.run_ui_headless(
            input(
                1.2,
                vec![egui::Event::PointerMoved(at), btn(true), btn(false)],
            ),
            |ui| paint(&mut app, ui),
        );

        assert!(
            app.sessions
                .get("s")
                .expect("session 还在")
                .schema_load_warning
                .is_none(),
            "点了 OK 告警没被清掉 —— 这个弹窗关不掉了"
        );
    }

    /// manifest 告警弹窗**按致命与否选标题**.
    ///
    /// `DuplicateId` 是"加载成功之后的修正",manifest 照常生效.这个三元表达式翻错,
    /// 一个只是被自动改了 id 的用户会看到「manifest 加载失败 / 已回退到单 schema 模式」
    /// —— 那会把他引去查一个根本不存在的问题(代码注释里记着这个坑踩过第二遍).
    /// 两边都要断言,只断言一边的话把三元反过来仍然绿.
    #[test]
    fn the_manifest_warning_window_picks_its_title_by_fatality() {
        use crate::app::test_support::{paint_two_frames, shows};

        let paint = |w: crate::schema::ManifestError| {
            let mut app = ConfigApp::new_for_test();
            app.manifest_warning = Some(w);
            paint_two_frames(|ctx| render_manifest_warning(&mut app, ctx)).0
        };

        let fatal = paint(crate::schema::ManifestError::Parse {
            path: std::path::PathBuf::from("/tmp/manifest.toml"),
            detail: "expected `=`".to_string(),
        });
        assert!(shows(&fatal, "manifest 加载失败"), "{fatal:?}");
        assert!(
            shows(&fatal, "已回退到单 schema 模式"),
            "fatal 的告警不说清已经回退,用户会以为改的那份还在生效:{fatal:?}"
        );

        let benign = paint(crate::schema::ManifestError::DuplicateId {
            path: std::path::PathBuf::from("/tmp/manifest.toml"),
            id: "a".to_string(),
            renamed_to: "a-2".to_string(),
            extra: 0,
        });
        assert!(shows(&benign, "manifest 已自动修正"), "{benign:?}");
        assert!(
            !shows(&benign, "加载失败") && !shows(&benign, "已回退"),
            "重复 id 只是改了名,manifest 照常生效 —— 说成加载失败是误导:{benign:?}"
        );
    }

    /// 帮助弹窗里那几行快捷键**真的渲染出来了** —— 比在源码里 `contains` 强一层.
    ///
    /// `Cmd+C` 是 v0.15.0 的头条功能,落地时漏了进这张表;缩放是 egui 自带、界面上
    /// 直到现在才有入口.这两条都属于"功能在、但没人告诉用户"的缺陷,而帮助弹窗是
    /// 快捷键唯一的说明面.
    ///
    /// **这是抽查,不是清单核对** —— "漏列一行"是没法机械检出的(没有哪份数据能告诉你
    /// 该有几行).这里只钉住历史上真漏过的那几项,再加新行时同步补一条断言.
    #[test]
    fn help_window_lists_copy_and_zoom_shortcuts() {
        let ctx = egui::Context::default();
        let mut app = crate::app::ConfigApp::new_for_test();
        app.show_help = true;
        // 推三帧再收:`egui::Window` 是 Area,首帧还在定位 / 定尺寸,画不出东西.
        for _ in 0..2 {
            let _ = ctx.run_ui_headless(egui::RawInput::default(), |_ui| {
                render_help(&mut app, &ctx);
            });
        }
        let out = ctx.run_ui_headless(egui::RawInput::default(), |_ui| {
            render_help(&mut app, &ctx);
        });
        let texts = rendered_texts(&out.shapes);
        let joined = texts.join("\n");
        assert!(
            joined.contains("复制当前配置"),
            "帮助里没有 Cmd+C:\n{joined}"
        );
        assert!(joined.contains("重置界面缩放"), "帮助里没有缩放:\n{joined}");
        assert!(
            joined.contains("关闭当前 tab"),
            "帮助里没有 Cmd+W —— 它没有任何菜单入口:\n{joined}"
        );
        assert!(
            joined.contains("预览生成结果"),
            "帮助里没有生成结果预览 —— 菜单项没有快捷键,不列等于无从发现:\n{joined}"
        );
        // 分组表头也是内容的一部分:整张表塌成一组时,"哪些是没有快捷键的入口"
        // 就不再看得出来,而那正是这一组存在的理由.
        assert!(
            joined.contains("鼠标与菜单"),
            "帮助里没有「鼠标与菜单」这一组:\n{joined}"
        );
    }

    // ---- P2:决策弹窗改用 `egui::Modal` 之后的两条新语义 ----

    /// 一条待确认 action 的 app(弹窗内容由 `render_action_confirm` 画).
    fn action_confirm_app() -> ConfigApp {
        let mut app = ConfigApp::new_for_test();
        app.pending_action_confirms
            .push(crate::app::PendingActionConfirm {
                session_id: crate::app::LEGACY_SCHEMA_ID.into(),
                item_key: "k".into(),
                action_idx: 0,
                message: "即将执行 commands".into(),
                action_label: "上传".into(),
                preview: Vec::new(),
            });
        app
    }

    /// 一帧:背景画一个按钮,再画 action 确认弹窗.返回这一帧画出来的东西.
    ///
    /// 屏幕尺寸显式给全 `input`,不靠默认值 —— 弹窗居中,背景按钮在左上角,
    /// 两者的位置关系正是这条测试要用的东西.
    fn paint_with_background(
        ctx: &egui::Context,
        app: &mut ConfigApp,
        clicks: &mut u32,
        time: f64,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            time: Some(time),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1200.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run_ui_headless(input, |ui| {
            if ui.button("后台按钮").clicked() {
                *clicks += 1;
            }
            render_action_confirm(app, ui.ctx());
        })
    }

    /// 弹窗挡着的时候,它**后面**的界面点不动 —— 这正是这批弹窗从 `egui::Window`
    /// 换成 `egui::Modal` 的全部理由(`Window` 没有 backdrop,官方文档原话是
    /// "with a backdrop that blocks input to the rest of the UI").
    ///
    /// **两次点击是故意的**:只断言"有弹窗时点不动"的话,坐标算错、按钮根本没画出来、
    /// 事件注入失灵,三种坏法都会让它变绿.所以先证明"没弹窗时这一下确实点到了",
    /// 再加弹窗看它被挡住.
    #[test]
    fn the_backdrop_blocks_clicks_on_the_ui_behind_it() {
        use crate::app::test_support::{center_of_label, rendered_text_rects};

        let ctx = egui::Context::default();
        let click_at = |at: egui::Pos2| {
            let btn = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            vec![egui::Event::PointerMoved(at), btn(true), btn(false)]
        };

        let mut app = action_confirm_app();
        let mut clicks = 0u32;

        // A:先把弹窗收起来,确认这一下点得到.
        app.pending_action_confirms.clear();
        let _ = paint_with_background(&ctx, &mut app, &mut clicks, 1.0, vec![]);
        let out = paint_with_background(&ctx, &mut app, &mut clicks, 1.1, vec![]);
        let at = center_of_label(&rendered_text_rects(&out.shapes), "后台按钮")
            .expect("上一帧里没找到后台按钮 —— 没法点它");
        let _ = paint_with_background(&ctx, &mut app, &mut clicks, 1.2, click_at(at));
        assert_eq!(
            clicks, 1,
            "没弹窗时这一下都没点到,注入本身就不成立 —— 下面的断言没意义"
        );

        // B:同样的位置,这次弹窗开着.
        app.pending_action_confirms
            .push(crate::app::PendingActionConfirm {
                session_id: crate::app::LEGACY_SCHEMA_ID.into(),
                item_key: "k".into(),
                action_idx: 0,
                message: "即将执行 commands".into(),
                action_label: "上传".into(),
                preview: Vec::new(),
            });
        let _ = paint_with_background(&ctx, &mut app, &mut clicks, 2.0, vec![]);
        let _ = paint_with_background(&ctx, &mut app, &mut clicks, 2.1, vec![]);
        let _ = paint_with_background(&ctx, &mut app, &mut clicks, 2.2, click_at(at));
        assert_eq!(
            clicks, 1,
            "弹窗开着,背景按钮还是被点到了 —— backdrop 没挡住输入"
        );
        // 点弹窗外那一下按"取消"算(`ModalResponse::should_close`),与原来的窗口 × 同义.
        assert!(
            app.pending_action_confirms.is_empty(),
            "点弹窗外应当取消这条待确认 action"
        );
    }

    /// Esc 取消 action 确认框 —— 它以前**不在**那条 Esc 梯子上,弹着按 Esc 毫无反应.
    #[test]
    fn escape_cancels_the_action_confirm() {
        let ctx = egui::Context::default();
        let mut app = action_confirm_app();
        let mut clicks = 0u32;

        // 两帧铺底:`Modal` 的 topmost 判定读的是**上一帧**登记的 layer.
        let _ = paint_with_background(&ctx, &mut app, &mut clicks, 1.0, vec![]);
        let _ = paint_with_background(&ctx, &mut app, &mut clicks, 1.1, vec![]);
        assert_eq!(app.pending_action_confirms.len(), 1, "铺底阶段不该动它");

        let esc = vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }];
        let _ = paint_with_background(&ctx, &mut app, &mut clicks, 1.2, esc);

        assert!(
            app.pending_action_confirms.is_empty(),
            "Esc 没取消确认框 —— 这条以前就不在梯子上,换 Modal 之后必须能关"
        );
    }

    /// 弹窗开着时,Esc **不能**再漏给梯子上排在它后面的那一层.
    ///
    /// `keyboard::handle_keyboard_input` 跑在渲染之前,而 `ModalResponse::should_close`
    /// 靠 `consume_key` 拿 Esc —— 让路没做对的话,一次按键会关掉两个东西:
    /// 确认框没了,后台的搜索条也一起被收掉(字段凭空消失,用户找不到恢复的入口).
    #[test]
    fn escape_does_not_leak_past_an_open_modal() {
        use crate::app::keyboard;

        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        app.pending_close_confirm = true;
        app.search_query = Some("k".into());

        let paint = |app: &mut ConfigApp, time: f64, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let _ = ctx.run_ui_headless(input, |ui| {
                keyboard::handle_keyboard_input(app, ui.ctx());
                render_close_confirm(app, ui.ctx());
            });
        };

        paint(&mut app, 1.0, vec![]);
        paint(&mut app, 1.1, vec![]);
        paint(
            &mut app,
            1.2,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );

        assert!(!app.pending_close_confirm, "Esc 没关掉关窗确认框");
        assert!(
            app.search_query.is_some(),
            "Esc 越过弹窗把后台的搜索条也收掉了 —— 一次按键关掉了两个东西"
        );
    }

    // ---- 两个新确认弹窗的按钮接线 ----
    //
    // 关 tab / 重置全部的**决策**在 tests/close_guard_test.rs 里;这里钉的是另一半 ——
    // 弹窗上那几个按钮按下去之后,到底有没有走到那段决策.按钮是手写的
    // `if ui.button(..).clicked()`,把「应用并关闭」接成「丢弃并关闭」之类的错,光看
    // 渲染出来的文字一个字都不会变.

    /// 点弹窗里那个叫 `label` 的按钮(注入点击那套在 `test_support::click_label`).
    fn click_modal_button(
        app: &mut ConfigApp,
        label: &str,
        render: fn(&mut ConfigApp, &egui::Context),
    ) {
        let _ = crate::app::test_support::click_label(|ctx| render(app, ctx), label);
    }

    /// 内置 schema(legacy session)改成「一个 tab 有未落盘改动、另有一个 ghost tab」.
    /// 关了前一个之后还得有落脚点,不然 `close_tab` 走的是退出那条路.
    fn app_with_pending_close_tab() -> (ConfigApp, String) {
        let mut app = ConfigApp::new_for_test();
        app.legacy_mode = false; // legacy 模式里 `close_tab` 是空实现
        let id = crate::app::LEGACY_SCHEMA_ID.to_string();
        {
            let s = app.sessions.get_mut(&id).expect("内置 schema 的 session");
            s.state.set("enable_logging", serde_json::json!(false));
            s.mark_dirty();
        }
        app.open_tabs.insert(id.clone());
        app.open_tabs.insert("ghost".into());
        app.active = Some(id.clone());
        app.pending_close_tab_confirm = Some(id.clone());
        (app, id)
    }

    #[test]
    fn close_tab_confirms_discard_and_close_button() {
        let (mut app, id) = app_with_pending_close_tab();

        click_modal_button(&mut app, "丢弃并关闭", render_close_tab_confirm);

        assert!(app.pending_close_tab_confirm.is_none(), "确认框该收了");
        assert!(
            !app.open_tabs.contains(&id) && !app.sessions.contains_key(&id),
            "点了「丢弃并关闭」,tab 与 session 都该没了"
        );
    }

    /// 「返回」= 什么都不做 —— 尤其是**不能**顺手把 tab 关掉.
    #[test]
    fn close_tab_confirm_back_button_keeps_the_tab() {
        let (mut app, id) = app_with_pending_close_tab();

        click_modal_button(&mut app, "返回", render_close_tab_confirm);

        assert!(app.pending_close_tab_confirm.is_none(), "确认框该收了");
        assert!(app.open_tabs.contains(&id), "「返回」不该关掉 tab");
        assert!(app.sessions.contains_key(&id), "数据也得留着");
    }

    /// 没有 output 路径时,「应用并关闭」不能变成静默丢弃.
    ///
    /// `do_write` 在这种状态下只 `clear_all_dirty()` 然后返回 `NoPath`,
    /// `last_save_error` 仍是 None —— 旧代码据此认为保存成功并关掉标签.
    #[test]
    fn close_tab_apply_without_output_keeps_the_tab() {
        let (mut app, id) = app_with_pending_close_tab();
        assert!(
            app.sessions[&id].output_path.is_none(),
            "前提:这个 session 没有可写目标"
        );

        click_modal_button(&mut app, "应用并关闭", render_close_tab_confirm);

        assert!(
            app.pending_close_tab_confirm.is_some(),
            "没有可写目标时应留着弹窗,让用户改选「丢弃并关闭」"
        );
        assert!(app.open_tabs.contains(&id), "不能关标签");
        assert!(app.sessions.contains_key(&id), "改动必须还在内存里");
        assert!(
            app.sessions[&id].last_save_error.is_none(),
            "这不是写盘失败,不能留下保存错误"
        );
        let toast = app.toast.as_ref().expect("该弹「没有 output」的提示");
        assert!(
            toast.text.contains("output"),
            "提示文案该指出缺 output,实际:{:?}",
            toast.text
        );
    }

    /// 对照组:有 output 路径时「应用并关闭」真的写盘并关标签.
    #[test]
    fn close_tab_apply_with_output_writes_and_closes() {
        let (mut app, id) = app_with_pending_close_tab();
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.json");
        app.sessions.get_mut(&id).unwrap().output_path = Some(out.clone());

        click_modal_button(&mut app, "应用并关闭", render_close_tab_confirm);

        assert!(out.exists(), "点「应用并关闭」必须真的写出来");
        assert!(
            !app.open_tabs.contains(&id) && !app.sessions.contains_key(&id),
            "写盘成功后才关标签"
        );
        assert!(app.pending_close_tab_confirm.is_none(), "确认框该收了");
    }

    /// 「重置为默认」按下去要真的重置:字段回默认值 + 撤销栈清空(这一步不可逆).
    #[test]
    fn reset_all_confirm_button_resets_the_state() {
        let mut app = ConfigApp::new_for_test();
        {
            let s = app.active_or_legacy_session_mut().expect("必有 session");
            // 内置 schema 的 output 指向 `~/.config/configen/` —— 测试不碰真实文件.
            s.output_path = None;
            s.state.set("enable_logging", serde_json::json!(false));
            s.undo_stack
                .record("enable_logging".into(), serde_json::json!(true));
            s.mark_dirty();
        }
        app.pending_reset_all_confirm = true;

        click_modal_button(&mut app, "重置为默认", render_reset_all_confirm);

        let s = app.sessions.values().next().expect("必有 session");
        assert_eq!(
            s.state.get("enable_logging"),
            Some(&serde_json::json!(true)),
            "没回到 schema 的默认值"
        );
        assert_eq!(s.undo_stack.undo_len(), 0, "撤销栈该一并清空");
        assert!(!app.pending_reset_all_confirm, "确认框该收了");
    }

    /// 「返回」不能动 state —— 它旁边那个按钮是不可逆的,两个接反了就是灾难.
    #[test]
    fn reset_all_confirm_back_button_leaves_the_state_alone() {
        let mut app = ConfigApp::new_for_test();
        {
            let s = app.active_or_legacy_session_mut().expect("必有 session");
            s.output_path = None;
            s.state.set("enable_logging", serde_json::json!(false));
            s.mark_dirty();
        }
        app.pending_reset_all_confirm = true;

        click_modal_button(&mut app, "返回", render_reset_all_confirm);

        let s = app.sessions.values().next().expect("必有 session");
        assert_eq!(
            s.state.get("enable_logging"),
            Some(&serde_json::json!(false)),
            "「返回」把用户的改动重置掉了"
        );
        assert!(!app.pending_reset_all_confirm, "确认框该收了");
    }

    // ---- 帮助窗口比屏幕还大 ----

    /// 帮助窗口必须塞得进屏幕:它是居中锚定的,超出去的部分(正好是首尾两组内容)
    /// 会被切到屏幕外,而**用户看不出来自己少读了什么** —— 顶上的快捷键表从中间开始、
    /// 底下那句「当前模式」和「关闭」直接不见.
    ///
    /// 三种屏幕各测一遍:竖着不够(1200×400)、横着不够(420×900)、都不够(640×520).
    /// 竖着不够是最常见的 —— 应用窗口本来就不高.
    #[test]
    fn the_help_window_fits_a_small_screen() {
        use crate::app::test_support::paint_settled_on;

        for screen in [[640.0, 520.0], [1200.0, 400.0], [420.0, 900.0]] {
            let mut app = ConfigApp::new_for_test();
            let (_, rect) = paint_settled_on(screen, |ctx| render_help(&mut app, ctx));
            let rect = rect.expect("屏幕正中探不到帮助窗口");

            assert!(
                rect.width() <= screen[0] && rect.height() <= screen[1],
                "帮助窗口 {:.0}×{:.0} 塞不进 {:.0}×{:.0} 的屏幕 —— 超出去的部分会被切掉",
                rect.width(),
                rect.height(),
                screen[0],
                screen[1]
            );
            // 别只满足"塞得下":塌成一条也算塞得下,那和切掉一半是两种毛病.
            assert!(
                rect.height() > 100.0,
                "帮助窗口只剩 {:.0} 点高,内容根本没画出来",
                rect.height()
            );
        }
    }

    /// 窗口的滚动条必须贴着**窗口**右缘,而不是内容右缘.
    ///
    /// 真机上的触发条件是旧版本留在 `app.ron` 里的 `desired_size`(帮助窗口曾被撑到
    /// 900+ 点):窗口标题栏会按 Resize 的可用宽度铺满,内容却只有 632 宽,于是滚动条
    /// 停在内容右缘、右边空一大块.只给内容 `set_width` 治不了它,必须同时
    /// `Window::max_width`.这里用同 id 的临时窗口把 `desired_size` 撑到 900 点来复现.
    #[test]
    fn the_help_scrollbar_hugs_the_window_right_edge_with_a_stale_wide_window() {
        use crate::app::test_frame::RunUiHeadless;
        use crate::app::test_support::vertical_scrollbar_rects;

        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        let title = t(app.lang, "help.title");
        let input = |t: f64| egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(921.0, 611.0),
            )),
            ..Default::default()
        };

        // 旧版残留:同一个窗口 id 的 desired_size 是 900 点.
        for i in 0..4 {
            let _ = ctx.run_ui_headless(input(0.5 + i as f64 * 0.1), |ui| {
                egui::Window::new(title)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ui.ctx(), |ui| {
                        ui.set_width(900.0);
                        ui.label("seed");
                    });
            });
        }

        let mut out = None;
        for i in 0..6 {
            out = Some(ctx.run_ui_headless(input(2.0 + i as f64 * 0.1), |ui| {
                render_help(&mut app, ui.ctx());
            }));
        }
        let out = out.expect("至少跑过一帧");
        let win = ctx
            .layer_id_at(egui::pos2(921.0 / 2.0, 611.0 / 2.0))
            .and_then(|l| ctx.memory(|m| m.area_rect(l.id)))
            .expect("屏幕正中探不到帮助窗口");
        let bar = vertical_scrollbar_rects(&out.shapes)
            .into_iter()
            .max_by(|a, b| a.height().total_cmp(&b.height()))
            .expect("帮助内容超过最大高度,却没有画出滚动条");

        assert!(
            win.width() <= 648.0 + 2.0,
            "帮助窗口宽 {:.0} 点,没有从旧的 900 点收回到内容宽 632(+16 边框)",
            win.width()
        );
        assert!(
            win.right() - bar.right() < 20.0,
            "滚动条右缘在 {:.1},窗口右缘在 {:.1},相差 {:.1} 点 —— 又缩到内容右缘去了",
            bar.right(),
            win.right(),
            win.right() - bar.right()
        );
    }

    /// **英文**的帮助窗口同样塞得进小屏幕.
    ///
    /// 与上一条配对,而且是本次改动最容易漏的那一格:英文说明比中文长得多,同一张表
    /// 的自然宽度从约 610 点涨到约 820.原先那个写死的折行阈值是按中文定的,切到英文后
    /// 在小屏上窗口会横向撑到 800+ —— 而它是居中锚定的,两头一起切,用户对着半张表
    /// 却看不出自己少读了什么.实测过:改成按语言给阈值之前,640×520 下量到 802 宽.
    #[test]
    fn the_english_help_window_also_fits_a_small_screen() {
        use crate::app::test_support::paint_settled_on;

        for screen in [[640.0, 520.0], [1200.0, 400.0], [420.0, 900.0]] {
            let mut app = ConfigApp::new_for_test();
            app.lang = Lang::En;
            let (_, rect) = paint_settled_on(screen, |ctx| render_help(&mut app, ctx));
            let rect = rect.expect("屏幕正中探不到帮助窗口");

            assert!(
                rect.width() <= screen[0] && rect.height() <= screen[1],
                "英文帮助窗口 {:.0}×{:.0} 塞不进 {:.0}×{:.0} 的屏幕",
                rect.width(),
                rect.height(),
                screen[0],
                screen[1]
            );
            assert!(rect.height() > 100.0, "英文帮助窗口塌了");
        }
    }
}

// =============================================================================
// 「检查 schema」窗口
// =============================================================================

/// 跑一次 schema 检查,把结果摊在窗口里.
///
/// `validate` 那一整套检查此前只活在命令行里:作者在界面上改 schema、保存、看界面
/// 长得对不对,而「有个字段名拼错了」「这个颜色在深色主题下看不见」这类话他一句都
/// 看不到 —— 得另开一个终端跑 `configen validate`.这里复用的就是同一个入口
/// ([`crate::cli::lint_file`]),所以两边给的结论逐字相同,连刚加的行号也一样.
pub fn open_lint_window(app: &mut ConfigApp) {
    let lang = app.lang;
    let source = app
        .active_or_legacy_session()
        .map(|s| s.source.clone())
        .unwrap_or(crate::io::SchemaSource::Builtin);
    let (label, report) = match source {
        crate::io::SchemaSource::File(path) => {
            let label = path.display().to_string();
            match std::fs::read_to_string(&path) {
                Ok(raw) => (label, Some(crate::cli::lint_file(&raw, &path, lang))),
                // 读不到就说读不到.给一份空报告会显示成"没有发现问题" —— 那是在
                // 替一次**根本没跑成**的检查背书.
                Err(e) => (
                    label,
                    Some(crate::cli::LintReport {
                        errors: vec![format!("读不到文件:{e}")],
                        warnings: Vec::new(),
                    }),
                ),
            }
        }
        crate::io::SchemaSource::Builtin => (
            "内置 schema(没有源文件)".to_string(),
            // `None` 而不是空报告:没有可检查的对象,与"查了没问题"不是一回事.
            None,
        ),
    };
    app.lint_snapshot = Some((label, report));
    app.show_lint_window = true;
}

/// 检查窗口里滚动区**之外**的高度:标题栏 + frame(约 46 点)、路径行(约 18)、
/// 分隔线、可选的「N 项错误 / M 项警告」行(约 18)、底部「关闭」行(约 40).
const LINT_FIXED_HEIGHT: f32 = 140.0;

/// 渲染「检查 schema」窗口.没打开时是 no-op.
pub fn render_lint_window(app: &mut ConfigApp, ctx: &egui::Context) {
    if !app.show_lint_window {
        return;
    }
    let lang = app.lang;
    // take 而不是 clone:报告是整份 Vec,每帧 clone 一份只为读它.渲染完放回.
    let Some((label, report)) = app.lint_snapshot.take() else {
        app.show_lint_window = false;
        return;
    };
    let mut open = true;
    let mut close = false;
    let layout = crate::app::dialog::layout(ctx, 780.0, LINT_FIXED_HEIGHT);
    egui::Window::new("检查 schema")
        .collapsible(false)
        // 尺寸交给 `dialog::layout`:宽度钉死、高度按屏幕与内容自适应.
        // 可缩放窗口的 `desired_size` 会跨帧/跨会话留存且只增不减 —— 那正是
        // "报告只有两行、窗口却缩不回去"和"窗口比屏幕还宽"的来源,所以不再保留
        // 手动缩放.内容/屏幕变了,窗口自己跟着变.
        .resizable(false)
        // 同帮助窗口:标题栏会撑满持久化的宽度,外框必须一起钳住.
        .max_width(layout.outer_width())
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(layout.width);
            ui.weak(&label);
            ui.separator();
            // 借用而不是 move —— 闭包跑完要把快照放回 `app.lint_snapshot`.
            let has_issues = report
                .as_ref()
                .is_some_and(|r| !(r.errors.is_empty() && r.warnings.is_empty()));
            if let Some(report) = report.as_ref()
                && has_issues
            {
                ui.weak(format!(
                    "{} 项错误 / {} 项警告",
                    report.errors.len(),
                    report.warnings.len()
                ));
            }
            egui::ScrollArea::vertical()
                // 与另外两个窗口同款:最多 `body_max_height`(长报告在窗口内滚).
                .max_height(layout.body_max_height)
                // 横向铺满,纵向跟着内容 —— 滚动条贴窗口右缘.
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    // 最小体量写在**内容**上:`auto_shrink` 的纵向 true 会把外框
                    // 收窄到内容高度,`min_scrolled_height` 会被这一步盖掉(实测
                    // 两行报告仍只有 166 点高).
                    ui.set_min_height(layout.body_min_height);
                    let Some(report) = report.as_ref() else {
                        ui.weak("内置 schema 没有源文件 —— 没有可检查的东西");
                        return;
                    };
                    if report.errors.is_empty() && report.warnings.is_empty() {
                        ui.label("没有发现问题");
                        return;
                    }
                    let err = err_color(ui);
                    // 错误在前、警告在后:报告自己已经按文件里的位置排好序了
                    // (见 `cli::sort_by_line`),这里不再重排.
                    for e in &report.errors {
                        ui.colored_label(err, format!("错误: {e}"));
                    }
                    for w in &report.warnings {
                        ui.label(format!("警告: {w}"));
                    }
                });
            if super::dialog::close_footer(ui, lang) {
                close = true;
            }
        });
    if close {
        open = false;
    }
    app.show_lint_window = open;
    // 放回快照:下一帧还要读它,测试也靠它拿结果.
    app.lint_snapshot = Some((label, report));
}

#[cfg(test)]
mod lint_window_tests {
    use super::*;
    use crate::app::{AppState, SchemaSession};
    use crate::io::SchemaSource;
    use tempfile::tempdir;

    pub(super) fn app_with(source: SchemaSource) -> ConfigApp {
        let mut app = ConfigApp::new_for_test();
        let schema = crate::schema::parse_schema(r#"{"configs":[]}"#);
        let state = AppState::from_schema(&schema);
        app.sessions.insert(
            "s".to_string(),
            SchemaSession::new_with_state(schema, source, None, state),
        );
        app.open_tabs.insert("s".to_string());
        app.active = Some("s".to_string());
        // 不关掉 legacy 的话 `active_or_legacy_session` 恒返回 LEGACY_SCHEMA_ID 那个
        // session,上面那句 `active` 会被无视 —— 检查跑的根本不是这一份.
        app.legacy_mode = false;
        app
    }

    /// 有文件就真的读它、真的跑检查 —— 报告的条数与命令行一致.
    #[test]
    fn opening_the_window_lints_the_file_on_disk() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("s.toml");
        std::fs::write(
            &p,
            "[[configs]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"string\"\ndefault = \"\"\ncolor = \"nope\"\n",
        )
        .unwrap();

        let mut app = app_with(SchemaSource::File(p.clone()));
        open_lint_window(&mut app);

        assert!(app.show_lint_window);
        let (label, report) = app.lint_snapshot.clone().expect("该有快照");
        assert_eq!(label, p.display().to_string());
        let report = report.expect("有文件就该有报告");
        assert!(
            report.warnings.iter().any(|w| w.contains("不是合法颜色")),
            "没有把文件里的坏颜色报出来:{:?}",
            report.warnings
        );
    }

    /// 读不到文件要显示"读不到",不是一份空报告.
    ///
    /// 空报告在窗口里显示成「没有发现问题」—— 那是在替一次**根本没跑成**的检查背书.
    #[test]
    fn a_file_that_cannot_be_read_is_an_error_not_a_clean_bill() {
        let dir = tempdir().unwrap();
        let mut app = app_with(SchemaSource::File(dir.path().join("nope.toml")));
        open_lint_window(&mut app);

        let (_, report) = app.lint_snapshot.clone().unwrap();
        let report = report.unwrap();
        assert!(
            report.errors.iter().any(|e| e.contains("读不到文件")),
            "读不到文件却没报错:{:?}",
            report.errors
        );
    }

    /// 内置 schema 没有源文件 —— 报告是 `None`,与「查了,没问题」分得开.
    #[test]
    fn a_builtin_schema_has_nothing_to_check() {
        let mut app = app_with(SchemaSource::Builtin);
        open_lint_window(&mut app);
        let (_, report) = app.lint_snapshot.clone().unwrap();
        assert!(report.is_none(), "内置 schema 不该编一份空报告出来");
    }

    /// 跑两帧画一次「检查 schema」,返回(画出来的文字, 窗口外框).
    fn paint_report(
        snapshot: Option<(String, Option<crate::cli::LintReport>)>,
        show: bool,
    ) -> (Vec<String>, Option<egui::Rect>) {
        use crate::app::test_support::paint_two_frames;

        let mut app = ConfigApp::new_for_test();
        app.lint_snapshot = snapshot;
        app.show_lint_window = show;
        paint_two_frames(|ctx| render_lint_window(&mut app, ctx))
    }

    /// 短报告也要有个像样的体量,长报告在窗口内滚.
    ///
    /// 上一版为了"别留一大片空白"让窗口贴着内容走,两行报告只剩 166 点高 ——
    /// 真机上看起来像"小小的一个",和错误历史/帮助不是一个量级.现在三个窗口
    /// 共用 `dialog::layout`:内容短时也保住最小体量,内容长时到屏幕上限为止.
    ///
    /// **报告至少要有一条**,不能拿"零问题"那份来测:那条路会走另一条文案,
    /// 但两边现在都在同一个 ScrollArea 里,所以这条只是保持测试语义明确.
    #[test]
    fn a_short_report_keeps_a_comfortable_height() {
        let report = |errors: usize, warnings: usize| {
            Some((
                "s.toml".to_string(),
                Some(crate::cli::LintReport {
                    errors: (0..errors).map(|i| format!("错误{i}")).collect(),
                    warnings: (0..warnings).map(|i| format!("警告{i}")).collect(),
                }),
            ))
        };

        // 与真机上那张图同形:1 项错误 + 1 项警告.
        let (_, short) = paint_report(report(1, 1), true);
        // 30 条警告:内容比上限高,用来验"高度确实跟着内容走",而不是换个固定值.
        let (_, long) = paint_report(report(0, 30), true);
        let short = crate::app::test_support::window_height_of(short, "「检查 schema」");
        let long = crate::app::test_support::window_height_of(long, "「检查 schema」");

        assert!(
            short >= 300.0,
            "两行报告的窗口只有 {short} 点高 —— 又缩成「小小的一个」了"
        );
        assert!(
            short < long,
            "窗口高度没跟着内容走:两行报告 {short} 点,30 条警告 {long} 点"
        );
        assert!(
            long <= 900.0 - 48.0,
            "长报告的窗口高 {long} 点,超出了 1200×900 的测试屏幕(上下要留 24 点)"
        );
    }

    /// 窗口真的把报告画出来 —— 四条路各画各的文案.
    ///
    /// 光测 `open_lint_window` 只证明**数据填对了**,证明不了它接到了渲染路径上:
    /// `main_loop` 里那句 `if self.show_lint_window { ... }` 漏掉的话,数据再对,
    /// 屏幕上也是什么都没有.
    #[test]
    fn the_window_paints_what_the_report_says() {
        use crate::app::test_support::shows;

        let texts = paint_report(
            Some((
                "s.toml".into(),
                Some(crate::cli::LintReport {
                    errors: vec!["错误甲".into()],
                    warnings: vec!["警告乙".into()],
                }),
            )),
            true,
        )
        .0;
        assert!(shows(&texts, "s.toml"), "没显示查的是哪个文件:{texts:?}");
        assert!(shows(&texts, "错误甲"), "错误没画出来:{texts:?}");
        assert!(shows(&texts, "警告乙"), "警告没画出来:{texts:?}");

        let clean = paint_report(
            Some(("s.toml".into(), Some(crate::cli::LintReport::default()))),
            true,
        )
        .0;
        assert!(shows(&clean, "没有发现问题"), "{clean:?}");

        // 没得查 ≠ 没问题:内置 schema 那条路不能显示成"通过".
        let none = paint_report(Some(("内置 schema(没有源文件)".into(), None)), true).0;
        assert!(shows(&none, "没有可检查的东西"), "{none:?}");
        assert!(
            !shows(&none, "没有发现问题"),
            "没得查被显示成「没问题」了:{none:?}"
        );

        // 关掉之后一帧都不画.**两个坑都要绕开**:快照要留着(否则走的是"没有快照"
        // 那道守卫).做成 `paint_report` 之后"跑两帧"由它统一保证 —— 一帧就断言的话
        // 这条平凡成立(踩过,去掉守卫测试照样是绿的).
        let off = paint_report(
            Some(("s.toml".into(), Some(crate::cli::LintReport::default()))),
            false,
        )
        .0;
        assert!(off.is_empty(), "窗口关掉了还在画:{off:?}");
    }

    // ---- 新增决策弹窗时的守卫 ----

    /// [`ConfigApp::any_decision_modal_open`] 的清单必须跟着新弹窗一起长.
    ///
    /// 漏一条**不会 panic、也不会红别的测试**:症状是"Esc 一下关掉两个东西"
    /// (弹窗关了,梯子上排在它后面的那层也顺手关了),只能靠真机发现.
    /// 所以这里逐个字段点名 —— 加弹窗时这份清单就是唯一的提醒.
    #[test]
    fn every_decision_modal_is_listed() {
        use crate::app::PendingActionConfirm;

        /// 干净起步(否则"本来就 true"会让下面每一条断言都平凡成立).
        fn baseline() -> ConfigApp {
            let mut app = ConfigApp::new_for_test();
            assert!(
                !app.any_decision_modal_open(),
                "初始状态就认为有决策弹窗开着,下面每条断言都不成立"
            );
            app.pending_close_confirm = false;
            app.pending_close_tab_confirm = None;
            app.pending_reset_all_confirm = false;
            app.pending_reload_confirm = None;
            app.pending_schema_reload.clear();
            app.pending_action_confirms.clear();
            app.pending_schema_removals.clear();
            app.manifest_warning = None;
            app
        }

        /// 只置位 `name` 指的那一个,断言它进了清单.
        fn listed(name: &str, set_it: impl FnOnce(&mut ConfigApp)) {
            let mut app = baseline();
            set_it(&mut app);
            assert!(
                app.any_decision_modal_open(),
                "{name} 没算进 any_decision_modal_open —— Esc 会一下关掉两层"
            );
        }

        listed("pending_close_confirm", |a| a.pending_close_confirm = true);
        listed("pending_close_tab_confirm", |a| {
            a.pending_close_tab_confirm = Some("x".into())
        });
        listed("pending_reset_all_confirm", |a| {
            a.pending_reset_all_confirm = true
        });
        listed("pending_reload_confirm", |a| {
            a.pending_reload_confirm = Some("x".into())
        });
        listed("pending_schema_reload", |a| {
            a.pending_schema_reload
                .push(crate::app::PendingSchemaReload {
                    id: "s".into(),
                    schema: crate::schema::ConfigSchema::default(),
                    lint: None,
                    parsed_mtime: None,
                    diff: crate::app::schema_reload::SchemaDiff::default(),
                })
        });
        listed("pending_action_confirms", |a| {
            a.pending_action_confirms.push(PendingActionConfirm {
                session_id: crate::app::LEGACY_SCHEMA_ID.into(),
                item_key: "k".into(),
                action_idx: 0,
                message: "m".into(),
                action_label: "l".into(),
                preview: Vec::new(),
            })
        });
        listed("pending_schema_removals", |a| {
            a.pending_schema_removals.push("x".into())
        });
        listed("manifest_warning", |a| {
            a.manifest_warning = Some(crate::schema::ManifestError::Io {
                path: "p".into(),
                detail: "d".into(),
            })
        });
    }
}

/// 打开「检查配置文件」窗口:查当前 session 的 output 文件里有没有不会生效的键 / 值.
///
/// 与「检查 schema」是两个对象:那个查 **schema 自己**写得对不对,这个查**配置文件**
/// 与 schema 对不对得上.判定与 `configen check` 是同一份(`cli::query::check_body_at`),
/// 不另写一套 —— 否则命令行说没问题、界面上却标红,用户不知道该信哪个.
pub fn open_config_check(app: &mut ConfigApp) {
    // 借用 session 的那一小段先算完,拿到自有结果再写回 app(否则可变/不可变借用打架).
    let snapshot = {
        let Some(session) = app.active_or_legacy_session() else {
            return;
        };
        let schema = &session.schema;
        let Some(cfg) = schema.output.as_ref() else {
            // 没有 output 段:仍然开窗并说清楚,比"点了没反应"好.
            // label 留空 —— 那句提示属于渲染期文案,按当前语言画一次就够.
            app.config_check_snapshot =
                Some((String::new(), Err(crate::cli::query::CheckError::NoOutput)));
            app.show_config_check = true;
            return;
        };
        // 用 session 已解析的 output 路径,而不是再按 cwd 拼一次:相对 output.path
        // 的基准是 schema 所在目录,和加载/保存/CLI check 保持一致.
        let path = session
            .output_path
            .clone()
            .unwrap_or_else(|| crate::schema::expand_tilde(&cfg.path));
        let result = crate::cli::query::check_body_at(schema, &path, cfg.format);
        (path.display().to_string(), result)
    };
    app.config_check_snapshot = Some(snapshot);
    app.show_config_check = true;
}

/// 渲染「检查配置文件」窗口.没打开时是 no-op.
pub fn render_config_check_window(app: &mut ConfigApp, ctx: &egui::Context) {
    if !app.show_config_check {
        return;
    }
    // take 而不是 clone:每帧 clone 一整个 Vec 只为读它.渲染完放回.
    let Some((label, result)) = app.config_check_snapshot.take() else {
        app.show_config_check = false;
        return;
    };
    let lang = app.lang;
    let mut open = true;
    egui::Window::new(t(lang, "check.title"))
        .collapsible(false)
        .resizable(true)
        .default_width(720.0)
        // 高度只设上限,让短结果时窗口跟着内容收缩(与「检查 schema」窗口同一条理由).
        .max_height(480.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .open(&mut open)
        .show(ctx, |ui| {
            if !label.is_empty() {
                ui.weak(&label);
                ui.separator();
            }
            match &result {
                Err(crate::cli::query::CheckError::NoOutput) => {
                    ui.weak(t(lang, "check.no_output"));
                }
                Err(e) => {
                    // 读不到 / 解析失败:给出原因,不能显示成"没有发现".
                    ui.colored_label(
                        err_color(ui),
                        format!("{} {}", t(lang, "check.failed"), e.render(lang)),
                    );
                }
                Ok(problems) if problems.is_empty() => {
                    ui.label(t(lang, "check.clean"));
                }
                Ok(problems) => {
                    ui.weak(format!(
                        "{} {}",
                        problems.len(),
                        t(lang, "check.count_unit")
                    ));
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for p in problems {
                                let text = match p {
                                    crate::cli::query::CheckProblem::UnknownKey(key) => {
                                        t_fmt(lang, "check.unknown", &[("key", key.as_str())])
                                    }
                                    crate::cli::query::CheckProblem::WrongType {
                                        key,
                                        expected,
                                    } => t_fmt(
                                        lang,
                                        "check.wrong_type",
                                        &[("key", key.as_str()), ("type", expected)],
                                    ),
                                    crate::cli::query::CheckProblem::ValueRejected {
                                        key,
                                        expected,
                                    } => t_fmt(
                                        lang,
                                        "check.value_rejected",
                                        &[("key", key.as_str()), ("type", expected)],
                                    ),
                                    crate::cli::query::CheckProblem::OutOfRange { key, detail } => {
                                        t_fmt(
                                            lang,
                                            "check.out_of_range",
                                            &[("key", key.as_str()), ("detail", detail.as_str())],
                                        )
                                    }
                                    crate::cli::query::CheckProblem::PatternMismatch {
                                        key,
                                        pattern,
                                    } => t_fmt(
                                        lang,
                                        "check.pattern_mismatch",
                                        &[("key", key.as_str()), ("pattern", pattern.as_str())],
                                    ),
                                    crate::cli::query::CheckProblem::StepMismatch {
                                        key,
                                        step,
                                        detail,
                                    } => t_fmt(
                                        lang,
                                        "check.step_mismatch",
                                        &[
                                            ("key", key.as_str()),
                                            ("step", step.as_str()),
                                            ("detail", detail.as_str()),
                                        ],
                                    ),
                                };
                                ui.label(text);
                            }
                        });
                }
            }
        });
    app.show_config_check = open;
    app.config_check_snapshot = Some((label, result));
}

#[cfg(test)]
mod config_check_tests {
    use super::*;
    use crate::app::test_support::{paint_two_frames, shows};
    use crate::cli::query::{CheckError, CheckProblem};

    fn paint(snapshot: Option<(String, Result<Vec<CheckProblem>, CheckError>)>) -> Vec<String> {
        let mut app = ConfigApp::new_for_test();
        app.config_check_snapshot = snapshot;
        app.show_config_check = true;
        paint_two_frames(|ctx| render_config_check_window(&mut app, ctx)).0
    }

    /// 四条路各画各的文案:干净 / 有问题 / 跑不起来 / 根本没得查.
    ///
    /// 与「检查 schema」窗口同一条道理:数据填对不等于接到了渲染路径上.
    #[test]
    fn the_window_paints_every_outcome() {
        let clean = paint(Some(("c.json".into(), Ok(Vec::new()))));
        assert!(shows(&clean, "没有不会生效的键"), "{clean:?}");

        let bad = paint(Some((
            "c.json".into(),
            Ok(vec![CheckProblem::UnknownKey("prot".into())]),
        )));
        assert!(shows(&bad, "prot"), "要画出是哪个键:{bad:?}");
        assert!(shows(&bad, "1"), "要画出条数:{bad:?}");

        let failed = paint(Some((
            "c.json".into(),
            Err(CheckError::Read("c.json:No such file".into())),
        )));
        assert!(shows(&failed, "No such file"), "要把原因说出来:{failed:?}");

        // 取值被拒与类型不符是两句话 —— 枚举越界时不能报「对不上类型」.
        let rejected = paint(Some((
            "c.json".into(),
            Ok(vec![CheckProblem::ValueRejected {
                key: "log_level".into(),
                expected: "string_enum",
            }]),
        )));
        assert!(
            shows(&rejected, "不在 string_enum 允许的取值里"),
            "取值被拒要走自己的文案:{rejected:?}"
        );

        let none = paint(Some(("x".into(), Err(CheckError::NoOutput))));
        assert!(
            shows(&none, "没有可检查的配置文件"),
            "没有 output 段要说清楚:{none:?}"
        );
    }

    /// 点菜单项之后快照一定被填上 —— 哪怕当前 schema 查不动,也要留下"为什么查不动".
    ///
    /// 摘掉 output 段再点:否则查的是内置 schema 指向的**开发机上真实文件**,
    /// 测试结果取决于本机有没有那个文件.
    #[test]
    fn opening_always_leaves_a_snapshot() {
        let mut app = ConfigApp::new_for_test();
        if let Some(s) = app.active_or_legacy_session_mut() {
            s.schema.output = None;
        }
        open_config_check(&mut app);
        assert!(app.show_config_check, "点了就要开窗");
        assert!(
            app.config_check_snapshot.is_some(),
            "快照必须留下,否则窗口会当帧自己关掉"
        );
    }

    /// 相对 output.path 必须按 session 已解析的路径检查,不能回落到 cwd.
    #[test]
    fn config_check_uses_resolved_output_path() {
        let mut app = ConfigApp::new_for_test();
        let resolved = std::env::temp_dir()
            .join("configen-check-resolved")
            .join("out.json");
        if let Some(s) = app.active_or_legacy_session_mut() {
            s.output_path = Some(resolved.clone());
            if let Some(cfg) = s.schema.output.as_mut() {
                cfg.path = "relative-only.json".into();
            }
        }
        open_config_check(&mut app);
        let (label, _) = app.config_check_snapshot.expect("必须留下快照");
        assert_eq!(
            label,
            resolved.display().to_string(),
            "应按 session 的解析结果检查"
        );
    }

    /// 没有 output 段时那句话只画一次;它属于渲染期文案,不能在打开窗口时按当时的
    /// 语言钉死再画一遍.
    #[test]
    fn no_output_sentence_is_painted_once() {
        let mut app = ConfigApp::new_for_test();
        if let Some(s) = app.active_or_legacy_session_mut() {
            s.schema.output = None;
        }
        open_config_check(&mut app);
        let (texts, _) = paint_two_frames(|ctx| render_config_check_window(&mut app, ctx));
        let hits = texts
            .iter()
            .filter(|t| t.contains("没有可检查的配置文件"))
            .count();
        assert_eq!(hits, 1, "同一句不能画两遍:{texts:?}");
    }

    /// 跑不起来的原因也要跟随界面语言 —— `CheckError` 不能固定拼中文.
    #[test]
    fn errors_follow_the_ui_language() {
        let mut app = ConfigApp::new_for_test();
        app.lang = crate::i18n::Lang::En;
        app.config_check_snapshot = Some((
            "c.json".into(),
            Err(CheckError::Read("c.json: No such file".into())),
        ));
        app.show_config_check = true;
        let (texts, _) = paint_two_frames(|ctx| render_config_check_window(&mut app, ctx));
        assert!(shows(&texts, "Cannot read"), "{texts:?}");
        assert!(!shows(&texts, "无法读取"), "英文界面不能混中文:{texts:?}");
    }

    /// 关掉之后不能再画:否则每次点 Close 都会留下一帧残影.
    #[test]
    fn nothing_is_painted_after_close() {
        let mut app = ConfigApp::new_for_test();
        app.show_config_check = false;
        app.config_check_snapshot = Some(("c.json".into(), Ok(Vec::new())));
        let (texts, _) = paint_two_frames(|ctx| render_config_check_window(&mut app, ctx));
        assert!(!shows(&texts, "没有不会生效的键"), "{texts:?}");
    }
}
