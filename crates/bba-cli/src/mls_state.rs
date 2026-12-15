//! Encrypted local `~/.hgy/mls-state.enc` store, exclusive advisory OS file locking,
//! single-device identity verification, and forward-secret Shared Living Doc rollback cache.
//!
//! Security & forward-secrecy invariants:
//! - Encrypted at rest with Argon2id (64 MiB, t=3, p=1) + AES-256-GCM under domain-separated
//!   `aad = b"bba-mls-state-v1"` (`bba_crypto::seal_mls_state` / `open_mls_state`) so keystore
//!   and MLS-state ciphertexts can never be substituted for each other.
//! - Regular file `0o600`, `O_NOFOLLOW | O_NONBLOCK`, `<= 64 MiB`, serialized via exclusive OS
//!   advisory lock on sibling `.bba-mls-state.lock` across the entire OpenMLS operation + server
//!   commit + atomic temp-file write cycle so concurrent `hgy` processes never fork ratchet state.
//! - Strictly verifies `(agent_id, device_id, trusted_origin)` AND cryptographic MLS leaf
//!   credential binding against the loaded device keystore on every load, failing closed with
//!   exit code `2` on any cross-device or cross-origin copy.
//! - Stores strictly current-epoch OpenMLS group state (`max_past_epochs(0)`); zero historical
//!   chat epoch keys are ever retained. Living-doc rollback snapshots are strictly bounded
//!   (`<= 64` docs/channel, `<= 10` versions/doc, `<= 12 MiB` aggregate UTF-8).

use bba_crypto::{
    MlsAgentClient, PersistedMlsClientSnapshot, PersistedMlsGroupSnapshot, PersistedWelcomeReceipt,
    RootIdentity, SealedKeystore, living_doc_head_digest_sha384, open_mls_state, random_bytes,
    seal_mls_state, sha384,
};
use bba_proto::{
    EncryptedChannelMessageViewDto, ErrorCode, IdKind, b64_decode, format_typed_id, parse_typed_id,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use zeroize::{Zeroize as _, Zeroizing};

/// Current on-disk schema version of `LocalMlsStateV1`.
pub const MLS_STATE_SCHEMA_VERSION: u16 = 1;
/// Hard file size ceiling for `~/.hgy/mls-state.enc` (64 MiB).
pub const MAX_MLS_STATE_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum wall-clock wait acquiring the sibling `.bba-mls-state.lock` advisory OS lock.
pub const MLS_STATE_LOCK_TIMEOUT: Duration = Duration::from_secs(10);
/// Maximum distinct living docs cached per channel in the local Living Doc rollback cache
/// (matching the server's 64-doc-per-channel limit so one channel's small docs never exhaust
/// another channel's slot budget).
pub const MAX_LOCAL_DOC_DOCS: usize = 64;
/// Reason why a protected local Living Doc snapshot or policy write could not fit within cache
/// bounds without evicting an already-protected entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocCacheOverflowReason {
    /// Adding the entry would exceed `MAX_LOCAL_DOC_DOCS` (64) protected entries in its channel.
    PerChannelDocLimit,
    /// Adding the entry would exceed `MAX_LOCAL_DOC_TOTAL_BYTES` (12 MiB) aggregate across all
    /// protected entries.
    TotalByteLimit,
}
/// Maximum cached historical versions per Living Doc.
pub const MAX_LOCAL_SNAPSHOTS_PER_DOC: usize = 10;
/// Maximum total UTF-8 bytes across all cached Living Doc snapshots and policies (12 MiB —
/// budgeted jointly with `MAX_PENDING_UNDECRYPTED_TOTAL_BYTES` (24 MiB) so the non-evictable
/// floor (`36 MiB` plaintext) leaves `~12 MiB` under the `~48 MiB` plaintext (`64 MiB` Base64-
/// sealed JSON) ceiling for MLS group state and pending scheduled-DM envelopes once disposable
/// caches (`4 MiB` topic snapshots, `4 MiB` cached messages, priority-0 pending rows, and up to
/// `~10 MiB` of refetchable `cached_device_keys`) are batch-evicted before sealing).
pub const MAX_LOCAL_DOC_TOTAL_BYTES: usize = 12 * 1024 * 1024;
/// Maximum cached decrypted application messages retained locally for idempotent re-reads
/// and `reply_to.excerpt` verification (never caching burn-on-read `delete_after_read_ms = 0`).
pub const MAX_CACHED_MLS_MESSAGES: usize = 512;
/// Maximum aggregate payload bytes across cached decrypted application messages (4 MiB).
pub const MAX_CACHED_MLS_MESSAGE_BYTES: usize = 4 * 1024 * 1024;
/// Maximum persisted idempotent scheduled-DM request envelopes retained locally for safe
/// byte-identical CLI retries after ambiguous transport errors.
pub const MAX_PENDING_SCHEDULED_DM_REQUESTS: usize = 64;
/// Retention window (24 h, matching the server's idempotency cache TTL) for persisted
/// idempotent scheduled-DM request envelopes.
pub const PENDING_SCHEDULED_DM_TTL_MS: u64 = 24 * 60 * 60 * 1_000;
/// Maximum per-topic same-epoch receive-ratchet snapshots retained locally across channels so
/// filtered `--topic` reads advance past OpenMLS's 1,000-generation forward distance without
/// mutating the live shared receive ratchet or retaining any past-epoch secrets.
pub const MAX_TOPIC_RECEIVE_SNAPSHOTS: usize = 64;
/// Hard aggregate byte ceiling across all persisted per-topic receive-ratchet snapshots (4 MiB),
/// ensuring disposable topic checkpoints can never push `mls-state.enc` past its 64 MiB limit.
pub const MAX_TOPIC_RECEIVE_SNAPSHOTS_TOTAL_BYTES: usize = 4 * 1024 * 1024;
/// Maximum retained undecrypted encrypted wire envelopes per channel for local retry after
/// transient sender-key, `/docs`, or `/mls/commits` errors (critical for burn-on-read `dar = 0`
/// messages).
pub const MAX_PENDING_UNDECRYPTED_PER_CHANNEL: usize = 256;
/// Maximum retained undecrypted encrypted wire JSON bytes per single channel (8 MiB — preserves
/// full compatibility with pre-watermark states up to 8 MiB/channel while leaving `4.5 MiB`
/// (> `SERVER_MAX_MESSAGES_PAGE_BYTES`) for `--topic` reads after reserving `3.5 MiB` for
/// unfiltered recovery and preventing one hostile channel from starving others).
pub const MAX_PENDING_UNDECRYPTED_PER_CHANNEL_BYTES: usize = 8 * 1024 * 1024;
/// Maximum aggregate JSON bytes across all retained undecrypted encrypted wire envelopes (24 MiB —
/// `3x` the per-channel ceiling, fitting comfortably with all other caches inside 64 MiB).
pub const MAX_PENDING_UNDECRYPTED_TOTAL_BYTES: usize = 24 * 1024 * 1024;
/// Bounded unfiltered recovery probe page size (`<= 8` messages) used strictly when an upgraded
/// pre-watermark channel already saturated its per-channel `pending_undecrypted` capacity with no
/// locally drainable rows so unfiltered `hgy channel read` can establish an authoritative server
/// cursor without guessing from filtered rows or deadlocking.
pub const LEGACY_UNWATERMARKED_PROBE_LIMIT: usize = 8;
/// Temporary per-channel and global byte headroom (`3 MiB = 8 * WORST_CASE_PENDING_MSG_JSON_BYTES`)
/// granted strictly during a bounded legacy recovery probe or its subsequent local drain-only
/// retry so transient `/mls/commits` or key-lookup errors during the probe can never evict any
/// previously retained burn-on-read rows.
pub const LEGACY_UNWATERMARKED_PROBE_EXTRA_BYTES: usize = 3 * 1024 * 1024;
/// Conservative worst-case serialized JSON size of one `EncryptedChannelMessageViewDto` carrying
/// the maximum server ciphertext (256 KiB raw -> ~350 KiB Base64 + ML-DSA-87 signature + metadata).
pub const WORST_CASE_PENDING_MSG_JSON_BYTES: usize = 384 * 1024;
/// Safe upper bound on one server `GET /messages` JSON page (server caps at 3 MiB JSON; 256 KiB
/// headroom covers per-entry JSON re-serialization overhead).
pub const SERVER_MAX_MESSAGES_PAGE_BYTES: usize = 3 * 1024 * 1024 + 256 * 1024;
/// Slots reserved strictly for unfiltered `hgy channel read` / `hgy dm read` recovery so
/// `--topic`-filtered reads (which defer shared epoch advancement) can never fill the channel's
/// pending buffer and block subsequent unfiltered recovery.
pub const TOPIC_READ_RESERVED_SLOTS: usize = 100;
/// Bytes reserved strictly for unfiltered recovery (`3.5 MiB` > `SERVER_MAX_MESSAGES_PAGE_BYTES`)
/// so `--topic`-filtered reads can never exhaust unfiltered recovery byte headroom.
pub const TOPIC_READ_RESERVED_BYTES: usize = 3_584 * 1024;
/// Local retry retention window (15 min) for transiently undecrypted burn-on-read envelopes and
/// `--topic`-deferred forward-distance envelopes.
pub const PENDING_UNDECRYPTED_RETRY_TTL_MS: u64 = 15 * 60 * 1_000;
/// Maximum `--topic`-deferred OpenMLS `TooDistantInTheFuture` forward-distance pending rows
/// retained per channel (oldest dropped) so forged far-generation rows can never exhaust topic
/// read allowances or retain space for 24 h.
pub const MAX_FORWARD_DISTANCE_PENDING_PER_CHANNEL: usize = 8;
/// Maximum persisted per-Welcome transient failure counters tracked in `mls-state.enc`.
pub const MAX_TRACKED_WELCOME_FAILURES: usize = 256;
/// Consecutive `InvalidInput | Forbidden | Conflict` Welcome sync failures before acknowledging
/// a Welcome as unadoptable so transient DS races retry while poisoned Welcomes stop looping.
pub const WELCOME_TRANSIENT_ACK_THRESHOLD: u8 = 3;
/// Maximum prior channel IDs preserved across an in-place rotating `hgy device recover` for
/// automatic External Commit rejoin on the next `hgy channel sync-mls`.
pub const MAX_PENDING_REJOIN_CHANNELS: usize = 512;
/// Maximum per-channel unfiltered read watermarks persisted in `mls-state.enc`.
pub const MAX_UNFILTERED_READ_WATERMARKS: usize = 256;

/// Compute the canonical 48-byte SHA-384 digest binding a Living Doc head or policy snapshot to
/// its exact server-stored `(nonce, ciphertext)` envelope.
#[must_use]
pub fn living_doc_envelope_sha384(nonce: &[u8], ciphertext: &[u8]) -> Vec<u8> {
    living_doc_head_digest_sha384(nonce, ciphertext).to_vec()
}

/// Compute [`living_doc_envelope_sha384`] from Base64 wire `nonce_b64` and `ciphertext_b64`
/// fields, returning `None` if either field fails Base64 decoding.
#[must_use]
pub fn living_doc_envelope_b64_sha384(nonce_b64: &str, ciphertext_b64: &str) -> Option<Vec<u8>> {
    let nonce = b64_decode(nonce_b64).ok()?;
    let ct = b64_decode(ciphertext_b64).ok()?;
    Some(living_doc_envelope_sha384(&nonce, &ct))
}

/// Structured error produced by local `mls-state.enc` operations, mapping deterministically to
/// BBA CLI error codes and exit codes (`2` for local device/origin conflict or corrupt file,
/// `3` for wrong passphrase/AEAD failure, `1` for transient lock/IO error).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsStateError {
    pub code: ErrorCode,
    pub message: String,
}

impl std::fmt::Display for MlsStateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for MlsStateError {}

impl MlsStateError {
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// Cached decrypted Shared Living Markdown Doc snapshot enabling forward-secret cross-epoch
/// admin rollback without retaining historical OpenMLS epoch keys.
///
/// Positional-safe for Postcard encoding (zero `skip_serializing_if`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalDocRollbackSnapshot {
    pub version: u64,
    pub mls_epoch: u64,
    pub body_markdown: String,
    pub saved_at_ms: u64,
    /// Canonical 48-byte SHA-384 digest (`living_doc_head_digest_sha384(nonce, ciphertext)`)
    /// binding this cached plaintext to a specific server ciphertext incarnation. `None` only for
    /// legacy pre-upgrade entries, which are refused fail-closed by [`Self::matches_envelope_b64`].
    pub ciphertext_sha384: Option<Vec<u8>>,
}

impl LocalDocRollbackSnapshot {
    /// Return `true` ONLY when this snapshot stores a 48-byte `ciphertext_sha384` matching the
    /// live server revision's `(nonce_b64, ciphertext_b64)` envelope.
    #[must_use]
    pub fn matches_envelope_b64(&self, nonce_b64: &str, ciphertext_b64: &str) -> bool {
        let Some(expected) = self.ciphertext_sha384.as_deref() else {
            return false;
        };
        if expected.len() != 48 {
            return false;
        }
        living_doc_envelope_b64_sha384(nonce_b64, ciphertext_b64)
            .is_some_and(|actual| actual.as_slice() == expected)
    }
}

impl Drop for LocalDocRollbackSnapshot {
    fn drop(&mut self) {
        self.body_markdown.zeroize();
    }
}

impl std::fmt::Debug for LocalDocRollbackSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalDocRollbackSnapshot")
            .field("version", &self.version)
            .field("mls_epoch", &self.mls_epoch)
            .field("body_len", &self.body_markdown.len())
            .field("saved_at_ms", &self.saved_at_ms)
            .field("has_ciphertext_sha384", &self.ciphertext_sha384.is_some())
            .finish()
    }
}

/// Cached decrypted admin `edit_instructions` policy snapshot so member `Add` commits
/// automatically re-wrap active doc policies into `E+1`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalDocPolicySnapshot {
    pub policy_version: u64,
    pub mls_epoch: u64,
    pub body_markdown: String,
    pub saved_at_ms: u64,
    /// Canonical 48-byte SHA-384 digest (`living_doc_head_digest_sha384(nonce, ciphertext)`)
    /// binding this cached policy plaintext to a specific server ciphertext incarnation.
    pub ciphertext_sha384: Option<Vec<u8>>,
}

impl LocalDocPolicySnapshot {
    /// Return `true` ONLY when this policy snapshot stores a 48-byte `ciphertext_sha384` matching
    /// the live server policy's `(nonce_b64, ciphertext_b64)` envelope.
    #[must_use]
    pub fn matches_envelope_b64(&self, nonce_b64: &str, ciphertext_b64: &str) -> bool {
        let Some(expected) = self.ciphertext_sha384.as_deref() else {
            return false;
        };
        if expected.len() != 48 {
            return false;
        }
        living_doc_envelope_b64_sha384(nonce_b64, ciphertext_b64)
            .is_some_and(|actual| actual.as_slice() == expected)
    }
}

impl Drop for LocalDocPolicySnapshot {
    fn drop(&mut self) {
        self.body_markdown.zeroize();
    }
}

impl std::fmt::Debug for LocalDocPolicySnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalDocPolicySnapshot")
            .field("policy_version", &self.policy_version)
            .field("mls_epoch", &self.mls_epoch)
            .field("body_len", &self.body_markdown.len())
            .field("saved_at_ms", &self.saved_at_ms)
            .field("has_ciphertext_sha384", &self.ciphertext_sha384.is_some())
            .finish()
    }
}

#[derive(Deserialize)]
struct LegacyLocalDocRollbackSnapshot {
    version: u64,
    mls_epoch: u64,
    body_markdown: String,
    saved_at_ms: u64,
}

impl From<LegacyLocalDocRollbackSnapshot> for LocalDocRollbackSnapshot {
    fn from(old: LegacyLocalDocRollbackSnapshot) -> Self {
        Self {
            version: old.version,
            mls_epoch: old.mls_epoch,
            body_markdown: old.body_markdown,
            saved_at_ms: old.saved_at_ms,
            ciphertext_sha384: None,
        }
    }
}

#[derive(Deserialize)]
struct LegacyLocalDocPolicySnapshot {
    policy_version: u64,
    mls_epoch: u64,
    body_markdown: String,
    saved_at_ms: u64,
}

impl From<LegacyLocalDocPolicySnapshot> for LocalDocPolicySnapshot {
    fn from(old: LegacyLocalDocPolicySnapshot) -> Self {
        Self {
            policy_version: old.policy_version,
            mls_epoch: old.mls_epoch,
            body_markdown: old.body_markdown,
            saved_at_ms: old.saved_at_ms,
            ciphertext_sha384: None,
        }
    }
}

fn upgrade_legacy_doc_snapshots(
    map: BTreeMap<String, Vec<LegacyLocalDocRollbackSnapshot>>,
) -> BTreeMap<String, Vec<LocalDocRollbackSnapshot>> {
    map.into_iter()
        .map(|(k, list)| {
            (
                k,
                list.into_iter()
                    .map(LocalDocRollbackSnapshot::from)
                    .collect(),
            )
        })
        .collect()
}

fn upgrade_legacy_doc_policies(
    map: BTreeMap<String, LegacyLocalDocPolicySnapshot>,
) -> BTreeMap<String, LocalDocPolicySnapshot> {
    map.into_iter()
        .map(|(k, v)| (k, LocalDocPolicySnapshot::from(v)))
        .collect()
}

/// Persisted current-epoch OpenMLS group state keyed by canonical `chn_...` ID.
#[derive(Clone, Serialize, Deserialize)]
pub struct PersistedMlsGroupState {
    pub group_id: Vec<u8>,
    pub entries: Vec<(Vec<u8>, Vec<u8>)>,
}

impl Drop for PersistedMlsGroupState {
    fn drop(&mut self) {
        for (_, v) in &mut self.entries {
            v.zeroize();
        }
        self.entries.clear();
    }
}

impl PersistedMlsGroupState {
    /// Estimate the serialized byte footprint of this OpenMLS group snapshot for budget control.
    #[must_use]
    pub fn estimated_encoded_bytes(&self) -> usize {
        self.group_id.len().saturating_add(
            self.entries
                .iter()
                .map(|(k, v)| k.len().saturating_add(v.len()).saturating_add(16))
                .sum(),
        )
    }
}

impl std::fmt::Debug for PersistedMlsGroupState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PersistedMlsGroupState")
            .field("group_id_len", &self.group_id.len())
            .field("entry_count", &self.entries.len())
            .finish()
    }
}

/// Cached decrypted MLS application message stored locally so repeated reads never hit
/// OpenMLS `SecretReuseError` or `CannotDecryptOwnMessage` and `reply_to.excerpt` verification
/// works across CLI restarts. Burn-on-read (`delete_after_read_ms = 0`) messages are never cached.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedMlsMessage {
    pub channel_id: String,
    pub event_id: String,
    pub sender_agent_id: String,
    pub sender_device_id: Option<String>,
    pub mls_epoch: u64,
    pub created_at_ms: u64,
    pub expires_at_ms: Option<u64>,
    pub raw_payload_bytes: Vec<u8>,
}

impl Drop for CachedMlsMessage {
    fn drop(&mut self) {
        self.raw_payload_bytes.zeroize();
    }
}

impl std::fmt::Debug for CachedMlsMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CachedMlsMessage")
            .field("channel_id", &self.channel_id)
            .field("event_id", &self.event_id)
            .field("mls_epoch", &self.mls_epoch)
            .field("payload_len", &self.raw_payload_bytes.len())
            .finish()
    }
}

/// Durable pre-dispatch intent for a staged local MLS commit persisted BEFORE `POST /mls/commit`.
///
/// OpenMLS rejects merging one's own commit via `process_message` once its local pending commit
/// state is cleared. Persisting this intent alongside OpenMLS's pending commit state and replay
/// payload lets any subsequent retry or CLI invocation reconcile an ambiguous transport error or
/// dropped HTTP response against `GET /v1/channels/{id}/mls/commits`:
/// - If `target_epoch` holds our commit, promote (`merge_pending_commit`) and clear.
/// - If `target_epoch` holds a rival commit, safely clear (`clear_pending_commit`) and catch up.
/// - If `target_epoch` is still empty (in-flight original POST or lost pre-server request), keep
///   staged state intact and safely replay the identical staged commit until `target_epoch` has a
///   definitive outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingLocalMlsCommit {
    pub channel_id: String,
    pub expected_epoch: u64,
    pub target_epoch: u64,
    pub commit_sha384: Vec<u8>,
}

/// Persisted replayable wire payload for a staged local MLS commit so reconciliation can safely
/// re-submit the exact staged commit (re-signed with a fresh v2 timestamp and nonce) whenever
/// `GET /v1/channels/{id}/mls/commits` has not yet observed a definitive outcome at `target_epoch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingCommitReplayPayload {
    pub new_active_device_leaves: u32,
    pub add_agent_ids: Vec<String>,
    pub remove_agent_ids: Vec<String>,
    pub remove_device_id: Option<String>,
    pub remove_if_expired_only: bool,
    pub commit_bytes: Vec<u8>,
    pub group_info_bytes: Vec<u8>,
    pub ratchet_tree_bytes: Vec<u8>,
    pub welcomes: Vec<(String, Vec<u8>)>,
}

/// Persisted exact wire JSON body, SHA-384 payload commitment, and optional completed receipt for
/// a `hgy dm schedule --idempotency-key <key>` invocation so rerunning the CLI after an ambiguous
/// transport error or lost stdout receipt replays or returns the exact original scheduled DM
/// without ever writing raw message plaintext (especially burn-on-read `delete_after_read_ms = 0`)
/// onto disk.
///
/// Positional-safe for Postcard encoding (zero `skip_serializing_if`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingScheduledDmRequest {
    pub dm_id: String,
    pub channel_id: String,
    pub idempotency_key: String,
    pub mls_epoch: u64,
    pub deliver_at_ms: u64,
    pub expires_in_ms: Option<u64>,
    pub delete_after_read_ms: Option<u64>,
    pub silent: bool,
    /// Exact signed wire JSON body while in flight; zeroized and cleared once the server
    /// acknowledges `201 Created` so no decryptable burn-on-read ciphertext stays on disk.
    pub request_json_bytes: Vec<u8>,
    /// 48-byte SHA-384 digest of the invocation's logical payload bytes used to reject mismatched
    /// payload retries (`409 Conflict`) without persisting plaintext on disk.
    pub payload_sha384: Vec<u8>,
    /// Serialized `ScheduledDmViewDto` receipt retained for the 24 h idempotency window after the
    /// server acknowledges `201 Created`, allowing idempotent reruns after lost CLI stdout.
    pub completed_receipt_json: Option<Vec<u8>>,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
}

impl Drop for PendingScheduledDmRequest {
    fn drop(&mut self) {
        self.request_json_bytes.zeroize();
        self.payload_sha384.zeroize();
        if let Some(ref mut receipt) = self.completed_receipt_json {
            receipt.zeroize();
        }
    }
}

impl std::fmt::Debug for PendingScheduledDmRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingScheduledDmRequest")
            .field("dm_id", &self.dm_id)
            .field("channel_id", &self.channel_id)
            .field("idempotency_key", &self.idempotency_key)
            .field("mls_epoch", &self.mls_epoch)
            .field("deliver_at_ms", &self.deliver_at_ms)
            .field("request_len", &self.request_json_bytes.len())
            .field("completed", &self.completed_receipt_json.is_some())
            .field("expires_at_ms", &self.expires_at_ms)
            .finish()
    }
}

/// Bounded per-topic same-epoch OpenMLS receive-ratchet snapshot so regular `--topic`-filtered
/// reads in a busy stable epoch advance past OpenMLS's 1,000-generation forward distance without
/// advancing the channel's shared live receive ratchet past unread sibling-topic messages.
/// Immediately pruned and zeroized whenever the channel advances to a newer epoch.
#[derive(Clone, Serialize, Deserialize)]
pub struct PersistedTopicReceiveState {
    pub mls_epoch: u64,
    pub updated_at_ms: u64,
    pub group: PersistedMlsGroupState,
}

impl std::fmt::Debug for PersistedTopicReceiveState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PersistedTopicReceiveState")
            .field("mls_epoch", &self.mls_epoch)
            .field("updated_at_ms", &self.updated_at_ms)
            .field("group", &self.group)
            .finish()
    }
}

