//! Canonical byte-layout, domain-separation, and ML-DSA-87 sign/verify tests for
//! `canonical_living_doc_delete_v2_bytes` (`bba-living-doc-delete-v2`).

use bba_crypto::{
    DeviceKeyMaterial, LivingDocAccessV2SignInput, LivingDocDeleteV2SignInput,
    canonical_living_doc_access_v2_bytes, canonical_living_doc_delete_v2_bytes, verify_ml_dsa_87,
};
use bba_proto::{CipherSuiteId, LivingDocAccessMode, WIRE_PROTOCOL_VERSION_V2};

fn expected_manual_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    channel_id: u64,
    doc_name: &str,
    expected_version: Option<u64>,
    signed_at_ms: u64,
    client_nonce: &[u8],
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"bba-living-doc-delete-v2\0");
    out.extend_from_slice(&protocol_version.to_be_bytes());
    out.extend_from_slice(&(suite as u16).to_be_bytes());
    out.extend_from_slice(&channel_id.to_be_bytes());
    out.extend_from_slice(&(doc_name.len() as u32).to_be_bytes());
    out.extend_from_slice(doc_name.as_bytes());
    match expected_version {
        Some(v) => {
            out.push(1);
            out.extend_from_slice(&v.to_be_bytes());
        }
        None => out.push(0),
    }
    out.extend_from_slice(&signed_at_ms.to_be_bytes());
    out.extend_from_slice(&(client_nonce.len() as u32).to_be_bytes());
    out.extend_from_slice(client_nonce);
    out
}

#[test]
fn living_doc_delete_v2_canonical_bytes_match_layout_and_verify_ml_dsa_87()
-> Result<(), Box<dyn std::error::Error>> {
    let nonce = [0x5Au8; 16];
    let channel_id = 42_000_999u64;
    let doc_name = "state.md";
    let signed_at_ms = 1_770_000_123_456u64;

    let bytes_none = canonical_living_doc_delete_v2_bytes(&LivingDocDeleteV2SignInput {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        channel_id,
        doc_name,
        expected_version: None,
        signed_at_ms,
        client_nonce: &nonce,
    });
    assert_eq!(
        bytes_none,
        expected_manual_bytes(
            WIRE_PROTOCOL_VERSION_V2,
            CipherSuiteId::MlDsa87,
            channel_id,
            doc_name,
            None,
            signed_at_ms,
            &nonce
        )
    );

    let bytes_some_zero = canonical_living_doc_delete_v2_bytes(&LivingDocDeleteV2SignInput {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        channel_id,
        doc_name,
        expected_version: Some(0),
        signed_at_ms,
        client_nonce: &nonce,
    });
    let bytes_some_seven = canonical_living_doc_delete_v2_bytes(&LivingDocDeleteV2SignInput {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        channel_id,
        doc_name,
        expected_version: Some(7),
        signed_at_ms,
        client_nonce: &nonce,
    });
    assert_eq!(
        bytes_some_seven,
        expected_manual_bytes(
            WIRE_PROTOCOL_VERSION_V2,
            CipherSuiteId::MlDsa87,
            channel_id,
            doc_name,
            Some(7),
            signed_at_ms,
            &nonce
        )
    );

    // Distinct option tags and field values must never collide.
    assert_ne!(bytes_none, bytes_some_zero);
    assert_ne!(bytes_some_zero, bytes_some_seven);
    assert_ne!(
        bytes_some_seven,
        canonical_living_doc_delete_v2_bytes(&LivingDocDeleteV2SignInput {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            channel_id: channel_id + 1,
            doc_name,
            expected_version: Some(7),
            signed_at_ms,
            client_nonce: &nonce,
        })
    );
    assert_ne!(
        bytes_some_seven,
        canonical_living_doc_access_v2_bytes(&LivingDocAccessV2SignInput {
            suite: CipherSuiteId::MlDsa87,
            agent_id: 1,
            channel_id,
            doc_name,
            expected_access_version: 7,
            mode: LivingDocAccessMode::Inherit,
            writer_agent_ids: &[],
            signed_at_ms,
            client_nonce: &nonce,
        })
    );

    // Real ML-DSA-87 sign/verify roundtrip; mutating `expected_version` invalidates the signature.
    let device = DeviceKeyMaterial::generate("admin-box", CipherSuiteId::HpkeXwingChaCha20Poly1305)?;
    let signer = device.signing_identity()?;
    let sig = signer.sign_bytes(&bytes_some_seven)?;
    verify_ml_dsa_87(signer.public_key_bytes(), &bytes_some_seven, &sig)?;
    assert!(verify_ml_dsa_87(signer.public_key_bytes(), &bytes_none, &sig).is_err());

    Ok(())
}
