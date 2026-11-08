//! 日志行的**线程标识**端到端验证(action 线程 → 日志文件)。
//!
//! # 为什么独占一个 `tests/*.rs`
//!
//! `configen::log::init` 开的是进程级单例(`LOG_SINK` 是 `OnceLock`),一个进程只能开
//! 一次、开到一个路径上。要断言"某个后台线程写的行带 `[configen-action]`"就必须自己
//! 掌握这个 sink —— 所以本文件只有一条测试。
//!
//! # 验的是什么
//!
//! `src/log.rs` 的单测已经验了 `current_log_tag()` 对线程名的读取,但那**证明不了**
//! `spawn_plan` 真的给线程起了名字:如果那里仍是裸 `thread::spawn`,线程无名,标签会
//! 回落成 `[configen]` 与主线程一模一样,而所有单测照绿 —— 这个特性就是假的。
//! 这条测试从真实执行路径取一行出来看。

use std::collections::BTreeMap;
use std::time::Duration;

use configen::io::{PostSaveSummary, spawn_plan};
use configen::schema::{ActionPlan, ResolvedCommand, RetryPolicy, ShellCommand};

#[test]
fn action_thread_logs_carry_the_thread_tag() {
    let dir = tempfile::tempdir().unwrap();
    let log_path = dir.path().join("run.log");
    // 显式路径开 sink:不经 manifest,也不落默认位置(不碰用户真实家目录)。
    configen::log::init(Some(&log_path));
    // 下面这条 action 会失败 → `with_log_file` 会写 post_save 错误日志,默认目录在**用户
    // 家目录**下(`~/.configen/logs/post_save/`),不指过来的话每跑一次测试就扔一个文件进去。
    configen::log::configure_post_save(configen::log::PostSaveSink {
        dir: dir.path().join("post_save"),
        ..Default::default()
    });

    // 第一次失败 → `run_command_with_retry` 打一行「第 2 次尝试成功」。
    // 这行必须由 **action 线程**写出来,于是它的方括号标签就是被测对象。
    let plan = ActionPlan {
        origin: "thread-tag-test".into(),
        label: None,
        redact_value: None,
        success_text: None,
        success_background: None,
        commands: vec![ResolvedCommand {
            shell: ShellCommand {
                command: "exit 1".into(),
                args: vec![],
                shell: true,
                serial: false,
            },
            timeout: Duration::from_secs(10),
            retry: RetryPolicy {
                attempts: 2,
                delay_ms: 0,
                ..Default::default()
            },
            skipped: false,
            when: None,
        }],
        parallel: false,
        stop_on_error: false,
        cwd: None,
        env: BTreeMap::new(),
        stdin: None,
        serial_key: None,
        blocking_save: false,
    };

    let (tx, rx) = std::sync::mpsc::channel::<PostSaveSummary>();
    spawn_plan(plan, tx);
    let summary = rx
        .recv_timeout(Duration::from_secs(60))
        .expect("action 线程未回 summary(可能死锁)");
    assert_eq!(summary.failed, 1, "exit 1 应报失败:{summary:?}");

    let body = std::fs::read_to_string(&log_path).expect("sink 应写出日志");
    assert!(
        body.contains("[configen-action]"),
        "action 线程写的行必须带线程名 —— 否则这里与主线程分不开:\n{body}"
    );
    assert!(body.contains("第 2 次尝试"), "应捕获到重试行:\n{body}");
    // 每行都有 29 字符的时间戳 + 标签,这里顺带确认格式没退化。
    let line = body
        .lines()
        .find(|l| l.contains("[configen-action]"))
        .unwrap();
    assert!(
        line.len() > 30 && line.as_bytes()[4] == b'-',
        "行首应是时间戳:{line:?}"
    );
}
