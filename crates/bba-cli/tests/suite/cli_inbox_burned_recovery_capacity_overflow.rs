//! Regression tests for burned-on-read MLS inbox recovery capacity overflow and plain-text
//! staging error parity (`G8-H2`):
//! 1. More than 32 burned MLS items from one DM with no `mls-state.enc`: exits non-zero
//!    (`retryable: false`) in both plain-text and `--json`, preserves all 35 ciphertexts on
//!    stdout, keeps only the 32 retained items in recovery, never emits a false
//!    `"retained encrypted recovery copy"` notice for the 3 refused items, and names the refused
//!    IDs + source + `"keep this output"`.
//! 2. Pre-existing 32 `unstaged_burned` items displaced by 5 newly fetched burned items: pauses
//!    follow-up pagination before page 2 (mock server receives strictly 1 `GET /v1/inbox`), emits
//!    all 37 items on stdout, suppresses `"retained"` notices for the 5 displaced IDs, reports
//!    `dropped=5, displaced=5, refused=0` with `--since cur_page2`, and exits non-zero.
//! 3. Plain-text kept-set-full parity: when `pending_undecrypted_messages` for a DM is already at
//!    its 256-slot cap, plain-text `hgy inbox --lane dm` emits decrypted plaintext in memory,
//!    surfaces `staged_burned_page.per_item_errors` (`kept-set capacity full`), preserves all 256
//!    existing kept entries, drains the temporary recovery copy, and exits non-zero.
//! 4. Anti-harassment muted DM burned flood: 35 burned MLS items from a muted DM without
//!    `mls-state.enc` exits `0` on default `hgy inbox --lane dm`, prints `(no items)`, reports
//!    filtered drops (not burned recovery failure), upgrades all 32 retained entries to reason
//!    `"muted_dm"` even within the same millisecond, and keeps follow-up default reads quiet.
//! 5. End-of-run `newly_suppressed` save displacing `unstaged_burned` items: 20 unmuted burned MLS
//!    items + 16 keyword-muted burned HPKE alerts sharing `chn_1` (`36 > 32`) displace 4 oldest
//!    `unstaged_burned` items after the item loop; deferred `"retained"` notices fire ONLY for the
//!    16 surviving unmuted MLS items (never the 4 displaced), stdout preserves all 20 unmuted MLS
//!    items, stderr reports `dropped=4, displaced=4, refused=0` without a bogus filtered-drop
//!    warning, and `hgy` exits non-zero.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "CLI E2E test assertions"
)]

use bba_cli::inbox_recovery::{
    InboxRecoveryContext, UNSTAGED_BURNED_REASON, load_recovered_inbox_items_for_lane,
    save_suppressed_inbox_items,
};
use bba_cli::keystore::{LocalKeystoreState, save_keystore};
use bba_cli::mls_state::{acquire_mls_state_lock, load_or_init_mls_state};
use bba_crypto::{
    ExpectedMlsDeviceIdentity, HpkePublicKey, MlsAgentClient, PersonalStateDeviceKey, PqHpkeBox,
    RootIdentity, WelcomeJoinOutcome, seal_multi_device_personal_state,
};
use bba_proto::{
    ApiErrorBody, CipherSuiteId, DmListResponseDto, DmMuteEntry, DmStatus, DmViewDto,
    EncryptedGroupMessageViewDto, ErrorCode, IdKind, MlsAppPayloadV2, MutedKeywordEntry,
    PersonalDmPrefsStateV1, PersonalMutesStateV1, PersonalStateViewDto, SealedInboxItemDto,
    WIRE_PROTOCOL_VERSION_V2, b64_encode, encode_mls_app_payload_v2, format_typed_id,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::oneshot;
use tokio::task::JoinSet;

static DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempTestDir(PathBuf);

impl TempTestDir {
    fn new(tag: &str) -> Self {
        let seq = DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("bba-burned-cap-{tag}-{}-{seq}", std::process::id()));
        fs::create_dir_all(&dir).expect("create temp dir");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("chmod temp dir");
        }
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempTestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn hgy_bin() -> &'static str {
    env!("CARGO_BIN_EXE_hgy")
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn write_passphrase_file(dir: &Path, pass: &str) -> PathBuf {
    let path = dir.join("pass.txt");
    fs::write(&path, format!("{pass}\n")).expect("write passphrase file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
            .expect("chmod passphrase file");
    }
    path
}

fn format_imf_fixdate(unix_ms: u64) -> String {
    let secs = unix_ms / 1_000;
    let days = i64::try_from(secs / 86_400).unwrap();
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = u64::try_from(z - era * 146_097).unwrap();
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).unwrap() + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    let dow_idx = usize::try_from((days + 4).rem_euclid(7)).unwrap();
    const DOW: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MON: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
        DOW[dow_idx],
        day,
        MON[usize::try_from(month - 1).unwrap()],
        year,
        hour,
        min,
        sec
    )
}

#[derive(Clone)]
struct MockInboxConfig {
    page0_items: Vec<SealedInboxItemDto>,
    page0_next_cursor: Option<String>,
    burn_on_first_get: bool,
    mutes_view: Option<PersonalStateViewDto>,
    dm_prefs_view: Option<PersonalStateViewDto>,
    dms_list: Vec<DmViewDto>,
}

