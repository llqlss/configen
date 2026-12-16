//! CLI 进程级测试:真的跑二进制,验证退出码与输出.
//!
//! 纯函数层在 `cli_test.rs`.这一层测的是 `main.rs` 的**接线** —— 参数解析对了
//! 但接线错了(比如 `validate` 忘了提前 return),只有真跑进程才看得出来.
//!
//! 这里刻意不测 Run 分支的成功路径(那会真的打开窗口);`form` 的启动期错误路径
//! 在开窗之前就退出,所以照测.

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

/// 根 help 必须列出全部子命令;子命令自己的 flags 在各自的 `--help` 里.
#[test]
fn help_lists_commands_and_flags() {
    let out = configen().arg("--help").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    for cmd in [
        "edit",
        "form",
        "validate",
        "completion",
        "keys",
        "dump",
        "version",
    ] {
        assert!(stdout.contains(cmd), "help 里缺 {cmd}:\n{stdout}");
    }

    let out = configen().args(["edit", "--help"]).output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    for flag in ["--manifest", "--output", "--log"] {
        assert!(stdout.contains(flag), "edit help 里缺 {flag}:\n{stdout}");
    }
}

/// `install-cli` 的接线:测试二进制不在 .app 内,必须在弹任何提权框之前就拒绝.
#[test]
fn install_cli_refuses_binary_outside_app_bundle() {
    let out = configen().arg("install-cli").output().unwrap();
    assert_eq!(out.status.code(), Some(1), "被拒绝时退出码必须是 1");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("不在 .app 包内"), "{stderr}");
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
        .args(["edit", "/nonexistent/definitely-missing.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("schema"), "{stderr}");
}

/// `edit` 对「存在但读不了」的显式路径必须在开窗前 exit(2).
///
/// 2026-11-06 实测:无权限文件被 `load_schema_for` 的读错误回退接住后**照常开窗**,
/// 脚本把窗口当终点就永远挂住.若这条测试挂住(而不是 fail)说明窗口又开了 —— 回归.
#[cfg(unix)]
#[test]
fn unreadable_schema_path_exits_two() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir().unwrap();
    let path = dir.path().join("s.json");
    std::fs::write(&path, r#"{"configs":[]}"#).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let out = configen().arg("edit").arg(&path).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("无法读取 schema"), "{stderr}");
    assert!(stderr.contains("s.json"), "错误要含路径:{stderr}");
}

/// 显式 `--manifest` 读不了(无权限)同契约:不回退默认 manifest 开窗.
#[cfg(unix)]
#[test]
fn unreadable_manifest_path_exits_two() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir().unwrap();
    let path = dir.path().join("m.toml");
    std::fs::write(&path, "version = 1\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let out = configen()
        .args(["edit", "--manifest"])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("无法读取 manifest"), "{stderr}");
    assert!(stderr.contains("m.toml"), "{stderr}");
}

/// 非 UTF-8 的 schema 也是读错误(InvalidData),同样在开窗前拦截.
#[test]
fn non_utf8_schema_path_exits_two() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("s.json");
    std::fs::write(&path, [0xffu8, 0xfeu8]).unwrap();
    let out = configen().arg("edit").arg(&path).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("无法读取 schema"), "{stderr}");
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
    let out = configen().arg("validate").arg(&path).output().unwrap();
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
    let out = configen().arg("validate").arg(&path).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("bad"), "诊断要指出是哪个字段:{stderr}");
}

#[test]
fn validate_missing_file_exits_two() {
    let out = configen()
        .args(["validate", "/nonexistent/nope.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn validate_strict_fails_on_warnings_only() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("s.json");
    // `hide_open_button` 已废弃:只出 warning,不出 error.
    std::fs::write(
        &path,
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}],
            "ui":{"hide_open_button":true}}"#,
    )
    .unwrap();
    let lenient = configen().arg("validate").arg(&path).output().unwrap();
    assert_eq!(lenient.status.code(), Some(0), "默认警告不拦");
    let strict = configen()
        .args(["validate", "--strict"])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(strict.status.code(), Some(1), "--strict 下警告算失败");
    assert!(
        String::from_utf8_lossy(&strict.stdout).is_empty(),
        "不该再报 OK"
    );
}

