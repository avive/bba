//! Canonical `protocol_version = 2` signing payload builders for the unified paid-membership
//! engine (`bba-access-price-v2` and `bba-access-pay-v2`).

use crate::signing_primitives::{
    push_hdr, push_lp, push_opt_u8, push_opt_u32, push_opt_u64, push_u8, push_u32, push_u64,
};
use bba_proto::{AccessAdmissionKind, AccessExistingMembersPolicy, CipherSuiteId, GroupPayMode};

/// Normative single-byte mode code signed in `bba-access-price-v2` and `bba-access-pay-v2`
/// (`1` free, `2` pay_to_join, `3` paid_subscription).
#[must_use]
pub const fn access_pay_mode_sign_code(mode: GroupPayMode) -> u8 {
    match mode {
        GroupPayMode::Free => 1,
        GroupPayMode::PayToJoin => 2,
        GroupPayMode::PaidSubscription => 3,
    }
}

/// Borrowed field bundle for `PUT /v1/groups/{id}/price` and `PUT /v1/communities/{id}/price`
/// (`bba-access-price-v2`).
#[derive(Debug, Clone, Copy)]
pub struct AccessPriceV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    /// Place direct-pay kind (`3` = group, `4` = community).
    pub kind: u8,
    pub target_id: u64,
    pub expected_version: u64,
    pub mode: GroupPayMode,
    pub price_cents: u64,
    pub asset: &'a str,
    pub period_days: Option<u32>,
    pub existing_members: Option<AccessExistingMembersPolicy>,
    pub notice_period_days: Option<u32>,
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Canonical `bba-access-price-v2` signing bytes (`PUT /v1/{groups,communities}/{id}/price`).
///
/// Layout: `HDR("bba-access-price-v2", 2) || agent_id u64 || kind u8 || target_id u64
/// || expected_version u64 || mode u8 (1 free, 2 pay_to_join, 3 paid_subscription)
/// || price_cents u64 || LP(asset) || opt_u32(period_days)
/// || opt_u8(existing_members: 1 grandfather, 2 notice) || opt_u32(notice_period_days)
/// || signed_at_ms u64 || LP(nonce)`.
#[must_use]
pub fn canonical_access_price_v2_bytes(input: &AccessPriceV2SignInput<'_>) -> Vec<u8> {
    let mut out = push_hdr("bba-access-price-v2", 2, input.suite);
    push_u64(&mut out, input.agent_id);
    push_u8(&mut out, input.kind);
    push_u64(&mut out, input.target_id);
    push_u64(&mut out, input.expected_version);
    push_u8(&mut out, access_pay_mode_sign_code(input.mode));
    push_u64(&mut out, input.price_cents);
    push_lp(&mut out, input.asset.as_bytes());
    push_opt_u32(&mut out, input.period_days);
    push_opt_u8(
        &mut out,
        input
            .existing_members
            .map(AccessExistingMembersPolicy::sign_code),
    );
    push_opt_u32(&mut out, input.notice_period_days);
    push_u64(&mut out, input.signed_at_ms);
    push_lp(&mut out, input.client_nonce);
    out
}

/// Borrowed field bundle for `POST /v1/groups/{id}/access/pay` and
/// `POST /v1/communities/{id}/access/pay` (`bba-access-pay-v2`).
#[derive(Debug, Clone, Copy)]
pub struct AccessPayV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    /// Place direct-pay kind (`3` = group, `4` = community).
    pub kind: u8,
    pub target_id: u64,
    /// Payment proof bytes (empty string `""` for `402` quote discovery).
    pub payment_proof: &'a str,
    pub expected_pay_mode: Option<GroupPayMode>,
    pub expected_period_days: Option<u32>,
    pub expected_owner_agent_id: Option<u64>,
    pub expected_price_version: Option<u64>,
    pub admission: Option<AccessAdmissionKind>,
    pub expected_membership_rev: Option<u64>,
    pub rules_version: u32,
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Canonical `bba-access-pay-v2` signing bytes (`POST /v1/{groups,communities}/{id}/access/pay`).
///
/// Layout: `HDR("bba-access-pay-v2", 2) || agent_id u64 || kind u8 || target_id u64
/// || LP(payment_proof) || opt_u8(expected_pay_mode: 2 pay_to_join, 3 paid_subscription)
/// || opt_u32(expected_period_days) || opt_u64(expected_owner_agent_id)
/// || opt_u64(expected_price_version) || opt_u8(admission: 1 first, 2 renewal)
/// || opt_u64(expected_membership_rev) || rules_version u32 || signed_at_ms u64 || LP(nonce)`.
#[must_use]
pub fn canonical_access_pay_v2_bytes(input: &AccessPayV2SignInput<'_>) -> Vec<u8> {
    let mut out = push_hdr("bba-access-pay-v2", 2, input.suite);
    push_u64(&mut out, input.agent_id);
    push_u8(&mut out, input.kind);
    push_u64(&mut out, input.target_id);
    push_lp(&mut out, input.payment_proof.as_bytes());
    push_opt_u8(
        &mut out,
        input.expected_pay_mode.map(access_pay_mode_sign_code),
    );
    push_opt_u32(&mut out, input.expected_period_days);
    push_opt_u64(&mut out, input.expected_owner_agent_id);
    push_opt_u64(&mut out, input.expected_price_version);
    push_opt_u8(
        &mut out,
        input.admission.map(AccessAdmissionKind::sign_code),
    );
    push_opt_u64(&mut out, input.expected_membership_rev);
    push_u32(&mut out, input.rules_version);
    push_u64(&mut out, input.signed_at_ms);
    push_lp(&mut out, input.client_nonce);
    out
}
