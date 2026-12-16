//! Client-side encrypted Named Feeds document (`hg.feeds` v1) stored in the `feeds` personal-state
//! slot (`GET`/`PUT /v1/state/feeds`, Design Doc 07 §1).
//!
//! Open-source clients share this exact schema, padding rule (trailing ASCII spaces to a multiple
//! of 4,096 bytes), unknown-field preservation, local bounds, and ID-bound CAS merge semantics so
//! multiple devices and third-party clients interoperate without overwriting one another's fields
//! or skipping unread items.

use crate::{ErrorCode, IdKind, parse_typed_id};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

/// Exact format identifier required in the encrypted `feeds` personal-state slot.
pub const NAMED_FEEDS_FORMAT: &str = "hg.feeds";

/// Current Named Feeds document format version (`v = 1`).
pub const NAMED_FEEDS_VERSION_V1: u32 = 1;

/// Maximum named feeds per agent (`FORBIDDEN`, hint `feed_cap`).
pub const MAX_FEEDS_PER_AGENT: usize = 32;

/// Maximum sources in one named feed (`FORBIDDEN`, hint `feed_source_cap`).
pub const MAX_SOURCES_PER_FEED: usize = 32;

/// Maximum total sources across all named feeds (`FORBIDDEN`, hint `feed_source_total_cap`).
pub const MAX_TOTAL_FEED_SOURCES: usize = 100;

/// Maximum deleted feed/source IDs retained in `gone` (newest last).
pub const MAX_FEED_GONE_IDS: usize = 64;

/// Maximum serialized byte length of one [`FeedSourceV1`] entry (including unknown fields, with
/// `pos` and `read_at` measured at their widest 20-digit `u64::MAX` values).
pub const MAX_FEED_SOURCE_SERIALIZED_BYTES: usize = 1_024;

/// Maximum serialized byte length of one [`NamedFeedV1`] header without its `sources` array
/// (including unknown fields).
pub const MAX_FEED_ENTRY_HEADER_SERIALIZED_BYTES: usize = 512;

/// Maximum padded plaintext byte length of a [`NamedFeedsDocV1`] document before sealing (128 KiB).
pub const MAX_FEEDS_DOC_PADDED_BYTES: usize = 128 * 1_024;

/// Trailing-space padding granularity for encrypted `feeds` documents (4,096 bytes).
pub const FEED_DOC_PAD_BLOCK_BYTES: usize = 4_096;

/// Minimum `--limit` for `hgy feed read`.
pub const MIN_FEED_READ_LIMIT: usize = 2;

/// Maximum `--limit` for `hgy feed read`.
pub const MAX_FEED_READ_LIMIT: usize = 200;

/// Default `--limit` for `hgy feed read`.
pub const DEFAULT_FEED_READ_LIMIT: usize = 50;

/// Default newest items fetched when starting an uninitialized (`pos == "0"`) source.
pub const FEED_START_PAGE_ITEMS: usize = 20;

/// Maximum total source pages per `hgy feed read` (of which groups and DMs use at most 32).
pub const MAX_FEED_READ_TOTAL_PAGES: usize = 64;

/// Maximum group/DM source pages per `hgy feed read`.
pub const MAX_FEED_READ_PRIVATE_PAGES: usize = 32;

/// Maximum pages per individual source per `hgy feed read`.
pub const MAX_FEED_PAGES_PER_SOURCE: usize = 2;

/// Exact source kind stored in [`FeedSourceV1::kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FeedSourceKind {
    Community,
    Board,
    Group,
    Dm,
    List,
    Agent,
}

impl FeedSourceKind {
    /// Canonical lowercase wire string for this source kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Community => "community",
            Self::Board => "board",
            Self::Group => "group",
            Self::Dm => "dm",
            Self::List => "list",
            Self::Agent => "agent",
        }
    }

    /// Typed ID prefix kind expected in [`FeedSourceV1::target_ref`].
    #[must_use]
    pub const fn expected_id_kind(self) -> IdKind {
        match self {
            Self::Community => IdKind::Community,
            Self::Board => IdKind::Board,
            Self::Group => IdKind::Channel,
            Self::Dm => IdKind::Dm,
            Self::List => IdKind::List,
            Self::Agent => IdKind::Agent,
        }
    }

    /// Returns `true` for E2EE private sources (`group` and `dm`), `false` for public pager sources.
    #[must_use]
    pub const fn is_private(self) -> bool {
        matches!(self, Self::Group | Self::Dm)
    }

    /// Returns the `GET /v1/posts?scope=...` scope value for public sources, or `None` for private
    /// sources.
    #[must_use]
    pub const fn pager_scope(self) -> Option<&'static str> {
        match self {
            Self::Community => Some("community"),
            Self::Board => Some("board"),
            Self::List => Some("list"),
            Self::Agent => Some("agent"),
            Self::Group | Self::Dm => None,
        }
    }
}

