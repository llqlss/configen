//! 「安装命令行工具」：把当前运行中的二进制链接到 /usr/local/bin/configen.
//!
//! 安装与升级都靠一个符号链接实现：App 内二进制每次覆盖安装后路径不变，
//! 链接永远指向最新版本，无需重新安装。

use std::path::{Path, PathBuf};

/// 命令行工具的固定落点.
pub const CLI_LINK: &str = "/usr/local/bin/configen";

/// 安装结果.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// 链接已指向当前二进制，什么都没做.
    UpToDate,
    /// 新建或改指成功.`previous` 是覆盖前的旧指向（原本不存在或是普通文件时为 None）.
    Linked { previous: Option<PathBuf> },
    /// 用户在系统密码框点了取消.
    Cancelled,
}

/// 安装失败的原因.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    /// 当前二进制不在 .app/Contents/MacOS/ 下（多半是 `cargo run` 跑的）.
    NotInAppBundle(PathBuf),
    /// .app 还在挂载的磁盘映像上（/Volumes/...），要先拖进 /Applications.
    OnVolume,
    /// .app 被 Gatekeeper 临时隔离在 AppTranslocation 只读目录里（直接从 dmg 双击运行）.
    Translocated,
    /// 路径含换行等无法安全转义的字符.
    InvalidPath(PathBuf),
    /// 提权脚本执行失败，附带 osascript 的报错.
    RunFailed(String),
}

impl std::fmt::Display for InstallError {
    /// CLI 面向终端固定中文；GUI 侧由 [`error_text`] 按界面语言选表.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&error_text(crate::i18n::Lang::Zh, self))
    }
}

/// 链接现状（内部用）.
#[derive(Debug, Clone, PartialEq, Eq)]
enum LinkStatus {
    Missing,
    UpToDate,
    /// 存在但需要改指；`Some` 是原链接的指向（普通文件占位时为 None）.
    Stale(Option<PathBuf>),
}

