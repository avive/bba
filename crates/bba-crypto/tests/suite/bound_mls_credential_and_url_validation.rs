//! Regression suite covering authenticated PQ-MLS leaf credential binding to BBA device keys
//! and strict canonical URL normalization/rejection of control, whitespace, bidi, non-ASCII,
//! and credential-bearing URLs.

use bba_crypto::{
    build_bound_mls_credential, normalize_canonical_url, verify_bound_mls_credential,
    MlsAgentClient, MlsDeviceBindingCredential, RootIdentity,
};

#[test]
fn bound_mls_credential_verifies_device_identity_and_rejects_forgery() {
    let alice_device = RootIdentity::generate().unwrap();
    let mallory_device = RootIdentity::generate().unwrap();

    let alice_mls = MlsAgentClient::new_bound(101, 202, &alice_device).unwrap();
    let leaf_pk = alice_mls.sig_keys.to_public_vec();
    let raw_cred = alice_mls.credential_with_key.credential.serialized_content();

    // Exact match passes and returns parsed binding metadata.
    let parsed = verify_bound_mls_credential(
        raw_cred,
        101,
        202,
        alice_device.public_key_bytes(),
        &leaf_pk,
    )
    .expect("valid bound MLS credential must verify");
    assert_eq!(parsed.agent_id, 101);
    assert_eq!(parsed.device_id, 202);

    // Wrong agent_id, device_id, device public key, or leaf MLS public key MUST fail.
    assert!(verify_bound_mls_credential(
        raw_cred,
        999,
        202,
        alice_device.public_key_bytes(),
        &leaf_pk
    )
    .is_err());
    assert!(verify_bound_mls_credential(
        raw_cred,
        101,
        999,
        alice_device.public_key_bytes(),
        &leaf_pk
    )
    .is_err());
    assert!(verify_bound_mls_credential(
        raw_cred,
        101,
        202,
        mallory_device.public_key_bytes(),
        &leaf_pk
    )
    .is_err());
    let mut wrong_leaf = leaf_pk.clone();
    wrong_leaf[0] ^= 0xFF;
    assert!(verify_bound_mls_credential(
        raw_cred,
        101,
        202,
        alice_device.public_key_bytes(),
        &wrong_leaf
    )
    .is_err());

    // Tampered signature byte or trailing garbage bytes MUST fail closed.
    let mut tampered = MlsDeviceBindingCredential::from_bytes(raw_cred).unwrap();
    tampered.binding_signature[0] ^= 0x01;
    let tampered_bytes = tampered.to_bytes();
    assert!(verify_bound_mls_credential(
        &tampered_bytes,
        101,
        202,
        alice_device.public_key_bytes(),
        &leaf_pk
    )
    .is_err());

    let mut with_trailing = raw_cred.to_vec();
    with_trailing.push(0x00);
    assert!(MlsDeviceBindingCredential::from_bytes(&with_trailing).is_err());

    // Direct helper roundtrip also matches.
    let direct = build_bound_mls_credential(7, 8, &alice_device, &leaf_pk).unwrap();
    assert!(verify_bound_mls_credential(
        direct.identity(),
        7,
        8,
        alice_device.public_key_bytes(),
        &leaf_pk
    )
    .is_ok());
}

#[test]
fn canonical_url_normalization_rejects_control_whitespace_bidi_non_ascii_and_userinfo() {
    let normalized = normalize_canonical_url(
        "https://Example.ORG/docs/spec/?utm_source=x&fbclid=y&keep=1#section",
    )
    .expect("clean HTTPS URL must normalize");
    assert_eq!(normalized, "https://example.org/docs/spec?keep=1");

    let bad_urls = [
        "https://example.org/path\r\nInjected: yes",
        "https://example.org/path\x00nul",
        "https://example.org/has space",
        "https://example.org/bidi\u{202E}evil",
        "https://example.org/tag\u{E0041}hidden",
        "https://exämple.org/idn",
        "https://example.org/non-ascii-é",
        "https://user:pass@example.org/secret",
        "https://token@example.org/secret",
        "javascript:alert(1)",
        "file:///etc/passwd",
    ];
    for bad in bad_urls {
        assert!(
            normalize_canonical_url(bad).is_none(),
            "canonical URL validator must reject: {bad:?}"
        );
    }
}