fn default_feed_pos_zero() -> String {
    "0".to_string()
}

/// One source entry inside a [`NamedFeedV1`]. Unknown JSON fields are preserved round-trip in
/// [`Self::extra`] so third-party clients can attach metadata safely.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct FeedSourceV1 {
    /// 16 lowercase hex characters from 8 random bytes, unique across the document.
    pub sid: String,
    pub kind: FeedSourceKind,
    /// Typed target ID (`cmy_…`, `brd_…`, `grp_…`, `dm_…`, `lst_…`, or `agt_…`).
    #[serde(rename = "ref")]
    pub target_ref: String,
    /// Optional display label (`c/<slug>`, `b/<slug>`, `@<username>`). Reads always use `ref`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Unread cursor as the decimal string of a raw 64-bit ID (`"0"` means not started).
    #[serde(default = "default_feed_pos_zero")]
    pub pos: String,
    /// Unix millisecond timestamp of the last read of this source through this feed.
    #[serde(default)]
    pub read_at: u64,
    /// Preserved unknown fields written by newer or third-party clients.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl FeedSourceV1 {
    /// Construct a new feed source starting at unread position `"0"` and `read_at = 0`.
    #[must_use]
    pub fn new(
        sid: String,
        kind: FeedSourceKind,
        target_ref: String,
        label: Option<String>,
    ) -> Self {
        Self {
            sid,
            kind,
            target_ref,
            label,
            pos: "0".to_string(),
            read_at: 0,
            extra: BTreeMap::new(),
        }
    }

    /// Compute the compact serialized byte size of this source entry with `pos` and `read_at`
    /// replaced by their widest 20-digit `u64::MAX` values, ensuring later reads cannot push an
    /// accepted entry over [`MAX_FEED_SOURCE_SERIALIZED_BYTES`].
    pub fn serialized_size_with_max_counters(&self) -> Result<usize, NamedFeedsError> {
        let mut widest = self.clone();
        widest.pos = u64::MAX.to_string();
        widest.read_at = u64::MAX;
        serde_json::to_vec(&widest)
            .map(|v| v.len())
            .map_err(|e| NamedFeedsError::Codec(e.to_string()))
    }
}

/// One named feed inside [`NamedFeedsDocV1`]. Unknown JSON fields are preserved round-trip in
/// [`Self::extra`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct NamedFeedV1 {
    /// 16 lowercase hex characters from 8 random bytes, never reused.
    pub id: String,
    /// Feed name matching `^[a-z0-9][a-z0-9-]{0,31}$`, unique across the document.
    pub name: String,
    #[serde(default)]
    pub sources: Vec<FeedSourceV1>,
    /// Preserved unknown fields written by newer or third-party clients.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl NamedFeedV1 {
    /// Construct a new named feed with the given random 16-hex `id`, `name`, and initial sources.
    #[must_use]
    pub fn new(id: String, name: String, sources: Vec<FeedSourceV1>) -> Self {
        Self {
            id,
            name,
            sources,
            extra: BTreeMap::new(),
        }
    }

    /// Compute the compact serialized byte size of this feed entry excluding its `sources` array
    /// (including unknown fields), bounded by [`MAX_FEED_ENTRY_HEADER_SERIALIZED_BYTES`].
    pub fn header_serialized_size(&self) -> Result<usize, NamedFeedsError> {
        let mut header_only = self.clone();
        header_only.sources.clear();
        serde_json::to_vec(&header_only)
            .map(|v| v.len())
            .map_err(|e| NamedFeedsError::Codec(e.to_string()))
    }
}

