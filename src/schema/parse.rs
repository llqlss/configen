//! Schema 解析与去重:
//! - [`parse_schema`] / [`parse_schema_with_warnings`] 把 raw JSON / TOML 转为 [`ConfigSchema`].
//! - [`SchemaLoadWarning`] / [`SchemaLoadWarningKind`] 是解析过程中的告警(UI 弹窗用).
//!
//! 去重都在 [`parse_schema_with_warnings`] 里就地做:顶层 / group 内重复的配置路径走
//! [`validate_config_paths`] 判为**整体非法**(回退内置默认),重复的 group key 则是
//! **改名保住内容**并告警.两种处置不同是有意的:`key` 是唯一标识,而 group 的 `key`
//! 只是个内部索引,作者写重了不该让他的字段消失.

use std::path::PathBuf;

use crate::i18n::{Lang, t_fmt};

use super::*; // parse 流程需要 schema 内的多个 helper (default_schema / validate_*)

/// Schema 加载/解析过程中的告警(用于 UI 弹窗).
///
/// 哪些种类会真的弹窗由 `io::SURFACED_WARNING_KINDS` 决定,不在这里逐个列举 ——
/// 原先这句写的是「目前 UI 只在启动时弹 Parse 这一类」,后来长到六种,注释没跟上.
/// 唯一不变的一条:**单项丢弃的走 log,不打扰用户**(告警是给「整份 schema 的处境变了」
/// 用的,不是给「某一行被丢了」用的).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaLoadWarning {
    pub kind: SchemaLoadWarningKind,
    pub path: Option<PathBuf>,
    pub detail: WarningDetail,
}

/// 告警详情 —— 存**结构**,不存定稿的那句话.
///
/// 解析期就把文案渲染成字符串的话,语言在那时就钉死了:告警先落进 session,弹窗等到
/// 某一帧才画,而那时用户可能已经切过语言.存结构则每帧按当前语言渲染,与界面其余
/// 部分同一个口径 —— 也让解析器不必认识"界面语言"这回事.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WarningDetail {
    /// 来自 serde / `std::io` 的原文 —— 与我们无关,原样显示.
    Raw(String),
    /// 4 级查找全部落空.
    NotFound { tried_dirs: Vec<String> },
    /// 配置路径结构非法(整份 schema 被弃用).
    PathConflict(SchemaPathError),
    /// output 格式与扩展名对不上(只提示,不阻止运行).
    FormatMismatch(crate::schema::FormatPathMismatch),
    /// 重复 group key 的改名记录 `(旧, 新)`.语言无关,各语言下长得一样.
    RenamedGroups(Vec<(String, String)>),
}

impl WarningDetail {
    /// 按界面语言渲染这一行详情.
    pub fn render(&self, lang: Lang) -> String {
        match self {
            Self::Raw(text) => text.clone(),
            Self::NotFound { tried_dirs } => t_fmt(
                lang,
                "warn.detail.not_found",
                &[
                    ("n", &tried_dirs.len().to_string()),
                    ("dirs", &tried_dirs.join("\n  ")),
                ],
            ),
            Self::PathConflict(err) => err.render(lang),
            Self::FormatMismatch(m) => m.render(lang),
            Self::RenamedGroups(renames) => renames
                .iter()
                .map(|(old, new)| format!("{old} → {new}"))
                .collect::<Vec<_>>()
                .join(","),
        }
    }
}

impl std::fmt::Display for WarningDetail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 日志读这一份:固定中文,与界面语言无关.
        f.write_str(&self.render(Lang::Zh))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaLoadWarningKind {
    /// 整体 JSON 反序列化失败(trailing comma,缺括号等).
    Parse,
    /// 文件存在但读不出来(权限,IO 错).
    Read,
    /// 配置路径结构冲突(完整路径重复 / 叶子与对象冲突 / 空路径段).
    /// 整个 schema 加载失败,不是单项丢弃.
    PathConflict,
    /// output.format 与 output.path 扩展名不一致,仅提示不阻止运行.
    FormatPathMismatch,
    /// 有多个 group 用了同一个 `key`,后出现的已被改名成 `key-2` / `key-3` …
    ///
    /// 和 `FormatPathMismatch` 一样属于**加载成功之后**的修正告警:schema 照常生效,
    /// 只是改名了.这类必须弹窗 —— 被改名的那个 group 在文件里看着好好的,不提示的话
    /// 作者永远不知道自己写重了.
    DuplicateGroupKey,
    /// 4 级查找全部落空,当前在用内置示例 schema 运行.
    ///
    /// 只在 legacy 路径产生(manifest 模式总是拿着具体路径),见
    /// `io::load_schema_from_located`. 必须弹窗:拿到分发包的人看到的是一个功能完好的
    /// 界面,不提示的话他会以为自己编辑的就是自己的配置.
    NotFound,
}

/// 从原始 JSON 解析为 ConfigSchema,自动丢弃非法项.
/// 整体解析失败时返回 `default_schema()`;需要错误详情时使用
/// `parse_schema_with_warnings`.
pub fn parse_schema(raw: &str) -> ConfigSchema {
    let (s, _warnings) = parse_schema_with_warnings(raw, None);
    s
}

/// 重载专用解析:**致命告警**(Parse / Read / PathConflict)直接返回 Err.
///
/// [`parse_schema_with_warnings`] 在解析失败时返回**内置示例 schema** + 告警.
/// 启动期把它交给弹窗 + `schema_load_warning` 就够;重载期若只取 `.0`,等于用
/// 示例 schema 顶掉用户那份:字段消失、output 路径被切到示例文件,紧接着的
/// `mark_dirty` 还会把默认值写进用户的 output —— 一次笔误升级成数据丢失.
/// 重载方拿到 Err 时什么都不动,旧 schema / state / output 路径原样保留.
pub fn parse_schema_for_reload(
    raw: &str,
    source_path: &Path,
    lang: Lang,
) -> Result<ConfigSchema, String> {
    let (schema, warnings) = parse_schema_with_warnings(raw, Some(source_path));
    match warnings.iter().find(|w| {
        matches!(
            w.kind,
            SchemaLoadWarningKind::Parse
                | SchemaLoadWarningKind::Read
                | SchemaLoadWarningKind::PathConflict
        )
    }) {
        Some(w) => Err(w.detail.render(lang)),
        None => Ok(schema),
    }
}

