use egui::{
    Align, ComboBox, DragValue, Layout, Margin, Response, RichText, Stroke, StrokeKind, TextEdit,
    Ui, Vec2,
};
use serde_json::Value;

use crate::i18n::{Lang, t, t_fmt};
use crate::schema::{
    AlignKind, ConfigGroup, ConfigItem, ConfigType, PathKind, WidthStrategy,
    build_item_frame_from_style, format_color_hex, parse_color, parse_color_rgba,
    resolve_group_style,
};
use crate::state::{AppState, UndoStack};

/// 在两个 [`egui::Color32`] 之间做线性插值(线性 RGB).
/// `t ∈ [0, 1]`:`t = 0` → `from`,`t = 1` → `to`.
/// egui 0.35 没有内置 `Color32::lerp`,用 4 行手写替代,避免引第三方库.
/// 用于 `motion.hover_ms > 0` 时 hover 背景色 / 边框色的平滑过渡,
/// 以及 `motion.focus_ms > 0` 时侧边栏选中行的高亮过渡(`src/app/sidebar.rs`).
pub(crate) fn lerp_color32(from: egui::Color32, to: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = (from.r() as f32 + (to.r() as f32 - from.r() as f32) * t) as u8;
    let g = (from.g() as f32 + (to.g() as f32 - from.g() as f32) * t) as u8;
    let b = (from.b() as f32 + (to.b() as f32 - from.b() as f32) * t) as u8;
    let a = (from.a() as f32 + (to.a() as f32 - from.a() as f32) * t) as u8;
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// 字段命令按钮的待处理点击队列在 egui memory 里的 key.
///
/// `render_actions` 写入,app 在 update 循环里读出并清空.
/// 用 `Vec<(String, usize)>` 表示"按下时 item key + action index".
pub const ACTION_CLICK_KEY: &str = "configen_action_clicks";

/// `render_actions` 在 `ItemAction.confirm = true` 时写入.
/// 同样的 (item_key, action_idx) 格式,但走"先弹确认框,确认后才执行"路径.
pub const ACTION_CONFIRM_KEY: &str = "configen_action_confirms";

/// 「选择…」按钮被点击时写入的待处理队列,元素是 [`PathPick`].
///
/// 对话框种类(`file` / `directory` / `save_file`)与扩展名过滤由 app 层从 schema
/// 反查,队列里不重复编码这份信息 —— 少了它就不会出现"队列里的种类与 schema 不一致".
pub const PATH_PICK_KEY: &str = "configen_path_picks";

/// 一次路径选择请求:`(配置项 key, 行下标)`.
///
/// 行下标只有 `type: "string_list"` 会填(表示"改第几行"),其余字段恒为 `None`.
///
/// 这里**不带 session id**:渲染函数拿不到 app,而只有激活的 session 会被渲染,
/// 所以出队时(`ConfigApp::poll_path_picks`)取 active 就是用户点按钮那一刻那个 tab.
pub type PathPick = (String, Option<usize>);

// ============================================================================
// 渲染入口
// ============================================================================

/// 渲染单个配置项.
/// 控件变更时通过 `set_with_undo` 记录单字段撤销数据(无变化不入栈).
/// 每个配置项整行任意位置右键都能"重置为默认".
/// 若 item 配置了 `actions`,在控件右侧追加命令按钮,与 `with_size` 作用域
/// 内其他控件共用同一字号栈,保证行内视觉一致.
///
/// 样式定制链路:
/// 1. `hidden == true` → 直接跳过,完全不渲染也不占空间
/// 2. `preset` → 解析为 [`ItemResolvedStyle`];字段级样式覆盖之
/// 3. `emphasis` → label 字号按 scale 缩放(strong=1.10 / weak=0.92)
/// 4. `align` → 水平对齐
/// 5. `disabled == true` → 控件整体灰显(语义对齐 egui::Ui::disable)
/// 6. `accent` → 行左侧色条
/// 7. `tooltip` → 替换默认 "key: `<key>`" hover
///
/// 渲染一个配置项;`disabled = true` 时整个控件在禁用作用域里画.
///
/// 禁用必须在这一层做,而不是留给调用方:[`render_group`] 曾经自己
/// `ui.scope(|ui| ui.disable())`,而顶层字段走的是 `app/form.rs` 的另外三处
/// `render_item` 调用,那里没人做这件事 —— 结果是顶层字段的 `disabled`
/// 被静默忽略,作者写了锁却拿到一个可编辑的控件.
pub fn render_item(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    if item.disabled {
        ui.scope(|ui| {
            ui.disable();
            render_item_enabled(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                view,
                lang,
            );
        });
    } else {
        render_item_enabled(
            ui,
            state,
            undo_stack,
            item,
            label_color_fallback,
            view,
            lang,
        );
    }
}

fn render_item_enabled(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    let visible = item.is_visible(state);
    if item.show_when.is_none() {
        // 没有 show_when → 可见性在运行期不会变(`hidden` 是 schema 静态属性,
        // `is_visible` 对它恒为 false),没有"翻转"可补间.不进动画那一套:
        // 每帧每项省掉一次 id 推导 + 一次 animation_manager 查表 —— 大 schema
        // 下这是每帧上千次的固定开销.
        if visible {
            render_item_row(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                view,
                lang,
            );
        }
        return;
    }
    // 补间时长不在这里读 `motion.transition_ms`:它早被 `app::apply_theme` 写进
    // `Style::animation_time`(见 `app/mod.rs` 那段注释),`animate_bool_responsive`
    // 自己就认这个值.写成 0 时它退化成二值(实现里 `animation_time = 0` 会让
    // 除法得 inf → 直接取目标值),整条补间路径自然变回"要么全画要么不画",
    // 不需要再加一个分支去特判.
    //
    // 首次见到这个 id 时 egui 直接把当前值初始化成**目标值**(animation_manager
    // `animate_bool` 的 `None` 分支返回 `end`),所以打开应用不会看到所有
    // show_when 字段一起"长出来".
    let anim_id = ui
        .scope_id()
        .with(("configen_item_visibility", item.key.as_str()));
    let t = ui.ctx().animate_bool_responsive(anim_id, visible);
    if t <= 0.0 {
        // 与改动前一致:不画、不占空间,state 中的值保留.
        return;
    }
    let height_id = anim_id.with("h");

    // 完全显示 —— **不需要**高度,直接画,顺手把自然高度记下来备用.
    //
    // 缓存只在这一支和下面的过渡支里写.一开始只在这一支写是不够的:字段**第一次
    // 显示**时缓存必然是空的(它此前一直是 t = 0,从没画过),于是整个淡入过程都落进
    // "没有缓存"的兜底分支,高度从头到尾都是满的 —— 动画等于没有.实测就是这么错的.
    if t >= 1.0 {
        let h = render_item_row(
            ui,
            state,
            undo_stack,
            item,
            label_color_fallback,
            view,
            lang,
        );
        ui.ctx().data_mut(|d| d.insert_temp(height_id, h));
        return;
    }

    // ---- 过渡途中 ----
    let Some(full_h) = ui.ctx().data(|d| d.get_temp::<f32>(height_id)) else {
        // 第一次显示它,还没有可补间的高度.**先量一帧不占空间**:用与
        // `width: auto` 那条路同一套 `sizing_pass + invisible`,画一遍但既不落屏
        // 也不参与交互,只为拿到自然高度.
        //
        // 这一帧不 advance 游标,所以字段晚 16 ms 出现;而少了它,第一次显示就只能
        // 整行弹出来 —— "先量一帧"是这两者里唯一能同时保住"有动画"和"不跳"的做法.
        // `transition_ms = 0` 时 t 直接从 0 到 1,走的是上面那一支,量都不用量.
        let mut probe = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(ui.available_rect_before_wrap())
                .sizing_pass()
                .invisible(),
        );
        let h = render_item_row(
            &mut probe,
            state,
            undo_stack,
            item,
            label_color_fallback,
            view,
            lang,
        );
        ui.ctx().data_mut(|d| d.insert_temp(height_id, h));
        return;
    };
    let shown = (full_h * t).round().max(0.0);
    let slot = ui.cursor();
    // 内容按**自然高度**画,再把绘制裁到 `shown` —— 而不是压缩内容:
    // 压缩会让每行的 TextEdit / 按钮在过场中变形.
    //
    // 用 `new_child` 而不是 `scope_builder`:`new_child` 给子 ui 一个**独立的
    // Placer**(egui ui.rs:263 `Placer::new(...)`),子 ui 长多高都不会回写到父 ui;
    // `scope_builder` 会把子 ui 的 min_rect 并回父 ui,那就得反过来把父 ui 的游标
    // 改小 —— 而 `force_set_min_rect` 是 `pub(crate)`,够不着.这里改成
    // "自己画、自己 advance",父 ui 只为这一行让出 `shown` 这么多.
    let mut child = ui.new_child(egui::UiBuilder::new());
    {
        let mut clip = child.clip_rect();
        clip.max.y = clip.max.y.min(slot.top() + shown);
        child.set_clip_rect(clip);
        // 高度补间路上顺带淡入淡出.少了它,过场中那一行是"被刀切掉一半"的样子
        // ——文字从中间断掉、输入框只剩上边缘,看着像画坏了而不是"正在出现".
        child.multiply_opacity(t);
    }
    let h = render_item_row(
        &mut child,
        state,
        undo_stack,
        item,
        label_color_fallback,
        view,
        lang,
    );
    // 过场中内容自己也可能变高变矮(比如它内部还有别的 show_when),顺手更新缓存,
    // 免得下一次过场用的还是旧高度.
    ui.ctx().data_mut(|d| d.insert_temp(height_id, h));
    ui.advance_cursor_after_rect(egui::Rect::from_min_size(
        slot.min,
        egui::vec2(slot.width(), shown),
    ));
}

/// 画一行字段并返回它的自然高度(含 `margin` 撑开的外边距).
///
/// 返回值只给 [`render_item_enabled`] 的高度补间用 —— 淡出的那一帧内容已经被
/// 裁掉,只能靠上一帧完整渲染时记下的高度.
fn render_item_row(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) -> f32 {
    // view: 由 SchemaSession 提供的预解析结果(preset 合并 + 所有 *_kind() + parse_color),
    // 跳过每帧每项的字符串解析与颜色解析.None 时按 item 实时计算,保持向后兼容.
    let owned_view;
    let v: &crate::schema::ItemResolvedView = match view {
        Some(v) => v,
        None => {
            owned_view = crate::schema::ItemResolvedView::for_item(item);
            &owned_view
        }
    };
    let resolved = v.style;
    // ROUND-4 PERF-6:frame 在 ItemResolvedView::item_frame 预构建(schema 层
    //   for_item_inner 时一次构造),渲染层直接 clone 字段,跳过
    //   `Frame::new() + 链式 fill/stroke/corner_radius/inner_margin` 构造.
    let frame = v.item_frame;
    let base_size = v.label_font_size;
    let emph_scale = v.emphasis_scale;
    let effective_size = combine_size(base_size, emph_scale);
    let align = v.align;
    let width_strategy = v.width_strategy;
    let accent_color = v.accent_color;
    let accent_width = if accent_color.is_some() {
        v.accent_width
    } else {
        0.0
    };

    // frame 的 outer_margin 用 margin [top, bottom] 控制行间距;padding 用
    // resolve 后的 padding 控制内部留白.
    let outer = Margin {
        left: 0,
        right: 0,
        top: resolved.margin[0],
        bottom: resolved.margin[1],
    };
    let frame = frame.outer_margin(outer);

    // align / width 决定整行(同一行内所有 widget,包含色条 + body)在父容器
    // 内的水平位置和宽度.
    //
    // 关键实现细节:
    // - egui 的 `Layout::left_to_right` 主轴是水平,Align 控制垂直,不能直接用它
    //   控制"整行的水平位置".
    // - **`Layout::top_down(Align::Center)` 在 parent vertical layout 中也不能让
    //   horizontal 子项真正居中**:egui 的 `Layout::left_to_right` 在主轴上
    //   **写死用 `Align::LEFT`**(egui layout.rs:617),子 ui 内 horizontal widget
    //   永远从 max_rect.left 开始;加之 `allocate_ui_with_layout(desired=(0,0), ...)`
    //   在 parent `top_down(Align::Min)` 中算出的 child_rect 是 0-width 钉在左侧,
    //   没有"可居中的空间".
    // - 正确做法:
    //   - **fill** 模式:row 撑满父容器宽度,horizontal widget 占满 avail,
    //     视觉上"看起来"居中(虽然内部 widget 仍左对齐,因为没有空白所以看不出来).
    //     用 `allocate_ui_with_layout(available_width, top_down(Align::Center), ...)`
    //   - **auto** 模式:必须 **two-pass**:先用 sizing_pass 测量 row 实际宽度,
    //     再用 `scope_builder` + `Rect::from_min_size` 把 row 放在 **真正的居中位置**
    //     (align=center: center - measured_w/2;align=right: right - measured_w).
    //     see also egui 0.35 ui_builder.rs:146 (sizing_pass).
    //
    // measure pass 用 cloned state,避免测量副作用污染真实 state
    // (TextEdit 在 sizing_pass 下可能改 caret state,但 cloned state 不影响真实 state).
    let outer_layout = layout_for_align(align);
    let is_auto = matches!(width_strategy, WidthStrategy::Auto);

    // 用 Frame::begin / Frame::end 而不是 Frame::show,以便在 content_ui
    // 闭包内根据 hover 状态动态修改 frame.fill / frame.stroke,这样 hover 时的
    // 背景色/边框色不会"覆盖"在控件之上,而是作为 frame 自身的一部分被绘制.
    // (Frame::show 是 begin+end 的快捷方式,无法在闭包外修改 fill/stroke.)
    let mut prepared = frame.begin(ui);
    {
        let content_ui = &mut prepared.content_ui;
        with_size(content_ui, effective_size, |ui| {
            use crate::schema::AccentPosition;
            let accent_pos = v.accent_position;

            // 提取 row 渲染闭包:measure + real 两遍共用,保证测量和实际渲染
            // 完全一致(同一份 widget + spacing + 顺序).
            let render_row =
                |ui: &mut Ui, state: &mut AppState, undo: &mut UndoStack| match accent_pos {
                    AccentPosition::Left | AccentPosition::Right => {
                        ui.horizontal(|ui| {
                            if accent_pos == AccentPosition::Left {
                                render_accent_bar(ui, accent_color, accent_width, false);
                            }
                            render_item_body(ui, state, undo, item, label_color_fallback, v, lang);
                            if accent_pos == AccentPosition::Right {
                                render_accent_bar(ui, accent_color, accent_width, false);
                            }
                        });
                    }
                    AccentPosition::Top | AccentPosition::Bottom => {
                        ui.vertical(|ui| {
                            if accent_pos == AccentPosition::Top {
                                render_accent_bar(ui, accent_color, accent_width, true);
                            }
                            ui.horizontal(|ui| {
                                render_item_body(
                                    ui,
                                    state,
                                    undo,
                                    item,
                                    label_color_fallback,
                                    v,
                                    lang,
                                );
                            });
                            if accent_pos == AccentPosition::Bottom {
                                render_accent_bar(ui, accent_color, accent_width, true);
                            }
                        });
                    }
                };

            if is_auto {
                // ---- Two-pass:auto 模式必须 measure + place ----
                // Pass 1: sizing_pass 测 row 宽度.
                //
                // 注意:必须链上 .invisible(),否则 measure Ui 内的 ui.label / checkbox
                // 等 widget 会把 TextShape / Shape 写到与 Pass 2 共享的 painter 上,
                // 表现为"label 出现两次"(一份在 row 真实位置,一份粘在父 ui 左/上角).
                // 这是 egui 0.35 的拐点:sizing_pass() 自身只改 cross_justify / cross_align;
                // 只有 .invisible() 会 painter.set_invisible() 并设 fade_to_color = TRANSPARENT.
                // 同款模式见 egui 0.35 containers/area.rs:623-625.
                //
                // 用 cloned state 防止 TextEdit 等 widget 在 sizing_pass 下改 caret
                // state 污染真实 state.
                let measured_w = {
                    let mut measure_state = state.clone();
                    let mut measure_undo = UndoStack::new();
                    let mut measure_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(ui.available_rect_before_wrap())
                            .sizing_pass()
                            .invisible(), // 必须:否则 measure pass 的 label / shape 泄到可视输出
                    );
                    render_row(&mut measure_ui, &mut measure_state, &mut measure_undo);
                    measure_ui.min_rect().width()
                };

                // Pass 2: 按 align 计算目标 x,在 row_rect 内实际渲染.
                let avail = ui.available_rect_before_wrap();
                let target_x = match align {
                    AlignKind::Left => avail.left(),
                    AlignKind::Center => 0.5 * (avail.left() + avail.right()) - 0.5 * measured_w,
                    AlignKind::Right => avail.right() - measured_w,
                };
                // 用 ui.cursor().top() 作为起点,高度由内容决定(INFINITY 让 egui
                // 自然按 row 内容高度扩展,不会算出负 height).
                let row_top = ui.cursor().top();
                let row_rect = egui::Rect::from_min_size(
                    egui::Pos2::new(target_x, row_top),
                    egui::Vec2::new(measured_w, f32::INFINITY),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(row_rect)
                        .layout(egui::Layout::left_to_right(egui::Align::Min)),
                    |ui| {
                        render_row(ui, state, undo_stack);
                    },
                );
            } else {
                // ---- Fill:保留旧路径 ----
                // horizontal widget 占满 avail 看起来"居中"(实际是左对齐但无空白).
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 0.0),
                    outer_layout,
                    |ui| {
                        render_row(ui, state, undo_stack);
                    },
                );
            }
            // 控件下方 description(若设置).放 frame 内让背景色覆盖到 description 行.
            render_description(ui, item, lang);
            render_pattern_error(ui, item, state, lang);
        });
    }

    // ---- hover 状态:若有 hover_background / hover_border_color 且鼠标悬停,
    // 切换 frame 自身的 fill / stroke(在 frame.end() 绘制前),这样背景色和
    // 边框色会作为 frame 的一部分被绘制,而不会覆盖在控件(label/checkbox 等)之上.
    // 这也修复了 BUG1:之前用 painter_at 在 frame 之外画 rect 覆盖了所有内部控件.
    //
    // ghost preset:无 hover_background 时也自动注入 hovered.bg_fill,
    // 实现"默认透明,鼠标悬停才显现"的预设语义(用户无需额外配 hover_background).
    //
    // 边框 hover 只对 BorderSides::All 生效:Bottom / None 的 stroke 已被关掉,
    // 若再覆盖会突然出现四边.underlined 的 hover 边框色由下方的 bottom-hline
    // 路径处理.
    let frame_response = prepared.allocate_space(ui);
    let content_rect = frame_response.rect;
    let is_hovered = frame_response.hovered();

    // 右键「重置为默认」挂在**整行**上:0.37 的 `container_context_menu` 在指针落在
    // 子控件(label / 输入框 / 按钮)或空白处右键都会触发;旧写法挂在主控件上,
    // `key_value` 这种"一行多个控件、没有单一主控件"的字段则完全弹不出来.
    // 值等于默认值时没有菜单;disabled 的字段不接受交互,也不给重置入口.
    if ui.is_enabled() && !is_at_default(state, item) {
        frame_response.container_context_menu(|ui| {
            if ui.button(t(lang, "form.reset_to_default")).clicked() {
                // 走 effective_default_value:option_values 场景要落 mapped scalar 而不是
                // label 字符串;boolean / number / key_value 等非字符串默认值也才不会被
                // 误写成空串(`default.as_str()` 在这些类型上是 None).
                state.set_with_undo(undo_stack, &item.key, item.effective_default_value());
            }
        });
    }

    // 搜索命中就把它滚进视野.渲染是自上而下的,所以**第一个走到这儿的命中**就是
    // 文档里的第一条命中 —— 不用先在 form.rs 里按 section_order 算一遍"谁是第一",
    // 也就不会出现两处顺序各算各的、算岔了滚到第二条上去.
    //
    // 顺序不能反:`search_hit` 只是读,`take_scroll_to_hit` 有副作用(取到即清),
    // 先 take 的话,第一个**没命中**的字段就把标记吃掉了,后面真命中的反而滚不动.
    // 撤销 / 重做指定的那一个优先于"搜索的下一个命中":前者是刚刚发生的事.
    // 顺序同样不能反 —— 两个 `take` 都有副作用,先 take 掉搜索标记会被一个
    // 不匹配的字段白白吃掉(同上面那段注释).
    let scroll_to_undone = take_scroll_to_item(ui, &item.key);
    let scroll_to_search_hit = !scroll_to_undone && search_hit(ui, item) && take_scroll_to_hit(ui);
    if scroll_to_undone || scroll_to_search_hit {
        frame_response.scroll_to_me(Some(egui::Align::Center));
    }

    // ---- hover 进度(0 = 未 hover,1 = hover),由 motion.hover_ms + easing 决定
    // 是否走动画过渡.hover_ms = 0 时 animate_bool_with_time 瞬切(target 即进度),
    // 行为与历史完全一致(零回归).hover_ms > 0 时按 easing 缓动.
    let has_hover_bg = v.hover_background_color.is_some();
    let has_hover_border = v.hover_border_color.is_some();
    let hover_target = is_hovered && (has_hover_bg || has_hover_border);
    // 两个 hover 样式都没配时 `hover_target` 恒为 false,`progress` 恒为 0 ——
    // 下面整段都不参与绘制,却每帧每项都要算一次 id 推导 + 查一次动画表.
    // 与 `render_item_enabled` 对 `show_when` 的早退同款,大 schema 下这是每帧
    // 上千次的固定开销.
    let progress = if has_hover_bg || has_hover_border {
        let hover_anim_id = ui.scope_id().with("hover_anim").with(item.key.as_str());
        let raw_progress = ui.ctx().animate_bool_with_time(
            hover_anim_id,
            hover_target,
            (v.motion_hover_ms as f32) / 1000.0,
        );
        v.motion_easing.apply(raw_progress)
    } else {
        0.0
    };

    if progress > 0.0 {
        if let Some(bg) = v.hover_background_color {
            let base = prepared.frame.fill;
            prepared.frame.fill = lerp_color32(base, bg, progress);
        } else if matches!(v.preset, crate::schema::PresetKind::Ghost) && is_hovered {
            // ghost preset:无 hover_background 时也自动注入 hovered.bg_fill,
            // 但**仅在 motion 未启用时**瞬切;启用 motion 后要求显式 hover_background
            // 避免与 visuals.hovered 在 lerp 路径上语义不明.
            prepared.frame.fill = ui.visuals().widgets.hovered.bg_fill;
        }
        if resolved.border_sides == crate::schema::BorderSides::All
            && let Some(border) = v.hover_border_color
        {
            let hover_w = if prepared.frame.stroke.width > 0.0 {
                prepared.frame.stroke.width
            } else {
                1.0
            };
            let base_border = prepared.frame.stroke.color;
            let lerped_border = lerp_color32(base_border, border, progress);
            prepared.frame.stroke = Stroke::new(hover_w, lerped_border);
        }
    }
    // paint 必须在 allocate_space 之后才能正确绘制 frame 背景.
    prepared.paint(ui);

    // ---- 底边线 (underlined preset):egui 的 Frame::stroke 只能画四边,
    // "只画底边"通过这里关掉 frame.stroke 后单独用 hline 画一条.
    // 颜色:用户 hover 时取 hover_border_color,否则取 border_color,否则 fallback 灰.
    if resolved.border_sides == crate::schema::BorderSides::Bottom {
        let color = if is_hovered && let Some(hover_border) = v.hover_border_color {
            hover_border
        } else {
            resolved
                .border_color
                .unwrap_or_else(|| egui::Color32::from_rgb(200, 200, 200))
        };
        let stroke = Stroke::new(resolved.border_width, color);
        let [pl, pr, _pt, pb] = resolved.padding;
        // frame 的外缘在 content_rect 上下各加 inner_margin.
        let pl = pl as f32;
        let pr = pr as f32;
        let pb = pb as f32;
        let x_start = content_rect.left() - pl;
        let x_end = content_rect.right() + pr;
        let y = content_rect.bottom() + pb;
        ui.painter().hline(x_start..=x_end, y, stroke);
    }

    // divider=Above:在 frame 上方画一条分隔线.
    // 在 frame paint 之后画,这样分隔线不会和 frame 的背景/边框重叠.
    if matches!(item.divider_kind(), Some(crate::schema::DividerKind::Above)) {
        render_horizontal_separator(ui, item);
    }
    // divider=Below 在此处无法画(下一项还没渲染);交给 app/mod.rs 渲染循环
    // 在两次 render_item 调用之间插入 line_separator().
    let _ = frame_response;
    content_rect.height()
}

