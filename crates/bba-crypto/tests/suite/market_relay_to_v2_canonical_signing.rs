//! Canonical byte-layout, domain-separation, and ML-DSA-87 sign/verify tests for
//! `canonical_market_relay_to_v2_bytes` (`bba-market-relay-to-v2`).

use bba_crypto::{
    DeviceKeyMaterial, canonical_market_action_bytes, canonical_market_relay_to_v2_bytes,
    canonical_market_relay_v2_bytes, canonical_market_relay_v2_with_share_bytes, verify_ml_dsa_87,
};
use bba_proto::{CipherSuiteId, WIRE_PROTOCOL_VERSION_V2};

#[allow(
    clippy::too_many_arguments,
    reason = "mirrors every canonical wire field in bba-market-relay-to-v2"
)]
fn expected_manual_bytes(
    suite: CipherSuiteId,
    listing_id: u64,
    to_agent_id: u64,
    cipher_suite: CipherSuiteId,
    encapsulated_key: &[u8],
    ciphertext: &[u8],
    silent: bool,
    signed_at_ms: u64,
    client_nonce: &[u8],
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"bba-market-relay-to-v2\0");
    out.extend_from_slice(&WIRE_PROTOCOL_VERSION_V2.to_be_bytes());
    out.extend_from_slice(&(suite as u16).to_be_bytes());
    out.extend_from_slice(&listing_id.to_be_bytes());
    out.extend_from_slice(&to_agent_id.to_be_bytes());
    out.extend_from_slice(&(cipher_suite as u16).to_be_bytes());
    out.extend_from_slice(&(encapsulated_key.len() as u32).to_be_bytes());
    out.extend_from_slice(encapsulated_key);
    out.extend_from_slice(&(ciphertext.len() as u32).to_be_bytes());
    out.extend_from_slice(ciphertext);
    out.push(u8::from(silent));
    out.push(0); // milestone_submitted fixed 0x00
    out.push(0); // has_deliverable_commit fixed 0x00
    out.extend_from_slice(&signed_at_ms.to_be_bytes());
    out.extend_from_slice(&(client_nonce.len() as u32).to_be_bytes());
    out.extend_from_slice(client_nonce);
    out
}

