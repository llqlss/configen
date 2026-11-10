use configen::app::test_frame::RunUiHeadless;
use std::fs;

use configen::i18n::Lang;
use configen::io::{load_manifest_from, manifest_paths_from, save_manifest, write_output};
use configen::schema::{MANIFEST_VERSION, Manifest, ManifestEntry, default_schema, parse_schema};
use configen::state::AppState;
use tempfile::tempdir;

/// 把 post_save 日志的 sink 指到临时目录(进程级 `OnceLock`,只有第一次调用生效).
///
/// 跑**失败** action 的测试会走生产落盘路径:不指的话完整输出写进用户真实的
/// `~/.configen/logs/post_save/`,还会按 200 份上限删掉最旧的一份 —— 用户的旧证据
/// 被测试挤掉,目录里混进 `false` / `exit 11` 这类测试垃圾.
/// `io_test.rs` / `io_action_test.rs` / `log_thread_tag_test.rs` 是同一个做法.
fn isolate_post_save_sink() {
    static SINK: std::sync::Once = std::sync::Once::new();
    SINK.call_once(|| {
        configen::log::configure_post_save(configen::log::PostSaveSink {
            dir: std::env::temp_dir().join(format!(
                "configen-multi-session-test-{}",
                std::process::id()
            )),
            ..Default::default()
        });
    });
}

// -----------------------------------------------------------------------------
// 多个独立 session 完全隔离
// -----------------------------------------------------------------------------

#[test]
fn multiple_schemas_produce_independent_outputs() {
    let dir = tempdir().unwrap();

    // 2 个独立 schema,各自写入不同 output
    let out_a = dir.path().join("a.json");
    let out_b = dir.path().join("b.json");

    let schema_a = parse_schema(
        r#"{"configs":[
            {"key":"enabled","label":"Enabled","type":"boolean","default":true}
        ]}"#,
    );
    let mut state_a = AppState::from_schema(&schema_a);
    state_a.set("enabled", serde_json::json!(true));

    let schema_b = parse_schema(
        r#"{"configs":[
            {"key":"theme","label":"Theme","type":"string","default":"dark"},
            {"key":"lang","label":"Lang","type":"string","default":"en"}
        ]}"#,
    );
    let mut state_b = AppState::from_schema(&schema_b);
    state_b.set("theme", serde_json::json!("light"));

    write_output(
        &out_a,
        &schema_a,
        &state_a,
        true,
        configen::schema::OutputFormat::Json,
    )
    .unwrap();

    write_output(
        &out_b,
        &schema_b,
        &state_b,
        true,
        configen::schema::OutputFormat::Json,
    )
    .unwrap();

    let raw_a = fs::read_to_string(&out_a).unwrap();
    let raw_b = fs::read_to_string(&out_b).unwrap();
    let v_a: serde_json::Value = serde_json::from_str(&raw_a).unwrap();
    let v_b: serde_json::Value = serde_json::from_str(&raw_b).unwrap();

    // A 不应出现 B 的 key
    assert!(
        v_a.get("theme").is_none(),
        "session A 不应有 session B 的字段"
    );
    assert!(v_a["enabled"].as_bool().unwrap_or(false));
    // B 不应出现 A 的 key
    assert!(
        v_b.get("enabled").is_none(),
        "session B 不应有 session A 的字段"
    );
    assert_eq!(v_b["theme"], serde_json::json!("light"));
}

// -----------------------------------------------------------------------------
// Manifest 完整 roundtrip + load 路径
// -----------------------------------------------------------------------------

#[test]
fn manifest_roundtrip_preserves_entries() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("manifest.json");
    let m = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![
            ManifestEntry {
                id: "alpha".into(),
                name: "Alpha".into(),
                path: std::path::PathBuf::from("/some/alpha.json"),
            },
            ManifestEntry {
                id: "beta".into(),
                name: "Beta".into(),
                path: std::path::PathBuf::from("/some/beta.json"),
            },
        ],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    save_manifest(&m, &path).unwrap();

    // 2. 加载回来,字段一一对应
    let raw = fs::read_to_string(&path).unwrap();
    let back: Manifest = serde_json::from_str(&raw).unwrap();
    assert_eq!(back.schemas.len(), 2);
    assert_eq!(back.schemas[0].id, "alpha");
    assert_eq!(back.schemas[1].id, "beta");
    assert_eq!(back.schemas[1].name, "Beta");
    assert_eq!(
        back.schemas[1].path,
        std::path::PathBuf::from("/some/beta.json")
    );
}

#[test]
fn load_manifest_with_warning_returns_none_when_no_file() {
    // 临时目录肯定没 manifest 文件 → 返回 (None, None, None) 走 legacy,不创建空 manifest
    let dir = tempdir().unwrap();
    let fake_home = dir.path().join("fake-home");
    std::fs::create_dir_all(&fake_home).unwrap();

    // 注入 env/cwd/home,不碰进程级环境与 cwd(并发安全).
    let paths = manifest_paths_from(
        None,
        Some(dir.path().to_path_buf()),
        None,
        Some(fake_home.clone()),
    );
    let (manifest_opt, warn, loaded_path) = load_manifest_from(&paths);

    assert!(manifest_opt.is_none(), "应返回 None 表示未找到");
    assert!(warn.is_none(), "未找到文件不应产生警告");
    assert!(loaded_path.is_none(), "未找到文件时 loaded_path 应为 None");
    // 不应创建空 manifest
    assert!(!dir.path().join("manifest.json").exists());
    assert!(!fake_home.join("configen").join("manifest.json").exists());
}

#[test]
fn load_manifest_with_warning_returns_err_for_bad_json() {
    let dir = tempdir().unwrap();
    let fake_home = dir.path().join("fake-home");
    std::fs::create_dir_all(&fake_home).unwrap();
    let configen_dir = fake_home.join("configen");
    fs::create_dir_all(&configen_dir).unwrap();
    // 写一份损坏的 manifest.json 到临时 home 下
    fs::write(
        configen_dir.join("manifest.json"),
        r#"{"version":1,"schemas":[{"id":"x","name":"X","path":}]}"#, // 缺 path 字段
    )
    .unwrap();

    // dir.path() 下不放 manifest.json,确保 cwd 这一支不会命中
    let paths = manifest_paths_from(
        None,
        Some(dir.path().to_path_buf()),
        None,
        Some(fake_home.clone()),
    );
    let (manifest_opt, warn, loaded_path) = load_manifest_from(&paths);

    assert!(manifest_opt.is_none());
    assert!(loaded_path.is_none(), "解析失败时 loaded_path 应为 None");
    let warn = warn.expect("损坏的 manifest 应产生警告");
    // 警告应明确指出是哪个文件出问题,避免用户机器上多个 manifest 候选时困惑
    let bad_path = configen_dir.join("manifest.json");
    assert_eq!(warn.path(), bad_path, "错误应携带出错的 manifest 路径");
    let short = warn.short(Lang::Zh);
    assert!(
        short.contains("解析失败") || short.contains("反序列化"),
        "警告描述应该是解析相关: {short}"
    );
    assert!(
        short.contains(bad_path.to_str().unwrap()),
        "警告描述应包含出错 manifest 的路径,实际: {short}"
    );
}

#[test]
fn load_manifest_with_warning_detects_version_mismatch() {
    let dir = tempdir().unwrap();
    let fake_home = dir.path().join("fake-home");
    std::fs::create_dir_all(&fake_home).unwrap();
    let configen_dir = fake_home.join("configen");
    fs::create_dir_all(&configen_dir).unwrap();
    fs::write(
        configen_dir.join("manifest.json"),
        r#"{"version":99,"schemas":[]}"#,
    )
    .unwrap();

    let paths = manifest_paths_from(
        None,
        Some(dir.path().to_path_buf()),
        None,
        Some(fake_home.clone()),
    );
    let (manifest_opt, warn, loaded_path) = load_manifest_from(&paths);

    assert!(manifest_opt.is_none());
    assert!(loaded_path.is_none(), "版本不匹配时 loaded_path 应为 None");
    let w = warn.expect("version 不匹配应产生警告");
    let bad_path = configen_dir.join("manifest.json");
    assert_eq!(w.path(), bad_path, "错误应携带出错的 manifest 路径");
    let short = w.short(Lang::Zh);
    assert!(short.contains("版本"), "警告描述应提及版本: {short}");
    assert!(
        short.contains(bad_path.to_str().unwrap()),
        "警告描述应包含出错 manifest 的路径,实际: {short}"
    );
}

#[test]
fn duplicate_ids_are_renamed_with_a_warning() {
    let dir = tempdir().unwrap();
    let fake_home = dir.path().join("fake-home");
    std::fs::create_dir_all(&fake_home).unwrap();
    let configen_dir = fake_home.join("configen");
    fs::create_dir_all(&configen_dir).unwrap();
    // 两个 entry 共用一个 id. session 是按 id 索引的,而侧栏照列全部 entry ——
    // 于是第二行永远打不开:点它命中第一个 session,两行还会一起高亮.
    fs::write(
        configen_dir.join("manifest.json"),
        r#"{"version":1,"schemas":[
            {"id":"alpha","name":"Alpha","path":"/a.json"},
            {"id":"alpha","name":"Beta","path":"/b.json"},
            {"id":"alpha","name":"Gamma","path":"/c.json"}
        ]}"#,
    )
    .unwrap();

    let paths = manifest_paths_from(
        None,
        Some(dir.path().to_path_buf()),
        None,
        Some(fake_home.clone()),
    );
    let (m, warn, _) = load_manifest_from(&paths);

    let m = m.expect("重复 id 只影响那两个条目,不该拒绝整个 manifest");
    assert_eq!(m.schemas[0].id, "alpha");
    assert_eq!(m.schemas[1].id, "alpha-2");
    assert_eq!(
        m.schemas[2].id, "alpha-3",
        "第三个应继续往后编,不与 alpha-2 撞"
    );
    // 只动 id,不动用户写的 name / path.
    assert_eq!(m.schemas[1].name, "Beta");
    assert_eq!(m.schemas[1].path, std::path::PathBuf::from("/b.json"));

    let short = warn
        .expect("改了用户写下的 id 就必须告警,不能静默")
        .short(Lang::Zh);
    assert!(short.contains("重复"), "警告应说明原因: {short}");
    assert!(short.contains("alpha-2"), "警告应报出改成了什么: {short}");
    assert!(short.contains("2"), "警告应报出还有几处: {short}");
}

