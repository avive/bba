//! Lock-independent encrypted spool for burned-on-read `hgy watch` MLS deliveries plus the
//! pre-advance materializer that protects both staged `hgy inbox` and staged `hgy watch` burned
//! MLS rows before any OpenMLS ratchet or epoch advancement retires their decryption keys.
//!
//! Lock ordering invariant (deadlock-free, matching `<mls-state>.budget.lock`):
//! - `hgy watch` acquires ONLY `<mls-state>.burned-watch.lock` briefly while `.bba-mls-state.lock`
//!   may be held by another `hgy` process, never waiting on `.bba-mls-state.lock`.
//! - `MlsGroupStore::persist_dirty_groups_and_state` and `MlsSession` ALWAYS already hold
//!   `.bba-mls-state.lock` BEFORE acquiring `<mls-state>.burned-watch.lock`, never the reverse.

use super::caches::{
    BURNED_WATCH_SIGNING_DOMAIN, is_burned_watch_pending_entry, is_staged_burned_pending_entry,
};
use super::group_store::canonical_group_id;
use super::types::{LocalMlsStateV2, PersistedPendingUndecryptedMessage};
use crate::hooks_state::normalize_origin_key;
use bba_crypto::{
    InboxRecoveryKeyCache, MlsAgentClient, PersistedMlsGroupSnapshot, SealedKeystore,
    inspect_private_application_message_header, open_watch_dlq_copy_cached, random_bytes,
    seal_watch_dlq_copy_cached,
};
use bba_proto::{
    EncryptedGroupMessageViewDto, IdKind, SealedInboxItemDto, WIRE_PROTOCOL_VERSION_V2, b64_decode,
    format_typed_id, parse_typed_id,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

const BURNED_WATCH_SPOOL_SCHEMA_VERSION: u16 = 1;
const MAX_BURNED_WATCH_SPOOL_ENTRIES: usize = 256;
const MAX_BURNED_WATCH_SPOOL_PLAIN_BYTES: usize = 4 * 1024 * 1024;
const MAX_BURNED_WATCH_SPOOL_FILE_BYTES: u64 = 6 * 1024 * 1024;
const BURNED_WATCH_SPOOL_LOCK_TIMEOUT: Duration = Duration::from_secs(5);
const KEPT_GROUP_MSG_ID_KEY: &str = "group_msg_id";

/// One encrypted-wire burned-on-read MLS inbox item spooled by `hgy watch` when it could not
/// acquire `.bba-mls-state.lock` (or could not locally seal plaintext) so the next MLS state
/// advancement decrypts and seals its payload inside `mls-state.enc` before retiring its key.
#[derive(Clone, Serialize, Deserialize)]
pub struct BurnedWatchSpoolEntry {
    pub channel_id: String,
    pub event_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_msg_id: Option<String>,
    pub retain_until_ms: u64,
    pub item: SealedInboxItemDto,
}

#[derive(Clone, Serialize, Deserialize)]
struct BurnedWatchSpoolV1 {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    entries: Vec<BurnedWatchSpoolEntry>,
}

/// Path to `<mls-state-filename>.burned-watch.enc`.
#[must_use]
pub fn burned_watch_spool_path(mls_state_path: &Path) -> PathBuf {
    let mut os = mls_state_path.as_os_str().to_os_string();
    os.push(".burned-watch.enc");
    PathBuf::from(os)
}

/// Path to `<mls-state-filename>.burned-watch.lock`.
#[must_use]
pub fn burned_watch_spool_lock_path(mls_state_path: &Path) -> PathBuf {
    let mut os = mls_state_path.as_os_str().to_os_string();
    os.push(".burned-watch.lock");
    PathBuf::from(os)
}

fn ensure_private_parent_dir(path: &Path) -> Result<PathBuf, String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    std::fs::create_dir_all(&parent)
        .map_err(|e| format!("create burned-watch spool dir {}: {e}", parent.display()))?;
    Ok(parent)
}

fn verify_private_regular_file_if_exists(path: &Path) -> Result<bool, String> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("stat {}: {e}", path.display())),
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(format!(
            "refusing non-regular or symlink file {}",
            path.display()
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = meta.permissions().mode() & 0o777;
        if (mode & 0o022) != 0 {
            return Err(format!(
                "refusing group/world-writable file {} (mode {:04o}; expected 0600)",
                path.display(),
                mode
            ));
        }
    }
    Ok(true)
}

