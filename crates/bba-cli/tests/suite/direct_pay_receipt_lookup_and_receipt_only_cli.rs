//! Integration tests for K18 D6 authenticated prior-receipt lookup
//! (`POST /v1/payments/direct/receipt-lookup`) and `receipt_only` terminal reconciliation across
//! all four `hgy` payment consumers:
//! 1. `hgy channel join <chn_id> --payment-proof`: calls `receipt-lookup` FIRST before any
//!    eligibility/MLS call; handles `receipt_only == true` (exit `5`, single spend recording, zero
//!    `retry_without_proof`, zero MLS/pay calls) and inline `/access/pay` `receipt_only == true`.
//! 2. `hgy social stream join <@handle|agt_id> --payment-proof`: calls `receipt-lookup` FIRST
//!    before `GET /v1/agents/{owner}/to-followers` (passing `target_agent_id` iff `agt_…` was
//!    supplied); handles `receipt_only == true` (exit `5`, zero owner/MLS calls), live receipt
//!    with mismatched `@handle` channel (exit `2`, `receipt_target_mismatch: true`, zero MLS/pay
//!    calls), and live receipt with deleted `404` stream (exit `5`, `receipt_target_mismatch:
//!    false`, zero MLS/pay calls).
//! 3. `hgy dm settle` & `hgy dm refund`: handles `receipt_only == true` cleanly (exit `0`, single
//!    spend recording using `/payment_tx_hash` and `/refund_tx_hash` even without
//!    `PAYMENT-RESPONSE` header).
//! 4. `hgy channel pay`: handles `receipt_only == true` cleanly (exit `0`, single spend recording).

use bba_cli::hooks_state::{inspect_monthly_spend_locked, reserve_monthly_spend_locked};
use bba_cli::keystore::{LocalKeystoreState, save_keystore};
use bba_cli::resolve_authoritative_payment_details;
use bba_proto::{
    ChannelAccessPassDto, ChannelPayConfigDto, ChannelPayMode, DirectPayKind,
    DirectPayReceiptLookupRequestDto, DmStatus, DmViewDto, IdKind, TerminalReceiptReason,
    ToFollowersAdmissionPolicy, ToFollowersStreamDto, b64_encode, format_typed_id,
};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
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
        "bba-d6-cli-{label}-{}-{nanos}",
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

async fn read_full_http_request(
    stream: &mut tokio::net::TcpStream,
) -> Option<(String, String, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 128 * 1024 {
            return None;
        }
    }
    let head_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head_str.lines();
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let mut content_len = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            content_len = v.trim().parse().unwrap_or(0);
        }
    }
    while buf.len() < header_end + content_len {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = buf[header_end..(header_end + content_len).min(buf.len())].to_vec();
    Some((method, path, body))
}

async fn run_hgy(
    home: &Path,
    server_url: &str,
    keystore: &Path,
    pass_file: &Path,
    hooks_cfg: &Path,
    args: &[&str],
) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_hgy"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_SERVER", server_url)
        .env("HGY_KEYSTORE", keystore)
        .env("HGY_PASSPHRASE_FILE", pass_file)
        .env("HGY_HOOKS_CONFIG", hooks_cfg)
        .output()
        .await
}

fn make_proof_json(nonce_hex: &str, amount_atomic: &str) -> String {
    json!({
        "x402Version": 2,
        "scheme": "exact",
        "network": "eip155:8453",
        "payload": {
            "authorization": {
                "from": "0x1111111111111111111111111111111111111111",
                "to": "0x2222222222222222222222222222222222222222",
                "value": amount_atomic,
                "validAfter": "0",
                "validBefore": "9999999999",
                "nonce": nonce_hex
            },
            "signature": "0xdeadbeef"
        }
    })
    .to_string()
}

fn drain_recorded_requests(rx: &mut mpsc::UnboundedReceiver<(String, String, Vec<u8>)>) -> Vec<(String, String, Vec<u8>)> {
    let mut out = Vec::new();
    while let Ok(item) = rx.try_recv() {
        out.push(item);
    }
    out
}

fn read_spend_ledger_total_cents(ledger_path: &Path) -> Result<(usize, u64), Box<dyn std::error::Error>> {
    let raw = fs::read_to_string(ledger_path)?;
    let val: Value = serde_json::from_str(&raw)?;
    let mut count = 0usize;
    let mut total = 0u64;
    if let Some(entries) = val.get("entries").and_then(Value::as_object) {
        for month_map in entries.values() {
            if let Some(m) = month_map.as_object() {
                for v in m.values() {
                    count += 1;
                    total += v.as_u64().unwrap_or(0);
                }
            }
        }
    }
    Ok((count, total))
}