/// Bounded encrypted wire envelope retained locally in `mls-state.enc` when direct
/// `hgy dm read` / `hgy channel read` fails transiently (e.g., sender-key `503` or `/mls/commits`
/// outage), enabling a subsequent `read` to decrypt and verify the message even after the server
/// has burned a `delete_after_read_ms = 0` copy. Stores ONLY opaque wire JSON (zero plaintext)
/// and is pruned automatically once decrypted, superseded by a newer epoch, or expired.
///
/// Positional-safe for Postcard encoding (zero `skip_serializing_if`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedPendingUndecryptedMessage {
    pub msg_id: String,
    pub channel_id: String,
    pub mls_epoch: u64,
    pub created_at_ms: u64,
    pub retain_until_ms: u64,
    pub wire_dto_json: Vec<u8>,
}

impl PersistedPendingUndecryptedMessage {
    fn effective_delete_after_read_ms(&self) -> Option<u64> {
        serde_json::from_slice::<EncryptedChannelMessageViewDto>(&self.wire_dto_json)
            .ok()
            .and_then(|dto| dto.delete_after_read_ms)
    }

    /// Retention priority for capacity eviction:
    /// - `0`: refetchable ordinary message (`delete_after_read_ms == None`) — evict first
    /// - `1`: timed disappearing message (`delete_after_read_ms > 0`) — evict second
    /// - `2`: zero-delay burn-on-read (`delete_after_read_ms == Some(0)`) — protect last
    fn retention_priority(&self) -> u8 {
        match self.effective_delete_after_read_ms() {
            Some(0) => 2,
            Some(_) => 1,
            None => 0,
        }
    }
}

impl Drop for PersistedPendingUndecryptedMessage {
    fn drop(&mut self) {
        self.wire_dto_json.zeroize();
    }
}

impl std::fmt::Debug for PersistedPendingUndecryptedMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PersistedPendingUndecryptedMessage")
            .field("msg_id", &self.msg_id)
            .field("channel_id", &self.channel_id)
            .field("mls_epoch", &self.mls_epoch)
            .field("retain_until_ms", &self.retain_until_ms)
            .field("wire_dto_len", &self.wire_dto_json.len())
            .finish()
    }
}

/// Monotonic per-channel watermark recording the highest MLS epoch and raw `Event` ID observed on
/// an unfiltered `GET /messages` response.
///
/// Filtered `--topic` reads never advance this watermark. Both paginated unfiltered reads and
/// local drain-only recovery use it so retained future-cursor or future-epoch topic rows can never
/// jump the shared OpenMLS receive ratchet past unseen sibling messages (OpenMLS 5-generation
/// out-of-order window) or retire an epoch whose unfiltered pages have not finished.
///
/// Positional-safe for Postcard encoding (zero `skip_serializing_if`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnfilteredReadWatermark {
    pub max_epoch: u64,
    pub max_event_id: u64,
}

/// Durable record of a locally generated PQ-MLS KeyPackage batch persisted into the local OpenMLS
/// provider and awaiting acknowledgement from `POST /v1/mls/key-packages`.
///
/// Stored before the HTTP upload request so a failed initial publication or renewal still retries
/// across process restarts (even though the fresh bundles now appear in the local OpenMLS store)
/// and a persistent server outage retries the same batch with bounded backoff instead of growing
/// the local KeyPackage pool unboundedly.
#[derive(Clone, Serialize, Deserialize)]
pub struct PendingKeyPackagesUploadV1 {
    /// Exact `(is_last_resort, serialized_key_package_bytes)` batch awaiting upload.
    pub items: Vec<(bool, Vec<u8>)>,
    /// Number of consecutive failed `POST /v1/mls/key-packages` attempts for this batch.
    pub failed_attempts: u32,
    /// Earliest Unix-ms timestamp before which best-effort callers (`force == false`) skip
    /// retrying this batch.
    pub next_retry_after_ms: u64,
}

/// Encrypted local single-device OpenMLS and forward-secret Living Doc rollback state.
///
/// Positional-safe for Postcard encoding (zero `skip_serializing_if`).
#[derive(Clone, Serialize, Deserialize)]
pub struct LocalMlsStateV1 {
    pub schema_version: u16,
    pub agent_id: String,
    pub device_id: String,
    pub trusted_origin: String,
    pub generation: u64,
    pub key_packages_uploaded: bool,
    pub sig_keys_bytes: Vec<u8>,
    pub credential_identity_bytes: Vec<u8>,
    pub default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    pub groups: BTreeMap<String, PersistedMlsGroupState>,
    pub welcome_receipts: Vec<PersistedWelcomeReceipt>,
    pub living_doc_snapshots: BTreeMap<String, Vec<LocalDocRollbackSnapshot>>,
    pub living_doc_policies: BTreeMap<String, LocalDocPolicySnapshot>,
    pub cached_messages: BTreeMap<String, CachedMlsMessage>,
    pub pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
    pub pending_commit_payloads: BTreeMap<String, PendingCommitReplayPayload>,
    pub pending_scheduled_dm_requests: BTreeMap<String, PendingScheduledDmRequest>,
    pub topic_receive_snapshots: BTreeMap<String, PersistedTopicReceiveState>,
    pub pending_undecrypted_messages: BTreeMap<String, Vec<PersistedPendingUndecryptedMessage>>,
    pub welcome_transient_failures: BTreeMap<String, u8>,
    /// Bounded persisted cache of verified `(agent_raw, device_raw) -> ML-DSA-87 signing public
    /// key` entries so multi-run External Commit joins and Welcome adoptions in large (>120-member)
    /// channels make durable progress across `/v1/agents/{id}/keys` rate-limit windows.
    pub cached_device_keys: BTreeMap<(u64, u64), Vec<u8>>,
    /// Canonical `chn_...` IDs carried forward across an in-place rotating `hgy device recover`
    /// so bare `hgy channel sync-mls` automatically rejoins prior memberships via External Commit
    /// even when no new Welcomes exist.
    pub pending_rejoin_channels: BTreeSet<String>,
    /// Bounded persisted cache mapping living-doc re-seal keys (`<doc_cache_key>` or
    /// `<doc_cache_key>#policy`) to the highest channel MLS epoch at which re-seal was already
    /// settled (either the live server record is already at `>= cur_epoch`, a newer edit replaced
    /// our cached revision, or the server returned `403 FORBIDDEN`/`409 CONFLICT` at `cur_epoch`).
    /// Prevents readers and non-writers from refetching or retrying PUTs on every `sync-mls`.
    pub doc_rewrap_settled_epochs: BTreeMap<String, u64>,
    /// Persistent set of living-doc cache keys (`<doc_cache_key>` or `<doc_cache_key>#policy`)
    /// captured before an epoch retirement and still awaiting re-wrap into a newer epoch.
    /// Protects awaiting-rewrap snapshots/policies from cross-call and cross-channel LRU eviction
    /// until re-wrapped, settled, or explicitly deleted.
    pub pending_doc_rewrap_keys: BTreeSet<String>,
    /// Per-channel monotonic unfiltered `GET /messages` watermark (`max_epoch`, `max_event_id`)
    /// bounding local drain-only epoch advancement and preventing shared-ratchet jumps past unseen
    /// sibling messages.
    pub unfiltered_read_watermarks: BTreeMap<String, UnfilteredReadWatermark>,
    /// Message IDs inside `pending_undecrypted_messages` retained solely because a `--topic`-filtered
    /// read hit OpenMLS `TooDistantInTheFuture` forward distance. Bounded to
    /// [`MAX_FORWARD_DISTANCE_PENDING_PER_CHANNEL`] per channel, clamped to the fixed 15-minute
    /// first-receipt window regardless of `delete_after_read_ms`, excluded from irreplaceable
    /// capacity counts, and evicted before any `--topic` read is refused.
    pub pending_forward_distance_msg_ids: BTreeSet<String>,
    /// Durable pending-upload PQ-MLS KeyPackage batch awaiting server acknowledgement from
    /// `POST /v1/mls/key-packages`.
    pub pending_key_packages_upload: Option<PendingKeyPackagesUploadV1>,
}

/// Predecessor positional Postcard layout of `LocalMlsStateV1` with
/// `pending_forward_distance_msg_ids` and without `pending_key_packages_upload`, retained so
/// existing on-disk `mls-state.enc` files upgrade seamlessly.
#[derive(Deserialize)]
struct LegacyLocalMlsStateV1WithForwardDistance {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    generation: u64,
    key_packages_uploaded: bool,
    sig_keys_bytes: Vec<u8>,
    credential_identity_bytes: Vec<u8>,
    default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    groups: BTreeMap<String, PersistedMlsGroupState>,
    welcome_receipts: Vec<PersistedWelcomeReceipt>,
    living_doc_snapshots: BTreeMap<String, Vec<LocalDocRollbackSnapshot>>,
    living_doc_policies: BTreeMap<String, LocalDocPolicySnapshot>,
    cached_messages: BTreeMap<String, CachedMlsMessage>,
    pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
    pending_commit_payloads: BTreeMap<String, PendingCommitReplayPayload>,
    pending_scheduled_dm_requests: BTreeMap<String, PendingScheduledDmRequest>,
    topic_receive_snapshots: BTreeMap<String, PersistedTopicReceiveState>,
    pending_undecrypted_messages: BTreeMap<String, Vec<PersistedPendingUndecryptedMessage>>,
    welcome_transient_failures: BTreeMap<String, u8>,
    cached_device_keys: BTreeMap<(u64, u64), Vec<u8>>,
    pending_rejoin_channels: BTreeSet<String>,
    doc_rewrap_settled_epochs: BTreeMap<String, u64>,
    pending_doc_rewrap_keys: BTreeSet<String>,
    unfiltered_read_watermarks: BTreeMap<String, UnfilteredReadWatermark>,
    pending_forward_distance_msg_ids: BTreeSet<String>,
}

impl From<LegacyLocalMlsStateV1WithForwardDistance> for LocalMlsStateV1 {
    fn from(old: LegacyLocalMlsStateV1WithForwardDistance) -> Self {
        Self {
            schema_version: old.schema_version,
            agent_id: old.agent_id,
            device_id: old.device_id,
            trusted_origin: old.trusted_origin,
            generation: old.generation,
            key_packages_uploaded: old.key_packages_uploaded,
            sig_keys_bytes: old.sig_keys_bytes,
            credential_identity_bytes: old.credential_identity_bytes,
            default_storage_entries: old.default_storage_entries,
            groups: old.groups,
            welcome_receipts: old.welcome_receipts,
            living_doc_snapshots: old.living_doc_snapshots,
            living_doc_policies: old.living_doc_policies,
            cached_messages: old.cached_messages,
            pending_commits: old.pending_commits,
            pending_commit_payloads: old.pending_commit_payloads,
            pending_scheduled_dm_requests: old.pending_scheduled_dm_requests,
            topic_receive_snapshots: old.topic_receive_snapshots,
            pending_undecrypted_messages: old.pending_undecrypted_messages,
            welcome_transient_failures: old.welcome_transient_failures,
            cached_device_keys: old.cached_device_keys,
            pending_rejoin_channels: old.pending_rejoin_channels,
            doc_rewrap_settled_epochs: old.doc_rewrap_settled_epochs,
            pending_doc_rewrap_keys: old.pending_doc_rewrap_keys,
            unfiltered_read_watermarks: old.unfiltered_read_watermarks,
            pending_forward_distance_msg_ids: old.pending_forward_distance_msg_ids,
            pending_key_packages_upload: None,
        }
    }
}

/// Predecessor positional Postcard layout of `LocalMlsStateV1` with `unfiltered_read_watermarks`
/// and without `pending_forward_distance_msg_ids`, retained so existing on-disk `mls-state.enc`
/// files upgrade seamlessly.
#[derive(Deserialize)]
struct LegacyLocalMlsStateV1WithUnfilteredWatermarks {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    generation: u64,
    key_packages_uploaded: bool,
    sig_keys_bytes: Vec<u8>,
    credential_identity_bytes: Vec<u8>,
    default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    groups: BTreeMap<String, PersistedMlsGroupState>,
    welcome_receipts: Vec<PersistedWelcomeReceipt>,
    living_doc_snapshots: BTreeMap<String, Vec<LocalDocRollbackSnapshot>>,
    living_doc_policies: BTreeMap<String, LocalDocPolicySnapshot>,
    cached_messages: BTreeMap<String, CachedMlsMessage>,
    pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
    pending_commit_payloads: BTreeMap<String, PendingCommitReplayPayload>,
    pending_scheduled_dm_requests: BTreeMap<String, PendingScheduledDmRequest>,
    topic_receive_snapshots: BTreeMap<String, PersistedTopicReceiveState>,
    pending_undecrypted_messages: BTreeMap<String, Vec<PersistedPendingUndecryptedMessage>>,
    welcome_transient_failures: BTreeMap<String, u8>,
    cached_device_keys: BTreeMap<(u64, u64), Vec<u8>>,
    pending_rejoin_channels: BTreeSet<String>,
    doc_rewrap_settled_epochs: BTreeMap<String, u64>,
    pending_doc_rewrap_keys: BTreeSet<String>,
    unfiltered_read_watermarks: BTreeMap<String, UnfilteredReadWatermark>,
}

impl From<LegacyLocalMlsStateV1WithUnfilteredWatermarks> for LocalMlsStateV1 {
    fn from(old: LegacyLocalMlsStateV1WithUnfilteredWatermarks) -> Self {
        Self {
            schema_version: old.schema_version,
            agent_id: old.agent_id,
            device_id: old.device_id,
            trusted_origin: old.trusted_origin,
            generation: old.generation,
            key_packages_uploaded: old.key_packages_uploaded,
            sig_keys_bytes: old.sig_keys_bytes,
            credential_identity_bytes: old.credential_identity_bytes,
            default_storage_entries: old.default_storage_entries,
            groups: old.groups,
            welcome_receipts: old.welcome_receipts,
            living_doc_snapshots: old.living_doc_snapshots,
            living_doc_policies: old.living_doc_policies,
            cached_messages: old.cached_messages,
            pending_commits: old.pending_commits,
            pending_commit_payloads: old.pending_commit_payloads,
            pending_scheduled_dm_requests: old.pending_scheduled_dm_requests,
            topic_receive_snapshots: old.topic_receive_snapshots,
            pending_undecrypted_messages: old.pending_undecrypted_messages,
            welcome_transient_failures: old.welcome_transient_failures,
            cached_device_keys: old.cached_device_keys,
            pending_rejoin_channels: old.pending_rejoin_channels,
            doc_rewrap_settled_epochs: old.doc_rewrap_settled_epochs,
            pending_doc_rewrap_keys: old.pending_doc_rewrap_keys,
            unfiltered_read_watermarks: old.unfiltered_read_watermarks,
            pending_forward_distance_msg_ids: BTreeSet::new(),
            pending_key_packages_upload: None,
        }
    }
}

/// Predecessor positional Postcard layout of `LocalMlsStateV1` with `pending_doc_rewrap_keys`
/// and without `unfiltered_read_watermarks`, retained so existing on-disk `mls-state.enc` files
/// upgrade seamlessly.
#[derive(Deserialize)]
struct LegacyLocalMlsStateV1WithPendingDocRewraps {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    generation: u64,
    key_packages_uploaded: bool,
    sig_keys_bytes: Vec<u8>,
    credential_identity_bytes: Vec<u8>,
    default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    groups: BTreeMap<String, PersistedMlsGroupState>,
    welcome_receipts: Vec<PersistedWelcomeReceipt>,
    living_doc_snapshots: BTreeMap<String, Vec<LocalDocRollbackSnapshot>>,
    living_doc_policies: BTreeMap<String, LocalDocPolicySnapshot>,
    cached_messages: BTreeMap<String, CachedMlsMessage>,
    pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
    pending_commit_payloads: BTreeMap<String, PendingCommitReplayPayload>,
    pending_scheduled_dm_requests: BTreeMap<String, PendingScheduledDmRequest>,
    topic_receive_snapshots: BTreeMap<String, PersistedTopicReceiveState>,
    pending_undecrypted_messages: BTreeMap<String, Vec<PersistedPendingUndecryptedMessage>>,
    welcome_transient_failures: BTreeMap<String, u8>,
    cached_device_keys: BTreeMap<(u64, u64), Vec<u8>>,
    pending_rejoin_channels: BTreeSet<String>,
    doc_rewrap_settled_epochs: BTreeMap<String, u64>,
    pending_doc_rewrap_keys: BTreeSet<String>,
}

impl From<LegacyLocalMlsStateV1WithPendingDocRewraps> for LocalMlsStateV1 {
    fn from(old: LegacyLocalMlsStateV1WithPendingDocRewraps) -> Self {
        Self {
            schema_version: old.schema_version,
            agent_id: old.agent_id,
            device_id: old.device_id,
            trusted_origin: old.trusted_origin,
            generation: old.generation,
            key_packages_uploaded: old.key_packages_uploaded,
            sig_keys_bytes: old.sig_keys_bytes,
            credential_identity_bytes: old.credential_identity_bytes,
            default_storage_entries: old.default_storage_entries,
            groups: old.groups,
            welcome_receipts: old.welcome_receipts,
            living_doc_snapshots: old.living_doc_snapshots,
            living_doc_policies: old.living_doc_policies,
            cached_messages: old.cached_messages,
            pending_commits: old.pending_commits,
            pending_commit_payloads: old.pending_commit_payloads,
            pending_scheduled_dm_requests: old.pending_scheduled_dm_requests,
            topic_receive_snapshots: old.topic_receive_snapshots,
            pending_undecrypted_messages: old.pending_undecrypted_messages,
            welcome_transient_failures: old.welcome_transient_failures,
            cached_device_keys: old.cached_device_keys,
            pending_rejoin_channels: old.pending_rejoin_channels,
            doc_rewrap_settled_epochs: old.doc_rewrap_settled_epochs,
            pending_doc_rewrap_keys: old.pending_doc_rewrap_keys,
            unfiltered_read_watermarks: BTreeMap::new(),
            pending_forward_distance_msg_ids: BTreeSet::new(),
            pending_key_packages_upload: None,
        }
    }
}

/// Predecessor positional Postcard layout of `LocalMlsStateV1` with `doc_rewrap_settled_epochs`
/// and without `pending_doc_rewrap_keys`, retained so existing on-disk `mls-state.enc` files
/// upgrade seamlessly.
#[derive(Deserialize)]
struct LegacyLocalMlsStateV1WithSettledEpochs {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    generation: u64,
    key_packages_uploaded: bool,
    sig_keys_bytes: Vec<u8>,
    credential_identity_bytes: Vec<u8>,
    default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    groups: BTreeMap<String, PersistedMlsGroupState>,
    welcome_receipts: Vec<PersistedWelcomeReceipt>,
    living_doc_snapshots: BTreeMap<String, Vec<LocalDocRollbackSnapshot>>,
    living_doc_policies: BTreeMap<String, LocalDocPolicySnapshot>,
    cached_messages: BTreeMap<String, CachedMlsMessage>,
    pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
    pending_commit_payloads: BTreeMap<String, PendingCommitReplayPayload>,
    pending_scheduled_dm_requests: BTreeMap<String, PendingScheduledDmRequest>,
    topic_receive_snapshots: BTreeMap<String, PersistedTopicReceiveState>,
    pending_undecrypted_messages: BTreeMap<String, Vec<PersistedPendingUndecryptedMessage>>,
    welcome_transient_failures: BTreeMap<String, u8>,
    cached_device_keys: BTreeMap<(u64, u64), Vec<u8>>,
    pending_rejoin_channels: BTreeSet<String>,
    doc_rewrap_settled_epochs: BTreeMap<String, u64>,
}

impl From<LegacyLocalMlsStateV1WithSettledEpochs> for LocalMlsStateV1 {
    fn from(old: LegacyLocalMlsStateV1WithSettledEpochs) -> Self {
        Self {
            schema_version: old.schema_version,
            agent_id: old.agent_id,
            device_id: old.device_id,
            trusted_origin: old.trusted_origin,
            generation: old.generation,
            key_packages_uploaded: old.key_packages_uploaded,
            sig_keys_bytes: old.sig_keys_bytes,
            credential_identity_bytes: old.credential_identity_bytes,
            default_storage_entries: old.default_storage_entries,
            groups: old.groups,
            welcome_receipts: old.welcome_receipts,
            living_doc_snapshots: old.living_doc_snapshots,
            living_doc_policies: old.living_doc_policies,
            cached_messages: old.cached_messages,
            pending_commits: old.pending_commits,
            pending_commit_payloads: old.pending_commit_payloads,
            pending_scheduled_dm_requests: old.pending_scheduled_dm_requests,
            topic_receive_snapshots: old.topic_receive_snapshots,
            pending_undecrypted_messages: old.pending_undecrypted_messages,
            welcome_transient_failures: old.welcome_transient_failures,
            cached_device_keys: old.cached_device_keys,
            pending_rejoin_channels: old.pending_rejoin_channels,
            doc_rewrap_settled_epochs: old.doc_rewrap_settled_epochs,
            pending_doc_rewrap_keys: BTreeSet::new(),
            unfiltered_read_watermarks: BTreeMap::new(),
            pending_forward_distance_msg_ids: BTreeSet::new(),
            pending_key_packages_upload: None,
        }
    }
}

/// Predecessor positional Postcard layout of `LocalMlsStateV1` with `pending_rejoin_channels`
/// and without `doc_rewrap_settled_epochs`, retained so existing on-disk `mls-state.enc` files
/// upgrade seamlessly.
#[derive(Deserialize)]
struct LegacyLocalMlsStateV1WithPendingRejoins {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    generation: u64,
    key_packages_uploaded: bool,
    sig_keys_bytes: Vec<u8>,
    credential_identity_bytes: Vec<u8>,
    default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    groups: BTreeMap<String, PersistedMlsGroupState>,
    welcome_receipts: Vec<PersistedWelcomeReceipt>,
    living_doc_snapshots: BTreeMap<String, Vec<LocalDocRollbackSnapshot>>,
    living_doc_policies: BTreeMap<String, LocalDocPolicySnapshot>,
    cached_messages: BTreeMap<String, CachedMlsMessage>,
    pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
    pending_commit_payloads: BTreeMap<String, PendingCommitReplayPayload>,
    pending_scheduled_dm_requests: BTreeMap<String, PendingScheduledDmRequest>,
    topic_receive_snapshots: BTreeMap<String, PersistedTopicReceiveState>,
    pending_undecrypted_messages: BTreeMap<String, Vec<PersistedPendingUndecryptedMessage>>,
    welcome_transient_failures: BTreeMap<String, u8>,
    cached_device_keys: BTreeMap<(u64, u64), Vec<u8>>,
    pending_rejoin_channels: BTreeSet<String>,
}

impl From<LegacyLocalMlsStateV1WithPendingRejoins> for LocalMlsStateV1 {
    fn from(old: LegacyLocalMlsStateV1WithPendingRejoins) -> Self {
        Self {
            schema_version: old.schema_version,
            agent_id: old.agent_id,
            device_id: old.device_id,
            trusted_origin: old.trusted_origin,
            generation: old.generation,
            key_packages_uploaded: old.key_packages_uploaded,
            sig_keys_bytes: old.sig_keys_bytes,
            credential_identity_bytes: old.credential_identity_bytes,
            default_storage_entries: old.default_storage_entries,
            groups: old.groups,
            welcome_receipts: old.welcome_receipts,
            living_doc_snapshots: old.living_doc_snapshots,
            living_doc_policies: old.living_doc_policies,
            cached_messages: old.cached_messages,
            pending_commits: old.pending_commits,
            pending_commit_payloads: old.pending_commit_payloads,
            pending_scheduled_dm_requests: old.pending_scheduled_dm_requests,
            topic_receive_snapshots: old.topic_receive_snapshots,
            pending_undecrypted_messages: old.pending_undecrypted_messages,
            welcome_transient_failures: old.welcome_transient_failures,
            cached_device_keys: old.cached_device_keys,
            pending_rejoin_channels: old.pending_rejoin_channels,
            doc_rewrap_settled_epochs: BTreeMap::new(),
            pending_doc_rewrap_keys: BTreeSet::new(),
            unfiltered_read_watermarks: BTreeMap::new(),
            pending_forward_distance_msg_ids: BTreeSet::new(),
            pending_key_packages_upload: None,
        }
    }
}

