//! 工作区级日志配置(manifest 的 `log` 段).
//!
//! **日志配置只放在 manifest 里,不放 schema** —— 这是刻意的,理由见
//! [`crate::log`] 的模块注释:sink 只能在 manifest 读完之后开,早于 schema 加载
//! 意味着 schema 解析告警(全部 `info!` 里最大的一类)能落盘;放 schema 里则必须
//! 等到首个 session 读完 schema 才知道开不开,那一整类诊断就全丢了.
//!
//! schema 里写 `log` 段不会被读取,但会触发 `parse.rs` 现成的「顶层键不会被读取」
//! 告警 —— 比静默忽略好,用户一写就知道放错地方了.
//!
//! 所有字段都是 `Option`:不写 = 用默认值.两个节都用 `#[serde(default)]`,
//! 旧 manifest 不需要重写.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// 系统日志(`configen.log`)配置.所有字段 `Option`:不写 = 用默认值.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct SystemLogConfig {
    /// 是否落盘.缺省 false —— 落盘是 opt-in 的既有契约.
    #[serde(default)]
    pub enabled: Option<bool>,
    /// 日志**文件**路径,不是目录.支持 `~`.
    #[serde(default)]
    pub path: Option<PathBuf>,
    /// 单文件大小上限(KB).超过时轮转;`0` 视为非法,回退默认.
    #[serde(default)]
    pub max_size_kb: Option<u64>,
    /// 轮转归档保留份数(`.1` ~ `.N`);`0` 视为非法,回退默认.
    #[serde(default)]
    pub keep_archives: Option<usize>,
    /// 是否在每次写日志时也检查大小(而不是只在启动时).
    #[serde(default)]
    pub rotate_on_write: Option<bool>,
}

/// post_save 失败日志配置.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct PostSaveLogConfig {
    /// 是否落盘.缺省 true —— 现状就是一直在写.
    #[serde(default)]
    pub enabled: Option<bool>,
    /// 日志**目录**,不是文件.支持 `~`.
    #[serde(default)]
    pub dir: Option<PathBuf>,
    /// 单份日志的**截断上限**(不是轮换阈值):正文超过就切掉,不让一条吐
    /// 几十 MB stderr 的命令把单份文件撑到任意大.
    #[serde(default)]
    pub max_size_kb: Option<u64>,
    /// 目录里保留多少个**最新**文件(按 mtime 删最旧,不是改名归档 ——
    /// 与 `system.keep_archives` 的语义不同).
    #[serde(default)]
    pub keep_archives: Option<usize>,
    /// 是否在每次写完后按 mtime 清理.`false` = 不自动清理、保留全部.
    #[serde(default)]
    pub rotate_on_write: Option<bool>,
    /// 命令**执行成功**时是否也留一份日志.缺省 false —— 失败留证据是既有契约,
    /// 成功留记录是加量(每条成功的 action 都写一份,目录消耗与写盘次数都上去).
    #[serde(default)]
    pub log_on_success: Option<bool>,
}

/// manifest 的 `log` 段.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct LogConfig {
    /// 系统日志(启动/运行期诊断).
    #[serde(default)]
    pub system: Option<SystemLogConfig>,
    /// action 命令失败时的证据快照.
    #[serde(default)]
    pub post_save: Option<PostSaveLogConfig>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 整个 `log` 段缺席时全部为 None —— 老 manifest 零回归的前提.
    #[test]
    fn absent_log_section_parses_to_all_none() {
        let c: LogConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(c, LogConfig::default());
        assert!(c.system.is_none() && c.post_save.is_none());
    }

    /// 只写一个字段时其余保持 None(不能因为解析失败整段被丢).
    #[test]
    fn partial_section_keeps_other_fields_none() {
        let c: LogConfig =
            serde_json::from_str(r#"{"system":{"enabled":true},"post_save":{"max_size_kb":7}}"#)
                .unwrap();
        let sys = c.system.unwrap();
        assert_eq!(sys.enabled, Some(true));
        assert_eq!(sys.path, None);
        assert_eq!(sys.max_size_kb, None);
        assert_eq!(c.post_save.unwrap().max_size_kb, Some(7));
    }

    /// `log_on_success` 是后加的可选开关:不写 = `None`(老 manifest 零回归),
    /// 写了就吃到,JSON / TOML 两边都要认.
    #[test]
    fn post_save_log_on_success_is_optional() {
        assert_eq!(PostSaveLogConfig::default().log_on_success, None);
        let c: LogConfig =
            serde_json::from_str(r#"{"post_save":{"log_on_success":true}}"#).unwrap();
        assert_eq!(c.post_save.unwrap().log_on_success, Some(true));
        let c: LogConfig = toml::from_str("[post_save]\nlog_on_success = false\n").unwrap();
        assert_eq!(c.post_save.unwrap().log_on_success, Some(false));
    }

    /// manifest 是 JSON 为主的,但 TOML 也走同一套 struct —— 路径字段两边都要吃.
    #[test]
    fn toml_paths_are_accepted() {
        let c: LogConfig = toml::from_str(
            r#"
[system]
enabled = true
path = "~/x/configen.log"
[post_save]
dir = "/tmp/ps"
"#,
        )
        .unwrap();
        assert_eq!(
            c.system.unwrap().path,
            Some(PathBuf::from("~/x/configen.log"))
        );
        assert_eq!(c.post_save.unwrap().dir, Some(PathBuf::from("/tmp/ps")));
    }
}