/// 渲染 item 的"主体":actions 按钮 + 类型对应控件 + 反向 actions.
/// 抽出来让 [`render_item`] 不用在 4 个 accent_pos 分支里重复粘贴同一段 match.
///
/// ⚠️ **传进来的 `ui` 是 left_to_right 布局**(这样才能把 `[label][控件]` 排在同一行).
/// 因此一个控件必须是**单个子 ui** —— `ui.horizontal(...)` / `ui.vertical(...)` /
/// 单个 widget.**连排多个兄弟控件会顺着同一行流出屏幕**:egui 不换行,只是把
/// `max_rect` 之外的东西按 `clip_rect` 裁掉,既不 panic 也不警告,用户就是看不见.
///
/// `render_string_list` / `render_key_value` 都为此把整块包在一个 `ui.vertical` 里;
/// `tests/ui_test.rs` 的 `assert_painted_inside_screen` 是这类失败的回归网.
fn render_item_body(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    v: &crate::schema::ItemResolvedView,
    lang: Lang,
) {
    let actions_align_left = matches!(v.actions_align, crate::schema::ActionAlignKind::Left);

    if actions_align_left {
        render_actions(ui, item, true);
    }

    // 右侧 action 按钮:渲染控件**之前**先把它们占的宽度从可用宽度里扣掉.
    //
    // 与 `render_path` 里那段注释同源:TextEdit 这类"占满行内剩余空间"的控件
    // (`text_width` 缺省 = `INFINITY`)只受 `available_width` 截断,不会为后面还没排的
    // 兄弟留位置 —— 填满整行之后按钮被排到行外(实测:1000 点宽的窗口里文本框画到
    // x=992,按钮落在 x=1000、宽 86,整颗在屏幕外;不 panic、不警告、就是点不到).
    //
    // **收在这一处**,而不是去每个控件里各扣一遍:这里是唯一同时知道"要不要右侧
    // 按钮"和"控件是谁"的地方,而 `flexible_width` 那段注释记着这笔账"手写过 5 份、
    // 错了 3 份".按下限让位:窄窗口里宁可整行溢出(与 `MIN_FLEXIBLE_WIDTH` 同一条
    // 规矩),也不要把输入框压成一条线.
    let reserved = if actions_align_left {
        0.0
    } else {
        let avail = ui.available_width();
        trailing_actions_width(ui, item).min((avail - MIN_FLEXIBLE_WIDTH).max(0.0))
    };

    let render_control =
        |ui: &mut Ui, state: &mut AppState, undo_stack: &mut UndoStack| match item.r#type {
            ConfigType::Boolean => render_bool(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                Some(v),
                lang,
            ),
            ConfigType::StringEnum => render_enum(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                Some(v),
                lang,
            ),
            ConfigType::Number => render_number(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                Some(v),
                lang,
            ),
            ConfigType::Integer => render_integer(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                Some(v),
                lang,
            ),
            ConfigType::String => render_string(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                Some(v),
                lang,
            ),
            ConfigType::Color => render_color(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                Some(v),
                lang,
            ),
            ConfigType::Path => render_path(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                Some(v),
                lang,
            ),
            ConfigType::MultiEnum => render_multi_enum(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                Some(v),
                lang,
            ),
            ConfigType::StringList => render_string_list(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                Some(v),
                lang,
            ),
            ConfigType::KeyValue => render_key_value(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                Some(v),
                lang,
            ),
            ConfigType::Combo => render_combo(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                Some(v),
                lang,
            ),
            ConfigType::Date => render_date(
                ui,
                state,
                undo_stack,
                item,
                label_color_fallback,
                Some(v),
                lang,
            ),
        };

    if reserved <= 0.0 {
        render_control(ui, state, undo_stack);
    } else {
        // 用 `scope_builder`(而不是 `with_layout(right_to_left)` 把按钮推到行尾 ——
        // `render_path` 那条注释记着那种写法会让子布局的 min_rect 落到行尾,父游标
        // 跟着跳过去,控件反被挤成 0 宽):子 ui 的 `available_width` 少一截,控件
        // 自然收敛,作用域结束后父游标正好停在按钮该开始的地方.
        let mut rect = ui.available_rect_before_wrap();
        rect.max.x = (rect.max.x - reserved).max(rect.min.x);
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(rect).layout(*ui.layout()),
            |ui| render_control(ui, state, undo_stack),
        );
    }

    if !actions_align_left {
        render_actions(ui, item, true);
    }
}

/// 右侧 action 按钮一共占多宽(含它与控件之间的那个间距).没有按钮时是 0.
///
/// 用一次 **sizing pass** 量,不按"文字宽度 + `button_padding`"手算:按钮的实际宽度
/// 由 `Style::button_style` 决定(类 / 状态 / 主题都能改 padding 与字体),手算就是
/// `flexible_width` 那段注释里那句"手写过 5 份、错了 3 份".
///
/// 量出来的宽度必须和真正渲染时**逐像素一致**,否则要么留一条缝,要么按钮刚好超出去
/// 被 egui 换到下一行(`Layout::left_to_right` 的游标推进按 `max_rect.right` 判溢出).
/// 所以这里跑的是同一个 `render_action_buttons`,同一套 style —— 唯一差别是 sizing
/// pass 的 ui 是 `invisible` 的(因而 disabled),而按钮尺寸不吃状态.
fn trailing_actions_width(ui: &mut Ui, item: &ConfigItem) -> f32 {
    let Some(actions) = item.actions.as_deref().filter(|a| !a.is_empty()) else {
        return 0.0;
    };
    let mut probe = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(ui.available_rect_before_wrap())
            .layout(*ui.layout())
            .sizing_pass()
            .invisible(), // 必须:否则这一遍的按钮会画到屏幕上(同 `render_item_row` 的 measure pass)
    );
    render_action_buttons(&mut probe, item, actions);
    probe.min_rect().width() + ui.spacing().item_spacing.x
}

/// 把 base_size 与 emphasis scale 合并为最终字号.
/// `base_size=None` → 沿用主题默认(13.0);`scale=1.0` → 保持.
fn combine_size(base_size: Option<f32>, scale: f32) -> Option<f32> {
    let base = base_size.unwrap_or(13.0);
    if (scale - 1.0).abs() < f32::EPSILON && base_size.is_some() {
        base_size
    } else if (scale - 1.0).abs() < f32::EPSILON {
        None
    } else {
        Some(base * scale)
    }
}

/// 在 ui 中画一个 accent 色条.
fn render_accent_bar(ui: &mut Ui, color: Option<egui::Color32>, width: f32, horizontal: bool) {
    let Some(color) = color else { return };
    if horizontal {
        // 横条:宽度撑满父容器,高度固定为 width(色条宽度语义复用).
        let needed = Vec2::new(ui.available_width(), width);
        let (rect, _) = ui.allocate_exact_size(needed, egui::Sense::hover());
        ui.painter().rect_filled(rect, 0.0, color);
        // 不要 add_space:horizontal layout 已经有 item_spacing 在兄弟元素之间
        // 自动插入,额外的 add_space 会让 top/bottom 不对称(top 色条上方多了 2px,
        // bottom 色条下方多了 2px,而 body 行的 item_spacing 是同一对值).
    } else {
        // 竖条:宽度固定为 width,高度撑满父容器.
        let needed = Vec2::new(width, ui.available_height());
        let (rect, _) = ui.allocate_exact_size(needed, egui::Sense::hover());
        ui.painter().rect_filled(rect, 0.0, color);
        // 不要 add_space:让 horizontal item_spacing 统一控制左右间距(对称).
    }
}

/// 根据 `align` 算出 body 渲染用的 outer layout.
///
/// 关键陷阱:egui 的 `Layout::left_to_right` 主轴是**水平方向**,所以
/// `Align` 控制的是**垂直方向**(交叉轴)对齐.想控制"整行内容的水平位置",
/// 必须用 vertical layout (`top_down`),让水平 `Align` 作用在 cross_align 上.
fn layout_for_align(align: AlignKind) -> Layout {
    match align {
        AlignKind::Left => Layout::top_down(Align::Min),
        AlignKind::Center => Layout::top_down(Align::Center),
        AlignKind::Right => Layout::top_down(Align::Max),
    }
}

/// 渲染一个 [`ConfigGroup`]:CollapsingHeader 包裹的子项集合.
/// group 容器自身走 `build_item_frame_from_style` 的样式;items 内部走 [`render_item`].
/// `view` 是 [`ConfigGroup`] 的预解析结果(`accent_color` + preset 合并后的样式),
/// None 时按 group 实时解析.
///
/// `force_open` 是「全部展开 / 全部折叠」菜单的一次性请求(`Some(true)` 展开,
/// `Some(false)` 折叠).`None` 时折叠状态完全由 egui 按用户点击维护.
/// 注意它只对**本帧真的渲染出来**的分组生效 —— 被过滤掉的、非 active tab 的分组
/// 根本走不到这里.
#[allow(clippy::too_many_arguments)] // 与 render_group_items 同:参数都是渲染所需的只读切片,拆成结构体反而更绕
pub fn render_group(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    group: &ConfigGroup,
    item_views: &std::collections::HashMap<String, crate::schema::ItemResolvedView>,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    force_open: Option<bool>,
    lang: Lang,
) {
    // 可见性短路:hidden / show_when 不满足时整组跳过,
    // 与 ConfigItem::is_visible -> render_item 的语义对称.
    if !group.is_visible(state) {
        return;
    }
    let resolved = match view {
        Some(v) => v.style,
        None => resolve_group_style(group),
    };
    let frame = build_item_frame_from_style(&resolved);
    let outer = Margin {
        left: 0,
        right: 0,
        top: resolved.margin[0],
        bottom: resolved.margin[1],
    };
    let frame = frame.outer_margin(outer);
    let accent_color = view
        .and_then(|v| v.accent_color)
        .or_else(|| group.accent_color());
    let accent_width = if accent_color.is_some() {
        view.map(|v| v.accent_width)
            .unwrap_or_else(|| group.accent_width())
    } else {
        0.0
    };

    let group_response = frame.show(ui, |ui| {
        // empty_message:items 为空时,在 header 之后渲染提示行.
        let group_empty = group.items.is_empty();
        let empty_text = group
            .empty_message
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        // group header 走 CollapsingHeader(只在 collapsible=true 时启用折叠箭头)
        let header_text: egui::WidgetText = {
            let mut t = egui::RichText::new(&group.label).strong();
            t = t.size(egui::TextStyle::Heading.resolve(ui.style()).size + 1.0);
            t.into()
        };
        if group.collapsible {
            egui::CollapsingHeader::new(header_text)
                // 必须给 id_salt.`CollapsingHeader::new(text)` 的 Id 是从**标题文本**
                // 算出来的(egui 自己的文档就写着 "you need to provide a unique id
                // source with `Self::id_salt`").两个 name 相同的分组会因此共用一份
                // 折叠状态:折叠其中一个,另一个跟着动;而且后一组的 `default_open`
                // 会被前一组覆盖.改用 schema 里必然唯一的 `key`.
                .id_salt(&group.key)
                .default_open(group.default_open)
                .open(force_open)
                .show(ui, |ui| {
                    if let Some(desc) = group.description.as_deref() {
                        ui.weak(desc);
                    }
                    if group_empty {
                        if let Some(msg) = empty_text {
                            render_empty_message(ui, msg);
                        }
                    } else {
                        render_group_items(
                            ui,
                            state,
                            undo_stack,
                            group,
                            item_views,
                            accent_color,
                            accent_width,
                            label_color_fallback,
                            lang,
                        );
                    }
                });
        } else {
            // 不可折叠:仅显示标题 + 直接列出 items
            ui.horizontal(|ui| {
                if let Some(color) = accent_color {
                    let needed = Vec2::new(accent_width, ui.available_height());
                    let (rect, _) = ui.allocate_exact_size(needed, egui::Sense::hover());
                    ui.painter().rect_filled(rect, 0.0, color);
                    ui.add_space(6.0);
                }
                ui.label(header_text);
            });
            if let Some(desc) = group.description.as_deref() {
                ui.weak(desc);
            }
            if group_empty {
                if let Some(msg) = empty_text {
                    render_empty_message(ui, msg);
                }
            } else {
                render_group_items(
                    ui,
                    state,
                    undo_stack,
                    group,
                    item_views,
                    accent_color,
                    accent_width,
                    label_color_fallback,
                    lang,
                );
            }
        }
    });
    let _ = group_response;
}

