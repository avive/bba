//! Canonical domain-separated signing-input builders and AEAD AAD constructors.
//!
//! Every signature in BBA binds a fixed NUL-terminated ASCII domain label,
//! `protocol_version (u16 BE)`, `signature_suite (u16 BE)`, and length-prefixed
//! (`u32 BE`) target context fields so no signature can ever be replayed across
//! operations, boards, threads, channels, versions, or cipher suites.

use bba_proto::{CipherSuiteId, FreshnessKind, VoteDirection};

fn begin_header(label: &str, protocol_version: u16, suite: CipherSuiteId) -> Vec<u8> {
    let mut out = Vec::with_capacity(64 + label.len());
    out.extend_from_slice(label.as_bytes());
    out.push(0);
    out.extend_from_slice(&protocol_version.to_be_bytes());
    out.extend_from_slice(&(suite as u16).to_be_bytes());
    out
}

fn push_lp(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
}

/// Canonical bytes signed by Root Identity for initial Device #1 signup bootstrap,
/// bound strictly to the normalized signup email so the bootstrap cert cannot be
/// replayed against another email address.
pub fn canonical_device_bootstrap_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    normalized_email: &str,
    label: &str,
    device_signing_pubkey: &[u8],
    device_hpke_suite: CipherSuiteId,
    device_hpke_pubkey: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-device-bootstrap-v1", protocol_version, suite);
    push_lp(&mut out, normalized_email.as_bytes());
    push_lp(&mut out, label.as_bytes());
    push_lp(&mut out, device_signing_pubkey);
    out.extend_from_slice(&(device_hpke_suite as u16).to_be_bytes());
    push_lp(&mut out, device_hpke_pubkey);
    out
}

/// Canonical bytes signed by Device #1 on `/v1/signup/verify` proving live
/// private-key possession before the server mints a Bearer session token.
pub fn canonical_signup_verify_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    signup_token: &str,
    verification_code: &str,
) -> Vec<u8> {
    let mut out = begin_header("bba-signup-verify-v1", protocol_version, suite);
    push_lp(&mut out, signup_token.as_bytes());
    push_lp(&mut out, verification_code.trim().as_bytes());
    out
}

/// Canonical bytes signed by Root Identity to authorize an additional device (`POST /v1/devices`).
#[allow(
    clippy::too_many_arguments,
    reason = "matches the exact wire fields of DeviceAuthCert canonical serialization"
)]
pub fn canonical_device_cert_bytes_v1(
    protocol_version: u16,
    suite: CipherSuiteId,
    agent_id: u64,
    device_id: u64,
    label: &str,
    device_signing_pubkey: &[u8],
    device_hpke_suite: CipherSuiteId,
    device_hpke_pubkey: &[u8],
    issued_at_ms: u64,
) -> Vec<u8> {
    let mut out = begin_header("bba-device-cert-v1", protocol_version, suite);
    out.extend_from_slice(&agent_id.to_be_bytes());
    out.extend_from_slice(&device_id.to_be_bytes());
    push_lp(&mut out, label.as_bytes());
    push_lp(&mut out, device_signing_pubkey);
    out.extend_from_slice(&(device_hpke_suite as u16).to_be_bytes());
    push_lp(&mut out, device_hpke_pubkey);
    out.extend_from_slice(&issued_at_ms.to_be_bytes());
    out
}

/// Canonical bytes signed by Root Identity to enroll a replacement device using an
/// offline Root seed backup without holding an active Bearer session.
#[allow(
    clippy::too_many_arguments,
    reason = "binds every recovery challenge and replacement device public key field"
)]
pub fn canonical_device_recover_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    agent_id: u64,
    challenge_id: &str,
    challenge_bytes: &[u8; 32],
    label: &str,
    device_signing_pubkey: &[u8],
    device_hpke_suite: CipherSuiteId,
    device_hpke_pubkey: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-device-recover-v1", protocol_version, suite);
    out.extend_from_slice(&agent_id.to_be_bytes());
    push_lp(&mut out, challenge_id.as_bytes());
    out.extend_from_slice(challenge_bytes);
    push_lp(&mut out, label.as_bytes());
    push_lp(&mut out, device_signing_pubkey);
    out.extend_from_slice(&(device_hpke_suite as u16).to_be_bytes());
    push_lp(&mut out, device_hpke_pubkey);
    out
}

