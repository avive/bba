//! Unit & filesystem-hardening tests for `hgy::inbox_recovery`:
//! - Round-trip encryption at rest (`0o600`, zero plaintext leakage), lane & `--since` filtering,
//!   and event deduplication.
//! - Bounded FIFO item cap (`MAX_INBOX_RECOVERY_ITEMS = 64`), single-item > 1 MiB drop, and
//!   15-minute TTL pruning with physical on-disk file removal once all entries expire.
//! - Fail-closed refusal of wrong passphrase (`Forbidden`), cross-device/cross-origin substitution
//!   (`InvalidInput`), insecure `0o644` permissions (`InvalidInput`), and symlinked recovery files
//!   (`InvalidInput`).

use bba_proto::{CipherSuiteId, ErrorCode, IdKind, SealedInboxItemDto, format_typed_id};
use bba_cli::inbox_recovery::{
    INBOX_RECOVERY_TTL_MS, InboxRecoveryContext, MAX_INBOX_RECOVERY_ITEM_BYTES,
    MAX_INBOX_RECOVERY_ITEMS, load_recovered_inbox_items_for_lane, resolve_inbox_recovery_paths,
    save_suppressed_inbox_items,
};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hgy-inbox-recovery-test-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    fs::canonicalize(&dir)
}

fn sample_item(seq: u64, lane: &str, ct_payload: &str) -> SealedInboxItemDto {
    SealedInboxItemDto {
        event_id: format_typed_id(IdKind::Event, 10_000 + seq),
        lane: lane.to_string(),
        silent: false,
        envelope_kind: Some("mls_channel".to_string()),
        context_id: Some(format_typed_id(IdKind::Channel, 42)),
        created_at_ms: 1_700_000_000_000 + seq,
        expires_at_ms: 1_700_000_000_000 + seq,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        encapsulated_key_b64: String::new(),
        ciphertext_b64: ct_payload.to_string(),
        device_seals: Vec::new(),
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
    }
}

