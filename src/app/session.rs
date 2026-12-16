use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use crate::i18n::{Lang, t, t_fmt};
use crate::info;
use crate::state::{AppState, UndoStack};

use super::{
    ConfigSchema, DoWriteOutcome, ManifestEntry, PostSaveSummary, SaveMode, SchemaLoadWarning,
    SchemaSession, SchemaSource, Toast, ToastKind, TriggerSource, default_write_debounce,
    effective_auto_save_interval_ms, load_schema_for, parse_color,
};
use crate::io::spawn_plan;
use crate::schema::{
    ActionContext, ActionPlan, ActionSkip, ActionSpec, ActionTrigger, WhenEnv, compute_group_views,
    compute_item_views, trimmed_or_default,
};

/// 同步写盘前等后台写盘落地的上限.
///
/// 正常后台写盘是毫秒级;等不到就说明它卡住了,此时**继续写**比不写安全 ——
/// 用户点保存时想要的是"现在写进去",而不是"等一个可能永远不回来的线程".
const WRITE_SETTLE_TIMEOUT: Duration = Duration::from_secs(5);

/// 启动期状态:output 文件已存在就沿用里面已保存的值,否则用 schema 默认.
///
/// manifest 与 legacy 两条启动路径共用 —— legacy 曾经漏了这一步,于是 `edit <schema>`
/// 和 `form` 拿默认值显示,提交时把用户现有文件覆盖成默认值.
pub(super) fn startup_state(
    schema: &ConfigSchema,
    source: &SchemaSource,
) -> (AppState, Option<String>) {
    let Some(cfg) = schema.output.as_ref() else {
        return (AppState::from_schema(schema), None);
    };
    // Builtin 也有固定的 output(默认 schema 指向 `~/.config/configen/example-output.json`).
    // 只认 File 会让之前保存过的示例配置在下次启动时被忽略,第一次编辑就覆盖它.
    let source_is_usable = match source {
        SchemaSource::File(p) => p.is_file(),
        SchemaSource::Builtin => true,
    };
    if !source_is_usable {
        return (AppState::from_schema(schema), None);
    }
    // `cfg.path` 是 schema 里写的原样路径;GUI 的写盘走 `resolve_output_path`,
    // 启动读取也必须走同一条,否则相对路径会去进程 cwd 找,找不到就用默认值,
    // 下一次保存再把磁盘上已有内容覆盖掉.
    let Some(path) = resolve_output_path(schema, source) else {
        return (AppState::from_schema(schema), None);
    };
    if !path.exists() {
        return (AppState::from_schema(schema), None);
    }
    // 目录 / FIFO / 设备文件不能当配置读:目录会报错,FIFO 更会直接阻塞 UI.
    // 统一当成启动读失败,交给上层暂停自动保存.
    if !path.is_file() {
        return (
            AppState::from_schema(schema),
            Some(format!(
                "读取 {} 失败:output 路径不是普通文件",
                path.display()
            )),
        );
    }
    match crate::io::read_output(&path, schema, cfg.format) {
        Ok(overrides) => {
            info!(
                "从 {} 读取已有 values({} 个 key)",
                path.display(),
                overrides.len()
            );
            (
                AppState::from_schema_with_overrides(schema, &overrides),
                None,
            )
        }
        Err(e) => {
            info!("读取 {} 失败: {e},使用 schema default", path.display());
            // 不能只回退默认值:下一次自动保存会把用户磁盘上的文件覆盖掉.
            // 把错误带回调用方,由它暂停自动保存并提示.
            (
                AppState::from_schema(schema),
                Some(format!("读取 {} 失败:{e}", path.display())),
            )
        }
    }
}

/// 预计算 section_order 渲染所需的 key → 下标索引.
///
/// 文件来源的 schema 一定有 `section_order`,若每帧现建 HashMap,N 项就要
/// 每帧做两次 O(N) 分配;缓存到 session 后,重载时随 views 一起刷新.
fn build_section_index(
    schema: &crate::schema::ConfigSchema,
) -> (
    std::collections::HashMap<String, usize>,
    std::collections::HashMap<String, usize>,
) {
    let configs = schema
        .configs
        .iter()
        .enumerate()
        .map(|(i, item)| (item.key.clone(), i))
        .collect();
    let groups = schema
        .groups
        .as_ref()
        .map(|gs| {
            gs.iter()
                .enumerate()
                .map(|(i, group)| (group.key.clone(), i))
                .collect()
        })
        .unwrap_or_default();
    (configs, groups)
}

/// 把 schema 的 `output.path` 解析成绝对路径.
///
/// 相对路径按 **schema 所在目录** 解析,而不是进程 cwd:manifest 里几份 schema
/// 可以放在不同目录,同一份 schema 从任何 cwd 启动都应写同一个 output.
/// 内置 schema 没有源目录,保持 cwd 语义.
pub(crate) fn resolve_output_path(
    schema: &crate::schema::ConfigSchema,
    source: &crate::io::SchemaSource,
) -> Option<std::path::PathBuf> {
    let out = schema.output.as_ref()?;
    let path = crate::schema::expand_tilde(&out.path);
    let path = if path.is_absolute() {
        path
    } else {
        match source {
            crate::io::SchemaSource::File(p) => p
                .parent()
                .filter(|d| !d.as_os_str().is_empty())
                .unwrap_or_else(|| std::path::Path::new("."))
                .join(path),
            crate::io::SchemaSource::Builtin => path,
        }
    };
    Some(crate::watcher::canonicalize_path(&path))
}

impl SchemaSession {
    /// 同时清空 `state.dirty` / `Session.dirty` / `manual_pending` 三个标志.
    /// 在 do_write 成功、external reseed、accept_external_output_for
    /// 等"清空所有未保存标记"的入口处统一调用,避免三态不一致.
    pub fn clear_all_dirty(&mut self) {
        self.state.clear_dirty();
        self.dirty = false;
        self.manual_pending = false;
        self.auto_save_paused = false;
    }

    /// 构造辅助函数:已知 schema + source + output_path + state,创建完整的 session.
    /// 集中 mtime / channel / dirty 初值等"启动期一次性"的设定,
    /// 让 `from_manifest_entry` 与 legacy 启动块共享同一构造逻辑.
    pub fn new_with_state(
        schema: ConfigSchema,
        source: SchemaSource,
        output_path: Option<PathBuf>,
        state: AppState,
    ) -> Self {
        // 启动期就标记 dirty 的用意:auto 模式下把 default 值落到 output 文件,
        // 让用户**第一次**运行就有一个初始文件可看.
        //
        // 所以必须判 output 是否已存在 —— 少了这个条件,每次启动都会把已有文件原样
        // 重写一遍:内容通常一模一样,mtime 却动了,watch 这个文件的下游工具(构建脚本 /
        // 另一个进程)会被无谓唤醒.用户什么都没改,不该产生写盘.
        //
        // 内置 schema 例外 —— 那时没有"用户的 output 路径"可写,启动即写盘只会让用户
        // 什么都没做就在磁盘上多出一个文件. 必须在这里拦:启动期那次 first_flush 之外,
        // `flush_if_dirty` 还会在首帧之后按 debounce 自动写盘,而它只看 dirty、不看来源.
        let dirty_at_start = !matches!(source, SchemaSource::Builtin)
            && schema
                .output
                .as_ref()
                .map(|o| o.save_mode.is_auto())
                .unwrap_or(false)
            && output_path.as_ref().is_none_or(|p| !p.exists());
        let (tx, rx) = std::sync::mpsc::channel::<PostSaveSummary>();
        // 提前算 schema_mtime,因为 source 马上要被 move
        let schema_mtime = match &source {
            SchemaSource::File(p) => crate::io::read_mtime(p),
            SchemaSource::Builtin => None,
        };
        // output_mtime:启动期一次性读取(若有 output_path).
        let fingerprint = output_path
            .as_ref()
            .and_then(|p| crate::io::output_fingerprint(p));
        let output_mtime = fingerprint.map(|f| f.mtime);
        let output_len = fingerprint.map(|f| f.len);
        let item_views = compute_item_views(&schema);
        let group_views = compute_group_views(&schema);
        let (config_index, group_index) = build_section_index(&schema);
        Self {
            schema,
            state,
            source,
            manifest_title: None,
            output_path,
            watched_output: None,
            dirty: dirty_at_start,
            auto_save_paused: false,
            force_manual: false,
            manual_pending: false,
            last_write: Instant::now() - default_write_debounce(),
            last_save_at: None,
            last_save_error: None,
            last_action_error: None,
            startup_read_error: None,
            last_save_error_notified: None,
            write_dropped_no_output: false,
            undo_stack: UndoStack::new(),
            schema_mtime,
            output_mtime,
            output_len,
            schema_load_warning: None,
            lint: None,
            post_save_rx: rx,
            post_save_tx: tx,
            post_save_in_flight: 0,
            blocking_save_in_flight: 0,
            write_in_progress: false,
            write_started_at: Instant::now(),
            write_rx: None,
            schema_reload_in_progress: false,
            defer_blocking_save: false,
            pending_blocking_save: false,
            schema_epoch: 0,
            pending_toast: None,
            actions_trusted: true,
            actions_disabled: false,
            item_views,
            group_views,
            config_index,
            group_index,
        }
    }

    /// `base_dir`:`entry.path` 为相对路径时的基准目录,调用方传 **manifest 所在目录**;
    /// `None` → 保持历史行为,相对路径按进程 CWD 解析.
    ///
    /// 为什么需要它:manifest 和它的 schema 通常放在一起,而 CWD 是用户**启动**
    /// configen 的地方,两者无关.示例里写 `path = "./schema.json"`,用户再从别处
    /// (`CONFIGEN_MANIFEST=/abs/manifest.toml`,CWD 是 `$HOME`)启动时,按 CWD 解析会
    /// 去找 `$HOME/schema.json` —— 读失败后静默回退到内置示例 schema,用户还以为
    /// 在编辑自己的配置.
    pub fn from_manifest_entry(
        entry: &ManifestEntry,
        base_dir: Option<&std::path::Path>,
        lang: Lang,
    ) -> (Self, Option<SchemaLoadWarning>) {
        Self::from_manifest_entry_with_policy(entry, base_dir, lang, true, false)
    }

