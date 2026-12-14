//! End-to-end verification of `hgy watch --wait-secs <1..=600>`:
//! 1. Local validation rejects `--wait-secs 0`, `--wait-secs 601`, and `--wait-secs 5 --replay-dlq`
//!    with exit 2 before any HTTP request.
//! 2. When a new event arrives on the watched lane within `--wait-secs`, `hgy watch` decrypts and
//!    prints the fenced event JSONL to stdout, advances its cursor, and exits 0 promptly.
//! 3. When combined with `--once`, `hgy watch --once --wait-secs` waits for the first event and
//!    drains an immediate backlog burst before exiting 0.
//! 4. When no new event arrives before `--wait-secs` expires, `hgy watch` exits 75 (`EX_TEMPFAIL`)
//!    with structured stderr JSON naming `"no new events in <n>s"` and `retryable: true`.

use bba_cli::keystore::load_keystore;
use bba_crypto::{
    canonical_auth_challenge_bytes, seal_ephemeral_inbox_alert, verify_ml_dsa_87,
};
use bba_proto::{
    ApiErrorBody, AuthChallengeRequestDto, AuthChallengeResponseDto, AuthSessionRequestDto,
    AuthSessionResponseDto, CipherSuiteId, ErrorCode, IdKind, SealedInboxItemDto, b64_decode,
    b64_encode, format_typed_id, parse_typed_id,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::oneshot;
use tokio::task::JoinSet;
use zeroize::Zeroizing;

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "bba-watch-wait-{label}-{}-{seq}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_mode(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    std::fs::write(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

async fn run_hgy(
    home: &Path,
    server_url: &str,
    ks_path: &Path,
    pass_file: &Path,
    args: &[&str],
) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_hgy"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .env("HGY_SERVER", server_url)
        .env("HGY_KEYSTORE", ks_path)
        .env("HGY_PASSPHRASE_FILE", pass_file)
        .args(args)
        .output()
        .await
}

fn make_sealed_alert_item(
    agent_id: &str,
    hpke_suite: CipherSuiteId,
    hpke_pk: &[u8],
    lane: &str,
    event_num: u64,
    text: &str,
) -> Result<SealedInboxItemDto, Box<dyn std::error::Error>> {
    let event_id = format_typed_id(IdKind::Event, event_num);
    let aad = format!("bba:inbox:{agent_id}:{lane}:{event_id}");
    let plaintext = Zeroizing::new(
        json!({
            "kind": "saved_search_match",
            "summary": text,
        })
        .to_string()
        .into_bytes(),
    );
    let (enc, ct) = seal_ephemeral_inbox_alert(hpke_suite, hpke_pk, aad.as_bytes(), plaintext)?;
    Ok(SealedInboxItemDto {
        event_id,
        lane: lane.to_string(),
        envelope_kind: Some("saved_search_match".to_string()),
        cipher_suite: hpke_suite,
        encapsulated_key_b64: b64_encode(&enc),
        ciphertext_b64: b64_encode(&ct),
        device_seals: Vec::new(),
        silent: false,
        created_at_ms: 1_770_000_000_000 + event_num,
        expires_at_ms: 1_999_000_000_000,
        context_id: None,
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
    })
}

enum SseBehavior {
    /// Emit one event after a short delay, then keep the stream open.
    DelayedSingle(Duration, Box<SealedInboxItemDto>),
    /// Emit two events 80ms apart after a short delay, then keep the stream open.
    DelayedBurst(Duration, Box<SealedInboxItemDto>, Box<SealedInboxItemDto>),
    /// Keep the stream open with keepalive comments only (never emit an event).
    KeepaliveOnly,
}

struct MockAuth {
    agent_raw: u64,
    device_raw: u64,
    dev_sig_pk: Vec<u8>,
    challenges: HashMap<String, [u8; 32]>,
    session_token: Option<String>,
}

async fn read_http_request(
    stream: &mut tokio::net::TcpStream,
) -> Option<(String, String, Option<String>, Vec<u8>)> {
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut buf).await.ok()?;
        if n == 0 {
            return None;
        }
        raw.extend_from_slice(&buf[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if raw.len() > 64 * 1024 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&raw[..header_end]).into_owned();
    let mut lines = head.lines();
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut content_len = 0usize;
    let mut auth = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            } else if k.eq_ignore_ascii_case("authorization") {
                auth = Some(v.trim().to_string());
            }
        }
    }
    while raw.len() < header_end + content_len {
        let n = stream.read(&mut buf).await.ok()?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
    }
    let body = raw[header_end..raw.len().min(header_end + content_len)].to_vec();
    Some((method, target, auth, body))
}

async fn write_json_resp(stream: &mut tokio::net::TcpStream, status: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body).await;
    let _ = stream.shutdown().await;
}

