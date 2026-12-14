//! Bounded, encrypted local recovery store for locally suppressed inbox envelopes
//! (`~/.hgy/inbox-filtered-recovery.enc`).
//!
//! Why this exists:
//! - On a sole recipient device (or once every surviving device has read), the server marks and
//!   purges zero-delay (`delete_after_read_ms = 0`) disappearing messages immediately on first
//!   `GET /v1/inbox` delivery.
//! - When `hgy inbox` suppresses such an item locally via a mute rule (`muted_keyword`,
//!   `muted_account`, `muted_tag`) or `quality_filter`, stderr advises the caller to rerun with
//!   `--include-filtered` or `--no-filter`. Without local recovery of the sealed wire envelope,
//!   that rerun would get `[]` from the server and permanently lose the message.
//!
//! Security & resource-bounding invariants:
//! - Stores **only** the server-returned wire `SealedInboxItemDto` ciphertext (never decrypted
//!   plaintext) plus minimal metadata (`saved_at_ms`, `reason`).
//! - Encrypted at rest with Argon2id (64 MiB, t=3, p=1) + AES-256-GCM pinned strictly to
//!   `aad = b"bba-inbox-filtered-recovery-v1"` (`bba_crypto::seal_inbox_recovery` /
//!   `open_inbox_recovery`) so keystore, MLS-state, and inbox-recovery files can never be
//!   substituted for one another.
//! - Verifies `(agent_id, device_id, trusted_origin)` against the loaded keystore on every load,
//!   failing closed on any cross-device or cross-origin copy.
//! - Enforces `0o600` regular non-symlink files (`O_NOFOLLOW | O_NONBLOCK`, post-open `fstat`
//!   type/mode/size and `(dev, ino)` identity checks), exclusive sibling OS advisory locking,
//!   atomic temp-file + `sync_all` + `rename` + parent-dir `fsync`, and strict caps:
//!   - 15-minute retention TTL (`INBOX_RECOVERY_TTL_MS`), matching `PENDING_UNDECRYPTED_RETRY_TTL_MS`;
//!   - `<= 64` items (`MAX_INBOX_RECOVERY_ITEMS`), `<= 1 MiB` per item, `<= 4 MiB` aggregate;
//!   - stale files whose entries have all expired are removed from disk.

use crate::client::CliError;
use bba_crypto::{SealedKeystore, open_inbox_recovery, random_bytes, seal_inbox_recovery};
use bba_proto::{ErrorCode, IdKind, SealedInboxItemDto, parse_typed_id};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// Current schema version for `inbox-filtered-recovery.enc`.
pub const INBOX_RECOVERY_SCHEMA_VERSION: u16 = 1;
/// Retention window (15 minutes) for suppressed inbox envelopes awaiting `--include-filtered`.
pub const INBOX_RECOVERY_TTL_MS: u64 = 15 * 60 * 1_000;
/// Maximum suppressed envelopes retained locally (oldest dropped FIFO).
pub const MAX_INBOX_RECOVERY_ITEMS: usize = 64;
/// Maximum serialized byte size of one retained `SealedInboxItemDto` (1 MiB).
pub const MAX_INBOX_RECOVERY_ITEM_BYTES: usize = 1024 * 1024;
/// Maximum aggregate serialized bytes across all retained envelopes (4 MiB).
pub const MAX_INBOX_RECOVERY_TOTAL_BYTES: usize = 4 * 1024 * 1024;
/// Hard file size ceiling for reading/writing the sealed JSON recovery file (8 MiB).
pub const MAX_INBOX_RECOVERY_FILE_BYTES: u64 = 8 * 1024 * 1024;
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
    pub item: SealedInboxItemDto,
}

#[derive(Clone, Serialize, Deserialize)]
struct LocalInboxRecoveryV1 {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    entries: Vec<RecoveredSuppressedInboxItem>,
}