fn acquire_spool_lock(lock_path: &Path) -> Result<File, String> {
    let _ = ensure_private_parent_dir(lock_path)?;
    let _ = verify_private_regular_file_if_exists(lock_path)?;
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let file = opts
        .open(lock_path)
        .map_err(|e| format!("open {}: {e}", lock_path.display()))?;
    let deadline = Instant::now() + BURNED_WATCH_SPOOL_LOCK_TIMEOUT;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) => {
                if Instant::now() >= deadline {
                    return Err(format!(
                        "timed out waiting for burned-watch spool lock {}",
                        lock_path.display()
                    ));
                }
                std::thread::park_timeout(Duration::from_millis(5));
            }
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(format!("lock {}: {e}", lock_path.display()));
            }
        }
    }
}

fn read_spool_locked(
    spool_path: &Path,
    passphrase: &[u8],
    agent_id: &str,
    device_id: &str,
    trusted_origin: &str,
    key_cache: Option<&mut InboxRecoveryKeyCache>,
) -> Result<Option<BurnedWatchSpoolV1>, String> {
    if !verify_private_regular_file_if_exists(spool_path)? {
        return Ok(None);
    }
    let meta =
        std::fs::metadata(spool_path).map_err(|e| format!("stat {}: {e}", spool_path.display()))?;
    if meta.len() > MAX_BURNED_WATCH_SPOOL_FILE_BYTES {
        return Err(format!(
            "burned-watch spool {} exceeds {} byte cap",
            spool_path.display(),
            MAX_BURNED_WATCH_SPOOL_FILE_BYTES
        ));
    }
    let mut f =
        File::open(spool_path).map_err(|e| format!("open {}: {e}", spool_path.display()))?;
    let mut raw = Vec::new();
    f.read_to_end(&mut raw)
        .map_err(|e| format!("read {}: {e}", spool_path.display()))?;
    let sealed: SealedKeystore = serde_json::from_slice(&raw)
        .map_err(|e| format!("parse burned-watch spool {}: {e}", spool_path.display()))?;
    let plain = Zeroizing::new(
        open_watch_dlq_copy_cached(passphrase, &sealed, key_cache)
            .map_err(|e| format!("decrypt burned-watch spool {}: {e}", spool_path.display()))?,
    );
    let spool: BurnedWatchSpoolV1 = serde_json::from_slice(&plain)
        .map_err(|e| format!("decode burned-watch spool {}: {e}", spool_path.display()))?;
    if spool.schema_version != BURNED_WATCH_SPOOL_SCHEMA_VERSION {
        return Err(format!(
            "unsupported burned-watch spool schema version {}",
            spool.schema_version
        ));
    }
    if spool.agent_id != agent_id
        || spool.device_id != device_id
        || normalize_origin_key(&spool.trusted_origin) != normalize_origin_key(trusted_origin)
    {
        return Err(format!(
            "burned-watch spool {} belongs to a different device or origin",
            spool_path.display()
        ));
    }
    Ok(Some(spool))
}

fn sync_parent_dir(parent: &Path) {
    #[cfg(unix)]
    if let Ok(dir) = File::open(parent) {
        let _ = dir.sync_all();
    }
    #[cfg(not(unix))]
    let _ = parent;
}

fn write_spool_locked(
    spool_path: &Path,
    passphrase: &[u8],
    spool: &BurnedWatchSpoolV1,
    key_cache: Option<&mut InboxRecoveryKeyCache>,
) -> Result<(), String> {
    let parent = ensure_private_parent_dir(spool_path)?;
    if spool.entries.is_empty() {
        match std::fs::remove_file(spool_path) {
            Ok(()) => sync_parent_dir(&parent),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("remove {}: {e}", spool_path.display())),
        }
        return Ok(());
    }
    let plain = Zeroizing::new(
        serde_json::to_vec(spool).map_err(|e| format!("encode burned-watch spool: {e}"))?,
    );
    let sealed = seal_watch_dlq_copy_cached(passphrase, &plain, key_cache)
        .map_err(|e| format!("seal burned-watch spool: {e}"))?;
    let encoded = serde_json::to_vec(&sealed)
        .map_err(|e| format!("encode sealed burned-watch spool: {e}"))?;
    let rand = random_bytes::<8>().unwrap_or([0u8; 8]);
    let mut hex = String::with_capacity(16);
    for b in rand {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    let tmp_path = parent.join(format!(".bba-bwspool-{hex}.tmp"));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut tmp = opts
        .open(&tmp_path)
        .map_err(|e| format!("create temp {}: {e}", tmp_path.display()))?;
    if let Err(e) = tmp.write_all(&encoded).and_then(|()| tmp.sync_all()) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("write temp {}: {e}", tmp_path.display()));
    }
    drop(tmp);
    if let Err(e) = std::fs::rename(&tmp_path, spool_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("rename {}: {e}", spool_path.display()));
    }
    sync_parent_dir(&parent);
    Ok(())
}

