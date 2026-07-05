use std::collections::HashMap;

use serde_json::Value;

use crate::schema::{validate_item, ConfigSchema};

#[derive(Debug, Clone, Default)]
pub struct AppState {
    /// schema 中每个合法 key 对应当前值；顺序由 schema 决定
    pub values: HashMap<String, Value>,
    /// 自从上次 `reset` / `from_schema*` / `do_write` 成功后，values 是否被修改过。
    /// 由 `set_with_undo` / `apply_undo` / `apply_redo` 维护；
    /// 由 `AppState::clear_dirty()` / `from_schema*` / `reset` 清零。
    /// **不**是"是否要写盘"——那是 app 层 mark_dirty() 的事。
    /// 这个 dirty 只表示"值变了"，给 app 用作 mark_dirty 的前置判断，
    /// 避免 ScrollArea 渲染后每帧无脑 mark_dirty() 把 manual_pending 永远置 true。
    dirty: bool,
}

impl AppState {
    /// 当前 values 是否有未保存的修改（自从上次 reset/load 以来）
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// 清 dirty 标志（写盘成功后由 app 调用）
    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// 从 schema 重建：以合法项的 default 填充 values
    pub fn from_schema(schema: &ConfigSchema) -> Self {
        let mut values = HashMap::new();
        for item in &schema.configs {
            if validate_item(item).is_ok() {
                values.insert(item.key.clone(), item.default.clone());
            }
        }
        Self { values, dirty: false }
    }

    /// 从 schema + overrides 重建：每个 schema item 的值取自 overrides（若类型匹配），
    /// 否则回退 schema default。schema 中未声明的 override key 会被忽略。
    /// **不会**自动写盘——调用方负责。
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
        // dirty=false：从 output 加载的值就是"已保存的状态"
        Self { values, dirty: false }
    }

    /// 重置：重新从 schema 的 default 重建
    pub fn reset(&mut self, schema: &ConfigSchema) {
        *self = Self::from_schema(schema);
    }

    /// 写入一个值（覆盖式）。仅修改 state，不记录撤销。
    /// 想支持撤销请用 `set_with_undo`。
    pub fn set(&mut self, key: impl Into<String>, value: Value) {
        self.values.insert(key.into(), value);
    }

    /// 写入一个值，并在变化前 push 旧快照到 undo 栈。
    /// 若新值 == 旧值则不记录（避免无意义撤销步骤）。
    pub fn set_with_undo(
        &mut self,
        undo_stack: &mut UndoStack,
        key: impl Into<String>,
        value: Value,
    ) {
        let key = key.into();
        let prev = self.values.get(&key).cloned();
        if prev.as_ref() == Some(&value) {
            return; // 无变化，不入栈
        }
        if let Some(prev) = prev {
            // 复制整个当前 values 作为快照（简单可靠；O(n) 内存但 n 通常 < 100）
            let mut snapshot = self.values.clone();
            snapshot.insert(key.clone(), prev);
            undo_stack.push(snapshot);
        }
        self.values.insert(key, value);
        // 值变了 → dirty（给 app 用作 mark_dirty 的前置判断）
        self.dirty = true;
    }

    /// 应用 undo/redo 恢复的 snapshot。
    /// 单独 API 让 undo/redo 路径也能正确维护 dirty：
    ///   - snapshot 与当前 values 不一样 → dirty = true（undo/redo 后值变了）
    ///   - dirty 由调用方决定要不要在写盘后清
    pub fn apply_undo(&mut self, snapshot: HashMap<String, Value>) {
        if self.values != snapshot {
            self.dirty = true;
        }
        self.values = snapshot;
    }

    /// 取出某个 key 的当前值
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    /// 按 schema 顺序导出的有序键值列表（用于写 JSON 时稳定输出）
    pub fn ordered_pairs<'a>(&'a self, schema: &'a ConfigSchema) -> Vec<(&'a str, &'a Value)> {
        schema
            .configs
            .iter()
            .filter_map(|item| self.values.get(&item.key).map(|v| (item.key.as_str(), v)))
            .collect()
    }
}

/// 撤销/重做栈：每次 set() 之前 push 当前快照。
/// 容量上限 50 步，避免内存无限增长（高频改动时 50 步已经能覆盖大部分误操作）。
pub const UNDO_LIMIT: usize = 50;

pub struct UndoStack {
    undo: Vec<std::collections::HashMap<String, Value>>,
    redo: Vec<std::collections::HashMap<String, Value>>,
}

impl UndoStack {
    pub fn new() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// 记录一次变更前的快照（每次用户改一个字段前调用）。
    /// 新改动会清空 redo 栈（标准 undo/redo 语义）。
    pub fn push(&mut self, snapshot: std::collections::HashMap<String, Value>) {
        self.undo.push(snapshot);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// 撤销：返回上一步的快照；调用方负责 apply。
    /// 当前快照由调用方传入，push 到 redo 栈。
    pub fn undo(
        &mut self,
        current: std::collections::HashMap<String, Value>,
    ) -> Option<std::collections::HashMap<String, Value>> {
        let prev = self.undo.pop()?;
        self.redo.push(current);
        if self.redo.len() > UNDO_LIMIT {
            self.redo.remove(0);
        }
        Some(prev)
    }

    /// 重做：返回下一步的快照；调用方负责 apply。
    pub fn redo(
        &mut self,
        current: std::collections::HashMap<String, Value>,
    ) -> Option<std::collections::HashMap<String, Value>> {
        let next = self.redo.pop()?;
        self.undo.push(current);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// 重载 schema 后调用：保留 schema 中仍存在的 key 的值；
    /// schema 移除的 key 从 values 里删掉。
    /// 新 key 不会被自动加（依赖 render 时 from_schema 行为）。
    pub fn retain_for_schema(&mut self, schema: &ConfigSchema) {
        use std::collections::HashSet;
        let valid: HashSet<&str> = schema.configs.iter().map(|i| i.key.as_str()).collect();
        self.values.retain(|k, _| valid.contains(k.as_str()));
    }
}
