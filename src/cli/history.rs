//! `configen history`:列出 / 恢复 output 的历史备份.

use std::path::Path;

use crate::schema::expand_tilde;

/// 列出备份;`restore` 非空时把指定备份原子恢复到 output.
pub fn run_history(schema_path: &Path, json: bool, restore: Option<&Path>) -> i32 {
    let schema_path = &crate::schema::expand_tilde(schema_path);
    let backup_path = restore.map(crate::schema::expand_tilde);
    let schema = match crate::cli::query::load_schema_for_diff(schema_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("history: {e}");
            return 2;
        }
    };
    let Some(output) = schema.output.as_ref().map(|o| {
        let path = expand_tilde(&o.path);
        if path.is_absolute() {
            path
        } else {
            schema_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(path)
        }
    }) else {
        eprintln!("history: schema 没有声明 output.path");
        return 2;
    };

    if let Some(backup) = backup_path.as_deref() {
        if crate::watcher::canonicalize_path(&output)
            == crate::watcher::canonicalize_path(schema_path)
        {
            eprintln!(
                "history: 拒绝恢复: output 与 schema 是同一个文件 ({})",
                output.display()
            );
            return 2;
        }
        if !backup.is_file() {
            eprintln!("history: 备份不存在: {}", backup.display());
            return 2;
        }
        let limit = schema
            .output
            .as_ref()
            .map(|o| o.history_limit)
            .unwrap_or(20);
        return match crate::io::restore_output_from_backup_with_limit(&output, backup, limit) {
            Ok(()) => {
                println!("restored {} from {}", output.display(), backup.display());
                0
            }
            Err(e) => {
                eprintln!("history: 恢复失败: {e}");
                2
            }
        };
    }

    let entries = crate::io::list_history(&output);
    if json {
        let items: Vec<serde_json::Value> = entries
            .into_iter()
            .map(|e| {
                let secs = e
                    .modified
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                serde_json::json!({
                    "path": e.backup.display().to_string(),
                    "modified_unix": secs,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::json!({ "output": output.display().to_string(), "backups": items })
        );
    } else if entries.is_empty() {
        println!("no backups for {}", output.display());
    } else {
        for e in entries {
            println!("{}", e.backup.display());
        }
    }
    0
}
