//! output 文件的监听:重载改路径,以及首次运行时文件还不存在的那种.
//!
//! 两条都是"看着对、实际什么都没监听"的静默失败:
//!
//! 1. schema 重载把 `output.path` 改了,但 `session.output_path` 不跟着走 ——
//!    界面显示新路径、写盘仍落旧文件,而 watcher 去监听那个永远不会动的新路径.
//! 2. 首次运行时 output 还不存在,`notify` 拒绝注册;即使退到父目录,注册用的路径
//!    与文件创建后事件带来的 canonical 路径也对不上(macOS 的 `/tmp` → `/private/tmp`).
//!
//! 两条都不会报错,只表现为"外部改了文件,界面不动".

use configen::app::ConfigApp;
use configen::i18n::Lang;
use configen::schema::{MANIFEST_VERSION, Manifest, ManifestEntry};
use std::path::Path;
use std::time::Duration;

/// 反复写文件直到 watcher 收到该路径的 OutputChanged.
///
/// 注册是异步的:固定 sleep 在慢机器上不够、在快机器上又白等.
fn write_until_output_changed(
    app: &mut ConfigApp,
    path: &Path,
    body: &str,
    timeout: Duration,
) -> bool {
    use configen::watcher::WatcherEvent;
    let deadline = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < deadline {
        std::fs::write(path, body).unwrap();
        let poll_until = std::time::Instant::now() + Duration::from_millis(100);
        while std::time::Instant::now() < poll_until {
            if app
                .watcher
                .drain()
                .iter()
                .any(|e| matches!(e, WatcherEvent::OutputChanged(p) if p == path))
            {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    false
}

fn manifest_with(schema_path: &Path) -> Manifest {
    Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![ManifestEntry {
            id: "s".into(),
            name: "S".into(),
            path: schema_path.to_path_buf(),
        }],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,
        log: None,
        ui: None,
    }
}

fn write_schema(path: &Path, output: &Path) {
    std::fs::write(
        path,
        format!(
            r#"{{"configs":[{{"key":"x","label":"X","type":"boolean","default":true}}],
                 "output":{{"path":"{}","reload_policy":"on_change","save_mode":"manual"}}}}"#,
            output.display()
        ),
    )
    .unwrap();
}

/// 建一个单 session 的 app(非 legacy),绑到 `schema_path`.
fn app_for(schema_path: &Path) -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = manifest_with(schema_path);
    app.sessions.shift_remove(configen::app::LEGACY_SCHEMA_ID);
    app.ensure_session("s").unwrap();
    app.open_tabs.insert("s".into());
    app.active = Some("s".into());
    app
}

/// 重载 schema 改了 `output.path`:写盘目标与监听都要跟过去,不能各走各的.
#[test]
fn reloading_a_schema_moves_the_output_path_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    let old_out = dir.path().join("old.json");
    let new_out = dir.path().join("new.json");
    write_schema(&schema_path, &old_out);

    let mut app = app_for(&schema_path);

    write_schema(&schema_path, &new_out);
    app.sessions
        .get_mut("s")
        .unwrap()
        .reload_schema_from_disk(Lang::Zh)
        .expect("重载应成功");
    app.handle_schema_reload("s");

    let s = app.sessions.get("s").unwrap();
    assert_eq!(
        s.output_path.as_deref(),
        Some(configen::watcher::canonicalize_path(&new_out).as_path()),
        "session.output_path 必须跟到新路径 —— 否则写盘还落旧文件"
    );
    assert!(
        app.watcher.is_watching(&new_out),
        "新路径要装监听,否则外部改它没人知道"
    );
    assert!(!app.watcher.is_watching(&old_out), "旧路径该摘掉监听");
}

