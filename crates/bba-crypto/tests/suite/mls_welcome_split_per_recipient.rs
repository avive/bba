//! Unit and cryptographic integration tests for per-recipient RFC 9420 `Welcome` splitting
//! (`bba_crypto::split_welcome_for_recipients` and `StagedMlsAddCommit::per_target_welcomes`).
//!
//! Verifies that:
//! - Single-recipient `per_target_welcomes[0]` is byte-identical to the OpenMLS `Welcome`.
//! - A 64-device add produces 64 standalone single-secret Welcomes (~6.5 KiB each, < 0.5 MiB
//!   aggregate vs > 6.4 MiB if the shared > 100 KiB Welcome were duplicated 64 times), and every
//!   single recipient adopts its sliced Welcome and decrypts post-add application messages.
//! - Missing `KeyPackageRef`, truncated input, and duplicate `EncryptedGroupSecrets` fail closed.

use bba_crypto::{
    DeviceKeyMaterial, ExpectedMlsDeviceIdentity, MlsAgentClient, WelcomeJoinOutcome,
    split_welcome_for_recipients, validate_welcome_wire_bounds,
};
use bba_proto::CipherSuiteId;
use std::collections::HashMap;

fn make_client(
    agent_id: u64,
    device_id: u64,
    pubkeys: &mut HashMap<(u64, u64), Vec<u8>>,
) -> MlsAgentClient {
    let dev = DeviceKeyMaterial::generate("test-host", CipherSuiteId::HpkeXwingChaCha20Poly1305)
        .expect("generate device key material");
    let signing = dev.signing_identity().expect("device signing identity");
    pubkeys.insert((agent_id, device_id), signing.public_key_bytes().to_vec());
    MlsAgentClient::new_bound(agent_id, device_id, &signing).expect("create bound MLS client")
}

