//! CLI 纯函数层测试:参数解析 + schema 校验.
//!
//! 进程级(真实退出码)的测试在 `cli_e2e_test.rs`.

use std::path::{Path, PathBuf};

use configen::cli::{
    CliCommand, LintReport, StartupOptions, expand_option_paths, lint_file, lint_schema, parse_args,
};
use configen::i18n::Lang;
use configen::schema::parse_schema_with_warnings;
use tempfile::tempdir;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

// ---------------------------------------------------------------------------
// expand_option_paths
// ---------------------------------------------------------------------------

/// `--manifest '~/x'`(带引号的 ~,shell 不展开)也必须按 `~` 展开.
///
/// 加载器内部会 expand_tilde,但 main.rs 的存在性检查在加载器之前;漏了 manifest
/// 就会把一份真实存在的文件报成「路径不存在」并 exit 2.
#[test]
fn expand_option_paths_expands_tilde_for_schema_manifest_and_log() {
    let opts = StartupOptions {
        schema: Some(PathBuf::from("~/s.json")),
        manifest: Some(PathBuf::from("~/m.toml")),
        log: Some(PathBuf::from("~/l.log")),
        ..Default::default()
    };
    let got = expand_option_paths(opts);
    let expand = |p: &str| configen::schema::expand_tilde(Path::new(p));
    assert_eq!(got.schema, Some(expand("~/s.json")));
    assert_eq!(got.manifest, Some(expand("~/m.toml")));
    assert_eq!(got.log, Some(expand("~/l.log")));
}

// ---------------------------------------------------------------------------
// parse_args
// ---------------------------------------------------------------------------

#[test]
fn no_args_runs_gui_with_default_options() {
    assert_eq!(
        parse_args(&[]).unwrap(),
        CliCommand::Run(StartupOptions::default())
    );
}

#[test]
fn version_and_help_flags() {
    assert_eq!(
        parse_args(&args(&["-v"])).unwrap(),
        CliCommand::PrintVersion
    );
    assert_eq!(
        parse_args(&args(&["--version"])).unwrap(),
        CliCommand::PrintVersion
    );
    // 子命令形态与旗标并存;`help version` 也要认得.
    assert_eq!(
        parse_args(&args(&["version"])).unwrap(),
        CliCommand::PrintVersion
    );
    let CliCommand::PrintHelp(text) = parse_args(&args(&["version", "--help"])).unwrap() else {
        panic!("version --help 应返回帮助文本");
    };
    assert!(text.contains("configen version"), "{text}");
    for flag in ["-h", "--help"] {
        let CliCommand::PrintHelp(text) = parse_args(&args(&[flag])).unwrap() else {
            panic!("{flag} 应返回帮助文本");
        };
        assert!(text.contains("Usage:"), "{text}");
    }
}

/// 子命令帮助也走同一个 PrintHelp 通道,文本必须是对应命令的.
#[test]
fn subcommand_help_is_contextual() {
    let CliCommand::PrintHelp(text) = parse_args(&args(&["form", "--help"])).unwrap() else {
        panic!("应是帮助");
    };
    assert!(text.contains("configen form"), "{text}");
}

#[test]
fn install_cli_subcommand_parses() {
    assert_eq!(
        parse_args(&args(&["install-cli"])).unwrap(),
        CliCommand::InstallCli
    );
}

#[test]
fn install_cli_rejects_quiet_before_subcommand() {
    let err = parse_args(&args(&["-q", "install-cli"])).unwrap_err();
    assert!(err.contains("-q/--quiet"), "{err}");
}

#[test]
fn install_cli_help_is_contextual() {
    let CliCommand::PrintHelp(text) = parse_args(&args(&["install-cli", "--help"])).unwrap() else {
        panic!("应是帮助");
    };
    assert!(text.contains("configen install-cli"), "{text}");
    // 顶层帮助的退出码表也要收录它,否则脚本作者查不到成功/失败语义.
    let CliCommand::PrintHelp(top) = parse_args(&args(&["--help"])).unwrap() else {
        panic!("应是帮助");
    };
    assert!(top.contains("install-cli:"), "{top}");
}

/// 顶层 `--help` 是对外文案:内部设计说明(比如为什么 -q 不是 global)不能漏进来.
#[test]
fn top_level_help_is_clean_and_accurate() {
    for flag in ["-h", "--help"] {
        let CliCommand::PrintHelp(text) = parse_args(&args(&[flag])).unwrap() else {
            panic!("{flag} 应返回帮助文本");
        };
        assert!(!text.contains("**不是**"), "{flag} 泄露了内部注释:\n{text}");
        // 无子命令时打开编辑器这件事要写在 usage 里,不能只藏在 edit 的说明里.
        assert!(
            text.contains("无 COMMAND 时打开编辑器"),
            "{flag} 的 usage 没说明默认行为:\n{text}"
        );
        // 中文项目,内置 help flag 的文案也走中文.
        assert!(text.contains("打印帮助"), "{flag}:\n{text}");
        assert!(
            text.contains("打印帮助,或某个子命令的帮助"),
            "{flag}:\n{text}"
        );
        // 不同子命令的摘要不能复制粘贴成同一句;merge/mcp 曾经都写成 history.
        assert!(
            text.contains("按字段选择 mine / theirs"),
            "{flag} 的 merge 摘要不准确:\n{text}"
        );
        assert!(
            text.contains("启动只读 MCP stdio server"),
            "{flag} 的 mcp 摘要不准确:\n{text}"
        );
        // 退出码是脚本唯一能依赖的契约,能返回非 0 的子命令都要写明.
        for cmd in ["validate", "form", "keys", "dump", "check"] {
            assert!(
                text.contains(&format!("  {cmd}:")),
                "{flag} 缺 {cmd} 的退出码说明:\n{text}"
            );
        }
    }
}

#[test]
fn subcommand_help_flag_is_chinese() {
    for cmd in [
        "edit",
        "form",
        "validate",
        "completion",
        "version",
        "keys",
        "dump",
    ] {
        let CliCommand::PrintHelp(text) = parse_args(&args(&[cmd, "--help"])).unwrap() else {
            panic!("{cmd} --help 应是帮助");
        };
        assert!(
            !text.contains("Print help"),
            "{cmd} 的 help flag 文案未中文化:\n{text}"
        );
    }
}

#[test]
fn edit_positional_schema_and_output() {
    assert_eq!(
        parse_args(&args(&["edit", "a.json", "--output", "b.toml"])).unwrap(),
        CliCommand::Run(StartupOptions {
            schema: Some("a.json".into()),
            output: Some("b.toml".into()),
            ..Default::default()
        })
    );
}

#[test]
fn flag_order_does_not_matter() {
    let a = parse_args(&args(&["edit", "a.json", "--output", "b.json"])).unwrap();
    let b = parse_args(&args(&["edit", "--output", "b.json", "a.json"])).unwrap();
    assert_eq!(a, b);
}

#[test]
fn missing_flag_value_is_an_error() {
    let err = parse_args(&args(&["edit", "--log"])).unwrap_err();
    assert!(err.contains("--log"), "错误信息要点明是哪个旗标:{err}");
}

#[test]
fn unknown_flag_is_an_error() {
    let err = parse_args(&args(&["--bogus"])).unwrap_err();
    assert!(err.contains("--bogus"), "{err}");
}

#[test]
fn conflicting_flags_are_rejected() {
    assert!(parse_args(&args(&["edit", "a", "--manifest", "b"])).is_err());
    assert!(parse_args(&args(&["edit", "--manifest", "m", "--output", "o"])).is_err());
}

#[test]
fn log_flag_parses_to_startup_options() {
    let cmd = parse_args(&args(&["edit", "--log", "/tmp/a.log"])).unwrap();
    let CliCommand::Run(opts) = cmd else {
        panic!("应是 Run");
    };
    assert_eq!(opts.log, Some(PathBuf::from("/tmp/a.log")));
}

#[test]
fn quiet_is_accepted_only_by_edit_and_form() {
    // 放子命令前面或后面都可以.
    for argv in [
        &["-q", "edit", "s.json"][..],
        &["edit", "-q", "s.json"][..],
        &["-q", "form", "s.json"][..],
        &["form", "s.json", "-q"][..],
    ] {
        let CliCommand::Run(opts) = parse_args(&args(argv)).unwrap() else {
            panic!("{argv:?} 应是 Run");
        };
        assert!(opts.quiet, "{argv:?}");
    }

    // validate / completion 没有日志可抑制 —— 收下不用会让用户以为它生效了.
    // 子命令后面那一种由 clap 在参数层拒绝,前面那一种由 parse_args 显式拒绝.
    assert!(parse_args(&args(&["-q", "validate", "s.json"])).is_err());
    assert!(parse_args(&args(&["validate", "-q", "s.json"])).is_err());
    assert!(parse_args(&args(&["-q", "completion", "zsh"])).is_err());
    assert!(parse_args(&args(&["completion", "zsh", "-q"])).is_err());
    assert!(parse_args(&args(&["-q", "version"])).is_err());

    // 被拒绝的 flag 不能出现在这两个命令的 --help 里,否则 help 在骗人.
    for cmd in ["validate", "completion"] {
        let CliCommand::PrintHelp(text) = parse_args(&args(&[cmd, "--help"])).unwrap() else {
            panic!("{cmd} --help 应是帮助");
        };
        assert!(
            !text.contains("--quiet"),
            "{cmd} --help 不该展示 --quiet:\n{text}"
        );
    }
    // 顶层仍然要有.
    let CliCommand::PrintHelp(text) = parse_args(&args(&["--help"])).unwrap() else {
        panic!("顶层 --help 应是帮助");
    };
    assert!(text.contains("--quiet"), "{text}");
}

#[test]
fn action_switches_are_shown_only_where_they_do_something() {
    for cmd in [
        "validate",
        "completion",
        "keys",
        "dump",
        "test",
        "init",
        "meta-schema",
        "diff",
        "merge",
        "mcp",
        "history",
        "check",
        "install-cli",
        "version",
    ] {
        let CliCommand::PrintHelp(text) = parse_args(&args(&[cmd, "--help"]))
            .unwrap_or_else(|e| panic!("{cmd} --help 失败: {e}"))
        else {
            panic!("{cmd} --help 应是帮助");
        };
        assert!(
            !text.contains("--trust-actions"),
            "{cmd} --help 不该展示 --trust-actions:\n{text}"
        );
        assert!(
            !text.contains("--no-actions"),
            "{cmd} --help 不该展示 --no-actions:\n{text}"
        );
    }
    for cmd in ["edit", "form", "doctor"] {
        let CliCommand::PrintHelp(text) = parse_args(&args(&[cmd, "--help"])).unwrap() else {
            panic!("{cmd} --help 应是帮助");
        };
        assert!(
            text.contains("--trust-actions"),
            "{cmd} --help 应展示 --trust-actions:\n{text}"
        );
        assert!(
            text.contains("--no-actions"),
            "{cmd} --help 应展示 --no-actions:\n{text}"
        );
    }
    let CliCommand::PrintHelp(text) = parse_args(&args(&["set", "--help"])).unwrap() else {
        panic!("set --help 应是帮助");
    };
    assert!(
        text.contains("--no-actions"),
        "set --help 应展示 --no-actions:\n{text}"
    );
    assert!(
        !text.contains("--trust-actions"),
        "set --help 不该展示 --trust-actions:\n{text}"
    );
}

#[test]
fn version_flag_is_shown_only_at_top_level() {
    for cmd in [
        "edit",
        "form",
        "validate",
        "completion",
        "keys",
        "dump",
        "set",
        "check",
        "test",
        "init",
        "meta-schema",
        "history",
        "merge",
        "mcp",
        "doctor",
        "diff",
        "install-cli",
        "version",
    ] {
        let CliCommand::PrintHelp(text) = parse_args(&args(&[cmd, "--help"]))
            .unwrap_or_else(|e| panic!("{cmd} --help 失败: {e}"))
        else {
            panic!("{cmd} --help 应是帮助");
        };
        assert!(
            !text.contains("--version"),
            "{cmd} --help 不该重复展示 --version:\n{text}"
        );
    }
    let CliCommand::PrintHelp(text) = parse_args(&args(&["--help"])).unwrap() else {
        panic!("顶层 --help 应是帮助");
    };
    assert!(text.contains("--version"), "{text}");
}

#[test]
fn validate_carries_its_own_paths() {
    assert_eq!(
        parse_args(&args(&["validate", "s.json"])).unwrap(),
        CliCommand::Validate {
            paths: vec!["s.json".into()],
            json: false,
            strict: false,
        }
    );
}

#[test]
fn validate_supports_multiple_paths() {
    assert_eq!(
        parse_args(&args(&["validate", "a.json", "b.toml"])).unwrap(),
        CliCommand::Validate {
            paths: vec!["a.json".into(), "b.toml".into()],
            json: false,
            strict: false,
        }
    );
}

#[test]
fn validate_json_flag() {
    assert_eq!(
        parse_args(&args(&["validate", "s.json", "--json"])).unwrap(),
        CliCommand::Validate {
            paths: vec!["s.json".into()],
            json: true,
            strict: false,
        }
    );
    // 根命令不接受 `--json`:它是命令自己的选项.
    let err = parse_args(&args(&["--json"])).unwrap_err();
    assert!(err.contains("--json"), "{err}");
}

#[test]
fn validate_strict_turns_warnings_into_failure() {
    assert_eq!(
        parse_args(&args(&["validate", "s.json", "--strict"])).unwrap(),
        CliCommand::Validate {
            paths: vec!["s.json".into()],
            json: false,
            strict: true,
        }
    );
    // 只有警告:不带 --strict 是 ok,带了就不是.
    let warn_only = configen::cli::LintReport {
        errors: Vec::new(),
        warnings: vec!["废弃字段".into()],
    };
    let path = std::path::Path::new("/tmp/s.json");
    assert_eq!(
        configen::cli::validate_payload(path, &warn_only, false)["ok"],
        true
    );
    assert_eq!(
        configen::cli::validate_payload(path, &warn_only, true)["ok"],
        false
    );
}

#[test]
fn form_parses_to_legacy_run_with_form_flag() {
    assert_eq!(
        parse_args(&args(&["form", "s.toml", "--json", "-o", "out.json"])).unwrap(),
        CliCommand::Run(StartupOptions {
            schema: Some("s.toml".into()),
            output: Some("out.json".into()),
            form: true,
            json: true,
            ..Default::default()
        })
    );
}

#[test]
fn completion_is_parsed() {
    let CliCommand::Completion { shell } = parse_args(&args(&["completion", "zsh"])).unwrap()
    else {
        panic!("应是 Completion");
    };
    assert_eq!(shell, clap_complete::Shell::Zsh);
}

/// 补全脚本由 `build_cli()` 的命令树生成 —— 一旦那里被过滤掉某个子命令,
/// 表现是用户按 Tab 少了这条,命令行本身却照常能用,很容易一直没人发现.
/// 每个提交了的新子命令都要能在脚本里找到.
#[test]
fn shell_completion_covers_every_subcommand() {
    for shell in [
        clap_complete::Shell::Zsh,
        clap_complete::Shell::Bash,
        clap_complete::Shell::Fish,
    ] {
        let mut cmd = configen::cli::build_cli();
        let mut buf = Vec::new();
        clap_complete::generate(shell, &mut cmd, "configen", &mut buf);
        let script = String::from_utf8(buf).unwrap();
        for sub in [
            "edit",
            "form",
            "validate",
            "completion",
            "keys",
            "dump",
            "check",
            "version",
        ] {
            assert!(
                script.contains(sub),
                "{shell:?} 补全缺子命令 {sub}:\n{script}"
            );
        }
    }
}

#[test]
fn keys_and_dump_parse() {
    assert_eq!(
        parse_args(&args(&["keys", "s.json"])).unwrap(),
        CliCommand::Keys {
            schema: "s.json".into(),
            json: false,
            include_hidden: false,
            show_secrets: false,
        }
    );
    assert_eq!(
        parse_args(&args(&["keys", "s.json", "--json"])).unwrap(),
        CliCommand::Keys {
            schema: "s.json".into(),
            json: true,
            include_hidden: false,
            show_secrets: false,
        }
    );
    assert_eq!(
        parse_args(&args(&["dump", "s.json"])).unwrap(),
        CliCommand::Dump {
            schema: "s.json".into(),
            format: None,
            defaults: false,
        }
    );
    assert_eq!(
        parse_args(&args(&["dump", "s.json", "--format", "toml"])).unwrap(),
        CliCommand::Dump {
            schema: "s.json".into(),
            format: Some(configen::schema::OutputFormat::Toml),
            defaults: false,
        }
    );
    assert!(parse_args(&args(&["dump", "s.json", "--format", "yaml"])).is_err());
    assert_eq!(
        parse_args(&args(&["dump", "s.json", "--defaults"])).unwrap(),
        CliCommand::Dump {
            schema: "s.json".into(),
            format: None,
            defaults: true,
        }
    );
    // 只读命令没有日志可抑制,与 validate / completion 同一条规则.
    assert!(parse_args(&args(&["-q", "keys", "s.json"])).is_err());
    assert!(parse_args(&args(&["keys", "s.json", "-q"])).is_err());
}

#[test]
fn check_is_parsed_and_rejects_quiet() {
    assert_eq!(
        parse_args(&args(&["check", "s.json"])).unwrap(),
        CliCommand::Check {
            schema: "s.json".into(),
            json: false,
            file: None,
            strict: false,
        }
    );
    assert_eq!(
        parse_args(&args(&["check", "s.json", "--json"])).unwrap(),
        CliCommand::Check {
            schema: "s.json".into(),
            json: true,
            file: None,
            strict: false,
        }
    );
    assert_eq!(
        parse_args(&args(&["check", "s.json", "--file", "c.toml"])).unwrap(),
        CliCommand::Check {
            schema: "s.json".into(),
            json: false,
            file: Some("c.toml".into()),
            strict: false,
        }
    );
    assert!(parse_args(&args(&["check"])).is_err(), "schema 参数必填");
    assert!(parse_args(&args(&["-q", "check", "s.json"])).is_err());
}

/// `--json` 的字段名是给 pre-commit / CI 读的契约:改名或改 `ok` 的语义都是破坏兼容.
#[test]
fn validate_json_payload_shape() {
    use configen::cli::{LintReport, validate_payload};
    use std::path::Path;

    let clean = validate_payload(Path::new("/tmp/s.json"), &LintReport::default(), false);
    assert_eq!(clean["path"], "/tmp/s.json");
    assert_eq!(clean["ok"], true);
    assert_eq!(clean["errors"].as_array().unwrap().len(), 0);
    assert_eq!(clean["warnings"].as_array().unwrap().len(), 0);

    let bad = validate_payload(
        Path::new("/tmp/s.json"),
        &LintReport {
            errors: vec!["坏字段".into()],
            warnings: vec!["废弃字段".into()],
        },
        false,
    );
    assert_eq!(
        bad["ok"], false,
        "有 error 时 ok 必须为 false —— CI 靠它判断"
    );
    assert_eq!(bad["errors"][0], "坏字段");
    assert_eq!(bad["warnings"][0], "废弃字段");
}

#[test]
fn validate_rejects_gui_only_flags() {
    assert!(parse_args(&args(&["validate", "s.json", "--schema", "x"])).is_err());
    assert!(parse_args(&args(&["validate", "s.json", "--manifest", "m"])).is_err());
    assert!(parse_args(&args(&["validate", "s.json", "--output", "o"])).is_err());
}

/// TOML 没有 null:option_values 映射成 null 时 validate 必须报错,
/// 而不是让它每次保存都失败在 `UnsupportedType::Null`.
#[test]
fn lint_rejects_null_option_values_when_output_is_toml() {
    let r = lint(
        r#"{
          "output": {"path": "x.toml", "format": "toml"},
          "configs": [{
            "key": "m", "label": "M", "type": "string_enum", "default": "a",
            "options": ["a", "b"], "option_values": {"a": null, "b": 1}
          }]
        }"#,
    );
    assert!(
        r.errors.iter().any(|e| e.contains("null")),
        "TOML 输出 + null 映射应报错:{:?}",
        r.errors
    );
}

/// 同样的 null 映射在 JSON 输出下是合法的.
#[test]
fn lint_allows_null_option_values_when_output_is_json() {
    let r = lint(
        r#"{
          "output": {"path": "x.json", "format": "json"},
          "configs": [{
            "key": "m", "label": "M", "type": "string_enum", "default": "a",
            "options": ["a", "b"], "option_values": {"a": null, "b": 1}
          }]
        }"#,
    );
    assert!(
        r.errors.iter().all(|e| !e.contains("null")),
        "JSON 输出允许 null 映射:{:?}",
        r.errors
    );
}

// ---------------------------------------------------------------------------
// lint_schema
// ---------------------------------------------------------------------------

fn lint(raw: &str) -> LintReport {
    lint_schema(raw, Path::new("s.json"), Lang::Zh)
}

/// 同一份内容走 TOML 分派(格式由扩展名决定).
fn lint_toml(raw: &str) -> LintReport {
    lint_schema(raw, Path::new("s.toml"), Lang::Zh)
}

