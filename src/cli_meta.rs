//! `configen meta-schema`:输出 schema 文件的 meta-schema(JSON Schema 2020-12).

use std::path::Path;

/// 返回退出码.`write = Some(path)` 时落盘,否则写 stdout.
pub fn run_meta_schema(write: Option<&Path>, force: bool) -> i32 {
    let text = crate::schema::meta::meta_schema_json();
    match write.map(crate::schema::expand_tilde) {
        Some(path) => {
            let path = &path;
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
                && let Err(e) = std::fs::create_dir_all(parent)
            {
                crate::cli::write_stderr(&format!("创建目录 {} 失败:{e}\n", parent.display()));
                return 2;
            }
            // 生成器不应无声覆盖内容不同的文件:目标可能是一份手写 schema 或配置.
            // 内容相同则幂等放行,方便重复生成.
            if path.exists() && !force {
                match std::fs::read(path) {
                    Ok(existing) if existing == text.as_bytes() => {
                        crate::cli::write_stdout(&format!("wrote {}\n", path.display()));
                        return 0;
                    }
                    Ok(_) => {
                        crate::cli::write_stderr(&format!(
                            "{} 已存在且内容不同;加 --force 覆盖\n",
                            path.display()
                        ));
                        return 2;
                    }
                    Err(e) => {
                        crate::cli::write_stderr(&format!("读 {} 失败:{e}\n", path.display()));
                        return 2;
                    }
                }
            }
            match crate::io::write_bytes_atomic(path, text.as_bytes()) {
                Ok(()) => {
                    crate::cli::write_stdout(&format!("wrote {}\n", path.display()));
                    0
                }
                Err(e) => {
                    crate::cli::write_stderr(&format!("写 {} 失败:{e}\n", path.display()));
                    2
                }
            }
        }
        None => {
            crate::cli::write_stdout(&text);
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusing_to_overwrite_keeps_existing_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("schema.schema.json");
        std::fs::write(&path, "old content").expect("seed");

        assert_eq!(run_meta_schema(Some(&path), false), 2);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old content");

        assert_eq!(run_meta_schema(Some(&path), true), 0);
        let generated = std::fs::read_to_string(&path).expect("generated");
        assert!(generated.starts_with('{'));
        // 相同内容重复生成是幂等的,不需要 --force.
        assert_eq!(run_meta_schema(Some(&path), false), 0);
    }
}
