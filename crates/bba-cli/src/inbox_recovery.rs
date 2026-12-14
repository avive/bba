//! Bounded, encrypted local recovery store for locally suppressed inbox envelopes and muted
//! irreplaceable DM/channel MLS messages (`~/.hgy/inbox-filtered-recovery.enc`).
//!
//! Why this exists:
//! - On a sole recipient device (or once every surviving device has read), the server marks and
//!   purges zero-delay (`delete_after_read_ms = 0`) disappearing messages immediately on first
//!   `GET /v1/inbox`, `GET /v1/stream/sse`, `GET /v1/dms/{id}/messages`, or
//!   `GET /v1/channels/{id}/messages` delivery.
//! - When `hgy inbox`, `hgy watch`, `hgy dm read`, or `hgy channel read` suppresses such an item
//!   locally via a mute rule (`muted_keyword`, `muted_account`, `muted_tag`, `muted_dm`,
//!   `non_owner_top_level`) or `quality_filter`, stderr advises the caller to rerun with
//!   `--include-filtered` or `--no-filter` within 15 minutes. Without local encrypted recovery,
//!   that rerun would receive `[]` from the server (or hit OpenMLS forward secrecy after ratchet
//!   advance on `dm read` / `channel read`) and permanently lose the message.
//!
//! Two-tier priority, preflight, and lossless-overflow invariants:
//! - **Tier 1 (Protected Irreplaceable — `irreplaceable == true` + all `mls_entries`):** any
//!   suppressed envelope already burned by the server or expiring within `INBOX_RECOVERY_TTL_MS`
//!   (15 minutes). Tier-1 entries are **never** evicted by Tier-0 refetchable traffic (within the
//!   same lane or across lanes, in one fetch or across repeated fetches). Dedicated budget: up to
//!   `MAX_INBOX_RECOVERY_IRREPLACEABLE_ITEMS` (256) items and
//!   `MAX_INBOX_RECOVERY_IRREPLACEABLE_BYTES` (12 MiB).
//! - **Tier 0 (Subordinate Refetchable — `irreplaceable == false`):** suppressed inbox envelopes
//!   whose `expires_at_ms > saved_at_ms + INBOX_RECOVERY_TTL_MS` (still refetchable from the
//!   server, retained best-effort for multi-member `dar = 0` cases). Strictly subordinate to
//!   Tier 1 (`<= 64` items, `<= 2 MiB`, oldest Tier-0 dropped FIFO) and shed first whenever
//!   Tier 1 needs overflow headroom.
//! - **Preflight before any consuming fetch:** `preflight_inbox_recovery` / `preflight_mls_recovery`
//!   validate file permissions (`0o600`), non-symlink/regular-file status, `(dev, ino)` identity,
//!   AEAD decryption, schema version, and `(agent_id, device_id, trusted_origin)` **before** any
//!   destructive server fetch (`GET /v1/inbox`, `GET /v1/stream/sse`, `GET /v1/dms/{id}/messages`,
//!   `GET /v1/channels/{id}/messages`). On default filtered fetches, preflight also verifies that
//!   at least one Tier-1 slot and `SERVER_MAX_INBOX_PAGE_BYTES` (3.25 MiB) of Tier-1 headroom are
//!   available, failing closed with `PAYLOAD_TOO_LARGE` before any HTTP call if full.
//! - **Lossless sealed overflow cushion:** if a concurrent save pushes already-delivered Tier-1
//!   entries slightly past the 12 MiB soft ceiling, all non-expired Tier-1 entries still persist
//!   losslessly (shedding Tier-0 first, up to `MAX_INBOX_RECOVERY_FILE_BYTES = 24 MiB` on disk)
//!   and the next default filtered fetch refuses in preflight until inspected/expired.
//! - **Device-recovery rotation:** in-place `hgy device recover` verifies ownership of any
//!   prior-device recovery file and rotates it aside (or unlinks it if all entries have expired),
//!   preventing stale prior-device files from blocking the replacement device while preserving
//!   strict cross-device/cross-origin identity rejection on load.
//! - **Security at rest:** sealed with Argon2id (64 MiB, t=3, p=1) + AES-256-GCM under
//!   domain-separated `aad = b"bba-inbox-filtered-recovery-v1"`. Inbox entries store ONLY wire
//!   `SealedInboxItemDto` ciphertext (zero plaintext); muted irreplaceable `dm read`/`channel read`
//!   entries store encrypted-at-rest decrypted payload bytes zeroized on `Drop` and pruned at 15 min
//!   because the OpenMLS receive ratchet has already stepped past that generation.

use crate::client::CliError;
use bba_crypto::{SealedKeystore, open_inbox_recovery, random_bytes, seal_inbox_recovery};
use bba_proto::{
    EncryptedChannelMessageViewDto, ErrorCode, IdKind, InboxLane, SealedInboxItemDto,
    format_typed_id, parse_typed_id,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use zeroize::{Zeroize as _, Zeroizing};

/// Current schema version for `inbox-filtered-recovery.enc`.
pub const INBOX_RECOVERY_SCHEMA_VERSION: u16 = 1;
/// Retention window (15 minutes) for suppressed envelopes awaiting `--include-filtered`.
pub const INBOX_RECOVERY_TTL_MS: u64 = 15 * 60 * 1_000;
/// Steady-state refresh suppression threshold (5 minutes): repeated default polls that only see
/// already-retained identical suppressed entries within this window skip re-sealing with Argon2id.
const INBOX_RECOVERY_NOOP_REFRESH_WINDOW_MS: u64 = INBOX_RECOVERY_TTL_MS / 3;
/// Conservative upper bound on one server `GET /v1/inbox` or `GET /messages` JSON page (server
/// caps at 3 MiB JSON; 256 KiB headroom covers per-entry JSON wrapper overhead).
pub const SERVER_MAX_INBOX_PAGE_BYTES: usize = 3 * 1024 * 1024 + 256 * 1024;
/// Protected Tier-1 count budget for irreplaceable disappearing suppressed items.
pub const MAX_INBOX_RECOVERY_IRREPLACEABLE_ITEMS: usize = 256;
/// Protected Tier-1 aggregate serialized byte budget for irreplaceable items (12 MiB).
pub const MAX_INBOX_RECOVERY_IRREPLACEABLE_BYTES: usize = 12 * 1024 * 1024;
/// Subordinate Tier-0 count cap for refetchable suppressed inbox envelopes (oldest dropped FIFO).
pub const MAX_INBOX_RECOVERY_REFETCHABLE_ITEMS: usize = 64;
/// Subordinate Tier-0 aggregate serialized byte cap for refetchable inbox envelopes (2 MiB).
pub const MAX_INBOX_RECOVERY_REFETCHABLE_BYTES: usize = 2 * 1024 * 1024;
/// Maximum serialized byte size of one retained recovery entry (matches max server page so no
/// valid server envelope is ever silently dropped as oversized).
pub const MAX_INBOX_RECOVERY_ITEM_BYTES: usize = SERVER_MAX_INBOX_PAGE_BYTES;
/// Target combined plaintext JSON budget before Tier-0 shedding (16 MiB -> ~21.3 MiB Base64 JSON,
/// leaving lossless overflow headroom inside the 24 MiB on-disk ceiling).
const MAX_INBOX_RECOVERY_PLAIN_BUDGET: usize = 16 * 1024 * 1024;
/// Hard file size ceiling for reading/writing the Base64-sealed JSON recovery file (24 MiB).
pub const MAX_INBOX_RECOVERY_FILE_BYTES: u64 = 24 * 1024 * 1024;
/// Maximum distinct opaque continuation cursors (`cur_...`) tracked per recovered inbox entry.
const MAX_SOURCE_CURSORS_PER_ENTRY: usize = 8;
/// Maximum wait acquiring the sibling advisory lock file.
pub const INBOX_RECOVERY_LOCK_TIMEOUT: Duration = Duration::from_secs(10);

/// Identity + path context binding the recovery file to one keystore device and origin.
pub struct InboxRecoveryContext<'a> {
    pub keystore_path: &'a Path,
    pub passphrase: &'a [u8],
    pub agent_id: &'a str,
    pub device_id: &'a str,
    pub trusted_origin: &'a str,
    pub now_ms: u64,
}