/// 带告警的 schema 解析.
///
/// Phase 1 起支持 JSON + TOML:`source_path` 的扩展名为 `.toml` 时走 TOML 解析,
/// 其余情况(含 `path == None`)按 JSON 走 — 保留旧调用方(常见于内嵌默认 schema
/// 与单元测试)零行为变化.
///
/// - 整体解析失败 → 返回 `(default_schema(), vec![Parse warning])`
/// - 成功 → 返回 `(schema, vec![])`;单项非法仍然丢弃(走 log)
pub fn parse_schema_with_warnings(
    raw: &str,
    source_path: Option<&Path>,
) -> (ConfigSchema, Vec<SchemaLoadWarning>) {
    // path 为空或扩展名不是 .toml 时按 JSON 处理.
    let format = match source_path {
        Some(p)
            if p.extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("toml"))
                .unwrap_or(false) =>
        {
            crate::io::ConfigenFormat::Toml
        }
        _ => crate::io::ConfigenFormat::Json,
    };

    // 先 dispatch 解析器;失败时统一构造告警并走默认 schema,与原行为一致.
    let parse_result: std::result::Result<ConfigSchema, String> = match format {
        crate::io::ConfigenFormat::Json => serde_json::from_str(raw).map_err(|e| format!("{e}")),
        crate::io::ConfigenFormat::Toml => {
            toml::from_str::<ConfigSchema>(raw).map_err(|e| format!("{e}"))
        }
    };
    let mut schema: ConfigSchema = match parse_result {
        Ok(s) => s,
        Err(detail) => {
            info!("schema 解析失败: {detail},使用内置默认");
            let warning = SchemaLoadWarning {
                kind: SchemaLoadWarningKind::Parse,
                path: source_path.map(|p| p.to_path_buf()),
                detail: WarningDetail::Raw(detail),
            };
            return (default_schema(), vec![warning]);
        }
    };
    if schema.extends.is_some() {
        match merge_extends(&schema, source_path, 0) {
            Ok(merged) => schema = merged,
            Err(detail) => {
                info!("schema extends 解析失败: {detail},使用内置默认");
                let warning = SchemaLoadWarning {
                    kind: SchemaLoadWarningKind::Parse,
                    path: source_path.map(|p| p.to_path_buf()),
                    detail: WarningDetail::Raw(detail),
                };
                return (default_schema(), vec![warning]);
            }
        }
    }
    // 解析成功后再扫一遍 raw:group 顶层出现 item 专属字段时,发 info! 警告.
    // 软警告不进 SchemaLoadWarning(后者会触发回退默认 schema,过重);
    // `validate` 走 find_group_field_misuse 直接报给作者.
    for m in find_group_field_misuse(raw, format) {
        info!(
            "schema group 顶层误用 item 专属字段: group={:?} (index {}) 字段={:?} (path={:?}); \
             这些字段只对 ConfigItem 生效,对 group 无效,请移到 items[] 内",
            m.group_key, m.index, m.fields, source_path
        );
    }
    // 同一类软警告的第三种:顶层键 schema **读都不会读**(`[widnow]` 这种整块拼错,
    // 或写了 `section_order` 这种解析产物).serde 对未知键默默忽略,解析照样成功,
    // 于是作者写的整块都不生效,而屏幕上什么都不会说.
    let unknown_keys = unknown_top_level_keys(raw, format);
    if !unknown_keys.is_empty() {
        info!(
            "schema 顶层键 {unknown_keys:?} 不会被读取 (path={source_path:?}); \
             拼错的话这一整块都不生效"
        );
    }
    // 再深一层:配置项 / 分组自己的键.这是作者最容易拼错的地方(`lable` / `defualt`),
    // 而 serde 对认不得的键一律默默忽略 —— 界面照常渲染,只是那一项少了你写的东西.
    for (at, key) in unknown_item_and_group_keys(raw, format) {
        info!("schema 的 {at}.{key} 不会被读取 (path={source_path:?}); 这个字段名不被识别");
    }
    // 再往下一层:`[font]` / `[window]` 这些**表段内部**的键名.与上一条同类,
    // 只是坐标不同 —— 这一段此前是明确没管的(见 `unknown_top_level_keys` 的文档).
    for (at, key) in unknown_section_keys(raw, format) {
        info!("schema 的 {at} 里的 {key} 不会被读取 (path={source_path:?}); 这个字段名不被识别");
    }
    // 同一类软警告:`window.position` 写了不认识的字符串.同样是"解析成功但用户写的
    // 东西没生效",同样只打日志,`validate` 走同一个扫描函数报给作者.
    if let Some(bad) = find_unknown_window_position(raw, format) {
        info!(
            "schema 的 window.position={bad:?} 不是已知预设位置 (path={source_path:?}); \
             这一句会被忽略,合法值: {}",
            WindowPositionPreset::ALL.join(" / ")
        );
    }
    // 同上,`output.reload_policy` 是同一个成因的另一个字段:自定义 `Deserialize`
    // 把认不得的串静默当成 none,作者以为开了监听.
    if let Some(bad) = find_unknown_reload_policy(raw, format) {
        info!(
            "schema 的 output.reload_policy={bad:?} 不是已知值 (path={source_path:?}); \
             会当成 none(不监听 output 文件变化),合法值: {}",
            ReloadPolicy::NAMES.join(" / ")
        );
    }
    // `window` 没写就保持 `None` —— 那表示"窗口几何不归 schema 管",启动时沿用
    // 上次会话的尺寸与位置.归一化成 `Some(DEFAULT_WINDOW)` 会把这条信息抹掉.
    schema.window = schema.window.map(|w| validate_window(Some(w)));
    schema.output = validate_output(schema.output);
    let mut output_format_warning = schema.output.as_ref().and_then(output_format_path_warning);
    schema.post_save = validate_post_save(schema.post_save);
    schema.repaint_interval_ms = validate_repaint_interval(schema.repaint_interval_ms);
    // `section_order` 的 ConfigIdx 按 raw 数组下标记;retain 会丢掉非法项,之后再用
    // 同一个下标查 schema.configs 就会错位(后面的字段被挪到前面 / 直接跳过).
    // 先把原始 key 列表拍下来,order 始终按 raw 下标查这份快照.
    let raw_config_keys: Vec<String> = schema.configs.iter().map(|i| i.key.clone()).collect();
    schema.configs.retain(|item| match validate_item(item) {
        Ok(()) => true,
        Err(err) => {
            info!("丢弃非法配置项: key={:?} 原因:{err}", item.key);
            false
        }
    });
    // 归一化每个保留 item 的 actions(空 label / 空 commands 静默丢弃,timeout clamp 到默认)
    // 与越界的 default.顶层与 group.items 走**同一个函数** —— 见 `normalize_item` 的注释.
    for item in &mut schema.configs {
        normalize_item(item);
    }
    // 路径结构校验:任何冲突都让整个 schema 加载失败,回到内置默认并弹告警.
    // 单项非法已经在上面 retain 阶段丢弃,这里只看整体结构.
    if let Err(err) = validate_config_paths(&schema.configs) {
        info!("schema 配置路径结构非法: {err},使用内置默认");
        let warning = SchemaLoadWarning {
            kind: SchemaLoadWarningKind::PathConflict,
            path: source_path.map(|p| p.to_path_buf()),
            detail: WarningDetail::PathConflict(err),
        };
        return (default_schema(), vec![warning]);
    }
    // 归一化 + 校验 groups:
    //   1) group.key 去重(改名,不丢内容)
    //   2) items 各自走 validate_item + actions 归一化
    //   3) group 内 items 与顶层 configs 整体走 validate_config_paths(防止 group.items
    //      和顶层 configs 在路径上冲突)
    let mut group_key_renames: Vec<(String, String)> = Vec::new();
    if let Some(groups) = schema.groups.as_mut() {
        // 重命名而非丢弃.原先这里是 `groups.retain(seen.insert(g.key))` ——
        // 后一整个 group 连同它的 items 直接消失,而且**不产生任何告警**(只有一行
        // 写进日志文件的 info!,用户看不到).手抄一个 group 改 label / items 却忘了
        // 改 key 是很容易踩的,代价是界面上凭空少一整块字段且无迹可寻.
        //
        // 改名规则走 [`crate::schema::manifest::unique_suffixed`],和 manifest 的
        // `dedupe_ids` 是同一个函数,不是"照着抄了一份".
        //
        // 重命名不会打断引用:顶层 items 的 `group` 字段按 `.find(|g| g.key == *key)`
        // 解析,命中的仍是重名组里的**第一个**(与原先丢弃时一致),组内 items 是嵌在
        // group 里的、不靠 key 引用.
        let mut taken: std::collections::HashSet<crate::schema::SchemaId> =
            std::collections::HashSet::new();
        for g in groups.iter_mut() {
            let fresh = crate::schema::manifest::unique_suffixed(&g.key, &mut taken);
            if fresh != g.key {
                let old = std::mem::replace(&mut g.key, fresh.clone());
                group_key_renames.push((old, fresh));
            }
        }
        for g in groups.iter_mut() {
            g.items.retain(|item| match validate_item(item) {
                Ok(()) => true,
                Err(err) => {
                    info!(
                        "丢弃 group={} 内非法配置项: key={:?} 原因:{err}",
                        g.key, item.key
                    );
                    false
                }
            });
            for item in g.items.iter_mut() {
                normalize_item(item);
            }
        }
        // 收集 group 内所有 key,与顶层 configs 一起做路径冲突校验.
        // 去重优先级与 [`ConfigSchema::all_items`] / `section_order` 一致:**group 赢**.
        // 顶层 `group=Some(_)` 但没进任何 group.items 的 orphan 也要参与 ——
        // 否则它与 group 内的点号子路径(如 `a` vs `a.b`)冲突时会照常加载,
        // 写盘时 `a` 把 `{a:{b:...}}` 整个覆盖掉.
        let mut seen_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut all_paths: Vec<ConfigItem> = Vec::with_capacity(schema.configs.len());
        for g in groups.iter() {
            for item in g.items.iter().cloned() {
                if seen_keys.insert(item.key.clone()) {
                    all_paths.push(item);
                }
            }
        }
        for item in schema.configs.iter().cloned() {
            if seen_keys.insert(item.key.clone()) {
                all_paths.push(item);
            }
        }
        if let Err(err) = validate_config_paths(&all_paths) {
            info!("schema group/items 配置路径结构非法: {err},使用内置默认");
            let warning = SchemaLoadWarning {
                kind: SchemaLoadWarningKind::PathConflict,
                path: source_path.map(|p| p.to_path_buf()),
                detail: WarningDetail::PathConflict(err),
            };
            return (default_schema(), vec![warning]);
        }
    }
    // 归一化 action 注册表,再把三种来源合并成一条执行路径:
    //   1) `[actions.<name>]`(DSL 产物)逐条校验:越界 timeout / retry 回退默认、
    //      空命令或空 label 的条目丢弃、parallel 与 serial 冲突修复.
    //   2) `build_action_book` 把旧 `[[configs.actions]]` 也翻译成 ActionSpec 登记进来,
    //      并把 DSL 里 `trigger = "click"` 的条目降级成目标字段的 ItemAction
    //      (ui.rs 的按钮渲染因此零改动).
    // **必须排在两个 validate_actions 之后**:降级要按 item.actions 的最终下标对齐,
    // 而被 validate_actions 丢弃的按钮会改变下标.
    schema.actions = validate_action_book(schema.actions.take());
    build_action_book(&mut schema);
    // 解析成功后,从 raw 文本扫描顶层 configs / groups 数组的相对出现顺序,
    // 渲染时按此顺序交错渲染(orphan 不再单独后置).`#[serde(skip)]` 字段,
    // 不影响序列化输出.失败 / 不可解析 → None → render 走 legacy fallback.
    schema.section_order = compute_section_order(&schema, &raw_config_keys, raw, format);
    // 把每个非空 pattern 编译一次,省掉首次渲染时现编.
    // 纯优化:编译走 schema::pattern 的惰性 memo,不预热结果也一样.
    warm_pattern_cache(&schema);
    // 告警只弹一条(见 `io::SURFACED_WARNING_KINDS` 的 `.find`),所以这里按**严重度**
    // 排序:`DuplicateGroupKey` 排前面 —— 格式与扩展名不一致只是提示,而分组重名意味着
    // 文件里有一处结构性错误,更该先看到.
    let mut warnings: Vec<SchemaLoadWarning> = group_key_warning(&group_key_renames, source_path)
        .into_iter()
        .collect();
    if let Some(mismatch) = output_format_warning.take() {
        warnings.push(SchemaLoadWarning {
            kind: SchemaLoadWarningKind::FormatPathMismatch,
            path: source_path.map(|p| p.to_path_buf()),
            detail: WarningDetail::FormatMismatch(mismatch),
        });
    }
    (schema, warnings)
}

/// 把重复 group key 的改名记录拼成一条告警.没有改名时返回 `None`.
fn group_key_warning(
    renames: &[(String, String)],
    source_path: Option<&Path>,
) -> Option<SchemaLoadWarning> {
    if renames.is_empty() {
        return None;
    }
    Some(SchemaLoadWarning {
        kind: SchemaLoadWarningKind::DuplicateGroupKey,
        path: source_path.map(|p| p.to_path_buf()),
        detail: WarningDetail::RenamedGroups(renames.to_vec()),
    })
}

/// 就地归一化一个配置项:`actions` 与越界的 `default`.
///
/// **顶层 `configs` 与 `group.items` 必须都走这里.** 原先 group 那边只做了
/// `validate_actions`,漏了 `clamped_default`,于是**同一份字段定义,放顶层还是放进
/// 分组会得到两个不同的 default**:`{"default":100,"min":0,"max":10}` 在顶层被 clamp
/// 成 10,在分组里原样留着 100 —— 而 clamp 的注释写得很清楚,它就是用来
/// 「避免渲染期 DragValue 一直显示越界值」的,于是分组里那条恰恰一直显示越界值.
/// 把字段挪进分组本来不该改变任何行为.
fn normalize_item(item: &mut ConfigItem) {
    item.actions = validate_actions(item.actions.take());
    if let Some(corrected) = item.clamped_default() {
        info!(
            "schema 中 default 越界: key={} {} → {}",
            item.key, item.default, corrected
        );
        if matches!(item.r#type, ConfigType::Integer) {
            item.default = serde_json::json!(corrected as i64);
        } else {
            item.default = serde_json::json!(corrected);
        }
    }
}

