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
    for flag in ["--schema", "--manifest", "--output", "--validate"] {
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
