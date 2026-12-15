//! Unit verification of PQ-HPKE (`MLKEM1024-P384`) backup DEK wrapping, canonical backup manifest
//! ML-DSA-87 signing, and Root-signed revocation/recovery proof verification (`bba-device-revoke-v1`
//! and `bba-device-recover-replace-v2`).

use bba_crypto::{
    BackupManifestSignInput, PROTOCOL_VERSION, PqHpkeBox, RevocationLogSignInput, RootIdentity,
    Sha384Hasher, aes256_gcm_open, aes256_gcm_seal_with_nonce, canonical_backup_manifest_v1_bytes,
    canonical_device_recover_replace_v2_bytes, canonical_device_revoke_bytes,
    canonical_revocation_log_v1_bytes, hmac_sha256, open_backup_dek, seal_backup_dek, sha256,
    verify_ml_dsa_87, verify_revocation_proof_payload,
};
use bba_proto::CipherSuiteId;

#[test]
fn backup_dek_pq_hpke_roundtrip_and_aad_binding() {
    let mut hpke = PqHpkeBox::mlkem1024_p384();
    let (sk, pk) = hpke.generate_keypair().unwrap();
    let (other_sk, _other_pk) = hpke.generate_keypair().unwrap();
    let dek = [0xA5u8; 32];

    let (ek, wk) = seal_backup_dek(pk.as_slice(), "evt_0000000000010", &dek).unwrap();
    let opened = open_backup_dek(&ek, &sk, "evt_0000000000010", &wk).unwrap();
    assert_eq!(*opened, dek);

    // Wrong snapshot_id AAD must fail closed.
    assert!(open_backup_dek(&ek, &sk, "evt_0000000000011", &wk).is_err());
    // Wrong offline private key must fail closed.
    assert!(open_backup_dek(&ek, &other_sk, "evt_0000000000010", &wk).is_err());
    // Bit-flipped wrapped key must fail closed.
    let mut bad_wk = wk;
    bad_wk[0] ^= 0x01;
    assert!(open_backup_dek(&ek, &sk, "evt_0000000000010", &bad_wk).is_err());
}

#[test]
fn backup_chunk_aead_and_streaming_sha384_and_sigv4_primitives() {
    let key = [0x33u8; 32];
    let nonce = [0x01, 0x02, 0x03, 0x04, 0, 0, 0, 0, 0, 0, 0, 7];
    let aad = b"bba:backup:v1:evt_0000000000010:chunk:7:final:0";
    let pt = b"compressed fjall backup chunk payload";

    let ct = aes256_gcm_seal_with_nonce(&key, &nonce, aad, pt).unwrap();
    assert_eq!(aes256_gcm_open(&key, &nonce, aad, &ct).unwrap(), pt);
    // Changing `final:0` -> `final:1` AAD must fail closed.
    let bad_aad = b"bba:backup:v1:evt_0000000000010:chunk:7:final:1";
    assert!(aes256_gcm_open(&key, &nonce, bad_aad, &ct).is_err());

    let mut hasher = Sha384Hasher::new();
    hasher.update(b"hello ");
    hasher.update(b"world");
    assert_eq!(hasher.finish(), bba_crypto::sha384(b"hello world"));

    // RFC 4231 / FIPS 180-4 empty-input SHA-256 and HMAC-SHA-256 sanity checks.
    assert_eq!(
        sha256(b""),
        [
            0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f,
            0xb9, 0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b,
            0x78, 0x52, 0xb8, 0x55
        ]
    );
    let mac_a = hmac_sha256(b"key", b"data");
    let mac_b = hmac_sha256(b"key", b"data");
    let mac_c = hmac_sha256(b"key", b"datb");
    assert_eq!(mac_a, mac_b);
    assert_ne!(mac_a, mac_c);
}