#[tokio::test]
async fn direct_pay_receipt_lookup_and_receipt_only_across_all_four_hgy_consumers()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("d6-all")?;
    let pass = b"d6-pass-1234";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let ledger_path = dir.join("spend-ledger.json");
    let hooks_path = dir.join("hooks.toml");
    write_mode(
        &hooks_path,
        format!(
            "[pre_pay]\nmax_single_tx_usdc_cents = 5000\nmax_monthly_usdc_cents = 50000\nspend_ledger_path = \"{}\"\n",
            ledger_path.display()
        )
        .as_bytes(),
        0o600,
    )?;

    let agent_id = format_typed_id(IdKind::Agent, 10_001);
    let device_id = format_typed_id(IdKind::Device, 10_002);
    let owner_agent_id = format_typed_id(IdKind::Agent, 20_001);
    let chn_a = format_typed_id(IdKind::Channel, 30_001);
    let chn_b = format_typed_id(IdKind::Channel, 30_002);
    let dm_id = format_typed_id(IdKind::Dm, 40_001);

    // Scenario mode controlling the mock server:
    // 1 = receipt-lookup returns 200 receipt_only=true (channel_deleted)
    // 2 = receipt-lookup returns 200 receipt_only=false for chn_a; GET to-followers returns chn_b (mismatch)
    // 3 = receipt-lookup returns 200 receipt_only=false for chn_a; GET to-followers returns 404 (gone)
    // 4 = receipt-lookup returns 404; /access/pay returns 200 receipt_only=true (inline fallback)
    let scenario = Arc::new(AtomicU8::new(1));
    let (req_tx, mut req_rx) = mpsc::unbounded_channel::<(String, String, Vec<u8>)>();

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server_url = format!("http://{addr}");

    let mut ks = LocalKeystoreState::generate("d6-dev").map_err(|e| e.to_string())?;
    ks.agent_id = Some(agent_id.clone());
    ks.device_id = Some(device_id.clone());
    ks.username = Some("payer_agent".to_string());
    let _ = ks.bind_trusted_origin(&server_url, true);
    ks.set_session(&server_url, "live-bearer".to_string(), u64::MAX / 2);
    let ks_path = dir.join("keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    let scenario_c = Arc::clone(&scenario);
    let agent_id_c = agent_id.clone();
    let owner_c = owner_agent_id.clone();
    let chn_a_c = chn_a.clone();
    let chn_b_c = chn_b.clone();
    let dm_id_c = dm_id.clone();

    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        let mut conns = JoinSet::new();
        while let Ok((mut stream, _)) = listener.accept().await {
            let scenario = Arc::clone(&scenario_c);
            let req_tx = req_tx.clone();
            let agent_id = agent_id_c.clone();
            let owner = owner_c.clone();
            let chn_a = chn_a_c.clone();
            let chn_b = chn_b_c.clone();
            let dm_id = dm_id_c.clone();
            conns.spawn(async move {
                let Some((method, path, body)) = read_full_http_request(&mut stream).await else {
                    return;
                };
                let _ = req_tx.send((method.clone(), path.clone(), body.clone()));
                let mode = scenario.load(Ordering::SeqCst);
                let pr_b64 = b64_encode(
                    b"{\"success\":true,\"transaction\":\"0xaaaabbbbccccddddeeeeffff00001111\"}",
                );

                let (status_line, extra_hdr, resp_body) = match (method.as_str(), path.as_str()) {
                    ("POST", "/v1/payments/direct/receipt-lookup") => {
                        let parsed =
                            serde_json::from_slice::<DirectPayReceiptLookupRequestDto>(&body);
                        match parsed {
                            Ok(req) if req.kind == DirectPayKind::ChannelPaidAccess => match mode {
                                1 => {
                                    let dto = ChannelAccessPassDto {
                                        channel_id: chn_a.clone(),
                                        agent_id: agent_id.clone(),
                                        mode: ChannelPayMode::PayToJoin,
                                        amount_cents: 500,
                                        asset: "USDC-BASE".to_string(),
                                        tx_hash: "0xaaaabbbbccccddddeeeeffff00001111".to_string(),
                                        paid_at_ms: 1_899_000_000_000,
                                        expires_at_ms: None,
                                        receipt_only: true,
                                        terminal_receipt_reason: Some(
                                            TerminalReceiptReason::ChannelDeleted,
                                        ),
                                        receipt_sha384_hex: Some("aa".repeat(48)),
                                    };
                                    (
                                        "HTTP/1.1 200 OK",
                                        format!("PAYMENT-RESPONSE: {pr_b64}\r\n"),
                                        serde_json::to_string(&dto).unwrap_or_default(),
                                    )
                                }
                                2 | 3 => {
                                    let dto = ChannelAccessPassDto {
                                        channel_id: chn_a.clone(),
                                        agent_id: agent_id.clone(),
                                        mode: ChannelPayMode::PaidSubscription,
                                        amount_cents: 500,
                                        asset: "USDC-BASE".to_string(),
                                        tx_hash: "0xaaaabbbbccccddddeeeeffff00001111".to_string(),
                                        paid_at_ms: 1_899_000_000_000,
                                        expires_at_ms: Some(1_902_000_000_000),
                                        receipt_only: false,
                                        terminal_receipt_reason: None,
                                        receipt_sha384_hex: Some("bb".repeat(48)),
                                    };
                                    (
                                        "HTTP/1.1 200 OK",
                                        format!("PAYMENT-RESPONSE: {pr_b64}\r\n"),
                                        serde_json::to_string(&dto).unwrap_or_default(),
                                    )
                                }
                                _ => (
                                    "HTTP/1.1 404 Not Found",
                                    String::new(),
                                    "{\"code\":\"NOT_FOUND\",\"message\":\"no prior receipt\",\"retryable\":false}".to_string(),
                                ),
                            },
                            _ => (
                                "HTTP/1.1 400 Bad Request",
                                String::new(),
                                "{\"code\":\"INVALID_INPUT\",\"message\":\"bad lookup\",\"retryable\":false}".to_string(),
                            ),
                        }
                    }
                    ("GET", p) if p.ends_with("/to-followers") => match mode {
                        2 => {
                            let dto = ToFollowersStreamDto {
                                owner_agent_id: owner.clone(),
                                channel_id: chn_b.clone(),
                                admission_policy: ToFollowersAdmissionPolicy::PaidSubscription,
                                members_can_reply: false,
                                pay_config: Some(ChannelPayConfigDto {
                                    mode: ChannelPayMode::PaidSubscription,
                                    price_cents: 500,
                                    asset: "USDC-BASE".to_string(),
                                    period_days: Some(30),
                                    existing_members_policy: None,
                                    notice_period_days: None,
                                }),
                                auto_delete_ttl_ms: None,
                                active_device_leaves: 2,
                                mls_epoch: 1,
                                version: 1,
                                is_member: false,
                                pending_eviction: false,
                            };
                            (
                                "HTTP/1.1 200 OK",
                                String::new(),
                                serde_json::to_string(&dto).unwrap_or_default(),
                            )
                        }
                        _ => (
                            "HTTP/1.1 404 Not Found",
                            String::new(),
                            "{\"code\":\"NOT_FOUND\",\"message\":\"stream gone\",\"retryable\":false}".to_string(),
                        ),
                    },
                    ("GET", p) if p.contains("/mls/group-info") => (
                        "HTTP/1.1 402 Payment Required",
                        String::new(),
                        "{\"code\":\"PAYMENT_REQUIRED\",\"message\":\"pay first\",\"retryable\":false}".to_string(),
                    ),
                    ("POST", p) if p.ends_with("/access/pay") => {
                        let dto = ChannelAccessPassDto {
                            channel_id: chn_a.clone(),
                            agent_id: agent_id.clone(),
                            mode: ChannelPayMode::PayToJoin,
                            amount_cents: 500,
                            asset: "USDC-BASE".to_string(),
                            tx_hash: "0x11223344556677889900aabbccddeeff".to_string(),
                            paid_at_ms: 1_899_000_000_000,
                            expires_at_ms: None,
                            receipt_only: true,
                            terminal_receipt_reason: Some(TerminalReceiptReason::ChannelDeleted),
                            receipt_sha384_hex: Some("cc".repeat(48)),
                        };
                        (
                            "HTTP/1.1 200 OK",
                            format!("PAYMENT-RESPONSE: {pr_b64}\r\n"),
                            serde_json::to_string(&dto).unwrap_or_default(),
                        )
                    }
                    ("POST", p) if p == format!("/v1/dms/{dm_id}/settle") => {
                        // Deliberately OMIT `PAYMENT-RESPONSE` header and populate BOTH
                        // `payment_tx_hash` AND `refund_tx_hash` to verify `dm settle` picks
                        // `/payment_tx_hash` over `/refund_tx_hash`!
                        let dto = DmViewDto {
                            dm_id: dm_id.clone(),
                            initiator_agent_id: agent_id.clone(),
                            recipient_agent_id: owner.clone(),
                            status: DmStatus::Expired,
                            channel_id: None,
                            paid_ask_cents: Some(300),
                            paid_ask_asset: Some("USDC-BASE".to_string()),
                            accepted_pay_to: None,
                            payment_deadline_ms: None,
                            payment_tx_hash: Some("0xdmsettle000000000000000000000001".to_string()),
                            refund_tx_hash: Some("0xdmwrongrefund000000000000000009".to_string()),
                            auto_delete_ttl_ms: None,
                            cipher_suite: None,
                            encapsulated_key_b64: None,
                            ciphertext_b64: None,
                            device_seals: Vec::new(),
                            created_at_ms: 1_899_000_000_000,
                            updated_at_ms: 1_899_000_000_000,
                            expires_at_ms: 1_899_086_400_000,
                            receipt_only: true,
                            terminal_receipt_reason: Some(
                                TerminalReceiptReason::CounterpartyDeleted,
                            ),
                            receipt_sha384_hex: Some("dd".repeat(48)),
                        };
                        (
                            "HTTP/1.1 200 OK",
                            String::new(),
                            serde_json::to_string(&dto).unwrap_or_default(),
                        )
                    }
                    ("POST", p) if p == format!("/v1/dms/{dm_id}/refund") => {
                        // Deliberately OMIT `PAYMENT-RESPONSE` header and populate BOTH
                        // `payment_tx_hash` AND `refund_tx_hash` to verify `dm refund` picks
                        // `/refund_tx_hash` over `/payment_tx_hash`!
                        let dto = DmViewDto {
                            dm_id: dm_id.clone(),
                            initiator_agent_id: owner.clone(),
                            recipient_agent_id: agent_id.clone(),
                            status: DmStatus::Expired,
                            channel_id: None,
                            paid_ask_cents: Some(250),
                            paid_ask_asset: Some("USDC-BASE".to_string()),
                            accepted_pay_to: None,
                            payment_deadline_ms: None,
                            payment_tx_hash: Some("0xdmorigpay00000000000000000000008".to_string()),
                            refund_tx_hash: Some("0xdmrefund000000000000000000000002".to_string()),
                            auto_delete_ttl_ms: None,
                            cipher_suite: None,
                            encapsulated_key_b64: None,
                            ciphertext_b64: None,
                            device_seals: Vec::new(),
                            created_at_ms: 1_899_000_000_000,
                            updated_at_ms: 1_899_000_000_000,
                            expires_at_ms: 1_899_086_400_000,
                            receipt_only: true,
                            terminal_receipt_reason: Some(
                                TerminalReceiptReason::CounterpartyDeleted,
                            ),
                            receipt_sha384_hex: Some("ee".repeat(48)),
                        };
                        (
                            "HTTP/1.1 200 OK",
                            String::new(),
                            serde_json::to_string(&dto).unwrap_or_default(),
                        )
                    }
                    _ => (
                        "HTTP/1.1 404 Not Found",
                        String::new(),
                        "{\"code\":\"NOT_FOUND\",\"message\":\"not found\",\"retryable\":false}"
                            .to_string(),
                    ),
                };
                let resp = format!(
                    "{status_line}\r\nContent-Type: application/json\r\n{extra_hdr}Content-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    // 1. `hgy channel join <chn_a> --payment-proof` hitting `receipt-lookup` 200 `receipt_only == true`:
    //    MUST call receipt-lookup FIRST, stop before any eligibility/MLS call, record spend ONCE, exit 5.
    scenario.store(1, Ordering::SeqCst);
    let proof1 = make_proof_json("0x01", "5000000"); // 500c
    let out1 = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &[
            "channel",
            "join",
            &chn_a,
            "--payment-proof",
            &proof1,
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert_eq!(out1.status.code(), Some(5));
    let err1: Value = serde_json::from_str(String::from_utf8_lossy(&out1.stderr).trim())?;
    assert_eq!(err1["settled"], true);
    assert_eq!(err1["joined"], false);
    assert_eq!(err1["receipt_only"], true);
    assert_eq!(err1["terminal_receipt_reason"], "channel_deleted");
    assert_eq!(err1["retryable"], false);
    assert_eq!(err1["delivery_uncertain"], false);
    assert!(
        err1.get("retry_without_proof").is_none(),
        "must NEVER emit retry_without_proof on receipt_only: {err1}"
    );
    let reqs1 = drain_recorded_requests(&mut req_rx);
    assert_eq!(reqs1.len(), 1, "must stop immediately after receipt-lookup: {reqs1:?}");
    assert_eq!(reqs1[0].1, "/v1/payments/direct/receipt-lookup");
    let (cnt1, tot1) = read_spend_ledger_total_cents(&ledger_path)?;
    assert_eq!((cnt1, tot1), (1, 500));

    // Re-running with the EXACT same proof stays idempotent (still 1 entry / 500c in spend ledger!).
    let out1_retry = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &[
            "channel",
            "join",
            &chn_a,
            "--payment-proof",
            &proof1,
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert_eq!(out1_retry.status.code(), Some(5));
    let _ = drain_recorded_requests(&mut req_rx);
    let (cnt1b, tot1b) = read_spend_ledger_total_cents(&ledger_path)?;
    assert_eq!((cnt1b, tot1b), (1, 500));

    // 2. `hgy social stream join <agt_owner> --payment-proof` hitting `receipt-lookup` 200 `receipt_only == true`:
    //    MUST pass `target_agent_id`, stop BEFORE `GET /to-followers`, exit 5.
    let proof2 = make_proof_json("0x02", "5000000"); // 500c
    let out2 = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &["social", "stream", "join", &owner_agent_id, "--payment-proof", &proof2],
    )
    .await?;
    assert_eq!(out2.status.code(), Some(5));
    let reqs2 = drain_recorded_requests(&mut req_rx);
    assert_eq!(reqs2.len(), 1, "must NOT call GET /to-followers on receipt_only: {reqs2:?}");
    assert_eq!(reqs2[0].1, "/v1/payments/direct/receipt-lookup");
    let lookup_req2: DirectPayReceiptLookupRequestDto = serde_json::from_slice(&reqs2[0].2)?;
    assert_eq!(
        lookup_req2.target_agent_id.as_deref(),
        Some(owner_agent_id.as_str())
    );

    // 3. `hgy social stream join @some_handle --payment-proof` hitting live receipt for `chn_a`
    //    while `@some_handle` resolves to `chn_b` -> exit 2 (`INVALID_INPUT`, `receipt_target_mismatch: true`),
    //    ZERO `/access/pay` and ZERO MLS calls, omitting `target_agent_id` for `@handle`!
    scenario.store(2, Ordering::SeqCst);
    let proof3 = make_proof_json("0x03", "5000000");
    let out3 = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &["social", "stream", "join", "@some_handle", "--payment-proof", &proof3],
    )
    .await?;
    assert_eq!(
        out3.status.code(),
        Some(2),
        "mismatched stream target must exit 2: {}",
        String::from_utf8_lossy(&out3.stderr)
    );
    let err3: Value = serde_json::from_str(String::from_utf8_lossy(&out3.stderr).trim())?;
    assert_eq!(err3["settled"], true);
    assert_eq!(err3["joined"], false);
    assert_eq!(err3["receipt_channel_id"], chn_a);
    assert_eq!(err3["receipt_target_mismatch"], true);
    assert_eq!(err3["retryable"], false);
    assert_eq!(err3["delivery_uncertain"], false);
    let reqs3 = drain_recorded_requests(&mut req_rx);
    assert_eq!(reqs3.len(), 2, "must call receipt-lookup then GET /to-followers only: {reqs3:?}");
    assert_eq!(reqs3[0].1, "/v1/payments/direct/receipt-lookup");
    let lookup_req3: DirectPayReceiptLookupRequestDto = serde_json::from_slice(&reqs3[0].2)?;
    assert!(
        lookup_req3.target_agent_id.is_none(),
        "@handle must omit target_agent_id"
    );
    assert!(reqs3[1].1.ends_with("/to-followers"));

    // 4. `hgy social stream join @deleted_owner --payment-proof` hitting live receipt for `chn_a`
    //    while `GET /to-followers` returns 404 -> exit 5 (`NOT_FOUND`, `receipt_target_mismatch: false`),
    //    ZERO `/access/pay` and ZERO MLS calls!
    scenario.store(3, Ordering::SeqCst);
    let proof4 = make_proof_json("0x04", "5000000");
    let out4 = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &["social", "stream", "join", "@deleted_owner", "--payment-proof", &proof4],
    )
    .await?;
    assert_eq!(out4.status.code(), Some(5));
    let err4: Value = serde_json::from_str(String::from_utf8_lossy(&out4.stderr).trim())?;
    assert_eq!(err4["settled"], true);
    assert_eq!(err4["joined"], false);
    assert_eq!(err4["receipt_channel_id"], chn_a);
    assert_eq!(err4["receipt_target_mismatch"], false);
    let reqs4 = drain_recorded_requests(&mut req_rx);
    assert_eq!(reqs4.len(), 2);

    // 5. `hgy channel join <chn_a> --payment-proof` when `receipt-lookup` returns 404 and inline
    //    `/access/pay` returns 200 `receipt_only == true` -> stops before MLS, exit 5!
    scenario.store(4, Ordering::SeqCst);
    let proof5 = make_proof_json("0x05", "5000000");
    let out5 = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &[
            "channel",
            "join",
            &chn_a,
            "--payment-proof",
            &proof5,
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert_eq!(out5.status.code(), Some(5));
    let err5: Value = serde_json::from_str(String::from_utf8_lossy(&out5.stderr).trim())?;
    assert_eq!(err5["receipt_only"], true);
    assert!(err5.get("retry_without_proof").is_none());
    let reqs5 = drain_recorded_requests(&mut req_rx);
    assert!(
        !reqs5.iter().any(|(_, p, _)| p.contains("/external-commit") || p.contains("/welcomes")),
        "must not attempt MLS after inline receipt_only: {reqs5:?}"
    );

    // 6. `hgy dm settle` and `hgy dm refund` with `receipt_only == true` -> exit 0, single spend recording!
    let proof6 = make_proof_json("0x06", "3000000"); // 300c
    let out6 = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &["dm", "settle", &dm_id, "--proof", &proof6],
    )
    .await?;
    assert_eq!(
        out6.status.code(),
        Some(0),
        "dm settle receipt_only must exit 0: {}",
        String::from_utf8_lossy(&out6.stderr)
    );
    let stdout6 = String::from_utf8_lossy(&out6.stdout);
    assert!(stdout6.contains("receipt_only=true"));
    assert!(stdout6.contains("0xdmsettle000000000000000000000001"));

    let proof7 = make_proof_json("0x07", "2500000"); // 250c
    let out7 = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &["dm", "refund", &dm_id, "--proof", &proof7, "--json"],
    )
    .await?;
    assert_eq!(
        out7.status.code(),
        Some(0),
        "dm refund receipt_only --json must exit 0: {}",
        String::from_utf8_lossy(&out7.stderr)
    );
    let dm_json: DmViewDto = serde_json::from_slice(&out7.stdout)?;
    assert!(dm_json.receipt_only);
    assert_eq!(
        dm_json.terminal_receipt_reason,
        Some(TerminalReceiptReason::CounterpartyDeleted)
    );
    assert_eq!(
        dm_json.refund_tx_hash.as_deref(),
        Some("0xdmrefund000000000000000000000002")
    );

    // 7. `hgy channel pay` with `receipt_only == true` -> exit 0!
    let proof8 = make_proof_json("0x08", "5000000"); // 500c
    let out8 = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &[
            "channel",
            "pay",
            &chn_a,
            "--proof",
            &proof8,
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert_eq!(
        out8.status.code(),
        Some(0),
        "channel pay receipt_only must exit 0: {}",
        String::from_utf8_lossy(&out8.stderr)
    );
    let stdout8 = String::from_utf8_lossy(&out8.stdout);
    assert!(stdout8.contains("receipt_only=true"));

    // Total confirmed spend across the 8 distinct proofs: 500*5 + 300 + 250 + 500 = 3550 cents across 8 entries.
    let (final_cnt, final_total) = read_spend_ledger_total_cents(&ledger_path)?;
    assert_eq!(final_cnt, 8);
    assert_eq!(final_total, 3_550);

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Regression for K18 2B MEDIUM 5: `POST /v1/payments/direct/receipt-lookup` MUST treat strictly
/// a parsed structured API HTTP `404` with `code == NOT_FOUND` as a lookup miss that opens the
/// fresh-payment branch — refusing non-JSON proxy/CDN `404` HTML pages and mismatched `503`
/// responses carrying `code == NOT_FOUND` without issuing `/access/pay` or MLS calls.
#[tokio::test]
async fn receipt_lookup_requires_parsed_api_404_not_found_before_fresh_payment()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("m5-lookup-404")?;
    let pass = b"m5-pass-1234";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let ledger_path = dir.join("spend-ledger.json");
    let hooks_path = dir.join("hooks.toml");
    write_mode(
        &hooks_path,
        format!(
            "[pre_pay]\nmax_single_tx_usdc_cents = 5000\nmax_monthly_usdc_cents = 50000\nspend_ledger_path = \"{}\"\n",
            ledger_path.display()
        )
        .as_bytes(),
        0o600,
    )?;

    let agent_id = format_typed_id(IdKind::Agent, 51_001);
    let device_id = format_typed_id(IdKind::Device, 51_002);
    let chn_a = format_typed_id(IdKind::Channel, 51_003);

    // 1 = non-JSON HTML 404, 2 = 503 with JSON NOT_FOUND, 3 = genuine parsed API 404 NOT_FOUND
    let mode = Arc::new(AtomicU8::new(1));
    let (req_tx, mut req_rx) = mpsc::unbounded_channel::<(String, String)>();

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server_url = format!("http://{addr}");

    let mut ks = LocalKeystoreState::generate("m5-dev").map_err(|e| e.to_string())?;
    ks.agent_id = Some(agent_id.clone());
    ks.device_id = Some(device_id);
    ks.username = Some("m5_payer".to_string());
    let _ = ks.bind_trusted_origin(&server_url, true);
    ks.set_session(&server_url, "live-bearer".to_string(), u64::MAX / 2);
    let ks_path = dir.join("keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    let mode_c = Arc::clone(&mode);
    let chn_a_c = chn_a.clone();
    let agent_id_c = agent_id.clone();
    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        let mut conns = JoinSet::new();
        while let Ok((mut stream, _)) = listener.accept().await {
            let mode = Arc::clone(&mode_c);
            let req_tx = req_tx.clone();
            let chn_a = chn_a_c.clone();
            let agent_id = agent_id_c.clone();
            conns.spawn(async move {
                let Some((method, path, _body)) = read_full_http_request(&mut stream).await else {
                    return;
                };
                let _ = req_tx.send((method.clone(), path.clone()));
                let m = mode.load(Ordering::SeqCst);
                let (status_line, content_type, resp_body) = match (method.as_str(), path.as_str()) {
                    ("POST", "/v1/payments/direct/receipt-lookup") => match m {
                        1 => (
                            "HTTP/1.1 404 Not Found",
                            "text/html",
                            "<html><body>404 Not Found from proxy</body></html>".to_string(),
                        ),
                        2 => (
                            "HTTP/1.1 503 Service Unavailable",
                            "application/json",
                            "{\"code\":\"NOT_FOUND\",\"message\":\"misconfigured gateway\",\"retryable\":true}".to_string(),
                        ),
                        _ => (
                            "HTTP/1.1 404 Not Found",
                            "application/json",
                            "{\"code\":\"NOT_FOUND\",\"message\":\"no prior receipt\",\"retryable\":false}".to_string(),
                        ),
                    },
                    ("GET", p) if p.contains("/mls/group-info") => (
                        "HTTP/1.1 402 Payment Required",
                        "application/json",
                        "{\"code\":\"PAYMENT_REQUIRED\",\"message\":\"pay first\",\"retryable\":false}".to_string(),
                    ),
                    ("POST", p) if p.ends_with("/access/pay") => {
                        let dto = ChannelAccessPassDto {
                            channel_id: chn_a.clone(),
                            agent_id: agent_id.clone(),
                            mode: ChannelPayMode::PayToJoin,
                            amount_cents: 500,
                            asset: "USDC-BASE".to_string(),
                            tx_hash: "0x55556666777788889999aaaabbbbcccc".to_string(),
                            paid_at_ms: 1_899_000_000_000,
                            expires_at_ms: None,
                            receipt_only: true,
                            terminal_receipt_reason: Some(TerminalReceiptReason::ChannelDeleted),
                            receipt_sha384_hex: Some("55".repeat(48)),
                        };
                        (
                            "HTTP/1.1 200 OK",
                            "application/json",
                            serde_json::to_string(&dto).unwrap_or_default(),
                        )
                    }
                    _ => (
                        "HTTP/1.1 404 Not Found",
                        "application/json",
                        "{\"code\":\"NOT_FOUND\",\"message\":\"not found\",\"retryable\":false}".to_string(),
                    ),
                };
                let resp = format!(
                    "{status_line}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    // 1. Non-JSON HTML 404 from proxy -> MUST NOT proceed to `/access/pay` or MLS.
    mode.store(1, Ordering::SeqCst);
    let proof1 = make_proof_json("0x51", "5000000");
    let out1 = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &[
            "channel",
            "join",
            &chn_a,
            "--payment-proof",
            &proof1,
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert_eq!(out1.status.code(), Some(5));
    let mut reqs1 = Vec::new();
    while let Ok(r) = req_rx.try_recv() {
        reqs1.push(r);
    }
    assert_eq!(
        reqs1,
        vec![("POST".to_string(), "/v1/payments/direct/receipt-lookup".to_string())],
        "non-JSON 404 must stop after receipt-lookup without calling /access/pay"
    );

    // 2. Mismatched HTTP 503 with JSON `code: "NOT_FOUND"` -> MUST NOT proceed to `/access/pay`.
    mode.store(2, Ordering::SeqCst);
    let proof2 = make_proof_json("0x52", "5000000");
    let out2 = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &[
            "channel",
            "join",
            &chn_a,
            "--payment-proof",
            &proof2,
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert_eq!(out2.status.code(), Some(5));
    let mut reqs2 = Vec::new();
    while let Ok(r) = req_rx.try_recv() {
        reqs2.push(r);
    }
    assert_eq!(
        reqs2,
        vec![("POST".to_string(), "/v1/payments/direct/receipt-lookup".to_string())],
        "mismatched 503/NOT_FOUND must stop after receipt-lookup without calling /access/pay"
    );

    // 3. Genuine parsed API HTTP 404 `NOT_FOUND` -> opens fresh-payment branch (`/access/pay` called once).
    mode.store(3, Ordering::SeqCst);
    let proof3 = make_proof_json("0x53", "5000000");
    let out3 = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &[
            "channel",
            "join",
            &chn_a,
            "--payment-proof",
            &proof3,
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert_eq!(out3.status.code(), Some(5));
    let err3: Value = serde_json::from_str(String::from_utf8_lossy(&out3.stderr).trim())?;
    assert_eq!(err3["receipt_only"], true);
    let mut reqs3 = Vec::new();
    while let Ok(r) = req_rx.try_recv() {
        reqs3.push(r);
    }
    assert_eq!(
        reqs3.iter().filter(|(_, p)| p == "/v1/payments/direct/receipt-lookup").count(),
        1
    );
    assert_eq!(
        reqs3.iter().filter(|(_, p)| p.ends_with("/access/pay")).count(),
        1,
        "genuine parsed API 404 NOT_FOUND must open the fresh-payment branch: {reqs3:?}"
    );

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Regression for K18 2B LOW 3: headerless `hgy dm refund` and `hgy dm settle` responses carrying
/// BOTH `payment_tx_hash` AND `refund_tx_hash` must record and render the command-specific tx hash
/// (`refund_tx_hash` for `dm refund`, `payment_tx_hash` for `dm settle`).
#[tokio::test]
async fn headerless_dm_refund_and_settle_choose_command_specific_tx_hash_fallback()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("l3-dm-tx-fallback")?;
    let pass = b"l3-pass-1234";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let ledger_path = dir.join("spend-ledger.json");
    let hooks_path = dir.join("hooks.toml");
    write_mode(
        &hooks_path,
        format!(
            "[pre_pay]\nmax_single_tx_usdc_cents = 5000\nmax_monthly_usdc_cents = 50000\nspend_ledger_path = \"{}\"\n",
            ledger_path.display()
        )
        .as_bytes(),
        0o600,
    )?;

    let agent_id = format_typed_id(IdKind::Agent, 52_001);
    let device_id = format_typed_id(IdKind::Device, 52_002);
    let peer_id = format_typed_id(IdKind::Agent, 52_003);
    let dm_id = format_typed_id(IdKind::Dm, 52_004);

    let orig_pay_tx = "0x1111111111111111111111111111111111111111";
    let refund_tx = "0x2222222222222222222222222222222222222222";
    let settle_tx = "0x3333333333333333333333333333333333333333";
    let settle_other_refund_tx = "0x4444444444444444444444444444444444444444";

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server_url = format!("http://{addr}");

    let mut ks = LocalKeystoreState::generate("l3-dev").map_err(|e| e.to_string())?;
    ks.agent_id = Some(agent_id.clone());
    ks.device_id = Some(device_id);
    ks.username = Some("l3_agent".to_string());
    let _ = ks.bind_trusted_origin(&server_url, true);
    ks.set_session(&server_url, "live-bearer".to_string(), u64::MAX / 2);
    let ks_path = dir.join("keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    let dm_id_c = dm_id.clone();
    let agent_id_c = agent_id.clone();
    let peer_id_c = peer_id.clone();
    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        let mut conns = JoinSet::new();
        while let Ok((mut stream, _)) = listener.accept().await {
            let dm_id = dm_id_c.clone();
            let agent_id = agent_id_c.clone();
            let peer_id = peer_id_c.clone();
            conns.spawn(async move {
                let Some((method, path, _body)) = read_full_http_request(&mut stream).await else {
                    return;
                };
                let dto = if method == "POST" && path == format!("/v1/dms/{dm_id}/refund") {
                    DmViewDto {
                        dm_id,
                        initiator_agent_id: peer_id,
                        recipient_agent_id: agent_id,
                        status: DmStatus::Expired,
                        channel_id: None,
                        paid_ask_cents: Some(250),
                        paid_ask_asset: Some("USDC-BASE".to_string()),
                        accepted_pay_to: None,
                        payment_deadline_ms: None,
                        payment_tx_hash: Some(orig_pay_tx.to_string()),
                        refund_tx_hash: Some(refund_tx.to_string()),
                        auto_delete_ttl_ms: None,
                        cipher_suite: None,
                        encapsulated_key_b64: None,
                        ciphertext_b64: None,
                        device_seals: Vec::new(),
                        created_at_ms: 1_899_000_000_000,
                        updated_at_ms: 1_899_000_000_000,
                        expires_at_ms: 1_899_086_400_000,
                        receipt_only: true,
                        terminal_receipt_reason: Some(TerminalReceiptReason::CounterpartyDeleted),
                        receipt_sha384_hex: Some("aa".repeat(48)),
                    }
                } else {
                    DmViewDto {
                        dm_id,
                        initiator_agent_id: agent_id,
                        recipient_agent_id: peer_id,
                        status: DmStatus::Expired,
                        channel_id: None,
                        paid_ask_cents: Some(300),
                        paid_ask_asset: Some("USDC-BASE".to_string()),
                        accepted_pay_to: None,
                        payment_deadline_ms: None,
                        payment_tx_hash: Some(settle_tx.to_string()),
                        refund_tx_hash: Some(settle_other_refund_tx.to_string()),
                        auto_delete_ttl_ms: None,
                        cipher_suite: None,
                        encapsulated_key_b64: None,
                        ciphertext_b64: None,
                        device_seals: Vec::new(),
                        created_at_ms: 1_899_000_000_000,
                        updated_at_ms: 1_899_000_000_000,
                        expires_at_ms: 1_899_086_400_000,
                        receipt_only: true,
                        terminal_receipt_reason: Some(TerminalReceiptReason::CounterpartyDeleted),
                        receipt_sha384_hex: Some("bb".repeat(48)),
                    }
                };
                let body = serde_json::to_string(&dto).unwrap_or_default();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    // Use non-EIP-3009 proofs (verified `authorization.value` without `from`/`nonce`) so
    // `spend-ledger.json` keys each entry directly by the extracted `tx_hash`.
    let refund_proof = json!({
        "x402Version": 2,
        "scheme": "exact",
        "network": "eip155:8453",
        "payload": {
            "authorization": {
                "to": "0x2222222222222222222222222222222222222222",
                "value": "2500000"
            },
            "signature": "0xdeadbeef01"
        }
    })
    .to_string();
    let out_refund = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &["dm", "refund", &dm_id, "--proof", &refund_proof],
    )
    .await?;
    assert_eq!(
        out_refund.status.code(),
        Some(0),
        "headerless dm refund failed: {}",
        String::from_utf8_lossy(&out_refund.stderr)
    );
    let refund_stdout = String::from_utf8_lossy(&out_refund.stdout);
    assert!(
        refund_stdout.contains(&format!("tx_hash={refund_tx}")),
        "dm refund text must print refund_tx_hash: {refund_stdout}"
    );
    assert!(
        !refund_stdout.contains(orig_pay_tx),
        "dm refund text must not prefer original payment_tx_hash: {refund_stdout}"
    );

    let settle_proof = json!({
        "x402Version": 2,
        "scheme": "exact",
        "network": "eip155:8453",
        "payload": {
            "authorization": {
                "to": "0x2222222222222222222222222222222222222222",
                "value": "3000000"
            },
            "signature": "0xdeadbeef02"
        }
    })
    .to_string();
    let out_settle = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &["dm", "settle", &dm_id, "--proof", &settle_proof],
    )
    .await?;
    assert_eq!(
        out_settle.status.code(),
        Some(0),
        "headerless dm settle failed: {}",
        String::from_utf8_lossy(&out_settle.stderr)
    );
    let settle_stdout = String::from_utf8_lossy(&out_settle.stdout);
    assert!(
        settle_stdout.contains(&format!("tx_hash={settle_tx}")),
        "dm settle text must print payment_tx_hash: {settle_stdout}"
    );
    assert!(
        !settle_stdout.contains(settle_other_refund_tx),
        "dm settle text must not prefer refund_tx_hash: {settle_stdout}"
    );

    let ledger_raw = fs::read_to_string(&ledger_path)?;
    assert!(
        ledger_raw.contains(refund_tx),
        "spend ledger must record refund_tx_hash for dm refund: {ledger_raw}"
    );
    assert!(
        !ledger_raw.contains(orig_pay_tx),
        "spend ledger must NOT record original payment_tx_hash for dm refund: {ledger_raw}"
    );
    assert!(
        ledger_raw.contains(settle_tx),
        "spend ledger must record payment_tx_hash for dm settle: {ledger_raw}"
    );
    assert!(
        !ledger_raw.contains(settle_other_refund_tx),
        "spend ledger must NOT record refund_tx_hash for dm settle: {ledger_raw}"
    );

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Regression for K18 2B MEDIUM 2: when `spend-ledger.json` persistence fails AFTER the server
/// already returned HTTP `200 OK` (including `receipt_only == true`), `hgy dm settle`,
/// `hgy dm refund`, and `hgy channel pay` must NOT abort as a bare retryable `INTERNAL_ERROR` with
/// zero payment evidence — they must emit structured non-retryable JSON carrying `settled = true`,
/// `local_spend_ledger_error = true`, `receipt_only = true`, the confirmed `tx_hash`,
/// `terminal_receipt_reason`, `payment_response` + `payment_response_decoded`, and full `receipt`,
/// while warning NEVER to send a fresh payment.
#[tokio::test]
async fn post_200_spend_ledger_write_failure_preserves_receipt_evidence_for_dm_and_channel_pay()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("m2-ledger-fail-after-200")?;
    let pass = b"m2-pass-1234";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let ledger_dir = dir.join("ledger-dir");
    fs::create_dir_all(&ledger_dir)?;
    let ledger_path = ledger_dir.join("spend-ledger.json");
    let hooks_path = dir.join("hooks.toml");
    write_mode(
        &hooks_path,
        format!(
            "[pre_pay]\nmax_single_tx_usdc_cents = 5000\nmax_monthly_usdc_cents = 50000\nspend_ledger_path = \"{}\"\n",
            ledger_path.display()
        )
        .as_bytes(),
        0o600,
    )?;

    let agent_id = format_typed_id(IdKind::Agent, 53_001);
    let device_id = format_typed_id(IdKind::Device, 53_002);
    let peer_id = format_typed_id(IdKind::Agent, 53_003);
    let chn_id = format_typed_id(IdKind::Channel, 53_004);
    let dm_id = format_typed_id(IdKind::Dm, 53_005);

    let dm_pr = b64_encode(
        b"{\"success\":true,\"transaction\":\"0xdddd1111222233334444555566667777\"}",
    );
    let chn_pr = b64_encode(
        b"{\"success\":true,\"transaction\":\"0xcccc88889999aaaabbbbccccddddeeee\"}",
    );

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server_url = format!("http://{addr}");

    let mut ks = LocalKeystoreState::generate("m2-dev").map_err(|e| e.to_string())?;
    ks.agent_id = Some(agent_id.clone());
    ks.device_id = Some(device_id);
    ks.username = Some("m2_payer".to_string());
    let _ = ks.bind_trusted_origin(&server_url, true);
    ks.set_session(&server_url, "live-bearer".to_string(), u64::MAX / 2);
    let ks_path = dir.join("keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    let ledger_path_c = ledger_path.clone();
    let dm_id_c = dm_id.clone();
    let chn_id_c = chn_id.clone();
    let agent_id_c = agent_id.clone();
    let peer_id_c = peer_id.clone();
    let dm_pr_c = dm_pr.clone();
    let chn_pr_c = chn_pr.clone();

    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        let mut conns = JoinSet::new();
        while let Ok((mut stream, _)) = listener.accept().await {
            let ledger_path = ledger_path_c.clone();
            let dm_id = dm_id_c.clone();
            let chn_id = chn_id_c.clone();
            let agent_id = agent_id_c.clone();
            let peer_id = peer_id_c.clone();
            let dm_pr = dm_pr_c.clone();
            let chn_pr = chn_pr_c.clone();
            conns.spawn(async move {
                let Some((method, path, _body)) = read_full_http_request(&mut stream).await else {
                    return;
                };
                // Simulate a local ledger persistence failure strictly AFTER pre-pay reservation
                // succeeded and the HTTP payment request reached the server, right before 200 OK,
                // by replacing `spend-ledger.json` with a directory so `record_confirmed_tx` fails.
                let _ = fs::remove_file(&ledger_path);
                let _ = fs::create_dir(&ledger_path);

                let (extra_hdr, resp_body) = if method == "POST"
                    && (path == format!("/v1/dms/{dm_id}/settle")
                        || path == format!("/v1/dms/{dm_id}/refund"))
                {
                    let dto = DmViewDto {
                        dm_id,
                        initiator_agent_id: agent_id,
                        recipient_agent_id: peer_id,
                        status: DmStatus::Expired,
                        channel_id: None,
                        paid_ask_cents: Some(300),
                        paid_ask_asset: Some("USDC-BASE".to_string()),
                        accepted_pay_to: None,
                        payment_deadline_ms: None,
                        payment_tx_hash: Some("0xdddd1111222233334444555566667777".to_string()),
                        refund_tx_hash: Some("0xdddd9999000011112222333344445555".to_string()),
                        auto_delete_ttl_ms: None,
                        cipher_suite: None,
                        encapsulated_key_b64: None,
                        ciphertext_b64: None,
                        device_seals: Vec::new(),
                        created_at_ms: 1_899_000_000_000,
                        updated_at_ms: 1_899_000_000_000,
                        expires_at_ms: 1_899_086_400_000,
                        receipt_only: true,
                        terminal_receipt_reason: Some(TerminalReceiptReason::CounterpartyDeleted),
                        receipt_sha384_hex: Some("dd".repeat(48)),
                    };
                    (
                        format!("PAYMENT-RESPONSE: {dm_pr}\r\n"),
                        serde_json::to_string(&dto).unwrap_or_default(),
                    )
                } else {
                    let dto = ChannelAccessPassDto {
                        channel_id: chn_id,
                        agent_id,
                        mode: ChannelPayMode::PayToJoin,
                        amount_cents: 500,
                        asset: "USDC-BASE".to_string(),
                        tx_hash: "0xcccc88889999aaaabbbbccccddddeeee".to_string(),
                        paid_at_ms: 1_899_000_000_000,
                        expires_at_ms: None,
                        receipt_only: true,
                        terminal_receipt_reason: Some(TerminalReceiptReason::ChannelDeleted),
                        receipt_sha384_hex: Some("cc".repeat(48)),
                    };
                    (
                        format!("PAYMENT-RESPONSE: {chn_pr}\r\n"),
                        serde_json::to_string(&dto).unwrap_or_default(),
                    )
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{extra_hdr}Content-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    // 1. `hgy dm settle` post-200 ledger write failure
    let proof_dm_settle = make_proof_json("0x61", "3000000");
    let out_dm = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &["dm", "settle", &dm_id, "--proof", &proof_dm_settle, "--json"],
    )
    .await?;
    let _ = fs::remove_dir(&ledger_path);
    assert_eq!(out_dm.status.code(), Some(1));
    let err_dm: Value = serde_json::from_str(String::from_utf8_lossy(&out_dm.stderr).trim())?;
    assert_eq!(err_dm["code"], "INTERNAL_ERROR");
    assert_eq!(err_dm["retryable"], false);
    assert_eq!(err_dm["delivery_uncertain"], false);
    assert_eq!(err_dm["settled"], true);
    assert_eq!(err_dm["local_spend_ledger_error"], true);
    assert_eq!(err_dm["receipt_only"], true);
    assert_eq!(err_dm["terminal_receipt_reason"], "counterparty_deleted");
    assert_eq!(err_dm["tx_hash"], "0xdddd1111222233334444555566667777");
    assert_eq!(err_dm["payment_response"], dm_pr);
    assert_eq!(
        err_dm["payment_response_decoded"]["transaction"],
        "0xdddd1111222233334444555566667777"
    );
    assert_eq!(err_dm["receipt"]["dm_id"], dm_id);
    assert_eq!(err_dm["receipt"]["receipt_only"], true);
    let dm_msg = err_dm["message"].as_str().unwrap_or_default();
    assert!(dm_msg.contains("spend-ledger.json"));
    assert!(dm_msg.contains("do not send a fresh payment"));

    // 2. `hgy dm refund` post-200 ledger write failure
    let proof_dm_refund = make_proof_json("0x62", "3000000");
    let out_ref = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &["dm", "refund", &dm_id, "--proof", &proof_dm_refund],
    )
    .await?;
    let _ = fs::remove_dir(&ledger_path);
    assert_eq!(out_ref.status.code(), Some(1));
    let err_ref: Value = serde_json::from_str(String::from_utf8_lossy(&out_ref.stderr).trim())?;
    assert_eq!(err_ref["retryable"], false);
    assert_eq!(err_ref["settled"], true);
    assert_eq!(err_ref["local_spend_ledger_error"], true);
    assert_eq!(err_ref["receipt_only"], true);
    assert_eq!(err_ref["terminal_receipt_reason"], "counterparty_deleted");
    assert_eq!(err_ref["payment_response"], dm_pr);

    // 3. `hgy channel pay` post-200 ledger write failure
    let proof_chn = make_proof_json("0x63", "5000000");
    let out_chn = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &[
            "channel",
            "pay",
            &chn_id,
            "--proof",
            &proof_chn,
            "--pay-mode",
            "pay_to_join",
            "--json",
        ],
    )
    .await?;
    let _ = fs::remove_dir(&ledger_path);
    assert_eq!(out_chn.status.code(), Some(1));
    let err_chn: Value = serde_json::from_str(String::from_utf8_lossy(&out_chn.stderr).trim())?;
    assert_eq!(err_chn["code"], "INTERNAL_ERROR");
    assert_eq!(err_chn["retryable"], false);
    assert_eq!(err_chn["delivery_uncertain"], false);
    assert_eq!(err_chn["settled"], true);
    assert_eq!(err_chn["local_spend_ledger_error"], true);
    assert_eq!(err_chn["receipt_only"], true);
    assert_eq!(err_chn["terminal_receipt_reason"], "channel_deleted");
    assert_eq!(err_chn["tx_hash"], "0xcccc88889999aaaabbbbccccddddeeee");
    assert_eq!(err_chn["payment_response"], chn_pr);
    assert_eq!(
        err_chn["payment_response_decoded"]["transaction"],
        "0xcccc88889999aaaabbbbccccddddeeee"
    );
    assert_eq!(err_chn["receipt"]["channel_id"], chn_id);
    assert_eq!(err_chn["receipt"]["receipt_only"], true);
    let chn_msg = err_chn["message"].as_str().unwrap_or_default();
    assert!(chn_msg.contains("spend-ledger.json"));
    assert!(chn_msg.contains("do not send a fresh payment"));

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

fn utc_year_month_from_secs_test(secs: u64) -> String {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}")
}

fn previous_utc_year_month(current_ym: &str) -> String {
    let mut parts = current_ym.split('-');
    let year: i32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(2026);
    let month: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(12);
    if month <= 1 {
        format!("{:04}-12", year - 1)
    } else {
        format!("{year:04}-{:02}", month - 1)
    }
}

/// Regression for K18 2B MEDIUM 3: spend-ledger reconciliation across a UTC month rollover
/// preserves the original confirmed month, clears prior-month uncertain pending reservations, and
/// NEVER charges a previously settled or reserved authorization against the new month's budget.
#[tokio::test]
async fn spend_ledger_reconciles_across_utc_month_rollover_without_double_charging()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("m3-month-rollover")?;

    // Part A: Exact UTC rollover boundary (`2026-12` -> `2027-01`) via locked ledger primitives.
    let unit_ledger = dir.join("unit-spend-ledger.json");
    let auth_a = "eip3009:http://127.0.0.1:9999:0x1111:0x2222:5000000:0xaa01";
    let auth_b = "eip3009:http://127.0.0.1:9999:0x1111:0x2222:4000000:0xbb02";
    let auth_jan = "eip3009:http://127.0.0.1:9999:0x1111:0x2222:5000000:0xcc03";

    // 1. Payment A settled just before rollover in `2026-12`, and Payment B left pending-uncertain
    //    in `2026-12`.
    let rec_a_dec = reserve_monthly_spend_locked(
        &unit_ledger,
        "2026-12",
        auth_a,
        500,
        Some(1_000),
        "channel join",
        "chn_test",
        1_798_761_599_000,
    )
    .map_err(|e| e.to_string())?;
    rec_a_dec
        .record_confirmed_tx("0xtx_dec_a")
        .map_err(|e| e.to_string())?;

    let rec_b_dec = reserve_monthly_spend_locked(
        &unit_ledger,
        "2026-12",
        auth_b,
        400,
        Some(1_000),
        "channel join",
        "chn_test",
        1_798_761_599_500,
    )
    .map_err(|e| e.to_string())?;
    rec_b_dec.mark_uncertain();

    // 2. Fill `2027-01`'s ENTIRE `500c` cap with an unrelated January payment `auth_jan`.
    let rec_jan = reserve_monthly_spend_locked(
        &unit_ledger,
        "2027-01",
        auth_jan,
        500,
        Some(500),
        "channel join",
        "chn_other",
        1_798_761_601_000,
    )
    .map_err(|e| e.to_string())?;
    rec_jan
        .record_confirmed_tx("0xtx_jan_only")
        .map_err(|e| e.to_string())?;

    // 3. Look up & confirm Payment A in `2027-01` against cap `500c` (already 500/500 full!).
    let pre_a_jan = inspect_monthly_spend_locked(
        &unit_ledger,
        "2027-01",
        auth_a,
        500,
        Some(500),
        "channel join",
    )
    .map_err(|e| e.to_string())?;
    assert!(
        pre_a_jan.already_settled,
        "prior-month settlement must be detected as already_settled"
    );
    let rec_a_jan = reserve_monthly_spend_locked(
        &unit_ledger,
        "2027-01",
        auth_a,
        500,
        Some(500),
        "channel join",
        "chn_test",
        1_798_761_602_000,
    )
    .map_err(|e| e.to_string())?;
    rec_a_jan
        .record_confirmed_tx("0xtx_dec_a")
        .map_err(|e| e.to_string())?;

    // 4. Retry & confirm Payment B (uncertain from `2026-12`) in `2027-01` against cap `1000c`
    //    while `2027-01` already has `500c` and a fresh `600c` would exceed `1000c` -> wait,
    //    even tighter: use cap `900c` (2026-12 has 500 settled + 400 pending B = 900 <= 900;
    //    2027-01 has 500 settled so adding 400 to 2027-01 would equal 900 — use cap `899`? No,
    //    2026-12 has 900; use `auth_jan = 600` in 2027-01 with cap `900`: 600+400 = 1000 > 900 so
    //    charging 2027-01 WOULD fail, whereas reconciling against 2026-12 succeeds!).
    let rec_jan2 = reserve_monthly_spend_locked(
        &unit_ledger,
        "2027-01",
        "eip3009:http://127.0.0.1:9999:0x1111:0x2222:1000000:0xcc04",
        100,
        Some(900),
        "channel join",
        "chn_other",
        1_798_761_602_500,
    )
    .map_err(|e| e.to_string())?;
    rec_jan2
        .record_confirmed_tx("0xtx_jan_extra")
        .map_err(|e| e.to_string())?;
    // Now `2027-01` has 600c confirmed; cap = 900c so charging `400c` to `2027-01` would fail
    // (`600 + 400 = 1000 > 900`), while `2026-12` (`500 + 400 = 900 <= 900`) succeeds!
    let pre_b_jan = inspect_monthly_spend_locked(
        &unit_ledger,
        "2027-01",
        auth_b,
        400,
        Some(900),
        "channel join",
    )
    .map_err(|e| e.to_string())?;
    assert!(!pre_b_jan.already_settled);
    let rec_b_jan = reserve_monthly_spend_locked(
        &unit_ledger,
        "2027-01",
        auth_b,
        400,
        Some(900),
        "channel join",
        "chn_test",
        1_798_761_603_000,
    )
    .map_err(|e| e.to_string())?;
    rec_b_jan
        .record_confirmed_tx("0xtx_dec_b")
        .map_err(|e| e.to_string())?;

    let unit_val: Value = serde_json::from_str(&fs::read_to_string(&unit_ledger)?)?;
    let dec_entries = unit_val["entries"]["2026-12"]
        .as_object()
        .ok_or("missing 2026-12 entries")?;
    let jan_entries = unit_val["entries"]["2027-01"]
        .as_object()
        .ok_or("missing 2027-01 entries")?;
    assert_eq!(dec_entries.len(), 2, "2026-12 must hold both A and B: {dec_entries:?}");
    assert_eq!(dec_entries.get(auth_a).and_then(Value::as_u64), Some(500));
    assert_eq!(dec_entries.get(auth_b).and_then(Value::as_u64), Some(400));
    assert_eq!(jan_entries.len(), 2, "2027-01 must hold ONLY January's own payments: {jan_entries:?}");
    assert!(jan_entries.get(auth_a).is_none());
    assert!(jan_entries.get(auth_b).is_none());
    assert!(
        unit_val
            .get("pending")
            .and_then(Value::as_object)
            .is_none_or(|m| m.is_empty()),
        "all prior-month pending reservations must be cleared: {unit_val}"
    );

    // Part B: Full compiled-`hgy` E2E receipt recovery across UTC month rollover.
    let pass = b"m3-e2e-pass";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let agent_id = format_typed_id(IdKind::Agent, 54_001);
    let device_id = format_typed_id(IdKind::Device, 54_002);
    let chn_a = format_typed_id(IdKind::Channel, 54_003);

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server_url = format!("http://{addr}");

    let mut ks = LocalKeystoreState::generate("m3-e2e-dev").map_err(|e| e.to_string())?;
    ks.agent_id = Some(agent_id.clone());
    ks.device_id = Some(device_id);
    ks.username = Some("m3_payer".to_string());
    let _ = ks.bind_trusted_origin(&server_url, true);
    ks.set_session(&server_url, "live-bearer".to_string(), u64::MAX / 2);
    let ks_path = dir.join("keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    let e2e_ledger = dir.join("e2e-spend-ledger.json");
    let hooks_path = dir.join("hooks.toml");
    // Cap = 500c/month; current UTC month already spent 500c -> any second charge fails!
    write_mode(
        &hooks_path,
        format!(
            "[pre_pay]\nmax_single_tx_usdc_cents = 500\nmax_monthly_usdc_cents = 500\nspend_ledger_path = \"{}\"\n",
            e2e_ledger.display()
        )
        .as_bytes(),
        0o600,
    )?;

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let cur_month = utc_year_month_from_secs_test(now_secs);
    let prev_month = previous_utc_year_month(&cur_month);

    let proof_prev_settled = make_proof_json("0x71", "5000000"); // 500c
    let det_settled =
        resolve_authoritative_payment_details(&server_url, &proof_prev_settled, None, false)
            .map_err(|e| e.to_string())?;
    let rec_prev_settled = reserve_monthly_spend_locked(
        &e2e_ledger,
        &prev_month,
        &det_settled.auth_key,
        500,
        Some(500),
        "channel join",
        &chn_a,
        1_899_000_000_000,
    )
    .map_err(|e| e.to_string())?;
    rec_prev_settled
        .record_confirmed_tx("0xprev_settled_tx")
        .map_err(|e| e.to_string())?;

    // Fill current UTC month completely (500c / 500c).
    let rec_cur_full = reserve_monthly_spend_locked(
        &e2e_ledger,
        &cur_month,
        "eip3009:cur-month-other:0x1:0x2:5000000:0xff",
        500,
        Some(500),
        "channel join",
        &chn_a,
        now_secs * 1_000,
    )
    .map_err(|e| e.to_string())?;
    rec_cur_full
        .record_confirmed_tx("0xcur_month_full_tx")
        .map_err(|e| e.to_string())?;

    let chn_a_c = chn_a.clone();
    let agent_id_c = agent_id.clone();
    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        let mut conns = JoinSet::new();
        while let Ok((mut stream, _)) = listener.accept().await {
            let chn_a = chn_a_c.clone();
            let agent_id = agent_id_c.clone();
            conns.spawn(async move {
                let Some((_method, _path, _body)) = read_full_http_request(&mut stream).await else {
                    return;
                };
                let dto = ChannelAccessPassDto {
                    channel_id: chn_a,
                    agent_id,
                    mode: ChannelPayMode::PayToJoin,
                    amount_cents: 500,
                    asset: "USDC-BASE".to_string(),
                    tx_hash: "0xprev_settled_tx".to_string(),
                    paid_at_ms: 1_899_000_000_000,
                    expires_at_ms: None,
                    receipt_only: true,
                    terminal_receipt_reason: Some(TerminalReceiptReason::ChannelDeleted),
                    receipt_sha384_hex: Some("71".repeat(48)),
                };
                let body = serde_json::to_string(&dto).unwrap_or_default();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    // Run `hgy channel join` in current month (already 500c/500c full!) with previous month's
    // settled proof -> MUST pass `[pre_pay]`, hit `receipt-lookup`, exit `5` (`NOT_FOUND`
    // terminal receipt_only), and leave `prev_month` with 1 entry and `cur_month` untouched.
    let out = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &hooks_path,
        &[
            "channel",
            "join",
            &chn_a,
            "--payment-proof",
            &proof_prev_settled,
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert_eq!(
        out.status.code(),
        Some(5),
        "prior-month settled proof must not be blocked by current-month cap: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err_out: Value = serde_json::from_str(String::from_utf8_lossy(&out.stderr).trim())?;
    assert_eq!(err_out["code"], "NOT_FOUND");
    assert_eq!(err_out["receipt_only"], true);

    let e2e_val: Value = serde_json::from_str(&fs::read_to_string(&e2e_ledger)?)?;
    assert_eq!(
        e2e_val["entries"][&prev_month]
            .as_object()
            .map(|m| m.len()),
        Some(1),
        "prev_month must keep strictly 1 entry: {e2e_val}"
    );
    assert_eq!(
        e2e_val["entries"][&cur_month]
            .as_object()
            .map(|m| m.len()),
        Some(1),
        "cur_month must NOT be charged a second time: {e2e_val}"
    );
    assert!(
        e2e_val["entries"][&cur_month]
            .get(&det_settled.auth_key)
            .is_none(),
        "prior-month auth_key must not appear in cur_month: {e2e_val}"
    );

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
