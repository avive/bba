//! Integration and mock-HTTP CLI tests for encrypted inbox-recovery Argon2id key caching
//! (`InboxRecoveryKeyCache`) and HTTP `Date` server-clock tiering + local deadline translation:
//! - Reusing one `InboxRecoveryKeyCache` across `save`, `preflight`, `tighten`, and `drain`
//!   (both inbox envelopes and direct-read MLS entries) performs strictly 1 Argon2id derivation
//!   while remaining 100% wire-interoperable with uncached opens.
//! - Extreme negative client clock skew (`-2 hours` behind server): Tier-1 protection under
//!   Tier-0 floods, short `3 s` `Some(false)` local expiry (never stretched to 15 min), and
//!   legacy `burned_on_read == None` classification.
//! - Extreme positive client clock skew (`+2 hours` ahead of server): Tier-0 refetchable items
//!   remain Tier 0 across reload/merge (no false Tier-1 promotion), `10-minute` `Some(false)`
//!   items remain recoverable locally (never immediately pruned on save), and deadline tightening
//!   tracks translated local time accurately.
//! - Sub-second IMF-fixdate truncation neutrality on NTP-synced hosts (`local_now ∈ [S, S + 999]`)
//!   plus `+999 ms` keep-side boundary for Tier-1 classification.
//! - Hostile far-past and far-future `Date` headers can never extend local retention past
//!   `saved_at_ms + INBOX_RECOVERY_TTL_MS`.
//! - MLS `mls_entry_retain_until_ms`, `is_irreplaceable_suppressed_mls_message_at_server_time`,
//!   and `callback_failure_retain_until_ms_at_server_time` under `+/- 2 hour` skew.
//! - End-to-end mock-HTTP CLI tests for `hgy inbox` (multi-page + follow-up `--include-filtered`)
//!   and `hgy watch --once` (SSE) with skewed `Date` response headers verifying the one-time
//!   large-clock-skew stderr warning and accurate local retention under `+2 hour` skew.

use bba_cli::client::HTTP_DATE_TRUNCATION_SLACK_MS;
use bba_cli::hooks_state::callback_failure_retain_until_ms_at_server_time;
use bba_cli::inbox_recovery::{
    INBOX_RECOVERY_TTL_MS, InboxRecoveryContext, RecoveredSuppressedInboxItem,
    RecoveredSuppressedMlsMessage, drain_recovered_inbox_items_cached,
    drain_recovered_mls_messages_cached, inbox_entry_retain_until_ms,
    is_irreplaceable_suppressed_item_at_server_time,
    is_irreplaceable_suppressed_mls_message_at_server_time, mls_entry_retain_until_ms,
    preflight_inbox_recovery, preflight_inbox_recovery_cached, preflight_mls_recovery_cached,
    save_suppressed_inbox_items_with_cursors_cached,
    save_suppressed_mls_messages_with_fingerprints_cached,
    tighten_existing_recovered_inbox_deadlines_cached,
    tighten_existing_recovered_mls_deadlines_cached, translate_server_deadline_to_local,
};
use bba_cli::keystore::{LocalKeystoreState, save_keystore};
use bba_crypto::{
    HpkePublicKey, InboxRecoveryKeyCache, PersonalStateDeviceKey, PqHpkeBox,
    seal_multi_device_personal_state,
};
use bba_proto::{
    ApiErrorBody, CipherSuiteId, EncryptedChannelMessageViewDto, ErrorCode, IdKind,
    MutedAccountEntry, PersonalMutesStateV1, PersonalStateViewDto, SealedInboxItemDto,
    WIRE_PROTOCOL_VERSION_V2, b64_encode, format_typed_id,
};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::oneshot;
use tokio::task::JoinSet;

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hgy-rec-cache-skew-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    fs::canonicalize(&dir)
}

fn write_mode(path: &Path, contents: &[u8], mode: u32) -> std::io::Result<()> {
    fs::write(path, contents)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn hgy_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_hgy"))
}

/// Format a Unix epoch millisecond timestamp as RFC 9110 IMF-fixdate (whole-second GMT).
fn format_imf_fixdate(unix_ms: u64) -> String {
    let secs = unix_ms / 1_000;
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;
    // Howard Hinnant's civil_from_days algorithm (inverse of days_from_civil).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    // 1970-01-01 was Thursday (index 4 where Sun=0..Sat=6).
    let dow_idx = (days + 4).rem_euclid(7) as usize;
    const DOW: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MON: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
        DOW[dow_idx],
        day,
        MON[(month - 1) as usize],
        year,
        hour,
        min,
        sec
    )
}

fn make_inbox_item(
    seq: u64,
    sender_seq: u64,
    created_at_ms: u64,
    expires_at_ms: u64,
    burned_on_read: Option<bool>,
) -> SealedInboxItemDto {
    SealedInboxItemDto {
        event_id: format_typed_id(IdKind::Event, seq),
        lane: "dm".to_string(),
        silent: false,
        created_at_ms,
        expires_at_ms,
        cipher_suite: CipherSuiteId::HpkeMlKem1024P384Aes256Gcm,
        encapsulated_key_b64: "enc".to_string(),
        ciphertext_b64: format!("ct-{seq}"),
        device_seals: Vec::new(),
        envelope_kind: Some("dm_request".to_string()),
        context_id: Some(format_typed_id(IdKind::Dm, sender_seq)),
        dm_initiator_agent_id: Some(format_typed_id(IdKind::Agent, sender_seq)),
        dm_recipient_agent_id: Some(format_typed_id(IdKind::Agent, 9_000)),
        burned_on_read,
    }
}

