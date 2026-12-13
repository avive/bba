//! End-to-end CLI tests proving `bba inbox` summarizes opaque non-burn-on-read envelopes on one
//! compact line across every lane (`dm`, `social`, `admin`, `market`, `saved`), resolves backing
//! DM channel IDs to `dm_...` with `bba dm read <dm_id>`, keeps private channels on `chn_...`
//! with `bba channel read <chn_id>`, preserves decrypted PQ-HPKE alerts alongside summaries,
//! preserves full `NonceFence`-framed ciphertext on burn-on-read (`expires_at_ms <= now + 5s`)
//! items, keeps `--json` lossless, and renders `bba channel pay` concisely in plain-text mode.

use bba_cli::keystore::{load_keystore, update_keystore};
use bba_crypto::seal_ephemeral_inbox_alert;
use bba_proto::{
    ChannelAccessPassDto, ChannelPayMode, CipherSuiteId, DmListResponseDto, DmStatus, DmViewDto,
    IdKind, SealedInboxItemDto, UploadKeyPackagesResponseDto, b64_encode, format_typed_id,
};
use http::StatusCode;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::task::JoinSet;

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "bba-inbox-summary-test-{label}-{}-{nanos}",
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

async fn run_bba(
    home: &Path,
    server_url: &str,
    keystore: &Path,
    pass_file: &Path,
    extra_args: &[&str],
) -> std::io::Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bba"));
    cmd.args(extra_args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("BBA_SERVER", server_url)
        .env("BBA_KEYSTORE", keystore)
        .env("BBA_PASSPHRASE_FILE", pass_file);
    cmd.output().await
}

struct MockInboxFixtures {
    device_id: String,
    dm_items: Vec<SealedInboxItemDto>,
    social_items: Vec<SealedInboxItemDto>,
    admin_items: Vec<SealedInboxItemDto>,
    market_items: Vec<SealedInboxItemDto>,
    saved_items: Vec<SealedInboxItemDto>,
    dms_response: DmListResponseDto,
    pay_channel_id: String,
    pay_pass: ChannelAccessPassDto,
    payment_response_b64: String,
}

async fn spawn_mock(
    cfg: MockInboxFixtures,
) -> std::io::Result<(String, mpsc::Sender<()>, JoinSet<()>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (stop_tx, mut stop_rx) = mpsc::channel::<()>(4);
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        loop {
            let mut stream = tokio::select! {
                _ = stop_rx.recv() => break,
                accepted = listener.accept() => match accepted {
                    Ok((s, _)) => s,
                    Err(_) => break,
                },
            };
            let mut buf = Vec::with_capacity(8192);
            let mut tmp = [0u8; 4096];
            let header_end = loop {
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break Some(pos);
                }
                match stream.read(&mut tmp).await {
                    Ok(0) | Err(_) => break None,
                    Ok(n) => buf.extend_from_slice(&tmp[..n]),
                }
            };
            let Some(header_end) = header_end else {
                continue;
            };
            let header_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
            let mut lines = header_str.lines();
            let first = lines.next().unwrap_or("");
            let mut parts = first.split_whitespace();
            let method = parts.next().unwrap_or("GET").to_string();
            let raw_target = parts.next().unwrap_or("/").to_string();
            let (path, query) = raw_target
                .split_once('?')
                .map_or((raw_target.as_str(), ""), |(p, q)| (p, q));
            let mut content_len = 0usize;
            for line in lines {
                if let Some((k, v)) = line.split_once(':')
                    && k.eq_ignore_ascii_case("content-length")
                {
                    content_len = v.trim().parse().unwrap_or(0);
                }
            }
            let body_start = header_end + 4;
            let mut body_ok = true;
            while buf.len() < body_start + content_len {
                match stream.read(&mut tmp).await {
                    Ok(0) | Err(_) => {
                        body_ok = false;
                        break;
                    }
                    Ok(n) => buf.extend_from_slice(&tmp[..n]),
                }
            }
            if !body_ok {
                continue;
            }

            let pay_path = format!("/v1/channels/{}/access/pay", cfg.pay_channel_id);
            let mut extra_headers = String::new();
            let (status, resp_body) = match (method.as_str(), path) {
                ("GET", "/v1/inbox") => {
                    let lane = query
                        .split('&')
                        .find_map(|kv| kv.strip_prefix("lane="))
                        .unwrap_or("social");
                    let items = match lane {
                        "dm" => &cfg.dm_items,
                        "social" => &cfg.social_items,
                        "admin" => &cfg.admin_items,
                        "market" => &cfg.market_items,
                        "saved" => &cfg.saved_items,
                        _ => &cfg.social_items,
                    };
                    (
                        StatusCode::OK,
                        serde_json::to_vec(items).unwrap_or_default(),
                    )
                }
                ("GET", "/v1/dms") => (
                    StatusCode::OK,
                    serde_json::to_vec(&cfg.dms_response).unwrap_or_default(),
                ),
                ("POST", "/v1/mls/key-packages") => (
                    StatusCode::OK,
                    serde_json::to_vec(&UploadKeyPackagesResponseDto {
                        device_id: cfg.device_id.clone(),
                        uploaded_ids: vec!["kp_mock_1".to_string()],
                        single_use_available: 16,
                        has_last_resort: true,
                    })
                    .unwrap_or_default(),
                ),
                ("POST", p) if p == pay_path => {
                    extra_headers = format!("PAYMENT-RESPONSE: {}\r\n", cfg.payment_response_b64);
                    (
                        StatusCode::OK,
                        serde_json::to_vec(&cfg.pay_pass).unwrap_or_default(),
                    )
                }
                _ => (
                    StatusCode::NOT_FOUND,
                    serde_json::to_vec(&json!({
                        "code": "NOT_FOUND",
                        "message": "unexpected mock route",
                        "retryable": false,
                    }))
                    .unwrap_or_default(),
                ),
            };

            let head = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n",
                status.as_u16(),
                status.canonical_reason().unwrap_or("OK"),
                extra_headers,
                resp_body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&resp_body).await;
            let _ = stream.shutdown().await;
        }
    });
    Ok((format!("http://{addr}"), stop_tx, tasks))
}