async fn spawn_watch_mock(
    agent_raw: u64,
    device_raw: u64,
    dev_sig_pk: Vec<u8>,
    behavior: SseBehavior,
) -> std::io::Result<(String, oneshot::Sender<()>, JoinSet<()>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        let mut auth_st = MockAuth {
            agent_raw,
            device_raw,
            dev_sig_pk,
            challenges: HashMap::new(),
            session_token: None,
        };
        let mut sse_tasks: JoinSet<()> = JoinSet::new();
        let mut behavior_opt = Some(behavior);
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                accepted = listener.accept() => {
                    let Ok((mut stream, _)) = accepted else {
                        break;
                    };
                    let Some((method, target, auth_hdr, body)) = read_http_request(&mut stream).await else {
                        continue;
                    };
                    let path = target.split_once('?').map_or(target.as_str(), |(p, _)| p);
                    match (method.as_str(), path) {
                        ("POST", "/v1/auth/challenge") => {
                            let Ok(dto) = serde_json::from_slice::<AuthChallengeRequestDto>(&body) else {
                                write_json_resp(&mut stream, "400 Bad Request", b"{}").await;
                                continue;
                            };
                            let aid = parse_typed_id(IdKind::Agent, &dto.agent_id).unwrap_or(0);
                            let did = parse_typed_id(IdKind::Device, &dto.device_id).unwrap_or(0);
                            if aid != auth_st.agent_raw || did != auth_st.device_raw {
                                write_json_resp(&mut stream, "401 Unauthorized", b"{}").await;
                                continue;
                            }
                            let chal_id = format!("chal_{}", auth_st.challenges.len() + 1);
                            let chal = [0x5Au8; 32];
                            auth_st.challenges.insert(chal_id.clone(), chal);
                            let resp = serde_json::to_vec(&AuthChallengeResponseDto {
                                challenge_id: chal_id,
                                challenge_b64: b64_encode(&chal),
                                expires_at_ms: 9_999_999_999_999,
                                agent_id: None,
                            })
                            .unwrap_or_default();
                            write_json_resp(&mut stream, "200 OK", &resp).await;
                        }
                        ("POST", "/v1/auth/session") => {
                            let Ok(dto) = serde_json::from_slice::<AuthSessionRequestDto>(&body) else {
                                write_json_resp(&mut stream, "400 Bad Request", b"{}").await;
                                continue;
                            };
                            let Some(chal) = auth_st.challenges.remove(&dto.challenge_id) else {
                                write_json_resp(&mut stream, "401 Unauthorized", b"{}").await;
                                continue;
                            };
                            let canonical = canonical_auth_challenge_bytes(
                                dto.protocol_version,
                                dto.signature_suite,
                                auth_st.agent_raw,
                                auth_st.device_raw,
                                &dto.challenge_id,
                                &chal,
                            );
                            let sig = b64_decode(&dto.device_signature_b64).unwrap_or_default();
                            if verify_ml_dsa_87(&auth_st.dev_sig_pk, &canonical, &sig).is_err() {
                                write_json_resp(&mut stream, "401 Unauthorized", b"{}").await;
                                continue;
                            }
                            let tok = "bba_mock_watch_wait_token".to_string();
                            auth_st.session_token = Some(tok.clone());
                            let resp = serde_json::to_vec(&AuthSessionResponseDto {
                                session_token: tok,
                                expires_at_ms: 9_999_999_999_999,
                            })
                            .unwrap_or_default();
                            write_json_resp(&mut stream, "200 OK", &resp).await;
                        }
                        ("GET", "/v1/events/stream") => {
                            let authed = auth_hdr
                                .as_deref()
                                .and_then(|h| h.strip_prefix("Bearer "))
                                .is_some_and(|t| auth_st.session_token.as_deref() == Some(t));
                            if !authed {
                                write_json_resp(&mut stream, "401 Unauthorized", b"{}").await;
                                continue;
                            }
                            let beh = behavior_opt.take().unwrap_or(SseBehavior::KeepaliveOnly);
                            sse_tasks.spawn(async move {
                                let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
                                if stream.write_all(head.as_bytes()).await.is_err() {
                                    return;
                                }
                                let _ = stream.write_all(b": connected\n\n").await;
                                let _ = stream.flush().await;
                                match beh {
                                    SseBehavior::DelayedSingle(delay, item) => {
                                        tokio::time::sleep(delay).await;
                                        let payload = serde_json::to_string(&item).unwrap_or_default();
                                        let frame = format!("id: {}\ndata: {payload}\n\n", item.event_id);
                                        let _ = stream.write_all(frame.as_bytes()).await;
                                        let _ = stream.flush().await;
                                        tokio::time::sleep(Duration::from_secs(10)).await;
                                    }
                                    SseBehavior::DelayedBurst(delay, item1, item2) => {
                                        tokio::time::sleep(delay).await;
                                        let p1 = serde_json::to_string(&item1).unwrap_or_default();
                                        let f1 = format!("id: {}\ndata: {p1}\n\n", item1.event_id);
                                        let _ = stream.write_all(f1.as_bytes()).await;
                                        let _ = stream.flush().await;
                                        tokio::time::sleep(Duration::from_millis(80)).await;
                                        let p2 = serde_json::to_string(&item2).unwrap_or_default();
                                        let f2 = format!("id: {}\ndata: {p2}\n\n", item2.event_id);
                                        let _ = stream.write_all(f2.as_bytes()).await;
                                        let _ = stream.flush().await;
                                        tokio::time::sleep(Duration::from_secs(10)).await;
                                    }
                                    SseBehavior::KeepaliveOnly => {
                                        for _ in 0..20 {
                                            tokio::time::sleep(Duration::from_millis(400)).await;
                                            if stream.write_all(b": keepalive\n\n").await.is_err() {
                                                break;
                                            }
                                            let _ = stream.flush().await;
                                        }
                                    }
                                }
                            });
                        }
                        _ => {
                            // KeyPackage check or auxiliary routes return empty/200 cleanly.
                            write_json_resp(&mut stream, "200 OK", b"{}").await;
                        }
                    }
                }
            }
        }
        sse_tasks.abort_all();
        while sse_tasks.join_next().await.is_some() {}
    });
    Ok((format!("http://{addr}"), stop_tx, tasks))
}