#[test]
fn validate_multiple_files_takes_the_worst_exit_code() {
    let dir = tempdir().unwrap();
    let good = dir.path().join("good.json");
    let bad = dir.path().join("bad.json");
    std::fs::write(
        &good,
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    )
    .unwrap();
    std::fs::write(
        &bad,
        r#"{"configs":[{"key":"bad","label":"B","type":"string_enum","default":"x","options":[]}]}"#,
    )
    .unwrap();

    let out = configen()
        .args(["validate", good.to_str().unwrap(), bad.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    // 多文件时最后要给一行总账,否则逐文件的 OK / 失败行读到末尾也没有结论.
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("共 2 个文件:1 通过 / 1 失败"),
        "缺总账行:{stdout}"
    );

    // 读不到优先于内容非法.
    let out = configen()
        .args(["validate", good.to_str().unwrap(), "/nonexistent/nope.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("1 通过 / 1 读不到"),
        "读不到也要进总账:{stdout}"
    );
}

#[test]
fn validate_json_keeps_single_file_object_and_uses_array_for_many() {
    let dir = tempdir().unwrap();
    let a = dir.path().join("a.json");
    let b = dir.path().join("b.json");
    let body = r#"{"configs":[{"key":"x","label":"X","type":"boolean","default":true}]}"#;
    std::fs::write(&a, body).unwrap();
    std::fs::write(&b, body).unwrap();

    let out = configen()
        .args(["validate", "--json", a.to_str().unwrap()])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("单文件应是 JSON 对象");
    assert!(v.is_object(), "{v}");

    let out = configen()
        .args([
            "validate",
            "--json",
            a.to_str().unwrap(),
            b.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("多文件应是 JSON 数组");
    assert!(v.is_array(), "{v}");
    assert_eq!(v.as_array().unwrap().len(), 2);
}

/// 日志文件不存在时不能像 schema 那样直接 exit(2),而应由 sink 创建它.
///
/// 这条同时守住两个接线:(1) `main.rs` 的存在性校验循环不能收编 `--log`;
/// (2) `log::init` 必须在那个循环**之前**跑 —— 否则文件根本不会出现.
///
/// 用**不存在的 schema** 触发退出:那条路径在 eframe 启动之前就返回了,
/// **不会开窗口**(与文件头的「刻意不测 Run 分支」一致).
#[test]
fn log_flag_creates_the_file_and_does_not_require_it_to_exist() {
    let dir = tempdir().unwrap();
    let log = dir.path().join("nested").join("run.log");
    assert!(!log.exists());

    let out = configen()
        .args([
            "edit",
            "--log",
            log.to_str().unwrap(),
            "/nonexistent/nope.json",
        ])
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("--log"), "--log 不该报任何错:{stderr}");
    assert!(
        log.exists(),
        "sink 应把父目录和文件都创建出来:{}",
        log.display()
    );
}

/// 日志位置不可写时必须静默降级,不能让启动凭空多出一条失败路径.
/// `/dev/null` 不是目录,`create_dir_all` 必然失败.
#[test]
fn unwritable_log_target_degrades_quietly() {
    let out = configen()
        .args([
            "edit",
            "--log",
            "/dev/null/nope.log",
            "/nonexistent/nope.json",
        ])
        .output()
        .unwrap();
    // 仍然是 schema 引起的 exit(2);日志打不开不改变任何东西.
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("schema"), "{stderr}");
    assert!(!stderr.contains("panic"), "降级不能变成 panic:{stderr}");
}

/// `--log` 只属于 edit / form;validate 不接受它,被拒时也不该留下日志文件.
#[test]
fn log_is_not_accepted_by_validate() {
    let dir = tempdir().unwrap();
    let log = dir.path().join("run.log");
    let out = configen()
        .args([
            "validate",
            "--log",
            log.to_str().unwrap(),
            "/nonexistent/x.json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--log"), "{stderr}");
    assert!(!log.exists(), "被拒时不该建出日志文件");
}

#[test]
fn completion_prints_a_script() {
    let out = configen().args(["completion", "zsh"]).output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("configen"), "{stdout}");
}

/// form 的闸门:坏 schema 必须在**开窗前**就以 2 退出,否则脚本会拿到示例表单.
#[test]
fn form_bad_schema_exits_two_without_stdout() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("bad.json");
    std::fs::write(
        &path,
        r#"{"configs":[{"key":"bad","label":"B","type":"string_enum","default":"x","options":[]}]}"#,
    )
    .unwrap();

    let out = configen()
        .args(["form", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty(), "坏 schema 不该有输出");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("error"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn form_missing_schema_exits_two() {
    let out = configen()
        .args(["form", "/nonexistent/definitely-missing.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

#[test]
fn keys_prints_tsv_and_exits_zero() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("s.json");
    std::fs::write(
        &path,
        r#"{"configs":[
            {"key":"name","label":"N","type":"string","default":"abc"},
            {"key":"age","label":"A","type":"integer","default":1}
        ]}"#,
    )
    .unwrap();
    let out = configen().arg("keys").arg(&path).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "name\tstring\t\"abc\"\nage\tinteger\t1\n"
    );
}

#[test]
fn dump_merges_output_file_over_defaults() {
    let dir = tempdir().unwrap();
    let out_path = dir.path().join("out.json");
    std::fs::write(&out_path, r#"{"name":"override"}"#).unwrap();
    let schema = dir.path().join("s.json");
    std::fs::write(
        &schema,
        format!(
            r#"{{"configs":[
                {{"key":"name","label":"N","type":"string","default":"abc"}},
                {{"key":"age","label":"A","type":"integer","default":1}}
            ],"output":{{"path":"{}"}}}}"#,
            out_path.display()
        ),
    )
    .unwrap();
    let out = configen().arg("dump").arg(&schema).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"name\": \"override\""), "{stdout}");
    assert!(stdout.contains("\"age\": 1"), "{stdout}");
}