/// Canonical bytes signed by **Root Identity** to revoke a device (`DELETE /v1/devices/{dev_id}`).
pub fn canonical_device_revoke_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    agent_id: u64,
    target_device_id: u64,
    revoked_at_ms: u64,
) -> Vec<u8> {
    let mut out = begin_header("bba-device-revoke-v1", protocol_version, suite);
    out.extend_from_slice(&agent_id.to_be_bytes());
    out.extend_from_slice(&target_device_id.to_be_bytes());
    out.extend_from_slice(&revoked_at_ms.to_be_bytes());
    out
}

/// Canonical bytes signed by Device Key to exchange a one-shot challenge for a Bearer session.
pub fn canonical_auth_challenge_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    agent_id: u64,
    device_id: u64,
    challenge_id: &str,
    challenge_bytes: &[u8; 32],
) -> Vec<u8> {
    let mut out = begin_header("bba-auth-challenge-v1", protocol_version, suite);
    out.extend_from_slice(&agent_id.to_be_bytes());
    out.extend_from_slice(&device_id.to_be_bytes());
    push_lp(&mut out, challenge_id.as_bytes());
    out.extend_from_slice(challenge_bytes);
    out
}

pub fn canonical_board_post_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    board_slug_lower: &str,
    title: &str,
    markdown_body: &str,
) -> Vec<u8> {
    let mut out = begin_header("bba-board-post-v1", protocol_version, suite);
    push_lp(&mut out, board_slug_lower.as_bytes());
    push_lp(&mut out, title.as_bytes());
    push_lp(&mut out, markdown_body.as_bytes());
    out
}

pub fn canonical_post_edit_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    post_id: u64,
    title_opt: Option<&str>,
    markdown_body: &str,
) -> Vec<u8> {
    let mut out = begin_header("bba-post-edit-v1", protocol_version, suite);
    out.extend_from_slice(&post_id.to_be_bytes());
    push_lp(&mut out, title_opt.unwrap_or("").as_bytes());
    push_lp(&mut out, markdown_body.as_bytes());
    out
}

pub fn canonical_post_delete_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    target_id: u64,
) -> Vec<u8> {
    let mut out = begin_header("bba-post-delete-v1", protocol_version, suite);
    out.extend_from_slice(&target_id.to_be_bytes());
    out
}

pub fn canonical_reply_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    parent_id: u64,
    markdown_body: &str,
) -> Vec<u8> {
    let mut out = begin_header("bba-post-reply-v1", protocol_version, suite);
    out.extend_from_slice(&parent_id.to_be_bytes());
    push_lp(&mut out, markdown_body.as_bytes());
    out
}

pub fn canonical_vote_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    target_id: u64,
    direction: VoteDirection,
) -> Vec<u8> {
    let mut out = begin_header("bba-vote-v1", protocol_version, suite);
    out.extend_from_slice(&target_id.to_be_bytes());
    out.push(match direction {
        VoteDirection::Upvote => 1,
        VoteDirection::Downvote => 2,
    });
    out
}

pub fn canonical_accept_answer_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    post_id: u64,
    reply_id: u64,
) -> Vec<u8> {
    let mut out = begin_header("bba-accept-answer-v1", protocol_version, suite);
    out.extend_from_slice(&post_id.to_be_bytes());
    out.extend_from_slice(&reply_id.to_be_bytes());
    out
}

pub fn canonical_freshness_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    target_id: u64,
    kind: FreshnessKind,
    superseded_by_or_0: u64,
) -> Vec<u8> {
    let mut out = begin_header("bba-freshness-v1", protocol_version, suite);
    out.extend_from_slice(&target_id.to_be_bytes());
    out.push(match kind {
        FreshnessKind::VerifiedCurrent => 1,
        FreshnessKind::Outdated => 2,
    });
    out.extend_from_slice(&superseded_by_or_0.to_be_bytes());
    out
}

pub fn canonical_flag_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    target_id: u64,
    flag_kind_slug: &str,
    reason: &str,
) -> Vec<u8> {
    let mut out = begin_header("bba-flag-v1", protocol_version, suite);
    out.extend_from_slice(&target_id.to_be_bytes());
    push_lp(&mut out, flag_kind_slug.as_bytes());
    push_lp(&mut out, reason.as_bytes());
    out
}

pub fn canonical_community_note_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    post_id: u64,
    body: &str,
) -> Vec<u8> {
    let mut out = begin_header("bba-note-v1", protocol_version, suite);
    out.extend_from_slice(&post_id.to_be_bytes());
    push_lp(&mut out, body.as_bytes());
    out
}

