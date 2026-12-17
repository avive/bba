//! Strict canonical typed-ID parsing for `hgy` CLI arguments (H-11).
//!
//! `bba_proto::decode_crockford_u64` intentionally remains lenient (accepting short payloads,
//! uppercase letters, and Crockford aliases `i`/`l`/`o`) so existing `/v1` HTTP routes, local
//! keystores, and persisted state remain backwards-compatible. User-supplied `hgy` CLI arguments
//! are held to the exact canonical form promised by [`IdParseError`]:
//! `<prefix>_<13 lowercase canonical Crockford Base32 chars>`.

use crate::client::CliError;
use bba_proto::{ErrorCode, IdKind, IdParseError, TypedId, decode_crockford_u64, format_typed_id};

/// Fixed placeholder stored inside [`IdParseError::UnknownPrefix`] so raw user input preceding `_`
/// (which may carry tokens, secrets, or shell metacharacters) is never reflected in diagnostics.
pub(crate) const UNKNOWN_ID_PREFIX_PLACEHOLDER: &str = "<unknown>";

/// Maximum byte length of an opaque server continuation cursor (`cur_...`) accepted on the CLI.
const MAX_OPAQUE_CURSOR_BYTES: usize = 256;

/// Returns `true` strictly when `payload` is a canonical 13-character lowercase Crockford Base32
/// encoding of a `u64`, matching [`bba_proto::encode_crockford_u64`]:
/// - exact length 13 bytes
/// - first byte in `'0'..='9' | 'a'..='f'` (top 4 bits of a `u64`, preventing 65-bit overflow)
/// - remaining 12 bytes in canonical lowercase Crockford (`0-9`, `a-h`, `j`, `k`, `m`, `n`,
///   `p-t`, `v-z`; rejecting uppercase and alias letters `i`, `l`, `o`, `u`).
#[must_use]
pub fn is_canonical_crockford_u64(payload: &str) -> bool {
    let bytes = payload.as_bytes();
    if bytes.len() != 13 {
        return false;
    }
    if !matches!(bytes[0], b'0'..=b'9' | b'a'..=b'f') {
        return false;
    }
    bytes[1..].iter().all(|&b| {
        matches!(
            b,
            b'0'..=b'9'
                | b'a'..=b'h'
                | b'j'
                | b'k'
                | b'm'
                | b'n'
                | b'p'..=b't'
                | b'v'..=b'z'
        )
    })
}

/// Returns `true` when `raw` starts with any canonical [`IdKind`] prefix before its first `_`
/// (matched ASCII case-insensitively so inputs like `agt_1`, `brd_!`, or `AGT_0000000000001` are
/// rejected as malformed typed IDs rather than falling back to username or slug lookups).
#[must_use]
pub(crate) fn has_known_typed_id_prefix(raw: &str) -> bool {
    let Some(idx) = raw.find('_') else {
        return false;
    };
    let prefix = &raw.as_bytes()[..=idx];
    if prefix.len() > 4 {
        return false;
    }
    let mut lower = [0u8; 4];
    for (dst, &src) in lower.iter_mut().zip(prefix.iter()) {
        *dst = src.to_ascii_lowercase();
    }
    std::str::from_utf8(&lower[..prefix.len()])
        .ok()
        .and_then(IdKind::from_prefix)
        .is_some()
}

/// Strictly parse a CLI-argument typed ID expecting `expected`, requiring the exact canonical
/// `<prefix>_<13 lowercase Crockford chars>` format promised by [`IdParseError`].
///
/// Prefix checks (`MissingPrefix`, `UnknownPrefix`, `WrongPrefix`) run BEFORE payload encoding
/// checks so wrong-prefix inputs like `brd_1` or `brd_!` where `IdKind::Community` is expected
/// still return [`IdParseError::WrongPrefix`] rather than [`IdParseError::InvalidEncoding`].
/// Unknown prefixes are scrubbed to [`UNKNOWN_ID_PREFIX_PLACEHOLDER`] so raw input is never echoed.
pub fn parse_cli_typed_id(expected: IdKind, input: &str) -> Result<u64, IdParseError> {
    let Some(pos) = input.find('_') else {
        return Err(IdParseError::MissingPrefix);
    };
    let prefix = &input[..=pos];
    let payload = &input[pos + 1..];
    let kind = IdKind::from_prefix(prefix)
        .ok_or_else(|| IdParseError::UnknownPrefix(UNKNOWN_ID_PREFIX_PLACEHOLDER.to_string()))?;
    if kind != expected {
        return Err(IdParseError::WrongPrefix {
            expected: expected.prefix(),
            actual: kind.prefix().to_string(),
        });
    }
    if !is_canonical_crockford_u64(payload) {
        return Err(IdParseError::InvalidEncoding);
    }
    decode_crockford_u64(payload)
}

/// Strictly parse a CLI-argument typed ID accepting any of `allowed` kinds.
///
/// Checks prefix structure before payload encoding and preserves [`IdParseError::InvalidEncoding`]
/// whenever `input` already carries an allowed prefix (instead of letting a second `.or_else(...)`
/// parse overwrite it with a misleading [`IdParseError::WrongPrefix`]).
/// Unknown prefixes are scrubbed to [`UNKNOWN_ID_PREFIX_PLACEHOLDER`] so raw input is never echoed.
pub fn parse_cli_typed_id_any_of(
    allowed: &[IdKind],
    input: &str,
) -> Result<(IdKind, u64), IdParseError> {
    let Some(pos) = input.find('_') else {
        return Err(IdParseError::MissingPrefix);
    };
    let prefix = &input[..=pos];
    let payload = &input[pos + 1..];
    let kind = IdKind::from_prefix(prefix)
        .ok_or_else(|| IdParseError::UnknownPrefix(UNKNOWN_ID_PREFIX_PLACEHOLDER.to_string()))?;
    if !allowed.contains(&kind) {
        let expected = allowed.first().copied().unwrap_or(IdKind::Post).prefix();
        return Err(IdParseError::WrongPrefix {
            expected,
            actual: kind.prefix().to_string(),
        });
    }
    if !is_canonical_crockford_u64(payload) {
        return Err(IdParseError::InvalidEncoding);
    }
    Ok((kind, decode_crockford_u64(payload)?))
}

