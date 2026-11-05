//! 后台写盘与用户编辑 / 同步写之间的两个竞态.
//!
//! 两件事都指向同一个后果:**用户在界面上看到的和盘上留下的不是同一份**,
//! 而且没有任何提示.
//!
//! 1. 自动保存把写盘丢到后台线程,期间用户继续输入.结果回来时若照旧清掉脏标记,
//!    那笔新改动就被标记成"已保存" —— 关窗也不再问.
//! 2. 同步写(Apply / `Cmd+S` / 关窗前补写)与后台写盘写同一个文件.后台线程
//!    持有旧快照,它 `rename` 的时刻不受控制,旧值可能盖掉刚写的新值.
//!
//! 两个用例都走真实的后台线程与真实文件,不 mock.

use configen::app::ConfigApp;
use configen::app::DoWriteOutcome;
use configen::i18n::Lang;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// 一份 auto 模式、只有一个字符串字段的 schema,output 落在 `dir` 里.
fn write_schema(dir: &Path) -> (PathBuf, PathBuf) {
    let out = dir.join("out.json");
    let schema_path = dir.join("schema.json");
    std::fs::write(
        &schema_path,
        format!(
            r#"{{"configs":[{{"key":"x","label":"X","type":"string","default":"a"}}],
                 "output":{{"path":"{}","save_mode":"auto","auto_save_interval_ms":150}}}}"#,
            out.display()
        ),
    )
    .unwrap();
    (schema_path, out)
}

/// 建一个绑到那份 schema 的 app,并把启动期那次写盘清干净.
fn app_for(schema_path: &Path, out: &Path) -> (ConfigApp, String) {
    let mut app = ConfigApp::new_for_test();
    let id = app.active.clone().expect("legacy session");
    let s = app.sessions.get_mut(&id).unwrap();
    s.source = configen::io::SchemaSource::File(schema_path.to_path_buf());
    s.reload_schema_from_disk(Lang::Zh).unwrap();
    s.output_path = Some(out.to_path_buf());
    s.clear_all_dirty();
    (app, id)
}

/// 把字段改成 `value` 并标记为待保存.
fn edit(app: &mut ConfigApp, id: &str, value: &str) {
    let s = app.sessions.get_mut(id).unwrap();
    s.state
        .set_with_undo(&mut s.undo_stack, "x", serde_json::json!(value));
    s.mark_dirty();
}

/// 触发一次后台写盘(越过 debounce).
fn spawn_background_write(app: &mut ConfigApp, id: &str) {
    let s = app.sessions.get_mut(id).unwrap();
    s.last_write = Instant::now() - Duration::from_secs(1);
    s.flush_if_dirty();
    assert!(s.write_in_progress, "应当有后台写盘在飞");
}

/// 等后台写盘结果回来并消化掉.返回那次 `poll_write_results` 的结论.
fn settle_background_write(app: &mut ConfigApp, id: &str) -> DoWriteOutcome {
    for _ in 0..400 {
        let s = app.sessions.get_mut(id).unwrap();
        let outcome = s.poll_write_results();
        if !matches!(outcome, DoWriteOutcome::NoPath) {
            return outcome;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("后台写盘 2s 内没回来");
}

/// 写盘在飞期间敲的那一下**不能**被清成已保存.
///
/// 修复前的表现:结果回来后 `clear_all_dirty()` 把三个脏标记一起清掉,
/// 内存里是新值、盘上是旧值、`has_unsaved_changes()` 却是 false —— 关窗不拦,
/// 这次编辑永久消失.
#[test]
fn edit_made_while_a_write_is_in_flight_stays_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let (schema_path, out) = write_schema(dir.path());
    let (mut app, id) = app_for(&schema_path, &out);

    edit(&mut app, &id, "v1");
    spawn_background_write(&mut app, &id);
    // 写盘在飞的时候用户又敲了一下.
    edit(&mut app, &id, "v2");

    settle_background_write(&mut app, &id);

    let s = app.sessions.get(&id).unwrap();
    assert!(
        s.has_unsaved_changes(),
        "写盘期间的新改动必须仍算未保存 —— 否则关窗不拦,改动静默丢失"
    );

    // 下一轮自动保存要把 v2 落盘.
    let s = app.sessions.get_mut(&id).unwrap();
    s.last_write = Instant::now() - Duration::from_secs(1);
    s.flush_if_dirty();
    settle_background_write(&mut app, &id);

    let body = std::fs::read_to_string(&out).unwrap();
    assert!(body.contains("v2"), "第二轮写盘应落下 v2,实际: {body}");
}

/// 同步写之后,后台那一路的旧快照不许再把磁盘改回去.
///
/// `do_write` 是 Apply / `Cmd+S` / 关窗前补写走的路.两条路写同一个文件、互不通信,
/// 旧实现里后台线程的 `rename` 晚到就把新值盖掉 —— 用户刚点过保存,退出后盘上是旧内容.
#[test]
fn a_synchronous_write_is_not_overwritten_by_an_older_background_write() {
    use std::sync::atomic::Ordering;

    let dir = tempfile::tempdir().unwrap();
    let (schema_path, out) = write_schema(dir.path());
    let (mut app, id) = app_for(&schema_path, &out);

    // 让后台写盘停在飞行中:同步写若不先等它落地,500ms 后旧值一定盖掉新值.
    // 之前跑 20 轮靠调度概率,删掉 settle_in_flight_write 也可能全绿.
    configen::io::WRITE_JOB_DELAY_MS.store(500, Ordering::Relaxed);

    edit(&mut app, &id, "old");
    spawn_background_write(&mut app, &id);
    // 用户紧接着按了保存 —— 同步写新值.
    edit(&mut app, &id, "new");
    {
        let s = app.sessions.get_mut(&id).unwrap();
        s.do_write(Lang::Zh);
        let _ = s.poll_write_results();
    }
    // 等后台线程的 500ms 延迟走完,让它的 rename 有机会落到磁盘上.
    std::thread::sleep(Duration::from_millis(800));
    let body = std::fs::read_to_string(&out).unwrap();
    configen::io::WRITE_JOB_DELAY_MS.store(0, Ordering::Relaxed);

    assert!(
        !body.contains("old"),
        "同步写之后磁盘不该再出现旧值,实际: {body}"
    );
    assert!(body.contains("new"), "磁盘应留下新值,实际: {body}");
}