/// 在空 group 的内容区画一行提示文本(用于 `ConfigGroup::empty_message`).
/// 居中显示,带 4 px 上方间距.文本为空字符串时直接 return,不占布局空间.
fn render_empty_message(ui: &mut Ui, msg: &str) {
    ui.add_space(4.0);
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new(msg).weak().italics());
    });
    ui.add_space(4.0);
}

#[allow(clippy::too_many_arguments)]
fn render_group_items(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    group: &ConfigGroup,
    item_views: &std::collections::HashMap<String, crate::schema::ItemResolvedView>,
    _accent_color: Option<egui::Color32>,
    _accent_width: f32,
    label_color_fallback: Option<egui::Color32>,
    lang: Lang,
) {
    for item in &group.items {
        if item.hidden {
            continue;
        }
        let view = item_views.get(&item.key);
        // disabled 由 render_item 自己处理(顶层字段与 group 内字段共用同一条路径).
        render_item(
            ui,
            state,
            undo_stack,
            item,
            label_color_fallback,
            view,
            lang,
        );
        // ROUND-4 PERF-4:上提 divider_kind 判断,免一次 fn call + matches!.
        //   大多数 item 没配 divider(None),短路后连分隔线都画不到.
        if matches!(item.divider_kind(), Some(crate::schema::DividerKind::Below)) {
            render_horizontal_separator(ui, item);
        }
    }
}

// ============================================================================
// 控件渲染
// ============================================================================

/// 在字段右侧渲染该 item 的命令按钮.无 actions 时直接返回.
/// 点击事件通过 egui memory 槽传给 app 层,避免改 render_item 签名.
/// 在 ui 上渲染 item 的命令按钮(items.actions).`after_control=true`(默认)
/// 时追加在调用者右侧(控件之后),`=false` 时改在调用者左侧(控件之前)插入.
fn render_actions(ui: &mut Ui, item: &ConfigItem, after_control: bool) {
    // 空的 actions 数组与 None 同义:render_action_buttons 要求非空.
    let Some(actions) = item.actions.as_deref().filter(|a| !a.is_empty()) else {
        return;
    };
    if after_control {
        render_action_buttons(ui, item, actions);
    } else {
        // actions_align=left:在控件渲染之前,把按钮排进当前 ui 之前留白.
        ui.horizontal(|ui| {
            render_action_buttons(ui, item, actions);
        });
    }
}

/// 共享:渲染 actions 按钮(点击后入队),不负责 ui 布局方向.
/// `actions` 必须非空.
/// `ItemAction.confirm = true` 时,点击走 `ACTION_CONFIRM_KEY` 队列,等待用户在
/// 弹窗里点"确认"后才真正执行;`confirm = false` 走 `ACTION_CLICK_KEY` 立即执行.
fn render_action_buttons(ui: &mut Ui, item: &ConfigItem, actions: &[crate::schema::ItemAction]) {
    let click_id = egui::Id::unique(ACTION_CLICK_KEY);
    let confirm_id = egui::Id::unique(ACTION_CONFIRM_KEY);
    for (idx, action) in actions.iter().enumerate() {
        let mut text = RichText::new(&action.label);
        if let Some(sz) = action.size {
            text = text.size(sz);
        }
        if let Some(c) = action.color.as_deref().and_then(parse_color) {
            text = text.color(c);
        }
        let mut btn = egui::Button::new(text);
        if let Some(bg) = action.background.as_deref().and_then(parse_color) {
            btn = btn.fill(bg);
        }
        if ui.add(btn).clicked() {
            // 按 confirm 标志分桶:confirm 走慢路径(用户必须再点一次"确认"才执行),
            // 非 confirm 走快路径(立即 enqueue 下一帧执行).
            let target_id = if action.confirm { confirm_id } else { click_id };
            let mut pending: Vec<(String, usize)> = ui
                .ctx()
                .memory(|m| m.data.get_temp(target_id).unwrap_or_default());
            pending.push((item.key.clone(), idx));
            ui.ctx().memory_mut(|m| {
                m.data.insert_temp(target_id, pending);
            });
        }
    }
}

/// 在闭包范围内同步缩放字体和控件 spacing,结束后恢复原样式.
///
/// 改两个东西:
/// 1. text_styles(Body/Button/Small/Monospace 等 FontId.size)---- 文字大小
/// 2. spacing(icon_width / icon_width_inner / interact_size.y / button_padding.y /
///    icon_spacing)---- 控件大小(checkbox box,button 高度,padding 等)
///
/// scale = sz / 13.0(13.0 是 egui 默认 Body 字号).
/// spacing 按 scale 等比缩放,让 label 和控件(checkbox / ComboBox / DragValue / TextEdit)
/// 在视觉上**等比变大**.
///
/// 使用 text_styles 而不是 override_font_id,可让不同 widget 保留各自的字体语义.
/// 同步缩放 spacing 是为了让点击区域/图标和文字保持一致比例.
pub fn with_size<R>(ui: &mut Ui, size: Option<f32>, f: impl FnOnce(&mut Ui) -> R) -> R {
    let Some(sz) = size else {
        return f(ui);
    };
    // ROUND-4 PERF-2:早退短路 — sz 与当前 Body 字号一致时,改后立刻还原 = no-op,
    //   直接跳过 `text_styles.clone()` + `spacing.clone()` 两份深克隆 + `apply_size_to_style`
    //   内的 5 个 spacing 字段乘法.大多数用户没设 `label_font_size`(effective_size 走默认
    //   13.0 = egui Body 字号),整个 with_size 调用变成零拷贝转发.
    let parent_body_size = ui
        .style()
        .text_styles
        .get(&egui::TextStyle::Body)
        .map(|font| font.size);
    if parent_body_size == Some(sz) {
        return f(ui);
    }
    // ROUND-3a PERF-1:旧实现走 "Arc clone + 内部 Style deep clone + Arc::new 重新包"
    //   三次复制,每帧每 item 都付出 ~Style 大小的拷贝(visuals / spacing /
    //   text_styles / interaction / animation_manager ...).
    //   改成 `ui.style_mut()` 拿 &mut Style,只快照本函数真正改动的两个字段
    //   (text_styles + spacing),其余 visuals 等走 Arc::make_mut 共享路径.
    //   `Style` 在 egui::Context 里是 `Arc<Style>`,make_mut 在 strong_count == 1
    //   时是 0 拷贝,> 1 才 clone — 与旧实现的"无脑全量 clone"是质的差别.
    let saved_text_styles = ui.style().text_styles.clone();
    let saved_spacing = ui.style().spacing.clone();
    {
        let style = ui.style_mut();
        apply_size_to_style(style, sz);
    }

    let r = f(ui);

    let style = ui.style_mut();
    style.text_styles = saved_text_styles;
    style.spacing = saved_spacing;
    r
}

/// 把 style 的 text_styles 全部改成 sz,并把 spacing 按 scale 等比缩放.
///
/// 纯函数可同时用于普通控件和延迟渲染的 ComboBox popup.
///
/// 本函数不保存或还原 style,由调用方管理.非缩放字段(item_spacing,
/// window_margin,override_text_style 等)保持不变.
pub fn apply_size_to_style(style: &mut egui::Style, sz: f32) {
    // 把所有 TextStyle 字号改成 sz
    for (_, font) in style.text_styles.iter_mut() {
        font.size = sz;
    }
    // 按 scale 缩放 spacing(默认 Body 字号 13.0)
    const DEFAULT_BODY_SIZE: f32 = 13.0;
    let scale = sz / DEFAULT_BODY_SIZE;
    let spacing = &mut style.spacing;
    spacing.icon_width *= scale;
    spacing.icon_width_inner *= scale;
    spacing.interact_size.y *= scale;
    spacing.button_padding.y *= scale;
    spacing.icon_spacing *= scale;
}

/// 本帧正在渲染的 session 作用域在 egui memory 里的 key.见 [`set_render_scope`].
const RENDER_SCOPE_KEY: &str = "configen_render_scope";

/// 告诉渲染层这一帧在画哪个 session.**每帧渲染前重设一次**.
///
/// 编辑缓冲(颜色文本 / key_value 行)必须按 session 分开:同名 `item.key` 在多个
/// tab 里会重名,而 `ui.scope_id()` 在中央面板里对所有 tab 是同一个值 ——
/// `ScrollArea` 只把 `id_salt` 用在滚动状态上,不改内容 Ui 的 scope.没有这一层时,
/// 在 A 里输入到一半切到 B,B 会读到 A 的草稿,补全后写进的就是 B 的文件.
///
/// 走 memory 的理由同 [`set_search_hits`]:缓冲 id 在 `render_key_value` /
/// `render_color` 里生成,给整条 `render_item` 调用链加参数不值得.
pub fn set_render_scope(ctx: &egui::Context, session_id: &str) {
    let scope = egui::Id::unique(("configen_render_scope", session_id));
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(RENDER_SCOPE_KEY), scope));
}

/// 当前 session 的渲染作用域.没有设置时(直接调用 `render_item` 的测试 / 预览路径)
/// 退回一个固定 id —— 同一帧内所有直接调用仍然共享缓冲,与旧行为一致.
fn render_scope(ctx: &egui::Context) -> egui::Id {
    ctx.data(|d| d.get_temp::<egui::Id>(egui::Id::unique(RENDER_SCOPE_KEY)))
        .unwrap_or_else(|| egui::Id::unique(RENDER_SCOPE_KEY))
}

/// 本帧搜索命中集合在 egui memory 里的 key.见 [`set_search_hits`].
const SEARCH_HITS_KEY: &str = "configen_search_hits";

/// 告诉渲染层这帧哪些字段命中了搜索词(`None` = 没在过滤).**每帧渲染前重设一次**,
/// 不清就等于上一帧的命中一直亮着.
///
/// 走 memory 而不是加函数参数:命中信息要从 `form.rs` 穿过 `render_group` →
/// `render_group_items` → `render_item` → `labelled_with_key` 四层,而那几层已经有
/// 6~7 个参数 —— 只为给 label 加条下划线就再加一个,签名的噪声比收益大.
/// egui 自己的 `Context::highlight_widget` 也是这么跨层传的(pass-local 状态).
///
/// 存 `Arc<HashSet>` 而不是 `HashSet`:读的那端每个字段都要问一次,存值会每字段
/// clone 一遍整个集合,套一层 `Arc` 后读方只付一次原子自增.
pub fn set_search_hits(ctx: &egui::Context, filter: Option<&crate::schema::SearchFilter>) {
    let hits: std::sync::Arc<std::collections::HashSet<String>> = std::sync::Arc::new(
        filter
            .map(|f| f.hit_keys().cloned().collect())
            .unwrap_or_default(),
    );
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(SEARCH_HITS_KEY), hits));
}

/// 这个字段是否命中了本帧的搜索词.见 [`set_search_hits`].
fn search_hit(ui: &Ui, item: &ConfigItem) -> bool {
    type Hits = std::sync::Arc<std::collections::HashSet<String>>;
    ui.ctx()
        .data(|d| d.get_temp::<Hits>(egui::Id::unique(SEARCH_HITS_KEY)))
        .is_some_and(|hits| hits.contains(&item.key))
}

/// 本帧「要不要画已修改星号」在 egui memory 里的 key.见 [`modified_marker_on`].
const MODIFIED_MARKER_KEY: &str = "configen_show_modified_marker";

/// 告诉渲染层这帧要不要在改过的字段后面画 `*`(值来自 `[ui] show_modified_marker`).
///
/// **每帧渲染前重设一次**:manifest 多 session 模式下各 tab 的 schema 可以带着不同的
/// 开关,不重设就会沿用上一帧那个 tab 的值 —— 与 [`set_search_hits`] 同一个理由.
pub fn set_modified_marker(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(MODIFIED_MARKER_KEY), on));
}

/// 这帧要不要在改过的字段后面画 `*`.
///
/// **默认 false** —— 星号是 `[ui] show_modified_marker = true` 才打开的 opt-in,
/// 没被设过就当关闭.长表单里每个改过的字段尾巴都挂一个字符,读起来碍事.
///
/// 走 memory 的理由与 [`set_search_hits`] 相同:开关要从 `form.rs` 穿过
/// `render_group` → `render_group_items` → `render_item` 三层才到
/// [`labelled_with_key`],只为 label 尾巴上一个字符再占一个参数不划算.
fn modified_marker_on(ui: &Ui) -> bool {
    ui.ctx()
        .data(|d| d.get_temp::<bool>(egui::Id::unique(MODIFIED_MARKER_KEY)))
        .unwrap_or(false)
}

/// 「滚到第一条搜索命中」的待办标记在 egui memory 里的 key.见 [`arm_scroll_to_first_hit`].
const SCROLL_TO_HIT_KEY: &str = "configen_scroll_to_first_hit";

/// 让渲染层在下一次画到搜索命中时,把它滚进视野.**只在过滤条件变化的那一次调用**.
///
/// 走 memory 的理由与 [`set_search_hits`] 相同:滚动只能在**画完那一行、拿到它的
/// `Response`** 之后下发,而那时离 `form.rs` 已经隔着 `render_group` →
/// `render_group_items` 两层签名了.
///
/// **标记会留到被消费掉为止,不是一帧就失效**:命中的分组要等下一帧才被
/// `force_groups_open` 展开(见 `app::form` 的注释),那一帧命中的字段才第一次
/// 被画出来.只活一帧的话,「展开」和「滚动」永远差一步 —— 组展开了,视野还停在
/// 组标题上方,用户照样得自己往下找.
pub fn arm_scroll_to_first_hit(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(SCROLL_TO_HIT_KEY), true));
}

/// 「把**指定的那个字段**滚进视野」的待办标记在 egui memory 里的 key.
/// 见 [`arm_scroll_to_item`].
const SCROLL_TO_ITEM_KEY: &str = "configen_scroll_to_item";

/// 让渲染层把 `key` 这个字段滚进视野 —— **只在同一帧里有效**.
///
/// 撤销 / 重做用它:被改的那个字段很可能在视野之外,而"改了哪儿"正是用户此刻唯一想
/// 知道的事(toast 里已经写了字段名与新旧值,但"看得见"比"读得到"快).
///
/// 与 [`arm_scroll_to_first_hit`] 分成两个槽,而不是合成一个:那个是"下一个命中",
/// 这个是"指定的那一个",合成一个得塞进 `Option<Option<String>>` 之类的编码.
///
/// **只认同帧**,这与搜索那个标记"留到被消费掉为止"的策略相反,而两者各有理由:
/// 搜索时命中的分组要等下一帧才被展开,标记留一帧就永远差一步;撤销这边不展开任何
/// 东西,当帧就该画出来 —— 跨帧还留着的话,字段若正躺在**折叠**的分组里就一直不被
/// 消费,用户哪天真展开那一组时会莫名其妙被滚过去.
pub fn arm_scroll_to_item(ctx: &egui::Context, key: &str) {
    // 先取帧号再进 `data_mut`:那个闭包持有 memory 的写锁,而 `cumulative_pass_nr`
    // 要读另一把锁 —— 写在里面会死锁(实测:测试挂 10 秒后 `epaint::mutex` 报
    // "Failed to acquire RwLock read after 10s").
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        d.insert_temp(
            egui::Id::unique(SCROLL_TO_ITEM_KEY),
            (key.to_string(), pass),
        )
    });
}

/// 取走"滚到指定 key"的标记(**取到即清**,无论那一帧是不是同一帧).
fn take_scroll_to_item(ui: &Ui, key: &str) -> bool {
    let id = egui::Id::unique(SCROLL_TO_ITEM_KEY);
    let Some((armed_key, pass)) = ui.ctx().data(|d| d.get_temp::<(String, u64)>(id)) else {
        return false;
    };
    if armed_key != key {
        return false;
    }
    ui.ctx().data_mut(|d| d.remove_temp::<(String, u64)>(id));
    pass == ui.ctx().cumulative_pass_nr()
}

/// 取走滚动标记(取到即清).一次下发只滚一次 —— 否则用户搜索期间手动滚开,
/// 下一帧又被拽回去.
fn take_scroll_to_hit(ui: &Ui) -> bool {
    let id = egui::Id::unique(SCROLL_TO_HIT_KEY);
    if !ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        return false;
    }
    ui.ctx().data_mut(|d| d.remove_temp::<bool>(id));
    true
}

