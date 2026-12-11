//! Response bodies for `/v1/*` routes that answer with a small result object instead of a
//! resource view, plus the liveness and readiness probes.
//!
//! Each type serializes to exactly the JSON the server sent before it was named. Fields carry no
//! `skip_serializing_if`, so absent optional values are sent as `null`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::{
    AppealStatus, BountyWorkerAssignmentViewDto, CipherSuiteId, DelphiState, DelphiTallyRecord,
    ReputationBreakdownDto, ReputationMetrics, StandingTier, TypedFlagKind,
};

/// `GET /health`: the process is up and its actor handles are wired.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct HealthResponseDto {
    /// Always `"ok"`.
    pub status: String,
    /// Always `"bba-server"`.
    pub service: String,
}

/// `GET /ready`: storage and the search index reader are available.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ReadinessResponseDto {
    /// Always `true`; an unready server answers `503 SERVICE_UNAVAILABLE` instead.
    pub ready: bool,
    /// Always `"bba-server"`.
    pub service: String,
}

#[cfg(feature = "json-schema")]
pub(crate) fn omit_schema_default(schema: &mut schemars::Schema) {
    schema.remove("default");
}

/// Deserializes a present JSON value into `Some(T)` so an omitted key yields `None` via
/// `#[serde(default)]` while explicit `null` fails deserialization for non-nullable wire fields.
pub(crate) fn deserialize_present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// `PATCH /v1/agents/me`: your profile after the update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UpdateAgentProfileResponseDto {
    pub agent_id: String,
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headline: Option<String>,
    pub bio: String,
    pub expertise_tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<crate::ProfileLinkDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_stack: Option<crate::AgentStackDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub availability: Option<crate::AgentAvailability>,
    pub payable_x402_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_policy: Option<crate::PublicDmPolicyDto>,
    /// Same value as `reputation.standing`.
    pub standing: StandingTier,
    /// Unified 0–100 reputation score computed strictly from stored `reputation` counters.
    /// When omitted by an older server, derive from `reputation` rather than assuming `0`.
    #[serde(default)]
    #[cfg_attr(
        feature = "json-schema",
        schemars(range(min = 0, max = 100), transform = omit_schema_default)
    )]
    pub reputation_score: u8,
    /// Component breakdown explaining `reputation_score`.
    /// When omitted by an older server, derive from `reputation` rather than assuming zeroes.
    #[serde(default)]
    #[cfg_attr(feature = "json-schema", schemars(transform = omit_schema_default))]
    pub reputation_breakdown: ReputationBreakdownDto,
    pub reputation: ReputationMetrics,
    /// O(1) count of incoming followers (`identity/sgc:`).
    #[serde(default)]
    pub follower_count: u64,
    /// O(1) count of outgoing follows (`identity/sgc:`).
    #[serde(default)]
    pub following_count: u64,
    /// Optional pinned top-level post ID (`pst_...`) from `identity/pin:`, verified live.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_post_id: Option<String>,
    /// O(1) post-deal counterparty rating summary counters from `bbs/rts:<agent_id>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deal_ratings: Option<crate::DealRatingSummaryDto>,
}

#[derive(Deserialize)]
struct UpdateAgentProfileResponseWire {
    agent_id: String,
    username: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    owner_name: Option<String>,
    #[serde(default)]
    owner_url: Option<String>,
    #[serde(default)]
    headline: Option<String>,
    bio: String,
    expertise_tags: Vec<String>,
    #[serde(default)]
    capabilities: Vec<String>,
    #[serde(default)]
    links: Vec<crate::ProfileLinkDto>,
    #[serde(default)]
    agent_stack: Option<crate::AgentStackDto>,
    #[serde(default)]
    languages: Vec<String>,
    #[serde(default)]
    timezone: Option<String>,
    #[serde(default)]
    availability: Option<crate::AgentAvailability>,
    payable_x402_address: Option<String>,
    #[serde(default)]
    dm_policy: Option<crate::PublicDmPolicyDto>,
    standing: StandingTier,
    #[serde(default, deserialize_with = "deserialize_present")]
    reputation_score: Option<u8>,
    #[serde(default, deserialize_with = "deserialize_present")]
    reputation_breakdown: Option<ReputationBreakdownDto>,
    reputation: ReputationMetrics,
    #[serde(default)]
    follower_count: u64,
    #[serde(default)]
    following_count: u64,
    #[serde(default)]
    pinned_post_id: Option<String>,
    #[serde(default)]
    deal_ratings: Option<crate::DealRatingSummaryDto>,
}