/// 「解析成功」不等于「这是 schema」.
///
/// `ConfigSchema` 每个字段都带 `#[serde(default)]`,于是**空文件 / 别人的 TOML /
/// manifest / 顶层键全拼错的文档全都能解析成功**,然后下面每一条字段级检查都不触发 ——
/// `validate` 对着一个自己完全没看懂的文件说 `OK`,退出码 0.修之前实测这几类全是
/// `OK`,包括空的 schema 文件(编辑器清空过 / 写了一半崩掉),那种情况下作者会以为
/// 校验通过 = 文件没错.
///
/// 判据不是"列一份合法键清单来比" —— 那份清单本身就会过期(而且一定会抄错:
/// `section_order` 是 `pub` 字段却是 `#[serde(skip)]` 的解析产物,照着字段列表抄
/// 就会把它当合法键).键名是从 `ConfigSchema` 自己序列化出来的结果现取的.
#[test]
fn lint_rejects_documents_that_are_not_schemas() {
    // (文件名, 内容)
    let cases: &[(&str, &str, &str)] = &[
        ("empty.toml", "", "没有任何顶层键"),
        ("blank.toml", "\n\n# 只剩注释\n", "没有任何顶层键"),
        ("empty.json", "{}", "没有任何顶层键"),
        ("other.toml", "[foo]\nbar = 1\n", "一个都不会被读取"),
        ("other.json", r#"{"foo": 1, "bar": 2}"#, "一个都不会被读取"),
        ("typo.toml", "[widnow]\nwidth = 900\n", "widnow"),
        ("typo.json", r#"{"widnow": {"width": 900}}"#, "widnow"),
    ];
    for (name, raw, expect) in cases {
        let r = if name.ends_with(".toml") {
            lint_toml(raw)
        } else {
            lint(raw)
        };
        assert!(
            r.errors.iter().any(|e| e.contains(expect)),
            "{name} 没看懂却不说:errors={:?} warnings={:?}",
            r.errors,
            r.warnings
        );
    }
}

/// 走 `lint_file` 的 manifest 由 manifest 校验器接走;**必须绕过它直接调
/// `lint_schema` 时**,manifest 会落到"顶层键一个都不会被读取"上 —— 那句话对这种情况
/// 同样成立(schema 确实一个键都没读懂),所以那里不再单独写一条"这不是 schema".
///
/// `~/configen/manifest.toml` 就是这种文件:修之前 `validate` 打到它身上输出
/// `OK` + 退出码 0,而校验器实际上一个字段都没看懂.
#[test]
fn lint_schema_called_directly_refuses_a_manifest() {
    let toml = "version = 1\nlock_edits = false\n[[schemas]]\nid = \"a\"\nname = \"A\"\npath = \"./nope.json\"\n";
    let json = r#"{"version":1,"schemas":[{"id":"a","name":"A","path":"./nope.json"}]}"#;
    for (name, r) in [
        ("manifest.toml", lint_toml(toml)),
        ("manifest.json", lint(json)),
    ] {
        assert!(
            r.errors.iter().any(|e| e.contains("一个都不会被读取")),
            "{name} 的顶层键 schema 一个都不读,该报出来:errors={:?}",
            r.errors
        );
    }

    // 对照组:`title` / `repaint_interval_ms` / `theme` 这些**两边都有**的键不能算数,
    // 否则每份普通 schema 都会被误判成 manifest.
    let shared = lint_toml("title = \"T\"\nrepaint_interval_ms = 500\ntheme = \"dark\"\n");
    assert!(
        shared.errors.is_empty(),
        "顶层键都是 schema 自己的,被当成 manifest 了:{:?}",
        shared.errors
    );
    assert!(
        !configen::schema::looks_like_manifest(
            "title = \"T\"\n",
            configen::io::ConfigenFormat::Toml
        ),
        "只写了个两边都有的 `title` 就被判成 manifest"
    );
}

/// `validate` 认**文件内容**,不认旗标:manifest 走 manifest 的检查.
///
/// 这条同时钉住相对路径的解析基准:`path = "./s.json"` 是相对 **manifest 所在目录**
/// 而不是进程 CWD —— 判错的后果是干净的 manifest 被报成"指不到文件".
#[test]
fn lint_file_routes_manifests_to_the_manifest_linter() {
    let dir = tempdir().unwrap();
    let dir_path = dir.path();
    std::fs::write(dir_path.join("s.json"), r#"{"configs":[]}"#).unwrap();
    let manifest_path = dir_path.join("m.json");
    std::fs::write(
        &manifest_path,
        r#"{"version":1,"schemas":[{"id":"a","name":"A","path":"./s.json"}]}"#,
    )
    .unwrap();

    let raw = std::fs::read_to_string(&manifest_path).unwrap();
    let r = lint_file(&raw, &manifest_path, Lang::Zh);
    assert!(
        r.errors.is_empty() && r.warnings.is_empty(),
        "干净的 manifest 不该报任何东西:{:?} {:?}",
        r.errors,
        r.warnings
    );

    // 同一份内容走 schema 校验器 → 顶层键一个都不认识.两个入口的分工是结构性的.
    assert!(
        !lint_schema(&raw, &manifest_path, Lang::Zh)
            .errors
            .is_empty()
    );
}

/// 条目上写了 `ManifestEntry` 没有的键 → serde 默默丢掉,谁也不会发现.
///
/// `icon` 是早年被删掉的字段,而它至今留在老 manifest 里(`~/configen/manifest.toml`
/// 实测就有一份:第三个条目上写着 `icon = "./icons/toggle.svg"`).manifest 照常加载,
/// 只是那一项少个图标 —— 出问题时没人会往 manifest 上想.
///
/// 报 **error** 而不是 warning:这类键没有"写对了但当前不该写"这一档 ——
/// `icon` 是历史遗留,其余就是拼错.报 warning 的话 CI 一路绿灯,而这一条能潜伏好几年
/// 正是因为没人在意过它.同一类失效模式在 schema 侧(`lable` / `faimly`)也一样是 error.
#[test]
fn lint_manifest_reports_entry_keys_nobody_reads() {
    let toml = "version = 1\n[[schemas]]\nid = \"a\"\nname = \"A\"\npath = \"./a.json\"\nicon = \"./i.svg\"\n";
    let r = lint_file(toml, Path::new("m.toml"), Lang::Zh);
    assert!(
        r.errors.iter().any(|w| w.contains("schemas[0].icon")),
        "条目上的 `icon` 没人读,该点名是第几个条目:{:?}",
        r.errors
    );

    // JSON 侧同一条;顺带钉住"第几条"报的是 raw 里的下标.
    let json = r#"{"version":1,"schemas":[{"id":"a","name":"A","path":"./a.json"},{"id":"b","name":"B","path":"./b.json","icno":"typo"}]}"#;
    let r = lint_file(json, Path::new("m.json"), Lang::Zh);
    assert!(
        r.errors.iter().any(|w| w.contains("schemas[1].icno")),
        "{:?}",
        r.errors
    );
}

/// `[font]` / `[ui]` / `[log.*]` 段内的拼写错误此前完全不报,`validate` 假绿.
///
/// 与 schema 侧的 `[font] faimly` 是同一类失效:serde 默默忽略,那一行等于没写.
#[test]
fn lint_manifest_reports_misspelled_keys_inside_sections() {
    let toml = r#"version = 1

[font]
faimly = "Helvetica"

[ui]
hide_menu_br = true

[log.system]
enable = true
path = "/tmp/x.log"
"#;
    let r = lint_file(toml, Path::new("m.toml"), Lang::Zh);
    for needle in [
        "[font]",
        "faimly",
        "[ui]",
        "hide_menu_br",
        "[log.system]",
        "enable",
    ] {
        assert!(
            r.errors.iter().any(|e| e.contains(needle)),
            "缺少对 {needle} 的报错:{:?}",
            r.errors
        );
    }
}

/// `path` 指不到文件 —— 只有校验器能在开窗口之前说,而且它报得出**解析后**的路径.
#[test]
fn lint_manifest_reports_a_path_that_points_at_nothing() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("m.toml");
    let raw = "version = 1\n[[schemas]]\nid = \"gone\"\nname = \"Gone\"\npath = \"./nope.json\"\n";
    let r = lint_file(raw, &path, Lang::Zh);
    assert!(
        r.errors
            .iter()
            .any(|e| e.contains("gone") && e.contains("nope.json")),
        "指不到的 path 该报出条目 id 和路径:{:?}",
        r.errors
    );
    assert!(
        r.errors
            .iter()
            .any(|e| e.contains(&dir.path().display().to_string())),
        "报的该是解析后的绝对路径(相对路径按 manifest 所在目录解析):{:?}",
        r.errors
    );
}

/// 两条 entry 指向同一份 schema 文件(写法不同也算):它们会写同一个 output.
#[test]
fn lint_manifest_reports_duplicate_resolved_schema_paths() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("s.json"), r#"{"configs":[]}"#).unwrap();
    let raw = "version = 1\n\
               [[schemas]]\nid = \"a\"\nname = \"A\"\npath = \"s.json\"\n\
               \n\
               [[schemas]]\nid = \"b\"\nname = \"B\"\npath = \"./s.json\"\n";
    let r = lint_file(raw, &dir.path().join("m.toml"), Lang::Zh);
    assert!(
        r.errors
            .iter()
            .any(|e| e.contains('b') && e.contains("同一个 schema 文件")),
        "重复指向同一 schema 文件的条目该报 error:{:?}",
        r.errors
    );
}

/// 版本不符与重复 id —— 两个都在运行时被处理(拒绝 / 改名),但作者拿不到汇总.
#[test]
fn lint_manifest_reports_version_mismatch_and_duplicate_ids() {
    let r = lint_file(
        "version = 99\n\n[[schemas]]\nid = \"a\"\nname = \"A\"\npath = \"./a.json\"\n\n[[schemas]]\nid = \"a\"\nname = \"A2\"\npath = \"./a.json\"\n",
        Path::new("m.toml"),
        Lang::Zh,
    );
    assert!(
        r.errors.iter().any(|e| e.contains("version = 99")),
        "版本不符会让整个 manifest 被拒,该报 error:{:?}",
        r.errors
    );
    assert!(
        r.warnings.iter().any(|w| w.contains("id = \"a\"")),
        "重复 id 会被改名,该报出来:{:?}",
        r.warnings
    );
}

/// manifest 上的 `theme` / `repaint_interval_ms` 会**盖住**每个 schema 自己的同名设置 ——
/// 同一个错写在这两个位置后果不一样,而 `validate` 此前只查 schema 那一侧.
///
/// `theme` 走的是"认不得就当浅色"(`is_dark_theme` 是个白名单匹配),所以
/// `theme = "Dark"` 这种大小写错**既不报错也不生效**:作者以为切了深色,看到的是浅色,
/// 而所有 schema 自己的 `theme` 都被它盖掉了,改哪一份都没用.
#[test]
fn lint_manifest_reports_workspace_overrides_that_do_nothing() {
    let body = "version = 1\n{extra}\n[[schemas]]\nid = \"a\"\nname = \"A\"\npath = \"./a.json\"\n";
    let m = |extra: &str| {
        lint_file(
            &body.replace("{extra}", extra),
            Path::new("m.toml"),
            Lang::Zh,
        )
    };

    // 大小写不对:运行时按浅色走,而且盖住所有 schema 的 theme.
    let r = m("theme = \"Dark\"");
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("theme = \"Dark\"") && w.contains("盖住")),
        "大小写错的 manifest theme 没被点名:{:?}",
        r.warnings
    );
    // 三个合法值不能误报.
    for ok in ["light", "dark", "night"] {
        let r = m(&format!("theme = \"{ok}\""));
        assert!(
            !r.warnings.iter().any(|w| w.contains("theme =")),
            "合法主题 {ok} 被误报:{:?}",
            r.warnings
        );
    }

    // 越界的 repaint 会被静默禁用固定重绘(不是夹到边界,是整条关掉).
    for bad in [0u64, 99_999_999] {
        let r = m(&format!("repaint_interval_ms = {bad}"));
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains("repaint_interval_ms 越界") && w.contains("盖住")),
            "manifest 的 repaint_interval_ms = {bad} 越界却没被点名:{:?}",
            r.warnings
        );
    }
    // 边界内的不能误报 —— 1 和 3600000 都是合法端值.
    for ok in [1u64, 3_600_000] {
        let r = m(&format!("repaint_interval_ms = {ok}"));
        assert!(
            !r.warnings.iter().any(|w| w.contains("越界")),
            "边界内的 repaint_interval_ms = {ok} 被误报:{:?}",
            r.warnings
        );
    }
}

/// manifest 上的 `font` 是**工作区级覆盖** —— 写了它,`schema.font` 连读都不读
/// (见 `Manifest::font` 的文档).所以 schema 侧查的东西这边一条都不能少.
///
/// 这条测试刻意用**与 schema 侧相同的输入**,断言两边给出相同的判据:以前 `font`
/// 只在 schema 侧查过,写进 manifest 就完全没人管 —— 而它影响的恰恰是全部.
#[test]
fn lint_manifest_checks_font_like_the_schema_side_does() {
    let body = "version = 1\n{extra}\n[[schemas]]\nid = \"a\"\nname = \"A\"\npath = \"./a.json\"\n";
    let m = |extra: &str| {
        lint_file(
            &body.replace("{extra}", extra),
            Path::new("m.toml"),
            Lang::Zh,
        )
    };

    // 深色面板 #1B1B1B 上 #333333 只有 1.4:1 —— schema 侧会报,这边不能沉默.
    let r = m("[font]\ndefault_color = \"#333333\"");
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("default_color") && w.contains("对比度")),
        "manifest 的 font.default_color 没被查:{:?}",
        r.warnings
    );

    // 绝对路径指不到文件:运行时只打一行 `info!` 就回落,界面上一句话不说.
    let r = m("[font]\npath = \"/nonexistent-configen-test/nope.ttf\"");
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("path") && w.contains("指不到文件")),
        "manifest 的 font.path 没被查:{:?}",
        r.warnings
    );

    // 两个主题下都够看的中间色不能误报.
    let r = m("[font]\ndefault_color = \"#808080\"");
    assert!(
        !r.warnings
            .iter()
            .any(|w| w.contains("default_color") || w.contains("指不到文件")),
        "合法的 manifest font 被误报:{:?}",
        r.warnings
    );
}

/// `font.path` 指不到文件时,`fonts::load_user_font` 只打一行 `info!` 就回落 ——
/// 屏幕上没有任何提示.用户看到的是"配了字体但没变样",接着会去怀疑别的东西.
#[test]
fn lint_reports_font_path_that_points_at_nothing() {
    let schema_with = |path: &str| {
        format!(
            "[font]\npath = {path:?}\n\n[[configs]]\nkey = \"a\"\nlabel = \"A\"\n\
             type = \"string\"\ndefault = \"x\"\n"
        )
    };

    let r = lint_toml(&schema_with("/nonexistent-configen-test/nope.ttf"));
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("path") && w.contains("指不到文件")),
        "指不到文件的 font.path 没被点名:{:?}",
        r.warnings
    );

    // 真的存在的绝对路径不能误报.用测试二进制自己的路径 —— 它一定在,
    // 而且这里只看 `is_file()`,不要求它真是字体文件.
    let me = std::env::current_exe().expect("测试二进制路径");
    let r = lint_toml(&schema_with(&me.to_string_lossy()));
    assert!(
        !r.warnings.iter().any(|w| w.contains("指不到文件")),
        "存在的字体路径被误报:{:?}",
        r.warnings
    );

    // **相对路径有意不查**:它按进程 cwd 解析(`std::fs::read` 的语义),而
    // `validate` 未必从用户启动 app 的那个目录跑.查了就是误报,而一条会误报的
    // 检查很快会被人忽略.`FontConfig::path` 的文档本来就写着"绝对路径".
    let r = lint_toml(&schema_with("fonts/definitely-nope.ttf"));
    assert!(
        !r.warnings.iter().any(|w| w.contains("指不到文件")),
        "相对路径被误报 —— 这条检查宁可不查也不能误报:{:?}",
        r.warnings
    );
}

/// 随仓库发出去的两份 manifest 示例,过 `validate` 要**一点声音都没有**.
///
/// 这条是上一组的反向:`lint_manifest` 的每一条检查都有可能误报,而示例是仓库里
/// 唯一一份"确定正确"的 manifest —— 它们开始冒警告,就说明判据抄错了.
#[test]
fn shipped_manifest_examples_pass_validate_cleanly() {
    for name in ["manifest.example.toml", "manifest.example.json"] {
        let path = Path::new("examples").join(name);
        let raw = std::fs::read_to_string(&path).expect("示例文件读得到");
        let r = lint_file(&raw, &path, Lang::Zh);
        assert!(
            r.errors.is_empty() && r.warnings.is_empty(),
            "{name} 报出了东西:{:?} {:?}",
            r.errors,
            r.warnings
        );
    }
}

/// 顶层键拼错一部分 → 报 error,**但后面的检查照跑**(文件其余部分还是好的).
///
/// 与空文件 / 整块拼错的区别是**要不要提前返回**:那两种"文件根本不是 schema",
/// 就地结束;这种是"schema 里有一块没生效",后面的检查照样有意义.
/// 但报的档**与它们一致**都是 error —— 键被 serde 静默丢掉这件事,
/// 严重程度不取决于它在顶层还是在某个配置项上.
#[test]
fn lint_reports_unknown_top_level_keys_without_giving_up() {
    let r = lint_toml(
        "[widnow]\nwidth = 900\n\n[[configs]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"string\"\ndefault = \"x\"\nalign = \"centre\"\n",
    );
    assert!(
        r.errors.iter().any(|w| w.contains("widnow")),
        "拼错的顶层键没人报:{:?}",
        r.errors
    );
    // 关键的一半:**文件其余部分的检查没有被这次报错吃掉**.
    // 枚举值写错(`centre`)是另一类失效(认不得就用缺省值,键没被丢),仍是 warning.
    assert!(
        r.warnings.iter().any(|w| w.contains("align")),
        "报完顶层键就不管别的了,item 里的错值漏了:{:?}",
        r.warnings
    );
}

/// `section_order` 是解析产物(`#[serde(skip)]`),schema 作者写了也不生效.
///
/// 这条钉的是"键名清单从序列化结果现取"这个选择:`section_order` 确实是
/// `ConfigSchema` 的 `pub` 字段,照字段列表手抄清单的话它会变成"合法键",
/// 而实际上写了等于没写 —— 手抄清单在这里会**正好抄错**.
#[test]
fn section_order_is_not_an_authorable_key() {
    let unknown = configen::schema::unknown_top_level_keys(
        "section_order = [\"x\"]\n",
        configen::io::ConfigenFormat::Toml,
    );
    assert_eq!(
        unknown,
        vec!["section_order".to_string()],
        "`section_order` 是 `#[serde(skip)]` 的解析产物,不该被当成作者能写的键"
    );
}

