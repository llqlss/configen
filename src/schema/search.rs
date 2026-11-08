//! 字段搜索的匹配判断.schema 层纯函数,不依赖 egui.
//!
//! 只管「命不命中」,不持有查询状态 —— 查询词由 app 层持有并传进来,
//! 这样这一层可以纯表驱动测试.
//!
//! **过滤粒度是「字段 + 整组」**:组内任一字段命中就让整组照常渲染,不做组内
//! 逐项过滤.理由是那一层要改 `render_group` 的签名(它已经有 7 个参数),而收益
//! 只是少看几行.
//!
//! 代价是「整组都画出来」之后分不清是哪个字段命中的,所以 `SearchFilter::hits`
//! 把组内命中的 key 也记下来,渲染层据此给命中的 label 加下划线.

use std::collections::HashSet;

use super::{ConfigGroup, ConfigItem, ConfigSchema};

/// 规范化查询词:去首尾空白 + 转小写.空串表示「不过滤」.
fn normalize(query: &str) -> String {
    query.trim().to_lowercase()
}

/// 字段是否命中查询词.
///
/// **说明文字(`description` / `tooltip`)一起算命中**:作者写那两段的用意正是"让人按
/// 里面的词找到这个字段"(搜"超时""单位秒""缩进"),不认的话他会得到"没有匹配的字段",
/// 于是得出"这个字段不存在".代价是查询词更常见时会多命中几条,而那只是多几行结果 ——
/// 与"该给的没给"不是一个量级.
fn item_hits(item: &ConfigItem, normalized: &str) -> bool {
    let contains = |s: &str| s.to_lowercase().contains(normalized);
    contains(&item.label)
        || contains(&item.key)
        || item.description.as_deref().is_some_and(contains)
        || item.tooltip.as_deref().is_some_and(contains)
}

fn group_hits(group: &ConfigGroup, normalized: &str) -> bool {
    group.label.to_lowercase().contains(normalized)
        || group.key.to_lowercase().contains(normalized)
        || group.items.iter().any(|i| item_hits(i, normalized))
}

/// 一次搜索的过滤结果:哪些字段 key / 组 key 该渲染.
///
/// 由 [`SearchFilter::build`] 算一次,渲染循环里只做 `contains` —— 否则每个判断点
/// 都要重新做一遍 lowercase 比较,而 legacy 渲染路径上判断点有五六处.
///
/// **`hits` 收所有命中的字段**:顶层 `configs` 与各组内字段都在里面.两处用途问的
/// 是同一个事实「这个字段自己命中了吗」,只是拿它做的事不同 ——
/// 顶层字段命中才渲染,组内字段因为整组一起渲染,得靠这个集合反过来把命中的那条
/// label 标出来(见 `ui::set_search_hits`).
///
/// 存 owned `String` 而非 `&str`:后者借用 schema,会和渲染时的 `&mut state` 借用纠缠.
#[derive(Debug)]
pub struct SearchFilter {
    hits: HashSet<String>,
    groups: HashSet<String>,
}

impl SearchFilter {
    /// 空查询词(含纯空白)返回 `None`,表示「不过滤任何东西」.
    pub fn build(schema: &ConfigSchema, query: &str) -> Option<Self> {
        let q = normalize(query);
        if q.is_empty() {
            return None;
        }
        let groups = schema.groups.as_deref().unwrap_or(&[]);
        let mut hits: HashSet<String> = schema
            .configs
            .iter()
            .filter(|i| item_hits(i, &q))
            .map(|i| i.key.clone())
            .collect();
        hits.extend(
            groups
                .iter()
                .flat_map(|g| g.items.iter())
                .filter(|i| item_hits(i, &q))
                .map(|i| i.key.clone()),
        );
        Some(Self {
            hits,
            groups: groups
                .iter()
                .filter(|g| group_hits(g, &q))
                .map(|g| g.key.clone())
                .collect(),
        })
    }

    /// 这个字段自己是否命中查询词 —— 与它所在组是否保留无关.
    ///
    /// 顶层字段:命中才该渲染.组内字段:整组渲染后据此高亮命中的那条.
    pub fn item_hit(&self, key: &str) -> bool {
        self.hits.contains(key)
    }

