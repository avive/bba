//! Unit & filesystem-hardening tests for `bba_cli::inbox_recovery`:
//! - Two-tier priority isolation: Tier-1 (`irreplaceable == true`, burned `delete_after_read_ms = 0`
//!   or expiring within `INBOX_RECOVERY_TTL_MS = 15 min`) is **never** evicted by Tier-0 refetchable
//!   traffic — neither in a single mixed 65-item batch nor across repeated cross-lane 50-item
//!   refetchable saves.
//! - Subordinate Tier-0 FIFO capping (`MAX_INBOX_RECOVERY_REFETCHABLE_ITEMS = 64`), canonical
//!   `InboxLane` alias matching (`direct_private` <-> `dm`, `social_threads` <-> `social`,
//!   `marketplace` <-> `market`, `saved_messages` <-> `saved`), and `--since` filtering.
//! - Preflight byte-cap and item-count refusal (`ErrorCode::PayloadTooLarge`) BEFORE any consuming
//!   `GET /v1/inbox` when Tier-1 headroom drops below one worst-case server page
//!   (`SERVER_MAX_INBOX_PAGE_BYTES = 3.25 MiB`) or 1 slot, while `--include-filtered` inspection
//!   (`require_write_capacity = false`) stays unblocked.
//! - Lossless sealed overflow cushion: saving additional Tier-1 envelopes past the 12 MiB soft
//!   ceiling sheds subordinate Tier-0 first and retains ALL Tier-1 entries losslessly up to the
//!   24 MiB sealed file cap.
//! - Fail-closed refusal of oversized irreplaceable entries (`PayloadTooLarge`), wrong passphrase
//!   (`Forbidden`), cross-device/cross-origin substitution (`InvalidInput`), insecure `0o644`
//!   recovery or lock permissions (`InvalidInput`), and symlinked recovery files (`InvalidInput`).
//! - TTL pruning with physical on-disk file removal once all entries expire.
//! - In-place `hgy device recover` rotation (`rotate_inbox_recovery_for_device_recovery`:
//!   `NotPresent`, `LeftUntouchedForeign`, `Rotated`, and `RemovedExpired`).

use bba_cli::inbox_recovery::{
    INBOX_RECOVERY_TTL_MS, InboxRecoveryContext, InboxRecoveryRotationOutcome,
    MAX_INBOX_RECOVERY_IRREPLACEABLE_BYTES, MAX_INBOX_RECOVERY_IRREPLACEABLE_ITEMS,
    MAX_INBOX_RECOVERY_ITEM_BYTES, MAX_INBOX_RECOVERY_REFETCHABLE_ITEMS,
    RecoveredSuppressedMlsMessage, SERVER_MAX_INBOX_PAGE_BYTES,
    load_recovered_inbox_items_for_lane, preflight_inbox_recovery, preflight_mls_recovery,
    resolve_inbox_recovery_paths, rotate_inbox_recovery_for_device_recovery,
    save_suppressed_inbox_items, save_suppressed_inbox_items_with_cursors,
    save_suppressed_mls_messages,
};
use bba_proto::{
    CipherSuiteId, EncryptedChannelMessageViewDto, ErrorCode, IdKind, SealedInboxItemDto,
    format_typed_id,
};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const NINETY_DAYS_MS: u64 = 90 * 24 * 60 * 60 * 1_000;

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

fn sample_item(seq: u64, lane: &str, expires_at_ms: u64, ct_payload: &str) -> SealedInboxItemDto {
    SealedInboxItemDto {
        event_id: format_typed_id(IdKind::Event, 10_000 + seq),
        lane: lane.to_string(),
        silent: false,
        envelope_kind: Some("mls_channel".to_string()),
        context_id: Some(format_typed_id(IdKind::Channel, 42)),
        created_at_ms: 1_700_000_000_000 + seq,
        expires_at_ms,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        encapsulated_key_b64: String::new(),
        ciphertext_b64: ct_payload.to_string(),
        device_seals: Vec::new(),
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
    }
}

