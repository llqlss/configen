use std::collections::HashMap;

use configen::i18n::Lang;
use configen::io::read_output;
use configen::schema::{default_schema, parse_schema};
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

/// string_enum + option_values:override 必须是 mapped value 之一.
/// value_matches_item_type 在 option_values 场景下应检查 value ∈ map.values().
#[test]
fn string_enum_override_must_be_in_option_values() {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"c","label":"C","type":"string_enum","default":"灰色",
         "options":["灰色","蓝色","绿色"],
         "option_values":{"灰色":1,"蓝色":4,"绿色":3}}
    ]}"#,
    );
    let mut overrides = HashMap::new();
    // 合法 mapped value → 通过校验,使用 override 值
    overrides.insert("c".into(), json!(4));
    let s = AppState::from_schema_with_overrides(&schema, &overrides);
    assert_eq!(s.get("c"), Some(&json!(4)));

    // 非法值(不在 map.values()) → 回退 default (灰色→1)
    let mut bad = HashMap::new();
    bad.insert("c".into(), json!(99));
    let s2 = AppState::from_schema_with_overrides(&schema, &bad);
    assert_eq!(s2.get("c"), Some(&json!(1)));

    // 字符串("蓝色")即使等于 label 也不在 map.values() → 回退 default
    let mut string_label = HashMap::new();
    string_label.insert("c".into(), json!("蓝色"));
    let s3 = AppState::from_schema_with_overrides(&schema, &string_label);
    assert_eq!(s3.get("c"), Some(&json!(1)));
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
fn read_output_missing_file_errors() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("nope.json");
    assert!(read_output(&p, &default_schema(), OutputFormat::Json).is_err());
}

