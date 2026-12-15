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

    let is_valid_mcp_tool_title = |name: &str, title: &str| -> bool {
        !title.trim().is_empty() && title.chars().count() <= 80 && title != name
    };
    // Multibyte UTF-8 boundary control: 80 scalar characters (160 UTF-8 bytes) passes;
    // 81 scalar characters (162 UTF-8 bytes) fails.
    assert!(is_valid_mcp_tool_title("sample_tool", &"é".repeat(80)));
    assert!(!is_valid_mcp_tool_title("sample_tool", &"é".repeat(81)));

    for (label, raw) in [
        ("PUBLIC_MCP_TOOLS_JSON", bba_proto::PUBLIC_MCP_TOOLS_JSON),
        ("DOCS_MCP_TOOLS_JSON", bba_proto::DOCS_MCP_TOOLS_JSON),
    ] {
        let tools: Vec<Value> =
            serde_json::from_str(raw).map_err(|e| format!("parse {label}: {e}"))?;
        for tool in &tools {
            let name = tool["name"].as_str().unwrap_or_default();
            let title = tool["title"].as_str().unwrap_or_default();
            if !is_valid_mcp_tool_title(name, title) {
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

    // Account deletion `/request` must document both `200` and `202` success responses with the
    // exact same `RequestAccountDeletionResponseDto` schema and `Cache-Control: no-store` header,
    // and `OPERATION_PENDING` must be published as live on `/request` and `/confirm` `409` responses.
    if let Some(del_req_responses) = paths
        .get("/v1/agents/me/delete/request")
        .and_then(|p| p.get("post"))
        .and_then(|op| op.get("responses"))
    {
        for status in ["200", "202"] {
            match del_req_responses.get(status) {
                Some(resp) => {
                    if resp
                        .pointer("/content/application~1json/schema/$ref")
                        .and_then(Value::as_str)
                        != Some("#/components/schemas/RequestAccountDeletionResponseDto")
                    {
                        problems.push(format!(
                            "POST /v1/agents/me/delete/request {status} response missing RequestAccountDeletionResponseDto schema ref"
                        ));
                    }
                    if resp.pointer("/headers/Cache-Control").is_none() {
                        problems.push(format!(
                            "POST /v1/agents/me/delete/request {status} response missing Cache-Control header"
                        ));
                    }
                }
                None => problems.push(format!(
                    "POST /v1/agents/me/delete/request missing explicit {status} response in OpenAPI"
                )),
            }
        }
    } else {
        problems.push("POST /v1/agents/me/delete/request missing from OpenAPI paths".into());
    }
    for del_path in [
        "/v1/agents/me/delete/request",
        "/v1/agents/me/delete/confirm",
    ] {
        let desc_409 = paths
            .get(del_path)
            .and_then(|p| p.get("post"))
            .and_then(|op| op.pointer("/responses/409/description"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if !desc_409.contains("OPERATION_PENDING") {
            problems.push(format!(
                "POST {del_path} 409 response missing OPERATION_PENDING (got: {desc_409:?})"
            ));
        }
    }
    if bba_docgen::planned::planned_error(bba_proto::ErrorCode::OperationPending).is_some() {
        problems.push("ErrorCode::OperationPending must not be marked planned".into());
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
        let Some(schema_val) = schemas.get(schema_name) else {
            problems.push(format!(
                "PLANNED_ENUM_VALUES schema {schema_name} does not exist in components.schemas"
            ));
            continue;
        };
        let allowed = bba_docgen::openapi::schema_allowed_enum_values(schema_val);
        if !allowed.contains(val) {
            problems.push(format!(
                "PLANNED_ENUM_VALUES entry {schema_name}::{val} is not a real allowed value in schema ({allowed:?})"
            ));
        }
        // Negative control: a wrong spelling must NOT appear in `allowed`.
        let bogus = format!("{val}_BOGUS_SPELLING");
        assert!(
            !allowed.contains(&bogus),
            "negative control failed: bogus enum value {bogus} unexpectedly matched {schema_name}"
        );
        let entry = schema_val
            .get("x-bba-planned-values")
            .and_then(|m| m.get(val));
        if entry.and_then(|e| e.get("status")).and_then(Value::as_str) != Some("planned")
            || entry.and_then(|e| e.get("since")).and_then(Value::as_str) != Some(since)
        {
            problems.push(format!(
                "planned enum value {schema_name}::{val} missing x-bba-planned-values planned/{since}"
            ));
        }
    }
    // Cross-check `ErrorCode` planned enum values bidirectionally against `PLANNED_ERRORS` via `wire_name()`.
    let planned_err_map: std::collections::BTreeMap<&str, &str> = bba_docgen::planned::PLANNED_ERRORS
        .iter()
        .map(|&(code, since)| (code.wire_name(), since))
        .collect();
    let planned_ec_enum_map: std::collections::BTreeMap<&str, &str> =
        bba_docgen::planned::PLANNED_ENUM_VALUES
            .iter()
            .filter(|&&(schema, _, _)| schema == "ErrorCode")
            .map(|&(_, val, since)| (val, since))
            .collect();
    if planned_err_map != planned_ec_enum_map {
        problems.push(format!(
            "PLANNED_ERRORS ({planned_err_map:?}) and PLANNED_ENUM_VALUES[ErrorCode] ({planned_ec_enum_map:?}) disagree"
        ));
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
    // whenever it is cross-linked from a live REST endpoint reference page, while stable CLI
    // cross-links render bare (and remain present).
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

    // Inspect rendered Markdown pages directly for planned `status`/`since` frontmatter and
    // per-field / per-enum-value planned markers, alongside stable neighboring controls.
    let find_page = |rel: &str| -> Result<&str, String> {
        rendered_pages
            .iter()
            .find(|p| p.rel_path == rel)
            .map(|p| p.content.as_str())
            .ok_or_else(|| format!("missing {rel} in render_all output"))
    };
    for &(schema_name, since) in bba_docgen::planned::PLANNED_SCHEMAS {
        let rel = format!(
            "api/schemas/{}.md",
            bba_docgen::schema_docs::schema_slug(schema_name)
        );
        let md = find_page(&rel)?;
        if !md.contains("\nstatus: planned\n") || !md.contains(&format!("\nsince: \"{since}\"\n")) {
            problems.push(format!(
                "{rel}: rendered frontmatter missing status: planned / since: \"{since}\""
            ));
        }
    }
    for &(code, since) in bba_docgen::planned::PLANNED_ERRORS {
        let rel = format!("errors/{}.md", code.doc_slug());
        let md = find_page(&rel)?;
        if !md.contains("\nstatus: planned\n") || !md.contains(&format!("\nsince: \"{since}\"\n")) {
            problems.push(format!(
                "{rel}: rendered frontmatter missing status: planned / since: \"{since}\""
            ));
        }
    }
    for &(schema_name, field_name, since) in bba_docgen::planned::PLANNED_SCHEMA_FIELDS {
        let rel = format!(
            "api/schemas/{}.md",
            bba_docgen::schema_docs::schema_slug(schema_name)
        );
        let md = find_page(&rel)?;
        let expected_line_prefix = format!("- `{field_name}` (");
        let expected_tag = format!(", planned · {since})");
        let matched = md
            .lines()
            .find(|l| l.starts_with(&expected_line_prefix));
        if matched.is_none_or(|l| !l.contains(&expected_tag)) {
            problems.push(format!(
                "{rel}: rendered field `{field_name}` missing `{expected_tag}` (found: {matched:?})"
            ));
        }
    }
    // Stable neighboring field controls on live DTOs carrying planned fields.
    for (schema_name, stable_field) in [("DmViewDto", "dm_id"), ("GroupAccessPassDto", "tx_hash")]
    {
        let rel = format!(
            "api/schemas/{}.md",
            bba_docgen::schema_docs::schema_slug(schema_name)
        );
        let md = find_page(&rel)?;
        let prefix = format!("- `{stable_field}` (");
        match md.lines().find(|l| l.starts_with(&prefix)) {
            Some(line) if !line.contains("planned ·") => {}
            other => problems.push(format!(
                "{rel}: stable neighboring field `{stable_field}` missing or unexpectedly tagged planned ({other:?})"
            )),
        }
    }
    for &(schema_name, val, since) in bba_docgen::planned::PLANNED_ENUM_VALUES {
        let rel = format!(
            "api/schemas/{}.md",
            bba_docgen::schema_docs::schema_slug(schema_name)
        );
        let md = find_page(&rel)?;
        let expected = format!("- `{val}` *(planned · {since})*");
        if !md.lines().any(|l| l.starts_with(&expected)) {
            problems.push(format!(
                "{rel}: rendered enum value missing `{expected}`"
            ));
        }
    }
    // Stable neighboring enum value control on `ErrorCode`.
    {
        let ec_md = find_page("api/schemas/error-code.md")?;
        match ec_md.lines().find(|l| l.starts_with("- `NOT_FOUND`")) {
            Some(line) if !line.contains("*(planned") => {}
            other => problems.push(format!(
                "api/schemas/error-code.md: stable neighboring enum value NOT_FOUND missing or unexpectedly tagged planned ({other:?})"
            )),
        }
    }

    let wh_page = find_page("api/inbox/get-webhook-signing-key.md")?;
    let expected_planned = "[`hgy account delete`](/cli/account/delete/) *(planned · hgy 0.1.4)*";
    if !wh_page.contains(expected_planned) {
        problems.push(format!(
            "api/inbox/get-webhook-signing-key.md missing planned CLI cross-link badge `{expected_planned}`"
        ));
    }
    let expected_stable = "[`hgy webhook verify-key`](/cli/webhook/verify-key/)";
    if !wh_page.contains(expected_stable) {
        problems.push(format!(
            "api/inbox/get-webhook-signing-key.md missing bare stable CLI cross-link `{expected_stable}`"
        ));
    }
    if wh_page.contains("[`hgy webhook verify-key`](/cli/webhook/verify-key/) *(planned") {
        problems.push(
            "api/inbox/get-webhook-signing-key.md must not tag stable CLI command as planned".into(),
        );
    }

    // `GET /v1/groups/{id}/mls/group-info` must advertise strictly `epoch` in query params and
    // optional `X-BBA-Invite-Token` in header params — never the retired `?invite_token=` query.
    let gi_params = doc
        .pointer("/paths/~1v1~1groups~1{id}~1mls~1group-info/get/parameters")
        .and_then(Value::as_array)
        .ok_or("missing parameters on GET /v1/groups/{id}/mls/group-info")?;
    let has_epoch_query = gi_params.iter().any(|p| {
        p.get("name").and_then(Value::as_str) == Some("epoch")
            && p.get("in").and_then(Value::as_str) == Some("query")
            && p.get("required").and_then(Value::as_bool) == Some(false)
    });
    if !has_epoch_query {
        problems.push(
            "GET /v1/groups/{id}/mls/group-info missing optional query parameter `epoch`".into(),
        );
    }
    let has_invite_token_query = gi_params
        .iter()
        .any(|p| p.get("name").and_then(Value::as_str) == Some("invite_token"));
    if has_invite_token_query {
        problems.push(
            "GET /v1/groups/{id}/mls/group-info must not advertise retired `invite_token` query parameter"
                .into(),
        );
    }
    let has_invite_header = gi_params.iter().any(|p| {
        p.get("name").and_then(Value::as_str) == Some("X-BBA-Invite-Token")
            && p.get("in").and_then(Value::as_str) == Some("header")
            && p.get("required").and_then(Value::as_bool) == Some(false)
    });
    if !has_invite_header {
        problems.push(
            "GET /v1/groups/{id}/mls/group-info missing optional header parameter `X-BBA-Invite-Token`"
                .into(),
        );
    }
    let gi_page = find_page("api/groups/get-group-info.md")?;
    if gi_page.contains("- `invite_token`") {
        problems.push(
            "api/groups/get-group-info.md must not list retired `invite_token` query parameter"
                .into(),
        );
    }
    if !gi_page.contains("- `epoch`") || !gi_page.contains("- `X-BBA-Invite-Token` (optional)") {
        problems.push(
            "api/groups/get-group-info.md must list `epoch` query param and optional `X-BBA-Invite-Token` header"
                .into(),
        );
    }

    assert!(
        problems.is_empty(),
        "OpenAPI problems:\n  {}",
        problems.join("\n  ")
    );
    Ok(())
}