#[test]
fn welcome_split_single_and_64_recipients_roundtrip_and_negative_bounds() {
    let mut pubkeys: HashMap<(u64, u64), Vec<u8>> = HashMap::new();
    let alice_aid = 1u64;
    let alice_did = 1001u64;
    let mut alice = make_client(alice_aid, alice_did, &mut pubkeys);

    // 1. Single-recipient control: `per_target_welcomes[0]` is byte-identical to `welcome_bytes`.
    let bob_aid = 2u64;
    let bob_did = 1002u64;
    let bob = make_client(bob_aid, bob_did, &mut pubkeys);
    let bob_kp = bob.create_key_package_bytes(false).expect("bob kp");
    let bob_exp = ExpectedMlsDeviceIdentity {
        agent_id: bob_aid,
        device_id: bob_did,
        device_signing_pubkey: pubkeys[&(bob_aid, bob_did)].clone(),
    };
    let mut single_group = alice.create_group_for_ds().expect("single ds group");
    let single_staged = alice
        .stage_add_members_from_key_package_bytes(&mut single_group, &[(&bob_kp, &bob_exp)])
        .expect("stage single add");
    assert_eq!(single_staged.per_target_welcomes.len(), 1);
    assert_eq!(
        single_staged.per_target_welcomes[0], single_staged.welcome_bytes,
        "single-recipient sliced Welcome must be byte-identical to OpenMLS Welcome"
    );

    // 2. 64-recipient batch: shared Welcome is > 100 KiB (so 64 copies would exceed 4 MiB),
    //    while 64 sliced Welcomes are ~6.5 KiB each (< 0.5 MiB total) and every recipient joins!
    const N: usize = 64;
    let mut joiners = Vec::with_capacity(N);
    let mut kps = Vec::with_capacity(N);
    let mut exps = Vec::with_capacity(N);
    for i in 0..N {
        let aid = 100 + i as u64;
        let did = 2000 + i as u64;
        let c = make_client(aid, did, &mut pubkeys);
        let kp = c.create_key_package_bytes(false).expect("joiner kp");
        let exp = ExpectedMlsDeviceIdentity {
            agent_id: aid,
            device_id: did,
            device_signing_pubkey: pubkeys[&(aid, did)].clone(),
        };
        joiners.push(c);
        kps.push(kp);
        exps.push(exp);
    }

    let mut group64 = alice.create_group_for_ds().expect("group64");
    let target_refs: Vec<(&[u8], &ExpectedMlsDeviceIdentity)> = kps
        .iter()
        .zip(exps.iter())
        .map(|(kp, exp)| (kp.as_slice(), exp))
        .collect();
    let staged64 = alice
        .stage_add_members_from_key_package_bytes(&mut group64, &target_refs)
        .expect("stage 64-device add");

    assert!(
        staged64.welcome_bytes.len() > 100_000,
        "expected shared 64-recipient Welcome > 100 KiB (got {} B)",
        staged64.welcome_bytes.len()
    );
    assert_eq!(staged64.per_target_welcomes.len(), N);
    let total_sliced_bytes: usize = staged64.per_target_welcomes.iter().map(Vec::len).sum();
    assert!(
        total_sliced_bytes < 512 * 1024,
        "64 sliced Welcomes must fit well under 512 KiB (got {total_sliced_bytes} B)"
    );
    for (idx, w) in staged64.per_target_welcomes.iter().enumerate() {
        assert!(
            w.len() < 10_000,
            "recipient {idx} sliced Welcome must be < 10 KiB (got {} B)",
            w.len()
        );
        let parsed = validate_welcome_wire_bounds(w).expect("sliced Welcome wire bounds");
        assert_eq!(
            parsed.secrets.len(),
            1,
            "recipient {idx} sliced Welcome must hold strictly 1 EncryptedGroupSecrets entry"
        );
    }

    alice
        .merge_pending_commit(&mut group64)
        .expect("alice merge 64-device add");
    let ct = alice
        .encrypt_application_bytes(&mut group64, b"hello-all-64-sliced-welcomes")
        .expect("alice encrypt post-add message");

    let resolve_pk = |aid: u64, did: u64| -> Option<Vec<u8>> { pubkeys.get(&(aid, did)).cloned() };
    for (idx, joiner) in joiners.iter_mut().enumerate() {
        let outcome = joiner
            .join_from_welcome_bytes(
                &staged64.per_target_welcomes[idx],
                Some(&staged64.ratchet_tree_bytes),
                &resolve_pk,
            )
            .unwrap_or_else(|e| panic!("joiner {idx} failed to adopt sliced Welcome: {e}"));
        let WelcomeJoinOutcome::Joined(mut g) = outcome else {
            panic!("joiner {idx} expected Joined outcome");
        };
        let pt = joiner
            .decrypt_application_bytes(&mut g, &ct)
            .unwrap_or_else(|e| panic!("joiner {idx} failed to decrypt post-add msg: {e}"));
        assert_eq!(pt, b"hello-all-64-sliced-welcomes");
    }

    // 3. Negative bounds: unknown KeyPackageRef, truncated bytes, and duplicate secret entry.
    let bogus_ref = [0xAAu8; 48];
    assert!(
        split_welcome_for_recipients(&staged64.welcome_bytes, &[&bogus_ref]).is_err(),
        "unknown KeyPackageRef must fail closed"
    );
    assert!(
        split_welcome_for_recipients(&staged64.welcome_bytes[..12], &[&bogus_ref]).is_err(),
        "truncated Welcome must fail closed"
    );

    // Craft a Welcome duplicating one EncryptedGroupSecrets entry with the same new_member ref.
    let parsed_single =
        validate_welcome_wire_bounds(&single_staged.welcome_bytes).expect("parse single");
    let (nm, kem, ct_sec) = parsed_single.secrets[0];
    let push_v = |dst: &mut Vec<u8>, b: &[u8]| {
        if b.len() < 0x40 {
            dst.push(b.len() as u8);
        } else {
            dst.extend_from_slice(&(0x4000 | b.len() as u16).to_be_bytes());
        }
        dst.extend_from_slice(b);
    };
    let mut dup_secrets = Vec::new();
    for _ in 0..2 {
        push_v(&mut dup_secrets, nm);
        push_v(&mut dup_secrets, kem);
        push_v(&mut dup_secrets, ct_sec);
    }
    let mut dup_welcome = Vec::new();
    dup_welcome.extend_from_slice(&0x0001u16.to_be_bytes());
    dup_welcome.extend_from_slice(&0x0003u16.to_be_bytes());
    dup_welcome.extend_from_slice(&parsed_single.cipher_suite_raw.to_be_bytes());
    push_v(&mut dup_welcome, &dup_secrets);
    push_v(&mut dup_welcome, parsed_single.encrypted_group_info);
    assert!(
        split_welcome_for_recipients(&dup_welcome, &[nm]).is_err(),
        "Welcome with duplicate KeyPackageRef secret entries must fail closed"
    );
}