async fn start_mock_server(
    listener: TcpListener,
    cfg: MockInboxConfig,
    inbox_get_count: Arc<AtomicUsize>,
) -> (oneshot::Sender<()>, JoinSet<()>) {
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        loop {
            tokio::select! {
                biased;
                _ = &mut stop_rx => break,
                accepted = listener.accept() => {
                    let Ok((mut stream, _)) = accepted else {
                        break;
                    };
                    let mut reader = BufReader::new(&mut stream);
                    let mut req_line = String::new();
                    if reader.read_line(&mut req_line).await.unwrap_or(0) == 0 {
                        continue;
                    }
                    let mut req_parts = req_line.split_whitespace();
                    let method = req_parts.next().unwrap_or("GET").to_string();
                    let path = req_parts.next().unwrap_or("/").to_string();
                    loop {
                        let mut hdr = String::new();
                        if reader.read_line(&mut hdr).await.unwrap_or(0) == 0
                            || hdr == "\r\n"
                            || hdr == "\n"
                        {
                            break;
                        }
                    }
                    let (path_no_query, _query) = match path.split_once('?') {
                        Some((p, q)) => (p, q),
                        None => (path.as_str(), ""),
                    };
                    let date_hdr = format_imf_fixdate(now_unix_ms());
                    if method == "HEAD" && path_no_query == "/v1" {
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nDate: {date_hdr}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                        let _ = stream.flush().await;
                        continue;
                    }
                    let (status, reason, extra_headers, body) = if path_no_query == "/v1/inbox" {
                        let req_idx = inbox_get_count.fetch_add(1, Ordering::SeqCst);
                        if cfg.burn_on_first_get && req_idx > 0 {
                            (
                                200u16,
                                "OK",
                                "X-BBA-Has-More: false\r\n".to_string(),
                                b"[]".to_vec(),
                            )
                        } else {
                            let extra = match &cfg.page0_next_cursor {
                                Some(cursor) => format!(
                                    "X-BBA-Has-More: true\r\nX-BBA-Next-Cursor: {cursor}\r\n"
                                ),
                                None => "X-BBA-Has-More: false\r\n".to_string(),
                            };
                            (
                                200u16,
                                "OK",
                                extra,
                                serde_json::to_vec(&cfg.page0_items).unwrap(),
                            )
                        }
                    } else if path_no_query == "/v1/state/mutes" {
                        match &cfg.mutes_view {
                            Some(view) => (
                                200u16,
                                "OK",
                                String::new(),
                                serde_json::to_vec(view).unwrap(),
                            ),
                            None => {
                                let err = ApiErrorBody::new(ErrorCode::NotFound, "no mutes state");
                                (
                                    404u16,
                                    "Not Found",
                                    String::new(),
                                    serde_json::to_vec(&err).unwrap(),
                                )
                            }
                        }
                    } else if path_no_query == "/v1/state/dm_prefs" {
                        match &cfg.dm_prefs_view {
                            Some(view) => (
                                200u16,
                                "OK",
                                String::new(),
                                serde_json::to_vec(view).unwrap(),
                            ),
                            None => {
                                let err =
                                    ApiErrorBody::new(ErrorCode::NotFound, "no dm_prefs state");
                                (
                                    404u16,
                                    "Not Found",
                                    String::new(),
                                    serde_json::to_vec(&err).unwrap(),
                                )
                            }
                        }
                    } else if path_no_query == "/v1/dms" {
                        (
                            200u16,
                            "OK",
                            String::new(),
                            serde_json::to_vec(&DmListResponseDto {
                                dms: cfg.dms_list.clone(),
                                next_cursor: None,
                            })
                            .unwrap(),
                        )
                    } else {
                        let err = ApiErrorBody::new(ErrorCode::NotFound, "mock route not found");
                        (
                            404u16,
                            "Not Found",
                            String::new(),
                            serde_json::to_vec(&err).unwrap(),
                        )
                    };
                    let resp_head = format!(
                        "HTTP/1.1 {status} {reason}\r\nDate: {date_hdr}\r\nContent-Type: application/json\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(resp_head.as_bytes()).await;
                    let _ = stream.write_all(&body).await;
                    let _ = stream.flush().await;
                }
            }
        }
    });
    (stop_tx, tasks)
}

async fn run_hgy(
    home_dir: &Path,
    server_url: &str,
    ks_path: &Path,
    mls_path: &Path,
    pass_file: &Path,
    extra_args: &[&str],
) -> std::process::Output {
    let mut cmd = Command::new(hgy_bin());
    for (key, _) in std::env::vars() {
        if key.starts_with("HGY_") || key.starts_with("BBA_") || key.starts_with("XDG_") {
            cmd.env_remove(&key);
        }
    }
    cmd.env("HOME", home_dir)
        .env("XDG_CONFIG_HOME", home_dir.join(".config"))
        .env("XDG_DATA_HOME", home_dir.join(".local/share"))
        .env("XDG_CACHE_HOME", home_dir.join(".cache"))
        .arg("--server")
        .arg(server_url)
        .arg("--keystore")
        .arg(ks_path)
        .arg("--mls-state")
        .arg(mls_path)
        .arg("--passphrase-file")
        .arg(pass_file)
        .args(extra_args)
        .output()
        .await
        .expect("spawn hgy")
}

fn make_burned_mls_item(
    chn_id: &str,
    event_raw: u64,
    msg_raw: u64,
    at_ms: u64,
    ciphertext_bytes: &[u8],
) -> SealedInboxItemDto {
    SealedInboxItemDto {
        event_id: format_typed_id(IdKind::Event, event_raw),
        lane: "dm".to_string(),
        silent: false,
        created_at_ms: at_ms,
        expires_at_ms: at_ms + 3_600_000,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        encapsulated_key_b64: String::new(),
        ciphertext_b64: b64_encode(ciphertext_bytes),
        device_seals: Vec::new(),
        envelope_kind: Some("mls_group".to_string()),
        context_id: Some(chn_id.to_string()),
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
        burned_on_read: Some(true),
        disappearing: Some(true),
        msg_id: Some(format_typed_id(IdKind::Event, msg_raw)),
    }
}

