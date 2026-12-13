//! Unit and guardrail tests for encrypted local `~/.hgy/mls-state.enc`:
//! - `0o600` permissions, atomic write, and `generation` increment across reload
//! - symlink and permissive mode (`0o644`) fail-closed refusal
//! - domain-separated `aad = b"bba-mls-state-v1"` rejection of `bba-keystore-v1` ciphertexts
//! - cross-device and cross-origin identity binding refusal (exit code `2`)
//! - bounded Living Doc rollback cache (`<= 64` docs, `<= 10` versions/doc, `<= 16 MiB` total)
//! - bounded cached MLS message pruning (expiry + count/size limits)

use bba_cli::mls_state::{
    CachedMlsMessage, DocCacheOverflowReason, LocalMlsStateV1, MAX_CACHED_MLS_MESSAGES,
    MAX_FORWARD_DISTANCE_PENDING_PER_CHANNEL, MAX_LOCAL_DOC_DOCS, MAX_LOCAL_DOC_TOTAL_BYTES,
    MAX_LOCAL_SNAPSHOTS_PER_DOC, MAX_TOPIC_RECEIVE_SNAPSHOTS_TOTAL_BYTES,
    MAX_TRACKED_WELCOME_FAILURES, PENDING_UNDECRYPTED_RETRY_TTL_MS, PendingLocalMlsCommit,
    PersistedMlsGroupState, acquire_mls_state_lock, living_doc_envelope_sha384,
    load_or_init_mls_state, save_mls_state_locked,
};
use bba_crypto::{RootIdentity, random_bytes, seal_keystore, seal_mls_state};
use bba_proto::{
    CipherSuiteId, EncryptedChannelMessageViewDto, ErrorCode, IdKind, b64_encode, format_typed_id,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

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

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn mls_state_roundtrip_aad_separation_permissions_and_cross_device_refusal() {
    let dir = TestDir::new("mls-state-unit");
    let state_path = dir.path().join("mls-state.enc");
    let passphrase = b"strong-test-passphrase-for-mls-state-enc";

    let agent_a = format_typed_id(IdKind::Agent, 1001);
    let dev_a1 = format_typed_id(IdKind::Device, 2001);
    let dev_a2 = format_typed_id(IdKind::Device, 2002);
    let origin_a = "https://bbs.example";
    let origin_b = "https://other.example";

    let signer_a1 = RootIdentity::generate().expect("gen a1");
    let signer_a2 = RootIdentity::generate().expect("gen a2");

    // 1. Fresh init + group creation + KeyPackage upload state persists cleanly with 0o600.
    {
        let lock = acquire_mls_state_lock(&state_path).expect("acquire lock");
        let (mut state, mut client, existed) = load_or_init_mls_state(
            &state_path,
            passphrase,
            &agent_a,
            &dev_a1,
            origin_a,
            &signer_a1,
            10_000,
        )
        .expect("init fresh");
        assert!(!existed);
        assert_eq!(state.generation, 0);

        let _kp = client
            .create_key_package_bytes(false)
            .expect("create key package");
        let grp = client.create_group_for_ds().expect("create mls group");
        let gid = grp.group_id().as_slice().to_vec();
        let chn = format_typed_id(IdKind::Channel, 3001);
        let mut chn_map = BTreeMap::new();
        chn_map.insert(chn.clone(), gid);
        state.key_packages_uploaded = true;
        state
            .sync_from_client(&client, &chn_map)
            .expect("sync from client");
        let doc_nonce = [0x12u8; 12];
        let doc_ct = b"runbook-v1-ciphertext";
        state.record_doc_snapshot(
            &chn,
            "runbook",
            1,
            0,
            "# v1".to_string(),
            10_000,
            Some(living_doc_envelope_sha384(&doc_nonce, doc_ct)),
        );
        save_mls_state_locked(&state_path, passphrase, &mut state, &lock).expect("save");
        assert_eq!(state.generation, 1);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&state_path)
            .expect("stat state")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "mls-state.enc must be written with mode 0600");
    }

    // 2. Reload under same device & origin succeeds and preserves group + doc snapshot.
    {
        let _lock = acquire_mls_state_lock(&state_path).expect("acquire lock reload");
        let (state, client, existed) = load_or_init_mls_state(
            &state_path,
            passphrase,
            &agent_a,
            &dev_a1,
            origin_a,
            &signer_a1,
            10_001,
        )
        .expect("reload valid state");
        assert!(existed);
        assert_eq!(state.generation, 1);
        assert!(state.key_packages_uploaded);
        let chn = format_typed_id(IdKind::Channel, 3001);
        let gid = &state.groups.get(&chn).expect("persisted group").group_id;
        let grp = client
            .load_group(gid)
            .expect("load persisted group")
            .expect("group present");
        assert_eq!(grp.epoch().as_u64(), 0);
        let cached_snap = state
            .get_doc_snapshot(&chn, "runbook", 1)
            .expect("cached doc snap");
        assert_eq!(cached_snap.body_markdown, "# v1");
        assert!(cached_snap.matches_envelope_b64(
            &b64_encode(&[0x12u8; 12]),
            &b64_encode(b"runbook-v1-ciphertext"),
        ));
        assert!(
            !cached_snap.matches_envelope_b64(
                &b64_encode(&[0x99u8; 12]),
                &b64_encode(b"recreated-v1-ciphertext"),
            ),
            "digest-bound snapshot must reject recreated doc with different ciphertext"
        );
    }

    // 3. Cross-device copy fails closed with InvalidInput (CLI exit code 2).
    {
        let _lock = acquire_mls_state_lock(&state_path).expect("lock cross-device");
        let err = load_or_init_mls_state(
            &state_path,
            passphrase,
            &agent_a,
            &dev_a2,
            origin_a,
            &signer_a2,
            10_002,
        )
        .err()
        .expect("must reject cross-device mls-state.enc copy");
        assert_eq!(err.code, ErrorCode::InvalidInput);
        assert_eq!(err.code.cli_exit_code(), 2);
        assert!(
            err.message.contains("CONFLICT: mls-state.enc"),
            "unexpected error: {}",
            err.message
        );
    }

    // 4. Cross-origin copy fails closed with InvalidInput (CLI exit code 2).
    {
        let _lock = acquire_mls_state_lock(&state_path).expect("lock cross-origin");
        let err = load_or_init_mls_state(
            &state_path,
            passphrase,
            &agent_a,
            &dev_a1,
            origin_b,
            &signer_a1,
            10_003,
        )
        .err()
        .expect("must reject cross-origin mls-state.enc copy");
        assert_eq!(err.code, ErrorCode::InvalidInput);
        assert_eq!(err.code.cli_exit_code(), 2);
    }

    // 5. Wrong device signing key for same IDs fails cryptographic MLS credential verification.
    {
        let _lock = acquire_mls_state_lock(&state_path).expect("lock bad signer");
        let err = load_or_init_mls_state(
            &state_path,
            passphrase,
            &agent_a,
            &dev_a1,
            origin_a,
            &signer_a2,
            10_004,
        )
        .err()
        .expect("must reject mismatched ML-DSA-87 device signing key");
        assert_eq!(err.code, ErrorCode::InvalidInput);
        assert_eq!(err.code.cli_exit_code(), 2);
    }

    // 6. Domain separation: a `seal_keystore` (`aad = b"bba-keystore-v1"`) file encrypted with
    //    the exact same passphrase MUST fail AEAD verification when loaded as `mls-state.enc`.
    let substituted_path = dir.path().join("substituted-mls-state.enc");
    let fake_ks = seal_keystore(passphrase, b"fake keystore payload").expect("seal keystore");
    let raw_ks = serde_json::to_vec(&fake_ks).expect("encode json");
    {
        use std::io::Write as _;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut f = opts.open(&substituted_path).expect("create substituted");
        f.write_all(&raw_ks).expect("write substituted");
    }
    let sub_err = load_or_init_mls_state(
        &substituted_path,
        passphrase,
        &agent_a,
        &dev_a1,
        origin_a,
        &signer_a1,
        10_005,
    )
    .err()
    .expect("must reject bba-keystore-v1 AAD blob as mls-state.enc");
    assert_eq!(sub_err.code, ErrorCode::Unauthorized);

    // 7. Permissive file mode (0o644) and symlinks are rejected fail-closed.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&state_path, std::fs::Permissions::from_mode(0o644))
            .expect("chmod 0644");
        let perm_err = load_or_init_mls_state(
            &state_path,
            passphrase,
            &agent_a,
            &dev_a1,
            origin_a,
            &signer_a1,
            10_006,
        )
        .err()
        .expect("must reject 0644 mls-state.enc");
        assert_eq!(perm_err.code, ErrorCode::InvalidInput);

        std::fs::set_permissions(&state_path, std::fs::Permissions::from_mode(0o600))
            .expect("restore 0600");
        let link_path = dir.path().join("symlink-mls-state.enc");
        std::os::unix::fs::symlink(&state_path, &link_path).expect("create symlink");
        let link_err = load_or_init_mls_state(
            &link_path, passphrase, &agent_a, &dev_a1, origin_a, &signer_a1, 10_007,
        )
        .err()
        .expect("must refuse symlink mls-state.enc");
        assert_eq!(link_err.code, ErrorCode::InvalidInput);
    }
}

