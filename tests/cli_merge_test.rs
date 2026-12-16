use configen::cli::merge::run_merge;

#[test]
fn merge_refuses_to_overwrite_schema() {
    let dir = tempfile::tempdir().expect("tempdir");
    let schema = dir.path().join("schema.json");
    std::fs::write(
        &schema,
        r#"{"configs":[{"key":"a","label":"A","type":"integer","default":0}]}"#,
    )
    .unwrap();
    let left = dir.path().join("left.json");
    let right = dir.path().join("right.json");
    std::fs::write(&left, r#"{"a":1}"#).unwrap();
    std::fs::write(&right, r#"{"a":2}"#).unwrap();
    let before = std::fs::read_to_string(&schema).unwrap();
    assert_eq!(
        run_merge(
            &schema,
            left.to_str().unwrap(),
            right.to_str().unwrap(),
            true,
            Some(&schema)
        ),
        2
    );
    assert_eq!(std::fs::read_to_string(&schema).unwrap(), before);
}

#[test]
fn prefer_mine_and_theirs_apply_per_field() {
    let dir = tempfile::tempdir().expect("tempdir");
    let schema = dir.path().join("schema.json");
    std::fs::write(
        &schema,
        r#"{"configs":[
            {"key":"a","label":"A","type":"integer","default":0},
            {"key":"b","label":"B","type":"integer","default":0},
            {"key":"untouched","label":"U","type":"string","default":"x"}
        ]}"#,
    )
    .unwrap();
    let left = dir.path().join("left.json");
    let right = dir.path().join("right.json");
    std::fs::write(&left, r#"{"a":1,"b":2,"untouched":"x","ignored":9}"#).unwrap();
    std::fs::write(&right, r#"{"a":9,"b":2,"untouched":"x"}"#).unwrap();

    let out_mine = dir.path().join("mine.json");
    assert_eq!(
        run_merge(
            &schema,
            left.to_str().unwrap(),
            right.to_str().unwrap(),
            true,
            Some(&out_mine)
        ),
        0
    );
    let mine: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out_mine).unwrap()).unwrap();
    assert_eq!(mine["a"], 1);
    assert_eq!(mine["b"], 2);
    assert!(mine.get("ignored").is_none());

    let out_theirs = dir.path().join("theirs.json");
    assert_eq!(
        run_merge(
            &schema,
            left.to_str().unwrap(),
            right.to_str().unwrap(),
            false,
            Some(&out_theirs)
        ),
        0
    );
    let theirs: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out_theirs).unwrap()).unwrap();
    assert_eq!(theirs["a"], 9);
}

#[test]
fn merge_rejects_value_that_does_not_match_schema_type() {
    let dir = tempfile::tempdir().expect("tempdir");
    let schema = dir.path().join("schema.json");
    std::fs::write(
        &schema,
        r#"{"configs":[{"key":"port","label":"P","type":"integer","default":0}]}"#,
    )
    .unwrap();
    let left = dir.path().join("left.json");
    let right = dir.path().join("right.json");
    std::fs::write(&left, r#"{"port":"not-a-number"}"#).unwrap();
    std::fs::write(&right, r#"{"port":1}"#).unwrap();
    let out = dir.path().join("merged.json");
    assert_eq!(
        run_merge(
            &schema,
            left.to_str().unwrap(),
            right.to_str().unwrap(),
            true,
            Some(&out)
        ),
        2
    );
    assert!(!out.exists(), "类型不符时不应写出半成品");
}

#[test]
fn merge_refuses_to_overwrite_input_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    let schema = dir.path().join("schema.json");
    std::fs::write(
        &schema,
        r#"{"configs":[{"key":"a","label":"A","type":"integer","default":0}]}"#,
    )
    .unwrap();
    let left = dir.path().join("left.json");
    let right = dir.path().join("right.json");
    std::fs::write(&left, r#"{"a":1}"#).unwrap();
    std::fs::write(&right, r#"{"a":2}"#).unwrap();

    for target in [&left, &right] {
        let before = std::fs::read_to_string(target).unwrap();
        assert_eq!(
            run_merge(
                &schema,
                left.to_str().unwrap(),
                right.to_str().unwrap(),
                true,
                Some(target)
            ),
            2,
            "--output 指向 {} 必须拒绝",
            target.display()
        );
        assert_eq!(std::fs::read_to_string(target).unwrap(), before);
    }
}

#[test]
fn key_value_item_merges_field_by_field() {
    let dir = tempfile::tempdir().expect("tempdir");
    let schema = dir.path().join("schema.json");
    std::fs::write(
        &schema,
        r#"{"configs":[{"key":"labels","label":"L","type":"key_value","default":{}}]}"#,
    )
    .unwrap();
    let left = dir.path().join("left.json");
    let right = dir.path().join("right.json");
    std::fs::write(&left, r#"{"labels":{"a":"mine","b":"same"}}"#).unwrap();
    std::fs::write(&right, r#"{"labels":{"a":"theirs","b":"same"}}"#).unwrap();
    let out = dir.path().join("merged.json");
    assert_eq!(
        run_merge(
            &schema,
            left.to_str().unwrap(),
            right.to_str().unwrap(),
            true,
            Some(&out)
        ),
        0
    );
    let merged: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(merged["labels"]["a"], "mine");
    assert_eq!(merged["labels"]["b"], "same");
}

#[test]
fn empty_key_value_object_is_not_dropped() {
    let dir = tempfile::tempdir().expect("tempdir");
    let schema = dir.path().join("schema.json");
    std::fs::write(
        &schema,
        r#"{"configs":[{"key":"labels","label":"L","type":"key_value","default":{}}]}"#,
    )
    .unwrap();
    let left = dir.path().join("left.json");
    let right = dir.path().join("right.json");
    std::fs::write(&left, r#"{"labels":{}}"#).unwrap();
    std::fs::write(&right, r#"{"labels":{}}"#).unwrap();
    let out = dir.path().join("merged.json");
    assert_eq!(
        run_merge(
            &schema,
            left.to_str().unwrap(),
            right.to_str().unwrap(),
            true,
            Some(&out)
        ),
        0
    );
    let merged: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(merged["labels"], serde_json::json!({}));
}

#[test]
fn both_stdin_inputs_are_rejected() {
    let dir = tempfile::tempdir().expect("tempdir");
    let schema = dir.path().join("schema.json");
    std::fs::write(&schema, r#"{"configs":[]}"#).unwrap();
    assert_eq!(run_merge(&schema, "-", "-", true, None), 2);
}

#[test]
fn toml_output_is_used_when_extension_is_toml() {
    let dir = tempfile::tempdir().expect("tempdir");
    let schema = dir.path().join("schema.json");
    std::fs::write(
        &schema,
        r#"{"configs":[{"key":"server.port","label":"P","type":"integer","default":0}]}"#,
    )
    .unwrap();
    let left = dir.path().join("left.json");
    let right = dir.path().join("right.json");
    std::fs::write(&left, r#"{"server":{"port":8080}}"#).unwrap();
    std::fs::write(&right, r#"{"server":{"port":443}}"#).unwrap();
    let out = dir.path().join("merged.toml");
    assert_eq!(
        run_merge(
            &schema,
            left.to_str().unwrap(),
            right.to_str().unwrap(),
            true,
            Some(&out)
        ),
        0
    );
    let parsed: toml::Value = toml::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(parsed["server"]["port"].as_integer(), Some(8080));
}
