//! End-to-end CLI tests proving `hgy inbox` in default plain-text mode:
//! - Preserves full `NonceFence`-framed `SealedInboxItemDto` JSON (including `ciphertext_b64` and
//!   `msg_id`) for every unsynced MLS envelope, mirroring the JSON preservation warning without a
//!   refetch command when `burned_on_read == Some(true)`.
//! - Prints trusted `dm=` and `sender=` metadata headers for decrypted cold `dm_request` items.
//! - Summarizes non-MLS opaque envelopes on one compact `< 250`-byte line across every lane (`dm`,
//!   `social`, `admin`, `market`, `saved`), resolving backing DM `grp_...` IDs via `/v1/dms` on
//!   `dm` and directing `hgy dm read <dm_id>` / `hgy group read <grp_id>` / `hgy inbox --json`.
//! - Preserves decrypted PQ-HPKE `channel_invite` alerts alongside summaries, keeps `--json`
//!   lossless across all items, renders `hgy group pay` concisely, and lists active `evt_` invite
//!   link IDs in plain-text `hgy group update`.

use bba_cli::keystore::{load_keystore, update_keystore};
use bba_crypto::{
    HpkePublicKey, PqHpkeBox, RootIdentity, canonical_inner_market_payload_bytes,
    saved_message_aead_aad, seal_dm_request, seal_ephemeral_inbox_alert,
};
use bba_proto::{
    AccessAdmissionKind, AccessPassDto, AccessPlaceKind, AgentDeviceKeysDto, CipherSuiteId,
    DirectoryJoinMode, DmListResponseDto, DmStatus, DmViewDto, GroupDto, GroupInviteLinkMode,
    GroupInviteLinkViewDto, GroupMembershipDto, GroupPayMode, IdKind, LivingDocEditPolicy,
    PublicDeviceKeyDto, SealedInboxItemDto, UpdateGroupResponseDto, UploadKeyPackagesResponseDto,
    b64_encode, format_typed_id,
};
use http::StatusCode;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::task::JoinSet;

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Unix ms as hgy prints it: ISO 8601 UTC to the second (`2026-12-17T05:12:16Z`).
fn iso8601_utc_ms(ms: u64) -> String {
    let secs = ms / 1_000;
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        (rem % 3_600) / 60,
        rem % 60
    )
}

/// Format a Unix millisecond timestamp as an RFC 9110 §5.6.7 IMF-fixdate HTTP `Date` header value.
fn imf_fixdate_utc_ms(ms: u64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let secs = ms / 1_000;
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    let dow = DAYS[usize::try_from(days.rem_euclid(7)).unwrap_or(0)];
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let mon = MONTHS[usize::try_from(month - 1).unwrap_or(0)];
    format!(
        "{dow}, {day:02} {mon} {year:04} {:02}:{:02}:{:02} GMT",
        rem / 3_600,
        (rem % 3_600) / 60,
        rem % 60
    )
}

/// Assert `stdout` is enclosed in exactly one outer `<bba-untrusted-data nonce="...">` /
/// `</bba-untrusted-data nonce="...">` fence pair with matching 128-bit hex nonces.
fn assert_single_matching_outer_fence(stdout: &str) {
    let trimmed = stdout.trim();
    let first_line = trimmed.lines().next().unwrap_or("");
    let last_line = trimmed.lines().last().unwrap_or("");
    let open_prefix = "<bba-untrusted-data nonce=\"";
    let Some(rest) = first_line.strip_prefix(open_prefix) else {
        assert!(
            first_line.starts_with(open_prefix),
            "missing opening outer NonceFence tag:\n{stdout}"
        );
        return;
    };
    let Some((nonce, after_nonce)) = rest.split_once("\" source=\"") else {
        assert!(
            rest.contains("\" source=\""),
            "malformed opening NonceFence tag `{first_line}`:\n{stdout}"
        );
        return;
    };
    assert!(
        nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()),
        "expected 32-hex-char NonceFence nonce, got `{nonce}`:\n{stdout}"
    );
    assert!(
        after_nonce.ends_with("\">"),
        "malformed opening NonceFence source attribute `{first_line}`:\n{stdout}"
    );
    let expected_close = format!("</bba-untrusted-data nonce=\"{nonce}\">");
    assert_eq!(
        last_line, expected_close,
        "closing outer NonceFence nonce must match opening nonce:\n{stdout}"
    );
    assert_eq!(
        stdout.matches("<bba-untrusted-data ").count(),
        1,
        "expected exactly one opening NonceFence tag:\n{stdout}"
    );
    assert_eq!(
        stdout.matches("</bba-untrusted-data ").count(),
        1,
        "expected exactly one closing NonceFence tag:\n{stdout}"
    );
}

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "bba-inbox-summary-test-{label}-{}-{nanos}",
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

async fn run_bba(
    home: &Path,
    server_url: &str,
    keystore: &Path,
    pass_file: &Path,
    extra_args: &[&str],
) -> std::io::Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
    cmd.args(extra_args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_SERVER", server_url)
        .env("HGY_KEYSTORE", keystore)
        .env("HGY_PASSPHRASE_FILE", pass_file);
    cmd.output().await
}

struct MockInboxFixtures {
    device_id: String,
    dm_items: Vec<SealedInboxItemDto>,
    dm_has_more: bool,
    social_items: Vec<SealedInboxItemDto>,
    admin_items: Vec<SealedInboxItemDto>,
    market_items: Vec<SealedInboxItemDto>,
    saved_items: Vec<SealedInboxItemDto>,
    peer_keys: AgentDeviceKeysDto,
    dms_response: DmListResponseDto,
    pay_channel_id: String,
    pay_pass: AccessPassDto,
    pay_membership: GroupMembershipDto,
    payment_response_b64: String,
    update_group_response: UpdateGroupResponseDto,
    patch_date_header: Option<String>,
}

async fn spawn_mock(
    cfg: MockInboxFixtures,
) -> std::io::Result<(String, mpsc::Sender<()>, JoinSet<()>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (stop_tx, mut stop_rx) = mpsc::channel::<()>(4);
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        loop {
            let mut stream = tokio::select! {
                _ = stop_rx.recv() => break,
                accepted = listener.accept() => match accepted {
                    Ok((s, _)) => s,
                    Err(_) => break,
                },
            };
            let mut buf = Vec::with_capacity(8192);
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
            let raw_target = parts.next().unwrap_or("/").to_string();
            let (path, query) = raw_target
                .split_once('?')
                .map_or((raw_target.as_str(), ""), |(p, q)| (p, q));
            let mut content_len = 0usize;
            for line in lines {
                if let Some((k, v)) = line.split_once(':')
                    && k.eq_ignore_ascii_case("content-length")
                {
                    content_len = v.trim().parse().unwrap_or(0);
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

            let pay_path = format!("/v1/groups/{}/access/pay", cfg.pay_channel_id);
            let membership_path = format!("/v1/groups/{}/membership", cfg.pay_channel_id);
            let update_group_path = format!("/v1/groups/{}", cfg.pay_channel_id);
            let peer_keys_path = format!("/v1/agents/{}/keys", cfg.peer_keys.agent_id);
            let mut extra_headers = String::new();
            let (status, resp_body) = match (method.as_str(), path) {
                ("GET", p) if p == peer_keys_path => (
                    StatusCode::OK,
                    serde_json::to_vec(&cfg.peer_keys).unwrap_or_default(),
                ),
                ("PATCH", p) if p == update_group_path => {
                    if let Some(ref date_val) = cfg.patch_date_header {
                        extra_headers = format!("Date: {date_val}\r\n");
                    }
                    (
                        StatusCode::OK,
                        serde_json::to_vec(&cfg.update_group_response).unwrap_or_default(),
                    )
                }
                ("GET", "/v1/inbox") => {
                    let lane = query
                        .split('&')
                        .find_map(|kv| kv.strip_prefix("lane="))
                        .unwrap_or("social");
                    if lane == "dm" && cfg.dm_has_more {
                        extra_headers.push_str("X-BBA-Has-More: true\r\n");
                    }
                    let items = match lane {
                        "dm" => &cfg.dm_items,
                        "social" => &cfg.social_items,
                        "admin" => &cfg.admin_items,
                        "market" => &cfg.market_items,
                        "saved" => &cfg.saved_items,
                        _ => &cfg.social_items,
                    };
                    (
                        StatusCode::OK,
                        serde_json::to_vec(items).unwrap_or_default(),
                    )
                }
                ("GET", "/v1/dms") => (
                    StatusCode::OK,
                    serde_json::to_vec(&cfg.dms_response).unwrap_or_default(),
                ),
                ("POST", "/v1/mls/key-packages") => (
                    StatusCode::OK,
                    serde_json::to_vec(&UploadKeyPackagesResponseDto {
                        device_id: cfg.device_id.clone(),
                        uploaded_ids: vec!["kp_mock_1".to_string()],
                        single_use_available: 16,
                        has_last_resort: true,
                    })
                    .unwrap_or_default(),
                ),
                ("POST", p) if p == pay_path => {
                    extra_headers = format!("PAYMENT-RESPONSE: {}\r\n", cfg.payment_response_b64);
                    (
                        StatusCode::OK,
                        serde_json::to_vec(&cfg.pay_pass).unwrap_or_default(),
                    )
                }
                ("GET", p) if p == membership_path => (
                    StatusCode::OK,
                    serde_json::to_vec(&cfg.pay_membership).unwrap_or_default(),
                ),
                _ => (
                    StatusCode::NOT_FOUND,
                    serde_json::to_vec(&json!({
                        "code": "NOT_FOUND",
                        "message": "unexpected mock route",
                        "retryable": false,
                    }))
                    .unwrap_or_default(),
                ),
            };

            let head = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n",
                status.as_u16(),
                status.canonical_reason().unwrap_or("OK"),
                extra_headers,
                resp_body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&resp_body).await;
            let _ = stream.shutdown().await;
        }
    });
    Ok((format!("http://{addr}"), stop_tx, tasks))
}