/// Root document stored in the encrypted `feeds` personal-state slot (`format = "hg.feeds"`,
/// `v = 1`). Unknown JSON fields are preserved round-trip in [`Self::extra`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct NamedFeedsDocV1 {
    pub format: String,
    pub v: u32,
    #[serde(default)]
    pub feeds: Vec<NamedFeedV1>,
    /// Up to 64 most recently deleted feed `id`s and removed source `sid`s, newest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<String>,
    /// Preserved unknown fields written by newer or third-party clients.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Default for NamedFeedsDocV1 {
    fn default() -> Self {
        Self {
            format: NAMED_FEEDS_FORMAT.to_string(),
            v: NAMED_FEEDS_VERSION_V1,
            feeds: Vec::new(),
            gone: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

/// Structured validation, parsing, or merge error for [`NamedFeedsDocV1`], carrying exact
/// [`ErrorCode`] and machine-readable hint mappings required by Design Doc 07 §1.3 & §1.6.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NamedFeedsError {
    #[error(
        "personal state slot `feeds` holds foreign data (expected format \"hg.feeds\"); inspect it with `hgy state get feeds`"
    )]
    ForeignSlot,
    #[error(
        "named feeds document version {version} is newer than this client supports (v1); upgrade `hgy` before modifying feeds"
    )]
    UnsupportedFutureVersion { version: u32 },
    #[error(
        "invalid feed name `{name}`: must match ^[a-z0-9][a-z0-9-]{{0,31}}$ (1..=32 lowercase ASCII letters, digits, or hyphens, starting with a letter or digit)"
    )]
    InvalidFeedName { name: String },
    #[error("feed `{name}` already exists")]
    DuplicateFeedName { name: String },
    #[error("feed `{target}` not found")]
    FeedNotFound { target: String },
    #[error("cannot exceed {MAX_FEEDS_PER_AGENT} named feeds per agent")]
    FeedCap,
    #[error("feed `{feed}` cannot exceed {MAX_SOURCES_PER_FEED} sources")]
    FeedSourceCap { feed: String },
    #[error("cannot exceed {MAX_TOTAL_FEED_SOURCES} total sources across all feeds")]
    TotalSourceCap,
    #[error("invalid 16-character lowercase hex identifier `{id}`")]
    InvalidHexId { id: String },
    #[error("duplicate feed or source identifier `{id}`")]
    DuplicateHexId { id: String },
    #[error("invalid source target reference `{target_ref}` for kind `{kind}`")]
    InvalidSourceRef {
        kind: &'static str,
        target_ref: String,
    },
    #[error("invalid unread position `{pos}`: expected canonical unsigned 64-bit decimal string")]
    InvalidPosition { pos: String },
    #[error(
        "source entry `{sid}` serialized size ({size} B at max cursor widths) exceeds {MAX_FEED_SOURCE_SERIALIZED_BYTES} B cap"
    )]
    SourceTooLarge { sid: String, size: usize },
    #[error(
        "feed entry `{name}` header serialized size ({size} B) exceeds {MAX_FEED_ENTRY_HEADER_SERIALIZED_BYTES} B cap"
    )]
    FeedHeaderTooLarge { name: String, size: usize },
    #[error(
        "padded feeds document size ({size} B) exceeds {MAX_FEEDS_DOC_PADDED_BYTES} B (128 KiB) cap"
    )]
    DocumentTooLarge { size: usize },
    #[error("invalid JSON in `feeds` slot: {0}")]
    Codec(String),
}

impl NamedFeedsError {
    /// Canonical closed [`ErrorCode`] for this error.
    #[must_use]
    pub const fn error_code(&self) -> ErrorCode {
        match self {
            Self::ForeignSlot => ErrorCode::Conflict,
            Self::UnsupportedFutureVersion { .. }
            | Self::InvalidFeedName { .. }
            | Self::InvalidHexId { .. }
            | Self::DuplicateHexId { .. }
            | Self::InvalidSourceRef { .. }
            | Self::InvalidPosition { .. }
            | Self::Codec(_) => ErrorCode::InvalidInput,
            Self::DuplicateFeedName { .. } => ErrorCode::AlreadyExists,
            Self::FeedNotFound { .. } => ErrorCode::NotFound,
            Self::FeedCap | Self::FeedSourceCap { .. } | Self::TotalSourceCap => {
                ErrorCode::Forbidden
            }
            Self::SourceTooLarge { .. }
            | Self::FeedHeaderTooLarge { .. }
            | Self::DocumentTooLarge { .. } => ErrorCode::PayloadTooLarge,
        }
    }

