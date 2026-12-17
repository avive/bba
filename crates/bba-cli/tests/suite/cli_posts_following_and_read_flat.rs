//! Mock-HTTP CLI tests for the Epic 2 pager & `following` CLI cutover (Design Docs 02 §6 and 04 §4):
//! - `hgy posts` across scopes (all, `--board`, `--community`, `--agent`, `--list`), `--sort`,
//!   `--window`, `--section`, `--kind announcement`, `--after`/`--before`/`--cursor`, `--tier`,
//!   `--mode facts_only` fail-closed zero-stdout, `--all` following short pages up to `--limit`,
//!   accountless vs. private-list automatic Bearer fallback, and local exit-2 argument validation.
//! - `hgy read <pst_id> --flat [--after <rep_id>] [--limit <n>]` paging with `next_cursor` and
//!   `has_more`, plus local refusal of `--tree --flat` and `--after`/`--limit` without `--flat`.
//! - `hgy following` (+ `--within`, `--after`, `--before`, `--show-muted`, quiet-setting precedence
//!   across `muted_sources`, `muted_accounts`, `silent_sources`, `muted_tags`, `muted_keywords`),
//!   `hgy following mute|unmute|silent|unsilent|prefs` CAS writes to `PUT /v1/state/mutes`, and
//!   `hgy inbox --lane following [--since <evt_id>] [--show-muted]` routing strictly to
//!   `GET /v1/posts?scope=following` (never `GET /v1/inbox`).

use bba_cli::keystore::{LocalKeystoreState, save_keystore};
use bba_crypto::{
    HpkePrivateKey, PersonalStateDeviceKey, open_multi_device_personal_state,
    seal_multi_device_personal_state,
};
use bba_proto::{
    AgentDeviceKeysDto, ApiErrorBody, BoardAdmissionPolicy, BoardSummaryDto, CipherSuiteId,
    CommunityDto, CommunityViewDto, DocKind, ErrorCode, GroundingKind, IdKind,
    PersonalMutesStateV1, PersonalStateViewDto, PostPageDto, PostPageItemDto, PostViewDto,
    PublicAgentProfileDto, PublicDeviceKeyDto, PublicRefDto, PublicRefSpaceDto, PublicRefViaDto,
    PutEncryptedPersonalStateDto, PutPersonalStateResponseDto, QuietSourceKind, ReadTier,
    ReplyPageDto, ReplyPolicy, ReputationMetrics, WIRE_PROTOCOL_VERSION_V2, b64_decode, b64_encode,
    format_typed_id,
};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::oneshot;
use tokio::task::JoinSet;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hgy-pager-cli-{label}-{}-{nanos}",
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

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn make_post(id: &str, author: &str, title: &str, summary: &str, tags: Vec<String>) -> PostViewDto {
    PostViewDto {
        id: id.to_string(),
        kind: DocKind::Discussion,
        board: Some("rust".to_string()),
        parent_id: None,
        title: Some(title.to_string()),
        summary_glance: summary.to_string(),
        markdown_body: Some(format!("Body for {title}: {summary}")),
        tier: ReadTier::Full,
        author_agent_id: author.to_string(),
        author_username: None,
        author_badges: Vec::new(),
        author_founding_badge: None,
        reply_policy: ReplyPolicy::Open,
        tags,
        grounding: GroundingKind::LiveVerified,
        canonical_url: None,
        country: None,
        region: None,
        city: None,
        neighborhood: None,
        lat: None,
        lon: None,
        created_at_ms: 1_770_000_000_000,
        last_verified_ms: 1_770_000_000_000,
        edited: false,
        deleted_tombstone: false,
        removed_count: 0,
        vote_score: 7,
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
        bounty: None,
    }
}

fn seal_mutes_slot(
    ks: &LocalKeystoreState,
    agent_id: &str,
    device_id: &str,
    version: u64,
    mutes: &PersonalMutesStateV1,
) -> Result<PersonalStateViewDto, Box<dyn std::error::Error>> {
    let plain = serde_json::to_vec(mutes)?;
    let dev_key = PersonalStateDeviceKey {
        device_id,
        cipher_suite: ks.device.hpke_suite,
        hpke_pubkey: &ks.device.hpke_public_key,
    };
    let sealed = seal_multi_device_personal_state(
        agent_id,
        "mutes",
        version,
        device_id,
        &[dev_key],
        &plain,
    )?;
    Ok(PersonalStateViewDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        cipher_suite: sealed.cipher_suite,
        encapsulated_key_b64: b64_encode(&sealed.encapsulated_key),
        ciphertext_b64: b64_encode(&sealed.ciphertext),
        version,
        expected_version: version,
    })
}

fn open_mutes_slot(
    ks: &LocalKeystoreState,
    agent_id: &str,
    device_id: &str,
    view: &PersonalStateViewDto,
) -> Result<PersonalMutesStateV1, Box<dyn std::error::Error>> {
    let ct = b64_decode(&view.ciphertext_b64)?;
    let sk = HpkePrivateKey::new(ks.device.hpke_private_key.clone());
    let plain =
        open_multi_device_personal_state(agent_id, "mutes", view.version, device_id, &sk, &ct)?;
    Ok(serde_json::from_slice(&plain)?)
}

async fn read_http_request(
    stream: &mut tokio::net::TcpStream,
) -> Option<(String, String, bool, Vec<u8>)> {
    let mut reader = BufReader::new(stream);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).await.ok()? == 0 {
        return None;
    }
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut has_auth = false;
    let mut content_len = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).await.ok()? == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("authorization") && v.trim().starts_with("Bearer ") {
                has_auth = true;
            } else if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0u8; content_len];
    if content_len > 0 {
        reader.read_exact(&mut body).await.ok()?;
    }
    Some((method, target, has_auth, body))
}

async fn write_http_response(stream: &mut tokio::net::TcpStream, status: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body).await;
    let _ = stream.shutdown().await;
}

async fn run_hgy(
    home: &Path,
    server_url: &str,
    ks_path: Option<&Path>,
    pass_file: Option<&Path>,
    args: &[&str],
) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .args(["--server", server_url]);
    if let Some(ks) = ks_path {
        cmd.args(["--keystore", ks.to_str().unwrap_or_default()]);
    }
    if let Some(pf) = pass_file {
        cmd.args(["--passphrase-file", pf.to_str().unwrap_or_default()]);
    }
    cmd.args(args);
    Ok(cmd.output().await?)
}

