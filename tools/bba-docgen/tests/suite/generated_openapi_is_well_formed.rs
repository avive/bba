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
    let mut refs = BTreeSet::new();
    collect_refs(&doc, &mut refs);
    for r in &refs {
        match r.strip_prefix("#/components/schemas/") {
            Some(name) if schemas.contains_key(name) => {}
            _ => problems.push(format!("unresolved $ref {r}")),
        }
    }

    let paths = doc["paths"].as_object().ok_or("paths missing")?;
    let mut operation_ids = BTreeSet::new();
    let mut operations = 0;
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

    assert!(
        problems.is_empty(),
        "OpenAPI problems:\n  {}",
        problems.join("\n  ")
    );
    Ok(())
}