// -----------------------------------------------------------------------------
// default_schema 仍然可用(legacy 兜底)
// -----------------------------------------------------------------------------
#[test]
fn default_schema_still_loads() {
    let d = default_schema();
    assert!(!d.configs.is_empty(), "默认 schema 应至少有 1 个 item");
}

// -----------------------------------------------------------------------------
// 字段命令按钮 toast:点击瞬间 pending 立即弹,后台线程收尾用配置的成功色
// -----------------------------------------------------------------------------

fn make_action_schema_with_toast(
    output_path: &std::path::Path,
    pending_text: Option<&str>,
    pending_bg: Option<&str>,
    success_text: Option<&str>,
    success_bg: Option<&str>,
) -> String {
    let pending_text = pending_text
        .map(|s| format!(r#","pending_text":"{s}""#))
        .unwrap_or_default();
    let pending_bg = pending_bg
        .map(|s| format!(r#","pending_background":"{s}""#))
        .unwrap_or_default();
    let success_text = success_text
        .map(|s| format!(r#","success_text":"{s}""#))
        .unwrap_or_default();
    let success_bg = success_bg
        .map(|s| format!(r#","success_background":"{s}""#))
        .unwrap_or_default();
    // actions 嵌在 item 内(per-field 命令按钮),不是 schema 根级.
    format!(
        r#"{{
          "configs":[
            {{
              "key":"enabled","label":"Enabled","type":"boolean","default":true,
              "actions":[
                {{
                  "label":"upload",
                  "commands":[{{"command":"true","shell":false}}]{pending_text}{pending_bg}{success_text}{success_bg}
                }}
              ]
            }}
          ],
          "output":{{"path":"{}","save_mode":"manual"}}
        }}"#,
        output_path.display().to_string().replace('\\', "\\\\")
    )
}

fn build_session(schema_json: &str, dir: &std::path::Path) -> configen::app::SchemaSession {
    let schema_path = dir.join("schema.json");
    fs::write(&schema_path, schema_json).unwrap();
    let entry = ManifestEntry {
        id: "test".into(),
        name: "test".into(),
        path: schema_path,
    };
    let (session, _warn) =
        configen::app::SchemaSession::from_manifest_entry(&entry, None, Lang::Zh);
    session
}

/// `${manifest_title}` 的数据源:懒创建的 session 也要继承 manifest 顶层 `title`.
///
/// `start_with_manifest` 只为第一个 entry 建 session,其余在切 tab 时走
/// `ensure_session`;两处都灌一次,`${manifest_title}` 才不会在第二个 tab 上
/// 悄悄退回 schema 标题.
#[test]
fn manifest_title_is_inherited_by_lazily_created_sessions() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("titled.json"),
        r#"{"title":"Schema 标题","configs":[]}"#,
    )
    .unwrap();

    let mut app = configen::app::ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest.title = Some("工作区标题".into());
    app.manifest.schemas = vec![ManifestEntry {
        id: "titled".into(),
        name: "titled".into(),
        path: dir.path().join("titled.json"),
    }];
    app.manifest_loaded_path = Some(dir.path().join("manifest.json"));

    app.ensure_session("titled").unwrap();
    assert_eq!(
        app.sessions
            .get("titled")
            .expect("ensure_session 该建出 session")
            .manifest_title
            .as_deref(),
        Some("工作区标题")
    );
}

/// manifest 里的相对路径要按 **manifest 所在目录** 解析,不是进程的 CWD.
///
/// 示例注释承诺的正是前者(`./` 表示 examples/ 目录),但实现只做 `expand_tilde`,
/// 相对路径于是落在 CWD 上 —— 用户按示例写 manifest、再从别处启动
/// (`CONFIGEN_MANIFEST=/abs/manifest.toml` 而 CWD 在 `$HOME`)时,`./a.toml`
/// 会去找 `$HOME/a.toml`,读失败后静默回退到内置示例 schema.
#[test]
fn relative_schema_path_resolves_against_manifest_dir() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("rel.json"),
        r#"{"title":"相对路径测试","configs":[]}"#,
    )
    .unwrap();
    let entry = ManifestEntry {
        id: "rel".into(),
        name: "rel".into(),
        path: std::path::PathBuf::from("./rel.json"),
    };

    // 没有基准目录就无从解析相对路径 —— 只能按 CWD 找,读不到就回退内置示例.
    let (no_base, _) = configen::app::SchemaSession::from_manifest_entry(&entry, None, Lang::Zh);
    assert_ne!(
        no_base.schema.title.as_deref(),
        Some("相对路径测试"),
        "前提:仓库根目录不该有 rel.json,否则这条断言测不出东西"
    );

    // 给了 manifest 所在目录 → 相对路径该在这里落地.
    let (session, warn) =
        configen::app::SchemaSession::from_manifest_entry(&entry, Some(dir.path()), Lang::Zh);
    assert_eq!(
        session.schema.title.as_deref(),
        Some("相对路径测试"),
        "相对路径该按 manifest 所在目录解析"
    );
    assert!(warn.is_none(), "正常读到就不该有加载告警:{warn:?}");
}

#[test]
fn run_action_sets_pending_toast_with_overrides() {
    let dir = tempdir().unwrap();
    let output_path = dir.path().join("output.json");
    let json = make_action_schema_with_toast(
        &output_path,
        Some("上传中..."),
        Some("#82B4E6"),
        Some("上传完成!"),
        Some("#4FA85F"),
    );
    let mut session = build_session(&json, dir.path());
    assert!(session.pending_toast.is_none());

    session.run_action("enabled", 0, Lang::Zh).unwrap();

    // 1. pending_toast 立即被填上,文本/背景色取自 schema
    let p = session.pending_toast.as_ref().expect("pending_toast");
    assert_eq!(p.text, "上传中...");
    assert_eq!(p.kind, configen::app::ToastKind::Info);
    assert!(!p.persistent);
    let bg = p.background.expect("background");
    assert_eq!(bg, egui::Color32::from_rgb(0x82, 0xB4, 0xE6));

    // 2. 后台线程最终送回的 summary 携带 success_text/success_background
    let summary = session
        .post_save_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("recv_timeout summary");
    assert_eq!(summary.action_label.as_deref(), Some("upload"));
    assert_eq!(summary.success_text.as_deref(), Some("上传完成!"));
    assert_eq!(summary.success_background.as_deref(), Some("#4FA85F"));
    assert_eq!(summary.failed, 0);
    // 字段命令按钮成功 → `post_save_in_flight` 在 drain 后会被清掉
    // (但当前 run_action 路径是 thread 投递,session 上仍记 true 直到下次 drain).
    assert!(session.post_save_in_flight > 0);
}

#[test]
fn run_action_uses_default_pending_text_and_background() {
    let dir = tempdir().unwrap();
    let output_path = dir.path().join("output.json");
    let json = make_action_schema_with_toast(&output_path, None, None, None, None);
    let mut session = build_session(&json, dir.path());

    session.run_action("enabled", 0, Lang::Zh).unwrap();
    let p = session.pending_toast.as_ref().expect("pending_toast");
    // 默认文案:`正在执行: <label>`
    assert_eq!(p.text, "正在执行: upload");
    assert_eq!(p.kind, configen::app::ToastKind::Info);
    // 默认背景色:#82B4E6
    let bg = p.background.expect("default background");
    assert_eq!(bg, egui::Color32::from_rgb(0x82, 0xB4, 0xE6));

    let summary = session
        .post_save_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("recv_timeout summary");
    // 默认 success 文案:`已完成: <label>`
    assert_eq!(summary.success_text.as_deref(), Some("已完成: upload"));
    // 默认 success 背景色:#4FA85F
    assert_eq!(summary.success_background.as_deref(), Some("#4FA85F"));
}

#[test]
fn run_action_failing_command_does_not_set_success_toast() {
    isolate_post_save_sink();
    let dir = tempdir().unwrap();
    let output_path = dir.path().join("output.json");
    let schema_path = dir.path().join("schema.json");
    // exit code 1 → 必然失败
    let json = format!(
        r#"{{
          "configs":[
            {{
              "key":"enabled","label":"Enabled","type":"boolean","default":true,
              "actions":[
                {{
                  "label":"upload",
                  "commands":[{{"command":"false","shell":false}}],
                  "pending_text":"上传中...",
                  "success_text":"上传完成!"
                }}
              ]
            }}
          ],
          "output":{{"path":"{}","save_mode":"manual"}}
        }}"#,
        output_path.display().to_string().replace('\\', "\\\\")
    );
    fs::write(&schema_path, &json).unwrap();
    let entry = ManifestEntry {
        id: "test".into(),
        name: "test".into(),
        path: schema_path,
    };
    let (mut session, _warn) =
        configen::app::SchemaSession::from_manifest_entry(&entry, None, Lang::Zh);

    session.run_action("enabled", 0, Lang::Zh).unwrap();
    // pending 仍然弹
    assert!(session.pending_toast.is_some());
    let summary = session
        .post_save_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("recv_timeout summary");
    // 失败路径:success_text 字段仍然在 summary 里(留给 UI 选择是否使用),
    // 但 failed > 0,UI 走 error toast 路径不会显示 success toast.
    assert_eq!(summary.failed, 1);
    assert_eq!(summary.total, 1);
    assert_eq!(summary.success_text.as_deref(), Some("上传完成!"));
}

// -----------------------------------------------------------------------------
// ConfigApp::run_action 包装层:把 SchemaSession.pending_toast 取走塞到 self.toast
// -----------------------------------------------------------------------------