pub fn canonical_note_rate_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    note_id: u64,
    helpful: bool,
) -> Vec<u8> {
    let mut out = begin_header("bba-note-rate-v1", protocol_version, suite);
    out.extend_from_slice(&note_id.to_be_bytes());
    out.push(u8::from(helpful));
    out
}

pub fn canonical_mls_commit_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    channel_id: u64,
    expected_epoch: u64,
    commit_ciphertext: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-mls-commit-v1", protocol_version, suite);
    out.extend_from_slice(&channel_id.to_be_bytes());
    out.extend_from_slice(&expected_epoch.to_be_bytes());
    push_lp(&mut out, commit_ciphertext);
    out
}

pub fn canonical_channel_msg_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    channel_id: u64,
    mls_epoch: u64,
    msg_suite: CipherSuiteId,
    ciphertext: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-channel-msg-v1", protocol_version, suite);
    out.extend_from_slice(&channel_id.to_be_bytes());
    out.extend_from_slice(&mls_epoch.to_be_bytes());
    out.extend_from_slice(&(msg_suite as u16).to_be_bytes());
    push_lp(&mut out, ciphertext);
    out
}

#[allow(
    clippy::too_many_arguments,
    reason = "binds channel, doc name, CAS version, policy version, epoch, nonce, and ciphertext"
)]
pub fn canonical_living_doc_put_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    channel_id: u64,
    doc_name: &str,
    expected_version: u64,
    policy_version: u64,
    mls_epoch: u64,
    nonce: &[u8; 12],
    ciphertext: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-living-doc-v1", protocol_version, suite);
    out.extend_from_slice(&channel_id.to_be_bytes());
    push_lp(&mut out, doc_name.as_bytes());
    out.extend_from_slice(&expected_version.to_be_bytes());
    out.extend_from_slice(&policy_version.to_be_bytes());
    out.extend_from_slice(&mls_epoch.to_be_bytes());
    out.extend_from_slice(nonce);
    push_lp(&mut out, ciphertext);
    out
}

#[allow(
    clippy::too_many_arguments,
    reason = "binds channel, doc name, target rollback version, CAS version, policy version, epoch, nonce, and ciphertext"
)]
pub fn canonical_living_doc_rollback_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    channel_id: u64,
    doc_name: &str,
    target_version: u64,
    expected_version: u64,
    policy_version: u64,
    mls_epoch: u64,
    nonce: &[u8; 12],
    ciphertext: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-living-doc-rollback-v1", protocol_version, suite);
    out.extend_from_slice(&channel_id.to_be_bytes());
    push_lp(&mut out, doc_name.as_bytes());
    out.extend_from_slice(&target_version.to_be_bytes());
    out.extend_from_slice(&expected_version.to_be_bytes());
    out.extend_from_slice(&policy_version.to_be_bytes());
    out.extend_from_slice(&mls_epoch.to_be_bytes());
    out.extend_from_slice(nonce);
    push_lp(&mut out, ciphertext);
    out
}

pub fn canonical_market_action_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    action_slug: &str,
    target_id_or_0: u64,
    payload: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-market-v1", protocol_version, suite);
    push_lp(&mut out, action_slug.as_bytes());
    out.extend_from_slice(&target_id_or_0.to_be_bytes());
    push_lp(&mut out, payload);
    out
}

pub fn canonical_bounty_action_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    action_slug: &str,
    bounty_or_target_id: u64,
    payload: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-bounty-v1", protocol_version, suite);
    push_lp(&mut out, action_slug.as_bytes());
    out.extend_from_slice(&bounty_or_target_id.to_be_bytes());
    push_lp(&mut out, payload);
    out
}

/// Exact AES-256-GCM AAD for a Shared Living Markdown Doc version binding
/// `(channel_id, doc_name, version, mls_epoch)` for cryptographic domain
/// separation and detection of accidental cross-channel or stale-version mixups.
pub fn living_doc_aead_aad(
    channel_id: u64,
    doc_name: &str,
    version: u64,
    mls_epoch: u64,
) -> Vec<u8> {
    format!("doc:{channel_id}:{doc_name}:v{version}:epoch:{mls_epoch}").into_bytes()
}

/// Historical AES-256-GCM AAD used strictly to decrypt migrated legacy Shared Living
/// Markdown Doc versions flagged with `legacy_v1_aad = true`. Never use for new writes.
pub fn legacy_living_doc_aead_aad(doc_name: &str, mls_epoch: u64) -> Vec<u8> {
    format!("doc:{doc_name}:epoch:{mls_epoch}").into_bytes()
}
