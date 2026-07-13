use std::collections::HashMap;

use serde_json::Value;

use crate::schema::{validate_item, ConfigSchema};

#[derive(Debug, Clone, Default)]
pub struct AppState {
    /// schema 中每个合法 key 对应当前值;顺序由 schema 决定
    pub values: HashMap<String, Value>,
    /// 自从上次 `reset` / `from_schema*` / `do_write` 成功后,values 是否被修改过.
    /// 由 `set_with_undo` / `apply_undo` / `apply_redo` 维护;
    /// 由 `AppState::clear_dirty()` / `from_schema*` / `reset` 清零.
    /// **不**是"是否要写盘"----那是 app 层 mark_dirty() 的事.
    /// 这个 dirty 只表示"值变了",给 app 用作 mark_dirty 的前置判断,
    /// 避免 ScrollArea 渲染后每帧无脑 mark_dirty() 把 manual_pending 永远置 true.
    dirty: bool,
}

impl AppState {
    /// 当前 values 是否有未保存的修改(自从上次 reset/load 以来)
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// 清 dirty 标志(写盘成功后由 app 调用)
    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// 从 schema 重建:以合法项的 default 填充 values
    pub fn from_schema(schema: &ConfigSchema) -> Self {
        let mut values = HashMap::new();
        for item in &schema.configs {
            if validate_item(item).is_ok() {
                values.insert(item.key.clone(), item.default.clone());
            }
        }
        Self {
            values,
            dirty: false,
        }
    }

    /// 从 schema + overrides 重建:每个 schema item 的值取自 overrides(若类型匹配),
    /// 否则回退 schema default.schema 中未声明的 override key 会被忽略.
    /// **不会**自动写盘----调用方负责.
    pub fn from_schema_with_overrides(
        schema: &ConfigSchema,
        overrides: &HashMap<String, serde_json::Value>,
    ) -> Self {
        use crate::schema::value_matches_item_type;
        let mut values = HashMap::new();
        for item in &schema.configs {
            if validate_item(item).is_ok() {
                let v = overrides
                    .get(&item.key)
                    .filter(|v| value_matches_item_type(v, item))
                    .cloned()
                    .unwrap_or_else(|| item.default.clone());
                values.insert(item.key.clone(), v);
            }
        }
        // dirty=false:从 output 加载的值就是"已保存的状态"
        Self {
            values,
            dirty: false,
        }
    }

    /// 重置:重新从 schema 的 default 重建
    pub fn reset(&mut self, schema: &ConfigSchema) {
        *self = Self::from_schema(schema);
    }

    /// 写入一个值(覆盖式).仅修改 state,不记录撤销.
    /// 想支持撤销请用 `set_with_undo`.
    pub fn set(&mut self, key: impl Into<String>, value: Value) {
        self.values.insert(key.into(), value);
    }

    /// 写入一个值,并在变化前把 `(key, old_value)` 入 undo 栈.
    /// 若新值 == 旧值则不记录(避免无意义撤销步骤).
    ///
    /// R6 优化:从"克隆整个 HashMap 作为 snapshot"改为"只记一个 (key, old_value) delta",
    /// 内存从 50×O(n_fields) 降到 50×O(1),见 `UndoStack` 文档.
    pub fn set_with_undo(
        &mut self,
        undo_stack: &mut UndoStack,
        key: impl Into<String>,
        value: Value,
    ) {
        let key = key.into();
        let prev = self.values.get(&key).cloned();
        if prev.as_ref() == Some(&value) {
            return; // 无变化,不入栈
        }
        if let Some(prev) = prev {
            // 只记一个 (key, old_value) delta ---- 旧方案是克隆整个 HashMap
            undo_stack.record(key.clone(), prev);
        }
        self.values.insert(key, value);
        // 值变了 → dirty(给 app 用作 mark_dirty 的前置判断)
        self.dirty = true;
    }

    /// 应用一个 undo/redo entry(单个 key + 旧值).
    /// 旧 API `apply_undo(HashMap)` 接收全量 snapshot ---- R6 改 delta 后,这个 API
    /// 被 `apply_undo_entry(UndoEntry)` 替代(单 key + 旧值,内存 O(1) 而非 O(n)).
    ///
    /// dirty 处理:如果 entry.old_value 与当前 values[key] 不同 → 标 dirty.
    pub fn apply_undo_entry(&mut self, entry: UndoEntry) {
        let current = self.values.get(&entry.key);
        if current != Some(&entry.old_value) {
            self.dirty = true;
        }
        self.values.insert(entry.key, entry.old_value);
    }