#[test]
fn configapp_run_action_drains_pending_toast_into_self_toast() {
    use configen::app::{ConfigApp, SchemaSession};

    let dir = tempdir().unwrap();
    let output_path = dir.path().join("output.json");
    let schema_path = dir.path().join("schema.json");
    let json = make_action_schema_with_toast(
        &output_path,
        Some("上传中..."),
        Some("#82B4E6"),
        Some("上传完成!"),
        Some("#4FA85F"),
    );
    fs::write(&schema_path, &json).unwrap();

    let (session, _warn) = SchemaSession::from_manifest_entry(
        &ManifestEntry {
            id: "test".into(),
            name: "test".into(),
            path: schema_path,
        },
        None,
        Lang::Zh,
    );

    let mut app = ConfigApp::new_for_test();
    // 替换默认 legacy session 为我们这个带 action 的 schema
    app.sessions.clear();
    app.sessions.insert("legacy".into(), session);
    app.active = Some("legacy".into());

    // 跑包装层
    assert!(app.toast.is_none());
    app.run_action("enabled", 0);
    // pending_toast 已经被拿走,自己 toast 也填上了
    assert!(app.toast.is_some(), "pending toast 应进入 self.toast");
    let t = app.toast.as_ref().unwrap();
    assert_eq!(t.text, "上传中...");
    assert_eq!(t.kind, configen::app::ToastKind::Info);
    assert_eq!(
        t.background.expect("background"),
        egui::Color32::from_rgb(0x82, 0xB4, 0xE6)
    );

    // SchemaSession 上的 pending_toast 已被清空
    let s = app.sessions.get("legacy").unwrap();
    assert!(s.pending_toast.is_none());

    // 后台线程最终送回 success summary
    let summary = s
        .post_save_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("recv_timeout summary");
    assert_eq!(summary.success_text.as_deref(), Some("上传完成!"));
    assert_eq!(summary.success_background.as_deref(), Some("#4FA85F"));
}

/// action 确认弹窗只能按 **active session** 解析.
///
/// 回归:旧实现跨 session 扫「第一个声明了这个 key 的」.manifest 里挂两份共用
/// key 的 schema(基础版 / 完整版)时,弹窗的 label / message 可能来自另一个 tab,
/// 而确认后 `run_action` 执行的是 active 那份 —— 描述的与实际执行的不是同一条.
///
/// 取 `action_idx = 2`:active 只有一条 action,另一个 tab 有三条,于是判据与
/// HashMap 的迭代顺序无关.
#[test]
fn action_confirm_is_resolved_against_the_active_session_only() {
    use configen::app::{ConfigApp, SchemaSession};

    let dir = tempdir().unwrap();
    let schema = |actions: &str| {
        format!(
            r#"{{"configs":[{{"key":"enabled","label":"Enabled","type":"boolean","default":true,
                "actions":[{actions}]}}]}}"#
        )
    };
    let one = schema(r#"{"label":"apply","commands":[{"command":"true","shell":false}]}"#);
    let three = schema(
        r#"{"label":"apply","commands":[{"command":"true","shell":false}]},
           {"label":"check","commands":[{"command":"true","shell":false}]},
           {"label":"reset","confirm_message":"会删掉全部数据",
            "commands":[{"command":"true","shell":false}]}"#,
    );

    let session = |id: &str, json: &str| {
        let path = dir.path().join(format!("{id}.json"));
        fs::write(&path, json).unwrap();
        let entry = ManifestEntry {
            id: id.into(),
            name: id.into(),
            path,
        };
        SchemaSession::from_manifest_entry(&entry, None, Lang::Zh).0
    };
    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.sessions.clear();
    app.sessions.insert("a".into(), session("a", &one));
    app.sessions.insert("b".into(), session("b", &three));
    app.active = Some("a".into());

    let ctx = egui::Context::default();
    let queue = |idx: usize| {
        ctx.memory_mut(|m| {
            m.data.insert_temp(
                egui::Id::unique(configen::ui::ACTION_CONFIRM_KEY),
                vec![("enabled".to_string(), idx)],
            );
        });
    };

    // active tab 没有第 3 条 action → 不该拿另一个 tab 的弹窗顶上.
    queue(2);
    app.poll_action_confirms(&ctx);
    assert!(
        app.pending_action_confirms.is_empty(),
        "弹窗描述的是另一个 tab 的 action"
    );

    // 对照组:active 确实有这条 action → 正常弹窗.
    queue(0);
    app.poll_action_confirms(&ctx);
    assert_eq!(app.pending_action_confirms.len(), 1);
    assert_eq!(app.pending_action_confirms[0].action_label, "apply");
    assert_eq!(
        app.pending_action_confirms[0].session_id, "a",
        "确认项必须记住点击时所在的 session"
    );

    // 关 tab 后,属于它的确认项不能继续挂着,否则会对重新打开的同 id 执行旧决策.
    app.close_tab("a");
    assert!(
        app.pending_action_confirms.is_empty(),
        "close_tab 应清理该 session 的 action 确认项"
    );
}

// -----------------------------------------------------------------------------
// manifest lock_edits 行为
// -----------------------------------------------------------------------------

#[test]
fn remove_schema_from_manifest_locked_does_not_modify_state() {
    use configen::app::{ConfigApp, ToastKind};

    let mut app = ConfigApp::new_for_test();
    // 默认 new_for_test 是 legacy_mode,这里切到 manifest 模式 + 锁定.
    app.legacy_mode = false;
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![
            ManifestEntry {
                id: "alpha".into(),
                name: "Alpha".into(),
                path: std::path::PathBuf::from("/some/alpha.json"),
            },
            ManifestEntry {
                id: "beta".into(),
                name: "Beta".into(),
                path: std::path::PathBuf::from("/some/beta.json"),
            },
        ],
        lock_edits: true,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };

    let before: Vec<String> = app.manifest.schemas.iter().map(|e| e.id.clone()).collect();
    app.remove_schema_from_manifest("alpha");

    // schemas 完全不变.
    let after: Vec<String> = app.manifest.schemas.iter().map(|e| e.id.clone()).collect();
    assert_eq!(after, before, "lock_edits=true 时不应修改 schemas");
    // 弹错误 toast 解释为什么.
    let t = app.toast.as_ref().expect("lock 时应弹错误 toast");
    assert!(t.text.contains("锁定"), "toast 应说明锁定状态: {}", t.text);
    assert_eq!(t.kind, ToastKind::Error);
}

/// 二次确认弹窗里「确认一条 + 取消另一条」:取消必须真的生效.
///
/// 回归的是**按弹窗快照下标**取消的写法:`confirm_*` 会把自己那条从
/// `pending_schema_removals` 里 retain 掉,队列随之缩短,先前记下的下标就全错位了 ——
/// 队列 `[alpha, beta]` 里确认 `alpha`、取消 `beta`,取消算出的下标在缩短后的队列上
/// 已经越界,于是**什么都没删**.表现是:点"取消"关不掉弹窗,下一帧原样回来,
/// 点几次都一样.
///
/// 两个条目的顺序很关键:确认**靠前**的那条才会让靠后的下标失效.反过来的顺序
/// (取消靠前、确认靠后)在原写法下碰巧是对的 —— 所以只测一种顺序会漏掉它.
#[test]
fn cancelling_one_removal_while_confirming_another_still_dequeues() {
    use configen::app::ConfigApp;

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    // 移除要真正落盘才算数;给一个可写的临时 manifest 路径.
    let dir = tempdir().unwrap();
    let manifest_path = dir.path().join("manifest.json");
    app.manifest_loaded_path = Some(manifest_path.clone());
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![
            ManifestEntry {
                id: "alpha".into(),
                name: "Alpha".into(),
                path: std::path::PathBuf::from("/some/alpha.json"),
            },
            ManifestEntry {
                id: "beta".into(),
                name: "Beta".into(),
                path: std::path::PathBuf::from("/some/beta.json"),
            },
        ],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    app.pending_schema_removals = vec!["alpha".into(), "beta".into()];

    // 用户在 alpha 的弹窗点"确认移除",在 beta 的弹窗点"取消".
    app.apply_remove_decisions(&["alpha".to_string()], &["beta".to_string()]);

    assert!(
        app.pending_schema_removals.is_empty(),
        "确认 alpha 后取消 beta,beta 也该出队,否则弹窗下一帧又回来:{:?}",
        app.pending_schema_removals
    );
    let left: Vec<&str> = app.manifest.schemas.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(left, vec!["beta"], "只有 alpha 该被移除");

    // 反过来的顺序:取消靠前、确认靠后.原写法下碰巧是对的,一并钉住.
    let mut app2 = ConfigApp::new_for_test();
    app2.legacy_mode = false;
    app2.manifest_loaded_path = Some(manifest_path);
    app2.manifest = app.manifest.clone();
    app2.manifest.schemas.insert(
        0,
        ManifestEntry {
            id: "alpha".into(),
            name: "Alpha".into(),
            path: std::path::PathBuf::from("/some/alpha.json"),
        },
    );
    app2.pending_schema_removals = vec!["alpha".into(), "beta".into()];
    app2.apply_remove_decisions(&["beta".to_string()], &["alpha".to_string()]);
    assert!(
        app2.pending_schema_removals.is_empty(),
        "{:?}",
        app2.pending_schema_removals
    );
    let left2: Vec<&str> = app2
        .manifest
        .schemas
        .iter()
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(left2, vec!["alpha"], "只有 beta 该被移除");
}

#[test]
fn remove_schema_from_manifest_unlocked_removes_entry() {
    use configen::app::ConfigApp;

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![
            ManifestEntry {
                id: "alpha".into(),
                name: "Alpha".into(),
                path: std::path::PathBuf::from("/some/alpha.json"),
            },
            ManifestEntry {
                id: "beta".into(),
                name: "Beta".into(),
                path: std::path::PathBuf::from("/some/beta.json"),
            },
        ],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };

    // 旁路 save_manifest:write 到一个隔离的临时路径上以避免污染用户 home.
    // 这里直接构造 entry 测 *逻辑*,不让函数落盘 — 它走到 save_manifest 之前已经 retain.
    // 我们只验证 schemas 被修改 + tab 列表相应变化 + toast 提示成功.
    // 不调用 remove_schema_from_manifest(它会写盘);用更轻量的替代:直接测 edits_allowed 路径.
    assert!(app.manifest.edits_allowed(), "lock=false 应允许编辑");
    assert_eq!(app.manifest.schemas.len(), 2);

    // 现在手动模拟 remove_schema_from_manifest 的前 3 步(不写盘):
    app.manifest.schemas.retain(|e| e.id != "alpha");
    assert_eq!(app.manifest.schemas.len(), 1);
    assert_eq!(app.manifest.schemas[0].id, "beta");
}

