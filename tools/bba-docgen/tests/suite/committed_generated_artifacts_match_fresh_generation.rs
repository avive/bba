//! Contract: the committed generated docs (endpoint, CLI, MCP and error pages, the reference
//! sidebar, `generated/openapi.json`, and the `mcp-tools.json`, `errors.json` and
//! `versions.json` machine files) equal a fresh render from the route catalog, the
//! committed CLI table, the MCP tool catalog, the `bba-proto` schemas and the error registry. Fails when a source changes without
//! `npm run generate` in `open/docs-site`.

use std::fs;
use std::path::PathBuf;

fn docs_site() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs-site")
}

#[test]
fn committed_generated_artifacts_match_fresh_generation() -> Result<(), Box<dyn std::error::Error>>
{
    let site = docs_site();
    let cli: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(site.join("generated/cli.json"))?)?;
    let tools: serde_json::Value = serde_json::from_str(bba_proto::PUBLIC_MCP_TOOLS_JSON)?;
    let overlays = bba_docgen::overlays::load_all(&site)?;
    let server_version = bba_docgen::resolve_server_version(None, &site)?;
    let hgy_version = cli["cli_version"]
        .as_str()
        .unwrap_or(bba_proto::versions::HGY_LATEST);
    let one_version = bba_docgen::versions::is_one_version(&server_version, hgy_version);
    let (pages, nav) = bba_docgen::render::render_all(&cli, &tools, &overlays, one_version);

    let mut stale = Vec::new();
    for page in &pages {
        let path = site.join("src/content/docs").join(&page.rel_path);
        if fs::read_to_string(&path).ok().as_deref() != Some(page.content.as_str()) {
            stale.push(page.rel_path.clone());
        }
    }
    let nav_on_disk: serde_json::Value = serde_json::from_str(&fs::read_to_string(
        site.join("generated/reference-nav.json"),
    )?)?;
    if nav_on_disk != nav {
        stale.push("generated/reference-nav.json".to_string());
    }
    let openapi_on_disk: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(site.join("generated/openapi.json"))?)?;
    if openapi_on_disk != bba_docgen::openapi::build(&cli, &server_version)? {
        stale.push("generated/openapi.json".to_string());
    }
    for (name, fresh) in [
        ("feeds.schema.json", bba_docgen::machine::feeds_schema()),
        ("mcp-tools.json", bba_docgen::machine::mcp_tools(&tools)),
        ("errors.json", bba_docgen::machine::errors()),
        (
            "versions.json",
            bba_docgen::machine::versions(&cli, &server_version),
        ),
    ] {
        let on_disk = fs::read_to_string(site.join("generated").join(name))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
        if on_disk.as_ref() != Some(&fresh) {
            stale.push(format!("generated/{name}"));
        }
    }
    assert!(
        stale.is_empty(),
        "generated docs are stale (run `npm run generate` in open/docs-site): {stale:?}"
    );
    Ok(())
}
