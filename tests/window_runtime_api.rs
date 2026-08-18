//! `ConfigApp` 上 4 个运行时窗口 API 的单元测试.
//!
//! 覆盖:
//! - `set_window_min_size` / `set_window_resizable` / `set_window_always_on_top`
//!   各自发出对应的 viewport 命令,更新 `previous_*` 状态字段.
//! - `set_window_position(Preset)` 不立即发命令,而是塞回 `startup_window_preset`
//!   等下次 ui() 首帧由 `apply_startup_window_position` 兜底.
//! - `set_window_position(Coords)` 立刻发 OuterPosition.
//! - `set_window_position(MonitorDefault)` 不发任何命令.

use configen::app::ConfigApp;
use configen::schema::WindowPositionUpdate;

#[test]
fn set_window_min_size_emits_min_inner_size_cmd() {
    let mut app = ConfigApp::new_for_test();
    app.set_window_min_size(400.0, 300.0);
    let cmds = std::mem::take(&mut app.pending_viewport_cmds);
    assert_eq!(cmds.len(), 1, "exactly one MinInnerSize cmd");
    match cmds.first().expect("cmd") {
        egui::ViewportCommand::MinInnerSize(s) => {
            assert_eq!(s.x, 400.0);
            assert_eq!(s.y, 300.0);
        }
        other => panic!("expected MinInnerSize, got {other:?}"),
    }
    assert_eq!(app.previous_min_size, Some((400.0, 300.0)));
}

#[test]
fn set_window_min_size_ignores_invalid_input() {
    let mut app = ConfigApp::new_for_test();
    app.set_window_min_size(-1.0, 300.0); // 负数
    app.set_window_min_size(f32::NAN, 300.0); // 非有限
    app.set_window_min_size(f32::INFINITY, 300.0); // 无穷大
    assert!(app.pending_viewport_cmds.is_empty());
    assert_eq!(app.previous_min_size, None);
}

#[test]
fn set_window_resizable_emits_resizable_cmd() {
    let mut app = ConfigApp::new_for_test();
    app.set_window_resizable(false);
    let cmds = std::mem::take(&mut app.pending_viewport_cmds);
    assert_eq!(cmds.len(), 1);
    match cmds.first().expect("cmd") {
        egui::ViewportCommand::Resizable(v) => assert!(!*v),
        other => panic!("expected Resizable, got {other:?}"),
    }
    assert_eq!(app.previous_resizable, Some(false));
}

#[test]
fn set_window_always_on_top_emits_window_level_cmd() {
    let mut app = ConfigApp::new_for_test();
    app.set_window_always_on_top(true);
    let cmds = std::mem::take(&mut app.pending_viewport_cmds);
    assert_eq!(cmds.len(), 1);
    match cmds.first().expect("cmd") {
        egui::ViewportCommand::WindowLevel(level) => {
            assert!(matches!(level, egui::WindowLevel::AlwaysOnTop));
        }
        other => panic!("expected WindowLevel, got {other:?}"),
    }
    assert_eq!(app.previous_always_on_top, Some(true));

    // 关掉置顶 → WindowLevel::Normal.
    app.set_window_always_on_top(false);
    let cmds = std::mem::take(&mut app.pending_viewport_cmds);
    assert_eq!(cmds.len(), 1);
    match cmds.first().expect("cmd") {
        egui::ViewportCommand::WindowLevel(level) => {
            assert!(matches!(level, egui::WindowLevel::Normal));
        }
        other => panic!("expected WindowLevel::Normal, got {other:?}"),
    }
    assert_eq!(app.previous_always_on_top, Some(false));
}

#[test]
fn set_window_position_with_coords_emits_outer_position_immediately() {
    let mut app = ConfigApp::new_for_test();
    app.set_window_position(WindowPositionUpdate::Coords(100.0, 200.0));
    let cmds = std::mem::take(&mut app.pending_viewport_cmds);
    assert_eq!(cmds.len(), 1);
    match cmds.first().expect("cmd") {
        egui::ViewportCommand::OuterPosition(p) => {
            assert_eq!(p.x, 100.0);
            assert_eq!(p.y, 200.0);
        }
        other => panic!("expected OuterPosition, got {other:?}"),
    }
    // Coord 模式下 startup_window_preset 不被覆盖(保持 None).
    assert_eq!(app.startup_window_preset, None);
}

#[test]
fn set_window_position_with_coords_ignores_invalid_input() {
    let mut app = ConfigApp::new_for_test();
    app.set_window_position(WindowPositionUpdate::Coords(-1.0, 100.0));
    app.set_window_position(WindowPositionUpdate::Coords(f32::NAN, 100.0));
    app.set_window_position(WindowPositionUpdate::Coords(100.0, f32::INFINITY));
    assert!(app.pending_viewport_cmds.is_empty());
}

#[test]
fn set_window_position_with_preset_defers_to_next_frame() {
    use configen::schema::WindowPositionPreset;
    let mut app = ConfigApp::new_for_test();
    app.set_window_position(WindowPositionUpdate::Preset(WindowPositionPreset::TopRight));
    // Preset 不立即发命令,只是塞进 startup_window_preset 等首帧 monitor_size 可用时推导.
    assert!(app.pending_viewport_cmds.is_empty());
    assert_eq!(
        app.startup_window_preset,
        Some(WindowPositionPreset::TopRight)
    );
}

#[test]
fn set_window_position_with_monitor_default_emits_nothing() {
    let mut app = ConfigApp::new_for_test();
    app.set_window_position(WindowPositionUpdate::MonitorDefault);
    assert!(app.pending_viewport_cmds.is_empty());
    assert_eq!(app.startup_window_preset, None);
}
