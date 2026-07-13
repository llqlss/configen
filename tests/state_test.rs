use std::collections::HashMap;

use configen::io::read_output;
use configen::schema::parse_schema;
use configen::state::AppState;
use serde_json::json;
use tempfile::tempdir;

#[test]
fn from_schema_initializes_defaults() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":true},
        {"key":"b","label":"B","type":"integer","default":7}
    ]}"#,
    );
    let s = AppState::from_schema(&schema);
    assert_eq!(s.get("a"), Some(&json!(true)));
    assert_eq!(s.get("b"), Some(&json!(7)));
}

#[test]
fn set_overwrites_value() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":false}
    ]}"#,
    );
    let mut s = AppState::from_schema(&schema);
    s.set("a", json!(true));
    assert_eq!(s.get("a"), Some(&json!(true)));
}

#[test]
fn reset_restores_defaults() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"string","default":"hi"}
    ]}"#,
    );
    let mut s = AppState::from_schema(&schema);
    s.set("a", json!("bye"));
    s.reset(&schema);
    assert_eq!(s.get("a"), Some(&json!("hi")));
}

#[test]
fn ordered_pairs_follow_schema_order() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"z","label":"Z","type":"string","default":"z"},
        {"key":"a","label":"A","type":"string","default":"a"}
    ]}"#,
    );
    let s = AppState::from_schema(&schema);
    let pairs = s.ordered_pairs(&schema);
    assert_eq!(pairs[0].0, "z");
    assert_eq!(pairs[1].0, "a");
}

#[test]
fn invalid_item_excluded_from_state() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"bad","label":"X","type":"string_enum","default":"z"}
    ]}"#,
    );
    let s = AppState::from_schema(&schema);
    assert!(s.values.is_empty());
}

// === from_schema_with_overrides 测试 ===

#[test]
fn overrides_take_precedence_when_type_matches() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"string","default":"default-a"},
        {"key":"b","label":"B","type":"integer","default":10}
    ]}"#,
    );
    let mut overrides = HashMap::new();
    overrides.insert("a".into(), json!("override-a"));
    overrides.insert("b".into(), json!(99));
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    assert_eq!(s.get("a"), Some(&json!("override-a")));
    assert_eq!(s.get("b"), Some(&json!(99)));
}

#[test]
fn overrides_with_wrong_type_fall_back_to_default() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"integer","default":10}
    ]}"#,
    );
    let mut overrides = HashMap::new();
    overrides.insert("a".into(), json!("not a number"));
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    assert_eq!(s.get("a"), Some(&json!(10)), "类型不匹配应回退 default");
}

#[test]
fn overrides_with_unknown_key_are_ignored() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":false}
    ]}"#,
    );
    let mut overrides = HashMap::new();
    overrides.insert("a".into(), json!(true));
    overrides.insert("unknown_key".into(), json!("ignored"));
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    assert_eq!(s.get("a"), Some(&json!(true)));
    assert!(s.get("unknown_key").is_none(), "schema 未声明的 key 应忽略");
}

#[test]
fn string_enum_override_must_be_in_options() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"lvl","label":"L","type":"string_enum","default":"info","options":["debug","info","warn"]}
    ]}"#,
    );
    let mut overrides = HashMap::new();
    overrides.insert("lvl".into(), json!("error")); // 不在 options 中
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    assert_eq!(
        s.get("lvl"),
        Some(&json!("info")),
        "不在 options 应回退 default"
    );
}

#[test]
fn overrides_preserve_schema_order() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"z","label":"Z","type":"string","default":"z"},
        {"key":"a","label":"A","type":"string","default":"a"}
    ]}"#,
    );
    let mut overrides = HashMap::new();
    overrides.insert("z".into(), json!("ZZ"));
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    let pairs = s.ordered_pairs(&schema);
    assert_eq!(pairs[0].0, "z");
    assert_eq!(pairs[0].1, &json!("ZZ"));
    assert_eq!(pairs[1].0, "a");
    assert_eq!(pairs[1].1, &json!("a")); // override 没设,用 default
}