/// 重载把 output 指到别处后,挂在**旧**路径上的「外部改动」排队项要作废.
///
/// 留着它的后果:状态栏那个「从磁盘重载」按钮还在,点下去读的是旧文件的值,还把
/// `dirty` 清掉 —— 用户本地的编辑就这么没了,而它连正确的目标文件都不是.
#[test]
fn a_pending_external_change_on_the_old_output_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    let old_out = dir.path().join("old.json");
    let new_out = dir.path().join("new.json");
    write_schema(&schema_path, &old_out);
    std::fs::write(&old_out, r#"{"x":true}"#).unwrap();

    let mut app = app_for(&schema_path);
    // 本地有未落盘的编辑,同时旧 output 被外部改了 → 排队(不覆盖本地).
    {
        let s = app.sessions.get_mut("s").unwrap();
        let mut stack = configen::state::UndoStack::new();
        s.state
            .set_with_undo(&mut stack, "x", serde_json::json!(false));
        s.mark_dirty();
        s.last_write = std::time::Instant::now() - Duration::from_secs(60);
    }
    std::fs::write(&old_out, r#"{"x":false}"#).unwrap();
    app.process_watcher_event(&configen::watcher::WatcherEvent::OutputChanged(
        old_out.clone(),
    ));
    assert!(
        app.pending_external_changes.contains_key("s"),
        "前置:脏 session 遇到外部改动应先排队"
    );

    write_schema(&schema_path, &new_out);
    app.sessions
        .get_mut("s")
        .unwrap()
        .reload_schema_from_disk(Lang::Zh)
        .expect("重载应成功");
    app.handle_schema_reload("s");

    assert!(
        !app.pending_external_changes.contains_key("s"),
        "排队项记的是旧路径,重载后已经无效,不该继续挂着"
    );
    assert!(
        !app.accept_external_output_for("s"),
        "旧路径的排队项不该还能被接受"
    );
    let s = app.sessions.get("s").unwrap();
    assert_eq!(
        s.state.get("x"),
        Some(&serde_json::json!(false)),
        "本地编辑不能被旧文件的磁盘值顶掉"
    );
    assert!(s.has_unsaved_changes(), "改动作废了,但『未保存』的事实还在");
}

/// 用户没点重载、只是外部改了 schema 的 `output.path`(watch 事件 / 5s 兜底触发的那条路):
/// 写盘目标与监听同样要跟过去.
///
/// 两条重载路径(手点 / 自动)都要做这件事,漏了自动那条的表现是"界面写着新路径、
/// 保存却落旧文件",而且外部改新文件也没人监听.
#[test]
fn an_automatic_schema_reload_moves_the_output_path_too() {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    let old_out = dir.path().join("old.json");
    let new_out = dir.path().join("new.json");
    write_schema(&schema_path, &old_out);

    let mut app = app_for(&schema_path);
    // 把 mtime 比对的记忆作废,等价于"文件刚被外部改过"(不依赖 FS 的 mtime 精度).
    app.sessions.get_mut("s").unwrap().schema_mtime = None;

    write_schema(&schema_path, &new_out);
    app.last_global_schema_check =
        std::time::Instant::now() - configen::app::repaint::SCHEMA_CHECK_INTERVAL;
    app.check_schema_reload_all_sessions();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while app.sessions["s"].schema_reload_in_progress && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        app.poll_schema_reload_results();
    }

    let s = app.sessions.get("s").unwrap();
    assert_eq!(
        s.output_path.as_deref(),
        Some(configen::watcher::canonicalize_path(&new_out).as_path()),
        "自动重载后 output_path 必须跟到新路径"
    );
    assert!(app.watcher.is_watching(&new_out), "新路径要装监听");
    assert!(!app.watcher.is_watching(&old_out), "旧路径该摘掉监听");
}

/// 首次运行时 output 尚不存在也要能监听上:创建之后外部改它,事件要收得到.
///
/// 修复前:`watch` 对不存在的路径直接失败,却仍把它记进注册表;之后既不重试、
/// 也撤不掉,而注册用的路径与事件路径的 canonical 形式还对不上.
#[test]
fn an_output_file_created_after_start_is_still_watched() {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    let out = dir.path().join("out.json"); // 启动时不存在的那个文件
    write_schema(&schema_path, &out);

    let mut app = app_for(&schema_path);
    assert!(
        app.watcher.is_watching(&out),
        "注册表里应当有它(哪怕文件还没写出来)"
    );

    // 用户第一次保存:文件此刻才出现.
    app.sessions.get_mut("s").unwrap().force_flush_now(Lang::Zh);
    let canonical = out.canonicalize().unwrap();
    assert!(canonical.exists());
    assert!(
        app.watcher.is_watching(&canonical),
        "文件创建后,同一路径的 canonical 形式也必须算在监听里"
    );

    // 把之前攒下的事件清掉,再看一次真正的外部修改.
    assert!(
        write_until_output_changed(
            &mut app,
            &canonical,
            r#"{"x":false}"#,
            Duration::from_secs(5)
        ),
        "外部改了 output,watcher 应当收到事件"
    );
}

/// 一份 session 换 output 路径,不能把另一份共享同一文件的 session 的监听摘掉.
#[test]
fn changing_one_sessions_output_keeps_another_on_the_same_file() {
    let dir = tempfile::tempdir().unwrap();
    let shared = dir.path().join("shared.json");
    let other = dir.path().join("other.json");
    let schema_a = dir.path().join("a.json");
    let schema_b = dir.path().join("b.json");
    write_schema(&schema_a, &shared);
    write_schema(&schema_b, &shared);

    let mut app = app_for(&schema_a);
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![
            ManifestEntry {
                id: "s".into(),
                name: "S".into(),
                path: schema_a.clone(),
            },
            ManifestEntry {
                id: "t".into(),
                name: "T".into(),
                path: schema_b.clone(),
            },
        ],
        ..manifest_with(&schema_a)
    };
    app.ensure_session("t").unwrap();
    let shared_canonical = configen::watcher::canonicalize_path(&shared);
    assert!(app.watcher.is_watching(&shared_canonical));

    // s 改成写另一个文件并重载.
    write_schema(&schema_a, &other);
    app.sessions
        .get_mut("s")
        .unwrap()
        .reload_schema_from_disk(Lang::Zh)
        .expect("重载应成功");
    app.handle_schema_reload("s");

    assert!(
        app.watcher.is_watching(&shared_canonical),
        "t 还指着 shared.json,它的监听不该被 s 的重载摘掉"
    );
    assert!(app.watcher.is_watching(&other));
}

