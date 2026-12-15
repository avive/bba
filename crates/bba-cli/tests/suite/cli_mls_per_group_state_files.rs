//! Per-group encrypted MLS state file tests (`schema_version = 2` + sibling
//! `<mls-state-filename>.groups/<canonical_device_id>/`):
//! - Lazy on-demand group loading (unloaded groups remain untouched on disk)
//! - `<grp>.secrets.enc` fast path on same-epoch ratchet updates vs full `<grp>.enc` rewrite +
//!   `.secrets.enc` unlink on epoch advance
//! - Constant-time `key_fp` mismatch quarantine on fresh state (`group_index_generation == 0`) vs
//!   fail-closed `InvalidInput` on established state vs `Unauthorized` on tampered ciphertext
//! - Fail-closed rollback detection (BEHIND `index.enc`, `<grp>.enc`, `.secrets.enc`, missing
//!   `<grp>.enc`) vs upward forward reconciliation (AHEAD `index.enc`, AHEAD `<grp>.enc` with
//!   stale `.secrets.enc`, missing `index.enc` rebuild)
//! - Isolated `.pending.enc` staging/read/unlink, orphan `.tmp` sweep, device recovery rotation
//!   leaving `<old_dev>/` intact, and `--wipe-local` device-scoped directory cleanup.

use bba_cli::mls_state::{
    LocalFileWipeOutcome, MAGIC_GROUP_INDEX_V1, MAGIC_GROUP_PENDING_COMMIT_V1,
    MAGIC_GROUP_SECRETS_V1, MAGIC_GROUP_STATE_V1, MLS_STATE_SCHEMA_VERSION,
    MlsStateRotationOutcome, PendingCommitReplayPayload, PendingLocalMlsCommit,
    acquire_mls_state_lock, canonical_device_id, canonical_group_id, device_groups_dir,
    load_or_init_mls_state, rotate_mls_state_for_device_recovery, wipe_mls_state_if_owned,
};
use bba_crypto::{
    ExpectedMlsDeviceIdentity, MlsAgentClient, RootIdentity, WelcomeJoinOutcome, random_bytes,
};
use bba_proto::{ErrorCode, IdKind, format_typed_id};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

struct TestDir(PathBuf);

impl TestDir {
    #[allow(clippy::expect_used, reason = "test tempdir helper")]
    fn new(prefix: &str) -> Self {
        let salt = random_bytes::<8>().expect("random salt");
        let mut hex = String::with_capacity(16);
        for b in salt {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{b:02x}");
        }
        let path = std::env::temp_dir().join(format!("bba-{prefix}-{hex}"));
        std::fs::create_dir_all(&path).expect("create test tempdir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[allow(clippy::expect_used, reason = "test helper writes mode 0600 file")]
fn write_file_0600(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).expect("write file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).expect("chmod 0600");
    }
}

#[test]
#[allow(clippy::expect_used, reason = "per-group MLS state test assertions")]
fn lazy_group_load_and_secrets_fast_path_vs_full_group_rewrite() {
    let dir = TestDir::new("mls-per-group-lazy-secrets");
    let state_path = dir.path().join("mls-state.enc");
    let pass = b"per-group-lazy-secrets-passphrase";
    let origin = "https://hg.example";

    let alice_raw = 31_001u64;
    let alice_dev_raw = 32_001u64;
    let bob_raw = 31_002u64;
    let bob_dev_raw = 32_002u64;
    let carol_raw = 31_003u64;
    let carol_dev_raw = 32_003u64;

    let alice_id = format_typed_id(IdKind::Agent, alice_raw);
    let alice_dev = format_typed_id(IdKind::Device, alice_dev_raw);
    let chn_a = format_typed_id(IdKind::Channel, 33_001);
    let chn_b = format_typed_id(IdKind::Channel, 33_002);
    let canon_a = canonical_group_id(&chn_a).expect("canon a");
    let canon_b = canonical_group_id(&chn_b).expect("canon b");
    let canon_dev = canonical_device_id(&alice_dev).expect("canon dev");
    let dev_dir = device_groups_dir(&state_path, &canon_dev).expect("dev dir");

    let alice_signer = RootIdentity::generate().expect("alice signer");
    let bob_signer = RootIdentity::generate().expect("bob signer");
    let carol_signer = RootIdentity::generate().expect("carol signer");
    let alice_pk = alice_signer.public_key_bytes().to_vec();
    let bob_pk = bob_signer.public_key_bytes().to_vec();
    let carol_pk = carol_signer.public_key_bytes().to_vec();

    let mut bob_mls = MlsAgentClient::new_bound(bob_raw, bob_dev_raw, &bob_signer).expect("bob");
    let bob_kp = bob_mls.create_key_package_bytes(false).expect("bob kp");
    let bob_expected = ExpectedMlsDeviceIdentity {
        agent_id: bob_raw,
        device_id: bob_dev_raw,
        device_signing_pubkey: bob_pk.clone(),
    };

    let mut gid_a;
    let gid_b;
    let mut bob_grp_a;
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock init");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &alice_id,
            &alice_dev,
            origin,
            &alice_signer,
            10_000,
            &lock,
        )
        .expect("init fresh");
        assert!(!loaded.existed);
        assert_eq!(loaded.state.schema_version, MLS_STATE_SCHEMA_VERSION);
        assert_eq!(loaded.state.group_index_generation, 0);

        // Group A has Alice + Bob (epoch 1); Group B has Alice only (epoch 0).
        let mut grp_a = loaded.client.create_group_for_ds().expect("grp a");
        let staged_add = loaded
            .client
            .stage_add_members_from_key_package_bytes(
                &mut grp_a,
                &[(bob_kp.as_slice(), &bob_expected)],
            )
            .expect("stage add bob");
        loaded
            .client
            .merge_pending_commit(&mut grp_a)
            .expect("merge add bob");
        bob_grp_a = match bob_mls
            .join_from_welcome_bytes(
                &staged_add.welcome_bytes,
                Some(&staged_add.ratchet_tree_bytes),
                |aid, did| {
                    if aid == alice_raw && did == alice_dev_raw {
                        Some(alice_pk.clone())
                    } else if aid == bob_raw && did == bob_dev_raw {
                        Some(bob_pk.clone())
                    } else {
                        None
                    }
                },
            )
            .expect("bob join")
        {
            WelcomeJoinOutcome::Joined(g) => g,
            WelcomeJoinOutcome::AlreadyJoined { .. } => panic!("expected fresh join"),
        };
        let grp_b = loaded.client.create_group_for_ds().expect("grp b");
        gid_a = grp_a.group_id().as_slice().to_vec();
        gid_b = grp_b.group_id().as_slice().to_vec();

        let mut gmap = BTreeMap::new();
        gmap.insert(chn_a.clone(), gid_a.clone());
        gmap.insert(chn_b.clone(), gid_b.clone());
        loaded
            .persist_self_groups_locked(&gmap, pass, 10_000, &lock)
            .expect("persist two groups");
        assert_eq!(loaded.state.group_index_generation, 1);
        assert_eq!(loaded.group_index.group_index_generation, 1);
        assert_eq!(loaded.group_index.groups[&canon_a].state_generation, 1);
        assert_eq!(loaded.group_index.groups[&canon_a].ratchet_generation, 0);
        assert_eq!(loaded.group_index.groups[&canon_b].state_generation, 1);
    }

