//! Verification of PQ-MLS DS wire helpers:
//! - 32-member CNSA 2.0 Level-5 group with compact v2 bound credentials + out-of-band `RatchetTree`,
//!   proving `Welcome` stays well under `256 KiB` (past the inline-tree cliff) and `GroupInfo`
//!   stays compact while `RatchetTree` scales linearly within the 32 MiB 2,000-leaf budget;
//! - Staged `Add` commit rollback via `clear_pending_commit` on simulated `409 CONFLICT` epoch
//!   race followed by clean merge of the winning commit from the parent epoch;
//! - Mandatory BBA `MlsDeviceBindingCredential` verification rejecting spoofed/unrecognized
//!   identities on KeyPackage Add, Welcome join, External Commit join, and Commit merge;
//! - Server-safe public RFC 9420 framing inspectors (`KeyPackage` + `LastResort`, `GroupInfo`,
//!   and `PublicMessage::NewMemberCommit` External Commit).

use bba_crypto::{
    inspect_and_verify_external_commit, inspect_mls_commit_message, inspect_mls_external_commit,
    inspect_mls_group_info, inspect_mls_group_info_with_tree, inspect_mls_key_package,
    inspect_mls_key_packages_batch, ExpectedMlsCommitTransition, ExpectedMlsDeviceIdentity,
    MlsAgentClient, RootIdentity,
};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn mls_wire_32_member_out_of_band_tree_staged_rollback_and_credential_verification() {
    let mut registry: HashMap<(u64, u64), Vec<u8>> = HashMap::new();
    let mut clients: Vec<(u64, u64, MlsAgentClient)> = Vec::with_capacity(34);
    for i in 1u64..=34 {
        let agent_id = 10_000 + i;
        let device_id = 20_000 + i;
        let signer = RootIdentity::generate().unwrap();
        registry.insert((agent_id, device_id), signer.public_key_bytes().to_vec());
        let client = MlsAgentClient::new_bound(agent_id, device_id, &signer).unwrap();
        clients.push((agent_id, device_id, client));
    }
    let resolve = |agt: u64, dev: u64| registry.get(&(agt, dev)).cloned();

    // 1. Inspect single-use and last-resort KeyPackages.
    let kp_single = clients[1].2.create_key_package_bytes(false).unwrap();
    let kp_lr = clients[1].2.create_key_package_bytes(true).unwrap();
    let meta_single = inspect_mls_key_package(&kp_single).unwrap();
    let meta_lr = inspect_mls_key_package(&kp_lr).unwrap();
    assert!(!meta_single.is_last_resort);
    assert!(meta_lr.is_last_resort);
    assert_ne!(meta_single.key_package_ref_sha384, meta_lr.key_package_ref_sha384);

    // 2. Reject spoofed BBA device identity before staging Add.
    let mut alice_group = clients[0].2.create_group_for_ds().unwrap();
    let wrong_expected = ExpectedMlsDeviceIdentity {
        agent_id: clients[2].0,
        device_id: clients[2].1,
        device_signing_pubkey: registry[&(clients[2].0, clients[2].1)].clone(),
    };
    assert!(
        clients[0]
            .2
            .stage_add_members_from_key_package_bytes(&mut alice_group, &[(&kp_single, &wrong_expected)])
            .is_err(),
        "Add MUST reject KeyPackage whose bound BBA credential does not match expected target"
    );

    // 3. Stage an Add for peer #2..#32 (31 peers -> 32-member PQ-MLS group!), verify NO pre-CAS
    //    merge occurred yet, test clear_pending_commit rollback, then re-stage and merge!
    let mut kp_bufs: Vec<Vec<u8>> = Vec::with_capacity(31);
    let mut expected_ids: Vec<ExpectedMlsDeviceIdentity> = Vec::with_capacity(31);
    for (agt, dev, cli) in &clients[1..32] {
        kp_bufs.push(cli.create_key_package_bytes(false).unwrap());
        expected_ids.push(ExpectedMlsDeviceIdentity {
            agent_id: *agt,
            device_id: *dev,
            device_signing_pubkey: registry[&(*agt, *dev)].clone(),
        });
    }
    let targets: Vec<(&[u8], &ExpectedMlsDeviceIdentity)> = kp_bufs
        .iter()
        .zip(expected_ids.iter())
        .map(|(kp, exp)| (kp.as_slice(), exp))
        .collect();

    // First stage a single-peer Add, verify epoch stays 0 (not merged!), then discard via clear_pending_commit.
    let staged_discarded = clients[0]
        .2
        .stage_add_members_from_key_package_bytes(&mut alice_group, &targets[0..1])
        .unwrap();
    assert_eq!(
        alice_group.epoch().as_u64(),
        0,
        "stage_add_members MUST NOT merge pending_commit before server CAS confirmation"
    );
    assert!(staged_discarded.commit_bytes.len() < 256 * 1024);
    clients[0].2.clear_pending_commit(&mut alice_group).unwrap();
    assert_eq!(alice_group.epoch().as_u64(), 0);

    // Now stage adding all 31 peers into a 32-member CNSA 2.0 Level-5 group.
    let staged_32 = clients[0]
        .2
        .stage_add_members_from_key_package_bytes(&mut alice_group, &targets)
        .unwrap();
    assert_eq!(alice_group.epoch().as_u64(), 0);
    // Out-of-band RatchetTree keeps Welcome small even past the 27-leaf inline-tree cliff!
    assert!(
        staged_32.welcome_bytes.len() < 256 * 1024,
        "32-member Welcome ({} B) MUST stay comfortably under 256 KiB cap",
        staged_32.welcome_bytes.len()
    );
    assert!(
        staged_32.group_info_bytes.len() < 16 * 1024,
        "32-member GroupInfo without inline tree ({} B) MUST stay compact",
        staged_32.group_info_bytes.len()
    );
    assert!(
        staged_32.ratchet_tree_bytes.len() < 800 * 1024,
        "32-member compact-v2 RatchetTree ({} B) MUST scale cleanly within 32 MiB 2,000-leaf budget",
        staged_32.ratchet_tree_bytes.len()
    );
    let gi_meta = inspect_mls_group_info(&staged_32.group_info_bytes).unwrap();
    assert_eq!(gi_meta.epoch, 1);
    assert!(!gi_meta.has_inline_ratchet_tree);
    assert!(
        inspect_mls_external_commit(&staged_32.commit_bytes).is_err(),
        "regular Member Add Commit MUST NOT pass External Commit NewMemberCommit inspector"
    );

    clients[0].2.merge_pending_commit(&mut alice_group).unwrap();
    assert_eq!(alice_group.epoch().as_u64(), 1);

    // 4. Peer #31 rejects a Welcome when any member's bound BBA credential fails verification
    //    (before entering the group); Peer #32 joins cleanly with the verified device registry!
    assert!(
        clients[30]
            .2
            .join_from_welcome_bytes(
                &staged_32.welcome_bytes,
                Some(&staged_32.ratchet_tree_bytes),
                |agt, dev| if agt == clients[0].0 { None } else { resolve(agt, dev) },
            )
            .is_err(),
        "Welcome join MUST reject group when any member's bound BBA credential fails verification"
    );
    let mut peer32_group = clients[31]
        .2
        .join_from_welcome_bytes(
            &staged_32.welcome_bytes,
            Some(&staged_32.ratchet_tree_bytes),
            resolve,
        )
        .unwrap();
    assert_eq!(peer32_group.epoch().as_u64(), 1);

    // 5. Peer #33 joins via offline-admin External Commit using out-of-band RatchetTree.
    let ext_wire = clients[32]
        .2
        .join_by_external_commit_bytes(
            &staged_32.group_info_bytes,
            Some(&staged_32.ratchet_tree_bytes),
            resolve,
        )
        .unwrap();
    assert_eq!(ext_wire.group.epoch().as_u64(), 2);
    let ext_meta = inspect_mls_external_commit(&ext_wire.commit_bytes).unwrap();
    assert_eq!(ext_meta.group_id, gi_meta.group_id);
    assert_eq!(ext_meta.epoch, 1);
    let new_gi_meta = inspect_mls_group_info(&ext_wire.group_info_bytes).unwrap();
    assert_eq!(new_gi_meta.group_id, gi_meta.group_id);
    assert_eq!(new_gi_meta.epoch, 2);

    // 6. Simulate a 409 CONFLICT epoch race on Alice: Alice stages adding Peer #34 at epoch 1,
    //    loses CAS to Peer #33's External Commit, clears pending commit, rejects unknown cred on
    //    merge, and cleanly merges Peer #33's winning External Commit from epoch 1 -> 2!
    let kp34 = clients[33].2.create_key_package_bytes(false).unwrap();
    let exp34 = ExpectedMlsDeviceIdentity {
        agent_id: clients[33].0,
        device_id: clients[33].1,
        device_signing_pubkey: registry[&(clients[33].0, clients[33].1)].clone(),
    };
    let _lost_commit = clients[0]
        .2
        .stage_add_members_from_key_package_bytes(&mut alice_group, &[(&kp34, &exp34)])
        .unwrap();
    assert_eq!(alice_group.epoch().as_u64(), 1);
    clients[0].2.clear_pending_commit(&mut alice_group).unwrap();

    // Missing Peer #33 from verifier MUST reject merging Peer #33's External Commit!
    assert!(
        clients[0]
            .2
            .merge_commit_bytes(&mut alice_group, &ext_wire.commit_bytes, |agt, dev| {
                if agt == clients[32].0 {
                    None
                } else {
                    resolve(agt, dev)
                }
            })
            .is_err(),
        "merge_commit_bytes MUST verify new External Commit leaf credential before merging"
    );
    assert_eq!(alice_group.epoch().as_u64(), 1);

    // With verified device registry, both Alice and Peer #32 merge epoch 1 -> 2 and exchange E2EE chat!
    clients[0]
        .2
        .merge_commit_bytes(&mut alice_group, &ext_wire.commit_bytes, resolve)
        .unwrap();
    clients[31]
        .2
        .merge_commit_bytes(&mut peer32_group, &ext_wire.commit_bytes, resolve)
        .unwrap();
    assert_eq!(alice_group.epoch().as_u64(), 2);
    assert_eq!(peer32_group.epoch().as_u64(), 2);

    let mut peer33_group = ext_wire.group;
    let ct = clients[32]
        .2
        .encrypt_application_bytes(&mut peer33_group, b"hello 33-member pq-mls group")
        .unwrap();
    let pt_alice = clients[0]
        .2
        .decrypt_application_bytes(&mut alice_group, &ct)
        .unwrap();
    let pt_p32 = clients[31]
        .2
        .decrypt_application_bytes(&mut peer32_group, &ct)
        .unwrap();
    assert_eq!(pt_alice, b"hello 33-member pq-mls group");
    assert_eq!(pt_p32, b"hello 33-member pq-mls group");
}

