//! schema **源文件**的 lint 结果要落到 session 上,供状态栏指示器消费.
//!
//! 背景:那 6 类软警告(键名拼错 / 顶层键拼错 / 表段内键名拼错 / `window.position`
//! 预设名 / `output.reload_policy` 认不得 / group 误用 item 字段)每次解析都在跑,
//! 但结果只走一行 `info!` 到 stderr —— 而双击 `.app` 的用户的 stderr 进 Console.app
//! 或直接丢弃,等于没有.这些测试钉住"结果确实被带到了 session 上".
//!
//! **为什么走真线程**:`SchemaReloadResult` 是可以直接注入的,但注入式测试测不到
//! "线程里到底有没有算这个字段" —— 那正是本功能唯一会出错的地方.所以这里驱动
//! 真实的 `check_schema_reload_all_sessions`(spawn) + `poll_schema_reload_results`
//! (消化),只把 mtime 节流窗口戳到过去,好让它立刻触发.

use std::path::Path;
use std::time::{Duration, Instant};

use configen::app::{ConfigApp, LEGACY_SCHEMA_ID};
use configen::i18n::Lang;
use configen::io::SchemaSource;

/// 一份能**正常解析**、但里面写着 `lable`(拼错的 `label`)的 TOML schema.
///
/// 关键就在于它能解析成功:serde 对认不得的键一律默默忽略,所以这不是"文件坏了",
/// 而是"某一项少了你写的东西" —— 恰恰是最难自查的一类.
const TYPO_SCHEMA: &str = "\
[[configs]]
key = \"a\"
label = \"A\"
type = \"string\"
default = \"x\"
lable = \"typo\"
";

/// 同上一份,但拼写正确 —— 用来钉"干净的文件不能报东西".
const CLEAN_SCHEMA: &str = "\
[[configs]]
key = \"a\"
label = \"A\"
type = \"string\"
default = \"x\"
";

/// 建一个 legacy session、把它的 schema 源指向 `path`,并戳开 mtime 节流窗口.
///
/// `schema_mtime` 置 `None`:它天然不等于「磁盘上当前的 mtime」,于是 mtime 比对
/// 必定判定为"变了".这比改文件再等 mtime 精度更可靠(有些 FS 的 mtime 精度是秒,
/// 同秒内的两次写会拿到相同值).
fn app_pointed_at(path: &Path) -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    let id = LEGACY_SCHEMA_ID.to_string();
    let s = app.sessions.get_mut(&id).expect("应有默认 session");
    s.source = SchemaSource::File(path.to_path_buf());
    s.schema_mtime = None;
    // 节流 5s:`check_schema_reload_all_sessions` 一上来就早返回.
    app.last_global_schema_check = Instant::now() - Duration::from_secs(10);
    app
}

/// 驱动一次真实的「spawn 后台重载 → poll 消化」,返回是否在超时前完成.
///
/// 轮询而不是 `join`:那条线程的句柄不对外暴露(设计如此,UI 线程只在帧里 poll).
fn drive_one_reload(app: &mut ConfigApp) -> bool {
    let id = LEGACY_SCHEMA_ID.to_string();
    app.check_schema_reload_all_sessions();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if !app.sessions[&id].schema_reload_in_progress {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
        app.poll_schema_reload_results();
    }
    false
}

/// 热重载把 lint 报告带回了 session —— 这是本功能的**主路径**.
///
/// 走真线程,所以它同时覆盖了"线程里算没算"和"poll 时写没写回"两件事.
/// 只断言 `Some(_)` 是不够的:那对"算了但没写回"的实现也成立,
/// 所以这里断言的是**报告里真的有那条拼错**.
#[test]
fn hot_reload_carries_the_lint_report_to_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.toml");
    std::fs::write(&path, TYPO_SCHEMA).unwrap();

    let mut app = app_pointed_at(&path);
    assert!(drive_one_reload(&mut app), "后台重载没在超时前完成");

    let lint = app.sessions[&LEGACY_SCHEMA_ID.to_string()]
        .lint
        .as_ref()
        .expect("热重载后 session 上该有一份 lint 报告");
    assert!(
        lint.errors.iter().any(|e| e.contains("lable")),
        "拼错的 `lable` 没被带回来:{:?}",
        lint.errors
    );
}

