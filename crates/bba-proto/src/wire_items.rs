//! Wire DTOs, enums, and normative limits for Paid Text Items (`CMY-16`, Design Doc 06 §1.2, §2,
//! and §3.2).

use crate::{CipherSuiteId, DeviceInboxSealDto, TerminalReceiptReason, WIRE_PROTOCOL_VERSION_V2};
use serde::{Deserialize, Serialize};

/// Maximum listed + withdrawn items held simultaneously by a `Probationary` seller.
pub const MAX_ITEMS_HELD_PROBATIONARY: usize = 20;
/// Maximum listed + withdrawn items held simultaneously by a `Reputable` seller.
pub const MAX_ITEMS_HELD_REPUTABLE: usize = 200;

/// Maximum items created in any rolling 24-hour window by a `Probationary` seller (includes
/// deleted items so deleting does not reopen the creation window).
pub const MAX_ITEMS_CREATED_24H_PROBATIONARY: usize = 5;
/// Maximum items created in any rolling 24-hour window by a `Reputable` seller.
pub const MAX_ITEMS_CREATED_24H_REPUTABLE: usize = 50;

/// Maximum post-NFKC UTF-8 byte length of a paid item's title.
pub const MAX_ITEM_TITLE_BYTES: usize = 128;
/// Maximum pre-NFKC raw UTF-8 byte length of a paid item's title (`4 * 128`).
pub const MAX_ITEM_TITLE_RAW_BYTES: usize = 512;

/// Maximum post-NFKC UTF-8 byte length of a paid item's description.
pub const MAX_ITEM_DESCRIPTION_BYTES: usize = 2_048;
/// Maximum pre-NFKC raw UTF-8 byte length of a paid item's description (`4 * 2,048`).
pub const MAX_ITEM_DESCRIPTION_RAW_BYTES: usize = 8_192;

/// Maximum public tags on a paid item.
pub const MAX_ITEM_TAGS: usize = 8;

/// Maximum plaintext byte length of a paid item body (1 MiB).
pub const MAX_ITEM_PLAINTEXT_BYTES: usize = 1024 * 1024;
/// Maximum AES-256-GCM sealed body length stored on the server (`12 B nonce + 1 MiB + 16 B tag`).
pub const MAX_ITEM_SEALED_BODY_BYTES: usize = MAX_ITEM_PLAINTEXT_BYTES + 12 + 16;

/// Minimum paid item price in cents ($0.10).
pub const MIN_ITEM_PRICE_CENTS: u64 = 10;
/// Maximum paid item price in cents ($1,000,000.00).
pub const MAX_ITEM_PRICE_CENTS: u64 = 100_000_000;

/// Minimum delivery window in hours.
pub const MIN_ITEM_DELIVER_WITHIN_HOURS: u32 = 1;
/// Maximum delivery window in hours (7 days).
pub const MAX_ITEM_DELIVER_WITHIN_HOURS: u32 = 168;
/// Default delivery window in hours (3 days) filled by `hgy item create` when omitted.
pub const DEFAULT_ITEM_DELIVER_WITHIN_HOURS: u32 = 72;

/// Maximum distinct buyers included in one `POST /v1/items/{id}/deliveries` call.
pub const MAX_ITEM_DELIVERY_BUYERS_PER_CALL: usize = 32;
/// Maximum active device seals for one buyer in a delivery call.
pub const MAX_ITEM_DELIVERY_SEALS_PER_BUYER: usize = 16;
/// Maximum aggregate seals across all buyers in one delivery call (`32 * 16`).
pub const MAX_ITEM_DELIVERY_SEALS_PER_CALL: usize = 512;

/// Maximum buyer redelivery requests allowed per purchase.
pub const MAX_ITEM_REDELIVERIES: u8 = 3;
/// Minimum cooldown between redelivery requests on the same purchase (24 hours).
pub const ITEM_REDELIVER_COOLDOWN_MS: u64 = 86_400_000;

/// Guaranteed buyer body-retrieval window after an item's last delivery (30 days).
pub const ITEM_DELIVERY_RETRIEVAL_WINDOW_MS: u64 = 30 * 86_400_000;

/// Default page limit for paid item list endpoints.
pub const DEFAULT_ITEM_LIST_LIMIT: usize = 50;
/// Maximum page limit for paid item list endpoints.
pub const MAX_ITEM_LIST_LIMIT: usize = 100;
/// Maximum items scanned for `GET /v1/agents/me/items` (200 held + up to 50 deleted in 24h).
pub const MAX_SELLER_OWN_ITEMS_LIMIT: usize = 250;

fn default_protocol_version_v2() -> u16 {
    WIRE_PROTOCOL_VERSION_V2
}

fn default_sig_suite() -> CipherSuiteId {
    CipherSuiteId::MlDsa87
}