fn make_mls_wire(
    seq: u64,
    sender_id: &str,
    created_at_ms: u64,
    expires_at_ms: u64,
    expires_in_ms: Option<u64>,
    delete_after_read_ms: Option<u64>,
) -> EncryptedChannelMessageViewDto {
    EncryptedChannelMessageViewDto {
        protocol_version: Some(2),
        msg_id: format_typed_id(IdKind::Event, seq),
        mls_epoch: 1,
        sender_agent_id: sender_id.to_string(),
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        ciphertext_b64: format!("mls-ct-{seq}"),
        author_signature_b64: "sig".to_string(),
        created_at_ms,
        expires_at_ms,
        silent: false,
        expires_in_ms,
        delete_after_read_ms,
        signing_domain: None,
        scheduled_id: None,
        deliver_at_ms: None,
        signed_at_ms: None,
        client_nonce_b64: None,
        topic: None,
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "test helper building a sealed dm_request inbox envelope with explicit expiry and burned_on_read"
)]
fn seal_dm_request_item(
    event_id: &str,
    dm_id: &str,
    sender_agent_id: &str,
    recipient_agent_id: &str,
    recipient_ks: &LocalKeystoreState,
    created_at_ms: u64,
    expires_at_ms: u64,
    burned_on_read: Option<bool>,
    plaintext_body: &str,
) -> Result<SealedInboxItemDto, Box<dyn std::error::Error>> {
    let mut hpke = PqHpkeBox::for_suite(recipient_ks.device.hpke_suite)?;
    let aad = format!("dmreq:{sender_agent_id}:{recipient_agent_id}");
    let recip_pk = HpkePublicKey::new(recipient_ks.device.hpke_public_key.clone());
    let (enc, ct) = hpke.seal_oneshot(
        &recip_pk,
        b"bba-dm-request-v1",
        aad.as_bytes(),
        plaintext_body.as_bytes(),
    )?;
    Ok(SealedInboxItemDto {
        event_id: event_id.to_string(),
        lane: "dm".to_string(),
        silent: false,
        created_at_ms,
        expires_at_ms,
        cipher_suite: recipient_ks.device.hpke_suite,
        encapsulated_key_b64: b64_encode(&enc),
        ciphertext_b64: b64_encode(&ct),
        device_seals: Vec::new(),
        envelope_kind: Some("dm_request".to_string()),
        context_id: Some(dm_id.to_string()),
        dm_initiator_agent_id: Some(sender_agent_id.to_string()),
        dm_recipient_agent_id: Some(recipient_agent_id.to_string()),
        burned_on_read,
    })
}

fn seal_mutes_view(
    bob_ks: &LocalKeystoreState,
    bob_agent_id: &str,
    bob_device_id: &str,
    mutes: &PersonalMutesStateV1,
) -> Result<PersonalStateViewDto, Box<dyn std::error::Error>> {
    let plain = serde_json::to_vec(mutes)?;
    let dev_key = PersonalStateDeviceKey {
        device_id: bob_device_id,
        cipher_suite: bob_ks.device.hpke_suite,
        hpke_pubkey: &bob_ks.device.hpke_public_key,
    };
    let sealed = seal_multi_device_personal_state(
        bob_agent_id,
        "mutes",
        1,
        bob_device_id,
        &[dev_key],
        &plain,
    )?;
    Ok(PersonalStateViewDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        cipher_suite: sealed.cipher_suite,
        encapsulated_key_b64: b64_encode(&sealed.encapsulated_key),
        ciphertext_b64: b64_encode(&sealed.ciphertext),
        version: 1,
        expected_version: 1,
    })
}

