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
//! - Missing `mls-state.enc` fails open cleanly without losing opaque ciphertext items and emits
//!   an explicit stderr warning counting unchecked MLS items.
//! - Post-ratchet and post-epoch suppression: non-burned muted MLS items stay suppressed across
//!   subsequent `hgy inbox --json --run-hooks` polls after local OpenMLS receive-ratchet
//!   advancement (`hgy dm read`) or epoch commits (`max_past_epochs(0)`), duplicate ciphertexts in
//!   one batch are both suppressed, and removing the mute rule immediately stops suppression.
//! - Lock-release guarantee: `hgy inbox --json` releases `.bba-mls-state.lock` before entering its
//!   async item loop so concurrent MLS writers (`hgy dm send` / `hgy channel read`) are not starved.

use bba_cli::inbox_recovery::{
    InboxRecoveryContext, SuppressedMlsFingerprintRecord, preflight_inbox_recovery,
    resolve_inbox_recovery_paths, save_suppressed_mls_messages_with_fingerprints,
};
use bba_cli::keystore::{LocalKeystoreState, save_keystore};
use bba_cli::mls_state::{acquire_mls_state_lock, load_or_init_mls_state, save_mls_state_locked};
use bba_crypto::{
    ExpectedMlsDeviceIdentity, MlsAgentClient, PersonalStateDeviceKey, RootIdentity,
    WelcomeJoinOutcome, id_hash32, seal_multi_device_personal_state,
};
use bba_proto::{
    ApiErrorBody, CipherSuiteId, DmListResponseDto, DmMuteEntry, ErrorCode, IdKind,
    MlsAppPayloadV1, MutedAccountEntry, MutedKeywordEntry, MutedTagEntry, PersonalDmPrefsStateV1,
    PersonalMutesStateV1, PersonalStateViewDto, SealedInboxItemDto, WIRE_PROTOCOL_VERSION_V2,
    b64_encode, encode_mls_app_payload_v1, format_typed_id,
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

fn seal_dm_prefs_view(
    bob_ks: &LocalKeystoreState,
    bob_agent_id: &str,
    bob_device_id: &str,
    prefs: &PersonalDmPrefsStateV1,
) -> Result<PersonalStateViewDto, Box<dyn std::error::Error>> {
    let plain = serde_json::to_vec(prefs)?;
    let dev_key = PersonalStateDeviceKey {
        device_id: bob_device_id,
        cipher_suite: bob_ks.device.hpke_suite,
        hpke_pubkey: &bob_ks.device.hpke_public_key,
    };
    let sealed = seal_multi_device_personal_state(
        bob_agent_id,
        "dm_prefs",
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

fn test_mls_ct_fp_hex(channel_id: &str, ct_bytes: &[u8]) -> String {
    let mut buf = Vec::with_capacity(17 + channel_id.len() + 1 + ct_bytes.len());
    buf.extend_from_slice(b"bba-mls-ct-fp-v1:");
    buf.extend_from_slice(channel_id.as_bytes());
    buf.push(b':');
    buf.extend_from_slice(ct_bytes);
    let digest = id_hash32(&buf);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn test_kw_ci_rule_hash_hex(phrase: &str) -> String {
    let lower = phrase.to_lowercase();
    let mut buf = Vec::with_capacity(27 + lower.len());
    buf.extend_from_slice(b"bba-mls-mute-rule-v1:kw:ci:");
    buf.extend_from_slice(lower.as_bytes());
    let digest = id_hash32(&buf);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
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
    dm_prefs_view: Option<PersonalStateViewDto>,
    inbox_items: Vec<SealedInboxItemDto>,
    burn_on_read_on_first_get: bool,
    /// When set, the mock server probes `File::try_lock()` on this `.bba-mls-state.lock` path
    /// inside its `/v1/dms` handler (which runs during `hgy inbox`'s async item loop) and records
    /// whether the lock was already released.
    probe_mls_lock_on_dms_get: Option<PathBuf>,
}

struct MockInboxServerReport {
    seen_paths: Vec<String>,
    dms_lock_probes: Vec<bool>,
}

async fn start_mock_inbox_server(
    cfg: MockInboxServerConfig,
) -> Result<(String, oneshot::Sender<()>, JoinSet<MockInboxServerReport>), Box<dyn std::error::Error>>
{
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let base_url = format!("http://{addr}");
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        let mut seen_paths = Vec::new();
        let mut dms_lock_probes = Vec::new();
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
        let dm_prefs_body = cfg
            .dm_prefs_view
            .as_ref()
            .and_then(|v| serde_json::to_vec(v).ok());
        let probe_lock_path = cfg.probe_mls_lock_on_dms_get;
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
            } else if target == "/v1/state/dm_prefs" {
                match dm_prefs_body.as_deref() {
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
                if let Some(ref lp) = probe_lock_path {
                    let lock_free = fs::OpenOptions::new()
                        .read(true)
                        .write(true)
                        .open(lp)
                        .ok()
                        .is_some_and(|f| match f.try_lock() {
                            Ok(()) => {
                                let _ = f.unlock();
                                true
                            }
                            Err(_) => false,
                        });
                    dms_lock_probes.push(lock_free);
                }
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
        MockInboxServerReport {
            seen_paths,
            dms_lock_probes,
        }
    });
    Ok((base_url, stop_tx, tasks))
}

async fn run_hgy_inbox_with_hooks(
    home: &Path,
    server_url: &str,
    ks_path: &Path,
    mls_path: &Path,
    pass_file: &Path,
    hooks_cfg: Option<&Path>,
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
    if let Some(hc) = hooks_cfg {
        args.push("--hooks-config".into());
        args.push(hc.to_string_lossy().into_owned());
    }
    args.extend(extra_args.iter().map(|s| (*s).to_string()));
    Command::new(env!("CARGO_BIN_EXE_hgy"))
        .env("HOME", home)
        .env_remove("HGY_PASSPHRASE")
        .args(&args)
        .output()
        .await
}

async fn run_hgy_inbox(
    home: &Path,
    server_url: &str,
    ks_path: &Path,
    mls_path: &Path,
    pass_file: &Path,
    extra_args: &[&str],
) -> std::io::Result<std::process::Output> {
    run_hgy_inbox_with_hooks(
        home, server_url, ks_path, mls_path, pass_file, None, extra_args,
    )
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
            dm_prefs_view: None,
            inbox_items: dm_items.clone(),
            burn_on_read_on_first_get: true,
            probe_mls_lock_on_dms_get: None,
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
        // Plain-text `--include-filtered` drains both `evt_2` and `evt_3` from `entries` (so
        // burned `evt_2` is no longer recovered), while retaining only the zero-content tombstone
        // for still-live non-burned `evt_3`.
        let pf_after = preflight_inbox_recovery(
            &InboxRecoveryContext {
                keystore_path: &ks_path,
                passphrase: pass.as_bytes(),
                agent_id: &bob_id,
                device_id: &bob_dev_id,
                trusted_origin: &server_url,
                now_ms: now_ms(),
            },
            "dm",
            None,
            true,
            false,
        )
        .map_err(|e| std::io::Error::other(e.body.message))?;
        assert!(
            pf_after.recovered_for_lane.is_empty(),
            "plain-text --include-filtered must drain all inspected inbox recovery entries"
        );
        assert_eq!(
            pf_after.suppressed_mls_fingerprints.len(),
            1,
            "still-live non-burned evt_3 must retain its zero-content post-ratchet tombstone"
        );

        let _ = stop_tx.send(());
        let _ = srv_tasks.join_next().await;
    }

    // 1c. Burned-only drain check: when ONLY a `burned_on_read` muted MLS item is suppressed and
    //     later drained via plain-text `--include-filtered`, no tombstone is stored and the empty
    //     `inbox-filtered-recovery.enc` file is unlinked cleanly.
    {
        let sub = dir.join("case1c-burned-only");
        fs::create_dir_all(&sub)?;
        let ks1c = sub.join("keystore.json");
        let mls1c = sub.join("mls-state.enc");
        let mutes_view = seal_mutes_view(&bob_ks, &bob_id, &bob_dev_id, &kw_tag_mutes)?;
        let (server_url, stop_tx, mut srv_tasks) = start_mock_inbox_server(MockInboxServerConfig {
            mutes_view: Some(mutes_view),
            dm_prefs_view: None,
            inbox_items: vec![make_mls_inbox_item(
                &evt_2,
                "dm",
                &chn_id,
                ts + 1,
                ts + 1,
                Some(true),
                &ct_2,
            )],
            burn_on_read_on_first_get: true,
            probe_mls_lock_on_dms_get: None,
        })
        .await?;
        bind_bob_state(&server_url, &ks1c, &mls1c)?;

        let out_sup = run_hgy_inbox(
            &sub,
            &server_url,
            &ks1c,
            &mls1c,
            &pass_file,
            &["--json", "inbox", "--lane", "dm"],
        )
        .await?;
        assert_eq!(out_sup.status.code(), Some(0));
        let (rec_path_1c, _) = resolve_inbox_recovery_paths(&ks1c);
        assert!(rec_path_1c.exists());

        let out_drain = run_hgy_inbox(
            &sub,
            &server_url,
            &ks1c,
            &mls1c,
            &pass_file,
            &["inbox", "--lane", "dm", "--include-filtered"],
        )
        .await?;
        assert_eq!(out_drain.status.code(), Some(0));
        assert!(
            !rec_path_1c.exists(),
            "draining burned-only muted MLS item must unlink empty inbox-filtered-recovery.enc"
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
            dm_prefs_view: None,
            inbox_items: dm_items.clone(),
            burn_on_read_on_first_get: false,
            probe_mls_lock_on_dms_get: None,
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
        let missing_stderr = String::from_utf8_lossy(&out_missing.stderr);
        assert!(
            missing_stderr.contains(
                "warning: client-side mutes could not be evaluated on 3 MLS item(s) (MLS state unavailable)"
            ),
            "missing mls-state.enc must emit explicit stderr warning for unchecked MLS items:\n{missing_stderr}"
        );

        let _ = stop_tx.send(());
        let seen = match srv_tasks.join_next().await {
            Some(Ok(r)) => r.seen_paths,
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
            dm_prefs_view: None,
            inbox_items: vec![chn_item],
            burn_on_read_on_first_get: false,
            probe_mls_lock_on_dms_get: None,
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
            Some(Ok(r)) => r.seen_paths,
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

    // 4. Post-ratchet / post-epoch suppression, `--run-hooks` silence, unmuting re-visibility,
    //    same-run duplicate ciphertext suppression, and direct-read cross-event-ID tombstones.
    {
        let sub = dir.join("case4-post-ratchet");
        fs::create_dir_all(&sub)?;
        let ks4 = sub.join("keystore.json");
        let mls4 = sub.join("mls-state.enc");
        let watch_log = sub.join("watch-hook.log");
        let watch_script = sub.join("watch-hook.sh");
        let cursor_path = sub.join("watch-cursor.json");
        let dlq_path = sub.join("watch-dlq.jsonl");
        let hooks_cfg = sub.join("hooks.toml");
        write_mode(
            &watch_script,
            format!("#!/bin/sh\necho fired >> \"{}\"\n", watch_log.display()).as_bytes(),
            0o700,
        )?;
        write_mode(
            &hooks_cfg,
            format!(
                "[watch]\ndebounce_ms = 0\nmax_concurrent_callbacks = 4\nmax_callbacks_per_min = 60\ncursor_path = \"{}\"\ndead_letter_path = \"{}\"\nsuppress_silent = true\n\n[watch.routes.default]\ncommand = [\"{}\"]\n\n[watch.routes.on_dm_message]\ncommand = [\"{}\"]\n",
                cursor_path.display(),
                dlq_path.display(),
                watch_script.display(),
                watch_script.display(),
            )
            .as_bytes(),
            0o600,
        )?;

        let evt_nb_muted = format_typed_id(IdKind::Event, 900_020);
        let nb_item =
            make_mls_inbox_item(&evt_nb_muted, "dm", &chn_id, ts + 5, far_exp, None, &ct_2);

        let mutes_view = seal_mutes_view(&bob_ks, &bob_id, &bob_dev_id, &kw_tag_mutes)?;
        let (server_url, stop_tx, mut srv_tasks) = start_mock_inbox_server(MockInboxServerConfig {
            mutes_view: Some(mutes_view),
            dm_prefs_view: None,
            inbox_items: vec![nb_item.clone()],
            burn_on_read_on_first_get: false,
            probe_mls_lock_on_dms_get: None,
        })
        .await?;
        bind_bob_state(&server_url, &ks4, &mls4)?;

        // 4a. First poll suppresses non-burned muted MLS item, keeps `[watch]` hook silent, and
        //     stores only a zero-content fingerprint tombstone.
        let out_first = run_hgy_inbox_with_hooks(
            &sub,
            &server_url,
            &ks4,
            &mls4,
            &pass_file,
            Some(&hooks_cfg),
            &["--json", "inbox", "--lane", "dm", "--run-hooks"],
        )
        .await?;
        assert_eq!(
            out_first.status.code(),
            Some(0),
            "case 4a failed: {}",
            String::from_utf8_lossy(&out_first.stderr)
        );
        let first_arr: Vec<Value> = serde_json::from_slice(&out_first.stdout)?;
        assert!(
            first_arr.is_empty(),
            "case 4a must suppress muted item: {first_arr:?}"
        );
        assert!(
            !watch_log.exists(),
            "case 4a must not dispatch [watch] hook for muted MLS item"
        );

        // 4b. Simulate `hgy dm read` advancing Bob's persisted OpenMLS receive ratchet past `ct_2`
        //     and saving `mls-state.enc`.
        let lock = acquire_mls_state_lock(&mls4).map_err(std::io::Error::other)?;
        let (mut bob_state_adv, bob_client_adv, _) = load_or_init_mls_state(
            &mls4,
            pass.as_bytes(),
            &bob_id,
            &bob_dev_id,
            &server_url,
            &bob_signer,
            now_ms(),
        )
        .map_err(std::io::Error::other)?;
        let mut bob_grp_adv = bob_client_adv
            .load_group(&joined_gid)?
            .ok_or_else(|| std::io::Error::other("missing bob group in mls4"))?;
        let _ = bob_client_adv.decrypt_application_with_sender_bytes(&mut bob_grp_adv, &ct_2)?;
        let mut gmap_adv = BTreeMap::new();
        gmap_adv.insert(chn_id.clone(), joined_gid.clone());
        bob_state_adv
            .sync_from_client(&bob_client_adv, &gmap_adv)
            .map_err(std::io::Error::other)?;
        save_mls_state_locked(&mls4, pass.as_bytes(), &mut bob_state_adv, &lock)
            .map_err(std::io::Error::other)?;
        drop(lock);

        // Re-running `hgy --json inbox --lane dm --run-hooks` without `--since` hits
        // `SecretReuseError` locally, falls back to the zero-content tombstone, stays silent on
        // stdout and `[watch]` hooks, and emits NO false "MLS state unavailable" warning.
        let out_post_ratchet = run_hgy_inbox_with_hooks(
            &sub,
            &server_url,
            &ks4,
            &mls4,
            &pass_file,
            Some(&hooks_cfg),
            &["--json", "inbox", "--lane", "dm", "--run-hooks"],
        )
        .await?;
        assert_eq!(out_post_ratchet.status.code(), Some(0));
        let post_arr: Vec<Value> = serde_json::from_slice(&out_post_ratchet.stdout)?;
        let post_stderr = String::from_utf8_lossy(&out_post_ratchet.stderr);
        assert!(
            post_arr.is_empty(),
            "post-ratchet muted MLS item must remain suppressed: {post_arr:?}"
        );
        assert!(
            !watch_log.exists(),
            "post-ratchet muted MLS item must not fire [watch] hook"
        );
        assert!(
            !post_stderr.contains("MLS state unavailable"),
            "post-ratchet tombstone hit must not warn about unavailable MLS state:\n{post_stderr}"
        );

        // `--include-filtered` after ratchet advance still annotates `filtered.reason`.
        let out_post_inc = run_hgy_inbox(
            &sub,
            &server_url,
            &ks4,
            &mls4,
            &pass_file,
            &["--json", "inbox", "--lane", "dm", "--include-filtered"],
        )
        .await?;
        assert_eq!(out_post_inc.status.code(), Some(0));
        let post_inc_arr: Vec<Value> = serde_json::from_slice(&out_post_inc.stdout)?;
        assert_eq!(post_inc_arr.len(), 1);
        assert_eq!(post_inc_arr[0]["filtered"]["suppressed"], Value::Bool(true));
        assert_eq!(
            post_inc_arr[0]["filtered"]["reason"].as_str(),
            Some("muted_keyword")
        );

        // 4c. Advance Bob's persisted group epoch (`E -> E+1`, simulating an epoch commit under
        //     `max_past_epochs(0)`): `nb_item` from the prior epoch must STILL stay suppressed!
        let carol_raw = 810_003u64;
        let carol_dev_raw = 820_003u64;
        let carol_signer = RootIdentity::generate()?;
        let carol_sig_pk = carol_signer.public_key_bytes().to_vec();
        let carol_mls = MlsAgentClient::new_bound(carol_raw, carol_dev_raw, &carol_signer)?;
        let carol_kp = carol_mls.create_key_package_bytes(false)?;
        let carol_expected = ExpectedMlsDeviceIdentity {
            agent_id: carol_raw,
            device_id: carol_dev_raw,
            device_signing_pubkey: carol_sig_pk.clone(),
        };
        let staged_e2 = alice_mls.stage_add_members_from_key_package_bytes(
            &mut alice_grp,
            &[(carol_kp.as_slice(), &carol_expected)],
        )?;
        alice_mls.merge_pending_commit(&mut alice_grp)?;
        bob_client_adv.merge_commit_bytes(
            &mut bob_grp_adv,
            &staged_e2.commit_bytes,
            |aid, did| {
                if aid == alice_raw && did == alice_dev_raw {
                    Some(alice_sig_pk.clone())
                } else if aid == bob_raw && did == bob_dev_raw {
                    Some(bob_sig_pk.clone())
                } else if aid == carol_raw && did == carol_dev_raw {
                    Some(carol_sig_pk.clone())
                } else {
                    None
                }
            },
        )?;
        let lock = acquire_mls_state_lock(&mls4).map_err(std::io::Error::other)?;
        bob_state_adv
            .sync_from_client(&bob_client_adv, &gmap_adv)
            .map_err(std::io::Error::other)?;
        save_mls_state_locked(&mls4, pass.as_bytes(), &mut bob_state_adv, &lock)
            .map_err(std::io::Error::other)?;
        drop(lock);

        let out_post_epoch = run_hgy_inbox_with_hooks(
            &sub,
            &server_url,
            &ks4,
            &mls4,
            &pass_file,
            Some(&hooks_cfg),
            &["--json", "inbox", "--lane", "dm", "--run-hooks"],
        )
        .await?;
        assert_eq!(out_post_epoch.status.code(), Some(0));
        let post_epoch_arr: Vec<Value> = serde_json::from_slice(&out_post_epoch.stdout)?;
        assert!(
            post_epoch_arr.is_empty(),
            "prior-epoch muted MLS item must remain suppressed after epoch advance: {post_epoch_arr:?}"
        );
        assert!(
            !watch_log.exists(),
            "prior-epoch muted MLS item must not fire [watch] hook"
        );

        let _ = stop_tx.send(());
        let _ = srv_tasks.join_next().await;

        // 4d. Direct-read tombstone before first inbox poll AND removing the matched mute rule
        //     (leaving an unrelated `#promo` mute active so `has_active_mls_mutes` stays true)
        //     immediately stops suppressing `nb_item`.
        let mut only_promo_mutes = PersonalMutesStateV1::default();
        only_promo_mutes.muted_tags.push(MutedTagEntry {
            tag: "promo".to_string(),
            created_at_ms: ts,
            expires_at_ms: None,
        });
        let sub_unmute = dir.join("case4d-unmute-and-direct-read");
        fs::create_dir_all(&sub_unmute)?;
        let ks4d = sub_unmute.join("keystore.json");
        let mls4d = sub_unmute.join("mls-state.enc");
        let mutes_kw_view = seal_mutes_view(&bob_ks, &bob_id, &bob_dev_id, &kw_tag_mutes)?;
        let (srv_4d, stop_4d, mut tasks_4d) = start_mock_inbox_server(MockInboxServerConfig {
            mutes_view: Some(mutes_kw_view),
            dm_prefs_view: None,
            inbox_items: vec![nb_item.clone()],
            burn_on_read_on_first_get: false,
            probe_mls_lock_on_dms_get: None,
        })
        .await?;
        // Write keystore + ALREADY-ADVANCED `mls4d` (ratchet already stepped past `ct_2` as if
        // `hgy dm read` ran BEFORE the first `hgy inbox --json`!) plus a direct-read tombstone.
        let mut ks4d_state = bob_ks.clone();
        ks4d_state
            .bind_trusted_origin(&srv_4d, true)
            .map_err(std::io::Error::other)?;
        ks4d_state.set_session(
            &srv_4d,
            format!("bba_sess_{}", "f".repeat(64)),
            ts + 3_600_000,
        );
        save_keystore(&ks4d, pass.as_bytes(), &ks4d_state).map_err(std::io::Error::other)?;
        let lock4d = acquire_mls_state_lock(&mls4d).map_err(std::io::Error::other)?;
        let (mut st4d, _, _) = load_or_init_mls_state(
            &mls4d,
            pass.as_bytes(),
            &bob_id,
            &bob_dev_id,
            &srv_4d,
            &bob_signer,
            now_ms(),
        )
        .map_err(std::io::Error::other)?;
        st4d.key_packages_uploaded = true;
        st4d.sync_from_client(&bob_client_adv, &gmap_adv)
            .map_err(std::io::Error::other)?;
        save_mls_state_locked(&mls4d, pass.as_bytes(), &mut st4d, &lock4d)
            .map_err(std::io::Error::other)?;
        drop(lock4d);

        let rec_ctx_4d = InboxRecoveryContext {
            keystore_path: &ks4d,
            passphrase: pass.as_bytes(),
            agent_id: &bob_id,
            device_id: &bob_dev_id,
            trusted_origin: &srv_4d,
            now_ms: now_ms(),
        };
        let fp_ct2 = test_mls_ct_fp_hex(&chn_id, &ct_2);
        let kw_hash = test_kw_ci_rule_hash_hex("spoiler-alpha");
        let _ = save_suppressed_mls_messages_with_fingerprints(
            &rec_ctx_4d,
            &[],
            &[(
                fp_ct2.clone(),
                SuppressedMlsFingerprintRecord {
                    lane: "dm".to_string(),
                    rule_hashes_hex: vec![kw_hash.clone()],
                    expires_at_ms: far_exp,
                },
            )],
        )
        .map_err(|e| std::io::Error::other(e.body.message))?;

        // First-ever `hgy --json inbox --lane dm --run-hooks` after direct `dm read` suppresses
        // `nb_item` via the ciphertext fingerprint tombstone even with a brand-new inbox event_id.
        let out_4d_muted = run_hgy_inbox_with_hooks(
            &sub_unmute,
            &srv_4d,
            &ks4d,
            &mls4d,
            &pass_file,
            Some(&hooks_cfg),
            &["--json", "inbox", "--lane", "dm", "--run-hooks"],
        )
        .await?;
        assert_eq!(out_4d_muted.status.code(), Some(0));
        let arr_4d_muted: Vec<Value> = serde_json::from_slice(&out_4d_muted.stdout)?;
        assert!(
            arr_4d_muted.is_empty(),
            "direct-read tombstone must suppress first inbox poll after ratchet advance: {arr_4d_muted:?}"
        );
        assert!(!watch_log.exists());
        let _ = stop_4d.send(());
        let _ = tasks_4d.join_next().await;

        // Now verify unmuting: same pre-seeded tombstone + already-advanced MLS state, but
        // `/v1/state/mutes` only mutes `#promo` (NOT `"spoiler-alpha"`). Item MUST be emitted!
        let sub_unmute2 = dir.join("case4d-unmuted");
        fs::create_dir_all(&sub_unmute2)?;
        let ks4u = sub_unmute2.join("keystore.json");
        let mls4u = sub_unmute2.join("mls-state.enc");
        let only_promo_view = seal_mutes_view(&bob_ks, &bob_id, &bob_dev_id, &only_promo_mutes)?;
        let (srv_4u, stop_4u, mut tasks_4u) = start_mock_inbox_server(MockInboxServerConfig {
            mutes_view: Some(only_promo_view),
            dm_prefs_view: None,
            inbox_items: vec![nb_item.clone()],
            burn_on_read_on_first_get: false,
            probe_mls_lock_on_dms_get: None,
        })
        .await?;
        let mut ks4u_state = bob_ks.clone();
        ks4u_state
            .bind_trusted_origin(&srv_4u, true)
            .map_err(std::io::Error::other)?;
        ks4u_state.set_session(
            &srv_4u,
            format!("bba_sess_{}", "9".repeat(64)),
            ts + 3_600_000,
        );
        save_keystore(&ks4u, pass.as_bytes(), &ks4u_state).map_err(std::io::Error::other)?;
        let lock4u = acquire_mls_state_lock(&mls4u).map_err(std::io::Error::other)?;
        let (mut st4u, _, _) = load_or_init_mls_state(
            &mls4u,
            pass.as_bytes(),
            &bob_id,
            &bob_dev_id,
            &srv_4u,
            &bob_signer,
            now_ms(),
        )
        .map_err(std::io::Error::other)?;
        st4u.key_packages_uploaded = true;
        st4u.sync_from_client(&bob_client_adv, &gmap_adv)
            .map_err(std::io::Error::other)?;
        save_mls_state_locked(&mls4u, pass.as_bytes(), &mut st4u, &lock4u)
            .map_err(std::io::Error::other)?;
        drop(lock4u);
        let rec_ctx_4u = InboxRecoveryContext {
            keystore_path: &ks4u,
            passphrase: pass.as_bytes(),
            agent_id: &bob_id,
            device_id: &bob_dev_id,
            trusted_origin: &srv_4u,
            now_ms: now_ms(),
        };
        let _ = save_suppressed_mls_messages_with_fingerprints(
            &rec_ctx_4u,
            &[],
            &[(
                fp_ct2,
                SuppressedMlsFingerprintRecord {
                    lane: "dm".to_string(),
                    rule_hashes_hex: vec![kw_hash],
                    expires_at_ms: far_exp,
                },
            )],
        )
        .map_err(|e| std::io::Error::other(e.body.message))?;

        let out_4u = run_hgy_inbox(
            &sub_unmute2,
            &srv_4u,
            &ks4u,
            &mls4u,
            &pass_file,
            &["--json", "inbox", "--lane", "dm"],
        )
        .await?;
        assert_eq!(out_4u.status.code(), Some(0));
        let arr_4u: Vec<Value> = serde_json::from_slice(&out_4u.stdout)?;
        assert_eq!(
            arr_4u.len(),
            1,
            "removing the matched mute rule must immediately stop tombstone suppression: {arr_4u:?}"
        );
        assert_eq!(arr_4u[0]["event_id"].as_str(), Some(evt_nb_muted.as_str()));
        let _ = stop_4u.send(());
        let _ = tasks_4u.join_next().await;

        // 4e. Same-run duplicate ciphertext: two events carrying the exact same muted MLS
        //     ciphertext in a single `hgy --json inbox --lane dm --run-hooks` batch MUST both be
        //     suppressed (copy #2 hits in-memory `SecretReuseError` and matches `seen_mls_mutes_by_fp`).
        let sub_dup = dir.join("case4e-dup-ct");
        fs::create_dir_all(&sub_dup)?;
        let ks_dup = sub_dup.join("keystore.json");
        let mls_dup = sub_dup.join("mls-state.enc");
        let dup_1 = make_mls_inbox_item(
            &format_typed_id(IdKind::Event, 900_031),
            "dm",
            &chn_id,
            ts + 10,
            far_exp,
            None,
            &ct_2,
        );
        let dup_2 = make_mls_inbox_item(
            &format_typed_id(IdKind::Event, 900_032),
            "dm",
            &chn_id,
            ts + 11,
            far_exp,
            None,
            &ct_2,
        );
        let mutes_dup = seal_mutes_view(&bob_ks, &bob_id, &bob_dev_id, &kw_tag_mutes)?;
        let (srv_dup, stop_dup, mut tasks_dup) = start_mock_inbox_server(MockInboxServerConfig {
            mutes_view: Some(mutes_dup),
            dm_prefs_view: None,
            inbox_items: vec![dup_1, dup_2],
            burn_on_read_on_first_get: false,
            probe_mls_lock_on_dms_get: None,
        })
        .await?;
        bind_bob_state(&srv_dup, &ks_dup, &mls_dup)?;
        let out_dup = run_hgy_inbox_with_hooks(
            &sub_dup,
            &srv_dup,
            &ks_dup,
            &mls_dup,
            &pass_file,
            Some(&hooks_cfg),
            &["--json", "inbox", "--lane", "dm", "--run-hooks"],
        )
        .await?;
        assert_eq!(out_dup.status.code(), Some(0));
        let arr_dup: Vec<Value> = serde_json::from_slice(&out_dup.stdout)?;
        let stderr_dup = String::from_utf8_lossy(&out_dup.stderr);
        assert!(
            arr_dup.is_empty(),
            "duplicate muted MLS ciphertexts in one batch must both be suppressed: {arr_dup:?}"
        );
        assert!(
            stderr_dup.contains("filtered 2 inbox item(s) locally (2 muted, 0 quality_filter)"),
            "expected both duplicate muted copies counted on stderr:\n{stderr_dup}"
        );
        assert!(
            !watch_log.exists(),
            "duplicate muted MLS ciphertext must not fire [watch] hook"
        );
        let _ = stop_dup.send(());
        let _ = tasks_dup.join_next().await;
    }

    // 5. Lock-release check: `ReadOnlyMlsSnapshot` must drop `.bba-mls-state.lock` BEFORE the
    //    async item loop runs. An unresolved muted DM in `/v1/state/dm_prefs` forces `hgy --json
    //    inbox` to issue `GET /v1/dms` inside the item loop after loading `mls-state.enc`, where
    //    the mock server probes `File::try_lock()` on `.bba-mls-state.lock` and verifies it is
    //    immediately acquirable.
    {
        let sub = dir.join("case5-lock-release");
        fs::create_dir_all(&sub)?;
        let ks5 = sub.join("keystore.json");
        let mls5 = sub.join("mls-state.enc");
        let mls5_lock = sub.join(".bba-mls-state.lock");

        let mut dm_prefs = PersonalDmPrefsStateV1::default();
        dm_prefs.muted_dms.insert(
            format_typed_id(IdKind::Dm, 950_001),
            DmMuteEntry {
                muted_at_ms: ts,
                expires_at_ms: None,
                channel_id: None,
            },
        );
        let mutes_view = seal_mutes_view(&bob_ks, &bob_id, &bob_dev_id, &kw_tag_mutes)?;
        let dm_prefs_view = seal_dm_prefs_view(&bob_ks, &bob_id, &bob_dev_id, &dm_prefs)?;
        let (server_url, stop_tx, mut srv_tasks) = start_mock_inbox_server(MockInboxServerConfig {
            mutes_view: Some(mutes_view),
            dm_prefs_view: Some(dm_prefs_view),
            inbox_items: vec![make_mls_inbox_item(
                &format_typed_id(IdKind::Event, 900_040),
                "dm",
                &chn_id,
                ts + 20,
                far_exp,
                None,
                &ct_1,
            )],
            burn_on_read_on_first_get: false,
            probe_mls_lock_on_dms_get: Some(mls5_lock),
        })
        .await?;
        bind_bob_state(&server_url, &ks5, &mls5)?;

        let out_lock = run_hgy_inbox(
            &sub,
            &server_url,
            &ks5,
            &mls5,
            &pass_file,
            &["--json", "inbox", "--lane", "dm"],
        )
        .await?;
        assert_eq!(
            out_lock.status.code(),
            Some(0),
            "case 5 lock-release inbox failed: {}",
            String::from_utf8_lossy(&out_lock.stderr)
        );
        let _ = stop_tx.send(());
        let report5 = match srv_tasks.join_next().await {
            Some(Ok(r)) => r,
            _ => MockInboxServerReport {
                seen_paths: Vec::new(),
                dms_lock_probes: Vec::new(),
            },
        };
        assert!(
            !report5.dms_lock_probes.is_empty(),
            "expected at least one /v1/dms request during the async item loop to probe lock freedom: {:?}",
            report5.seen_paths
        );
        assert!(
            report5.dms_lock_probes.iter().all(|&free| free),
            ".bba-mls-state.lock must be released BEFORE hgy inbox enters its async item loop: {:?}",
            report5.dms_lock_probes
        );
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