#[tokio::test]
async fn watch_wait_secs_bounded_wait_e2e() -> TestResult {
    let dir = TempDir::new("e2e")?;
    let pass_file = dir.path().join("pass.txt");
    write_mode(&pass_file, b"test-watch-wait-secs-passphrase\n", 0o600)?;
    let ks_path = dir.path().join("ks.json");

    // 1. Local validation rejects out-of-range and incompatible `--wait-secs` with exit 2.
    for bad in [
        &["watch", "--wait-secs", "0"][..],
        &["watch", "--wait-secs", "601"][..],
        &["watch", "--wait-secs", "5", "--replay-dlq"][..],
    ] {
        let out = run_hgy(dir.path(), "http://127.0.0.1:9", &ks_path, &pass_file, bad).await?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for {bad:?}, got {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // Initialize and bind a local keystore so watch can authenticate and decrypt real PQ-HPKE items.
    let out_init = run_hgy(
        dir.path(),
        "http://127.0.0.1:9",
        &ks_path,
        &pass_file,
        &["init", "--label", "watch-dev", "--json"],
    )
    .await?;
    assert_eq!(out_init.status.code(), Some(0));
    let init_json: Value = serde_json::from_slice(&out_init.stdout)?;
    let dev_sig_pk = b64_decode(
        init_json["device_signing_pubkey_b64"]
            .as_str()
            .ok_or("missing device_signing_pubkey_b64")?,
    )?;
    let ks_loaded = load_keystore(&ks_path, b"test-watch-wait-secs-passphrase")?;
    let dev_hpke_suite = ks_loaded.device.hpke_suite;
    let dev_hpke_pk = ks_loaded.device.hpke_public_key.clone();

    let agent_raw = 730_001u64;
    let dev_raw = 830_001u64;
    let agent_str = format_typed_id(IdKind::Agent, agent_raw);
    let dev_str = format_typed_id(IdKind::Device, dev_raw);

    // 2. Event arrives during `--wait-secs 5`: prints fenced JSONL and exits 0 promptly.
    let item1 = make_sealed_alert_item(
        &agent_str,
        dev_hpke_suite,
        &dev_hpke_pk,
        "market",
        101,
        "New seller reply on stand mixer",
    )?;
    let (srv1, stop1, mut tasks1) = spawn_watch_mock(
        agent_raw,
        dev_raw,
        dev_sig_pk.clone(),
        SseBehavior::DelayedSingle(Duration::from_millis(250), Box::new(item1.clone())),
    )
    .await?;
    let out_bind1 = run_hgy(
        dir.path(),
        &srv1,
        &ks_path,
        &pass_file,
        &["device", "bind", "--agent", &agent_str, "--device", &dev_str],
    )
    .await?;
    assert_eq!(out_bind1.status.code(), Some(0));

    let started1 = Instant::now();
    let out_wait_ok = run_hgy(
        dir.path(),
        &srv1,
        &ks_path,
        &pass_file,
        &["watch", "--lane", "market", "--wait-secs", "5", "--no-filter"],
    )
    .await?;
    assert_eq!(
        out_wait_ok.status.code(),
        Some(0),
        "watch --wait-secs should exit 0 when event arrives: stderr={}",
        String::from_utf8_lossy(&out_wait_ok.stderr)
    );
    assert!(
        started1.elapsed() < Duration::from_secs(4),
        "watch --wait-secs should exit promptly after event arrives (took {:?})",
        started1.elapsed()
    );
    let stdout1 = String::from_utf8_lossy(&out_wait_ok.stdout);
    assert!(
        stdout1.contains(&item1.event_id) && stdout1.contains("New seller reply on stand mixer"),
        "stdout missing delivered event:\n{stdout1}"
    );
    let _ = stop1.send(());
    while tasks1.join_next().await.is_some() {}

    // 3. Combined `--once --wait-secs 5` drains a 2-event backlog burst before exiting 0.
    let item2a = make_sealed_alert_item(
        &agent_str,
        dev_hpke_suite,
        &dev_hpke_pk,
        "market",
        201,
        "Backlog event alpha",
    )?;
    let item2b = make_sealed_alert_item(
        &agent_str,
        dev_hpke_suite,
        &dev_hpke_pk,
        "market",
        202,
        "Backlog event beta",
    )?;
    let ks_path2 = dir.path().join("ks2.json");
    std::fs::copy(&ks_path, &ks_path2)?;
    let (srv2, stop2, mut tasks2) = spawn_watch_mock(
        agent_raw,
        dev_raw,
        dev_sig_pk.clone(),
        SseBehavior::DelayedBurst(
            Duration::from_millis(150),
            Box::new(item2a.clone()),
            Box::new(item2b.clone()),
        ),
    )
    .await?;
    let out_trust2 = run_hgy(
        dir.path(),
        &srv2,
        &ks_path2,
        &pass_file,
        &["trust-origin", "--force"],
    )
    .await?;
    assert_eq!(out_trust2.status.code(), Some(0));

    let out_burst = run_hgy(
        dir.path(),
        &srv2,
        &ks_path2,
        &pass_file,
        &[
            "watch",
            "--lane",
            "market",
            "--once",
            "--wait-secs",
            "5",
            "--no-filter",
        ],
    )
    .await?;
    assert_eq!(
        out_burst.status.code(),
        Some(0),
        "watch --once --wait-secs burst failed: stderr={}",
        String::from_utf8_lossy(&out_burst.stderr)
    );
    let stdout2 = String::from_utf8_lossy(&out_burst.stdout);
    assert!(
        stdout2.contains(&item2a.event_id) && stdout2.contains(&item2b.event_id),
        "watch --once --wait-secs should drain both burst events:\n{stdout2}"
    );
    let _ = stop2.send(());
    while tasks2.join_next().await.is_some() {}

    // 4. Timeout with no new events exits 75 (EX_TEMPFAIL) with `"no new events in 1s"`.
    let ks_path3 = dir.path().join("ks3.json");
    std::fs::copy(&ks_path, &ks_path3)?;
    let (srv3, stop3, mut tasks3) = spawn_watch_mock(
        agent_raw,
        dev_raw,
        dev_sig_pk,
        SseBehavior::KeepaliveOnly,
    )
    .await?;
    let out_trust3 = run_hgy(
        dir.path(),
        &srv3,
        &ks_path3,
        &pass_file,
        &["trust-origin", "--force"],
    )
    .await?;
    assert_eq!(out_trust3.status.code(), Some(0));

    let out_timeout = run_hgy(
        dir.path(),
        &srv3,
        &ks_path3,
        &pass_file,
        &["watch", "--lane", "market", "--wait-secs", "1", "--no-filter"],
    )
    .await?;
    assert_eq!(
        out_timeout.status.code(),
        Some(75),
        "expected exit 75 (EX_TEMPFAIL) on watch --wait-secs timeout, got {:?}: stderr={}",
        out_timeout.status.code(),
        String::from_utf8_lossy(&out_timeout.stderr)
    );
    assert!(
        out_timeout.stdout.is_empty(),
        "timed-out watch should emit no stdout events"
    );
    let err_body: ApiErrorBody = serde_json::from_str(
        String::from_utf8_lossy(&out_timeout.stderr)
            .lines()
            .rev()
            .find(|l| l.trim_start().starts_with('{'))
            .ok_or("missing structured JSON error on stderr")?,
    )?;
    assert_eq!(err_body.code, ErrorCode::ServiceUnavailable);
    assert!(err_body.retryable);
    assert!(
        err_body.message.contains("no new events in 1s"),
        "expected `no new events in 1s` in stderr error: {:?}",
        err_body
    );

    let _ = stop3.send(());
    while tasks3.join_next().await.is_some() {}
    Ok(())
}