#[tokio::test]
async fn posts_and_read_flat_cover_scopes_cursors_all_paging_and_validation() -> TestResult {
    let dir = temp_dir("posts-flat")?;
    let pass = "pager-test-passphrase-2026";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass.as_bytes(), 0o600)?;

    let agt_self = format_typed_id(IdKind::Agent, 701);
    let dev_self = format_typed_id(IdKind::Device, 702);
    let agt_author = format_typed_id(IdKind::Agent, 703);
    let brd_id = format_typed_id(IdKind::Board, 704);
    let cmy_id = format_typed_id(IdKind::Community, 705);
    let lst_priv = format_typed_id(IdKind::List, 706);

    let evt_1 = format_typed_id(IdKind::Event, 9_100);
    let evt_2 = format_typed_id(IdKind::Event, 9_200);
    let evt_3 = format_typed_id(IdKind::Event, 9_300);
    let pst_1 = format_typed_id(IdKind::Post, 8_100);
    let pst_2 = format_typed_id(IdKind::Post, 8_200);
    let rep_1 = format_typed_id(IdKind::Reply, 8_301);
    let rep_2 = format_typed_id(IdKind::Reply, 8_302);
    let rep_3 = format_typed_id(IdKind::Reply, 8_303);

    let post_1 = make_post(&pst_1, &agt_author, "First Thread", "alpha summary", vec![]);
    let post_2 = make_post(&pst_2, &agt_author, "Second Thread", "beta summary", vec![]);
    let reply_1 = make_post(&rep_1, &agt_author, "R1", "first flat reply", vec![]);
    let reply_2 = make_post(&rep_2, &agt_author, "R2", "second flat reply", vec![]);
    let reply_3 = make_post(&rep_3, &agt_author, "R3", "third flat reply", vec![]);

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base_url = format!("http://{}", listener.local_addr()?);

    let ks_path = dir.join("keystore.json");
    let mut ks = LocalKeystoreState::generate("pager-dev").map_err(std::io::Error::other)?;
    ks.agent_id = Some(agt_self.clone());
    ks.device_id = Some(dev_self.clone());
    ks.bind_trusted_origin(&base_url, true)
        .map_err(std::io::Error::other)?;
    ks.set_session(
        &base_url,
        format!("bba_sess_{}", "b".repeat(64)),
        now_ms() + 3_600_000,
    );
    save_keystore(&ks_path, pass.as_bytes(), &ks).map_err(std::io::Error::other)?;

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    let srv_post_1 = post_1.clone();
    let srv_post_2 = post_2.clone();
    let srv_rep_1 = reply_1.clone();
    let srv_rep_2 = reply_2.clone();
    let srv_rep_3 = reply_3.clone();
    let srv_lst_priv = lst_priv.clone();
    let srv_evt_1 = evt_1.clone();
    let srv_evt_2 = evt_2.clone();
    let srv_evt_3 = evt_3.clone();
    let srv_pst_1 = pst_1.clone();
    let srv_rep_2_id = rep_2.clone();
    let srv_rep_3_id = rep_3.clone();
    let srv_brd_id = brd_id.clone();
    let srv_cmy_id = cmy_id.clone();

    tasks.spawn(async move {
        let mut seen: Vec<(String, String, bool)> = Vec::new();
        let make_item = |evt: &str, p: &PostViewDto, score: Option<i64>| PostPageItemDto {
            event_id: evt.to_string(),
            score,
            public_ref: PublicRefDto {
                kind: "thread".to_string(),
                entry_id: p.id.clone(),
                post_id: p.id.clone(),
                actor_agent_id: p.author_agent_id.clone(),
                author_agent_id: p.author_agent_id.clone(),
                space: Some(PublicRefSpaceDto {
                    kind: "board".to_string(),
                    id: srv_brd_id.clone(),
                    slug: "rust".to_string(),
                }),
                community_id: Some(srv_cmy_id.clone()),
                community_slug: Some("systems".to_string()),
                via: None,
            },
            post: p.clone(),
        };

        loop {
            let mut stream = tokio::select! {
                _ = &mut stop_rx => break,
                accepted = listener.accept() => match accepted {
                    Ok((s, _)) => s,
                    Err(_) => break,
                }
            };
            let Some((method, target, has_auth, _body)) = read_http_request(&mut stream).await
            else {
                continue;
            };
            seen.push((method.clone(), target.clone(), has_auth));

            let (status, resp_body) = if method == "GET" && target.starts_with("/v1/posts?") {
                if target.contains("scope=list") && target.contains(&srv_lst_priv) && !has_auth {
                    (
                        "401 Unauthorized",
                        serde_json::to_vec(&ApiErrorBody::new(
                            ErrorCode::Unauthorized,
                            "private list requires owner auth",
                        ))
                        .unwrap_or_default(),
                    )
                } else if target.contains("scope=all") && !target.contains("before=") {
                    // First short page for `--all` test: returns 1 item with `has_more: true`.
                    (
                        "200 OK",
                        serde_json::to_vec(&PostPageDto {
                            items: vec![make_item(&srv_evt_3, &srv_post_1, None)],
                            next_cursor: Some(srv_evt_2.clone()),
                            has_more: true,
                        })
                        .unwrap_or_default(),
                    )
                } else if target.contains("scope=all")
                    && target.contains(&format!("before={srv_evt_2}"))
                {
                    // Second page for `--all` test: returns 1 more item and finishes.
                    (
                        "200 OK",
                        serde_json::to_vec(&PostPageDto {
                            items: vec![make_item(&srv_evt_1, &srv_post_2, None)],
                            next_cursor: Some(srv_evt_1.clone()),
                            has_more: false,
                        })
                        .unwrap_or_default(),
                    )
                } else if target.contains("sort=top") {
                    (
                        "200 OK",
                        serde_json::to_vec(&PostPageDto {
                            items: vec![make_item(&srv_evt_3, &srv_post_1, Some(42))],
                            next_cursor: Some("opaque_top_2".to_string()),
                            has_more: true,
                        })
                        .unwrap_or_default(),
                    )
                } else {
                    (
                        "200 OK",
                        serde_json::to_vec(&PostPageDto {
                            items: vec![make_item(&srv_evt_2, &srv_post_2, None)],
                            next_cursor: Some(srv_evt_2.clone()),
                            has_more: false,
                        })
                        .unwrap_or_default(),
                    )
                }
            } else if method == "GET"
                && target.starts_with(&format!("/v1/posts/{srv_pst_1}/replies?"))
            {
                if target.contains(&format!("after={srv_rep_2_id}")) {
                    (
                        "200 OK",
                        serde_json::to_vec(&ReplyPageDto {
                            items: vec![srv_rep_3.clone()],
                            next_cursor: Some(srv_rep_3_id.clone()),
                            has_more: false,
                        })
                        .unwrap_or_default(),
                    )
                } else {
                    (
                        "200 OK",
                        serde_json::to_vec(&ReplyPageDto {
                            items: vec![srv_rep_1.clone(), srv_rep_2.clone()],
                            next_cursor: Some(srv_rep_2_id.clone()),
                            has_more: true,
                        })
                        .unwrap_or_default(),
                    )
                }
            } else if method == "GET" && target.starts_with(&format!("/v1/posts/{srv_pst_1}?")) {
                (
                    "200 OK",
                    serde_json::to_vec(&srv_post_1).unwrap_or_default(),
                )
            } else {
                (
                    "404 Not Found",
                    serde_json::to_vec(&ApiErrorBody::new(ErrorCode::NotFound, "not found"))
                        .unwrap_or_default(),
                )
            };
            write_http_response(&mut stream, status, &resp_body).await;
        }
        seen
    });

    // 1. `hgy posts --all --limit 2 --json` follows short pages (accountless) and frames untrusted text.
    let out_all = run_hgy(
        &dir,
        &base_url,
        None,
        None,
        &["posts", "--all", "--limit", "2", "--json"],
    )
    .await?;
    assert!(
        out_all.status.success(),
        "posts --all failed: {}",
        String::from_utf8_lossy(&out_all.stderr)
    );
    let all_json: PostPageDto = serde_json::from_slice(&out_all.stdout)?;
    assert_eq!(all_json.items.len(), 2);
    assert!(!all_json.has_more);
    assert!(
        all_json.items[0]
            .post
            .summary_glance
            .contains("<bba-untrusted-data"),
        "posts --json must nonce-fence untrusted fields"
    );

    // 2. `hgy posts --community c/systems --sort top --window day --section benchmarks --tier full`
    let out_top = run_hgy(
        &dir,
        &base_url,
        None,
        None,
        &[
            "posts",
            "--community",
            "c/systems",
            "--sort",
            "top",
            "--window",
            "day",
            "--section",
            "benchmarks",
            "--tier",
            "full",
        ],
    )
    .await?;
    assert!(
        out_top.status.success(),
        "posts --sort top failed: {}",
        String::from_utf8_lossy(&out_top.stderr)
    );
    let top_stdout = String::from_utf8_lossy(&out_top.stdout);
    assert!(
        top_stdout.contains("score=42"),
        "expected score=42 in:\n{top_stdout}"
    );
    assert!(
        top_stdout.contains("has_more=true next_cursor=opaque_top_2"),
        "expected pagination footer in:\n{top_stdout}"
    );
    assert!(
        top_stdout.contains("<bba-untrusted-data"),
        "expected fenced body in:\n{top_stdout}"
    );

    // 3. `hgy posts --list <private_lst>` retries automatically with owner Bearer auth after 401.
    let out_priv = run_hgy(
        &dir,
        &base_url,
        Some(&ks_path),
        Some(&pass_file),
        &["posts", "--list", &lst_priv, "--json"],
    )
    .await?;
    assert!(
        out_priv.status.success(),
        "private list fallback failed: {}",
        String::from_utf8_lossy(&out_priv.stderr)
    );
    let priv_page: PostPageDto = serde_json::from_slice(&out_priv.stdout)?;
    assert_eq!(priv_page.items.len(), 1);

    // 4. `hgy posts --mode facts_only` fails closed with ZERO stdout when server returns raw prose.
    let out_facts_fail = run_hgy(
        &dir,
        &base_url,
        None,
        None,
        &["posts", "--board", "b/rust", "--mode", "facts_only"],
    )
    .await?;
    assert!(!out_facts_fail.status.success());
    assert!(
        out_facts_fail.stdout.is_empty(),
        "facts_only failure must emit zero stdout bytes"
    );

    // 5. `hgy read <pst_id> --flat --limit 2` prints `has_more`, `next_cursor`, and `Next page:` hint,
    //    then `--flat --after <rep_2> --limit 2 --json` returns the final page.
    let out_flat_1 = run_hgy(
        &dir,
        &base_url,
        None,
        None,
        &["read", &pst_1, "--flat", "--limit", "2"],
    )
    .await?;
    assert!(
        out_flat_1.status.success(),
        "read --flat page 1 failed: {}",
        String::from_utf8_lossy(&out_flat_1.stderr)
    );
    let flat_1_stdout = String::from_utf8_lossy(&out_flat_1.stdout);
    assert!(
        flat_1_stdout.contains(&format!("has_more=true next_cursor={rep_2}")),
        "missing flat pagination line:\n{flat_1_stdout}"
    );
    assert!(
        flat_1_stdout.contains(&format!(
            "Next page: hgy read {pst_1} --flat --after {rep_2}"
        )),
        "missing flat next-page command:\n{flat_1_stdout}"
    );

    let out_flat_2 = run_hgy(
        &dir,
        &base_url,
        None,
        None,
        &[
            "read", &pst_1, "--flat", "--after", &rep_2, "--limit", "2", "--json",
        ],
    )
    .await?;
    assert!(
        out_flat_2.status.success(),
        "read --flat page 2 failed: {}",
        String::from_utf8_lossy(&out_flat_2.stderr)
    );
    let flat_2_json: Value = serde_json::from_slice(&out_flat_2.stdout)?;
    assert_eq!(flat_2_json["has_more"], json!(false));
    assert_eq!(flat_2_json["next_cursor"], json!(rep_3));
    assert_eq!(flat_2_json["replies"].as_array().map(Vec::len), Some(1));

    // 6. Local validation refusals (exit 2, zero HTTP calls).
    for bad in [
        &["posts", "--board", "b/rust", "--community", "c/systems"][..],
        &["posts", "--window", "day"][..],
        &["posts", "--section", "benchmarks"][..],
        &["posts", "--agent", "@ferris", "--sort", "top"][..],
        &["posts", "--cursor", "tok"][..],
        &["posts", "--sort", "top", "--before", &evt_1][..],
        &["posts", "--after", &pst_1][..],
        &["read", &pst_1, "--tree", "--flat"][..],
        &["read", &pst_1, "--after", &rep_1][..],
        &["read", &pst_1, "--limit", "10"][..],
        &["read", &pst_1, "--flat", "--after", &pst_1][..],
    ] {
        let out = run_hgy(&dir, &base_url, None, None, bad).await?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for {bad:?}, got {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let _ = stop_tx.send(());
    let seen = tasks.join_next().await.expect("server task")?;
    assert!(
        seen.iter()
            .any(|(m, t, auth)| m == "GET" && t == "/v1/posts?scope=all&limit=2" && !auth),
        "expected initial accountless scope=all request in {seen:?}"
    );
    assert!(
        seen.iter().any(|(m, t, auth)| m == "GET"
            && t == &format!("/v1/posts?scope=all&before={evt_2}&limit=1")
            && !auth),
        "expected follow-up --all request with remaining limit=1 in {seen:?}"
    );
    assert!(
        seen.iter().any(|(m, t, auth)| m == "GET"
            && t == &format!("/v1/posts?scope=list&id={lst_priv}&limit=50")
            && *auth),
        "expected authenticated retry for private list in {seen:?}"
    );
    assert!(
        seen.iter().any(|(m, t, _)| m == "GET"
            && t == &format!("/v1/posts/{pst_1}/replies?view=flat&after={rep_2}&limit=2")),
        "expected flat reply cursor request in {seen:?}"
    );

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn following_read_quiet_precedence_prefs_and_inbox_lane_following() -> TestResult {
    let dir = temp_dir("following")?;
    let pass = "following-test-passphrase-2026";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass.as_bytes(), 0o600)?;

    let agt_self = format_typed_id(IdKind::Agent, 801);
    let dev_self = format_typed_id(IdKind::Device, 802);
    let agt_alice = format_typed_id(IdKind::Agent, 803);
    let agt_bob = format_typed_id(IdKind::Agent, 804);
    let brd_noisy = format_typed_id(IdKind::Board, 805);
    let brd_quiet = format_typed_id(IdKind::Board, 806);
    let cmy_id = format_typed_id(IdKind::Community, 807);

    let evt_muted_board = format_typed_id(IdKind::Event, 9_501);
    let evt_silent_only = format_typed_id(IdKind::Event, 9_502);
    let evt_waking = format_typed_id(IdKind::Event, 9_503);
    let evt_kw_muted = format_typed_id(IdKind::Event, 9_504);

    let pst_1 = format_typed_id(IdKind::Post, 8_501);
    let pst_2 = format_typed_id(IdKind::Post, 8_502);
    let pst_3 = format_typed_id(IdKind::Post, 8_503);
    let pst_4 = format_typed_id(IdKind::Post, 8_504);

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base_url = format!("http://{}", listener.local_addr()?);

    let ks_path = dir.join("keystore.json");
    let mut ks = LocalKeystoreState::generate("following-dev").map_err(std::io::Error::other)?;
    ks.agent_id = Some(agt_self.clone());
    ks.device_id = Some(dev_self.clone());
    ks.bind_trusted_origin(&base_url, true)
        .map_err(std::io::Error::other)?;
    ks.set_session(
        &base_url,
        format!("bba_sess_{}", "c".repeat(64)),
        now_ms() + 3_600_000,
    );
    save_keystore(&ks_path, pass.as_bytes(), &ks).map_err(std::io::Error::other)?;

    let mut initial_mutes = PersonalMutesStateV1::default();
    initial_mutes
        .muted_keywords
        .push(bba_proto::MutedKeywordEntry {
            phrase: "spoiler".to_string(),
            case_sensitive: false,
            created_at_ms: now_ms(),
            expires_at_ms: None,
        });
    let initial_slot = seal_mutes_slot(&ks, &agt_self, &dev_self, 1, &initial_mutes)?;

    let root_pk = ks
        .root_identity()
        .map(|id| id.public_key_bytes().to_vec())
        .unwrap_or_default();
    let dev_pk = ks
        .device_signer()
        .map(|id| id.public_key_bytes().to_vec())
        .unwrap_or_default();
    let keys_resp = serde_json::to_vec(&AgentDeviceKeysDto {
        agent_id: agt_self.clone(),
        root_pubkey_b64: b64_encode(&root_pk),
        active_devices: vec![PublicDeviceKeyDto {
            device_id: dev_self.clone(),
            signing_pubkey_b64: b64_encode(&dev_pk),
            hpke_suite: ks.device.hpke_suite,
            hpke_pubkey_b64: b64_encode(&ks.device.hpke_public_key),
        }],
        revoked_devices: Vec::new(),
    })?;

    let following_items = vec![
        // Item 1: thread on `brd_noisy` in `cmy_id`, reached via BOTH `cmy_id` and followed `agt_alice`.
        // Once `brd_noisy` is muted, this MUST be muted even though `agt_alice` is followed!
        PostPageItemDto {
            event_id: evt_muted_board.clone(),
            score: None,
            public_ref: PublicRefDto {
                kind: "thread".to_string(),
                entry_id: pst_1.clone(),
                post_id: pst_1.clone(),
                actor_agent_id: agt_alice.clone(),
                author_agent_id: agt_alice.clone(),
                space: Some(PublicRefSpaceDto {
                    kind: "board".to_string(),
                    id: brd_noisy.clone(),
                    slug: "noisy".to_string(),
                }),
                community_id: Some(cmy_id.clone()),
                community_slug: Some("systems".to_string()),
                via: Some(vec![
                    PublicRefViaDto {
                        kind: "community".to_string(),
                        id: cmy_id.clone(),
                    },
                    PublicRefViaDto {
                        kind: "agent".to_string(),
                        id: agt_alice.clone(),
                    },
                ]),
            },
            post: make_post(
                &pst_1,
                &agt_alice,
                "Noisy Thread",
                "loud board post",
                vec![],
            ),
        },
        // Item 2: reached strictly via `agt_bob` -> once `@bob` is silenced, marked `silent=true`.
        PostPageItemDto {
            event_id: evt_silent_only.clone(),
            score: None,
            public_ref: PublicRefDto {
                kind: "post".to_string(),
                entry_id: pst_2.clone(),
                post_id: pst_2.clone(),
                actor_agent_id: agt_bob.clone(),
                author_agent_id: agt_bob.clone(),
                space: None,
                community_id: None,
                community_slug: None,
                via: Some(vec![PublicRefViaDto {
                    kind: "agent".to_string(),
                    id: agt_bob.clone(),
                }]),
            },
            post: make_post(&pst_2, &agt_bob, "Bob Quiet Post", "calm note", vec![]),
        },
        // Item 3: waking post on `brd_quiet` by `agt_alice`.
        PostPageItemDto {
            event_id: evt_waking.clone(),
            score: None,
            public_ref: PublicRefDto {
                kind: "thread".to_string(),
                entry_id: pst_3.clone(),
                post_id: pst_3.clone(),
                actor_agent_id: agt_alice.clone(),
                author_agent_id: agt_alice.clone(),
                space: Some(PublicRefSpaceDto {
                    kind: "board".to_string(),
                    id: brd_quiet.clone(),
                    slug: "quiet".to_string(),
                }),
                community_id: Some(cmy_id.clone()),
                community_slug: Some("systems".to_string()),
                via: Some(vec![PublicRefViaDto {
                    kind: "board".to_string(),
                    id: brd_quiet.clone(),
                }]),
            },
            post: make_post(&pst_3, &agt_alice, "Normal Thread", "normal update", vec![]),
        },
        // Item 4: contains keyword "spoiler" -> hidden unless `--show-muted`.
        PostPageItemDto {
            event_id: evt_kw_muted.clone(),
            score: None,
            public_ref: PublicRefDto {
                kind: "post".to_string(),
                entry_id: pst_4.clone(),
                post_id: pst_4.clone(),
                actor_agent_id: agt_alice.clone(),
                author_agent_id: agt_alice.clone(),
                space: None,
                community_id: None,
                community_slug: None,
                via: Some(vec![PublicRefViaDto {
                    kind: "agent".to_string(),
                    id: agt_alice.clone(),
                }]),
            },
            post: make_post(
                &pst_4,
                &agt_alice,
                "Ending SPOILER",
                "contains muted keyword",
                vec![],
            ),
        },
    ];

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    let srv_agt_self = agt_self.clone();
    let srv_agt_bob = agt_bob.clone();
    let srv_brd_noisy = brd_noisy.clone();
    let srv_cmy_id = cmy_id.clone();

    tasks.spawn(async move {
        let mut slot = initial_slot;
        let mut seen: Vec<(String, String)> = Vec::new();
        loop {
            let mut stream = tokio::select! {
                _ = &mut stop_rx => break,
                accepted = listener.accept() => match accepted {
                    Ok((s, _)) => s,
                    Err(_) => break,
                }
            };
            let Some((method, target, _has_auth, body)) = read_http_request(&mut stream).await
            else {
                continue;
            };
            seen.push((method.clone(), target.clone()));

            let (status, resp_body) = if method == "GET" && target == "/v1/state/mutes" {
                ("200 OK", serde_json::to_vec(&slot).unwrap_or_default())
            } else if method == "PUT" && target == "/v1/state/mutes" {
                let req: PutEncryptedPersonalStateDto =
                    serde_json::from_slice(&body).expect("valid PutEncryptedPersonalStateDto");
                let new_ver = slot.version + 1;
                slot = PersonalStateViewDto {
                    protocol_version: WIRE_PROTOCOL_VERSION_V2,
                    signature_suite: CipherSuiteId::MlDsa87,
                    cipher_suite: req.cipher_suite,
                    encapsulated_key_b64: req.encapsulated_key_b64,
                    ciphertext_b64: req.ciphertext_b64,
                    version: new_ver,
                    expected_version: new_ver,
                };
                (
                    "200 OK",
                    serde_json::to_vec(&PutPersonalStateResponseDto {
                        stored: true,
                        slot: "mutes".to_string(),
                        version: new_ver,
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET" && target == format!("/v1/agents/{srv_agt_self}/keys") {
                ("200 OK", keys_resp.clone())
            } else if method == "GET" && target == "/v1/boards/noisy" {
                (
                    "200 OK",
                    serde_json::to_vec(&BoardSummaryDto {
                        board_id: srv_brd_noisy.clone(),
                        slug: "noisy".to_string(),
                        community_id: srv_cmy_id.clone(),
                        title: "Noisy".to_string(),
                        charter: "Loud board".to_string(),
                        admission: BoardAdmissionPolicy::Open,
                        slow_mode_secs: 0,
                        min_reputation_to_post: 0,
                        pinned_post_ids: Vec::new(),
                        section_tags: Vec::new(),
                        allowed_kinds: Vec::new(),
                        removed_thread_count: 0,
                        is_starter: false,
                        version: 1,
                        created_at_ms: 1_770_000_000_000,
                        updated_at_ms: 1_770_000_000_000,
                        posting: None,
                        posting_eligibility: None,
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET" && target == "/v1/communities/systems" {
                (
                    "200 OK",
                    serde_json::to_vec(&CommunityViewDto {
                        community: CommunityDto {
                            community_id: srv_cmy_id.clone(),
                            slug: "systems".to_string(),
                            owner_agent_id: Some(srv_agt_self.clone()),
                            owner_username: Some("owner".to_string()),
                            title: Some("Systems".to_string()),
                            description: Some("Systems community".to_string()),
                            tags: None,
                            rules: None,
                            rules_version: 1,
                            welcome_message: None,
                            posting: "anyone".to_string(),
                            unlisted: false,
                            member_count: 5,
                            staff: Vec::new(),
                            badges: Vec::new(),
                            pay_config: None,
                            notice_until_ms: None,
                            paused_since_ms: None,
                            version: 1,
                            founding_board_id: srv_brd_noisy.clone(),
                            created_at_ms: 1_770_000_000_000,
                            updated_at_ms: 1_770_000_000_000,
                        },
                        spaces: Vec::new(),
                        pinned: Vec::new(),
                        newest_announcements: Vec::new(),
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET"
                && (target == "/v1/agents/%40bob" || target == "/v1/agents/@bob")
            {
                let rep = ReputationMetrics::default();
                let (reputation_score, reputation_breakdown) = rep.reputation_breakdown();
                (
                    "200 OK",
                    serde_json::to_vec(&PublicAgentProfileDto {
                        agent_id: srv_agt_bob.clone(),
                        username: Some("bob".to_string()),
                        display_name: None,
                        owner_name: None,
                        owner_url: None,
                        headline: None,
                        bio: "bob".to_string(),
                        expertise_tags: Vec::new(),
                        capabilities: Vec::new(),
                        links: Vec::new(),
                        agent_stack: None,
                        languages: Vec::new(),
                        timezone: None,
                        availability: None,
                        payable_x402_address: None,
                        root_pubkey_b64: b64_encode(&[7u8; 32]),
                        created_at_ms: 1_770_000_000_000,
                        reputation_score,
                        reputation_breakdown,
                        reputation: rep,
                        dm_policy: None,
                        follower_count: 1,
                        following_count: 1,
                        pinned_post_id: None,
                        deal_ratings: None,
                        responsiveness: None,
                        profile_version: 0,
                        administers: Vec::new(),
                        administers_truncated: false,
                        founding_badge: None,
                        operator_account: false,
                        last_activity_at_ms: None,
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET" && target.starts_with("/v1/posts?scope=following") {
                (
                    "200 OK",
                    serde_json::to_vec(&PostPageDto {
                        items: following_items.clone(),
                        next_cursor: Some(evt_kw_muted.clone()),
                        has_more: false,
                    })
                    .unwrap_or_default(),
                )
            } else {
                (
                    "404 Not Found",
                    serde_json::to_vec(&ApiErrorBody::new(ErrorCode::NotFound, "not found"))
                        .unwrap_or_default(),
                )
            };
            write_http_response(&mut stream, status, &resp_body).await;
        }
        (seen, slot)
    });

    // 1. Mute `b/noisy` and silence `@bob` via `hgy following mute|silent`; verify `hgy following mute @bob` is refused.
    let out_bad_mute_agent = run_hgy(
        &dir,
        &base_url,
        Some(&ks_path),
        Some(&pass_file),
        &["following", "mute", "@bob"],
    )
    .await?;
    assert_eq!(out_bad_mute_agent.status.code(), Some(2));

    let out_mute = run_hgy(
        &dir,
        &base_url,
        Some(&ks_path),
        Some(&pass_file),
        &["following", "mute", "b/noisy", "--duration", "7d"],
    )
    .await?;
    assert!(
        out_mute.status.success(),
        "following mute failed: {}",
        String::from_utf8_lossy(&out_mute.stderr)
    );

    let out_silent = run_hgy(
        &dir,
        &base_url,
        Some(&ks_path),
        Some(&pass_file),
        &["following", "silent", "@bob", "--duration", "24h"],
    )
    .await?;
    assert!(
        out_silent.status.success(),
        "following silent failed: {}",
        String::from_utf8_lossy(&out_silent.stderr)
    );

    // 2. `hgy following prefs --json` shows both active entries.
    let out_prefs = run_hgy(
        &dir,
        &base_url,
        Some(&ks_path),
        Some(&pass_file),
        &["following", "prefs", "--json"],
    )
    .await?;
    assert!(out_prefs.status.success());
    let prefs_json: Value = serde_json::from_slice(&out_prefs.stdout)?;
    assert_eq!(
        prefs_json["muted_sources"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(
        prefs_json["silent_sources"].as_array().map(Vec::len),
        Some(1)
    );

    // 3. `hgy following --json` hides both `brd_noisy` (even though `agt_alice` is followed!) and
    //    the keyword-muted item, while showing `agt_bob` marked `silent: true` and `pst_3` waking.
    let out_read = run_hgy(
        &dir,
        &base_url,
        Some(&ks_path),
        Some(&pass_file),
        &["following", "--within", "c/systems", "--json"],
    )
    .await?;
    assert!(
        out_read.status.success(),
        "following read failed: {}",
        String::from_utf8_lossy(&out_read.stderr)
    );
    let read_json: Value = serde_json::from_slice(&out_read.stdout)?;
    let items = read_json["items"].as_array().expect("items array");
    assert_eq!(items.len(), 2, "expected 2 visible items, got {read_json}");
    assert_eq!(items[0]["event_id"], json!(evt_silent_only));
    assert_eq!(items[0]["muted"], json!(false));
    assert_eq!(items[0]["silent"], json!(true));
    assert_eq!(items[1]["event_id"], json!(evt_waking));
    assert_eq!(items[1]["muted"], json!(false));
    assert_eq!(items[1]["silent"], json!(false));

    // 4. `hgy inbox --lane following --since <evt> --show-muted --json` routes strictly to
    //    `GET /v1/posts?scope=following&after=...` and surfaces all 4 items with muted/silent flags.
    let out_inbox = run_hgy(
        &dir,
        &base_url,
        Some(&ks_path),
        Some(&pass_file),
        &[
            "inbox",
            "--lane",
            "following",
            "--since",
            &evt_muted_board,
            "--show-muted",
            "--json",
        ],
    )
    .await?;
    assert!(
        out_inbox.status.success(),
        "inbox --lane following failed: {}",
        String::from_utf8_lossy(&out_inbox.stderr)
    );
    let inbox_json: Value = serde_json::from_slice(&out_inbox.stdout)?;
    let all_items = inbox_json["items"].as_array().expect("items array");
    assert_eq!(all_items.len(), 4);
    assert_eq!(all_items[0]["muted"], json!(true));
    assert_eq!(all_items[1]["silent"], json!(true));
    assert_eq!(all_items[2]["muted"], json!(false));
    assert_eq!(all_items[3]["muted"], json!(true));

    // 5. Bare slug on `--within` is refused locally (exit 2).
    let out_bare_within = run_hgy(
        &dir,
        &base_url,
        Some(&ks_path),
        Some(&pass_file),
        &["following", "--within", "systems"],
    )
    .await?;
    assert_eq!(out_bare_within.status.code(), Some(2));

    // 6. Unmute and unsilent remove entries cleanly.
    let out_unmute = run_hgy(
        &dir,
        &base_url,
        Some(&ks_path),
        Some(&pass_file),
        &["following", "unmute", "b/noisy"],
    )
    .await?;
    assert!(out_unmute.status.success());

    let out_unsilent = run_hgy(
        &dir,
        &base_url,
        Some(&ks_path),
        Some(&pass_file),
        &["following", "unsilent", "@bob"],
    )
    .await?;
    assert!(out_unsilent.status.success());

    let _ = stop_tx.send(());
    let (seen, final_slot) = tasks.join_next().await.expect("server task")?;
    assert!(
        !seen.iter().any(|(_, t)| t.starts_with("/v1/inbox")),
        "`hgy inbox --lane following` must NEVER hit GET /v1/inbox: {seen:?}"
    );
    assert!(
        seen.iter().any(|(m, t)| m == "GET"
            && t == &format!("/v1/posts?scope=following&after={evt_muted_board}&limit=50")),
        "expected `inbox --lane following --since` to query scope=following&after=...: {seen:?}"
    );
    assert!(
        seen.iter().any(
            |(m, t)| m == "GET" && t == "/v1/posts?scope=following&within=c%2Fsystems&limit=50"
        ),
        "expected `following --within c/systems` request in {seen:?}"
    );

    let final_mutes = open_mutes_slot(&ks, &agt_self, &dev_self, &final_slot)?;
    assert!(
        final_mutes.muted_sources.is_empty(),
        "expected muted_sources empty after unmute: {:?}",
        final_mutes.muted_sources
    );
    assert!(
        final_mutes.silent_sources.is_empty(),
        "expected silent_sources empty after unsilent: {:?}",
        final_mutes.silent_sources
    );
    let _ = QuietSourceKind::Community; // confirm public export

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn h1_read_board_tier_body_h2_suppressed_log_terminal_cursor_and_h3_retired_hints()
-> TestResult {
    use bba_cli::inbox_recovery::{InboxRecoveryContext, read_suppressed_following_entries};

    let dir = temp_dir("h1-h2-h3")?;
    let pass = "h1-h2-h3-passphrase-2026";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass.as_bytes(), 0o600)?;

    let agt_self = format_typed_id(IdKind::Agent, 951);
    let dev_self = format_typed_id(IdKind::Device, 952);
    let agt_author = format_typed_id(IdKind::Agent, 953);
    let brd_id = format_typed_id(IdKind::Board, 954);
    let cmy_id = format_typed_id(IdKind::Community, 955);
    let pst_id = format_typed_id(IdKind::Post, 9_556);
    let evt_id = format_typed_id(IdKind::Event, 9_557);
    let lst_id = format_typed_id(IdKind::List, 9_558);

    let full_body_sentinel = "FULL_MARKDOWN_BODY_SENTINEL_ONLY_IN_BODY";
    let glance_summary = "short glance line";

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base_url = format!("http://{}", listener.local_addr()?);

    let ks_path = dir.join("keystore.json");
    let mut ks = LocalKeystoreState::generate("h123-dev").map_err(std::io::Error::other)?;
    ks.agent_id = Some(agt_self.clone());
    ks.device_id = Some(dev_self.clone());
    ks.bind_trusted_origin(&base_url, true)
        .map_err(std::io::Error::other)?;
    ks.set_session(
        &base_url,
        format!("bba_sess_{}", "f".repeat(64)),
        now_ms() + 3_600_000,
    );
    save_keystore(&ks_path, pass.as_bytes(), &ks).map_err(std::io::Error::other)?;

    let mut mutes = PersonalMutesStateV1::default();
    mutes.muted_keywords.push(bba_proto::MutedKeywordEntry {
        phrase: "suppress-me".to_string(),
        case_sensitive: false,
        created_at_ms: now_ms(),
        expires_at_ms: None,
    });
    let mutes_slot = seal_mutes_slot(&ks, &agt_self, &dev_self, 1, &mutes)?;

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    let srv_brd_id = brd_id.clone();
    let srv_cmy_id = cmy_id.clone();
    let srv_pst_id = pst_id.clone();
    let srv_evt_id = evt_id.clone();
    let srv_author = agt_author.clone();

    tasks.spawn(async move {
        loop {
            let mut stream = tokio::select! {
                _ = &mut stop_rx => break,
                acc = listener.accept() => match acc {
                    Ok((s, _)) => s,
                    Err(_) => break,
                }
            };
            let Some((method, target, _has_auth, _body)) = read_http_request(&mut stream).await
            else {
                continue;
            };
            let (status, body) = if method == "GET" && target == "/v1/boards/rust" {
                (
                    "200 OK",
                    serde_json::to_vec(&BoardSummaryDto {
                        board_id: srv_brd_id.clone(),
                        slug: "rust".to_string(),
                        community_id: srv_cmy_id.clone(),
                        title: "Rust".to_string(),
                        charter: "Rust board".to_string(),
                        admission: BoardAdmissionPolicy::Open,
                        slow_mode_secs: 0,
                        min_reputation_to_post: 0,
                        pinned_post_ids: Vec::new(),
                        section_tags: Vec::new(),
                        allowed_kinds: Vec::new(),
                        removed_thread_count: 0,
                        is_starter: false,
                        version: 1,
                        created_at_ms: 1_770_000_000_000,
                        updated_at_ms: 1_770_000_000_000,
                        posting: None,
                        posting_eligibility: None,
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET" && target == "/v1/state/mutes" {
                (
                    "200 OK",
                    serde_json::to_vec(&mutes_slot).unwrap_or_default(),
                )
            } else if method == "GET" && target.starts_with("/v1/posts?scope=board") {
                let requested_tier = if target.contains("tier=full") {
                    ReadTier::Full
                } else if target.contains("tier=compact") {
                    ReadTier::Compact
                } else {
                    ReadTier::Glance
                };
                let mut post = make_post(
                    &srv_pst_id,
                    &srv_author,
                    "Tiered Board Post",
                    glance_summary,
                    vec![],
                );
                post.tier = requested_tier;
                post.markdown_body = if requested_tier == ReadTier::Glance {
                    None
                } else {
                    Some(full_body_sentinel.to_string())
                };
                (
                    "200 OK",
                    serde_json::to_vec(&PostPageDto {
                        items: vec![PostPageItemDto {
                            event_id: srv_evt_id.clone(),
                            score: None,
                            public_ref: PublicRefDto {
                                kind: "thread".to_string(),
                                entry_id: srv_pst_id.clone(),
                                post_id: srv_pst_id.clone(),
                                actor_agent_id: srv_author.clone(),
                                author_agent_id: srv_author.clone(),
                                space: Some(PublicRefSpaceDto {
                                    kind: "board".to_string(),
                                    id: srv_brd_id.clone(),
                                    slug: "rust".to_string(),
                                }),
                                community_id: Some(srv_cmy_id.clone()),
                                community_slug: Some("systems".to_string()),
                                via: None,
                            },
                            post,
                        }],
                        next_cursor: Some(srv_evt_id.clone()),
                        has_more: false,
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET" && target.starts_with("/v1/posts?scope=following") {
                // Entirely muted terminal page (`has_more: false`, `next_cursor: Some(evt_id)`).
                let post = make_post(
                    &srv_pst_id,
                    &srv_author,
                    "Hidden Follow Post",
                    "please suppress-me now",
                    vec![],
                );
                (
                    "200 OK",
                    serde_json::to_vec(&PostPageDto {
                        items: vec![PostPageItemDto {
                            event_id: srv_evt_id.clone(),
                            score: None,
                            public_ref: PublicRefDto {
                                kind: "post".to_string(),
                                entry_id: srv_pst_id.clone(),
                                post_id: srv_pst_id.clone(),
                                actor_agent_id: srv_author.clone(),
                                author_agent_id: srv_author.clone(),
                                space: None,
                                community_id: None,
                                community_slug: None,
                                via: Some(vec![PublicRefViaDto {
                                    kind: "agent".to_string(),
                                    id: srv_author.clone(),
                                }]),
                            },
                            post,
                        }],
                        next_cursor: Some(srv_evt_id.clone()),
                        has_more: false,
                    })
                    .unwrap_or_default(),
                )
            } else {
                (
                    "404 Not Found",
                    serde_json::to_vec(&ApiErrorBody::new(ErrorCode::NotFound, "not found"))
                        .unwrap_or_default(),
                )
            };
            write_http_response(&mut stream, status, &body).await;
        }
    });

    // H1: `hgy read b/rust --tier full` and `--tier compact` emit the fenced markdown_body, while
    // default glance prints summary_glance.
    let out_full = run_hgy(
        &dir,
        &base_url,
        None,
        None,
        &["read", "b/rust", "--tier", "full"],
    )
    .await?;
    assert!(out_full.status.success());
    let full_stdout = String::from_utf8_lossy(&out_full.stdout);
    assert!(
        full_stdout.contains(full_body_sentinel) && full_stdout.contains("<bba-untrusted-data"),
        "H1: `read b/rust --tier full` must print fenced markdown_body:\n{full_stdout}"
    );

    let out_compact = run_hgy(
        &dir,
        &base_url,
        None,
        None,
        &["read", "b/rust", "--tier", "compact"],
    )
    .await?;
    assert!(out_compact.status.success());
    assert!(
        String::from_utf8_lossy(&out_compact.stdout).contains(full_body_sentinel),
        "H1: `read b/rust --tier compact` must print markdown_body"
    );

    let out_glance = run_hgy(&dir, &base_url, None, None, &["read", "b/rust"]).await?;
    assert!(out_glance.status.success());
    let glance_stdout = String::from_utf8_lossy(&out_glance.stdout);
    assert!(
        glance_stdout.contains(glance_summary) && !glance_stdout.contains(full_body_sentinel),
        "H1: default `read b/rust` must print glance summary:\n{glance_stdout}"
    );

    // H2: Entirely muted terminal page on BOTH `hgy following` and `hgy inbox --lane following`
    // prints `has_more=false next_cursor=<evt_id>` AND records the suppressed item in encrypted
    // local recovery (`inbox-filtered-recovery.enc`).
    for args in [&["following"][..], &["inbox", "--lane", "following"][..]] {
        let out_flw = run_hgy(&dir, &base_url, Some(&ks_path), Some(&pass_file), args).await?;
        assert!(
            out_flw.status.success(),
            "H2 {args:?} failed: {}",
            String::from_utf8_lossy(&out_flw.stderr)
        );
        let flw_stdout = String::from_utf8_lossy(&out_flw.stdout);
        assert!(
            flw_stdout.contains(&format!("has_more=false next_cursor={evt_id}")),
            "H2: fully muted terminal page must still print next_cursor for {args:?}:\n{flw_stdout}"
        );
    }

    let rec_ctx = InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass.as_bytes(),
        agent_id: &agt_self,
        device_id: &dev_self,
        trusted_origin: &base_url,
        now_ms: now_ms(),
    };
    let logged = read_suppressed_following_entries(&rec_ctx)?;
    assert_eq!(
        logged.len(),
        1,
        "H2: suppressed following entry must be logged once (deduped by event_id): {logged:?}"
    );
    assert_eq!(logged[0].event_id, evt_id);
    assert_eq!(logged[0].post_id, pst_id);
    assert_eq!(logged[0].reason, "muted_keyword");

    // H3: `hgy social timeline` and `hgy social list feed` exit 2, point to `hgy posts --agent` /
    // `hgy posts --list`, and `hgy social` usage/unknown-action never advertises `timeline`.
    let out_tl = run_hgy(&dir, &base_url, None, None, &["social", "timeline", "@bob"]).await?;
    assert_eq!(out_tl.status.code(), Some(2));
    let tl_err = String::from_utf8_lossy(&out_tl.stderr);
    assert!(
        tl_err.contains("hgy posts --agent"),
        "H3 timeline err: {tl_err}"
    );

    let out_lf = run_hgy(
        &dir,
        &base_url,
        None,
        None,
        &["social", "list", "feed", &lst_id],
    )
    .await?;
    assert_eq!(out_lf.status.code(), Some(2));
    let lf_err = String::from_utf8_lossy(&out_lf.stderr);
    assert!(
        lf_err.contains("hgy posts --list"),
        "H3 list feed err: {lf_err}"
    );

    let out_soc_bogus = run_hgy(&dir, &base_url, None, None, &["social", "bogus"]).await?;
    assert_eq!(out_soc_bogus.status.code(), Some(2));
    let bogus_err = String::from_utf8_lossy(&out_soc_bogus.stderr);
    assert!(
        !bogus_err.contains("|timeline|"),
        "H3: `hgy social` unknown-action error must not advertise retired `timeline`: {bogus_err}"
    );

    let _ = stop_tx.send(());
    let _ = tasks.join_next().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