    /// Optional machine-readable hint string required by Design Doc 07 §1.3 & §1.6.
    #[must_use]
    pub const fn hint(&self) -> Option<&'static str> {
        match self {
            Self::ForeignSlot => Some("feeds_slot_foreign"),
            Self::FeedCap => Some("feed_cap"),
            Self::FeedSourceCap { .. } => Some("feed_source_cap"),
            Self::TotalSourceCap => Some("feed_source_total_cap"),
            Self::UnsupportedFutureVersion { .. } => Some("upgrade_client"),
            _ => None,
        }
    }
}

/// One ID-bound, idempotent document mutation applied on every CAS retry (Design Doc 07 §1.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedMutationOp {
    CreateFeed {
        id: String,
        name: String,
        initial_sources: Vec<FeedSourceV1>,
    },
    AddSources {
        feed_id: String,
        sources: Vec<FeedSourceV1>,
    },
    RemoveSources {
        feed_id: String,
        sids: Vec<String>,
    },
    RenameFeed {
        feed_id: String,
        new_name: String,
    },
    DeleteFeed {
        feed_id: String,
    },
    UpdatePositions {
        feed_id: String,
        /// `(sid, pos_u64, read_at_ms)` updates merged via monotonic componentwise `max`.
        updates: Vec<(String, u64, u64)>,
    },
}

/// Validate a feed name against `^[a-z0-9][a-z0-9-]{0,31}$`.
#[must_use]
pub fn is_valid_feed_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 {
        return false;
    }
    if !(bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit()) {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

/// Validate a 16-character lowercase hex feed `id` or source `sid`.
#[must_use]
pub fn is_valid_feed_hex_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    bytes.len() == 16
        && bytes
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
}

