//! `configen doctor`:把"为什么没生效"的原因一次列出来(只读、不执行 action).
//!
//! 只做静态检查:schema 查找、manifest、output 可写/可解析、lint、action 可执行文件、
//! 时区、版本.不 spawn 任何命令,也不写盘.

use std::path::{Path, PathBuf};

use serde_json::json;

use crate::schema::action::ActionTrigger;

#[derive(Debug, Default)]
struct OutputInfo {
    path: Option<PathBuf>,
    format: String,
    exists: bool,
    parent_exists: bool,
    writable: Option<bool>,
    parse: Option<String>,
    note: Option<String>,
    history_dir: Option<PathBuf>,
    history_writable: Option<bool>,
    history_count: Option<usize>,
    history_note: Option<String>,
}

#[derive(Debug, Default)]
struct ActionInfo {
    load: usize,
    save: usize,
    click: usize,
    post_save: bool,
    missing: Vec<String>,
    trusted: bool,
    disabled: bool,
}

fn locate_level(path: &Path) -> String {
    let expanded = crate::schema::expand_tilde(path);
    if let Ok(cwd) = std::env::current_dir() {
        let direct = cwd.join("schema.json");
        let direct_toml = cwd.join("schema.toml");
        if expanded == direct || expanded == direct_toml {
            return "cwd".into();
        }
        let manifest = cwd.join("manifest").with_extension("json");
        let manifest_toml = cwd.join("manifest").with_extension("toml");
        if expanded == manifest || expanded == manifest_toml {
            return "cwd".into();
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && expanded.starts_with(dir)
    {
        return "exe_dir".into();
    }
    if let Some(home) = dirs::home_dir()
        && expanded.starts_with(home.join("configen"))
    {
        return "home".into();
    }
    if let Ok(env) = std::env::var("CONFIGEN_SCHEMA")
        && expanded == crate::schema::expand_tilde(Path::new(&env))
    {
        return "env".into();
    }
    "explicit".into()
}

fn probe_dir_writable(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let probe = dir.join(format!(
        ".configen-doctor-{}-{stamp}.tmp",
        std::process::id()
    ));
    match std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub(super) fn parent_or_dot(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub(super) fn nearest_existing_dir(mut path: &Path) -> &Path {
    while !path.exists() {
        match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => path = parent,
            _ => return Path::new("."),
        }
    }
    path
}

fn check_output(schema: &crate::schema::ConfigSchema, schema_path: Option<&Path>) -> OutputInfo {
    let mut info = OutputInfo::default();
    let Some(out) = schema.output.as_ref() else {
        info.note = Some("schema 没有 output 段".into());
        return info;
    };
    let expanded = crate::schema::expand_tilde(&out.path);
    let resolved = if expanded.is_absolute() {
        expanded
    } else {
        schema_path
            .and_then(|p| p.parent())
            .unwrap_or_else(|| Path::new("."))
            .join(expanded)
    };
    info.path = Some(resolved.clone());
    info.format = match out.format {
        crate::schema::OutputFormat::Json => "json".into(),
        crate::schema::OutputFormat::Toml => "toml".into(),
    };
    info.exists = resolved.exists();
    let parent = parent_or_dot(&resolved);
    info.parent_exists = parent.exists();
    if resolved.is_dir() {
        info.note = Some("output 路径是目录".into());
        return info;
    }
    if info.parent_exists {
        // 用一个临时探测文件判断目录可写,不触碰 output 本身.
        if probe_dir_writable(parent) {
            info.writable = Some(true);
        } else {
            info.writable = Some(false);
            info.note = Some("父目录不可写".into());
        }
    } else {
        if out.create_parents {
            if probe_dir_writable(nearest_existing_dir(parent)) {
                info.writable = Some(true);
                info.note = Some("父目录不存在,首次保存会创建".into());
            } else {
                info.writable = Some(false);
                info.note = Some("父目录不存在,且上级目录不可写".into());
            }
        } else {
            info.writable = Some(false);
            info.note = Some("父目录不存在".into());
        }
    }
    // 扩展名与 format 不一致时给出提示:`.toml` 配 JSON format 会写出
    // TOML 扩展名的 JSON,肉眼很难第一时间发现.只对明确的 .json/.toml 提示,
    // 其它扩展名(或没有扩展名)不猜.
    let ext = resolved
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    let expected = match out.format {
        crate::schema::OutputFormat::Json => "json",
        crate::schema::OutputFormat::Toml => "toml",
    };
    if let Some(ext) = ext
        && (ext == "json" || ext == "toml")
        && ext != expected
    {
        let msg = format!("output 扩展名 .{ext} 与 format {expected} 不一致");
        info.note = Some(match info.note.take() {
            Some(note) => format!("{note};{msg}"),
            None => msg,
        });
    }
    // GUI 启动会拒绝 output == schema,但历史 schema 里可能已经写成这样;
    // doctor 必须能把这个危险配置直接指出来,而不是只说"可写".
    if let Some(sp) = schema_path
        && crate::watcher::canonicalize_path(&resolved) == crate::watcher::canonicalize_path(sp)
    {
        let msg = "output 与 schema 是同一个文件,保存会覆盖 schema".to_string();
        info.note = Some(match info.note.take() {
            Some(note) => format!("{note};{msg}"),
            None => msg,
        });
    }
    if info.exists {
        match crate::io::read_output(&resolved, schema, out.format) {
            Ok(map) => info.parse = Some(format!("ok ({} 个已声明键)", map.len())),
            Err(e) => info.parse = Some(format!("失败:{e}")),
        }
    } else {
        info.parse = Some("文件不存在,首次保存会创建".into());
    }
    if out.history {
        let hd = crate::io::history_dir(&resolved);
        info.history_count = Some(crate::io::list_history(&resolved).len());
        let writable = if hd.is_dir() {
            probe_dir_writable(&hd)
        } else if hd.exists() {
            info.history_note = Some("history 路径不是目录".into());
            false
        } else {
            let parent = parent_or_dot(&resolved);
            if !parent.exists() && out.create_parents {
                if probe_dir_writable(nearest_existing_dir(parent)) {
                    info.history_note = Some("父目录不存在,首次保存后才会创建历史目录".into());
                    true
                } else {
                    false
                }
            } else if probe_dir_writable(parent) {
                info.history_note = Some("目录不存在,首次写盘时创建".into());
                true
            } else {
                false
            }
        };
        info.history_writable = Some(writable);
        #[cfg(unix)]
        if hd.is_dir() {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = std::fs::metadata(&hd) {
                let mode = meta.permissions().mode() & 0o777;
                if mode & 0o077 != 0 {
                    info.history_note = Some(format!("目录权限过宽 (0o{mode:03o});建议 chmod 700"));
                }
            }
        }
        info.history_dir = Some(hd);
    }
    info
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn command_exists(cmd: &str, cwd: Option<&Path>) -> bool {
    if cmd.is_empty() || cmd.contains('$') || cmd.contains('{') {
        // 占位符要运行时才知道;doctor 不执行也不猜.
        return true;
    }
    // 非 shell 模式按文档不解析 `~`;这里也不展开,否则 doctor 会放行一个
    // 真正 spawn 时必然找不到的可执行文件.相对路径仍按 action cwd 解析.
    let path = Path::new(cmd);
    if path.components().count() > 1 {
        // 相对可执行文件按 action 的 cwd 解析;cwd 本身可能带占位符,
        // 那种情况无法静态判断,按「可能可执行」处理,避免误报.
        return match cwd {
            Some(base)
                if base.to_string_lossy().contains('$') || base.to_string_lossy().contains('{') =>
            {
                true
            }
            Some(base) => {
                let base = crate::schema::expand_tilde(base);
                is_executable_file(&base.join(path))
            }
            None => is_executable_file(path),
        };
    }
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| {
                let candidate = dir.join(cmd);
                is_executable_file(&candidate)
            })
        })
        .unwrap_or(false)
}

fn check_command(cmd: &crate::schema::ShellCommand, cwd: Option<&Path>, missing: &mut Vec<String>) {
    if cmd.shell {
        let sh = if cfg!(windows) { "cmd" } else { "sh" };
        if !command_exists(sh, None) {
            missing.push(sh.to_string());
        }
        return;
    }
    if !command_exists(&cmd.command, cwd) {
        missing.push(cmd.command.clone());
    }
}

fn check_action_command(
    cmd: &crate::schema::action::ActionCommand,
    cwd: Option<&Path>,
    missing: &mut Vec<String>,
) {
    check_command(&cmd.shell, cwd, missing);
}

fn check_actions(schema: &crate::schema::ConfigSchema) -> ActionInfo {
    let mut info = ActionInfo::default();
    if let Some(book) = schema.actions.as_ref() {
        for spec in book.values().filter(|s| s.enabled) {
            match spec.trigger {
                ActionTrigger::Click => info.click += 1,
                ActionTrigger::Save => info.save += 1,
                ActionTrigger::Load => info.load += 1,
            }
            for cmd in &spec.commands {
                check_action_command(cmd, spec.policy.cwd.as_deref(), &mut info.missing);
            }
        }
    } else {
        // 兼容尚未归一化的旧 schema(正常 parse 后不会走到这里).
        for item in schema.all_items() {
            let Some(actions) = item.actions.as_ref() else {
                continue;
            };
            for action in actions {
                info.click += 1;
                for cmd in &action.commands {
                    check_command(cmd, None, &mut info.missing);
                }
            }
        }
    }
    // `post_save` 不进入 ActionBook(它发生在写盘之后,不是 Click/Save/Load 触发),
    // 所以无论有没有 book 都要单独检查.早退会让带 actions 的 schema 静默漏掉
    // post_save 里写错的命令.
    if let Some(ps) = schema.post_save.as_ref().filter(|p| p.enabled) {
        info.post_save = true;
        // 旧 schema 的计数口径把 post_save 命令算作 save;有 book 时 save 已按
        // ActionBook 统计,不重复累加.
        if schema.actions.is_none() {
            info.save += ps.commands.len();
        }
        for cmd in &ps.commands {
            check_command(cmd, None, &mut info.missing);
        }
    }
    info.missing.sort();
    info.missing.dedup();
    info
}

fn render_text(
    schema_path: Option<&Path>,
    source: &str,
    warning: Option<&crate::schema::SchemaLoadWarning>,
    manifest: Option<(
        &crate::schema::Manifest,
        Option<&Path>,
        Option<&crate::schema::ManifestError>,
    )>,
    lint: Option<&crate::cli::LintReport>,
    output: &OutputInfo,
    actions: &ActionInfo,
) -> String {
    let mut out = String::new();
    match schema_path {
        Some(p) => out.push_str(&format!(
            "schema: {} ({} 命中)\n",
            p.display(),
            locate_level(p)
        )),
        None => out.push_str("schema: 未找到,使用内置默认\n"),
    }
    out.push_str(&format!("source: {source}\n"));
    if let Some(w) = warning {
        out.push_str(&format!(
            "parse: warning {:?} {}\n",
            w.kind,
            w.detail.render(crate::i18n::Lang::Zh)
        ));
    } else {
        out.push_str("parse: ok\n");
    }
    match manifest {
        Some((m, p, err)) => {
            out.push_str(&format!(
                "manifest: {} ({} 个 schema)\n",
                p.map(|p| p.display().to_string())
                    .unwrap_or_else(|| "<unknown>".into()),
                m.schemas.len()
            ));
            if let Some(e) = err {
                out.push_str(&format!("manifest warning: {e:?}\n"));
            }
        }
        None => out.push_str("manifest: 未找到\n"),
    }
    match lint {
        Some(r) => out.push_str(&format!(
            "lint: {} error, {} warning\n",
            r.errors.len(),
            r.warnings.len()
        )),
        None => out.push_str("lint: 内置 schema,跳过\n"),
    }
    match output.path.as_ref() {
        Some(p) => {
            out.push_str(&format!(
                "output: {} ({}, {})\n",
                p.display(),
                output.format,
                if output.exists {
                    "已存在"
                } else {
                    "不存在"
                }
            ));
            if let Some(w) = output.writable {
                out.push_str(&format!("writable: {}\n", if w { "yes" } else { "no" }));
            }
            if let Some(parse) = output.parse.as_ref() {
                out.push_str(&format!("output parse: {parse}\n"));
            }
            if let Some(note) = output.note.as_ref() {
                out.push_str(&format!("output note: {note}\n"));
            }
            if let Some(dir) = output.history_dir.as_ref() {
                out.push_str(&format!(
                    "history: {} ({} backups, writable: {})\n",
                    dir.display(),
                    output.history_count.unwrap_or(0),
                    output
                        .history_writable
                        .map(|w| if w { "yes" } else { "no" })
                        .unwrap_or("n/a")
                ));
                if let Some(note) = output.history_note.as_ref() {
                    out.push_str(&format!("history note: {note}\n"));
                }
            }
        }
        None => out.push_str("output: 未配置\n"),
    }
    out.push_str(&format!(
        "actions: load {}, save {}, click {}{}\n",
        actions.load,
        actions.save,
        actions.click,
        if actions.post_save {
            " (post_save 已启用)"
        } else {
            ""
        }
    ));
    if !actions.missing.is_empty() {
        out.push_str(&format!(
            "actions missing: {}\n",
            actions.missing.join(", ")
        ));
    } else {
        out.push_str("actions executable: ok (静态 PATH/可执行位检查,未执行)\n");
    }
    out.push_str(if actions.disabled {
        "actions trust: disabled (--no-actions or CONFIGEN_NO_ACTIONS)\n"
    } else if actions.trusted {
        "actions trust: trusted (explicit source, --trust-actions, or CONFIGEN_TRUST_ACTIONS)\n"
    } else {
        "actions trust: denied for implicit discovery; GUI skips load/save actions (use --schema, --trust-actions, or CONFIGEN_TRUST_ACTIONS=1)\n"
    });
    out.push_str(&format!(
        "timezone: {}\n",
        std::env::var("TZ").unwrap_or_else(|_| "system".into())
    ));
    out.push_str(&format!("version: {}\n", crate::info::VERSION));
    out
}

/// 返回进程退出码:0 检查完成,2 schema 读不到或解析失败.
pub fn run_doctor(
    schema_arg: Option<&Path>,
    json: bool,
    trust_actions: bool,
    no_actions: bool,
) -> i32 {
    let expanded = schema_arg.map(crate::schema::expand_tilde);
    let (schema, source, warning) = match expanded.as_deref() {
        Some(p) => crate::io::load_schema_for(p),
        None => crate::io::load_schema_with_warning(),
    };
    if let Some(w) = warning.as_ref() {
        let action = match w.kind {
            crate::schema::SchemaLoadWarningKind::Read => "读取",
            crate::schema::SchemaLoadWarningKind::Parse
            | crate::schema::SchemaLoadWarningKind::PathConflict => "解析",
            _ => "",
        };
        if !action.is_empty() {
            crate::cli::write_stderr(&format!(
                "{action} schema 失败:{}\n",
                w.detail.render(crate::i18n::Lang::Zh)
            ));
            return 2;
        }
    }
    let (manifest, manifest_err, manifest_path) = crate::io::load_manifest_with_warning();
    let lint = source_path(&source).and_then(|p| {
        let raw = std::fs::read_to_string(p).ok()?;
        Some(crate::cli::lint_schema(&raw, p, crate::i18n::Lang::Zh))
    });
    let output = check_output(&schema, source_path(&source));
    let mut actions = check_actions(&schema);
    let env_disabled = crate::cli::env_truthy("CONFIGEN_NO_ACTIONS");
    let env_trusted = crate::cli::env_truthy("CONFIGEN_TRUST_ACTIONS");
    actions.disabled = no_actions || env_disabled;
    actions.trusted = !actions.disabled && (trust_actions || env_trusted || schema_arg.is_some());
    let schema_path = source_path(&source);
    if json {
        let payload = json!({
            "schema": {
                "path": schema_path.map(|p| p.display().to_string()),
                "source": source_kind(&source),
                "hit": schema_path.map(locate_level),
                "warning": warning.map(|w| format!("{:?}", w.kind)),
            },
            "manifest": manifest.as_ref().map(|m| json!({
                "path": manifest_path.as_ref().map(|p| p.display().to_string()),
                "schemas": m.schemas.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
                "warning": manifest_err.as_ref().map(|e| format!("{e:?}")),
            })),
            "lint": lint.as_ref().map(|r| json!({
                "errors": r.errors,
                "warnings": r.warnings,
            })),
            "output": {
                "path": output.path.as_ref().map(|p| p.display().to_string()),
                "format": output.format,
                "exists": output.exists,
                "parent_exists": output.parent_exists,
                "writable": output.writable,
                "parse": output.parse,
                "note": output.note,
                "history": {
                    "dir": output.history_dir.as_ref().map(|p| p.display().to_string()),
                    "writable": output.history_writable,
                    "count": output.history_count,
                    "note": output.history_note,
                },
            },
            "actions": {
                "trusted": actions.trusted,
                "disabled": actions.disabled,
                "load": actions.load,
                "save": actions.save,
                "click": actions.click,
                "post_save": actions.post_save,
                "missing": actions.missing,
            },
            "timezone": std::env::var("TZ").unwrap_or_else(|_| "system".into()),
            "version": crate::info::VERSION,
        });
        crate::cli::write_stdout(&format!("{payload}\n"));
    } else {
        let text = render_text(
            schema_path,
            source_kind(&source),
            warning.as_ref(),
            manifest
                .as_ref()
                .map(|m| (m, manifest_path.as_deref(), manifest_err.as_ref())),
            lint.as_ref(),
            &output,
            &actions,
        );
        crate::cli::write_stdout(&text);
    }
    0
}

fn source_kind(source: &crate::io::SchemaSource) -> &'static str {
    match source {
        crate::io::SchemaSource::File(_) => "file",
        crate::io::SchemaSource::Builtin => "builtin",
    }
}

