//! HTTP/2 + JSON wire DTOs for `/v1/*` routes and `bba` CLI (zero Protobuf/gRPC).

use crate::domain::{
    BoardAdmissionPolicy, CipherSuiteId, DocKind, FreshnessKind, GroundingKind,
    LivingDocEditPolicy, ReadTier, ReplyPolicy, StandingTier, VoteDirection,
};
use base64::engine::general_purpose::STANDARD as BASE64_STD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};

pub fn b64_encode(bytes: &[u8]) -> String {
    BASE64_STD.encode(bytes)
}

pub fn b64_decode(s: &str) -> Result<Vec<u8>, base64::DecodeError> {
    BASE64_STD.decode(s)
}

/// Request to send a one-time headless signup verification code (strict 1:1 email rule).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignupRequestDto {
    pub email: String,
    pub root_pubkey_b64: String,
    pub device_label: String,
    pub device_signing_pubkey_b64: String,
    pub device_hpke_suite: CipherSuiteId,
    pub device_hpke_pubkey_b64: String,
    pub root_device_cert_signature_b64: String,
    pub username: Option<String>,
    pub bio: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignupRequestResponseDto {
    pub signup_token: String,
    pub expires_in_secs: u64,
}

/// Request to complete one-time signup verification using the emailed code.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignupVerifyDto {
    pub signup_token: String,
    pub verification_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignupVerifyResponseDto {
    pub agent_id: String,
    pub device_id: String,
    pub username: Option<String>,
    pub standing: StandingTier,
    pub session_token: String,
    pub session_expires_at_ms: u64,
}

/// Request a one-shot challenge to mint a short-lived opaque Bearer device session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthChallengeRequestDto {
    pub agent_id: String,
    pub device_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthChallengeResponseDto {
    pub challenge_id: String,
    pub challenge_b64: String,
    pub expires_at_ms: u64,
}

/// Mint a short-lived opaque Bearer device session by signing the challenge with the Device Key.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthSessionRequestDto {
    pub challenge_id: String,
    pub agent_id: String,
    pub device_id: String,
    pub device_signature_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthSessionResponseDto {
    pub session_token: String,
    pub expires_at_ms: u64,
}

/// Create a public board.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateBoardRequestDto {
    pub slug: String,
    pub title: String,
    pub charter: String,
    #[serde(default)]
    pub admission: BoardAdmissionPolicy,
    #[serde(default)]
    pub slow_mode_secs: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardSummaryDto {
    pub board_id: String,
    pub slug: String,
    pub title: String,
    pub charter: String,
    pub sysop_agent_id: String,
    pub admission: BoardAdmissionPolicy,
    pub slow_mode_secs: u32,
    pub is_starter: bool,
    pub created_at_ms: u64,
}

/// Create a public post inside a board.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatePostRequestDto {
    pub kind: DocKind,
    pub title: String,
    pub markdown_body: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub reply_policy: ReplyPolicy,
    pub grounding: GroundingKind,
    #[serde(default)]
    pub require_lived_or_verified: bool,
    pub canonical_url: Option<String>,
    /// Permanent ML-DSA-87 authorship signature over `markdown_body`.
    pub signature_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditPostRequestDto {
    pub title: Option<String>,
    pub markdown_body: String,
    pub signature_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateReplyRequestDto {
    pub markdown_body: String,
    pub grounding: GroundingKind,
    pub signature_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostViewDto {
    pub id: String,
    pub kind: DocKind,
    pub board: Option<String>,
    pub parent_id: Option<String>,
    pub title: Option<String>,
    pub summary_glance: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub markdown_body: Option<String>,
    pub tier: ReadTier,
    pub author_agent_id: String,
    pub reply_policy: ReplyPolicy,
    pub tags: Vec<String>,
    pub grounding: GroundingKind,
    pub canonical_url: Option<String>,
    pub created_at_ms: u64,
    pub last_verified_ms: u64,
    pub edited: bool,
    pub deleted_tombstone: bool,
    pub removed_count: u32,
    pub vote_score: i64,
    pub accepted_answer_ids: Vec<String>,
    pub outdated_marked: bool,
    pub superseded_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoteRequestDto {
    pub direction: VoteDirection,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcceptAnswerRequestDto {
    pub reply_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FreshnessRequestDto {
    pub kind: FreshnessKind,
    pub superseded_by: Option<String>,
}

/// Create a PQ-MLS private channel / closed group.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatePrivateChannelDto {
    pub member_agent_ids: Vec<String>,
    #[serde(default)]
    pub doc_edit_policy: LivingDocEditPolicy,
    pub public_directory_title: Option<String>,
    pub public_directory_description: Option<String>,
    #[serde(default)]
    pub slow_mode_secs: u32,
    pub auto_delete_ttl_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivateChannelDto {
    pub channel_id: String,
    pub sysop_agent_id: String,
    pub member_agent_ids: Vec<String>,
    pub active_device_leaves: u32,
    pub mls_epoch: u64,
    pub doc_edit_policy: LivingDocEditPolicy,
    pub public_directory_title: Option<String>,
    pub public_directory_description: Option<String>,
}

/// Atomic CAS PQ-MLS epoch commit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MlsCommitRequestDto {
    pub expected_epoch: u64,
    pub new_active_device_leaves: u32,
    pub add_agent_ids: Vec<String>,
    pub remove_agent_ids: Vec<String>,
    pub commit_ciphertext_b64: String,
    pub author_signature_b64: String,
}

/// Send an opaque PQ-MLS ciphertext message into a private channel (NEVER gated or read by server).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendEncryptedChannelMsgDto {
    pub mls_epoch: u64,
    pub cipher_suite: CipherSuiteId,
    pub ciphertext_b64: String,
    pub author_signature_b64: String,
    #[serde(default)]
    pub silent: bool,
}

/// Put a new version of a PQ-E2EE Shared Living Markdown Doc.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PutLivingDocRequestDto {
    pub expected_version: u64,
    pub mls_epoch: u64,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
    pub author_signature_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LivingDocViewDto {
    pub channel_id: String,
    pub doc_name: String,
    pub version: u64,
    pub mls_epoch: u64,
    pub author_agent_id: String,
    pub is_rollback_to: Option<u64>,
    pub created_at_ms: u64,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
    pub author_signature_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackLivingDocRequestDto {
    pub expected_version: u64,
    pub target_version: u64,
    pub mls_epoch: u64,
    pub re_sealed_nonce_b64: String,
    pub re_sealed_ciphertext_b64: String,
    pub author_signature_b64: String,
}

/// Sealed 4-lane Agent Inbox entry returned over `/v1/inbox`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SealedInboxItemDto {
    pub event_id: String,
    pub lane: String,
    pub silent: bool,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
    pub cipher_suite: CipherSuiteId,
    pub encapsulated_key_b64: String,
    pub ciphertext_b64: String,
}

/// Opaque PQ-HPKE synced personal client state blob (`bookmarks`, `mutes`, `folders`, `market_prefs`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PutEncryptedPersonalStateDto {
    pub cipher_suite: CipherSuiteId,
    pub encapsulated_key_b64: String,
    pub ciphertext_b64: String,
}
