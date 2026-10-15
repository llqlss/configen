//! CLI 进程级测试:真的跑二进制,验证退出码与输出.
//!
//! 纯函数层在 `cli_test.rs`.这一层测的是 `main.rs` 的**接线** —— 参数解析对了
//! 但接线错了(比如 `--validate` 忘了提前 return),只有真跑进程才看得出来.
//!
//! 这里刻意不测 Run 分支(那会真的打开窗口).

use std::process::Command;

use tempfile::tempdir;

fn configen() -> Command {
    Command::new(env!("CARGO_BIN_EXE_configen"))
}

#[test]
fn version_flag_prints_name_and_exits_zero() {
    let out = configen().arg("--version").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("configen"), "{stdout}");
}

/// help 必须列全新增旗标 —— 否则又是一个「文档没跟上」.
#[test]
fn help_lists_available_flags() {
    let out = configen().arg("--help").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    for flag in ["--schema", "--manifest", "--output", "--validate", "--log"] {
        assert!(stdout.contains(flag), "help 里缺 {flag}:\n{stdout}");
    }
}

#[test]
fn unknown_flag_exits_two() {
    let out = configen().arg("--bogus").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

/// 显式指定的 schema 不存在时必须直接失败,不能启动 GUI 再静默回退内置示例.
///
/// 若这条接线断了,本测试会挂起(窗口打开等不到退出)—— 挂起本身就是失败信号.
#[test]
fn nonexistent_schema_path_exits_two() {
    let out = configen()
        .args(["--schema", "/nonexistent/definitely-missing.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--schema"), "{stderr}");
}

#[test]
fn validate_good_schema_exits_zero() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("s.json");
    std::fs::write(
        &path,
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    )
    .unwrap();
    let out = configen().arg("--validate").arg(&path).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("OK"));
}

#[test]
fn validate_bad_schema_exits_one_with_diagnostic() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("s.json");
    std::fs::write(
        &path,
        r#"{"configs":[{"key":"bad","label":"B","type":"string_enum","default":"x","options":[]}]}"#,
    )
    .unwrap();
    let out = configen().arg("--validate").arg(&path).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("bad"), "诊断要指出是哪个字段:{stderr}");
}

#[test]
fn validate_missing_file_exits_two() {
    let out = configen()
        .args(["--validate", "/nonexistent/nope.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

/// 日志文件不存在时不能像 `--schema` 那样直接 exit(2),而应由 sink 创建它。
///
/// 这条同时守住两个接线:(1) `main.rs` 的存在性校验循环不能收编 `--log`;
/// (2) `log::init` 必须在那个循环**之前**跑 —— 否则文件根本不会出现。
///
/// 用**不存在的 schema** 触发退出:那条路径在 eframe 启动之前就返回了,
/// **不会开窗口**(与文件头的「刻意不测 Run 分支」一致)。
#[test]
fn log_flag_creates_the_file_and_does_not_require_it_to_exist() {
    let dir = tempdir().unwrap();
    let log = dir.path().join("nested").join("run.log");
    assert!(!log.exists());

    let out = configen()
        .args([
            "--log",
            log.to_str().unwrap(),
            "--schema",
            "/nonexistent/nope.json",
        ])
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--schema"),
        "错该算在 --schema 头上:{stderr}"
    );
    assert!(!stderr.contains("--log"), "--log 不该报任何错:{stderr}");
    assert!(
        log.exists(),
        "sink 应把父目录和文件都创建出来:{}",
        log.display()
    );
}

/// 日志位置不可写时必须静默降级,不能让启动凭空多出一条失败路径。
/// `/dev/null` 不是目录,`create_dir_all` 必然失败。
#[test]
fn unwritable_log_target_degrades_quietly() {
    let out = configen()
        .args([
            "--log",
            "/dev/null/nope.log",
            "--schema",
            "/nonexistent/nope.json",
        ])
        .output()
        .unwrap();
    // 仍然是 schema 引起的 exit(2);日志打不开不改变任何东西。
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--schema"), "{stderr}");
    assert!(!stderr.contains("panic"), "降级不能变成 panic:{stderr}");
}

/// `--log` 与 `--validate` 互斥;被拒时不该留下日志文件。
#[test]
fn log_conflicts_with_validate() {
    let dir = tempdir().unwrap();
    let log = dir.path().join("run.log");
    let out = configen()
        .args([
            "--log",
            log.to_str().unwrap(),
            "--validate",
            "/nonexistent/x.json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--log"), "{stderr}");
    assert!(!log.exists(), "互斥被拒时不该建出日志文件");
}

/// `CONFIGEN_LOG` 已废弃:设了就提示改用 `--log` / `manifest.log`,而**不是静默忽略**。
///
/// 静默忽略的后果是用户的日志毫无解释地消失 —— 这比"配置写错了还继续跑"更难排查。
#[test]
fn deprecated_configen_log_env_prints_a_warning() {
    let out = configen()
        .env("CONFIGEN_LOG", "1")
        .args(["--schema", "/nonexistent/nope.json"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("CONFIGEN_LOG") && stderr.contains("废弃"),
        "该有废弃提示:{stderr}"
    );
    assert!(
        stderr.contains("manifest"),
        "提示里要指出正确的替代位置:{stderr}"
    );
}

/// 同时给了 `--log` 时不再提示废弃 —— 日志照常落到 `--log` 的路径上,
/// 这时再说"你配的 CONFIGEN_LOG 没用"只会让人以为日志没生效.
#[test]
fn deprecated_env_warning_is_silent_when_log_flag_is_given() {
    let dir = tempdir().unwrap();
    let log = dir.path().join("run.log");
    let out = configen()
        .env("CONFIGEN_LOG", "1")
        .args([
            "--log",
            log.to_str().unwrap(),
            "--schema",
            "/nonexistent/nope.json",
        ])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("废弃"),
        "--log 在场时不该再报废弃:{stderr}"
    );
    assert!(log.exists(), "--log 的 sink 照常工作:{}", log.display());
}
