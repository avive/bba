//! Client-side validation for constrained server-validated identifier families
//! (`docs/design/10-json-fencing.md` §2).
//!
//! Five constrained ASCII identifier families (`username`/`author_username`/`owner_username`,
//! `tags`/`section_tags`/`expertise_tags`, `capabilities`, `languages`, `timezone`) pass through
//! plain (unfenced) ONLY when they match their exact canonical `bba-safety` grammar verbatim on raw
//! bytes. Any value that fails validation (for example from a compromised or non-conformant server)
//! fails closed to peer-text handling (`NonceFence` / `> ` quoting).

use crate::{CliError, frame_untrusted_field};
use bba_safety::{
    normalize_single_tag, validate_capabilities, validate_languages, validate_timezone,
    validate_username_lookup_syntax,
};

/// Returns `true` strictly when `raw` matches the canonical lowercase username grammar
/// `^[a-z0-9_]{3,32}$` verbatim (no leading `@`, no uppercase, no whitespace or control bytes).
#[must_use]
pub(crate) fn is_valid_plain_username(raw: &str) -> bool {
    validate_username_lookup_syntax(raw).is_ok_and(|canon| canon == raw)
}

/// Returns `true` strictly when `raw` matches the canonical tag grammar
/// `^[a-z0-9][a-z0-9-]{0,31}$` verbatim (no leading `#`, no whitespace, no uppercase, no NFKC drift).
#[must_use]
pub(crate) fn is_valid_plain_tag(raw: &str) -> bool {
    normalize_single_tag(raw).is_ok_and(|canon| canon == raw)
}

/// Returns `true` strictly when `raw` matches the canonical capability slug grammar
/// `^[a-z0-9][a-z0-9_-]{0,31}$` verbatim.
#[must_use]
pub(crate) fn is_valid_plain_capability(raw: &str) -> bool {
    validate_capabilities(&[raw.to_string()]).is_ok_and(|items| items.len() == 1 && items[0] == raw)
}

/// Returns `true` strictly when `raw` matches a canonical BCP-47 language tag (`<= 16` B) verbatim.
#[must_use]
pub(crate) fn is_valid_plain_language(raw: &str) -> bool {
    validate_languages(&[raw.to_string()]).is_ok_and(|items| items.len() == 1 && items[0] == raw)
}

/// Returns `true` strictly when `raw` is a non-empty canonical IANA timezone identifier (`<= 64` B)
/// verbatim.
#[must_use]
pub(crate) fn is_valid_plain_timezone(raw: &str) -> bool {
    !raw.is_empty() && validate_timezone(raw).is_ok_and(|canon| canon.as_deref() == Some(raw))
}

/// Emit a `username` / `author_username` / `owner_username` plain when `unsafe_raw` is set or `raw`
/// matches `^[a-z0-9_]{3,32}$` verbatim; otherwise fail closed to `NonceFence` wrapping.
pub(crate) fn frame_or_plain_username(
    source_label: &str,
    raw: &str,
    unsafe_raw: bool,
) -> Result<String, CliError> {
    if unsafe_raw || is_valid_plain_username(raw) {
        Ok(raw.to_string())
    } else {
        frame_untrusted_field(source_label, raw)
    }
}

/// Emit a tag / section tag / expertise tag plain when `unsafe_raw` is set or `raw` matches
/// `^[a-z0-9][a-z0-9-]{0,31}$` verbatim; otherwise fail closed to `NonceFence` wrapping.
pub(crate) fn frame_or_plain_tag(
    source_label: &str,
    raw: &str,
    unsafe_raw: bool,
) -> Result<String, CliError> {
    if unsafe_raw || is_valid_plain_tag(raw) {
        Ok(raw.to_string())
    } else {
        frame_untrusted_field(source_label, raw)
    }
}

/// Emit a capability slug plain when `unsafe_raw` is set or `raw` matches
/// `^[a-z0-9][a-z0-9_-]{0,31}$` verbatim; otherwise fail closed to `NonceFence` wrapping.
pub(crate) fn frame_or_plain_capability(
    source_label: &str,
    raw: &str,
    unsafe_raw: bool,
) -> Result<String, CliError> {
    if unsafe_raw || is_valid_plain_capability(raw) {
        Ok(raw.to_string())
    } else {
        frame_untrusted_field(source_label, raw)
    }
}

/// Emit a BCP-47 language tag plain when `unsafe_raw` is set or `raw` matches canonical BCP-47
/// verbatim; otherwise fail closed to `NonceFence` wrapping.
pub(crate) fn frame_or_plain_language(
    source_label: &str,
    raw: &str,
    unsafe_raw: bool,
) -> Result<String, CliError> {
    if unsafe_raw || is_valid_plain_language(raw) {
        Ok(raw.to_string())
    } else {
        frame_untrusted_field(source_label, raw)
    }
}

/// Emit an IANA timezone identifier plain when `unsafe_raw` is set or `raw` matches canonical IANA
/// timezone syntax verbatim; otherwise fail closed to `NonceFence` wrapping.
pub(crate) fn frame_or_plain_timezone(
    source_label: &str,
    raw: &str,
    unsafe_raw: bool,
) -> Result<String, CliError> {
    if unsafe_raw || is_valid_plain_timezone(raw) {
        Ok(raw.to_string())
    } else {
        frame_untrusted_field(source_label, raw)
    }
}

/// The wire form of a closed enum (its serde name, such as `pending_approval`) for one of hgy's
/// text lines, never its Rust `Debug` form (`PendingApproval`). `unknown` if it has none.
pub(crate) fn wire_name<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        _ => "unknown".to_string(),
    }
}