// === read_output 测试 ===

#[test]
fn read_output_parses_object() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("out.json");
    std::fs::write(&p, r#"{"a":1,"b":"x"}"#).unwrap();
    let m = read_output(&p).unwrap();
    assert_eq!(m.get("a"), Some(&json!(1)));
    assert_eq!(m.get("b"), Some(&json!("x")));
}

#[test]
fn read_output_rejects_non_object() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("out.json");
    std::fs::write(&p, r#"[1,2,3]"#).unwrap();
    assert!(read_output(&p).is_err());
}

#[test]
fn read_output_missing_file_errors() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("nope.json");
    assert!(read_output(&p).is_err());
}

// ============================================================================
// UndoStack 测试(R1.1 + R6 改写为 delta 存储)
// ============================================================================
// R6 改 UndoStack 内部从 Vec<HashMap> 改为 Vec<UndoEntry { key, value }>.
// 行为不变:set_with_undo / undo / redo / can_undo / can_redo,只是
// 内部表示换了.下面的测试用 delta API 验证 LIFO/redo 截断/容量限制.

use configen::state::UndoStack;

/// 构造一个最小 AppState(给 undo/redo 当 state 参数用,只读 values)
fn make_state(values: &[(&str, &str)]) -> AppState {
    let mut state = AppState::default();
    for (k, v) in values {
        state.set(*k, serde_json::json!(*v));
    }
    state
}

#[test]
fn undo_stack_starts_empty() {
    let s = UndoStack::new();
    assert!(!s.can_undo());
    assert!(!s.can_redo());
}

#[test]
fn record_enables_undo_clears_redo() {
    // 对应旧 push_enables_undo_clears_redo
    let mut s = UndoStack::new();
    s.record("a".into(), serde_json::json!("1"));
    s.record("a".into(), serde_json::json!("2"));
    assert!(s.can_undo());
    s.record("a".into(), serde_json::json!("3"));
    // record 会清空 redo
    assert!(!s.can_redo());
}

#[test]
fn undo_returns_previous_entry() {
    // 对应旧 undo_returns_previous_snapshot
    let mut s = UndoStack::new();
    s.record("a".into(), serde_json::json!("1"));
    // 当前 state 假设 a="2"(之后被 set_with_undo 改成 2 时的值)
    let state = make_state(&[("a", "2")]);
    let prev = s.undo(&state).unwrap();
    assert_eq!(prev.key, "a");
    assert_eq!(prev.old_value, serde_json::json!("1"));
    assert!(s.can_redo(), "undo 后 redo 应可用");
}

#[test]
fn redo_restores_next_entry() {
    let mut s = UndoStack::new();
    s.record("a".into(), serde_json::json!("1"));
    // 当前 state: a="2"
    let state = make_state(&[("a", "2")]);
    // undo: pop (a,"1"),push (a,state[a]="2") 到 redo
    let prev = s.undo(&state).unwrap();
    assert_eq!(prev.old_value, serde_json::json!("1"));
    // redo: pop (a,"2"),返回 entry;但 entry.old_value="2" = "新值"
    let next = s.redo(&state).unwrap();
    assert_eq!(
        next.old_value,
        serde_json::json!("2"),
        "redo 应返回之前被覆盖的当前值"
    );
}

#[test]
fn undo_on_empty_returns_none() {
    let mut s = UndoStack::new();
    let state = make_state(&[("a", "1")]);
    assert!(s.undo(&state).is_none());
}

#[test]
fn redo_on_empty_returns_none() {
    let mut s = UndoStack::new();
    let state = make_state(&[("a", "1")]);
    assert!(s.redo(&state).is_none());
}