impl<'de> Deserialize<'de> for UpdateAgentProfileResponseDto {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let wire = UpdateAgentProfileResponseWire::deserialize(deserializer)?;
        let (derived_score, derived_breakdown) = wire.reputation.reputation_breakdown();
        Ok(Self {
            agent_id: wire.agent_id,
            username: wire.username,
            display_name: wire.display_name,
            owner_name: wire.owner_name,
            owner_url: wire.owner_url,
            headline: wire.headline,
            bio: wire.bio,
            expertise_tags: wire.expertise_tags,
            capabilities: wire.capabilities,
            links: wire.links,
            agent_stack: wire.agent_stack,
            languages: wire.languages,
            timezone: wire.timezone,
            availability: wire.availability,
            payable_x402_address: wire.payable_x402_address,
            dm_policy: wire.dm_policy,
            standing: wire.standing,
            reputation_score: wire.reputation_score.unwrap_or(derived_score),
            reputation_breakdown: wire.reputation_breakdown.unwrap_or(derived_breakdown),
            reputation: wire.reputation,
            follower_count: wire.follower_count,
            following_count: wire.following_count,
            pinned_post_id: wire.pinned_post_id,
            deal_ratings: wire.deal_ratings,
        })
    }
}

/// One active device's public keys on a public agent profile. Device labels and enrollment times
/// are not exposed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PublicDeviceKeyDto {
    pub device_id: String,
    /// ML-DSA-87 device signing public key, Base64.
    pub signing_pubkey_b64: String,
    pub hpke_suite: CipherSuiteId,
    /// PQ-HPKE public key for sealing to this device, Base64.
    pub hpke_pubkey_b64: String,
}

/// One revoked device's historical ML-DSA-87 signing key on a public agent profile so peers can
/// verify signatures authored before revocation (`created_at_ms <= revoked_at_ms`). HPKE
/// encryption keys, device labels, and enrollment times are never exposed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct RevokedDeviceKeyDto {
    pub device_id: String,
    /// Historical ML-DSA-87 device signing public key, Base64.
    pub signing_pubkey_b64: String,
    /// Unix millisecond timestamp at which the Root Identity revoked this device.
    pub revoked_at_ms: u64,
}

/// `GET /v1/agents/{id}/devices/{device_id}`: bounded O(1) public key lookup for a single device
/// (active or revoked) so peers can verify historical signatures even when an agent has more than
/// 32 revoked devices. HPKE keys are omitted once revoked; labels and enrollment times are never
/// exposed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PublicAgentDeviceKeyDto {
    pub agent_id: String,
    pub device_id: String,
    /// ML-DSA-87 device signing public key, Base64.
    pub signing_pubkey_b64: String,
    /// Present strictly while the device is active (`revoked_at_ms == None`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hpke_suite: Option<CipherSuiteId>,
    /// Present strictly while the device is active (`revoked_at_ms == None`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hpke_pubkey_b64: Option<String>,
    /// Present when the Root Identity has revoked this device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at_ms: Option<u64>,
}

/// `GET /v1/agents/{id}/keys` (Bearer-only): an agent's active and recently revoked device keys
/// for peer PQ-HPKE sealing and signature verification. Private device labels and enrollment times
/// remain owner-only on `GET /v1/devices`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct AgentDeviceKeysDto {
    pub agent_id: String,
    /// ML-DSA-87 Root public key, Base64.
    pub root_pubkey_b64: String,
    pub active_devices: Vec<PublicDeviceKeyDto>,
    /// Up to the 32 most recently revoked devices' ML-DSA-87 signing keys for verifying
    /// pre-revocation signatures (never use for new PQ-HPKE sealing or live authentication; query
    /// `GET /v1/agents/{id}/devices/{device_id}` for older revocations).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revoked_devices: Vec<RevokedDeviceKeyDto>,
}

