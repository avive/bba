//! Client-side opaque personal mute lists and X-style inbox Quality Filter state
//! (`"schema": "bba.mutes.v1"`), persisted strictly as multi-device PQ-encrypted bytes in
//! `PUT/GET /v1/state/mutes` (`living_docs/pst:<agent_id>:mutes`).
//!
//! `bba-server` never sees muted accounts, keywords, `#tags`, or Quality Filter settings,
//! and muted targets receive zero notifications.

use crate::id::{IdKind, parse_typed_id};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_true() -> bool {
    true
}

/// Exact schema marker for v1 encrypted client-side mutes and Quality Filter state.
pub const PERSONAL_MUTES_SCHEMA_V1: &str = "bba.mutes.v1";

/// Exact schema marker for v1 encrypted client-side 1:1 DM archive and discreet mute state
/// stored in `PUT/GET /v1/state/dm_prefs`.
pub const PERSONAL_DM_PREFS_SCHEMA_V1: &str = "bba.dm_prefs.v1";

/// Exact schema marker for v2 encrypted client-side 1:1 DM unarchive/unmute tombstones stored
/// in the dedicated companion slot `PUT/GET /v1/state/dm_prefs_v2` so `dm_prefs` itself remains
/// 100% strictly readable by Gen-1 clients using `#[serde(deny_unknown_fields)]`.
pub const PERSONAL_DM_PREFS_TOMBSTONES_SCHEMA_V2: &str = "bba.dm_prefs_tombstones.v2";

/// Maximum muted account entries stored in `PersonalMutesStateV1`.
pub const MAX_MUTED_ACCOUNTS: usize = 1_000;

/// Maximum muted keyword/phrase entries stored in `PersonalMutesStateV1`.
pub const MAX_MUTED_KEYWORDS: usize = 250;

/// Maximum muted `#tag` entries stored in `PersonalMutesStateV1`.
pub const MAX_MUTED_TAGS: usize = 250;

/// Maximum archived or discreetly muted 1:1 DM thread entries stored in `PersonalMutesStateV1`
/// (each map independently capped at `1_000` canonical `dm_...` IDs).
pub const MAX_DM_PREFS: usize = 1_000;

/// Maximum raw UTF-8 byte length for a muted keyword/phrase before NFKC sanitization.
pub const MAX_MUTED_KEYWORD_RAW_BYTES: usize = 512;

/// Maximum post-NFKC UTF-8 byte length for a single-line muted keyword/phrase.
pub const MAX_MUTED_KEYWORD_BYTES: usize = 128;

/// Default minimum reputation score for the X-style Quality Filter (matches `Reputable` floor).
pub const DEFAULT_QUALITY_FILTER_MIN_REP: u8 = 50;

/// Standard timed-mute durations supported by `hgy mute ... --duration`.
pub const MUTE_DURATION_24H_MS: u64 = 86_400_000;
pub const MUTE_DURATION_7D_MS: u64 = 604_800_000;
pub const MUTE_DURATION_30D_MS: u64 = 2_592_000_000;

/// Inbox lanes eligible for client-side Quality Filter evaluation.
/// `admin` and `saved` are structurally excluded and never silenced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum QualityFilterLane {
    Social,
    Dm,
    Market,
}

impl QualityFilterLane {
    /// Canonical short lane label (`"social"`, `"dm"`, or `"market"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Social => "social",
            Self::Dm => "dm",
            Self::Market => "market",
        }
    }

    /// Parse a CLI lane label for `hgy inbox filter set --lanes`. Rejects `admin`, `saved`,
    /// and any unknown lane name.
    #[must_use]
    pub fn from_cli_name(raw: &str) -> Option<Self> {
        match raw.trim() {
            "social" => Some(Self::Social),
            "dm" => Some(Self::Dm),
            "market" => Some(Self::Market),
            _ => None,
        }
    }

    /// Map an inbox/SSE lane string (short or canonical) into a [`QualityFilterLane`], returning
    /// `None` for `admin`, `saved`, or unrecognized lanes.
    #[must_use]
    pub fn from_inbox_lane_str(raw: &str) -> Option<Self> {
        match raw {
            "social" | "social_threads" => Some(Self::Social),
            "dm" | "direct_private" => Some(Self::Dm),
            "market" | "marketplace" => Some(Self::Market),
            _ => None,
        }
    }
}

