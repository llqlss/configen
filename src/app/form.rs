use crate::i18n::{t, t_fmt};
use crate::info;
use crate::io::SchemaSource;
use crate::schema::{DividerKind, SectionKind};
use crate::ui::{render_group, render_horizontal_separator, render_item};

use super::path_actions::path_label;
use super::{ConfigApp, SchemaSession};

/// 表单内容的 session 作用域盐.生产与测试共用同一对字面量,避免 id 推导漂移.
fn form_scope_salt(session: &str) -> (&'static str, &str) {
    ("configen_form", session)
}

impl ConfigApp {
    /// 渲染当前 active session 的中央面板内容;多 session 中,菜单只显示 active session 操作.
    /// 注意:不能持有 &mut SchemaSession 横跨 ui callback,因为 callback 内需要再 &mut self.
    /// 这里用 active_session_id 先快照,callback 内重新 get_mut.
    pub(super) fn render_active_form(&mut self, ui: &mut egui::Ui) {
        // 「全部展开 / 全部折叠」是一次性命令,**在这里 take 掉**而不是渲染完再清:
        // - 三条提前 return 的分支也各自消费掉它,不会漏到下一帧(下一帧才生效的
        //   话,会把用户手动折叠的分组又弹开);
        // - 不需要 main_loop 那边再配一句清理,放这儿是自洽的.
        let force_open: Option<bool> = self.force_groups_open.take();
        let lang = self.lang;
        let active_id = self.active.clone();
        let Some(id) = active_id else {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                if self.manifest.schemas.is_empty() {
                    // 真正没有 schema entry:提示用户怎么添加.
                    ui.heading(t(lang, "form.empty_manifest.heading"));
                    ui.add_space(8.0);
                    if self.manifest.edits_allowed() {
                        ui.label(t(lang, "form.empty_manifest.hint"));
                    } else {
                        ui.label(t(lang, "form.empty_manifest.locked"));
                        ui.label(t(lang, "form.empty_manifest.edit_manually"));
                    }
                } else {
                    // manifest 还有 entry，只是用户把所有 tab 都关了,引导去侧边栏.
                    ui.heading(t(lang, "form.no_tabs.heading"));
                    ui.add_space(8.0);
                    ui.label(t(lang, "form.no_tabs.hint"));
                }
            });
            return;
        };
        if !self.sessions.contains_key(&id) {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label(t(lang, "form.session_loading"));
            });
            return;
        }
        // 编辑缓冲按 session 分作用域(ui.scope_id() 在所有 tab 里是同一个值).
        crate::ui::set_render_scope(ui.ctx(), &id);
        // 一次性快照:把同一帧内所需的所有只读 session 字段(包括 ui hide 三态)
        // 收集到一个 tuple,避免 4 次 self.active_or_legacy_session() 重复查询。
        let (
            source_label,
            output_text,
            schema_path,
            output_path,
            hide_schema_path,
            hide_output_path,
        ) = {
            let s = self.sessions.get(&id).expect("checked above");
            let source_label = s.source.label(lang);
            // 源文件路径只在真有源文件时才有:内置 schema 是从字符串编出来的,
            // 没有路径可复制、也没有地方可定位.
            let schema_path = match &s.source {
                SchemaSource::File(p) => Some(p.clone()),
                SchemaSource::Builtin => None,
            };
            (
                source_label,
                match &s.output_path {
                    Some(p) => format!("output: {}", p.display()),
                    None => t(lang, "form.output_unset").to_string(),
                },
                schema_path,
                s.output_path.clone(),
                crate::schema::ui_hide_with_manifest(Some(&self.manifest), &s.schema, |u| {
                    u.hide_schema_path
                }),
                crate::schema::ui_hide_with_manifest(Some(&self.manifest), &s.schema, |u| {
                    u.hide_output_path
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
                t(lang, "form.builtin_notice"),
            );
        }
        if !hide_schema_path {
            ui.horizontal(|ui| {
                path_label(self, ui, &source_label, schema_path.as_deref());
            });
        }
        if !hide_output_path {
            ui.horizontal(|ui| {
                path_label(self, ui, &output_text, output_path.as_deref());
            });
        }

        // 过滤条(搜索 + 只看非默认值).放在 ScrollArea 之外,滚动时不跟着走.
        //
        // "只看非默认值" 是这条上的第二个条件,不是独立的开关:两者都会让字段凭空
        // 消失,而界面上没有任何提示是最糟的状态,所以必须共用同一条可见的过滤条,
        // 也共用同一个 × 一起关掉.
        //
        // `filter` 在这里算一次,下面 ScrollArea 里直接用同一份 —— 过滤条上要显示
        // 命中数,而它排在 ScrollArea 之前.**必须在输入框之后算**:egui 在
        // `ui.add(TextEdit)` 那一刻就把这一帧键入的字符落到查询词上了,先算会慢一帧.
        let mut filter: Option<crate::schema::SearchFilter> = None;
        if self.search_query.is_some() {
            let mut close_all = false;
            ui.horizontal(|ui| {
                ui.label(t(lang, "form.search_label"));
                if let Some(q) = self.search_query.as_mut() {
                    let resp = ui.add(
                        egui::TextEdit::singleline(q)
                            .hint_text(t(lang, "form.search_hint"))
                            .desired_width(220.0),
                    );
                    if self.search_focus_pending {
                        resp.request_focus();
                        self.search_focus_pending = false;
                    }
                }
                filter = (|| {
                    let q = self.search_query.as_deref()?;
                    let s = self.sessions.get(&id)?;
                    let mut f = crate::schema::SearchFilter::build(&s.schema, q)?;
                    // 被 hidden / show_when 藏起来的字段不参与渲染,也就不该算命中 ——
                    // 否则过滤条写着「命中 N 个字段」而正文一片空白.
                    f.retain_visible(&s.schema, &s.state);
                    Some(f)
                })();
                ui.checkbox(&mut self.only_modified, t(lang, "form.only_modified"));
                // 命中数.不显示 0:那一格由正文的「没有匹配的字段」说,而且
                // "仅组 label 命中、组内一个字段都没命中"时这个数会是 0 却画着整组.
                if let Some(n) = filter.as_ref().map(|f| f.hit_count()).filter(|n| *n > 0) {
                    ui.label(
                        egui::RichText::new(t_fmt(
                            lang,
                            "form.hit_count",
                            &[("n", &n.to_string())],
                        ))
                        .weak(),
                    );
                }
                // 用 `×`(U+00D7,Latin-1)而不是 `✕`(U+2715):后者在 configen 的
                // 字体链里**没有字形**,画出来是豆腐块方框 —— 看起来像"有个控件坏了"
                // 而不是"点这里关闭".`fonts::tests::ui_icon_glyphs_exist` 钉住这一点.
                if ui
                    .button("×")
                    .accessible_name(t(lang, "form.clear_search"))
                    .clicked()
                {
                    close_all = true;
                }
            });
            if close_all {
                // 两个条件一起关:只关搜索的话,「只看非默认值」会留在开着的状态
                // 而控制它的复选框已经随过滤条一起消失了.
                self.search_query = None;
                self.only_modified = false;
                filter = None;
            }
        }
        let only_modified: bool = self.only_modified;

        // 过滤条件一变,就把「命中所在的分组」强制展开.
        //
        // 不这么做的话搜索会**静默地少给结果**:组内任一字段命中就让整组照常渲染,
        // 但分组若正处于折叠态,命中的那条根本不画出来 —— 用户看到的是一片折叠的组
        // 标题,和「没有匹配的字段」在观感上没区别,而那句文案恰恰在暗示"真的一个都
        // 没命中".搜索正是用来找"不知道在哪"的字段的,这时候把命中藏起来是配置工具
        // 最不该有的行为.
        //
        // **只在过滤条件变化的那一次下发**,不是每帧都下发:每帧下发的话用户在搜索
        // 期间根本折叠不了分组(下一帧又被弹开).下发一次之后折叠状态照旧归用户.
        // 语义与 View 菜单的「展开全部分组」一致 —— 展开会**保持**,搜索关掉时不会
        // 自己收回去;想收回去用「折叠全部分组」.
        //
        // 比快照而不是挂在输入框的 `changed()` 上:`search_query` 有三条改写路径
        // (输入框本身、`Cmd/Ctrl+F` 开条、菜单里勾「只看非默认值」),挂在其中一条上
        // 就会有两条漏网.
        let prev_query = self.filter_snapshot.0.as_deref();
        if prev_query != self.search_query.as_deref()
            || self.filter_snapshot.1 != self.only_modified
            // 切 tab 也算"过滤条件变了":查询词是 app 级的,切过去还在;而每个 session
            // 的折叠状态各存各的 —— 不重跑一次,新 tab 里命中的字段会藏在它自己那份
            // 折叠状态里,搜索条说命中了,正文却只有几个折叠的组标题.
            || self.filter_snapshot.2.as_deref() != Some(id.as_str())
        {
            self.filter_snapshot = (
                self.search_query.clone(),
                self.only_modified,
                Some(id.clone()),
            );
            // 空的查询词不过滤任何东西(`SearchFilter::build` 对它返回 `None`),
            // 这时强制展开等于把用户手动折叠的分组全弹开 —— 只在真的会过滤时下发.
            let filtering = self
                .search_query
                .as_deref()
                .is_some_and(|q| !q.trim().is_empty())
                || self.only_modified;
            if filtering {
                // **下一帧生效**:函数开头那句 `take()` 已经跑过了.差一帧(≈16 ms)
                // 看不出来;而把 `take()` 挪到这儿会破坏开头注释里那条保证 ——
                // 提前 return 的分支也要消费掉命令,否则它会漏到下一帧去弹开分组.
                self.force_groups_open = Some(true);
                // 只展开还不够:命中埋在展开后的一长串字段里时,用户仍然得自己往下翻.
                // 交付点是 `ui::render_item_enabled`,**它自己要求那一刻字段确实命中**
                // (`search_hit`)才消费 —— 所以这里不必再判一次"有没有查询词":
                // 「只看非默认值」下发的那次会一直没人认领,下一帧照样什么都不做.
                crate::ui::arm_scroll_to_first_hit(ui.ctx());
            }
        }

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
        //
        // 这里**故意不虚拟化**(全仓没有 `show_rows` / `show_viewport`):成本确实 ∝ item 数,
        // 但 release 实测 ~4.8 µs/项,本仓最大的示例 schema 85 项 ≈ 0.4 ms/帧,占 16.7 ms
        // 预算不到 3%;悬崖在 2000 项上下.量具是 `tests/frame_cost_baseline_test.rs` ——
        // 真要管几千项配置,先重跑它拿当次的数,别照着这段注释推.
        // 给整个表单再套一层 session 作用域.`ScrollArea` 的 `id_salt` 只作用于
        // 滚动状态,不改内容 Ui 的 scope(见 ui.rs `set_render_scope` 的注释);
        // 不套的话 path / combo 等显式 id 在两个 tab 里完全相同,egui 按 Id 保留的
        // 焦点会把切 tab 后继续敲的字符送进另一个 tab,auto 模式还会立刻落盘.
        let _ = ui.push_id(form_scope_salt(id.as_str()), |ui| {
            egui::ScrollArea::vertical()
                // 必须按 session 分盐.egui 的 `ScrollArea` 把滚动偏移存在
                // `ui.make_persistent_id(id_salt)` 上,盐缺省是常量 `"scroll_area"` ——
                // **只由父 `Ui` 决定**.中央面板对所有 tab 恰好是同一个父 `Ui`,不区分的话
                // 所有 tab 共用一个偏移槽:从长 tab 滚到一半切到隔壁,对方也停在半截.
                // 加上盐之后语义变成「每个 tab 记住自己的位置」,切回来还回原位.
                // `tests::scroll_offset_does_not_leak_across_tabs` 钉住这两条.
                .id_salt(("configen_form_scroll", id.as_str()))
                // 水平方向必须 `auto_shrink = false`.egui 缺省是 `(true, true)`,而垂直滚动区
                // 在水平那一维走 `(false, true) => content_size.x`(egui 0.36
                // `scroll_area.rs` 求 `inner_size` 那段)—— 滚动区宽度**完全跟随内容**,不撑满
                // 可用宽度.字段全是 boolean 这种窄控件时内容自然宽只有窗口的一半,窗口再拉大
                // 滚动区也不变:纵向滚动条钉在原位、右侧一大片空白(actions-gallery 就是这样,
                // 它的 string 字段一加进来内容就够宽,症状反而消失)。竖直方向保持收缩,
                // 内容不足一屏时滚动区不占满剩余高度.
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let s_ref: &mut SchemaSession =
                        self.sessions.get_mut(&id).expect("checked above");
                    // `filter` 在过滤条之前就算好了(那里要显示命中数),这里直接用同一份.
                    // 命中集合交给渲染层标 label(见 `ui::set_search_hits`).
                    // 每帧重设一次:没有搜索时传 None,把上一帧的命中清掉.
                    crate::ui::set_search_hits(ui.ctx(), filter.as_ref());
                    // 「已修改 `*`」是 opt-in 的 schema 开关(见 `ui::set_modified_marker`).
                    // 同样每帧重设:manifest 多 session 下各 tab 的 schema 可以带着不同的值.
                    crate::ui::set_modified_marker(
                        ui.ctx(),
                        crate::schema::ui_show_with_manifest(
                            Some(&self.manifest),
                            &s_ref.schema,
                            |u| u.show_modified_marker,
                        ),
                    );
                    // 「只看非默认值」的命中集合(判定与遍历范围的取舍见 modified_keys 的文档).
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
                        ui.weak(t(lang, "form.no_items"));
                    } else if nothing_matches {
                        ui.weak(if only_modified {
                            t(lang, "form.no_modified")
                        } else {
                            t(lang, "form.no_match")
                        });
                    } else {
                        // source-order 渲染:parse 阶段从 raw 文本扫描顶层 configs /
                        // groups 的相对出现顺序,渲染按此顺序交错.仅当 `section_order`
                        // 被设置(从 raw 文件解析得到)时走新路径;`None` 时走既有
                        // legacy 3 阶段(原代码逐位搬过来),保证 default_schema() 与
                        // 程序构造的 schema 行为不变.
                        if let Some(section_order) = s_ref.schema.section_order.as_ref() {
                            // 每个 section 都线性扫一遍 configs / groups 是 O(N²) ——
                            // 量具实测 N=2000 时成本已经从 4.76 µs/项 抬到 8.40 µs/项。
                            // 先建两张索引表,查找降 O(1)。
                            let configs_by_key: std::collections::HashMap<
                                &str,
                                &crate::schema::ConfigItem,
                            > = s_ref
                                .schema
                                .configs
                                .iter()
                                .map(|i| (i.key.as_str(), i))
                                .collect();
                            let groups_by_key: std::collections::HashMap<
                                &str,
                                &crate::schema::ConfigGroup,
                            > = s_ref
                                .schema
                                .groups
                                .as_ref()
                                .map(|gs| gs.iter().map(|g| (g.key.as_str(), g)).collect())
                                .unwrap_or_default();
                            for sec in section_order {
                                match sec {
                                    SectionKind::Config(key) => {
                                        let Some(item) = configs_by_key.get(key.as_str()).copied()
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
                                            self.lang,
                                        );
                                        // ROUND-4 PERF-4:内联判断,省一次 fn call + matches!.
                                        if matches!(item.divider_kind(), Some(DividerKind::Below)) {
                                            render_horizontal_separator(ui, item);
                                        }
                                    }
                                    SectionKind::Group(key) => {
                                        let Some(g) = groups_by_key.get(key.as_str()).copied()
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
                                            force_open,
                                            self.lang,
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
                            //    已在 group.items 声明的 key 跳过:group 版本赢,
                            //    否则同一字段会画两遍,state 却只有一份.
                            for item in s_ref.schema.configs.iter().filter(|i| i.group.is_none()) {
                                if grouped_keys.contains(item.key.as_str()) {
                                    continue;
                                }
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
                                    self.lang,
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
                                        force_open,
                                        self.lang,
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
                                    self.lang,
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
        });
    }
    pub(super) fn any_schema_load_warning(&self) -> bool {
        self.sessions
            .values()
            .any(|s| s.schema_load_warning.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::LEGACY_SCHEMA_ID;
    use crate::app::test_frame::RunUiHeadless;
    use crate::app::test_support::{rendered_texts, shows};
    use crate::state::AppState;
    use egui::scroll_area::State as ScrollState;
    use egui::{IdSalt, Rect, pos2, vec2};

    /// 中央滚动区的 `id_salt`.实现与测试共用同一对字面量 —— 这就是二者的契约.
    fn form_scroll_salt(session: &str) -> (&'static str, &str) {
        ("configen_form_scroll", session)
    }

    /// 表单内容 Ui 的 scope(生产代码用 `ui.push_id(form_scope_salt(id))` 创建).
    ///
    /// `push_id` → `UiBuilder::id_salt` 先包一层 `IdSalt::new`,`Id::with` 内部
    /// 再包一层 —— 与下面 ScrollArea 同样的双层哈希,测试必须照抄.
    fn form_scope_id(ui: &egui::Ui, session: &str) -> egui::Id {
        ui.scope_id().with(IdSalt::new(form_scope_salt(session)))
    }

    /// 复现 `ScrollArea` 落在哪个状态 Id 上.
    ///
    /// 这里有个 egui 0.35 的坑:`ScrollArea` 拿到盐后**先**包一层
    /// `IdSalt::new`(`id_salt.unwrap_or_else(|| IdSalt::new("scroll_area"))`
    /// 与 `id_salt(impl AsIdSalt) { IdSalt::new(x) }` 两处),`Id::with` 内部
    /// **又**包一层 —— 是双层哈希.所以测试里必须照抄这层包裹:
    /// `ui.make_persistent_id("scroll_area")` 与真正无盐 `ScrollArea` 的 Id
    /// **不相等**(探针实测),差的就是这一层.
    fn form_scroll_id(ui: &egui::Ui, session: &str) -> egui::Id {
        form_scope_id(ui, session).with(IdSalt::new(form_scroll_salt(session)))
    }

    /// 显式给视口 —— `RawInput::screen_rect` 缺省是"无限大",任何内容都塞得下,
    /// 滚动条永不出现,量出来的 offset 恒为 0.
    fn input() -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            ..Default::default()
        }
    }

    /// 在视口中心滚一格.0.37 起 `scroll_area::State.offset` 私有,滚动位置只能通过
    /// 真实滚轮事件改变 —— 这也是更接近用户行为的测法.
    fn wheel(delta_y: f32) -> egui::RawInput {
        egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(pos2(200.0, 150.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, delta_y),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::default(),
                },
            ],
            ..input()
        }
    }

    /// n 个 string 字段的 schema —— 保证内容高于 300 px 视口,滚动才有意义.
    fn tall_schema(n: usize) -> crate::schema::ConfigSchema {
        let items: Vec<String> = (0..n)
            .map(|i| format!(r#"{{"key":"k{i}","label":"K {i}","type":"string","default":""}}"#))
            .collect();
        crate::schema::parse_schema(&format!(r#"{{"configs":[{}]}}"#, items.join(",")))
    }

    /// 两个 session,内容同高(都滚得动),初始 active = legacy.
    fn app_with_two_sessions() -> ConfigApp {
        let mut app = ConfigApp::new_for_test();
        for id in [LEGACY_SCHEMA_ID, "other"] {
            let schema = tall_schema(120);
            let state = AppState::from_schema(&schema);
            app.sessions.insert(
                id.to_string(),
                SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state),
            );
        }
        app.open_tabs.insert("other".to_string());
        app.active = Some(LEGACY_SCHEMA_ID.to_string());
        app
    }

    /// 跑一帧 `render_active_form`,并把 A / B / 缺省共享槽三个 Id 带出来.
    fn run_frame(app: &mut ConfigApp, ctx: &egui::Context) -> (egui::Id, egui::Id, egui::Id) {
        run_frame_with(app, ctx, input())
    }

    /// 同 [`run_frame`],但可以注入输入事件(滚动位置现在只能通过真实输入改变).
    fn run_frame_with(
        app: &mut ConfigApp,
        ctx: &egui::Context,
        raw: egui::RawInput,
    ) -> (egui::Id, egui::Id, egui::Id) {
        let mut ids = None;
        let _ = ctx.run_ui_headless(raw, |ui| {
            ids = Some((
                form_scroll_id(ui, LEGACY_SCHEMA_ID),
                form_scroll_id(ui, "other"),
                // egui `ScrollArea` 不给盐时用的缺省盐(见 scroll_area.rs
                // `id_salt.unwrap_or_else(|| IdSalt::new("scroll_area"))`).
                ui.make_persistent_id(IdSalt::new("scroll_area")),
            ));
            app.render_active_form(ui);
        });
        ids.expect("run_ui 必跑闭包")
    }

    /// 把这一帧真正画出来的文本全捞出来.
    ///
    /// 分组展开后会多出组内字段的 label 与取值,折叠时只剩组标题 —— 这是从外部能
    /// 观察到的最直接的开合证据.比去猜 `CollapsingHeader` 内部那个由「标题文本 +
    /// 父 Ui」双重哈希出来的 Id 靠谱得多.
    /// 一个可折叠分组(3 个组内字段)+ 1 个顶层字段.
    ///
    /// `transition_ms = 0` 是为了让展开/折叠**同帧生效**:默认 0.2 s 的过渡会让刚展开
    /// 的分组只画出一条高度近 0 的缝,egui 随后按裁剪矩形把里面的文字全跳过,统计出来
    /// 的文本数不变,断言就失去意义.
    fn schema_with_collapsible_group() -> crate::schema::ConfigSchema {
        crate::schema::parse_schema(
            r#"{
                "motion": { "transition_ms": 0 },
                "configs": [
                    {"key":"top","label":"顶层字段","type":"string","default":""}
                ],
                "groups": [{
                    "key":"g","label":"分组","collapsible":true,"default_open":false,
                    "items":[
                        {"key":"a","label":"组内甲","type":"string","default":""},
                        {"key":"b","label":"组内乙","type":"string","default":""},
                        {"key":"c","label":"组内丙","type":"string","default":""}
                    ]
                }]
            }"#,
        )
    }

    /// 把给定 schema 装进 legacy session.调用方负责在渲染前跑一次 `apply_theme`,
    /// 让 schema 里的 `transition_ms: 0` 真的落到 ctx 上(否则 0.2 s 的过渡会让刚展开的
    /// 分组只画出一条高度近 0 的缝,里面的文字被裁剪掉,断言失去意义).
    fn app_with_schema(schema: crate::schema::ConfigSchema) -> ConfigApp {
        let mut app = ConfigApp::new_for_test();
        let state = AppState::from_schema(&schema);
        app.sessions.insert(
            LEGACY_SCHEMA_ID.to_string(),
            SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state),
        );
        app.active = Some(LEGACY_SCHEMA_ID.to_string());
        app.theme_applied = false;
        app
    }

    fn render_and_collect(app: &mut ConfigApp, ctx: &egui::Context) -> Vec<String> {
        let out = ctx.run_ui_headless(input(), |ui| {
            app.render_active_form(ui);
        });
        rendered_texts(&out.shapes)
    }

    /// 切到英文之后,表单区那几处界面文案都是英文.
    ///
    /// 与既有那些中文断言配对 —— 它们钉的是"中文下画对了",而一个把 `lang` 参数
    /// 丢在地上、永远读中文表的实现照样能让它们全绿.
    ///
    /// 只断言**界面自己的**文案,不断言字段 label:那是 schema 文件里的数据,作者
    /// 写的中文就该原样显示(见 `form.builtin_notice` 那条注释里的同一个道理).
    #[test]
    fn the_form_speaks_english_when_asked_to() {
        let ctx = egui::Context::default();

        // 没有 active session 时的空状态.
        let mut empty = ConfigApp::new_for_test();
        empty.active = None;
        empty.lang = crate::i18n::Lang::En;
        let texts = render_and_collect(&mut empty, &ctx);
        assert!(shows(&texts, "The manifest is empty"), "{texts:?}");
        assert!(
            !shows(&texts, "manifest 为空"),
            "英文界面里还画着中文空状态:{texts:?}"
        );

        // 有 schema、搜索条开着时的过滤条.
        let mut app = app_with_schema(schema_with_collapsible_group());
        app.lang = crate::i18n::Lang::En;
        app.search_query = Some(String::new());
        let texts = render_and_collect(&mut app, &ctx);
        assert!(shows(&texts, "Search:"), "搜索标签没跟着切:{texts:?}");
        assert!(
            shows(&texts, "field name / key / description"),
            "搜索提示没跟着切:{texts:?}"
        );
        assert!(
            shows(&texts, "Only non-default"),
            "「只看非默认值」没跟着切:{texts:?}"
        );
    }

    /// 长在**控件里面**的那几个字也随语言走 —— 它们不在字段的 label/description 上,
    /// 所以前一条测试碰不到:列表的「+ 添加一项」「删除」、键值行的「键」占位符.
    ///
    /// 这几处上一轮被漏掉了 —— 扫描守门当时只扫 `src/app/`,而它们的代码在 `src/ui.rs`.
    #[test]
    fn the_widgets_speak_english_too() {
        let ctx = egui::Context::default();
        let schema = crate::schema::parse_schema(
            r#"{"configs":[
                {"key":"hosts","label":"Hosts","type":"string_list","default":["a"]},
                {"key":"envs","label":"Envs","type":"key_value","default":{"A":"1"}}
            ]}"#,
        );
        let mut app = app_with_schema(schema);
        app.lang = crate::i18n::Lang::En;
        let texts = render_and_collect(&mut app, &ctx);

        for expected in ["+ Add a row", "Remove"] {
            assert!(shows(&texts, expected), "「{expected}」没跟着切:{texts:?}");
        }
        // `form.kv.key`(键值行的「键」占位符)断言不到:它只在**键那一格为空**时
        // 才画,而那种状态同时会挂上「键不能为空」的红字 —— 两个都用同一个 key 的
        // 分支,靠 `form.kv.key_empty` 那条渲染断言覆盖即可,这里不重复造第二种触发.
        for leaked in ["+ 添加一项", "删除", "键"] {
            assert!(
                !shows(&texts, leaked),
                "英文界面里还画着中文「{leaked}」:{texts:?}"
            );
        }
    }

    /// 一条都没命中时,英文界面给的是英文的空结果提示.
    ///
    /// 单独一条:「没有匹配的字段」和「没有已修改的字段」是**两个**分支,只看其中
    /// 一条的话,另一条漏接在渲染测试里完全隐形.
    #[test]
    fn the_english_empty_state_says_so_in_english() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_collapsible_group());
        app.lang = crate::i18n::Lang::En;

        app.search_query = Some("绝不可能命中的查询词".to_string());
        let texts = render_and_collect(&mut app, &ctx);
        assert!(shows(&texts, "No matching fields"), "{texts:?}");
        assert!(!shows(&texts, "没有匹配的字段"), "{texts:?}");

        app.search_query = None;
        app.only_modified = true;
        let texts = render_and_collect(&mut app, &ctx);
        assert!(shows(&texts, "No modified fields"), "{texts:?}");
        assert!(!shows(&texts, "没有已修改的字段"), "{texts:?}");
    }

    /// 搜索只命中**当前看不见**的字段时,正文与提示必须一致.
    ///
    /// 被 `show_when` 藏起来的字段本来就不渲染,却仍算进「命中 N 个字段」——
    /// 于是用户面前是一块空白正文 + 一个说"命中了一个"的数字,而「没有匹配的字段」
    /// 那句(判定看 `is_empty`)也不会出现.搜索正是用来找"不知道在哪"的字段的,
    /// 这时候给出一个自相矛盾的界面最糟.
    #[test]
    fn searching_only_hidden_fields_reports_no_match_instead_of_a_blank_panel() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(crate::schema::parse_schema(
            r#"{
                "motion": { "transition_ms": 0 },
                "configs": [
                    {"key":"parent","label":"父开关","type":"boolean","default":false},
                    {"key":"child","label":"子项","type":"string","default":"",
                     "show_when":{"key":"parent","equals":true}}
                ]
            }"#,
        ));
        app.apply_theme(&ctx);

        app.search_query = Some("子项".to_string());
        let texts = render_and_collect(&mut app, &ctx);
        assert!(
            shows(&texts, "没有匹配的字段"),
            "正文是空的,必须有一句解释:{texts:?}"
        );
        assert!(
            !texts.iter().any(|t| t.contains("命中")),
            "看不见的字段不该出现在命中数里:{texts:?}"
        );

        // 条件满足 → 字段真的画出来,那句提示不能留着.
        app.active_or_legacy_session_mut()
            .unwrap()
            .state
            .set("parent", serde_json::json!(true));
        let texts = render_and_collect(&mut app, &ctx);
        assert!(
            shows(&texts, "子项"),
            "条件满足后命中的字段要画出来:{texts:?}"
        );
        assert!(
            !shows(&texts, "没有匹配的字段"),
            "有命中时不该说没有匹配:{texts:?}"
        );
    }

    /// 「只看非默认值」同理:只有**看不见**的字段非默认时,正文空白就得说清楚.
    ///
    /// 改动落在 `ui::modified_keys` —— 它此前不看可见性,一个被 `show_when` 藏起来的
    /// 非默认字段就能让「结果为空」判成「有结果」,正文一片空白而没有任何提示.
    #[test]
    fn only_modified_with_only_hidden_differences_says_none_are_modified() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(crate::schema::parse_schema(
            r#"{
                "motion": { "transition_ms": 0 },
                "configs": [
                    {"key":"parent","label":"父开关","type":"boolean","default":false},
                    {"key":"child","label":"子项","type":"string","default":"base",
                     "show_when":{"key":"parent","equals":true}}
                ]
            }"#,
        ));
        app.apply_theme(&ctx);
        // child 非默认,但 parent = false → 看不见.
        app.active_or_legacy_session_mut()
            .unwrap()
            .state
            .set("child", serde_json::json!("changed"));
        app.only_modified = true;

        let texts = render_and_collect(&mut app, &ctx);
        assert!(
            shows(&texts, "没有已修改的字段"),
            "正文是空的,必须有一句解释:{texts:?}"
        );

        // 条件满足 → 字段画出来,那句提示不能留着.
        app.active_or_legacy_session_mut()
            .unwrap()
            .state
            .set("parent", serde_json::json!(true));
        let texts = render_and_collect(&mut app, &ctx);
        assert!(
            shows(&texts, "子项"),
            "可见且已修改的字段要画出来:{texts:?}"
        );
        assert!(
            !shows(&texts, "没有已修改的字段"),
            "有命中时不该说没有已修改:{texts:?}"
        );
    }

    /// 搜索条件下**切 tab**:新 tab 里命中的分组也要展开.
    ///
    /// `search_query` 是 app 级的,切 tab 不会清掉;而"强制展开 + 滚到命中"只在
    /// 查询词 / 只看非默认值变化时下发一次(见 `filter_snapshot`).于是从 A 切到 B 后,
    /// B 里命中的字段若正好在折叠的分组里就**画不出来** —— 搜索条说命中了,
    /// B 却只有几个折叠的组标题,和「没有匹配的字段」在观感上没区别.
    #[test]
    fn switching_tabs_with_an_active_search_expands_matching_groups() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        for (id, label) in [(LEGACY_SCHEMA_ID, "组内甲"), ("other", "组内乙")] {
            let schema = crate::schema::parse_schema(&format!(
                r#"{{
                    "motion": {{ "transition_ms": 0 }},
                    "groups": [{{
                        "key":"g","label":"分组","collapsible":true,"default_open":false,
                        "items":[{{"key":"k","label":"{label}","type":"string","default":""}}]
                    }}]
                }}"#
            ));
            let state = AppState::from_schema(&schema);
            app.sessions.insert(
                id.to_string(),
                SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state),
            );
        }
        app.open_tabs.insert("other".to_string());
        app.active = Some(LEGACY_SCHEMA_ID.to_string());
        // `apply_theme` 在 theme_applied=true 时直接返回 —— 不让它落地,
        // `transition_ms: 0` 就不会生效,展开动画会把这帧的组体裁成 0 高.
        app.theme_applied = false;
        app.apply_theme(&ctx);

        // 先跑一帧基线(组处于折叠态),与既有搜索测试同款顺序.
        let _ = render_and_collect(&mut app, &ctx);
        // 两个 tab 都命中的查询词.
        app.search_query = Some("组内".to_string());
        // 强制展开是**下一帧**生效(见 render_active_form 开头那句 take),跑两帧.
        let _ = render_and_collect(&mut app, &ctx);
        let texts = render_and_collect(&mut app, &ctx);
        assert!(shows(&texts, "组内甲"), "A 里命中的分组该展开:{texts:?}");

        // 切到 B:同一个查询词,B 的分组仍是折叠的 —— 必须跟着展开.
        app.active = Some("other".to_string());
        let _ = render_and_collect(&mut app, &ctx);
        let texts = render_and_collect(&mut app, &ctx);
        assert!(
            shows(&texts, "组内乙"),
            "切到 B 后命中的字段必须画出来(不能只剩折叠的组标题):{texts:?}"
        );
    }

    /// 某段文字这一帧有没有被画出来.
    /// 两个 label 相同、key 不同的分组**不能共用折叠状态**.
    ///
    /// `CollapsingHeader::new(text)` 的 Id 是从**标题文本**算出来的(egui 自己的文档就
    /// 提醒过要显式给 `id_salt`),而 configen 的 `render_group` 一直没给.后果是手写
    /// schema 里出现两个同名分组时,折叠一个另一个跟着动 —— 而且第二组的 `default_open`
    /// 会被第一组覆盖.
    #[test]
    fn groups_with_the_same_label_do_not_share_fold_state() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(crate::schema::parse_schema(
            r#"{
                "motion": { "transition_ms": 0 },
                "groups": [
                    {"key":"g1","label":"重名分组","collapsible":true,"default_open":true,
                     "items":[{"key":"a1","label":"甲组字段","type":"string","default":""}]},
                    {"key":"g2","label":"重名分组","collapsible":true,"default_open":false,
                     "items":[{"key":"b1","label":"乙组字段","type":"string","default":""}]}
                ]
            }"#,
        ));
        app.apply_theme(&ctx);

        let texts = render_and_collect(&mut app, &ctx);
        assert!(
            shows(&texts, "甲组字段"),
            "default_open = true 的那一组应展开"
        );
        assert!(
            !shows(&texts, "乙组字段"),
            "同名的另一组 `default_open = false`,不该被第一组的状态带成展开"
        );
    }

    /// 折叠状态在两个 tab 之间不许串台 —— 结构依据是 form 区最外层
    /// `push_id(form_scope_salt)` 给 CollapsingHeader 的盐分了 session;R-33 问
    /// 「多 session 丢失/串台」,这条钉住的是串台那一半.
    #[test]
    fn collapse_state_does_not_leak_across_sessions() {
        let ctx = egui::Context::default();
        let mut app = ConfigApp::new_for_test();
        for id in [LEGACY_SCHEMA_ID, "other"] {
            let schema = schema_with_collapsible_group();
            let state = AppState::from_schema(&schema);
            app.sessions.insert(
                id.to_string(),
                SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state),
            );
        }
        app.open_tabs.insert("other".to_string());
        app.active = Some(LEGACY_SCHEMA_ID.to_string());
        app.apply_theme(&ctx);

        // A 侧:菜单「全部展开」一 帧.
        app.force_groups_open = Some(true);
        let texts_a = render_and_collect(&mut app, &ctx);
        assert!(shows(&texts_a, "组内甲"), "A 里应展开:{texts_a:?}");

        // 切到 B:同 key 同 label,但不许被 A 的展开状态带着走.
        app.active = Some("other".to_string());
        let texts_b = render_and_collect(&mut app, &ctx);
        assert!(
            !shows(&texts_b, "组内甲"),
            "B 的同 key 分组被 A 的展开状态串台:{texts_b:?}"
        );

        // 切回 A:展开状态仍在,没有被 B 的默认值拽回去.
        app.active = Some(LEGACY_SCHEMA_ID.to_string());
        let texts_a2 = render_and_collect(&mut app, &ctx);
        assert!(
            shows(&texts_a2, "组内甲"),
            "A 的展开状态应保留:{texts_a2:?}"
        );
    }

    /// reload(s.schema 整体换代)不许把折叠/展开状态弄丢 —— 状态住在以 session
    /// scope 分盐的 egui memory 里,与 schema 对象无关;这条把「reload 后展开被清掉」
    /// 那半疑问从外部可观察层面灰掉.
    #[test]
    fn fold_state_survives_schema_swap_in_place() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_collapsible_group());
        app.apply_theme(&ctx);

        app.force_groups_open = Some(true);
        assert!(shows(&render_and_collect(&mut app, &ctx), "组内甲"));

        // 与 schema_reload.rs 的就地换代同形:换一个**新解析的** schema 对象,
        // session 本体不动.
        if let Some(s) = app.sessions.get_mut(LEGACY_SCHEMA_ID) {
            s.schema = schema_with_collapsible_group();
        }
        assert!(
            shows(&render_and_collect(&mut app, &ctx), "组内甲"),
            "换代后展开状态丢失"
        );
    }

    /// **回归主线**:View 菜单的「全部展开 / 折叠」必须真的开合所有当前渲染的分组,
    /// 而且只生效**一帧** —— 命令残留会把用户下一帧手动折叠的分组又弹开.
    #[test]
    fn expand_all_and_collapse_all_take_effect_for_exactly_one_frame() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_collapsible_group());
        app.apply_theme(&ctx);

        let collapsed = render_and_collect(&mut app, &ctx);
        assert!(shows(&collapsed, "分组"), "组标题任何状态下都该可见");
        assert!(
            !shows(&collapsed, "组内甲"),
            "default_open = false,首帧不该画出组内字段"
        );

        // 展开全部
        app.force_groups_open = Some(true);
        let expanded = render_and_collect(&mut app, &ctx);
        assert!(shows(&expanded, "组内甲"), "展开全部后组内字段应可见");
        assert!(shows(&expanded, "组内丙"), "组内所有字段都该展开");
        assert!(
            app.force_groups_open.is_none(),
            "一次性命令必须在渲染那一帧被 take 掉,不能留到下一帧"
        );

        // 命令已消费:再渲染一帧,egui 自己维护的展开状态要保持住.
        assert!(
            shows(&render_and_collect(&mut app, &ctx), "组内甲"),
            "命令消费掉之后分组应保持展开,不该自己弹回去"
        );

        // 折叠全部
        app.force_groups_open = Some(false);
        let recollapsed = render_and_collect(&mut app, &ctx);
        assert!(
            !shows(&recollapsed, "组内甲"),
            "折叠全部后组内字段应重新隐藏"
        );
        assert!(shows(&recollapsed, "分组"), "组标题仍应在");
    }

    /// **回归主线**:搜索命中的字段落在**折叠**的分组里时,必须让用户看见.
    ///
    /// 修之前:组内任一字段命中就让整组照常渲染,但分组若正折叠着,命中的那条根本
    /// 不画出来 —— 用户看到的是一片折叠的组标题,和「没有匹配的字段」在观感上没
    /// 区别,而那句文案恰恰在暗示"真的一个都没命中".搜索正是用来找"不知道在哪"的
    /// 字段的,这时候把命中藏起来是配置工具最不该有的行为.
    #[test]
    fn searching_expands_groups_that_contain_hits() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_collapsible_group());
        app.apply_theme(&ctx);

        let first = render_and_collect(&mut app, &ctx);
        assert!(shows(&first, "分组"), "前提:组标题任何状态下都可见");
        assert!(
            !shows(&first, "组内甲"),
            "前提:该组 `default_open = false`,首帧是折叠的"
        );

        app.search_query = Some("组内乙".to_string());
        // 第一帧只是把"条件变了"记进快照并下发命令;命令在**下一帧**才被 take 掉
        // (开头那句 `take()` 已经跑过了,见 `render_active_form` 的注释).
        let _ = render_and_collect(&mut app, &ctx);
        let after = render_and_collect(&mut app, &ctx);
        // 断言的是**同组另一条**字段,不是查询词本身:搜索框会把查询词原文画出来,
        // `rendered_texts` 连它一起收 —— 断言 `shows("组内乙")` 永远为真,
        // 一开始就是这么写错的(实测:把实现删掉测试照样绿).
        // 组内任一字段命中就让整组照常渲染,所以「组内甲」出现 = 整个组真的展开了.
        assert!(
            shows(&after, "组内甲"),
            "搜索命中的字段被折叠的分组藏起来了 —— 用户会以为没搜到"
        );
    }

    /// 过滤条要报命中数 —— 光看下划线是数不出"一共命中了几个"的.
    #[test]
    fn the_filter_bar_reports_the_hit_count() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_collapsible_group());
        app.apply_theme(&ctx);

        app.search_query = Some("组内".to_string());
        let texts = render_and_collect(&mut app, &ctx);
        assert!(
            shows(&texts, "命中 3 个字段"),
            "过滤条没报命中数(该组三条都命中):{texts:?}"
        );
    }

    /// 命中数为 0 时不报 0.
    ///
    /// 两个理由:`0 个字段`与正文那句「没有匹配的字段」重复;而且"仅组 label 命中、
    /// 组内一个字段都没命中"时这个数会是 0,屏幕上却画着整组 —— 自相矛盾.
    #[test]
    fn the_filter_bar_hides_a_zero_hit_count() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_collapsible_group());
        app.apply_theme(&ctx);

        // 「分组」只命中组的 label,组内三条字段一条都不命中.
        app.search_query = Some("分组".to_string());
        let _ = render_and_collect(&mut app, &ctx);
        let texts = render_and_collect(&mut app, &ctx);
        assert!(
            shows(&texts, "组内甲"),
            "前提:仅组 label 命中时整组照常渲染(断言用的是组内字段,不是查询词本身)"
        );
        assert!(
            !shows(&texts, "命中 0 个字段"),
            "画着整组却报「命中 0 个字段」:{texts:?}"
        );
    }

    /// 对照组:`Cmd/Ctrl+F` 只是打开搜索条,不该把用户折叠的分组全弹开.
    ///
    /// 空查询词不过滤任何东西(`SearchFilter::build` 对它返回 `None`),这时下发
    /// 强制展开等于凭空改动用户看不见的布局.
    #[test]
    fn opening_the_search_bar_does_not_expand_collapsed_groups() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_collapsible_group());
        app.apply_theme(&ctx);

        // `Cmd/Ctrl+F` 的写法就是塞一个空串(见 app::keyboard).
        app.search_query = Some(String::new());
        let _ = render_and_collect(&mut app, &ctx);
        let after = render_and_collect(&mut app, &ctx);
        assert!(
            !shows(&after, "组内甲"),
            "空的搜索词什么都没过滤,不该把折叠的分组弹开"
        );
    }

    /// 搜索期间用户手动折叠了某个组,下一帧不能被又弹开.
    ///
    /// 这条钉的是"**只在过滤条件变化时下发一次**"这个约束:改成每帧下发实现更短,
    /// 但那样用户在搜索期间根本折叠不了分组 —— 折叠动作下一帧就被撤销.
    #[test]
    fn a_manual_collapse_during_a_search_sticks() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_collapsible_group());
        app.apply_theme(&ctx);

        app.search_query = Some("组内".to_string());
        let _ = render_and_collect(&mut app, &ctx);
        assert!(
            shows(&render_and_collect(&mut app, &ctx), "组内甲"),
            "前提:搜索已经把该组展开"
        );

        // 用户点折叠 —— 等价于菜单那条一次性命令.
        app.force_groups_open = Some(false);
        let _ = render_and_collect(&mut app, &ctx);
        // 查询词没变,再渲染两帧都不该把它弹回来.
        let _ = render_and_collect(&mut app, &ctx);
        let after = render_and_collect(&mut app, &ctx);
        assert!(
            !shows(&after, "组内甲"),
            "搜索期间手动折叠的分组被下一帧又弹开了 —— 过滤条件并没有变"
        );
    }

    /// 「命中埋在长分组深处」的 schema:分组默认折叠,组内 60 个字段,查询词
    /// 只命中**最后一个**.
    ///
    /// 60 × 单行高度远超测试视口(400×300,见 [`input`]),命中的那条一定在视野
    /// 之外 —— 不滚的话展开跟没展开一样,用户还是得自己往下翻.
    /// `transition_ms = 0` 同 [`schema_with_collapsible_group`]:让展开同帧到位,
    /// 否则要多等几帧才轮到"字段第一次被画出来".
    fn schema_with_tall_group() -> crate::schema::ConfigSchema {
        let items: Vec<String> = (0..60)
            .map(|i| format!(r#"{{"key":"a{i}","label":"组内 {i}","type":"string","default":""}}"#))
            .collect();
        crate::schema::parse_schema(&format!(
            r#"{{
                "motion": {{ "transition_ms": 0 }},
                "configs": [{{"key":"top","label":"顶层字段","type":"string","default":""}}],
                "groups": [{{
                    "key":"g","label":"长分组","collapsible":true,"default_open":false,
                    "items":[{}]
                }}]
            }}"#,
            items.join(",")
        ))
    }

    /// **回归主线**:命中的字段在分组深处时,光展开还不够 —— 得把视野滚过去.
    ///
    /// 修之前:搜索把命中的分组展开了,但视图还停在组标题上方.命中的字段确实
    /// 画出来了(所以 `shows` 那类断言全绿),只是在屏幕外 —— 用户看到的是一屏
    /// 与查询词无关的组内字段,和"没搜到"仍然难分辨.搜索的**全部意义**就是
    /// 免去"自己找",展开却不滚动等于只做了一半.
    #[test]
    fn searching_scrolls_the_first_hit_into_view() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_tall_group());
        app.apply_theme(&ctx);
        let (a_id, _, _) = run_frame(&mut app, &ctx);
        assert_eq!(offset_of(&ctx, a_id), 0.0, "前提:起始停在顶部");

        app.search_query = Some("组内 59".to_string());
        // 第 1 帧只记快照 + 下发;第 2 帧分组才被 `force_groups_open` 展开,命中的
        // 字段那一刻才第一次被画出来,滚动标记也在那一帧交付.之后 egui 按自己的
        // 时长(默认 0.1~0.3 s)把偏移补间过去,所以要跑到它到位为止 ——
        // 40 帧 ≈ 0.66 s(测试里 `predicted_dt` 恒为 1/60),足够走完最长的那档.
        for _ in 0..40 {
            run_frame(&mut app, &ctx);
        }
        let offset = offset_of(&ctx, a_id);
        assert!(
            offset > 500.0,
            "命中的字段在第 60 行,视野却几乎没动(offset={offset}) —— 展开与滚动只做了一半"
        );
    }

    /// 撤销要把**被改的那个字段**滚进视野.
    ///
    /// toast 已经写出字段名与新旧值,但"看得见"比"读得到"快 —— 大 schema 里滚到
    /// 下面改了两处再按 `Cmd+Z`,用户此刻唯一想知道的就是"改的是哪一条".
    ///
    /// 按键必须在**同一个 pass 里**注入:`arm_scroll_to_item` 只认同 pass 生效,而
    /// 真实运行时 `handle_keyboard_input` 本来就在 `ui()` 里面跑.
    #[test]
    fn undo_scrolls_the_changed_field_into_view() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_tall_group());
        app.apply_theme(&ctx);
        // 分组默认折叠,先展开 —— 等同于用户点开它.折叠着的字段根本画不出来,
        // 也就没有"滚过去"可言.
        app.force_groups_open = Some(true);
        let (a_id, _, _) = run_frame(&mut app, &ctx);
        let _ = run_frame(&mut app, &ctx);
        assert_eq!(offset_of(&ctx, a_id), 0.0, "前提:起始停在顶部");

        // 改最长分组里的最后一条,入撤销栈.
        {
            let s = app.sessions.values_mut().next().unwrap();
            s.state
                .set_with_undo(&mut s.undo_stack, "a59", serde_json::json!("x"));
        }

        // Cmd+Z:同一个 pass 里处理按键 + 渲染表单.
        let mut press = input();
        press.events = vec![
            egui::Event::ModifiersChanged(egui::Modifiers::COMMAND),
            egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            },
        ];
        let _ = ctx.run_ui_headless(press, |ui| {
            crate::app::keyboard::handle_keyboard_input(&mut app, ui.ctx());
            app.render_active_form(ui);
        });

        // egui 按自己的时长(默认 0.1~0.3 s)把偏移补间过去,跑到它到位为止.
        for _ in 0..40 {
            run_frame(&mut app, &ctx);
        }
        let offset = offset_of(&ctx, a_id);
        assert!(
            offset > 500.0,
            "撤销后视野没滚到被改的那条字段(offset={offset}) —— 用户还是得自己找"
        );
    }

    /// 对照组:滚动标记是**一次性**的,不是每帧重申.
    ///
    /// 每帧重申实现更短,但那样用户在搜索期间根本滚不动 —— 手一松就被拽回命中
    /// 那条.这条和 [`a_manual_collapse_during_a_search_sticks`] 是同一个约束的
    /// 两面:展开状态归用户,滚动位置同样归用户.
    #[test]
    fn a_manual_scroll_during_a_search_sticks() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_tall_group());
        app.apply_theme(&ctx);
        let (a_id, _, _) = run_frame(&mut app, &ctx);

        app.search_query = Some("组内 59".to_string());
        for _ in 0..40 {
            run_frame(&mut app, &ctx);
        }
        assert!(offset_of(&ctx, a_id) > 500.0, "前提:搜索确实把视野滚下去了");

        // 用户自己滚回顶部(正向滚轮把偏移推小,到底即 0).
        run_frame_with(&mut app, &ctx, wheel(5000.0));
        for _ in 0..40 {
            run_frame(&mut app, &ctx);
        }
        assert_eq!(
            offset_of(&ctx, a_id),
            0.0,
            "过滤条件没变,却把用户手动滚开的视野又拽了回去"
        );
    }

    /// 一行 text shape 的顶边 y,按子串匹配(取最靠上的那个).
    fn y_of(shapes: &[egui::epaint::ClippedShape], needle: &str) -> f32 {
        crate::app::test_support::top_of(
            &crate::app::test_support::rendered_text_tops(shapes),
            needle,
        )
        .unwrap_or_else(|| panic!("这一帧没画出 {needle:?}"))
    }

    fn render_tops(app: &mut ConfigApp, ctx: &egui::Context) -> Vec<egui::epaint::ClippedShape> {
        ctx.run_ui_headless(input(), |ui| {
            app.render_active_form(ui);
        })
        .shapes
    }

    /// 一个 `show_when` 控制的字段 + 它后面的一行.
    ///
    /// `transition_ms` 显式给 —— 缺省时 `apply_theme` 会保持 egui 内置的 0.2 s,
    /// 测试里显式写出来才能把"补间时长"这件事钉死在断言里.
    fn schema_with_conditional_row(transition_ms: u32) -> crate::schema::ConfigSchema {
        crate::schema::parse_schema(&format!(
            r#"{{
                "motion": {{ "transition_ms": {transition_ms} }},
                "configs": [
                    {{"key":"toggle","label":"开关","type":"boolean","default":false}},
                    {{"key":"guarded","label":"受控字段","type":"string","default":"",
                      "show_when": {{ "key":"toggle", "equals": true }}}},
                    {{"key":"tail","label":"尾巴","type":"string","default":""}}
                ]
            }}"#
        ))
    }

    /// **回归主线**:`show_when` 翻转时,被它顶下去的字段**补间**过去,不是瞬跳.
    ///
    /// 瞬跳的问题不在难看,在**危险**:条件字段出现的那一瞬间,它下面所有字段
    /// 凭空下移一整行,而用户的鼠标还停在原来的坐标上 —— 正要点的那一项已经被
    /// 换成了别的.补间给了眼睛(和手)一个跟得上的过程.
    #[test]
    fn toggling_show_when_animates_the_height() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_conditional_row(200));
        app.apply_theme(&ctx);

        // 条件不满足:受控字段不画,尾巴停在最上面.
        let hidden_y = y_of(&render_tops(&mut app, &ctx), "尾巴");

        // 条件满足.
        app.sessions
            .get_mut(LEGACY_SCHEMA_ID)
            .expect("session")
            .state
            .set("toggle", serde_json::json!(true));
        // 第 1 帧是"量高度"的那一帧:它此前从没被完整画过,没有可补间的高度,
        // 只能先不占空间地量一次(见 `render_item_enabled`)。
        let measuring_y = y_of(&render_tops(&mut app, &ctx), "尾巴");
        assert_eq!(
            measuring_y, hidden_y,
            "量高度那一帧不该占空间,否则第一次显示还是硬跳"
        );
        // 第 2 帧起才有高度可补间,t 还远不到 1 —— 尾巴**不该**直接跳到最终位置。
        let mid_y = y_of(&render_tops(&mut app, &ctx), "尾巴");

        // 跑到补间结束(0.2 s,测试里 dt 恒为 1/60).
        let mut full_y = mid_y;
        for _ in 0..20 {
            full_y = y_of(&render_tops(&mut app, &ctx), "尾巴");
        }

        assert!(
            full_y > hidden_y + 1.0,
            "受控字段显示后应当把尾巴顶下去(hidden={hidden_y}, full={full_y})"
        );
        assert!(
            mid_y > hidden_y && mid_y < full_y,
            "尾巴在补间途中就该走了一部分,却直接到了 {mid_y}(起点 {hidden_y},终点 {full_y})—— \
             这说明高度是瞬跳的,没有补间"
        );
    }

    /// 对照组:`transition_ms = 0` 时回到"要么全画要么不占空间"的老行为.
    ///
    /// 这是 `motion.transition_ms` 的既有语义(`= 0` 即瞬切),补间不能把它吃掉:
    /// 老 schema 写 0 就是为了让开合不生动画,show_when 的显隐同样得听它的.
    #[test]
    fn transition_ms_zero_keeps_show_when_instant() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(schema_with_conditional_row(0));
        app.apply_theme(&ctx);

        let hidden_y = y_of(&render_tops(&mut app, &ctx), "尾巴");
        app.sessions
            .get_mut(LEGACY_SCHEMA_ID)
            .expect("session")
            .state
            .set("toggle", serde_json::json!(true));
        let after_y = y_of(&render_tops(&mut app, &ctx), "尾巴");

        // 直接到位,中间没有"走了一半"的那一帧.
        assert!(
            after_y > hidden_y + 1.0,
            "transition_ms = 0 时该一帧到位(hidden={hidden_y}, after={after_y})"
        );
        let again_y = y_of(&render_tops(&mut app, &ctx), "尾巴");
        assert_eq!(after_y, again_y, "transition_ms = 0 时不该有任何中间态");
    }

    /// **回归主线**:带 `pattern` 的空字段不该一打开就挂红字.
    ///
    /// 空串在几乎所有正则下都不匹配 —— 于是「pattern 只作提示」的字段只要默认值
    /// 写 `""`,打开应用第一屏就能看见「与格式不符」,而用户什么都还没做.
    /// 本仓库自己的 `examples/schema.example.toml` 就是这么个状态(`api_token`),
    /// 用户照抄示例就照抄了这条假报错.
    ///
    /// 断言的是**渲染出来的红字**,不是 `pattern_match_error` 的返回值:这条 bug
    /// 的全部危害都在"用户看得见"上,只测函数等于绕开了它真正出错的地方.
    #[test]
    fn a_pattern_field_with_an_empty_value_shows_no_error() {
        let ctx = egui::Context::default();
        let mut app = app_with_schema(crate::schema::parse_schema(
            r#"{
                "configs": [{
                    "key":"token","label":"令牌","type":"string","default":"",
                    "placeholder":"sk-xxxxxxxx","pattern":"^sk-[A-Za-z0-9_-]+$"
                }]
            }"#,
        ));
        app.apply_theme(&ctx);

        let texts = render_and_collect(&mut app, &ctx);
        assert!(shows(&texts, "令牌"), "前提:字段本身要画出来");
        assert!(
            !shows(&texts, "与格式不符"),
            "空字段一打开就报格式错 —— 用户还没输入任何东西"
        );

        // 对照组:真填了不合规的值,红字必须照常出现(别把校验整个关掉).
        app.sessions
            .get_mut(LEGACY_SCHEMA_ID)
            .expect("session")
            .state
            .set("token", serde_json::json!("乱填的"));
        let texts = render_and_collect(&mut app, &ctx);
        assert!(
            shows(&texts, "与格式不符"),
            "填了不合规的值却不再提示 —— 这条豁免被写成「永远不报」了"
        );
    }

    fn offset_of(ctx: &egui::Context, id: egui::Id) -> f32 {
        ScrollState::load(ctx, id)
            .unwrap_or_else(|| panic!("{id:?} 上没有滚动状态"))
            .clamped_offset()
            .y
    }

    /// **回归主线**:切 tab 不得沿用上一个 tab 的滚动偏移.
    ///
    /// 修之前中央 `ScrollArea` 没有 `id_salt`,所有 tab 落在同一个状态槽:
    /// 从 A 滚到一半切到 B,B 也停在半截.
    #[test]
    fn scroll_offset_does_not_leak_across_tabs() {
        let mut app = app_with_two_sessions();
        let ctx = egui::Context::default();

        let (a_id, b_id, shared_id) = run_frame(&mut app, &ctx);
        assert!(
            ScrollState::load(&ctx, a_id).is_some(),
            "A 渲染后,滚动状态应落在 A 自己的槽位里"
        );
        assert!(
            ScrollState::load(&ctx, shared_id).is_none(),
            "中央滚动区不该再用 egui 的缺省共享槽位 —— 那就是所有 tab 串台的成因"
        );

        // 把 A 滚下去一段.
        run_frame_with(&mut app, &ctx, wheel(-300.0));
        for _ in 0..40 {
            run_frame(&mut app, &ctx);
        }
        assert!(offset_of(&ctx, a_id) > 0.0, "前提:A 确实滚下去了");
        let a_offset = offset_of(&ctx, a_id);

        // 切到 B.
        app.active = Some("other".to_string());
        run_frame(&mut app, &ctx);
        assert_eq!(
            offset_of(&ctx, b_id),
            0.0,
            "刚切过来的 tab 必须停在顶部,不能继承上一个 tab 的滚动位置"
        );

        // 切回 A:A 自己的位置还在 —— 这是「每个 tab 记住自己的位置」,不是「切 tab 就重置」.
        app.active = Some(LEGACY_SCHEMA_ID.to_string());
        run_frame(&mut app, &ctx);
        assert_eq!(
            offset_of(&ctx, a_id),
            a_offset,
            "切回 A 应恢复 A 自己的滚动位置"
        );
    }

    /// 两个 session,同名 `key_value` 且当前值相同 —— 编辑缓冲最容易串台的形状.
    fn app_with_two_kv_sessions() -> ConfigApp {
        let mut app = ConfigApp::new_for_test();
        for id in [LEGACY_SCHEMA_ID, "other"] {
            let schema = crate::schema::parse_schema(
                r#"{"configs":[{"key":"env","label":"环境变量","type":"key_value",
                    "default":{"PATH":"/usr/bin"}}]}"#,
            );
            let state = AppState::from_schema(&schema);
            app.sessions.insert(
                id.to_string(),
                SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state),
            );
        }
        app.open_tabs.insert("other".to_string());
        app.active = Some(LEGACY_SCHEMA_ID.to_string());
        app
    }

    fn run_ui(app: &mut ConfigApp, ctx: &egui::Context, raw: egui::RawInput) -> egui::FullOutput {
        ctx.run_ui_headless(raw, |ui| app.render_active_form(ui))
    }

    fn at_time(t: f64, events: Vec<egui::Event>) -> egui::RawInput {
        egui::RawInput {
            time: Some(t),
            events,
            ..input()
        }
    }

    fn delete_buttons(out: &egui::FullOutput) -> usize {
        crate::app::test_support::rendered_text_rects(&out.shapes)
            .iter()
            .filter(|(t, _)| t == "删除")
            .count()
    }

    /// **回归主线**:key_value 的半截输入缓冲不得跨 tab 共享.
    ///
    /// 缓冲 id 原先是 `Id::unique(("configen_kv_edit", item.key))`,所有 session
    /// 共用一个槽.在 A 里加一行空键(非法 → 不提交),切到 B 时 B 会读到 A 的草稿:
    /// 用户在 B 里把它补全,写进去的就是 A 的输入.
    #[test]
    fn key_value_edit_buffer_does_not_leak_across_tabs() {
        let mut app = app_with_two_kv_sessions();
        let ctx = egui::Context::default();

        // 两帧铺底,量出「+ 添加一项」的位置.
        let _ = run_ui(&mut app, &ctx, at_time(1.0, vec![]));
        let out = run_ui(&mut app, &ctx, at_time(1.1, vec![]));
        let at = crate::app::test_support::center_of_label(
            &crate::app::test_support::rendered_text_rects(&out.shapes),
            "+ 添加一项",
        )
        .expect("添加按钮必须画出来");
        let btn = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let _ = run_ui(
            &mut app,
            &ctx,
            at_time(
                1.2,
                vec![egui::Event::PointerMoved(at), btn(true), btn(false)],
            ),
        );
        // 点完的下一帧才画出新行.
        let out = run_ui(&mut app, &ctx, at_time(1.3, vec![]));
        assert_eq!(delete_buttons(&out), 2, "A 里加了一行,应看到两个删除按钮");
        // 空键 → 整批非法 → 不提交,只有 A 的缓冲里多了这一行.
        assert_eq!(
            app.sessions[LEGACY_SCHEMA_ID].state.get("env"),
            Some(&serde_json::json!({"PATH": "/usr/bin"})),
            "非法行不该写进 state"
        );

        app.active = Some("other".to_string());
        for t in [1.4, 1.5] {
            let out = run_ui(&mut app, &ctx, at_time(t, vec![]));
            assert_eq!(
                delete_buttons(&out),
                1,
                "B 只有自己的一行;A 的半截编辑不该跟过来"
            );
        }
    }

    // =========================================================================
    // 中央滚动区撑满可用宽度
    // =========================================================================

    /// 窗口变宽时,中央滚动区(连同它的纵向滚动条)必须跟着变宽.
    ///
    /// 钉住 `.auto_shrink([false, true])`:egui 缺省 `(true, true)` 会让垂直滚动区在**水平**
    /// 那一维按内容宽走，字段全是 boolean 这种窄控件时内容自然宽只有窗口一半，窗口拉大
    /// 滚动条也不动、右侧一片空白(`examples/schema.actions-gallery.toml` 当年就是这样,
    /// 加进一个 string 字段反而"修好了"—— 那只是内容够宽了).所以这里**必须用 boolean**,
    /// 用 `string` 会吃满整行,测试在缺了这行修复时照样绿.
    ///
    /// 量的是**滚动条把手的 x**:内容宽本身不随窗口变,只有滚动区的外框会变.
    #[test]
    fn the_central_scroll_area_fills_the_available_width() {
        let items: Vec<String> = (0..30)
            .map(|i| {
                format!(r#"{{"key":"k{i}","label":"K {i}","type":"boolean","default":false}}"#)
            })
            .collect();
        let mut app = app_with_schema(crate::schema::parse_schema(&format!(
            r#"{{"configs":[{}]}}"#,
            items.join(",")
        )));
        let ctx = egui::Context::default();
        let mut bar_x = |width: f32| -> f32 {
            let out = ctx.run_ui_headless(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 300.0))),
                    ..Default::default()
                },
                |ui| app.render_active_form(ui),
            );
            let mut rects = Vec::new();
            fn walk(shape: &egui::Shape, out: &mut Vec<egui::Rect>) {
                match shape {
                    egui::Shape::Rect(r) => out.push(r.rect),
                    egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                    _ => {}
                }
            }
            for c in &out.shapes {
                walk(&c.shape, &mut rects);
            }
            rects
                .iter()
                .filter(|r| r.width() <= 12.0 && r.height() > 40.0)
                .map(|r| r.center().x)
                .reduce(f32::max)
                .expect("内容高于视口时应当画出纵向滚动条")
        };
        let narrow = bar_x(400.0);
        let wide = bar_x(900.0);
        assert!(
            wide - narrow > 400.0,
            "窗口从 400 拉到 900 宽,滚动条应跟着右移 ~500 点,实际 {narrow} → {wide}"
        );
    }

    // =========================================================================
    // `[ui] show_modified_marker` 的接线
    // =========================================================================

    /// 单字段 schema,`ui` 段由调用方给(不给就是「没写 `[ui]`」).
    fn app_with_marker_schema(ui_json: Option<&str>) -> ConfigApp {
        let ui = ui_json
            .map(|j| format!(r#""ui": {j},"#))
            .unwrap_or_default();
        let raw = format!(
            r#"{{ {ui} "configs": [{{"key":"level","label":"日志级别","type":"integer","default":3}}] }}"#
        );
        app_with_schema(crate::schema::parse_schema(&raw))
    }

    /// 把 legacy session 的值改掉,让它离开 `default`.
    fn dirty_legacy_session(app: &mut ConfigApp) {
        app.sessions
            .get_mut(LEGACY_SCHEMA_ID)
            .expect("legacy session")
            .state
            .set("level", serde_json::json!(7));
    }

    /// schema 里打开开关 → 改过的字段 label 末尾真的出现 `*`.
    ///
    /// 走完整链路(parse → session → `render_active_form` → `labelled_with_key`),
    /// 钉住的是**接线**:开关值从 schema 一路传到 `ui::set_modified_marker`.
    /// 少任何一环(没读字段 / 没调 setter / `labelled_with_key` 没查标记),
    /// 星号都不会出现,而单测渲染层的那些用例照样全绿.
    #[test]
    fn show_modified_marker_true_reaches_the_label() {
        let ctx = egui::Context::default();
        let mut app = app_with_marker_schema(Some(r#"{ "show_modified_marker": true }"#));
        dirty_legacy_session(&mut app);

        let texts = render_and_collect(&mut app, &ctx);
        assert!(
            shows(&texts, "日志级别 *"),
            "schema 打开开关后 label 应带星号,实际渲染:{texts:?}"
        );
    }

    /// 没写 `[ui]` → 默认关闭,改过也不带星号.
    #[test]
    fn show_modified_marker_defaults_off_end_to_end() {
        let ctx = egui::Context::default();
        let mut app = app_with_marker_schema(None);
        dirty_legacy_session(&mut app);

        let texts = render_and_collect(&mut app, &ctx);
        assert!(shows(&texts, "日志级别"), "label 本身要照常画");
        assert!(
            !shows(&texts, "日志级别 *"),
            "缺省关闭时不该有星号,实际渲染:{texts:?}"
        );
    }

    /// manifest 顶层 `ui` 段整段覆盖 schema 那份 —— 与其它工作区级覆盖同语义.
    ///
    /// manifest 的 `ui` 没写这个字段时 serde 补 `false`,所以整段接管后星号消失.
    /// 这条同时钉住「整段覆盖而非逐字段合并」这个刻意的选择.
    #[test]
    fn manifest_ui_overrides_schema_for_show_modified_marker() {
        let ctx = egui::Context::default();
        let mut app = app_with_marker_schema(Some(r#"{ "show_modified_marker": true }"#));
        app.manifest.ui = Some(crate::schema::UiConfig::default());
        dirty_legacy_session(&mut app);

        let texts = render_and_collect(&mut app, &ctx);
        assert!(
            !shows(&texts, "日志级别 *"),
            "manifest 的 ui 段应整段覆盖 schema 那份,实际渲染:{texts:?}"
        );
    }

    /// 中央面板顶部那两行真的接了手势 —— 双击 `output:` 行能把路径复制走.
    ///
    /// 验的是**接线**:手势逻辑本身在 `path_actions` 里单测过了,但"form.rs 这两行
    /// 到底有没有走 `path_label`"是那些单测看不见的 —— 换回裸 `ui.label` 它们全绿,
    /// 而用户双击就没反应了.这也正是"四处一致"这个需求最容易漏掉的一环.
    #[test]
    fn the_output_path_line_copies_on_double_click() {
        let ctx = egui::Context::default();
        let schema_file = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("examples/schema.example.json");
        let output = std::env::temp_dir().join("configen-gesture-fixture.json");
        let schema = crate::schema::parse_schema(r#"{"configs":[]}"#);
        let state = AppState::from_schema(&schema);
        let mut app = ConfigApp::new_for_test();
        app.sessions.insert(
            LEGACY_SCHEMA_ID.to_string(),
            SchemaSession::new_with_state(
                schema,
                SchemaSource::File(schema_file),
                Some(output.clone()),
                state,
            ),
        );
        app.active = Some(LEGACY_SCHEMA_ID.to_string());

        let at = {
            let out = ctx.run_ui_headless(input(), |ui| app.render_active_form(ui));
            let rects = crate::app::test_support::rendered_text_rects(&out.shapes);
            // 400 pt 画布放不下这条临时路径,显示的是「output: …/结尾」—— 按前缀找,
            // 顺手钉住"从开头省略、保留结尾"这个行为.
            let (shown, rect) = rects
                .iter()
                .find(|(t, _)| t.starts_with("output:"))
                .expect("没画出 output 行");
            assert!(
                shown.starts_with("output: …"),
                "路径过长时应从开头省略,实际:{shown}"
            );
            assert!(
                shown.ends_with("configen-gesture-fixture.json"),
                "省略开头后必须保留结尾的文件名,实际:{shown}"
            );
            rect.center()
        };

        // 两下点击,间隔 0.02 s(远小于 `max_double_click_delay`) —— 每帧都带上
        // `PointerButton` 里那份 `modifiers`,否则 egui 会用它覆盖当前修饰键状态.
        let mut copied = Vec::new();
        for (t, pressed) in [(1.0, true), (1.02, false), (1.04, true), (1.06, false)] {
            let out = ctx.run_ui_headless(
                egui::RawInput {
                    time: Some(t),
                    events: vec![
                        egui::Event::PointerMoved(at),
                        egui::Event::PointerButton {
                            pos: at,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::default(),
                        },
                    ],
                    ..input()
                },
                |ui| app.render_active_form(ui),
            );
            copied.extend(out.platform_output.commands.iter().filter_map(|c| match c {
                egui::OutputCommand::CopyText(s) => Some(s.clone()),
                _ => None,
            }));
        }

        assert_eq!(
            copied,
            vec![output.display().to_string()],
            "双击 output 行应当把该路径复制到剪贴板"
        );
    }
}
