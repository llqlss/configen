use configen::io::{
    OutputWriteError, list_history, output_fingerprint, restore_output_from_backup,
    restore_output_from_backup_with_limit, write_output, write_output_checked,
};
use configen::schema::{
    ConfigItem, ConfigSchema, ConfigType, OutputConfig, OutputFormat, ReloadPolicy, SaveMode,
};
use configen::state::AppState;
use serde_json::json;

fn schema_with_history(path: &std::path::Path) -> ConfigSchema {
    ConfigSchema {
        title: None,
        window: None,
        theme: None,
        ui: None,
        font: None,
        post_save: None,
        actions: None,
        repaint_interval_ms: None,
        spacing_scale: None,
        motion: None,
        profiles: Default::default(),
        recipes: Default::default(),
        extends: None,
        configs: vec![ConfigItem::new(
            "value",
            "Value",
            ConfigType::Integer,
            json!(1),
        )],
        groups: None,
        section_order: None,
        output: Some(OutputConfig {
            path: path.to_path_buf(),
            create_parents: true,
            save_mode: SaveMode::Manual,
            auto_save_interval_ms: None,
            reload_policy: ReloadPolicy::None,
            format: OutputFormat::Json,
            history: true,
            history_limit: 3,
        }),
    }
}

#[test]
fn writes_backup_old_output_and_restore_reads_it_back() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("settings.json");
    let mut schema = schema_with_history(&path);
    let mut state = AppState::from_schema(&schema);
    if let Some(output) = schema.output.as_mut() {
        output.history = true;
    }

    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("first write");
    let first = std::fs::read_to_string(&path).expect("first content");
    state.set("value", json!(2));
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("second write");

    let entries = list_history(&path);
    assert_eq!(entries.len(), 1, "old file should be backed up");
    let backup = &entries[0].backup;
    let backup_text = std::fs::read_to_string(backup).expect("backup content");
    assert_eq!(backup_text, first);

    restore_output_from_backup(&path, backup).expect("restore");
    let restored = std::fs::read_to_string(&path).expect("restored content");
    assert_eq!(restored, first);
}

#[test]
fn restoring_keeps_a_backup_of_the_overwritten_output() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("settings.json");
    let schema = schema_with_history(&path);
    let mut state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("first write");
    let first = std::fs::read_to_string(&path).expect("first content");
    state.set("value", json!(2));
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("second write");
    let second = std::fs::read_to_string(&path).expect("second content");
    let backup = list_history(&path)[0].backup.clone();

    restore_output_from_backup(&path, &backup).expect("restore");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
    let texts: Vec<String> = list_history(&path)
        .into_iter()
        .map(|e| std::fs::read_to_string(e.backup).unwrap())
        .collect();
    assert!(
        texts.iter().any(|t| t == &second),
        "restore must back up the output it overwrites: {texts:?}"
    );
}

#[test]
fn history_is_opt_in_and_limit_prunes_old_backups() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("settings.json");
    let schema = schema_with_history(&path);
    let mut state = AppState::from_schema(&schema);

    // history=false: 不产生备份.
    let mut plain = schema.clone();
    if let Some(output) = plain.output.as_mut() {
        output.history = false;
    }
    write_output(&path, &plain, &state, true, OutputFormat::Json).expect("write");
    state.set("value", json!(3));
    write_output(&path, &plain, &state, true, OutputFormat::Json).expect("write");
    assert!(list_history(&path).is_empty());

    // history=true,limit=2: 保留最近一份旧文件.
    let mut limited = schema.clone();
    if let Some(output) = limited.output.as_mut() {
        output.history = true;
        output.history_limit = 2;
    }
    for n in 0..4 {
        state.set("value", json!(n));
        write_output(&path, &limited, &state, true, OutputFormat::Json).expect("write");
    }
    assert!(list_history(&path).len() <= 2);
}

#[test]
fn restoring_with_limit_one_keeps_the_selected_backup() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("settings.json");
    let mut schema = schema_with_history(&path);
    if let Some(output) = schema.output.as_mut() {
        output.history_limit = 1;
    }
    let mut state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("first write");
    state.set("value", json!(2));
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("second write");
    let selected = list_history(&path)
        .first()
        .expect("one backup")
        .backup
        .clone();

    restore_output_from_backup(&path, &selected).expect("restore");
    assert!(
        selected.is_file(),
        "restore must not prune the backup it is restoring"
    );
}

