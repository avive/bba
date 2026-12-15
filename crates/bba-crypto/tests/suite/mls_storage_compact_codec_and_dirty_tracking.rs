//! Golden round-trip, fail-closed codec, dirty-key tracking, HKDF external-store derivation, and
//! 2,000-leaf CNSA 2.0 Level-5 size/timing tests for compact [`bba_crypto::BbaMlsStorage`].

use bba_crypto::{
    BBA_PQ_MLS_CIPHERSUITE, BbaMlsProvider, BbaMlsStorage, ExpectedMlsDeviceIdentity,
    MLS_STORAGE_CODEC_JSON_V1, MLS_STORAGE_CODEC_POSTCARD_V1, MlsAgentClient,
    MlsStorageDirtyState, PersistedMlsGroupSnapshot, RootIdentity, WelcomeJoinOutcome,
    aes256_gcm_open, aes256_gcm_seal, constant_time_eq_bytes, decode_tagged_storage_value,
    derive_external_store_key_fingerprint, derive_external_store_subkey, encode_json_storage_value,
    encode_postcard_storage_value, random_bytes,
};
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::*;
use openmls_traits::storage::CURRENT_VERSION;
use std::collections::{BTreeSet, HashMap};
use std::time::Instant;

fn make_bound_client(
    agent_id: u64,
    device_id: u64,
    keys: &mut HashMap<(u64, u64), Vec<u8>>,
) -> Result<(RootIdentity, MlsAgentClient, ExpectedMlsDeviceIdentity), Box<dyn std::error::Error>> {
    let signer = RootIdentity::generate()?;
    let pubkey = signer.public_key_bytes().to_vec();
    keys.insert((agent_id, device_id), pubkey.clone());
    let client = MlsAgentClient::new_bound(agent_id, device_id, &signer)?;
    let expected = ExpectedMlsDeviceIdentity {
        agent_id,
        device_id,
        device_signing_pubkey: pubkey,
    };
    Ok((signer, client, expected))
}