/// 画字段的 label(含 prefix / suffix 与 emphasis).
///
/// 在 label 上挂 hover 提示(显示字段 key,方便用户复制给代码引用).
/// 应用 schema 配置的 size(label 字号)、color(label 文字色)、emphasis(字号微调).
/// `prefix` / `suffix` 在 label 前后追加装饰文本(用空格分隔).
/// tooltip 字段可覆盖默认的 "key: <key>" 文本;空字符串关闭 hover.
///
/// v0.0.11 起 prefix / suffix 可以分别设置颜色和字号,与 label 独立.
/// label / prefix / suffix 通过 ui.horizontal 并排渲染,顺序固定:`prefix | label | suffix`.
/// 只有 label 部分应用 multiline_label 换行;prefix / suffix 是短装饰物,不参与换行.
/// tooltip 挂在 label 上(prefix/suffix 短且通常不需要 hover 解释).
///
/// ROUND-4 PERF-5:加 `view: Option<&ItemResolvedView>`.view 已预解析
/// `has_prefix` / `has_suffix` / `prefix_color` / `suffix_color`,本函数跳过
/// 每帧每项的 `as_deref + trim + parse_color` 链. None 时按 item 实时解析,
/// 保持向后兼容.
///
/// 值不等于 `default` 时在末尾追加一个 `*` —— 长表单里"我改过哪些"是最常问的
/// 问题,而右键「重置为默认」此前完全藏在右键里,没有任何视觉线索指向它.
/// 标记与重置菜单共用 [`is_at_default`],不会出现"标了星号却点不出重置".
///
/// **星号本身还受 `[ui] show_modified_marker` 控制,缺省关闭**(见
/// [`modified_marker_on`]);关掉只影响这个字符,上面的 tooltip 与重置菜单照旧.
///
/// 返回 label 自己的 widget id —— 调用方拿它调 [`Response::labelled_by`],把字段名
/// 挂成控件的无障碍名(见 [`attach_widget_relations`]).
fn labelled_with_key(
    ui: &mut Ui,
    state: &AppState,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) -> egui::Id {
    let label_color = item.label_color(label_color_fallback);
    let explicit_size_for_text = |s: Option<f32>| -> Option<f32> { s.filter(|&v| v > 0.0) };

    // ---- prefix(若有) ----
    // ROUND-4 PERF-5:view 直接给 `has_prefix` + `prefix_color`,免 `as_deref + trim + parse_color`.
    let has_prefix = view.map(|v| v.has_prefix).unwrap_or_else(|| {
        item.prefix
            .as_deref()
            .map(str::trim)
            .map(|s| !s.is_empty())
            .unwrap_or(false)
    });
    let prefix_color = view.and_then(|v| v.prefix_color).or(label_color);
    let prefix_size = explicit_size_for_text(item.prefix_size_value());

    // ---- suffix(若有) ----
    let has_suffix = view.map(|v| v.has_suffix).unwrap_or_else(|| {
        item.suffix
            .as_deref()
            .map(str::trim)
            .map(|s| !s.is_empty())
            .unwrap_or(false)
    });
    let suffix_color = view.and_then(|v| v.suffix_color).or(label_color);
    let suffix_size = explicit_size_for_text(item.suffix_size_value());

    // 把 label 文字准备好(颜色 + emphasis 处理),调用方自己决定 ui.label vs Label::wrap.
    // 星号用 ASCII 而不是 ●/•:后者依赖字体里有没有该字形,缺了会画成豆腐块,
    // 而 headless 测试看不出来(galley 仍是原文,宽度也非零).
    //
    // `modified` 与 `show_marker` 分开:`modified` 还要喂下面的 tooltip,而后者在
    // 开关关掉时照旧 —— 右键「重置为默认」仍然可用,只是没有视觉线索指向它.
    let modified = !is_at_default(state, item);
    let show_marker = modified && modified_marker_on(ui);
    let build_label_text = || -> egui::RichText {
        let raw = if show_marker {
            format!("{} *", item.label)
        } else {
            item.label.clone()
        };
        let mut text = egui::RichText::new(raw);
        if let Some(c) = label_color {
            text = text.color(c);
        } else if matches!(item.emphasis_kind(), crate::schema::Emphasis::Weak) {
            text = text.weak();
        }
        if show_marker && label_color.is_none() {
            // 没设 label 色时让星号醒目一点;设了就用用户自己的颜色.
            text = text.strong();
        }
        text
    };

    let mut label_response: egui::Response = if has_prefix || has_suffix {
        // 三段拼接:prefix / label / suffix,各段独立颜色/字号.
        // 用 ui.allocate_ui + 子 ui 直接操作避免嵌套闭包与外层 ui 的借用冲突.
        ui.horizontal(|ui| {
            if has_prefix {
                let trimmed = item.prefix.as_deref().unwrap_or("").trim();
                let mut t = egui::RichText::new(trimmed);
                if let Some(c) = prefix_color {
                    t = t.color(c);
                }
                if let Some(sz) = prefix_size {
                    t = t.size(sz);
                }
                ui.label(t);
                ui.add_space(4.0);
            }
            let text = build_label_text();
            let label_resp = if item.multiline_label {
                ui.add(egui::Label::new(text).wrap())
            } else {
                ui.label(text)
            };
            if has_suffix {
                ui.add_space(4.0);
                let trimmed = item.suffix.as_deref().unwrap_or("").trim();
                let mut t = egui::RichText::new(trimmed);
                if let Some(c) = suffix_color {
                    t = t.color(c);
                }
                if let Some(sz) = suffix_size {
                    t = t.size(sz);
                }
                ui.label(t);
            }
            label_resp
        })
        .inner
    } else {
        // 无 prefix/suffix → 走老路径(单 label),保持历史上的交互范围和对齐行为.
        let text = build_label_text();
        if item.multiline_label {
            ui.add(egui::Label::new(text).wrap())
        } else {
            ui.label(text)
        }
    };

    // 搜索命中 → 给 label 加下划线.
    //
    // `Response::highlight()` 对非交互 label 的效果**只有下划线**
    // (`label.rs` 里 `let underline = if response.has_focus() || response.highlighted()`;
    // 文字颜色走的是 `visuals.text_color()`,与 hovered 无关,不会变).
    //
    // 它写的是 next-pass 状态,本帧这条 label 早就画完了 —— 下划线下一帧才出现.
    // 渲染循环每帧都重新调一次,所以稳态下一直亮着.
    if search_hit(ui, item) {
        label_response = label_response.highlight();
    }

    let tip = match (item.tooltip_text(), modified) {
        // 绑定名不叫 `t`:那会遮住查表函数 `t`,于是这一支里想拼提示语就调不到了.
        (Some(text), true) => Some(format!("{text}\n({})", t(lang, "form.modified_hint"))),
        (Some(text), false) => Some(text),
        (None, true) => Some(t(lang, "form.modified_hint").to_string()),
        (None, false) => None,
    };
    // 先记下 id:`on_hover_text` / `on_disabled_hover_text` 都消费 `label_response`.
    let label_id = label_response.id;
    if let Some(locked) = item.disabled_hover_text(lang) {
        // 锁定说明**顶掉**常规 tooltip,不是并列追加:两条 tooltip 同时挂在一个
        // 控件上会同时显示,叠成两团.灰掉的字段最需要解释的是「为什么改不了」,
        // 所以这一条优先.
        label_response.on_disabled_hover_text(locked);
    } else if let Some(tip) = tip {
        label_response.on_hover_text(tip);
    }
    label_id
}

/// 渲染 `number_widget = slider` 的 egui 横向 slider.
/// 需要 `min` + `max` 都设置;否则回退到 DragValue 不报错.
/// 渲染 `number_widget = slider` 的横向 slider.
///
/// 泛型传值而不是固定 f64:`egui::Slider::new` 内部有 `if Num::INTEGRAL { .integer() }`,
/// 传 `&mut i64` 才会走整数路径(`fixed_decimals(0)`),否则 `integer` 字段会显示成
/// `8.0` —— 一个声明为整数的字段显示小数,用户会怀疑自己配错了类型.
/// 走整数路径后 `step_by(1.0)` 也由 egui 自动设好,不必在这里特判.
///
/// 需要 `min` + `max` 都设置;否则回退到 DragValue 不报错.
fn render_slider_widget<Num: egui::emath::Numeric>(
    ui: &mut Ui,
    value: &mut Num,
    item: &ConfigItem,
) -> egui::Response {
    let (Some(min), Some(max)) = (item.range_min(), item.range_max()) else {
        // 没配 min/max:回退到 drag(无法渲染 slider).
        let mut dv = DragValue::new(value);
        if let Some(min) = item.range_min() {
            dv = dv.range(
                Num::from_f64(min)..=Num::from_f64(item.range_max().unwrap_or(f64::INFINITY)),
            );
        } else if let Some(max) = item.range_max() {
            dv = dv.range(Num::from_f64(f64::NEG_INFINITY)..=Num::from_f64(max));
        }
        if let Some(step) = item.range_step() {
            dv = dv.speed(step);
        }
        return ui.add(dv);
    };
    let mut slider = egui::Slider::new(value, Num::from_f64(min)..=Num::from_f64(max));
    if let Some(step) = item.range_step() {
        slider = slider.step_by(step);
    }
    ui.add(slider)
}

/// 渲染 `number_widget = stepper` 的三段 `[-] 数字 [+]` 控件.
/// `step` 由调用方给出:`number` 用 schema 的原始步长,`integer` 先用整数化
/// 的步长(见 `render_integer` 的调用点).
fn render_stepper_widget(
    ui: &mut Ui,
    value: &mut f64,
    item: &ConfigItem,
    step: f64,
) -> (egui::Response, bool) {
    let min = item.range_min();
    let max = item.range_max();
    let clamp = |v: f64| {
        let mut v = v;
        if let Some(lo) = min {
            v = v.max(lo);
        }
        if let Some(hi) = max {
            v = v.min(hi);
        }
        v
    };
    let mut response: Option<egui::Response> = None;
    let mut button_changed = false;
    ui.horizontal(|ui| {
        let minus_text = if step >= 1.0 {
            "-".to_string()
        } else {
            format!("-{:.2}", step)
        };
        if ui
            .button(egui::RichText::new(minus_text).strong())
            .clicked()
        {
            let next = clamp(*value - step);
            button_changed |= next != *value;
            *value = next;
        }
        let mut dv = DragValue::new(value);
        dv = dv.speed(step);
        if let Some(lo) = min {
            dv = dv.range(lo..=max.unwrap_or(f64::INFINITY));
        } else if let Some(hi) = max {
            dv = dv.range(f64::NEG_INFINITY..=hi);
        }
        let resp = ui.add(dv);
        response = Some(resp);
        let plus_text = if step >= 1.0 {
            "+".to_string()
        } else {
            format!("+{:.2}", step)
        };
        if ui.button(egui::RichText::new(plus_text).strong()).clicked() {
            let next = clamp(*value + step);
            button_changed |= next != *value;
            *value = next;
        }
    });
    let response =
        response.unwrap_or_else(|| ui.allocate_response(egui::Vec2::ZERO, egui::Sense::hover()));
    let changed = button_changed || response.changed();
    (response, changed)
}

/// 将 stepper 的局部值写回应用状态.
/// `changed` 必须同时包含数字框变化和 +/- 按钮变化,不能只依赖 DragValue Response.
fn commit_stepper_value(
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    value: f64,
    integer: bool,
    changed: bool,
) {
    if !changed {
        return;
    }
    if integer {
        // 整数字段走 f64 中转(DragValue 只认一种数值类型),所以这道闸必须自己补:
        // `str::parse::<f64>()` 接受 `inf` / `1e300` / `NaN`,而 `as i64` 是**饱和**
        // 转换 —— inf 落成 i64::MAX、NaN 落成 0,垃圾值直接进 state 与 output.
        // `number` 那条路由 [`commit_number_value`] 拦同样的输入.
        if !value.is_finite() || value.abs() > i64::MAX as f64 {
            return;
        }
        state.set_with_undo(undo_stack, &item.key, serde_json::json!(value as i64));
    } else {
        commit_number_value(state, undo_stack, item, value);
    }
}

/// 把用户输入产生的数值写回 state —— **只接受有限值**.
///
/// `DragValue` 的文本输入走 `str::parse::<f64>()`,而它接受 `"inf"` / `"NaN"` /
/// `"1e999"`.非有限值一旦进 state,`serde_json` 序列化时会变成 `null`
/// (`Value::from(f64)` 对非有限数给 null)—— 用户只是往数字框里粘了个大数,
/// 配置里就多出一个 `null`,界面上又显示回 0.宁可忽略这次输入,保留原值.
fn commit_number_value(
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    value: f64,
) {
    if !value.is_finite() {
        return;
    }
    state.set_with_undo(undo_stack, &item.key, serde_json::json!(value));
}

/// 在数值控件旁显示 `format` 字段决定的人类可读 hint(如 `(= 5.0 MB)`).
/// 仅在 `format != Raw` 时渲染;Raw 直接 return.
/// 不响应交互,不参与右键菜单(只是个提示文本).
fn render_format_hint(
    ui: &mut Ui,
    value: f64,
    _item: &ConfigItem,
    format: crate::schema::NumberFormat,
) {
    if matches!(format, crate::schema::NumberFormat::Raw) {
        return;
    }
    let display = crate::schema::number_format_display(value, format);
    // 加括号与弱化色,让用户知道这是"额外提示"而非控件的一部分.
    let text = format!("= {}", display);
    ui.add_space(4.0);
    ui.label(egui::RichText::new(text).weak().small());
}

/// 在控件下方渲染字段的 description(若设置).
/// 自动合并 description + pattern(`full_hint()`),多行用换行符自动换行.
/// 颜色 / 字号可由 [ConfigItem::description_color] / [ConfigItem::description_size_value] 控制,
/// 缺省沿用之前的行为(`.weak().small()`,即主题弱化色 + small 字号).
/// pattern 不匹配时的红字提示,画在 description 下方.
///
/// **只提示、不阻断写盘**.项目对非法值的统一契约是「静默回退 / 不阻断」:min/max
/// 只夹紧、theme 非法回退浅色、window 非法回退默认.单独给 pattern 开一个「阻止保存」
/// 的口子会让行为不一致;更糟的是 auto 模式下用户会被卡在「读得进来、写不出去」
/// 的状态里,而错因只是某个字段的正则.
///
/// 若将来要做保存前拦截,正确做法是加一个显式的策略字段(如
/// `pattern_enforcement = "warn" | "block"`),而不是在这里静默改语义.
fn render_pattern_error(ui: &mut Ui, item: &ConfigItem, state: &AppState, lang: Lang) {
    let Some(pattern) = item
        .pattern
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return;
    };
    let Some(value) = state.get(&item.key).and_then(|v| v.as_str()) else {
        return;
    };
    let Some(msg) = crate::schema::pattern_match_error(pattern, value, lang) else {
        return;
    };
    ui.add_space(2.0);
    ui.label(
        RichText::new(msg)
            .color(ui.visuals().error_fg_color)
            .small(),
    );
}

fn render_description(ui: &mut Ui, item: &ConfigItem, lang: Lang) {
    let Some(hint) = item.full_hint(lang) else {
        return;
    };
    ui.add_space(2.0);
    let explicit_color = item.description_color_value();
    let explicit_size = item.description_size_value();
    // 有任何显式配置 → 走用户指定样式;否则沿用旧的 .weak().small().
    if explicit_color.is_some() || explicit_size.is_some() {
        let base_size = ui
            .style()
            .text_styles
            .get(&egui::TextStyle::Small)
            .map(|f| f.size)
            .unwrap_or(11.0);
        let size = explicit_size.unwrap_or(base_size);
        let mut text = egui::RichText::new(hint).size(size);
        if let Some(c) = explicit_color {
            text = text.color(c);
        } else {
            // 没有显式颜色但显式设了字号 → 仍然用主题弱化色以保持视觉降级.
            text = text.weak();
        }
        ui.label(text);
    } else {
        ui.label(egui::RichText::new(hint).weak().small());
    }
}

/// 在调用者 ui 上画一条水平分隔线(divider 入口).
/// 颜色 / 宽度 / 样式全部可由 item 上的 [ConfigItem::divider_color] / [ConfigItem::divider_width_value] /
/// [ConfigItem::divider_style_kind] 控制.缺省走主题 separator(1 px solid).
// ROUND-4 PERF-4:从 private 提到 pub(crate),让 app/mod.rs 顶层循环
//   hot-path 可以直接内联"判断 + 调用",省掉一层 fn call.
pub(crate) fn render_horizontal_separator(ui: &mut Ui, item: &ConfigItem) {
    let rect = ui.available_rect_before_wrap();
    let style = item.divider_style_kind();
    let width = crate::schema::resolve_divider_width(item.divider_width_value(), style);
    let color = item
        .divider_color_value()
        .unwrap_or_else(|| ui.visuals().widgets.noninteractive.bg_stroke.color);
    let stroke = egui::Stroke::new(width, color);
    let x_range = rect.x_range();
    let y_base = rect.top() + 4.0;
    let painter = ui.painter();
    use crate::schema::DividerStyleKind;
    match style {
        DividerStyleKind::Solid | DividerStyleKind::Thick => {
            painter.hline(x_range, y_base, stroke);
        }
        DividerStyleKind::Dashed => {
            // 4 px 实 + 4 px 空交替.
            let mut x = x_range.min;
            let end = x_range.max;
            while x < end {
                let seg_end = (x + 4.0).min(end);
                painter.hline(x..=seg_end, y_base, stroke);
                x += 8.0;
            }
        }
        DividerStyleKind::Dotted => {
            // 每个点画一个圆点;点半径 = max(1.0, width * 0.5).
            let mut x = x_range.min;
            let end = x_range.max;
            let dot_r = 1.0_f32.max(width * 0.5);
            while x < end {
                painter.circle_filled(egui::pos2(x + dot_r, y_base), dot_r, color);
                x += 5.0;
            }
        }
        DividerStyleKind::Double => {
            painter.hline(x_range, y_base, stroke);
            painter.hline(x_range, y_base + 3.0, stroke);
        }
    }
    ui.add_space(8.0);
}

/// 「只看非默认值」的判定集合:返回 `(值不等于 default 的字段 key, 含这类字段的组 key)`.
///
/// 字段一侧走 `ConfigSchema::all_items`,与渲染路径同一份遍历/去重逻辑 ——
/// 自己再 chain 一遍 `configs + groups[].items` 的话,迟早和渲染看到的集合对不上
/// (比如漏掉顶层 `configs` 里 `group = Some(_)` 但不在任何 `group.items` 中的孤儿项).
///
/// 只算**真的画得出来**的项(`rendered_keys`):被 `hidden` / `show_when` 藏起来的
/// 字段与分组不参与过滤 —— 否则一个屏幕上看不见的字段就能把"结果为空"判成"有结果",
/// 正文一片空白却连「没有已修改的字段」那句都不给.
pub fn modified_keys<'a>(
    schema: &'a crate::schema::ConfigSchema,
    state: &AppState,
) -> (
    std::collections::HashSet<&'a str>,
    std::collections::HashSet<&'a str>,
) {
    let (visible_items, visible_groups) = crate::schema::rendered_keys(schema, state);
    let fields = schema
        .all_items()
        .into_iter()
        .filter(|i| visible_items.contains(i.key.as_str()))
        .filter(|i| !is_at_default(state, i))
        .map(|i| i.key.as_str())
        .collect();
    let group_keys = schema
        .groups
        .as_deref()
        .unwrap_or_default()
        .iter()
        .filter(|g| visible_groups.contains(g.key.as_str()))
        // 组内也要**看得见**才算:只看 `!is_at_default` 会把 hidden / show_when
        // 藏起来的字段改动算进来,组标题亮起星标、展开却没有任何可见改动.
        .filter(|g| {
            g.items
                .iter()
                .any(|i| visible_items.contains(i.key.as_str()) && !is_at_default(state, i))
        })
        .map(|g| g.key.as_str())
        .collect();
    (fields, group_keys)
}

