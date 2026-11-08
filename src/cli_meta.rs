//! `configen meta-schema`:输出 schema 文件的 meta-schema(JSON Schema 2020-12).

use std::path::Path;

/// 返回退出码.`write = Some(path)` 时落盘,否则写 stdout.
pub fn run_meta_schema(write: Option<&Path>) -> i32 {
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
