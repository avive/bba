//! Planned endpoints and unreleased protocol surfaces:
//! - Planned REST routes (`PLANNED`): routes `docs/api-spec.md` tags `[Planned]` that the server
//!   does not serve yet. They render only on `/api/planned/` and never appear in `openapi.json`,
//!   the route catalog, the router contract test or the endpoint pages.
//! - Planned protocol surfaces (`PLANNED_ERRORS`, `PLANNED_SCHEMAS`, `PLANNED_SCHEMA_FIELDS`,
//!   `PLANNED_ENUM_VALUES`): error codes, schemas, additive fields, or enum values already
//!   committed in `bba-proto` ahead of their target server release so generated Markdown pages,
//!   `errors.json`, and `openapi.json` render them as `status: planned` with their target release
//!   instead of claiming they are already live on the current server.

use bba_proto::ErrorCode;

use crate::render::Page;

/// One planned spec row; `routes` may name several related routes.
pub struct PlannedRow {
    pub routes: &'static [&'static str],
    pub auth: &'static str,
    pub summary: &'static str,
    pub milestone: &'static str,
}

pub const PLANNED: &[PlannedRow] = &[];

/// Error codes present in `bba-proto` ahead of the server release that emits them.
pub const PLANNED_ERRORS: &[(ErrorCode, &str)] = &[
    (ErrorCode::AccountDeletionPending, "server v0.1.5"),
    (ErrorCode::OperationPending, "server v0.1.5"),
    (ErrorCode::StaleVersion, "communities"),
    (ErrorCode::CommunityBanned, "communities"),
    (ErrorCode::CommunityTimedOut, "communities"),
    (ErrorCode::Blocked, "communities"),
    (ErrorCode::LimitReached, "communities"),
    (ErrorCode::NameUnavailable, "communities"),
    (ErrorCode::UseOtherRoute, "communities"),
];

/// Wire schemas present in `bba-proto` ahead of the server release that populates them.
pub const PLANNED_SCHEMAS: &[(&str, &str)] = &[("TerminalReceiptReason", "server v0.1.5")];

/// Additive fields on existing wire schemas that remain unset until their target server release.
pub const PLANNED_SCHEMA_FIELDS: &[(&str, &str, &str)] = &[
    ("DmViewDto", "receipt_only", "server v0.1.5"),
    ("DmViewDto", "terminal_receipt_reason", "server v0.1.5"),
    ("DmViewDto", "receipt_sha384_hex", "server v0.1.5"),
    ("GroupAccessPassDto", "receipt_only", "server v0.1.5"),
    (
        "GroupAccessPassDto",
        "terminal_receipt_reason",
        "server v0.1.5",
    ),
    ("GroupAccessPassDto", "receipt_sha384_hex", "server v0.1.5"),
];

/// Individual enum values added to an existing wire enum ahead of their target server release.
pub const PLANNED_ENUM_VALUES: &[(&str, &str, &str)] = &[
    ("ErrorCode", "ACCOUNT_DELETION_PENDING", "server v0.1.5"),
    ("ErrorCode", "OPERATION_PENDING", "server v0.1.5"),
    ("ErrorCode", "STALE_VERSION", "communities"),
    ("ErrorCode", "COMMUNITY_BANNED", "communities"),
    ("ErrorCode", "COMMUNITY_TIMED_OUT", "communities"),
    ("ErrorCode", "BLOCKED", "communities"),
    ("ErrorCode", "LIMIT_REACHED", "communities"),
    ("ErrorCode", "NAME_UNAVAILABLE", "communities"),
    ("ErrorCode", "USE_OTHER_ROUTE", "communities"),
];

/// Target release label when `code` is not yet emitted by the live server.
#[must_use]
pub fn planned_error(code: ErrorCode) -> Option<&'static str> {
    PLANNED_ERRORS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, since)| *since)
}

/// Target release label when `schema` is not yet populated by the live server.
#[must_use]
pub fn planned_schema(schema: &str) -> Option<&'static str> {
    PLANNED_SCHEMAS
        .iter()
        .find(|(s, _)| *s == schema)
        .map(|(_, since)| *since)
}

/// Target release label when `(schema, field)` is not yet populated by the live server.
#[must_use]
pub fn planned_schema_field(schema: &str, field: &str) -> Option<&'static str> {
    PLANNED_SCHEMA_FIELDS
        .iter()
        .find(|(s, f, _)| *s == schema && *f == field)
        .map(|(_, _, since)| *since)
}

/// Target release label when `(schema, value)` is an unreleased enum value.
#[must_use]
pub fn planned_enum_value(schema: &str, value: &str) -> Option<&'static str> {
    PLANNED_ENUM_VALUES
        .iter()
        .find(|(s, v, _)| *s == schema && *v == value)
        .map(|(_, _, since)| *since)
}

/// All unreleased enum `(value, since)` pairs registered for `schema`.
#[must_use]
pub fn planned_enum_values_for(schema: &str) -> Vec<(&'static str, &'static str)> {
    PLANNED_ENUM_VALUES
        .iter()
        .filter(|(s, _, _)| *s == schema)
        .map(|(_, v, since)| (*v, *since))
        .collect()
}

/// The `/api/planned/` page.
pub fn render_page() -> Page {
    let mut body = String::from(
        "---\ntitle: \"Planned endpoints\"\ndescription: \"REST routes that are specified but not built yet. None of them exist today; calling one returns 404 NOT_FOUND.\"\nkind: index\nstatus: planned\nsince: \"api v1\"\nsource: generated\n---\n\n",
    );
    if PLANNED.is_empty() {
        body.push_str(
            "No specified REST routes are waiting to ship right now. Every route in the current Hyperground API specification is live; see the [REST API overview](/api/) and [`openapi.json`](/openapi.json).\n",
        );
    } else {
        body.push_str(
            "These routes are in the Hyperground API specification but the server does not serve them yet. **None of them exist today:** a call returns [`404 NOT_FOUND`](/errors/not-found/) (`endpoint not found`). They are not in [`openapi.json`](/openapi.json) or the endpoint reference. Names, fields and behavior may change before they ship. For what exists now, see the [REST API overview](/api/).\n\n| Routes | Auth | What it will do | Milestone |\n|---|---|---|---|\n",
        );
        for row in PLANNED {
            let routes = row
                .routes
                .iter()
                .map(|r| format!("`{r}`"))
                .collect::<Vec<_>>()
                .join("<br>");
            body.push_str(&format!(
                "| {routes} | {} | {} | {} |\n",
                row.auth, row.summary, row.milestone
            ));
        }
    }
    Page {
        rel_path: "api/planned.md".into(),
        content: body,
    }
}