fn source_path(source: &crate::io::SchemaSource) -> Option<&Path> {
    match source {
        crate::io::SchemaSource::File(p) => Some(p),
        crate::io::SchemaSource::Builtin => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doctor_counts_actions_and_finds_missing_commands() {
        let schema: crate::schema::ConfigSchema = serde_json::from_value(serde_json::json!({
            "configs": [],
            "actions": {
                "load": {"trigger": "load", "commands": [{"command": "sh", "args": ["-c", "true"]}]},
                "save": {"trigger": "save", "commands": [{"command": "definitely-not-a-real-command"}]}
            }
        }))
        .unwrap();
        let info = check_actions(&schema);
        assert_eq!(info.load, 1);
        assert_eq!(info.save, 1);
        assert_eq!(
            info.missing,
            vec!["definitely-not-a-real-command".to_string()]
        );
    }

    #[test]
    fn doctor_checks_post_save_commands_even_with_action_book() {
        let schema: crate::schema::ConfigSchema = serde_json::from_value(serde_json::json!({
            "configs": [],
            "actions": {
                "load": {"trigger": "load", "commands": [{"command": "sh", "args": ["-c", "true"]}]}
            },
            "post_save": {
                "enabled": true,
                "commands": [{"command": "definitely-not-a-real-post-save-command"}]
            }
        }))
        .unwrap();
        let info = check_actions(&schema);
        assert_eq!(info.load, 1);
        assert!(info.post_save);
        assert_eq!(
            info.missing,
            vec!["definitely-not-a-real-post-save-command".to_string()]
        );
    }

    #[test]
    fn relative_command_is_checked_against_action_cwd() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("run.sh");
        std::fs::write(&script, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&script).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&script, perms).unwrap();
        }
        let cmd = crate::schema::action::ActionCommand {
            shell: crate::schema::ShellCommand {
                command: "./run.sh".into(),
                args: vec![],
                shell: false,
                serial: false,
            },
            timeout_ms: None,
            when: None,
            retry: None,
        };
        let mut missing = Vec::new();
        check_action_command(&cmd, Some(dir.path()), &mut missing);
        assert!(
            missing.is_empty(),
            "相对命令应按 action cwd 命中:{missing:?}"
        );

        let mut missing = Vec::new();
        check_action_command(&cmd, Some(Path::new("/definitely/missing")), &mut missing);
        assert_eq!(missing, vec!["./run.sh".to_string()]);
    }

    #[test]
    fn doctor_reports_history_dir_and_count() {
        let dir = tempfile::tempdir().unwrap();
        let schema: crate::schema::ConfigSchema = serde_json::from_value(serde_json::json!({
            "output": {"path": "out.json", "format": "json", "history": true},
            "configs": []
        }))
        .unwrap();
        let info = check_output(&schema, Some(&dir.path().join("schema.json")));
        assert_eq!(info.history_count, Some(0));
        assert_eq!(info.history_writable, Some(true));
        assert!(
            info.history_dir
                .as_ref()
                .unwrap()
                .ends_with(".configen-history")
        );
        assert!(info.history_note.is_some());
    }

    #[test]
    fn missing_parent_is_writable_when_create_parents_is_on() {
        let dir = tempfile::tempdir().unwrap();
        let schema: crate::schema::ConfigSchema = serde_json::from_value(serde_json::json!({
            "output": {"path": "missing/deep/out.json", "format": "json", "create_parents": true, "history": true},
            "configs": []
        }))
        .unwrap();
        let info = check_output(&schema, Some(&dir.path().join("schema.json")));
        assert!(!info.parent_exists);
        assert_eq!(info.writable, Some(true));
        assert!(info.note.unwrap_or_default().contains("首次保存会创建"));
        assert_eq!(info.history_writable, Some(true));
        assert!(info.history_note.unwrap_or_default().contains("首次保存后"));
    }

    #[test]
    fn relative_schema_path_does_not_misreport_missing_parent() {
        let schema: crate::schema::ConfigSchema = serde_json::from_value(serde_json::json!({
            "output": {"path": "configen-doctor-relative-output.json", "format": "json"},
            "configs": []
        }))
        .unwrap();
        let info = check_output(&schema, Some(Path::new("schema.json")));
        assert!(info.parent_exists);
        assert_eq!(info.writable, Some(true));
        assert!(
            !info.note.unwrap_or_default().contains("父目录不存在"),
            "裸相对 output 名的父目录就是当前目录,不应说父目录不存在"
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_executable_file_is_reported_missing() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("run.sh");
        std::fs::write(&script, "#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o644);
        std::fs::set_permissions(&script, perms).unwrap();
        let cmd = crate::schema::ShellCommand {
            command: "./run.sh".into(),
            args: vec![],
            shell: false,
            serial: false,
        };
        let mut missing = Vec::new();
        check_command(&cmd, Some(dir.path()), &mut missing);
        assert_eq!(missing, vec!["./run.sh".to_string()]);
    }

    #[test]
    fn commands_with_placeholders_are_not_reported_missing() {
        let mut missing = Vec::new();
        let cmd = crate::schema::ShellCommand {
            command: "${HOME}/bin/tool".into(),
            args: vec![],
            shell: false,
            serial: false,
        };
        check_command(&cmd, None, &mut missing);
        assert!(missing.is_empty());
    }
}

#[cfg(unix)]
#[test]
fn doctor_warns_about_permissive_history_dir() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let history = dir.path().join(".configen-history");
    std::fs::create_dir(&history).unwrap();
    std::fs::set_permissions(&history, std::fs::Permissions::from_mode(0o755)).unwrap();
    let schema: crate::schema::ConfigSchema = serde_json::from_value(serde_json::json!({
        "configs": [],
        "output": {"path": "out.json", "format": "json", "history": true}
    }))
    .unwrap();
    let info = check_output(&schema, Some(&dir.path().join("schema.json")));
    let note = info.history_note.unwrap_or_default();
    assert!(note.contains("700"), "unexpected note: {note}");
}

#[test]
fn output_pointing_at_schema_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let schema: crate::schema::ConfigSchema = serde_json::from_value(serde_json::json!({
        "configs": [],
        "output": {"path": "schema.json", "format": "json"}
    }))
    .unwrap();
    let info = check_output(&schema, Some(&dir.path().join("schema.json")));
    let note = info.note.unwrap_or_default();
    assert!(note.contains("同一个文件"), "unexpected note: {note}");
}

#[test]
fn output_extension_disagreeing_with_format_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let schema: crate::schema::ConfigSchema = serde_json::from_value(serde_json::json!({
        "configs": [],
        "output": {"path": "out.toml", "format": "json"}
    }))
    .unwrap();
    let info = check_output(&schema, Some(&dir.path().join("schema.json")));
    let note = info.note.unwrap_or_default();
    assert!(note.contains("不一致"), "unexpected note: {note}");
}

#[cfg(test)]
mod tilde_command_tests {
    use super::command_exists;

    #[test]
    fn non_shell_tilde_command_is_reported_missing() {
        assert!(!command_exists("~/configen-does-not-exist-9f3a", None));
    }
}