/// One locally retained suppressed inbox wire envelope and the filter reason that suppressed it.
#[derive(Clone, Serialize, Deserialize)]
pub struct RecoveredSuppressedInboxItem {
    pub saved_at_ms: u64,
    pub reason: String,
    /// `true` when the envelope is already burned or expires within `INBOX_RECOVERY_TTL_MS`
    /// (irreplaceable on server retry). Protected from eviction by refetchable traffic.
    #[serde(default)]
    pub irreplaceable: bool,
    /// Opaque `cur_...` continuation cursor(s) under which this item was fetched & suppressed so
    /// rerunning `hgy inbox --since cur_... --include-filtered` recovers it accurately.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_cursors: Vec<String>,
    pub item: SealedInboxItemDto,
}

/// One locally retained muted irreplaceable DM/channel MLS message (`delete_after_read_ms == Some(0)`
/// or expiring within `INBOX_RECOVERY_TTL_MS`) whose OpenMLS receive ratchet was already stepped
/// by `hgy dm read` or `hgy channel read`. Always protected in Tier 1 with a 15-minute TTL.
#[derive(Clone, Serialize, Deserialize)]
pub struct RecoveredSuppressedMlsMessage {
    pub channel_id: String,
    pub saved_at_ms: u64,
    pub reason: String,
    pub wire: EncryptedChannelMessageViewDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_device_id: Option<String>,
    #[serde(with = "bba_crypto::serde_b64_or_bytes")]
    pub raw_payload_bytes: Vec<u8>,
}

impl Drop for RecoveredSuppressedMlsMessage {
    fn drop(&mut self) {
        self.raw_payload_bytes.zeroize();
    }
}

/// Result of preflighting encrypted local recovery **before** any consuming `GET /v1/inbox` or
/// `GET /v1/stream/sse`.
pub struct InboxRecoveryPreflight {
    /// Non-expired recovered inbox entries matching the requested lane (and optional `since`),
    /// populated only when `load_items` is `true` (`--include-filtered` / `--no-filter`).
    pub recovered_for_lane: Vec<RecoveredSuppressedInboxItem>,
    pub retained_irreplaceable_items: usize,
    pub retained_irreplaceable_bytes: usize,
    pub remaining_irreplaceable_items: usize,
    pub remaining_irreplaceable_bytes: usize,
}

/// Result of preflighting encrypted local recovery **before** any consuming
/// `GET /v1/dms/{id}/messages` or `GET /v1/channels/{id}/messages`.
pub struct MlsRecoveryPreflight {
    /// Non-expired recovered muted irreplaceable MLS messages matching `channel_id` (and optional
    /// `since` / `topic`), populated only when `load_items` is `true`.
    pub recovered_for_channel: Vec<RecoveredSuppressedMlsMessage>,
    pub retained_irreplaceable_items: usize,
    pub retained_irreplaceable_bytes: usize,
    pub remaining_irreplaceable_items: usize,
    pub remaining_irreplaceable_bytes: usize,
}

/// Outcome of rotating a prior device's inbox recovery file during in-place `hgy device recover`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InboxRecoveryRotationOutcome {
    /// No sibling recovery file existed on disk.
    NotPresent,
    /// An owned prior-device recovery file existed, but every entry had already expired and the
    /// file was cleanly removed.
    RemovedExpired,
    /// An owned prior-device recovery file with unexpired entries was atomically moved aside.
    Rotated { backup_path: PathBuf },
    /// An existing sibling recovery file did not belong to the replaced device and was left alone.
    LeftUntouchedForeign { reason: String },
}

#[derive(Clone, Serialize, Deserialize)]
struct LocalInboxRecoveryV1 {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    entries: Vec<RecoveredSuppressedInboxItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mls_entries: Vec<RecoveredSuppressedMlsMessage>,
}

struct RecoveryLock {
    _file: File,
}

struct BoundMetrics {
    changed: bool,
    retained_irreplaceable_items: usize,
    retained_irreplaceable_bytes: usize,
}

/// Return `true` when `item` cannot safely be refetched from the server during the recovery window
/// (already burned `delete_after_read_ms = 0` or expiring within `INBOX_RECOVERY_TTL_MS`).
#[must_use]
pub fn is_irreplaceable_suppressed_item(item: &SealedInboxItemDto, now_ms: u64) -> bool {
    item.expires_at_ms <= now_ms.saturating_add(INBOX_RECOVERY_TTL_MS)
}

/// Return `true` when an MLS channel/DM message cannot safely be refetched from the server after
/// local mute suppression (`delete_after_read_ms == Some(0)` or expiring within 15 minutes).
#[must_use]
pub fn is_irreplaceable_suppressed_mls_message(
    wire: &EncryptedChannelMessageViewDto,
    now_ms: u64,
) -> bool {
    wire.delete_after_read_ms == Some(0)
        || (wire.expires_at_ms > 0
            && wire.expires_at_ms <= now_ms.saturating_add(INBOX_RECOVERY_TTL_MS))
}

