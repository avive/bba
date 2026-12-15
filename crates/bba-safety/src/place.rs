//! Canonical structured place component sanitization and diacritic/hyphen-folding search key
//! normalization shared identically between `bba-server`, `bba-index`, and the `bba` CLI.

use crate::{SafetyError, sanitize_pure_text};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Pre-NFKC byte ceiling on a single structured place component (`region`, `city`, `neighborhood`).
pub const MAX_RAW_PLACE_BYTES: usize = 256;
/// Post-NFKC byte ceiling on a single structured place component (`region`, `city`, `neighborhood`).
pub const MAX_PLACE_BYTES: usize = 64;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PlaceValidationError {
    #[error("{field} exceeds maximum pre-normalization length ({len} > {max} bytes)")]
    TooLongRaw {
        field: &'static str,
        len: usize,
        max: usize,
    },
    #[error("{field} must be a single line without newline characters")]
    NewlineDisallowed { field: &'static str },
    #[error(transparent)]
    PureText(#[from] SafetyError),
    #[error("{field} exceeds maximum length ({len} > {max} bytes after normalization)")]
    TooLong {
        field: &'static str,
        len: usize,
        max: usize,
    },
}

fn contains_line_break(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c, '\n' | '\r' | '\u{0085}' | '\u{2028}' | '\u{2029}'))
}

/// Sanitize and validate a single structured place component (`region`, `city`, or `neighborhood`):
/// - Enforces pre-NFKC `<= 256` bytes.
/// - Rejects line breaks (`\n`, `\r`, `\u{0085}`, `\u{2028}`, `\u{2029}`) on the raw input before
///   Stage-0 control stripping.
/// - Applies Stage-0 `sanitize_pure_text` (NFKC, deceptive-control strip, pure-text enforcement).
/// - Trims and collapses internal whitespace runs to single ASCII spaces.
/// - Returns `Ok(None)` for empty/whitespace-only inputs, or `Ok(Some(clean))` when `1..=64` bytes.
pub fn sanitize_place_component(
    raw: &str,
    field_name: &'static str,
) -> Result<Option<String>, PlaceValidationError> {
    if raw.len() > MAX_RAW_PLACE_BYTES {
        return Err(PlaceValidationError::TooLongRaw {
            field: field_name,
            len: raw.len(),
            max: MAX_RAW_PLACE_BYTES,
        });
    }
    if contains_line_break(raw) {
        return Err(PlaceValidationError::NewlineDisallowed { field: field_name });
    }
    let cleaned = sanitize_pure_text(raw)?;
    if contains_line_break(&cleaned) {
        return Err(PlaceValidationError::NewlineDisallowed { field: field_name });
    }
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return Ok(None);
    }
    if collapsed.len() > MAX_PLACE_BYTES {
        return Err(PlaceValidationError::TooLong {
            field: field_name,
            len: collapsed.len(),
            max: MAX_PLACE_BYTES,
        });
    }
    Ok(Some(collapsed))
}

/// Fold a place string into its canonical search/matching key:
/// 1. Unicode NFD decomposition with combining diacritical marks stripped, then NFKC.
/// 2. Unicode lowercase, replacing ASCII hyphens (`-`) with ASCII spaces, then trimming and
///    collapsing runs of whitespace into single ASCII spaces.
///
/// Used identically at index time, query time, and percolator time so case, diacritics, and
/// hyphenation differences (`"São Paulo"` vs `"sao paulo"`, `"New-York"` vs `"new york"`)
/// always match while preserving the author's display casing in stored records.
#[must_use]
pub fn normalize_place_key(raw: &str) -> String {
    let stripped: String = raw
        .nfd()
        .filter(|&ch| !is_combining_mark(ch))
        .nfkc()
        .collect();
    let folded: String = stripped
        .to_lowercase()
        .chars()
        .map(|ch| if ch == '-' { ' ' } else { ch })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}
