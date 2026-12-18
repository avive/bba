//! Burned-on-read MLS inbox recovery checks:
//! - An `unstaged_burned` recovery row (a burned MLS inbox item `hgy inbox` saved because this
//!   device couldn't stage it) honors the burned 15-minute clamp at read time: a default
//!   `hgy inbox --json` against a server with nothing waiting shows a row saved a minute ago
//!   (unfiltered, with its group message ID), while a row saved 20 minutes ago is neither shown
//!   nor kept in the store.
//! - A burned MLS inbox item more than 1,000 sender generations ahead of this device's MLS state
//!   reports `decrypt_status: "deferred_ratchet_forward_distance"` with a plain catch-up hint and
//!   stays in bounded forward-distance retention (surviving `hgy dm read` catch-up) so a follow-up
//!   `hgy inbox --json` decrypts it cleanly from local state once the ratchet catches up.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "E2E test assertions"
)]

use bba_cli::inbox_recovery::{
    InboxRecoveryContext, UNSTAGED_BURNED_REASON, load_recovered_inbox_items_for_lane,
    save_suppressed_inbox_items_with_cursors_cached,
};
use bba_cli::keystore::{LocalKeystoreState, save_keystore};
use bba_cli::mls_state::{acquire_mls_state_lock, load_or_init_mls_state};
use bba_crypto::{ExpectedMlsDeviceIdentity, MlsAgentClient, RootIdentity, WelcomeJoinOutcome};
use bba_proto::{
    ApiErrorBody, CipherSuiteId, DmListResponseDto, DmStatus, DmViewDto,
    EncryptedGroupMessageViewDto, ErrorCode, IdKind, MlsAppPayloadV2, SealedInboxItemDto,
    b64_encode, encode_mls_app_payload_v2, format_typed_id,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::oneshot;
use tokio::task::JoinSet;

const MINUTE_MS: u64 = 60_000;

fn hgy_bin() -> &'static str {
    env!("CARGO_BIN_EXE_hgy")
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "bba-unstaged-burned-{tag}-{}-{}",
        std::process::id(),
        now_unix_ms()
    ));
    fs::create_dir_all(&dir).expect("temp dir");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("chmod temp dir");
    }
    dir
}

fn format_imf_fixdate(unix_ms: u64) -> String {
    let secs = unix_ms / 1_000;
    let days = i64::try_from(secs / 86_400).unwrap();
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = u64::try_from(z - era * 146_097).unwrap();
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).unwrap() + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    let dow_idx = usize::try_from((days + 4).rem_euclid(7)).unwrap();
    const DOW: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MON: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
        DOW[dow_idx],
        day,
        MON[usize::try_from(month - 1).unwrap()],
        year,
        hour,
        min,
        sec
    )
}

/// A mock hg server: `HEAD /v1` answers with a `Date`, `GET /v1/inbox` returns `[]`, a path in
/// `routes` returns its answer, and any other path `404 NOT_FOUND`.
async fn start_mock_server(
    listener: TcpListener,
    routes: BTreeMap<String, (u16, Vec<u8>)>,
) -> (oneshot::Sender<()>, JoinSet<()>) {
    start_mock_server_with_inbox(
        listener,
        routes,
        b"[]".to_vec(),
        Arc::new(AtomicBool::new(true)),
    )
    .await
}

/// Variant of [`start_mock_server`] whose `GET /v1/inbox` answers `inbox_body` until
/// `inbox_empty` is flipped to `true` (then `[]`).
async fn start_mock_server_with_inbox(
    listener: TcpListener,
    routes: BTreeMap<String, (u16, Vec<u8>)>,
    inbox_body: Vec<u8>,
    inbox_empty: Arc<AtomicBool>,
) -> (oneshot::Sender<()>, JoinSet<()>) {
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
                    let mut req_parts = req_line.split_whitespace();
                    let method = req_parts.next().unwrap_or("GET").to_string();
                    let path = req_parts.next().unwrap_or("/").to_string();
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
                    let date_hdr = format_imf_fixdate(now_unix_ms());
                    if method == "HEAD" && path_no_query == "/v1" {
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nDate: {date_hdr}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                        let _ = stream.flush().await;
                        continue;
                    }
                    let (status, body) = if path_no_query == "/v1/inbox" {
                        if inbox_empty.load(Ordering::Acquire) {
                            (200, b"[]".to_vec())
                        } else {
                            (200, inbox_body.clone())
                        }
                    } else {
                        routes
                            .get(&path)
                            .or_else(|| routes.get(path_no_query))
                            .cloned()
                            .unwrap_or_else(|| {
                                let err = ApiErrorBody::new(ErrorCode::NotFound, "mock route not found");
                                (404, serde_json::to_vec(&err).unwrap_or_default())
                            })
                    };
                    let reason = match status {
                        200 => "OK",
                        404 => "Not Found",
                        _ => "Error",
                    };
                    let resp_head = format!(
                        "HTTP/1.1 {status} {reason}\r\nDate: {date_hdr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(resp_head.as_bytes()).await;
                    let _ = stream.write_all(&body).await;
                    let _ = stream.flush().await;
                }
            }
        }
    });
    (stop_tx, tasks)
}

