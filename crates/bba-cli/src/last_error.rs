//! Local `0o600` last-error recorder (`last-error.json`) for `hgy feedback --last-error`
//! (`docs/design/09-feedback.md` §2).
//!
//! Security & durability invariants:
//! - Lives beside the active `--keystore` (`last-error.json` beside default `keystore.json`, or
//!   `<keystore-filename>.last-error.json` beside any non-default keystore filename so multiple
//!   profiles or test sandboxes sharing a directory never overwrite each other).
//! - Persists strictly `{ version, origin, code, hint, doc_url, recorded_at_ms }` (`<= 8 KiB`,
//!   `#[serde(deny_unknown_fields)]`): NEVER persists `err.body.message`, HTTP bodies, request
//!   payloads, argv, headers, or credentials.
//! - Written under an exclusive advisory file lock (`hooks_state::with_private_file_lock`) via
//!   `hooks_state::write_atomic_private_file` (`0o700` parent dir, `0o600` temp file, `sync_all`,
//!   atomic rename, symlink refusal) and read via `hooks_state::read_private_regular_file`.
//! - Recording is strictly best-effort and never alters stderr JSON or the failing command's exit
//!   code; reading for `--last-error` fails closed with exit `2` (`INVALID_INPUT`) on missing,
//!   foreign-origin, corrupt, symlinked, oversized, or group/world-writable files.

use crate::bad_input;
use crate::client::{CliError, validate_server_origin_url};
use crate::hooks_runtime::now_unix_ms;
use crate::hooks_state::{
    read_private_regular_file, with_private_file_lock, write_atomic_private_file,
};
use crate::mls_state::LocalFileWipeOutcome;
use bba_proto::ErrorCode;
use bba_proto::docs::error_doc_url;
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// On-disk schema version for `last-error.json`.
pub const LAST_ERROR_FILE_VERSION: u32 = 1;
/// Hard file-size ceiling when reading `last-error.json` (`8 KiB`).
pub const MAX_LAST_ERROR_FILE_BYTES: usize = 8 * 1024;
/// Maximum persisted UTF-8 byte length for the optional sanitized `hint` field.
pub const MAX_LAST_ERROR_HINT_BYTES: usize = 512;
/// Maximum UTF-8 byte length for `doc_url`.
pub const MAX_LAST_ERROR_DOC_URL_BYTES: usize = 512;

/// Markers indicating a CLI error hint may carry secret or sensitive operational material
/// (stripped to `None` before persisting `last-error.json`).
const SENSITIVE_HINT_MARKERS: &[&str] = &[
    "disclosure_salt_b64",
    "--salt",
    "payment_proof",
    "x-payment",
    "payment-signature",
    "passphrase",
    "bba_sess_",
    "grpinv_",
    "signup_token",
    "verification_code",
];

/// Strictly bounded, prose-free record of the last CLI error for one server origin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LastErrorRecord {
    pub version: u32,
    pub origin: String,
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    pub doc_url: String,
    pub recorded_at_ms: u64,
}

/// Resolve the `last-error.json` path beside `keystore_path` (`last-error.json` beside default
/// `keystore.json`, or `<keystore-filename>.last-error.json` beside any non-default keystore
/// filename).
#[must_use]
pub fn resolve_last_error_path(keystore_path: &Path) -> PathBuf {
    let parent = keystore_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    match keystore_path.file_name() {
        Some(name) if name != OsStr::new("keystore.json") => {
            let safe = name.to_string_lossy();
            parent.join(format!("{safe}.last-error.json"))
        }
        _ => parent.join("last-error.json"),
    }
}

fn is_known_error_code_wire(wire: &str) -> bool {
    ErrorCode::ALL.iter().any(|c| c.wire_name() == wire)
}

fn contains_line_break_or_tab(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c, '\r' | '\n' | '\t' | '\u{0085}' | '\u{2028}' | '\u{2029}'))
}