fn seal_burned_hpke_dm_alert(
    event_raw: u64,
    chn_id: &str,
    recipient_agent_id: &str,
    recipient_ks: &LocalKeystoreState,
    at_ms: u64,
    body_text: &str,
) -> SealedInboxItemDto {
    let event_id = format_typed_id(IdKind::Event, event_raw);
    let aad = format!("bba:inbox:{recipient_agent_id}:dm:{event_id}");
    let mut hpke = PqHpkeBox::for_suite(recipient_ks.device.hpke_suite).expect("hpke box");
    let payload = serde_json::to_vec(&json!({
        "kind": "alert",
        "text": body_text,
    }))
    .expect("serialize alert");
    let (enc, ct) = hpke
        .seal_oneshot(
            &HpkePublicKey::new(recipient_ks.device.hpke_public_key.clone()),
            b"bba-inbox-alert-v1",
            aad.as_bytes(),
            &payload,
        )
        .expect("seal hpke alert");
    SealedInboxItemDto {
        event_id,
        lane: "dm".to_string(),
        silent: false,
        created_at_ms: at_ms,
        expires_at_ms: at_ms + 3_600_000,
        cipher_suite: recipient_ks.device.hpke_suite,
        encapsulated_key_b64: b64_encode(&enc),
        ciphertext_b64: b64_encode(&ct),
        device_seals: Vec::new(),
        envelope_kind: Some("inbox_alert".to_string()),
        context_id: Some(chn_id.to_string()),
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
        burned_on_read: Some(true),
        disappearing: Some(true),
        msg_id: None,
    }
}

fn seal_personal_state_view<T: serde::Serialize>(
    bob_ks: &LocalKeystoreState,
    bob_agent_id: &str,
    bob_device_id: &str,
    slot: &str,
    value: &T,
) -> PersonalStateViewDto {
    let plain = serde_json::to_vec(value).expect("serialize personal state");
    let dev_key = PersonalStateDeviceKey {
        device_id: bob_device_id,
        cipher_suite: bob_ks.device.hpke_suite,
        hpke_pubkey: &bob_ks.device.hpke_public_key,
    };
    let sealed =
        seal_multi_device_personal_state(bob_agent_id, slot, 1, bob_device_id, &[dev_key], &plain)
            .expect("seal personal state");
    PersonalStateViewDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        cipher_suite: sealed.cipher_suite,
        encapsulated_key_b64: b64_encode(&sealed.encapsulated_key),
        ciphertext_b64: b64_encode(&sealed.ciphertext),
        version: 1,
        expected_version: 1,
    }
}

#[tokio::test]
async fn more_than_32_burned_from_one_dm_without_mls_state_reports_drops_no_false_retained_and_exits_nonzero()
 {
    for json_mode in [false, true] {
        let dir = TempTestDir::new(if json_mode {
            "over32-json"
        } else {
            "over32-text"
        });
        let pass = "burned-cap-over32-pass-1";
        let pass_file = write_passphrase_file(dir.path(), pass);
        let ks_path = dir.path().join("keystore.json");
        let mls_path = dir.path().join("mls-state.enc");

        let bob_id = format_typed_id(IdKind::Agent, 71_001);
        let bob_dev = format_typed_id(IdKind::Device, 71_101);
        let chn_id = format_typed_id(IdKind::Channel, 71_201);
        let now = now_unix_ms();

        let items: Vec<SealedInboxItemDto> = (1..=35u64)
            .map(|i| {
                make_burned_mls_item(
                    &chn_id,
                    710_000 + i,
                    711_000 + i,
                    now + i,
                    format!("burned-mls-over32-item-{i:02}").as_bytes(),
                )
            })
            .collect();

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let base_url = format!("http://{}", listener.local_addr().expect("local addr"));
        let inbox_gets = Arc::new(AtomicUsize::new(0));
        let (stop_tx, mut tasks) = start_mock_server(
            listener,
            MockInboxConfig {
                page0_items: items.clone(),
                page0_next_cursor: None,
                burn_on_first_get: true,
                mutes_view: None,
                dm_prefs_view: None,
                dms_list: Vec::new(),
            },
            Arc::clone(&inbox_gets),
        )
        .await;

        let mut ks = LocalKeystoreState::generate("bob-over32").expect("generate keystore");
        ks.agent_id = Some(bob_id.clone());
        ks.device_id = Some(bob_dev.clone());
        ks.bind_trusted_origin(&base_url, true)
            .expect("bind origin");
        ks.set_session(
            &base_url,
            format!("bba_sess_{}", "a".repeat(64)),
            now + 3_600_000,
        );
        save_keystore(&ks_path, pass.as_bytes(), &ks).expect("save keystore");

        let args: Vec<&str> = if json_mode {
            vec!["--json", "inbox", "--lane", "dm", "--limit", "50"]
        } else {
            vec!["inbox", "--lane", "dm", "--limit", "50"]
        };
        let out = run_hgy(
            dir.path(),
            &base_url,
            &ks_path,
            &mls_path,
            &pass_file,
            &args,
        )
        .await;
        let _ = stop_tx.send(());
        let _ = tasks.join_next().await;

        let stdout_str = String::from_utf8_lossy(&out.stdout);
        let stderr_str = String::from_utf8_lossy(&out.stderr);

        assert_eq!(
            out.status.code(),
            Some(1),
            "expected exit 1 on >32 unstaged burned MLS items (json={json_mode}); stderr:\n{stderr_str}"
        );

        let refused_ids: Vec<String> = (1..=3u64)
            .map(|i| format_typed_id(IdKind::Event, 710_000 + i))
            .collect();
        let retained_ids: Vec<String> = (4..=35u64)
            .map(|i| format_typed_id(IdKind::Event, 710_000 + i))
            .collect();

        if json_mode {
            let arr: Vec<Value> = serde_json::from_str(&stdout_str)
                .unwrap_or_else(|e| panic!("invalid JSON stdout: {e}\n{stdout_str}"));
            assert_eq!(arr.len(), 35, "all 35 burned envelopes must emit on stdout");
            for (idx, item) in items.iter().enumerate() {
                assert_eq!(arr[idx]["event_id"].as_str(), Some(item.event_id.as_str()));
                assert_eq!(
                    arr[idx]["ciphertext_b64"].as_str(),
                    Some(item.ciphertext_b64.as_str())
                );
            }
            let json_lines: Vec<Value> = stderr_str
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|line| {
                    serde_json::from_str::<Value>(line)
                        .unwrap_or_else(|e| panic!("non-JSON stderr line: {e}: {line}"))
                })
                .collect();
            let err_obj = json_lines
                .last()
                .expect("expected final error JSON object on stderr");
            assert_eq!(err_obj["code"].as_str(), Some("INTERNAL_ERROR"));
            assert_eq!(err_obj["retryable"].as_bool(), Some(false));
            let msg = err_obj["message"].as_str().unwrap_or("");
            assert!(
                msg.contains("dropped=3, displaced=0, refused=3"),
                "expected exact drop counts in JSON error: {msg}"
            );
            for rid in &refused_ids {
                assert!(
                    msg.contains(rid),
                    "expected refused ID {rid} in JSON error: {msg}"
                );
            }
            assert!(msg.contains(&chn_id), "expected source {chn_id}: {msg}");
            assert!(
                msg.contains("keep this output, it may be the only copy"),
                "expected preservation warning: {msg}"
            );
        } else {
            for item in &items {
                assert!(
                    stdout_str.contains(&item.event_id)
                        && stdout_str.contains(&item.ciphertext_b64),
                    "stdout must preserve every burned item {}; stdout len={}",
                    item.event_id,
                    stdout_str.len()
                );
            }
            for rid in &refused_ids {
                assert!(
                    !stderr_str.contains(&format!("retained encrypted recovery copy for {rid}")),
                    "MUST NOT emit false retained notice for refused {rid}; stderr:\n{stderr_str}"
                );
                assert!(
                    stderr_str.contains(rid),
                    "stderr must name refused ID {rid}; stderr:\n{stderr_str}"
                );
            }
            for kept_id in &retained_ids {
                assert!(
                    stderr_str.contains(&format!("retained encrypted recovery copy for {kept_id}")),
                    "stderr should emit retained notice for actually retained {kept_id}; stderr:\n{stderr_str}"
                );
            }
            assert!(
                stderr_str.contains("dropped=3, displaced=0, refused=3"),
                "expected exact counts in plain-text stderr:\n{stderr_str}"
            );
            assert!(
                stderr_str.contains(&chn_id),
                "expected source {chn_id} in stderr:\n{stderr_str}"
            );
            assert!(
                stderr_str.contains("keep this output, it may be the only copy"),
                "expected preservation warning in stderr:\n{stderr_str}"
            );
        }

        // Verify local encrypted recovery holds exact 32 newest items (`evt_4..evt_35`).
        let rec_ctx = InboxRecoveryContext {
            keystore_path: &ks_path,
            passphrase: pass.as_bytes(),
            agent_id: &bob_id,
            device_id: &bob_dev,
            trusted_origin: &base_url,
            now_ms: now_unix_ms(),
        };
        let recovered = load_recovered_inbox_items_for_lane(&rec_ctx, "dm", None)
            .expect("load recovered dm items");
        assert_eq!(recovered.len(), 32, "Tier-1 per-source cap must stay 32");
        let rec_ids: HashSet<String> = recovered
            .iter()
            .map(|r| {
                assert_eq!(r.reason, UNSTAGED_BURNED_REASON);
                r.item.event_id.clone()
            })
            .collect();
        for rid in &refused_ids {
            assert!(!rec_ids.contains(rid), "refused {rid} must not be on disk");
        }
        for kept_id in &retained_ids {
            assert!(rec_ids.contains(kept_id), "retained {kept_id} missing");
        }
    }
}