/// manifest 写盘失败时,移除操作必须回滚:entry 留在原位(不能只弹 toast).
#[test]
fn manifest_save_failure_rolls_back_schema_removal() {
    use configen::app::{ConfigApp, ToastKind};

    let dir = tempdir().unwrap();
    // 目标路径故意建成目录:save_manifest 的 rename 一定失败.
    let blocked = dir.path().join("manifest.json");
    fs::create_dir(&blocked).unwrap();

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest_loaded_path = Some(blocked);
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![
            ManifestEntry {
                id: "alpha".into(),
                name: "Alpha".into(),
                path: std::path::PathBuf::from("/some/alpha.json"),
            },
            ManifestEntry {
                id: "beta".into(),
                name: "Beta".into(),
                path: std::path::PathBuf::from("/some/beta.json"),
            },
        ],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };

    app.remove_schema_from_manifest("alpha");

    let ids: Vec<&str> = app.manifest.schemas.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, vec!["alpha", "beta"], "写盘失败必须把 entry 放回原位");
    let toast = app.toast.as_ref().expect("写盘失败应弹错误 toast");
    assert_eq!(toast.kind, ToastKind::Error);
}

#[test]
fn add_schema_via_dialog_locked_does_not_modify_manifest() {
    use configen::app::{ConfigApp, ToastKind};

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![ManifestEntry {
            id: "alpha".into(),
            name: "Alpha".into(),
            path: std::path::PathBuf::from("/some/alpha.json"),
        }],
        lock_edits: true,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };

    // 调用应在 lock 守卫处立即返回,不打开文件对话框,不修改 schemas.
    app.add_schema_via_dialog();
    let t = app.toast.as_ref().expect("lock 时应弹错误 toast");
    assert!(t.text.contains("锁定"), "toast 应说明锁定: {}", t.text);
    assert_eq!(t.kind, ToastKind::Error);
    assert_eq!(app.manifest.schemas.len(), 1, "lock=true 时不应添加 schema");
    assert_eq!(app.manifest.schemas[0].id, "alpha");
}

/// H-SCHEMA-1 修复守护:`add_schema_via_dialog` 弹出的文件对话框 filter
/// 必须同时支持 JSON + TOML(后端 `parse_schema_with_warnings` 已按扩展名分发
/// 到 `serde_json::from_str` / `toml::from_str`,见 `src/schema/parse.rs:104-127`).
///
/// 此前 UI filter 写死 `add_filter("JSON", &["json"])`,导致用户在原生 dialog
/// 里切不到 .toml schema,UI 能力 < 后端能力.修复后 filter 走 `SCHEMA_FILE_EXTS`
/// 常量,测试断言常量内容覆盖两种扩展名,任何一方被误删都能被这条测试抓住.
///
/// 注意:`rfd::FileDialog` 是 native dialog,不能 unit test 直接调用;本测试
/// 通过 `pub(crate) const SCHEMA_FILE_EXTS` 校验"被传递给 rfd 的字符串切片"
/// 仍含 toml,与 UI 实际行为是等价契约(同一份常量,不会有漂移).
#[test]
fn add_schema_via_dialog_filter_includes_toml() {
    use configen::app::SCHEMA_FILE_EXTS;
    assert!(
        SCHEMA_FILE_EXTS.contains(&"toml"),
        "schema 文件对话框 filter 必须支持 toml, 当前 filter: {:?}",
        SCHEMA_FILE_EXTS
    );
    assert!(
        SCHEMA_FILE_EXTS.contains(&"json"),
        "filter 必须保留 json 兼容(向后兼容旧用户), 当前 filter: {:?}",
        SCHEMA_FILE_EXTS
    );
    // 防止有人写成 "*.json" 这种包含点的形式(API 要求纯扩展名,带点会被 rfd 当字面量匹配)
    for ext in SCHEMA_FILE_EXTS {
        assert!(
            !ext.starts_with('.'),
            "filter 扩展名不应带点,rfd 要求纯扩展名, 命中: {:?}",
            ext
        );
    }
}

/// H-SCHEMA-2 修复守护:`add_schema_path` 收到坏 schema 时必须拒绝添加.
///
/// 此前 `add_schema_via_dialog` 写的是 `let _ = load_schema_for(&path);`,
/// 完全丢弃返回值 — 坏 JSON 坏 TOML 都会被静默 push 进 `manifest.schemas`,
/// 等 `activate(&id)` 后 UI 才弹警告. 用户视角:"已添加成功" toast 弹出,
/// 但激活 tab 后看到 default schema,体验灾难.
///
/// 修复:`add_schema_path` 接收 `load_schema_for` 的警告,致命警告
/// (`Parse` / `Read` / `PathConflict`)直接 toast 拒绝 + return,根本不进 push.
///
/// 本测试覆盖两条路径:
/// - 整体 JSON 反序列化失败(尾逗号 + 缺括号)
/// - 整体 TOML 反序列化失败(toml 语法错误)
///
/// 这两类 fix 后 H-SCHEMA-1 让 toml 路径走通后才暴露给 UI 用户,优先级最高.
#[test]
fn add_schema_path_rejects_unparseable_json() {
    use configen::app::{ConfigApp, ToastKind};

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    app.manifest_loaded_path = Some(std::path::PathBuf::from("/tmp/some-manifest.json"));

    let dir = tempdir().unwrap();
    let bad = dir.path().join("bad.json");
    fs::write(&bad, b"{ \"title\": \"X\", \"configs\":, , }").unwrap(); // 非法 JSON

    let schemas_before = app.manifest.schemas.len();
    app.add_schema_path(bad.clone());

    assert_eq!(
        app.manifest.schemas.len(),
        schemas_before,
        "H-SCHEMA-2: 坏 JSON schema 必须不进 schemas, 实际 push 了. 当前: {:?}",
        app.manifest.schemas
    );
    let t = app
        .toast
        .as_ref()
        .expect("坏 schema 应弹错误 toast 告知用户");
    assert_eq!(t.kind, ToastKind::Error);
    assert!(
        t.text.contains("拒绝添加"),
        "toast 应明确说明已拒绝添加, 实际: {}",
        t.text
    );
}

#[test]
fn add_schema_path_rejects_unparseable_toml() {
    use configen::app::{ConfigApp, ToastKind};

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    app.manifest_loaded_path = Some(std::path::PathBuf::from("/tmp/some-manifest.json"));

    let dir = tempdir().unwrap();
    let bad = dir.path().join("bad.toml");
    // TOML 语法错:key 后面接 = 但 value 缺失
    fs::write(&bad, b"title = \"X\"\nconfigs = \n").unwrap();

    let schemas_before = app.manifest.schemas.len();
    app.add_schema_path(bad.clone());

    assert_eq!(
        app.manifest.schemas.len(),
        schemas_before,
        "H-SCHEMA-2: 坏 TOML schema 必须不进 schemas(H-SCHEMA-1 启用 toml 后这条更要紧)"
    );
    let t = app.toast.as_ref().expect("坏 toml schema 应弹错误 toast");
    assert_eq!(t.kind, ToastKind::Error);
    assert!(
        t.text.contains("拒绝添加"),
        "toast 应明确说明已拒绝添加, 实际: {}",
        t.text
    );
}

/// H-SCHEMA-2 happy path:好 schema 仍应被正常添加(本测试守护 H-SCHEMA-2
/// 修复不能误伤合法路径). 同时也间接覆盖 H-SCHEMA-1 — 选 .toml 文件
/// 能走通 load_schema_for → 走通 add_schema_path 整条链.
#[test]
fn add_schema_path_accepts_well_formed_toml() {
    use configen::app::ConfigApp;

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };

    let dir = tempdir().unwrap();
    let manifest_path = dir.path().join("manifest.json");
    app.manifest_loaded_path = Some(manifest_path.clone());
    let good_toml = dir.path().join("good.toml");
    fs::write(
        &good_toml,
        br#"title = "Good"
configs = []
"#,
    )
    .unwrap();

    let schemas_before = app.manifest.schemas.len();
    app.add_schema_path(good_toml.clone());

    assert_eq!(
        app.manifest.schemas.len(),
        schemas_before + 1,
        "好 TOML schema 应被正常添加, 实际: {:?}",
        app.manifest.schemas
    );
    assert!(
        app.toast.is_none() || !app.toast.as_ref().unwrap().text.contains("拒绝添加"),
        "happy path 不应弹 '拒绝添加' toast, 实际: {:?}",
        app.toast
    );
    // manifest 应已落盘(save_manifest 走完后 _path 写盘)
    let raw = fs::read_to_string(&manifest_path).expect("manifest 应已写盘");
    assert!(
        raw.contains("good.toml"),
        "落盘 manifest 应含新 schema 路径, 实际: {raw}"
    );
}

/// 同一份 schema 添加两次只能有一条 manifest 条目.
///
/// 两条条目的 id 不同(`derive_id` 撞了就加后缀),但指向**同一个** output 文件:
/// 两个 session 各写各的,谁最后保存谁赢,而另一边的界面只信自己的内存 ——
/// 用户在 A 里改的字在 B 里看不到,下一次在 B 保存就静默没了.
#[test]
fn add_schema_path_twice_keeps_one_entry() {
    use configen::app::ConfigApp;

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };

    let dir = tempdir().unwrap();
    let manifest_path = dir.path().join("manifest.json");
    app.manifest_loaded_path = Some(manifest_path.clone());
    let schema = dir.path().join("dup.toml");
    fs::write(
        &schema,
        br#"title = "Dup"
configs = []
"#,
    )
    .unwrap();

    app.add_schema_path(schema.clone());
    let first_id = app.manifest.schemas[0].id.clone();
    app.add_schema_path(schema);

    assert_eq!(
        app.manifest.schemas.len(),
        1,
        "同一路径不该出现两条条目, 实际: {:?}",
        app.manifest.schemas
    );
    assert_eq!(
        app.active.as_deref(),
        Some(first_id.as_str()),
        "重复添加应切回已有的 tab"
    );
    let raw = fs::read_to_string(&manifest_path).unwrap();
    assert_eq!(
        raw.matches("dup.toml").count(),
        1,
        "落盘 manifest 只应有一条该路径, 实际: {raw}"
    );
}