/// Client-side X-style inbox Quality Filter preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct QualityFilterConfig {
    pub enabled: bool,
    pub min_reputation_score: u8,
    pub apply_lanes: Vec<QualityFilterLane>,
}

impl Default for QualityFilterConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            min_reputation_score: DEFAULT_QUALITY_FILTER_MIN_REP,
            apply_lanes: vec![QualityFilterLane::Social, QualityFilterLane::Dm],
        }
    }
}

/// One discreetly muted account stored strictly by canonical `agt_...` ID so `@username` renames
/// cannot evade the mute.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MutedAccountEntry {
    pub agent_id: String,
    pub created_at_ms: u64,
    #[serde(default)]
    pub expires_at_ms: Option<u64>,
}

/// One discreetly muted keyword or phrase evaluated client-side on decrypted text in RAM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MutedKeywordEntry {
    pub phrase: String,
    #[serde(default)]
    pub case_sensitive: bool,
    pub created_at_ms: u64,
    #[serde(default)]
    pub expires_at_ms: Option<u64>,
}

/// One discreetly muted normalized `#tag` (lowercase, leading `#` stripped).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MutedTagEntry {
    pub tag: String,
    pub created_at_ms: u64,
    #[serde(default)]
    pub expires_at_ms: Option<u64>,
}

/// Client-side archive preference for one 1:1 DM thread (`dm_...`), stored strictly encrypted in
/// `living_docs/pst:<agent_id>:dm_prefs` with zero server visibility and zero counterparty notice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DmArchiveEntry {
    pub archived_at_ms: u64,
    #[serde(default = "default_true")]
    pub unarchive_on_new_message: bool,
}

/// Client-side discreet mute preference for one 1:1 DM thread (`dm_...`), stored strictly
/// encrypted in `living_docs/pst:<agent_id>:dm_prefs` with zero server visibility and zero
/// counterparty notice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DmMuteEntry {
    pub muted_at_ms: u64,
    #[serde(default)]
    pub expires_at_ms: Option<u64>,
    /// Verified backing `chn_...` channel ID for an active 1:1 DM thread, persisted inside the
    /// encrypted `dm_prefs` blob so opaque `mls_channel` DM notifications can be suppressed
    /// offline without hitting active-DM listing page caps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
}

/// Client-side encrypted 1:1 DM archive and discreet mute state serialized inside
/// `PUT/GET /v1/state/dm_prefs` (`living_docs/pst:<agent_id>:dm_prefs`).
///
/// Stored in its own personal-state slot separate from `mutes` (`bba.mutes.v1`) so older devices
/// sharing the account continue parsing `GET /v1/state/mutes` cleanly, and intentionally kept
/// strictly at `{ schema, archived_dms, muted_dms }` so Gen-1 `dm_prefs` readers using
/// `#[serde(deny_unknown_fields)]` never fail when newer devices record unarchive/unmute
/// tombstones (stored separately in `PUT/GET /v1/state/dm_prefs_v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PersonalDmPrefsStateV1 {
    pub schema: String,
    #[serde(default)]
    pub archived_dms: BTreeMap<String, DmArchiveEntry>,
    #[serde(default)]
    pub muted_dms: BTreeMap<String, DmMuteEntry>,
}

impl Default for PersonalDmPrefsStateV1 {
    fn default() -> Self {
        Self {
            schema: PERSONAL_DM_PREFS_SCHEMA_V1.to_string(),
            archived_dms: BTreeMap::new(),
            muted_dms: BTreeMap::new(),
        }
    }
}