    /// 同 [`Self::from_manifest_entry`],但显式指定 action 策略.
    ///
    /// 默认构造器保持 trusted=true,兼容测试与显式路径;真正的"隐式来源拒绝"
    /// 由 `ConfigApp` 启动层在调用本方法时传入 false.
    pub fn from_manifest_entry_with_policy(
        entry: &ManifestEntry,
        base_dir: Option<&std::path::Path>,
        lang: Lang,
        actions_trusted: bool,
        actions_disabled: bool,
    ) -> (Self, Option<SchemaLoadWarning>) {
        // 路径解析走 `ManifestEntry` 上那一份:侧边栏显示 / 双击复制用的是同一个
        // 出口,而它俩给不出两个答案(否则用户复制到的和程序读到的不是同一个文件).
        let path = entry.resolved_path(base_dir);
        let (schema, source, warn) = load_schema_for(&path);
        // ROUND-3a BUG-4:canonicalize 让后续 watcher event 匹配能命中.
        //   启动时 output.path 一般已存在 → canonicalize 成功;若文件尚不存在
        //   (用户第一次启动,还没写过 output),canonicalize 退回原 path,
        //   等 do_write 成功后会在 poll_write_results 里再 canonicalize 一次.
        let output_path = resolve_output_path(&schema, &source);
        // state 计算:在磁盘存在 output 时优先用其 values,否则走 schema default.
        let (state, startup_read_error) = startup_state(&schema, &source);
        let mut session = Self::new_with_state(schema, source, output_path, state);
        session.schema_load_warning = warn.clone();
        session.actions_trusted = actions_trusted;
        session.actions_disabled = actions_disabled;
        if let Some(err) = startup_read_error {
            session.startup_read_error = Some(err.clone());
            session.pending_toast = Some(Toast {
                text: t_fmt(lang, "toast.output_startup_read_failed", &[("err", &err)]),
                kind: ToastKind::Error,
                shown_at: Instant::now(),
                // 状态栏会一直显示这条错误直到解决;toast 只是即时提示.
                // 若标 persistent,成功后的提示会被 `show_toast` 丢弃,红条也永不消失.
                persistent: false,
                background: None,
            });
        }
        // manifest 路径这里拿不到(本方法只认 base_dir),schema 自指先挡住;
        // manifest 冲突由启动层设置 `manifest_title` 后补一次.
        session.reject_protected_output(None, lang);
        // 加载期的那份 raw 在 `load_schema_for` 里就丢掉了(它返回的是解析好的
        // `ConfigSchema`),所以这里按 source 重读一次 —— 页缓存命中,代价在 lint 本身.
        session.refresh_lint_from_source(lang);
        // schema 已就位 → 派发 `trigger = "load"` 的 action.放在自动 flush 之前:
        // 初始化类动作(建目录 / 同步文件)应当先跑,免得 debounce 后的首次写盘
        // 落在尚未准备好的目标上.
        let _ = session.fire_load_actions();
        // 同 startup:trigger 一个 flush(自动模式)
        if session.output_path.is_some() && !session.is_manual_mode() {
            session.flush_if_dirty();
        }
        (session, warn)
    }

    // ---- per-session 行为实现 ----

    /// 标记 state 已变更.
    /// - 自动模式:dirty=true → debounce 后自动 flush
    /// - 手动模式:manual_pending=true → 状态栏显示"未应用";Apply 按钮置可点
    pub fn mark_dirty(&mut self) {
        // 用户又编辑了:上一轮「保留我的修改」的自动保存暂停到此为止.
        // 不能放在 `clear_all_dirty` 里才清 —— 保留修改时 dirty 本来就该保持 true,
        // 清 dirty 会丢掉「未保存」标记与关窗保护.
        self.auto_save_paused = false;
        if self.is_manual_mode() {
            self.manual_pending = true;
        } else {
            self.dirty = true;
        }
    }

    /// 写前检查用的指纹.文件不存在 / 长度未知 → `None`,此时不启用检查.
    pub fn output_fingerprint(&self) -> Option<crate::io::OutputFingerprint> {
        self.output_mtime
            .zip(self.output_len)
            .map(|(mtime, len)| crate::io::OutputFingerprint { mtime, len })
    }

    /// 把"磁盘上的 output 现在是什么"记到 session.
    ///
    /// 构造、外部改动 reseed、接受外部改动、写盘成功、schema 重载都要调用它;
    /// 否则指纹停在旧值,下一次写前检查会把正常的保存误报成冲突.
    pub fn note_output_on_disk(&mut self, path: &std::path::Path) {
        let fingerprint = crate::io::output_fingerprint(path);
        self.output_mtime = fingerprint.map(|f| f.mtime);
        self.output_len = fingerprint.map(|f| f.len);
    }

    /// 本 session 的保存是否会锁界面(存在带 `blocking` 的 save action).
    ///
    /// 自动保存遇到它时不能"边打字边写盘":写盘 → save action → blocking 遮罩的
    /// `ui.disable()` 会让 egui 清掉 TextEdit 焦点,用户每敲一个字符就被踢出输入框.
    pub fn has_blocking_save_action(&self) -> bool {
        self.schema.actions.as_ref().is_some_and(|book| {
            book.specs_for(ActionTrigger::Save)
                .iter()
                .any(|s| s.blocking.is_some())
        })
    }

    pub fn is_manual_mode(&self) -> bool {
        self.save_mode() == SaveMode::Manual
    }

    /// 磁盘上还没有这次编辑 —— 手动模式在等 Apply.
    ///
    /// auto 模式的 `dirty` **不算**:它只代表 debounce 窗口(≈150ms),拿它做标记
    /// 会变成打字时闪烁.状态栏的「● 未保存」与 tab 上的圆点共用这一份判定,
    /// 免得两处各说各话.
    pub fn has_unapplied_edits(&self) -> bool {
        self.is_manual_mode() && self.manual_pending
    }

    /// 当前 session 的保存模式.没有 `output` 段时按缺省 `Auto`(与 serde 缺省一致).
    pub fn save_mode(&self) -> SaveMode {
        // form 模式必须有一个明确的提交动作,不跟随 schema 的 auto.
        if self.force_manual {
            return SaveMode::Manual;
        }
        self.schema
            .output
            .as_ref()
            .map(|o| o.save_mode)
            .unwrap_or_default()
    }

    pub fn write_debounce(&self) -> Duration {
        Duration::from_millis(
            self.schema
                .output
                .as_ref()
                .map(effective_auto_save_interval_ms)
                .unwrap_or(crate::schema::DEFAULT_AUTO_SAVE_INTERVAL_MS),
        )
    }

    /// output 指向 schema 或 manifest 自身时禁用写盘.
    ///
    /// 这类路径保存一次就把定义文件覆盖成一份配置:启动时它会被当 output 读
    /// (未知键被忽略),用户随便改一个字段触发自动保存就回不来了. CLI 在
    /// `cli::set::resolve_output` 早已拒绝,GUI 之前没有同样的检查.
    ///
    /// 命中后:`output_path` 清空、`dirty` 清掉、`startup_read_error` 置位
    /// (`flush_if_dirty` 见到它就暂停自动保存),并挂一条错误 toast.
    /// 返回是否命中.
    pub fn reject_protected_output(&mut self, manifest: Option<&Path>, lang: Lang) -> bool {
        let Some(out) = self.output_path.as_deref() else {
            return false;
        };
        let out = crate::watcher::canonicalize_path(out);
        let hits_manifest = manifest.is_some_and(|m| crate::watcher::canonicalize_path(m) == out);
        let hits_schema = matches!(
            &self.source,
            SchemaSource::File(p) if crate::watcher::canonicalize_path(p) == out
        );
        if !hits_manifest && !hits_schema {
            return false;
        }
        let reason = t(
            lang,
            if hits_manifest {
                "session.output_points_at_manifest"
            } else {
                "session.output_points_at_schema"
            },
        );
        self.output_path = None;
        self.dirty = false;
        self.startup_read_error = Some(reason.to_string());
        self.pending_toast = Some(Toast {
            text: t_fmt(lang, "toast.output_startup_read_failed", &[("err", reason)]),
            kind: ToastKind::Error,
            shown_at: Instant::now(),
            persistent: false,
            background: None,
        });
        true
    }

    pub fn flush_if_dirty(&mut self) {
        if self.is_manual_mode() {
            self.dirty = false;
            return;
        }
        // 启动读 output 失败:先别自动写,否则第一次编辑就会把磁盘上那份
        // 用户文件覆盖成默认值.用户显式保存(或修好文件)后,成功写盘会清掉这个标记.
        if self.startup_read_error.is_some() {
            return;
        }
        // 已有后台写盘任务在飞:本次跳过,等 poll_write_results 消化.
        // 避免同 session 并发两路写盘,后启动的可能在前一个之前完成,
        // 导致 mtime / last_save_at 顺序错乱.
        if self.write_in_progress {
            return;
        }
        // 外部改动未决或刚选择「保留我的修改」:暂停自动保存,直到用户下一次编辑.
        // 用户显式保存走 `do_write`,不受这里限制.
        if self.auto_save_paused {
            return;
        }
        if !self.dirty {
            return;
        }
        let debounce = self.write_debounce();
        if self.last_write.elapsed() < debounce {
            return;
        }
        self.spawn_write();
    }

    /// 收集写盘所需的可克隆数据,在 std::thread 中跑 `write_output`,
    /// 通过 `write_rx` 把 [`crate::io::WriteResult`] 发回 UI 线程.
    /// 失败 / 没有 output_path 仍同步清 dirty,与原 `do_write` NoPath 行为一致.
    fn spawn_write(&mut self) {
        let Some((path, create_parents, format)) = self.write_context() else {
            // 没有 output 路径 → 这次改动**不会**落盘.以前这里是一句无声的
            // `clear_all_dirty()`:用户改了半天,盘上什么都没变,屏幕上一句话都没有,
            // 而 `dirty` 还被清掉了 —— 连"有未保存修改"这个线索也一并消失.
            //
            // 只置标志、不在这里弹 toast:`flush_if_dirty` 每个编辑脉冲都会走到这儿
            // (清掉 `dirty` 只挡住"每帧",挡不住"每按键"),弹一次就是每敲一个字符弹一次.
            // 标志由状态栏消费,`open_output_dialog` 成功时清掉.
            //
            // **不要**改成 `last_save_error`:那会让 `handle_close_request` 永远拦关窗
            // (见 `write_dropped_no_output` 的文档).
            self.write_dropped_no_output = true;
            self.clear_all_dirty();
            return;
        };
        let schema = self.schema.clone();
        // ROUND-4 PERF-3:state.values 现在是 Arc<HashMap>,`Arc::clone` 是
        //   原子引用计数,免去原 HashMap 深克隆.
        let state_values = std::sync::Arc::clone(&self.state.values);
        // H-IO-4:快照当前 schema_epoch,后台写盘完成后由 UI 端比对,
        // 若已被新 schema reload 顶掉则丢弃 WriteResult(防止旧 schema state
        // 写盘覆盖新 schema 期间的用户编辑).
        let schema_epoch = self.schema_epoch;
        // 同上:写盘期间用户若继续编辑,版本号会往前走.结果回来时靠它判断
        // 这次落盘的到底是不是"当前值".
        let state_revision = self.state.revision();
        // 写前检查基线:UI 认为磁盘上是什么.文件尚不存在 / 长度未知 → None(不检查).
        let expected_output = self.output_fingerprint();
        let (tx, rx) = std::sync::mpsc::channel();
        crate::io::spawn_write_job(
            crate::io::WriteJob {
                path,
                schema,
                state_values,
                create_parents,
                format,
                schema_epoch,
                state_revision,
                expected_output,
            },
            tx,
        );
        self.write_rx = Some(rx);
        self.write_in_progress = true;
        self.write_started_at = Instant::now();
    }