#[tokio::test]
async fn prior_unstaged_burned_displaced_by_new_burned_items_pauses_pagination_and_exits_nonzero() {
    let dir = TempTestDir::new("displaced-pause");
    let pass = "burned-cap-displaced-pass-2";
    let pass_file = write_passphrase_file(dir.path(), pass);
    let ks_path = dir.path().join("keystore.json");
    let mls_path = dir.path().join("mls-state.enc");

    let bob_id = format_typed_id(IdKind::Agent, 72_001);
    let bob_dev = format_typed_id(IdKind::Device, 72_101);
    let chn_id = format_typed_id(IdKind::Channel, 72_201);
    let now = now_unix_ms();

    let prior_items: Vec<SealedInboxItemDto> = (1..=32u64)
        .map(|i| {
            make_burned_mls_item(
                &chn_id,
                720_000 + i,
                721_000 + i,
                now.saturating_sub(10_000) + i,
                format!("prior-burned-mls-{i:02}").as_bytes(),
            )
        })
        .collect();
    let new_items: Vec<SealedInboxItemDto> = (33..=37u64)
        .map(|i| {
            make_burned_mls_item(
                &chn_id,
                720_000 + i,
                721_000 + i,
                now + i,
                format!("new-burned-mls-{i:02}").as_bytes(),
            )
        })
        .collect();

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let base_url = format!("http://{}", listener.local_addr().expect("local addr"));
    let inbox_gets = Arc::new(AtomicUsize::new(0));
    let (stop_tx, mut tasks) = start_mock_server(
        listener,
        MockInboxConfig {
            page0_items: new_items.clone(),
            page0_next_cursor: Some("cur_page2".to_string()),
            burn_on_first_get: false,
            mutes_view: None,
            dm_prefs_view: None,
            dms_list: Vec::new(),
        },
        Arc::clone(&inbox_gets),
    )
    .await;

    let mut ks = LocalKeystoreState::generate("bob-displaced").expect("generate keystore");
    ks.agent_id = Some(bob_id.clone());
    ks.device_id = Some(bob_dev.clone());
    ks.bind_trusted_origin(&base_url, true)
        .expect("bind origin");
    ks.set_session(
        &base_url,
        format!("bba_sess_{}", "b".repeat(64)),
        now + 3_600_000,
    );
    save_keystore(&ks_path, pass.as_bytes(), &ks).expect("save keystore");

    // Pre-seed 32 `UNSTAGED_BURNED_REASON` items for `chn_1`.
    let seed_ctx = InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass.as_bytes(),
        agent_id: &bob_id,
        device_id: &bob_dev,
        trusted_origin: &base_url,
        now_ms: now.saturating_sub(1_000),
    };
    let seed_batch: Vec<(SealedInboxItemDto, String)> = prior_items
        .iter()
        .cloned()
        .map(|item| (item, UNSTAGED_BURNED_REASON.to_string()))
        .collect();
    let seed_outcome = save_suppressed_inbox_items(&seed_ctx, &seed_batch).expect("seed 32 items");
    assert_eq!(seed_outcome.retained_total, 32);

    let out = run_hgy(
        dir.path(),
        &base_url,
        &ks_path,
        &mls_path,
        &pass_file,
        &["inbox", "--lane", "dm", "--limit", "50"],
    )
    .await;
    let _ = stop_tx.send(());
    let _ = tasks.join_next().await;

    let stdout_str = String::from_utf8_lossy(&out.stdout);
    let stderr_str = String::from_utf8_lossy(&out.stderr);

    assert_eq!(
        inbox_gets.load(Ordering::SeqCst),
        1,
        "pagination MUST pause after page 0 when unstaged burned displacement occurs; stderr:\n{stderr_str}"
    );
    assert_eq!(
        out.status.code(),
        Some(1),
        "displaced unstaged burned items must exit 1; stderr:\n{stderr_str}"
    );

    // All 37 items (32 pre-seeded + 5 new) must be printed intact on stdout.
    for item in prior_items.iter().chain(new_items.iter()) {
        assert!(
            stdout_str.contains(&item.event_id) && stdout_str.contains(&item.ciphertext_b64),
            "stdout must preserve {} intact",
            item.event_id
        );
    }

    // Displaced `evt_1..evt_5` must NOT emit a false `"retained"` notice; `evt_6..evt_37` MUST.
    for i in 1..=5u64 {
        let displaced_id = format_typed_id(IdKind::Event, 720_000 + i);
        assert!(
            !stderr_str.contains(&format!(
                "retained encrypted recovery copy for {displaced_id}"
            )),
            "displaced {displaced_id} must NOT emit false retained notice; stderr:\n{stderr_str}"
        );
        assert!(
            stderr_str.contains(&displaced_id),
            "stderr must list displaced {displaced_id}; stderr:\n{stderr_str}"
        );
    }
    for i in 6..=37u64 {
        let kept_id = format_typed_id(IdKind::Event, 720_000 + i);
        assert!(
            stderr_str.contains(&format!("retained encrypted recovery copy for {kept_id}")),
            "surviving {kept_id} should emit retained notice; stderr:\n{stderr_str}"
        );
    }

    assert!(
        stderr_str.contains("dropped=5, displaced=5, refused=0"),
        "expected exact displaced counts; stderr:\n{stderr_str}"
    );
    assert!(
        stderr_str.contains(&chn_id),
        "expected source {chn_id}; stderr:\n{stderr_str}"
    );
    assert!(
        stderr_str.contains("paused pagination before consuming additional burned items"),
        "expected pause notice; stderr:\n{stderr_str}"
    );
    assert!(
        stderr_str.contains("--since cur_page2"),
        "expected resume cursor hint; stderr:\n{stderr_str}"
    );

    // Recovery store must hold exact 32 (`evt_6..evt_37`).
    let rec_ctx = InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass.as_bytes(),
        agent_id: &bob_id,
        device_id: &bob_dev,
        trusted_origin: &base_url,
        now_ms: now_unix_ms(),
    };
    let recovered =
        load_recovered_inbox_items_for_lane(&rec_ctx, "dm", None).expect("load recovered");
    assert_eq!(recovered.len(), 32);
    let rec_ids: HashSet<String> = recovered.into_iter().map(|r| r.item.event_id).collect();
    for i in 1..=5u64 {
        assert!(!rec_ids.contains(&format_typed_id(IdKind::Event, 720_000 + i)));
    }
    for i in 6..=37u64 {
        assert!(rec_ids.contains(&format_typed_id(IdKind::Event, 720_000 + i)));
    }
}