#[test]
fn mls_state_enforces_living_doc_rollback_cache_and_message_cache_bounds() {
    let signer = RootIdentity::generate().expect("gen");
    let agent = format_typed_id(IdKind::Agent, 4001);
    let dev = format_typed_id(IdKind::Device, 5001);
    let chn = format_typed_id(IdKind::Channel, 6001);
    let (mut state, _client) =
        LocalMlsStateV1::init_fresh(&agent, &dev, "https://bbs.example", &signer)
            .expect("init fresh");

    // 1. Per-doc snapshot cap (`MAX_LOCAL_SNAPSHOTS_PER_DOC = 10`): versions 1..=15 -> keeps 6..=15.
    for v in 1..=15u64 {
        let digest = living_doc_envelope_sha384(&[v as u8; 12], format!("ct-{v}").as_bytes());
        state.record_doc_snapshot(
            &chn,
            "spec",
            v,
            0,
            format!("body-v{v}"),
            1_000 + v,
            Some(digest),
        );
    }
    let key = format!("{chn}/spec");
    let snaps = state
        .living_doc_snapshots
        .get(&key)
        .expect("spec snapshots");
    assert_eq!(snaps.len(), MAX_LOCAL_SNAPSHOTS_PER_DOC);
    assert_eq!(snaps.first().expect("oldest").version, 6);
    assert_eq!(snaps.last().expect("newest").version, 15);
    assert!(state.get_doc_snapshot(&chn, "spec", 5).is_none());
    assert!(state.get_doc_snapshot(&chn, "spec", 6).is_some());

    // 2. Distinct doc cap (`MAX_LOCAL_DOC_DOCS = 64`): inserting 70 docs evicts oldest 6.
    for i in 0..70u64 {
        let digest = living_doc_envelope_sha384(&[i as u8; 12], b"ok");
        state.record_doc_snapshot(
            &chn,
            &format!("doc-{i:03}"),
            1,
            0,
            "ok".into(),
            2_000 + i,
            Some(digest),
        );
    }
    assert!(state.living_doc_snapshots.len() <= MAX_LOCAL_DOC_DOCS);
    assert!(state.get_doc_snapshot(&chn, "doc-069", 1).is_some());

    // 3. Total aggregate byte cap (`MAX_LOCAL_DOC_TOTAL_BYTES = 12 MiB`): inserting 16 x 1 MiB
    //    snapshots trims oldest entries to stay strictly <= 12 MiB while preserving the newest.
    let one_mib = "x".repeat(1024 * 1024);
    for i in 0..16u64 {
        let digest = living_doc_envelope_sha384(&[i as u8; 12], b"big");
        state.record_doc_snapshot(
            &chn,
            &format!("big-{i:02}"),
            1,
            0,
            one_mib.clone(),
            5_000 + i,
            Some(digest),
        );
    }
    let total_bytes: usize = state
        .living_doc_snapshots
        .values()
        .flat_map(|v| v.iter())
        .map(|s| s.body_markdown.len())
        .sum();
    assert!(
        total_bytes <= MAX_LOCAL_DOC_TOTAL_BYTES,
        "doc cache exceeded 12 MiB bound: {total_bytes}"
    );
    assert!(state.get_doc_snapshot(&chn, "big-15", 1).is_some());

    // 3b. Persistent `pending_doc_rewrap_keys` protects an older captured doc across subsequent
    //     unpinned inserts until cleared, and `record_doc_snapshot_pinned` rejects single-channel
    //     pinned overflow BEFORE mutating or evicting any other channel's cached docs.
    let chn_pin = format_typed_id(IdKind::Channel, 42_002);
    let chn_other = format_typed_id(IdKind::Channel, 42_003);
    let protected_dig = living_doc_envelope_sha384(&[0xAAu8; 12], b"protected");
    state.record_doc_snapshot(
        &chn_pin,
        "awaiting-rewrap.md",
        1,
        1,
        "important pending rewrap body".into(),
        10,
        Some(protected_dig),
    );
    state.mark_doc_pending_rewrap(&chn_pin, "awaiting-rewrap.md", false);
    for i in 0..70u64 {
        let dig = living_doc_envelope_sha384(&[i as u8; 12], b"churn");
        state.record_doc_snapshot(
            &chn,
            &format!("churn-{i:03}"),
            1,
            1,
            "churn".into(),
            7_000 + i,
            Some(dig),
        );
    }
    assert!(
        state
            .get_doc_snapshot(&chn_pin, "awaiting-rewrap.md", 1)
            .is_some(),
        "pending_doc_rewrap_keys must protect awaiting-rewrap doc across unpinned cross-channel writes"
    );
    state.clear_doc_pending_rewrap(&chn_pin, "awaiting-rewrap.md", false);

    // Fill `chn_pin` up to 11 x 1 MiB pinned docs, place a 512 KiB pending-rewrap doc in
    // `chn_other`, then try pinning a 12th 2 MiB doc in `chn_pin` (11 + 0.5 + 2 = 13.5 MiB > 12 MiB):
    // MUST return `false` WITHOUT evicting `chn_other`'s awaiting-rewrap doc!
    let mut pinned = std::collections::BTreeSet::new();
    for i in 0..11u64 {
        let doc_name = format!("pin-big-{i:02}");
        pinned.insert(doc_name.clone());
        let dig = living_doc_envelope_sha384(&[i as u8; 12], b"pin-big");
        assert!(state.record_doc_snapshot_pinned(
            &chn_pin,
            &doc_name,
            1,
            1,
            one_mib.clone(),
            8_000 + i,
            Some(dig),
            &pinned,
        ));
    }
    let other_dig = living_doc_envelope_sha384(&[0xBBu8; 12], b"other-chn");
    state.record_doc_snapshot(
        &chn_other,
        "bystander.md",
        1,
        1,
        "y".repeat(512 * 1024),
        8_500,
        Some(other_dig),
    );
    state.mark_doc_pending_rewrap(&chn_other, "bystander.md", false);
    pinned.insert("pin-overflow.md".to_string());
    let overflow_dig = living_doc_envelope_sha384(&[0xCCu8; 12], b"overflow");
    let fit = state.record_doc_snapshot_pinned(
        &chn_pin,
        "pin-overflow.md",
        1,
        1,
        "z".repeat(2 * 1024 * 1024),
        9_000,
        Some(overflow_dig),
        &pinned,
    );
    assert!(
        !fit,
        "pinning > 12 MiB within one channel must fail cleanly via non-destructive pre-check"
    );
    assert!(
        state.get_doc_snapshot(&chn_other, "bystander.md", 1).is_some(),
        "refused single-channel pinned overflow must NOT evict other channels' cached docs"
    );
    let total_bytes_after_pin: usize = state
        .living_doc_snapshots
        .values()
        .flat_map(|v| v.iter())
        .map(|s| s.body_markdown.len())
        .sum();
    assert!(
        total_bytes_after_pin <= MAX_LOCAL_DOC_TOTAL_BYTES,
        "refused pinned insert must never leave doc cache over 12 MiB: {total_bytes_after_pin}"
    );

    // 3b-ii. Cross-channel awaiting-rewrap protection: Channel A holds 8 MiB of awaiting-rewrap
    //        docs; Channel B attempting to pin 5 MiB (8 + 5 = 13 MiB > 12 MiB) OR writing an
    //        unpinned 5 MiB doc MUST refuse without evicting any of Channel A's awaiting-rewrap
    //        docs!
    {
        let (mut xstate, _) =
            LocalMlsStateV1::init_fresh(&agent, &dev, "https://bbs.example", &signer)
                .expect("init xstate");
        let chn_a = format_typed_id(IdKind::Channel, 42_101);
        let chn_b = format_typed_id(IdKind::Channel, 42_102);
        let mut pin_a = std::collections::BTreeSet::new();
        for i in 0..8u64 {
            let name = format!("a-pending-{i:02}.md");
            pin_a.insert(name.clone());
            let dig = living_doc_envelope_sha384(&[i as u8; 12], b"chn-a");
            assert!(xstate.record_doc_snapshot_pinned(
                &chn_a,
                &name,
                1,
                1,
                one_mib.clone(),
                10_000 + i,
                Some(dig),
                &pin_a,
            ));
            xstate.mark_doc_pending_rewrap(&chn_a, &name, false);
        }
        let mut pin_b = std::collections::BTreeSet::new();
        for i in 0..4u64 {
            let name = format!("b-fit-{i:02}.md");
            pin_b.insert(name.clone());
            let dig = living_doc_envelope_sha384(&[i as u8; 12], b"chn-b");
            assert!(xstate.record_doc_snapshot_pinned(
                &chn_b,
                &name,
                1,
                1,
                one_mib.clone(),
                11_000 + i,
                Some(dig),
                &pin_b,
            ));
        }
        pin_b.insert("b-collide-5th.md".to_string());
        let dig_col = living_doc_envelope_sha384(&[0xDDu8; 12], b"chn-b-col");
        assert!(
            !xstate.record_doc_snapshot_pinned(
                &chn_b,
                "b-collide-5th.md",
                1,
                1,
                one_mib.clone(),
                11_999,
                Some(dig_col.clone()),
                &pin_b,
            ),
            "Channel B capture exceeding 12 MiB jointly with Channel A awaiting-rewrap docs must fail closed"
        );
        // Unpinned doc write on Channel B must ALSO never evict Channel A's awaiting-rewrap docs.
        xstate.record_doc_snapshot(
            &chn_b,
            "b-unpinned-huge.md",
            1,
            1,
            "q".repeat(5 * 1024 * 1024),
            12_000,
            Some(dig_col),
        );
        for i in 0..8u64 {
            let name = format!("a-pending-{i:02}.md");
            assert!(
                xstate.get_doc_snapshot(&chn_a, &name, 1).is_some(),
                "Channel A awaiting-rewrap doc {name} must never be evicted by Channel B"
            );
        }
        assert_eq!(xstate.channels_with_pending_doc_rewraps(), vec![chn_a]);
    }

    // 3c. Simultaneous saturation + active batch eviction ladder:
    //     12 MiB docs (8 MiB awaiting-rewrap + 4 MiB unpinned) + 24 MiB irreplaceable pending
    //     across 3 channels (3 x 8 MiB) + 4 MiB cached messages + 4 MiB topic receive snapshots
    //     + 5,000 cached ML-DSA-87 device keys (~13 MiB) => ~57 MiB plaintext (~76 MiB Base64 >
    //     64 MiB ceiling!).
    //     `save_mls_state_locked` MUST trigger batch eviction quickly, drop topic snapshots,
    //     cached messages, and cached device keys BEFORE unpinned docs, land strictly <= 64 MiB,
    //     and preserve 100% of awaiting-rewrap docs AND 100% of irreplaceable 24 MiB pending rows!
    {
        let sat_dir = TestDir::new("mls-state-all-caps-saturated");
        let sat_path = sat_dir.path().join("mls-state.enc");
        let sat_lock = acquire_mls_state_lock(&sat_path).expect("sat lock");
        let (mut sat_state, mut sat_client, _) = load_or_init_mls_state(
            &sat_path,
            b"strong-pass",
            &agent,
            &dev,
            "https://bbs.example",
            &signer,
            100_000,
        )
        .expect("init sat state");
        // Register an active MLS group for `chn` so its awaiting-rewrap docs stay pinned on load.
        let sat_grp = sat_client.create_group_for_ds().expect("create sat group");
        let mut sat_chns = BTreeMap::new();
        sat_chns.insert(chn.clone(), sat_grp.group_id().as_slice().to_vec());
        sat_state
            .sync_from_client(&sat_client, &sat_chns)
            .expect("sync sat group");
        // 8 MiB awaiting-rewrap docs + 4 MiB unpinned docs = 12 MiB total docs
        for i in 0..12u64 {
            let dig = living_doc_envelope_sha384(&[i as u8; 12], b"sat-doc");
            let doc_name = format!("sat-doc-{i:02}");
            sat_state.record_doc_snapshot(
                &chn,
                &doc_name,
                1,
                1,
                one_mib.clone(),
                100_000 + i,
                Some(dig),
            );
            if i < 8 {
                sat_state.mark_doc_pending_rewrap(&chn, &doc_name, false);
            }
        }
        // 24 MiB irreplaceable burn-on-read pending undecrypted across 3 channels (3 x 8 MiB)
        let big_ct_b64 = "A".repeat(250 * 1024);
        let mut expected_irreplaceable = 0usize;
        for c_idx in 0..3u64 {
            let chn_sat = format_typed_id(IdKind::Channel, 43_000 + c_idx);
            sat_state.record_unfiltered_read_watermark(&chn_sat, 2, 70_000 + c_idx * 100 + 30);
            for m_idx in 0..31u64 {
                let dto = EncryptedChannelMessageViewDto {
                    msg_id: format_typed_id(IdKind::Event, 70_000 + c_idx * 100 + m_idx),
                    mls_epoch: 2,
                    sender_agent_id: agent.clone(),
                    silent: false,
                    cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
                    ciphertext_b64: big_ct_b64.clone(),
                    author_signature_b64: "c2ln".into(),
                    created_at_ms: 100_000 + m_idx,
                    expires_at_ms: 90_000,
                    expires_in_ms: Some(3_600_000),
                    delete_after_read_ms: Some(0),
                    protocol_version: Some(2),
                    signed_at_ms: Some(100_000),
                    client_nonce_b64: Some("AAAAAAAAAAAAAAAAAAAAAA==".into()),
                    topic: None,
                    signing_domain: None,
                    scheduled_id: None,
                    deliver_at_ms: None,
                };
                sat_state.record_pending_undecrypted_message(&chn_sat, &dto, 100_000);
                expected_irreplaceable += 1;
            }
        }
        // 4 MiB cached messages
        for i in 0..16u64 {
            sat_state.record_cached_message(
                CachedMlsMessage {
                    channel_id: chn.clone(),
                    event_id: format_typed_id(IdKind::Event, 80_000 + i),
                    sender_agent_id: agent.clone(),
                    sender_device_id: Some(dev.clone()),
                    mls_epoch: 1,
                    created_at_ms: 100_000 + i,
                    expires_at_ms: None,
                    raw_payload_bytes: vec![0x5Au8; 256 * 1024],
                },
                100_000 + i,
            );
        }
        // 4 MiB topic receive snapshots
        for i in 0..4u64 {
            sat_state.put_topic_receive_state(
                &chn,
                &format!("sat-topic-{i}"),
                1,
                PersistedMlsGroupState {
                    group_id: vec![2u8; 16],
                    entries: vec![(vec![0u8; 8], vec![0xCDu8; 900 * 1024])],
                },
                100_000 + i,
            );
        }
        // 4,096 cached ML-DSA-87 device public keys (~10.1 MiB) plus 5 MiB of pending
        // scheduled-DM idempotency envelopes pushing total plaintext to ~58.7 MiB (~78 MiB
        // Base64-sealed > 64 MiB), exercising fast batch eviction across stages 1, 2, AND 4 while
        // proving stage 4 (refetchable device keys) runs BEFORE stage 5 (unpinned living docs)!
        for i in 0..4_096u64 {
            sat_state.record_device_key(90_000 + i, 91_000 + i, vec![0x77u8; 2592]);
        }
        for i in 0..20u64 {
            sat_state.pending_scheduled_dm_requests.insert(
                format!("sched-sat-{i:02}"),
                bba_cli::mls_state::PendingScheduledDmRequest {
                    dm_id: format_typed_id(IdKind::Dm, 43_500),
                    channel_id: chn.clone(),
                    idempotency_key: format!("idem-sat-{i:02}"),
                    mls_epoch: 1,
                    deliver_at_ms: 200_000 + i,
                    expires_in_ms: Some(3_600_000),
                    delete_after_read_ms: None,
                    silent: false,
                    request_json_bytes: vec![0x61u8; 256 * 1024],
                    payload_sha384: vec![0x33u8; 48],
                    completed_receipt_json: None,
                    created_at_ms: 100_000 + i,
                    expires_at_ms: 500_000 + i,
                },
            );
        }
        let pre_plain = postcard::to_allocvec(&sat_state).expect("pre-evict serialize");
        assert!(
            (pre_plain.len() as u64) * 4 / 3 > bba_cli::mls_state::MAX_MLS_STATE_FILE_BYTES,
            "saturation fixture must actually exceed 64 MiB sealed before eviction (plain={})",
            pre_plain.len()
        );
        let save_t0 = std::time::Instant::now();
        save_mls_state_locked(&sat_path, b"strong-pass", &mut sat_state, &sat_lock)
            .expect("over-budget saturated state must batch-evict disposables and save <= 64 MiB");
        assert!(
            save_t0.elapsed() < std::time::Duration::from_secs(15),
            "batch eviction of 4,096 device keys + disposables must complete promptly (took {:?})",
            save_t0.elapsed()
        );
        let file_len = std::fs::metadata(&sat_path).expect("metadata").len();
        assert!(
            file_len <= bba_cli::mls_state::MAX_MLS_STATE_FILE_BYTES,
            "saturated mls-state.enc exceeded 64 MiB ceiling: {file_len}"
        );
        let (reloaded_sat, _, existed_sat) = load_or_init_mls_state(
            &sat_path,
            b"strong-pass",
            &agent,
            &dev,
            "https://bbs.example",
            &signer,
            101_000,
        )
        .expect("reload saturated state");
        assert!(existed_sat);
        // Eviction order: topic snapshots, cached messages, and refetchable device keys are
        // dropped BEFORE unpinned living docs!
        assert!(
            reloaded_sat.topic_receive_snapshots.is_empty(),
            "stage 1 topic snapshots must be evicted first"
        );
        assert!(
            reloaded_sat.cached_messages.is_empty(),
            "stage 2 cached messages must be evicted before device keys/docs"
        );
        assert!(
            reloaded_sat.cached_device_keys.len() < 4_096,
            "stage 4 refetchable device keys must be evicted before touching unpinned docs (kept={})",
            reloaded_sat.cached_device_keys.len()
        );
        // All 4 unpinned docs AND all 8 awaiting-rewrap docs survive because stages 1..4 alone
        // reclaimed enough space (~21 MiB -> ~36 MiB plaintext <= 48 MiB)!
        for i in 0..12u64 {
            assert!(
                reloaded_sat
                    .get_doc_snapshot(&chn, &format!("sat-doc-{i:02}"), 1)
                    .is_some(),
                "doc sat-doc-{i:02} must survive when stages 1..4 reclaim sufficient space"
            );
        }
        let kept_irreplaceable: usize = (0..3u64)
            .map(|c_idx| {
                let chn_sat = format_typed_id(IdKind::Channel, 43_000 + c_idx);
                assert_eq!(
                    reloaded_sat
                        .unfiltered_read_watermark(&chn_sat)
                        .map(|w| (w.max_epoch, w.max_event_id)),
                    Some((2, 70_000 + c_idx * 100 + 30))
                );
                reloaded_sat
                    .pending_undecrypted_for_channel(&chn_sat, 101_000)
                    .len()
            })
            .sum();
        assert_eq!(
            kept_irreplaceable, expected_irreplaceable,
            "all 24 MiB of irreplaceable burn-on-read pending rows must survive batch eviction"
        );
    }

    // 3d. Upgrade from previous-format on-disk `mls-state.enc` (encoded WITHOUT trailing
    //     `unfiltered_read_watermarks`):
    //     (i)   > 7 MiB (~7.8 MiB) single-channel burned pending rows MUST decode cleanly with
    //           ZERO live rows pruned on load.
    //     (ii)  > 12 MiB (15 MiB unpinned + 2 MiB active awaiting-rewrap + 4 MiB stale
    //           awaiting-rewrap for a left/removed channel with no active group) MUST clear the
    //           inactive channel's awaiting-rewrap marks, trim unpinned docs to <= 12 MiB, and
    //           preserve all active awaiting-rewrap docs.
    //     (iii) A legacy active channel carrying >12 MiB of awaiting-rewrap docs still allows
    //           non-growing in-place updates while refusing new growth.
    {
        let upg_dir = TestDir::new("mls-state-legacy-upgrade");
        let upg_path = upg_dir.path().join("mls-state.enc");
        let (mut upg_state, mut upg_client) =
            LocalMlsStateV1::init_fresh(&agent, &dev, "https://bbs.example", &signer)
                .expect("init legacy upgrade state");
        let chn_upg = format_typed_id(IdKind::Channel, 44_001);
        let chn_gone = format_typed_id(IdKind::Channel, 44_002);
        // Active group for `chn_upg`; NO active group for `chn_gone` (simulating left/kicked).
        let upg_grp = upg_client.create_group_for_ds().expect("create upg group");
        let mut upg_chns = BTreeMap::new();
        upg_chns.insert(chn_upg.clone(), upg_grp.group_id().as_slice().to_vec());
        upg_state
            .sync_from_client(&upg_client, &upg_chns)
            .expect("sync upg group");
        let big_ct_b64 = "B".repeat(250 * 1024);
        for m_idx in 0..31u64 {
            let dto = EncryptedChannelMessageViewDto {
                msg_id: format_typed_id(IdKind::Event, 75_000 + m_idx),
                mls_epoch: 2,
                sender_agent_id: agent.clone(),
                silent: false,
                cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
                ciphertext_b64: big_ct_b64.clone(),
                author_signature_b64: "c2ln".into(),
                created_at_ms: 100_000 + m_idx,
                expires_at_ms: 90_000,
                expires_in_ms: Some(3_600_000),
                delete_after_read_ms: Some(0),
                protocol_version: Some(2),
                signed_at_ms: Some(100_000),
                client_nonce_b64: Some("AAAAAAAAAAAAAAAAAAAAAA==".into()),
                topic: None,
                signing_domain: None,
                scheduled_id: None,
                deliver_at_ms: None,
            };
            upg_state.record_pending_undecrypted_message(&chn_upg, &dto, 100_000);
        }
        let pending_bytes_before: usize = upg_state
            .pending_undecrypted_messages
            .get(&chn_upg)
            .map(|l| l.iter().map(|m| m.wire_dto_json.len()).sum())
            .unwrap_or(0);
        assert!(
            pending_bytes_before > 7 * 1024 * 1024 && pending_bytes_before <= 8 * 1024 * 1024,
            "fixture must sit strictly between 7 MiB and 8 MiB: {pending_bytes_before}"
        );
        // Simulate a legacy state file saved under an older >12 MiB doc cache ceiling (15 MiB
        // unpinned + 2 MiB active awaiting-rewrap on `chn_upg` + 4 MiB stale awaiting-rewrap on
        // removed `chn_gone` = 21 MiB).
        for i in 0..17u64 {
            let k = format!("{chn_upg}/legacy-doc-{i:02}.md");
            upg_state.living_doc_snapshots.insert(
                k.clone(),
                vec![bba_cli::mls_state::LocalDocRollbackSnapshot {
                    version: 1,
                    mls_epoch: 1,
                    body_markdown: one_mib.clone(),
                    saved_at_ms: 50_000 + i,
                    ciphertext_sha384: Some(living_doc_envelope_sha384(&[i as u8; 12], b"upg")),
                }],
            );
            if i < 2 {
                upg_state.pending_doc_rewrap_keys.insert(k);
            }
        }
        for i in 0..4u64 {
            let k = format!("{chn_gone}/gone-doc-{i:02}.md");
            upg_state.living_doc_snapshots.insert(
                k.clone(),
                vec![bba_cli::mls_state::LocalDocRollbackSnapshot {
                    version: 1,
                    mls_epoch: 1,
                    body_markdown: one_mib.clone(),
                    saved_at_ms: 40_000 + i,
                    ciphertext_sha384: Some(living_doc_envelope_sha384(&[i as u8; 12], b"gone")),
                }],
            );
            upg_state.pending_doc_rewrap_keys.insert(k);
        }
        assert!(upg_state.unfiltered_read_watermarks.is_empty());
        assert!(upg_state.pending_forward_distance_msg_ids.is_empty());
        // Strip the trailing `0u8` (`pending_forward_distance_msg_ids`) and the preceding `0u8`
        // (`unfiltered_read_watermarks`) so we test seamless upgrade from BOTH predecessor
        // positional Postcard layouts (`LegacyLocalMlsStateV1WithUnfilteredWatermarks` and
        // `LegacyLocalMlsStateV1WithPendingDocRewraps`).
        let mut legacy_plain_1 = postcard::to_allocvec(&upg_state).expect("encode upgrade state");
        assert_eq!(legacy_plain_1.pop(), Some(0u8));
        let sealed_legacy_1 =
            bba_crypto::seal_mls_state(b"strong-pass", &legacy_plain_1).expect("seal legacy 1");
        let encoded_legacy_1 = serde_json::to_vec(&sealed_legacy_1).expect("json legacy 1");
        std::fs::write(&upg_path, &encoded_legacy_1).expect("write legacy 1");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&upg_path, std::fs::Permissions::from_mode(0o600))
                .expect("chmod 0600");
        }
        let (reloaded_upg_1, _, existed_upg_1) = load_or_init_mls_state(
            &upg_path,
            b"strong-pass",
            &agent,
            &dev,
            "https://bbs.example",
            &signer,
            101_000,
        )
        .expect("load pre-forward-distance state");
        assert!(existed_upg_1);
        assert!(reloaded_upg_1.pending_forward_distance_msg_ids.is_empty());

        let mut legacy_plain = legacy_plain_1;
        assert_eq!(legacy_plain.pop(), Some(0u8));
        let sealed_legacy =
            bba_crypto::seal_mls_state(b"strong-pass", &legacy_plain).expect("seal legacy");
        let encoded_legacy = serde_json::to_vec(&sealed_legacy).expect("json legacy");
        std::fs::write(&upg_path, &encoded_legacy).expect("write legacy");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&upg_path, std::fs::Permissions::from_mode(0o600))
                .expect("chmod 0600");
        }
        let (reloaded_upg, _, existed_upg) = load_or_init_mls_state(
            &upg_path,
            b"strong-pass",
            &agent,
            &dev,
            "https://bbs.example",
            &signer,
            101_000,
        )
        .expect("load pre-watermark state");
        assert!(existed_upg);
        assert_eq!(reloaded_upg.unfiltered_read_watermark(&chn_upg), None);
        assert_eq!(
            reloaded_upg
                .pending_undecrypted_for_channel(&chn_upg, 101_000)
                .len(),
            31,
            "all 31 (~7.8 MiB) live burned pending rows must survive pre-watermark upgrade load"
        );
        assert!(
            reloaded_upg.doc_cache_within_bounds(),
            "legacy >12 MiB unpinned + inactive-channel doc cache must be trimmed within bounds on load"
        );
        assert_eq!(
            reloaded_upg.channels_with_pending_doc_rewraps(),
            vec![chn_upg.clone()],
            "inactive/removed channel awaiting-rewrap marks must be cleared on load while active channel marks survive"
        );
        for i in 0..2u64 {
            assert!(
                reloaded_upg
                    .get_doc_snapshot(&chn_upg, &format!("legacy-doc-{i:02}.md"), 1)
                    .is_some(),
                "active awaiting-rewrap legacy-doc-{i:02}.md must survive load-time unpinned trimming"
            );
        }

        // Legacy active awaiting-rewrap excess (>12 MiB) still allows non-growing in-place
        // updates while refusing new growth.
        let mut legacy_excess = reloaded_upg;
        for i in 0..13u64 {
            let k = format!("{chn_upg}/excess-{i:02}.md");
            legacy_excess.living_doc_snapshots.insert(
                k.clone(),
                vec![bba_cli::mls_state::LocalDocRollbackSnapshot {
                    version: 1,
                    mls_epoch: 1,
                    body_markdown: one_mib.clone(),
                    saved_at_ms: 60_000 + i,
                    ciphertext_sha384: Some(living_doc_envelope_sha384(&[i as u8; 12], b"exc")),
                }],
            );
            legacy_excess.pending_doc_rewrap_keys.insert(k);
        }
        let mut exc_pin = std::collections::BTreeSet::new();
        exc_pin.insert("excess-00.md".to_string());
        assert!(
            legacy_excess.record_doc_snapshot_pinned(
                &chn_upg,
                "excess-00.md",
                1,
                1,
                "s".repeat(512 * 1024),
                70_000,
                Some(living_doc_envelope_sha384(&[0x99u8; 12], b"shrink")),
                &exc_pin,
            ),
            "non-growing in-place refresh of legacy >12 MiB active awaiting-rewrap doc must succeed"
        );
        exc_pin.insert("brand-new.md".to_string());
        assert!(
            !legacy_excess.record_doc_snapshot_pinned(
                &chn_upg,
                "brand-new.md",
                1,
                1,
                "n".repeat(128 * 1024),
                70_001,
                Some(living_doc_envelope_sha384(&[0x98u8; 12], b"new")),
                &exc_pin,
            ),
            "growing past legacy >12 MiB active awaiting-rewrap excess must still refuse"
        );
    }

    // 4. Cached decrypted application message expiry & count bounds (`<= 512`).
    for i in 0..(MAX_CACHED_MLS_MESSAGES as u64 + 25) {
        let evt = format_typed_id(IdKind::Event, 9_000 + i);
        state.record_cached_message(
            CachedMlsMessage {
                channel_id: chn.clone(),
                event_id: evt,
                sender_agent_id: agent.clone(),
                sender_device_id: Some(dev.clone()),
                mls_epoch: 0,
                created_at_ms: 10_000 + i,
                expires_at_ms: if i < 5 { Some(10_500) } else { None },
                raw_payload_bytes: b"hello".to_vec(),
            },
            10_000 + i,
        );
    }
    state.prune_cached_messages(11_000);
    assert!(state.cached_messages.len() <= MAX_CACHED_MLS_MESSAGES);
    assert!(
        !state
            .cached_messages
            .contains_key(&format_typed_id(IdKind::Event, 9_000)),
        "expired cached message must be pruned"
    );

    // 5. Per-topic receive-ratchet checkpoints enforce aggregate 8 MiB byte ceiling via LRU
    //    eviction so large multi-topic snapshots can never push `mls-state.enc` over 64 MiB.
    for i in 0..12u64 {
        state.put_topic_receive_state(
            &chn,
            &format!("topic-{i:02}"),
            0,
            PersistedMlsGroupState {
                group_id: vec![1u8; 16],
                entries: vec![(vec![0u8; 8], vec![0xABu8; 1024 * 1024])],
            },
            20_000 + i,
        );
    }
    assert!(
        state.total_topic_receive_snapshot_bytes() <= MAX_TOPIC_RECEIVE_SNAPSHOTS_TOTAL_BYTES,
        "topic receive snapshots exceeded 8 MiB ceiling: {}",
        state.total_topic_receive_snapshot_bytes()
    );
    assert!(
        state.get_topic_receive_state(&chn, "topic-11", 0).is_some(),
        "newest topic receive snapshot must be preserved under LRU eviction"
    );
    assert!(
        state.get_topic_receive_state(&chn, "topic-00", 0).is_none(),
        "oldest topic receive snapshot must be evicted to stay within byte budget"
    );

    // 6. Pending undecrypted wire envelopes persist across save/reload, survive burn-on-read
    //    `expires_at_ms <= now` during the retry window, and drop cleanly on epoch advance.
    let dir = TestDir::new("mls-state-pending-undecrypted");
    let state_path = dir.path().join("mls-state.enc");
    let lock = acquire_mls_state_lock(&state_path).expect("lock");
    let pending_evt = format_typed_id(IdKind::Event, 55_001);
    let burned_dto = EncryptedChannelMessageViewDto {
        msg_id: pending_evt.clone(),
        mls_epoch: 2,
        sender_agent_id: agent.clone(),
        silent: false,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        ciphertext_b64: "QkJBU0RNMDE=".into(),
        author_signature_b64: "c2ln".into(),
        created_at_ms: 30_000,
        expires_at_ms: 29_000, // already burned on server!
        expires_in_ms: Some(3_600_000),
        delete_after_read_ms: Some(0),
        protocol_version: Some(2),
        signed_at_ms: Some(29_900),
        client_nonce_b64: Some("AAAAAAAAAAAAAAAAAAAAAA==".into()),
        topic: None,
        signing_domain: Some("bba-dm-schedule-v2".into()),
        scheduled_id: Some(format_typed_id(IdKind::Event, 55_000)),
        deliver_at_ms: Some(30_000),
    };
    state.record_pending_undecrypted_message(&chn, &burned_dto, 30_000);
    save_mls_state_locked(&state_path, b"strong-pass", &mut state, &lock).expect("save state");
    let (mut reloaded, _, existed) = load_or_init_mls_state(
        &state_path,
        b"strong-pass",
        &agent,
        &dev,
        "https://bbs.example",
        &signer,
        31_000,
    )
    .expect("reload state");
    assert!(existed);
    let pending_after = reloaded.pending_undecrypted_for_channel(&chn, 31_000);
    assert_eq!(pending_after.len(), 1);
    assert_eq!(pending_after[0].msg_id, pending_evt);
    assert_eq!(pending_after[0].expires_in_ms, Some(3_600_000));

    // Repeated failed retries on a `delete_after_read_ms = 0` entry MUST NOT slide its 15-minute
    // recovery grace forward past first receipt!
    reloaded.record_pending_undecrypted_message(&chn, &burned_dto, 30_000 + 600_000);
    assert!(
        reloaded
            .pending_undecrypted_for_channel(&chn, 30_000 + 900_000)
            .is_empty(),
        "zero-delay recovery grace must stay anchored to first receipt and never slide on retry"
    );

    // Non-zero disappearing messages MUST clamp strictly to their effective wire expiry (never
    // stretching to now + 15m) and immediately disappear after expiry.
    let short_dar_evt = format_typed_id(IdKind::Event, 55_002);
    let mut short_dar_dto = burned_dto.clone();
    short_dar_dto.msg_id = short_dar_evt.clone();
    short_dar_dto.delete_after_read_ms = Some(5_000);
    short_dar_dto.expires_at_ms = 45_000;
    reloaded.record_pending_undecrypted_message(&chn, &short_dar_dto, 40_000);
    assert!(
        reloaded
            .pending_undecrypted_for_channel(&chn, 44_999)
            .iter()
            .any(|m| m.msg_id == short_dar_evt),
        "non-zero disappearing retry entry should stay readable before wire expiry"
    );
    assert!(
        !reloaded
            .pending_undecrypted_for_channel(&chn, 45_000)
            .iter()
            .any(|m| m.msg_id == short_dar_evt),
        "non-zero disappearing retry entry must never display past its effective expiry"
    );

    // Re-insert `burned_dto` cleanly to test epoch-advance pruning.
    reloaded.record_pending_undecrypted_message(&chn, &burned_dto, 30_000);
    reloaded.prune_pending_undecrypted_below_epoch(&chn, 3);
    assert!(
        reloaded
            .pending_undecrypted_for_channel(&chn, 31_000)
            .is_empty(),
        "past-epoch pending undecrypted messages must be pruned when epoch advances"
    );

    // 7. `evict_doc_cache` removes both snapshots and policy for the deleted doc only.
    let d_a = living_doc_envelope_sha384(&[1u8; 12], b"doc-a");
    let d_b = living_doc_envelope_sha384(&[2u8; 12], b"doc-b");
    reloaded.record_doc_snapshot(
        &chn,
        "ephemeral.md",
        1,
        0,
        "bye".into(),
        60_000,
        Some(d_a.clone()),
    );
    reloaded.record_doc_policy(&chn, "ephemeral.md", 1, 0, "pol".into(), 60_000, Some(d_a));
    reloaded.record_doc_snapshot(&chn, "keeper.md", 1, 0, "stay".into(), 60_001, Some(d_b));
    assert!(reloaded.evict_doc_cache(&chn, "ephemeral.md"));
    assert!(!reloaded.evict_doc_cache(&chn, "ephemeral.md"));
    assert!(reloaded.get_doc_snapshot(&chn, "ephemeral.md", 1).is_none());
    assert!(reloaded.get_doc_policy(&chn, "ephemeral.md").is_none());
    assert!(reloaded.get_doc_snapshot(&chn, "keeper.md", 1).is_some());

    // 8. `welcome_transient_failures` increments, clears, and stays strictly capped at 256.
    assert_eq!(reloaded.record_welcome_transient_failure("wlc_target"), 1);
    assert_eq!(reloaded.record_welcome_transient_failure("wlc_target"), 2);
    assert_eq!(reloaded.record_welcome_transient_failure("wlc_target"), 3);
    assert!(reloaded.clear_welcome_transient_failure("wlc_target"));
    assert!(!reloaded.clear_welcome_transient_failure("wlc_target"));
    for i in 0..(MAX_TRACKED_WELCOME_FAILURES + 25) {
        let _ = reloaded.record_welcome_transient_failure(&format!("wlc_{i:04}"));
    }
    assert!(reloaded.welcome_transient_failures.len() <= MAX_TRACKED_WELCOME_FAILURES);
}