    let index_path = dev_dir.join("index.enc");
    let grp_a_path = dev_dir.join(format!("{canon_a}.enc"));
    let grp_a_secrets_path = dev_dir.join(format!("{canon_a}.secrets.enc"));
    let grp_b_path = dev_dir.join(format!("{canon_b}.enc"));
    let grp_b_secrets_path = dev_dir.join(format!("{canon_b}.secrets.enc"));
    assert!(index_path.exists());
    assert!(grp_a_path.exists());
    assert!(grp_b_path.exists());
    assert!(!grp_a_secrets_path.exists());
    assert!(!grp_b_secrets_path.exists());
    assert_eq!(
        &std::fs::read(&index_path).expect("read idx")[..8],
        MAGIC_GROUP_INDEX_V1
    );
    assert_eq!(
        &std::fs::read(&grp_a_path).expect("read grp a")[..8],
        MAGIC_GROUP_STATE_V1
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(
            std::fs::metadata(&dev_dir)
                .expect("stat dir")
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        for p in [&index_path, &grp_a_path, &grp_b_path] {
            assert_eq!(
                std::fs::metadata(p)
                    .expect("stat file")
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
    }

    let grp_a_bytes_initial = std::fs::read(&grp_a_path).expect("read grp a bytes");
    let grp_b_bytes_initial = std::fs::read(&grp_b_path).expect("read grp b bytes");

    // 1. Lazy load strictly Group A, encrypt a message -> ONLY `.secrets.enc` + `index.enc` +
    //    `mls-state.enc` advance; `<grp_a>.enc` and `<grp_b>.enc` stay byte-for-byte identical!
    let ct_1;
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock send 1");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &alice_id,
            &alice_dev,
            origin,
            &alice_signer,
            10_100,
            &lock,
        )
        .expect("reload");
        assert!(loaded.existed);
        assert!(
            !loaded.client.has_loaded_group(&gid_a) && !loaded.client.has_loaded_group(&gid_b),
            "load_or_init_mls_state must keep all per-group files lazily unloaded"
        );
        let mut grp_a = loaded
            .load_channel_group(&chn_a)
            .expect("lazy load a")
            .expect("grp a present");
        assert!(loaded.client.has_loaded_group(&gid_a));
        assert!(
            !loaded.client.has_loaded_group(&gid_b),
            "loading group A must never open or load group B"
        );
        ct_1 = loaded
            .client
            .encrypt_application_bytes(&mut grp_a, b"first message on secrets fast path")
            .expect("encrypt 1");
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_a.clone(), gid_a.clone());
        gmap.insert(chn_b.clone(), gid_b.clone());
        loaded
            .persist_self_groups_locked(&gmap, pass, 10_100, &lock)
            .expect("persist secrets fast path");
        assert_eq!(loaded.state.group_index_generation, 2);
        assert_eq!(loaded.group_index.groups[&canon_a].state_generation, 1);
        assert_eq!(loaded.group_index.groups[&canon_a].ratchet_generation, 1);
    }

    assert!(grp_a_secrets_path.exists());
    assert!(!grp_b_secrets_path.exists());
    assert_eq!(
        &std::fs::read(&grp_a_secrets_path).expect("read secrets")[..8],
        MAGIC_GROUP_SECRETS_V1
    );
    assert_eq!(
        std::fs::read(&grp_a_path).expect("read grp a after msg 1"),
        grp_a_bytes_initial,
        "routine message send must NOT rewrite <grp_a>.enc"
    );
    assert_eq!(
        std::fs::read(&grp_b_path).expect("read grp b after msg 1"),
        grp_b_bytes_initial,
        "unloaded <grp_b>.enc must remain byte-for-byte untouched"
    );

