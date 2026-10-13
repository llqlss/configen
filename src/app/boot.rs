use super::{
    AppState, ConfigApp, IndexMap, IndexSet, LEGACY_SCHEMA_ID, SchemaSession, SchemaSource,
    UndoStack, default_write_debounce,
};
use crate::cli::StartupOptions;
use crate::fonts::FontLoader;
use crate::info;
use crate::io::{
    PostSaveSummary, load_manifest_from, load_manifest_with_warning, load_schema_with_warning,
};
use crate::schema::{
    Manifest, ManifestError, compute_group_views, compute_item_views, theme_is_dark,
};
use crate::telemetry::StartupTimings;
use crate::watcher::WatcherHub;
use std::path::PathBuf;
use std::time::{Duration, Instant};

impl ConfigApp {
    /// 启动入口.
    /// 1. 优先尝试加载 manifest.json:成功 → 多 session 模式(本次启动创建首个 tab).
    /// 2. manifest 不存在 → legacy 模式:沿用老的 4 级回退查找 schema.json.
    /// 3. manifest 损坏 → legacy 模式 + 弹告警(让用户修复后再次启动).
    pub fn new() -> Self {
        Self::new_with(StartupOptions::default())
    }

    /// 带启动选项的构造入口(CLI 旗标走这里).
    ///
    /// `--schema` / `--output` 会**强制 legacy 单 schema 模式**:显式旗标必须权威,
    /// 否则 cwd 里存在 manifest.json 时 `--schema` 会被静默盖掉,用户看到的是
    /// 「我传了参数却没生效」.
    ///
    /// 注意这与 `CONFIGEN_SCHEMA` 环境变量的语义不同 —— 后者保留旧的「不强制」
    /// 行为以零回归,只在没有 manifest 时才生效.
    pub fn new_with(opts: StartupOptions) -> Self {
        let t_total_start = Instant::now();
        let mut timings = StartupTimings::default();

        // Stage 2:加载 manifest(或在 legacy 模式下加载 schema).
        // 耗时主要来自磁盘 IO + JSON 解析,5kB schema 通常 < 5ms 但首次冷启动可达 50ms+.
        // 必须先拿到 manifest 才能确定用户字体配置(`manifest.font` 或首个 schema.font).
        let t_schema_start = Instant::now();
        let force_legacy = opts.schema.is_some() || opts.output.is_some();
        let (manifest_opt, manifest_warning, loaded_path) = if force_legacy {
            (None, None, None)
        } else {
            match opts.manifest.as_ref() {
                // 显式 manifest:直接用它,不做 4 级发现.
                // `load_manifest_from` 内部会 expand_tilde,所以 `--manifest ~/x.json` 可用.
                Some(p) => load_manifest_from(std::slice::from_ref(p)),
                None => load_manifest_with_warning(),
            }
        };
        if let Some(w) = &manifest_warning {
            info!("[启动告警] manifest: {}", w.short());
        }
        timings.schema_load = t_schema_start.elapsed();

        // Stage 1(逻辑上后置):根据 manifest / 首个 schema 解析 user_font.
        // 优先级:`manifest.font` > 首个 active session 的 `schema.font` > None.
        // 注意:这里只在 manifest 模式下能拿到 schema 列表;legacy 模式要等
        // start_in_legacy_mode 拿到 schema 后再设置.为统一处理,我们在两路
        // 启动后再用 `resolve_user_font` 在 ConfigApp 上覆盖一次.
        let user_font = resolve_user_font_from_manifest(&manifest_opt);

        // Stage 1 真正发生:后台字体 spawn(异步,与其他阶段并行).
        let t_font_start = Instant::now();
        let cjk_loader = FontLoader::spawn(user_font);
        timings.cjk_font_spawn = t_font_start.elapsed();

        // Stage 3~6:分流到 start_with_manifest / start_in_legacy_mode,
        // 它们内部继续填 timings(state_init / derived / struct_init / first_flush).
        let mut app = if let Some(manifest) = manifest_opt {
            // loaded_path 在 manifest_opt 为 Some 时一定也是 Some(见 io.rs 实现约定)
            let loaded = loaded_path.expect("manifest 加载成功时必有路径");
            Self::start_with_manifest(manifest, manifest_warning, loaded, cjk_loader, &mut timings)
        } else {
            Self::start_in_legacy_mode(manifest_warning, cjk_loader, &mut timings, &opts)
        };
        // legacy 模式下首 schema 在 start_in_legacy_mode 内部加载,
        // 如果还没解析到 user_font(manifest 不存在 + legacy),这里补一次.
        if app.user_font.is_none()
            && let Some(s) = app.sessions.values().next()
            && let Some(f) = s.schema.font.clone()
        {
            app.user_font = Some(f.clone());
            app.label_color_fallback = f
                .default_color
                .as_deref()
                .and_then(crate::schema::parse_color);
        }
        timings.total = t_total_start.elapsed();
        app.startup_timings = timings;

        /// 解析启动期 user_font.优先级:
        /// 1. `manifest.font` (Some 直接覆盖)
        /// 2. manifest 中第一个 schema 路径对应的 `schema.font`(异步加载才能拿到,
        ///    这里只能看 manifest 列表里是否已 inline 有 font 字段).
        ///
        /// 注意:此函数只能拿到 manifest 顶层信息和 manifest 内嵌的 `ManifestEntry`,
        /// 真实 schema 文件的 `font` 字段在 start_with_manifest / start_in_legacy_mode
        /// 异步加载完 schema 文件后才会被解析,因此这里只能取「manifest 自身」的 font.
        fn resolve_user_font_from_manifest(
            manifest_opt: &Option<crate::schema::Manifest>,
        ) -> Option<crate::schema::FontConfig> {
            let m = manifest_opt.as_ref()?;
            if let Some(f) = m.font.clone() {
                return Some(f);
            }
            // 注:这里只能解析 manifest 自身的 font;真实 schema 文件的 font
            // 字段在 start_with_manifest / start_in_legacy_mode 异步加载完后,
            // 由调用方再补一次(见 ConfigApp::new 末尾的 legacy 补全逻辑).
            None
        }

        info!(
            "[启动] legacy_mode={} tabs={} sessions={} timings=[{}]",
            app.legacy_mode,
            app.open_tabs.len(),
            app.sessions.len(),
            app.startup_timings.format_summary(),
        );
        app
    }

