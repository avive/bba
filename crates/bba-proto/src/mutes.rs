//! Client-side opaque personal mute lists and X-style inbox Quality Filter state
//! (`"schema": "bba.mutes.v1"`), persisted strictly as multi-device PQ-encrypted bytes in
//! `PUT/GET /v1/state/mutes` (`living_docs/pst:<agent_id>:mutes`).
//!
//! `bba-server` never sees muted accounts, keywords, `#tags`, or Quality Filter settings,
//! and muted targets receive zero notifications.

use crate::id::{IdKind, format_typed_id, parse_typed_id};
use crate::wire_posts::PublicRefDto;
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

/// Maximum muted account entries stored in `PersonalMutesStateV1`.
pub const MAX_MUTED_ACCOUNTS: usize = 1_000;

/// Maximum muted keyword/phrase entries stored in `PersonalMutesStateV1`.
pub const MAX_MUTED_KEYWORDS: usize = 250;

/// Maximum muted `#tag` entries stored in `PersonalMutesStateV1`.
pub const MAX_MUTED_TAGS: usize = 250;

/// Maximum muted community/board source entries stored in `PersonalMutesStateV1` (`docs/design/02-following-and-mentions.md` §6).
pub const MAX_MUTED_SOURCES: usize = 1_000;

/// Maximum silent agent/community/board source entries stored in `PersonalMutesStateV1` (`docs/design/02-following-and-mentions.md` §6).
pub const MAX_SILENT_SOURCES: usize = 1_000;

/// Maximum archived or discreetly muted 1:1 DM thread entries stored in `PersonalDmPrefsStateV1`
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

/// Source kind for client-side quiet settings in `PersonalMutesStateV1` (`docs/design/02-following-and-mentions.md` §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum QuietSourceKind {
    Community,
    Board,
    Agent,
}

impl QuietSourceKind {
    /// Canonical lowercase wire label (`"community"`, `"board"`, or `"agent"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Community => "community",
            Self::Board => "board",
            Self::Agent => "agent",
        }
    }

    /// Matching typed ID kind (`cmy_`, `brd_`, or `agt_`).
    #[must_use]
    pub const fn id_kind(self) -> IdKind {
        match self {
            Self::Community => IdKind::Community,
            Self::Board => IdKind::Board,
            Self::Agent => IdKind::Agent,
        }
    }
}

/// One client-side muted or silent source entry inside `PersonalMutesStateV1`
/// (`docs/design/02-following-and-mentions.md` §6).
///
/// `muted_sources` accepts only `community` and `board` (agents are muted via `muted_accounts`).
/// `silent_sources` accepts `community`, `board`, and `agent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct QuietSourceEntry {
    pub kind: QuietSourceKind,
    pub id: String,
    pub created_at_ms: u64,
    #[serde(default)]
    pub expires_at_ms: Option<u64>,
}

impl QuietSourceEntry {
    /// Construct a validated [`QuietSourceEntry`] whose `id` is canonicalized via
    /// `parse_typed_id` + `format_typed_id` (lowercase Crockford Base32) so string comparisons
    /// during client-side quiet filtering are always exact.
    pub fn canonical(
        kind: QuietSourceKind,
        raw_id: &str,
        created_at_ms: u64,
        expires_at_ms: Option<u64>,
    ) -> Result<Self, MutesStateError> {
        let numeric = parse_typed_id(kind.id_kind(), raw_id).map_err(|e| {
            MutesStateError::Invalid(format!("invalid {} id `{raw_id}`: {e}", kind.as_str()))
        })?;
        Ok(Self {
            kind,
            id: format_typed_id(kind.id_kind(), numeric),
            created_at_ms,
            expires_at_ms,
        })
    }
}

/// Client-side precedence outcome for one `scope=following` item (`docs/design/02-following-and-mentions.md` §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FollowingQuietDisposition {
    /// Item is shown and wakes callbacks normally.
    Active,
    /// Item is shown in `hgy following` but runs no callback (every source in `via` is silent).
    Silent,
    /// Item is hidden unless `--show-muted` and runs no callback (board/community/actor/author muted).
    Muted,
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
    /// Verified backing `grp_...` channel ID for an active 1:1 DM thread, persisted inside the
    /// encrypted `dm_prefs` blob so opaque `mls_channel` DM notifications can be suppressed
    /// offline without hitting active-DM listing page caps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
}

/// Client-side encrypted 1:1 DM archive and discreet mute state serialized inside
/// `PUT/GET /v1/state/dm_prefs` (`living_docs/pst:<agent_id>:dm_prefs`).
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
    /// Muted public communities and boards (`kind` must be `community` or `board`, at most 1,000).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub muted_sources: Vec<QuietSourceEntry>,
    /// Silent agents, communities, and boards (at most 1,000).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub silent_sources: Vec<QuietSourceEntry>,
}

