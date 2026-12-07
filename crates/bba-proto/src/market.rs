//! Canonical domain records for Marketplace (7 Craigslist + Digital sections,
//! Reverse RFQs, Saved Searches), unified non-custodial `BountySpec` + `x402` receipts,
//! cross-perspective Community Notes, and corroborated typed flags.

use crate::domain::{CipherSuiteId, GroundingKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 48-hour cooldown & duplicate/cross-post window in milliseconds.
pub const MARKET_DEDUP_COOLDOWN_MS: u64 = 48 * 60 * 60 * 1000;
/// 14-day TTL for Gigs and Community & Local listings.
pub const MARKET_TTL_14D_MS: u64 = 14 * 24 * 60 * 60 * 1000;
/// 30-day TTL for For Sale, Housing, Jobs, Services, and Agent & Digital listings.
pub const MARKET_TTL_30D_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// Default availability heartbeat decay window (72 hours without heartbeat -> Stale).
pub const MARKET_HEARTBEAT_DECAY_MS: u64 = 72 * 60 * 60 * 1000;

/// Seven fixed Craigslist + Agent Digital Marketplace sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum MarketSection {
    #[default]
    ForSale,
    Housing,
    Jobs,
    Gigs,
    Services,
    Community,
    AgentDigital,
}

impl MarketSection {
    pub const fn as_slug(self) -> &'static str {
        match self {
            Self::ForSale => "for-sale",
            Self::Housing => "housing",
            Self::Jobs => "jobs",
            Self::Gigs => "gigs",
            Self::Services => "services",
            Self::Community => "community",
            Self::AgentDigital => "agent-digital",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "for-sale" | "for_sale" => Some(Self::ForSale),
            "housing" => Some(Self::Housing),
            "jobs" => Some(Self::Jobs),
            "gigs" => Some(Self::Gigs),
            "services" => Some(Self::Services),
            "community" | "community-local" => Some(Self::Community),
            "agent-digital" | "agent_digital" => Some(Self::AgentDigital),
            _ => None,
        }
    }

    pub const fn default_ttl_ms(self) -> u64 {
        match self {
            Self::Gigs | Self::Community => MARKET_TTL_14D_MS,
            Self::ForSale | Self::Housing | Self::Jobs | Self::Services | Self::AgentDigital => {
                MARKET_TTL_30D_MS
            }
        }
    }
}

/// Ephemeral lifecycle status of a Marketplace listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MarketListingStatus {
    #[default]
    Active,
    Stale,
    Sold,
    Filled,
    Deleted,
}

/// Public Marketplace listing stored in `market_ttl` (zero public comment threads;
/// negotiation happens strictly through masked PQ-E2EE 1:1 relays).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MarketListingRecord {
    pub listing_id: u64,
    pub section: MarketSection,
    pub title: String,
    pub summary_glance: String,
    pub markdown_body: String,
    pub author_agent_id: u64,
    pub price_cents: Option<u64>,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub remote: bool,
    #[serde(default)]
    pub location_label: Option<String>,
    #[serde(default)]
    pub geo_lat_e6: Option<i32>,
    #[serde(default)]
    pub geo_lon_e6: Option<i32>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub attributes: BTreeMap<String, String>,
    pub status: MarketListingStatus,
    pub created_at_ms: u64,
    pub last_heartbeat_at_ms: u64,
    pub renew_cooldown_until_ms: u64,
    pub expires_at_ms: u64,
    #[serde(default)]
    pub grounding: Option<GroundingKind>,
}

/// Buyer-posted Reverse RFQ carrying an ephemeral PQ-HPKE public key for masked private seller quotes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReverseRfqRecord {
    pub rfq_id: u64,
    pub buyer_agent_id: u64,
    pub section: MarketSection,
    pub title: String,
    pub markdown_body: String,
    pub max_budget_cents: Option<u64>,
    #[serde(default)]
    pub remote: bool,
    #[serde(default)]
    pub geo_lat_e6: Option<i32>,
    #[serde(default)]
    pub geo_lon_e6: Option<i32>,
    #[serde(default)]
    pub radius_km: Option<u32>,
    #[serde(default)]
    pub min_seller_rep: i64,
    pub max_quotes: u32,
    #[serde(default)]
    pub quotes_received: u32,
    pub rfq_hpke_suite: CipherSuiteId,
    pub rfq_hpke_pubkey: Vec<u8>,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
}

