//! 原子写不能把 output 的符号链接替换成普通文件.
//!
//! `rename(tmp, path)` 作用在链接路径上时替换的是链接本身;用户用 symlink
//! 把 output 指到 dotfiles 仓库 / iCloud 时,一次 CLI `set` 就会悄悄改掉链接.

#[cfg(unix)]
#[test]
fn write_bytes_atomic_writes_through_symlink() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target.json");
    std::fs::write(&target, "old").unwrap();
    let link = dir.path().join("link.json");
    symlink("target.json", &link).unwrap();

    configen::io::write_bytes_atomic(&link, b"new").unwrap();

    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "写盘后链接必须还在,不能被普通文件替换"
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
}

#[cfg(unix)]
#[test]
fn write_bytes_atomic_writes_through_broken_symlink() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("missing.json");
    let link = dir.path().join("link.json");
    symlink("missing.json", &link).unwrap();

    configen::io::write_bytes_atomic(&link, b"new").unwrap();

    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "broken symlink 也必须保留链接"
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
}