/// Validate an error `doc_url`: `https://` or loopback `http://`, `<= 512` bytes, no userinfo,
/// no query or fragment, no control/whitespace bytes, no path traversal, and clean of DLP secrets.
pub(crate) fn validate_doc_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_LAST_ERROR_DOC_URL_BYTES
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed.contains('\\')
    {
        return None;
    }
    let scheme_len = if trimmed.starts_with("https://") {
        8
    } else if trimmed.starts_with("http://") {
        7
    } else {
        return None;
    };
    let rest = &trimmed[scheme_len..];
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let origin = &trimmed[..scheme_len + authority.len()];
    if validate_server_origin_url(origin).is_err() {
        return None;
    }
    if !path.is_empty()
        && (!path.starts_with('/')
            || path.contains("..")
            || !path.bytes().all(|b| {
                b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~' | b'%')
            }))
    {
        return None;
    }
    if bba_safety::scan_outbound_dlp(trimmed).is_err() {
        return None;
    }
    Some(trimmed.to_string())
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn contains_sensitive_hint_marker(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    SENSITIVE_HINT_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
}

fn sanitize_hint_for_storage(raw_hint: &str, active_passphrase: Option<&str>) -> Option<String> {
    if contains_sensitive_hint_marker(raw_hint)
        || bba_safety::scan_outbound_dlp(raw_hint).is_err()
        || crate::cmd_feedback::scan_feedback_secrets(raw_hint, active_passphrase).is_err()
    {
        return None;
    }
    let clean = bba_safety::sanitize_pure_text(raw_hint).ok()?;
    let collapsed: String = clean
        .chars()
        .map(|c| {
            if matches!(c, '\r' | '\n' | '\t' | '\u{0085}' | '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bounded = truncate_utf8_bytes(trimmed, MAX_LAST_ERROR_HINT_BYTES).trim_end();
    if bounded.is_empty()
        || contains_sensitive_hint_marker(bounded)
        || bba_safety::scan_outbound_dlp(bounded).is_err()
        || crate::cmd_feedback::scan_feedback_secrets(bounded, active_passphrase).is_err()
    {
        return None;
    }
    Some(bounded.to_string())
}

/// Best-effort persistence of a terminal CLI error into `last-error.json` beside `keystore_path`.
/// Never records `err.body.message` and silently ignores filesystem, permission, or origin errors
/// so recording can never mask or alter the failing command's output or exit code.
pub fn record_last_error_best_effort(
    keystore_path: &Path,
    server_url: &str,
    err: &CliError,
    active_passphrase: Option<&str>,
) {
    let Ok(origin) = validate_server_origin_url(server_url) else {
        return;
    };
    let path = resolve_last_error_path(keystore_path);
    if let Ok(meta) = std::fs::symlink_metadata(&path)
        && (meta.file_type().is_symlink() || !meta.file_type().is_file())
    {
        return;
    }
    let doc_url = validate_doc_url(&err.body.doc_url)
        .unwrap_or_else(|| error_doc_url(err.body.code));
    let hint = err
        .body
        .hint
        .as_deref()
        .and_then(|h| sanitize_hint_for_storage(h, active_passphrase));
    let record = LastErrorRecord {
        version: LAST_ERROR_FILE_VERSION,
        origin,
        code: err.body.code.wire_name().to_string(),
        hint,
        doc_url,
        recorded_at_ms: now_unix_ms(),
    };
    let Ok(mut bytes) = serde_json::to_vec_pretty(&record) else {
        return;
    };
    bytes.push(b'\n');
    if bytes.len() > MAX_LAST_ERROR_FILE_BYTES {
        return;
    }
    let _ = with_private_file_lock(&path, || write_atomic_private_file(&path, &bytes));
}

fn missing_last_error_err() -> CliError {
    let mut err = bad_input("no recorded error found for `--last-error`");
    err.body.hint =
        Some("no recorded error found; omit --last-error or reproduce the error first".to_string());
    err
}

/// Load and structurally validate `last-error.json` for `canonical_origin`.
///
/// Fails closed with exit `2` (`INVALID_INPUT`) if the file is absent, symlinked, non-regular,
/// group/world-writable, oversized (`> 8 KiB`), malformed, or recorded for a different origin.
/// Deliberately preserves `hint` verbatim (after structural single-line pure-text bounds checks)
/// so `cmd_feedback`'s outbound DLP/secret scanner refuses a tampered secret `hint` with exit `4`
/// (`LOCAL_POLICY_BLOCKED`).
pub fn load_last_error_for_origin(
    keystore_path: &Path,
    canonical_origin: &str,
) -> Result<LastErrorRecord, CliError> {
    let path = resolve_last_error_path(keystore_path);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(missing_last_error_err());
        }
        Ok(m) if m.file_type().is_symlink() || !m.file_type().is_file() => {
            return Err(bad_input(format!(
                "refusing non-regular or symlinked last-error file `{}`",
                path.display()
            )));
        }
        Ok(_) => {}
        Err(e) => {
            return Err(bad_input(format!(
                "cannot inspect last-error file `{}`: {e}",
                path.display()
            )));
        }
    }

    let raw = with_private_file_lock(&path, || {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            match std::fs::symlink_metadata(&path) {
                Ok(m) if !m.file_type().is_symlink() && m.file_type().is_file() => {
                    let mode = m.permissions().mode() & 0o777;
                    if (mode & 0o077) != 0 {
                        return Err(format!(
                            "refusing group/world-accessible last-error file {} (mode {:04o}; expected 0600)",
                            path.display(),
                            mode
                        ));
                    }
                }
                _ => {}
            }
        }
        read_private_regular_file(&path, "last-error file", MAX_LAST_ERROR_FILE_BYTES)
    })
    .map_err(|e| bad_input(format!("cannot read last-error file: {e}")))?
    .ok_or_else(missing_last_error_err)?;

    let rec: LastErrorRecord = serde_json::from_slice(&raw)
        .map_err(|_| bad_input("last-error file is malformed or contains unknown fields"))?;
    if rec.version != LAST_ERROR_FILE_VERSION {
        return Err(bad_input(format!(
            "unsupported last-error file version `{}`",
            rec.version
        )));
    }
    if !is_known_error_code_wire(&rec.code) {
        return Err(bad_input("last-error file contains an unknown error code"));
    }
    let rec_origin = validate_server_origin_url(&rec.origin)
        .map_err(|_| bad_input("last-error file contains an invalid server origin"))?;
    if rec_origin != canonical_origin {
        return Err(bad_input(format!(
            "last recorded error belongs to `{rec_origin}`, not active server `{canonical_origin}`; omit `--last-error` or reproduce the error against `{canonical_origin}`"
        )));
    }
    if validate_doc_url(&rec.doc_url).is_none() {
        return Err(bad_input("last-error file contains an invalid `doc_url`"));
    }
    if let Some(ref hint) = rec.hint {
        if hint.len() > MAX_LAST_ERROR_HINT_BYTES || contains_line_break_or_tab(hint) {
            return Err(bad_input(
                "last-error file contains an invalid or overlong `hint`",
            ));
        }
        bba_safety::sanitize_pure_text(hint)?;
    }
    Ok(rec)
}

