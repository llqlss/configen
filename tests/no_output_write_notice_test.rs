//! auto 模式 + 没有 output 路径时,改动**不会落盘** —— 这件事必须让用户看见.
//!
//! 原行为:`spawn_write` 走 `write_context() == None` 分支,无声地
//! `clear_all_dirty()` 然后 return.用户改了半天,盘上什么都没变,屏幕上一句话都没有;
//! 连"有未保存修改"这个线索也被一并清掉(`dirty` 归 false),于是界面看起来一切正常.
//!
//! 修法:置一个独立标志位 `write_dropped_no_output`,由状态栏消费.
//! **不复用 `last_save_error`** —— `handle_close_request` 把它当成"有未落盘数据"
//! 来拦关窗,而这条状态没有任何东西会去清它.下面 `a_dropped_write_does_not_look_like_a_save_failure`
//! 专门钉住这个坑.
//!
//! `ConfigApp::new_for_test()` 恰好就是这个场景:默认 session 的 `output_path` 是
//! `None`,而 `default_schema()` 的 `save_mode` 是 auto(不是 manual —— manual 走
//! `apply_now`,那条路本来就有提示,见 `app::commands`).

use configen::app::{ConfigApp, LEGACY_SCHEMA_ID};

/// 在默认 session 上做一次"编辑 → 自动保存"的完整脉冲.
///
/// 必须把 `last_write` 推到 debounce 窗口之外:`flush_if_dirty` 在
/// `last_write.elapsed() < write_debounce()` 时早返回,而 `default_schema()` 的
/// `auto_save_interval_ms` 是 200ms,比 `new_for_test()` 建 session 时用的
/// `DEFAULT_AUTO_SAVE_INTERVAL_MS` 长 —— 不等一下的话根本走不到 `spawn_write`.
fn edit_pulse(app: &mut ConfigApp, id: &str) {
    let s = app.sessions.get_mut(id).expect("默认 session 该在");
    s.last_write = std::time::Instant::now() - std::time::Duration::from_secs(5);
    s.mark_dirty();
    s.flush_if_dirty();
}

fn legacy_id() -> String {
    LEGACY_SCHEMA_ID.to_string()
}

/// 前提核对:这个场景确实是"auto 模式 + 没有 output 路径".
///
/// 单独一条而不是塞进别的测试里:上面三条测试全都建立在这个前提上,
/// 哪天 `default_schema()` 加了个 output 段,它们会一起变成空跑而没人知道.
#[test]
fn the_default_session_is_auto_mode_without_an_output_path() {
    let app = ConfigApp::new_for_test();
    let s = &app.sessions[&legacy_id()];
    assert!(
        !s.is_manual_mode(),
        "默认 session 不是 auto 模式 —— 下面几条测试的前提没了"
    );
    assert!(
        s.output_path.is_none(),
        "默认 session 有 output 路径了 —— 下面几条测试的前提没了"
    );
}

/// 改动因为没地方写而丢掉 → 记进标志位,而不是无声消失.
#[test]
fn auto_mode_without_output_path_records_the_dropped_write() {
    let mut app = ConfigApp::new_for_test();
    let id = legacy_id();
    edit_pulse(&mut app, &id);

    let s = &app.sessions[&id];
    assert!(
        s.write_dropped_no_output,
        "改动没落盘,却没留下任何记录 —— 这正是要修的那个静默"
    );
    assert!(
        !s.dirty,
        "dirty 该照旧被清掉(与改动前行为一致);提示靠的是那个独立标志位"
    );
}

/// 连续编辑**不能**变成连续提示.
///
/// `clear_all_dirty()` 挡得住"每帧",挡不住"每个编辑脉冲":清掉 `dirty` 之后,
/// 下一次 `mark_dirty()` 又会把整条路径走一遍.所以这条测试做三次脉冲 ——
/// 一次的话,一个"每帧都弹"的实现照样绿.
#[test]
fn repeated_edits_do_not_duplicate_the_notice() {
    let mut app = ConfigApp::new_for_test();
    let id = legacy_id();
    for _ in 0..3 {
        edit_pulse(&mut app, &id);
    }

    assert!(app.sessions[&id].write_dropped_no_output);
    assert!(
        app.toast.is_none(),
        "不该走 toast —— 这条状态在用户打字期间一直是真,弹一次就是每敲一个字符弹一次"
    );
}

/// output 回来了(改 schema 重载),那句提示必须消失.
///
/// 标志在构造之后只被置位,原本没有任何清除点 —— 一条 schema 先没写 output、
/// 后来作者补上了,状态栏会永远停在「未设置 output」,而保存其实一直是好的.
#[test]
fn the_notice_goes_away_once_the_schema_has_an_output_path() {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("s.json");
    let out = dir.path().join("out.json");
    std::fs::write(
        &schema_path,
        format!(
            r#"{{"configs":[{{"key":"x","label":"X","type":"boolean","default":true}}],
                 "output":{{"path":"{}","save_mode":"auto"}}}}"#,
            out.display()
        ),
    )
    .unwrap();

    let mut app = ConfigApp::new_for_test();
    let id = legacy_id();
    edit_pulse(&mut app, &id);
    assert!(
        app.sessions[&id].write_dropped_no_output,
        "前置:先得有这条提示"
    );

    let s = app.sessions.get_mut(&id).unwrap();
    s.source = configen::io::SchemaSource::File(schema_path.clone());
    s.reload_schema_from_disk(configen::i18n::Lang::Zh)
        .expect("重载应成功");

    assert!(s.output_path.is_some(), "前置:重载后 output_path 应已设上");
    assert!(
        !s.write_dropped_no_output,
        "output 已经有了,提示却还挂着 —— 用户会一直以为自己在丢改动"
    );
}

/// 这条提示**不能**长得像"保存失败".
///
/// 复用 `last_save_error` 是最省事的写法,代价是 `handle_close_request` 会把它
/// 当成"有未落盘数据",于是关窗确认框**永远**弹、用户无从消除 —— 而这里压根
/// 没有"数据在内存里等着写"这回事(改动是主动丢掉的,盘上没有它的位置).
#[test]
fn a_dropped_write_does_not_look_like_a_save_failure() {
    let mut app = ConfigApp::new_for_test();
    let id = legacy_id();
    edit_pulse(&mut app, &id);

    assert!(
        app.sessions[&id].last_save_error.is_none(),
        "复用了 last_save_error —— 关窗确认框会从此永远弹"
    );
    assert!(
        !app.handle_close_request(),
        "关窗被拦下来了 —— 可这里没有任何等着写盘的东西"
    );
}