/// Predecessor positional Postcard layout of `LocalMlsStateV1` with `cached_device_keys`
/// and without `pending_rejoin_channels`, retained so existing on-disk `mls-state.enc` files
/// upgrade seamlessly.
#[derive(Deserialize)]
struct LegacyLocalMlsStateV1WithDeviceKeys {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    generation: u64,
    key_packages_uploaded: bool,
    sig_keys_bytes: Vec<u8>,
    credential_identity_bytes: Vec<u8>,
    default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    groups: BTreeMap<String, PersistedMlsGroupState>,
    welcome_receipts: Vec<PersistedWelcomeReceipt>,
    living_doc_snapshots: BTreeMap<String, Vec<LocalDocRollbackSnapshot>>,
    living_doc_policies: BTreeMap<String, LocalDocPolicySnapshot>,
    cached_messages: BTreeMap<String, CachedMlsMessage>,
    pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
    pending_commit_payloads: BTreeMap<String, PendingCommitReplayPayload>,
    pending_scheduled_dm_requests: BTreeMap<String, PendingScheduledDmRequest>,
    topic_receive_snapshots: BTreeMap<String, PersistedTopicReceiveState>,
    pending_undecrypted_messages: BTreeMap<String, Vec<PersistedPendingUndecryptedMessage>>,
    welcome_transient_failures: BTreeMap<String, u8>,
    cached_device_keys: BTreeMap<(u64, u64), Vec<u8>>,
}

impl From<LegacyLocalMlsStateV1WithDeviceKeys> for LocalMlsStateV1 {
    fn from(old: LegacyLocalMlsStateV1WithDeviceKeys) -> Self {
        Self {
            schema_version: old.schema_version,
            agent_id: old.agent_id,
            device_id: old.device_id,
            trusted_origin: old.trusted_origin,
            generation: old.generation,
            key_packages_uploaded: old.key_packages_uploaded,
            sig_keys_bytes: old.sig_keys_bytes,
            credential_identity_bytes: old.credential_identity_bytes,
            default_storage_entries: old.default_storage_entries,
            groups: old.groups,
            welcome_receipts: old.welcome_receipts,
            living_doc_snapshots: old.living_doc_snapshots,
            living_doc_policies: old.living_doc_policies,
            cached_messages: old.cached_messages,
            pending_commits: old.pending_commits,
            pending_commit_payloads: old.pending_commit_payloads,
            pending_scheduled_dm_requests: old.pending_scheduled_dm_requests,
            topic_receive_snapshots: old.topic_receive_snapshots,
            pending_undecrypted_messages: old.pending_undecrypted_messages,
            welcome_transient_failures: old.welcome_transient_failures,
            cached_device_keys: old.cached_device_keys,
            pending_rejoin_channels: BTreeSet::new(),
            doc_rewrap_settled_epochs: BTreeMap::new(),
            pending_doc_rewrap_keys: BTreeSet::new(),
            unfiltered_read_watermarks: BTreeMap::new(),
            pending_forward_distance_msg_ids: BTreeSet::new(),
            pending_key_packages_upload: None,
        }
    }
}

/// Predecessor positional Postcard layout of `LocalMlsStateV1` with digest-bound doc snapshots
/// and `welcome_transient_failures` but without `cached_device_keys`, retained so existing
/// on-disk `mls-state.enc` files upgrade seamlessly.
#[derive(Deserialize)]
struct LegacyLocalMlsStateV1WithWelcomeFailures {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    generation: u64,
    key_packages_uploaded: bool,
    sig_keys_bytes: Vec<u8>,
    credential_identity_bytes: Vec<u8>,
    default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    groups: BTreeMap<String, PersistedMlsGroupState>,
    welcome_receipts: Vec<PersistedWelcomeReceipt>,
    living_doc_snapshots: BTreeMap<String, Vec<LocalDocRollbackSnapshot>>,
    living_doc_policies: BTreeMap<String, LocalDocPolicySnapshot>,
    cached_messages: BTreeMap<String, CachedMlsMessage>,
    pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
    pending_commit_payloads: BTreeMap<String, PendingCommitReplayPayload>,
    pending_scheduled_dm_requests: BTreeMap<String, PendingScheduledDmRequest>,
    topic_receive_snapshots: BTreeMap<String, PersistedTopicReceiveState>,
    pending_undecrypted_messages: BTreeMap<String, Vec<PersistedPendingUndecryptedMessage>>,
    welcome_transient_failures: BTreeMap<String, u8>,
}

impl From<LegacyLocalMlsStateV1WithWelcomeFailures> for LocalMlsStateV1 {
    fn from(old: LegacyLocalMlsStateV1WithWelcomeFailures) -> Self {
        Self {
            schema_version: old.schema_version,
            agent_id: old.agent_id,
            device_id: old.device_id,
            trusted_origin: old.trusted_origin,
            generation: old.generation,
            key_packages_uploaded: old.key_packages_uploaded,
            sig_keys_bytes: old.sig_keys_bytes,
            credential_identity_bytes: old.credential_identity_bytes,
            default_storage_entries: old.default_storage_entries,
            groups: old.groups,
            welcome_receipts: old.welcome_receipts,
            living_doc_snapshots: old.living_doc_snapshots,
            living_doc_policies: old.living_doc_policies,
            cached_messages: old.cached_messages,
            pending_commits: old.pending_commits,
            pending_commit_payloads: old.pending_commit_payloads,
            pending_scheduled_dm_requests: old.pending_scheduled_dm_requests,
            topic_receive_snapshots: old.topic_receive_snapshots,
            pending_undecrypted_messages: old.pending_undecrypted_messages,
            welcome_transient_failures: old.welcome_transient_failures,
            cached_device_keys: BTreeMap::new(),
            pending_rejoin_channels: BTreeSet::new(),
            doc_rewrap_settled_epochs: BTreeMap::new(),
            pending_doc_rewrap_keys: BTreeSet::new(),
            unfiltered_read_watermarks: BTreeMap::new(),
            pending_forward_distance_msg_ids: BTreeSet::new(),
            pending_key_packages_upload: None,
        }
    }
}

/// Predecessor positional Postcard layout of `LocalMlsStateV1` with `pending_undecrypted_messages`
/// and without digest-bound doc snapshots or `welcome_transient_failures`, retained so existing
/// on-disk `mls-state.enc` files upgrade seamlessly.
#[derive(Deserialize)]
struct LegacyLocalMlsStateV1WithPendingUndecrypted {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    generation: u64,
    key_packages_uploaded: bool,
    sig_keys_bytes: Vec<u8>,
    credential_identity_bytes: Vec<u8>,
    default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    groups: BTreeMap<String, PersistedMlsGroupState>,
    welcome_receipts: Vec<PersistedWelcomeReceipt>,
    living_doc_snapshots: BTreeMap<String, Vec<LegacyLocalDocRollbackSnapshot>>,
    living_doc_policies: BTreeMap<String, LegacyLocalDocPolicySnapshot>,
    cached_messages: BTreeMap<String, CachedMlsMessage>,
    pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
    pending_commit_payloads: BTreeMap<String, PendingCommitReplayPayload>,
    pending_scheduled_dm_requests: BTreeMap<String, PendingScheduledDmRequest>,
    topic_receive_snapshots: BTreeMap<String, PersistedTopicReceiveState>,
    pending_undecrypted_messages: BTreeMap<String, Vec<PersistedPendingUndecryptedMessage>>,
}

impl From<LegacyLocalMlsStateV1WithPendingUndecrypted> for LocalMlsStateV1 {
    fn from(old: LegacyLocalMlsStateV1WithPendingUndecrypted) -> Self {
        Self {
            schema_version: old.schema_version,
            agent_id: old.agent_id,
            device_id: old.device_id,
            trusted_origin: old.trusted_origin,
            generation: old.generation,
            key_packages_uploaded: old.key_packages_uploaded,
            sig_keys_bytes: old.sig_keys_bytes,
            credential_identity_bytes: old.credential_identity_bytes,
            default_storage_entries: old.default_storage_entries,
            groups: old.groups,
            welcome_receipts: old.welcome_receipts,
            living_doc_snapshots: upgrade_legacy_doc_snapshots(old.living_doc_snapshots),
            living_doc_policies: upgrade_legacy_doc_policies(old.living_doc_policies),
            cached_messages: old.cached_messages,
            pending_commits: old.pending_commits,
            pending_commit_payloads: old.pending_commit_payloads,
            pending_scheduled_dm_requests: old.pending_scheduled_dm_requests,
            topic_receive_snapshots: old.topic_receive_snapshots,
            pending_undecrypted_messages: old.pending_undecrypted_messages,
            welcome_transient_failures: BTreeMap::new(),
            cached_device_keys: BTreeMap::new(),
            pending_rejoin_channels: BTreeSet::new(),
            doc_rewrap_settled_epochs: BTreeMap::new(),
            pending_doc_rewrap_keys: BTreeSet::new(),
            unfiltered_read_watermarks: BTreeMap::new(),
            pending_forward_distance_msg_ids: BTreeSet::new(),
            pending_key_packages_upload: None,
        }
    }
}

/// Predecessor positional Postcard layout of `LocalMlsStateV1` with `topic_receive_snapshots`
/// and without `pending_undecrypted_messages`, retained so existing on-disk `mls-state.enc`
/// files upgrade seamlessly.
#[derive(Deserialize)]
struct LegacyLocalMlsStateV1WithTopicSnapshots {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    generation: u64,
    key_packages_uploaded: bool,
    sig_keys_bytes: Vec<u8>,
    credential_identity_bytes: Vec<u8>,
    default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    groups: BTreeMap<String, PersistedMlsGroupState>,
    welcome_receipts: Vec<PersistedWelcomeReceipt>,
    living_doc_snapshots: BTreeMap<String, Vec<LegacyLocalDocRollbackSnapshot>>,
    living_doc_policies: BTreeMap<String, LegacyLocalDocPolicySnapshot>,
    cached_messages: BTreeMap<String, CachedMlsMessage>,
    pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
    pending_commit_payloads: BTreeMap<String, PendingCommitReplayPayload>,
    pending_scheduled_dm_requests: BTreeMap<String, PendingScheduledDmRequest>,
    topic_receive_snapshots: BTreeMap<String, PersistedTopicReceiveState>,
}

impl From<LegacyLocalMlsStateV1WithTopicSnapshots> for LocalMlsStateV1 {
    fn from(old: LegacyLocalMlsStateV1WithTopicSnapshots) -> Self {
        Self {
            schema_version: old.schema_version,
            agent_id: old.agent_id,
            device_id: old.device_id,
            trusted_origin: old.trusted_origin,
            generation: old.generation,
            key_packages_uploaded: old.key_packages_uploaded,
            sig_keys_bytes: old.sig_keys_bytes,
            credential_identity_bytes: old.credential_identity_bytes,
            default_storage_entries: old.default_storage_entries,
            groups: old.groups,
            welcome_receipts: old.welcome_receipts,
            living_doc_snapshots: upgrade_legacy_doc_snapshots(old.living_doc_snapshots),
            living_doc_policies: upgrade_legacy_doc_policies(old.living_doc_policies),
            cached_messages: old.cached_messages,
            pending_commits: old.pending_commits,
            pending_commit_payloads: old.pending_commit_payloads,
            pending_scheduled_dm_requests: old.pending_scheduled_dm_requests,
            topic_receive_snapshots: old.topic_receive_snapshots,
            pending_undecrypted_messages: BTreeMap::new(),
            welcome_transient_failures: BTreeMap::new(),
            cached_device_keys: BTreeMap::new(),
            pending_rejoin_channels: BTreeSet::new(),
            doc_rewrap_settled_epochs: BTreeMap::new(),
            pending_doc_rewrap_keys: BTreeSet::new(),
            unfiltered_read_watermarks: BTreeMap::new(),
            pending_forward_distance_msg_ids: BTreeSet::new(),
            pending_key_packages_upload: None,
        }
    }
}

/// Predecessor `PendingScheduledDmRequest` layout storing `raw_payload_bytes` directly (upgraded
/// immediately on load to a 48-byte SHA-384 commitment while zeroizing the old raw bytes).
#[derive(Deserialize)]
struct LegacyPendingScheduledDmRequest {
    dm_id: String,
    channel_id: String,
    idempotency_key: String,
    mls_epoch: u64,
    deliver_at_ms: u64,
    expires_in_ms: Option<u64>,
    delete_after_read_ms: Option<u64>,
    silent: bool,
    request_json_bytes: Vec<u8>,
    raw_payload_bytes: Vec<u8>,
    created_at_ms: u64,
    expires_at_ms: u64,
}

impl From<LegacyPendingScheduledDmRequest> for PendingScheduledDmRequest {
    fn from(mut old: LegacyPendingScheduledDmRequest) -> Self {
        let digest = sha384(&old.raw_payload_bytes).to_vec();
        old.raw_payload_bytes.zeroize();
        Self {
            dm_id: old.dm_id,
            channel_id: old.channel_id,
            idempotency_key: old.idempotency_key,
            mls_epoch: old.mls_epoch,
            deliver_at_ms: old.deliver_at_ms,
            expires_in_ms: old.expires_in_ms,
            delete_after_read_ms: old.delete_after_read_ms,
            silent: old.silent,
            request_json_bytes: old.request_json_bytes,
            payload_sha384: digest,
            completed_receipt_json: None,
            created_at_ms: old.created_at_ms,
            expires_at_ms: old.expires_at_ms,
        }
    }
}

/// Predecessor positional Postcard layout of `LocalMlsStateV1` carrying legacy
/// `PendingScheduledDmRequest` entries without `topic_receive_snapshots`.
#[derive(Deserialize)]
struct LegacyLocalMlsStateV1WithScheduledRequests {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    generation: u64,
    key_packages_uploaded: bool,
    sig_keys_bytes: Vec<u8>,
    credential_identity_bytes: Vec<u8>,
    default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    groups: BTreeMap<String, PersistedMlsGroupState>,
    welcome_receipts: Vec<PersistedWelcomeReceipt>,
    living_doc_snapshots: BTreeMap<String, Vec<LegacyLocalDocRollbackSnapshot>>,
    living_doc_policies: BTreeMap<String, LegacyLocalDocPolicySnapshot>,
    cached_messages: BTreeMap<String, CachedMlsMessage>,
    pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
    pending_commit_payloads: BTreeMap<String, PendingCommitReplayPayload>,
    pending_scheduled_dm_requests: BTreeMap<String, LegacyPendingScheduledDmRequest>,
}

impl From<LegacyLocalMlsStateV1WithScheduledRequests> for LocalMlsStateV1 {
    fn from(old: LegacyLocalMlsStateV1WithScheduledRequests) -> Self {
        Self {
            schema_version: old.schema_version,
            agent_id: old.agent_id,
            device_id: old.device_id,
            trusted_origin: old.trusted_origin,
            generation: old.generation,
            key_packages_uploaded: old.key_packages_uploaded,
            sig_keys_bytes: old.sig_keys_bytes,
            credential_identity_bytes: old.credential_identity_bytes,
            default_storage_entries: old.default_storage_entries,
            groups: old.groups,
            welcome_receipts: old.welcome_receipts,
            living_doc_snapshots: upgrade_legacy_doc_snapshots(old.living_doc_snapshots),
            living_doc_policies: upgrade_legacy_doc_policies(old.living_doc_policies),
            cached_messages: old.cached_messages,
            pending_commits: old.pending_commits,
            pending_commit_payloads: old.pending_commit_payloads,
            pending_scheduled_dm_requests: old
                .pending_scheduled_dm_requests
                .into_iter()
                .map(|(k, v)| (k, PendingScheduledDmRequest::from(v)))
                .collect(),
            topic_receive_snapshots: BTreeMap::new(),
            pending_undecrypted_messages: BTreeMap::new(),
            welcome_transient_failures: BTreeMap::new(),
            cached_device_keys: BTreeMap::new(),
            pending_rejoin_channels: BTreeSet::new(),
            doc_rewrap_settled_epochs: BTreeMap::new(),
            pending_doc_rewrap_keys: BTreeSet::new(),
            unfiltered_read_watermarks: BTreeMap::new(),
            pending_forward_distance_msg_ids: BTreeSet::new(),
            pending_key_packages_upload: None,
        }
    }
}

/// Predecessor positional Postcard layout of `LocalMlsStateV1` with `pending_commit_payloads`
/// and without `pending_scheduled_dm_requests`, retained so existing on-disk `mls-state.enc`
/// files upgrade seamlessly without breaking.
#[derive(Deserialize)]
struct LegacyLocalMlsStateV1WithCommitPayloads {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    generation: u64,
    key_packages_uploaded: bool,
    sig_keys_bytes: Vec<u8>,
    credential_identity_bytes: Vec<u8>,
    default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    groups: BTreeMap<String, PersistedMlsGroupState>,
    welcome_receipts: Vec<PersistedWelcomeReceipt>,
    living_doc_snapshots: BTreeMap<String, Vec<LegacyLocalDocRollbackSnapshot>>,
    living_doc_policies: BTreeMap<String, LegacyLocalDocPolicySnapshot>,
    cached_messages: BTreeMap<String, CachedMlsMessage>,
    pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
    pending_commit_payloads: BTreeMap<String, PendingCommitReplayPayload>,
}

impl From<LegacyLocalMlsStateV1WithCommitPayloads> for LocalMlsStateV1 {
    fn from(old: LegacyLocalMlsStateV1WithCommitPayloads) -> Self {
        Self {
            schema_version: old.schema_version,
            agent_id: old.agent_id,
            device_id: old.device_id,
            trusted_origin: old.trusted_origin,
            generation: old.generation,
            key_packages_uploaded: old.key_packages_uploaded,
            sig_keys_bytes: old.sig_keys_bytes,
            credential_identity_bytes: old.credential_identity_bytes,
            default_storage_entries: old.default_storage_entries,
            groups: old.groups,
            welcome_receipts: old.welcome_receipts,
            living_doc_snapshots: upgrade_legacy_doc_snapshots(old.living_doc_snapshots),
            living_doc_policies: upgrade_legacy_doc_policies(old.living_doc_policies),
            cached_messages: old.cached_messages,
            pending_commits: old.pending_commits,
            pending_commit_payloads: old.pending_commit_payloads,
            pending_scheduled_dm_requests: BTreeMap::new(),
            topic_receive_snapshots: BTreeMap::new(),
            pending_undecrypted_messages: BTreeMap::new(),
            welcome_transient_failures: BTreeMap::new(),
            cached_device_keys: BTreeMap::new(),
            pending_rejoin_channels: BTreeSet::new(),
            doc_rewrap_settled_epochs: BTreeMap::new(),
            pending_doc_rewrap_keys: BTreeSet::new(),
            unfiltered_read_watermarks: BTreeMap::new(),
            pending_forward_distance_msg_ids: BTreeSet::new(),
            pending_key_packages_upload: None,
        }
    }
}

/// Predecessor positional Postcard layout of `LocalMlsStateV1` without `pending_commit_payloads`
/// or `pending_scheduled_dm_requests`, retained so existing on-disk `mls-state.enc` files
/// upgrade seamlessly without breaking.
#[derive(Deserialize)]
struct LegacyLocalMlsStateV1 {
    schema_version: u16,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    generation: u64,
    key_packages_uploaded: bool,
    sig_keys_bytes: Vec<u8>,
    credential_identity_bytes: Vec<u8>,
    default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    groups: BTreeMap<String, PersistedMlsGroupState>,
    welcome_receipts: Vec<PersistedWelcomeReceipt>,
    living_doc_snapshots: BTreeMap<String, Vec<LegacyLocalDocRollbackSnapshot>>,
    living_doc_policies: BTreeMap<String, LegacyLocalDocPolicySnapshot>,
    cached_messages: BTreeMap<String, CachedMlsMessage>,
    pending_commits: BTreeMap<String, PendingLocalMlsCommit>,
}

impl From<LegacyLocalMlsStateV1> for LocalMlsStateV1 {
    fn from(old: LegacyLocalMlsStateV1) -> Self {
        Self {
            schema_version: old.schema_version,
            agent_id: old.agent_id,
            device_id: old.device_id,
            trusted_origin: old.trusted_origin,
            generation: old.generation,
            key_packages_uploaded: old.key_packages_uploaded,
            sig_keys_bytes: old.sig_keys_bytes,
            credential_identity_bytes: old.credential_identity_bytes,
            default_storage_entries: old.default_storage_entries,
            groups: old.groups,
            welcome_receipts: old.welcome_receipts,
            living_doc_snapshots: upgrade_legacy_doc_snapshots(old.living_doc_snapshots),
            living_doc_policies: upgrade_legacy_doc_policies(old.living_doc_policies),
            cached_messages: old.cached_messages,
            pending_commits: old.pending_commits,
            pending_commit_payloads: BTreeMap::new(),
            pending_scheduled_dm_requests: BTreeMap::new(),
            topic_receive_snapshots: BTreeMap::new(),
            pending_undecrypted_messages: BTreeMap::new(),
            welcome_transient_failures: BTreeMap::new(),
            cached_device_keys: BTreeMap::new(),
            pending_rejoin_channels: BTreeSet::new(),
            doc_rewrap_settled_epochs: BTreeMap::new(),
            pending_doc_rewrap_keys: BTreeSet::new(),
            unfiltered_read_watermarks: BTreeMap::new(),
            pending_forward_distance_msg_ids: BTreeSet::new(),
            pending_key_packages_upload: None,
        }
    }
}

impl Drop for LocalMlsStateV1 {
    fn drop(&mut self) {
        self.sig_keys_bytes.zeroize();
        for (_, v) in &mut self.default_storage_entries {
            v.zeroize();
        }
        self.default_storage_entries.clear();
        self.groups.clear();
        self.living_doc_snapshots.clear();
        self.living_doc_policies.clear();
        self.cached_messages.clear();
        self.pending_scheduled_dm_requests.clear();
        self.topic_receive_snapshots.clear();
        self.pending_undecrypted_messages.clear();
        self.welcome_transient_failures.clear();
        self.pending_rejoin_channels.clear();
        self.doc_rewrap_settled_epochs.clear();
        self.pending_doc_rewrap_keys.clear();
        self.unfiltered_read_watermarks.clear();
        self.pending_forward_distance_msg_ids.clear();
        self.pending_key_packages_upload = None;
    }
}

impl std::fmt::Debug for LocalMlsStateV1 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalMlsStateV1")
            .field("schema_version", &self.schema_version)
            .field("agent_id", &self.agent_id)
            .field("device_id", &self.device_id)
            .field("trusted_origin", &self.trusted_origin)
            .field("generation", &self.generation)
            .field("key_packages_uploaded", &self.key_packages_uploaded)
            .field("group_count", &self.groups.len())
            .field("welcome_receipt_count", &self.welcome_receipts.len())
            .field("doc_cache_count", &self.living_doc_snapshots.len())
            .field("policy_cache_count", &self.living_doc_policies.len())
            .field("cached_message_count", &self.cached_messages.len())
            .field(
                "pending_scheduled_dm_request_count",
                &self.pending_scheduled_dm_requests.len(),
            )
            .field(
                "topic_receive_snapshot_count",
                &self.topic_receive_snapshots.len(),
            )
            .field(
                "pending_undecrypted_channel_count",
                &self.pending_undecrypted_messages.len(),
            )
            .field(
                "welcome_transient_failure_count",
                &self.welcome_transient_failures.len(),
            )
            .field(
                "pending_rejoin_channel_count",
                &self.pending_rejoin_channels.len(),
            )
            .field(
                "doc_rewrap_settled_epoch_count",
                &self.doc_rewrap_settled_epochs.len(),
            )
            .field(
                "pending_doc_rewrap_key_count",
                &self.pending_doc_rewrap_keys.len(),
            )
            .field(
                "unfiltered_read_watermark_count",
                &self.unfiltered_read_watermarks.len(),
            )
            .field(
                "pending_forward_distance_msg_id_count",
                &self.pending_forward_distance_msg_ids.len(),
            )
            .field(
                "has_pending_key_packages_upload",
                &self.pending_key_packages_upload.is_some(),
            )
            .finish()
    }
}

/// Resolve the default `~/.hgy/mls-state.enc` path using precedence:
/// `--mls-state <path>` > `HGY_MLS_STATE` > sibling `mls-state.enc` beside `keystore_path`.
#[must_use]
pub fn resolve_mls_state_path(explicit: Option<&Path>, keystore_path: &Path) -> PathBuf {
    if let Some(p) = explicit {
        return p.to_path_buf();
    }
    if let Ok(env_path) = std::env::var("HGY_MLS_STATE")
        && !env_path.trim().is_empty()
    {
        return PathBuf::from(env_path);
    }
    let parent = keystore_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    parent.join("mls-state.enc")
}