#[test]
fn mls_state_upgrades_legacy_undigested_doc_cache_and_rejects_digest_match() {
    #[derive(serde::Serialize)]
    struct PreDigestDocSnap {
        version: u64,
        mls_epoch: u64,
        body_markdown: String,
        saved_at_ms: u64,
    }
    #[derive(serde::Serialize)]
    struct PreDigestDocPol {
        policy_version: u64,
        mls_epoch: u64,
        body_markdown: String,
        saved_at_ms: u64,
    }
    #[derive(serde::Serialize)]
    struct PreDigestState {
        schema_version: u16,
        agent_id: String,
        device_id: String,
        trusted_origin: String,
        generation: u64,
        key_packages_uploaded: bool,
        sig_keys_bytes: Vec<u8>,
        credential_identity_bytes: Vec<u8>,
        default_storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
        groups: BTreeMap<String, PersistedMlsGroupState>,
        welcome_receipts: Vec<bba_crypto::PersistedWelcomeReceipt>,
        living_doc_snapshots: BTreeMap<String, Vec<PreDigestDocSnap>>,
        living_doc_policies: BTreeMap<String, PreDigestDocPol>,
        cached_messages: BTreeMap<String, CachedMlsMessage>,
        pending_commits: BTreeMap<String, bba_cli::mls_state::PendingLocalMlsCommit>,
        pending_commit_payloads: BTreeMap<String, bba_cli::mls_state::PendingCommitReplayPayload>,
        pending_scheduled_dm_requests: BTreeMap<String, bba_cli::mls_state::PendingScheduledDmRequest>,
        topic_receive_snapshots: BTreeMap<String, bba_cli::mls_state::PersistedTopicReceiveState>,
        pending_undecrypted_messages:
            BTreeMap<String, Vec<bba_cli::mls_state::PersistedPendingUndecryptedMessage>>,
    }

    let dir = TestDir::new("mls-state-legacy-upgrade");
    let state_path = dir.path().join("mls-state.enc");
    let pass = b"legacy-upgrade-test-passphrase";
    let signer = RootIdentity::generate().expect("gen");
    let agent = format_typed_id(IdKind::Agent, 7001);
    let dev = format_typed_id(IdKind::Device, 8001);
    let chn = format_typed_id(IdKind::Channel, 9001);
    let origin = "https://bbs.example";
    let (fresh, _) = LocalMlsStateV1::init_fresh(&agent, &dev, origin, &signer).expect("init");

    let mut legacy_snaps = BTreeMap::new();
    legacy_snaps.insert(
        format!("{chn}/legacy.md"),
        vec![PreDigestDocSnap {
            version: 1,
            mls_epoch: 0,
            body_markdown: "stale pre-upgrade text".into(),
            saved_at_ms: 1_000,
        }],
    );
    let mut legacy_pols = BTreeMap::new();
    legacy_pols.insert(
        format!("{chn}/legacy.md"),
        PreDigestDocPol {
            policy_version: 1,
            mls_epoch: 0,
            body_markdown: "stale pre-upgrade policy".into(),
            saved_at_ms: 1_000,
        },
    );
    let legacy = PreDigestState {
        schema_version: fresh.schema_version,
        agent_id: fresh.agent_id.clone(),
        device_id: fresh.device_id.clone(),
        trusted_origin: fresh.trusted_origin.clone(),
        generation: 4,
        key_packages_uploaded: true,
        sig_keys_bytes: fresh.sig_keys_bytes.clone(),
        credential_identity_bytes: fresh.credential_identity_bytes.clone(),
        default_storage_entries: fresh.default_storage_entries.clone(),
        groups: BTreeMap::new(),
        welcome_receipts: Vec::new(),
        living_doc_snapshots: legacy_snaps,
        living_doc_policies: legacy_pols,
        cached_messages: BTreeMap::new(),
        pending_commits: BTreeMap::new(),
        pending_commit_payloads: BTreeMap::new(),
        pending_scheduled_dm_requests: BTreeMap::new(),
        topic_receive_snapshots: BTreeMap::new(),
        pending_undecrypted_messages: BTreeMap::new(),
    };
    let raw_postcard = postcard::to_allocvec(&legacy).expect("encode legacy");
    let sealed = seal_mls_state(pass, &raw_postcard).expect("seal legacy");
    let json_bytes = serde_json::to_vec(&sealed).expect("json");
    {
        use std::io::Write as _;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut f = opts.open(&state_path).expect("create legacy file");
        f.write_all(&json_bytes).expect("write");
    }

    let _lock = acquire_mls_state_lock(&state_path).expect("lock");
    let (upgraded, _client, existed) =
        load_or_init_mls_state(&state_path, pass, &agent, &dev, origin, &signer, 2_000)
            .expect("legacy mls-state.enc must upgrade seamlessly");
    assert!(existed);
    assert_eq!(upgraded.generation, 4);
    assert!(upgraded.welcome_transient_failures.is_empty());
    let snap = upgraded
        .get_doc_snapshot(&chn, "legacy.md", 1)
        .expect("legacy snapshot preserved");
    assert!(snap.ciphertext_sha384.is_none());
    assert!(
        !snap.matches_envelope_b64(&b64_encode(&[0u8; 12]), &b64_encode(b"anything")),
        "upgraded legacy snapshot without ciphertext_sha384 must fail closed on envelope match"
    );
    let pol = upgraded
        .get_doc_policy(&chn, "legacy.md")
        .expect("legacy policy preserved");
    assert!(pol.ciphertext_sha384.is_none());
    assert!(
        !pol.matches_envelope_b64(&b64_encode(&[0u8; 12]), &b64_encode(b"anything")),
        "upgraded legacy policy without ciphertext_sha384 must fail closed on envelope match"
    );
}