/// `[[groups]]` 顶层误用 item 专属字段的一处.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupFieldMisuse {
    /// group 在数组中的下标(key 可能重复,带上更容易定位).
    pub index: usize,
    pub group_key: String,
    /// 误用字段名(全都是只对 `ConfigItem` 生效的那些).
    pub fields: Vec<String>,
}

/// `[[groups]]` 顶层写了 item 专属字段时,该字段就是**误用**(serde 静默忽略).
///
/// **从两个 struct 的字段集合现算,不手抄.**
///
/// 原先是一份手写常量,注释写着「`ConfigItem` 增删字段时同步维护此列表」——
/// 实测它漏了 8 个:`alpha` / `bool_widget` / `disabled_tooltip` / `monospace` /
/// `option_values` / `path_filter` / `path_kind` / `secret`.作者把 `secret = true`
/// 写在 `[[groups]]` 顶层,界面照常打开、掩码没生效,而 `validate` 一个字都不说.
/// 这类「加了新字段忘了往清单里补一条」的漏法**没有任何机制会报出来**,而清单本身
/// 就是两个字段集合的差 —— 那就现算.
///
/// `hidden` / `show_when` 天然不在里面:`ConfigGroup` 自己有这两个字段,差集里没有它们.
/// 这一条比手写清单里那句注释更可靠 —— 注释会跟代码脱节,差集不会.
pub fn group_misuse_fields() -> std::collections::HashSet<String> {
    let item = config_item_keys();
    let group = config_group_keys();
    item.difference(&group).cloned().collect()
}

/// 扫描 raw,列出 `[[groups]]` 顶层误用 item 专属字段的地方.
///
/// serde 默认会静默忽略 group 不识别的字段 —— 作者写出 `show_when = { ... }` 后
/// 以为生效,实际毫无作用,排错成本很高.这件事有两个消费者:运行时打 `info!` 日志、
/// `validate` 报给作者(他可能只在 CI 里看得到),所以实现只有这一处.
///
/// 解析失败(raw 不合法)/ 没有 groups 时返回空 vec.
pub fn find_group_field_misuse(
    raw: &str,
    format: crate::io::ConfigenFormat,
) -> Vec<GroupFieldMisuse> {
    let misuse: std::collections::HashSet<String> = group_misuse_fields();
    let mut out: Vec<GroupFieldMisuse> = Vec::new();

    let emit =
        |out: &mut Vec<GroupFieldMisuse>, group_idx: usize, group_key: &str, bad: &[String]| {
            if !bad.is_empty() {
                out.push(GroupFieldMisuse {
                    index: group_idx,
                    group_key: group_key.to_string(),
                    fields: bad.to_vec(),
                });
            }
        };

    match format {
        crate::io::ConfigenFormat::Json => {
            let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
                return out;
            };
            let Some(arr) = value.get("groups").and_then(|v| v.as_array()) else {
                return out;
            };
            for (idx, g_val) in arr.iter().enumerate() {
                let Some(obj) = g_val.as_object() else {
                    continue;
                };
                let group_key = obj
                    .get("key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("<unknown>");
                let bad: Vec<String> = obj
                    .keys()
                    .filter_map(|k| misuse.get(k.as_str()).cloned())
                    .collect();
                emit(&mut out, idx, group_key, &bad);
            }
        }
        crate::io::ConfigenFormat::Toml => {
            let Ok(value) = toml::from_str::<toml::Value>(raw) else {
                return out;
            };
            let Some(arr) = value.get("groups").and_then(|v| v.as_array()) else {
                return out;
            };
            for (idx, g_val) in arr.iter().enumerate() {
                let Some(obj) = g_val.as_table() else {
                    continue;
                };
                let group_key = obj
                    .get("key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("<unknown>");
                let bad: Vec<String> = obj
                    .keys()
                    .filter_map(|k| misuse.get(k.as_str()).cloned())
                    .collect();
                emit(&mut out, idx, group_key, &bad);
            }
        }
    }
    out
}

/// `window.position` 写了不认识的字符串时,把**原文**捞回来.
///
/// 这个字段的反序列化走 [`WindowPositionPreset::from_str_compat`],认不出就返回
/// `None` —— 于是「写错了」和「压根没写」在类型上长得**一模一样**.两条后果:
///
/// - 作者写成 `"top_right"`(带下划线,而合法值是 `topright`)时窗口默默居中;要是
///   同时还写了 `x` / `y`,`position: None` 反倒**激活了坐标模式**,实际效果与
///   README 承诺的「以 position 为准,`x`/`y` 被忽略」正好相反.
/// - `validate` 说 OK —— 它拿到的 `WindowConfig` 里 `position` 就是 `None`.
///
/// 所以只能在 raw 文本上扫:解析后的类型已经分不出这两种情况了.同一件事有两个
/// 消费者(运行时 `info!` 日志、`validate` 报给作者 —— 他可能只在 CI 里看得到),
/// 实现只有这一处.
///
/// 返回第一个不认识的原文;解析失败 / 没写 / 写的是合法值(含 `centre` 别名)时返回 `None`.
pub fn find_unknown_window_position(
    raw: &str,
    format: crate::io::ConfigenFormat,
) -> Option<String> {
    let s = raw_string_at(raw, format, &["window", "position"])?;
    // `ALL` 里同时列了 `center` 与 `centre` 两个写法,所以英美拼写不会被误报.
    (!WindowPositionPreset::ALL.contains(&s.as_str())).then_some(s)
}

/// `output.reload_policy` 写了不认识的字符串时,把**原文**捞回来.
///
/// 与 [`find_unknown_window_position`] 同一个成因,但丢得更彻底:那个字段的
/// `Deserialize` 是**故意宽容**的(`ReloadPolicy` 自己实现了 `Deserialize`,认不出
/// 就回退 `None` —— 出错的配置不该阻塞启动),连"写错过"的痕迹都不留.
///
/// 宽容的代价落在作者身上:`reload_policy: "onchange"`(漏了下划线)会静静地什么都不
/// 监听,而 README 只说"未知字符串一律视作 `none`",作者读到的是"合法",不是"你写错了".
/// `validate` 报一句就够 —— 回退本身仍然照旧,不阻塞启动这条设计不变.
pub fn find_unknown_reload_policy(raw: &str, format: crate::io::ConfigenFormat) -> Option<String> {
    let s = raw_string_at(raw, format, &["output", "reload_policy"])?;
    // trim 只用来判断"是不是空串",**不能**拿 trim 后的串去比对:`ReloadPolicy` 的
    // 解析是逐字符相等,`"on_change "` 多一个空格运行时照样落 `none` —— 校验器要是
    // 替它 trim 一下,那个写法就永远不会被报出来.
    //
    // 空串例外:它落到的结果与字段缺失一模一样,报出来只是噪音.非空的错串照报不误.
    if s.trim().is_empty() || ReloadPolicy::NAMES.contains(&s.as_str()) {
        return None;
    }
    Some(s)
}

/// `ConfigSchema` **会读**的顶层键名.
///
/// 从 `ConfigSchema` 自己序列化出来的键现取,**不手抄一份**:手抄的那份一定会抄错 ——
/// `section_order` 明明是 `ConfigSchema` 的一个 `pub` 字段,却是 `#[serde(skip)]` 的
/// 解析产物(schema 作者写了也不生效),照着字段列表抄就会把它当成合法键放过去.
/// 而序列化出来的键集合与反序列化接受的键集合是同一份 derive 产出的,天然一致.
///
/// **前提:struct 上不能有 `skip_serializing_if`** —— 带了它的字段不出现在序列化结果里,
/// 而反序列化照样接受,于是"现取"出来的集合会比 serde 真正接受的少一个,写了那个字段
/// 的人反而被报成未知键.`ConfigItem` 正是如此(`option_values`),所以那边另走
/// [`config_item_keys`];`tests/cli_test.rs` 里有一条守卫钉住这个前提(它拿源码里的
/// `pub` 字段减 `#[serde(skip)]` 对着现取的集合比,加了 `skip_serializing_if` 立刻变红).
pub fn schema_top_level_keys() -> std::collections::BTreeSet<String> {
    serialized_keys(ConfigSchema::default())
}

/// 一个值序列化成 JSON object 之后的键名集合.
///
/// 这几处"现取键名"共用的一步.存在理由见 [`schema_top_level_keys`]:字段列表的
/// 第二份拷贝迟早会过期,而 derive 出来的序列化键就是反序列化接受的那些(有
/// `skip_serializing_if` 时例外,调用方负责补回来并写明理由).
fn serialized_keys<T: serde::Serialize>(value: T) -> std::collections::BTreeSet<String> {
    serde_json::to_value(value)
        .expect("这些 struct 都是纯数据,必须能序列化成 JSON")
        .as_object()
        .expect("这些 struct 都序列化成 JSON object")
        .keys()
        .cloned()
        .collect()
}

/// `ConfigItem` **会读**的键名.
///
/// 比 `serialized_keys` 多一个:`option_values` 带 `skip_serializing_if`(它默认是
/// `None`,而 TOML 表达不了 `None`,所以序列化时必须跳过),但 serde **照样会读它** ——
/// 它是 README 里 `string_enum` 一节的正式字段.直接拿序列化结果当"合法键"的话,
/// 写这个字段的人会被报成未知键.
///
/// 补的这一个由守卫钉住:`tests/cli_test.rs` 要求现取的集合等于
/// 「`pub` 字段 − `#[serde(skip)]`」 —— 少补一个、或将来又多一个同类字段,都会变红.
pub fn config_item_keys() -> std::collections::BTreeSet<String> {
    let mut keys = serialized_keys(ConfigItem::default());
    keys.insert("option_values".to_string());
    keys
}

/// `ConfigGroup` **会读**的键名(现取;这个 struct 没有 `skip_serializing_if`,无需补偿).
pub fn config_group_keys() -> std::collections::BTreeSet<String> {
    serialized_keys(ConfigGroup::default())
}

/// 一个 struct 的键名集合,从**全默认实例**上现取 —— `seed` 是构造那个实例的 JSON.
///
/// 不要求 `T: Default`:走的是"反序列化一个几乎空的 object",前提是字段都带
/// `#[serde(default)]`.`OutputConfig` 的 `path` 是必填,所以它要一个 seed 把必填项
/// 填上 —— 填什么**值**不影响键名,只要类型对.
///
/// **构造不出来就返回空集**,不 panic:这段代码在启动路径上(`parse_schema_with_warnings`
/// 也会调).真有谁给这些 struct 加了个新的必填字段,该有的是测试变红 ——
/// `tests/cli_test.rs` 的 `schema_section_keys_covers_every_table_section` 钉住这一点,
/// 而不是用户开不了程序.
fn default_instance_keys<T: serde::de::DeserializeOwned + serde::Serialize>(
    seed: serde_json::Value,
) -> std::collections::BTreeSet<String> {
    serde_json::from_value::<T>(seed)
        .map(serialized_keys)
        .unwrap_or_default()
}

/// 顶层**表段**的键名清单:`(段名, 该段 struct 会读的键)`.
///
/// 键集全部现取,理由同 [`schema_top_level_keys`] —— 手抄的清单迟早跟 struct 对不上.
/// 这几个 struct 同时挂在 `tests/cli_test.rs` 的
/// `derived_key_sets_cover_every_deserializable_field` 上,谁给它们加了
/// `skip_serializing_if`(现取会漏掉那个字段,写它的人反被报成未知键)会当场变红.
///
/// 不收 `actions`(键名是作者自取的,没有"已知集合"可言)与 `section_order`
/// (解析产物,不是作者写的字段 —— 见 [`schema_top_level_keys`]).
pub fn schema_section_keys() -> Vec<(&'static str, std::collections::BTreeSet<String>)> {
    use serde_json::json;
    vec![
        ("window", default_instance_keys::<WindowConfig>(json!({}))),
        // `path` 是必填(其余字段都有 `#[serde(default)]`),seed 里必须给它一个.
        (
            "output",
            default_instance_keys::<OutputConfig>(json!({"path": ""})),
        ),
        ("font", default_instance_keys::<FontConfig>(json!({}))),
        ("ui", default_instance_keys::<UiConfig>(json!({}))),
        (
            "post_save",
            default_instance_keys::<PostSaveConfig>(json!({})),
        ),
        ("motion", default_instance_keys::<MotionConfig>(json!({}))),
    ]
}

/// 顶层某个表段里写着、而对应的 struct **读都不会读**的键.
///
/// 与 [`unknown_top_level_keys`] 同一套道理,只是往里走了一层:`ConfigSchema` 自己的
/// 字段全带 `#[serde(default)]`,这些子 struct 也没有 `deny_unknown_fields` ——
/// 段里拼错一个键照样解析成功、照样启动,只是那一行等于没写.实测 `[font]` 里写
/// `faimly = "X"` 拿到的仍是 `OK` + 退出码 0,而"键名拼错"按
/// [`unknown_item_and_group_keys`] 的说法恰恰是作者最容易碰上的那一类.
///
/// 返回 `(位置, 键名)`,位置形如 `[font]` —— 与 `unknown_item_and_group_keys`
/// 那套坐标不同(那边带条目自己的 key),因为这里就是一层平表.
///
/// **只到这一层**.再往下的表(`[window]` / `[motion]` 内部没有子表;
/// `[post_save]` 的 commands 是数组不是表)不再递归:数组元素要另一套坐标,
/// 而那几个 struct 是内部翻译用的,不是作者手写的面.
pub fn unknown_section_keys(raw: &str, format: crate::io::ConfigenFormat) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (section, known) in schema_section_keys() {
        for key in table_keys_at(raw, format, section) {
            if !known.contains(&key) {
                out.push((format!("[{section}]"), key));
            }
        }
    }
    out
}