    /// 自动保存失败时是否该再弹一条持久错误 toast.
    ///
    /// 同一条错误只弹一次:失败后自动保存会按 debounce 持续重试,不去重的话
    /// 用户点「关闭」后下一条重试又弹回来(见 [`Self::last_save_error_notified`]).
    /// 成功写盘后该字段被清空,之后同样文本的新失败会重新弹.
    pub fn should_notify_save_error(&mut self, msg: &str) -> bool {
        if self.last_save_error_notified.as_deref() == Some(msg) {
            return false;
        }
        self.last_save_error_notified = Some(msg.to_string());
        true
    }

    /// 轮询后台写盘线程的完成事件.返回 `DoWriteOutcome`:
    /// - `NoPath` 表示当前没有在飞任务、任务还在跑(没结果),或结果因 schema
    ///   换代被丢弃(没有可 apply 的东西).
    /// - `Wrote` / `Failed` 表示任务已完成,状态已更新.
    ///
    /// 调用方在 UI 帧里 poll 一次即可.同一 session 同一时刻最多一个在飞任务.
    pub fn poll_write_results(&mut self) -> DoWriteOutcome {
        if !self.write_in_progress {
            return DoWriteOutcome::NoPath;
        }
        let Some(rx) = self.write_rx.as_ref() else {
            self.write_in_progress = false;
            return DoWriteOutcome::NoPath;
        };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return DoWriteOutcome::NoPath,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                // 后台线程异常退出(panic / 早退).视作一次失败,
                // 让 dirty 保留以便下次 retry;但 in_progress 必须清掉.
                //
                // 之前只有 `Failed` 一条返回路径,Disconnected 默默吞错:
                // 用户在 UI 上看不到任何"已尝试写盘但失败"的反馈.
                // 这里把"写盘线程异常断开"也写进 `last_save_error`,
                // 让 `poll_write_results_all_sessions` 拿到 Failed 后能弹持久 toast.
                // spawn_write_job 现在用 catch_unwind 把 panic 转成正常 Err 送出,
                // 大部分 panic 不会走到这里;走这里只剩 catch_unwind 没覆盖的边缘退出.
                self.write_in_progress = false;
                self.write_rx = None;
                let msg = "写盘线程异常断开(后台未送出结果)".to_string();
                self.last_save_error = Some(msg.clone());
                // 失败同样要推进 last_write:否则 flush_if_dirty 每帧都会重试,
                // 而每次失败都会重弹持久 toast —— 界面表现为卡死 + 关闭无效.
                self.last_write = Instant::now();
                return DoWriteOutcome::Failed(anyhow::anyhow!(msg));
            }
        };
        self.write_in_progress = false;
        self.write_rx = None;
        self.apply_write_result(result)
    }

    /// 同步写盘之前,把可能还在飞的后台写盘先收掉.
    ///
    /// 后台线程持有的是 spawn 那一刻的 values 快照,而它 `rename` 的时刻不受我们控制:
    /// 同步写(Apply / `Cmd+S` / 关窗前补写)先落盘、后台线程随后把旧值 rename 上去,
    /// 用户在磁盘上留下的就是旧值 —— 实测 60 次里 33 次.关窗前那一下尤其糟糕:
    /// 用户明确点了保存,退出后盘上却是稍早的内容.
    ///
    /// 返回 `false` 表示等到超时还没落地(后台卡住).调用方仍应继续写 ——
    /// 那个写盘结果迟早会回来,而它带的是更旧的快照,由 `state_revision` 那套
    /// 逻辑兜住;相比之下"因为后台卡住就不让用户保存"更糟.
    fn settle_in_flight_write(&mut self, timeout: Duration) -> bool {
        if !self.write_in_progress {
            return true;
        }
        let Some(rx) = self.write_rx.as_ref() else {
            self.write_in_progress = false;
            return true;
        };
        match rx.recv_timeout(timeout) {
            Ok(result) => {
                self.write_in_progress = false;
                self.write_rx = None;
                let _ = self.apply_write_result(result);
                true
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                crate::info!("同步写盘前等待后台写盘超时({timeout:?}),仍继续写盘");
                false
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                self.write_in_progress = false;
                self.write_rx = None;
                true
            }
        }
    }

    /// 消化一条后台写盘结果并更新 session 状态(不碰 channel 字段).
    fn apply_write_result(&mut self, result: crate::io::WriteResult) -> DoWriteOutcome {
        let now = SystemTime::now();
        // H-IO-4 修复:schema epoch race.
        //   spawn_write_job 在 spawn 时快照 `self.schema_epoch` 写进 WriteResult.
        //   若后台写盘飞行的同时 schema 已被新版本 reload(外部编辑器 / 重载按钮),
        //   self.schema_epoch 已自增,该 WriteResult 对应的旧 schema state 与当前
        //   UI 不一致 — 若继续 apply 它的 outcome,会把旧 state 写回磁盘覆盖
        //   用户编辑过的字段.直接丢弃:不清 dirty(让新 schema 期间的后续编辑触发
        //   新的 spawn),不更新 output_mtime,不跑 post_save.
        if result.schema_epoch != self.schema_epoch {
            crate::info!(
                "poll_write_results: 丢弃 schema_epoch 不一致的 WriteResult \
                 (spawn={}, current={}). 后台写盘期间 schema 已被 reload,\
                 apply 该结果会把旧 schema state 覆盖到磁盘.",
                result.schema_epoch,
                self.schema_epoch,
            );
            // 这不是失败:后台那次写盘已经成功落盘,重载本身又把 session 标脏、
            // 会在 debounce 后按新 schema 再写一次.报成 Failed 会让
            // `poll_write_results_all_sessions` 弹一条持久「保存失败」toast,
            // 而用户其实什么都没做错 —— 这里只记上面的日志,返回 NoPath.
            // 与普通失败一样按 debounce 节流,避免每帧重试.
            self.last_write = Instant::now();
            // ROUND-3a BUG-5:即使 epoch 不一致,后台的写盘本身已经成功落盘,
            //   磁盘上的 mtime 就是我们刚写入的版本.如果不更新 self.output_mtime,
            //   下一帧 check_output_reload_all_sessions 会发现磁盘 mtime != session.output_mtime
            //   → 触发一个"output 被外部修改"的伪报警.
            //   从 result.outcome 里 peek 出 Ok 的 mtime 同步即可,不读盘,免一次 syscall.
            if let Ok(Some(_)) = result.outcome.as_ref() {
                self.note_output_on_disk(&result.path);
            }
            return DoWriteOutcome::NoPath;
        }
        match result.outcome {
            Ok(mtime) => {
                // 写盘这段时间用户又改过东西(state 版本号往前走)时,**不能**清掉脏标记:
                // 盘上落的是旧快照,新改动只在内存里.清了就等于告诉用户"都存好了",
                // 关窗也不再确认 —— 这正是静默丢改动的那条路.
                //
                // 不立刻再写一次:让 `flush_if_dirty` 按 debounce 自己排下一次,
                // 与其它改动走同一条节流.
                let stale = result.state_revision != self.state.revision();
                if stale {
                    // 落盘的是旧快照 → 磁盘可能已经被它改回旧值(同步写等待后台
                    // 超时后,迟到的 rename 正是这条路径).只"不清 dirty"不够:
                    // 同步写刚清过,这里必须重新标脏,才能让 `flush_if_dirty`
                    // 把当前值再写一遍;否则内存新值 / 盘上旧值,关窗还不提示.
                    self.mark_dirty();
                } else {
                    self.clear_all_dirty();
                }
                self.last_write = Instant::now();
                self.last_save_at = Some(mtime.unwrap_or(now));
                self.last_save_error = None;
                self.startup_read_error = None;
                self.last_save_error_notified = None;
                self.note_output_on_disk(&result.path);
                // stat 失败时保留 WriteResult 里的 mtime,至少让兜底轮询对齐.
                if self.output_mtime.is_none() {
                    self.output_mtime = mtime;
                }
                // 统一入口:save 触发的 action(旧 `[post_save]` 与新的
                // `[actions.x] trigger = "save"`)都由它派发.
                let _ = self.trigger_action(TriggerSource::Save {
                    output_path: result.path.as_path(),
                });
                DoWriteOutcome::Wrote(mtime.unwrap_or(now))
            }
            Err(msg) => {
                self.last_save_error = Some(msg.clone());
                // 同 Disconnected 分支:失败后按 debounce 节流重试,不要每帧重来.
                self.last_write = Instant::now();
                DoWriteOutcome::Failed(anyhow::anyhow!(msg))
            }
        }
    }

    /// 立即写盘.返回 `DoWriteOutcome` 显式区分 NoPath / Wrote / Failed 三种结果.
    ///
    /// 这是**显式保存**入口(Cmd/Ctrl+S、Apply、form 提交),允许在启动读失败后
    /// 重建无法解析的 JSON/TOML.关窗/切 tab 的补写必须走
    /// [`Self::do_write_for_close`],不能借道这里.
    pub fn do_write(&mut self, lang: crate::i18n::Lang) -> DoWriteOutcome {
        self.do_write_with(lang, true)
    }

    /// 关窗/切 tab 的自动补写:只写已有的、可解析的文件,不允许覆盖坏文件.
    pub fn do_write_for_close(&mut self, lang: crate::i18n::Lang) -> DoWriteOutcome {
        self.do_write_with(lang, false)
    }

    fn do_write_with(
        &mut self,
        lang: crate::i18n::Lang,
        allow_unparsable_existing: bool,
    ) -> DoWriteOutcome {
        // 没有 output_path 时清 dirty:之前 mark_dirty 把它置位,现在无目标可写,
        // 与"写成功"语义不同,但 UI 不再显示"未保存"标记.
        let Some((path, create_parents, format)) = self.write_context() else {
            self.clear_all_dirty();
            return DoWriteOutcome::NoPath;
        };
        // 直接调 write_output,不再构建一次性 OutputConfig(原代码为了传
        // create_parents 而拼一个完整 OutputConfig 再丢掉,4 次 schema.output
        // map/unwrap_or 在每帧调用时浪费).save_mode / auto_save_interval_ms
        // / reload_policy 在构造期已固化到 schema.output,无需再次读取.
        //
        // 先等后台那一路落地:两条路写同一个文件,顺序反了就是旧值盖新值
        // (见 `settle_in_flight_write`).
        self.settle_in_flight_write(WRITE_SETTLE_TIMEOUT);
        let expected = self.output_fingerprint();
        match crate::io::write_output_checked_with(
            &path,
            &self.schema,
            &self.state,
            create_parents,
            format,
            expected.as_ref(),
            allow_unparsable_existing && self.startup_read_error.is_some(),
        ) {
            Ok(()) => {
                self.clear_all_dirty();
                self.last_write = Instant::now();
                self.last_save_at = Some(SystemTime::now());
                self.last_save_error = None;
                self.startup_read_error = None;
                self.last_save_error_notified = None;
                // 写盘后立刻刷新 mtime + len,避免后续轮询误把我们自己写的
                // 当成"外部改动",也给下一次写前检查一个新基线.
                self.note_output_on_disk(&path);
                // ROUND-3a BUG-4 续:首次写盘后文件才在磁盘上"真正存在",
                //   启动期 canonicalize 会失败(文件尚不存在 → 退回原 path).
                //   现在文件存在了,重新 canonicalize 让 watcher event 与
                //   session.output_path 严格匹配,避免后续 5s mtime 兜底.
                let canonical = crate::watcher::canonicalize_path(&path);
                if canonical != path {
                    self.output_path = Some(canonical);
                }
                let _ = self.trigger_action(TriggerSource::Save {
                    output_path: path.as_path(),
                });
                DoWriteOutcome::Wrote(SystemTime::now())
            }
            Err(e) => {
                self.last_save_error = Some(e.short(lang));
                // 与 `apply_write_result` / Disconnected 两条失败路径一致:失败也推进
                // `last_write`,否则 `force_flush_now` 刚把它拨回 debounce 之前,
                // 下一帧 `flush_if_dirty` 立刻再 spawn 一次 —— 同一份磁盘错误重试两遍.
                self.last_write = Instant::now();
                DoWriteOutcome::Failed(anyhow::anyhow!(e.short(lang)))
            }
        }
    }

    pub fn force_flush_now(&mut self, lang: crate::i18n::Lang) {
        // 显式保存(Cmd/Ctrl+S、Apply)不受 on_blur 的推迟规则约束:
        // 用户明确要求现在写,blocking 钩子也一起跑.
        self.defer_blocking_save = false;
        self.last_write = Instant::now() - self.write_debounce();
        self.do_write(lang);
    }

    /// 关窗/切 tab 的补写:不把启动读失败当成「允许重建」的授权.
    pub fn force_flush_now_for_close(&mut self, lang: crate::i18n::Lang) {
        self.defer_blocking_save = false;
        self.last_write = Instant::now() - self.write_debounce();
        self.do_write_for_close(lang);
    }

    /// 写盘三件套:output 路径 / 是否创建父目录 / 输出格式.
    ///
    /// `spawn_write` 与 `do_write` 原先各抄了一遍这段(外加同一帧里 4 次
    /// `schema.output` 取值);`None` 表示没设 output 路径,两条路径各自决定
    /// 怎么收尾(一个静默清 dirty,一个返回 `NoPath`).
    fn write_context(&self) -> Option<(PathBuf, bool, crate::schema::OutputFormat)> {
        let path = self.output_path.clone()?;
        let output = self.schema.output.as_ref();
        Some((
            path,
            output.map(|o| o.create_parents).unwrap_or(true),
            self.schema.output_format(),
        ))
    }

    /// 让 `output_path` 跟上 `schema.output.path`.
    ///
    /// 两条重载路径(手点 / watcher 自动)都必须调:不跟的话,`output_path` 与
    /// `schema.output.path` 长期不一致 —— 界面显示新路径、实际写盘还落旧文件,
    /// 而 `handle_schema_reload` 又按新路径去装 watcher,监听一个永远不会动的位置.
    ///
    /// 文件此时可能还不存在,`canonicalize_path` 会解析父目录兜住;写盘成功后还会再
    /// canonicalize 一次.
    pub fn sync_output_path_from_schema(&mut self) {
        let new_path = resolve_output_path(&self.schema, &self.source);
        // 只在路径真的换了时刷新 mtime.旧文件的时间戳对新文件没有意义 ——
        // 留着它,5s 兜底轮询会把"换了个文件"误报成"output 被外部修改".
        // 路径没变时不能刷新:那会把重载期间真正的外部改动吞掉.
        if new_path != self.output_path {
            self.output_path = new_path;
            // 启动读失败的错误只属于旧路径;但换到新路径不等于可以盲写:
            // 新路径可能已有一份配置(甚至解析失败).能安全读就先读进来,
            // 读不了/本地有未保存改动就重新挂错误并暂停自动保存,绝不覆盖.
            self.startup_read_error = None;
            let mut adopted = false;
            if let Some(path) = self.output_path.clone() {
                if path.exists() && !path.is_file() {
                    self.startup_read_error = Some(format!(
                        "读取 {} 失败:output 路径不是普通文件",
                        path.display()
                    ));
                } else if path.is_file() {
                    if self.has_unsaved_changes() {
                        self.startup_read_error = Some(format!(
                            "output 路径已改为 {};当前有未保存修改,自动保存已暂停",
                            path.display()
                        ));
                    } else if let Some(cfg) = self.schema.output.as_ref() {
                        match crate::io::read_output(&path, &self.schema, cfg.format) {
                            Ok(overrides) => {
                                self.state =
                                    AppState::from_schema_with_overrides(&self.schema, &overrides);
                                self.undo_stack = crate::state::UndoStack::new();
                                self.clear_all_dirty();
                                adopted = true;
                            }
                            Err(e) => {
                                self.startup_read_error =
                                    Some(format!("读取 {} 失败:{e}", path.display()));
                            }
                        }
                    }
                }
                self.note_output_on_disk(&path);
            } else {
                self.output_mtime = None;
                self.output_len = None;
            }
            if adopted {
                self.last_save_error = None;
                self.write_dropped_no_output = false;
            }
        }
        // 状态栏那句「未设置 output」说的是"你的改动不会落盘".output 回来了就不成立了
        // —— 不清的话它会一直挂着(y 该标志在构造之后只被置位、别处没有清除点),
        // 用户明明在正常保存,状态栏却永远在报警.
        if self.output_path.is_some() {
            self.write_dropped_no_output = false;
        }
        // schema 重载可能把 output.path 改回 schema 自身 —— 重新核一次.
        // manifest 路径 session 不知道,那条只在启动 / 懒创建时检查.
        self.reject_protected_output(None, Lang::default());
    }

    /// 从磁盘重载 schema 文件.仅 caller 确认 mtime 已变才调用.
    ///
    /// **必须与自动重载路径(`app::schema_reload`)做同样多的事** —— 两处漏掉任何一步,
    /// 症状都是"改了 schema 重载后一部分东西不跟着变",而且不重启就恢复不了:
    ///
    /// - `refresh_views`:渲染读的是预计算缓存 `item_views` / `group_views`,里面连
    ///   `egui::Frame` 都提前建好了.不重建的话 label / 类型 / 默认值会变(那些直接读
    ///   `schema`),而**颜色、边框、圆角、padding、accent、字号全是旧 schema 的样子**.
    /// - `schema_epoch`:H-IO-4 靠它丢弃飞行中的 `WriteResult`(见 `poll_write_results`),
    ///   不 bump 的话手动重载期间落盘的还是旧 schema 的结果.
    /// - `fire_load_actions`:`trigger = "load"` 的语义是「每次 schema 换代跑一遍」,
    ///   手动重载也是一次换代.
    ///
    /// 之前这里只做了 `retain_for_schema` / `schema_mtime` / `mark_dirty`,而下面
    /// `refresh_views` 的文档恰好反着写「正常路径走 `reload_schema_from_disk` …… 都不需要
    /// 显式调用」—— 文档替漏掉的分支背了书,所以一直没人发现.
    pub fn reload_schema_from_disk(&mut self, lang: Lang) -> Result<(), String> {
        let path = match &self.source {
            SchemaSource::File(p) => p.clone(),
            SchemaSource::Builtin => return Err("内置 schema 不能重载".into()),
        };
        let raw = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        // 必须传 path:仅当扩展名是 .toml 时 parse_schema_with_warnings 才会走 TOML
        // 分派.无 path 的便捷包装 parse_schema 永远按 JSON 解析,会让 TOML 重载
        // 退化为 default_schema().详见 plan/schema-json-toml-bug.
        //
        // 解析失败(Parse / Read / PathConflict)时返回 Err:`parse_schema_with_warnings`
        // 会给出内置示例 schema,在这里落下去等于把用户那份整个换掉 ——
        // 旧 schema / state / output 路径必须原样保留,交给调用方 toast.
        let new_schema = crate::schema::parse_schema_for_reload(&raw, &path, lang)?;
        self.schema = new_schema;
        self.sync_output_path_from_schema();
        // 与 `schema` 同时换代.raw 就在手里,lint 直接吃它,不必再读一次盘.
        // 这条路径是手点的(File → 重载 schema),同步跑没问题 —— 它今天本来就
        // 在这同步读盘 + 全量 parse,lint 只是那笔开销的 1.15 倍.
        self.lint_raw(&raw, &path, lang);
        self.schema_epoch = self.schema_epoch.wrapping_add(1);
        self.state.retain_for_schema(&self.schema);
        // 旧 undo 条目可能指向被 evict 的字段,或字段改名/改类型前的值.
        // 与「重置全部为默认」一致:整体换代的入口一并清空撤销栈.
        self.undo_stack = crate::state::UndoStack::new();
        self.schema_mtime = crate::io::read_mtime(&path);
        self.refresh_views();
        self.mark_dirty();
        let _ = self.fire_load_actions();
        Ok(())
    }

    /// 重建 [`Self::item_views`] 与 [`Self::group_views`],直接由 `schema` 重新计算.
    /// 公开是为了让测试 / 外部调用在 schema 改动后强制 refresh,避免脏读.
    /// 正常路径:schema 重载走 `reload_schema_from_disk`,初始化走 `new_with_state`,
    /// 都不需要显式调用.
    pub fn refresh_views(&mut self) {
        self.item_views = compute_item_views(&self.schema);
        self.group_views = compute_group_views(&self.schema);
        let (config_index, group_index) = build_section_index(&self.schema);
        self.config_index = config_index;
        self.group_index = group_index;
    }

    /// 用手里已有的 raw 跑一次 lint —— 不给内置 schema 用,那条路没有源文件.
    ///
    /// 与 `schema` 的换代放在同一处:分两步写会让界面有整整一帧用新 schema
    /// 配旧报告,而报告里的数字对作者来说就是"我现在文件里有什么问题".
    pub fn lint_raw(&mut self, raw: &str, path: &std::path::Path, lang: Lang) {
        self.lint = Some(crate::cli::lint_file(raw, path, lang));
    }

    /// 按 `self.source` 重读文件跑一次 lint.内置 schema → `None`.
    ///
    /// 用在"加载完才知道有 session"的路径上(`from_manifest_entry` 与 legacy 启动块):
    /// 那两处的 loader 返回的是解析好的 `ConfigSchema`,raw 已经丢掉了.重读是页缓存命中
    /// (文件刚被同一个进程读过),真正花时间的是 lint 本身.
    ///
    /// 读不到就置 `None` 而不是留旧值:文件没了的时候,旧的报告说的是**已经不存在的**
    /// 那份文件,留着比没有更糟.
    pub fn refresh_lint_from_source(&mut self, lang: Lang) {
        self.lint = match &self.source {
            SchemaSource::File(p) => std::fs::read_to_string(p)
                .ok()
                .map(|raw| crate::cli::lint_file(&raw, p, lang)),
            SchemaSource::Builtin => None,
        };
    }

    /// 是否有未保存的修改(auto_save / manual 任一模式都算).
    /// `apply_external_overrides` 与 UI 上"从磁盘重载"按钮都看这个 flag.
    pub fn has_unsaved_changes(&self) -> bool {
        self.state.is_dirty() || self.dirty || self.manual_pending
    }

    /// 把 `overrides` 应用到内存 state(用于反向 reload).
    /// - `has_unsaved_changes() == false`:直接 reseed state 并返回 true.
    /// - 本地有未保存编辑:不改 state,返回 false(调用方应排队到
    ///   `ConfigApp::pending_external_changes`,由用户在状态栏点"
    ///   从磁盘重载" 按钮确认).
    pub fn apply_external_overrides(
        &mut self,
        overrides: &std::collections::HashMap<String, serde_json::Value>,
    ) -> bool {
        if self.has_unsaved_changes() {
            return false;
        }
        self.state = AppState::from_schema_with_overrides(&self.schema, overrides);
        // state 被另一份数据整体替换,旧 undo 条目指向替换前的值:留着的话
        // 一次 Cmd+Z 会把旧值写回磁盘,静默覆盖外部刚写入的新值.
        self.undo_stack = crate::state::UndoStack::new();
        // Reseed 视为"已同步到磁盘",统一清三态避免下次外部变更误判 dirty.
        self.clear_all_dirty();
        // 文件已被外部修好并成功解析:启动读失败留下的暂停标记可以解除.
        self.startup_read_error = None;
        // 旧保存错误 / 无 output 标记描述的是 reseed 之前的状态;成功的重载
        // 已经证明磁盘内容可用,留着只会让状态栏继续报一个过期错误.
        self.last_save_error = None;
        self.write_dropped_no_output = false;
        true
    }

    /// 启动读 output 失败后,用户手动再读一次.
    ///
    /// 只允许在**没有未保存编辑**时调用:成功会整体替换 state 并清空 undo,
    /// 与 `apply_external_overrides` 的上限一致.有编辑时返回错误,让调用方提示
    /// 用户先保存或放弃修改,避免静默丢输入.
    pub fn retry_startup_output_read(&mut self) -> Result<(), String> {
        if self.startup_read_error.is_none() {
            return Ok(());
        }
        if self.has_unsaved_changes() {
            return Err("unsaved changes; save or undo first".to_string());
        }
        let path = self
            .output_path
            .clone()
            .ok_or_else(|| "no output path".to_string())?;
        // 启动检查挡过目录/FIFO,但用户可能在这之后把文件换掉.
        // read_to_string 读 FIFO 会无限阻塞 UI,所以重试前再查一次类型.
        if path.exists() && !path.is_file() {
            return Err(format!(
                "读取 {} 失败:output 路径不是普通文件",
                path.display()
            ));
        }
        let overrides = crate::io::read_output(&path, &self.schema, self.schema.output_format())
            .map_err(|e| e.to_string())?;
        if !self.apply_external_overrides(&overrides) {
            return Err("unsaved changes; save or undo first".to_string());
        }
        self.startup_read_error = None;
        // 重读成功说明磁盘内容已接受,旧的「保存失败」与「无 output 丢弃」提示
        // 都过期了;留着会让状态栏在恢复后继续显示一条不存在的错误.
        self.last_save_error = None;
        self.write_dropped_no_output = false;
        self.note_output_on_disk(&path);
        Ok(())
    }

    // 这里曾经有个 `open_output_dialog` —— 弹原生保存框让用户另选一个 output 路径.
    //
    // 它随 File → Open 菜单项一起移除,但 `output_path` **不是**构造后就不变:
    // schema 重载换了 `output.path` 时会经 `sync_output_path_from_schema` 改到新文件
    // (那里必须同时刷新 `output_mtime`,否则 5s 兜底会把换文件误报成外部修改);
    // `poll_write_results` 里那次赋值只是把同一个路径换成 canonical 形式.

    /// 触发一次 action.
    ///
    /// **全仓库唯一的 action 派发入口**:按钮点击 / 保存成功后 / (下一轮) schema
    /// 加载后,三种来源都汇到这里.返回真正提交执行的 action 条数 —— 条件不满足或
    /// 命令全被 `when` 跳过的整条不计入.
    /// 把一条 click action 展开成可展示的命令列表(不执行).
    ///
    /// 确认框在用户点「确认执行」之前展示这段文本 —— 只给 label/message 时,
    /// 用户看不到 `${item_value}` / cwd / 重试等真正会跑的东西.
    pub fn preview_action_commands(
        &self,
        item_key: &str,
        action_idx: usize,
        lang: Lang,
    ) -> Vec<String> {
        let Some(item) = self
            .schema
            .all_items()
            .into_iter()
            .find(|i| i.key == item_key)
        else {
            return vec![t_fmt(
                lang,
                "action.error.item_not_found",
                &[("key", item_key)],
            )];
        };
        let Some(spec) = self
            .schema
            .actions
            .as_ref()
            .and_then(|b| b.click_specs(item_key).get(action_idx).copied().cloned())
        else {
            return vec![t_fmt(
                lang,
                "action.error.action_not_found",
                &[("key", item_key), ("idx", &action_idx.to_string())],
            )];
        };
        let Some(path) = self.output_path.as_deref() else {
            return vec![t(lang, "action.error.no_output_path").to_string()];
        };
        let ctx = self.action_context(Some(item), Some(path));
        let Some(plan) = self.plan_for(&spec, &ctx, lang) else {
            return vec![t_fmt(
                lang,
                "action.skipped",
                &[("label", spec.label.as_deref().unwrap_or_default())],
            )];
        };
        plan.commands
            .iter()
            .map(|cmd| {
                let mut line = if cmd.shell.shell {
                    cmd.shell.command.clone()
                } else {
                    let mut parts = vec![cmd.shell.command.clone()];
                    parts.extend(cmd.shell.args.iter().cloned());
                    parts.join(" ")
                };
                if let Some(secret) = plan.redact_value.as_deref() {
                    line = crate::io::redact_secret(&line, Some(secret));
                }
                line
            })
            .collect()
    }

    pub fn trigger_action(&mut self, source: TriggerSource<'_>) -> Result<usize, String> {
        let guard_lang = match &source {
            TriggerSource::Click { lang, .. } => *lang,
            _ => Lang::default(),
        };
        if self.actions_disabled {
            return match source {
                // 自动 save 每次都拒绝会刷屏;静默跳过,由状态栏/文档提示.
                TriggerSource::Save { .. } => Ok(0),
                TriggerSource::Load => Err(t(guard_lang, "action.error.disabled").to_string()),
                TriggerSource::Click { .. } => {
                    Err(t(guard_lang, "action.error.disabled").to_string())
                }
            };
        }
        if !self.actions_trusted {
            return match source {
                TriggerSource::Save { .. } => Ok(0),
                TriggerSource::Load => {
                    Err(t(guard_lang, "action.error.untrusted_load").to_string())
                }
                // click 是用户主动点按钮,不受隐式来源限制.
                TriggerSource::Click {
                    item_key,
                    action_idx,
                    lang,
                } => return self.trigger_click(item_key, action_idx, lang),
            };
        }
        match source {
            TriggerSource::Save { output_path } => {
                let specs = self.save_specs();
                if specs.is_empty() {
                    // 加载期只剩"上次攒住了 blocking hook、这次 schema 里已经没有了",
                    // 不清的话会永远等一个不存在的 action.
                    self.pending_blocking_save = false;
                    return Ok(0);
                }
                if self.defer_blocking_save {
                    // 只推迟会锁界面的那几条:它们一旦执行,`ui.disable()` 就会把
                    // 用户刚从 A 跳到 B 拿到的焦点清掉.非 blocking 的钩子照常跑.
                    let (now, later): (Vec<_>, Vec<_>) =
                        specs.into_iter().partition(|s| s.blocking.is_none());
                    if !later.is_empty() {
                        self.pending_blocking_save = true;
                    }
                    let ctx = self.action_context(None, Some(output_path));
                    return Ok(self.submit_all(now, &ctx, crate::i18n::Lang::default()));
                }
                let ctx = self.action_context(None, Some(output_path));
                // 不再推迟:当前这一次保存就带上之前欠下的 blocking hook,
                // 合并成一次执行(否则失焦瞬间会先后跑两遍).
                self.pending_blocking_save = false;
                Ok(self.submit_all(specs, &ctx, crate::i18n::Lang::default()))
            }
            TriggerSource::Load => {
                let specs: Vec<ActionSpec> = self
                    .schema
                    .actions
                    .as_ref()
                    .map(|b| {
                        b.specs_for(ActionTrigger::Load)
                            .into_iter()
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                if specs.is_empty() {
                    return Ok(0);
                }
                let path = self.output_path.clone();
                let ctx = self.action_context(None, path.as_deref());
                Ok(self.submit_all(specs, &ctx, crate::i18n::Lang::default()))
            }
            TriggerSource::Click {
                item_key,
                action_idx,
                lang,
            } => self.trigger_click(item_key, action_idx, lang),
        }
    }

    /// 字段按钮点击.历史行为:先落盘未保存的修改,再跑命令.
    fn trigger_click(
        &mut self,
        item_key: &str,
        action_idx: usize,
        lang: Lang,
    ) -> Result<usize, String> {
        let path = self
            .output_path
            .clone()
            .ok_or_else(|| t(lang, "action.error.no_output_path").to_string())?;
        if (self.dirty || self.manual_pending)
            // 点击 action 不是「确认重建坏 output」的授权:这里沿用 close 补写的
            // 保守语义,只允许覆盖已有且可解析的文件.要重建请走 Cmd+S/Apply.
            && let DoWriteOutcome::Failed(_) = self.do_write_with(lang, false)
        {
            return Err(t(lang, "action.error.write_failed").into());
        }
        // 走 all_items() 而不是 schema.configs:后者漏掉 groups[].items 里的字段,
        // 历史上点了会报"未找到 item".
        let item = self
            .schema
            .all_items()
            .into_iter()
            .find(|i| i.key == item_key)
            .cloned()
            .ok_or_else(|| t_fmt(lang, "action.error.item_not_found", &[("key", item_key)]))?;
        let spec = self
            .schema
            .actions
            .as_ref()
            .and_then(|b| b.click_specs(item_key).get(action_idx).copied().cloned())
            .ok_or_else(|| {
                t_fmt(
                    lang,
                    "action.error.action_not_found",
                    &[("key", item_key), ("idx", &action_idx.to_string())],
                )
            })?;

        let label = spec.label.clone().unwrap_or_default();
        let ctx = self.action_context(Some(&item), Some(&path));
        let Some(plan) = self.plan_for(&spec, &ctx, lang) else {
            // 条件不满足 / 全部命令被 when 跳过:给一次可见反馈,
            // 否则用户点了按钮什么都没发生,看起来像坏了.
            self.pending_toast = Some(Toast {
                text: t_fmt(lang, "action.skipped", &[("label", &label)]),
                kind: ToastKind::Info,
                shown_at: Instant::now(),
                persistent: false,
                background: None,
            });
            return Ok(0);
        };

        // 立刻弹 pending toast(浅蓝 Info),"正在执行: <label>".
        // 由 ConfigApp::run_action 包装层从 self.pending_toast 拿走.
        self.pending_toast = Some(Toast {
            text: trimmed_or_default(spec.feedback.pending_text.as_deref(), || {
                t_fmt(lang, "action.pending", &[("label", &label)])
            }),
            kind: ToastKind::Info,
            shown_at: Instant::now(),
            persistent: false,
            background: parse_color(&trimmed_or_default(
                spec.feedback.pending_background.as_deref(),
                || crate::schema::DEFAULT_PENDING_BACKGROUND.to_string(),
            )),
        });
        self.submit(plan);
        Ok(1)
    }

    /// 当前 schema 里所有 Save 触发的 action(旧 `[post_save]` 也在其中 ——
    /// parse 阶段已经把它归一化进注册表了).
    fn save_specs(&self) -> Vec<ActionSpec> {
        self.schema
            .actions
            .as_ref()
            .map(|b| {
                b.specs_for(ActionTrigger::Save)
                    .into_iter()
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// 构造触发上下文(那一刻的 output 路径 / 字段值 / 标题).
    ///
    /// `${manifest_title}` 取 session 上的工作区标题,缺席时回退 `schema.title`
    /// (回退规则集中在 [`ActionContext::token`]).
    fn action_context(
        &self,
        item: Option<&crate::schema::ConfigItem>,
        output_path: Option<&std::path::Path>,
    ) -> ActionContext {
        let ctx = ActionContext::from_output_path(output_path)
            .with_titles(self.manifest_title.as_deref(), self.schema.title.as_deref());
        match item {
            Some(item) => ctx
                .with_item(&item.key, &item.label, self.state.get(&item.key))
                .with_item_secret(item.secret.unwrap_or(false)),
            None => ctx,
        }
    }

    /// 执行被推迟的 blocking save action(on_blur 模式下攒到离开输入框的那一次).
    ///
    /// 重新取一遍 specs 而不是把触发那一刻的列表存起来:攒住的这段时间里用户可能
    /// 又改了别的字段,`when` 条件与占位符都该按"现在"求值.
    pub fn fire_deferred_save_actions(&mut self) -> usize {
        if !self.pending_blocking_save {
            return 0;
        }
        self.pending_blocking_save = false;
        let specs: Vec<ActionSpec> = self
            .save_specs()
            .into_iter()
            .filter(|s| s.blocking.is_some())
            .collect();
        let Some(path) = self.output_path.clone() else {
            return 0;
        };
        let ctx = self.action_context(None, Some(path.as_path()));
        self.submit_all(specs, &ctx, crate::i18n::Lang::default())
    }

    /// 把一条 spec 冻结成计划.`None` 表示"这条不该跑".
    fn plan_for(
        &self,
        spec: &ActionSpec,
        ctx: &ActionContext,
        lang: crate::i18n::Lang,
    ) -> Option<ActionPlan> {
        // action 级 `when` 里的相对路径也按本 action 的 cwd 解释 ——
        // 与命令级 `when`(`resolve_commands` 里同一份 base)保持一致.
        let base = spec.resolve_cwd(ctx);
        let env_ctx = match base.as_deref() {
            Some(b) => WhenEnv::new(&self.state).with_base(Some(b)),
            None => WhenEnv::new(&self.state),
        };
        match spec.pre_command_skip_reason(ctx, &env_ctx) {
            Some(ActionSkip::NotRunnable) => {
                info!("action {} 已禁用或没有命令,跳过", spec.name);
                return None;
            }
            Some(ActionSkip::ActionWhenFalse) => {
                info!("action {} 的 when 不满足,跳过", spec.name);
                return None;
            }
            Some(ActionSkip::AllCommandsSkipped) | None => {}
        }
        let plan = spec.plan(ctx, &env_ctx, lang);
        if !plan.has_runnable() {
            info!("action {} 没有可执行的命令(全部被 when 跳过)", spec.name);
            return None;
        }
        Some(plan)
    }

    /// 把已冻结的计划交给后台.每提交一条就 +1,summary 回来时 -1.
    ///
    /// **这是 `spawn_plan` 的唯一生产调用点.**
    fn submit(&mut self, plan: ActionPlan) {
        let blocking_save = plan.blocking_save;
        spawn_plan(plan, self.post_save_tx.clone());
        self.post_save_in_flight += 1;
        if blocking_save {
            self.blocking_save_in_flight += 1;
        }
    }

    /// `lang` 只在 Click 那条路上有用:`plan` 里唯一随语言走的是那个默认成功文案,
    /// 而只有按钮触发才用它(见 `ActionSpec::plan`).Save / Load 传 [`Lang::default`].
    fn submit_all(
        &mut self,
        specs: Vec<ActionSpec>,
        ctx: &ActionContext,
        lang: crate::i18n::Lang,
    ) -> usize {
        let mut submitted = 0usize;
        for spec in specs {
            if let Some(plan) = self.plan_for(&spec, ctx, lang) {
                self.submit(plan);
                submitted += 1;
            }
        }
        submitted
    }

    /// schema 就位后派发 `trigger = "load"` 的 action.
    ///
    /// **三条路径共用**:启动加载(`from_manifest_entry`)、legacy 启动
    /// (`ConfigApp::start_in_legacy_mode`)、运行时重载
    /// (`ConfigApp::poll_schema_reload_results`).集中成一个方法是为了让
    /// "每次 schema 换代都要跑一遍 load 动作"这个约定只有一个落点 ——
    /// 之前它根本不存在,三条路径一条都没接,`trigger = "load"` 是静默 no-op.
    pub fn fire_load_actions(&mut self) -> Result<usize, String> {
        // 与 Save / Click 一样吃 `when` 与占位符:output_path 尚未确定时
        // (legacy 模式无 output)`${output_*}` 系列解析为空串,不报错.
        match self.trigger_action(TriggerSource::Load) {
            Ok(n) => {
                self.last_action_error = None;
                Ok(n)
            }
            Err(err) => {
                // 启动期 App 还没构造好,先把 toast 挂在 session 上;
                // `ConfigApp::new_with` 结束后会统一搬进顶层 toast.
                self.pending_toast = Some(Toast {
                    text: t_fmt(
                        crate::i18n::Lang::default(),
                        "action.failed",
                        &[("err", &err)],
                    ),
                    kind: ToastKind::Error,
                    shown_at: Instant::now(),
                    persistent: true,
                    background: None,
                });
                self.last_action_error = Some(err.clone());
                Err(err)
            }
        }
    }

    /// 应用一个命名 profile:只覆盖 profile 中声明的 key,其余值保持不变.
    /// 每个 key 都必须存在且类型匹配;失败不写入任何值(先整体校验).
    pub fn apply_profile(&mut self, name: &str) -> Result<usize, String> {
        self.apply_profile_with_lang(name, crate::i18n::Lang::default())
    }

    /// 与 [`Self::apply_profile`] 相同,但错误文案用调用方的语言.
    pub fn apply_profile_with_lang(
        &mut self,
        name: &str,
        lang: crate::i18n::Lang,
    ) -> Result<usize, String> {
        let profile = self
            .schema
            .profiles
            .get(name)
            .ok_or_else(|| t_fmt(lang, "profile.error.unknown", &[("name", name)]))?
            .clone();
        let items = self.schema.all_items();
        let mut pending: Vec<(String, serde_json::Value)> = Vec::new();
        for (key, value) in &profile.values {
            let item = items
                .iter()
                .find(|i| i.key == *key)
                .ok_or_else(|| t_fmt(lang, "profile.error.unknown_field", &[("key", key)]))?;
            if !crate::schema::validate::value_satisfies_item(value, item) {
                return Err(t_fmt(lang, "profile.error.value_invalid", &[("key", key)]));
            }
            pending.push((key.clone(), value.clone()));
        }
        for (key, value) in pending {
            self.state.set_with_undo(&mut self.undo_stack, key, value);
        }
        if !profile.values.is_empty() {
            self.mark_dirty();
        }
        Ok(profile.values.len())
    }

    /// 应用一个命名 recipe:先整体校验,再逐项写入;任一失败不写入任何值.
    pub fn apply_recipe(&mut self, name: &str) -> Result<usize, String> {
        self.apply_recipe_with_lang(name, crate::i18n::Lang::default())
    }

    /// 与 [`Self::apply_recipe`] 相同,但错误文案用调用方的语言.
    pub fn apply_recipe_with_lang(
        &mut self,
        name: &str,
        lang: crate::i18n::Lang,
    ) -> Result<usize, String> {
        let recipe = self
            .schema
            .recipes
            .get(name)
            .ok_or_else(|| t_fmt(lang, "recipe.error.unknown", &[("name", name)]))?
            .clone();
        let items: Vec<crate::schema::ConfigItem> =
            self.schema.all_items().into_iter().cloned().collect();
        let find = |key: &str| items.iter().find(|i| i.key == key);
        let mut values: std::collections::BTreeMap<String, serde_json::Value> =
            std::collections::BTreeMap::new();
        let mut copies: Vec<(String, String)> = Vec::new();
        let mut copy_edges: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        for op in &recipe.ops {
            match op {
                crate::schema::RecipeOp::Set { set } => {
                    for (key, value) in set {
                        let item = find(key).ok_or_else(|| {
                            t_fmt(lang, "recipe.error.unknown_field", &[("key", key)])
                        })?;
                        if !crate::schema::validate::value_satisfies_item(value, item) {
                            return Err(t_fmt(lang, "recipe.error.value_invalid", &[("key", key)]));
                        }
                        values.insert(key.clone(), value.clone());
                    }
                }
                crate::schema::RecipeOp::Reset { reset } => {
                    for key in reset {
                        let item = find(key).ok_or_else(|| {
                            t_fmt(lang, "recipe.error.unknown_field", &[("key", key)])
                        })?;
                        values.insert(key.clone(), item.effective_default_value());
                    }
                }
                crate::schema::RecipeOp::Toggle { toggle } => {
                    for key in toggle {
                        let item = find(key).ok_or_else(|| {
                            t_fmt(lang, "recipe.error.unknown_field", &[("key", key)])
                        })?;
                        if item.r#type != crate::schema::ConfigType::Boolean {
                            return Err(t_fmt(lang, "recipe.error.not_bool", &[("key", key)]));
                        }
                        let current = values
                            .get(key)
                            .or_else(|| self.state.get(key))
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        values.insert(key.clone(), serde_json::json!(!current));
                    }
                }
                crate::schema::RecipeOp::Copy { copy } => {
                    let from = find(&copy.from).ok_or_else(|| {
                        t_fmt(lang, "recipe.error.unknown_field", &[("key", &copy.from)])
                    })?;
                    let to = find(&copy.to).ok_or_else(|| {
                        t_fmt(lang, "recipe.error.unknown_field", &[("key", &copy.to)])
                    })?;
                    let _ = (from, to);
                    if copy.from == copy.to {
                        return Err(t_fmt(lang, "recipe.error.copy_cycle", &[]));
                    }
                    copy_edges.insert(copy.to.clone(), copy.from.clone());
                    copies.push((copy.from.clone(), copy.to.clone()));
                }
            }
        }
        // copy 图必须无环(与当前值无关),否则拒绝整组操作.
        for start in copy_edges.keys() {
            let mut seen = std::collections::BTreeSet::new();
            let mut cur = start.as_str();
            while let Some(next) = copy_edges.get(cur) {
                if !seen.insert(cur.to_string()) {
                    return Err(t_fmt(lang, "recipe.error.copy_cycle", &[]));
                }
                cur = next;
            }
        }
        // copy 可能链式;逐轮解析.
        let mut unresolved = copies;
        let mut guard = 0usize;
        while !unresolved.is_empty() {
            guard += 1;
            if guard > 32 {
                return Err(t_fmt(lang, "recipe.error.copy_cycle", &[]));
            }
            let mut progressed = false;
            let mut next = Vec::new();
            for (from, to) in unresolved {
                let Some(source) = values.get(&from).or_else(|| self.state.get(&from)) else {
                    next.push((from, to));
                    continue;
                };
                let item = find(&to)
                    .ok_or_else(|| t_fmt(lang, "recipe.error.unknown_field", &[("key", &to)]))?;
                if !crate::schema::validate::value_satisfies_item(source, item) {
                    return Err(t_fmt(lang, "recipe.error.value_invalid", &[("key", &to)]));
                }
                values.insert(to, source.clone());
                progressed = true;
            }
            if !progressed {
                return Err(t_fmt(lang, "recipe.error.copy_cycle", &[]));
            }
            unresolved = next;
        }
        for (key, value) in &values {
            self.state
                .set_with_undo(&mut self.undo_stack, key.clone(), value.clone());
        }
        if !values.is_empty() {
            self.mark_dirty();
        }
        Ok(values.len())
    }

    /// 兼容壳:保留 `ConfigApp::run_action` 一直在用的签名.
    pub fn run_action(
        &mut self,
        item_key: &str,
        action_idx: usize,
        lang: Lang,
    ) -> Result<(), String> {
        self.trigger_action(TriggerSource::Click {
            item_key,
            action_idx,
            lang,
        })
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 启动读已有 output 失败时不能静默回退默认值:错误要回传,自动保存要暂停.
    #[test]
    fn startup_read_error_is_reported_and_pauses_autosave() {
        let dir = tempfile::tempdir().unwrap();
        let schema_path = dir.path().join("schema.json");
        let schema_text = serde_json::json!({
            "configs": [{"key": "name", "label": "Name", "type": "string", "default": "default"}],
            "output": {"path": "out.json", "format": "json", "save_mode": "auto"}
        })
        .to_string();
        std::fs::write(&schema_path, &schema_text).unwrap();
        let out = dir.path().join("out.json");
        std::fs::write(&out, "{not valid json").unwrap();
        let schema = crate::schema::parse_schema(&schema_text);

        let (state, error) = startup_state(&schema, &SchemaSource::File(schema_path.clone()));
        assert_eq!(state.get("name"), Some(&serde_json::json!("default")));
        let error = error.expect("解析失败必须带回错误");
        assert!(error.contains("读取"), "{error}");

        let mut session = SchemaSession::new_with_state(
            schema,
            SchemaSource::File(schema_path),
            Some(out),
            state,
        );
        session.startup_read_error = Some(error);
        session.dirty = true;
        session.last_write = Instant::now() - Duration::from_secs(2);
        session.flush_if_dirty();
        assert!(!session.write_in_progress, "启动读取失败时自动保存必须暂停");

        // 用户显式保存(接受覆盖)后,暂停标记必须解除,否则之后永远只能手动保存.
        let outcome = session.do_write(Lang::Zh);
        assert!(
            matches!(outcome, DoWriteOutcome::Wrote(_)),
            "显式保存失败:{outcome:?}"
        );
        assert!(session.startup_read_error.is_none());
    }

    /// 修好 output 后,状态栏的「重新读取」应恢复值并清掉暂停标记.
    #[test]
    fn retry_startup_output_read_recovers_after_file_is_fixed() {
        let dir = tempfile::tempdir().unwrap();
        let schema_path = dir.path().join("schema.json");
        let schema_text = serde_json::json!({
            "configs": [{"key": "name", "label": "Name", "type": "string", "default": "default"}],
            "output": {"path": "out.json", "format": "json", "save_mode": "auto"}
        })
        .to_string();
        std::fs::write(&schema_path, &schema_text).unwrap();
        let out = dir.path().join("out.json");
        std::fs::write(&out, "{not valid json").unwrap();
        let schema = crate::schema::parse_schema(&schema_text);
        let state = AppState::from_schema(&schema);
        let mut session = SchemaSession::new_with_state(
            schema,
            SchemaSource::File(schema_path),
            Some(out.clone()),
            state,
        );
        session.startup_read_error = Some("解析失败".into());

        std::fs::write(&out, r#"{"name":"fixed"}"#).unwrap();
        session
            .retry_startup_output_read()
            .expect("文件已修好,重试应成功");
        assert_eq!(session.state.get("name"), Some(&serde_json::json!("fixed")));
        assert!(session.startup_read_error.is_none());
        assert!(session.last_save_error.is_none());
        assert!(!session.write_dropped_no_output);
    }

    /// 重试前必须再挡一次目录/FIFO;否则 read_to_string 读 FIFO 会卡死 UI.
    #[test]
    fn retry_startup_output_read_refuses_non_regular_file() {
        let dir = tempfile::tempdir().unwrap();
        let schema_path = dir.path().join("schema.json");
        let schema_text = serde_json::json!({
            "configs": [{"key": "name", "label": "Name", "type": "string", "default": "default"}],
            "output": {"path": "out.json", "format": "json", "save_mode": "auto"}
        })
        .to_string();
        std::fs::write(&schema_path, &schema_text).unwrap();
        let out = dir.path().join("out.json");
        std::fs::create_dir(&out).unwrap();
        let schema = crate::schema::parse_schema(&schema_text);
        let state = AppState::from_schema(&schema);
        let mut session = SchemaSession::new_with_state(
            schema,
            SchemaSource::File(schema_path),
            Some(out),
            state,
        );
        session.startup_read_error = Some("解析失败".into());
        let err = session.retry_startup_output_read().unwrap_err();
        assert!(err.contains("不是普通文件"), "{err}");
        assert!(session.startup_read_error.is_some());
    }

    #[test]
    fn external_reload_clears_startup_read_error() {
        let schema_text =
            r#"{"configs":[{"key":"name","label":"Name","type":"string","default":"x"}]}"#;
        let schema = crate::schema::parse_schema(schema_text);
        let state = AppState::from_schema(&schema);
        let mut session = SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state);
        session.startup_read_error = Some("解析失败".into());
        assert!(session.apply_external_overrides(&std::collections::HashMap::new()));
        assert!(session.startup_read_error.is_none());
    }

    #[test]
    fn startup_read_error_reports_directory_output() {
        let dir = tempfile::tempdir().unwrap();
        let schema_path = dir.path().join("schema.json");
        std::fs::create_dir(dir.path().join("out.json")).unwrap();
        let schema_text = serde_json::json!({
            "configs": [{"key": "name", "label": "Name", "type": "string", "default": "default"}],
            "output": {"path": "out.json", "format": "json"}
        })
        .to_string();
        std::fs::write(&schema_path, &schema_text).unwrap();
        let schema = crate::schema::parse_schema(&schema_text);

        let (_state, error) = startup_state(&schema, &SchemaSource::File(schema_path));
        let error = error.expect("output 路径是目录时必须带回错误");
        assert!(error.contains("读取"), "{error}");
    }

    #[test]
    fn builtin_startup_reads_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.json");
        std::fs::write(&out, r#"{"name":"saved"}"#).unwrap();
        let schema_text = serde_json::json!({
            "configs": [{"key": "name", "label": "Name", "type": "string", "default": "default"}],
            "output": {"path": out, "format": "json"}
        })
        .to_string();
        let schema = crate::schema::parse_schema(&schema_text);

        let (state, error) = startup_state(&schema, &SchemaSource::Builtin);
        assert!(error.is_none(), "{error:?}");
        assert_eq!(
            state.get("name"),
            Some(&serde_json::json!("saved")),
            "内置 schema 的已有 output 不能被忽略"
        );
    }

    #[test]
    fn startup_read_error_clears_when_output_path_changes() {
        let dir = tempfile::tempdir().unwrap();
        let schema_path = dir.path().join("schema.json");
        let schema_text = serde_json::json!({
            "configs": [{"key": "name", "label": "Name", "type": "string", "default": "default"}],
            "output": {"path": "old.json", "format": "json", "save_mode": "auto"}
        })
        .to_string();
        std::fs::write(&schema_path, &schema_text).unwrap();
        let schema = crate::schema::parse_schema(&schema_text);
        let mut session = SchemaSession::new_with_state(
            schema,
            SchemaSource::File(schema_path),
            Some(dir.path().join("old.json")),
            AppState::from_schema(&crate::schema::parse_schema(&schema_text)),
        );
        session.startup_read_error = Some("旧文件解析失败".into());

        // 模拟 schema 重载改了 output.path.
        session.schema.output.as_mut().unwrap().path = "new.json".into();
        session.sync_output_path_from_schema();

        assert!(session.startup_read_error.is_none());
        assert!(
            session
                .output_path
                .as_deref()
                .is_some_and(|p| p.ends_with("new.json")),
            "output_path 应跟到新路径,实际 {:?}",
            session.output_path
        );
    }

    #[test]
    fn output_path_change_reads_existing_new_file_when_clean() {
        let dir = tempfile::tempdir().unwrap();
        let schema_path = dir.path().join("schema.json");
        let schema_text = serde_json::json!({
            "configs": [{"key": "name", "label": "Name", "type": "string", "default": "default"}],
            "output": {"path": "old.json", "format": "json", "save_mode": "auto"}
        })
        .to_string();
        std::fs::write(&schema_path, &schema_text).unwrap();
        std::fs::write(dir.path().join("old.json"), r#"{"name":"old"}"#).unwrap();
        std::fs::write(dir.path().join("new.json"), r#"{"name":"from-disk"}"#).unwrap();
        let schema = crate::schema::parse_schema(&schema_text);
        let mut session = SchemaSession::new_with_state(
            schema,
            SchemaSource::File(schema_path),
            Some(dir.path().join("old.json")),
            AppState::from_schema(&crate::schema::parse_schema(&schema_text)),
        );

        session.schema.output.as_mut().unwrap().path = "new.json".into();
        session.sync_output_path_from_schema();

        assert!(session.startup_read_error.is_none());
        assert_eq!(
            session.state.values.get("name"),
            Some(&serde_json::json!("from-disk")),
            "换路径后应读取新文件,不能直接沿用旧 state"
        );
    }

    #[test]
    fn output_path_change_with_dirty_state_pauses_instead_of_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let schema_path = dir.path().join("schema.json");
        let schema_text = serde_json::json!({
            "configs": [{"key": "name", "label": "Name", "type": "string", "default": "default"}],
            "output": {"path": "old.json", "format": "json", "save_mode": "auto"}
        })
        .to_string();
        std::fs::write(&schema_path, &schema_text).unwrap();
        let new_path = dir.path().join("new.json");
        std::fs::write(&new_path, r#"{"name":"from-disk"}"#).unwrap();
        let schema = crate::schema::parse_schema(&schema_text);
        let mut session = SchemaSession::new_with_state(
            schema,
            SchemaSource::File(schema_path),
            Some(dir.path().join("old.json")),
            AppState::from_schema(&crate::schema::parse_schema(&schema_text)),
        );
        session.state.set("name", serde_json::json!("mine"));
        session.mark_dirty();

        session.schema.output.as_mut().unwrap().path = "new.json".into();
        session.sync_output_path_from_schema();

        assert!(
            session.startup_read_error.is_some(),
            "本地有未保存改动时换路径必须暂停,而不是覆盖新文件"
        );
        assert_eq!(
            std::fs::read_to_string(&new_path).unwrap(),
            r#"{"name":"from-disk"}"#,
            "sync 本身不能写新文件"
        );
    }

    #[test]
    fn close_flush_does_not_rebuild_unparsable_output() {
        let dir = tempfile::tempdir().unwrap();
        let schema_path = dir.path().join("schema.json");
        let schema_text = serde_json::json!({
            "configs": [{"key": "name", "label": "Name", "type": "string", "default": "default"}],
            "output": {"path": "out.json", "format": "json", "save_mode": "auto"}
        })
        .to_string();
        std::fs::write(&schema_path, &schema_text).unwrap();
        let out_path = dir.path().join("out.json");
        std::fs::write(&out_path, "=not valid json").unwrap();
        let schema = crate::schema::parse_schema(&schema_text);
        let (state, error) = startup_state(&schema, &SchemaSource::File(schema_path.clone()));
        let mut session = SchemaSession::new_with_state(
            schema,
            SchemaSource::File(schema_path),
            Some(out_path.clone()),
            state,
        );
        session.startup_read_error = error;
        session.state.set("name", serde_json::json!("mine"));
        session.mark_dirty();

        let outcome = session.do_write_for_close(Lang::Zh);

        assert!(
            matches!(outcome, DoWriteOutcome::Failed(_)),
            "关窗补写不能把无法解析的 output 重建:{outcome:?}"
        );
        assert_eq!(
            std::fs::read_to_string(&out_path).unwrap(),
            "=not valid json",
            "原文件必须原样保留"
        );
    }

    /// TOML output 的同类场景:显式保存要能把解析不了的旧文件当空文档重建.
    #[test]
    fn startup_read_error_toml_is_rebuildable_by_explicit_save() {
        let dir = tempfile::tempdir().unwrap();
        let schema_path = dir.path().join("schema.json");
        let schema_text = serde_json::json!({
            "configs": [{"key": "name", "label": "Name", "type": "string", "default": "default"}],
            "output": {"path": "out.toml", "format": "toml", "save_mode": "auto"}
        })
        .to_string();
        std::fs::write(&schema_path, &schema_text).unwrap();
        let out = dir.path().join("out.toml");
        std::fs::write(&out, "=not valid toml").unwrap();
        let schema = crate::schema::parse_schema(&schema_text);

        let (state, error) = startup_state(&schema, &SchemaSource::File(schema_path.clone()));
        assert!(error.is_some(), "TOML 解析失败必须带回错误");
        let mut session = SchemaSession::new_with_state(
            schema,
            SchemaSource::File(schema_path),
            Some(out.clone()),
            state,
        );
        session.startup_read_error = error;
        session.dirty = true;

        let outcome = session.do_write(Lang::Zh);
        assert!(
            matches!(outcome, DoWriteOutcome::Wrote(_)),
            "显式保存应允许重建 TOML:{outcome:?}"
        );
        assert!(session.startup_read_error.is_none());
        let written = std::fs::read_to_string(&out).unwrap();
        written
            .parse::<toml_edit::DocumentMut>()
            .expect("应写成 TOML");
    }

    /// `${manifest_title}` 的来源是 session 上的工作区标题,缺席才回退 schema 标题.
    #[test]
    fn action_context_prefers_the_workspace_title() {
        let schema = crate::schema::parse_schema(r#"{"title":"Schema 标题","configs":[]}"#);
        let state = AppState::from_schema(&schema);
        let mut session = SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state);
        session.manifest_title = Some("工作区标题".into());

        let ctx = session.action_context(None, None);
        assert_eq!(ctx.resolve("${manifest_title}"), "工作区标题");
        assert_eq!(ctx.resolve("${schema_title}"), "Schema 标题");

        session.manifest_title = None;
        let ctx = session.action_context(None, None);
        assert_eq!(
            ctx.resolve("${manifest_title}"),
            "Schema 标题",
            "没有 manifest 标题时该回退到 schema 标题"
        );
    }

    /// action 级 `when` 里的相对路径按该 action 的 `cwd` 解释.
    ///
    /// 命令级 `when` 一直这么做(`resolve_commands` 里注入 base),action 级却
    /// 只看进程 CWD —— 同一份文档语法,写成顶层还是挂在某条命令下,基准目录不同.
    #[test]
    fn action_level_when_uses_the_action_cwd_as_base() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("here.txt");
        std::fs::write(&marker, b"x").unwrap();
        let schema = crate::schema::parse_schema(
            &serde_json::json!({
                "configs": [{"key": "k", "label": "K", "type": "boolean", "default": true}],
                "actions": {"x": {
                    "trigger": "click",
                    "item": "k",
                    "label": "Run",
                    "cwd": dir.path(),
                    "when": {"file_exists": "here.txt"},
                    "commands": [{"command": "true", "shell": false}]
                }}
            })
            .to_string(),
        );
        let state = AppState::from_schema(&schema);
        let session = SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state);
        let spec = session
            .schema
            .actions
            .as_ref()
            .expect("actions 该在解析期归一化")
            .get("x")
            .expect("x 该被保留");
        let ctx = session.action_context(None, None);

        assert!(
            session.plan_for(spec, &ctx, Lang::Zh).is_some(),
            "here.txt 相对 action.cwd 存在,when 该成立"
        );

        std::fs::remove_file(&marker).unwrap();
        assert!(
            session.plan_for(spec, &ctx, Lang::Zh).is_none(),
            "marker 删掉后 when 该不成立"
        );
    }

    /// 命令级 `when` 全跳过时,`plan_for` 不能返回空计划.
    ///
    /// 空计划交给后台会得到 0 条 outcome,summary 却按 `failed == 0` 弹成功提示.
    #[test]
    fn plan_for_rejects_a_plan_with_no_runnable_commands() {
        let schema = crate::schema::parse_schema(
            &serde_json::json!({
                "configs": [{"key": "k", "label": "K", "type": "boolean", "default": true}],
                "actions": {"x": {
                    "trigger": "load",
                    "commands": [{
                        "command": "true",
                        "shell": false,
                        "when": {"env_set": "CONFIGEN_TEST_NEVER_SET_ACTION_ENV"}
                    }]
                }}
            })
            .to_string(),
        );
        let state = AppState::from_schema(&schema);
        let session = SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state);
        let spec = session
            .schema
            .actions
            .as_ref()
            .expect("actions 该在解析期归一化")
            .get("x")
            .expect("x 该被保留");
        let ctx = session.action_context(None, None);

        assert!(
            session.plan_for(spec, &ctx, Lang::Zh).is_none(),
            "命令全被 when 跳过时不应产生可执行计划"
        );
    }

    /// 迟到的旧快照写盘结果必须让 session 重新标脏.
    ///
    /// `settle_in_flight_write` 超时(后台写盘 > 5s)后同步写仍会继续,并清掉 dirty.
    /// 后台那次随后才 rename 上去,磁盘就回到旧值;若此时只按 `state_revision`
    /// 判断"不要清 dirty",dirty 已经是 false,不会再有下一次写盘 —— 用户内存里
    /// 是新值、盘上是旧值,关窗也不再提示.
    #[test]
    fn a_stale_background_write_re_marks_the_session_dirty() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.json");
        let schema = crate::schema::parse_schema(
            &serde_json::json!({
                "configs": [{"key": "x", "label": "X", "type": "string", "default": "a"}],
                "output": {"path": out, "save_mode": "auto"}
            })
            .to_string(),
        );
        let state = AppState::from_schema(&schema);
        let mut session = SchemaSession::new_with_state(
            schema,
            SchemaSource::Builtin,
            Some(dir.path().join("out.json")),
            state,
        );
        session.clear_all_dirty();
        assert!(!session.has_unsaved_changes(), "前提:干净起步");

        // 一个更旧的后台写盘结果:快照 revision 落后于当前 state.
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(crate::io::WriteResult {
            path: session.output_path.clone().expect("output"),
            outcome: Ok(None),
            schema_epoch: session.schema_epoch,
            state_revision: session.state.revision().wrapping_sub(1),
        })
        .unwrap();
        session.write_in_progress = true;
        session.write_rx = Some(rx);

        assert!(matches!(
            session.poll_write_results(),
            DoWriteOutcome::Wrote(_)
        ));
        assert!(
            session.has_unsaved_changes(),
            "旧快照落盘后磁盘可能已是旧值,必须重新标脏让当前值再写一遍"
        );
    }
}