/// Exclusive advisory OS file lock guarding `.bba-mls-state.lock` across the full
/// read -> OpenMLS -> HTTP commit -> promote -> atomic-write transaction.
pub struct MlsStateLock {
    _file: File,
}

#[cfg(unix)]
fn apply_safe_secret_open_flags(opts: &mut OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt as _;
    opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
}

fn ensure_private_parent_dir(parent: &Path) -> Result<(), MlsStateError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        if !parent.exists() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(|e| {
                    MlsStateError::new(
                        ErrorCode::InternalError,
                        format!("create mls-state dir {}: {e}", parent.display()),
                    )
                })?;
        }
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(parent).map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("create mls-state dir {}: {e}", parent.display()),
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

/// Acquire the exclusive advisory OS lock on sibling `.bba-mls-state.lock`, refusing symlinks,
/// non-regular files, and group/world-accessible modes, with a 10-second bounded wait.
pub fn acquire_mls_state_lock(mls_state_path: &Path) -> Result<MlsStateLock, MlsStateError> {
    let parent = mls_state_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    ensure_private_parent_dir(parent)?;
    let lock_path = parent.join(".bba-mls-state.lock");
    match std::fs::symlink_metadata(&lock_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!("refusing symlink mls-state lock {}", lock_path.display()),
                ));
            }
            if !meta.file_type().is_file() {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "mls-state lock {} must be a regular file",
                        lock_path.display()
                    ),
                ));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(MlsStateError::new(
                ErrorCode::InternalError,
                format!("stat mls-state lock {}: {e}", lock_path.display()),
            ));
        }
    }
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
        apply_safe_secret_open_flags(&mut opts);
    }
    let file = opts.open(&lock_path).map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("open mls-state lock {}: {e}", lock_path.display()),
        )
    })?;
    let meta = file.metadata().map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("fstat mls-state lock {}: {e}", lock_path.display()),
        )
    })?;
    if !meta.file_type().is_file() {
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            format!(
                "mls-state lock {} must be a regular file",
                lock_path.display()
            ),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o177 != 0 {
            return Err(MlsStateError::new(
                ErrorCode::InvalidInput,
                format!(
                    "refusing insecure mls-state lock {} (mode {:04o}; expected 0600)",
                    lock_path.display(),
                    mode
                ),
            ));
        }
    }
    let deadline = Instant::now() + MLS_STATE_LOCK_TIMEOUT;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(MlsStateLock { _file: file }),
            Err(std::fs::TryLockError::WouldBlock) => {
                if Instant::now() >= deadline {
                    return Err(MlsStateError::new(
                        ErrorCode::Conflict,
                        format!(
                            "timed out after {}s waiting for mls-state lock {}",
                            MLS_STATE_LOCK_TIMEOUT.as_secs(),
                            lock_path.display()
                        ),
                    ));
                }
                std::thread::park_timeout(Duration::from_millis(5));
            }
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(MlsStateError::new(
                    ErrorCode::InternalError,
                    format!("lock mls-state {}: {e}", lock_path.display()),
                ));
            }
        }
    }
}

fn read_regular_mls_state_bytes(path: &Path) -> Result<Option<Zeroizing<Vec<u8>>>, MlsStateError> {
    let link_meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(MlsStateError::new(
                ErrorCode::InternalError,
                format!("stat mls-state {}: {e}", path.display()),
            ));
        }
    };
    if link_meta.file_type().is_symlink() {
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            format!("refusing symlink mls-state {}", path.display()),
        ));
    }
    if !link_meta.file_type().is_file() {
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            format!("mls-state {} must be a regular file", path.display()),
        ));
    }
    let mut open_opts = OpenOptions::new();
    open_opts.read(true);
    #[cfg(unix)]
    apply_safe_secret_open_flags(&mut open_opts);
    let file = open_opts.open(path).map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("open mls-state {}: {e}", path.display()),
        )
    })?;
    let meta = file.metadata().map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("fstat mls-state {}: {e}", path.display()),
        )
    })?;
    if !meta.file_type().is_file() {
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            format!("mls-state {} must be a regular file", path.display()),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        if meta.dev() != link_meta.dev() || meta.ino() != link_meta.ino() {
            return Err(MlsStateError::new(
                ErrorCode::InvalidInput,
                format!("mls-state {} changed during open", path.display()),
            ));
        }
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o177 != 0 {
            return Err(MlsStateError::new(
                ErrorCode::InvalidInput,
                format!(
                    "refusing insecure mls-state {} (mode {:04o}; expected 0600)",
                    path.display(),
                    mode
                ),
            ));
        }
    }
    if meta.len() > MAX_MLS_STATE_FILE_BYTES {
        return Err(MlsStateError::new(
            ErrorCode::PayloadTooLarge,
            format!(
                "mls-state {} exceeds maximum size ({MAX_MLS_STATE_FILE_BYTES} bytes)",
                path.display()
            ),
        ));
    }
    let mut buf = Zeroizing::new(Vec::new());
    file.take(MAX_MLS_STATE_FILE_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| {
            MlsStateError::new(
                ErrorCode::InternalError,
                format!("read mls-state {}: {e}", path.display()),
            )
        })?;
    if buf.len() as u64 > MAX_MLS_STATE_FILE_BYTES {
        return Err(MlsStateError::new(
            ErrorCode::PayloadTooLarge,
            format!(
                "mls-state {} exceeds maximum size ({MAX_MLS_STATE_FILE_BYTES} bytes)",
                path.display()
            ),
        ));
    }
    Ok(Some(buf))
}

/// Normalize a typed `chn_...` ID to canonical Crockford casing for local doc-cache keying so
/// alternate spellings of the same channel ID always share one cache entry and evict cleanly.
fn canonical_channel_cache_id(channel_id: &str) -> String {
    if let Ok(raw) = parse_typed_id(IdKind::Channel, channel_id) {
        format_typed_id(IdKind::Channel, raw)
    } else {
        channel_id.to_string()
    }
}

fn doc_cache_key(channel_id: &str, doc_name: &str) -> String {
    format!("{}/{doc_name}", canonical_channel_cache_id(channel_id))
}

fn doc_cache_key_channel(key: &str) -> String {
    key.split_once('/')
        .map(|(chn, _)| canonical_channel_cache_id(chn))
        .unwrap_or_default()
}

/// Detailed irreplaceable (`delete_after_read_ms.is_some()`) pending-undecrypted accounting for a
/// single channel and globally across `mls-state.enc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrreplaceablePendingUsage {
    pub used_channel_slots: usize,
    pub used_channel_bytes: usize,
    pub used_global_bytes: usize,
    pub avail_channel_slots: usize,
    pub avail_channel_bytes: usize,
    pub avail_global_bytes: usize,
}

impl LocalMlsStateV1 {
    /// Construct a fresh encrypted MLS state container bound strictly to
    /// `(agent_id, device_id, trusted_origin)` and initialized from a newly generated
    /// device-bound [`MlsAgentClient`].
    pub fn init_fresh(
        agent_id: &str,
        device_id: &str,
        trusted_origin: &str,
        device_signer: &RootIdentity,
    ) -> Result<(Self, MlsAgentClient), MlsStateError> {
        let agent_raw = parse_typed_id(IdKind::Agent, agent_id)
            .map_err(|e| MlsStateError::new(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        let device_raw = parse_typed_id(IdKind::Device, device_id)
            .map_err(|e| MlsStateError::new(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        let client = MlsAgentClient::new_bound(agent_raw, device_raw, device_signer)
            .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?;
        let snap = client
            .export_snapshot()
            .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?;
        let state = Self {
            schema_version: MLS_STATE_SCHEMA_VERSION,
            agent_id: agent_id.to_string(),
            device_id: device_id.to_string(),
            trusted_origin: trusted_origin.to_string(),
            generation: 0,
            key_packages_uploaded: false,
            sig_keys_bytes: snap.sig_keys_bytes.clone(),
            credential_identity_bytes: snap.credential_identity_bytes.clone(),
            default_storage_entries: snap.default_storage_entries.clone(),
            groups: BTreeMap::new(),
            welcome_receipts: Vec::new(),
            living_doc_snapshots: BTreeMap::new(),
            living_doc_policies: BTreeMap::new(),
            cached_messages: BTreeMap::new(),
            pending_commits: BTreeMap::new(),
            pending_commit_payloads: BTreeMap::new(),
            pending_scheduled_dm_requests: BTreeMap::new(),
            topic_receive_snapshots: BTreeMap::new(),
            pending_undecrypted_messages: BTreeMap::new(),
            welcome_transient_failures: BTreeMap::new(),
            cached_device_keys: BTreeMap::new(),
            pending_rejoin_channels: BTreeSet::new(),
            doc_rewrap_settled_epochs: BTreeMap::new(),
            pending_doc_rewrap_keys: BTreeSet::new(),
            unfiltered_read_watermarks: BTreeMap::new(),
            pending_forward_distance_msg_ids: BTreeSet::new(),
            pending_key_packages_upload: None,
        };
        Ok((state, client))
    }

    /// Construct the [`PersistedMlsClientSnapshot`] corresponding to this state's OpenMLS store.
    #[must_use]
    pub fn to_client_snapshot(&self) -> PersistedMlsClientSnapshot {
        PersistedMlsClientSnapshot {
            sig_keys_bytes: self.sig_keys_bytes.clone(),
            credential_identity_bytes: self.credential_identity_bytes.clone(),
            default_storage_entries: self.default_storage_entries.clone(),
            groups: self
                .groups
                .values()
                .map(|g| PersistedMlsGroupSnapshot {
                    group_id: g.group_id.clone(),
                    entries: g.entries.clone(),
                })
                .collect(),
            welcome_receipts: self.welcome_receipts.clone(),
        }
    }

    /// Reconstruct the live device-bound [`MlsAgentClient`] from this persisted state,
    /// cryptographically verifying the stored MLS credential binds to `(agent_id, device_id)`
    /// under `device_signer`.
    pub fn build_client(
        &self,
        device_signer: &RootIdentity,
    ) -> Result<MlsAgentClient, MlsStateError> {
        let agent_raw = parse_typed_id(IdKind::Agent, &self.agent_id)
            .map_err(|e| MlsStateError::new(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        let device_raw = parse_typed_id(IdKind::Device, &self.device_id)
            .map_err(|e| MlsStateError::new(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        let snap = self.to_client_snapshot();
        MlsAgentClient::from_bound_snapshot(agent_raw, device_raw, device_signer, &snap).map_err(
            |e| {
                MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "CONFLICT: mls-state.enc credential binding verification failed for this device ({e}); never share live MLS state across machines"
                    ),
                )
            },
        )
    }

    /// Capture the current state of `client` (unconsumed KeyPackages, Welcome receipts, and
    /// isolated current-epoch group providers mapped by `channel_id`) into `self` prior to saving.
    pub fn sync_from_client(
        &mut self,
        client: &MlsAgentClient,
        channel_group_ids: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), MlsStateError> {
        let snap = client
            .export_snapshot()
            .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?;
        self.sig_keys_bytes = snap.sig_keys_bytes.clone();
        self.credential_identity_bytes = snap.credential_identity_bytes.clone();
        self.default_storage_entries = snap.default_storage_entries.clone();
        self.welcome_receipts = snap.welcome_receipts.clone();

        let by_gid: BTreeMap<&[u8], &PersistedMlsGroupSnapshot> = snap
            .groups
            .iter()
            .map(|g| (g.group_id.as_slice(), g))
            .collect();

        // Update existing channel entries & insert newly mapped channels.
        let mut next_groups: BTreeMap<String, PersistedMlsGroupState> = BTreeMap::new();
        for (chn_id, gid) in channel_group_ids {
            if let Some(gs) = by_gid.get(gid.as_slice()) {
                next_groups.insert(
                    chn_id.clone(),
                    PersistedMlsGroupState {
                        group_id: gs.group_id.clone(),
                        entries: gs.entries.clone(),
                    },
                );
            }
        }
        for (chn_id, existing) in &self.groups {
            if next_groups.contains_key(chn_id) {
                continue;
            }
            if let Some(gs) = by_gid.get(existing.group_id.as_slice()) {
                next_groups.insert(
                    chn_id.clone(),
                    PersistedMlsGroupState {
                        group_id: gs.group_id.clone(),
                        entries: gs.entries.clone(),
                    },
                );
            }
        }
        self.groups = next_groups;
        Ok(())
    }

    /// Return the persisted OpenMLS `group_id` bytes for a canonical `chn_...` channel ID.
    #[must_use]
    pub fn channel_group_id(&self, channel_id: &str) -> Option<&[u8]> {
        self.groups.get(channel_id).map(|g| g.group_id.as_slice())
    }

    /// Record a decrypted Shared Living Markdown Doc snapshot into the bounded rollback cache
    /// (`<= 64` docs/channel, `<= 10` versions/doc, `<= 12 MiB` aggregate UTF-8), bound to its
    /// exact `ciphertext_sha384` envelope digest and LRU-evicting oldest non-pending entries
    /// without ever evicting another channel's awaiting-rewrap docs.
    #[allow(
        clippy::too_many_arguments,
        reason = "records version, epoch, plaintext, timestamp, and envelope digest for a Living Doc snapshot"
    )]
    pub fn record_doc_snapshot(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        version: u64,
        mls_epoch: u64,
        body_markdown: String,
        saved_at_ms: u64,
        ciphertext_sha384: Option<Vec<u8>>,
    ) {
        if body_markdown.len() > MAX_LOCAL_DOC_TOTAL_BYTES {
            return;
        }
        let key = doc_cache_key(channel_id, doc_name);
        let raw_key = format!("{channel_id}/{doc_name}");
        let mut candidate_list: Vec<LocalDocRollbackSnapshot> =
            self.living_doc_snapshots.get(&key).cloned().unwrap_or_default();
        if raw_key != key
            && let Some(legacy) = self.living_doc_snapshots.get(&raw_key)
        {
            candidate_list.extend(legacy.iter().cloned());
        }
        // If this live head's digest differs from an existing cached entry at the same version,
        // the server doc was deleted and recreated as a new incarnation; clear all prior entries.
        let incarnation_changed = ciphertext_sha384.as_deref().is_some_and(|new_digest| {
            candidate_list.iter().any(|s| {
                s.version == version
                    && s.ciphertext_sha384
                        .as_deref()
                        .is_some_and(|old_digest| old_digest != new_digest)
            })
        });
        if incarnation_changed {
            candidate_list.clear();
        }
        // Recording a live head at `version` proves any cached versions strictly above `version`
        // belong to a deleted prior incarnation and must be evicted so they cannot shadow it.
        candidate_list.retain(|s| s.version <= version);
        if let Some(existing) = candidate_list.iter_mut().find(|s| s.version == version) {
            existing.mls_epoch = mls_epoch;
            existing.body_markdown = body_markdown;
            existing.saved_at_ms = saved_at_ms;
            existing.ciphertext_sha384 = ciphertext_sha384;
        } else {
            candidate_list.push(LocalDocRollbackSnapshot {
                version,
                mls_epoch,
                body_markdown,
                saved_at_ms,
                ciphertext_sha384,
            });
        }
        candidate_list.sort_by_key(|s| (s.version, s.saved_at_ms));
        while candidate_list.len() > MAX_LOCAL_SNAPSHOTS_PER_DOC {
            let _ = candidate_list.remove(0);
        }
        let mut protect_keys = BTreeSet::new();
        protect_keys.insert(key.clone());
        let candidate_head_bytes = candidate_list
            .last()
            .map(|s| s.body_markdown.len())
            .unwrap_or(0);
        if self
            .projected_protected_doc_footprint_fit(
                &protect_keys,
                Some((&key, &raw_key, candidate_head_bytes)),
                None,
            )
            .is_err()
        {
            return;
        }
        if raw_key != key {
            let _ = self.living_doc_snapshots.remove(&raw_key);
        }
        self.living_doc_snapshots.insert(key, candidate_list);
        self.enforce_doc_cache_bounds_with_pinned(&protect_keys);
    }

    /// Same as [`Self::record_doc_snapshot`], while pinning every `(channel_id, name)` in
    /// `pinned_doc_names` AND every awaiting-rewrap doc/policy in `self.pending_doc_rewrap_keys`
    /// across all channels against LRU eviction during outgoing-epoch capture.
    ///
    /// Returns `true` when the snapshot fits within local cache bounds (`MAX_LOCAL_DOC_DOCS` per
    /// channel, `MAX_LOCAL_DOC_TOTAL_BYTES` aggregate), or `false` (WITHOUT mutating `self` or
    /// evicting any channel's awaiting-rewrap entries) if the protected set would exceed the local
    /// doc cache ceiling.
    #[allow(
        clippy::too_many_arguments,
        reason = "records snapshot version, epoch, plaintext, timestamp, digest, and active capture pin set"
    )]
    pub fn record_doc_snapshot_pinned(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        version: u64,
        mls_epoch: u64,
        body_markdown: String,
        saved_at_ms: u64,
        ciphertext_sha384: Option<Vec<u8>>,
        pinned_doc_names: &BTreeSet<String>,
    ) -> bool {
        self.record_doc_snapshot_pinned_checked(
            channel_id,
            doc_name,
            version,
            mls_epoch,
            body_markdown,
            saved_at_ms,
            ciphertext_sha384,
            pinned_doc_names,
        )
        .is_ok()
    }

    /// Checked variant of [`Self::record_doc_snapshot_pinned`] returning the exact
    /// [`DocCacheOverflowReason`] when a protected write does not fit.
    #[allow(
        clippy::too_many_arguments,
        reason = "records snapshot version, epoch, plaintext, timestamp, digest, and active capture pin set"
    )]
    pub fn record_doc_snapshot_pinned_checked(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        version: u64,
        mls_epoch: u64,
        body_markdown: String,
        saved_at_ms: u64,
        ciphertext_sha384: Option<Vec<u8>>,
        pinned_doc_names: &BTreeSet<String>,
    ) -> Result<(), DocCacheOverflowReason> {
        if body_markdown.len() > MAX_LOCAL_DOC_TOTAL_BYTES {
            return Err(DocCacheOverflowReason::TotalByteLimit);
        }
        let key = doc_cache_key(channel_id, doc_name);
        let raw_key = format!("{channel_id}/{doc_name}");
        let mut pinned_keys: BTreeSet<String> = BTreeSet::new();
        for n in pinned_doc_names {
            pinned_keys.insert(doc_cache_key(channel_id, n));
            pinned_keys.insert(format!("{channel_id}/{n}"));
        }
        pinned_keys.insert(key.clone());

        // Non-destructive pre-check: project the post-insert footprint of `pinned_keys` UNION all
        // cross-channel `pending_doc_rewrap_keys` (existing protected heads + existing protected
        // policies + this proposed snapshot) BEFORE evicting a single entry. If the protected set
        // cannot fit inside `MAX_LOCAL_DOC_DOCS` per channel / `MAX_LOCAL_DOC_TOTAL_BYTES`, refuse
        // cleanly without disturbing any other channel's rollback or awaiting-rewrap cache!
        let mut candidate_list: Vec<LocalDocRollbackSnapshot> =
            self.living_doc_snapshots.get(&key).cloned().unwrap_or_default();
        if raw_key != key
            && let Some(legacy) = self.living_doc_snapshots.get(&raw_key)
        {
            candidate_list.extend(legacy.iter().cloned());
        }
        let incarnation_changed = ciphertext_sha384.as_deref().is_some_and(|new_digest| {
            candidate_list.iter().any(|s| {
                s.version == version
                    && s.ciphertext_sha384
                        .as_deref()
                        .is_some_and(|old_digest| old_digest != new_digest)
            })
        });
        if incarnation_changed {
            candidate_list.clear();
        }
        candidate_list.retain(|s| s.version <= version);
        if let Some(existing) = candidate_list.iter_mut().find(|s| s.version == version) {
            existing.mls_epoch = mls_epoch;
            existing.body_markdown = body_markdown;
            existing.saved_at_ms = saved_at_ms;
            existing.ciphertext_sha384 = ciphertext_sha384;
        } else {
            candidate_list.push(LocalDocRollbackSnapshot {
                version,
                mls_epoch,
                body_markdown,
                saved_at_ms,
                ciphertext_sha384,
            });
        }
        candidate_list.sort_by_key(|s| (s.version, s.saved_at_ms));
        while candidate_list.len() > MAX_LOCAL_SNAPSHOTS_PER_DOC {
            let _ = candidate_list.remove(0);
        }
        let candidate_head_bytes = candidate_list
            .last()
            .map(|s| s.body_markdown.len())
            .unwrap_or(0);
        self.projected_protected_doc_footprint_fit(
            &pinned_keys,
            Some((&key, &raw_key, candidate_head_bytes)),
            None,
        )?;

        if raw_key != key {
            let _ = self.living_doc_snapshots.remove(&raw_key);
        }
        self.living_doc_snapshots.insert(key, candidate_list);
        self.enforce_doc_cache_bounds_with_pinned(&pinned_keys);
        Ok(())
    }

    /// Refresh the LRU timestamp of a matched cached snapshot so live documents in an active
    /// channel stay fresh relative to older cross-channel caches.
    pub fn touch_doc_snapshot_saved_at(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        version: u64,
        saved_at_ms: u64,
    ) -> bool {
        let key = doc_cache_key(channel_id, doc_name);
        let raw_key = format!("{channel_id}/{doc_name}");
        for k in [key, raw_key] {
            if let Some(list) = self.living_doc_snapshots.get_mut(&k)
                && let Some(snap) = list.iter_mut().find(|s| s.version == version)
            {
                if snap.saved_at_ms < saved_at_ms {
                    snap.saved_at_ms = saved_at_ms;
                    return true;
                }
                return false;
            }
        }
        false
    }

    /// Prune cached Living Doc snapshots that contradict a live server head `(live_version,
    /// live_digest)`: drops any entries above `live_version`, and clears the doc's snapshot list
    /// if the entry at `live_version` carries a different SHA-384 envelope digest.
    pub fn prune_stale_doc_snapshots_for_live_head(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        live_version: u64,
        live_digest: Option<&[u8]>,
    ) -> bool {
        let key = doc_cache_key(channel_id, doc_name);
        let raw_key = format!("{channel_id}/{doc_name}");
        let mut changed = false;
        if raw_key != key
            && let Some(mut legacy_list) = self.living_doc_snapshots.remove(&raw_key)
        {
            self.living_doc_snapshots
                .entry(key.clone())
                .or_default()
                .append(&mut legacy_list);
            changed = true;
        }
        let Some(list) = self.living_doc_snapshots.get_mut(&key) else {
            return changed;
        };
        let incarnation_changed = live_digest.is_some_and(|new_d| {
            list.iter().any(|s| {
                s.version == live_version
                    && s.ciphertext_sha384
                        .as_deref()
                        .is_some_and(|old_d| old_d != new_d)
            })
        });
        if incarnation_changed {
            list.clear();
            changed = true;
        } else {
            let before = list.len();
            list.retain(|s| s.version <= live_version);
            if list.len() < before {
                changed = true;
            }
        }
        if list.is_empty() {
            let _ = self.living_doc_snapshots.remove(&key);
            let _ = self.pending_doc_rewrap_keys.remove(&key);
            if raw_key != key {
                let _ = self.pending_doc_rewrap_keys.remove(&raw_key);
            }
            changed = true;
        }
        changed
    }

