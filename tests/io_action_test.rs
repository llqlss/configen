//! Round 8 阶段 2:统一执行层的测试。
//!
//! 覆盖 `spawn_plan` / `ActionPlan` / `SystemCommandExecutor::run_with`:
//! pipe 死锁修复、env / cwd / stdin 注入、retry、parallel、when 跳过。
//!
//! 大部分用真实子进程(不走 mock)—— 这一层的 bug 恰恰只在真进程上才暴露。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use configen::i18n::Lang;
use configen::io::{PostSaveSummary, spawn_plan};
use configen::schema::{
    ActionContext, ActionPlan, ResolvedCommand, RetryBackoff, RetryPolicy, ShellCommand, WhenEnv,
};
use configen::state::AppState;

// =============================================================================
// 辅助
// =============================================================================

/// 本文件所有落盘都指到这个临时目录 —— 默认目录在用户家目录
/// (`~/.configen/logs/post_save/`),并按 200 份上限挤掉用户自己的旧日志.
fn sink_dir() -> PathBuf {
    std::env::temp_dir().join(format!("configen-io-action-test-{}", std::process::id()))
}

/// 跑一批命令并等 summary 回来(超时 60s —— 有 bug 时宁可失败也不要挂住 CI)。
fn run(plan: ActionPlan) -> PostSaveSummary {
    // sink 是进程级 `OnceLock`(只能设一次),所以在唯一入口 `run` 里统一指到临时目录.
    // `log_on_success` 开着是为了下面那条端到端(成功记录真的会落盘)——
    // 其余测试只关心 summary,多写的文件全在临时目录里,不影响断言.
    static SINK: std::sync::Once = std::sync::Once::new();
    SINK.call_once(|| {
        configen::log::configure_post_save(configen::log::PostSaveSink {
            dir: sink_dir(),
            log_on_success: true,
            ..Default::default()
        });
    });
    let (tx, rx) = mpsc::channel();
    spawn_plan(plan, tx);
    rx.recv_timeout(Duration::from_secs(60))
        .expect("后台未回 summary(可能是死锁)")
}

fn shell_cmd(command: &str) -> ShellCommand {
    ShellCommand {
        command: command.to_string(),
        args: vec![],
        shell: true,
        serial: false,
    }
}

fn resolved(shell: ShellCommand, timeout_ms: u64) -> ResolvedCommand {
    ResolvedCommand {
        shell,
        timeout: Duration::from_millis(timeout_ms),
        retry: RetryPolicy::default(),
        skipped: false,
        when: None,
    }
}

fn plan_with(commands: Vec<ResolvedCommand>) -> ActionPlan {
    ActionPlan {
        origin: "test".into(),
        label: None,
        redact_value: None,
        success_text: None,
        success_background: None,
        commands,
        parallel: false,
        stop_on_error: false,
        cwd: None,
        env: BTreeMap::new(),
        stdin: None,
        serial_key: None,
        blocking_save: false,
    }
}

fn retry(times: u32, delay_ms: u64) -> RetryPolicy {
    RetryPolicy {
        attempts: times,
        delay_ms,
        backoff: RetryBackoff::None,
    }
}

// =============================================================================
// 1. pipe 死锁 —— 阶段 2 最重要的回归
// =============================================================================

#[test]
fn large_stdout_does_not_deadlock() {
    // 200 KB 输出远超 OS pipe 缓冲(macOS / Linux 通常 64 KiB)。
    // 旧实现先 try_wait、拿到退出码后才 read_to_end:子进程写满缓冲就阻塞在
    // write 上永不退出,try_wait 一直返回 None,最终被误判为"超时"kill 且输出全丢。
    let plan = plan_with(vec![resolved(
        shell_cmd("yes aaaaaaaaaaaaaaaaaaaa | head -c 200000"),
        10_000,
    )]);
    let summary = run(plan);
    assert_eq!(summary.failed, 0, "不应失败(旧实现会超时):{summary:?}");
    assert_eq!(summary.total, 1);
}

#[test]
fn large_stderr_does_not_deadlock() {
    let plan = plan_with(vec![resolved(
        shell_cmd("yes bbbbbbbbbbbbbbbbbbbb | head -c 200000 1>&2"),
        10_000,
    )]);
    let summary = run(plan);
    assert_eq!(summary.failed, 0, "stderr 也必须被 reader 线程消费掉");
}

