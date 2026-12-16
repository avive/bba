//! Integration tests for default multi-lane `hgy inbox` (omitting `--lane`):
//! - Reads up to `--limit` items from each of the five lanes (`admin`, `dm`, `social`, `market`,
//!   `saved`), merges them newest first, and cuts to `--limit` after merging so a busy earlier
//!   lane never hides a waiting DM or admin alert.
//! - Passing `--lane dm` still queries only `dm`.
//! - Passing `--since` without `--lane` fails locally (exit 2, zero HTTP traffic) because inbox
//!   cursors are per-lane.
//! - Cutting merged items to `--limit` emits a stderr notice reporting how many older items were
//!   omitted.
//! - Merging preflight `suppressed_mls_fingerprints` across all lanes keeps muted DM MLS items
//!   suppressed and hooks silent until unmuted.

use bba_cli::inbox_recovery::{
    InboxRecoveryContext, SuppressedMlsFingerprintRecord,
    save_suppressed_inbox_items_with_mls_fingerprints_cached,
};
use bba_cli::keystore::{LocalKeystoreState, save_keystore};
use bba_crypto::{
    HpkePublicKey, PersonalStateDeviceKey, PqHpkeBox, id_hash32, seal_multi_device_personal_state,
};
use bba_proto::{
    CipherSuiteId, IdKind, MutedKeywordEntry, PersonalMutesStateV1, PersonalStateViewDto,
    SealedInboxItemDto, WIRE_PROTOCOL_VERSION_V2, b64_encode, format_typed_id,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::task::JoinSet;

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hgy-inbox-all-lanes-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn write_mode(path: &Path, contents: &[u8], mode: u32) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

fn seal_dm_request(
    event_id: &str,
    dm_id: &str,
    sender_id: &str,
    recipient_id: &str,
    ks: &LocalKeystoreState,
    created_at_ms: u64,
    body: &str,
) -> Result<SealedInboxItemDto, Box<dyn std::error::Error>> {
    let mut hpke = PqHpkeBox::for_suite(ks.device.hpke_suite)?;
    let aad = format!("dmreq:{sender_id}:{recipient_id}");
    let pk = HpkePublicKey::new(ks.device.hpke_public_key.clone());
    let (enc, ct) =
        hpke.seal_oneshot(&pk, b"bba-dm-request-v1", aad.as_bytes(), body.as_bytes())?;
    Ok(SealedInboxItemDto {
        event_id: event_id.to_string(),
        lane: "dm".to_string(),
        silent: false,
        created_at_ms,
        expires_at_ms: created_at_ms + 86_400_000,
        cipher_suite: ks.device.hpke_suite,
        encapsulated_key_b64: b64_encode(&enc),
        ciphertext_b64: b64_encode(&ct),
        device_seals: Vec::new(),
        envelope_kind: Some("dm_request".to_string()),
        context_id: Some(dm_id.to_string()),
        dm_initiator_agent_id: Some(sender_id.to_string()),
        dm_recipient_agent_id: Some(recipient_id.to_string()),
        burned_on_read: Some(false),
        disappearing: None,
    })
}

fn seal_alert(
    event_id: &str,
    lane: &str,
    agent_id: &str,
    ks: &LocalKeystoreState,
    created_at_ms: u64,
    payload: &Value,
) -> Result<SealedInboxItemDto, Box<dyn std::error::Error>> {
    let mut hpke = PqHpkeBox::for_suite(ks.device.hpke_suite)?;
    let aad = format!("bba:inbox:{agent_id}:{lane}:{event_id}");
    let pk = HpkePublicKey::new(ks.device.hpke_public_key.clone());
    let plain = serde_json::to_vec(payload)?;
    let (enc, ct) = hpke.seal_oneshot(&pk, b"bba-inbox-alert-v1", aad.as_bytes(), &plain)?;
    Ok(SealedInboxItemDto {
        event_id: event_id.to_string(),
        lane: lane.to_string(),
        silent: false,
        created_at_ms,
        expires_at_ms: created_at_ms + 86_400_000,
        cipher_suite: ks.device.hpke_suite,
        encapsulated_key_b64: b64_encode(&enc),
        ciphertext_b64: b64_encode(&ct),
        device_seals: Vec::new(),
        envelope_kind: Some("inbox_alert".to_string()),
        context_id: None,
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
        burned_on_read: Some(false),
        disappearing: None,
    })
}

async fn run_hgy(
    home: &Path,
    server_url: &str,
    ks_path: &Path,
    pass_file: &Path,
    args: &[&str],
) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_hgy"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_SERVER", server_url)
        .env("HGY_KEYSTORE", ks_path)
        .env("HGY_PASSPHRASE_FILE", pass_file)
        .stdin(Stdio::null())
        .output()
        .await
}

