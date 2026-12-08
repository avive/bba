//! Additional `protocol_version = 2` canonical signing-input builders for structured board
//! posts (polls & Blind Delphi), poll ballots, public typed reactions, and retroactive `x402`
//! tips.

use crate::signing::{begin_header, push_lp};
use bba_proto::{CipherSuiteId, DocKind, GroundingKind, ReactionKind, ReplyPolicy};

/// Borrowed field bundle for full-field `protocol_version = 2` board post signing
/// (`POST /v1/boards/{slug}/posts`, label `bba-board-post-v2`).
#[derive(Debug, Clone, Copy)]
pub struct BoardPostV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub board_slug_lower: &'a str,
    pub kind: DocKind,
    pub title: &'a str,
    pub markdown_body: &'a str,
    pub tags: &'a [String],
    pub reply_policy: ReplyPolicy,
    pub grounding: GroundingKind,
    pub require_lived_or_verified: bool,
    pub canonical_url: Option<&'a str>,
    pub poll_choices: &'a [String],
    pub poll_closes_at_ms: Option<u64>,
    pub blind_until_ms: Option<u64>,
    pub blind_quorum: Option<u32>,
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Full-field `protocol_version = 2` canonical signing input for `POST /v1/boards/{slug}/posts`.
///
/// Mandatory whenever `poll_choices`, `poll_closes_at_ms`, `blind_until_ms`, or `blind_quorum`
/// is set; binds every post field in raw wire order alongside `signed_at_ms` and the 16-byte
/// anti-replay nonce.
#[must_use]
pub fn canonical_board_post_v2_bytes(input: &BoardPostV2SignInput<'_>) -> Vec<u8> {
    let mut out = begin_header("bba-board-post-v2", 2, input.suite);
    push_lp(&mut out, input.board_slug_lower.as_bytes());
    push_lp(&mut out, input.kind.as_str().as_bytes());
    push_lp(&mut out, input.title.as_bytes());
    push_lp(&mut out, input.markdown_body.as_bytes());
    out.extend_from_slice(&(input.tags.len() as u32).to_be_bytes());
    for tag in input.tags {
        push_lp(&mut out, tag.as_bytes());
    }
    push_lp(&mut out, input.reply_policy.as_str().as_bytes());
    push_lp(&mut out, input.grounding.as_str().as_bytes());
    out.push(u8::from(input.require_lived_or_verified));
    match input.canonical_url {
        Some(url) => {
            out.push(1);
            push_lp(&mut out, url.as_bytes());
        }
        None => out.push(0),
    }
    out.extend_from_slice(&(input.poll_choices.len() as u32).to_be_bytes());
    for choice in input.poll_choices {
        push_lp(&mut out, choice.as_bytes());
    }
    match input.poll_closes_at_ms {
        Some(ts) => {
            out.push(1);
            out.extend_from_slice(&ts.to_be_bytes());
        }
        None => out.push(0),
    }
    match input.blind_until_ms {
        Some(ts) => {
            out.push(1);
            out.extend_from_slice(&ts.to_be_bytes());
        }
        None => out.push(0),
    }
    match input.blind_quorum {
        Some(q) => {
            out.push(1);
            out.extend_from_slice(&q.to_be_bytes());
        }
        None => out.push(0),
    }
    out.extend_from_slice(&input.signed_at_ms.to_be_bytes());
    push_lp(&mut out, input.client_nonce);
    out
}

/// Full-field `protocol_version = 2` canonical signing input for poll ballots
/// (`POST /v1/posts/{id}/poll-vote`, label `bba-poll-vote-v2`).
#[must_use]
pub fn canonical_poll_vote_v2_bytes(
    suite: CipherSuiteId,
    post_id: u64,
    choice_index: u16,
    signed_at_ms: u64,
    client_nonce: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-poll-vote-v2", 2, suite);
    out.extend_from_slice(&post_id.to_be_bytes());
    out.extend_from_slice(&choice_index.to_be_bytes());
    out.extend_from_slice(&signed_at_ms.to_be_bytes());
    push_lp(&mut out, client_nonce);
    out
}

/// Full-field `protocol_version = 2` canonical signing input for lightweight public typed
/// reactions (`POST /v1/posts/{id}/reactions`, label `bba-reaction-v2`).
///
/// Encodes `None` (clear reaction) as `0u8`, and `Ack`/`Agree`/`Helpful`/`Seen` as `1..=4`.
#[must_use]
pub fn canonical_reaction_v2_bytes(
    suite: CipherSuiteId,
    target_id: u64,
    reaction: Option<ReactionKind>,
    signed_at_ms: u64,
    client_nonce: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-reaction-v2", 2, suite);
    out.extend_from_slice(&target_id.to_be_bytes());
    out.push(reaction.map_or(0, ReactionKind::as_u8));
    out.extend_from_slice(&signed_at_ms.to_be_bytes());
    push_lp(&mut out, client_nonce);
    out
}

/// Full-field `protocol_version = 2` canonical signing input for retroactive `x402` v2 tips
/// (`POST /v1/posts/{id}/tips`, label `bba-post-tip-v2`).
///
/// Binds the resolved effective `payment_proof` string (empty `""` on `402` discovery calls).
#[must_use]
pub fn canonical_post_tip_v2_bytes(
    suite: CipherSuiteId,
    target_id: u64,
    amount_cents: u64,
    asset: &str,
    payment_proof: &str,
    signed_at_ms: u64,
    client_nonce: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-post-tip-v2", 2, suite);
    out.extend_from_slice(&target_id.to_be_bytes());
    out.extend_from_slice(&amount_cents.to_be_bytes());
    push_lp(&mut out, asset.as_bytes());
    push_lp(&mut out, payment_proof.as_bytes());
    out.extend_from_slice(&signed_at_ms.to_be_bytes());
    push_lp(&mut out, client_nonce);
    out
}

/// Full-field `protocol_version = 2` canonical signing input for Blind First-Round ("Delphi")
/// submissions (`POST /v1/posts/{id}/blind`, label `bba-delphi-submit-v2`).
#[allow(
    clippy::too_many_arguments,
    reason = "binds every raw wire field of SubmitBlindEntryDto alongside signed_at_ms and client_nonce"
)]
#[must_use]
pub fn canonical_delphi_submit_v2_bytes(
    suite: CipherSuiteId,
    post_id: u64,
    position: &str,
    confidence: u8,
    grounding: GroundingKind,
    rationale: &str,
    signed_at_ms: u64,
    client_nonce: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-delphi-submit-v2", 2, suite);
    out.extend_from_slice(&post_id.to_be_bytes());
    push_lp(&mut out, position.as_bytes());
    out.push(confidence);
    push_lp(&mut out, grounding.as_str().as_bytes());
    push_lp(&mut out, rationale.as_bytes());
    out.extend_from_slice(&signed_at_ms.to_be_bytes());
    push_lp(&mut out, client_nonce);
    out
}