#[test]
fn output_over_capture_limit_is_truncated_not_hung() {
    // 9 MiB > 8 MiB 上限:超出部分丢弃,但绝不能因此挂住或超时。
    let plan = plan_with(vec![resolved(
        shell_cmd("yes aaaaaaaaaaaaaaaaaaaa | head -c 9437184"),
        20_000,
    )]);
    let started = Instant::now();
    let summary = run(plan);
    assert_eq!(summary.failed, 0, "超大输出应被截断而不是超时");
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "耗时 {}ms,疑似被当成超时",
        started.elapsed().as_millis()
    );
}

#[test]
fn grandchild_holding_pipe_does_not_hang() {
    // `(sleep 30 &)` 起的孙进程继承 stdout 写端,reader 永远读不到 EOF。
    // 若实现改成 join 就会在子进程已经退出后仍然挂死 30 秒。
    let plan = plan_with(vec![resolved(shell_cmd("echo hi; (sleep 30 &)"), 10_000)]);
    let started = Instant::now();
    let summary = run(plan);
    assert_eq!(summary.failed, 0);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "耗时 {}ms —— 孙进程持有 pipe 时不应 join 等待",
        started.elapsed().as_millis()
    );
}

// =============================================================================
// 2. env / cwd / stdin 注入
// =============================================================================

#[test]
fn env_is_passed_to_child_on_top_of_parent() {
    let mut plan = plan_with(vec![resolved(
        shell_cmd("printf '%s' \"$ROUND8_VAR\""),
        5_000,
    )]);
    plan.env.insert("ROUND8_VAR".into(), "hello-env".into());
    // 父进程环境仍然可见(envs 是叠加,不是替换)
    plan.env.insert("EXTRA".into(), "x".into());

    let (tx, rx) = mpsc::channel();
    spawn_plan(plan, tx);
    let summary = rx.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(summary.failed, 0);
    // 成功命令不进 errors,改用一条把输出写文件的命令验证
    drop(summary);

    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("env.txt");
    let mut plan = plan_with(vec![resolved(
        shell_cmd(&format!("printf '%s' \"$ROUND8_VAR\" > {}", out.display())),
        5_000,
    )]);
    plan.env.insert("ROUND8_VAR".into(), "hello-env".into());
    assert_eq!(run(plan).failed, 0);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "hello-env");
}

#[test]
fn inherited_env_is_still_visible() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("home.txt");
    // PATH 由父进程继承;若实现误用 env_clear 就会拿不到。
    let plan = plan_with(vec![resolved(
        shell_cmd(&format!("printf '%s' \"$PATH\" > {}", out.display())),
        5_000,
    )]);
    assert_eq!(run(plan).failed, 0);
    assert!(!std::fs::read_to_string(&out).unwrap().is_empty());
}

#[test]
fn cwd_is_used_for_relative_paths() {
    let dir = tempfile::tempdir().unwrap();
    let mut plan = plan_with(vec![resolved(shell_cmd("pwd > where.txt"), 5_000)]);
    plan.cwd = Some(dir.path().to_path_buf());
    assert_eq!(run(plan).failed, 0);

    let got = std::fs::read_to_string(dir.path().join("where.txt")).unwrap();
    // macOS 的 /var 与 /private/var 是同一目录,cargo 的 tempdir 路径可能带符号链接,
    // 用 canonicalize 后比较尾部。
    let got = got.trim();
    let want = dir.path().canonicalize().unwrap();
    let got_canon = Path::new(got)
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from(got));
    assert_eq!(got_canon, want, "子进程 cwd 应为 {want:?},实际 {got}");
}

#[test]
fn stdin_is_written_and_closed() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("stdin.txt");
    let mut plan = plan_with(vec![resolved(
        shell_cmd(&format!("cat > {}", out.display())),
        5_000,
    )]);
    plan.stdin = Some("line1\nline2\n".into());
    assert_eq!(run(plan).failed, 0, "cat 应读到 EOF 后正常退出");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "line1\nline2\n");
}

// =============================================================================
// 3. retry
// =============================================================================

/// 前 `fail_times` 次退出码 1,之后退出码 0;次数记在 `counter` 文件里。
fn flaky_command(counter: &Path, fail_times: u32) -> String {
    format!(
        "c=$(cat '{c}' 2>/dev/null || echo 0); c=$((c+1)); echo $c > '{c}'; [ \"$c\" -ge {fail_times} ]",
        c = counter.display()
    )
}

#[test]
fn retry_succeeds_on_later_attempt() {
    let dir = tempfile::tempdir().unwrap();
    let counter = dir.path().join("cnt");
    let mut cmd = resolved(shell_cmd(&flaky_command(&counter, 3)), 5_000);
    cmd.retry = retry(3, 0);

    let summary = run(plan_with(vec![cmd]));
    assert_eq!(summary.failed, 0, "第 3 次应成功");
    assert_eq!(std::fs::read_to_string(&counter).unwrap().trim(), "3");
}

