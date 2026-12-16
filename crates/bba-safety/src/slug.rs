//! Shared canonical slug grammar and normalization for boards (`b/<slug>`) and communities
//! (`c/<slug>`).
//!
//! Both boards and communities share `^[a-z0-9][a-z0-9-]{1,39}$` (`2..=40` lowercase ASCII
//! characters). Callers pass [`SlugPrefix`] so board routes strip only a single leading `b/`
//! prefix and community routes strip only a single leading `c/` prefix.

use thiserror::Error;

/// Minimum canonical slug byte length (`2`).
pub const MIN_SLUG_LEN: usize = 2;
/// Maximum canonical slug byte length (`40`).
pub const MAX_SLUG_LEN: usize = 40;

/// Expected optional route prefix stripped during slug normalization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlugPrefix {
    /// Board slug (`b/<slug>`).
    Board,
    /// Community slug (`c/<slug>`).
    Community,
}

impl SlugPrefix {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Board => "b/",
            Self::Community => "c/",
        }
    }

    #[must_use]
    pub const fn noun(self) -> &'static str {
        match self {
            Self::Board => "board",
            Self::Community => "community",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SlugValidationError {
    #[error("{0} slug must match ^[a-z0-9][a-z0-9-]{{1,39}}$")]
    InvalidGrammar(&'static str),
}

/// Return `true` iff `slug` is already a canonical bare slug matching
/// `^[a-z0-9][a-z0-9-]{1,39}$` (no leading prefix, no whitespace, lowercase ASCII only).
#[must_use]
pub fn is_valid_slug(slug: &str) -> bool {
    let bytes = slug.as_bytes();
    (MIN_SLUG_LEN..=MAX_SLUG_LEN).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Trim surrounding whitespace, ASCII-lowercase, strip at most one leading expected prefix
/// (`b/` for boards, `c/` for communities), and validate `^[a-z0-9][a-z0-9-]{1,39}$`.
///
/// Never strips the other kind's prefix (e.g., passing `c/foo` with [`SlugPrefix::Board`] fails
/// validation because `/` is rejected).
pub fn normalize_slug(
    raw: &str,
    expected_prefix: SlugPrefix,
) -> Result<String, SlugValidationError> {
    let lowered = raw.trim().to_ascii_lowercase();
    let bare = lowered
        .strip_prefix(expected_prefix.as_str())
        .unwrap_or(&lowered);
    if !is_valid_slug(bare) {
        return Err(SlugValidationError::InvalidGrammar(expected_prefix.noun()));
    }
    Ok(bare.to_string())
}