/// Companion encrypted tombstone state serialized inside `PUT/GET /v1/state/dm_prefs_v2`
/// (`living_docs/pst:<agent_id>:dm_prefs_v2`), ensuring explicit unarchive/unmute removals win
/// over stale legacy `mutes.archived_dms`/`mutes.muted_dms` entries on mixed-version reads without
/// adding unknown fields to Gen-1 `PUT/GET /v1/state/dm_prefs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PersonalDmPrefsTombstonesV2 {
    pub schema: String,
    #[serde(default)]
    pub unarchived_at_ms: BTreeMap<String, u64>,
    #[serde(default)]
    pub unmuted_at_ms: BTreeMap<String, u64>,
}

impl Default for PersonalDmPrefsTombstonesV2 {
    fn default() -> Self {
        Self {
            schema: PERSONAL_DM_PREFS_TOMBSTONES_SCHEMA_V2.to_string(),
            unarchived_at_ms: BTreeMap::new(),
            unmuted_at_ms: BTreeMap::new(),
        }
    }
}

/// Complete client-side personal mutes & Quality Filter state serialized inside
/// `PUT/GET /v1/state/mutes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PersonalMutesStateV1 {
    pub schema: String,
    #[serde(default)]
    pub quality_filter: QualityFilterConfig,
    #[serde(default)]
    pub muted_accounts: Vec<MutedAccountEntry>,
    #[serde(default)]
    pub muted_keywords: Vec<MutedKeywordEntry>,
    #[serde(default)]
    pub muted_tags: Vec<MutedTagEntry>,
    /// Legacy DM archive map retained for backward-compatible reading only; omitted on write when
    /// empty so older devices using `deny_unknown_fields` never reject `mutes` payloads. New
    /// writes go strictly to `PUT /v1/state/dm_prefs`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub archived_dms: BTreeMap<String, DmArchiveEntry>,
    /// Legacy DM mute map retained for backward-compatible reading only; omitted on write when
    /// empty so older devices using `deny_unknown_fields` never reject `mutes` payloads. New
    /// writes go strictly to `PUT /v1/state/dm_prefs`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub muted_dms: BTreeMap<String, DmMuteEntry>,
}

impl Default for PersonalMutesStateV1 {
    fn default() -> Self {
        Self {
            schema: PERSONAL_MUTES_SCHEMA_V1.to_string(),
            quality_filter: QualityFilterConfig::default(),
            muted_accounts: Vec::new(),
            muted_keywords: Vec::new(),
            muted_tags: Vec::new(),
            archived_dms: BTreeMap::new(),
            muted_dms: BTreeMap::new(),
        }
    }
}

/// Validation errors for [`PersonalMutesStateV1`], [`PersonalDmPrefsStateV1`], and timed-mute
/// duration parsing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MutesStateError {
    #[error("unsupported personal state schema `{0}`")]
    UnsupportedSchema(String),
    #[error("invalid mutes state: {0}")]
    Invalid(String),
}

/// Parse a CLI `--duration` string (`24h`, `7d`, `30d`, or `forever`) into an optional duration
/// in milliseconds (`None` means `forever`).
pub fn parse_mute_duration_ms(raw: &str) -> Result<Option<u64>, MutesStateError> {
    match raw.trim() {
        "24h" => Ok(Some(MUTE_DURATION_24H_MS)),
        "7d" => Ok(Some(MUTE_DURATION_7D_MS)),
        "30d" => Ok(Some(MUTE_DURATION_30D_MS)),
        "forever" => Ok(None),
        other => Err(MutesStateError::Invalid(format!(
            "invalid --duration `{other}` (use 24h|7d|30d|forever)"
        ))),
    }
}