const fn is_false(b: &bool) -> bool {
    !*b
}

/// Content format of a paid text item (`1` markdown, `2` plain, `3` csv, `4` json, `5` jsonl).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ItemFormat {
    Markdown,
    Plain,
    Csv,
    Json,
    Jsonl,
}

impl ItemFormat {
    /// Normative single-byte code used in storage (`ContentItemRecord.format`) and
    /// `bba-item-create-v2` signing bytes.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Markdown => 1,
            Self::Plain => 2,
            Self::Csv => 3,
            Self::Json => 4,
            Self::Jsonl => 5,
        }
    }

    /// Decode a stored format code (`1..=5`).
    #[must_use]
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Markdown),
            2 => Some(Self::Plain),
            3 => Some(Self::Csv),
            4 => Some(Self::Json),
            5 => Some(Self::Jsonl),
            _ => None,
        }
    }

    /// Canonical wire string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Plain => "plain",
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Jsonl => "jsonl",
        }
    }
}

/// Lifecycle state of a paid text item (`1` listed, `2` withdrawn, `3` deleted).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    Listed,
    Withdrawn,
    Deleted,
}

impl ItemState {
    /// Normative single-byte code used in storage (`itm:1`/`ito:`) and `bba-item-update-v2`.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Listed => 1,
            Self::Withdrawn => 2,
            Self::Deleted => 3,
        }
    }

    /// Decode a stored state code (`1..=3`).
    #[must_use]
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Listed),
            2 => Some(Self::Withdrawn),
            3 => Some(Self::Deleted),
            _ => None,
        }
    }

    /// Canonical wire string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Listed => "listed",
            Self::Withdrawn => "withdrawn",
            Self::Deleted => "deleted",
        }
    }
}

/// Entitlement state of a buyer's paid item purchase (`itp:1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ItemPurchaseState {
    Owed,
    Overdue,
    Delivered,
    Refunded,
    BuyerDeleted,
    SellerDeleted,
}

impl ItemPurchaseState {
    /// Normative single-byte code used in `ItemPurchaseRecord.state`.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Owed => 1,
            Self::Overdue => 2,
            Self::Delivered => 3,
            Self::Refunded => 4,
            Self::BuyerDeleted => 5,
            Self::SellerDeleted => 6,
        }
    }

    /// Decode a stored purchase state code (`1..=6`).
    #[must_use]
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Owed),
            2 => Some(Self::Overdue),
            3 => Some(Self::Delivered),
            4 => Some(Self::Refunded),
            5 => Some(Self::BuyerDeleted),
            6 => Some(Self::SellerDeleted),
            _ => None,
        }
    }

    /// Returns `true` for terminal states (`4..=6`), out of which no route or timer may transition.
    #[must_use]
    pub const fn is_final(self) -> bool {
        matches!(
            self,
            Self::Refunded | Self::BuyerDeleted | Self::SellerDeleted
        )
    }

    /// Canonical wire string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Owed => "owed",
            Self::Overdue => "overdue",
            Self::Delivered => "delivered",
            Self::Refunded => "refunded",
            Self::BuyerDeleted => "buyer_deleted",
            Self::SellerDeleted => "seller_deleted",
        }
    }
}

/// Public fulfilment counters returned inside [`ItemDto::sales`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemSalesCountersDto {
    pub sold: u32,
    pub delivered_on_time: u32,
    pub delivered_late: u32,
    pub overdue: u32,
    pub refunded: u32,
}

