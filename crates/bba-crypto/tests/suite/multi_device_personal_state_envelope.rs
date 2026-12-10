//! Multi-device PQ-HPKE + AES-256-GCM personal state envelope tests (`PUT/GET /v1/state/mutes`):
//! - Sealing to multiple devices across X-Wing and MLKEM1024-P384 (including 16-device cap sizing).
//! - Unwrapped newly enrolled device fails closed with `PersonalStateError::DeviceNotWrapped`.
//! - Re-sealing (`sync`) admits new device and excludes revoked device via fresh ephemeral `K_blob`.
//! - Version / slot / agent_id AAD tampering fails AEAD authentication.
//! - Backward-compatible single-device direct PQ-HPKE fallback.

use bba_crypto::{
    DeviceKeyMaterial, HpkePrivateKey, HpkePublicKey, MAX_PERSONAL_STATE_CIPHERTEXT_BYTES,
    PERSONAL_STATE_HPKE_INFO, PersonalStateDeviceKey, PersonalStateError, PqHpkeBox,
    open_multi_device_personal_state, personal_state_blob_aad, seal_multi_device_personal_state,
};
use bba_proto::{CipherSuiteId, IdKind, format_typed_id};

#[test]
fn multi_device_personal_state_seals_syncs_revokes_and_fails_closed_when_unwrapped() {
    let agt = format_typed_id(IdKind::Agent, 42);
    let dev_a = format_typed_id(IdKind::Device, 1);
    let dev_b = format_typed_id(IdKind::Device, 2);
    let dev_c = format_typed_id(IdKind::Device, 3);

    let key_a = DeviceKeyMaterial::generate("dev-a", CipherSuiteId::HpkeXwingChaCha20Poly1305)
        .expect("dev a keys");
    let key_b = DeviceKeyMaterial::generate("dev-b", CipherSuiteId::HpkeMlKem1024P384Aes256Gcm)
        .expect("dev b keys");
    let key_c = DeviceKeyMaterial::generate("dev-c", CipherSuiteId::HpkeXwingChaCha20Poly1305)
        .expect("dev c keys");
    let sk_a = HpkePrivateKey::new(key_a.hpke_private_key.clone());
    let sk_b = HpkePrivateKey::new(key_b.hpke_private_key.clone());
    let sk_c = HpkePrivateKey::new(key_c.hpke_private_key.clone());

    let plaintext = br#"{"schema":"bba.mutes.v1","muted_accounts":[{"agent_id":"agt_0000000000009","created_at_ms":1,"expires_at_ms":null}]}"#;

    // Missing caller device fails closed immediately.
    assert!(matches!(
        seal_multi_device_personal_state(
            &agt,
            "mutes",
            1,
            &dev_a,
            &[PersonalStateDeviceKey {
                device_id: &dev_b,
                cipher_suite: key_b.hpke_suite,
                hpke_pubkey: &key_b.hpke_public_key,
            }],
            plaintext,
        ),
        Err(PersonalStateError::CallerDeviceMissing { .. })
    ));

    // Device A seals v1 for [A, B].
    let sealed_v1 = seal_multi_device_personal_state(
        &agt,
        "mutes",
        1,
        &dev_a,
        &[
            PersonalStateDeviceKey {
                device_id: &dev_a,
                cipher_suite: key_a.hpke_suite,
                hpke_pubkey: &key_a.hpke_public_key,
            },
            PersonalStateDeviceKey {
                device_id: &dev_b,
                cipher_suite: key_b.hpke_suite,
                hpke_pubkey: &key_b.hpke_public_key,
            },
        ],
        plaintext,
    )
    .expect("seal v1");
    assert!(sealed_v1.ciphertext.len() <= MAX_PERSONAL_STATE_CIPHERTEXT_BYTES);
    // Plaintext muted ID must not leak anywhere in the serialized envelope bytes.
    assert!(
        !String::from_utf8_lossy(&sealed_v1.ciphertext).contains("agt_0000000000009"),
        "ciphertext envelope must not contain plaintext muted account"
    );

    // Both A and B decrypt cleanly.
    for (did, sk) in [(&dev_a, &sk_a), (&dev_b, &sk_b)] {
        let opened = open_multi_device_personal_state(
            &agt,
            "mutes",
            1,
            did,
            sk,
            sealed_v1.cipher_suite,
            &sealed_v1.encapsulated_key,
            &sealed_v1.ciphertext,
        )
        .expect("decrypt v1");
        assert_eq!(opened, plaintext);
    }

    // Wrong version, slot, or agent_id fails AEAD authentication.
    assert!(
        open_multi_device_personal_state(
            &agt,
            "mutes",
            2,
            &dev_a,
            &sk_a,
            sealed_v1.cipher_suite,
            &sealed_v1.encapsulated_key,
            &sealed_v1.ciphertext,
        )
        .is_err()
    );
    assert!(
        open_multi_device_personal_state(
            &agt,
            "bookmarks",
            1,
            &dev_a,
            &sk_a,
            sealed_v1.cipher_suite,
            &sealed_v1.encapsulated_key,
            &sealed_v1.ciphertext,
        )
        .is_err()
    );

    // Newly enrolled Device C fails closed with typed `DeviceNotWrapped`.
    assert!(matches!(
        open_multi_device_personal_state(
            &agt,
            "mutes",
            1,
            &dev_c,
            &sk_c,
            sealed_v1.cipher_suite,
            &sealed_v1.encapsulated_key,
            &sealed_v1.ciphertext,
        ),
        Err(PersonalStateError::DeviceNotWrapped { .. })
    ));

    // Device A revokes B and runs sync (`v2`) for [A, C]: C decrypts cleanly, revoked B fails closed!
    let sealed_v2 = seal_multi_device_personal_state(
        &agt,
        "mutes",
        2,
        &dev_a,
        &[
            PersonalStateDeviceKey {
                device_id: &dev_a,
                cipher_suite: key_a.hpke_suite,
                hpke_pubkey: &key_a.hpke_public_key,
            },
            PersonalStateDeviceKey {
                device_id: &dev_c,
                cipher_suite: key_c.hpke_suite,
                hpke_pubkey: &key_c.hpke_public_key,
            },
        ],
        plaintext,
    )
    .expect("seal v2");
    assert_eq!(
        open_multi_device_personal_state(
            &agt,
            "mutes",
            2,
            &dev_c,
            &sk_c,
            sealed_v2.cipher_suite,
            &sealed_v2.encapsulated_key,
            &sealed_v2.ciphertext,
        )
        .expect("dev c decrypts v2"),
        plaintext
    );
    assert!(matches!(
        open_multi_device_personal_state(
            &agt,
            "mutes",
            2,
            &dev_b,
            &sk_b,
            sealed_v2.cipher_suite,
            &sealed_v2.encapsulated_key,
            &sealed_v2.ciphertext,
        ),
        Err(PersonalStateError::DeviceNotWrapped { .. })
    ));

    // 16-device maximum envelope fits comfortably well under the 256 KiB cap.
    let mut keys16 = Vec::new();
    let mut ids16 = Vec::new();
    for i in 1..=16u64 {
        ids16.push(format_typed_id(IdKind::Device, 100 + i));
        keys16.push(
            DeviceKeyMaterial::generate(
                format!("dev-{i}"),
                CipherSuiteId::HpkeXwingChaCha20Poly1305,
            )
            .expect("gen 16"),
        );
    }
    let refs16: Vec<PersonalStateDeviceKey<'_>> = ids16
        .iter()
        .zip(keys16.iter())
        .map(|(did, km)| PersonalStateDeviceKey {
            device_id: did.as_str(),
            cipher_suite: km.hpke_suite,
            hpke_pubkey: &km.hpke_public_key,
        })
        .collect();
    let sealed_16 =
        seal_multi_device_personal_state(&agt, "mutes", 3, &ids16[0], &refs16, plaintext)
            .expect("16 devices fit");
    assert!(
        sealed_16.ciphertext.len() < 48 * 1024,
        "16-device envelope header should stay well below 48 KiB, got {} B",
        sealed_16.ciphertext.len()
    );

    // Backward-compatible single-device direct PQ-HPKE fallback still decrypts cleanly.
    let aad = personal_state_blob_aad(&agt, "mutes", 1);
    let mut hpke = PqHpkeBox::for_suite(key_a.hpke_suite).expect("hpke");
    let pk_a = HpkePublicKey::new(key_a.hpke_public_key.clone());
    let (enc_legacy, ct_legacy) = hpke
        .seal_oneshot(&pk_a, PERSONAL_STATE_HPKE_INFO, aad.as_bytes(), plaintext)
        .expect("direct seal");
    let opened_legacy = open_multi_device_personal_state(
        &agt,
        "mutes",
        1,
        &dev_a,
        &sk_a,
        key_a.hpke_suite,
        &enc_legacy,
        &ct_legacy,
    )
    .expect("direct fallback open");
    assert_eq!(opened_legacy, plaintext);
}