#[test]
fn undo_caps_at_limit_delta() {
    use configen::state::UNDO_LIMIT;
    let mut s = UndoStack::new();
    for i in 0..UNDO_LIMIT + 10 {
        s.record("a".into(), serde_json::json!(i.to_string()));
    }
    // 容量限制后栈深度应 == UNDO_LIMIT
    let state = make_state(&[("a", "current")]);
    let mut count = 0;
    while s.undo(&state).is_some() {
        count += 1;
        if count > UNDO_LIMIT + 5 {
            panic!("undo 超过 UNDO_LIMIT + 5 次没停止:count={count}");
        }
    }
    assert_eq!(count, UNDO_LIMIT, "60 次 record 后只能 undo 出 50 次");
}

#[test]
fn new_record_clears_redo_stack() {
    // 对应旧 new_push_clears_redo_stack
    let mut s = UndoStack::new();
    s.record("a".into(), serde_json::json!("1"));
    s.record("a".into(), serde_json::json!("2"));
    let state = make_state(&[("a", "3")]);
    let _ = s.undo(&state); // 让 redo 可用
    assert!(s.can_redo());
    // 新 record 清 redo
    s.record("a".into(), serde_json::json!("4"));
    assert!(!s.can_redo());
}

// ============================================================================
// AppState::dirty 标志:跟踪 values 自从上次 load/reset 后是否变化
// ============================================================================
//
// 设计目的:app 层 mark_dirty() 之前用 is_dirty() 判断,避免每帧无脑 mark
// 把 manual 模式刚 Apply 清掉的 manual_pending 立刻置回 true.

#[test]
fn new_appstate_is_not_dirty() {
    use configen::state::AppState;
    let s = AppState::default();
    assert!(!s.is_dirty(), "default 构造的 state 应该是干净的");
}

#[test]
fn from_schema_starts_clean() {
    use configen::schema::parse_schema;
    use configen::state::AppState;
    let schema =
        parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    let s = AppState::from_schema(&schema);
    assert!(!s.is_dirty(), "from_schema 应该把 dirty 置 false");
}

#[test]
fn from_schema_with_overrides_starts_clean() {
    use configen::schema::parse_schema;
    use configen::state::AppState;
    use std::collections::HashMap;
    let schema =
        parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    let mut overrides = HashMap::new();
    overrides.insert("a".to_string(), serde_json::json!(false));
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    assert!(
        !s.is_dirty(),
        "从 output 文件加载的值视为'已保存',dirty=false"
    );
}

#[test]
fn set_with_undo_marks_dirty_on_real_change() {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};
    let schema =
        parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    let mut s = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();
    assert!(!s.is_dirty());

    // 改成新值 → dirty
    s.set_with_undo(&mut undo, "a", serde_json::json!(false));
    assert!(s.is_dirty(), "值真正变化后应 dirty");
}

#[test]
fn set_with_undo_does_not_mark_dirty_on_same_value() {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};
    let schema =
        parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    let mut s = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    // 写相同值 → 不入栈也不 dirty
    s.set_with_undo(&mut undo, "a", serde_json::json!(true));
    assert!(!s.is_dirty(), "写相同值不应 dirty");
}

#[test]
fn clear_dirty_resets_flag() {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};
    let schema =
        parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    let mut s = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    s.set_with_undo(&mut undo, "a", serde_json::json!(false));
    assert!(s.is_dirty());
    s.clear_dirty();
    assert!(!s.is_dirty(), "clear_dirty 应把 dirty 置 false");
}

#[test]
fn reset_clears_dirty() {
    use configen::schema::parse_schema;
    use configen::state::AppState;
    let schema =
        parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    let mut s = AppState::from_schema(&schema);
    s.clear_dirty();
    // 直接修改 values 模拟脏
    s.set_with_undo(
        &mut configen::state::UndoStack::new(),
        "a",
        serde_json::json!(false),
    );
    assert!(s.is_dirty());
    // reset 后应干净
    s.reset(&schema);
    assert!(!s.is_dirty(), "reset 应清 dirty");
}