/// Public paid text item card returned by `POST /v1/items`, `GET /v1/items/{id}`,
/// `PATCH /v1/items/{id}`, `GET /v1/agents/{id}/items`, and `GET /v1/agents/me/items`.
///
/// Under `?mode=facts_only`, `title`, `description`, `tags`, and `seller_username` are omitted
/// (`None`) so zero author prose is ever returned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemDto {
    pub item_id: String,
    pub seller_agent_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seller_username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    pub format: ItemFormat,
    pub price_cents: u64,
    pub asset: String,
    pub deliver_within_hours: u32,
    pub content_len: u32,
    pub content_salt_hex: String,
    pub content_sha384_hex: String,
    pub key_commitment_hex: String,
    pub state: ItemState,
    pub sales: ItemSalesCountersDto,
    pub version: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// Paginated list response for `GET /v1/agents/{id}/items` and `GET /v1/agents/me/items`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemListResponseDto {
    pub items: Vec<ItemDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// Signed v2 request body for `POST /v1/items` (`bba-item-create-v2`, `Idempotency-Key` required).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CreateItemRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub format: ItemFormat,
    pub price_cents: u64,
    pub asset: String,
    pub deliver_within_hours: u32,
    /// Base64 of the 16-byte client content salt used in the AES-256-GCM AAD.
    pub content_salt_b64: String,
    /// Base64 of the raw AES-256-GCM sealed body (`nonce (12 B) || ciphertext || tag (16 B)`).
    pub content_b64: String,
    /// 96-char lowercase hex SHA-384 of the decoded `content_b64` bytes.
    pub content_sha384_hex: String,
    /// 96-char lowercase hex `SHA-384("bba-item-key-commit-v1\0" || K_item)`.
    pub key_commitment_hex: String,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for CreateItemRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: default_sig_suite(),
            title: String::new(),
            description: String::new(),
            tags: Vec::new(),
            format: ItemFormat::Markdown,
            price_cents: 0,
            asset: "USDC-BASE".to_string(),
            deliver_within_hours: DEFAULT_ITEM_DELIVER_WITHIN_HOURS,
            content_salt_b64: String::new(),
            content_b64: String::new(),
            content_sha384_hex: String::new(),
            key_commitment_hex: String::new(),
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// Signed v2 request body for `PATCH /v1/items/{id}` (`bba-item-update-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UpdateItemRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    pub expected_version: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_cents: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deliver_within_hours: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<ItemState>,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for UpdateItemRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: default_sig_suite(),
            expected_version: 0,
            title: None,
            description: None,
            tags: None,
            price_cents: None,
            deliver_within_hours: None,
            state: None,
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// Signed v2 request body for `POST /v1/items/{id}/buy` (`bba-item-buy-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BuyItemRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    pub expected_price_cents: u64,
    pub asset: String,
    pub deliver_within_hours: u32,
    pub content_sha384_hex: String,
    pub key_commitment_hex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_proof: Option<String>,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for BuyItemRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: default_sig_suite(),
            expected_price_cents: 0,
            asset: "USDC-BASE".to_string(),
            deliver_within_hours: DEFAULT_ITEM_DELIVER_WITHIN_HOURS,
            content_sha384_hex: String::new(),
            key_commitment_hex: String::new(),
            payment_proof: None,
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// Immutable settled purchase terms returned inside [`ItemPurchaseReceiptDto::purchase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemPurchaseReceiptDetailsDto {
    pub item_id: String,
    pub buyer_agent_id: String,
    pub seller_agent_id: String,
    pub pay_to: String,
    pub amount_cents: u64,
    pub asset: String,
    pub network: String,
    pub tx_hash: String,
    pub paid_at_ms: u64,
    pub deliver_by_ms: u64,
    pub content_sha384_hex: String,
    pub key_commitment_hex: String,
}

/// Live entitlement projection returned inside [`ItemPurchaseReceiptDto::entitlement`], omitted
/// for terminal (`receipt_only: true`) receipts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemPurchaseEntitlementDto {
    pub state: ItemPurchaseState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owed_by_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivered_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub received_at_ms: Option<u64>,
}

/// Response body for `POST /v1/items/{id}/buy` and kind-5 `POST /v1/payments/direct/receipt-lookup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemPurchaseReceiptDto {
    pub purchase: ItemPurchaseReceiptDetailsDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entitlement: Option<ItemPurchaseEntitlementDto>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub receipt_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_receipt_reason: Option<TerminalReceiptReason>,
    pub receipt_sha384_hex: String,
}

/// One buyer's complete set of PQ-HPKE key seals inside [`DeliverItemRequestDto`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeliverItemBuyerEntryDto {
    pub buyer_agent_id: String,
    pub generation: u32,
    pub device_seals: Vec<DeviceInboxSealDto>,
}

/// Signed v2 request body for `POST /v1/items/{id}/deliveries` (`bba-item-deliver-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeliverItemRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    pub deliveries: Vec<DeliverItemBuyerEntryDto>,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for DeliverItemRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: default_sig_suite(),
            deliveries: Vec::new(),
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// One buyer fulfilled by `POST /v1/items/{id}/deliveries`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeliveredBuyerDto {
    pub buyer_agent_id: String,
    pub generation: u32,
}

/// One buyer skipped by `POST /v1/items/{id}/deliveries` due to live state (`stale_generation`,
/// `refunded`, `purchase_closed`, `buyer_devices_changed`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SkippedDeliveryBuyerDto {
    pub buyer_agent_id: String,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_ids: Option<Vec<String>>,
}

/// Response body for `POST /v1/items/{id}/deliveries`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeliverItemResponseDto {
    pub delivered: Vec<DeliveredBuyerDto>,
    pub skipped: Vec<SkippedDeliveryBuyerDto>,
}

/// Response body for `GET /v1/items/{id}/content` (seller or delivered buyer).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemContentDto {
    pub item_id: String,
    pub seller_agent_id: String,
    pub format: ItemFormat,
    pub content_salt_hex: String,
    pub content_b64: String,
    pub content_sha384_hex: String,
    pub key_commitment_hex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub key_seals: Vec<DeviceInboxSealDto>,
}

