//! 原生窗口几何的跨启动保留.
//!
//! 规则一句话:**schema 没写 `window` 段时**,尺寸与位置跟着 `remember_ui_state`
//! 一起落盘;写了就整段归 schema(ADR 0004),存档里那份不参与.
//!
//! 用内存版 `Storage`,eframe 的存档格式是它自己的事.纯几何的边界(屏幕外 / 超大 /
//! 非法值)在 `src/app/window_geometry.rs` 的单元测试里,这里只验"谁说了算".

use configen::app::ConfigApp;
use configen::schema::UiConfig;
use eframe::Storage as _;

#[derive(Default)]
struct MemStorage(std::collections::HashMap<String, String>);

impl eframe::Storage for MemStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_string(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

fn with_remember(mut app: ConfigApp, on: bool) -> ConfigApp {
    app.manifest.ui = Some(UiConfig {
        remember_ui_state: on,
        ..Default::default()
    });
    app
}

/// 造一个 schema 里**没写** `window` 段的 app —— 这是窗口几何该被记住的那一档.
fn app_without_window_section(remember: bool) -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    app.sessions
        .get_mut(configen::app::LEGACY_SCHEMA_ID)
        .expect("legacy session")
        .schema
        .window = None;
    with_remember(app, remember)
}

fn geo(w: f32, h: f32, x: f32, y: f32) -> configen::app::window_geometry::WindowGeometry {
    configen::app::window_geometry::WindowGeometry {
        inner_size: (w, h),
        outer_size: None,
        position: (x, y),
    }
}

/// 存一次再重启,几何要原样到 `pending_window_geometry` 里(等首帧发出去).
#[test]
fn geometry_survives_a_restart_when_the_schema_has_no_window_section() {
    let mut storage = MemStorage::default();

    let mut app = app_without_window_section(true);
    app.last_window_geometry = Some(geo(900.0, 700.0, 120.0, 90.0));
    eframe::App::save(&mut app, &mut storage);

    let mut restarted = app_without_window_section(true);
    restarted.restore_window_geometry(Some(&storage));

    assert_eq!(
        restarted.pending_window_geometry,
        Some(geo(900.0, 700.0, 120.0, 90.0))
    );
}

/// schema 写了 `window` 段 → 整段归 schema,存档里那份不许插一脚.
#[test]
fn a_schema_window_section_beats_the_stored_geometry() {
    let mut storage = MemStorage::default();
    let mut app = app_without_window_section(true);
    app.last_window_geometry = Some(geo(900.0, 700.0, 120.0, 90.0));
    eframe::App::save(&mut app, &mut storage);

    // 这份 schema 有 window 段 —— `new_for_test` 的内置 schema 本来就有.
    let mut restarted = with_remember(ConfigApp::new_for_test(), true);
    restarted.restore_window_geometry(Some(&storage));

    assert_eq!(
        restarted.pending_window_geometry, None,
        "schema 说了算时,上次几何不该被恢复"
    );
}

/// 开关关着 → 不读也不写.写的那一侧也要验:只写不读等于替所有人生成了这个文件,
/// 而 `remember_ui_state` 缺省 false 的整个理由就是不这么干.
#[test]
fn the_switch_off_means_neither_write_nor_restore() {
    let mut storage = MemStorage::default();
    let mut app = app_without_window_section(false);
    app.last_window_geometry = Some(geo(900.0, 700.0, 120.0, 90.0));
    eframe::App::save(&mut app, &mut storage);
    assert!(
        storage.get_string("configen.window").is_none(),
        "开关关着,窗口几何不该被写进存档"
    );

    // 反过来:别人(或上一个开着开关的工作区)留下的那份,关着开关时也不该被读.
    let mut storage = MemStorage::default();
    let mut on = app_without_window_section(true);
    on.last_window_geometry = Some(geo(900.0, 700.0, 120.0, 90.0));
    eframe::App::save(&mut on, &mut storage);

    let mut restarted = app_without_window_section(false);
    restarted.restore_window_geometry(Some(&storage));
    assert_eq!(restarted.pending_window_geometry, None);
}

/// 从没存过的新用户 / 拿不到存档目录 → 什么都不恢复,不 panic.
#[test]
fn nothing_stored_restores_nothing() {
    let mut app = app_without_window_section(true);
    app.restore_window_geometry(Some(&MemStorage::default()));
    assert_eq!(app.pending_window_geometry, None);

    let mut app = app_without_window_section(true);
    app.restore_window_geometry(None);
    assert_eq!(app.pending_window_geometry, None);
}
