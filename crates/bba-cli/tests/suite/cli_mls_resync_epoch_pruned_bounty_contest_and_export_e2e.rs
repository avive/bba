//! End-to-end CLI security and recovery tests against a strict loopback HTTP mock server:
//! - `X-BBA-Epoch-Pruned: true` on an empty `GET /mls/commits` page triggers automatic RFC 9420
//!   External Commit resync instead of stalling as up-to-date.
//! - A server-accepted, outer-signed MLS commit rejected locally by BBA signed-ACL verification
//!   steps over the bad commit via External Commit resync (re-verifying every live member leaf)
//!   instead of wedging the channel.
//! - Cross-channel `group_id` reuse on a pending Welcome is refused and acknowledged rather than
//!   binding an existing channel's `group_id` to another channel.
//! - `bba channel sync-mls` evicts cached living-doc snapshots on live `404 NotFound` and refuses
//!   re-wrapping recreated docs whose live ciphertext digest does not match the cache.
//! - Live channel messages carrying forged `BBASDM02` magic bytes without server scheduled-DM
//!   marking trigger zero `/keys` lookups and never stall `bba channel read`.
//! - `bba bounty contest <id> --note ...` enforces `[pre_send]` and local outbound DLP, signs
//!   `bba-bounty-complaint-v2` with `complainant_consented_disclosure = false`, and verifies
//!   end-to-end.
//! - `bba dm list` strips unfenced peer Base64 ciphertext fields unless `--unsafe-raw` is passed.
//! - `bba export` automatically backs off and retries `429 RateLimited` responses.

use bba_cli::keystore::load_keystore;
use bba_cli::mls_state::{
    acquire_mls_state_lock, living_doc_envelope_sha384, load_or_init_mls_state,
    save_mls_state_locked,
};
use bba_crypto::{
    ExpectedMlsDeviceIdentity, MlsAgentClient, MlsCommitExtV2SignInput, RootIdentity,
    canonical_auth_challenge_bytes, canonical_bounty_complaint_v2_bytes,
    canonical_mls_commit_ext_v2_bytes, canonical_mls_group_info_v2_bytes,
    mls_group_info_bundle_digest_sha384, seal_dm_request, verify_ml_dsa_87,
};
use bba_proto::{
    AckMlsWelcomeResponseDto, AgentDeviceKeysDto, AgentExportPageDto, AuthChallengeRequestDto,
    AuthChallengeResponseDto, AuthSessionRequestDto, AuthSessionResponseDto, BountyComplaintDto,
    BountyComplaintJudgmentDto, BountyComplaintResponseDto, CipherSuiteId, DeviceInboxSealDto,
    DmListResponseDto, DmStatus, DmViewDto, EncryptedChannelMessageViewDto, ExportSection,
    GroupInfoViewDto, HEADER_EPOCH_PRUNED, IdKind, LivingDocEditPolicy, LivingDocViewDto,
    MlsCommitViewDto, MlsWelcomeViewDto, PrivateChannelDto, PublicDeviceKeyDto,
    WIRE_PROTOCOL_VERSION_V2, b64_decode, b64_encode, format_typed_id, parse_typed_id,
};
use http::StatusCode;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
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
        "bba-mls-resync-test-{label}-{}-{nanos}",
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

fn sign_group_info_view(
    channel_raw: u64,
    epoch: u64,
    pub_agent_raw: u64,
    pub_dev_raw: u64,
    pub_signer: &RootIdentity,
    gi_bytes: &[u8],
    tree_bytes: &[u8],
) -> Result<GroupInfoViewDto, Box<dyn std::error::Error>> {
    let ts = 1_770_000_000_000u64;
    let nonce = [0x5Au8; 16];
    let sign_bytes = canonical_mls_group_info_v2_bytes(
        CipherSuiteId::MlDsa87,
        channel_raw,
        epoch,
        CipherSuiteId::MlsPqCnsa2Level5,
        gi_bytes,
        Some(tree_bytes),
        ts,
        &nonce,
    );
    let sig = pub_signer.sign_bytes(&sign_bytes)?;
    Ok(GroupInfoViewDto {
        channel_id: format_typed_id(IdKind::Channel, channel_raw),
        epoch,
        publisher_agent_id: format_typed_id(IdKind::Agent, pub_agent_raw),
        publisher_device_id: format_typed_id(IdKind::Device, pub_dev_raw),
        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
        group_info_b64: b64_encode(gi_bytes),
        ratchet_tree_b64: Some(b64_encode(tree_bytes)),
        signature_suite: CipherSuiteId::MlDsa87,
        signed_at_ms: ts,
        client_nonce_b64: b64_encode(&nonce),
        updated_at_ms: ts,
        publisher_signature_b64: b64_encode(&sig),
    })
}