/// 干净的文件也要留下报告 —— 只是内容为空.
///
/// 这条与 [`a_builtin_session_has_no_lint_report`] 配对才有意义:
/// `None` 与 `Some(空)` 是**两件事** —— 前者是"没有可查的源文件",
/// 后者是"查了,没问题".状态栏指示器靠这个区分"不说"和"说没事".
/// 混成一个的话,内置 schema 会看起来像"刚查过且干净".
#[test]
fn a_clean_schema_reload_still_stores_an_empty_report() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.toml");
    std::fs::write(&path, CLEAN_SCHEMA).unwrap();

    let mut app = app_pointed_at(&path);
    assert!(drive_one_reload(&mut app), "后台重载没在超时前完成");

    let lint = app.sessions[&LEGACY_SCHEMA_ID.to_string()]
        .lint
        .as_ref()
        .expect("查过了就该有报告,哪怕是空的");
    assert!(
        lint.errors.is_empty() && lint.warnings.is_empty(),
        "干净的文件报了东西:{:?} {:?}",
        lint.errors,
        lint.warnings
    );
}

/// 内置 schema 没有源文件可查 —— 报告是 `None`,不是空报告.
#[test]
fn a_builtin_session_has_no_lint_report() {
    let app = ConfigApp::new_for_test();
    assert!(
        app.sessions[&LEGACY_SCHEMA_ID.to_string()].lint.is_none(),
        "启动默认是内置 schema,没有源文件可查"
    );
}

/// 报告与 `schema` 同时换代:第二次重载覆盖第一次的结果.
///
/// 两头都断言 —— 只断言"新报告在"的话,一个从不覆盖旧值的实现也会绿.
#[test]
fn a_second_reload_replaces_the_stored_report() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.toml");

    std::fs::write(&path, TYPO_SCHEMA).unwrap();
    let mut app = app_pointed_at(&path);
    assert!(drive_one_reload(&mut app), "第一次重载没完成");
    let first = app.sessions[&LEGACY_SCHEMA_ID.to_string()]
        .lint
        .clone()
        .expect("第一次该有报告");
    assert!(
        first.errors.iter().any(|e| e.contains("lable")),
        "{first:?}"
    );

    // 把文件改干净,再戳开节流窗口重载一次.
    std::fs::write(&path, CLEAN_SCHEMA).unwrap();
    app.last_global_schema_check = Instant::now() - Duration::from_secs(10);
    app.sessions
        .get_mut(&LEGACY_SCHEMA_ID.to_string())
        .unwrap()
        .schema_mtime = None;
    assert!(drive_one_reload(&mut app), "第二次重载没完成");

    let second = app.sessions[&LEGACY_SCHEMA_ID.to_string()]
        .lint
        .clone()
        .expect("第二次该有报告");
    assert!(
        second.errors.is_empty(),
        "拼写改对了,旧报告却还在:{second:?}"
    );
}

/// 启动 / 懒加载 tab 那条**同步**路径也要留下报告.
///
/// 它走 `from_manifest_entry`(manifest 里每个 tab 的入口),不是热重载那条线程.
/// 后果很实际:manifest 模式下打开一个 tab,指示器得当场就是对的,而不是等
/// 5s 后的某次 mtime 轮询才补上.
#[test]
fn loading_a_manifest_entry_stores_a_lint_report() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.toml");
    std::fs::write(&path, TYPO_SCHEMA).unwrap();

    let entry = configen::schema::ManifestEntry {
        id: "a".to_string(),
        name: "A".to_string(),
        path,
    };
    let (session, _warn) =
        configen::app::SchemaSession::from_manifest_entry(&entry, None, Lang::Zh);

    let lint = session.lint.as_ref().expect("加载后该有报告");
    assert!(
        lint.errors.iter().any(|e| e.contains("lable")),
        "拼错的 `lable` 没被带回来:{:?}",
        lint.errors
    );
}

/// 手点 `File → 重载 schema`(同步路径)时报告也要跟着换代.
///
/// 这条与 [`a_second_reload_replaces_the_stored_report`] 是**两条不同的实现**
/// (一个走 `reload_schema_from_disk`,一个走后台线程),各测各的 —— 只测一条的话
/// 另一条漏接线不会有人发现.
#[test]
fn manual_reload_replaces_the_stored_report() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.toml");
    std::fs::write(&path, TYPO_SCHEMA).unwrap();

    let entry = configen::schema::ManifestEntry {
        id: "a".to_string(),
        name: "A".to_string(),
        path: path.clone(),
    };
    let (mut session, _warn) =
        configen::app::SchemaSession::from_manifest_entry(&entry, None, Lang::Zh);
    assert!(
        session
            .lint
            .as_ref()
            .is_some_and(|l| l.errors.iter().any(|e| e.contains("lable"))),
        "起点该是脏的:{:?}",
        session.lint
    );

    std::fs::write(&path, CLEAN_SCHEMA).unwrap();
    session
        .reload_schema_from_disk(Lang::Zh)
        .expect("重载该成功");

    let lint = session.lint.as_ref().expect("重载后该有报告");
    assert!(lint.errors.is_empty(), "拼写改对了,旧报告却还在:{lint:?}");
}
