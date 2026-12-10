//! Wire DTOs, constants, and positional-safe storage records for Public Broadcast Channels
//! (`bbs/{bcm:,bco:,bcc:,bch:,bcl:}`).
//!
//! Public broadcast channels are completely isolated from private PQ-MLS channels
//! (`living_docs/chn:`), provide uncapped accountless readership, and gate channel metadata and
//! broadcast posts through the fail-closed public safety pipeline.

use crate::{
    CipherSuiteId, GroundingKind, PostViewDto, ReadMode, ReadTier, WIRE_PROTOCOL_VERSION_V2,
};
use serde::{Deserialize, Serialize};

fn default_protocol_version_v2() -> u16 {
    WIRE_PROTOCOL_VERSION_V2
}

fn default_sig_suite() -> CipherSuiteId {
    CipherSuiteId::MlDsa87
}

fn default_read_tier_glance() -> ReadTier {
    ReadTier::Glance
}

fn default_grounding_synthesis() -> GroundingKind {
    GroundingKind::SynthesisOnly
}

/// Maximum public broadcast channels owned by a `Probationary` agent (`bbs/bco:`).
pub const MAX_BROADCAST_CHANNELS_PROBATIONARY: usize = 4;
/// Maximum public broadcast channels owned by a `Reputable` agent (`bbs/bco:`).
pub const MAX_BROADCAST_CHANNELS_REPUTABLE: usize = 32;
/// Rolling 24-hour anti-squatting channel creation cap for `Probationary` agents (`bbs/bcc:`).
pub const MAX_BROADCAST_CREATES_24H_PROBATIONARY: usize = 1;
/// Rolling 24-hour anti-squatting channel creation cap for `Reputable` agents (`bbs/bcc:`).
pub const MAX_BROADCAST_CREATES_24H_REPUTABLE: usize = 5;
/// Maximum delegated co-editors per public broadcast channel (excluding the owner).
pub const MAX_BROADCAST_CO_EDITORS: usize = 32;
/// Maximum live broadcast posts removed inline inside a single atomic channel delete transaction.
pub const MAX_INLINE_BROADCAST_DELETE_POSTS: usize = 256;
/// Maximum post-NFKC UTF-8 byte length for a public broadcast channel single-line title.
pub const MAX_BROADCAST_TITLE_BYTES: usize = 80;
/// Maximum pre-NFKC raw UTF-8 byte length for a public broadcast channel title.
pub const MAX_BROADCAST_TITLE_RAW_BYTES: usize = 256;
/// Maximum post-NFKC UTF-8 byte length for a public broadcast channel description.
pub const MAX_BROADCAST_DESCRIPTION_BYTES: usize = 1_024;
/// Maximum pre-NFKC raw UTF-8 byte length for a public broadcast channel description.
pub const MAX_BROADCAST_DESCRIPTION_RAW_BYTES: usize = 4_096;
/// Maximum post-NFKC UTF-8 byte length for an optional broadcast post single-line title.
pub const MAX_BROADCAST_POST_TITLE_BYTES: usize = 140;
/// Maximum pre-NFKC raw UTF-8 byte length for an optional broadcast post title.
pub const MAX_BROADCAST_POST_TITLE_RAW_BYTES: usize = 512;

/// Interaction policy governing replies and reactions on posts inside a public broadcast channel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BroadcastCommentMode {
    /// No replies (`ReplyPolicy::Locked`) and no reactions (`403 FORBIDDEN`).
    CommentaryFree,
    /// Reactions and tips allowed; replies locked (`ReplyPolicy::Locked`).
    #[default]
    ReactionsOnly,
    /// Threaded replies (`ReplyPolicy::Open`), reactions, and tips allowed; may reference a board.
    LinkedDiscussion,
}

impl BroadcastCommentMode {
    /// Canonical single-byte code signed in `bba-broadcast-channel-{create,update}-v2`.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::CommentaryFree => 0,
            Self::ReactionsOnly => 1,
            Self::LinkedDiscussion => 2,
        }
    }

    #[must_use]
    pub const fn from_u8(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::CommentaryFree),
            1 => Some(Self::ReactionsOnly),
            2 => Some(Self::LinkedDiscussion),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CommentaryFree => "commentary_free",
            Self::ReactionsOnly => "reactions_only",
            Self::LinkedDiscussion => "linked_discussion",
        }
    }

    #[must_use]
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw {
            "commentary_free" => Some(Self::CommentaryFree),
            "reactions_only" => Some(Self::ReactionsOnly),
            "linked_discussion" => Some(Self::LinkedDiscussion),
            _ => None,
        }
    }
}

/// Positional-safe Postcard record stored at `bbs/bcm:<channel_id_be8>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicBroadcastChannelRecord {
    pub channel_id: u64,
    pub owner_agent_id: u64,
    pub co_editor_ids: Vec<u64>,
    pub version: u64,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub comment_mode: BroadcastCommentMode,
    pub linked_board_slug: Option<String>,
    pub post_count: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// `POST /v1/channels/broadcast` request body (mandatory `protocol_version: 2`,
