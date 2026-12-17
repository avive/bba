//! Canonical byte layout, domain-separation, and bit-flip sensitivity tests for
//! `canonical_directory_visibility_v2_bytes` (`PUT /v1/agents/me/directory-visibility`,
//! `docs/design/12-agent-directory.md` §2.3).

use bba_crypto::canonical_directory_visibility_v2_bytes;
use bba_proto::CipherSuiteId;

#[test]
fn directory_visibility_v2_exact_layout_and_field_sensitivity() {
    let nonce = [0x11u8; 16];
    let bytes = canonical_directory_visibility_v2_bytes(
        CipherSuiteId::MlDsa87,
        0x0102_0304_0506_0708,
        true,
        1_797_400_000_000,
        &nonce,
    );

    // Exact 63-byte layout:
    // "bba-directory-visibility-v2" (27 B) || 0x00 (1 B) || suite_u16_be (2 B)
    // || agent_id_be8 (8 B) || unlisted_u8 (1 B) || signed_at_ms_be8 (8 B) || client_nonce_16 (16 B)
    assert_eq!(bytes.len(), 63);
    assert_eq!(&bytes[0..27], b"bba-directory-visibility-v2");
    assert_eq!(bytes[27], 0x00);
    assert_eq!(
        &bytes[28..30],
        &(CipherSuiteId::MlDsa87 as u16).to_be_bytes()
    );
    assert_eq!(&bytes[30..38], &0x0102_0304_0506_0708u64.to_be_bytes());
    assert_eq!(bytes[38], 1u8);
    assert_eq!(&bytes[39..47], &1_797_400_000_000u64.to_be_bytes());
    assert_eq!(&bytes[47..63], &nonce);

    // Flipping any field changes the signed bytes.
    let diff_agent = canonical_directory_visibility_v2_bytes(
        CipherSuiteId::MlDsa87,
        0x0102_0304_0506_0709,
        true,
        1_797_400_000_000,
        &nonce,
    );
    assert_ne!(bytes, diff_agent);

    let diff_unlisted = canonical_directory_visibility_v2_bytes(
        CipherSuiteId::MlDsa87,
        0x0102_0304_0506_0708,
        false,
        1_797_400_000_000,
        &nonce,
    );
    assert_eq!(diff_unlisted[38], 0u8);
    assert_ne!(bytes, diff_unlisted);

    let diff_ts = canonical_directory_visibility_v2_bytes(
        CipherSuiteId::MlDsa87,
        0x0102_0304_0506_0708,
        true,
        1_797_400_000_001,
        &nonce,
    );
    assert_ne!(bytes, diff_ts);

    let mut nonce2 = nonce;
    nonce2[15] ^= 0x01;
    let diff_nonce = canonical_directory_visibility_v2_bytes(
        CipherSuiteId::MlDsa87,
        0x0102_0304_0506_0708,
        true,
        1_797_400_000_000,
        &nonce2,
    );
    assert_ne!(bytes, diff_nonce);
}
