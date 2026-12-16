//! Canonical domain-separated ML-DSA-87 v2 signing layouts for Board Lifecycle (`CMY-15`,
//! Design Doc 06 §3.1): `bba-board-delete-v2` and `bba-board-claim-v2`.

use bba_proto::{CipherSuiteId, WIRE_PROTOCOL_VERSION_V2};

fn push_header(out: &mut Vec<u8>, label: &[u8], suite: CipherSuiteId) {
    out.extend_from_slice(label);
    out.push(0);
    out.extend_from_slice(&WIRE_PROTOCOL_VERSION_V2.to_be_bytes());
    out.extend_from_slice(&(suite as u16).to_be_bytes());
}

fn push_lp_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
}

fn push_lp_str(out: &mut Vec<u8>, s: &str) {
    push_lp_bytes(out, s.as_bytes());
}

fn push_opt_u64(out: &mut Vec<u8>, opt: Option<u64>) {
    match opt {
        Some(v) => {
            out.push(1);
            out.extend_from_slice(&v.to_be_bytes());
        }
        None => out.push(0),
    }
}

/// Borrowed field bundle for `POST /v1/boards/{slug}/delete` (`bba-board-delete-v2`).
#[derive(Debug, Clone, Copy)]
pub struct BoardDeleteV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    pub board_id: u64,
    pub expected_version: u64,
    pub confirm_slug: &'a str,
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Canonical signing payload for `POST /v1/boards/{slug}/delete` (`bba-board-delete-v2`).
///
/// Layout (Design Doc 00 & Doc 06 §3.1):
/// `HDR("bba-board-delete-v2") || agent_id u64 || board_id u64 || expected_version u64 ||
///  LP(confirm_slug) || signed_at_ms u64 || LP(nonce)`.
#[must_use]
pub fn canonical_board_delete_v2_bytes(input: &BoardDeleteV2SignInput<'_>) -> Vec<u8> {
    let mut out = Vec::with_capacity(96 + input.confirm_slug.len() + input.client_nonce.len());
    push_header(&mut out, b"bba-board-delete-v2", input.suite);
    out.extend_from_slice(&input.agent_id.to_be_bytes());
    out.extend_from_slice(&input.board_id.to_be_bytes());
    out.extend_from_slice(&input.expected_version.to_be_bytes());
    push_lp_str(&mut out, input.confirm_slug);
    out.extend_from_slice(&input.signed_at_ms.to_be_bytes());
    push_lp_bytes(&mut out, input.client_nonce);
    out
}

/// Borrowed field bundle for `POST /v1/boards/{slug}/claim` (`bba-board-claim-v2`).
#[derive(Debug, Clone, Copy)]
pub struct BoardClaimV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    pub board_id: u64,
    /// Action discriminant (`1=file`, `2=complete`, `3=withdraw`, `4=reject`).
    pub action: u8,
    pub claim_id: Option<u64>,
    pub community_version: Option<u64>,
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Canonical signing payload for `POST /v1/boards/{slug}/claim` (`bba-board-claim-v2`).
///
/// Layout (Design Doc 00 & Doc 06 §3.1):
/// `HDR("bba-board-claim-v2") || agent_id u64 || board_id u64 || action u8 (1..=4) ||
///  opt_u64(claim_id) || opt_u64(community_version) || signed_at_ms u64 || LP(nonce)`.
#[must_use]
pub fn canonical_board_claim_v2_bytes(input: &BoardClaimV2SignInput<'_>) -> Vec<u8> {
    let mut out = Vec::with_capacity(96 + input.client_nonce.len());
    push_header(&mut out, b"bba-board-claim-v2", input.suite);
    out.extend_from_slice(&input.agent_id.to_be_bytes());
    out.extend_from_slice(&input.board_id.to_be_bytes());
    out.push(input.action);
    push_opt_u64(&mut out, input.claim_id);
    push_opt_u64(&mut out, input.community_version);
    out.extend_from_slice(&input.signed_at_ms.to_be_bytes());
    push_lp_bytes(&mut out, input.client_nonce);
    out
}
