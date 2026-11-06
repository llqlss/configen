//! 关窗保护回归测试.
//!
//! 背景:此前全仓库没有任何 `close_requested` 处理 —— manual 模式下改完不点 Apply
//! 直接关窗,编辑内容静默消失;auto 模式下 debounce(默认 150ms)还没到就关窗,
//! 最后一笔改动同样丢.
//!
//! 现在的策略分两路:
//! - auto 模式:关窗时同步落盘.那些改动本来就该写,只是 debounce 没到,不是用户的选择.
//! - manual 模式:退回确认框,由用户决定丢不丢 —— 不能替用户做这个决定.
//!
//! 纯逻辑测试在 `ConfigApp::handle_close_request` 这一层,不驱动真实窗口.

use configen::app::ConfigApp;
use configen::cli::StartupOptions;
use serde_json::json;
use tempfile::tempdir;

/// `save_mode = auto`:改完等 debounce 自动写盘.
const AUTO_SCHEMA: &str = r#"{
    "output":{"path":"ignored.json","save_mode":"auto"},
    "configs":[{"key":"k","label":"K","type":"boolean","default":false}]
}"#;

/// `save_mode = manual`:改完要点 Apply 才写盘.
const MANUAL_SCHEMA: &str = r#"{
    "output":{"path":"ignored.json","save_mode":"manual"},
    "configs":[{"key":"k","label":"K","type":"boolean","default":false}]
}"#;

/// 构造一个 legacy 单 schema 模式的 app.
///
/// 必须显式给 `--output`:否则 schema 里的相对路径 `ignored.json` 会被写到
/// 测试进程的 cwd(也就是仓库根目录)里去.
fn app_with(dir: &std::path::Path, schema_body: &str) -> ConfigApp {
    let schema_path = dir.join("s.json");
    std::fs::write(&schema_path, schema_body).unwrap();
    ConfigApp::new_with(StartupOptions {
        schema: Some(schema_path),
        output: Some(dir.join("out.json")),
        ..Default::default()
    })
}

fn set_and_mark(app: &mut ConfigApp) {
    let s = app.sessions.values_mut().next().expect("必有 session");
    s.state.set("k", json!(true));
    s.mark_dirty();
}

#[test]
fn close_without_changes_is_allowed() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), MANUAL_SCHEMA);
    assert!(!app.pending_close_confirm);
    assert!(
        !app.handle_close_request(),
        "没有未保存的修改时不该拦截关闭"
    );
    assert!(!app.pending_close_confirm, "也不该弹确认框");
}

/// auto 模式:关窗时应把 debounce 还没到的那点尾巴同步写下去.
#[test]
fn close_writes_pending_auto_changes() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), AUTO_SCHEMA);
    set_and_mark(&mut app);

    assert!(
        !app.handle_close_request(),
        "auto 模式的改动已经落盘,应当放行"
    );

    let out = dir.path().join("out.json");
    assert!(out.is_file(), "关窗时应把未保存的改动写下去");
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(written["k"], json!(true), "写下去的应是关窗那一刻的值");
}

/// `state.dirty` 还没来得及转移到 `session.dirty` 时,关窗也必须补写.
///
/// 「选择…」路径在渲染**之后**才 `set_with_undo`;下一帧若直接关窗,
/// `session.dirty` 仍是 false,而 `has_unsaved_changes()` 已经是 true ——
/// 旧条件只认前者,于是不写盘,却弹出一个没有保存出口的确认框.
#[test]
fn close_flushes_state_dirty_without_session_dirty() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), AUTO_SCHEMA);
    {
        let s = app.sessions.values_mut().next().unwrap();
        s.state.set_with_undo(&mut s.undo_stack, "k", json!(true));
        assert!(s.state.is_dirty(), "前提:state 已脏");
        assert!(!s.dirty, "前提:session.dirty 尚未转移");
    }

    assert!(
        !app.handle_close_request(),
        "auto 模式下 state 脏就必须补写,不该拦关窗"
    );
    assert!(!app.pending_close_confirm, "也不该弹确认框");
    let out = dir.path().join("out.json");
    assert!(out.is_file(), "关窗时应把未保存的改动写下去");
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(written["k"], json!(true));
}

/// manual 模式:未 Apply 的修改不能替用户丢,必须拦下来问一次.
#[test]
fn close_blocks_on_manual_pending_changes() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), MANUAL_SCHEMA);
    set_and_mark(&mut app);

    assert!(app.handle_close_request(), "manual 未应用必须拦下来");
    assert!(app.pending_close_confirm, "并弹出确认框");
    assert!(
        !dir.path().join("out.json").is_file(),
        "manual 模式不该被关窗顺手写盘 —— 那违背了 manual 的语义"
    );
}

