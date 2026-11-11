use std::fs;
use std::path::Path;

use crate::schema::ConfigSchema;
use crate::state::AppState;
use toml_edit::{DocumentMut, Item, Table, TableLike, Value as TomlValue};

use super::output::{OutputWriteError, TomlUnsupported, write_atomic};

/// TOML 输出 — read-modify-write via `toml_edit::DocumentMut`.
/// 保留用户手写的注释 / 空白 / 项顺序,以及 schema footprint 外的自定义表;
/// schema 声明的 leaf 永远以当前 state 值为准;遇到 null / heterogeneous array
/// 立即报 [`OutputWriteError::UnsupportedType`],并定位到首个非法 `item.key`,
/// 文件不会被改写.
///
/// "保留注释"是**逐行**的,不只是"文件头"那一档:注释挂在 `toml_edit` 的装饰上
/// (字段上方几行在 `Key::leaf_decor`,行尾在 `Value` 的 suffix),见 [`put_leaf`].
struct TomlOutputEntry<'a> {
    key: &'a str,
    segments: Vec<&'a str>,
    value: &'a serde_json::Value,
}

pub(super) fn write_output_toml(
    path: &Path,
    schema: &ConfigSchema,
    state: &AppState,
    expected: Option<&super::OutputFingerprint>,
    allow_unparsable_existing: bool,
) -> Result<(), OutputWriteError> {
    let body = render_output_toml(Some(path), schema, state, allow_unparsable_existing)?;
    if let Some(cfg) = schema.output.as_ref()
        && cfg.history
    {
        crate::io::backup_output_checked(path, cfg.history_limit).map_err(|source| {
            OutputWriteError::HistoryBackup {
                path: path.to_path_buf(),
                source,
            }
        })?;
    }
    write_atomic(path, body.as_bytes(), expected)
}

/// 渲染 TOML output 文本,**不写盘**.
///
/// 与 [`write_output_toml`] 拆开是为了让预览面板复用同一段渲染 ——
/// 预览若是另写一套,它和真正落盘的内容迟早对不上,而一个会说谎的预览比没有预览更糟
/// (用户会照着它去核对字段名).
///
/// `path = None` 表示"目标文件还不存在",按空文档渲染.有路径时**会读**那个文件:
/// TOML 输出是 read-modify-write(保留用户手写注释),"将会写成什么"本来就取决于
/// 盘上现在是什么.只读,不改文件.
pub(super) fn render_output_toml(
    path: Option<&Path>,
    schema: &ConfigSchema,
    state: &AppState,
    allow_unparsable_existing: bool,
) -> Result<String, OutputWriteError> {
    // 1. 预检:null / heterogeneous array 拒绝 + 定位首个非法 key.
    //    在动盘前完成,任一非法 → 直接返回,原文件不动.
    let entries: Vec<TomlOutputEntry<'_>> = state
        .ordered_pairs(schema)
        .into_iter()
        .map(|(key, value)| TomlOutputEntry {
            key,
            segments: crate::schema::key_segments(key),
            value,
        })
        .collect();
    for entry in &entries {
        if let Some((key, reason)) = find_toml_unsupported(entry.value, entry.key) {
            return Err(OutputWriteError::UnsupportedType { key, reason });
        }
    }

    // 2. cold / warm doc:冷启动空 doc;热路径 parse 已有文件保留注释/空白/顺序.
    let mut doc: DocumentMut = match path.filter(|p| p.is_file()) {
        Some(path) => {
            let raw = fs::read_to_string(path).map_err(|e| OutputWriteError::Io {
                path: path.to_path_buf(),
                source: e,
            })?;
            // 与 read_output 一致:带 BOM 的现有文件也要能参与 read-modify-write,
            // 否则每次保存都会报解析失败,而且 BOM 永远留在文件里.
            let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
            match raw.parse::<DocumentMut>() {
                Ok(doc) => doc,
                // 用户显式保存时,允许把无法解析的旧文件当空文档重建;
                // 自动保存永远传 false,不能悄悄覆盖.
                Err(_) if allow_unparsable_existing => DocumentMut::new(),
                Err(e) => {
                    return Err(OutputWriteError::Parse {
                        path: path.to_path_buf(),
                        detail: e.to_string(),
                    });
                }
            }
        }
        None => DocumentMut::new(),
    };

    // 3. schema footprint 计算 + 范围内 stale leaves 清理(JSON-equivalent overwrite).
    //    在 set 之前做,避免 set 重新插入后又被 prune 误删.
    let footprint = schema_footprint(&entries);
    prune_schema_scope(&mut doc, &footprint);

    // 4. set 每个 schema leaf 的当前 state 值,使用 dotted-path 写入.
    //    `k` 即 schema leaf key,直接作为嵌套错误的根路径传下去.
    for entry in entries {
        if entry.segments.is_empty() {
            continue;
        }
        let item = json_to_toml_item(entry.value, entry.key, false)?;
        set_dotted_path(&mut doc, &entry.segments, item);
    }

    // 5. 返回文本.与历史 JSON 路径一样不强制末换行(toml_edit::to_string 自带).
    Ok(doc.to_string())
}