#[test]
#[allow(clippy::expect_used, reason = "unit guardrail test assertions")]
fn per_channel_doc_cap_stale_current_epoch_pins_and_forward_distance_bounds() {
    let signer = RootIdentity::generate().expect("gen");
    let agent = format_typed_id(IdKind::Agent, 7101);
    let dev = format_typed_id(IdKind::Device, 8101);
    let chn_a = format_typed_id(IdKind::Channel, 9101);
    let chn_b = format_typed_id(IdKind::Channel, 9102);
    let (mut state, _) =
        LocalMlsStateV1::init_fresh(&agent, &dev, "https://bbs.example", &signer).expect("init");

    // 1. CF1 per-channel 64-doc count cap across channels: Channel A pinning 64 small docs must
    //    NOT block Channel B from pinning its own 64 small docs, while a 65th protected doc in
    //    Channel A returns `Err(DocCacheOverflowReason::PerChannelDocLimit)` without evicting B.
    let mut pin_a = std::collections::BTreeSet::new();
    for i in 0..MAX_LOCAL_DOC_DOCS as u64 {
        let name = format!("a-doc-{i:02}.md");
        pin_a.insert(name.clone());
        let dig = living_doc_envelope_sha384(&[i as u8; 12], b"a-small");
        assert_eq!(
            state.record_doc_snapshot_pinned_checked(
                &chn_a,
                &name,
                1,
                0,
                "a".repeat(256),
                10_000 + i,
                Some(dig),
                &pin_a,
            ),
            Ok(()),
            "Channel A doc {i} must fit within per-channel 64-doc limit"
        );
        state.mark_doc_pending_rewrap(&chn_a, &name, false);
    }
    let mut pin_b = std::collections::BTreeSet::new();
    for i in 0..MAX_LOCAL_DOC_DOCS as u64 {
        let name = format!("b-doc-{i:02}.md");
        pin_b.insert(name.clone());
        let dig = living_doc_envelope_sha384(&[i as u8; 12], b"b-small");
        assert_eq!(
            state.record_doc_snapshot_pinned_checked(
                &chn_b,
                &name,
                1,
                0,
                "b".repeat(256),
                20_000 + i,
                Some(dig),
                &pin_b,
            ),
            Ok(()),
            "Channel B doc {i} must fit independently of Channel A's 64 small docs"
        );
        state.mark_doc_pending_rewrap(&chn_b, &name, false);
    }
    assert!(
        state.doc_cache_within_bounds(),
        "64 small docs in Channel A + 64 small docs in Channel B must be within bounds"
    );
    pin_a.insert("a-doc-65.md".to_string());
    let dig65 = living_doc_envelope_sha384(&[0x65u8; 12], b"a-65");
    assert_eq!(
        state.record_doc_snapshot_pinned_checked(
            &chn_a,
            "a-doc-65.md",
            1,
            0,
            "a".repeat(256),
            30_000,
            Some(dig65),
            &pin_a,
        ),
        Err(DocCacheOverflowReason::PerChannelDocLimit),
        "65th protected doc within Channel A must return PerChannelDocLimit"
    );
    assert!(
        state.get_doc_snapshot(&chn_b, "b-doc-00.md", 1).is_some(),
        "per-channel doc limit refusal in Channel A must never evict Channel B"
    );
    // Settling a doc already settled at >= cur_epoch must still unpin a stray pending mark.
    assert!(state.mark_doc_rewrap_settled_at_epoch(&chn_a, "a-doc-00.md", false, 1));
    state.mark_doc_pending_rewrap(&chn_a, "a-doc-00.md", false);
    assert!(
        state.mark_doc_rewrap_settled_at_epoch(&chn_a, "a-doc-00.md", false, 1),
        "re-settling at the same epoch must clear and report a cleared pending pin"
    );
    assert!(
        !state
            .pending_doc_rewrap_keys
            .contains(&format!("{chn_a}/a-doc-00.md"))
    );

    // 2. CF2 stale current-epoch pin cleanup: drops marks whose cached head is at `>= cur_epoch`
    //    when no pending commit exists, preserves older-epoch marks, and preserves current-epoch
    //    marks while an in-flight `pending_commits` entry exists.
    let chn_c = format_typed_id(IdKind::Channel, 9103);
    state.record_doc_snapshot(
        &chn_c,
        "cur-ep.md",
        1,
        5,
        "cur".into(),
        40_000,
        Some(living_doc_envelope_sha384(&[1u8; 12], b"cur")),
    );
    state.record_doc_snapshot(
        &chn_c,
        "old-ep.md",
        1,
        4,
        "old".into(),
        40_001,
        Some(living_doc_envelope_sha384(&[2u8; 12], b"old")),
    );
    state.mark_doc_pending_rewrap(&chn_c, "cur-ep.md", false);
    state.mark_doc_pending_rewrap(&chn_c, "old-ep.md", false);
    state.pending_commits.insert(
        chn_c.clone(),
        PendingLocalMlsCommit {
            channel_id: chn_c.clone(),
            expected_epoch: 5,
            target_epoch: 6,
            commit_sha384: vec![0xAA; 48],
        },
    );
    assert_eq!(
        state.clear_stale_current_epoch_pending_doc_rewraps(&chn_c, 5),
        0,
        "in-flight pending commit must preserve current-epoch marks"
    );
    state.pending_commits.remove(&chn_c);
    assert_eq!(
        state.clear_stale_current_epoch_pending_doc_rewraps(&chn_c, 5),
        1,
        "absent pending commit must drop current-epoch mark while preserving older-epoch mark"
    );
    assert!(
        !state
            .pending_doc_rewrap_keys
            .contains(&format!("{chn_c}/cur-ep.md"))
    );
    assert!(
        state
            .pending_doc_rewrap_keys
            .contains(&format!("{chn_c}/old-ep.md"))
    );

    // 3. CF3 forward-distance pending cap, fixed 15-min window regardless of 24h dar, zero
    //    irreplaceable allowance usage, and genuine burned-row protection + 15-min expiry.
    let chn_fd = format_typed_id(IdKind::Channel, 9104);
    let base_now = 1_000_000u64;
    let genuine_burned = EncryptedChannelMessageViewDto {
        msg_id: format_typed_id(IdKind::Event, 80_001),
        mls_epoch: 2,
        sender_agent_id: agent.clone(),
        silent: false,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        ciphertext_b64: b64_encode(b"genuine-burned"),
        author_signature_b64: "c2ln".into(),
        created_at_ms: base_now,
        expires_at_ms: base_now + 86_400_000,
        expires_in_ms: Some(86_400_000),
        delete_after_read_ms: Some(0),
        protocol_version: Some(2),
        signed_at_ms: Some(base_now),
        client_nonce_b64: Some("AAAAAAAAAAAAAAAAAAAAAA==".into()),
        topic: None,
        signing_domain: None,
        scheduled_id: None,
        deliver_at_ms: None,
    };
    state.record_pending_undecrypted_message(&chn_fd, &genuine_burned, base_now);
    let usage_before = state.irreplaceable_pending_usage(&chn_fd, base_now);
    assert_eq!(usage_before.used_channel_slots, 1);

    let big_forged_ct = "F".repeat(256 * 1024);
    for i in 0..12u64 {
        let forged = EncryptedChannelMessageViewDto {
            msg_id: format_typed_id(IdKind::Event, 81_000 + i),
            mls_epoch: 2,
            sender_agent_id: agent.clone(),
            silent: false,
            cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
            ciphertext_b64: big_forged_ct.clone(),
            author_signature_b64: "c2ln".into(),
            created_at_ms: base_now + i,
            expires_at_ms: base_now + 86_400_000,
            expires_in_ms: Some(86_400_000),
            delete_after_read_ms: Some(86_400_000),
            protocol_version: Some(2),
            signed_at_ms: Some(base_now + i),
            client_nonce_b64: Some("AAAAAAAAAAAAAAAAAAAAAA==".into()),
            topic: Some("forged".into()),
            signing_domain: None,
            scheduled_id: None,
            deliver_at_ms: None,
        };
        state.record_pending_forward_distance_message_with_headroom(
            &chn_fd,
            &forged,
            base_now + i,
            0,
            0,
        );
    }
    let fd_retained: Vec<_> = state
        .pending_undecrypted_messages
        .get(&chn_fd)
        .expect("channel pending list")
        .iter()
        .filter(|m| state.is_forward_distance_pending(&m.msg_id))
        .collect();
    assert_eq!(
        fd_retained.len(),
        MAX_FORWARD_DISTANCE_PENDING_PER_CHANNEL,
        "forward-distance rows must be capped to 8 per channel with oldest dropped"
    );
    // Oldest 4 (`81_000..81_004`) dropped, newest 8 (`81_004..81_012`) kept with fixed 15-min TTL.
    assert!(
        !state.is_forward_distance_pending(&format_typed_id(IdKind::Event, 81_000)),
        "oldest forward-distance row must be evicted past cap 8"
    );
    for m in &fd_retained {
        assert!(
            m.retain_until_ms <= base_now + 12 + PENDING_UNDECRYPTED_RETRY_TTL_MS,
            "forward-distance row must use fixed 15-min window even when dar = 24h: {}",
            m.retain_until_ms
        );
    }
    // Re-recording the same forward-distance row 5 min later must NOT extend its 15-min deadline.
    let newest_id = format_typed_id(IdKind::Event, 81_011);
    let before_deadline = state
        .pending_undecrypted_messages
        .get(&chn_fd)
        .expect("list")
        .iter()
        .find(|m| m.msg_id == newest_id)
        .expect("newest fd")
        .retain_until_ms;
    let re_forged = EncryptedChannelMessageViewDto {
        msg_id: newest_id.clone(),
        mls_epoch: 2,
        sender_agent_id: agent.clone(),
        silent: false,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        ciphertext_b64: big_forged_ct,
        author_signature_b64: "c2ln".into(),
        created_at_ms: base_now + 11,
        expires_at_ms: base_now + 86_400_000,
        expires_in_ms: Some(86_400_000),
        delete_after_read_ms: Some(86_400_000),
        protocol_version: Some(2),
        signed_at_ms: Some(base_now + 11),
        client_nonce_b64: Some("AAAAAAAAAAAAAAAAAAAAAA==".into()),
        topic: Some("forged".into()),
        signing_domain: None,
        scheduled_id: None,
        deliver_at_ms: None,
    };
    state.record_pending_forward_distance_message_with_headroom(
        &chn_fd,
        &re_forged,
        base_now + 300_000,
        0,
        0,
    );
    let after_deadline = state
        .pending_undecrypted_messages
        .get(&chn_fd)
        .expect("list")
        .iter()
        .find(|m| m.msg_id == newest_id)
        .expect("newest fd after re-record")
        .retain_until_ms;
    assert_eq!(
        after_deadline, before_deadline,
        "re-recording forward-distance row must never slide its 15-min first-receipt window"
    );
    // Forward-distance rows must NOT count against irreplaceable pending usage!
    let usage_after = state.irreplaceable_pending_usage(&chn_fd, base_now + 300_000);
    assert_eq!(
        usage_after.used_channel_slots, usage_before.used_channel_slots,
        "forward-distance rows must not consume irreplaceable slot allowance"
    );
    assert_eq!(
        usage_after.used_channel_bytes, usage_before.used_channel_bytes,
        "forward-distance rows must not consume irreplaceable byte allowance"
    );
    // Explicit eviction clears only forward-distance rows and preserves genuine burned row.
    assert_eq!(
        state.evict_forward_distance_pending_for_channel(&chn_fd),
        MAX_FORWARD_DISTANCE_PENDING_PER_CHANNEL
    );
    assert_eq!(
        state
            .pending_undecrypted_for_channel(&chn_fd, base_now + 300_000)
            .len(),
        1,
        "genuine burned row must survive forward-distance eviction"
    );
    // 15-minute expiry drops even genuine `dar = 0` burned rows behind a blocked epoch.
    assert!(
        state
            .pending_undecrypted_for_channel(
                &chn_fd,
                base_now + PENDING_UNDECRYPTED_RETRY_TTL_MS
            )
            .is_empty(),
        "burned dar=0 row behind blocked epoch must expire after fixed 15-minute window"
    );
    assert_eq!(
        state
            .irreplaceable_pending_usage(&chn_fd, base_now + PENDING_UNDECRYPTED_RETRY_TTL_MS)
            .used_channel_slots,
        0
    );
}
