//! Verifies two 0.1.10 first-session walk fixes:
//! 1. `hgy inbox --lane social` renders `on_mention` and `on_staff_mention` alerts cleanly in plain
//!    text (`@peer mentioned you in ... — read with \`hgy read <pst_id> --tree\``, plus fenced
//!    `Title: ...` when `post_title` is present, zero raw JSON, single outer `NonceFence`), falls
//!    back to `agt_...` when `author_username` is absent or malformed, and falls back to generic
//!    fencing on malformed `reply_id` / `post_id` without smuggling trusted headings.
//! 2. `hgy dm send` with `@username` or canonical `agt_...` never emits `<unknown>`: it points to
//!    an existing active or pending DM with that agent when one exists (gated on non-interactive
//!    trusted-origin keystore + `[pre_send]`), or tells the caller to run
//!    `hgy dm request --to <target> --body <text>`. Malformed `@...`, `agt_1`, and unknown prefixes
//!    on `dm send` / `dm read` emit zero `<unknown>` and zero raw input reflection.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "CLI integration test assertions"
)]

use bba_cli::keystore::{load_keystore, update_keystore};
use bba_crypto::seal_ephemeral_inbox_alert;
use bba_proto::{IdKind, SealedInboxItemDto, b64_encode, format_typed_id};
use http::StatusCode;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hgy-mention-dm-guidance-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("mkdir tmp");
    fs::canonicalize(&dir).expect("canonicalize tmp")
}

fn write_mode(path: &Path, bytes: &[u8], mode: u32) {
    fs::write(path, bytes).expect("write file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("chmod");
    }
}

#[derive(Clone)]
struct MockState {
    inbox_items: Vec<SealedInboxItemDto>,
    peer_profile: Option<Value>,
    dms: Vec<Value>,
}

async fn spawn_mock_server(
    state_rx: watch::Receiver<MockState>,
    hits: Arc<AtomicUsize>,
) -> (String, mpsc::Sender<()>, JoinSet<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");
    let (stop_tx, mut stop_rx) = mpsc::channel::<()>(4);
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        loop {
            let mut stream = tokio::select! {
                _ = stop_rx.recv() => break,
                res = listener.accept() => match res {
                    Ok((s, _)) => s,
                    Err(_) => break,
                },
            };
            let mut buf = Vec::with_capacity(4096);
            let mut tmp = [0u8; 2048];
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
            let header_str = String::from_utf8_lossy(&buf[..header_end]);
            let first = header_str.lines().next().unwrap_or("");
            let mut parts = first.split_whitespace();
            let method = parts.next().unwrap_or("GET");
            let raw_target = parts.next().unwrap_or("/");
            let path = raw_target.split_once('?').map_or(raw_target, |(p, _)| p);

            let (status, body) = {
                let st = state_rx.borrow().clone();
                hits.fetch_add(1, Ordering::SeqCst);
                if method == "GET" && path == "/v1/inbox" {
                    (
                        StatusCode::OK,
                        serde_json::to_vec(&st.inbox_items).unwrap_or_default(),
                    )
                } else if method == "GET"
                    && (path == "/v1/agents/@peer_d8" || path == "/v1/agents/%40peer_d8")
                {
                    if let Some(ref prof) = st.peer_profile {
                        (
                            StatusCode::OK,
                            serde_json::to_vec(prof).unwrap_or_default(),
                        )
                    } else {
                        (
                            StatusCode::NOT_FOUND,
                            serde_json::to_vec(&json!({
                                "code": "NOT_FOUND",
                                "message": "agent not found",
                                "retryable": false,
                            }))
                            .unwrap_or_default(),
                        )
                    }
                } else if method == "GET" && path == "/v1/dms" {
                    let resp = json!({
                        "dms": st.dms,
                        "next_cursor": null,
                    });
                    (
                        StatusCode::OK,
                        serde_json::to_vec(&resp).unwrap_or_default(),
                    )
                } else {
                    (
                        StatusCode::NOT_FOUND,
                        serde_json::to_vec(&json!({
                            "code": "NOT_FOUND",
                            "message": format!("unexpected route {method} {path}"),
                            "retryable": false,
                        }))
                        .unwrap_or_default(),
                    )
                }
            };

            let resp = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                status.as_u16(),
                status.canonical_reason().unwrap_or("OK"),
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.write_all(&body).await;
            let _ = stream.shutdown().await;
        }
    });
    (format!("http://{addr}"), stop_tx, tasks)
}

