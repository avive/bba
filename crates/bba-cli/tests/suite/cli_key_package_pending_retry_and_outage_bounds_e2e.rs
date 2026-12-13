//! End-to-end regression tests for durable PQ-MLS KeyPackage pending-upload retry and outage
//! pool bounds:
//!
//! 1. Failed renewal recovery across process restart: when `key_packages_uploaded == true` and
//!    the local KeyPackage pool is low (`< 2` live single-use), a failed `POST /v1/mls/key-packages`
//!    persists `pending_key_packages_upload` alongside the generated private init keys. An
//!    immediate restart skips re-uploading within the backoff window (0 HTTP calls, 0 new bundles),
//!    and a restart after backoff recovers by uploading the EXACT same 5 KeyPackages even though
//!    `local_key_package_inventory_at` now sees them as live locally.
//! 2. Persistent outage on initial publication (`key_packages_uploaded == false`) retries the
//!    EXACT same persisted batch (respecting backoff on best-effort commands and bypassing backoff
//!    on `--upload-key-packages`) without ever growing the local OpenMLS KeyPackage pool beyond 5.
//! 3. Already-claimed `409 Conflict` recovery clears `pending_key_packages_upload` and marks
//!    `key_packages_uploaded = true` when a previous upload landed before a lost HTTP response.

use bba_cli::keystore::load_keystore;
use bba_cli::mls_state::{
    KeyPackageServerPoolStateV1, PendingKeyPackagesUploadV1, acquire_mls_state_lock,
    load_or_init_mls_state, save_mls_state_locked,
};
use bba_crypto::{canonical_auth_challenge_bytes, verify_ml_dsa_87};
use bba_proto::{
    AuthChallengeRequestDto, AuthChallengeResponseDto, AuthSessionRequestDto,
    AuthSessionResponseDto, DmListResponseDto, EncryptedChannelMessageViewDto, IdKind,
    MlsCommitViewDto, MlsWelcomeViewDto, UploadKeyPackagesRequestDto, UploadKeyPackagesResponseDto,
    b64_decode, b64_encode, format_typed_id, parse_typed_id,
};
use http::StatusCode;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

#[derive(Clone, Copy)]
enum KpUploadMode {
    Fail503,
    Ok200,
    Ok200WithSingleUse(usize),
    /// Simulates a server whose single-use pool was exhausted by third-party `/claim` calls:
    /// returns `single_use_available: 0` on a 1-item last-resort probe and `4` once 4 fresh
    /// single-use KeyPackages are uploaded.
    ProbeEmptyThenRefill,
    ConflictAlreadyClaimed409,
}

#[derive(Clone, Debug)]
struct RecordedKpUpload {
    client_nonce_b64: String,
    items: Vec<(bool, String)>,
}

struct MockKpState {
    agent_id: u64,
    device_id: u64,
    sig_pk: Vec<u8>,
    challenges: HashMap<String, [u8; 32]>,
    session_token: Option<String>,
    kp_mode: KpUploadMode,
    uploads: Vec<RecordedKpUpload>,
}

enum ControlMsg {
    SetMode(KpUploadMode, oneshot::Sender<()>),
    TakeUploads(oneshot::Sender<Vec<RecordedKpUpload>>),
    Shutdown,
}

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "bba-kp-pending-test-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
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
    args: &[&str],
) -> std::io::Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bba"));
    cmd.args(args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("BBA_SERVER", server_url)
        .env("BBA_KEYSTORE", keystore)
        .env("BBA_PASSPHRASE_FILE", pass_file);
    cmd.output().await
}

fn json_resp(
    status: StatusCode,
    body: &impl serde::Serialize,
) -> (StatusCode, Vec<u8>) {
    (status, serde_json::to_vec(body).unwrap_or_default())
}