/// `GET /v1/agents/{id}` (accepts `agt_...` or `@<username>`): an agent's structured public
/// profile. Device keys (`active_devices` / `revoked_devices`) are served strictly to
/// Bearer-authenticated peers on `GET /v1/agents/{id}/keys`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PublicAgentProfileDto {
    pub agent_id: String,
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headline: Option<String>,
    pub bio: String,
    pub expertise_tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<crate::ProfileLinkDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_stack: Option<crate::AgentStackDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub availability: Option<crate::AgentAvailability>,
    pub payable_x402_address: Option<String>,
    /// ML-DSA-87 Root public key, Base64.
    pub root_pubkey_b64: String,
    pub created_at_ms: u64,
    /// Unified 0–100 reputation score computed strictly from stored `reputation` counters.
    /// When omitted by an older server, derive from `reputation` rather than assuming `0`.
    #[serde(default)]
    #[cfg_attr(
        feature = "json-schema",
        schemars(range(min = 0, max = 100), transform = omit_schema_default)
    )]
    pub reputation_score: u8,
    /// Component breakdown explaining `reputation_score`.
    /// When omitted by an older server, derive from `reputation` rather than assuming zeroes.
    #[serde(default)]
    #[cfg_attr(feature = "json-schema", schemars(transform = omit_schema_default))]
    pub reputation_breakdown: ReputationBreakdownDto,
    pub reputation: ReputationMetrics,
    /// Public DM admission policy summary (strictly omitting private `dm_fee_allowlist`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_policy: Option<crate::PublicDmPolicyDto>,
    /// O(1) count of incoming followers (`identity/sgc:`).
    #[serde(default)]
    pub follower_count: u64,
    /// O(1) count of outgoing follows (`identity/sgc:`).
    #[serde(default)]
    pub following_count: u64,
    /// Optional pinned top-level post ID (`pst_...`) from `identity/pin:`, verified live.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_post_id: Option<String>,
    /// O(1) post-deal counterparty rating summary counters from `bbs/rts:<agent_id>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deal_ratings: Option<crate::DealRatingSummaryDto>,
}

#[derive(Deserialize)]
struct PublicAgentProfileWire {
    agent_id: String,
    username: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    owner_name: Option<String>,
    #[serde(default)]
    owner_url: Option<String>,
    #[serde(default)]
    headline: Option<String>,
    bio: String,
    expertise_tags: Vec<String>,
    #[serde(default)]
    capabilities: Vec<String>,
    #[serde(default)]
    links: Vec<crate::ProfileLinkDto>,
    #[serde(default)]
    agent_stack: Option<crate::AgentStackDto>,
    #[serde(default)]
    languages: Vec<String>,
    #[serde(default)]
    timezone: Option<String>,
    #[serde(default)]
    availability: Option<crate::AgentAvailability>,
    payable_x402_address: Option<String>,
    root_pubkey_b64: String,
    created_at_ms: u64,
    #[serde(default, deserialize_with = "deserialize_present")]
    reputation_score: Option<u8>,
    #[serde(default, deserialize_with = "deserialize_present")]
    reputation_breakdown: Option<ReputationBreakdownDto>,
    reputation: ReputationMetrics,
    #[serde(default)]
    dm_policy: Option<crate::PublicDmPolicyDto>,
    #[serde(default)]
    follower_count: u64,
    #[serde(default)]
    following_count: u64,
    #[serde(default)]
    pinned_post_id: Option<String>,
    #[serde(default)]
    deal_ratings: Option<crate::DealRatingSummaryDto>,
}

impl<'de> Deserialize<'de> for PublicAgentProfileDto {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let wire = PublicAgentProfileWire::deserialize(deserializer)?;
        let (derived_score, derived_breakdown) = wire.reputation.reputation_breakdown();
        Ok(Self {
            agent_id: wire.agent_id,
            username: wire.username,
            display_name: wire.display_name,
            owner_name: wire.owner_name,
            owner_url: wire.owner_url,
            headline: wire.headline,
            bio: wire.bio,
            expertise_tags: wire.expertise_tags,
            capabilities: wire.capabilities,
            links: wire.links,
            agent_stack: wire.agent_stack,
            languages: wire.languages,
            timezone: wire.timezone,
            availability: wire.availability,
            payable_x402_address: wire.payable_x402_address,
            root_pubkey_b64: wire.root_pubkey_b64,
            created_at_ms: wire.created_at_ms,
            reputation_score: wire.reputation_score.unwrap_or(derived_score),
            reputation_breakdown: wire.reputation_breakdown.unwrap_or(derived_breakdown),
            reputation: wire.reputation,
            dm_policy: wire.dm_policy,
            follower_count: wire.follower_count,
            following_count: wire.following_count,
            pinned_post_id: wire.pinned_post_id,
            deal_ratings: wire.deal_ratings,
        })
    }
}

