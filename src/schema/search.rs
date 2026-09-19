//! 字段搜索的匹配判断.schema 层纯函数,不依赖 egui.
//!
//! 只管「命不命中」,不持有查询状态 —— 查询词由 app 层持有并传进来,
//! 这样这一层可以纯表驱动测试.
//!
//! **过滤粒度是「字段 + 整组」**:组内任一字段命中就让整组照常渲染,不做组内
//! 逐项过滤.理由是那一层要改 `render_group` 的签名(它已经有 7 个参数),而收益
//! 只是少看几行 —— 用户至少已经知道「是哪个组里的字段」,扫一眼的成本不高.

use std::collections::HashSet;

use super::{ConfigGroup, ConfigItem, ConfigSchema};

/// 规范化查询词:去首尾空白 + 转小写.空串表示「不过滤」.
fn normalize(query: &str) -> String {
    query.trim().to_lowercase()
}

fn item_hits(item: &ConfigItem, normalized: &str) -> bool {
    item.label.to_lowercase().contains(normalized) || item.key.to_lowercase().contains(normalized)
}

fn group_hits(group: &ConfigGroup, normalized: &str) -> bool {
    group.label.to_lowercase().contains(normalized)
        || group.key.to_lowercase().contains(normalized)
        || group.items.iter().any(|i| item_hits(i, normalized))
}

/// 字段是否命中查询词.空查询词视为全部命中.
pub fn item_matches_query(item: &ConfigItem, query: &str) -> bool {
    let q = normalize(query);
    q.is_empty() || item_hits(item, &q)
}

/// 组是否命中查询词:组自身的 label / key 命中,或组内任一字段命中.
pub fn group_matches_query(group: &ConfigGroup, query: &str) -> bool {
    let q = normalize(query);
    q.is_empty() || group_hits(group, &q)
}

/// 一次搜索的过滤结果:哪些字段 key / 组 key 该渲染.
///
/// 由 [`SearchFilter::build`] 算一次,渲染循环里只做 `contains` —— 否则每个判断点
/// 都要重新做一遍 lowercase 比较,而 legacy 渲染路径上判断点有五六处.
///
/// **`items` 只收顶层 `configs`**:group 内的字段不做逐项过滤(命中就整组渲染),
/// 所以它们不需要出现在这个集合里.
///
/// 存 owned `String` 而非 `&str`:后者借用 schema,会和渲染时的 `&mut state` 借用纠缠.
#[derive(Debug)]
pub struct SearchFilter {
    items: HashSet<String>,
    groups: HashSet<String>,
}

impl SearchFilter {
    /// 空查询词(含纯空白)返回 `None`,表示「不过滤任何东西」.
    pub fn build(schema: &ConfigSchema, query: &str) -> Option<Self> {
        let q = normalize(query);
        if q.is_empty() {
            return None;
        }
        Some(Self {
            items: schema
                .configs
                .iter()
                .filter(|i| item_hits(i, &q))
                .map(|i| i.key.clone())
                .collect(),
            groups: schema
                .groups
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .filter(|g| group_hits(g, &q))
                .map(|g| g.key.clone())
                .collect(),
        })
    }

    pub fn item_ok(&self, key: &str) -> bool {
        self.items.contains(key)
    }

    pub fn group_ok(&self, key: &str) -> bool {
        self.groups.contains(key)
    }

    /// 一个都没命中 —— UI 据此显示「没有匹配的字段」.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.groups.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::ConfigType;

    fn item(key: &str, label: &str) -> ConfigItem {
        ConfigItem::new(key, label, ConfigType::String, serde_json::json!(""))
    }

    #[test]
    fn empty_query_matches_everything() {
        assert!(item_matches_query(&item("host", "主机"), ""));
        assert!(item_matches_query(&item("host", "主机"), "   "));
    }

    #[test]
    fn matches_label_and_key() {
        let it = item("server.host", "服务器主机");
        assert!(item_matches_query(&it, "主机"));
        assert!(item_matches_query(&it, "server"));
    }

    #[test]
    fn matching_is_case_insensitive() {
        let it = item("HostName", "Host Label");
        assert!(item_matches_query(&it, "hostname"));
        assert!(item_matches_query(&it, "HOST LABEL"));
    }

    #[test]
    fn non_matching_query_is_excluded() {
        assert!(!item_matches_query(&item("host", "主机"), "端口"));
    }

    /// 组内任一字段命中 → 整组命中(有意不做组内逐项过滤).
    #[test]
    fn group_matches_when_any_item_matches() {
        let g = ConfigGroup {
            key: "net".into(),
            label: "网络".into(),
            items: vec![item("host", "主机"), item("port", "端口")],
            ..Default::default()
        };
        assert!(group_matches_query(&g, "端口"));
        assert!(!group_matches_query(&g, "日志"));
    }

    #[test]
    fn group_matches_on_its_own_label() {
        let g = ConfigGroup {
            key: "net".into(),
            label: "网络设置".into(),
            items: vec![item("host", "主机")],
            ..Default::default()
        };
        assert!(group_matches_query(&g, "网络"));
    }

    fn group(key: &str, label: &str, items: &[(&str, &str)]) -> ConfigGroup {
        ConfigGroup {
            key: key.into(),
            label: label.into(),
            items: items.iter().map(|(k, l)| item(k, l)).collect(),
            ..Default::default()
        }
    }

    fn schema_with_groups() -> ConfigSchema {
        ConfigSchema {
            title: None,
            window: None,
            output: None,
            theme: None,
            ui: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion: None,
            configs: vec![item("theme", "主题")],
            groups: Some(vec![
                group("net", "网络", &[("host", "主机"), ("port", "端口")]),
                group("log", "日志", &[("level", "级别")]),
            ]),
            section_order: None,
            actions: None,
            font: None,
        }
    }

    #[test]
    fn filter_is_none_for_blank_query() {
        let s = schema_with_groups();
        assert!(SearchFilter::build(&s, "").is_none());
        assert!(SearchFilter::build(&s, "   ").is_none(), "纯空白也算不过滤");
    }

    /// 组内任一字段命中 → 整组保留;没命中的组整个排除.
    #[test]
    fn filter_keeps_matching_items_and_their_groups() {
        let s = schema_with_groups();
        let f = SearchFilter::build(&s, "端口").expect("非空查询应产生过滤");
        assert!(!f.item_ok("theme"), "没命中的顶层字段要排除");
        assert!(f.group_ok("net"), "组内有字段命中 → 整组保留");
        assert!(!f.group_ok("log"));
        assert!(!f.is_empty(), "有组命中就不算空");
    }

    #[test]
    fn filter_matches_top_level_item_by_label() {
        let s = schema_with_groups();
        let f = SearchFilter::build(&s, "主题").unwrap();
        assert!(f.item_ok("theme"));
        assert!(!f.is_empty());
    }

    #[test]
    fn filter_is_empty_when_nothing_matches() {
        let s = schema_with_groups();
        let f = SearchFilter::build(&s, "不存在的东西").unwrap();
        assert!(f.is_empty(), "UI 据此显示「没有匹配的字段」");
    }
}