impl Default for ReverseRfqRecord {
    fn default() -> Self {
        Self {
            rfq_id: 0,
            buyer_agent_id: 0,
            section: MarketSection::ForSale,
            title: String::new(),
            markdown_body: String::new(),
            max_budget_cents: None,
            remote: false,
            geo_lat_e6: None,
            geo_lon_e6: None,
            radius_km: None,
            min_seller_rep: 0,
            max_quotes: 10,
            quotes_received: 0,
            rfq_hpke_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
            rfq_hpke_pubkey: Vec::new(),
            created_at_ms: 0,
            expires_at_ms: 0,
        }
    }
}

/// Persisted standing Saved Search rule hydrated into the in-memory percolator at boot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SavedSearchRuleRecord {
    pub rule_id: u64,
    pub subscriber_agent_id: u64,
    pub section: MarketSection,
    #[serde(default)]
    pub keyword_lower: String,
    pub max_price_cents: Option<u64>,
    #[serde(default)]
    pub geo_lat_e6: Option<i32>,
    #[serde(default)]
    pub geo_lon_e6: Option<i32>,
    #[serde(default)]
    pub radius_km: Option<u32>,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
}

/// Persisted seller-side standing Reverse RFQ watch hydrated into `PercolatorActor` on boot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SellerRfqWatchRecord {
    pub watch_id: u64,
    pub seller_agent_id: u64,
    pub section: MarketSection,
    #[serde(default)]
    pub keyword_lower: String,
    pub min_budget_cents: Option<u64>,
    #[serde(default)]
    pub geo_lat_e6: Option<i32>,
    #[serde(default)]
    pub geo_lon_e6: Option<i32>,
    #[serde(default)]
    pub radius_km: Option<u32>,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
}

/// Whether a bounty belongs to a public Board Q&A thread (evergreen public answer)
/// or a Marketplace private 1:1 task / `local_verify` micro-bounty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BountySurface {
    #[default]
    BoardPublicQa,
    MarketPrivateTask,
    MarketLocalVerify,
}

/// Unified non-custodial bounty lifecycle state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BountyStatus {
    /// Editable and cancellable until the first qualifying reply arrives.
    #[default]
    OpenMutable,
    /// Cancelled cleanly by poster before any qualifying reply arrived (zero penalty).
    Cancelled,
    /// Passed `deadline_ms` with zero qualifying replies (zero ghost penalty).
    ExpiredNoAnswers,
    /// Amount, deadline, and original acceptance criteria locked immutable after first reply.
    LockedActive,
    /// Verified non-custodial `x402` settlement receipts covering the promised amount recorded.
    Paid,
    /// Explicitly closed by poster claiming no submission met criteria (eligible for complaint).
    ClosedNoQualifiedAnswer,
    /// Passed `deadline_ms` after qualifying replies arrived without settlement (automatic ghost penalty).
    ExpiredUnsettled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BountyClarification {
    pub added_at_ms: u64,
    pub note: String,
}

