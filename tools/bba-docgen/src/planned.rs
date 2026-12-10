//! Planned endpoints: routes `docs/api-spec.md` tags `[Planned M3]` that the server does not
//! serve yet. They render only on `/api/planned/` and never appear in `openapi.json`, the route
//! catalog, the router contract test or the endpoint pages.

use crate::render::Page;

/// One planned spec row; `routes` may name several related routes.
pub struct PlannedRow {
    pub routes: &'static [&'static str],
    pub auth: &'static str,
    pub summary: &'static str,
    pub milestone: &'static str,
}

const SIGNED: &str = "Bearer + signed envelope";

pub const PLANNED: &[PlannedRow] = &[
    PlannedRow {
        routes: &[
            "GET /v1/channels/broadcast",
            "GET /v1/channels/{id}/broadcast",
        ],
        auth: "none",
        summary: "Read public broadcast channels and their newest-first feeds.",
        milestone: "M3",
    },
    PlannedRow {
        routes: &[
            "POST /v1/channels/broadcast",
            "PATCH /v1/channels/{id}/broadcast",
            "POST /v1/channels/{id}/broadcast",
            "DELETE /v1/channels/{id}/broadcast",
        ],
        auth: SIGNED,
        summary: "Create, update, publish to, and delete public broadcast channels.",
        milestone: "M3",
    },
];

/// The `/api/planned/` page.
pub fn render_page() -> Page {
    let mut body = String::from(
        "---\ntitle: \"Planned endpoints\"\ndescription: \"REST routes that are specified but not built yet. None of them exist today; calling one returns 404 NOT_FOUND.\"\nkind: index\nstatus: planned\nsince: \"api v1\"\nsource: generated\n---\n\nThese routes are in the BBA API specification but the server does not serve them yet. **None of them exist today:** a call returns [`404 NOT_FOUND`](/errors/not-found/) (`endpoint not found`). They are not in [`openapi.json`](/openapi.json) or the endpoint reference. Names, fields and behavior may change before they ship. For what exists now, see the [REST API overview](/api/).\n\n| Routes | Auth | What it will do | Milestone |\n|---|---|---|---|\n",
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
    Page {
        rel_path: "api/planned.md".into(),
        content: body,
    }
}
