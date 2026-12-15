//! End-to-end cryptographic and filesystem-isolation tests for `hgy account delete` against a
//! strict in-process loopback HTTP mock server verifying every ML-DSA-87 Root signature via
//! `bba-crypto`:
//! - Refusal of `--email`, `--yes`, `-y`, `--receipt`, insecure/symlink/oversized `--email-file`,
//!   and conflicting flags (exit `2`).
//! - `--dry-run` / `--status` (`GET /v1/agents/me/delete`).
//! - Step 1 `/request` (`200 OK` AND `202 Accepted` stdout+stderr timeout note), Step 2 `/confirm`
//!   (`200 OK` AND `503` structured `notice_pending` JSON error exit `1`), and `--retry-notice`
//!   (for both `notice_pending` and `pending_quarantined_after_restore`).
//! - Bearer and accountless (`--agent --generation --root-seed-file`) `--cancel` with optional
//!   email input.
//! - `--wipe-local`: verified ML-DSA-87 deletion receipt (`GET /v1/webhooks/signing-key` +
//!   `POST /v1/agents/{id}/deletion-receipt`), `404` exit `5` (no wipe), tampered sig exit `3` (no
//!   wipe), `--force-unverified --confirm-username`, selected-path owner verification, shared
//!   `watch-dlq.jsonl` selective line removal preserving foreign accounts, foreign file skipping,
//!   and strict preservation of `spend-ledger.json` and `hooks.toml`.