#[test]
fn relative_selected_backup_survives_pruning() {
    let cwd = std::env::current_dir().expect("cwd");
    let dir = tempfile::Builder::new()
        .prefix("configen-history-relative-")
        .tempdir_in(&cwd)
        .expect("tempdir in cwd");
    let path = dir.path().join("settings.json");
    let mut schema = schema_with_history(&path);
    if let Some(output) = schema.output.as_mut() {
        output.history_limit = 1;
    }
    let mut state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("first write");
    state.set("value", json!(2));
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("second write");
    let selected = list_history(&path)
        .first()
        .expect("one backup")
        .backup
        .clone();
    let relative = selected
        .strip_prefix(&cwd)
        .expect("backup is under cwd")
        .to_path_buf();
    assert!(
        !relative.is_absolute(),
        "test must exercise a relative path"
    );

    restore_output_from_backup_with_limit(&path, &relative, 1).expect("restore");
    assert!(
        selected.is_file(),
        "a relative --restore path must protect the selected backup from pruning"
    );
}

#[test]
fn history_is_scoped_by_output_file_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path_a = dir.path().join("out-a.json");
    let path_b = dir.path().join("out-b.json");
    let mut schema_a = schema_with_history(&path_a);
    let mut schema_b = schema_with_history(&path_b);
    if let Some(output) = schema_a.output.as_mut() {
        output.history_limit = 1;
    }
    if let Some(output) = schema_b.output.as_mut() {
        output.history_limit = 1;
    }
    let mut state = AppState::from_schema(&schema_a);

    write_output(&path_a, &schema_a, &state, true, OutputFormat::Json).expect("write a");
    state.set("value", json!(2));
    write_output(&path_a, &schema_a, &state, true, OutputFormat::Json).expect("write a 2");
    let a_entries = list_history(&path_a);
    assert_eq!(a_entries.len(), 1, "a should have one backup");
    assert!(
        a_entries[0]
            .backup
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("out-a.json.")),
        "history must only list backups for this output"
    );

    // b 的备份/裁剪不得影响 a 的备份.
    write_output(&path_b, &schema_b, &state, true, OutputFormat::Json).expect("write b");
    state.set("value", json!(3));
    write_output(&path_b, &schema_b, &state, true, OutputFormat::Json).expect("write b 2");
    assert_eq!(
        list_history(&path_a).len(),
        1,
        "b must not prune a's backup"
    );
    assert_eq!(list_history(&path_b).len(), 1, "b should have one backup");
}

#[test]
fn failed_conflict_does_not_create_history_backup() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("settings.json");
    let schema = schema_with_history(&path);
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("seed");

    let expected = configen::io::output_fingerprint(&path).expect("fingerprint");
    std::fs::write(&path, r#"{"value":99,"external":true}"#).expect("external edit");
    let err = configen::io::write_output_checked(
        &path,
        &schema,
        &state,
        true,
        OutputFormat::Json,
        Some(&expected),
    )
    .expect_err("stale write should conflict");
    assert!(matches!(
        err,
        configen::io::OutputWriteError::Conflict { .. }
    ));
    assert!(
        list_history(&path).is_empty(),
        "a rejected write must not add a history entry"
    );
}

#[cfg(unix)]
#[test]
fn history_directory_is_private_when_created() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("settings.json");
    let schema = schema_with_history(&path);
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("first write");
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("second write");

    let history = dir.path().join(".configen-history");
    let mode = std::fs::metadata(&history)
        .expect("history dir")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o700, "history 目录含 secret 备份,新建时应为 0700");
}

#[test]
fn failed_render_does_not_create_history() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("settings.toml");
    let mut schema = schema_with_history(&path);
    if let Some(output) = schema.output.as_mut() {
        output.format = OutputFormat::Toml;
    }
    let mut state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Toml).expect("first write");

    state.set("value", serde_json::Value::Null);
    let err = write_output(&path, &schema, &state, true, OutputFormat::Toml);
    assert!(err.is_err(), "null 在 TOML 中不可表示,应拒绝写盘");
    assert!(list_history(&path).is_empty(), "渲染失败不应产生历史备份");
}

#[cfg(unix)]
#[test]
fn backup_files_are_private() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("settings.json");
    let schema = schema_with_history(&path);
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("first write");
    // 模拟用户手动把 output 放宽到 0644;备份仍必须是 0600.
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("chmod output");
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("second write");

    let backup = &list_history(&path)[0].backup;
    let mode = std::fs::metadata(backup)
        .expect("backup metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "备份可能含 secret,应为 0600");
}