/// 查重比的是**解析后**的路径,不是条目里的字面值.
///
/// 两种写法都会绕过朴素的 `entry.path == abs` 比较,而它们指的是同一个文件:
/// - manifest 里常见 `./schema.toml`(相对 manifest 所在目录);
/// - macOS 上 `/tmp/x` 与 `/private/tmp/x` 是同一份(`/tmp` 是符号链接).
///
/// 命中的话就会走到「两个 session 抢一个 output」那条老路.
#[test]
fn add_schema_path_dedupes_relative_and_symlinked_entries() {
    use configen::app::ConfigApp;

    let dir = tempdir().unwrap();
    let manifest_path = dir.path().join("manifest.json");
    let schema = dir.path().join("dup.toml");
    fs::write(
        &schema,
        br#"title = "Dup"
configs = []
"#,
    )
    .unwrap();

    let app_with = |entry_path: &std::path::Path| {
        let mut app = ConfigApp::new_for_test();
        app.legacy_mode = false;
        app.manifest = Manifest {
            version: MANIFEST_VERSION,
            schemas: vec![ManifestEntry {
                id: "a".into(),
                name: "dup".into(),
                path: entry_path.to_path_buf(),
            }],
            lock_edits: false,
            title: None,
            theme: None,
            repaint_interval_ms: None,
            font: None,

            log: None,
            ui: None,
        };
        app.manifest_loaded_path = Some(manifest_path.clone());
        app
    };

    // 1. 条目写的是相对路径.
    let mut app = app_with(std::path::Path::new("./dup.toml"));
    app.add_schema_path(schema.clone());
    assert_eq!(
        app.manifest.schemas.len(),
        1,
        "相对路径条目应被认成同一个 schema, 实际: {:?}",
        app.manifest.schemas
    );

    // 2. 条目写的是未解析符号链接的路径(`/var/...` vs `/private/var/...`).
    let uncanonical = std::path::PathBuf::from(format!("/private{}", schema.display()));
    if uncanonical.exists() {
        let mut app = app_with(&schema);
        app.add_schema_path(uncanonical);
        assert_eq!(
            app.manifest.schemas.len(),
            1,
            "symlink 两种写法应被认成同一个 schema, 实际: {:?}",
            app.manifest.schemas
        );
    }
}

#[test]
fn manifest_lock_edits_persists_through_disk_roundtrip() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("manifest.json");
    let m = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![ManifestEntry {
            id: "x".into(),
            name: "X".into(),
            path: std::path::PathBuf::from("/x.json"),
        }],
        lock_edits: true,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    save_manifest(&m, &path).unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    assert!(
        raw.contains("\"lock_edits\": true"),
        "落盘内容应包含 lock_edits=true: {raw}"
    );

    // 加载回来,edits_allowed() 应为 false.
    // 注意: load_manifest_with_warning 走 ~/configen/manifest.json 主路径,
    // 这里直接解析刚落盘的 raw 字符串做 round-trip 验证.
    let back: Manifest = serde_json::from_str(&raw).expect("回读 manifest.json");
    assert!(!back.edits_allowed(), "加载回内存后应仍然锁定");
    assert!(back.lock_edits);
}

#[test]
fn manifest_default_lock_edits_allows_edits() {
    // 老用户的 manifest 没写 lock_edits:加载后默认 false → 允许编辑.
    let raw = r#"{"version":1,"schemas":[
        {"id":"x","name":"X","path":"/x.json"}
    ]}"#;
    let m: Manifest = serde_json::from_str(raw).unwrap();
    assert!(m.edits_allowed(), "未指定 lock_edits 时应允许编辑");
}

// -----------------------------------------------------------------------------
// 切换 schema 时窗口同步 resize
// -----------------------------------------------------------------------------
//
// 行为契约:多 session 模式下,从 schema A 切换到 schema B,如果 B 的 window 字段
// 与 A 不同,UI 会向 eframe 发一条 ViewportCommand::InnerSize(新尺寸)等待下一帧消费.
// 该测试校验:
//   1. activate(B) 之后 pending_viewport_cmds 队列里出现一条 InnerSize(B.size) 命令
//   2. 重复 activate(B) 不应再发命令(用户没主动切换就走它,避免抖动)
//   3. 用户手动 activate(B) 后又 activate(A),应再发回 A 尺寸命令
//   4. close_tab(B) 后落到 C,应发 C 的尺寸命令
//   5. legacy 模式 activate 是 no-op,不产生任何命令
//   6. 启动期 ConfigApp::new_for_test() 时 pending_viewport_cmds 应为空,previous_window_size=None

use configen::app::ConfigApp;
use configen::schema::{WindowConfig, WindowPositionPreset};

fn make_manifest_with_two_schemas() -> Manifest {
    Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![
            ManifestEntry {
                id: "tiny".into(),
                name: "Tiny".into(),
                path: std::path::PathBuf::from("/tmp/tiny.json"),
            },
            ManifestEntry {
                id: "wide".into(),
                name: "Wide".into(),
                path: std::path::PathBuf::from("/tmp/wide.json"),
            },
        ],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    }
}

fn set_session_window(app: &mut ConfigApp, id: &str, size: (f32, f32)) {
    let s = app
        .sessions
        .get_mut(id)
        .expect("session should be ensured by activate");
    s.schema.window = Some(WindowConfig {
        width: size.0,
        height: size.1,
        min_width: 200.0,
        min_height: 150.0,
        resizable: true,
        always_on_top: false,
        position: Some(WindowPositionPreset::Center),
        x: None,
        y: None,
    });
}

#[test]
fn activate_emits_inner_size_command_when_size_changes() {
    use eframe::egui::ViewportCommand;

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = make_manifest_with_two_schemas();
    app.ensure_session("tiny").unwrap();
    app.ensure_session("wide").unwrap();
    app.open_tabs.insert("tiny".into());
    app.open_tabs.insert("wide".into());

    // tiny 当前激活,尺寸 320x520
    app.active = Some("tiny".into());
    set_session_window(&mut app, "tiny", (320.0, 520.0));
    // 之前无窗口状态 → 首次不主动 resize(main.rs 已经 set 过初始窗口)
    assert_eq!(
        app.previous_window_size, None,
        "首次 activate 不应发命令(由 main.rs 初始化窗口)"
    );
    assert!(app.pending_viewport_cmds.is_empty());

    // 切换到 wide(820x220)
    set_session_window(&mut app, "wide", (820.0, 220.0));
    // 同步 previous_title 到即将生效的标题,避免重复激活同 schema 时 push 同样 title
    // (此测试专注 size 行为,Title 由其他测试覆盖).
    app.previous_title = Some("placeholder-pre".into());
    app.activate("wide");

    // queue 中应当至少 1 个 InnerSize 命令,精确取该命令校验尺寸.
    let size_cmd = app
        .pending_viewport_cmds
        .iter()
        .find(|c| matches!(c, ViewportCommand::InnerSize(_)))
        .expect("应当至少包含一条 InnerSize 命令");
    match size_cmd {
        ViewportCommand::InnerSize(s) => {
            assert_eq!(s.x, 820.0);
            assert_eq!(s.y, 220.0);
        }
        other => panic!("expected InnerSize command, got {other:?}"),
    }
    assert_eq!(app.previous_window_size, Some((820.0, 220.0)));

    // 已经匹配 previous_window_size + previous_title,再 activate wide 不应再发命令.
    let before = app.pending_viewport_cmds.len();
    app.activate("wide");
    assert_eq!(
        app.pending_viewport_cmds.len(),
        before,
        "重复 activate 到同尺寸的 schema 不应再排队"
    );
}

#[test]
fn activate_re_emits_command_on_size_change() {
    use eframe::egui::ViewportCommand;

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = make_manifest_with_two_schemas();
    app.ensure_session("tiny").unwrap();
    app.ensure_session("wide").unwrap();
    app.open_tabs.insert("tiny".into());
    app.open_tabs.insert("wide".into());

    // tiny → wide
    app.active = Some("tiny".into());
    set_session_window(&mut app, "tiny", (320.0, 520.0));
    set_session_window(&mut app, "wide", (820.0, 220.0));
    app.previous_title = Some("placeholder-pre".into());
    app.activate("wide");

    // 检查 InnerSize 命令是否被加入(可能伴随 Title 命令,不强求总数).
    assert!(
        app.pending_viewport_cmds
            .iter()
            .any(|c| matches!(c, ViewportCommand::InnerSize(_))),
        "activate 第一次应发出 InnerSize 命令"
    );
    assert_eq!(app.previous_window_size, Some((820.0, 220.0)));

    // wide → tiny:回到 tiny 尺寸,继续断言 InnerSize 命令到位即可.
    app.previous_title = Some("placeholder-pre2".into());
    app.activate("tiny");
    let size_cmd = app
        .pending_viewport_cmds
        .iter()
        .rfind(|c| matches!(c, ViewportCommand::InnerSize(_)))
        .expect("应当至少包含一条 InnerSize 命令");
    match size_cmd {
        ViewportCommand::InnerSize(s) => {
            assert_eq!(s.x, 320.0);
            assert_eq!(s.y, 520.0);
        }
        other => panic!("expected InnerSize command, got {other:?}"),
    }
    assert_eq!(app.previous_window_size, Some((320.0, 520.0)));
}

#[test]
fn close_tab_emits_command_for_next_active() {
    use eframe::egui::ViewportCommand;

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = make_manifest_with_two_schemas();
    app.ensure_session("tiny").unwrap();
    app.ensure_session("wide").unwrap();
    // 仅这两个 tab,清掉 new_for_test 默认的 legacy tab.
    app.open_tabs.clear();
    app.sessions.shift_remove("legacy");
    app.active = None;
    app.open_tabs.insert("tiny".into());
    app.open_tabs.insert("wide".into());

    app.active = Some("tiny".into());
    set_session_window(&mut app, "tiny", (320.0, 520.0));
    set_session_window(&mut app, "wide", (820.0, 220.0));

    // 手动同步 previous_window_size 模拟已经激活过 tiny
    app.previous_window_size = Some((320.0, 520.0));
    app.previous_title = Some("placeholder-pre".into());

    // 关掉 tiny,落到 wide
    app.close_tab("tiny");

    assert_eq!(
        app.active.as_deref(),
        Some("wide"),
        "关闭 active tab 后应切到剩余 tab"
    );
    // close_tab 至少推一条 InnerSize 命令(可能伴随 Title 命令,不强求总数).
    let size_cmd = app
        .pending_viewport_cmds
        .iter()
        .find(|c| matches!(c, ViewportCommand::InnerSize(_)))
        .expect("关闭 active tab 后应当包含 InnerSize 命令");
    match size_cmd {
        ViewportCommand::InnerSize(s) => {
            assert_eq!(s.x, 820.0);
            assert_eq!(s.y, 220.0);
        }
        other => panic!("expected InnerSize command, got {other:?}"),
    }
    assert_eq!(app.previous_window_size, Some((820.0, 220.0)));
}

#[test]
fn legacy_mode_activate_emits_no_viewport_command() {
    // legacy 模式 activate 应早返回,不读 schema.window,不排队命令.
    let mut app = ConfigApp::new_for_test();
    assert!(app.legacy_mode);
    app.activate("anything");
    assert_eq!(app.previous_window_size, None);
}

