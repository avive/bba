//! Mock-HTTP tests verifying that `hgy inbox --json` honors client-side `muted_keywords`,
//! `muted_tags`, and `muted_accounts` on opaque PQ-MLS (`mls_channel`) DM and channel items via
//! strictly read-only in-memory OpenMLS decryption:
//! - Default `hgy inbox --json` suppresses keyword-muted and `#tag`-muted MLS items from stdout,
//!   keeps emitted unmuted items strictly lossless ciphertext JSON (zero plaintext in stdout),
//!   leaves persisted OpenMLS group ratchets untouched (verified by decrypting all messages again
//!   in plain text afterwards), and persists suppressed zero-delay (`burned_on_read`) items into
//!   encrypted `0o600` `inbox-filtered-recovery.enc` with zero plaintext on disk.
//! - Live `hgy inbox --json --include-filtered` emits muted MLS items tagged with
//!   `filtered: { suppressed: true, reason: "muted_keyword" | "muted_tag" | "muted_account" }`.
//! - Recovered `burned_on_read` MLS items stay retained after `--json --include-filtered` so a
//!   follow-up plain-text `hgy inbox --include-filtered` decrypts them inside `NonceFence` and
//!   drains recovery.
//! - `--no-filter` skips `/v1/state/mutes` and emits all opaque MLS items unfiltered.
//! - Private-channel `mls_channel` notifications (delivered on the `dm` inbox lane) honor
//!   `muted_accounts` in `--json` mode.
//! - Missing `mls-state.enc` fails open cleanly without losing opaque ciphertext items.

use bba_cli::inbox_recovery::resolve_inbox_recovery_paths;
use bba_cli::keystore::{LocalKeystoreState, save_keystore};
use bba_cli::mls_state::{acquire_mls_state_lock, load_or_init_mls_state, save_mls_state_locked};
use bba_crypto::{
    ExpectedMlsDeviceIdentity, MlsAgentClient, PersonalStateDeviceKey, RootIdentity,
    WelcomeJoinOutcome, seal_multi_device_personal_state,
};
use bba_proto::{
    ApiErrorBody, CipherSuiteId, DmListResponseDto, ErrorCode, IdKind, MlsAppPayloadV1,
    MutedAccountEntry, MutedKeywordEntry, MutedTagEntry, PersonalMutesStateV1,
    PersonalStateViewDto, SealedInboxItemDto, WIRE_PROTOCOL_VERSION_V2, b64_encode,
    encode_mls_app_payload_v1, format_typed_id,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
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
        "hgy-mls-json-mutes-{label}-{}-{nanos}",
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

fn seal_mutes_view(
    bob_ks: &LocalKeystoreState,
    bob_agent_id: &str,
    bob_device_id: &str,
    mutes: &PersonalMutesStateV1,
) -> Result<PersonalStateViewDto, Box<dyn std::error::Error>> {
    let plain = serde_json::to_vec(mutes)?;
    let dev_key = PersonalStateDeviceKey {
        device_id: bob_device_id,
        cipher_suite: bob_ks.device.hpke_suite,
        hpke_pubkey: &bob_ks.device.hpke_public_key,
    };
    let sealed = seal_multi_device_personal_state(
        bob_agent_id,
        "mutes",
        1,
        bob_device_id,
        &[dev_key],
        &plain,
    )?;
    Ok(PersonalStateViewDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        cipher_suite: sealed.cipher_suite,
        encapsulated_key_b64: b64_encode(&sealed.encapsulated_key),
        ciphertext_b64: b64_encode(&sealed.ciphertext),
        version: 1,
        expected_version: 1,
    })
}

fn make_mls_inbox_item(
    event_id: &str,
    lane: &str,
    channel_id: &str,
    created_at_ms: u64,
    expires_at_ms: u64,
    burned_on_read: Option<bool>,
    ct_bytes: &[u8],
) -> SealedInboxItemDto {
    SealedInboxItemDto {
        event_id: event_id.to_string(),
        lane: lane.to_string(),
        silent: false,
        created_at_ms,
        expires_at_ms,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        encapsulated_key_b64: String::new(),
        ciphertext_b64: b64_encode(ct_bytes),
        device_seals: Vec::new(),
        envelope_kind: Some("mls_channel".to_string()),
        context_id: Some(channel_id.to_string()),
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
        burned_on_read,
    }
}