#[test]
fn mls_storage_golden_all_18_entities_and_fail_closed_codec_checks()
-> Result<(), Box<dyn std::error::Error>> {
    let mut keys = HashMap::new();
    let (_alice_signer, mut alice, _exp_alice) = make_bound_client(101, 201, &mut keys)?;
    let (_bob_signer, mut bob, expected_bob) = make_bound_client(102, 202, &mut keys)?;

    // Generate KeyPackages so `KeyPackage` and `EncryptionKeyPair` exist in `bob`'s default store.
    let bob_kp_bytes = bob.create_key_package_bytes(false)?;
    let bob_default_entries = bob.provider.storage().export_entries()?;

    // Create a group, add Bob, and stage a self-update proposal on Alice so the group storage
    // holds `Tree`, `GroupContext`, `InterimTranscriptHash`, `ConfirmationTag`,
    // `MlsGroupJoinConfig`, `GroupState`, `OwnLeafNodeIndex`, `EpochSecrets`, `ResumptionPsk`,
    // `MessageSecrets`, `SignatureKeyPair`, `QueuedProposal`, `ProposalQueueRefs`, and
    // `OwnLeafNodes`.
    let mut alice_group = alice.create_group_for_ds()?;
    let gid = alice_group.group_id().as_slice().to_vec();
    let staged_add = alice.stage_add_members_from_key_package_bytes(
        &mut alice_group,
        &[(bob_kp_bytes.as_slice(), &expected_bob)],
    )?;
    alice.merge_pending_commit(&mut alice_group)?;
    let _welcome_outcome = bob.join_from_welcome_bytes(
        &staged_add.welcome_bytes,
        Some(&staged_add.ratchet_tree_bytes),
        |aid, did| keys.get(&(aid, did)).cloned(),
    )?;

    // Exercise `QueuedProposal`, `ProposalQueueRefs`, `OwnLeafNodes`, and `Psk` via real OpenMLS
    // protocol calls on a scratch provider initialized from Alice's group.
    let alice_group_snap = alice
        .export_group_snapshot(&gid)?
        .ok_or("missing alice group snapshot")?;
    let prop_provider = BbaMlsProvider::from_entries(alice_group_snap.entries.clone())?;
    let mut prop_group = MlsGroup::load(prop_provider.storage(), alice_group.group_id())?
        .ok_or("missing reloaded proposal group")?;
    let signer = alice.sig_keys.signer(prop_provider.crypto());
    let (_prop_msg, _prop_ref) = prop_group.propose_self_update(
        &prop_provider,
        &signer,
        LeafNodeParameters::default(),
    )?;

    let ext_psk = ExternalPsk::new(b"golden-external-psk-id".to_vec());
    let psk_id = PreSharedKeyId::new(
        BBA_PQ_MLS_CIPHERSUITE,
        prop_provider.rand(),
        Psk::External(ext_psk),
    )?;
    psk_id.store(&prop_provider, &[0x5Au8; 48])?;

    // Exercise `EpochKeyPairs` via a real OpenMLS `self_update` with `max_past_epochs(1)` so
    // OpenMLS writes and reloads its concrete `EncryptionKeyPair` epoch archive through `0x01`.
    let past_provider = BbaMlsProvider::new()?;
    alice.sig_keys.store(past_provider.storage())?;
    let past_signer = alice.sig_keys.signer(past_provider.crypto());
    let past_cfg = MlsGroupCreateConfig::builder()
        .ciphersuite(BBA_PQ_MLS_CIPHERSUITE)
        .max_past_epochs(1)
        .build();
    let mut past_group = MlsGroup::new(
        &past_provider,
        &past_signer,
        &past_cfg,
        alice.credential_with_key.clone(),
    )?;
    let _self_upd = past_group.self_update(
        &past_provider,
        &past_signer,
        LeafNodeParameters::default(),
    )?;
    past_group.merge_pending_commit(&past_provider)?;

    let prop_entries = prop_provider.storage().export_entries()?;
    let past_entries = past_provider.storage().export_entries()?;

    // Collect every observed label prefix across default + group + proposal + past-epoch storage
    // and verify EVERY ONE of the 18 OpenMLS storage labels carries its exact required codec tag.
    let all_expected_postcard_labels: [&[u8]; 17] = [
        b"KeyPackage",
        b"Psk",
        b"EncryptionKeyPair",
        b"SignatureKeyPair",
        b"EpochKeyPairs",
        b"Tree",
        b"GroupContext",
        b"InterimTranscriptHash",
        b"ConfirmationTag",
        b"OwnLeafNodes",
        b"GroupState",
        b"QueuedProposal",
        b"ProposalQueueRefs",
        b"OwnLeafNodeIndex",
        b"EpochSecrets",
        b"ResumptionPsk",
        b"MessageSecrets",
    ];
    let join_config_label: &[u8] = b"MlsGroupJoinConfig";

    let mut seen_labels: BTreeSet<&[u8]> = BTreeSet::new();
    for (k, v) in bob_default_entries
        .iter()
        .chain(prop_entries.iter())
        .chain(past_entries.iter())
    {
        if k.starts_with(join_config_label) {
            assert_eq!(
                v.first().copied(),
                Some(MLS_STORAGE_CODEC_JSON_V1),
                "MlsGroupJoinConfig must use 0x00 JSON codec tag"
            );
            seen_labels.insert(join_config_label);
            continue;
        }
        let matched = all_expected_postcard_labels
            .iter()
            .copied()
            .find(|lbl| k.starts_with(lbl));
        let lbl = matched.ok_or_else(|| format!("unrecognized storage key prefix: {k:?}"))?;
        assert_eq!(
            v.first().copied(),
            Some(MLS_STORAGE_CODEC_POSTCARD_V1),
            "entity {:?} must use 0x01 Postcard codec tag",
            std::str::from_utf8(lbl)
        );
        seen_labels.insert(lbl);
    }

    assert!(
        seen_labels.contains(join_config_label),
        "MlsGroupJoinConfig must be observed"
    );
    for lbl in all_expected_postcard_labels {
        assert!(
            seen_labels.contains(lbl),
            "expected Postcard entity label {:?} was not exercised",
            std::str::from_utf8(lbl)
        );
    }
    assert_eq!(
        seen_labels.len(),
        18,
        "all 18 OpenMLS storage entity types (17 Postcard + 1 JSON) must be verified"
    );

    // Reload every entry into brand-new providers and verify OpenMLS reads back the complete
    // groups (including queued proposal, own leaf node, external PSK commit, and epoch key pairs).
    let reloaded = BbaMlsProvider::from_entries(prop_entries.clone())?;
    let mut reloaded_grp = MlsGroup::load(reloaded.storage(), alice_group.group_id())?
        .ok_or("reloaded group missing")?;
    assert_eq!(reloaded_grp.epoch(), alice_group.epoch());
    assert_eq!(reloaded_grp.pending_proposals().count(), 1);
    assert_eq!(reloaded.storage().export_entries()?, prop_entries);

    // Committing an external PSK proposal exercises OpenMLS decoding the `0x01`-tagged `Psk` entry.
    let reloaded_signer = alice.sig_keys.signer(reloaded.crypto());
    let _psk_prop = reloaded_grp.propose_pre_shared_key(&reloaded, &reloaded_signer, psk_id)?;
    let _committed = reloaded_grp.commit_to_pending_proposals(&reloaded, &reloaded_signer)?;
    reloaded_grp.merge_pending_commit(&reloaded)?;
    assert_eq!(reloaded_grp.epoch().as_u64(), alice_group.epoch().as_u64() + 1);

    let reloaded_past = BbaMlsProvider::from_entries(past_entries.clone())?;
    let reloaded_past_grp = MlsGroup::load(reloaded_past.storage(), past_group.group_id())?
        .ok_or("reloaded past-epoch group missing")?;
    assert_eq!(reloaded_past_grp.epoch(), past_group.epoch());
    assert_eq!(reloaded_past.storage().export_entries()?, past_entries);

    // Negative / fail-closed codec checks: empty, bare JSON (no tag), unknown tag, trailing bytes.
    assert!(decode_tagged_storage_value::<u64>(&[]).is_err());
    assert!(decode_tagged_storage_value::<serde_json::Value>(b"{\"legacy\":true}").is_err());
    assert!(decode_tagged_storage_value::<u64>(&[0x02, 0x01]).is_err());
    assert!(decode_tagged_storage_value::<u64>(&[0xFF, 0x01]).is_err());

    let mut tagged_pc = encode_postcard_storage_value(&42u64)?;
    assert_eq!(tagged_pc[0], MLS_STORAGE_CODEC_POSTCARD_V1);
    assert_eq!(decode_tagged_storage_value::<u64>(&tagged_pc)?, 42u64);
    tagged_pc.push(0x00);
    assert!(
        decode_tagged_storage_value::<u64>(&tagged_pc).is_err(),
        "trailing Postcard bytes must be rejected fail-closed"
    );

    let tagged_json = encode_json_storage_value(&42u64)?;
    assert_eq!(tagged_json[0], MLS_STORAGE_CODEC_JSON_V1);
    assert_eq!(decode_tagged_storage_value::<u64>(&tagged_json)?, 42u64);

    // Overlay validation: reject non-MessageSecrets key and reject non-0x01 value tag.
    let store = BbaMlsStorage::new();
    let mut bad_key = b"Tree".to_vec();
    bad_key.extend_from_slice(&CURRENT_VERSION.to_be_bytes());
    assert!(
        store
            .overlay_message_secrets_entry(bad_key, vec![MLS_STORAGE_CODEC_POSTCARD_V1, 0x01])
            .is_err()
    );
    let mut ms_key = b"MessageSecrets[1]".to_vec();
    ms_key.extend_from_slice(&CURRENT_VERSION.to_be_bytes());
    assert!(
        store
            .overlay_message_secrets_entry(ms_key, vec![MLS_STORAGE_CODEC_JSON_V1, b'{', b'}'])
            .is_err()
    );

    Ok(())
}