/// 「键名从序列化结果现取」有个前提:**struct 上不能有 `skip_serializing_if`**.
///
/// 带了它的字段不会出现在序列化结果里,而反序列化**照样接受** —— 于是"现取"出来的
/// 键集合比 serde 真正接受的少一个,写了那个字段的人会被报"未知键".这是最难排查的
/// 一种误报:文件没错,错的是校验器的清单;而且它专挑用高级字段的人报.
///
/// **不是假想**:`ConfigItem` 就有这种字段 —— `option_values`(README 里
/// `string_enum` 一节的正式字段)带着 `skip_serializing_if = "Option::is_none"`,
/// 实测 `to_value(ConfigItem::default())` 的 59 个键里没有它.所以 item 级的键名
/// 至今没有走这条路(`unknown_top_level_keys` 的文档注释里写着"只到顶层这一层").
///
/// 这条守卫把前提钉住:现取的键集合必须等于「struct 的 `pub` 字段 − `#[serde(skip)]`
/// 的字段」.给任何字段加上 `skip_serializing_if` 都会立刻变红 —— 那时要么换一种取法,
/// 要么把那个字段也排除掉,不能让它悄声漏掉.
#[test]
fn derived_key_sets_cover_every_deserializable_field() {
    // (文件, struct 名, 现取的键集合)
    let cases: Vec<(&str, &str, Vec<String>)> = vec![
        (
            include_str!("../src/schema/mod.rs"),
            "ConfigSchema",
            configen::schema::schema_top_level_keys()
                .into_iter()
                .collect(),
        ),
        (
            include_str!("../src/schema/mod.rs"),
            "ConfigItem",
            configen::schema::config_item_keys().into_iter().collect(),
        ),
        (
            include_str!("../src/schema/mod.rs"),
            "ConfigGroup",
            configen::schema::config_group_keys().into_iter().collect(),
        ),
        (
            include_str!("../src/schema/manifest.rs"),
            "Manifest",
            configen::schema::manifest_top_level_keys()
                .into_iter()
                .collect(),
        ),
        (
            include_str!("../src/schema/manifest.rs"),
            "ManifestEntry",
            configen::schema::manifest_entry_keys()
                .into_iter()
                .collect(),
        ),
        (
            include_str!("../src/schema/output.rs"),
            "UiConfig",
            serde_json::to_value(configen::schema::UiConfig::default())
                .expect("UiConfig 必须能序列化")
                .as_object()
                .expect("UiConfig 序列化成 JSON object")
                .keys()
                .cloned()
                .collect(),
        ),
    ];
    // 六个顶层**表段**的 struct 走同一份清单:它们的键集由 `schema_section_keys` 现取,
    // 而现取的那个前提(不能有 `skip_serializing_if`)在这里被逐字段核对.
    let sources = [
        ("../src/schema/mod.rs", "WindowConfig"),
        ("../src/schema/mod.rs", "PostSaveConfig"),
        ("../src/schema/output.rs", "OutputConfig"),
        ("../src/schema/output.rs", "UiConfig"),
        ("../src/schema/font.rs", "FontConfig"),
        ("../src/schema/motion.rs", "MotionConfig"),
    ];
    let cases = cases
        .into_iter()
        .chain(sources.into_iter().map(|(file, name)| {
            let section = TABLE_SECTIONS
                .iter()
                .find(|(ty, _)| *ty == name)
                .map(|(_, s)| *s)
                .unwrap_or_else(|| panic!("`{name}` 没进 TABLE_SECTIONS"));
            (
                match file {
                    "../src/schema/mod.rs" => include_str!("../src/schema/mod.rs"),
                    "../src/schema/output.rs" => include_str!("../src/schema/output.rs"),
                    "../src/schema/font.rs" => include_str!("../src/schema/font.rs"),
                    "../src/schema/motion.rs" => include_str!("../src/schema/motion.rs"),
                    other => panic!("`{other}` 不在这个 match 里"),
                },
                name,
                section_keys(section),
            )
        }));

    for (src, name, derived) in cases {
        let (all, skipped) = struct_pub_fields(src, name);
        let accepted: Vec<String> = all
            .iter()
            .filter(|f| !skipped.contains(f))
            .cloned()
            .collect();
        assert!(
            accepted.len() >= 3,
            "{name} 只扫到 {} 个字段 —— 源码扫描失效了",
            accepted.len()
        );
        for k in &accepted {
            assert!(
                derived.contains(k),
                "{name}:`{k}` 是 serde 会读的字段,却没进现取的键集合 —— \
                 写了它的人会被误报成未知键(是不是给它加了 `skip_serializing_if`?)"
            );
        }
        for k in &derived {
            assert!(
                accepted.contains(k),
                "{name}:现取的键集合里有 `{k}`,但源码里找不到这个 pub 字段 —— \
                 这条检查从此会漏报/误报"
            );
        }
    }
}

/// 顶层表段:`(struct 名, 段名)`.段名是它在 schema 文件里写成 `[xxx]` 的那个.
///
/// 不推导(`WindowConfig` → `window` 那种)—— 六行写清楚比一条转换规则好读,
/// 而对应关系一旦错,下面 `section_keys` 的 panic 会当场说清是哪一对.
const TABLE_SECTIONS: &[(&str, &str)] = &[
    ("WindowConfig", "window"),
    ("PostSaveConfig", "post_save"),
    ("OutputConfig", "output"),
    ("UiConfig", "ui"),
    ("FontConfig", "font"),
    ("MotionConfig", "motion"),
];

/// 顶层表段的键集,从 [`configen::schema::schema_section_keys`] 里按段名取.
fn section_keys(section: &str) -> Vec<String> {
    let sections = configen::schema::schema_section_keys();
    let (_, keys) = sections
        .iter()
        .find(|(name, _)| *name == section)
        .unwrap_or_else(|| {
            panic!(
                "`[{section}]` 不在 schema_section_keys 里 —— \
                 要么这一段不再被检查,要么段名改了、两份清单已经脱节"
            )
        });
    assert!(
        !keys.is_empty(),
        "`[{section}]` 的键集是空的 —— 十有八九是它的 struct 多了个必填字段、\
         反序列化不出来了(见 `default_instance_keys` 的 seed);\
         空集会让这一段的所有键名检查静默失效"
    );
    keys.iter().cloned().collect()
}

/// 从源码里抠出 `pub struct <name>` 的 `pub` 字段名,以及带 `#[serde(skip)]` 的那些.
///
/// 只认这个仓库里实际用的两种写法:字段行是 `    pub <名字>: …`,`#[serde(skip)]`
/// 单独一行写在字段前面.**拿源码本身当事实源**,免得在测试里再抄一份会过期的清单.
///
/// 字段名按 serde 看到的那个报:`pub r#type` 是 Rust 关键字转义,serde 眼里就叫
/// `type`(`ConfigItem` 的 `type` 字段正是这么写的),不剥掉 `r#` 会对不上.
fn struct_pub_fields(src: &str, name: &str) -> (Vec<String>, Vec<String>) {
    let head = format!("pub struct {name} {{");
    let body = src
        .split(&head)
        .nth(1)
        .unwrap_or_else(|| panic!("源码里找不到 `{head}` —— struct 改名了,这条守卫已经失效"))
        .split("\n}")
        .next()
        .expect("struct 体以行首 `}` 结束");
    let mut all = Vec::new();
    let mut skipped = Vec::new();
    let mut pending_skip = false;
    for line in body.lines() {
        let t = line.trim();
        if let Some(attrs) = t.strip_prefix("#[serde(") {
            // 逐项比,不是 `contains("skip")` —— `skip_serializing_if` 里也有 "skip",
            // 拿子串判会把它当成 `#[serde(skip)]`,而这两者的后果正好相反:
            // 前者会让字段从"现取的键集合"里消失(于是误报),后者才是真不读.
            pending_skip |= attrs
                .split(',')
                .any(|a| a.trim().trim_end_matches(")]") == "skip");
            continue;
        }
        if let Some(rest) = t.strip_prefix("pub ")
            && let Some((field, _)) = rest.split_once(':')
        {
            let field = field.trim().trim_start_matches("r#").to_owned();
            all.push(field.clone());
            if pending_skip {
                skipped.push(field);
            }
        }
        // 属性与字段一一对应:读到下一行非属性内容就清掉挂起状态.
        if !t.starts_with("///") && !t.starts_with("#[") {
            pending_skip = false;
        }
    }
    (all, skipped)
}

/// 配置项 / 分组自己的键名拼错 —— serde 默默忽略,界面上什么都看不出来.
///
/// 这是作者最容易碰上的那一类:字段多(`ConfigItem` 61 个键),而且要写好几遍.
/// 别处都有兜底(`validate` 报值不认识、报写在错类型上),唯独**键名本身**拼错
/// 谁都不说话:那一项照常渲染,只是少了你写的东西.
///
/// 报 **error**:这一条比同类的"值写错"更该拦住 CI —— 值写错还有个缺省值兜着,
/// 键写错是整个键连同它的值一起消失.而且它正好是作者最难自查的一类.
///
/// 位置标签带上条目自己的 `key` —— 让人去数第 4 个 `[[configs]]` 是没道理的.
#[test]
fn lint_reports_unknown_item_and_group_keys() {
    let toml = "\
[[configs]]
key = \"a\"
label = \"A\"
type = \"string\"
default = \"x\"
lable = \"typo\"

[[groups]]
key = \"g\"
label = \"G\"
collapsible = true
colapsible = false

[[groups.items]]
key = \"b\"
label = \"B\"
type = \"boolean\"
default = true
defualt = false
";
    let r = lint_toml(toml);
    for expect in [
        r#"configs[0] ("a").lable"#,
        r#"groups[0] ("g").colapsible"#,
        r#"groups[0].items[0] ("b").defualt"#,
    ] {
        assert!(
            r.errors.iter().any(|w| w.contains(expect)),
            "没报出 {expect}:{:?}",
            r.errors
        );
    }

    // `key` 是空串时位置标签退化成就只有下标(那个条目本来也会被校验丢掉,
    // 但位置得指得回文件里的那一行).
    let json = r#"{"configs":[{"key":"a","label":"A","type":"string","default":"x"}],
                   "groups":[{"key":"g","label":"G","items":[{"key":"","label":"B","type":"boolean","default":true,"defualt":false}]}]}"#;
    let r = lint(json);
    assert!(
        r.errors
            .iter()
            .any(|w| w.contains("groups[0].items[0].defualt")),
        "key 为空时该退回下标位置:{:?}",
        r.errors
    );
}

/// 对照组:写对了的 item / group 一个 warning 都不能有.
///
/// 尤其是 **`option_values`** —— 它是 `ConfigItem` 里唯一带 `skip_serializing_if`
/// 的字段(序列化结果里没有它),键名清单要是直接拿序列化结果当准,这个**正式字段**
/// 会被报成未知键,而用它的都是 `string_enum` 的高级用法.
#[test]
fn lint_is_silent_about_known_item_and_group_keys() {
    let toml = "\
[[configs]]
key = \"a\"
label = \"A\"
type = \"string_enum\"
default = \"x\"
options = [\"x\", \"y\"]
option_values = { x = 1, y = 2 }

[[groups]]
key = \"g\"
label = \"G\"
collapsible = true
default_open = true

[[groups.items]]
key = \"b\"
label = \"B\"
type = \"boolean\"
default = true
";
    let r = lint_toml(toml);
    assert!(r.warnings.is_empty(), "写对了的键被误报:{:?}", r.warnings);
}

/// 反向:示例文件里用到的顶层键必须**一个都不算未知**.
///
/// 上面几条都是"该报的要报",这条是"不该报的不能报" —— 键名清单是从 struct
/// 现取的,一旦序列化结果和反序列化接受的键名对不上(比如哪天给某个字段加了
/// `skip_serializing_if`),普通 schema 会成片地变成"未知键",而那种误报比漏报
/// 更容易被当成噪音忽略掉.
#[test]
fn known_top_level_keys_cover_every_key_the_examples_use() {
    use configen::io::ConfigenFormat;
    let mut checked: Vec<String> = Vec::new();
    for path in example_schema_paths() {
        let raw = std::fs::read_to_string(&path).expect("示例文件读得到");
        let format = if path.extension().is_some_and(|e| e == "toml") {
            ConfigenFormat::Toml
        } else {
            ConfigenFormat::Json
        };
        let keys = configen::schema::top_level_keys(&raw, format);
        assert!(
            !keys.is_empty(),
            "{} 一个顶层键都没扫到 —— 扫描本身失效了",
            path.display()
        );
        let unknown = configen::schema::unknown_top_level_keys(&raw, format);
        assert!(
            unknown.is_empty(),
            "{} 里的顶层键 {unknown:?} 被判成未知,但示例文件是通过校验的",
            path.display()
        );
        checked.extend(keys);
    }
    // 示例覆盖到的顶层键总数:太少说明这条守卫在空转.
    checked.sort();
    checked.dedup();
    assert!(
        checked.len() >= 10,
        "示例只覆盖了 {} 个顶层键,这条守卫覆盖面太窄:{checked:?}",
        checked.len()
    );
}

#[test]
fn valid_schema_has_no_errors() {
    let r = lint(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

/// 一份"什么都没写错"的普通 schema 不能产生**任何** warning.
///
/// 这条是给归一化差异检测划的底线:那些 `validate_*` 会把没写的 Option 字段填上
/// 默认值(如 `output.auto_save_interval_ms`、`item.actions[].timeout_ms`),拿
/// 「归一化前后整体是否相等」来判断,会把每个正常字段都报成警告 —— 警告一旦变成
/// 噪音,作者就会彻底无视它,比不报更糟.
#[test]
fn lint_stays_silent_on_a_plain_valid_schema() {
    let r = lint(
        r#"{"window":{"width":800,"height":600,"resizable":true},
            "output":{"path":"out.json"},
            "configs":[{"key":"a","label":"A","type":"boolean","default":true,
              "actions":[{"label":"跑一下","commands":[{"command":"echo"}]}]}]}"#,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        r.warnings.is_empty(),
        "合法 schema 不该有 warning:{:?}",
        r.warnings
    );
}

/// 空串命令启动侧会被静默丢,含 NUL 的命令要到 spawn 才炸成「启动 …失败」——
/// 两者都必须在 lint 层报出来(带位置),不能靠运行时的间接证据.
#[test]
fn lint_flags_empty_and_nul_action_commands() {
    // 空串:DSL 一条、item action 一条、post_save 一条.
    let empty = lint(
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true,
            "actions":[{"label":"跑","commands":[{"command":""}]}]}],
            "actions":{"go":{"commands":[
                {"command":""},
                {"command":"sp\u0000m","shell":false}]}},
            "post_save":{"enabled":true,"commands":[{"command":"  "}]},
            "output":{"path":"out.json"}}"#,
    );
    assert!(
        empty.errors.iter().any(|e| e.contains("actions[\"go\"]")),
        "DSL 空命令没报:{:?}",
        empty.errors
    );
    assert!(
        empty.errors.iter().any(|e| e.contains("actions[1]")),
        "item action 序号没报:{:?}",
        empty.errors
    );
    assert!(
        empty
            .errors
            .iter()
            .any(|e| e.contains("post_save 第 1 条命令")),
        "post_save 空命令没报:{:?}",
        empty.errors
    );
    // NUL 与 \u0000:同样的两条报 error.
    let nul = lint(
        r#"{"configs":[],"actions":{"go":{"commands":[
            {"command":"sp\u0000m","shell":false}]}},
            "output":{"path":"out.json"}}"#,
    );
    assert!(
        nul.errors.iter().any(|w| w.contains("NUL")),
        "NUL 命令没报:{:?}",
        nul.errors
    );
}

/// 正常命令(哪怕带空格/特殊 Unicode)不受误伤;ERROR 的退出码契约由 e2e 层钉.
#[test]
fn lint_silent_on_normal_action_commands() {
    let clean = lint(
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true,
            "actions":[{"label":"跑","commands":[{"command":"亿美元","shell":false}]},
            {"label":"空参","commands":[{"command":"tool","args":["--title","","中文"],"shell":false}]}]}],
            "output":{"path":"out.json"}}"#,
    );
    assert!(clean.errors.is_empty(), "{:?}", clean.errors);
    assert!(
        !clean.warnings.iter().any(|w| w.contains("command")),
        "正常命令被误报警告:{:?}",
        clean.warnings
    );
}

#[test]
fn broken_json_is_an_error() {
    let r = lint("{ not json");
    assert_eq!(r.errors.len(), 1);
    assert!(r.errors[0].contains("解析失败"), "{:?}", r.errors);
}

/// 分组 key 重复:运行时能自愈(改名保住内容),校验器**不能**跟着放过.
///
/// 这条和 `invalid_item_is_reported_even_though_parse_silently_drops_it` 是同一个
/// 套路但方向相反:那次是 parse 丢东西而 linter 要报,这次是 parse 自己修好了
/// 而 linter 仍要报 —— 因为「文件里写的东西不作数」这件事只有作者能修,运行时
/// 悄悄换个名字只会让文件与界面永远对不上.
#[test]
fn lint_reports_duplicate_group_key_even_though_parse_repairs_it() {
    let raw = r#"{"groups":[
        {"key":"net","label":"网络","items":[
          {"key":"net.host","label":"主机","type":"string","default":"a"}]},
        {"key":"net","label":"端口","items":[
          {"key":"net.port","label":"端口","type":"integer","default":80}]}]}"#;
    // 前提:运行时不丢内容,只改名 —— 免得将来 parse 改成硬失败后这条测试失去意义.
    let (schema, _) = parse_schema_with_warnings(raw, None);
    assert_eq!(
        schema.groups.as_ref().unwrap().len(),
        2,
        "parse 应当改名而不是丢弃"
    );
    assert!(schema.all_items().iter().any(|i| i.key == "net.port"));

    let r = lint(raw);
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    assert!(r.errors[0].contains("分组 key 重复"), "{:?}", r.errors);
    assert!(r.errors[0].contains("net"), "{:?}", r.errors);
}

/// 三个同 key 的组只报一条,别把同一个 key 刷三遍 —— 重复的报错同样会变噪音.
#[test]
fn duplicate_group_key_reported_once_per_key() {
    let raw = r#"{"groups":[
        {"key":"a","label":"A1","items":[]},
        {"key":"a","label":"A2","items":[]},
        {"key":"a","label":"A3","items":[]}]}"#;
    let r = lint(raw);
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
}

/// 同一个配置项 key 在两个 group 里重复声明:运行时只保留第一份,后面的默认值/类型
/// 不生效.顶层重复由路径冲突报 error;group 里的这一份在收集冲突时被按 key 去重了,
/// 所以校验器得单独报.
#[test]
fn lint_reports_item_key_duplicated_across_groups() {
    let raw = r#"{"groups":[
        {"key":"net","label":"网络","items":[
          {"key":"host","label":"主机","type":"string","default":"a"}]},
        {"key":"db","label":"数据库","items":[
          {"key":"host","label":"主机","type":"string","default":"b"}]}]}"#;
    let r = lint(raw);
    assert_eq!(r.errors.len(), 0, "{:?}", r.errors);
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
    assert!(r.warnings[0].contains("host"), "{:?}", r.warnings);
    assert!(r.warnings[0].contains("net / db"), "{:?}", r.warnings);
}

/// 同一个组内重复声明、且默认值不一致时也只报一条,分组名不要重复写成 "g / g".
#[test]
fn conflicting_duplicate_item_in_the_same_group_is_reported_once() {
    let raw = r#"{"groups":[{"key":"g","label":"G","items":[
        {"key":"x","label":"X","type":"string","default":"a"},
        {"key":"x","label":"X2","type":"string","default":"b"}]}]}"#;
    let r = lint(raw);
    assert_eq!(r.errors.len(), 0, "{:?}", r.errors);
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
    assert!(r.warnings[0].contains("重复声明"), "{:?}", r.warnings);
    assert!(!r.warnings[0].contains("g / g"), "{:?}", r.warnings);
}

/// 两份声明完全一致 = 同一个值在两处展示,运行期没有东西被忽略,不该报警.
/// (`examples/schema.actions-unified.toml` 的 `cache_dir` 就是这种写法.)
#[test]
fn identical_duplicate_item_is_not_reported() {
    let raw = r#"{"groups":[
        {"key":"a","label":"A","items":[
          {"key":"x","label":"X","type":"string","default":"same"}]},
        {"key":"b","label":"B","items":[
          {"key":"x","label":"X","type":"string","default":"same"}]}]}"#;
    let r = lint(raw);
    assert!(
        !r.warnings.iter().any(|w| w.contains("重复声明")),
        "{:?}",
        r.warnings
    );
}

/// 越界 `default` 会被运行时就地 clamp —— 作者写进文件的值不作数,校验器要说.
///
/// **顶层与 group.items 都要查**:归一化曾经只跑顶层,同一份字段定义放进分组就不
/// clamp 了,分组里那条会一直显示越界值.校验器不能跟着只查一半.
#[test]
fn out_of_range_default_is_reported_at_both_levels() {
    let item = r#"{"key":"n","label":"N","type":"integer","default":100,"min":0,"max":10}"#;

    let top = lint(&format!(r#"{{"configs":[{item}]}}"#));
    assert_eq!(top.warnings.len(), 1, "{:?}", top.warnings);
    assert!(top.warnings[0].contains("clamp"), "{:?}", top.warnings);

    let grp = lint(&format!(
        r#"{{"groups":[{{"key":"g","label":"G","items":[{item}]}}]}}"#
    ));
    assert_eq!(
        grp.warnings.len(),
        1,
        "分组里的越界 default 漏报了:{:?}",
        grp.warnings
    );
    assert!(grp.warnings[0].contains("clamp"), "{:?}", grp.warnings);
}

/// 被丢弃的 action 同样要**两层都查**.`lint_schema` 里原先另有一个只跑
/// `schema.configs` 的循环,分组里丢掉的按钮永远不报 —— 和越界 default 是同一个漏法,
/// 现在两者共用一条 `all_items_with_scope` 循环.
#[test]
fn dropped_actions_are_reported_at_both_levels() {
    let item = r#"{"key":"a","label":"A","type":"boolean","default":true,
        "actions":[{"label":"","commands":[{"command":"echo"}]},
                   {"label":"好的","commands":[{"command":"echo"}]}]}"#;

    let top = lint(&format!(r#"{{"configs":[{item}]}}"#));
    assert_eq!(top.warnings.len(), 1, "{:?}", top.warnings);
    assert!(
        top.warnings[0].contains("action 被丢弃"),
        "{:?}",
        top.warnings
    );

    let grp = lint(&format!(
        r#"{{"groups":[{{"key":"g","label":"G","items":[{item}]}}]}}"#
    ));
    assert_eq!(
        grp.warnings.len(),
        1,
        "分组里丢掉的 action 漏报了:{:?}",
        grp.warnings
    );
    assert!(
        grp.warnings[0].contains("action 被丢弃"),
        "{:?}",
        grp.warnings
    );
}

/// `post_save` 整段被丢掉要报.这条一直在盲区里,而文档注释开头就写着它要覆盖
/// 「window / output / post_save 静默归一化」—— 提了 post_save,代码里却没有.
#[test]
fn post_save_dropped_entirely_is_reported() {
    let r = lint(
        r#"{"post_save":{"enabled":true,"commands":[]},
            "configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
    assert!(r.warnings[0].contains("post_save"), "{:?}", r.warnings);
}

/// `enabled: false` 是明确的"关掉",不是丢失 —— 报了就是噪音.
#[test]
fn post_save_disabled_is_not_reported() {
    let r = lint(
        r#"{"post_save":{"enabled":false,"commands":[{"command":"echo hi"}]},
            "configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    );
    assert!(
        r.warnings.is_empty(),
        "关掉 post_save 不该有告警:{:?}",
        r.warnings
    );
}

/// 一份正常的 post_save 不能有告警(兜底填 timeout 不算"被丢掉").
#[test]
fn valid_post_save_is_silent() {
    let r = lint(
        r#"{"post_save":{"enabled":true,"commands":[{"command":"echo hi"}]},
            "configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    );
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

/// 这一条是 `lint_schema` 存在的理由.
///
/// `parse_schema_with_warnings` 会把非法 item 静默 `retain` 掉、且不产生 warning ——
/// 那条路径服务于「让程序跑起来」.于是校验器必须自己再跑一遍 `validate_item`,
/// 否则 schema 作者永远不知道自己的字段被丢了.
///
/// 测试先把「静默丢弃」这个前提断言出来,再断言 linter 报得出来 —— 这样如果将来
/// parse 的行为变了(开始报 warning),这条测试会立刻提醒校验器可以简化.
#[test]
fn invalid_item_is_reported_even_though_parse_silently_drops_it() {
    let raw = r#"{"configs":[
        {"key":"ok","label":"A","type":"boolean","default":true},
        {"key":"bad","label":"B","type":"string_enum","default":"x","options":[]}
    ]}"#;
    let (parsed, warnings) = configen::schema::parse_schema_with_warnings(raw, None);
    assert_eq!(parsed.configs.len(), 1, "前提:非法项被静默丢弃");
    assert!(warnings.is_empty(), "前提:丢弃不进 warnings");

    let r = lint(raw);
    assert!(r.errors.iter().any(|e| e.contains("bad")), "{:?}", r.errors);
}

#[test]
fn invalid_item_inside_group_is_reported() {
    let r = lint(
        r#"{"groups":[{"key":"g","label":"G","items":[
            {"key":"bad","label":"B","type":"string_enum","default":"x","options":[]}
        ]}]}"#,
    );
    assert!(r.errors.iter().any(|e| e.contains("bad")), "{:?}", r.errors);
}

#[test]
fn duplicate_key_is_a_path_conflict() {
    let r = lint(
        r#"{"configs":[
            {"key":"a","label":"A","type":"boolean","default":true},
            {"key":"a","label":"A2","type":"boolean","default":false}
        ]}"#,
    );
    assert!(
        r.errors.iter().any(|e| e.contains("配置路径冲突")),
        "{:?}",
        r.errors
    );
}