struct RecoveryLock {
    _file: File,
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

fn acquire_recovery_lock(lock_path: &Path) -> Result<RecoveryLock, CliError> {
    let parent = lock_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    ensure_private_parent_dir(parent)?;

    match std::fs::symlink_metadata(lock_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.file_type().is_file() {
                return Err(CliError::local(
                    ErrorCode::InvalidInput,
                    format!(
                        "refusing non-regular inbox-recovery lock {}",
                        lock_path.display()
                    ),
                ));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(CliError::local(
                ErrorCode::InternalError,
                format!("stat inbox-recovery lock {}: {e}", lock_path.display()),
            ));
        }
    }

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

    let mut raw = Vec::with_capacity((fmeta.len() as usize).min(MAX_INBOX_RECOVERY_FILE_BYTES as usize));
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
    let state: LocalInboxRecoveryV1 = serde_json::from_slice(&plain).map_err(|e| {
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
    Ok(Some(state))
}

fn save_recovery_locked(
    path: &Path,
    passphrase: &[u8],
    state: &LocalInboxRecoveryV1,
    _lock: &RecoveryLock,
) -> Result<(), CliError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    ensure_private_parent_dir(parent)?;

    let plain = Zeroizing::new(serde_json::to_vec(state).map_err(|e| {
        CliError::local(
            ErrorCode::InternalError,
            format!("serialize inbox-recovery: {e}"),
        )
    })?);
    let sealed = seal_inbox_recovery(passphrase, &plain)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let encoded = serde_json::to_vec(&sealed).map_err(|e| {
        CliError::local(
            ErrorCode::InternalError,
            format!("serialize sealed inbox-recovery: {e}"),
        )
    })?;
    if encoded.len() as u64 > MAX_INBOX_RECOVERY_FILE_BYTES {
        return Err(CliError::local(
            ErrorCode::PayloadTooLarge,
            format!(
                "sealed inbox-recovery exceeds maximum {MAX_INBOX_RECOVERY_FILE_BYTES} bytes"
            ),
        ));
    }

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

fn serialized_entry_bytes(entry: &RecoveredSuppressedInboxItem) -> usize {
    serde_json::to_vec(entry).map(|v| v.len()).unwrap_or(usize::MAX)
}

/// Prune expired entries (`now_ms - saved_at_ms > INBOX_RECOVERY_TTL_MS`), deduplicate by
/// `event_id` keeping the newest `saved_at_ms`, drop oversized single items (> 1 MiB), and bound
/// the retained set to `MAX_INBOX_RECOVERY_ITEMS` (64) and `MAX_INBOX_RECOVERY_TOTAL_BYTES` (4 MiB)
/// by keeping the newest entries. Returns `true` if any entry was removed or modified.
fn prune_and_bound(entries: &mut Vec<RecoveredSuppressedInboxItem>, now_ms: u64) -> bool {
    let original_len = entries.len();
    let mut by_event: HashMap<String, (RecoveredSuppressedInboxItem, usize)> = HashMap::new();
    for entry in entries.drain(..) {
        if now_ms.saturating_sub(entry.saved_at_ms) > INBOX_RECOVERY_TTL_MS {
            continue;
        }
        let sz = serialized_entry_bytes(&entry);
        if sz > MAX_INBOX_RECOVERY_ITEM_BYTES {
            continue;
        }
        let eid = entry.item.event_id.clone();
        match by_event.get(&eid) {
            Some((existing, _)) if existing.saved_at_ms >= entry.saved_at_ms => {}
            _ => {
                by_event.insert(eid, (entry, sz));
            }
        }
    }

    // Sort newest first so we always keep the most recent suppressed envelopes within bounds.
    let mut ranked: Vec<(RecoveredSuppressedInboxItem, usize)> = by_event.into_values().collect();
    ranked.sort_by(|(a, _), (b, _)| {
        b.saved_at_ms
            .cmp(&a.saved_at_ms)
            .then_with(|| b.item.event_id.cmp(&a.item.event_id))
    });

    let mut kept = Vec::with_capacity(ranked.len().min(MAX_INBOX_RECOVERY_ITEMS));
    let mut total_bytes = 0usize;
    for (entry, sz) in ranked {
        if kept.len() >= MAX_INBOX_RECOVERY_ITEMS {
            break;
        }
        if total_bytes.saturating_add(sz) > MAX_INBOX_RECOVERY_TOTAL_BYTES {
            continue;
        }
        total_bytes = total_bytes.saturating_add(sz);
        kept.push(entry);
    }

    // Present chronologically (ascending event ID / timestamp) to match `GET /v1/inbox` order.
    kept.sort_by(|a, b| {
        let a_raw = parse_typed_id(IdKind::Event, &a.item.event_id).unwrap_or(u64::MAX);
        let b_raw = parse_typed_id(IdKind::Event, &b.item.event_id).unwrap_or(u64::MAX);
        a_raw
            .cmp(&b_raw)
            .then_with(|| a.item.created_at_ms.cmp(&b.item.created_at_ms))
            .then_with(|| a.item.event_id.cmp(&b.item.event_id))
    });

    let changed = kept.len() != original_len;
    *entries = kept;
    changed
}

/// Persist newly suppressed inbox wire envelopes into bounded encrypted local recovery storage
/// so a follow-up `hgy inbox --include-filtered` (or `--no-filter`) can still recover zero-delay
/// disappearing messages already purged by the server on first delivery.
pub fn save_suppressed_inbox_items(
    ctx: &InboxRecoveryContext<'_>,
    suppressed: &[(SealedInboxItemDto, String)],
) -> Result<usize, CliError> {
    if suppressed.is_empty() {
        return Ok(0);
    }
    let (path, lock_path) = resolve_inbox_recovery_paths(ctx.keystore_path);
    let lock = acquire_recovery_lock(&lock_path)?;
    let mut state = load_recovery_locked(&path, ctx, &lock)?.unwrap_or_else(|| LocalInboxRecoveryV1 {
        schema_version: INBOX_RECOVERY_SCHEMA_VERSION,
        agent_id: ctx.agent_id.to_string(),
        device_id: ctx.device_id.to_string(),
        trusted_origin: ctx.trusted_origin.to_string(),
        entries: Vec::new(),
    });

    for (item, reason) in suppressed {
        state.entries.push(RecoveredSuppressedInboxItem {
            saved_at_ms: ctx.now_ms,
            reason: reason.clone(),
            item: item.clone(),
        });
    }
    prune_and_bound(&mut state.entries, ctx.now_ms);
    if state.entries.is_empty() {
        let _ = std::fs::remove_file(&path);
        return Ok(0);
    }
    save_recovery_locked(&path, ctx.passphrase, &state, &lock)?;
    Ok(state.entries.len())
}

/// Load non-expired suppressed inbox envelopes for `lane` (optionally strictly after
/// `since_event_raw`) from encrypted local recovery storage. Performs zero Argon2id or lock I/O
/// when the recovery file does not exist on disk.
pub fn load_recovered_inbox_items_for_lane(
    ctx: &InboxRecoveryContext<'_>,
    lane: &str,
    since_event_raw: Option<u64>,
) -> Result<Vec<RecoveredSuppressedInboxItem>, CliError> {
    let (path, lock_path) = resolve_inbox_recovery_paths(ctx.keystore_path);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Ok(_) | Err(_) => {}
    }
    let lock = acquire_recovery_lock(&lock_path)?;
    let Some(mut state) = load_recovery_locked(&path, ctx, &lock)? else {
        return Ok(Vec::new());
    };
    let pruned = prune_and_bound(&mut state.entries, ctx.now_ms);
    if pruned {
        if state.entries.is_empty() {
            let _ = std::fs::remove_file(&path);
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                sync_parent_dir(parent);
            }
        } else {
            let _ = save_recovery_locked(&path, ctx.passphrase, &state, &lock);
        }
    }

    Ok(state
        .entries
        .into_iter()
        .filter(|entry| entry.item.lane.eq_ignore_ascii_case(lane))
        .filter(|entry| match since_event_raw {
            Some(since_raw) => parse_typed_id(IdKind::Event, &entry.item.event_id)
                .is_ok_and(|eid| eid > since_raw),
            None => true,
        })
        .collect())
}