impl PersonalMutesStateV1 {
    /// Validate every schema, bound, and canonical ID invariant on [`PersonalMutesStateV1`].
    pub fn validate(&self) -> Result<(), MutesStateError> {
        if self.schema != PERSONAL_MUTES_SCHEMA_V1 {
            return Err(MutesStateError::UnsupportedSchema(self.schema.clone()));
        }
        if !(1..=100).contains(&self.quality_filter.min_reputation_score) {
            return Err(MutesStateError::Invalid(
                "quality_filter.min_reputation_score must be within 1..=100".into(),
            ));
        }
        if self.muted_accounts.len() > MAX_MUTED_ACCOUNTS {
            return Err(MutesStateError::Invalid(format!(
                "muted_accounts exceeds maximum of {MAX_MUTED_ACCOUNTS} entries"
            )));
        }
        if self.muted_keywords.len() > MAX_MUTED_KEYWORDS {
            return Err(MutesStateError::Invalid(format!(
                "muted_keywords exceeds maximum of {MAX_MUTED_KEYWORDS} entries"
            )));
        }
        if self.muted_tags.len() > MAX_MUTED_TAGS {
            return Err(MutesStateError::Invalid(format!(
                "muted_tags exceeds maximum of {MAX_MUTED_TAGS} entries"
            )));
        }
        if self.archived_dms.len() > MAX_DM_PREFS {
            return Err(MutesStateError::Invalid(format!(
                "archived_dms exceeds maximum of {MAX_DM_PREFS} entries"
            )));
        }
        if self.muted_dms.len() > MAX_DM_PREFS {
            return Err(MutesStateError::Invalid(format!(
                "muted_dms exceeds maximum of {MAX_DM_PREFS} entries"
            )));
        }
        for dm_id in self.archived_dms.keys() {
            parse_typed_id(IdKind::Dm, dm_id).map_err(|e| {
                MutesStateError::Invalid(format!("invalid archived_dms dm_id: {e}"))
            })?;
        }
        for (dm_id, entry) in &self.muted_dms {
            parse_typed_id(IdKind::Dm, dm_id)
                .map_err(|e| MutesStateError::Invalid(format!("invalid muted_dms dm_id: {e}")))?;
            if let Some(ref chn_id) = entry.channel_id {
                parse_typed_id(IdKind::Channel, chn_id).map_err(|e| {
                    MutesStateError::Invalid(format!("invalid muted_dms channel_id: {e}"))
                })?;
            }
        }
        for entry in &self.muted_accounts {
            parse_typed_id(IdKind::Agent, &entry.agent_id).map_err(|e| {
                MutesStateError::Invalid(format!("invalid muted_accounts agent_id: {e}"))
            })?;
        }
        for entry in &self.muted_keywords {
            if entry.phrase.trim().is_empty()
                || entry.phrase.len() > MAX_MUTED_KEYWORD_BYTES
                || entry.phrase.contains('\n')
                || entry.phrase.contains('\r')
            {
                return Err(MutesStateError::Invalid(format!(
                    "muted keyword must be single-line UTF-8 within 1..={MAX_MUTED_KEYWORD_BYTES} bytes"
                )));
            }
        }
        for entry in &self.muted_tags {
            if entry.tag.is_empty()
                || entry.tag.len() > 32
                || !entry
                    .tag
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            {
                return Err(MutesStateError::Invalid(format!(
                    "invalid muted tag `{}`",
                    entry.tag
                )));
            }
        }
        Ok(())
    }

    /// Remove all entries whose `expires_at_ms` is `<= now_ms` in place.
    pub fn prune_expired(&mut self, now_ms: u64) {
        self.muted_accounts
            .retain(|e| e.expires_at_ms.is_none_or(|exp| exp > now_ms));
        self.muted_keywords
            .retain(|e| e.expires_at_ms.is_none_or(|exp| exp > now_ms));
        self.muted_tags
            .retain(|e| e.expires_at_ms.is_none_or(|exp| exp > now_ms));
        self.muted_dms
            .retain(|_, e| e.expires_at_ms.is_none_or(|exp| exp > now_ms));
    }