#[test]
fn inbox_recovery_key_cache_reuses_single_kdf_across_preflight_save_tighten_and_drain() {
    let dir = temp_dir("key-cache-reuse").expect("temp dir");
    let ks_path = dir.join("keystore.json");
    let pass = b"recovery-cache-reuse-pass-42";
    let agent = format_typed_id(IdKind::Agent, 9_000);
    let device = format_typed_id(IdKind::Device, 9_100);
    let origin = "http://127.0.0.1:9111";
    let base_now = 1_780_000_000_000u64;

    let ctx = InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass,
        agent_id: &agent,
        device_id: &device,
        trusted_origin: origin,
        now_ms: base_now,
    };

    let mut cache = InboxRecoveryKeyCache::default();
    let item1 = make_inbox_item(1001, 11, base_now, base_now + 600_000, Some(false));
    let item2 = make_inbox_item(1002, 12, base_now, base_now + 600_000, Some(false));

    // 1. Cold save derives Argon2id once.
    save_suppressed_inbox_items_with_cursors_cached(
        &ctx,
        &[(item1.clone(), "muted_account".to_string(), Vec::new())],
        Some(base_now),
        Some(&mut cache),
    )
    .expect("cold save");
    assert_eq!(
        cache.kdf_derivations(),
        1,
        "cold save must perform exactly 1 Argon2id derivation"
    );

    // 2. Subsequent preflight, second save, tighten, and drain reuse the cached key (0 extra KDFs).
    let pf = preflight_inbox_recovery_cached(&ctx, "dm", None, true, true, Some(&mut cache))
        .expect("warm preflight");
    assert_eq!(pf.recovered_for_lane.len(), 1);
    assert_eq!(cache.kdf_derivations(), 1);

    save_suppressed_inbox_items_with_cursors_cached(
        &ctx,
        &[(item2.clone(), "muted_account".to_string(), Vec::new())],
        Some(base_now),
        Some(&mut cache),
    )
    .expect("warm second save");
    assert_eq!(cache.kdf_derivations(), 1);

    let tightened = tighten_existing_recovered_inbox_deadlines_cached(
        &ctx,
        &[(item2.event_id.clone(), Some(false), base_now + 120_000)],
        Some(&mut cache),
    )
    .expect("warm tighten");
    assert_eq!(tightened, 1);
    assert_eq!(cache.kdf_derivations(), 1);

    let drained = drain_recovered_inbox_items_cached(
        &ctx,
        std::slice::from_ref(&item1.event_id),
        Some(&mut cache),
    )
    .expect("warm drain");
    assert_eq!(drained, 1);
    assert_eq!(cache.kdf_derivations(), 1);

    // 3. MLS save/preflight/tighten/drain on the exact same store ALSO reuse the same warm key.
    let chn_id = format_typed_id(IdKind::Channel, 9_200);
    let mls_entry = RecoveredSuppressedMlsMessage {
        channel_id: chn_id.clone(),
        saved_at_ms: base_now,
        saved_server_now_ms: Some(base_now),
        reason: "muted_keyword".to_string(),
        wire: make_mls_wire(
            2001,
            &format_typed_id(IdKind::Agent, 13),
            base_now,
            base_now + 600_000,
            Some(600_000),
            Some(600_000),
        ),
        sender_device_id: Some(format_typed_id(IdKind::Device, 13)),
        raw_payload_bytes: b"mls-secret".to_vec(),
    };
    save_suppressed_mls_messages_with_fingerprints_cached(
        &ctx,
        std::slice::from_ref(&mls_entry),
        &[],
        Some(&mut cache),
    )
    .expect("warm mls save");
    let pf_mls =
        preflight_mls_recovery_cached(&ctx, &chn_id, None, None, true, true, Some(&mut cache))
            .expect("warm mls preflight");
    assert_eq!(pf_mls.recovered_for_channel.len(), 1);
    let tightened_mls = tighten_existing_recovered_mls_deadlines_cached(
        &ctx,
        &[(
            mls_entry.wire.msg_id.clone(),
            base_now + 90_000,
            Some(90_000),
            Some(90_000),
        )],
        Some(&mut cache),
    )
    .expect("warm mls tighten");
    assert_eq!(tightened_mls, 1);
    let drained_mls = drain_recovered_mls_messages_cached(
        &ctx,
        std::slice::from_ref(&mls_entry.wire.msg_id),
        Some(&mut cache),
    )
    .expect("warm mls drain");
    assert_eq!(drained_mls, 1);
    assert_eq!(
        cache.kdf_derivations(),
        1,
        "all 9 inbox + MLS recovery operations must reuse the single warm Argon2id key"
    );

    // 4. Uncached open (passing no cache) must decrypt the exact remaining entry cleanly.
    let uncached_pf =
        preflight_inbox_recovery(&ctx, "dm", None, true, false).expect("uncached interop open");
    assert_eq!(uncached_pf.recovered_for_lane.len(), 1);
    assert_eq!(uncached_pf.recovered_for_lane[0].item.event_id, item2.event_id);
    assert_eq!(
        uncached_pf.recovered_for_lane[0].item.expires_at_ms,
        base_now + 120_000
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn http_date_server_clock_skew_tiering_translation_truncation_and_hostile_bounds() {
    let dir = temp_dir("skew-math").expect("temp dir");
    let ks_path = dir.join("keystore.json");
    let pass = b"skew-math-pass-42";
    let agent = format_typed_id(IdKind::Agent, 9_000);
    let device = format_typed_id(IdKind::Device, 9_101);
    let origin = "http://127.0.0.1:9112";
    let server_now = 1_780_000_000_000u64;
    let two_hours_ms = 2 * 3_600_000u64;

    // 1. NTP-synced sub-second HTTP Date truncation neutrality (`local_now ∈ [S, S + 999]`):
    //    no artificial +850 ms drift on synchronized hosts!
    let synced_local = server_now + 850;
    let short_exp = synced_local + 2_200;
    assert_eq!(
        translate_server_deadline_to_local(short_exp, server_now, synced_local),
        short_exp,
        "NTP-synced host inside [server_date, server_date + 999] must have zero truncation drift"
    );
    assert_eq!(
        translate_server_deadline_to_local(server_now + 3_000, server_now, server_now),
        server_now + 3_000,
        "exact whole-second equality must return raw server deadline unchanged"
    );

    // 2. `+999 ms` IMF-fixdate keep-side boundary for Tier-1 classification:
    let near_boundary_item = make_inbox_item(
        1,
        1,
        server_now,
        server_now + INBOX_RECOVERY_TTL_MS + 500,
        Some(false),
    );
    assert!(
        is_irreplaceable_suppressed_item_at_server_time(
            &near_boundary_item,
            server_now - two_hours_ms,
            Some(server_now)
        ),
        "item expiring at server_date + 15m + 500ms must stay protected in Tier 1 under +999ms slack"
    );
    let just_outside_item = make_inbox_item(
        2,
        1,
        server_now,
        server_now + INBOX_RECOVERY_TTL_MS + HTTP_DATE_TRUNCATION_SLACK_MS + 1,
        Some(false),
    );
    assert!(
        !is_irreplaceable_suppressed_item_at_server_time(
            &just_outside_item,
            server_now + two_hours_ms,
            Some(server_now)
        ),
        "item expiring past server_date + 15m + 999ms must classify as Tier 0 even under +2h local skew"
    );

    // 3. Extreme NEGATIVE client clock skew (`-2 hours` behind server):
    let local_neg = server_now - two_hours_ms;
    let ctx_neg = InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass,
        agent_id: &agent,
        device_id: &device,
        trusted_origin: origin,
        now_ms: local_neg,
    };
    let mut cache = InboxRecoveryKeyCache::default();
    let tier1_10m = make_inbox_item(10, 10, server_now, server_now + 600_000, Some(false));
    let timed_3s = make_inbox_item(11, 11, server_now, server_now + 3_000, Some(false));
    let legacy_burned = make_inbox_item(12, 12, server_now, server_now - 50, None);
    let legacy_10m = make_inbox_item(13, 13, server_now, server_now + 600_000, None);
    let mut neg_batch = vec![
        (tier1_10m.clone(), "muted_account".to_string(), Vec::new()),
        (timed_3s.clone(), "muted_account".to_string(), Vec::new()),
        (legacy_burned.clone(), "muted_account".to_string(), Vec::new()),
        (legacy_10m.clone(), "muted_account".to_string(), Vec::new()),
    ];
    // Flood with 80 Tier-0 refetchable items (`server_now + 1h`) — must NOT evict `tier1_10m`.
    for i in 0..80u64 {
        neg_batch.push((
            make_inbox_item(100 + i, 500 + i, server_now, server_now + 3_600_000, Some(false)),
            "muted_account".to_string(),
            Vec::new(),
        ));
    }
    save_suppressed_inbox_items_with_cursors_cached(
        &ctx_neg,
        &neg_batch,
        Some(server_now),
        Some(&mut cache),
    )
    .expect("save under -2h skew");

    // At local_neg + 2.5s: all four special items are live; `tier1_10m` is marked Tier 1.
    let pf_neg_2500 = preflight_inbox_recovery_cached(
        &InboxRecoveryContext {
            now_ms: local_neg + 2_500,
            ..ctx_neg
        },
        "dm",
        None,
        true,
        false,
        Some(&mut cache),
    )
    .expect("preflight -2h at +2.5s");
    let e_tier1 = pf_neg_2500
        .recovered_for_lane
        .iter()
        .find(|e| e.item.event_id == tier1_10m.event_id)
        .expect("10-min item must survive Tier-0 flood under -2h skew");
    assert!(e_tier1.irreplaceable, "10-min item must be Tier 1 under -2h skew");
    assert_eq!(e_tier1.saved_server_now_ms, Some(server_now));
    assert!(
        pf_neg_2500
            .recovered_for_lane
            .iter()
            .any(|e| e.item.event_id == timed_3s.event_id),
        "3s timed item must still be live at +2.5s local"
    );

    // At local_neg + 3.5s: `timed_3s` MUST be expired & pruned (NOT held for 15 min!).
    let pf_neg_3500 = preflight_inbox_recovery_cached(
        &InboxRecoveryContext {
            now_ms: local_neg + 3_500,
            ..ctx_neg
        },
        "dm",
        None,
        true,
        false,
        Some(&mut cache),
    )
    .expect("preflight -2h at +3.5s");
    assert!(
        !pf_neg_3500
            .recovered_for_lane
            .iter()
            .any(|e| e.item.event_id == timed_3s.event_id),
        "3s Some(false) item must expire in 3s local time even under -2h client skew"
    );
    // At local_neg + 12 min: `legacy_burned` (15m) still lives, `legacy_10m` (10m) expired.
    let pf_neg_12m = preflight_inbox_recovery_cached(
        &InboxRecoveryContext {
            now_ms: local_neg + 12 * 60_000,
            ..ctx_neg
        },
        "dm",
        None,
        true,
        false,
        Some(&mut cache),
    )
    .expect("preflight -2h at +12m");
    assert!(
        pf_neg_12m
            .recovered_for_lane
            .iter()
            .any(|e| e.item.event_id == legacy_burned.event_id),
        "legacy burned_on_read=None item burned on server must retain 15 min under -2h skew"
    );
    assert!(
        !pf_neg_12m
            .recovered_for_lane
            .iter()
            .any(|e| e.item.event_id == legacy_10m.event_id),
        "legacy burned_on_read=None 10-min item must expire at 10 min under -2h skew"
    );

    // 4. Extreme POSITIVE client clock skew (`+2 hours` ahead of server):
    let dir_pos = temp_dir("skew-pos").expect("temp dir pos");
    let ks_pos = dir_pos.join("keystore.json");
    let local_pos = server_now + two_hours_ms;
    let ctx_pos = InboxRecoveryContext {
        keystore_path: &ks_pos,
        passphrase: pass,
        agent_id: &agent,
        device_id: &device,
        trusted_origin: origin,
        now_ms: local_pos,
    };
    let mut cache_pos = InboxRecoveryKeyCache::default();
    let tier0_1h = make_inbox_item(201, 20, server_now, server_now + 3_600_000, Some(false));
    let timed_10m = make_inbox_item(202, 21, server_now, server_now + 600_000, Some(false));
    save_suppressed_inbox_items_with_cursors_cached(
        &ctx_pos,
        &[
            (tier0_1h.clone(), "muted_account".to_string(), Vec::new()),
            (timed_10m.clone(), "muted_account".to_string(), Vec::new()),
        ],
        Some(server_now),
        Some(&mut cache_pos),
    )
    .expect("save under +2h skew");

    // Reloading from disk MUST keep `tier0_1h` in Tier 0 (no false Tier-1 promotion!) AND keep
    // `timed_10m` alive (not immediately pruned despite `expires_at_ms < local_pos`!).
    let pf_pos = preflight_inbox_recovery_cached(
        &InboxRecoveryContext {
            now_ms: local_pos + 1_000,
            ..ctx_pos
        },
        "dm",
        None,
        true,
        false,
        Some(&mut cache_pos),
    )
    .expect("preflight +2h after reload");
    let e_tier0 = pf_pos
        .recovered_for_lane
        .iter()
        .find(|e| e.item.event_id == tier0_1h.event_id)
        .expect("1h item retained under +2h skew");
    assert!(
        !e_tier0.irreplaceable,
        "1h refetchable item must NOT be falsely promoted to Tier 1 on reload under +2h skew"
    );
    let e_10m = pf_pos
        .recovered_for_lane
        .iter()
        .find(|e| e.item.event_id == timed_10m.event_id)
        .expect("10-min Some(false) item must NOT be immediately pruned under +2h skew");
    assert!(e_10m.irreplaceable);
    // Under +2h skew (`local_pos > server_now + 999`), server_ref_ms = server_now + 999 (never late!).
    assert_eq!(
        inbox_entry_retain_until_ms(e_10m),
        local_pos + 600_000 - HTTP_DATE_TRUNCATION_SLACK_MS
    );

    // Tightening `timed_10m` to `server_now + 30s` must keep it live at +28s and expire it at +30s!
    let tightened = tighten_existing_recovered_inbox_deadlines_cached(
        &InboxRecoveryContext {
            now_ms: local_pos + 5_000,
            ..ctx_pos
        },
        &[(timed_10m.event_id.clone(), Some(false), server_now + 30_000)],
        Some(&mut cache_pos),
    )
    .expect("tighten under +2h skew");
    assert_eq!(tightened, 1);
    let pf_pos_28s = preflight_inbox_recovery_cached(
        &InboxRecoveryContext {
            now_ms: local_pos + 28_000,
            ..ctx_pos
        },
        "dm",
        None,
        true,
        false,
        Some(&mut cache_pos),
    )
    .expect("preflight +2h at +28s");
    assert!(
        pf_pos_28s
            .recovered_for_lane
            .iter()
            .any(|e| e.item.event_id == timed_10m.event_id),
        "tightened 30s item must still be live at +28s local under +2h skew"
    );
    let pf_pos_30s = preflight_inbox_recovery_cached(
        &InboxRecoveryContext {
            now_ms: local_pos + 30_000,
            ..ctx_pos
        },
        "dm",
        None,
        true,
        false,
        Some(&mut cache_pos),
    )
    .expect("preflight +2h at +30s");
    assert!(
        !pf_pos_30s
            .recovered_for_lane
            .iter()
            .any(|e| e.item.event_id == timed_10m.event_id),
        "tightened 30s item must expire by +30s local under +2h skew"
    );

    // 5. Hostile far-past and far-future `Date` headers NEVER extend retention past `saved_at + 15m`.
    let hostile_past_entry = RecoveredSuppressedInboxItem {
        saved_at_ms: server_now,
        saved_server_now_ms: Some(1_000_000),
        reason: "muted_account".to_string(),
        irreplaceable: true,
        source_cursors: Vec::new(),
        item: make_inbox_item(301, 30, server_now, server_now + 60_000, Some(false)),
    };
    assert_eq!(
        inbox_entry_retain_until_ms(&hostile_past_entry),
        server_now + INBOX_RECOVERY_TTL_MS,
        "hostile far-past Date must NEVER extend retention past local saved_at_ms + 15 min"
    );
    let hostile_future_burned = RecoveredSuppressedInboxItem {
        saved_at_ms: server_now,
        saved_server_now_ms: Some(server_now + 365 * 86_400_000),
        reason: "muted_account".to_string(),
        irreplaceable: true,
        source_cursors: Vec::new(),
        item: make_inbox_item(302, 30, server_now, server_now, Some(true)),
    };
    assert_eq!(
        inbox_entry_retain_until_ms(&hostile_future_burned),
        server_now + INBOX_RECOVERY_TTL_MS,
        "burned Some(true) item must always keep local saved_at_ms + 15 min even under hostile future Date"
    );

    // 6. MLS `mls_entry_retain_until_ms`, `is_irreplaceable_suppressed_mls_message_at_server_time`,
    //    and `callback_failure_retain_until_ms_at_server_time` under +/- 2h skew:
    let chn = format_typed_id(IdKind::Channel, 9_300);
    let sender = format_typed_id(IdKind::Agent, 40);
    let mls_1h_wire = make_mls_wire(401, &sender, server_now, server_now + 3_600_000, None, None);
    let mls_10m_wire = make_mls_wire(
        402,
        &sender,
        server_now,
        server_now + 600_000,
        Some(600_000),
        None,
    );
    let mls_dar0_5m_wire = make_mls_wire(
        403,
        &sender,
        server_now,
        server_now,
        Some(300_000),
        Some(0),
    );
    assert!(
        !is_irreplaceable_suppressed_mls_message_at_server_time(
            &mls_1h_wire,
            local_pos,
            Some(server_now)
        ),
        "1h MLS message must stay Tier 0 under +2h skew"
    );
    assert!(
        is_irreplaceable_suppressed_mls_message_at_server_time(
            &mls_10m_wire,
            local_neg,
            Some(server_now)
        ),
        "10m MLS message must classify irreplaceable under -2h skew"
    );
    let mls_10m_pos_entry = RecoveredSuppressedMlsMessage {
        channel_id: chn.clone(),
        saved_at_ms: local_pos,
        saved_server_now_ms: Some(server_now),
        reason: "muted_keyword".to_string(),
        wire: mls_10m_wire,
        sender_device_id: None,
        raw_payload_bytes: b"p".to_vec(),
    };
    assert_eq!(
        mls_entry_retain_until_ms(&mls_10m_pos_entry),
        local_pos + 600_000 - HTTP_DATE_TRUNCATION_SLACK_MS
    );
    let mls_dar0_5m_pos_entry = RecoveredSuppressedMlsMessage {
        channel_id: chn,
        saved_at_ms: local_pos,
        saved_server_now_ms: Some(server_now),
        reason: "muted_keyword".to_string(),
        wire: mls_dar0_5m_wire,
        sender_device_id: None,
        raw_payload_bytes: b"p".to_vec(),
    };
    assert_eq!(
        mls_entry_retain_until_ms(&mls_dar0_5m_pos_entry),
        local_pos + 300_000 - HTTP_DATE_TRUNCATION_SLACK_MS,
        "dar=0 MLS message with 5m expires_in_ms must translate hard expiry cleanly under +2h skew"
    );

    assert_eq!(
        callback_failure_retain_until_ms_at_server_time(
            server_now,
            server_now + 86_400_000,
            Some(false),
            local_pos,
            Some(server_now),
        ),
        None,
        "24h non-disappearing item must remain unbounded in callback DLQ even under +2h local skew"
    );
    assert_eq!(
        callback_failure_retain_until_ms_at_server_time(
            server_now,
            server_now + 600_000,
            Some(false),
            local_pos,
            Some(server_now),
        ),
        Some(local_pos + 600_000 - HTTP_DATE_TRUNCATION_SLACK_MS),
        "10m disappearing item in callback DLQ must translate cleanly under +2h local skew"
    );
    assert_eq!(
        callback_failure_retain_until_ms_at_server_time(
            server_now,
            server_now + 3_000,
            Some(false),
            local_neg,
            Some(server_now),
        ),
        Some(local_neg + 3_000),
        "3s disappearing item in callback DLQ must expire in 3s under -2h local skew"
    );

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&dir_pos);
}