/// 该字段的当前值是否等于 schema 里的 `default`.
///
/// 整行右键「重置为默认」与 label 上的 `*` 标记共用这一份判断 ——
/// 两处各写一份的话,迟早会出现"标了 `*` 却没有重置菜单"这种自相矛盾的界面.
///
/// `option_values` 存在时,stored value 是 mapped scalar(数字 / 布尔 / ...),
/// 而 `item.default` 仍是 label 字符串;两者类型不同,不能直接 `==`,
/// 要反查 stored value 的 label 与 default label 对比.
pub fn is_at_default(state: &AppState, item: &ConfigItem) -> bool {
    if item.option_values.is_some() {
        return state
            .get(&item.key)
            .and_then(|v| item.resolve_label_for_value(v))
            .as_deref()
            == item.default.as_str();
    }
    if item.r#type == ConfigType::MultiEnum
        && let (Some(Value::Array(stored)), Some(default)) =
            (state.get(&item.key), item.default.as_array())
    {
        // 顺序对用户不存在:勾选状态只看集合,落盘顺序恒按 `options` 排
        // (见 `render_multi_enum`),而 `default` 可以任意写序 —— 逐位比会把
        // 「点回同一组」判成改过.(`key_value` 相反,见它自己的顺序敏感测试.)
        return stored.len() == default.len()
            && stored.iter().all(|v| default.contains(v))
            && default.iter().all(|v| stored.contains(v));
    }
    state
        .get(&item.key)
        .is_some_and(|v| crate::state::unchanged(v, &item.default))
}

/// 把这一项的字段 label 挂成控件的无障碍名.
///
/// 每个 renderer 都在同一个位置做这件事(18 个分支),所以收在一处.
/// 「重置为默认」右键菜单不在这里:它挂在整行的 frame response 上,
/// 见 `render_item` 里对 `frame_response` 的 `container_context_menu`.
///
/// 无障碍名走 `labelled_by` **关系**而不是给控件塞一段文字:`ui.checkbox(&mut b, "")`
/// 这类写法里 label 是旁边一个独立 `Label`,控件自己没有名字 —— VoiceOver 会念出一串
/// 无名的复选框 / 输入框,`make dev-inspect` 那条通道也只能按坐标定位字段.
/// egui 官方文档给的正是本项目的用法(独立 label + `resp.labelled_by(label.id)`).
fn attach_widget_relations(resp: &Response, label_id: egui::Id) {
    // `labelled_by` 消费 self,这里只要那个副作用(写在 `resp.id` 这个 widget 上),
    // 所以 clone 一份;accesskit 没开时它是空操作.
    resp.clone().labelled_by(label_id);
}

/// 渲染 iOS 风格的滑动开关,供 `bool_widget = "switch"` 使用.
///
/// 结构照搬 egui 官方 demo 的 `toggle_switch.rs` —— 那份 demo 的定位就是
/// "教你写自己的 widget",四步(定尺寸 → 分配 → 交互 → 绘制)一步不少.
/// 不自己从 `Checkbox` 描边改色糊一个假的:那样拿不到 `animate_bool_responsive`,
/// 圆点会瞬移.
///
/// 两处细节都来自 demo,漏掉任何一处都不会报错、只是长得不对:
/// - `animate_bool_responsive(response.id, on)` 的 id 取自 response,同一帧里
///   多个开关各滑各的;换成固定 id 会让所有开关一起动.
/// - `interact_selectable(&resp, *on)` 的第二参把"开"映射到主题的 selection 色,
///   于是换主题时开关与已勾选的 Checkbox 一起变色.
///
/// 禁用态不必在这里特判:`Ui::disable()` 已经把 painter 的全局不透明度乘过
/// `disabled_alpha`,而这里画的正是那个 painter.
fn render_switch_widget(ui: &mut Ui, on: &mut bool) -> egui::Response {
    let desired_size = ui.spacing().interact_size.y * egui::vec2(2.0, 1.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, ""));
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let visuals = ui.style().interact_selectable(&response, *on);
        let rect = rect.expand(visuals.expansion);
        let radius = 0.5 * rect.height();
        ui.painter().rect(
            rect,
            radius,
            visuals.bg_fill,
            visuals.bg_stroke,
            StrokeKind::Inside,
        );
        // 圆点取 `fg_stroke.color`,**不**跟轨道一样用 `bg_fill`.
        //
        // demo 里两处都写 `bg_fill`,在它自己的主题下没问题;照抄到这里就是两个坑:
        // - 关状态:`bg_fill` 与轨道同为 `widgets.inactive.bg_fill`,圆点整个隐进轨道,
        //   只剩 `fg_stroke` 描的那圈线 —— 看上去是个空心圈而不是一个开关(实测截到了).
        // - 开状态:`interact_selectable` 把 `bg_fill` 换成 selection 色,圆点同样同色.
        //
        // `fg_stroke.color` 在两个状态下都自带对比:关状态是控件文字色(浅色主题灰 60、
        // 深色主题灰 140),开状态被 `interact_selectable` 换成 `selection.stroke`
        // (浅色主题深蓝、深色主题浅蓝)—— 四种组合都不需要再挑色.
        let knob_fill = visuals.fg_stroke.color;
        let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let center = egui::pos2(circle_x, rect.center().y);
        ui.painter()
            .circle(center, 0.75 * radius, knob_fill, Stroke::NONE);
    }
    response
}

fn render_bool(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    let mut b = state
        .get(&item.key)
        .and_then(Value::as_bool)
        .unwrap_or(false);
    // label 在左,控件在右,与其他类型保持一致
    // (Checkbox widget 自带的 label 画在勾选框右侧,破坏布局对齐)
    let label_id = labelled_with_key(ui, state, item, label_color_fallback, view, lang);
    let widget = view
        .map(|v| v.bool_widget)
        .unwrap_or_else(|| item.bool_widget_kind());
    let resp = match widget {
        crate::schema::BoolWidget::Checkbox => ui.checkbox(&mut b, ""),
        crate::schema::BoolWidget::Switch => render_switch_widget(ui, &mut b),
    };
    if resp.changed() {
        state.set_with_undo(undo_stack, &item.key, Value::Bool(b));
    }
    attach_widget_relations(&resp, label_id);
}