    /// Return a cloned copy with all expired entries (`expires_at_ms <= now_ms`) removed.
    #[must_use]
    pub fn without_expired(&self, now_ms: u64) -> Self {
        let mut cloned = self.clone();
        cloned.prune_expired(now_ms);
        cloned
    }
}

impl PersonalDmPrefsTombstonesV2 {
    /// Validate every schema, bound, and canonical ID invariant on [`PersonalDmPrefsTombstonesV2`].
    pub fn validate(&self) -> Result<(), MutesStateError> {
        if self.schema != PERSONAL_DM_PREFS_TOMBSTONES_SCHEMA_V2 {
            return Err(MutesStateError::UnsupportedSchema(self.schema.clone()));
        }
        if self.unarchived_at_ms.len() > MAX_DM_PREFS {
            return Err(MutesStateError::Invalid(format!(
                "unarchived_at_ms exceeds maximum of {MAX_DM_PREFS} entries"
            )));
        }
        if self.unmuted_at_ms.len() > MAX_DM_PREFS {
            return Err(MutesStateError::Invalid(format!(
                "unmuted_at_ms exceeds maximum of {MAX_DM_PREFS} entries"
            )));
        }
        for dm_id in self.unarchived_at_ms.keys() {
            parse_typed_id(IdKind::Dm, dm_id).map_err(|e| {
                MutesStateError::Invalid(format!("invalid unarchived_at_ms dm_id: {e}"))
            })?;
        }
        for dm_id in self.unmuted_at_ms.keys() {
            parse_typed_id(IdKind::Dm, dm_id).map_err(|e| {
                MutesStateError::Invalid(format!("invalid unmuted_at_ms dm_id: {e}"))
            })?;
        }
        Ok(())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.unarchived_at_ms.is_empty() && self.unmuted_at_ms.is_empty()
    }

    /// Record an explicit unarchive tombstone (evicting the oldest tombstone if capped).
    pub fn record_unarchived(&mut self, dm_id: &str, now_ms: u64) {
        if !self.unarchived_at_ms.contains_key(dm_id)
            && self.unarchived_at_ms.len() >= MAX_DM_PREFS
            && let Some(oldest_k) = self
                .unarchived_at_ms
                .iter()
                .min_by_key(|(_, ts)| **ts)
                .map(|(k, _)| k.clone())
        {
            self.unarchived_at_ms.remove(&oldest_k);
        }
        self.unarchived_at_ms.insert(dm_id.to_string(), now_ms);
    }

    /// Record an explicit unmute tombstone (evicting the oldest tombstone if capped).
    pub fn record_unmuted(&mut self, dm_id: &str, now_ms: u64) {
        if !self.unmuted_at_ms.contains_key(dm_id)
            && self.unmuted_at_ms.len() >= MAX_DM_PREFS
            && let Some(oldest_k) = self
                .unmuted_at_ms
                .iter()
                .min_by_key(|(_, ts)| **ts)
                .map(|(k, _)| k.clone())
        {
            self.unmuted_at_ms.remove(&oldest_k);
        }
        self.unmuted_at_ms.insert(dm_id.to_string(), now_ms);
    }

    /// Clear any prior unarchive tombstone when re-archiving `dm_id`.
    pub fn clear_unarchived(&mut self, dm_id: &str) {
        self.unarchived_at_ms.remove(dm_id);
    }

    /// Clear any prior unmute tombstone when re-muting `dm_id`.
    pub fn clear_unmuted(&mut self, dm_id: &str) {
        self.unmuted_at_ms.remove(dm_id);
    }
}

