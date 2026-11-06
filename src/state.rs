use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::schema::{ConfigSchema, validate_item};

/// 值是否真的没变 —— **保序**地比,用于"值没变就别写/别记撤销"那类短路,
/// 以及 `ui::is_at_default` 判断字段是否回到了默认值.
///
/// 不能直接用 `Value` 的 `PartialEq`:`serde_json` 开了 `preserve_order`,
/// `Value::Object` 底层是 `IndexMap`,而它的 `PartialEq` **不比较顺序**.
/// 于是"只把两个键对调"的新值和旧值判等 —— 配置编辑器里按一次「↑」/「↓」
/// (见 `ui::render_key_value` / `render_string_list`)就会撞上:重排算出来的
/// 对象和原对象相等,`set_with_undo` 当场 early-return,界面动了、盘上没动。
///
/// `IndexMap::iter()` 按插入序产出,所以 `zip` 比较就是保序比较;两边长度先比,
/// 长度不等时不用走 `zip`.仍是短路比较:第一处不同立刻返回,不会把整个对象走完。
///
/// 数字另有跨表示比较:同一个数的 `1` 与 `1.0` 也算没变,见 [`number_eq`]。
pub(crate) fn unchanged(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .zip(y.iter())
                    .all(|((kx, vx), (ky, vy))| kx == ky && unchanged(vx, vy))
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(vx, vy)| unchanged(vx, vy))
        }
        (Value::Number(x), Value::Number(y)) => number_eq(x, y),
        _ => a == b,
    }
}

/// 两个 `Number` 是不是**同一个数**,跨整数 / 浮点两种内部表示。
///
/// `serde_json` 把整数与浮点放在 `Number` 的不同分支,`json!(1) == json!(1.0)`
/// 是 false。而 `number` 字段的默认值常被写成整数,数字控件提交的却一律是 f64
/// (见 `ui::commit_number_value`)—— 不跨表示比较的话,字段停在默认值上也会被判成
/// 「已修改」,拖回默认值还会标脏、触发一次没必要的写盘。
///
/// 整数超出 f64 精确范围(> 2^53)时不比:那时 `as_f64` 会先四舍五入,
/// 把 9007199254740993 和 9007199254740992.0 判成同一个数。
///
/// `show_when` / action `when` 的 `equals` 也用它 —— 同一个"什么算同一个数"的
/// 口径不该有两份(见 `schema::show_when::json_eq`)。
pub(crate) fn number_eq(x: &serde_json::Number, y: &serde_json::Number) -> bool {
    if x == y {
        return true;
    }
    match (x.as_i64(), y.as_i64()) {
        // 两边都是整数时 `x == y` 已经给出答案(不同符号分支不可能相等)。
        (Some(_), Some(_)) => false,
        (Some(i), None) => i as f64 as i64 == i && Some(i as f64) == y.as_f64(),
        (None, Some(i)) => i as f64 as i64 == i && Some(i as f64) == x.as_f64(),
        (None, None) => false,
    }
}

#[derive(Debug, Clone, Default)]
pub struct AppState {
    /// schema 中每个合法 key 对应当前值;顺序由 schema 决定
    /// ROUND-4 PERF-3:`Arc<HashMap>` 让 `AppState::clone()` 在 measure pass
    ///   等只读场景下从深克隆降为原子引用计数,免去每帧每 auto-width item
    ///   一次完整 values 深拷贝.写入路径走 `Arc::make_mut`(single owner 时 0 拷贝,
    ///   多个 owner 才触发 deep clone,与 `egui::Style` 的 Arc 共享策略一致).
    pub values: Arc<HashMap<String, Value>>,
    /// values 是否在载入或写盘后发生变化.
    /// 该标志只描述状态变化,写盘调度由 app 层负责,从而分离数据状态与保存策略.
    dirty: bool,
    /// values 的单调递增版本号,每次写入 +1.
    ///
    /// 后台写盘线程拿的是 spawn 那一刻的 `Arc<HashMap>` 快照.它落地之后若用户又改过
    /// 东西,只清 `dirty` 会把那笔改动一起标成"已保存" —— 盘上没有,内存里有,
    /// 关窗也不会再问.写盘结果回来时比一下版本号,就能区分"这次写的正是当前值"
    /// 与"写的是旧值,期间又改过".
    revision: u64,
}

impl AppState {
    /// 从 `Arc<HashMap>` 构造一个 dirty=false 的 AppState.
    ///
    /// 主要给后台写盘线程用:调用方手里已经是 `Arc`(见 `spawn_write_job`),
    /// 这里直接接下,不必先解包再包一层.
    pub fn from_arc_values(values: Arc<HashMap<String, Value>>) -> Self {
        Self {
            values,
            dirty: false,
            revision: 0,
        }
    }