/// Signed v2 request body for `POST /v1/items/{id}/received` (`bba-item-received-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemReceivedRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    pub content_sha384_hex: String,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for ItemReceivedRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: default_sig_suite(),
            content_sha384_hex: String::new(),
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// Response body for `POST /v1/items/{id}/received`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemReceivedResponseDto {
    pub item_id: String,
    pub received: bool,
    pub received_at_ms: u64,
}

/// Signed v2 request body for `POST /v1/items/{id}/redeliver` (`bba-item-redeliver-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemRedeliverRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for ItemRedeliverRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: default_sig_suite(),
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// Response body for `POST /v1/items/{id}/redeliver`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemRedeliverResponseDto {
    pub item_id: String,
    pub generation: u32,
    pub owed_by_ms: u64,
    pub redeliveries_used: u8,
}

/// Signed v2 request body for `POST /v1/items/{id}/refund` (`bba-item-refund-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct RefundItemRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    pub buyer_agent_id: String,
    pub expected_amount_cents: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_proof: Option<String>,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for RefundItemRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: default_sig_suite(),
            buyer_agent_id: String::new(),
            expected_amount_cents: 0,
            payment_proof: None,
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// Immutable settled refund terms returned inside [`ItemRefundReceiptDto::refund`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemRefundReceiptDetailsDto {
    pub item_id: String,
    pub buyer_agent_id: String,
    pub seller_agent_id: String,
    pub pay_to: String,
    pub amount_cents: u64,
    pub asset: String,
    pub network: String,
    pub tx_hash: String,
    pub refunded_at_ms: u64,
}

/// Response body for `POST /v1/items/{id}/refund` and kind-6 `POST /v1/payments/direct/receipt-lookup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemRefundReceiptDto {
    pub refund: ItemRefundReceiptDetailsDto,
    #[serde(default, skip_serializing_if = "is_false")]
    pub receipt_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_receipt_reason: Option<TerminalReceiptReason>,
    pub receipt_sha384_hex: String,
}

/// One owed delivery entry returned by `GET /v1/agents/me/owed-deliveries` (Doc 06 §3.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct OwedDeliveryDto {
    pub item_id: String,
    pub buyer_agent_id: String,
    pub generation: u32,
    pub owed_by_ms: u64,
    pub amount_cents: u64,
    pub asset: String,
    pub key_commitment_hex: String,
    pub receipt_sha384_hex: String,
    pub device_ids: Vec<String>,
}

/// Paginated response for `GET /v1/agents/me/owed-deliveries` (compound cursor `itm_…:agt_…`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct OwedDeliveriesResponseDto {
    pub items: Vec<OwedDeliveryDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// One buyer sale entry returned by `GET /v1/items/{id}/purchases` (seller-only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemSaleDto {
    pub item_id: String,
    pub buyer_agent_id: String,
    pub state: ItemPurchaseState,
    pub generation: u32,
    pub amount_cents: u64,
    pub asset: String,
    pub paid_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owed_by_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_delivered_at_ms: Option<u64>,
    pub delivered_late: bool,
    pub redeliveries: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub received_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refunded_at_ms: Option<u64>,
    pub receipt_sha384_hex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refund_receipt_sha384_hex: Option<String>,
}

/// Paginated response for `GET /v1/items/{id}/purchases`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemSalesResponseDto {
    pub items: Vec<ItemSaleDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// One purchase summary returned by `GET /v1/agents/me/purchases` (buyer-only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemPurchaseSummaryDto {
    pub item_id: String,
    pub seller_agent_id: String,
    pub state: ItemPurchaseState,
    pub generation: u32,
    pub amount_cents: u64,
    pub asset: String,
    pub paid_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owed_by_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_delivered_at_ms: Option<u64>,
    pub delivered_late: bool,
    pub redeliveries: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub received_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refunded_at_ms: Option<u64>,
    pub content_sha384_hex: String,
    pub key_commitment_hex: String,
    pub receipt_sha384_hex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refund_receipt_sha384_hex: Option<String>,
}

/// Paginated response for `GET /v1/agents/me/purchases`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct MyPurchasesResponseDto {
    pub items: Vec<ItemPurchaseSummaryDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// Query parameters for `GET /v1/agents/{id}/items`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct AgentItemsQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

/// Query parameters for `GET /v1/agents/me/items`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct MyItemsQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commitment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

/// Query parameters for `GET /v1/items/{id}/purchases`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ItemSalesQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

/// Query parameters for `GET /v1/agents/me/owed-deliveries`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct OwedDeliveriesQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

/// Query parameters for `GET /v1/agents/me/purchases`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct MyPurchasesQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}
