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
    inspect_mls_group_info, inspect_mls_group_info_context_sha384,
    inspect_mls_group_info_state_sha384, inspect_mls_group_info_with_tree,
    inspect_mls_key_package, inspect_mls_key_packages_batch, mls_group_info_state_sha384,
    verify_mls_tree_leaves_credentials, ExpectedMlsCommitTransition, ExpectedMlsDeviceIdentity,
    MlsAgentClient, RootIdentity,
};
use openmls::prelude::tls_codec::{Deserialize as _, Size as _};
use openmls::prelude::RatchetTreeIn;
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
    assert!(
        !clients[0]
            .2
            .has_group_in_default_storage(alice_group.group_id().as_slice()),
        "DS group creation must isolate group state in per-group storage rather than default provider"
    );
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
    //    (e.g. transient device-registry outage) WITHOUT consuming its local single-use KeyPackage,
    //    then recovers cleanly on the EXACT SAME device once the registry is available!
    let alice_agent_id = clients[0].0;
    assert!(
        clients[30]
            .2
            .join_from_welcome_bytes(
                &staged_32.welcome_bytes,
                Some(&staged_32.ratchet_tree_bytes),
                |agt, dev| if agt == alice_agent_id { None } else { resolve(agt, dev) },
            )
            .is_err(),
        "Welcome join MUST reject group when any member's bound BBA credential fails verification"
    );
    let peer31_group = clients[30]
        .2
        .join_from_welcome_bytes(
            &staged_32.welcome_bytes,
            Some(&staged_32.ratchet_tree_bytes),
            resolve,
        )
        .expect("single-use KeyPackage MUST survive transient lookup error and succeed on retry")
        .into_group()
        .unwrap();
    assert_eq!(peer31_group.epoch().as_u64(), 1);
    assert!(
        !clients[30]
            .2
            .has_group_in_default_storage(peer31_group.group_id().as_slice()),
        "Welcome join must isolate group state in per-group storage rather than default provider"
    );
    // Redelivering the exact same single-use Welcome MUST resolve idempotently to `AlreadyJoined`
    // (via the bounded authenticated Welcome receipt) without returning a second mutable handle
    // and while keeping the private single-use KeyPackage consumed!
    let single_use_redelivery = clients[30]
        .2
        .join_from_welcome_bytes(
            &staged_32.welcome_bytes,
            Some(&staged_32.ratchet_tree_bytes),
            resolve,
        )
        .expect("single-use Welcome redelivery must be recognized via authenticated receipt");
    assert!(matches!(
        single_use_redelivery,
        bba_crypto::WelcomeJoinOutcome::AlreadyJoined {
            welcome_epoch: 1,
            current_epoch: 1,
            ..
        }
    ));
    let mut peer32_group = clients[31]
        .2
        .join_from_welcome_bytes(
            &staged_32.welcome_bytes,
            Some(&staged_32.ratchet_tree_bytes),
            resolve,
        )
        .unwrap()
        .into_group()
        .unwrap();
    assert_eq!(peer32_group.epoch().as_u64(), 1);
    assert!(
        !clients[31]
            .2
            .has_group_in_default_storage(peer32_group.group_id().as_slice()),
        "Welcome join must isolate group state in per-group storage rather than default provider"
    );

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
    // Measure ACTUAL serialized LeafNode and populated ML-KEM-1024 ParentNode byte sizes directly
    // from the real 33-member External Commit RatchetTree (whose UpdatePath populates parent nodes
    // along the entire tree height) to prove a fully populated 2,000-leaf tree stays < 32 MiB.
    let ext_tree_in = RatchetTreeIn::tls_deserialize_exact(&ext_wire.ratchet_tree_bytes).unwrap();
    let max_leaf_bytes = ext_tree_in
        .leaves()
        .map(|l| l.tls_serialized_len() + 2)
        .max()
        .expect("33-member tree must contain leaves");
    let populated_parents: Vec<usize> = ext_tree_in
        .parents()
        .map(|p| p.tls_serialized_len() + 2)
        .collect();
    assert!(
        !populated_parents.is_empty(),
        "External Commit UpdatePath must populate real ML-KEM-1024 internal parent nodes"
    );
    let max_parent_bytes = *populated_parents.iter().max().unwrap();
    let projected_2000_full_tree = 4 + max_leaf_bytes * 2_000 + max_parent_bytes * 1_999;
    assert!(
        projected_2000_full_tree < 32 * 1024 * 1024,
        "measured compact-v2 leaf ({max_leaf_bytes} B) + real populated ML-KEM-1024 parent ({max_parent_bytes} B) projects 2,000-leaf full tree to {projected_2000_full_tree} B (>= 32 MiB)"
    );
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
    let expected_ids_vec: Vec<ExpectedMlsDeviceIdentity> = clients
        .iter()
        .map(|(agt, dev, _)| ExpectedMlsDeviceIdentity {
            agent_id: *agt,
            device_id: *dev,
            device_signing_pubkey: registry[&(*agt, *dev)].clone(),
        })
        .collect();
    let alice_expected = expected_ids_vec[0].clone();
    let bob_expected = expected_ids_vec[1].clone();
    let carol_expected = expected_ids_vec[2].clone();
    let dave_expected = expected_ids_vec[3].clone();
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
    let gi1_verified = inspect_mls_group_info_with_tree(
        &staged_add_bob.group_info_bytes,
        Some(&staged_add_bob.ratchet_tree_bytes),
        Some(&alice_expected),
    )
    .unwrap();
    assert_eq!(gi1_verified.epoch, 1);
    assert_eq!(gi1_verified.leaf_count, 2);
    // Verify ALL leaves' BBA credentials against the registered device registry, and confirm
    // missing or forged non-publisher leaf keys are rejected!
    verify_mls_tree_leaves_credentials(&gi1_verified.member_leaf_credentials, resolve).unwrap();
    assert!(
        verify_mls_tree_leaves_credentials(&gi1_verified.member_leaf_credentials, |agt, dev| {
            if agt == clients[1].0 {
                None
            } else {
                resolve(agt, dev)
            }
        })
        .is_err(),
        "verify_mls_tree_leaves_credentials must reject tree with unregistered non-publisher leaf"
    );
    assert!(
        verify_mls_tree_leaves_credentials(&gi1_verified.member_leaf_credentials, |agt, dev| {
            if agt == clients[1].0 {
                resolve(clients[2].0, clients[2].1)
            } else {
                resolve(agt, dev)
            }
        })
        .is_err(),
        "verify_mls_tree_leaves_credentials must reject tree with forged non-publisher device pubkey"
    );
    assert_eq!(
        inspect_mls_group_info_state_sha384(&staged_add_bob.group_info_bytes).unwrap(),
        gi1_verified.join_state_sha384,
        "header-only join_state_sha384 must exactly match full GroupInfo verification digest"
    );
    // Verify flipping external_pub or ConfirmationTag changes join_state_sha384 even with identical GroupContext.
    let mut bad_ext_pub = gi1_verified.external_pub_bytes.clone();
    bad_ext_pub[0] ^= 0x01;
    assert_ne!(
        mls_group_info_state_sha384(
            &gi1_verified.group_context_bytes,
            &bad_ext_pub,
            &gi1_verified.confirmation_tag_bytes,
        ),
        gi1_verified.join_state_sha384
    );
    let mut bad_conf_tag = gi1_verified.confirmation_tag_bytes.clone();
    bad_conf_tag[0] ^= 0x01;
    assert_ne!(
        mls_group_info_state_sha384(
            &gi1_verified.group_context_bytes,
            &gi1_verified.external_pub_bytes,
            &bad_conf_tag,
        ),
        gi1_verified.join_state_sha384
    );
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
        .unwrap()
        .into_group()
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
    let live_resync_commit_bytes_copy = live_resync.commit_bytes.clone();
    clients[0]
        .2
        .merge_verified_commit_bytes(&mut alice_group, &live_resync.commit_bytes, &resync_tx, resolve)
        .unwrap();
    let mut bob_resynced = clients[1]
        .2
        .promote_staged_external_commit(live_resync)
        .unwrap();
    assert_eq!(bob_resynced.epoch().as_u64(), 4);
    assert!(
        !clients[1]
            .2
            .has_group_in_default_storage(bob_resynced.group_id().as_slice()),
        "promote_staged_external_commit must not leave prior Welcome-joined group state in default storage"
    );
    // Old epoch-3 handle can no longer find its superseded provider entry under clients[1].
    assert!(
        clients[1]
            .2
            .encrypt_application_bytes(&mut bob_group, b"stale-epoch-3-handle")
            .is_err(),
        "superseded epoch-3 group handle must fail once per-group provider was replaced by epoch-4 promotion"
    );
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

    // 6. Verify `inspect_mls_group_info_context_sha384` and `inspect_mls_group_info_state_sha384`
    //    bind parent & successor GroupInfo state, and verify `merge_verified_commit_bytes` enforces
    //    removal postconditions for BOTH omitted device eviction AND partial multi-device removal!
    assert_eq!(
        inspect_mls_group_info_context_sha384(&gi3).unwrap(),
        resync_verified.parent_group_context_sha384
    );
    assert_eq!(
        inspect_mls_group_info_state_sha384(&gi3).unwrap(),
        resync_verified.parent_join_state_sha384
    );
    let (alice_gi4, _) = clients[0]
        .2
        .export_group_info_and_tree_bytes(&alice_group)
        .unwrap();
    assert_eq!(
        inspect_mls_group_info_context_sha384(&alice_gi4).unwrap(),
        resync_verified.new_group_context_sha384
    );
    assert_eq!(
        inspect_mls_group_info_state_sha384(&alice_gi4).unwrap(),
        resync_verified.new_join_state_sha384,
        "Alice's independently exported epoch-4 GroupInfo (signed by Alice) must match Bob's epoch-4 join_state_sha384"
    );

    // Enroll a second device for Bob (`bob_dev2`) into the group at epoch 4 -> 5 alongside
    // Alice, Bob dev1, Carol, and Dave so Bob holds TWO active leaves in the tree!
    let bob_agent = clients[1].0;
    let bob_dev1 = clients[1].1;
    let bob_dev2 = 49_999u64;
    let bob_dev2_signer = RootIdentity::generate().unwrap();
    registry.insert((bob_agent, bob_dev2), bob_dev2_signer.public_key_bytes().to_vec());
    let mut bob_dev2_client =
        MlsAgentClient::new_bound(bob_agent, bob_dev2, &bob_dev2_signer).unwrap();
    let resolve2 = |agt: u64, dev: u64| registry.get(&(agt, dev)).cloned();
    let kp_bob_dev2 = bob_dev2_client.create_key_package_bytes(false).unwrap();
    let exp_bob_dev2 = ExpectedMlsDeviceIdentity {
        agent_id: bob_agent,
        device_id: bob_dev2,
        device_signing_pubkey: registry[&(bob_agent, bob_dev2)].clone(),
    };
    let staged_add_b2 = clients[0]
        .2
        .stage_add_members_from_key_package_bytes(
            &mut alice_group,
            &[(kp_bob_dev2.as_slice(), &exp_bob_dev2)],
        )
        .unwrap();
    clients[0].2.merge_pending_commit(&mut alice_group).unwrap();
    let mut dave_group_e5 = clients[3]
        .2
        .join_from_welcome_bytes(
            &staged_add_dave.welcome_bytes,
            Some(&staged_add_dave.ratchet_tree_bytes),
            resolve2,
        )
        .unwrap()
        .into_group()
        .unwrap();
    // Catch Dave up epoch 3 -> 4 (Bob resync) -> 5 (Bob dev2 added).
    clients[3]
        .2
        .merge_verified_commit_bytes(
            &mut dave_group_e5,
            &live_resync_commit_bytes_copy,
            &resync_tx,
            resolve2,
        )
        .unwrap();
    clients[3]
        .2
        .merge_verified_commit_bytes(
            &mut dave_group_e5,
            &staged_add_b2.commit_bytes,
            &ExpectedMlsCommitTransition {
                committer_agent_id: clients[0].0,
                committer_device_id: clients[0].1,
                allowed_add_agents: vec![bob_agent],
                allowed_remove_agents: Vec::new(),
                allowed_remove_device: None,
            },
            resolve2,
        )
        .unwrap();
    assert_eq!(dave_group_e5.epoch().as_u64(), 5);
    let mut bob_dev2_group = bob_dev2_client
        .join_from_welcome_bytes(
            &staged_add_b2.welcome_bytes,
            Some(&staged_add_b2.ratchet_tree_bytes),
            resolve2,
        )
        .unwrap()
        .into_group()
        .unwrap();
    assert_eq!(bob_dev2_group.epoch().as_u64(), 5);

    // (a) Omitted device eviction: Alice sends a commit with NO Remove proposals while the signed
    //     BBA transition claims `allowed_remove_device = Some((bob_agent, bob_dev2))` -> REJECTED!
    let omitted_remove_commit = clients[0]
        .2
        .stage_remove_device_leaves_bytes(&mut alice_group, &[])
        .unwrap();
    clients[0].2.clear_pending_commit(&mut alice_group).unwrap();
    assert!(
        bob_dev2_client
            .merge_verified_commit_bytes(
                &mut bob_dev2_group,
                &omitted_remove_commit.commit_bytes,
                &ExpectedMlsCommitTransition {
                    committer_agent_id: clients[0].0,
                    committer_device_id: clients[0].1,
                    allowed_add_agents: Vec::new(),
                    allowed_remove_agents: Vec::new(),
                    allowed_remove_device: Some((bob_agent, bob_dev2)),
                },
                resolve2,
            )
            .is_err(),
        "merge_verified_commit_bytes MUST reject commit that omits required device eviction"
    );
    assert_eq!(bob_dev2_group.epoch().as_u64(), 5);

    // (b) Partial multi-device account removal: Alice removes ONLY `bob_dev1` (leaving `bob_dev2`
    //     in the tree!) while the signed BBA transition removes account `bob_agent` -> REJECTED!
    let partial_remove_commit = clients[0]
        .2
        .stage_remove_device_leaves_bytes(&mut alice_group, &[(bob_agent, bob_dev1)])
        .unwrap();
    clients[0].2.clear_pending_commit(&mut alice_group).unwrap();
    assert!(
        clients[3]
            .2
            .merge_verified_commit_bytes(
                &mut dave_group_e5,
                &partial_remove_commit.commit_bytes,
                &ExpectedMlsCommitTransition {
                    committer_agent_id: clients[0].0,
                    committer_device_id: clients[0].1,
                    allowed_add_agents: Vec::new(),
                    allowed_remove_agents: vec![bob_agent],
                    allowed_remove_device: None,
                },
                resolve2,
            )
            .is_err(),
        "merge_verified_commit_bytes MUST reject partial multi-device account removal leaving bob_dev2"
    );
    assert_eq!(dave_group_e5.epoch().as_u64(), 5);

    // (c) Complete multi-device removal: Alice stages removing BOTH `bob_dev1` AND `bob_dev2` and
    //     inspects the staged successor `GroupInfo` + `RatchetTree` BEFORE calling
    //     `merge_pending_commit` so a DS-bootstrapped removal request never merges pre-CAS!
    let full_remove_commit = clients[0]
        .2
        .stage_remove_device_leaves_bytes(
            &mut alice_group,
            &[(bob_agent, bob_dev1), (bob_agent, bob_dev2)],
        )
        .unwrap();
    assert_eq!(
        alice_group.epoch().as_u64(),
        5,
        "stage_remove_device_leaves_bytes must NOT merge pending commit before server CAS"
    );
    let staged_rem_gi = inspect_mls_group_info_with_tree(
        &full_remove_commit.group_info_bytes,
        Some(&full_remove_commit.ratchet_tree_bytes),
        Some(&alice_expected),
    )
    .unwrap();
    assert_eq!(staged_rem_gi.epoch, 6);
    assert!(
        staged_rem_gi
            .member_devices
            .iter()
            .all(|(agt, _)| *agt != bob_agent),
        "staged removal GroupInfo RatchetTree must already omit all removed Bob leaves before merge"
    );
    verify_mls_tree_leaves_credentials(&staged_rem_gi.member_leaf_credentials, resolve2).unwrap();
    clients[0].2.merge_pending_commit(&mut alice_group).unwrap();
    assert_eq!(alice_group.epoch().as_u64(), 6);
    assert!(
        alice_group.members().all(|m| {
            bba_crypto::MlsDeviceBindingCredential::from_bytes(m.credential.serialized_content())
                .unwrap()
                .agent_id
                != bob_agent
        }),
        "Alice's epoch-6 tree must contain zero leaves for removed account Bob"
    );
    // Confirm full_remove_commit passes merge_verified_commit_bytes on a peer holding epoch 5!
    // (Note: dave_group_e5 consumed Alice's generation-0 private message key on the rejected partial
    //  commit; Alice's next epoch-5 commit uses generation 1, so Dave decrypts generation 1 cleanly!)
    clients[3]
        .2
        .merge_verified_commit_bytes(
            &mut dave_group_e5,
            &full_remove_commit.commit_bytes,
            &ExpectedMlsCommitTransition {
                committer_agent_id: clients[0].0,
                committer_device_id: clients[0].1,
                allowed_add_agents: Vec::new(),
                allowed_remove_agents: vec![bob_agent],
                allowed_remove_device: None,
            },
            resolve2,
        )
        .unwrap();
    assert_eq!(dave_group_e5.epoch().as_u64(), 6);

    // 7. Delayed / redelivered Welcome rollback defense, last-resort KeyPackage scrubbing, single
    //    authoritative handle enforcement, and explicit newer-epoch rejoin semantics:
    //    - Reusable last-resort KeyPackage copy is scrubbed from per-group storage before adoption;
    //    - Same-epoch exact redelivery returns `AlreadyJoined` (never duplicating the live mutable
    //      `MlsGroup` handle) while the single live handle keeps decrypting cleanly;
    //    - Unseen delayed older-epoch Welcome after an epoch advance is REFUSED (even with
    //      `rejoin_from_welcome_bytes`);
    //    - Newer-epoch Welcome on an already-joined group is REFUSED by default
    //      `join_from_welcome_bytes` and accepted ONLY via explicit `rejoin_from_welcome_bytes`,
    //      immediately retiring stale prior-epoch handles via lightweight `GroupContext` check.
    let erin_signer = RootIdentity::generate().unwrap();
    let erin_pk = erin_signer.public_key_bytes().to_vec();
    let mut erin = (
        8005u64,
        9005u64,
        MlsAgentClient::new_bound(8005, 9005, &erin_signer).unwrap(),
    );
    let erin_lr_kp = erin.2.create_key_package_bytes(true).unwrap();
    let frank_signer = RootIdentity::generate().unwrap();
    let frank_pk = frank_signer.public_key_bytes().to_vec();
    let mut frank = (
        8006u64,
        9006u64,
        MlsAgentClient::new_bound(8006, 9006, &frank_signer).unwrap(),
    );
    let frank_lr_kp = frank.2.create_key_package_bytes(true).unwrap();
    let resolve3 = |agt: u64, dev: u64| -> Option<Vec<u8>> {
        if agt == erin.0 && dev == erin.1 {
            return Some(erin_pk.clone());
        }
        if agt == frank.0 && dev == frank.1 {
            return Some(frank_pk.clone());
        }
        resolve2(agt, dev)
    };
    let erin_expected = ExpectedMlsDeviceIdentity {
        agent_id: erin.0,
        device_id: erin.1,
        device_signing_pubkey: erin_pk.clone(),
    };
    let frank_expected = ExpectedMlsDeviceIdentity {
        agent_id: frank.0,
        device_id: frank.1,
        device_signing_pubkey: frank_pk.clone(),
    };
    let staged_add_erin_e7 = clients[0]
        .2
        .stage_add_members_from_key_package_bytes(
            &mut alice_group,
            &[(&erin_lr_kp, &erin_expected), (&frank_lr_kp, &frank_expected)],
        )
        .unwrap();
    clients[0].2.merge_pending_commit(&mut alice_group).unwrap();
    assert_eq!(alice_group.epoch().as_u64(), 7);

    let mut erin_group_e7 = erin
        .2
        .join_from_welcome_bytes(
            &staged_add_erin_e7.welcome_bytes,
            Some(&staged_add_erin_e7.ratchet_tree_bytes),
            resolve3,
        )
        .unwrap()
        .into_group()
        .unwrap();
    assert_eq!(erin_group_e7.epoch().as_u64(), 7);
    assert!(
        !erin
            .2
            .has_key_package_in_group_storage(erin_group_e7.group_id().as_slice(), &erin_lr_kp)
            .unwrap(),
        "reusable last-resort KeyPackage private copy MUST be scrubbed from per-group storage before adoption"
    );
    let e7_msg_a = clients[0]
        .2
        .encrypt_application_bytes(&mut alice_group, b"epoch-7-first")
        .unwrap();
    assert_eq!(
        erin.2
            .decrypt_application_bytes(&mut erin_group_e7, &e7_msg_a)
            .unwrap(),
        b"epoch-7-first"
    );
    // Exact same-epoch redelivery returns `AlreadyJoined` (no duplicate mutable handle!), and
    // Erin's single live `erin_group_e7` continues decrypting epoch-7 messages cleanly!
    let erin_e7_repeat = erin
        .2
        .join_from_welcome_bytes(
            &staged_add_erin_e7.welcome_bytes,
            Some(&staged_add_erin_e7.ratchet_tree_bytes),
            resolve3,
        )
        .unwrap();
    assert!(matches!(
        erin_e7_repeat,
        bba_crypto::WelcomeJoinOutcome::AlreadyJoined {
            welcome_epoch: 7,
            current_epoch: 7,
            ..
        }
    ));
    let e7_msg_b = clients[0]
        .2
        .encrypt_application_bytes(&mut alice_group, b"epoch-7-second")
        .unwrap();
    assert_eq!(
        erin.2
            .decrypt_application_bytes(&mut erin_group_e7, &e7_msg_b)
            .unwrap(),
        b"epoch-7-second"
    );

    // Frank ignores the epoch-7 Welcome and joins directly at epoch 8 via External Commit;
    // then the UNSEEN delayed epoch-7 Welcome arrives at Frank and MUST be refused by both
    // `join_from_welcome_bytes` AND `rejoin_from_welcome_bytes` (zero rollback)!
    let frank_ext_e8 = frank
        .2
        .join_by_external_commit_bytes(
            &staged_add_erin_e7.group_info_bytes,
            Some(&staged_add_erin_e7.ratchet_tree_bytes),
            resolve3,
        )
        .unwrap();
    assert_eq!(frank_ext_e8.group.epoch().as_u64(), 8);
    assert!(
        frank
            .2
            .join_from_welcome_bytes(
                &staged_add_erin_e7.welcome_bytes,
                Some(&staged_add_erin_e7.ratchet_tree_bytes),
                resolve3,
            )
            .is_err(),
        "unseen delayed epoch-7 Welcome MUST be refused after joining at epoch 8"
    );
    assert!(
        frank
            .2
            .rejoin_from_welcome_bytes(
                &staged_add_erin_e7.welcome_bytes,
                Some(&staged_add_erin_e7.ratchet_tree_bytes),
                resolve3,
            )
            .is_err(),
        "even explicit rejoin_from_welcome_bytes MUST refuse unseen older epoch-7 rollback from epoch 8"
    );

    // Advance Alice and Erin to epoch 8 via Frank's External Commit, confirming already-adopted
    // epoch-7 Welcome redelivery to Erin resolves idempotently to `AlreadyJoined` without rollback!
    let frank_ext_tx = ExpectedMlsCommitTransition {
        committer_agent_id: frank.0,
        committer_device_id: frank.1,
        allowed_add_agents: Vec::new(),
        allowed_remove_agents: Vec::new(),
        allowed_remove_device: Some((frank.0, frank.1)),
    };
    clients[0]
        .2
        .merge_verified_commit_bytes(&mut alice_group, &frank_ext_e8.commit_bytes, &frank_ext_tx, resolve3)
        .unwrap();
    erin.2
        .merge_verified_commit_bytes(&mut erin_group_e7, &frank_ext_e8.commit_bytes, &frank_ext_tx, resolve3)
        .unwrap();
    assert_eq!(erin_group_e7.epoch().as_u64(), 8);
    let erin_post_advance_redelivery = erin
        .2
        .join_from_welcome_bytes(
            &staged_add_erin_e7.welcome_bytes,
            Some(&staged_add_erin_e7.ratchet_tree_bytes),
            resolve3,
        )
        .unwrap();
    assert!(matches!(
        erin_post_advance_redelivery,
        bba_crypto::WelcomeJoinOutcome::AlreadyJoined {
            welcome_epoch: 7,
            current_epoch: 8,
            ..
        }
    ));
    let e8_msg = clients[0]
        .2
        .encrypt_application_bytes(&mut alice_group, b"epoch-8-still-live")
        .unwrap();
    assert_eq!(
        erin.2
            .decrypt_application_bytes(&mut erin_group_e7, &e8_msg)
            .unwrap(),
        b"epoch-8-still-live"
    );

    // Alice removes Erin (epoch 9) and re-adds Erin using her reusable last-resort KP (epoch 10).
    let _rem_erin_e9 = clients[0]
        .2
        .stage_remove_device_leaves_bytes(&mut alice_group, &[(erin.0, erin.1)])
        .unwrap();
    clients[0].2.merge_pending_commit(&mut alice_group).unwrap();
    let readd_erin_e10 = clients[0]
        .2
        .stage_add_members_from_key_package_bytes(
            &mut alice_group,
            &[(&erin_lr_kp, &erin_expected)],
        )
        .unwrap();
    clients[0].2.merge_pending_commit(&mut alice_group).unwrap();
    assert_eq!(alice_group.epoch().as_u64(), 10);

    // Default `join_from_welcome_bytes` refuses silently replacing live epoch-8 state;
    // explicit `rejoin_from_welcome_bytes` succeeds, scrubs the last-resort KP copy from epoch-10
    // storage, and invalidates the old epoch-8 handle!
    assert!(
        erin.2
            .join_from_welcome_bytes(
                &readd_erin_e10.welcome_bytes,
                Some(&readd_erin_e10.ratchet_tree_bytes),
                resolve3,
            )
            .is_err(),
        "default join_from_welcome_bytes must refuse replacing live group without explicit rejoin"
    );
    let mut erin_group_e10 = erin
        .2
        .rejoin_from_welcome_bytes(
            &readd_erin_e10.welcome_bytes,
            Some(&readd_erin_e10.ratchet_tree_bytes),
            resolve3,
        )
        .unwrap()
        .into_group()
        .unwrap();
    assert_eq!(erin_group_e10.epoch().as_u64(), 10);
    assert!(
        !erin
            .2
            .has_key_package_in_group_storage(erin_group_e10.group_id().as_slice(), &erin_lr_kp)
            .unwrap(),
        "rejoin_from_welcome_bytes MUST also scrub the last-resort KP copy from per-group storage"
    );
    assert!(
        erin.2
            .encrypt_application_bytes(&mut erin_group_e7, b"stale-e8-blocked")
            .is_err(),
        "stale epoch-8 handle MUST be rejected after explicit epoch-10 rejoin"
    );
    let e10_msg = clients[0]
        .2
        .encrypt_application_bytes(&mut alice_group, b"epoch-10-rejoined")
        .unwrap();
    assert_eq!(
        erin.2
            .decrypt_application_bytes(&mut erin_group_e10, &e10_msg)
            .unwrap(),
        b"epoch-10-rejoined"
    );

    // Pre-OpenMLS zero-alloc RFC 9420 wire bounds:
    // (a) Real exported out-of-band RatchetTree and GroupInfo pass cleanly.
    let (nodes, leaves) =
        bba_crypto::validate_ratchet_tree_wire_bounds(&readd_erin_e10.ratchet_tree_bytes)
            .expect("real OpenMLS RatchetTree must pass pre-deserialization wire bounds");
    assert!(leaves >= 2 && nodes <= bba_crypto::MAX_RATCHET_TREE_NODES);
    bba_crypto::validate_group_info_wire_bounds(&readd_erin_e10.group_info_bytes)
        .expect("real OpenMLS GroupInfo must pass pre-deserialization wire bounds");

    // (b) 1 MiB all-blank RatchetTree bomb (1,048,576 blank `0x00` nodes!) aborts immediately
    //     at `MAX_RATCHET_TREE_NODES + 1` with zero OpenMLS deserialization!
    let mut blank_bomb = Vec::with_capacity(4 + 1_048_576);
    let bomb_len = 1_048_576u32 | 0x8000_0000;
    blank_bomb.extend_from_slice(&bomb_len.to_be_bytes());
    blank_bomb.resize(4 + 1_048_576, 0x00);
    let bomb_err = bba_crypto::inspect_ratchet_tree(&blank_bomb)
        .unwrap_err()
        .to_string();
    assert!(
        bomb_err.contains("maximum node slot cap"),
        "expected slot-cap abort on 1 MiB blank bomb, got: {bomb_err}"
    );

    // (c) Inline `ratchet_tree` (extension 0x0002) blank-node bomb inside an MLSMessage(GroupInfo)
    //     is rejected BEFORE `MlsMessageIn::tls_deserialize_exact` runs across all GroupInfo inspectors!
    let mut inline_gi_bomb = Vec::new();
    inline_gi_bomb.extend_from_slice(&0x0001u16.to_be_bytes()); // mls10
    inline_gi_bomb.extend_from_slice(&0x0004u16.to_be_bytes()); // mls_group_info
    // Minimal GroupContext
    inline_gi_bomb.extend_from_slice(&0x0001u16.to_be_bytes()); // mls10
    inline_gi_bomb.extend_from_slice(&0x0007u16.to_be_bytes()); // ciphersuite
    inline_gi_bomb.extend_from_slice(&[1, b'g']); // group_id<V>
    inline_gi_bomb.extend_from_slice(&1u64.to_be_bytes()); // epoch
    inline_gi_bomb.push(0); // tree_hash<V>
    inline_gi_bomb.push(0); // confirmed_transcript_hash<V>
    inline_gi_bomb.push(0); // GroupContext.extensions<V>
    // GroupInfo.extensions<V> containing extension 0x0002 with `blank_bomb` as extension_data<V>
    let mut ext_entry = Vec::with_capacity(2 + 4 + blank_bomb.len());
    ext_entry.extend_from_slice(&0x0002u16.to_be_bytes());
    ext_entry.extend_from_slice(&(u32::try_from(blank_bomb.len()).unwrap() | 0x8000_0000).to_be_bytes());
    ext_entry.extend_from_slice(&blank_bomb);
    inline_gi_bomb.extend_from_slice(&(u32::try_from(ext_entry.len()).unwrap() | 0x8000_0000).to_be_bytes());
    inline_gi_bomb.extend_from_slice(&ext_entry);
    inline_gi_bomb.push(0); // confirmation_tag<V>
    inline_gi_bomb.extend_from_slice(&0u32.to_be_bytes()); // signer
    inline_gi_bomb.push(0); // signature<V>
    for res in [
        bba_crypto::inspect_mls_group_info(&inline_gi_bomb).map(|_| ()),
        bba_crypto::inspect_mls_group_info_context_sha384(&inline_gi_bomb).map(|_| ()),
        bba_crypto::inspect_mls_group_info_state_sha384(&inline_gi_bomb).map(|_| ()),
        bba_crypto::inspect_mls_group_info_with_tree(&inline_gi_bomb, None, None).map(|_| ()),
    ] {
        let err = res.unwrap_err().to_string();
        assert!(
            err.contains("maximum node slot cap"),
            "inline ratchet_tree blank bomb must abort at slot cap before OpenMLS: {err}"
        );
    }

    // (d) Trailing blank-node padding appended to a real small RatchetTree is rejected!
    let mut padded_inner = readd_erin_e10.ratchet_tree_bytes.clone();
    // Strip outer <V> prefix and append 200 blank 0x00 nodes.
    let prefix_len = match padded_inner[0] >> 6 {
        0 => 1,
        1 => 2,
        _ => 4,
    };
    let mut inner_body = padded_inner.split_off(prefix_len);
    inner_body.extend(std::iter::repeat_n(0u8, 200));
    let mut padded_tree = Vec::with_capacity(4 + inner_body.len());
    let new_len = inner_body.len();
    if new_len < 64 {
        padded_tree.push(new_len as u8);
    } else if new_len < 16_384 {
        padded_tree.extend_from_slice(&((new_len as u16) | 0x4000).to_be_bytes());
    } else {
        padded_tree.extend_from_slice(&((new_len as u32) | 0x8000_0000).to_be_bytes());
    }
    padded_tree.extend_from_slice(&inner_body);
    let pad_err = bba_crypto::inspect_ratchet_tree(&padded_tree)
        .unwrap_err()
        .to_string();
    assert!(
        pad_err.contains("trailing blank nodes"),
        "expected trailing blank-node rejection, got: {pad_err}"
    );

    // (e) Smuggled `0x0002` ratchet_tree extension inside `GroupContext.extensions` is rejected
    //     pre-OpenMLS before `MlsMessageIn::tls_deserialize_exact` can allocate.
    let mut gctx_bomb = Vec::new();
    gctx_bomb.extend_from_slice(&0x0001u16.to_be_bytes()); // mls10
    gctx_bomb.extend_from_slice(&0x0004u16.to_be_bytes()); // mls_group_info
    gctx_bomb.extend_from_slice(&0x0001u16.to_be_bytes()); // mls10
    gctx_bomb.extend_from_slice(&0x0007u16.to_be_bytes()); // ciphersuite
    gctx_bomb.extend_from_slice(&[1, b'g']); // group_id<V>
    gctx_bomb.extend_from_slice(&1u64.to_be_bytes()); // epoch
    gctx_bomb.push(0); // tree_hash<V>
    gctx_bomb.push(0); // confirmed_transcript_hash<V>
    gctx_bomb.extend_from_slice(&(u32::try_from(ext_entry.len()).unwrap() | 0x8000_0000).to_be_bytes());
    gctx_bomb.extend_from_slice(&ext_entry); // smuggled 0x0002 inside GroupContext.extensions!
    gctx_bomb.push(0); // GroupInfo.extensions<V>
    gctx_bomb.push(0); // confirmation_tag<V>
    gctx_bomb.extend_from_slice(&0u32.to_be_bytes()); // signer
    gctx_bomb.push(0); // signature<V>
    let gctx_err = bba_crypto::inspect_mls_group_info(&gctx_bomb)
        .unwrap_err()
        .to_string();
    assert!(
        gctx_err.contains("outside GroupInfo"),
        "expected GroupContext.extensions 0x0002 rejection, got: {gctx_err}"
    );

    // (f) Smuggled `0x0002` ratchet_tree extension inside a PublicMessage Commit's
    //     `GroupContextExtensions` proposal (type 0x0007) is rejected pre-OpenMLS!
    let mut gce_prop = Vec::with_capacity(1 + 2 + 4 + ext_entry.len());
    gce_prop.push(1); // ProposalOrRef::Proposal
    gce_prop.extend_from_slice(&0x0007u16.to_be_bytes()); // GroupContextExtensions
    gce_prop.extend_from_slice(&(u32::try_from(ext_entry.len()).unwrap() | 0x8000_0000).to_be_bytes());
    gce_prop.extend_from_slice(&ext_entry);
    let mut commit_bomb = Vec::new();
    commit_bomb.extend_from_slice(&0x0001u16.to_be_bytes()); // mls10
    commit_bomb.extend_from_slice(&0x0001u16.to_be_bytes()); // mls_public_message
    commit_bomb.extend_from_slice(&[1, b'g']); // group_id<V>
    commit_bomb.extend_from_slice(&1u64.to_be_bytes()); // epoch
    commit_bomb.push(4); // Sender::NewMemberCommit
    commit_bomb.push(0); // authenticated_data<V>
    commit_bomb.push(3); // ContentType::Commit
    commit_bomb.extend_from_slice(&(u32::try_from(gce_prop.len()).unwrap() | 0x8000_0000).to_be_bytes());
    commit_bomb.extend_from_slice(&gce_prop);
    commit_bomb.push(0); // optional<UpdatePath> = None
    commit_bomb.push(0); // signature<V>
    commit_bomb.push(0); // confirmation_tag<V>
    for res in [
        bba_crypto::inspect_mls_commit_message(&commit_bomb).map(|_| ()),
        bba_crypto::inspect_mls_external_commit(&commit_bomb).map(|_| ()),
    ] {
        let err = res.unwrap_err().to_string();
        assert!(
            err.contains("outside GroupInfo"),
            "expected PublicMessage Commit 0x0002 rejection pre-OpenMLS, got: {err}"
        );
    }

    // (g) Passing a `GroupInfo` blank-node bomb into `join_from_welcome_bytes` MUST fail
    //     pre-OpenMLS at `validate_welcome_wire_bounds` (0x0003 required)!
    let gi_as_welcome_err = erin
        .2
        .join_from_welcome_bytes(&inline_gi_bomb, None, |a, d| registry.get(&(a, d)).cloned())
        .err()
        .expect("GroupInfo passed as Welcome must fail")
        .to_string();
    assert!(
        gi_as_welcome_err.contains("expected MLS Welcome wire format (0x0003)"),
        "expected Welcome wire_format rejection before OpenMLS, got: {gi_as_welcome_err}"
    );

    // (h) `Welcome.secrets` carrying > 2,000 empty 3-byte `EncryptedGroupSecrets` fails pre-OpenMLS!
    let mut welcome_sec_bomb = Vec::new();
    welcome_sec_bomb.extend_from_slice(&0x0001u16.to_be_bytes()); // mls10
    welcome_sec_bomb.extend_from_slice(&0x0003u16.to_be_bytes()); // mls_welcome
    welcome_sec_bomb.extend_from_slice(&0x0907u16.to_be_bytes()); // CNSA 2.0 Level-5
    let sec_payload = vec![0u8; 2_001 * 3]; // 2,001 empty [0, 0, 0] EncryptedGroupSecrets
    welcome_sec_bomb
        .extend_from_slice(&((sec_payload.len() as u16) | 0x4000).to_be_bytes());
    welcome_sec_bomb.extend_from_slice(&sec_payload);
    welcome_sec_bomb.extend_from_slice(&[1, 0xAA]); // encrypted_group_info<V>
    let wsec_err = bba_crypto::validate_welcome_wire_bounds(&welcome_sec_bomb)
        .err()
        .expect("2,001 EncryptedGroupSecrets must fail")
        .to_string();
    assert!(
        wsec_err.contains("maximum leaf cap"),
        "expected Welcome secrets leaf cap rejection, got: {wsec_err}"
    );

    // (i) Real HPKE + AES-256-GCM encrypted `Welcome` carrying an inner `GroupInfo` body with a
    //     128 KiB inline `0x0002` blank-node `RatchetTree` bomb MUST be decrypted and rejected at
    //     `maximum node slot cap` BEFORE `StagedWelcome::new_from_welcome` allocates!
    {
        use openmls::prelude::tls_codec::Deserialize as _;
        use openmls::prelude::{MlsMessageBodyIn, MlsMessageIn, OpenMlsProvider as _};
        use openmls_traits::crypto::OpenMlsCrypto as _;

        let push_varvec = |out: &mut Vec<u8>, data: &[u8]| {
            let l = data.len();
            if l < 64 {
                out.push(l as u8);
            } else if l < 16_384 {
                out.extend_from_slice(&((l as u16) | 0x4000).to_be_bytes());
            } else {
                out.extend_from_slice(&(u32::try_from(l).unwrap() | 0x8000_0000).to_be_bytes());
            }
            out.extend_from_slice(data);
        };
        let kdf_label = |label: &str, length: usize| -> Vec<u8> {
            let mut out = Vec::new();
            out.extend_from_slice(&(length as u16).to_be_bytes());
            push_varvec(&mut out, format!("MLS 1.0 {label}").as_bytes());
            push_varvec(&mut out, &[]);
            out
        };

        let target_kp_bytes = erin.2.create_key_package_bytes(false).unwrap();
        let kp_msg = MlsMessageIn::tls_deserialize_exact(&target_kp_bytes).unwrap();
        let kp_in = match kp_msg.extract() {
            MlsMessageBodyIn::KeyPackage(kp) => kp,
            other => panic!("expected KeyPackage, got {other:?}"),
        };
        let prov = openmls_libcrux_crypto::Provider::new().unwrap();
        let crypto = prov.crypto();
        let kp = kp_in
            .validate(crypto, openmls::prelude::ProtocolVersion::Mls10)
            .unwrap();
        let suite = kp.ciphersuite();
        let kp_ref = kp.hash_ref(crypto).unwrap();
        let init_pub = kp.hpke_init_key().as_slice();

        // Build decrypted GroupInfo body (inline_gi_bomb without the 4-byte MLSMessage header).
        let gi_body_bomb = &inline_gi_bomb[4..];
        let joiner_secret = vec![0x42u8; suite.hash_length()];
        let zero_psk = vec![0u8; suite.hash_length()];
        let intermediate = crypto
            .hkdf_extract(suite.hash_algorithm(), &joiner_secret, &zero_psk)
            .unwrap();
        let welcome_secret = crypto
            .hkdf_expand(
                suite.hash_algorithm(),
                intermediate.as_slice(),
                &kdf_label("welcome", suite.hash_length()),
                suite.hash_length(),
            )
            .unwrap();
        let welcome_key = crypto
            .hkdf_expand(
                suite.hash_algorithm(),
                welcome_secret.as_slice(),
                &kdf_label("key", suite.aead_key_length()),
                suite.aead_key_length(),
            )
            .unwrap();
        let welcome_nonce = crypto
            .hkdf_expand(
                suite.hash_algorithm(),
                welcome_secret.as_slice(),
                &kdf_label("nonce", suite.aead_nonce_length()),
                suite.aead_nonce_length(),
            )
            .unwrap();
        let encrypted_gi = crypto
            .aead_encrypt(
                suite.aead_algorithm(),
                welcome_key.as_slice(),
                gi_body_bomb,
                welcome_nonce.as_slice(),
                &[],
            )
            .unwrap();

        // GroupSecrets { joiner_secret<V>, path_secret = None (0), psks<V> = empty (0) }
        let mut gs_plain = Vec::new();
        push_varvec(&mut gs_plain, &joiner_secret);
        gs_plain.push(0); // no PathSecret
        gs_plain.push(0); // no PSKs
        let mut encrypt_ctx = Vec::new();
        push_varvec(&mut encrypt_ctx, b"MLS 1.0 Welcome");
        push_varvec(&mut encrypt_ctx, &encrypted_gi);
        let hpke_ct = crypto
            .hpke_seal(suite.hpke_config(), init_pub, &encrypt_ctx, &[], &gs_plain)
            .unwrap();

        let mut egs_bytes = Vec::new();
        push_varvec(&mut egs_bytes, kp_ref.as_slice());
        push_varvec(&mut egs_bytes, hpke_ct.kem_output.as_slice());
        push_varvec(&mut egs_bytes, hpke_ct.ciphertext.as_slice());

        let mut encrypted_welcome_bomb = Vec::new();
        encrypted_welcome_bomb.extend_from_slice(&0x0001u16.to_be_bytes());
        encrypted_welcome_bomb.extend_from_slice(&0x0003u16.to_be_bytes());
        let suite_raw: u16 = suite.into();
        encrypted_welcome_bomb.extend_from_slice(&suite_raw.to_be_bytes());
        push_varvec(&mut encrypted_welcome_bomb, &egs_bytes);
        push_varvec(&mut encrypted_welcome_bomb, &encrypted_gi);

        let inner_err = erin
            .2
            .join_from_welcome_bytes(&encrypted_welcome_bomb, None, |a, d| {
                registry.get(&(a, d)).cloned()
            })
            .err()
            .expect("encrypted Welcome carrying blank-node GroupInfo bomb must fail")
            .to_string();
        assert!(
            inner_err.contains("maximum node slot cap"),
            "encrypted Welcome inner GroupInfo blank-node bomb must abort pre-StagedWelcome, got: {inner_err}"
        );
    }

    // (j) Amplification bombs in `extensions` (> 64), `Commit.proposals` (> 4,096), `UpdatePath`
    //     (> 16 nodes and > 2,000 HPKECiphertexts), and X.509 (`0x0002`) LeafNode credentials MUST
    //     all be rejected pre-OpenMLS!
    // j1. > 64 unknown extensions in GroupInfo.extensions
    let mut ext65 = Vec::new();
    for _ in 0..65 {
        ext65.extend_from_slice(&0xFFFFu16.to_be_bytes());
        ext65.push(0);
    }
    let mut gi_ext_bomb = Vec::new();
    gi_ext_bomb.extend_from_slice(&0x0001u16.to_be_bytes());
    gi_ext_bomb.extend_from_slice(&0x0004u16.to_be_bytes());
    gi_ext_bomb.extend_from_slice(&0x0001u16.to_be_bytes());
    gi_ext_bomb.extend_from_slice(&0x0907u16.to_be_bytes());
    gi_ext_bomb.extend_from_slice(&[1, b'g']);
    gi_ext_bomb.extend_from_slice(&1u64.to_be_bytes());
    gi_ext_bomb.push(0);
    gi_ext_bomb.push(0);
    gi_ext_bomb.push(0);
    gi_ext_bomb.extend_from_slice(&((ext65.len() as u16) | 0x4000).to_be_bytes());
    gi_ext_bomb.extend_from_slice(&ext65);
    gi_ext_bomb.push(0);
    gi_ext_bomb.extend_from_slice(&0u32.to_be_bytes());
    gi_ext_bomb.push(0);
    assert!(
        bba_crypto::inspect_mls_group_info(&gi_ext_bomb)
            .unwrap_err()
            .to_string()
            .contains("extensions vector exceeds maximum count")
    );

    // j2. > 4,096 ProposalRef entries in PublicMessage Commit
    let mut props_4097 = Vec::with_capacity(4_097 * 2);
    for _ in 0..4_097 {
        props_4097.push(2); // ProposalOrRef::Reference
        props_4097.push(0); // empty ref
    }
    let mut prop_bomb = Vec::new();
    prop_bomb.extend_from_slice(&0x0001u16.to_be_bytes());
    prop_bomb.extend_from_slice(&0x0001u16.to_be_bytes());
    prop_bomb.extend_from_slice(&[1, b'g']);
    prop_bomb.extend_from_slice(&1u64.to_be_bytes());
    prop_bomb.push(4);
    prop_bomb.push(0);
    prop_bomb.push(3);
    prop_bomb.extend_from_slice(&((props_4097.len() as u16) | 0x4000).to_be_bytes());
    prop_bomb.extend_from_slice(&props_4097);
    prop_bomb.push(0);
    prop_bomb.push(0);
    prop_bomb.push(0);
    assert!(
        bba_crypto::inspect_mls_commit_message(&prop_bomb)
            .unwrap_err()
            .to_string()
            .contains("proposals vector exceeds maximum count")
    );

    // j3. UpdatePath carrying 17 empty UpdatePathNodes AND UpdatePathNode carrying 2,001 HPKECiphertexts
    let minimal_leaf = |cred_type: u16| -> Vec<u8> {
        let mut l = Vec::new();
        l.push(0); // encryption_key<V>
        l.push(0); // signature_key<V>
        l.extend_from_slice(&cred_type.to_be_bytes());
        l.push(0); // cred body<V>
        l.extend_from_slice(&[0, 0, 0, 0, 0]); // Capabilities 5x<V>
        l.push(2); // LeafNodeSource::update
        l.push(0); // extensions<V>
        l.push(0); // signature<V>
        l
    };
    let build_commit_with_path = |leaf: &[u8], nodes_body: &[u8]| -> Vec<u8> {
        let mut c = Vec::new();
        c.extend_from_slice(&0x0001u16.to_be_bytes());
        c.extend_from_slice(&0x0001u16.to_be_bytes());
        c.extend_from_slice(&[1, b'g']);
        c.extend_from_slice(&1u64.to_be_bytes());
        c.push(4);
        c.push(0);
        c.push(3);
        c.push(0); // empty proposals<V>
        c.push(1); // Some(UpdatePath)
        c.extend_from_slice(leaf);
        let nl = nodes_body.len();
        if nl < 64 {
            c.push(nl as u8);
        } else {
            c.extend_from_slice(&((nl as u16) | 0x4000).to_be_bytes());
        }
        c.extend_from_slice(nodes_body);
        c.push(0); // sig
        c.push(0); // confirmation_tag
        c
    };
    let up17 = build_commit_with_path(&minimal_leaf(0x0001), &[0u8; 17 * 2]);
    assert!(
        bba_crypto::inspect_mls_commit_message(&up17)
            .unwrap_err()
            .to_string()
            .contains("UpdatePath exceeds maximum node count")
    );
    let mut hpke2001_node = Vec::new();
    hpke2001_node.push(0); // encryption_key<V>
    let cts = vec![0u8; 2_001 * 2];
    hpke2001_node.extend_from_slice(&((cts.len() as u16) | 0x4000).to_be_bytes());
    hpke2001_node.extend_from_slice(&cts);
    let up_hpke = build_commit_with_path(&minimal_leaf(0x0001), &hpke2001_node);
    assert!(
        bba_crypto::inspect_mls_commit_message(&up_hpke)
            .unwrap_err()
            .to_string()
            .contains("encrypted_path_secret exceeds maximum leaf cap")
    );

    // j4. X.509 (`0x0002`) credential rejected pre-OpenMLS in LeafNode!
    let x509_commit = build_commit_with_path(&minimal_leaf(0x0002), &[]);
    assert!(
        bba_crypto::inspect_mls_commit_message(&x509_commit)
            .unwrap_err()
            .to_string()
            .contains("Basic (0x0001) required")
    );

    // (k) Recipient `PrivateMessage` visible `content_type` pre-check AND decrypted
    //     `PrivateMessage(Commit)` structural bounds BEFORE OpenMLS `process_message`:
    //     k1. Real `PrivateMessage(Commit)` stuffed into `decrypt_application_bytes` must fail
    //         immediately on `content_type mismatch: expected 1, got 3`.
    //     k2. Real `PrivateMessage(Application)` stuffed into `merge_commit_bytes` must fail
    //         immediately on `content_type mismatch: expected 3, got 1`.
    //     k3. Real AEAD-encrypted `PrivateMessage(Commit)` carrying malicious inner Commit bodies
    //         (4,097 proposals, smuggled `0x0002` `ratchet_tree` inside `GroupContextExtensions`,
    //         and X.509 `0x0002` `UpdatePath` LeafNode) MUST be decrypted read-only and rejected
    //         by our zero-alloc structural bounds validator BEFORE OpenMLS deserializes `CommitIn`,
    //         leaving recipient's group intact and able to merge a legitimate commit afterwards!
    {
        use openmls::prelude::tls_codec::{SecretVLBytes, Serialize as _};
        use openmls::prelude::*;
        use openmls_basic_credential::SignatureKeyPair;
        use openmls_libcrux_crypto::Provider as LibcruxMlsProvider;
        use openmls_traits::storage::{StorageProvider as _, CURRENT_VERSION as MLS_VER};

        // k1 + k2 on live `erin_group_e10`
        let app_into_commit_err = erin
            .2
            .merge_commit_bytes(&mut erin_group_e10, &e10_msg, resolve3)
            .unwrap_err()
            .to_string();
        assert!(
            app_into_commit_err.contains("content_type mismatch: expected 3, got 1"),
            "Application PrivateMessage must fail visible content_type pre-check on merge: {app_into_commit_err}"
        );
        let commit_into_app_err = erin
            .2
            .decrypt_application_bytes(&mut erin_group_e10, &readd_erin_e10.commit_bytes)
            .unwrap_err()
            .to_string();
        assert!(
            commit_into_app_err.contains("content_type mismatch: expected 1, got 3"),
            "Commit PrivateMessage must fail visible content_type pre-check on decrypt_application_bytes: {commit_into_app_err}"
        );

        // k3: Malicious peer (`evil_prov`) creates a real CNSA 2.0 group, adds `erin.2` via real
        //     Welcome, then encrypts malicious `PrivateMessageContent(Commit)` payloads using
        //     the group's actual `SenderDataSecret` and leaf-0 `handshake` ratchet secret!
        #[derive(serde::Serialize, serde::Deserialize)]
        struct TSecret {
            value: SecretVLBytes,
        }
        #[derive(serde::Serialize, serde::Deserialize)]
        struct TSenderDataSecret {
            secret: TSecret,
        }
        #[derive(serde::Serialize, serde::Deserialize)]
        struct TNode {
            secret: TSecret,
        }
        #[derive(serde::Serialize, serde::Deserialize)]
        struct TTree {
            leaf_nodes: Vec<Option<TNode>>,
            parent_nodes: Vec<Option<TNode>>,
            size: u32,
        }
        #[derive(serde::Serialize, serde::Deserialize)]
        struct TMsgSecrets {
            sender_data_secret: TSenderDataSecret,
            secret_tree: TTree,
        }
        #[derive(serde::Serialize, serde::Deserialize)]
        struct TStore {
            message_secrets: TMsgSecrets,
        }
        impl openmls_traits::storage::Entity<MLS_VER> for TStore {}
        impl openmls_traits::storage::traits::MessageSecrets<MLS_VER> for TStore {}

        fn push_vl(out: &mut Vec<u8>, data: &[u8]) {
            let l = data.len();
            if l < 64 {
                out.push(l as u8);
            } else if l < 16_384 {
                out.extend_from_slice(&((l as u16) | 0x4000).to_be_bytes());
            } else {
                out.extend_from_slice(&(u32::try_from(l).unwrap() | 0x8000_0000).to_be_bytes());
            }
            out.extend_from_slice(data);
        }
        fn kdf_expand_label(
            crypto: &impl openmls_traits::crypto::OpenMlsCrypto,
            suite: Ciphersuite,
            secret: &[u8],
            label: &str,
            ctx: &[u8],
            len: usize,
        ) -> Vec<u8> {
            let full = format!("MLS 1.0 {label}");
            let mut info = Vec::new();
            info.extend_from_slice(&(len as u16).to_be_bytes());
            push_vl(&mut info, full.as_bytes());
            push_vl(&mut info, ctx);
            crypto
                .hkdf_expand(suite.hash_algorithm(), secret, &info, len)
                .unwrap()
                .as_slice()
                .to_vec()
        }

        let evil_prov = LibcruxMlsProvider::new().unwrap();
        let evil_root = RootIdentity::generate().unwrap();
        let evil_agent = 77_001u64;
        let evil_dev = 77_002u64;
        let evil_sig =
            SignatureKeyPair::new(bba_crypto::BBA_PQ_MLS_CIPHERSUITE.signature_algorithm())
                .unwrap();
        evil_sig.store(evil_prov.storage()).unwrap();
        let evil_cred = bba_crypto::build_bound_mls_credential(
            evil_agent,
            evil_dev,
            &evil_root,
            evil_sig.public(),
        )
        .unwrap();
        let evil_cwk = CredentialWithKey {
            credential: evil_cred.into(),
            signature_key: evil_sig.public().into(),
        };
        let mut evil_group = MlsGroup::new(
            &evil_prov,
            &evil_sig,
            &MlsGroupCreateConfig::builder()
                .ciphersuite(bba_crypto::BBA_PQ_MLS_CIPHERSUITE)
                .use_ratchet_tree_extension(true)
                .build(),
            evil_cwk,
        )
        .unwrap();
        let victim_kp = erin.2.create_key_package_bytes(false).unwrap();
        let victim_kp_in = match MlsMessageIn::tls_deserialize_exact(&victim_kp)
            .unwrap()
            .extract()
        {
            MlsMessageBodyIn::KeyPackage(kp) => kp
                .validate(evil_prov.crypto(), ProtocolVersion::Mls10)
                .unwrap(),
            other => panic!("expected KP, got {other:?}"),
        };
        let (_add_commit, add_welcome, _gi) = evil_group
            .add_members(&evil_prov, &evil_sig, &[victim_kp_in])
            .unwrap();
        evil_group.merge_pending_commit(&evil_prov).unwrap();
        let welcome_bytes = add_welcome.tls_serialize_detached().unwrap();
        let resolve_evil = |a: u64, d: u64| -> Option<Vec<u8>> {
            if a == evil_agent && d == evil_dev {
                Some(evil_root.public_key_bytes().to_vec())
            } else {
                resolve3(a, d)
            }
        };
        let mut victim_group = erin
            .2
            .join_from_welcome_bytes(&welcome_bytes, None, resolve_evil)
            .unwrap()
            .into_group()
            .unwrap();
        assert_eq!(victim_group.epoch().as_u64(), 1);

        // Extract evil leaf 0's real epoch-1 handshake ratchet secret & sender_data_secret
        let stored: TStore = evil_prov
            .storage()
            .message_secrets::<GroupId, TStore>(evil_group.group_id())
            .unwrap()
            .unwrap();
        let suite = evil_group.ciphersuite();
        let crypto = evil_prov.crypto();
        let root_sec = stored.message_secrets.secret_tree.parent_nodes[0]
            .as_ref()
            .unwrap()
            .secret
            .value
            .as_slice();
        let leaf0_sec =
            kdf_expand_label(crypto, suite, root_sec, "tree", b"left", suite.hash_length());
        let hs0_sec = kdf_expand_label(
            crypto,
            suite,
            &leaf0_sec,
            "handshake",
            b"",
            suite.hash_length(),
        );
        let msg_key = kdf_expand_label(
            crypto,
            suite,
            &hs0_sec,
            "key",
            &0u32.to_be_bytes(),
            suite.aead_key_length(),
        );
        let msg_nonce_base = kdf_expand_label(
            crypto,
            suite,
            &hs0_sec,
            "nonce",
            &0u32.to_be_bytes(),
            suite.aead_nonce_length(),
        );
        let sd_sec = stored
            .message_secrets
            .sender_data_secret
            .secret
            .value
            .as_slice();
        let gid = evil_group.group_id().as_slice();
        let ep = evil_group.epoch().as_u64();

        let seal_private_commit = |commit_content_plain: &[u8]| -> Vec<u8> {
            let reuse_guard = [0x11u8, 0x22, 0x33, 0x44];
            let mut nonce = msg_nonce_base.clone();
            for i in 0..4 {
                nonce[i] ^= reuse_guard[i];
            }
            let mut content_aad = Vec::new();
            push_vl(&mut content_aad, gid);
            content_aad.extend_from_slice(&ep.to_be_bytes());
            content_aad.push(3); // ContentType::Commit
            push_vl(&mut content_aad, &[]); // authenticated_data
            let ct = crypto
                .aead_encrypt(
                    suite.aead_algorithm(),
                    &msg_key,
                    commit_content_plain,
                    &nonce,
                    &content_aad,
                )
                .unwrap();
            let sample = &ct[..ct.len().min(suite.hash_length())];
            let sd_key = kdf_expand_label(
                crypto,
                suite,
                sd_sec,
                "key",
                sample,
                suite.aead_key_length(),
            );
            let sd_nonce = kdf_expand_label(
                crypto,
                suite,
                sd_sec,
                "nonce",
                sample,
                suite.aead_nonce_length(),
            );
            let mut sd_aad = Vec::new();
            push_vl(&mut sd_aad, gid);
            sd_aad.extend_from_slice(&ep.to_be_bytes());
            sd_aad.push(3);
            let mut sd_plain = Vec::with_capacity(12);
            sd_plain.extend_from_slice(&0u32.to_be_bytes()); // leaf_index = 0
            sd_plain.extend_from_slice(&0u32.to_be_bytes()); // generation = 0
            sd_plain.extend_from_slice(&reuse_guard);
            let enc_sd = crypto
                .aead_encrypt(
                    suite.aead_algorithm(),
                    &sd_key,
                    &sd_plain,
                    &sd_nonce,
                    &sd_aad,
                )
                .unwrap();
            let mut wire = Vec::new();
            wire.extend_from_slice(&0x0001u16.to_be_bytes()); // mls10
            wire.extend_from_slice(&0x0002u16.to_be_bytes()); // PrivateMessage
            push_vl(&mut wire, gid);
            wire.extend_from_slice(&ep.to_be_bytes());
            wire.push(3); // ContentType::Commit
            push_vl(&mut wire, &[]); // authenticated_data
            push_vl(&mut wire, &enc_sd);
            push_vl(&mut wire, &ct);
            wire
        };

        // Bomb 1: 4,097 ProposalRefs inside encrypted PrivateMessage(Commit)
        let mut p_body = Vec::new();
        push_vl(&mut p_body, &props_4097);
        p_body.push(0); // UpdatePath = None
        p_body.push(0); // signature<V>
        p_body.push(0); // confirmation_tag<V>
        let priv_prop_bomb = seal_private_commit(&p_body);
        let e_prop = erin
            .2
            .merge_commit_bytes(&mut victim_group, &priv_prop_bomb, resolve_evil)
            .unwrap_err()
            .to_string();
        assert!(
            e_prop.contains("proposals vector exceeds maximum count"),
            "encrypted PrivateMessage(Commit) >4096 proposals must fail pre-OpenMLS: {e_prop}"
        );
        let verified_tx = ExpectedMlsCommitTransition {
            committer_agent_id: evil_agent,
            committer_device_id: evil_dev,
            allowed_add_agents: Vec::new(),
            allowed_remove_agents: Vec::new(),
            allowed_remove_device: None,
        };
        let e_prop_v = erin
            .2
            .merge_verified_commit_bytes(
                &mut victim_group,
                &priv_prop_bomb,
                &verified_tx,
                resolve_evil,
            )
            .unwrap_err()
            .to_string();
        assert!(
            e_prop_v.contains("proposals vector exceeds maximum count"),
            "merge_verified_commit_bytes must also enforce decrypted PrivateMessage(Commit) bounds: {e_prop_v}"
        );

        // Bomb 2: GroupContextExtensions smuggling 0x0002 ratchet_tree inside PrivateMessage(Commit)
        let mut gce_prop = Vec::new();
        gce_prop.push(1); // ProposalOrRef::Proposal
        gce_prop.extend_from_slice(&7u16.to_be_bytes()); // GroupContextExtensions
        let mut gce_exts = Vec::new();
        gce_exts.extend_from_slice(&0x0002u16.to_be_bytes()); // forbidden ratchet_tree ext
        push_vl(&mut gce_exts, &[0u8; 64]);
        push_vl(&mut gce_prop, &gce_exts);
        let mut gce_body = Vec::new();
        push_vl(&mut gce_body, &gce_prop);
        gce_body.push(0); // UpdatePath = None
        gce_body.push(0); // sig
        gce_body.push(0); // conf_tag
        let priv_gce_bomb = seal_private_commit(&gce_body);
        let e_gce = erin
            .2
            .merge_commit_bytes(&mut victim_group, &priv_gce_bomb, resolve_evil)
            .unwrap_err()
            .to_string();
        assert!(
            e_gce.contains("unexpected MLS ratchet_tree extension (0x0002)"),
            "encrypted PrivateMessage(Commit) smuggled 0x0002 must fail pre-OpenMLS: {e_gce}"
        );

        // Bomb 3: X.509 (0x0002) credential in UpdatePath LeafNode inside PrivateMessage(Commit)
        let mut x509_body = Vec::new();
        x509_body.push(0); // empty proposals<V>
        x509_body.push(1); // Some(UpdatePath)
        x509_body.extend_from_slice(&minimal_leaf(0x0002));
        x509_body.push(0); // empty nodes<V>
        x509_body.push(0); // sig
        x509_body.push(0); // conf_tag
        let priv_x509_bomb = seal_private_commit(&x509_body);
        let e_x509 = erin
            .2
            .merge_commit_bytes(&mut victim_group, &priv_x509_bomb, resolve_evil)
            .unwrap_err()
            .to_string();
        assert!(
            e_x509.contains("Basic (0x0001) required"),
            "encrypted PrivateMessage(Commit) X.509 credential must fail pre-OpenMLS: {e_x509}"
        );

        // Confirm victim's group was NOT mutated or corrupted by the rejected bombs: a legitimate
        // self-update PrivateMessage(Commit) from `evil_group` still merges cleanly into epoch 2!
        assert_eq!(victim_group.epoch().as_u64(), 1);
        let (legit_commit, _w, _gi) = evil_group
            .self_update(&evil_prov, &evil_sig, LeafNodeParameters::default())
            .unwrap()
            .into_contents();
        evil_group.merge_pending_commit(&evil_prov).unwrap();
        let legit_bytes = legit_commit.tls_serialize_detached().unwrap();
        erin.2
            .merge_verified_commit_bytes(
                &mut victim_group,
                &legit_bytes,
                &verified_tx,
                resolve_evil,
            )
            .expect("legitimate PrivateMessage(Commit) must still merge cleanly after rejected bombs");
        assert_eq!(victim_group.epoch().as_u64(), 2);
    }
}
