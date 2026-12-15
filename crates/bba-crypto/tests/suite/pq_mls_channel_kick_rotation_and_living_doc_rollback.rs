use bba_crypto::{
    EncryptedLivingDocVersion, MlsAgentClient, aes256_gcm_open, aes256_gcm_seal,
    derive_living_doc_epoch_key, living_doc_aead_aad, verify_envelope,
};
use openmls::prelude::*;

#[test]
fn pq_mls_channel_kick_rotation_and_living_doc_rollback() {
    // 20-member CNSA 2.0 Level 5 PQ-MLS channel: Alice (SysOp), Bob (active), Eve (removed), + 17 peers.
    let alice = MlsAgentClient::new("@alice").unwrap();
    let bob = MlsAgentClient::new("@bob").unwrap();
    let eve = MlsAgentClient::new("@eve").unwrap();
    let mut peers = Vec::with_capacity(17);
    for i in 0..17 {
        peers.push(MlsAgentClient::new(&format!("@peer-{i}")).unwrap());
    }

    let mut alice_group = alice.create_group().unwrap();
    let mut kps = vec![
        bob.create_key_package().unwrap().key_package().clone(),
        eve.create_key_package().unwrap().key_package().clone(),
    ];
    for p in &peers {
        kps.push(p.create_key_package().unwrap().key_package().clone());
    }

    let alice_signer = alice.sig_keys.signer(alice.provider.crypto());
    let (_commit, welcome_out, _group_info) = alice_group
        .add_members(&alice.provider, &alice_signer, &kps)
        .unwrap();
    alice_group.merge_pending_commit(&alice.provider).unwrap();

    let join_cfg = MlsGroupJoinConfig::builder()
        .wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .build();
    let welcome_in = match MlsMessageIn::from(welcome_out).extract() {
        MlsMessageBodyIn::Welcome(w) => w,
        other => panic!("expected Welcome, got {other:?}"),
    };

    let mut bob_group =
        StagedWelcome::new_from_welcome(&bob.provider, &join_cfg, welcome_in.clone(), None)
            .unwrap()
            .into_group(&bob.provider)
            .unwrap();
    let mut eve_group = StagedWelcome::new_from_welcome(&eve.provider, &join_cfg, welcome_in, None)
        .unwrap()
        .into_group(&eve.provider)
        .unwrap();

    assert_eq!(alice_group.epoch().as_u64(), 1);
    assert_eq!(bob_group.epoch().as_u64(), 1);
    assert_eq!(eve_group.epoch().as_u64(), 1);

    // Shared Living Markdown Doc v1 at Epoch 1 (AAD binds channel_id, doc_name, version, epoch).
    let channel_id = 777u64;
    let epoch1_key_alice =
        derive_living_doc_epoch_key(&alice_group, &alice.provider, channel_id, "state.md").unwrap();
    let epoch1_key_bob =
        derive_living_doc_epoch_key(&bob_group, &bob.provider, channel_id, "state.md").unwrap();
    assert_eq!(epoch1_key_alice, epoch1_key_bob);

    let aad_v1 = living_doc_aead_aad(channel_id, "state.md", 1, 1);
    let doc_v1_plain = b"<!-- edit_instructions: append bullets under Decisions -->\n# State v1\n- Initial release plan\n";
    let (nonce_v1, ct_v1) = aes256_gcm_seal(&epoch1_key_alice, &aad_v1, doc_v1_plain).unwrap();
    let doc_v1 = EncryptedLivingDocVersion {
        doc_name: "state.md".into(),
        version: 1,
        mls_epoch: 1,
        nonce: nonce_v1,
        ciphertext: ct_v1,
        author_signature: alice.root.sign_envelope(doc_v1_plain.to_vec()).unwrap(),
    };
    let bob_read_v1 =
        aes256_gcm_open(&epoch1_key_bob, &doc_v1.nonce, &aad_v1, &doc_v1.ciphertext).unwrap();
    assert_eq!(bob_read_v1, doc_v1_plain);
    // Stale-version or cross-channel substitution MUST fail AEAD verification.
    assert!(
        aes256_gcm_open(
            &epoch1_key_bob,
            &doc_v1.nonce,
            &living_doc_aead_aad(channel_id, "state.md", 2, 1),
            &doc_v1.ciphertext
        )
        .is_err()
    );
    assert!(
        aes256_gcm_open(
            &epoch1_key_bob,
            &doc_v1.nonce,
            &living_doc_aead_aad(channel_id + 1, "state.md", 1, 1),
            &doc_v1.ciphertext
        )
        .is_err()
    );
    verify_envelope(alice.root.public_key_bytes(), &doc_v1.author_signature).unwrap();

    // Alice removes Eve -> immediate Epoch 2 key rotation.
    let eve_leaf_index = alice_group
        .members()
        .find(|m| m.credential.serialized_content() == b"@eve")
        .unwrap()
        .index;
    let (remove_commit, _, _) = alice_group
        .remove_members(&alice.provider, &alice_signer, &[eve_leaf_index])
        .unwrap();
    alice_group.merge_pending_commit(&alice.provider).unwrap();
    assert_eq!(alice_group.epoch().as_u64(), 2);

    let commit_in = MlsMessageIn::from(remove_commit)
        .try_into_protocol_message()
        .unwrap();
    let processed = bob_group.process_message(&bob.provider, commit_in).unwrap();
    match processed.into_content() {
        ProcessedMessageContent::StagedCommitMessage(staged) => {
            bob_group
                .merge_staged_commit(&bob.provider, *staged)
                .unwrap();
        }
        other => panic!("expected StagedCommitMessage, got {other:?}"),
    }
    assert_eq!(bob_group.epoch().as_u64(), 2);

    // Post-removal Epoch 2 message decrypts for Bob and fails for removed Eve.
    let secret_msg = b"Post-kick confidential coordination payload";
    let mls_msg = alice_group
        .create_message(&alice.provider, &alice_signer, secret_msg)
        .unwrap();
    let mls_proto_for_bob = MlsMessageIn::from(mls_msg.clone())
        .try_into_protocol_message()
        .unwrap();
    let mls_proto_for_eve = MlsMessageIn::from(mls_msg)
        .try_into_protocol_message()
        .unwrap();

    let bob_msg = bob_group
        .process_message(&bob.provider, mls_proto_for_bob)
        .unwrap();
    match bob_msg.into_content() {
        ProcessedMessageContent::ApplicationMessage(app) => {
            assert_eq!(app.into_bytes(), secret_msg);
        }
        other => panic!("expected ApplicationMessage, got {other:?}"),
    }
    assert!(
        eve_group
            .process_message(&eve.provider, mls_proto_for_eve)
            .is_err()
    );

    // Epoch 2 Living Doc update and admin rollback to v1 re-sealed under Epoch 2.
    let epoch2_key_alice =
        derive_living_doc_epoch_key(&alice_group, &alice.provider, channel_id, "state.md").unwrap();
    let epoch2_key_bob =
        derive_living_doc_epoch_key(&bob_group, &bob.provider, channel_id, "state.md").unwrap();
    let epoch1_key_eve =
        derive_living_doc_epoch_key(&eve_group, &eve.provider, channel_id, "state.md").unwrap();
    assert_eq!(epoch2_key_alice, epoch2_key_bob);
    assert_ne!(epoch2_key_alice, epoch1_key_eve);

    let aad_v2 = living_doc_aead_aad(channel_id, "state.md", 2, 2);
    let doc_v2_plain = b"# State v2\n- Accidental bad edit\n";
    let (nonce_v2, ct_v2) = aes256_gcm_seal(&epoch2_key_alice, &aad_v2, doc_v2_plain).unwrap();
    assert!(aes256_gcm_open(&epoch1_key_eve, &nonce_v2, &aad_v2, &ct_v2).is_err());

    let rollback_plain = aes256_gcm_open(
        &epoch1_key_alice,
        &doc_v1.nonce,
        &aad_v1,
        &doc_v1.ciphertext,
    )
    .unwrap();
    let aad_v3 = living_doc_aead_aad(channel_id, "state.md", 3, 2);
    let (nonce_v3, ct_v3) = aes256_gcm_seal(&epoch2_key_alice, &aad_v3, &rollback_plain).unwrap();
    let bob_read_v3 = aes256_gcm_open(&epoch2_key_bob, &nonce_v3, &aad_v3, &ct_v3).unwrap();
    assert_eq!(bob_read_v3, doc_v1_plain);
}