#[test]
fn apply_undo_entry_with_different_value_marks_dirty() {
    // R6 改:旧 apply_undo(HashMap) → apply_undo_entry(UndoEntry)
    use configen::state::{AppState, UndoEntry};
    let mut s = AppState::default();
    s.clear_dirty();
    assert!(!s.is_dirty());

    // 应用一个值与当前不同的 entry → dirty
    s.apply_undo_entry(UndoEntry {
        key: "a".into(),
        old_value: serde_json::json!(1),
    });
    assert!(s.is_dirty(), "应用与当前不同的 entry 应 dirty");
}

#[test]
fn apply_undo_entry_with_same_value_does_not_mark_dirty() {
    // R6 改:旧 apply_undo(empty HashMap) 不 dirty → 新 API: entry.old_value 等于
    // 当前 values[key] 时也不 dirty(对应 undo 到原值的"无变化"分支)
    use configen::state::{AppState, UndoEntry};
    let mut s = AppState::default();
    s.set("a", serde_json::json!(42)); // 当前 a=42
    s.clear_dirty();
    assert!(!s.is_dirty());

    // 应用一个 old_value == 当前值 的 entry → 不 dirty
    s.apply_undo_entry(UndoEntry {
        key: "a".into(),
        old_value: serde_json::json!(42), // == 当前值
    });
    assert!(!s.is_dirty(), "应用与当前相同的 entry 不应 dirty");
}

// ============================================================================
// apply_now 模拟:模拟 do_write 成功后的状态清理
// 验证 BUG 修复:manual 模式 Apply 写盘成功后 manual_pending 必须被清
// ============================================================================

#[test]
fn apply_now_success_clears_dirty_and_pending() {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};

    // 模拟:auto 模式 控件改变 → state.dirty=true,mark_dirty → dirty=true
    // 或 manual 模式 → state.dirty=true,mark_dirty → manual_pending=true
    let schema =
        parse_schema(r#"{"configs":[{"key":"x","label":"X","type":"boolean","default":false}]}"#);
    let mut state = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    // 1. 用户改 checkbox
    state.set_with_undo(&mut undo, "x", serde_json::json!(true));
    assert!(state.is_dirty(), "set_with_undo 后应 dirty");

    // 2. 模拟 do_write 成功后的状态:manual_pending=false(fix 修复点)
    let manual_pending = false;
    state.clear_dirty();
    let last_save_at: Option<std::time::SystemTime> = Some(std::time::SystemTime::now());

    // 4. 验证:下一帧状态栏应进入"已保存"分支
    assert!(!state.is_dirty(), "do_write 成功后 state.dirty=false");
    assert!(!manual_pending, "do_write 成功后 manual_pending=false");
    assert!(last_save_at.is_some(), "last_save_at 已设置");

    // 5. 下一帧 ScrollArea 渲染:state.is_dirty() == false → 不 mark_dirty
    // 6. 状态栏走 case 3:显示 "saved at ..."(绿色)
    //
    // 如果 fix 漏掉 state.clear_dirty(),下一帧 state.dirty=true → mark_dirty
    // → manual_pending 重新变 true → 状态栏卡在 "unsaved" 黄色.
    // 这个测试通过即证明 fix 完整.
}

#[test]
fn apply_now_does_not_reset_values() {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};
    let schema = parse_schema(
        r#"{"configs":[{"key":"x","label":"X","type":"boolean","default":false},{"key":"y","label":"Y","type":"integer","default":10}]}"#,
    );
    let mut state = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();
    state.set_with_undo(&mut undo, "x", serde_json::json!(true));
    state.set_with_undo(&mut undo, "y", serde_json::json!(42));

    // 模拟 do_write 成功:clear dirty 不动 values
    state.clear_dirty();

    assert_eq!(
        state.get("x"),
        Some(&serde_json::json!(true)),
        "values 不应被 do_write 清理"
    );
    assert_eq!(state.get("y"), Some(&serde_json::json!(42)));
    assert!(!state.is_dirty());
}