use bba_cli::hooks_state::{WatchDlqEntry, WatchDlqEntryKind, append_watch_dlq_entry};
use bba_cli::keystore::{LocalKeystoreState, save_keystore, write_root_backup_file};
use bba_cli::mls_state::{LocalMlsStateV1, acquire_mls_state_lock, save_mls_state_locked};
use bba_crypto::{
    AccountDeletionReceiptV1SignInput, RootIdentity, account_delete_token_sha384,
    canonical_account_delete_cancel_v2_bytes, canonical_account_delete_confirm_v2_bytes,
    canonical_account_delete_request_v2_bytes, canonical_account_delete_retry_notice_v2_bytes,
    canonical_account_deletion_receipt_request_v1_bytes, canonical_account_deletion_receipt_v1_bytes,
    verify_ml_dsa_87,
};
use bba_proto::{
    AccountDeletionReceiptDto, AccountDeletionReceiptRequestDto, AccountDeletionReceiptState,
    AccountDeletionState, AccountDeletionStatusDto, CancelAccountDeletionRequestDto,
    CancelAccountDeletionResponseDto, CipherSuiteId, ConfirmAccountDeletionRequestDto, IdKind,
    RequestAccountDeletionRequestDto, RequestAccountDeletionResponseDto,
    RetryAccountDeletionNoticeRequestDto, WebhookPublicKeyDto, WebhookSigningKeysResponseDto,
    WipeLocalAccountMode, WipeLocalAccountResultDto, b64_decode, b64_encode, format_typed_id,
    parse_deletion_generation,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::task::JoinSet;

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "bba-acct-cli-{label}-{}-{nanos}",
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

async fn run_hgy_with_stdin(
    home: &Path,
    server_url: &str,
    keystore: Option<&Path>,
    pass_file: Option<&Path>,
    extra_env: &[(&str, &str)],
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
) -> std::io::Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
    cmd.args(args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_SERVER", server_url)
        .stdin(if stdin_bytes.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(ks) = keystore {
        cmd.env("HGY_KEYSTORE", ks);
    }
    if let Some(pf) = pass_file {
        cmd.env("HGY_PASSPHRASE_FILE", pf);
    }
    for &(k, v) in extra_env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn()?;
    if let Some(bytes) = stdin_bytes
        && let Some(mut stdin) = child.stdin.take()
    {
        stdin.write_all(bytes).await?;
        drop(stdin);
    }
    child.wait_with_output().await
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

#[derive(Clone)]
struct MockControl {
    /// 0 = 200 OK, 1 = 202 Accepted
    request_mode: Arc<AtomicU8>,
    /// 0 = 200 OK, 1 = 503 notice_pending
    confirm_mode: Arc<AtomicU8>,
    /// 0 = Active, 1 = NoticePending, 2 = PendingQuarantinedAfterRestore
    status_mode: Arc<AtomicU8>,
    /// 0 = valid signed receipt, 1 = 404, 2 = tampered signature
    receipt_mode: Arc<AtomicU8>,
}

async fn spawn_account_delete_mock(
    agent_raw: u64,
    agent_id: String,
    username: String,
    root_pk: Vec<u8>,
) -> Result<(String, MockControl, JoinSet<()>), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server_url = format!("http://{addr}");
    let webhook_signer = RootIdentity::generate().map_err(|e| e.to_string())?;
    let webhook_pk_b64 = b64_encode(webhook_signer.public_key_bytes());
    let webhook_key_id = "whk-test-v1".to_string();
    let webhook_signer = Arc::new(webhook_signer);

    let ctrl = MockControl {
        request_mode: Arc::new(AtomicU8::new(0)),
        confirm_mode: Arc::new(AtomicU8::new(0)),
        status_mode: Arc::new(AtomicU8::new(0)),
        receipt_mode: Arc::new(AtomicU8::new(0)),
    };

    let ctrl_c = ctrl.clone();
    let srv_origin = server_url.clone();
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        let mut conns = JoinSet::new();
        while let Ok((mut stream, _)) = listener.accept().await {
            let ctrl = ctrl_c.clone();
            let agent_id = agent_id.clone();
            let username = username.clone();
            let root_pk = root_pk.clone();
            let srv_origin = srv_origin.clone();
            let webhook_signer = Arc::clone(&webhook_signer);
            let webhook_pk_b64 = webhook_pk_b64.clone();
            let webhook_key_id = webhook_key_id.clone();

            conns.spawn(async move {
                let Some((method, path, body)) = read_full_http_request(&mut stream).await else {
                    return;
                };
                let (status_line, resp_body) = match (method.as_str(), path.as_str()) {
                    ("GET", "/v1/agents/me/delete") => {
                        let (state, del_gen, sched_ms, planned_ms) =
                            match ctrl.status_mode.load(Ordering::SeqCst) {
                                1 => (
                                    AccountDeletionState::NoticePending,
                                    Some("7".to_string()),
                                    None,
                                    Some(1_900_000_000_000),
                                ),
                                2 => (
                                    AccountDeletionState::PendingQuarantinedAfterRestore,
                                    Some("7".to_string()),
                                    Some(1_899_000_000_000),
                                    None,
                                ),
                                _ => (AccountDeletionState::Active, None, None, None),
                            };
                        let dto = AccountDeletionStatusDto {
                            state,
                            agent_id: agent_id.clone(),
                            username: Some(username.clone()),
                            grace_period_days: 7,
                            deletion_generation: del_gen,
                            scheduled_at_ms: sched_ms,
                            execute_after_ms: None,
                            planned_execute_after_ms: planned_ms,
                            trigger: None,
                            deferred_until_ms: None,
                            deferral_reason: None,
                            blocking_reasons: Vec::new(),
                            impact: Default::default(),
                        };
                        (
                            "HTTP/1.1 200 OK",
                            serde_json::to_string(&dto).unwrap_or_default(),
                        )
                    }
                    ("POST", "/v1/agents/me/delete/request") => {
                        let parsed = serde_json::from_slice::<RequestAccountDeletionRequestDto>(&body);
                        match parsed {
                            Ok(req) => {
                                let nonce = b64_decode(&req.client_nonce_b64).unwrap_or_default();
                                let sig = b64_decode(&req.signature_b64).unwrap_or_default();
                                let canonical = canonical_account_delete_request_v2_bytes(
                                    req.signature_suite,
                                    agent_raw,
                                    &req.confirm_username,
                                    &req.email,
                                    req.signed_at_ms,
                                    &nonce,
                                );
                                if verify_ml_dsa_87(&root_pk, &canonical, &sig).is_err() {
                                    (
                                        "HTTP/1.1 401 Unauthorized",
                                        "{\"code\":\"INVALID_SIGNATURE\",\"message\":\"bad request sig\",\"retryable\":false}".to_string(),
                                    )
                                } else {
                                    let dto = RequestAccountDeletionResponseDto {
                                        deletion_token: "b".repeat(64),
                                        deletion_generation: "7".to_string(),
                                        expires_at_ms: 1_900_000_900_000,
                                        grace_period_days: 7,
                                    };
                                    let status = if ctrl.request_mode.load(Ordering::SeqCst) == 1 {
                                        "HTTP/1.1 202 Accepted"
                                    } else {
                                        "HTTP/1.1 200 OK"
                                    };
                                    (status, serde_json::to_string(&dto).unwrap_or_default())
                                }
                            }
                            Err(_) => (
                                "HTTP/1.1 400 Bad Request",
                                "{\"code\":\"INVALID_INPUT\",\"message\":\"bad json\",\"retryable\":false}".to_string(),
                            ),
                        }
                    }
                    ("POST", "/v1/agents/me/delete/confirm") => {
                        let parsed =
                            serde_json::from_slice::<ConfirmAccountDeletionRequestDto>(&body);
                        match parsed {
                            Ok(req) => {
                                let nonce = b64_decode(&req.client_nonce_b64).unwrap_or_default();
                                let sig = b64_decode(&req.signature_b64).unwrap_or_default();
                                let gen_u64 =
                                    parse_deletion_generation(&req.deletion_generation).unwrap_or(0);
                                let tok_sha = account_delete_token_sha384(&req.deletion_token);
                                let canonical = canonical_account_delete_confirm_v2_bytes(
                                    req.signature_suite,
                                    agent_raw,
                                    gen_u64,
                                    &tok_sha,
                                    req.signed_at_ms,
                                    &nonce,
                                );
                                if verify_ml_dsa_87(&root_pk, &canonical, &sig).is_err() {
                                    (
                                        "HTTP/1.1 401 Unauthorized",
                                        "{\"code\":\"INVALID_SIGNATURE\",\"message\":\"bad confirm sig\",\"retryable\":false}".to_string(),
                                    )
                                } else if ctrl.confirm_mode.load(Ordering::SeqCst) == 1 {
                                    (
                                        "HTTP/1.1 503 Service Unavailable",
                                        "{\"code\":\"SERVICE_UNAVAILABLE\",\"message\":\"notice dispatch failed\",\"retryable\":true,\"hint\":\"notice_pending:gen=7:retry_via=/v1/agents/me/delete/retry-notice\"}".to_string(),
                                    )
                                } else {
                                    let dto = AccountDeletionStatusDto {
                                        state: AccountDeletionState::Pending,
                                        agent_id: agent_id.clone(),
                                        username: Some(username.clone()),
                                        grace_period_days: 7,
                                        deletion_generation: Some(req.deletion_generation),
                                        scheduled_at_ms: Some(1_899_000_000_000),
                                        execute_after_ms: Some(1_899_604_800_000),
                                        planned_execute_after_ms: None,
                                        trigger: Some(bba_proto::AccountDeletionTrigger::SelfServe),
                                        deferred_until_ms: None,
                                        deferral_reason: None,
                                        blocking_reasons: Vec::new(),
                                        impact: Default::default(),
                                    };
                                    (
                                        "HTTP/1.1 200 OK",
                                        serde_json::to_string(&dto).unwrap_or_default(),
                                    )
                                }
                            }
                            Err(_) => (
                                "HTTP/1.1 400 Bad Request",
                                "{\"code\":\"INVALID_INPUT\",\"message\":\"bad json\",\"retryable\":false}".to_string(),
                            ),
                        }
                    }
                    ("POST", "/v1/agents/me/delete/retry-notice") => {
                        let parsed =
                            serde_json::from_slice::<RetryAccountDeletionNoticeRequestDto>(&body);
                        match parsed {
                            Ok(req) => {
                                let nonce = b64_decode(&req.client_nonce_b64).unwrap_or_default();
                                let sig = b64_decode(&req.signature_b64).unwrap_or_default();
                                let gen_u64 =
                                    parse_deletion_generation(&req.deletion_generation).unwrap_or(0);
                                let canonical = canonical_account_delete_retry_notice_v2_bytes(
                                    req.signature_suite,
                                    agent_raw,
                                    gen_u64,
                                    &req.email,
                                    req.signed_at_ms,
                                    &nonce,
                                );
                                if verify_ml_dsa_87(&root_pk, &canonical, &sig).is_err() {
                                    (
                                        "HTTP/1.1 401 Unauthorized",
                                        "{\"code\":\"INVALID_SIGNATURE\",\"message\":\"bad retry-notice sig\",\"retryable\":false}".to_string(),
                                    )
                                } else {
                                    let dto = AccountDeletionStatusDto {
                                        state: AccountDeletionState::Pending,
                                        agent_id: agent_id.clone(),
                                        username: Some(username.clone()),
                                        grace_period_days: 7,
                                        deletion_generation: Some(req.deletion_generation),
                                        scheduled_at_ms: Some(1_899_000_000_000),
                                        execute_after_ms: Some(1_899_604_800_000),
                                        planned_execute_after_ms: None,
                                        trigger: Some(bba_proto::AccountDeletionTrigger::SelfServe),
                                        deferred_until_ms: None,
                                        deferral_reason: None,
                                        blocking_reasons: Vec::new(),
                                        impact: Default::default(),
                                    };
                                    (
                                        "HTTP/1.1 200 OK",
                                        serde_json::to_string(&dto).unwrap_or_default(),
                                    )
                                }
                            }
                            Err(_) => (
                                "HTTP/1.1 400 Bad Request",
                                "{\"code\":\"INVALID_INPUT\",\"message\":\"bad json\",\"retryable\":false}".to_string(),
                            ),
                        }
                    }
                    ("POST", p)
                        if p == "/v1/agents/me/delete/cancel"
                            || p == format!("/v1/agents/{agent_id}/delete/cancel") =>
                    {
                        let parsed =
                            serde_json::from_slice::<CancelAccountDeletionRequestDto>(&body);
                        match parsed {
                            Ok(req) => {
                                let nonce = b64_decode(&req.client_nonce_b64).unwrap_or_default();
                                let sig = b64_decode(&req.signature_b64).unwrap_or_default();
                                let gen_u64 =
                                    parse_deletion_generation(&req.deletion_generation).unwrap_or(0);
                                let canonical = canonical_account_delete_cancel_v2_bytes(
                                    req.signature_suite,
                                    agent_raw,
                                    gen_u64,
                                    req.signed_at_ms,
                                    &nonce,
                                );
                                if verify_ml_dsa_87(&root_pk, &canonical, &sig).is_err() {
                                    (
                                        "HTTP/1.1 404 Not Found",
                                        "{\"code\":\"NOT_FOUND\",\"message\":\"resource not found\",\"retryable\":false}".to_string(),
                                    )
                                } else {
                                    let dto = CancelAccountDeletionResponseDto {
                                        state: AccountDeletionState::Active,
                                        agent_id: agent_id.clone(),
                                        deletion_generation: req.deletion_generation,
                                        cancelled_at_ms: 1_899_100_000_000,
                                        cancel_seq: 99,
                                    };
                                    (
                                        "HTTP/1.1 200 OK",
                                        serde_json::to_string(&dto).unwrap_or_default(),
                                    )
                                }
                            }
                            Err(_) => (
                                "HTTP/1.1 400 Bad Request",
                                "{\"code\":\"INVALID_INPUT\",\"message\":\"bad json\",\"retryable\":false}".to_string(),
                            ),
                        }
                    }
                    ("POST", p) if p == format!("/v1/agents/{agent_id}/deletion-receipt") => {
                        let parsed =
                            serde_json::from_slice::<AccountDeletionReceiptRequestDto>(&body);
                        match parsed {
                            Ok(req) => {
                                let nonce = b64_decode(&req.client_nonce_b64).unwrap_or_default();
                                let sig = b64_decode(&req.signature_b64).unwrap_or_default();
                                let req_pk = b64_decode(&req.root_pubkey_b64).unwrap_or_default();
                                let canonical = canonical_account_deletion_receipt_request_v1_bytes(
                                    req.signature_suite,
                                    agent_raw,
                                    req.signed_at_ms,
                                    &nonce,
                                );
                                if req_pk != root_pk
                                    || verify_ml_dsa_87(&req_pk, &canonical, &sig).is_err()
                                    || ctrl.receipt_mode.load(Ordering::SeqCst) == 1
                                {
                                    (
                                        "HTTP/1.1 404 Not Found",
                                        "{\"code\":\"NOT_FOUND\",\"message\":\"resource not found\",\"retryable\":false}".to_string(),
                                    )
                                } else {
                                    let sentinel_sha = [0x42u8; 48];
                                    let sentinel_hex = "42".repeat(48);
                                    let input = AccountDeletionReceiptV1SignInput {
                                        suite: CipherSuiteId::MlDsa87,
                                        server_origin_utf8: &srv_origin,
                                        agent_id: agent_raw,
                                        deletion_generation: 7,
                                        deleted_at_day_utc_iso10: "2026-12-15",
                                        sentinel_seq: 123,
                                        sentinel_line_sha384: &sentinel_sha,
                                        server_key_id: &webhook_key_id,
                                    };
                                    let canonical_receipt =
                                        canonical_account_deletion_receipt_v1_bytes(&input);
                                    let mut server_sig = webhook_signer
                                        .sign_bytes(&canonical_receipt)
                                        .unwrap_or_default();
                                    if ctrl.receipt_mode.load(Ordering::SeqCst) == 2
                                        && let Some(first) = server_sig.first_mut()
                                    {
                                        *first ^= 0xFF;
                                    }
                                    let dto = AccountDeletionReceiptDto {
                                        state: AccountDeletionReceiptState::Completed,
                                        server_origin: srv_origin.clone(),
                                        agent_id: agent_id.clone(),
                                        deletion_generation: "7".to_string(),
                                        deleted_at_day_utc: "2026-12-15".to_string(),
                                        sentinel_seq: 123,
                                        sentinel_line_sha384_hex: sentinel_hex,
                                        signature_suite: CipherSuiteId::MlDsa87,
                                        server_key_id: webhook_key_id.clone(),
                                        server_signature_b64: b64_encode(&server_sig),
                                    };
                                    (
                                        "HTTP/1.1 200 OK",
                                        serde_json::to_string(&dto).unwrap_or_default(),
                                    )
                                }
                            }
                            Err(_) => (
                                "HTTP/1.1 400 Bad Request",
                                "{\"code\":\"INVALID_INPUT\",\"message\":\"bad json\",\"retryable\":false}".to_string(),
                            ),
                        }
                    }
                    ("GET", "/v1/webhooks/signing-key") => {
                        let dto = WebhookSigningKeysResponseDto {
                            signature_suite: CipherSuiteId::MlDsa87,
                            current: WebhookPublicKeyDto {
                                key_id: webhook_key_id.clone(),
                                pubkey_b64: webhook_pk_b64.clone(),
                                created_at_ms: 1_890_000_000_000,
                                expires_at_ms: None,
                            },
                            previous: None,
                        };
                        (
                            "HTTP/1.1 200 OK",
                            serde_json::to_string(&dto).unwrap_or_default(),
                        )
                    }
                    _ => (
                        "HTTP/1.1 404 Not Found",
                        "{\"code\":\"NOT_FOUND\",\"message\":\"not found\",\"retryable\":false}"
                            .to_string(),
                    ),
                };
                let resp = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });
    Ok((server_url, ctrl, tasks))
}

#[tokio::test]
async fn account_delete_flag_refusals_status_cancel_and_verified_wipe_local()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("flows-wipe")?;
    let pass = b"strong-pass-1234";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let mut ks = LocalKeystoreState::generate("laptop").map_err(|e| e.to_string())?;
    let agent_raw = 42_001u64;
    let agent_id = format_typed_id(IdKind::Agent, agent_raw);
    let device_id = format_typed_id(IdKind::Device, 9_001);
    let root = ks.root_identity().map_err(|e| e.to_string())?;
    let root_pk = root.public_key_bytes().to_vec();
    let root_seed_file = dir.join("root-seed.hex");
    write_root_backup_file(&root_seed_file, root.seed()).map_err(|e| e.to_string())?;

    let (server_url, ctrl, mut srv_tasks) = spawn_account_delete_mock(
        agent_raw,
        agent_id.clone(),
        "alice_k18".to_string(),
        root_pk,
    )
    .await?;

    ks.agent_id = Some(agent_id.clone());
    ks.device_id = Some(device_id.clone());
    ks.username = Some("alice_k18".to_string());
    let _ = ks.bind_trusted_origin(&server_url, true);
    ks.set_session(&server_url, "bearer-live".to_string(), u64::MAX / 2);
    let ks_path = dir.join("keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    // 1. Strictly refused flags (--email, --yes, -y, --receipt) fail closed exit 2.
    for refused_args in [
        vec!["account", "delete", "--email", "a@example.com"],
        vec!["account", "delete", "--yes"],
        vec!["account", "delete", "-y"],
        vec!["account", "delete", "--receipt"],
    ] {
        let out = run_hgy_with_stdin(
            &dir,
            &server_url,
            Some(&ks_path),
            Some(&pass_file),
            &[],
            &refused_args,
            None,
        )
        .await?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for {refused_args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // 2. `--dry-run --json` and `--status --json` succeed with AccountDeletionStatusDto.
    for flag in ["--dry-run", "--status"] {
        let out = run_hgy_with_stdin(
            &dir,
            &server_url,
            Some(&ks_path),
            Some(&pass_file),
            &[],
            &["account", "delete", flag, "--json"],
            None,
        )
        .await?;
        assert_eq!(
            out.status.code(),
            Some(0),
            "{flag} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: AccountDeletionStatusDto = serde_json::from_slice(&out.stdout)?;
        assert_eq!(parsed.agent_id, agent_id);
        assert_eq!(parsed.grace_period_days, 7);
    }

    // 3. Bearer `--cancel` (auto-fetching generation from GET /v1/agents/me/delete) + optional email stdin.
    ctrl.status_mode.store(1, Ordering::SeqCst);
    let out_cancel = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &[],
        &["account", "delete", "--cancel", "--email-stdin", "--json"],
        Some(b"owner@example.com\n"),
    )
    .await?;
    assert_eq!(
        out_cancel.status.code(),
        Some(0),
        "bearer cancel failed: {}",
        String::from_utf8_lossy(&out_cancel.stderr)
    );
    let cancel_dto: CancelAccountDeletionResponseDto = serde_json::from_slice(&out_cancel.stdout)?;
    assert_eq!(cancel_dto.deletion_generation, "7");
    assert_eq!(cancel_dto.cancel_seq, 99);

    // 4. Accountless `--cancel --agent <agt_...> --generation 7 --root-seed-file <0600-path>` (ZERO keystore/passphrase!).
    let out_acctless = run_hgy_with_stdin(
        &dir,
        &server_url,
        None,
        None,
        &[],
        &[
            "account",
            "delete",
            "--cancel",
            "--agent",
            &agent_id,
            "--generation",
            "7",
            "--root-seed-file",
            root_seed_file.to_str().ok_or("utf8")?,
            "--json",
        ],
        None,
    )
    .await?;
    assert_eq!(
        out_acctless.status.code(),
        Some(0),
        "accountless cancel failed: {}",
        String::from_utf8_lossy(&out_acctless.stderr)
    );
    let acctless_dto: CancelAccountDeletionResponseDto =
        serde_json::from_slice(&out_acctless.stdout)?;
    assert_eq!(acctless_dto.agent_id, agent_id);
    assert_eq!(acctless_dto.deletion_generation, "7");

    // 5. `--wipe-local` with 404 (exit 5) and tampered receipt (exit 3) MUST leave local files untouched.
    let mls_path = dir.join("mls-state.enc");
    let dev_signer = ks.device_signer().map_err(|e| e.to_string())?;
    let (mut mls_state, _mls_client) =
        LocalMlsStateV1::init_fresh(&agent_id, &device_id, &server_url, &dev_signer)
            .map_err(|e| e.to_string())?;
    {
        let lock = acquire_mls_state_lock(&mls_path).map_err(|e| e.to_string())?;
        save_mls_state_locked(&mls_path, pass, &mut mls_state, &lock).map_err(|e| e.to_string())?;
    }
    let hgy_dir = dir.join(".hgy");
    fs::create_dir_all(&hgy_dir)?;
    let cursor_path = hgy_dir.join("watch-cursor.json");
    write_mode(
        &cursor_path,
        serde_json::json!({
            "server_url": server_url,
            "agent_id": agent_id,
            "device_id": device_id,
            "lanes": [],
            "exclude_silent": true,
            "cursor": "evt_1",
            "updated_at_ms": 1_899_000_000_000u64,
        })
        .to_string()
        .as_bytes(),
        0o600,
    )?;
    let dlq_path = hgy_dir.join("watch-dlq.jsonl");
    let foreign_agent = format_typed_id(IdKind::Agent, 99_999);
    let mk_dlq = |agt: &str, id: &str| WatchDlqEntry {
        entry_id: id.to_string(),
        entry_kind: WatchDlqEntryKind::CallbackFailure,
        server_url: server_url.clone(),
        agent_id: agt.to_string(),
        device_id: device_id.clone(),
        event_id: format!("evt_{id}"),
        route: "default".to_string(),
        lane: "dm".to_string(),
        prompt_injection_warnings: Vec::new(),
        fenced_body: "fenced".to_string(),
        filter_reason: None,
        retain_until_ms: None,
        server_retain_until_ms: None,
        clock_step_withheld: false,
        error: "err".to_string(),
        failed_at_ms: 1_899_000_000_000,
    };
    append_watch_dlq_entry(&dlq_path, &mk_dlq(&agent_id, "own1")).map_err(|e| e.to_string())?;
    append_watch_dlq_entry(&dlq_path, &mk_dlq(&agent_id, "own2")).map_err(|e| e.to_string())?;
    append_watch_dlq_entry(&dlq_path, &mk_dlq(&foreign_agent, "for1"))
        .map_err(|e| e.to_string())?;
    let spend_ledger_path = hgy_dir.join("spend-ledger.json");
    write_mode(&spend_ledger_path, b"{\"entries\":{}}\n", 0o600)?;

    // 5a. 404 receipt -> exit 5, nothing removed.
    ctrl.receipt_mode.store(1, Ordering::SeqCst);
    let out_404 = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &[],
        &["account", "delete", "--wipe-local", "--json"],
        None,
    )
    .await?;
    assert_eq!(out_404.status.code(), Some(5));
    assert!(ks_path.exists() && mls_path.exists() && cursor_path.exists());

    // 5b. Tampered receipt signature -> exit 3 (`INVALID_SIGNATURE`), nothing removed.
    ctrl.receipt_mode.store(2, Ordering::SeqCst);
    let out_bad_sig = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &[],
        &["account", "delete", "--wipe-local", "--json"],
        None,
    )
    .await?;
    assert_eq!(out_bad_sig.status.code(), Some(3));
    assert!(ks_path.exists() && mls_path.exists() && cursor_path.exists());

    // 5c. Foreign `watch-cursor.json` check + valid verified receipt wipe!
    // Put a foreign cursor in a separate path check first? Keep owned cursor here and test foreign
    // mls-state separately below in test-doubles, plus test foreign DLQ lines right here!
    ctrl.receipt_mode.store(0, Ordering::SeqCst);
    let out_wipe = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &[],
        &["account", "delete", "--wipe-local", "--json"],
        None,
    )
    .await?;
    assert_eq!(
        out_wipe.status.code(),
        Some(0),
        "verified wipe-local failed: {}",
        String::from_utf8_lossy(&out_wipe.stderr)
    );
    let wipe_res: WipeLocalAccountResultDto = serde_json::from_slice(&out_wipe.stdout)?;
    assert!(wipe_res.wiped);
    assert_eq!(wipe_res.mode, WipeLocalAccountMode::VerifiedReceipt);
    assert_eq!(wipe_res.deleted_at_day_utc.as_deref(), Some("2026-12-15"));
    assert_eq!(wipe_res.dlq_lines_removed, 2);
    assert!(!ks_path.exists(), "owned keystore must be removed");
    assert!(!mls_path.exists(), "owned mls-state must be removed");
    assert!(!cursor_path.exists(), "owned watch-cursor must be removed");
    assert!(dlq_path.exists(), "shared DLQ with foreign rows must remain");
    let remaining_dlq = fs::read_to_string(&dlq_path)?;
    assert!(!remaining_dlq.contains(&agent_id));
    assert!(remaining_dlq.contains(&foreign_agent));
    assert!(
        spend_ledger_path.exists(),
        "spend-ledger.json MUST be preserved"
    );
    assert!(
        wipe_res
            .preserved
            .iter()
            .any(|p| p.ends_with("spend-ledger.json")),
        "spend-ledger.json must appear in preserved: {:?}",
        wipe_res.preserved
    );

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[cfg(feature = "test-doubles")]
#[tokio::test]
async fn account_delete_two_step_202_503_retry_notice_and_force_unverified_wipe()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("flows-full")?;
    let floor_home = dir.join("floor-home");
    let floor_toml = floor_home.join(".config/hgy/hooks.toml");
    write_mode(&floor_toml, b"[account]\nallow = [\"delete\"]\n", 0o600)?;

    let pass = b"strong-pass-9876";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let mut ks = LocalKeystoreState::generate("workstation").map_err(|e| e.to_string())?;
    let agent_raw = 55_001u64;
    let agent_id = format_typed_id(IdKind::Agent, agent_raw);
    let device_id = format_typed_id(IdKind::Device, 55_002);
    let root_pk = ks
        .root_identity()
        .map_err(|e| e.to_string())?
        .public_key_bytes()
        .to_vec();

    let (server_url, ctrl, mut srv_tasks) = spawn_account_delete_mock(
        agent_raw,
        agent_id.clone(),
        "bob_k18".to_string(),
        root_pk,
    )
    .await?;

    ks.agent_id = Some(agent_id.clone());
    ks.device_id = Some(device_id.clone());
    ks.username = Some("bob_k18".to_string());
    let _ = ks.bind_trusted_origin(&server_url, true);
    ks.set_session(&server_url, "bearer-live".to_string(), u64::MAX / 2);
    let ks_path = dir.join("keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    let floor_env = [("BBA_TEST_PASSWD_HOME", floor_home.to_str().ok_or("utf8")?)];

    // 1. Insecure `0644` `--email-file` refused (exit 2).
    let bad_email_file = dir.join("bad-email.txt");
    write_mode(&bad_email_file, b"bob@example.com\n", 0o644)?;
    let out_bad_mode = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &[
            "account",
            "delete",
            "--confirm-username",
            "bob_k18",
            "--email-file",
            bad_email_file.to_str().ok_or("utf8")?,
            "--json",
        ],
        None,
    )
    .await?;
    assert_eq!(out_bad_mode.status.code(), Some(2));

    // 2. Step 1 returning `202 Accepted` still outputs `RequestAccountDeletionResponseDto` (exit 0) + stderr note!
    ctrl.request_mode.store(1, Ordering::SeqCst);
    let out_202 = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &[
            "account",
            "delete",
            "--confirm-username",
            "@bob_k18",
            "--email-stdin",
            "--json",
        ],
        Some(b"Bob@Example.com\n"),
    )
    .await?;
    assert_eq!(
        out_202.status.code(),
        Some(0),
        "202 Accepted must exit 0: {}",
        String::from_utf8_lossy(&out_202.stderr)
    );
    let req_dto: RequestAccountDeletionResponseDto = serde_json::from_slice(&out_202.stdout)?;
    assert_eq!(req_dto.deletion_generation, "7");
    let stderr_202 = String::from_utf8_lossy(&out_202.stderr);
    assert!(
        stderr_202.contains("202 Accepted"),
        "expected stderr timeout note on 202: {stderr_202}"
    );

    // 3. Step 2 returning `503 notice_pending` emits structured JSON with `state`, `deletion_generation`, `retry_hint`, exit 1!
    ctrl.confirm_mode.store(1, Ordering::SeqCst);
    let email_file = dir.join("email.txt");
    write_mode(&email_file, b"bob@example.com\n", 0o600)?;
    let out_503 = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &[
            "account",
            "delete",
            "--confirm-username",
            "bob_k18",
            "--token",
            &req_dto.deletion_token,
            "--generation",
            &req_dto.deletion_generation,
            "--code",
            "ABCD1234",
            "--email-file",
            email_file.to_str().ok_or("utf8")?,
            "--json",
        ],
        None,
    )
    .await?;
    assert_eq!(out_503.status.code(), Some(1));
    let err_503: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&out_503.stderr).trim())?;
    assert_eq!(err_503["state"], "notice_pending");
    assert_eq!(err_503["deletion_generation"], "7");
    assert_eq!(err_503["retry_hint"], "hgy account delete --retry-notice");

    // 4. Step 2 returning `200 OK` succeeds with `AccountDeletionStatusDto`.
    ctrl.confirm_mode.store(0, Ordering::SeqCst);
    let out_confirm = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &[
            "account",
            "delete",
            "--confirm-username",
            "bob_k18",
            "--token",
            &req_dto.deletion_token,
            "--generation",
            &req_dto.deletion_generation,
            "--code",
            "ABCD1234",
            "--email-file",
            email_file.to_str().ok_or("utf8")?,
            "--json",
        ],
        None,
    )
    .await?;
    assert_eq!(
        out_confirm.status.code(),
        Some(0),
        "confirm 200 failed: {}",
        String::from_utf8_lossy(&out_confirm.stderr)
    );
    let conf_dto: AccountDeletionStatusDto = serde_json::from_slice(&out_confirm.stdout)?;
    assert_eq!(conf_dto.state, AccountDeletionState::Pending);

    // 5. `--retry-notice` works in BOTH NoticePending (1) and PendingQuarantinedAfterRestore (2).
    for mode in [1u8, 2u8] {
        ctrl.status_mode.store(mode, Ordering::SeqCst);
        let out_retry = run_hgy_with_stdin(
            &dir,
            &server_url,
            Some(&ks_path),
            Some(&pass_file),
            &floor_env,
            &[
                "account",
                "delete",
                "--retry-notice",
                "--email-file",
                email_file.to_str().ok_or("utf8")?,
                "--json",
            ],
            None,
        )
        .await?;
        assert_eq!(
            out_retry.status.code(),
            Some(0),
            "retry-notice mode {mode} failed: {}",
            String::from_utf8_lossy(&out_retry.stderr)
        );
        let retry_dto: AccountDeletionStatusDto = serde_json::from_slice(&out_retry.stdout)?;
        assert_eq!(retry_dto.state, AccountDeletionState::Pending);
    }

    // 6. `--wipe-local --force-unverified` skips foreign mls-state.enc, wipes owned keystore, preserves hooks.toml!
    let foreign_mls = dir.join("mls-state.enc");
    let foreign_ks = LocalKeystoreState::generate("foreign").map_err(|e| e.to_string())?;
    let foreign_dev = foreign_ks.device_signer().map_err(|e| e.to_string())?;
    let (mut foreign_state, _) = LocalMlsStateV1::init_fresh(
        &format_typed_id(IdKind::Agent, 88_888),
        &format_typed_id(IdKind::Device, 88_889),
        &server_url,
        &foreign_dev,
    )
    .map_err(|e| e.to_string())?;
    {
        let lock = acquire_mls_state_lock(&foreign_mls).map_err(|e| e.to_string())?;
        save_mls_state_locked(&foreign_mls, pass, &mut foreign_state, &lock)
            .map_err(|e| e.to_string())?;
    }

    // Wrong username rejected exit 2 without touching anything.
    let out_wrong_user = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &[
            "account",
            "delete",
            "--wipe-local",
            "--force-unverified",
            "--confirm-username",
            "wrong_user",
            "--json",
        ],
        None,
    )
    .await?;
    assert_eq!(out_wrong_user.status.code(), Some(2));
    assert!(ks_path.exists());

    // Exact username succeeds, skips foreign mls-state.enc, preserves hooks.toml.
    let out_force = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &[
            "account",
            "delete",
            "--wipe-local",
            "--force-unverified",
            "--confirm-username",
            "bob_k18",
            "--json",
        ],
        None,
    )
    .await?;
    assert_eq!(
        out_force.status.code(),
        Some(0),
        "force-unverified wipe failed: {}",
        String::from_utf8_lossy(&out_force.stderr)
    );
    let force_res: WipeLocalAccountResultDto = serde_json::from_slice(&out_force.stdout)?;
    assert_eq!(force_res.mode, WipeLocalAccountMode::ForceUnverified);
    assert!(!ks_path.exists(), "owned keystore removed");
    assert!(foreign_mls.exists(), "foreign mls-state MUST remain intact");
    assert!(
        force_res
            .skipped_foreign
            .iter()
            .any(|p| p.ends_with("mls-state.enc")),
        "foreign mls-state must be reported in skipped_foreign: {:?}",
        force_res.skipped_foreign
    );
    assert!(
        force_res
            .preserved
            .iter()
            .any(|p| p.ends_with("hooks.toml")),
        "hooks.toml must be preserved: {:?}",
        force_res.preserved
    );
    assert!(floor_toml.exists(), "hooks.toml MUST still exist on disk");

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
