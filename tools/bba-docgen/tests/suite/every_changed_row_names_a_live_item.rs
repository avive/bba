//! Contract (docs/versioning-spec.md, the `CHANGED` row): every row in `versions::CHANGED` names an
//! item that exists. A row is matched to its page by exact name, so a mistyped operation ID,
//! command path, error code or tool name would drop its "Changed in" line with no error.

use std::collections::BTreeSet;
use std::path::PathBuf;

use bba_docgen::catalog::ROUTES;
use bba_docgen::versions::{CHANGED, Item};
use bba_proto::ErrorCode;

#[test]
fn every_changed_row_names_a_live_item() {
    let docs_site = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs-site");
    let cli: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(docs_site.join("generated/cli.json")).expect("generated/cli.json"),
    )
    .expect("cli.json parses");
    let commands: BTreeSet<String> = cli["commands"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let words: Vec<&str> = c["path"]
                .as_array()?
                .iter()
                .filter_map(|w| w.as_str())
                .collect();
            Some(words.join(" "))
        })
        .collect();
    let routes: BTreeSet<&str> = ROUTES.iter().map(|r| r.operation_id).collect();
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
    for change in CHANGED {
        let (kind, name, known) = match change.item {
            Item::Route(op) => ("route", op, routes.contains(op)),
            Item::Command(path) => ("command", path, commands.contains(path)),
            Item::Error(code) => ("error", code, errors.contains(code)),
            Item::Tool(tool) => ("tool", tool, tools.contains(tool)),
        };
        if !known {
            unknown.push(format!("{kind} `{name}` (version {})", change.version));
        }
    }
    assert!(
        unknown.is_empty(),
        "CHANGED rows name items that don't exist, so their \"Changed in\" lines would never \
         render:\n  {}",
        unknown.join("\n  ")
    );
}