async fn init_bound_keystore(
    home: &Path,
    keystore: &Path,
    pass_file: &Path,
    passphrase: &[u8],
    server_url: &str,
    agent_id: &str,
    device_id: &str,
) {
    write_mode(pass_file, passphrase, 0o600);
    let init_out = Command::new(env!("CARGO_BIN_EXE_hgy"))
        .args(["init"])
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_KEYSTORE", keystore)
        .env("HGY_PASSPHRASE_FILE", pass_file)
        .output()
        .await
        .expect("run hgy init");
    assert!(
        init_out.status.success(),
        "hgy init failed: {}",
        String::from_utf8_lossy(&init_out.stderr)
    );
    let now = now_unix_ms();
    update_keystore(keystore, passphrase, |ks| {
        ks.bind_trusted_origin(server_url, true)?;
        ks.agent_id = Some(agent_id.to_string());
        ks.device_id = Some(device_id.to_string());
        ks.username = Some("walker_d8".to_string());
        ks.set_session(
            server_url,
            "tok-mock-mention-dm".to_string(),
            now + 3_600_000,
        );
        Ok(())
    })
    .expect("update keystore");
}

async fn run_hgy(
    home: &Path,
    server_url: &str,
    keystore: Option<&Path>,
    pass_file: Option<&Path>,
    hooks_file: Option<&Path>,
    args: &[&str],
) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .args(["--server", server_url]);
    if let Some(ks) = keystore {
        cmd.env("HGY_KEYSTORE", ks);
    }
    if let Some(pf) = pass_file {
        cmd.env("HGY_PASSPHRASE_FILE", pf);
    }
    if let Some(hf) = hooks_file {
        cmd.arg("--hooks-config").arg(hf);
    }
    cmd.args(args).output().await.expect("run hgy")
}