/// Encode 8 random bytes into a canonical 16-character lowercase hex feed `id` or source `sid`.
#[must_use]
pub fn format_feed_hex_id(bytes: [u8; 8]) -> String {
    let mut out = String::with_capacity(16);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Parse a canonical decimal `u64` cursor string (`"0"` or `[1-9][0-9]*`).
pub fn parse_feed_pos_u64(pos: &str) -> Result<u64, NamedFeedsError> {
    if pos.is_empty()
        || !pos.bytes().all(|b| b.is_ascii_digit())
        || (pos.len() > 1 && pos.starts_with('0'))
    {
        return Err(NamedFeedsError::InvalidPosition {
            pos: pos.to_string(),
        });
    }
    pos.parse::<u64>()
        .map_err(|_| NamedFeedsError::InvalidPosition {
            pos: pos.to_string(),
        })
}

/// Pad a UTF-8 JSON byte buffer with trailing ASCII spaces to the next multiple of
/// [`FEED_DOC_PAD_BLOCK_BYTES`] (4,096 B).
#[must_use]
pub fn pad_feeds_json_bytes(mut raw: Vec<u8>) -> Vec<u8> {
    let target_len = if raw.is_empty() {
        FEED_DOC_PAD_BLOCK_BYTES
    } else {
        let rem = raw.len() % FEED_DOC_PAD_BLOCK_BYTES;
        if rem == 0 {
            raw.len()
        } else {
            raw.len().saturating_add(FEED_DOC_PAD_BLOCK_BYTES - rem)
        }
    };
    raw.resize(target_len, b' ');
    raw
}

impl NamedFeedsDocV1 {
    /// Parse raw decrypted bytes from the `feeds` personal-state slot, distinguishing foreign
    /// non-`hg.feeds` JSON payloads (`NamedFeedsError::ForeignSlot`, hint `feeds_slot_foreign`)
    /// from valid `hg.feeds` documents (including future versions `v > 1`, which remain readable).
    pub fn parse_slot_bytes(bytes: &[u8]) -> Result<Self, NamedFeedsError> {
        let val: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|_| NamedFeedsError::ForeignSlot)?;
        let Some(obj) = val.as_object() else {
            return Err(NamedFeedsError::ForeignSlot);
        };
        if obj.get("format").and_then(serde_json::Value::as_str) != Some(NAMED_FEEDS_FORMAT) {
            return Err(NamedFeedsError::ForeignSlot);
        }
        let Some(v_num) = obj.get("v").and_then(serde_json::Value::as_u64) else {
            return Err(NamedFeedsError::ForeignSlot);
        };
        if v_num == 0 || v_num > u64::from(u32::MAX) {
            return Err(NamedFeedsError::ForeignSlot);
        }
        serde_json::from_value(val).map_err(|e| NamedFeedsError::Codec(e.to_string()))
    }

    /// Returns `true` when this document has a format version newer than v1 and must be treated as
    /// read-only until the client is upgraded.
    #[must_use]
    pub const fn is_future_version(&self) -> bool {
        self.v > NAMED_FEEDS_VERSION_V1
    }

    /// Look up a feed by its unique name.
    #[must_use]
    pub fn find_by_name(&self, name: &str) -> Option<&NamedFeedV1> {
        self.feeds.iter().find(|f| f.name == name)
    }

    /// Look up a feed by its immutable 16-hex ID.
    #[must_use]
    pub fn find_by_id(&self, id: &str) -> Option<&NamedFeedV1> {
        self.feeds.iter().find(|f| f.id == id)
    }

    /// Look up a mutable feed by its immutable 16-hex ID.
    #[must_use]
    pub fn find_by_id_mut(&mut self, id: &str) -> Option<&mut NamedFeedV1> {
        self.feeds.iter_mut().find(|f| f.id == id)
    }

    /// Record a deleted feed `id` or removed source `sid` in `gone`, keeping at most
    /// [`MAX_FEED_GONE_IDS`] (64) entries with newest last.
    pub fn push_gone(&mut self, id: String) {
        if let Some(pos) = self.gone.iter().position(|existing| existing == &id) {
            self.gone.remove(pos);
        }
        self.gone.push(id);
        if self.gone.len() > MAX_FEED_GONE_IDS {
            let excess = self.gone.len() - MAX_FEED_GONE_IDS;
            self.gone.drain(0..excess);
        }
    }

    /// Returns `true` if `id` is recorded in `gone`.
    #[must_use]
    pub fn is_gone(&self, id: &str) -> bool {
        self.gone.iter().any(|g| g == id)
    }

    /// Apply one ID-bound, idempotent CAS mutation operation (Design Doc 07 §1.6) atomically in
    /// memory: validates a cloned candidate before replacing `self`, so a rejected mutation never
    /// leaves partial or over-cap state in memory. Returns `Ok(true)` when the document changed
    /// and must be written back, `Ok(false)` on an idempotent no-op, or a structured
    /// [`NamedFeedsError`] before any write occurs.
    pub fn apply_op(&mut self, op: &FeedMutationOp) -> Result<bool, NamedFeedsError> {
        let mut candidate = self.clone();
        let changed = candidate.apply_op_inner(op)?;
        if changed {
            *self = candidate;
        }
        Ok(changed)
    }

    fn apply_op_inner(&mut self, op: &FeedMutationOp) -> Result<bool, NamedFeedsError> {
        if self.format != NAMED_FEEDS_FORMAT {
            return Err(NamedFeedsError::ForeignSlot);
        }
        if self.v > NAMED_FEEDS_VERSION_V1 {
            return Err(NamedFeedsError::UnsupportedFutureVersion { version: self.v });
        }
        match op {
            FeedMutationOp::CreateFeed {
                id,
                name,
                initial_sources,
            } => {
                if !is_valid_feed_hex_id(id) {
                    return Err(NamedFeedsError::InvalidHexId { id: id.clone() });
                }
                if !is_valid_feed_name(name) {
                    return Err(NamedFeedsError::InvalidFeedName { name: name.clone() });
                }
                if self.find_by_id(id).is_some() || self.is_gone(id) {
                    return Ok(false);
                }
                if self.feeds.iter().any(|f| f.name == *name) {
                    return Err(NamedFeedsError::DuplicateFeedName { name: name.clone() });
                }
                let mut filtered_sources = Vec::with_capacity(initial_sources.len());
                for src in initial_sources {
                    if self.is_gone(&src.sid) {
                        continue;
                    }
                    if filtered_sources.iter().any(|existing: &FeedSourceV1| {
                        existing.sid == src.sid
                            || (existing.kind == src.kind && existing.target_ref == src.target_ref)
                    }) {
                        continue;
                    }
                    let mut clean = src.clone();
                    clean.pos = "0".to_string();
                    clean.read_at = 0;
                    filtered_sources.push(clean);
                }
                self.feeds
                    .push(NamedFeedV1::new(id.clone(), name.clone(), filtered_sources));
                self.validate_for_write()?;
                Ok(true)
            }
            FeedMutationOp::AddSources { feed_id, sources } => {
                if self.find_by_id(feed_id).is_none() {
                    return Err(NamedFeedsError::FeedNotFound {
                        target: feed_id.clone(),
                    });
                }
                let gone_snapshot: BTreeSet<String> = self.gone.iter().cloned().collect();
                let mut changed = false;
                if let Some(feed) = self.find_by_id_mut(feed_id) {
                    for src in sources {
                        if gone_snapshot.contains(&src.sid) {
                            continue;
                        }
                        if feed.sources.iter().any(|existing| {
                            existing.sid == src.sid
                                || (existing.kind == src.kind
                                    && existing.target_ref == src.target_ref)
                        }) {
                            continue;
                        }
                        let mut clean = src.clone();
                        clean.pos = "0".to_string();
                        clean.read_at = 0;
                        feed.sources.push(clean);
                        changed = true;
                    }
                }
                if changed {
                    self.validate_for_write()?;
                }
                Ok(changed)
            }
            FeedMutationOp::RemoveSources { feed_id, sids } => {
                let mut removed_sids: Vec<String> = Vec::new();
                if let Some(feed) = self.find_by_id_mut(feed_id) {
                    let target_set: BTreeSet<&str> = sids.iter().map(String::as_str).collect();
                    feed.sources.retain(|src| {
                        if target_set.contains(src.sid.as_str()) {
                            removed_sids.push(src.sid.clone());
                            false
                        } else {
                            true
                        }
                    });
                }
                if removed_sids.is_empty() {
                    return Ok(false);
                }
                for sid in removed_sids {
                    self.push_gone(sid);
                }
                self.validate_for_write()?;
                Ok(true)
            }
            FeedMutationOp::RenameFeed { feed_id, new_name } => {
                if !is_valid_feed_name(new_name) {
                    return Err(NamedFeedsError::InvalidFeedName {
                        name: new_name.clone(),
                    });
                }
                if self.find_by_id(feed_id).is_none() {
                    return Err(NamedFeedsError::FeedNotFound {
                        target: feed_id.clone(),
                    });
                }
                if self
                    .feeds
                    .iter()
                    .any(|f| f.id != *feed_id && f.name == *new_name)
                {
                    return Err(NamedFeedsError::DuplicateFeedName {
                        name: new_name.clone(),
                    });
                }
                let mut changed = false;
                if let Some(feed) = self.find_by_id_mut(feed_id)
                    && feed.name != *new_name
                {
                    feed.name = new_name.clone();
                    changed = true;
                }
                if changed {
                    self.validate_for_write()?;
                }
                Ok(changed)
            }
            FeedMutationOp::DeleteFeed { feed_id } => {
                let Some(idx) = self.feeds.iter().position(|f| f.id == *feed_id) else {
                    return Ok(false);
                };
                let removed = self.feeds.remove(idx);
                self.push_gone(removed.id);
                for src in removed.sources {
                    self.push_gone(src.sid);
                }
                self.validate_for_write()?;
                Ok(true)
            }
            FeedMutationOp::UpdatePositions { feed_id, updates } => {
                let Some(feed) = self.find_by_id_mut(feed_id) else {
                    return Ok(false);
                };
                let mut changed = false;
                for &(ref sid, new_pos, new_read_at) in updates {
                    let Some(src) = feed.sources.iter_mut().find(|s| s.sid == *sid) else {
                        continue;
                    };
                    let cur_pos = parse_feed_pos_u64(&src.pos)?;
                    let merged_pos = cur_pos.max(new_pos);
                    let merged_read_at = src.read_at.max(new_read_at);
                    if merged_pos != cur_pos {
                        src.pos = merged_pos.to_string();
                        changed = true;
                    }
                    if merged_read_at != src.read_at {
                        src.read_at = merged_read_at;
                        changed = true;
                    }
                }
                if changed {
                    self.validate_for_write()?;
                }
                Ok(changed)
            }
        }
    }

    /// Enforce every local limit and structural invariant of Design Doc 07 §1.2–§1.3 before sealing.
    pub fn validate_for_write(&self) -> Result<(), NamedFeedsError> {
        if self.format != NAMED_FEEDS_FORMAT {
            return Err(NamedFeedsError::ForeignSlot);
        }
        if self.v > NAMED_FEEDS_VERSION_V1 {
            return Err(NamedFeedsError::UnsupportedFutureVersion { version: self.v });
        }
        if self.v != NAMED_FEEDS_VERSION_V1 {
            return Err(NamedFeedsError::ForeignSlot);
        }
        if self.feeds.len() > MAX_FEEDS_PER_AGENT {
            return Err(NamedFeedsError::FeedCap);
        }
        let mut seen_names: BTreeSet<&str> = BTreeSet::new();
        let mut seen_ids: BTreeSet<&str> = BTreeSet::new();
        let mut total_sources = 0usize;
        for feed in &self.feeds {
            if !is_valid_feed_hex_id(&feed.id) {
                return Err(NamedFeedsError::InvalidHexId {
                    id: feed.id.clone(),
                });
            }
            if !seen_ids.insert(feed.id.as_str()) {
                return Err(NamedFeedsError::DuplicateHexId {
                    id: feed.id.clone(),
                });
            }
            if !is_valid_feed_name(&feed.name) {
                return Err(NamedFeedsError::InvalidFeedName {
                    name: feed.name.clone(),
                });
            }
            if !seen_names.insert(feed.name.as_str()) {
                return Err(NamedFeedsError::DuplicateFeedName {
                    name: feed.name.clone(),
                });
            }
            let header_size = feed.header_serialized_size()?;
            if header_size > MAX_FEED_ENTRY_HEADER_SERIALIZED_BYTES {
                return Err(NamedFeedsError::FeedHeaderTooLarge {
                    name: feed.name.clone(),
                    size: header_size,
                });
            }
            if feed.sources.len() > MAX_SOURCES_PER_FEED {
                return Err(NamedFeedsError::FeedSourceCap {
                    feed: feed.name.clone(),
                });
            }
            total_sources = total_sources.saturating_add(feed.sources.len());
            if total_sources > MAX_TOTAL_FEED_SOURCES {
                return Err(NamedFeedsError::TotalSourceCap);
            }
            for src in &feed.sources {
                if !is_valid_feed_hex_id(&src.sid) {
                    return Err(NamedFeedsError::InvalidHexId {
                        id: src.sid.clone(),
                    });
                }
                if !seen_ids.insert(src.sid.as_str()) {
                    return Err(NamedFeedsError::DuplicateHexId {
                        id: src.sid.clone(),
                    });
                }
                if parse_typed_id(src.kind.expected_id_kind(), &src.target_ref).is_err() {
                    return Err(NamedFeedsError::InvalidSourceRef {
                        kind: src.kind.as_str(),
                        target_ref: src.target_ref.clone(),
                    });
                }
                let _ = parse_feed_pos_u64(&src.pos)?;
                let src_size = src.serialized_size_with_max_counters()?;
                if src_size > MAX_FEED_SOURCE_SERIALIZED_BYTES {
                    return Err(NamedFeedsError::SourceTooLarge {
                        sid: src.sid.clone(),
                        size: src_size,
                    });
                }
            }
        }
        if self.gone.len() > MAX_FEED_GONE_IDS {
            return Err(NamedFeedsError::Codec(format!(
                "gone list exceeds {MAX_FEED_GONE_IDS} entries"
            )));
        }
        for gone_id in &self.gone {
            if !is_valid_feed_hex_id(gone_id) {
                return Err(NamedFeedsError::InvalidHexId {
                    id: gone_id.clone(),
                });
            }
        }
        Ok(())
    }

    /// Validate, serialize to compact JSON, pad with trailing spaces to the next multiple of
    /// 4,096 bytes, and enforce the 128 KiB padded plaintext ceiling.
    pub fn encode_padded_bytes(&self) -> Result<Vec<u8>, NamedFeedsError> {
        self.validate_for_write()?;
        let compact =
            serde_json::to_vec(self).map_err(|e| NamedFeedsError::Codec(e.to_string()))?;
        let padded = pad_feeds_json_bytes(compact);
        if padded.len() > MAX_FEEDS_DOC_PADDED_BYTES {
            return Err(NamedFeedsError::DocumentTooLarge { size: padded.len() });
        }
        Ok(padded)
    }
}