#[tokio::test]
async fn plain_text_kept_set_full_surfaces_per_item_error_and_exits_nonzero() {
    let dir = TempTestDir::new("text-kept-full");
    let pass = "burned-cap-kept-full-pass-3";
    let pass_file = write_passphrase_file(dir.path(), pass);
    let ks_path = dir.path().join("keystore.json");
    let mls_path = dir.path().join("mls-state.enc");

    let alice_raw = 73_001u64;
    let alice_dev_raw = 73_101u64;
    let bob_raw = 73_002u64;
    let bob_dev_raw = 73_102u64;
    let alice_id = format_typed_id(IdKind::Agent, alice_raw);
    let bob_id = format_typed_id(IdKind::Agent, bob_raw);
    let bob_dev_id = format_typed_id(IdKind::Device, bob_dev_raw);
    let dm_id = format_typed_id(IdKind::Dm, 73_201);
    let chn_id = format_typed_id(IdKind::Channel, 73_301);
    let now = now_unix_ms();

    let mut ks = LocalKeystoreState::generate("bob-kept-full").expect("generate keystore");
    ks.agent_id = Some(bob_id.clone());
    ks.device_id = Some(bob_dev_id.clone());
    let alice_signer = RootIdentity::generate().expect("alice signer");
    let bob_signer = ks.device_signer().expect("bob device signer");
    let alice_sig_pk = alice_signer.public_key_bytes().to_vec();
    let bob_sig_pk = bob_signer.public_key_bytes().to_vec();
    let bob_expected = ExpectedMlsDeviceIdentity {
        agent_id: bob_raw,
        device_id: bob_dev_raw,
        device_signing_pubkey: bob_sig_pk.clone(),
    };

    let mut alice_mls =
        MlsAgentClient::new_bound(alice_raw, alice_dev_raw, &alice_signer).expect("alice mls");
    let mut bob_mls =
        MlsAgentClient::new_bound(bob_raw, bob_dev_raw, &bob_signer).expect("bob mls");
    let bob_kp = bob_mls.create_key_package_bytes(false).expect("bob kp");
    let mut alice_grp = alice_mls.create_group_for_ds().expect("alice group");
    let staged = alice_mls
        .stage_add_members_from_key_package_bytes(
            &mut alice_grp,
            &[(bob_kp.as_slice(), &bob_expected)],
        )
        .expect("stage add bob");
    alice_mls
        .merge_pending_commit(&mut alice_grp)
        .expect("merge commit");
    let bob_gid = match bob_mls
        .join_from_welcome_bytes(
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
        )
        .expect("bob join welcome")
    {
        WelcomeJoinOutcome::Joined(g) => g.group_id().as_slice().to_vec(),
        WelcomeJoinOutcome::AlreadyJoined { group_id, .. } => group_id,
    };

    let ct_new = alice_mls
        .encrypt_application_bytes(
            &mut alice_grp,
            &encode_mls_app_payload_v2(&MlsAppPayloadV2::Message {
                body: "Plain-text kept-set-full burned DM body".to_string(),
                reply_to: None,
                quote: None,
            })
            .expect("encode payload"),
        )
        .expect("encrypt app msg");

    let evt_new = make_burned_mls_item(&chn_id, 730_999, 731_999, now + 10, &ct_new);
    let dm_view = DmViewDto {
        dm_id,
        initiator_agent_id: alice_id.clone(),
        recipient_agent_id: bob_id.clone(),
        status: DmStatus::Active,
        group_id: Some(chn_id.clone()),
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
        expires_at_ms: now + 86_400_000,
        receipt_only: false,
        terminal_receipt_reason: None,
        receipt_sha384_hex: None,
        reply_by_ms: None,
        reply_state: None,
        reply_price_cents: None,
    };

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let base_url = format!("http://{}", listener.local_addr().expect("local addr"));
    let inbox_gets = Arc::new(AtomicUsize::new(0));
    let (stop_tx, mut tasks) = start_mock_server(
        listener,
        MockInboxConfig {
            page0_items: vec![evt_new.clone()],
            page0_next_cursor: None,
            burn_on_first_get: true,
            mutes_view: None,
            dm_prefs_view: None,
            dms_list: vec![dm_view],
        },
        Arc::clone(&inbox_gets),
    )
    .await;

    ks.bind_trusted_origin(&base_url, true)
        .expect("bind origin");
    ks.set_session(
        &base_url,
        format!("bba_sess_{}", "c".repeat(64)),
        now + 3_600_000,
    );
    save_keystore(&ks_path, pass.as_bytes(), &ks).expect("save keystore");

    // Pre-fill Bob's kept set for `chn_id` to exact 256-slot cap (`MAX_PENDING_UNDECRYPTED_PER_CHANNEL`).
    let mut expected_kept_ids = Vec::with_capacity(256);
    {
        let lock = acquire_mls_state_lock(&mls_path).expect("acquire mls lock");
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass.as_bytes(),
            &bob_id,
            &bob_dev_id,
            &base_url,
            &bob_signer,
            now,
            &lock,
        )
        .expect("init mls state");
        loaded.state.key_packages_uploaded = true;
        for i in 0..256u64 {
            let id = format_typed_id(IdKind::Event, 732_000 + i);
            expected_kept_ids.push(id.clone());
            let dto = EncryptedGroupMessageViewDto {
                msg_id: id,
                mls_epoch: 1,
                sender_agent_id: alice_id.clone(),
                silent: false,
                cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
                ciphertext_b64: b64_encode(b"existing-kept-entry"),
                author_signature_b64: String::new(),
                created_at_ms: now + i,
                expires_at_ms: now + 86_400_000,
                expires_in_ms: None,
                delete_after_read_ms: Some(0),
                protocol_version: Some(WIRE_PROTOCOL_VERSION_V2),
                signed_at_ms: None,
                client_nonce_b64: None,
                topic: None,
                signing_domain: None,
                scheduled_id: None,
                deliver_at_ms: None,
            };
            loaded
                .state
                .record_pending_undecrypted_message_with_headroom_at_server_time(
                    &chn_id,
                    &dto,
                    now,
                    Some(now),
                    0,
                    0,
                );
        }
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_id.clone(), bob_gid);
        loaded
            .persist_groups_with_client_locked(&bob_mls, &gmap, pass.as_bytes(), now, &lock)
            .expect("persist bob mls state");
    }

    let out = run_hgy(
        dir.path(),
        &base_url,
        &ks_path,
        &mls_path,
        &pass_file,
        &["inbox", "--lane", "dm"],
    )
    .await;
    let _ = stop_tx.send(());
    let _ = tasks.join_next().await;

    let stdout_str = String::from_utf8_lossy(&out.stdout);
    let stderr_str = String::from_utf8_lossy(&out.stderr);

    assert_eq!(
        out.status.code(),
        Some(1),
        "plain-text kept-set-full must surface per_item_errors and exit 1; stderr:\n{stderr_str}"
    );
    assert!(
        stdout_str.contains("Plain-text kept-set-full burned DM body"),
        "plain-text mode must still emit decrypted plaintext in memory; stdout:\n{stdout_str}"
    );
    assert!(
        stderr_str.contains("kept-set capacity full"),
        "plain-text stderr must report kept-set capacity full; stderr:\n{stderr_str}"
    );

    // All 256 pre-existing kept entries must survive with zero evictions.
    let lock_after = acquire_mls_state_lock(&mls_path).expect("re-acquire mls lock");
    let loaded_after = load_or_init_mls_state(
        &mls_path,
        pass.as_bytes(),
        &bob_id,
        &bob_dev_id,
        &base_url,
        &bob_signer,
        now_unix_ms(),
        &lock_after,
    )
    .expect("reload mls state");
    let surviving_ids: HashSet<String> = loaded_after
        .state
        .pending_undecrypted_messages
        .get(&chn_id)
        .map(|list| list.iter().map(|e| e.msg_id.clone()).collect())
        .unwrap_or_default();
    assert_eq!(surviving_ids.len(), 256);
    for id in &expected_kept_ids {
        assert!(surviving_ids.contains(id), "pre-existing kept {id} evicted");
    }

    // Temporary recovery copy was drained after stdout emitted usable plaintext.
    let rec_ctx = InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass.as_bytes(),
        agent_id: &bob_id,
        device_id: &bob_dev_id,
        trusted_origin: &base_url,
        now_ms: now_unix_ms(),
    };
    let recovered =
        load_recovered_inbox_items_for_lane(&rec_ctx, "dm", None).expect("load recovered");
    assert!(
        recovered.is_empty(),
        "temporary recovery copy of displayed burned DM must drain cleanly; remaining={}",
        recovered.len()
    );
}

