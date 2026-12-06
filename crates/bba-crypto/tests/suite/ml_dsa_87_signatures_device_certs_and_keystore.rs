use bba_crypto::{
    canonical_url_sha384, hmac_sha384, normalize_canonical_url, open_keystore, seal_keystore,
    verify_device_auth_cert, verify_envelope, DeviceAuthRequest, DeviceKeyMaterial, RootIdentity,
    ML_DSA_87_PUBLIC_KEY_BYTES, ML_DSA_87_SIGNATURE_BYTES,
};
use bba_proto::CipherSuiteId;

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
}