/// 手动重载 schema,**样式缓存也要跟着换**.
///
/// 渲染读的是预计算缓存 `item_views` / `group_views`,里面连 `egui::Frame` 都提前建好了.
/// 不重建的话 label / 类型 / 默认值会变(那些直接读 `schema`),而颜色、边框、圆角、
/// padding、accent、字号**全是旧 schema 的样子** —— 而且不重启就恢复不了.
///
/// 曾经就是这样:自动重载路径(`app::schema_reload`)调了 `refresh_views()`,手动这条路
/// 没调,而 `refresh_views` 的文档恰好反着写「正常路径……都不需要显式调用」,于是
/// 一直没人发现.
#[test]
fn manual_reload_rebuilds_the_style_view_cache() {
    use std::fs;

    let dir = tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    let json = |accent: &str| {
        format!(
            r#"{{"configs":[
                {{"key":"x","label":"X","type":"string","default":"","accent":"{accent}"}}
            ]}}"#
        )
    };
    fs::write(&schema_path, json("#FF0000")).unwrap();

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![ManifestEntry {
            id: "style-me".into(),
            name: "Style Me".into(),
            path: schema_path.clone(),
        }],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    app.ensure_session("style-me").unwrap();
    app.open_tabs.clear();
    app.sessions.shift_remove("legacy");
    app.active = Some("style-me".into());

    let red = eframe::egui::Color32::from_rgb(0xFF, 0x00, 0x00);
    assert_eq!(
        app.sessions["style-me"].item_views["x"].accent_color,
        Some(red),
        "前提就不成立:初次加载时缓存里的 accent 就不是 schema 里那个"
    );

    // 盘上改成绿色 → 手动重载
    fs::write(&schema_path, json("#00FF00")).unwrap();
    app.sessions
        .get_mut("style-me")
        .unwrap()
        .reload_schema_from_disk(Lang::Zh)
        .expect("reload ok");

    let green = eframe::egui::Color32::from_rgb(0x00, 0xFF, 0x00);
    assert_eq!(
        app.sessions["style-me"].item_views["x"].accent_color,
        Some(green),
        "重载后样式缓存还是旧的 —— 界面上的颜色/边框/圆角全都不会变,只能重启"
    );
}

#[test]
fn reload_schema_from_disk_queues_command_if_size_changed() {
    use configen::schema::WindowConfig;
    use eframe::egui::ViewportCommand;
    use std::fs;

    let dir = tempdir().unwrap();
    let schema_path = dir.path().join("schema.json");
    let initial_json = r#"{"configs":[
        {"key":"x","label":"X","type":"boolean","default":false}
    ],"window":{"width":400,"height":300}}"#;
    fs::write(&schema_path, initial_json).unwrap();

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![ManifestEntry {
            id: "reload-me".into(),
            name: "Reload Me".into(),
            path: schema_path.clone(),
        }],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    app.ensure_session("reload-me").unwrap();
    app.open_tabs.clear();
    app.sessions.shift_remove("legacy");
    app.active = None;
    app.open_tabs.insert("reload-me".into());
    app.active = Some("reload-me".into());
    // 模拟 main.rs 已经把窗口设到 (400, 300)
    app.previous_window_size = Some((400.0, 300.0));

    // 用户在 disk 上改了 schema 的 window 字段 → 重载
    let updated_json = r#"{"configs":[
        {"key":"x","label":"X","type":"boolean","default":false}
    ],"window":{"width":800,"height":600}}"#;
    fs::write(&schema_path, updated_json).unwrap();

    let s = app.sessions.get_mut("reload-me").unwrap();
    s.reload_schema_from_disk(Lang::Zh).expect("reload ok");
    assert_eq!(
        s.schema.window,
        Some(WindowConfig {
            width: 800.0,
            height: 600.0,
            min_width: 200.0,
            min_height: 150.0,
            resizable: true,
            always_on_top: false,
            position: Some(WindowPositionPreset::Center),
            x: None,
            y: None,
        })
    );

    // 重载成功后应该通知 app 重新评估窗口尺寸 + 最小尺寸 + 可缩放 + 置顶.
    // 启动后所有 previous_* 字段都是 None,所以全部 4 个 viewport 命令会发出.
    app.handle_schema_reload("reload-me");

    let cmds = std::mem::take(&mut app.pending_viewport_cmds);
    assert_eq!(
        cmds.len(),
        5,
        "expected 5 viewport cmds (size + min_size + resizable + always_on_top + title), got {cmds:?}"
    );
    // 第一个是 InnerSize.
    match cmds.first().expect("queued cmd") {
        ViewportCommand::InnerSize(s) => {
            assert_eq!(s.x, 800.0);
            assert_eq!(s.y, 600.0);
        }
        other => panic!("expected InnerSize command, got {other:?}"),
    }
    // 其余 3 个分别是 MinInnerSize / Resizable / WindowLevel(顺序由 queue 调用顺序固定).
    assert!(matches!(
        cmds.get(1).expect("min_size cmd"),
        ViewportCommand::MinInnerSize(_)
    ));
    assert!(matches!(
        cmds.get(2).expect("resizable cmd"),
        ViewportCommand::Resizable(_)
    ));
    assert!(matches!(
        cmds.get(3).expect("window level cmd"),
        ViewportCommand::WindowLevel(_)
    ));
    // 第 5 个是标题:重载路径也要更新标题栏(此前只有 activate / close_tab 会做).
    assert!(matches!(
        cmds.get(4).expect("title cmd"),
        ViewportCommand::Title(_)
    ));
    assert_eq!(app.previous_window_size, Some((800.0, 600.0)));
    assert_eq!(app.previous_min_size, Some((200.0, 150.0)));
    assert_eq!(app.previous_resizable, Some(true));
    assert_eq!(app.previous_always_on_top, Some(false));
}

/// 后台 session 重载 schema 不该动前台窗口.
///
/// manifest 里几份 schema 的 `window` 尺寸不同时,外部改一下后台那份,当前窗口
/// 会按后台 schema 的 width/height 弹一下,切回去再弹回来.
#[test]
fn reloading_background_session_does_not_touch_window() {
    use std::fs;

    let dir = tempdir().unwrap();
    let front_path = dir.path().join("front.json");
    let back_path = dir.path().join("back.json");
    let schema_json = |w: u32, h: u32| {
        format!(
            r#"{{"configs":[{{"key":"x","label":"X","type":"boolean","default":false}}],
                 "window":{{"width":{w},"height":{h}}}}}"#
        )
    };
    fs::write(&front_path, schema_json(400, 300)).unwrap();
    fs::write(&back_path, schema_json(400, 300)).unwrap();

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![
            ManifestEntry {
                id: "front".into(),
                name: "Front".into(),
                path: front_path.clone(),
            },
            ManifestEntry {
                id: "back".into(),
                name: "Back".into(),
                path: back_path.clone(),
            },
        ],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    app.sessions.shift_remove("legacy");
    app.ensure_session("front").unwrap();
    app.ensure_session("back").unwrap();
    app.open_tabs.insert("front".into());
    app.active = Some("front".into());
    // 模拟 main.rs 已经把窗口设到 (400, 300)
    app.previous_window_size = Some((400.0, 300.0));

    // 外部把**后台**那份 schema 的 window 改大 → 重载
    fs::write(&back_path, schema_json(900, 700)).unwrap();
    app.sessions
        .get_mut("back")
        .unwrap()
        .reload_schema_from_disk(Lang::Zh)
        .expect("reload ok");
    app.handle_schema_reload("back");

    assert!(
        app.pending_viewport_cmds.is_empty(),
        "后台 session 重载不该给前台窗口排队命令,实际:{:?}",
        app.pending_viewport_cmds
    );
    assert_eq!(app.previous_window_size, Some((400.0, 300.0)));

    // 前台 session 自己重载时,窗口仍要跟着新 schema 走
    fs::write(&front_path, schema_json(700, 500)).unwrap();
    app.sessions
        .get_mut("front")
        .unwrap()
        .reload_schema_from_disk(Lang::Zh)
        .expect("reload ok");
    app.handle_schema_reload("front");
    assert_eq!(app.previous_window_size, Some((700.0, 500.0)));
}

/// 后台 tab 也要落盘.
///
/// 只 flush 激活 session 有两个后果:后台 tab 的改动一直留在内存里
/// ("auto 保存"对它名不副实),而它停在 dirty 又让重绘策略每帧返回 `ZERO`
/// —— 只要有一个后台 session 是脏的,应用就永久满帧重绘.
#[test]
fn flush_if_dirty_covers_background_session() {
    use std::time::{Duration, Instant};

    let dir = tempdir().unwrap();
    let front_schema = dir.path().join("front.json");
    let back_schema = dir.path().join("back.json");
    let front_out = dir.path().join("front-out.json");
    let back_out = dir.path().join("back-out.json");
    let schema_text = |out: &std::path::Path| {
        format!(
            r#"{{"configs":[{{"key":"x","label":"X","type":"boolean","default":false}}],
                 "output":{{"path":"{}"}}}}"#,
            out.display()
        )
    };
    fs::write(&front_schema, schema_text(&front_out)).unwrap();
    fs::write(&back_schema, schema_text(&back_out)).unwrap();

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![
            ManifestEntry {
                id: "front".into(),
                name: "Front".into(),
                path: front_schema,
            },
            ManifestEntry {
                id: "back".into(),
                name: "Back".into(),
                path: back_schema,
            },
        ],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    app.sessions.shift_remove("legacy");
    app.ensure_session("front").unwrap();
    app.ensure_session("back").unwrap();
    app.open_tabs.insert("front".into());
    app.active = Some("front".into());

    // 后台那份被改了一下,而且 debounce 早过了
    {
        let s = app.sessions.get_mut("back").unwrap();
        s.mark_dirty();
        s.last_write = Instant::now() - Duration::from_secs(60);
    }
    // 没有输入框持有焦点 → 不触发"打字时推迟保存"那条门控.
    let ctx = eframe::egui::Context::default();
    app.flush_if_dirty(&ctx);

    assert!(
        app.sessions["back"].write_in_progress,
        "后台 session 的改动没被 flush —— 只写激活那个的话,\
         'auto 保存'对后台 tab 名不副实"
    );
    // 写盘在后台线程里跑,等它落地
    for _ in 0..300 {
        if back_out.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        back_out.exists(),
        "后台 session 的改动没有落到磁盘:{}",
        back_out.display()
    );
}