fn render_enum(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    let options = item.options.as_deref().unwrap_or(&[]);
    // 反查路径:有 option_values → 从存储的 value 反查对应 label;
    // 无 option_values → 沿用旧行为(存储的字符串即 label,缺省 "").
    let prev = if item.option_values.is_some() {
        match state.get(&item.key) {
            Some(v) => item
                .resolve_label_for_value(v)
                .unwrap_or_else(|| item.default.as_str().unwrap_or("").to_string()),
            None => item.default.as_str().unwrap_or("").to_string(),
        }
    } else {
        state
            .get(&item.key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let mut cur = prev.clone();

    let label_id = labelled_with_key(ui, state, item, label_color_fallback, view, lang);

    let style = view
        .map(|v| v.choices_style)
        .unwrap_or_else(|| item.choices_style_kind());
    match style {
        crate::schema::ChoicesStyle::Dropdown => {
            // ComboBox popup 延迟渲染,因此单独应用同样的字号缩放,且不污染外层 style.
            let popup_style = item.label_font_size().map(|sz| {
                egui::style::StyleModifier::new(move |style: &mut egui::Style| {
                    apply_size_to_style(style, sz);
                })
            });
            let resp = ComboBox::from_id_salt(&item.key)
                .selected_text(cur.clone())
                .popup_style(popup_style.unwrap_or_default())
                .show_ui(ui, |ui| {
                    for opt in options {
                        ui.selectable_value(&mut cur, opt.clone(), opt);
                    }
                });
            if cur != prev {
                state.set_with_undo(undo_stack, &item.key, item.resolve_value_for_label(&cur));
            }
            attach_widget_relations(&resp.response, label_id);
        }
        crate::schema::ChoicesStyle::Radio => {
            // Radio 按钮组:水平排列,适合 <= 4 选项
            let resp = ui.horizontal(|ui| {
                for opt in options {
                    let is_selected = cur == *opt;
                    if ui.radio(is_selected, opt.as_str()).clicked() && !is_selected {
                        cur = opt.clone();
                    }
                }
            });
            if cur != prev {
                state.set_with_undo(undo_stack, &item.key, item.resolve_value_for_label(&cur));
            }
            attach_widget_relations(&resp.response, label_id);
        }
        crate::schema::ChoicesStyle::Segmented => {
            // 分段按钮:SelectableLabel 水平排列
            let resp = ui.horizontal(|ui| {
                for opt in options {
                    if ui.selectable_label(&cur == opt, opt).clicked() && &cur != opt {
                        cur = opt.clone();
                    }
                }
            });
            if cur != prev {
                state.set_with_undo(undo_stack, &item.key, item.resolve_value_for_label(&cur));
            }
            attach_widget_relations(&resp.response, label_id);
        }
    }
}

fn render_number(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    let prev = state.get(&item.key).and_then(Value::as_f64).unwrap_or(0.0);
    let mut f = prev;
    let label_id = labelled_with_key(ui, state, item, label_color_fallback, view, lang);
    use crate::schema::NumberWidget;
    let widget = view
        .map(|v| v.number_widget)
        .unwrap_or_else(|| item.number_widget_kind());
    let fmt = view.map(|v| v.format);
    match widget {
        NumberWidget::Drag => {
            let mut dv = DragValue::new(&mut f);
            if let Some(min) = item.range_min() {
                dv = dv.range(min..=item.range_max().unwrap_or(f64::INFINITY));
            } else if let Some(max) = item.range_max() {
                dv = dv.range(f64::NEG_INFINITY..=max);
            }
            if let Some(step) = item.range_step() {
                dv = dv.speed(step);
            }
            let resp = ui.add(dv);
            if resp.changed() {
                commit_number_value(state, undo_stack, item, f);
            }
            attach_widget_relations(&resp, label_id);
        }
        NumberWidget::Slider => {
            let resp = render_slider_widget(ui, &mut f, item);
            if resp.changed() {
                commit_number_value(state, undo_stack, item, f);
            }
            attach_widget_relations(&resp, label_id);
        }
        NumberWidget::Stepper => {
            let (resp, changed) =
                render_stepper_widget(ui, &mut f, item, item.range_step().unwrap_or(1.0));
            commit_stepper_value(state, undo_stack, item, f, false, changed);
            attach_widget_relations(&resp, label_id);
        }
    }
    // format hint:在控件旁显示格式化后的值(如 "5.0 MB").无值时跳过.
    // view 里有缓存的 NumberFormat,None/缺省时回退原路径(item.format_kind 一次).
    render_format_hint(ui, f, item, fmt.unwrap_or_else(|| item.format_kind()));
}

fn render_integer(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    let prev = state.get(&item.key).and_then(Value::as_i64).unwrap_or(0);
    let mut i = prev;
    let label_id = labelled_with_key(ui, state, item, label_color_fallback, view, lang);
    use crate::schema::NumberWidget;
    let widget = view
        .map(|v| v.number_widget)
        .unwrap_or_else(|| item.number_widget_kind());
    match widget {
        NumberWidget::Drag => {
            let mut dv = DragValue::new(&mut i);
            if let Some(min) = item.range_min() {
                dv = dv.range(min..=item.range_max().unwrap_or(f64::INFINITY));
            } else if let Some(max) = item.range_max() {
                dv = dv.range(f64::NEG_INFINITY..=max);
            }
            if let Some(step) = item.range_step() {
                dv = dv.speed(step);
            }
            let resp = ui.add(dv);
            if resp.changed() {
                state.set_with_undo(undo_stack, &item.key, serde_json::json!(i));
            }
            attach_widget_relations(&resp, label_id);
        }
        NumberWidget::Slider => {
            // 直接传 &mut i64:egui 会走整数路径,显示 `8` 而不是 `8.0`.
            let resp = render_slider_widget(ui, &mut i, item);
            if resp.changed() {
                state.set_with_undo(undo_stack, &item.key, serde_json::json!(i));
            }
            attach_widget_relations(&resp, label_id);
        }
        NumberWidget::Stepper => {
            let mut f = i as f64;
            // 整数字段的步长必须整数化:校验只要求 `step > 0`,而 `value + 0.5`
            // 再被 `as i64` 截断会回到原值 —— 按钮点了没反应,标签却写着 `+0.50`.
            let step = item.range_step().map(|s| s.round().max(1.0)).unwrap_or(1.0);
            let (resp, changed) = render_stepper_widget(ui, &mut f, item, step);
            let new_i = f as i64;
            commit_stepper_value(state, undo_stack, item, f, true, changed);
            attach_widget_relations(&resp, label_id);
            i = new_i;
        }
    }
    let fmt = view.map(|v| v.format).unwrap_or_else(|| item.format_kind());
    render_format_hint(ui, i as f64, item, fmt);
}

fn render_string(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    let mut s = state
        .get(&item.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let prev = s.clone();
    let label_id = labelled_with_key(ui, state, item, label_color_fallback, view, lang);
    // 左侧 label 已说明字段含义,因此 TextEdit 不重复显示 placeholder.
    // text_width:
    //   - None(缺省)→ f32::INFINITY(占满行内剩余空间,响应式跟随窗口宽度).
    //   - Some(0.0) → 紧贴文字(最小宽度)
    //   - Some(正数) → 固定宽度(被 available_width 截断)
    //
    // 掩码模式下右侧还有「显示 / 隐藏」按钮,得先扣掉它的宽度 ——
    // 详见 [`flexible_width`].
    // secret 优先于多行:多行 + secret 恰恰是私钥 / 证书最需要遮住的场景,
    // 此前 `&& !effective_multiline()` 会把 secret 整条丢掉 —— 渲染成明文多行框、
    // 没有「显示 / 隐藏」,而文档 §5.3 承诺 secret 字段一律掩码.
    // 这里按掩码**单行**渲染:egui 的多行密码模式会把换行一起换成圆点,
    // 行结构全丢,还不如单行可用.
    let masked = item.secret_enabled();
    let desired_width = item.text_width.unwrap_or(if masked {
        flexible_width(
            ui.available_width(),
            &[REVEAL_BUTTON_WIDTH],
            1,
            ui.spacing().item_spacing.x,
        )
    } else {
        f32::INFINITY
    });
    // hint_text:聚焦时消失的灰色占位符(对应 ConfigItem.placeholder).
    // 注意:左侧 label 已说明字段含义,所以 hint_text 主要给"示例值"语义.
    let hint_text = item.placeholder.as_deref().map(str::to_string);
    let resp = if masked {
        render_masked_singleline(ui, &mut s, item, desired_width, hint_text, lang)
    } else if item.effective_multiline() {
        let rows = item.effective_multiline_rows();
        let mut te = TextEdit::multiline(&mut s)
            .desired_rows(rows as usize)
            .desired_width(desired_width);
        if let Some(h) = hint_text {
            te = te.hint_text(h);
        }
        ui.add(apply_monospace(te, item))
    } else {
        let mut te = TextEdit::singleline(&mut s).desired_width(desired_width);
        if let Some(h) = hint_text {
            te = te.hint_text(h);
        }
        ui.add(apply_monospace(te, item))
    };
    if s != prev {
        state.set_with_undo(undo_stack, &item.key, Value::String(s));
    }
    attach_widget_relations(&resp, label_id);
}

/// 掩码单行输入:密码框 + 右侧「显示 / 隐藏」切换.
///
/// 「显示」状态**不入 state 也不落盘** —— 它是这一屏的观看姿势,不是配置内容.
/// 存在 egui 临时内存里,按 session + item key 分开,关掉程序即忘.
fn render_masked_singleline(
    ui: &mut Ui,
    s: &mut String,
    item: &ConfigItem,
    desired_width: f32,
    hint_text: Option<String>,
    lang: Lang,
) -> Response {
    // 必须带 session 作用域:同名字段在多个 tab 里并存,全局 id 会让在 A 点开的
    // 「显示」直接把 B 的密文摊在屏幕上 —— 切一次 tab 就是一次泄密.
    let reveal_id = render_scope(ui.ctx()).with(("configen_secret_reveal", item.key.as_str()));
    let revealed = ui.data(|d| d.get_temp::<bool>(reveal_id).unwrap_or(false));

    ui.horizontal(|ui| {
        let mut te = TextEdit::singleline(s)
            .desired_width(desired_width)
            .password(!revealed);
        if let Some(h) = hint_text {
            te = te.hint_text(h);
        }
        let text_resp = ui.add(te);

        let label = if revealed {
            t(lang, "form.secret.hide")
        } else {
            t(lang, "form.secret.reveal")
        };
        let btn = egui::Button::new(label);
        if ui
            .add_sized([REVEAL_BUTTON_WIDTH, ui.spacing().interact_size.y], btn)
            .clicked()
        {
            ui.data_mut(|d| d.insert_temp(reveal_id, !revealed));
        }
        text_resp
    })
    .inner
}

/// 「显示 / 隐藏」按钮的固定宽度(像素).两个汉字 + 边距.
const REVEAL_BUTTON_WIDTH: f32 = 60.0;

/// `monospace = true` 时把 TextEdit 切到等宽字体.
fn apply_monospace<'a>(te: TextEdit<'a>, item: &ConfigItem) -> TextEdit<'a> {
    if item.monospace_enabled() {
        te.font(egui::TextStyle::Monospace)
    } else {
        te
    }
}

/// `type: "color"` 的渲染:色块按钮(点击展开完整取色器) + hex 文本框.
///
/// 两个控件写同一个值,所以每条渲染路径都必须先把当前值归一化再做变更检测,
/// 否则会互相把对方刚写的值判成"变了".
fn render_color(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    let alpha = item.color_alpha_enabled();
    let stored = state
        .get(&item.key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| item.default.as_str().unwrap_or("").to_string());
    let mut rgba = parse_color_rgba(&stored).unwrap_or([0, 0, 0, 255]);
    // 归一化:`alpha = false` 的字段就算存量值是 8 位 hex,也按不透明比较.
    // 否则首帧 `rgba != before` 恒为真,开一次程序就白写一次盘.
    if !alpha {
        rgba[3] = 255;
    }
    let before = rgba;

    let label_id = labelled_with_key(ui, state, item, label_color_fallback, view, lang);

    // 文本缓冲放 egui 临时内存:用户敲 `#4A9` 这种半截 hex 时解析必然失败,
    // 若每帧都从 state 重算,输入框会被重置回旧值,一个字都敲不进去.
    // 与 key_value 一样按 session 分作用域,否则同名字段会在 tab 之间串草稿.
    let buf_id = render_scope(ui.ctx()).with(("configen_color_text", item.key.as_str()));
    let mut buf: String = ui.data_mut(|d| {
        d.get_temp_mut_or_insert_with(buf_id, || format_color_hex(rgba, alpha))
            .clone()
    });
    let prev_buf = buf.clone();

    ui.horizontal(|ui| {
        // 只在 `changed()` 时读回取色器的值.
        //
        // Color32 内部是**预乘 alpha**,低 alpha 下 u8 精度不足以还原 RGB
        // (实测 `[73,90,200,1]` 往返成 `[0,0,255,1]`).无条件读回会让
        // "打开一次程序"就把用户的半透明颜色改掉,而用户什么都没碰.
        let swatch_resp = if alpha {
            let mut c = egui::Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
            let resp = ui.color_edit_button_srgba(&mut c);
            if resp.changed() {
                rgba = c.to_srgba_unmultiplied();
            }
            resp
        } else {
            let mut rgb = [rgba[0], rgba[1], rgba[2]];
            let resp = ui.color_edit_button_srgb(&mut rgb);
            if resp.changed() {
                rgba[0] = rgb[0];
                rgba[1] = rgb[1];
                rgba[2] = rgb[2];
            }
            resp
        };
        attach_widget_relations(&swatch_resp, label_id);

        // 8 位 hex 才需要 ~88px;关掉 alpha 时 6 位就够,窄一点不挤走后面的 actions 按钮.
        let desired_width = item.text_width.unwrap_or(if alpha { 88.0 } else { 68.0 });
        let text_resp = ui.add(TextEdit::singleline(&mut buf).desired_width(desired_width));
        if buf != prev_buf
            && let Some(parsed) = parse_color_rgba(&buf)
        {
            rgba = parsed;
        }
        // 失焦后把缓冲规范化(`#abc` → `#AABBCC`),让用户看到真正会落盘的字面量.
        if !text_resp.has_focus() {
            buf = format_color_hex(rgba, alpha);
        }
        attach_widget_relations(&text_resp, label_id);
    });

    ui.data_mut(|d| d.insert_temp(buf_id, buf));
    if rgba != before {
        state.set_with_undo(
            undo_stack,
            &item.key,
            Value::String(format_color_hex(rgba, alpha)),
        );
    }
}

/// `type: "path"` 的渲染:文本框 + 右侧「浏览…」按钮.
///
/// 按钮**不在这里**开原生对话框:`render_item` 拿不到 app 层(没有 session),
/// 而且 rfd 的对话框是阻塞的.这里只把 item key 塞进 [`PATH_PICK_KEY`] 队列,
/// 由 `ConfigApp::poll_path_picks` 取走并弹窗 —— 与 action 按钮同一套机制.
fn render_path(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    let mut s = state
        .get(&item.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let prev = s.clone();
    let label_id = labelled_with_key(ui, state, item, label_color_fallback, view, lang);

    let kind = item.path_kind_value();
    let hint_text = item.placeholder.as_deref().map(str::to_string);

    let resp = ui
        .horizontal(|ui| {
            // 文本框宽度必须**显式扣掉按钮**再给:TextEdit 的 desired_width 只受
            // `available_width` 截断,不会为后面还没排的按钮留位置 —— 填满整行后
            // 按钮会被排到行外(而不是换行),用户根本点不到.
            //
            // 试过先用 `with_layout(right_to_left)` 把按钮推到行尾:子布局的
            // min_rect 落在行尾,父游标随之跳到行尾之后,文本框反而被挤成 0 宽.
            let btn_w = BROWSE_BUTTON_WIDTH;
            let tw = match item.text_width {
                Some(w) => w,
                None => flexible_width(
                    ui.available_width(),
                    &[btn_w],
                    1,
                    ui.spacing().item_spacing.x,
                ),
            };
            let mut te = TextEdit::singleline(&mut s).desired_width(tw);
            if let Some(h) = hint_text {
                te = te.hint_text(h);
            }
            // 路径补全:与 combo 同一套「整值替换」规则 —— 候选是完整路径,
            // 只在光标位于结尾时给(见 [`path_candidates`]).
            let completion_id = ui.make_persistent_id(("path_completion", item.key.as_str()));
            let text_resp =
                path_completion_text_edit(ui, apply_monospace(te, item), completion_id, kind);
            // 定宽按钮:各行按钮左右边界对齐,也省掉一次字体测量去猜宽度.
            let btn = egui::Button::new(kind.button_label(lang));
            if ui
                .add_sized([btn_w, ui.spacing().interact_size.y], btn)
                .clicked()
            {
                push_path_pick(ui, &item.key, None);
            }
            text_resp
        })
        .inner;

    if s != prev {
        state.set_with_undo(undo_stack, &item.key, Value::String(s));
    }
    attach_widget_relations(&resp, label_id);
}

/// 给一个路径输入框接上「按目录补全」弹窗,返回文本框的 [`Response`].
///
/// `id` 同时是弹窗状态与目录缓存的键 —— 同一个字段 / 同一个列表行必须复用
/// 同一个 id,否则弹窗的选中项与缓存每帧都会被重置.
fn path_completion_text_edit(
    ui: &mut Ui,
    te: TextEdit<'_>,
    id: egui::Id,
    kind: PathKind,
) -> Response {
    let ctx = ui.ctx().clone();
    let completion = egui::CompletionPopup::new(id)
        .word_boundary(|_| false)
        .show(ui, te, |q| {
            // 未聚焦时弹窗不可能打开:省掉每帧的目录读盘.
            if q.text.is_empty() || q.word.len() != q.text.len() || !ctx.memory(|m| m.has_focus(id))
            {
                return Vec::new();
            }
            let (dir_part, _) = split_path_prefix(q.text);
            let dir = if dir_part.is_empty() {
                std::path::PathBuf::from(".")
            } else {
                crate::schema::expand_tilde(std::path::Path::new(dir_part))
            };
            ctx.data_mut(|d| {
                let cache = d.get_temp_mut_or_default::<PathDirCache>(id.with("dir"));
                if cache.dir.as_deref() != Some(dir.as_path()) {
                    cache.dir = Some(dir.clone());
                    cache.entries = list_dir(&dir);
                }
                path_candidates(q.text, &cache.entries, kind)
            })
        });
    completion.text_edit.response.response.clone()
}

/// 补全候选的上限.目录很大时(比如 `/usr/bin`)只展示前 N 条 ——
/// 用户多敲一个字符就能收窄,比在一千条里滚动快.
const MAX_PATH_SUGGESTIONS: usize = 50;

/// 目录里的一个条目.只留补全需要的两个事实:叫什么、是不是目录.
#[derive(Clone)]
struct PathEntry {
    name: String,
    is_dir: bool,
}

/// 路径补全的目录列表缓存.
///
/// 弹窗打开期间每帧都会要一次候选;只缓存**一个目录**,因为同一时间只有一个
/// 补全弹窗在输入 —— 换目录就是换缓存,不需要多级缓存.
#[derive(Clone, Default)]
struct PathDirCache {
    dir: Option<std::path::PathBuf>,
    entries: Vec<PathEntry>,
}

/// 按最后一个分隔符把输入切成「目录部分(含分隔符)」和「末段前缀」.
///
/// 目录部分保留用户原来的写法(比如 `~/`),补全插入时原样拼回去 ——
/// 用户敲的是 `~`,弹窗就不该把它改写成 `/Users/...`.
fn split_path_prefix(text: &str) -> (&str, &str) {
    match text.rfind(['/', '\\']) {
        Some(i) => text.split_at(i + 1),
        None => ("", text),
    }
}

/// 读一个目录.读不到(不存在 / 没权限)时返回空 —— 用户正在打字,半截路径
/// 本来就还不存在,不该让补全弹窗每帧报错.
fn list_dir(dir: &std::path::Path) -> Vec<PathEntry> {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    read_dir
        .filter_map(|entry| {
            let entry = entry.ok()?;
            Some(PathEntry {
                name: entry.file_name().to_string_lossy().into_owned(),
                // 用 path().is_dir() 而不是 file_type():前者跟随符号链接,
                // `~/` 下指向目录的链接才能接着往下补全.
                is_dir: entry.path().is_dir(),
            })
        })
        .collect()
}

/// 路径补全候选.插入值是**完整路径**,规则与 [`combo_candidates`] 一致:
/// 只在光标位于结尾时给(`word` 覆盖整段文本),否则替换会把后半段留下.
///
/// - 目录补一个分隔符,选中后可以直接接着敲下一层.
/// - `path_kind = "directory"` 只给目录;文件 / 另存为两种也给文件.
/// - 以 `.` 开头的条目不进候选,除非用户自己敲了 `.` —— 否则 `~/` 一展开
///   全是 `.DS_Store` / `.git` 这类噪声.
/// - 目录排在前:它们才是「继续往下走」的入口.
fn path_candidates(text: &str, entries: &[PathEntry], kind: PathKind) -> Vec<egui::Suggestion> {
    if text.is_empty() {
        return Vec::new();
    }
    let (dir_part, prefix) = split_path_prefix(text);
    // 插入时沿用用户敲的分隔符:Windows 上 `C:\` 比 `C:/` 更像本机写法.
    let sep = if dir_part.contains('\\') { '\\' } else { '/' };
    let mut hits: Vec<&PathEntry> = entries
        .iter()
        .filter(|e| kind != PathKind::Directory || e.is_dir)
        .filter(|e| prefix.starts_with('.') || !e.name.starts_with('.'))
        .filter(|e| starts_with_ignore_ascii_case(&e.name, prefix))
        .collect();
    hits.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    hits.into_iter()
        .take(MAX_PATH_SUGGESTIONS)
        .map(|e| {
            let mut insert = format!("{dir_part}{}", e.name);
            if e.is_dir {
                insert.push(sep);
            }
            egui::Suggestion::new(insert)
        })
        .collect()
}

/// ASCII 大小写不敏感的前缀判断(不分配).非 ASCII 的按字节精确比较 ——
/// 文件名的大小写差异几乎都是 ASCII,不值得为它每帧分配小写副本.
fn starts_with_ignore_ascii_case(name: &str, prefix: &str) -> bool {
    name.len() >= prefix.len()
        && name.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// 「选择文件…」/「选择目录…」按钮的固定宽度(像素).
///
/// 定宽而不是按文字测量:`add_sized` 让各行按钮左右边界对齐,也省掉一次字体测量.
/// 96px 能容纳最长的「选择文件…」再留一点边距.
const BROWSE_BUTTON_WIDTH: f32 = 96.0;

/// 一行里扣掉固定宽度控件后,留给弹性内容(输入框等)的总宽度.
///
/// `fixed` 是本行除弹性内容外**每一个**兄弟控件的宽度;`flex_count` 是弹性控件的
/// 个数(通常是 1;`key_value` 是 2 —— 键框 + 值框,两者按比例分这份宽度).
/// 间距个数不传参,由控件总数推出来:n 个兄弟控件之间有 n-1 个 `item_spacing`.
///
/// **为什么要有这个函数**:`TextEdit::desired_width` 只受当前 `available_width`
/// 截断,不会为后面还没排的兄弟留位置;egui 也不换行,只是把溢出的控件画到
/// `max_rect` 之外 —— 不 panic、不警告,用户就是看不见、点不到.
///
/// 更麻烦的是它会**连累同一容器里后面的每一行**:溢出的控件把父 ui 的 `max_rect`
/// 撑宽,后续行拿到的 `available_width` 一并变大,于是跟着一起溢出.0.12.0 的
/// `key_value` 少扣了「=」的宽度和一个间距,整行恒定溢出 23px,导致排在它后面的
/// `combo` / `secret` 在真实窗口里也被右边缘裁掉 —— 而单独渲染那两个控件时却是好的.
/// 这段记账原先手写过 5 份、错了 3 份,所以收成一个函数.
///
/// 下限 `MIN_FLEXIBLE_WIDTH`:窄窗口里宁可整行溢出(用户能拉宽窗口),
/// 也不要把输入框压成一条线.
fn flexible_width(available: f32, fixed: &[f32], flex_count: usize, spacing: f32) -> f32 {
    let gaps = (fixed.len() + flex_count).saturating_sub(1) as f32;
    (available - fixed.iter().sum::<f32>() - gaps * spacing).max(MIN_FLEXIBLE_WIDTH)
}

/// 弹性输入框的最小宽度(像素).见 [`flexible_width`].
const MIN_FLEXIBLE_WIDTH: f32 = 80.0;

/// `type: "multi_enum"` 的渲染:单选多选组.
///
/// 落盘值恒按 `options` 顺序排列,而不是点击顺序 —— 否则同一组选择在不同人手里
/// 会写出不同的数组,`git diff` 看着像改了配置,其实只是勾选次序不同.
///
/// `choices_style = "radio"` → 纵向 checkbox 列表(适合选项多、标签长);
/// 其余 → 横向 toggle 标签(适合 <= 5 个短选项).
fn render_multi_enum(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    let options = item.options.as_deref().unwrap_or(&[]);
    let mut chosen: std::collections::HashSet<String> = state
        .get(&item.key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut changed = false;

    let label_id = labelled_with_key(ui, state, item, label_color_fallback, view, lang);

    let style = view
        .map(|v| v.choices_style)
        .unwrap_or_else(|| item.choices_style_kind());
    let resp = match style {
        crate::schema::ChoicesStyle::Radio => {
            ui.vertical(|ui| {
                for opt in options {
                    let mut on = chosen.contains(opt);
                    if ui.checkbox(&mut on, opt).changed() {
                        changed = true;
                        if on {
                            chosen.insert(opt.clone());
                        } else {
                            chosen.remove(opt);
                        }
                    }
                }
            })
            .response
        }
        _ => {
            ui.horizontal_wrapped(|ui| {
                for opt in options {
                    let on = chosen.contains(opt);
                    if ui.selectable_label(on, opt).clicked() {
                        changed = true;
                        if on {
                            chosen.remove(opt);
                        } else {
                            chosen.insert(opt.clone());
                        }
                    }
                }
            })
            .response
        }
    };

    if changed {
        let ordered: Vec<Value> = options
            .iter()
            .filter(|o| chosen.contains(*o))
            .map(|o| Value::String(o.clone()))
            .collect();
        state.set_with_undo(undo_stack, &item.key, Value::Array(ordered));
    }
    attach_widget_relations(&resp, label_id);
}

/// `type: "string_list"` 的渲染:一行一个条目,行尾「删除」,底部「添加一项」.
///
/// 增删都**不在遍历中直接改 vector** —— 遍历时改长度会让下标错位,而且同一个
/// 循环里既读又写同一份 `rows` 借不过借用检查.先记下来,循环后统一提交.
///
/// 行的 egui id 按**下标**分配(`push_id(i)`):删掉中间一行时,后面各行的输入焦点
/// 会随之平移.对配置里常见的短列表(几行到几十行)这是可接受的取舍;要做"删除后
/// 焦点不跳"得给每行配稳定的 uuid,而 schema 里并没有这样的 id 可用.
fn render_string_list(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    let mut rows: Vec<String> = state
        .get(&item.key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|v| v.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    let mut edited = false;

    let label_id = labelled_with_key(ui, state, item, label_color_fallback, view, lang);

    let hint_text = item.placeholder.as_deref().map(str::to_string);
    // 列表本身声明了 path_kind → 每一行都是路径,行尾长出「选择…」按钮.
    let browse = item.path_kind.is_some();
    let kind = item.path_kind_value();
    let total = rows.len();
    let mut remove_at: Option<usize> = None;
    let mut add_row = false;
    let mut move_row: Option<(usize, i32)> = None;

    // 整块必须包在一个 `ui.vertical` 里:`render_item` 的 body 是 **left_to_right**
    // 布局(为了 [label][控件] 同行),直接在它下面连排多个兄弟控件会顺着同一行
    // 流到屏幕外 —— 不报错,只是被 clip_rect 裁掉,用户看不见.
    let resp = ui
        .vertical(|ui| {
            let mut last: Option<Response> = None;
            for (i, row) in rows.iter_mut().enumerate() {
                let r = ui
                    .push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            // 行尾按钮的总宽度要先从行宽里扣掉,否则它们会被排到行外
                            // (egui 不换行,只是画在 max_rect 之外,用户点不到).
                            // 详见 [`flexible_width`].
                            let gap = ui.spacing().item_spacing.x;
                            let mut fixed = Vec::new();
                            if browse {
                                fixed.push(BROWSE_BUTTON_WIDTH);
                            }
                            fixed.push(MOVE_BUTTON_WIDTH);
                            fixed.push(MOVE_BUTTON_WIDTH);
                            fixed.push(REMOVE_BUTTON_WIDTH);
                            let tw = match item.text_width {
                                Some(w) => w,
                                None => flexible_width(ui.available_width(), &fixed, 1, gap),
                            };
                            let mut te = TextEdit::singleline(row).desired_width(tw);
                            if let Some(h) = hint_text.clone() {
                                te = te.hint_text(h);
                            }
                            // 列表声明了 path_kind 时每一行都是路径,同样接补全.
                            let text_resp = if browse {
                                // salt 必须带 item.key:行号由外层 `push_id(i)` 带,
                                // 只留 `"path_completion"` 会让同一帧里两个
                                // string_list 字段的第 i 行拿到同一个 TextEdit id
                                // (egui 的两个同 id TextEdit 都认为有焦点,一次按键
                                // 同时写进两个字段).
                                let id =
                                    ui.make_persistent_id(("path_completion", item.key.as_str()));
                                path_completion_text_edit(ui, apply_monospace(te, item), id, kind)
                            } else {
                                ui.add(apply_monospace(te, item))
                            };
                            if text_resp.changed() {
                                edited = true;
                            }
                            if browse {
                                let btn = egui::Button::new(kind.button_label(lang));
                                if ui
                                    .add_sized(
                                        [BROWSE_BUTTON_WIDTH, ui.spacing().interact_size.y],
                                        btn,
                                    )
                                    .clicked()
                                {
                                    push_path_pick(ui, &item.key, Some(i));
                                }
                            }
                            // 上下移动:顺序对 search_roots 这类字段是有意义的,
                            // 没有它用户只能删了重加.首行禁用「上移」、末行禁用「下移」,
                            // 比"点了没反应"更清楚.
                            let h = ui.spacing().interact_size.y;
                            let up = ui.add_enabled(
                                i > 0,
                                egui::Button::new("↑").min_size(egui::vec2(MOVE_BUTTON_WIDTH, h)),
                            );
                            if up.accessible_name(t(lang, "form.move_up")).clicked() {
                                move_row = Some((i, -1));
                            }
                            let down = ui.add_enabled(
                                i + 1 < total,
                                egui::Button::new("↓").min_size(egui::vec2(MOVE_BUTTON_WIDTH, h)),
                            );
                            if down.accessible_name(t(lang, "form.move_down")).clicked() {
                                move_row = Some((i, 1));
                            }
                            let btn = egui::Button::new(t(lang, "form.remove"));
                            if ui
                                .add_sized([REMOVE_BUTTON_WIDTH, ui.spacing().interact_size.y], btn)
                                .clicked()
                            {
                                remove_at = Some(i);
                            }
                            text_resp
                        })
                        .inner
                    })
                    .inner;
                last = Some(r);
            }
            if ui.button(t(lang, "form.add_row")).clicked() {
                add_row = true;
            }
            last
        })
        .inner;

    let structurally_changed = add_row || remove_at.is_some() || move_row.is_some();
    apply_row_removal_and_move(&mut rows, remove_at, move_row);
    if add_row {
        rows.push(String::new());
    }
    if edited || structurally_changed {
        let value = Value::Array(rows.into_iter().map(Value::String).collect());
        state.set_with_undo(undo_stack, &item.key, value);
    }
    // 右键菜单挂在最后一行上 —— 每行都挂会让它们抢同一个 popup id.
    if let Some(r) = resp {
        attach_widget_relations(&r, label_id);
    }
}

/// 列表行尾「删除」按钮的固定宽度(像素).两个汉字 + 边距.
const REMOVE_BUTTON_WIDTH: f32 = 56.0;

/// 列表行尾「↑」/「↓」按钮的固定宽度(像素).单字符 + 边距.
const MOVE_BUTTON_WIDTH: f32 = 28.0;

/// `type: "combo"` 的渲染:文本框(0.37 补全弹窗)+ 右侧候选下拉.
///
/// 与 `string_enum` 的区别:**候选只是建议**.用户可以把候选全忽略、自己敲一个,
/// 也可以从下拉里挑一个填进去.所以 `options` 里没有的值不会被拒绝,也不会让
/// 配置项在加载时被丢弃.
///
/// 输入时由 [`egui::CompletionPopup`](0.37 新增)按前缀过滤候选,回车 / Tab / 点击
/// 采用;右侧下拉保留 —— 补全弹窗只在输入框获得焦点后才出现,不能替代"看看有哪些
/// 候选"的入口.
fn render_combo(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    let mut s = state
        .get(&item.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let prev = s.clone();
    let label_id = labelled_with_key(ui, state, item, label_color_fallback, view, lang);

    let options = item.options.as_deref().unwrap_or(&[]);
    let hint_text = item.placeholder.as_deref().map(str::to_string);

    let resp = ui
        .horizontal(|ui| {
            // 同 path / string_list:先扣掉右侧按钮的宽度再给 TextEdit,
            // 否则按钮会被排到行外(egui 不换行,只是画在 max_rect 之外).
            // 详见 [`flexible_width`].
            let fixed: &[f32] = if options.is_empty() {
                &[]
            } else {
                &[MENU_BUTTON_WIDTH]
            };
            let tw = match item.text_width {
                Some(w) => w,
                None => flexible_width(ui.available_width(), fixed, 1, ui.spacing().item_spacing.x),
            };
            let mut te = TextEdit::singleline(&mut s).desired_width(tw);
            if let Some(h) = hint_text.clone() {
                te = te.hint_text(h);
            }
            // 整个值当成一个"词":combo 的候选是完整取值,不是句中某个单词.
            let completion_id = ui.make_persistent_id(("combo_completion", item.key.as_str()));
            let ctx = ui.ctx().clone();
            let completion = egui::CompletionPopup::new(completion_id)
                .word_boundary(|_| false)
                .show(ui, apply_monospace(te, item), |q| {
                    // 未聚焦时弹窗不可能打开,不必每帧为每个 combo 克隆一遍候选字符串.
                    if !ctx.memory(|m| m.has_focus(completion_id)) {
                        return Vec::new();
                    }
                    combo_candidates(options, q.text, q.word)
                });
            let text_resp = completion.text_edit.response.response.clone();

            if !options.is_empty() {
                // 用带选中标记的下拉:让用户一眼看出当前值是不是某个候选.
                ui.menu_button(t(lang, "form.combo.candidates"), |ui| {
                    ui.set_min_width(160.0);
                    for opt in options {
                        let picked = *opt == s;
                        if ui.selectable_label(picked, opt).clicked() {
                            s = opt.clone();
                            ui.close();
                        }
                    }
                });
            }
            text_resp
        })
        .inner;

    if s != prev {
        state.set_with_undo(undo_stack, &item.key, Value::String(s));
    }
    attach_widget_relations(&resp, label_id);
}

/// 补全弹窗的候选.候选是**整值替换**,所以只在光标位于结尾时给出 ——
/// 0.37 的 `CompletionPopup` 只替换「光标之前的那个词」,光标停在中间时采用候选
/// 会把后半段留在原位(`Gra|nular` 选 `Granular` → `Granularnular`).
fn combo_candidates(options: &[String], text: &str, word: &str) -> Vec<egui::Suggestion> {
    // word 恒为 text 的前缀(word_boundary 恒 false),字节长度即可判「到结尾了」.
    if word.len() != text.len() {
        return Vec::new();
    }
    combo_suggestions(options, word)
}

/// combo 的补全候选:大小写不敏感的前缀过滤;空输入给全部候选.
///
/// 空输入返回全部是刻意的 —— 输入框一获得焦点就能看见有哪些可选值,与右侧
/// 「候选」下拉一致;敲了字以后才收窄.
fn combo_suggestions(options: &[String], word: &str) -> Vec<egui::Suggestion> {
    let word = word.trim().to_lowercase();
    options
        .iter()
        .filter(|opt| word.is_empty() || opt.to_lowercase().starts_with(&word))
        .map(|opt| egui::Suggestion::new(opt.as_str()))
        .collect()
}

/// 「候选」下拉按钮的固定宽度(像素).
const MENU_BUTTON_WIDTH: f32 = 56.0;

#[cfg(test)]
mod combo_tests {
    use super::combo_candidates;

    #[test]
    fn completion_only_fires_when_the_whole_value_can_be_replaced() {
        let options = vec!["Granular".to_string()];
        // 光标在结尾:整值就是那个词,给候选.
        assert_eq!(combo_candidates(&options, "Gra", "Gra").len(), 1);
        // 光标在中间(word 只是前缀):给了候选就会把后半段留下,所以不给.
        assert!(combo_candidates(&options, "GraX", "Gra").is_empty());
    }
}

#[cfg(test)]
mod path_completion_tests {
    use super::{MAX_PATH_SUGGESTIONS, PathEntry, list_dir, path_candidates, split_path_prefix};
    use crate::schema::PathKind;

    fn dir(name: &str) -> PathEntry {
        PathEntry {
            name: name.to_owned(),
            is_dir: true,
        }
    }

    fn file(name: &str) -> PathEntry {
        PathEntry {
            name: name.to_owned(),
            is_dir: false,
        }
    }

    fn inserts(text: &str, entries: &[PathEntry], kind: PathKind) -> Vec<String> {
        path_candidates(text, entries, kind)
            .into_iter()
            .map(|s| s.insert)
            .collect()
    }

    #[test]
    fn splits_at_the_last_separator_and_keeps_it_in_the_directory_part() {
        assert_eq!(split_path_prefix("~/Doc"), ("~/", "Doc"));
        assert_eq!(split_path_prefix("a/b/"), ("a/b/", ""));
        assert_eq!(split_path_prefix("plain"), ("", "plain"));
        assert_eq!(split_path_prefix("/"), ("/", ""));
    }

    #[test]
    fn directories_get_a_trailing_separator_and_sort_before_files() {
        let entries = [file("notes.txt"), dir("Users"), dir("usr")];
        assert_eq!(
            inserts("/t/", &entries, PathKind::File),
            vec!["/t/Users/", "/t/usr/", "/t/notes.txt"]
        );
    }

    #[test]
    fn directory_only_fields_hide_files() {
        let entries = [dir("src"), file("README.md")];
        assert_eq!(
            inserts("/t/", &entries, PathKind::Directory),
            vec!["/t/src/"]
        );
    }

    #[test]
    fn prefix_filter_ignores_case_and_keeps_the_users_own_spelling() {
        let entries = [dir("Documents"), dir("Downloads"), dir("Music")];
        assert_eq!(
            inserts("~/do", &entries, PathKind::File),
            vec!["~/Documents/", "~/Downloads/"]
        );
    }

    #[test]
    fn empty_input_suggests_nothing() {
        assert!(inserts("", &[dir("Documents")], PathKind::File).is_empty());
    }

    #[test]
    fn dotfiles_only_show_up_when_the_prefix_starts_with_a_dot() {
        let entries = [dir(".git"), dir("src")];
        assert_eq!(inserts("/t/", &entries, PathKind::File), vec!["/t/src/"]);
        assert_eq!(inserts("/t/.", &entries, PathKind::File), vec!["/t/.git/"]);
    }

    #[test]
    fn suggestions_are_capped() {
        let entries: Vec<_> = (0..80).map(|i| dir(&format!("d{i:02}"))).collect();
        assert_eq!(
            inserts("/t/", &entries, PathKind::File).len(),
            MAX_PATH_SUGGESTIONS
        );
    }

    #[test]
    fn list_dir_reports_directories_and_files_and_stays_quiet_on_errors() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("sub")).unwrap();
        std::fs::write(tmp.path().join("f.txt"), "").unwrap();
        let mut entries: Vec<_> = list_dir(tmp.path())
            .into_iter()
            .map(|e| (e.name, e.is_dir))
            .collect();
        entries.sort();
        assert_eq!(
            entries,
            vec![("f.txt".to_owned(), false), ("sub".to_owned(), true)]
        );
        assert!(list_dir(&tmp.path().join("does-not-exist")).is_empty());
    }
}

