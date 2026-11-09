use configen::app::SchemaSession;
use configen::io::SchemaSource;
use configen::schema::parse_schema;
use configen::state::AppState;

fn session(schema_json: &str) -> SchemaSession {
    let schema = parse_schema(schema_json);
    let state = AppState::from_schema(&schema);
    SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state)
}

#[test]
fn recipe_applies_set_toggle_and_copy_as_one_operation() {
    let mut s = session(
        r#"{
            "configs":[
                {"key":"host","label":"Host","type":"string","default":"127.0.0.1"},
                {"key":"port","label":"Port","type":"integer","default":80},
                {"key":"tls","label":"TLS","type":"boolean","default":false},
                {"key":"mirror","label":"Mirror","type":"string","default":"x"}
            ],
            "recipes":{"dev":{"ops":[
                {"set":{"host":"localhost","port":8080}},
                {"toggle":["tls"]},
                {"copy":{"from":"host","to":"mirror"}}
            ]}}
        }"#,
    );
    assert_eq!(s.apply_recipe("dev").expect("recipe"), 4);
    assert_eq!(s.state.get("host"), Some(&serde_json::json!("localhost")));
    assert_eq!(s.state.get("port"), Some(&serde_json::json!(8080)));
    assert_eq!(s.state.get("tls"), Some(&serde_json::json!(true)));
    assert_eq!(s.state.get("mirror"), Some(&serde_json::json!("localhost")));
    assert!(s.state.is_dirty());
}

#[test]
fn invalid_recipe_does_not_partially_apply() {
    let mut s = session(
        r#"{
            "configs":[
                {"key":"a","label":"A","type":"integer","default":1},
                {"key":"b","label":"B","type":"integer","default":2}
            ],
            "recipes":{"bad":{"ops":[
                {"set":{"a":9}},
                {"set":{"b":"not-an-int"}}
            ]}}
        }"#,
    );
    assert!(s.apply_recipe("bad").is_err());
    assert_eq!(s.state.get("a"), Some(&serde_json::json!(1)));
    assert_eq!(s.state.get("b"), Some(&serde_json::json!(2)));
    assert!(!s.state.is_dirty());
}

#[test]
fn copy_cycle_is_rejected_even_when_both_fields_have_values() {
    let mut s = session(
        r#"{
            "configs":[
                {"key":"a","label":"A","type":"integer","default":1},
                {"key":"b","label":"B","type":"integer","default":2}
            ],
            "recipes":{"cycle":{"ops":[
                {"set":{"a":7}},
                {"copy":{"from":"a","to":"b"}},
                {"copy":{"from":"b","to":"a"}}
            ]}}
        }"#,
    );
    assert!(s.apply_recipe("cycle").is_err());
    assert_eq!(s.state.get("a"), Some(&serde_json::json!(1)));
}

#[test]
fn recipe_value_outside_range_is_rejected_without_partial_apply() {
    let mut s = session(
        r#"{
            "configs":[
                {"key":"port","label":"Port","type":"integer","default":80,"min":1,"max":100}
            ],
            "recipes":{"bad":{"ops":[{"set":{"port":999}}]}}
        }"#,
    );
    assert!(s.apply_recipe("bad").is_err());
    assert_eq!(s.state.get("port"), Some(&serde_json::json!(80)));
    assert!(!s.state.is_dirty());
}

#[test]
fn recipe_copy_to_pattern_field_is_rejected() {
    let mut s = session(
        r#"{
            "configs":[
                {"key":"source","label":"Source","type":"string","default":"OK"},
                {"key":"target","label":"Target","type":"string","default":"ok","pattern":"^[a-z]+$"}
            ],
            "recipes":{"copy":{"ops":[{"copy":{"from":"source","to":"target"}}]}}
        }"#,
    );
    assert!(s.apply_recipe("copy").is_err());
    assert_eq!(s.state.get("target"), Some(&serde_json::json!("ok")));
    assert!(!s.state.is_dirty());
}