/// output 文件坏了:stdout 给默认值,但必须在 stderr 说一声 —— 否则脚本会把
/// 默认值当成文件里的生效值,一句话都不响.
#[test]
fn dump_warns_on_stderr_when_output_is_unreadable() {
    let dir = tempdir().unwrap();
    let out_path = dir.path().join("out.json");
    std::fs::write(&out_path, "{ 这不是 JSON").unwrap();
    let schema = dir.path().join("s.json");
    std::fs::write(
        &schema,
        format!(
            r#"{{"configs":[{{"key":"name","label":"N","type":"string","default":"abc"}}],
                "output":{{"path":"{}"}}}}"#,
            out_path.display()
        ),
    )
    .unwrap();
    let out = configen().arg("dump").arg(&schema).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "回退默认不算失败");
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"name\": \"abc\""));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("warning:"),
        "回退要说出来:{:?}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn dump_rejects_manifest_with_exit_two() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("m.json");
    std::fs::write(&path, r#"{"version":1,"schemas":[]}"#).unwrap();
    let out = configen().arg("dump").arg(&path).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

/// 报错要顺手指路:用户拿 manifest 来跑 keys/dump,下一步一定是去找里面某个
/// schema 的路径.只丢一句「不是 schema」等于把人晾在原地.
#[test]
fn manifest_error_lists_the_declared_schemas() {
    let dir = tempdir().unwrap();
    let manifest = dir.path().join("m.json");
    std::fs::write(
        &manifest,
        r#"{"version":1,"schemas":[
            {"id":"main","name":"Main","path":"schema.main.json"},
            {"id":"dev","name":"Dev","path":"schema.dev.json"}
        ]}"#,
    )
    .unwrap();
    let out = configen().arg("keys").arg(&manifest).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    for needle in ["main", "dev", "schema.main.json", "schema.dev.json"] {
        assert!(stderr.contains(needle), "stderr 缺 {needle}:{stderr}");
    }
}

/// `configen keys big.json | head` 是正常用法:读端提前关闭后,进程不能 panic.
#[test]
fn closed_stdout_pipe_does_not_panic() {
    use std::io::Read;
    use std::process::Stdio;

    let dir = tempdir().unwrap();
    let path = dir.path().join("s.json");
    let items: Vec<String> = (0..20000)
        .map(|i| format!(r#"{{"key":"k{i}","label":"L","type":"string","default":"v"}}"#))
        .collect();
    std::fs::write(&path, format!(r#"{{"configs":[{}]}}"#, items.join(","))).unwrap();

    let mut child = configen()
        .arg("keys")
        .arg(&path)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut buf = [0u8; 64];
    let _ = stdout.read(&mut buf);
    drop(stdout);
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(0), "EPIPE 不该让进程以非 0 退出");
}

/// `check` 的三种结局:没问题 / 有问题 / 压根没得查.
#[test]
fn check_reports_problems_with_exit_codes() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let schema = dir.path().join("s.json");
    std::fs::write(
        &schema,
        format!(
            r#"{{"configs":[{{"key":"name","label":"N","type":"string","default":"abc"}}],
                "output":{{"path":"{}"}}}}"#,
            out.display()
        ),
    )
    .unwrap();

    // 干净:退出码 0,stdout 只有 OK 行.
    std::fs::write(&out, r#"{"name":"x"}"#).unwrap();
    let clean = configen().arg("check").arg(&schema).output().unwrap();
    assert_eq!(clean.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&clean.stdout).starts_with("OK"));

    // 键名写错:退出码 1,并且要把那个键名点出来.
    std::fs::write(&out, r#"{"nmae":"x"}"#).unwrap();
    let bad = configen().arg("check").arg(&schema).output().unwrap();
    assert_eq!(bad.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&bad.stdout);
    assert!(stdout.contains("nmae"), "{stdout}");
    assert!(stdout.contains("1 项不会生效"), "{stdout}");

    // 配置文件还不存在:没得查,退出码 2.
    std::fs::remove_file(&out).unwrap();
    let missing = configen().arg("check").arg(&schema).output().unwrap();
    assert_eq!(missing.status.code(), Some(2));
}

/// `check --json`:形状与 `validate --json` 对齐,CI 不必解析中文行.
#[test]
fn check_json_reports_problems_and_errors() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    let schema = dir.path().join("s.json");
    std::fs::write(
        &schema,
        format!(
            r#"{{"configs":[{{"key":"name","label":"N","type":"string","default":"abc"}}],
                "output":{{"path":"{}"}}}}"#,
            out.display()
        ),
    )
    .unwrap();
    std::fs::write(&out, r#"{"nmae":"x"}"#).unwrap();

    let bad = configen()
        .args(["check", "--json"])
        .arg(&schema)
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(1));
    let payload: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&bad.stdout).trim()).unwrap();
    assert_eq!(payload["ok"], false);
    assert_eq!(payload["error"], serde_json::Value::Null);
    assert_eq!(payload["problems"].as_array().unwrap().len(), 1);

    // 检查本身跑不起来(配置文件不存在):仍是 JSON,退出码 2.
    std::fs::remove_file(&out).unwrap();
    let missing = configen()
        .args(["check", "--json"])
        .arg(&schema)
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2));
    let payload: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&missing.stdout).trim()).unwrap();
    assert_eq!(payload["ok"], false);
    assert!(payload["error"].as_str().unwrap().contains("读取"));
    assert_eq!(payload["problems"].as_array().unwrap().len(), 0);
}

