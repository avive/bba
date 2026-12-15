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

use bba_cli::hooks_state::{
    WatchDlqEntry, WatchDlqEntryKind, append_watch_dlq_entry, with_private_file_lock,
};
use bba_cli::keystore::{
    LocalKeystoreState, save_keystore, wipe_keystore_if_owned, write_root_backup_file,
};
use bba_cli::mls_state::{
    LocalFileWipeOutcome, LocalMlsStateV1, acquire_mls_state_lock, save_mls_state_locked,
};
use bba_cli::{save_watch_cursor, wipe_watch_cursor_if_owned};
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
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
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
    /// 0 = Active, 1 = NoticePending, 2 = PendingQuarantinedAfterRestore, 3 = Pending
    status_mode: Arc<AtomicU8>,
    /// 0 = valid signed receipt, 1 = 404, 2 = tampered signature
    receipt_mode: Arc<AtomicU8>,
    request_count: Arc<AtomicUsize>,
    confirm_count: Arc<AtomicUsize>,
    retry_notice_count: Arc<AtomicUsize>,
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
        request_count: Arc::new(AtomicUsize::new(0)),
        confirm_count: Arc::new(AtomicUsize::new(0)),
        retry_notice_count: Arc::new(AtomicUsize::new(0)),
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
                                3 => (
                                    AccountDeletionState::Pending,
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
                        ctrl.request_count.fetch_add(1, Ordering::SeqCst);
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
                        ctrl.confirm_count.fetch_add(1, Ordering::SeqCst);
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
                        ctrl.retry_notice_count.fetch_add(1, Ordering::SeqCst);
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

    // 5c. Valid verified receipt wipe (owned cursor removed here; static & concurrent foreign
    //     watch-cursor isolation are covered by `wipe_local_preserves_static_and_concurrent_foreign_watch_cursor`).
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
    assert!(
        stderr_202.contains("--generation 7"),
        "expected generation guidance in 202 stderr note: {stderr_202}"
    );
    assert!(
        !stderr_202.contains(&req_dto.deletion_token),
        "202 stderr diagnostic must NEVER leak the live deletion_token: {stderr_202}"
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

fn make_session_origin_only_keystore(
    base: &LocalKeystoreState,
    session_origin: &str,
) -> Result<LocalKeystoreState, Box<dyn std::error::Error>> {
    let mut val = serde_json::to_value(base)?;
    let obj = val.as_object_mut().ok_or("keystore must serialize as object")?;
    obj.remove("trusted_origin");
    obj.insert(
        "session_origin".to_string(),
        serde_json::Value::String(session_origin.to_string()),
    );
    let ks: LocalKeystoreState = serde_json::from_value(val)?;
    assert_eq!(ks.effective_trusted_origin(), Some(session_origin));
    Ok(ks)
}

/// Regression for K18 2B HIGH 1: an enrolled legacy keystore with NO effective origin
/// (`trusted_origin: None`, `session_origin: None`) must fail closed in BOTH `verified_receipt`
/// and `--force-unverified` modes with the `hgy trust-origin` remedy before touching any state
/// file, AND under the keystore lock inside `wipe_keystore_if_owned`. A legacy keystore carrying
/// only `session_origin` (persisted before `trusted_origin` existed) must still succeed.
#[tokio::test]
async fn wipe_local_rejects_unbound_legacy_keystore_and_accepts_session_origin_only()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("wipe-legacy-origin")?;
    let pass = b"wipe-legacy-passphrase";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass, 0o600)?;

    let agent_raw = 77_001u64;
    let agent_id = format_typed_id(IdKind::Agent, agent_raw);
    let device_id = format_typed_id(IdKind::Device, 77_002u64);

    let mut unbound_ks = LocalKeystoreState::generate("legacy-dev").map_err(|e| e.to_string())?;
    unbound_ks.agent_id = Some(agent_id.clone());
    unbound_ks.device_id = Some(device_id.clone());
    unbound_ks.username = Some("legacy_alice".to_string());
    assert_eq!(unbound_ks.effective_trusted_origin(), None);

    let root_pubkey = unbound_ks
        .root_identity()
        .map_err(|e| e.to_string())?
        .public_key_bytes()
        .to_vec();
    let (server_url, _ctrl, mut srv_tasks) = spawn_account_delete_mock(
        agent_raw,
        agent_id.clone(),
        "legacy_alice".to_string(),
        root_pubkey,
    )
    .await?;

    let hgy_dir = dir.join(".hgy");
    let ks_path = hgy_dir.join("keystore.json");
    save_keystore(&ks_path, pass, &unbound_ks).map_err(|e| e.to_string())?;

    // Populate companion local state files owned by `(server_url, agent_id, device_id)` so we can
    // prove an unbound legacy keystore leaves every single file byte-for-byte untouched.
    let mls_path = hgy_dir.join("mls-state.enc");
    let dev_signer = unbound_ks.device_signer().map_err(|e| e.to_string())?;
    let (mut mls_state, _) =
        LocalMlsStateV1::init_fresh(&agent_id, &device_id, &server_url, &dev_signer)
            .map_err(|e| e.to_string())?;
    {
        let lock = acquire_mls_state_lock(&mls_path).map_err(|e| e.to_string())?;
        save_mls_state_locked(&mls_path, pass, &mut mls_state, &lock)
            .map_err(|e| e.to_string())?;
    }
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
    let own_dlq = WatchDlqEntry {
        entry_id: "legacy1".to_string(),
        entry_kind: WatchDlqEntryKind::CallbackFailure,
        server_url: server_url.clone(),
        agent_id: agent_id.clone(),
        device_id: device_id.clone(),
        event_id: "evt_legacy1".to_string(),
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
    append_watch_dlq_entry(&dlq_path, &own_dlq).map_err(|e| e.to_string())?;
    let spend_ledger_path = hgy_dir.join("spend-ledger.json");
    write_mode(&spend_ledger_path, b"{\"entries\":{}}\n", 0o600)?;

    let ks_bytes_before = fs::read(&ks_path)?;
    let mls_bytes_before = fs::read(&mls_path)?;
    let cursor_bytes_before = fs::read(&cursor_path)?;
    let dlq_bytes_before = fs::read(&dlq_path)?;

    // 1a. Unbound legacy keystore in default `verified_receipt` mode -> exit 3 (`FORBIDDEN`),
    //     directs to `hgy trust-origin --server`, leaves all state files byte-for-byte unchanged.
    let out_unbound_verified = run_hgy_with_stdin(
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
        out_unbound_verified.status.code(),
        Some(3),
        "unbound verified_receipt wipe must exit 3: {}",
        String::from_utf8_lossy(&out_unbound_verified.stderr)
    );
    let err_verified = String::from_utf8_lossy(&out_unbound_verified.stderr);
    assert!(
        err_verified.contains("hgy trust-origin --server"),
        "expected trust-origin remedy, got: {err_verified}"
    );
    assert_eq!(fs::read(&ks_path)?, ks_bytes_before);
    assert_eq!(fs::read(&mls_path)?, mls_bytes_before);
    assert_eq!(fs::read(&cursor_path)?, cursor_bytes_before);
    assert_eq!(fs::read(&dlq_path)?, dlq_bytes_before);

    // 1b. Lock-time defense in depth: `wipe_keystore_if_owned` itself MUST refuse an unbound
    //     legacy keystore even if swapped in concurrently after pre-check.
    let locked_outcome =
        wipe_keystore_if_owned(&ks_path, pass, &agent_id, &device_id, &server_url)
            .map_err(|e| e.to_string())?;
    assert_eq!(locked_outcome, LocalFileWipeOutcome::SkippedForeign);
    assert_eq!(fs::read(&ks_path)?, ks_bytes_before);

    // 2. Legacy `session_origin`-only positive case (`trusted_origin: None`,
    //    `session_origin: Some(server_url)`) succeeds cleanly in verified_receipt mode.
    let sess_only_ks = make_session_origin_only_keystore(&unbound_ks, &server_url)?;
    save_keystore(&ks_path, pass, &sess_only_ks).map_err(|e| e.to_string())?;

    let out_sess_verified = run_hgy_with_stdin(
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
        out_sess_verified.status.code(),
        Some(0),
        "session_origin-only verified_receipt wipe must succeed: {}",
        String::from_utf8_lossy(&out_sess_verified.stderr)
    );
    let wiped: WipeLocalAccountResultDto = serde_json::from_slice(&out_sess_verified.stdout)?;
    assert_eq!(wiped.mode, WipeLocalAccountMode::VerifiedReceipt);
    assert!(!ks_path.exists(), "owned keystore removed");
    assert!(!mls_path.exists(), "owned mls-state removed");
    assert!(!cursor_path.exists(), "owned watch-cursor removed");
    assert_eq!(wiped.dlq_lines_removed, 1);
    assert!(spend_ledger_path.exists(), "spend-ledger preserved");

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[cfg(feature = "test-doubles")]
#[tokio::test]
async fn wipe_local_force_unverified_rejects_unbound_legacy_keystore_and_accepts_session_origin_only()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("wipe-force-legacy-origin")?;
    let pass = b"wipe-force-legacy-pass";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass, 0o600)?;

    let passwd_home = dir.join("passwd_home");
    let floor_toml = passwd_home.join(".config").join("hgy").join("hooks.toml");
    write_mode(&floor_toml, b"[account]\nallow = [\"delete\"]\n", 0o600)?;
    let floor_env = [(
        "BBA_TEST_PASSWD_HOME",
        passwd_home.to_str().ok_or("utf8")?,
    )];

    let server_url = "http://127.0.0.1:18480".to_string();
    let agent_raw = 77_101u64;
    let agent_id = format_typed_id(IdKind::Agent, agent_raw);
    let device_id = format_typed_id(IdKind::Device, 77_102u64);

    let mut unbound_ks = LocalKeystoreState::generate("legacy-force").map_err(|e| e.to_string())?;
    unbound_ks.agent_id = Some(agent_id.clone());
    unbound_ks.device_id = Some(device_id.clone());
    unbound_ks.username = Some("legacy_bob".to_string());
    assert_eq!(unbound_ks.effective_trusted_origin(), None);

    let hgy_dir = dir.join(".hgy");
    let ks_path = hgy_dir.join("keystore.json");
    save_keystore(&ks_path, pass, &unbound_ks).map_err(|e| e.to_string())?;

    let mls_path = hgy_dir.join("mls-state.enc");
    let dev_signer = unbound_ks.device_signer().map_err(|e| e.to_string())?;
    let (mut mls_state, _) =
        LocalMlsStateV1::init_fresh(&agent_id, &device_id, &server_url, &dev_signer)
            .map_err(|e| e.to_string())?;
    {
        let lock = acquire_mls_state_lock(&mls_path).map_err(|e| e.to_string())?;
        save_mls_state_locked(&mls_path, pass, &mut mls_state, &lock)
            .map_err(|e| e.to_string())?;
    }
    let cursor_path = hgy_dir.join("watch-cursor.json");
    write_mode(
        &cursor_path,
        serde_json::json!({
            "server_url": server_url,
            "agent_id": agent_id,
            "device_id": device_id,
            "lanes": [],
            "exclude_silent": true,
            "cursor": "evt_2",
            "updated_at_ms": 1_899_000_000_000u64,
        })
        .to_string()
        .as_bytes(),
        0o600,
    )?;

    let ks_bytes_before = fs::read(&ks_path)?;
    let mls_bytes_before = fs::read(&mls_path)?;
    let cursor_bytes_before = fs::read(&cursor_path)?;

    // 1. Unbound legacy keystore with `--force-unverified --confirm-username legacy_bob` MUST
    //    fail closed (exit 3) with the `hgy trust-origin` remedy and touch ZERO files.
    let out_unbound = run_hgy_with_stdin(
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
            "legacy_bob",
            "--json",
        ],
        None,
    )
    .await?;
    assert_eq!(
        out_unbound.status.code(),
        Some(3),
        "unbound force-unverified wipe must exit 3: {}",
        String::from_utf8_lossy(&out_unbound.stderr)
    );
    let err_force = String::from_utf8_lossy(&out_unbound.stderr);
    assert!(
        err_force.contains("hgy trust-origin --server"),
        "expected trust-origin remedy, got: {err_force}"
    );
    assert_eq!(fs::read(&ks_path)?, ks_bytes_before);
    assert_eq!(fs::read(&mls_path)?, mls_bytes_before);
    assert_eq!(fs::read(&cursor_path)?, cursor_bytes_before);

    // 2. Legacy `session_origin`-only keystore (`trusted_origin: None`,
    //    `session_origin: Some(server_url)`) succeeds cleanly with `--force-unverified`.
    let sess_only_ks = make_session_origin_only_keystore(&unbound_ks, &server_url)?;
    save_keystore(&ks_path, pass, &sess_only_ks).map_err(|e| e.to_string())?;

    let out_sess = run_hgy_with_stdin(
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
            "legacy_bob",
            "--json",
        ],
        None,
    )
    .await?;
    assert_eq!(
        out_sess.status.code(),
        Some(0),
        "session_origin-only force-unverified wipe must succeed: {}",
        String::from_utf8_lossy(&out_sess.stderr)
    );
    let wiped: WipeLocalAccountResultDto = serde_json::from_slice(&out_sess.stdout)?;
    assert_eq!(wiped.mode, WipeLocalAccountMode::ForceUnverified);
    assert!(!ks_path.exists());
    assert!(!mls_path.exists());
    assert!(!cursor_path.exists());
    assert!(floor_toml.exists(), "hooks.toml preserved");

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Regression for K18 2B MEDIUM 1: `save_watch_cursor` and `wipe_watch_cursor_if_owned` share the
/// exact same interprocess companion file lock, leaving static foreign cursors untouched and
/// preventing a concurrent foreign `hgy watch` cursor write from being clobbered by `--wipe-local`.
#[tokio::test]
async fn wipe_local_preserves_static_and_concurrent_foreign_watch_cursor()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("wipe-foreign-cursor")?;
    let pass = b"wipe-foreign-cursor-pass";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass, 0o600)?;

    let agent_a_raw = 78_001u64;
    let agent_a = format_typed_id(IdKind::Agent, agent_a_raw);
    let device_a = format_typed_id(IdKind::Device, 78_002u64);
    let agent_b = format_typed_id(IdKind::Agent, 78_901u64);
    let device_b = format_typed_id(IdKind::Device, 78_902u64);

    let mut ks_a = LocalKeystoreState::generate("dev-a").map_err(|e| e.to_string())?;
    ks_a.agent_id = Some(agent_a.clone());
    ks_a.device_id = Some(device_a.clone());
    ks_a.username = Some("cursor_alice".to_string());
    let root_pk = ks_a
        .root_identity()
        .map_err(|e| e.to_string())?
        .public_key_bytes()
        .to_vec();
    let (server_url, _ctrl, mut srv_tasks) = spawn_account_delete_mock(
        agent_a_raw,
        agent_a.clone(),
        "cursor_alice".to_string(),
        root_pk,
    )
    .await?;
    ks_a.bind_trusted_origin(&server_url, false)
        .map_err(|e| e.to_string())?;

    let hgy_dir = dir.join(".hgy");
    let ks_path = hgy_dir.join("keystore.json");
    save_keystore(&ks_path, pass, &ks_a).map_err(|e| e.to_string())?;

    // 1. Static foreign `watch-cursor.json` owned by `agent_b` MUST be skipped and left intact.
    let cursor_path = hgy_dir.join("watch-cursor.json");
    save_watch_cursor(
        &cursor_path,
        &server_url,
        &agent_b,
        &device_b,
        &[],
        true,
        "evt_foreign_static",
    )
    .map_err(|e| e.to_string())?;
    let foreign_bytes_before = fs::read(&cursor_path)?;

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
        "verified wipe with static foreign cursor failed: {}",
        String::from_utf8_lossy(&out_wipe.stderr)
    );
    let wipe_res: WipeLocalAccountResultDto = serde_json::from_slice(&out_wipe.stdout)?;
    assert!(!ks_path.exists(), "owned keystore removed");
    assert!(cursor_path.exists(), "foreign watch-cursor must remain");
    assert_eq!(fs::read(&cursor_path)?, foreign_bytes_before);
    assert!(
        wipe_res
            .skipped_foreign
            .iter()
            .any(|p| p.ends_with("watch-cursor.json")),
        "foreign watch-cursor must appear in skipped_foreign: {:?}",
        wipe_res.skipped_foreign
    );

    // 2. Deterministic companion-lock proof: holding `with_private_file_lock` blocks
    //    `save_watch_cursor` until the lock is released.
    let lock_cursor = dir.join("lock-proof-cursor.json");
    let completed = Arc::new(AtomicU8::new(0));
    let (locked_tx, locked_rx) = tokio::sync::oneshot::channel::<()>();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();

    let lock_cursor_holder = lock_cursor.clone();
    let holder = tokio::task::spawn_blocking(move || {
        with_private_file_lock(&lock_cursor_holder, || {
            let _ = locked_tx.send(());
            let _ = release_rx.blocking_recv();
            Ok(())
        })
    });
    locked_rx.await.map_err(|e| e.to_string())?;

    let lock_cursor_writer = lock_cursor.clone();
    let srv_clone = server_url.clone();
    let agent_b_clone = agent_b.clone();
    let device_b_clone = device_b.clone();
    let completed_clone = Arc::clone(&completed);
    let writer = tokio::task::spawn_blocking(move || {
        let res = save_watch_cursor(
            &lock_cursor_writer,
            &srv_clone,
            &agent_b_clone,
            &device_b_clone,
            &[],
            true,
            "evt_blocked_until_unlock",
        );
        completed_clone.store(1, Ordering::SeqCst);
        res
    });

    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    assert_eq!(
        completed.load(Ordering::SeqCst),
        0,
        "save_watch_cursor must wait on the shared companion lock"
    );
    let _ = release_tx.send(());
    holder.await??;
    writer.await??;
    assert_eq!(completed.load(Ordering::SeqCst), 1);
    assert!(
        fs::read_to_string(&lock_cursor)?.contains("evt_blocked_until_unlock"),
        "foreign cursor must persist after unlock"
    );

    // 3. Overlapping concurrent foreign `save_watch_cursor` vs `wipe_watch_cursor_if_owned`
    //    across 40 synchronized rounds on the shared path: `agent_b`'s cursor must NEVER be lost.
    let race_cursor = dir.join("race-cursor.json");
    for round in 0..40u32 {
        save_watch_cursor(
            &race_cursor,
            &server_url,
            &agent_a,
            &device_a,
            &[],
            true,
            &format!("evt_a_{round}"),
        )
        .map_err(|e| e.to_string())?;
        let ready = Arc::new(AtomicU8::new(0));
        let r1 = Arc::clone(&ready);
        let p1 = race_cursor.clone();
        let s1 = server_url.clone();
        let ab = agent_b.clone();
        let db = device_b.clone();
        let expected_cur = format!("evt_b_{round}");
        let cur_for_thread = expected_cur.clone();
        let saver = tokio::task::spawn_blocking(move || {
            r1.fetch_add(1, Ordering::AcqRel);
            while r1.load(Ordering::Acquire) < 2 {
                std::hint::spin_loop();
            }
            save_watch_cursor(&p1, &s1, &ab, &db, &[], true, &cur_for_thread)
        });
        let r2 = Arc::clone(&ready);
        let p2 = race_cursor.clone();
        let s2 = server_url.clone();
        let aa = agent_a.clone();
        let da = device_a.clone();
        let wiper = tokio::task::spawn_blocking(move || {
            r2.fetch_add(1, Ordering::AcqRel);
            while r2.load(Ordering::Acquire) < 2 {
                std::hint::spin_loop();
            }
            wipe_watch_cursor_if_owned(&p2, &s2, &aa, &da)
        });
        let (save_res, wipe_res) = tokio::join!(saver, wiper);
        save_res?.map_err(|e| e.to_string())?;
        let wipe_outcome = wipe_res?.map_err(|e| e.to_string())?;
        assert!(
            matches!(
                wipe_outcome,
                LocalFileWipeOutcome::Removed | LocalFileWipeOutcome::SkippedForeign
            ),
            "unexpected wipe outcome in round {round}: {wipe_outcome:?}"
        );
        let surviving = fs::read_to_string(&race_cursor).map_err(|e| {
            format!("foreign cursor lost in concurrent round {round} (wipe={wipe_outcome:?}): {e}")
        })?;
        assert!(
            surviving.contains(&agent_b) && surviving.contains(&expected_cur),
            "foreign cursor corrupted in round {round}: {surviving}"
        );
    }

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Regression for K18 2B LOW 1: `hgy account delete` email validation shares the exact strict
/// signup validator matching `bba-server`'s `mailer::validate_and_canonicalize_email` (rejecting
/// `+` plus addresses, `'` apostrophes, header punctuation, double dots, and numeric TLDs locally
/// with exit `2` and zero server requests, while canonicalizing valid mixed-case emails).
#[cfg(feature = "test-doubles")]
#[tokio::test]
async fn account_delete_email_validation_matches_server_signup_rules()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("email-parity")?;
    let floor_home = dir.join("floor-home");
    let floor_toml = floor_home.join(".config/hgy/hooks.toml");
    write_mode(&floor_toml, b"[account]\nallow = [\"delete\"]\n", 0o600)?;
    let floor_env = [(
        "BBA_TEST_PASSWD_HOME",
        floor_home.to_str().ok_or("utf8")?,
    )];

    let pass = b"email-parity-pass";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let agent_raw = 78_201u64;
    let agent_id = format_typed_id(IdKind::Agent, agent_raw);
    let device_id = format_typed_id(IdKind::Device, 78_202u64);
    let mut ks = LocalKeystoreState::generate("email-dev").map_err(|e| e.to_string())?;
    ks.agent_id = Some(agent_id.clone());
    ks.device_id = Some(device_id);
    ks.username = Some("email_alice".to_string());
    let root_pk = ks
        .root_identity()
        .map_err(|e| e.to_string())?
        .public_key_bytes()
        .to_vec();
    let (server_url, ctrl, mut srv_tasks) = spawn_account_delete_mock(
        agent_raw,
        agent_id,
        "email_alice".to_string(),
        root_pk,
    )
    .await?;
    ks.bind_trusted_origin(&server_url, false)
        .map_err(|e| e.to_string())?;
    ks.set_session(&server_url, "live-bearer".to_string(), u64::MAX / 2);
    let ks_path = dir.join(".hgy/keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    for bad_email in [
        "alice+tag@example.com\n",
        "o'connor@example.com\n",
        "a,b@example.com\n",
        "alice..bob@example.com\n",
        "alice@example.123\n",
    ] {
        let out = run_hgy_with_stdin(
            &dir,
            &server_url,
            Some(&ks_path),
            Some(&pass_file),
            &floor_env,
            &[
                "account",
                "delete",
                "--confirm-username",
                "email_alice",
                "--email-stdin",
                "--json",
            ],
            Some(bad_email.as_bytes()),
        )
        .await?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "bad email `{}` must fail locally with exit 2: {}",
            bad_email.trim(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert_eq!(
        ctrl.request_count.load(Ordering::SeqCst),
        0,
        "invalid emails must never reach POST /v1/agents/me/delete/request"
    );

    // Positive control: mixed-case valid email canonicalizes to lowercase and signs cleanly.
    let out_ok = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &[
            "account",
            "delete",
            "--confirm-username",
            "email_alice",
            "--email-stdin",
            "--json",
        ],
        Some(b"Alice.Owner_1@Example.COM\n"),
    )
    .await?;
    assert_eq!(
        out_ok.status.code(),
        Some(0),
        "valid canonicalizable email failed: {}",
        String::from_utf8_lossy(&out_ok.stderr)
    );
    assert_eq!(ctrl.request_count.load(Ordering::SeqCst), 1);

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Regression for K18 2B LOW 4: `--retry-notice` must verify `status.state` is strictly
/// `NoticePending | PendingQuarantinedAfterRestore` AND reject any stale/mismatched explicit
/// `--generation` BEFORE invoking `[pre_delete]`, prompting for email, or calling
/// `POST /v1/agents/me/delete/retry-notice`.
#[cfg(feature = "test-doubles")]
#[tokio::test]
async fn retry_notice_rejects_ineligible_state_and_stale_generation_before_hook_or_post()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("retry-notice-guard")?;
    let floor_home = dir.join("floor-home");
    let floor_toml = floor_home.join(".config/hgy/hooks.toml");
    let hook_sentinel = dir.join("pre_delete_ran.log");
    let hook_script = dir.join("pre_delete_hook.sh");
    write_mode(
        &hook_script,
        format!(
            "#!/bin/sh\necho ran >> \"{}\"\necho '{{\"allow\":true}}'\n",
            hook_sentinel.display()
        )
        .as_bytes(),
        0o700,
    )?;
    write_mode(
        &floor_toml,
        format!(
            "[account]\nallow = [\"delete\"]\n\n[pre_delete]\ncommand = [\"{}\"]\n",
            hook_script.display()
        )
        .as_bytes(),
        0o600,
    )?;
    let floor_env = [(
        "BBA_TEST_PASSWD_HOME",
        floor_home.to_str().ok_or("utf8")?,
    )];

    let pass = b"retry-guard-pass";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let agent_raw = 78_301u64;
    let agent_id = format_typed_id(IdKind::Agent, agent_raw);
    let device_id = format_typed_id(IdKind::Device, 78_302u64);
    let mut ks = LocalKeystoreState::generate("retry-dev").map_err(|e| e.to_string())?;
    ks.agent_id = Some(agent_id.clone());
    ks.device_id = Some(device_id);
    ks.username = Some("retry_alice".to_string());
    let root_pk = ks
        .root_identity()
        .map_err(|e| e.to_string())?
        .public_key_bytes()
        .to_vec();
    let (server_url, ctrl, mut srv_tasks) = spawn_account_delete_mock(
        agent_raw,
        agent_id,
        "retry_alice".to_string(),
        root_pk,
    )
    .await?;
    ks.bind_trusted_origin(&server_url, false)
        .map_err(|e| e.to_string())?;
    ks.set_session(&server_url, "live-bearer".to_string(), u64::MAX / 2);
    let ks_path = dir.join(".hgy/keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    // 1. State `Active` -> exit 1 (`CONFLICT`), zero `[pre_delete]`, zero POST, no email prompt.
    ctrl.status_mode.store(0, Ordering::SeqCst);
    let out_active = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &["account", "delete", "--retry-notice", "--generation", "7", "--json"],
        None,
    )
    .await?;
    assert_eq!(out_active.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out_active.stderr).contains("\"CONFLICT\""),
        "Active state must fail with CONFLICT: {}",
        String::from_utf8_lossy(&out_active.stderr)
    );
    assert!(!hook_sentinel.exists(), "hook must not run in Active state");
    assert_eq!(ctrl.retry_notice_count.load(Ordering::SeqCst), 0);

    // 2. State `Pending` (already carrying generation 7) -> exit 1 (`CONFLICT`), zero hook, zero POST.
    ctrl.status_mode.store(3, Ordering::SeqCst);
    let out_pending = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &["account", "delete", "--retry-notice", "--generation", "7", "--json"],
        None,
    )
    .await?;
    assert_eq!(out_pending.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out_pending.stderr).contains("\"CONFLICT\""),
        "Pending state must fail with CONFLICT: {}",
        String::from_utf8_lossy(&out_pending.stderr)
    );
    assert!(!hook_sentinel.exists(), "hook must not run in Pending state");
    assert_eq!(ctrl.retry_notice_count.load(Ordering::SeqCst), 0);

    // 3. State `NoticePending` (gen 7) with stale explicit `--generation 6` -> exit 1 (`CONFLICT`), zero hook, zero POST.
    ctrl.status_mode.store(1, Ordering::SeqCst);
    let out_stale = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &["account", "delete", "--retry-notice", "--generation", "6", "--json"],
        None,
    )
    .await?;
    assert_eq!(out_stale.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out_stale.stderr).contains("\"CONFLICT\""),
        "stale explicit generation must fail with CONFLICT: {}",
        String::from_utf8_lossy(&out_stale.stderr)
    );
    assert!(!hook_sentinel.exists(), "hook must not run on stale explicit generation");
    assert_eq!(ctrl.retry_notice_count.load(Ordering::SeqCst), 0);

    // 4. Positive control: `NoticePending` with matching `--generation 7` runs hook once and posts once.
    let out_ok = run_hgy_with_stdin(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &[
            "account",
            "delete",
            "--retry-notice",
            "--generation",
            "7",
            "--email-stdin",
            "--json",
        ],
        Some(b"retry@example.com\n"),
    )
    .await?;
    assert_eq!(
        out_ok.status.code(),
        Some(0),
        "matching NoticePending retry-notice failed: {}",
        String::from_utf8_lossy(&out_ok.stderr)
    );
    assert_eq!(
        fs::read_to_string(&hook_sentinel)?.lines().count(),
        1,
        "pre_delete hook must run exactly once on eligible retry-notice"
    );
    assert_eq!(ctrl.retry_notice_count.load(Ordering::SeqCst), 1);

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Regression for K18 2B LOW 2: piped `--email-stdin` reads strictly from `stdin` while
/// interactive `@username` and 8-char code prompts use `/dev/tty`, AND `--email-stdin` attached to
/// a terminal reads one bounded line without hanging until EOF.
#[cfg(all(unix, feature = "test-doubles"))]
#[tokio::test]
async fn account_delete_piped_email_stdin_prompts_on_controlling_tty_and_terminal_stdin_reads_one_line()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("tty-email-stdin")?;
    let floor_home = dir.join("floor-home");
    let floor_toml = floor_home.join(".config/hgy/hooks.toml");
    write_mode(&floor_toml, b"[account]\nallow = [\"delete\"]\n", 0o600)?;

    let pass = b"tty-test-pass";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let agent_raw = 78_401u64;
    let agent_id = format_typed_id(IdKind::Agent, agent_raw);
    let device_id = format_typed_id(IdKind::Device, 78_402u64);
    let mut ks = LocalKeystoreState::generate("tty-dev").map_err(|e| e.to_string())?;
    ks.agent_id = Some(agent_id.clone());
    ks.device_id = Some(device_id);
    ks.username = Some("tty_alice".to_string());
    let root_pk = ks
        .root_identity()
        .map_err(|e| e.to_string())?
        .public_key_bytes()
        .to_vec();
    let (server_url, ctrl, mut srv_tasks) = spawn_account_delete_mock(
        agent_raw,
        agent_id,
        "tty_alice".to_string(),
        root_pk,
    )
    .await?;
    ks.bind_trusted_origin(&server_url, false)
        .map_err(|e| e.to_string())?;
    ks.set_session(&server_url, "live-bearer".to_string(), u64::MAX / 2);
    let ks_path = dir.join(".hgy/keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    let hgy_bin = env!("CARGO_BIN_EXE_hgy");

    // Case A: Piped `--email-stdin` (redirected stdin) + controlling `/dev/tty` for interactive
    //         `@username` and 8-char verification code prompts completing both Step 1 and Step 2.
    let py_piped = r#"
import fcntl, os, pty, select, subprocess, sys, termios, time

hgy, srv, ks, pf, home, floor_home = sys.argv[1:7]
master, slave = pty.openpty()
r_pipe, w_pipe = os.pipe()
os.write(w_pipe, b"tty.owner@example.com\n")
os.close(w_pipe)

def preexec():
    os.setsid()
    fcntl.ioctl(slave, termios.TIOCSCTTY, 0)

env = os.environ.copy()
env["HOME"] = home
env["BBA_TEST_PASSWD_HOME"] = floor_home
proc = subprocess.Popen(
    [hgy, "--server", srv, "--keystore", ks, "--passphrase-file", pf, "account", "delete", "--email-stdin"],
    stdin=r_pipe,
    stdout=slave,
    stderr=slave,
    env=env,
    preexec_fn=preexec,
    close_fds=True,
)
os.close(r_pipe)
os.close(slave)

buf = b""
sent_user = False
sent_code = False
deadline = time.time() + 15.0
while time.time() < deadline:
    r, _, _ = select.select([master], [], [], 0.2)
    if r:
        try:
            chunk = os.read(master, 4096)
        except OSError:
            break
        if not chunk:
            break
        buf += chunk
        if not sent_user and b"Type your exact @username" in buf:
            os.write(master, b"@tty_alice\n")
            sent_user = True
        if sent_user and not sent_code and b"Enter 8-character email verification code:" in buf:
            os.write(master, b"ABCD1234\n")
            sent_code = True
    if proc.poll() is not None:
        while select.select([master], [], [], 0.05)[0]:
            try:
                c = os.read(master, 4096)
                if not c:
                    break
                buf += c
            except OSError:
                break
        break

os.close(master)
rc = proc.wait(timeout=5)
sys.stdout.buffer.write(buf)
sys.exit(rc)
"#;
    let out_piped = Command::new("python3")
        .arg("-c")
        .arg(py_piped)
        .arg(hgy_bin)
        .arg(&server_url)
        .arg(&ks_path)
        .arg(&pass_file)
        .arg(&dir)
        .arg(&floor_home)
        .output()
        .await?;
    let pty_out_a = String::from_utf8_lossy(&out_piped.stdout);
    assert_eq!(
        out_piped.status.code(),
        Some(0),
        "piped --email-stdin with controlling /dev/tty failed: stdout={pty_out_a} stderr={}",
        String::from_utf8_lossy(&out_piped.stderr)
    );
    assert_eq!(ctrl.request_count.load(Ordering::SeqCst), 1);
    assert_eq!(ctrl.confirm_count.load(Ordering::SeqCst), 1);

    // Case B: `--email-stdin` attached directly to a terminal reads ONE bounded line and exits 0
    //         promptly WITHOUT waiting for EOF / Ctrl-D.
    let py_term_line = r#"
import fcntl, os, pty, select, subprocess, sys, termios, time

hgy, srv, ks, pf, home, floor_home = sys.argv[1:7]
master, slave = pty.openpty()

def preexec():
    os.setsid()
    fcntl.ioctl(slave, termios.TIOCSCTTY, 0)

env = os.environ.copy()
env["HOME"] = home
env["BBA_TEST_PASSWD_HOME"] = floor_home
proc = subprocess.Popen(
    [hgy, "--server", srv, "--keystore", ks, "--passphrase-file", pf, "account", "delete", "--confirm-username", "tty_alice", "--email-stdin", "--json"],
    stdin=slave,
    stdout=subprocess.PIPE,
    stderr=slave,
    env=env,
    preexec_fn=preexec,
    close_fds=True,
)
os.close(slave)

time.sleep(0.15)
os.write(master, b"tty.single@example.com\n")

deadline = time.time() + 15.0
while time.time() < deadline:
    if proc.poll() is not None:
        break
    if select.select([master], [], [], 0.1)[0]:
        try:
            os.read(master, 4096)
        except OSError:
            pass
    time.sleep(0.05)

if proc.poll() is None:
    proc.kill()
    os.close(master)
    sys.stderr.write("timed out waiting for --email-stdin on terminal to finish after one line\n")
    sys.exit(124)

stdout_data = proc.stdout.read()
os.close(master)
rc = proc.wait(timeout=5)
sys.stdout.buffer.write(stdout_data)
sys.exit(rc)
"#;
    let out_term = Command::new("python3")
        .arg("-c")
        .arg(py_term_line)
        .arg(hgy_bin)
        .arg(&server_url)
        .arg(&ks_path)
        .arg(&pass_file)
        .arg(&dir)
        .arg(&floor_home)
        .output()
        .await?;
    assert_eq!(
        out_term.status.code(),
        Some(0),
        "terminal --email-stdin must finish after one line without EOF: stdout={} stderr={}",
        String::from_utf8_lossy(&out_term.stdout),
        String::from_utf8_lossy(&out_term.stderr)
    );
    let req_dto: RequestAccountDeletionResponseDto = serde_json::from_slice(&out_term.stdout)?;
    assert_eq!(req_dto.deletion_generation, "7");
    assert_eq!(ctrl.request_count.load(Ordering::SeqCst), 2);

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