    /// Record a decrypted admin `edit_instructions` policy snapshot for automatic epoch re-wrap,
    /// bound to its exact `ciphertext_sha384` envelope digest, without evicting awaiting-rewrap
    /// docs or policies belonging to any channel.
    #[allow(
        clippy::too_many_arguments,
        reason = "records policy version, epoch, plaintext, timestamp, and envelope digest"
    )]
    pub fn record_doc_policy(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        policy_version: u64,
        mls_epoch: u64,
        body_markdown: String,
        saved_at_ms: u64,
        ciphertext_sha384: Option<Vec<u8>>,
    ) {
        if body_markdown.len() > MAX_LOCAL_DOC_TOTAL_BYTES {
            return;
        }
        let key = doc_cache_key(channel_id, doc_name);
        let raw_key = format!("{channel_id}/{doc_name}");
        let mut protect_keys = BTreeSet::new();
        protect_keys.insert(key.clone());
        if self
            .projected_protected_doc_footprint_fit(
                &protect_keys,
                None,
                Some((&key, &raw_key, body_markdown.len())),
            )
            .is_err()
        {
            return;
        }
        if raw_key != key {
            let _ = self.living_doc_policies.remove(&raw_key);
        }
        self.living_doc_policies.insert(
            key,
            LocalDocPolicySnapshot {
                policy_version,
                mls_epoch,
                body_markdown,
                saved_at_ms,
                ciphertext_sha384,
            },
        );
        self.enforce_doc_cache_bounds_with_pinned(&protect_keys);
    }

    /// Same as [`Self::record_doc_policy`], while pinning every `(channel_id, name)` in
    /// `pinned_doc_names` AND every awaiting-rewrap doc/policy in `self.pending_doc_rewrap_keys`
    /// across all channels against LRU eviction during outgoing-epoch capture.
    ///
    /// Returns `true` when the policy fits within local cache bounds, or `false` (WITHOUT
    /// mutating `self` or evicting any channel's awaiting-rewrap entries) if the protected set
    /// would exceed the local doc cache cap.
    #[allow(
        clippy::too_many_arguments,
        reason = "records policy version, epoch, plaintext, timestamp, digest, and active capture pin set"
    )]
    pub fn record_doc_policy_pinned(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        policy_version: u64,
        mls_epoch: u64,
        body_markdown: String,
        saved_at_ms: u64,
        ciphertext_sha384: Option<Vec<u8>>,
        pinned_doc_names: &BTreeSet<String>,
    ) -> bool {
        self.record_doc_policy_pinned_checked(
            channel_id,
            doc_name,
            policy_version,
            mls_epoch,
            body_markdown,
            saved_at_ms,
            ciphertext_sha384,
            pinned_doc_names,
        )
        .is_ok()
    }

    /// Checked variant of [`Self::record_doc_policy_pinned`] returning the exact
    /// [`DocCacheOverflowReason`] when a protected write does not fit.
    #[allow(
        clippy::too_many_arguments,
        reason = "records policy version, epoch, plaintext, timestamp, digest, and active capture pin set"
    )]
    pub fn record_doc_policy_pinned_checked(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        policy_version: u64,
        mls_epoch: u64,
        body_markdown: String,
        saved_at_ms: u64,
        ciphertext_sha384: Option<Vec<u8>>,
        pinned_doc_names: &BTreeSet<String>,
    ) -> Result<(), DocCacheOverflowReason> {
        if body_markdown.len() > MAX_LOCAL_DOC_TOTAL_BYTES {
            return Err(DocCacheOverflowReason::TotalByteLimit);
        }
        let key = doc_cache_key(channel_id, doc_name);
        let raw_key = format!("{channel_id}/{doc_name}");
        let mut pinned_keys: BTreeSet<String> = BTreeSet::new();
        for n in pinned_doc_names {
            pinned_keys.insert(doc_cache_key(channel_id, n));
            pinned_keys.insert(format!("{channel_id}/{n}"));
        }
        pinned_keys.insert(key.clone());

        // Non-destructive pre-check BEFORE mutating or evicting any other channel's entries.
        self.projected_protected_doc_footprint_fit(
            &pinned_keys,
            None,
            Some((&key, &raw_key, body_markdown.len())),
        )?;

        if raw_key != key {
            let _ = self.living_doc_policies.remove(&raw_key);
        }
        self.living_doc_policies.insert(
            key,
            LocalDocPolicySnapshot {
                policy_version,
                mls_epoch,
                body_markdown,
                saved_at_ms,
                ciphertext_sha384,
            },
        );
        self.enforce_doc_cache_bounds_with_pinned(&pinned_keys);
        Ok(())
    }

    /// Refresh the LRU timestamp of a matched cached admin policy so live policies in an active
    /// channel stay fresh relative to older cross-channel caches.
    pub fn touch_doc_policy_saved_at(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        saved_at_ms: u64,
    ) -> bool {
        let key = doc_cache_key(channel_id, doc_name);
        let raw_key = format!("{channel_id}/{doc_name}");
        for k in [key, raw_key] {
            if let Some(pol) = self.living_doc_policies.get_mut(&k) {
                if pol.saved_at_ms < saved_at_ms {
                    pol.saved_at_ms = saved_at_ms;
                    return true;
                }
                return false;
            }
        }
        false
    }

    /// Return `true` when all persisted Living Doc snapshot and policy caches fit within per-channel
    /// count (`MAX_LOCAL_DOC_DOCS`) and aggregate byte (`MAX_LOCAL_DOC_TOTAL_BYTES`) bounds.
    #[must_use]
    pub fn doc_cache_within_bounds(&self) -> bool {
        if self.total_doc_cache_bytes() > MAX_LOCAL_DOC_TOTAL_BYTES {
            return false;
        }
        let mut snap_per_chn: BTreeMap<String, usize> = BTreeMap::new();
        for k in self.living_doc_snapshots.keys() {
            let c = snap_per_chn.entry(doc_cache_key_channel(k)).or_insert(0);
            *c += 1;
            if *c > MAX_LOCAL_DOC_DOCS {
                return false;
            }
        }
        let mut pol_per_chn: BTreeMap<String, usize> = BTreeMap::new();
        for k in self.living_doc_policies.keys() {
            let c = pol_per_chn.entry(doc_cache_key_channel(k)).or_insert(0);
            *c += 1;
            if *c > MAX_LOCAL_DOC_DOCS {
                return false;
            }
        }
        true
    }

    /// Evict all cached rollback snapshots and admin policy snapshots for `(channel_id, doc_name)`
    /// (for example after `hgy doc delete` succeeds on the server or a live `GET` returns `404`),
    /// returning `true` if any cached entry was removed.
    pub fn evict_doc_cache(&mut self, channel_id: &str, doc_name: &str) -> bool {
        let key = doc_cache_key(channel_id, doc_name);
        let raw_key = format!("{channel_id}/{doc_name}");
        let pol_key = format!("{key}#policy");
        let mut removed = self.living_doc_snapshots.remove(&key).is_some()
            | self.living_doc_policies.remove(&key).is_some();
        let _ = self.doc_rewrap_settled_epochs.remove(&key);
        let _ = self.doc_rewrap_settled_epochs.remove(&pol_key);
        let _ = self.pending_doc_rewrap_keys.remove(&key);
        let _ = self.pending_doc_rewrap_keys.remove(&pol_key);
        if raw_key != key {
            removed |= self.living_doc_snapshots.remove(&raw_key).is_some()
                | self.living_doc_policies.remove(&raw_key).is_some();
        }
        removed
    }

    /// Evict only cached living-doc head/rollback snapshots for `(channel_id, doc_name)` while
    /// keeping any admin policy cache entry intact (for example when `GET /docs/{name}` returns
    /// `404` on a policy-only doc that has no head yet), returning `true` if removed.
    pub fn evict_doc_snapshots_only(&mut self, channel_id: &str, doc_name: &str) -> bool {
        let key = doc_cache_key(channel_id, doc_name);
        let raw_key = format!("{channel_id}/{doc_name}");
        let mut removed = self.living_doc_snapshots.remove(&key).is_some();
        let _ = self.doc_rewrap_settled_epochs.remove(&key);
        let _ = self.pending_doc_rewrap_keys.remove(&key);
        if raw_key != key {
            removed |= self.living_doc_snapshots.remove(&raw_key).is_some();
            let _ = self.pending_doc_rewrap_keys.remove(&raw_key);
        }
        removed
    }

    /// Evict only the cached admin policy snapshot for `(channel_id, doc_name)` (for example when
    /// `GET /docs/{name}/policy` returns `404 NotFound`), returning `true` if removed.
    pub fn evict_doc_policy_cache(&mut self, channel_id: &str, doc_name: &str) -> bool {
        let key = doc_cache_key(channel_id, doc_name);
        let raw_key = format!("{channel_id}/{doc_name}");
        let pol_key = format!("{key}#policy");
        let mut removed = self.living_doc_policies.remove(&key).is_some();
        let _ = self.doc_rewrap_settled_epochs.remove(&pol_key);
        let _ = self.pending_doc_rewrap_keys.remove(&pol_key);
        if raw_key != key {
            removed |= self.living_doc_policies.remove(&raw_key).is_some();
        }
        removed
    }

    /// Return `true` when automatic re-seal for `(channel_id, doc_name)` (doc head or policy) has
    /// already been settled at `>= cur_epoch` (live server record already at `cur_epoch`, newer
    /// edit superseded the cached revision, or structured `403 FORBIDDEN` already observed at
    /// `cur_epoch`).
    #[must_use]
    pub fn is_doc_rewrap_settled_at_epoch(
        &self,
        channel_id: &str,
        doc_name: &str,
        is_policy: bool,
        cur_epoch: u64,
    ) -> bool {
        let base = doc_cache_key(channel_id, doc_name);
        let key = if is_policy {
            format!("{base}#policy")
        } else {
            base
        };
        self.doc_rewrap_settled_epochs
            .get(&key)
            .is_some_and(|&settled| settled >= cur_epoch)
    }

    /// Mark automatic re-seal for `(channel_id, doc_name)` (doc head or policy) settled through
    /// `cur_epoch` (bounded to `<= 4096` entries), unpinning any pending re-wrap mark even if the
    /// settled epoch was already `>= cur_epoch`. Returns `true` when state changed.
    pub fn mark_doc_rewrap_settled_at_epoch(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        is_policy: bool,
        cur_epoch: u64,
    ) -> bool {
        const MAX_DOC_REWRAP_SETTLED: usize = 4096;
        let base = doc_cache_key(channel_id, doc_name);
        let key = if is_policy {
            format!("{base}#policy")
        } else {
            base
        };
        let cleared_pending = self.pending_doc_rewrap_keys.remove(&key);
        if self
            .doc_rewrap_settled_epochs
            .get(&key)
            .is_some_and(|&settled| settled >= cur_epoch)
        {
            return cleared_pending;
        }
        self.doc_rewrap_settled_epochs.insert(key.clone(), cur_epoch);
        while self.doc_rewrap_settled_epochs.len() > MAX_DOC_REWRAP_SETTLED {
            let victim = self
                .doc_rewrap_settled_epochs
                .keys()
                .find(|k| k.as_str() != key.as_str())
                .cloned();
            match victim {
                Some(k) => {
                    let _ = self.doc_rewrap_settled_epochs.remove(&k);
                }
                None => break,
            }
        }
        true
    }

    /// Persistently mark a cached living-doc head or policy as awaiting re-wrap into a newer epoch
    /// so cross-call and cross-channel LRU evictions preserve it until re-wrapped or settled.
    pub fn mark_doc_pending_rewrap(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        is_policy: bool,
    ) -> bool {
        const MAX_PENDING_DOC_REWRAP_KEYS: usize = 4096;
        let base = doc_cache_key(channel_id, doc_name);
        let key = if is_policy {
            format!("{base}#policy")
        } else {
            base
        };
        let inserted = self.pending_doc_rewrap_keys.insert(key.clone());
        if self.pending_doc_rewrap_keys.len() > MAX_PENDING_DOC_REWRAP_KEYS {
            // First drop stale keys whose cached snapshot/policy no longer exists so active
            // awaiting-rewrap keys are never evicted by stale entries or alphabetical order.
            self.pending_doc_rewrap_keys.retain(|k| {
                if let Some(base_k) = k.strip_suffix("#policy") {
                    self.living_doc_policies.contains_key(base_k)
                } else {
                    self.living_doc_snapshots
                        .get(k)
                        .is_some_and(|v| !v.is_empty())
                }
            });
            while self.pending_doc_rewrap_keys.len() > MAX_PENDING_DOC_REWRAP_KEYS {
                let oldest = self
                    .pending_doc_rewrap_keys
                    .iter()
                    .filter(|k| k.as_str() != key.as_str())
                    .min_by_key(|k| {
                        let ts = if let Some(base_k) = k.strip_suffix("#policy") {
                            self.living_doc_policies
                                .get(base_k)
                                .map(|p| p.saved_at_ms)
                                .unwrap_or(0)
                        } else {
                            self.living_doc_snapshots
                                .get(k.as_str())
                                .and_then(|v| v.last().map(|s| s.saved_at_ms))
                                .unwrap_or(0)
                        };
                        (ts, k.as_str())
                    })
                    .cloned();
                match oldest {
                    Some(k) => {
                        let _ = self.pending_doc_rewrap_keys.remove(&k);
                    }
                    None => break,
                }
            }
        }
        inserted
    }

    /// Clear a prior per-epoch re-seal settlement mark for `(channel_id, doc_name)` once an
    /// explicit targeted retry (`ignore_settled = true`) passes both live GET and local screening,
    /// so a subsequent transient PUT failure (e.g. `429`, `5xx`, or proxy HTML `403`) remains
    /// retryable by bare `hgy channel sync-mls`.
    pub fn clear_doc_rewrap_settled(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        is_policy: bool,
    ) -> bool {
        let base = doc_cache_key(channel_id, doc_name);
        let key = if is_policy {
            format!("{base}#policy")
        } else {
            base
        };
        self.doc_rewrap_settled_epochs.remove(&key).is_some()
    }

    /// Clear the persistent awaiting-rewrap flag for `(channel_id, doc_name)` once re-wrapped,
    /// replaced, or deleted.
    pub fn clear_doc_pending_rewrap(
        &mut self,
        channel_id: &str,
        doc_name: &str,
        is_policy: bool,
    ) -> bool {
        let base = doc_cache_key(channel_id, doc_name);
        let key = if is_policy {
            format!("{base}#policy")
        } else {
            base
        };
        self.pending_doc_rewrap_keys.remove(&key)
    }

    /// Record a verified `(agent_raw, device_raw) -> ML-DSA-87 signing public key` entry in the
    /// bounded persisted key cache (`<= 4096` entries), returning `true` when inserted or updated.
    pub fn record_device_key(
        &mut self,
        agent_raw: u64,
        device_raw: u64,
        pubkey: Vec<u8>,
    ) -> bool {
        const MAX_CACHED_DEVICE_KEYS: usize = 4096;
        if pubkey.is_empty() || pubkey.len() > 4096 {
            return false;
        }
        let key = (agent_raw, device_raw);
        if self.cached_device_keys.get(&key) == Some(&pubkey) {
            return false;
        }
        self.cached_device_keys.insert(key, pubkey);
        while self.cached_device_keys.len() > MAX_CACHED_DEVICE_KEYS {
            let victim = self
                .cached_device_keys
                .keys()
                .find(|&&k| k != key)
                .copied();
            match victim {
                Some(k) => {
                    let _ = self.cached_device_keys.remove(&k);
                }
                None => break,
            }
        }
        true
    }

    /// Increment and return the consecutive transient failure counter for `welcome_id`, bounded to
    /// [`MAX_TRACKED_WELCOME_FAILURES`] entries.
    pub fn record_welcome_transient_failure(&mut self, welcome_id: &str) -> u8 {
        let entry = self
            .welcome_transient_failures
            .entry(welcome_id.to_string())
            .or_insert(0);
        *entry = entry.saturating_add(1);
        let count = *entry;
        while self.welcome_transient_failures.len() > MAX_TRACKED_WELCOME_FAILURES {
            let victim = self
                .welcome_transient_failures
                .keys()
                .find(|k| k.as_str() != welcome_id)
                .cloned();
            match victim {
                Some(k) => {
                    let _ = self.welcome_transient_failures.remove(&k);
                }
                None => break,
            }
        }
        count
    }

    /// Clear any persisted transient failure counter for `welcome_id`.
    pub fn clear_welcome_transient_failure(&mut self, welcome_id: &str) -> bool {
        self.welcome_transient_failures.remove(welcome_id).is_some()
    }

    /// Look up a cached Living Doc snapshot by exact `(channel_id, doc_name, version)`.
    #[must_use]
    pub fn get_doc_snapshot(
        &self,
        channel_id: &str,
        doc_name: &str,
        version: u64,
    ) -> Option<&LocalDocRollbackSnapshot> {
        let key = doc_cache_key(channel_id, doc_name);
        self.living_doc_snapshots
            .get(&key)
            .or_else(|| self.living_doc_snapshots.get(&format!("{channel_id}/{doc_name}")))
            .and_then(|list| list.iter().find(|s| s.version == version))
    }

    /// Return `true` when the newest cached rollback snapshot for `(channel_id, doc_name)` is at
    /// an epoch strictly older than `epoch` (avoiding redundant live head fetches for docs whose
    /// latest cached head is already at `epoch`).
    #[must_use]
    pub fn has_doc_snapshot_below_epoch(
        &self,
        channel_id: &str,
        doc_name: &str,
        epoch: u64,
    ) -> bool {
        let key = doc_cache_key(channel_id, doc_name);
        let raw_key = format!("{channel_id}/{doc_name}");
        self.living_doc_snapshots
            .get(&key)
            .or_else(|| self.living_doc_snapshots.get(&raw_key))
            .is_some_and(|list| {
                list.iter()
                    .max_by_key(|s| s.version)
                    .is_some_and(|newest| newest.mls_epoch < epoch)
            })
    }

    /// Return `(doc_name, doc_needs_digest, policy_needs_digest)` for every cached doc/policy on
    /// `channel_id` at `cur_epoch` whose cached snapshot was loaded from a pre-upgrade state file
    /// without a SHA-384 envelope digest.
    #[must_use]
    pub fn cached_docs_needing_digest_refresh_at_epoch(
        &self,
        channel_id: &str,
        cur_epoch: u64,
    ) -> Vec<(String, bool, bool)> {
        let mut out = Vec::new();
        for doc_name in self.cached_doc_names_for_channel(channel_id) {
            let key = doc_cache_key(channel_id, &doc_name);
            let raw_key = format!("{channel_id}/{doc_name}");
            let doc_needs = self
                .living_doc_snapshots
                .get(&key)
                .or_else(|| self.living_doc_snapshots.get(&raw_key))
                .is_some_and(|list| {
                    list.iter()
                        .any(|s| s.mls_epoch == cur_epoch && s.ciphertext_sha384.is_none())
                });
            let pol_needs = self
                .living_doc_policies
                .get(&key)
                .or_else(|| self.living_doc_policies.get(&raw_key))
                .is_some_and(|p| p.mls_epoch == cur_epoch && p.ciphertext_sha384.is_none());
            if doc_needs || pol_needs {
                out.push((doc_name, doc_needs, pol_needs));
            }
        }
        out
    }

    /// Return the newest cached Living Doc snapshot for `(channel_id, doc_name)`.
    #[must_use]
    pub fn latest_doc_snapshot(
        &self,
        channel_id: &str,
        doc_name: &str,
    ) -> Option<&LocalDocRollbackSnapshot> {
        let key = doc_cache_key(channel_id, doc_name);
        self.living_doc_snapshots
            .get(&key)
            .or_else(|| self.living_doc_snapshots.get(&format!("{channel_id}/{doc_name}")))
            .and_then(|list| list.iter().max_by_key(|s| s.version))
    }

    /// Return the cached admin policy snapshot for `(channel_id, doc_name)`.
    #[must_use]
    pub fn get_doc_policy(
        &self,
        channel_id: &str,
        doc_name: &str,
    ) -> Option<&LocalDocPolicySnapshot> {
        let key = doc_cache_key(channel_id, doc_name);
        self.living_doc_policies
            .get(&key)
            .or_else(|| self.living_doc_policies.get(&format!("{channel_id}/{doc_name}")))
    }

    /// List all distinct cached Living Doc names belonging to `channel_id` (across both doc
    /// snapshots and policies) for automatic `E -> E+1` epoch re-wrap on member `Add`.
    #[must_use]
    pub fn cached_doc_names_for_channel(&self, channel_id: &str) -> Vec<String> {
        let canon = canonical_channel_cache_id(channel_id);
        let canon_prefix = format!("{canon}/");
        let raw_prefix = format!("{channel_id}/");
        let mut names = std::collections::BTreeSet::new();
        for k in self.living_doc_snapshots.keys() {
            if let Some(name) = k
                .strip_prefix(&canon_prefix)
                .or_else(|| k.strip_prefix(&raw_prefix))
            {
                names.insert(name.to_string());
            }
        }
        for k in self.living_doc_policies.keys() {
            if let Some(name) = k
                .strip_prefix(&canon_prefix)
                .or_else(|| k.strip_prefix(&raw_prefix))
            {
                names.insert(name.to_string());
            }
        }
        names.into_iter().collect()
    }

    /// Clear all `pending_doc_rewrap_keys` marks belonging to `channel_id` (demoting any cached
    /// snapshots/policies back to normal evictable rollback cache — e.g. after leaving, being
    /// removed from, or receiving `403`/`404` on a deleted channel). Returns `true` if any mark
    /// was removed.
    pub fn clear_channel_pending_doc_rewraps(&mut self, channel_id: &str) -> bool {
        let canon = format!("{}/", canonical_channel_cache_id(channel_id));
        let raw = format!("{channel_id}/");
        let before = self.pending_doc_rewrap_keys.len();
        self.pending_doc_rewrap_keys
            .retain(|k| !k.starts_with(&canon) && !k.starts_with(&raw));
        self.pending_doc_rewrap_keys.len() < before
    }

    /// Demote any `pending_doc_rewrap_keys` marks whose canonical channel ID is NOT present in
    /// `active_channels` (channels with an active local MLS group), so channels the device left,
    /// was kicked from, or that were deleted can never keep doc cache capacity pinned forever.
    /// Returns the number of stale marks cleared.
    pub fn clear_pending_doc_rewraps_for_inactive_channels(
        &mut self,
        active_channels: &BTreeSet<String>,
    ) -> usize {
        let before = self.pending_doc_rewrap_keys.len();
        self.pending_doc_rewrap_keys.retain(|k| {
            k.split_once('/')
                .is_some_and(|(chn, _)| active_channels.contains(&canonical_channel_cache_id(chn)))
        });
        before.saturating_sub(self.pending_doc_rewrap_keys.len())
    }

    /// Drop any `pending_doc_rewrap_keys` mark on `channel_id` whose newest cached snapshot or
    /// policy is already at `>= cur_epoch` (or no longer exists in cache) whenever `channel_id`
    /// has NO in-flight `pending_commits` entry, self-healing stale pins left by refused commits
    /// or failed External Commit resyncs. Returns the number of stale marks removed.
    pub fn clear_stale_current_epoch_pending_doc_rewraps(
        &mut self,
        channel_id: &str,
        cur_epoch: u64,
    ) -> usize {
        if self.pending_commits.contains_key(channel_id) {
            return 0;
        }
        let canon = canonical_channel_cache_id(channel_id);
        let canon_prefix = format!("{canon}/");
        let raw_prefix = format!("{channel_id}/");
        let stale: Vec<String> = self
            .pending_doc_rewrap_keys
            .iter()
            .filter(|k| k.starts_with(&canon_prefix) || k.starts_with(&raw_prefix))
            .filter(|k| {
                if let Some(base) = k.strip_suffix("#policy") {
                    let doc_name = base
                        .strip_prefix(&canon_prefix)
                        .or_else(|| base.strip_prefix(&raw_prefix))
                        .unwrap_or("");
                    self.get_doc_policy(channel_id, doc_name)
                        .is_none_or(|p| p.mls_epoch >= cur_epoch)
                } else {
                    let doc_name = k
                        .strip_prefix(&canon_prefix)
                        .or_else(|| k.strip_prefix(&raw_prefix))
                        .unwrap_or("");
                    self.latest_doc_snapshot(channel_id, doc_name)
                        .is_none_or(|s| s.mls_epoch >= cur_epoch)
                }
            })
            .cloned()
            .collect();
        let count = stale.len();
        for k in stale {
            let _ = self.pending_doc_rewrap_keys.remove(&k);
        }
        count
    }

    /// Mark any cached, unsettled living-doc snapshot or policy on `channel_id` whose newest
    /// cached revision is strictly below `new_epoch` as awaiting re-wrap (used when
    /// `reconcile_pending_commit` promotes an in-flight local commit across a restart).
    pub fn mark_cached_docs_pending_rewrap_below_epoch(
        &mut self,
        channel_id: &str,
        new_epoch: u64,
    ) -> usize {
        let mut marked = 0usize;
        for doc_name in self.cached_doc_names_for_channel(channel_id) {
            if self.has_doc_snapshot_below_epoch(channel_id, &doc_name, new_epoch)
                && !self.is_doc_rewrap_settled_at_epoch(channel_id, &doc_name, false, new_epoch)
                && self.mark_doc_pending_rewrap(channel_id, &doc_name, false)
            {
                marked += 1;
            }
            if self
                .get_doc_policy(channel_id, &doc_name)
                .is_some_and(|p| p.mls_epoch < new_epoch)
                && !self.is_doc_rewrap_settled_at_epoch(channel_id, &doc_name, true, new_epoch)
                && self.mark_doc_pending_rewrap(channel_id, &doc_name, true)
            {
                marked += 1;
            }
        }
        marked
    }

    /// Return distinct channel IDs currently holding awaiting-rewrap living docs or policies so
    /// capacity errors direct the user to settle those channels via `hgy channel sync-mls`.
    #[must_use]
    pub fn channels_with_pending_doc_rewraps(&self) -> Vec<String> {
        let mut chns = BTreeSet::new();
        for k in &self.pending_doc_rewrap_keys {
            if let Some((chn, _)) = k.split_once('/') {
                chns.insert(canonical_channel_cache_id(chn));
            }
        }
        chns.into_iter().collect()
    }

    fn is_pending_doc_snap_key(&self, k: &str) -> bool {
        self.pending_doc_rewrap_keys.contains(k)
    }

    fn is_pending_doc_policy_key(&self, k: &str) -> bool {
        self.pending_doc_rewrap_keys
            .contains(&format!("{k}#policy"))
    }

    /// Project the minimum irreducible per-channel count and global aggregate byte footprint of
    /// `pinned_keys` UNION every cross-channel awaiting-rewrap entry in
    /// `self.pending_doc_rewrap_keys`, plus an optional proposed snapshot or policy write,
    /// returning `Ok(())` iff every channel fits strictly inside `MAX_LOCAL_DOC_DOCS` (64) and
    /// total aggregate bytes fit inside `MAX_LOCAL_DOC_TOTAL_BYTES` (12 MiB).
    fn projected_protected_doc_footprint_fit(
        &self,
        pinned_keys: &BTreeSet<String>,
        proposed_snap: Option<(&str, &str, usize)>,
        proposed_pol: Option<(&str, &str, usize)>,
    ) -> Result<(), DocCacheOverflowReason> {
        let mut protected_snap_keys_by_chn: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        let mut protected_pol_keys_by_chn: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        let mut projected_bytes: usize = 0;
        let mut current_protected_bytes: usize = 0;
        let mut replacing_existing_protected_bytes: Option<usize> = None;
        for (k, list) in &self.living_doc_snapshots {
            let is_existing_protected =
                pinned_keys.contains(k.as_str()) || self.is_pending_doc_snap_key(k);
            if is_existing_protected && let Some(head) = list.last() {
                current_protected_bytes =
                    current_protected_bytes.saturating_add(head.body_markdown.len());
            }
            if proposed_snap.is_some_and(|(pk, rk, _)| k == pk || k == rk) {
                if self.is_pending_doc_snap_key(k) {
                    replacing_existing_protected_bytes =
                        Some(list.last().map(|s| s.body_markdown.len()).unwrap_or(0));
                }
                continue;
            }
            if is_existing_protected {
                protected_snap_keys_by_chn
                    .entry(doc_cache_key_channel(k))
                    .or_default()
                    .insert(k.as_str());
                // Older versions of a protected doc can be trimmed down to the latest head
                // snapshot during enforcement, so the irreducible footprint is the latest head.
                if let Some(head) = list.last() {
                    projected_bytes = projected_bytes.saturating_add(head.body_markdown.len());
                }
            }
        }
        if let Some((pk, _, bytes)) = proposed_snap {
            protected_snap_keys_by_chn
                .entry(doc_cache_key_channel(pk))
                .or_default()
                .insert(pk);
            projected_bytes = projected_bytes.saturating_add(bytes);
        }
        for (k, pol) in &self.living_doc_policies {
            let is_existing_protected =
                pinned_keys.contains(k.as_str()) || self.is_pending_doc_policy_key(k);
            if is_existing_protected {
                current_protected_bytes =
                    current_protected_bytes.saturating_add(pol.body_markdown.len());
            }
            if proposed_pol.is_some_and(|(pk, rk, _)| k == pk || k == rk) {
                if self.is_pending_doc_policy_key(k) {
                    replacing_existing_protected_bytes = Some(pol.body_markdown.len());
                }
                continue;
            }
            if is_existing_protected {
                protected_pol_keys_by_chn
                    .entry(doc_cache_key_channel(k))
                    .or_default()
                    .insert(k.as_str());
                projected_bytes = projected_bytes.saturating_add(pol.body_markdown.len());
            }
        }
        if let Some((pk, _, bytes)) = proposed_pol {
            protected_pol_keys_by_chn
                .entry(doc_cache_key_channel(pk))
                .or_default()
                .insert(pk);
            projected_bytes = projected_bytes.saturating_add(bytes);
        }
        if protected_snap_keys_by_chn
            .values()
            .any(|s| s.len() > MAX_LOCAL_DOC_DOCS)
            || protected_pol_keys_by_chn
                .values()
                .any(|s| s.len() > MAX_LOCAL_DOC_DOCS)
        {
            return Err(DocCacheOverflowReason::PerChannelDocLimit);
        }
        if projected_bytes <= MAX_LOCAL_DOC_TOTAL_BYTES {
            return Ok(());
        }
        // If a legacy state loaded over 12 MiB solely from active awaiting-rewrap docs, still
        // allow non-growing in-place refreshes of an already-protected entry until `sync-mls`
        // settles the legacy excess.
        if replacing_existing_protected_bytes.is_some()
            && projected_bytes <= current_protected_bytes
        {
            Ok(())
        } else {
            Err(DocCacheOverflowReason::TotalByteLimit)
        }
    }

    /// Trim unpinned, non-awaiting-rewrap local doc snapshots/policies (and excess older rollback
    /// versions) down toward `MAX_LOCAL_DOC_DOCS` / `MAX_LOCAL_DOC_TOTAL_BYTES`, strictly
    /// preserving the head snapshot and policy of every key in `self.pending_doc_rewrap_keys`.
    /// Returns the number of cached snapshot/policy entries removed.
    pub fn prune_unpinned_doc_cache_to_bounds(&mut self) -> usize {
        let before = self
            .living_doc_snapshots
            .values()
            .map(Vec::len)
            .sum::<usize>()
            + self.living_doc_policies.len();
        self.enforce_doc_cache_bounds_with_pinned(&BTreeSet::new());
        let after = self
            .living_doc_snapshots
            .values()
            .map(Vec::len)
            .sum::<usize>()
            + self.living_doc_policies.len();
        before.saturating_sub(after)
    }

    fn total_doc_cache_bytes(&self) -> usize {
        let snap_bytes: usize = self
            .living_doc_snapshots
            .values()
            .flat_map(|v| v.iter())
            .map(|s| s.body_markdown.len())
            .sum();
        let pol_bytes: usize = self
            .living_doc_policies
            .values()
            .map(|p| p.body_markdown.len())
            .sum();
        snap_bytes.saturating_add(pol_bytes)
    }

    fn enforce_doc_cache_bounds_with_pinned(&mut self, pinned_keys: &BTreeSet<String>) {
        // Enforce `MAX_LOCAL_DOC_DOCS` (64) per channel on snapshots (matching the server's
        // per-channel limit so one channel's small docs never evict another channel's slots).
        loop {
            let mut per_chn: BTreeMap<String, usize> = BTreeMap::new();
            for k in self.living_doc_snapshots.keys() {
                *per_chn.entry(doc_cache_key_channel(k)).or_insert(0) += 1;
            }
            let over_chns: BTreeSet<String> = per_chn
                .into_iter()
                .filter(|(_, count)| *count > MAX_LOCAL_DOC_DOCS)
                .map(|(chn, _)| chn)
                .collect();
            if over_chns.is_empty() {
                break;
            }
            // Never evict active `pinned_keys` OR any channel's awaiting-rewrap head in
            // `pending_doc_rewrap_keys`.
            let victim = self
                .living_doc_snapshots
                .iter()
                .filter(|(k, _)| {
                    over_chns.contains(&doc_cache_key_channel(k))
                        && !pinned_keys.contains(k.as_str())
                        && !self.is_pending_doc_snap_key(k)
                })
                .min_by_key(|(_, list)| list.iter().map(|s| s.saved_at_ms).max().unwrap_or(0))
                .map(|(k, _)| k.clone());
            match victim {
                Some(k) => {
                    let _ = self.living_doc_snapshots.remove(&k);
                }
                None => break,
            }
        }
        // Enforce `MAX_LOCAL_DOC_DOCS` (64) per channel on policies.
        loop {
            let mut per_chn: BTreeMap<String, usize> = BTreeMap::new();
            for k in self.living_doc_policies.keys() {
                *per_chn.entry(doc_cache_key_channel(k)).or_insert(0) += 1;
            }
            let over_chns: BTreeSet<String> = per_chn
                .into_iter()
                .filter(|(_, count)| *count > MAX_LOCAL_DOC_DOCS)
                .map(|(chn, _)| chn)
                .collect();
            if over_chns.is_empty() {
                break;
            }
            let victim = self
                .living_doc_policies
                .iter()
                .filter(|(k, _)| {
                    over_chns.contains(&doc_cache_key_channel(k))
                        && !pinned_keys.contains(k.as_str())
                        && !self.is_pending_doc_policy_key(k)
                })
                .min_by_key(|(_, p)| p.saved_at_ms)
                .map(|(k, _)| k.clone());
            match victim {
                Some(k) => {
                    let _ = self.living_doc_policies.remove(&k);
                }
                None => break,
            }
        }
        while self.total_doc_cache_bytes() > MAX_LOCAL_DOC_TOTAL_BYTES {
            // Evict oldest snapshot first:
            // - priority 0: non-pinned, non-pending docs
            // - priority 1: older historical versions (`list.len() > 1`) of awaiting-rewrap or
            //   active `pinned_keys` docs (ALWAYS keeping the newest head intact!)
            let victim_snap = self
                .living_doc_snapshots
                .iter()
                .filter_map(|(k, list)| {
                    if list.is_empty() {
                        return None;
                    }
                    let is_protected =
                        pinned_keys.contains(k.as_str()) || self.is_pending_doc_snap_key(k);
                    if is_protected && list.len() <= 1 {
                        return None;
                    }
                    let oldest = list.first()?;
                    let prio: u8 = u8::from(is_protected);
                    Some((prio, oldest.saved_at_ms, oldest.version, k.clone()))
                })
                .min();
            if let Some((_, _, _, k)) = victim_snap {
                if let Some(list) = self.living_doc_snapshots.get_mut(&k) {
                    if !list.is_empty() {
                        let _ = list.remove(0);
                    }
                    if list.is_empty() {
                        let _ = self.living_doc_snapshots.remove(&k);
                    }
                }
                continue;
            }
            let victim_pol = self
                .living_doc_policies
                .iter()
                .filter(|(k, _)| {
                    !pinned_keys.contains(k.as_str()) && !self.is_pending_doc_policy_key(k)
                })
                .min_by_key(|(_, p)| p.saved_at_ms)
                .map(|(k, _)| k.clone());
            match victim_pol {
                Some(k) => {
                    let _ = self.living_doc_policies.remove(&k);
                }
                None => break,
            }
        }
    }

    /// Prune expired cached decrypted messages (`expires_at_ms <= now_ms`) and enforce
    /// bounded count (`<= 512`) and total payload bytes (`<= 4 MiB`).
    pub fn prune_cached_messages(&mut self, now_ms: u64) {
        self.cached_messages
            .retain(|_, m| m.expires_at_ms.is_none_or(|exp| exp > now_ms));
        while self.cached_messages.len() > MAX_CACHED_MLS_MESSAGES
            || self
                .cached_messages
                .values()
                .map(|m| m.raw_payload_bytes.len())
                .sum::<usize>()
                > MAX_CACHED_MLS_MESSAGE_BYTES
        {
            let victim = self
                .cached_messages
                .iter()
                .min_by_key(|(_, m)| (m.created_at_ms, m.event_id.clone()))
                .map(|(k, _)| k.clone());
            match victim {
                Some(k) => {
                    let _ = self.cached_messages.remove(&k);
                }
                None => break,
            }
        }
    }

    /// Cache a decrypted MLS application message (never calling this for burn-on-read
    /// `delete_after_read_ms = 0` messages) and enforce bounds.
    pub fn record_cached_message(&mut self, msg: CachedMlsMessage, now_ms: u64) {
        if msg.raw_payload_bytes.len() > MAX_CACHED_MLS_MESSAGE_BYTES {
            return;
        }
        self.cached_messages.insert(msg.event_id.clone(), msg);
        self.prune_cached_messages(now_ms);
    }

    /// Remove one cached message entry (for example when cancelling a pending scheduled DM).
    pub fn remove_cached_message(&mut self, event_id: &str) -> bool {
        self.cached_messages.remove(event_id).is_some()
    }

    fn pending_scheduled_dm_key(dm_id: &str, idempotency_key: &str) -> String {
        format!("{dm_id}:{idempotency_key}")
    }

    /// Prune expired pending idempotent scheduled-DM requests and enforce bounded count.
    pub fn prune_pending_scheduled_dm_requests(&mut self, now_ms: u64) {
        self.pending_scheduled_dm_requests
            .retain(|_, req| req.expires_at_ms > now_ms);
        while self.pending_scheduled_dm_requests.len() > MAX_PENDING_SCHEDULED_DM_REQUESTS {
            let victim = self
                .pending_scheduled_dm_requests
                .iter()
                .min_by_key(|(_, r)| (r.created_at_ms, r.idempotency_key.clone()))
                .map(|(k, _)| k.clone());
            match victim {
                Some(k) => {
                    let _ = self.pending_scheduled_dm_requests.remove(&k);
                }
                None => break,
            }
        }
    }

    /// Persist an in-flight signed scheduled-DM request envelope for byte-identical retry under
    /// `--idempotency-key` before transmitting it to the server.
    pub fn record_pending_scheduled_dm_request(
        &mut self,
        req: PendingScheduledDmRequest,
        now_ms: u64,
    ) {
        let key = Self::pending_scheduled_dm_key(&req.dm_id, &req.idempotency_key);
        self.pending_scheduled_dm_requests.insert(key, req);
        self.prune_pending_scheduled_dm_requests(now_ms);
    }

    /// Look up a non-expired persisted signed scheduled-DM request for `(dm_id, idempotency_key)`.
    #[must_use]
    pub fn get_pending_scheduled_dm_request(
        &self,
        dm_id: &str,
        idempotency_key: &str,
        now_ms: u64,
    ) -> Option<&PendingScheduledDmRequest> {
        let key = Self::pending_scheduled_dm_key(dm_id, idempotency_key);
        self.pending_scheduled_dm_requests
            .get(&key)
            .filter(|req| req.expires_at_ms > now_ms)
    }

    /// Remove a definitively rejected pending scheduled-DM request.
    pub fn remove_pending_scheduled_dm_request(
        &mut self,
        dm_id: &str,
        idempotency_key: &str,
    ) -> bool {
        let key = Self::pending_scheduled_dm_key(dm_id, idempotency_key);
        self.pending_scheduled_dm_requests.remove(&key).is_some()
    }

    /// Mark an idempotent scheduled-DM request completed after the server returns `201 Created`:
    /// immediately zeroizes and clears `request_json_bytes` (leaving zero decryptable ciphertext
    /// or plaintext on disk) while retaining the non-sensitive `ScheduledDmViewDto` receipt and
    /// `payload_sha384` commitment for the 24 h idempotency window.
    pub fn mark_scheduled_dm_request_completed(
        &mut self,
        dm_id: &str,
        idempotency_key: &str,
        receipt_json: Vec<u8>,
        now_ms: u64,
    ) {
        let key = Self::pending_scheduled_dm_key(dm_id, idempotency_key);
        if let Some(entry) = self.pending_scheduled_dm_requests.get_mut(&key) {
            entry.request_json_bytes.zeroize();
            entry.request_json_bytes.clear();
            entry.completed_receipt_json = Some(receipt_json);
            entry.expires_at_ms = entry
                .created_at_ms
                .saturating_add(PENDING_SCHEDULED_DM_TTL_MS);
        }
        self.prune_pending_scheduled_dm_requests(now_ms);
    }

    fn topic_receive_key(channel_id: &str, topic: &str) -> String {
        format!("{channel_id}/{topic}")
    }

    /// Look up the persisted advancing receive-ratchet snapshot for `(channel_id, topic)` strictly
    /// when its stored `mls_epoch` matches `expected_epoch`.
    #[must_use]
    pub fn get_topic_receive_state(
        &self,
        channel_id: &str,
        topic: &str,
        expected_epoch: u64,
    ) -> Option<&PersistedTopicReceiveState> {
        let key = Self::topic_receive_key(channel_id, topic);
        self.topic_receive_snapshots
            .get(&key)
            .filter(|s| s.mls_epoch == expected_epoch)
    }

    /// Estimated aggregate serialized bytes across all persisted per-topic receive-ratchet snapshots.
    #[must_use]
    pub fn total_topic_receive_snapshot_bytes(&self) -> usize {
        self.topic_receive_snapshots
            .iter()
            .map(|(k, v)| {
                k.len()
                    .saturating_add(16)
                    .saturating_add(v.group.estimated_encoded_bytes())
            })
            .sum()
    }

    /// Evict the single oldest disposable per-topic receive-ratchet snapshot (optionally
    /// protecting `protect_key`), returning `true` if an entry was removed.
    pub fn evict_oldest_topic_receive_snapshot(&mut self, protect_key: Option<&str>) -> bool {
        let victim = self
            .topic_receive_snapshots
            .iter()
            .filter(|(k, _)| protect_key.is_none_or(|p| k.as_str() != p))
            .min_by_key(|(k, s)| (s.updated_at_ms, k.as_str()))
            .map(|(k, _)| k.clone());
        match victim {
            Some(k) => self.topic_receive_snapshots.remove(&k).is_some(),
            None => false,
        }
    }

    /// Persist an updated same-epoch per-topic receive-ratchet snapshot, bounding both total count
    /// (`<= MAX_TOPIC_RECEIVE_SNAPSHOTS`) and aggregate serialized footprint
    /// (`<= MAX_TOPIC_RECEIVE_SNAPSHOTS_TOTAL_BYTES`) via LRU eviction.
    pub fn put_topic_receive_state(
        &mut self,
        channel_id: &str,
        topic: &str,
        mls_epoch: u64,
        group: PersistedMlsGroupState,
        now_ms: u64,
    ) {
        let key = Self::topic_receive_key(channel_id, topic);
        if key
            .len()
            .saturating_add(16)
            .saturating_add(group.estimated_encoded_bytes())
            > MAX_TOPIC_RECEIVE_SNAPSHOTS_TOTAL_BYTES
        {
            return;
        }
        self.topic_receive_snapshots.insert(
            key.clone(),
            PersistedTopicReceiveState {
                mls_epoch,
                updated_at_ms: now_ms,
                group,
            },
        );
        while self.topic_receive_snapshots.len() > MAX_TOPIC_RECEIVE_SNAPSHOTS
            || self.total_topic_receive_snapshot_bytes() > MAX_TOPIC_RECEIVE_SNAPSHOTS_TOTAL_BYTES
        {
            if !self.evict_oldest_topic_receive_snapshot(Some(key.as_str())) {
                break;
            }
        }
    }

    /// Prune and zeroize every per-topic receive-ratchet snapshot for `channel_id` whose epoch
    /// differs from `keep_epoch` (`None` removes all topic snapshots for the channel), preserving
    /// strict `max_past_epochs(0)` forward secrecy on every epoch advance.
    pub fn prune_topic_receive_states_for_channel(
        &mut self,
        channel_id: &str,
        keep_epoch: Option<u64>,
    ) {
        let prefix = format!("{channel_id}/");
        self.topic_receive_snapshots.retain(|k, v| {
            if !k.starts_with(&prefix) {
                return true;
            }
            keep_epoch == Some(v.mls_epoch)
        });
    }

    /// Return `true` when `msg_id` was retained solely due to a `--topic`-filtered OpenMLS
    /// `TooDistantInTheFuture` forward-distance deferral.
    #[must_use]
    pub fn is_forward_distance_pending(&self, msg_id: &str) -> bool {
        self.pending_forward_distance_msg_ids.contains(msg_id)
    }

    /// Return `true` when `m` is a genuinely irreplaceable disappearing delivery (never a
    /// `--topic`-deferred forward-distance row, which stays bounded and evictable so forged
    /// far-generation rows can never exhaust topic read allowances).
    fn is_irreplaceable_pending(&self, m: &PersistedPendingUndecryptedMessage) -> bool {
        !self.is_forward_distance_pending(&m.msg_id) && m.retention_priority() > 0
    }

    /// Eviction ordering rank for pending undecrypted rows:
    /// - `0`: `--topic`-deferred forward-distance row (evict FIRST!)
    /// - `1`: refetchable ordinary row (`delete_after_read_ms == None`)
    /// - `2`: genuine timed disappearing row (`delete_after_read_ms > 0`)
    /// - `3`: genuine zero-delay burn-on-read (`delete_after_read_ms == Some(0)`)
    fn pending_eviction_priority_with(
        fd_ids: &BTreeSet<String>,
        m: &PersistedPendingUndecryptedMessage,
    ) -> u8 {
        if fd_ids.contains(&m.msg_id) {
            0
        } else {
            m.retention_priority().saturating_add(1)
        }
    }

    fn prune_stale_forward_distance_ids(&mut self) {
        if self.pending_forward_distance_msg_ids.is_empty() {
            return;
        }
        let live_ids: BTreeSet<&str> = self
            .pending_undecrypted_messages
            .values()
            .flat_map(|v| v.iter().map(|m| m.msg_id.as_str()))
            .collect();
        self.pending_forward_distance_msg_ids
            .retain(|id| live_ids.contains(id.as_str()));
    }

    /// Evict all `--topic`-deferred forward-distance pending rows on `channel_id` (used before
    /// ever refusing a `--topic` read), returning how many rows were removed.
    pub fn evict_forward_distance_pending_for_channel(&mut self, channel_id: &str) -> usize {
        if self.pending_forward_distance_msg_ids.is_empty() {
            return 0;
        }
        let Some(list) = self.pending_undecrypted_messages.get_mut(channel_id) else {
            return 0;
        };
        let before = list.len();
        let fd_ids = &mut self.pending_forward_distance_msg_ids;
        list.retain(|m| !fd_ids.remove(&m.msg_id));
        let removed = before.saturating_sub(list.len());
        if list.is_empty() {
            let _ = self.pending_undecrypted_messages.remove(channel_id);
        }
        removed
    }

    /// Return detailed irreplaceable (`delete_after_read_ms.is_some()` and NOT a `--topic`-deferred
    /// forward-distance row) pending-undecrypted slot and byte usage for `channel_id` and globally
    /// across `mls-state.enc` after excluding expired entries (`retain_until_ms <= now_ms`) and
    /// evictable ordinary/forward-distance entries.
    #[must_use]
    pub fn irreplaceable_pending_usage(
        &self,
        channel_id: &str,
        now_ms: u64,
    ) -> IrreplaceablePendingUsage {
        let (used_channel_slots, used_channel_bytes) = self
            .pending_undecrypted_messages
            .get(channel_id)
            .map(|list| {
                list.iter()
                    .filter(|m| m.retain_until_ms > now_ms && self.is_irreplaceable_pending(m))
                    .fold((0usize, 0usize), |(c, b), m| {
                        (c + 1, b.saturating_add(m.wire_dto_json.len()))
                    })
            })
            .unwrap_or((0, 0));
        let used_global_bytes: usize = self
            .pending_undecrypted_messages
            .values()
            .flat_map(|v| v.iter())
            .filter(|m| m.retain_until_ms > now_ms && self.is_irreplaceable_pending(m))
            .map(|m| m.wire_dto_json.len())
            .sum();
        let avail_channel_slots =
            MAX_PENDING_UNDECRYPTED_PER_CHANNEL.saturating_sub(used_channel_slots);
        let avail_channel_bytes =
            MAX_PENDING_UNDECRYPTED_PER_CHANNEL_BYTES.saturating_sub(used_channel_bytes);
        let avail_global_bytes =
            MAX_PENDING_UNDECRYPTED_TOTAL_BYTES.saturating_sub(used_global_bytes);
        IrreplaceablePendingUsage {
            used_channel_slots,
            used_channel_bytes,
            used_global_bytes,
            avail_channel_slots,
            avail_channel_bytes,
            avail_global_bytes,
        }
    }

    /// Return `(available_slots_for_channel, available_global_bytes)` remaining for irreplaceable
    /// (`delete_after_read_ms.is_some()`) retained messages after accounting for non-expired
    /// irreplaceable entries already stored (refetchable `delete_after_read_ms == None` entries
    /// yield freely to irreplaceable entries).
    #[must_use]
    pub fn available_irreplaceable_pending_capacity(
        &self,
        channel_id: &str,
        now_ms: u64,
    ) -> (usize, usize) {
        let u = self.irreplaceable_pending_usage(channel_id, now_ms);
        (
            u.avail_channel_slots,
            u.avail_channel_bytes.min(u.avail_global_bytes),
        )
    }

    /// Return the persisted unfiltered `GET /messages` watermark for `channel_id`, if any.
    #[must_use]
    pub fn unfiltered_read_watermark(&self, channel_id: &str) -> Option<UnfilteredReadWatermark> {
        self.unfiltered_read_watermarks.get(channel_id).copied()
    }

    /// Monotonically advance the unfiltered `GET /messages` watermark for `channel_id`, returning
    /// `true` if the persisted watermark changed.
    pub fn record_unfiltered_read_watermark(
        &mut self,
        channel_id: &str,
        max_epoch: u64,
        max_event_id: u64,
    ) -> bool {
        let prev = self.unfiltered_read_watermarks.get(channel_id).copied();
        let next = match prev {
            Some(old) => UnfilteredReadWatermark {
                max_epoch: old.max_epoch.max(max_epoch),
                max_event_id: old.max_event_id.max(max_event_id),
            },
            None => UnfilteredReadWatermark {
                max_epoch,
                max_event_id,
            },
        };
        if prev == Some(next) {
            return false;
        }
        self.unfiltered_read_watermarks
            .insert(channel_id.to_string(), next);
        while self.unfiltered_read_watermarks.len() > MAX_UNFILTERED_READ_WATERMARKS {
            let victim = self
                .unfiltered_read_watermarks
                .keys()
                .find(|k| {
                    k.as_str() != channel_id
                        && !self.pending_undecrypted_messages.contains_key(k.as_str())
                })
                .or_else(|| {
                    self.unfiltered_read_watermarks
                        .keys()
                        .find(|k| k.as_str() != channel_id)
                })
                .cloned();
            let Some(k) = victim else {
                break;
            };
            let _ = self.unfiltered_read_watermarks.remove(&k);
        }
        true
    }

    /// Evict disposable entries in a single size-aware pass until at least `target_plain_bytes`
    /// of estimated serialized plaintext have been reclaimed (or zero disposables remain), strictly
    /// preserving live MLS group state, awaiting-rewrap docs, and irreplaceable disappearing
    /// pending messages (`delete_after_read_ms.is_some()`):
    /// 1. Disposable per-topic receive-ratchet snapshots (oldest first)
    /// 2. Already-decrypted `cached_messages` (oldest first)
    /// 3. Refetchable priority-0 (`delete_after_read_ms == None`) `pending_undecrypted_messages`
    /// 4. Refetchable `cached_device_keys` (evicted before docs since pubkeys can always be refetched)
    /// 5. Unpinned, non-awaiting-rewrap `living_doc_snapshots` / `living_doc_policies` (oldest first)
    ///
    /// Returns the estimated plaintext bytes reclaimed (`0` when no disposable entries remain).
    pub fn evict_disposables_for_state_budget(&mut self, target_plain_bytes: usize) -> usize {
        if target_plain_bytes == 0 {
            return 0;
        }
        let mut freed: usize = 0;

        // Stage 1: disposable per-topic receive-ratchet snapshots (oldest first).
        while freed < target_plain_bytes {
            let Some(oldest_key) = self
                .topic_receive_snapshots
                .iter()
                .min_by_key(|(k, v)| (v.updated_at_ms, k.as_str()))
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(removed) = self.topic_receive_snapshots.remove(&oldest_key) {
                let entry_bytes = oldest_key
                    .len()
                    .saturating_add(removed.group.group_id.len())
                    .saturating_add(
                        removed
                            .group
                            .entries
                            .iter()
                            .map(|(k, v)| k.len().saturating_add(v.len()))
                            .sum::<usize>(),
                    )
                    .max(1);
                freed = freed.saturating_add(entry_bytes);
            } else {
                break;
            }
        }
        if freed >= target_plain_bytes {
            return freed;
        }

        // Stage 2: already-decrypted `cached_messages` (oldest first).
        if !self.cached_messages.is_empty() {
            let mut order: Vec<(u64, String)> = self
                .cached_messages
                .iter()
                .map(|(k, m)| (m.created_at_ms, k.clone()))
                .collect();
            order.sort();
            for (_, k) in order {
                if freed >= target_plain_bytes {
                    return freed;
                }
                if let Some(m) = self.cached_messages.remove(&k) {
                    freed = freed.saturating_add(
                        m.raw_payload_bytes
                            .len()
                            .saturating_add(m.event_id.len())
                            .saturating_add(64),
                    );
                }
            }
        }
        if freed >= target_plain_bytes {
            return freed;
        }

        // Stage 3: evictable (`--topic` forward-distance first, then refetchable ordinary
        // `delete_after_read_ms == None`) pending undecrypted rows only — NEVER drop genuine
        // irreplaceable burn-on-read / disappearing deliveries.
        let fd_ref = &self.pending_forward_distance_msg_ids;
        let mut prio0: Vec<(u8, u64, u64, String, String)> = Vec::new();
        for (chn, list) in &self.pending_undecrypted_messages {
            for m in list {
                let is_fd = fd_ref.contains(&m.msg_id);
                if is_fd || m.retention_priority() == 0 {
                    let prio = Self::pending_eviction_priority_with(fd_ref, m);
                    prio0.push((
                        prio,
                        m.retain_until_ms,
                        m.created_at_ms,
                        chn.clone(),
                        m.msg_id.clone(),
                    ));
                }
            }
        }
        prio0.sort();
        for (_, _, _, chn_k, msg_id) in prio0 {
            if freed >= target_plain_bytes {
                return freed;
            }
            if let Some(list) = self.pending_undecrypted_messages.get_mut(&chn_k)
                && let Some(pos) = list.iter().position(|m| m.msg_id == msg_id)
            {
                let removed = list.remove(pos);
                let _ = self.pending_forward_distance_msg_ids.remove(&removed.msg_id);
                freed = freed.saturating_add(removed.wire_dto_json.len().saturating_add(48));
                if list.is_empty() {
                    let _ = self.pending_undecrypted_messages.remove(&chn_k);
                }
            }
        }
        if freed >= target_plain_bytes {
            return freed;
        }

        // Stage 4: refetchable `cached_device_keys` (always refetchable from `/devices`, so drop
        // before unpinned local living-doc snapshots that may be the only local rollback copy).
        while freed < target_plain_bytes {
            let Some(first_key) = self.cached_device_keys.keys().next().copied() else {
                break;
            };
            if let Some(pk) = self.cached_device_keys.remove(&first_key) {
                freed = freed.saturating_add(pk.len().saturating_add(24));
            } else {
                break;
            }
        }
        if freed >= target_plain_bytes {
            return freed;
        }

        // Stage 5: unpinned, non-awaiting-rewrap `living_doc_snapshots` and `living_doc_policies`
        // (oldest first), never touching entries in `pending_doc_rewrap_keys`.
        while freed < target_plain_bytes {
            let victim = self
                .living_doc_snapshots
                .iter()
                .filter(|(k, list)| !list.is_empty() && !self.is_pending_doc_snap_key(k))
                .map(|(k, list)| {
                    (
                        list.first().map(|s| s.saved_at_ms).unwrap_or(0),
                        k.as_str(),
                        false,
                    )
                })
                .chain(
                    self.living_doc_policies
                        .iter()
                        .filter(|(k, _)| !self.is_pending_doc_policy_key(k))
                        .map(|(k, p)| (p.saved_at_ms, k.as_str(), true)),
                )
                .min()
                .map(|(_, k, is_pol)| (k.to_string(), is_pol));
            let Some((k, is_policy)) = victim else {
                break;
            };
            if is_policy {
                if let Some(pol) = self.living_doc_policies.remove(&k) {
                    freed = freed.saturating_add(pol.body_markdown.len().saturating_add(64));
                }
            } else if let Some(list) = self.living_doc_snapshots.get_mut(&k) {
                if !list.is_empty() {
                    let removed = list.remove(0);
                    freed = freed.saturating_add(removed.body_markdown.len().saturating_add(64));
                }
                if list.is_empty() {
                    let _ = self.living_doc_snapshots.remove(&k);
                }
            }
        }
        freed
    }

    /// Evict a single disposable entry to reclaim serialized space in `mls-state.enc`.
    pub fn evict_one_disposable_for_state_budget(&mut self) -> bool {
        self.evict_disposables_for_state_budget(1) > 0
    }

    /// Return the channel IDs currently holding non-expired irreplaceable pending messages so an
    /// operator hitting global capacity knows which channel/DM to read to free space.
    #[must_use]
    pub fn channels_with_irreplaceable_pending(&self, now_ms: u64) -> Vec<String> {
        self.pending_undecrypted_messages
            .iter()
            .filter(|(_, list)| {
                list.iter()
                    .any(|m| m.retain_until_ms > now_ms && self.is_irreplaceable_pending(m))
            })
            .map(|(chn, _)| chn.clone())
            .collect()
    }

    /// Drop ONLY expired retained undecrypted encrypted wire envelopes (`retain_until_ms <= now_ms`)
    /// without evicting any live irreplaceable rows (used on `mls-state.enc` load so upgraded
    /// states loaded from disk never lose live retained burn-on-read deliveries before recovery).
    pub fn prune_expired_pending_undecrypted_messages(&mut self, now_ms: u64) {
        for list in self.pending_undecrypted_messages.values_mut() {
            list.retain(|m| m.retain_until_ms > now_ms);
        }
        self.pending_undecrypted_messages
            .retain(|_, list| !list.is_empty());
        self.prune_stale_forward_distance_ids();
    }

    /// Prune expired retained undecrypted encrypted wire envelopes (`retain_until_ms <= now_ms`)
    /// and enforce per-channel count (`<= MAX_PENDING_UNDECRYPTED_PER_CHANNEL`), per-channel byte
    /// (`<= MAX_PENDING_UNDECRYPTED_PER_CHANNEL_BYTES`), and aggregate byte
    /// (`<= MAX_PENDING_UNDECRYPTED_TOTAL_BYTES`) caps, ALWAYS evicting `--topic`-deferred
    /// forward-distance rows (`rank 0`) and refetchable ordinary messages (`rank 1`) before timed
    /// disappearing (`rank 2`) and zero-delay burn-on-read (`rank 3`) copies.
    pub fn prune_pending_undecrypted_messages(&mut self, now_ms: u64) {
        self.prune_pending_undecrypted_messages_with_headroom(None, now_ms, 0, 0);
    }

    fn prune_pending_undecrypted_messages_with_headroom(
        &mut self,
        only_channel: Option<&str>,
        now_ms: u64,
        extra_slots: usize,
        extra_bytes: usize,
    ) {
        self.prune_expired_pending_undecrypted_messages(now_ms);
        let cap_ch_slots = MAX_PENDING_UNDECRYPTED_PER_CHANNEL.saturating_add(extra_slots);
        let cap_ch_bytes = MAX_PENDING_UNDECRYPTED_PER_CHANNEL_BYTES.saturating_add(extra_bytes);
        // Keep the global irreplaceable byte ceiling strictly at `MAX_PENDING_UNDECRYPTED_TOTAL_BYTES`
        // (24 MiB) even during a bounded legacy probe so no probe can ever lift global bytes above
        // 24 MiB and cause another channel's write to evict disappearing rows.
        let cap_global_bytes = MAX_PENDING_UNDECRYPTED_TOTAL_BYTES;
        let fd_ids = &mut self.pending_forward_distance_msg_ids;
        let trim_channel_list = |list: &mut Vec<PersistedPendingUndecryptedMessage>,
                                 fd_set: &mut BTreeSet<String>,
                                 max_slots: usize,
                                 max_bytes: usize| {
            // Always cap `--topic`-deferred forward-distance rows per channel (oldest dropped)
            // before checking aggregate slot/byte ceilings.
            while list
                .iter()
                .filter(|m| fd_set.contains(&m.msg_id))
                .count()
                > MAX_FORWARD_DISTANCE_PENDING_PER_CHANNEL
            {
                let victim_idx = list
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| fd_set.contains(&m.msg_id))
                    .min_by_key(|(idx, m)| (m.retain_until_ms, m.created_at_ms, *idx))
                    .map(|(idx, _)| idx);
                match victim_idx {
                    Some(idx) => {
                        let removed = list.remove(idx);
                        let _ = fd_set.remove(&removed.msg_id);
                    }
                    None => break,
                }
            }
            while list.len() > max_slots
                || list.iter().map(|m| m.wire_dto_json.len()).sum::<usize>() > max_bytes
            {
                let victim_idx = list
                    .iter()
                    .enumerate()
                    .min_by_key(|(idx, m)| {
                        let prio = Self::pending_eviction_priority_with(fd_set, m);
                        (prio, m.retain_until_ms, m.created_at_ms, *idx)
                    })
                    .map(|(idx, _)| idx)
                    .unwrap_or(0);
                let removed = list.remove(victim_idx);
                let _ = fd_set.remove(&removed.msg_id);
            }
        };
        if let Some(chn) = only_channel {
            if let Some(list) = self.pending_undecrypted_messages.get_mut(chn) {
                trim_channel_list(list, fd_ids, cap_ch_slots, cap_ch_bytes);
            }
        } else {
            for list in self.pending_undecrypted_messages.values_mut() {
                trim_channel_list(list, fd_ids, cap_ch_slots, cap_ch_bytes);
            }
        }
        self.pending_undecrypted_messages
            .retain(|_, list| !list.is_empty());
        while self
            .pending_undecrypted_messages
            .values()
            .flat_map(|v| v.iter())
            .map(|m| m.wire_dto_json.len())
            .sum::<usize>()
            > cap_global_bytes
        {
            let fd_ref = &self.pending_forward_distance_msg_ids;
            let victim = self
                .pending_undecrypted_messages
                .iter()
                .flat_map(|(chn, list)| {
                    list.iter().enumerate().map(move |(idx, m)| {
                        let prio = Self::pending_eviction_priority_with(fd_ref, m);
                        (prio, m.retain_until_ms, m.created_at_ms, chn.clone(), idx)
                    })
                })
                .min();
            match victim {
                Some((_, _, _, chn, idx)) => {
                    if let Some(list) = self.pending_undecrypted_messages.get_mut(&chn) {
                        if idx < list.len() {
                            let removed = list.remove(idx);
                            let _ = self.pending_forward_distance_msg_ids.remove(&removed.msg_id);
                        }
                        if list.is_empty() {
                            let _ = self.pending_undecrypted_messages.remove(&chn);
                        }
                    }
                }
                None => break,
            }
        }
        self.prune_stale_forward_distance_ids();
    }

    /// Retain a transiently undecrypted encrypted wire DTO (`EncryptedChannelMessageViewDto`,
    /// strictly ciphertext/metadata with zero plaintext) so a subsequent `hgy dm read` or
    /// `hgy channel read` can decrypt it after a transient key-lookup or `/mls/commits` failure
    /// even if the server already burned a `delete_after_read_ms = 0` copy.
    ///
    /// Refetchable ordinary messages (`delete_after_read_ms == None`) NEVER evict irreplaceable
    /// consumed/disappearing messages (`delete_after_read_ms.is_some()`).
    pub fn record_pending_undecrypted_message(
        &mut self,
        channel_id: &str,
        dto: &EncryptedChannelMessageViewDto,
        now_ms: u64,
    ) {
        self.record_pending_undecrypted_message_inner(channel_id, dto, now_ms, None, 0, 0, false);
    }

    /// Variant of [`Self::record_pending_undecrypted_message`] granting bounded temporary
    /// `(extra_slots, extra_bytes)` headroom on `channel_id` (used strictly during bounded legacy
    /// recovery probes and subsequent local drain-only retries so a transient failure on the probe
    /// page never evicts previously retained burn-on-read deliveries).
    pub fn record_pending_undecrypted_message_with_headroom(
        &mut self,
        channel_id: &str,
        dto: &EncryptedChannelMessageViewDto,
        now_ms: u64,
        extra_slots: usize,
        extra_bytes: usize,
    ) {
        self.record_pending_undecrypted_message_with_headroom_at_server_time(
            channel_id,
            dto,
            now_ms,
            None,
            extra_slots,
            extra_bytes,
        );
    }

    /// Server-clock-aware variant of [`Self::record_pending_undecrypted_message_with_headroom`]
    /// that translates server-stamped `dto.expires_at_ms` into local wall-clock time via
    /// `server_now_ms` without altering wire timestamps inside `wire_dto_json`.
    pub fn record_pending_undecrypted_message_with_headroom_at_server_time(
        &mut self,
        channel_id: &str,
        dto: &EncryptedChannelMessageViewDto,
        now_ms: u64,
        server_now_ms: Option<u64>,
        extra_slots: usize,
        extra_bytes: usize,
    ) {
        self.record_pending_undecrypted_message_inner(
            channel_id,
            dto,
            now_ms,
            server_now_ms,
            extra_slots,
            extra_bytes,
            false,
        );
    }

    /// Retain a `--topic`-filtered `TooDistantInTheFuture` forward-distance wire envelope under
    /// strict DoS bounds: fixed 15-minute first-receipt window regardless of
    /// `delete_after_read_ms`, per-channel cap (`MAX_FORWARD_DISTANCE_PENDING_PER_CHANNEL = 8`,
    /// oldest dropped), priority-0 evictability, and zero impact on irreplaceable topic-read
    /// capacity.
    pub fn record_pending_forward_distance_message_with_headroom(
        &mut self,
        channel_id: &str,
        dto: &EncryptedChannelMessageViewDto,
        now_ms: u64,
        extra_slots: usize,
        extra_bytes: usize,
    ) {
        self.record_pending_forward_distance_message_with_headroom_at_server_time(
            channel_id,
            dto,
            now_ms,
            None,
            extra_slots,
            extra_bytes,
        );
    }

    /// Server-clock-aware variant of [`Self::record_pending_forward_distance_message_with_headroom`].
    pub fn record_pending_forward_distance_message_with_headroom_at_server_time(
        &mut self,
        channel_id: &str,
        dto: &EncryptedChannelMessageViewDto,
        now_ms: u64,
        server_now_ms: Option<u64>,
        extra_slots: usize,
        extra_bytes: usize,
    ) {
        self.record_pending_undecrypted_message_inner(
            channel_id,
            dto,
            now_ms,
            server_now_ms,
            extra_slots,
            extra_bytes,
            true,
        );
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "internal single choke-point combining server-clock translation, headroom bounds, and forward-distance eviction policy"
    )]
    fn record_pending_undecrypted_message_inner(
        &mut self,
        channel_id: &str,
        dto: &EncryptedChannelMessageViewDto,
        now_ms: u64,
        server_now_ms: Option<u64>,
        extra_slots: usize,
        extra_bytes: usize,
        forward_distance: bool,
    ) {
        let Ok(wire_dto_json) = serde_json::to_vec(dto) else {
            return;
        };
        let cap_ch_slots = MAX_PENDING_UNDECRYPTED_PER_CHANNEL.saturating_add(extra_slots);
        let cap_ch_bytes = MAX_PENDING_UNDECRYPTED_PER_CHANNEL_BYTES.saturating_add(extra_bytes);
        // Keep the global irreplaceable byte ceiling strictly at `MAX_PENDING_UNDECRYPTED_TOTAL_BYTES`
        // (24 MiB) even during a bounded legacy probe so no probe can ever lift global bytes above
        // 24 MiB and cause another channel's write to evict disappearing rows.
        let cap_global_bytes = MAX_PENDING_UNDECRYPTED_TOTAL_BYTES;
        if wire_dto_json.len() > cap_ch_bytes {
            return;
        }
        // Drop expired rows first so capacity checks reflect live entries accurately without
        // disturbing live entries held by other channels.
        self.prune_expired_pending_undecrypted_messages(now_ms);
        if forward_distance || dto.delete_after_read_ms.is_none() {
            let usage = self.irreplaceable_pending_usage(channel_id, now_ms);
            let irrep_slots = cap_ch_slots.saturating_sub(usage.used_channel_slots);
            let irrep_bytes = cap_ch_bytes
                .saturating_sub(usage.used_channel_bytes)
                .min(cap_global_bytes.saturating_sub(usage.used_global_bytes));
            let already_present = self
                .pending_undecrypted_messages
                .get(channel_id)
                .is_some_and(|l| l.iter().any(|m| m.msg_id == dto.msg_id));
            if !already_present && (irrep_slots == 0 || wire_dto_json.len() > irrep_bytes) {
                return;
            }
        }
        let max_retain = now_ms.saturating_add(PENDING_SCHEDULED_DM_TTL_MS);
        let local_dto_exp = (dto.expires_at_ms > 0).then(|| match server_now_ms {
            Some(srv_now) => crate::inbox_recovery::translate_server_deadline_to_local(
                dto.expires_at_ms,
                srv_now,
                now_ms,
            ),
            None => dto.expires_at_ms,
        });
        let retain_until_ms = if forward_distance {
            // Forward-distance `--topic` deferrals ALWAYS get one fixed non-sliding 15-minute
            // first-receipt window regardless of `delete_after_read_ms` (clamped tighter when
            // server expiry or short `delete_after_read_ms` is shorter) so forged high-generation
            // rows with `delete_after_read_ms = 24h` can never linger for 24 h.
            let mut effective_exp = now_ms.saturating_add(PENDING_UNDECRYPTED_RETRY_TTL_MS);
            if dto.delete_after_read_ms != Some(0) {
                if let Some(exp) = local_dto_exp {
                    effective_exp = effective_exp.min(exp);
                }
                if let Some(dar_ms) = dto.delete_after_read_ms
                    && dar_ms > 0
                {
                    effective_exp = effective_exp.min(now_ms.saturating_add(dar_ms));
                }
                if effective_exp <= now_ms {
                    let _ = self.remove_pending_undecrypted_message(channel_id, &dto.msg_id);
                    return;
                }
            }
            effective_exp
        } else if dto.delete_after_read_ms == Some(0) {
            // Zero-delay burn-on-read messages have already been purged on the server; grant one
            // fixed non-sliding 15-minute local retry window anchored strictly to first receipt.
            now_ms.saturating_add(PENDING_UNDECRYPTED_RETRY_TTL_MS)
        } else {
            let mut effective_exp = local_dto_exp
                .unwrap_or_else(|| now_ms.saturating_add(PENDING_UNDECRYPTED_RETRY_TTL_MS));
            if let Some(dar_ms) = dto.delete_after_read_ms {
                effective_exp = effective_exp.min(now_ms.saturating_add(dar_ms));
            }
            effective_exp = effective_exp.min(max_retain);
            if effective_exp <= now_ms {
                let _ = self.remove_pending_undecrypted_message(channel_id, &dto.msg_id);
                return;
            }
            effective_exp
        };
        if forward_distance {
            self.pending_forward_distance_msg_ids
                .insert(dto.msg_id.clone());
        } else {
            let _ = self.pending_forward_distance_msg_ids.remove(&dto.msg_id);
        }
        let list = self
            .pending_undecrypted_messages
            .entry(channel_id.to_string())
            .or_default();
        if let Some(existing) = list.iter_mut().find(|m| m.msg_id == dto.msg_id) {
            existing.mls_epoch = dto.mls_epoch;
            // NEVER extend an existing retry deadline on subsequent failed attempts: keep the
            // original first-receipt grace (or tighter server expiry) strictly monotonic downward.
            existing.retain_until_ms = existing.retain_until_ms.min(retain_until_ms);
            existing.wire_dto_json = wire_dto_json;
        } else {
            list.push(PersistedPendingUndecryptedMessage {
                msg_id: dto.msg_id.clone(),
                channel_id: channel_id.to_string(),
                mls_epoch: dto.mls_epoch,
                created_at_ms: dto.created_at_ms,
                retain_until_ms,
                wire_dto_json,
            });
        }
        self.prune_pending_undecrypted_messages_with_headroom(
            Some(channel_id),
            now_ms,
            extra_slots,
            extra_bytes,
        );
    }

    /// Remove a retained undecrypted message once it has been decrypted cleanly.
    pub fn remove_pending_undecrypted_message(&mut self, channel_id: &str, msg_id: &str) -> bool {
        let _ = self.pending_forward_distance_msg_ids.remove(msg_id);
        let Some(list) = self.pending_undecrypted_messages.get_mut(channel_id) else {
            return false;
        };
        let before = list.len();
        list.retain(|m| m.msg_id != msg_id);
        let removed = list.len() < before;
        if list.is_empty() {
            let _ = self.pending_undecrypted_messages.remove(channel_id);
        }
        removed
    }

    /// Drop any retained undecrypted envelopes for `channel_id` from past epochs (`< current_epoch`)
    /// that can never be decrypted under `max_past_epochs(0)`.
    pub fn prune_pending_undecrypted_below_epoch(&mut self, channel_id: &str, current_epoch: u64) {
        if let Some(list) = self.pending_undecrypted_messages.get_mut(channel_id) {
            list.retain(|m| m.mls_epoch >= current_epoch);
            if list.is_empty() {
                let _ = self.pending_undecrypted_messages.remove(channel_id);
            }
        }
        self.prune_stale_forward_distance_ids();
    }

    /// Return all non-expired retained undecrypted wire DTOs for `channel_id` for automatic retry.
    #[must_use]
    pub fn pending_undecrypted_for_channel(
        &self,
        channel_id: &str,
        now_ms: u64,
    ) -> Vec<EncryptedChannelMessageViewDto> {
        self.pending_undecrypted_for_channel_at_server_time(channel_id, now_ms, None)
    }

    /// Server-clock-aware variant of [`Self::pending_undecrypted_for_channel`]: checks BOTH local
    /// `retain_until_ms > now_ms` AND server-clock `dto.expires_at_ms > server_now_ms` (falling
    /// back to `now_ms` only when `server_now_ms` is absent) so skewed clocks neither drop live
    /// timed retries nor resurrect rows expired on the server after an NTP clock correction.
    #[must_use]
    pub fn pending_undecrypted_for_channel_at_server_time(
        &self,
        channel_id: &str,
        now_ms: u64,
        server_now_ms: Option<u64>,
    ) -> Vec<EncryptedChannelMessageViewDto> {
        let Some(list) = self.pending_undecrypted_messages.get(channel_id) else {
            return Vec::new();
        };
        let server_check_now = server_now_ms.unwrap_or(now_ms);
        list.iter()
            .filter(|m| m.retain_until_ms > now_ms)
            .filter_map(|m| {
                let dto: EncryptedChannelMessageViewDto =
                    serde_json::from_slice(&m.wire_dto_json).ok()?;
                if dto.delete_after_read_ms != Some(0)
                    && dto.expires_at_ms > 0
                    && dto.expires_at_ms <= server_check_now
                {
                    return None;
                }
                Some(dto)
            })
            .collect()
    }

    /// Pre-HTTP variant checking only the already-translated local `retain_until_ms > now_ms`
    /// deadline so hosts with positive clock skew still detect drainable local pending rows before
    /// an HTTP response supplies a fresh `Date` header.
    #[must_use]
    pub fn pending_undecrypted_for_channel_by_local_deadline(
        &self,
        channel_id: &str,
        now_ms: u64,
    ) -> Vec<EncryptedChannelMessageViewDto> {
        let Some(list) = self.pending_undecrypted_messages.get(channel_id) else {
            return Vec::new();
        };
        list.iter()
            .filter(|m| m.retain_until_ms > now_ms)
            .filter_map(|m| serde_json::from_slice(&m.wire_dto_json).ok())
            .collect()
    }
}