struct MockInboxServerConfig {
    mutes_view: Option<PersonalStateViewDto>,
    inbox_items: Vec<SealedInboxItemDto>,
    burn_on_read_on_first_get: bool,
}

async fn start_mock_inbox_server(
    cfg: MockInboxServerConfig,
) -> Result<(String, oneshot::Sender<()>, JoinSet<Vec<String>>), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let base_url = format!("http://{addr}");
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        let mut seen_paths = Vec::new();
        let not_found_body = serde_json::to_vec(&ApiErrorBody::new(
            ErrorCode::NotFound,
            "not found in mock inbox server",
        ))
        .unwrap_or_default();
        let dms_empty_body = serde_json::to_vec(&DmListResponseDto {
            dms: Vec::new(),
            next_cursor: None,
        })
        .unwrap_or_default();
        let mutes_body = cfg
            .mutes_view
            .as_ref()
            .and_then(|v| serde_json::to_vec(v).ok());
        let mut live_items = cfg.inbox_items;

        loop {
            let accept_res = tokio::select! {
                _ = &mut stop_rx => break,
                res = listener.accept() => res,
            };
            let Ok((mut stream, _)) = accept_res else {
                break;
            };
            let mut reader = BufReader::new(&mut stream);
            let mut req_line = String::new();
            if reader.read_line(&mut req_line).await.unwrap_or(0) == 0 {
                continue;
            }
            let target = req_line.split_whitespace().nth(1).unwrap_or("").to_string();
            loop {
                let mut hdr = String::new();
                if reader.read_line(&mut hdr).await.unwrap_or(0) == 0 || hdr == "\r\n" {
                    break;
                }
            }
            seen_paths.push(target.clone());
            let inbox_reply_buf;
            let (status, body): (&str, &[u8]) = if target == "/v1/state/mutes" {
                match mutes_body.as_deref() {
                    Some(b) => ("200 OK", b),
                    None => ("404 Not Found", &not_found_body),
                }
            } else if target.starts_with("/v1/inbox") {
                let valid_dm_lane = target
                    .split_once('?')
                    .map(|(_, q)| q.split('&').any(|kv| kv == "lane=dm"))
                    .unwrap_or(false);
                if !valid_dm_lane {
                    ("400 Bad Request", &not_found_body)
                } else {
                    inbox_reply_buf =
                        serde_json::to_vec(&live_items).unwrap_or_else(|_| b"[]".to_vec());
                    if cfg.burn_on_read_on_first_get {
                        live_items.retain(|item| item.burned_on_read != Some(true));
                    }
                    ("200 OK", &inbox_reply_buf)
                }
            } else if target.starts_with("/v1/dms") {
                ("200 OK", &dms_empty_body)
            } else {
                ("404 Not Found", &not_found_body)
            };
            let resp_head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(resp_head.as_bytes()).await;
            let _ = stream.write_all(body).await;
            let _ = stream.shutdown().await;
        }
        seen_paths
    });
    Ok((base_url, stop_tx, tasks))
}

async fn run_hgy_inbox(
    home: &Path,
    server_url: &str,
    ks_path: &Path,
    mls_path: &Path,
    pass_file: &Path,
    extra_args: &[&str],
) -> std::io::Result<std::process::Output> {
    let mut args: Vec<String> = vec![
        "--server".into(),
        server_url.into(),
        "--keystore".into(),
        ks_path.to_string_lossy().into_owned(),
        "--mls-state".into(),
        mls_path.to_string_lossy().into_owned(),
        "--passphrase-file".into(),
        pass_file.to_string_lossy().into_owned(),
    ];
    args.extend(extra_args.iter().map(|s| (*s).to_string()));
    Command::new(env!("CARGO_BIN_EXE_hgy"))
        .env("HOME", home)
        .env_remove("HGY_PASSPHRASE")
        .args(&args)
        .output()
        .await
}