/// 合法的屏幕坐标**不能**报「有越界值」—— 那会把用户引去查一个不存在的越界.
///
/// 历史:`window.x` / `window.y` 曾经完全失效(结构体上的 `#[serde(default)]` 把缺省的
/// `position` 填成 `Some(Center)`,而 `validate_window` 里 position 优先于坐标),
/// 于是**只要写了 x/y 就必报**这条越界警告,而坐标本身完全合法.
#[test]
fn valid_window_coordinates_are_not_reported_as_out_of_range() {
    let r = lint(
        r#"{"window":{"width":800,"height":600,"x":120,"y":340},
            "configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        r.warnings.is_empty(),
        "坐标合法就不该有告警:{:?}",
        r.warnings
    );
}

/// 同时给 `position` 和 `x` / `y` 时坐标会被丢掉,得说一声 —— 而且文案不能是
/// 「有越界值」(坐标没问题,那是写法冲突).
#[test]
fn position_and_coordinates_together_warn_about_the_coordinates() {
    let r = lint(r#"{"window":{"width":800,"height":600,"position":"center","x":5,"y":5}}"#);
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
    assert!(r.warnings[0].contains("x/y"), "{:?}", r.warnings);
    assert!(
        !r.warnings[0].contains("越界"),
        "坐标没越界,文案别这么说:{:?}",
        r.warnings
    );
}

/// 只给一个坐标:整个坐标模式作废(缺的那一半推不出来),位置回退 center.
#[test]
fn lone_window_coordinate_warns_that_it_takes_two() {
    let r = lint(r#"{"window":{"width":800,"height":600,"x":120}}"#);
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
    assert!(r.warnings[0].contains("成对"), "{:?}", r.warnings);
}

/// `position` 写成不认识的串时,这一句会被**静默忽略** —— 必须报出来.
///
/// 这个字段只有 raw 文本救得回来:`WindowConfig::position` 是
/// `Option<WindowPositionPreset>`,认不出的串和"压根没写"都是 `None`,解析完就分不出来了.
/// 示例文件自己的注释一度写着 `top_right`(合法值是 `topright`),照着抄的人不会得到
/// 任何反馈 —— `validate` 说 OK,窗口默默居中.
#[test]
fn unknown_window_position_string_is_reported() {
    let r = lint(r#"{"window":{"position":"top_right"}}"#);
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
    assert!(r.warnings[0].contains("top_right"), "{:?}", r.warnings);
    // 还得把合法值列出来,否则作者仍要回去翻文档.
    assert!(r.warnings[0].contains("topright"), "{:?}", r.warnings);
}

/// 不认识的 `position` + 成对的 `x` / `y`:实际是按坐标走 —— 文案**不能说反**.
///
/// 这是最容易写错的一条:`position` 落空后是 `None`,而 `None` 恰恰**激活**坐标模式,
/// 与「以 position 为准,`x`/`y` 被忽略」正好相反.
#[test]
fn unknown_position_with_coordinates_says_coordinates_win() {
    let r = lint(r#"{"window":{"position":"northwest","x":120,"y":340}}"#);
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
    assert!(r.warnings[0].contains("x / y"), "{:?}", r.warnings);
    assert!(
        !r.warnings[0].contains("以 position 为准"),
        "文案说反了:{:?}",
        r.warnings
    );
}

/// 合法值(含 `centre` 别名)不能误报.
#[test]
fn known_window_position_strings_are_silent() {
    for p in ["topleft", "centre", "bottomright"] {
        let r = lint(&format!(r#"{{"window":{{"position":"{p}"}}}}"#));
        assert!(r.warnings.is_empty(), "{p} 是合法值:{:?}", r.warnings);
    }
}

/// 越界告警要点名是哪个字段、改成了什么 —— `window` 有 8 个字段,只说「有越界值」
/// 等于没说:作者知道有东西被改了,但不知道是哪个.
#[test]
fn out_of_range_window_names_the_fields_and_new_values() {
    let r = lint(r#"{"window":{"width":10,"min_height":9999}}"#);
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
    let w = &r.warnings[0];
    assert!(w.contains("width: 10 → 560"), "{w}");
    assert!(w.contains("min_height: 9999 → 150"), "{w}");
}

/// `output.auto_save_interval_ms` 越界会被**重置为默认**(不是夹到上限),而且不吭声.
///
/// `0` 是最值得说的一档:写它的人多半想表达"别自动保存",拿到的却是 150ms —— 全套
/// 设置里最激进的那个,与意图正好相反.
#[test]
fn out_of_range_auto_save_interval_is_reported() {
    for bad in ["0", "99999999"] {
        let r = lint(&format!(
            r#"{{"output":{{"path":"/tmp/o.json","auto_save_interval_ms":{bad}}}}}"#
        ));
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains("auto_save_interval_ms")),
            "{bad} 越界应报出来:{:?}",
            r.warnings
        );
        assert!(
            r.warnings.iter().any(|w| w.contains("150")),
            "要说明改成了什么:{:?}",
            r.warnings
        );
    }
}

/// 范围内的值不能误报,没写的也不能 —— 「没写的字段被填上默认值」按本文件口径不报.
#[test]
fn sane_auto_save_intervals_are_silent() {
    for ok in ["1", "150", "60000"] {
        let r = lint(&format!(
            r#"{{"output":{{"path":"/tmp/o.json","auto_save_interval_ms":{ok}}}}}"#
        ));
        assert!(r.warnings.is_empty(), "{ok} 是合法值:{:?}", r.warnings);
    }
    let r = lint(r#"{"output":{"path":"/tmp/o.json"}}"#);
    assert!(r.warnings.is_empty(), "没写不该报:{:?}", r.warnings);
}

/// action 的 `timeout_ms` 越界同样会被重置为默认.分组里的也要报 ——
/// 「顶层写一遍、分组里漏一遍」是这个校验器反复栽过的坑.
#[test]
fn out_of_range_action_timeout_is_reported_in_both_scopes() {
    let action = r#""actions":[{"label":"Go","timeout_ms":99999999,
        "commands":[{"command":"echo"}]}]"#;
    let top = lint(&format!(
        r#"{{"configs":[{{"key":"a","label":"A","type":"boolean","default":true,{action}}}]}}"#
    ));
    assert!(
        top.warnings.iter().any(|w| w.contains("timeout_ms")),
        "顶层:{:?}",
        top.warnings
    );

    let grouped = lint(&format!(
        r#"{{"groups":[{{"key":"g","label":"G","items":[{{"key":"a","label":"A","type":"boolean","default":true,{action}}}]}}]}}"#
    ));
    assert!(
        grouped.errors.is_empty(),
        "分组 JSON 本身要合法,否则测的是解析失败:{:?}",
        grouped.errors
    );
    assert!(
        grouped.warnings.iter().any(|w| w.contains("timeout_ms")),
        "分组里:{:?}",
        grouped.warnings
    );
    assert!(
        grouped.warnings.iter().any(|w| w.contains("分组 \"g\"")),
        "分组里的告警要带定位:{:?}",
        grouped.warnings
    );
}

/// 归一化差异要报出来:运行时会把越界值静默改掉,用户不会知道.
#[test]
fn out_of_range_window_is_a_warning() {
    let r = lint(
        r#"{"window":{"width":10},
            "configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        r.warnings.iter().any(|w| w.contains("window")),
        "{:?}",
        r.warnings
    );
}

#[test]
fn format_path_mismatch_is_a_warning() {
    let r = lint(
        r#"{"output":{"path":"out.json","format":"toml"},
            "configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    );
    assert!(
        r.warnings.iter().any(|w| w.contains("扩展名")),
        "{:?}",
        r.warnings
    );
}

/// TOML 走同一套校验(按扩展名分派).
#[test]
fn toml_schema_is_linted_too() {
    let raw = "\n[[configs]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"boolean\"\ndefault = true\n";
    let r = lint_schema(raw, Path::new("s.toml"), Lang::Zh);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
}

/// `[[groups]]` 顶层写**任何一个** item 专属字段都要报出来.
///
/// 这条是**被漏报逼出来的**.原先那份清单是手写常量,注释写着「`ConfigItem` 增删字段时
/// 同步维护」—— 实测漏了 8 个:`alpha` / `bool_widget` / `disabled_tooltip` /
/// `monospace` / `option_values` / `path_filter` / `path_kind` / `secret`.作者把
/// `secret = true` 写在组上,界面照常打开、掩码没生效、`validate` 一个字都不说.
///
/// 判据**不抄清单**:逐个喂 `group_misuse_fields()` 自己算出来的键.以后 `ConfigItem`
/// 加了新字段,只要它不在 `ConfigGroup` 上,这条测试自动跟着覆盖 —— 不需要有人记得
/// 回来补一行(那正是原来漏掉 8 个的原因).
///
/// 值一律给字符串:测的是"键被认出来",不是值的类型.`ConfigGroup` 不认识的键 serde
/// 一律忽略,所以类型给错也不影响整份 schema 解析成功.
#[test]
fn lint_reports_every_item_only_field_on_a_group() {
    let keys = configen::schema::group_misuse_fields();
    assert!(
        !keys.is_empty(),
        "推导出的误用清单是空的 —— 两个 struct 的字段集合有一个取不到,这条守卫已经失效"
    );
    let mut keys: Vec<&String> = keys.iter().collect();
    keys.sort();
    for k in keys {
        let r = lint(&format!(
            r#"{{"groups":[{{"key":"g","label":"G","{k}":"x",
                "items":[{{"key":"a","label":"A","type":"string","default":""}}]}}]}}"#
        ));
        assert!(r.errors.is_empty(), "{k}: schema 本身合法:{:?}", r.errors);
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains("items[]") && w.contains(k.as_str())),
            "`{k}` 写在 [[groups]] 顶层等于没写,却没人说:{:?}",
            r.warnings
        );
    }
}

/// 对照组:`ConfigGroup` **自己有**的字段写在组上不能报.
///
/// `hidden` / `show_when` 是这一对的经典:两个类型都有,写在组上完全合法.差集推导
/// 天然把它们排除在外 —— 这条钉住"天然"这两个字,免得以后有人往推导里加过滤条件时
/// 顺手把它们捞进来.
#[test]
fn lint_does_not_flag_group_own_fields() {
    for k in ["hidden", "show_when", "preset", "accent", "width", "margin"] {
        let value = match k {
            "hidden" => "true".to_string(),
            "show_when" => r#"{"key":"a","equals":""}"#.to_string(),
            "accent" => r##""#3B82F6""##.to_string(),
            "margin" => "[1,1]".to_string(),
            _ => r#""fill""#.to_string(),
        };
        let r = lint(&format!(
            r#"{{"groups":[{{"key":"g","label":"G","{k}":{value},
                "items":[{{"key":"a","label":"A","type":"string","default":""}}]}}]}}"#
        ));
        assert!(
            !r.warnings.iter().any(|w| w.contains("items[]")),
            "`{k}` 本来就对 group 生效,被误报成误用:{:?}",
            r.warnings
        );
    }
}

/// group 顶层误用 item 专属字段:serde 静默忽略,作者写完以为生效.
#[test]
fn lint_reports_group_field_misuse() {
    let r = lint(
        r#"{"groups":[{"key":"g","label":"G","default":true,
            "items":[{"key":"a","label":"A","type":"boolean","default":true}]}]}"#,
    );
    assert!(
        r.warnings.iter().any(|w| w.contains("items[]")),
        "要告诉作者字段该放哪:{:?}",
        r.warnings
    );
}

/// actions 里空 label / 空命令的条目会被静默丢弃 —— 界面照常渲染,但那个按钮永不生效.
#[test]
fn lint_reports_normalized_actions() {
    let r = lint(
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true,
            "actions":[{"label":"","commands":[{"command":"echo"}]}]}]}"#,
    );
    assert!(r.errors.is_empty(), "schema 本身是合法的:{:?}", r.errors);
    assert!(
        r.warnings.iter().any(|w| w.contains("action")),
        "{:?}",
        r.warnings
    );
}

/// 对照组:合法的 actions 不该被误报 —— 否则这个警告会变成噪音,作者干脆无视.
#[test]
fn lint_does_not_flag_valid_actions() {
    let r = lint(
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true,
            "actions":[{"label":"跑一下","commands":[{"command":"echo"}]}]}]}"#,
    );
    assert!(
        !r.warnings.iter().any(|w| w.contains("action")),
        "合法 actions 被误报:{:?}",
        r.warnings
    );
}

// ---------------------------------------------------------------------------
// apply_output_override
// ---------------------------------------------------------------------------

const ONE_BOOL: &str = r#"{"configs":[{"key":"k","label":"K","type":"boolean","default":true}]}"#;

#[test]
fn output_override_rewrites_path_and_format() {
    let mut schema = configen::schema::parse_schema(
        r#"{"output":{"path":"a.json","format":"json"},
            "configs":[{"key":"k","label":"K","type":"boolean","default":true}]}"#,
    );
    configen::cli::apply_output_override(&mut schema, Path::new("/tmp/out.toml"));
    let o = schema.output.expect("output 应被写入");
    assert!(
        o.path.to_string_lossy().ends_with("out.toml"),
        "{:?}",
        o.path
    );
    // 格式必须跟着扩展名走,否则 `--output a.toml` 会写出 JSON 内容.
    assert_eq!(o.format, configen::schema::OutputFormat::Toml);
    // 其余字段保留.
    assert_eq!(o.save_mode, configen::schema::SaveMode::Auto);
}

/// schema 里根本没有 output 段时也要能覆盖 —— 否则 `--output` 对简洁 schema 无效.
#[test]
fn output_override_works_without_existing_output_section() {
    let mut schema = configen::schema::parse_schema(ONE_BOOL);
    assert!(schema.output.is_none(), "前提:schema 没写 output");
    configen::cli::apply_output_override(&mut schema, Path::new("/tmp/x.json"));
    assert!(schema.output.is_some());
}

// ---------------------------------------------------------------------------
// 启动接线
// ---------------------------------------------------------------------------

/// `--schema` 必须强制 legacy 单 schema 模式.
///
/// 这是甲-2 的核心语义:显式旗标必须权威,否则 cwd 里存在 manifest.json 时
/// `--schema` 会被静默盖掉,用户看到的是「我传了参数却没生效」.
#[test]
fn explicit_schema_flag_forces_legacy_mode() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("s.json");
    std::fs::write(&path, ONE_BOOL).unwrap();

    let app = configen::app::ConfigApp::new_with(configen::cli::StartupOptions {
        schema: Some(path.clone()),
        ..Default::default()
    });
    assert!(app.legacy_mode, "--schema 必须强制 legacy 模式");
    let s = app.sessions.values().next().expect("必有 session");
    assert!(
        matches!(&s.source, configen::io::SchemaSource::File(p) if *p == path),
        "session 的 source 应指向 --schema 给的文件"
    );
}

/// `--log` 与"哪种模式"**毫无关系**:它既不像 `--schema` 那样强制 legacy,
/// 也不参与显式文件存在性校验(日志文件本来就该由 sink 创建).
///
/// 这条守的是 `boot.rs` 的 `force_legacy` —— 顺手把 `--log` 加进那个 `||` 的症状是
/// 「我只想开日志,结果 tab 全没了」.给显式 manifest 是为了不走 4 级发现,
/// 免得测试结果取决于本机 `~/configen/manifest.json` 存不存在.
#[test]
fn log_flag_does_not_force_legacy_mode() {
    let dir = tempdir().unwrap();
    let manifest = dir.path().join("manifest.json");
    std::fs::write(&manifest, r#"{"version":1,"schemas":[]}"#).unwrap();

    let app = configen::app::ConfigApp::new_with(configen::cli::StartupOptions {
        manifest: Some(manifest),
        log: Some(dir.path().join("run.log")),
        ..Default::default()
    });
    assert!(!app.legacy_mode, "--log 不该把 app 踢出 manifest 模式");
}

/// `alpha` 只被 `type: "color"` 的渲染路径读取.写在 boolean 上 serde 照样收下,
/// 于是作者以为开了透明度,实际什么都没发生 —— 正是 `validate` 该报的那一类.
#[test]
fn lint_reports_alpha_on_non_color_item() {
    let r = lint(
        r##"{"configs":[{"key":"a","label":"A","type":"boolean","default":true,"alpha":true}]}"##,
    );
    assert!(r.errors.is_empty(), "schema 本身是合法的:{:?}", r.errors);
    assert!(
        r.warnings.iter().any(|w| w.contains("alpha")),
        "写了却不生效的 alpha 要报出来:{:?}",
        r.warnings
    );
}

/// 对照组:color 类型上的 alpha 是正常用法,不该被误报.
#[test]
fn lint_does_not_flag_alpha_on_color_item() {
    let r = lint(
        r##"{"configs":[{"key":"a","label":"A","type":"color","default":"#00000080","alpha":true}]}"##,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        !r.warnings.iter().any(|w| w.contains("alpha")),
        "color 上合法的 alpha 被误报:{:?}",
        r.warnings
    );
}

/// 非法颜色 default 必须让 `validate` 退出码非 0 ——
/// 否则作者在 CI 里看不到,只能等打开 GUI 才发现控件显示的是兜底色.
#[test]
fn lint_reports_invalid_color_default_as_error() {
    let r = lint(r##"{"configs":[{"key":"a","label":"A","type":"color","default":"#4A90E"}]}"##);
    assert!(
        r.errors.iter().any(|e| e.contains("color")),
        "{:?}",
        r.errors
    );
}

/// 未知的 path_kind 会静默回退 `file` —— 作者写 `"directoryr"` 时应该被告知,
/// 而不是打开对话框才发现选的是文件.
#[test]
fn lint_reports_unknown_path_kind() {
    let r = lint(
        r#"{"configs":[{"key":"p","label":"P","type":"path","default":"","path_kind":"directoryr"}]}"#,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        r.warnings.iter().any(|w| w.contains("path_kind")),
        "{:?}",
        r.warnings
    );
}

/// 对照组:合法的 path_kind 与 path_filter 组合不该被误报.
#[test]
fn lint_does_not_flag_valid_path_kinds() {
    let file = lint(
        r#"{"configs":[{"key":"p","label":"P","type":"path","default":"","path_kind":"file","path_filter":"json,toml"}]}"#,
    );
    assert!(file.errors.is_empty(), "{:?}", file.errors);
    assert!(
        !file.warnings.iter().any(|w| w.contains("path_")),
        "合法 path 用法被误报:{:?}",
        file.warnings
    );

    let dir = lint(
        r#"{"configs":[{"key":"p","label":"P","type":"path","default":"","path_kind":"directory"}]}"#,
    );
    assert!(
        !dir.warnings.iter().any(|w| w.contains("path_")),
        "{:?}",
        dir.warnings
    );
}

/// 目录选择器上的 path_filter 不会生效 —— 目录对话框没有扩展名过滤.
#[test]
fn lint_reports_path_filter_on_directory() {
    let r = lint(
        r#"{"configs":[{"key":"p","label":"P","type":"path","default":"","path_kind":"directory","path_filter":"json"}]}"#,
    );
    assert!(
        r.warnings.iter().any(|w| w.contains("path_filter")),
        "{:?}",
        r.warnings
    );
}

/// path_kind 写在非 path 类型上等于没写.
#[test]
fn lint_reports_path_kind_on_non_path_item() {
    let r = lint(
        r#"{"configs":[{"key":"a","label":"A","type":"string","default":"","path_kind":"file"}]}"#,
    );
    assert!(
        r.warnings.iter().any(|w| w.contains("path_kind")),
        "{:?}",
        r.warnings
    );
}

/// secret 只被 `type: "string"` 的渲染路径读取.
#[test]
fn lint_reports_secret_on_non_string_item() {
    let r = lint(
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true,"secret":true}]}"#,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        r.warnings.iter().any(|w| w.contains("secret")),
        "{:?}",
        r.warnings
    );
}