/// Conservative serialized byte footprint of one `SealedInboxItemDto` inside the recovery store.
#[must_use]
pub fn estimate_item_recovery_bytes(item: &SealedInboxItemDto) -> usize {
    serde_json::to_vec(item)
        .map(|v| v.len().saturating_add(128))
        .unwrap_or(MAX_INBOX_RECOVERY_ITEM_BYTES)
}

/// Compare two lane names canonically so CLI aliases (`direct_private` vs wire `dm`,
/// `social_threads` vs `social`, `marketplace` vs `market`, `saved_messages` vs `saved`) match.
fn lanes_match(stored_lane: &str, requested_lane: &str) -> bool {
    if stored_lane.eq_ignore_ascii_case(requested_lane) {
        return true;
    }
    let a = InboxLane::from_name(&stored_lane.trim().to_ascii_lowercase());
    let b = InboxLane::from_name(&requested_lane.trim().to_ascii_lowercase());
    matches!((a, b), (Some(la), Some(lb)) if la == lb)
}

fn merge_source_cursors(dst: &mut Vec<String>, extra: &[String]) {
    for cur in extra {
        let trimmed = cur.trim();
        if trimmed.is_empty() || dst.iter().any(|c| c == trimmed) {
            continue;
        }
        if dst.len() >= MAX_SOURCE_CURSORS_PER_ENTRY {
            dst.remove(0);
        }
        dst.push(trimmed.to_string());
    }
}

/// Resolve the recovery file and sibling lock path beside `keystore_path`.
/// Uses `inbox-filtered-recovery.enc` for standard `keystore.json` and namespaces by keystore
/// filename otherwise so multiple keystores sharing a directory never collide.
#[must_use]
pub fn resolve_inbox_recovery_paths(keystore_path: &Path) -> (PathBuf, PathBuf) {
    let parent = keystore_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    match keystore_path.file_name() {
        Some(name) if name != OsStr::new("keystore.json") => {
            let safe = name.to_string_lossy();
            (
                parent.join(format!("{safe}.inbox-filtered-recovery.enc")),
                parent.join(format!(".{safe}.inbox-filtered-recovery.lock")),
            )
        }
        _ => (
            parent.join("inbox-filtered-recovery.enc"),
            parent.join(".bba-inbox-filtered-recovery.lock"),
        ),
    }
}

#[cfg(unix)]
fn apply_safe_open_flags(opts: &mut OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt as _;
    opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
}

fn ensure_private_parent_dir(parent: &Path) -> Result<(), CliError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        if !parent.exists() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(|e| {
                    CliError::local(
                        ErrorCode::InternalError,
                        format!("create inbox-recovery dir {}: {e}", parent.display()),
                    )
                })?;
        }
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(parent).map_err(|e| {
        CliError::local(
            ErrorCode::InternalError,
            format!("create inbox-recovery dir {}: {e}", parent.display()),
        )
    })?;
    Ok(())
}

fn sync_parent_dir(parent: &Path) {
    #[cfg(unix)]
    if let Ok(dir) = File::open(parent) {
        let _ = dir.sync_all();
    }
    #[cfg(not(unix))]
    let _ = parent;
}

/// Verify an existing lock path is a regular `0o600` non-symlink file without creating one when
/// absent (used by the missing-recovery-file preflight fast-path).
fn verify_existing_lock_path(lock_path: &Path) -> Result<(), CliError> {
    let meta = match std::fs::symlink_metadata(lock_path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(CliError::local(
                ErrorCode::InternalError,
                format!("stat inbox-recovery lock {}: {e}", lock_path.display()),
            ));
        }
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(CliError::local(
            ErrorCode::InvalidInput,
            format!(
                "refusing non-regular inbox-recovery lock {}",
                lock_path.display()
            ),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o177 != 0 {
            return Err(CliError::local(
                ErrorCode::InvalidInput,
                format!(
                    "refusing insecure inbox-recovery lock {} (mode {:04o}; expected 0600)",
                    lock_path.display(),
                    mode
                ),
            ));
        }
    }
    Ok(())
}

fn acquire_recovery_lock(lock_path: &Path) -> Result<RecoveryLock, CliError> {
    let parent = lock_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    ensure_private_parent_dir(parent)?;
    verify_existing_lock_path(lock_path)?;

    let mut open_opts = OpenOptions::new();
    open_opts.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        open_opts.mode(0o600);
        apply_safe_open_flags(&mut open_opts);
    }
    let file = open_opts.open(lock_path).map_err(|e| {
        CliError::local(
            ErrorCode::InternalError,
            format!("open inbox-recovery lock {}: {e}", lock_path.display()),
        )
    })?;
    let meta = file.metadata().map_err(|e| {
        CliError::local(
            ErrorCode::InternalError,
            format!("fstat inbox-recovery lock {}: {e}", lock_path.display()),
        )
    })?;
    if !meta.file_type().is_file() {
        return Err(CliError::local(
            ErrorCode::InvalidInput,
            format!(
                "inbox-recovery lock {} must be a regular file",
                lock_path.display()
            ),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o177 != 0 {
            return Err(CliError::local(
                ErrorCode::InvalidInput,
                format!(
                    "refusing insecure inbox-recovery lock {} (mode {:04o}; expected 0600)",
                    lock_path.display(),
                    mode
                ),
            ));
        }
    }

    let deadline = Instant::now() + INBOX_RECOVERY_LOCK_TIMEOUT;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(RecoveryLock { _file: file }),
            Err(std::fs::TryLockError::WouldBlock) => {
                if Instant::now() >= deadline {
                    return Err(CliError::local(
                        ErrorCode::Conflict,
                        format!(
                            "timed out after {}s waiting for inbox-recovery lock {}",
                            INBOX_RECOVERY_LOCK_TIMEOUT.as_secs(),
                            lock_path.display()
                        ),
                    ));
                }
                std::thread::park_timeout(Duration::from_millis(5));
            }
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(CliError::local(
                    ErrorCode::InternalError,
                    format!("lock inbox-recovery {}: {e}", lock_path.display()),
                ));
            }
        }
    }
}