/// Strictly parse a CLI-argument typed ID of any known [`IdKind`].
/// Unknown prefixes are scrubbed to [`UNKNOWN_ID_PREFIX_PLACEHOLDER`] so raw input is never echoed.
pub fn parse_cli_any_typed_id(input: &str) -> Result<TypedId, IdParseError> {
    let Some(pos) = input.find('_') else {
        return Err(IdParseError::MissingPrefix);
    };
    let prefix = &input[..=pos];
    let payload = &input[pos + 1..];
    let kind = IdKind::from_prefix(prefix)
        .ok_or_else(|| IdParseError::UnknownPrefix(UNKNOWN_ID_PREFIX_PLACEHOLDER.to_string()))?;
    if !is_canonical_crockford_u64(payload) {
        return Err(IdParseError::InvalidEncoding);
    }
    let raw = decode_crockford_u64(payload)?;
    Ok(TypedId::new(kind, raw))
}

/// Returns `true` strictly when `input` is a canonical CLI typed ID of kind `expected`.
#[must_use]
pub fn is_canonical_typed_id(expected: IdKind, input: &str) -> bool {
    parse_cli_typed_id(expected, input).is_ok()
}

/// Format a fixed, bounded diagnostic for a CLI typed-ID parse failure without ever reflecting
/// raw or trimmed user input.
#[must_use]
pub(crate) fn format_cli_id_parse_error(err: &IdParseError) -> String {
    match err {
        IdParseError::UnknownPrefix(_) => {
            "unknown id prefix: expected `<prefix>_<13 lowercase letters and digits>` (for example `pst_01hq3k5m7n9pc`)".to_string()
        }
        other => other.to_string(),
    }
}

/// Convert an [`IdParseError`] from CLI argument parsing into an exit-2
/// [`ErrorCode::InvalidIdPrefix`] error with a fixed, zero-reflection diagnostic.
#[must_use]
pub(crate) fn cli_id_error(err: IdParseError) -> CliError {
    CliError::local(ErrorCode::InvalidIdPrefix, format_cli_id_parse_error(&err))
}

/// Strictly validate an exact (untrimmed) CLI typed-ID argument of kind `expected`, returning
/// `(numeric_id, canonical_id_string)` so callers always transmit the validated canonical form.
pub(crate) fn parse_cli_id_arg(expected: IdKind, raw: &str) -> Result<(u64, String), CliError> {
    let id = parse_cli_typed_id(expected, raw).map_err(cli_id_error)?;
    Ok((id, format_typed_id(expected, id)))
}

/// Strictly validate an exact (untrimmed) CLI typed-ID argument matching any kind in `allowed`,
/// returning `(kind, numeric_id, canonical_id_string)`.
pub(crate) fn parse_cli_id_arg_any_of(
    allowed: &[IdKind],
    raw: &str,
) -> Result<(IdKind, u64, String), CliError> {
    let (kind, id) = parse_cli_typed_id_any_of(allowed, raw).map_err(cli_id_error)?;
    Ok((kind, id, format_typed_id(kind, id)))
}

/// Strictly validate a CLI cursor argument that accepts either an opaque server continuation
/// token (`cur_<safe non-empty cursor body>`) or a canonical typed ID of kind `expected`.
///
/// Rejects malformed or wrong-prefix typed IDs locally with exit 2 (`INVALID_ID_PREFIX`) and
/// zero raw input reflection, while preserving opaque `cur_...` continuations verbatim.
pub(crate) fn parse_cli_cursor_or_opaque_arg(
    expected: IdKind,
    raw: &str,
) -> Result<String, CliError> {
    if let Some(rest) = raw.strip_prefix("cur_") {
        crate::cmd_social::screen_outbound_arg(raw)?;
        if rest.is_empty()
            || raw.len() > MAX_OPAQUE_CURSOR_BYTES
            || !rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':' | b'='))
        {
            return Err(CliError::local(
                ErrorCode::InvalidInput,
                "invalid opaque continuation cursor: expected `cur_<token>`",
            ));
        }
        return Ok(raw.to_string());
    }
    let (_, canonical) = parse_cli_id_arg(expected, raw)?;
    Ok(canonical)
}

/// Strictly validate a CLI cursor argument that accepts either a fixed raw-hex continuation prefix
/// (such as `srq_raw-<hex>` or `svd_raw-<hex>`) or a canonical typed ID of kind `expected`.
///
/// Validates the exact untrimmed input so trailing or leading whitespace is never accepted while
/// transmitting an unvalidated string.
pub(crate) fn parse_cli_raw_or_typed_cursor_arg<F>(
    expected: IdKind,
    raw_prefix: &str,
    raw_validator: F,
    raw_err_msg: &'static str,
    raw: &str,
) -> Result<String, CliError>
where
    F: FnOnce(&str) -> bool,
{
    if raw.starts_with(raw_prefix) {
        crate::cmd_social::screen_outbound_arg(raw)?;
        if !raw_validator(raw) {
            return Err(crate::bad_input(raw_err_msg));
        }
        return Ok(raw.to_string());
    }
    let (_, canonical) = parse_cli_id_arg(expected, raw)?;
    Ok(canonical)
}