    /// 当前 values 是否有未保存的修改(自从上次 reset/load 以来)
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// 清 dirty 标志(写盘成功后由 app 调用)
    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// values 的版本号,见 [`AppState::revision`] 字段.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// 从 schema 重建:以合法项的 default 填充 values
    ///
    /// 使用 [`ConfigSchema::all_items`] 同时覆盖顶层 `configs` 与所有
    /// `groups[*].items`(以及顶层 group=Some 但未被 group.items 引用的 orphan 项),
    /// 保证 group 内字段也能进入 state.values,渲染时显示其 default.
    pub fn from_schema(schema: &ConfigSchema) -> Self {
        let items = schema.all_items();
        let mut values = HashMap::with_capacity(items.len());
        for item in items {
            if validate_item(item).is_ok() {
                // string_enum + option_values:default 是 label 字符串,
                // 必须转成 mapped value 才能正确落盘;其他类型直接克隆.
                values.insert(item.key.clone(), item.effective_default_value());
            }
        }
        Self {
            // ROUND-4 PERF-3:见 AppState 字段注释.
            values: Arc::new(values),
            dirty: false,
            revision: 0,
        }
    }

    /// 从 schema + overrides 重建.类型匹配的 override 优先,其余使用 default;
    /// schema 未声明的 key 会被忽略,以保证输出结构受 schema 控制.
    ///
    /// 使用 [`ConfigSchema::all_items`] 同时覆盖顶层 `configs` 与所有
    /// `groups[*].items`,否则 group 内字段的 override 会被默默丢弃.
    pub fn from_schema_with_overrides(
        schema: &ConfigSchema,
        overrides: &HashMap<String, serde_json::Value>,
    ) -> Self {
        use crate::schema::value_matches_item_type;
        let items = schema.all_items();
        let mut values = HashMap::with_capacity(items.len());
        for item in items {
            if validate_item(item).is_ok() {
                let v = overrides
                    .get(&item.key)
                    .filter(|v| value_matches_item_type(v, item))
                    .cloned()
                    .unwrap_or_else(|| item.effective_default_value());
                values.insert(item.key.clone(), v);
            }
        }
        // 从 output 载入的值代表已保存状态.
        Self {
            // ROUND-4 PERF-3:见 AppState 字段注释.
            values: Arc::new(values),
            dirty: false,
            revision: 0,
        }
    }

    /// 重置:重新从 schema 的 default 重建
    pub fn reset(&mut self, schema: &ConfigSchema) {
        *self = Self::from_schema(schema);
    }

    /// 写入一个值(覆盖式).仅修改 state,不记录撤销,也**不置 dirty** —— 它给
    /// 测试 / 载入路径播种数据用.用户操作产生的修改走 `set_with_undo`,那条路才
    /// 负责把 dirty 和撤销栈一起维护.
    pub fn set(&mut self, key: impl Into<String>, value: Value) {
        // ROUND-4 PERF-3:见 AppState 字段注释,Arc::make_mut 替换直接 insert.
        Arc::make_mut(&mut self.values).insert(key.into(), value);
        self.revision = self.revision.wrapping_add(1);
    }

    /// 写入一个值,并在变化前把 `(key, old_value)` 记录到 undo 栈.
    /// 相同值不会产生撤销记录,单字段 delta 也能让内存占用与字段总数解耦.
    pub fn set_with_undo(
        &mut self,
        undo_stack: &mut UndoStack,
        key: impl Into<String>,
        value: Value,
    ) {
        let key = key.into();
        let prev = self.values.get(&key).cloned();
        if let Some(prev) = &prev
            && unchanged(prev, &value)
        {
            return;
        }
        if let Some(prev) = prev {
            undo_stack.record(key.clone(), prev);
        }
        // ROUND-4 PERF-3:Arc::make_mut 替换直接 insert.
        Arc::make_mut(&mut self.values).insert(key, value);
        self.revision = self.revision.wrapping_add(1);
        // app 层据此决定自动保存或显示未应用状态.
        self.dirty = true;
    }

    /// 应用单字段 undo/redo 记录.值发生变化时同步标记 dirty.
    pub fn apply_undo_entry(&mut self, entry: UndoEntry) {
        let current = self.values.get(&entry.key);
        // 同 `set_with_undo`:撤销一次"只有键序变了"的编辑也得算变化,
        // 否则值回去了、dirty 没置上,写盘调度不会启动.
        if !current.is_some_and(|c| unchanged(c, &entry.old_value)) {
            self.dirty = true;
        }
        // ROUND-4 PERF-3:Arc::make_mut 替换原 `self.values.insert`,single owner
        //   时 0 拷贝,>1 owner 才 deep clone,与原 HashMap insert 行为等价.
        Arc::make_mut(&mut self.values).insert(entry.key, entry.old_value);
        self.revision = self.revision.wrapping_add(1);
    }