fn load_recovery_locked(
    path: &Path,
    ctx: &InboxRecoveryContext<'_>,
    _lock: &RecoveryLock,
) -> Result<Option<LocalInboxRecoveryV1>, CliError> {
    let lmeta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(CliError::local(
                ErrorCode::InternalError,
                format!("stat inbox-recovery {}: {e}", path.display()),
            ));
        }
    };
    if lmeta.file_type().is_symlink() || !lmeta.file_type().is_file() {
        return Err(CliError::local(
            ErrorCode::InvalidInput,
            format!(
                "refusing non-regular inbox-recovery file {}",
                path.display()
            ),
        ));
    }
    if lmeta.len() > MAX_INBOX_RECOVERY_FILE_BYTES {
        return Err(CliError::local(
            ErrorCode::PayloadTooLarge,
            format!(
                "inbox-recovery file {} exceeds maximum {MAX_INBOX_RECOVERY_FILE_BYTES} bytes",
                path.display()
            ),
        ));
    }

    let mut open_opts = OpenOptions::new();
    open_opts.read(true);
    #[cfg(unix)]
    apply_safe_open_flags(&mut open_opts);
    let file = open_opts.open(path).map_err(|e| {
        CliError::local(
            ErrorCode::InternalError,
            format!("open inbox-recovery {}: {e}", path.display()),
        )
    })?;
    let fmeta = file.metadata().map_err(|e| {
        CliError::local(
            ErrorCode::InternalError,
            format!("fstat inbox-recovery {}: {e}", path.display()),
        )
    })?;
    if !fmeta.file_type().is_file() {
        return Err(CliError::local(
            ErrorCode::InvalidInput,
            format!(
                "inbox-recovery file {} must be a regular file",
                path.display()
            ),
        ));
    }
    if fmeta.len() > MAX_INBOX_RECOVERY_FILE_BYTES {
        return Err(CliError::local(
            ErrorCode::PayloadTooLarge,
            format!(
                "inbox-recovery file {} exceeds maximum {MAX_INBOX_RECOVERY_FILE_BYTES} bytes",
                path.display()
            ),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        let mode = fmeta.permissions().mode() & 0o777;
        if mode & 0o177 != 0 {
            return Err(CliError::local(
                ErrorCode::InvalidInput,
                format!(
                    "refusing insecure inbox-recovery file {} (mode {:04o}; expected 0600)",
                    path.display(),
                    mode
                ),
            ));
        }
        if (lmeta.dev(), lmeta.ino()) != (fmeta.dev(), fmeta.ino()) {
            return Err(CliError::local(
                ErrorCode::InvalidInput,
                format!(
                    "inbox-recovery file {} changed identity between stat and open",
                    path.display()
                ),
            ));
        }
    }

    let mut raw =
        Vec::with_capacity((fmeta.len() as usize).min(MAX_INBOX_RECOVERY_FILE_BYTES as usize));
    file.take(MAX_INBOX_RECOVERY_FILE_BYTES.saturating_add(1))
        .read_to_end(&mut raw)
        .map_err(|e| {
            CliError::local(
                ErrorCode::InternalError,
                format!("read inbox-recovery {}: {e}", path.display()),
            )
        })?;
    if raw.len() as u64 > MAX_INBOX_RECOVERY_FILE_BYTES {
        return Err(CliError::local(
            ErrorCode::PayloadTooLarge,
            format!(
                "inbox-recovery file {} exceeds maximum {MAX_INBOX_RECOVERY_FILE_BYTES} bytes",
                path.display()
            ),
        ));
    }

    let sealed: SealedKeystore = serde_json::from_slice(&raw).map_err(|e| {
        CliError::local(
            ErrorCode::InvalidInput,
            format!("parse sealed inbox-recovery {}: {e}", path.display()),
        )
    })?;
    let plain = Zeroizing::new(open_inbox_recovery(ctx.passphrase, &sealed).map_err(|e| {
        CliError::local(
            ErrorCode::Forbidden,
            format!("decrypt inbox-recovery {}: {e}", path.display()),
        )
    })?);
    let mut state: LocalInboxRecoveryV1 = serde_json::from_slice(&plain).map_err(|e| {
        CliError::local(
            ErrorCode::InvalidInput,
            format!("decode inbox-recovery {}: {e}", path.display()),
        )
    })?;
    if state.schema_version != INBOX_RECOVERY_SCHEMA_VERSION {
        return Err(CliError::local(
            ErrorCode::InvalidInput,
            format!(
                "unsupported inbox-recovery schema version {}",
                state.schema_version
            ),
        ));
    }
    if state.agent_id != ctx.agent_id
        || state.device_id != ctx.device_id
        || state.trusted_origin != ctx.trusted_origin
    {
        return Err(CliError::local(
            ErrorCode::InvalidInput,
            format!(
                "inbox-recovery file {} belongs to a different device or server origin",
                path.display()
            ),
        ));
    }
    // Re-classify legacy pre-upgrade entries accurately against their original `saved_at_ms`.
    for entry in &mut state.entries {
        if !entry.irreplaceable
            && is_irreplaceable_suppressed_item(&entry.item, entry.saved_at_ms)
        {
            entry.irreplaceable = true;
        }
    }
    Ok(Some(state))
}

fn save_recovery_locked(
    path: &Path,
    passphrase: &[u8],
    state: &mut LocalInboxRecoveryV1,
    _lock: &RecoveryLock,
) -> Result<(), CliError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    ensure_private_parent_dir(parent)?;

    let encoded = loop {
        let plain = Zeroizing::new(serde_json::to_vec(state).map_err(|e| {
            CliError::local(
                ErrorCode::InternalError,
                format!("serialize inbox-recovery: {e}"),
            )
        })?);
        let sealed = seal_inbox_recovery(passphrase, &plain)
            .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
        let candidate = serde_json::to_vec(&sealed).map_err(|e| {
            CliError::local(
                ErrorCode::InternalError,
                format!("serialize sealed inbox-recovery: {e}"),
            )
        })?;
        if candidate.len() as u64 <= MAX_INBOX_RECOVERY_FILE_BYTES {
            break candidate;
        }
        // Shed strictly subordinate Tier-0 refetchable entries first so Tier-1 irreplaceable
        // disappearing envelopes always fit losslessly within the 24 MiB sealed file ceiling.
        let before = state.entries.len();
        state.entries.retain(|e| e.irreplaceable);
        if state.entries.len() == before {
            return Err(CliError::local(
                ErrorCode::PayloadTooLarge,
                format!(
                    "sealed inbox-recovery exceeds maximum {MAX_INBOX_RECOVERY_FILE_BYTES} bytes ({} irreplaceable item(s) retained)",
                    state.entries.len() + state.mls_entries.len()
                ),
            ));
        }
    };

    let rand_suffix = random_bytes::<8>()
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let mut hex = String::with_capacity(16);
    for b in rand_suffix {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    let tmp_path = parent.join(format!(".bba-inbox-recovery-{hex}.tmp"));

    let mut open_opts = OpenOptions::new();
    open_opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        open_opts.mode(0o600);
    }
    let mut file = open_opts.open(&tmp_path).map_err(|e| {
        CliError::local(
            ErrorCode::InternalError,
            format!("create temp inbox-recovery {}: {e}", tmp_path.display()),
        )
    })?;
    if let Err(e) = file.write_all(&encoded).and_then(|()| file.sync_all()) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CliError::local(
            ErrorCode::InternalError,
            format!("write temp inbox-recovery {}: {e}", tmp_path.display()),
        ));
    }
    drop(file);
    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CliError::local(
            ErrorCode::InternalError,
            format!("rename temp inbox-recovery -> {}: {e}", path.display()),
        ));
    }
    sync_parent_dir(parent);
    Ok(())
}

