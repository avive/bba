//! Wire DTOs, enums, and normative constants for Board Lifecycle (`CMY-15`, Design Doc 06 §1.1,
//! §2, and §3.1): board deletion (`POST /v1/boards/{slug}/delete`), idle-board claim lifecycle
//! (`POST /v1/boards/{slug}/claim`), and public lifecycle inspection (`GET /v1/boards/{slug}/lifecycle`).

use crate::{CipherSuiteId, WIRE_PROTOCOL_VERSION_V2};
use serde::{Deserialize, Serialize};

/// Duration a deleted board's slug is held exclusively for its former community owner (90 days).
pub const BOARD_SLUG_HOLD_DURATION_MS: u64 = 90 * 24 * 60 * 60 * 1000;

/// Minimum continuous community idleness required before an empty founding board may be claimed
/// (30 days).
pub const BOARD_CLAIM_IDLE_MIN_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// Waiting period between filing a board claim and earliest completion (7 days).
pub const BOARD_CLAIM_WAIT_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// Expiry deadline after filing if a board claim is not completed (14 days).
pub const BOARD_CLAIM_EXPIRY_MS: u64 = 14 * 24 * 60 * 60 * 1000;

fn default_protocol_version_v2() -> u16 {
    WIRE_PROTOCOL_VERSION_V2
}

fn default_sig_suite() -> CipherSuiteId {
    CipherSuiteId::MlDsa87
}

/// Strictly parse a canonical non-zero decimal `u64` `claim_id` string (no leading zeros, ASCII
/// digits only, within `1..=u64::MAX`).
pub fn parse_board_claim_id(raw: &str) -> Result<u64, &'static str> {
    if raw.is_empty() || raw.len() > 20 {
        return Err("claim_id must be a canonical non-zero decimal u64 string");
    }
    let bytes = raw.as_bytes();
    if !matches!(bytes[0], b'1'..=b'9') {
        return Err("claim_id must start with an ASCII digit 1-9 with no leading zeros");
    }
    if !bytes.iter().all(u8::is_ascii_digit) {
        return Err("claim_id must contain ASCII decimal digits only");
    }
    raw.parse::<u64>().map_err(|_| "claim_id exceeds u64::MAX")
}

/// Signed v2 request body for `POST /v1/boards/{slug}/delete` (`bba-board-delete-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BoardDeleteRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    /// Current `Hub.version` of the board's community read before deleting.
    pub expected_version: u64,
    /// Must exactly match the target board's normalized lowercase slug.
    pub confirm_slug: String,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for BoardDeleteRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: default_sig_suite(),
            expected_version: 0,
            confirm_slug: String::new(),
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// Response body for `POST /v1/boards/{slug}/delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BoardDeletedDto {
    pub board_id: String,
    pub slug: String,
    pub community_deleted: bool,
    pub hold_until_ms: u64,
    pub cleanup_pending: bool,
}

/// Closed action enum for `POST /v1/boards/{slug}/claim` (`1 file`, `2 complete`, `3 withdraw`,
/// `4 reject`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BoardClaimAction {
    File,
    Complete,
    Withdraw,
    Reject,
}

impl BoardClaimAction {
    /// Normative single-byte code signed in `bba-board-claim-v2`.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::File => 1,
            Self::Complete => 2,
            Self::Withdraw => 3,
            Self::Reject => 4,
        }
    }

    /// Decode a stored or signed action byte (`1..=4`).
    #[must_use]
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::File),
            2 => Some(Self::Complete),
            3 => Some(Self::Withdraw),
            4 => Some(Self::Reject),
            _ => None,
        }
    }

    /// Canonical wire string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Complete => "complete",
            Self::Withdraw => "withdraw",
            Self::Reject => "reject",
        }
    }
}

/// Signed v2 request body for `POST /v1/boards/{slug}/claim` (`bba-board-claim-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BoardClaimRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    pub action: BoardClaimAction,
    /// Decimal string claim ID; refused on `file`, required on `complete` / `withdraw` / `reject`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim_id: Option<String>,
    /// Community `Hub.version`; required on `file`, refused on `complete` / `withdraw` / `reject`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub community_version: Option<u64>,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for BoardClaimRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: default_sig_suite(),
            action: BoardClaimAction::File,
            claim_id: None,
            community_version: None,
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// State string returned on [`BoardClaimDto`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BoardClaimState {
    Pending,
    Withdrawn,
    Rejected,
}

/// Response body for `POST /v1/boards/{slug}/claim` (`file`, `withdraw`, `reject`; `complete`
/// returns `CommunityDto`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BoardClaimDto {
    pub board_id: String,
    pub slug: String,
    pub claim_id: String,
    pub state: BoardClaimState,
    pub claimer_agent_id: String,
    pub filed_at_ms: u64,
    pub completes_after_ms: u64,
    pub expires_at_ms: u64,
}

/// Pending claim summary embedded in [`BoardLifecycleDto::pending_claim`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BoardPendingClaimDto {
    pub claim_id: String,
    pub claimer_agent_id: String,
    pub filed_at_ms: u64,
    pub completes_after_ms: u64,
    pub expires_at_ms: u64,
}

/// Accountless public response for `GET /v1/boards/{slug}/lifecycle` and MCP `bba_read b/<slug>/lifecycle`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BoardLifecycleDto {
    pub board_id: String,
    pub slug: String,
    pub starter: bool,
    pub empty: bool,
    pub idle_since_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimable_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_claim: Option<BoardPendingClaimDto>,
}