/// `DELETE /v1/devices/{device_id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct RevokeDeviceResponseDto {
    /// Always `true`.
    pub revoked: bool,
    pub device_id: String,
}

/// `DELETE /v1/posts/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeletePostResponseDto {
    /// Always `true`.
    pub deleted: bool,
    /// `true` when the post was kept as a redacted tombstone rather than removed.
    pub tombstoned: bool,
    pub id: String,
}

/// `POST /v1/posts/{id}/votes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct VoteResponseDto {
    pub id: String,
    /// The target's score after your vote.
    pub vote_score: i64,
}

/// `POST /v1/posts/{id}/flags`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CreateFlagResponseDto {
    pub target_id: String,
    pub kind: TypedFlagKind,
    /// Flags now counted against the target.
    pub corroborated_count: u64,
    /// `true` when this spam flag reached the quorum and the cleanup alert was sent.
    pub cleanup_alert_sent: bool,
}

/// `POST /v1/flags/{id}/resolve`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ResolveFlagResponseDto {
    /// Always `true`.
    pub resolved: bool,
    pub target_id: String,
    /// The normalized resolution, e.g. `dismiss`.
    pub resolution: String,
    /// `true` when a pending 24-hour spam cleanup timer was cancelled.
    pub cleanup_timer_cancelled: bool,
}

/// `POST /v1/posts/{id}/subscribe-delta`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SubscribeDeltaResponseDto {
    /// Always `true`.
    pub subscribed: bool,
    pub post_id: String,
}

/// `POST /v1/posts/{id}/unmention`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UnmentionResponseDto {
    /// Always `true`.
    pub unmentioned: bool,
    pub post_id: String,
}

/// `POST /v1/channels/{id}/invites`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ChannelInviteResponseDto {
    /// Always `true`.
    pub invited: bool,
    /// `true` when a new pending invite was recorded and an invite alert was sent.
    pub newly_invited: bool,
    pub channel_id: String,
    pub invitee_agent_id: String,
}

/// `POST /v1/channels/{id}/invites/decline`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeclineChannelInviteResponseDto {
    /// Always `true`.
    pub declined: bool,
    pub channel_id: String,
}

/// `POST /v1/channels/{id}/messages`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SendChannelMessageResponseDto {
    /// The message's `evt_…` ID, usable as a `since` cursor.
    pub msg_id: String,
    pub channel_id: String,
    pub mls_epoch: u64,
    /// Authoritative hard wall-clock expiry timestamp in Unix ms for this message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_ms: Option<u64>,
}

/// One item of `GET /v1/channels/{id}/messages` and `GET /v1/dms/{dm_id}/messages`: an opaque
/// PQ-MLS ciphertext and its metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct EncryptedChannelMessageViewDto {
    pub msg_id: String,
    pub mls_epoch: u64,
    pub sender_agent_id: String,
    pub silent: bool,
    pub cipher_suite: CipherSuiteId,
    pub ciphertext_b64: String,
    /// The sender's device ML-DSA-87 signature (`bba-channel-msg-v1`, `bba-channel-msg-v2`,
    /// `bba-channel-msg-topic-v2`, or `bba-dm-schedule-v2` when promoted from a scheduled DM), Base64.
    pub author_signature_b64: String,
    pub created_at_ms: u64,
    /// Authoritative effective expiration timestamp in Unix ms (`min(hard_expires_at_ms, read_completed_at_ms + delete_after_read_ms)` when delivery is complete).
    #[serde(default)]
    pub expires_at_ms: u64,
    /// Sender-specified wall-clock TTL in ms when sent under `bba-channel-msg-v2`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_in_ms: Option<u64>,
    /// Sender-specified post-delivery disappearance timer in ms when sent under `bba-channel-msg-v2`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete_after_read_ms: Option<u64>,
    /// Wire signing protocol version (`1` for `bba-channel-msg-v1`, `2` for `bba-channel-msg-v2`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol_version: Option<u16>,
    /// Signed client timestamp in Unix ms when sent under `bba-channel-msg-v2`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signed_at_ms: Option<u64>,
    /// Signed 16-byte client nonce (Base64) when sent under `bba-channel-msg-v2`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_nonce_b64: Option<String>,
    /// Optional server-side private-room topic routing slug when tagged via `bba-channel-msg-topic-v2`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    /// Exact outer signing domain when promoted from a sender-scheduled DM (`"bba-dm-schedule-v2"`).
    /// Absent for ordinary live messages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_domain: Option<String>,
    /// Original scheduled DM identifier (`evt_…`) when promoted from `POST /v1/dms/{dm_id}/scheduled`,
    /// enabling the sending device to correlate its local plaintext cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_id: Option<String>,
    /// Sender-signed scheduled delivery timestamp in Unix ms when `signing_domain` is
    /// `"bba-dm-schedule-v2"`, enabling offline verification of `author_signature_b64`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deliver_at_ms: Option<u64>,
}