#[test]
fn conflict_does_not_create_history_backup() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("settings.json");
    let schema = schema_with_history(&path);
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("initial write");
    let fingerprint = output_fingerprint(&path).expect("fingerprint");

    // 模拟外部程序在保存前改了文件.
    std::fs::write(&path, "{\"external\":true}\n").expect("external write");
    let err = write_output_checked(
        &path,
        &schema,
        &state,
        true,
        OutputFormat::Json,
        Some(&fingerprint),
    )
    .expect_err("stale fingerprint must be rejected");
    assert!(matches!(err, OutputWriteError::Conflict { .. }));
    assert!(list_history(&path).is_empty(), "冲突写入不应留下备份");
}
#[test]
fn restore_aborts_when_current_output_cannot_be_backed_up() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("settings.json");
    let schema = schema_with_history(&path);
    let mut state = AppState::from_schema(&schema);

    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("first write");
    state.set("value", json!(2));
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("second write");
    let before = std::fs::read_to_string(&path).expect("content before restore");

    let selected = list_history(&path)
        .first()
        .expect("one backup")
        .backup
        .clone();
    let copy = dir.path().join("selected.bak");
    std::fs::copy(&selected, &copy).expect("copy selected backup");

    let history = dir.path().join(".configen-history");
    std::fs::remove_dir_all(&history).expect("remove history dir");
    std::fs::write(&history, b"not a directory").expect("replace history with file");

    let err = restore_output_from_backup_with_limit(&path, &copy, 3)
        .expect_err("backup failure must abort restore");
    assert!(
        err.to_string().contains("恢复前备份"),
        "unexpected error: {err}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).expect("content after failed restore"),
        before,
        "failed restore must leave the current output untouched"
    );
}

/// history 已开启但备份目录无法创建时,不能继续覆盖当前 output.
///
/// 备份失败被 `.ok()` 吞掉的话,用户以为 history 在工作,实际最后一次旧版本
/// 已经永久丢失;这里要求保存直接失败,且原文件保持原样.
#[test]
fn write_aborts_when_history_backup_fails() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("settings.json");
    let mut schema = schema_with_history(&path);
    if let Some(output) = schema.output.as_mut() {
        output.history = false;
    }
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Json).expect("initial write");
    let before = std::fs::read_to_string(&path).expect("before content");

    // 用同名文件占住 `.configen-history`,让 create_dir_all 失败.
    std::fs::write(dir.path().join(".configen-history"), b"not a dir").unwrap();
    if let Some(output) = schema.output.as_mut() {
        output.history = true;
    }
    let mut changed = state.clone();
    changed.set("value", json!(2));

    let err = write_output(&path, &schema, &changed, true, OutputFormat::Json)
        .expect_err("备份失败时应取消写盘");
    assert!(
        matches!(err, OutputWriteError::HistoryBackup { .. }),
        "错误类型应为 HistoryBackup,实际 {err:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).expect("after content"),
        before,
        "写盘被取消,原文件不能被改动"
    );
}

/// TOML 写盘也要在备份失败时停下,不能只有 JSON 路径有保护.
#[test]
fn toml_write_aborts_when_history_backup_fails() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("settings.toml");
    let mut schema = schema_with_history(&path);
    if let Some(output) = schema.output.as_mut() {
        output.history = false;
        output.format = OutputFormat::Toml;
    }
    let state = AppState::from_schema(&schema);
    write_output(&path, &schema, &state, true, OutputFormat::Toml).expect("initial write");
    let before = std::fs::read_to_string(&path).expect("before content");

    std::fs::write(dir.path().join(".configen-history"), b"not a dir").unwrap();
    if let Some(output) = schema.output.as_mut() {
        output.history = true;
    }
    let mut changed = state.clone();
    changed.set("value", json!(2));

    let err = write_output(&path, &schema, &changed, true, OutputFormat::Toml)
        .expect_err("TOML 备份失败时也应取消写盘");
    assert!(
        matches!(err, OutputWriteError::HistoryBackup { .. }),
        "错误类型应为 HistoryBackup,实际 {err:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).expect("after content"),
        before,
        "写盘被取消,原 TOML 文件不能被改动"
    );
}