/// `type: "date"` 的渲染.
///
/// 用 `egui_extras::DatePickerButton` —— 它与 egui 同属 `emilk/egui` workspace,
/// 是一方件,年 / 月下拉、日历网格、周末高亮、键盘操作都由它提供.自己画一套日历
/// 网格是重复造轮子,并且闰年 / 月长 / 周首日这些边界最容易写错.
///
/// 值以 `YYYY-MM-DD` 字符串进 state、落盘,只在渲染这一层转成 `jiff::civil::Date`.
/// schema 与 output 都是给人读的文本,存字符串比存序列化后的结构体自解释得多.
fn render_date(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    let stored = state
        .get(&item.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let label_id = labelled_with_key(ui, state, item, label_color_fallback, view, lang);

    let resp = ui
        .horizontal(|ui| {
            // state 里的值理论上一定能解析(加载期 matches_type 已经拦过),
            // 但渲染层不假设:解析不出来退回 default,再不行用今天 ——
            // 宁可显示一个可用的日期,也不要让控件渲染不出来.
            let mut date = crate::schema::parse_date(&stored)
                .or_else(|| item.default.as_str().and_then(crate::schema::parse_date))
                .unwrap_or_else(today);
            let resp = ui.add(
                egui_extras::DatePickerButton::new(&mut date)
                    // 每个字段一个 id:不加的话多个日期字段会共享同一份展开状态.
                    .id_salt(item.key.as_str())
                    // 关掉日历 emoji 图标:字体缺该字形时会画成豆腐块,而 headless
                    // 测试看不出来(galley 里仍是原文、宽度也非零).同一条理由见
                    // `labelled_with_key` 里用 ASCII `*` 而不是 `●`.
                    .show_icon(false),
            );
            if resp.changed() {
                state.set_with_undo(
                    undo_stack,
                    &item.key,
                    Value::String(crate::schema::format_date(date)),
                );
            }
            // 可点提示.`DatePickerButton` 自带的日历图标是 emoji:`📆` 在 0.37 之前的
            // 字体链里没有字形(画成豆腐块),所以那边一直 `show_icon(false)`.
            // 0.37 起系统字体能兜底出字形(实测 `📆` 已通过 `has_glyphs`),但换回
            // 彩色 emoji 属于观感改动,没做;现在用右侧 `▼`,与 combo / string_enum 的
            // 「可展开」语义一致.
            let marker_size = ui
                .style()
                .text_styles
                .get(&egui::TextStyle::Body)
                .map_or(13.0, |f| f.size)
                * 0.8;
            let marker_color = ui.visuals().weak_text_color();
            ui.label(RichText::new('▼').size(marker_size).color(marker_color));
            resp
        })
        .inner;
    attach_widget_relations(&resp, label_id);
}

/// 今天(系统时区).
///
/// `TimeZone::system()` 在取不到系统时区时回退 UTC 而不是报错,`Timestamp::now()`
/// 同理 —— 这个函数只在 state 与 `default` 都解析不出来时兜底,不该成为新的失败点.
fn today() -> jiff::civil::Date {
    jiff::Timestamp::now()
        .to_zoned(jiff::tz::TimeZone::system())
        .date()
}

/// 键值对编辑期间暂存在 egui 临时内存里的状态.
///
/// 为什么需要缓冲:用户把键从 `a` 改成 `b` 的中途会经过空串,而"空键"和"重复键"
/// 在 JSON 对象里都表达不了.如果每敲一下都往 state 里塞,中间态会丢行 ——
/// 所以**只在整批合法时才提交**,不合法时把编辑中的内容留在缓冲里并给出提示.
#[derive(Clone)]
struct KeyValueEdit {
    rows: Vec<(String, String)>,
    /// 上次与 state 对齐时的**行**(不是 `Value`).用来区分"用户正在编辑"和
    /// "state 被外部改了"(撤销 / 重置 / schema 重载)—— 后者要覆盖缓冲,前者不能.
    ///
    /// 存行而不是存 `Value`:`IndexMap` 的 `PartialEq` 不看顺序,存 `Value` 的话
    /// 一次只改顺序的外部变更(撤销一次重排)会被判成"没变",缓冲不跟着回退.
    seen: Vec<(String, String)>,
}

/// `type: "key_value"` 的渲染:一行一对 `[键] = [值] [删除]`,底部「+ 添加一项」.
fn render_key_value(
    ui: &mut Ui,
    state: &mut AppState,
    undo_stack: &mut UndoStack,
    item: &ConfigItem,
    label_color_fallback: Option<egui::Color32>,
    view: Option<&crate::schema::ItemResolvedView>,
    lang: Lang,
) {
    // 只摊行、不先 clone 整个 `Value`:200 行时那一份 Value 就是 400 次 String 分配,
    // 而这里每帧本来就要摊一次行.
    let stored_rows = state
        .get(&item.key)
        .map(rows_from_object)
        .unwrap_or_default();
    // 缓冲与 state 的比较**必须是保序的**.`Value::Object` 底层是 `IndexMap`
    // (serde_json 开了 `preserve_order`),它的 `PartialEq` **不比较顺序** ——
    // 拿对象比对象,"把两行的键对调"得到的对象和原来的判等,于是重排既不会被
    // 提交、外部改了顺序也同步不过来.摊成有序的行来比,顺序才是真的.
    // 编辑缓冲是**临时数据**(`insert_temp` / `get_temp*`),不参与 egui 的持久化:
    // `persistence` 开着的那些构建里,只有 `insert_persisted` 写进去的值带
    // `serialize_fn`(egui `IdTypeMap::new_temp` 那份是 `None`),`Memory` 落盘时
    // 整批跳过.所以半截输入不会跟着上次会话回来 —— 下面那条 `seen != stored_rows`
    // 只管会话内的外部变更(撤销 / 重置 / 重载),不是跨会话的兜底.
    // 必须按 session 分作用域:`item.key` 在多 session 下会重名,全局 id 会让两个
    // 标签页共用同一份半截输入 —— 在 A 改到非法状态,切到 B 会看到 A 的草稿.
    let buf_id = render_scope(ui.ctx()).with(("configen_kv_edit", item.key.as_str()));
    let mut edit: KeyValueEdit = ui.data_mut(|d| {
        d.get_temp_mut_or_insert_with(buf_id, || KeyValueEdit {
            rows: stored_rows.clone(),
            seen: stored_rows.clone(),
        })
        .clone()
    });
    // state 被外部改过(撤销 / 重置 / 重载)→ 以 state 为准,覆盖缓冲.
    // (`stored_rows` 下面提交段还要用,这里两处都得 clone —— 只有真发生外部变更
    // 的那一帧才走到.)
    if edit.seen != stored_rows {
        edit.rows = stored_rows.clone();
        edit.seen = stored_rows.clone();
    }

    // key_value 是"一行两个输入框 + 三个按钮"的行编辑器,没有**一个**主控件可挂,
    // 所以字段名的无障碍关联在这里缺席(整行的「重置为默认」右键菜单由 `render_item`
    // 挂在 frame 上,不依赖主控件).
    let _label_id = labelled_with_key(ui, state, item, label_color_fallback, view, lang);

    let placeholder = item.placeholder.as_deref().map(str::to_string);
    let mut remove_at: Option<usize> = None;
    let mut add_row = false;
    let mut move_row: Option<(usize, i32)> = None;
    let total = edit.rows.len();

    // 同 string_list:整块包在一个 vertical 里.`render_item` 的 body 是
    // left_to_right,连排兄弟控件会流出屏幕被裁掉.
    ui.vertical(|ui| {
        for (i, (k, v)) in edit.rows.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    let gap = ui.spacing().item_spacing.x;
                    let h = ui.spacing().interact_size.y;
                    // 本行共 6 个兄弟控件:键框 / 「=」/ 值框 / ↑ / ↓ / 删除按钮.
                    // 「=」和按钮都是固定宽度,必须一起从行宽里扣掉,否则整行恒定
                    // 溢出并把父 ui 的 max_rect 撑宽,连累后面的行.详见 [`flexible_width`].
                    let rest = flexible_width(
                        ui.available_width(),
                        &[
                            EQ_WIDTH,
                            MOVE_BUTTON_WIDTH,
                            MOVE_BUTTON_WIDTH,
                            REMOVE_BUTTON_WIDTH,
                        ],
                        2,
                        gap,
                    );
                    let key_w = item.text_width.unwrap_or(rest * KEY_SHARE);
                    let val_w = (rest - key_w).max(60.0);

                    ui.add(
                        TextEdit::singleline(k)
                            .desired_width(key_w)
                            .hint_text(t(lang, "form.kv.key")),
                    );
                    // 用 add_sized 把「=」的宽度钉死:label 的自然宽度随字体变化,
                    // 不钉死就没法和上面扣掉的 EQ_WIDTH 对齐.
                    ui.add_sized([EQ_WIDTH, h], egui::Label::new("="));
                    let mut te = TextEdit::singleline(v)
                        .desired_width(val_w)
                        .hint_text(placeholder.clone().unwrap_or_default());
                    te = apply_monospace(te, item);
                    ui.add(te);

                    // 上下移动:键的落盘顺序**就是**用户看到的顺序(见
                    // `rows_survive_a_round_trip_in_declaration_order`),挪一个键原本
                    // 只能删了重加 —— 值还得重新敲一遍.首行禁用「上移」、末行禁用
                    // 「下移」,与 `string_list` 一致.
                    let up = ui.add_enabled(
                        i > 0,
                        egui::Button::new("↑").min_size(egui::vec2(MOVE_BUTTON_WIDTH, h)),
                    );
                    if up.accessible_name(t(lang, "form.move_up")).clicked() {
                        move_row = Some((i, -1));
                    }
                    let down = ui.add_enabled(
                        i + 1 < total,
                        egui::Button::new("↓").min_size(egui::vec2(MOVE_BUTTON_WIDTH, h)),
                    );
                    if down.accessible_name(t(lang, "form.move_down")).clicked() {
                        move_row = Some((i, 1));
                    }

                    let btn = egui::Button::new(t(lang, "form.remove"));
                    if ui.add_sized([REMOVE_BUTTON_WIDTH, h], btn).clicked() {
                        remove_at = Some(i);
                    }
                });
            });
        }
        if ui.button(t(lang, "form.add_row")).clicked() {
            add_row = true;
        }
        // 提示必须画在这个 vertical **里面**:每行按 `flexible_width` 占满整行宽,
        // 在 vertical 之后再画会被排到 body 右边缘之外裁掉(行内非法时用户只会看到
        // 「改了但盘上没变」,没有任何解释).代价是提示反映的是**本帧点击之前**的行,
        // 刚点「+ 添加一项」多出的空行要到下一帧才标红 —— egui 一次输入一帧,看不出来.
        if let Some(msg) = key_value_problem(&edit.rows, lang) {
            ui.colored_label(ui.visuals().error_fg_color, msg);
        }
    });

    apply_row_removal_and_move(&mut edit.rows, remove_at, move_row);
    if add_row {
        edit.rows.push((String::new(), String::new()));
    }

    // 只有整批合法才提交.不合法时留在缓冲里(提示已在上面 vertical 内画出) ——
    // 强行提交会让中间态覆盖掉别的行.
    if key_value_problem(&edit.rows, lang).is_none() {
        // 比**行**而不是比对象:见上面 `stored_rows` 那段 —— 对象相等不看顺序,
        // 只按顺序换一下就提交不了.
        if edit.rows != stored_rows {
            state.set_with_undo(undo_stack, &item.key, object_from_rows(&edit.rows));
        }
        // 只在真的变了才写回 —— 无条件赋值等于每帧再 clone 一整份行.
        if edit.seen != edit.rows {
            edit.seen = edit.rows.clone();
        }
    }
    ui.data_mut(|d| d.insert_temp(buf_id, edit));
}