struct MockSecState {
    alice_agent_id: u64,
    alice_device_id: u64,
    alice_sig_pk: Vec<u8>,
    bounty_id: u64,
    spoof_chn: u64,
    bogus_agent_id: u64,
    auth_challenges: HashMap<String, [u8; 32]>,
    session_token: Option<String>,
    agent_keys: HashMap<u64, AgentDeviceKeysDto>,
    group_infos: HashMap<u64, GroupInfoViewDto>,
    commits_by_chn: HashMap<u64, Vec<MlsCommitViewDto>>,
    pruned_channels: Vec<u64>,
    external_commit_channels: Vec<u64>,
    pending_welcomes: Vec<MlsWelcomeViewDto>,
    acked_welcomes: Vec<String>,
    docs: HashMap<(u64, String), LivingDocViewDto>,
    doc_put_count: usize,
    channel_messages: HashMap<u64, Vec<EncryptedChannelMessageViewDto>>,
    bogus_keys_lookups: usize,
    verified_bounty_contests: Vec<(u64, String)>,
    dm_list: Vec<DmViewDto>,
    export_manifest_hits: usize,
    export_posts_hits: usize,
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

fn handle_mock(
    method: &str,
    raw_target: &str,
    auth_hdr: Option<&str>,
    body_bytes: &[u8],
    st: &mut MockSecState,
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
            if aid != st.alice_agent_id || did != st.alice_device_id {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "unknown device");
            }
            let chal_id = format!("chal_{}", st.auth_challenges.len() + 1);
            let chal_bytes = [0x44u8; 32];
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
                st.alice_agent_id,
                st.alice_device_id,
                &dto.challenge_id,
                &chal_bytes,
            );
            let sig = b64_decode(&dto.device_signature_b64).unwrap_or_default();
            if verify_ml_dsa_87(&st.alice_sig_pk, &canonical, &sig).is_err() {
                return err_resp(
                    StatusCode::UNAUTHORIZED,
                    "INVALID_SIGNATURE",
                    "invalid device signature",
                );
            }
            let tok = "bba_mock_resync_sec_token".to_string();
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
        ("GET", p) if p.starts_with("/v1/agents/") && p.ends_with("/keys") => {
            if !authed {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing session");
            }
            let aid_str = p.trim_start_matches("/v1/agents/").trim_end_matches("/keys");
            let aid = parse_typed_id(IdKind::Agent, aid_str).unwrap_or(0);
            if aid == st.bogus_agent_id {
                st.bogus_keys_lookups += 1;
                return err_resp(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "SERVICE_UNAVAILABLE",
                    "bogus scheduled-dm key lookup must never happen",
                );
            }
            if let Some(keys) = st.agent_keys.get(&aid) {
                json_resp(StatusCode::OK, Vec::new(), keys)
            } else {
                err_resp(StatusCode::NOT_FOUND, "NOT_FOUND", "agent keys missing")
            }
        }
        ("GET", "/v1/mls/welcomes") => {
            if !authed {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing session");
            }
            json_resp(StatusCode::OK, Vec::new(), &st.pending_welcomes)
        }
        ("POST", p) if p.starts_with("/v1/mls/welcomes/") && p.ends_with("/ack") => {
            if !authed {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing session");
            }
            let wid = p
                .trim_start_matches("/v1/mls/welcomes/")
                .trim_end_matches("/ack")
                .to_string();
            let meta = st
                .pending_welcomes
                .iter()
                .find(|w| w.welcome_id == wid)
                .map(|w| (w.channel_id.clone(), w.epoch));
            st.acked_welcomes.push(wid.clone());
            st.pending_welcomes.retain(|w| w.welcome_id != wid);
            let (channel_id, epoch) = meta
                .unwrap_or_else(|| (format_typed_id(IdKind::Channel, st.spoof_chn), 0));
            json_resp(
                StatusCode::OK,
                Vec::new(),
                &AckMlsWelcomeResponseDto {
                    welcome_id: wid,
                    channel_id,
                    epoch,
                    acknowledged: true,
                    released: true,
                },
            )
        }
        ("GET", p) if p.starts_with("/v1/channels/") && p.ends_with("/mls/commits") => {
            if !authed {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing session");
            }
            let chn_str = p
                .trim_start_matches("/v1/channels/")
                .trim_end_matches("/mls/commits");
            let chn_raw = parse_typed_id(IdKind::Channel, chn_str).unwrap_or(0);
            let since_epoch: u64 = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("since_epoch=").and_then(|v| v.parse().ok()))
                .unwrap_or(0);
            if st.pruned_channels.contains(&chn_raw) && since_epoch == 0 {
                // Simulate every missed commit after epoch 0 having expired/pruned: empty array
                // paired with `X-BBA-Epoch-Pruned: true`!
                return json_resp(
                    StatusCode::OK,
                    vec![(HEADER_EPOCH_PRUNED, "true".into())],
                    &Vec::<MlsCommitViewDto>::new(),
                );
            }
            let rows: Vec<MlsCommitViewDto> = st
                .commits_by_chn
                .get(&chn_raw)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|c| c.epoch > since_epoch)
                .collect();
            json_resp(StatusCode::OK, Vec::new(), &rows)
        }
        ("GET", p) if p.starts_with("/v1/channels/") && p.ends_with("/mls/group-info") => {
            if !authed {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing session");
            }
            let chn_str = p
                .trim_start_matches("/v1/channels/")
                .trim_end_matches("/mls/group-info");
            let chn_raw = parse_typed_id(IdKind::Channel, chn_str).unwrap_or(0);
            if let Some(gi) = st.group_infos.get(&chn_raw) {
                json_resp(StatusCode::OK, Vec::new(), gi)
            } else {
                err_resp(StatusCode::NOT_FOUND, "NOT_FOUND", "group-info missing")
            }
        }
        ("POST", p) if p.starts_with("/v1/channels/") && p.ends_with("/mls/external-commit") => {
            if !authed {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing session");
            }
            let chn_str = p
                .trim_start_matches("/v1/channels/")
                .trim_end_matches("/mls/external-commit");
            let chn_raw = parse_typed_id(IdKind::Channel, chn_str).unwrap_or(0);
            let req_val: Value = match serde_json::from_slice(body_bytes) {
                Ok(v) => v,
                Err(e) => return err_resp(StatusCode::BAD_REQUEST, "INVALID_INPUT", &e.to_string()),
            };
            let exp_ep = req_val["expected_epoch"].as_u64().unwrap_or(0);
            let new_ep = exp_ep + 1;
            st.external_commit_channels.push(chn_raw);
            // Clear pruned/bad-commit state once client resyncs cleanly.
            st.pruned_channels.retain(|&c| c != chn_raw);
            st.commits_by_chn.remove(&chn_raw);
            if let Some(gi) = st.group_infos.get_mut(&chn_raw) {
                gi.epoch = new_ep;
            }
            json_resp(
                StatusCode::OK,
                Vec::new(),
                &PrivateChannelDto {
                    channel_id: chn_str.to_string(),
                    sysop_agent_id: format_typed_id(IdKind::Agent, st.alice_agent_id),
                    member_agent_ids: vec![format_typed_id(IdKind::Agent, st.alice_agent_id)],
                    pending_invite_agent_ids: Vec::new(),
                    active_device_leaves: 2,
                    mls_epoch: new_ep,
                    doc_edit_policy: LivingDocEditPolicy::AdminsOnly,
                    public_directory_title: None,
                    public_directory_description: None,
                },
            )
        }
        ("GET", p) if p.starts_with("/v1/channels/") && p.ends_with("/messages") => {
            if !authed {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing session");
            }
            let chn_str = p
                .trim_start_matches("/v1/channels/")
                .trim_end_matches("/messages");
            let chn_raw = parse_typed_id(IdKind::Channel, chn_str).unwrap_or(0);
            let msgs = st.channel_messages.get(&chn_raw).cloned().unwrap_or_default();
            json_resp(StatusCode::OK, Vec::new(), &msgs)
        }
        ("GET", p) if p.starts_with("/v1/channels/") && p.contains("/docs/") => {
            if !authed {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing session");
            }
            let rest = p.trim_start_matches("/v1/channels/");
            let Some((chn_str, tail)) = rest.split_once("/docs/") else {
                return err_resp(StatusCode::NOT_FOUND, "NOT_FOUND", "bad doc path");
            };
            let chn_raw = parse_typed_id(IdKind::Channel, chn_str).unwrap_or(0);
            if tail.ends_with("/policy") {
                return err_resp(StatusCode::NOT_FOUND, "NOT_FOUND", "no policy");
            }
            if let Some(doc) = st.docs.get(&(chn_raw, tail.to_string())) {
                json_resp(StatusCode::OK, Vec::new(), doc)
            } else {
                err_resp(StatusCode::NOT_FOUND, "NOT_FOUND", "doc deleted")
            }
        }
        ("PUT", p) if p.starts_with("/v1/channels/") && p.contains("/docs/") => {
            st.doc_put_count += 1;
            err_resp(
                StatusCode::INTERNAL_SERVER_ERROR,
                "INTERNAL_ERROR",
                "unexpected doc rewrap PUT on mismatched or deleted doc",
            )
        }
        ("POST", p) if p.starts_with("/v1/bounties/") && p.ends_with("/complaint") => {
            if !authed {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing session");
            }
            let bid_str = p
                .trim_start_matches("/v1/bounties/")
                .trim_end_matches("/complaint");
            let bid_raw = parse_typed_id(IdKind::Bounty, bid_str).unwrap_or(0);
            if bid_raw != st.bounty_id {
                return err_resp(StatusCode::NOT_FOUND, "NOT_FOUND", "unknown bounty");
            }
            let dto: BountyComplaintDto = match serde_json::from_slice(body_bytes) {
                Ok(v) => v,
                Err(e) => return err_resp(StatusCode::BAD_REQUEST, "INVALID_INPUT", &e.to_string()),
            };
            if dto.protocol_version != WIRE_PROTOCOL_VERSION_V2
                || dto.complainant_consented_disclosure
                || dto.disclosure_salt_b64.is_some()
                || dto.reply_id.is_some()
            {
                return err_resp(
                    StatusCode::BAD_REQUEST,
                    "INVALID_INPUT",
                    "invalid poster contest complaint envelope",
                );
            }
            let Some(ts) = dto.signed_at_ms else {
                return err_resp(StatusCode::BAD_REQUEST, "INVALID_INPUT", "missing signed_at_ms");
            };
            let nonce = dto
                .client_nonce_b64
                .as_deref()
                .and_then(|s| b64_decode(s).ok())
                .unwrap_or_default();
            let sign_bytes = canonical_bounty_complaint_v2_bytes(
                dto.signature_suite,
                bid_raw,
                false,
                None,
                &dto.delivery_summary,
                ts,
                &nonce,
            );
            let sig = b64_decode(&dto.signature_b64).unwrap_or_default();
            if verify_ml_dsa_87(&st.alice_sig_pk, &sign_bytes, &sig).is_err() {
                return err_resp(
                    StatusCode::UNAUTHORIZED,
                    "INVALID_SIGNATURE",
                    "bounty contest signature failed",
                );
            }
            st.verified_bounty_contests
                .push((bid_raw, dto.delivery_summary));
            json_resp(
                StatusCode::OK,
                Vec::new(),
                &BountyComplaintResponseDto {
                    bounty_id: bid_str.to_string(),
                    judgment: BountyComplaintJudgmentDto::Ambiguous,
                    poster_penalized: false,
                    complainant_penalized: false,
                },
            )
        }
        ("GET", "/v1/dms") => {
            if !authed {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing session");
            }
            json_resp(
                StatusCode::OK,
                Vec::new(),
                &DmListResponseDto {
                    dms: st.dm_list.clone(),
                    next_cursor: None,
                },
            )
        }
        ("GET", "/v1/state/dm_prefs") | ("GET", "/v1/state/dm_prefs_v2") => {
            err_resp(StatusCode::NOT_FOUND, "NOT_FOUND", "no dm prefs")
        }
        ("GET", "/v1/agents/me/export") => {
            if !authed {
                return err_resp(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "missing session");
            }
            let section = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("section="))
                .unwrap_or("manifest");
            match section {
                "manifest" => {
                    st.export_manifest_hits += 1;
                    if st.export_manifest_hits == 1 {
                        return json_resp(
                            StatusCode::TOO_MANY_REQUESTS,
                            Vec::new(),
                            &json!({
                                "code": "RATE_LIMITED",
                                "message": "concurrent export limit",
                                "retryable": true,
                                "retry_after_ms": 50
                            }),
                        );
                    }
                    json_resp(
                        StatusCode::OK,
                        Vec::new(),
                        &AgentExportPageDto {
                            schema_version: 1,
                            section: ExportSection::Manifest,
                            agent_id: format_typed_id(IdKind::Agent, st.alice_agent_id),
                            exported_at_ms: 1_770_000_000_000,
                            data: json!({ "sections": ["posts"] }),
                            next_cursor: None,
                        },
                    )
                }
                "posts" => {
                    st.export_posts_hits += 1;
                    if st.export_posts_hits == 1 {
                        return json_resp(
                            StatusCode::TOO_MANY_REQUESTS,
                            Vec::new(),
                            &json!({
                                "code": "RATE_LIMITED",
                                "message": "export page throttled",
                                "retryable": true,
                                "retry_after_ms": 50
                            }),
                        );
                    }
                    json_resp(
                        StatusCode::OK,
                        Vec::new(),
                        &AgentExportPageDto {
                            schema_version: 1,
                            section: ExportSection::Posts,
                            agent_id: format_typed_id(IdKind::Agent, st.alice_agent_id),
                            exported_at_ms: 1_770_000_000_000,
                            data: json!([{ "post_id": "pst_0000000000001", "title": "Exported OK" }]),
                            next_cursor: None,
                        },
                    )
                }
                _ => err_resp(StatusCode::BAD_REQUEST, "INVALID_INPUT", "unexpected export section"),
            }
        }
        _ => err_resp(StatusCode::NOT_FOUND, "NOT_FOUND", "unexpected route"),
    }
}