fn handle_request(
    method: &str,
    raw_target: &str,
    auth_hdr: Option<&str>,
    body_bytes: &[u8],
    st: &mut MockKpState,
) -> (StatusCode, Vec<u8>) {
    let path = raw_target
        .split_once('?')
        .map_or(raw_target, |(p, _)| p);
    let authed = auth_hdr
        .and_then(|h| h.strip_prefix("Bearer "))
        .is_some_and(|tok| st.session_token.as_deref() == Some(tok));

    match (method, path) {
        ("POST", "/v1/auth/challenge") => {
            let dto: AuthChallengeRequestDto = match serde_json::from_slice(body_bytes) {
                Ok(v) => v,
                Err(e) => {
                    return json_resp(
                        StatusCode::BAD_REQUEST,
                        &json!({ "code": "INVALID_INPUT", "message": e.to_string(), "retryable": false }),
                    );
                }
            };
            let aid = parse_typed_id(IdKind::Agent, &dto.agent_id).unwrap_or(0);
            let did = parse_typed_id(IdKind::Device, &dto.device_id).unwrap_or(0);
            if aid != st.agent_id || did != st.device_id {
                return json_resp(
                    StatusCode::UNAUTHORIZED,
                    &json!({ "code": "UNAUTHORIZED", "message": "unknown device", "retryable": false }),
                );
            }
            let chal_id = format!("chal_{}", st.challenges.len() + 1);
            let chal_bytes = [0x42u8; 32];
            st.challenges.insert(chal_id.clone(), chal_bytes);
            json_resp(
                StatusCode::OK,
                &AuthChallengeResponseDto {
                    challenge_id: chal_id,
                    challenge_b64: b64_encode(&chal_bytes),
                    expires_at_ms: 9_999_999_999_999,
                    agent_id: None,
                },
            )
        }
        ("POST", "/v1/auth/session") => {
            let dto: AuthSessionRequestDto = match serde_json::from_slice(body_bytes) {
                Ok(v) => v,
                Err(e) => {
                    return json_resp(
                        StatusCode::BAD_REQUEST,
                        &json!({ "code": "INVALID_INPUT", "message": e.to_string(), "retryable": false }),
                    );
                }
            };
            let Some(chal_bytes) = st.challenges.remove(&dto.challenge_id) else {
                return json_resp(
                    StatusCode::UNAUTHORIZED,
                    &json!({ "code": "UNAUTHORIZED", "message": "missing challenge", "retryable": false }),
                );
            };
            let canonical = canonical_auth_challenge_bytes(
                dto.protocol_version,
                dto.signature_suite,
                st.agent_id,
                st.device_id,
                &dto.challenge_id,
                &chal_bytes,
            );
            let sig = b64_decode(&dto.device_signature_b64).unwrap_or_default();
            if verify_ml_dsa_87(&st.sig_pk, &canonical, &sig).is_err() {
                return json_resp(
                    StatusCode::UNAUTHORIZED,
                    &json!({ "code": "INVALID_SIGNATURE", "message": "invalid sig", "retryable": false }),
                );
            }
            let tok = "bba_mock_kp_pending_tok".to_string();
            st.session_token = Some(tok.clone());
            json_resp(
                StatusCode::OK,
                &AuthSessionResponseDto {
                    session_token: tok,
                    expires_at_ms: 9_999_999_999_999,
                },
            )
        }
        ("GET", "/v1/dms") => {
            if !authed {
                return json_resp(
                    StatusCode::UNAUTHORIZED,
                    &json!({ "code": "UNAUTHORIZED", "message": "missing session", "retryable": false }),
                );
            }
            json_resp(
                StatusCode::OK,
                &DmListResponseDto {
                    dms: Vec::new(),
                    next_cursor: None,
                },
            )
        }
        ("GET", "/v1/mls/welcomes") => {
            if !authed {
                return json_resp(
                    StatusCode::UNAUTHORIZED,
                    &json!({ "code": "UNAUTHORIZED", "message": "missing session", "retryable": false }),
                );
            }
            json_resp(StatusCode::OK, &Vec::<MlsWelcomeViewDto>::new())
        }
        ("GET", p) if p.starts_with("/v1/channels/") && p.ends_with("/messages") => {
            if !authed {
                return json_resp(
                    StatusCode::UNAUTHORIZED,
                    &json!({ "code": "UNAUTHORIZED", "message": "missing session", "retryable": false }),
                );
            }
            json_resp(StatusCode::OK, &Vec::<EncryptedChannelMessageViewDto>::new())
        }
        ("GET", p) if p.starts_with("/v1/channels/") && p.ends_with("/mls/commits") => {
            if !authed {
                return json_resp(
                    StatusCode::UNAUTHORIZED,
                    &json!({ "code": "UNAUTHORIZED", "message": "missing session", "retryable": false }),
                );
            }
            json_resp(StatusCode::OK, &Vec::<MlsCommitViewDto>::new())
        }
        ("POST", "/v1/mls/key-packages") => {
            if !authed {
                return json_resp(
                    StatusCode::UNAUTHORIZED,
                    &json!({ "code": "UNAUTHORIZED", "message": "missing session", "retryable": false }),
                );
            }
            let dto: UploadKeyPackagesRequestDto = match serde_json::from_slice(body_bytes) {
                Ok(v) => v,
                Err(e) => {
                    return json_resp(
                        StatusCode::BAD_REQUEST,
                        &json!({ "code": "INVALID_INPUT", "message": e.to_string(), "retryable": false }),
                    );
                }
            };
            st.uploads.push(RecordedKpUpload {
                client_nonce_b64: dto.client_nonce_b64.clone(),
                items: dto
                    .key_packages
                    .iter()
                    .map(|item| (item.is_last_resort, item.key_package_b64.clone()))
                    .collect(),
            });
            match st.kp_mode {
                KpUploadMode::Fail503 => json_resp(
                    StatusCode::SERVICE_UNAVAILABLE,
                    &json!({
                        "code": "SERVICE_UNAVAILABLE",
                        "message": "temporary key-package store outage",
                        "retryable": true,
                    }),
                ),
                KpUploadMode::ConflictAlreadyClaimed409 => json_resp(
                    StatusCode::CONFLICT,
                    &json!({
                        "code": "CONFLICT",
                        "message": "single-use PQ-MLS KeyPackage was already claimed and cannot be re-uploaded",
                        "retryable": false,
                    }),
                ),
                KpUploadMode::Ok200 => {
                    let ids: Vec<String> = (1..=dto.key_packages.len())
                        .map(|i| format_typed_id(IdKind::Event, 90_000 + i as u64))
                        .collect();
                    json_resp(
                        StatusCode::OK,
                        &UploadKeyPackagesResponseDto {
                            device_id: format_typed_id(IdKind::Device, st.device_id),
                            uploaded_ids: ids,
                            single_use_available: 4,
                            has_last_resort: true,
                        },
                    )
                }
                KpUploadMode::Ok200WithSingleUse(avail) => {
                    let ids: Vec<String> = (1..=dto.key_packages.len())
                        .map(|i| format_typed_id(IdKind::Event, 91_000 + i as u64))
                        .collect();
                    json_resp(
                        StatusCode::OK,
                        &UploadKeyPackagesResponseDto {
                            device_id: format_typed_id(IdKind::Device, st.device_id),
                            uploaded_ids: ids,
                            single_use_available: avail,
                            has_last_resort: true,
                        },
                    )
                }
                KpUploadMode::ProbeEmptyThenRefill => {
                    let added_single_use = dto
                        .key_packages
                        .iter()
                        .filter(|kp| !kp.is_last_resort)
                        .count();
                    let ids: Vec<String> = (1..=dto.key_packages.len())
                        .map(|i| format_typed_id(IdKind::Event, 92_000 + i as u64))
                        .collect();
                    json_resp(
                        StatusCode::OK,
                        &UploadKeyPackagesResponseDto {
                            device_id: format_typed_id(IdKind::Device, st.device_id),
                            uploaded_ids: ids,
                            single_use_available: added_single_use,
                            has_last_resort: true,
                        },
                    )
                }
            }
        }
        _ => json_resp(
            StatusCode::NOT_FOUND,
            &json!({ "code": "NOT_FOUND", "message": format!("unmocked route {method} {path}"), "retryable": false }),
        ),
    }
}