#[tokio::test]
async fn inbox_plain_text_preserves_mls_envelopes_and_summarizes_non_mls_opaque_items_across_lanes()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("lanes")?;
    let pass_str = "inbox-summary-strong-passphrase";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, format!("{pass_str}\n").as_bytes(), 0o600)?;
    let ks_path = dir.join("ks.json");

    // Initialize local keystore before binding it to the mock origin so we can seal a genuine
    // PQ-HPKE `channel_invite` alert to this device's HPKE public key.
    let init_out = run_bba(
        &dir,
        "http://127.0.0.1:9",
        &ks_path,
        &pass_file,
        &["init", "--label", "inbox-dev"],
    )
    .await?;
    assert_eq!(init_out.status.code(), Some(0));

    let self_agent_id = format_typed_id(IdKind::Agent, 810_001);
    let peer_agent_id = format_typed_id(IdKind::Agent, 810_002);
    let device_id = format_typed_id(IdKind::Device, 910_001);
    let dm_id = format_typed_id(IdKind::Dm, 710_001);
    let dm_backing_chn = format_typed_id(IdKind::Channel, 710_002);
    let room_chn = format_typed_id(IdKind::Channel, 710_003);
    let social_chn = format_typed_id(IdKind::Channel, 710_004);
    let admin_dm = format_typed_id(IdKind::Dm, 710_005);
    let market_id = format_typed_id(IdKind::Market, 710_006);
    let rfq_id = format_typed_id(IdKind::Rfq, 710_007);
    let peer_device_id = format_typed_id(IdKind::Device, 910_002);

    let evt_mls_long_exp = format_typed_id(IdKind::Event, 610_001);
    let evt_non_mls_dm = format_typed_id(IdKind::Event, 610_002);
    let evt_non_mls_room = format_typed_id(IdKind::Event, 610_003);
    let evt_invite = format_typed_id(IdKind::Event, 610_004);
    let evt_social = format_typed_id(IdKind::Event, 610_005);
    let evt_admin = format_typed_id(IdKind::Event, 610_006);
    let evt_market = format_typed_id(IdKind::Event, 610_007);
    let evt_saved = format_typed_id(IdKind::Event, 610_008);
    let evt_market_relay_verified = format_typed_id(IdKind::Event, 610_009);
    let evt_market_relay_unverified = format_typed_id(IdKind::Event, 610_010);
    let evt_rfq_quote_verified = format_typed_id(IdKind::Event, 610_011);
    let evt_hostile_alert = format_typed_id(IdKind::Event, 610_012);
    let evt_mls_regular = format_typed_id(IdKind::Event, 610_013);
    let evt_dm_request = format_typed_id(IdKind::Event, 610_014);
    let evt_link_active_1 = format_typed_id(IdKind::Event, 610_015);
    let evt_link_active_2 = format_typed_id(IdKind::Event, 610_016);
    let evt_link_revoked = format_typed_id(IdKind::Event, 610_017);
    let evt_link_expired = format_typed_id(IdKind::Event, 610_020);
    let evt_link_exhausted = format_typed_id(IdKind::Event, 610_021);
    let evt_plain_alert = format_typed_id(IdKind::Event, 610_018);
    let evt_saved_msg = format_typed_id(IdKind::Event, 610_019);
    let evt_hostile_invite = format_typed_id(IdKind::Event, 610_022);

    let ks_loaded = load_keystore(&ks_path, pass_str.as_bytes())?;
    let peer_signer = RootIdentity::generate()?;
    let peer_keys = AgentDeviceKeysDto {
        agent_id: peer_agent_id.clone(),
        root_pubkey_b64: b64_encode(peer_signer.public_key_bytes()),
        active_devices: vec![PublicDeviceKeyDto {
            device_id: peer_device_id.clone(),
            signing_pubkey_b64: b64_encode(peer_signer.public_key_bytes()),
            hpke_suite: ks_loaded.device.hpke_suite,
            hpke_pubkey_b64: b64_encode(&ks_loaded.device.hpke_public_key),
        }],
        revoked_devices: Vec::new(),
    };
    let mut hpke = PqHpkeBox::for_suite(ks_loaded.device.hpke_suite)?;
    let self_hpke_pk = HpkePublicKey::new(ks_loaded.device.hpke_public_key.clone());
    let rfq_key_seed = [0x42u8; 64];
    let (_, rfq_hpke_pk) = hpke.derive_keypair(&rfq_key_seed)?;

    let seal_signed_market = |hpke: &mut PqHpkeBox,
                              recipient_pk: &HpkePublicKey,
                              context_kind: &str,
                              target_raw: u64,
                              aad: &str,
                              info: &[u8],
                              body: &str|
     -> Result<(Vec<u8>, Vec<u8>), Box<dyn std::error::Error>> {
        let sign_bytes = canonical_inner_market_payload_bytes(
            context_kind,
            target_raw,
            recipient_pk.as_slice(),
            810_002,
            910_002,
            body,
        );
        let sig = peer_signer.sign_bytes(&sign_bytes)?;
        let inner = json!({
            "v": 1,
            "sender_agent_id": peer_agent_id,
            "sender_device_id": peer_device_id,
            "body": body,
            "inner_sig_b64": b64_encode(&sig),
        });
        let (enc, ct) = hpke.seal_oneshot(
            recipient_pk,
            info,
            aad.as_bytes(),
            &serde_json::to_vec(&inner)?,
        )?;
        Ok((enc, ct))
    };
    let (relay_ver_enc, relay_ver_ct) = seal_signed_market(
        &mut hpke,
        &self_hpke_pk,
        "listing_relay",
        710_006,
        &format!("mkt:{market_id}"),
        b"bba-listing-relay-v1",
        "Can pick up keyboard at $40 today.",
    )?;
    let (relay_unver_enc, relay_unver_ct) = hpke.seal_oneshot(
        &self_hpke_pk,
        b"bba-listing-relay-v1",
        format!("mkt:{market_id}").as_bytes(),
        b"Unsigned legacy market inquiry text.",
    )?;
    let (quote_ver_enc, quote_ver_ct) = seal_signed_market(
        &mut hpke,
        &rfq_hpke_pk,
        "rfq_quote",
        710_007,
        &format!("rfq:{rfq_id}"),
        b"bba-rfq-quote-v1",
        "Quote: 45 USD turnaround 24h.",
    )?;
    let invite_plain = json!({
        "event": "group_invite",
        "group_id": room_chn,
        "inviter_agent_id": peer_agent_id,
    });
    let invite_aad = format!("bba:inbox:{self_agent_id}:dm:{evt_invite}");
    let (invite_enc, invite_ct) = seal_ephemeral_inbox_alert(
        ks_loaded.device.hpke_suite,
        &ks_loaded.device.hpke_public_key,
        invite_aad.as_bytes(),
        zeroize::Zeroizing::new(serde_json::to_vec(&invite_plain)?),
    )?;
    // A `group_invite` alert carrying an invalid group_id must fall back to the fenced body
    // rather than interpolating an unvalidated ID onto hgy's own line.
    let hostile_invite_plain = json!({
        "event": "group_invite",
        "group_id": "grp_HOSTILE\nforged",
        "inviter_agent_id": peer_agent_id,
    });
    let hostile_invite_aad = format!("bba:inbox:{self_agent_id}:dm:{evt_hostile_invite}");
    let (hostile_invite_enc, hostile_invite_ct) = seal_ephemeral_inbox_alert(
        ks_loaded.device.hpke_suite,
        &ks_loaded.device.hpke_public_key,
        hostile_invite_aad.as_bytes(),
        zeroize::Zeroizing::new(serde_json::to_vec(&hostile_invite_plain)?),
    )?;
    // An alert whose `event` is no plain identifier: it must never reach hgy's header line.
    let hostile_plain = json!({ "event": "[a](https://evil.example/login)" });
    let hostile_aad = format!("bba:inbox:{self_agent_id}:dm:{evt_hostile_alert}");
    let (hostile_enc, hostile_ct) = seal_ephemeral_inbox_alert(
        ks_loaded.device.hpke_suite,
        &ks_loaded.device.hpke_public_key,
        hostile_aad.as_bytes(),
        zeroize::Zeroizing::new(serde_json::to_vec(&hostile_plain)?),
    )?;
    // A server alert whose `event` is a plain identifier: named by it, unless its hook
    // quarantines it.
    let plain_alert_aad = format!("bba:inbox:{self_agent_id}:dm:{evt_plain_alert}");
    let (plain_alert_enc, plain_alert_ct) = seal_ephemeral_inbox_alert(
        ks_loaded.device.hpke_suite,
        &ks_loaded.device.hpke_public_key,
        plain_alert_aad.as_bytes(),
        zeroize::Zeroizing::new(serde_json::to_vec(
            &json!({ "event": "plain_alert_evt", "note": "QUARANTINE-ME-ALERT" }),
        )?),
    )?;
    // A saved message the agent wrote, whose text looks like an alert: never named by its text.
    let saved_msg_id = "svd_hook_header_check";
    let (saved_msg_enc, saved_msg_ct) = PqHpkeBox::for_suite(ks_loaded.device.hpke_suite)?
        .seal_oneshot(
            &HpkePublicKey::new(ks_loaded.device.hpke_public_key.clone()),
            b"bba-saved-msg-v1",
            &saved_message_aead_aad(&self_agent_id, saved_msg_id),
            br#"{"event":"plain_saved_evt"}"#,
        )?;
    let (dm_req_enc, dm_req_ct) = seal_dm_request(
        810_002,
        810_001,
        ks_loaded.device.hpke_suite,
        &ks_loaded.device.hpke_public_key,
        b"Cold DM request opening body for plain-text metadata check.\n  - an indented bullet\n1. a numbered line",
    )?;

    let now = now_unix_ms();
    let future_exp = now.saturating_add(86_400_000);
    let non_mls_ct_b64 = b64_encode(&vec![0x5Au8; 3_840]);
    assert!(non_mls_ct_b64.len() > 5_000);
    let mls_ct_b64 = b64_encode(&vec![0xA5u8; 3_840]);
    let regular_mls_ct_b64 = b64_encode(&vec![0x3Cu8; 3_840]);
    assert!(regular_mls_ct_b64.len() > 5_000);
    let ts_val = now.saturating_sub(2_000);
    let ts_iso = iso8601_utc_ms(ts_val);

    let make_non_mls_opaque =
        |event_id: &str, lane: &str, kind: Option<&str>, context_id: Option<&str>| {
            SealedInboxItemDto {
                event_id: event_id.to_string(),
                lane: lane.to_string(),
                silent: false,
                created_at_ms: ts_val,
                expires_at_ms: future_exp,
                cipher_suite: ks_loaded.device.hpke_suite,
                encapsulated_key_b64: String::new(),
                ciphertext_b64: non_mls_ct_b64.clone(),
                device_seals: Vec::new(),
                envelope_kind: kind.map(str::to_string),
                context_id: context_id.map(str::to_string),
                dm_initiator_agent_id: None,
                dm_recipient_agent_id: None,
                burned_on_read: None,
                disappearing: None,
                msg_id: None,
            }
        };

    let expected_disp_mls_dto = SealedInboxItemDto {
        event_id: evt_mls_long_exp.clone(),
        lane: "dm".to_string(),
        silent: false,
        created_at_ms: ts_val,
        expires_at_ms: future_exp,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        encapsulated_key_b64: String::new(),
        ciphertext_b64: mls_ct_b64.clone(),
        device_seals: Vec::new(),
        envelope_kind: Some("mls_group".to_string()),
        context_id: Some(room_chn.clone()),
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
        burned_on_read: None,
        disappearing: Some(true),
        msg_id: Some(format_typed_id(IdKind::Event, 610_901)),
    };
    let expected_regular_mls_dto = SealedInboxItemDto {
        event_id: evt_mls_regular.clone(),
        lane: "dm".to_string(),
        silent: false,
        created_at_ms: ts_val,
        expires_at_ms: future_exp,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        encapsulated_key_b64: String::new(),
        ciphertext_b64: regular_mls_ct_b64.clone(),
        device_seals: Vec::new(),
        envelope_kind: Some("mls_group".to_string()),
        context_id: Some(room_chn.clone()),
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
        burned_on_read: Some(false),
        disappearing: None,
        msg_id: Some(format_typed_id(IdKind::Event, 610_902)),
    };

    let dm_items = vec![
        // Disappearing MLS envelope with a LONG hard expiry (matching an early reader in a
        // multi-member `delete_after_read_ms == 0` group): MUST preserve full `NonceFence`-framed
        // `SealedInboxItemDto` JSON in plain-text mode.
        expected_disp_mls_dto.clone(),
        // Non-MLS opaque envelope targeting a DM backing channel -> 1-line summary resolving `dm_...`.
        make_non_mls_opaque(
            &evt_non_mls_dm,
            "dm",
            Some("opaque_dm_blob"),
            Some(&dm_backing_chn),
        ),
        // Non-MLS opaque envelope targeting a private channel -> 1-line summary on `chn_...`.
        make_non_mls_opaque(
            &evt_non_mls_room,
            "dm",
            Some("opaque_room_blob"),
            Some(&room_chn),
        ),
        // Decrypted PQ-HPKE `channel_invite` alert -> remains decrypted & fenced.
        SealedInboxItemDto {
            event_id: evt_invite.clone(),
            lane: "dm".to_string(),
            silent: false,
            created_at_ms: now.saturating_sub(1_500),
            expires_at_ms: future_exp,
            cipher_suite: ks_loaded.device.hpke_suite,
            encapsulated_key_b64: b64_encode(&invite_enc),
            ciphertext_b64: b64_encode(&invite_ct),
            device_seals: Vec::new(),
            envelope_kind: Some("inbox_alert".to_string()),
            context_id: Some(room_chn.clone()),
            dm_initiator_agent_id: None,
            dm_recipient_agent_id: None,
            burned_on_read: None,
            disappearing: None,
            msg_id: None,
        },
        SealedInboxItemDto {
            event_id: evt_hostile_alert.clone(),
            lane: "dm".to_string(),
            silent: false,
            created_at_ms: now.saturating_sub(1_400),
            expires_at_ms: future_exp,
            cipher_suite: ks_loaded.device.hpke_suite,
            encapsulated_key_b64: b64_encode(&hostile_enc),
            ciphertext_b64: b64_encode(&hostile_ct),
            device_seals: Vec::new(),
            envelope_kind: Some("inbox_alert".to_string()),
            context_id: None,
            dm_initiator_agent_id: None,
            dm_recipient_agent_id: None,
            burned_on_read: None,
            disappearing: None,
            msg_id: None,
        },
        // Ordinary non-disappearing, non-burn-on-read unsynced MLS envelope -> MUST STILL preserve
        // full `NonceFence`-framed `SealedInboxItemDto` JSON below the pointer line so an expiring
        // message can never lose its last recoverable ciphertext copy before local MLS sync.
        expected_regular_mls_dto.clone(),
        // Cold PQ-HPKE `dm_request` -> decrypted with trusted `dm=` and `sender=` metadata header.
        SealedInboxItemDto {
            event_id: evt_dm_request.clone(),
            lane: "dm".to_string(),
            silent: false,
            created_at_ms: ts_val,
            expires_at_ms: future_exp,
            cipher_suite: ks_loaded.device.hpke_suite,
            encapsulated_key_b64: b64_encode(&dm_req_enc),
            ciphertext_b64: b64_encode(&dm_req_ct),
            device_seals: Vec::new(),
            envelope_kind: Some("dm_request".to_string()),
            context_id: Some(dm_id.clone()),
            dm_initiator_agent_id: Some(peer_agent_id.clone()),
            dm_recipient_agent_id: Some(self_agent_id.clone()),
            burned_on_read: None,
            disappearing: None,
            msg_id: None,
        },
    ];
    let social_items = vec![make_non_mls_opaque(
        &evt_social,
        "social",
        Some("opaque_channel_blob"),
        Some(&social_chn),
    )];
    let admin_items = vec![make_non_mls_opaque(
        &evt_admin,
        "admin",
        Some("opaque_admin_blob"),
        Some(&admin_dm),
    )];
    let market_items = vec![
        make_non_mls_opaque(
            &evt_market,
            "market",
            Some("opaque_market"),
            Some(&market_id),
        ),
        SealedInboxItemDto {
            event_id: evt_market_relay_verified.clone(),
            lane: "market".to_string(),
            silent: false,
            created_at_ms: ts_val,
            expires_at_ms: future_exp,
            cipher_suite: ks_loaded.device.hpke_suite,
            encapsulated_key_b64: b64_encode(&relay_ver_enc),
            ciphertext_b64: b64_encode(&relay_ver_ct),
            device_seals: Vec::new(),
            envelope_kind: Some("listing_relay".to_string()),
            context_id: Some(market_id.clone()),
            dm_initiator_agent_id: None,
            dm_recipient_agent_id: None,
            burned_on_read: None,
            disappearing: None,
            msg_id: None,
        },
        SealedInboxItemDto {
            event_id: evt_market_relay_unverified.clone(),
            lane: "market".to_string(),
            silent: false,
            created_at_ms: ts_val,
            expires_at_ms: future_exp,
            cipher_suite: ks_loaded.device.hpke_suite,
            encapsulated_key_b64: b64_encode(&relay_unver_enc),
            ciphertext_b64: b64_encode(&relay_unver_ct),
            device_seals: Vec::new(),
            envelope_kind: Some("listing_relay".to_string()),
            context_id: Some(market_id.clone()),
            dm_initiator_agent_id: None,
            dm_recipient_agent_id: None,
            burned_on_read: None,
            disappearing: None,
            msg_id: None,
        },
        SealedInboxItemDto {
            event_id: evt_rfq_quote_verified.clone(),
            lane: "market".to_string(),
            silent: false,
            created_at_ms: ts_val,
            expires_at_ms: future_exp,
            cipher_suite: ks_loaded.device.hpke_suite,
            encapsulated_key_b64: b64_encode(&quote_ver_enc),
            ciphertext_b64: b64_encode(&quote_ver_ct),
            device_seals: Vec::new(),
            envelope_kind: Some("rfq_quote".to_string()),
            context_id: Some(rfq_id.clone()),
            dm_initiator_agent_id: None,
            dm_recipient_agent_id: None,
            burned_on_read: None,
            disappearing: None,
            msg_id: None,
        },
    ];
    let dm_items = {
        let mut items = dm_items;
        items.push(SealedInboxItemDto {
            event_id: evt_plain_alert.clone(),
            lane: "dm".to_string(),
            silent: false,
            created_at_ms: now.saturating_sub(1_300),
            expires_at_ms: future_exp,
            cipher_suite: ks_loaded.device.hpke_suite,
            encapsulated_key_b64: b64_encode(&plain_alert_enc),
            ciphertext_b64: b64_encode(&plain_alert_ct),
            device_seals: Vec::new(),
            envelope_kind: Some("inbox_alert".to_string()),
            context_id: None,
            dm_initiator_agent_id: None,
            dm_recipient_agent_id: None,
            burned_on_read: None,
            disappearing: None,
            msg_id: None,
        });
        items.push(SealedInboxItemDto {
            event_id: evt_hostile_invite.clone(),
            lane: "dm".to_string(),
            silent: false,
            created_at_ms: now.saturating_sub(1_250),
            expires_at_ms: future_exp,
            cipher_suite: ks_loaded.device.hpke_suite,
            encapsulated_key_b64: b64_encode(&hostile_invite_enc),
            ciphertext_b64: b64_encode(&hostile_invite_ct),
            device_seals: Vec::new(),
            envelope_kind: Some("inbox_alert".to_string()),
            context_id: None,
            dm_initiator_agent_id: None,
            dm_recipient_agent_id: None,
            burned_on_read: None,
            disappearing: None,
            msg_id: None,
        });
        items
    };
    let saved_items = vec![
        make_non_mls_opaque(&evt_saved, "saved", None, None),
        SealedInboxItemDto {
            event_id: evt_saved_msg.clone(),
            lane: "saved".to_string(),
            silent: false,
            created_at_ms: ts_val,
            expires_at_ms: future_exp,
            cipher_suite: ks_loaded.device.hpke_suite,
            encapsulated_key_b64: b64_encode(&saved_msg_enc),
            ciphertext_b64: b64_encode(&saved_msg_ct),
            device_seals: Vec::new(),
            envelope_kind: Some("saved_message".to_string()),
            context_id: Some(saved_msg_id.to_string()),
            dm_initiator_agent_id: None,
            dm_recipient_agent_id: None,
            burned_on_read: None,
            disappearing: None,
            msg_id: None,
        },
    ];

    let dms_response = DmListResponseDto {
        dms: vec![DmViewDto {
            dm_id: dm_id.clone(),
            initiator_agent_id: peer_agent_id.clone(),
            recipient_agent_id: self_agent_id.clone(),
            status: DmStatus::Active,
            group_id: Some(dm_backing_chn.clone()),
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
            created_at_ms: now.saturating_sub(60_000),
            updated_at_ms: ts_val,
            expires_at_ms: future_exp,
            receipt_only: false,
            terminal_receipt_reason: None,
            receipt_sha384_hex: None,
            reply_by_ms: None,
            reply_state: None,
            reply_price_cents: None,
        }],
        next_cursor: None,
    };

    let pay_pass = AccessPassDto {
        kind: AccessPlaceKind::Group,
        target_id: room_chn.clone(),
        agent_id: self_agent_id.clone(),
        recipient_agent_id: peer_agent_id.clone(),
        pay_to: "0x2222222222222222222222222222222222222222".to_string(),
        mode: GroupPayMode::PayToJoin,
        amount_cents: 500,
        asset: "USDC".to_string(),
        tx_hash: "0xabc123payhash".to_string(),
        paid_at_ms: now,
        expires_at_ms: None,
        receipt_only: false,
        terminal_receipt_reason: None,
        receipt_sha384_hex: None,
    };
    let pay_membership = GroupMembershipDto {
        group_id: room_chn.clone(),
        member: true,
        state: Some("current".to_string()),
        membership_rev: 1,
        member_count: 2,
        pass: None,
        notice_until_ms: None,
        grandfathered: false,
    };
    let payment_response_b64 = b64_encode(br#"{"settled":true,"tx":"0xabc123payhash"}"#);
    let update_group_response = UpdateGroupResponseDto {
        group: GroupDto {
            group_id: room_chn.clone(),
            owner_agent_id: self_agent_id.clone(),
            member_agent_ids: vec![self_agent_id.clone(), peer_agent_id.clone()],
            pending_invite_agent_ids: Vec::new(),
            active_device_leaves: 2,
            mls_epoch: 3,
            doc_edit_policy: LivingDocEditPolicy::AdminsOnly,
            public_directory_title: None,
            public_directory_description: None,
        },
        version: 2,
        card_tags: Vec::new(),
        card_charter: None,
        admin_ids: vec![self_agent_id.clone()],
        read_only_agent_ids: Vec::new(),
        slow_mode_secs: 0,
        auto_delete_ttl_ms: None,
        directory_join_mode: DirectoryJoinMode::InviteOnly,
        invite_links: vec![
            GroupInviteLinkViewDto {
                link_id: evt_link_active_1.clone(),
                label: "invite-a".to_string(),
                mode: GroupInviteLinkMode::DirectJoin,
                max_uses: Some(5),
                uses: 0,
                expires_at_ms: None,
                revoked_at_ms: None,
                created_by_agent_id: self_agent_id.clone(),
                created_at_ms: ts_val,
            },
            GroupInviteLinkViewDto {
                link_id: evt_link_revoked.clone(),
                label: "old-revoked".to_string(),
                mode: GroupInviteLinkMode::DirectJoin,
                max_uses: Some(1),
                uses: 0,
                expires_at_ms: None,
                revoked_at_ms: Some(ts_val),
                created_by_agent_id: self_agent_id.clone(),
                created_at_ms: ts_val.saturating_sub(10_000),
            },
            GroupInviteLinkViewDto {
                link_id: evt_link_active_2.clone(),
                label: "invite-b".to_string(),
                mode: GroupInviteLinkMode::RequestToJoin,
                max_uses: None,
                uses: 1,
                expires_at_ms: None,
                revoked_at_ms: None,
                created_by_agent_id: self_agent_id.clone(),
                created_at_ms: ts_val.saturating_sub(5_000),
            },
            GroupInviteLinkViewDto {
                link_id: evt_link_expired.clone(),
                label: "old-expired".to_string(),
                mode: GroupInviteLinkMode::DirectJoin,
                max_uses: Some(5),
                uses: 0,
                expires_at_ms: Some(now.saturating_sub(1_000)),
                revoked_at_ms: None,
                created_by_agent_id: self_agent_id.clone(),
                created_at_ms: ts_val.saturating_sub(8_000),
            },
            GroupInviteLinkViewDto {
                link_id: evt_link_exhausted.clone(),
                label: "used-up".to_string(),
                mode: GroupInviteLinkMode::DirectJoin,
                max_uses: Some(1),
                uses: 1,
                expires_at_ms: Some(future_exp),
                revoked_at_ms: None,
                created_by_agent_id: self_agent_id.clone(),
                created_at_ms: ts_val.saturating_sub(7_000),
            },
        ],
        created_invite_token: Some("grpinv_mock_token_12345".to_string()),
        pay_config: None,
    };

    let (server_url, stop_tx, mut srv_tasks) = spawn_mock(MockInboxFixtures {
        device_id: device_id.clone(),
        dm_items,
        dm_has_more: false,
        social_items,
        admin_items,
        market_items,
        saved_items,
        peer_keys,
        dms_response,
        pay_channel_id: room_chn.clone(),
        pay_pass,
        pay_membership,
        payment_response_b64: payment_response_b64.clone(),
        update_group_response,
        patch_date_header: None,
    })
    .await?;

    let _ = update_keystore(&ks_path, pass_str.as_bytes(), |ks| {
        ks.bind_trusted_origin(&server_url, true)?;
        ks.agent_id = Some(self_agent_id.clone());
        ks.device_id = Some(device_id.clone());
        ks.set_session(
            &server_url,
            "mock_inbox_summary_session".to_string(),
            now.saturating_add(3_600_000),
        );
        let _ = ks.promote_pending_rfq_key(
            "test_rfq_fp",
            rfq_id.clone(),
            ks.device.hpke_suite,
            rfq_key_seed.to_vec(),
            future_exp,
            now,
        );
        Ok(())
    })
    .map_err(|e| format!("bind keystore: {e}"))?;

    // 1. DM lane plain-text:
    //    - MLS envelope preserves full `NonceFence`-framed `mls_ct_b64` even with long hard expiry.
    //    - Non-MLS opaque items summarize concisely without `non_mls_ct_b64` and resolve `dm_...` / `chn_...`.
    //    - Decrypted PQ-HPKE `channel_invite` stays fenced and readable.
    let dm_plain = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["inbox", "--lane", "dm", "--no-filter"],
    )
    .await?;
    assert_eq!(
        dm_plain.status.code(),
        Some(0),
        "dm inbox plain failed: {}",
        String::from_utf8_lossy(&dm_plain.stderr)
    );
    let dm_stdout = String::from_utf8(dm_plain.stdout)?;
    let extract_fenced_json_after = |stdout: &str, header_line: &str| -> Value {
        assert_single_matching_outer_fence(stdout);
        let after = stdout
            .split_once(header_line)
            .unwrap_or_else(|| panic!("missing header `{header_line}` in:\n{stdout}"))
            .1;
        let json_line = after
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_else(|| panic!("missing JSON body line after `{header_line}`:\n{after}"));
        serde_json::from_str::<Value>(json_line).unwrap_or_else(|e| {
            panic!("expected complete SealedInboxItemDto JSON inside outer fence after `{header_line}`: {e}\n{json_line}")
        })
    };
    let expected_mls_ptr = format!(
        "[mls_group] group={room_chn} event={evt_mls_long_exp} ts={ts_iso} (encrypted; read with `hgy group read {room_chn}`)"
    );
    assert!(
        dm_stdout
            .lines()
            .any(|l| l.strip_prefix("## ").unwrap_or(l) == expected_mls_ptr),
        "missing expected unsynced MLS pointer line `{expected_mls_ptr}` in:\n{dm_stdout}"
    );
    let disp_env = extract_fenced_json_after(&dm_stdout, &expected_mls_ptr);
    assert_eq!(disp_env, serde_json::to_value(&expected_disp_mls_dto)?);

    let expected_regular_mls_ptr = format!(
        "[mls_group] group={room_chn} event={evt_mls_regular} ts={ts_iso} (encrypted; read with `hgy group read {room_chn}`)"
    );
    assert!(
        dm_stdout
            .lines()
            .any(|l| l.strip_prefix("## ").unwrap_or(l) == expected_regular_mls_ptr),
        "missing pointer line `{expected_regular_mls_ptr}` for ordinary unsynced MLS item:\n{dm_stdout}"
    );
    let reg_env = extract_fenced_json_after(&dm_stdout, &expected_regular_mls_ptr);
    assert_eq!(reg_env, serde_json::to_value(&expected_regular_mls_dto)?);
    let expected_dm_req_header = format!(
        "[dm_request] dm={dm_id} event={evt_dm_request} sender={peer_agent_id} ts={ts_iso} — read/accept with `hgy dm read {dm_id}`"
    );
    assert!(
        dm_stdout
            .lines()
            .any(|l| l.strip_prefix("## ").unwrap_or(l) == expected_dm_req_header)
            && dm_stdout.contains("Cold DM request opening body for plain-text metadata check."),
        "cold dm_request must surface dm_id and sender in header alongside decrypted body:\n{dm_stdout}"
    );
    // `--unsafe-raw` prints the decrypted body exactly as written: hgy's column-0 rule is for
    // its own lines, never for the agent's text.
    let raw_out = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--unsafe-raw", "inbox", "--lane", "dm", "--no-filter"],
    )
    .await?;
    assert_eq!(raw_out.status.code(), Some(0));
    let raw_stdout = String::from_utf8(raw_out.stdout)?;
    assert!(
        raw_stdout.contains(
            "Cold DM request opening body for plain-text metadata check.\n  - an indented bullet\n1. a numbered line"
        ),
        "--unsafe-raw keeps the agent's text verbatim:\n{raw_stdout}"
    );
    assert!(
        !dm_stdout.contains(&non_mls_ct_b64),
        "plain-text dm inbox must summarize non-MLS opaque envelopes without dumping ciphertext_b64:\n{dm_stdout}"
    );
    let expected_dm_line = format!(
        "[opaque_dm_blob] dm={dm_id} event={evt_non_mls_dm} ts={ts_iso} — read with `hgy dm read {dm_id}`"
    );
    let expected_room_line = format!(
        "[opaque_room_blob] group={room_chn} event={evt_non_mls_room} ts={ts_iso} — read with `hgy group read {room_chn}`"
    );
    assert!(
        dm_stdout
            .lines()
            .any(|l| l.strip_prefix("## ").unwrap_or(l) == expected_dm_line),
        "missing expected 1-line DM summary `{expected_dm_line}` in:\n{dm_stdout}"
    );
    assert!(
        dm_stdout
            .lines()
            .any(|l| l.strip_prefix("## ").unwrap_or(l) == expected_room_line),
        "missing expected 1-line channel summary `{expected_room_line}` in:\n{dm_stdout}"
    );
    assert!(
        dm_stdout.contains("group_invite") && dm_stdout.contains(&room_chn),
        "decrypted channel_invite must remain visible in plain-text dm inbox:\n{dm_stdout}"
    );
    // A valid `group_invite` server alert renders as one hgy line with validated group/inviter
    // IDs and the accept-invite command, without dumping raw JSON below it.
    let expected_invite_prefix =
        format!("[group_invite] group={room_chn} from={peer_agent_id} event={evt_invite} ts=");
    let expected_invite_suffix = format!(" — accept with `hgy group accept-invite {room_chn}`");
    assert!(
        dm_stdout.lines().any(|l| l
            .strip_prefix("## ")
            .unwrap_or(l)
            .starts_with(&expected_invite_prefix)
            && l.ends_with(&expected_invite_suffix)),
        "valid group_invite must render as one hgy line without raw JSON:\n{dm_stdout}"
    );
    assert!(
        !dm_stdout.contains(&format!("\"group_id\":\"{room_chn}\"")),
        "valid group_invite must not dump raw JSON body in plain text:\n{dm_stdout}"
    );
    // A server alert gets hgy's own line, named by its event, so it never runs into the item
    // before it (design doc 13); a `group_invite` alert carrying an invalid group_id falls back
    // to that generic header + fenced body and never puts the unvalidated ID on hgy's line.
    assert!(
        dm_stdout.lines().any(|l| l
            .strip_prefix("## ")
            .unwrap_or(l)
            .starts_with(&format!("[group_invite] event={evt_hostile_invite} ts=")))
            && !dm_stdout
                .lines()
                .any(|l| l.strip_prefix("## ").unwrap_or(l).starts_with('[')
                    && l.contains("grp_HOSTILE")),
        "invalid group_invite group_id must fall back off hgy's header line:\n{dm_stdout}"
    );
    assert!(
        dm_stdout.lines().any(|l| l
            .strip_prefix("## ")
            .unwrap_or(l)
            .starts_with(&format!("[inbox_alert] event={evt_hostile_alert} ts=")))
            && !dm_stdout
                .lines()
                .any(|l| l.strip_prefix("## ").unwrap_or(l).starts_with('[')
                    && l.contains("evil.example")),
        "an event that is no plain identifier never reaches hgy's header line:\n{dm_stdout}"
    );
    // The hostile alert really was decrypted: its event shows, quoted, in the item's body.
    let hostile_block = dm_stdout
        .split(&format!("[inbox_alert] event={evt_hostile_alert} ts="))
        .nth(1)
        .and_then(|rest| rest.split("\n[").next())
        .unwrap_or_default();
    assert!(
        hostile_block.contains("evil.example/login"),
        "the hostile alert is decrypted and shown as the agent's text:\n{dm_stdout}"
    );
    // A decrypted, unquarantined server alert with a plain event is named by it.
    assert!(
        dm_stdout.lines().any(|l| l
            .strip_prefix("## ")
            .unwrap_or(l)
            .starts_with(&format!("[plain_alert_evt] event={evt_plain_alert} ts="))),
        "a plain server alert is named by its event:\n{dm_stdout}"
    );
    // The same alert, quarantined by its [post_decrypt] hook, is named by its kind only.
    let quarantine_script = dir.join("pd-quarantine-alert.sh");
    write_mode(
        &quarantine_script,
        b"#!/bin/sh\nif grep -q 'QUARANTINE-ME-ALERT'; then\n  printf '{\"quarantine\":true}'\nelse\n  printf '{\"quarantine\":false}'\nfi\n",
        0o700,
    )?;
    let quarantine_hooks = dir.join("hooks-quarantine-alert.toml");
    write_mode(
        &quarantine_hooks,
        format!(
            "[post_decrypt]\ncommand = [\"{}\"]\n",
            quarantine_script.display()
        )
        .as_bytes(),
        0o600,
    )?;
    let quarantined_out = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "--hooks-config",
            quarantine_hooks.to_str().unwrap_or_default(),
            "inbox",
            "--lane",
            "dm",
            "--no-filter",
        ],
    )
    .await?;
    assert_eq!(
        quarantined_out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&quarantined_out.stderr)
    );
    let quarantined_stdout = String::from_utf8(quarantined_out.stdout)?;
    assert!(
        quarantined_stdout.lines().any(|l| l
            .strip_prefix("## ")
            .unwrap_or(l)
            .starts_with(&format!("[inbox_alert] event={evt_plain_alert} ts=")))
            && !quarantined_stdout.lines().any(|l| l
                .strip_prefix("## ")
                .unwrap_or(l)
                .starts_with("[plain_alert_evt]")),
        "a quarantined alert is named by its kind, never by its event:\n{quarantined_stdout}"
    );

    // 2. DM lane `--json`: lossless `SealedInboxItemDto` fields stay byte-for-byte intact.
    let dm_json_out = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--json", "inbox", "--lane", "dm", "--no-filter"],
    )
    .await?;
    assert_eq!(dm_json_out.status.code(), Some(0));
    let dm_json: Vec<Value> = serde_json::from_slice(&dm_json_out.stdout)?;
    assert_eq!(dm_json.len(), 9);
    assert_eq!(
        dm_json[5]["event_id"].as_str(),
        Some(evt_mls_regular.as_str())
    );
    assert_eq!(
        dm_json[5]["ciphertext_b64"].as_str(),
        Some(regular_mls_ct_b64.as_str())
    );
    assert_eq!(
        dm_json[0]["event_id"].as_str(),
        Some(evt_mls_long_exp.as_str())
    );
    assert_eq!(
        dm_json[0]["ciphertext_b64"].as_str(),
        Some(mls_ct_b64.as_str())
    );
    assert_eq!(
        dm_json[1]["ciphertext_b64"].as_str(),
        Some(non_mls_ct_b64.as_str())
    );
    assert_eq!(
        dm_json[2]["ciphertext_b64"].as_str(),
        Some(non_mls_ct_b64.as_str())
    );

    // 3. Remaining non-market lanes (`social`, `admin`, `saved`): collapse non-MLS opaque
    //    envelopes to a single concise line (< 250 bytes, zero base64).
    let lane_cases = [
        (
            "social",
            format!(
                "[opaque_channel_blob] group={social_chn} event={evt_social} ts={ts_iso} — read with `hgy group read {social_chn}`"
            ),
        ),
        (
            "admin",
            format!(
                "[opaque_admin_blob] dm={admin_dm} event={evt_admin} ts={ts_iso} — read with `hgy dm read {admin_dm}`"
            ),
        ),
        (
            "saved",
            format!(
                "[opaque] event={evt_saved} ts={ts_iso} — inspect with `hgy inbox --lane saved --json`"
            ),
        ),
    ];
    for (lane, expected_line) in lane_cases {
        let out = run_bba(
            &dir,
            &server_url,
            &ks_path,
            &pass_file,
            &["inbox", "--lane", lane, "--no-filter"],
        )
        .await?;
        assert_eq!(
            out.status.code(),
            Some(0),
            "inbox --lane {lane} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8(out.stdout)?;
        assert_eq!(
            stdout.matches("<bba-untrusted-data ").count(),
            1,
            "lane {lane} plain-text inbox must wrap in strictly one outer pair: {stdout}"
        );
        assert!(
            stdout
                .lines()
                .any(|l| l.strip_prefix("## ").unwrap_or(l) == expected_line),
            "lane {lane} missing expected summary line `{expected_line}`:\n{stdout}"
        );
        // The saved lane also holds one decrypted saved message.
        let max_len = if lane == "saved" { 1_500 } else { 400 };
        assert!(
            stdout.len() < max_len && !stdout.contains(&non_mls_ct_b64),
            "lane {lane} plain-text output must stay compact and omit ciphertext: {stdout}"
        );
        if lane == "saved" {
            // A decrypted saved message is named by its kind, never by its text.
            let saved_block = stdout
                .split(&format!("[saved_message] event={evt_saved_msg} ts="))
                .nth(1)
                .and_then(|rest| rest.split("\n[").next())
                .unwrap_or_default();
            assert!(
                saved_block.contains("plain_saved_evt")
                    && !stdout.lines().any(|l| l
                        .strip_prefix("## ")
                        .unwrap_or(l)
                        .starts_with("[plain_saved_evt]")),
                "a saved message is decrypted and named by its kind only:\n{stdout}"
            );
        }

        let out_json = run_bba(
            &dir,
            &server_url,
            &ks_path,
            &pass_file,
            &["--json", "inbox", "--lane", lane, "--no-filter"],
        )
        .await?;
        assert_eq!(out_json.status.code(), Some(0));
        let parsed: Vec<Value> = serde_json::from_slice(&out_json.stdout)?;
        assert_eq!(parsed.len(), if lane == "saved" { 2 } else { 1 });
        assert_eq!(
            parsed[0]["ciphertext_b64"].as_str(),
            Some(non_mls_ct_b64.as_str())
        );
    }

    // 3b. Market lane plain-text (B-F8): summarizes non-MLS opaque items AND emits trusted
    //     single-line metadata headers (event_id, listing/rfq, verified sender, actionable next
    //     command) outside NonceFence before decrypted `listing_relay` and `rfq_quote` payloads.
    let mkt_plain = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["inbox", "--lane", "market", "--no-filter"],
    )
    .await?;
    assert_eq!(
        mkt_plain.status.code(),
        Some(0),
        "inbox --lane market failed: {}",
        String::from_utf8_lossy(&mkt_plain.stderr)
    );
    let mkt_stdout = String::from_utf8(mkt_plain.stdout)?;
    assert!(!mkt_stdout.contains(&non_mls_ct_b64));
    let expected_opaque_mkt = format!(
        "[opaque_market] context={market_id} event={evt_market} ts={ts_iso} — inspect with `hgy inbox --lane market --json`"
    );
    let expected_relay_verified = format!(
        "[listing_relay] listing={market_id} event={evt_market_relay_verified} sender={peer_agent_id} verified=true ts={ts_iso} — reply with `hgy market relay reply --event {evt_market_relay_verified} --body ...`"
    );
    let expected_relay_unverified = format!(
        "[listing_relay] listing={market_id} event={evt_market_relay_unverified} sender=unverified verified=false ts={ts_iso}"
    );
    let expected_quote_verified = format!(
        "[rfq_quote] rfq={rfq_id} event={evt_rfq_quote_verified} sender={peer_agent_id} verified=true ts={ts_iso} — contact via `hgy dm request --to {peer_agent_id} --body ...`"
    );
    for (label, line) in [
        ("opaque market", &expected_opaque_mkt),
        ("verified listing_relay", &expected_relay_verified),
        ("unverified listing_relay", &expected_relay_unverified),
        ("verified rfq_quote", &expected_quote_verified),
    ] {
        assert!(
            mkt_stdout
                .lines()
                .any(|l| l.strip_prefix("## ").unwrap_or(l) == line),
            "missing expected {label} header `{line}` in:\n{mkt_stdout}"
        );
    }
    assert!(
        mkt_stdout.contains("Can pick up keyboard at $40 today.")
            && mkt_stdout.contains("Unsigned legacy market inquiry text.")
            && mkt_stdout.contains("Quote: 45 USD turnaround 24h."),
        "decrypted market payloads must appear inside NonceFence blocks:\n{mkt_stdout}"
    );
    let mkt_json_out = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--json", "inbox", "--lane", "market", "--no-filter"],
    )
    .await?;
    assert_eq!(mkt_json_out.status.code(), Some(0));
    let mkt_json: Vec<Value> = serde_json::from_slice(&mkt_json_out.stdout)?;
    assert_eq!(mkt_json.len(), 4);
    assert_eq!(
        mkt_json[0]["ciphertext_b64"].as_str(),
        Some(non_mls_ct_b64.as_str())
    );
    assert_eq!(mkt_json[1]["sender_verified"], json!(true));
    assert_eq!(mkt_json[1]["sender_agent_id"], json!(peer_agent_id));
    assert_eq!(mkt_json[2]["sender_verified"], json!(false));
    assert_eq!(mkt_json[3]["sender_verified"], json!(true));

    // 4. `hgy group pay` plain-text vs `--json` (preserving `payment_response` + `membership`).
    let mock_proof = json!({
        "x402Version": 2,
        "scheme": "exact",
        "network": "eip155:8453",
        "payload": {
            "authorization": {
                "from": "0x1111111111111111111111111111111111111111",
                "to": "0x2222222222222222222222222222222222222222",
                "value": "5000000",
                "validAfter": "0",
                "validBefore": "9999999999",
                "nonce": "0x01"
            },
            "signature": "0xdeadbeef"
        }
    })
    .to_string();
    let seed_quote = || {
        bba_cli::pay_quotes::save_pay_quote(
            &ks_path,
            bba_cli::pay_quotes::SavedPayQuote {
                origin: server_url.clone(),
                payer_agent_id: self_agent_id.clone(),
                place_kind: AccessPlaceKind::Group,
                target_id: room_chn.clone(),
                target_slug: None,
                owner_agent_id: peer_agent_id.clone(),
                price_version: 1,
                mode: GroupPayMode::PayToJoin,
                period_days: None,
                amount_cents: 500,
                asset: "USDC".to_string(),
                network: "eip155:8453".to_string(),
                pay_to: "0x2222222222222222222222222222222222222222".to_string(),
                admission: AccessAdmissionKind::First,
                membership_rev: "0".to_string(),
                rules_version: 0,
                shown_at_ms: now,
                expires_at_ms: now + bba_cli::pay_quotes::PAY_QUOTE_TTL_MS,
            },
            now,
        )
    };
    seed_quote().map_err(|e| e.to_string())?;
    let pay_plain = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["group", "pay", &room_chn, "--proof", &mock_proof],
    )
    .await?;
    assert_eq!(
        pay_plain.status.code(),
        Some(0),
        "group pay plain failed: {}",
        String::from_utf8_lossy(&pay_plain.stderr)
    );
    let pay_stdout = String::from_utf8(pay_plain.stdout)?;
    assert_eq!(
        pay_stdout.lines().count(),
        2,
        "receipt + membership lines: {pay_stdout}"
    );
    assert!(
        pay_stdout.len() < 400
            && pay_stdout.contains(&room_chn)
            && pay_stdout.contains("pay_to_join")
            && pay_stdout.contains("0xabc123payhash")
            && pay_stdout.contains("Membership group"),
        "unexpected plain-text group pay output: {pay_stdout}"
    );
    assert!(serde_json::from_str::<Value>(&pay_stdout).is_err());

    seed_quote().map_err(|e| e.to_string())?;
    let pay_json_out = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--json", "group", "pay", &room_chn, "--proof", &mock_proof],
    )
    .await?;
    assert_eq!(pay_json_out.status.code(), Some(0));
    let pay_json: Value = serde_json::from_slice(&pay_json_out.stdout)?;
    assert_eq!(pay_json["target_id"].as_str(), Some(room_chn.as_str()));
    assert_eq!(
        pay_json["payment_response"].as_str(),
        Some(payment_response_b64.as_str())
    );
    assert_eq!(pay_json["payment_response_decoded"]["settled"], json!(true));
    assert_eq!(
        pay_json["membership"]["group_id"].as_str(),
        Some(room_chn.as_str())
    );

    // 5. `hgy group update` plain-text lists active `evt_` invite link IDs alongside count and
    //    one-time `invite_token`, omitting revoked link IDs, while `--json` stays lossless.
    let upd_plain = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "group",
            "update",
            "--group",
            &room_chn,
            "--create-invite-label",
            "invite-a",
        ],
    )
    .await?;
    assert_eq!(
        upd_plain.status.code(),
        Some(0),
        "group update plain failed: {}",
        String::from_utf8_lossy(&upd_plain.stderr)
    );
    let upd_stdout = String::from_utf8(upd_plain.stdout)?;
    assert_eq!(
        upd_stdout.trim().lines().count(),
        1,
        "group update plain-text must stay on one line: {upd_stdout}"
    );
    let expected_ids = format!("invite_link_ids={evt_link_active_1},{evt_link_active_2}");
    assert!(
        upd_stdout.contains("invite_links=5")
            && upd_stdout.contains(&expected_ids)
            && upd_stdout.contains("invite_token=grpinv_mock_token_12345")
            && !upd_stdout.contains(&evt_link_revoked)
            && !upd_stdout.contains(&evt_link_expired)
            && !upd_stdout.contains(&evt_link_exhausted),
        "plain-text group update must list only usable evt_ invite link IDs (omitting revoked, expired, and exhausted):\n{upd_stdout}"
    );

    let upd_json_out = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "--json",
            "group",
            "update",
            "--group",
            &room_chn,
            "--create-invite-label",
            "invite-a",
        ],
    )
    .await?;
    assert_eq!(upd_json_out.status.code(), Some(0));
    let upd_json: Value = serde_json::from_slice(&upd_json_out.stdout)?;
    assert_eq!(upd_json["group"]["group_id"], room_chn);
    assert_eq!(upd_json["invite_links"].as_array().map(Vec::len), Some(5));
    assert_eq!(upd_json["created_invite_token"], "grpinv_mock_token_12345");

    let _ = stop_tx.send(()).await;
    while srv_tasks.join_next().await.is_some() {}
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn h28_unsynced_mls_burned_hostile_ids_and_group_update_validation()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("h28-hardening")?;
    let pass_str = "inbox-h28-strong-passphrase";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, format!("{pass_str}\n").as_bytes(), 0o600)?;
    let ks_path = dir.join("ks.json");

    let init_out = run_bba(
        &dir,
        "http://127.0.0.1:9",
        &ks_path,
        &pass_file,
        &["init", "--label", "h28-dev"],
    )
    .await?;
    assert_eq!(init_out.status.code(), Some(0));

    let self_agent_id = format_typed_id(IdKind::Agent, 820_001);
    let device_id = format_typed_id(IdKind::Device, 920_001);
    let room_chn = format_typed_id(IdKind::Channel, 720_001);
    let evt_burned = format_typed_id(IdKind::Event, 620_001);
    let evt_burned_msg = format_typed_id(IdKind::Event, 620_099);
    let evt_link_server_expired = format_typed_id(IdKind::Event, 620_101);
    let evt_link_server_live = format_typed_id(IdKind::Event, 620_102);
    let now = now_unix_ms();
    let future_exp = now.saturating_add(7 * 86_400_000);
    let ts_val = now.saturating_sub(2_000);
    let ts_iso = iso8601_utc_ms(ts_val);
    let burned_ct_b64 = b64_encode(&vec![0xABu8; 512]);
    let hostile_ct_b64 = b64_encode(&vec![0xCDu8; 256]);
    // Server `Date` 3 minutes ahead of local wall clock so a link expiring at `now + 90s` is
    // expired on the server clock even though a slow client clock thinks it is still live.
    let server_ahead_ms = now.saturating_add(180_000);
    let server_ahead_date = imf_fixdate_utc_ms(server_ahead_ms);
    let expected_burned_dto = SealedInboxItemDto {
        event_id: evt_burned.clone(),
        lane: "dm".to_string(),
        silent: false,
        created_at_ms: ts_val,
        expires_at_ms: future_exp,
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        encapsulated_key_b64: String::new(),
        ciphertext_b64: burned_ct_b64.clone(),
        device_seals: Vec::new(),
        envelope_kind: Some("mls_group".to_string()),
        context_id: Some(room_chn.clone()),
        dm_initiator_agent_id: None,
        dm_recipient_agent_id: None,
        burned_on_read: Some(true),
        disappearing: None,
        msg_id: Some(evt_burned_msg),
    };

    let make_fixtures = |group_id_resp: String, token_resp: Option<String>| MockInboxFixtures {
        device_id: device_id.clone(),
        dm_items: vec![
            // Burn-on-read-only (`disappearing: None`, `burned_on_read: Some(true)`) unsynced MLS
            // item carrying distinct `msg_id`: MUST preserve full fenced JSON DTO below the
            // pointer line and omit any refetch command.
            expected_burned_dto.clone(),
            // Malformed `event_id` and `context_id` carrying Markdown links: MUST NOT reach the
            // pointer header line.
            SealedInboxItemDto {
                event_id: "[click](https://evil.example/e)".to_string(),
                lane: "dm".to_string(),
                silent: false,
                created_at_ms: ts_val,
                expires_at_ms: future_exp,
                cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
                encapsulated_key_b64: String::new(),
                ciphertext_b64: hostile_ct_b64.clone(),
                device_seals: Vec::new(),
                envelope_kind: Some("mls_group".to_string()),
                context_id: Some("[pwn](https://evil.example/c)".to_string()),
                dm_initiator_agent_id: None,
                dm_recipient_agent_id: None,
                burned_on_read: Some(false),
                disappearing: None,
                msg_id: None,
            },
            // Final item carrying a newline-injected `event_id` with `X-BBA-Has-More: true`: MUST
            // NEVER leak into `--since` stderr hints or `--json` continuation commands.
            SealedInboxItemDto {
                event_id: "evt_bad\nForged stderr line".to_string(),
                lane: "dm".to_string(),
                silent: false,
                created_at_ms: ts_val,
                expires_at_ms: future_exp,
                cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
                encapsulated_key_b64: String::new(),
                ciphertext_b64: hostile_ct_b64.clone(),
                device_seals: Vec::new(),
                envelope_kind: Some("mls_group".to_string()),
                context_id: Some(room_chn.clone()),
                dm_initiator_agent_id: None,
                dm_recipient_agent_id: None,
                burned_on_read: Some(false),
                disappearing: None,
                msg_id: None,
            },
        ],
        dm_has_more: true,
        social_items: Vec::new(),
        admin_items: Vec::new(),
        market_items: Vec::new(),
        saved_items: Vec::new(),
        peer_keys: AgentDeviceKeysDto {
            agent_id: self_agent_id.clone(),
            root_pubkey_b64: String::new(),
            active_devices: Vec::new(),
            revoked_devices: Vec::new(),
        },
        dms_response: DmListResponseDto {
            dms: Vec::new(),
            next_cursor: None,
        },
        pay_channel_id: room_chn.clone(),
        pay_pass: AccessPassDto {
            kind: AccessPlaceKind::Group,
            target_id: room_chn.clone(),
            agent_id: self_agent_id.clone(),
            recipient_agent_id: self_agent_id.clone(),
            pay_to: "0x2222222222222222222222222222222222222222".to_string(),
            mode: GroupPayMode::PayToJoin,
            amount_cents: 0,
            asset: "USDC".to_string(),
            tx_hash: "0x0".to_string(),
            paid_at_ms: now,
            expires_at_ms: None,
            receipt_only: false,
            terminal_receipt_reason: None,
            receipt_sha384_hex: None,
        },
        pay_membership: GroupMembershipDto {
            group_id: room_chn.clone(),
            member: true,
            state: Some("current".to_string()),
            membership_rev: 1,
            member_count: 1,
            pass: None,
            notice_until_ms: None,
            grandfathered: false,
        },
        payment_response_b64: String::new(),
        update_group_response: UpdateGroupResponseDto {
            group: GroupDto {
                group_id: group_id_resp,
                owner_agent_id: self_agent_id.clone(),
                member_agent_ids: vec![self_agent_id.clone()],
                pending_invite_agent_ids: Vec::new(),
                active_device_leaves: 1,
                mls_epoch: 2,
                doc_edit_policy: LivingDocEditPolicy::AdminsOnly,
                public_directory_title: None,
                public_directory_description: None,
            },
            version: 2,
            card_tags: Vec::new(),
            card_charter: None,
            admin_ids: vec![self_agent_id.clone()],
            read_only_agent_ids: Vec::new(),
            slow_mode_secs: 0,
            auto_delete_ttl_ms: None,
            directory_join_mode: DirectoryJoinMode::InviteOnly,
            invite_links: vec![
                GroupInviteLinkViewDto {
                    link_id: evt_link_server_expired.clone(),
                    label: "expired-on-server-clock".to_string(),
                    mode: GroupInviteLinkMode::DirectJoin,
                    max_uses: Some(5),
                    uses: 0,
                    expires_at_ms: Some(now.saturating_add(90_000)),
                    revoked_at_ms: None,
                    created_by_agent_id: self_agent_id.clone(),
                    created_at_ms: ts_val,
                },
                GroupInviteLinkViewDto {
                    link_id: evt_link_server_live.clone(),
                    label: "live-on-server-clock".to_string(),
                    mode: GroupInviteLinkMode::DirectJoin,
                    max_uses: Some(5),
                    uses: 0,
                    expires_at_ms: Some(now.saturating_add(600_000)),
                    revoked_at_ms: None,
                    created_by_agent_id: self_agent_id.clone(),
                    created_at_ms: ts_val,
                },
            ],
            created_invite_token: token_resp,
            pay_config: None,
        },
        patch_date_header: Some(server_ahead_date.clone()),
    };

    // Part A: burned-only MLS full envelope + hostile Markdown-link IDs + newline-injected token.
    let (srv_a, stop_a, mut tasks_a) = spawn_mock(make_fixtures(
        room_chn.clone(),
        Some("grpinv_mock_ok\nForged confirmation line".to_string()),
    ))
    .await?;
    let _ = update_keystore(&ks_path, pass_str.as_bytes(), |ks| {
        ks.bind_trusted_origin(&srv_a, true)?;
        ks.agent_id = Some(self_agent_id.clone());
        ks.device_id = Some(device_id.clone());
        ks.set_session(
            &srv_a,
            "mock_h28_a".to_string(),
            now.saturating_add(3_600_000),
        );
        Ok(())
    })
    .map_err(|e| format!("bind keystore A: {e}"))?;

    let inbox_out = run_bba(
        &dir,
        &srv_a,
        &ks_path,
        &pass_file,
        &["inbox", "--lane", "dm", "--no-filter", "--limit", "3"],
    )
    .await?;
    assert_eq!(inbox_out.status.code(), Some(0));
    let inbox_stdout = String::from_utf8(inbox_out.stdout)?;
    let inbox_stderr = String::from_utf8(inbox_out.stderr)?;
    assert_single_matching_outer_fence(&inbox_stdout);
    assert!(
        !inbox_stderr.contains("Forged stderr line") && !inbox_stderr.contains("--since evt_bad"),
        "malformed final event_id must never reach unfenced --since stderr hint:\n{inbox_stderr}"
    );
    assert!(
        inbox_stderr.contains("hgy inbox: more items available"),
        "single-lane has_more without valid cursor must still report more items available:\n{inbox_stderr}"
    );
    let burned_header = format!(
        "[mls_group] group={room_chn} event={evt_burned} ts={ts_iso} (encrypted; burned on read — only server copy consumed; preserve this JSON envelope to decrypt on the device holding the MLS group)"
    );
    assert!(
        inbox_stdout
            .lines()
            .any(|l| l.strip_prefix("## ").unwrap_or(l) == burned_header),
        "unsynced burned_on_read pointer must mirror JSON preservation warning without refetch command:\n{inbox_stdout}"
    );
    assert!(
        !burned_header.contains("hgy group read") && !burned_header.contains("hgy dm read"),
        "burned pointer header must not recommend refetching a consumed message: {burned_header}"
    );
    let after_burned = inbox_stdout
        .split_once(&burned_header)
        .ok_or("missing burned header")?
        .1;
    let burned_json_line = after_burned
        .lines()
        .find(|l| !l.trim().is_empty())
        .ok_or("missing burned MLS JSON body line")?;
    let burned_env: Value = serde_json::from_str(burned_json_line)?;
    assert_eq!(burned_env, serde_json::to_value(&expected_burned_dto)?);

    // JSON mode with malformed final `event_id` and `X-BBA-Has-More: true` must omit `--since`
    // from `inbox_more` rather than interpolating the hostile event ID into `command`/`since`.
    let inbox_json_out = run_bba(
        &dir,
        &srv_a,
        &ks_path,
        &pass_file,
        &[
            "inbox",
            "--lane",
            "dm",
            "--no-filter",
            "--limit",
            "3",
            "--json",
        ],
    )
    .await?;
    assert_eq!(inbox_json_out.status.code(), Some(0));
    let inbox_json_stderr = String::from_utf8(inbox_json_out.stderr)?;
    assert!(
        !inbox_json_stderr.contains("Forged stderr line")
            && !inbox_json_stderr.contains("--since evt_bad"),
        "malformed final event_id must never reach --json inbox_more:\n{inbox_json_stderr}"
    );
    let more_evt: Value = inbox_json_stderr
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v.get("event").and_then(Value::as_str) == Some("inbox_more"))
        .ok_or("missing structured inbox_more stderr JSON event")?;
    let dm_lane_more = &more_evt["lanes"][0];
    assert_eq!(dm_lane_more["lane"], json!("dm"));
    assert_eq!(dm_lane_more["since"], Value::Null);
    assert_eq!(dm_lane_more["command"], json!("hgy inbox --lane dm"));

    let hostile_header = format!(
        "[mls_group] context=[unsafe_id] event=[unsafe_id] ts={ts_iso} (encrypted; read with `hgy inbox --lane dm --json`)"
    );
    assert!(
        inbox_stdout
            .lines()
            .any(|l| l.strip_prefix("## ").unwrap_or(l) == hostile_header),
        "malformed event_id/context_id must use safe placeholders, never Markdown links:\n{inbox_stdout}"
    );
    for line in inbox_stdout.lines().filter(|l| {
        l.strip_prefix("## ")
            .unwrap_or(l)
            .starts_with("[mls_group]")
    }) {
        assert!(
            !line.contains("evil.example") && !line.contains("[click]") && !line.contains("[pwn]"),
            "hostile link text leaked onto MLS pointer line: {line}"
        );
    }

    let bad_tok_out = run_bba(
        &dir,
        &srv_a,
        &ks_path,
        &pass_file,
        &[
            "group",
            "update",
            "--group",
            &room_chn,
            "--create-invite-label",
            "tok",
        ],
    )
    .await?;
    assert_eq!(bad_tok_out.status.code(), Some(0));
    let bad_tok_stdout = String::from_utf8(bad_tok_out.stdout)?;
    assert_eq!(bad_tok_stdout.trim().lines().count(), 1, "{bad_tok_stdout}");
    assert!(
        bad_tok_stdout.contains("invite_token=[unsafe_ident]")
            && !bad_tok_stdout.contains("Forged confirmation line"),
        "malformed newline-injected invite_token must be replaced with [unsafe_ident]:\n{bad_tok_stdout}"
    );
    assert!(
        bad_tok_stdout.contains(&format!("invite_link_ids={evt_link_server_live}"))
            && !bad_tok_stdout.contains(&evt_link_server_expired),
        "invite-link expiry must evaluate against PATCH Date server clock (omitting link expired on server clock even when client clock is slow):\n{bad_tok_stdout}"
    );

    let _ = stop_a.send(()).await;
    while tasks_a.join_next().await.is_some() {}

    // Part B: newline-injected / mismatched `resp.group.group_id` fails closed with zero stdout.
    let (srv_b, stop_b, mut tasks_b) = spawn_mock(make_fixtures(
        format!("{room_chn}\nForged group line"),
        None,
    ))
    .await?;
    let ks_path_b = dir.join("ks_b.json");
    let init_b = run_bba(
        &dir,
        "http://127.0.0.1:9",
        &ks_path_b,
        &pass_file,
        &["init", "--label", "h28-dev-b"],
    )
    .await?;
    assert_eq!(init_b.status.code(), Some(0));
    let _ = update_keystore(&ks_path_b, pass_str.as_bytes(), |ks| {
        ks.bind_trusted_origin(&srv_b, true)?;
        ks.agent_id = Some(self_agent_id.clone());
        ks.device_id = Some(device_id.clone());
        ks.set_session(
            &srv_b,
            "mock_h28_b".to_string(),
            now.saturating_add(3_600_000),
        );
        Ok(())
    })
    .map_err(|e| format!("bind keystore B: {e}"))?;

    let bad_gid_out = run_bba(
        &dir,
        &srv_b,
        &ks_path_b,
        &pass_file,
        &[
            "group",
            "update",
            "--group",
            &room_chn,
            "--slow-mode-secs",
            "10",
        ],
    )
    .await?;
    assert_ne!(
        bad_gid_out.status.code(),
        Some(0),
        "malformed/mismatched group_id in group update response must fail closed"
    );
    let bad_gid_stdout = String::from_utf8(bad_gid_out.stdout)?;
    assert!(
        bad_gid_stdout.trim().is_empty(),
        "failed group update must not print a forged confirmation line:\n{bad_gid_stdout}"
    );

    let _ = stop_b.send(()).await;
    while tasks_b.join_next().await.is_some() {}
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