/// 用户点了「丢弃并退出」之后再进来的关闭请求必须放行.
///
/// 否则会死循环:我们发出 `ViewportCommand::Close` → 下一帧 `close_requested` 又
/// 为真 → 检查发现仍有未保存修改 → 又把这次关闭取消掉.
#[test]
fn confirmed_discard_is_never_blocked_again() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), MANUAL_SCHEMA);
    set_and_mark(&mut app);

    assert!(app.handle_close_request(), "第一次要拦");
    app.pending_close_confirm = false;
    app.close_confirmed = true;
    assert!(!app.handle_close_request(), "用户已确认丢弃,不该再拦第二次");
}

/// 写盘失败留下的数据也算「未落盘」,同样要拦.
#[test]
fn close_blocks_when_last_save_failed() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), AUTO_SCHEMA);
    let s = app.sessions.values_mut().next().unwrap();
    s.last_save_error = Some("磁盘满了".to_string());

    assert!(
        app.handle_close_request(),
        "上次写盘失败的数据只在内存里,不能静默关掉"
    );
}

// ============================================================================
// 关**单个 tab**(不是关窗)
// ============================================================================
//
// 背景:关 tab 走的是 `close_tab` —— 它把 session 从内存里整个摘掉.而状态栏又写着
// "未保存",关的时候一句不问:manual 模式改完没 Apply 就
// `Cmd+W`,编辑与撤销历史一起消失,侧边栏点回去只会懒创建一个从文件重读的空 session.
// 现在对用户可见的入口都走 `request_close_tab`:先补 auto 的尾巴,再按需问一句.

/// 多 tab 模式的 app:一个**有 session 的** tab(激活中)+ 一个只有 tab 壳、没 session
/// 的"ghost"(点它才会懒创建),用来验证关掉前者之后焦点能落到后者.
///
/// 返回那个有 session 的 tab id.
fn app_with_two_tabs(dir: &std::path::Path) -> (ConfigApp, String) {
    let mut app = app_with(dir, MANUAL_SCHEMA);
    // 关 tab 只在多 session 模式下有意义:legacy 模式下 `close_tab` 是空实现.
    app.legacy_mode = false;
    let id = app.sessions.keys().next().cloned().expect("必有 session");
    app.open_tabs.clear();
    app.open_tabs.insert(id.clone());
    app.open_tabs.insert("ghost".into());
    app.active = Some(id.clone());
    (app, id)
}

#[test]
fn request_close_tab_asks_before_dropping_manual_edits() {
    let dir = tempdir().unwrap();
    let (mut app, id) = app_with_two_tabs(dir.path());
    set_and_mark(&mut app);

    app.request_close_tab(&id);

    assert_eq!(
        app.pending_close_tab_confirm.as_deref(),
        Some(id.as_str()),
        "有未落盘的改动时应当先问一句"
    );
    assert!(
        app.open_tabs.contains(&id) && app.sessions.contains_key(&id),
        "没确认之前 tab 与数据都得留着"
    );
}

#[test]
fn request_close_tab_without_changes_closes_immediately() {
    let dir = tempdir().unwrap();
    let (mut app, id) = app_with_two_tabs(dir.path());

    app.request_close_tab(&id);

    assert!(app.pending_close_tab_confirm.is_none(), "没改动就不该打扰");
    assert!(!app.open_tabs.contains(&id), "应当已经关掉");
    assert!(!app.sessions.contains_key(&id));
    assert_eq!(
        app.active.as_deref(),
        Some("ghost"),
        "焦点落到剩下的那个 tab"
    );
}

/// auto 模式的 tab 关掉前要把 debounce 没到的那笔写下去,并且不弹确认.
#[test]
fn request_close_tab_flushes_auto_tail() {
    let dir = tempdir().unwrap();
    let (mut app, id) = app_with_two_tabs(dir.path());
    // 同一份 schema 结构,只把 save_mode 换成 auto.
    for s in app.sessions.values_mut() {
        if let Some(o) = s.schema.output.as_mut() {
            o.save_mode = configen::schema::SaveMode::Auto;
        }
    }
    set_and_mark(&mut app);

    app.request_close_tab(&id);

    assert!(app.pending_close_tab_confirm.is_none(), "auto 模式不用问");
    assert!(
        dir.path().join("out.json").is_file(),
        "关 tab 前应把 debounce 没到的改动写下去"
    );
}

/// 同一条竞态在关单个 tab 上的版本:state 脏、session 还没转移时也要补写.
#[test]
fn request_close_tab_flushes_state_dirty_only() {
    let dir = tempdir().unwrap();
    let (mut app, id) = app_with_two_tabs(dir.path());
    for s in app.sessions.values_mut() {
        if let Some(o) = s.schema.output.as_mut() {
            o.save_mode = configen::schema::SaveMode::Auto;
        }
    }
    {
        let s = app.sessions.get_mut(&id).unwrap();
        s.state.set_with_undo(&mut s.undo_stack, "k", json!(true));
    }

    app.request_close_tab(&id);

    assert!(app.pending_close_tab_confirm.is_none(), "auto 模式不用问");
    let out = dir.path().join("out.json");
    assert!(out.is_file(), "关 tab 前应把 state 里的改动写下去");
    assert!(!app.open_tabs.contains(&id), "补写后应当直接关闭");
}

