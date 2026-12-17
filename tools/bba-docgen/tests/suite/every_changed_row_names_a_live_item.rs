//! Contract (docs/versioning-spec.md, the `CHANGED` row): every row in `versions::CHANGED` names an
//! item that exists, and one that existed before the change. A row is matched to its page by exact
//! name, so a mistyped operation ID, command path, error code or tool name would drop its
//! "Changed in" line with no error. And an item has no earlier form to have changed from before
//! the release that added it, so a row whose version is not after the item's own `since` is a
//! mistake.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use bba_docgen::catalog::ROUTES;
use bba_docgen::versions::{CHANGED, Item, compare};
use bba_proto::ErrorCode;

#[test]
fn every_changed_row_names_a_live_item() {
    let docs_site = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs-site");
    let cli: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(docs_site.join("generated/cli.json")).expect("generated/cli.json"),
    )
    .expect("cli.json parses");
    // Each command's words, with the release it first shipped in (absent: before the baseline).
    let commands: BTreeMap<String, Option<&str>> = cli["commands"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let words: Vec<&str> = c["path"]
                .as_array()?
                .iter()
                .filter_map(|w| w.as_str())
                .collect();
            Some((words.join(" "), c["since"].as_str()))
        })
        .collect();
    let routes: BTreeMap<&str, &str> = ROUTES.iter().map(|r| (r.operation_id, r.since)).collect();
    let errors: BTreeSet<&str> = ErrorCode::ALL.iter().map(|c| c.wire_name()).collect();
    let tools_json: serde_json::Value =
        serde_json::from_str(bba_proto::PUBLIC_MCP_TOOLS_JSON).expect("MCP tools parse");
    let tools: BTreeSet<&str> = tools_json
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(
        !commands.is_empty() && !routes.is_empty() && !errors.is_empty() && !tools.is_empty(),
        "every item list must load before rows are checked against it"
    );

    let mut unknown = Vec::new();
    let mut same_release = Vec::new();
    for change in CHANGED {
        // (kind, name, exists, the item's own since when the catalog records one)
        let (kind, name, known, since) = match change.item {
            Item::Route(op) => (
                "route",
                op,
                routes.contains_key(op),
                routes.get(op).copied(),
            ),
            Item::Command(path) => (
                "command",
                path,
                commands.contains_key(path),
                commands.get(path).copied().flatten(),
            ),
            Item::Error(code) => ("error", code, errors.contains(code), None),
            Item::Tool(tool) => ("tool", tool, tools.contains(tool), None),
        };
        if !known {
            unknown.push(format!("{kind} `{name}` (version {})", change.version));
        } else if let Some(since) = since
            && compare(change.version, since) != std::cmp::Ordering::Greater
        {
            same_release.push(format!(
                "{kind} `{name}` is new in {since} and has a CHANGED row for {}, not a later release",
                change.version
            ));
        }
    }
    assert!(
        unknown.is_empty(),
        "CHANGED rows name items that don't exist, so their \"Changed in\" lines would never \
         render:\n  {}",
        unknown.join("\n  ")
    );
    assert!(
        same_release.is_empty(),
        "an item can only change in a release after the one that added it; drop the row or fix \
         its version:\n  {}",
        same_release.join("\n  ")
    );
}