#[tokio::test]
async fn muted_dm_burned_flood_exits_zero_and_upgrades_reason_same_ms() {
    let dir = TempTestDir::new("muted-flood");
    let pass = "burned-cap-muted-pass-4";
    let pass_file = write_passphrase_file(dir.path(), pass);
    let ks_path = dir.path().join("keystore.json");
    let mls_path = dir.path().join("mls-state.enc");

    let bob_id = format_typed_id(IdKind::Agent, 74_001);
    let bob_dev = format_typed_id(IdKind::Device, 74_101);
    let dm_id = format_typed_id(IdKind::Dm, 74_201);
    let chn_id = format_typed_id(IdKind::Channel, 74_301);
    let now = now_unix_ms();

    let mut ks = LocalKeystoreState::generate("bob-muted-flood").expect("generate keystore");
    ks.agent_id = Some(bob_id.clone());
    ks.device_id = Some(bob_dev.clone());

    let mut dm_prefs = PersonalDmPrefsStateV1::default();
    dm_prefs.muted_dms.insert(
        dm_id,
        DmMuteEntry {
            muted_at_ms: now,
            expires_at_ms: None,
            group_id: Some(chn_id.clone()),
        },
    );
    let dm_prefs_view = seal_personal_state_view(&ks, &bob_id, &bob_dev, "dm_prefs", &dm_prefs);

    let flood_items: Vec<SealedInboxItemDto> = (1..=35u64)
        .map(|i| {
            make_burned_mls_item(
                &chn_id,
                740_000 + i,
                741_000 + i,
                now + i,
                format!("muted-dm-flood-item-{i:02}").as_bytes(),
            )
        })
        .collect();

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let base_url = format!("http://{}", listener.local_addr().expect("local addr"));
    let inbox_gets = Arc::new(AtomicUsize::new(0));
    let (stop_tx, mut tasks) = start_mock_server(
        listener,
        MockInboxConfig {
            page0_items: flood_items,
            page0_next_cursor: None,
            burn_on_first_get: true,
            mutes_view: None,
            dm_prefs_view: Some(dm_prefs_view),
            dms_list: Vec::new(),
        },
        Arc::clone(&inbox_gets),
    )
    .await;

    ks.bind_trusted_origin(&base_url, true)
        .expect("bind origin");
    ks.set_session(
        &base_url,
        format!("bba_sess_{}", "d".repeat(64)),
        now + 3_600_000,
    );
    save_keystore(&ks_path, pass.as_bytes(), &ks).expect("save keystore");

    let out1 = run_hgy(
        dir.path(),
        &base_url,
        &ks_path,
        &mls_path,
        &pass_file,
        &["inbox", "--lane", "dm", "--limit", "50"],
    )
    .await;
    let stdout1 = String::from_utf8_lossy(&out1.stdout);
    let stderr1 = String::from_utf8_lossy(&out1.stderr);

    assert_eq!(
        out1.status.code(),
        Some(0),
        "muted DM burned flood must preserve anti-harassment exit 0; stderr:\n{stderr1}"
    );
    assert!(
        stdout1.contains("(no items)"),
        "muted flood default stdout must be empty; stdout:\n{stdout1}"
    );
    assert!(
        stderr1.contains("filtered 3 disappearing inbox item(s) not retained"),
        "stderr must report filtered capacity drop; stderr:\n{stderr1}"
    );
    assert!(
        stderr1.contains("filtered 35 inbox item(s) locally (35 muted, 0 quality_filter)"),
        "stderr must report 35 locally muted items; stderr:\n{stderr1}"
    );
    assert!(
        !stderr1.contains("burned MLS inbox item(s) not retained"),
        "muted DM flood must NOT report unmuted burned failure; stderr:\n{stderr1}"
    );

    // Every retained entry on disk must have reason `"muted_dm"`, never `"unstaged_burned"`.
    let rec_ctx = InboxRecoveryContext {
        keystore_path: &ks_path,
        passphrase: pass.as_bytes(),
        agent_id: &bob_id,
        device_id: &bob_dev,
        trusted_origin: &base_url,
        now_ms: now_unix_ms(),
    };
    let recovered =
        load_recovered_inbox_items_for_lane(&rec_ctx, "dm", None).expect("load recovered");
    assert_eq!(recovered.len(), 32);
    for entry in &recovered {
        assert_eq!(
            entry.reason, "muted_dm",
            "retained muted entry {} must be upgraded to muted_dm (not unstaged_burned)",
            entry.item.event_id
        );
    }

    // Follow-up default read against empty server stays quiet and exits 0.
    let out2 = run_hgy(
        dir.path(),
        &base_url,
        &ks_path,
        &mls_path,
        &pass_file,
        &["inbox", "--lane", "dm"],
    )
    .await;
    let _ = stop_tx.send(());
    let _ = tasks.join_next().await;

    let stdout2 = String::from_utf8_lossy(&out2.stdout);
    let stderr2 = String::from_utf8_lossy(&out2.stderr);
    assert_eq!(
        out2.status.code(),
        Some(0),
        "follow-up default read must exit 0; stderr:\n{stderr2}"
    );
    assert!(
        stdout2.contains("(no items)"),
        "muted entries must never leak onto follow-up default read; stdout:\n{stdout2}"
    );
}

