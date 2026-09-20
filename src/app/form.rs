use crate::info;
use crate::io::SchemaSource;
use crate::schema::{DividerKind, SectionKind};
use crate::ui::{render_group, render_horizontal_separator, render_item};

use super::{ConfigApp, SchemaSession};

impl ConfigApp {
    /// 渲染当前 active session 的中央面板内容;多 session 中,菜单只显示 active session 操作.
    /// 注意:不能持有 &mut SchemaSession 横跨 ui callback,因为 callback 内需要再 &mut self.
    /// 这里用 active_session_id 先快照,callback 内重新 get_mut.
    pub(super) fn render_active_form(&mut self, ui: &mut egui::Ui) {
        let active_id = self.active.clone();
        let Some(id) = active_id else {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                if self.manifest.schemas.is_empty() {
                    // 真正没有 schema entry:提示用户怎么添加.
                    ui.heading("manifest 为空");
                    ui.add_space(8.0);
                    if self.manifest.edits_allowed() {
                        ui.label("点击左侧 \"+\" 按钮，选择一个 schema.json 添加到 manifest。");
                    } else {
                        ui.label("manifest 已锁定（lock_edits=true），无法在软件内添加 schema。");
                        ui.label("请直接编辑 ~/configen/manifest.json 添加 schema。");
                    }
                } else {
                    // manifest 还有 entry，只是用户把所有 tab 都关了,引导去侧边栏.
                    ui.heading("当前没有打开的 tab");
                    ui.add_space(8.0);
                    ui.label("点击左侧已配置的 schema 即可激活。关闭 tab 不会从 manifest 中移除。");
                }
            });
            return;
        };
        if !self.sessions.contains_key(&id) {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label("session 还未实例化（懒加载中...）");
            });
            return;
        }
        // 一次性快照:把同一帧内所需的所有只读 session 字段(包括 ui hide 三态)
        // 收集到一个 tuple,避免 4 次 self.active_or_legacy_session() 重复查询。
        let (
            source_label,
            output_text,
            output_set,
            hide_schema_path,
            hide_output_path,
            hide_show_in_finder_button,
        ) = {
            let s = self.sessions.get(&id).expect("checked above");
            let source_label = s.source.label();
            (
                source_label,
                match &s.output_path {
                    Some(p) => format!("output: {}", p.display()),
                    None => "output: (未设置)".to_string(),
                },
                s.output_path.is_some(),
                crate::schema::ui_hide_with_manifest(Some(&self.manifest), &s.schema, |u| {
                    u.hide_schema_path
                }),
                crate::schema::ui_hide_with_manifest(Some(&self.manifest), &s.schema, |u| {
                    u.hide_output_path
                }),
                crate::schema::ui_hide_with_manifest(Some(&self.manifest), &s.schema, |u| {
                    u.hide_show_in_finder_button
                }),
            )
        };

        // 内置 schema 常驻提示. 弹窗关掉之后用户又会回到"不知道自己在编辑什么"的状态,
        // 所以这里要有一处不依赖弹窗的常驻指示.
        //
        // 故意不受 `ui.hide_schema_path` 控制:那个开关是 schema 作者用来隐藏自己路径的,
        // 不该被用来隐藏"当前根本没加载到 schema" —— 后者是运行环境的问题,不是排版偏好.
        if self
            .sessions
            .get(&id)
            .is_some_and(|s| matches!(s.source, SchemaSource::Builtin))
        {
            let warn = if ui.visuals().dark_mode {
                egui::Color32::from_rgb(255, 190, 90)
            } else {
                egui::Color32::from_rgb(175, 95, 0)
            };
            ui.colored_label(
                warn,
                // 用 `※` 而不是 `⚠`(U+26A0):后者在 configen 的字体链里没有字形,
                // 画出来是豆腐块.`fonts::tests::ui_icon_glyphs_exist` 钉住这一点.
                "※ 未加载 schema 文件 —— 下面是内置示例,改动不会写进你的配置",
            );
        }
        if !hide_schema_path {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(source_label).weak());
            });
        }
        if !hide_output_path || !hide_show_in_finder_button {
            ui.horizontal(|ui| {
                if !hide_output_path {
                    ui.label(egui::RichText::new(output_text).weak());
                }
                if !hide_show_in_finder_button {
                    let reveal_btn =
                        ui.add_enabled(output_set, egui::Button::new("Show in Finder"));
                    if reveal_btn.clicked() {
                        self.reveal_in_finder();
                    }
                    if !output_set {
                        reveal_btn.on_disabled_hover_text("请通过 File → Open 菜单项选择");
                    }
                }
            });
        }

        // 过滤条(搜索 + 只看已修改).放在 ScrollArea 之外,滚动时不跟着走.
        //
        // "只看已修改" 是这条上的第二个条件,不是独立的开关:两者都会让字段凭空
        // 消失,而界面上没有任何提示是最糟的状态,所以必须共用同一条可见的过滤条,
        // 也共用同一个 × 一起关掉.
        if self.search_query.is_some() {
            let mut close_all = false;
            ui.horizontal(|ui| {
                ui.label("搜索:");
                if let Some(q) = self.search_query.as_mut() {
                    let resp = ui.add(
                        egui::TextEdit::singleline(q)
                            .hint_text("字段名或 key")
                            .desired_width(220.0),
                    );
                    if self.search_focus_pending {
                        resp.request_focus();
                        self.search_focus_pending = false;
                    }
                }
                ui.checkbox(&mut self.only_modified, "只看已修改");
                // 用 `×`(U+00D7,Latin-1)而不是 `✕`(U+2715):后者在 configen 的
                // 字体链里**没有字形**,画出来是豆腐块方框 —— 看起来像"有个控件坏了"
                // 而不是"点这里关闭".`fonts::tests::ui_icon_glyphs_exist` 钉住这一点.
                if ui.button("×").clicked() {
                    close_all = true;
                }
            });
            if close_all {
                // 两个条件一起关:只关搜索的话,「只看已修改」会留在开着的状态
                // 而控制它的复选框已经随过滤条一起消失了.
                self.search_query = None;
                self.only_modified = false;
            }
        }
        // 快照:下面 `s_ref` 要对 session 取 mut borrow,不能同时持有 `self` 的借用.
        let search: Option<String> = self.search_query.clone();
        let only_modified: bool = self.only_modified;

        // 配置项区:再次拿 mut borrow,在 callback 内调用 ui.
        // 直接 iter configs.items(),无需先 collect 到 Vec(原版 collect 是为绕过
        // render_item callback 持有 mut borrow 时再次 self.sessions.get_mut 的假冲突,
        // 但 iter 本就是不可变借用,直接拿来迭代即可).
        //
        // 渲染顺序:
        //   1) 顶层 `configs` 中 `group == None` 的项,按文件顺序渲染
        //   2) 顶层 `groups`(按数组顺序)用 render_group 渲染,组内 items 由它自己迭代
        //   3) 顶层 `configs` 中 `group == Some(_)` 的项会被去重:已在任何 group.items
        //      出现过的 key 不再单独渲染,避免重复.
        egui::ScrollArea::vertical().show(ui, |ui| {
            let s_ref: &mut SchemaSession = self.sessions.get_mut(&id).expect("checked above");
            // 搜索过滤:算一次命中的 key 集合,渲染时只做 contains 查询.
            let filter = search
                .as_deref()
                .and_then(|q| crate::schema::SearchFilter::build(&s_ref.schema, q));
            // 命中集合交给渲染层标 label(见 `ui::set_search_hits`).
            // 每帧重设一次:没有搜索时传 None,把上一帧的命中清掉.
            crate::ui::set_search_hits(ui.ctx(), filter.as_ref());
            // 「只看已修改」的命中集合(判定与遍历范围的取舍见 modified_keys 的文档).
            let (modified, modified_groups) = if only_modified {
                crate::ui::modified_keys(&s_ref.schema, &s_ref.state)
            } else {
                Default::default()
            };
            let item_ok = |key: &str| {
                filter.as_ref().is_none_or(|f| f.item_hit(key))
                    && (!only_modified || modified.contains(key))
            };
            let group_ok = |key: &str| {
                filter.as_ref().is_none_or(|f| f.group_ok(key))
                    && (!only_modified || modified_groups.contains(key))
            };
            let nothing_matches = filter.as_ref().is_some_and(|f| f.is_empty())
                || (only_modified && modified.is_empty() && modified_groups.is_empty());
            let total = s_ref.schema.configs.len()
                + s_ref.schema.groups.as_ref().map(|g| g.len()).unwrap_or(0);
            if total == 0 {
                ui.weak("暂无配置项");
            } else if nothing_matches {
                ui.weak(if only_modified {
                    "没有已修改的字段"
                } else {
                    "没有匹配的字段"
                });
            } else {
                // source-order 渲染:parse 阶段从 raw 文本扫描顶层 configs /
                // groups 的相对出现顺序,渲染按此顺序交错.仅当 `section_order`
                // 被设置(从 raw 文件解析得到)时走新路径;`None` 时走既有
                // legacy 3 阶段(原代码逐位搬过来),保证 default_schema() 与
                // 程序构造的 schema 行为不变.
                if let Some(section_order) = s_ref.schema.section_order.as_ref() {
                    for sec in section_order {
                        match sec {
                            SectionKind::Config(key) => {
                                let Some(item) =
                                    s_ref.schema.configs.iter().find(|i| i.key == *key)
                                else {
                                    info!("section_order 跳过缺失的顶层 config:key={key}");
                                    continue;
                                };
                                if !item_ok(&item.key) {
                                    continue;
                                }
                                // 顶层 configs 中 group=Some 但 key 不在 group.items
                                // 的项(orphan)在 source 位置渲染;同 key 已在
                                // group.items 内的项在 parse 阶段已被 dedup,不会
                                // 出现在 section_order 中.
                                render_item(
                                    ui,
                                    &mut s_ref.state,
                                    &mut s_ref.undo_stack,
                                    item,
                                    self.label_color_fallback,
                                    s_ref.item_views.get(&item.key),
                                );
                                // ROUND-4 PERF-4:内联判断,省一次 fn call + matches!.
                                if matches!(item.divider_kind(), Some(DividerKind::Below)) {
                                    render_horizontal_separator(ui, item);
                                }
                            }
                            SectionKind::Group(key) => {
                                let Some(g) = s_ref
                                    .schema
                                    .groups
                                    .as_ref()
                                    .and_then(|gs| gs.iter().find(|g| g.key == *key))
                                else {
                                    info!("section_order 跳过缺失的 group:key={key}");
                                    continue;
                                };
                                if !group_ok(&g.key) {
                                    continue;
                                }
                                render_group(
                                    ui,
                                    &mut s_ref.state,
                                    &mut s_ref.undo_stack,
                                    g,
                                    &s_ref.item_views,
                                    self.label_color_fallback,
                                    s_ref.group_views.get(&g.key),
                                );
                            }
                        }
                    }
                } else {
                    // Legacy 3 阶段:从 v0.5.0 行为逐位搬过来,作为 fallback.
                    // 仅在 section_order 为 None(default_schema / 程序构造 /
                    // raw 解析失败)时执行.

                    // 收集所有 group.items 已包含的 key,用于顶层 configs 去重.
                    let grouped_keys: std::collections::HashSet<&str> = s_ref
                        .schema
                        .groups
                        .as_ref()
                        .map(|gs| {
                            gs.iter()
                                .flat_map(|g| g.items.iter().map(|i| i.key.as_str()))
                                .collect()
                        })
                        .unwrap_or_default();

                    // 1) 顶层 configs 中无 group 归属的项
                    for item in s_ref.schema.configs.iter().filter(|i| i.group.is_none()) {
                        if !item_ok(&item.key) {
                            continue;
                        }
                        render_item(
                            ui,
                            &mut s_ref.state,
                            &mut s_ref.undo_stack,
                            item,
                            self.label_color_fallback,
                            s_ref.item_views.get(&item.key),
                        );
                        // ROUND-4 PERF-4:内联判断,省一次 fn call + matches!.
                        if matches!(item.divider_kind(), Some(DividerKind::Below)) {
                            render_horizontal_separator(ui, item);
                        }
                    }

                    // 2) groups(按数组顺序)
                    if let Some(groups) = s_ref.schema.groups.as_ref() {
                        for g in groups {
                            if !group_ok(&g.key) {
                                continue;
                            }
                            render_group(
                                ui,
                                &mut s_ref.state,
                                &mut s_ref.undo_stack,
                                g,
                                &s_ref.item_views,
                                self.label_color_fallback,
                                s_ref.group_views.get(&g.key),
                            );
                        }
                    }

                    // 3) 顶层 configs 中带 group 字段但未在任何 group.items 出现的项:
                    //    作为该 group 的"末尾补充项"渲染,保持 schema 文件声明顺序.
                    //    当前实现仅按文件顺序追加到所有 group 之后;若用户用 group 字段
                    //    想精确控制位置,推荐把项直接放进 group.items.
                    let orphan_grouped: Vec<&crate::schema::ConfigItem> = s_ref
                        .schema
                        .configs
                        .iter()
                        .filter(|i| i.group.is_some())
                        .filter(|i| !grouped_keys.contains(i.key.as_str()))
                        .collect();
                    for item in orphan_grouped {
                        if !item_ok(&item.key) {
                            continue;
                        }
                        // 用一个"无容器"的标记渲染(调用方不会复用 orphan 的样式,但
                        // item 自身的 preset/style 仍生效).
                        render_item(
                            ui,
                            &mut s_ref.state,
                            &mut s_ref.undo_stack,
                            item,
                            self.label_color_fallback,
                            s_ref.item_views.get(&item.key),
                        );
                        // ROUND-4 PERF-4:内联判断,省一次 fn call + matches!.
                        if matches!(item.divider_kind(), Some(DividerKind::Below)) {
                            render_horizontal_separator(ui, item);
                        }
                    }
                }
            }
            if s_ref.state.is_dirty() {
                s_ref.mark_dirty();
                s_ref.state.clear_dirty();
            }
        });
    }
    pub(super) fn any_schema_load_warning(&self) -> bool {
        self.sessions
            .values()
            .any(|s| s.schema_load_warning.is_some())
    }
}