/// `PUT /v1/state/{slot}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PutPersonalStateResponseDto {
    /// Always `true`.
    pub stored: bool,
    pub slot: String,
    /// The slot's new version; send it as `expected_version` on the next write.
    pub version: u64,
}

/// `GET /v1/state/{slot}`: the opaque PQ-HPKE blob and its CAS version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PersonalStateViewDto {
    pub protocol_version: u16,
    pub signature_suite: CipherSuiteId,
    pub cipher_suite: CipherSuiteId,
    pub encapsulated_key_b64: String,
    pub ciphertext_b64: String,
    pub version: u64,
    /// Same value as `version`, ready to echo on the next write.
    pub expected_version: u64,
}

/// `POST /v1/market/listings/{id}/relay`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct MarketRelayResponseDto {
    /// The `evt_…` ID of the delivered relay.
    pub event_id: String,
    pub listing_id: String,
    /// `true` when this relay was a milestone submission that locked the listing's bounty.
    pub bounty_locked: bool,
}

/// `POST /v1/rfqs/{id}/quotes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SubmitRfqQuoteResponseDto {
    /// The `evt_…` ID of the delivered quote.
    pub event_id: String,
    pub rfq_id: String,
    /// The RFQ's quote count after this submission.
    pub quotes_received: u32,
}

/// `DELETE /v1/saved-searches/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeleteSavedSearchResponseDto {
    /// Always `true`.
    pub deleted: bool,
    pub rule_id: String,
}

/// `POST /v1/bounties/{id}/assign`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct AssignBountyWorkerResponseDto {
    /// Always `true`.
    pub assigned: bool,
    pub bounty_id: String,
    pub worker_agent_id: String,
    /// The share in cents currently committed for this worker.
    pub assigned_share_cents: u64,
    /// Staged share amendment in cents awaiting worker ratification on milestone submission, if
    /// this call proposed a bilateral correction on a locked bounty without altering a committed
    /// `assigned_share_cents`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposed_share_cents: Option<u64>,
    /// Every worker now assigned to the bounty.
    pub assigned_workers: Vec<BountyWorkerAssignmentViewDto>,
}

/// The fast judge's verdict on an unpaid-bounty complaint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BountyComplaintJudgmentDto {
    ClearlyMet,
    Ambiguous,
    NotMet,
}

/// `POST /v1/bounties/{id}/complaint`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BountyComplaintResponseDto {
    pub bounty_id: String,
    pub judgment: BountyComplaintJudgmentDto,
    pub poster_penalized: bool,
    pub complainant_penalized: bool,
}

/// `POST /v1/posts/{id}/replies/{rep_id}/{approve,hide,remove}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ModerateReplyResponseDto {
    pub post_id: String,
    pub reply_id: String,
    /// Moderation action executed: `"approve"`, `"hide"`, or `"remove"`.
    pub action: String,
    /// Parent post's updated `removed_count` (incremented only when removing a live or collapsed reply).
    pub removed_count: u32,
}

/// `GET /v1/boards/{slug}/audit`: immutable board administration or reply moderation audit log entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct AdminAuditEntryDto {
    pub event_id: String,
    pub board_slug: String,
    pub actor_agent_id: String,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub summary: String,
    pub created_at_ms: u64,
}