/// manifest 顶层表段的键名:`[font]` / `[ui]` / `[log]`.
///
/// 与 [`schema_section_keys`] 同一个理由:键集现取,不手抄.`log` 的子段
/// (`system` / `post_save`)另见 [`manifest_log_section_keys`].
pub fn manifest_section_keys() -> Vec<(&'static str, std::collections::BTreeSet<String>)> {
    use serde_json::json;
    vec![
        ("font", default_instance_keys::<FontConfig>(json!({}))),
        ("ui", default_instance_keys::<UiConfig>(json!({}))),
        ("log", serialized_keys(LogConfig::default())),
    ]
}

/// manifest `log` 的子段键名:`[log.system]` / `[log.post_save]`.
pub fn manifest_log_section_keys()
-> Vec<(&'static [&'static str], std::collections::BTreeSet<String>)> {
    use serde_json::json;
    vec![
        (
            &["log", "system"],
            default_instance_keys::<SystemLogConfig>(json!({})),
        ),
        (
            &["log", "post_save"],
            default_instance_keys::<PostSaveLogConfig>(json!({})),
        ),
    ]
}

/// manifest 表段内部写着、而对应 struct **读都不会读**的键.
///
/// 返回 `(段路径, 键名)`,段路径已经带方括号(如 `"[log.system]"`),可直接拼进
/// `lint.unknown_field_in_section`.此前 `lint_manifest` 只查顶层键与 `schemas[]`
/// 条目键,`[font] faimly` / `[log.system] enable` 会让 `validate` 输出 OK ——
/// 同一类错误写在 schema 里却会被报出来.
pub fn unknown_manifest_section_keys(
    raw: &str,
    format: crate::io::ConfigenFormat,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (section, known) in manifest_section_keys() {
        for key in table_keys_at(raw, format, section) {
            if !known.contains(&key) {
                out.push((format!("[{section}]"), key));
            }
        }
    }
    for (path, known) in manifest_log_section_keys() {
        let at = format!("[{}]", path.join("."));
        for key in table_keys_at_path(raw, format, path) {
            if !known.contains(&key) {
                out.push((at.clone(), key));
            }
        }
    }
    out
}

/// 沿 `path` 取嵌套表那一层的键名.段不存在 / 不是表 / 文档解析不了 → 空.
fn table_keys_at_path(raw: &str, format: crate::io::ConfigenFormat, path: &[&str]) -> Vec<String> {
    match format {
        crate::io::ConfigenFormat::Json => {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
                return Vec::new();
            };
            let mut cur = &v;
            for seg in path {
                let Some(next) = cur.get(*seg) else {
                    return Vec::new();
                };
                cur = next;
            }
            cur.as_object()
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default()
        }
        crate::io::ConfigenFormat::Toml => {
            let Ok(v) = toml::from_str::<toml::Value>(raw) else {
                return Vec::new();
            };
            let mut cur = &v;
            for seg in path {
                let Some(next) = cur.get(*seg) else {
                    return Vec::new();
                };
                cur = next;
            }
            cur.as_table()
                .map(|t| t.keys().cloned().collect())
                .unwrap_or_default()
        }
    }
}

/// manifest 顶层 `section` 那一层的键名.该段不存在 / 不是表 / 整个文档解析不了 → 空.
fn table_keys_at(raw: &str, format: crate::io::ConfigenFormat, section: &str) -> Vec<String> {
    match format {
        crate::io::ConfigenFormat::Json => serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|v| Some(v.get(section)?.as_object()?.keys().cloned().collect()))
            .unwrap_or_default(),
        crate::io::ConfigenFormat::Toml => toml::from_str::<toml::Value>(raw)
            .ok()
            .and_then(|v| Some(v.get(section)?.as_table()?.keys().cloned().collect()))
            .unwrap_or_default(),
    }
}

/// `Manifest` **会读**的顶层键名(现取,理由同 [`schema_top_level_keys`]).
pub fn manifest_top_level_keys() -> std::collections::BTreeSet<String> {
    serialized_keys(Manifest::default())
}

/// `ManifestEntry` **会读**的键名.
///
/// `ManifestEntry` 没实现 `Default`(`id` / `name` / `path` 都必填),所以这里造一个
/// 空壳再序列化 —— 造的是**键名**,不是一个能用的 manifest 条目.与 schema 那边
/// 同一个理由:手抄一份键名清单迟早会跟 struct 对不上.
pub fn manifest_entry_keys() -> std::collections::BTreeSet<String> {
    serialized_keys(ManifestEntry {
        id: String::new(),
        name: String::new(),
        path: std::path::PathBuf::new(),
    })
}

/// 文档里 manifest 条目上写了、而 `ManifestEntry` 读都不会读的键:`(第几条, 键名)`.
///
/// `ManifestEntry` 同样没有 `deny_unknown_fields`,所以条目上多写一个键
/// (`icon` 这种早年被删掉的字段)会被 serde 默默丢掉 —— manifest 照常加载,
/// 界面上那一项少了个图标,谁也不会想到是 schema 文件里的哪一行没生效.
pub fn unknown_manifest_entry_keys(
    raw: &str,
    format: crate::io::ConfigenFormat,
) -> Vec<(usize, String)> {
    let known = manifest_entry_keys();
    let entries: Vec<Vec<String>> = match format {
        crate::io::ConfigenFormat::Json => serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|v| {
                v.get("schemas").and_then(|s| s.as_array()).map(|arr| {
                    arr.iter()
                        .filter_map(|e| e.as_object().map(|o| o.keys().cloned().collect()))
                        .collect()
                })
            })
            .unwrap_or_default(),
        crate::io::ConfigenFormat::Toml => toml::from_str::<toml::Value>(raw)
            .ok()
            .and_then(|v| {
                v.get("schemas").and_then(|s| s.as_array()).map(|arr| {
                    arr.iter()
                        .filter_map(|e| e.as_table().map(|t| t.keys().cloned().collect()))
                        .collect()
                })
            })
            .unwrap_or_default(),
    };
    entries
        .into_iter()
        .enumerate()
        .flat_map(|(i, keys)| {
            keys.into_iter()
                .filter(|k| !known.contains(k))
                .map(move |k| (i, k))
        })
        .collect()
}