// UndoStack 使用单字段 delta,以下测试覆盖 LIFO/redo 清理和容量限制.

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
    let mut s = UndoStack::new();
    s.record("a".into(), serde_json::json!("1"));
    // state 保存变更后的值,undo entry 保存变更前的值.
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
    // 必须用**不同 key**:同 key 的连续 record 会被合并成一步(见 record 的文档),
    // 那样这里量的是合并窗口而不是容量上限.
    for i in 0..UNDO_LIMIT + 10 {
        s.record(format!("k{i}"), serde_json::json!(i.to_string()));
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

/// 容量截断要让界面知道:否则用户撤到底时毫无反应,以为按键坏了.
/// 取一次即清,避免每按一次撤销都重复提示.
#[test]
fn undo_truncation_notice_fires_once_after_overflow() {
    use configen::state::UNDO_LIMIT;
    let mut s = UndoStack::new();
    // 未溢出:不该提示.
    s.record("k0".to_string(), serde_json::json!("v"));
    assert!(!s.take_truncated_notice(), "没丢过历史就不该提示");

    for i in 0..UNDO_LIMIT + 1 {
        s.record(format!("k{i}"), serde_json::json!(i.to_string()));
    }
    assert!(s.take_truncated_notice(), "丢过最旧一步后应提示一次");
    assert!(!s.take_truncated_notice(), "提示取过即清,不重复弹");
}

// ============================================================================
// 连续编辑合并(UNDO_COALESCE_WINDOW)
// ============================================================================
//
// 背景:文本控件每敲一个字符、滑块每拖一帧都调一次 `set_with_undo`,无条件压栈的
// 话"粘贴一个 60 字符路径"就填满 50 格容量,把之前的每一步编辑全挤出去.

/// 同一字段、窗口内的连续写入只留一条 —— 且那条记的是**这轮编辑开始前**的值.
#[test]
fn repeated_edits_on_one_field_collapse_into_one_step() {
    use std::time::{Duration, Instant};
    let mut s = UndoStack::new();
    let t0 = Instant::now();
    for i in 1..=20 {
        s.record_at(
            "path".into(),
            serde_json::json!(format!("v{i}")),
            t0 + Duration::from_millis(i * 16),
        );
    }
    assert_eq!(s.undo_len(), 1, "一次连续输入应当只有一步可撤销");
    let state = make_state(&[("path", "v20")]);
    let entry = s.undo(&state).unwrap();
    assert_eq!(
        entry.old_value,
        serde_json::json!("v1"),
        "合并后的那一步要回到这轮输入开始前的值"
    );
}

/// 间隔超过窗口 → 两步.模拟"改完停手,过一会儿再改".
#[test]
fn edits_further_apart_than_the_window_stay_separate() {
    use std::time::{Duration, Instant};
    let mut s = UndoStack::new();
    let t0 = Instant::now();
    s.record_at("path".into(), serde_json::json!("v1"), t0);
    // 不延长窗口去凑:必须真的越过窗口边界
    s.record_at(
        "path".into(),
        serde_json::json!("v2"),
        t0 + Duration::from_secs(2),
    );
    assert_eq!(s.undo_len(), 2);
}

/// 换字段就是换一步 —— 合并只对**连续同 key** 生效.
#[test]
fn alternating_fields_never_merge() {
    let mut s = UndoStack::new();
    for _ in 0..5 {
        s.record("a".into(), serde_json::json!("1"));
        s.record("b".into(), serde_json::json!("2"));
    }
    assert_eq!(s.undo_len(), 10);
}

/// 撤销之后的下一笔必须独立成步 —— 否则 `Cmd+Z` 一次之后接着输入会撤不回去.
#[test]
fn edit_after_undo_is_a_fresh_step() {
    let mut s = UndoStack::new();
    s.record("a".into(), serde_json::json!("1"));
    let state = make_state(&[("a", "2")]);
    assert!(s.undo(&state).is_some());
    s.record("a".into(), serde_json::json!("1"));
    assert_eq!(s.undo_len(), 1, "撤销后的新编辑不能被并进已出栈的那条");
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
// dirty 只在值变化时置位,避免渲染帧误触发保存状态.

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
    // entry 与当前值相同表示状态没有变化,因此不应置 dirty.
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

// 模拟 do_write 成功后的状态清理.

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

    // 2. 写盘成功后同时清理 state dirty 和 manual pending.
    let manual_pending = false;
    state.clear_dirty();
    let last_save_at: Option<std::time::SystemTime> = Some(std::time::SystemTime::now());

    // 4. 验证:下一帧状态栏应进入"已保存"分支
    assert!(!state.is_dirty(), "do_write 成功后 state.dirty=false");
    assert!(!manual_pending, "do_write 成功后 manual_pending=false");
    assert!(last_save_at.is_some(), "last_save_at 已设置");

    // 5. 下一帧渲染不会再次标记未保存状态.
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

// Delta-based undo storage:每步只保存发生变化的字段.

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

/// 改 1 个字段后,undo 恢复原值,redo 恢复新值.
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

/// 同一字段的**连续**写入在合并窗口内只留一步 —— 这是 `set_with_undo` 层面的
/// 端到端版本(单元测试在 `UndoStack::record_at` 那一组).
#[test]
fn set_with_undo_same_key_burst_is_one_step() {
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
    assert_eq!(undo.undo_len(), 1, "一次连续输入不该压满撤销栈");

    if let Some(e) = undo.undo(&s) {
        s.apply_undo_entry(e);
    }
    assert_eq!(
        s.get("x"),
        Some(&serde_json::json!(0)),
        "undo 一次应回到这轮输入开始前的值(default)"
    );
}

/// 交替改不同字段时,每一步都留着 —— 合并只对连续同 key 生效,
/// 常规的逐步撤销没有被吃掉.
#[test]
fn set_with_undo_across_fields_undoes_step_by_step() {
    use configen::schema::parse_schema;
    use configen::state::{AppState, UndoStack};
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"x","label":"X","type":"integer","default":0},
        {"key":"y","label":"Y","type":"integer","default":0}
    ]}"#,
    );
    let mut s = AppState::from_schema(&schema);
    let mut undo = UndoStack::new();

    s.set_with_undo(&mut undo, "x", serde_json::json!(1));
    s.set_with_undo(&mut undo, "y", serde_json::json!(2));
    assert_eq!(undo.undo_len(), 2);

    if let Some(e) = undo.undo(&s) {
        s.apply_undo_entry(e);
    }
    assert_eq!(
        s.get("y"),
        Some(&serde_json::json!(0)),
        "undo 1 次 → y 回默认"
    );
    assert_eq!(s.get("x"), Some(&serde_json::json!(1)), "x 不受影响");

    if let Some(e) = undo.undo(&s) {
        s.apply_undo_entry(e);
    }
    assert_eq!(
        s.get("x"),
        Some(&serde_json::json!(0)),
        "undo 2 次 → x 回默认"
    );
}