impl PersonalDmPrefsStateV1 {
    /// Validate every schema, bound, and canonical ID invariant on [`PersonalDmPrefsStateV1`].
    pub fn validate(&self) -> Result<(), MutesStateError> {
        if self.schema != PERSONAL_DM_PREFS_SCHEMA_V1 {
            return Err(MutesStateError::UnsupportedSchema(self.schema.clone()));
        }
        if self.archived_dms.len() > MAX_DM_PREFS {
            return Err(MutesStateError::Invalid(format!(
                "archived_dms exceeds maximum of {MAX_DM_PREFS} entries"
            )));
        }
        if self.muted_dms.len() > MAX_DM_PREFS {
            return Err(MutesStateError::Invalid(format!(
                "muted_dms exceeds maximum of {MAX_DM_PREFS} entries"
            )));
        }
        for dm_id in self.archived_dms.keys() {
            parse_typed_id(IdKind::Dm, dm_id).map_err(|e| {
                MutesStateError::Invalid(format!("invalid archived_dms dm_id: {e}"))
            })?;
        }
        for (dm_id, entry) in &self.muted_dms {
            parse_typed_id(IdKind::Dm, dm_id)
                .map_err(|e| MutesStateError::Invalid(format!("invalid muted_dms dm_id: {e}")))?;
            if let Some(ref chn_id) = entry.channel_id {
                parse_typed_id(IdKind::Channel, chn_id).map_err(|e| {
                    MutesStateError::Invalid(format!("invalid muted_dms channel_id: {e}"))
                })?;
            }
        }
        Ok(())
    }

    /// Remove all muted DM entries whose `expires_at_ms` is `<= now_ms` in place.
    pub fn prune_expired(&mut self, now_ms: u64) {
        self.muted_dms
            .retain(|_, e| e.expires_at_ms.is_none_or(|exp| exp > now_ms));
    }

    /// Return a cloned copy with all expired muted DM entries removed.
    #[must_use]
    pub fn without_expired(&self, now_ms: u64) -> Self {
        let mut cloned = self.clone();
        cloned.prune_expired(now_ms);
        cloned
    }

    /// Merge legacy `archived_dms` / `muted_dms` from an older `PersonalMutesStateV1` blob into
    /// `self` without companion tombstones, preferring newer timestamps.
    pub fn merge_legacy_from_mutes(&mut self, legacy: &PersonalMutesStateV1) {
        self.merge_legacy_from_mutes_with_tombstones(
            legacy,
            &PersonalDmPrefsTombstonesV2::default(),
        );
    }

    /// Merge legacy `archived_dms` / `muted_dms` from an older `PersonalMutesStateV1` blob into
    /// `self`, respecting companion [`PersonalDmPrefsTombstonesV2`] removals and preferring newer
    /// timestamps.
    pub fn merge_legacy_from_mutes_with_tombstones(
        &mut self,
        legacy: &PersonalMutesStateV1,
        tombstones: &PersonalDmPrefsTombstonesV2,
    ) {
        for (dm_id, entry) in &legacy.archived_dms {
            if tombstones
                .unarchived_at_ms
                .get(dm_id)
                .is_some_and(|&removed_at| removed_at >= entry.archived_at_ms)
            {
                continue;
            }
            match self.archived_dms.get(dm_id) {
                Some(cur) if cur.archived_at_ms >= entry.archived_at_ms => {}
                _ if self.archived_dms.len() < MAX_DM_PREFS
                    || self.archived_dms.contains_key(dm_id) =>
                {
                    self.archived_dms.insert(dm_id.clone(), entry.clone());
                }
                _ => {}
            }
        }
        for (dm_id, entry) in &legacy.muted_dms {
            if tombstones
                .unmuted_at_ms
                .get(dm_id)
                .is_some_and(|&removed_at| removed_at >= entry.muted_at_ms)
            {
                continue;
            }
            match self.muted_dms.get(dm_id) {
                Some(cur) if cur.muted_at_ms >= entry.muted_at_ms => {}
                _ if self.muted_dms.len() < MAX_DM_PREFS || self.muted_dms.contains_key(dm_id) => {
                    let mut merged = entry.clone();
                    if merged.channel_id.is_none() {
                        merged.channel_id = self
                            .muted_dms
                            .get(dm_id)
                            .and_then(|cur| cur.channel_id.clone());
                    }
                    self.muted_dms.insert(dm_id.clone(), merged);
                }
                _ => {}
            }
        }
    }
}