/// 文档里配置项 / 分组上写了、而 `ConfigItem` / `ConfigGroup` 读都不会读的键.
///
/// 返回 `(位置, 键名)`.位置带上条目自己的 `key`(如果写了),形如
/// `configs[3] ("server_host")` —— 让人去数第 4 个 `[[configs]]` 是没道理的,
/// 分组里还多一层下标.
///
/// 这是作者最容易碰上的那一类:字段名拼错(`lable` / `defualt`)在别处都有兜底
/// (`validate` 报类型不对、报值不认识),唯独**键名本身**拼错了谁都不说话 ——
/// serde 对认不得的键一律默默忽略,界面照常渲染,只是那一项少了你写的东西.
pub fn unknown_item_and_group_keys(
    raw: &str,
    format: crate::io::ConfigenFormat,
) -> Vec<(String, String)> {
    // (位置, 键名, 是不是配置项)
    let scopes: Vec<(String, Vec<String>, bool)> = match format {
        crate::io::ConfigenFormat::Json => json_scopes(raw),
        crate::io::ConfigenFormat::Toml => toml_scopes(raw),
    };

    let item_keys = config_item_keys();
    let group_keys = config_group_keys();
    // group 上写 item 专属字段由 `find_group_field_misuse` 单独报,消息会说清
    // "这些字段只对 ConfigItem 生效,请移到 items[] 内".那类键在 `group_keys` 里
    // 当然找不到,但对作者说"没有这个字段名"是**错的** —— 字段名是对的,只是位置不对.
    // 两边都报会让同一条错出现两次,其中一条还把人往错方向带;而它现在报 error,
    // 一条指错方向的 error 足以让人改错地方.所以这一层让位给更有用的那条诊断.
    let misplaced_item_fields = group_misuse_fields();
    // 取引用再进 `move` 闭包:引用是 Copy,而 `HashSet` 不是 —— 直接 `move`
    // 会被第一个 `flat_map` 迭代吞掉.
    let misplaced = &misplaced_item_fields;
    scopes
        .into_iter()
        .flat_map(|(at, keys, is_item)| {
            let known = if is_item { &item_keys } else { &group_keys };
            keys.into_iter()
                .filter(move |k| !known.contains(k) && (is_item || !misplaced.contains(k)))
                .map(move |k| (at.clone(), k))
        })
        .collect()
}

/// `[{位置} ({key})]`.
///
/// `key` 在 `ConfigItem` / `ConfigGroup` 上都是**必填**的(没有 `#[serde(default)]`),
/// 所以解析得过去的文档里它一定在 —— 唯一会退化成"只报下标"的情况是空串,而那种条目
/// 本来就会被校验丢掉.退化的意义在于:报出来的位置仍能指回文件里的那一行.
fn at(prefix: &str, key: &str) -> String {
    if key.is_empty() {
        return prefix.to_owned();
    }
    format!("{prefix} ({key:?})")
}

/// JSON 侧的两层遍历.
///
/// 与 TOML 侧各写一遍(而不是抽一层"格式无关的 Value")是有意的:两边的差别不是
/// 改个方法名就完事,`serde_json::Value` 和 `toml::Value` 之间还隔着 `nan` / `inf`
/// 这类转不过去的值 —— 抽出来的那层一旦在哪一边静默失效,整条扫描就没了声音,
/// 而那正是这条检查要防的失败(见 `raw_string_at` 里的同类注释).
/// 条目自己的 `key`(两个 struct 上都是必填;类型不对时当空串,只影响位置标签).
fn key_of_json(t: &serde_json::Map<String, serde_json::Value>) -> &str {
    t.get("key").and_then(|k| k.as_str()).unwrap_or("")
}

/// 见 [`key_of_json`].
fn key_of_toml(t: &toml::map::Map<String, toml::Value>) -> &str {
    t.get("key").and_then(|k| k.as_str()).unwrap_or("")
}

fn json_scopes(raw: &str) -> Vec<(String, Vec<String>, bool)> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let configs = v.get("configs").and_then(|c| c.as_array());
    for (i, e) in configs.into_iter().flatten().enumerate() {
        let Some(t) = e.as_object() else { continue };
        out.push((
            at(&format!("configs[{i}]"), key_of_json(t)),
            t.keys().cloned().collect(),
            true,
        ));
    }
    let groups = v.get("groups").and_then(|g| g.as_array());
    for (i, g) in groups.into_iter().flatten().enumerate() {
        let Some(t) = g.as_object() else { continue };
        out.push((
            at(&format!("groups[{i}]"), key_of_json(t)),
            t.keys().cloned().collect(),
            false,
        ));
        let items = t.get("items").and_then(|x| x.as_array());
        for (j, it) in items.into_iter().flatten().enumerate() {
            let Some(u) = it.as_object() else { continue };
            out.push((
                at(&format!("groups[{i}].items[{j}]"), key_of_json(u)),
                u.keys().cloned().collect(),
                true,
            ));
        }
    }
    out
}

/// TOML 侧的两层遍历(与 [`json_scopes`] 逐句对应).
fn toml_scopes(raw: &str) -> Vec<(String, Vec<String>, bool)> {
    let Ok(v) = toml::from_str::<toml::Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let configs = v.get("configs").and_then(|c| c.as_array());
    for (i, e) in configs.into_iter().flatten().enumerate() {
        let Some(t) = e.as_table() else { continue };
        out.push((
            at(&format!("configs[{i}]"), key_of_toml(t)),
            t.keys().cloned().collect(),
            true,
        ));
    }
    let groups = v.get("groups").and_then(|g| g.as_array());
    for (i, g) in groups.into_iter().flatten().enumerate() {
        let Some(t) = g.as_table() else { continue };
        out.push((
            at(&format!("groups[{i}]"), key_of_toml(t)),
            t.keys().cloned().collect(),
            false,
        ));
        let items = t.get("items").and_then(|x| x.as_array());
        for (j, it) in items.into_iter().flatten().enumerate() {
            let Some(u) = it.as_table() else { continue };
            out.push((
                at(&format!("groups[{i}].items[{j}]"), key_of_toml(u)),
                u.keys().cloned().collect(),
                true,
            ));
        }
    }
    out
}

/// 文档顶层的键名(按首次出现顺序).文档不是 map / 扫不动 → 空.
pub fn top_level_keys(raw: &str, format: crate::io::ConfigenFormat) -> Vec<String> {
    match format {
        crate::io::ConfigenFormat::Json => serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|v| v.as_object().map(|o| o.keys().cloned().collect()))
            .unwrap_or_default(),
        crate::io::ConfigenFormat::Toml => toml::from_str::<toml::Value>(raw)
            .ok()
            .and_then(|v| v.as_table().map(|t| t.keys().cloned().collect()))
            .unwrap_or_default(),
    }
}

/// 文档顶层写下、而 schema **读都不会读**的键.
///
/// 存在的理由:`ConfigSchema` 每个字段都是 `#[serde(default)]`,于是**空文件、
/// 别人的 TOML、manifest、顶层键全拼错的文档全都能解析成功**,然后一条检查都不触发.
/// serde 不认识某个键时不会说话,只有把文档的键和 schema 认得的键摆在一起才看得出来.
///
/// **只管顶层这一层**.往里三层的键各有各的收口:配置项 / 分组走
/// [`unknown_item_and_group_keys`],顶层那六个**表段**(`[font]` / `[window]` /
/// `[output]` / `[ui]` / `[post_save]` / `[motion]`)走 [`unknown_section_keys`].
/// 那段"表段的键还没管"的说明在这里挂了很久,后来补上了 —— 每条未知键的扫描都
/// 必须在**两层都覆盖**上,漏一层是静默的(`groups[].items` 就漏过一次,见
/// `all_items_with_scope` 的说明).
pub fn unknown_top_level_keys(raw: &str, format: crate::io::ConfigenFormat) -> Vec<String> {
    let known = schema_top_level_keys();
    top_level_keys(raw, format)
        .into_iter()
        .filter(|k| k != "$schema" && !known.contains(k))
        .collect()
}

/// 文档顶层写下、而 manifest **读都不会读**的键(判据与 [`unknown_top_level_keys`]
/// 同源,只是把"schema 认得的键"换成"manifest 认得的键").
pub fn unknown_manifest_top_level_keys(
    raw: &str,
    format: crate::io::ConfigenFormat,
) -> Vec<String> {
    let known = manifest_top_level_keys();
    top_level_keys(raw, format)
        .into_iter()
        .filter(|k| !known.contains(k))
        .collect()
}

/// `ui` 表段里是否显式写了 `key` 这个键.
///
/// 判据走 raw 而不是解析后的 `UiConfig`:那个结构里每个 bool 都带 `#[serde(default)]`,
/// "显式写了 `false`"与"压根没写"解析完长得一模一样,而废弃警告要区分的**正是**这件事
/// —— 从示例 manifest 抄了一整块 `ui` 配置的人,抄到的是一堆 `false`,他同样需要知道
/// 其中某个键已经不作数了.
pub fn ui_section_key_present(raw: &str, format: crate::io::ConfigenFormat, key: &str) -> bool {
    match format {
        crate::io::ConfigenFormat::Json => serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .is_some_and(|v| v.get("ui").is_some_and(|u| u.get(key).is_some())),
        crate::io::ConfigenFormat::Toml => toml::from_str::<toml::Value>(raw)
            .ok()
            .is_some_and(|v| v.get("ui").is_some_and(|u| u.get(key).is_some())),
    }
}

/// 这份文档更像 manifest 还是更像 schema.
///
/// `schemas` / `lock_edits` 只有 `Manifest` 会读,看到就直接判 manifest.
/// `version` 是弱信号 —— 用户手写 schema 时也可能顺手写一个,所以只有当文件里
/// **没有任何 schema 独有键**(`configs` / `output` / `window` ...)时才把它当 manifest.
/// 两边共享的 `title` / `theme` 之流不算数,只写了个 `title` 的 manifest 会被当成
/// schema,这是可接受的:那种文件两边读出来都不报错.
pub fn looks_like_manifest(raw: &str, format: crate::io::ConfigenFormat) -> bool {
    let keys = top_level_keys(raw, format);
    if keys.iter().any(|k| k == "schemas" || k == "lock_edits") {
        return true;
    }
    if !keys.iter().any(|k| k == "version") {
        return false;
    }
    let manifest_keys = manifest_top_level_keys();
    let schema_only: std::collections::BTreeSet<String> = schema_top_level_keys()
        .into_iter()
        .filter(|k| !manifest_keys.contains(k))
        .collect();
    !keys.iter().any(|k| schema_only.contains(k))
}

