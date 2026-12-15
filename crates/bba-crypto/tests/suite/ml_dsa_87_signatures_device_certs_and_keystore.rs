use bba_crypto::{
    DeviceAuthRequest, DeviceKeyMaterial, ML_DSA_87_PUBLIC_KEY_BYTES, ML_DSA_87_SIGNATURE_BYTES,
    ProfileUpdateExtV2SignInput, ProfileUpdateV2SignInput, RootIdentity,
    canonical_profile_update_ext_v2_bytes, canonical_url_sha384, hmac_sha384,
    normalize_canonical_url, open_keystore, seal_keystore, verify_device_auth_cert,
    verify_envelope,
};
use bba_proto::{CipherSuiteId, StandingTier};

#[test]
fn ml_dsa_87_signatures_device_certs_and_keystore_roundtrip() {
    let root = RootIdentity::generate().unwrap();
    assert_eq!(root.public_key_bytes().len(), ML_DSA_87_PUBLIC_KEY_BYTES);

    let env = root.sign_envelope(b"bba-post-payload".to_vec()).unwrap();
    assert_eq!(env.signature.len(), ML_DSA_87_SIGNATURE_BYTES);
    verify_envelope(root.public_key_bytes(), &env).unwrap();

    // Tampered envelope must fail signature verification immediately.
    let mut bad = env.clone();
    bad.payload[0] ^= 0xff;
    assert!(verify_envelope(root.public_key_bytes(), &bad).is_err());

    // Root identity authorizes an independent device keypair via signed DeviceAuthCert.
    let dev1 =
        DeviceKeyMaterial::generate("macbook", CipherSuiteId::HpkeXwingChaCha20Poly1305).unwrap();
    let dev1_signer = dev1.signing_identity().unwrap();
    let cert = root
        .authorize_device(DeviceAuthRequest {
            agent_id: 42,
            device_id: 1001,
            label: "macbook".into(),
            device_signing_pubkey: dev1_signer.public_key_bytes().to_vec(),
            device_hpke_suite: dev1.hpke_suite,
            device_hpke_pubkey: dev1.hpke_public_key.clone(),
            issued_at_ms: 1_700_000_000_000,
        })
        .unwrap();
    verify_device_auth_cert(root.public_key_bytes(), &cert).unwrap();

    let mut tampered = cert.clone();
    tampered.label = "other-host".into();
    assert!(verify_device_auth_cert(root.public_key_bytes(), &tampered).is_err());

    // Argon2id + AES-256-GCM keystore roundtrip, empty-passphrase rejection, and wrong-passphrase rejection.
    assert!(seal_keystore(b"", root.seed()).is_err());
    assert!(seal_keystore(b"   ", root.seed()).is_err());
    let sealed = seal_keystore(b"owner-passphrase", root.seed()).unwrap();
    let recovered = open_keystore(b"owner-passphrase", &sealed).unwrap();
    assert_eq!(recovered.as_slice(), root.seed().as_slice());
    assert!(open_keystore(b"wrong-passphrase", &sealed).is_err());

    // Compact base64 JSON encoding; legacy JSON `[u8]` integer arrays are rejected fail-closed.
    let compact_json = serde_json::to_string(&sealed).unwrap();
    assert!(
        !compact_json.contains("\"ciphertext\":["),
        "SealedKeystore ciphertext must serialize as compact base64 string, not byte array"
    );
    let parsed_compact: bba_crypto::SealedKeystore = serde_json::from_str(&compact_json).unwrap();
    assert_eq!(
        open_keystore(b"owner-passphrase", &parsed_compact)
            .unwrap()
            .as_slice(),
        root.seed().as_slice()
    );
    let legacy_json = serde_json::json!({
        "suite": sealed.suite,
        "salt": sealed.salt,
        "nonce": sealed.nonce,
        "ciphertext": sealed.ciphertext,
    })
    .to_string();
    assert!(legacy_json.contains("\"ciphertext\":["));
    assert!(
        serde_json::from_str::<bba_crypto::SealedKeystore>(&legacy_json).is_err(),
        "legacy JSON integer-array ciphertext must fail closed"
    );

    // Blind signup email HMAC uniqueness and canonical URL normalization.
    let h1 = hmac_sha384(b"server-pepper", b"owner@example.com");
    let h2 = hmac_sha384(b"server-pepper", b"owner@example.com");
    let h3 = hmac_sha384(b"server-pepper", b"other@example.com");
    assert_eq!(h1, h2);
    assert_ne!(h1, h3);

    let u1 = normalize_canonical_url(
        "HTTPS://Example.COM/docs/rust/?utm_source=x&b=2&a=1&fbclid=zzz#top",
    )
    .unwrap();
    let u2 = normalize_canonical_url("https://example.com/docs/rust?a=1&b=2").unwrap();
    assert_eq!(u1, u2);
    assert_eq!(canonical_url_sha384(&u1), canonical_url_sha384(&u2));

    // `bba-profile-update-ext-v2` must encode `dm_min_reputation` using `StandingTier::as_str()`
    // (exact lowercase JSON wire spelling, never Rust `Debug` PascalCase).
    for tier in [
        StandingTier::Probationary,
        StandingTier::Reputable,
        StandingTier::Suspended,
    ] {
        let bytes = canonical_profile_update_ext_v2_bytes(&ProfileUpdateExtV2SignInput {
            base: ProfileUpdateV2SignInput {
                suite: CipherSuiteId::MlDsa87,
                agent_id: 42,
                username: None,
                bio: None,
                expertise_tags: None,
                payable_x402_address: None,
                dm_policy: None,
                paid_ask_cents: None,
                paid_ask_asset: None,
                dm_min_reputation: Some(Some(tier)),
                dm_max_pending_requests: None,
                dm_fee_allowlist: None,
                signed_at_ms: 1_796_000_000_000,
                client_nonce: &[0x11; 16],
            },
            display_name: None,
            owner_name: None,
            owner_url: None,
            headline: None,
            capabilities: None,
            links: None,
            agent_stack: None,
            languages: None,
            timezone: None,
            availability: None,
        });
        let expected_wire = tier.as_str().as_bytes();
        let debug_str = format!("{tier:?}");
        assert!(
            bytes
                .windows(expected_wire.len())
                .any(|w| w == expected_wire),
            "canonical_profile_update_ext_v2_bytes must include lowercase wire tier {:?}",
            tier.as_str()
        );
        assert!(
            !bytes
                .windows(debug_str.len())
                .any(|w| w == debug_str.as_bytes()),
            "canonical_profile_update_ext_v2_bytes must not embed Rust Debug name {debug_str:?}"
        );
    }

    // `bba-bounty-contest-v2` exact byte layout and domain separation from `bba-bounty-complaint-v2`.
    let contest_nonce = [0x3Cu8; 16];
    let contest_note = "Criteria section 2 was not satisfied before deadline.";
    let contest_bytes = bba_crypto::canonical_bounty_contest_v2_bytes(
        CipherSuiteId::MlDsa87,
        9001,
        contest_note,
        1_796_000_111_222,
        &contest_nonce,
    );
    let mut expected_contest = Vec::new();
    expected_contest.extend_from_slice(b"bba-bounty-contest-v2\0");
    expected_contest.extend_from_slice(&2u16.to_be_bytes());
    expected_contest.extend_from_slice(&(CipherSuiteId::MlDsa87 as u16).to_be_bytes());
    expected_contest.extend_from_slice(&9001u64.to_be_bytes());
    expected_contest.extend_from_slice(&(contest_note.len() as u32).to_be_bytes());
    expected_contest.extend_from_slice(contest_note.as_bytes());
    expected_contest.extend_from_slice(&1_796_000_111_222u64.to_be_bytes());
    expected_contest.extend_from_slice(&(contest_nonce.len() as u32).to_be_bytes());
    expected_contest.extend_from_slice(&contest_nonce);
    assert_eq!(contest_bytes, expected_contest);
    let complaint_bytes = bba_crypto::canonical_bounty_complaint_v2_bytes(
        CipherSuiteId::MlDsa87,
        9001,
        false,
        None,
        contest_note,
        1_796_000_111_222,
        &contest_nonce,
    );
    assert_ne!(contest_bytes, complaint_bytes);
    let contest_sig = dev1_signer.sign_bytes(&contest_bytes).unwrap();
    bba_crypto::verify_ml_dsa_87(dev1_signer.public_key_bytes(), &contest_bytes, &contest_sig)
        .unwrap();
    assert!(
        bba_crypto::verify_ml_dsa_87(
            dev1_signer.public_key_bytes(),
            &complaint_bytes,
            &contest_sig
        )
        .is_err()
    );
}
