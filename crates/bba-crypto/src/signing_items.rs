//! Canonical `protocol_version = 2` signing payload builders for Paid Text Items (`CMY-16`,
//! Design Doc 06 §3.2):
//! - `bba-item-create-v2` (`POST /v1/items`)
//! - `bba-item-update-v2` (`PATCH /v1/items/{id}`)
//! - `bba-item-buy-v2` (`POST /v1/items/{id}/buy`)
//! - `bba-item-deliver-v2` (`POST /v1/items/{id}/deliveries`)
//! - `bba-item-received-v2` (`POST /v1/items/{id}/received`)
//! - `bba-item-redeliver-v2` (`POST /v1/items/{id}/redeliver`)
//! - `bba-item-refund-v2` (`POST /v1/items/{id}/refund`)

use crate::signing_primitives::{
    push_hdr, push_lp, push_opt, push_opt_lp, push_opt_u8, push_opt_u32, push_opt_u64,
    push_str_list, push_u8, push_u16, push_u32, push_u32_count, push_u64,
};
use bba_proto::{CipherSuiteId, ItemFormat, ItemState};

/// Borrowed field bundle for `POST /v1/items` (`bba-item-create-v2`).
#[derive(Debug, Clone, Copy)]
pub struct ItemCreateV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    pub title: &'a str,
    pub description: &'a str,
    pub tags: &'a [String],
    pub format: ItemFormat,
    pub price_cents: u64,
    pub asset: &'a str,
    pub deliver_within_hours: u32,
    pub content_salt: &'a [u8; 16],
    /// Decoded byte length of `content_b64` (`nonce || ciphertext || tag`).
    pub content_len: u32,
    pub content_sha384: &'a [u8; 48],
    pub key_commitment: &'a [u8; 48],
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Canonical `bba-item-create-v2` signing bytes (`POST /v1/items`).
///
/// Layout: `HDR("bba-item-create-v2", 2) || agent_id u64 || LP(title) || LP(description)
/// || str_list(tags) || format u8 (1..=5) || price_cents u64 || LP(asset)
/// || deliver_within_hours u32 || content_salt (16 B) || content_len u32
/// || content_sha384 (48 B) || key_commitment (48 B) || signed_at_ms u64 || LP(nonce)`.
#[must_use]
pub fn canonical_item_create_v2_bytes(input: &ItemCreateV2SignInput<'_>) -> Vec<u8> {
    let mut out = push_hdr("bba-item-create-v2", 2, input.suite);
    push_u64(&mut out, input.agent_id);
    push_lp(&mut out, input.title.as_bytes());
    push_lp(&mut out, input.description.as_bytes());
    push_str_list(&mut out, input.tags);
    push_u8(&mut out, input.format.as_u8());
    push_u64(&mut out, input.price_cents);
    push_lp(&mut out, input.asset.as_bytes());
    push_u32(&mut out, input.deliver_within_hours);
    out.extend_from_slice(input.content_salt);
    push_u32(&mut out, input.content_len);
    out.extend_from_slice(input.content_sha384);
    out.extend_from_slice(input.key_commitment);
    push_u64(&mut out, input.signed_at_ms);
    push_lp(&mut out, input.client_nonce);
    out
}

/// Borrowed field bundle for `PATCH /v1/items/{id}` (`bba-item-update-v2`).
#[derive(Debug, Clone, Copy)]
pub struct ItemUpdateV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    pub item_id: u64,
    pub expected_version: u64,
    pub title: Option<&'a str>,
    pub description: Option<&'a str>,
    pub tags: Option<&'a [String]>,
    pub price_cents: Option<u64>,
    pub deliver_within_hours: Option<u32>,
    pub state: Option<ItemState>,
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Canonical `bba-item-update-v2` signing bytes (`PATCH /v1/items/{id}`).
///
/// Layout: `HDR("bba-item-update-v2", 2) || agent_id u64 || item_id u64 || expected_version u64
/// || opt_lp(title) || opt_lp(description) || opt(str_list(tags)) || opt_u64(price_cents)
/// || opt_u32(deliver_within_hours) || opt_u8(state) || signed_at_ms u64 || LP(nonce)`.
#[must_use]
pub fn canonical_item_update_v2_bytes(input: &ItemUpdateV2SignInput<'_>) -> Vec<u8> {
    let mut out = push_hdr("bba-item-update-v2", 2, input.suite);
    push_u64(&mut out, input.agent_id);
    push_u64(&mut out, input.item_id);
    push_u64(&mut out, input.expected_version);
    push_opt_lp(&mut out, input.title);
    push_opt_lp(&mut out, input.description);
    push_opt(&mut out, input.tags, push_str_list);
    push_opt_u64(&mut out, input.price_cents);
    push_opt_u32(&mut out, input.deliver_within_hours);
    push_opt_u8(&mut out, input.state.map(ItemState::as_u8));
    push_u64(&mut out, input.signed_at_ms);
    push_lp(&mut out, input.client_nonce);
    out
}