#[test]
fn inbox_filtered_recovery_enforces_two_tier_priority_aliases_ttl_and_hardening() {
    let dir = temp_dir("two-tier-hardening").expect("create temp dir");
    let ks_path = dir.join("keystore.json");
    let pass = b"strong-recovery-test-passphrase";
    let agent = "agt_01hq3k5m7n9p3";
    let device = "dev_01hq3k5m7n9p5";
    let origin = "https://hyperground.net";
    let base_now = 1_800_000_000_000u64;

    let (rec_path, lock_path) = resolve_inbox_recovery_paths(&ks_path);
    assert_eq!(
        rec_path.file_name().and_then(|n| n.to_str()),
        Some("inbox-filtered-recovery.enc")
    );

    // 1. Missing file fast-path returns full Tier-1 headroom without creating any file or lock.
    let ctx_0 = InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass,
        agent_id: agent,
        device_id: device,
        trusted_origin: origin,
        now_ms: base_now,
    };
    let pf_empty =
        preflight_inbox_recovery(&ctx_0, "dm", None, true, true).expect("empty preflight");
    assert!(pf_empty.recovered_for_lane.is_empty());
    assert_eq!(
        pf_empty.remaining_irreplaceable_items,
        MAX_INBOX_RECOVERY_IRREPLACEABLE_ITEMS
    );
    assert_eq!(
        pf_empty.remaining_irreplaceable_bytes,
        MAX_INBOX_RECOVERY_IRREPLACEABLE_BYTES
    );
    assert!(!rec_path.exists());
    assert!(!lock_path.exists());

    // 2. Single mixed 65-item batch: 1 burned irreplaceable DM (`expires_at_ms == base_now`)
    //    followed by 64 refetchable 90-day DMs (`expires_at_ms == base_now + 90d`) plus 1
    //    oversized refetchable item (skipped). The burned item MUST survive alongside all 64
    //    subordinate Tier-0 items!
    let mut mixed_65 = Vec::with_capacity(66);
    mixed_65.push((
        sample_item(1, "dm", base_now, "irreplaceable-burned-dm-1"),
        "muted_keyword".to_string(),
    ));
    for i in 2..=65u64 {
        mixed_65.push((
            sample_item(
                i,
                "dm",
                base_now + NINETY_DAYS_MS,
                &format!("refetchable-dm-{i}"),
            ),
            "muted_dm".to_string(),
        ));
    }
    mixed_65.push((
        sample_item(
            999,
            "dm",
            base_now + NINETY_DAYS_MS,
            &"A".repeat(MAX_INBOX_RECOVERY_ITEM_BYTES + 128),
        ),
        "muted_dm".to_string(),
    ));
    let saved_mixed = save_suppressed_inbox_items(&ctx_0, &mixed_65).expect("save mixed 65");
    assert_eq!(
        saved_mixed,
        1 + MAX_INBOX_RECOVERY_REFETCHABLE_ITEMS,
        "1 Tier-1 irreplaceable + 64 Tier-0 refetchable must survive; oversized Tier-0 skipped"
    );

    // Oversized irreplaceable item must fail closed loudly rather than silently dropping.
    let oversized_burn = vec![(
        sample_item(
            998,
            "dm",
            base_now,
            &"B".repeat(MAX_INBOX_RECOVERY_ITEM_BYTES + 128),
        ),
        "muted_dm".to_string(),
    )];
    assert_eq!(
        save_suppressed_inbox_items(&ctx_0, &oversized_burn)
            .err()
            .map(|e| e.body.code),
        Some(ErrorCode::PayloadTooLarge)
    );

    let raw_on_disk = fs::read(&rec_path).expect("read encrypted recovery file");
    let raw_str = String::from_utf8_lossy(&raw_on_disk);
    assert!(
        !raw_str.contains("irreplaceable-burned-dm-1") && !raw_str.contains("refetchable-dm-"),
        "on-disk recovery file must be encrypted"
    );

    // 3. Repeated 50-item refetchable traffic across `dm` and `social` within 15 min MUST NEVER
    //    evict the Tier-1 irreplaceable DM (`seq 1`), while oldest Tier-0 items drop FIFO at 64.
    let ctx_flood1 = InboxRecoveryContext {
        now_ms: base_now + 1_000,
        ..ctx_0
    };
    let flood_dm: Vec<_> = (66..=115u64)
        .map(|i| {
            (
                sample_item(
                    i,
                    "dm",
                    base_now + NINETY_DAYS_MS,
                    &format!("refetchable-dm-{i}"),
                ),
                "muted_dm".to_string(),
            )
        })
        .collect();
    save_suppressed_inbox_items(&ctx_flood1, &flood_dm).expect("save dm flood");

    let ctx_flood2 = InboxRecoveryContext {
        now_ms: base_now + 2_000,
        ..ctx_0
    };
    let flood_social: Vec<_> = (116..=165u64)
        .map(|i| {
            (
                sample_item(
                    i,
                    "social",
                    base_now + NINETY_DAYS_MS,
                    &format!("refetchable-social-{i}"),
                ),
                "quality_filter".to_string(),
            )
        })
        .collect();
    let total_after_floods =
        save_suppressed_inbox_items(&ctx_flood2, &flood_social).expect("save social flood");
    assert_eq!(
        total_after_floods,
        1 + MAX_INBOX_RECOVERY_REFETCHABLE_ITEMS,
        "Tier-1 burned item + 64 newest Tier-0 items must be retained"
    );

    // 4. Verify canonical lane alias matching (`direct_private` <-> `dm`, `social_threads` <->
    //    `social`), `--since` event ID filtering, opaque `cur_...` cursor rerun recovery, and
    //    steady-state no-op rewrite avoidance on identical polls within 5 minutes.
    let raw_before_noop = fs::read(&rec_path).expect("read before noop");
    let ctx_noop = InboxRecoveryContext {
        now_ms: base_now + 3_000,
        ..ctx_0
    };
    let noop_saved = save_suppressed_inbox_items(&ctx_noop, &flood_social[..1])
        .expect("identical fresh refetchable item should be a no-op");
    assert_eq!(noop_saved, 1 + MAX_INBOX_RECOVERY_REFETCHABLE_ITEMS);
    let raw_after_noop = fs::read(&rec_path).expect("read after noop");
    assert_eq!(
        raw_before_noop, raw_after_noop,
        "identical fresh muted poll must skip redundant Argon2id seal & file rewrite"
    );

    let cursor_burn = vec![(
        sample_item(200, "dm", base_now + 3_000, "opaque-cursor-burned-dm"),
        "muted_dm".to_string(),
        vec!["cur_opaque_token_42".to_string()],
    )];
    save_suppressed_inbox_items_with_cursors(&ctx_noop, &cursor_burn)
        .expect("save opaque-cursor burned dm");
    let rec_by_cur = preflight_inbox_recovery(
        &ctx_noop,
        "direct_private",
        Some("cur_opaque_token_42"),
        true,
        false,
    )
    .expect("recover via opaque cur_... cursor");
    assert_eq!(rec_by_cur.recovered_for_lane.len(), 1);
    assert_eq!(
        rec_by_cur.recovered_for_lane[0].item.ciphertext_b64,
        "opaque-cursor-burned-dm"
    );
    let rec_wrong_cur =
        preflight_inbox_recovery(&ctx_noop, "dm", Some("cur_unrelated"), true, false)
            .expect("wrong opaque cursor returns empty");
    assert!(rec_wrong_cur.recovered_for_lane.is_empty());

    let dm_via_alias = load_recovered_inbox_items_for_lane(&ctx_noop, "direct_private", None)
        .expect("load direct_private alias");
    let social_via_alias = load_recovered_inbox_items_for_lane(&ctx_noop, "social_threads", None)
        .expect("load social_threads alias");
    assert_eq!(
        dm_via_alias.len() + social_via_alias.len(),
        2 + MAX_INBOX_RECOVERY_REFETCHABLE_ITEMS
    );
    assert!(
        dm_via_alias
            .iter()
            .any(|e| e.item.ciphertext_b64 == "irreplaceable-burned-dm-1" && e.irreplaceable),
        "Tier-1 burned item MUST survive mixed 65-item batch and repeated cross-lane 50-item floods"
    );
    assert!(
        !dm_via_alias
            .iter()
            .any(|e| e.item.ciphertext_b64 == "refetchable-dm-2"),
        "oldest Tier-0 refetchable items must evict FIFO past 64-item subordinate cap"
    );
    assert_eq!(social_via_alias.len(), 50);
    assert!(
        social_via_alias
            .iter()
            .any(|e| e.item.ciphertext_b64 == "refetchable-social-165")
    );

    let social_after_160 =
        load_recovered_inbox_items_for_lane(&ctx_noop, "social", Some(10_160))
            .expect("load since");
    assert_eq!(
        social_after_160.len(),
        5,
        "expected seq 161..=165 strictly after 160"
    );

    // 4b. Verify `dm read` / `channel read` muted irreplaceable MLS recovery shares Tier-1
    //     protection, filters by channel/topic/since, and expires cleanly at 15 min.
    let chn_a = format_typed_id(IdKind::Channel, 42);
    let mls_msg = RecoveredSuppressedMlsMessage {
        channel_id: chn_a.clone(),
        saved_at_ms: base_now + 3_000,
        reason: "muted_keyword".to_string(),
        wire: EncryptedChannelMessageViewDto {
            protocol_version: Some(2),
            msg_id: format_typed_id(IdKind::Event, 10_300),
            mls_epoch: 1,
            sender_agent_id: agent.to_string(),
            cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
            ciphertext_b64: "opaque-mls-wire".to_string(),
            author_signature_b64: "sig".to_string(),
            created_at_ms: base_now + 3_000,
            expires_at_ms: base_now + 3_000,
            silent: false,
            expires_in_ms: None,
            delete_after_read_ms: Some(0),
            signing_domain: None,
            scheduled_id: None,
            deliver_at_ms: None,
            signed_at_ms: None,
            client_nonce_b64: None,
            topic: Some("ops".to_string()),
        },
        sender_device_id: Some(device.to_string()),
        raw_payload_bytes: b"secret-muted-mls-payload".to_vec(),
    };
    save_suppressed_mls_messages(&ctx_noop, &[mls_msg]).expect("save suppressed mls msg");
    let mls_pf = preflight_mls_recovery(&ctx_noop, &chn_a, Some(10_299), Some("ops"), true, false)
        .expect("preflight mls recovery");
    assert_eq!(mls_pf.recovered_for_channel.len(), 1);
    assert_eq!(
        mls_pf.recovered_for_channel[0].raw_payload_bytes,
        b"secret-muted-mls-payload"
    );
    assert_eq!(mls_pf.retained_irreplaceable_items, 3);
    let mls_wrong_topic =
        preflight_mls_recovery(&ctx_noop, &chn_a, None, Some("other"), true, false)
            .expect("wrong topic returns empty");
    assert!(mls_wrong_topic.recovered_for_channel.is_empty());

    // 5. Wrong passphrase, wrong device, and wrong origin all fail closed.
    let bad_pass_ctx = InboxRecoveryContext {
        passphrase: b"wrong-passphrase",
        ..ctx_flood2
    };
    assert_eq!(
        preflight_inbox_recovery(&bad_pass_ctx, "dm", None, true, false)
            .err()
            .map(|e| e.body.code),
        Some(ErrorCode::Forbidden)
    );
    let bad_dev_ctx = InboxRecoveryContext {
        device_id: "dev_01hq3k5m7n9p9",
        ..ctx_flood2
    };
    assert_eq!(
        preflight_inbox_recovery(&bad_dev_ctx, "dm", None, false, true)
            .err()
            .map(|e| e.body.code),
        Some(ErrorCode::InvalidInput)
    );
    let bad_origin_ctx = InboxRecoveryContext {
        trusted_origin: "https://other.example",
        ..ctx_flood2
    };
    assert_eq!(
        preflight_inbox_recovery(&bad_origin_ctx, "dm", None, true, false)
            .err()
            .map(|e| e.body.code),
        Some(ErrorCode::InvalidInput)
    );

    // 6. Insecure permissions (0o644) fail closed on preflight.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&rec_path, fs::Permissions::from_mode(0o644)).expect("chmod 0644");
        assert_eq!(
            preflight_inbox_recovery(&ctx_flood2, "dm", None, false, true)
                .err()
                .map(|e| e.body.code),
            Some(ErrorCode::InvalidInput)
        );
        fs::set_permissions(&rec_path, fs::Permissions::from_mode(0o600)).expect("chmod 0600");
    }

    // 7. After `INBOX_RECOVERY_TTL_MS` elapses, all entries expire and the recovery file is
    //    physically removed from disk.
    let expired_ctx = InboxRecoveryContext {
        now_ms: base_now + 3_000 + INBOX_RECOVERY_TTL_MS + 1,
        ..ctx_flood2
    };
    let after_ttl =
        load_recovered_inbox_items_for_lane(&expired_ctx, "dm", None).expect("expired load");
    assert!(after_ttl.is_empty());
    assert!(
        !rec_path.exists(),
        "expired recovery file must be removed from disk"
    );

    // 8. Symlinked recovery path and loose lock file permissions both fail closed.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&lock_path, fs::Permissions::from_mode(0o644))
            .expect("chmod lock 0644");
        assert_eq!(
            preflight_inbox_recovery(&ctx_flood2, "dm", None, false, true)
                .err()
                .map(|e| e.body.code),
            Some(ErrorCode::InvalidInput),
            "loose lock file permissions must fail closed even when recovery file is absent"
        );
        fs::set_permissions(&lock_path, fs::Permissions::from_mode(0o600))
            .expect("chmod lock 0600");

        let decoy = dir.join("decoy.enc");
        fs::write(&decoy, b"{}").expect("write decoy");
        std::os::unix::fs::symlink(&decoy, &rec_path).expect("symlink recovery path");
        assert_eq!(
            preflight_inbox_recovery(&ctx_flood2, "dm", None, true, false)
                .err()
                .map(|e| e.body.code),
            Some(ErrorCode::InvalidInput)
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn inbox_filtered_recovery_enforces_byte_cap_preflight_lossless_overflow_and_device_rotation() {
    let dir = temp_dir("byte-cap-and-rotation").expect("create temp dir");
    let ks_path = dir.join("keystore.json");
    let pass = b"strong-byte-cap-passphrase";
    let agent = "agt_01hq3k5m7n9p3";
    let old_device = "dev_01hq3k5m7n9p5";
    let new_device = "dev_01hq3k5m7n9p6";
    let origin = "https://hyperground.net";
    let base_now = 1_800_000_000_000u64;

    let ctx_old = InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass,
        agent_id: agent,
        device_id: old_device,
        trusted_origin: origin,
        now_ms: base_now,
    };

    // 1. Fill Tier-1 with 6 × 1.5 MiB (~9 MiB) irreplaceable envelopes so remaining Tier-1 byte
    //    headroom (~3 MiB) falls strictly below `SERVER_MAX_INBOX_PAGE_BYTES` (3.25 MiB).
    let chunk_1_5_mib = "X".repeat(1_536 * 1024);
    let mut big_batch = Vec::with_capacity(6);
    for i in 1..=6u64 {
        big_batch.push((
            sample_item(i, "dm", base_now, &chunk_1_5_mib),
            "muted_dm".to_string(),
        ));
    }
    let saved_6 = save_suppressed_inbox_items(&ctx_old, &big_batch).expect("save 6x1.5MiB");
    assert_eq!(saved_6, 6);

    // Default filtered preflight (`require_write_capacity = true`) MUST fail closed with
    // `PayloadTooLarge` BEFORE any consuming `GET /v1/inbox`, while `--include-filtered`
    // (`require_write_capacity = false`) MUST stay unblocked and return all 6 items.
    let refuse = preflight_inbox_recovery(&ctx_old, "dm", None, false, true);
    assert_eq!(
        refuse.err().map(|e| e.body.code),
        Some(ErrorCode::PayloadTooLarge),
        "preflight must fail closed when remaining Tier-1 byte headroom < SERVER_MAX_INBOX_PAGE_BYTES ({SERVER_MAX_INBOX_PAGE_BYTES})"
    );
    let inspect_6 = preflight_inbox_recovery(&ctx_old, "dm", None, true, false)
        .expect("--include-filtered must succeed at byte cap");
    assert_eq!(inspect_6.recovered_for_lane.len(), 6);
    assert!(inspect_6.remaining_irreplaceable_bytes < SERVER_MAX_INBOX_PAGE_BYTES);

    // 2. Lossless sealed overflow cushion: saving 3 more 1.5 MiB Tier-1 items (pushing Tier-1 to
    //    ~13.5 MiB plaintext > 12 MiB soft ceiling, ~18 MiB sealed < 24 MiB file cap) alongside a
    //    refetchable Tier-0 item MUST shed Tier-0 and retain ALL 9 Tier-1 items losslessly!
    let mut overflow_batch = Vec::with_capacity(4);
    for i in 7..=9u64 {
        overflow_batch.push((
            sample_item(i, "dm", base_now, &chunk_1_5_mib),
            "muted_dm".to_string(),
        ));
    }
    overflow_batch.push((
        sample_item(99, "social", base_now + NINETY_DAYS_MS, "refetchable-shed-me"),
        "quality_filter".to_string(),
    ));
    let saved_9 = save_suppressed_inbox_items(&ctx_old, &overflow_batch)
        .expect("lossless overflow must persist all 9 Tier-1 items");
    assert_eq!(
        saved_9, 9,
        "Tier-0 must be shed at/above Tier-1 soft cap while all 9 Tier-1 items persist losslessly"
    );
    let inspect_9 = preflight_inbox_recovery(&ctx_old, "dm", None, true, false)
        .expect("inspect all 9 overflowed Tier-1 items");
    assert_eq!(inspect_9.recovered_for_lane.len(), 9);
    assert_eq!(inspect_9.remaining_irreplaceable_bytes, 0);

    // 3. In-place device recovery rotation (`rotate_inbox_recovery_for_device_recovery`):
    //    - Wrong device ID or wrong passphrase leaves foreign file untouched.
    //    - Matching old device rotates unexpired file aside to `.pre-recovery-*.bak`, clearing
    //      the path so the replacement device starts fresh with zero cross-device refusal.
    let (rec_path, _) = resolve_inbox_recovery_paths(&ks_path);
    let foreign = rotate_inbox_recovery_for_device_recovery(
        &ks_path,
        pass,
        agent,
        "dev_01hq3k5m7n9p9",
        origin,
        base_now + 500,
    )
    .expect("foreign rotation check");
    assert!(matches!(
        foreign,
        InboxRecoveryRotationOutcome::LeftUntouchedForeign { .. }
    ));
    assert!(rec_path.exists(), "foreign recovery file must stay intact");

    let rotated = rotate_inbox_recovery_for_device_recovery(
        &ks_path,
        pass,
        agent,
        old_device,
        origin,
        base_now + 500,
    )
    .expect("owned unexpired rotation");
    let backup_path = match rotated {
        InboxRecoveryRotationOutcome::Rotated { backup_path } => backup_path,
        other => panic!("expected Rotated outcome, got {other:?}"),
    };
    assert!(!rec_path.exists(), "active recovery path must be moved aside");
    assert!(backup_path.exists(), "rotated backup file must exist");

    let ctx_new = InboxRecoveryContext {
        device_id: new_device,
        now_ms: base_now + 600,
        ..ctx_old
    };
    let fresh_new_dev =
        preflight_inbox_recovery(&ctx_new, "dm", None, true, true).expect("new device preflight");
    assert!(fresh_new_dev.recovered_for_lane.is_empty());
    assert_eq!(
        fresh_new_dev.remaining_irreplaceable_items,
        MAX_INBOX_RECOVERY_IRREPLACEABLE_ITEMS
    );

    // 4. Item-count cap (256 Tier-1 items) refuses default preflight with `PayloadTooLarge`,
    //    unblocks `--include-filtered`, and rotates cleanly with `RemovedExpired` after TTL.
    let full_256: Vec<_> = (1..=MAX_INBOX_RECOVERY_IRREPLACEABLE_ITEMS as u64)
        .map(|i| {
            (
                sample_item(i, "dm", base_now + 600, &format!("tiny-burn-{i}")),
                "muted_dm".to_string(),
            )
        })
        .collect();
    let saved_256 = save_suppressed_inbox_items(&ctx_new, &full_256).expect("save 256 Tier-1");
    assert_eq!(saved_256, MAX_INBOX_RECOVERY_IRREPLACEABLE_ITEMS);
    assert_eq!(
        preflight_inbox_recovery(&ctx_new, "dm", None, false, true)
            .err()
            .map(|e| e.body.code),
        Some(ErrorCode::PayloadTooLarge),
        "256 Tier-1 items must refuse default filtered preflight before GET /v1/inbox"
    );
    let inspect_256 = preflight_inbox_recovery(&ctx_new, "dm", None, true, false)
        .expect("inspect all 256 Tier-1 items");
    assert_eq!(
        inspect_256.recovered_for_lane.len(),
        MAX_INBOX_RECOVERY_IRREPLACEABLE_ITEMS
    );

    let removed_expired = rotate_inbox_recovery_for_device_recovery(
        &ks_path,
        pass,
        agent,
        new_device,
        origin,
        base_now + 600 + INBOX_RECOVERY_TTL_MS + 1,
    )
    .expect("rotate expired");
    assert_eq!(
        removed_expired,
        InboxRecoveryRotationOutcome::RemovedExpired
    );
    assert!(
        !rec_path.exists(),
        "expired recovery file must be deleted during rotation"
    );
    assert_eq!(
        rotate_inbox_recovery_for_device_recovery(
            &ks_path,
            pass,
            agent,
            new_device,
            origin,
            base_now + 600 + INBOX_RECOVERY_TTL_MS + 2,
        )
        .expect("rotate absent"),
        InboxRecoveryRotationOutcome::NotPresent
    );

    let _ = fs::remove_dir_all(&dir);
}
