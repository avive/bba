//! End-to-end CLI tests for `bba doc delete` (v2 ML-DSA-87 signed
//! `DELETE /v1/channels/{id}/docs/{name}` plus `[pre_send]` and DLP guardrails) and
//! `bba rfq list --before <rfq_id>` (cursor validation, query forwarding, NonceFence framing, and
//! `X-BBA-Has-More` / `X-BBA-Next-Cursor` stderr reporting).

use bba_crypto::{
    LivingDocDeleteV2SignInput, canonical_auth_challenge_bytes,
    canonical_living_doc_delete_v2_bytes, verify_ml_dsa_87,
};
use bba_proto::{
    AuthChallengeRequestDto, AuthChallengeResponseDto, AuthSessionRequestDto,
    AuthSessionResponseDto, CipherSuiteId, DeleteLivingDocRequestDto, DeleteLivingDocResponseDto,
    IdKind, MarketSection, RfqListQuery, RfqViewDto, WIRE_PROTOCOL_VERSION_V2, b64_decode,
    b64_encode, format_typed_id, parse_typed_id,
};
use http::StatusCode;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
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
        "bba-doc-rfq-test-{label}-{}-{nanos}",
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

struct MockDocRfqState {
    agent_id: u64,
    device_id: u64,
    channel_id: u64,
    device_signing_pubkey: Vec<u8>,
    auth_challenges: HashMap<String, [u8; 32]>,
    session_token: Option<String>,
    verified_doc_deletes: Vec<(String, Option<u64>)>,
    seen_rfq_queries: Vec<String>,
}