/// 误用时的报错要自己说清楚是哪个文件、错在哪 —— 目录当成 schema、文件根本不是 JSON.
#[test]
fn schema_misuse_errors_name_the_file() {
    let dir = tempdir().unwrap();

    // 目录:不能把 OS 的英文 "Is a directory" 直接甩给用户.
    let out = configen().args(["keys"]).arg(dir.path()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("是目录"), "{stderr}");

    // edit / form 的启动检查同样要分清「目录」和「不存在」.
    let out = configen().args(["form"]).arg(dir.path()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("是目录"),
        "form 对目录要说清楚"
    );

    // 坏文件:lint 的行文本身不带文件名,报错开头要补上.
    let junk = dir.path().join("junk.json");
    std::fs::write(&junk, "not json at all").unwrap();
    for cmd in ["keys", "dump", "check"] {
        let out = configen().arg(cmd).arg(&junk).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{cmd}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("junk.json"),
            "{cmd} 报错没点明文件:{stderr}"
        );
    }
}

/// `check --file`:schema 没有 output 段也能查一份外部配置.
#[test]
fn check_file_flag_targets_another_config() {
    let dir = tempdir().unwrap();
    let schema = dir.path().join("s.json");
    std::fs::write(
        &schema,
        r#"{"configs":[{"key":"name","label":"N","type":"string","default":"abc"}]}"#,
    )
    .unwrap();
    let other = dir.path().join("deployed.toml");
    std::fs::write(&other, "nmae = \"x\"\n").unwrap();

    let out = configen()
        .args(["check"])
        .arg(&schema)
        .arg("--file")
        .arg(&other)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("nmae"), "{stdout}");

    // 不给 --file 且 schema 没有 output 段:没得查,退出码 2.
    let bare = configen().arg("check").arg(&schema).output().unwrap();
    assert_eq!(bare.status.code(), Some(2));
}

/// `dump --defaults`:给的是干净模板,不受 output 文件里已有值影响.
#[test]
fn dump_defaults_prints_a_clean_template() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("out.json");
    std::fs::write(&out, r#"{"name":"override"}"#).unwrap();
    let schema = dir.path().join("s.json");
    std::fs::write(
        &schema,
        format!(
            r#"{{"configs":[{{"key":"name","label":"N","type":"string","default":"abc"}}],
                "output":{{"path":"{}"}}}}"#,
            out.display()
        ),
    )
    .unwrap();

    let merged = configen().arg("dump").arg(&schema).output().unwrap();
    assert!(String::from_utf8_lossy(&merged.stdout).contains("override"));

    let clean = configen()
        .args(["dump", "--defaults"])
        .arg(&schema)
        .output()
        .unwrap();
    assert_eq!(clean.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&clean.stdout);
    assert!(stdout.contains("\"abc\""), "{stdout}");
    assert!(!stdout.contains("override"), "{stdout}");
}