/// 对照组:string 上的 secret 是正常用法.
#[test]
fn lint_does_not_flag_secret_on_string_item() {
    let r =
        lint(r#"{"configs":[{"key":"a","label":"A","type":"string","default":"","secret":true}]}"#);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        !r.warnings.iter().any(|w| w.contains("secret")),
        "string 上合法的 secret 被误报:{:?}",
        r.warnings
    );
}

/// multi_enum 不支持 option_values —— 落盘是数组,再把每项映射成 scalar 读回时
/// 还得反查,收益不抵复杂度.写了要报出来,别让它静默失效.
#[test]
fn lint_reports_option_values_on_multi_enum() {
    let r = lint(
        r#"{"configs":[{"key":"k","label":"K","type":"multi_enum","options":["a"],
            "default":[],"option_values":{"a":1}}]}"#,
    );
    assert!(
        r.warnings.iter().any(|w| w.contains("option_values")),
        "{:?}",
        r.warnings
    );
}

/// `options` 只被 string_enum / multi_enum / combo 三条渲染路径读取.
///
/// 写在其它的 type 上 serde 照样收下,但没有任何代码会读它 —— 作者写完以为
/// 候选表生效了(比如给 boolean 配「是 / 否」两个候选),界面却照常渲染成勾选框.
/// 与 `option_values` 同属「静默失效」,必须报出来.
#[test]
fn lint_reports_options_on_non_enum_type() {
    let r = lint(
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true,
            "options":["是","否"]}]}"#,
    );
    assert!(
        r.warnings.iter().any(|w| w.contains("options")),
        "{:?}",
        r.warnings
    );
}

/// 对照组:string_enum / multi_enum / combo 三种类型上的 options 都是正常用法.
/// combo 的 options 只是建议而非约束 —— 但它确实会被渲染成候选下拉,不是失效字段.
#[test]
fn lint_does_not_flag_options_on_enum_types() {
    let cases = [
        (
            "string_enum",
            r#""options":["a","b"],"default":"a""#.to_string(),
        ),
        (
            "multi_enum",
            r#""options":["a","b"],"default":["a"]"#.to_string(),
        ),
        ("combo", r#""options":["a","b"],"default":"""#.to_string()),
    ];
    for (ty, fields) in cases {
        let r = lint(&format!(
            r#"{{"configs":[{{"key":"a","label":"A","type":"{ty}",{fields}}}]}}"#
        ));
        assert!(r.errors.is_empty(), "{ty}: {:?}", r.errors);
        assert!(
            !r.warnings.iter().any(|w| w.contains("写了 options")),
            "{ty} 上合法的 options 被误报:{:?}",
            r.warnings
        );
    }
}

/// `format` / `number_widget` 只被 `render_number` / `render_integer` 读,
/// `choices_style` 只被 `render_enum` / `render_multi_enum` 读 —— 一共就这六处,
/// 写在别的类型上没有任何代码会看它.
///
/// 这三条原先不在 `TYPE_GATED_FIELDS` 里:`options` / `alpha` 那一批是"同一个字段
/// 被多条渲染路径共享",而它们是"字段只属于某几个控件" —— 同一种漏法换了个来源.
/// 实测确认过:写在错类型上 `validate` 一个字都不说,界面也如实按缺省渲染.
#[test]
fn lint_reports_number_and_enum_widget_fields_on_wrong_types() {
    // (字段片段, 不生效的 type, 生效的 type)
    let cases: &[(&str, &[&str], &[&str])] = &[
        (
            r#""format":"hex""#,
            &["boolean", "string", "string_enum", "string_list"],
            &["number", "integer"],
        ),
        (
            r#""number_widget":"slider""#,
            &["boolean", "string", "string_enum", "multi_enum"],
            &["number", "integer"],
        ),
        (
            r#""choices_style":"radio""#,
            &["boolean", "string", "number"],
            &["string_enum", "multi_enum"],
        ),
        (
            r#""bool_widget":"switch""#,
            &["string", "number", "string_enum", "string_list"],
            &["boolean"],
        ),
    ];
    for (fragment, wrong_types, good_types) in cases {
        let field = fragment
            .trim_start_matches('"')
            .split('"')
            .next()
            .expect("片段以引号开头");
        for ty in *wrong_types {
            let r = lint(&schema_with_item(ty, &format!(",{fragment}")));
            assert!(r.errors.is_empty(), "{field} on {ty}: {:?}", r.errors);
            assert!(
                r.warnings
                    .iter()
                    .any(|w| w.contains(&format!("写了 {field}"))),
                "{field} 写在 {ty} 上等于没写,却没人说:{:?}",
                r.warnings
            );
        }
        for ty in *good_types {
            let r = lint(&schema_with_item(ty, &format!(",{fragment}")));
            assert!(
                !r.warnings
                    .iter()
                    .any(|w| w.contains(&format!("写了 {field}"))),
                "{field} 在 {ty} 上本来就生效,被误报:{:?}",
                r.warnings
            );
        }
    }
}

/// `validate` 的覆盖面必须跟解析路径跑的归一化清单逐条对齐.
///
/// `lint_schema` 的文档注释里就写着这句话,而它已经漂过一次:`post_save` 曾经被漏掉
/// (解析时 `validate_post_save` 照跑,`validate` 一个字都不查).这种漂移两边各自
/// 都自洽 —— 解析路径不管谁在检查它,`validate` 也不知道自己少了一条 —— 只有把
/// 两份清单摆在一起才看得出来.
///
/// 判据只到「名字在不在」这一层:从 `parse.rs` 里提取所有 `validate_*` / `normalize_*`
/// 调用,要求在 `cli.rs` 里也出现.名字在 ≠ 查得对,用法对不对归那批行为测试管;
/// 这条防的是**整个函数被漏掉**,那正是实际发生过的形态.
///
/// **字段级的同类守卫试过,放弃了**:想按「函数体里有 `to_ascii_lowercase`」认出所有
/// 会静默回退的字符串枚举访问器,实测 `src/schema/` 下提取到 11 个,其中 3 个是噪音
/// (`as_str` / `motion_config` / `path_filter_exts`),还漏掉两个宏生成的
/// (`preset_kind` / `width_strategy`).补一张例外表 + 一张补充表就是把这轮要消灭的
/// 「同一份事实写两份」原样搬进测试里,还得跟着改名走.所以字段级仍靠逐个字段的行为
/// 测试兜:`enum_values_named_in_the_warning_are_actually_accepted` 那类.
#[test]
fn validate_names_every_normalizer_the_parse_path_runs() {
    /// 组合函数:`normalize_item` 自己只做 `validate_item` + `validate_actions` +
    /// 默认值收口这三件事,每一件在 `cli.rs` 里都有对应的检查,所以它不必单独出现.
    const COMPOSITES: &[&str] = &["normalize_item"];

    let re = regex::Regex::new(r"\b((?:validate|normalize)_[a-z0-9_]+)\s*\(").unwrap();
    let names = |src: &str| -> std::collections::BTreeSet<String> {
        src.lines()
            // 整行注释里出现的名字是**提到**,不是调用 —— 按调用算会凭空要求
            // `cli.rs` 补一条,把"函数改名了"和"这里只是引用它"混成一回事.
            .filter(|l| !l.trim_start().starts_with("//"))
            .flat_map(|l| re.captures_iter(l))
            .map(|c| c[1].to_owned())
            .collect()
    };

    let parse = names(include_str!("../src/schema/parse.rs"));
    let cli = names(include_str!("../src/cli/mod.rs"));
    assert!(
        parse.len() >= 5,
        "只从 parse.rs 里提取到 {} 个归一化函数 —— 命名规则变了,这条守卫已经失效:{parse:?}",
        parse.len()
    );

    let missing: Vec<&String> = parse
        .iter()
        .filter(|n| !cli.contains(*n) && !COMPOSITES.contains(&n.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "这些归一化解析时照跑,`validate` 一个字都不查:{missing:?}\n\
         要么在 `lint_schema` 里补上对应检查,要么(确实是组合函数)加进 COMPOSITES 并写清理由"
    );
}

/// monospace 只被 string / string_list 的渲染路径读取.
#[test]
fn lint_reports_monospace_on_wrong_type() {
    let r = lint(
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true,"monospace":true}]}"#,
    );
    assert!(
        r.warnings.iter().any(|w| w.contains("monospace")),
        "{:?}",
        r.warnings
    );
}

/// 对照组:string 与 string_list 上的 monospace 都是正常用法.
#[test]
fn lint_does_not_flag_monospace_on_string_types() {
    for ty in ["string", "string_list"] {
        let default = if ty == "string" { "\"\"" } else { "[]" };
        let r = lint(&format!(
            r#"{{"configs":[{{"key":"a","label":"A","type":"{ty}","default":{default},"monospace":true}}]}}"#
        ));
        assert!(r.errors.is_empty(), "{ty}: {:?}", r.errors);
        assert!(
            !r.warnings.iter().any(|w| w.contains("monospace")),
            "{ty} 上合法的 monospace 被误报:{:?}",
            r.warnings
        );
    }
}

/// string_list 上的 path_kind / path_filter 是正常用法,不该被当成误用.
#[test]
fn lint_does_not_flag_path_fields_on_string_list() {
    let r = lint(
        r#"{"configs":[{"key":"a","label":"A","type":"string_list","default":[],
            "path_kind":"file","path_filter":"json"}]}"#,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        !r.warnings.iter().any(|w| w.contains("path_")),
        "{:?}",
        r.warnings
    );
}

/// string_list 上的 path_kind 值写错同样要报 —— 每一行都开对话框,写错影响更大.
#[test]
fn lint_reports_unknown_path_kind_on_string_list() {
    let r = lint(
        r#"{"configs":[{"key":"a","label":"A","type":"string_list","default":[],
            "path_kind":"folderz"}]}"#,
    );
    assert!(
        r.warnings.iter().any(|w| w.contains("path_kind")),
        "{:?}",
        r.warnings
    );
}

// ---------------------------------------------------------------------------
// 字符串枚举写错 = 静默回退缺省值(与 `window.position` 同一个成因)
//
// 这十来个字段共用一套"认不得就用缺省值"的解析器,后果也一样:界面照常打开,
// 只是长得跟作者想的不一样 —— 而作者以为自己写的那句生效了.所以逐个都要报.
// ---------------------------------------------------------------------------

/// 造一份只含一个配置项的最小 schema;`extra` 是塞进该项的额外字段(自带前导逗号).
///
/// 表驱动测试得按 type 补齐必需字段:`string_enum` 少了 `options` 直接解析失败,
/// 那时测试就变成在测解析错误,而不是在测它想测的那条检查.
fn schema_with_item(ty: &str, extra: &str) -> String {
    let required = match ty {
        "string_enum" => r#""options":["a","b"],"default":"a""#,
        "multi_enum" => r#""options":["a","b"],"default":[]"#,
        "string_list" => r#""default":[]"#,
        "number" => r#""default":0"#,
        "integer" => r#""default":0"#,
        "boolean" => r#""default":true"#,
        // `date` 的 `default` 必须是真实存在的 YYYY-MM-DD,空串会被判非法 ——
        // 少了这一条,拿 date 当"不适用的类型"的用例测到的是 default 非法,
        // 而不是它想测的那条门控(实测踩过).`color` / `key_value` 同理.
        "date" => r#""default":"2024-01-01""#,
        "color" => r##""default":"#FFFFFF""##,
        "key_value" => r#""default":{}"#,
        _ => r#""default":"""#,
    };
    // 拼接而不是 `format!`:这段 JSON 里的花括号要写成 `{{` / `}}`,多一个少一个
    // 编译期才发现,读的人也算不清哪个 `}` 是哪个.
    let mut raw = String::from(r#"{"configs":[{"key":"a","label":"A","type":""#);
    raw.push_str(ty);
    raw.push_str(r#"","#);
    raw.push_str(required);
    raw.push_str(extra);
    raw.push_str("}]}");
    raw
}

/// 写错的字符串枚举值必须逐个报出来.
///
/// 判据用 `"字段名 = "` 而不是 `contains(字段名)`:同一个字段名会出现在别的告警里
/// (`path_kind` 就被「只对 path 生效」那条提到),那样的断言会在漏报时照样通过.
#[test]
fn lint_reports_every_unknown_string_enum_value() {
    let r = lint(
        r#"{"configs":[{"key":"a","label":"A","type":"string","default":"",
            "preset":"crad","emphasis":"strogn","align":"cntre","actions_align":"mid",
            "width":"aut","divider_style":"dash","choices_style":"radios",
            "number_widget":"slidr","format":"byte","path_kind":"directoryr",
            "bool_widget":"swtich"}]}"#,
    );
    assert!(r.errors.is_empty(), "schema 本身合法:{:?}", r.errors);
    for field in [
        "preset",
        "emphasis",
        "align",
        "actions_align",
        "width",
        "divider_style",
        "choices_style",
        "number_widget",
        "format",
        "path_kind",
        "bool_widget",
    ] {
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains(&format!("{field} = "))),
            "{field} 写错却没报:{:?}",
            r.warnings
        );
    }
}

/// 对照组:提示文案里列出的每个合法值都必须零告警.
///
/// 这条同时钉住两张表的一致性 —— 报「写错」的判据取自访问器,而文案里的清单是手写的;
/// 手写的清单要是列了个访问器认不得的值,提示就等于在教人写错.
#[test]
fn lint_is_silent_for_every_documented_enum_value() {
    // (字段, 合法值清单, 该字段生效的 type)
    let cases: &[(&str, &[&str], &str)] = &[
        (
            "preset",
            &[
                "card",
                "flat",
                "underlined",
                "bordered",
                "minimal",
                "ghost",
                "pill",
                "outlined",
                "accented",
            ],
            "string",
        ),
        ("emphasis", &["normal", "strong", "weak"], "string"),
        ("align", &["left", "center", "right"], "string"),
        ("actions_align", &["left", "right"], "string"),
        ("width", &["fill", "auto"], "string"),
        (
            "divider_style",
            &["solid", "dashed", "thick", "double", "dotted"],
            "string",
        ),
        (
            "choices_style",
            &["dropdown", "radio", "segmented"],
            "string_enum",
        ),
        ("number_widget", &["drag", "slider", "stepper"], "number"),
        ("bool_widget", &["checkbox", "switch"], "boolean"),
        (
            "format",
            &[
                "raw",
                "hex",
                "bytes",
                "si_bytes",
                "duration_seconds",
                "duration_ms",
                "percentage",
                "seconds",
            ],
            "number",
        ),
        ("path_kind", &["file", "directory", "save_file"], "path"),
    ];
    for (field, values, ty) in cases {
        for v in *values {
            let r = lint(&schema_with_item(ty, &format!(r#","{field}":"{v}""#)));
            assert!(r.errors.is_empty(), "{field}={v}: {:?}", r.errors);
            assert!(
                !r.warnings
                    .iter()
                    .any(|w| w.contains(&format!("{field} = "))),
                "{field}=\"{v}\" 是合法值却被报成写错:{:?}",
                r.warnings
            );
        }
    }
}

/// 提示文案里承诺"合法值: …"的那串,必须真的合法.
///
/// 这条**不抄任何清单**:它从上一条告警自己的输出里把清单抠出来,再逐个喂回 `lint`.
/// 抄一份清单来对只能证明"清单 vs 抄件"一致,而两张表会各漏各的 —— 文案里多列一个
/// 访问器其实不认的值,等于当场教作者写错,而作者没有任何办法知道.
#[test]
fn enum_values_named_in_the_warning_are_actually_accepted() {
    // (字段, 写错的值, 该字段生效的 type)
    let cases: &[(&str, &str, &str)] = &[
        ("preset", "crad", "string"),
        ("emphasis", "strogn", "string"),
        ("align", "cntre", "string"),
        ("actions_align", "mid", "string"),
        ("width", "aut", "string"),
        ("divider_style", "dash", "string"),
        ("choices_style", "radios", "string_enum"),
        ("number_widget", "slidr", "number"),
        ("bool_widget", "swtich", "boolean"),
        ("format", "byte", "number"),
        ("path_kind", "directoryr", "path"),
    ];
    for (field, bogus, ty) in cases {
        let r = lint(&schema_with_item(ty, &format!(r#","{field}":"{bogus}""#)));
        let msg = r
            .warnings
            .iter()
            .find(|w| w.contains(&format!("{field} = ")))
            .unwrap_or_else(|| panic!("{field}=\"{bogus}\" 没报:{:?}", r.warnings));
        let listed: Vec<&str> = msg
            .split("合法值: ")
            .nth(1)
            .unwrap_or_else(|| panic!("{field} 的告警没给出合法值:{msg}"))
            .split(" / ")
            .map(str::trim)
            .collect();
        assert!(
            listed.len() >= 2,
            "{field} 的合法值清单可疑({msg}),分隔符一改这条测试就会静默失去意义"
        );
        for v in listed {
            let r = lint(&schema_with_item(ty, &format!(r#","{field}":"{v}""#)));
            assert!(
                !r.warnings
                    .iter()
                    .any(|w| w.contains(&format!("{field} = "))),
                "{field}=\"{v}\" 被文案列为合法值,实际却被报成写错 —— 文案在教人写错:{msg}"
            );
        }
    }
}

/// 缺省值自己的写法不算写错.
///
/// 它们的结果和"写错"**一模一样**,只能靠实现里 `absent` 那一列豁免 —— 那一列写错
/// 的代价是误报,所以单独钉一遍:`emphasis: "normal"` 跟写 `"strogn"` 落到同一个
/// `Emphasis::Normal`,要是没豁免,合法配置会被报成错的.
#[test]
fn lint_accepts_the_spelling_of_the_default_value() {
    for (field, value) in [
        ("preset", "none"),
        ("emphasis", "normal"),
        ("align", "left"),
        ("actions_align", "right"),
        ("width", "fill"),
        ("divider_style", "solid"),
        ("choices_style", "dropdown"),
        ("number_widget", "drag"),
        ("bool_widget", "checkbox"),
        ("format", "raw"),
        ("path_kind", "file"),
    ] {
        // 空串同理:访问器把空串当"没写",不该报.
        for v in [value, ""] {
            let r = lint(&schema_with_item("string", &format!(r#","{field}":"{v}""#)));
            assert!(
                !r.warnings
                    .iter()
                    .any(|w| w.contains(&format!("{field} = "))),
                "{field}=\"{v}\" 与缺省同义却被报:{:?}",
                r.warnings
            );
        }
    }
}

/// 分组里的配置项同样要查 —— "顶层报、放进 groups[].items 就换了个行为且一声不吭"
/// 是本文件里反复出现的那种漏法.
#[test]
fn lint_reports_unknown_enum_values_inside_groups_too() {
    let r = lint(
        r#"{"groups":[{"key":"g","label":"G","items":[
            {"key":"a","label":"A","type":"string","default":"","preset":"crad"}]}]}"#,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("preset = ") && w.contains("\"g\"") && w.contains("\"a\"")),
        "分组项要连分组一起定位:{:?}",
        r.warnings
    );
}

/// **分组自己**也能写 `preset` / `width`(与配置项共用同一批样式访问器),写错一样
/// 静默回退.这两行在实现里与配置项共用同一份定义,这里连着一起验 ——
/// 漏掉分组那一层是"同一份字段换个位置就没人查"的第三种形态.
#[test]
fn lint_reports_unknown_style_values_on_the_group_itself() {
    let r = lint(
        r#"{"groups":[{"key":"g","label":"G","preset":"crad","width":"aut","items":[
            {"key":"a","label":"A","type":"string","default":""}]}]}"#,
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    for field in ["preset", "width"] {
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains(&format!("{field} = ")) && w.contains("分组 \"g\"")),
            "分组自己的 {field} 写错没报:{:?}",
            r.warnings
        );
    }
    // 对照组:分组上的合法写法不该被误报 —— 两种都验:与缺省不同的值(`card` / `auto`),
    // 以及缺省值自己的写法(`none` / `fill`).后者在分组这一层没有任何别的测试盖到,
    // 而"缺省值的写法"正是最容易误报的那一列.
    for (preset, width) in [("card", "auto"), ("none", "fill")] {
        let ok = lint(&format!(
            r#"{{"groups":[{{"key":"g","label":"G","preset":"{preset}","width":"{width}","items":[
                {{"key":"a","label":"A","type":"string","default":""}}]}}]}}"#
        ));
        for field in ["preset", "width"] {
            assert!(
                !ok.warnings
                    .iter()
                    .any(|w| w.contains(&format!("{field} = "))),
                "分组上合法的 {field}=\"{preset}\"/\"{width}\" 被误报:{:?}",
                ok.warnings
            );
        }
    }
}

