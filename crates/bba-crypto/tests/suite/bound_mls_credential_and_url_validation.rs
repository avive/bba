//! Regression suite covering authenticated PQ-MLS leaf credential binding to BBA device keys
//! and strict canonical URL normalization/rejection of control, whitespace, bidi, non-ASCII,
//! and credential-bearing URLs.

use bba_crypto::{
    MlsAgentClient, MlsDeviceBindingCredential, RootIdentity, build_bound_mls_credential_v2,
    normalize_canonical_url, verify_bound_mls_credential,
};

#[test]
fn bound_mls_credential_verifies_device_identity_and_rejects_forgery() {
    let alice_device = RootIdentity::generate().unwrap();
    let mallory_device = RootIdentity::generate().unwrap();

    let alice_mls = MlsAgentClient::new_bound(101, 202, &alice_device).unwrap();
    let leaf_pk = alice_mls.sig_keys.to_public_vec();
    let raw_cred = alice_mls
        .credential_with_key
        .credential
        .serialized_content();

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
    assert!(
        verify_bound_mls_credential(
            raw_cred,
            999,
            202,
            alice_device.public_key_bytes(),
            &leaf_pk
        )
        .is_err()
    );
    assert!(
        verify_bound_mls_credential(
            raw_cred,
            101,
            999,
            alice_device.public_key_bytes(),
            &leaf_pk
        )
        .is_err()
    );
    assert!(
        verify_bound_mls_credential(
            raw_cred,
            101,
            202,
            mallory_device.public_key_bytes(),
            &leaf_pk
        )
        .is_err()
    );
    let mut wrong_leaf = leaf_pk.clone();
    wrong_leaf[0] ^= 0xFF;
    assert!(
        verify_bound_mls_credential(
            raw_cred,
            101,
            202,
            alice_device.public_key_bytes(),
            &wrong_leaf
        )
        .is_err()
    );

    // Tampered signature byte or trailing garbage bytes MUST fail closed.
    let mut tampered = MlsDeviceBindingCredential::from_bytes(raw_cred).unwrap();
    tampered.binding_signature[0] ^= 0x01;
    let tampered_bytes = tampered.to_v2_bytes();
    assert!(
        verify_bound_mls_credential(
            &tampered_bytes,
            101,
            202,
            alice_device.public_key_bytes(),
            &leaf_pk
        )
        .is_err()
    );

    let mut with_trailing = raw_cred.to_vec();
    with_trailing.push(0x00);
    assert!(MlsDeviceBindingCredential::from_bytes(&with_trailing).is_err());

    // Legacy `bba-mls-cred-v1\0` wire payload MUST be rejected (v2 compact format only).
    let mut v1_wire = b"bba-mls-cred-v1\0".to_vec();
    v1_wire.extend_from_slice(&101u64.to_be_bytes());
    v1_wire.extend_from_slice(&202u64.to_be_bytes());
    v1_wire.extend_from_slice(&(alice_device.public_key_bytes().len() as u32).to_be_bytes());
    v1_wire.extend_from_slice(alice_device.public_key_bytes());
    v1_wire.extend_from_slice(&(tampered.binding_signature.len() as u32).to_be_bytes());
    v1_wire.extend_from_slice(&tampered.binding_signature);
    assert!(MlsDeviceBindingCredential::from_bytes(&v1_wire).is_err());

    // Direct helper roundtrip also matches.
    let direct = build_bound_mls_credential_v2(7, 8, &alice_device, &leaf_pk).unwrap();
    assert!(
        verify_bound_mls_credential(
            direct.identity(),
            7,
            8,
            alice_device.public_key_bytes(),
            &leaf_pk
        )
        .is_ok()
    );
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
        "https://[not-an-ipv6]/path",
        "https://[::1/inject]/path",
        "https://-badlabel.example.org/path",
        "https://bad..example.org/path",
        "javascript:alert(1)",
        "file:///etc/passwd",
    ];
    for bad in bad_urls {
        assert!(
            normalize_canonical_url(bad).is_none(),
            "canonical URL validator must reject: {bad:?}"
        );
        assert!(
            bba_crypto::canonical_url_host_and_sha384_hex(bad).is_none(),
            "host/digest projector must reject invalid URL: {bad:?}"
        );
    }

    // Slash-only paths (`//`) must preserve the root `/` separator before `?query` so the
    // authority host never captures `?page=2`.
    let norm_double_slash =
        normalize_canonical_url("https://Example.ORG//?page=2&utm_source=test").unwrap();
    assert_eq!(norm_double_slash, "https://example.org/?page=2");
    let (host, digest_hex) = bba_crypto::canonical_url_host_and_sha384_hex(
        "https://Example.ORG//?page=2&utm_source=test",
    )
    .unwrap();
    assert_eq!(host, "example.org");
    assert_eq!(digest_hex.len(), 96);
    assert!(
        digest_hex
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    );
    let expected_digest = bba_crypto::sha384(b"https://example.org/?page=2");
    let mut expected_hex = String::with_capacity(96);
    for b in expected_digest {
        use std::fmt::Write as _;
        let _ = write!(&mut expected_hex, "{b:02x}");
    }
    assert_eq!(digest_hex, expected_hex);

    // Valid IPv6 bracketed literal with port extracts only the bracketed IPv6 literal.
    let (ipv6_host, ipv6_digest) =
        bba_crypto::canonical_url_host_and_sha384_hex("https://[2001:DB8::1]:8443/v1/doc?a=1")
            .unwrap();
    assert_eq!(ipv6_host, "[2001:db8::1]");
    assert_eq!(ipv6_digest.len(), 96);
    assert!(bba_crypto::is_valid_canonical_url_host("[2001:db8::1]"));
    assert!(!bba_crypto::is_valid_canonical_url_host("[not-an-ipv6]"));
    assert!(!bba_crypto::is_valid_canonical_url_host("example.org/path"));
    assert!(!bba_crypto::is_valid_canonical_url_host("example.org?q=1"));
}