fn bound_spool_entries(entries: &mut Vec<BurnedWatchSpoolEntry>, now_ms: u64) {
    entries.retain(|e| e.retain_until_ms > now_ms);
    if entries.len() > MAX_BURNED_WATCH_SPOOL_ENTRIES {
        let drop_n = entries.len() - MAX_BURNED_WATCH_SPOOL_ENTRIES;
        entries.drain(..drop_n);
    }
    while entries.len() > 1 {
        let sz = serde_json::to_vec(entries)
            .map(|v| v.len())
            .unwrap_or(usize::MAX);
        if sz <= MAX_BURNED_WATCH_SPOOL_PLAIN_BYTES {
            break;
        }
        entries.remove(0);
    }
}

/// Append one burned-on-read `hgy watch` sealed MLS envelope to the lock-independent spool beside
/// `mls-state.enc` so any concurrent or later MLS state advancement decrypts and seals its
/// payload into `mls-state.enc` before retiring its OpenMLS keys.
#[allow(
    clippy::too_many_arguments,
    reason = "binds the spool entry strictly to keystore identity, origin, passphrase, and wall clock"
)]
pub fn append_burned_watch_spool_entry(
    mls_state_path: &Path,
    passphrase: &[u8],
    agent_id: &str,
    device_id: &str,
    trusted_origin: &str,
    entry: BurnedWatchSpoolEntry,
    now_ms: u64,
    mut key_cache: Option<&mut InboxRecoveryKeyCache>,
) -> Result<(), String> {
    if entry.retain_until_ms <= now_ms {
        return Ok(());
    }
    let canon_chn = canonical_group_id(&entry.channel_id).map_err(|e| e.message)?;
    let mut entry = entry;
    entry.channel_id = canon_chn;
    let spool_path = burned_watch_spool_path(mls_state_path);
    let lock_path = burned_watch_spool_lock_path(mls_state_path);
    let _lock = acquire_spool_lock(&lock_path)?;
    let mut spool = read_spool_locked(
        &spool_path,
        passphrase,
        agent_id,
        device_id,
        trusted_origin,
        key_cache.as_deref_mut(),
    )?
    .unwrap_or_else(|| BurnedWatchSpoolV1 {
        schema_version: BURNED_WATCH_SPOOL_SCHEMA_VERSION,
        agent_id: agent_id.to_string(),
        device_id: device_id.to_string(),
        trusted_origin: normalize_origin_key(trusted_origin),
        entries: Vec::new(),
    });
    if let Some(existing) = spool
        .entries
        .iter_mut()
        .find(|e| e.channel_id == entry.channel_id && e.event_id == entry.event_id)
    {
        existing.retain_until_ms = existing.retain_until_ms.min(entry.retain_until_ms);
        if existing.group_msg_id.is_none() {
            existing.group_msg_id = entry.group_msg_id;
        }
    } else {
        spool.entries.push(entry);
    }
    bound_spool_entries(&mut spool.entries, now_ms);
    write_spool_locked(&spool_path, passphrase, &spool, key_cache)
}

/// Best-effort remove consumed or expired `event_ids` from `<mls-state>.burned-watch.enc`,
/// unlinking the file when empty. Fast-path returns immediately when no spool file exists.
#[allow(
    clippy::too_many_arguments,
    reason = "verifies spool identity and origin before pruning consumed event IDs"
)]
pub fn remove_burned_watch_spool_entries(
    mls_state_path: &Path,
    passphrase: &[u8],
    agent_id: &str,
    device_id: &str,
    trusted_origin: &str,
    event_ids: &HashSet<String>,
    now_ms: u64,
    mut key_cache: Option<&mut InboxRecoveryKeyCache>,
) {
    if event_ids.is_empty() {
        return;
    }
    let spool_path = burned_watch_spool_path(mls_state_path);
    if matches!(
        std::fs::symlink_metadata(&spool_path),
        Err(ref e) if e.kind() == std::io::ErrorKind::NotFound
    ) {
        return;
    }
    let lock_path = burned_watch_spool_lock_path(mls_state_path);
    let Ok(_lock) = acquire_spool_lock(&lock_path) else {
        return;
    };
    let Ok(Some(mut spool)) = read_spool_locked(
        &spool_path,
        passphrase,
        agent_id,
        device_id,
        trusted_origin,
        key_cache.as_deref_mut(),
    ) else {
        return;
    };
    let before = spool.entries.len();
    spool
        .entries
        .retain(|e| e.retain_until_ms > now_ms && !event_ids.contains(&e.event_id));
    if spool.entries.len() != before {
        let _ = write_spool_locked(&spool_path, passphrase, &spool, key_cache);
    }
}