    /// 取出某个 key 的当前值
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    /// 按 schema 顺序导出的有序键值列表(用于写 JSON 时稳定输出)
    pub fn ordered_pairs<'a>(&'a self, schema: &'a ConfigSchema) -> Vec<(&'a str, &'a Value)> {
        schema
            .configs
            .iter()
            .filter_map(|item| self.values.get(&item.key).map(|v| (item.key.as_str(), v)))
            .collect()
    }
}

/// 撤销/重做栈:每次 `set_with_undo` 之前 push 一个 (key, old_value) delta.
/// 容量上限 50 步,避免内存无限增长(高频改动时 50 步已经能覆盖大部分误操作).
///
/// # R6 优化:从 snapshot 改成 delta
///
/// 旧设计:每次 set_with_undo 克隆整个 `AppState.values`(50 步 = 50 个完整 HashMap 拷贝).
/// 新设计:每次 set_with_undo 只存一个 (key, old_value) 对 ---- 单步内存从 O(n_fields) 降到 O(1).
///
/// 内存估算(20 字段配置,undo 满 50 步):
///   - 旧方案:50 × 20 × ~30B ≈ 30 KB(每步整个 HashMap 拷贝)
///   - 新方案:50 × ~30B      ≈ 1.5 KB(每步一个 entry)
///
/// 行为 API 完全兼容(set_with_undo / undo / redo / can_undo / can_redo),
/// 内部表示换了. `UndoEntry` 暴露 `key`/`old_value` 字段给测试和 debug.
pub const UNDO_LIMIT: usize = 50;

/// 单步 undo/redo 记录:`state.values[key]` 在这一步前是 `old_value`,之后是别的东西.
/// 撤销:取出 entry,把 state.values[key] 设回 old_value.
/// 重做:取出 entry(从 redo 栈),把 state.values[key] 设成 entry.old_value(其实是"新值",命名遗留).
#[derive(Debug, Clone, PartialEq)]
pub struct UndoEntry {
    pub key: String,
    pub old_value: Value,
}

pub struct UndoStack {
    undo: Vec<UndoEntry>,
    redo: Vec<UndoEntry>,
}

impl UndoStack {
    pub fn new() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// 记录一次变更前的 delta(每次用户改一个字段前调用,内部由 set_with_undo 调用).
    /// 新改动会清空 redo 栈(标准 undo/redo 语义).
    pub fn record(&mut self, key: String, old_value: Value) {
        self.undo.push(UndoEntry { key, old_value });
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// 撤销:pop 一个 entry,返回 (key, old_value) 给调用方 apply.
    /// 同时把"当前 state.values[key]"记录到 redo 栈(供后续 redo 恢复).
    /// `state` 参数仅用于读当前值,不修改.
    pub fn undo(&mut self, state: &AppState) -> Option<UndoEntry> {
        let prev = self.undo.pop()?;
        // 记录 redo entry:key 不变,old_value = 撤销前的当前值
        if let Some(current_value) = state.values.get(&prev.key).cloned() {
            self.redo.push(UndoEntry {
                key: prev.key.clone(),
                old_value: current_value,
            });
            if self.redo.len() > UNDO_LIMIT {
                self.redo.remove(0);
            }
        }
        Some(prev)
    }

    /// 重做:从 redo 栈 pop,返回 entry 供调用方 apply.
    /// 同时把"当前 state.values[key]"记录回 undo 栈(支持再次 undo).
    pub fn redo(&mut self, state: &AppState) -> Option<UndoEntry> {
        let next = self.redo.pop()?;
        if let Some(current_value) = state.values.get(&next.key).cloned() {
            self.undo.push(UndoEntry {
                key: next.key.clone(),
                old_value: current_value,
            });
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
        }
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// 测试用:返回 undo 栈当前长度(用于验证 UNDO_LIMIT 截断).
    /// 生产代码不要用 ---- 这是为了测试 delta 存储的有效性.
    #[doc(hidden)]
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// 重载 schema 后调用:保留 schema 中仍存在的 key 的值;
    /// schema 移除的 key 从 values 里删掉.
    /// 新 key 不会被自动加(依赖 render 时 from_schema 行为).
    pub fn retain_for_schema(&mut self, schema: &ConfigSchema) {
        use std::collections::HashSet;
        let valid: HashSet<&str> = schema.configs.iter().map(|i| i.key.as_str()).collect();
        self.values.retain(|k, _| valid.contains(k.as_str()));
    }
}