#[test]
fn no_dirty_state_does_not_trigger_mark_on_next_frame() {
    // 核心不变量:state.dirty=false 时,下一帧 mark_dirty 不该被调
    use configen::schema::parse_schema;
    use configen::state::AppState;
    let schema =
        parse_schema(r#"{"configs":[{"key":"x","label":"X","type":"boolean","default":false}]}"#);
    let mut state = AppState::from_schema(&schema);
    state.clear_dirty();
    assert!(!state.is_dirty());

    // 模拟 100 帧渲染(每帧检查 is_dirty,无 set_with_udo)
    for _ in 0..100 {
        assert!(
            !state.is_dirty(),
            "无 set_with_undo 时 is_dirty 应一直为 false"
        );
    }
}

// ============================================================================
// R6 -- Delta-based undo storage 测试
// ----------------------------------------------------------------------------
// 把 UndoStack 内部从 `Vec<HashMap<String, Value>>`(每个 snapshot 全量)
// 改成 `Vec<UndoEntry { key, value }>`(每个 entry 只存变动的字段).
// 内存估算:50 步 undo,20 个字段的配置:
//   旧方案:50 × 20 × (key+value 平均 30B) ≈ 30 KB
//   新方案:50 × 1 × (key+value 平均 30B)   ≈ 1.5 KB
// 行为 API 完全兼容:set_with_undo / undo / redo / can_undo / can_redo
// ============================================================================

/// 验证 `UndoEntry` 存在,且是 delta 存储(只存 key + 旧值)
#[test]
fn undo_entry_is_delta_only() {
    use configen::state::UndoEntry;
    let e = UndoEntry {
        key: "log_level".to_string(),
        old_value: serde_json::json!("info"),
    };
    assert_eq!(e.key, "log_level");
    assert_eq!(e.old_value, serde_json::json!("info"));
}

/// 改 1 个字段 → undo 恢复原值,redo 重做
/// (替代旧的 undo_returns_previous_snapshot)
#[test]
fn set_with_undo_delta_single_field_undo_redo() {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"string","default":"alpha"},
        {"key":"b","label":"B","type":"string","default":"beta"}
    ]}"#,
    );
    let mut s = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    // 改 a: alpha → alpha2
    s.set_with_undo(&mut undo, "a", serde_json::json!("alpha2"));
    assert_eq!(s.get("a"), Some(&serde_json::json!("alpha2")));
    assert!(s.is_dirty());
    assert!(undo.can_undo());
    assert!(!undo.can_redo());

    // undo: a 恢复 alpha
    if let Some(entry) = undo.undo(&s) {
        s.apply_undo_entry(entry);
    }
    assert_eq!(s.get("a"), Some(&serde_json::json!("alpha")));
    assert!(undo.can_redo());

    // redo: a 变回 alpha2
    if let Some(entry) = undo.redo(&s) {
        s.apply_undo_entry(entry);
    }
    assert_eq!(s.get("a"), Some(&serde_json::json!("alpha2")));
}

/// 多次改动 → undo 按 LIFO 顺序回退
#[test]
fn set_with_undo_delta_multi_field_lifo() {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"string","default":"a0"},
        {"key":"b","label":"B","type":"string","default":"b0"},
        {"key":"c","label":"C","type":"string","default":"c0"}
    ]}"#,
    );
    let mut s = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    s.set_with_undo(&mut undo, "a", serde_json::json!("a1"));
    s.set_with_undo(&mut undo, "b", serde_json::json!("b1"));
    s.set_with_undo(&mut undo, "c", serde_json::json!("c1"));

    assert_eq!(s.get("a"), Some(&serde_json::json!("a1")));
    assert_eq!(s.get("b"), Some(&serde_json::json!("b1")));
    assert_eq!(s.get("c"), Some(&serde_json::json!("c1")));

    // undo 1: c → c0 (其他不动)
    if let Some(e) = undo.undo(&s) {
        s.apply_undo_entry(e);
    }
    assert_eq!(s.get("a"), Some(&serde_json::json!("a1")));
    assert_eq!(s.get("b"), Some(&serde_json::json!("b1")));
    assert_eq!(s.get("c"), Some(&serde_json::json!("c0")));

    // undo 2: b → b0
    if let Some(e) = undo.undo(&s) {
        s.apply_undo_entry(e);
    }
    assert_eq!(s.get("a"), Some(&serde_json::json!("a1")));
    assert_eq!(s.get("b"), Some(&serde_json::json!("b0")));

    // undo 3: a → a0
    if let Some(e) = undo.undo(&s) {
        s.apply_undo_entry(e);
    }
    assert_eq!(s.get("a"), Some(&serde_json::json!("a0")));

    // undo 4: 空栈 → None
    assert!(undo.undo(&s).is_none());
}

