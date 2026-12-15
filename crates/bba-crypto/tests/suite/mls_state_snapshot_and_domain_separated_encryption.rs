use bba_crypto::{
    CryptoError, ExpectedMlsDeviceIdentity, MlsAgentClient, RootIdentity, open_inbox_recovery,
    open_keystore, open_mls_state, seal_inbox_recovery, seal_keystore, seal_mls_state,
};

#[test]
fn mls_state_encryption_domain_separates_from_keystore_and_roundtrips_openmls_snapshot() {
    let pass = b"strong-mls-state-passphrase-2026";
    let payload = b"opaque-mls-state-payload-sentinel";

    // 1. Domain separation: `seal_mls_state` (`aad = b"bba-mls-state-v1"`),
    //    `seal_keystore` (`aad = b"bba-keystore-v1"`), and `seal_inbox_recovery`
    //    (`aad = b"bba-inbox-filtered-recovery-v1"`) MUST reject cross-file substitution!
    let sealed_mls = seal_mls_state(pass, payload).expect("seal mls state");
    let sealed_ks = seal_keystore(pass, payload).expect("seal keystore");
    let sealed_rec = seal_inbox_recovery(pass, payload).expect("seal inbox recovery");
    assert_eq!(
        open_mls_state(pass, &sealed_mls).expect("open mls state"),
        payload
    );
    assert_eq!(
        open_keystore(pass, &sealed_ks).expect("open keystore"),
        payload
    );
    assert_eq!(
        open_inbox_recovery(pass, &sealed_rec).expect("open inbox recovery"),
        payload
    );
    assert!(
        matches!(open_keystore(pass, &sealed_mls), Err(CryptoError::AeadOpen)),
        "keystore opener must refuse mls-state ciphertext due to domain-separated AAD"
    );
    assert!(
        matches!(open_mls_state(pass, &sealed_ks), Err(CryptoError::AeadOpen)),
        "mls-state opener must refuse keystore ciphertext due to domain-separated AAD"
    );
    assert!(
        matches!(
            open_inbox_recovery(pass, &sealed_mls),
            Err(CryptoError::AeadOpen)
        ),
        "inbox-recovery opener must refuse mls-state ciphertext due to domain-separated AAD"
    );
    assert!(
        matches!(
            open_inbox_recovery(pass, &sealed_ks),
            Err(CryptoError::AeadOpen)
        ),
        "inbox-recovery opener must refuse keystore ciphertext due to domain-separated AAD"
    );
    assert!(
        matches!(
            open_mls_state(pass, &sealed_rec),
            Err(CryptoError::AeadOpen)
        ),
        "mls-state opener must refuse inbox-recovery ciphertext due to domain-separated AAD"
    );
    assert!(
        matches!(open_keystore(pass, &sealed_rec), Err(CryptoError::AeadOpen)),
        "keystore opener must refuse inbox-recovery ciphertext due to domain-separated AAD"
    );
    assert!(matches!(
        seal_mls_state(b"   ", payload),
        Err(CryptoError::EmptyPassphrase)
    ));
    assert!(matches!(
        seal_inbox_recovery(b"   ", payload),
        Err(CryptoError::EmptyPassphrase)
    ));

    // 2. Full OpenMLS snapshot round-trip across process restart:
    //    Alice & Bob create/join a CNSA 2.0 Level-5 group, serialize BOTH snapshots via Postcard
    //    inside `seal_mls_state`, restore on fresh `MlsAgentClient` instances, verify cross-device
    //    identity refusal, continue encrypting/decrypting seamlessly, advance epoch, and confirm
    //    `max_past_epochs(0)` refuses pre-advance epoch ciphertexts!
    let alice_dev = RootIdentity::generate().expect("alice dev");
    let bob_dev = RootIdentity::generate().expect("bob dev");
    let eve_dev = RootIdentity::generate().expect("eve dev");
    let alice_id = 1001u64;
    let alice_dev_id = 2001u64;
    let bob_id = 1002u64;
    let bob_dev_id = 2002u64;

    let mut alice = MlsAgentClient::new_bound(alice_id, alice_dev_id, &alice_dev).expect("alice");
    let bob = MlsAgentClient::new_bound(bob_id, bob_dev_id, &bob_dev).expect("bob");

    let bob_kp = bob.create_key_package_bytes(false).expect("bob kp");
    let mut alice_group = alice.create_group_for_ds().expect("alice group");
    let gid = alice_group.group_id().as_slice().to_vec();

    // Persist Bob's snapshot BEFORE Welcome arrives to verify unconsumed KeyPackage private keys
    // survive restart!
    let bob_snap_pre = bob.export_snapshot().expect("bob snap pre");
    let bob_enc = seal_mls_state(
        pass,
        &postcard::to_allocvec(&bob_snap_pre).expect("encode bob pre"),
    )
    .expect("seal bob pre");

    let staged_add = alice
        .stage_add_members_from_key_package_bytes(
            &mut alice_group,
            &[(
                bob_kp.as_slice(),
                &ExpectedMlsDeviceIdentity {
                    agent_id: bob_id,
                    device_id: bob_dev_id,
                    device_signing_pubkey: bob_dev.public_key_bytes().to_vec(),
                },
            )],
        )
        .expect("stage add bob");
    alice
        .merge_pending_commit(&mut alice_group)
        .expect("merge add bob");

    let ep1_msg = alice
        .encrypt_application_bytes(&mut alice_group, b"epoch-1 message before restart")
        .expect("encrypt ep1");
    let ep1_doc_key_alice = alice
        .derive_living_doc_key(&alice_group, 777, "state.md")
        .expect("alice doc key ep1");

    // Persist Alice's post-Add snapshot & restore BOTH Alice and Bob from encrypted blobs!
    let alice_snap = alice.export_snapshot().expect("alice snap");
    let alice_enc = seal_mls_state(
        pass,
        &postcard::to_allocvec(&alice_snap).expect("encode alice"),
    )
    .expect("seal alice");

    // Cross-device restoration MUST fail closed (`MlDsaVerify`)!
    let alice_snap_dec: bba_crypto::PersistedMlsClientSnapshot =
        postcard::from_bytes(&open_mls_state(pass, &alice_enc).expect("open alice"))
            .expect("decode alice");
    assert!(
        MlsAgentClient::from_bound_snapshot(alice_id, alice_dev_id, &eve_dev, &alice_snap_dec)
            .is_err(),
        "restoring Alice's MLS snapshot under a different device signing key MUST fail closed"
    );
    assert!(
        MlsAgentClient::from_bound_snapshot(bob_id, bob_dev_id, &bob_dev, &alice_snap_dec).is_err(),
        "restoring Alice's MLS snapshot under Bob's identity MUST fail closed"
    );

    let alice_restored =
        MlsAgentClient::from_bound_snapshot(alice_id, alice_dev_id, &alice_dev, &alice_snap_dec)
            .expect("restore alice");
    let mut alice_group_restored = alice_restored
        .load_group(&gid)
        .expect("load alice group")
        .expect("alice group present");
    assert_eq!(alice_group_restored.epoch().as_u64(), 1);
    assert_eq!(
        alice_restored
            .derive_living_doc_key(&alice_group_restored, 777, "state.md")
            .expect("alice restored doc key"),
        ep1_doc_key_alice
    );

    let bob_snap_dec: bba_crypto::PersistedMlsClientSnapshot =
        postcard::from_bytes(&open_mls_state(pass, &bob_enc).expect("open bob"))
            .expect("decode bob");
    let mut bob_restored =
        MlsAgentClient::from_bound_snapshot(bob_id, bob_dev_id, &bob_dev, &bob_snap_dec)
            .expect("restore bob");
    let resolver = |aid: u64, did: u64| -> Option<Vec<u8>> {
        if aid == alice_id && did == alice_dev_id {
            Some(alice_dev.public_key_bytes().to_vec())
        } else if aid == bob_id && did == bob_dev_id {
            Some(bob_dev.public_key_bytes().to_vec())
        } else {
            None
        }
    };
    let mut bob_group = bob_restored
        .join_from_welcome_bytes(
            &staged_add.welcome_bytes,
            Some(&staged_add.ratchet_tree_bytes),
            resolver,
        )
        .expect("bob join after restart")
        .into_group()
        .expect("fresh group");
    let dec = bob_restored
        .decrypt_application_with_sender_bytes(&mut bob_group, &ep1_msg)
        .expect("bob decrypt ep1");
    assert_eq!(dec.plaintext, b"epoch-1 message before restart");
    assert_eq!(dec.sender_device, Some((alice_id, alice_dev_id)));
    assert_eq!(
        bob_restored
            .derive_living_doc_key(&bob_group, 777, "state.md")
            .expect("bob doc key ep1"),
        ep1_doc_key_alice
    );

    // Advance epoch 1 -> 2 (empty update commit) and verify `max_past_epochs(0)` rejects epoch-1
    // ciphertext after restart!
    let ep1_late_msg = alice_restored
        .encrypt_application_bytes(&mut alice_group_restored, b"late ep1 message")
        .expect("encrypt late ep1");
    let staged_upd = alice_restored
        .stage_remove_device_leaves_bytes(&mut alice_group_restored, &[])
        .expect("stage ep2 update");
    alice_restored
        .merge_pending_commit(&mut alice_group_restored)
        .expect("merge ep2");
    bob_restored
        .merge_commit_bytes(&mut bob_group, &staged_upd.commit_bytes, resolver)
        .expect("bob merge ep2");
    assert_eq!(bob_group.epoch().as_u64(), 2);

    // Export & restore Bob at epoch 2, then confirm epoch-1 ciphertext is refused (forward secrecy)
    // while epoch-2 ciphertext succeeds!
    let bob_snap_ep2 = bob_restored.export_snapshot().expect("bob snap ep2");
    let bob_ep2 = MlsAgentClient::from_bound_snapshot(bob_id, bob_dev_id, &bob_dev, &bob_snap_ep2)
        .expect("restore bob ep2");
    let mut bob_group_ep2 = bob_ep2
        .load_group(&gid)
        .expect("load bob ep2")
        .expect("bob group ep2");
    assert!(
        bob_ep2
            .decrypt_application_bytes(&mut bob_group_ep2, &ep1_late_msg)
            .is_err(),
        "max_past_epochs(0) must refuse decrypting pre-advance epoch-1 ciphertext"
    );
    let ep2_msg = alice_restored
        .encrypt_application_bytes(&mut alice_group_restored, b"epoch-2 message")
        .expect("encrypt ep2");
    assert_eq!(
        bob_ep2
            .decrypt_application_bytes(&mut bob_group_ep2, &ep2_msg)
            .expect("bob decrypt ep2"),
        b"epoch-2 message"
    );
}

