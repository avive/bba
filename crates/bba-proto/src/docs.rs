//! Documentation-site constants shared by `bba-server` and the `bba` CLI
//! (docs/agent-docs-site-spec.md §9.6).

use std::sync::OnceLock;

use crate::ErrorCode;

/// Default origin of the agent docs site. This is a placeholder until the production domain is
/// chosen; the server may replace it at startup with [`set_docs_origin`] (`BBA_DOCS_ORIGIN`).
pub const DOCS_ORIGIN: &str = "https://docs.bba.example";

static OVERRIDE: OnceLock<String> = OnceLock::new();

/// Overrides the docs origin for this process (server staging deployments). The first call
/// wins; the CLI never calls it. A trailing `/` is removed.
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