/// `check` 的 OK 行必须指向**被检查的配置文件**,不是 schema —— 看日志的人靠这行
/// 判断哪份文件验过了.
#[test]
fn check_ok_line_names_the_file_it_checked() {
    let dir = tempdir().unwrap();
    let schema = dir.path().join("s.json");
    std::fs::write(
        &schema,
        r#"{"configs":[{"key":"name","label":"N","type":"string","default":"abc"}]}"#,
    )
    .unwrap();
    let other = dir.path().join("deployed.toml");
    std::fs::write(&other, "name = \"x\"\n").unwrap();

    let out = configen()
        .args(["check"])
        .arg(&schema)
        .arg("--file")
        .arg(&other)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("deployed.toml"),
        "OK 行要指向配置文件:{stdout}"
    );
    assert!(
        !stdout.contains("s.json"),
        "OK 行不能拿 schema 顶替:{stdout}"
    );
}

/// `output.path` 是目录:不能当成「文件不存在」静默输出默认值 —— `check` 对同一份
/// schema 会报读不出来,`dump` 也得在 stderr 说一声.
#[test]
fn dump_warns_when_output_path_is_a_directory() {
    let dir = tempdir().unwrap();
    let schema = dir.path().join("s.json");
    std::fs::write(
        &schema,
        format!(
            r#"{{"configs":[{{"key":"name","label":"N","type":"string","default":"abc"}}],
                "output":{{"path":{}}}}}"#,
            serde_json::to_string(dir.path().to_str().unwrap()).unwrap()
        ),
    )
    .unwrap();

    let out = configen().arg("dump").arg(&schema).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"abc\""));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("warning:"), "目录读不出来要警告:{stderr}");
}

/// `dump` 的相对 output 必须按 schema 目录解析,不能按进程 cwd.
///
/// 纯函数层已有 `resolve_schema_output_path` 单测;这里测 `run_dump` 的接线,
/// 因为从别的目录调用是最容易漏掉的用户路径.
#[test]
fn dump_resolves_relative_output_against_schema_dir() {
    let dir = tempdir().unwrap();
    let schema_dir = dir.path().join("schemas");
    std::fs::create_dir_all(&schema_dir).unwrap();
    let schema_path = schema_dir.join("schema.json");
    std::fs::write(
        &schema_path,
        r#"{"output":{"path":"out.json","format":"json"},"configs":[
            {"key":"name","label":"Name","type":"string","default":"fallback"}
        ]}"#,
    )
    .unwrap();
    std::fs::write(schema_dir.join("out.json"), r#"{"name":"from-disk"}"#).unwrap();

    let out = configen()
        .current_dir(dir.path())
        .args(["dump", schema_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"from-disk\""), "{stdout}");
    assert!(!stdout.contains("\"fallback\""), "{stdout}");
}

/// `set` 的相对 output 同样必须落 schema 目录,不能落到调用者 cwd.
#[test]
fn set_writes_relative_output_next_to_schema() {
    let dir = tempdir().unwrap();
    let schema_dir = dir.path().join("schemas");
    std::fs::create_dir_all(&schema_dir).unwrap();
    std::fs::write(
        schema_dir.join("schema.json"),
        r#"{"output":{"path":"out.json","format":"json"},"configs":[
            {"key":"name","label":"Name","type":"string","default":"x"}
        ]}"#,
    )
    .unwrap();

    let out = configen()
        .current_dir(dir.path())
        .args(["set", "schemas/schema.json", "name=changed"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);
    assert!(!dir.path().join("out.json").exists(), "不应写到 cwd");
    let written = std::fs::read_to_string(schema_dir.join("out.json")).unwrap();
    assert!(written.contains("\"changed\""), "{written}");
}

