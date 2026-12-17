//! Strict canonical typed-ID parsing for `hgy` CLI arguments (H-11).
//!
//! `bba_proto::decode_crockford_u64` intentionally remains lenient (accepting short payloads,
//! uppercase letters, and Crockford aliases `i`/`l`/`o`) so existing `/v1` HTTP routes, local
//! keystores, and persisted state remain backwards-compatible. User-supplied `hgy` CLI arguments
//! are held to the exact canonical form promised by [`IdParseError`]:
//! `<prefix>_<13 lowercase canonical Crockford Base32 chars>`.

use bba_proto::{IdKind, IdParseError, TypedId, decode_crockford_u64};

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

/// Strictly parse a CLI-argument typed ID expecting `expected`, requiring the exact canonical
/// `<prefix>_<13 lowercase Crockford chars>` format promised by [`IdParseError`].
///
/// Prefix checks (`MissingPrefix`, `UnknownPrefix`, `WrongPrefix`) run BEFORE payload encoding
/// checks so wrong-prefix inputs like `brd_1` where `IdKind::Community` is expected still return
/// [`IdParseError::WrongPrefix`] rather than [`IdParseError::InvalidEncoding`].
pub fn parse_cli_typed_id(expected: IdKind, input: &str) -> Result<u64, IdParseError> {
    let Some(pos) = input.find('_') else {
        return Err(IdParseError::MissingPrefix);
    };
    let prefix = &input[..=pos];
    let payload = &input[pos + 1..];
    let kind = IdKind::from_prefix(prefix)
        .ok_or_else(|| IdParseError::UnknownPrefix(prefix.to_string()))?;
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
        .ok_or_else(|| IdParseError::UnknownPrefix(prefix.to_string()))?;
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
pub fn parse_cli_any_typed_id(input: &str) -> Result<TypedId, IdParseError> {
    let Some(pos) = input.find('_') else {
        return Err(IdParseError::MissingPrefix);
    };
    let prefix = &input[..=pos];
    let payload = &input[pos + 1..];
    let kind = IdKind::from_prefix(prefix)
        .ok_or_else(|| IdParseError::UnknownPrefix(prefix.to_string()))?;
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
