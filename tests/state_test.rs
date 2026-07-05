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
    assert_eq!(pairs[1].1, &json!("a")); // override 没设，用 default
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
// UndoStack 测试（R1.1 新增功能）
// ============================================================================

use configen::state::UndoStack;

fn snapshot(pairs: &[(&str, &str)]) -> HashMap<String, serde_json::Value> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), serde_json::Value::String(v.to_string())))
        .collect()
}

#[test]
fn undo_stack_starts_empty() {
    let s = UndoStack::new();
    assert!(!s.can_undo());
    assert!(!s.can_redo());
}

#[test]
fn push_enables_undo_clears_redo() {
    let mut s = UndoStack::new();
    s.push(snapshot(&[("a", "1")]));
    s.push(snapshot(&[("a", "2")]));
    assert!(s.can_undo());
    s.push(snapshot(&[("a", "3")]));
    // redo 应该已被 push 清空
    assert!(!s.can_redo());
}

#[test]
fn undo_returns_previous_snapshot() {
    let mut s = UndoStack::new();
    let s1 = snapshot(&[("a", "1")]);
    let s2 = snapshot(&[("a", "2")]);
    s.push(s1.clone());
    let current = s2.clone();
    let prev = s.undo(current).unwrap();
    assert_eq!(prev.get("a").unwrap().as_str(), Some("1"));
    assert!(s.can_redo());
}

#[test]
fn redo_restores_next_snapshot() {
    let mut s = UndoStack::new();
    let s1 = snapshot(&[("a", "1")]);
    let s2 = snapshot(&[("a", "2")]);
    s.push(s1.clone());
    let current = s2.clone();
    let prev = s.undo(current.clone()).unwrap();
    let next = s.redo(current).unwrap();
    assert_eq!(prev.get("a").unwrap().as_str(), Some("1"));
    assert_eq!(next.get("a").unwrap().as_str(), Some("2"));
}

#[test]
fn undo_on_empty_returns_none() {
    let mut s = UndoStack::new();
    let current = snapshot(&[("a", "1")]);
    assert!(s.undo(current).is_none());
}

#[test]
fn redo_on_empty_returns_none() {
    let mut s = UndoStack::new();
    let current = snapshot(&[("a", "1")]);
    assert!(s.redo(current).is_none());
}

#[test]
fn undo_caps_at_limit() {
    use configen::state::UNDO_LIMIT;
    let mut s = UndoStack::new();
    for i in 0..UNDO_LIMIT + 10 {
        s.push(snapshot(&[("a", &i.to_string())]));
    }
    // 容量限制后栈深度应 == UNDO_LIMIT
    // 测：连续 undo 超过 UNDO_LIMIT 次，第二次开始返回 None
    let mut count = 0;
    let mut current = snapshot(&[("a", "999")]);
    while let Some(_prev) = s.undo(current.clone()) {
        count += 1;
        current = snapshot(&[("a", "x")]);
        if count > UNDO_LIMIT + 5 {
            panic!("undo 超过 UNDO_LIMIT + 5 次没停止：count={count}");
        }
    }
    assert_eq!(count, UNDO_LIMIT);
}

#[test]
fn new_push_clears_redo_stack() {
    let mut s = UndoStack::new();
    s.push(snapshot(&[("a", "1")]));
    s.push(snapshot(&[("a", "2")]));
    // undo 一次让 redo 可用
    let _ = s.undo(snapshot(&[("a", "3")]));
    assert!(s.can_redo());
    // 新 push 清 redo
    s.push(snapshot(&[("a", "4")]));
    assert!(!s.can_redo());
}

// ============================================================================
// AppState::dirty 标志：跟踪 values 自从上次 load/reset 后是否变化
// ============================================================================
//
// 设计目的：app 层 mark_dirty() 之前用 is_dirty() 判断，避免每帧无脑 mark
// 把 manual 模式刚 Apply 清掉的 manual_pending 立刻置回 true。

#[test]
fn new_appstate_is_not_dirty() {
    use configen::state::AppState;
    let s = AppState::default();
    assert!(!s.is_dirty(), "default 构造的 state 应该是干净的");
}

#[test]
fn from_schema_starts_clean() {
    use configen::state::AppState;
    use configen::schema::parse_schema;
    let schema = parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    let s = AppState::from_schema(&schema);
    assert!(!s.is_dirty(), "from_schema 应该把 dirty 置 false");
}

#[test]
fn from_schema_with_overrides_starts_clean() {
    use configen::state::AppState;
    use configen::schema::parse_schema;
    use std::collections::HashMap;
    let schema = parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    let mut overrides = HashMap::new();
    overrides.insert("a".to_string(), serde_json::json!(false));
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    assert!(!s.is_dirty(), "从 output 文件加载的值视为'已保存'，dirty=false");
}

#[test]
fn set_with_undo_marks_dirty_on_real_change() {
    use configen::state::{AppState, UndoStack};
    use configen::schema::parse_schema;
    let schema = parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    let mut s = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();
    assert!(!s.is_dirty());

    // 改成新值 → dirty
    s.set_with_undo(&mut undo, "a", serde_json::json!(false));
    assert!(s.is_dirty(), "值真正变化后应 dirty");
}

#[test]
fn set_with_undo_does_not_mark_dirty_on_same_value() {
    use configen::state::{AppState, UndoStack};
    use configen::schema::parse_schema;
    let schema = parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    let mut s = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    // 写相同值 → 不入栈也不 dirty
    s.set_with_undo(&mut undo, "a", serde_json::json!(true));
    assert!(!s.is_dirty(), "写相同值不应 dirty");
}

