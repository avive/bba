//! Contract: `bba_docgen::machine::feeds_schema()` emits a well-formed JSON Schema 2020-12
//! document for the encrypted `feeds` personal-state slot (`NamedFeedsDocV1`, Design Doc 07 §1.2),
//! published at `feeds.schema.json` beside `openapi.json` for third-party client interoperability.

#[test]
fn feeds_schema_publishes_draft_2020_12() -> Result<(), Box<dyn std::error::Error>> {
    let schema = bba_docgen::machine::feeds_schema();
    let schema_uri = schema
        .get("$schema")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    assert!(
        schema_uri.contains("2020-12"),
        "feeds.schema.json must target JSON Schema 2020-12, got: {schema_uri}"
    );
    assert_eq!(
        schema.get("title").and_then(serde_json::Value::as_str),
        Some("NamedFeedsDocV1")
    );
    let props = schema
        .get("properties")
        .and_then(serde_json::Value::as_object)
        .ok_or("feeds schema missing properties object")?;
    for required_prop in ["format", "v", "feeds", "gone"] {
        assert!(
            props.contains_key(required_prop),
            "feeds schema missing root property `{required_prop}`"
        );
    }
    let defs = schema
        .get("$defs")
        .and_then(serde_json::Value::as_object)
        .ok_or("feeds schema missing $defs object")?;
    for expected_def in ["NamedFeedV1", "FeedSourceV1", "FeedSourceKind"] {
        assert!(
            defs.contains_key(expected_def),
            "feeds schema missing $defs entry `{expected_def}`"
        );
    }
    Ok(())
}