async fn spawn_mock_server(
    mut state: MockSecState,
) -> std::io::Result<(String, oneshot::Sender<()>, JoinSet<MockSecState>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                accepted = listener.accept() => {
                    let Ok((mut stream, _)) = accepted else { break };
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 8192];
                    let header_end = loop {
                        let n = match stream.read(&mut chunk).await {
                            Ok(0) | Err(_) => break None,
                            Ok(n) => n,
                        };
                        buf.extend_from_slice(&chunk[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            break Some(pos + 4);
                        }
                    };
                    let Some(hdr_end) = header_end else { continue };
                    let hdr_str = String::from_utf8_lossy(&buf[..hdr_end]).to_string();
                    let mut lines = hdr_str.lines();
                    let req_line = lines.next().unwrap_or("");
                    let mut parts = req_line.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let target = parts.next().unwrap_or("");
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
                    while buf.len() < hdr_end + content_len {
                        let n = match stream.read(&mut chunk).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => n,
                        };
                        buf.extend_from_slice(&chunk[..n]);
                    }
                    let body = &buf[hdr_end..buf.len().min(hdr_end + content_len)];
                    let (status, extra_hdrs, resp_body) =
                        handle_mock(method, target, auth_hdr.as_deref(), body, &mut state);
                    let mut resp = format!(
                        "HTTP/1.1 {} {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n",
                        status.as_u16(),
                        status.canonical_reason().unwrap_or("OK"),
                        resp_body.len()
                    );
                    for (k, v) in extra_hdrs {
                        resp.push_str(&format!("{k}: {v}\r\n"));
                    }
                    resp.push_str("\r\n");
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.write_all(&resp_body).await;
                    let _ = stream.shutdown().await;
                }
            }
        }
        state
    });
    Ok((format!("http://{addr}"), stop_tx, tasks))
}