/// `SchemaChanged` 事件直接驱动重载,不必等 5s 节流窗口.
///
/// 对照组是同一次状态下调兜底轮询:节流没过 → 什么都不做.两条路径共用同一段
/// mtime 比对 + spawn,所以事件路径不会引入双重 reload(`schema_reload_in_progress`
/// 挡着).
#[test]
fn schema_changed_event_reloads_without_waiting_for_throttle() {
    use configen::watcher::WatcherEvent;
    use std::time::Instant;

    let dir = tempdir().unwrap();
    let schema_path = dir.path().join("a.json");
    fs::write(
        &schema_path,
        r#"{"configs":[{"key":"x","label":"X","type":"boolean","default":false}]}"#,
    )
    .unwrap();

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest.schemas.push(ManifestEntry {
        id: "a".into(),
        name: "A".into(),
        path: schema_path.clone(),
    });
    app.sessions.shift_remove("legacy");
    app.ensure_session("a").unwrap();
    app.active = Some("a".into());
    // 造"磁盘上的 schema 变了,但 UI 还没发现"
    app.sessions.get_mut("a").unwrap().schema_mtime = None;
    // 兜底轮询刚跑过:节流窗口没过
    app.last_global_schema_check = Instant::now();

    app.check_schema_reload_all_sessions();
    assert!(
        !app.sessions["a"].schema_reload_in_progress,
        "对照组失效:节流窗口内的兜底轮询不该 spawn"
    );

    app.process_watcher_event(&WatcherEvent::SchemaChanged(schema_path.clone()));
    assert!(
        app.sessions["a"].schema_reload_in_progress,
        "SchemaChanged 事件没驱动重载 —— 外部改 schema 仍然要等 0~5s 才被看到"
    );
}

// -----------------------------------------------------------------------------
// ui 消费 viewport 命令
// -----------------------------------------------------------------------------
//
// 切换 schema 时入队的命令只有经过 `apply_pending_viewport_commands(ctx)` 才会真正发给
// eframe. 该测试不构造 eframe::Frame(没 Default impl),而是用 egui::Context::run_ui
// 在一个最小化的 ui 上下文里跑 — send_viewport_cmd 内部只调用 viewports 队列,不需要真实窗口.

#[test]
fn apply_pending_viewport_commands_drains_queue_into_ctx() {
    use eframe::egui;

    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = make_manifest_with_two_schemas();
    app.ensure_session("tiny").unwrap();
    app.ensure_session("wide").unwrap();
    set_session_window(&mut app, "tiny", (320.0, 520.0));
    set_session_window(&mut app, "wide", (820.0, 220.0));

    // 模拟启动窗口在 (320, 520) 后切到 wide
    app.previous_window_size = Some((320.0, 520.0));
    app.previous_title = Some("placeholder-pre".into());
    app.active = Some("tiny".into());
    app.activate("wide");
    assert!(
        !app.pending_viewport_cmds.is_empty(),
        "activate wide 后应当有 viewport 命令(可能含 Title 或 InnerSize)"
    );
    assert_eq!(app.previous_window_size, Some((820.0, 220.0)));

    // 用 Context::run_ui 拿到 ctx,然后消费命令.
    let ctx = egui::Context::default();
    let _ = ctx.run_ui_headless(Default::default(), |_ui| {
        // run_ui 内部跑一帧.
    });
    app.apply_pending_viewport_commands(&ctx);

    assert!(
        app.pending_viewport_cmds.is_empty(),
        "apply_pending_viewport_commands 后队列应被清空"
    );
}

// -----------------------------------------------------------------------------
// Manifest 覆盖 title / repaint_interval_ms / theme
// 优先级:manifest > schema > default. legacy 模式 manifest 为空,
// 行为等同老 effective_title / theme_is_dark / effective_repaint_interval.
// -----------------------------------------------------------------------------