    /// 取出某个 key 的当前值
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    /// ROUND-4 PERF-3:`&mut HashMap<String, Value>` 视图,等价于
    ///   `Arc::make_mut(&mut self.values)`,为外部/测试代码提供一条「直接写
    ///   values」的便捷通道.单 owner 时 0 拷贝,多 owner 时触发 deep clone.
    pub fn values_mut(&mut self) -> &mut HashMap<String, Value> {
        self.revision = self.revision.wrapping_add(1);
        Arc::make_mut(&mut self.values)
    }

    /// 按 schema 顺序导出的有序键值列表(用于写 JSON 时稳定输出)
    ///
    /// 使用 [`ConfigSchema::all_items`] 同时覆盖顶层 `configs` 与所有
    /// `groups[*].items`,保证 group 内字段在写盘时也能被输出.
    pub fn ordered_pairs<'a>(&'a self, schema: &'a ConfigSchema) -> Vec<(&'a str, &'a Value)> {
        let items = schema.all_items();
        // 按 schema 顺序输出 key 是约定,预分配 N 容量避免 Vec 扩容.
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            if let Some(v) = self.values.get(&item.key) {
                out.push((item.key.as_str(), v));
            }
        }
        out
    }
}

/// 撤销/重做栈.每一步仅保存 `(key, old_value)` delta,
/// 并限制为 50 步,以较低且可预测的内存成本覆盖常见误操作.
pub const UNDO_LIMIT: usize = 50;

/// 压入一步并维持容量上限:超出时丢掉最旧的一步,并记下"历史被截断".
///
/// 三个入栈点(record / undo 记 redo / redo 记 undo)共用 —— 各自写一遍时,漏掉
/// `truncated` 的那一处就会让用户撤到底时毫无反应却得不到任何提示.
fn push_capped(stack: &mut Vec<UndoEntry>, entry: UndoEntry, truncated: &mut bool) {
    stack.push(entry);
    if stack.len() > UNDO_LIMIT {
        stack.remove(0);
        *truncated = true;
    }
}

/// 同一字段两次 `record` 的间隔小于它 → 并成一步(见 [`UndoStack::record`]).
///
/// 800ms 的来由:会"一次操作 = 很多次写入"的控件有文本输入(每敲一个字符一帧)和
/// 滑块 / DragValue(拖拽期间每帧一次),帧间隔都在 16ms 量级;而人真的停手去改别的
/// 字段,间隔远大于 1 秒.所以这个窗口对前者恒命中、对后者恒不命中.
const UNDO_COALESCE_WINDOW: Duration = Duration::from_millis(800);

/// 单步 undo/redo 记录:`state.values[key]` 应恢复为 `old_value`.
/// 撤销:取出 entry,把 `state.values[key]` 设回 old_value.
/// 重做:redo 栈中的 old_value 保存撤销前的值,因此使用同一应用逻辑即可恢复.
#[derive(Debug, Clone, PartialEq)]
pub struct UndoEntry {
    pub key: String,
    pub old_value: Value,
}

pub struct UndoStack {
    undo: Vec<UndoEntry>,
    redo: Vec<UndoEntry>,
    /// 栈顶 delta 的 `(key, 压栈时刻)`,用于把同一字段的连续编辑并成一步.
    ///
    /// `None` = 没有可合并的前一条:刚构造,或刚 undo / redo 过 —— 撤销之后的那一笔
    /// 必须是新的一步,否则它会被并进一个已经出栈的记录里,变成撤不回去.
    coalesce: Option<(String, Instant)>,
    /// 是否曾因超过 [`UNDO_LIMIT`] 丢掉过最旧的一步.
    ///
    /// 丢掉的是用户"还能撤回去"的那部分历史,而界面上唯一能看见的只有「撤销」按钮
    /// 还亮着 —— 撤到底时毫无反应,像是按键坏了.这个标志让状态栏在第一次截断时
    /// 说一句,把"撤不动了"变成"只保留了最近 50 步".
    truncated: bool,
}

