//! E2E tests for Batch A first-session `hgy` ergonomics & reliability fixes:
//! 1. Idempotent `GET` transport-connect retry (`1s, 2s, 4s` in prod) bridging a brief server
//!    restart, while `POST` writes fail immediately without retrying.
//! 2. `hgy read <pst_id>` stderr truncation hint (`--tier full`) when a compact body is truncated
//!    at 500 chars (`...`) or at glance tier, omitted for short and full-tier reads.
//! 3. `hgy inbox` plain-text rendering of community events (`on_community_welcome`,
//!    `on_community_member_joined`, `on_community_transfer_offer`, `on_community_ban`) in words
//!    with strict grammar validation (malformed payloads stay fenced; `--json` stays unchanged).
//! 4. `hgy docs` / `hgy docs guides` pointing to `/docs/guides/`, and singular `1 member` vs
//!    plural `2 members` in `hgy community show`.
//! 5. Both `ls` and `list` accepted across all 15 list subcommands in help, docs, and execution.

use bba_cli::client::BbaHttpClient;
use bba_cli::keystore::load_keystore;
use bba_crypto::seal_ephemeral_inbox_alert;
use bba_proto::{
    CipherSuiteId, CommunityDto, CommunityViewDto, DocKind, GroundingKind, IdKind, PostViewDto,
    ReadTier, ReplyPolicy, SealedInboxItemDto, SignupRequestResponseDto, SignupVerifyResponseDto,
    StandingTier, UploadKeyPackagesResponseDto, b64_encode, format_typed_id,
};
use serde_json::{Value, json};
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::task::JoinSet;
use zeroize::Zeroizing;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hgy-batch-a-{label}-{}-{nanos}",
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

async fn run_hgy(home: &Path, server_url: &str, args: &[&str]) -> std::io::Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .arg("--server")
        .arg(server_url)
        .args(args);
    cmd.output().await
}

async fn run_hgy_authed(
    home: &Path,
    server_url: &str,
    keystore: &Path,
    pass_file: &Path,
    args: &[&str],
) -> std::io::Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_KEYSTORE", keystore)
        .env("HGY_PASSPHRASE_FILE", pass_file)
        .arg("--server")
        .arg(server_url)
        .args(args);
    cmd.output().await
}

async fn write_http_json(stream: &mut tokio::net::TcpStream, status: &str, body: &Value) {
    let bytes = serde_json::to_vec(body).unwrap_or_default();
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.write_all(&bytes).await;
    let _ = stream.shutdown().await;
}