    pub fn group_ok(&self, key: &str) -> bool {
        self.groups.contains(key)
    }

    /// 命中的字段 key,给渲染层标 label 用.
    pub fn hit_keys(&self) -> impl Iterator<Item = &String> {
        self.hits.iter()
    }

    /// 命中的字段个数 —— 过滤条上那个「命中 N 个字段」.
    ///
    /// 只数字段,不数"仅靠自己的 label 命中、组内一个字段都没命中"的组:那个数被
    /// 说成命中数会与"下面明明画着一整组"对不上.调用方在 0 时不显示即可.
    pub fn hit_count(&self) -> usize {
        self.hits.len()
    }

    /// 一个都没命中 —— UI 据此显示「没有匹配的字段」.
    pub fn is_empty(&self) -> bool {
        self.hits.is_empty() && self.groups.is_empty()
    }

    /// 把**当前不渲染**的字段 / 分组剔出命中集.
    ///
    /// `build` 只按 schema 匹配,看不见运行期的可见性;而正文渲染会跳过
    /// `hidden` / `show_when` 不满足的项(见 [`crate::schema::rendered_keys`]).不在这里
    /// 收一次口,搜一个被条件藏起来的字段就会得到「命中 1 个字段」+ 一片空白的正文,
    /// 而「没有匹配的字段」那句(看 [`Self::is_empty`])也不会出现 —— 用户面前
    /// 既没有字段,也没有任何解释.
    ///
    /// 由过滤条在 `build` 之后立刻调用一次(见 `app::form::render_active_form`),
    /// 两处读的始终是同一份命中集.
    pub fn retain_visible(&mut self, schema: &ConfigSchema, state: &crate::state::AppState) {
        let (items, groups) = crate::schema::rendered_keys(schema, state);
        self.hits.retain(|k| items.contains(k.as_str()));
        self.groups.retain(|k| groups.contains(k.as_str()));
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
    fn matches_label_and_key() {
        let it = item("server.host", "服务器主机");
        assert!(item_hits(&it, "主机"));
        assert!(item_hits(&it, "server"));
    }

    /// 说明文字参与匹配 —— 作者写它的用意就是"让人按里面的词找到它".
    #[test]
    fn matches_description_and_tooltip() {
        let mut it = item("timeout", "超时");
        it.description = Some("单位秒,超过后连接断开".into());
        it.tooltip = Some("留空表示不超时".into());
        assert!(item_hits(&it, "单位秒"), "description 里的词该命中");
        assert!(item_hits(&it, "留空"), "tooltip 里的词该命中");
        assert!(!item_hits(&it, "重试"));
    }

    #[test]
    fn non_matching_query_is_excluded() {
        assert!(!item_hits(&item("host", "主机"), "端口"));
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
        assert!(group_hits(&g, "端口"));
        assert!(!group_hits(&g, "日志"));
    }

    #[test]
    fn group_matches_on_its_own_label() {
        let g = ConfigGroup {
            key: "net".into(),
            label: "网络设置".into(),
            items: vec![item("host", "主机")],
            ..Default::default()
        };
        assert!(group_hits(&g, "网络"));
    }

    /// 大小写与首尾空白由 [`SearchFilter::build`] 统一归一化.
    #[test]
    fn filter_matching_is_case_insensitive() {
        let s = schema(vec![item("HostName", "Host Label")], None);
        let f = SearchFilter::build(&s, "  HOST LABEL  ").expect("非空查询应产生过滤");
        assert!(f.item_hit("HostName"));
    }

    fn group(key: &str, label: &str, items: &[(&str, &str)]) -> ConfigGroup {
        ConfigGroup {
            key: key.into(),
            label: label.into(),
            items: items.iter().map(|(k, l)| item(k, l)).collect(),
            ..Default::default()
        }
    }

    fn schema(configs: Vec<ConfigItem>, groups: Option<Vec<ConfigGroup>>) -> ConfigSchema {
        ConfigSchema {
            title: None,
            window: None,
            output: None,
            theme: None,
            ui: None,
            profiles: Default::default(),
            recipes: Default::default(),
            extends: None,
            post_save: None,
            repaint_interval_ms: None,
            spacing_scale: None,
            motion: None,
            configs,
            groups,
            section_order: None,
            actions: None,
            font: None,
        }
    }

    fn schema_with_groups() -> ConfigSchema {
        schema(
            vec![item("theme", "主题")],
            Some(vec![
                group("net", "网络", &[("host", "主机"), ("port", "端口")]),
                group("log", "日志", &[("level", "级别")]),
            ]),
        )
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
        assert!(!f.item_hit("theme"), "没命中的顶层字段要排除");
        assert!(f.group_ok("net"), "组内有字段命中 → 整组保留");
        assert!(!f.group_ok("log"));
        assert!(!f.is_empty(), "有组命中就不算空");
    }

    #[test]
    fn filter_matches_top_level_item_by_label() {
        let s = schema_with_groups();
        let f = SearchFilter::build(&s, "主题").unwrap();
        assert!(f.item_hit("theme"));
        assert!(!f.is_empty());
    }

    /// 组内命中的字段要逐个记下来 —— 组保留之后 UI 靠这个给命中的 label
    /// 加下划线,否则用户只看到「这一组里有东西」,看不出是哪个字段.
    #[test]
    fn filter_records_which_group_item_matched() {
        let s = schema_with_groups();
        let f = SearchFilter::build(&s, "端口").unwrap();
        assert!(f.item_hit("port"), "组内命中的字段要记录");
        assert!(!f.item_hit("host"), "同组没命中的字段不该被标记");
    }

    #[test]
    fn filter_is_empty_when_nothing_matches() {
        let s = schema_with_groups();
        let f = SearchFilter::build(&s, "不存在的东西").unwrap();
        assert!(f.is_empty(), "UI 据此显示「没有匹配的字段」");
    }

    /// 被 `hidden` / `show_when` 藏起来的字段不算命中 —— 正文本来就不画它.
    ///
    /// 只按 schema 匹配的话,搜一个被条件藏起来的字段会得到「命中 1 个字段」+
    /// 一片空白的正文,而「没有匹配的字段」那句(看 `is_empty`)也不会出现:
    /// 用户面前既没有字段,也没有任何解释.
    #[test]
    fn hidden_fields_and_groups_drop_out_of_the_hit_set() {
        use crate::schema::{ShowWhenClause, ShowWhenSpec};
        let mut child = item("child", "子项");
        child.show_when = Some(ShowWhenSpec::Single(ShowWhenClause {
            key: "parent".into(),
            equals: serde_json::json!(true),
        }));
        let s = schema(
            vec![
                ConfigItem::new(
                    "parent",
                    "父开关",
                    ConfigType::Boolean,
                    serde_json::json!(false),
                ),
                child,
            ],
            None,
        );

        // parent = false → child 不渲染.
        let hidden_state = crate::state::AppState::from_schema(&s);
        let mut f = SearchFilter::build(&s, "子项").expect("查询非空");
        assert!(f.item_hit("child"), "build 只按 schema 匹配,先命中");
        f.retain_visible(&s, &hidden_state);
        assert!(
            f.is_empty() && f.hit_count() == 0,
            "看不见的字段不该算命中 —— 否则正文空白却写着「命中 1 个」"
        );

        // parent = true → child 渲染,命中要留下.
        let mut shown_state = crate::state::AppState::from_schema(&s);
        shown_state.set("parent", serde_json::json!(true));
        let mut f = SearchFilter::build(&s, "子项").expect("查询非空");
        f.retain_visible(&s, &shown_state);
        assert!(f.item_hit("child"), "看得见的命中不能被剔掉");

        // 分组同理:组自己的 show_when 不满足时整组不渲染.
        let mut g = group("net", "网络", &[("host", "主机")]);
        g.show_when = Some(ShowWhenSpec::Single(ShowWhenClause {
            key: "parent".into(),
            equals: serde_json::json!(true),
        }));
        let s2 = schema(vec![], Some(vec![g]));
        let mut f = SearchFilter::build(&s2, "主机").expect("查询非空");
        assert!(f.group_ok("net"), "build 只按 schema 匹配,先命中");
        f.retain_visible(&s2, &hidden_state);
        assert!(!f.group_ok("net"), "看不见的分组不该保留");
        assert!(
            f.is_empty(),
            "字段与分组都不可见 → 正文一片空白,得说「没有匹配」"
        );
    }
}
