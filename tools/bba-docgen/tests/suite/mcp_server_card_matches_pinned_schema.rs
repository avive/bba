//! Contract (docs/agent-docs-site-spec.md §2.0, §7, §9.5): both MCP server cards — the product
//! MCP's at `/mcp/server-card` and the docs MCP's at `/docs/mcp/server-card` — validate against
//! the pinned SEP-2127 schema in `open/docs-site/fixtures/mcp/server-card.schema.json`, for the
//! compiled production origins and for a foreign origin.

use std::path::PathBuf;

use serde_json::Value;

#[test]
fn mcp_server_card_matches_pinned_schema() -> Result<(), Box<dyn std::error::Error>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs-site/fixtures/mcp/server-card.schema.json");
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    let validator = jsonschema::validator_for(&schema)?;
    for (api, docs) in [
        ("https://hyperground.net", bba_proto::docs::DOCS_BASE_URL),
        ("https://example.com", "https://example.com/docs"),
        ("https://api.example.com", "https://docs.example.com"),
    ] {
        for card in [
            bba_proto::mcp_server_card("0.1.0", api, docs),
            bba_proto::docs_mcp_server_card("0.1.0", docs),
        ] {
            let errors: Vec<String> = validator
                .iter_errors(&card)
                .map(|e| format!("{} at {}", e, e.instance_path()))
                .collect();
            assert!(
                errors.is_empty(),
                "server card {} for {docs} is invalid: {errors:?}",
                card["name"]
            );
        }
    }
    Ok(())
}