/// `theme` 落在浅色上时不吭声 —— 而且它是全项目唯一逐字符比较的字符串字段,
/// 所以 `"Dark"` / `"NIGHT"` 这两种"明明写对了"的写法同样要报(行为不变,只是说出来).
#[test]
fn lint_reports_unknown_theme_including_case_mismatch() {
    for bad in ["drak", "Dark", "NIGHT", " night"] {
        let r = lint(&format!(
            r#"{{"theme":"{bad}","configs":[{{"key":"a","label":"A","type":"boolean","default":true}}]}}"#
        ));
        assert!(r.errors.is_empty(), "{bad}: {:?}", r.errors);
        assert!(
            r.warnings.iter().any(|w| w.contains("theme = ")),
            "theme={bad:?} 会被当成浅色却没报:{:?}",
            r.warnings
        );
    }
    for good in ["light", "dark", "night"] {
        let r = lint(&format!(
            r#"{{"theme":"{good}","configs":[{{"key":"a","label":"A","type":"boolean","default":true}}]}}"#
        ));
        assert!(
            !r.warnings.iter().any(|w| w.contains("theme = ")),
            "合法 theme={good} 被误报:{:?}",
            r.warnings
        );
    }
}

/// `spacing_scale` 写错 → 间距回到缺省,界面上只是"松紧不对",看不出是配置写错了.
#[test]
fn lint_reports_unknown_spacing_scale() {
    let bad = lint(
        r#"{"spacing_scale":"lgg","configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    );
    assert!(
        bad.warnings.iter().any(|w| w.contains("spacing_scale = ")),
        "{:?}",
        bad.warnings
    );
    for good in ["xs", "sm", "md", "lg", "xl", "MD"] {
        let r = lint(&format!(
            r#"{{"spacing_scale":"{good}","configs":[{{"key":"a","label":"A","type":"boolean","default":true}}]}}"#
        ));
        assert!(
            !r.warnings.iter().any(|w| w.contains("spacing_scale = ")),
            "合法 spacing_scale={good} 被误报:{:?}",
            r.warnings
        );
    }
}

/// `output.reload_policy` 写错 → 什么都不监听,而 README 只说"未知字符串视作 none",
/// 作者读到的是"合法"而不是"你写错了".它与 `window.position` 一样只能在 raw 文本上扫
/// (自定义 `Deserialize` 把原文吃掉了),所以两种格式都要覆盖.
#[test]
fn lint_reports_unknown_reload_policy_in_both_formats() {
    let json = lint(
        r#"{"output":{"path":"out.json","reload_policy":"onchange"},
            "configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    );
    assert!(
        json.warnings.iter().any(|w| w.contains("reload_policy = ")),
        "{:?}",
        json.warnings
    );

    let toml_raw = r#"
[output]
path = "out.json"
reload_policy = "onchange"

[[configs]]
key = "a"
label = "A"
type = "boolean"
default = true
"#;
    let toml_report = lint_schema(toml_raw, Path::new("s.toml"), Lang::Zh);
    assert!(
        toml_report
            .warnings
            .iter()
            .any(|w| w.contains("reload_policy = ")),
        "TOML 同样要报:{:?}",
        toml_report.warnings
    );

    for good in ["none", "on_change"] {
        let r = lint(&format!(
            r#"{{"output":{{"path":"out.json","reload_policy":"{good}"}},
                "configs":[{{"key":"a","label":"A","type":"boolean","default":true}}]}}"#
        ));
        assert!(
            !r.warnings.iter().any(|w| w.contains("reload_policy = ")),
            "合法 reload_policy={good} 被误报:{:?}",
            r.warnings
        );
    }
    // 没写这个字段时不该报.
    let absent = lint(
        r#"{"output":{"path":"out.json"},
            "configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    );
    assert!(
        !absent
            .warnings
            .iter()
            .any(|w| w.contains("reload_policy = ")),
        "{:?}",
        absent.warnings
    );
}

/// `examples/` 下的每份 schema 都必须零告警通过 `validate`.
///
/// 这是覆盖面最广的一条:示例文件用到了全部 11 种字段类型和几乎所有修饰字段,
/// 是别人照着抄的模板.任何一处「只对某类型生效的字段写错类型」都会在这里炸出来
/// —— 而这类问题在 GUI 里完全看不出来(比如 alpha 写在 boolean 上,界面照常渲染,
/// 只是那个 alpha 永远不生效).
///
/// 遍历目录而不是写死清单:新增示例文件会自动纳入,不会漏.
#[test]
fn every_example_schema_passes_validate_cleanly() {
    let mut checked = 0;
    for path in example_schema_paths() {
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("读取 {} 失败:{e}", path.display()));
        let r = lint_schema(&raw, &path, Lang::Zh);
        let name = path.display();
        assert!(r.errors.is_empty(), "{name} 有 error:{:?}", r.errors);
        assert!(r.warnings.is_empty(), "{name} 有 warning:{:?}", r.warnings);
        checked += 1;
    }
    assert!(checked >= 5, "只检查到 {checked} 份示例,目录遍历可能失效了");
}

/// 示例里的 action 按钮不能把 `background` 设成浅色主题的面板色.
///
/// egui 0.35 浅色主题 `Visuals::light()` 里 `panel_fill` 是 `gray(248)`,而
/// `widgets.inactive.bg_stroke` 是空 stroke —— 浅色主题下的按钮**没有描边**.
/// 两者相乘的结果:`background` 取面板色时按钮整个融进背景,只剩一行灰字浮在那里,
/// 点得到但看不出是个按钮.
///
/// `actions-gallery` 的「重置为默认」就这么隐形过,而它的描述还写着「灰底轻量按钮」
/// —— 描述与渲染对不上.示例是别人照着抄的模板,这种「照抄就得到隐形按钮」的取值
/// 必须在这一层拦住(GUI 里不报错、`validate` 也查不出,只能靠这条).
#[test]
fn example_action_backgrounds_are_not_panel_colored() {
    // egui Visuals::light().panel_fill == Color32::from_gray(248).
    const PANEL: [u8; 3] = [248, 248, 248];
    let mut checked = 0;
    for path in example_schema_paths() {
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("读取 {} 失败:{e}", path.display()));
        // 走真实的解析路径:拿到的是运行时会渲染的那份 action,而不是原始文本.
        let (schema, _) = configen::schema::parse_schema_with_warnings(&raw, Some(&path));
        for item in schema.all_items() {
            for action in item.actions.as_deref().unwrap_or_default() {
                let Some(raw_bg) = action.background.as_deref() else {
                    continue;
                };
                let Some(rgba) = configen::schema::format::parse_color_rgba(raw_bg) else {
                    continue;
                };
                assert_ne!(
                    rgba[..3],
                    PANEL,
                    "{} 的配置项 {:?} 上按钮 {:?} 的 background = {raw_bg:?} 正是浅色主题的面板色,\
                     按钮没有描边 → 完全隐形.换一个能看出边界的灰(如 #F0F0F0)",
                    path.display(),
                    item.key,
                    action.label
                );
                checked += 1;
            }
        }
    }
    assert!(
        checked >= 5,
        "只检查到 {checked} 个带 background 的按钮,示例里本应更多 —— 解析路径可能失效了"
    );
}

/// `examples/` 下所有 schema 文件(不含 manifest),按路径排序.
///
/// 遍历目录而不是写死清单:新增示例文件会自动纳入,不会漏.
fn example_schema_paths() -> Vec<std::path::PathBuf> {
    let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir("examples")
        .expect("examples/ 目录必须存在")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            // manifest 不是 schema;只挑 schema* 开头的文件.
            p.extension().is_some_and(|e| e == "toml" || e == "json") && name.starts_with("schema")
        })
        .collect();
    paths.sort();
    paths
}

// ---------------------------------------------------------------------------
// 类型门控表的完整性
// ---------------------------------------------------------------------------

/// **对每一种 `type` 都生效**的 `ConfigItem` 键.
///
/// 它们不在 `TYPE_GATED_FIELDS` 里,因为它们由 `render_item_enabled` 在**类型分发之前**
/// 统一处理(`tooltip` / `disabled` / `preset` / `padding` / `accent` / label 装饰…),
/// 或者由 `render_item_body` 的公共外层处理 —— 与 `type` 是什么无关.
///
/// **这张表是给守卫用的,不是文档**:它的唯一作用是让「新加了一个 ConfigItem 字段」
/// 这件事**必须被分类一次**.不分类的话测试会红,而红了之后人只有两条路可走 ——
/// 要么承认它该进 `TYPE_GATED_FIELDS`(只对某些类型生效),要么承认它对所有类型生效
/// 并写在这里.两条路都要动脑,而这正是缺的那一步:
///
/// 实测漏过两次.第一次是 `bool_widget` 落地时忘了进门控表;第二次是 `min` / `max` /
/// `step` / `multiline_rows` / `text_width` / `placeholder` 六个字段从来没进过表 ——
/// 作者给 `{"type":"string","min":1,"max":9}` 写上限,`validate` 一个字都不说,
/// 而那个输入框一个字符都不拦.
/// 这类漏法没有任何机制会报出来,清单本身也不该由人记着去补.
const UNIVERSAL_ITEM_FIELDS: &[&str] = &[
    "accent",
    "accent_position",
    "accent_width",
    "actions",
    "actions_align",
    "align",
    "background",
    "border_color",
    "border_width",
    "color",
    "default",
    "description",
    "description_color",
    "description_size",
    "disabled",
    "disabled_tooltip",
    "divider",
    "divider_color",
    "divider_style",
    "divider_width",
    "emphasis",
    "group",
    "hidden",
    "hover_background",
    "hover_border_color",
    "key",
    "label",
    "margin",
    "multiline_label",
    "padding",
    "pattern",
    "prefix",
    "prefix_color",
    "prefix_size",
    "preset",
    "radius",
    "show_when",
    "size",
    "suffix",
    "suffix_color",
    "suffix_size",
    "tooltip",
    "type",
    "width",
];

/// 每个 `ConfigItem` 键都必须被分类:要么「只对某些 type 生效」(门控表),要么
/// 「对所有 type 都生效」(上面那张表).两处都不在 = 有人加了字段没做这个决定.
#[test]
fn every_config_item_key_is_classified_as_gated_or_universal() {
    let all: Vec<String> = configen::schema::config_item_keys().into_iter().collect();
    assert!(
        all.len() > 40,
        "只拿到 {} 个键 —— 字段集合取不到了,这条守卫已经失效",
        all.len()
    );
    let gated = configen::cli::type_gated_field_names();
    assert!(!gated.is_empty(), "门控表是空的,守卫已失效");
    assert!(
        !UNIVERSAL_ITEM_FIELDS.is_empty(),
        "通用清单是空的,守卫已失效"
    );

    for k in &all {
        let in_gated = gated.contains(&k.as_str());
        let in_universal = UNIVERSAL_ITEM_FIELDS.contains(&k.as_str());
        assert!(
            in_gated ^ in_universal,
            "`{k}` {} —— 每个字段必须恰好属于一类:只对某些 type 生效(进 \
             `TYPE_GATED_FIELDS`),或对所有 type 都生效(进 `UNIVERSAL_ITEM_FIELDS`).\
             两处都不在说明加字段时没做这个决定;两处都在说明表写重了.",
            match (in_gated, in_universal) {
                (false, false) => "两处都不在",
                (true, true) => "两处都在",
                _ => unreachable!(),
            }
        );
    }
    // 反向:表里不能有 ConfigItem 已经没有的键(改名 / 删字段留下的化石).
    for k in gated.iter().chain(UNIVERSAL_ITEM_FIELDS.iter()) {
        assert!(
            all.iter().any(|a| a == k),
            "`{k}` 写在分类表里,但 `ConfigItem` 已经没有这个键了 —— 表没跟着改"
        );
    }
}