/// `history` 的相对 output 必须按 schema 目录找 `.configen-history`,不能按 cwd.
#[test]
fn history_lists_backups_next_to_schema_output() {
    let dir = tempdir().unwrap();
    let schema_dir = dir.path().join("schemas");
    std::fs::create_dir_all(&schema_dir).unwrap();
    std::fs::write(
        schema_dir.join("schema.json"),
        r#"{"output":{"path":"out.json","format":"json","history":true},"configs":[
            {"key":"name","label":"Name","type":"string","default":"x"}
        ]}"#,
    )
    .unwrap();
    std::fs::write(schema_dir.join("out.json"), r#"{"name":"old"}"#).unwrap();

    // 第一次写盘产生 old 的备份.
    let out = configen()
        .current_dir(dir.path())
        .args(["set", "schemas/schema.json", "name=new"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);

    let out = configen()
        .current_dir(dir.path())
        .args(["history", "schemas/schema.json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(".configen-history"), "{stdout}");
    assert!(stdout.contains("out.json"), "{stdout}");
    assert!(
        !dir.path().join(".configen-history").exists(),
        "不应在 cwd 建 history"
    );
}

/// `check` 的相对 output 必须按 schema 目录找文件,而不是 cwd.
#[test]
fn check_reads_relative_output_next_to_schema() {
    let dir = tempdir().unwrap();
    let schema_dir = dir.path().join("schemas");
    std::fs::create_dir_all(&schema_dir).unwrap();
    std::fs::write(
        schema_dir.join("schema.json"),
        r#"{"output":{"path":"out.json","format":"json"},"configs":[
            {"key":"name","label":"Name","type":"string","default":"x"}
        ]}"#,
    )
    .unwrap();
    std::fs::write(schema_dir.join("out.json"), r#"{"name":123,"extra":"x"}"#).unwrap();

    let out = configen()
        .current_dir(dir.path())
        .args(["check", "schemas/schema.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{:?}", out);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("name"), "{text}");
    assert!(text.contains("extra"), "{text}");
}

/// `doctor` 的相对 output 也必须按 schema 目录解析.
#[test]
fn doctor_reports_relative_output_next_to_schema() {
    let dir = tempdir().unwrap();
    let schema_dir = dir.path().join("schemas");
    std::fs::create_dir_all(&schema_dir).unwrap();
    std::fs::write(
        schema_dir.join("schema.json"),
        r#"{"output":{"path":"out.json","format":"json"},"configs":[
            {"key":"name","label":"Name","type":"string","default":"x"}
        ]}"#,
    )
    .unwrap();
    std::fs::write(schema_dir.join("out.json"), r#"{"name":"ok"}"#).unwrap();

    let out = configen()
        .current_dir(dir.path())
        .args(["doctor", "schemas/schema.json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("schemas/out.json"), "{stdout}");
    assert!(stdout.contains("已存在"), "{stdout}");
}

#[test]
fn doctor_invalid_schema_exits_two_without_fallback_report() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("schema.json"), "{ not json").unwrap();

    let out = configen()
        .current_dir(dir.path())
        .args(["doctor", "schema.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("解析 schema 失败"), "{stderr}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!stdout.contains("source: builtin"), "{stdout}");
    assert!(!stdout.contains("parse: ok"), "{stdout}");
}

/// `CONFIGEN_TRUST_ACTIONS=1` 必须让隐式发现的 schema 获得 action 信任.
#[test]
fn doctor_trust_env_authorizes_implicit_schema() {
    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("schema.json"),
        r#"{"output":{"path":"out.json","format":"json"},"configs":[
            {"key":"name","label":"Name","type":"string","default":"x"}
        ]}"#,
    )
    .unwrap();

    let denied = configen()
        .current_dir(dir.path())
        .env_remove("CONFIGEN_SCHEMA")
        .env_remove("CONFIGEN_MANIFEST")
        .env_remove("CONFIGEN_NO_ACTIONS")
        .env_remove("CONFIGEN_TRUST_ACTIONS")
        .args(["doctor"])
        .output()
        .unwrap();
    assert!(denied.status.success(), "{denied:?}");
    let text = String::from_utf8_lossy(&denied.stdout);
    assert!(text.contains("actions trust: denied"), "{text}");

    let trusted = configen()
        .current_dir(dir.path())
        .env_remove("CONFIGEN_SCHEMA")
        .env_remove("CONFIGEN_MANIFEST")
        .env_remove("CONFIGEN_NO_ACTIONS")
        .env("CONFIGEN_TRUST_ACTIONS", "1")
        .args(["doctor"])
        .output()
        .unwrap();
    assert!(trusted.status.success(), "{trusted:?}");
    let text = String::from_utf8_lossy(&trusted.stdout);
    assert!(text.contains("actions trust: trusted"), "{text}");
}

/// `history --restore` 也必须恢复 schema 目录下的相对 output.
#[test]
fn history_restores_relative_output_next_to_schema() {
    let dir = tempdir().unwrap();
    let schema_dir = dir.path().join("schemas");
    std::fs::create_dir_all(&schema_dir).unwrap();
    std::fs::write(
        schema_dir.join("schema.json"),
        r#"{"output":{"path":"out.json","format":"json","history":true},"configs":[
            {"key":"name","label":"Name","type":"string","default":"x"}
        ]}"#,
    )
    .unwrap();
    std::fs::write(schema_dir.join("out.json"), r#"{"name":"old"}"#).unwrap();

    let out = configen()
        .current_dir(dir.path())
        .args(["set", "schemas/schema.json", "name=new"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);

    let listed = configen()
        .current_dir(dir.path())
        .args(["history", "schemas/schema.json", "--json"])
        .output()
        .unwrap();
    assert!(listed.status.success(), "{:?}", listed);
    let rows: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    let backup = rows["backups"][0]["path"].as_str().unwrap();

    let out = configen()
        .current_dir(dir.path())
        .args(["history", "schemas/schema.json", "--restore", backup])
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);
    let restored = std::fs::read_to_string(schema_dir.join("out.json")).unwrap();
    assert!(restored.contains("\"old\""), "{restored}");
}