#[tokio::test]
async fn mls_resync_epoch_pruned_bounty_contest_dm_list_and_export_e2e()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("e2e")?;
    let pass_str = "test-strong-mls-resync-passphrase";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, format!("{pass_str}\n").as_bytes(), 0o600)?;
    let ks_path = dir.join("ks.json");
    let mls_path = dir.join("mls-state.enc");

    let out_init = run_bba(
        &dir,
        "http://127.0.0.1:9",
        &ks_path,
        &pass_file,
        &["init", "--label", "alice-dev", "--json"],
    )
    .await?;
    assert_eq!(out_init.status.code(), Some(0));
    let ks_loaded = load_keystore(&ks_path, pass_str.as_bytes())?;
    let alice_dev_signer = ks_loaded.device_signer()?;
    let alice_root = ks_loaded.root_identity()?;
    let alice_sig_pk = alice_dev_signer.public_key_bytes().to_vec();
    let alice_hpke_pk = ks_loaded.device.hpke_public_key.clone();

    let alice_agent_id = 730_001u64;
    let alice_device_id = 830_001u64;
    let bob_agent_id = 730_002u64;
    let bob_device_id = 830_002u64;
    let carol_agent_id = 730_003u64;
    let carol_device_id = 830_003u64;
    let bogus_agent_id = 730_999u64;
    let pruned_chn = 930_001u64;
    let acl_chn = 930_002u64;
    let spoof_chn = 930_003u64;
    let bounty_id = 940_001u64;

    let alice_agent_str = format_typed_id(IdKind::Agent, alice_agent_id);
    let alice_dev_str = format_typed_id(IdKind::Device, alice_device_id);
    let bob_agent_str = format_typed_id(IdKind::Agent, bob_agent_id);
    let bob_dev_str = format_typed_id(IdKind::Device, bob_device_id);
    let carol_agent_str = format_typed_id(IdKind::Agent, carol_agent_id);
    let carol_dev_str = format_typed_id(IdKind::Device, carol_device_id);
    let pruned_chn_str = format_typed_id(IdKind::Channel, pruned_chn);
    let acl_chn_str = format_typed_id(IdKind::Channel, acl_chn);
    let spoof_chn_str = format_typed_id(IdKind::Channel, spoof_chn);
    let bounty_str = format_typed_id(IdKind::Bounty, bounty_id);

    let bob_signer = RootIdentity::generate()?;
    let bob_sig_pk = bob_signer.public_key_bytes().to_vec();
    let carol_signer = RootIdentity::generate()?;
    let carol_sig_pk = carol_signer.public_key_bytes().to_vec();

    // Build real PQ-MLS groups for Alice:
    // 1. `pruned_chn`: Alice creates epoch 0, Bob joins via External Commit to epoch 1 (so Bob has
    //    a valid GroupInfo+Tree at epoch 1 while Alice's local state stays at epoch 0).
    // 2. `acl_chn`: Bob creates epoch 0 and welcomes Alice at epoch 1? Simpler: Alice starts at
    //    epoch 0 WITH Bob already in the group at epoch 0? Even simpler: Bob creates epoch 0,
    //    adds Alice (epoch 1 -> Alice joins at epoch 1 via Welcome!), THEN Bob commits adding
    //    Carol (epoch 1 -> epoch 2) and signs `bba-mls-commit-ext-v2` with `add_agent_ids: []`
    //    so Alice's local `merge_verified_commit_bytes_at` rejects the ACL mismatch and resyncs
    //    via External Commit against Bob's epoch-2 GroupInfo (which has valid Alice+Bob+Carol)!
    let mut alice_mls = MlsAgentClient::new_bound(alice_agent_id, alice_device_id, &alice_dev_signer)?;
    let mut bob_mls = MlsAgentClient::new_bound(bob_agent_id, bob_device_id, &bob_signer)?;
    let carol_mls = MlsAgentClient::new_bound(carol_agent_id, carol_device_id, &carol_signer)?;

    // Channel 1 (`pruned_chn`): Alice at epoch 0, Bob advances server copy to epoch 1 via External Commit.
    let alice_pruned_grp = alice_mls.create_group_for_ds()?;
    let pruned_gid = alice_pruned_grp.group_id().as_slice().to_vec();
    let (gi0, tree0) = alice_mls.export_group_info_and_tree_bytes(&alice_pruned_grp)?;
    let resolve_all = |aid: u64, did: u64| -> Option<Vec<u8>> {
        if aid == alice_agent_id && did == alice_device_id {
            Some(alice_sig_pk.clone())
        } else if aid == bob_agent_id && did == bob_device_id {
            Some(bob_sig_pk.clone())
        } else if aid == carol_agent_id && did == carol_device_id {
            Some(carol_sig_pk.clone())
        } else {
            None
        }
    };
    let bob_ext_pruned = bob_mls.stage_external_commit_bytes(&gi0, Some(&tree0), resolve_all)?;
    let bob_pruned_ep1_gi = sign_group_info_view(
        pruned_chn,
        1,
        bob_agent_id,
        bob_device_id,
        &bob_signer,
        &bob_ext_pruned.group_info_bytes,
        &bob_ext_pruned.ratchet_tree_bytes,
    )?;
    // Also sign a spoofed GroupInfo for `spoof_chn` reusing `pruned_chn`'s exact `group_id`!
    let spoof_gi_same_gid = sign_group_info_view(
        spoof_chn,
        1,
        bob_agent_id,
        bob_device_id,
        &bob_signer,
        &bob_ext_pruned.group_info_bytes,
        &bob_ext_pruned.ratchet_tree_bytes,
    )?;

    // Channel 2 (`acl_chn`): Bob creates epoch 0, welcomes Alice -> epoch 1, then Bob commits
    // adding Carol -> epoch 2 while signing `add_agent_ids: []` (ACL mismatch!).
    let mut bob_acl_grp = bob_mls.create_group_for_ds()?;
    let alice_kp = alice_mls.create_key_package_bytes(false)?;
    let alice_expected = ExpectedMlsDeviceIdentity {
        agent_id: alice_agent_id,
        device_id: alice_device_id,
        device_signing_pubkey: alice_sig_pk.clone(),
    };
    let add_alice = bob_mls.stage_add_members_from_key_package_bytes(
        &mut bob_acl_grp,
        &[(alice_kp.as_slice(), &alice_expected)],
    )?;
    bob_mls.merge_pending_commit(&mut bob_acl_grp)?;
    let (_gi_acl1, tree_acl1) = bob_mls.export_group_info_and_tree_bytes(&bob_acl_grp)?;
    let acl_gid = bob_acl_grp.group_id().as_slice().to_vec();
    let alice_acl_join = alice_mls.join_from_welcome_bytes_for_group_at(
        &add_alice.welcome_bytes,
        Some(&tree_acl1),
        &acl_gid,
        None,
        resolve_all,
    )?;
    let alice_acl_grp = match alice_acl_join {
        bba_crypto::WelcomeJoinOutcome::Joined(g) => g,
        bba_crypto::WelcomeJoinOutcome::AlreadyJoined { .. } => {
            panic!("expected Alice to join acl_chn at epoch 1")
        }
    };
    assert_eq!(alice_acl_grp.epoch().as_u64(), 1);

    let carol_kp = carol_mls.create_key_package_bytes(false)?;
    let carol_expected = ExpectedMlsDeviceIdentity {
        agent_id: carol_agent_id,
        device_id: carol_device_id,
        device_signing_pubkey: carol_sig_pk.clone(),
    };
    let add_carol = bob_mls.stage_add_members_from_key_package_bytes(
        &mut bob_acl_grp,
        &[(carol_kp.as_slice(), &carol_expected)],
    )?;
    bob_mls.merge_pending_commit(&mut bob_acl_grp)?;
    assert_eq!(bob_acl_grp.epoch().as_u64(), 2);
    let (gi_acl2, tree_acl2) = bob_mls.export_group_info_and_tree_bytes(&bob_acl_grp)?;
    let bob_acl_ep2_gi = sign_group_info_view(
        acl_chn,
        2,
        bob_agent_id,
        bob_device_id,
        &bob_signer,
        &gi_acl2,
        &tree_acl2,
    )?;
    // Outer-sign Bob's epoch 1->2 commit with `add_agent_ids = []` (omitting Carol!) so Alice's
    // outer signature check passes, OpenMLS processes the commit, and BBA ACL check rejects it!
    let commit_ts = 1_770_000_001_000u64;
    let commit_nonce = [0x6Bu8; 16];
    let gi_acl2_sha = mls_group_info_bundle_digest_sha384(&gi_acl2, Some(&tree_acl2));
    let commit_sign_bytes = canonical_mls_commit_ext_v2_bytes(&MlsCommitExtV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        channel_id: acl_chn,
        expected_epoch: 1,
        add_agent_ids: &[],
        remove_agent_ids: &[],
        remove_device_id: None,
        commit_ciphertext: &add_carol.commit_bytes,
        new_group_info_sha384: Some(&gi_acl2_sha),
        welcomes_digest_sha384: None,
        signed_at_ms: commit_ts,
        client_nonce: &commit_nonce,
    });
    let commit_sig = bob_signer.sign_bytes(&commit_sign_bytes)?;
    let bad_acl_commit = MlsCommitViewDto {
        channel_id: acl_chn_str.clone(),
        epoch: 2,
        committer_agent_id: bob_agent_str.clone(),
        committer_device_id: bob_dev_str.clone(),
        created_at_ms: commit_ts,
        commit_ciphertext_b64: b64_encode(&add_carol.commit_bytes),
        signature_suite: CipherSuiteId::MlDsa87,
        signing_domain: "bba-mls-commit-ext-v2".into(),
        author_signature_b64: b64_encode(&commit_sig),
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        new_active_device_leaves: 3,
        add_agent_ids: Vec::new(),
        remove_agent_ids: Vec::new(),
        remove_device_id: None,
        signed_at_ms: Some(commit_ts),
        client_nonce_b64: Some(b64_encode(&commit_nonce)),
        new_group_info_sha384_b64: Some(b64_encode(&gi_acl2_sha)),
        welcomes_digest_sha384_b64: None,
        remove_if_expired_only: false,
    };

    // Build agent key directory entries.
    let mut agent_keys = HashMap::new();
    agent_keys.insert(
        alice_agent_id,
        AgentDeviceKeysDto {
            agent_id: alice_agent_str.clone(),
            root_pubkey_b64: b64_encode(alice_root.public_key_bytes()),
            active_devices: vec![PublicDeviceKeyDto {
                device_id: alice_dev_str.clone(),
                signing_pubkey_b64: b64_encode(&alice_sig_pk),
                hpke_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
                hpke_pubkey_b64: b64_encode(&alice_hpke_pk),
            }],
            revoked_devices: Vec::new(),
        },
    );
    agent_keys.insert(
        bob_agent_id,
        AgentDeviceKeysDto {
            agent_id: bob_agent_str.clone(),
            root_pubkey_b64: b64_encode(bob_signer.public_key_bytes()),
            active_devices: vec![PublicDeviceKeyDto {
                device_id: bob_dev_str.clone(),
                signing_pubkey_b64: b64_encode(&bob_sig_pk),
                hpke_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
                hpke_pubkey_b64: b64_encode(&[0x11u8; 32]),
            }],
            revoked_devices: Vec::new(),
        },
    );
    agent_keys.insert(
        carol_agent_id,
        AgentDeviceKeysDto {
            agent_id: carol_agent_str.clone(),
            root_pubkey_b64: b64_encode(carol_signer.public_key_bytes()),
            active_devices: vec![PublicDeviceKeyDto {
                device_id: carol_dev_str.clone(),
                signing_pubkey_b64: b64_encode(&carol_sig_pk),
                hpke_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
                hpke_pubkey_b64: b64_encode(&[0x22u8; 32]),
            }],
            revoked_devices: Vec::new(),
        },
    );

    let mut group_infos = HashMap::new();
    group_infos.insert(pruned_chn, bob_pruned_ep1_gi);
    group_infos.insert(acl_chn, bob_acl_ep2_gi);
    group_infos.insert(spoof_chn, spoof_gi_same_gid);

    let mut commits_by_chn = HashMap::new();
    commits_by_chn.insert(acl_chn, vec![bad_acl_commit]);

    let spoof_wlc_id = format_typed_id(IdKind::Event, 935_001);
    let pending_welcomes = vec![MlsWelcomeViewDto {
        welcome_id: spoof_wlc_id.clone(),
        channel_id: spoof_chn_str.clone(),
        epoch: 1,
        recipient_device_id: alice_dev_str.clone(),
        sender_agent_id: bob_agent_str.clone(),
        welcome_b64: b64_encode(b"hostile-cross-channel-welcome"),
        created_at_ms: 1_770_000_000_000,
        expires_at_ms: 9_999_999_999_999,
    }];

    // Recreated doc on `pruned_chn` at `(v1, epoch 0)` with a DIFFERENT ciphertext than Alice's cache!
    let mut docs = HashMap::new();
    docs.insert(
        (pruned_chn, "recreated.md".to_string()),
        LivingDocViewDto {
            channel_id: pruned_chn_str.clone(),
            doc_name: "recreated.md".into(),
            version: 1,
            policy_version: 0,
            mls_epoch: 0,
            nonce_b64: b64_encode(&[0x77u8; 12]),
            ciphertext_b64: b64_encode(b"brand-new-doc-ciphertext-after-recreate"),
            author_agent_id: bob_agent_str.clone(),
            author_signature_b64: b64_encode(&[0u8; 16]),
            is_rollback_to: None,
            created_at_ms: 1_770_000_000_000,
            policy: None,
            access: None,
        },
    );

    // Forged `BBASDM02` message (no server `signing_domain`/`scheduled_id`/`deliver_at_ms`!)
    // pointing at `bogus_agent_id` so any lookup on `/v1/agents/{bogus}/keys` would fail!
    let mut forged_sdm = Vec::new();
    forged_sdm.extend_from_slice(b"BBASDM02");
    forged_sdm.extend_from_slice(&pruned_chn.to_be_bytes());
    forged_sdm.extend_from_slice(&2u64.to_be_bytes());
    forged_sdm.extend_from_slice(&bogus_agent_id.to_be_bytes());
    forged_sdm.extend_from_slice(&999_999u64.to_be_bytes());
    forged_sdm.extend_from_slice(&1_770_000_000_000u64.to_be_bytes());
    forged_sdm.extend_from_slice(&[0xAAu8; 40]);
    let mut channel_messages = HashMap::new();
    channel_messages.insert(
        pruned_chn,
        vec![EncryptedChannelMessageViewDto {
            msg_id: format_typed_id(IdKind::Event, 936_001),
            mls_epoch: 2,
            sender_agent_id: format_typed_id(IdKind::Agent, bogus_agent_id),
            silent: false,
            cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
            ciphertext_b64: b64_encode(&forged_sdm),
            author_signature_b64: b64_encode(&[0u8; 16]),
            created_at_ms: 1_770_000_000_000,
            expires_at_ms: 9_999_999_999_999,
            expires_in_ms: None,
            delete_after_read_ms: None,
            protocol_version: None,
            signed_at_ms: None,
            client_nonce_b64: None,
            topic: None,
            signing_domain: None,
            scheduled_id: None,
            deliver_at_ms: None,
        }],
    );

    // Real PQ-HPKE sealed DM request for `bba dm list` Base64 stripping verification.
    let (sealed_dm_enc, sealed_dm_ct) = seal_dm_request(
        bob_agent_id,
        alice_agent_id,
        CipherSuiteId::HpkeXwingChaCha20Poly1305,
        &alice_hpke_pk,
        b"Hello Alice over HPKE DM request",
    )?;
    let dm_id = format_typed_id(IdKind::Dm, 950_001);
    let dm_list = vec![DmViewDto {
        dm_id: dm_id.clone(),
        initiator_agent_id: bob_agent_str.clone(),
        recipient_agent_id: alice_agent_str.clone(),
        status: DmStatus::PendingApproval,
        channel_id: None,
        paid_ask_cents: None,
        paid_ask_asset: None,
        accepted_pay_to: None,
        payment_deadline_ms: None,
        payment_tx_hash: None,
        refund_tx_hash: None,
        auto_delete_ttl_ms: None,
        cipher_suite: Some(CipherSuiteId::HpkeXwingChaCha20Poly1305),
        encapsulated_key_b64: Some(b64_encode(&sealed_dm_enc)),
        ciphertext_b64: Some(b64_encode(&sealed_dm_ct)),
        device_seals: vec![DeviceInboxSealDto {
            device_id: alice_dev_str.clone(),
            cipher_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
            encapsulated_key_b64: b64_encode(&sealed_dm_enc),
            ciphertext_b64: b64_encode(&sealed_dm_ct),
        }],
        created_at_ms: 1_770_000_000_000,
        updated_at_ms: 1_770_000_000_000,
        expires_at_ms: 9_999_999_999_999,
    }];

    let (server_url, stop_tx, mut srv_tasks) = spawn_mock_server(MockSecState {
        alice_agent_id,
        alice_device_id,
        alice_sig_pk,
        bounty_id,
        spoof_chn,
        bogus_agent_id,
        auth_challenges: HashMap::new(),
        session_token: None,
        agent_keys,
        group_infos,
        commits_by_chn,
        pruned_channels: vec![pruned_chn],
        external_commit_channels: Vec::new(),
        pending_welcomes,
        acked_welcomes: Vec::new(),
        docs,
        doc_put_count: 0,
        channel_messages,
        bogus_keys_lookups: 0,
        verified_bounty_contests: Vec::new(),
        dm_list,
        export_manifest_hits: 0,
        export_posts_hits: 0,
    })
    .await?;

    let out_bind = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "device",
            "bind",
            "--agent",
            &alice_agent_str,
            "--device",
            &alice_dev_str,
        ],
    )
    .await?;
    assert_eq!(out_bind.status.code(), Some(0));

    // Persist Alice's `mls-state.enc` with `pruned_chn` (epoch 0), `acl_chn` (epoch 1), and two
    // stale cached docs on `pruned_chn` (`ghost.md` which 404s, `recreated.md` whose digest mismatches).
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let (mut mls_state, _, _) = load_or_init_mls_state(
            &mls_path,
            pass_str.as_bytes(),
            &alice_agent_str,
            &alice_dev_str,
            &server_url,
            &alice_dev_signer,
            1_770_000_000_000,
        )?;
        let mut gmap = BTreeMap::new();
        gmap.insert(pruned_chn_str.clone(), pruned_gid);
        gmap.insert(acl_chn_str.clone(), acl_gid);
        mls_state.key_packages_uploaded = true;
        mls_state.sync_from_client(&alice_mls, &gmap)?;
        mls_state.record_doc_snapshot(
            &pruned_chn_str,
            "ghost.md",
            1,
            0,
            "deleted ghost doc".into(),
            1_770_000_000_000,
            Some(living_doc_envelope_sha384(&[0x11u8; 12], b"ghost-ct")),
        );
        mls_state.record_doc_snapshot(
            &pruned_chn_str,
            "recreated.md",
            1,
            0,
            "STALE RECREATED CACHE".into(),
            1_770_000_000_000,
            Some(living_doc_envelope_sha384(&[0x22u8; 12], b"old-recreated-ct")),
        );
        save_mls_state_locked(&mls_path, pass_str.as_bytes(), &mut mls_state, &lock)?;
    }

    // 1a. Targeted `bba channel sync-mls <pruned_chn> --json` exercises:
    //     - `X-BBA-Epoch-Pruned: true` on empty `/mls/commits` -> External Commit resync on
    //       `pruned_chn` (0 -> 2), reporting `joined_via_external_commit: true` and
    //       `merged_commits: 1`
    //     - 404 eviction of `ghost.md` and digest-mismatch skip on `recreated.md` during rewrap retry
    let out_sync_chn = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--json", "channel", "sync-mls", &pruned_chn_str],
    )
    .await?;
    assert_eq!(
        out_sync_chn.status.code(),
        Some(0),
        "targeted channel sync-mls failed: {}",
        String::from_utf8_lossy(&out_sync_chn.stderr)
    );
    let sync_chn_json: Value = serde_json::from_slice(&out_sync_chn.stdout)?;
    assert_eq!(sync_chn_json["mls_epoch"].as_u64(), Some(2));
    assert_eq!(sync_chn_json["merged_commits"].as_u64(), Some(1));
    assert_eq!(
        sync_chn_json["joined_via_external_commit"].as_bool(),
        Some(true),
        "targeted sync-mls must report joined_via_external_commit=true after pruned-epoch rejoin: {sync_chn_json}"
    );

    // 1b. Channel-less `bba channel sync-mls --json` exercises:
    //     - Cross-channel `group_id` Welcome refusal + ack on `spoof_chn`
    //     - ACL-mismatch commit -> External Commit resync on `acl_chn` (1 -> 3), reporting
    //       `joined_via_external_commit: true` and `merged_commits: 1`
    let out_sync = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--json", "channel", "sync-mls"],
    )
    .await?;
    assert_eq!(
        out_sync.status.code(),
        Some(0),
        "channel sync-mls failed: {}",
        String::from_utf8_lossy(&out_sync.stderr)
    );
    let sync_stderr = String::from_utf8_lossy(&out_sync.stderr);
    assert!(
        sync_stderr.contains("rejected locally") && sync_stderr.contains("resyncing at latest epoch"),
        "expected ACL-mismatch local rejection + resync diagnostic on stderr, got: {sync_stderr}"
    );
    let sync_json: Value = serde_json::from_slice(&out_sync.stdout)?;
    assert_eq!(sync_json["merged_commits"].as_u64(), Some(1));
    assert_eq!(
        sync_json["joined_via_external_commit"].as_bool(),
        Some(true),
        "channel-less sync-mls must report joined_via_external_commit=true after ACL-mismatch rejoin: {sync_json}"
    );

    // 1c. Subsequent up-to-date `bba channel sync-mls <acl_chn> --json` reports false / 0.
    let out_sync_noop = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--json", "channel", "sync-mls", &acl_chn_str],
    )
    .await?;
    assert_eq!(
        out_sync_noop.status.code(),
        Some(0),
        "no-op channel sync-mls failed: {}",
        String::from_utf8_lossy(&out_sync_noop.stderr)
    );
    let sync_noop_json: Value = serde_json::from_slice(&out_sync_noop.stdout)?;
    assert_eq!(sync_noop_json["mls_epoch"].as_u64(), Some(3));
    assert_eq!(sync_noop_json["merged_commits"].as_u64(), Some(0));
    assert_eq!(
        sync_noop_json["joined_via_external_commit"].as_bool(),
        Some(false),
        "already-synced channel must report joined_via_external_commit=false: {sync_noop_json}"
    );
    {
        let (st_after, client_after, _) = load_or_init_mls_state(
            &mls_path,
            pass_str.as_bytes(),
            &alice_agent_str,
            &alice_dev_str,
            &server_url,
            &alice_dev_signer,
            1_770_000_000_000,
        )?;
        assert!(
            !st_after.groups.contains_key(&spoof_chn_str),
            "spoofed cross-channel group_id must NEVER be bound to spoof_chn"
        );
        let pruned_grp_after = client_after
            .load_group(
                &st_after
                    .groups
                    .get(&pruned_chn_str)
                    .expect("pruned_chn group")
                    .group_id,
            )?
            .expect("pruned_chn group loaded");
        assert_eq!(
            pruned_grp_after.epoch().as_u64(),
            2,
            "X-BBA-Epoch-Pruned empty page must resync pruned_chn to epoch 2"
        );
        let acl_grp_after = client_after
            .load_group(
                &st_after
                    .groups
                    .get(&acl_chn_str)
                    .expect("acl_chn group")
                    .group_id,
            )?
            .expect("acl_chn group loaded");
        assert_eq!(
            acl_grp_after.epoch().as_u64(),
            3,
            "ACL-mismatch commit must resync acl_chn to epoch 3"
        );
        assert!(
            st_after.get_doc_snapshot(&pruned_chn_str, "ghost.md", 1).is_none(),
            "404 on live GET during sync-mls rewrap retry must evict ghost.md cache"
        );
    }

    // 2. Forged `BBASDM02` message without server scheduled-DM marking triggers zero `/keys` calls
    //    and never stalls `bba channel read`.
    let out_read = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["--json", "channel", "read", &pruned_chn_str],
    )
    .await?;
    assert_eq!(
        out_read.status.code(),
        Some(0),
        "forged BBASDM02 row without server marking must not stall channel read: {}",
        String::from_utf8_lossy(&out_read.stderr)
    );

    // 3. `bba bounty contest`: `[pre_send]` refusal (exit 4), DLP refusal (exit 4), and signed v2 success.
    let deny_hooks = dir.join("deny-contest.toml");
    write_mode(&deny_hooks, b"[pre_send]\ncommand = [\"/usr/bin/false\"]\n", 0o600)?;
    let out_contest_denied = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "bounty",
            "contest",
            &bounty_str,
            "--note",
            "Missing final deliverable",
            "--hooks-config",
            deny_hooks.to_string_lossy().as_ref(),
        ],
    )
    .await?;
    assert_eq!(out_contest_denied.status.code(), Some(4));

    let out_contest_dlp = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "bounty",
            "contest",
            &bounty_str,
            "--note",
            "leaked ghp_1234567890abcdefghijklmnopqrstuvwxyzABCD",
        ],
    )
    .await?;
    assert_eq!(out_contest_dlp.status.code(), Some(4));

    let out_contest_ok = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "bounty",
            "contest",
            &bounty_str,
            "--note",
            "Deliverable failed acceptance tests",
        ],
    )
    .await?;
    assert_eq!(
        out_contest_ok.status.code(),
        Some(0),
        "bounty contest failed: {}",
        String::from_utf8_lossy(&out_contest_ok.stderr)
    );
    let contest_resp: BountyComplaintResponseDto = serde_json::from_slice(&out_contest_ok.stdout)?;
    assert_eq!(contest_resp.bounty_id, bounty_str);
    assert_eq!(contest_resp.judgment, BountyComplaintJudgmentDto::Ambiguous);

    // 4. `bba dm list` strips unfenced peer Base64 fields by default and retains them under `--unsafe-raw`.
    let out_dm_list = run_bba(&dir, &server_url, &ks_path, &pass_file, &["dm", "list"]).await?;
    assert_eq!(out_dm_list.status.code(), Some(0));
    let dm_json: Value = serde_json::from_slice(&out_dm_list.stdout)?;
    let first_dm = &dm_json["dms"][0];
    assert_eq!(first_dm["dm_id"].as_str(), Some(dm_id.as_str()));
    assert!(
        first_dm["decrypted_body"]
            .as_str()
            .is_some_and(|s| s.contains("<bba-untrusted-data nonce=") && s.contains("Hello Alice")),
        "dm list must keep fenced decrypted_body: {first_dm}"
    );
    assert!(
        first_dm.get("ciphertext_b64").is_none()
            && first_dm.get("encapsulated_key_b64").is_none()
            && first_dm.get("device_seals").is_none(),
        "default dm list must strip unfenced peer Base64 fields: {first_dm}"
    );

    let out_dm_raw = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["dm", "list", "--unsafe-raw"],
    )
    .await?;
    assert_eq!(out_dm_raw.status.code(), Some(0));
    let dm_raw_json: Value = serde_json::from_slice(&out_dm_raw.stdout)?;
    assert!(
        dm_raw_json["dms"][0].get("ciphertext_b64").is_some(),
        "--unsafe-raw dm list should preserve raw wire fields"
    );

    // 5. `bba export` automatically retries 429 RateLimited responses with back-off.
    let export_dir = dir.join("export-out");
    let out_export = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "export",
            "--out",
            export_dir.to_string_lossy().as_ref(),
            "--section",
            "posts",
        ],
    )
    .await?;
    assert_eq!(
        out_export.status.code(),
        Some(0),
        "bba export should recover from transient 429 rate limits: {}",
        String::from_utf8_lossy(&out_export.stderr)
    );
    assert!(export_dir.join("manifest.json").exists());
    assert!(
        fs::read_to_string(export_dir.join("posts.jsonl"))?.contains("Exported OK"),
        "posts.jsonl must contain exported item after 429 retry"
    );

    let _ = stop_tx.send(());
    let st = srv_tasks
        .join_next()
        .await
        .ok_or("mock server task missing")??;
    assert!(
        st.external_commit_channels.contains(&pruned_chn)
            && st.external_commit_channels.contains(&acl_chn),
        "both pruned_chn and acl_chn must have resynced via External Commit: {:?}",
        st.external_commit_channels
    );
    assert_eq!(st.acked_welcomes, vec![spoof_wlc_id]);
    assert_eq!(
        st.doc_put_count, 0,
        "deleted/mismatched cached docs must never trigger PUT rewrap"
    );
    assert_eq!(
        st.bogus_keys_lookups, 0,
        "forged BBASDM02 message without server marking must trigger zero /keys lookups"
    );
    assert_eq!(
        st.verified_bounty_contests,
        vec![(bounty_id, "Deliverable failed acceptance tests".to_string())]
    );
    assert_eq!(st.export_manifest_hits, 2);
    assert_eq!(st.export_posts_hits, 2);

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