#[test]
fn inbox_recovery_key_cache_reuses_key_rotates_salt_at_256_and_binds_passphrase_and_aad() {
    use bba_crypto::{
        InboxRecoveryKeyCache, MAX_CACHED_RECOVERY_WRITES_PER_SALT, open_inbox_recovery,
        open_inbox_recovery_cached, open_keystore, open_mls_state, seal_inbox_recovery,
        seal_inbox_recovery_cached,
    };
    use std::collections::HashSet;

    let pass_a = b"recovery-cache-pass-alpha";
    let pass_b = b"recovery-cache-pass-beta";

    // Cold open from a standard uncached `seal_inbox_recovery` populates cache with 1 derivation
    // and counts the existing on-disk ciphertext as invocation 1.
    let initial = seal_inbox_recovery(pass_a, b"initial-payload").expect("uncached seal");
    let mut cache = InboxRecoveryKeyCache::default();
    assert!(cache.cached_salt().is_none());
    assert_eq!(cache.kdf_derivations(), 0);

    let opened = open_inbox_recovery_cached(pass_a, &initial, Some(&mut cache)).expect("cold open");
    assert_eq!(opened, b"initial-payload");
    assert_eq!(cache.kdf_derivations(), 1);
    assert_eq!(cache.cached_salt(), Some(initial.salt));
    assert_eq!(cache.writes_with_current_salt(), 1);

    // Debug output must stay redacted (never leak key or digest material).
    let dbg = format!("{cache:?}");
    assert!(dbg.contains("warm: true") && !dbg.contains("pass_digest") && !dbg.contains("key:"));

    // Second open of the same salt must hit the warm cache with 0 extra Argon2id derivations.
    let opened2 =
        open_inbox_recovery_cached(pass_a, &initial, Some(&mut cache)).expect("warm open");
    assert_eq!(opened2, b"initial-payload");
    assert_eq!(cache.kdf_derivations(), 1);

    // Wrong passphrase must fail AEAD verification WITHOUT poisoning the valid cached key!
    assert!(open_inbox_recovery_cached(pass_b, &initial, Some(&mut cache)).is_err());
    assert_eq!(cache.cached_salt(), Some(initial.salt));
    assert_eq!(cache.writes_with_current_salt(), 1);
    let kdf_after_wrong = cache.kdf_derivations();
    // Subsequent valid open still hits the unpoisoned cache with 0 additional KDF calls!
    assert_eq!(
        open_inbox_recovery_cached(pass_a, &initial, Some(&mut cache)).expect("unpoisoned hit"),
        b"initial-payload"
    );
    assert_eq!(cache.kdf_derivations(), kdf_after_wrong);

    // 255 cached seals (invocations 2..=256) reuse the cached salt with 0 extra KDF calls,
    // produce strictly distinct 12-byte random GCM nonces, keep exact wire compatibility with
    // uncached `open_inbox_recovery`, and fail cross-domain AAD (`open_keystore`/`open_mls_state`).
    let mut nonces: HashSet<[u8; 12]> = HashSet::new();
    nonces.insert(initial.nonce);
    let mut last_sealed = initial.clone();
    for i in 2..=MAX_CACHED_RECOVERY_WRITES_PER_SALT {
        let payload = format!("cached-write-{i}");
        let sealed =
            seal_inbox_recovery_cached(pass_a, payload.as_bytes(), Some(&mut cache)).expect("seal");
        assert_eq!(sealed.salt, initial.salt);
        assert!(
            nonces.insert(sealed.nonce),
            "every cached seal MUST generate a fresh random 12-byte GCM nonce"
        );
        assert_eq!(cache.writes_with_current_salt(), i);
        assert_eq!(cache.kdf_derivations(), kdf_after_wrong);
        // Warm cached open verifies cleanly with 0 KDF calls.
        assert_eq!(
            open_inbox_recovery_cached(pass_a, &sealed, Some(&mut cache)).expect("warm reopen"),
            payload.as_bytes()
        );
        last_sealed = sealed;
    }
    assert_eq!(cache.kdf_derivations(), kdf_after_wrong);
    // Uncached `open_inbox_recovery` opens cached ciphertexts identically; cross-domain AAD fails.
    assert_eq!(
        open_inbox_recovery(pass_a, &last_sealed).expect("uncached open of cached seal"),
        format!("cached-write-{MAX_CACHED_RECOVERY_WRITES_PER_SALT}").as_bytes()
    );
    assert!(open_keystore(pass_a, &last_sealed).is_err());
    assert!(open_mls_state(pass_a, &last_sealed).is_err());

    // Write #257 MUST rotate to a fresh random 16-byte salt (1 Argon2id derivation) and reset count to 1.
    let rotated =
        seal_inbox_recovery_cached(pass_a, b"rotated-257", Some(&mut cache)).expect("rotate");
    assert_ne!(
        rotated.salt, initial.salt,
        "257th write must rotate to a fresh random salt"
    );
    assert_eq!(cache.writes_with_current_salt(), 1);
    assert_eq!(cache.kdf_derivations(), kdf_after_wrong + 1);
    assert_eq!(
        open_inbox_recovery(pass_a, &rotated).expect("uncached open rotated"),
        b"rotated-257"
    );

    // Changing passphrase rotates salt and re-derives rather than reusing pass_a's key.
    let sealed_b =
        seal_inbox_recovery_cached(pass_b, b"pass-b-secret", Some(&mut cache)).expect("pass b");
    assert_ne!(sealed_b.salt, rotated.salt);
    assert_eq!(cache.kdf_derivations(), kdf_after_wrong + 2);
    assert!(open_inbox_recovery(pass_a, &sealed_b).is_err());
    assert_eq!(
        open_inbox_recovery(pass_b, &sealed_b).expect("open pass b"),
        b"pass-b-secret"
    );

    // Empty/whitespace passphrases and wrong cipher suite must fail closed without mutating cache.
    let salt_before_err = cache.cached_salt();
    let writes_before_err = cache.writes_with_current_salt();
    let kdfs_before_err = cache.kdf_derivations();
    assert!(seal_inbox_recovery_cached(b"", b"x", Some(&mut cache)).is_err());
    assert!(seal_inbox_recovery_cached(b"   \t\n", b"x", Some(&mut cache)).is_err());
    assert!(open_inbox_recovery_cached(b" ", &sealed_b, Some(&mut cache)).is_err());
    let mut bad_suite = sealed_b.clone();
    bad_suite.suite = bba_proto::CipherSuiteId::MlDsa87;
    assert!(open_inbox_recovery_cached(pass_b, &bad_suite, Some(&mut cache)).is_err());
    let mut tampered = sealed_b.clone();
    if let Some(first) = tampered.ciphertext.first_mut() {
        *first ^= 0xFF;
    }
    assert!(open_inbox_recovery_cached(pass_b, &tampered, Some(&mut cache)).is_err());
    assert_eq!(cache.cached_salt(), salt_before_err);
    assert_eq!(cache.writes_with_current_salt(), writes_before_err);
    assert_eq!(cache.kdf_derivations(), kdfs_before_err);

    // Warm cache opening a ciphertext whose salt another process rotated must adopt the new salt
    // (1 Argon2id derivation, resetting count to 1) and reuse that adopted salt on the next seal
    // with 0 additional Argon2id derivations and a distinct fresh 12-byte GCM nonce.
    let external_rotated =
        seal_inbox_recovery(pass_b, b"external-process-rotated").expect("external seal");
    assert_ne!(Some(external_rotated.salt), cache.cached_salt());
    let kdfs_before_adopt = cache.kdf_derivations();
    assert_eq!(
        open_inbox_recovery_cached(pass_b, &external_rotated, Some(&mut cache))
            .expect("adopt rotated salt"),
        b"external-process-rotated"
    );
    assert_eq!(cache.cached_salt(), Some(external_rotated.salt));
    assert_eq!(cache.writes_with_current_salt(), 1);
    assert_eq!(cache.kdf_derivations(), kdfs_before_adopt + 1);
    let sealed_adopted =
        seal_inbox_recovery_cached(pass_b, b"sealed-under-adopted-salt", Some(&mut cache))
            .expect("seal under adopted salt");
    assert_eq!(sealed_adopted.salt, external_rotated.salt);
    assert_ne!(sealed_adopted.nonce, external_rotated.nonce);
    assert_eq!(cache.writes_with_current_salt(), 2);
    assert_eq!(cache.kdf_derivations(), kdfs_before_adopt + 1);
    assert_eq!(
        open_inbox_recovery(pass_b, &sealed_adopted).expect("uncached open adopted"),
        b"sealed-under-adopted-salt"
    );

    // Explicit `clear()` wipes warm state; reopening the same on-disk ciphertext re-derives once
    // (restarting this cache instance's per-salt write count at 1).
    let kdfs_before_clear = cache.kdf_derivations();
    cache.clear();
    assert!(cache.cached_salt().is_none());
    assert_eq!(cache.writes_with_current_salt(), 0);
    assert_eq!(
        open_inbox_recovery_cached(pass_b, &sealed_adopted, Some(&mut cache))
            .expect("reopen after clear"),
        b"sealed-under-adopted-salt"
    );
    assert_eq!(cache.cached_salt(), Some(sealed_adopted.salt));
    assert_eq!(cache.writes_with_current_salt(), 1);
    assert_eq!(cache.kdf_derivations(), kdfs_before_clear + 1);
}