/// 应用本帧收集到的行操作:**先删除、再移动**,与两个行编辑器原有的顺序一致.
///
/// 移动守卫是两道,缺一不可:`checked_add_signed` 挡 `i=0, delta=-1` 的 usize
/// 绕回;`i < len` 挡**同一帧里先删过一行**的情况 —— `move_row` 记的是删除前的
/// 下标,删除后可能已经越界(`swap` 会 panic 掉 UI 线程).
fn apply_row_removal_and_move<T>(
    rows: &mut Vec<T>,
    remove_at: Option<usize>,
    move_row: Option<(usize, i32)>,
) {
    if let Some(i) = remove_at {
        rows.remove(i);
    }
    if let Some((i, delta)) = move_row
        && let Some(j) = i.checked_add_signed(delta as isize)
        && i < rows.len()
        && j < rows.len()
    {
        rows.swap(i, j);
    }
}

/// 键输入框占「去掉固定控件后的宽度」的比例.剩下给值 ——
/// 配置里的键通常比值短(env 名 / header 名 / 标签名),但也不能太窄.
const KEY_SHARE: f32 = 0.38;

/// 键值对行里「=」那一列的固定宽度.用 `add_sized` 钉死,保证各行的值输入框左边界对齐.
const EQ_WIDTH: f32 = 16.0;

/// 把 state 里的对象摊成有序行;非对象 / 非字符串值一律按空串处理.
fn rows_from_object(value: &Value) -> Vec<(String, String)> {
    value
        .as_object()
        .map(|m| {
            m.iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// 把有序行组装回 JSON 对象.调用方须先用 [`key_value_problem`] 确认整批合法.
fn object_from_rows(rows: &[(String, String)]) -> Value {
    let mut map = serde_json::Map::new();
    for (k, v) in rows {
        map.insert(k.clone(), Value::String(v.clone()));
    }
    Value::Object(map)
}

/// 整批行是否可提交.`Some(说明)` 表示不可提交,并给出面向用户的原因.
fn key_value_problem(rows: &[(String, String)], lang: Lang) -> Option<String> {
    if rows.iter().any(|(k, _)| k.trim().is_empty()) {
        return Some(t(lang, "form.kv.key_empty").to_string());
    }
    let mut seen = std::collections::HashSet::new();
    for (k, _) in rows {
        if !seen.insert(k) {
            return Some(t_fmt(
                lang,
                "form.kv.key_duplicate",
                &[("key", &format!("{k:?}"))],
            ));
        }
    }
    None
}

/// 把一个路径选择请求追加进 [`PATH_PICK_KEY`] 队列.
fn push_path_pick(ui: &Ui, item_key: &str, row: Option<usize>) {
    let id = egui::Id::unique(PATH_PICK_KEY);
    let mut pending: Vec<PathPick> = ui.ctx().memory(|m| m.data.get_temp(id).unwrap_or_default());
    pending.push((item_key.to_string(), row));
    ui.ctx().memory_mut(|m| {
        m.data.insert_temp(id, pending);
    });
}

#[cfg(test)]
mod key_value_tests {
    use super::{key_value_problem, object_from_rows, rows_from_object};
    use crate::i18n::Lang;
    use serde_json::json;

    #[test]
    fn rows_survive_a_round_trip_in_declaration_order() {
        // serde_json 开了 preserve_order,顺序必须原样保留 ——
        // 否则用户每次打开程序,output 里的键序都会变.
        let v = json!({"z": "1", "a": "2", "m": "3"});
        let rows = rows_from_object(&v);
        assert_eq!(
            rows,
            vec![
                ("z".to_string(), "1".to_string()),
                ("a".to_string(), "2".to_string()),
                ("m".to_string(), "3".to_string()),
            ]
        );
        assert_eq!(object_from_rows(&rows), v);
    }

    #[test]
    fn non_object_or_non_string_values_degrade_to_empty_rows() {
        assert!(rows_from_object(&json!(null)).is_empty());
        assert!(rows_from_object(&json!([1, 2])).is_empty());
        // 值不是字符串时按空串处理,而不是丢弃整行 —— 行还在,用户能改.
        assert_eq!(
            rows_from_object(&json!({"a": 1})),
            vec![("a".to_string(), String::new())]
        );
    }

    #[test]
    fn empty_key_blocks_commit() {
        assert_eq!(
            key_value_problem(
                &[("a".into(), "1".into()), (String::new(), "2".into())],
                Lang::Zh
            ),
            Some("键不能为空".to_string())
        );
        // 只有空白的键同样不算数.
        assert!(key_value_problem(&[("  ".into(), "1".into())], Lang::Zh).is_some());
    }

    #[test]
    fn duplicate_key_blocks_commit_and_names_the_offender() {
        let msg = key_value_problem(
            &[
                ("a".into(), "1".into()),
                ("b".into(), "2".into()),
                ("a".into(), "3".into()),
            ],
            Lang::Zh,
        )
        .expect("重复键必须被拦下");
        assert!(msg.contains("\"a\""), "提示要点出是哪个键重复:{msg}");
    }

    #[test]
    fn empty_list_is_committable() {
        // 全删光是合法状态,对应空对象 —— 不能把"空"当成"没配".
        assert_eq!(key_value_problem(&[], Lang::Zh), None);
        assert_eq!(object_from_rows(&[]), json!({}));
    }

    #[test]
    fn empty_value_is_committable() {
        // 值可以先留空(用户先写键再写值),只有键有非空/唯一约束.
        assert_eq!(
            key_value_problem(&[("a".into(), String::new())], Lang::Zh),
            None
        );
    }
}

#[cfg(test)]
mod trailing_button_width_tests {
    use super::{
        BROWSE_BUTTON_WIDTH, EQ_WIDTH, MIN_FLEXIBLE_WIDTH, REMOVE_BUTTON_WIDTH, flexible_width,
    };

    #[test]
    fn flexible_width_leaves_room_for_every_fixed_sibling_and_gap() {
        // 1000px 行宽 - 96px 按钮 - 1 个间距(共 2 个控件).
        assert_eq!(
            flexible_width(1000.0, &[BROWSE_BUTTON_WIDTH], 1, 8.0),
            896.0
        );
        // 5 个控件 = 4 个间距;固定控件是「浏览 + 上移 + 下移 + 删除」.
        assert_eq!(
            flexible_width(
                1000.0,
                &[
                    BROWSE_BUTTON_WIDTH,
                    super::MOVE_BUTTON_WIDTH,
                    super::MOVE_BUTTON_WIDTH,
                    REMOVE_BUTTON_WIDTH
                ],
                1,
                8.0
            ),
            1000.0 - 96.0 - 28.0 - 28.0 - 56.0 - 4.0 * 8.0
        );
    }

    /// 间距个数必须由控件总数推出来 —— 手写个数正是 0.12.0 `key_value`
    /// 恒定溢出 23px 的原因(4 个控件之间是 3 个间距,当时只扣了 2 个).
    #[test]
    fn gap_count_is_derived_from_the_sibling_count() {
        // key_value:键框 + 值框(2 个弹性)+「=」+ ↑ + ↓ + 删除按钮(4 个固定)= 6 个控件.
        let kv = flexible_width(
            1000.0,
            &[
                EQ_WIDTH,
                super::MOVE_BUTTON_WIDTH,
                super::MOVE_BUTTON_WIDTH,
                REMOVE_BUTTON_WIDTH,
            ],
            2,
            8.0,
        );
        assert_eq!(kv, 1000.0 - 16.0 - 28.0 - 28.0 - 56.0 - 5.0 * 8.0);
    }

    #[test]
    fn flexible_width_never_collapses_in_a_narrow_row() {
        // 窗口被拖得很窄时,宁可整行溢出,也不要把文本框压成 0 宽.
        for avail in [120.0_f32, 0.0, -50.0] {
            assert_eq!(
                flexible_width(avail, &[BROWSE_BUTTON_WIDTH], 1, 8.0),
                MIN_FLEXIBLE_WIDTH
            );
        }
    }
}

#[cfg(test)]
mod stepper_tests {
    use super::*;

    #[test]
    fn stepper_button_change_is_committed_even_when_drag_response_is_unchanged() {
        let item = ConfigItem::new(
            "timeout",
            "Timeout",
            ConfigType::Integer,
            serde_json::json!(5000),
        );
        let schema = crate::schema::ConfigSchema {
            title: None,
            window: None,
            output: None,
            theme: None,
            ui: None,
            profiles: Default::default(),
            recipes: Default::default(),
            extends: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion: None,
            configs: vec![item.clone()],
            groups: None,
            section_order: None,
            actions: None,
            font: None,
        };
        let mut state = AppState::from_schema(&schema);
        let mut undo = UndoStack::new();

        commit_stepper_value(&mut state, &mut undo, &item, 5100.0, true, true);

        assert_eq!(state.get("timeout"), Some(&serde_json::json!(5100)));
    }

    #[test]
    fn unchanged_stepper_does_not_create_undo_entry() {
        let item = ConfigItem::new(
            "timeout",
            "Timeout",
            ConfigType::Integer,
            serde_json::json!(5000),
        );
        let schema = crate::schema::ConfigSchema {
            title: None,
            window: None,
            output: None,
            theme: None,
            ui: None,
            profiles: Default::default(),
            recipes: Default::default(),
            extends: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion: None,
            configs: vec![item.clone()],
            groups: None,
            section_order: None,
            actions: None,
            font: None,
        };
        let mut state = AppState::from_schema(&schema);
        let mut undo = UndoStack::new();

        commit_stepper_value(&mut state, &mut undo, &item, 5000.0, true, false);

        assert_eq!(state.get("timeout"), Some(&serde_json::json!(5000)));
        assert!(!undo.can_undo());
    }

    /// 非有限值不能写回:`serde_json` 会把它序列化成 `null`.
    ///
    /// 两个来源都真实存在:`DragValue` 的文本解析(`str::parse::<f64>`)接受
    /// `"inf"` / `"1e999"`,stepper 的 `value + step` 也能溢出成 `inf`.
    #[test]
    fn non_finite_values_are_not_written_back() {
        let schema = crate::schema::parse_schema(
            r#"{"configs":[{"key":"ratio","label":"Ratio","type":"number","default":1.5}]}"#,
        );
        let item = schema.configs[0].clone();
        let mut state = AppState::from_schema(&schema);
        let mut undo = UndoStack::new();

        commit_number_value(&mut state, &mut undo, &item, f64::INFINITY);
        commit_number_value(&mut state, &mut undo, &item, f64::NAN);
        assert_eq!(
            state.get("ratio"),
            Some(&serde_json::json!(1.5)),
            "非有限值进 state 后会被写成 null"
        );
        assert!(!undo.can_undo(), "被忽略的输入不该产生撤销记录");

        commit_number_value(&mut state, &mut undo, &item, 2.5);
        assert_eq!(state.get("ratio"), Some(&serde_json::json!(2.5)));
        assert!(undo.can_undo());
    }

    /// 整数 stepper 也走 f64 中转,同一批垃圾输入同样要拦.
    ///
    /// `f64 as i64` 是**饱和**转换:`inf` / `1e300` 落成 `i64::MAX`,`NaN` 落成 0.
    /// `number` 那条路由 [`commit_number_value`] 挡着,整数分支此前是裸 `as i64` ——
    /// 用户往 stepper 的文本框里粘一个 `inf`,state 与 output 里就多一个
    /// 9223372036854775807.
    #[test]
    fn integer_stepper_rejects_non_finite_and_out_of_range_input() {
        let schema = crate::schema::parse_schema(
            r#"{"configs":[{"key":"n","label":"N","type":"integer","default":5}]}"#,
        );
        let item = schema.configs[0].clone();

        for bad in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, 1e300, 9.3e18] {
            let mut state = AppState::from_schema(&schema);
            let mut undo = UndoStack::new();
            commit_stepper_value(&mut state, &mut undo, &item, bad, true, true);
            assert_eq!(
                state.get("n"),
                Some(&serde_json::json!(5)),
                "{bad} 不该被写成整数"
            );
            assert!(!undo.can_undo(), "{bad} 被拦下时不该产生撤销记录");
        }

        // 正常值照常提交.
        let mut state = AppState::from_schema(&schema);
        let mut undo = UndoStack::new();
        commit_stepper_value(&mut state, &mut undo, &item, 6.0, true, true);
        assert_eq!(state.get("n"), Some(&serde_json::json!(6)));
    }
}

#[cfg(test)]
mod row_op_tests {
    /// 同一帧里先删一行、再处理一个指向删除前行号的「上移」时,不能拿旧下标 swap.
    ///
    /// 两行列表:删除第 1 行 + 上移第 2 行(旧下标 1).删除后只剩 1 行,
    /// 旧守卫只查 `j < len`(`0 < 1` 通过),`swap(1, 0)` 越界 panic 掉 UI 线程.
    #[test]
    fn a_move_pointing_past_the_end_after_removal_is_skipped() {
        let mut rows = vec![String::from("first"), String::from("second")];
        super::apply_row_removal_and_move(&mut rows, Some(0), Some((1, -1)));
        assert_eq!(rows, vec![String::from("second")]);
    }
}