/// 从**原始文本**里取一个嵌套的字符串字段.
///
/// 存在的理由只有一个:这些字段在反序列化时就把字符串本身丢掉了 ——
/// `window.position` 把"写错"和"没写"合并成同一个 `None`,`output.reload_policy`
/// 由自定义 `Deserialize` 直接吞掉.拿到类型之后已经分不出这两种情况,只能回文本上看.
///
/// 解析失败 / 路径上任何一段缺失 / 那一段不是字符串 → `None`(没写或写成了别的类型,
/// 都归别的检查管).
fn raw_string_at(raw: &str, format: crate::io::ConfigenFormat, path: &[&str]) -> Option<String> {
    // 两个格式各走各的:`toml::Value -> serde_json::Value` 转一道能省掉下面三行,
    // 但 `nan` / `inf` 这类值转不过去 —— 一失败整条扫描就**静默**失效,而那正是
    // 本函数要防的那种失败.
    match format {
        crate::io::ConfigenFormat::Json => {
            let v = serde_json::from_str::<serde_json::Value>(raw).ok()?;
            let mut cur = &v;
            for seg in path {
                cur = cur.get(seg)?;
            }
            Some(cur.as_str()?.to_owned())
        }
        crate::io::ConfigenFormat::Toml => {
            let v = toml::from_str::<toml::Value>(raw).ok()?;
            let mut cur = &v;
            for seg in path {
                cur = cur.get(seg)?;
            }
            Some(cur.as_str()?.to_owned())
        }
    }
}

/// 中间表示:raw 扫描阶段记录"raw 中第 N 次出现的 [[configs]] / [[groups]]",
/// 再用索引从已 parse 的 schema 里查 key.这避免了依赖 `toml::Value` 的容器
/// 顺序(`toml::Value::Table` 把同 key 的多个 [[xxx]] 合并,丢失后续插入位置).
#[derive(Debug)]
enum RawSectionMarker {
    /// raw 中第 N 次出现的根级 `[[configs]]`
    ConfigIdx(usize),
    /// raw 中第 N 次出现的根级 `[[groups]]`
    GroupIdx(usize),
}

/// 从 raw 文本扫描顶层 `configs` / `groups` 数组的相对出现顺序,作为
/// `ConfigSchema::section_order` 的值.
///
/// - **TOML**:**直接扫描 raw 文本**找根级 `[[xxx]]` 头(路径无点),按出现
///   先后累加 `configs` / `groups` 计数,再用索引从已 parse 的
///   `schema.configs[N].key` / `schema.groups[N].key` 解析 key.
///   *不能用 `toml::Value::Table` iter*:它把多个 `[[configs]]` 合并到
///   同一个数组,但顶层 key 的插入位置只反映**首次出现**,后续
///   `[[configs]]` 不会在 parent table 里产生新条目 — 用户文件中
///   `[[configs]]` a → `[[groups]]` b → `[[configs]]` c 的真实源序会丢.
/// - **JSON**:`serde_json::Value::Object`(`preserve_order` feature 已开).
/// - raw 解析失败 / 不含 `configs` / `groups` 顶层条目 → `None`,渲染走
///   legacy 3 阶段 fallback.
///
/// 同 key 同时出现在顶层 `configs` 与某 `group.items` 时,`SectionKind::Config`
/// 被丢弃 —— group.items 赢;与既有 `all_items()` 阶段 1→2 的优先级对齐.
fn compute_section_order(
    schema: &ConfigSchema,
    raw_config_keys: &[String],
    raw: &str,
    format: crate::io::ConfigenFormat,
) -> Option<SectionOrder> {
    use std::collections::HashSet;

    // 中间表示:扫描阶段只记"第 N 个顶层 [[configs]] / [[groups]]",
    // 再用索引从 **raw 快照** 里查 key(retain 之前拍的,非法项被丢掉也不会漂移).
    // 这样既不依赖 `toml::Value` 的容器顺序,又能让后续 dedup / skip 逻辑保持稳定.
    let markers: Vec<RawSectionMarker> = match format {
        crate::io::ConfigenFormat::Json => {
            let v: serde_json::Value = serde_json::from_str(raw).ok()?;
            let obj = v.as_object()?;
            let mut out = Vec::new();
            for (k, val) in obj {
                match (k.as_str(), val.as_array()) {
                    ("configs", Some(arr)) => {
                        for (i, entry) in arr.iter().enumerate() {
                            if entry.get("key").and_then(|x| x.as_str()).is_some() {
                                out.push(RawSectionMarker::ConfigIdx(i));
                            }
                        }
                    }
                    ("groups", Some(arr)) => {
                        for (i, entry) in arr.iter().enumerate() {
                            if entry.get("key").and_then(|x| x.as_str()).is_some() {
                                out.push(RawSectionMarker::GroupIdx(i));
                            }
                        }
                    }
                    _ => {}
                }
            }
            out
        }
        crate::io::ConfigenFormat::Toml => scan_toml_root_array_of_tables(raw),
    };

    if markers.is_empty() {
        return None;
    }

    // group.items 已声明的 key → 与顶层 configs 同 key 时 group 版本赢.
    let group_item_keys: HashSet<String> = schema
        .groups
        .as_ref()
        .map(|gs| {
            gs.iter()
                .flat_map(|g| g.items.iter().map(|i| i.key.clone()))
                .collect()
        })
        .unwrap_or_default();
    // retain 之后真正留下的顶层 key:被 validate_item 丢掉的不该再出现在 order 里.
    let kept_keys: HashSet<&str> = schema.configs.iter().map(|c| c.key.as_str()).collect();

    let mut order: SectionOrder = Vec::with_capacity(markers.len());
    for m in markers {
        match m {
            RawSectionMarker::ConfigIdx(i) => {
                // 按 **raw** 下标查快照,不查 retain 之后的 schema.configs ——
                // 非法项被丢掉后下标会漂移,后面的字段会被挪到前面或直接跳过.
                let Some(key) = raw_config_keys.get(i).cloned() else {
                    continue;
                };
                if !kept_keys.contains(key.as_str()) {
                    // 这一项是 raw 里有、但被 validate_item 丢掉的 —— 保持既有契约:
                    // section_order 不引用已经不存在的 key.
                    continue;
                }
                if group_item_keys.contains(&key) {
                    info!(
                        "section_order 跳过顶层 configs 条目:key={key} 已在 group.items 内声明,group 版本优先"
                    );
                    continue;
                }
                order.push(SectionKind::Config(key));
            }
            RawSectionMarker::GroupIdx(i) => {
                let Some(g) = schema.groups.as_ref().and_then(|gs| gs.get(i)) else {
                    continue;
                };
                order.push(SectionKind::Group(g.key.clone()));
            }
        }
    }

    // 只有覆盖**全部**字段的 order 才可用.渲染端只遍历 order、没有兜底:
    // 扫描器漏掉一段(TOML 根级 `configs = [...]` 内联数组、字符串/注释里的
    // `'''` 打乱多行计数、非法项下标漂移……)就会让整块字段从界面消失,
    // 而它们仍然参与写盘.覆盖不全时退回 legacy 三阶段渲染,宁可顺序不完美.
    let mut covered: HashSet<&str> = HashSet::new();
    for sec in &order {
        match sec {
            SectionKind::Config(key) => {
                covered.insert(key.as_str());
            }
            SectionKind::Group(key) => {
                if let Some(g) = schema
                    .groups
                    .as_ref()
                    .and_then(|gs| gs.iter().find(|g| &g.key == key))
                {
                    for item in &g.items {
                        covered.insert(item.key.as_str());
                    }
                }
            }
        }
    }
    let missing: Vec<&str> = schema
        .all_items()
        .into_iter()
        .map(|i| i.key.as_str())
        .filter(|k| !covered.contains(k))
        .collect();
    if !missing.is_empty() {
        info!("section_order 只覆盖了部分字段(section_order 缺失 {missing:?}),退回 legacy 渲染");
        return None;
    }

    if order.is_empty() { None } else { Some(order) }
}