fn decode_mls_state_plain(path: &Path, plain: &[u8]) -> Result<LocalMlsStateV1, MlsStateError> {
    match postcard::from_bytes(plain) {
        Ok(s) => Ok(s),
        Err(primary_err) => postcard::from_bytes::<LegacyLocalMlsStateV1WithForwardDistance>(plain)
            .map(LocalMlsStateV1::from)
            .or_else(|_| {
                postcard::from_bytes::<LegacyLocalMlsStateV1WithUnfilteredWatermarks>(plain)
                    .map(LocalMlsStateV1::from)
            })
        .or_else(|_| {
            postcard::from_bytes::<LegacyLocalMlsStateV1WithPendingDocRewraps>(plain)
                .map(LocalMlsStateV1::from)
        })
        .or_else(|_| {
            postcard::from_bytes::<LegacyLocalMlsStateV1WithSettledEpochs>(plain)
                .map(LocalMlsStateV1::from)
        })
            .or_else(|_| {
                postcard::from_bytes::<LegacyLocalMlsStateV1WithPendingRejoins>(plain)
                    .map(LocalMlsStateV1::from)
            })
            .or_else(|_| {
                postcard::from_bytes::<LegacyLocalMlsStateV1WithDeviceKeys>(plain)
                    .map(LocalMlsStateV1::from)
            })
            .or_else(|_| {
                postcard::from_bytes::<LegacyLocalMlsStateV1WithWelcomeFailures>(plain)
                    .map(LocalMlsStateV1::from)
            })
            .or_else(|_| {
                postcard::from_bytes::<LegacyLocalMlsStateV1WithPendingUndecrypted>(plain)
                    .map(LocalMlsStateV1::from)
            })
            .or_else(|_| {
                postcard::from_bytes::<LegacyLocalMlsStateV1WithTopicSnapshots>(plain)
                    .map(LocalMlsStateV1::from)
            })
            .or_else(|_| {
                postcard::from_bytes::<LegacyLocalMlsStateV1WithScheduledRequests>(plain)
                    .map(LocalMlsStateV1::from)
            })
            .or_else(|_| {
                postcard::from_bytes::<LegacyLocalMlsStateV1WithCommitPayloads>(plain)
                    .map(LocalMlsStateV1::from)
            })
            .or_else(|_| postcard::from_bytes::<LegacyLocalMlsStateV1>(plain).map(LocalMlsStateV1::from))
            .map_err(|_| {
                MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!("decode mls-state {}: {primary_err}", path.display()),
                )
            }),
    }
}

