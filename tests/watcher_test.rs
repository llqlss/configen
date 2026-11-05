use std::fs;
use std::time::{Duration, Instant};

use configen::watcher::{WatchTarget, WatcherEvent, WatcherHub};

/// 准备一个 canonicalize 过的临时文件路径;macOS 上 FSEvents 给出 symlink-resolve
/// 后的路径,所以所有 watch / 比较都得用 canonicalize 后的版本对齐.
fn touch_canon(dir: &tempfile::TempDir, name: &str) -> std::path::PathBuf {
    let raw = dir.path().join(name);
    fs::write(&raw, "{}").unwrap();
    raw.canonicalize().unwrap()
}

/// 反复写同一文件直到 watcher 收到匹配事件.
///
/// `watch()` 返回不代表平台 watcher 已经就绪;固定 sleep 在慢机器上不够、
/// 在快机器上又白等.改成"写一次 → 短轮询 → 没收到再写",由事件本身证明就绪.
fn write_until_event<F: Fn(&WatcherEvent) -> bool>(
    hub: &mut WatcherHub,
    path: &std::path::Path,
    body: &str,
    timeout: Duration,
    pred: F,
) -> Option<WatcherEvent> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        fs::write(path, body).unwrap();
        let poll_until = Instant::now() + Duration::from_millis(100);
        while Instant::now() < poll_until {
            for ev in hub.drain() {
                if pred(&ev) {
                    return Some(ev);
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    None
}

#[test]
fn watcher_writes_produce_schema_event() {
    let dir = tempfile::tempdir().unwrap();
    let path = touch_canon(&dir, "schema.json");
    let mut hub = WatcherHub::new().unwrap();
    hub.watch(&path, WatchTarget::Schema).unwrap();
    let ev = write_until_event(&mut hub, &path, r#"{"x":1}"#, Duration::from_secs(5), |e| {
        matches!(e, WatcherEvent::SchemaChanged(_))
    });
    assert!(
        matches!(ev, Some(WatcherEvent::SchemaChanged(ref p)) if p == &path),
        "expected SchemaChanged for {path:?}, got {ev:?}"
    );
}

#[test]
fn watcher_writes_produce_output_event() {
    let dir = tempfile::tempdir().unwrap();
    let path = touch_canon(&dir, "output.json");
    let mut hub = WatcherHub::new().unwrap();
    hub.watch(&path, WatchTarget::Output).unwrap();
    let ev = write_until_event(&mut hub, &path, r#"{"v":2}"#, Duration::from_secs(5), |e| {
        matches!(e, WatcherEvent::OutputChanged(_))
    });
    assert!(
        matches!(ev, Some(WatcherEvent::OutputChanged(ref p)) if p == &path),
        "expected OutputChanged for {path:?}, got {ev:?}"
    );
}

#[test]
fn watcher_unwatch_stops_events() {
    let dir = tempfile::tempdir().unwrap();
    let path = touch_canon(&dir, "u.json");
    let mut hub = WatcherHub::new().unwrap();
    hub.watch(&path, WatchTarget::Schema).unwrap();
    assert!(
        write_until_event(
            &mut hub,
            &path,
            r#"{"a":1}"#,
            Duration::from_secs(5),
            |e| matches!(e, WatcherEvent::SchemaChanged(_)),
        )
        .is_some(),
        "watch 没生效"
    );
    hub.unwatch(&path);
    fs::write(&path, r#"{"a":2}"#).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let leftover: Vec<WatcherEvent> = hub
        .drain()
        .into_iter()
        .filter(|e| matches!(e, WatcherEvent::SchemaChanged(p) if p == &path))
        .collect();
    assert!(
        leftover.is_empty(),
        "unwatch 后仍有 SchemaChanged 事件:{leftover:?}"
    );
}

#[test]
fn watcher_drain_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = touch_canon(&dir, "drain.json");
    let mut hub = WatcherHub::new().unwrap();
    hub.watch(&path, WatchTarget::Output).unwrap();
    let first = write_until_event(
        &mut hub,
        &path,
        r#"{"v":3}"#,
        Duration::from_secs(5),
        |e| matches!(e, WatcherEvent::OutputChanged(p) if p == &path),
    );
    assert!(first.is_some(), "第一次 drain 没收到事件");
    let second: Vec<WatcherEvent> = hub.drain();
    let count = second
        .iter()
        .filter(|e| matches!(e, WatcherEvent::OutputChanged(p) if p == &path))
        .count();
    assert_eq!(count, 0, "drain 不是快照语义:第二次又返回了事件");
}