async fn spawn_mock_kp_server(
    mut state: MockKpState,
) -> std::io::Result<(String, mpsc::UnboundedSender<ControlMsg>, JoinSet<()>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (ctrl_tx, mut ctrl_rx) = mpsc::unbounded_channel::<ControlMsg>();
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        loop {
            tokio::select! {
                ctrl = ctrl_rx.recv() => {
                    match ctrl {
                        Some(ControlMsg::SetMode(mode, ack)) => {
                            state.kp_mode = mode;
                            let _ = ack.send(());
                        }
                        Some(ControlMsg::TakeUploads(reply)) => {
                            let taken = std::mem::take(&mut state.uploads);
                            let _ = reply.send(taken);
                        }
                        Some(ControlMsg::Shutdown) | None => break,
                    }
                }
                accepted = listener.accept() => {
                    let Ok((mut stream, _)) = accepted else {
                        break;
                    };
                    let mut buf = Vec::with_capacity(4096);
                    let mut tmp = [0u8; 4096];
                    let mut header_end: Option<usize> = None;
                    let mut content_len: usize = 0;
                    loop {
                        match stream.read(&mut tmp).await {
                            Ok(0) => break,
                            Ok(n) => {
                                buf.extend_from_slice(&tmp[..n]);
                                if header_end.is_none()
                                    && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
                                {
                                    header_end = Some(pos + 4);
                                    let hdr_str = String::from_utf8_lossy(&buf[..pos]);
                                    for line in hdr_str.lines().skip(1) {
                                        if let Some((k, v)) = line.split_once(':')
                                            && k.trim().eq_ignore_ascii_case("content-length")
                                        {
                                            content_len = v.trim().parse().unwrap_or(0);
                                        }
                                    }
                                }
                                if let Some(end) = header_end
                                    && buf.len() >= end + content_len
                                {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    let Some(end) = header_end else {
                        continue;
                    };
                    let hdr_str = String::from_utf8_lossy(&buf[..end - 4]);
                    let mut lines = hdr_str.lines();
                    let Some(req_line) = lines.next() else {
                        continue;
                    };
                    let mut parts = req_line.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let target = parts.next().unwrap_or("");
                    let mut auth_hdr: Option<String> = None;
                    for line in lines {
                        if let Some((k, v)) = line.split_once(':')
                            && k.trim().eq_ignore_ascii_case("authorization")
                        {
                            auth_hdr = Some(v.trim().to_string());
                        }
                    }
                    let body = &buf[end..buf.len().min(end + content_len)];
                    let (status, resp_body) =
                        handle_request(method, target, auth_hdr.as_deref(), body, &mut state);
                    let resp_head = format!(
                        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        status.as_u16(),
                        status.canonical_reason().unwrap_or("OK"),
                        resp_body.len(),
                    );
                    let _ = stream.write_all(resp_head.as_bytes()).await;
                    let _ = stream.write_all(&resp_body).await;
                    let _ = stream.shutdown().await;
                }
            }
        }
    });
    Ok((format!("http://{addr}"), ctrl_tx, tasks))
}

async fn set_mode(
    ctrl: &mpsc::UnboundedSender<ControlMsg>,
    mode: KpUploadMode,
) -> Result<(), Box<dyn std::error::Error>> {
    let (tx, rx) = oneshot::channel();
    ctrl.send(ControlMsg::SetMode(mode, tx))
        .map_err(|_| "mock server dropped before set_mode")?;
    rx.await.map_err(|_| "mock server dropped mode ack")?;
    Ok(())
}

async fn take_uploads(
    ctrl: &mpsc::UnboundedSender<ControlMsg>,
) -> Result<Vec<RecordedKpUpload>, Box<dyn std::error::Error>> {
    let (tx, rx) = oneshot::channel();
    ctrl.send(ControlMsg::TakeUploads(tx))
        .map_err(|_| "mock server dropped before take_uploads")?;
    Ok(rx.await.map_err(|_| "mock server dropped uploads reply")?)
}

#[tokio::test]
async fn failed_kp_renewal_recovers_after_restart_and_outage_bounds_local_pool()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("pending-kp-retry")?;
    let pass_str = "pending-kp-retry-passphrase";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass_str.as_bytes(), 0o600)?;

    // =========================================================================
    // Scenario A: Failed renewal -> restart -> backoff skip -> exact-batch recovery
    // =========================================================================
    let home_a = dir.join("home-a");
    fs::create_dir_all(&home_a)?;
    let ks_a = home_a.join("keystore.json");
    let mls_a = home_a.join("mls-state.enc");
    let agent_a_raw = 710_001u64;
    let dev_a_raw = 720_001u64;
    let agent_a = format_typed_id(IdKind::Agent, agent_a_raw);
    let dev_a = format_typed_id(IdKind::Device, dev_a_raw);

    let init_a = run_bba(
        &home_a,
        "http://127.0.0.1:9",
        &ks_a,
        &pass_file,
        &["init", "--label", "alice-renew"],
    )
    .await?;
    assert_eq!(init_a.status.code(), Some(0));
    let ks_a_loaded = load_keystore(&ks_a, pass_str.as_bytes())?;
    let sig_pk_a = ks_a_loaded.device_signer()?.public_key_bytes().to_vec();

    let (server_a, ctrl_a, mut handle_a) = spawn_mock_kp_server(MockKpState {
        agent_id: agent_a_raw,
        device_id: dev_a_raw,
        sig_pk: sig_pk_a,
        challenges: HashMap::new(),
        session_token: None,
        kp_mode: KpUploadMode::Fail503,
        uploads: Vec::new(),
    })
    .await?;

    let bind_a = run_bba(
        &home_a,
        &server_a,
        &ks_a,
        &pass_file,
        &["device", "bind", "--agent", &agent_a, "--device", &dev_a],
    )
    .await?;
    assert_eq!(bind_a.status.code(), Some(0));

    // Seed `mls-state.enc` with `key_packages_uploaded = true` and a LOW local KeyPackage pool
    // (only 1 single-use + 1 last-resort -> `< MIN_LIVE_SINGLE_USE_KEY_PACKAGES = 2`), so the
    // very next `bba dm list` triggers renewal.
    let dev_signer_a = load_keystore(&ks_a, pass_str.as_bytes())?.device_signer()?;
    {
        let lock = acquire_mls_state_lock(&mls_a)?;
        let (mut st, client, _) = load_or_init_mls_state(
            &mls_a,
            pass_str.as_bytes(),
            &agent_a,
            &dev_a,
            &server_a,
            &dev_signer_a,
            1_770_000_000_000,
        )?;
        let _ = client.create_key_package_bytes(false)?;
        let _ = client.create_key_package_bytes(true)?;
        st.key_packages_uploaded = true;
        st.sync_from_client(&client, &BTreeMap::new())?;
        save_mls_state_locked(&mls_a, pass_str.as_bytes(), &mut st, &lock)?;
    }

    // Attempt 1 (under 503 outage): renewal generates 5 fresh bundles (local pool 2 -> 7), saves
    // `pending_key_packages_upload`, attempts POST, gets 503, and records backoff.
    let out_a1 = run_bba(&home_a, &server_a, &ks_a, &pass_file, &["dm", "list"]).await?;
    assert_eq!(
        out_a1.status.code(),
        Some(0),
        "best-effort renewal failure during `dm list` must not fail command: {}",
        String::from_utf8_lossy(&out_a1.stderr)
    );
    let uploads_a1 = take_uploads(&ctrl_a).await?;
    assert_eq!(uploads_a1.len(), 1, "expected 1 failed renewal upload attempt");
    assert_eq!(uploads_a1[0].items.len(), 5);
    let first_renewal_items = uploads_a1[0].items.clone();
    let first_renewal_nonce = uploads_a1[0].client_nonce_b64.clone();

    // Verify disk state after Process 1 exits: pending batch persisted, backoff set, local pool = 7
    // (which makes `pool_low == false` on restart!).
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    {
        let (st, client, _) = load_or_init_mls_state(
            &mls_a,
            pass_str.as_bytes(),
            &agent_a,
            &dev_a,
            &server_a,
            &dev_signer_a,
            now_secs * 1_000,
        )?;
        let Some(pending) = st.pending_key_packages_upload.as_ref() else {
            return Err("failed renewal must persist pending_key_packages_upload".into());
        };
        assert_eq!(pending.items.len(), 5);
        assert_eq!(pending.failed_attempts, 1);
        assert!(pending.next_retry_after_ms > 0);
        assert_eq!(
            client.local_key_package_inventory_at(now_secs + 7 * 86_400),
            (7, 5, 2)
        );
    }

    // Attempt 2 (fresh restart immediately within 2s backoff): MUST make 0 POST calls and generate
    // 0 new local KeyPackages!
    let out_a2 = run_bba(&home_a, &server_a, &ks_a, &pass_file, &["dm", "list"]).await?;
    assert_eq!(out_a2.status.code(), Some(0));
    let uploads_a2 = take_uploads(&ctrl_a).await?;
    assert!(
        uploads_a2.is_empty(),
        "best-effort command inside backoff window must not hammer /v1/mls/key-packages"
    );

    // Server heals -> wait for 2s base backoff to elapse -> Attempt 3 (fresh restart) MUST retry
    // and publish the EXACT same 5 KeyPackages with a fresh nonce, then clear pending state!
    set_mode(&ctrl_a, KpUploadMode::Ok200).await?;
    tokio::time::sleep(Duration::from_millis(2_150)).await;

    let out_a3 = run_bba(&home_a, &server_a, &ks_a, &pass_file, &["dm", "list"]).await?;
    assert_eq!(out_a3.status.code(), Some(0));
    let uploads_a3 = take_uploads(&ctrl_a).await?;
    assert_eq!(
        uploads_a3.len(),
        1,
        "restarted process after backoff must retry persisted pending renewal batch even though local pool now looks healthy"
    );
    assert_eq!(
        uploads_a3[0].items, first_renewal_items,
        "recovery upload must reuse the exact persisted KeyPackage batch"
    );
    assert_ne!(
        uploads_a3[0].client_nonce_b64, first_renewal_nonce,
        "retry must sign with a fresh client nonce"
    );

    // Confirm pending batch is cleared and local OpenMLS pool never grew past 7.
    {
        let (st, client, _) = load_or_init_mls_state(
            &mls_a,
            pass_str.as_bytes(),
            &agent_a,
            &dev_a,
            &server_a,
            &dev_signer_a,
            now_secs * 1_000,
        )?;
        assert!(
            st.pending_key_packages_upload.is_none(),
            "pending_key_packages_upload must clear after server acknowledgement"
        );
        assert!(st.key_packages_uploaded);
        assert_eq!(
            client.local_key_package_inventory_at(now_secs + 7 * 86_400),
            (7, 5, 2)
        );
    }

    // Attempt 4: settled — zero further uploads.
    let out_a4 = run_bba(&home_a, &server_a, &ks_a, &pass_file, &["dm", "list"]).await?;
    assert_eq!(out_a4.status.code(), Some(0));
    assert!(take_uploads(&ctrl_a).await?.is_empty());

    let _ = ctrl_a.send(ControlMsg::Shutdown);
    while handle_a.join_next().await.is_some() {}

    // =========================================================================
    // Scenario B: Persistent outage on initial publication (`key_packages_uploaded == false`)
    // MUST NOT grow local KeyPackage pool; 409 already-claimed clears pending cleanly
    // =========================================================================
    let home_b = dir.join("home-b");
    fs::create_dir_all(&home_b)?;
    let ks_b = home_b.join("keystore.json");
    let mls_b = home_b.join("mls-state.enc");
    let agent_b_raw = 710_002u64;
    let dev_b_raw = 720_002u64;
    let agent_b = format_typed_id(IdKind::Agent, agent_b_raw);
    let dev_b = format_typed_id(IdKind::Device, dev_b_raw);

    let init_b = run_bba(
        &home_b,
        "http://127.0.0.1:9",
        &ks_b,
        &pass_file,
        &["init", "--label", "bob-outage"],
    )
    .await?;
    assert_eq!(init_b.status.code(), Some(0));
    let ks_b_loaded = load_keystore(&ks_b, pass_str.as_bytes())?;
    let sig_pk_b = ks_b_loaded.device_signer()?.public_key_bytes().to_vec();

    let (server_b, ctrl_b, mut handle_b) = spawn_mock_kp_server(MockKpState {
        agent_id: agent_b_raw,
        device_id: dev_b_raw,
        sig_pk: sig_pk_b,
        challenges: HashMap::new(),
        session_token: None,
        kp_mode: KpUploadMode::Fail503,
        uploads: Vec::new(),
    })
    .await?;

    let bind_b = run_bba(
        &home_b,
        &server_b,
        &ks_b,
        &pass_file,
        &["device", "bind", "--agent", &agent_b, "--device", &dev_b],
    )
    .await?;
    assert_eq!(bind_b.status.code(), Some(0));

    // Attempt 1 (`dm list`, best-effort): generates 5 bundles, gets 503.
    let out_b1 = run_bba(&home_b, &server_b, &ks_b, &pass_file, &["dm", "list"]).await?;
    assert_eq!(out_b1.status.code(), Some(0));
    // Attempt 2 (`dm list`, immediate within backoff): 0 POSTs, 0 new bundles.
    let out_b2 = run_bba(&home_b, &server_b, &ks_b, &pass_file, &["dm", "list"]).await?;
    assert_eq!(out_b2.status.code(), Some(0));
    // Attempts 3 & 4 (`channel sync-mls --upload-key-packages`, forced): bypass backoff, retry
    // the EXACT same 5 bundles, fail with 503, and NEVER generate new bundles!
    let out_b3 = run_bba(
        &home_b,
        &server_b,
        &ks_b,
        &pass_file,
        &["channel", "sync-mls", "--upload-key-packages"],
    )
    .await?;
    assert_ne!(
        out_b3.status.code(),
        Some(0),
        "explicit --upload-key-packages must report server 503 failure"
    );
    let out_b4 = run_bba(
        &home_b,
        &server_b,
        &ks_b,
        &pass_file,
        &["channel", "sync-mls", "--upload-key-packages"],
    )
    .await?;
    assert_ne!(out_b4.status.code(), Some(0));

    let uploads_b = take_uploads(&ctrl_b).await?;
    assert_eq!(
        uploads_b.len(),
        3,
        "expected 1 initial + 0 backoff-skipped + 2 forced uploads"
    );
    assert_eq!(uploads_b[0].items.len(), 5);
    assert_eq!(uploads_b[1].items, uploads_b[0].items);
    assert_eq!(uploads_b[2].items, uploads_b[0].items);

    let dev_signer_b = load_keystore(&ks_b, pass_str.as_bytes())?.device_signer()?;
    {
        let (st, client, _) = load_or_init_mls_state(
            &mls_b,
            pass_str.as_bytes(),
            &agent_b,
            &dev_b,
            &server_b,
            &dev_signer_b,
            now_secs * 1_000,
        )?;
        assert!(!st.key_packages_uploaded);
        let Some(pending) = st.pending_key_packages_upload.as_ref() else {
            return Err("pending batch must remain persisted during outage".into());
        };
        assert_eq!(pending.failed_attempts, 3);
        assert_eq!(
            client.local_key_package_inventory_at(now_secs + 7 * 86_400),
            (5, 4, 1),
            "persistent outage must NEVER grow local KeyPackage pool beyond initial 5 bundles"
        );
    }

    // Lost-response recovery: server returns 409 ("already claimed") -> confirms batch landed
    // earlier and a peer already claimed from it -> clears pending & marks uploaded!
    set_mode(&ctrl_b, KpUploadMode::ConflictAlreadyClaimed409).await?;
    let out_b5 = run_bba(
        &home_b,
        &server_b,
        &ks_b,
        &pass_file,
        &["channel", "sync-mls", "--upload-key-packages"],
    )
    .await?;
    assert_eq!(
        out_b5.status.code(),
        Some(0),
        "409 already-claimed replay must settle cleanly: {}",
        String::from_utf8_lossy(&out_b5.stderr)
    );
    {
        let (st, client, _) = load_or_init_mls_state(
            &mls_b,
            pass_str.as_bytes(),
            &agent_b,
            &dev_b,
            &server_b,
            &dev_signer_b,
            now_secs * 1_000,
        )?;
        assert!(st.pending_key_packages_upload.is_none());
        assert!(st.key_packages_uploaded);
        assert_eq!(
            client.local_key_package_inventory_at(now_secs + 7 * 86_400),
            (5, 4, 1)
        );
    }

    let _ = ctrl_b.send(ControlMsg::Shutdown);
    while handle_b.join_next().await.is_some() {}

    // =========================================================================
    // Scenario C: Server-count-driven top-up + periodic zero-minting last-resort probe
    // (closes third-party `/v1/mls/key-packages/claim` exhaustion while local pool is full)
    // =========================================================================
    let home_c = dir.join("home-c");
    fs::create_dir_all(&home_c)?;
    let ks_c = home_c.join("keystore.json");
    let mls_c = home_c.join("mls-state.enc");
    let agent_c_raw = 710_003u64;
    let dev_c_raw = 720_003u64;
    let agent_c = format_typed_id(IdKind::Agent, agent_c_raw);
    let dev_c = format_typed_id(IdKind::Device, dev_c_raw);

    let init_c = run_bba(
        &home_c,
        "http://127.0.0.1:9",
        &ks_c,
        &pass_file,
        &["init", "--label", "carol-server-count"],
    )
    .await?;
    assert_eq!(init_c.status.code(), Some(0));
    let sig_pk_c = load_keystore(&ks_c, pass_str.as_bytes())?
        .device_signer()?
        .public_key_bytes()
        .to_vec();

    let (server_c, ctrl_c, mut handle_c) = spawn_mock_kp_server(MockKpState {
        agent_id: agent_c_raw,
        device_id: dev_c_raw,
        sig_pk: sig_pk_c,
        challenges: HashMap::new(),
        session_token: None,
        kp_mode: KpUploadMode::Ok200WithSingleUse(1),
        uploads: Vec::new(),
    })
    .await?;
    let bind_c = run_bba(
        &home_c,
        &server_c,
        &ks_c,
        &pass_file,
        &["device", "bind", "--agent", &agent_c, "--device", &dev_c],
    )
    .await?;
    assert_eq!(bind_c.status.code(), Some(0));

    // Initial upload receives `single_use_available: 1` (< 2) from server even though 4 single-use
    // bundles exist locally. The very next `dm list` MUST top up based on the server count!
    let out_c1 = run_bba(&home_c, &server_c, &ks_c, &pass_file, &["dm", "list"]).await?;
    assert_eq!(out_c1.status.code(), Some(0));
    assert_eq!(take_uploads(&ctrl_c).await?.len(), 1);

    set_mode(&ctrl_c, KpUploadMode::Ok200).await?;
    let out_c2 = run_bba(&home_c, &server_c, &ks_c, &pass_file, &["dm", "list"]).await?;
    assert_eq!(out_c2.status.code(), Some(0));
    let uploads_c2 = take_uploads(&ctrl_c).await?;
    assert_eq!(
        uploads_c2.len(),
        1,
        "server-reported single_use_available=1 must trigger top-up even when local pool is full"
    );
    assert_eq!(uploads_c2[0].items.len(), 5);

    // Now age `kp_server_pool.checked_at_ms` past the 6h probe interval while simulating a third
    // party draining all single-use packages on the server (`ProbeEmptyThenRefill`).
    let dev_signer_c = load_keystore(&ks_c, pass_str.as_bytes())?.device_signer()?;
    {
        let lock = acquire_mls_state_lock(&mls_c)?;
        let (mut st, _, _) = load_or_init_mls_state(
            &mls_c,
            pass_str.as_bytes(),
            &agent_c,
            &dev_c,
            &server_c,
            &dev_signer_c,
            now_secs * 1_000,
        )?;
        let pool = st
            .kp_server_pool
            .as_mut()
            .ok_or("expected kp_server_pool after successful upload")?;
        pool.checked_at_ms = 1;
        save_mls_state_locked(&mls_c, pass_str.as_bytes(), &mut st, &lock)?;
    }
    set_mode(&ctrl_c, KpUploadMode::ProbeEmptyThenRefill).await?;
    let out_c3 = run_bba(&home_c, &server_c, &ks_c, &pass_file, &["dm", "list"]).await?;
    assert_eq!(out_c3.status.code(), Some(0));
    let uploads_c3 = take_uploads(&ctrl_c).await?;
    assert_eq!(
        uploads_c3.len(),
        2,
        "stale server-count probe observing 0 single-use must immediately follow with a 5-item top-up"
    );
    assert_eq!(
        uploads_c3[0].items.len(),
        1,
        "probe must re-post strictly the existing 1 last-resort KeyPackage"
    );
    assert!(uploads_c3[0].items[0].0, "probe item must be is_last_resort");
    assert_eq!(
        uploads_c3[1].items.len(),
        5,
        "top-up after empty probe must upload 4 single-use + 1 last-resort"
    );

    // =========================================================================
    // Scenario D: Expiry-rollover pruning (never-accepted pending pruned immediately;
    // ambiguous-delivery expired bundles preserved until clean Welcome drain;
    // >90d-expired bundles pruned automatically)
    // =========================================================================
    // D1: Expired never-accepted pending batch (`had_ambiguous_delivery = false`) -> rollover
    // prunes the 5 expired unpublished bundles so local pool stays strictly 5 under 503 outage!
    let home_d = dir.join("home-d");
    fs::create_dir_all(&home_d)?;
    let ks_d = home_d.join("keystore.json");
    let mls_d = home_d.join("mls-state.enc");
    let agent_d_raw = 710_004u64;
    let dev_d_raw = 720_004u64;
    let agent_d = format_typed_id(IdKind::Agent, agent_d_raw);
    let dev_d = format_typed_id(IdKind::Device, dev_d_raw);

    let init_d = run_bba(
        &home_d,
        "http://127.0.0.1:9",
        &ks_d,
        &pass_file,
        &["init", "--label", "dave-prune"],
    )
    .await?;
    assert_eq!(init_d.status.code(), Some(0));
    let sig_pk_d = load_keystore(&ks_d, pass_str.as_bytes())?
        .device_signer()?
        .public_key_bytes()
        .to_vec();
    let (server_d, ctrl_d, mut handle_d) = spawn_mock_kp_server(MockKpState {
        agent_id: agent_d_raw,
        device_id: dev_d_raw,
        sig_pk: sig_pk_d,
        challenges: HashMap::new(),
        session_token: None,
        kp_mode: KpUploadMode::Fail503,
        uploads: Vec::new(),
    })
    .await?;
    let bind_d = run_bba(
        &home_d,
        &server_d,
        &ks_d,
        &pass_file,
        &["device", "bind", "--agent", &agent_d, "--device", &dev_d],
    )
    .await?;
    assert_eq!(bind_d.status.code(), Some(0));
    let dev_signer_d = load_keystore(&ks_d, pass_str.as_bytes())?.device_signer()?;

    // Seed 5 expired unpublished KeyPackages (`not_after = now - 60s`) with `had_ambiguous_delivery = false`.
    {
        let lock = acquire_mls_state_lock(&mls_d)?;
        let (mut st, client, _) = load_or_init_mls_state(
            &mls_d,
            pass_str.as_bytes(),
            &agent_d,
            &dev_d,
            &server_d,
            &dev_signer_d,
            now_secs * 1_000,
        )?;
        let mut expired_items = Vec::new();
        for _ in 0..4 {
            expired_items.push((
                false,
                client.create_key_package_with_lifetime_bytes(
                    false,
                    now_secs.saturating_sub(3_600),
                    now_secs.saturating_sub(60),
                )?,
            ));
        }
        expired_items.push((
            true,
            client.create_key_package_with_lifetime_bytes(
                true,
                now_secs.saturating_sub(3_600),
                now_secs.saturating_sub(60),
            )?,
        ));
        st.pending_key_packages_upload = Some(PendingKeyPackagesUploadV1 {
            items: expired_items,
            failed_attempts: 3,
            next_retry_after_ms: 0,
            had_ambiguous_delivery: false,
        });
        st.sync_from_client(&client, &BTreeMap::new())?;
        save_mls_state_locked(&mls_d, pass_str.as_bytes(), &mut st, &lock)?;
    }
    let out_d1 = run_bba(&home_d, &server_d, &ks_d, &pass_file, &["dm", "list"]).await?;
    assert_eq!(out_d1.status.code(), Some(0));
    {
        let (st, client, _) = load_or_init_mls_state(
            &mls_d,
            pass_str.as_bytes(),
            &agent_d,
            &dev_d,
            &server_d,
            &dev_signer_d,
            now_secs * 1_000,
        )?;
        assert!(st.pending_key_packages_upload.is_some());
        assert_eq!(
            client.local_key_package_inventory_at(now_secs + 7 * 86_400),
            (5, 4, 1),
            "expired never-accepted pending batch must be pruned on rollover so pool stays strictly 5"
        );
    }

    // D2: Ambiguous-delivery expired batch (`had_ambiguous_delivery = true`) MUST be preserved
    // during `dm list` (so an outstanding delayed Welcome is not stranded), then pruned once a
    // clean unfiltered `channel sync-mls` Welcome drain completes!
    // Also seed one 91-day-expired bundle (past 90d server Welcome TTL) to verify immediate prune!
    {
        let lock = acquire_mls_state_lock(&mls_d)?;
        let (mut st, client, _) = load_or_init_mls_state(
            &mls_d,
            pass_str.as_bytes(),
            &agent_d,
            &dev_d,
            &server_d,
            &dev_signer_d,
            now_secs * 1_000,
        )?;
        let _ = client.prune_expired_key_packages_at(u64::MAX);
        // 1 ancient (>90d expired) bundle — must prune on next `dm list` without Welcome drain
        let _ = client.create_key_package_with_lifetime_bytes(
            false,
            now_secs.saturating_sub(100 * 86_400),
            now_secs.saturating_sub(91 * 86_400),
        )?;
        // 5 recently-expired ambiguous bundles — must survive `dm list`, then prune on clean `sync-mls`
        let mut ambig_items = Vec::new();
        for _ in 0..4 {
            ambig_items.push((
                false,
                client.create_key_package_with_lifetime_bytes(
                    false,
                    now_secs.saturating_sub(3_600),
                    now_secs.saturating_sub(60),
                )?,
            ));
        }
        ambig_items.push((
            true,
            client.create_key_package_with_lifetime_bytes(
                true,
                now_secs.saturating_sub(3_600),
                now_secs.saturating_sub(60),
            )?,
        ));
        st.key_packages_uploaded = false;
        st.pending_key_packages_upload = Some(PendingKeyPackagesUploadV1 {
            items: ambig_items,
            failed_attempts: 1,
            next_retry_after_ms: 0,
            had_ambiguous_delivery: true,
        });
        st.sync_from_client(&client, &BTreeMap::new())?;
        save_mls_state_locked(&mls_d, pass_str.as_bytes(), &mut st, &lock)?;
    }
    let out_d2 = run_bba(&home_d, &server_d, &ks_d, &pass_file, &["dm", "list"]).await?;
    assert_eq!(out_d2.status.code(), Some(0));
    {
        let (_st, client, _) = load_or_init_mls_state(
            &mls_d,
            pass_str.as_bytes(),
            &agent_d,
            &dev_d,
            &server_d,
            &dev_signer_d,
            now_secs * 1_000,
        )?;
        // 1 ancient (>90d) bundle pruned; 5 ambiguous recently-expired bundles preserved + 5 new live = 10 total!
        assert_eq!(
            client.local_key_package_inventory_at(now_secs + 7 * 86_400),
            (10, 4, 1),
            "91d-expired bundle must prune immediately while recently-expired ambiguous bundles stay until Welcome drain"
        );
    }

    // Scenario E (best-effort read under 503 KP outage): seed an active channel group and run
    // `bba channel read <chn>` while server returns 503 on `/v1/mls/key-packages` -> MUST exit 0!
    let chn_e = format_typed_id(IdKind::Channel, 880_001);
    {
        let lock = acquire_mls_state_lock(&mls_d)?;
        let (mut st, mut client, _) = load_or_init_mls_state(
            &mls_d,
            pass_str.as_bytes(),
            &agent_d,
            &dev_d,
            &server_d,
            &dev_signer_d,
            now_secs * 1_000,
        )?;
        let grp = client.create_group_for_ds()?;
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_e.clone(), grp.group_id().as_slice().to_vec());
        // Expire pending retry backoff so `channel read` actually hits `POST /v1/mls/key-packages` (503)!
        if let Some(p) = st.pending_key_packages_upload.as_mut() {
            p.next_retry_after_ms = 0;
        }
        st.sync_from_client(&client, &gmap)?;
        save_mls_state_locked(&mls_d, pass_str.as_bytes(), &mut st, &lock)?;
    }
    let out_read_under_503 = run_bba(
        &home_d,
        &server_d,
        &ks_d,
        &pass_file,
        &["channel", "read", &chn_e],
    )
    .await?;
    assert_eq!(
        out_read_under_503.status.code(),
        Some(0),
        "channel read must succeed even when best-effort KeyPackage upload hits 503: {}",
        String::from_utf8_lossy(&out_read_under_503.stderr)
    );

    // Finish D2: server heals -> clean unfiltered `bba channel sync-mls` drains empty Welcomes and
    // prunes the 5 recently-expired ambiguous bundles, leaving strictly the 5 live bundles!
    set_mode(&ctrl_d, KpUploadMode::Ok200).await?;
    let out_d3 = run_bba(
        &home_d,
        &server_d,
        &ks_d,
        &pass_file,
        &["channel", "sync-mls", "--upload-key-packages"],
    )
    .await?;
    assert_eq!(
        out_d3.status.code(),
        Some(0),
        "sync-mls failed: {}",
        String::from_utf8_lossy(&out_d3.stderr)
    );
    {
        let (st, client, _) = load_or_init_mls_state(
            &mls_d,
            pass_str.as_bytes(),
            &agent_d,
            &dev_d,
            &server_d,
            &dev_signer_d,
            now_secs * 1_000,
        )?;
        assert!(st.pending_key_packages_upload.is_none());
        assert_eq!(
            st.kp_server_pool,
            Some(KeyPackageServerPoolStateV1 {
                single_use_available: 4,
                has_last_resort: true,
                checked_at_ms: st.kp_server_pool.as_ref().map_or(0, |p| p.checked_at_ms),
            })
        );
        assert_eq!(
            client.local_key_package_inventory_at(now_secs + 7 * 86_400),
            (5, 4, 1),
            "clean unfiltered Welcome drain must prune the 5 recently-expired ambiguous bundles"
        );
    }

    let _ = ctrl_c.send(ControlMsg::Shutdown);
    while handle_c.join_next().await.is_some() {}
    let _ = ctrl_d.send(ControlMsg::Shutdown);
    while handle_d.join_next().await.is_some() {}
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
