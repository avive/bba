//! Canonical byte-layout, domain-separation, and ML-DSA-87 sign/verify tests for
//! `canonical_rfq_close_v2_bytes` (`bba-rfq-close-v2`).

use bba_crypto::{
    DeviceKeyMaterial, canonical_market_status_v2_bytes, canonical_rfq_close_v2_bytes,
    verify_ml_dsa_87,
};
use bba_proto::{CipherSuiteId, MarketListingStatus, WIRE_PROTOCOL_VERSION_V2};

fn expected_manual_bytes(
    suite: CipherSuiteId,
    buyer_agent_id: u64,
    rfq_id: u64,
    signed_at_ms: u64,
    client_nonce: &[u8],
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"bba-rfq-close-v2\0");
    out.extend_from_slice(&WIRE_PROTOCOL_VERSION_V2.to_be_bytes());
    out.extend_from_slice(&(suite as u16).to_be_bytes());
    out.extend_from_slice(&buyer_agent_id.to_be_bytes());
    out.extend_from_slice(&rfq_id.to_be_bytes());
    out.extend_from_slice(&signed_at_ms.to_be_bytes());
    out.extend_from_slice(&(client_nonce.len() as u32).to_be_bytes());
    out.extend_from_slice(client_nonce);
    out
}

#[test]
fn rfq_close_v2_canonical_bytes_match_layout_and_verify_ml_dsa_87()
-> Result<(), Box<dyn std::error::Error>> {
    let buyer_id = 42_000_111u64;
    let rfq_id = 99_888_777u64;
    let signed_at_ms = 1_770_000_123_456u64;
    let nonce = [0x3Cu8; 16];

    let bytes = canonical_rfq_close_v2_bytes(
        CipherSuiteId::MlDsa87,
        buyer_id,
        rfq_id,
        signed_at_ms,
        &nonce,
    );
    assert_eq!(
        bytes,
        expected_manual_bytes(
            CipherSuiteId::MlDsa87,
            buyer_id,
            rfq_id,
            signed_at_ms,
            &nonce,
        )
    );

    // Every bound field changes the canonical bytes.
    assert_ne!(
        bytes,
        canonical_rfq_close_v2_bytes(
            CipherSuiteId::MlDsa87,
            buyer_id + 1,
            rfq_id,
            signed_at_ms,
            &nonce,
        )
    );
    assert_ne!(
        bytes,
        canonical_rfq_close_v2_bytes(
            CipherSuiteId::MlDsa87,
            buyer_id,
            rfq_id + 1,
            signed_at_ms,
            &nonce,
        )
    );
    assert_ne!(
        bytes,
        canonical_rfq_close_v2_bytes(
            CipherSuiteId::MlDsa87,
            buyer_id,
            rfq_id,
            signed_at_ms + 1,
            &nonce,
        )
    );
    let mut other_nonce = nonce;
    other_nonce[15] ^= 0x01;
    assert_ne!(
        bytes,
        canonical_rfq_close_v2_bytes(
            CipherSuiteId::MlDsa87,
            buyer_id,
            rfq_id,
            signed_at_ms,
            &other_nonce,
        )
    );

    // Domain separation from marketplace listing status deletion.
    let status_bytes = canonical_market_status_v2_bytes(
        CipherSuiteId::MlDsa87,
        buyer_id,
        rfq_id,
        MarketListingStatus::Deleted,
        None,
        signed_at_ms,
        &nonce,
    );
    assert_ne!(bytes, status_bytes);

    // Real FIPS 204 ML-DSA-87 sign & verify roundtrip.
    let dev = DeviceKeyMaterial::generate("buyer-box", CipherSuiteId::HpkeXwingChaCha20Poly1305)?;
    let signer = dev.signing_identity()?;
    let sig = signer.sign_bytes(&bytes)?;
    verify_ml_dsa_87(signer.public_key_bytes(), &bytes, &sig)?;

    let tampered = canonical_rfq_close_v2_bytes(
        CipherSuiteId::MlDsa87,
        buyer_id,
        rfq_id + 1,
        signed_at_ms,
        &nonce,
    );
    assert!(verify_ml_dsa_87(signer.public_key_bytes(), &tampered, &sig).is_err());
    Ok(())
}