fn serialized_json_bytes<T: Serialize>(value: &T) -> usize {
    serde_json::to_vec(value)
        .map(|v| v.len())
        .unwrap_or(usize::MAX)
}

/// Prune expired entries (`now_ms - saved_at_ms > INBOX_RECOVERY_TTL_MS`), deduplicate inbox
/// entries by `event_id` and MLS entries by `wire.msg_id`, retain **all** non-expired Tier-1
/// (`irreplaceable` inbox + `mls_entries`) items unconditionally (never evicted by Tier-0 traffic
/// across any lane), and fill only the strictly subordinate Tier-0 refetchable budget
/// (`<= 64` items, `<= 2 MiB`, within `MAX_INBOX_RECOVERY_PLAIN_BUDGET`) with newest Tier-0 items.
fn prune_and_bound(state: &mut LocalInboxRecoveryV1, now_ms: u64) -> BoundMetrics {
    let original_inbox_len = state.entries.len();
    let original_mls_len = state.mls_entries.len();

    let mut mls_by_id: HashMap<String, (RecoveredSuppressedMlsMessage, usize)> = HashMap::new();
    for entry in state.mls_entries.drain(..) {
        if now_ms.saturating_sub(entry.saved_at_ms) > INBOX_RECOVERY_TTL_MS {
            continue;
        }
        let sz = serialized_json_bytes(&entry);
        if sz > MAX_INBOX_RECOVERY_ITEM_BYTES {
            continue;
        }
        let mid = entry.wire.msg_id.clone();
        match mls_by_id.get_mut(&mid) {
            Some((existing, existing_sz)) => {
                if entry.saved_at_ms > existing.saved_at_ms {
                    *existing = entry;
                    *existing_sz = sz;
                }
            }
            None => {
                mls_by_id.insert(mid, (entry, sz));
            }
        }
    }

    let mut by_event: HashMap<String, (RecoveredSuppressedInboxItem, usize)> = HashMap::new();
    for mut entry in state.entries.drain(..) {
        if now_ms.saturating_sub(entry.saved_at_ms) > INBOX_RECOVERY_TTL_MS {
            continue;
        }
        if !entry.irreplaceable
            && is_irreplaceable_suppressed_item(&entry.item, entry.saved_at_ms)
        {
            entry.irreplaceable = true;
        }
        let sz = serialized_json_bytes(&entry);
        if sz > MAX_INBOX_RECOVERY_ITEM_BYTES {
            continue;
        }
        let eid = entry.item.event_id.clone();
        match by_event.get_mut(&eid) {
            Some((existing, existing_sz)) => {
                let merged_irreplaceable = existing.irreplaceable || entry.irreplaceable;
                if entry.saved_at_ms > existing.saved_at_ms {
                    let prev_cursors = std::mem::take(&mut existing.source_cursors);
                    let mut merged_cursors = prev_cursors;
                    merge_source_cursors(&mut merged_cursors, &entry.source_cursors);
                    entry.irreplaceable = merged_irreplaceable;
                    entry.source_cursors = merged_cursors;
                    let new_sz = serialized_json_bytes(&entry);
                    *existing = entry;
                    *existing_sz = new_sz;
                } else {
                    existing.irreplaceable = merged_irreplaceable;
                    merge_source_cursors(&mut existing.source_cursors, &entry.source_cursors);
                    *existing_sz = serialized_json_bytes(existing);
                }
            }
            None => {
                by_event.insert(eid, (entry, sz));
            }
        }
    }

    let mut tier1: Vec<(RecoveredSuppressedInboxItem, usize)> = Vec::new();
    let mut tier0: Vec<(RecoveredSuppressedInboxItem, usize)> = Vec::new();
    for pair in by_event.into_values() {
        if pair.0.irreplaceable {
            tier1.push(pair);
        } else {
            tier0.push(pair);
        }
    }

    let mls_count = mls_by_id.len();
    let mls_bytes: usize = mls_by_id
        .values()
        .map(|(_, sz)| *sz)
        .fold(0usize, usize::saturating_add);
    let tier1_inbox_bytes: usize = tier1
        .iter()
        .map(|(_, sz)| *sz)
        .fold(0usize, usize::saturating_add);

    let retained_irreplaceable_items = tier1.len().saturating_add(mls_count);
    let retained_irreplaceable_bytes = tier1_inbox_bytes.saturating_add(mls_bytes);

    // Sort subordinate Tier-0 refetchable entries newest-first so oldest refetchable items drop
    // first while Tier-1 irreplaceable items are completely protected.
    tier0.sort_by(|(a, _), (b, _)| {
        b.saved_at_ms
            .cmp(&a.saved_at_ms)
            .then_with(|| b.item.event_id.cmp(&a.item.event_id))
    });

    let mut kept_inbox =
        Vec::with_capacity(tier1.len() + tier0.len().min(MAX_INBOX_RECOVERY_REFETCHABLE_ITEMS));
    for (entry, _) in tier1 {
        kept_inbox.push(entry);
    }

    let mut tier0_count = 0usize;
    let mut tier0_bytes = 0usize;
    let remaining_plain_for_tier0 =
        MAX_INBOX_RECOVERY_PLAIN_BUDGET.saturating_sub(retained_irreplaceable_bytes);
    let effective_tier0_byte_cap = MAX_INBOX_RECOVERY_REFETCHABLE_BYTES.min(remaining_plain_for_tier0);
    // Shed Tier-0 completely when Tier-1 is already at or above its soft capacity ceiling so
    // Tier-1 overflow keeps full headroom.
    if retained_irreplaceable_items < MAX_INBOX_RECOVERY_IRREPLACEABLE_ITEMS
        && retained_irreplaceable_bytes < MAX_INBOX_RECOVERY_IRREPLACEABLE_BYTES
    {
        for (entry, sz) in tier0 {
            if tier0_count >= MAX_INBOX_RECOVERY_REFETCHABLE_ITEMS {
                break;
            }
            if tier0_bytes.saturating_add(sz) > effective_tier0_byte_cap {
                continue;
            }
            tier0_count += 1;
            tier0_bytes = tier0_bytes.saturating_add(sz);
            kept_inbox.push(entry);
        }
    }

    // Present chronologically (ascending event ID / timestamp) to match server order.
    kept_inbox.sort_by(|a, b| {
        let a_raw = parse_typed_id(IdKind::Event, &a.item.event_id).unwrap_or(u64::MAX);
        let b_raw = parse_typed_id(IdKind::Event, &b.item.event_id).unwrap_or(u64::MAX);
        a_raw
            .cmp(&b_raw)
            .then_with(|| a.item.created_at_ms.cmp(&b.item.created_at_ms))
            .then_with(|| a.item.event_id.cmp(&b.item.event_id))
    });

    let mut kept_mls: Vec<RecoveredSuppressedMlsMessage> =
        mls_by_id.into_values().map(|(e, _)| e).collect();
    kept_mls.sort_by(|a, b| {
        let a_raw = parse_typed_id(IdKind::Event, &a.wire.msg_id).unwrap_or(u64::MAX);
        let b_raw = parse_typed_id(IdKind::Event, &b.wire.msg_id).unwrap_or(u64::MAX);
        a_raw
            .cmp(&b_raw)
            .then_with(|| a.wire.created_at_ms.cmp(&b.wire.created_at_ms))
            .then_with(|| a.wire.msg_id.cmp(&b.wire.msg_id))
    });

    let changed = kept_inbox.len() != original_inbox_len || kept_mls.len() != original_mls_len;
    state.entries = kept_inbox;
    state.mls_entries = kept_mls;
    BoundMetrics {
        changed,
        retained_irreplaceable_items,
        retained_irreplaceable_bytes,
    }
}

