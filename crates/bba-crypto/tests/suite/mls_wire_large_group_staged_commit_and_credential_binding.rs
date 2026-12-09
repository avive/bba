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
    inspect_mls_external_commit, inspect_mls_group_info, inspect_mls_key_package,
    ExpectedMlsDeviceIdentity, MlsAgentClient, RootIdentity,
};
use std::collections::HashMap;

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