/// 给定 schema,collect 出"schema 管理的 dotted path 集合":
/// - schema leaf 全部加入(写盘时按它们 set 值);
/// - leaf 的所有 leading prefix 作为 schema 管理 tables 的路径(允许 prune 在范围内
///   发生的 stale leaves;在范围外则保留用户的自定义表).
fn schema_footprint(entries: &[TomlOutputEntry<'_>]) -> SchemaFootprint {
    let mut footprint = SchemaFootprint::default();
    for entry in entries {
        if entry.segments.is_empty() {
            continue;
        }
        footprint.leaves.insert(entry.key.to_string());
        for prefix_len in 1..entry.segments.len() {
            footprint
                .tables
                .insert(entry.segments[..prefix_len].join("."));
        }
    }
    footprint
}

/// `schema_footprint` 的返回值 — 叶子路径集 + schema 管理的 tables 集.
#[derive(Debug, Clone, Default)]
struct SchemaFootprint {
    leaves: std::collections::HashSet<String>,
    tables: std::collections::HashSet<String>,
}

impl SchemaFootprint {
    fn contains_table(&self, segments: &[String]) -> bool {
        self.tables.contains(&segments.join("."))
    }

    fn contains_leaf(&self, segments: &[String]) -> bool {
        self.leaves.contains(&segments.join("."))
    }
}

/// 在 `doc` 中 prune schema-managed 表内、不在 schema leaves 内的 keys.
/// managed tables 外的 key / 子表完全保留.
fn prune_schema_scope(doc: &mut DocumentMut, footprint: &SchemaFootprint) {
    prune_table_recursive(doc.as_item_mut(), &[], footprint);
}

fn prune_table_recursive(item: &mut Item, path_prefix: &[String], footprint: &SchemaFootprint) {
    // 进入此函数时 path_prefix 必须已经定位到一棵 schema-managed table;
    // 调用前已做过 contains_table 判定.此处对该 table 的每个 key 做 4 类判定:
    //   (a) leaf,path == schema leaf → 保留
    //   (b) sub-table,path 是 schema-managed → 递归 prune
    //   (c) leaf,path 不是 schema leaf → 删除
    //   (d) sub-table,path 不是 schema-managed → 完全保留(含其全部嵌套)
    let mut keys: Vec<String> = match item.as_table_like_mut() {
        Some(t) => t.iter().map(|(k, _)| k.to_string()).collect(),
        None => return,
    };
    for k in keys.drain(..) {
        let mut new_path = path_prefix.to_vec();
        new_path.push(k.clone());
        let child = item.get(&k);
        let sub_is_table_or_inline = matches!(child.map(|i| i.is_table_like()), Some(true));
        let is_array_of_tables = child.is_some_and(Item::is_array_of_tables);
        if is_array_of_tables {
            // ArrayOfTables 是结构节点而不是普通 leaf;schema footprint 外必须完整保留.
            continue;
        }
        if sub_is_table_or_inline && footprint.contains_table(&new_path) {
            if let Some(sub) = item.get_mut(&k) {
                prune_table_recursive(sub, &new_path, footprint);
            }
            // else: schema-management 范围外的 sub-table,保留不碰.
        } else if !path_prefix.is_empty()
            && !sub_is_table_or_inline
            && !footprint.contains_leaf(&new_path)
        {
            // leaf 不在 schema footprint 内 -> 删除 stale leaf.
            //
            // 只删 schema-managed table **内部**的 stale leaf.根层(`path_prefix`
            // 为空)不是 schema 管理的表:README 承诺"顶层 key 全部保留",把这里的
            // 根级标量也删掉会让用户手写的 `custom_flag = true` 每次保存都消失.
            item.as_table_like_mut().map(|t| t.remove(&k));
        }
    }
}

/// 按 dotted-path 段写入 doc 中.中间段不存在就创建 implicit table;叶子段直接赋值.
///
/// 全程走 [`Item::as_table_like_mut`] 而不是 `as_table_mut`:父层完全可能是用户手写的
/// **行内表**(`server = { host = "0.0.0.0" }`),而 `as_table_mut` 对
/// `Item::Value(Value::InlineTable)` 返回 `None`.踩着那个 `None` 会得到两种后果,
/// 都不该有 —— 叶子存在时**静默写不进去**(用户改了、界面显示改了、盘上纹丝不动,
/// 零报错),叶子不存在时在"中间段不存在"那条路上直接 `expect` 崩掉.
fn set_dotted_path(doc: &mut DocumentMut, segments: &[&str], value: Item) {
    if segments.is_empty() {
        return;
    }
    // `DocumentMut` derefs 到 `Table`,所以 `doc[seg]` 在走 IndexMut 的同时
    // 会触发创建.我们用 as_item_mut() 来获得根 &mut Item,逐级向下走.
    let root = doc.as_item_mut();
    let mut cur = root;
    for (i, seg) in segments.iter().enumerate() {
        let is_leaf = i + 1 == segments.len();
        if is_leaf {
            // 叶子 — 直接赋值(无论之前是否存在 / 类型).
            if let Some(t) = cur.as_table_like_mut() {
                put_leaf(t, seg, value);
            }
            return;
        }
        // 中间段 — 不存在或不是 table 时创建新的 implicit table.
        let parent = cur
            .as_table_like_mut()
            .expect("非叶子段进入下一轮时必然是 table-like");
        if !parent.get(seg).map(|i| i.is_table_like()).unwrap_or(false) {
            let mut t = Table::new();
            t.set_implicit(true);
            parent.insert(seg, Item::Table(t));
        }
        cur = cur.get_mut(seg).expect("刚刚插入的段");
    }
}

/// 把 `item` 写到 `table[seg]`,能原地换就原地换.
///
/// `Table::insert` 换掉的是**整个 [`Item`]**,连 `Key` 一起 —— 而 `toml_edit` 把
/// 注释挂在装饰上:字段**正上方**那几行注释在 `Key::leaf_decor().prefix()`,
/// **行尾**注释在 `Value` 的 `decor().suffix()`.于是用户写在字段上方的那句说明
/// ("这个端口别乱改")每保存一次少一句,而文件头注释、自定义表却都好好的 ——
/// 表现为"有些注释保得住、有些保不住",很难归因.
///
/// 旧值本身就是标量 / 数组时(绝大多数情况),只把 `Value` 换上、装饰原样留下即可:
/// 上方注释跟着 `Key` 留,行尾注释从旧 `Value` 上抄过来.只有类型真的换了形状
/// (标量 ↔ 表)才必须整个替换 —— 那时表头 / 标量行的装饰本来也留不住.
fn put_leaf(table: &mut dyn TableLike, seg: &str, item: Item) {
    let mut item = item;
    if item.is_value()
        && let Some(old) = table.get_mut(seg)
        && let Some(old_value) = old.as_value()
        && let Some(new_value) = item.as_value_mut()
    {
        new_value.decor_mut().clone_from(old_value.decor());
        *old = item;
        return;
    }
    table.insert(seg, item);
}

/// 给一个 serde_json::Value,生成对应的 toml_edit::Item.
/// 不支持形态(null / heterogeneous array)返回 Err,把原因交给调用方包装
/// 成 [`OutputWriteError::UnsupportedType`].
///
/// `path_so_far` 是当前所在 schema leaf 的完整 key(e.g. `"server.host"`),
/// 用于嵌套错误信息里精确定位到首个非法子节点.递归进入 object 子键时按
/// `<path>.<child>` 累加,进入 array 元素时按 `<path>[N]` 加后缀.
fn json_to_toml_item(
    value: &serde_json::Value,
    path_so_far: &str,
    in_array: bool,
) -> Result<Item, OutputWriteError> {
    use serde_json::Value as JV;
    Ok(match value {
        JV::Null => {
            return Err(OutputWriteError::UnsupportedType {
                key: path_so_far.to_string(),
                reason: TomlUnsupported::Null,
            });
        }
        JV::Bool(b) => Item::Value(TomlValue::from(*b)),
        JV::Number(n) => {
            if let Some(i) = n.as_i64() {
                Item::Value(TomlValue::from(i))
            } else if n.is_u64() {
                // TOML 整数只有 i64;写成 f64 会变成 1.8446744073709552e19,
                // 既丢精度又换了类型.
                return Err(OutputWriteError::UnsupportedType {
                    key: path_so_far.to_string(),
                    reason: TomlUnsupported::UnrepresentableNumber,
                });
            } else if let Some(f) = n.as_f64() {
                Item::Value(TomlValue::from(f))
            } else {
                return Err(OutputWriteError::UnsupportedType {
                    key: path_so_far.to_string(),
                    reason: TomlUnsupported::UnrepresentableNumber,
                });
            }
        }
        JV::String(s) => Item::Value(TomlValue::from(s.as_str())),
        JV::Array(items) => {
            // 异构校验 — 所有元素必须同 type_tag.
            // 首个非法元素的位置通过 [N] 后缀回报进 key.
            // JSON object 在 array 里 → TOML inline-table;其它(scalar)走原 inline scalar.
            if items.len() > 1 {
                let first_tag = type_tag(&items[0]);
                for (i, it) in items.iter().enumerate().skip(1) {
                    if type_tag(it) != first_tag {
                        return Err(OutputWriteError::UnsupportedType {
                            key: format!("{path_so_far}[{i}]"),
                            reason: TomlUnsupported::HeterogeneousArray,
                        });
                    }
                }
            }
            let mut values: Vec<TomlValue> = Vec::with_capacity(items.len());
            let homogeneous_object = !items.is_empty()
                && items
                    .iter()
                    .all(|v| matches!(v, serde_json::Value::Object(_)));
            for (i, item) in items.iter().enumerate() {
                let element_path = format!("{path_so_far}[{i}]");
                if homogeneous_object {
                    // array 里的 object 走 inline table 分支;递归时 in_array 仍传 true
                    // 让嵌套 object 也走 inline(标准 TOML 1.1 写法).
                    let Item::Value(value) = json_to_toml_item(item, &element_path, true)? else {
                        return Err(OutputWriteError::UnsupportedType {
                            key: element_path.clone(),
                            reason: TomlUnsupported::NestedTableInArray,
                        });
                    };
                    values.push(value);
                } else {
                    values.push(json_to_scalar_toml_value(item, &element_path)?);
                }
            }
            let arr: toml_edit::Array = values.into_iter().collect();
            Item::Value(TomlValue::from(arr))
        }
        JV::Object(map) => {
            // 在 array 里的 object 应该走 inline table(单行 `[{...}, {...}]` 形态),
            // 否则走普通的 implicit table.
            // 构造顺序按 serde_json preserve_order,inline table 用
            // toml_edit::InlineTable(BTreeMap) 自然保持.
            if in_array {
                let mut inline = toml_edit::InlineTable::new();
                for (k, v) in map {
                    let child_path = format!("{path_so_far}.{k}");
                    let inner = json_to_toml_item(v, &child_path, true)?;
                    let Item::Value(value) = inner else {
                        return Err(OutputWriteError::UnsupportedType {
                            key: child_path,
                            reason: TomlUnsupported::NestedObjectInInlineTable,
                        });
                    };
                    inline.insert(k, value);
                }
                Item::Value(TomlValue::InlineTable(inline))
            } else {
                let mut t = Table::new();
                // 按 schema 顺序由 caller 保证;此处 map 顺序为 serde_json 保留顺序
                // (preserve_order feature).keys 排序不强制.
                for (k, v) in map {
                    let child_path = format!("{path_so_far}.{k}");
                    let inner = json_to_toml_item(v, &child_path, false)?;
                    t.insert(k, inner);
                }
                // 这里**不能** set_implicit(true):implicit 且没有直接子值的表
                // 会被 toml_edit 整个省略(`is_visible_std_table`),空对象 leaf
                // (用户把 key_value 所有行删光)就从文件里消失了,重启又回退默认值.
                // 路径中间段的 implicit 由 `set_dotted_path` 自己设置.
                Item::Table(t)
            }
        }
    })
}

/// 仅作 array 元素使用 — 必须能落到 `TomlValue`(`String`/`Integer`/`Float`/...).
/// 序列里不能出现 Object / Array / Null.
/// `path` 是当前 array 元素的完整路径(由调用方 `<key>[N]` 形式传入),
/// 错误信息里精确定位哪个元素非法.
fn json_to_scalar_toml_value(
    value: &serde_json::Value,
    path: &str,
) -> Result<TomlValue, OutputWriteError> {
    use serde_json::Value as JV;
    Ok(match value {
        JV::Bool(b) => TomlValue::from(*b),
        JV::Number(n) => {
            if let Some(i) = n.as_i64() {
                TomlValue::from(i)
            } else if n.is_u64() {
                return Err(OutputWriteError::UnsupportedType {
                    key: path.to_string(),
                    reason: TomlUnsupported::UnrepresentableNumber,
                });
            } else if let Some(f) = n.as_f64() {
                TomlValue::from(f)
            } else {
                return Err(OutputWriteError::UnsupportedType {
                    key: path.to_string(),
                    reason: TomlUnsupported::UnrepresentableNumber,
                });
            }
        }
        JV::String(s) => TomlValue::from(s.as_str()),
        _ => {
            return Err(OutputWriteError::UnsupportedType {
                key: path.to_string(),
                reason: TomlUnsupported::NonScalarArrayElement,
            });
        }
    })
}

/// 递归查找 TOML 不支持的值,并返回首个非法值的完整路径和原因.
fn find_toml_unsupported(
    value: &serde_json::Value,
    path: &str,
) -> Option<(String, TomlUnsupported)> {
    use serde_json::Value as JV;
    match value {
        JV::Null => Some((path.to_string(), TomlUnsupported::Null)),
        // TOML 整数只有 i64;超范围的 u64 直接拒绝,不能落成浮点.
        JV::Number(n) if n.as_i64().is_none() && n.is_u64() => {
            Some((path.to_string(), TomlUnsupported::UnrepresentableNumber))
        }
        JV::Array(items) => {
            if let Some(first) = items.first() {
                let expected = type_tag(first);
                if let Some((index, _)) = items
                    .iter()
                    .enumerate()
                    .find(|(_, item)| type_tag(item) != expected)
                {
                    return Some((
                        format!("{path}[{index}]"),
                        TomlUnsupported::HeterogeneousArray,
                    ));
                }
            }
            items
                .iter()
                .enumerate()
                .find_map(|(index, item)| find_toml_unsupported(item, &format!("{path}[{index}]")))
        }
        JV::Object(map) => map
            .iter()
            .find_map(|(key, child)| find_toml_unsupported(child, &format!("{path}.{key}"))),
        _ => None,
    }
}

/// serde_json::Value 的粗粒度类型标签,TOML 异构数组判定使用.
fn type_tag(v: &serde_json::Value) -> &'static str {
    use serde_json::Value as JV;
    match v {
        JV::Null => "null",
        JV::Bool(_) => "bool",
        JV::Number(n) => {
            if n.is_i64() || n.is_u64() {
                "int"
            } else {
                "float"
            }
        }
        JV::String(_) => "string",
        JV::Array(_) => "array",
        JV::Object(_) => "table",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TOML 整数只有 i64:超出范围的 u64 不能被悄悄写成浮点科学计数法.
    #[test]
    fn u64_beyond_i64_is_rejected_not_rendered_as_float() {
        let v = serde_json::json!(u64::MAX);
        assert_eq!(
            find_toml_unsupported(&v, "big"),
            Some(("big".to_string(), TomlUnsupported::UnrepresentableNumber))
        );
    }
}