#[test]
fn mls_storage_dirty_tracking_message_secrets_overlay_and_hkdf_derivation()
-> Result<(), Box<dyn std::error::Error>> {
    let mut keys = HashMap::new();
    let (alice_signer, mut alice, _exp_alice) = make_bound_client(201, 301, &mut keys)?;
    let (bob_signer, mut bob, expected_bob) = make_bound_client(202, 302, &mut keys)?;

    let bob_kp = bob.create_key_package_bytes(false)?;
    let mut alice_grp = alice.create_group_for_ds()?;
    let gid = alice_grp.group_id().as_slice().to_vec();
    assert_eq!(
        alice.group_dirty_state(&gid)?,
        Some(MlsStorageDirtyState::FullGroup),
        "newly created group must be marked FullGroup dirty"
    );

    let staged = alice.stage_add_members_from_key_package_bytes(
        &mut alice_grp,
        &[(bob_kp.as_slice(), &expected_bob)],
    )?;
    alice.merge_pending_commit(&mut alice_grp)?;

    let bob_join = bob.join_from_welcome_bytes(
        &staged.welcome_bytes,
        Some(&staged.ratchet_tree_bytes),
        |aid, did| keys.get(&(aid, did)).cloned(),
    )?;
    let _bob_grp = match bob_join {
        WelcomeJoinOutcome::Joined(g) => g,
        WelcomeJoinOutcome::AlreadyJoined { .. } => {
            return Err("expected fresh Welcome join".into());
        }
    };

    // Simulate clean load into lazy clients via `export_client_core_snapshot` + `insert_group_snapshot`.
    let alice_base_snap = alice
        .export_group_snapshot(&gid)?
        .ok_or("alice group snap")?;
    let bob_base_snap = bob.export_group_snapshot(&gid)?.ok_or("bob group snap")?;

    let alice_core = alice.export_client_core_snapshot()?;
    assert!(alice_core.groups.is_empty());
    let mut alice_lazy = MlsAgentClient::from_bound_snapshot(201, 301, &alice_signer, &alice_core)?;
    assert!(!alice_lazy.has_loaded_group(&gid));
    alice_lazy.insert_group_snapshot(&alice_base_snap, None)?;
    assert!(alice_lazy.has_loaded_group(&gid));
    assert_eq!(
        alice_lazy.group_dirty_state(&gid)?,
        Some(MlsStorageDirtyState::Clean)
    );

    let bob_core = bob.export_client_core_snapshot()?;
    let mut bob_lazy = MlsAgentClient::from_bound_snapshot(202, 302, &bob_signer, &bob_core)?;
    bob_lazy.insert_group_snapshot(&bob_base_snap, None)?;
    assert_eq!(
        bob_lazy.group_dirty_state(&gid)?,
        Some(MlsStorageDirtyState::Clean)
    );

    // 1. Encrypting an application message dirties ONLY `MessageSecrets`!
    let mut alice_lazy_grp = alice_lazy.load_group(&gid)?.ok_or("load alice lazy grp")?;
    let ct1 = alice_lazy.encrypt_application_bytes(&mut alice_lazy_grp, b"first fast-path msg")?;
    assert_eq!(
        alice_lazy.group_dirty_state(&gid)?,
        Some(MlsStorageDirtyState::MessageSecretsOnly),
        "encrypting an application message must dirty strictly MessageSecrets"
    );
    let (ms_key_1, ms_val_1) = alice_lazy
        .export_group_message_secrets_entry(&gid)?
        .ok_or("missing exported MessageSecrets entry")?;
    assert_eq!(ms_val_1[0], MLS_STORAGE_CODEC_POSTCARD_V1);
    alice_lazy.clear_group_dirty_keys(&gid)?;
    assert_eq!(
        alice_lazy.group_dirty_state(&gid)?,
        Some(MlsStorageDirtyState::Clean)
    );

    // 2. Reload Alice from the UNCHANGED base `<grp>.enc` snapshot + `.secrets.enc` overlay and
    //    encrypt a second message: generation advances cleanly without nonce reuse!
    let mut alice_reloaded =
        MlsAgentClient::from_bound_snapshot(201, 301, &alice_signer, &alice_core)?;
    alice_reloaded.insert_group_snapshot(
        &alice_base_snap,
        Some((ms_key_1.as_slice(), ms_val_1.as_slice())),
    )?;
    assert_eq!(
        alice_reloaded.group_dirty_state(&gid)?,
        Some(MlsStorageDirtyState::Clean)
    );
    let mut alice_reloaded_grp = alice_reloaded
        .load_group(&gid)?
        .ok_or("load alice reloaded grp")?;
    let ct2 =
        alice_reloaded.encrypt_application_bytes(&mut alice_reloaded_grp, b"second after overlay")?;
    assert_eq!(
        alice_reloaded.group_dirty_state(&gid)?,
        Some(MlsStorageDirtyState::MessageSecretsOnly)
    );

    // 3. Bob decrypts BOTH messages and sees `MessageSecretsOnly` dirty classification!
    let mut bob_lazy_grp = bob_lazy.load_group(&gid)?.ok_or("load bob lazy grp")?;
    let dec1 = bob_lazy.decrypt_application_with_sender_bytes(&mut bob_lazy_grp, &ct1)?;
    assert_eq!(dec1.plaintext, b"first fast-path msg");
    assert_eq!(
        bob_lazy.group_dirty_state(&gid)?,
        Some(MlsStorageDirtyState::MessageSecretsOnly),
        "decrypting an application message must dirty strictly MessageSecrets"
    );
    let dec2 = bob_lazy.decrypt_application_with_sender_bytes(&mut bob_lazy_grp, &ct2)?;
    assert_eq!(dec2.plaintext, b"second after overlay");

    // 4. Staging a commit dirties non-MessageSecrets keys (`FullGroup`).
    let (_carol_signer, carol, expected_carol) = make_bound_client(203, 303, &mut keys)?;
    let carol_kp = carol.create_key_package_bytes(false)?;
    alice_reloaded.clear_group_dirty_keys(&gid)?;
    let _staged2 = alice_reloaded.stage_add_members_from_key_package_bytes(
        &mut alice_reloaded_grp,
        &[(carol_kp.as_slice(), &expected_carol)],
    )?;
    assert_eq!(
        alice_reloaded.group_dirty_state(&gid)?,
        Some(MlsStorageDirtyState::FullGroup),
        "staging a commit must classify as FullGroup"
    );

    // 5. External-store HKDF-SHA-384 fingerprint & subkey derivation domain separation.
    let root_key_a = [0x11u8; 32];
    let root_key_b = [0x22u8; 32];
    let fp_a = derive_external_store_key_fingerprint(
        &root_key_a,
        "agt_1",
        "dev_1",
        "https://hyperground.net",
    )?;
    let fp_a_repeat = derive_external_store_key_fingerprint(
        &root_key_a,
        "agt_1",
        "dev_1",
        "https://hyperground.net",
    )?;
    let fp_b = derive_external_store_key_fingerprint(
        &root_key_b,
        "agt_1",
        "dev_1",
        "https://hyperground.net",
    )?;
    let fp_origin = derive_external_store_key_fingerprint(
        &root_key_a,
        "agt_1",
        "dev_1",
        "https://other.example",
    )?;
    assert!(constant_time_eq_bytes(&fp_a, &fp_a_repeat));
    assert!(!constant_time_eq_bytes(&fp_a, &fp_b));
    assert!(!constant_time_eq_bytes(&fp_a, &fp_origin));

    let k_grp = derive_external_store_subkey(
        &root_key_a,
        b"bba-mls-group-hkdf-v1",
        b"agt_1\0dev_1\0https://hyperground.net\0grp_1",
    )?;
    let k_sec = derive_external_store_subkey(
        &root_key_a,
        b"bba-mls-secrets-hkdf-v1",
        b"agt_1\0dev_1\0https://hyperground.net\0grp_1",
    )?;
    assert!(!constant_time_eq_bytes(&*k_grp, &*k_sec));

    Ok(())
}