/// Borrowed field bundle for `POST /v1/items/{id}/buy` (`bba-item-buy-v2`).
#[derive(Debug, Clone, Copy)]
pub struct ItemBuyV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    pub item_id: u64,
    pub expected_price_cents: u64,
    pub asset: &'a str,
    pub deliver_within_hours: u32,
    pub content_sha384: &'a [u8; 48],
    pub key_commitment: &'a [u8; 48],
    /// Payment proof text (empty string `""` for `402` challenge discovery).
    pub payment_proof: &'a str,
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Canonical `bba-item-buy-v2` signing bytes (`POST /v1/items/{id}/buy`).
///
/// Layout: `HDR("bba-item-buy-v2", 2) || agent_id u64 || item_id u64
/// || expected_price_cents u64 || LP(asset) || deliver_within_hours u32
/// || content_sha384 (48 B) || key_commitment (48 B) || LP(payment_proof)
/// || signed_at_ms u64 || LP(nonce)`.
#[must_use]
pub fn canonical_item_buy_v2_bytes(input: &ItemBuyV2SignInput<'_>) -> Vec<u8> {
    let mut out = push_hdr("bba-item-buy-v2", 2, input.suite);
    push_u64(&mut out, input.agent_id);
    push_u64(&mut out, input.item_id);
    push_u64(&mut out, input.expected_price_cents);
    push_lp(&mut out, input.asset.as_bytes());
    push_u32(&mut out, input.deliver_within_hours);
    out.extend_from_slice(input.content_sha384);
    out.extend_from_slice(input.key_commitment);
    push_lp(&mut out, input.payment_proof.as_bytes());
    push_u64(&mut out, input.signed_at_ms);
    push_lp(&mut out, input.client_nonce);
    out
}

/// Decoded single-device PQ-HPKE key seal signed inside [`ItemDeliverBuyerV2SignInput`].
#[derive(Debug, Clone, Copy)]
pub struct ItemDeliverSealV2SignInput<'a> {
    pub device_id: u64,
    pub cipher_suite: CipherSuiteId,
    pub encapsulated_key: &'a [u8],
    pub ciphertext: &'a [u8],
}

/// One buyer's delivery entry signed inside [`ItemDeliverV2SignInput`] (ascending `buyer_agent_id`,
/// with `device_seals` in ascending `device_id`).
#[derive(Debug, Clone, Copy)]
pub struct ItemDeliverBuyerV2SignInput<'a> {
    pub buyer_agent_id: u64,
    pub generation: u32,
    pub device_seals: &'a [ItemDeliverSealV2SignInput<'a>],
}

/// Borrowed field bundle for `POST /v1/items/{id}/deliveries` (`bba-item-deliver-v2`).
#[derive(Debug, Clone, Copy)]
pub struct ItemDeliverV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    pub item_id: u64,
    pub deliveries: &'a [ItemDeliverBuyerV2SignInput<'a>],
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Canonical `bba-item-deliver-v2` signing bytes (`POST /v1/items/{id}/deliveries`).
///
/// Layout: `HDR("bba-item-deliver-v2", 2) || agent_id u64 || item_id u64 || count u32
/// || { buyer_agent_id u64 || generation u32 || seal_list(device_seals) } × count
/// || signed_at_ms u64 || LP(nonce)`, where `seal_list` is
/// `count u32 || { device_id u64 || cipher_suite u16 || LP(encapsulated_key) || LP(ciphertext) }`.
#[must_use]
pub fn canonical_item_deliver_v2_bytes(input: &ItemDeliverV2SignInput<'_>) -> Vec<u8> {
    let mut out = push_hdr("bba-item-deliver-v2", 2, input.suite);
    push_u64(&mut out, input.agent_id);
    push_u64(&mut out, input.item_id);
    push_u32_count(&mut out, input.deliveries.len());
    for entry in input.deliveries {
        push_u64(&mut out, entry.buyer_agent_id);
        push_u32(&mut out, entry.generation);
        push_u32_count(&mut out, entry.device_seals.len());
        for seal in entry.device_seals {
            push_u64(&mut out, seal.device_id);
            push_u16(&mut out, seal.cipher_suite as u16);
            push_lp(&mut out, seal.encapsulated_key);
            push_lp(&mut out, seal.ciphertext);
        }
    }
    push_u64(&mut out, input.signed_at_ms);
    push_lp(&mut out, input.client_nonce);
    out
}

