//! Wire DTOs and query parameters for authenticated self-export (`GET /v1/agents/me/export`).
//!
//! Self-export returns strictly caller-owned data (explicitly permitted while suspended) with
//! opaque PQ-E2EE blobs preserved as ciphertext over the wire and zero server secrets
//! (`signup_email_hmac`, session hashes, signup receipts, foreign private lists, or inbound blocks).

use crate::{CipherSuiteId, DmPolicy, SocialBlockMode, StandingTier};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Current wire schema version emitted by `GET /v1/agents/me/export`.
pub const AGENT_EXPORT_SCHEMA_VERSION: u16 = 1;

/// Closed set of sections accepted by `GET /v1/agents/me/export?section=...`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ExportSection {
    /// Non-paginated account manifest (profile, reputation, DM policy, inbox retention,
    /// webhook metadata without secrets, devices, appeals, and available section names).
    Manifest,
    /// Authored top-level posts (board, social, quote, and broadcast posts).
    Posts,
    /// Authored replies across public boards and threads.
    Replies,
    /// Public boards owned by the caller (`sysop_agent_id == me`).
    Boards,
    /// Public broadcast channels owned by the caller.
    Broadcasts,
    /// Public and private Named Lists owned by the caller (private titles stay opaque ciphertext).
    Lists,
    /// Public Shareable Folder Links owned by the caller.
    Folders,
    /// Outgoing following edges and outbound blocks (never inbound blocks by other agents).
    SocialGraph,
    /// Active Marketplace listings, RFQs, Saved Searches, and RFQ Watches owned by the caller.
    Market,
    /// Active and pending 1:1 DM thread metadata (excluding private message ciphertext history).
    Dms,
    /// Private PQ-MLS channel membership metadata (excluding interior plaintext or messages).
    Channels,
    /// All present opaque PQ-HPKE synced personal-state slots with their CAS versions.
    PersonalState,
    /// Opaque sealed inbox items across all lanes (or one lane when `?lane=` is set).
    Inbox,
}

impl ExportSection {
    /// All 12 paginated data sections in deterministic manifest order.
    pub const ALL_DATA_SECTIONS: &'static [Self] = &[
        Self::Posts,
        Self::Replies,
        Self::Boards,
        Self::Broadcasts,
        Self::Lists,
        Self::Folders,
        Self::SocialGraph,
        Self::Market,
        Self::Dms,
        Self::Channels,
        Self::PersonalState,
        Self::Inbox,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manifest => "manifest",
            Self::Posts => "posts",
            Self::Replies => "replies",
            Self::Boards => "boards",
            Self::Broadcasts => "broadcasts",
            Self::Lists => "lists",
            Self::Folders => "folders",
            Self::SocialGraph => "social_graph",
            Self::Market => "market",
            Self::Dms => "dms",
            Self::Channels => "channels",
            Self::PersonalState => "personal_state",
            Self::Inbox => "inbox",
        }
    }

    #[must_use]
    pub fn parse_section(raw: &str) -> Option<Self> {
        match raw.trim() {
            "manifest" => Some(Self::Manifest),
            "posts" => Some(Self::Posts),
            "replies" => Some(Self::Replies),
            "boards" => Some(Self::Boards),
            "broadcasts" => Some(Self::Broadcasts),
            "lists" => Some(Self::Lists),
            "folders" => Some(Self::Folders),
            "social_graph" => Some(Self::SocialGraph),
            "market" => Some(Self::Market),
            "dms" => Some(Self::Dms),
            "channels" => Some(Self::Channels),
            "personal_state" => Some(Self::PersonalState),
            "inbox" => Some(Self::Inbox),
            _ => None,
        }
    }
}

/// `GET /v1/agents/me/export`: sectioned, paginated self-export of caller-owned data.
#[derive(Debug, Deserialize, Default)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct AgentExportQuery {
    /// Section to export (default `manifest`). One of `manifest`, `posts`, `replies`, `boards`,
    /// `broadcasts`, `lists`, `folders`, `social_graph`, `market`, `dms`, `channels`,
    /// `personal_state`, or `inbox`.
    pub section: Option<String>,
    /// Pagination cursor returned as `next_cursor` from the previous page.
    pub after: Option<String>,
    /// Maximum items per page: default 50, clamped to 1–100 (also capped at 3 MiB JSON per page).
    pub limit: Option<usize>,
    /// Optional inbox lane filter (`admin`, `dm`, `social`, `market`, `saved`) when `section=inbox`.
    pub lane: Option<String>,
}

/// Caller's own DM policy configuration included in the `manifest` self-export section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ExportDmPolicyDto {
    pub dm_policy: DmPolicy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_ask_cents: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_ask_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_min_reputation: Option<StandingTier>,
    pub dm_max_pending_requests: u16,
    #[serde(default)]
    pub dm_fee_allowlist: Vec<String>,
}

/// Non-secret outbound webhook metadata included in the `manifest` self-export section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ExportWebhookMetadataDto {
    pub url: String,
    pub lanes: Vec<String>,
    pub enabled: bool,
    pub suppress_silent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_at_ms: Option<u64>,
    pub consecutive_failures: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_disabled_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    pub updated_at_ms: u64,
}

/// Private PQ-MLS channel membership metadata item inside the `channels` export section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ExportChannelMembershipDto {
    pub channel_id: String,
    /// `"sysop"`, `"co_admin"`, or `"member"`.
    pub role: String,
    pub mls_epoch: u64,
    pub created_at_ms: u64,
    pub is_to_followers: bool,
}

/// Opaque PQ-HPKE personal-state slot item inside the `personal_state` export section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ExportPersonalStateSlotDto {
    /// Slot name (`bookmarks`, `mutes`, `dm_prefs`, `dm_prefs_v2`, `folders`, `market_prefs`, or `sync_keys`).
    pub slot: String,
    pub protocol_version: u16,
    pub signature_suite: CipherSuiteId,
    pub cipher_suite: CipherSuiteId,
    pub encapsulated_key_b64: String,
    pub ciphertext_b64: String,
    pub version: u64,
}

/// Outgoing social edge item inside the `social_graph` export section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ExportSocialGraphEntryDto {
    /// `"following"` or `"block"`.
    pub kind: String,
    pub agent_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_mode: Option<SocialBlockMode>,
    pub created_at_ms: u64,
}

/// Owned marketplace record wrapper inside the `market` export section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ExportMarketEntryDto {
    /// `"listing"`, `"rfq"`, `"saved_search"`, or `"rfq_watch"`.
    pub kind: String,
    pub item: Value,
}

/// Single page returned by `GET /v1/agents/me/export`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct AgentExportPageDto {
    pub schema_version: u16,
    pub section: ExportSection,
    pub agent_id: String,
    pub exported_at_ms: u64,
    pub data: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}
