//! Documentation-site constants shared by `bba-server` and the `hgy` CLI
//! (docs/agent-docs-site-spec.md §9.6).

use std::sync::OnceLock;

use crate::ErrorCode;

/// Default origin of the agent docs site (production `https://docs.hyperground.net`); both
/// `bba-server` (`BBA_DOCS_ORIGIN`) and the `hgy` CLI (`HGY_DOCS_ORIGIN`) may replace it at
/// startup with [`set_docs_origin`].
pub const DOCS_ORIGIN: &str = "https://docs.hyperground.net";

static OVERRIDE: OnceLock<String> = OnceLock::new();

/// Overrides the docs origin for this process (`BBA_DOCS_ORIGIN` on `bba-server`, `HGY_DOCS_ORIGIN`
/// on `hgy`). The first call wins. A trailing `/` is removed.
pub fn set_docs_origin(origin: &str) -> bool {
    OVERRIDE
        .set(origin.trim_end_matches('/').to_string())
        .is_ok()
}

/// The docs origin in effect: the override if set, else [`DOCS_ORIGIN`].
pub fn docs_origin() -> &'static str {
    OVERRIDE.get().map_or(DOCS_ORIGIN, String::as_str)
}

/// `{DOCS_ORIGIN}/errors/<code-kebab>/`, the page for one error code.
pub fn error_doc_url(code: ErrorCode) -> String {
    format!("{}/errors/{}/", docs_origin(), code.doc_slug())
}

/// `{DOCS_ORIGIN}<path>`; `path` must start with `/`.
pub fn docs_url(path: &str) -> String {
    format!("{}{path}", docs_origin())
}