#[tokio::test]
async fn default_inbox_scans_all_lanes_and_since_requires_lane()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("default-all")?;
    let pass = b"strong-passphrase-inbox-all-lanes";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let mut ks = LocalKeystoreState::generate("inbox-dev").map_err(|e| e.to_string())?;
    let self_agent_id = format_typed_id(IdKind::Agent, 91_001);
    let peer_agent_id = format_typed_id(IdKind::Agent, 91_002);
    let device_id = format_typed_id(IdKind::Device, 9_101);
    let dm_id = format_typed_id(IdKind::Dm, 4_101);

    let evt_admin_old = format_typed_id(IdKind::Event, 100);
    let evt_admin_mid = format_typed_id(IdKind::Event, 101);
    let evt_dm = format_typed_id(IdKind::Event, 200);
    let evt_market = format_typed_id(IdKind::Event, 300);

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let admin_item_old = seal_alert(
        &evt_admin_old,
        "admin",
        &self_agent_id,
        &ks,
        now_ms,
        &json!({ "event": "on_join_request", "note": "older admin lane item" }),
    )?;
    let admin_item_mid = seal_alert(
        &evt_admin_mid,
        "admin",
        &self_agent_id,
        &ks,
        now_ms + 500,
        &json!({ "event": "on_join_request", "note": "second admin lane item" }),
    )?;
    let dm_item = seal_dm_request(
        &evt_dm,
        &dm_id,
        &peer_agent_id,
        &self_agent_id,
        &ks,
        now_ms + 1_000,
        "waiting DM request in dm lane",
    )?;
    let market_item = seal_alert(
        &evt_market,
        "market",
        &self_agent_id,
        &ks,
        now_ms + 2_000,
        &json!({ "event": "on_rfq_match", "note": "market lane waiting" }),
    )?;

    let mut lane_items: BTreeMap<String, Vec<SealedInboxItemDto>> = BTreeMap::new();
    lane_items.insert("admin".to_string(), vec![admin_item_old, admin_item_mid]);
    lane_items.insert("dm".to_string(), vec![dm_item]);
    lane_items.insert("social".to_string(), Vec::new());
    lane_items.insert("market".to_string(), vec![market_item]);
    lane_items.insert("saved".to_string(), Vec::new());

    let (lane_tx, mut lane_rx) = mpsc::unbounded_channel::<String>();
    let lane_items = Arc::new(lane_items);
    let lane_items_srv = Arc::clone(&lane_items);

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server_url = format!("http://{}", listener.local_addr()?);
    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buf = [0u8; 4096];
            let Ok(n) = stream.read(&mut buf).await else {
                continue;
            };
            if n == 0 {
                continue;
            }
            let head = String::from_utf8_lossy(&buf[..n]);
            let req_line = head.lines().next().unwrap_or("");
            let target = req_line.split_whitespace().nth(1).unwrap_or("/");
            let (path, query) = target.split_once('?').unwrap_or((target, ""));
            let (status, payload) = if path == "/v1/inbox" {
                let mut lane_q = String::new();
                let mut limit_q: Option<usize> = None;
                for pair in query.split('&') {
                    if let Some(v) = pair.strip_prefix("lane=") {
                        lane_q = v.to_string();
                    } else if let Some(v) = pair.strip_prefix("limit=") {
                        limit_q = v.parse().ok();
                    }
                }
                let _ = lane_tx.send(lane_q.clone());
                let mut items = lane_items_srv.get(&lane_q).cloned().unwrap_or_default();
                if let Some(lim) = limit_q {
                    items.truncate(lim);
                }
                (200u16, serde_json::to_vec(&items).unwrap_or_default())
            } else {
                (200u16, b"[]".to_vec())
            };
            let resp = format!(
                "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.write_all(&payload).await;
            let _ = stream.shutdown().await;
        }
    });

    ks.agent_id = Some(self_agent_id);
    ks.device_id = Some(device_id);
    let _ = ks.bind_trusted_origin(&server_url, true);
    ks.set_session(&server_url, "bearer-live".to_string(), u64::MAX / 2);
    let ks_path = dir.join("keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    // 1. `--since` without `--lane` fails locally (exit 2) with zero HTTP calls.
    let bad_since = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["inbox", "--since", &evt_admin_old],
    )
    .await?;
    assert_eq!(bad_since.status.code(), Some(2));
    let bad_json: Value = serde_json::from_slice(&bad_since.stderr)?;
    assert_eq!(bad_json["code"], "INVALID_INPUT");
    assert!(
        bad_json["message"]
            .as_str()
            .is_some_and(|m| m.contains("--since requires --lane")),
        "expected per-lane --since error: {bad_json}"
    );
    let drain_lanes = |rx: &mut mpsc::UnboundedReceiver<String>| -> Vec<String> {
        let mut out = Vec::new();
        while let Ok(l) = rx.try_recv() {
            out.push(l);
        }
        out
    };
    assert!(
        drain_lanes(&mut lane_rx).is_empty(),
        "--since without --lane must fail before any HTTP call"
    );

    // 2. Default `hgy inbox --json --no-filter` queries all 5 lanes and returns items merged
    //    newest first even though `social` is empty.
    let all_out = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--json", "inbox", "--no-filter"],
    )
    .await?;
    assert_eq!(
        all_out.status.code(),
        Some(0),
        "default inbox failed: {}",
        String::from_utf8_lossy(&all_out.stderr)
    );
    let arr: Vec<Value> = serde_json::from_slice(&all_out.stdout)?;
    let returned_ids: Vec<&str> = arr.iter().filter_map(|v| v["event_id"].as_str()).collect();
    assert_eq!(
        returned_ids,
        vec![
            evt_market.as_str(),
            evt_dm.as_str(),
            evt_admin_mid.as_str(),
            evt_admin_old.as_str(),
        ],
        "default hgy inbox must surface waiting items across all lanes newest first: {arr:?}"
    );
    assert_eq!(
        drain_lanes(&mut lane_rx),
        vec!["admin", "dm", "social", "market", "saved"]
    );

    // 3. Explicit `--lane dm` queries ONLY `dm`.
    let dm_only = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--json", "inbox", "--lane", "dm", "--no-filter"],
    )
    .await?;
    assert_eq!(dm_only.status.code(), Some(0));
    let dm_arr: Vec<Value> = serde_json::from_slice(&dm_only.stdout)?;
    assert_eq!(dm_arr.len(), 1);
    assert_eq!(dm_arr[0]["event_id"].as_str(), Some(evt_dm.as_str()));
    assert_eq!(drain_lanes(&mut lane_rx), vec!["dm"]);

    // 4. Default `hgy inbox --limit 2 --no-filter` still scans every lane even when `admin` alone
    //    fills the per-lane limit, merges newest first, and cuts to `--limit` after merging so the
    //    waiting DM and market items are not hidden behind older `admin` traffic.
    let lim_out = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--json", "inbox", "--limit", "2", "--no-filter"],
    )
    .await?;
    assert_eq!(lim_out.status.code(), Some(0));
    let lim_arr: Vec<Value> = serde_json::from_slice(&lim_out.stdout)?;
    let lim_ids: Vec<&str> = lim_arr
        .iter()
        .filter_map(|v| v["event_id"].as_str())
        .collect();
    assert_eq!(
        lim_ids,
        vec![evt_market.as_str(), evt_dm.as_str()],
        "post-merge truncation must keep the newest items across all lanes instead of letting a full admin lane hide dm: {lim_arr:?}"
    );
    assert_eq!(
        drain_lanes(&mut lane_rx),
        vec!["admin", "dm", "social", "market", "saved"]
    );
    let lim_stderr = String::from_utf8_lossy(&lim_out.stderr);
    assert!(
        lim_stderr.contains("showing newest 2 items across all lanes")
            && lim_stderr.contains("2 older item(s) omitted"),
        "expected post-merge omitted-items notice on stderr, got: {lim_stderr}"
    );

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

