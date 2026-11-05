//! 进程级 HOME 隔离:验证 `font.path` 里的 `~` 在运行期会被展开.
//!
//! lint 侧已经 `expand_tilde`;运行期若直接 `fs::read` 会读字面量 `~/...`,
//! 文件明明存在也会静默回落内置字体.本测试把 HOME 指到临时目录,放一份真实
//! 字体进去,确保运行期与 lint 同源.
//!
//! 改 HOME 是进程级状态,所以单独一个测试二进制(理由见 `env_isolated_test.rs`).

use std::path::PathBuf;

use font_kit::family_name::FamilyName;
use font_kit::handle::Handle;
use font_kit::properties::Properties;
use font_kit::source::SystemSource;

#[test]
fn font_path_expands_tilde_at_runtime() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();

    // 从系统字体里取一份真实字节写进假 HOME,不依赖具体字体名.
    let handle = SystemSource::new()
        .select_best_match(&[FamilyName::SansSerif], &Properties::new())
        .expect("系统至少有一个无衬线字体");
    let bytes = match handle {
        Handle::Path { path, .. } => std::fs::read(path).unwrap(),
        Handle::Memory { bytes, .. } => bytes.to_vec(),
    };
    std::fs::write(home.join("font.ttf"), bytes).unwrap();

    let old_home = std::env::var_os("HOME");
    unsafe { std::env::set_var("HOME", &home) };
    let cfg = configen::schema::FontConfig {
        path: Some(PathBuf::from("~/font.ttf")),
        ..Default::default()
    };
    let loaded = configen::fonts::load_user_font(&cfg);
    match old_home {
        Some(v) => unsafe { std::env::set_var("HOME", v) },
        None => unsafe { std::env::remove_var("HOME") },
    }

    assert!(loaded.is_some(), "font.path 的 ~ 应在运行期展开");
    assert!(loaded.unwrap().0.starts_with("user_path_"));
}
