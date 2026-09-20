//! 内置示例 schema 的写盘缺陷回归测试.
//!
//! 这两个缺陷只在「4 级查找全部落空 → 回退内置 schema」这条路径上触发,所以
//! 在开发机上(仓库里放着自己的 schema)一直不会被发现,是分发之后才暴露的一类问题.
//!
//! 1. **路径未展开 `~`**:`default_schema()` 直接构造 `OutputConfig`,不经过
//!    `validate_output`,于是 `~/.config/...` 保持字面量;而 `io::write_output` 的
//!    `create_dir_all` 不认 `~`,会在进程 cwd 下建出一个字面 `~` 目录.
//! 2. **启动即写盘**:`new_with_state` 在 auto 模式下把 session 标成 dirty,
//!    于是用户什么都没做,磁盘上就多出一个 output 文件.

use std::path::PathBuf;

use configen::app::SchemaSession;
use configen::io::SchemaSource;
use configen::schema::{SaveMode, default_schema};
use configen::state::AppState;

/// 内置 schema 的 output 路径必须已展开 `~`.
#[test]
fn default_schema_output_path_is_tilde_expanded() {
    let path = default_schema()
        .output
        .expect("内置 schema 必须带 output")
        .path;
    assert!(
        !path.to_string_lossy().contains('~'),
        "内置 output 路径不能含字面量 `~`,实际:{}",
        path.display()
    );
    assert!(
        path.is_absolute(),
        "展开后必须是绝对路径,实际:{}",
        path.display()
    );
}

/// 内置 schema 启动时不能是 dirty —— 否则 auto 模式会在用户什么都没做时写盘.
#[test]
fn builtin_schema_session_starts_clean() {
    let schema = default_schema();
    let output_path = schema.output.as_ref().map(|o| o.path.clone());
    let state = AppState::from_schema(&schema);
    let session = SchemaSession::new_with_state(schema, SchemaSource::Builtin, output_path, state);
    assert!(
        !session.dirty,
        "内置 schema 启动时不能 dirty —— auto 模式会因此立刻写盘"
    );
}

/// 对照:用户自己的 schema(File 来源)在 auto 模式下,**output 还不存在**时要启动即写盘.
///
/// 这是有意的行为 —— 让用户第一次运行就有一个初始 output 文件可看.
/// 这条测试防的是「为了修内置 schema 的写盘,顺手把整个 first_flush 关掉」.
#[test]
fn file_schema_session_starts_dirty_when_output_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.json"); // 故意不创建
    let mut schema = default_schema();
    let output = schema.output.as_mut().expect("内置 schema 必须带 output");
    output.path = out.clone();
    output.save_mode = SaveMode::Auto;

    let state = AppState::from_schema(&schema);
    let session = SchemaSession::new_with_state(
        schema,
        SchemaSource::File(PathBuf::from("/tmp/configen-test-schema.json")),
        Some(out),
        state,
    );
    assert!(
        session.dirty,
        "output 还不存在时,auto 模式应启动即写盘(用户的第一个初始文件)"
    );
}

/// output **已存在** → 不 dirty.
///
/// 启动期 dirty 的用意是「让用户第一次运行就有一个初始文件可看」,只对文件不存在时成立.
/// 不判存在性的话每次启动都会把已有文件原样重写:内容一模一样,mtime 却动了 ——
/// 下游 watch 这个文件的工具(构建脚本 / 另一个进程)会被无谓地唤醒.
#[test]
fn file_schema_session_stays_clean_when_output_already_exists() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.json");
    std::fs::write(&out, "{}").unwrap();
    let mut schema = default_schema();
    let output = schema.output.as_mut().expect("内置 schema 必须带 output");
    output.path = out.clone();
    output.save_mode = SaveMode::Auto;

    let state = AppState::from_schema(&schema);
    let session = SchemaSession::new_with_state(
        schema,
        SchemaSource::File(PathBuf::from("/tmp/configen-test-schema.json")),
        Some(out),
        state,
    );
    assert!(
        !session.dirty,
        "output 已存在时不该在启动期重写用户文件 —— 用户没改任何东西"
    );
}
