use configen::schema::parse_schema_with_warnings;

#[test]
fn child_overrides_fields_and_merges_configs_by_key() {
    let dir = tempfile::tempdir().expect("tempdir");
    let base = dir.path().join("base.json");
    std::fs::write(
        &base,
        r#"{
            "title":"Base",
            "configs":[
                {"key":"a","label":"A","type":"integer","default":1},
                {"key":"b","label":"B","type":"integer","default":2}
            ],
            "profiles":{"dev":{"values":{"a":1}}}
        }"#,
    )
    .unwrap();
    let child = dir.path().join("child.json");
    std::fs::write(
        &child,
        r#"{
            "extends":"base.json",
            "title":"Child",
            "configs":[
                {"key":"b","label":"B2","type":"integer","default":20},
                {"key":"c","label":"C","type":"string","default":"x"}
            ],
            "profiles":{"prod":{"values":{"c":"y"}}}
        }"#,
    )
    .unwrap();

    let raw = std::fs::read_to_string(&child).unwrap();
    let (schema, warnings) = parse_schema_with_warnings(&raw, Some(&child));
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(schema.title.as_deref(), Some("Child"));
    let keys: Vec<&str> = schema.configs.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, vec!["a", "b", "c"]);
    assert_eq!(schema.configs[1].label, "B2");
    assert!(schema.profiles.contains_key("dev"));
    assert!(schema.profiles.contains_key("prod"));
    assert!(schema.extends.is_none());
}

#[test]
fn missing_or_cyclic_base_is_a_parse_warning() {
    let dir = tempfile::tempdir().expect("tempdir");
    let missing = dir.path().join("missing.json");
    std::fs::write(&missing, r#"{"extends":"nope.json"}"#).unwrap();
    let raw = std::fs::read_to_string(&missing).unwrap();
    let (schema, warnings) = parse_schema_with_warnings(&raw, Some(&missing));
    assert_eq!(schema.title, configen::schema::default_schema().title);
    assert!(!warnings.is_empty());

    let a = dir.path().join("a.json");
    let b = dir.path().join("b.json");
    std::fs::write(&a, r#"{"extends":"b.json"}"#).unwrap();
    std::fs::write(&b, r#"{"extends":"a.json"}"#).unwrap();
    let raw = std::fs::read_to_string(&a).unwrap();
    let (_, warnings) = parse_schema_with_warnings(&raw, Some(&a));
    assert!(!warnings.is_empty(), "cycle must warn");
}

#[test]
fn extends_can_point_at_a_toml_base() {
    let dir = tempfile::tempdir().expect("tempdir");
    let base = dir.path().join("base.toml");
    std::fs::write(
        &base,
        "title = \"Base\"\n[[configs]]\nkey = \"a\"\nlabel = \"A\"\ntype = \"integer\"\ndefault = 1\n",
    )
    .unwrap();
    let child = dir.path().join("child.json");
    std::fs::write(
        &child,
        r#"{"extends":"base.toml","configs":[{"key":"b","label":"B","type":"string","default":"x"}]}"#,
    )
    .unwrap();
    let raw = std::fs::read_to_string(&child).unwrap();
    let (schema, warnings) = parse_schema_with_warnings(&raw, Some(&child));
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    let keys: Vec<&str> = schema.configs.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, vec!["a", "b"]);
}