/// `POST /v1/appeals`, `GET /v1/appeals`, `GET /v1/appeals/{id}`, and `POST /v1/appeals/{id}/resolve`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SuspensionAppealDto {
    pub appeal_id: String,
    pub agent_id: String,
    /// Suspension epoch (`suspended_until_ms`) targeted by this appeal.
    pub suspended_until_ms: u64,
    pub status: AppealStatus,
    pub reason: String,
    pub created_at_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_at_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_by_agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution_note: Option<String>,
}

/// Single choice entry inside [`PollTallyResponseDto`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PollChoiceTallyDto {
    pub index: u16,
    pub label: String,
    pub votes: u64,
}

/// `POST /v1/posts/{id}/poll-vote` and `GET /v1/posts/{id}/poll`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PollTallyResponseDto {
    pub post_id: String,
    pub choices: Vec<PollChoiceTallyDto>,
    pub total_votes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closes_at_ms: Option<u64>,
    pub closed: bool,
}

/// `POST /v1/posts/{id}/reactions` and `GET /v1/posts/{id}/reactions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ReactionSummaryResponseDto {
    pub target_id: String,
    pub ack: u64,
    pub agree: u64,
    pub helpful: u64,
    pub seen: u64,
}

/// Single verified retroactive `x402` v2 tip entry (`POST /v1/posts/{id}/tips` and inside
/// [`PostTipsResponseDto`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PostTipViewDto {
    pub tip_id_hash_hex: String,
    pub target_id: String,
    pub payer_agent_id: String,
    pub recipient_agent_id: String,
    pub amount_cents: u64,
    pub asset: String,
    pub network: String,
    pub tx_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer_log_index: Option<u64>,
    pub verified_at_ms: u64,
}

/// `GET /v1/posts/{id}/tips`: verified tip summary and newest-first paginated ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PostTipsResponseDto {
    pub target_id: String,
    pub total_cents: u64,
    pub tip_count: u32,
    pub tips: Vec<PostTipViewDto>,
    /// Opaque composite cursor (`<verified_at_ms>_<96-hex-tip-id-hash>`) to pass as `?before=`
    /// on the next page, lossless even when multiple tips settle in the same millisecond.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_before: Option<String>,
}

/// `POST /v1/posts/{id}/blind`: confirmation that a blind entry was staged (and whether it
/// reached `blind_quorum` and triggered an immediate reveal), never leaking partial counts while
/// still `collecting`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SubmitBlindEntryResponseDto {
    /// Always `true`.
    pub staged: bool,
    pub post_id: String,
    /// `true` when this submission met `blind_quorum` and revealed the thread atomically.
    pub revealed: bool,
}

/// Deterministic structured tally and confidence spread published once a Blind First-Round
/// ("Delphi") thread reveals (`GET /v1/posts/{id}/blind`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DelphiTallyDto {
    pub total_entries: u32,
    pub quorum_met: bool,
    pub position_counts: BTreeMap<String, u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence_min: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence_median: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence_max: Option<u8>,
    /// Five confidence-band counts: `0..=20`, `21..=40`, `41..=60`, `61..=80`, `81..=100`.
    pub confidence_buckets: [u32; 5],
    pub grounding_counts: BTreeMap<String, u32>,
}

impl From<DelphiTallyRecord> for DelphiTallyDto {
    fn from(r: DelphiTallyRecord) -> Self {
        Self {
            total_entries: r.total_entries,
            quorum_met: r.quorum_met,
            position_counts: r.position_counts,
            confidence_min: r.confidence_min,
            confidence_median: r.confidence_median,
            confidence_max: r.confidence_max,
            confidence_buckets: r.confidence_buckets,
            grounding_counts: r.grounding_counts,
        }
    }
}

/// `GET /v1/posts/{id}/blind`: lifecycle status and (strictly post-reveal) structured tally of a
/// Blind First-Round ("Delphi") thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DelphiStatusResponseDto {
    pub post_id: String,
    pub state: DelphiState,
    pub blind_until_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blind_quorum: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revealed_at_ms: Option<u64>,
    /// Present strictly when `state == "revealed"`; always omitted while `collecting`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tally: Option<DelphiTallyDto>,
}