/// 扫描 raw TOML 文本,收集所有**根级** `[[xxx]]` 头的源序与 nth-index.
///
/// - 路径含 `.`(如 `[[configs.actions]]` / `[[groups.items]]`)视为嵌套,不收.
/// - 只收 `[[configs]]` 与 `[[groups]]`(其他顶层 [[xxx]] 与本特性无关).
/// - 注释行(`#` 开头)跳过;多行字符串 `"""..."""` / `'''...'''` 内部也跳过
///   —— 跨行奇偶计数器统计 `"""` / `'''` 出现次数,简单但足够.
/// - `[[xxx]]` 必须出现在 trim_start 后行首,避免 mid-line 表达式(如 inline
///   数组 `arr = [[1,2]]`)被误判为顶层 header.
fn scan_toml_root_array_of_tables(raw: &str) -> Vec<RawSectionMarker> {
    let mut result = Vec::new();
    let mut config_count = 0usize;
    let mut group_count = 0usize;
    // 跨行的奇偶计数器:""" 出现 1 次 = 进入多行字符串,2 次 = 离开,3 次 = 再次进入...
    let mut triple_dquote_depth: i32 = 0;
    let mut triple_squote_depth: i32 = 0;

    for line in raw.lines() {
        // 1. 维护多行字符串深度.
        triple_dquote_depth += line.matches("\"\"\"").count() as i32;
        triple_squote_depth += line.matches("'''").count() as i32;
        let inside_multiline = (triple_dquote_depth % 2 != 0) || (triple_squote_depth % 2 != 0);
        if inside_multiline {
            continue;
        }

        // 2. 注释行跳过.
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            continue;
        }

        // 3. `[[xxx]]` 必须出现在 trim_start 后行首.
        if !trimmed.starts_with("[[") {
            continue;
        }
        let after = &trimmed[2..];
        let Some(end) = after.find("]]") else {
            continue;
        };
        let content = after[..end].trim();
        if content.contains('.') {
            continue; // 嵌套
        }
        match content {
            "configs" => {
                result.push(RawSectionMarker::ConfigIdx(config_count));
                config_count += 1;
            }
            "groups" => {
                result.push(RawSectionMarker::GroupIdx(group_count));
                group_count += 1;
            }
            _ => {}
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 不认识的 `position` 串必须**原文**捞得回来.
    ///
    /// 这件事只有 raw 文本做得到:`WindowConfig::position` 是
    /// `Option<WindowPositionPreset>`,写错了和没写都是 `None`,解析之后分不出来 ——
    /// 所以 `validate` 拿到 schema 也没法报,只能看原始字符串.
    #[test]
    fn unknown_window_position_is_reported_from_raw() {
        let json = |pos: &str| {
            format!(
                r#"{{"configs":[{{"key":"a","label":"A","type":"boolean","default":true}}],
                    "window":{{"position":"{pos}"}}}}"#
            )
        };
        let toml = |pos: &str| {
            format!(
                "[[configs]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"boolean\"\ndefault = true\n\
                 [window]\nposition = \"{pos}\"\n"
            )
        };

        for bad in ["top_right", "top-left", "northwest", "TopLeft", ""] {
            assert_eq!(
                find_unknown_window_position(&json(bad), crate::io::ConfigenFormat::Json)
                    .as_deref(),
                Some(bad),
                "JSON 里 {bad:?} 应当被判为不认识"
            );
            assert_eq!(
                find_unknown_window_position(&toml(bad), crate::io::ConfigenFormat::Toml)
                    .as_deref(),
                Some(bad),
                "TOML 里 {bad:?} 应当被判为不认识"
            );
        }

        // 合法值:9 个预设 + `centre` 别名,大小写敏感(全小写是 ADR-0005 定的风格).
        for good in WindowPositionPreset::ALL {
            assert_eq!(
                find_unknown_window_position(&json(good), crate::io::ConfigenFormat::Json),
                None,
                "{good:?} 是合法值,不该被报出来"
            );
        }

        // 「没写」的几种形式都不能误报 —— `null` 是合法写法(显式要坐标模式).
        assert_eq!(
            find_unknown_window_position(
                r#"{"configs":[],"window":{"position":null}}"#,
                crate::io::ConfigenFormat::Json
            ),
            None
        );
        assert_eq!(
            find_unknown_window_position(
                r#"{"configs":[],"window":{"width":800}}"#,
                crate::io::ConfigenFormat::Json
            ),
            None
        );
        assert_eq!(
            find_unknown_window_position(r#"{"configs":[]}"#, crate::io::ConfigenFormat::Json),
            None
        );
        // raw 本身不合法时交给上层报 Parse,这里不能抢着说话.
        assert_eq!(
            find_unknown_window_position("{ not json", crate::io::ConfigenFormat::Json),
            None
        );
    }

    /// `output.reload_policy` 是同一个成因的另一个字段,而且丢得更彻底:自定义
    /// `Deserialize` 把认不得的串直接吞成 `None`(宽容是**有意**的),"写错"在类型上
    /// 根本不存在.大小写不匹配也算写错 —— 这个字段逐字符比较,不做 trim / 小写归一.
    #[test]
    fn unknown_reload_policy_is_reported_from_raw() {
        let json = |p: &str| format!(r#"{{"output":{{"path":"out.json","reload_policy":"{p}"}}}}"#);
        let toml = |p: &str| format!("[output]\npath = \"out.json\"\nreload_policy = \"{p}\"\n");

        for bad in ["onchange", "on-change", "ON_CHANGE", "on_change "] {
            assert_eq!(
                find_unknown_reload_policy(&json(bad), crate::io::ConfigenFormat::Json).as_deref(),
                Some(bad),
                "JSON 里 {bad:?} 应当被判为不认识"
            );
            assert_eq!(
                find_unknown_reload_policy(&toml(bad), crate::io::ConfigenFormat::Toml).as_deref(),
                Some(bad),
                "TOML 里 {bad:?} 应当被判为不认识"
            );
        }
        for good in ReloadPolicy::NAMES {
            assert_eq!(
                find_unknown_reload_policy(&json(good), crate::io::ConfigenFormat::Json),
                None,
                "{good:?} 是合法值,不该被报出来"
            );
            assert_eq!(
                find_unknown_reload_policy(&toml(good), crate::io::ConfigenFormat::Toml),
                None,
                "{good:?} 是合法值,不该被报出来"
            );
        }
        // 「没写」的几种形式都不能误报,`null` 在内.空串也按"没写"处理 —— 它落到的
        // 结果与字段缺失完全一样(`null` 与 `""` 都走 `unwrap_or_default`).
        for raw in [
            r#"{"output":{"path":"out.json","reload_policy":""}}"#,
            r#"{"output":{"path":"out.json"}}"#,
            r#"{"output":{"path":"out.json","reload_policy":null}}"#,
            r#"{"output":null}"#,
            r#"{"configs":[]}"#,
        ] {
            assert_eq!(
                find_unknown_reload_policy(raw, crate::io::ConfigenFormat::Json),
                None,
                "{raw} 不该被报出来"
            );
        }
        assert_eq!(
            find_unknown_reload_policy("{ not json", crate::io::ConfigenFormat::Json),
            None
        );
    }

    /// [`ReloadPolicy::NAMES`] 是给报错用的清单,**必须与 serde 两侧都对得上**:
    /// 上面那条测试只能验"清单里的串不被告警",验不了清单本身写对没有 —— 把
    /// `"on_change"` 写成 `"onchange"`,它照样静默通过.
    #[test]
    fn reload_policy_names_round_trip_through_serde() {
        for name in ReloadPolicy::NAMES {
            let quoted = format!("\"{name}\"");
            let parsed: ReloadPolicy = serde_json::from_str(&quoted).expect("应当能解析");
            assert_eq!(
                serde_json::to_string(&parsed).expect("应当能序列化"),
                quoted,
                "{name:?} 解析出来不是它自己 —— 清单与 Deserialize / Serialize 对不上"
            );
        }
    }

    /// 两个 group 用同一个 `key` 时,后一个要被**改名**保住,而不是连 items 一起消失.
    ///
    /// 回归的是 `groups.retain(|g| seen.insert(g.key))` 那个写法:它会静默吞掉整个
    /// group —— 界面上凭空少一整块字段,而且没有任何告警,用户无从查起.
    #[test]
    fn duplicate_group_key_is_renamed_not_dropped() {
        let raw = r#"{
          "title": "T",
          "groups": [
            {"key":"net","label":"网络","items":[
              {"key":"net.host","label":"主机","type":"string","default":"a"}]},
            {"key":"net","label":"端口设置","items":[
              {"key":"net.port","label":"端口","type":"integer","default":80}]}
          ]
        }"#;
        let (schema, warnings) = parse_schema_with_warnings(raw, None);
        let groups = schema.groups.as_ref().expect("groups 应保留");
        assert_eq!(groups.len(), 2, "第二组不能被丢掉");
        assert_eq!(
            groups.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(),
            vec!["net", "net-2"]
        );
        // label 不动 —— 改名只是为了内部 Id / 索引不撞车,不该改用户看得见的东西.
        assert_eq!(groups[1].label, "端口设置");
        // 第二组的字段必须真的能到渲染层:`all_items` 是 state / 校验的唯一入口.
        let keys: Vec<&str> = schema.all_items().iter().map(|i| i.key.as_str()).collect();
        assert!(keys.contains(&"net.host"), "实际:{keys:?}");
        assert!(
            keys.contains(&"net.port"),
            "被丢的组字段又丢了,实际:{keys:?}"
        );

        let w = warnings
            .iter()
            .find(|w| w.kind == SchemaLoadWarningKind::DuplicateGroupKey)
            .expect("必须告警:不提示的话作者永远不知道自己写重了");
        assert!(
            w.detail.render(Lang::Zh).contains("net"),
            "告警要说清改了哪个,实际:{}",
            w.detail
        );
    }

    /// 改名要避开**已被占用的**名字,不能撞出第二个同名组.
    #[test]
    fn duplicate_group_key_numbering_avoids_taken_names() {
        let raw = r#"{
          "title": "T",
          "groups": [
            {"key":"a","label":"A1","items":[]},
            {"key":"a","label":"A2","items":[]},
            {"key":"a-2","label":"A3","items":[]}
          ]
        }"#;
        let (schema, _) = parse_schema_with_warnings(raw, None);
        let keys: Vec<&str> = schema
            .groups
            .as_ref()
            .unwrap()
            .iter()
            .map(|g| g.key.as_str())
            .collect();
        assert_eq!(
            keys,
            vec!["a", "a-2", "a-2-2"],
            "第三组原本就叫 a-2,得继续往后让"
        );
        // 去重后仍然两两不同,这是 `compute_group_views` 那张 HashMap 的前提.
        let unique: std::collections::HashSet<&str> = keys.iter().copied().collect();
        assert_eq!(unique.len(), keys.len());
    }

    /// 同一份字段定义,放顶层与放进分组要得到**一样**的 default.
    ///
    /// 回归的是「归一化只跑顶层」:group 那边原先只调 `validate_actions`,漏了
    /// `clamped_default`,于是 `default=100, max=10` 在顶层被 clamp 成 10、在分组里
    /// 原样留 100 —— 把字段挪进分组本来不该改变任何行为.
    #[test]
    fn out_of_range_default_clamps_the_same_inside_groups() {
        let item = r#"{"key":"n","label":"N","type":"integer","default":100,"min":0,"max":10}"#;
        let top = parse_schema(&format!(r#"{{"configs":[{item}]}}"#));
        let grp = parse_schema(&format!(
            r#"{{"groups":[{{"key":"g","label":"G","items":[{item}]}}]}}"#
        ));
        assert_eq!(top.configs[0].default, serde_json::json!(10));
        assert_eq!(
            grp.groups.as_ref().unwrap()[0].items[0].default,
            serde_json::json!(10),
            "分组里的越界 default 没被 clamp —— DragValue 会一直显示越界值"
        );
        // 两边通过 `all_items()` 看到的值也必须一致(那是 state 的唯一来源).
        assert_eq!(top.all_items()[0].default, grp.all_items()[0].default);
    }

    /// 只有一个重复项时不该凭空多出告警 —— 告警会弹窗打断用户.
    #[test]
    fn no_duplicate_group_key_means_no_warning() {
        let raw = r#"{"title":"T","groups":[
            {"key":"a","label":"A","items":[]},
            {"key":"b","label":"B","items":[]}]}"#;
        let (_, warnings) = parse_schema_with_warnings(raw, None);
        assert!(
            !warnings
                .iter()
                .any(|w| w.kind == SchemaLoadWarningKind::DuplicateGroupKey),
            "实际:{warnings:?}"
        );
    }

    #[test]
    fn compute_section_order_preserves_toml_array_of_tables_order() {
        // raw 扫描器应保留真实源序:`[[groups]] g1, [[configs]] c1, [[groups]] g2`
        // → `[Group(g1), Config(c1), Group(g2)]` —— 即使 [[groups]] 在两个
        // 不同位置出现,第二段仍接在 c1 之后.
        let raw = r#"
[[groups]]
key = "g1"
label = "G1"
items = []

[[configs]]
key = "c1"
label = "C1"
type = "boolean"
default = false

[[groups]]
key = "g2"
label = "G2"
items = []
"#;
        let (schema, _warn) = parse_schema_with_warnings(raw, Some(std::path::Path::new("s.toml")));
        let order = schema
            .section_order
            .as_ref()
            .expect("toml 应得到 section_order");
        assert_eq!(order.len(), 3);
        assert!(matches!(&order[0], SectionKind::Group(k) if k == "g1"));
        assert!(matches!(&order[1], SectionKind::Config(k) if k == "c1"));
        assert!(matches!(&order[2], SectionKind::Group(k) if k == "g2"));
    }

    /// 覆盖不全的 order 必须退回 legacy,而不是只渲染扫描到的那几段.
    ///
    /// 触发 A:TOML 用合法的内联数组写 `configs = [...]`,扫描器只认
    /// `[[configs]]` 头 —— 顶层字段会整块从界面消失(仍然写盘).
    #[test]
    fn inline_configs_array_with_a_group_falls_back_to_legacy_order() {
        let raw = r#"
configs = [
  { key = "c1", label = "C1", type = "boolean", default = false }
]

[[groups]]
key = "g1"
label = "G1"
items = []
"#;
        let (schema, _warn) =
            parse_schema_with_warnings(raw, Some(std::path::Path::new("inline.toml")));
        assert!(
            schema.section_order.is_none(),
            "只覆盖 group 的 order 不该被采用:{:?}",
            schema.section_order
        );
    }

    /// 触发 B:普通字符串里出现奇数次 `'''` 会让扫描器误以为进入多行字符串,
    /// 后面的 section 全部被跳过;覆盖校验要能发现并回退.
    #[test]
    fn odd_triple_quotes_in_a_string_do_not_hide_later_sections() {
        let raw = r#"
[[configs]]
key = "c1"
label = "C1"
type = "string"
default = "x"
description = "use ''' for multiline"

[[groups]]
key = "g1"
label = "G1"
[[groups.items]]
key = "g1.a"
label = "A"
type = "string"
default = ""
"#;
        let (schema, _warn) =
            parse_schema_with_warnings(raw, Some(std::path::Path::new("quotes.toml")));
        assert!(
            schema.section_order.is_none(),
            "漏掉 group 的 order 不该被采用:{:?}",
            schema.section_order
        );
    }

    /// 触发 C:非法 `[[configs]]` 被 retain 丢掉后,后面的 section 下标不能漂移.
    ///
    /// 修复前 order 会变成 [Config(want), Group(g1)] —— 源序明明是 g1 在前.
    #[test]
    fn invalid_config_before_a_group_keeps_source_order() {
        let raw = r#"
[[configs]]
key = "bad"
label = "Bad"
type = "string"
default = 1

[[groups]]
key = "g1"
label = "G1"
[[groups.items]]
key = "g1.a"
label = "A"
type = "string"
default = ""

[[configs]]
key = "want"
label = "Want"
type = "boolean"
default = false
"#;
        let (schema, _warn) =
            parse_schema_with_warnings(raw, Some(std::path::Path::new("shift.toml")));
        let order = schema
            .section_order
            .as_ref()
            .expect("覆盖完整,应保留 source order");
        let keys: Vec<&str> = order
            .iter()
            .map(|s| match s {
                SectionKind::Config(k) | SectionKind::Group(k) => k.as_str(),
            })
            .collect();
        assert_eq!(
            keys,
            vec!["g1", "want"],
            "section_order 必须按源序且不含被丢弃的 key: {:?}",
            order
        );
    }

    #[test]
    fn scan_toml_skips_array_of_tables_inside_multiline_string() {
        // 多行字符串内部的 `[[xxx]]` 不应被识别为顶层 header.
        let raw = r#"
[[configs]]
key = "real_config"
label = "R"
type = "boolean"
default = false
description = """
这是说明文字,里面有一行:
[[configs]] not a real header
结束
"""
"#;
        let markers = scan_toml_root_array_of_tables(raw);
        // 只应识别一个根级 [[configs]]
        assert_eq!(markers.len(), 1);
        assert!(matches!(&markers[0], RawSectionMarker::ConfigIdx(0)));
    }

    #[test]
    fn scan_toml_skips_nested_array_of_tables() {
        // `[[groups.items]]` 与 `[[configs.actions]]` 是嵌套,应被过滤.
        let raw = r#"
[[groups]]
key = "g1"
label = "G1"
items = [
  { key = "g1.x", label = "X", type = "string", default = "" }
]

[[groups.items]]
key = "g1.y"
label = "Y"
type = "string"
default = ""

[[configs]]
key = "c1"
label = "C1"
type = "boolean"
default = false

[[configs.actions]]
label = "Do"
"#;
        let markers = scan_toml_root_array_of_tables(raw);
        // 期望:`[[groups]] g1` + `[[configs]] c1` = 共 2 个
        assert_eq!(markers.len(), 2);
        assert!(matches!(&markers[0], RawSectionMarker::GroupIdx(0)));
        assert!(matches!(&markers[1], RawSectionMarker::ConfigIdx(0)));
    }
}

