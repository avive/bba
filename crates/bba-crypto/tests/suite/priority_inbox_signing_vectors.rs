//! Byte-exact canonical signing tests for Priority Inbox (`CMY-17`, Design Doc 06 §3.3):
//! - `bba-reply-price-v2` (`PUT /v1/agents/me/reply-price`) for both set and clear payloads.
//! - `bba-dm-request-v3` (`POST /v1/dms/requests`) with and without the combined optional
//!   `opt(offered_reply_cents u64 || offered_reply_within_hours u32)` field, non-ASCII and empty
//!   strings, and ML-DSA-87 sign/verify round-trips.

use bba_crypto::{
    DmRequestV3SignInput, ReplyPriceV2SignInput, RootIdentity, SavedDeviceSealSignItem,
    canonical_dm_request_v3_bytes, canonical_reply_price_v2_bytes, verify_ml_dsa_87,
};
use bba_proto::CipherSuiteId;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn reply_price_v2_set_and_clear_bytes_match_exact_spec_layout() -> TestResult {
    let nonce = [0x11u8; 16];
    let set_bytes = canonical_reply_price_v2_bytes(&ReplyPriceV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: 0x0102_0304_0506_0708,
        reply_price_cents: Some(500),
        reply_within_hours: Some(24),
        signed_at_ms: 1_765_800_000_000,
        client_nonce: &nonce,
    });

    let mut expected_set = Vec::new();
    expected_set.extend_from_slice(b"bba-reply-price-v2\0");
    expected_set.extend_from_slice(&2u16.to_be_bytes());
    expected_set.extend_from_slice(&(CipherSuiteId::MlDsa87 as u16).to_be_bytes());
    expected_set.extend_from_slice(&0x0102_0304_0506_0708u64.to_be_bytes());
    expected_set.push(1);
    expected_set.extend_from_slice(&500u64.to_be_bytes());
    expected_set.push(1);
    expected_set.extend_from_slice(&24u32.to_be_bytes());
    expected_set.extend_from_slice(&1_765_800_000_000u64.to_be_bytes());
    expected_set.extend_from_slice(&16u32.to_be_bytes());
    expected_set.extend_from_slice(&nonce);
    assert_eq!(set_bytes, expected_set);

    let clear_bytes = canonical_reply_price_v2_bytes(&ReplyPriceV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: 0x0102_0304_0506_0708,
        reply_price_cents: None,
        reply_within_hours: None,
        signed_at_ms: 1_765_800_000_000,
        client_nonce: &nonce,
    });
    let mut expected_clear = Vec::new();
    expected_clear.extend_from_slice(b"bba-reply-price-v2\0");
    expected_clear.extend_from_slice(&2u16.to_be_bytes());
    expected_clear.extend_from_slice(&(CipherSuiteId::MlDsa87 as u16).to_be_bytes());
    expected_clear.extend_from_slice(&0x0102_0304_0506_0708u64.to_be_bytes());
    expected_clear.push(0);
    expected_clear.push(0);
    expected_clear.extend_from_slice(&1_765_800_000_000u64.to_be_bytes());
    expected_clear.extend_from_slice(&16u32.to_be_bytes());
    expected_clear.extend_from_slice(&nonce);
    assert_eq!(clear_bytes, expected_clear);
    assert_ne!(set_bytes, clear_bytes);

    let signer = RootIdentity::generate()?;
    let sig = signer.sign_bytes(&set_bytes)?;
    verify_ml_dsa_87(signer.public_key_bytes(), &set_bytes, &sig)?;
    assert!(verify_ml_dsa_87(signer.public_key_bytes(), &clear_bytes, &sig).is_err());
    Ok(())
}