/// 新补进门控表的六个字段:写在不适用的类型上必须报出来.
///
/// 每一条都是「作者写了,以为生效了,实际渲染路径根本不读」.修之前 `validate`
/// 对这六种写法一个字都不说.
#[test]
fn lint_reports_the_newly_gated_fields_on_wrong_types() {
    // (字段片段, 不生效的 type)
    let cases: &[(&str, &[&str])] = &[
        (r#""min":1"#, &["string", "boolean", "string_enum", "date"]),
        (r#""max":9"#, &["string", "boolean", "multi_enum", "date"]),
        (r#""step":2"#, &["string", "boolean", "color", "date"]),
        (
            r#""multiline_rows":3"#,
            &["boolean", "integer", "path", "date"],
        ),
        (
            r#""text_width":100.0"#,
            &["boolean", "integer", "number", "date", "string_enum"],
        ),
        (
            r#""placeholder":"提示""#,
            &["boolean", "integer", "number", "color", "date"],
        ),
    ];
    for (fragment, wrong_types) in cases {
        let field = fragment
            .trim_start_matches('"')
            .split('"')
            .next()
            .expect("片段以引号开头");
        for ty in *wrong_types {
            let r = lint(&schema_with_item(ty, &format!(",{fragment}")));
            assert!(r.errors.is_empty(), "{field} on {ty}: {:?}", r.errors);
            assert!(
                r.warnings
                    .iter()
                    .any(|w| w.contains(&format!("写了 {field}"))),
                "{field} 写在 {ty} 上等于没写,却没人说:{:?}",
                r.warnings
            );
        }
    }
}

/// 对照组:同一个字段写在**它真正生效**的类型上不能报.
///
/// 判据取自渲染路径里实际读它的那几处(见 `TYPE_GATED_FIELDS` 每一条上面的注释),
/// 所以 `text_width` 在 `color` / `combo` 上合法这件事也在里面 —— README 的
/// `text_width` 小表只列了四个类型,少列了这两个,不能照着它写门控.
#[test]
fn lint_is_silent_for_gated_fields_on_their_own_types() {
    let cases: &[(&str, &[&str])] = &[
        (r#""min":1,"max":9,"step":1"#, &["number", "integer"]),
        (r#""multiline_rows":3"#, &["string"]),
        (
            r#""text_width":100.0"#,
            &[
                "string",
                "color",
                "path",
                "string_list",
                "combo",
                "key_value",
            ],
        ),
        (
            r#""placeholder":"提示""#,
            &["string", "path", "string_list", "combo", "key_value"],
        ),
    ];
    for (fragment, good_types) in cases {
        for ty in *good_types {
            let r = lint(&schema_with_item(ty, &format!(",{fragment}")));
            assert!(
                !r.warnings.iter().any(|w| w.contains("写了 ")),
                "{fragment} 在 {ty} 上本来就生效,被误报:{:?}",
                r.warnings
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 颜色检查
// ---------------------------------------------------------------------------

/// 名字里带 `color` 的 `ConfigItem` 键都得进 `COLOR_FIELDS`,否则就是个静默的死字段.
///
/// 判据是键名自己,不是抄一份清单 —— 抄的那份一定会漏.已知的两处漏网写在这里:
/// `accent` / `background` / `hover_background` 同样是颜色但名字里没有 `color`,
/// 这条守卫看不见它们,加新字段时还得靠人.
#[test]
fn every_color_named_item_key_is_in_the_color_table() {
    let all = configen::schema::config_item_keys();
    let registered = configen::cli::color_field_names();
    assert!(!registered.is_empty(), "颜色表是空的,守卫已失效");

    let color_named: Vec<String> = all
        .iter()
        .filter(|k| k.contains("color"))
        .cloned()
        .collect();
    assert!(
        color_named.len() >= 6,
        "只筛出 {} 个带 color 的键 —— 筛法失效了",
        color_named.len()
    );

    for k in &color_named {
        assert!(
            registered.contains(&k.as_str()),
            "`{k}` 是个颜色字段,却没进 `COLOR_FIELDS` —— \
             `validate` 不会看它一眼(写 `#GGGGGG` 也当没事)"
        );
    }
    // 反向:表里不能有 `ConfigItem` 没有的字段(改名 / 删字段留下的化石).
    for k in &registered {
        assert!(
            all.iter().any(|a| a == k),
            "`{k}` 写在颜色表里,但 `ConfigItem` 没有这个键"
        );
    }
}

/// 解析不了的颜色必须点名.修之前 `validate` 对这三个值一个字都不说.
#[test]
fn lint_flags_colors_it_cannot_parse() {
    for bad in ["#GGGGGG", "notacolor", "#12345", "rgb(1,2)"] {
        let r = lint(&schema_with_item("string", &format!(r#","color":"{bad}""#)));
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains(&format!(r#"color = "{bad}""#)) && w.contains("不是合法颜色")),
            "{bad} 解析不了,却没被点名:{:?}",
            r.warnings
        );
    }
}

/// 按浅色挑的文字色,在深色主题下面板上一片糊 —— 这是本轮修的原始 bug.
///
/// `manifest` 顶层的 `theme` 会覆盖 schema 自己的 `theme`,所以作者钉死浅色也没用.
#[test]
fn lint_flags_text_color_that_disappears_on_the_other_theme() {
    // `#222222` / `#333333` 正是随仓库发的示例里原来写死的值(实测 1.1:1 / 1.4:1).
    for dark_text in ["#222222", "#333333"] {
        let r = lint(&schema_with_item(
            "string",
            &format!(r#","color":"{dark_text}""#),
        ));
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains("深色主题下几乎看不见") && w.contains(dark_text)),
            "{dark_text} 在深色面板上看不见,却没被点名:{:?}",
            r.warnings
        );
    }

    // 同一处,`font.default_color` 走的是另一个入口(workspace 级默认色).
    let r = lint_toml("[font]\ndefault_color = \"#333333\"\nconfigs = []\n");
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("font 的") && w.contains("深色主题下几乎看不见")),
        "font.default_color 没走颜色检查:{:?}",
        r.warnings
    );
}

/// 对照组:两个主题下都读得清的文字色不能报 —— 包括深色面板上的浅字.
///
/// 少了这条,一条「永远报」的检查看起来也是绿的.
#[test]
fn lint_is_silent_for_text_colors_that_work_on_both_themes() {
    // 实测:#4A7FB5 对浅色面板 3.96:1,对深色面板 4.10:1;#7A7A7A 是 4.04:1 / 4.01:1.
    // `#000000` / `#FFFFFF` 不在名单里 —— 它们各自只在一边读得清,另一边是 1.1~1.2:1.
    for good in ["#4A7FB5", "#7A7A7A"] {
        let r = lint(&schema_with_item(
            "string",
            &format!(r#","color":"{good}""#),
        ));
        assert!(
            !r.warnings.iter().any(|w| w.contains("主题下几乎看不见")),
            "{good} 两个主题下都读得清,被误报:{:?}",
            r.warnings
        );
    }
    let r = lint_toml("[font]\ndefault_color = \"#7A7A7A\"\nconfigs = []\n");
    assert!(
        !r.warnings.iter().any(|w| w.contains("主题下几乎看不见")),
        "font.default_color 的对照组被误报:{:?}",
        r.warnings
    );
}

/// 装饰色(线 / 色条 / 背景)**只有**跟面板一模一样时才报.
///
/// `divider_color = "#E0E0E0"` 配浅色面板正是画细分隔线的手法,报它就是假警告 ——
/// 示例里 divider 一组全是这种低对比配色.判据因此分成两档(见 `COLOR_FIELDS` 的注释).
#[test]
fn lint_only_flags_decoration_colors_identical_to_the_panel() {
    // 一模一样 → 报(色条等于没画).
    for (field, same_as) in [
        ("accent", "#F8F8F8"),        // 浅色面板底色
        ("divider_color", "#1B1B1B"), // 深色面板底色
    ] {
        let r = lint(&schema_with_item(
            "string",
            &format!(r#","{field}":"{same_as}""#),
        ));
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains(field) && w.contains("一模一样")),
            "{field} = {same_as} 跟面板同色,等于没画,却没被点名:{:?}",
            r.warnings
        );
    }

    // 低对比但看得见 → 不报.
    for (field, subtle) in [
        ("divider_color", "#E0E0E0"),
        ("border_color", "#DDDDDD"),
        ("background", "#FFFFFF"),
        ("hover_background", "#FFF4E0"),
        ("accent", "#E69500"),
    ] {
        let r = lint(&schema_with_item(
            "string",
            &format!(r#","{field}":"{subtle}""#),
        ));
        assert!(
            !r.warnings
                .iter()
                .any(|w| w.contains(field) && (w.contains("一模一样") || w.contains("几乎看不见"))),
            "{field} = {subtle} 是正常的低对比装饰,被误报:{:?}",
            r.warnings
        );
    }
}

/// 文字**画在自己那块 `background` 上**时,对比度就得跟那块底算,不是跟面板算.
///
/// 修之前:`background = "#1E1E2E"` + `color = "#CDD6F4"`(深色卡片配浅字,实测
/// 12:1,清清楚楚)在浅色主题下会被报成"与面板底色 #F8F8F8 的对比度只有 1.4:1"
/// —— 作者照着提示把字改暗,卡片上的字才是真的看不见了.
///
/// 这条同时钉住两边:误报必须消失,而**真的撞色**(文字和它自己的底同色)必须还在.
#[test]
fn lint_measures_text_against_its_own_background_when_there_is_one() {
    // 反例:深色卡片 + 浅字,两个主题下都该一声不吭.
    let ok = lint(&schema_with_item(
        "string",
        r##","color":"#CDD6F4","description_color":"#CDD6F4","background":"#1E1E2E""##,
    ));
    assert!(
        !ok.warnings
            .iter()
            .any(|w| w.contains("color") && w.contains("几乎看不见")),
        "深色卡片上的浅字被按面板底色误报了:{:?}",
        ok.warnings
    );

    // 正例:文字和它自己的底同色 → 必须点名,而且要指出是 background 而不是面板.
    let bad = lint(&schema_with_item(
        "string",
        r##","color":"#1E1E2E","background":"#1E1E2E""##,
    ));
    assert!(
        bad.warnings.iter().any(|w| w.contains("color")
            && w.contains("几乎看不见")
            && w.contains("background #1E1E2E")),
        "文字撞上自己的底色却没被点名:{:?}",
        bad.warnings
    );
}

/// 半透明的 `background` 退回按面板算 —— 算不准就别报.
///
/// `#RRGGBBAA` 的半透明底最终是什么颜色取决于它叠在什么上,拿那个值本身当底算出来
/// 的对比度是错的.宁可漏报也不能凭一个错的数报假警告.
#[test]
fn lint_falls_back_to_the_panel_for_a_translucent_background() {
    let r = lint(&schema_with_item(
        "string",
        r##","color":"#CDD6F4","background":"#1E1E2E80""##,
    ));
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("color") && w.contains("面板底色")),
        "半透明底本该退回旧的按面板算,却没报:{:?}",
        r.warnings
    );
}

/// 按钮 / 遮罩层上的"字与自己的底同色"要点名 —— 判据只有这一条,不按 3:1.
///
/// 上面那张颜色表是**逐字段**查的,字段之间的搭配它看不见:`background` 和 `color`
/// 各自跟面板都不同色,于是两个都放行,而按钮上的字实际是画在那个 `background` 上的.
///
/// 力度卡得比 `ConfigItem` 那边轻:按钮配色自由度最高,`background = "#E69500"`
/// 配白字是常见样式(对橙底 2.2:1),拿 3:1 去量会满屏假警告.只有"同一个颜色画在
/// 同一个颜色上"才是零误报空间的那一档 —— 下面两个对照组就是钉这个分寸的.
#[test]
fn lint_flags_action_text_that_equals_its_own_background() {
    // 撞色 → 报.三种来源各来一条:DSL 的按钮 / DSL 的 blocking 遮罩 / 旧写法按钮.
    let cases = [
        (
            "DSL 按钮",
            "background = \"#E69500\"\ncolor = \"#E69500\"\n",
            "color",
        ),
        (
            "blocking 遮罩",
            "[actions.sync.blocking]\nbackground = \"#1E1E2E\"\ncolor = \"#1E1E2E\"\n",
            "blocking.color",
        ),
    ];
    for (name, extra, field) in cases {
        let r = lint_toml(&format!(
            "[[configs]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"string\"\ndefault = \"\"\n\n\
             [actions.sync]\ntrigger = \"save\"\n{extra}"
        ));
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains(field) && w.contains("完全同色")),
            "{name}上文字与自己的底同色却没被点名:{:?}",
            r.warnings
        );
    }

    // 对照组一:低对比但真实存在的按钮配色(橙底白字 2.2:1)→ 不报.
    let ok = lint_toml(
        "[[configs]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"string\"\ndefault = \"\"\n\n\
         [actions.sync]\ntrigger = \"save\"\nbackground = \"#E69500\"\ncolor = \"#FFFFFF\"\n",
    );
    assert!(
        !ok.warnings.iter().any(|w| w.contains("完全同色")),
        "橙底白字这种正常按钮配色被误报:{:?}",
        ok.warnings
    );

    // 对照组二:半透明的底.它最终是什么颜色取决于叠在什么上,不该拿它的 RGB 当底
    // —— 文字色碰巧跟它同 RGB 时也不报(算不准就不报).
    let alpha = lint_toml(
        "[[configs]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"string\"\ndefault = \"\"\n\n\
         [actions.sync]\ntrigger = \"save\"\nbackground = \"#E6950000\"\ncolor = \"#E69500\"\n",
    );
    assert!(
        !alpha.warnings.iter().any(|w| w.contains("完全同色")),
        "半透明的底被当成实心颜色比了:{:?}",
        alpha.warnings
    );
}

/// preset 自带的背景也算一种"文字的底",而且告警要**指着它**说话.
///
/// `preset = "accented"` 会带一块硬编码的浅橙底 `#FFFAEC`,而它不在字段级的
/// `background` 里 —— 只看后者时,告警会指着面板说「与面板底色 #F8F8F8 的对比度
/// 只有 1.0:1」.结论碰巧对,理由完全错:作者按提示去改面板,卡片上的字一点没动.
#[test]
fn lint_measures_text_against_a_preset_supplied_background() {
    let r = lint(&schema_with_item(
        "boolean",
        r##","preset":"accented","color":"#FFFAEC""##,
    ));
    assert!(
        r.warnings.iter().any(|w| w.contains("color")
            && w.contains(r#"preset "accented""#)
            && w.contains("#FFFAEC")),
        "preset 自带的背景没被当成文字的底:{:?}",
        r.warnings
    );

    // 对照组:卡片上写深色字 —— 对 `#FFFAEC` 是 15:1,不该报.
    let ok = lint(&schema_with_item(
        "boolean",
        r##","preset":"accented","color":"#1B1B1B""##,
    ));
    assert!(
        !ok.warnings
            .iter()
            .any(|w| w.contains("color") && w.contains("几乎看不见")),
        "浅橙卡片上的深色字被误报:{:?}",
        ok.warnings
    );
}

/// 告警里那句 `配置项 "foo"` 要带上行号 —— 作者拿到它就不用自己 grep 了.
///
/// 长 schema 里 `foo` 可能在几百行之外;而它躺在某个分组的 `items` 底下时更麻烦,
/// 得先知道是哪个分组.`toml_edit` 的每个值都带字节 span,行号是现成的.
#[test]
fn lint_warnings_carry_the_line_number_of_the_item() {
    let r = lint_toml(
        "theme = \"light\"\n\n[[configs]]\nkey = \"alpha\"\nlabel = \"A\"\ntype = \"string\"\n\
         default = \"\"\n\n[[configs]]\nkey = \"beta\"\nlabel = \"B\"\ntype = \"string\"\n\
         default = \"\"\ncolor = \"notacolor\"\n",
    );
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains(r#"配置项 "beta"(第 10 行)"#)),
        "告警没带上配置项的行号(应为第 10 行):{:?}",
        r.warnings
    );

    // 行内表写法(`items = [{ key = ... }]`)也要 —— 那里 `key` 藏在一个 `Value`
    // 里而不是 `Item`,遍历时最容易漏掉这一支.
    let inline = lint_toml(
        "[[groups]]\nkey = \"grp\"\nlabel = \"G\"\nitems = [\n  \
         { key = \"gamma\", label = \"C\", type = \"string\", default = \"\", color = \"nope\" },\n]\n",
    );
    assert!(
        inline
            .warnings
            .iter()
            .any(|w| w.contains(r#"配置项 "gamma"(第 5 行)"#)),
        "行内表里的配置项没带上行号:{:?}",
        inline.warnings
    );

    // JSON 没有 span —— 退回不带行号,而不是报错或给个假行号.
    let json = lint(
        r#"{"configs":[{"key":"x","label":"X","type":"string","default":"","color":"nope"}]}"#,
    );
    assert!(
        json.warnings
            .iter()
            .any(|w| w.contains(r#"配置项 "x" 的"#) && w.contains("不是合法颜色")),
        "JSON 该退回不带行号的原样输出:{:?}",
        json.warnings
    );
}

/// **分组**自己那三个颜色字段写错也要报出来.
///
/// 对外承诺的是「所有颜色字段都查」,而 `[[groups]]` 的 `background` / `border_color` /
/// `accent` 是**容器级**的:写错的话整个组的边框、底色、色条一起静默消失
/// (`merge_group` 里解析失败即 `None`,那一段就不画),作者以为生效了.
///
/// 漏掉的原因是上面那张 `COLOR_FIELDS` 表的签名收 `&ConfigItem` —— group 套不进去,
/// 于是它一直不在射程内.实测过:同一串 `notacolor` 写在 item 上会报、写在 group 上
/// 一声不吭.
#[test]
fn lint_reports_bad_group_colors() {
    let r = lint_toml(
        "[[groups]]\nkey = \"g\"\nlabel = \"G\"\nbackground = \"notacolor\"\n\
         border_color = \"#12345\"\naccent = \"#GGGGGG\"\nitems = [\n  \
         { key = \"a\", label = \"A\", type = \"string\", default = \"\" },\n]\n",
    );
    for field in ["background", "border_color", "accent"] {
        assert!(
            r.warnings.iter().any(|w| w.contains(r#"分组 "g""#)
                && w.contains(field)
                && w.contains("不是合法颜色")),
            "分组上的坏 {field} 没被报出来:{:?}",
            r.warnings
        );
    }
}

/// 查不到行号的 key **不许**编一个出来.///
/// 一条挂着不存在行号的告警比没有行号更糟 —— 作者会照着它翻到一行无关的内容,
/// 然后开始怀疑整个校验器.
#[test]
fn lint_never_invents_a_line_number_it_does_not_have() {
    // `show_when` 指向不存在的 key:那句话里的 key 本来就不在文件里,没有行号可言.
    // (`show_when` 是 inline table 而不是一个字符串 —— 写成 `"nope == true"` 会
    // **解析失败**,整份 report 只剩一条"解析失败"错误,这条测试就成了空转的.)
    let r = lint_toml(
        "[[configs]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"boolean\"\ndefault = false\n\
         show_when = { key = \"nope\", equals = true }\n",
    );
    let hit: Vec<&String> = r
        .warnings
        .iter()
        .filter(|w| w.contains("show_when") && w.contains("不存在的 key"))
        .collect();
    assert!(
        !hit.is_empty(),
        "这条用例该报出 show_when 指向不存在的 key:{:?}",
        r.warnings
    );
    let ghost: Vec<&String> = r
        .warnings
        .iter()
        // 判据要**贴着**那个 key:同一条消息里 `配置项 "a"(第 2 行)` 是 `a` 的行号
        // 而 `a` 确实在文件里 —— 只查"含 nope 又含 行)"会把这条正常告警算进来.
        .filter(|w| w.contains("\"nope\"(第"))
        .collect();
    assert!(
        ghost.is_empty(),
        "给一个文件里不存在的 key 编了行号:{ghost:?}"
    );
}

/// 告警按**文件里的顺序**排,不是按检查的执行顺序.
///
/// 检查是一件件跑的:clamp 那条在 `all_items_with_scope` 循环里,颜色那条在整条
/// 循环**之后** —— 于是文件里靠前的一项的颜色问题会排在靠后一项的 clamp 问题**后面**,
/// 作者得在文件里来回跳.
#[test]
fn lint_warnings_are_sorted_by_position_in_the_file() {
    fn line_of(msg: &str) -> Option<usize> {
        let at = msg.find("(第 ")?;
        let rest = &msg[at + "(第 ".len()..];
        rest[..rest.find(' ')?].parse().ok()
    }

    // 故意让执行顺序与文件顺序**相反**:`a_first` 的颜色问题最后才跑到,
    // `z_last` 的 clamp 问题在循环里就先报了.
    let r = lint_toml(
        "[[configs]]\nkey = \"a_first\"\nlabel = \"A\"\ntype = \"string\"\ndefault = \"\"\n\
         color = \"nope\"\n\n[[configs]]\nkey = \"z_last\"\nlabel = \"Z\"\ntype = \"number\"\n\
         default = 999\nmin = 0\nmax = 10\n",
    );
    let lines: Vec<usize> = r.warnings.iter().filter_map(|w| line_of(w)).collect();
    assert!(
        lines.len() >= 2,
        "这个用例该产出至少两条带行号的告警:{:?}",
        r.warnings
    );
    assert!(
        lines.windows(2).all(|w| w[0] <= w[1]),
        "告警没按文件里的位置排:{lines:?}(期望 2 -> 9,原顺序是 9 -> 2)"
    );

    // 没有行号的排在最后,不插到中间去 —— 那些说不清在哪.
    //
    // 顶层未知键那条检查**跑在最前面**(它一上来就报),而它没有 `配置项 "X"` 前缀
    // 也就没有行号 —— 排序后它该被挪到末尾,而不是留在开头.
    // 它现在报 error,所以这条钉的是 `errors` 那一列;两个通道共用 `sort_by_line`,
    // 哪一列都不能把说不清位置的条目插到中间.
    let mixed = lint_toml(
        "ghost_top = 1\n[[configs]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"string\"\n\
         default = \"\"\ncolor = \"nope\"\n",
    );
    assert!(
        mixed.errors.iter().any(|w| w.contains("ghost_top")),
        "顶层未知键那条没报:{:?}",
        mixed.errors
    );
    let tail = mixed.errors.last().expect("该报错");
    assert!(
        line_of(tail).is_none(),
        "说不清位置的那条没排在最后:{:?}",
        mixed.errors
    );
    // 另一列不受影响:颜色值写错仍是 warning,照旧带行号正常排.
    assert!(
        mixed.warnings.iter().any(|w| w.contains("color")),
        "颜色那条被这次改动带走了:{:?}",
        mixed.warnings
    );
}

/// 按钮上的颜色也要查 —— 新写法 `[actions.x]` 与旧写法 `[[configs.actions]]` 各查各的.
///
/// 两条来源是两份独立的数据(`schema.actions` 那本注册表要等 `build_action_book`
/// 才和字段上的旧按钮合并,而它会把整本书 `take()` 走),所以只覆盖一边是不够的.
#[test]
fn lint_checks_colors_on_both_action_syntaxes() {
    // 新写法:`[actions.<name>]`,名字取 map key(spec.name 此刻还是空的).
    let dsl = lint_toml(
        r##"
[[configs]]
key = "a"
label = "A"
type = "string"
default = ""

[actions.run]
trigger = "save"
background = "#GGGGGG"
color = "#F8F8F8"
"##,
    );
    assert!(
        dsl.warnings
            .iter()
            .any(|w| w.contains("action \"run\" 的 ") && w.contains("background")),
        "DSL 写法按钮的坏颜色没被点名:{:?}",
        dsl.warnings
    );
    assert!(
        dsl.warnings
            .iter()
            .any(|w| w.contains("action \"run\" 的 ") && w.contains("color")),
        "DSL 写法按钮的隐形文字色没被点名:{:?}",
        dsl.warnings
    );

    // 旧写法:`[[configs.actions]]`,名字取 label.
    // `commands` 在这个写法里是**必需字段**(缺了整份文件直接解析失败)—— 别省.
    let legacy = lint_toml(
        r##"
[[configs]]
key = "a"
label = "A"
type = "boolean"
default = true

[[configs.actions]]
label = "重置"
background = "#F8F8F8"

[[configs.actions.commands]]
command = "true"
shell = true
"##,
    );
    assert!(
        legacy.errors.is_empty(),
        "旧写法示例本身没解析成功,测的就不是颜色检查了:{:?}",
        legacy.errors
    );
    assert!(
        legacy
            .warnings
            .iter()
            .any(|w| w.contains("按钮 \"重置\" 的 ") && w.contains("一模一样")),
        "旧写法按钮的 background 与面板同色(按钮会隐形)却没被点名:{:?}",
        legacy.warnings
    );
}

/// `show_when` 指向一个 schema 里不存在的 key —— 那条子句永远不成立,**字段永远不显示**.
///
/// 运行时把"取不到值"当成 JSON `null` 去比(`show_when.rs` 里那句
/// `unwrap_or_else(|| c.equals.is_null())`),`equals = true` 于是恒为 false.
/// 在此之前 `validate` 一个字都不说:作者拼错一个 key,界面上就凭空少一个字段,
/// 没有任何地方能告诉他为什么.
#[test]
fn lint_flags_show_when_pointing_at_a_missing_key() {
    let r = lint(&format!(
        r#"{{"configs":[{},{}]}}"#,
        r#"{"key":"a","label":"A","type":"boolean","default":false}"#,
        r#"{"key":"b","label":"B","type":"string","default":"x","show_when":{"key":"nope","equals":true}}"#,
    ));
    assert!(
        r.warnings.iter().any(|w| w.contains("配置项 \"b\"")
            && w.contains("\"nope\"")
            && w.contains("永远不显示")),
        "拼错的 show_when key 没被点名:{:?}",
        r.warnings
    );

    // 复合形态(all / any)里的子句同样要查,而且**同一个错 key 只报一次** ——
    // `all` 里写两遍 `typo1` 是常见的复制粘贴,报两遍只是噪音.
    let r = lint(&format!(
        r#"{{"configs":[{},{}]}}"#,
        r#"{"key":"a","label":"A","type":"boolean","default":false}"#,
        r#"{"key":"b","label":"B","type":"string","default":"x",
            "show_when":{"all":[{"key":"a","equals":true},{"key":"typo1","equals":1},{"key":"typo1","equals":2}]}}"#,
    ));
    assert_eq!(
        r.warnings.iter().filter(|w| w.contains("typo1")).count(),
        1,
        "同一个错 key 报了多次:{:?}",
        r.warnings
    );

    // 分组也有自己的 `show_when`,后果是整组消失.
    let r = lint(
        r#"{"configs":[],"groups":[{"key":"g","label":"G",
             "show_when":{"any":[{"key":"oops","equals":1}]},
             "items":[{"key":"a","label":"A","type":"string","default":"x"}]}]}"#,
    );
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("分组 \"g\"") && w.contains("整个分组将永远不显示")),
        "分组 show_when 的错 key 没被点名:{:?}",
        r.warnings
    );
}

/// 对照组:引用**真实存在**的 key 不能报 —— 少了这条,一条"永远报"的检查也是绿的.
#[test]
fn lint_is_silent_for_show_when_that_resolves() {
    let r = lint(&format!(
        r#"{{"configs":[{},{}]}}"#,
        r#"{"key":"a","label":"A","type":"boolean","default":false}"#,
        r#"{"key":"b","label":"B","type":"string","default":"x","show_when":{"key":"a","equals":true}}"#,
    ));
    assert!(
        !r.warnings.iter().any(|w| w.contains("不存在的 key")),
        "合法引用被误报:{:?}",
        r.warnings
    );
}

/// 动作上的 `when` 有两处,漏一处就只剩"命令少跑了一条"而没人说得清为什么.
///
/// DSL 里 `policy` 是 `#[serde(flatten)]` 进来的 —— 用户写的是 `[actions.x.when]`
/// 与 `[[actions.x.commands]]` 的 `when`,不是 `[actions.x.policy.when]`.
#[test]
fn lint_flags_action_when_pointing_at_a_missing_key() {
    let with_action = |extra: &str| {
        lint(&format!(
            r#"{{"configs":[{{"key":"a","label":"A","type":"string","default":"x"}}],
                 "actions":{{"run":{{"trigger":"click","item":"a","label":"运行","commands":[{{"command":"echo"}}]{extra}}}}}}}"#
        ))
    };

    let r = with_action(r#","when":{"state":{"key":"nope","equals":true}}"#);
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("action \"run\"") && w.contains("整批命令永远不会执行")),
        "整批 when 的错 key 没被点名:{:?}",
        r.warnings
    );

    // 第二条命令上的 when 错 —— 用户看到的是"点了按钮只跑了一条",无从归因.
    let r = lint(
        r#"{"configs":[{"key":"a","label":"A","type":"string","default":"x"}],
            "actions":{"run":{"trigger":"click","item":"a","label":"运行","commands":[
              {"command":"echo","when":{"state":{"key":"a","equals":"y"}}},
              {"command":"ls","when":{"state":{"key":"badkey","equals":"y"}}}]}}}"#,
    );
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("第 2 条命令") && w.contains("\"badkey\"")),
        "命令级 when 的错 key 没被点名:{:?}",
        r.warnings
    );
    // 第 1 条是合法引用,不该跟着一起报.
    assert!(
        !r.warnings.iter().any(|w| w.contains("第 1 条命令")),
        "合法的第 1 条被误报:{:?}",
        r.warnings
    );
}

/// 顶层**表段内部**的键名拼错,此前谁都不说话 —— `unknown_top_level_keys` 的文档
/// 里明写着"只管顶层这一层",再往下的窗口 / output / font 段没管.
///
/// 与条目键名是同一类问题:`ConfigSchema` 的子 struct 也没有 `deny_unknown_fields`,
/// 段里写 `[font] faimly = "X"` 照样解析成功、照样启动,只是那一行等于没写.
/// 实测修之前拿到的是 `OK` + 退出码 0.
#[test]
fn lint_reports_unknown_keys_inside_a_table_section() {
    // (段名, 拼错的键, 一个该段**真的**有的键, TOML 写法, JSON 里要补的必填项)
    //
    // 最后一个字段是给 `output` 留的:它的 `path` **必填**,不填整份 schema 解析不过,
    // 校验器在第一道闸门就返回了 —— 那样测到的是"文件不是 schema",不是"键名拼错了".
    let cases: &[(&str, &str, &str, &str, &str)] = &[
        ("font", "faimly", "family", r#"family = "Helvetica""#, ""),
        ("window", "widht", "width", "width = 900", ""),
        (
            "output",
            "pth",
            "path",
            r#"path = "/tmp/x.json""#,
            r#","path":"/tmp/x.json""#,
        ),
        (
            "ui",
            "hide_menu_ba",
            "hide_menu_bar",
            "hide_menu_bar = true",
            "",
        ),
        ("post_save", "commnads", "commands", "enabled = false", ""),
        ("motion", "hover_msec", "hover_ms", "hover_ms = 100", ""),
    ];
    for (section, typo, good, good_line, json_required) in cases {
        // 拼错的要报,报出段名(用户在文件里看到的就是 `[xxx]` 这一行).
        let raw = format!(
            "[{section}]\n{typo} = 1\n{good_line}\n\n[[configs]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"string\"\ndefault = \"x\"\n"
        );
        let r = lint_toml(&raw);
        assert!(
            r.errors
                .iter()
                .any(|w| w.contains(&format!("[{section}]")) && w.contains(typo)),
            "[{section}] 里的 `{typo}` 没人读,却没被点名:{:?}",
            r.errors
        );
        // 同一段里**真的存在**的那个键不能跟着报 —— 否则用户看到的是"整段都是错的".
        // 两个通道都查:误报落到哪一边都是误报.
        assert!(
            !r.errors.iter().any(|w| w.contains(&format!(" {good} ")))
                && !r.warnings.iter().any(|w| w.contains(&format!(" {good} "))),
            "[{section}] 里的 `{good}` 是该段的正式字段,被误报:{:?} {:?}",
            r.errors,
            r.warnings
        );

        // JSON 侧同一条:两边各写一遍遍历,漏一边是静默的.
        let json = format!(
            r#"{{"{section}":{{"{typo}":1{json_required}}}, "configs":[{{"key":"a","label":"A","type":"string","default":"x"}}]}}"#
        );
        let r = lint(&json);
        assert!(
            r.errors
                .iter()
                .any(|w| w.contains(&format!("[{section}]")) && w.contains(typo)),
            "{section}.{typo}(JSON)没被点名:{:?}",
            r.errors
        );
    }
}

/// 对照:六个表段把**自己全部字段**写满时,一条警告都不该有.
///
/// 少了这条,一份"键集取错了"的实现(比如现取时漏了某个字段、或 seed 填错导致
/// 整段键集为空)看起来也是绿的 —— 它会把每个正常字段都报成未知键,而上面那些
/// 用例照样通过.
#[test]
fn lint_is_silent_for_every_field_of_every_table_section() {
    let raw = "\
[font]
family = \"Helvetica\"
style = \"italic\"
weight = 700
path = \"/tmp/f.ttf\"
default_size = 14.0
default_color = \"#7A7A7A\"
face = \"Bold\"

[window]
width = 900
height = 600
min_width = 400
min_height = 300
resizable = true
always_on_top = false
position = \"center\"
x = 10
y = 20

[output]
path = \"/tmp/out.json\"
create_parents = true
save_mode = \"manual\"
auto_save_interval_ms = 500
reload_policy = \"none\"
format = \"json\"

[ui]
hide_menu_bar = false
hide_open_button = false
hide_show_in_finder_button = false

[post_save]
enabled = false
stop_on_error = true

[motion]
hover_ms = 100
transition_ms = 200
easing = \"ease_out\"

[[configs]]
key = \"a\"
label = \"A\"
type = \"string\"
default = \"x\"
";
    let r = lint_toml(raw);
    // 两个通道都收:未知键现在报 error,只查 warnings 的话这条守卫会**静默失效**
    // (键集取错时报出来的东西落在 errors 里,而这里看起来一切正常).
    let noise: Vec<&String> = r
        .errors
        .iter()
        .chain(r.warnings.iter())
        .filter(|w| w.contains("不会被读取"))
        .collect();
    assert!(
        noise.is_empty(),
        "把六个表段的字段写满却报了未知键 —— 键集取错了:{noise:?}"
    );
}

/// 已废弃的 `ui.hide_show_in_finder_button`:写了要报,没写要闭嘴.
///
/// 判据走 raw 而不是解析结果 —— `UiConfig` 全是带默认值的 bool,"显式写了 `false`"
/// 与"压根没写"解析完长得一模一样,而废弃警告要区分的**正是**这件事:从示例里抄了
/// 一整块 `ui` 配置的人,抄到的就是一堆 `false`.
#[test]
fn deprecated_finder_ui_key_warns_in_schema() {
    let raw = r#"{"ui":{"hide_show_in_finder_button":false},"configs":[]}"#;
    let r = lint_schema(raw, Path::new("s.json"), Lang::Zh);
    assert!(r.errors.is_empty(), "废弃不是错误:{:?}", r.errors);
    assert!(
        r.warnings.iter().any(|w| w.contains("已废弃")),
        "写了废弃键却没报:{:?}",
        r.warnings
    );
}

/// 反向:没写这个键就不能报.
///
/// 与上一条配对 —— 单看上一条的话,一个"见到 `ui` 块就报废弃"的实现也是绿的.
#[test]
fn absent_finder_ui_key_stays_quiet() {
    let raw = r#"{"ui":{"hide_output_path":false},"configs":[]}"#;
    let r = lint_schema(raw, Path::new("s.json"), Lang::Zh);
    assert!(
        !r.warnings.iter().any(|w| w.contains("已废弃")),
        "没写废弃键却报了:{:?}",
        r.warnings
    );
}

/// 同一条检查也要覆盖 manifest 顶层那个 `ui` 块 —— 它是工作区级覆盖层,一样能写
/// 这个键,而且写在那儿影响的是**所有** session.
#[test]
fn deprecated_finder_ui_key_warns_in_manifest() {
    let raw = r#"{"version":1,"schemas":[],"ui":{"hide_show_in_finder_button":true}}"#;
    let r = configen::cli::lint_manifest(raw, Path::new("m.json"), Lang::Zh);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        r.warnings.iter().any(|w| w.contains("已废弃")),
        "manifest 里写了废弃键却没报:{:?}",
        r.warnings
    );
}

/// `ui.hide_open_button` 的废弃警告 —— 它控制的 File 菜单 "Open" 按钮已整条移除.
///
/// 与 `hide_show_in_finder_button` 那三条**一一对应**,是有意的:字段留着不删,代价就是
/// 得有人负责让作者知道它不作数了.少了这一条,实现里漏查这一个键也是全绿 ——
/// 而"写了一个不生效的键"正是这个 lint 存在的理由.
#[test]
fn deprecated_open_ui_key_warns_in_schema() {
    let raw = r#"{"ui":{"hide_open_button":false},"configs":[]}"#;
    let r = lint_schema(raw, Path::new("s.json"), Lang::Zh);
    assert!(r.errors.is_empty(), "废弃不是错误:{:?}", r.errors);
    assert!(
        r.warnings.iter().any(|w| w.contains("已废弃")),
        "写了废弃键却没报:{:?}",
        r.warnings
    );
    // 光说"已废弃"不够 —— 得让作者知道该往哪儿改.这条是 File → Open 移除之后才有的
    // 说法:以前那个按钮是唯一改 output 路径的入口,现在只有 schema 说得了话.
    assert!(
        r.warnings.iter().any(|w| w.contains("output.path")),
        "废弃警告没说清补救办法(output.path):{:?}",
        r.warnings
    );
}

/// 反向:没写 `hide_open_button` 就不能报.
#[test]
fn absent_open_ui_key_stays_quiet() {
    let raw = r#"{"ui":{"hide_output_path":false},"configs":[]}"#;
    let r = lint_schema(raw, Path::new("s.json"), Lang::Zh);
    assert!(
        !r.warnings.iter().any(|w| w.contains("已废弃")),
        "没写废弃键却报了:{:?}",
        r.warnings
    );
}

/// manifest 顶层那个 `ui` 块同样要报 —— 与 finder 那条同款.
#[test]
fn deprecated_open_ui_key_warns_in_manifest() {
    let raw = r#"{"version":1,"schemas":[],"ui":{"hide_open_button":true}}"#;
    let r = configen::cli::lint_manifest(raw, Path::new("m.json"), Lang::Zh);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        r.warnings.iter().any(|w| w.contains("已废弃")),
        "manifest 里写了废弃键却没报:{:?}",
        r.warnings
    );
}