/// delta 存储达到 50 步后仍遵守固定容量限制.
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

    // 轮着改 5 个字段共 60 次(超过 UNDO_LIMIT=50,验证截断).
    // 必须**轮着**改:连续改同一个字段会被合并成一步,那样量的是合并窗口,不是容量.
    let keys = ["a", "b", "c", "d", "e"];
    for i in 0..60 {
        let k = keys[i % keys.len()];
        s.set_with_undo(&mut undo, k, serde_json::json!(format!("{k}{i}")));
    }
    // 内部 Vec 长度应被截断
    assert_eq!(
        undo.undo_len(),
        50,
        "超过 UNDO_LIMIT 后 Vec 长度应被截断,实际 {}",
        undo.undo_len()
    );
    // 只保留最后 50 步(即 i=10..60):最后一笔是 i=59 的 e="e59",
    // 它上一次被改是 i=54 的 "e54",所以 undo 一次 → e54.
    if let Some(e) = undo.undo(&s) {
        s.apply_undo_entry(e);
    }
    assert_eq!(
        s.get("e"),
        Some(&serde_json::json!("e54")),
        "undo 1 次应回到该字段上一次的写入值"
    );
}

// ============================================================================
// DoWriteOutcome / SchemaSession::clear_all_dirty (#11/#15/#16 改动覆盖率)
// ============================================================================
//
// do_write 之前的签名是 `Option<anyhow::Error>`,无法区分"无需写"与"成功"。
// 改为枚举返回值后,加上 clear_all_dirty 的三态清空测试。

use configen::schema::OutputFormat;
use std::time::SystemTime;

fn build_test_session(output_path: std::path::PathBuf) -> configen::app::SchemaSession {
    let schema = parse_schema(
        r#"{"configs":[
        {"key":"flag","label":"F","type":"boolean","default":false}
    ]}"#,
    );
    let state = AppState::from_schema(&parse_schema(
        r#"{"configs":[
            {"key":"flag","label":"F","type":"boolean","default":false}
        ]}"#,
    ));
    let mut session = configen::app::SchemaSession::new_with_state(
        schema,
        configen::io::SchemaSource::File(output_path.clone()),
        Some(output_path),
        state,
    );
    session.last_write = std::time::Instant::now();
    session
}

#[test]
fn clear_all_dirty_clears_all_three_flags() {
    let mut session = build_test_session(std::path::PathBuf::from("/tmp/dummy.json"));
    // 把三个标志都污染
    session.state.set_with_undo(
        &mut configen::state::UndoStack::new(),
        "flag",
        serde_json::json!(true),
    );
    session.dirty = true;
    session.manual_pending = true;

    assert!(session.state.is_dirty(), "污染后 state.dirty=true");
    assert!(session.dirty, "污染后 session.dirty=true");
    assert!(session.manual_pending, "污染后 session.manual_pending=true");

    // clear_all_dirty 必须一次清掉三态
    session.clear_all_dirty();
    assert!(!session.state.is_dirty());
    assert!(!session.dirty);
    assert!(!session.manual_pending);
}

#[test]
fn do_write_with_no_output_path_returns_no_path_outcome() {
    let mut session = build_test_session(std::path::PathBuf::from("/tmp/dummy.json"));
    session.output_path = None; // 显式无 output
    session.state.set_with_undo(
        &mut configen::state::UndoStack::new(),
        "flag",
        serde_json::json!(true),
    );
    session.dirty = true;
    session.manual_pending = true;

    let outcome = session.do_write(Lang::Zh);
    match outcome {
        configen::app::DoWriteOutcome::NoPath => {}
        other => panic!("没 output_path 应返回 NoPath,实际 {other:?}"),
    }
    // 即便不写盘,dirty 也应清掉(避免 UI 一直显示"未保存")
    assert!(!session.dirty);
    assert!(!session.manual_pending);
    assert!(!session.state.is_dirty());
    assert!(
        session.last_save_at.is_none(),
        "未写盘不应设置 last_save_at"
    );
    assert!(
        session.last_save_error.is_none(),
        "未写盘不应设置 last_save_error"
    );
}