#[tokio::test]
async fn inbox_json_applies_keyword_tag_and_account_mutes_to_mls_envelopes()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("mls-json")?;
    let home = dir.join("home");
    fs::create_dir_all(&home)?;
    let ks_path = home.join("keystore.json");
    let mls_path = home.join("mls-state.enc");
    let pass = "mls-json-mutes-test-pass";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass.as_bytes(), 0o600)?;

    let alice_raw = 810_001u64;
    let alice_dev_raw = 820_001u64;
    let bob_raw = 810_002u64;
    let bob_dev_raw = 820_002u64;
    let chn_raw = 830_001u64;
    let alice_id = format_typed_id(IdKind::Agent, alice_raw);
    let bob_id = format_typed_id(IdKind::Agent, bob_raw);
    let bob_dev_id = format_typed_id(IdKind::Device, bob_dev_raw);
    let chn_id = format_typed_id(IdKind::Channel, chn_raw);

    let mut bob_ks = LocalKeystoreState::generate("bob-mls-dev").map_err(std::io::Error::other)?;
    bob_ks.agent_id = Some(bob_id.clone());
    bob_ks.device_id = Some(bob_dev_id.clone());
    let bob_signer = bob_ks.device_signer().map_err(std::io::Error::other)?;
    let bob_sig_pk = bob_signer.public_key_bytes().to_vec();

    // Build a real 2-member PQ-MLS group (Alice + Bob) and encrypt 3 application messages from Alice:
    // 1. clean message
    // 2. keyword-muted message (`Spoiler-Alpha`) marked `burned_on_read = true`
    // 3. inline `#promo` tag-muted message
    let alice_signer = RootIdentity::generate()?;
    let alice_sig_pk = alice_signer.public_key_bytes().to_vec();
    let mut alice_mls = MlsAgentClient::new_bound(alice_raw, alice_dev_raw, &alice_signer)?;
    let mut bob_mls = MlsAgentClient::new_bound(bob_raw, bob_dev_raw, &bob_signer)?;
    let bob_kp = bob_mls.create_key_package_bytes(false)?;

    let mut alice_grp = alice_mls.create_group_for_ds()?;
    let bob_expected = ExpectedMlsDeviceIdentity {
        agent_id: bob_raw,
        device_id: bob_dev_raw,
        device_signing_pubkey: bob_sig_pk.clone(),
    };
    let staged = alice_mls.stage_add_members_from_key_package_bytes(
        &mut alice_grp,
        &[(bob_kp.as_slice(), &bob_expected)],
    )?;
    alice_mls.merge_pending_commit(&mut alice_grp)?;
    let joined_gid = match bob_mls.join_from_welcome_bytes(
        &staged.welcome_bytes,
        Some(&staged.ratchet_tree_bytes),
        |aid, did| {
            if aid == alice_raw && did == alice_dev_raw {
                Some(alice_sig_pk.clone())
            } else if aid == bob_raw && did == bob_dev_raw {
                Some(bob_sig_pk.clone())
            } else {
                None
            }
        },
    )? {
        WelcomeJoinOutcome::Joined(grp) => grp.group_id().as_slice().to_vec(),
        WelcomeJoinOutcome::AlreadyJoined { group_id, .. } => group_id,
    };

    let payload_1 = encode_mls_app_payload_v1(&MlsAppPayloadV1::Message {
        body: "Hello Bob, normal status update.".to_string(),
        reply_to: None,
        quote: None,
    })?;
    let payload_2 = encode_mls_app_payload_v1(&MlsAppPayloadV1::Message {
        body: "Check out Spoiler-Alpha details right now.".to_string(),
        reply_to: None,
        quote: None,
    })?;
    let payload_3 = encode_mls_app_payload_v1(&MlsAppPayloadV1::Message {
        body: "Limited time offer #promo inside.".to_string(),
        reply_to: None,
        quote: None,
    })?;
    let ct_1 = alice_mls.encrypt_application_bytes(&mut alice_grp, &payload_1)?;
    let ct_2 = alice_mls.encrypt_application_bytes(&mut alice_grp, &payload_2)?;
    let ct_3 = alice_mls.encrypt_application_bytes(&mut alice_grp, &payload_3)?;

    let ts = now_ms();
    let far_exp = ts + 86_400_000;
    let evt_1 = format_typed_id(IdKind::Event, 900_001);
    let evt_2 = format_typed_id(IdKind::Event, 900_002);
    let evt_3 = format_typed_id(IdKind::Event, 900_003);

    let dm_items = vec![
        make_mls_inbox_item(&evt_1, "dm", &chn_id, ts, far_exp, None, &ct_1),
        make_mls_inbox_item(&evt_2, "dm", &chn_id, ts + 1, ts + 1, Some(true), &ct_2),
        make_mls_inbox_item(&evt_3, "dm", &chn_id, ts + 2, far_exp, None, &ct_3),
    ];

    let mut kw_tag_mutes = PersonalMutesStateV1::default();
    kw_tag_mutes.muted_keywords.push(MutedKeywordEntry {
        phrase: "spoiler-alpha".to_string(),
        case_sensitive: false,
        created_at_ms: ts,
        expires_at_ms: None,
    });
    kw_tag_mutes.muted_tags.push(MutedTagEntry {
        tag: "promo".to_string(),
        created_at_ms: ts,
        expires_at_ms: None,
    });

    // Helper to bind Bob's keystore & MLS state to a mock server's origin.
    let bind_bob_state = |server_url: &str,
                          target_ks: &Path,
                          target_mls: &Path|
     -> Result<(), Box<dyn std::error::Error>> {
        let mut ks = bob_ks.clone();
        ks.bind_trusted_origin(server_url, true)
            .map_err(std::io::Error::other)?;
        ks.set_session(
            server_url,
            format!("bba_sess_{}", "e".repeat(64)),
            ts + 3_600_000,
        );
        save_keystore(target_ks, pass.as_bytes(), &ks).map_err(std::io::Error::other)?;

        let lock = acquire_mls_state_lock(target_mls).map_err(std::io::Error::other)?;
        let (mut mls_state, _, _) = load_or_init_mls_state(
            target_mls,
            pass.as_bytes(),
            &bob_id,
            &bob_dev_id,
            server_url,
            &bob_signer,
            ts,
        )
        .map_err(std::io::Error::other)?;
        mls_state.key_packages_uploaded = true;
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_id.clone(), joined_gid.clone());
        mls_state
            .sync_from_client(&bob_mls, &gmap)
            .map_err(std::io::Error::other)?;
        save_mls_state_locked(target_mls, pass.as_bytes(), &mut mls_state, &lock)
            .map_err(std::io::Error::other)?;
        drop(lock);
        Ok(())
    };

    // 1. Default `hgy --json inbox --lane dm`: suppresses keyword-muted `evt_2` and `#promo`
    //    tag-muted `evt_3`, emits only unmuted `evt_1` as lossless ciphertext JSON (zero plaintext),
    //    leaves persisted OpenMLS group ratchets untouched (verified in 1b when plain-text
    //    `--include-filtered` decrypts all 3 messages), and retains suppressed `burned_on_read`
    //    `evt_2` in `0o600` encrypted `inbox-filtered-recovery.enc` with zero plaintext on disk.
    {
        let mutes_view = seal_mutes_view(&bob_ks, &bob_id, &bob_dev_id, &kw_tag_mutes)?;
        let (server_url, stop_tx, mut srv_tasks) = start_mock_inbox_server(MockInboxServerConfig {
            mutes_view: Some(mutes_view),
            inbox_items: dm_items.clone(),
            burn_on_read_on_first_get: true,
        })
        .await?;
        bind_bob_state(&server_url, &ks_path, &mls_path)?;

        let out = run_hgy_inbox(
            &home,
            &server_url,
            &ks_path,
            &mls_path,
            &pass_file,
            &["--json", "inbox", "--lane", "dm"],
        )
        .await?;
        assert_eq!(
            out.status.code(),
            Some(0),
            "default --json inbox failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout_str = String::from_utf8_lossy(&out.stdout);
        let stderr_str = String::from_utf8_lossy(&out.stderr);
        assert!(
            !stdout_str.contains("Hello Bob")
                && !stdout_str.contains("Spoiler-Alpha")
                && !stdout_str.contains("#promo"),
            "--json inbox must never emit decrypted MLS plaintext: {stdout_str}"
        );
        let arr: Vec<Value> = serde_json::from_slice(&out.stdout)?;
        assert_eq!(arr.len(), 1, "expected only unmuted evt_1 in JSON: {arr:?}");
        assert_eq!(arr[0]["event_id"].as_str(), Some(evt_1.as_str()));
        assert!(arr[0]["fenced"].is_null());
        assert_eq!(
            arr[0]["ciphertext_b64"].as_str(),
            Some(b64_encode(&ct_1).as_str())
        );
        assert!(
            stderr_str.contains("filtered 2 inbox item(s) locally (2 muted, 0 quality_filter)"),
            "expected 2 muted summary on stderr:\n{stderr_str}"
        );

        let (recovery_path, _) = resolve_inbox_recovery_paths(&ks_path);
        let rec_bytes = fs::read(&recovery_path)?;
        let rec_lossy = String::from_utf8_lossy(&rec_bytes);
        assert!(
            !rec_lossy.contains("Spoiler-Alpha") && !rec_lossy.contains("#promo"),
            "recovery file must store encrypted wire envelopes only, never plaintext"
        );

        // 1b. Burned zero-delay `evt_2` is now gone from the server:
        //     `--json --include-filtered` recovers `evt_2` from encrypted local recovery with
        //     `filtered.reason == "muted_keyword"` and lossless ciphertext WITHOUT draining it, so
        //     a follow-up plain-text `--include-filtered` decrypts `evt_2` inside `NonceFence` and
        //     drains recovery.
        let out_rec_json = run_hgy_inbox(
            &home,
            &server_url,
            &ks_path,
            &mls_path,
            &pass_file,
            &["--json", "inbox", "--lane", "dm", "--include-filtered"],
        )
        .await?;
        assert_eq!(out_rec_json.status.code(), Some(0));
        let rec_json_arr: Vec<Value> = serde_json::from_slice(&out_rec_json.stdout)?;
        let rec_evt2 = rec_json_arr
            .iter()
            .find(|v| v["event_id"].as_str() == Some(evt_2.as_str()));
        assert!(
            rec_evt2.is_some(),
            "burned muted_keyword evt_2 must be recovered in --json --include-filtered: {rec_json_arr:?}"
        );
        if let Some(v2) = rec_evt2 {
            assert_eq!(v2["filtered"]["suppressed"], Value::Bool(true));
            assert_eq!(v2["filtered"]["reason"].as_str(), Some("muted_keyword"));
            assert_eq!(
                v2["ciphertext_b64"].as_str(),
                Some(b64_encode(&ct_2).as_str())
            );
        }
        assert!(
            recovery_path.exists(),
            "--json --include-filtered must keep opaque MLS recovery retained for plain-text decryption"
        );

        let out_rec_txt = run_hgy_inbox(
            &home,
            &server_url,
            &ks_path,
            &mls_path,
            &pass_file,
            &["inbox", "--lane", "dm", "--include-filtered"],
        )
        .await?;
        assert_eq!(
            out_rec_txt.status.code(),
            Some(0),
            "plain-text --include-filtered recovery failed: {}",
            String::from_utf8_lossy(&out_rec_txt.stderr)
        );
        let rec_txt = String::from_utf8_lossy(&out_rec_txt.stdout);
        // Proves both local recovery of burned `evt_2` AND that `--json`'s read-only MLS mute
        // check never persisted advanced OpenMLS ratchets (all 3 messages still decrypt cleanly).
        assert!(
            rec_txt.contains("Hello Bob, normal status update.")
                && rec_txt.contains("[filtered: muted_keyword]")
                && rec_txt.contains("<bba-untrusted-data")
                && rec_txt.contains("Check out Spoiler-Alpha details right now.")
                && rec_txt.contains("[filtered: muted_tag]")
                && rec_txt.contains("Limited time offer #promo inside."),
            "expected all 3 messages (including recovered burned evt_2) to decrypt cleanly:\n{rec_txt}"
        );
        assert!(
            !recovery_path.exists(),
            "plain-text --include-filtered must drain and unlink empty recovery file"
        );

        let _ = stop_tx.send(());
        let _ = srv_tasks.join_next().await;
    }

    // 2. Live `hgy --json inbox --lane dm --include-filtered` annotates muted keyword and tag
    //    items with `filtered.suppressed = true` and exact reasons (`muted_keyword`, `muted_tag`),
    //    while `--no-filter` omits `filtered` and skips `GET /v1/state/mutes`.
    {
        let sub = dir.join("case2");
        fs::create_dir_all(&sub)?;
        let ks2 = sub.join("keystore.json");
        let mls2 = sub.join("mls-state.enc");
        let mutes_view = seal_mutes_view(&bob_ks, &bob_id, &bob_dev_id, &kw_tag_mutes)?;
        let (server_url, stop_tx, mut srv_tasks) = start_mock_inbox_server(MockInboxServerConfig {
            mutes_view: Some(mutes_view),
            inbox_items: dm_items.clone(),
            burn_on_read_on_first_get: false,
        })
        .await?;
        bind_bob_state(&server_url, &ks2, &mls2)?;

        let out_inc = run_hgy_inbox(
            &sub,
            &server_url,
            &ks2,
            &mls2,
            &pass_file,
            &["--json", "inbox", "--lane", "dm", "--include-filtered"],
        )
        .await?;
        assert_eq!(
            out_inc.status.code(),
            Some(0),
            "--json --include-filtered failed: {}",
            String::from_utf8_lossy(&out_inc.stderr)
        );
        let inc_arr: Vec<Value> = serde_json::from_slice(&out_inc.stdout)?;
        assert_eq!(inc_arr.len(), 3, "expected all 3 items: {inc_arr:?}");
        assert!(inc_arr[0].get("filtered").is_none());
        assert_eq!(inc_arr[1]["event_id"].as_str(), Some(evt_2.as_str()));
        assert_eq!(inc_arr[1]["filtered"]["suppressed"], Value::Bool(true));
        assert_eq!(
            inc_arr[1]["filtered"]["reason"].as_str(),
            Some("muted_keyword")
        );
        assert_eq!(inc_arr[2]["event_id"].as_str(), Some(evt_3.as_str()));
        assert_eq!(inc_arr[2]["filtered"]["suppressed"], Value::Bool(true));
        assert_eq!(inc_arr[2]["filtered"]["reason"].as_str(), Some("muted_tag"));

        let out_nf = run_hgy_inbox(
            &sub,
            &server_url,
            &ks2,
            &mls2,
            &pass_file,
            &["--json", "inbox", "--lane", "dm", "--no-filter"],
        )
        .await?;
        assert_eq!(out_nf.status.code(), Some(0));
        let nf_arr: Vec<Value> = serde_json::from_slice(&out_nf.stdout)?;
        assert_eq!(nf_arr.len(), 3);
        assert!(nf_arr.iter().all(|v| v.get("filtered").is_none()));

        // Missing `mls-state.enc` fails open cleanly without dropping ciphertext items.
        let missing_mls = sub.join("does-not-exist-mls-state.enc");
        let out_missing = run_hgy_inbox(
            &sub,
            &server_url,
            &ks2,
            &missing_mls,
            &pass_file,
            &["--json", "inbox", "--lane", "dm"],
        )
        .await?;
        assert_eq!(
            out_missing.status.code(),
            Some(0),
            "missing mls-state.enc must fail open: {}",
            String::from_utf8_lossy(&out_missing.stderr)
        );
        let missing_arr: Vec<Value> = serde_json::from_slice(&out_missing.stdout)?;
        assert_eq!(
            missing_arr.len(),
            3,
            "missing mls-state.enc must pass opaque MLS items through unchanged"
        );

        let _ = stop_tx.send(());
        let seen = match srv_tasks.join_next().await {
            Some(Ok(p)) => p,
            _ => Vec::new(),
        };
        // Expect exactly 2 `/v1/state/mutes` calls (case 2 `--include-filtered` and missing-MLS
        // default run), NOT 3 (`--no-filter` must skip `/v1/state/mutes`).
        let mutes_hits = seen
            .iter()
            .filter(|p| p.as_str() == "/v1/state/mutes")
            .count();
        assert_eq!(
            mutes_hits, 2,
            "expected --no-filter to skip /v1/state/mutes: {seen:?}"
        );
    }

    // 3. Private-channel `mls_channel` notification (delivered on `lane=dm`, matching real
    //    `bba-server` routing) honors `muted_accounts` in `--json` mode: suppressed to `[]` by
    //    default and tagged `filtered.reason == "muted_account"` under `--include-filtered`.
    {
        let sub = dir.join("case3");
        fs::create_dir_all(&sub)?;
        let ks3 = sub.join("keystore.json");
        let mls3 = sub.join("mls-state.enc");

        let mut acct_mutes = PersonalMutesStateV1::default();
        acct_mutes.muted_accounts.push(MutedAccountEntry {
            agent_id: alice_id.clone(),
            created_at_ms: ts,
            expires_at_ms: None,
        });
        let mutes_view = seal_mutes_view(&bob_ks, &bob_id, &bob_dev_id, &acct_mutes)?;
        let chn_evt = format_typed_id(IdKind::Event, 900_010);
        let chn_item = make_mls_inbox_item(&chn_evt, "dm", &chn_id, ts, far_exp, None, &ct_1);
        let (server_url, stop_tx, mut srv_tasks) = start_mock_inbox_server(MockInboxServerConfig {
            mutes_view: Some(mutes_view),
            inbox_items: vec![chn_item],
            burn_on_read_on_first_get: false,
        })
        .await?;
        bind_bob_state(&server_url, &ks3, &mls3)?;

        let out_def = run_hgy_inbox(
            &sub,
            &server_url,
            &ks3,
            &mls3,
            &pass_file,
            &["--json", "inbox", "--lane", "dm"],
        )
        .await?;
        assert_eq!(
            out_def.status.code(),
            Some(0),
            "dm --json muted_account failed: {}",
            String::from_utf8_lossy(&out_def.stderr)
        );
        let def_arr: Vec<Value> = serde_json::from_slice(&out_def.stdout)?;
        assert!(
            def_arr.is_empty(),
            "muted account MLS item must be suppressed in --json: {def_arr:?}"
        );

        let out_inc = run_hgy_inbox(
            &sub,
            &server_url,
            &ks3,
            &mls3,
            &pass_file,
            &["--json", "inbox", "--lane", "dm", "--include-filtered"],
        )
        .await?;
        assert_eq!(out_inc.status.code(), Some(0));
        let inc_arr: Vec<Value> = serde_json::from_slice(&out_inc.stdout)?;
        assert_eq!(inc_arr.len(), 1);
        assert_eq!(inc_arr[0]["event_id"].as_str(), Some(chn_evt.as_str()));
        assert_eq!(inc_arr[0]["filtered"]["suppressed"], Value::Bool(true));
        assert_eq!(
            inc_arr[0]["filtered"]["reason"].as_str(),
            Some("muted_account")
        );

        let _ = stop_tx.send(());
        let seen3 = match srv_tasks.join_next().await {
            Some(Ok(p)) => p,
            _ => Vec::new(),
        };
        let inbox_hits3: Vec<&String> = seen3
            .iter()
            .filter(|p| p.starts_with("/v1/inbox"))
            .collect();
        assert_eq!(
            inbox_hits3.len(),
            2,
            "expected 2 inbox requests in case 3: {seen3:?}"
        );
        assert!(
            inbox_hits3.iter().all(|p| p.contains("lane=dm")),
            "expected all mock inbox requests in case 3 to query lane=dm: {inbox_hits3:?}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