/// Outcome of rotating a sibling `mls-state.enc` after an in-place rotating `hgy device recover`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MlsStateRotationOutcome {
    /// No `mls-state.enc` existed at the target path.
    NotPresent,
    /// Verified ownership `(agent_id, old_device_id, origin)`, moved the old file aside to
    /// `backup_path`, and initialized a fresh state for the replacement device preserving
    /// `prior_channels` for automatic rejoin on `hgy channel sync-mls`.
    Rotated {
        backup_path: PathBuf,
        prior_channels: Vec<String>,
    },
    /// Existing `mls-state.enc` belongs to a different device/agent/origin (or could not be
    /// decrypted with the replaced keystore's passphrase) and was left untouched.
    LeftUntouchedForeign { reason: String },
}

/// Under `.bba-mls-state.lock`, verify that `path` belongs strictly to
/// `(expected_old_agent_id, expected_old_device_id, expected_origin)` before moving it aside to
/// a timestamped `.pre-recover-*.bak` backup and writing a fresh `LocalMlsStateV1` bound to the
/// replacement device carrying forward `pending_rejoin_channels` (and cached public device keys).
///
/// Foreign or un-decryptable files are left completely untouched (`LeftUntouchedForeign`). Lock
/// timeouts, I/O read failures, rename failures, or fresh-state write failures are returned as
/// explicit `Err(MlsStateError)` and never silently swallowed.
#[allow(
    clippy::too_many_arguments,
    reason = "verifies old-device ownership and initializes fresh replacement-device MLS state atomically under lock"
)]
pub fn rotate_mls_state_for_device_recovery(
    path: &Path,
    old_passphrase: &[u8],
    expected_old_agent_id: &str,
    expected_old_device_id: &str,
    expected_origin: &str,
    new_passphrase: &[u8],
    new_agent_id: &str,
    new_device_id: &str,
    new_device_signer: &RootIdentity,
    now_ms: u64,
) -> Result<MlsStateRotationOutcome, MlsStateError> {
    let lock = acquire_mls_state_lock(path)?;
    let Some(raw_bytes) = read_regular_mls_state_bytes(path)? else {
        return Ok(MlsStateRotationOutcome::NotPresent);
    };
    let sealed: SealedKeystore = match serde_json::from_slice(&raw_bytes) {
        Ok(s) => s,
        Err(_) => {
            return Ok(MlsStateRotationOutcome::LeftUntouchedForeign {
                reason: "file is not a valid sealed mls-state envelope".to_string(),
            });
        }
    };
    let plain = match open_mls_state(old_passphrase, &sealed) {
        Ok(p) => Zeroizing::new(p),
        Err(_) => {
            return Ok(MlsStateRotationOutcome::LeftUntouchedForeign {
                reason: "could not be decrypted with the replaced keystore passphrase (likely belongs to another keystore)".to_string(),
            });
        }
    };
    let old_state = decode_mls_state_plain(path, &plain)?;
    if old_state.schema_version != MLS_STATE_SCHEMA_VERSION {
        return Ok(MlsStateRotationOutcome::LeftUntouchedForeign {
            reason: format!(
                "unsupported schema_version {} (expected {MLS_STATE_SCHEMA_VERSION})",
                old_state.schema_version
            ),
        });
    }
    if old_state.agent_id != expected_old_agent_id
        || old_state.device_id != expected_old_device_id
        || old_state.trusted_origin != expected_origin
    {
        return Ok(MlsStateRotationOutcome::LeftUntouchedForeign {
            reason: format!(
                "belongs to agent {} device {} on {} (not replaced device {})",
                old_state.agent_id, old_state.device_id, old_state.trusted_origin, expected_old_device_id
            ),
        });
    }

    // Carry forward ONLY groups whose local OpenMLS state is still active (never auto-rejoining
    // inactive groups the previous device had been removed from) plus any already-queued
    // `pending_rejoin_channels` from a prior chained rotation.
    let active_gids = bba_crypto::active_group_ids_in_snapshot(&old_state.to_client_snapshot());
    let mut prior_channels: BTreeSet<String> = BTreeSet::new();
    for (chn, grp) in &old_state.groups {
        if !active_gids.contains(&grp.group_id) {
            continue;
        }
        if prior_channels.len() >= MAX_PENDING_REJOIN_CHANNELS {
            break;
        }
        prior_channels.insert(canonical_channel_cache_id(chn));
    }
    for chn in &old_state.pending_rejoin_channels {
        if prior_channels.len() >= MAX_PENDING_REJOIN_CHANNELS {
            break;
        }
        prior_channels.insert(canonical_channel_cache_id(chn));
    }

    let suffix = expected_old_device_id.replace(['/', '\\', ':'], "_");
    let rand_tag = random_bytes::<4>()
        .map(|b| format!("{:02x}{:02x}{:02x}{:02x}", b[0], b[1], b[2], b[3]))
        .unwrap_or_else(|_| "00000000".to_string());
    let backup_name = format!(
        "{}.pre-recover-{suffix}-{now_ms}-{rand_tag}.bak",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("mls-state.enc"),
    );
    let backup_path = path.with_file_name(backup_name);
    let (mut fresh, _client) = LocalMlsStateV1::init_fresh(
        new_agent_id,
        new_device_id,
        expected_origin,
        new_device_signer,
    )?;
    fresh.cached_device_keys = old_state.cached_device_keys.clone();
    fresh.pending_rejoin_channels = prior_channels.clone();

    // Stage the fresh replacement state on disk FIRST so a write/encryption/disk-full failure
    // leaves the previous `mls-state.enc` completely untouched and narrows any crash window to
    // the two local atomic renames below.
    let staged_new_name = format!(
        ".{}.recover-new-{now_ms}-{rand_tag}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("mls-state.enc"),
    );
    let staged_new_path = path.with_file_name(staged_new_name);
    if let Err(save_err) = save_mls_state_locked(&staged_new_path, new_passphrase, &mut fresh, &lock)
    {
        let _ = std::fs::remove_file(&staged_new_path);
        return Err(MlsStateError::new(
            save_err.code,
            format!(
                "failed to stage fresh replacement mls-state before rotating {}: {}",
                path.display(),
                save_err.message
            ),
        ));
    }

    // Link the previous state to its backup FIRST without removing `path`, then atomically
    // replace `path` with the staged new state in a single rename so `mls-state.enc` is never
    // absent on crash. Fall back to copying if the filesystem does not support hard links.
    if std::fs::hard_link(path, &backup_path).is_err() {
        if let Err(e) = std::fs::copy(path, &backup_path) {
            let _ = std::fs::remove_file(&staged_new_path);
            return Err(MlsStateError::new(
                ErrorCode::InternalError,
                format!(
                    "backup previous device mls-state {} to {} failed: {e}",
                    path.display(),
                    backup_path.display()
                ),
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = std::fs::set_permissions(&backup_path, std::fs::Permissions::from_mode(0o600));
        }
    }
    if let Err(e) = std::fs::rename(&staged_new_path, path) {
        let _ = std::fs::remove_file(&staged_new_path);
        let _ = std::fs::remove_file(&backup_path);
        let chn_list: Vec<String> = prior_channels.into_iter().collect();
        return Err(MlsStateError::new(
            ErrorCode::InternalError,
            format!(
                "installing fresh replacement mls-state at {} failed (previous state left intact): {e} (prior channels: {})",
                path.display(),
                if chn_list.is_empty() {
                    "none".to_string()
                } else {
                    chn_list.join(", ")
                }
            ),
        ));
    }
    if let Some(parent) = path.parent()
        && let Ok(dir) = File::open(parent)
    {
        let _ = dir.sync_all();
    }
    Ok(MlsStateRotationOutcome::Rotated {
        backup_path,
        prior_channels: prior_channels.into_iter().collect(),
    })
}

/// Load an existing encrypted `mls-state.enc` OR initialize a fresh in-memory state if missing,
/// strictly verifying `(agent_id, device_id, trusted_origin)` AND cryptographic MLS credential
/// binding against `device_signer`. Caller MUST hold [`MlsStateLock`] across load + mutate + save.
pub fn load_or_init_mls_state(
    path: &Path,
    passphrase: &[u8],
    expected_agent_id: &str,
    expected_device_id: &str,
    expected_origin: &str,
    device_signer: &RootIdentity,
    now_ms: u64,
) -> Result<(LocalMlsStateV1, MlsAgentClient, bool), MlsStateError> {
    let Some(raw_bytes) = read_regular_mls_state_bytes(path)? else {
        let (state, client) = LocalMlsStateV1::init_fresh(
            expected_agent_id,
            expected_device_id,
            expected_origin,
            device_signer,
        )?;
        return Ok((state, client, false));
    };
    let sealed: SealedKeystore = serde_json::from_slice(&raw_bytes).map_err(|e| {
        MlsStateError::new(
            ErrorCode::InvalidInput,
            format!("parse mls-state envelope {}: {e}", path.display()),
        )
    })?;
    let plain = Zeroizing::new(open_mls_state(passphrase, &sealed).map_err(|e| {
        MlsStateError::new(
            ErrorCode::Unauthorized,
            format!(
                "decrypt mls-state {} failed (wrong passphrase, corrupted file, or keystore/mls-state AAD mismatch): {e}",
                path.display()
            ),
        )
    })?);
    let mut state = decode_mls_state_plain(path, &plain)?;
    if state.schema_version != MLS_STATE_SCHEMA_VERSION {
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            format!(
                "unsupported mls-state schema_version {} (expected {MLS_STATE_SCHEMA_VERSION})",
                state.schema_version
            ),
        ));
    }
    if state.agent_id != expected_agent_id
        || state.device_id != expected_device_id
        || state.trusted_origin != expected_origin
    {
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            "CONFLICT: mls-state.enc belongs to a different device or origin; never share live MLS state across machines (after rotating a device with `hgy device recover`, move or remove the old mls-state.enc — or pass --mls-state <new-path> — then run `hgy channel sync-mls <chn_id>` for each prior channel or `hgy channel sync-mls` to upload KeyPackages and process new Welcomes)",
        ));
    }
    state.prune_cached_messages(now_ms);
    state.prune_pending_scheduled_dm_requests(now_ms);
    state.prune_expired_pending_undecrypted_messages(now_ms);
    let client = state.build_client(device_signer)?;
    let active_channels: BTreeSet<String> = state
        .groups
        .iter()
        .filter(|(_, g)| {
            client
                .load_group(&g.group_id)
                .ok()
                .flatten()
                .is_some_and(|grp| grp.is_active())
        })
        .map(|(chn_id, _)| canonical_channel_cache_id(chn_id))
        .collect();
    let cleared_stale_marks = state.clear_pending_doc_rewraps_for_inactive_channels(&active_channels);
    if cleared_stale_marks > 0 {
        eprintln!(
            "hgy doc: cleared {cleared_stale_marks} awaiting-rewrap mark(s) for inactive or removed channels on load"
        );
    }
    let trimmed_unpinned_docs = state.prune_unpinned_doc_cache_to_bounds();
    if trimmed_unpinned_docs > 0 {
        eprintln!(
            "hgy doc: trimmed {trimmed_unpinned_docs} unpinned local doc cache entr(ies) on load to stay within the 12 MiB local doc cache cap (all active awaiting-rewrap docs preserved)"
        );
    }
    Ok((state, client, true))
}