    // 2. Fresh reload overlays `.secrets.enc`, encrypts message #2 at next generation without
    //    nonce reuse, and Bob decrypts both messages cleanly in order!
    let ct_2;
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock send 2");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &alice_id,
            &alice_dev,
            origin,
            &alice_signer,
            10_200,
            &lock,
        )
        .expect("reload 2");
        let mut grp_a = loaded
            .load_channel_group(&chn_a)
            .expect("lazy load a 2")
            .expect("grp a");
        ct_2 = loaded
            .client
            .encrypt_application_bytes(&mut grp_a, b"second message after secrets overlay")
            .expect("encrypt 2");
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_a.clone(), gid_a.clone());
        gmap.insert(chn_b.clone(), gid_b.clone());
        loaded
            .persist_self_groups_locked(&gmap, pass, 10_200, &lock)
            .expect("persist secrets fast path 2");
        assert_eq!(loaded.group_index.groups[&canon_a].state_generation, 1);
        assert_eq!(loaded.group_index.groups[&canon_a].ratchet_generation, 2);
    }
    assert_eq!(
        std::fs::read(&grp_a_path).expect("read grp a after msg 2"),
        grp_a_bytes_initial
    );
    let dec_1 = bob_mls
        .decrypt_application_with_sender_bytes(&mut bob_grp_a, &ct_1)
        .expect("bob decrypt 1");
    let dec_2 = bob_mls
        .decrypt_application_with_sender_bytes(&mut bob_grp_a, &ct_2)
        .expect("bob decrypt 2");
    assert_eq!(dec_1.plaintext, b"first message on secrets fast path");
    assert_eq!(dec_2.plaintext, b"second message after secrets overlay");

    // 3. Epoch advance (add Carol) triggers full `<grp_a>.enc` rewrite (`state_generation = 2`,
    //    `ratchet_generation = 0`) and unlinks stale `<grp_a>.secrets.enc` while `<grp_b>.enc`
    //    STILL stays byte-for-byte unchanged!
    let carol_mls =
        MlsAgentClient::new_bound(carol_raw, carol_dev_raw, &carol_signer).expect("carol");
    let carol_kp = carol_mls.create_key_package_bytes(false).expect("carol kp");
    let carol_expected = ExpectedMlsDeviceIdentity {
        agent_id: carol_raw,
        device_id: carol_dev_raw,
        device_signing_pubkey: carol_pk,
    };
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock epoch advance");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &alice_id,
            &alice_dev,
            origin,
            &alice_signer,
            10_300,
            &lock,
        )
        .expect("reload 3");
        let mut grp_a = loaded
            .load_channel_group(&chn_a)
            .expect("lazy load a 3")
            .expect("grp a");
        let _staged = loaded
            .client
            .stage_add_members_from_key_package_bytes(
                &mut grp_a,
                &[(carol_kp.as_slice(), &carol_expected)],
            )
            .expect("stage add carol");
        loaded
            .client
            .merge_pending_commit(&mut grp_a)
            .expect("merge add carol");
        gid_a = grp_a.group_id().as_slice().to_vec();
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_a.clone(), gid_a.clone());
        gmap.insert(chn_b.clone(), gid_b.clone());
        loaded
            .persist_self_groups_locked(&gmap, pass, 10_300, &lock)
            .expect("persist full rewrite");
        assert_eq!(loaded.group_index.groups[&canon_a].mls_epoch, 2);
        assert_eq!(loaded.group_index.groups[&canon_a].state_generation, 2);
        assert_eq!(loaded.group_index.groups[&canon_a].ratchet_generation, 0);
    }
    assert!(
        !grp_a_secrets_path.exists(),
        "stale .secrets.enc must be unlinked after full <grp>.enc epoch advance"
    );
    assert_ne!(
        std::fs::read(&grp_a_path).expect("read grp a after epoch"),
        grp_a_bytes_initial
    );
    assert_eq!(
        std::fs::read(&grp_b_path).expect("read grp b after epoch"),
        grp_b_bytes_initial,
        "unrelated <grp_b>.enc must still remain byte-for-byte untouched"
    );
}

#[test]
#[allow(
    clippy::expect_used,
    reason = "key fingerprint and tamper test assertions"
)]
fn key_fingerprint_mismatch_quarantine_vs_fail_closed_and_tamper_unauthorized() {
    let dir = TestDir::new("mls-per-group-key-fp");
    let state_path = dir.path().join("mls-state.enc");
    let other_dir = TestDir::new("mls-per-group-key-fp-other");
    let other_state_path = other_dir.path().join("mls-state.enc");
    let pass = b"key-fp-test-passphrase";
    let origin = "https://hg.example";

    let agent_id = format_typed_id(IdKind::Agent, 34_001);
    let dev_id = format_typed_id(IdKind::Device, 35_001);
    let chn_a = format_typed_id(IdKind::Channel, 36_001);
    let canon_a = canonical_group_id(&chn_a).expect("canon a");
    let canon_dev = canonical_device_id(&dev_id).expect("canon dev");
    let signer = RootIdentity::generate().expect("signer");

    let dev_dir = device_groups_dir(&state_path, &canon_dev).expect("dev dir");
    let index_path = dev_dir.join("index.enc");
    let grp_a_path = dev_dir.join(format!("{canon_a}.enc"));

    // Seed primary store (`key_A`, `group_index_generation == 1`).
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock seed");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            20_000,
            &lock,
        )
        .expect("init primary");
        let grp = loaded.client.create_group_for_ds().expect("grp");
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_a.clone(), grp.group_id().as_slice().to_vec());
        loaded
            .persist_self_groups_locked(&gmap, pass, 20_000, &lock)
            .expect("save primary");
    }
    let orig_index_bytes = std::fs::read(&index_path).expect("orig index");
    let orig_grp_bytes = std::fs::read(&grp_a_path).expect("orig grp");

    // Seed an independent store with a DIFFERENT random `external_store_key` (`key_B`).
    {
        let lock = acquire_mls_state_lock(&other_state_path).expect("lock other");
        let mut loaded = load_or_init_mls_state(
            &other_state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            20_000,
            &lock,
        )
        .expect("init other");
        let grp = loaded.client.create_group_for_ds().expect("grp other");
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_a.clone(), grp.group_id().as_slice().to_vec());
        loaded
            .persist_self_groups_locked(&gmap, pass, 20_000, &lock)
            .expect("save other");
    }
    let other_dev_dir = device_groups_dir(&other_state_path, &canon_dev).expect("other dev dir");
    let foreign_index_bytes = std::fs::read(other_dev_dir.join("index.enc")).expect("foreign idx");

    // 1. Matching `key_fp` + tampered ciphertext byte -> fail closed `ErrorCode::Unauthorized` (3).
    {
        let mut tampered_idx = orig_index_bytes.clone();
        let last = tampered_idx.len() - 1;
        tampered_idx[last] ^= 0xFF;
        write_file_0600(&index_path, &tampered_idx);

        let lock = acquire_mls_state_lock(&state_path).expect("lock tamper idx");
        let err = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            20_100,
            &lock,
        )
        .err()
        .expect("tampered index.enc must fail Unauthorized");
        assert_eq!(err.code, ErrorCode::Unauthorized);
        assert_eq!(err.code.cli_exit_code(), 3);
        write_file_0600(&index_path, &orig_index_bytes);
    }
    {
        let mut tampered_grp = orig_grp_bytes.clone();
        let last = tampered_grp.len() - 1;
        tampered_grp[last] ^= 0xAA;
        write_file_0600(&grp_a_path, &tampered_grp);

        let lock = acquire_mls_state_lock(&state_path).expect("lock tamper grp");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            20_200,
            &lock,
        )
        .expect("index load succeeds lazily before opening tampered group");
        let err = loaded
            .load_channel_group(&chn_a)
            .expect_err("tampered <grp>.enc must fail Unauthorized");
        assert_eq!(err.code, ErrorCode::Unauthorized);
        assert_eq!(err.code.cli_exit_code(), 3);
        write_file_0600(&grp_a_path, &orig_grp_bytes);
    }

    // 2. Wrong `key_fp` against established `mls-state.enc` (`group_index_generation > 0`) ->
    //    fail closed `ErrorCode::InvalidInput` (exit 2) without quarantining live files.
    {
        write_file_0600(&index_path, &foreign_index_bytes);
        let lock = acquire_mls_state_lock(&state_path).expect("lock wrong fp established");
        let err = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            20_300,
            &lock,
        )
        .err()
        .expect("wrong key_fp with established state must fail closed");
        assert_eq!(err.code, ErrorCode::InvalidInput);
        assert_eq!(err.code.cli_exit_code(), 2);
        write_file_0600(&index_path, &orig_index_bytes);
    }

    // 3. Fresh `mls-state.enc` (`group_index_generation == 0`) with stale files from old key ->
    //    quarantines stale files to `*.foreign-<ts_ms>` and starts with a clean empty index!
    std::fs::remove_file(&state_path).expect("remove mls-state.enc");
    {
        let ts = 20_400u64;
        let lock = acquire_mls_state_lock(&state_path).expect("lock fresh quarantine");
        let loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            ts,
            &lock,
        )
        .expect("fresh init must quarantine wrong-key files cleanly");
        assert!(!loaded.existed);
        assert!(loaded.group_index.groups.is_empty());
        assert!(!index_path.exists());
        assert!(!grp_a_path.exists());
        let quarantined_idx = dev_dir.join(format!("index.enc.foreign-{ts}"));
        let quarantined_grp = dev_dir.join(format!("{canon_a}.enc.foreign-{ts}"));
        assert_eq!(
            std::fs::read(&quarantined_idx).expect("read quarantined idx"),
            orig_index_bytes
        );
        assert_eq!(
            std::fs::read(&quarantined_grp).expect("read quarantined grp"),
            orig_grp_bytes
        );
    }
}