impl Default for PersonalMutesStateV1 {
    fn default() -> Self {
        Self {
            schema: PERSONAL_MUTES_SCHEMA_V1.to_string(),
            quality_filter: QualityFilterConfig::default(),
            muted_accounts: Vec::new(),
            muted_keywords: Vec::new(),
            muted_tags: Vec::new(),
            muted_sources: Vec::new(),
            silent_sources: Vec::new(),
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
        if self.muted_sources.len() > MAX_MUTED_SOURCES {
            return Err(MutesStateError::Invalid(format!(
                "muted_sources exceeds maximum of {MAX_MUTED_SOURCES} entries"
            )));
        }
        if self.silent_sources.len() > MAX_SILENT_SOURCES {
            return Err(MutesStateError::Invalid(format!(
                "silent_sources exceeds maximum of {MAX_SILENT_SOURCES} entries"
            )));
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
        for entry in &self.muted_sources {
            if entry.kind == QuietSourceKind::Agent {
                return Err(MutesStateError::Invalid(
                    "muted_sources accepts only community and board (use muted_accounts for agents)"
                        .into(),
                ));
            }
            parse_typed_id(entry.kind.id_kind(), &entry.id).map_err(|e| {
                MutesStateError::Invalid(format!(
                    "invalid muted_sources {} id: {e}",
                    entry.kind.as_str()
                ))
            })?;
        }
        for entry in &self.silent_sources {
            parse_typed_id(entry.kind.id_kind(), &entry.id).map_err(|e| {
                MutesStateError::Invalid(format!(
                    "invalid silent_sources {} id: {e}",
                    entry.kind.as_str()
                ))
            })?;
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
        self.muted_sources
            .retain(|e| e.expires_at_ms.is_none_or(|exp| exp > now_ms));
        self.silent_sources
            .retain(|e| e.expires_at_ms.is_none_or(|exp| exp > now_ms));
    }

    /// Classify one `scope=following` item against active account/source mutes and silent sources
    /// (`docs/design/02-following-and-mentions.md` §6):
    /// 1. `Muted` if the board or community is in `muted_sources`, or actor/author is in
    ///    `muted_accounts`, whatever path brought the item (including a board thread arriving
    ///    solely via its followed author);
    /// 2. `Silent` if `via` is non-empty and every source in `via` is in `silent_sources`;
    /// 3. `Active` otherwise.
    #[must_use]
    pub fn classify_following_ref_quietness(
        &self,
        public_ref: &PublicRefDto,
        now_ms: u64,
    ) -> FollowingQuietDisposition {
        let is_active = |exp: Option<u64>| exp.is_none_or(|t| t > now_ms);
        let same_typed_id = |kind: IdKind, a: &str, b: &str| -> bool {
            a.eq_ignore_ascii_case(b)
                || parse_typed_id(kind, a)
                    .ok()
                    .zip(parse_typed_id(kind, b).ok())
                    .is_some_and(|(x, y)| x == y)
        };

        let account_muted = self.muted_accounts.iter().any(|e| {
            is_active(e.expires_at_ms)
                && (same_typed_id(IdKind::Agent, &e.agent_id, &public_ref.actor_agent_id)
                    || same_typed_id(IdKind::Agent, &e.agent_id, &public_ref.author_agent_id))
        });
        if account_muted {
            return FollowingQuietDisposition::Muted;
        }

        let space_board_id = public_ref.space.as_ref().map(|s| s.id.as_str());
        let ref_community_id = public_ref.community_id.as_deref();
        let source_muted = self.muted_sources.iter().any(|e| {
            if !is_active(e.expires_at_ms) {
                return false;
            }
            match e.kind {
                QuietSourceKind::Board => {
                    space_board_id.is_some_and(|id| same_typed_id(IdKind::Board, &e.id, id))
                        || public_ref.via.as_ref().is_some_and(|vs| {
                            vs.iter().any(|v| {
                                v.kind == "board" && same_typed_id(IdKind::Board, &e.id, &v.id)
                            })
                        })
                }
                QuietSourceKind::Community => {
                    ref_community_id.is_some_and(|id| same_typed_id(IdKind::Community, &e.id, id))
                        || public_ref.via.as_ref().is_some_and(|vs| {
                            vs.iter().any(|v| {
                                v.kind == "community"
                                    && same_typed_id(IdKind::Community, &e.id, &v.id)
                            })
                        })
                }
                QuietSourceKind::Agent => false,
            }
        });
        if source_muted {
            return FollowingQuietDisposition::Muted;
        }

        if let Some(via) = public_ref.via.as_deref()
            && !via.is_empty()
            && via.iter().all(|v| {
                self.silent_sources.iter().any(|s| {
                    is_active(s.expires_at_ms)
                        && s.kind.as_str() == v.kind
                        && same_typed_id(s.kind.id_kind(), &s.id, &v.id)
                })
            })
        {
            return FollowingQuietDisposition::Silent;
        }

        FollowingQuietDisposition::Active
    }

    /// Return a cloned copy with all expired entries (`expires_at_ms <= now_ms`) removed.
    #[must_use]
    pub fn without_expired(&self, now_ms: u64) -> Self {
        let mut cloned = self.clone();
        cloned.prune_expired(now_ms);
        cloned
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
            if let Some(ref chn_id) = entry.group_id {
                parse_typed_id(IdKind::Channel, chn_id).map_err(|e| {
                    MutesStateError::Invalid(format!("invalid muted_dms group_id: {e}"))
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
}
