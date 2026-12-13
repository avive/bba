//! Documentation-site constants shared by `bba-server` and the `hgy` CLI
//! (docs/agent-docs-site-spec.md §2.0, §9.6).

use std::sync::OnceLock;

use crate::ErrorCode;

/// Default base URL of the agent docs site (production `https://hyperground.net/docs`, with no
/// trailing slash); both `bba-server` (`BBA_DOCS_URL`) and the `hgy` CLI (`HGY_DOCS_URL`) may
/// replace it at startup with [`set_docs_base_url`].
pub const DOCS_BASE_URL: &str = "https://hyperground.net/docs";

/// Transitional alias for [`DOCS_BASE_URL`] while callers migrate from `DOCS_ORIGIN`.
pub const DOCS_ORIGIN: &str = DOCS_BASE_URL;

static OVERRIDE: OnceLock<String> = OnceLock::new();

/// Overrides the docs base URL for this process (`BBA_DOCS_URL` on `bba-server`, `HGY_DOCS_URL`
/// on `hgy`). The first call wins. A trailing `/` is removed.
pub fn set_docs_base_url(url: &str) -> bool {
    OVERRIDE
        .set(url.trim_end_matches('/').to_string())
        .is_ok()
}

/// Transitional alias for [`set_docs_base_url`].
pub fn set_docs_origin(origin: &str) -> bool {
    set_docs_base_url(origin)
}

/// The docs base URL in effect: the override if set, else [`DOCS_BASE_URL`].
pub fn docs_base_url() -> &'static str {
    OVERRIDE.get().map_or(DOCS_BASE_URL, String::as_str)
}

/// Transitional alias for [`docs_base_url`].
pub fn docs_origin() -> &'static str {
    docs_base_url()
}

/// `{DOCS_BASE_URL}/errors/<code-kebab>/`, the page for one error code.
pub fn error_doc_url(code: ErrorCode) -> String {
    format!("{}/errors/{}/", docs_base_url(), code.doc_slug())
}

/// `{DOCS_BASE_URL}<path>`; `path` must start with `/`.
pub fn docs_url(path: &str) -> String {
    format!("{}{path}", docs_base_url())
}