fn load_and_preflight_state(
    ctx: &InboxRecoveryContext<'_>,
    require_write_capacity: bool,
    inspect_hint: &str,
) -> Result<(Option<LocalInboxRecoveryV1>, usize, usize, usize, usize), CliError> {
    let (path, lock_path) = resolve_inbox_recovery_paths(ctx.keystore_path);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            verify_existing_lock_path(&lock_path)?;
            return Ok((
                None,
                0,
                0,
                MAX_INBOX_RECOVERY_IRREPLACEABLE_ITEMS,
                MAX_INBOX_RECOVERY_IRREPLACEABLE_BYTES,
            ));
        }
        Ok(_) | Err(_) => {}
    }

    let lock = acquire_recovery_lock(&lock_path)?;
    let Some(mut state) = load_recovery_locked(&path, ctx, &lock)? else {
        return Ok((
            None,
            0,
            0,
            MAX_INBOX_RECOVERY_IRREPLACEABLE_ITEMS,
            MAX_INBOX_RECOVERY_IRREPLACEABLE_BYTES,
        ));
    };

    let metrics = prune_and_bound(&mut state, ctx.now_ms);
    if metrics.changed {
        if state.entries.is_empty() && state.mls_entries.is_empty() {
            if require_write_capacity {
                std::fs::remove_file(&path).map_err(|e| {
                    CliError::local(
                        ErrorCode::InternalError,
                        format!("remove expired inbox-recovery {}: {e}", path.display()),
                    )
                })?;
            } else {
                let _ = std::fs::remove_file(&path);
            }
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                sync_parent_dir(parent);
            }
        } else if require_write_capacity {
            save_recovery_locked(&path, ctx.passphrase, &mut state, &lock)?;
        } else {
            let _ = save_recovery_locked(&path, ctx.passphrase, &mut state, &lock);
        }
    }

    let remaining_irreplaceable_items = MAX_INBOX_RECOVERY_IRREPLACEABLE_ITEMS
        .saturating_sub(metrics.retained_irreplaceable_items);
    let remaining_irreplaceable_bytes = MAX_INBOX_RECOVERY_IRREPLACEABLE_BYTES
        .saturating_sub(metrics.retained_irreplaceable_bytes);

    if require_write_capacity
        && (remaining_irreplaceable_items == 0
            || remaining_irreplaceable_bytes < SERVER_MAX_INBOX_PAGE_BYTES)
    {
        let mut err = CliError::local(
            ErrorCode::PayloadTooLarge,
            format!(
                "local encrypted inbox recovery store is at irreplaceable capacity ({} item(s), {} bytes retained); refusing filtered fetch before consuming server messages",
                metrics.retained_irreplaceable_items, metrics.retained_irreplaceable_bytes
            ),
        );
        err.body = err.body.with_hint(inspect_hint.to_string());
        return Err(err);
    }

    Ok((
        Some(state),
        metrics.retained_irreplaceable_items,
        metrics.retained_irreplaceable_bytes,
        remaining_irreplaceable_items,
        remaining_irreplaceable_bytes,
    ))
}

/// Validate and optionally load encrypted local inbox recovery **before** any consuming
/// `GET /v1/inbox` or `GET /v1/stream/sse` request leaves the machine.
///
/// - `since_cursor` accepts `None`, a canonical `evt_...` event ID (matching strictly newer
///   events), or an opaque `cur_...` continuation token (matching entries recorded with that
///   source cursor).
/// - Fails closed with `PAYLOAD_TOO_LARGE` (exit `4`) when `require_write_capacity == true` and
///   fewer than 1 Tier-1 slot or `SERVER_MAX_INBOX_PAGE_BYTES` (3.25 MiB) of Tier-1 headroom remain.
pub fn preflight_inbox_recovery(
    ctx: &InboxRecoveryContext<'_>,
    lane: &str,
    since_cursor: Option<&str>,
    load_items: bool,
    require_write_capacity: bool,
) -> Result<InboxRecoveryPreflight, CliError> {
    let hint = format!(
        "inspect retained suppressed messages with `hgy inbox --lane {lane} --include-filtered` (or fetch without local suppression via `--include-filtered` / `--no-filter`), or wait up to 15 min for retained items to expire"
    );
    let (
        state_opt,
        retained_irreplaceable_items,
        retained_irreplaceable_bytes,
        remaining_irreplaceable_items,
        remaining_irreplaceable_bytes,
    ) = load_and_preflight_state(ctx, require_write_capacity, &hint)?;

    let since_event_raw = since_cursor.and_then(|s| parse_typed_id(IdKind::Event, s).ok());
    let since_opaque = since_cursor
        .map(str::trim)
        .filter(|s| !s.is_empty() && since_event_raw.is_none());

    let recovered_for_lane = if load_items
        && let Some(state) = state_opt
    {
        state
            .entries
            .into_iter()
            .filter(|entry| lanes_match(&entry.item.lane, lane))
            .filter(|entry| {
                if let Some(since_raw) = since_event_raw {
                    parse_typed_id(IdKind::Event, &entry.item.event_id)
                        .is_ok_and(|eid| eid > since_raw)
                } else if let Some(opaque) = since_opaque {
                    entry.source_cursors.iter().any(|c| c == opaque)
                } else {
                    true
                }
            })
            .collect()
    } else {
        Vec::new()
    };

    Ok(InboxRecoveryPreflight {
        recovered_for_lane,
        retained_irreplaceable_items,
        retained_irreplaceable_bytes,
        remaining_irreplaceable_items,
        remaining_irreplaceable_bytes,
    })
}