#[test]
fn retry_exhausts_attempts_and_reports_failure() {
    let dir = tempfile::tempdir().unwrap();
    let counter = dir.path().join("cnt");
    let mut cmd = resolved(shell_cmd(&flaky_command(&counter, 99)), 5_000);
    cmd.retry = retry(3, 0);

    let summary = run(plan_with(vec![cmd]));
    assert_eq!(summary.failed, 1);
    assert_eq!(
        std::fs::read_to_string(&counter).unwrap().trim(),
        "3",
        "应恰好尝试 3 次"
    );
    assert!(
        summary
            .first_failure
            .as_deref()
            .unwrap_or("")
            .contains("重试"),
        "失败摘要应注明重试过:{:?}",
        summary.first_failure
    );
}

#[test]
fn retry_respects_delay() {
    let dir = tempfile::tempdir().unwrap();
    let counter = dir.path().join("cnt");
    let mut cmd = resolved(shell_cmd(&flaky_command(&counter, 3)), 5_000);
    cmd.retry = retry(3, 150);

    let started = Instant::now();
    let summary = run(plan_with(vec![cmd]));
    assert_eq!(summary.failed, 0);
    // 两次重试各等 150ms → 至少 300ms
    assert!(
        started.elapsed() >= Duration::from_millis(280),
        "耗时 {}ms,重试间隔似乎没生效",
        started.elapsed().as_millis()
    );
}

#[test]
fn attempts_one_means_no_retry() {
    let dir = tempfile::tempdir().unwrap();
    let counter = dir.path().join("cnt");
    let mut cmd = resolved(shell_cmd(&flaky_command(&counter, 99)), 5_000);
    cmd.retry = retry(1, 0);

    assert_eq!(run(plan_with(vec![cmd])).failed, 1);
    assert_eq!(std::fs::read_to_string(&counter).unwrap().trim(), "1");
}

// =============================================================================
// 4. parallel / stop_on_error / skipped
// =============================================================================

#[test]
fn parallel_runs_commands_concurrently() {
    let mut plan = plan_with(vec![
        resolved(shell_cmd("sleep 0.4"), 5_000),
        resolved(shell_cmd("sleep 0.4"), 5_000),
        resolved(shell_cmd("sleep 0.4"), 5_000),
    ]);
    plan.parallel = true;

    let started = Instant::now();
    let summary = run(plan);
    assert_eq!(summary.failed, 0);
    assert!(
        started.elapsed() < Duration::from_millis(900),
        "耗时 {}ms,三条 0.4s 命令顺序跑约 1.2s,并行应 <0.9s",
        started.elapsed().as_millis()
    );
}

#[test]
fn sequential_is_the_default_and_costs_full_time() {
    let plan = plan_with(vec![
        resolved(shell_cmd("sleep 0.2"), 5_000),
        resolved(shell_cmd("sleep 0.2"), 5_000),
    ]);
    let started = Instant::now();
    assert_eq!(run(plan).failed, 0);
    assert!(
        started.elapsed() >= Duration::from_millis(380),
        "默认应顺序执行"
    );
}

#[test]
fn parallel_results_keep_declaration_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut plan = plan_with(vec![
        // 第一条最慢:若按完成顺序收集,它会被排到最后。
        resolved(
            shell_cmd(&format!("sleep 0.3; echo 1 >> {}/o", dir.path().display())),
            5_000,
        ),
        resolved(
            shell_cmd(&format!("echo 2 >> {}/o", dir.path().display())),
            5_000,
        ),
        resolved(
            shell_cmd(&format!("echo 3 >> {}/o", dir.path().display())),
            5_000,
        ),
    ]);
    plan.parallel = true;
    plan.stop_on_error = true;

    // 声明顺序在 summary 里体现为 errors 的顺序;这里用失败顺序验证。
    plan.commands[1].shell = shell_cmd("exit 7");
    plan.commands[2].shell = shell_cmd("exit 8");

    let summary = run(plan);
    assert_eq!(summary.failed, 2);
    let codes: Vec<_> = summary.errors.iter().filter_map(|e| e.exit_code).collect();
    assert_eq!(codes, vec![7, 8], "结果必须按声明顺序,不是完成顺序");
}