/// Absorb any live spooled `hgy watch` burned MLS envelopes for `known_channels` into
/// `state.pending_undecrypted_messages` under [`BURNED_WATCH_SIGNING_DOMAIN`].
///
/// Returns the `event_id`s absorbed into `state` (including ones already present in `state`) so
/// the caller removes them from `<mls-state>.burned-watch.enc` strictly AFTER `mls-state.enc`
/// commits on disk. Fast-path returns empty immediately when no spool file exists.
#[allow(
    clippy::too_many_arguments,
    reason = "verifies spool ownership against the live MlsGroupStore before merging into state"
)]
pub(crate) fn absorb_burned_watch_spool_into_state(
    mls_state_path: &Path,
    passphrase: &[u8],
    agent_id: &str,
    device_id: &str,
    trusted_origin: &str,
    state: &mut LocalMlsStateV2,
    known_channels: &BTreeSet<String>,
    now_ms: u64,
) -> Vec<String> {
    let spool_path = burned_watch_spool_path(mls_state_path);
    if matches!(
        std::fs::symlink_metadata(&spool_path),
        Err(ref e) if e.kind() == std::io::ErrorKind::NotFound
    ) {
        return Vec::new();
    }
    let lock_path = burned_watch_spool_lock_path(mls_state_path);
    let Ok(_lock) = acquire_spool_lock(&lock_path) else {
        return Vec::new();
    };
    let Ok(Some(spool)) = read_spool_locked(
        &spool_path,
        passphrase,
        agent_id,
        device_id,
        trusted_origin,
        None,
    ) else {
        return Vec::new();
    };
    let mut absorbed = Vec::new();
    for entry in spool.entries {
        if entry.retain_until_ms <= now_ms {
            absorbed.push(entry.event_id);
            continue;
        }
        let Ok(canon) = canonical_group_id(&entry.channel_id) else {
            continue;
        };
        if !known_channels.contains(&canon) {
            continue;
        }
        let list = state
            .pending_undecrypted_messages
            .entry(canon.clone())
            .or_default();
        if list.iter().any(|m| m.msg_id == entry.event_id) {
            absorbed.push(entry.event_id);
            continue;
        }
        let ct_bytes = b64_decode(&entry.item.ciphertext_b64).unwrap_or_default();
        if ct_bytes.is_empty() {
            continue;
        }
        let msg_epoch = inspect_private_application_message_header(&ct_bytes)
            .map(|(_, ep)| ep)
            .unwrap_or(0);
        let wire = EncryptedGroupMessageViewDto {
            msg_id: entry.event_id.clone(),
            mls_epoch: msg_epoch,
            sender_agent_id: String::new(),
            silent: entry.item.silent,
            cipher_suite: entry.item.cipher_suite,
            ciphertext_b64: entry.item.ciphertext_b64.clone(),
            author_signature_b64: String::new(),
            created_at_ms: entry.item.created_at_ms,
            expires_at_ms: entry.item.expires_at_ms,
            expires_in_ms: None,
            delete_after_read_ms: Some(0),
            protocol_version: Some(WIRE_PROTOCOL_VERSION_V2),
            signed_at_ms: None,
            client_nonce_b64: None,
            topic: None,
            signing_domain: Some(BURNED_WATCH_SIGNING_DOMAIN.to_string()),
            scheduled_id: None,
            deliver_at_ms: None,
        };
        let Ok(mut val) = serde_json::to_value(&wire) else {
            continue;
        };
        if let Some(ref gmid) = entry.group_msg_id
            && parse_typed_id(IdKind::Event, gmid).is_ok()
            && let Some(map) = val.as_object_mut()
        {
            map.insert(KEPT_GROUP_MSG_ID_KEY.into(), json!(gmid));
        }
        let Ok(wire_dto_json) = serde_json::to_vec(&val) else {
            continue;
        };
        list.push(PersistedPendingUndecryptedMessage {
            msg_id: entry.event_id.clone(),
            channel_id: canon,
            mls_epoch: msg_epoch,
            created_at_ms: entry.item.created_at_ms,
            retain_until_ms: entry.retain_until_ms,
            wire_dto_json,
            decrypted_plaintext: None,
            decrypted_sender_device_id: None,
            hook_deferred: false,
        });
        absorbed.push(entry.event_id);
    }
    absorbed
}