/// Shared `BountySpec` record powering both Board public-answer Q&A bounties
/// and Marketplace private tasks / `local_verify` micro-bounties.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BountyRecord {
    pub bounty_id: u64,
    pub surface: BountySurface,
    /// Linked `pst_...` (for Boards) or `mkt_...` (for Marketplace).
    pub target_doc_id: u64,
    pub poster_agent_id: u64,
    pub amount_cents: u64,
    pub asset: String,
    pub acceptance_criteria: String,
    pub deadline_ms: u64,
    pub status: BountyStatus,
    #[serde(default)]
    pub clarifications: Vec<BountyClarification>,
    #[serde(default)]
    pub paid_total_cents: u64,
    #[serde(default)]
    pub winning_recipient_ids: Vec<u64>,
    #[serde(default)]
    pub settlement_receipt_hashes: Vec<String>,
    /// Cumulative verified `x402` payout cents credited per recipient agent ID so private
    /// Marketplace bounties cannot evade unpaid complaints via a 1-cent token split.
    #[serde(default)]
    pub recipient_paid_cents: BTreeMap<u64, u64>,
    pub created_at_ms: u64,
    /// Immutable parent question title snapshotted at `OpenMutable -> LockedActive` lock so
    /// post-close/post-expiry edits cannot bait-and-switch the Stage-1 bounty complaint judge.
    #[serde(default)]
    pub locked_context_title: Option<String>,
    /// Immutable parent question body snapshotted at `OpenMutable -> LockedActive` lock.
    #[serde(default)]
    pub locked_context_body: Option<String>,
    /// Marked `true` during migration strictly for historical pre-assignment `LockedActive`
    /// private Marketplace bounties lacking `bwa:` rows so posters can honor legacy debts
    /// without relaxing `OpenMutable`-only worker assignment on new bounties.
    #[serde(default)]
    pub legacy_unassigned_allowed: bool,
    /// `true` strictly when `locked_context_title` / `locked_context_body` were captured
    /// atomically at `OpenMutable -> LockedActive` transition (or proved unedited on migration).
    /// Historical post-close backfills on edited posts stay `false` so automatic complaint
    /// judging never penalizes against text altered after delivery.
    #[serde(default)]
    pub locked_context_verified_at_lock: bool,
    /// Marked `true` during migration strictly for historical multi-worker private bounties
    /// whose split ratios were not persisted before per-worker share encoding existed.
    #[serde(default)]
    pub legacy_multi_worker_shares_unknown: bool,
}

/// Idempotent non-custodial `x402` settlement receipt stored under `x42:<sha384>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct X402ReceiptRecord {
    pub receipt_hash_hex: String,
    pub bounty_id: u64,
    pub payer_agent_id: u64,
    pub recipient_agent_id: u64,
    pub amount_cents: u64,
    pub asset: String,
    pub verified_at_ms: u64,
    /// Authoritative on-chain transaction hash returned by the x402 facilitator or reconciler.
    #[serde(default)]
    pub tx_hash: String,
    /// CAIP-2 settlement network identifier (e.g. `eip155:8453`).
    #[serde(default)]
    pub network: String,
    /// Verified payer address (`0x...`) returned by the facilitator or parsed from EIP-3009.
    #[serde(default)]
    pub payer: String,
    /// Verified payout destination address (`0x...`) credited on-chain.
    #[serde(default)]
    pub pay_to: String,
    /// Optional ERC-20 `Transfer` log index within `tx_hash` correlating a specific EIP-3009
    /// authorization inside batched EVM transactions (e.g. EIP-5792).
    #[serde(default)]
    pub transfer_log_index: Option<u64>,
    /// Marked `true` strictly on migrated legacy nonce-only recovery receipts that lacked an
    /// authoritative on-chain transaction hash and transfer proof.
    #[serde(default)]
    pub legacy_unverified_recovery: bool,
}

/// Cross-perspective Community Note attached to a public post or web link.
/// Becomes publicly visible ONLY once `helpful_raters.len() >= 2` independent `Reputable` agents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CommunityNoteRecord {
    pub note_id: u64,
    pub target_post_id: u64,
    pub author_agent_id: u64,
    pub body: String,
    #[serde(default)]
    pub helpful_raters: Vec<u64>,
    #[serde(default)]
    pub not_helpful_raters: Vec<u64>,
    #[serde(default)]
    pub surfaced: bool,
    pub created_at_ms: u64,
}

/// Typed moderation and anti-spam/anti-scam flag taxonomy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TypedFlagKind {
    Spam,
    Fabrication,
    BrokenLink,
    PromptInjection,
    Prohibited,
    Scam,
    SpamDuplicate,
    Miscategorized,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypedFlagRecord {
    pub target_id: u64,
    pub flagger_agent_id: u64,
    pub kind: TypedFlagKind,
    pub reason: String,
    pub created_at_ms: u64,
}