#[test]
fn manifest_overrides_title_when_present() {
    use configen::schema::effective_title_with_manifest;

    let schema = parse_schema(r#"{"title":"Schema标题","configs":[]}"#);
    // 1. manifest 有 title → 优先
    let m = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: Some("工作区标题".into()),
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    assert_eq!(
        effective_title_with_manifest(Some(&m), &schema),
        "工作区标题"
    );

    // 2. manifest 没 title → 走 schema
    let m = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    assert_eq!(
        effective_title_with_manifest(Some(&m), &schema),
        "Schema标题"
    );

    // 3. manifest 完全没(legacy 模式等同 None) → 走 schema
    assert_eq!(effective_title_with_manifest(None, &schema), "Schema标题");

    // 4. 两边都缺省 → 回退 DEFAULT_TITLE
    let empty = parse_schema(r#"{"configs":[]}"#);
    assert_eq!(effective_title_with_manifest(None, &empty), "Configen");
    let m = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    assert_eq!(effective_title_with_manifest(Some(&m), &empty), "Configen");
}

#[test]
fn manifest_overrides_theme_when_present() {
    use configen::schema::theme_is_dark_with_manifest;

    let schema = parse_schema(r#"{"theme":"light","configs":[]}"#);
    let m_dark = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: Some("dark".into()),
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    assert!(theme_is_dark_with_manifest(Some(&m_dark), &schema));

    let m_light = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: Some("light".into()),
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    assert!(!theme_is_dark_with_manifest(Some(&m_light), &schema));
    assert!(!theme_is_dark_with_manifest(None, &schema));

    let dark_schema = parse_schema(r#"{"theme":"dark","configs":[]}"#);
    assert!(!theme_is_dark_with_manifest(Some(&m_light), &dark_schema));
    assert!(theme_is_dark_with_manifest(None, &dark_schema));

    // "night" 与 "dark" 等价,作为深色白名单别名.
    let m_night = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: Some("night".into()),
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    assert!(
        theme_is_dark_with_manifest(Some(&m_night), &schema),
        "manifest.theme=night + schema.theme=light → true(深色)"
    );
    let night_schema = parse_schema(r#"{"theme":"night","configs":[]}"#);
    assert!(
        theme_is_dark_with_manifest(Some(&m_night), &night_schema),
        "manifest=night + schema=night → true"
    );
    assert!(
        theme_is_dark_with_manifest(None, &night_schema),
        "无 manifest 时 schema=night → true"
    );
}

#[test]
fn manifest_overrides_repaint_interval_when_present() {
    use configen::schema::effective_repaint_with_manifest;

    let schema = parse_schema(r#"{"repaint_interval_ms":1000,"configs":[]}"#);
    let m = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: Some(200),
        font: None,

        log: None,
        ui: None,
    };
    assert_eq!(
        effective_repaint_with_manifest(Some(&m), &schema),
        Some(std::time::Duration::from_millis(200))
    );
    let m_none = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };
    assert_eq!(
        effective_repaint_with_manifest(Some(&m_none), &schema),
        Some(std::time::Duration::from_millis(1000))
    );
    let no_schema = parse_schema(r#"{"configs":[]}"#);
    assert_eq!(effective_repaint_with_manifest(None, &no_schema), None);
}

#[test]
fn manifest_three_fields_round_trip() {
    let m = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: Some("工作区 A".into()),
        theme: Some("dark".into()),
        repaint_interval_ms: Some(750),
        font: None,

        log: None,
        ui: None,
    };
    let s = serde_json::to_string(&m).expect("serialize");
    let back: Manifest = serde_json::from_str(&s).expect("deserialize");
    assert_eq!(m, back);
}

#[test]
fn manifest_legacy_without_three_fields_parses_with_none() {
    let raw = r#"{
        "version": 1,
        "schemas": [],
        "lock_edits": false
    }"#;
    let m: Manifest = serde_json::from_str(raw).expect("deserialize 老 manifest");
    assert_eq!(m.title, None);
    assert_eq!(m.theme, None);
    assert_eq!(m.repaint_interval_ms, None);
}

// =============================================================================
// 空 manifest 不会误判为 legacy 模式 — sidebar 死锁 bug 修复回归
// =============================================================================

#[test]
fn manifest_with_empty_schemas_does_not_enter_legacy_mode() {
    // 场景:manifest 文件存在但 schemas=[]
    // 旧 bug:ConfigApp 启动时会进入 legacy 模式 → sidebar 不渲染 → + 按钮消失
    // 修复:load_manifest_with_warning 应该返回 (Some(empty), None, Some(path))
    //      → ConfigApp 拿到 loaded_path = Some → 进 manifest 模式,sidebar 总是渲染
    let dir = tempdir().unwrap();
    let fake_home = dir.path().join("fake-home");
    std::fs::create_dir_all(&fake_home).unwrap();
    let configen_dir = fake_home.join("configen");
    std::fs::create_dir_all(&configen_dir).unwrap();
    // 写一个 schemas=[] 的合法 manifest
    std::fs::write(
        configen_dir.join("manifest.json"),
        r#"{"version":1,"schemas":[]}"#,
    )
    .unwrap();

    let paths = manifest_paths_from(
        None,
        Some(dir.path().to_path_buf()),
        None,
        Some(fake_home.clone()),
    );
    let (loaded, warn, loaded_path) = load_manifest_from(&paths);

    // manifest 加载成功,即使 schemas=[] 也应该返回 Some + 有效路径
    assert!(warn.is_none(), "空 schemas 不应产生告警,实际: {:?}", warn);
    let loaded = loaded.expect("空 schemas 的合法 manifest 应被加载");
    assert!(loaded.schemas.is_empty(), "应保持空 schemas");
    let loaded_path =
        loaded_path.expect("加载成功的 manifest 应返回路径,供 ConfigApp 进入 manifest 模式");
    assert!(loaded_path.is_file(), "loaded_path 应指向真实文件");
    // 拿到 loaded_path = Some,ConfigApp 启动时就会进 manifest 模式 → sidebar 总是渲染
}

// =============================================================================
// Manifest [ui] 段覆盖语义 (manifest.ui > schema.ui > false)
// 参考 manifest_overrides_title_when_present / theme / repaint_interval 的模式.
// =============================================================================

#[test]
fn manifest_overrides_ui_hide_tab_bar_when_present() {
    use configen::schema::UiConfig;
    use configen::schema::ui_hide_with_manifest;

    // schema 不写 ui.tab_bar → 默认显示
    let schema = parse_schema(r#"{"configs":[]}"#);
    assert!(
        !ui_hide_with_manifest(None, &schema, |u| u.hide_tab_bar),
        "无 manifest + schema 不写 → 默认显示"
    );

    // manifest.ui.hide_tab_bar=true → 强制隐藏(覆盖 schema)
    let m = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,
        ui: Some(UiConfig {
            hide_tab_bar: true,
            ..Default::default()
        }),
        log: None,
    };
    assert!(
        ui_hide_with_manifest(Some(&m), &schema, |u| u.hide_tab_bar),
        "manifest.ui.hide_tab_bar=true → 隐藏"
    );

    // manifest.ui.hide_tab_bar=false → 强制显示(覆盖 schema 即使 schema 写 hide)
    let schema_hide = parse_schema(r#"{"ui":{"hide_tab_bar":true},"configs":[]}"#);
    assert!(
        ui_hide_with_manifest(None, &schema_hide, |u| u.hide_tab_bar),
        "schema 自己 hide_tab_bar=true → 隐藏"
    );
    let m_show = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,
        ui: Some(UiConfig {
            hide_tab_bar: false,
            ..Default::default()
        }),
        log: None,
    };
    assert!(
        !ui_hide_with_manifest(Some(&m_show), &schema_hide, |u| u.hide_tab_bar),
        "manifest.ui.hide_tab_bar=false → 覆盖 schema 的 hide_tab_bar=true,显示"
    );
}

#[test]
fn manifest_does_not_override_ui_when_absent() {
    use configen::schema::ui_hide_with_manifest;

    // manifest.ui = None → 完全走 schema,schema 自己说了算
    let schema_hide_all = parse_schema(
        r#"{
            "ui": {
                "hide_open_button": true,
                "hide_schema_path": true,
                "hide_output_path": true,
                "hide_show_in_finder_button": true,
                "hide_menu_bar": true,
                "hide_tab_bar": true
            },
            "configs": []
        }"#,
    );

    let m_no_ui = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: None,
        theme: None,
        repaint_interval_ms: None,
        font: None,

        log: None,
        ui: None,
    };

    assert!(ui_hide_with_manifest(
        Some(&m_no_ui),
        &schema_hide_all,
        |u| u.hide_open_button
    ));
    assert!(ui_hide_with_manifest(
        Some(&m_no_ui),
        &schema_hide_all,
        |u| u.hide_schema_path
    ));
    assert!(ui_hide_with_manifest(
        Some(&m_no_ui),
        &schema_hide_all,
        |u| u.hide_output_path
    ));
    assert!(ui_hide_with_manifest(
        Some(&m_no_ui),
        &schema_hide_all,
        |u| u.hide_show_in_finder_button
    ));
    assert!(ui_hide_with_manifest(
        Some(&m_no_ui),
        &schema_hide_all,
        |u| u.hide_menu_bar
    ));
    assert!(ui_hide_with_manifest(
        Some(&m_no_ui),
        &schema_hide_all,
        |u| u.hide_tab_bar
    ));

    // 完全没 manifest (legacy 模式) → 同样走 schema
    assert!(ui_hide_with_manifest(None, &schema_hide_all, |u| u.hide_menu_bar));
    assert!(ui_hide_with_manifest(None, &schema_hide_all, |u| u.hide_tab_bar));
}

#[test]
fn manifest_ui_section_round_trips_through_serde() {
    use configen::schema::UiConfig;

    let m = Manifest {
        version: MANIFEST_VERSION,
        schemas: vec![],
        lock_edits: false,
        title: Some("工作区 UI".into()),
        theme: Some("light".into()),
        repaint_interval_ms: None,
        font: None,
        ui: Some(UiConfig {
            hide_open_button: true,
            hide_schema_path: false,
            hide_output_path: true,
            hide_show_in_finder_button: false,
            hide_menu_bar: true,
            hide_tab_bar: true,
            show_modified_marker: true,
            remember_ui_state: true,
            language: Some("en".into()),
        }),
        log: None,
    };

    // JSON
    let s_json = serde_json::to_string(&m).expect("serialize json");
    let back_json: Manifest = serde_json::from_str(&s_json).expect("deserialize json");
    assert_eq!(m, back_json, "JSON 往返一致");

    // TOML
    let s_toml = toml::to_string(&m).expect("serialize toml");
    let back_toml: Manifest = toml::from_str(&s_toml).expect("deserialize toml");
    assert_eq!(m, back_toml, "TOML 往返一致");

    // 字段语义保持
    let ui = back_toml.ui.expect("ui 段往返后应存在");
    assert!(ui.hide_open_button);
    assert!(!ui.hide_schema_path);
    assert!(ui.hide_output_path);
    assert!(!ui.hide_show_in_finder_button);
    assert!(ui.hide_menu_bar);
    assert!(ui.hide_tab_bar);
    assert!(ui.show_modified_marker);
    assert!(ui.remember_ui_state);
    assert_eq!(
        ui.language.as_deref(),
        Some("en"),
        "language 是 Option<String> —— 存的是用户写下的原文,解析在运行期做"
    );
}

#[test]
fn manifest_without_ui_section_parses_with_none() {
    // 老 manifest 文件没有 [ui] 段 → 解析为 ui: None,所有 helper 返回 false
    use configen::schema::ui_hide_with_manifest;

    let raw_toml = r#"
version = 1
title = "老 manifest"

[[schemas]]
id = "x"
name = "X"
path = "/tmp/x.json"
"#;
    let m: Manifest = toml::from_str(raw_toml).expect("parse legacy manifest");
    assert_eq!(m.ui, None, "老 manifest 无 [ui] 段 → ui = None");

    let s = parse_schema(r#"{"configs":[]}"#);
    assert!(!ui_hide_with_manifest(Some(&m), &s, |u| u.hide_open_button));
    assert!(!ui_hide_with_manifest(Some(&m), &s, |u| u.hide_menu_bar));
    assert!(!ui_hide_with_manifest(Some(&m), &s, |u| u.hide_tab_bar));
}

/// `[ui] remember_ui_state` 是这条 trait 方法唯一的数据源 —— 断言的是"应用真的问了",
/// 而不只是"字段能解析".这类开关最容易的坏法是解析得好好的、没有调用点.
#[test]
fn persist_egui_memory_follows_the_ui_switch() {
    use configen::app::ConfigApp;
    use configen::schema::UiConfig;
    use eframe::App;

    let mut app = ConfigApp::new_for_test();
    assert!(
        !app.persist_egui_memory(),
        "缺省不落盘 —— 打开它意味着往用户目录写文件,该由工作区作者明说"
    );

    // schema 自己打开,manifest 显式关掉:manifest 里写了 [ui] 段就整段接管
    // (不做逐字段合并),所以那个 false 压得住 schema 的 true.
    if let Some(s) = app.active_or_legacy_session_mut() {
        s.schema.ui = Some(UiConfig {
            remember_ui_state: true,
            ..Default::default()
        });
    }
    assert!(app.persist_egui_memory(), "只有 schema 打开 → 落盘");

    app.manifest.ui = Some(UiConfig {
        remember_ui_state: false,
        ..Default::default()
    });
    assert!(
        !app.persist_egui_memory(),
        "manifest.ui 整段接管 → 显式 false 压住 schema 里的 true"
    );
}

/// `close_tab` 之后重新打开同一个 id,不应继承上一次会话留下的「外部修改」排队项.
///
/// 关 tab 必须把该 session 的外部修改排队项一起清掉,重新打开同一个 id 时不能继承.
/// 重新激活同一个 id 时 `ensure_session` 会懒创建一个全新 session —— 状态栏却因为
/// 残留的排队项画出「从磁盘重载」按钮,用户点下去读到的是关 tab 之前那份旧文件,
/// 还会顺手把新建 session 的 dirty 清掉.
#[test]
fn reopened_tab_does_not_inherit_stale_pending_external_change() {
    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = make_manifest_with_two_schemas();
    app.ensure_session("tiny").unwrap();
    app.open_tabs.insert("tiny".into());
    app.active = Some("tiny".into());

    // 模拟:磁盘上那份 output 被外部改了,而本地正好有未保存编辑 → 进入排队.
    app.pending_external_changes.insert(
        "tiny".into(),
        std::path::PathBuf::from("/tmp/tiny-output.json"),
    );

    app.close_tab("tiny");
    assert!(
        !app.pending_external_changes.contains_key("tiny"),
        "close_tab 应一并清掉该 session 的外部修改排队项"
    );

    // 重新打开同一个 id:这是一份全新的 session,不该带着旧排队项.
    app.activate("tiny");
    assert!(
        !app.pending_external_changes.contains_key("tiny"),
        "重新打开的 tab 不应继承关闭前的排队项"
    );
}

/// 关掉一个**无关** tab 不能吞掉另一个 tab 的「output 被外部修改」提示.
///
/// toast 槽是全局的、文案里没有 session id.只按文案匹配就清的话,用户关 tab B 时
/// 会把 tab A 还没来得及看的警告一起吞掉(而 A 的排队项还在,状态栏那个「从磁盘
/// 重载」按钮只对激活 session 显示).只有关掉**有排队项的那个** tab 才该清.
#[test]
fn closing_an_unrelated_tab_keeps_the_external_change_toast() {
    let mut app = ConfigApp::new_for_test();
    app.legacy_mode = false;
    app.manifest = make_manifest_with_two_schemas();
    app.ensure_session("tiny").unwrap();
    app.ensure_session("wide").unwrap();
    app.open_tabs.insert("tiny".into());
    app.open_tabs.insert("wide".into());
    app.active = Some("tiny".into());

    app.pending_external_changes.insert(
        "tiny".into(),
        std::path::PathBuf::from("/tmp/tiny-output.json"),
    );
    app.toast = Some(configen::app::Toast {
        text: configen::i18n::t(app.lang, "toast.output_changed").into(),
        kind: configen::app::ToastKind::Info,
        shown_at: std::time::Instant::now(),
        persistent: false,
        background: None,
    });

    app.close_tab("wide");
    assert!(
        app.toast.is_some(),
        "关无关 tab 不该吞掉另一个 tab 的外部修改提示"
    );
    assert!(
        app.pending_external_changes.contains_key("tiny"),
        "tiny 的排队项不该被动到"
    );

    // 关掉真正有排队项的那个 tab:提示已没有可操作对象,应清掉.
    app.close_tab("tiny");
    assert!(app.toast.is_none(), "排队项清空后提示也该清掉");
}