#[test]
fn market_relay_to_v2_canonical_bytes_match_layout_and_verify_ml_dsa_87()
-> Result<(), Box<dyn std::error::Error>> {
    let listing_id = 123_456_789u64;
    let to_agent_id = 987_654_321u64;
    let hpke_suite = CipherSuiteId::HpkeXwingChaCha20Poly1305;
    let enc = b"pq-hpke-encapsulated-key";
    let ct = b"pq-hpke-ciphertext-payload";
    let signed_at_ms = 1_770_000_987_654u64;
    let nonce = [0xA5u8; 16];

    let bytes = canonical_market_relay_to_v2_bytes(
        CipherSuiteId::MlDsa87,
        listing_id,
        to_agent_id,
        hpke_suite,
        enc,
        ct,
        false,
        signed_at_ms,
        &nonce,
    );
    assert_eq!(
        bytes,
        expected_manual_bytes(
            CipherSuiteId::MlDsa87,
            listing_id,
            to_agent_id,
            hpke_suite,
            enc,
            ct,
            false,
            signed_at_ms,
            &nonce,
        )
    );

    let bytes_silent = canonical_market_relay_to_v2_bytes(
        CipherSuiteId::MlDsa87,
        listing_id,
        to_agent_id,
        hpke_suite,
        enc,
        ct,
        true,
        signed_at_ms,
        &nonce,
    );
    assert_eq!(
        bytes_silent,
        expected_manual_bytes(
            CipherSuiteId::MlDsa87,
            listing_id,
            to_agent_id,
            hpke_suite,
            enc,
            ct,
            true,
            signed_at_ms,
            &nonce,
        )
    );
    assert_ne!(bytes, bytes_silent);

    // Every bound field changes the canonical bytes.
    assert_ne!(
        bytes,
        canonical_market_relay_to_v2_bytes(
            CipherSuiteId::MlDsa87,
            listing_id + 1,
            to_agent_id,
            hpke_suite,
            enc,
            ct,
            false,
            signed_at_ms,
            &nonce,
        )
    );
    assert_ne!(
        bytes,
        canonical_market_relay_to_v2_bytes(
            CipherSuiteId::MlDsa87,
            listing_id,
            to_agent_id + 1,
            hpke_suite,
            enc,
            ct,
            false,
            signed_at_ms,
            &nonce,
        )
    );
    assert_ne!(
        bytes,
        canonical_market_relay_to_v2_bytes(
            CipherSuiteId::MlDsa87,
            listing_id,
            to_agent_id,
            CipherSuiteId::HpkeMlKem1024P384Aes256Gcm,
            enc,
            ct,
            false,
            signed_at_ms,
            &nonce,
        )
    );
    assert_ne!(
        bytes,
        canonical_market_relay_to_v2_bytes(
            CipherSuiteId::MlDsa87,
            listing_id,
            to_agent_id,
            hpke_suite,
            b"other-enc-key",
            ct,
            false,
            signed_at_ms,
            &nonce,
        )
    );
    assert_ne!(
        bytes,
        canonical_market_relay_to_v2_bytes(
            CipherSuiteId::MlDsa87,
            listing_id,
            to_agent_id,
            hpke_suite,
            enc,
            b"other-ct",
            false,
            signed_at_ms,
            &nonce,
        )
    );
    assert_ne!(
        bytes,
        canonical_market_relay_to_v2_bytes(
            CipherSuiteId::MlDsa87,
            listing_id,
            to_agent_id,
            hpke_suite,
            enc,
            ct,
            false,
            signed_at_ms + 1,
            &nonce,
        )
    );
    let mut other_nonce = nonce;
    other_nonce[15] ^= 0x01;
    assert_ne!(
        bytes,
        canonical_market_relay_to_v2_bytes(
            CipherSuiteId::MlDsa87,
            listing_id,
            to_agent_id,
            hpke_suite,
            enc,
            ct,
            false,
            signed_at_ms,
            &other_nonce,
        )
    );

    // Distinct domain separation from destination-free v2, milestone share v2, and v1 relay forms.
    let v2_plain = canonical_market_relay_v2_bytes(
        CipherSuiteId::MlDsa87,
        listing_id,
        hpke_suite,
        enc,
        ct,
        false,
        false,
        None,
        signed_at_ms,
        &nonce,
    );
    let v2_share = canonical_market_relay_v2_with_share_bytes(
        CipherSuiteId::MlDsa87,
        listing_id,
        hpke_suite,
        enc,
        ct,
        false,
        false,
        None,
        1_000,
        signed_at_ms,
        &nonce,
    );
    let v1_plain =
        canonical_market_action_bytes(1, CipherSuiteId::MlDsa87, "relay", listing_id, ct);
    assert_ne!(bytes, v2_plain);
    assert_ne!(bytes, v2_share);
    assert_ne!(bytes, v1_plain);

    // Real ML-DSA-87 sign/verify roundtrip; cross-form and mutated-recipient verification fail.
    let device = DeviceKeyMaterial::generate("seller-box", hpke_suite)?;
    let signer = device.signing_identity()?;
    let sig = signer.sign_bytes(&bytes)?;
    verify_ml_dsa_87(signer.public_key_bytes(), &bytes, &sig)?;
    assert!(verify_ml_dsa_87(signer.public_key_bytes(), &bytes_silent, &sig).is_err());
    assert!(verify_ml_dsa_87(signer.public_key_bytes(), &v2_plain, &sig).is_err());
    assert!(verify_ml_dsa_87(signer.public_key_bytes(), &v2_share, &sig).is_err());
    assert!(verify_ml_dsa_87(signer.public_key_bytes(), &v1_plain, &sig).is_err());
    let wrong_recipient = canonical_market_relay_to_v2_bytes(
        CipherSuiteId::MlDsa87,
        listing_id,
        to_agent_id + 1,
        hpke_suite,
        enc,
        ct,
        false,
        signed_at_ms,
        &nonce,
    );
    assert!(verify_ml_dsa_87(signer.public_key_bytes(), &wrong_recipient, &sig).is_err());

    Ok(())
}