    /// 多 session 模式启动.
    fn start_with_manifest(
        manifest: Manifest,
        manifest_warning: Option<ManifestError>,
        loaded_path: PathBuf,
        cjk_loader: FontLoader,
        timings: &mut StartupTimings,
    ) -> Self {
        // state_init 在 manifest 模式下基本为 0(只有 IndexMap / IndexSet 的空分配),
        // 与 legacy 模式合并到 struct_init 里更直观.
        let t_state_start = Instant::now();
        let mut sessions = IndexMap::new();
        let mut open_tabs = IndexSet::new();
        let mut active = None;
        if let Some(first_entry) = manifest.schemas.first() {
            let id = first_entry.id.clone();
            let (session, _warn) = SchemaSession::from_manifest_entry(
                first_entry,
                // 相对路径按 manifest 所在目录解析,见 `SchemaSession::from_manifest_entry`.
                loaded_path.parent(),
            );
            sessions.insert(id.clone(), session);
            open_tabs.insert(id.clone());
            active = Some(id);
        }
        timings.state_init = t_state_start.elapsed();
        let t_struct_start = Instant::now();
        let mut app = Self {
            manifest,
            sessions,
            open_tabs,
            active,
            legacy_mode: false,
            manifest_warning,
            manifest_loaded_path: Some(loaded_path),
            toast: None,
            pending_action_confirms: Vec::new(),
            pending_schema_removals: Vec::new(),
            show_help: false,
            dark_theme: false,
            theme_applied: false,
            last_repaint_at: Instant::now(),
            last_global_schema_check: Instant::now(),
            last_global_output_check: Instant::now(),
            cjk_loader,
            user_font: None,
            label_color_fallback: None,
            post_save_errors: std::collections::VecDeque::new(),
            show_post_save_errors_window: false,
            show_lint_window: false,
            lint_snapshot: None,
            show_preview: false,
            pending_close_confirm: false,
            close_confirmed: false,
            search_query: None,
            search_focus_pending: false,
            only_modified: false,
            force_groups_open: None,
            // 初值必须是"已经与当前过滤条件一致"的那个值,不能靠 `None` 表示"还没见过":
            // 那样首帧会被判成"条件变了",一进应用就把所有 `default_open = false`
            // 的分组弹开.
            filter_snapshot: (None, false),
            any_post_save_pending: false,
            previous_window_size: None,
            previous_min_size: None,
            previous_resizable: None,
            previous_always_on_top: None,
            previous_title: None,
            pending_viewport_cmds: Vec::new(),
            startup_window_preset: None,
            // 失败一律走 empty():不创建 notify 后台线程,所有 watch/unwatch 返回 Err,
            // 但 UI 的 5s mtime 兜底轮询仍能 reload schema.
            // 启动 watcher hub(失败退化到 empty 模式,5s mtime 兜底轮询接管).
            watcher: WatcherHub::new_or_empty(),
            pending_external_changes: std::collections::HashMap::new(),
            schema_reload_rxs: std::collections::HashMap::new(),
            reveal_executor: Box::new(crate::io::SystemReveal),
            // manifest 模式构造时其他阶段已先并行填好;只有 struct_init 真正串行写入.
            startup_timings: *timings,
        };
        timings.struct_init = t_struct_start.elapsed();
        // derived:dark_theme / window title 是从已构造好的 app 派生,放最后.
        let t_derived_start = Instant::now();
        if let Some(id) = app.active.clone()
            && let Some(s) = app.sessions.get(&id)
        {
            app.dark_theme =
                crate::schema::theme_is_dark_with_manifest(Some(&app.manifest), &s.schema);
        }
        app.queue_window_title_change(&app.current_window_title());
        // 启动期 preset 位置:首帧 monitor_size 可用时再发 OuterPosition.
        // 仅当 schema 显式给出 preset 时记录;xy 模式由 main.rs 在 NativeOptions 阶段处理.
        app.startup_window_preset = app
            .first_schema_or_default()
            .window
            .as_ref()
            .and_then(|w| w.position);
        timings.derived = t_derived_start.elapsed();
        // manifest 模式不在启动期写盘:first_flush 保持 0.
        timings.first_flush = Duration::ZERO;
        app.startup_timings = *timings;
        app
    }