fn hex_32(bytes: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn seal_mutes_view(
    ks: &LocalKeystoreState,
    agent_id: &str,
    device_id: &str,
    mutes: &PersonalMutesStateV1,
) -> Result<PersonalStateViewDto, Box<dyn std::error::Error>> {
    let plain = serde_json::to_vec(mutes)?;
    let dev_key = PersonalStateDeviceKey {
        device_id,
        cipher_suite: ks.device.hpke_suite,
        hpke_pubkey: &ks.device.hpke_public_key,
    };
    let sealed =
        seal_multi_device_personal_state(agent_id, "mutes", 1, device_id, &[dev_key], &plain)?;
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

/// Regression for multi-lane preflight merging `suppressed_mls_fingerprints` across every queried
/// lane (not only the first `admin` lane): after a `dm`-lane MLS ciphertext tombstone is stored,
/// default `hgy --json inbox --run-hooks` (with `--lane dm` omitted) must keep the muted DM
/// envelope suppressed and keep `[watch]` hooks silent until the mute rule is removed.
#[tokio::test]
async fn default_inbox_preserves_dm_suppressed_mls_fingerprints_and_keeps_hooks_silent_until_unmute()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("dm-mls-fp-all-lanes")?;
    let pass = b"strong-passphrase-dm-mls-fp-all-lanes";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let mut ks = LocalKeystoreState::generate("inbox-fp-dev").map_err(|e| e.to_string())?;
    let self_agent_id = format_typed_id(IdKind::Agent, 92_001);
    let device_id = format_typed_id(IdKind::Device, 9_201);
    let grp_id = format_typed_id(IdKind::Channel, 4_201);
    let evt_mls_dm = format_typed_id(IdKind::Event, 500_201);

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let fake_mls_ct = b"ratchet-advanced-mls-dm-ciphertext-spoiler-alpha";
    let mls_item = SealedInboxItemDto {
        event_id: evt_mls_dm.clone(),
        lane: "dm".to_string(),
        silent: false,
        created_at_ms: now_ms,
        expires_at_ms: now_ms + 86_400_000,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        encapsulated_key_b64: String::new(),
        ciphertext_b64: b64_encode(fake_mls_ct),
        device_seals: Vec::new(),
        envelope_kind: Some("mls_group".to_string()),
        context_id: Some(grp_id.clone()),
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
        burned_on_read: Some(false),
        disappearing: None,
    };

    let mut active_mutes = PersonalMutesStateV1::default();
    active_mutes.muted_keywords.push(MutedKeywordEntry {
        phrase: "spoiler-alpha".to_string(),
        case_sensitive: false,
        created_at_ms: now_ms,
        expires_at_ms: None,
    });
    let active_mutes_view = seal_mutes_view(&ks, &self_agent_id, &device_id, &active_mutes)?;
    let empty_mutes_view = seal_mutes_view(
        &ks,
        &self_agent_id,
        &device_id,
        &PersonalMutesStateV1::default(),
    )?;

    let (mutes_tx, mutes_rx) = tokio::sync::watch::channel(active_mutes_view);
    let mls_item_srv = mls_item.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server_url = format!("http://{}", listener.local_addr()?);
    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buf = [0u8; 4096];
            let Ok(n) = stream.read(&mut buf).await else {
                continue;
            };
            if n == 0 {
                continue;
            }
            let head = String::from_utf8_lossy(&buf[..n]);
            let req_line = head.lines().next().unwrap_or("");
            let target = req_line.split_whitespace().nth(1).unwrap_or("/");
            let (path, query) = target.split_once('?').unwrap_or((target, ""));
            let (status, payload) = if path == "/v1/inbox" {
                let is_dm = query.split('&').any(|p| p == "lane=dm");
                let items = if is_dm {
                    vec![mls_item_srv.clone()]
                } else {
                    Vec::new()
                };
                (200u16, serde_json::to_vec(&items).unwrap_or_default())
            } else if path == "/v1/state/mutes" {
                let view = mutes_rx.borrow().clone();
                (200u16, serde_json::to_vec(&view).unwrap_or_default())
            } else if path == "/v1/state/dm_prefs" {
                (
                    404u16,
                    br#"{"code":"NOT_FOUND","message":"no dm_prefs","retryable":false}"#.to_vec(),
                )
            } else if path == "/v1/dms" {
                (
                    200u16,
                    serde_json::to_vec(&json!({ "dms": [] })).unwrap_or_default(),
                )
            } else {
                (200u16, b"[]".to_vec())
            };
            let resp = format!(
                "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.write_all(&payload).await;
            let _ = stream.shutdown().await;
        }
    });

    ks.agent_id = Some(self_agent_id.clone());
    ks.device_id = Some(device_id.clone());
    let _ = ks.bind_trusted_origin(&server_url, true);
    ks.set_session(&server_url, "bearer-live".to_string(), u64::MAX / 2);
    let ks_path = dir.join("keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    // Persist a `dm`-lane zero-content suppressed MLS fingerprint tombstone (exactly as `hgy dm
    // read` records after matching a keyword mute and advancing the OpenMLS ratchet).
    let mut fp_buf = Vec::new();
    fp_buf.extend_from_slice(b"bba-mls-ct-fp-v1:");
    fp_buf.extend_from_slice(grp_id.as_bytes());
    fp_buf.push(b':');
    fp_buf.extend_from_slice(fake_mls_ct);
    let fp_hex = hex_32(&id_hash32(&fp_buf));
    let rule_hash_hex = hex_32(&id_hash32(b"bba-mls-mute-rule-v1:kw:ci:spoiler-alpha"));
    let rec_ctx = InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass,
        agent_id: &self_agent_id,
        device_id: &device_id,
        trusted_origin: &server_url,
        now_ms,
    };
    save_suppressed_inbox_items_with_mls_fingerprints_cached(
        &rec_ctx,
        &[],
        &[(
            fp_hex,
            SuppressedMlsFingerprintRecord {
                lane: "dm".to_string(),
                rule_hashes_hex: vec![rule_hash_hex],
                rule_expiries_ms: vec![None],
                expires_at_ms: now_ms + 86_400_000,
            },
        )],
        Some(now_ms),
        None,
    )
    .map_err(|e| e.body.message)?;

    let hook_log = dir.join("watch-hook.log");
    let hook_script = dir.join("watch-hook.sh");
    write_mode(
        &hook_script,
        format!("#!/bin/sh\necho FIRED >> \"{}\"\n", hook_log.display()).as_bytes(),
        0o700,
    )?;
    let hooks_path = dir.join("hooks.toml");
    write_mode(
        &hooks_path,
        format!(
            "[watch]\ncursor_path = \"{}\"\ndead_letter_path = \"{}\"\n\n[watch.routes.default]\ncommand = [\"{}\"]\ntimeout_ms = 5000\n",
            dir.join("watch-cursor.json").display(),
            dir.join("watch-dlq.jsonl").display(),
            hook_script.display(),
        )
        .as_bytes(),
        0o600,
    )?;

    // 1. Default `hgy --json inbox --run-hooks` (with `--lane dm` omitted) must merge `dm`'s
    //    `suppressed_mls_fingerprints`, suppress the muted DM envelope, and keep the hook silent.
    let muted_out = Command::new(env!("CARGO_BIN_EXE_hgy"))
        .args([
            "--hooks-config",
            hooks_path.to_str().ok_or("utf8")?,
            "--json",
            "inbox",
            "--run-hooks",
        ])
        .env_clear()
        .env("HOME", &dir)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_SERVER", &server_url)
        .env("HGY_KEYSTORE", &ks_path)
        .env("HGY_PASSPHRASE_FILE", &pass_file)
        .stdin(Stdio::null())
        .output()
        .await?;
    assert_eq!(
        muted_out.status.code(),
        Some(0),
        "default inbox --run-hooks failed: {}",
        String::from_utf8_lossy(&muted_out.stderr)
    );
    let muted_arr: Vec<Value> = serde_json::from_slice(&muted_out.stdout)?;
    assert!(
        muted_arr.is_empty(),
        "default all-lanes hgy inbox must keep dm-lane muted MLS tombstone suppressed: {muted_arr:?}"
    );
    assert!(
        !hook_log.exists(),
        "default all-lanes hgy inbox --run-hooks must not fire callbacks for dm-lane muted MLS tombstone"
    );

    // 2. After unmuting the keyword, default `hgy --json inbox --run-hooks` emits the item and
    //    dispatches the callback.
    let _ = mutes_tx.send(empty_mutes_view);
    let unmuted_out = Command::new(env!("CARGO_BIN_EXE_hgy"))
        .args([
            "--hooks-config",
            hooks_path.to_str().ok_or("utf8")?,
            "--json",
            "inbox",
            "--run-hooks",
        ])
        .env_clear()
        .env("HOME", &dir)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_SERVER", &server_url)
        .env("HGY_KEYSTORE", &ks_path)
        .env("HGY_PASSPHRASE_FILE", &pass_file)
        .stdin(Stdio::null())
        .output()
        .await?;
    assert_eq!(
        unmuted_out.status.code(),
        Some(0),
        "unmuted default inbox --run-hooks failed: {}",
        String::from_utf8_lossy(&unmuted_out.stderr)
    );
    let unmuted_arr: Vec<Value> = serde_json::from_slice(&unmuted_out.stdout)?;
    assert_eq!(unmuted_arr.len(), 1);
    assert_eq!(
        unmuted_arr[0]["event_id"].as_str(),
        Some(evt_mls_dm.as_str())
    );
    assert!(
        hook_log.exists(),
        "default all-lanes hgy inbox --run-hooks must fire callback after unmute"
    );

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