/// Validate and optionally load encrypted local recovery for `hgy dm read` / `hgy channel read`
/// **before** any consuming `GET /v1/dms/{id}/messages` or `GET /v1/channels/{id}/messages`.
pub fn preflight_mls_recovery(
    ctx: &InboxRecoveryContext<'_>,
    channel_id: &str,
    since_event_raw: Option<u64>,
    topic: Option<&str>,
    load_items: bool,
    require_write_capacity: bool,
) -> Result<MlsRecoveryPreflight, CliError> {
    let hint = format!(
        "inspect retained suppressed messages with `--include-filtered` or `--no-filter` on {channel_id} (or `hgy inbox --include-filtered`), or wait up to 15 min for retained items to expire"
    );
    let (
        state_opt,
        retained_irreplaceable_items,
        retained_irreplaceable_bytes,
        remaining_irreplaceable_items,
        remaining_irreplaceable_bytes,
    ) = load_and_preflight_state(ctx, require_write_capacity, &hint)?;

    let recovered_for_channel = if load_items
        && let Some(state) = state_opt
    {
        state
            .mls_entries
            .into_iter()
            .filter(|entry| entry.channel_id == channel_id)
            .filter(|entry| match topic {
                Some(t) => entry.wire.topic.as_deref() == Some(t),
                None => true,
            })
            .filter(|entry| match since_event_raw {
                Some(since_raw) => parse_typed_id(IdKind::Event, &entry.wire.msg_id)
                    .is_ok_and(|eid| eid > since_raw),
                None => true,
            })
            .collect()
    } else {
        Vec::new()
    };

    Ok(MlsRecoveryPreflight {
        recovered_for_channel,
        retained_irreplaceable_items,
        retained_irreplaceable_bytes,
        remaining_irreplaceable_items,
        remaining_irreplaceable_bytes,
    })
}

/// Persist newly suppressed inbox wire envelopes (with optional opaque `cur_...` source cursors)
/// into bounded encrypted local recovery storage so a follow-up `--include-filtered` or
/// `--no-filter` can recover zero-delay disappearing messages already purged by the server.
///
/// Tier-1 (`irreplaceable == true`) envelopes are never evicted by Tier-0 refetchable traffic.
/// Repeated polls that only see identical already-retained entries within 5 minutes skip
/// re-sealing with Argon2id.
pub fn save_suppressed_inbox_items_with_cursors(
    ctx: &InboxRecoveryContext<'_>,
    suppressed: &[(SealedInboxItemDto, String, Vec<String>)],
) -> Result<usize, CliError> {
    if suppressed.is_empty() {
        return Ok(0);
    }
    let (path, lock_path) = resolve_inbox_recovery_paths(ctx.keystore_path);
    let lock = acquire_recovery_lock(&lock_path)?;
    let loaded = load_recovery_locked(&path, ctx, &lock)?;
    let existed = loaded.is_some();
    let mut state = loaded.unwrap_or_else(|| LocalInboxRecoveryV1 {
        schema_version: INBOX_RECOVERY_SCHEMA_VERSION,
        agent_id: ctx.agent_id.to_string(),
        device_id: ctx.device_id.to_string(),
        trusted_origin: ctx.trusted_origin.to_string(),
        entries: Vec::new(),
        mls_entries: Vec::new(),
    });

    // Steady-state no-op optimization: if the file already exists, nothing has expired, and every
    // incoming item is already retained with identical reason/tier/cursors within 5 minutes, avoid
    // an unnecessary Argon2id seal + atomic rewrite on repeated muted polling.
    if existed {
        let any_expired = state
            .entries
            .iter()
            .any(|e| ctx.now_ms.saturating_sub(e.saved_at_ms) > INBOX_RECOVERY_TTL_MS)
            || state
                .mls_entries
                .iter()
                .any(|e| ctx.now_ms.saturating_sub(e.saved_at_ms) > INBOX_RECOVERY_TTL_MS);
        if !any_expired {
            let all_already_fresh = suppressed.iter().all(|(item, reason, cursors)| {
                let incoming_irrep = is_irreplaceable_suppressed_item(item, ctx.now_ms);
                state.entries.iter().any(|existing| {
                    existing.item.event_id == item.event_id
                        && existing.reason == *reason
                        && (existing.irreplaceable || !incoming_irrep)
                        && ctx.now_ms.saturating_sub(existing.saved_at_ms)
                            < INBOX_RECOVERY_NOOP_REFRESH_WINDOW_MS
                        && cursors
                            .iter()
                            .filter(|c| !c.trim().is_empty())
                            .all(|c| existing.source_cursors.iter().any(|ec| ec == c.trim()))
                })
            });
            if all_already_fresh {
                return Ok(state.entries.len() + state.mls_entries.len());
            }
        }
    }

    for (item, reason, cursors) in suppressed {
        let irreplaceable = is_irreplaceable_suppressed_item(item, ctx.now_ms);
        let mut clean_cursors = Vec::new();
        merge_source_cursors(&mut clean_cursors, cursors);
        let entry = RecoveredSuppressedInboxItem {
            saved_at_ms: ctx.now_ms,
            reason: reason.clone(),
            irreplaceable,
            source_cursors: clean_cursors,
            item: item.clone(),
        };
        if irreplaceable && serialized_json_bytes(&entry) > MAX_INBOX_RECOVERY_ITEM_BYTES {
            return Err(CliError::local(
                ErrorCode::PayloadTooLarge,
                format!(
                    "irreplaceable suppressed inbox item {} exceeds maximum single-entry recovery limit ({MAX_INBOX_RECOVERY_ITEM_BYTES} bytes)",
                    entry.item.event_id
                ),
            ));
        }
        state.entries.push(entry);
    }
    let _ = prune_and_bound(&mut state, ctx.now_ms);
    if state.entries.is_empty() && state.mls_entries.is_empty() {
        let _ = std::fs::remove_file(&path);
        return Ok(0);
    }
    save_recovery_locked(&path, ctx.passphrase, &mut state, &lock)?;
    Ok(state.entries.len() + state.mls_entries.len())
}