impl UndoStack {
    pub fn new() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            coalesce: None,
            truncated: false,
        }
    }

    /// 是否发生过撤销历史被截断.取一次即清(调用方拿到后负责提示一次).
    pub fn take_truncated_notice(&mut self) -> bool {
        std::mem::take(&mut self.truncated)
    }

    /// 记录一次变更前的 delta(每次用户改一个字段前调用,内部由 set_with_undo 调用).
    /// 新改动会清空 redo 栈(标准 undo/redo 语义).
    ///
    /// **同一字段、`UNDO_COALESCE_WINDOW` 内的连续编辑只压一条**:栈顶那条记的是这轮
    /// 连续编辑**开始前**的值,正好就是"一次连续输入 = 一步"要的语义.窗口每次命中都
    /// 往后推,所以拖着不放的滑块(每帧一次)也只留一条.没有它的话,一个 60 字符的路径
    /// 就是 60 条记录 —— 50 格容量当场填满,把之前每一步别的编辑挤出栈外.
    pub fn record(&mut self, key: String, old_value: Value) {
        self.record_at(key, old_value, Instant::now());
    }

    /// [`Self::record`] 的显式时刻版本 —— 合并窗口只有在这里才可测:
    /// 走 `Instant::now()` 的话,"窗口过期"那格只能靠 sleep 触发.
    #[doc(hidden)]
    pub fn record_at(&mut self, key: String, old_value: Value, now: Instant) {
        if let Some((last_key, at)) = &mut self.coalesce
            && *last_key == key
            && now.duration_since(*at) < UNDO_COALESCE_WINDOW
        {
            *at = now;
            return;
        }
        push_capped(
            &mut self.undo,
            UndoEntry {
                key: key.clone(),
                old_value,
            },
            &mut self.truncated,
        );
        self.redo.clear();
        self.coalesce = Some((key, now));
    }

    /// 撤销:pop 一个 entry,返回 (key, old_value) 给调用方 apply.
    /// 同时把"当前 `state.values[key]`"记录到 redo 栈(供后续 redo 恢复).
    /// `state` 参数仅用于读当前值,不修改.
    pub fn undo(&mut self, state: &AppState) -> Option<UndoEntry> {
        let prev = self.undo.pop()?;
        // 出栈即断开合并链:撤销后的下一笔必须是独立一步(见 `coalesce` 的文档).
        self.coalesce = None;
        // 记录 redo entry:key 不变,old_value = 撤销前的当前值
        if let Some(current_value) = state.values.get(&prev.key).cloned() {
            push_capped(
                &mut self.redo,
                UndoEntry {
                    key: prev.key.clone(),
                    old_value: current_value,
                },
                &mut self.truncated,
            );
        }
        Some(prev)
    }

    /// 重做:从 redo 栈 pop,返回 entry 供调用方 apply.
    /// 同时把"当前 `state.values[key]`"记录回 undo 栈(支持再次 undo).
    pub fn redo(&mut self, state: &AppState) -> Option<UndoEntry> {
        let next = self.redo.pop()?;
        self.coalesce = None;
        if let Some(current_value) = state.values.get(&next.key).cloned() {
            push_capped(
                &mut self.undo,
                UndoEntry {
                    key: next.key.clone(),
                    old_value: current_value,
                },
                &mut self.truncated,
            );
        }
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// 返回 undo 栈长度,仅用于验证容量上限.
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
    /// 重载 schema 后只保留仍被声明的 key,并给新增 / 改类型的 key 补默认值.
    ///
    /// 只删不补的话,热重载新增的字段在 state 里没有值:界面按类型零值画
    /// (boolean 恒为 false,不是 schema 写的 default),`ordered_pairs` 又会跳过
    /// 缺失的 key —— 新字段永远不会出现在 output 文件里.同名 key 改了类型时
    /// 旧值也会原样保留并被写出,所以类型不匹配的一并回默认.
    ///
    /// 使用 [`ConfigSchema::all_items`] 同时覆盖顶层 `configs` 与所有
    /// `groups[*].items`;否则 schema reload 后 group 内字段会被错误地清掉.
    pub fn retain_for_schema(&mut self, schema: &ConfigSchema) {
        use std::collections::HashSet;
        let items = schema.all_items();
        let valid: HashSet<&str> = items.iter().map(|i| i.key.as_str()).collect();
        // ROUND-4 PERF-3:Arc::make_mut 替换直接 retain,与 set / set_with_undo 路径一致.
        let values = Arc::make_mut(&mut self.values);
        values.retain(|k, _| valid.contains(k.as_str()));
        for item in items {
            if validate_item(item).is_ok()
                && !values
                    .get(&item.key)
                    .is_some_and(|v| crate::schema::value_matches_item_type(v, item))
            {
                values.insert(item.key.clone(), item.effective_default_value());
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }
}
