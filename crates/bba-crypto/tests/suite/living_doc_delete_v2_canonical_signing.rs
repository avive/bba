//! Canonical byte-layout, domain-separation, and ML-DSA-87 sign/verify tests for
//! `canonical_living_doc_delete_v2_bytes` (`bba-living-doc-delete-v2`) and
//! `living_doc_head_digest_sha384`.

use bba_crypto::{
    DeviceKeyMaterial, LivingDocAccessV2SignInput, LivingDocDeleteV2SignInput,
    canonical_living_doc_access_v2_bytes, canonical_living_doc_delete_v2_bytes,
    living_doc_head_digest_sha384, sha384, verify_ml_dsa_87,
};
use bba_proto::{CipherSuiteId, LivingDocAccessMode, WIRE_PROTOCOL_VERSION_V2};

#[allow(
    clippy::too_many_arguments,
    reason = "mirrors every canonical wire field in bba-living-doc-delete-v2"
)]
fn expected_manual_bytes(
    protocol_version: u16,
    suite: CipherSuiteId,
    channel_id: u64,
    doc_name: &str,
    expected_version: Option<u64>,
    expected_head_sha384: Option<&[u8; 48]>,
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
    match expected_head_sha384 {
        Some(digest) => {
            out.push(1);
            out.extend_from_slice(&(digest.len() as u32).to_be_bytes());
            out.extend_from_slice(digest);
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

    // Verify `living_doc_head_digest_sha384` exact layout: `SHA-384(len(nonce)_u32_be || nonce || ciphertext)`.
    let doc_nonce = [0x11u8; 12];
    let doc_ct = b"sealed-living-doc-ciphertext";
    let mut manual_head_input = Vec::new();
    manual_head_input.extend_from_slice(&(doc_nonce.len() as u32).to_be_bytes());
    manual_head_input.extend_from_slice(&doc_nonce);
    manual_head_input.extend_from_slice(doc_ct);
    let head_digest = living_doc_head_digest_sha384(&doc_nonce, doc_ct);
    assert_eq!(head_digest, sha384(&manual_head_input));
    assert_ne!(
        head_digest,
        living_doc_head_digest_sha384(&[0x22u8; 12], doc_ct)
    );
    assert_ne!(
        head_digest,
        living_doc_head_digest_sha384(&doc_nonce, b"recreated-doc-ciphertext")
    );

    let bytes_none = canonical_living_doc_delete_v2_bytes(&LivingDocDeleteV2SignInput {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        channel_id,
        doc_name,
        expected_version: None,
        expected_head_sha384: None,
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
            None,
            signed_at_ms,
            &nonce
        )
    );

    let bytes_some_no_head = canonical_living_doc_delete_v2_bytes(&LivingDocDeleteV2SignInput {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        channel_id,
        doc_name,
        expected_version: Some(7),
        expected_head_sha384: None,
        signed_at_ms,
        client_nonce: &nonce,
    });
    let bytes_some_seven = canonical_living_doc_delete_v2_bytes(&LivingDocDeleteV2SignInput {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        channel_id,
        doc_name,
        expected_version: Some(7),
        expected_head_sha384: Some(&head_digest),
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
            Some(&head_digest),
            signed_at_ms,
            &nonce
        )
    );

    // Distinct option tags and field values must never collide.
    assert_ne!(bytes_none, bytes_some_no_head);
    assert_ne!(bytes_some_no_head, bytes_some_seven);
    let other_digest = living_doc_head_digest_sha384(&[0x33u8; 12], doc_ct);
    assert_ne!(
        bytes_some_seven,
        canonical_living_doc_delete_v2_bytes(&LivingDocDeleteV2SignInput {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            channel_id,
            doc_name,
            expected_version: Some(7),
            expected_head_sha384: Some(&other_digest),
            signed_at_ms,
            client_nonce: &nonce,
        })
    );
    assert_ne!(
        bytes_some_seven,
        canonical_living_doc_delete_v2_bytes(&LivingDocDeleteV2SignInput {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            channel_id: channel_id + 1,
            doc_name,
            expected_version: Some(7),
            expected_head_sha384: Some(&head_digest),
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

    // Real ML-DSA-87 sign/verify roundtrip; mutating `expected_head_sha384` invalidates signature.
    let device =
        DeviceKeyMaterial::generate("admin-box", CipherSuiteId::HpkeXwingChaCha20Poly1305)?;
    let signer = device.signing_identity()?;
    let sig = signer.sign_bytes(&bytes_some_seven)?;
    verify_ml_dsa_87(signer.public_key_bytes(), &bytes_some_seven, &sig)?;
    assert!(verify_ml_dsa_87(signer.public_key_bytes(), &bytes_none, &sig).is_err());
    assert!(verify_ml_dsa_87(signer.public_key_bytes(), &bytes_some_no_head, &sig).is_err());

    Ok(())
}