// ---------------------------------------------------------------------------
// ui.language
// ---------------------------------------------------------------------------

/// manifest 里写了个认不出的语言 → 报出来.
///
/// 认不出的值在运行期**静默回退中文** —— 而 `language = "fr"` 这种笔误从字面看
/// 完全正常,作者没有任何别的途径发现它没生效.
#[test]
fn manifest_ui_language_warns_when_unknown() {
    let raw = r#"{"version":1,"schemas":[],"ui":{"language":"fr"}}"#;
    let r = configen::cli::lint_manifest(raw, Path::new("m.json"), Lang::Zh);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(
        r.warnings.iter().any(|w| w.contains("language")),
        "写了认不出的语言却没报:{:?}",
        r.warnings
    );
}

/// 条目 path 指向一份 manifest(包括指回自己):结构完全合法、`lint` 会判 OK,
/// 但启动后那一项拿到的是「空 schema + 警告」—— validate 必须把它点出来.
/// 2026-11-06 探针:`validate self.json` 对自引用 manifest 返回 0,静默过这一关.
#[test]
fn manifest_entry_path_pointing_at_manifest_warns() {
    let dir = tempdir().unwrap();
    let cases = [
        (
            "inner.json",
            r#"{"version":1,"schemas":[{"id":"z","name":"Z","path":"w.json"}]}"#,
        ),
        (
            "inner.toml",
            "version = 1\n[[schemas]]\nid = \"z\"\nname = \"Z\"\npath = \"w.json\"\n",
        ),
    ];
    for (name, inner_raw) in cases {
        let inner = dir.path().join(name);
        std::fs::write(&inner, inner_raw).unwrap();
        let raw = format!(
            r#"{{"version":1,"schemas":[{{"id":"a","name":"A","path":"{}"}}]}}"#,
            inner.display()
        );
        let m = dir.path().join("m.json");
        std::fs::write(&m, &raw).unwrap();
        let r = configen::cli::lint_manifest(&raw, &m, Lang::Zh);
        assert!(r.errors.is_empty(), "{name}: {:?}", r.errors);
        assert!(
            r.warnings.iter().any(|w| w.contains("manifest")),
            "{name}: 条目指向 manifest 却没提示:{:?}",
            r.warnings
        );
    }
}

/// 指真正的 schema 文件不该被那条 path_is_manifest 警告误伤.
#[test]
fn manifest_entry_path_pointing_at_real_schema_is_silent() {
    let dir = tempdir().unwrap();
    let inner = dir.path().join("s.json");
    std::fs::write(
        &inner,
        r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#,
    )
    .unwrap();
    let raw = format!(
        r#"{{"version":1,"schemas":[{{"id":"a","name":"A","path":"{}"}}]}}"#,
        inner.display()
    );
    let m = dir.path().join("m.json");
    std::fs::write(&m, &raw).unwrap();
    let r = configen::cli::lint_manifest(&raw, &m, Lang::Zh);
    assert!(
        !r.warnings.iter().any(|w| w.contains("manifest 文件")),
        "真 schema 被误报:{:?}",
        r.warnings
    );
}

/// 配对断言:合法值一个都不许报.
///
/// 缺了这条,一个"只要见到 language 就报"的实现也能过上面那条 —— 而那会让每个
/// 正确写下它的人都收到一条假警告.
///
/// `en-US` 在放行之列:它由 `Lang::from_code` 认下来,而 **lint 与运行期必须用同
/// 一个判据** —— 两处各写一份解析就会漂移成"lint 说合法、界面却不理它".
#[test]
fn manifest_ui_language_is_silent_when_known() {
    for raw in [
        r#"{"version":1,"schemas":[],"ui":{"language":"zh"}}"#,
        r#"{"version":1,"schemas":[],"ui":{"language":"en"}}"#,
        r#"{"version":1,"schemas":[],"ui":{"language":"en-US"}}"#,
        r#"{"version":1,"schemas":[],"ui":{"language":"ZH_CN"}}"#,
    ] {
        let r = configen::cli::lint_manifest(raw, Path::new("m.json"), Lang::Zh);
        assert!(
            !r.warnings.iter().any(|w| w.contains("language")),
            "{raw} 是合法值却报了:{:?}",
            r.warnings
        );
    }
}

/// schema 里写 `language` 不报错(字段留着就是为这个),但要说清它**不生效**.
///
/// 不说的话,作者写了一行看上去完全合理的配置、界面纹丝不动,只能靠猜.
#[test]
fn schema_ui_language_warns_that_it_has_no_effect() {
    let raw = r#"{"ui":{"language":"en"}}"#;
    let r = lint_schema(raw, Path::new("s.json"), Lang::Zh);
    assert!(
        r.warnings.iter().any(|w| w.contains("language")),
        "schema 里写了不生效的 language 却没说话:{:?}",
        r.warnings
    );
}

/// 配对断言:schema 里**没写** language 时,不必提这茬.
#[test]
fn schema_without_ui_language_says_nothing_about_it() {
    let raw = r#"{"ui":{"hide_menu_bar":true}}"#;
    let r = lint_schema(raw, Path::new("s.json"), Lang::Zh);
    assert!(
        !r.warnings.iter().any(|w| w.contains("language")),
        "没写 language 却报了:{:?}",
        r.warnings
    );
}

// ---------------------------------------------------------------------------
// 双语诊断
// ---------------------------------------------------------------------------

/// 诊断文案的英文化必须**成批**看,不能一条一条看.
///
/// 批次二把 `cli.rs` 里近九十条硬编码中文换成了查表 —— 漏掉一条的表现是英文界面上
/// 冒出半句中文,而单条断言只钉得住它自己那条.下面这几份 fixture 故意把各条路径都
/// 踩一遍,三条性质一起钉:
///
/// 1. **英文那份里不能有汉字** —— 抓"这一条没进表".
/// 2. **两份里都不能有 `{`** —— 抓"占位符名字对不上,`t_fmt` 把它原样留下了".
///    对不上时是**静默**的(`t_fmt` 只替换传进来的那几个),不比中文更显眼.
/// 3. **条数相等** —— 抓"某条只在一种语言下才成立".措辞不同可以,结论不同不行.
///
/// 抓的是**出现过的路径**,不是全部路径 —— 全部路径由 `tests/i18n_keys_test.rs`
/// 从另一头守着(源码提到的每个 key 都得在表里).两条合起来才是完整的:
/// 那条保证"表里有",这条保证"真有那一条走到了".
#[test]
fn lint_diagnostics_are_fully_translated() {
    // schema 侧:顶层拼错 / 未知字段 / 颜色 / 枚举回退 / group 误用 / show_when 悬空 /
    // window 越界 / output 空路径 / post_save 全废 / action 丢弃 / ui 废弃键.
    let schema = r##"
titel = "typo"
repaint_interval_ms = 1

[ui]
hide_open_button = true

[font]
path = "/nonexistent/nope.ttf"
default_color = "not-a-color"

[window]
width = -5
position = "middle"

[output]
path = ""
auto_save_interval_ms = 0

[post_save]
enabled = true
timeout_ms = 999999
[[post_save.commands]]
command = ""

[actions.run]
trigger = "click"
item = "a"
label = "运行"
background = "#GGGGGG"
color = "#F8F8F8"
[[actions.run.commands]]
command = "echo"
[actions.run.commands.when.state]
key = "nope"
equals = true
[[actions.run.commands]]
command = "echo 2"

[[groups]]
key = "g"
label = "G"
type = "string"
background = "#F8F8F8"

[[groups.items]]
key = "a"
label = "A"
type = "string"
default = "x"
align = "centre"
background = "#F8F8F8"
color = "#F8F8F8"
show_when = { key = "nope", equals = true }
oops = 1
"##;

    // manifest 侧:版本不对 / 未知顶层键 / 未知主题 / 重复 id / 路径指不到 /
    // 语言写错 / 条目上多写字段 / 废弃 ui 键.
    let manifest = r##"
version = 99
theme = "Dark"
repaint_interval_ms = 1
[titel]
x = 1

[ui]
language = "fr"
hide_show_in_finder_button = true

[[schemas]]
id = "one"
name = "One"
path = "/nonexistent/schema.json"
icon = "star"

[[schemas]]
id = "one"
name = "One again"
path = "/nonexistent/other.json"
"##;

    let render = |raw: &str, lang: Lang| -> Vec<String> {
        let r = lint_file(raw, Path::new("fixture.toml"), lang);
        r.errors.into_iter().chain(r.warnings).collect()
    };
    let zh: Vec<String> = render(schema, Lang::Zh)
        .into_iter()
        .chain(render(manifest, Lang::Zh))
        .collect();
    let en: Vec<String> = render(schema, Lang::En)
        .into_iter()
        .chain(render(manifest, Lang::En))
        .collect();

    // 前置断言:fixture 得真的踩到足够多的路径,否则后面三条是空话.
    assert!(
        zh.len() >= 20,
        "fixture 只踩出 {} 条诊断,不够覆盖:{zh:#?}",
        zh.len()
    );

    let cjk: Vec<&String> = en
        .iter()
        .filter(|m| m.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)))
        .collect();
    assert!(cjk.is_empty(), "英文诊断里冒出了中文:{cjk:#?}");

    let unfilled: Vec<&String> = zh
        .iter()
        .chain(en.iter())
        .filter(|m| m.contains('{') || m.contains('}'))
        .collect();
    assert!(unfilled.is_empty(), "占位符没被替换掉:{unfilled:#?}");

    assert_eq!(
        zh.len(),
        en.len(),
        "两种语言下的结论条数不一样 —— 有检查只在一种语言里成立\nzh:{zh:#?}\nen:{en:#?}"
    );
}

/// orphan 顶层项(写了 group 但没进 group.items)也要参与路径冲突检测.
///
/// 它会被 parse 收进合并校验(见 `orphan_path_conflict_with_group_item_fails_whole_schema_load`),
/// 但 lint 的收集多了一个 `group.is_none()` 过滤 —— 于是 `validate` 说 OK、退出码 0,
/// 同一份文件在 GUI / `keys` 里却整份回退内置默认:CI 绿灯,用户看不到自己的字段.
#[test]
fn orphan_item_is_included_in_path_conflict_lint() {
    let r = lint(
        r#"{"configs":[{"key":"server","label":"S","type":"string","default":"","group":"g"}],
            "groups":[{"key":"g","label":"G","items":[
                {"key":"server.host","label":"H","type":"string","default":""}
            ]}]}"#,
    );
    assert!(
        r.errors.iter().any(|e| e.contains("配置路径冲突")),
        "orphan 与 group 子路径的冲突必须报出来:{:?}",
        r.errors
    );
}

/// 缺省值的**别名**不该被报成「未知值」:访问器明确认 `combobox` / `select` / `default`.
///
/// `EnumRow.absent` 的定义是「缺省值自己的写法(含别名)」,这两行的清单漏了别名 ——
/// 合法 schema 被报错,`--strict` 时直接校验失败,而运行时明明按 dropdown / drag 处理.
#[test]
fn enum_aliases_for_the_default_are_not_reported() {
    for (field, ty, v) in [
        ("choices_style", "string_enum", "combobox"),
        ("choices_style", "string_enum", "select"),
        ("number_widget", "number", "default"),
    ] {
        let r = lint(&schema_with_item(ty, &format!(r#","{field}":"{v}""#)));
        assert!(
            !r.warnings
                .iter()
                .any(|w| w.contains(&format!("{field} = "))),
            "{field}=\"{v}\" 是访问器认的别名,却被报成未知值:{:?}",
            r.warnings
        );
    }
}

#[test]
fn doctor_parses_global_action_switches() {
    let args = vec!["--no-actions".to_string(), "doctor".to_string()];
    match parse_args(&args).unwrap() {
        CliCommand::Doctor {
            no_actions,
            trust_actions,
            ..
        } => {
            assert!(no_actions);
            assert!(!trust_actions);
        }
        other => panic!("expected Doctor, got {other:?}"),
    }

    let args = vec!["--trust-actions".to_string(), "doctor".to_string()];
    match parse_args(&args).unwrap() {
        CliCommand::Doctor {
            no_actions,
            trust_actions,
            ..
        } => {
            assert!(!no_actions);
            assert!(trust_actions);
        }
        other => panic!("expected Doctor, got {other:?}"),
    }
}