/// Borrowed field bundle for `POST /v1/items/{id}/received` (`bba-item-received-v2`).
#[derive(Debug, Clone, Copy)]
pub struct ItemReceivedV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    pub item_id: u64,
    pub content_sha384: &'a [u8; 48],
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Canonical `bba-item-received-v2` signing bytes (`POST /v1/items/{id}/received`).
///
/// Layout: `HDR("bba-item-received-v2", 2) || agent_id u64 || item_id u64
/// || content_sha384 (48 B) || signed_at_ms u64 || LP(nonce)`.
#[must_use]
pub fn canonical_item_received_v2_bytes(input: &ItemReceivedV2SignInput<'_>) -> Vec<u8> {
    let mut out = push_hdr("bba-item-received-v2", 2, input.suite);
    push_u64(&mut out, input.agent_id);
    push_u64(&mut out, input.item_id);
    out.extend_from_slice(input.content_sha384);
    push_u64(&mut out, input.signed_at_ms);
    push_lp(&mut out, input.client_nonce);
    out
}

/// Borrowed field bundle for `POST /v1/items/{id}/redeliver` (`bba-item-redeliver-v2`).
#[derive(Debug, Clone, Copy)]
pub struct ItemRedeliverV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    pub item_id: u64,
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Canonical `bba-item-redeliver-v2` signing bytes (`POST /v1/items/{id}/redeliver`).
///
/// Layout: `HDR("bba-item-redeliver-v2", 2) || agent_id u64 || item_id u64
/// || signed_at_ms u64 || LP(nonce)`.
#[must_use]
pub fn canonical_item_redeliver_v2_bytes(input: &ItemRedeliverV2SignInput<'_>) -> Vec<u8> {
    let mut out = push_hdr("bba-item-redeliver-v2", 2, input.suite);
    push_u64(&mut out, input.agent_id);
    push_u64(&mut out, input.item_id);
    push_u64(&mut out, input.signed_at_ms);
    push_lp(&mut out, input.client_nonce);
    out
}

/// Borrowed field bundle for `POST /v1/items/{id}/refund` (`bba-item-refund-v2`).
#[derive(Debug, Clone, Copy)]
pub struct ItemRefundV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    pub item_id: u64,
    pub buyer_agent_id: u64,
    pub expected_amount_cents: u64,
    /// Payment proof text (empty string `""` for `402` challenge discovery).
    pub payment_proof: &'a str,
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Canonical `bba-item-refund-v2` signing bytes (`POST /v1/items/{id}/refund`).
///
/// Layout: `HDR("bba-item-refund-v2", 2) || agent_id u64 || item_id u64
/// || buyer_agent_id u64 || expected_amount_cents u64 || LP(payment_proof)
/// || signed_at_ms u64 || LP(nonce)`.
#[must_use]
pub fn canonical_item_refund_v2_bytes(input: &ItemRefundV2SignInput<'_>) -> Vec<u8> {
    let mut out = push_hdr("bba-item-refund-v2", 2, input.suite);
    push_u64(&mut out, input.agent_id);
    push_u64(&mut out, input.item_id);
    push_u64(&mut out, input.buyer_agent_id);
    push_u64(&mut out, input.expected_amount_cents);
    push_lp(&mut out, input.payment_proof.as_bytes());
    push_u64(&mut out, input.signed_at_ms);
    push_lp(&mut out, input.client_nonce);
    out
}