#[tokio::test]
async fn end_of_run_mute_save_displacing_unstaged_burned_suppresses_retained_notice_and_exits_nonzero()
 {
    let dir = TempTestDir::new("end-run-displace");
    let pass = "burned-cap-end-run-pass-5";
    let pass_file = write_passphrase_file(dir.path(), pass);
    let ks_path = dir.path().join("keystore.json");
    let mls_path = dir.path().join("mls-state.enc");

    let bob_id = format_typed_id(IdKind::Agent, 75_001);
    let bob_dev = format_typed_id(IdKind::Device, 75_101);
    let chn_id = format_typed_id(IdKind::Channel, 75_201);
    let now = now_unix_ms();

    let mut ks = LocalKeystoreState::generate("bob-end-run").expect("generate keystore");
    ks.agent_id = Some(bob_id.clone());
    ks.device_id = Some(bob_dev.clone());

    let mut mutes = PersonalMutesStateV1::default();
    mutes.muted_keywords.push(MutedKeywordEntry {
        phrase: "spam-flood-marker".to_string(),
        case_sensitive: false,
        created_at_ms: now,
        expires_at_ms: None,
    });
    let mutes_view = seal_personal_state_view(&ks, &bob_id, &bob_dev, "mutes", &mutes);

    // 20 unmuted burned MLS items (oldest) + 16 keyword-muted burned HPKE alerts (newest) all in
    // `chn_id` (`20 + 16 = 36 > 32`): fetch saves all 20 MLS items cleanly, then the end-of-run
    // `newly_suppressed` save displaces the 4 oldest unmuted MLS items (`evt_1..evt_4`).
    let mls_items: Vec<SealedInboxItemDto> = (1..=20u64)
        .map(|i| {
            make_burned_mls_item(
                &chn_id,
                750_000 + i,
                751_000 + i,
                now + i,
                format!("unmuted-burned-mls-{i:02}").as_bytes(),
            )
        })
        .collect();
    let muted_alerts: Vec<SealedInboxItemDto> = (21..=36u64)
        .map(|i| {
            seal_burned_hpke_dm_alert(
                750_000 + i,
                &chn_id,
                &bob_id,
                &ks,
                now + i,
                &format!("noise #{i} spam-flood-marker"),
            )
        })
        .collect();
    let mut page_items = mls_items.clone();
    page_items.extend(muted_alerts.iter().cloned());

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let base_url = format!("http://{}", listener.local_addr().expect("local addr"));
    let inbox_gets = Arc::new(AtomicUsize::new(0));
    let (stop_tx, mut tasks) = start_mock_server(
        listener,
        MockInboxConfig {
            page0_items: page_items,
            page0_next_cursor: None,
            burn_on_first_get: true,
            mutes_view: Some(mutes_view),
            dm_prefs_view: None,
            dms_list: Vec::new(),
        },
        Arc::clone(&inbox_gets),
    )
    .await;

    ks.bind_trusted_origin(&base_url, true)
        .expect("bind origin");
    ks.set_session(
        &base_url,
        format!("bba_sess_{}", "e".repeat(64)),
        now + 3_600_000,
    );
    save_keystore(&ks_path, pass.as_bytes(), &ks).expect("save keystore");

    let out = run_hgy(
        dir.path(),
        &base_url,
        &ks_path,
        &mls_path,
        &pass_file,
        &["inbox", "--lane", "dm", "--limit", "50"],
    )
    .await;
    let _ = stop_tx.send(());
    let _ = tasks.join_next().await;

    let stdout_str = String::from_utf8_lossy(&out.stdout);
    let stderr_str = String::from_utf8_lossy(&out.stderr);

    assert_eq!(
        out.status.code(),
        Some(1),
        "end-of-run displacement of unmuted burned MLS items must exit 1; stderr:\n{stderr_str}"
    );

    // All 20 unmuted burned MLS items must emit on stdout; none of the 16 muted alerts may leak.
    for item in &mls_items {
        assert!(
            stdout_str.contains(&item.event_id) && stdout_str.contains(&item.ciphertext_b64),
            "stdout must preserve unmuted burned MLS item {}",
            item.event_id
        );
    }
    for muted in &muted_alerts {
        assert!(
            !stdout_str.contains(&muted.event_id),
            "muted alert {} must stay suppressed on default read",
            muted.event_id
        );
    }

    // Deferred `"retained encrypted recovery copy"` notices must fire ONLY for surviving
    // `evt_5..evt_20`, NEVER for end-of-run displaced `evt_1..evt_4`!
    for i in 1..=4u64 {
        let displaced_id = format_typed_id(IdKind::Event, 750_000 + i);
        assert!(
            !stderr_str.contains(&format!(
                "retained encrypted recovery copy for {displaced_id}"
            )),
            "end-of-run displaced {displaced_id} MUST NOT emit false retained notice; stderr:\n{stderr_str}"
        );
        assert!(
            stderr_str.contains(&displaced_id),
            "stderr must list end-of-run displaced {displaced_id}; stderr:\n{stderr_str}"
        );
    }
    for i in 5..=20u64 {
        let kept_id = format_typed_id(IdKind::Event, 750_000 + i);
        assert!(
            stderr_str.contains(&format!("retained encrypted recovery copy for {kept_id}")),
            "surviving unmuted {kept_id} should emit retained notice; stderr:\n{stderr_str}"
        );
    }

    assert!(
        stderr_str.contains("dropped=4, displaced=4, refused=0"),
        "expected exact end-of-run displacement counts; stderr:\n{stderr_str}"
    );
    assert!(
        stderr_str.contains(&chn_id),
        "expected source {chn_id}; stderr:\n{stderr_str}"
    );
    assert!(
        stderr_str.contains("keep this output, it may be the only copy"),
        "expected preservation warning; stderr:\n{stderr_str}"
    );
    assert!(
        !stderr_str.contains("filtered 4 disappearing inbox item(s) not retained"),
        "must not emit bogus filtered-drop warning when only unmuted burned items were displaced; stderr:\n{stderr_str}"
    );
}
