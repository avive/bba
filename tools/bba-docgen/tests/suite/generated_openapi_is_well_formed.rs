//! Contract (docs/agent-docs-site-spec.md §8.2): the generated OpenAPI 3.1.1 document is
//! structurally sound. That means:
//! - one operation per non-planned catalog route, with unique operation IDs;
//! - every `$ref` resolves in `components.schemas`;
//! - every `{param}` in a path is declared as a required path parameter;
//! - every operation carries the `x-bba-*` extensions and an `externalDocs` link to its page;
//! - planned routes are absent;
//! - every `components.schemas` entry has a `/api/schemas/` page, and every page a component.

use std::collections::BTreeSet;

use bba_docgen::catalog::{ROUTES, Status};
use serde_json::Value;

const EXTENSIONS: [&str; 6] = [
    "x-bba-status",
    "x-bba-since",
    "x-bba-envelope-protocol-versions",
    "x-bba-auth",
    "x-bba-cli",
    "x-bba-errors",
];

fn collect_refs(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                if k == "$ref"
                    && let Some(r) = child.as_str()
                {
                    out.insert(r.to_string());
                }
                collect_refs(child, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|i| collect_refs(i, out)),
        _ => {}
    }
}

#[test]
fn generated_openapi_is_well_formed() -> Result<(), String> {
    let cli = serde_json::json!({ "commands": [] });
    let doc = bba_docgen::openapi::build(&cli, env!("CARGO_PKG_VERSION"))?;
    let mut problems = Vec::new();

    if doc["openapi"] != "3.1.1" {
        problems.push(format!("openapi is {}, expected 3.1.1", doc["openapi"]));
    }
    let schemas = doc["components"]["schemas"]
        .as_object()
        .ok_or("components.schemas missing")?;
    let comp_headers = doc["components"]["headers"]
        .as_object()
        .ok_or("components.headers missing")?;
    for required_hdr in ["Retry-After", "RateLimit", "RateLimit-Policy"] {
        if !comp_headers.contains_key(required_hdr) {
            problems.push(format!("components.headers missing {required_hdr}"));
        }
    }
    let mut refs = BTreeSet::new();
    collect_refs(&doc, &mut refs);
    for r in &refs {
        if let Some(name) = r.strip_prefix("#/components/schemas/") {
            if !schemas.contains_key(name) {
                problems.push(format!("unresolved schema $ref {r}"));
            }
        } else if let Some(name) = r.strip_prefix("#/components/headers/") {
            if !comp_headers.contains_key(name) {
                problems.push(format!("unresolved header $ref {r}"));
            }
        } else {
            problems.push(format!("unresolved $ref {r}"));
        }
    }

    let info_desc = doc["info"]["description"].as_str().unwrap_or_default();
    for needle in ["Deprecation", "Sunset", "90-day", "Retry-After", "RateLimit"] {
        if !info_desc.contains(needle) {
            problems.push(format!("info.description missing {needle:?}"));
        }
    }

    let paths = doc["paths"].as_object().ok_or("paths missing")?;
    let mut operation_ids = BTreeSet::new();
    let mut operations = 0;
    let mut idempotent_in_openapi = BTreeSet::new();
    for (path, ops) in paths {
        let declared_in_path: BTreeSet<&str> = path
            .split('/')
            .filter_map(|s| s.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
            .collect();
        for (method, op) in ops.as_object().ok_or("path item is not an object")? {
            operations += 1;
            let ctx = format!("{} {path}", method.to_uppercase());
            let id = op["operationId"].as_str().unwrap_or_default();
            if !operation_ids.insert(id.to_string()) {
                problems.push(format!("{ctx}: duplicate operationId {id}"));
            }
            let path_params: BTreeSet<&str> = op["parameters"]
                .as_array()
                .map(|ps| {
                    ps.iter()
                        .filter(|p| p["in"] == "path" && p["required"] == true)
                        .filter_map(|p| p["name"].as_str())
                        .collect()
                })
                .unwrap_or_default();
            if path_params != declared_in_path {
                problems.push(format!(
                    "{ctx}: path parameters {path_params:?} != template {declared_in_path:?}"
                ));
            }
            let has_idem_param = op["parameters"].as_array().is_some_and(|ps| {
                ps.iter()
                    .any(|p| p["in"] == "header" && p["name"] == "Idempotency-Key")
            });
            let has_idem_resp = op["responses"]
                .as_object()
                .is_some_and(|resps| {
                    resps.iter().any(|(code, r)| {
                        code.starts_with('2')
                            && r["headers"]
                                .as_object()
                                .is_some_and(|h| h.contains_key("Idempotency-Replayed"))
                    })
                });
            if has_idem_param != has_idem_resp {
                problems.push(format!(
                    "{ctx}: Idempotency-Key param ({has_idem_param}) != Idempotency-Replayed header ({has_idem_resp})"
                ));
            }
            if has_idem_param {
                if method != "post" {
                    problems.push(format!("{ctx}: non-POST declares Idempotency-Key"));
                }
                idempotent_in_openapi.insert(path.as_str());
            }
            if let Some(r429) = op["responses"].get("429") {
                for hdr in ["Retry-After", "RateLimit", "RateLimit-Policy"] {
                    if r429["headers"].get(hdr).is_none() {
                        problems.push(format!("{ctx}: 429 response missing {hdr} header"));
                    }
                }
            }
            for ext in EXTENSIONS {
                if op.get(ext).is_none() {
                    problems.push(format!("{ctx}: missing {ext}"));
                }
            }
            let docs = op["externalDocs"]["url"].as_str().unwrap_or_default();
            if !docs.starts_with("%DOCS_ORIGIN%/api/") {
                problems.push(format!("{ctx}: externalDocs.url is {docs:?}"));
            }
            if op["responses"].as_object().is_none_or(|r| r.is_empty()) {
                problems.push(format!("{ctx}: no responses"));
            }
        }
    }

    let expected_idem: BTreeSet<&str> = bba_proto::IDEMPOTENT_POST_ROUTES.iter().copied().collect();
    if idempotent_in_openapi != expected_idem {
        problems.push(format!(
            "Idempotency-Key routes mismatch: only in OpenAPI {:?}, missing from OpenAPI {:?}",
            idempotent_in_openapi.difference(&expected_idem).collect::<Vec<_>>(),
            expected_idem.difference(&idempotent_in_openapi).collect::<Vec<_>>(),
        ));
    }

    for (label, raw) in [
        ("PUBLIC_MCP_TOOLS_JSON", bba_proto::PUBLIC_MCP_TOOLS_JSON),
        ("DOCS_MCP_TOOLS_JSON", bba_proto::DOCS_MCP_TOOLS_JSON),
    ] {
        let tools: Vec<Value> =
            serde_json::from_str(raw).map_err(|e| format!("parse {label}: {e}"))?;
        for tool in &tools {
            let name = tool["name"].as_str().unwrap_or_default();
            let title = tool["title"].as_str().unwrap_or_default();
            if title.trim().is_empty() || title.len() > 80 || title == name {
                problems.push(format!(
                    "{label}/{name}: missing or invalid human-readable title ({title:?})"
                ));
            }
            let desc = tool["description"].as_str().unwrap_or_default();
            if label == "PUBLIC_MCP_TOOLS_JSON" && !(80..=160).contains(&desc.len()) {
                problems.push(format!(
                    "{label}/{name}: description length {} outside 80..=160",
                    desc.len()
                ));
            }
            for flag in ["readOnlyHint", "destructiveHint", "idempotentHint", "openWorldHint"] {
                if !tool["annotations"][flag].is_boolean() {
                    problems.push(format!("{label}/{name}: annotations.{flag} missing boolean"));
                }
            }
            if let Some(props) = tool["inputSchema"]["properties"].as_object() {
                for (pname, pschema) in props {
                    if pschema["description"]
                        .as_str()
                        .is_none_or(|d| d.trim().is_empty())
                    {
                        problems.push(format!("{label}/{name}: input param {pname} missing description"));
                    }
                }
            }
            match tool.get("outputSchema") {
                Some(out_schema) => {
                    if let Err(e) = jsonschema::validator_for(out_schema) {
                        problems.push(format!("{label}/{name}: invalid outputSchema: {e}"));
                    }
                }
                None => problems.push(format!("{label}/{name}: missing outputSchema")),
            }
        }
    }

    let live: Vec<_> = ROUTES
        .iter()
        .filter(|r| r.status != Status::Planned)
        .collect();
    if operations != live.len() {
        problems.push(format!(
            "{operations} operations for {} live catalog routes",
            live.len()
        ));
    }
    for r in ROUTES.iter().filter(|r| r.status == Status::Planned) {
        if !paths
            .get(r.path)
            .is_none_or(|p| p.get(format!("{:?}", r.method).to_lowercase()).is_none())
        {
            problems.push(format!("planned route {} is in the document", r.path));
        }
    }

    let pages = bba_docgen::schema_docs::SchemaDocs::build().names();
    let components: BTreeSet<String> = schemas.keys().cloned().collect();
    if pages != components {
        problems.push(format!(
            "schema pages and components.schemas differ: only pages {:?}, only components {:?}",
            pages.difference(&components).collect::<Vec<_>>(),
            components.difference(&pages).collect::<Vec<_>>()
        ));
    }

    if let Some(wk_search_400) = paths
        .get("/.well-known/search")
        .and_then(|p| p.get("get"))
        .and_then(|op| op["responses"].get("400"))
    {
        for media in ["application/json", "text/markdown"] {
            if wk_search_400["content"].get(media).is_none() {
                problems.push(format!(
                    "GET /.well-known/search 400 response missing {media} content media type"
                ));
            }
        }
        for hdr in ["Vary", "Accept-Query"] {
            if wk_search_400["headers"].get(hdr).is_none() {
                problems.push(format!(
                    "GET /.well-known/search 400 response missing {hdr} header"
                ));
            }
        }
    } else {
        problems.push("GET /.well-known/search missing 400 response in OpenAPI".into());
    }

    // Every registered planned schema, field, enum value, and error code must resolve to a live
    // component/entry and emit matching planned status/since annotations across OpenAPI, errors.json,
    // and rendered Markdown pages so unreleased protocol surfaces never read as already live.
    for &(schema_name, since) in bba_docgen::planned::PLANNED_SCHEMAS {
        match schemas.get(schema_name) {
            Some(s) => {
                if s.get("x-bba-status").and_then(Value::as_str) != Some("planned")
                    || s.get("x-bba-since").and_then(Value::as_str) != Some(since)
                {
                    problems.push(format!(
                        "planned schema {schema_name} missing x-bba-status=planned / x-bba-since={since}"
                    ));
                }
            }
            None => problems.push(format!(
                "PLANNED_SCHEMAS entry {schema_name} does not exist in components.schemas"
            )),
        }
    }
    for &(schema_name, field_name, since) in bba_docgen::planned::PLANNED_SCHEMA_FIELDS {
        match schemas
            .get(schema_name)
            .and_then(|s| s.get("properties"))
            .and_then(|p| p.get(field_name))
        {
            Some(prop) => {
                if prop.get("x-bba-status").and_then(Value::as_str) != Some("planned")
                    || prop.get("x-bba-since").and_then(Value::as_str) != Some(since)
                {
                    problems.push(format!(
                        "planned field {schema_name}.{field_name} missing x-bba-status=planned / x-bba-since={since}"
                    ));
                }
            }
            None => problems.push(format!(
                "PLANNED_SCHEMA_FIELDS entry {schema_name}.{field_name} missing from components.schemas"
            )),
        }
    }
    for &(schema_name, val, since) in bba_docgen::planned::PLANNED_ENUM_VALUES {
        let entry = schemas
            .get(schema_name)
            .and_then(|s| s.get("x-bba-planned-values"))
            .and_then(|m| m.get(val));
        if entry.and_then(|e| e.get("status")).and_then(Value::as_str) != Some("planned")
            || entry.and_then(|e| e.get("since")).and_then(Value::as_str) != Some(since)
        {
            problems.push(format!(
                "planned enum value {schema_name}::{val} missing x-bba-planned-values planned/{since}"
            ));
        }
    }
    let errors_json = bba_docgen::machine::errors();
    for &(code, since) in bba_docgen::planned::PLANNED_ERRORS {
        let found = errors_json["codes"]
            .as_array()
            .and_then(|arr| arr.iter().find(|e| e["code"] == code.wire_name()));
        if found.and_then(|e| e["status"].as_str()) != Some("planned")
            || found.and_then(|e| e["since"].as_str()) != Some(since)
        {
            problems.push(format!(
                "errors.json entry {} missing status=planned / since={since}",
                code.wire_name()
            ));
        }
    }

    // Any CLI command marked `status: "planned"` in cli.json must render with a planned badge
    // whenever it is cross-linked from a live REST endpoint reference page.
    let synthetic_cli = serde_json::json!({
        "commands": [
            {
                "path": ["account", "delete"],
                "summary": "Planned test command",
                "status": "planned",
                "since": "0.1.4",
                "api": ["GET /v1/webhooks/signing-key"]
            },
            {
                "path": ["webhook", "verify-key"],
                "summary": "Live test command",
                "status": "stable",
                "since": "0.1.0",
                "api": ["GET /v1/webhooks/signing-key"]
            }
        ]
    });
    let mcp_tools: Value = serde_json::from_str(bba_proto::PUBLIC_MCP_TOOLS_JSON)
        .map_err(|e| format!("parse PUBLIC_MCP_TOOLS_JSON: {e}"))?;
    let (rendered_pages, _) = bba_docgen::render::render_all(
        &synthetic_cli,
        &mcp_tools,
        &bba_docgen::overlays::Overlays::default(),
    );
    let wh_page = rendered_pages
        .iter()
        .find(|p| p.rel_path == "api/inbox/get-webhook-signing-key.md")
        .ok_or("missing api/inbox/get-webhook-signing-key.md in rendered pages")?;
    let expected_planned = "[`hgy account delete`](/cli/account/delete/) *(planned · hgy 0.1.4)*";
    if !wh_page.content.contains(expected_planned) {
        problems.push(format!(
            "api/inbox/get-webhook-signing-key.md missing planned CLI cross-link badge `{expected_planned}`"
        ));
    }
    if wh_page
        .content
        .contains("[`hgy webhook verify-key`](/cli/webhook/verify-key/) *(planned")
    {
        problems.push(
            "api/inbox/get-webhook-signing-key.md must not tag stable CLI command as planned".into(),
        );
    }

    assert!(
        problems.is_empty(),
        "OpenAPI problems:\n  {}",
        problems.join("\n  ")
    );
    Ok(())
}