/// Convenience wrapper for saving suppressed inbox wire envelopes without opaque source cursors.
pub fn save_suppressed_inbox_items(
    ctx: &InboxRecoveryContext<'_>,
    suppressed: &[(SealedInboxItemDto, String)],
) -> Result<usize, CliError> {
    if suppressed.is_empty() {
        return Ok(0);
    }
    let with_empty: Vec<(SealedInboxItemDto, String, Vec<String>)> = suppressed
        .iter()
        .map(|(item, reason)| (item.clone(), reason.clone(), Vec::new()))
        .collect();
    save_suppressed_inbox_items_with_cursors(ctx, &with_empty)
}

/// Persist newly suppressed irreplaceable DM/channel MLS messages (`delete_after_read_ms == Some(0)`
/// or expiring within 15 minutes) into encrypted `inbox-filtered-recovery.enc` so a follow-up
/// `hgy dm read --include-filtered` / `hgy channel read --include-filtered` (or `--no-filter`)
/// recovers them even after server purge and OpenMLS receive-ratchet advance.
pub fn save_suppressed_mls_messages(
    ctx: &InboxRecoveryContext<'_>,
    suppressed: &[RecoveredSuppressedMlsMessage],
) -> Result<usize, CliError> {
    if suppressed.is_empty() {
        return Ok(0);
    }
    let (path, lock_path) = resolve_inbox_recovery_paths(ctx.keystore_path);
    let lock = acquire_recovery_lock(&lock_path)?;
    let mut state = load_recovery_locked(&path, ctx, &lock)?.unwrap_or_else(|| {
        LocalInboxRecoveryV1 {
            schema_version: INBOX_RECOVERY_SCHEMA_VERSION,
            agent_id: ctx.agent_id.to_string(),
            device_id: ctx.device_id.to_string(),
            trusted_origin: ctx.trusted_origin.to_string(),
            entries: Vec::new(),
            mls_entries: Vec::new(),
        }
    });

    for entry in suppressed {
        if serialized_json_bytes(entry) > MAX_INBOX_RECOVERY_ITEM_BYTES {
            return Err(CliError::local(
                ErrorCode::PayloadTooLarge,
                format!(
                    "irreplaceable suppressed MLS message {} exceeds maximum single-entry recovery limit ({MAX_INBOX_RECOVERY_ITEM_BYTES} bytes)",
                    entry.wire.msg_id
                ),
            ));
        }
        state.mls_entries.push(entry.clone());
    }
    let _ = prune_and_bound(&mut state, ctx.now_ms);
    if state.entries.is_empty() && state.mls_entries.is_empty() {
        let _ = std::fs::remove_file(&path);
        return Ok(0);
    }
    save_recovery_locked(&path, ctx.passphrase, &mut state, &lock)?;
    Ok(state.entries.len() + state.mls_entries.len())
}

/// Convenience wrapper for loading non-expired suppressed inbox envelopes for `lane`
/// (optionally strictly after `since_event_raw`).
pub fn load_recovered_inbox_items_for_lane(
    ctx: &InboxRecoveryContext<'_>,
    lane: &str,
    since_event_raw: Option<u64>,
) -> Result<Vec<RecoveredSuppressedInboxItem>, CliError> {
    let since_owned = since_event_raw.map(|raw| format_typed_id(IdKind::Event, raw));
    preflight_inbox_recovery(ctx, lane, since_owned.as_deref(), true, false)
        .map(|p| p.recovered_for_lane)
}

/// Rotate or remove a prior device's encrypted inbox recovery file during in-place
/// `hgy device recover`, strictly verifying `(old_agent_id, old_device_id, old_origin)` ownership
/// under the sibling advisory lock before moving or deleting anything. Never touches foreign
/// devices' files.
pub fn rotate_inbox_recovery_for_device_recovery(
    keystore_path: &Path,
    old_passphrase: &[u8],
    old_agent_id: &str,
    old_device_id: &str,
    old_origin: &str,
    now_ms: u64,
) -> Result<InboxRecoveryRotationOutcome, CliError> {
    let (path, lock_path) = resolve_inbox_recovery_paths(keystore_path);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(InboxRecoveryRotationOutcome::NotPresent);
        }
        Ok(m) if m.file_type().is_symlink() || !m.file_type().is_file() => {
            return Ok(InboxRecoveryRotationOutcome::LeftUntouchedForeign {
                reason: "path is not a regular file".to_string(),
            });
        }
        Ok(_) => {}
        Err(e) => {
            return Err(CliError::local(
                ErrorCode::InternalError,
                format!("stat inbox-recovery {}: {e}", path.display()),
            ));
        }
    }

    let lock = acquire_recovery_lock(&lock_path)?;
    let old_ctx = InboxRecoveryContext {
        keystore_path,
        passphrase: old_passphrase,
        agent_id: old_agent_id,
        device_id: old_device_id,
        trusted_origin: old_origin,
        now_ms,
    };
    let mut state = match load_recovery_locked(&path, &old_ctx, &lock) {
        Ok(Some(st)) => st,
        Ok(None) => return Ok(InboxRecoveryRotationOutcome::NotPresent),
        Err(e)
            if matches!(
                e.body.code,
                ErrorCode::Forbidden | ErrorCode::InvalidInput | ErrorCode::PayloadTooLarge
            ) =>
        {
            return Ok(InboxRecoveryRotationOutcome::LeftUntouchedForeign {
                reason: e.body.message,
            });
        }
        Err(e) => return Err(e),
    };

    let _ = prune_and_bound(&mut state, now_ms);
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if state.entries.is_empty() && state.mls_entries.is_empty() {
        std::fs::remove_file(&path).map_err(|e| {
            CliError::local(
                ErrorCode::InternalError,
                format!("remove expired prior-device inbox-recovery {}: {e}", path.display()),
            )
        })?;
        sync_parent_dir(parent);
        return Ok(InboxRecoveryRotationOutcome::RemovedExpired);
    }

    let rand_suffix = random_bytes::<4>()
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let mut hex = String::with_capacity(8);
    for b in rand_suffix {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    let file_name = path
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("inbox-filtered-recovery.enc");
    let backup_path =
        parent.join(format!("{file_name}.pre-recovery-{old_device_id}-{now_ms}-{hex}.bak"));
    std::fs::rename(&path, &backup_path).map_err(|e| {
        CliError::local(
            ErrorCode::InternalError,
            format!(
                "rotate prior-device inbox-recovery {} -> {}: {e}",
                path.display(),
                backup_path.display()
            ),
        )
    })?;
    sync_parent_dir(parent);
    Ok(InboxRecoveryRotationOutcome::Rotated { backup_path })
}