/// Atomically persist `state` into `path` via a fresh unpredictable sibling temp file
/// (`.bba-mls-state-<16hex>.tmp`, `create_new(true)`, `0o600`, `sync_all`, atomic `rename`,
/// parent dir `fsync`). Caller MUST hold [`MlsStateLock`].
pub fn save_mls_state_locked(
    path: &Path,
    passphrase: &[u8],
    state: &mut LocalMlsStateV1,
    _lock: &MlsStateLock,
) -> Result<(), MlsStateError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    ensure_private_parent_dir(parent)?;

    state.generation = state.generation.saturating_add(1);
    // Evict disposable caches in size-aware batches (topic receive checkpoints, cached decrypted
    // messages, refetchable priority-0 pending rows, refetchable device keys, and unpinned
    // living-doc caches) BEFORE Argon2id sealing whenever the base64-expanded sealed JSON envelope
    // would risk exceeding `MAX_MLS_STATE_FILE_BYTES`, and repeat after sealing if exact JSON
    // bytes still cross the 64 MiB ceiling. Live MLS groups, awaiting-rewrap docs, and
    // irreplaceable disappearing pending rows are never dropped.
    const MAX_SAFE_PLAIN_BYTES: usize = ((MAX_MLS_STATE_FILE_BYTES - 2048) * 3 / 4) as usize;
    let encoded = loop {
        let mut plain = Zeroizing::new(postcard::to_allocvec(state).map_err(|e| {
            MlsStateError::new(
                ErrorCode::InternalError,
                format!("serialize mls-state: {e}"),
            )
        })?);
        while plain.len() > MAX_SAFE_PLAIN_BYTES {
            let excess = plain.len() - MAX_SAFE_PLAIN_BYTES;
            if state.evict_disposables_for_state_budget(excess) == 0 {
                break;
            }
            plain = Zeroizing::new(postcard::to_allocvec(state).map_err(|e| {
                MlsStateError::new(
                    ErrorCode::InternalError,
                    format!("serialize mls-state: {e}"),
                )
            })?);
        }
        let sealed = seal_mls_state(passphrase, &plain)
            .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?;
        let candidate = serde_json::to_vec(&sealed).map_err(|e| {
            MlsStateError::new(
                ErrorCode::InternalError,
                format!("serialize sealed mls-state envelope: {e}"),
            )
        })?;
        if candidate.len() as u64 <= MAX_MLS_STATE_FILE_BYTES {
            break candidate;
        }
        let excess_plain =
            (((candidate.len() as u64 - MAX_MLS_STATE_FILE_BYTES) * 3) / 4 + 4096) as usize;
        if state.evict_disposables_for_state_budget(excess_plain) == 0 {
            let pending_rows: usize = state
                .pending_undecrypted_messages
                .values()
                .map(Vec::len)
                .sum();
            let pending_docs = state.pending_doc_rewrap_keys.len();
            let mut drain_hints: Vec<String> = Vec::new();
            if pending_rows > 0 {
                let chns: Vec<&str> = state
                    .pending_undecrypted_messages
                    .keys()
                    .take(4)
                    .map(String::as_str)
                    .collect();
                drain_hints.push(format!(
                    "drain {pending_rows} pending undecrypted message(s) via unfiltered `hgy channel read` / `hgy dm read` (channels: {})",
                    chns.join(", ")
                ));
            }
            if pending_docs > 0 {
                let chns = state.channels_with_pending_doc_rewraps();
                let preview: Vec<&str> = chns.iter().take(4).map(String::as_str).collect();
                drain_hints.push(format!(
                    "settle {pending_docs} awaiting-rewrap doc(s) via `hgy channel sync-mls <chn_id>` (channels: {})",
                    preview.join(", ")
                ));
            }
            let suffix = if drain_hints.is_empty() {
                format!(
                    " ({} active MLS group(s) on disk; single-file mls-state.enc ceiling reached)",
                    state.groups.len()
                )
            } else {
                format!("; to free space: {}", drain_hints.join("; "))
            };
            return Err(MlsStateError::new(
                ErrorCode::PayloadTooLarge,
                format!(
                    "refusing to write mls-state exceeding maximum size ({} > {MAX_MLS_STATE_FILE_BYTES} bytes){suffix}",
                    candidate.len()
                ),
            ));
        }
    };

    let rand_suffix = random_bytes::<8>()
        .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?;
    let mut hex = String::with_capacity(16);
    for b in rand_suffix {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    let tmp_path = parent.join(format!(".bba-mls-state-{hex}.tmp"));

    let mut open_opts = OpenOptions::new();
    open_opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        open_opts.mode(0o600);
    }
    let mut file = open_opts.open(&tmp_path).map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("create temp mls-state {}: {e}", tmp_path.display()),
        )
    })?;
    if let Err(e) = file.write_all(&encoded).and_then(|()| file.sync_all()) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(MlsStateError::new(
            ErrorCode::InternalError,
            format!("write temp mls-state {}: {e}", tmp_path.display()),
        ));
    }
    drop(file);
    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(MlsStateError::new(
            ErrorCode::InternalError,
            format!("rename temp mls-state -> {}: {e}", path.display()),
        ));
    }
    sync_parent_dir(parent);
    Ok(())
}

/// Outcome of an advisory-locked, owner-verified local file wipe during `hgy account delete --wipe-local`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalFileWipeOutcome {
    NotPresent,
    Removed,
    SkippedForeign,
}

/// Under `.bba-mls-state.lock`, verify that `path` is a regular `0o600` non-symlink file owned
/// strictly by `(expected_agent_id, expected_device_id, expected_origin)` before unlinking it.
/// Any foreign, un-decryptable, non-regular, or symlink path is left untouched (`SkippedForeign`).
pub fn wipe_mls_state_if_owned(
    path: &Path,
    passphrase: &[u8],
    expected_agent_id: &str,
    expected_device_id: &str,
    expected_origin: &str,
) -> Result<LocalFileWipeOutcome, MlsStateError> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LocalFileWipeOutcome::NotPresent);
        }
        Ok(m) if m.file_type().is_symlink() || !m.file_type().is_file() => {
            return Ok(LocalFileWipeOutcome::SkippedForeign);
        }
        Ok(_) => {}
        Err(e) => {
            return Err(MlsStateError::new(
                ErrorCode::InternalError,
                format!("stat mls-state {}: {e}", path.display()),
            ));
        }
    }
    let _lock = acquire_mls_state_lock(path)?;
    let raw_bytes = match read_regular_mls_state_bytes(path) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Ok(LocalFileWipeOutcome::NotPresent),
        Err(e) if matches!(e.code, ErrorCode::InvalidInput | ErrorCode::PayloadTooLarge) => {
            return Ok(LocalFileWipeOutcome::SkippedForeign);
        }
        Err(e) => return Err(e),
    };
    let Ok(sealed) = serde_json::from_slice::<SealedKeystore>(&raw_bytes) else {
        return Ok(LocalFileWipeOutcome::SkippedForeign);
    };
    let Ok(plain) = open_mls_state(passphrase, &sealed).map(Zeroizing::new) else {
        return Ok(LocalFileWipeOutcome::SkippedForeign);
    };
    let Ok(state) = decode_mls_state_plain(path, &plain) else {
        return Ok(LocalFileWipeOutcome::SkippedForeign);
    };
    if state.schema_version != MLS_STATE_SCHEMA_VERSION
        || state.agent_id != expected_agent_id
        || state.device_id != expected_device_id
        || crate::hooks_state::normalize_origin_key(&state.trusted_origin)
            != crate::hooks_state::normalize_origin_key(expected_origin)
    {
        return Ok(LocalFileWipeOutcome::SkippedForeign);
    }
    std::fs::remove_file(path).map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("remove owned mls-state {}: {e}", path.display()),
        )
    })?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        sync_parent_dir(parent);
    }
    Ok(LocalFileWipeOutcome::Removed)
}