    /// legacy 模式启动.
    fn start_in_legacy_mode(
        manifest_warning: Option<ManifestError>,
        cjk_loader: FontLoader,
        timings: &mut StartupTimings,
        opts: &StartupOptions,
    ) -> Self {
        // state_init 涵盖 schema 应用 → AppState → theme 判断 / mtime 检查 / channel 创建.
        let t_state_start = Instant::now();
        let (mut schema, source, schema_load_warning) = match opts.schema.as_ref() {
            // 显式路径用 `load_schema_for`,不走 4 级回退.
            //
            // 不能用 `load_schema_with_warning_from(Some(p), ..)`:那个入口把显式路径
            // 当成 env override 的一种,找不到时会继续回退 cwd / exe / home ——
            // 对环境变量是向后兼容,对显式 CLI 旗标是错的(用户打错路径却启动成功,
            // 于是又一次「我在编辑什么?」).
            Some(p) => crate::io::load_schema_for(p),
            None => load_schema_with_warning(),
        };
        if let Some(out) = opts.output.as_ref() {
            crate::cli::apply_output_override(&mut schema, out);
        }
        // legacy 模式:self.manifest 是 Manifest::empty() (theme/title/repaint 均为 None),
        // 等价于 helper 不干预,这里直接走 schema 即可.
        let dark_theme = theme_is_dark(&schema);
        // ROUND-3a BUG-4:见 `from_manifest_entry` 同款注释 — canonicalize 让
        //   watcher event 匹配能命中.
        let output_path = schema
            .output
            .as_ref()
            .map(|o| crate::watcher::canonicalize_path(&o.path));
        let state = AppState::from_schema(&schema);
        let mut session = SchemaSession::new_with_state(schema, source, output_path, state);
        session.schema_load_warning = schema_load_warning;
        // 与 `from_manifest_entry` 同款:loader 把 raw 丢掉了,这里按 source 重读一次.
        session.refresh_lint_from_source();
        // legacy 启动同样要跑 `trigger = "load"`:这条路不经过
        // `from_manifest_entry`,漏接的话用户有没有 manifest 会拿到两种行为。
        // 启动期首次写盘在本函数末尾,晚于此处 —— load action 先跑、首次写盘后跑。
        session.fire_load_actions();
        timings.state_init = t_state_start.elapsed();
        let t_struct_start = Instant::now();
        let mut sessions = IndexMap::new();
        sessions.insert(LEGACY_SCHEMA_ID.to_string(), session);
        let mut open_tabs = IndexSet::new();
        open_tabs.insert(LEGACY_SCHEMA_ID.to_string());
        let app = Self {
            manifest: Manifest::empty(),
            sessions,
            open_tabs,
            active: Some(LEGACY_SCHEMA_ID.to_string()),
            legacy_mode: true,
            manifest_warning,
            manifest_loaded_path: None,
            toast: None,
            pending_action_confirms: Vec::new(),
            pending_schema_removals: Vec::new(),
            show_help: false,
            dark_theme,
            theme_applied: false,
            last_repaint_at: Instant::now(),
            last_global_schema_check: Instant::now(),
            last_global_output_check: Instant::now(),
            cjk_loader,
            user_font: None,
            label_color_fallback: None,
            post_save_errors: std::collections::VecDeque::new(),
            show_post_save_errors_window: false,
            show_lint_window: false,
            lint_snapshot: None,
            show_preview: false,
            pending_close_confirm: false,
            close_confirmed: false,
            search_query: None,
            search_focus_pending: false,
            only_modified: false,
            force_groups_open: None,
            // 初值必须是"已经与当前过滤条件一致"的那个值,不能靠 `None` 表示"还没见过":
            // 那样首帧会被判成"条件变了",一进应用就把所有 `default_open = false`
            // 的分组弹开.
            filter_snapshot: (None, false),
            any_post_save_pending: false,
            previous_window_size: None,
            previous_min_size: None,
            previous_resizable: None,
            previous_always_on_top: None,
            previous_title: None,
            pending_viewport_cmds: Vec::new(),
            startup_window_preset: None,
            // 失败一律走 empty():不创建 notify 后台线程,所有 watch/unwatch 返回 Err,
            // 但 UI 的 5s mtime 兜底轮询仍能 reload schema.
            // 启动 watcher hub(失败退化到 empty 模式,5s mtime 兜底轮询接管).
            watcher: WatcherHub::new_or_empty(),
            pending_external_changes: std::collections::HashMap::new(),
            schema_reload_rxs: std::collections::HashMap::new(),
            reveal_executor: Box::new(crate::io::SystemReveal),
            startup_timings: *timings,
        };
        timings.struct_init = t_struct_start.elapsed();
        // legacy 模式下派生计算只有 dark_theme,已在 state_init 内一并完成,
        // 这里仍测一次以保证 format_summary 字段稳定.
        let t_derived_start = Instant::now();
        timings.derived = t_derived_start.elapsed();
        // 启动期 preset 位置:首帧 monitor_size 可用时再发 OuterPosition.
        let mut app = app;
        app.startup_window_preset = app
            .first_schema_or_default()
            .window
            .as_ref()
            .and_then(|w| w.position);
        // first_flush:legacy + auto 模式 + output 已配置且**尚不存在** → 启动期立即写盘.
        // 已存在的文件不写(见 `new_with_state` 的 `dirty_at_start`),否则每次启动都会
        // 白白重写一遍用户的文件.
        // 内置 schema 不会走到这里:它的 `dirty_at_start` 是 false,见 `new_with_state`.
        let t_flush_start = Instant::now();
        if let Some(s) = app.sessions.get_mut(LEGACY_SCHEMA_ID)
            && s.dirty
            && s.output_path.is_some()
        {
            s.force_flush_now();
        }
        timings.first_flush = t_flush_start.elapsed();
        app.startup_timings = *timings;
        app
    }
    /// 测试 / 集成测试用构造函数:不启动 CJK 字体后台线程,默认 inline legacy 模式 + 空 manifest.
    /// 集成测试在 `tests/` 下作为独立 crate 编译,无法使用
    /// `#[cfg(test)]` 标注的方法,所以这里用 `#[doc(hidden)]` 暴露.
    #[doc(hidden)]
    pub fn new_for_test() -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<PostSaveSummary>();
        let schema = crate::schema::default_schema();
        let state = AppState::from_schema(&schema);
        let dark_theme = theme_is_dark(&schema);
        let item_views = compute_item_views(&schema);
        let group_views = compute_group_views(&schema);
        let session = SchemaSession {
            schema,
            state,
            source: SchemaSource::Builtin,
            output_path: None,
            dirty: false,
            manual_pending: false,
            last_write: Instant::now() - default_write_debounce(),
            last_save_at: None,
            last_save_error: None,
            write_dropped_no_output: false,
            undo_stack: UndoStack::new(),
            schema_mtime: None,
            output_mtime: None,
            schema_load_warning: None,
            lint: None,
            post_save_rx: rx,
            post_save_tx: tx,
            post_save_task_pending: false,
            write_in_progress: false,
            write_rx: None,
            schema_reload_in_progress: false,
            schema_epoch: 0,
            pending_toast: None,
            item_views,
            group_views,
        };
        let mut sessions = IndexMap::new();
        sessions.insert(LEGACY_SCHEMA_ID.to_string(), session);
        let mut open_tabs = IndexSet::new();
        open_tabs.insert(LEGACY_SCHEMA_ID.to_string());
        Self {
            manifest: Manifest::empty(),
            sessions,
            open_tabs,
            active: Some(LEGACY_SCHEMA_ID.to_string()),
            legacy_mode: true,
            manifest_warning: None,
            manifest_loaded_path: None,
            toast: None,
            pending_action_confirms: Vec::new(),
            pending_schema_removals: Vec::new(),
            show_help: false,
            dark_theme,
            theme_applied: true,
            last_repaint_at: Instant::now(),
            last_global_schema_check: Instant::now(),
            last_global_output_check: Instant::now(),
            cjk_loader: FontLoader::done(),
            user_font: None,
            label_color_fallback: None,
            post_save_errors: std::collections::VecDeque::new(),
            show_post_save_errors_window: false,
            show_lint_window: false,
            lint_snapshot: None,
            show_preview: false,
            pending_close_confirm: false,
            close_confirmed: false,
            search_query: None,
            search_focus_pending: false,
            only_modified: false,
            force_groups_open: None,
            // 初值必须是"已经与当前过滤条件一致"的那个值,不能靠 `None` 表示"还没见过":
            // 那样首帧会被判成"条件变了",一进应用就把所有 `default_open = false`
            // 的分组弹开.
            filter_snapshot: (None, false),
            any_post_save_pending: false,
            previous_window_size: None,
            previous_min_size: None,
            previous_resizable: None,
            previous_always_on_top: None,
            previous_title: None,
            pending_viewport_cmds: Vec::new(),
            startup_window_preset: None,
            // 失败一律走 empty():不创建 notify 后台线程,所有 watch/unwatch 返回 Err,
            // 但 UI 的 5s mtime 兜底轮询仍能 reload schema.
            // 启动 watcher hub(失败退化到 empty 模式,5s mtime 兜底轮询接管).
            watcher: WatcherHub::new_or_empty(),
            pending_external_changes: std::collections::HashMap::new(),
            schema_reload_rxs: std::collections::HashMap::new(),
            reveal_executor: Box::new(crate::io::SystemReveal),
            startup_timings: StartupTimings::default(),
        }
    }
}