/// `test --list --json` 应输出 JSON 数组,而不是纯文本行;脚本需要稳定的机器格式.
#[test]
fn test_list_json_emits_an_array() {
    let dir = tempdir().unwrap();
    let schema = dir.path().join("schema.json");
    std::fs::write(
        &schema,
        r#"{"configs":[{"key":"name","label":"Name","type":"string","default":"x"}]}"#,
    )
    .unwrap();
    let cases = dir.path().join("cases.toml");
    std::fs::write(
        &cases,
        r#"version = 1
[[case]]
name = "one"
[[case]]
name = "two"
"#,
    )
    .unwrap();

    let out = configen()
        .args([
            "test",
            schema.to_str().unwrap(),
            "--cases",
            cases.to_str().unwrap(),
            "--list",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value, serde_json::json!(["one", "two"]));
}

/// 从别的目录用相对路径跑 `test` 时, `${output_path}` 必须是绝对路径.
///
/// 否则 `WhenEnv` 会拿案例目录再拼一次相对 output,变成 `schemas/schemas/out.json`.
#[test]
fn test_action_output_path_is_absolute_from_another_dir() {
    let dir = tempdir().unwrap();
    let schema_dir = dir.path().join("schemas");
    std::fs::create_dir_all(&schema_dir).unwrap();
    std::fs::write(
        schema_dir.join("schema.json"),
        r#"{
          "output": {"path": "out.json", "format": "json"},
          "configs": [{"key": "name", "label": "Name", "type": "string", "default": "x"}],
          "actions": {
            "deploy": {
              "trigger": "load",
              "when": {"file_exists": "${output_path}"},
              "commands": [{"command": "echo deploy"}]
            }
          }
        }"#,
    )
    .unwrap();
    std::fs::write(schema_dir.join("out.json"), r#"{"name":"x"}"#).unwrap();
    std::fs::write(
        schema_dir.join("cases.toml"),
        r#"version = 1

[[case]]
name = "output exists"
expect_actions = ["deploy"]
"#,
    )
    .unwrap();

    let out = configen()
        .current_dir(dir.path())
        .args([
            "test",
            "schemas/schema.json",
            "--cases",
            "schemas/cases.toml",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);
}

/// 只传 `--output` 时 schema 走隐式发现;如果发现的就是 output 自己,
/// 保存会把 schema 覆盖成配置,必须在开窗前拒绝.
#[test]
fn output_guard_also_covers_auto_discovered_schema() {
    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("schema.json"),
        r#"{"configs":[{"key":"name","label":"Name","type":"string","default":"x"}]}"#,
    )
    .unwrap();
    let out = configen()
        .current_dir(dir.path())
        .args(["edit", "--output", "schema.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("自动发现的 schema"), "{stderr}");
}

/// `--log` 指向 schema 时,日志 sink 会破坏 schema;必须开窗前拒绝.
#[test]
fn log_guard_rejects_schema_target() {
    let dir = tempdir().unwrap();
    let schema = dir.path().join("schema.json");
    std::fs::write(
        &schema,
        r#"{"configs":[{"key":"name","label":"Name","type":"string","default":"x"}]}"#,
    )
    .unwrap();
    let out = configen()
        .args([
            "edit",
            schema.to_str().unwrap(),
            "--log",
            schema.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--log 不能与 schema"), "{stderr}");
}

/// 空目录里 `--output schema.json` 虽然当前没有 schema,但会创建一个,
/// 下次启动就会被隐式发现成 schema;必须在创建前拒绝.
#[test]
fn output_guard_rejects_future_schema_candidate() {
    let dir = tempdir().unwrap();
    let out = configen()
        .current_dir(dir.path())
        .args(["edit", "--output", "schema.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("自动发现的 schema"), "{stderr}");
}

/// `--output` 与默认/环境 manifest 同路径时,虽然 manifest 内容不会被读,
/// 但后续自动保存仍会把 manifest 覆盖成配置;必须在写盘前拒绝.
#[test]
fn output_guard_rejects_default_manifest_candidate() {
    let dir = tempdir().unwrap();
    let out = configen()
        .current_dir(dir.path())
        .args(["edit", "--output", "manifest.toml"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("自动发现的 manifest"), "{stderr}");
}

/// `newdir/../schema.json` 的 `newdir` 尚不存在:canonicalize 不会归一化,
/// 但写盘会先建目录再 rename,最终仍落到 schema.json.守卫必须词法归一化.
/// 显式 schema 时默认 manifest 不会被本次启动读取,但同名 output 仍会被
/// 下一次启动当成 manifest;守卫必须保持保守.
#[test]
fn output_guard_rejects_default_manifest_even_with_explicit_schema() {
    let dir = tempdir().unwrap();
    let schema = dir.path().join("schema.json");
    std::fs::write(&schema, r#"{"configs":[]}"#).unwrap();
    std::fs::write(
        dir.path().join("manifest.toml"),
        "version = 1\nschemas = []\n",
    )
    .unwrap();

    let out = configen()
        .current_dir(dir.path())
        .args([
            "edit",
            schema.to_str().unwrap(),
            "--output",
            "manifest.toml",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("自动发现的 manifest"), "{stderr}");
}

#[test]
fn output_guard_normalizes_dotdot_through_missing_dir() {
    let dir = tempdir().unwrap();
    let out = configen()
        .current_dir(dir.path())
        .args(["edit", "--output", "newdir/../schema.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("自动发现的 schema"), "{stderr}");
    assert!(!dir.path().join("newdir").exists(), "守卫返回前不该建目录");
}

/// `--log newdir/../manifest.toml` 同样会先 create_dir_all 再 append,
/// 必须在 log::init 之前挡住,不能留下 newdir/.
#[test]
fn log_guard_normalizes_dotdot_through_missing_dir() {
    let dir = tempdir().unwrap();
    let out = configen()
        .current_dir(dir.path())
        .args(["edit", "--log", "newdir/../manifest.toml"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("自动发现的 manifest"), "{stderr}");
    assert!(!dir.path().join("newdir").exists(), "守卫返回前不该建目录");
}

/// `--log` 指到 schema 声明的 output 时,日志 header 会在 output 读取前
/// 写进配置文件;必须提前拒绝.
#[test]
fn log_guard_rejects_schema_declared_output() {
    let dir = tempdir().unwrap();
    let schema = dir.path().join("schema.json");
    std::fs::write(
        &schema,
        r#"{"configs":[{"key":"name","label":"Name","type":"string","default":"x"}],"output":{"path":"app.json","format":"json"}}"#,
    )
    .unwrap();
    let out = configen()
        .current_dir(dir.path())
        .args(["edit", schema.to_str().unwrap(), "--log", "app.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("schema 声明的 output"), "{stderr}");
    assert!(!dir.path().join("app.json").exists(), "不应创建/写日志目标");
}

/// 空目录里 `--log manifest.json` 会创建一个未来会被隐式当成 manifest 的文件;
/// 必须在写日志前拒绝.
#[test]
fn log_guard_rejects_future_manifest_candidate() {
    let dir = tempdir().unwrap();
    let out = configen()
        .current_dir(dir.path())
        .args(["edit", "--log", "manifest.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("自动发现的 manifest"), "{stderr}");
}

/// `--no-actions` / `CONFIGEN_NO_ACTIONS` 是最高优先级,必须压过 `set --run-actions`.
#[test]
fn no_actions_beats_set_run_actions() {
    let dir = tempdir().unwrap();
    let schema = dir.path().join("schema.json");
    let marker = dir.path().join("ran.txt");
    std::fs::write(
        &schema,
        format!(
            r#"{{"output":{{"path":"out.json","format":"json"}},"configs":[
                {{"key":"mode","label":"M","type":"string","default":"a"}}
            ],"actions":{{"save":{{"trigger":"save","commands":[
                {{"command":"sh","args":["-c","echo ran > {}"]}}
            ]}}}}}}"#,
            marker.display()
        ),
    )
    .unwrap();

    let flag = configen()
        .arg("--no-actions")
        .args(["set", schema.to_str().unwrap(), "mode=x", "--run-actions"])
        .output()
        .unwrap();
    assert!(flag.status.success(), "{flag:?}");
    assert!(!marker.exists(), "--no-actions 必须阻止 --run-actions 执行");

    let env = configen()
        .env("CONFIGEN_NO_ACTIONS", "1")
        .args(["set", schema.to_str().unwrap(), "mode=y", "--run-actions"])
        .output()
        .unwrap();
    assert!(env.status.success(), "{env:?}");
    assert!(
        !marker.exists(),
        "CONFIGEN_NO_ACTIONS 必须阻止 --run-actions 执行"
    );
}