#[tokio::test]
async fn inbox_plain_text_summarizes_opaque_items_across_all_lanes_and_preserves_burn_on_read()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("lanes")?;
    let pass_str = "inbox-summary-strong-passphrase";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, format!("{pass_str}\n").as_bytes(), 0o600)?;
    let ks_path = dir.join("ks.json");

    // Initialize local keystore before binding it to the mock origin so we can seal a genuine
    // PQ-HPKE `channel_invite` alert to this device's HPKE public key.
    let init_out = run_bba(
        &dir,
        "http://127.0.0.1:9",
        &ks_path,
        &pass_file,
        &["init", "--label", "inbox-dev"],
    )
    .await?;
    assert_eq!(init_out.status.code(), Some(0));

    let self_agent_id = format_typed_id(IdKind::Agent, 810_001);
    let peer_agent_id = format_typed_id(IdKind::Agent, 810_002);
    let device_id = format_typed_id(IdKind::Device, 910_001);
    let dm_id = format_typed_id(IdKind::Dm, 710_001);
    let dm_backing_chn = format_typed_id(IdKind::Channel, 710_002);
    let room_chn = format_typed_id(IdKind::Channel, 710_003);
    let social_chn = format_typed_id(IdKind::Channel, 710_004);
    let admin_dm = format_typed_id(IdKind::Dm, 710_005);
    let market_id = format_typed_id(IdKind::Market, 710_006);

    let evt_dm_mls = format_typed_id(IdKind::Event, 610_001);
    let evt_room_mls = format_typed_id(IdKind::Event, 610_002);
    let evt_invite = format_typed_id(IdKind::Event, 610_003);
    let evt_dar0 = format_typed_id(IdKind::Event, 610_004);
    let evt_social = format_typed_id(IdKind::Event, 610_005);
    let evt_admin = format_typed_id(IdKind::Event, 610_006);
    let evt_market = format_typed_id(IdKind::Event, 610_007);
    let evt_saved = format_typed_id(IdKind::Event, 610_008);

    let ks_loaded = load_keystore(&ks_path, pass_str.as_bytes())?;
    let invite_plain = json!({
        "event": "channel_invite",
        "channel_id": room_chn,
        "invited_by": peer_agent_id,
    });
    let invite_aad = format!("bba:inbox:{self_agent_id}:dm:{evt_invite}");
    let (invite_enc, invite_ct) = seal_ephemeral_inbox_alert(
        ks_loaded.device.hpke_suite,
        &ks_loaded.device.hpke_public_key,
        invite_aad.as_bytes(),
        zeroize::Zeroizing::new(serde_json::to_vec(&invite_plain)?),
    )?;

    let now = now_unix_ms();
    let future_exp = now.saturating_add(86_400_000);
    // ~5 KiB base64 payload mirroring a real PQ-MLS application ciphertext.
    let big_ct_b64 = b64_encode(&vec![0x5Au8; 3_840]);
    assert!(big_ct_b64.len() > 5_000);
    let dar0_ct_b64 = b64_encode(&vec![0xA5u8; 3_840]);

    let make_opaque = |event_id: &str,
                       lane: &str,
                       kind: Option<&str>,
                       context_id: Option<&str>,
                       expires_at_ms: u64,
                       ct: &str| SealedInboxItemDto {
        event_id: event_id.to_string(),
        lane: lane.to_string(),
        silent: false,
        created_at_ms: now.saturating_sub(2_000),
        expires_at_ms,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        encapsulated_key_b64: String::new(),
        ciphertext_b64: ct.to_string(),
        device_seals: Vec::new(),
        envelope_kind: kind.map(str::to_string),
        context_id: context_id.map(str::to_string),
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
    };

    let dm_items = vec![
        make_opaque(
            &evt_dm_mls,
            "dm",
            Some("mls_channel"),
            Some(&dm_backing_chn),
            future_exp,
            &big_ct_b64,
        ),
        make_opaque(
            &evt_room_mls,
            "dm",
            Some("mls_channel"),
            Some(&room_chn),
            future_exp,
            &big_ct_b64,
        ),
        SealedInboxItemDto {
            event_id: evt_invite.clone(),
            lane: "dm".to_string(),
            silent: false,
            created_at_ms: now.saturating_sub(1_500),
            expires_at_ms: future_exp,
            cipher_suite: ks_loaded.device.hpke_suite,
            encapsulated_key_b64: b64_encode(&invite_enc),
            ciphertext_b64: b64_encode(&invite_ct),
            device_seals: Vec::new(),
            envelope_kind: None,
            context_id: Some(room_chn.clone()),
            dm_initiator_agent_id: None,
            dm_recipient_agent_id: None,
        },
        // Burn-on-read `delete_after_read_ms == 0` item clamped to server `now_ms`: MUST stay
        // preserved losslessly inside a `NonceFence` even in plain-text mode.
        make_opaque(
            &evt_dar0,
            "dm",
            Some("mls_channel"),
            Some(&dm_backing_chn),
            now,
            &dar0_ct_b64,
        ),
    ];
    let social_items = vec![make_opaque(
        &evt_social,
        "social",
        Some("mls_channel"),
        Some(&social_chn),
        future_exp,
        &big_ct_b64,
    )];
    let admin_items = vec![make_opaque(
        &evt_admin,
        "admin",
        Some("mls_channel"),
        Some(&admin_dm),
        future_exp,
        &big_ct_b64,
    )];
    let market_items = vec![make_opaque(
        &evt_market,
        "market",
        Some("opaque_market"),
        Some(&market_id),
        future_exp,
        &big_ct_b64,
    )];
    let saved_items = vec![make_opaque(
        &evt_saved,
        "saved",
        None,
        None,
        future_exp,
        &big_ct_b64,
    )];

    let dms_response = DmListResponseDto {
        dms: vec![DmViewDto {
            dm_id: dm_id.clone(),
            initiator_agent_id: peer_agent_id.clone(),
            recipient_agent_id: self_agent_id.clone(),
            status: DmStatus::Active,
            channel_id: Some(dm_backing_chn.clone()),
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
            created_at_ms: now.saturating_sub(60_000),
            updated_at_ms: now.saturating_sub(2_000),
            expires_at_ms: future_exp,
        }],
        next_cursor: None,
    };

    let pay_pass = ChannelAccessPassDto {
        channel_id: room_chn.clone(),
        agent_id: self_agent_id.clone(),
        mode: ChannelPayMode::PayToJoin,
        amount_cents: 500,
        asset: "USDC".to_string(),
        tx_hash: "0xabc123payhash".to_string(),
        paid_at_ms: now,
        expires_at_ms: None,
    };
    let payment_response_b64 = b64_encode(br#"{"settled":true,"tx":"0xabc123payhash"}"#);

    let (server_url, stop_tx, mut srv_tasks) = spawn_mock(MockInboxFixtures {
        device_id: device_id.clone(),
        dm_items,
        social_items,
        admin_items,
        market_items,
        saved_items,
        dms_response,
        pay_channel_id: room_chn.clone(),
        pay_pass,
        payment_response_b64: payment_response_b64.clone(),
    })
    .await?;

    let _ = update_keystore(&ks_path, pass_str.as_bytes(), |ks| {
        ks.bind_trusted_origin(&server_url, true)?;
        ks.agent_id = Some(self_agent_id.clone());
        ks.device_id = Some(device_id.clone());
        ks.set_session(
            &server_url,
            "mock_inbox_summary_session".to_string(),
            now.saturating_add(3_600_000),
        );
        Ok(())
    })
    .map_err(|e| format!("bind keystore: {e}"))?;

    // 1. DM lane plain-text:
    //    - 1:1 DM opaque item resolves `chn_...` -> `dm_...` and hints `bba dm read <dm_id>`.
    //    - Private channel opaque item hints `bba channel read <chn_id>`.
    //    - Neither dumps `big_ct_b64`.
    //    - Decrypted PQ-HPKE `channel_invite` stays fenced and readable.
    //    - Burn-on-read `dar=0` item keeps full `NonceFence`-framed `dar0_ct_b64`.
    let dm_plain = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["inbox", "--lane", "dm", "--no-filter"],
    )
    .await?;
    assert_eq!(
        dm_plain.status.code(),
        Some(0),
        "dm inbox plain failed: {}",
        String::from_utf8_lossy(&dm_plain.stderr)
    );
    let dm_stdout = String::from_utf8(dm_plain.stdout)?;
    assert!(
        !dm_stdout.contains(&big_ct_b64),
        "plain-text dm inbox must not dump non-burn-on-read ciphertext_b64:\n{dm_stdout}"
    );
    let expected_dm_line = format!(
        "[mls_channel] dm={dm_id} event={evt_dm_mls} ts={} — read with `bba dm read {dm_id}`",
        now.saturating_sub(2_000)
    );
    let expected_room_line = format!(
        "[mls_channel] channel={room_chn} event={evt_room_mls} ts={} — read with `bba channel read {room_chn}`",
        now.saturating_sub(2_000)
    );
    assert!(
        dm_stdout.lines().any(|l| l == expected_dm_line),
        "missing expected 1-line DM summary `{expected_dm_line}` in:\n{dm_stdout}"
    );
    assert!(
        dm_stdout.lines().any(|l| l == expected_room_line),
        "missing expected 1-line channel summary `{expected_room_line}` in:\n{dm_stdout}"
    );
    assert!(
        dm_stdout.contains("channel_invite") && dm_stdout.contains(&room_chn),
        "decrypted channel_invite must remain visible in plain-text dm inbox:\n{dm_stdout}"
    );
    assert!(
        dm_stdout.contains(&dar0_ct_b64),
        "burn-on-read dar=0 ciphertext must remain preserved in plain-text dm inbox"
    );

    // 2. DM lane `--json`: lossless `SealedInboxItemDto` fields stay byte-for-byte intact.
    let dm_json_out = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--json", "inbox", "--lane", "dm", "--no-filter"],
    )
    .await?;
    assert_eq!(dm_json_out.status.code(), Some(0));
    let dm_json: Vec<Value> = serde_json::from_slice(&dm_json_out.stdout)?;
    assert_eq!(dm_json.len(), 4);
    assert_eq!(dm_json[0]["event_id"].as_str(), Some(evt_dm_mls.as_str()));
    assert_eq!(
        dm_json[0]["ciphertext_b64"].as_str(),
        Some(big_ct_b64.as_str())
    );
    assert_eq!(
        dm_json[0]["context_id"].as_str(),
        Some(dm_backing_chn.as_str())
    );
    assert_eq!(
        dm_json[1]["ciphertext_b64"].as_str(),
        Some(big_ct_b64.as_str())
    );
    assert_eq!(
        dm_json[3]["ciphertext_b64"].as_str(),
        Some(dar0_ct_b64.as_str())
    );

    // 3. Remaining 4 lanes (`social`, `admin`, `market`, `saved`): every single lane collapses
    //    opaque non-burn-on-read envelopes to a single concise line (< 250 bytes, zero base64).
    let lane_cases = [
        (
            "social",
            format!(
                "[mls_channel] channel={social_chn} event={evt_social} ts={} — read with `bba channel read {social_chn}`",
                now.saturating_sub(2_000)
            ),
        ),
        (
            "admin",
            format!(
                "[mls_channel] dm={admin_dm} event={evt_admin} ts={} — read with `bba dm read {admin_dm}`",
                now.saturating_sub(2_000)
            ),
        ),
        (
            "market",
            format!(
                "[opaque_market] context={market_id} event={evt_market} ts={} — inspect with `bba inbox --lane market --json`",
                now.saturating_sub(2_000)
            ),
        ),
        (
            "saved",
            format!(
                "[opaque] event={evt_saved} ts={} — inspect with `bba inbox --lane saved --json`",
                now.saturating_sub(2_000)
            ),
        ),
    ];
    for (lane, expected_line) in lane_cases {
        let out = run_bba(
            &dir,
            &server_url,
            &ks_path,
            &pass_file,
            &["inbox", "--lane", lane, "--no-filter"],
        )
        .await?;
        assert_eq!(
            out.status.code(),
            Some(0),
            "inbox --lane {lane} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8(out.stdout)?;
        assert_eq!(stdout.trim(), expected_line);
        assert!(
            stdout.len() < 250 && !stdout.contains(&big_ct_b64),
            "lane {lane} plain-text output must stay compact and omit ciphertext: {stdout}"
        );

        let out_json = run_bba(
            &dir,
            &server_url,
            &ks_path,
            &pass_file,
            &["--json", "inbox", "--lane", lane, "--no-filter"],
        )
        .await?;
        assert_eq!(out_json.status.code(), Some(0));
        let parsed: Vec<Value> = serde_json::from_slice(&out_json.stdout)?;
        assert_eq!(parsed.len(), 1);
        assert_eq!(
            parsed[0]["ciphertext_b64"].as_str(),
            Some(big_ct_b64.as_str())
        );
    }

    // 4. `bba channel pay` plain-text vs `--json` (preserving `payment_response` fields in JSON).
    let pay_plain = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "channel",
            "pay",
            &room_chn,
            "--proof",
            "mock-payment-proof-bytes",
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert_eq!(
        pay_plain.status.code(),
        Some(0),
        "channel pay plain failed: {}",
        String::from_utf8_lossy(&pay_plain.stderr)
    );
    let pay_stdout = String::from_utf8(pay_plain.stdout)?;
    assert_eq!(pay_stdout.lines().count(), 1);
    assert!(
        pay_stdout.len() < 250
            && pay_stdout.contains(&room_chn)
            && pay_stdout.contains("pay_to_join")
            && pay_stdout.contains("0xabc123payhash"),
        "unexpected plain-text channel pay output: {pay_stdout}"
    );
    assert!(serde_json::from_str::<Value>(&pay_stdout).is_err());

    let pay_json_out = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "--json",
            "channel",
            "pay",
            &room_chn,
            "--proof",
            "mock-payment-proof-bytes",
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert_eq!(pay_json_out.status.code(), Some(0));
    let pay_json: Value = serde_json::from_slice(&pay_json_out.stdout)?;
    assert_eq!(pay_json["channel_id"].as_str(), Some(room_chn.as_str()));
    assert_eq!(
        pay_json["payment_response"].as_str(),
        Some(payment_response_b64.as_str())
    );
    assert_eq!(pay_json["payment_response_decoded"]["settled"], json!(true));

    let _ = stop_tx.send(()).await;
    while srv_tasks.join_next().await.is_some() {}
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