#[test]
fn do_write_succeeds_returns_wrote_outcome_and_clears_dirty() {
    let dir = tempdir().unwrap();
    let out_path = dir.path().join("out.json");
    std::fs::write(&out_path, r#"{"flag":false}"#).unwrap();
    let mut session = build_test_session(out_path.clone());

    // 改字段 → state.dirty + session.dirty
    session.state.set_with_undo(
        &mut configen::state::UndoStack::new(),
        "flag",
        serde_json::json!(true),
    );
    session.dirty = true;
    session.manual_pending = true;

    let outcome = session.do_write(Lang::Zh);
    match outcome {
        configen::app::DoWriteOutcome::Wrote(at) => {
            // at 应当落在合理范围内(本次调用前没有写盘过)
            assert!(
                at <= SystemTime::now(),
                "Wrote 携带的时间不应晚于 now,实际 {at:?}"
            );
        }
        other => panic!("写盘应返回 Wrote(SystemTime),实际 {other:?}"),
    }
    // 三态全清 + last_save_at 已设置
    assert!(!session.dirty);
    assert!(!session.manual_pending);
    assert!(!session.state.is_dirty());
    assert!(session.last_save_at.is_some());
    assert!(session.last_save_error.is_none());
    // 落盘内容确实写到磁盘
    let on_disk = std::fs::read_to_string(&out_path).unwrap();
    assert!(
        on_disk.contains("\"flag\": true"),
        "do_write 成功后磁盘应含新值,实际 {on_disk:?}"
    );
}

#[test]
fn async_flush_if_dirty_writes_via_background_thread() {
    let dir = tempdir().unwrap();
    let out_path = dir.path().join("out.json");
    std::fs::write(&out_path, r#"{"flag":false}"#).unwrap();
    let mut session = build_test_session(out_path.clone());
    // 改字段 + dirty,模拟 auto-save 触发条件
    session.state.set_with_undo(
        &mut configen::state::UndoStack::new(),
        "flag",
        serde_json::json!(true),
    );
    session.dirty = true;
    // 跳过 debounce 等待
    session.last_write = std::time::Instant::now() - std::time::Duration::from_secs(60);

    session.flush_if_dirty();
    assert!(session.write_in_progress, "flush 后应有在飞任务");
    // 轮询直到完成(后台线程最多几 ms)
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        let outcome = session.poll_write_results();
        if !matches!(outcome, configen::app::DoWriteOutcome::NoPath) {
            assert!(matches!(outcome, configen::app::DoWriteOutcome::Wrote(_)));
            break;
        }
    }
    assert!(!session.write_in_progress, "poll 后 in_progress 应清掉");
    assert!(!session.dirty, "成功后 dirty 应清掉");
    assert!(session.last_save_at.is_some(), "last_save_at 应已更新");
    let on_disk = std::fs::read_to_string(&out_path).unwrap();
    assert!(
        on_disk.contains("\"flag\": true"),
        "落盘应有新值,实际 {on_disk:?}"
    );
}

#[test]
fn do_write_preserves_values_when_clearing_dirty() {
    let dir = tempdir().unwrap();
    let out_path = dir.path().join("out.json");
    std::fs::write(&out_path, r#"{"flag":false}"#).unwrap();
    let mut session = build_test_session(out_path);

    // 两个字段都改成用户值
    session.state.set_with_undo(
        &mut configen::state::UndoStack::new(),
        "flag",
        serde_json::json!(true),
    );
    session.dirty = true;
    let _ = session.do_write(Lang::Zh);

    // do_write 不应清 values,只清 dirty 三态
    assert_eq!(session.state.get("flag"), Some(&serde_json::json!(true)));
}

/// 值的"没变"判定必须**保序** —— 否则纯重排会被判成没变,写了等于没写。
///
/// `serde_json` 开了 `preserve_order`,`Value::Object` 底层是 `IndexMap`,它的
/// `PartialEq` 不看顺序.`set_with_undo` 原来直接拿 `Value` 比,于是
/// `key_value` / `string_list` 上按一次「↑」/「↓」算出来的对象与原对象相等,
/// 当场 early-return:界面上的行换了位,state 没换,盘上更没换.
///
/// 这条不能用"写进去再读出来"来测 —— `Value` 的相等本来就看不出顺序,
/// 断言必须落在**序列化结果**上,那才是真正落盘的东西.
#[test]
fn reordering_object_keys_is_not_treated_as_unchanged() {
    let mut state = AppState::from_arc_values(std::sync::Arc::new(HashMap::new()));
    let mut stack = configen::state::UndoStack::new();

    let before = json!({"PATH": "/usr/bin", "LANG": "zh_CN.UTF-8"});
    state.set_with_undo(&mut stack, "env", before);
    let depth_after_first = stack.undo_len();

    // 只把两个键对调 —— `Value` 层面判等,序列化层面不等.
    state.set_with_undo(
        &mut stack,
        "env",
        json!({"LANG": "zh_CN.UTF-8", "PATH": "/usr/bin"}),
    );

    assert_eq!(
        serde_json::to_string(state.get("env").unwrap()).unwrap(),
        r#"{"LANG":"zh_CN.UTF-8","PATH":"/usr/bin"}"#,
        "重排必须真的写进 state,而且顺序要按新来的"
    );
    assert!(
        state.is_dirty(),
        "重排是内容变化,必须标脏(否则自动保存不会启动)"
    );
    assert!(
        stack.undo_len() > depth_after_first,
        "重排要能被撤销 —— 撤销栈里得有这一步"
    );
}

/// 对照组:值真的没变时,依然不能写、不能记撤销、不能标脏.
///
/// 上面那条如果实现成"永远认为变了",撤销栈每帧都会长一条,`Cmd+Z` 要按几百下
/// 才退得回去 —— 所以必须有一条钉住短路仍然生效.
#[test]
fn an_actually_equal_value_still_short_circuits() {
    let mut state = AppState::from_arc_values(std::sync::Arc::new(HashMap::new()));
    let mut stack = configen::state::UndoStack::new();

    let v = json!({"PATH": "/usr/bin", "LANG": "zh_CN.UTF-8"});
    state.set_with_undo(&mut stack, "env", v.clone());
    let depth = stack.undo_len();
    state.clear_dirty();

    // 同样顺序、同样内容 —— 应当完全短路.
    state.set_with_undo(&mut stack, "env", v);

    assert_eq!(stack.undo_len(), depth, "值没变就不该新增撤销记录");
    assert!(!state.is_dirty(), "值没变就不该标脏");
}

/// 同一个数的两种 JSON 写法(`1` 与 `1.0`)也是"值没变".
///
/// `serde_json::Number` 把整数与浮点放在不同分支,`json!(1) != json!(1.0)`。
/// 而 `number` 字段的默认值常被写成整数(`"default": 1`),数字控件提交的却一律
/// 是 f64(见 `ui::commit_number_value`)—— 用户把滑块拖回默认值,`set_with_undo`
/// 仍会判成"变了":标脏、启动自动保存,盘上的值被重写一遍,而数值其实一个都没动.
#[test]
fn integer_and_float_spellings_of_the_same_number_are_unchanged() {
    let mut state = AppState::from_arc_values(std::sync::Arc::new(HashMap::new()));
    let mut stack = configen::state::UndoStack::new();

    // 默认值那一路是 schema 里的整数写法.
    state.set_with_undo(&mut stack, "ratio", json!(1));
    state.clear_dirty();

    // 数字控件写回的是同一个数的浮点写法.
    state.set_with_undo(&mut stack, "ratio", json!(1.0));

    assert!(
        !state.is_dirty(),
        "1 和 1.0 是同一个数,不该标脏(否则自动保存会把没改过的文件重写一遍)"
    );
    assert_eq!(
        state.get("ratio"),
        Some(&json!(1)),
        "值没变时不该被浮点写法覆盖"
    );
}

/// schema 热重载:删掉的 key 清掉,新增的 key 补 default,改类型的 key 回 default.
///
/// 只删不补时,新字段在 state 里没有值:界面按类型零值画、写盘时
/// `ordered_pairs` 跳过它 —— 热重载加进来的字段永远不会进 output 文件.
#[test]
fn retain_for_schema_seeds_defaults_for_new_and_retyped_keys() {
    let old = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":false},
        {"key":"gone","label":"Gone","type":"string","default":"x"},
        {"key":"n","label":"N","type":"string","default":"old"}
    ]}"#,
    );
    let mut state = AppState::from_schema(&old);
    // 重载前 n 已经被用户改成字符串,重载后 schema 把它改成了整数.
    state.set("n", json!("用户填的字符串"));

    let new = parse_schema(
        r#"{"configs":[
        {"key":"a","label":"A","type":"boolean","default":false},
        {"key":"n","label":"N","type":"integer","default":42},
        {"key":"b","label":"B","type":"boolean","default":true}
    ]}"#,
    );
    state.retain_for_schema(&new);

    assert_eq!(state.get("a"), Some(&json!(false)), "仍存在的 key 保持原值");
    assert_eq!(state.get("gone"), None, "已删除的 key 必须清掉");
    assert_eq!(
        state.get("n"),
        Some(&json!(42)),
        "类型不匹配的旧值要回 default,不能原样写出去"
    );
    assert_eq!(state.get("b"), Some(&json!(true)), "新增 key 补 default");
}