#[tokio::test]
async fn cli_inbox_and_watch_warn_once_and_retain_suppressed_items_under_skewed_http_date()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("mock-http-skew")?;
    let pass = "skew-cli-e2e-pass-42";
    let ks_path = dir.join("keystore.json");
    let mls_path = dir.join("mls-state.enc");
    let hooks_path = dir.join("hooks.toml");

    let alice_id = format_typed_id(IdKind::Agent, 88_101);
    let bob_id = format_typed_id(IdKind::Agent, 88_102);
    let bob_dev = format_typed_id(IdKind::Device, 88_202);
    let dm_id = format_typed_id(IdKind::Dm, 88_301);

    let mut bob_ks = LocalKeystoreState::generate("bob-skew-dev").map_err(std::io::Error::other)?;
    bob_ks.agent_id = Some(bob_id.clone());
    bob_ks.device_id = Some(bob_dev.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base_url = format!("http://{}", listener.local_addr()?);
    let local_now = now_unix_ms();
    bob_ks
        .bind_trusted_origin(&base_url, true)
        .map_err(std::io::Error::other)?;
    bob_ks.set_session(
        &base_url,
        format!("bba_sess_{}", "b".repeat(64)),
        local_now + 3_600_000,
    );
    save_keystore(&ks_path, pass.as_bytes(), &bob_ks).map_err(std::io::Error::other)?;

    // Mute Alice so her DM requests are suppressed locally by both `hgy inbox` and `hgy watch`.
    let mutes_state = PersonalMutesStateV1 {
        muted_accounts: vec![MutedAccountEntry {
            agent_id: alice_id.clone(),
            created_at_ms: local_now,
            expires_at_ms: None,
        }],
        ..PersonalMutesStateV1::default()
    };
    let mutes_body = serde_json::to_vec(&seal_mutes_view(&bob_ks, &bob_id, &bob_dev, &mutes_state)?)?;

    // Simulate a server whose clock is 2 hours BEHIND the client (`local_now` is +2h ahead!).
    // A 10-minute `Some(false)` disappearing item has `expires_at_ms = server_now + 10 min`,
    // which is 1h 50m IN THE PAST relative to `local_now`! Without HTTP `Date` anchoring it
    // would be pruned immediately on save and lost forever.
    let two_hours_ms = 2 * 3_600_000u64;
    let server_now = ((local_now - two_hours_ms) / 1_000) * 1_000;
    let skewed_date_hdr = format_imf_fixdate(server_now);

    let evt_page1_id = format_typed_id(IdKind::Event, 88_901);
    let evt_page2_id = format_typed_id(IdKind::Event, 88_902);
    let evt_sse_id = format_typed_id(IdKind::Event, 88_903);

    let page1_item = seal_dm_request_item(
        &evt_page1_id,
        &dm_id,
        &alice_id,
        &bob_id,
        &bob_ks,
        server_now,
        server_now + 600_000,
        Some(false),
        "SKEWED_INBOX_PAGE1_TEN_MIN_BODY",
    )?;
    let page2_item = seal_dm_request_item(
        &evt_page2_id,
        &dm_id,
        &alice_id,
        &bob_id,
        &bob_ks,
        server_now,
        server_now + 3_600_000,
        Some(false),
        "SKEWED_INBOX_PAGE2_ONE_HOUR_BODY",
    )?;
    let sse_item = seal_dm_request_item(
        &evt_sse_id,
        &dm_id,
        &alice_id,
        &bob_id,
        &bob_ks,
        server_now,
        server_now + 600_000,
        Some(false),
        "SKEWED_WATCH_SSE_TEN_MIN_BODY",
    )?;

    let page1_body = serde_json::to_vec(&vec![page1_item])?;
    let page2_body = serde_json::to_vec(&vec![page2_item])?;
    let sse_json = serde_json::to_string(&sse_item)?;
    let inbox_empty = Arc::new(AtomicBool::new(false));
    let inbox_empty_srv = Arc::clone(&inbox_empty);
    let skewed_date_srv = skewed_date_hdr.clone();
    let evt_sse_id_srv = evt_sse_id.clone();

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        loop {
            tokio::select! {
                biased;
                _ = &mut stop_rx => break,
                accepted = listener.accept() => {
                    let Ok((mut stream, _)) = accepted else {
                        break;
                    };
                    let mut reader = BufReader::new(&mut stream);
                    let mut req_line = String::new();
                    if reader.read_line(&mut req_line).await.unwrap_or(0) == 0 {
                        continue;
                    }
                    let path = req_line
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or("/")
                        .to_string();
                    loop {
                        let mut hdr = String::new();
                        if reader.read_line(&mut hdr).await.unwrap_or(0) == 0
                            || hdr == "\r\n"
                            || hdr == "\n"
                        {
                            break;
                        }
                    }
                    let path_no_query = path.split('?').next().unwrap_or(&path);
                    if path_no_query == "/v1/events/stream" {
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nDate: {skewed_date_srv}\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\nid: {evt_sse_id_srv}\ndata: {sse_json}\n\n"
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                        let _ = stream.flush().await;
                        continue;
                    }
                    let (status, extra_headers, body) = if path_no_query == "/v1/state/mutes" {
                        (200, String::new(), mutes_body.clone())
                    } else if path_no_query == "/v1/inbox" {
                        if inbox_empty_srv.load(Ordering::SeqCst) {
                            (200, String::new(), b"[]".to_vec())
                        } else if path.contains("since=cur_page_2") {
                            (200, String::new(), page2_body.clone())
                        } else {
                            (
                                200,
                                "X-BBA-Has-More: true\r\nX-BBA-Next-Cursor: cur_page_2\r\n"
                                    .to_string(),
                                page1_body.clone(),
                            )
                        }
                    } else {
                        let err = ApiErrorBody::new(ErrorCode::NotFound, "mock route not found");
                        (404, String::new(), serde_json::to_vec(&err).unwrap_or_default())
                    };
                    let reason = if status == 200 { "OK" } else { "Not Found" };
                    let resp_head = format!(
                        "HTTP/1.1 {status} {reason}\r\nDate: {skewed_date_srv}\r\n{extra_headers}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(resp_head.as_bytes()).await;
                    let _ = stream.write_all(&body).await;
                    let _ = stream.flush().await;
                }
            }
        }
    });

    // 1. Default `hgy inbox --lane dm` fetches TWO pages with the +2h skewed Date header:
    //    - Must emit the large-clock-skew warning EXACTLY ONCE across the 2 pages.
    //    - Must retain BOTH suppressed items locally (`evt_page1_id` Tier 1, `evt_page2_id` Tier 0)
    //      with `saved_server_now_ms` populated (never pruning `evt_page1_id` despite `expires_at_ms < local_now`).
    let inbox_default = Command::new(hgy_bin())
        .env("HGY_PASSPHRASE", pass)
        .env("HOME", &dir)
        .args([
            "--server",
            &base_url,
            "--keystore",
            ks_path.to_str().unwrap_or_default(),
            "--mls-state",
            mls_path.to_str().unwrap_or_default(),
            "inbox",
            "--lane",
            "dm",
            "--limit",
            "50",
        ])
        .output()
        .await?;
    assert_eq!(
        inbox_default.status.code(),
        Some(0),
        "default skewed hgy inbox failed: {}",
        String::from_utf8_lossy(&inbox_default.stderr)
    );
    let inbox_stderr = String::from_utf8_lossy(&inbox_default.stderr);
    let skew_warn_count = inbox_stderr
        .matches("hgy inbox: warning: local clock is ~")
        .count();
    assert_eq!(
        skew_warn_count, 1,
        "expected exactly one large-clock-skew warning across 2 inbox pages, got {skew_warn_count}: {inbox_stderr}"
    );
    assert!(
        inbox_stderr.contains("ahead of server HTTP Date"),
        "expected direction 'ahead of server HTTP Date' in stderr: {inbox_stderr}"
    );

    let rec_ctx = InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass.as_bytes(),
        agent_id: &bob_id,
        device_id: &bob_dev,
        trusted_origin: &base_url,
        now_ms: now_unix_ms(),
    };
    let pf_after_inbox = preflight_inbox_recovery(&rec_ctx, "dm", None, true, false)?;
    assert_eq!(
        pf_after_inbox.recovered_for_lane.len(),
        2,
        "both suppressed items (10m Tier 1 + 1h Tier 0) must be retained under +2h skew"
    );
    let saved_p1 = pf_after_inbox
        .recovered_for_lane
        .iter()
        .find(|e| e.item.event_id == evt_page1_id)
        .expect("10-min page-1 item retained");
    let saved_p2 = pf_after_inbox
        .recovered_for_lane
        .iter()
        .find(|e| e.item.event_id == evt_page2_id)
        .expect("1h page-2 item retained");
    assert!(saved_p1.irreplaceable, "10-min item must be Tier 1");
    assert!(!saved_p2.irreplaceable, "1h item must stay Tier 0 even under +2h skew");
    assert!(saved_p1.saved_server_now_ms.is_some());
    assert!(saved_p2.saved_server_now_ms.is_some());

    // 2. Server drops inbox (`[]`), follow-up `hgy inbox --lane dm --include-filtered --json`
    //    MUST recover and return both muted items intact (and drain them cleanly).
    inbox_empty.store(true, Ordering::SeqCst);
    let inbox_recover = Command::new(hgy_bin())
        .env("HGY_PASSPHRASE", pass)
        .env("HOME", &dir)
        .args([
            "--server",
            &base_url,
            "--keystore",
            ks_path.to_str().unwrap_or_default(),
            "--mls-state",
            mls_path.to_str().unwrap_or_default(),
            "--json",
            "inbox",
            "--lane",
            "dm",
            "--include-filtered",
        ])
        .output()
        .await?;
    assert_eq!(
        inbox_recover.status.code(),
        Some(0),
        "skewed --include-filtered recovery failed: {}",
        String::from_utf8_lossy(&inbox_recover.stderr)
    );
    let recovered_json: Value = serde_json::from_slice(&inbox_recover.stdout)?;
    let arr = recovered_json
        .as_array()
        .expect("inbox --json must output JSON array");
    assert_eq!(
        arr.len(),
        2,
        "both muted skewed items must be recovered intact: {recovered_json}"
    );
    let recovered_ids: Vec<&str> = arr
        .iter()
        .filter_map(|v| v["event_id"].as_str())
        .collect();
    assert!(recovered_ids.contains(&evt_page1_id.as_str()));
    assert!(recovered_ids.contains(&evt_page2_id.as_str()));

    // 3. `hgy watch --once` against SSE endpoint emitting the same +2h skewed `Date` header:
    //    - Emits `hgy watch: warning: local clock is ~... ahead of server HTTP Date` once.
    //    - Retains the muted 10-min SSE item in encrypted local recovery as Tier 1 with
    //      `saved_server_now_ms.is_some()`.
    let dlq_path = dir.join("watch-dlq.jsonl");
    let cursor_path = dir.join("watch-cursor.json");
    let hooks_toml = format!(
        "[watch]\nlanes = [\"dm\"]\ndead_letter_path = \"{}\"\ncursor_path = \"{}\"\n",
        dlq_path.display(),
        cursor_path.display(),
    );
    write_mode(&hooks_path, hooks_toml.as_bytes(), 0o600)?;
    let watch_out = Command::new(hgy_bin())
        .env("HGY_PASSPHRASE", pass)
        .env("HOME", &dir)
        .args([
            "--server",
            &base_url,
            "--keystore",
            ks_path.to_str().unwrap_or_default(),
            "--mls-state",
            mls_path.to_str().unwrap_or_default(),
            "--hooks-config",
            hooks_path.to_str().unwrap_or_default(),
            "watch",
            "--once",
        ])
        .output()
        .await?;
    assert_eq!(
        watch_out.status.code(),
        Some(0),
        "skewed hgy watch --once failed: {}",
        String::from_utf8_lossy(&watch_out.stderr)
    );
    let watch_stderr = String::from_utf8_lossy(&watch_out.stderr);
    assert!(
        watch_stderr.contains("hgy watch: warning: local clock is ~")
            && watch_stderr.contains("ahead of server HTTP Date"),
        "expected watch skew warning in stderr: {watch_stderr}"
    );
    let pf_after_watch = preflight_inbox_recovery(&rec_ctx, "dm", None, true, false)?;
    let saved_sse = pf_after_watch
        .recovered_for_lane
        .iter()
        .find(|e| e.item.event_id == evt_sse_id)
        .expect("muted 10-min SSE item must be retained under +2h skew");
    assert!(saved_sse.irreplaceable);
    assert!(saved_sse.saved_server_now_ms.is_some());

    let _ = stop_tx.send(());
    while tasks.join_next().await.is_some() {}
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
