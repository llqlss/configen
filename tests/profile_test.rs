use configen::app::SchemaSession;
use configen::i18n::Lang;
use configen::io::SchemaSource;
use configen::schema::parse_schema;
use configen::state::AppState;

#[test]
fn applying_a_profile_overwrites_only_declared_keys_and_marks_dirty() {
    let schema = parse_schema(
        r#"{
            "configs": [
                {"key":"app.host","label":"Host","type":"string","default":"127.0.0.1"},
                {"key":"app.port","label":"Port","type":"integer","default":80},
                {"key":"app.debug","label":"Debug","type":"boolean","default":false}
            ],
            "profiles": {
                "dev": {"values": {"app.host":"localhost","app.port":8080}}
            }
        }"#,
    );
    let state = AppState::from_schema(&schema);
    let mut session = SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state);

    assert_eq!(session.apply_profile("dev").expect("profile exists"), 2);
    assert_eq!(
        session.state.get("app.host"),
        Some(&serde_json::json!("localhost"))
    );
    assert_eq!(
        session.state.get("app.port"),
        Some(&serde_json::json!(8080))
    );
    assert_eq!(
        session.state.get("app.debug"),
        Some(&serde_json::json!(false))
    );
    assert!(session.state.is_dirty());
}

#[test]
fn unknown_profile_or_bad_value_is_rejected_without_writing() {
    let schema = parse_schema(
        r#"{
            "configs": [
                {"key":"port","label":"Port","type":"integer","default":80}
            ],
            "profiles": {
                "bad": {"values": {"port":"not-an-int"}}
            }
        }"#,
    );
    let state = AppState::from_schema(&schema);
    let mut session = SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state);

    assert!(session.apply_profile("missing").is_err());
    assert!(session.apply_profile("bad").is_err());
    assert_eq!(session.state.get("port"), Some(&serde_json::json!(80)));
    assert!(!session.state.is_dirty());
}

#[test]
fn profile_errors_follow_caller_language() {
    let schema = parse_schema(r#"{"configs":[],"profiles":{}}"#);
    let state = AppState::from_schema(&schema);
    let mut session = SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state);
    let err = session
        .apply_profile_with_lang("missing", Lang::En)
        .expect_err("missing profile");
    assert!(err.contains("Profile not found"), "unexpected error: {err}");
}

#[test]
fn profile_value_outside_range_or_pattern_is_rejected_without_writing() {
    let schema = parse_schema(
        r#"{
            "configs": [
                {"key":"port","label":"Port","type":"integer","default":80,"min":1,"max":100},
                {"key":"token","label":"Token","type":"string","default":"ok","pattern":"^[a-z]+$"}
            ],
            "profiles": {
                "bad_range": {"values": {"port":999}},
                "bad_pattern": {"values": {"token":"NOT-OK"}}
            }
        }"#,
    );
    let state = AppState::from_schema(&schema);
    let mut session = SchemaSession::new_with_state(schema, SchemaSource::Builtin, None, state);

    assert!(session.apply_profile("bad_range").is_err());
    assert!(session.apply_profile("bad_pattern").is_err());
    assert_eq!(session.state.get("port"), Some(&serde_json::json!(80)));
    assert_eq!(session.state.get("token"), Some(&serde_json::json!("ok")));
    assert!(!session.state.is_dirty());
}