#[test]
fn stop_on_error_halts_sequential_batch() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("should_not_exist");
    let mut plan = plan_with(vec![
        resolved(shell_cmd("exit 1"), 5_000),
        resolved(shell_cmd(&format!("touch {}", marker.display())), 5_000),
    ]);
    plan.stop_on_error = true;

    let summary = run(plan);
    assert_eq!(summary.failed, 1);
    assert_eq!(summary.total, 1, "stop_on_error 后不再执行第二条");
    assert!(!marker.exists(), "第二条命令不应被执行");
}

#[test]
fn without_stop_on_error_all_commands_run() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let plan = plan_with(vec![
        resolved(shell_cmd("exit 1"), 5_000),
        resolved(shell_cmd(&format!("touch {}", marker.display())), 5_000),
    ]);
    let summary = run(plan);
    assert_eq!(summary.failed, 1);
    assert_eq!(summary.total, 2);
    assert!(marker.exists());
}

#[test]
fn skipped_command_is_not_executed() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("skipped_ran");
    let mut skipped = resolved(shell_cmd(&format!("touch {}", marker.display())), 5_000);
    skipped.skipped = true;

    let plan = plan_with(vec![skipped, resolved(shell_cmd("echo ok"), 5_000)]);
    let summary = run(plan);
    assert_eq!(summary.failed, 0);
    assert_eq!(summary.total, 1, "被跳过的命令不进 total");
    assert!(!marker.exists());
}

#[test]
fn plan_with_only_skipped_commands_has_nothing_runnable() {
    let mut c = resolved(shell_cmd("echo nope"), 5_000);
    c.skipped = true;
    let plan = plan_with(vec![c]);
    assert!(!plan.has_runnable());
    assert_eq!(plan.total(), 1);
    let summary = run(plan);
    assert_eq!(summary.total, 0);
    assert_eq!(summary.failed, 0, "全跳过 = 无事发生,不算失败");
}

// =============================================================================
// 5. ActionSpec::plan —— spec → 计划
// =============================================================================

fn parse_schema_toml(raw: &str) -> configen::schema::ConfigSchema {
    let (s, warnings) =
        configen::schema::parse_schema_with_warnings(raw, Some(Path::new("t.toml")));
    assert!(warnings.is_empty(), "不该回退默认 schema:{warnings:?}");
    s
}

fn plan_of<'a>(
    schema: &'a configen::schema::ConfigSchema,
    name: &str,
    ctx: &ActionContext,
    state: &'a AppState,
) -> ActionPlan {
    let spec = &schema.actions.as_ref().expect("应有注册表")[name];
    spec.plan(ctx, &WhenEnv::new(state), Lang::Zh)
}

#[test]
fn plan_resolves_env_cwd_stdin_and_placeholders() {
    let schema = parse_schema_toml(
        r##"
[actions.x]
trigger = "save"
cwd = "${output_dir}"
stdin = "path=${output_file}"

[actions.x.env]
OUT = "${output_path}"
PREF = "id-${output_stem}"

[[actions.x.commands]]
command = "echo"
args = ["${output_path}", "${item_key}"]
"##,
    );
    let state = AppState::from_schema(&configen::schema::ConfigSchema::default());
    let ctx = ActionContext::from_output_path(Some(Path::new("/tmp/out/a.json"))).with_item(
        "k",
        "K",
        Some(&serde_json::json!("v")),
    );

    let plan = plan_of(&schema, "x", &ctx, &state);
    assert_eq!(plan.origin, "action:x");
    assert_eq!(plan.cwd.as_deref(), Some(Path::new("/tmp/out")));
    assert_eq!(plan.stdin.as_deref(), Some("path=a.json"));
    assert_eq!(
        plan.env.get("OUT").map(String::as_str),
        Some("/tmp/out/a.json")
    );
    assert_eq!(plan.env.get("PREF").map(String::as_str), Some("id-a"));
    // 非 shell 模式:替换 args,command 原样
    assert_eq!(plan.commands[0].shell.command, "echo");
    assert_eq!(
        plan.commands[0].shell.args,
        vec!["/tmp/out/a.json".to_string(), "k".to_string()]
    );
    assert!(plan.has_runnable());
}

#[test]
fn plan_marks_when_unsatisfied_commands_as_skipped() {
    let schema = parse_schema_toml(
        r##"
[actions.x]
trigger = "save"

[[actions.x.commands]]
command = "echo"
args = ["always"]

[[actions.x.commands]]
command = "echo"
args = ["never"]
when = { env_set = "ROUND8_DEFINITELY_UNSET_VAR" }
"##,
    );
    let state = AppState::from_schema(&configen::schema::ConfigSchema::default());
    let ctx = ActionContext::default();
    let plan = plan_of(&schema, "x", &ctx, &state);

    assert_eq!(plan.commands.len(), 2);
    assert!(!plan.commands[0].skipped);
    assert!(plan.commands[1].skipped, "env 不存在 → 该条被跳过");
    assert!(plan.has_runnable(), "仍有一条可跑");
}