#[test]
#[allow(
    clippy::expect_used,
    reason = "rollback and reconciliation test assertions"
)]
fn rollback_detection_fail_closed_vs_forward_reconciliation_and_missing_index_rebuild() {
    let dir = TestDir::new("mls-per-group-rollback");
    let state_path = dir.path().join("mls-state.enc");
    let pass = b"rollback-reconcile-passphrase";
    let origin = "https://hg.example";

    let agent_id = format_typed_id(IdKind::Agent, 37_001);
    let dev_id = format_typed_id(IdKind::Device, 38_001);
    let chn_a = format_typed_id(IdKind::Channel, 39_001);
    let canon_a = canonical_group_id(&chn_a).expect("canon a");
    let canon_dev = canonical_device_id(&dev_id).expect("canon dev");
    let dev_dir = device_groups_dir(&state_path, &canon_dev).expect("dev dir");
    let index_path = dev_dir.join("index.enc");
    let grp_a_path = dev_dir.join(format!("{canon_a}.enc"));
    let grp_a_secrets_path = dev_dir.join(format!("{canon_a}.secrets.enc"));
    let signer = RootIdentity::generate().expect("signer");

    // Step 1 (gen 1): create group A (`state_gen = 1`, `ratchet_gen = 0`, `idx_gen = 1`).
    let gid_a;
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock g1");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            30_000,
            &lock,
        )
        .expect("init g1");
        let grp = loaded.client.create_group_for_ds().expect("grp");
        gid_a = grp.group_id().as_slice().to_vec();
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_a.clone(), gid_a.clone());
        loaded
            .persist_self_groups_locked(&gmap, pass, 30_000, &lock)
            .expect("save g1");
    }
    let grp_g1 = std::fs::read(&grp_a_path).expect("grp g1");

    // Step 2 (gen 2): encrypt message -> `.secrets.enc` (`state_gen = 1`, `ratchet_gen = 1`, `idx_gen = 2`).
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock g2");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            30_100,
            &lock,
        )
        .expect("load g2");
        let mut grp = loaded
            .load_channel_group(&chn_a)
            .expect("load grp")
            .expect("grp present");
        let _ = loaded
            .client
            .encrypt_application_bytes(&mut grp, b"ratchet step 1")
            .expect("encrypt");
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_a.clone(), gid_a.clone());
        loaded
            .persist_self_groups_locked(&gmap, pass, 30_100, &lock)
            .expect("save g2");
    }
    let state_g2 = std::fs::read(&state_path).expect("state g2");
    let index_g2 = std::fs::read(&index_path).expect("index g2");
    let secrets_g2 = std::fs::read(&grp_a_secrets_path).expect("secrets g2");

    // Step 3 (gen 3): advance epoch (`state_gen = 2`, `ratchet_gen = 0`, `idx_gen = 3`, `.secrets.enc` unlinked).
    let peer_signer = RootIdentity::generate().expect("peer");
    let peer_mls = MlsAgentClient::new_bound(37_099, 38_099, &peer_signer).expect("peer mls");
    let peer_kp = peer_mls.create_key_package_bytes(false).expect("peer kp");
    let peer_expected = ExpectedMlsDeviceIdentity {
        agent_id: 37_099,
        device_id: 38_099,
        device_signing_pubkey: peer_signer.public_key_bytes().to_vec(),
    };
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock g3");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            30_200,
            &lock,
        )
        .expect("load g3");
        let mut grp = loaded
            .load_channel_group(&chn_a)
            .expect("load grp")
            .expect("grp present");
        let _ = loaded
            .client
            .stage_add_members_from_key_package_bytes(
                &mut grp,
                &[(peer_kp.as_slice(), &peer_expected)],
            )
            .expect("stage add");
        loaded
            .client
            .merge_pending_commit(&mut grp)
            .expect("merge add");
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_a.clone(), gid_a.clone());
        loaded
            .persist_self_groups_locked(&gmap, pass, 30_200, &lock)
            .expect("save g3");
    }
    let state_g3 = std::fs::read(&state_path).expect("state g3");
    let index_g3 = std::fs::read(&index_path).expect("index g3");
    let grp_g3 = std::fs::read(&grp_a_path).expect("grp g3");

    // Step 4 (gen 4): encrypt a message at epoch 1 so we also have a `state_gen = 2` `.secrets.enc`.
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock g4");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            30_300,
            &lock,
        )
        .expect("load g4");
        let mut grp = loaded
            .load_channel_group(&chn_a)
            .expect("load grp")
            .expect("grp present");
        let _ = loaded
            .client
            .encrypt_application_bytes(&mut grp, b"epoch 1 ratchet step 1")
            .expect("encrypt e1");
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_a.clone(), gid_a.clone());
        loaded
            .persist_self_groups_locked(&gmap, pass, 30_300, &lock)
            .expect("save g4");
    }
    let secrets_g4 = std::fs::read(&grp_a_secrets_path).expect("secrets g4");
    let _ = std::fs::remove_file(&grp_a_secrets_path);

    // 3a. BEHIND `index.enc` (`idx_gen = 2` vs `state.group_index_generation = 3`) -> fail closed!
    write_file_0600(&state_path, &state_g3);
    write_file_0600(&index_path, &index_g2);
    write_file_0600(&grp_a_path, &grp_g3);
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock 3a");
        let err = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            30_400,
            &lock,
        )
        .err()
        .expect("BEHIND index.enc must fail closed");
        assert_eq!(err.code, ErrorCode::InvalidInput);
        assert_eq!(err.code.cli_exit_code(), 2);
        assert!(
            err.message.contains("rollback"),
            "unexpected error: {}",
            err.message
        );
    }

    // 3b. AHEAD `index.enc` (`idx_gen = 3` vs `state.group_index_generation = 2`) -> reconciles upward!
    write_file_0600(&state_path, &state_g2);
    write_file_0600(&index_path, &index_g3);
    write_file_0600(&grp_a_path, &grp_g3);
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock 3b");
        let loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            30_500,
            &lock,
        )
        .expect("AHEAD index.enc must reconcile upward");
        assert_eq!(loaded.state.group_index_generation, 3);
        assert_eq!(loaded.group_index.group_index_generation, 3);
    }

    // 3c. BEHIND `<grp>.enc` (`state_gen = 1` vs `index` expecting `state_gen = 2`) -> fail closed!
    write_file_0600(&state_path, &state_g3);
    write_file_0600(&index_path, &index_g3);
    write_file_0600(&grp_a_path, &grp_g1);
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock 3c");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            30_600,
            &lock,
        )
        .expect("index opens lazily");
        let err = loaded
            .load_channel_group(&chn_a)
            .expect_err("BEHIND <grp>.enc must fail closed");
        assert_eq!(err.code, ErrorCode::InvalidInput);
        assert_eq!(err.code.cli_exit_code(), 2);
        assert!(
            err.message.contains("rollback"),
            "unexpected error: {}",
            err.message
        );
    }

    // 3d. Missing `<grp>.enc` for non-forgetting indexed group -> fail closed!
    std::fs::remove_file(&grp_a_path).expect("rm grp");
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock 3d");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            30_700,
            &lock,
        )
        .expect("index opens lazily");
        let err = loaded
            .load_channel_group(&chn_a)
            .expect_err("missing <grp>.enc must fail closed");
        assert_eq!(err.code, ErrorCode::InvalidInput);
        assert_eq!(err.code.cli_exit_code(), 2);
    }

    // 3e. AHEAD `<grp>.enc` (`state_gen = 2`, epoch 1) + stale pre-advance `.secrets.enc`
    //     (`state_gen = 1`, epoch 0) against gen-2 `index.enc` -> discards & unlinks stale
    //     `.secrets.enc`, reconciles index upward, and loads epoch 1 cleanly!
    write_file_0600(&state_path, &state_g2);
    write_file_0600(&index_path, &index_g2);
    write_file_0600(&grp_a_path, &grp_g3);
    write_file_0600(&grp_a_secrets_path, &secrets_g2);
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock 3e");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            30_800,
            &lock,
        )
        .expect("load gen 2");
        let grp = loaded
            .load_channel_group(&chn_a)
            .expect("AHEAD <grp>.enc + stale .secrets.enc must reconcile cleanly")
            .expect("grp present");
        assert_eq!(grp.epoch().as_u64(), 1);
        assert_eq!(loaded.group_index.groups[&canon_a].state_generation, 2);
        assert_eq!(loaded.group_index.groups[&canon_a].ratchet_generation, 0);
        assert!(
            !grp_a_secrets_path.exists(),
            "stale pre-advance .secrets.enc must be unlinked during load"
        );
    }

    // 3f. Rolled-back `<grp>.enc` (`state_gen = 1`) relative to `.secrets.enc` (`state_gen = 2`)
    //     -> fail closed `InvalidInput`!
    write_file_0600(&state_path, &state_g2);
    write_file_0600(&index_path, &index_g2);
    write_file_0600(&grp_a_path, &grp_g1);
    write_file_0600(&grp_a_secrets_path, &secrets_g4);
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock 3f");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            30_900,
            &lock,
        )
        .expect("load index");
        let err = loaded
            .load_channel_group(&chn_a)
            .expect_err("rolled-back <grp>.enc vs ahead .secrets.enc must fail closed");
        assert_eq!(err.code, ErrorCode::InvalidInput);
        assert_eq!(err.code.cli_exit_code(), 2);
        let _ = std::fs::remove_file(&grp_a_secrets_path);
    }

    // 3g. Missing `index.enc` when `state.group_index_generation > 0` -> rebuilds `index.enc`
    //     recovering `<grp_a>.enc` and bumps `group_index_generation` (3 -> 4)!
    write_file_0600(&state_path, &state_g3);
    write_file_0600(&grp_a_path, &grp_g3);
    std::fs::remove_file(&index_path).expect("rm index.enc");
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock 3g");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev_id,
            origin,
            &signer,
            31_000,
            &lock,
        )
        .expect("missing index.enc must rebuild from <grp>.enc files");
        assert!(index_path.exists());
        assert_eq!(loaded.state.group_index_generation, 4);
        assert_eq!(loaded.group_index.group_index_generation, 4);
        assert!(loaded.group_index.groups.contains_key(&canon_a));
        let grp = loaded
            .load_channel_group(&chn_a)
            .expect("rebuilt group loads cleanly")
            .expect("grp present");
        assert_eq!(grp.epoch().as_u64(), 1);
    }
}