#[cfg(test)]
mod dollar_schema_tests {
    use super::*;

    #[test]
    fn dollar_schema_is_not_an_unknown_top_level_key() {
        let raw = r#"{"$schema":"https://json-schema.org/draft/2020-12/schema","configs":[]}"#;
        let unknown = unknown_top_level_keys(raw, crate::io::ConfigenFormat::Json);
        assert!(unknown.is_empty(), "unexpected unknown keys: {unknown:?}");
    }
}

/// 递归展开 `extends`,子 schema 覆盖基础 schema 的同名字段.
fn merge_extends(
    child: &ConfigSchema,
    source_path: Option<&std::path::Path>,
    depth: usize,
) -> Result<ConfigSchema, String> {
    if depth > 8 {
        return Err("extends 嵌套超过 8 层(疑似循环)".to_string());
    }
    let Some(source_path) = source_path else {
        return Err("extends 需要知道当前 schema 文件路径".to_string());
    };
    let extends = child
        .extends
        .as_ref()
        .ok_or_else(|| "extends 为空".to_string())?;
    let extends = crate::schema::expand_tilde(extends);
    let base_path = if extends.is_absolute() {
        extends
    } else {
        source_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join(extends)
    };
    let raw = std::fs::read_to_string(&base_path)
        .map_err(|e| format!("读取 extends {} 失败:{e}", base_path.display()))?;
    let is_toml = base_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("toml"));
    let mut base: ConfigSchema = if is_toml {
        toml::from_str(&raw)
            .map_err(|e| format!("解析 extends {} 失败:{e}", base_path.display()))?
    } else {
        serde_json::from_str(&raw)
            .map_err(|e| format!("解析 extends {} 失败:{e}", base_path.display()))?
    };
    if base.extends.is_some() {
        base = merge_extends(&base, Some(&base_path), depth + 1)?;
    }
    Ok(merge_schemas(base, child))
}

fn merge_schemas(mut base: ConfigSchema, child: &ConfigSchema) -> ConfigSchema {
    if child.title.is_some() {
        base.title = child.title.clone();
    }
    if child.window.is_some() {
        base.window = child.window;
    }
    if child.output.is_some() {
        base.output = child.output.clone();
    }
    if child.theme.is_some() {
        base.theme = child.theme.clone();
    }
    if child.font.is_some() {
        base.font = child.font.clone();
    }
    if child.ui.is_some() {
        base.ui = child.ui.clone();
    }
    if child.post_save.is_some() {
        base.post_save = child.post_save.clone();
    }
    if child.actions.is_some() {
        base.actions = child.actions.clone();
    }
    if child.repaint_interval_ms.is_some() {
        base.repaint_interval_ms = child.repaint_interval_ms;
    }
    if child.spacing_scale.is_some() {
        base.spacing_scale = child.spacing_scale.clone();
    }
    if child.motion.is_some() {
        base.motion = child.motion.clone();
    }
    for (name, profile) in &child.profiles {
        base.profiles.insert(name.clone(), profile.clone());
    }
    for (name, recipe) in &child.recipes {
        base.recipes.insert(name.clone(), recipe.clone());
    }
    for item in &child.configs {
        if let Some(pos) = base.configs.iter().position(|b| b.key == item.key) {
            base.configs[pos] = item.clone();
        } else {
            base.configs.push(item.clone());
        }
    }
    if let Some(groups) = &child.groups {
        let mut merged_groups = base.groups.take().unwrap_or_default();
        for group in groups {
            if let Some(pos) = merged_groups.iter().position(|g| g.key == group.key) {
                merged_groups[pos] = group.clone();
            } else {
                merged_groups.push(group.clone());
            }
        }
        base.groups = Some(merged_groups);
    }
    if child.section_order.is_some() {
        base.section_order = child.section_order.clone();
    }
    base.extends = None;
    base
}