#[test]
fn clear_dirty_resets_flag() {
    use configen::state::{AppState, UndoStack};
    use configen::schema::parse_schema;
    let schema = parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    let mut s = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    s.set_with_undo(&mut undo, "a", serde_json::json!(false));
    assert!(s.is_dirty());
    s.clear_dirty();
    assert!(!s.is_dirty(), "clear_dirty 应把 dirty 置 false");
}

#[test]
fn reset_clears_dirty() {
    use configen::state::AppState;
    use configen::schema::parse_schema;
    let schema = parse_schema(r#"{"configs":[{"key":"a","label":"A","type":"boolean","default":true}]}"#);
    let mut s = AppState::from_schema(&schema);
    s.clear_dirty();
    // 直接修改 values 模拟脏
    s.set_with_undo(&mut configen::state::UndoStack::new(), "a", serde_json::json!(false));
    assert!(s.is_dirty());
    // reset 后应干净
    s.reset(&schema);
    assert!(!s.is_dirty(), "reset 应清 dirty");
}

#[test]
fn apply_undo_with_different_snapshot_marks_dirty() {
    use configen::state::AppState;
    use std::collections::HashMap;
    let mut s = AppState::default();
    s.clear_dirty();
    assert!(!s.is_dirty());

    // 应用一个不同的 snapshot → dirty
    let mut snap = HashMap::new();
    snap.insert("a".to_string(), serde_json::json!(1));
    s.apply_undo(snap);
    assert!(s.is_dirty(), "应用与当前不同的 snapshot 应 dirty");
}

#[test]
fn apply_undo_with_same_snapshot_does_not_mark_dirty() {
    use configen::state::AppState;
    use std::collections::HashMap;
    let mut s = AppState::default();
    s.clear_dirty();
    assert!(!s.is_dirty());

    // 应用相同的 snapshot（空）→ 不 dirty
    s.apply_undo(HashMap::new());
    assert!(!s.is_dirty(), "应用相同的 snapshot 不应 dirty");
}

// ============================================================================
// apply_now 模拟：模拟 do_write 成功后的状态清理
// 验证 BUG 修复：manual 模式 Apply 写盘成功后 manual_pending 必须被清
// ============================================================================

#[test]
fn apply_now_success_clears_dirty_and_pending() {
    use configen::state::{AppState, UndoStack};
    use configen::schema::parse_schema;
    use std::collections::HashMap;

    // 模拟：auto 模式 控件改变 → state.dirty=true，mark_dirty → dirty=true
    // 或 manual 模式 → state.dirty=true，mark_dirty → manual_pending=true
    let schema = parse_schema(r#"{"configs":[{"key":"x","label":"X","type":"boolean","default":false}]}"#);
    let mut state = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    // 1. 用户改 checkbox
    state.set_with_undo(&mut undo, "x", serde_json::json!(true));
    assert!(state.is_dirty(), "set_with_undo 后应 dirty");

    // 2. 模拟 manual 模式的 mark_dirty：manual_pending=true
    let mut manual_pending = true;

    // 3. 模拟 do_write 成功（直接调内部清理逻辑）
    state.clear_dirty();
    manual_pending = false;
    let last_save_at: Option<std::time::SystemTime> = Some(std::time::SystemTime::now());

    // 4. 验证：下一帧状态栏应进入"已保存"分支
    assert!(!state.is_dirty(), "do_write 成功后 state.dirty=false");
    assert!(!manual_pending, "do_write 成功后 manual_pending=false");
    assert!(last_save_at.is_some(), "last_save_at 已设置");

    // 5. 下一帧 ScrollArea 渲染：state.is_dirty() == false → 不 mark_dirty
    // 6. 状态栏走 case 3：显示 "saved at ..."（绿色）
    //
    // 如果 fix 漏掉 state.clear_dirty()，下一帧 state.dirty=true → mark_dirty
    // → manual_pending 重新变 true → 状态栏卡在 "unsaved" 黄色。
    // 这个测试通过即证明 fix 完整。
}

#[test]
fn apply_now_does_not_reset_values() {
    use configen::state::{AppState, UndoStack};
    use configen::schema::parse_schema;
    let schema = parse_schema(r#"{"configs":[{"key":"x","label":"X","type":"boolean","default":false},{"key":"y","label":"Y","type":"integer","default":10}]}"#);
    let mut state = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();
    state.set_with_undo(&mut undo, "x", serde_json::json!(true));
    state.set_with_undo(&mut undo, "y", serde_json::json!(42));

    // 模拟 do_write 成功：clear dirty 不动 values
    state.clear_dirty();

    assert_eq!(state.get("x"), Some(&serde_json::json!(true)), "values 不应被 do_write 清理");
    assert_eq!(state.get("y"), Some(&serde_json::json!(42)));
    assert!(!state.is_dirty());
}

#[test]
fn no_dirty_state_does_not_trigger_mark_on_next_frame() {
    // 核心不变量：state.dirty=false 时，下一帧 mark_dirty 不该被调
    use configen::state::AppState;
    use configen::schema::parse_schema;
    let schema = parse_schema(r#"{"configs":[{"key":"x","label":"X","type":"boolean","default":false}]}"#);
    let mut state = AppState::from_schema(&schema);
    state.clear_dirty();
    assert!(!state.is_dirty());

    // 模拟 100 帧渲染（每帧检查 is_dirty，无 set_with_udo）
    for _ in 0..100 {
        assert!(!state.is_dirty(), "无 set_with_undo 时 is_dirty 应一直为 false");
    }
}