/// Remove `last-error.json` during `hgy account delete --wipe-local` strictly when its recorded
/// `origin` matches `canonical_origin`, leaving foreign-origin, corrupt, or non-regular files
/// untouched (`SkippedForeign`).
pub fn wipe_last_error_if_owned(
    keystore_path: &Path,
    canonical_origin: &str,
) -> Result<(PathBuf, LocalFileWipeOutcome), CliError> {
    let path = resolve_last_error_path(keystore_path);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok((path, LocalFileWipeOutcome::NotPresent));
        }
        Ok(m) if m.file_type().is_symlink() || !m.file_type().is_file() => {
            return Ok((path, LocalFileWipeOutcome::SkippedForeign));
        }
        Ok(_) => {}
        Err(e) => {
            return Err(CliError::local(
                ErrorCode::InternalError,
                format!("stat last-error file {}: {e}", path.display()),
            ));
        }
    }
    let outcome = with_private_file_lock(&path, || {
        let Some(raw) =
            read_private_regular_file(&path, "last-error file", MAX_LAST_ERROR_FILE_BYTES)?
        else {
            return Ok(LocalFileWipeOutcome::NotPresent);
        };
        let Ok(rec) = serde_json::from_slice::<LastErrorRecord>(&raw) else {
            return Ok(LocalFileWipeOutcome::SkippedForeign);
        };
        if rec.version != LAST_ERROR_FILE_VERSION || rec.origin != canonical_origin {
            return Ok(LocalFileWipeOutcome::SkippedForeign);
        }
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(LocalFileWipeOutcome::Removed),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok(LocalFileWipeOutcome::NotPresent)
            }
            Err(e) => Err(format!("remove last-error file {}: {e}", path.display())),
        }
    })
    .map_err(|e| CliError::local(ErrorCode::InternalError, e))?;
    Ok((path, outcome))
}