#[test]
fn mls_storage_2000_leaf_cnsa2_compact_tree_size_and_sealed_container_bounds()
-> Result<(), Box<dyn std::error::Error>> {
    // Build a real 33-member External Commit tree (populating real compact-v2 leaves and real
    // ML-KEM-1024 internal parent nodes along the full tree height) so our 2,000-leaf synthetic
    // sizing estimate uses authentic CNSA 2.0 Level-5 cryptographic key material while finishing
    // quickly.
    let mut keys = HashMap::new();
    let (_alice_s, mut alice, _exp_alice) = make_bound_client(1000, 2000, &mut keys)?;
    let mut group = alice.create_group_for_ds()?;
    let gid = group.group_id().as_slice().to_vec();

    let mut owned_targets: Vec<(Vec<u8>, ExpectedMlsDeviceIdentity)> = Vec::with_capacity(31);
    for i in 1..=31u64 {
        let (_s, c, exp) = make_bound_client(1000 + i, 2000 + i, &mut keys)?;
        let kp = c.create_key_package_bytes(false)?;
        owned_targets.push((kp, exp));
    }
    let kp_refs: Vec<(&[u8], &ExpectedMlsDeviceIdentity)> = owned_targets
        .iter()
        .map(|(kp, exp)| (kp.as_slice(), exp))
        .collect();
    let staged_32 = alice.stage_add_members_from_key_package_bytes(&mut group, &kp_refs)?;
    alice.merge_pending_commit(&mut group)?;

    let (_joiner_s, mut joiner, _exp_joiner) = make_bound_client(1032, 2032, &mut keys)?;
    let staged_ext = joiner.stage_external_commit_bytes(
        &staged_32.group_info_bytes,
        Some(&staged_32.ratchet_tree_bytes),
        |aid, did| keys.get(&(aid, did)).cloned(),
    )?;
    let _ext_group = joiner.promote_staged_external_commit(staged_ext)?;

    // Measure compact Postcard vs legacy JSON ratio on the real 33-member group snapshot.
    let real_33_snap = joiner
        .export_group_snapshot(&gid)?
        .ok_or("missing 33-member snapshot")?;
    let real_33_tree_bytes = real_33_snap
        .entries
        .iter()
        .find(|(k, _)| k.starts_with(b"Tree"))
        .map(|(_, v)| v.len())
        .ok_or("missing Tree entry in 33-member snapshot")?;
    let ext_tree_in = RatchetTreeIn::tls_deserialize_exact(&staged_32.ratchet_tree_bytes)?;
    let real_33_json_bytes = serde_json::to_vec(&ext_tree_in)?.len();
    assert!(
        real_33_tree_bytes * 2 < real_33_json_bytes,
        "compact Postcard Tree ({real_33_tree_bytes} B) must be >2x smaller than JSON ({real_33_json_bytes} B)"
    );

    // Synthetic sizing estimate (NOT a loadable 2,000-member `<grp>.enc`): clones one real
    // compact-v2 LeafNode and one real populated ML-KEM-1024 ParentNode from the 33-member
    // External Commit tree across all 3,999 tree positions under a synthetic `Tree_2000` key with
    // 33-member ancillary entries to estimate upper-bound full-tree TLS, 0x01 Postcard, and sealed
    // `BBAGRP01` container sizes. See `mls_storage_real_2000_distinct_device_group_save_reload_roundtrip`
    // below for a real loadable 2,000-distinct-device save/reload measurement.
    let joiner_grp = joiner.load_group(&gid)?.ok_or("missing joiner group")?;
    let real_tree = joiner_grp.export_ratchet_tree();
    let real_tree_tls = real_tree.tls_serialize_detached()?;
    let real_tree_in = RatchetTreeIn::tls_deserialize_exact(&real_tree_tls)?;
    // Identify one real LeafNode (RFC 9420 NodeType = 1) and one real populated ML-KEM-1024
    // ParentNode (RFC 9420 NodeType = 2) directly via TLS wire tag without touching private types.
    let sample_leaf_node = real_tree_in
        .nodes()
        .find(|n| {
            n.tls_serialize_detached()
                .ok()
                .and_then(|b| b.first().copied())
                == Some(1)
        })
        .ok_or("expected leaf node in 33-member tree")?
        .clone();
    let sample_parent_node = real_tree_in
        .nodes()
        .find(|n| {
            n.tls_serialize_detached()
                .ok()
                .and_then(|b| b.first().copied())
                == Some(2)
        })
        .ok_or("expected populated ML-KEM-1024 parent node in External Commit tree")?
        .clone();

    const LEAVES_2000: usize = 2_000;
    const NODES_2000: usize = 2 * LEAVES_2000 - 1;
    let mut full_nodes = Vec::with_capacity(NODES_2000);
    for idx in 0..NODES_2000 {
        if idx % 2 == 0 {
            full_nodes.push(Some(sample_leaf_node.clone()));
        } else {
            full_nodes.push(Some(sample_parent_node.clone()));
        }
    }

    let t0 = Instant::now();
    let tls_2000 = full_nodes.tls_serialize_detached()?;
    let tree_2000 = RatchetTreeIn::tls_deserialize_exact(&tls_2000)?;
    let postcard_tree_2000 = encode_postcard_storage_value(&tree_2000)?;
    let t_encode = t0.elapsed();

    // Build a synthetic sealed `BBAGRP01` estimate holding the cloned 2,000-leaf compact Tree
    // plus the non-Tree ancillary entries from `real_33_snap`.
    let mut entries_2000: Vec<(Vec<u8>, Vec<u8>)> = real_33_snap
        .entries
        .iter()
        .filter(|(k, _)| !k.starts_with(b"Tree"))
        .cloned()
        .collect();
    entries_2000.push((b"Tree_2000".to_vec(), postcard_tree_2000.clone()));
    let snap_2000 = PersistedMlsGroupSnapshot {
        group_id: gid,
        entries: entries_2000,
    };

    let ext_key = random_bytes::<32>()?;
    let key_fp =
        derive_external_store_key_fingerprint(&ext_key, "agt_bench", "dev_bench", "https://hg.net")?;
    let subkey = derive_external_store_subkey(
        &ext_key,
        b"bba-mls-group-hkdf-v1",
        b"agt_bench\0dev_bench\0https://hg.net\0grp_2000",
    )?;
    let mut aad = b"bba-mls-group-v1:grp_2000\0".to_vec();
    aad.extend_from_slice(&key_fp);

    let t_seal_start = Instant::now();
    let plain_2000 = postcard::to_allocvec(&snap_2000)?;
    let (nonce, ct) = aes256_gcm_seal(&subkey, &aad, &plain_2000)?;
    let sealed_len = 8 + 16 + 12 + ct.len();
    let opened = aes256_gcm_open(&subkey, &nonce, &aad, &ct)?;
    let (decoded_snap, trailing) = postcard::take_from_bytes::<PersistedMlsGroupSnapshot>(&opened)?;
    assert!(trailing.is_empty());
    let t_seal_open = t_seal_start.elapsed();

    let decoded_tree_val = decoded_snap
        .entries
        .iter()
        .find(|(k, _)| k.as_slice() == b"Tree_2000")
        .map(|(_, v)| v.as_slice())
        .ok_or("missing decoded 2000-leaf tree")?;
    let decoded_tree: RatchetTreeIn = decode_tagged_storage_value(decoded_tree_val)?;
    assert_eq!(decoded_tree.leaves().count(), LEAVES_2000);

    const MIB: usize = 1024 * 1024;
    eprintln!(
        "2000-leaf CNSA2 Level-5 synthetic sizing estimate (cloned leaf/parent + 33-member ancillary): tls_ratchet_tree={:.2} MiB, postcard_tree={:.2} MiB, sealed_grp_enc={:.2} MiB (encode={:?}, seal+open+decode={:?})",
        tls_2000.len() as f64 / MIB as f64,
        postcard_tree_2000.len() as f64 / MIB as f64,
        sealed_len as f64 / MIB as f64,
        t_encode,
        t_seal_open,
    );

    assert!(
        tls_2000.len() <= 32 * MIB,
        "2,000-leaf synthetic estimate TLS RatchetTree exceeded 32 MiB: {} B",
        tls_2000.len()
    );
    assert!(
        postcard_tree_2000.len() <= 32 * MIB,
        "2,000-leaf synthetic estimate compact Postcard Tree exceeded 32 MiB: {} B",
        postcard_tree_2000.len()
    );
    assert!(
        sealed_len <= 40 * MIB,
        "2,000-leaf synthetic estimate sealed <grp_id>.enc exceeded 40 MiB safety margin (< 48 MiB cap): {sealed_len} B"
    );

    Ok(())
}