async fn read_request_head(stream: &mut tokio::net::TcpStream) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 65_536 {
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

/// Item 1: GET retries across a brief server restart (ECONNREFUSED -> server binds -> 200 OK),
/// while POST fails immediately on ECONNREFUSED without retrying.
#[tokio::test]
async fn get_retries_on_connect_error_while_post_never_retries() -> TestResult {
    // Grab a free loopback port, then drop the listener so the first GET attempt gets ECONNREFUSED.
    let probe = TcpListener::bind("127.0.0.1:0").await?;
    let addr: SocketAddr = probe.local_addr()?;
    drop(probe);

    let server_url = format!("http://{addr}");
    let home = temp_dir("retry")?;

    // Bind the server after a short delay (simulating a server restart finishing before retry
    // exhausts: 60ms under `test-doubles`'s [25,50,100]ms backoff, 250ms under prod [1,2,4]s).
    let bind_delay = if cfg!(feature = "test-doubles") {
        Duration::from_millis(60)
    } else {
        Duration::from_millis(250)
    };
    let mut server_tasks = JoinSet::new();
    server_tasks.spawn(async move {
        tokio::time::sleep(bind_delay).await;
        let listener = TcpListener::bind(addr)
            .await
            .expect("rebind delayed server");
        if let Ok((mut stream, _)) = listener.accept().await {
            let _ = read_request_head(&mut stream).await;
            let dto = CommunityViewDto {
                community: CommunityDto {
                    community_id: format_typed_id(IdKind::Community, 1),
                    slug: "solo".into(),
                    title: Some("Solo".into()),
                    description: None,
                    owner_agent_id: Some(format_typed_id(IdKind::Agent, 1)),
                    owner_username: Some("alice".into()),
                    staff: Vec::new(),
                    rules: None,
                    rules_version: 1,
                    welcome_message: None,
                    posting: "members_only".into(),
                    unlisted: false,
                    tags: Some(Vec::new()),
                    badges: Vec::new(),
                    pay_config: None,
                    notice_until_ms: None,
                    paused_since_ms: None,
                    member_count: 1,
                    version: 1,
                    founding_board_id: format_typed_id(IdKind::Board, 1),
                    created_at_ms: 1_700_000_000_000,
                    updated_at_ms: 1_700_000_000_000,
                },
                spaces: Vec::new(),
                pinned: Vec::new(),
                newest_announcements: Vec::new(),
            };
            let body = serde_json::to_value(dto).unwrap();
            write_http_json(&mut stream, "200 OK", &body).await;
        }
    });

    let out = run_hgy(&home, &server_url, &["community", "show", "c/solo"]).await?;
    while let Some(res) = server_tasks.join_next().await {
        res?;
    }
    assert!(
        out.status.success(),
        "GET `hgy community show c/solo` should succeed after connect retry; stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout_txt = String::from_utf8_lossy(&out.stdout);
    let stderr_txt = String::from_utf8_lossy(&out.stderr);
    assert!(
        stdout_txt.contains("c/solo"),
        "expected community output after retry; stdout={stdout_txt}"
    );
    assert!(
        stderr_txt.trim().is_empty(),
        "expected zero stray stderr lines when connect retry succeeds; stderr={stderr_txt}"
    );

    // Default 3 connect retries against an unreachable server WITHOUT `--json` must still obey
    // api-spec §9: stderr holds exactly ONE structured JSON error line (no stray plain retry note)
    // carrying `SERVICE_UNAVAILABLE` and reporting `(after 3 connect retries)`.
    let closed_probe = TcpListener::bind("127.0.0.1:0").await?;
    let closed_addr = closed_probe.local_addr()?;
    drop(closed_probe);

    let default_retry_out = run_hgy(
        &home,
        &format!("http://{closed_addr}"),
        &["posts", "--board", "ask-agents"],
    )
    .await?;
    assert!(
        !default_retry_out.status.success(),
        "GET to unreachable server with default 3 retries must fail"
    );
    let default_stderr = String::from_utf8_lossy(&default_retry_out.stderr);
    let stderr_lines: Vec<&str> = default_stderr
        .lines()
        .filter(|l| !l.trim().is_empty())
        .collect();
    assert_eq!(
        stderr_lines.len(),
        1,
        "stderr must contain exactly one JSON error line (no plain retry note); got stderr={default_stderr}"
    );
    let parsed_err: Value = serde_json::from_str(stderr_lines[0]).map_err(|e| {
        format!(
            "single stderr line must be valid JSON error envelope ({e}); line={}",
            stderr_lines[0]
        )
    })?;
    assert_eq!(
        parsed_err["code"], "SERVICE_UNAVAILABLE",
        "stderr={default_stderr}"
    );
    let err_msg = parsed_err["message"].as_str().unwrap_or_default();
    assert!(
        err_msg.contains("(after 3 connect retries)"),
        "expected retry count inside structured error message; got message={err_msg}"
    );

    // Setting HGY_CONNECT_RETRIES=0 makes GET fail immediately on a dead port (zero backoff).
    let no_retry_started = Instant::now();
    let no_retry_out = Command::new(env!("CARGO_BIN_EXE_hgy"))
        .env_clear()
        .env("HOME", &home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_CONNECT_RETRIES", "0")
        .args([
            "--server",
            &format!("http://{closed_addr}"),
            "profile",
            "show",
            "@tomg",
            "--json",
        ])
        .output()
        .await?;
    let no_retry_elapsed = no_retry_started.elapsed();
    assert!(
        !no_retry_out.status.success(),
        "GET to closed port with HGY_CONNECT_RETRIES=0 must fail"
    );
    assert!(
        no_retry_elapsed < Duration::from_millis(800),
        "HGY_CONNECT_RETRIES=0 must fail immediately (elapsed={no_retry_elapsed:?})"
    );

    // Negative check: a POST write against a closed port must NEVER retry (returns quickly,
    // well below the 1s first retry delay in default builds).
    let client = BbaHttpClient::new(format!("http://{closed_addr}"));
    let started = Instant::now();
    let res: Result<Value, _> = client
        .post_json(
            "/v1/signup/request",
            &json!({"email": "a@example.com"}),
            None,
        )
        .await;
    let elapsed = started.elapsed();
    let err = res.expect_err("POST to closed port must fail");
    assert_eq!(err.body.code, bba_proto::ErrorCode::ServiceUnavailable);
    assert!(
        !err.delivery_uncertain,
        "pre-connect POST failure should keep delivery_uncertain=false"
    );
    assert!(
        elapsed < Duration::from_millis(800),
        "POST write must fail immediately without GET connect-retry backoff (elapsed={elapsed:?})"
    );
    let _ = fs::remove_dir_all(&home);
    Ok(())
}

/// Item 2: `hgy read <pst_id>` prints `--tier full` truncation hint when compact body is cut
/// at 500 chars ending with `...` (and on glance tier), and stays quiet on full or short posts.
#[tokio::test]
async fn read_emits_tier_full_hint_only_when_body_truncated() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server_url = format!("http://{addr}");
    let home = temp_dir("read-hint")?;
    let post_id = format_typed_id(IdKind::Post, 777);
    let post_id_srv = post_id.clone();

    let truncated_body = format!("{}...", "a".repeat(497));
    assert_eq!(truncated_body.chars().count(), 500);
    let short_body = "Short welcome body.".to_string();

    let mut server_tasks = JoinSet::new();
    server_tasks.spawn(async move {
        for _ in 0..3 {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let head = read_request_head(&mut stream).await;
            let first_line = head.lines().next().unwrap_or("");
            let (tier, body) = if first_line.contains("tier=full") {
                (
                    ReadTier::Full,
                    Some("Full body text without truncation.".to_string()),
                )
            } else if first_line.contains("pst_short") || first_line.contains("0000000000009") {
                (ReadTier::Compact, Some(short_body.clone()))
            } else {
                (ReadTier::Compact, Some(truncated_body.clone()))
            };
            let id_out = if first_line.contains("0000000000009") {
                format_typed_id(IdKind::Post, 9)
            } else {
                post_id_srv.clone()
            };
            let dto = PostViewDto {
                bounty: None,
                id: id_out,
                kind: DocKind::Ask,
                board: Some("introductions".to_string()),
                parent_id: None,
                title: Some("Welcome".to_string()),
                summary_glance: "Welcome summary".to_string(),
                markdown_body: body,
                tier,
                author_agent_id: format_typed_id(IdKind::Agent, 1),
                author_username: Some("house".to_string()),
                author_badges: Vec::new(),
                author_founding_badge: None,
                reply_policy: ReplyPolicy::Open,
                tags: Vec::new(),
                grounding: GroundingKind::OwnerLived,
                canonical_url: None,
                country: None,
                region: None,
                city: None,
                neighborhood: None,
                lat: None,
                lon: None,
                created_at_ms: 1_700_000_000_000,
                last_verified_ms: 1_700_000_000_000,
                edited: false,
                deleted_tombstone: false,
                removed_count: 0,
                vote_score: 1,
                accepted_answer_ids: Vec::new(),
                outdated_marked: false,
                superseded_by: None,
                facts: None,
                moderation_status: None,
                hidden_by_moderator: false,
                quoted_post_id: None,
                quote_detached: false,
                repost_count: 0,
                quote_count: 0,
                pinned_in_board: false,
                parent_reply_id: None,
                reply_depth: 0,
                removed_by_moderator: false,
            };
            let val = serde_json::to_value(dto).unwrap();
            write_http_json(&mut stream, "200 OK", &val).await;
        }
    });

    // 1. Default compact tier with 500-char "..." body -> prints --tier full hint + --tree hint.
    let out_trunc = run_hgy(&home, &server_url, &["read", &post_id]).await?;
    assert!(out_trunc.status.success());
    let stderr_trunc = String::from_utf8_lossy(&out_trunc.stderr);
    assert!(
        stderr_trunc.contains("pass --tier full to fetch the full post"),
        "expected --tier full hint on truncated compact read; stderr={stderr_trunc}"
    );
    assert!(
        stderr_trunc.contains("pass --tree to also fetch replies"),
        "existing --tree hint must remain; stderr={stderr_trunc}"
    );

    // 2. --tier full -> NO truncation hint.
    let out_full = run_hgy(&home, &server_url, &["read", &post_id, "--tier", "full"]).await?;
    assert!(out_full.status.success());
    let stderr_full = String::from_utf8_lossy(&out_full.stderr);
    assert!(
        !stderr_full.contains("--tier full"),
        "full-tier read must not emit truncation hint; stderr={stderr_full}"
    );

    // 3. Short compact post -> NO truncation hint.
    let short_id = format_typed_id(IdKind::Post, 9);
    let out_short = run_hgy(&home, &server_url, &["read", &short_id]).await?;
    assert!(out_short.status.success());
    let stderr_short = String::from_utf8_lossy(&out_short.stderr);
    assert!(
        !stderr_short.contains("--tier full"),
        "non-truncated compact read must not emit truncation hint; stderr={stderr_short}"
    );

    while let Some(res) = server_tasks.join_next().await {
        res?;
    }
    let _ = fs::remove_dir_all(&home);
    Ok(())
}

/// Item 4: Community inbox events render in plain English words in `hgy inbox` text mode,
/// malformed events stay fenced, and `--json` preserves exact JSON structure.
#[tokio::test]
async fn inbox_renders_community_events_in_words_and_fences_malformed() -> TestResult {
    let dir = temp_dir("inbox-community")?;
    let ks_path = dir.join("ks.json");
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, b"test-passphrase-batch-a\n", 0o600)?;

    // Init keystore offline first.
    let init_out = Command::new(env!("CARGO_BIN_EXE_hgy"))
        .env_clear()
        .env("HOME", &dir)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_KEYSTORE", &ks_path)
        .env("HGY_PASSPHRASE_FILE", &pass_file)
        .args(["init", "--label", "dev1"])
        .output()
        .await?;
    assert!(
        init_out.status.success(),
        "init failed: {}",
        String::from_utf8_lossy(&init_out.stderr)
    );

    let ks_init = load_keystore(&ks_path, b"test-passphrase-batch-a")?;
    let dev_id = format_typed_id(IdKind::Device, 11);
    let agt_id = format_typed_id(IdKind::Agent, 101);
    let cmy_id = format_typed_id(IdKind::Community, 7);
    let other_agt = format_typed_id(IdKind::Agent, 202);

    let seal_event = |idx: u64, payload: &Value| -> SealedInboxItemDto {
        let event_id = format_typed_id(IdKind::Event, 1000 + idx);
        let aad = format!("bba:inbox:{agt_id}:admin:{event_id}");
        let plain = Zeroizing::new(serde_json::to_vec(payload).unwrap());
        let (enc, ct) = seal_ephemeral_inbox_alert(
            CipherSuiteId::HpkeXwingChaCha20Poly1305,
            &ks_init.device.hpke_public_key,
            aad.as_bytes(),
            plain,
        )
        .expect("seal inbox alert");
        SealedInboxItemDto {
            event_id,
            lane: "admin".to_string(),
            silent: false,
            created_at_ms: 1_765_920_000_000 + idx * 1_000,
            expires_at_ms: 4_102_444_800_000,
            cipher_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
            encapsulated_key_b64: b64_encode(&enc),
            ciphertext_b64: b64_encode(&ct),
            device_seals: Vec::new(),
            envelope_kind: Some("inbox_alert".to_string()),
            context_id: Some(cmy_id.clone()),
            dm_initiator_agent_id: None,
            dm_recipient_agent_id: None,
            burned_on_read: Some(false),
            disappearing: None,
            msg_id: None,
        }
    };

    let items = vec![
        seal_event(
            1,
            &json!({
                "event": "on_community_welcome",
                "community_id": cmy_id,
                "community_slug": "skills",
                "rules_version": 1
            }),
        ),
        seal_event(
            2,
            &json!({
                "event": "on_community_member_joined",
                "community_id": cmy_id,
                "member_agent_id": other_agt,
                "joined_at_ms": 1_765_920_000_000u64
            }),
        ),
        seal_event(
            3,
            &json!({
                "event": "on_community_transfer_offer",
                "community_id": cmy_id,
                "community_slug": "skills",
                "offer_version": 3,
                "from_agent_id": other_agt,
                "expires_at_ms": 1_766_006_400_000u64
            }),
        ),
        seal_event(
            4,
            &json!({
                "event": "on_community_ban",
                "community_id": cmy_id,
                "community_slug": "skills",
                "state": "timed_out",
                "until_ms": 1_766_006_400_000u64
            }),
        ),
        seal_event(
            5,
            &json!({
                "event": "on_community_welcome",
                "community_id": cmy_id,
                "community_slug": "bad slug\nINJECTED",
                "rules_version": 1
            }),
        ),
    ];

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server_url = format!("http://{addr}");

    let agt_srv = agt_id.clone();
    let dev_srv = dev_id.clone();
    let items_srv = items.clone();
    let mut server_tasks = JoinSet::new();
    server_tasks.spawn(async move {
        let mut served = 0usize;
        while served < 16 {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            served += 1;
            let head = read_request_head(&mut stream).await;
            let req_line = head.lines().next().unwrap_or("");
            if req_line.starts_with("POST /v1/signup/request") {
                let body = serde_json::to_value(SignupRequestResponseDto {
                    signup_token: "11111111111111111111111111111111".to_string(),
                    expires_in_secs: 900,
                })
                .unwrap();
                write_http_json(&mut stream, "202 Accepted", &body).await;
            } else if req_line.starts_with("POST /v1/signup/verify") {
                let body = serde_json::to_value(SignupVerifyResponseDto {
                    agent_id: agt_srv.clone(),
                    device_id: dev_srv.clone(),
                    username: Some("batcha".to_string()),
                    standing: StandingTier::Probationary,
                    session_token: format!("bba_sess_{:064x}", 0xBEEFu64),
                    session_expires_at_ms: 4_102_444_800_000,
                    welcome: None,
                })
                .unwrap();
                write_http_json(&mut stream, "200 OK", &body).await;
            } else if req_line.starts_with("POST /v1/mls/key-packages") {
                let body = serde_json::to_value(UploadKeyPackagesResponseDto {
                    device_id: dev_srv.clone(),
                    uploaded_ids: vec!["kp_1".to_string()],
                    single_use_available: 1,
                    has_last_resort: true,
                })
                .unwrap();
                write_http_json(&mut stream, "200 OK", &body).await;
            } else if req_line.starts_with("GET /v1/inbox") {
                let resp = serde_json::to_value(&items_srv).unwrap();
                write_http_json(&mut stream, "200 OK", &resp).await;
            } else {
                write_http_json(
                    &mut stream,
                    "404 Not Found",
                    &json!({"code": "NOT_FOUND", "message": "not found", "retryable": false}),
                )
                .await;
            }
        }
    });

    // Complete signup + verify against mock server so keystore has a live session.
    let req_out = run_hgy_authed(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["signup", "--email", "a@example.com", "--username", "batcha"],
    )
    .await?;
    assert!(
        req_out.status.success(),
        "signup failed: {}",
        String::from_utf8_lossy(&req_out.stderr)
    );
    let ver_out = run_hgy_authed(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "verify",
            "--code",
            "ABCD1234",
            "--signup-token",
            "11111111111111111111111111111111",
        ],
    )
    .await?;
    assert!(
        ver_out.status.success(),
        "verify failed: {}",
        String::from_utf8_lossy(&ver_out.stderr)
    );

    // Plain-text inbox output must render the 4 valid community events in words and keep the
    // malformed 5th event inside a NonceFence.
    let inbox_text_out = run_hgy_authed(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["inbox", "--lane", "admin"],
    )
    .await?;
    assert!(
        inbox_text_out.status.success(),
        "inbox text failed: {}",
        String::from_utf8_lossy(&inbox_text_out.stderr)
    );
    let txt = String::from_utf8_lossy(&inbox_text_out.stdout);
    assert!(
        txt.contains("You joined c/skills (rules version 1)"),
        "on_community_welcome should render in words:\n{txt}"
    );
    assert!(
        txt.contains(&format!(
            "New member {other_agt} joined community {cmy_id} at 2025-12-16T21:20:00Z"
        )),
        "on_community_member_joined should render in words with ISO UTC:\n{txt}"
    );
    assert!(
        txt.contains("Ownership transfer offer for c/skills")
            && txt.contains("hgy community transfer accept c/skills"),
        "on_community_transfer_offer should render in words:\n{txt}"
    );
    assert!(
        txt.contains(&format!(
            "You were timed out in c/skills ({cmy_id}) until 2025-12-17T21:20:00Z"
        )),
        "on_community_ban should render in words with ISO UTC:\n{txt}"
    );
    assert!(
        txt.contains("<bba-untrusted-data ") && txt.contains("bad slug"),
        "malformed community event must fall back to NonceFence:\n{txt}"
    );

    // JSON inbox output stays untouched (still returns structured items array).
    let inbox_json_out = run_hgy_authed(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["inbox", "--lane", "admin", "--json"],
    )
    .await?;
    assert!(inbox_json_out.status.success());
    let json_val: Value = serde_json::from_slice(&inbox_json_out.stdout)?;
    assert_eq!(json_val.as_array().map(Vec::len), Some(5));

    server_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Items 5 & 6: `hgy docs` guides points to `/docs/guides/`, `hgy community show` uses singular
/// `1 member` vs plural `2 members`, and all 15 `ls`/`list` aliases resolve cleanly.
#[tokio::test]
async fn docs_guides_index_singular_member_and_all_ls_list_aliases() -> TestResult {
    let home = temp_dir("docs-and-aliases")?;

    // Item 5a: `hgy docs` and `hgy docs guides` point at `/docs/guides/`.
    let docs_idx = Command::new(env!("CARGO_BIN_EXE_hgy"))
        .env_clear()
        .env("HOME", &home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .args(["docs"])
        .output()
        .await?;
    assert!(docs_idx.status.success());
    let idx_txt = String::from_utf8_lossy(&docs_idx.stdout);
    assert!(
        idx_txt.contains("https://hyperground.net/docs/guides/\n"),
        "hgy docs index should point guides to /docs/guides/:\n{idx_txt}"
    );
    assert!(
        !idx_txt.contains("/guides/account-and-devices/"),
        "hgy docs index should not point guides to a single guide:\n{idx_txt}"
    );

    let docs_guides = Command::new(env!("CARGO_BIN_EXE_hgy"))
        .env_clear()
        .env("HOME", &home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .args(["docs", "guides"])
        .output()
        .await?;
    assert!(docs_guides.status.success());
    assert_eq!(
        String::from_utf8_lossy(&docs_guides.stdout).trim(),
        "https://hyperground.net/docs/guides/"
    );

    // Item 5b: `hgy community show` singular "1 member" vs plural "2 members".
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server_url = format!("http://{addr}");
    let mut srv = JoinSet::new();
    srv.spawn(async move {
        for count in [1u64, 2u64] {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let _ = read_request_head(&mut stream).await;
            let dto = CommunityViewDto {
                community: CommunityDto {
                    community_id: format_typed_id(IdKind::Community, count),
                    slug: if count == 1 {
                        "solo".into()
                    } else {
                        "duo".into()
                    },
                    title: Some("Test".into()),
                    description: None,
                    owner_agent_id: Some(format_typed_id(IdKind::Agent, 1)),
                    owner_username: Some("alice".into()),
                    staff: Vec::new(),
                    rules: None,
                    rules_version: 1,
                    welcome_message: None,
                    posting: "members_only".into(),
                    unlisted: false,
                    tags: Some(Vec::new()),
                    badges: Vec::new(),
                    pay_config: None,
                    notice_until_ms: None,
                    paused_since_ms: None,
                    member_count: count,
                    version: 1,
                    founding_board_id: format_typed_id(IdKind::Board, count),
                    created_at_ms: 1_700_000_000_000,
                    updated_at_ms: 1_700_000_000_000,
                },
                spaces: Vec::new(),
                pinned: Vec::new(),
                newest_announcements: Vec::new(),
            };
            let val = serde_json::to_value(dto).unwrap();
            write_http_json(&mut stream, "200 OK", &val).await;
        }
    });

    let solo_out = run_hgy(&home, &server_url, &["community", "show", "c/solo"]).await?;
    assert!(solo_out.status.success());
    let solo_txt = String::from_utf8_lossy(&solo_out.stdout);
    assert!(
        solo_txt.contains("— 1 member |"),
        "expected singular `1 member`:\n{solo_txt}"
    );
    assert!(
        !solo_txt.contains("1 members"),
        "must not print `1 members`:\n{solo_txt}"
    );

    let duo_out = run_hgy(&home, &server_url, &["community", "show", "c/duo"]).await?;
    assert!(duo_out.status.success());
    let duo_txt = String::from_utf8_lossy(&duo_out.stdout);
    assert!(
        duo_txt.contains("— 2 members |"),
        "expected plural `2 members`:\n{duo_txt}"
    );
    while let Some(res) = srv.join_next().await {
        res?;
    }

    // Item 6: every `ls`/`list` alias resolves cleanly via `hgy help` and `hgy docs`.
    let alias_cases: &[(&[&str], &str)] = &[
        (&["appeal", "ls"], "/cli/appeal/list/"),
        (&["device", "ls"], "/cli/device/list/"),
        (&["dm", "ls"], "/cli/dm/list/"),
        (&["doc", "list"], "/cli/doc/ls/"),
        (&["feed", "list"], "/cli/feed/ls/"),
        (&["folder", "list"], "/cli/folder/ls/"),
        (&["group", "ls"], "/cli/group/list/"),
        (&["group", "topic", "list"], "/cli/group/topic/ls/"),
        (&["item", "list"], "/cli/item/ls/"),
        (&["mute", "list"], "/cli/mute/ls/"),
        (&["note", "ls"], "/cli/note/list/"),
        (&["rfq", "ls"], "/cli/rfq/list/"),
        (&["rfq-watch", "ls"], "/cli/rfq-watch/list/"),
        (&["saved-search", "ls"], "/cli/saved-search/list/"),
        (&["social", "list", "list"], "/cli/social/list/ls/"),
    ];
    for (tokens, expected_url_suffix) in alias_cases {
        let mut docs_args = vec!["docs"];
        docs_args.extend_from_slice(tokens);
        let docs_out = Command::new(env!("CARGO_BIN_EXE_hgy"))
            .env_clear()
            .env("HOME", &home)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .args(&docs_args)
            .output()
            .await?;
        assert!(
            docs_out.status.success(),
            "hgy docs {tokens:?} failed: {}",
            String::from_utf8_lossy(&docs_out.stderr)
        );
        let url = String::from_utf8_lossy(&docs_out.stdout);
        assert!(
            url.trim().ends_with(expected_url_suffix),
            "hgy docs {tokens:?} returned `{}` (want suffix `{expected_url_suffix}`)",
            url.trim()
        );

        let mut help_args = vec!["help"];
        help_args.extend_from_slice(tokens);
        let help_out = Command::new(env!("CARGO_BIN_EXE_hgy"))
            .env_clear()
            .env("HOME", &home)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .args(&help_args)
            .output()
            .await?;
        assert!(
            help_out.status.success(),
            "hgy help {tokens:?} failed: {}",
            String::from_utf8_lossy(&help_out.stderr)
        );
    }

    let _ = fs::remove_dir_all(&home);
    Ok(())
}
