use configen::cli::mcp::handle_request;
use configen::schema::parse_schema;
use serde_json::json;

fn schema() -> configen::schema::ConfigSchema {
    parse_schema(
        r#"{
            "configs":[
                {"key":"host","label":"Host","type":"string","default":"localhost","pattern":"^[a-z]+$"},
                {"key":"token","label":"Token","type":"string","default":"hunter2","secret":true},
                {"key":"port","label":"Port","type":"integer","default":80,"min":1,"max":65535},
                {"key":"workers","label":"Workers","type":"integer","default":2,"min":0,"step":4}
            ]
        }"#,
    )
}

#[test]
fn initialize_and_tools_list_are_well_formed() {
    let s = schema();
    let init = handle_request(&s, &json!({"jsonrpc":"2.0","id":1,"method":"initialize"})).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(init["result"]["serverInfo"]["name"], "configen");

    let tools = handle_request(&s, &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"schema_summary"));
    assert!(names.contains(&"validate_values"));
    assert!(names.contains(&"get_values"));
}

#[test]
fn schema_summary_redacts_secret_default() {
    let s = schema();
    let resp = handle_request(
        &s,
        &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{
            "name":"schema_summary","arguments":{}
        }}),
    )
    .unwrap();
    let text = resp["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("\"key\": \"host\""));
    assert!(!text.contains("hunter2"), "secret default must be redacted");
}

#[test]
fn validate_values_reports_type_range_and_pattern() {
    let s = schema();
    let resp = handle_request(
        &s,
        &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{
            "name":"validate_values","arguments":{"values":{
                "host":"BAD","token":"x","port":70000,"workers":3,"missing":1
            }}
        }}),
    )
    .unwrap();
    let text = resp["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("pattern_mismatch"));
    assert!(text.contains("out_of_range"));
    assert!(text.contains("step_mismatch"));
    assert!(text.contains("unknown_key"));
    assert!(text.contains("\"ok\": false"));
}

#[test]
fn notifications_get_no_response() {
    let s = schema();
    assert!(
        handle_request(
            &s,
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .is_none()
    );
}

#[test]
fn get_values_resolves_output_relative_to_schema_dir() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("out.json"), r#"{"host":"relative"}"#).unwrap();
    let s = parse_schema(
        r#"{
            "output":{"path":"out.json"},
            "configs":[{"key":"host","label":"Host","type":"string","default":"x"}]
        }"#,
    );
    let resp = configen::cli::mcp::handle_request_at(
        &s,
        Some(dir.path()),
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
            "name":"get_values","arguments":{}
        }}),
    )
    .unwrap();
    let text = resp["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("relative"));
}

/// `get_values` 把 key_value 展开成 `labels.a` 这样的子键,`validate_values`
/// 必须能验证同一形状,不能全报 unknown_key.
#[test]
fn validate_values_accepts_key_value_subkeys() {
    let s = parse_schema(
        r#"{"configs":[{"key":"labels","label":"Labels","type":"key_value","default":{}}]}"#,
    );
    let resp = handle_request(
        &s,
        &json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{
            "name":"validate_values","arguments":{"values":{"labels.a":"x"}}
        }}),
    )
    .unwrap();
    let text = resp["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("\"ok\": true"),
        "子键不应报 unknown_key: {text}"
    );

    let resp = handle_request(
        &s,
        &json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{
            "name":"validate_values","arguments":{"values":{"labels.a":1}}
        }}),
    )
    .unwrap();
    let text = resp["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("wrong_type"), "子键值必须是字符串: {text}");
}