#[test]
#[allow(
    clippy::expect_used,
    reason = "pending commit, recovery, and wipe test assertions"
)]
fn pending_commit_file_orphan_tmp_sweep_device_recovery_and_wipe_local_isolation() {
    let dir = TestDir::new("mls-per-group-lifecycle");
    let state_path = dir.path().join("mls-state.enc");
    let pass = b"lifecycle-test-passphrase";
    let origin = "https://hg.example";

    let agent_raw = 41_001u64;
    let dev1_raw = 42_001u64;
    let dev2_raw = 42_002u64;
    let agent_id = format_typed_id(IdKind::Agent, agent_raw);
    let dev1_id = format_typed_id(IdKind::Device, dev1_raw);
    let dev2_id = format_typed_id(IdKind::Device, dev2_raw);
    let chn_active = format_typed_id(IdKind::Channel, 43_001);
    let chn_inactive = format_typed_id(IdKind::Channel, 43_002);
    let canon_active = canonical_group_id(&chn_active).expect("canon active");
    let canon_dev1 = canonical_device_id(&dev1_id).expect("canon dev1");
    let canon_dev2 = canonical_device_id(&dev2_id).expect("canon dev2");
    let dev1_dir = device_groups_dir(&state_path, &canon_dev1).expect("dev1 dir");
    let dev2_dir = device_groups_dir(&state_path, &canon_dev2).expect("dev2 dir");

    let dev1_signer = RootIdentity::generate().expect("dev1 signer");
    let dev2_signer = RootIdentity::generate().expect("dev2 signer");
    let bob_signer = RootIdentity::generate().expect("bob signer");
    let dev1_pk = dev1_signer.public_key_bytes().to_vec();
    let bob_pk = bob_signer.public_key_bytes().to_vec();

    // 1. Seed `dev1` with one active group, one inactive/evicted group, a `.pending.enc` file,
    //    and a stray `.bba-grp-orphan.tmp` file.
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock dev1");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev1_id,
            origin,
            &dev1_signer,
            40_000,
            &lock,
        )
        .expect("init dev1");
        let grp_active = loaded.client.create_group_for_ds().expect("active grp");

        // Build evicted inactive group via Bob removing dev1.
        let mut bob_mls = MlsAgentClient::new_bound(41_099, 42_099, &bob_signer).expect("bob");
        let mut bob_grp = bob_mls.create_group_for_ds().expect("bob grp");
        let dev1_kp = loaded.client.create_key_package_bytes(false).expect("kp");
        let add = bob_mls
            .stage_add_members_from_key_package_bytes(
                &mut bob_grp,
                &[(
                    dev1_kp.as_slice(),
                    &ExpectedMlsDeviceIdentity {
                        agent_id: agent_raw,
                        device_id: dev1_raw,
                        device_signing_pubkey: dev1_pk.clone(),
                    },
                )],
            )
            .expect("stage add");
        bob_mls
            .merge_pending_commit(&mut bob_grp)
            .expect("merge add");
        let mut grp_inactive = match loaded
            .client
            .join_from_welcome_bytes(&add.welcome_bytes, Some(&add.ratchet_tree_bytes), |a, d| {
                if a == agent_raw && d == dev1_raw {
                    Some(dev1_pk.clone())
                } else if a == 41_099 && d == 42_099 {
                    Some(bob_pk.clone())
                } else {
                    None
                }
            })
            .expect("join inactive")
        {
            WelcomeJoinOutcome::Joined(g) => g,
            WelcomeJoinOutcome::AlreadyJoined { .. } => panic!("expected joined"),
        };
        let rem = bob_mls
            .stage_remove_device_leaves_bytes(&mut bob_grp, &[(agent_raw, dev1_raw)])
            .expect("stage rem");
        bob_mls
            .merge_pending_commit(&mut bob_grp)
            .expect("merge rem");
        loaded
            .client
            .merge_commit_bytes(&mut grp_inactive, &rem.commit_bytes, |a, d| {
                if a == agent_raw && d == dev1_raw {
                    Some(dev1_pk.clone())
                } else if a == 41_099 && d == 42_099 {
                    Some(bob_pk.clone())
                } else {
                    None
                }
            })
            .expect("merge rem on dev1");
        assert!(!grp_inactive.is_active());

        let mut gmap = BTreeMap::new();
        gmap.insert(
            chn_active.clone(),
            grp_active.group_id().as_slice().to_vec(),
        );
        gmap.insert(
            chn_inactive.clone(),
            grp_inactive.group_id().as_slice().to_vec(),
        );
        loaded
            .persist_self_groups_locked(&gmap, pass, 40_000, &lock)
            .expect("persist dev1");

        // Write `.pending.enc`, verify header magic + read round-trip + unlink.
        let pending_hdr = PendingLocalMlsCommit {
            channel_id: chn_active.clone(),
            expected_epoch: 0,
            target_epoch: 1,
            commit_sha384: vec![0xAB; 48],
        };
        let payload = PendingCommitReplayPayload {
            new_active_device_leaves: 2,
            add_agent_ids: vec![agent_id.clone()],
            remove_agent_ids: Vec::new(),
            remove_device_id: None,
            remove_if_expired_only: false,
            commit_bytes: b"commit-bytes".to_vec(),
            group_info_bytes: b"group-info-bytes".to_vec(),
            ratchet_tree_bytes: b"ratchet-tree-bytes".to_vec(),
            welcomes: vec![(dev2_id.clone(), b"welcome-bytes".to_vec())],
        };
        loaded
            .group_store
            .write_pending_commit(&chn_active, &pending_hdr, &payload)
            .expect("write pending");
        let pending_path = dev1_dir.join(format!("{canon_active}.pending.enc"));
        assert_eq!(
            &std::fs::read(&pending_path).expect("read pending")[..8],
            MAGIC_GROUP_PENDING_COMMIT_V1
        );
        let read_back = loaded
            .group_store
            .read_pending_commit(&chn_active)
            .expect("read pending back")
            .expect("pending present");
        assert_eq!(read_back.commit_sha384, pending_hdr.commit_sha384);
        assert_eq!(read_back.payload.commit_bytes, b"commit-bytes");
        assert!(
            loaded
                .group_store
                .unlink_pending_commit(&chn_active)
                .expect("unlink pending")
        );
        assert!(!pending_path.exists());
    }

    // Plant an orphan `.bba-*.tmp` file and verify next load sweeps it without harming `.enc` files.
    let orphan_tmp = dev1_dir.join(".bba-grp-orphan-deadbeef.tmp");
    write_file_0600(&orphan_tmp, b"partial crash bytes");
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock sweep");
        let _loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev1_id,
            origin,
            &dev1_signer,
            40_100,
            &lock,
        )
        .expect("reload sweeps orphan tmp");
        assert!(
            !orphan_tmp.exists(),
            "orphan .tmp file must be swept on load"
        );
        assert!(dev1_dir.join("index.enc").exists());
    }

    // 2. Rotate `dev1` -> `dev2` via `rotate_mls_state_for_device_recovery`: carries ONLY active
    //    `chn_active` (NOT evicted `chn_inactive`) into `pending_rejoin_groups` AND leaves
    //    `<mls-state>.groups/<dev1>/` intact on disk!
    let outcome = rotate_mls_state_for_device_recovery(
        &state_path,
        pass,
        &agent_id,
        &dev1_id,
        origin,
        pass,
        &agent_id,
        &dev2_id,
        &dev2_signer,
        40_150,
    )
    .expect("rotate dev1 -> dev2");
    match outcome {
        MlsStateRotationOutcome::Rotated {
            backup_path,
            prior_channels,
        } => {
            assert!(backup_path.exists());
            assert_eq!(prior_channels, vec![canon_active.clone()]);
        }
        other => panic!("expected Rotated outcome, got {other:?}"),
    }
    assert!(
        dev1_dir.join("index.enc").exists()
            && dev1_dir.join(format!("{canon_active}.enc")).exists(),
        "device recovery rotation must leave prior device's directory intact"
    );

    // Seed one group under `dev2` so `<mls-state>.groups/<dev2>/` also exists on disk.
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock dev2");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev2_id,
            origin,
            &dev2_signer,
            40_200,
            &lock,
        )
        .expect("load dev2");
        assert!(loaded.state.pending_rejoin_groups.contains(&chn_active));
        assert!(!loaded.state.pending_rejoin_groups.contains(&chn_inactive));
        let grp2 = loaded.client.create_group_for_ds().expect("dev2 grp");
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_active.clone(), grp2.group_id().as_slice().to_vec());
        loaded
            .persist_self_groups_locked(&gmap, pass, 40_200, &lock)
            .expect("persist dev2");
    }
    assert!(dev2_dir.join("index.enc").exists());

    // 3. `wipe_mls_state_if_owned` for `dev2` removes `mls-state.enc` AND `<dev2>/`, while
    //    leaving `<dev1>/` completely untouched!
    let wipe_report =
        wipe_mls_state_if_owned(&state_path, pass, &agent_id, &dev2_id, origin).expect("wipe dev2");
    assert_eq!(wipe_report.outcome, LocalFileWipeOutcome::Removed);
    assert!(!wipe_report.removed_group_files.is_empty());
    assert!(wipe_report.skipped_group_paths.is_empty());
    assert!(!state_path.exists());
    assert!(
        !dev2_dir.exists(),
        "owned <dev2>/ directory must be removed"
    );
    assert!(
        dev1_dir.join("index.enc").exists()
            && dev1_dir.join(format!("{canon_active}.enc")).exists(),
        "other device's <dev1>/ directory must be preserved by wipe_mls_state_if_owned"
    );
}

