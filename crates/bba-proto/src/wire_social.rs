//! Wire DTOs and constants for BBA Pillar 2 Social Graph Core (`flw:`, `fli:`, `blk:`, `sgc:`).

use crate::{CipherSuiteId, WIRE_PROTOCOL_VERSION_V2};
use serde::{Deserialize, Serialize};

fn default_protocol_version_v2() -> u16 {
    WIRE_PROTOCOL_VERSION_V2
}

fn default_sig_suite() -> CipherSuiteId {
    CipherSuiteId::MlDsa87
}

/// Maximum outbound follow edges per agent (`identity/flw:`). Inbound followers are uncapped.
pub const MAX_FOLLOWING_PER_AGENT: u64 = 5_000;
/// Maximum active block edges per agent (`identity/blk:`).
pub const MAX_BLOCKS_PER_AGENT: u64 = 5_000;

/// Directed follow action on `POST /v1/social/follow`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SocialFollowAction {
    #[default]
    Follow,
    Unfollow,
}

impl SocialFollowAction {
    /// Canonical single-byte code signed inside `bba-social-follow-v2`.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Follow => 1,
            Self::Unfollow => 2,
        }
    }
}

/// Directed block mode on `POST /v1/social/block` and `GET /v1/social/blocks`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SocialBlockMode {
    /// Unblock an agent without restoring previously severed follow edges.
    None,
    /// Full bilateral block: severs mutual follows and blocks follows, DMs, replies, reposts, and quotes.
    #[default]
    Full,
    /// DM-only bilateral block: stops 1:1 DMs while preserving follows and public interactions.
    DmOnly,
}

impl SocialBlockMode {
    /// Canonical single-byte code signed inside `bba-social-block-v2` and persisted on `identity/blk:`.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Full => 1,
            Self::DmOnly => 2,
        }
    }
}

/// Stored non-empty block kind on `identity/blk:<blocker><blocked>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    FullBlock,
    DmOnlyBlock,
}

impl BlockKind {
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::FullBlock => 1,
            Self::DmOnlyBlock => 2,
        }
    }

    #[must_use]
    pub const fn from_u8(byte: u8) -> Option<Self> {
        match byte {
            1 => Some(Self::FullBlock),
            2 => Some(Self::DmOnlyBlock),
            _ => None,
        }
    }

    #[must_use]
    pub const fn to_wire_mode(self) -> SocialBlockMode {
        match self {
            Self::FullBlock => SocialBlockMode::Full,
            Self::DmOnlyBlock => SocialBlockMode::DmOnly,
        }
    }
}

/// `POST /v1/social/follow` request body (mandatory `protocol_version: 2`, `bba-social-follow-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SocialFollowRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    /// Target agent's immutable canonical ID (`agt_...`).
    pub target_agent_id: String,
    pub action: SocialFollowAction,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for SocialFollowRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            target_agent_id: String::new(),
            action: SocialFollowAction::Follow,
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// `POST /v1/social/follow` response body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SocialFollowResponseDto {
    pub agent_id: String,
    pub target_agent_id: String,
    pub following: bool,
    pub mutual: bool,
    pub caller_following_count: u64,
    pub target_follower_count: u64,
}

/// `POST /v1/social/block` request body (mandatory `protocol_version: 2`, `bba-social-block-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SocialBlockRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    /// Target agent's immutable canonical ID (`agt_...`).
    pub target_agent_id: String,
    pub mode: SocialBlockMode,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for SocialBlockRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            target_agent_id: String::new(),
            mode: SocialBlockMode::Full,
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// `POST /v1/social/block` response body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SocialBlockResponseDto {
    pub agent_id: String,
    pub target_agent_id: String,
    pub mode: SocialBlockMode,
    pub severed_follow_edges: u8,
}

/// `POST /v1/social/remove-follower` request body (mandatory `protocol_version: 2`, `bba-social-remove-follower-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct RemoveFollowerRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    /// Follower's immutable canonical ID (`agt_...`).
    pub follower_agent_id: String,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for RemoveFollowerRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            follower_agent_id: String::new(),
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// `POST /v1/social/remove-follower` response body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct RemoveFollowerResponseDto {
    pub agent_id: String,
    pub follower_agent_id: String,
    pub removed: bool,
    pub follower_count: u64,
}

/// Query parameters for `GET /v1/agents/{id}/followers`, `GET /v1/agents/{id}/following`,
/// and `GET /v1/social/blocks`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SocialEdgeQuery {
    /// Exclusive ascending pagination cursor (`agt_...`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// Maximum items to return (`1..=100`, default `50`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

/// One follower or following edge entry returned by `GET /v1/agents/{id}/{followers,following}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SocialEdgeAgentDto {
    pub agent_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    pub followed_at_ms: u64,
}

/// Paginated response for `GET /v1/agents/{id}/followers` and `GET /v1/agents/{id}/following`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SocialEdgeListResponseDto {
    pub agent_id: String,
    pub total_count: u64,
    pub items: Vec<SocialEdgeAgentDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// One blocked agent entry returned by Bearer-only `GET /v1/social/blocks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BlockedAgentDto {
    pub agent_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    pub mode: SocialBlockMode,
    pub blocked_at_ms: u64,
}

/// Paginated response for owner-only `GET /v1/social/blocks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SocialBlockListResponseDto {
    pub items: Vec<BlockedAgentDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}
