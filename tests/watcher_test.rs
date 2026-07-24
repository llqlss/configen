use std::fs;
use std::time::{Duration, Instant};

use configen::watcher::{WatcherEvent, WatcherHub, WatchTarget};

/// 准备一个 canonicalize 过的临时文件路径;macOS 上 FSEvents 给出 symlink-resolve
/// 后的路径,所以所有 watch / 比较都得用 canonicalize 后的版本对齐.
fn touch_canon(dir: &tempfile::TempDir, name: &str) -> std::path::PathBuf {
    let raw = dir.path().join(name);
    fs::write(&raw, "{}").unwrap();
    raw.canonicalize().unwrap()
}

/// drain 上最多等到 timeout,返回第一个符合 pred 的事件;超时 None.
fn wait_for<F: Fn(&WatcherEvent) -> bool>(
    hub: &mut WatcherHub,
    timeout: Duration,
    pred: F,
) -> Option<WatcherEvent> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let drained = hub.drain();
        for ev in drained {
            if pred(&ev) {
                return Some(ev);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

#[test]
fn watcher_new_succeeds() {
    let _hub = WatcherHub::new().expect("WatcherHub::new should succeed on supported platforms");
}

#[test]
fn watcher_writes_produce_schema_event() {
    let dir = tempfile::tempdir().unwrap();
    let path = touch_canon(&dir, "schema.json");
    let mut hub = WatcherHub::new().unwrap();
    hub.watch(&path, WatchTarget::Schema).unwrap();
    // 让平台 watcher 真正完成注册
    std::thread::sleep(Duration::from_millis(150));
    fs::write(&path, r#"{"x":1}"#).unwrap();
    let ev = wait_for(&mut hub, Duration::from_secs(5), |e| {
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
    std::thread::sleep(Duration::from_millis(150));
    fs::write(&path, r#"{"v":2}"#).unwrap();
    let ev = wait_for(&mut hub, Duration::from_secs(5), |e| {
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
    std::thread::sleep(Duration::from_millis(150));
    fs::write(&path, r#"{"a":1}"#).unwrap();
    assert!(
        wait_for(&mut hub, Duration::from_secs(5), |e| {
            matches!(e, WatcherEvent::SchemaChanged(_))
        })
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
    assert!(leftover.is_empty(), "unwatch 后仍有 SchemaChanged 事件:{leftover:?}");
}

#[test]
fn watcher_drain_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = touch_canon(&dir, "drain.json");
    let mut hub = WatcherHub::new().unwrap();
    hub.watch(&path, WatchTarget::Output).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    fs::write(&path, r#"{"v":3}"#).unwrap();
    let first = wait_for(&mut hub, Duration::from_secs(5), |e| {
        matches!(e, WatcherEvent::OutputChanged(p) if p == &path)
    });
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
    std::thread::sleep(Duration::from_millis(150));
    for i in 0..5 {
        fs::write(&path, format!(r#"{{"i":{i}}}"#)).unwrap();
    }
    let _ = wait_for(&mut hub, Duration::from_secs(5), |_| true);
    std::thread::sleep(Duration::from_millis(150));
    let events: Vec<WatcherEvent> = hub.drain();
    let output_count = events
        .iter()
        .filter(|e| matches!(e, WatcherEvent::OutputChanged(p) if p == &path))
        .count();
    assert!(
        output_count <= 1,
        "rapid writes 没有合并:同一路径收到 {output_count} 个 OutputChanged"
    );
}
