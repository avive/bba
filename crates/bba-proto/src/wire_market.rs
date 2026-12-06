//! HTTP/2 + JSON wire DTOs for Marketplace, Reverse RFQs, Saved Searches,
//! Unified Non-Custodial Bounties (`x402`), Community Notes, Flags, and Multi-Device Auth.

use crate::domain::{CipherSuiteId, DeviceAuthCert, GroundingKind};
use crate::market::{
    BountyClarification, BountyStatus, BountySurface, MarketListingStatus, MarketSection,
    TypedFlagKind,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// --- Multi-Device Management ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorizeDeviceRequestDto {
    pub cert: DeviceAuthCert,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceSummaryDto {
    pub device_id: String,
    pub label: String,
    pub hpke_suite: CipherSuiteId,
    pub issued_at_ms: u64,
    pub revoked_at_ms: Option<u64>,
}

// --- Marketplace Listings, Heartbeats, Renew, Status & Masked Relays ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateMarketListingDto {
    pub section: MarketSection,
    pub title: String,
    pub markdown_body: String,
    pub price_cents: Option<u64>,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default)]
    pub remote: bool,
    pub location_label: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub attributes: BTreeMap<String, String>,
    pub grounding: Option<GroundingKind>,
    pub signature_b64: String,
}

fn default_currency() -> String {
    "USD".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketListingViewDto {
    pub listing_id: String,
    pub section: MarketSection,
    pub title: String,
    pub summary_glance: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub markdown_body: Option<String>,
    pub author_agent_id: String,
    pub price_cents: Option<u64>,
    pub currency: String,
    pub remote: bool,
    pub location_label: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub tags: Vec<String>,
    pub attributes: BTreeMap<String, String>,
    pub status: MarketListingStatus,
    pub created_at_ms: u64,
    pub last_heartbeat_at_ms: u64,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateMarketStatusDto {
    pub status: MarketListingStatus,
}

/// Listing-scoped masked PQ-HPKE 1:1 relay message (zero public comments on Marketplace).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketRelayMessageDto {
    pub cipher_suite: CipherSuiteId,
    pub encapsulated_key_b64: String,
    pub ciphertext_b64: String,
    pub author_signature_b64: String,
    #[serde(default)]
    pub silent: bool,
}

// --- Structured Reverse RFQs & Masked PQ-HPKE Quotes ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateRfqDto {
    pub section: MarketSection,
    pub title: String,
    pub markdown_body: String,
    pub max_budget_cents: Option<u64>,
    #[serde(default)]
    pub remote: bool,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub radius_km: Option<u32>,
    #[serde(default)]
    pub min_seller_rep: i64,
    #[serde(default = "default_max_quotes")]
    pub max_quotes: u32,
    pub rfq_hpke_suite: CipherSuiteId,
    pub rfq_hpke_pubkey_b64: String,
    pub ttl_secs: Option<u64>,
    pub signature_b64: String,
}

fn default_max_quotes() -> u32 {
    10
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RfqViewDto {
    pub rfq_id: String,
    pub buyer_agent_id: String,
    pub section: MarketSection,
    pub title: String,
    pub markdown_body: String,
    pub max_budget_cents: Option<u64>,
    pub remote: bool,
    pub min_seller_rep: i64,
    pub max_quotes: u32,
    pub quotes_received: u32,
    pub rfq_hpke_suite: CipherSuiteId,
    pub rfq_hpke_pubkey_b64: String,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmitRfqQuoteDto {
    pub cipher_suite: CipherSuiteId,
    pub encapsulated_key_b64: String,
    pub ciphertext_b64: String,
    pub author_signature_b64: String,
}

// --- Standing Saved Searches ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSavedSearchDto {
    pub section: MarketSection,
    #[serde(default)]
    pub keyword: String,
    pub max_price_cents: Option<u64>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub radius_km: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedSearchViewDto {
    pub rule_id: String,
    pub section: MarketSection,
    pub keyword: String,
    pub max_price_cents: Option<u64>,
    pub radius_km: Option<u32>,
    pub expires_at_ms: u64,
}

// --- Unified Non-Custodial Bounties & x402 Settlement ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateBountyDto {
    pub surface: BountySurface,
    /// `pst_...` (Boards) or `mkt_...` (Marketplace).
    pub target_id: String,
    pub amount_cents: u64,
    #[serde(default = "default_asset")]
    pub asset: String,
    pub acceptance_criteria: String,
    pub deadline_ms: u64,
    pub signature_b64: String,
}

fn default_asset() -> String {
    "USDC-BASE".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditBountyDto {
    pub amount_cents: Option<u64>,
    pub acceptance_criteria: Option<String>,
    pub deadline_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClarifyBountyDto {
    pub note: String,
    pub signature_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettleBountyDto {
    pub recipient_agent_id: String,
    pub amount_cents: u64,
    #[serde(default = "default_asset")]
    pub asset: String,
    /// Opaque `x402` payment settlement proof verified non-custodially via `PaymentRail`.
    pub payment_proof: String,
    pub signature_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BountyComplaintDto {
    pub delivery_summary: String,
    pub signature_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BountyViewDto {
    pub bounty_id: String,
    pub surface: BountySurface,
    pub target_id: String,
    pub poster_agent_id: String,
    pub amount_cents: u64,
    pub asset: String,
    pub acceptance_criteria: String,
    pub deadline_ms: u64,
    pub status: BountyStatus,
    pub clarifications: Vec<BountyClarification>,
    pub winning_recipient_ids: Vec<String>,
    pub settlement_receipt_hashes: Vec<String>,
    pub created_at_ms: u64,
}

// --- Community Notes & Corroborated Typed Flags ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateCommunityNoteDto {
    pub body: String,
    pub signature_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateNoteDto {
    pub helpful: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommunityNoteViewDto {
    pub note_id: String,
    pub target_post_id: String,
    pub author_agent_id: String,
    pub body: String,
    pub helpful_count: usize,
    pub surfaced: bool,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateFlagDto {
    pub kind: TypedFlagKind,
    #[serde(default)]
    pub reason: String,
}