#[test]
fn mls_wire_ds_crypto_verifiers_acl_bound_merge_and_isolated_external_commit_staging() {
    let mut registry: HashMap<(u64, u64), Vec<u8>> = HashMap::new();
    let mut clients: Vec<(u64, u64, MlsAgentClient)> = Vec::with_capacity(4);
    for i in 1u64..=4 {
        let agent_id = 30_000 + i;
        let device_id = 40_000 + i;
        let signer = RootIdentity::generate().unwrap();
        registry.insert((agent_id, device_id), signer.public_key_bytes().to_vec());
        let client = MlsAgentClient::new_bound(agent_id, device_id, &signer).unwrap();
        clients.push((agent_id, device_id, client));
    }
    let resolve = |agt: u64, dev: u64| registry.get(&(agt, dev)).cloned();
    let expected_of = |idx: usize| ExpectedMlsDeviceIdentity {
        agent_id: clients[idx].0,
        device_id: clients[idx].1,
        device_signing_pubkey: registry[&(clients[idx].0, clients[idx].1)].clone(),
    };
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();

    // 1. Batch KeyPackage inspection enforces lifetime bounds and bound BBA owner identity.
    let kp_valid = clients[1]
        .2
        .create_key_package_with_lifetime_bytes(false, now_secs - 60, now_secs + 3600)
        .unwrap();
    let kp_lr = clients[1]
        .2
        .create_key_package_with_lifetime_bytes(true, now_secs - 60, now_secs + 3600)
        .unwrap();
    let kp_expired = clients[1]
        .2
        .create_key_package_with_lifetime_bytes(false, now_secs - 7200, now_secs - 60)
        .unwrap();
    let kp_future = clients[1]
        .2
        .create_key_package_with_lifetime_bytes(false, now_secs + 3600, now_secs + 7200)
        .unwrap();
    let bob_expected = expected_of(1);
    let carol_expected = expected_of(2);

    let batch_ok = inspect_mls_key_packages_batch(
        &[(kp_valid.as_slice(), false), (kp_lr.as_slice(), true)],
        Some(&bob_expected),
        now_secs,
    )
    .unwrap();
    assert_eq!(batch_ok.len(), 2);
    assert!(!batch_ok[0].is_last_resort);
    assert!(batch_ok[1].is_last_resort);
    assert_eq!(batch_ok[0].not_after_secs, now_secs + 3600);
    assert!(
        inspect_mls_key_packages_batch(
            &[(kp_valid.as_slice(), true)],
            Some(&bob_expected),
            now_secs,
        )
        .is_err(),
        "single-use KeyPackage claiming is_last_resort=true must be rejected"
    );
    assert!(
        inspect_mls_key_packages_batch(
            &[(kp_expired.as_slice(), false)],
            Some(&bob_expected),
            now_secs,
        )
        .is_err(),
        "expired KeyPackage must be rejected"
    );
    assert!(
        inspect_mls_key_packages_batch(
            &[(kp_future.as_slice(), false)],
            Some(&bob_expected),
            now_secs,
        )
        .is_err(),
        "not-yet-valid KeyPackage must be rejected"
    );
    assert!(
        inspect_mls_key_packages_batch(
            &[(kp_valid.as_slice(), false)],
            Some(&carol_expected),
            now_secs,
        )
        .is_err(),
        "KeyPackage owned by Bob must be rejected when expected owner is Carol"
    );

    // 2. Alice creates group and adds Bob (epoch 0 -> 1); verify GroupInfo + RatchetTree bundle
    //    and Commit message framing inspector.
    let mut alice_group = clients[0].2.create_group_for_ds().unwrap();
    let staged_add_bob = clients[0]
        .2
        .stage_add_members_from_key_package_bytes(
            &mut alice_group,
            &[(kp_valid.as_slice(), &bob_expected)],
        )
        .unwrap();
    let commit_meta = inspect_mls_commit_message(&staged_add_bob.commit_bytes).unwrap();
    assert_eq!(commit_meta.epoch, 0);
    let alice_expected = expected_of(0);
    let gi1_verified = inspect_mls_group_info_with_tree(
        &staged_add_bob.group_info_bytes,
        Some(&staged_add_bob.ratchet_tree_bytes),
        Some(&alice_expected),
    )
    .unwrap();
    assert_eq!(gi1_verified.epoch, 1);
    assert_eq!(gi1_verified.leaf_count, 2);
    assert!(
        inspect_mls_group_info_with_tree(&staged_add_bob.group_info_bytes, None, Some(&alice_expected))
            .is_err(),
        "GroupInfo without inline or out-of-band RatchetTree must be rejected"
    );
    assert!(
        inspect_mls_group_info_with_tree(
            &staged_add_bob.group_info_bytes,
            Some(&staged_add_bob.ratchet_tree_bytes),
            Some(&bob_expected),
        )
        .is_err(),
        "GroupInfo signed by Alice must be rejected when expected signer is Bob"
    );
    clients[0].2.merge_pending_commit(&mut alice_group).unwrap();
    let mut bob_group = clients[1]
        .2
        .join_from_welcome_bytes(
            &staged_add_bob.welcome_bytes,
            Some(&staged_add_bob.ratchet_tree_bytes),
            resolve,
        )
        .unwrap();

    // 3. Carol stages an External Commit at epoch 1 -> 2. Server-side verifier accepts Carol's
    //    real identity, rejects forged caller Dave, and rejects swapped GroupInfo from another group!
    let staged_carol = clients[2]
        .2
        .stage_external_commit_bytes(
            &staged_add_bob.group_info_bytes,
            Some(&staged_add_bob.ratchet_tree_bytes),
            resolve,
        )
        .unwrap();
    let verified_ext = inspect_and_verify_external_commit(
        &staged_add_bob.group_info_bytes,
        Some(&staged_add_bob.ratchet_tree_bytes),
        &staged_carol.commit_bytes,
        &staged_carol.group_info_bytes,
        Some(&staged_carol.ratchet_tree_bytes),
        &carol_expected,
    )
    .unwrap();
    assert_eq!(verified_ext.epoch, 1);
    assert_eq!(verified_ext.new_epoch, 2);
    assert!(!verified_ext.removed_self_leaf);

    let dave_expected = expected_of(3);
    assert!(
        inspect_and_verify_external_commit(
            &staged_add_bob.group_info_bytes,
            Some(&staged_add_bob.ratchet_tree_bytes),
            &staged_carol.commit_bytes,
            &staged_carol.group_info_bytes,
            Some(&staged_carol.ratchet_tree_bytes),
            &dave_expected,
        )
        .is_err(),
        "External Commit joining as Carol must be rejected when HTTP caller is Dave"
    );
    // Swapped GroupInfo signed by Carol from a different group fails tree_hash/group_id check.
    let decoy_group = clients[2].2.create_group_for_ds().unwrap();
    let (decoy_gi, decoy_tree) = clients[2]
        .2
        .export_group_info_and_tree_bytes(&decoy_group)
        .unwrap();
    assert!(
        inspect_and_verify_external_commit(
            &staged_add_bob.group_info_bytes,
            Some(&staged_add_bob.ratchet_tree_bytes),
            &staged_carol.commit_bytes,
            &decoy_gi,
            Some(&decoy_tree),
            &carol_expected,
        )
        .is_err(),
        "External Commit paired with mismatched new_group_info must be rejected"
    );

    // 4. `merge_verified_commit_bytes` enforces signed BBA ACL transition before merge:
    //    wrong committer or unauthorized Add/Remove fails WITHOUT advancing epoch.
    assert!(
        clients[0]
            .2
            .merge_verified_commit_bytes(
                &mut alice_group,
                &staged_carol.commit_bytes,
                &ExpectedMlsCommitTransition {
                    committer_agent_id: clients[3].0, // wrong committer!
                    committer_device_id: clients[3].1,
                    allowed_add_agents: Vec::new(),
                    allowed_remove_agents: Vec::new(),
                    allowed_remove_device: None,
                },
                resolve,
            )
            .is_err(),
        "merge_verified_commit_bytes must reject mismatched External Commit committer"
    );
    assert_eq!(alice_group.epoch().as_u64(), 1);

    let carol_expected_tx = ExpectedMlsCommitTransition {
        committer_agent_id: clients[2].0,
        committer_device_id: clients[2].1,
        allowed_add_agents: Vec::new(),
        allowed_remove_agents: Vec::new(),
        allowed_remove_device: None,
    };
    clients[0]
        .2
        .merge_verified_commit_bytes(
            &mut alice_group,
            &staged_carol.commit_bytes,
            &carol_expected_tx,
            resolve,
        )
        .unwrap();
    clients[1]
        .2
        .merge_verified_commit_bytes(
            &mut bob_group,
            &staged_carol.commit_bytes,
            &carol_expected_tx,
            resolve,
        )
        .unwrap();
    let mut carol_group = clients[2]
        .2
        .promote_staged_external_commit(staged_carol)
        .unwrap();
    assert_eq!(alice_group.epoch().as_u64(), 2);
    assert_eq!(bob_group.epoch().as_u64(), 2);
    assert_eq!(carol_group.epoch().as_u64(), 2);

    // Regular Add commit for Dave: Carol rejects if `allowed_add_agents` omits Dave (epoch stays 2),
    // while Bob merges cleanly once Dave is listed in the signed BBA transition (epoch -> 3).
    let kp_dave = clients[3].2.create_key_package_bytes(false).unwrap();
    let staged_add_dave = clients[0]
        .2
        .stage_add_members_from_key_package_bytes(
            &mut alice_group,
            &[(kp_dave.as_slice(), &dave_expected)],
        )
        .unwrap();
    assert!(
        clients[2]
            .2
            .merge_verified_commit_bytes(
                &mut carol_group,
                &staged_add_dave.commit_bytes,
                &ExpectedMlsCommitTransition {
                    committer_agent_id: clients[0].0,
                    committer_device_id: clients[0].1,
                    allowed_add_agents: Vec::new(), // Dave omitted!
                    allowed_remove_agents: Vec::new(),
                    allowed_remove_device: None,
                },
                resolve,
            )
            .is_err(),
        "merge_verified_commit_bytes must reject Add proposal absent from signed BBA add_agent_ids"
    );
    assert_eq!(carol_group.epoch().as_u64(), 2);
    let add_dave_tx = ExpectedMlsCommitTransition {
        committer_agent_id: clients[0].0,
        committer_device_id: clients[0].1,
        allowed_add_agents: vec![clients[3].0],
        allowed_remove_agents: Vec::new(),
        allowed_remove_device: None,
    };
    clients[0].2.merge_pending_commit(&mut alice_group).unwrap();
    clients[1]
        .2
        .merge_verified_commit_bytes(&mut bob_group, &staged_add_dave.commit_bytes, &add_dave_tx, resolve)
        .unwrap();
    assert_eq!(bob_group.epoch().as_u64(), 3);

    // 5. Isolated External Commit staging: Bob ALREADY holds `bob_group` at epoch 3 in
    //    `clients[1].2.provider`. Staging a failing or discarded self-resync External Commit MUST
    //    NOT corrupt `bob_group` in `provider.storage()`, and promoting a valid self-resync commit
    //    replaces the local group cleanly so Bob communicates at epoch 4!
    let (gi3, tree3) = clients[0]
        .2
        .export_group_info_and_tree_bytes(&alice_group)
        .unwrap();
    // Verifier failure leaves Bob's live epoch-3 state completely untouched.
    assert!(
        clients[1]
            .2
            .stage_external_commit_bytes(&gi3, Some(&tree3), |agt, dev| {
                if agt == clients[3].0 {
                    None
                } else {
                    resolve(agt, dev)
                }
            })
            .is_err()
    );
    // Dropping a staged self-resync commit (simulating 409 Conflict) ALSO leaves Bob's live epoch-3 state untouched!
    let discarded_resync = clients[1]
        .2
        .stage_external_commit_bytes(&gi3, Some(&tree3), resolve)
        .unwrap();
    drop(discarded_resync);
    let ct_e3 = clients[1]
        .2
        .encrypt_application_bytes(&mut bob_group, b"still-healthy-at-epoch-3")
        .unwrap();
    assert_eq!(
        clients[0]
            .2
            .decrypt_application_bytes(&mut alice_group, &ct_e3)
            .unwrap(),
        b"still-healthy-at-epoch-3"
    );

    // Now Bob submits & promotes a real self-resync External Commit at epoch 3 -> 4!
    let live_resync = clients[1]
        .2
        .stage_external_commit_bytes(&gi3, Some(&tree3), resolve)
        .unwrap();
    let resync_verified = inspect_and_verify_external_commit(
        &gi3,
        Some(&tree3),
        &live_resync.commit_bytes,
        &live_resync.group_info_bytes,
        Some(&live_resync.ratchet_tree_bytes),
        &bob_expected,
    )
    .unwrap();
    assert!(
        resync_verified.removed_self_leaf,
        "self-resync External Commit should record removed_self_leaf = true"
    );
    assert_eq!(resync_verified.new_epoch, 4);

    // Alice merges Bob's self-resync External Commit via `merge_verified_commit_bytes` (self-Remove allowed).
    let resync_tx = ExpectedMlsCommitTransition {
        committer_agent_id: clients[1].0,
        committer_device_id: clients[1].1,
        allowed_add_agents: Vec::new(),
        allowed_remove_agents: Vec::new(),
        allowed_remove_device: None,
    };
    clients[0]
        .2
        .merge_verified_commit_bytes(&mut alice_group, &live_resync.commit_bytes, &resync_tx, resolve)
        .unwrap();
    let mut bob_resynced = clients[1]
        .2
        .promote_staged_external_commit(live_resync)
        .unwrap();
    assert_eq!(bob_resynced.epoch().as_u64(), 4);
    let ct_e4 = clients[1]
        .2
        .encrypt_application_bytes(&mut bob_resynced, b"resynced-at-epoch-4")
        .unwrap();
    assert_eq!(
        clients[0]
            .2
            .decrypt_application_bytes(&mut alice_group, &ct_e4)
            .unwrap(),
        b"resynced-at-epoch-4"
    );
}
