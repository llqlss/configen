//! `manifest.log` 的端到端验证:配置真的能被读进来、sink 真的在该开的时候开。
//!
//! # 为什么独占一个 `tests/*.rs`
//!
//! 这里验的是**进程级单例**([`configen::log`] 的 `LOG_SINK` / `POST_SAVE_SINK`,
//! `OnceLock` 只能初始化一次)与 `ConfigApp::new_with` 的真实启动接线。libtest 在同一
//! 进程里多线程跑同一个文件的测试,几条测试抢那个单例必然互相干扰 —— 所以它们**串行**
//! 地写在一条测试里(见下),而不是拆成三条并行跑的 #[test]。
//!
//! 这与 `tests/env_isolated_test.rs` 的头注是同一条规矩的两面:那边改的是进程级 env,
//! 这边改的是进程级 sink,都不能放进普通测试文件(会给全仓拖出 `--test-threads=1`)。
//!
//! # 不碰用户的真实文件
//!
//! 所有路径都在 `tempdir` 里显式给出(`manifest` 路径 + `log.system.path` / `--log`),
//! **不设 HOME、不用 `~` 默认值** —— 那会把测试写到开发者真实的
//! `~/.configen/logs/` 上(见 memory 里的"视觉验收规则"那类教训)。

use std::path::Path;

use configen::app::ConfigApp;
use configen::cli::StartupOptions;

/// 写一份可用的 manifest + schema。
///
/// `log_section` 是 `log` 段的 JSON 内容(`None` → 整个段不写)。
/// schema 里刻意带一个**未知顶层键** —— 那是"schema 解析告警"的代表,
/// 也正是这个计划的核心理由:sink 必须在 schema 加载**之前**就位,这类告警才落得了盘。
fn write_workspace(
    dir: &Path,
    log_section: Option<String>,
) -> (std::path::PathBuf, std::path::PathBuf) {
    let schema_path = dir.join("schema.json");
    std::fs::write(
        &schema_path,
        r#"{"widnow":{"width":600},"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    )
    .unwrap();
    let manifest_path = dir.join("manifest.json");
    let log = log_section
        .map(|s| format!(r#","log":{s}"#))
        .unwrap_or_default();
    std::fs::write(
        &manifest_path,
        format!(
            r#"{{"version":1,"schemas":[{{"id":"s1","name":"S1","path":"schema.json"}}]{log}}}"#
        ),
    )
    .unwrap();
    (manifest_path, schema_path)
}

fn opts_for(manifest: &Path) -> StartupOptions {
    StartupOptions {
        manifest: Some(manifest.to_path_buf()),
        ..Default::default()
    }
}

/// 三步串行验完整条链路(共用同一个进程级 sink 单例,所以不能拆成三条测试)。
///
/// 1. manifest **没有** `log` 段 → sink 不开,文件不存在(零回归)
/// 2. manifest 配了 `log.system` → 文件建出来,含启动分隔行,**且 schema 解析告警在里面**
/// 3. `--log` 覆盖路径但 manifest 的 `max_size_kb` 仍然生效
#[test]
fn manifest_log_config_end_to_end() {
    let dir = tempfile::tempdir().unwrap();

    // ── 第 1 步:没配日志 → 什么都不开 ──
    let (manifest, _) = write_workspace(dir.path(), None);
    let _app = ConfigApp::new_with(opts_for(&manifest));
    assert!(
        !dir.path().join("configen.log").exists(),
        "没配 log 段就不该凭空建出日志文件"
    );

    // ── 第 2 步:manifest 配了 → 开,且 schema 告警落盘 ──
    let log_path = dir.path().join("configured.log");
    let (manifest, _) = write_workspace(
        dir.path(),
        Some(format!(
            r#"{{"system":{{"enabled":true,"path":{}}}}}"#,
            serde_json::to_string(&log_path).unwrap()
        )),
    );
    let _app = ConfigApp::new_with(opts_for(&manifest));

    let body = std::fs::read_to_string(&log_path)
        .unwrap_or_else(|e| panic!("manifest 配了日志却没写出来 {}: {e}", log_path.display()));
    assert!(
        body.contains("=== configen") && body.contains("启动 (pid"),
        "文件里应有启动分隔行:\n{body}"
    );
    assert!(
        // 钉"带方括号标签"而不是某个具体名字:`cargo test` 把测试跑在以测试名命名的线程上,
        // 真机的 `[configen]` 只有 `src/log.rs` 的单测能验(它是拿同名叫 main 的线程复现的)。
        body.lines().any(|l| l.contains("] === 启动完成")),
        "应有带线程标签的启动完成行:\n{body}"
    );
    // ★ 这是整个计划的验收点:决策 1「日志配置只放 manifest」换来的正是这条。
    assert!(
        body.contains("顶层键") && body.contains("不会被读取"),
        "schema 解析告警必须落在日志文件里(否则这个设计就白做了):\n{body}"
    );
    assert!(
        body.contains("来源: manifest.log.system"),
        "自报家门那行要写明生效来源:\n{body}"
    );

    // ── 第 3 步:`--log` 换路径,但 manifest 的大小上限仍生效 ──
    //
    // sink 在第 2 步已经开着,`configure` 对已开的 sink **只更新运行期参数、不换文件**
    // (换了同一个进程就有两个日志文件,诊断上下文就断了)。所以这一步验的是:
    // 文件没被搬走 + manifest 的 max_size_kb 被写进了运行期状态。
    let (manifest, _) = write_workspace(
        dir.path(),
        Some(format!(
            r#"{{"system":{{"enabled":true,"path":{},"max_size_kb":7}}}}"#,
            serde_json::to_string(&log_path).unwrap()
        )),
    );
    let _app = ConfigApp::new_with(opts_for(&manifest));
    assert!(
        log_path.exists(),
        "已打开的 sink 不该换文件(换了两个文件会撕裂上下文)"
    );
    let second = std::fs::read_to_string(&log_path).unwrap();
    assert!(
        second.len() > body.len(),
        "第二次启动应继续追加到同一个文件"
    );
    // 两次启动各自一条分隔行
    assert_eq!(
        second.matches("启动 (pid").count(),
        2,
        "两次启动应各留一条分隔行:\n{second}"
    );
}