#[test]
fn save_skips_clean_and_secrets_only_ratchet_tree_decodes_and_evicts_clean_providers() {
    let dir = TestDir::new("decode-counts-evict");
    let state_path = dir.path().join("mls-state.enc");
    let pass = b"decode-counts-pass-77";
    let origin = "https://hg.decode-counts.example";

    let alice_raw = 50_001u64;
    let alice_dev_raw = 60_001u64;
    let alice_id = format_typed_id(IdKind::Agent, alice_raw);
    let alice_dev = format_typed_id(IdKind::Device, alice_dev_raw);
    let alice_signer = RootIdentity::generate().expect("alice signer");

    let bob_raw = 50_002u64;
    let bob_dev_raw = 60_002u64;
    let bob_signer = RootIdentity::generate().expect("bob signer");
    let bob_pk = bob_signer.public_key_bytes().to_vec();
    let bob_mls = MlsAgentClient::new_bound(bob_raw, bob_dev_raw, &bob_signer).expect("bob mls");
    let bob_kp = bob_mls.create_key_package_bytes(false).expect("bob kp");
    let bob_expected = ExpectedMlsDeviceIdentity {
        agent_id: bob_raw,
        device_id: bob_dev_raw,
        device_signing_pubkey: bob_pk,
    };

    let channels: Vec<String> = (1..=5u64)
        .map(|i| format_typed_id(IdKind::Channel, 70_000 + i))
        .collect();
    let mut gmap: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    // 1. Create and persist 5 groups.
    {
        let lock = acquire_mls_state_lock(&state_path).expect("lock init");
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &alice_id,
            &alice_dev,
            origin,
            &alice_signer,
            50_000,
            &lock,
        )
        .expect("init");
        for chn in &channels {
            let grp = loaded.client.create_group_for_ds().expect("create group");
            gmap.insert(chn.clone(), grp.group_id().as_slice().to_vec());
        }
        loaded
            .persist_self_groups_locked(&gmap, pass, 50_000, &lock)
            .expect("persist 5 groups");
        assert!(
            loaded
                .client
                .dirty_group_ids()
                .expect("dirty ids")
                .is_empty(),
            "all 5 groups must be clean after initial persist"
        );
    }

    // 2. Reopen in a fresh session, load ALL 5 groups into memory, and check ratchet-tree decode
    //    counts across no-op, MessageSecretsOnly, and FullGroup saves.
    let lock = acquire_mls_state_lock(&state_path).expect("lock reload");
    let mut loaded = load_or_init_mls_state(
        &state_path,
        pass,
        &alice_id,
        &alice_dev,
        origin,
        &alice_signer,
        50_100,
        &lock,
    )
    .expect("reload");

    let mut live_groups = Vec::with_capacity(channels.len());
    for chn in &channels {
        let grp = loaded
            .load_channel_group(chn)
            .expect("load group")
            .expect("group present");
        live_groups.push(grp);
    }
    assert_eq!(loaded.client.loaded_group_ids().len(), 5);

    let baseline_decodes: Vec<u64> = channels
        .iter()
        .map(|chn| {
            let gid = &gmap[chn];
            loaded
                .client
                .group_tree_decode_count(gid)
                .expect("loaded decode count")
        })
        .collect();
    assert!(
        baseline_decodes.iter().all(|&c| c == 1),
        "initial lazy load should decode each group's tree once: {baseline_decodes:?}"
    );

    // 2a. Clean save must perform ZERO additional tree decodes on any loaded group.
    loaded
        .persist_self_groups_locked(&gmap, pass, 50_110, &lock)
        .expect("clean save");
    for (idx, chn) in channels.iter().enumerate() {
        assert_eq!(
            loaded.client.group_tree_decode_count(&gmap[chn]),
            Some(baseline_decodes[idx]),
            "clean save must never deserialize loaded tree for group {idx}"
        );
    }

    // 2b. MessageSecretsOnly mutation on group 0 must perform ZERO additional tree decodes across
    //     ALL 5 loaded groups (neither clean groups 1..5 nor secrets-only group 0).
    let _ct = loaded
        .client
        .encrypt_application_bytes(&mut live_groups[0], b"fast-path-zero-tree-decode")
        .expect("encrypt grp 0");
    assert_eq!(
        loaded.client.dirty_group_ids().expect("dirty ids"),
        vec![gmap[&channels[0]].clone()]
    );
    loaded
        .persist_self_groups_locked(&gmap, pass, 50_120, &lock)
        .expect("secrets-only save");
    for (idx, chn) in channels.iter().enumerate() {
        assert_eq!(
            loaded.client.group_tree_decode_count(&gmap[chn]),
            Some(baseline_decodes[idx]),
            "MessageSecretsOnly save must perform zero tree decodes for group {idx}"
        );
    }
    let canon_0 = canonical_group_id(&channels[0]).expect("canon 0");
    assert_eq!(loaded.group_index.groups[&canon_0].ratchet_generation, 1);

    // 2c. FullGroup epoch advance on group 0 must perform ZERO additional tree decodes on clean
    //     loaded groups 1..5.
    let _staged = loaded
        .client
        .stage_add_members_from_key_package_bytes(
            &mut live_groups[0],
            &[(bob_kp.as_slice(), &bob_expected)],
        )
        .expect("stage add bob");
    loaded
        .client
        .merge_pending_commit(&mut live_groups[0])
        .expect("merge add bob");
    assert_eq!(
        loaded.client.dirty_group_ids().expect("dirty ids"),
        vec![gmap[&channels[0]].clone()]
    );
    loaded
        .persist_self_groups_locked(&gmap, pass, 50_130, &lock)
        .expect("full-group save");
    for (idx, chn) in channels.iter().enumerate().skip(1) {
        assert_eq!(
            loaded.client.group_tree_decode_count(&gmap[chn]),
            Some(baseline_decodes[idx]),
            "FullGroup save on group 0 must perform zero tree decodes on clean group {idx}"
        );
    }
    assert_eq!(loaded.group_index.groups[&canon_0].state_generation, 2);
    assert_eq!(loaded.group_index.groups[&canon_0].mls_epoch, 1);

    // 3. Eviction safety: dirty providers refuse eviction until persisted; clean finalized
    //    providers evict completely and reload their persisted state cleanly on demand.
    let _ct2 = loaded
        .client
        .encrypt_application_bytes(&mut live_groups[1], b"dirty-must-not-evict")
        .expect("encrypt grp 1");
    assert!(
        !loaded
            .evict_clean_channel_group(&gmap, &channels[1])
            .expect("evict check dirty"),
        "dirty provider must NOT be evicted before persist"
    );
    assert!(loaded.client.has_loaded_group(&gmap[&channels[1]]));

    loaded
        .persist_self_groups_locked(&gmap, pass, 50_140, &lock)
        .expect("persist grp 1");
    for chn in &channels {
        assert!(
            loaded
                .evict_clean_channel_group(&gmap, chn)
                .expect("evict clean"),
            "persisted clean provider for {chn} must evict"
        );
    }
    assert!(
        loaded.client.loaded_group_ids().is_empty(),
        "all finalized clean group providers must be evicted from memory"
    );

    // Reloading group 1 after eviction restores its persisted ratchet generation cleanly and
    // supports live encryption without re-decoding any other evicted group.
    let canon_1 = canonical_group_id(&channels[1]).expect("canon 1");
    assert_eq!(loaded.group_index.groups[&canon_1].ratchet_generation, 1);
    let mut reloaded_grp_1 = loaded
        .load_channel_group(&channels[1])
        .expect("reload evicted grp 1")
        .expect("grp 1 present");
    assert_eq!(reloaded_grp_1.epoch().as_u64(), 0);
    assert_eq!(
        loaded.client.loaded_group_ids(),
        vec![gmap[&channels[1]].clone()]
    );
    assert_eq!(
        loaded.client.group_tree_decode_count(&gmap[&channels[1]]),
        Some(1)
    );
    let _ct3 = loaded
        .client
        .encrypt_application_bytes(&mut reloaded_grp_1, b"post-evict-reload-ok")
        .expect("encrypt after reload");
    loaded
        .persist_self_groups_locked(&gmap, pass, 50_150, &lock)
        .expect("persist after reload");
    assert_eq!(loaded.group_index.groups[&canon_1].ratchet_generation, 2);
    assert_eq!(
        loaded.client.group_tree_decode_count(&gmap[&channels[1]]),
        Some(1),
        "post-reload MessageSecretsOnly persist must also perform zero additional tree decodes"
    );
}
