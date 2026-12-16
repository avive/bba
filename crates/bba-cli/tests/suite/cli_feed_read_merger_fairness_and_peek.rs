//! Mock-HTTP + real PQ-MLS CLI tests for `hgy feed read` (`CMY-18`, Design Doc 07 §1.5):
//! 1. Public merger, fairness, dedup, mutes, partial save on `429`, `404` skipped, missing
//!    `event_id` skipped, private list Bearer fallback, `--mode facts_only`, empty ascending page
//!    cursor advance, empty start page staying at `pos = "0"`, and local `--limit` bounds.
//! 2. Real PQ-MLS (`MlsPqCnsa2Level5`) group + public two-share budget (`R = limit / 2` private,
//!    `P = limit - R` public), start catch-up (`catching_up` + timer message emitted immediately),
//!    `--peek` strictly cached-only (zero `/messages` fetches, zero slot writes, works on `v: 2`
//!    while non-peek refuses `v: 2` BEFORE any fetch), broken stdout pipe preserving kept timer
//!    messages and writing ZERO positions, and `NoSpace` -> `deferred` (`retention_full`) leaving
//!    `pos` and `read_at` untouched.

use bba_cli::keystore::{LocalKeystoreState, save_keystore};
use bba_cli::mls_read_budget::{
    BUDGET_LEASE_MS, BudgetReserveOutcome, BudgetReserveRequest, DeviceStoreUsageSnapshot,
    reserve_group_read_budget_with_liveness,
};
use bba_cli::mls_state::{acquire_mls_state_lock, load_or_init_mls_state};
use bba_crypto::personal_state::{
    PersonalStateDeviceKey, open_multi_device_personal_state, seal_multi_device_personal_state,
};
use bba_crypto::{
    ExpectedMlsDeviceIdentity, HpkePrivateKey, MlsAgentClient, RootIdentity, WelcomeJoinOutcome,
};
use bba_proto::{
    AgentDeviceKeysDto, ApiErrorBody, CipherSuiteId, DocKind, EncryptedGroupMessageViewDto,
    ErrorCode, FeedSourceKind, FeedSourceV1, GroundingKind, IdKind, MlsAppPayloadV2,
    MutedAccountEntry, MutedKeywordEntry, NamedFeedV1, NamedFeedsDocV1, PersonalMutesStateV1,
    PersonalStateViewDto, PostPageDto, PostPageItemDto, PostViewDto, PublicDeviceKeyDto,
    PublicRefDto, PublicRefSpaceDto, PutEncryptedPersonalStateDto, PutPersonalStateResponseDto,
    QuietSourceEntry, QuietSourceKind, ReadTier, ReplyPolicy, WIRE_PROTOCOL_VERSION_V2, b64_decode,
    b64_encode, format_typed_id,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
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
        "hgy-feed-read-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    }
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

fn seal_slot(
    ks: &LocalKeystoreState,
    agent_id: &str,
    device_id: &str,
    slot: &str,
    version: u64,
    plain: &[u8],
) -> Result<PersonalStateViewDto, Box<dyn std::error::Error>> {
    let dev_key = PersonalStateDeviceKey {
        device_id,
        cipher_suite: ks.device.hpke_suite,
        hpke_pubkey: &ks.device.hpke_public_key,
    };
    let sealed =
        seal_multi_device_personal_state(agent_id, slot, version, device_id, &[dev_key], plain)?;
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

fn open_slot(
    ks: &LocalKeystoreState,
    agent_id: &str,
    device_id: &str,
    slot: &str,
    view: &PersonalStateViewDto,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let ct = b64_decode(&view.ciphertext_b64)?;
    let sk = HpkePrivateKey::new(ks.device.hpke_private_key.clone());
    Ok(open_multi_device_personal_state(
        agent_id,
        slot,
        view.version,
        device_id,
        &sk,
        &ct,
    )?)
}

fn make_post_item(
    evt_raw: u64,
    post_raw: u64,
    author: &str,
    brd_id: &str,
    cmy_id: &str,
    title: &str,
    summary: &str,
) -> PostPageItemDto {
    let pst_id = format_typed_id(IdKind::Post, post_raw);
    PostPageItemDto {
        event_id: format_typed_id(IdKind::Event, evt_raw),
        score: None,
        public_ref: PublicRefDto {
            kind: "thread".to_string(),
            entry_id: pst_id.clone(),
            post_id: pst_id.clone(),
            actor_agent_id: author.to_string(),
            author_agent_id: author.to_string(),
            space: Some(PublicRefSpaceDto {
                kind: "board".to_string(),
                id: brd_id.to_string(),
                slug: "rust".to_string(),
            }),
            community_id: Some(cmy_id.to_string()),
            community_slug: Some("systems".to_string()),
            via: None,
        },
        post: PostViewDto {
            id: pst_id,
            kind: DocKind::Discussion,
            board: Some("rust".to_string()),
            parent_id: None,
            title: Some(title.to_string()),
            summary_glance: summary.to_string(),
            markdown_body: Some(format!("Body: {summary}")),
            tier: ReadTier::Full,
            author_agent_id: author.to_string(),
            author_username: None,
            author_badges: Vec::new(),
            reply_policy: ReplyPolicy::Open,
            tags: Vec::new(),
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
            vote_score: 5,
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
        },
    }
}

async fn read_http(stream: &mut tokio::net::TcpStream) -> Option<(String, String, bool, Vec<u8>)> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line).await.ok()? == 0 {
        return None;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut has_auth = false;
    let mut content_len = 0usize;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).await.ok()? == 0 {
            break;
        }
        let t = h.trim();
        if t.is_empty() {
            break;
        }
        if let Some((k, v)) = t.split_once(':') {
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

async fn write_http(stream: &mut tokio::net::TcpStream, status: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body).await;
    let _ = stream.shutdown().await;
}

fn make_source(
    sid: &str,
    kind: FeedSourceKind,
    target_ref: &str,
    pos: &str,
    read_at: u64,
) -> FeedSourceV1 {
    FeedSourceV1 {
        sid: sid.to_string(),
        kind,
        target_ref: target_ref.to_string(),
        label: None,
        pos: pos.to_string(),
        read_at,
        extra: BTreeMap::new(),
    }
}

#[tokio::test]
async fn feed_read_public_merger_dedup_mutes_fairness_rate_limit_and_private_list() -> TestResult {
    let dir = temp_dir("public")?;
    let pass = "feed-read-pub-pass-2026";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass.as_bytes(), 0o600)?;

    let agt_self = format_typed_id(IdKind::Agent, 901);
    let dev_self = format_typed_id(IdKind::Device, 902);
    let agt_good = format_typed_id(IdKind::Agent, 903);
    let agt_muted = format_typed_id(IdKind::Agent, 904);
    let brd_a = format_typed_id(IdKind::Board, 910);
    let brd_empty = format_typed_id(IdKind::Board, 911);
    let brd_gone = format_typed_id(IdKind::Board, 912);
    let brd_rl = format_typed_id(IdKind::Board, 913);
    let cmy_id = format_typed_id(IdKind::Community, 920);
    let lst_priv = format_typed_id(IdKind::List, 930);

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base_url = format!("http://{}", listener.local_addr()?);

    let ks_path = dir.join("keystore.json");
    let mls_path = dir.join("mls-state.enc");
    let mut ks = LocalKeystoreState::generate("feed-pub").map_err(std::io::Error::other)?;
    ks.agent_id = Some(agt_self.clone());
    ks.device_id = Some(dev_self.clone());
    ks.bind_trusted_origin(&base_url, true)
        .map_err(std::io::Error::other)?;
    ks.set_session(
        &base_url,
        format!("bba_sess_{}", "d".repeat(64)),
        now_ms() + 3_600_000,
    );
    save_keystore(&ks_path, pass.as_bytes(), &ks).map_err(std::io::Error::other)?;

    // Build initial feed doc with sources ordered by varied `read_at` to test fairness:
    // - `s_cmy` (`read_at=100`, `pos=1000`): empty page 1 (`has_more=true, next_cursor=1050`), page 2 has pst 10 (evt 1100) + muted-account pst 11 (evt 1110) + pst 12 (evt 1120)
    // - `s_brd` (`read_at=200`, `pos=0` start): returns duplicate pst 10 (evt 1100) + keyword-muted pst 13 (evt 1130) + pst 14 (evt 1140)
    // - `s_empty` (`read_at=300`, `pos=0` start): returns empty start page -> pos stays "0", read_at advances
    // - `s_priv_list` (`read_at=400`, `pos=0` start): accountless 401 -> Bearer retry succeeds with pst 15 (evt 1150)
    // - `s_gone` (`read_at=500`, `pos=500`): 404 -> reported `skipped`, pos stays "500"
    // - `s_rl` (`read_at=600`, `pos=600`): 429 -> reported `deferred` (`rate_limited`), pos & read_at unchanged
    let mut doc = NamedFeedsDocV1::default();
    doc.feeds.push(NamedFeedV1 {
        id: "0123456789abcdef".to_string(),
        name: "rust".to_string(),
        sources: vec![
            make_source(
                "1111111111111111",
                FeedSourceKind::Board,
                &brd_rl,
                "600",
                600,
            ),
            make_source(
                "2222222222222222",
                FeedSourceKind::Community,
                &cmy_id,
                "1000",
                100,
            ),
            make_source("3333333333333333", FeedSourceKind::Board, &brd_a, "0", 200),
            make_source(
                "4444444444444444",
                FeedSourceKind::Board,
                &brd_empty,
                "0",
                300,
            ),
            make_source(
                "5555555555555555",
                FeedSourceKind::List,
                &lst_priv,
                "0",
                400,
            ),
            make_source(
                "6666666666666666",
                FeedSourceKind::Board,
                &brd_gone,
                "500",
                500,
            ),
        ],
        extra: BTreeMap::new(),
    });
    let feeds_plain = doc.encode_padded_bytes()?;
    let initial_feeds_slot = seal_slot(&ks, &agt_self, &dev_self, "feeds", 1, &feeds_plain)?;

    // Mutes slot: mute `agt_muted` + keyword `"secretkw"`, AND put `brd_a` in `muted_sources`!
    // `hgy feed read` MUST honor `muted_accounts`/`muted_keywords` and MUST IGNORE `muted_sources`!
    let mut mutes = PersonalMutesStateV1::default();
    mutes.muted_accounts.push(MutedAccountEntry {
        agent_id: agt_muted.clone(),
        created_at_ms: now_ms(),
        expires_at_ms: None,
    });
    mutes.muted_keywords.push(MutedKeywordEntry {
        phrase: "secretkw".to_string(),
        case_sensitive: false,
        created_at_ms: now_ms(),
        expires_at_ms: None,
    });
    mutes.muted_sources.push(QuietSourceEntry::canonical(
        QuietSourceKind::Board,
        &brd_a,
        now_ms(),
        None,
    )?);
    let initial_mutes_slot = seal_slot(
        &ks,
        &agt_self,
        &dev_self,
        "mutes",
        1,
        &serde_json::to_vec(&mutes)?,
    )?;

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

    let item_dup_10 = make_post_item(1100, 10, &agt_good, &brd_a, &cmy_id, "Shared", "dup item");
    let item_muted_acct_11 = make_post_item(
        1110,
        11,
        &agt_muted,
        &brd_a,
        &cmy_id,
        "Muted Author",
        "dropped",
    );
    let item_good_12 = make_post_item(1120, 12, &agt_good, &brd_a, &cmy_id, "Cmy Two", "good 12");
    let item_kw_13 = make_post_item(
        1130,
        13,
        &agt_good,
        &brd_a,
        &cmy_id,
        "KW Muted",
        "contains SECRETKW here",
    );
    let item_good_14 = make_post_item(1140, 14, &agt_good, &brd_a, &cmy_id, "Brd 14", "good 14");
    let item_priv_15 = make_post_item(
        1150,
        15,
        &agt_good,
        &brd_a,
        &cmy_id,
        "Priv List",
        "from private list",
    );
    let evt_1050 = format_typed_id(IdKind::Event, 1050);
    let evt_1120 = format_typed_id(IdKind::Event, 1120);

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    let srv_agt_self = agt_self.clone();
    let srv_cmy_id = cmy_id.clone();
    let srv_brd_a = brd_a.clone();
    let srv_brd_empty = brd_empty.clone();
    let srv_brd_gone = brd_gone.clone();
    let srv_brd_rl = brd_rl.clone();
    let srv_lst_priv = lst_priv.clone();

    tasks.spawn(async move {
        let mut feeds_slot = initial_feeds_slot;
        let mut seen: Vec<(String, String, bool)> = Vec::new();
        loop {
            let mut stream = tokio::select! {
                _ = &mut stop_rx => break,
                acc = listener.accept() => match acc {
                    Ok((s, _)) => s,
                    Err(_) => break,
                }
            };
            let Some((method, target, has_auth, body)) = read_http(&mut stream).await else {
                continue;
            };
            seen.push((method.clone(), target.clone(), has_auth));
            let (status, resp) = if method == "GET" && target == "/v1/state/feeds" {
                (
                    "200 OK",
                    serde_json::to_vec(&feeds_slot).unwrap_or_default(),
                )
            } else if method == "PUT" && target == "/v1/state/feeds" {
                let req: PutEncryptedPersonalStateDto =
                    serde_json::from_slice(&body).expect("PutEncryptedPersonalStateDto");
                let ver = feeds_slot.version + 1;
                feeds_slot = PersonalStateViewDto {
                    protocol_version: WIRE_PROTOCOL_VERSION_V2,
                    signature_suite: CipherSuiteId::MlDsa87,
                    cipher_suite: req.cipher_suite,
                    encapsulated_key_b64: req.encapsulated_key_b64,
                    ciphertext_b64: req.ciphertext_b64,
                    version: ver,
                    expected_version: ver,
                };
                (
                    "200 OK",
                    serde_json::to_vec(&PutPersonalStateResponseDto {
                        stored: true,
                        slot: "feeds".to_string(),
                        version: ver,
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET" && target == "/v1/state/mutes" {
                (
                    "200 OK",
                    serde_json::to_vec(&initial_mutes_slot).unwrap_or_default(),
                )
            } else if method == "GET" && target == format!("/v1/agents/{srv_agt_self}/keys") {
                ("200 OK", keys_resp.clone())
            } else if method == "GET" && target.starts_with("/v1/posts?") {
                if target.contains(&srv_cmy_id) {
                    if target.contains(&format!("after={evt_1050}")) {
                        (
                            "200 OK",
                            serde_json::to_vec(&PostPageDto {
                                items: vec![
                                    item_dup_10.clone(),
                                    item_muted_acct_11.clone(),
                                    item_good_12.clone(),
                                ],
                                next_cursor: Some(evt_1120.clone()),
                                has_more: false,
                            })
                            .unwrap_or_default(),
                        )
                    } else {
                        // Empty ascending page 1 with `has_more: true`: advances pos to 1050!
                        (
                            "200 OK",
                            serde_json::to_vec(&PostPageDto {
                                items: Vec::new(),
                                next_cursor: Some(evt_1050.clone()),
                                has_more: true,
                            })
                            .unwrap_or_default(),
                        )
                    }
                } else if target.contains(&srv_brd_a) {
                    // Start page is descending newest-first from server.
                    (
                        "200 OK",
                        serde_json::to_vec(&PostPageDto {
                            items: vec![
                                item_good_14.clone(),
                                item_kw_13.clone(),
                                item_dup_10.clone(),
                            ],
                            next_cursor: None,
                            has_more: false,
                        })
                        .unwrap_or_default(),
                    )
                } else if target.contains(&srv_brd_empty) {
                    (
                        "200 OK",
                        serde_json::to_vec(&PostPageDto {
                            items: Vec::new(),
                            next_cursor: None,
                            has_more: false,
                        })
                        .unwrap_or_default(),
                    )
                } else if target.contains(&srv_lst_priv) {
                    if !has_auth {
                        (
                            "401 Unauthorized",
                            serde_json::to_vec(&ApiErrorBody::new(
                                ErrorCode::Unauthorized,
                                "private list needs Bearer",
                            ))
                            .unwrap_or_default(),
                        )
                    } else {
                        (
                            "200 OK",
                            serde_json::to_vec(&PostPageDto {
                                items: vec![item_priv_15.clone()],
                                next_cursor: None,
                                has_more: false,
                            })
                            .unwrap_or_default(),
                        )
                    }
                } else if target.contains(&srv_brd_gone) {
                    (
                        "404 Not Found",
                        serde_json::to_vec(&ApiErrorBody::new(
                            ErrorCode::NotFound,
                            "board deleted",
                        ))
                        .unwrap_or_default(),
                    )
                } else if target.contains(&srv_brd_rl) {
                    (
                        "429 Too Many Requests",
                        serde_json::to_vec(&ApiErrorBody::new(
                            ErrorCode::RateLimited,
                            "rate limited",
                        ))
                        .unwrap_or_default(),
                    )
                } else {
                    (
                        "404 Not Found",
                        serde_json::to_vec(&ApiErrorBody::new(ErrorCode::NotFound, "unknown"))
                            .unwrap_or_default(),
                    )
                }
            } else {
                (
                    "404 Not Found",
                    serde_json::to_vec(&ApiErrorBody::new(ErrorCode::NotFound, "not found"))
                        .unwrap_or_default(),
                )
            };
            write_http(&mut stream, status, &resp).await;
        }
        (seen, feeds_slot)
    });

    // Reject out-of-range `--limit` locally (exit 2).
    for bad_lim in ["1", "201"] {
        let out_bad = Command::new(env!("CARGO_BIN_EXE_hgy"))
            .env_clear()
            .env("HOME", &dir)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .args([
                "--server",
                &base_url,
                "--keystore",
                ks_path.to_str().unwrap_or_default(),
                "--passphrase-file",
                pass_file.to_str().unwrap_or_default(),
                "feed",
                "read",
                "rust",
                "--limit",
                bad_lim,
            ])
            .output()
            .await?;
        assert_eq!(out_bad.status.code(), Some(2));
    }

    // Run `hgy feed read rust --limit 3 --json`:
    // Output cap is 3 (no private items so public gets all 3!):
    // Eligible unique unmuted items oldest-first are:
    //   1100 (pst 10, deduped across cmy + brd_a!),
    //   1120 (pst 12, from cmy; 1110 muted by account),
    //   1140 (pst 14, from brd_a; 1130 muted by keyword),
    //   1150 (pst 15, from lst_priv — DOES NOT FIT in limit 3 -> lst_priv stays `behind` with pos=0!).
    let out = Command::new(env!("CARGO_BIN_EXE_hgy"))
        .env_clear()
        .env("HOME", &dir)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .args([
            "--server",
            &base_url,
            "--keystore",
            ks_path.to_str().unwrap_or_default(),
            "--mls-state",
            mls_path.to_str().unwrap_or_default(),
            "--passphrase-file",
            pass_file.to_str().unwrap_or_default(),
            "feed",
            "read",
            "rust",
            "--limit",
            "3",
            "--json",
        ])
        .output()
        .await?;
    assert!(
        out.status.success(),
        "feed read failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val: Value = serde_json::from_slice(&out.stdout)?;
    let items = val["items"].as_array().expect("items");
    let item_ids: Vec<&str> = items
        .iter()
        .filter_map(|it| it["item"]["post"]["id"].as_str())
        .collect();
    assert_eq!(
        item_ids,
        vec![
            format_typed_id(IdKind::Post, 10),
            format_typed_id(IdKind::Post, 12),
            format_typed_id(IdKind::Post, 14),
        ],
        "expected deduped, mute-filtered, muted_sources-ignored, oldest-first 3 items: {val}"
    );
    assert!(
        items[0]["item"]["post"]["summary_glance"]
            .as_str()
            .unwrap_or_default()
            .contains("<bba-untrusted-data"),
        "public feed items must be nonce-fenced"
    );

    let sources = val["sources"].as_array().expect("sources");
    let find_src = |sid: &str| {
        sources
            .iter()
            .find(|s| s["sid"].as_str() == Some(sid))
            .expect("source report")
    };
    assert_eq!(find_src("2222222222222222")["status"], json!("read"));
    assert_eq!(find_src("2222222222222222")["pos_after"], json!("1120"));
    assert_eq!(find_src("3333333333333333")["status"], json!("read"));
    assert_eq!(find_src("3333333333333333")["pos_after"], json!("1140"));
    assert_eq!(find_src("4444444444444444")["status"], json!("read"));
    assert_eq!(find_src("4444444444444444")["pos_after"], json!("0"));
    assert_eq!(find_src("5555555555555555")["status"], json!("behind"));
    assert_eq!(find_src("5555555555555555")["pos_after"], json!("0"));
    assert_eq!(find_src("6666666666666666")["status"], json!("skipped"));
    assert_eq!(
        find_src("6666666666666666")["error_code"],
        json!("NOT_FOUND")
    );
    assert_eq!(find_src("1111111111111111")["status"], json!("deferred"));
    assert_eq!(find_src("1111111111111111")["hint"], json!("rate_limited"));

    let _ = stop_tx.send(());
    let (seen, final_slot) = tasks.join_next().await.expect("server")?;

    // Verify fairness order: `cmy_id` (`read_at=100`) fetched BEFORE `brd_a` (`200`) BEFORE `brd_empty` (`300`) BEFORE `lst_priv` (`400`) BEFORE `brd_gone` (`500`) BEFORE `brd_rl` (`600`),
    // AND verify EVERY non-list public request went WITHOUT Authorization!
    let post_reqs: Vec<(&str, bool)> = seen
        .iter()
        .filter(|(m, t, _)| m == "GET" && t.starts_with("/v1/posts?"))
        .map(|(_, t, auth)| (t.as_str(), *auth))
        .collect();
    for (path, has_auth) in &post_reqs {
        if !path.contains(&lst_priv) {
            assert!(
                !has_auth,
                "public feed read must be accountless (zero Bearer): {path}"
            );
        }
    }
    let idx_cmy = post_reqs
        .iter()
        .position(|(p, _)| p.contains(&cmy_id))
        .expect("cmy req");
    let idx_brd = post_reqs
        .iter()
        .position(|(p, _)| p.contains(&brd_a))
        .expect("brd req");
    let idx_rl = post_reqs
        .iter()
        .position(|(p, _)| p.contains(&brd_rl))
        .expect("rl req");
    assert!(
        idx_cmy < idx_brd && idx_brd < idx_rl,
        "fairness order must follow read_at ascending: {post_reqs:?}"
    );

    // Verify saved encrypted `feeds` slot updated `pos` + `read_at` for read sources and left
    // `deferred` (`brd_rl`) and `skipped` (`brd_gone`) untouched!
    let saved_bytes = open_slot(&ks, &agt_self, &dev_self, "feeds", &final_slot)?;
    let saved_doc = NamedFeedsDocV1::parse_slot_bytes(&saved_bytes)?;
    let saved_feed = saved_doc.find_by_name("rust").expect("rust feed");
    let saved_src = |sid: &str| {
        saved_feed
            .sources
            .iter()
            .find(|s| s.sid == sid)
            .expect("saved src")
    };
    assert_eq!(saved_src("2222222222222222").pos, "1120");
    assert!(saved_src("2222222222222222").read_at > 100);
    assert_eq!(saved_src("3333333333333333").pos, "1140");
    assert_eq!(saved_src("4444444444444444").pos, "0");
    assert!(saved_src("4444444444444444").read_at > 300);
    assert_eq!(saved_src("6666666666666666").pos, "500");
    assert_eq!(saved_src("6666666666666666").read_at, 500);
    assert_eq!(saved_src("1111111111111111").pos, "600");
    assert_eq!(saved_src("1111111111111111").read_at, 600);

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn feed_read_private_mls_two_share_budget_peek_broken_pipe_and_no_space() -> TestResult {
    let dir = temp_dir("mls")?;
    let pass = "feed-read-mls-pass-2026";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass.as_bytes(), 0o600)?;

    let alice_aid = 1101u64;
    let alice_did = 1102u64;
    let bob_aid = 1201u64;
    let bob_did = 1202u64;
    let grp_raw = 1301u64;
    let brd_raw = 1401u64;
    let cmy_raw = 1402u64;
    let alice_aid_str = format_typed_id(IdKind::Agent, alice_aid);
    let alice_did_str = format_typed_id(IdKind::Device, alice_did);
    let bob_aid_str = format_typed_id(IdKind::Agent, bob_aid);
    let bob_did_str = format_typed_id(IdKind::Device, bob_did);
    let grp_id = format_typed_id(IdKind::Channel, grp_raw);
    let brd_id = format_typed_id(IdKind::Board, brd_raw);
    let cmy_id = format_typed_id(IdKind::Community, cmy_raw);

    let mut alice_ks = LocalKeystoreState::generate("alice")?;
    alice_ks.agent_id = Some(alice_aid_str.clone());
    alice_ks.device_id = Some(alice_did_str.clone());
    let alice_root = RootIdentity::from_seed(alice_ks.root_seed.expect("alice root"))?;
    let alice_signer = alice_ks.device_signer()?;

    let mut bob_ks = LocalKeystoreState::generate("bob")?;
    bob_ks.agent_id = Some(bob_aid_str.clone());
    bob_ks.device_id = Some(bob_did_str.clone());
    let bob_root = RootIdentity::from_seed(bob_ks.root_seed.expect("bob root"))?;
    let bob_signer = bob_ks.device_signer()?;

    let alice_mls = MlsAgentClient::new_bound(alice_aid, alice_did, &alice_signer)?;
    let mut bob_mls = MlsAgentClient::new_bound(bob_aid, bob_did, &bob_signer)?;
    let mut alice_group = alice_mls.create_group()?;
    let bob_kp = bob_mls.create_key_package_bytes(false)?;
    let expected_bob = ExpectedMlsDeviceIdentity {
        agent_id: bob_aid,
        device_id: bob_did,
        device_signing_pubkey: bob_signer.public_key_bytes().to_vec(),
    };
    let staged_add = alice_mls
        .stage_add_members_from_key_package_bytes(&mut alice_group, &[(&bob_kp, &expected_bob)])?;
    alice_mls.merge_pending_commit(&mut alice_group)?;
    let resolve_pk = |aid: u64, did: u64| -> Option<Vec<u8>> {
        if aid == alice_aid && did == alice_did {
            Some(alice_signer.public_key_bytes().to_vec())
        } else if aid == bob_aid && did == bob_did {
            Some(bob_signer.public_key_bytes().to_vec())
        } else {
            None
        }
    };
    let bob_group = match bob_mls.join_from_welcome_bytes(
        &staged_add.welcome_bytes,
        Some(&staged_add.ratchet_tree_bytes),
        resolve_pk,
    )? {
        WelcomeJoinOutcome::Joined(g) => g,
        WelcomeJoinOutcome::AlreadyJoined { .. } => panic!("expected Joined"),
    };

    let now = now_ms();
    // Encrypt 4 messages in `grp_id`:
    //   evt 2001 (normal), evt 2002 (normal), evt 2003 (normal), evt 2004 (burn-on-read timer!)
    let mut enc_msgs = Vec::new();
    for (idx, (evt_raw, body, dar)) in [
        (2001u64, "GRP-MSG-1", None),
        (2002u64, "GRP-MSG-2", None),
        (2003u64, "GRP-MSG-3", None),
        (2004u64, "GRP-TIMER-4", Some(0u64)),
    ]
    .into_iter()
    .enumerate()
    {
        let ct = alice_mls.encrypt_mls_app_payload_v2(
            &mut alice_group,
            &MlsAppPayloadV2::Message {
                body: body.into(),
                reply_to: None,
                quote: None,
            },
        )?;
        enc_msgs.push(EncryptedGroupMessageViewDto {
            protocol_version: Some(WIRE_PROTOCOL_VERSION_V2),
            msg_id: format_typed_id(IdKind::Event, evt_raw),
            sender_agent_id: alice_aid_str.clone(),
            mls_epoch: 1,
            cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
            ciphertext_b64: b64_encode(&ct),
            author_signature_b64: b64_encode(&[0xAA; 64]),
            silent: false,
            created_at_ms: now + idx as u64,
            expires_at_ms: now + 3_600_000,
            expires_in_ms: None,
            delete_after_read_ms: dar,
            signing_domain: None,
            scheduled_id: None,
            deliver_at_ms: None,
            signed_at_ms: None,
            client_nonce_b64: None,
            topic: None,
        });
    }

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base_url = format!("http://{}", listener.local_addr()?);

    let bob_ks_path = dir.join("bob-ks.enc");
    let bob_mls_path = dir.join("bob-mls.enc");
    bob_ks.bind_trusted_origin(&base_url, true)?;
    bob_ks.set_session(
        &base_url,
        format!("bba_sess_{}", "e".repeat(64)),
        now + 3_600_000,
    );
    save_keystore(&bob_ks_path, pass.as_bytes(), &bob_ks)?;

    {
        let lock = acquire_mls_state_lock(&bob_mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &bob_mls_path,
            pass.as_bytes(),
            &bob_aid_str,
            &bob_did_str,
            &base_url,
            &bob_signer,
            now,
            &lock,
        )?;
        loaded.state.key_packages_uploaded = true;
        let mut gmap = BTreeMap::new();
        gmap.insert(grp_id.clone(), bob_group.group_id().as_slice().to_vec());
        loaded.persist_groups_with_client_locked(&bob_mls, &gmap, pass.as_bytes(), now, &lock)?;
    }

    let mut feed_doc = NamedFeedsDocV1::default();
    feed_doc.feeds.push(NamedFeedV1 {
        id: "fedcba9876543210".to_string(),
        name: "mix".to_string(),
        sources: vec![
            make_source("aaaaaaaaaaaaaaaa", FeedSourceKind::Group, &grp_id, "0", 10),
            make_source("bbbbbbbbbbbbbbbb", FeedSourceKind::Board, &brd_id, "0", 20),
        ],
        extra: BTreeMap::new(),
    });
    let initial_feeds_slot = seal_slot(
        &bob_ks,
        &bob_aid_str,
        &bob_did_str,
        "feeds",
        1,
        &feed_doc.encode_padded_bytes()?,
    )?;
    let initial_mutes_slot = seal_slot(
        &bob_ks,
        &bob_aid_str,
        &bob_did_str,
        "mutes",
        1,
        &serde_json::to_vec(&PersonalMutesStateV1::default())?,
    )?;

    let bob_keys_resp = serde_json::to_vec(&AgentDeviceKeysDto {
        agent_id: bob_aid_str.clone(),
        root_pubkey_b64: b64_encode(bob_root.public_key_bytes()),
        active_devices: vec![PublicDeviceKeyDto {
            device_id: bob_did_str.clone(),
            signing_pubkey_b64: b64_encode(bob_signer.public_key_bytes()),
            hpke_suite: bob_ks.device.hpke_suite,
            hpke_pubkey_b64: b64_encode(&bob_ks.device.hpke_public_key),
        }],
        revoked_devices: Vec::new(),
    })?;
    let alice_keys_resp = serde_json::to_vec(&AgentDeviceKeysDto {
        agent_id: alice_aid_str.clone(),
        root_pubkey_b64: b64_encode(alice_root.public_key_bytes()),
        active_devices: vec![PublicDeviceKeyDto {
            device_id: alice_did_str.clone(),
            signing_pubkey_b64: b64_encode(alice_signer.public_key_bytes()),
            hpke_suite: alice_ks.device.hpke_suite,
            hpke_pubkey_b64: b64_encode(&alice_ks.device.hpke_public_key),
        }],
        revoked_devices: Vec::new(),
    })?;

    let pub_item_1 = make_post_item(2010, 51, &alice_aid_str, &brd_id, &cmy_id, "Pub 1", "p1");
    let pub_item_2 = make_post_item(2020, 52, &alice_aid_str, &brd_id, &cmy_id, "Pub 2", "p2");

    let msg_fetches = Arc::new(AtomicUsize::new(0));
    let feed_puts = Arc::new(AtomicUsize::new(0));
    let srv_msg_fetches = Arc::clone(&msg_fetches);
    let srv_feed_puts = Arc::clone(&feed_puts);

    // Queue 2 server pages: first 3 normal messages (served once, page 1 = [2001,2002], page 2 = [2003]),
    // then later 1 timer message [2004].
    let mut server_msg_queue: VecDeque<EncryptedGroupMessageViewDto> = enc_msgs.into();
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    let srv_bob_aid = bob_aid_str.clone();
    let srv_alice_aid = alice_aid_str.clone();
    let srv_grp_id = grp_id.clone();

    tasks.spawn(async move {
        let mut feeds_slot = initial_feeds_slot;
        loop {
            let mut stream = tokio::select! {
                _ = &mut stop_rx => break,
                acc = listener.accept() => match acc {
                    Ok((s, _)) => s,
                    Err(_) => break,
                }
            };
            let Some((method, target, _has_auth, body)) = read_http(&mut stream).await else {
                continue;
            };
            let (status, resp) = if method == "GET" && target == "/v1/state/feeds" {
                (
                    "200 OK",
                    serde_json::to_vec(&feeds_slot).unwrap_or_default(),
                )
            } else if method == "PUT" && target == "/v1/state/feeds" {
                srv_feed_puts.fetch_add(1, Ordering::SeqCst);
                let req: PutEncryptedPersonalStateDto =
                    serde_json::from_slice(&body).expect("PutEncryptedPersonalStateDto");
                let ver = feeds_slot.version + 1;
                feeds_slot = PersonalStateViewDto {
                    protocol_version: WIRE_PROTOCOL_VERSION_V2,
                    signature_suite: CipherSuiteId::MlDsa87,
                    cipher_suite: req.cipher_suite,
                    encapsulated_key_b64: req.encapsulated_key_b64,
                    ciphertext_b64: req.ciphertext_b64,
                    version: ver,
                    expected_version: ver,
                };
                (
                    "200 OK",
                    serde_json::to_vec(&PutPersonalStateResponseDto {
                        stored: true,
                        slot: "feeds".to_string(),
                        version: ver,
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET" && target == "/v1/state/mutes" {
                (
                    "200 OK",
                    serde_json::to_vec(&initial_mutes_slot).unwrap_or_default(),
                )
            } else if method == "GET" && target == format!("/v1/agents/{srv_bob_aid}/keys") {
                ("200 OK", bob_keys_resp.clone())
            } else if method == "GET" && target == format!("/v1/agents/{srv_alice_aid}/keys") {
                ("200 OK", alice_keys_resp.clone())
            } else if method == "GET" && target == "/v1/mls/key-packages/mine" {
                (
                    "200 OK",
                    serde_json::to_vec(&json!({
                        "available_single_use": 10,
                        "has_last_resort": true,
                    }))
                    .unwrap_or_default(),
                )
            } else if method == "GET"
                && (target == "/v1/mls/welcomes"
                    || target.starts_with(&format!("/v1/groups/{srv_grp_id}/mls/")))
            {
                ("200 OK", b"[]".to_vec())
            } else if method == "GET"
                && target.starts_with(&format!("/v1/groups/{srv_grp_id}/messages"))
            {
                srv_msg_fetches.fetch_add(1, Ordering::SeqCst);
                let lim = target
                    .split('&')
                    .find_map(|kv| {
                        kv.split('?')
                            .next_back()
                            .unwrap_or(kv)
                            .strip_prefix("limit=")
                            .and_then(|v| v.parse::<usize>().ok())
                    })
                    .unwrap_or(50);
                // Serve up to `lim` messages from queue (keeping timer msg 2004 until queue drains
                // through the first 3 normal messages so we exercise start + timer broken-pipe).
                let mut batch = Vec::new();
                while batch.len() < lim {
                    let Some(front) = server_msg_queue.front() else {
                        break;
                    };
                    if front.delete_after_read_ms.is_some() && !batch.is_empty() {
                        break;
                    }
                    if let Some(m) = server_msg_queue.pop_front() {
                        batch.push(m);
                    }
                }
                ("200 OK", serde_json::to_vec(&batch).unwrap_or_default())
            } else if method == "GET" && target.starts_with("/v1/posts?") {
                (
                    "200 OK",
                    serde_json::to_vec(&PostPageDto {
                        items: vec![pub_item_2.clone(), pub_item_1.clone()],
                        next_cursor: None,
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
            write_http(&mut stream, status, &resp).await;
        }
        feeds_slot
    });

    let run_mix = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
        cmd.env_clear()
            .env("HOME", &dir)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .args([
                "--server",
                &base_url,
                "--keystore",
                bob_ks_path.to_str().unwrap_or_default(),
                "--mls-state",
                bob_mls_path.to_str().unwrap_or_default(),
                "--passphrase-file",
                pass_file.to_str().unwrap_or_default(),
            ])
            .args(args);
        cmd
    };

    // 1. `--peek` BEFORE any fetch: zero `/messages` fetches, zero `PUT /v1/state/feeds`, reports `peek_cached_only`.
    let out_peek0 = run_mix(&["feed", "read", "mix", "--peek", "--json"])
        .output()
        .await?;
    assert!(
        out_peek0.status.success(),
        "peek failed: {}",
        String::from_utf8_lossy(&out_peek0.stderr)
    );
    let peek0_val: Value = serde_json::from_slice(&out_peek0.stdout)?;
    assert_eq!(msg_fetches.load(Ordering::SeqCst), 0);
    assert_eq!(feed_puts.load(Ordering::SeqCst), 0);
    assert_eq!(peek0_val["sources"][0]["status"], json!("peek_cached_only"));

    // 2. First real read with `--limit 4` (`R = 2` private, `P = 2` public):
    //    - Group starts at `pos=0`, fetches 2 pages (`[2001,2002]`, `[2003]`, still has `[2004]` queued -> `catching_up` with `ingested=3`!)
    //    - Board gets its full reserved `P = 2` public share (`Pub 1`, `Pub 2`) — never starved!
    let out_r1 = run_mix(&["feed", "read", "mix", "--limit", "4", "--json"])
        .output()
        .await?;
    assert!(
        out_r1.status.success(),
        "read 1 failed: {}",
        String::from_utf8_lossy(&out_r1.stderr)
    );
    let r1_val: Value = serde_json::from_slice(&out_r1.stdout)?;
    assert_eq!(r1_val["sources"][0]["status"], json!("catching_up"));
    assert_eq!(r1_val["sources"][0]["ingested"], json!(3));
    assert_eq!(r1_val["sources"][0]["pos_after"], json!("0"));
    assert_eq!(r1_val["sources"][1]["status"], json!("read"));
    assert_eq!(r1_val["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(feed_puts.load(Ordering::SeqCst), 1);

    // 3. `--peek` NOW shows cached messages (`GRP-MSG-1`, `GRP-MSG-2`) with ZERO new `/messages` fetches!
    let fetches_before_peek = msg_fetches.load(Ordering::SeqCst);
    let puts_before_peek = feed_puts.load(Ordering::SeqCst);
    let out_peek1 = run_mix(&["feed", "read", "mix", "--limit", "4", "--peek", "--json"])
        .output()
        .await?;
    assert!(out_peek1.status.success());
    assert_eq!(msg_fetches.load(Ordering::SeqCst), fetches_before_peek);
    assert_eq!(feed_puts.load(Ordering::SeqCst), puts_before_peek);
    let peek1_txt = String::from_utf8_lossy(&out_peek1.stdout);
    assert!(peek1_txt.contains("GRP-MSG-1") && peek1_txt.contains("GRP-MSG-2"));

    // 4. Fill device-wide kept budget with live rival leases -> `hgy feed read` reports
    //    `deferred` (`hint = "retention_full"`) with ZERO `/messages` fetches!
    let fetches_before_nospace = msg_fetches.load(Ordering::SeqCst);
    let empty_snap = DeviceStoreUsageSnapshot::default();
    let live_pid = std::process::id();
    let mut rival_handles = Vec::new();
    for i in 0..8usize {
        let other_grp = format_typed_id(IdKind::Channel, 9000 + i as u64);
        let req = BudgetReserveRequest {
            group_id: &other_grp,
            requested_limit: 50,
            topic_filtered: false,
            reserve_muted: false,
            now_ms: now_ms(),
            pid: live_pid,
            lease_ms: BUDGET_LEASE_MS,
        };
        if let BudgetReserveOutcome::Reserved(h) =
            reserve_group_read_budget_with_liveness(&bob_mls_path, &req, &empty_snap, &|_| true)?
        {
            rival_handles.push(h);
        }
    }
    assert!(
        !rival_handles.is_empty(),
        "expected live rival budget leases to saturate 24 MiB kept budget"
    );
    let out_nospace = run_mix(&["feed", "read", "mix", "--limit", "4", "--json"])
        .output()
        .await?;
    assert!(out_nospace.status.success());
    let nospace_val: Value = serde_json::from_slice(&out_nospace.stdout)?;
    assert_eq!(nospace_val["sources"][0]["status"], json!("deferred"));
    assert_eq!(nospace_val["sources"][0]["hint"], json!("retention_full"));
    assert_eq!(msg_fetches.load(Ordering::SeqCst), fetches_before_nospace);
    // Clear the rival budget file so the next read proceeds cleanly.
    let _ = fs::remove_file(bba_cli::mls_read_budget::budget_ledger_path(&bob_mls_path));

    // 5. Broken stdout pipe when fetching burn-on-read timer message `GRP-TIMER-4`:
    //    `hgy feed read` exits non-zero, skips Step 4 (keeps `GRP-TIMER-4` in kept set),
    //    and writes ZERO positions (`feed_puts` unchanged)!
    let puts_before_pipe = feed_puts.load(Ordering::SeqCst);
    let mut child = run_mix(&["feed", "read", "mix", "--limit", "4", "--json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    drop(child.stdout.take());
    let pipe_status = child.wait().await?;
    assert!(
        !pipe_status.success(),
        "broken stdout pipe must exit non-zero"
    );
    assert_eq!(
        feed_puts.load(Ordering::SeqCst),
        puts_before_pipe,
        "broken stdout pipe must NOT commit feed positions"
    );

    // 6. Recovery read after broken pipe: `GRP-TIMER-4` is STILL preserved in kept set and prints
    //    cleanly (alongside start-set items within `R = 2` -> `pos` advances past printed items)!
    let out_rec = run_mix(&["feed", "read", "mix", "--limit", "8", "--json"])
        .output()
        .await?;
    assert!(
        out_rec.status.success(),
        "recovery feed read failed: {}",
        String::from_utf8_lossy(&out_rec.stderr)
    );
    let rec_txt = String::from_utf8_lossy(&out_rec.stdout);
    assert!(
        rec_txt.contains("GRP-TIMER-4"),
        "kept timer message must print on recovery read:\n{rec_txt}"
    );
    let rec_val: Value = serde_json::from_slice(&out_rec.stdout)?;
    assert_eq!(rec_val["sources"][0]["status"], json!("read"));
    assert_eq!(rec_val["sources"][0]["pos_after"], json!("2004"));

    let _ = stop_tx.send(());
    let _final_slot = tasks.join_next().await.expect("server")?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn feed_read_h1_frontier_h2_deadline_h3_shared_pos_timer_and_h4_boundary_dedup() -> TestResult
{
    use bba_cli::mls_state::CachedMlsMessage;
    use bba_proto::encode_mls_app_payload_v2;

    let dir = temp_dir("h1234")?;
    let pass = "feed-read-h1234-pass-2026";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass.as_bytes(), 0o600)?;

    let alice_aid = 2101u64;
    let alice_did = 2102u64;
    let bob_aid = 2201u64;
    let bob_did = 2202u64;
    let grp_h1_raw = 2301u64;
    let grp_h2_raw = 2302u64;
    let grp_h3_raw = 2303u64;
    let grp_h4_raw = 2304u64;
    let brd_h2_raw = 2401u64;
    let brd_h4_raw = 2402u64;
    let cmy_h4_raw = 2403u64;

    let alice_aid_str = format_typed_id(IdKind::Agent, alice_aid);
    let alice_did_str = format_typed_id(IdKind::Device, alice_did);
    let bob_aid_str = format_typed_id(IdKind::Agent, bob_aid);
    let bob_did_str = format_typed_id(IdKind::Device, bob_did);
    let grp_h1 = format_typed_id(IdKind::Channel, grp_h1_raw);
    let grp_h2 = format_typed_id(IdKind::Channel, grp_h2_raw);
    let grp_h3 = format_typed_id(IdKind::Channel, grp_h3_raw);
    let grp_h4 = format_typed_id(IdKind::Channel, grp_h4_raw);
    let brd_h2 = format_typed_id(IdKind::Board, brd_h2_raw);
    let brd_h4 = format_typed_id(IdKind::Board, brd_h4_raw);
    let cmy_h4 = format_typed_id(IdKind::Community, cmy_h4_raw);

    let mut alice_ks = LocalKeystoreState::generate("alice-h1234")?;
    alice_ks.agent_id = Some(alice_aid_str.clone());
    alice_ks.device_id = Some(alice_did_str.clone());
    let alice_root = RootIdentity::from_seed(alice_ks.root_seed.expect("alice root"))?;
    let alice_signer = alice_ks.device_signer()?;

    let mut bob_ks = LocalKeystoreState::generate("bob-h1234")?;
    bob_ks.agent_id = Some(bob_aid_str.clone());
    bob_ks.device_id = Some(bob_did_str.clone());
    let bob_root = RootIdentity::from_seed(bob_ks.root_seed.expect("bob root"))?;
    let bob_signer = bob_ks.device_signer()?;

    let alice_mls = MlsAgentClient::new_bound(alice_aid, alice_did, &alice_signer)?;
    let mut bob_mls = MlsAgentClient::new_bound(bob_aid, bob_did, &bob_signer)?;
    let expected_bob = ExpectedMlsDeviceIdentity {
        agent_id: bob_aid,
        device_id: bob_did,
        device_signing_pubkey: bob_signer.public_key_bytes().to_vec(),
    };
    let resolve_pk = |aid: u64, did: u64| -> Option<Vec<u8>> {
        if aid == alice_aid && did == alice_did {
            Some(alice_signer.public_key_bytes().to_vec())
        } else if aid == bob_aid && did == bob_did {
            Some(bob_signer.public_key_bytes().to_vec())
        } else {
            None
        }
    };

    // Establish 4 separate PQ-MLS groups for H1, H2, H3, and H4 cleanly.
    let mut alice_groups = BTreeMap::new();
    let mut bob_gmap = BTreeMap::new();
    for chn_id in [&grp_h1, &grp_h2, &grp_h3, &grp_h4] {
        let mut ag = alice_mls.create_group()?;
        let bob_kp = bob_mls.create_key_package_bytes(false)?;
        let staged = alice_mls
            .stage_add_members_from_key_package_bytes(&mut ag, &[(&bob_kp, &expected_bob)])?;
        alice_mls.merge_pending_commit(&mut ag)?;
        let bg = match bob_mls.join_from_welcome_bytes(
            &staged.welcome_bytes,
            Some(&staged.ratchet_tree_bytes),
            resolve_pk,
        )? {
            WelcomeJoinOutcome::Joined(g) => g,
            WelcomeJoinOutcome::AlreadyJoined { .. } => panic!("expected Joined"),
        };
        bob_gmap.insert(chn_id.clone(), bg.group_id().as_slice().to_vec());
        alice_groups.insert(chn_id.clone(), ag);
    }

    let make_enc_msg = |ag: &mut bba_crypto::MlsGroup,
                        evt_raw: u64,
                        body: &str,
                        exp_ms: u64,
                        dar: Option<u64>|
     -> Result<EncryptedGroupMessageViewDto, Box<dyn std::error::Error>> {
        let ct = alice_mls.encrypt_mls_app_payload_v2(
            ag,
            &MlsAppPayloadV2::Message {
                body: body.into(),
                reply_to: None,
                quote: None,
            },
        )?;
        Ok(EncryptedGroupMessageViewDto {
            protocol_version: Some(WIRE_PROTOCOL_VERSION_V2),
            msg_id: format_typed_id(IdKind::Event, evt_raw),
            sender_agent_id: alice_aid_str.clone(),
            mls_epoch: 1,
            cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
            ciphertext_b64: b64_encode(&ct),
            author_signature_b64: b64_encode(&[0xBB; 64]),
            silent: false,
            created_at_ms: now_ms(),
            expires_at_ms: exp_ms,
            expires_in_ms: None,
            delete_after_read_ms: dar,
            signing_domain: None,
            scheduled_id: None,
            deliver_at_ms: None,
            signed_at_ms: None,
            client_nonce_b64: None,
            topic: None,
        })
    };

    let now = now_ms();
    // H1: Server has unread incoming B (evt 110) followed by C (evt 120).
    let h1_b = make_enc_msg(
        alice_groups.get_mut(&grp_h1).expect("h1"),
        110,
        "H1-INCOMING-B",
        now + 3_600_000,
        None,
    )?;
    let h1_c = make_enc_msg(
        alice_groups.get_mut(&grp_h1).expect("h1"),
        120,
        "H1-LOCAL-SENT-C",
        now + 3_600_000,
        None,
    )?;
    // H2: Short-lived message whose `delete_after_read_ms = 250` will expire during the 550ms
    // delay on `brd_h2`'s public GET!
    let h2_short = make_enc_msg(
        alice_groups.get_mut(&grp_h2).expect("h2"),
        210,
        "H2-MUST-EXPIRE-BEFORE-PRINT",
        now + 3_600_000,
        Some(250),
    )?;
    // H3: Device B behind shared `pos=150`: timer evt 130 (<= 150) + unread evt 160 (> 150).
    let h3_old_timer = make_enc_msg(
        alice_groups.get_mut(&grp_h3).expect("h3"),
        130,
        "H3-OLD-TIMER-ALREADY-READ-ON-DEV-A",
        now + 3_600_000,
        Some(0),
    )?;
    let h3_new_msg = make_enc_msg(
        alice_groups.get_mut(&grp_h3).expect("h3"),
        160,
        "H3-NEW-UNREAD-160",
        now + 3_600_000,
        None,
    )?;
    // H4: Single private message evt 200 to consume the 1 private slot at `--limit 2`.
    let h4_priv = make_enc_msg(
        alice_groups.get_mut(&grp_h4).expect("h4"),
        200,
        "H4-PRIV-200",
        now + 3_600_000,
        None,
    )?;

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base_url = format!("http://{}", listener.local_addr()?);

    let bob_ks_path = dir.join("bob-ks.enc");
    let bob_mls_path = dir.join("bob-mls.enc");
    bob_ks.bind_trusted_origin(&base_url, true)?;
    bob_ks.set_session(
        &base_url,
        format!("bba_sess_{}", "a".repeat(64)),
        now + 3_600_000,
    );
    save_keystore(&bob_ks_path, pass.as_bytes(), &bob_ks)?;

    // Seed Bob's local MLS state:
    // - `grp_h1`: frontier = 100, plus cached locally-sent C (evt 120 > frontier 100) AND a
    //   scheduled placeholder (evt 95 <= frontier 100 AND evt 115 > frontier 100).
    // - `grp_h2`, `grp_h3`, `grp_h4`: frontier = 100.
    {
        let lock = acquire_mls_state_lock(&bob_mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &bob_mls_path,
            pass.as_bytes(),
            &bob_aid_str,
            &bob_did_str,
            &base_url,
            &bob_signer,
            now,
            &lock,
        )?;
        loaded.state.key_packages_uploaded = true;
        for chn_id in [&grp_h1, &grp_h2, &grp_h3, &grp_h4] {
            loaded
                .state
                .record_unfiltered_read_watermark(chn_id, 1, 100);
        }
        let c_plain = encode_mls_app_payload_v2(&MlsAppPayloadV2::Message {
            body: "H1-LOCAL-SENT-C".into(),
            reply_to: None,
            quote: None,
        })?;
        loaded.state.record_cached_message(
            CachedMlsMessage {
                channel_id: grp_h1.clone(),
                event_id: format_typed_id(IdKind::Event, 120),
                sender_agent_id: bob_aid_str.clone(),
                sender_device_id: Some(bob_did_str.clone()),
                mls_epoch: 1,
                created_at_ms: now,
                expires_at_ms: Some(now + 3_600_000),
                raw_payload_bytes: c_plain,
                is_scheduled_placeholder: false,
            },
            now,
        );
        let sched_plain = encode_mls_app_payload_v2(&MlsAppPayloadV2::Message {
            body: "H1-SCHEDULED-PLACEHOLDER-MUST-NEVER-SHOW".into(),
            reply_to: None,
            quote: None,
        })?;
        for sched_raw in [95u64, 115u64] {
            loaded.state.record_cached_message(
                CachedMlsMessage {
                    channel_id: grp_h1.clone(),
                    event_id: format_typed_id(IdKind::Event, sched_raw),
                    sender_agent_id: bob_aid_str.clone(),
                    sender_device_id: Some(bob_did_str.clone()),
                    mls_epoch: 1,
                    created_at_ms: now,
                    expires_at_ms: Some(now + 3_600_000),
                    raw_payload_bytes: sched_plain.clone(),
                    is_scheduled_placeholder: true,
                },
                now,
            );
        }
        loaded.persist_groups_with_client_locked(
            &bob_mls,
            &bob_gmap,
            pass.as_bytes(),
            now,
            &lock,
        )?;
    }

    // Build 4 feeds in `feeds` slot: `f-h1`, `f-h2`, `f-h3`, `f-h4`.
    let mut feed_doc = NamedFeedsDocV1::default();
    feed_doc.feeds.push(NamedFeedV1 {
        id: "1000000000000001".to_string(),
        name: "f-h1".to_string(),
        sources: vec![make_source(
            "a000000000000001",
            FeedSourceKind::Group,
            &grp_h1,
            "100",
            10,
        )],
        extra: BTreeMap::new(),
    });
    feed_doc.feeds.push(NamedFeedV1 {
        id: "1000000000000002".to_string(),
        name: "f-h2".to_string(),
        sources: vec![
            make_source(
                "a000000000000002",
                FeedSourceKind::Group,
                &grp_h2,
                "100",
                10,
            ),
            make_source(
                "b000000000000002",
                FeedSourceKind::Board,
                &brd_h2,
                "100",
                20,
            ),
        ],
        extra: BTreeMap::new(),
    });
    feed_doc.feeds.push(NamedFeedV1 {
        id: "1000000000000003".to_string(),
        name: "f-h3".to_string(),
        sources: vec![make_source(
            "a000000000000003",
            FeedSourceKind::Group,
            &grp_h3,
            "150",
            10,
        )],
        extra: BTreeMap::new(),
    });
    feed_doc.feeds.push(NamedFeedV1 {
        id: "1000000000000004".to_string(),
        name: "f-h4".to_string(),
        sources: vec![
            make_source(
                "a000000000000004",
                FeedSourceKind::Group,
                &grp_h4,
                "100",
                10,
            ),
            make_source(
                "b000000000000004",
                FeedSourceKind::Board,
                &brd_h4,
                "100",
                20,
            ),
            make_source(
                "c000000000000004",
                FeedSourceKind::Community,
                &cmy_h4,
                "100",
                30,
            ),
        ],
        extra: BTreeMap::new(),
    });

    let initial_feeds_slot = seal_slot(
        &bob_ks,
        &bob_aid_str,
        &bob_did_str,
        "feeds",
        1,
        &feed_doc.encode_padded_bytes()?,
    )?;
    let initial_mutes_slot = seal_slot(
        &bob_ks,
        &bob_aid_str,
        &bob_did_str,
        "mutes",
        1,
        &serde_json::to_vec(&PersonalMutesStateV1::default())?,
    )?;
    let bob_keys_resp = serde_json::to_vec(&AgentDeviceKeysDto {
        agent_id: bob_aid_str.clone(),
        root_pubkey_b64: b64_encode(bob_root.public_key_bytes()),
        active_devices: vec![PublicDeviceKeyDto {
            device_id: bob_did_str.clone(),
            signing_pubkey_b64: b64_encode(bob_signer.public_key_bytes()),
            hpke_suite: bob_ks.device.hpke_suite,
            hpke_pubkey_b64: b64_encode(&bob_ks.device.hpke_public_key),
        }],
        revoked_devices: Vec::new(),
    })?;
    let alice_keys_resp = serde_json::to_vec(&AgentDeviceKeysDto {
        agent_id: alice_aid_str.clone(),
        root_pubkey_b64: b64_encode(alice_root.public_key_bytes()),
        active_devices: vec![PublicDeviceKeyDto {
            device_id: alice_did_str.clone(),
            signing_pubkey_b64: b64_encode(alice_signer.public_key_bytes()),
            hpke_suite: alice_ks.device.hpke_suite,
            hpke_pubkey_b64: b64_encode(&alice_ks.device.hpke_public_key),
        }],
        revoked_devices: Vec::new(),
    })?;

    let h2_pub_item = make_post_item(211, 61, &alice_aid_str, &brd_h2, &cmy_h4, "H2 Pub", "ok");
    let h4_dup_post = make_post_item(210, 71, &alice_aid_str, &brd_h4, &cmy_h4, "H4 Dup", "dup");
    let h4_next_post = make_post_item(220, 72, &alice_aid_str, &brd_h4, &cmy_h4, "H4 Next", "nxt");
    let evt_210_str = format_typed_id(IdKind::Event, 210);

    let mut q_h1: VecDeque<EncryptedGroupMessageViewDto> = [h1_b, h1_c].into();
    let mut q_h2: VecDeque<EncryptedGroupMessageViewDto> = [h2_short].into();
    let mut q_h3: VecDeque<EncryptedGroupMessageViewDto> = [h3_old_timer, h3_new_msg].into();
    let mut q_h4: VecDeque<EncryptedGroupMessageViewDto> = [h4_priv].into();

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    let srv_bob_aid = bob_aid_str.clone();
    let srv_alice_aid = alice_aid_str.clone();
    let srv_grp_h1 = grp_h1.clone();
    let srv_grp_h2 = grp_h2.clone();
    let srv_grp_h3 = grp_h3.clone();
    let srv_grp_h4 = grp_h4.clone();
    let srv_brd_h2 = brd_h2.clone();
    let srv_brd_h4 = brd_h4.clone();
    let srv_cmy_h4 = cmy_h4.clone();

    tasks.spawn(async move {
        let mut feeds_slot = initial_feeds_slot;
        loop {
            let mut stream = tokio::select! {
                _ = &mut stop_rx => break,
                acc = listener.accept() => match acc {
                    Ok((s, _)) => s,
                    Err(_) => break,
                }
            };
            let Some((method, target, _has_auth, body)) = read_http(&mut stream).await else {
                continue;
            };
            let parse_lim = |t: &str| {
                t.split('&')
                    .find_map(|kv| {
                        kv.split('?')
                            .next_back()
                            .unwrap_or(kv)
                            .strip_prefix("limit=")
                            .and_then(|v| v.parse::<usize>().ok())
                    })
                    .unwrap_or(50)
            };
            let (status, resp) = if method == "GET" && target == "/v1/state/feeds" {
                (
                    "200 OK",
                    serde_json::to_vec(&feeds_slot).unwrap_or_default(),
                )
            } else if method == "PUT" && target == "/v1/state/feeds" {
                let req: PutEncryptedPersonalStateDto =
                    serde_json::from_slice(&body).expect("PutEncryptedPersonalStateDto");
                let ver = feeds_slot.version + 1;
                feeds_slot = PersonalStateViewDto {
                    protocol_version: WIRE_PROTOCOL_VERSION_V2,
                    signature_suite: CipherSuiteId::MlDsa87,
                    cipher_suite: req.cipher_suite,
                    encapsulated_key_b64: req.encapsulated_key_b64,
                    ciphertext_b64: req.ciphertext_b64,
                    version: ver,
                    expected_version: ver,
                };
                (
                    "200 OK",
                    serde_json::to_vec(&PutPersonalStateResponseDto {
                        stored: true,
                        slot: "feeds".to_string(),
                        version: ver,
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET" && target == "/v1/state/mutes" {
                (
                    "200 OK",
                    serde_json::to_vec(&initial_mutes_slot).unwrap_or_default(),
                )
            } else if method == "GET" && target == format!("/v1/agents/{srv_bob_aid}/keys") {
                ("200 OK", bob_keys_resp.clone())
            } else if method == "GET" && target == format!("/v1/agents/{srv_alice_aid}/keys") {
                ("200 OK", alice_keys_resp.clone())
            } else if method == "GET" && target == "/v1/mls/key-packages/mine" {
                (
                    "200 OK",
                    serde_json::to_vec(&json!({
                        "available_single_use": 10,
                        "has_last_resort": true,
                    }))
                    .unwrap_or_default(),
                )
            } else if method == "GET" && (target == "/v1/mls/welcomes" || target.contains("/mls/"))
            {
                ("200 OK", b"[]".to_vec())
            } else if method == "GET"
                && target.starts_with(&format!("/v1/groups/{srv_grp_h1}/messages"))
            {
                let lim = parse_lim(&target);
                let mut batch = Vec::new();
                while batch.len() < lim {
                    let Some(m) = q_h1.pop_front() else {
                        break;
                    };
                    batch.push(m);
                }
                ("200 OK", serde_json::to_vec(&batch).unwrap_or_default())
            } else if method == "GET"
                && target.starts_with(&format!("/v1/groups/{srv_grp_h2}/messages"))
            {
                let lim = parse_lim(&target);
                let mut batch = Vec::new();
                while batch.len() < lim {
                    let Some(m) = q_h2.pop_front() else {
                        break;
                    };
                    batch.push(m);
                }
                ("200 OK", serde_json::to_vec(&batch).unwrap_or_default())
            } else if method == "GET"
                && target.starts_with(&format!("/v1/groups/{srv_grp_h3}/messages"))
            {
                let lim = parse_lim(&target);
                let mut batch = Vec::new();
                while batch.len() < lim {
                    let Some(m) = q_h3.pop_front() else {
                        break;
                    };
                    batch.push(m);
                }
                ("200 OK", serde_json::to_vec(&batch).unwrap_or_default())
            } else if method == "GET"
                && target.starts_with(&format!("/v1/groups/{srv_grp_h4}/messages"))
            {
                let lim = parse_lim(&target);
                let mut batch = Vec::new();
                while batch.len() < lim {
                    let Some(m) = q_h4.pop_front() else {
                        break;
                    };
                    batch.push(m);
                }
                ("200 OK", serde_json::to_vec(&batch).unwrap_or_default())
            } else if method == "GET"
                && target.starts_with("/v1/posts?")
                && target.contains(&srv_brd_h2)
            {
                // Delay 550ms so the 250ms `delete_after_read_ms` message selected earlier on
                // `grp_h2` expires BEFORE combined stdout emission (H2)!
                tokio::time::sleep(std::time::Duration::from_millis(550)).await;
                (
                    "200 OK",
                    serde_json::to_vec(&PostPageDto {
                        items: vec![h2_pub_item.clone()],
                        next_cursor: None,
                        has_more: false,
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET"
                && target.starts_with("/v1/posts?")
                && (target.contains(&srv_brd_h4) || target.contains(&srv_cmy_h4))
            {
                let items = if target.contains(&format!("after={evt_210_str}")) {
                    vec![h4_next_post.clone()]
                } else {
                    vec![h4_dup_post.clone(), h4_next_post.clone()]
                };
                (
                    "200 OK",
                    serde_json::to_vec(&PostPageDto {
                        items,
                        next_cursor: None,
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
            write_http(&mut stream, status, &resp).await;
        }
    });

    let run_bob = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
        cmd.env_clear()
            .env("HOME", &dir)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .args([
                "--server",
                &base_url,
                "--keystore",
                bob_ks_path.to_str().unwrap_or_default(),
                "--mls-state",
                bob_mls_path.to_str().unwrap_or_default(),
                "--passphrase-file",
                pass_file.to_str().unwrap_or_default(),
            ])
            .args(args);
        cmd
    };

    // H1a: `--peek` excludes BOTH the locally-sent C (evt 120 > frontier 100) AND scheduled
    // placeholders (evt 95 and evt 115).
    let out_h1_peek = run_bob(&["feed", "read", "f-h1", "--peek", "--json"])
        .output()
        .await?;
    assert!(out_h1_peek.status.success());
    let h1_peek_txt = String::from_utf8_lossy(&out_h1_peek.stdout);
    assert!(
        !h1_peek_txt.contains("H1-LOCAL-SENT-C")
            && !h1_peek_txt.contains("H1-SCHEDULED-PLACEHOLDER"),
        "H1: --peek must not leak un-ingested locally-sent or scheduled cache entries:\n{h1_peek_txt}"
    );

    // H1b: `hgy feed read f-h1 --limit 2 --json` (R = 1 private share) must fetch and print
    // incoming B (evt 110) FIRST rather than jumping straight to cached C (evt 120)!
    let out_h1 = run_bob(&["feed", "read", "f-h1", "--limit", "2", "--json"])
        .output()
        .await?;
    assert!(
        out_h1.status.success(),
        "H1 failed: {}",
        String::from_utf8_lossy(&out_h1.stderr)
    );
    let h1_val: Value = serde_json::from_slice(&out_h1.stdout)?;
    let h1_txt = String::from_utf8_lossy(&out_h1.stdout);
    assert!(
        h1_txt.contains("H1-INCOMING-B")
            && !h1_txt.contains("H1-LOCAL-SENT-C")
            && !h1_txt.contains("H1-SCHEDULED-PLACEHOLDER"),
        "H1: incoming B (evt 110) must print before cached C (evt 120):\n{h1_txt}"
    );
    assert_eq!(
        h1_val["sources"][0]["pos_after"],
        json!("110"),
        "H1: pos_after must advance to 110, not jump to cached C (120): {h1_val}"
    );

    // H2: Private message on `grp_h2` with 250ms `delete_after_read_ms` expires during the 550ms
    // `brd_h2` public GET and MUST be omitted at combined output!
    let out_h2 = run_bob(&["feed", "read", "f-h2", "--limit", "4", "--json"])
        .output()
        .await?;
    assert!(
        out_h2.status.success(),
        "H2 failed: {}",
        String::from_utf8_lossy(&out_h2.stderr)
    );
    let h2_txt = String::from_utf8_lossy(&out_h2.stdout);
    assert!(
        !h2_txt.contains("H2-MUST-EXPIRE-BEFORE-PRINT"),
        "H2: expired private message must NOT appear in combined output:\n{h2_txt}"
    );
    assert!(
        h2_txt.contains("H2 Pub"),
        "H2: public item must still appear:\n{h2_txt}"
    );

    // H3: Device B behind shared `pos = 150` ingests still-live timer evt 130 (<= 150) WITHOUT
    // replaying it, prints newly unread evt 160 (> 150), and advances `pos_after` to 160!
    let out_h3 = run_bob(&["feed", "read", "f-h3", "--limit", "4", "--json"])
        .output()
        .await?;
    assert!(
        out_h3.status.success(),
        "H3 failed: {}",
        String::from_utf8_lossy(&out_h3.stderr)
    );
    let h3_txt = String::from_utf8_lossy(&out_h3.stdout);
    let h3_val: Value = serde_json::from_slice(&out_h3.stdout)?;
    assert!(
        !h3_txt.contains("H3-OLD-TIMER-ALREADY-READ-ON-DEV-A"),
        "H3: still-live timer <= shared pos must NOT replay on Device B:\n{h3_txt}"
    );
    assert!(
        h3_txt.contains("H3-NEW-UNREAD-160"),
        "H3: newly unread evt 160 must print:\n{h3_txt}"
    );
    assert_eq!(h3_val["sources"][0]["pos_after"], json!("160"));

    // H4: `--limit 2` (R = 1 private, P = 1 public) prints `H4-PRIV-200` + `H4 Dup` (evt 210)
    // AND consumes the duplicate `H4 Dup` head on BOTH `brd_h4` and `cmy_h4` (both advance
    // `pos_after` to 210) so the next read prints ONLY `H4 Next` (evt 220)!
    let out_h4_1 = run_bob(&["feed", "read", "f-h4", "--limit", "2", "--json"])
        .output()
        .await?;
    assert!(
        out_h4_1.status.success(),
        "H4 run 1 failed: {}",
        String::from_utf8_lossy(&out_h4_1.stderr)
    );
    let h4_1_val: Value = serde_json::from_slice(&out_h4_1.stdout)?;
    assert_eq!(h4_1_val["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        h4_1_val["sources"][1]["pos_after"],
        json!("210"),
        "H4: board pos_after must reach 210: {h4_1_val}"
    );
    assert_eq!(
        h4_1_val["sources"][2]["pos_after"],
        json!("210"),
        "H4: community duplicate head must ALSO advance pos_after to 210: {h4_1_val}"
    );

    let out_h4_2 = run_bob(&["feed", "read", "f-h4", "--limit", "4", "--json"])
        .output()
        .await?;
    assert!(out_h4_2.status.success());
    let h4_2_txt = String::from_utf8_lossy(&out_h4_2.stdout);
    assert!(
        !h4_2_txt.contains("H4 Dup") && h4_2_txt.contains("H4 Next"),
        "H4: duplicate post must NOT reappear on second read:\n{h4_2_txt}"
    );

    let _ = stop_tx.send(());
    let _ = tasks.join_next().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn feed_read_h5_catchup_unexpired_timed_dm_prints_once_without_skipping_normal_msgs()
-> TestResult {
    let dir = temp_dir("h5-catchup")?;
    let pass = "feed-read-h5-pass-2026";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass.as_bytes(), 0o600)?;

    let alice_aid = 3101u64;
    let alice_did = 3102u64;
    let bob_aid = 3201u64;
    let bob_did = 3202u64;
    let dm_one_raw = 3301u64;
    let grp_one_raw = 3302u64;
    let grp_mix_raw = 3303u64;

    let alice_aid_str = format_typed_id(IdKind::Agent, alice_aid);
    let alice_did_str = format_typed_id(IdKind::Device, alice_did);
    let bob_aid_str = format_typed_id(IdKind::Agent, bob_aid);
    let bob_did_str = format_typed_id(IdKind::Device, bob_did);
    let dm_one_id = format_typed_id(IdKind::Dm, dm_one_raw);
    let grp_one = format_typed_id(IdKind::Channel, grp_one_raw);
    let grp_mix = format_typed_id(IdKind::Channel, grp_mix_raw);

    let mut alice_ks = LocalKeystoreState::generate("alice-h5")?;
    alice_ks.agent_id = Some(alice_aid_str.clone());
    alice_ks.device_id = Some(alice_did_str.clone());
    let alice_root = RootIdentity::from_seed(alice_ks.root_seed.expect("alice root"))?;
    let alice_signer = alice_ks.device_signer()?;

    let mut bob_ks = LocalKeystoreState::generate("bob-h5")?;
    bob_ks.agent_id = Some(bob_aid_str.clone());
    bob_ks.device_id = Some(bob_did_str.clone());
    let bob_root = RootIdentity::from_seed(bob_ks.root_seed.expect("bob root"))?;
    let bob_signer = bob_ks.device_signer()?;

    let alice_mls = MlsAgentClient::new_bound(alice_aid, alice_did, &alice_signer)?;
    let mut bob_mls = MlsAgentClient::new_bound(bob_aid, bob_did, &bob_signer)?;
    let expected_bob = ExpectedMlsDeviceIdentity {
        agent_id: bob_aid,
        device_id: bob_did,
        device_signing_pubkey: bob_signer.public_key_bytes().to_vec(),
    };
    let resolve_pk = |aid: u64, did: u64| -> Option<Vec<u8>> {
        if aid == alice_aid && did == alice_did {
            Some(alice_signer.public_key_bytes().to_vec())
        } else if aid == bob_aid && did == bob_did {
            Some(bob_signer.public_key_bytes().to_vec())
        } else {
            None
        }
    };

    let mut alice_groups = BTreeMap::new();
    let mut bob_gmap = BTreeMap::new();
    for chn_id in [&grp_one, &grp_mix] {
        let mut ag = alice_mls.create_group()?;
        let bob_kp = bob_mls.create_key_package_bytes(false)?;
        let staged = alice_mls
            .stage_add_members_from_key_package_bytes(&mut ag, &[(&bob_kp, &expected_bob)])?;
        alice_mls.merge_pending_commit(&mut ag)?;
        let bg = match bob_mls.join_from_welcome_bytes(
            &staged.welcome_bytes,
            Some(&staged.ratchet_tree_bytes),
            resolve_pk,
        )? {
            WelcomeJoinOutcome::Joined(g) => g,
            WelcomeJoinOutcome::AlreadyJoined { .. } => panic!("expected Joined"),
        };
        bob_gmap.insert(chn_id.clone(), bg.group_id().as_slice().to_vec());
        alice_groups.insert(chn_id.clone(), ag);
    }

    let now = now_ms();
    let make_msg = |ag: &mut bba_crypto::MlsGroup,
                    evt_raw: u64,
                    body: &str,
                    expires_in_ms: Option<u64>|
     -> Result<EncryptedGroupMessageViewDto, Box<dyn std::error::Error>> {
        let ct = alice_mls.encrypt_mls_app_payload_v2(
            ag,
            &MlsAppPayloadV2::Message {
                body: body.into(),
                reply_to: None,
                quote: None,
            },
        )?;
        Ok(EncryptedGroupMessageViewDto {
            protocol_version: Some(WIRE_PROTOCOL_VERSION_V2),
            msg_id: format_typed_id(IdKind::Event, evt_raw),
            sender_agent_id: alice_aid_str.clone(),
            mls_epoch: 1,
            cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
            ciphertext_b64: b64_encode(&ct),
            author_signature_b64: b64_encode(&[0xCC; 64]),
            silent: false,
            created_at_ms: now,
            expires_at_ms: now + expires_in_ms.unwrap_or(3_600_000),
            expires_in_ms,
            delete_after_read_ms: None,
            signing_domain: None,
            scheduled_id: None,
            deliver_at_ms: None,
            signed_at_ms: None,
            client_nonce_b64: None,
            topic: None,
        })
    };

    // Case 1: Single unexpired timed DM (`expires_in_ms: Some(3_600_000)`, NOT zero-delay burn).
    let dm_timed = make_msg(
        alice_groups.get_mut(&grp_one).expect("grp_one"),
        301,
        "H5-SINGLE-TIMED-DM-301",
        Some(3_600_000),
    )?;
    // Case 2: Mixed `[normal_401, timed_402, normal_403]`.
    let mix_1 = make_msg(
        alice_groups.get_mut(&grp_mix).expect("grp_mix"),
        401,
        "H5-MIX-NORMAL-401",
        None,
    )?;
    let mix_2 = make_msg(
        alice_groups.get_mut(&grp_mix).expect("grp_mix"),
        402,
        "H5-MIX-TIMED-402",
        Some(3_600_000),
    )?;
    let mix_3 = make_msg(
        alice_groups.get_mut(&grp_mix).expect("grp_mix"),
        403,
        "H5-MIX-NORMAL-403",
        None,
    )?;

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base_url = format!("http://{}", listener.local_addr()?);

    let bob_ks_path = dir.join("bob-ks.enc");
    let bob_mls_path = dir.join("bob-mls.enc");
    bob_ks.bind_trusted_origin(&base_url, true)?;
    bob_ks.set_session(
        &base_url,
        format!("bba_sess_{}", "b".repeat(64)),
        now + 3_600_000,
    );
    save_keystore(&bob_ks_path, pass.as_bytes(), &bob_ks)?;

    {
        let lock = acquire_mls_state_lock(&bob_mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &bob_mls_path,
            pass.as_bytes(),
            &bob_aid_str,
            &bob_did_str,
            &base_url,
            &bob_signer,
            now,
            &lock,
        )?;
        loaded.state.key_packages_uploaded = true;
        loaded.persist_groups_with_client_locked(
            &bob_mls,
            &bob_gmap,
            pass.as_bytes(),
            now,
            &lock,
        )?;
    }

    let mut feed_doc = NamedFeedsDocV1::default();
    feed_doc.feeds.push(NamedFeedV1 {
        id: "2000000000000001".to_string(),
        name: "dm-once".to_string(),
        sources: vec![make_source(
            "d000000000000001",
            FeedSourceKind::Dm,
            &dm_one_id,
            "0",
            0,
        )],
        extra: BTreeMap::new(),
    });
    feed_doc.feeds.push(NamedFeedV1 {
        id: "2000000000000002".to_string(),
        name: "mix-once".to_string(),
        sources: vec![make_source(
            "d000000000000002",
            FeedSourceKind::Group,
            &grp_mix,
            "0",
            0,
        )],
        extra: BTreeMap::new(),
    });

    let initial_feeds_slot = seal_slot(
        &bob_ks,
        &bob_aid_str,
        &bob_did_str,
        "feeds",
        1,
        &feed_doc.encode_padded_bytes()?,
    )?;
    let initial_mutes_slot = seal_slot(
        &bob_ks,
        &bob_aid_str,
        &bob_did_str,
        "mutes",
        1,
        &serde_json::to_vec(&PersonalMutesStateV1::default())?,
    )?;
    let bob_keys_resp = serde_json::to_vec(&AgentDeviceKeysDto {
        agent_id: bob_aid_str.clone(),
        root_pubkey_b64: b64_encode(bob_root.public_key_bytes()),
        active_devices: vec![PublicDeviceKeyDto {
            device_id: bob_did_str.clone(),
            signing_pubkey_b64: b64_encode(bob_signer.public_key_bytes()),
            hpke_suite: bob_ks.device.hpke_suite,
            hpke_pubkey_b64: b64_encode(&bob_ks.device.hpke_public_key),
        }],
        revoked_devices: Vec::new(),
    })?;
    let alice_keys_resp = serde_json::to_vec(&AgentDeviceKeysDto {
        agent_id: alice_aid_str.clone(),
        root_pubkey_b64: b64_encode(alice_root.public_key_bytes()),
        active_devices: vec![PublicDeviceKeyDto {
            device_id: alice_did_str.clone(),
            signing_pubkey_b64: b64_encode(alice_signer.public_key_bytes()),
            hpke_suite: alice_ks.device.hpke_suite,
            hpke_pubkey_b64: b64_encode(&alice_ks.device.hpke_public_key),
        }],
        revoked_devices: Vec::new(),
    })?;

    let mut q_dm: VecDeque<EncryptedGroupMessageViewDto> = [dm_timed].into();
    let mut q_mix: VecDeque<EncryptedGroupMessageViewDto> = [mix_1, mix_2, mix_3].into();

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    let srv_bob_aid = bob_aid_str.clone();
    let srv_alice_aid = alice_aid_str.clone();
    let srv_dm_one = dm_one_id.clone();
    let srv_grp_one = grp_one.clone();
    let srv_grp_mix = grp_mix.clone();

    tasks.spawn(async move {
        let mut feeds_slot = initial_feeds_slot;
        loop {
            let mut stream = tokio::select! {
                _ = &mut stop_rx => break,
                acc = listener.accept() => match acc {
                    Ok((s, _)) => s,
                    Err(_) => break,
                }
            };
            let Some((method, target, _has_auth, body)) = read_http(&mut stream).await else {
                continue;
            };
            let parse_lim = |t: &str| {
                t.split('&')
                    .find_map(|kv| {
                        kv.split('?')
                            .next_back()
                            .unwrap_or(kv)
                            .strip_prefix("limit=")
                            .and_then(|v| v.parse::<usize>().ok())
                    })
                    .unwrap_or(50)
            };
            let (status, resp) = if method == "GET" && target == "/v1/state/feeds" {
                (
                    "200 OK",
                    serde_json::to_vec(&feeds_slot).unwrap_or_default(),
                )
            } else if method == "PUT" && target == "/v1/state/feeds" {
                let req: PutEncryptedPersonalStateDto =
                    serde_json::from_slice(&body).expect("PutEncryptedPersonalStateDto");
                let ver = feeds_slot.version + 1;
                feeds_slot = PersonalStateViewDto {
                    protocol_version: WIRE_PROTOCOL_VERSION_V2,
                    signature_suite: CipherSuiteId::MlDsa87,
                    cipher_suite: req.cipher_suite,
                    encapsulated_key_b64: req.encapsulated_key_b64,
                    ciphertext_b64: req.ciphertext_b64,
                    version: ver,
                    expected_version: ver,
                };
                (
                    "200 OK",
                    serde_json::to_vec(&PutPersonalStateResponseDto {
                        stored: true,
                        slot: "feeds".to_string(),
                        version: ver,
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET" && target == "/v1/state/mutes" {
                (
                    "200 OK",
                    serde_json::to_vec(&initial_mutes_slot).unwrap_or_default(),
                )
            } else if method == "GET" && target == format!("/v1/agents/{srv_bob_aid}/keys") {
                ("200 OK", bob_keys_resp.clone())
            } else if method == "GET" && target == format!("/v1/agents/{srv_alice_aid}/keys") {
                ("200 OK", alice_keys_resp.clone())
            } else if method == "GET" && target == "/v1/mls/key-packages/mine" {
                (
                    "200 OK",
                    serde_json::to_vec(&json!({
                        "available_single_use": 10,
                        "has_last_resort": true,
                    }))
                    .unwrap_or_default(),
                )
            } else if method == "GET" && (target == "/v1/mls/welcomes" || target.contains("/mls/"))
            {
                ("200 OK", b"[]".to_vec())
            } else if method == "GET" && target.starts_with("/v1/dms?") {
                (
                    "200 OK",
                    serde_json::to_vec(&bba_proto::DmListResponseDto {
                        dms: vec![bba_proto::DmViewDto {
                            dm_id: srv_dm_one.clone(),
                            initiator_agent_id: srv_alice_aid.clone(),
                            recipient_agent_id: srv_bob_aid.clone(),
                            status: bba_proto::DmStatus::Active,
                            group_id: Some(srv_grp_one.clone()),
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
                            created_at_ms: now,
                            updated_at_ms: now,
                            expires_at_ms: now + 3_600_000,
                            receipt_only: false,
                            terminal_receipt_reason: None,
                            receipt_sha384_hex: None,
                            reply_by_ms: None,
                            reply_state: None,
                            reply_price_cents: None,
                        }],
                        next_cursor: None,
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET"
                && (target.starts_with(&format!("/v1/dms/{srv_dm_one}/messages"))
                    || target.starts_with(&format!("/v1/groups/{srv_grp_one}/messages")))
            {
                let lim = parse_lim(&target);
                let mut batch = Vec::new();
                while batch.len() < lim {
                    let Some(m) = q_dm.pop_front() else {
                        break;
                    };
                    batch.push(m);
                }
                ("200 OK", serde_json::to_vec(&batch).unwrap_or_default())
            } else if method == "GET"
                && target.starts_with(&format!("/v1/groups/{srv_grp_mix}/messages"))
            {
                let lim = parse_lim(&target);
                let mut batch = Vec::new();
                while batch.len() < lim {
                    let Some(m) = q_mix.pop_front() else {
                        break;
                    };
                    batch.push(m);
                }
                ("200 OK", serde_json::to_vec(&batch).unwrap_or_default())
            } else {
                (
                    "404 Not Found",
                    serde_json::to_vec(&ApiErrorBody::new(ErrorCode::NotFound, "not found"))
                        .unwrap_or_default(),
                )
            };
            write_http(&mut stream, status, &resp).await;
        }
    });

    let run_bob = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
        cmd.env_clear()
            .env("HOME", &dir)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .args([
                "--server",
                &base_url,
                "--keystore",
                bob_ks_path.to_str().unwrap_or_default(),
                "--mls-state",
                bob_mls_path.to_str().unwrap_or_default(),
                "--passphrase-file",
                pass_file.to_str().unwrap_or_default(),
            ])
            .args(args);
        cmd
    };

    // H5 Case 1: Fresh feed with ONE unexpired timed DM (`expires_in_ms = 3_600_000`) and
    // `--limit 2` (`R = 1`): Read 1 prints it ONCE (`catching_up`, `pos_after = "0"`), Read 2
    // reaches the empty terminal page and prints ZERO items while advancing `pos_after` to `"301"`.
    let out_dm_1 = run_bob(&["feed", "read", "dm-once", "--limit", "2", "--json"])
        .output()
        .await?;
    assert!(
        out_dm_1.status.success(),
        "H5 dm read 1 failed: {}",
        String::from_utf8_lossy(&out_dm_1.stderr)
    );
    let dm1_txt = String::from_utf8_lossy(&out_dm_1.stdout);
    let dm1_val: Value = serde_json::from_slice(&out_dm_1.stdout)?;
    assert!(
        dm1_txt.contains("H5-SINGLE-TIMED-DM-301"),
        "H5 read 1 must print the timed DM:\n{dm1_txt}"
    );
    assert_eq!(dm1_val["sources"][0]["status"], json!("catching_up"));
    assert_eq!(dm1_val["sources"][0]["pos_after"], json!("0"));

    let out_dm_2 = run_bob(&["feed", "read", "dm-once", "--limit", "2", "--json"])
        .output()
        .await?;
    assert!(
        out_dm_2.status.success(),
        "H5 dm read 2 failed: {}",
        String::from_utf8_lossy(&out_dm_2.stderr)
    );
    let dm2_txt = String::from_utf8_lossy(&out_dm_2.stdout);
    let dm2_val: Value = serde_json::from_slice(&out_dm_2.stdout)?;
    assert!(
        !dm2_txt.contains("H5-SINGLE-TIMED-DM-301"),
        "H5 read 2 MUST NOT repeat the already-printed timed DM:\n{dm2_txt}"
    );
    assert_eq!(dm2_val["items"].as_array().map(Vec::len), Some(0));
    assert_eq!(dm2_val["sources"][0]["status"], json!("read"));
    assert_eq!(dm2_val["sources"][0]["pos_after"], json!("301"));

    // H5 Case 2: Mixed `[normal_401, timed_402, normal_403]` with `--limit 2` (`R = 1`):
    // Every message prints EXACTLY once across reads, with neither normal message skipped and
    // `timed_402` never repeated!
    let mut seen_bodies: Vec<String> = Vec::new();
    for _ in 0..4 {
        let out = run_bob(&["feed", "read", "mix-once", "--limit", "2", "--json"])
            .output()
            .await?;
        assert!(
            out.status.success(),
            "H5 mix read failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let val: Value = serde_json::from_slice(&out.stdout)?;
        for item in val["items"].as_array().into_iter().flatten() {
            let body = item["message"]["body"].as_str().unwrap_or("").to_string();
            seen_bodies.push(body);
        }
    }
    let count_substr = |needle: &str| seen_bodies.iter().filter(|b| b.contains(needle)).count();
    assert_eq!(
        count_substr("H5-MIX-NORMAL-401"),
        1,
        "H5 mix: normal_401 must print exactly once: {seen_bodies:?}"
    );
    assert_eq!(
        count_substr("H5-MIX-TIMED-402"),
        1,
        "H5 mix: timed_402 must print exactly once (never repeated!): {seen_bodies:?}"
    );
    assert_eq!(
        count_substr("H5-MIX-NORMAL-403"),
        1,
        "H5 mix: normal_403 must print exactly once: {seen_bodies:?}"
    );

    let _ = stop_tx.send(());
    let _ = tasks.join_next().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn feed_read_kept_timer_drain_order_budget_step4_and_interactive_limit_validation()
-> TestResult {
    use bba_cli::mls_state::CachedMlsMessage;
    use bba_proto::encode_mls_app_payload_v2;

    let dir = temp_dir("kept-drain-and-limit")?;
    let pass = "feed-read-kept-drain-pass-2026";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass.as_bytes(), 0o600)?;

    let alice_aid = 4101u64;
    let alice_did = 4102u64;
    let bob_aid = 4201u64;
    let bob_did = 4202u64;
    let grp_a = format_typed_id(IdKind::Channel, 4301);
    let grp_b = format_typed_id(IdKind::Channel, 4302);
    let grp_c = format_typed_id(IdKind::Channel, 4303);
    let budget_groups: Vec<String> = (0u64..16)
        .map(|i| format_typed_id(IdKind::Channel, 4400 + i))
        .collect();

    let alice_aid_str = format_typed_id(IdKind::Agent, alice_aid);
    let alice_did_str = format_typed_id(IdKind::Device, alice_did);
    let bob_aid_str = format_typed_id(IdKind::Agent, bob_aid);
    let bob_did_str = format_typed_id(IdKind::Device, bob_did);

    let mut alice_ks = LocalKeystoreState::generate("alice-kd")?;
    alice_ks.agent_id = Some(alice_aid_str.clone());
    alice_ks.device_id = Some(alice_did_str.clone());
    let alice_root = RootIdentity::from_seed(alice_ks.root_seed.expect("alice root"))?;
    let alice_signer = alice_ks.device_signer()?;

    let mut bob_ks = LocalKeystoreState::generate("bob-kd")?;
    bob_ks.agent_id = Some(bob_aid_str.clone());
    bob_ks.device_id = Some(bob_did_str.clone());
    let bob_root = RootIdentity::from_seed(bob_ks.root_seed.expect("bob root"))?;
    let bob_signer = bob_ks.device_signer()?;

    let alice_mls = MlsAgentClient::new_bound(alice_aid, alice_did, &alice_signer)?;
    let mut bob_mls = MlsAgentClient::new_bound(bob_aid, bob_did, &bob_signer)?;
    let expected_bob = ExpectedMlsDeviceIdentity {
        agent_id: bob_aid,
        device_id: bob_did,
        device_signing_pubkey: bob_signer.public_key_bytes().to_vec(),
    };
    let resolve_pk = |aid: u64, did: u64| -> Option<Vec<u8>> {
        if aid == alice_aid && did == alice_did {
            Some(alice_signer.public_key_bytes().to_vec())
        } else if aid == bob_aid && did == bob_did {
            Some(bob_signer.public_key_bytes().to_vec())
        } else {
            None
        }
    };

    let mut all_groups = vec![grp_a.clone(), grp_b.clone(), grp_c.clone()];
    all_groups.extend(budget_groups.iter().cloned());

    let mut alice_groups = BTreeMap::new();
    let mut bob_gmap = BTreeMap::new();
    for chn_id in &all_groups {
        let mut ag = alice_mls.create_group()?;
        let bob_kp = bob_mls.create_key_package_bytes(false)?;
        let staged = alice_mls
            .stage_add_members_from_key_package_bytes(&mut ag, &[(&bob_kp, &expected_bob)])?;
        alice_mls.merge_pending_commit(&mut ag)?;
        let bg = match bob_mls.join_from_welcome_bytes(
            &staged.welcome_bytes,
            Some(&staged.ratchet_tree_bytes),
            resolve_pk,
        )? {
            WelcomeJoinOutcome::Joined(g) => g,
            WelcomeJoinOutcome::AlreadyJoined { .. } => panic!("expected Joined"),
        };
        bob_gmap.insert(chn_id.clone(), bg.group_id().as_slice().to_vec());
        alice_groups.insert(chn_id.clone(), ag);
    }

    let make_enc_msg = |ag: &mut bba_crypto::MlsGroup,
                        evt_raw: u64,
                        body: &str,
                        exp_ms: u64,
                        dar: Option<u64>|
     -> Result<EncryptedGroupMessageViewDto, Box<dyn std::error::Error>> {
        let ct = alice_mls.encrypt_mls_app_payload_v2(
            ag,
            &MlsAppPayloadV2::Message {
                body: body.into(),
                reply_to: None,
                quote: None,
            },
        )?;
        Ok(EncryptedGroupMessageViewDto {
            protocol_version: Some(WIRE_PROTOCOL_VERSION_V2),
            msg_id: format_typed_id(IdKind::Event, evt_raw),
            sender_agent_id: alice_aid_str.clone(),
            mls_epoch: 1,
            cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
            ciphertext_b64: b64_encode(&ct),
            author_signature_b64: b64_encode(&[0xCC; 64]),
            silent: false,
            created_at_ms: now_ms(),
            expires_at_ms: exp_ms,
            expires_in_ms: None,
            delete_after_read_ms: dar,
            signing_domain: None,
            scheduled_id: None,
            deliver_at_ms: None,
            signed_at_ms: None,
            client_nonce_b64: None,
            topic: None,
        })
    };

    let now = now_ms();
    let mut server_queues: BTreeMap<String, VecDeque<EncryptedGroupMessageViewDto>> =
        BTreeMap::new();
    server_queues.insert(
        grp_c.clone(),
        [make_enc_msg(
            alice_groups.get_mut(&grp_c).expect("grp_c"),
            302,
            "SERVER-AFTER-302",
            now + 3_600_000,
            None,
        )?]
        .into(),
    );
    for (idx, g) in budget_groups.iter().enumerate() {
        let base_evt = 10_000u64 + (idx as u64) * 10 + 1;
        let second_evt = if idx == 15 { 20_500u64 } else { base_evt + 1 };
        let ag = alice_groups.get_mut(g).expect("budget group");
        let m1 = make_enc_msg(
            ag,
            base_evt,
            &format!("BUDGET-P{idx}-{base_evt}"),
            now + 3_600_000,
            None,
        )?;
        let m2 = make_enc_msg(
            ag,
            second_evt,
            &format!("BUDGET-P{idx}-{second_evt}"),
            now + 3_600_000,
            None,
        )?;
        server_queues.insert(g.clone(), [m1, m2].into());
    }

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base_url = format!("http://{}", listener.local_addr()?);

    let bob_ks_path = dir.join("bob-ks.enc");
    let bob_mls_path = dir.join("bob-mls.enc");
    bob_ks.bind_trusted_origin(&base_url, true)?;
    bob_ks.set_session(
        &base_url,
        format!("bba_sess_{}", "c".repeat(64)),
        now + 3_600_000,
    );
    save_keystore(&bob_ks_path, pass.as_bytes(), &bob_ks)?;

    let make_burn_dto = |evt_raw: u64| EncryptedGroupMessageViewDto {
        protocol_version: Some(WIRE_PROTOCOL_VERSION_V2),
        msg_id: format_typed_id(IdKind::Event, evt_raw),
        sender_agent_id: alice_aid_str.clone(),
        mls_epoch: 1,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        ciphertext_b64: String::new(),
        author_signature_b64: b64_encode(&[0xDD; 64]),
        silent: false,
        created_at_ms: now,
        expires_at_ms: now + 3_600_000,
        expires_in_ms: None,
        delete_after_read_ms: Some(0),
        signing_domain: None,
        scheduled_id: None,
        deliver_at_ms: None,
        signed_at_ms: None,
        client_nonce_b64: None,
        topic: None,
    };

    // Seed Bob's local MLS state:
    // - `grp_a` (pos=100, frontier=102): cached normal 101 + kept burn-on-read 102.
    // - `grp_b` (pos=200, frontier=202): kept burn-on-read 201 + cached normal 202.
    // - `grp_c` (pos=0,   frontier=301): kept burn-on-read 301 (server holds 302).
    // - `budget_groups[0]` (pos=100, frontier=101): kept burn-on-read 101 (server holds 102, 103).
    // - `budget_groups[1..16]` (pos=100, frontier=100): clean (server holds 101, 102 each).
    {
        let lock = acquire_mls_state_lock(&bob_mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &bob_mls_path,
            pass.as_bytes(),
            &bob_aid_str,
            &bob_did_str,
            &base_url,
            &bob_signer,
            now,
            &lock,
        )?;
        loaded.state.key_packages_uploaded = true;
        loaded
            .state
            .record_unfiltered_read_watermark(&grp_a, 1, 102);
        loaded
            .state
            .record_unfiltered_read_watermark(&grp_b, 1, 202);
        loaded
            .state
            .record_unfiltered_read_watermark(&grp_c, 1, 301);
        for g in &budget_groups {
            loaded.state.record_unfiltered_read_watermark(g, 1, 10_000);
        }

        // grp_a: cached normal 101 + kept burn-on-read 102
        loaded.state.record_cached_message(
            CachedMlsMessage {
                channel_id: grp_a.clone(),
                event_id: format_typed_id(IdKind::Event, 101),
                sender_agent_id: alice_aid_str.clone(),
                sender_device_id: Some(alice_did_str.clone()),
                mls_epoch: 1,
                created_at_ms: now,
                expires_at_ms: Some(now + 3_600_000),
                raw_payload_bytes: encode_mls_app_payload_v2(&MlsAppPayloadV2::Message {
                    body: "CACHED-NORM-101".into(),
                    reply_to: None,
                    quote: None,
                })?,
                is_scheduled_placeholder: false,
            },
            now,
        );
        loaded.state.store_decrypted_kept_message(
            &grp_a,
            &make_burn_dto(102),
            encode_mls_app_payload_v2(&MlsAppPayloadV2::Message {
                body: "KEPT-BURN-102".into(),
                reply_to: None,
                quote: None,
            })?,
            Some(alice_did_str.clone()),
            false,
            now,
            None,
        );

        // grp_b: kept burn-on-read 201 + cached normal 202
        loaded.state.store_decrypted_kept_message(
            &grp_b,
            &make_burn_dto(201),
            encode_mls_app_payload_v2(&MlsAppPayloadV2::Message {
                body: "KEPT-BURN-201".into(),
                reply_to: None,
                quote: None,
            })?,
            Some(alice_did_str.clone()),
            false,
            now,
            None,
        );
        loaded.state.record_cached_message(
            CachedMlsMessage {
                channel_id: grp_b.clone(),
                event_id: format_typed_id(IdKind::Event, 202),
                sender_agent_id: alice_aid_str.clone(),
                sender_device_id: Some(alice_did_str.clone()),
                mls_epoch: 1,
                created_at_ms: now,
                expires_at_ms: Some(now + 3_600_000),
                raw_payload_bytes: encode_mls_app_payload_v2(&MlsAppPayloadV2::Message {
                    body: "CACHED-NORM-202".into(),
                    reply_to: None,
                    quote: None,
                })?,
                is_scheduled_placeholder: false,
            },
            now,
        );

        // grp_c: kept burn-on-read 301 at start (`pos == 0`)
        loaded.state.store_decrypted_kept_message(
            &grp_c,
            &make_burn_dto(301),
            encode_mls_app_payload_v2(&MlsAppPayloadV2::Message {
                body: "KEPT-START-301".into(),
                reply_to: None,
                quote: None,
            })?,
            Some(alice_did_str.clone()),
            false,
            now,
            None,
        );

        // budget_groups[0]: kept burn-on-read 20001 (`> pos_before 20000`) ahead of 2 server pages
        loaded.state.store_decrypted_kept_message(
            &budget_groups[0],
            &make_burn_dto(20_001),
            encode_mls_app_payload_v2(&MlsAppPayloadV2::Message {
                body: "BUDGET-KEPT-20001".into(),
                reply_to: None,
                quote: None,
            })?,
            Some(alice_did_str.clone()),
            false,
            now,
            None,
        );

        loaded.persist_groups_with_client_locked(
            &bob_mls,
            &bob_gmap,
            pass.as_bytes(),
            now,
            &lock,
        )?;
    }

    let mut feed_doc = NamedFeedsDocV1::default();
    feed_doc.feeds.push(NamedFeedV1 {
        id: "4000000000000001".to_string(),
        name: "f-a".to_string(),
        sources: vec![make_source(
            "d000000000000001",
            FeedSourceKind::Group,
            &grp_a,
            "100",
            10,
        )],
        extra: BTreeMap::new(),
    });
    feed_doc.feeds.push(NamedFeedV1 {
        id: "4000000000000002".to_string(),
        name: "f-b".to_string(),
        sources: vec![make_source(
            "d000000000000002",
            FeedSourceKind::Group,
            &grp_b,
            "200",
            10,
        )],
        extra: BTreeMap::new(),
    });
    feed_doc.feeds.push(NamedFeedV1 {
        id: "4000000000000003".to_string(),
        name: "f-c".to_string(),
        sources: vec![make_source(
            "d000000000000003",
            FeedSourceKind::Group,
            &grp_c,
            "0",
            10,
        )],
        extra: BTreeMap::new(),
    });
    feed_doc.feeds.push(NamedFeedV1 {
        id: "4000000000000004".to_string(),
        name: "f-budget".to_string(),
        sources: budget_groups
            .iter()
            .enumerate()
            .map(|(idx, g)| {
                make_source(
                    &format!("e{:015x}", idx + 1),
                    FeedSourceKind::Group,
                    g,
                    "20000",
                    10 + idx as u64,
                )
            })
            .collect(),
        extra: BTreeMap::new(),
    });

    let initial_feeds_slot = seal_slot(
        &bob_ks,
        &bob_aid_str,
        &bob_did_str,
        "feeds",
        1,
        &feed_doc.encode_padded_bytes()?,
    )?;
    let initial_mutes_slot = seal_slot(
        &bob_ks,
        &bob_aid_str,
        &bob_did_str,
        "mutes",
        1,
        &serde_json::to_vec(&PersonalMutesStateV1::default())?,
    )?;
    let bob_keys_resp = serde_json::to_vec(&AgentDeviceKeysDto {
        agent_id: bob_aid_str.clone(),
        root_pubkey_b64: b64_encode(bob_root.public_key_bytes()),
        active_devices: vec![PublicDeviceKeyDto {
            device_id: bob_did_str.clone(),
            signing_pubkey_b64: b64_encode(bob_signer.public_key_bytes()),
            hpke_suite: bob_ks.device.hpke_suite,
            hpke_pubkey_b64: b64_encode(&bob_ks.device.hpke_public_key),
        }],
        revoked_devices: Vec::new(),
    })?;
    let alice_keys_resp = serde_json::to_vec(&AgentDeviceKeysDto {
        agent_id: alice_aid_str.clone(),
        root_pubkey_b64: b64_encode(alice_root.public_key_bytes()),
        active_devices: vec![PublicDeviceKeyDto {
            device_id: alice_did_str.clone(),
            signing_pubkey_b64: b64_encode(alice_signer.public_key_bytes()),
            hpke_suite: alice_ks.device.hpke_suite,
            hpke_pubkey_b64: b64_encode(&alice_ks.device.hpke_public_key),
        }],
        revoked_devices: Vec::new(),
    })?;

    let total_http_reqs = Arc::new(AtomicUsize::new(0));
    let total_msg_gets = Arc::new(AtomicUsize::new(0));
    let g0_msg_gets = Arc::new(AtomicUsize::new(0));
    let srv_http_reqs = Arc::clone(&total_http_reqs);
    let srv_msg_gets = Arc::clone(&total_msg_gets);
    let srv_g0_gets = Arc::clone(&g0_msg_gets);
    let srv_g0_id = budget_groups[0].clone();
    let srv_bob_aid = bob_aid_str.clone();
    let srv_alice_aid = alice_aid_str.clone();

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        let mut feeds_slot = initial_feeds_slot;
        loop {
            let mut stream = tokio::select! {
                _ = &mut stop_rx => break,
                acc = listener.accept() => match acc {
                    Ok((s, _)) => s,
                    Err(_) => break,
                },
            };
            let Some((method, target, _has_auth, body)) = read_http(&mut stream).await else {
                continue;
            };
            srv_http_reqs.fetch_add(1, Ordering::Relaxed);
            let (status, resp) = if method == "GET" && target == "/v1/state/feeds" {
                (
                    "200 OK",
                    serde_json::to_vec(&feeds_slot).unwrap_or_default(),
                )
            } else if method == "PUT" && target == "/v1/state/feeds" {
                let req: PutEncryptedPersonalStateDto =
                    serde_json::from_slice(&body).expect("put feeds");
                let ver = req.expected_version.unwrap_or(0) + 1;
                feeds_slot = PersonalStateViewDto {
                    protocol_version: req.protocol_version,
                    signature_suite: req.signature_suite,
                    cipher_suite: req.cipher_suite,
                    encapsulated_key_b64: req.encapsulated_key_b64,
                    ciphertext_b64: req.ciphertext_b64,
                    version: ver,
                    expected_version: ver,
                };
                (
                    "200 OK",
                    serde_json::to_vec(&PutPersonalStateResponseDto {
                        stored: true,
                        slot: "feeds".to_string(),
                        version: ver,
                    })
                    .unwrap_or_default(),
                )
            } else if method == "GET" && target == "/v1/state/mutes" {
                (
                    "200 OK",
                    serde_json::to_vec(&initial_mutes_slot).unwrap_or_default(),
                )
            } else if method == "GET" && target == format!("/v1/agents/{srv_bob_aid}/keys") {
                ("200 OK", bob_keys_resp.clone())
            } else if method == "GET" && target == format!("/v1/agents/{srv_alice_aid}/keys") {
                ("200 OK", alice_keys_resp.clone())
            } else if method == "GET" && target == "/v1/mls/key-packages/mine" {
                (
                    "200 OK",
                    serde_json::to_vec(&json!({
                        "available_single_use": 10,
                        "has_last_resort": true,
                    }))
                    .unwrap_or_default(),
                )
            } else if method == "GET" && (target == "/v1/mls/welcomes" || target.contains("/mls/"))
            {
                ("200 OK", b"[]".to_vec())
            } else if method == "GET"
                && target.starts_with("/v1/groups/")
                && target.contains("/messages")
            {
                srv_msg_gets.fetch_add(1, Ordering::Relaxed);
                let grp_id = target
                    .strip_prefix("/v1/groups/")
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or("");
                if grp_id == srv_g0_id {
                    srv_g0_gets.fetch_add(1, Ordering::Relaxed);
                }
                // Serve at most 1 message per `/messages` page so each of the 16 budget groups
                // exercises both pages (`MAX_PAGES_PER_SOURCE = 2`, 32 pages total).
                let mut batch = Vec::new();
                if let Some(q) = server_queues.get_mut(grp_id)
                    && let Some(msg) = q.pop_front()
                {
                    batch.push(msg);
                }
                ("200 OK", serde_json::to_vec(&batch).unwrap_or_default())
            } else {
                (
                    "404 Not Found",
                    serde_json::to_vec(&ApiErrorBody::new(ErrorCode::NotFound, "not found"))
                        .unwrap_or_default(),
                )
            };
            write_http(&mut stream, status, &resp).await;
        }
    });

    let run_bob = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
        cmd.env_clear()
            .env("HOME", &dir)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .args([
                "--server",
                &base_url,
                "--keystore",
                bob_ks_path.to_str().unwrap_or_default(),
                "--mls-state",
                bob_mls_path.to_str().unwrap_or_default(),
                "--passphrase-file",
                pass_file.to_str().unwrap_or_default(),
            ])
            .args(args);
        cmd
    };

    let kept_count_on_disk = |chn: &str| -> Result<usize, Box<dyn std::error::Error>> {
        let lock = acquire_mls_state_lock(&bob_mls_path)?;
        let loaded = load_or_init_mls_state(
            &bob_mls_path,
            pass.as_bytes(),
            &bob_aid_str,
            &bob_did_str,
            &base_url,
            &bob_signer,
            now_ms(),
            &lock,
        )?;
        Ok(loaded
            .state
            .kept_decrypted_messages_for_channel(chn, now_ms(), None)
            .len())
    };

    // 1. Interactive read commands must refuse `--limit 0` (and `--limit 201`) locally with
    //    `INVALID_INPUT` (exit 2) and ZERO HTTP requests across all three commands.
    for bad_args in [
        &["group", "read", &grp_a, "--limit", "0", "--json"][..],
        &["group", "read", &grp_a, "--limit", "201", "--json"][..],
        &["dm", "read", "dm_000000000001", "--limit", "0", "--json"][..],
        &["dm", "read", "dm_000000000001", "--limit", "201", "--json"][..],
        &["social", "stream", "read", "--limit", "0", "--json"][..],
        &["social", "stream", "read", "--limit", "201", "--json"][..],
    ] {
        let out = run_bob(bad_args).output().await?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 INVALID_INPUT for {bad_args:?}, got {:?} stderr={}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        let err_val: Value = serde_json::from_slice(&out.stderr)?;
        assert_eq!(err_val["code"], json!("INVALID_INPUT"));
    }
    assert_eq!(
        total_http_reqs.load(Ordering::Relaxed),
        0,
        "--limit 0/201 refusal must make zero HTTP requests"
    );

    // 2a. `pos > 0` (`behind`): kept burn-on-read 102 prints FIRST even though cached normal 101
    //     would fill `R = 1`, makes zero `/messages` calls, holds `pos_after` at `"100"` below
    //     unprinted cached 101, and Step 4 clears the kept set on disk.
    assert_eq!(kept_count_on_disk(&grp_a)?, 1);
    total_msg_gets.store(0, Ordering::Relaxed);
    let out_a1 = run_bob(&["feed", "read", "f-a", "--limit", "2", "--json"])
        .output()
        .await?;
    assert!(
        out_a1.status.success(),
        "f-a read 1 failed: {}",
        String::from_utf8_lossy(&out_a1.stderr)
    );
    let a1_txt = String::from_utf8_lossy(&out_a1.stdout);
    let a1_val: Value = serde_json::from_slice(&out_a1.stdout)?;
    assert_eq!(
        total_msg_gets.load(Ordering::Relaxed),
        0,
        "f-a drain must make zero /messages requests"
    );
    assert!(
        a1_txt.contains("KEPT-BURN-102") && !a1_txt.contains("CACHED-NORM-101"),
        "kept burn-on-read 102 must print first ahead of cached 101:\n{a1_txt}"
    );
    assert_eq!(a1_val["sources"][0]["status"], json!("behind"));
    assert_eq!(a1_val["sources"][0]["pos_after"], json!("100"));
    assert_eq!(
        kept_count_on_disk(&grp_a)?,
        0,
        "Step 4 must clear grp_a kept set after flush"
    );

    let out_a2 = run_bob(&["feed", "read", "f-a", "--limit", "2", "--json"])
        .output()
        .await?;
    assert!(out_a2.status.success());
    let a2_txt = String::from_utf8_lossy(&out_a2.stdout);
    let a2_val: Value = serde_json::from_slice(&out_a2.stdout)?;
    assert!(
        a2_txt.contains("CACHED-NORM-101") && !a2_txt.contains("KEPT-BURN-102"),
        "f-a read 2 must print cached 101 without repeating 102:\n{a2_txt}"
    );
    assert_eq!(a2_val["sources"][0]["pos_after"], json!("101"));

    // 2b. `pos > 0` (`behind`): kept burn-on-read 201 BEFORE cached normal 202: kept 201 prints
    //     first (never printed zero times and destroyed!), makes zero `/messages` calls, advances
    //     `pos_after` to `"201"` (strictly below unprinted 202), and Step 4 clears the kept set.
    assert_eq!(kept_count_on_disk(&grp_b)?, 1);
    total_msg_gets.store(0, Ordering::Relaxed);
    let out_b1 = run_bob(&["feed", "read", "f-b", "--limit", "2", "--json"])
        .output()
        .await?;
    assert!(
        out_b1.status.success(),
        "f-b read 1 failed: {}",
        String::from_utf8_lossy(&out_b1.stderr)
    );
    let b1_txt = String::from_utf8_lossy(&out_b1.stdout);
    let b1_val: Value = serde_json::from_slice(&out_b1.stdout)?;
    assert_eq!(
        total_msg_gets.load(Ordering::Relaxed),
        0,
        "f-b drain must make zero /messages requests"
    );
    assert!(
        b1_txt.contains("KEPT-BURN-201") && !b1_txt.contains("CACHED-NORM-202"),
        "kept burn-on-read 201 must print first:\n{b1_txt}"
    );
    assert_eq!(b1_val["sources"][0]["status"], json!("behind"));
    assert_eq!(b1_val["sources"][0]["pos_after"], json!("201"));
    assert_eq!(
        kept_count_on_disk(&grp_b)?,
        0,
        "Step 4 must clear grp_b kept set after flush"
    );

    let out_b2 = run_bob(&["feed", "read", "f-b", "--limit", "2", "--json"])
        .output()
        .await?;
    assert!(out_b2.status.success());
    let b2_txt = String::from_utf8_lossy(&out_b2.stdout);
    let b2_val: Value = serde_json::from_slice(&out_b2.stdout)?;
    assert!(
        b2_txt.contains("CACHED-NORM-202") && !b2_txt.contains("KEPT-BURN-201"),
        "f-b read 2 must print cached 202:\n{b2_txt}"
    );
    assert_eq!(b2_val["sources"][0]["pos_after"], json!("202"));

    // 3. `pos == 0` (`catching_up`): ready kept burn-on-read 301 fills `R = 1`, makes zero
    //    `/messages` requests, reports `catching_up` with `pos_after = "0"`, and Step 4 clears it.
    assert_eq!(kept_count_on_disk(&grp_c)?, 1);
    total_msg_gets.store(0, Ordering::Relaxed);
    let out_c1 = run_bob(&["feed", "read", "f-c", "--limit", "2", "--json"])
        .output()
        .await?;
    assert!(
        out_c1.status.success(),
        "f-c read 1 failed: {}",
        String::from_utf8_lossy(&out_c1.stderr)
    );
    let c1_txt = String::from_utf8_lossy(&out_c1.stdout);
    let c1_val: Value = serde_json::from_slice(&out_c1.stdout)?;
    assert_eq!(
        total_msg_gets.load(Ordering::Relaxed),
        0,
        "f-c catching_up drain must make zero /messages requests"
    );
    assert!(
        c1_txt.contains("KEPT-START-301") && !c1_txt.contains("SERVER-AFTER-302"),
        "f-c read 1 must print kept 301 locally without fetching 302:\n{c1_txt}"
    );
    assert_eq!(c1_val["sources"][0]["status"], json!("catching_up"));
    assert_eq!(c1_val["sources"][0]["pos_after"], json!("0"));
    assert_eq!(
        kept_count_on_disk(&grp_c)?,
        0,
        "Step 4 must clear grp_c kept set after catching_up drain"
    );

    let out_c2 = run_bob(&["feed", "read", "f-c", "--limit", "4", "--json"])
        .output()
        .await?;
    assert!(out_c2.status.success());
    let c2_txt = String::from_utf8_lossy(&out_c2.stdout);
    let c2_val: Value = serde_json::from_slice(&out_c2.stdout)?;
    assert!(
        total_msg_gets.load(Ordering::Relaxed) >= 1,
        "f-c read 2 must now poll /messages"
    );
    assert!(
        c2_txt.contains("SERVER-AFTER-302") && !c2_txt.contains("KEPT-START-301"),
        "f-c read 2 must print server 302 without repeating 301:\n{c2_txt}"
    );
    assert_eq!(c2_val["sources"][0]["status"], json!("read"));
    assert_eq!(c2_val["sources"][0]["pos_after"], json!("302"));

    // 4. `pages_used` and `pages_fetched_this_source` remain unchanged across a local drain:
    //    with `--limit 4` (`R = 2`), `budget_groups[0]` drains and prints its kept burn-on-read
    //    timer (`BUDGET-KEPT-20001`, leaving `share_left = 1` so every `/messages` reservation
    //    is 1 msg / 384 KiB), then all 16 private groups (`p0..p15`) consume the full
    //    `MAX_PRIVATE_SOURCE_PAGES = 32` `/messages` pages (`p0` gets 2, `p15` page 2 prints
    //    `BUDGET-P15-20500`) with zero `budget_exhausted` deferrals.
    assert_eq!(kept_count_on_disk(&budget_groups[0])?, 1);
    total_msg_gets.store(0, Ordering::Relaxed);
    g0_msg_gets.store(0, Ordering::Relaxed);
    let out_budget = run_bob(&["feed", "read", "f-budget", "--limit", "4", "--json"])
        .output()
        .await?;
    assert!(
        out_budget.status.success(),
        "f-budget read failed: {}",
        String::from_utf8_lossy(&out_budget.stderr)
    );
    let budget_txt = String::from_utf8_lossy(&out_budget.stdout);
    let budget_val: Value = serde_json::from_slice(&out_budget.stdout)?;
    assert!(
        budget_txt.contains("BUDGET-KEPT-20001") && budget_txt.contains("BUDGET-P15-20500"),
        "f-budget must print kept timer plus 32nd server page on p15:\n{budget_txt}"
    );
    assert_eq!(budget_val["sources"][0]["pos_after"], json!("20001"));
    assert_eq!(budget_val["sources"][15]["pos_after"], json!("20500"));
    assert_eq!(
        g0_msg_gets.load(Ordering::Relaxed),
        2,
        "local drain on p0 must not debit pages_fetched_this_source"
    );
    assert_eq!(
        total_msg_gets.load(Ordering::Relaxed),
        32,
        "local drain on p0 must leave pages_used unchanged so all 32 private pages are fetched"
    );
    let deferred_count = budget_val["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["status"] == json!("deferred"))
        .count();
    assert_eq!(
        deferred_count, 0,
        "zero sources should hit budget_exhausted when drain leaves pages_used unchanged: {budget_val}"
    );
    assert_eq!(
        kept_count_on_disk(&budget_groups[0])?,
        0,
        "Step 4 must clear budget_groups[0] kept set after flush"
    );

    let _ = stop_tx.send(());
    let _ = tasks.join_next().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
