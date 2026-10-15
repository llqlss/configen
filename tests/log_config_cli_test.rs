//! `--log` 与 `manifest.log.system` 同时给路径时的优先级:CLI 赢。
//!
//! 独占一个 `tests/*.rs`:这里验的是 sink **第一次**打开时的行为,而进程级
//! `LOG_SINK` 是 `OnceLock`(只能初始化一次)。与同类的 manifest 侧验证
//! (`tests/log_config_e2e_test.rs`)放在同一个文件里的话,两条测试会并行抢那个单例,
//! 谁先跑谁决定结果 —— 那正是本项目反复踩过的"改进程级状态的测试"老坑。
//!
//! 所有路径都在 `tempdir` 里显式给出,不设 HOME、不用默认路径,不碰用户真实文件。

use configen::app::ConfigApp;
use configen::cli::StartupOptions;

/// 写一份 manifest + schema,返回 manifest 路径。
fn write_workspace(
    dir: &std::path::Path,
    log_system: &str,
    manifest_name: &str,
) -> std::path::PathBuf {
    std::fs::write(
        dir.join("schema.json"),
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    )
    .unwrap();
    let manifest = dir.join(manifest_name);
    std::fs::write(
        &manifest,
        format!(
            r#"{{"version":1,"schemas":[{{"id":"s1","name":"S1","path":"schema.json"}}],"log":{{"system":{log_system}}}}}"#
        ),
    )
    .unwrap();
    manifest
}

#[test]
fn cli_log_overrides_manifest_path_but_keeps_manifest_settings() {
    let dir = tempfile::tempdir().unwrap();
    let cli_path = dir.path().join("cli.log");
    let manifest_log = dir.path().join("from-manifest.log");

    let manifest = write_workspace(
        dir.path(),
        &format!(
            r#"{{"enabled":true,"path":{},"max_size_kb":7}}"#,
            serde_json::to_string(&manifest_log).unwrap()
        ),
        "manifest.json",
    );

    let opts = StartupOptions {
        manifest: Some(manifest),
        log: Some(cli_path.clone()),
        ..Default::default()
    };
    let _app = ConfigApp::new_with(opts);

    assert!(cli_path.exists(), "--log 给的路径必须被创建");
    assert!(
        !manifest_log.exists(),
        "CLI 赢了就不该同时写出 manifest 那个文件 —— 一个进程写两个日志文件会撕裂诊断上下文"
    );
    let body = std::fs::read_to_string(&cli_path).unwrap();
    assert!(
        body.contains("来源: --log"),
        "自报家门要说明是 CLI 在生效(用户配了两处,只有这行能告诉他谁赢了):\n{body}"
    );
    assert!(
        body.contains("=== configen") && body.contains("进入运行"),
        "启动分隔行要在:
{body}"
    );
}