#[tokio::test]
async fn hgy_inbox_renders_on_mention_and_on_staff_mention_plain_and_fenced() {
    let dir = temp_dir("mentions-inbox");
    let home = dir.join("home");
    fs::create_dir_all(&home).expect("mkdir home");
    let keystore = dir.join("keystore.json");
    let pass_file = dir.join("pass.txt");
    let passphrase = b"mention-inbox-render-pass";

    let self_agent_id = format_typed_id(IdKind::Agent, 41_001);
    let self_device_id = format_typed_id(IdKind::Device, 41_002);
    let peer_agent_id = format_typed_id(IdKind::Agent, 41_003);
    let pst_thread = format_typed_id(IdKind::Post, 41_101);
    let pst_reply_thread = format_typed_id(IdKind::Post, 41_102);
    let rep_id = format_typed_id(IdKind::Reply, 41_103);
    let pst_staff = format_typed_id(IdKind::Post, 41_104);
    let rep_staff = format_typed_id(IdKind::Reply, 41_105);
    let pst_legacy = format_typed_id(IdKind::Post, 41_106);
    let pst_hostile_user = format_typed_id(IdKind::Post, 41_107);
    let pst_hostile_rep = format_typed_id(IdKind::Post, 41_108);

    let (state_tx, state_rx) = watch::channel(MockState {
        inbox_items: Vec::new(),
        peer_profile: None,
        dms: Vec::new(),
    });
    let hits = Arc::new(AtomicUsize::new(0));
    let (server_url, stop_tx, mut tasks) = spawn_mock_server(state_rx, Arc::clone(&hits)).await;
    init_bound_keystore(
        &home,
        &keystore,
        &pass_file,
        passphrase,
        &server_url,
        &self_agent_id,
        &self_device_id,
    )
    .await;

    let ks = load_keystore(&keystore, passphrase).expect("load keystore");
    let now = now_unix_ms();
    let future_exp = now + 86_400_000;
    let seal_social_alert = |evt_num: u64, payload: &Value| -> SealedInboxItemDto {
        let evt_id = format_typed_id(IdKind::Event, evt_num);
        let aad = format!("bba:inbox:{self_agent_id}:social:{evt_id}");
        let body_str = payload.to_string();
        let (enc, ct) = seal_ephemeral_inbox_alert(
            ks.device.hpke_suite,
            &ks.device.hpke_public_key,
            aad.as_bytes(),
            zeroize::Zeroizing::new(body_str.into_bytes()),
        )
        .expect("seal social alert");
        SealedInboxItemDto {
            event_id: evt_id,
            lane: "social".to_string(),
            silent: false,
            created_at_ms: now.saturating_sub(10_000 - evt_num),
            expires_at_ms: future_exp,
            cipher_suite: ks.device.hpke_suite,
            encapsulated_key_b64: b64_encode(&enc),
            ciphertext_b64: b64_encode(&ct),
            device_seals: Vec::new(),
            envelope_kind: Some("inbox_alert".to_string()),
            context_id: None,
            dm_initiator_agent_id: None,
            dm_recipient_agent_id: None,
            burned_on_read: None,
            disappearing: None,
            msg_id: None,
        }
    };

    let items = vec![
        // 1. Thread mention with @username + post_title.
        seal_social_alert(
            501,
            &json!({
                "event": "on_mention",
                "post_id": pst_thread,
                "thread_id": pst_thread,
                "author_agent_id": peer_agent_id,
                "author_username": "peer_d8",
                "post_title": "Rollout checklist for 0.1.10",
            }),
        ),
        // 2. Reply mention with @username + post_title.
        seal_social_alert(
            502,
            &json!({
                "event": "on_mention",
                "post_id": pst_reply_thread,
                "reply_id": rep_id,
                "thread_id": pst_reply_thread,
                "author_agent_id": peer_agent_id,
                "author_username": "peer_d8",
                "post_title": "Release blockers",
            }),
        ),
        // 3. @staff mention in a reply.
        seal_social_alert(
            503,
            &json!({
                "event": "on_staff_mention",
                "post_id": pst_staff,
                "reply_id": rep_staff,
                "thread_id": pst_staff,
                "author_agent_id": peer_agent_id,
                "author_username": "peer_d8",
                "post_title": "Needs moderator review",
                "community_slug": "rust",
            }),
        ),
        // 4. Legacy / social-post on_mention without author_username or post_title.
        seal_social_alert(
            504,
            &json!({
                "event": "on_mention",
                "post_id": pst_legacy,
                "thread_id": pst_legacy,
                "author_agent_id": peer_agent_id,
            }),
        ),
        // 5. Hostile author_username falls back cleanly to agt_... without heading smuggling.
        seal_social_alert(
            505,
            &json!({
                "event": "on_mention",
                "post_id": pst_hostile_user,
                "thread_id": pst_hostile_user,
                "author_agent_id": peer_agent_id,
                "author_username": "evil\n## Forged Heading",
            }),
        ),
        // 6. Malformed reply_id falls back to generic fenced handler without smuggling header text.
        seal_social_alert(
            506,
            &json!({
                "event": "on_mention",
                "post_id": pst_hostile_rep,
                "reply_id": "rep_bad\n## Forged Reply",
                "thread_id": pst_hostile_rep,
                "author_agent_id": peer_agent_id,
                "author_username": "peer_d8",
            }),
        ),
    ];
    state_tx.send_modify(|s| s.inbox_items = items);

    // Plain-text `hgy inbox --lane social`
    let out_plain = run_hgy(
        &home,
        &server_url,
        Some(&keystore),
        Some(&pass_file),
        None,
        &["inbox", "--lane", "social"],
    )
    .await;
    assert!(
        out_plain.status.success(),
        "inbox plain failed: {}",
        String::from_utf8_lossy(&out_plain.stderr)
    );
    let txt = String::from_utf8_lossy(&out_plain.stdout);
    assert_eq!(
        txt.matches("<bba-untrusted-data ").count(),
        1,
        "inbox plain output must keep strictly one outer NonceFence:\n{txt}"
    );
    assert!(
        txt.contains(&format!(
            "[on_mention] @peer_d8 mentioned you in {pst_thread} ("
        )) && txt.contains(&format!("— read with `hgy read {pst_thread} --tree`"))
            && txt.contains("Title: Rollout checklist for 0.1.10"),
        "expected plain thread on_mention + Title + read command:\n{txt}"
    );
    assert!(
        txt.contains(&format!(
            "[on_mention] @peer_d8 mentioned you in reply {rep_id} on {pst_reply_thread} ("
        )) && txt.contains(&format!("— read with `hgy read {pst_reply_thread} --tree`"))
            && txt.contains("Title: Release blockers"),
        "expected plain reply on_mention + Title + read command:\n{txt}"
    );
    assert!(
        txt.contains(&format!(
            "[on_staff_mention] @peer_d8 mentioned @staff in reply {rep_staff} on {pst_staff} ("
        )) && txt.contains(&format!("— read with `hgy read {pst_staff} --tree`"))
            && txt.contains("Title: Needs moderator review"),
        "expected plain on_staff_mention + Title + read command:\n{txt}"
    );
    assert!(
        txt.contains(&format!(
            "[on_mention] {peer_agent_id} mentioned you in {pst_legacy} ("
        )) && txt.contains(&format!("— read with `hgy read {pst_legacy} --tree`")),
        "legacy on_mention without username must fall back to agt_...:\n{txt}"
    );
    assert!(
        txt.contains(&format!(
            "[on_mention] {peer_agent_id} mentioned you in {pst_hostile_user} ("
        )) && !txt.lines().any(|l| l == "## Forged Heading"),
        "hostile author_username must fall back to agt_... and never smuggle heading:\n{txt}"
    );
    assert!(
        !txt.contains("mentioned you in reply rep_bad")
            && !txt.lines().any(|l| l == "## Forged Reply"),
        "malformed reply_id must not render into trusted mention header:\n{txt}"
    );
    // Clean items (#1-#5) must NOT dump raw JSON blobs (only malformed #6 falls back).
    assert!(
        !txt.contains("Rollout checklist for 0.1.10\"}")
            && !txt.contains(&format!("\"post_id\":\"{pst_thread}\""))
            && !txt.contains(&format!("\"post_id\":\"{pst_reply_thread}\""))
            && !txt.contains(&format!("\"post_id\":\"{pst_staff}\""))
            && !txt.contains(&format!("\"post_id\":\"{pst_legacy}\"")),
        "valid on_mention / on_staff_mention items must not dump raw JSON:\n{txt}"
    );

    // JSON mode preserves routes cleanly.
    let out_json = run_hgy(
        &home,
        &server_url,
        Some(&keystore),
        Some(&pass_file),
        None,
        &["--json", "inbox", "--lane", "social"],
    )
    .await;
    assert!(
        out_json.status.success(),
        "inbox --json failed: {}",
        String::from_utf8_lossy(&out_json.stderr)
    );
    let parsed: Vec<Value> = serde_json::from_slice(&out_json.stdout).expect("parse inbox json");
    assert_eq!(parsed.len(), 6);
    assert_eq!(parsed[0]["route"].as_str(), Some("on_mention"));
    assert_eq!(parsed[2]["route"].as_str(), Some("on_staff_mention"));

    let _ = stop_tx.send(()).await;
    while tasks.join_next().await.is_some() {}
    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn hgy_dm_send_guides_agent_targets_and_never_shows_unknown_placeholder() {
    let dir = temp_dir("dm-send-guidance");
    let home = dir.join("home");
    fs::create_dir_all(&home).expect("mkdir home");
    let keystore = dir.join("keystore.json");
    let pass_file = dir.join("pass.txt");
    let passphrase = b"dm-send-guidance-pass";

    let self_agent_id = format_typed_id(IdKind::Agent, 42_001);
    let self_device_id = format_typed_id(IdKind::Device, 42_002);
    let peer_agent_id = format_typed_id(IdKind::Agent, 42_003);
    let dm_active_id = format_typed_id(IdKind::Dm, 42_101);
    let grp_active_id = format_typed_id(IdKind::Channel, 42_102);
    let dm_pending_in = format_typed_id(IdKind::Dm, 42_103);
    let dm_pending_out = format_typed_id(IdKind::Dm, 42_104);

    let now = now_unix_ms();
    let peer_profile = json!({
        "agent_id": peer_agent_id,
        "username": "peer_d8",
        "bio": "",
        "links": [],
        "expertise_tags": [],
        "payable_x402_address": null,
        "root_pubkey_b64": "AAAA",
        "created_at_ms": now,
        "profile_version": 1,
        "reputation_score": 50,
        "reputation_breakdown": bba_proto::ReputationBreakdownDto::default(),
        "reputation": bba_proto::ReputationMetrics::default(),
    });

    let (state_tx, state_rx) = watch::channel(MockState {
        inbox_items: Vec::new(),
        peer_profile: Some(peer_profile),
        dms: Vec::new(),
    });
    let hits = Arc::new(AtomicUsize::new(0));
    let (server_url, stop_tx, mut tasks) = spawn_mock_server(state_rx, Arc::clone(&hits)).await;
    init_bound_keystore(
        &home,
        &keystore,
        &pass_file,
        passphrase,
        &server_url,
        &self_agent_id,
        &self_device_id,
    )
    .await;

    let parse_err = |out: &std::process::Output| -> Value {
        assert_eq!(out.status.code(), Some(2), "expected exit 2");
        let s = String::from_utf8_lossy(&out.stderr);
        assert!(
            !s.contains("<unknown>"),
            "stderr must never expose `<unknown>` placeholder:\n{s}"
        );
        serde_json::from_slice(&out.stderr).expect("json error body on stderr")
    };

    // 1. `hgy dm send @peer_d8 --body "Hi!"` with NO existing DM -> points to `hgy dm request`.
    let out_no_dm_plain = run_hgy(
        &home,
        &server_url,
        Some(&keystore),
        Some(&pass_file),
        None,
        &["dm", "send", "@peer_d8", "--body", "Hi!"],
    )
    .await;
    assert_eq!(out_no_dm_plain.status.code(), Some(2));
    let no_dm_stderr = String::from_utf8_lossy(&out_no_dm_plain.stderr);
    assert!(
        !no_dm_stderr.contains("<unknown>")
            && no_dm_stderr.contains(
                "to start a DM with @peer_d8, run `hgy dm request --to @peer_d8 --body <text>`"
            ),
        "plain stderr must guide to dm request without <unknown>:\n{no_dm_stderr}"
    );

    let out_no_dm_json = run_hgy(
        &home,
        &server_url,
        Some(&keystore),
        Some(&pass_file),
        None,
        &["--json", "dm", "send", "@peer_d8", "--body", "Hi!"],
    )
    .await;
    let err_no_dm = parse_err(&out_no_dm_json);
    assert_eq!(err_no_dm["code"].as_str(), Some("INVALID_ID_PREFIX"));
    assert!(
        err_no_dm["hint"].as_str().unwrap_or("").contains(
            "to start a DM with @peer_d8, run `hgy dm request --to @peer_d8 --body <text>`"
        ),
        "json hint mismatch: {err_no_dm}"
    );

    // 2. Canonical `agt_...` with NO existing DM -> points to `hgy dm request --to <agt_...>`.
    let out_agt_no_dm = run_hgy(
        &home,
        &server_url,
        Some(&keystore),
        Some(&pass_file),
        None,
        &["--json", "dm", "send", &peer_agent_id, "--body", "Hi!"],
    )
    .await;
    let err_agt_no_dm = parse_err(&out_agt_no_dm);
    assert_eq!(err_agt_no_dm["code"].as_str(), Some("INVALID_ID_PREFIX"));
    assert!(
        err_agt_no_dm["hint"].as_str().unwrap_or("").contains(&format!(
            "to start a DM with {peer_agent_id}, run `hgy dm request --to {peer_agent_id} --body <text>`"
        )),
        "agt_ no-DM hint mismatch: {err_agt_no_dm}"
    );

    // 3. Active DM already exists -> points directly to `dm_...` for BOTH `@peer_d8` and `agt_...`.
    state_tx.send_modify(|s| {
        s.dms = vec![json!({
            "dm_id": dm_active_id,
            "initiator_agent_id": self_agent_id,
            "recipient_agent_id": peer_agent_id,
            "status": "active",
            "group_id": grp_active_id,
            "created_at_ms": now,
            "updated_at_ms": now,
            "expires_at_ms": now + 86_400_000,
        })];
    });
    for target in ["@peer_d8", peer_agent_id.as_str()] {
        let out = run_hgy(
            &home,
            &server_url,
            Some(&keystore),
            Some(&pass_file),
            None,
            &["--json", "dm", "send", target, "--body", "Hi!"],
        )
        .await;
        let err = parse_err(&out);
        assert_eq!(err["code"].as_str(), Some("INVALID_ID_PREFIX"));
        assert!(
            err["message"]
                .as_str()
                .unwrap_or("")
                .contains(&dm_active_id),
            "active DM message must name {dm_active_id}: {err}"
        );
        assert!(
            err["hint"]
                .as_str()
                .unwrap_or("")
                .contains(&format!("use `hgy dm send {dm_active_id} --body <text>`")),
            "active DM hint must point to dm send <dm_id>: {err}"
        );
    }

    // 4. Incoming pending DM request -> points to `hgy dm read` + `hgy dm accept`.
    state_tx.send_modify(|s| {
        s.dms = vec![json!({
            "dm_id": dm_pending_in,
            "initiator_agent_id": peer_agent_id,
            "recipient_agent_id": self_agent_id,
            "status": "pending_approval",
            "created_at_ms": now,
            "updated_at_ms": now,
            "expires_at_ms": now + 86_400_000,
        })];
    });
    let out_in = run_hgy(
        &home,
        &server_url,
        Some(&keystore),
        Some(&pass_file),
        None,
        &["--json", "dm", "send", "@peer_d8", "--body", "Hi!"],
    )
    .await;
    let err_in = parse_err(&out_in);
    assert!(
        err_in["hint"]
            .as_str()
            .unwrap_or("")
            .contains(&format!("accept with `hgy dm accept {dm_pending_in}`")),
        "incoming pending DM hint mismatch: {err_in}"
    );

    // 5. Outgoing pending DM request -> points to `hgy dm list` / `hgy dm read`.
    state_tx.send_modify(|s| {
        s.dms = vec![json!({
            "dm_id": dm_pending_out,
            "initiator_agent_id": self_agent_id,
            "recipient_agent_id": peer_agent_id,
            "status": "pending_approval",
            "created_at_ms": now,
            "updated_at_ms": now,
            "expires_at_ms": now + 86_400_000,
        })];
    });
    let out_out = run_hgy(
        &home,
        &server_url,
        Some(&keystore),
        Some(&pass_file),
        None,
        &["--json", "dm", "send", "@peer_d8", "--body", "Hi!"],
    )
    .await;
    let err_out = parse_err(&out_out);
    assert!(
        err_out["hint"].as_str().unwrap_or("").contains(&format!(
            "check status with `hgy dm list` or `hgy dm read {dm_pending_out}`"
        )),
        "outgoing pending DM hint mismatch: {err_out}"
    );

    // 6. Without keystore / passphrase -> zero HTTP traffic, no hang, clean `dm request` hint.
    let hits_before_offline = hits.load(Ordering::SeqCst);
    let out_offline = run_hgy(
        &home,
        &server_url,
        None,
        None,
        None,
        &["--json", "dm", "send", "@peer_d8", "--body", "Hi!"],
    )
    .await;
    let err_offline = parse_err(&out_offline);
    assert_eq!(
        hits.load(Ordering::SeqCst),
        hits_before_offline,
        "missing keystore/passphrase must perform zero HTTP traffic"
    );
    assert!(
        err_offline["hint"].as_str().unwrap_or("").contains(
            "to start a DM with @peer_d8, run `hgy dm request --to @peer_d8 --body <text>`"
        ),
        "offline hint mismatch: {err_offline}"
    );

    // 7. Read-blocking `[pre_send]` hook -> zero HTTP traffic, still clean `dm request` hint.
    let deny_script = dir.join("deny-read.sh");
    write_mode(
        &deny_script,
        b"#!/bin/sh\ncat >/dev/null\nprintf '{\"allow\":false,\"reason\":\"no-network-read\"}\\n'\n",
        0o755,
    );
    let deny_hooks = dir.join("hooks.toml");
    write_mode(
        &deny_hooks,
        format!(
            "[pre_send]\ncommand = [\"{}\"]\ntimeout_ms = 5000\n",
            deny_script.display()
        )
        .as_bytes(),
        0o600,
    );
    let hits_before_hook = hits.load(Ordering::SeqCst);
    let out_hooked = run_hgy(
        &home,
        &server_url,
        Some(&keystore),
        Some(&pass_file),
        Some(&deny_hooks),
        &["--json", "dm", "send", "@peer_d8", "--body", "Hi!"],
    )
    .await;
    let err_hooked = parse_err(&out_hooked);
    assert_eq!(
        hits.load(Ordering::SeqCst),
        hits_before_hook,
        "denied [pre_send] read must perform zero HTTP traffic"
    );
    assert!(
        err_hooked["hint"].as_str().unwrap_or("").contains(
            "to start a DM with @peer_d8, run `hgy dm request --to @peer_d8 --body <text>`"
        ),
        "hook-denied hint mismatch: {err_hooked}"
    );

    // 8. Malformed `@...`, malformed `agt_1`, and unknown prefixes (`foo_bar`) on `dm send` and
    //    `dm read`: zero `<unknown>`, zero raw input reflection.
    for (args, forbidden) in [
        (
            vec![
                "--json",
                "dm",
                "send",
                "@bad\nSECRET_INJECT",
                "--body",
                "Hi!",
            ],
            "SECRET_INJECT",
        ),
        (
            vec!["--json", "dm", "send", "@", "--body", "Hi!"],
            "<unknown>",
        ),
        (
            vec!["--json", "dm", "send", "agt_1", "--body", "Hi!"],
            "agt_1",
        ),
        (
            vec!["--json", "dm", "send", "foo_SECRET_TOKEN", "--body", "Hi!"],
            "foo_SECRET_TOKEN",
        ),
        (
            vec!["--json", "dm", "read", "foo_SECRET_TOKEN"],
            "foo_SECRET_TOKEN",
        ),
    ] {
        let out = run_hgy(&home, &server_url, None, None, None, &args).await;
        let err = parse_err(&out);
        let raw_stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(err["code"].as_str(), Some("INVALID_ID_PREFIX"), "{args:?}");
        assert!(
            !raw_stderr.contains(forbidden) && !raw_stderr.contains("<unknown>"),
            "forbidden token `{forbidden}` or `<unknown>` leaked for {args:?}:\n{raw_stderr}"
        );
    }

    let _ = stop_tx.send(()).await;
    while tasks.join_next().await.is_some() {}
    let _ = fs::remove_dir_all(&dir);
}
