use std::fs;
use std::path::Path;

use super::output::OutputWriteError;

/// 原子写盘:`<path>.tmp` + `fs::rename` 为目标.
/// 任何一步失败:tmp 文件 best-effort 清理 + 返 Err(失败信息以 *目标* path 报,
/// 因为用户关心的是 output 文件,不是中间产物).
///
/// 与 save_manifest 的实现对齐,跨同 fs 时 POSIX 保证原子性;
/// JSON 末尾的 `\\n` 由调用方负责拼接进 body.
pub(super) fn write_atomic(path: &Path, body: &[u8]) -> Result<(), OutputWriteError> {
    let mut tmp_os = path.as_os_str().to_owned();
    tmp_os.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp_os);
    let io_err = |source: std::io::Error| OutputWriteError::Io {
        path: path.to_path_buf(),
        source,
    };
    let result: Result<(), OutputWriteError> = (|| {
        fs::write(&tmp, body).map_err(io_err)?;
        fs::rename(&tmp, path).map_err(io_err)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