#[test]
fn inbox_filtered_recovery_enforces_ttl_bounds_identity_and_filesystem_hardening() {
    let dir = temp_dir("bounds-and-hardening").expect("create temp dir");
    let ks_path = dir.join("keystore.json");
    let pass = b"strong-recovery-test-passphrase";
    let agent = "agt_01hq3k5m7n9p3";
    let device = "dev_01hq3k5m7n9p5";
    let origin = "https://hyperground.net";
    let base_now = 1_800_000_000_000u64;

    let (rec_path, _) = resolve_inbox_recovery_paths(&ks_path);
    assert_eq!(
        rec_path.file_name().and_then(|n| n.to_str()),
        Some("inbox-filtered-recovery.enc")
    );

    // 1. Missing file fast-path returns empty without creating anything on disk.
    let ctx_0 = InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass,
        agent_id: agent,
        device_id: device,
        trusted_origin: origin,
        now_ms: base_now,
    };
    let empty = load_recovered_inbox_items_for_lane(&ctx_0, "dm", None).expect("empty load");
    assert!(empty.is_empty());
    assert!(!rec_path.exists());

    // 2. Persist 70 DM items + 1 social item + 1 oversized (> 1 MiB) item across two saves;
    //    verify FIFO cap at `MAX_INBOX_RECOVERY_ITEMS` (64), oversized drop, lane filtering,
    //    `since` filtering, and encrypted-at-rest storage.
    let mut batch1 = Vec::new();
    for i in 1..=40u64 {
        batch1.push((
            sample_item(i, "dm", &format!("opaque-ct-marker-{i}")),
            "muted_keyword".to_string(),
        ));
    }
    batch1.push((
        sample_item(999, "dm", &"A".repeat(MAX_INBOX_RECOVERY_ITEM_BYTES + 128)),
        "muted_keyword".to_string(),
    ));
    let saved1 = save_suppressed_inbox_items(&ctx_0, &batch1).expect("save batch1");
    assert_eq!(saved1, 40, "oversized item must be skipped");

    let raw_on_disk = fs::read(&rec_path).expect("read encrypted recovery file");
    let raw_str = String::from_utf8_lossy(&raw_on_disk);
    assert!(
        !raw_str.contains("opaque-ct-marker-"),
        "on-disk recovery file must be encrypted"
    );

    let ctx_later = InboxRecoveryContext {
        now_ms: base_now + 1_000,
        ..ctx_0
    };
    let mut batch2 = Vec::new();
    for i in 41..=70u64 {
        batch2.push((
            sample_item(i, "dm", &format!("opaque-ct-marker-{i}")),
            "muted_dm".to_string(),
        ));
    }
    batch2.push((
        sample_item(71, "social", "social-marker"),
        "quality_filter".to_string(),
    ));
    let saved2 = save_suppressed_inbox_items(&ctx_later, &batch2).expect("save batch2");
    assert_eq!(saved2, MAX_INBOX_RECOVERY_ITEMS);

    let dm_all = load_recovered_inbox_items_for_lane(&ctx_later, "dm", None).expect("load dm");
    let social_all =
        load_recovered_inbox_items_for_lane(&ctx_later, "social", None).expect("load social");
    assert_eq!(dm_all.len() + social_all.len(), MAX_INBOX_RECOVERY_ITEMS);
    assert_eq!(social_all.len(), 1);
    assert_eq!(social_all[0].reason, "quality_filter");
    // Newest DM items (41..=70) must all survive the 64-item FIFO cap.
    assert!(dm_all.iter().any(|e| e.item.ciphertext_b64 == "opaque-ct-marker-70"));
    assert!(
        !dm_all.iter().any(|e| e.item.ciphertext_b64 == "opaque-ct-marker-1"),
        "oldest items must evict first past 64-item cap"
    );

    let dm_after_65 =
        load_recovered_inbox_items_for_lane(&ctx_later, "dm", Some(10_065)).expect("load since");
    assert_eq!(dm_after_65.len(), 5, "expected seq 66..=70 strictly after 65");

    // 3. Wrong passphrase, wrong device, and wrong origin all fail closed.
    let bad_pass_ctx = InboxRecoveryContext {
        passphrase: b"wrong-passphrase",
        ..ctx_later
    };
    assert_eq!(
        load_recovered_inbox_items_for_lane(&bad_pass_ctx, "dm", None)
            .err()
            .map(|e| e.body.code),
        Some(ErrorCode::Forbidden)
    );
    let bad_dev_ctx = InboxRecoveryContext {
        device_id: "dev_01hq3k5m7n9p9",
        ..ctx_later
    };
    assert_eq!(
        load_recovered_inbox_items_for_lane(&bad_dev_ctx, "dm", None)
            .err()
            .map(|e| e.body.code),
        Some(ErrorCode::InvalidInput)
    );
    let bad_origin_ctx = InboxRecoveryContext {
        trusted_origin: "https://other.example",
        ..ctx_later
    };
    assert_eq!(
        load_recovered_inbox_items_for_lane(&bad_origin_ctx, "dm", None)
            .err()
            .map(|e| e.body.code),
        Some(ErrorCode::InvalidInput)
    );

    // 4. Insecure permissions (0o644) and symlinks fail closed.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&rec_path, fs::Permissions::from_mode(0o644)).expect("chmod 0644");
        assert_eq!(
            load_recovered_inbox_items_for_lane(&ctx_later, "dm", None)
                .err()
                .map(|e| e.body.code),
            Some(ErrorCode::InvalidInput)
        );
        fs::set_permissions(&rec_path, fs::Permissions::from_mode(0o600)).expect("chmod 0600");
    }

    // 5. After `INBOX_RECOVERY_TTL_MS` elapses, all entries expire and the recovery file is
    //    physically removed from disk.
    let expired_ctx = InboxRecoveryContext {
        now_ms: base_now + 1_000 + INBOX_RECOVERY_TTL_MS + 1,
        ..ctx_later
    };
    let after_ttl =
        load_recovered_inbox_items_for_lane(&expired_ctx, "dm", None).expect("expired load");
    assert!(after_ttl.is_empty());
    assert!(
        !rec_path.exists(),
        "expired recovery file must be removed from disk"
    );

    // 6. Symlinked recovery path is refused fail-closed.
    #[cfg(unix)]
    {
        let decoy = dir.join("decoy.enc");
        fs::write(&decoy, b"{}").expect("write decoy");
        std::os::unix::fs::symlink(&decoy, &rec_path).expect("symlink recovery path");
        assert_eq!(
            load_recovered_inbox_items_for_lane(&ctx_later, "dm", None)
                .err()
                .map(|e| e.body.code),
            Some(ErrorCode::InvalidInput)
        );
    }

    let _ = fs::remove_dir_all(&dir);
}