#[test]
fn revocation_proof_and_canonical_manifest_signing_verify_and_reject_tamper() {
    let root = RootIdentity::generate().unwrap();
    let other_root = RootIdentity::generate().unwrap();
    let server = RootIdentity::generate().unwrap();

    // 1. `revoke_v1` proof verification.
    let revoke_payload = canonical_device_revoke_bytes(
        PROTOCOL_VERSION,
        CipherSuiteId::MlDsa87,
        42,
        99,
        1_750_000_000_000,
    );
    let revoke_sig = root.sign_bytes(&revoke_payload).unwrap();
    verify_revocation_proof_payload(
        "revoke_v1",
        42,
        99,
        root.public_key_bytes(),
        &revoke_payload,
        &revoke_sig,
    )
    .unwrap();
    // Wrong device_id / agent_id / root key / source must fail closed.
    assert!(
        verify_revocation_proof_payload(
            "revoke_v1",
            42,
            100,
            root.public_key_bytes(),
            &revoke_payload,
            &revoke_sig
        )
        .is_err()
    );
    assert!(
        verify_revocation_proof_payload(
            "revoke_v1",
            43,
            99,
            root.public_key_bytes(),
            &revoke_payload,
            &revoke_sig
        )
        .is_err()
    );
    assert!(
        verify_revocation_proof_payload(
            "revoke_v1",
            42,
            99,
            other_root.public_key_bytes(),
            &revoke_payload,
            &revoke_sig
        )
        .is_err()
    );
    assert!(
        verify_revocation_proof_payload(
            "recover_replace_v2",
            42,
            99,
            root.public_key_bytes(),
            &revoke_payload,
            &revoke_sig
        )
        .is_err()
    );
    // `revoke_v1` requires strictly `PROTOCOL_VERSION` (1); v2 fails closed.
    let revoke_v2_payload = canonical_device_revoke_bytes(
        2,
        CipherSuiteId::MlDsa87,
        42,
        99,
        1_750_000_000_000,
    );
    let revoke_v2_sig = root.sign_bytes(&revoke_v2_payload).unwrap();
    assert!(
        verify_revocation_proof_payload(
            "revoke_v1",
            42,
            99,
            root.public_key_bytes(),
            &revoke_v2_payload,
            &revoke_v2_sig,
        )
        .is_err()
    );

    // 2. `recover_replace_v2` proof verification.
    let recover_payload = canonical_device_recover_replace_v2_bytes(
        CipherSuiteId::MlDsa87,
        42,
        "ch_abc123",
        &[0x55u8; 32],
        "laptop-replacement",
        &[0x11u8; 64],
        CipherSuiteId::HpkeMlKem1024P384Aes256Gcm,
        &[0x22u8; 64],
        Some(99),
    );
    let recover_sig = root.sign_bytes(&recover_payload).unwrap();
    verify_revocation_proof_payload(
        "recover_replace_v2",
        42,
        99,
        root.public_key_bytes(),
        &recover_payload,
        &recover_sig,
    )
    .unwrap();
    assert!(
        verify_revocation_proof_payload(
            "recover_replace_v2",
            42,
            100,
            root.public_key_bytes(),
            &recover_payload,
            &recover_sig
        )
        .is_err()
    );

    // 3. Canonical manifest & revocation log ML-DSA-87 server signatures.
    let manifest_bytes = canonical_backup_manifest_v1_bytes(&BackupManifestSignInput {
        schema_version: 19,
        snapshot_id: "evt_0000000000001",
        snapshot_ts_ms: 1_750_000_000_000,
        total_records: 123,
        chunk_count: 1,
        ciphertext_sha384_hex: &"aa".repeat(48),
        nonce_prefix: &[1, 2, 3, 4],
        dek_cipher_suite: CipherSuiteId::HpkeMlKem1024P384Aes256Gcm,
        dek_encapsulated_key: b"ek",
        dek_wrapped_key: b"wk",
        min_revocation_seq: 0,
        server_key_id: "srv-1",
    });
    let manifest_sig = server.sign_bytes(&manifest_bytes).unwrap();
    verify_ml_dsa_87(server.public_key_bytes(), &manifest_bytes, &manifest_sig).unwrap();

    let rev_log_bytes = canonical_revocation_log_v1_bytes(&RevocationLogSignInput {
        seq: 1,
        prev_sha384_hex: &"00".repeat(48),
        agent_id: "agt_000000000001a",
        device_id: "dev_000000000002z",
        revoked_at_ms: 1_750_000_000_000,
        source: "revoke_v1",
        root_pubkey: root.public_key_bytes(),
        proof_payload: &revoke_payload,
        root_signature: &revoke_sig,
        server_key_id: "srv-1",
    });
    let rev_log_sig = server.sign_bytes(&rev_log_bytes).unwrap();
    verify_ml_dsa_87(server.public_key_bytes(), &rev_log_bytes, &rev_log_sig).unwrap();
}