/// Returns `true` when `state` holds at least one live ciphertext-only staged burned row
/// (`hgy-inbox-burned*` or `hgy-watch-burned`) for `channel_id`.
#[must_use]
pub(crate) fn has_ciphertext_only_staged_burned_for_channel(
    state: &LocalMlsStateV2,
    channel_id: &str,
    now_ms: u64,
) -> bool {
    state
        .pending_undecrypted_messages
        .get(channel_id)
        .is_some_and(|list| {
            list.iter().any(|m| {
                m.retain_until_ms > now_ms
                    && m.decrypted_plaintext.is_none()
                    && is_staged_burned_pending_entry(m)
            })
        })
}

/// Decrypt every live ciphertext-only staged burned row (`hgy-inbox-burned*` and
/// `hgy-watch-burned`) for `channel_id` at `group_epoch` using a fresh scratch [`MlsAgentClient`]
/// per row loaded from the pre-advance `(snapshot, overlay)` so advancing `channel_id`'s receive
/// ratchet or MLS epoch never destroys the decryption key for an undelivered burned message.
///
/// Preserves each row's exact `retain_until_ms`, `hook_deferred`, `signing_domain`,
/// `ciphertext_b64`, and any extra JSON keys such as `group_msg_id`.
pub(crate) fn materialize_staged_burned_rows_from_snapshot(
    state: &mut LocalMlsStateV2,
    channel_id: &str,
    group_epoch: u64,
    snapshot: &PersistedMlsGroupSnapshot,
    overlay: Option<(&[u8], &[u8])>,
    now_ms: u64,
) -> usize {
    let Some(list) = state.pending_undecrypted_messages.get_mut(channel_id) else {
        return 0;
    };
    let mut materialized = 0usize;
    for entry in list.iter_mut() {
        if entry.retain_until_ms <= now_ms
            || entry.decrypted_plaintext.is_some()
            || !is_staged_burned_pending_entry(entry)
        {
            continue;
        }
        let Ok(mut wire_val) = serde_json::from_slice::<Value>(&entry.wire_dto_json) else {
            continue;
        };
        let Some(ct_b64) = wire_val.get("ciphertext_b64").and_then(Value::as_str) else {
            continue;
        };
        let Ok(ct_bytes) = b64_decode(ct_b64) else {
            continue;
        };
        if ct_bytes.is_empty() {
            continue;
        }
        let Some((gid, msg_epoch)) = inspect_private_application_message_header(&ct_bytes) else {
            continue;
        };
        if gid != snapshot.group_id.as_slice() || msg_epoch != group_epoch {
            continue;
        }
        // Use an independent scratch `MlsAgentClient` per row so multiple staged burned rows
        // separated by >5 generations all decrypt against the untouched pre-advance ratchet.
        let Ok(mut scratch) = MlsAgentClient::new("burned-materialize") else {
            continue;
        };
        if scratch.insert_group_snapshot(snapshot, overlay).is_err() {
            continue;
        }
        let Ok(Some(mut grp)) = scratch.load_group(&snapshot.group_id) else {
            continue;
        };
        let Ok(dec_app) = scratch.decrypt_application_with_sender_bytes(&mut grp, &ct_bytes) else {
            continue;
        };
        if let Some((aid, did)) = dec_app.sender_device {
            let sender_aid = format_typed_id(IdKind::Agent, aid);
            let sender_did = format_typed_id(IdKind::Device, did);
            if let Some(map) = wire_val.as_object_mut() {
                map.insert("sender_agent_id".into(), json!(sender_aid));
                if let Ok(encoded) = serde_json::to_vec(&wire_val) {
                    entry.wire_dto_json = encoded;
                }
            }
            entry.decrypted_sender_device_id = Some(sender_did);
        }
        entry.mls_epoch = msg_epoch;
        entry.decrypted_plaintext = Some(dec_app.plaintext);
        materialized += 1;
    }
    materialized
}

/// Remove completed `hgy-watch-burned` entries for `(channel_id, event_id)` from `state` after
/// `hgy watch --replay-dlq` has delivered or dropped their DLQ rows.
pub(crate) fn remove_burned_watch_pending_entries(
    state: &mut LocalMlsStateV2,
    finished: &[(String, String)],
) -> bool {
    let mut mutated = false;
    for (channel_id, event_id) in finished {
        let Ok(canon) = canonical_group_id(channel_id) else {
            continue;
        };
        if let Some(list) = state.pending_undecrypted_messages.get_mut(&canon) {
            let before = list.len();
            list.retain(|m| !(m.msg_id == *event_id && is_burned_watch_pending_entry(m)));
            if list.len() != before {
                mutated = true;
            }
            if list.is_empty() {
                let _ = state.pending_undecrypted_messages.remove(&canon);
            }
        }
    }
    mutated
}