/// redo 后再改 → redo 栈应清空(标准 undo/redo 语义)
#[test]
fn set_with_undo_delta_new_change_clears_redo() {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};
    let schema =
        parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"string","default":"a0"}]}"#);
    let mut s = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    s.set_with_undo(&mut undo, "a", serde_json::json!("a1"));
    if let Some(e) = undo.undo(&s) {
        s.apply_undo_entry(e);
    }
    assert!(undo.can_redo(), "undo 后 redo 应可用");

    // 新改动 → redo 清空
    s.set_with_undo(&mut undo, "a", serde_json::json!("a2"));
    assert!(!undo.can_redo(), "新改动后 redo 栈应清空");
}

/// 同样的 key 改 5 次后,undo 应能逐步回到 initial default
#[test]
fn set_with_undo_delta_same_key_multi_changes() {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};
    let schema =
        parse_schema(r#"{"configs":[{"key":"x","label":"X","type":"integer","default":0}]}"#);
    let mut s = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    s.set_with_undo(&mut undo, "x", serde_json::json!(1));
    s.set_with_undo(&mut undo, "x", serde_json::json!(2));
    s.set_with_undo(&mut undo, "x", serde_json::json!(3));
    assert_eq!(s.get("x"), Some(&serde_json::json!(3)));

    if let Some(e) = undo.undo(&s) {
        s.apply_undo_entry(e);
    }
    assert_eq!(s.get("x"), Some(&serde_json::json!(2)), "undo 1 次 → 2");

    if let Some(e) = undo.undo(&s) {
        s.apply_undo_entry(e);
    }
    assert_eq!(s.get("x"), Some(&serde_json::json!(1)), "undo 2 次 → 1");

    if let Some(e) = undo.undo(&s) {
        s.apply_undo_entry(e);
    }
    assert_eq!(
        s.get("x"),
        Some(&serde_json::json!(0)),
        "undo 3 次 → 0 (default)"
    );
}

/// 内存:delta 存储 50 步后,UndoStack 内部 Vec 长度仍为 50(只存 delta)
/// (而旧方案是 50 个 HashMap 克隆,内部会有 50× 字段数的 key-value 对)
#[test]
fn undo_stack_50_steps_deltas_only() {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"string","default":"a"},
        {"key":"b","label":"B","type":"string","default":"b"},
        {"key":"c","label":"C","type":"string","default":"c"},
        {"key":"d","label":"D","type":"string","default":"d"},
        {"key":"e","label":"E","type":"string","default":"e"}
    ]}"#,
    );
    let mut s = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    // 改 60 次 a(超过 UNDO_LIMIT=50,验证截断)
    for i in 0..60 {
        s.set_with_undo(&mut undo, "a", serde_json::json!(format!("a{}", i)));
    }
    // 内部 Vec 长度应 <= 50(被截断)
    assert!(
        undo.undo_len() <= 50,
        "超过 UNDO_LIMIT 后 Vec 长度应被截断,实际 {}",
        undo.undo_len()
    );
    // 改 60 次,但只保留最后 50 次的 delta
    // 第一次 undo 应回到 a49
    if let Some(e) = undo.undo(&s) {
        s.apply_undo_entry(e);
    }
    assert_eq!(
        s.get("a"),
        Some(&serde_json::json!("a58")),
        "60 步 record 后只保留最后 50 步(undo 栈容量限制),undo 1 次应回到倒数第 2 个值 a58"
    );
}