/// POSIX shell 单引号转义：整串包在单引号里，内部的单引号换成 `'\''`.
pub(super) fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// AppleScript 双引号字符串内转义：先反斜杠后双引号.
fn apple_script_escape(s: &str) -> String {
    s.replace('\\', r"\\").replace('"', r#"\""#)
}

/// 校验当前二进制可以安全链接：必须在 .app 包内，不能还在挂载的磁盘映像上.
fn check_exe(path: &Path) -> Result<(), InstallError> {
    let text = path.to_string_lossy();
    if text.contains(['\n', '\r']) {
        return Err(InstallError::InvalidPath(path.to_path_buf()));
    }
    if !text.contains(".app/Contents/MacOS/") {
        return Err(InstallError::NotInAppBundle(path.to_path_buf()));
    }
    if text.contains("/AppTranslocation/") {
        // Gatekeeper 把带 quarantine 的 dmg 里的 App 隔离到这个随机只读目录,
        // App 退出后目录就没了,链接过去等于悬空.
        return Err(InstallError::Translocated);
    }
    if text.starts_with("/Volumes/") {
        return Err(InstallError::OnVolume);
    }
    Ok(())
}

/// 读取链接现状.`exe` 与链接目标都先 canonicalize 再比较，
/// 这样相对链接和 /var → /private/var 之类的路径别名都不会误判.
fn link_status(link: &Path, exe: &Path) -> LinkStatus {
    let Ok(meta) = std::fs::symlink_metadata(link) else {
        return LinkStatus::Missing;
    };
    if !meta.file_type().is_symlink() {
        return LinkStatus::Stale(None);
    }
    let previous = std::fs::read_link(link).ok();
    let same = match (std::fs::canonicalize(link), std::fs::canonicalize(exe)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same {
        LinkStatus::UpToDate
    } else {
        LinkStatus::Stale(previous)
    }
}

/// 生成提权脚本：建目录 + 原子改指（ln -sfn 直接覆盖普通文件/旧链接）.
fn build_script(exe: &Path, link: &Path) -> String {
    let exe_q = shell_quote(&exe.to_string_lossy());
    let link_q = shell_quote(&link.to_string_lossy());
    // 落点目录是固定常量（/usr/local/bin），不含空白，无需转义.
    let dir = link
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let cmd = format!("/bin/mkdir -p {dir} && /bin/ln -sfn {exe_q} {link_q}");
    format!(
        "do shell script \"{}\" with administrator privileges",
        apple_script_escape(&cmd)
    )
}

/// 把安装错误渲染成当前界面语言的用户文案.
pub fn error_text(lang: crate::i18n::Lang, e: &InstallError) -> String {
    use crate::i18n::{t, t_fmt};
    match e {
        InstallError::NotInAppBundle(path) => t_fmt(
            lang,
            "toast.cli_install.not_app",
            &[("path", &path.display().to_string())],
        ),
        InstallError::OnVolume => t(lang, "toast.cli_install.on_volume").to_string(),
        InstallError::Translocated => t(lang, "toast.cli_install.translocated").to_string(),
        InstallError::InvalidPath(path) => t_fmt(
            lang,
            "toast.cli_install.invalid_path",
            &[("path", &path.display().to_string())],
        ),
        InstallError::RunFailed(msg) => t_fmt(lang, "toast.cli_install.failed", &[("error", msg)]),
    }
}

/// 面向终端的成功 / 取消文案.
pub fn render_outcome(outcome: &Outcome) -> String {
    match outcome {
        Outcome::UpToDate => format!("命令行工具已是最新：{CLI_LINK}"),
        Outcome::Linked { previous: None } => format!("已安装命令行工具：{CLI_LINK}"),
        Outcome::Linked { previous: Some(p) } => {
            format!("已把 {CLI_LINK} 从 {} 改指到当前版本", p.display())
        }
        Outcome::Cancelled => "已取消安装".to_string(),
    }
}

/// CLI 入口：`configen install-cli`，返回进程退出码.
pub fn run_cli() -> i32 {
    match install() {
        Ok(outcome) => {
            let text = render_outcome(&outcome);
            if matches!(outcome, Outcome::Cancelled) {
                crate::cli::write_stderr(&format!("{text}\n"));
                1
            } else {
                crate::cli::write_stdout(&format!("{text}\n"));
                0
            }
        }
        Err(e) => {
            crate::cli::write_stderr(&format!("{e}\n"));
            1
        }
    }
}

/// 执行安装：检查路径、判断现状、必要时弹系统密码框建链接.
pub fn install() -> Result<Outcome, InstallError> {
    let exe = std::env::current_exe()
        .and_then(|p| p.canonicalize())
        .map_err(|e| InstallError::RunFailed(format!("无法定位当前程序：{e}")))?;
    check_exe(&exe)?;
    let link = Path::new(CLI_LINK);

    let previous = match link_status(link, &exe) {
        LinkStatus::UpToDate => return Ok(Outcome::UpToDate),
        LinkStatus::Missing => None,
        LinkStatus::Stale(prev) => prev,
    };

    let output = std::process::Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(build_script(&exe, link))
        .output()
        .map_err(|e| InstallError::RunFailed(format!("无法执行 osascript：{e}")))?;

    if output.status.success() {
        return Ok(Outcome::Linked { previous });
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    // 用户点了「取消」：不是错误，静默返回.
    if stderr.contains("User canceled") || stderr.contains("(-128)") {
        return Ok(Outcome::Cancelled);
    }
    Err(InstallError::RunFailed(stderr.trim().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn shell_quote_wraps_plain_path() {
        assert_eq!(
            shell_quote("/Applications/Configen.app"),
            "'/Applications/Configen.app'"
        );
    }

    #[test]
    fn shell_quote_escapes_embedded_single_quote() {
        assert_eq!(shell_quote("a'b"), r"'a'\''b'");
    }

    #[test]
    fn apple_script_escape_escapes_backslash_then_quote() {
        assert_eq!(apple_script_escape(r#"a\b"c"#), r#"a\\b\"c"#);
    }

    #[test]
    fn check_exe_accepts_app_bundle() {
        let p = Path::new("/Applications/Configen.app/Contents/MacOS/Configen");
        assert_eq!(check_exe(p), Ok(()));
    }

    #[test]
    fn check_exe_rejects_cargo_target_binary() {
        let p = Path::new("/Users/me/repo/target/debug/configen");
        assert!(matches!(check_exe(p), Err(InstallError::NotInAppBundle(_))));
    }

    #[test]
    fn check_exe_rejects_translocated_app() {
        // 从 dmg 直接双击运行时 Gatekeeper 把 App 隔离到随机只读目录,
        // 链接过去的话 App 一退出链接就悬空.
        let p = Path::new(
            "/private/var/folders/xy/T/AppTranslocation/UUID/d/Configen.app/Contents/MacOS/Configen",
        );
        assert_eq!(check_exe(p), Err(InstallError::Translocated));
    }

    #[test]
    fn check_exe_rejects_app_on_mounted_volume() {
        let p = Path::new("/Volumes/Configen/Configen.app/Contents/MacOS/Configen");
        assert!(matches!(check_exe(p), Err(InstallError::OnVolume)));
    }

    #[test]
    fn check_exe_rejects_newline_in_path() {
        let p = Path::new("/Applications/x\n.app/Contents/MacOS/Configen");
        assert!(matches!(check_exe(p), Err(InstallError::InvalidPath(_))));
    }

    fn make_exe(dir: &Path) -> PathBuf {
        let exe = dir.join("Configen");
        std::fs::write(&exe, "bin").unwrap();
        exe
    }

    #[test]
    fn link_status_missing_when_absent() {
        let dir = tempfile::tempdir().unwrap();
        let exe = make_exe(dir.path());
        assert_eq!(
            link_status(&dir.path().join("bin/configen"), &exe),
            LinkStatus::Missing
        );
    }

    #[test]
    fn link_status_up_to_date_when_points_at_exe() {
        let dir = tempfile::tempdir().unwrap();
        let exe = make_exe(dir.path());
        std::fs::create_dir_all(dir.path().join("bin")).unwrap();
        let link = dir.path().join("bin/configen");
        symlink(&exe, &link).unwrap();
        assert_eq!(link_status(&link, &exe), LinkStatus::UpToDate);
    }

    #[test]
    fn link_status_stale_reports_previous_target() {
        let dir = tempfile::tempdir().unwrap();
        let exe = make_exe(dir.path());
        let other = dir.path().join("Old.app/Contents/MacOS/Configen");
        std::fs::create_dir_all(other.parent().unwrap()).unwrap();
        std::fs::write(&other, "old").unwrap();
        std::fs::create_dir_all(dir.path().join("bin")).unwrap();
        let link = dir.path().join("bin/configen");
        symlink(&other, &link).unwrap();
        assert_eq!(link_status(&link, &exe), LinkStatus::Stale(Some(other)));
    }

    #[test]
    fn link_status_stale_when_plain_file() {
        let dir = tempfile::tempdir().unwrap();
        let exe = make_exe(dir.path());
        std::fs::create_dir_all(dir.path().join("bin")).unwrap();
        let link = dir.path().join("bin/configen");
        std::fs::write(&link, "someone else").unwrap();
        assert_eq!(link_status(&link, &exe), LinkStatus::Stale(None));
    }

    #[test]
    fn error_text_maps_each_variant() {
        use crate::i18n::Lang;
        assert_eq!(
            error_text(Lang::Zh, &InstallError::OnVolume),
            "App 还挂在磁盘映像上,请先拖进「应用程序」文件夹再运行"
        );
        assert_eq!(
            error_text(Lang::Zh, &InstallError::Translocated),
            "App 是从磁盘映像直接打开的(系统临时隔离),请先拖进「应用程序」文件夹再打开"
        );
        assert_eq!(
            error_text(
                Lang::Zh,
                &InstallError::NotInAppBundle(PathBuf::from("/x/Configen"))
            ),
            "当前程序不在 .app 包内(/x/Configen),无法安装命令行工具(请从「应用程序」里的 Configen 启动)"
        );
        assert_eq!(
            error_text(Lang::Zh, &InstallError::InvalidPath(PathBuf::from("/x"))),
            "程序路径含非法字符,无法安全创建链接:/x"
        );
        assert_eq!(
            error_text(Lang::Zh, &InstallError::RunFailed("boom".into())),
            "安装命令行工具失败:boom"
        );
        // 英文界面走英文表,不是把中文原样贴上去.
        assert_eq!(
            error_text(Lang::En, &InstallError::OnVolume),
            "Move Configen into Applications first - it is still on a mounted disk image"
        );
    }

    #[test]
    fn render_outcome_labels_each_result() {
        assert_eq!(
            render_outcome(&Outcome::UpToDate),
            "命令行工具已是最新：/usr/local/bin/configen"
        );
        assert_eq!(
            render_outcome(&Outcome::Linked { previous: None }),
            "已安装命令行工具：/usr/local/bin/configen"
        );
        assert_eq!(
            render_outcome(&Outcome::Linked {
                previous: Some(PathBuf::from(
                    "/Applications/Old.app/Contents/MacOS/Configen"
                ))
            }),
            "已把 /usr/local/bin/configen 从 /Applications/Old.app/Contents/MacOS/Configen 改指到当前版本"
        );
        assert_eq!(render_outcome(&Outcome::Cancelled), "已取消安装");
    }

    #[test]
    fn build_script_creates_dir_links_and_asks_for_admin() {
        let exe = Path::new("/Applications/Configen.app/Contents/MacOS/Configen");
        let s = build_script(exe, Path::new(CLI_LINK));
        assert!(s.starts_with("do shell script \""), "{s}");
        assert!(s.ends_with("\" with administrator privileges"), "{s}");
        assert!(s.contains("/bin/mkdir -p /usr/local/bin"), "{s}");
        assert!(
            s.contains(
                "/bin/ln -sfn '/Applications/Configen.app/Contents/MacOS/Configen' '/usr/local/bin/configen'"
            ),
            "{s}"
        );
    }

    #[test]
    fn build_script_escapes_double_quote_for_applescript() {
        let exe = Path::new("/Applications/My \"App\".app/Contents/MacOS/Configen");
        let s = build_script(exe, Path::new(CLI_LINK));
        assert!(s.contains(r#"My \"App\""#), "{s}");
    }

    #[test]
    fn build_script_shell_quotes_single_quote_path() {
        let exe = Path::new("/Applications/O'Brien.app/Contents/MacOS/Configen");
        let s = build_script(exe, Path::new(CLI_LINK));
        // shell 层转义出 '\''，AppleScript 层再把反斜杠转成 \\，两层叠加.
        assert!(
            s.contains(r"'/Applications/O'\\''Brien.app/Contents/MacOS/Configen'"),
            "{s}"
        );
    }
}