#[test]
#[ignore = "heavy real 2,000-distinct-device PQ-MLS group save/reload measurement; run explicitly with --run-ignored only"]
fn mls_storage_real_2000_distinct_device_group_save_reload_roundtrip()
-> Result<(), Box<dyn std::error::Error>> {
    const TOTAL_DEVICES: usize = 2_000;
    const ADD_BATCH_SIZE: usize = 200;

    let t_build_start = Instant::now();
    let mut keys = HashMap::new();
    let (_alice_s, mut alice, _exp_alice) = make_bound_client(10_000, 20_000, &mut keys)?;
    let mut alice_group = alice.create_group_for_ds()?;
    let gid = alice_group.group_id().as_slice().to_vec();

    // Add 1,998 distinct bound devices in batches so the group holds 1,999 distinct leaves
    // with authentic per-device ML-DSA-87 + ML-KEM-1024 credentials and KeyPackages.
    let mut next_idx = 1usize;
    let mut latest_gi_bytes = Vec::new();
    let mut latest_tree_bytes = Vec::new();
    while next_idx < TOTAL_DEVICES - 1 {
        let batch_end = (next_idx + ADD_BATCH_SIZE).min(TOTAL_DEVICES - 1);
        let mut owned_batch: Vec<(Vec<u8>, ExpectedMlsDeviceIdentity)> =
            Vec::with_capacity(batch_end - next_idx);
        for i in next_idx..batch_end {
            let (_s, c, exp) =
                make_bound_client(10_000 + i as u64, 20_000 + i as u64, &mut keys)?;
            let kp = c.create_key_package_bytes(false)?;
            owned_batch.push((kp, exp));
        }
        let kp_refs: Vec<(&[u8], &ExpectedMlsDeviceIdentity)> = owned_batch
            .iter()
            .map(|(kp, exp)| (kp.as_slice(), exp))
            .collect();
        let staged = alice.stage_add_members_from_key_package_bytes(&mut alice_group, &kp_refs)?;
        alice.merge_pending_commit(&mut alice_group)?;
        latest_gi_bytes = staged.group_info_bytes;
        latest_tree_bytes = staged.ratchet_tree_bytes;
        next_idx = batch_end;
    }
    assert_eq!(alice_group.members().count(), TOTAL_DEVICES - 1);

    // Join the 2,000th distinct bound device via a real External Commit, populating real
    // ML-KEM-1024 internal parent nodes along its copath and verifying all 1,999 prior leaves.
    let (joiner_signer, mut joiner, _exp_joiner) = make_bound_client(
        10_000 + (TOTAL_DEVICES - 1) as u64,
        20_000 + (TOTAL_DEVICES - 1) as u64,
        &mut keys,
    )?;
    let staged_ext = joiner.stage_external_commit_bytes(
        &latest_gi_bytes,
        Some(&latest_tree_bytes),
        |aid, did| keys.get(&(aid, did)).cloned(),
    )?;
    let ext_commit_bytes = staged_ext.commit_bytes.clone();
    let joiner_group = joiner.promote_staged_external_commit(staged_ext)?;
    assert_eq!(joiner_group.members().count(), TOTAL_DEVICES);
    let t_build = t_build_start.elapsed();

    // Export the real 2,000-distinct-device group snapshot, seal it into a real Postcard +
    // AES-256-GCM container, reopen and import it into a fresh bound `MlsAgentClient`, load the
    // group via OpenMLS, verify all 2,000 distinct members, and prove live encryption/decryption
    // after reload!
    let snap = joiner
        .export_group_snapshot(&gid)?
        .ok_or("missing real 2,000-device group snapshot")?;
    let real_tree_bytes = snap
        .entries
        .iter()
        .find(|(k, _)| k.starts_with(b"Tree"))
        .map(|(_, v)| v.len())
        .ok_or("missing real Tree entry in 2,000-device snapshot")?;
    let ancillary_bytes: usize = snap
        .entries
        .iter()
        .filter(|(k, _)| !k.starts_with(b"Tree"))
        .map(|(k, v)| k.len() + v.len())
        .sum();
    let real_tls_tree_bytes = joiner_group
        .export_ratchet_tree()
        .tls_serialize_detached()?
        .len();

    let ext_key = random_bytes::<32>()?;
    let key_fp =
        derive_external_store_key_fingerprint(&ext_key, "agt_real", "dev_real", "https://hg.net")?;
    let subkey = derive_external_store_subkey(
        &ext_key,
        b"bba-mls-group-hkdf-v1",
        b"agt_real\0dev_real\0https://hg.net\0grp_real_2000",
    )?;
    let mut aad = b"bba-mls-group-v1:grp_real_2000\0".to_vec();
    aad.extend_from_slice(&key_fp);

    let t_save_start = Instant::now();
    let plain_bytes = postcard::to_allocvec(&snap)?;
    let (nonce, ct) = aes256_gcm_seal(&subkey, &aad, &plain_bytes)?;
    let sealed_len = 8 + 16 + 12 + ct.len();
    let t_save = t_save_start.elapsed();

    let t_reload_start = Instant::now();
    let opened = aes256_gcm_open(&subkey, &nonce, &aad, &ct)?;
    let (decoded_snap, trailing) = postcard::take_from_bytes::<PersistedMlsGroupSnapshot>(&opened)?;
    assert!(trailing.is_empty());
    let mut reloaded_client = MlsAgentClient::new_bound(
        10_000 + (TOTAL_DEVICES - 1) as u64,
        20_000 + (TOTAL_DEVICES - 1) as u64,
        &joiner_signer,
    )?;
    reloaded_client.insert_group_snapshot(&decoded_snap, None)?;
    let mut reloaded_group = reloaded_client
        .load_group(&gid)?
        .ok_or("failed to load real 2,000-device group after reload")?;
    let t_reload = t_reload_start.elapsed();

    assert_eq!(reloaded_group.members().count(), TOTAL_DEVICES);
    assert_eq!(reloaded_client.group_tree_decode_count(&gid), Some(1));

    // Prove post-reload live messaging works with Alice after Alice processes the External Commit.
    alice.merge_commit_bytes(&mut alice_group, &ext_commit_bytes, |aid, did| {
        keys.get(&(aid, did)).cloned()
    })?;
    assert_eq!(alice_group.members().count(), TOTAL_DEVICES);
    let ct_msg =
        reloaded_client.encrypt_application_bytes(&mut reloaded_group, b"real-2000-device-ok")?;
    let dec = alice.decrypt_application_with_sender_bytes(&mut alice_group, &ct_msg)?;
    assert_eq!(dec.plaintext, b"real-2000-device-ok");

    const MIB: usize = 1024 * 1024;
    eprintln!(
        "real 2000-distinct-device CNSA2 Level-5 group: tls_ratchet_tree={:.2} MiB, postcard_tree={:.2} MiB, ancillary={} B ({} entries), sealed_grp_enc={:.2} MiB (build={:?}, seal={:?}, open+import+load={:?})",
        real_tls_tree_bytes as f64 / MIB as f64,
        real_tree_bytes as f64 / MIB as f64,
        ancillary_bytes,
        snap.entries.len(),
        sealed_len as f64 / MIB as f64,
        t_build,
        t_save,
        t_reload,
    );

    assert!(
        sealed_len <= 48 * MIB,
        "real 2,000-distinct-device sealed <grp_id>.enc exceeded 48 MiB cap: {sealed_len} B"
    );
    Ok(())
}