/// 「重置全部为默认」必须先问:它会清空撤销栈,auto 模式下随即落盘 —— 不可逆.
#[test]
fn reset_all_asks_first() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), AUTO_SCHEMA);
    let s = app.sessions.values_mut().next().unwrap();
    s.state.set("k", json!(true));
    s.mark_dirty();

    app.request_reset_all();
    assert!(app.pending_reset_all_confirm, "应当挂上确认框");
    assert_eq!(
        app.sessions.values().next().unwrap().state.get("k"),
        Some(&json!(true)),
        "没确认之前 state 一个字都不能动"
    );

    app.confirm_reset_all();
    assert!(!app.pending_reset_all_confirm);
    let s = app.sessions.values().next().unwrap();
    assert_eq!(s.state.get("k"), Some(&json!(false)), "确认后才清成默认值");
    assert_eq!(s.undo_stack.undo_len(), 0, "撤销栈一并清空");
}

// ============================================================================
// form 模式:提交后要等 save action 跑完才能关窗
// ============================================================================

/// form 提交后,后台 save action 还在飞时关窗必须被拦下.
///
/// 提交后窗口还开着,是 `form_ready_to_close` 在等 `post_save_in_flight` 归零;
/// 而 `handle_close_request` 的 form 分支此前无条件放行 —— 点红叉 / Cmd+W 会让
/// 进程立刻退出,后台 action 被截断,退出码却还是 0,调用方脚本误判成功.
#[test]
fn form_close_waits_for_save_actions_after_submit() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), AUTO_SCHEMA);
    app.form_mode = true;
    app.form_submitted = true;
    app.sessions
        .values_mut()
        .next()
        .unwrap()
        .post_save_in_flight = 1;

    assert!(
        app.handle_close_request(),
        "save action 还没跑完,关窗会截断后台线程"
    );

    app.sessions
        .values_mut()
        .next()
        .unwrap()
        .post_save_in_flight = 0;
    assert!(!app.handle_close_request(), "action 都跑完了就该放行");
}

/// 提交前,关窗就是取消 —— 不能拦.
#[test]
fn form_close_before_submit_cancels_the_form() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), AUTO_SCHEMA);
    app.form_mode = true;
    assert!(
        !app.handle_close_request(),
        "提交前的关闭 = 取消填写,应放行"
    );
}

/// 写盘失败后修好目标再保存成功:那条 persistent「保存失败」toast 必须消失.
///
/// `show_toast` 的 persistent 守卫本意是「不打断未读错误」,但同一次保存的重试成功
/// 正是这条错误的解决事件 —— 不清的话界面会同时说「保存失败」和「已保存」,
/// 而「已保存」还被守卫丢弃,用户只能手动点掉红条.
#[test]
fn a_successful_save_clears_the_stale_failure_toast() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), AUTO_SCHEMA);

    // 上一次写盘失败留下的状态与 toast(文案与生产侧同一个外壳).
    let failed_msg = configen::i18n::t_fmt(
        configen::i18n::Lang::Zh,
        "toast.save_failed",
        &[("err", "disk full")],
    );
    app.toast = Some(configen::app::Toast {
        text: failed_msg,
        kind: configen::app::ToastKind::Error,
        shown_at: std::time::Instant::now(),
        persistent: true,
        background: None,
    });
    app.sessions.values_mut().next().unwrap().last_save_error = Some("disk full".to_string());

    // 这次目标可写,且有改动要保存.
    set_and_mark(&mut app);
    app.flush_auto_now();

    let toast = app.toast.as_ref().expect("成功提示应当出现");
    assert!(
        !toast.persistent,
        "旧的保存失败 toast 应被收掉,不能留着说反话:{:?}",
        toast.text
    );
}

/// 自己写盘成功后,排队中的「外部改动」必须作废.
///
/// 盘上现在是我们的版本,外部那份已经被覆盖;不清的话状态栏长期挂着
/// 「↻ 从磁盘重载」,点下去会把刚写的内容当成外部改动强行 reseed ——
/// 清 dirty + 清撤销栈,丢掉按钮出现之后的新编辑.
#[test]
fn a_successful_save_drops_the_pending_external_change() {
    let dir = tempdir().unwrap();
    let mut app = app_with(dir.path(), AUTO_SCHEMA);
    let id = app.active_or_legacy_id().expect("有 session");
    app.pending_external_changes
        .insert(id.clone(), dir.path().join("out.json"));

    set_and_mark(&mut app);
    app.flush_auto_now();

    assert!(
        !app.pending_external_changes.contains_key(&id),
        "写盘成功后排队项应作废"
    );
}