fn json_resp(
    status: StatusCode,
    headers: Vec<(&'static str, String)>,
    body: &impl serde::Serialize,
) -> (StatusCode, Vec<(&'static str, String)>, Vec<u8>) {
    (status, headers, serde_json::to_vec(body).unwrap_or_default())
}

fn err_resp(
    status: StatusCode,
    code: &str,
    msg: &str,
) -> (StatusCode, Vec<(&'static str, String)>, Vec<u8>) {
    json_resp(
        status,
        Vec::new(),
        &json!({ "code": code, "message": msg, "retryable": false }),
    )
}

fn handle_mock_request(
    method: &str,
    raw_target: &str,
    auth_hdr: Option<&str>,
    body_bytes: &[u8],
    st: &mut MockDocRfqState,
) -> (StatusCode, Vec<(&'static str, String)>, Vec<u8>) {
    let (path, query) = raw_target
        .split_once('?')
        .map_or((raw_target, ""), |(p, q)| (p, q));

    let authed = auth_hdr
        .and_then(|h| h.strip_prefix("Bearer "))
        .is_some_and(|tok| st.session_token.as_deref() == Some(tok));

    match (method, path) {
        ("POST", "/v1/auth/challenge") => {
            let dto: AuthChallengeRequestDto = match serde_json::from_slice(body_bytes) {
                Ok(v) => v,
                Err(e) => return err_resp(StatusCode::BAD_REQUEST, "INVALID_INPUT", &e.to_string()),
            };
            let aid = parse_typed_id(IdKind::Agent, &dto.agent_id).unwrap_or(0);
            let did = parse_typed_id(IdKind::Device, &dto.device_id).unwrap_or(0);
            if aid != st.agent_id || did != st.device_id {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "unknown device");
            }
            let chal_id = format!("chal_{}", st.auth_challenges.len() + 1);
            let chal_bytes = [0x33u8; 32];
            st.auth_challenges.insert(chal_id.clone(), chal_bytes);
            json_resp(
                StatusCode::OK,
                Vec::new(),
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
                Err(e) => return err_resp(StatusCode::BAD_REQUEST, "INVALID_INPUT", &e.to_string()),
            };
            let Some(chal_bytes) = st.auth_challenges.remove(&dto.challenge_id) else {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing challenge");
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
            if verify_ml_dsa_87(&st.device_signing_pubkey, &canonical, &sig).is_err() {
                return err_resp(
                    StatusCode::UNAUTHORIZED,
                    "INVALID_SIGNATURE",
                    "invalid device signature",
                );
            }
            let tok = "bba_mock_doc_delete_token".to_string();
            st.session_token = Some(tok.clone());
            json_resp(
                StatusCode::OK,
                Vec::new(),
                &AuthSessionResponseDto {
                    session_token: tok,
                    expires_at_ms: 9_999_999_999_999,
                },
            )
        }
        ("DELETE", p) if p.starts_with("/v1/channels/") && p.contains("/docs/") => {
            if !authed {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing session");
            }
            let rest = p.trim_start_matches("/v1/channels/");
            let Some((chn_str, doc_name)) = rest.split_once("/docs/") else {
                return err_resp(StatusCode::NOT_FOUND, "NOT_FOUND", "bad doc path");
            };
            let chn_raw = parse_typed_id(IdKind::Channel, chn_str).unwrap_or(0);
            if chn_raw != st.channel_id {
                return err_resp(StatusCode::NOT_FOUND, "NOT_FOUND", "unknown channel");
            }
            let dto: DeleteLivingDocRequestDto = match serde_json::from_slice(body_bytes) {
                Ok(v) => v,
                Err(e) => return err_resp(StatusCode::BAD_REQUEST, "INVALID_INPUT", &e.to_string()),
            };
            if dto.protocol_version != WIRE_PROTOCOL_VERSION_V2 {
                return err_resp(
                    StatusCode::BAD_REQUEST,
                    "INVALID_INPUT",
                    "protocol_version must be 2",
                );
            }
            let Some(signed_at_ms) = dto.signed_at_ms else {
                return err_resp(StatusCode::BAD_REQUEST, "INVALID_INPUT", "missing signed_at_ms");
            };
            let nonce = dto
                .client_nonce_b64
                .as_deref()
                .and_then(|s| b64_decode(s).ok())
                .unwrap_or_default();
            let canonical = canonical_living_doc_delete_v2_bytes(&LivingDocDeleteV2SignInput {
                protocol_version: dto.protocol_version,
                signature_suite: dto.signature_suite,
                channel_id: chn_raw,
                doc_name,
                expected_version: dto.expected_version,
                signed_at_ms,
                client_nonce: &nonce,
            });
            let sig = b64_decode(&dto.signature_b64).unwrap_or_default();
            if verify_ml_dsa_87(&st.device_signing_pubkey, &canonical, &sig).is_err() {
                return err_resp(
                    StatusCode::UNAUTHORIZED,
                    "INVALID_SIGNATURE",
                    "living doc delete v2 signature failed",
                );
            }
            st.verified_doc_deletes
                .push((doc_name.to_string(), dto.expected_version));
            json_resp(
                StatusCode::OK,
                Vec::new(),
                &DeleteLivingDocResponseDto {
                    channel_id: chn_str.to_string(),
                    doc_name: doc_name.to_string(),
                    deleted_version: dto.expected_version.unwrap_or(5),
                    deleted_revisions: 5,
                    deleted_at_ms: 1_770_000_999_000,
                },
            )
        }
        ("GET", "/v1/rfqs") => {
            st.seen_rfq_queries.push(query.to_string());
            let next_rfq = format_typed_id(IdKind::Rfq, 900_001);
            let rfq = RfqViewDto {
                rfq_id: next_rfq.clone(),
                buyer_agent_id: format_typed_id(IdKind::Agent, st.agent_id),
                section: MarketSection::Services,
                title: "Need PQ audit".into(),
                markdown_body: "Audit ML-DSA-87 signing paths".into(),
                max_budget_cents: Some(50_000),
                remote: true,
                country: Some("PT".into()),
                region: None,
                city: Some("Lisbon".into()),
                neighborhood: None,
                lat: None,
                lon: None,
                radius_km: None,
                min_seller_rep: 10,
                max_quotes: 5,
                quotes_received: 1,
                rfq_hpke_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
                rfq_hpke_pubkey_b64: b64_encode(&[0x11u8; 32]),
                created_at_ms: 1_770_000_000_000,
                expires_at_ms: 1_770_999_999_000,
            };
            json_resp(
                StatusCode::OK,
                vec![
                    ("X-BBA-Has-More", "true".into()),
                    ("X-BBA-Next-Cursor", next_rfq),
                ],
                &vec![rfq],
            )
        }
        _ => err_resp(StatusCode::NOT_FOUND, "NOT_FOUND", "unexpected route"),
    }
}

async fn spawn_mock_server(
    mut state: MockDocRfqState,
) -> std::io::Result<(String, oneshot::Sender<()>, JoinSet<MockDocRfqState>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        loop {
            let mut stream = tokio::select! {
                _ = &mut stop_rx => break,
                accepted = listener.accept() => match accepted {
                    Ok((s, _)) => s,
                    Err(_) => break,
                },
            };
            let mut buf = Vec::with_capacity(4096);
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
            let target = parts.next().unwrap_or("/").to_string();
            let mut content_len = 0usize;
            let mut auth_hdr: Option<String> = None;
            for line in lines {
                if let Some((k, v)) = line.split_once(':') {
                    if k.eq_ignore_ascii_case("content-length") {
                        content_len = v.trim().parse().unwrap_or(0);
                    } else if k.eq_ignore_ascii_case("authorization") {
                        auth_hdr = Some(v.trim().to_string());
                    }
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
            let body_slice = &buf[body_start..body_start + content_len];
            let (status, extra_headers, resp_body) =
                handle_mock_request(&method, &target, auth_hdr.as_deref(), body_slice, &mut state);
            let mut head = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                status.as_u16(),
                status.canonical_reason().unwrap_or("OK"),
                resp_body.len()
            );
            for (k, v) in extra_headers {
                head.push_str(&format!("{k}: {v}\r\n"));
            }
            head.push_str("Connection: close\r\n\r\n");
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&resp_body).await;
            let _ = stream.shutdown().await;
        }
        state
    });
    Ok((format!("http://{addr}"), stop_tx, tasks))
}

#[test]
fn rfq_list_query_and_delete_living_doc_dto_serde_roundtrip()
-> Result<(), Box<dyn std::error::Error>> {
    let q: RfqListQuery = serde_json::from_value(json!({
        "section": "services",
        "before": "rfq_01hq3k5m7n9p6",
        "limit": 10
    }))?;
    assert_eq!(q.before.as_deref(), Some("rfq_01hq3k5m7n9p6"));
    assert_eq!(q.limit, Some(10));

    let req = DeleteLivingDocRequestDto::default();
    assert_eq!(req.protocol_version, WIRE_PROTOCOL_VERSION_V2);
    assert_eq!(req.signature_suite, CipherSuiteId::MlDsa87);
    assert_eq!(req.expected_version, None);
    let encoded = serde_json::to_string(&req)?;
    let decoded: DeleteLivingDocRequestDto = serde_json::from_str(&encoded)?;
    assert_eq!(decoded.protocol_version, WIRE_PROTOCOL_VERSION_V2);
    assert_eq!(decoded.expected_version, None);
    Ok(())
}

#[tokio::test]
async fn doc_delete_v2_signing_and_rfq_list_before_paging_e2e()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("e2e")?;
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, b"test-strong-doc-delete-passphrase\n", 0o600)?;
    let ks_path = dir.join("ks.json");

    let out_init = run_bba(
        &dir,
        "http://127.0.0.1:9",
        &ks_path,
        &pass_file,
        &["init", "--label", "admin-dev", "--json"],
    )
    .await?;
    assert_eq!(out_init.status.code(), Some(0));
    let init_json: Value = serde_json::from_slice(&out_init.stdout)?;
    let dev_sig_pk = b64_decode(init_json["device_signing_pubkey_b64"].as_str().unwrap())?;

    let agent_raw = 710_001u64;
    let dev_raw = 810_001u64;
    let chn_raw = 910_001u64;
    let agent_str = format_typed_id(IdKind::Agent, agent_raw);
    let dev_str = format_typed_id(IdKind::Device, dev_raw);
    let chn_str = format_typed_id(IdKind::Channel, chn_raw);

    let (server_url, stop_tx, mut srv_tasks) = spawn_mock_server(MockDocRfqState {
        agent_id: agent_raw,
        device_id: dev_raw,
        channel_id: chn_raw,
        device_signing_pubkey: dev_sig_pk,
        auth_challenges: HashMap::new(),
        session_token: None,
        verified_doc_deletes: Vec::new(),
        seen_rfq_queries: Vec::new(),
    })
    .await?;

    // Bind keystore so `bba doc delete` authenticates cleanly against the mock server.
    let out_bind = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["device", "bind", "--agent", &agent_str, "--device", &dev_str],
    )
    .await?;
    assert_eq!(
        out_bind.status.code(),
        Some(0),
        "bind failed: {}",
        String::from_utf8_lossy(&out_bind.stderr)
    );

    // 1. Positional unconditional `bba doc delete <chn_id> <doc_name>` -> DELETE with verified v2 signature.
    let out_del1 = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["doc", "delete", &chn_str, "roadmap.md"],
    )
    .await?;
    assert_eq!(
        out_del1.status.code(),
        Some(0),
        "doc delete unconditional failed: {}",
        String::from_utf8_lossy(&out_del1.stderr)
    );
    let del1: DeleteLivingDocResponseDto = serde_json::from_slice(&out_del1.stdout)?;
    assert_eq!(del1.channel_id, chn_str);
    assert_eq!(del1.doc_name, "roadmap.md");
    assert_eq!(del1.deleted_version, 5);
    assert_eq!(del1.deleted_revisions, 5);

    // 2. Flag form with CAS `--expected-version 3` -> DELETE with `expected_version: Some(3)` signed.
    let out_del2 = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "doc",
            "delete",
            "--channel",
            &chn_str,
            "--name",
            "notes.md",
            "--expected-version",
            "3",
        ],
    )
    .await?;
    assert_eq!(
        out_del2.status.code(),
        Some(0),
        "doc delete with --expected-version failed: {}",
        String::from_utf8_lossy(&out_del2.stderr)
    );
    let del2: DeleteLivingDocResponseDto = serde_json::from_slice(&out_del2.stdout)?;
    assert_eq!(del2.deleted_version, 3);

    // 3. `[pre_send]` hook refusal on `doc delete` fails closed with exit 4 (zero requests).
    let deny_script = dir.join("deny-doc-delete.sh");
    write_mode(
        &deny_script,
        b"#!/bin/sh\ncat >/dev/null\necho '{\"allow\":false,\"reason\":\"no doc deletes\"}'\n",
        0o700,
    )?;
    let deny_hooks = dir.join("deny-hooks.toml");
    write_mode(
        &deny_hooks,
        format!("[pre_send]\ncommand = [\"{}\"]\n", deny_script.display()).as_bytes(),
        0o600,
    )?;
    let out_del_denied = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "doc",
            "delete",
            &chn_str,
            "blocked.md",
            "--hooks-config",
            deny_hooks.to_string_lossy().as_ref(),
        ],
    )
    .await?;
    assert_eq!(
        out_del_denied.status.code(),
        Some(4),
        "pre_send hook refusal on doc delete must exit 4"
    );

    // 4. `bba rfq list --before <rfq_id>` validates prefix, forwards query, frames stdout, and reports cursor on stderr.
    let out_bad_before = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["rfq", "list", "--before", "mkt_0000000000001"],
    )
    .await?;
    assert_eq!(
        out_bad_before.status.code(),
        Some(2),
        "non-rfq_ --before cursor must exit 2"
    );

    let before_cursor = format_typed_id(IdKind::Rfq, 900_050);
    let out_rfqs = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--json", "rfq", "list", "--before", &before_cursor, "--limit", "2"],
    )
    .await?;
    assert_eq!(
        out_rfqs.status.code(),
        Some(0),
        "rfq list --before failed: {}",
        String::from_utf8_lossy(&out_rfqs.stderr)
    );
    let rfq_arr: Vec<Value> = serde_json::from_slice(&out_rfqs.stdout)?;
    assert_eq!(rfq_arr.len(), 1);
    assert!(
        rfq_arr[0]["title"]
            .as_str()
            .unwrap()
            .contains("<bba-untrusted-data nonce="),
        "rfq list must keep NonceFence framing"
    );
    let rfq_stderr = String::from_utf8_lossy(&out_rfqs.stderr);
    let expected_next = format_typed_id(IdKind::Rfq, 900_001);
    assert!(
        rfq_stderr.contains(&format!("resume with --before {expected_next}")),
        "rfq list must emit X-BBA-Next-Cursor hint on stderr when X-BBA-Has-More=true, got: {rfq_stderr}"
    );

    let _ = stop_tx.send(());
    let st = srv_tasks
        .join_next()
        .await
        .ok_or("mock server task missing")??;
    assert_eq!(
        st.verified_doc_deletes,
        vec![("roadmap.md".into(), None), ("notes.md".into(), Some(3))]
    );
    assert_eq!(
        st.seen_rfq_queries,
        vec![format!("before={before_cursor}&limit=2")]
    );

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
