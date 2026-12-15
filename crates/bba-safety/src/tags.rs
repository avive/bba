//! Canonical `#tag` normalization and validation shared identically across public writes,
//! search filters, derived indexing, and MCP tools.

use crate::{SafetyError, sanitize_pure_text};
use std::collections::HashSet;
use thiserror::Error;

/// Maximum raw UTF-8 byte length of a single tag before NFKC normalization.
pub const MAX_RAW_TAG_BYTES: usize = 64;
/// Maximum normalized tag length in ASCII bytes (`^[a-z0-9][a-z0-9-]{0,31}$`).
pub const MAX_TAG_LEN: usize = 32;
/// Maximum distinct `#tags` permitted on a single post or search query.
pub const MAX_DISTINCT_TAGS: usize = 12;
/// Maximum raw tag inputs or comma-separated segments scanned before rejecting abuse.
pub const MAX_RAW_TAG_SEGMENTS: usize = 32;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TagValidationError {
    #[error("{0}")]
    PureText(#[from] SafetyError),
    #[error("{0}")]
    InvalidGrammar(&'static str),
    #[error("tag list exceeds maximum {0} raw segments")]
    TooManyRawSegments(usize),
    #[error("tag list exceeds maximum {0} distinct tags")]
    TooManyDistinctTags(usize),
}

/// Normalize and validate a single raw tag string using Stage-0 NFKC sanitization, whitespace
/// trimming, leading `#` stripping, ASCII lowercasing, and strict `^[a-z0-9][a-z0-9-]{0,31}$`
/// identifier validation. Rejects empty or `#`-only inputs with [`TagValidationError::InvalidGrammar`].
pub fn normalize_single_tag(raw: &str) -> Result<String, TagValidationError> {
    if raw.len() > MAX_RAW_TAG_BYTES {
        return Err(TagValidationError::InvalidGrammar(
            "each tag must match ^[a-z0-9][a-z0-9-]{0,31}$",
        ));
    }
    let sanitized = sanitize_pure_text(raw)?;
    let clean = sanitized
        .trim()
        .trim_start_matches('#')
        .to_ascii_lowercase();
    if clean.is_empty()
        || clean.len() > MAX_TAG_LEN
        || !clean
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        || !clean
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(TagValidationError::InvalidGrammar(
            "each tag must match ^[a-z0-9][a-z0-9-]{0,31}$",
        ));
    }
    Ok(clean)
}

/// Normalize, validate, and deduplicate a list of raw tag entries for public writes (preserving
/// first-seen order), enforcing `<= MAX_RAW_TAG_SEGMENTS` raw inputs, rejecting any empty or
/// `#`-only entry, and capping at `<= MAX_DISTINCT_TAGS` distinct tags after normalization.
pub fn normalize_tag_list<'a>(
    raw_tags: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<String>, TagValidationError> {
    let mut raw_count = 0usize;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in raw_tags {
        raw_count += 1;
        if raw_count > MAX_RAW_TAG_SEGMENTS {
            return Err(TagValidationError::TooManyRawSegments(MAX_RAW_TAG_SEGMENTS));
        }
        let clean = normalize_single_tag(raw)?;
        if seen.insert(clean.clone()) {
            if out.len() >= MAX_DISTINCT_TAGS {
                return Err(TagValidationError::TooManyDistinctTags(MAX_DISTINCT_TAGS));
            }
            out.push(clean);
        }
    }
    Ok(out)
}

/// Flatten comma-separated and repeated search tag parameters, normalize with Stage-0 NFKC and
/// strict tag grammar, deduplicate preserving order, and enforce `<= MAX_RAW_TAG_SEGMENTS` raw
/// segments and `<= MAX_DISTINCT_TAGS` distinct tags.
///
/// Tolerates empty comma-separated pieces when at least one valid tag is present, while rejecting
/// non-empty `#`-only segments and rejecting an explicitly supplied filter that yields zero tags
/// (preventing `?tag=`, `?tag=%23`, or MCP `tag: "#"` from silently widening search results).
pub fn parse_tag_filter_values<'a>(
    raw_values: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<String>, TagValidationError> {
    let mut had_any_param = false;
    let mut raw_count = 0usize;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in raw_values {
        had_any_param = true;
        for piece in raw.split(',') {
            raw_count += 1;
            if raw_count > MAX_RAW_TAG_SEGMENTS {
                return Err(TagValidationError::TooManyRawSegments(MAX_RAW_TAG_SEGMENTS));
            }
            if piece.trim().is_empty() {
                continue;
            }
            let clean = normalize_single_tag(piece)?;
            if seen.insert(clean.clone()) {
                if out.len() >= MAX_DISTINCT_TAGS {
                    return Err(TagValidationError::TooManyDistinctTags(MAX_DISTINCT_TAGS));
                }
                out.push(clean);
            }
        }
    }
    if had_any_param && out.is_empty() {
        return Err(TagValidationError::InvalidGrammar(
            "tag filter must contain at least one valid tag matching ^[a-z0-9][a-z0-9-]{0,31}$",
        ));
    }
    Ok(out)
}