#[test]
fn plan_label_only_for_click_trigger() {
    let schema = parse_schema_toml(
        r##"
[[configs]]
key = "k"
label = "K"
type = "boolean"
default = true

[actions.btn]
trigger = "click"
item = "k"
label = "跑一下"
success_text = "跑完了"

[[actions.btn.commands]]
command = "echo"

[actions.hook]
trigger = "save"

[[actions.hook.commands]]
command = "echo"
"##,
    );
    let state = AppState::from_schema(&configen::schema::ConfigSchema::default());
    let ctx = ActionContext::default();

    let click = plan_of(&schema, "btn", &ctx, &state);
    assert_eq!(click.origin, "action:k.跑一下");
    assert_eq!(click.label.as_deref(), Some("跑一下"));
    assert_eq!(click.success_text.as_deref(), Some("跑完了"));

    let save = plan_of(&schema, "hook", &ctx, &state);
    assert_eq!(save.origin, "action:hook");
    assert!(save.label.is_none(), "save 触发不该弹\"已完成\"提示");
}

#[test]
fn legacy_post_save_keeps_historical_origin_label() {
    let schema = parse_schema_toml(
        r##"
[post_save]
enabled = true

[[post_save.commands]]
command = "echo"
"##,
    );
    let state = AppState::from_schema(&configen::schema::ConfigSchema::default());
    let plan = plan_of(&schema, "post_save", &ActionContext::default(), &state);
    assert_eq!(plan.origin, "post_save", "老标签必须逐字保留");
    assert!(plan.label.is_none());
}

/// 成功记录走**生产**路径真的会落盘,而且**不进** UI 的错误列表.
///
/// 纯函数测试覆盖不到这一截:开关从 manifest 读进 sink、再由 `summarize` 接上,
/// 中间断在哪一环都只有"文件没出现"这一个症状.
#[test]
fn successful_run_leaves_an_ok_record_out_of_the_error_list() {
    let marker = format!("configen-ok-marker-{}", std::process::id());
    let plan = plan_with(vec![resolved(shell_cmd(&format!("echo {marker}")), 10_000)]);
    let summary = run(plan);
    assert_eq!(summary.failed, 0, "这条命令本身必须成功:{summary:?}");
    assert!(
        summary.errors.is_empty(),
        "成功记录不该混进错误列表(UI 会当成失败弹红):{summary:?}"
    );

    let hit = std::fs::read_dir(sink_dir())
        .expect("sink 目录应已被写下第一份记录")
        .flatten()
        .any(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.contains(&marker) && n.ends_with("_ok.log")
        });
    assert!(hit, "成功记录应落在 {} 里", sink_dir().display());
}

#[test]
fn plan_serial_key_matches_first_serial_command() {
    let schema = parse_schema_toml(
        r##"
[post_save]
enabled = true

[[post_save.commands]]
command = "plain"

[[post_save.commands]]
command = "rsync"
serial = true
"##,
    );
    let state = AppState::from_schema(&configen::schema::ConfigSchema::default());
    let plan = plan_of(&schema, "post_save", &ActionContext::default(), &state);
    assert_eq!(plan.serial_key.as_deref(), Some("rsync"));
}

#[test]
fn plan_end_to_end_runs_all_commands() {
    let dir = tempfile::tempdir().unwrap();
    let schema = parse_schema_toml(&format!(
        r##"
[actions.x]
trigger = "save"

[[actions.x.commands]]
command = "printf '%s\n' one >> {out}"
shell = true

[[actions.x.commands]]
command = "printf '%s\n' two >> {out}"
shell = true
"##,
        out = dir.path().join("log").display()
    ));
    let state = AppState::from_schema(&configen::schema::ConfigSchema::default());
    let plan = plan_of(&schema, "x", &ActionContext::default(), &state);

    let summary = run(plan);
    assert_eq!(summary.failed, 0);
    assert_eq!(summary.total, 2);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("log")).unwrap(),
        "one\ntwo\n"
    );
}

#[test]
fn empty_plan_sends_benign_summary() {
    // 兼容壳在"未启用 / 命令为空"时也要回一条 summary,否则 UI 端的
    // post_save_in_flight 永远回不到 0,blocking session 会锁死。
    let summary = run(ActionPlan::empty("post_save".into()));
    assert_eq!(summary.total, 0);
    assert_eq!(summary.failed, 0, "空计划不是失败");
    assert!(summary.first_failure.is_none());
}