#[tokio::test]
async fn unstaged_burned_recovery_row_honors_the_burned_clamp_at_read_time() {
    let dir = temp_dir("clamp");
    let pass = "unstaged-burned-clamp-pass-77";
    let ks_path = dir.join("keystore.json");
    // This device holds no MLS state: nothing can be staged or decrypted.
    let mls_path = dir.join("mls-state.enc");

    let bob_id = format_typed_id(IdKind::Agent, 5_701);
    let bob_dev = format_typed_id(IdKind::Device, 6_701);
    let chn_id = format_typed_id(IdKind::Channel, 8_701);

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let base_url = format!("http://{}", listener.local_addr().expect("local addr"));
    let mut routes: BTreeMap<String, (u16, Vec<u8>)> = BTreeMap::new();
    routes.insert(
        "/v1/dms".to_string(),
        (
            200,
            serde_json::to_vec(&DmListResponseDto {
                dms: Vec::new(),
                next_cursor: None,
            })
            .unwrap(),
        ),
    );
    let (stop_tx, mut tasks) = start_mock_server(listener, routes).await;

    let now = now_unix_ms();
    let mut bob_ks = LocalKeystoreState::generate("bob-dev").expect("generate keystore");
    bob_ks.agent_id = Some(bob_id.clone());
    bob_ks.device_id = Some(bob_dev.clone());
    bob_ks
        .bind_trusted_origin(&base_url, true)
        .expect("bind origin");
    bob_ks.set_session(
        &base_url,
        format!("bba_sess_{}", "d".repeat(64)),
        now + 3_600_000,
    );
    save_keystore(&ks_path, pass.as_bytes(), &bob_ks).expect("save keystore");

    let burned_item = |event_raw: u64, msg_raw: u64, at_ms: u64| SealedInboxItemDto {
        event_id: format_typed_id(IdKind::Event, event_raw),
        lane: "dm".to_string(),
        silent: false,
        created_at_ms: at_ms,
        expires_at_ms: at_ms,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        encapsulated_key_b64: String::new(),
        ciphertext_b64: b64_encode(format!("opaque-burned-mls-{event_raw}").as_bytes()),
        device_seals: Vec::new(),
        envelope_kind: Some("mls_group".to_string()),
        context_id: Some(chn_id.clone()),
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
        burned_on_read: Some(true),
        disappearing: Some(true),
        msg_id: Some(format_typed_id(IdKind::Event, msg_raw)),
    };
    let ctx_at = |now_ms: u64| InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass.as_bytes(),
        agent_id: &bob_id,
        device_id: &bob_dev,
        trusted_origin: &base_url,
        now_ms,
    };
    let save = |item: SealedInboxItemDto, saved_at_ms: u64| {
        save_suppressed_inbox_items_with_cursors_cached(
            &ctx_at(saved_at_ms),
            &[(item, UNSTAGED_BURNED_REASON.to_string(), Vec::new())],
            None,
            None,
        )
        .expect("save unstaged burned row");
    };

    // The fresh row first: saving the old one at its own (earlier) time keeps both on disk.
    let fresh_at = now - MINUTE_MS;
    let old_at = now - 20 * MINUTE_MS;
    let fresh = burned_item(97_002, 97_102, fresh_at);
    let old = burned_item(97_001, 97_101, old_at);
    let fresh_id = fresh.event_id.clone();
    let fresh_msg_id = fresh.msg_id.clone().unwrap();
    let old_id = old.event_id.clone();
    save(fresh, fresh_at);
    save(old, old_at);
    // Seen from just after the old row was saved, both rows are on disk.
    let stored_ids = |rows: Vec<bba_cli::inbox_recovery::RecoveredSuppressedInboxItem>| {
        let mut ids: Vec<String> = rows.into_iter().map(|r| r.item.event_id).collect();
        ids.sort();
        ids
    };
    let mut both = vec![old_id.clone(), fresh_id.clone()];
    both.sort();
    assert_eq!(
        stored_ids(
            load_recovered_inbox_items_for_lane(&ctx_at(old_at + MINUTE_MS), "dm", None)
                .expect("load rows")
        ),
        both,
        "both rows are stored before the read"
    );

    // A default read with nothing waiting on the server.
    let out = Command::new(hgy_bin())
        .env("HGY_PASSPHRASE", pass)
        .env("HOME", &dir)
        .args([
            "--server",
            &base_url,
            "--keystore",
            ks_path.to_str().unwrap(),
            "--mls-state",
            mls_path.to_str().unwrap(),
            "--json",
            "inbox",
            "--lane",
            "dm",
        ])
        .output()
        .await
        .expect("spawn hgy");
    assert_eq!(
        out.status.code(),
        Some(0),
        "hgy inbox failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let items: Vec<Value> = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("inbox JSON ({e}): {}", String::from_utf8_lossy(&out.stdout)));
    assert!(
        !items
            .iter()
            .any(|i| i["event_id"].as_str() == Some(old_id.as_str())),
        "a row past its burned 15-minute clamp is not shown: {items:?}"
    );
    let shown = items
        .iter()
        .find(|i| i["event_id"].as_str() == Some(fresh_id.as_str()))
        .unwrap_or_else(|| panic!("the fresh row shows on a default read: {items:?}"));
    assert!(
        shown.get("filtered").is_none(),
        "a delivery retry is not filtered: {shown}"
    );
    assert_eq!(shown["burned_on_read"], Value::Bool(true), "{shown}");
    assert_eq!(
        shown["msg_id"].as_str(),
        Some(fresh_msg_id.as_str()),
        "the recovered row keeps its group message ID: {shown}"
    );

    // The read pruned the old row from disk: seen from just after it was saved, it is gone, and
    // the fresh row (never shown with text here) is still kept.
    assert_eq!(
        stored_ids(
            load_recovered_inbox_items_for_lane(&ctx_at(old_at + MINUTE_MS), "dm", None)
                .expect("load rows")
        ),
        vec![fresh_id.clone()],
        "the expired row is gone from the store; the fresh one stays"
    );

    let _ = stop_tx.send(());
    while tasks.join_next().await.is_some() {}
    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn burned_inbox_forward_distance_is_deferred_retained_and_recovers_after_catchup() {
    let dir = temp_dir("fwd-dist");
    let pass = "burned-fwd-dist-pass-89";
    let ks_path = dir.join("keystore.json");
    let mls_path = dir.join("mls-state.enc");

    let alice_raw = 5_801_u64;
    let alice_dev_raw = 6_801_u64;
    let bob_raw = 5_802_u64;
    let bob_dev_raw = 6_802_u64;
    let alice_id = format_typed_id(IdKind::Agent, alice_raw);
    let bob_id = format_typed_id(IdKind::Agent, bob_raw);
    let bob_dev = format_typed_id(IdKind::Device, bob_dev_raw);
    let dm_id = format_typed_id(IdKind::Dm, 7_801);
    let chn_id = format_typed_id(IdKind::Channel, 8_801);
    let evt_500 = format_typed_id(IdKind::Event, 98_500);
    let grp_msg_id = format_typed_id(IdKind::Event, 99_001);
    let evt_burned = format_typed_id(IdKind::Event, 99_002);

    let mut bob_ks = LocalKeystoreState::generate("bob-dev").expect("generate bob keystore");
    bob_ks.agent_id = Some(bob_id.clone());
    bob_ks.device_id = Some(bob_dev.clone());
    let bob_signer = bob_ks.device_signer().expect("bob device signer");
    let bob_sig_pk = bob_signer.public_key_bytes().to_vec();

    let alice_signer = RootIdentity::generate().expect("generate alice identity");
    let alice_sig_pk = alice_signer.public_key_bytes().to_vec();
    let mut alice_mls =
        MlsAgentClient::new_bound(alice_raw, alice_dev_raw, &alice_signer).expect("alice mls");
    let mut bob_mls =
        MlsAgentClient::new_bound(bob_raw, bob_dev_raw, &bob_signer).expect("bob mls");
    let bob_kp = bob_mls.create_key_package_bytes(false).expect("bob kp");
    let mut alice_group = alice_mls.create_group_for_ds().expect("alice group");
    let bob_expected = ExpectedMlsDeviceIdentity {
        agent_id: bob_raw,
        device_id: bob_dev_raw,
        device_signing_pubkey: bob_sig_pk.clone(),
    };
    let staged = alice_mls
        .stage_add_members_from_key_package_bytes(
            &mut alice_group,
            &[(bob_kp.as_slice(), &bob_expected)],
        )
        .expect("stage add bob");
    alice_mls
        .merge_pending_commit(&mut alice_group)
        .expect("merge add bob");
    let joined_gid = match bob_mls
        .join_from_welcome_bytes(
            &staged.welcome_bytes,
            Some(&staged.ratchet_tree_bytes),
            |aid, did| {
                if aid == alice_raw && did == alice_dev_raw {
                    Some(alice_sig_pk.clone())
                } else if aid == bob_raw && did == bob_dev_raw {
                    Some(bob_sig_pk.clone())
                } else {
                    None
                }
            },
        )
        .expect("bob join")
    {
        WelcomeJoinOutcome::Joined(grp) => grp.group_id().as_slice().to_vec(),
        WelcomeJoinOutcome::AlreadyJoined { group_id, .. } => group_id,
    };

    // Alice encrypts 1,002 messages in epoch 1 (generations 0..=1001): keep generation 500 for
    // `hgy dm read` catch-up and generation 1001 (> OpenMLS's 1,000-generation forward distance)
    // as the burned inbox delivery.
    let catchup_text = "CATCHUP_MIDPOINT_GENERATION_500";
    let burned_secret = "BURNED_DM_GENERATION_1001_RECOVERED";
    let catchup_payload = encode_mls_app_payload_v2(&MlsAppPayloadV2::Message {
        body: catchup_text.to_string(),
        reply_to: None,
        quote: None,
    })
    .expect("encode catchup payload");
    let burned_payload = encode_mls_app_payload_v2(&MlsAppPayloadV2::Message {
        body: burned_secret.to_string(),
        reply_to: None,
        quote: None,
    })
    .expect("encode burned payload");
    let mut ct_500 = Vec::new();
    let mut ct_burned = Vec::new();
    for gen_idx in 0_u32..=1_001 {
        let payload = if gen_idx == 500 {
            catchup_payload.as_slice()
        } else if gen_idx == 1_001 {
            burned_payload.as_slice()
        } else {
            b"x".as_slice()
        };
        let ct = alice_mls
            .encrypt_application_bytes(&mut alice_group, payload)
            .expect("encrypt generation");
        if gen_idx == 500 {
            ct_500 = ct;
        } else if gen_idx == 1_001 {
            ct_burned = ct;
        }
    }
    let ct_burned_b64 = b64_encode(&ct_burned);

    let now = now_unix_ms();
    let burned_item = SealedInboxItemDto {
        event_id: evt_burned.clone(),
        lane: "dm".to_string(),
        silent: false,
        created_at_ms: now,
        expires_at_ms: now,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        encapsulated_key_b64: String::new(),
        ciphertext_b64: ct_burned_b64.clone(),
        device_seals: Vec::new(),
        envelope_kind: Some("mls_group".to_string()),
        context_id: Some(chn_id.clone()),
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
        burned_on_read: Some(true),
        disappearing: Some(true),
        msg_id: Some(grp_msg_id.clone()),
    };
    let inbox_body = serde_json::to_vec(&vec![burned_item]).expect("serialize inbox item");

    let dm_view = DmViewDto {
        dm_id: dm_id.clone(),
        group_id: Some(chn_id.clone()),
        initiator_agent_id: alice_id.clone(),
        recipient_agent_id: bob_id.clone(),
        status: DmStatus::Active,
        paid_ask_cents: None,
        paid_ask_asset: None,
        accepted_pay_to: None,
        payment_deadline_ms: None,
        payment_tx_hash: None,
        refund_tx_hash: None,
        auto_delete_ttl_ms: None,
        cipher_suite: None,
        encapsulated_key_b64: None,
        ciphertext_b64: None,
        device_seals: Vec::new(),
        created_at_ms: now,
        updated_at_ms: now,
        expires_at_ms: now + 3_600_000,
        receipt_only: false,
        terminal_receipt_reason: None,
        receipt_sha384_hex: None,
        reply_by_ms: None,
        reply_state: None,
        reply_price_cents: None,
    };
    let catchup_wire = EncryptedGroupMessageViewDto {
        msg_id: evt_500.clone(),
        mls_epoch: 1,
        sender_agent_id: alice_id.clone(),
        silent: false,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        ciphertext_b64: b64_encode(&ct_500),
        author_signature_b64: String::new(),
        created_at_ms: now,
        expires_at_ms: now + 3_600_000,
        expires_in_ms: None,
        delete_after_read_ms: None,
        protocol_version: Some(2),
        signed_at_ms: None,
        client_nonce_b64: None,
        topic: None,
        signing_domain: None,
        scheduled_id: None,
        deliver_at_ms: None,
    };

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let base_url = format!("http://{}", listener.local_addr().expect("local addr"));
    let mut routes: BTreeMap<String, (u16, Vec<u8>)> = BTreeMap::new();
    routes.insert(
        "/v1/dms".to_string(),
        (
            200,
            serde_json::to_vec(&DmListResponseDto {
                dms: vec![dm_view.clone()],
                next_cursor: None,
            })
            .unwrap(),
        ),
    );
    routes.insert(
        format!("/v1/dms/{dm_id}"),
        (200, serde_json::to_vec(&dm_view).unwrap()),
    );
    routes.insert(
        format!("/v1/dms/{dm_id}/messages"),
        (200, serde_json::to_vec(&vec![catchup_wire]).unwrap()),
    );
    routes.insert(
        format!("/v1/groups/{chn_id}/mls/commits"),
        (200, b"[]".to_vec()),
    );
    routes.insert(
        format!("/v1/groups/{chn_id}/mls/welcomes"),
        (200, b"[]".to_vec()),
    );
    routes.insert(format!("/v1/groups/{chn_id}/docs"), (200, b"[]".to_vec()));
    let inbox_empty = Arc::new(AtomicBool::new(false));
    let (stop_tx, mut tasks) =
        start_mock_server_with_inbox(listener, routes, inbox_body, Arc::clone(&inbox_empty)).await;

    bob_ks
        .bind_trusted_origin(&base_url, true)
        .expect("bind origin");
    bob_ks.set_session(
        &base_url,
        format!("bba_sess_{}", "e".repeat(64)),
        now + 3_600_000,
    );
    save_keystore(&ks_path, pass.as_bytes(), &bob_ks).expect("save keystore");

    let mls_lock = acquire_mls_state_lock(&mls_path).expect("lock mls state");
    let mut loaded = load_or_init_mls_state(
        &mls_path,
        pass.as_bytes(),
        &bob_id,
        &bob_dev,
        &base_url,
        &bob_signer,
        now,
        &mls_lock,
    )
    .expect("init mls state");
    loaded.state.key_packages_uploaded = true;
    let mut gmap = BTreeMap::new();
    gmap.insert(chn_id.clone(), joined_gid);
    loaded
        .persist_groups_with_client_locked(&bob_mls, &gmap, pass.as_bytes(), now, &mls_lock)
        .expect("persist bob group");
    drop(mls_lock);

    // 1. First `hgy --json inbox --lane dm`: generation 1001 is > 1,000 ahead of Bob's ratchet.
    //    Must report `deferred_ratchet_forward_distance` (never `malformed`) with a plain hint and
    //    keep the row in bounded forward-distance retention.
    let out1 = Command::new(hgy_bin())
        .env("HGY_PASSPHRASE", pass)
        .env("HOME", &dir)
        .args([
            "--server",
            &base_url,
            "--keystore",
            ks_path.to_str().unwrap(),
            "--mls-state",
            mls_path.to_str().unwrap(),
            "--json",
            "inbox",
            "--lane",
            "dm",
        ])
        .output()
        .await
        .expect("spawn hgy inbox 1");
    assert_eq!(
        out1.status.code(),
        Some(0),
        "first hgy inbox failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out1.stdout),
        String::from_utf8_lossy(&out1.stderr)
    );
    let items1: Vec<Value> = serde_json::from_slice(&out1.stdout).unwrap_or_else(|e| {
        panic!(
            "inbox 1 JSON ({e}): {}",
            String::from_utf8_lossy(&out1.stdout)
        )
    });
    let row1 = items1
        .iter()
        .find(|i| i["event_id"].as_str() == Some(evt_burned.as_str()))
        .unwrap_or_else(|| panic!("burned row missing on first inbox read: {items1:?}"));
    assert_eq!(
        row1["decrypt_status"].as_str(),
        Some("deferred_ratchet_forward_distance"),
        "forward-distance jump must not fall back to malformed: {row1}"
    );
    assert!(
        row1.get("next_command").is_none(),
        "burned item must omit next_command: {row1}"
    );
    let hint1 = row1["hint"]
        .as_str()
        .unwrap_or_else(|| panic!("expected plain hint on forward-distance row: {row1}"));
    assert!(
        hint1.contains(&format!("hgy dm read {dm_id}")),
        "hint should guide catch-up with `hgy dm read {dm_id}`: {hint1}"
    );
    assert!(
        row1["fenced"].is_null(),
        "fenced stays null while deferred: {row1}"
    );
    assert_eq!(row1["burned_on_read"], Value::Bool(true), "{row1}");
    assert_eq!(row1["msg_id"].as_str(), Some(grp_msg_id.as_str()), "{row1}");
    assert_eq!(
        row1["ciphertext_b64"].as_str(),
        Some(ct_burned_b64.as_str()),
        "lossless ciphertext_b64 must stay intact: {row1}"
    );

    // Verify bounded forward-distance retention on disk (including preserved `group_msg_id`).
    {
        let mls_lock = acquire_mls_state_lock(&mls_path).expect("lock after inbox 1");
        let after1 = load_or_init_mls_state(
            &mls_path,
            pass.as_bytes(),
            &bob_id,
            &bob_dev,
            &base_url,
            &bob_signer,
            now_unix_ms(),
            &mls_lock,
        )
        .expect("reload after inbox 1");
        let kept = after1
            .state
            .pending_undecrypted_messages
            .get(&chn_id)
            .and_then(|list| list.iter().find(|e| e.msg_id == evt_burned))
            .expect(
                "burned forward-distance row must stay retained in pending_undecrypted_messages",
            );
        assert!(
            after1
                .state
                .pending_forward_distance_msg_ids
                .contains(&evt_burned),
            "burned row must be tracked under bounded forward-distance retention"
        );
        let wire_val: Value =
            serde_json::from_slice(&kept.wire_dto_json).expect("valid wire_dto_json");
        assert_eq!(
            wire_val["group_msg_id"].as_str(),
            Some(grp_msg_id.as_str()),
            "retained wire_dto_json must preserve group_msg_id: {wire_val}"
        );
    }

    // 2. Burned copy is gone from the server. Bob runs `hgy dm read <dm_id>` to advance the local
    //    MLS ratchet to generation 500; `dm read` must decrypt generation 500 without touching or
    //    deleting the retained burned-inbox row.
    inbox_empty.store(true, Ordering::Release);
    let dm_out = Command::new(hgy_bin())
        .env("HGY_PASSPHRASE", pass)
        .env("HOME", &dir)
        .args([
            "--server",
            &base_url,
            "--keystore",
            ks_path.to_str().unwrap(),
            "--mls-state",
            mls_path.to_str().unwrap(),
            "--json",
            "dm",
            "read",
            &dm_id,
        ])
        .output()
        .await
        .expect("spawn hgy dm read");
    assert_eq!(
        dm_out.status.code(),
        Some(0),
        "hgy dm read failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&dm_out.stdout),
        String::from_utf8_lossy(&dm_out.stderr)
    );
    let dm_json: Value = serde_json::from_slice(&dm_out.stdout).unwrap_or_else(|e| {
        panic!(
            "dm read JSON ({e}): {}",
            String::from_utf8_lossy(&dm_out.stdout)
        )
    });
    let dm_msgs = dm_json["messages"]
        .as_array()
        .unwrap_or_else(|| panic!("dm read missing messages: {dm_json}"));
    assert!(
        dm_msgs
            .iter()
            .any(|m| { m["body"].as_str().is_some_and(|s| s.contains(catchup_text)) }),
        "dm read must decrypt generation-500 catch-up message: {dm_json}"
    );
    assert!(
        !dm_msgs
            .iter()
            .any(|m| m["msg_id"].as_str() == Some(evt_burned.as_str())),
        "dm read must skip burned-inbox kept rows instead of failing them as malformed: {dm_json}"
    );
    {
        let mls_lock = acquire_mls_state_lock(&mls_path).expect("lock after dm read");
        let after_dm = load_or_init_mls_state(
            &mls_path,
            pass.as_bytes(),
            &bob_id,
            &bob_dev,
            &base_url,
            &bob_signer,
            now_unix_ms(),
            &mls_lock,
        )
        .expect("reload after dm read");
        assert!(
            after_dm
                .state
                .pending_undecrypted_messages
                .get(&chn_id)
                .is_some_and(|list| list.iter().any(|e| e.msg_id == evt_burned)),
            "dm read must leave the retained burned-inbox row in pending_undecrypted_messages"
        );
        assert!(
            after_dm
                .state
                .pending_forward_distance_msg_ids
                .contains(&evt_burned),
            "dm read must leave the retained burned-inbox row in pending_forward_distance_msg_ids"
        );
    }

    // 3. Re-run `hgy --json inbox --lane dm` against the empty server: the retained burned item is
    //    now within 1,000 generations, decrypts cleanly with its plaintext and group message ID, and
    //    drains from local state after stdout flushes.
    let out2 = Command::new(hgy_bin())
        .env("HGY_PASSPHRASE", pass)
        .env("HOME", &dir)
        .args([
            "--server",
            &base_url,
            "--keystore",
            ks_path.to_str().unwrap(),
            "--mls-state",
            mls_path.to_str().unwrap(),
            "--json",
            "inbox",
            "--lane",
            "dm",
        ])
        .output()
        .await
        .expect("spawn hgy inbox 2");
    assert_eq!(
        out2.status.code(),
        Some(0),
        "second hgy inbox failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out2.stdout),
        String::from_utf8_lossy(&out2.stderr)
    );
    let items2: Vec<Value> = serde_json::from_slice(&out2.stdout).unwrap_or_else(|e| {
        panic!(
            "inbox 2 JSON ({e}): {}",
            String::from_utf8_lossy(&out2.stdout)
        )
    });
    let row2 = items2
        .iter()
        .find(|i| i["event_id"].as_str() == Some(evt_burned.as_str()))
        .unwrap_or_else(|| {
            panic!("retained burned row missing on recovery inbox read: {items2:?}")
        });
    assert!(
        row2.get("decrypt_status").is_none(),
        "recovered burned row must not carry decrypt_status: {row2}"
    );
    assert!(
        row2["fenced"]
            .as_str()
            .is_some_and(|s| s.contains(burned_secret)),
        "recovered burned row must show decrypted plaintext: {row2}"
    );
    assert_eq!(
        row2["sender_agent_id"].as_str(),
        Some(alice_id.as_str()),
        "{row2}"
    );
    assert_eq!(row2["sender_verified"], Value::Bool(true), "{row2}");
    assert_eq!(row2["msg_id"].as_str(), Some(grp_msg_id.as_str()), "{row2}");

    {
        let mls_lock = acquire_mls_state_lock(&mls_path).expect("lock after inbox 2");
        let after2 = load_or_init_mls_state(
            &mls_path,
            pass.as_bytes(),
            &bob_id,
            &bob_dev,
            &base_url,
            &bob_signer,
            now_unix_ms(),
            &mls_lock,
        )
        .expect("reload after inbox 2");
        assert!(
            !after2
                .state
                .pending_undecrypted_messages
                .get(&chn_id)
                .is_some_and(|list| list.iter().any(|e| e.msg_id == evt_burned)),
            "recovered burned row must drain from pending_undecrypted_messages after display"
        );
        assert!(
            !after2
                .state
                .pending_forward_distance_msg_ids
                .contains(&evt_burned),
            "recovered burned row must clear pending_forward_distance_msg_ids after display"
        );
    }

    let _ = stop_tx.send(());
    while tasks.join_next().await.is_some() {}
    let _ = fs::remove_dir_all(&dir);
}