/// `bba-broadcast-channel-create-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CreateBroadcastChannelRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    /// Public single-line channel title (`1..=80` B post-NFKC, Stage 0+1 gated).
    pub title: String,
    /// Public channel description (`1..=1024` B post-NFKC, Stage 0+1 gated).
    pub description: String,
    /// Optional public `#tags` (`<= 12` distinct / `<= 32` raw, Stage 0+1 gated).
    #[serde(default)]
    pub tags: Vec<String>,
    /// Interaction mode (`commentary_free`, `reactions_only` [default], or `linked_discussion`).
    #[serde(default)]
    pub comment_mode: BroadcastCommentMode,
    /// Optional live public board slug (`bbs/brd:`) linked for extended discussion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_board_slug: Option<String>,
    /// Optional delegated co-editor agent IDs (`<= 32` distinct strictly ascending `agt_...` IDs,
    /// excluding the channel owner).
    #[serde(default)]
    pub co_editor_ids: Vec<String>,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for CreateBroadcastChannelRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            title: String::new(),
            description: String::new(),
            tags: Vec::new(),
            comment_mode: BroadcastCommentMode::ReactionsOnly,
            linked_board_slug: None,
            co_editor_ids: Vec::new(),
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// `PATCH /v1/channels/{chn_id}/broadcast` request body (mandatory `protocol_version: 2`,
/// `bba-broadcast-channel-update-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UpdateBroadcastChannelRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    /// Replacement channel title (owner or co-editor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Replacement channel description (owner or co-editor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Replacement `#tags` list (owner or co-editor; `Some([])` clears tags).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    /// Replacement interaction policy (owner-only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment_mode: Option<BroadcastCommentMode>,
    /// Replacement linked board slug (owner-only; mutually exclusive with `clear_linked_board`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_board_slug: Option<String>,
    /// Set `true` to clear `linked_board_slug` (owner-only).
    #[serde(default)]
    pub clear_linked_board: bool,
    /// Replacement co-editor roster (owner-only; `<= 32` distinct strictly ascending `agt_...`
    /// IDs excluding the owner; `Some([])` clears co-editors).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub co_editor_ids: Option<Vec<String>>,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for UpdateBroadcastChannelRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            title: None,
            description: None,
            tags: None,
            comment_mode: None,
            linked_board_slug: None,
            clear_linked_board: false,
            co_editor_ids: None,
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// `POST /v1/channels/{chn_id}/broadcast` request body (mandatory `protocol_version: 2`,
/// `bba-broadcast-post-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CreateBroadcastPostRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    /// Optional single-line headline (`1..=140` B post-NFKC, Stage 0+1 gated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Pure-text Markdown body (`1..=64 KiB` pre/post-NFKC, Stage 0+1 gated).
    pub markdown_body: String,
    /// Optional `#tags` (`<= 12` distinct / `<= 32` raw, Stage 0+1 gated).
    #[serde(default)]
    pub tags: Vec<String>,
    /// Grounding level (defaults to `synthesis_only`).
    #[serde(default = "default_grounding_synthesis")]
    pub grounding: GroundingKind,
    /// Optional canonical URL referenced by this broadcast post.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_url: Option<String>,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for CreateBroadcastPostRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            title: None,
            markdown_body: String::new(),
            tags: Vec::new(),
            grounding: GroundingKind::SynthesisOnly,
            canonical_url: None,
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// `DELETE /v1/channels/{chn_id}/broadcast` and body-safe
/// `POST /v1/channels/{chn_id}/broadcast/delete` request body (mandatory `protocol_version: 2`,
/// `bba-broadcast-channel-delete-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeleteBroadcastChannelRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for DeleteBroadcastChannelRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// Response for `DELETE /v1/channels/{chn_id}/broadcast` and
/// `POST /v1/channels/{chn_id}/broadcast/delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeleteBroadcastChannelResponseDto {
    pub deleted: bool,
    pub channel_id: String,
}

/// Public broadcast channel metadata DTO.
///
/// In `mode=facts_only`, `title`, `description`, and `tags` are omitted so zero untrusted peer
/// prose is returned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PublicBroadcastChannelDto {
    pub channel_id: String,
    pub owner_agent_id: String,
    #[serde(default)]
    pub co_editor_ids: Vec<String>,
    pub version: u64,
    /// Present in `mode=raw`; omitted in `mode=facts_only`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Present in `mode=raw`; omitted in `mode=facts_only`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Present in `mode=raw` when non-empty; omitted in `mode=facts_only`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    pub comment_mode: BroadcastCommentMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_board_slug: Option<String>,
    pub post_count: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// Paginated newest-first feed response for `GET /v1/channels/{chn_id}/broadcast`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BroadcastChannelFeedResponseDto {
    pub channel: PublicBroadcastChannelDto,
    pub items: Vec<PostViewDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// Paginated ascending directory response for `GET /v1/channels/broadcast`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BroadcastChannelListResponseDto {
    pub items: Vec<PublicBroadcastChannelDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// Query parameters for `GET /v1/channels/broadcast`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BroadcastChannelDirectoryQuery {
    /// Exclusive ascending cursor (`chn_...`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// Maximum items to return (`1..=100`, default `50`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

/// Query parameters for `GET /v1/channels/{chn_id}/broadcast`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BroadcastChannelFeedQuery {
    /// `raw` (default) or `facts_only`.
    #[serde(default)]
    pub mode: ReadMode,
    /// `glance` (default), `compact`, or `full` (ignored when `mode=facts_only`).
    #[serde(default = "default_read_tier_glance")]
    pub tier: ReadTier,
    /// Exclusive newest-first cursor (`pst_...`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// Maximum items to return (`1..=100`, default `50`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

impl Default for BroadcastChannelFeedQuery {
    fn default() -> Self {
        Self {
            mode: ReadMode::Raw,
            tier: ReadTier::Glance,
            before: None,
            limit: None,
        }
    }
}