#[test]
fn watcher_coalesces_rapid_writes_to_same_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = touch_canon(&dir, "burst.json");
    let mut hub = WatcherHub::new().unwrap();
    hub.watch(&path, WatchTarget::Output).unwrap();
    // 先确认 watcher 真的收到了事件 —— 0 个事件时 `output_count <= 1` 也成立,
    // 这条测试在 watcher 完全失效时照样绿.
    let first = write_until_event(
        &mut hub,
        &path,
        r#"{"i":0}"#,
        Duration::from_secs(5),
        |e| matches!(e, WatcherEvent::OutputChanged(p) if p == &path),
    );
    assert!(first.is_some(), "watcher 完全没收到 OutputChanged");

    for i in 1..5 {
        fs::write(&path, format!(r#"{{"i":{i}}}"#)).unwrap();
    }
    // 等事件流安静下来再数:固定 sleep 在慢机器上可能把迟到的事件漏在窗口外.
    let mut output_count = 0;
    let mut last_event = Instant::now();
    while last_event.elapsed() < Duration::from_millis(500) {
        let n = hub
            .drain()
            .iter()
            .filter(|e| matches!(e, WatcherEvent::OutputChanged(p) if p == &path))
            .count();
        if n > 0 {
            output_count += n;
            last_event = Instant::now();
        } else {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    assert!(
        output_count <= 1,
        "rapid writes 没有合并:同一路径又收到 {output_count} 个 OutputChanged"
    );
}

// ============================================================================
// WatcherHub::empty() (#12) — 降级 hub 不创建后台线程,所有操作返回 Err/空
// ============================================================================

#[test]
fn empty_hub_watch_returns_err() {
    let mut hub = configen::watcher::WatcherHub::empty();
    let path = std::path::PathBuf::from("/tmp/this/path/does/not/matter.json");
    let res = hub.watch(&path, configen::watcher::WatchTarget::Schema);
    assert!(res.is_err(), "empty hub 的 watch() 应返回 Err,实际 {res:?}");
    assert!(!hub.is_watching(&path), "注册失败时不该留下 watched 记录");
}

#[test]
fn empty_hub_drain_returns_empty() {
    let mut hub = configen::watcher::WatcherHub::empty();
    let events = hub.drain();
    assert!(
        events.is_empty(),
        "empty hub 的 drain 应返回空 vec,实际 {events:?}"
    );
}

// ============================================================================
// process_watcher_event 对未注册的 output 路径:返回 false 且不 panic
// (实际日志需要 cfg-gated 输出检查,这里只覆盖返回值;日志路径在 #13)
// ============================================================================

#[test]
fn watcher_event_for_unregistered_output_returns_false() {
    use configen::app::ConfigApp;
    use configen::watcher::{WatcherEvent, WatcherHub};
    let mut app = ConfigApp::new_for_test();
    // 把 watcher 替换成真实 watcher(空 fs 不会有事件触发,直接构造即可)
    app.watcher = WatcherHub::new().expect("watcher new should succeed");

    // 发送一个 output 事件,但没有任何 session 注册该 path
    let ghost_path = std::path::PathBuf::from("/tmp/__nonexistent_for_test__/out.json");
    let ev = WatcherEvent::OutputChanged(ghost_path);
    // 不应 panic:should return false because no session matches
    let handled = app.process_watcher_event(&ev);
    assert!(!handled, "未注册 session 应返回 false,实际 {handled}");
}

// ============================================================================
// #8 with_debounce_window 已删除
// ============================================================================
//
// 它生产恒为 `Duration::ZERO`(只有 `new()` 一个调用点,传 0)—— 文档承诺的
// "atomic save 风暴防护"从来没有生效过,`_debounce` / `_last_event` 两个 map
// 在默认路径上恒空。真正的风暴防护是 `drain()` 里的 `DRAIN_BUDGET`,以及
// `pending` 那张按路径合并的 map(atomic save 的 create + rename 两条事件本来
// 就合成一条)。