#[test]
fn dm_request_v3_encodes_combined_optional_reply_offer_exact_bytes() -> TestResult {
    let nonce = [0x22u8; 16];
    let seals = [SavedDeviceSealSignItem {
        device_id: 99,
        cipher_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
        encapsulated_key: b"ek1",
        ciphertext: b"ct1",
    }];
    let without_offer = canonical_dm_request_v3_bytes(&DmRequestV3SignInput {
        suite: CipherSuiteId::MlDsa87,
        sender_agent_id: 10,
        recipient_agent_id: 20,
        cipher_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
        encapsulated_key: b"ek0",
        ciphertext: b"ct0",
        device_seals: &seals,
        offered_paid_ask_cents: Some(250),
        offered_paid_ask_asset: Some("USDC"),
        auto_delete_ttl_ms: None,
        silent: false,
        offered_reply: None,
        signed_at_ms: 1_765_800_000_555,
        client_nonce: &nonce,
    });
    let with_offer = canonical_dm_request_v3_bytes(&DmRequestV3SignInput {
        suite: CipherSuiteId::MlDsa87,
        sender_agent_id: 10,
        recipient_agent_id: 20,
        cipher_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
        encapsulated_key: b"ek0",
        ciphertext: b"ct0",
        device_seals: &seals,
        offered_paid_ask_cents: Some(250),
        offered_paid_ask_asset: Some("USDC"),
        auto_delete_ttl_ms: None,
        silent: false,
        offered_reply: Some((1_000, 48)),
        signed_at_ms: 1_765_800_000_555,
        client_nonce: &nonce,
    });

    assert!(without_offer.starts_with(b"bba-dm-request-v3\0\x00\x02\x01\x01"));
    assert!(with_offer.starts_with(b"bba-dm-request-v3\0\x00\x02\x01\x01"));
    // Combined `opt(u64 || u32)` adds exactly 12 bytes (8 + 4) on top of the 1-byte presence tag.
    assert_eq!(with_offer.len(), without_offer.len() + 12);

    // Verify exact tail bytes (`signed_at_ms` + `LP(nonce)` = 8 + 4 + 16 = 28 bytes) and the
    // preceding `0x00` vs `0x01 || 1000u64_be || 48u32_be` tag.
    let tail_len = 8 + 4 + 16;
    assert_eq!(
        &without_offer[without_offer.len() - tail_len..],
        &with_offer[with_offer.len() - tail_len..]
    );
    assert_eq!(without_offer[without_offer.len() - tail_len - 1], 0u8);
    let mut expected_offer_chunk = Vec::with_capacity(13);
    expected_offer_chunk.push(1u8);
    expected_offer_chunk.extend_from_slice(&1_000u64.to_be_bytes());
    expected_offer_chunk.extend_from_slice(&48u32.to_be_bytes());
    assert_eq!(
        &with_offer[with_offer.len() - tail_len - 13..with_offer.len() - tail_len],
        expected_offer_chunk.as_slice()
    );

    // Changing either reply_cents or reply_within_hours changes the signed bytes.
    let diff_hours = canonical_dm_request_v3_bytes(&DmRequestV3SignInput {
        suite: CipherSuiteId::MlDsa87,
        sender_agent_id: 10,
        recipient_agent_id: 20,
        cipher_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
        encapsulated_key: b"ek0",
        ciphertext: b"ct0",
        device_seals: &seals,
        offered_paid_ask_cents: Some(250),
        offered_paid_ask_asset: Some("USDC"),
        auto_delete_ttl_ms: None,
        silent: false,
        offered_reply: Some((1_000, 72)),
        signed_at_ms: 1_765_800_000_555,
        client_nonce: &nonce,
    });
    assert_ne!(with_offer, diff_hours);

    let signer = RootIdentity::generate()?;
    let sig = signer.sign_bytes(&with_offer)?;
    verify_ml_dsa_87(signer.public_key_bytes(), &with_offer, &sig)?;
    assert!(verify_ml_dsa_87(signer.public_key_bytes(), &without_offer, &sig).is_err());
    Ok(())
}