/// 关掉一份 session 不能把另一份共享同一个 output 文件的监听一起摘掉.
///
/// `close_session` 原本无条件 `unwatch(output_path)`,而 watcher 注册表按路径记 ——
/// 两份 schema 写同一个配置文件是合法的,被关掉的那份一走,另一份的外部改动
/// 就只剩 5s mtime 兜底.
#[test]
fn closing_one_session_keeps_another_watching_the_shared_output() {
    let dir = tempfile::tempdir().unwrap();
    let shared = dir.path().join("shared.json");
    let schema_a = dir.path().join("a.json");
    let schema_b = dir.path().join("b.json");
    write_schema(&schema_a, &shared);
    write_schema(&schema_b, &shared);

    let mut app = app_for(&schema_a);
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![
            ManifestEntry {
                id: "s".into(),
                name: "S".into(),
                path: schema_a.clone(),
            },
            ManifestEntry {
                id: "t".into(),
                name: "T".into(),
                path: schema_b.clone(),
            },
        ],
        ..manifest_with(&schema_a)
    };
    app.ensure_session("t").unwrap();
    let shared_canonical = configen::watcher::canonicalize_path(&shared);
    assert!(app.watcher.is_watching(&shared_canonical));

    app.close_session("s");

    assert!(app.sessions.contains_key("t"));
    assert!(
        app.watcher.is_watching(&shared_canonical),
        "t 还指着这个文件,关掉 s 不该把它的监听一起摘掉"
    );
}

/// 两份 session 写同一个 output 文件时,外部改动要**两个**都收到.
///
/// `process_watcher_event` 原先 `find_map` 只挑一个 session,挑中哪个取决于 HashMap
/// 迭代顺序 —— 另一个 tab 上的值永远是旧的,下一次在它里面保存就把外部改动盖回去.
#[test]
fn an_external_change_to_a_shared_output_reaches_every_session() {
    let dir = tempfile::tempdir().unwrap();
    let shared = dir.path().join("shared.json");
    let schema_a = dir.path().join("a.json");
    let schema_b = dir.path().join("b.json");
    write_schema(&schema_a, &shared);
    write_schema(&schema_b, &shared);
    std::fs::write(&shared, r#"{"x":true}"#).unwrap();

    let mut app = app_for(&schema_a);
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![
            ManifestEntry {
                id: "s".into(),
                name: "S".into(),
                path: schema_a.clone(),
            },
            ManifestEntry {
                id: "t".into(),
                name: "T".into(),
                path: schema_b.clone(),
            },
        ],
        ..manifest_with(&schema_a)
    };
    app.ensure_session("t").unwrap();
    for (_, s) in app.sessions.iter_mut() {
        s.last_write = std::time::Instant::now() - Duration::from_secs(60);
    }

    std::fs::write(&shared, r#"{"x":false}"#).unwrap();
    app.process_watcher_event(&configen::watcher::WatcherEvent::OutputChanged(
        shared.clone(),
    ));

    for id in ["s", "t"] {
        assert_eq!(
            app.sessions[id].state.get("x"),
            Some(&serde_json::json!(false)),
            "{id} 没收到共享 output 的外部改动"
        );
    }
}

/// 首次注册失败后,把目录 / 文件建出来,下一次 activate 必须重新注册.
///
/// `notify` 对不存在的路径(以及不存在的父目录)会拒绝;首次运行先
/// `register_session_watchers` 后 `first_flush` 正好踩到.旧实现把"意图"记成
/// "已完成"(`watched_output` 无条件赋值),之后每次 activate 都因
/// `previous == desired` 短路 —— on_change 整个进程生命周期退化成 5s 兜底,
/// `is_watching` 还返回 true,诊断时看不出来.
#[test]
fn output_watch_is_retried_after_the_directory_appears() {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    let nested = dir.path().join("missing").join("deep");
    let out = nested.join("out.json");
    write_schema(&schema_path, &out);

    let mut app = app_for(&schema_path);
    app.register_session_watchers("s");
    assert!(
        !app.watcher.is_registered(&out),
        "前提:父目录不存在时注册应失败"
    );

    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(&out, "{}").unwrap();
    let canonical = out.canonicalize().unwrap();

    app.register_session_watchers("s");
    assert!(
        app.watcher.is_registered(&out),
        "目录建好后重试必须真的注册上"
    );
    assert!(
        write_until_output_changed(&mut app, &canonical, r#"{"x":1}"#, Duration::from_secs(2)),
        "重试注册后应能收到 OutputChanged"
    );
}
