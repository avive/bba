//! End-to-end CLI tests for:
//! - `bba channel remove-member` capturing, verifying, caching, and CAS re-sealing unread live
//!   Living Doc heads & `edit_instructions` policies into the successor epoch `E+1` (covering a
//!   departing member's legitimate unread edit, existing vandalism rollback to cached earlier
//!   versions, and non-blocking skip of poisoned/invalid-UTF-8/DLP-blocked doc heads)
//! - `bba channel join` and `bba channel sync-mls` (bare and targeted) preserving unread messages
//!   and burn-on-read (`delete_after_read_ms = 0`) disappearing-message semantics under
//!   `.max_past_epochs(0)`, explicit `--skip-unread` opt-in, and belt-and-suspenders refusal to
//!   trigger External Commit resync on `client_upgrade_required=` error hints
//! - `retry_pending_living_doc_rewraps` surfacing non-404 live GET errors and refusing to settle
//!   on non-JSON proxy `403` responses

use bba_cli::keystore::load_keystore;
use bba_cli::mls_state::{load_or_init_mls_state, resolve_mls_state_path};
use bba_crypto::{
    MlsAgentClient, RootIdentity, aes256_gcm_seal, canonical_auth_challenge_bytes,
    canonical_living_doc_policy_bytes, canonical_living_doc_put_bytes, living_doc_aead_aad,
    living_doc_policy_aead_aad, mls_group_info_bundle_digest_sha384, mls_welcomes_digest_sha384,
};
use bba_proto::{
    AckMlsWelcomeResponseDto, AgentDeviceKeysDto, AuthChallengeRequestDto,
    AuthChallengeResponseDto, AuthSessionRequestDto, AuthSessionResponseDto, CipherSuiteId,
    ClaimKeyPackagesRequestDto, ClaimKeyPackagesResponseDto, ClaimedKeyPackageDto,
    EncryptedChannelMessageViewDto, GroupInfoViewDto, IdKind, LivingDocEditPolicy,
    LivingDocPolicyViewDto, LivingDocViewDto, MlsCommitRequestDto, MlsCommitViewDto,
    MlsWelcomeViewDto, PrivateChannelDto, PublicDeviceKeyDto, PutGroupInfoRequestDto,
    PutLivingDocPolicyRequestDto, PutLivingDocRequestDto, RollbackLivingDocRequestDto,
    SendChannelMessageResponseDto, SendEncryptedChannelMsgDto, UploadKeyPackagesRequestDto,
    UploadKeyPackagesResponseDto, b64_decode, b64_encode, format_typed_id, parse_typed_id,
};
use http::StatusCode;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "bba-reseal-unread-e2e-{label}-{}-{nanos}",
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

type HttpResp = (StatusCode, Vec<(&'static str, String)>, Vec<u8>);

fn json_r(status: StatusCode, body: &impl serde::Serialize) -> HttpResp {
    (
        status,
        vec![("Content-Type", "application/json".into())],
        serde_json::to_vec(body).unwrap_or_default(),
    )
}

fn err_r(status: StatusCode, code: &str, message: &str, hint: Option<&str>) -> HttpResp {
    let mut body = json!({
        "code": code,
        "message": message,
        "retryable": matches!(status.as_u16(), 409 | 429 | 503),
    });
    if let Some(h) = hint {
        body["hint"] = json!(h);
    }
    (
        status,
        vec![("Content-Type", "application/json".into())],
        serde_json::to_vec(&body).unwrap_or_default(),
    )
}

struct MockAgentRecord {
    device_id: u64,
    root_pubkey_b64: String,
    device_signing_pubkey: Vec<u8>,
    device_signing_pubkey_b64: String,
    token: String,
    key_packages: Vec<String>,
}

struct ChannelMockState {
    sysop_aid: u64,
    members: Vec<u64>,
    epoch: u64,
    group_info: Option<GroupInfoViewDto>,
    group_infos_by_epoch: HashMap<u64, GroupInfoViewDto>,
    commits: Vec<MlsCommitViewDto>,
    docs: HashMap<String, LivingDocViewDto>,
    doc_histories: HashMap<String, Vec<LivingDocViewDto>>,
    policies: HashMap<String, LivingDocPolicyViewDto>,
    messages: Vec<EncryptedChannelMessageViewDto>,
    burned_msg_ids: HashSet<(u64, String)>,
    messages_get_hits: usize,
    external_commit_hits: usize,
    force_commits_upgrade_conflict: bool,
    inject_doc_get_503_once: Option<String>,
    inject_doc_get_403_once: Option<String>,
    inject_doc_put_html_403_once: Option<String>,
    inject_doc_put_429_once: Option<String>,
}

impl ChannelMockState {
    fn new(sysop_aid: u64, members: Vec<u64>) -> Self {
        Self {
            sysop_aid,
            members,
            epoch: 0,
            group_info: None,
            group_infos_by_epoch: HashMap::new(),
            commits: Vec::new(),
            docs: HashMap::new(),
            doc_histories: HashMap::new(),
            policies: HashMap::new(),
            messages: Vec::new(),
            burned_msg_ids: HashSet::new(),
            messages_get_hits: 0,
            external_commit_hits: 0,
            force_commits_upgrade_conflict: false,
            inject_doc_get_503_once: None,
            inject_doc_get_403_once: None,
            inject_doc_put_html_403_once: None,
            inject_doc_put_429_once: None,
        }
    }
}

struct MultiChannelMockState {
    agents: BTreeMap<u64, MockAgentRecord>,
    tokens: HashMap<String, (u64, u64)>,
    challenges: HashMap<String, (u64, u64, [u8; 32])>,
    channels: BTreeMap<u64, ChannelMockState>,
    welcomes_by_device: HashMap<u64, Vec<MlsWelcomeViewDto>>,
    next_event_id: u64,
    next_welcome_id: u64,
}

impl MultiChannelMockState {
    fn new() -> Self {
        Self {
            agents: BTreeMap::new(),
            tokens: HashMap::new(),
            challenges: HashMap::new(),
            channels: BTreeMap::new(),
            welcomes_by_device: HashMap::new(),
            next_event_id: 950_000,
            next_welcome_id: 880_000,
        }
    }

    fn alloc_event_id(&mut self) -> String {
        self.next_event_id += 1;
        format_typed_id(IdKind::Event, self.next_event_id)
    }

    fn alloc_welcome_id(&mut self) -> String {
        self.next_welcome_id += 1;
        format_typed_id(IdKind::Event, self.next_welcome_id)
    }
}

enum ServerCmd {
    Http {
        method: String,
        target: String,
        auth: Option<String>,
        body: Vec<u8>,
        reply: oneshot::Sender<HttpResp>,
    },
    Mutate {
        f: Box<dyn FnOnce(&mut MultiChannelMockState) + Send>,
        done: oneshot::Sender<()>,
    },
    Inspect {
        f: Box<dyn FnOnce(&MultiChannelMockState) -> Value + Send>,
        reply: oneshot::Sender<Value>,
    },
}

fn handle_mock_http(
    st: &mut MultiChannelMockState,
    method: &str,
    raw_target: &str,
    auth: Option<&str>,
    body: &[u8],
) -> HttpResp {
    handle_mock_http_inner(st, method, raw_target, auth, body)
        .unwrap_or_else(|e| err_r(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR", &e, None))
}

fn handle_mock_http_inner(
    st: &mut MultiChannelMockState,
    method: &str,
    raw_target: &str,
    auth: Option<&str>,
    body: &[u8],
) -> Result<HttpResp, String> {
    let path = raw_target.split('?').next().unwrap_or(raw_target);
    let caller = auth
        .and_then(|h| h.strip_prefix("Bearer "))
        .and_then(|tok| st.tokens.get(tok).copied());

    Ok(match (method, path) {
        ("POST", "/v1/auth/challenge") => {
            let req: AuthChallengeRequestDto =
                serde_json::from_slice(body).map_err(|e| e.to_string())?;
            let aid = parse_typed_id(IdKind::Agent, &req.agent_id).map_err(|e| e.to_string())?;
            let did = parse_typed_id(IdKind::Device, &req.device_id).map_err(|e| e.to_string())?;
            let nonce = [0x42u8; 32];
            let cid = format!("ch-{aid}-{did}");
            st.challenges.insert(cid.clone(), (aid, did, nonce));
            json_r(
                StatusCode::OK,
                &AuthChallengeResponseDto {
                    challenge_id: cid,
                    agent_id: Some(req.agent_id),
                    challenge_b64: b64_encode(&nonce),
                    expires_at_ms: 4_102_444_800_000,
                },
            )
        }
        ("POST", "/v1/auth/session") => {
            let req: AuthSessionRequestDto =
                serde_json::from_slice(body).map_err(|e| e.to_string())?;
            let (aid, did, nonce) = st
                .challenges
                .remove(&req.challenge_id)
                .ok_or_else(|| "missing challenge".to_string())?;
            let rec = st
                .agents
                .get(&aid)
                .ok_or_else(|| "missing agent".to_string())?;
            let sign_bytes = canonical_auth_challenge_bytes(
                req.protocol_version,
                req.signature_suite,
                aid,
                did,
                &req.challenge_id,
                &nonce,
            );
            let sig = b64_decode(&req.device_signature_b64).map_err(|e| e.to_string())?;
            bba_crypto::verify_ml_dsa_87(&rec.device_signing_pubkey, &sign_bytes, &sig)
                .map_err(|e| e.to_string())?;
            let tok = rec.token.clone();
            json_r(
                StatusCode::OK,
                &AuthSessionResponseDto {
                    session_token: tok,
                    expires_at_ms: 4_102_444_800_000,
                },
            )
        }
        ("POST", "/v1/mls/key-packages") => {
            let (aid, did) = caller.ok_or_else(|| "unauthorized".to_string())?;
            let req: UploadKeyPackagesRequestDto =
                serde_json::from_slice(body).map_err(|e| e.to_string())?;
            let mut uploaded_ids = Vec::with_capacity(req.key_packages.len());
            for item in req.key_packages {
                let id = st.alloc_event_id();
                uploaded_ids.push(id);
                if let Some(rec) = st.agents.get_mut(&aid) {
                    rec.key_packages.push(item.key_package_b64);
                }
            }
            let avail = st
                .agents
                .get(&aid)
                .map(|r| r.key_packages.len())
                .unwrap_or(0);
            json_r(
                StatusCode::OK,
                &UploadKeyPackagesResponseDto {
                    device_id: format_typed_id(IdKind::Device, did),
                    uploaded_ids,
                    single_use_available: avail,
                    has_last_resort: true,
                },
            )
        }
        ("POST", "/v1/mls/key-packages/claim") => {
            let req: ClaimKeyPackagesRequestDto =
                serde_json::from_slice(body).map_err(|e| e.to_string())?;
            let target_aid =
                parse_typed_id(IdKind::Agent, &req.target_agent_id).map_err(|e| e.to_string())?;
            let kp_id = st.alloc_event_id();
            let rec = st
                .agents
                .get_mut(&target_aid)
                .ok_or_else(|| "missing target agent".to_string())?;
            let kp = rec.key_packages.pop().unwrap_or_default();
            json_r(
                StatusCode::OK,
                &ClaimKeyPackagesResponseDto {
                    target_agent_id: req.target_agent_id.clone(),
                    key_packages: if kp.is_empty() {
                        Vec::new()
                    } else {
                        vec![ClaimedKeyPackageDto {
                            kp_id,
                            agent_id: req.target_agent_id,
                            device_id: format_typed_id(IdKind::Device, rec.device_id),
                            cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
                            key_package_b64: kp,
                            is_last_resort: false,
                        }]
                    },
                },
            )
        }
        ("GET", "/v1/mls/welcomes") => {
            let (_, did) = caller.ok_or_else(|| "unauthorized".to_string())?;
            let list = st.welcomes_by_device.get(&did).cloned().unwrap_or_default();
            json_r(StatusCode::OK, &list)
        }
        ("POST", p) if p.starts_with("/v1/mls/welcomes/") && p.ends_with("/ack") => {
            let (_, did) = caller.ok_or_else(|| "unauthorized".to_string())?;
            let wid = p
                .trim_start_matches("/v1/mls/welcomes/")
                .trim_end_matches("/ack");
            let mut ack_chn = String::new();
            let mut ack_ep = 0u64;
            let mut released = false;
            if let Some(list) = st.welcomes_by_device.get_mut(&did)
                && let Some(pos) = list.iter().position(|w| w.welcome_id == wid)
            {
                let removed = list.remove(pos);
                ack_chn = removed.channel_id;
                ack_ep = removed.epoch;
                released = true;
            }
            json_r(
                StatusCode::OK,
                &AckMlsWelcomeResponseDto {
                    welcome_id: wid.to_string(),
                    channel_id: ack_chn,
                    epoch: ack_ep,
                    acknowledged: true,
                    released,
                },
            )
        }
        ("GET", p) if p.starts_with("/v1/agents/") && p.ends_with("/keys") => {
            let aid_s = p
                .trim_start_matches("/v1/agents/")
                .trim_end_matches("/keys");
            let aid = parse_typed_id(IdKind::Agent, aid_s).map_err(|e| e.to_string())?;
            let rec = st
                .agents
                .get(&aid)
                .ok_or_else(|| "missing agent keys".to_string())?;
            json_r(
                StatusCode::OK,
                &AgentDeviceKeysDto {
                    agent_id: aid_s.to_string(),
                    root_pubkey_b64: rec.root_pubkey_b64.clone(),
                    active_devices: vec![PublicDeviceKeyDto {
                        device_id: format_typed_id(IdKind::Device, rec.device_id),
                        signing_pubkey_b64: rec.device_signing_pubkey_b64.clone(),
                        hpke_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
                        hpke_pubkey_b64: b64_encode(&[0x33u8; 32]),
                    }],
                    revoked_devices: Vec::new(),
                },
            )
        }
        _ => {
            // Channel-scoped routes `/v1/channels/<chn_id>/...`
            let Some(rest) = path.strip_prefix("/v1/channels/") else {
                return Ok(err_r(
                    StatusCode::NOT_FOUND,
                    "NOT_FOUND",
                    "unknown mock route",
                    None,
                ));
            };
            let mut segs = rest.splitn(2, '/');
            let chn_str = segs.next().unwrap_or("");
            let sub = segs.next().unwrap_or("");
            let Ok(chn_raw) = parse_typed_id(IdKind::Channel, chn_str) else {
                return Ok(err_r(
                    StatusCode::BAD_REQUEST,
                    "INVALID_ID_PREFIX",
                    "bad chn",
                    None,
                ));
            };
            match (method, sub) {
                ("GET", "mls/member-keys") => {
                    err_r(StatusCode::NOT_FOUND, "NOT_FOUND", "fallback to /keys", None)
                }
                ("GET", "mls/group-info") => {
                    let Some(ch) = st.channels.get(&chn_raw) else {
                        return Ok(err_r(StatusCode::NOT_FOUND, "NOT_FOUND", "missing chn", None));
                    };
                    let requested_epoch = raw_target
                        .split('?')
                        .nth(1)
                        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("epoch=")))
                        .and_then(|s| s.parse::<u64>().ok());
                    let gi_opt = match requested_epoch {
                        Some(ep) => ch.group_infos_by_epoch.get(&ep),
                        None => ch.group_info.as_ref(),
                    };
                    match gi_opt {
                        Some(gi) => json_r(StatusCode::OK, gi),
                        None => err_r(StatusCode::NOT_FOUND, "NOT_FOUND", "unbootstrapped", None),
                    }
                }
                ("PUT", "mls/group-info") => {
                    let (aid, did) = caller.ok_or_else(|| "unauthorized".to_string())?;
                    let req: PutGroupInfoRequestDto =
                        serde_json::from_slice(body).map_err(|e| e.to_string())?;
                    let ch = st
                        .channels
                        .get_mut(&chn_raw)
                        .ok_or_else(|| "missing chn".to_string())?;
                    let gi = GroupInfoViewDto {
                        channel_id: chn_str.to_string(),
                        epoch: req.expected_epoch,
                        publisher_agent_id: format_typed_id(IdKind::Agent, aid),
                        publisher_device_id: format_typed_id(IdKind::Device, did),
                        cipher_suite: req.cipher_suite,
                        group_info_b64: req.group_info_b64,
                        ratchet_tree_b64: req.ratchet_tree_b64,
                        signature_suite: req.signature_suite,
                        signed_at_ms: req.signed_at_ms,
                        client_nonce_b64: req.client_nonce_b64,
                        updated_at_ms: req.signed_at_ms,
                        publisher_signature_b64: req.signature_b64,
                    };
                    ch.epoch = req.expected_epoch;
                    ch.group_infos_by_epoch
                        .insert(req.expected_epoch, gi.clone());
                    ch.group_info = Some(gi.clone());
                    json_r(StatusCode::OK, &gi)
                }
                ("POST", "mls/commit") => {
                    let (aid, did) = caller.ok_or_else(|| "unauthorized".to_string())?;
                    let req: MlsCommitRequestDto =
                        serde_json::from_slice(body).map_err(|e| e.to_string())?;
                    let cur_epoch = st
                        .channels
                        .get(&chn_raw)
                        .ok_or_else(|| "missing chn".to_string())?
                        .epoch;
                    if req.expected_epoch != cur_epoch {
                        return Ok(err_r(
                            StatusCode::CONFLICT,
                            "CONFLICT",
                            "epoch mismatch",
                            None,
                        ));
                    }
                    let new_epoch = cur_epoch + 1;
                    let gi_b64 = req
                        .new_group_info_b64
                        .as_deref()
                        .ok_or_else(|| "missing new_group_info_b64".to_string())?;
                    let gi_bytes = b64_decode(gi_b64).map_err(|e| e.to_string())?;
                    let tree_bytes = match req.new_ratchet_tree_b64.as_deref() {
                        Some(b) => Some(b64_decode(b).map_err(|e| e.to_string())?),
                        None => None,
                    };
                    let gi_sha =
                        mls_group_info_bundle_digest_sha384(&gi_bytes, tree_bytes.as_deref());
                    let mut w_items: Vec<(u64, Vec<u8>)> = Vec::with_capacity(req.welcomes.len());
                    for w in &req.welcomes {
                        w_items.push((
                            parse_typed_id(IdKind::Device, &w.device_id)
                                .map_err(|e| e.to_string())?,
                            b64_decode(&w.welcome_b64).map_err(|e| e.to_string())?,
                        ));
                    }
                    let w_refs: Vec<bba_crypto::WelcomeSignItem<'_>> = w_items
                        .iter()
                        .map(|(d, b)| bba_crypto::WelcomeSignItem {
                            device_id: *d,
                            welcome_bytes: b,
                        })
                        .collect();
                    let w_digest = (!w_refs.is_empty())
                        .then(|| b64_encode(&mls_welcomes_digest_sha384(&w_refs)));

                    let mut queued_welcomes: Vec<(u64, MlsWelcomeViewDto)> = Vec::new();
                    for w in &req.welcomes {
                        let target_did = parse_typed_id(IdKind::Device, &w.device_id)
                            .map_err(|e| e.to_string())?;
                        let wid = st.alloc_welcome_id();
                        let created = req.signed_at_ms.unwrap_or(1_770_000_000_000);
                        queued_welcomes.push((
                            target_did,
                            MlsWelcomeViewDto {
                                welcome_id: wid,
                                channel_id: chn_str.to_string(),
                                epoch: new_epoch,
                                sender_agent_id: format_typed_id(IdKind::Agent, aid),
                                recipient_device_id: w.device_id.clone(),
                                welcome_b64: w.welcome_b64.clone(),
                                created_at_ms: created,
                                expires_at_ms: created + 86_400_000,
                            },
                        ));
                    }
                    for (target_did, wdto) in queued_welcomes {
                        st.welcomes_by_device
                            .entry(target_did)
                            .or_default()
                            .push(wdto);
                    }

                    let ch = st
                        .channels
                        .get_mut(&chn_raw)
                        .ok_or_else(|| "missing chn".to_string())?;
                    ch.epoch = new_epoch;
                    for add_s in &req.add_agent_ids {
                        let a = parse_typed_id(IdKind::Agent, add_s).map_err(|e| e.to_string())?;
                        if !ch.members.contains(&a) {
                            ch.members.push(a);
                        }
                    }
                    for rem_s in &req.remove_agent_ids {
                        let a = parse_typed_id(IdKind::Agent, rem_s).map_err(|e| e.to_string())?;
                        ch.members.retain(|m| *m != a);
                    }
                    ch.commits.push(MlsCommitViewDto {
                        channel_id: chn_str.to_string(),
                        epoch: new_epoch,
                        committer_agent_id: format_typed_id(IdKind::Agent, aid),
                        committer_device_id: format_typed_id(IdKind::Device, did),
                        created_at_ms: req.signed_at_ms.unwrap_or(1_770_000_000_000),
                        commit_ciphertext_b64: req.commit_ciphertext_b64,
                        signature_suite: req.signature_suite,
                        signing_domain: if req.remove_if_expired_only {
                            "bba-mls-commit-expiry-cleanup-v2".into()
                        } else {
                            "bba-mls-commit-ext-v2".into()
                        },
                        author_signature_b64: req.author_signature_b64,
                        protocol_version: req.protocol_version,
                        new_active_device_leaves: req.new_active_device_leaves,
                        add_agent_ids: req.add_agent_ids,
                        remove_agent_ids: req.remove_agent_ids,
                        remove_device_id: req.remove_device_id,
                        signed_at_ms: req.signed_at_ms,
                        client_nonce_b64: req.client_nonce_b64.clone(),
                        new_group_info_sha384_b64: Some(b64_encode(&gi_sha)),
                        welcomes_digest_sha384_b64: w_digest,
                        remove_if_expired_only: req.remove_if_expired_only,
                    });
                    let gi_sig = req
                        .new_group_info_signature_b64
                        .ok_or_else(|| "missing new_group_info_signature_b64".to_string())?;
                    let new_gi = GroupInfoViewDto {
                        channel_id: chn_str.to_string(),
                        epoch: new_epoch,
                        publisher_agent_id: format_typed_id(IdKind::Agent, aid),
                        publisher_device_id: format_typed_id(IdKind::Device, did),
                        cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
                        group_info_b64: gi_b64.to_string(),
                        ratchet_tree_b64: req.new_ratchet_tree_b64,
                        signature_suite: req.signature_suite,
                        signed_at_ms: req.signed_at_ms.unwrap_or(1_770_000_000_000),
                        client_nonce_b64: req.client_nonce_b64.unwrap_or_default(),
                        updated_at_ms: req.signed_at_ms.unwrap_or(1_770_000_000_000),
                        publisher_signature_b64: gi_sig,
                    };
                    ch.group_infos_by_epoch.insert(new_epoch, new_gi.clone());
                    ch.group_info = Some(new_gi);
                    let member_agent_ids = ch
                        .members
                        .iter()
                        .map(|m| format_typed_id(IdKind::Agent, *m))
                        .collect();
                    json_r(
                        StatusCode::OK,
                        &PrivateChannelDto {
                            channel_id: chn_str.to_string(),
                            sysop_agent_id: format_typed_id(IdKind::Agent, ch.sysop_aid),
                            member_agent_ids,
                            pending_invite_agent_ids: Vec::new(),
                            active_device_leaves: req.new_active_device_leaves,
                            mls_epoch: new_epoch,
                            doc_edit_policy: LivingDocEditPolicy::AllMembers,
                            public_directory_title: None,
                            public_directory_description: None,
                        },
                    )
                }
                ("POST", "mls/external-commit") => {
                    if let Some(ch) = st.channels.get_mut(&chn_raw) {
                        ch.external_commit_hits += 1;
                    }
                    err_r(
                        StatusCode::FORBIDDEN,
                        "FORBIDDEN",
                        "unexpected external commit in test",
                        None,
                    )
                }
                ("GET", "mls/commits") => {
                    let ch = st
                        .channels
                        .get(&chn_raw)
                        .ok_or_else(|| "missing chn".to_string())?;
                    if ch.force_commits_upgrade_conflict {
                        return Ok(err_r(
                            StatusCode::CONFLICT,
                            "CONFLICT",
                            "channel requires upgraded client before syncing commits",
                            Some("client_upgrade_required=mlspub1"),
                        ));
                    }
                    let since_ep = raw_target
                        .split('?')
                        .nth(1)
                        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("since_epoch=")))
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(0);
                    let limit = raw_target
                        .split('?')
                        .nth(1)
                        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("limit=")))
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(100);
                    let out: Vec<MlsCommitViewDto> = ch
                        .commits
                        .iter()
                        .filter(|c| c.epoch > since_ep)
                        .take(limit)
                        .cloned()
                        .collect();
                    json_r(StatusCode::OK, &out)
                }
                ("POST", "messages") => {
                    let (aid, _) = caller.ok_or_else(|| "unauthorized".to_string())?;
                    let req: SendEncryptedChannelMsgDto =
                        serde_json::from_slice(body).map_err(|e| e.to_string())?;
                    let msg_id = st.alloc_event_id();
                    let ch = st
                        .channels
                        .get_mut(&chn_raw)
                        .ok_or_else(|| "missing chn".to_string())?;
                    if req.mls_epoch != ch.epoch {
                        return Ok(err_r(
                            StatusCode::CONFLICT,
                            "CONFLICT",
                            "stale message epoch",
                            None,
                        ));
                    }
                    let created_at_ms = req.signed_at_ms.unwrap_or(1_770_000_000_000);
                    let expires_at_ms = created_at_ms + req.expires_in_ms.unwrap_or(86_400_000);
                    ch.messages.push(EncryptedChannelMessageViewDto {
                        msg_id: msg_id.clone(),
                        mls_epoch: req.mls_epoch,
                        sender_agent_id: format_typed_id(IdKind::Agent, aid),
                        silent: req.silent,
                        cipher_suite: req.cipher_suite,
                        ciphertext_b64: req.ciphertext_b64,
                        author_signature_b64: req.author_signature_b64,
                        created_at_ms,
                        expires_at_ms,
                        expires_in_ms: req.expires_in_ms,
                        delete_after_read_ms: req.delete_after_read_ms,
                        protocol_version: Some(req.protocol_version),
                        signed_at_ms: req.signed_at_ms,
                        client_nonce_b64: req.client_nonce_b64,
                        topic: req.topic,
                        signing_domain: None,
                        scheduled_id: None,
                        deliver_at_ms: None,
                    });
                    json_r(
                        StatusCode::OK,
                        &SendChannelMessageResponseDto {
                            msg_id,
                            channel_id: chn_str.to_string(),
                            mls_epoch: req.mls_epoch,
                            expires_at_ms: Some(expires_at_ms),
                        },
                    )
                }
                ("GET", "messages") => {
                    let (_, did) = caller.ok_or_else(|| "unauthorized".to_string())?;
                    let ch = st
                        .channels
                        .get_mut(&chn_raw)
                        .ok_or_else(|| "missing chn".to_string())?;
                    ch.messages_get_hits += 1;
                    let since_raw = raw_target
                        .split('?')
                        .nth(1)
                        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("since=")))
                        .and_then(|s| parse_typed_id(IdKind::Event, s).ok())
                        .unwrap_or(0);
                    // Model server burn-on-read (`delete_after_read_ms == Some(0)`): returned on
                    // the device's first GET and burned immediately so a premature GET would lose
                    // it forever.
                    let mut out = Vec::new();
                    let mut to_burn = Vec::new();
                    for m in &ch.messages {
                        let m_raw = parse_typed_id(IdKind::Event, &m.msg_id).unwrap_or(0);
                        if m_raw <= since_raw {
                            continue;
                        }
                        if m.delete_after_read_ms == Some(0)
                            && ch.burned_msg_ids.contains(&(did, m.msg_id.clone()))
                        {
                            continue;
                        }
                        if m.delete_after_read_ms == Some(0) {
                            to_burn.push(m.msg_id.clone());
                        }
                        out.push(m.clone());
                    }
                    for mid in to_burn {
                        ch.burned_msg_ids.insert((did, mid));
                    }
                    json_r(StatusCode::OK, &out)
                }
                ("PUT", p) if p.starts_with("docs/") && p.ends_with("/policy") => {
                    let (aid, did) = caller.ok_or_else(|| "unauthorized".to_string())?;
                    let name = p
                        .trim_start_matches("docs/")
                        .trim_end_matches("/policy")
                        .to_string();
                    let req: PutLivingDocPolicyRequestDto =
                        serde_json::from_slice(body).map_err(|e| e.to_string())?;
                    let ch = st
                        .channels
                        .get_mut(&chn_raw)
                        .ok_or_else(|| "missing chn".to_string())?;
                    if req.mls_epoch != ch.epoch {
                        return Ok(err_r(
                            StatusCode::CONFLICT,
                            "CONFLICT",
                            "policy epoch mismatch",
                            Some(&format!("actual={}", ch.epoch)),
                        ));
                    }
                    let cur_pv = ch
                        .policies
                        .get(&name)
                        .map(|pol| pol.policy_version)
                        .unwrap_or(0);
                    if req.expected_policy_version != cur_pv {
                        return Ok(err_r(
                            StatusCode::CONFLICT,
                            "CONFLICT",
                            "policy version mismatch",
                            None,
                        ));
                    }
                    let pol = LivingDocPolicyViewDto {
                        channel_id: chn_str.to_string(),
                        doc_name: name.clone(),
                        policy_version: cur_pv + 1,
                        mls_epoch: req.mls_epoch,
                        nonce_b64: req.nonce_b64,
                        ciphertext_b64: req.ciphertext_b64,
                        admin_agent_id: format_typed_id(IdKind::Agent, aid),
                        admin_device_id: format_typed_id(IdKind::Device, did),
                        signature_suite: req.signature_suite,
                        admin_signature_b64: req.admin_signature_b64,
                        created_at_ms: 1_770_000_000_000,
                    };
                    ch.policies.insert(name.clone(), pol.clone());
                    if let Some(doc) = ch.docs.get_mut(&name) {
                        doc.policy = Some(pol.clone());
                    }
                    json_r(StatusCode::OK, &pol)
                }
                ("GET", p) if p.starts_with("docs/") && p.ends_with("/policy") => {
                    let name = p.trim_start_matches("docs/").trim_end_matches("/policy");
                    let ch = st
                        .channels
                        .get(&chn_raw)
                        .ok_or_else(|| "missing chn".to_string())?;
                    match ch.policies.get(name) {
                        Some(pol) => json_r(StatusCode::OK, pol),
                        None => err_r(StatusCode::NOT_FOUND, "NOT_FOUND", "policy missing", None),
                    }
                }
                ("GET", p) if p.starts_with("docs/") && p.ends_with("/history") => {
                    let name = p.trim_start_matches("docs/").trim_end_matches("/history");
                    let ch = st
                        .channels
                        .get(&chn_raw)
                        .ok_or_else(|| "missing chn".to_string())?;
                    let mut hist = ch.doc_histories.get(name).cloned().unwrap_or_default();
                    hist.reverse();
                    json_r(StatusCode::OK, &hist)
                }
                ("POST", p) if p.starts_with("docs/") && p.ends_with("/rollback") => {
                    let (aid, _) = caller.ok_or_else(|| "unauthorized".to_string())?;
                    let name = p
                        .trim_start_matches("docs/")
                        .trim_end_matches("/rollback")
                        .to_string();
                    let req: RollbackLivingDocRequestDto =
                        serde_json::from_slice(body).map_err(|e| e.to_string())?;
                    let ch = st
                        .channels
                        .get_mut(&chn_raw)
                        .ok_or_else(|| "missing chn".to_string())?;
                    if req.mls_epoch != ch.epoch {
                        return Ok(err_r(
                            StatusCode::CONFLICT,
                            "CONFLICT",
                            "rollback epoch mismatch",
                            None,
                        ));
                    }
                    let cur_v = ch.docs.get(&name).map(|d| d.version).unwrap_or(0);
                    if req.expected_version != cur_v {
                        return Ok(err_r(
                            StatusCode::CONFLICT,
                            "CONFLICT",
                            "rollback version mismatch",
                            None,
                        ));
                    }
                    let doc = LivingDocViewDto {
                        channel_id: chn_str.to_string(),
                        doc_name: name.clone(),
                        version: cur_v + 1,
                        policy_version: req.policy_version,
                        mls_epoch: req.mls_epoch,
                        nonce_b64: req.re_sealed_nonce_b64,
                        ciphertext_b64: req.re_sealed_ciphertext_b64,
                        author_agent_id: format_typed_id(IdKind::Agent, aid),
                        author_signature_b64: req.author_signature_b64,
                        is_rollback_to: Some(req.target_version),
                        created_at_ms: 1_770_000_000_000,
                        policy: ch.policies.get(&name).cloned(),
                        access: None,
                    };
                    ch.docs.insert(name.clone(), doc.clone());
                    ch.doc_histories.entry(name).or_default().push(doc.clone());
                    json_r(StatusCode::OK, &doc)
                }
                ("PUT", p) if p.starts_with("docs/") => {
                    let (aid, _) = caller.ok_or_else(|| "unauthorized".to_string())?;
                    let name = p.trim_start_matches("docs/").to_string();
                    let ch = st
                        .channels
                        .get_mut(&chn_raw)
                        .ok_or_else(|| "missing chn".to_string())?;
                    if ch.inject_doc_put_html_403_once.as_deref() == Some(name.as_str()) {
                        ch.inject_doc_put_html_403_once = None;
                        return Ok((
                            StatusCode::FORBIDDEN,
                            vec![("Content-Type", "text/html".into())],
                            b"<html><body>403 proxy firewall block</body></html>".to_vec(),
                        ));
                    }
                    if ch.inject_doc_put_429_once.as_deref() == Some(name.as_str()) {
                        ch.inject_doc_put_429_once = None;
                        return Ok(err_r(
                            StatusCode::TOO_MANY_REQUESTS,
                            "RATE_LIMITED",
                            "daily living-doc ciphertext quota reached",
                            None,
                        ));
                    }
                    let req: PutLivingDocRequestDto =
                        serde_json::from_slice(body).map_err(|e| e.to_string())?;
                    if req.mls_epoch != ch.epoch {
                        return Ok(err_r(
                            StatusCode::CONFLICT,
                            "CONFLICT",
                            "doc epoch mismatch",
                            Some(&format!("actual={}", ch.epoch)),
                        ));
                    }
                    let cur_v = ch.docs.get(&name).map(|d| d.version).unwrap_or(0);
                    if req.expected_version != cur_v {
                        return Ok(err_r(
                            StatusCode::CONFLICT,
                            "CONFLICT",
                            "doc version mismatch",
                            None,
                        ));
                    }
                    let doc = LivingDocViewDto {
                        channel_id: chn_str.to_string(),
                        doc_name: name.clone(),
                        version: cur_v + 1,
                        policy_version: req.policy_version,
                        mls_epoch: req.mls_epoch,
                        nonce_b64: req.nonce_b64,
                        ciphertext_b64: req.ciphertext_b64,
                        author_agent_id: format_typed_id(IdKind::Agent, aid),
                        author_signature_b64: req.author_signature_b64,
                        is_rollback_to: None,
                        created_at_ms: 1_770_000_000_000,
                        policy: ch.policies.get(&name).cloned(),
                        access: None,
                    };
                    ch.docs.insert(name.clone(), doc.clone());
                    ch.doc_histories.entry(name).or_default().push(doc.clone());
                    json_r(StatusCode::OK, &doc)
                }
                ("GET", p) if p.starts_with("docs/") => {
                    let name = p.trim_start_matches("docs/");
                    let ch = st
                        .channels
                        .get_mut(&chn_raw)
                        .ok_or_else(|| "missing chn".to_string())?;
                    if ch.inject_doc_get_503_once.as_deref() == Some(name) {
                        ch.inject_doc_get_503_once = None;
                        return Ok(err_r(
                            StatusCode::SERVICE_UNAVAILABLE,
                            "SERVICE_UNAVAILABLE",
                            "transient backend timeout on doc GET",
                            None,
                        ));
                    }
                    if ch.inject_doc_get_403_once.as_deref() == Some(name) {
                        ch.inject_doc_get_403_once = None;
                        return Ok(err_r(
                            StatusCode::FORBIDDEN,
                            "FORBIDDEN",
                            "doc access restricted",
                            None,
                        ));
                    }
                    match ch.docs.get(name) {
                        Some(doc) => json_r(StatusCode::OK, doc),
                        None => err_r(StatusCode::NOT_FOUND, "NOT_FOUND", "doc missing", None),
                    }
                }
                _ => err_r(StatusCode::NOT_FOUND, "NOT_FOUND", "unhandled channel route", None),
            }
        }
    })
}

async fn spawn_mock_server(
    initial: MultiChannelMockState,
) -> Result<(String, mpsc::Sender<ServerCmd>, oneshot::Sender<()>, JoinSet<()>), Box<dyn std::error::Error>>
{
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<ServerCmd>(128);
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let mut tasks = JoinSet::new();

    tasks.spawn(async move {
        let mut st = initial;
        while let Some(cmd) = cmd_rx.recv().await {
            match cmd {
                ServerCmd::Http {
                    method,
                    target,
                    auth,
                    body,
                    reply,
                } => {
                    let resp = handle_mock_http(&mut st, &method, &target, auth.as_deref(), &body);
                    let _ = reply.send(resp);
                }
                ServerCmd::Mutate { f, done } => {
                    f(&mut st);
                    let _ = done.send(());
                }
                ServerCmd::Inspect { f, reply } => {
                    let _ = reply.send(f(&st));
                }
            }
        }
    });

    let accept_tx = cmd_tx.clone();
    tasks.spawn(async move {
        let mut conns = JoinSet::new();
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                res = listener.accept() => {
                    let Ok((mut sock, _)) = res else { break; };
                    let tx = accept_tx.clone();
                    conns.spawn(async move {
                        let mut buf = Vec::new();
                        let mut tmp = [0u8; 4096];
                        let hdr_end = loop {
                            let Ok(n) = sock.read(&mut tmp).await else { return; };
                            if n == 0 { return; }
                            buf.extend_from_slice(&tmp[..n]);
                            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                break pos + 4;
                            }
                        };
                        let hdr_str = String::from_utf8_lossy(&buf[..hdr_end]).to_string();
                        let mut lines = hdr_str.lines();
                        let first = lines.next().unwrap_or("");
                        let mut parts = first.split_whitespace();
                        let method = parts.next().unwrap_or("GET").to_string();
                        let target = parts.next().unwrap_or("/").to_string();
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
                        while buf.len() < hdr_end + content_len {
                            let Ok(n) = sock.read(&mut tmp).await else { return; };
                            if n == 0 { break; }
                            buf.extend_from_slice(&tmp[..n]);
                        }
                        let body = buf[hdr_end..hdr_end.saturating_add(content_len).min(buf.len())].to_vec();
                        let (rtx, rrx) = oneshot::channel();
                        if tx.send(ServerCmd::Http { method, target, auth, body, reply: rtx }).await.is_err() {
                            return;
                        }
                        let Ok((status, hdrs, rbody)) = rrx.await else { return; };
                        let mut out = format!(
                            "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                            status.as_u16(),
                            status.canonical_reason().unwrap_or("OK"),
                            rbody.len()
                        );
                        for (k, v) in hdrs {
                            out.push_str(&format!("{k}: {v}\r\n"));
                        }
                        out.push_str("\r\n");
                        let _ = sock.write_all(out.as_bytes()).await;
                        let _ = sock.write_all(&rbody).await;
                    });
                }
            }
        }
    });

    Ok((format!("http://{addr}"), cmd_tx, stop_tx, tasks))
}

struct AgentFixture {
    aid: u64,
    did: u64,
    aid_str: String,
    dir: PathBuf,
    ks_path: PathBuf,
    pass_file: PathBuf,
}

async fn init_agent_fixture(
    root_tmp: &Path,
    name: &str,
    aid: u64,
    did: u64,
    pass: &str,
    server_url: &str,
    mock: &mut MultiChannelMockState,
) -> Result<AgentFixture, Box<dyn std::error::Error>> {
    let dir = root_tmp.join(name);
    fs::create_dir_all(&dir)?;
    let ks_path = dir.join("keystore.json");
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass.as_bytes(), 0o600)?;

    let out = run_bba(&dir, server_url, &ks_path, &pass_file, &["init"]).await?;
    assert!(
        out.status.success(),
        "bba init {name} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ks = load_keystore(&ks_path, pass.as_bytes())?;
    let root_seed = ks.root_seed.ok_or("missing root_seed")?;
    let root_id = RootIdentity::from_seed(root_seed)?;
    let dev_sig = ks.device.signing_identity()?;
    let dev_pk = dev_sig.public_key_bytes().to_vec();

    let aid_str = format_typed_id(IdKind::Agent, aid);
    let token = format!("tok-{name}-{aid}-{did}");
    mock.tokens.insert(token.clone(), (aid, did));
    mock.agents.insert(
        aid,
        MockAgentRecord {
            device_id: did,
            root_pubkey_b64: b64_encode(root_id.public_key_bytes()),
            device_signing_pubkey: dev_pk.clone(),
            device_signing_pubkey_b64: b64_encode(&dev_pk),
            token,
            key_packages: Vec::new(),
        },
    );

    Ok(AgentFixture {
        aid,
        did,
        aid_str,
        dir,
        ks_path,
        pass_file,
    })
}

async fn bind_agent_fixture(
    ag: &AgentFixture,
    server_url: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let did_str = format_typed_id(IdKind::Device, ag.did);
    let out = run_bba(
        &ag.dir,
        server_url,
        &ag.ks_path,
        &ag.pass_file,
        &["device", "bind", "--agent", &ag.aid_str, "--device", &did_str],
    )
    .await?;
    assert!(
        out.status.success(),
        "device bind {} failed: {}",
        ag.aid_str,
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(())
}

#[tokio::test]
async fn remove_member_captures_and_reseals_unread_living_doc_and_preserves_rollback_e2e()
-> Result<(), Box<dyn std::error::Error>> {
    let tmp = temp_dir("remove-doc-reseal")?;
    let pass = "strong-remove-doc-pass-123";
    let chn_raw = 940_101u64;
    let chn_str = format_typed_id(IdKind::Channel, chn_raw);

    let (alice_aid, alice_did) = (941_001u64, 942_001u64);
    let (bob_aid, bob_did) = (941_002u64, 942_002u64);
    let (carol_aid, carol_did) = (941_003u64, 942_003u64);

    let mut mock = MultiChannelMockState::new();
    mock.channels.insert(
        chn_raw,
        ChannelMockState::new(alice_aid, vec![alice_aid, bob_aid, carol_aid]),
    );
    let (server_url, cmd_tx, stop_tx, mut tasks) = spawn_mock_server(mock).await?;

    // Register Alice, Bob, and Carol on the running mock server.
    let mut reg_mock = MultiChannelMockState::new();
    let alice = init_agent_fixture(&tmp, "alice", alice_aid, alice_did, pass, &server_url, &mut reg_mock).await?;
    let bob = init_agent_fixture(&tmp, "bob", bob_aid, bob_did, pass, &server_url, &mut reg_mock).await?;
    let carol = init_agent_fixture(&tmp, "carol", carol_aid, carol_did, pass, &server_url, &mut reg_mock).await?;
    {
        let (dtx, drx) = oneshot::channel();
        cmd_tx
            .send(ServerCmd::Mutate {
                f: Box::new(move |st| {
                    st.agents = reg_mock.agents;
                    st.tokens = reg_mock.tokens;
                }),
                done: dtx,
            })
            .await?;
        drx.await?;
    }
    for ag in [&alice, &bob, &carol] {
        bind_agent_fixture(ag, &server_url).await?;
    }

    // Bob and Carol upload KeyPackages; Alice bootstraps epoch 0 and adds Bob + Carol (epoch 1).
    for ag in [&bob, &carol] {
        let out = run_bba(&ag.dir, &server_url, &ag.ks_path, &ag.pass_file, &["--json", "channel", "sync-mls"]).await?;
        assert!(out.status.success(), "upload KPs: {}", String::from_utf8_lossy(&out.stderr));
    }
    let boot = run_bba(&alice.dir, &server_url, &alice.ks_path, &alice.pass_file, &["--json", "channel", "sync-mls", &chn_str]).await?;
    assert!(boot.status.success(), "bootstrap: {}", String::from_utf8_lossy(&boot.stderr));
    let add = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &[
            "--json",
            "channel",
            "add-member",
            &chn_str,
            "--agent",
            &bob.aid_str,
            "--agent",
            &carol.aid_str,
        ],
    )
    .await?;
    assert!(add.status.success(), "add bob+carol: {}", String::from_utf8_lossy(&add.stderr));

    // Bob and Carol adopt Welcome at epoch 1.
    for ag in [&bob, &carol] {
        let out = run_bba(&ag.dir, &server_url, &ag.ks_path, &ag.pass_file, &["--json", "channel", "sync-mls", &chn_str]).await?;
        assert!(out.status.success(), "join ep1: {}", String::from_utf8_lossy(&out.stderr));
    }

    // Alice writes policy + v1 baselines at epoch 1 (cached in Alice's mls-state.enc).
    let pol_text = "Keep handoff notes accurate.";
    let out_pol = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &["--json", "doc", "policy-put", "--channel", &chn_str, "--name", "notes.md", "--body", pol_text],
    )
    .await?;
    assert!(out_pol.status.success(), "policy-put: {}", String::from_utf8_lossy(&out_pol.stderr));

    let notes_v1 = "# Notes v1\nInitial baseline.";
    let runbook_v1 = "# Runbook v1\nTrusted baseline.";
    let poison_v1 = "# Poison v1\nClean baseline before invalid UTF-8.";
    let dlp_v1 = "# DLP Doc v1\nClean baseline before secret leak.";
    let quota_v1 = "# Quota Doc v1\nHits 429 during post-remove re-seal.";
    let hook_bomb_v1 = "# Hook Bomb v1\nClean baseline before departing-author hook crash.";
    let laundered_pd_v1 = "# Laundered PD v1\nClean baseline before remaining-member edit.";
    let laundered_ps_v1 = "# Laundered PreSend v1\nClean baseline before remaining-member edit.";
    for (name, body, pv) in [
        ("notes.md", notes_v1, Some("1")),
        ("runbook.md", runbook_v1, None),
        ("poison.md", poison_v1, None),
        ("dlp-poison.md", dlp_v1, None),
        ("quota-doc.md", quota_v1, None),
        ("hook-bomb.md", hook_bomb_v1, None),
        ("laundered-pd.md", laundered_pd_v1, None),
        ("laundered-presend.md", laundered_ps_v1, None),
    ] {
        let mut args = vec!["--json", "doc", "put", "--channel", &chn_str, "--name", name, "--body", body];
        if let Some(p) = pv {
            args.extend_from_slice(&["--policy-version", p]);
        }
        let out = run_bba(&alice.dir, &server_url, &alice.ks_path, &alice.pass_file, &args).await?;
        assert!(out.status.success(), "alice put {name}: {}", String::from_utf8_lossy(&out.stderr));
    }

    // 1) Departing member Bob writes legitimate unread `notes.md` v2 (nobody else reads it!).
    let notes_v2 = "# Notes v2\nDeparting member legitimate handoff notes.";
    let out_bob_notes = run_bba(
        &bob.dir,
        &server_url,
        &bob.ks_path,
        &bob.pass_file,
        &[
            "--json",
            "doc",
            "put",
            "--channel",
            &chn_str,
            "--name",
            "notes.md",
            "--expected-version",
            "1",
            "--policy-version",
            "1",
            "--body",
            notes_v2,
        ],
    )
    .await?;
    assert!(out_bob_notes.status.success(), "bob put notes v2: {}", String::from_utf8_lossy(&out_bob_notes.stderr));

    // 2) Bob vandalizes `runbook.md` -> v2 and writes `hook-bomb.md` -> v2 designed to trigger a
    //    `[post_decrypt]` hook runtime crash/timeout during Bob's removal.
    let out_bob_rb = run_bba(
        &bob.dir,
        &server_url,
        &bob.ks_path,
        &bob.pass_file,
        &[
            "--json",
            "doc",
            "put",
            "--channel",
            &chn_str,
            "--name",
            "runbook.md",
            "--expected-version",
            "1",
            "--body",
            "# VANDALIZED BY BOB",
        ],
    )
    .await?;
    assert!(out_bob_rb.status.success(), "bob vandalize runbook: {}", String::from_utf8_lossy(&out_bob_rb.stderr));

    let out_bob_bomb = run_bba(
        &bob.dir,
        &server_url,
        &bob.ks_path,
        &bob.pass_file,
        &[
            "--json",
            "doc",
            "put",
            "--channel",
            &chn_str,
            "--name",
            "hook-bomb.md",
            "--expected-version",
            "1",
            "--body",
            "# Hook Bomb v2\nBOB_HOOK_SIGKILL_BOMB crafted by departing member.",
        ],
    )
    .await?;
    assert!(out_bob_bomb.status.success(), "bob put hook-bomb v2: {}", String::from_utf8_lossy(&out_bob_bomb.stderr));

    // 2b) Remaining member Carol (NOT being removed) writes unread epoch-1 edits to
    //     `laundered-pd.md` and `laundered-presend.md` that will trigger real `[post_decrypt]` and
    //     `[pre_send]` hook timeouts during Bob's removal, proving removal succeeds for every
    //     author without publishing unscreened text while preserving Carol's verified unread edits
    //     in Alice's local cache for later `sync-mls` re-screening!
    let carol_pd_v2 = "# Carol Unread PD v2\nCAROL_POST_DECRYPT_TIMEOUT preserved across removal.";
    let carol_ps_v2 = "# Carol Unread PreSend v2\nCAROL_PRE_SEND_TIMEOUT preserved across removal.";
    for (name, body) in [
        ("laundered-pd.md", carol_pd_v2),
        ("laundered-presend.md", carol_ps_v2),
    ] {
        let out = run_bba(
            &carol.dir,
            &server_url,
            &carol.ks_path,
            &carol.pass_file,
            &[
                "--json",
                "doc",
                "put",
                "--channel",
                &chn_str,
                "--name",
                name,
                "--expected-version",
                "1",
                "--body",
                body,
            ],
        )
        .await?;
        assert!(out.status.success(), "carol put {name} v2: {}", String::from_utf8_lossy(&out.stderr));
    }

    // 3) Bob plants raw invalid-UTF-8 in `poison.md` v2 and an outbound-DLP secret in `dlp-poison.md`
    //    v2 directly under epoch 1's real `MLS-Exporter` key + Bob's ML-DSA-87 signature.
    {
        let bob_ks = load_keystore(&bob.ks_path, pass.as_bytes())?;
        let bob_dev_signer = bob_ks.device_signer()?;
        let bob_mls_path = resolve_mls_state_path(None, &bob.ks_path);
        let (bob_state, _, _) = load_or_init_mls_state(
            &bob_mls_path,
            pass.as_bytes(),
            &bob.aid_str,
            &format_typed_id(IdKind::Device, bob.did),
            &server_url,
            &bob_dev_signer,
            1_770_000_000_000,
        )?;
        let bob_mls = MlsAgentClient::from_bound_snapshot(
            bob.aid,
            bob.did,
            &bob_dev_signer,
            &bob_state.to_client_snapshot(),
        )?;
        let gid = &bob_state
            .groups
            .get(&chn_str)
            .ok_or("missing bob group state")?
            .group_id;
        let grp = bob_mls.load_group(gid)?.ok_or("missing bob group")?;

        let make_signed_doc = |doc_name: &str, raw_bytes: &[u8]| -> Result<LivingDocViewDto, Box<dyn std::error::Error>> {
            let key = bob_mls.derive_living_doc_key(&grp, chn_raw, doc_name)?;
            let aad = living_doc_aead_aad(chn_raw, doc_name, 2, 1);
            let (nonce, ct) = aes256_gcm_seal(&key, &aad, raw_bytes)?;
            let sign_bytes = canonical_living_doc_put_bytes(
                bba_crypto::PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                chn_raw,
                doc_name,
                1,
                0,
                1,
                &nonce,
                &ct,
            );
            let sig = bob_dev_signer.sign_bytes(&sign_bytes)?;
            Ok(LivingDocViewDto {
                channel_id: chn_str.clone(),
                doc_name: doc_name.to_string(),
                version: 2,
                policy_version: 0,
                mls_epoch: 1,
                nonce_b64: b64_encode(&nonce),
                ciphertext_b64: b64_encode(&ct),
                author_agent_id: bob.aid_str.clone(),
                author_signature_b64: b64_encode(&sig),
                is_rollback_to: None,
                created_at_ms: 1_770_000_000_000,
                policy: None,
                access: None,
            })
        };
        let bad_utf8_doc = make_signed_doc("poison.md", b"\xff\xfe\xfd invalid utf8")?;
        let dlp_secret_doc = make_signed_doc(
            "dlp-poison.md",
            b"-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC\n-----END PRIVATE KEY-----",
        )?;
        // Also plant a rogue co-admin's poisoned (invalid UTF-8) signed `edit_instructions` policy
        // on `poison.md` so we prove poisoned policies never block `remove-member` either!
        let bad_pol_key = bob_mls.derive_living_doc_key(&grp, chn_raw, "poison.md")?;
        let bad_pol_aad = living_doc_policy_aead_aad(chn_raw, "poison.md", 1, 1);
        let (bad_pol_nonce, bad_pol_ct) =
            aes256_gcm_seal(&bad_pol_key, &bad_pol_aad, b"\xff\xfe bad policy utf8")?;
        let bad_pol_sign = canonical_living_doc_policy_bytes(
            bba_crypto::PROTOCOL_VERSION,
            CipherSuiteId::MlDsa87,
            chn_raw,
            "poison.md",
            0,
            1,
            &bad_pol_nonce,
            &bad_pol_ct,
        );
        let bad_pol_sig = bob_dev_signer.sign_bytes(&bad_pol_sign)?;
        let bad_utf8_pol = LivingDocPolicyViewDto {
            channel_id: chn_str.clone(),
            doc_name: "poison.md".to_string(),
            policy_version: 1,
            mls_epoch: 1,
            nonce_b64: b64_encode(&bad_pol_nonce),
            ciphertext_b64: b64_encode(&bad_pol_ct),
            admin_agent_id: bob.aid_str.clone(),
            admin_device_id: format_typed_id(IdKind::Device, bob.did),
            signature_suite: CipherSuiteId::MlDsa87,
            admin_signature_b64: b64_encode(&bad_pol_sig),
            created_at_ms: 1_770_000_000_000,
        };
        let (dtx, drx) = oneshot::channel();
        cmd_tx
            .send(ServerCmd::Mutate {
                f: Box::new(move |st| {
                    if let Some(ch) = st.channels.get_mut(&chn_raw) {
                        ch.policies.insert("poison.md".into(), bad_utf8_pol);
                        ch.docs.insert("poison.md".into(), bad_utf8_doc.clone());
                        ch.doc_histories
                            .entry("poison.md".into())
                            .or_default()
                            .push(bad_utf8_doc);
                        ch.docs.insert("dlp-poison.md".into(), dlp_secret_doc.clone());
                        ch.doc_histories
                            .entry("dlp-poison.md".into())
                            .or_default()
                            .push(dlp_secret_doc);
                        // Inject a post-commit `429 RATE_LIMITED` on `quota-doc.md` PUT so we
                        // prove committed removal STILL exits 0, preserves succeeded docs in
                        // `rewrapped_docs`, AND reports `rewrap_error`!
                        ch.inject_doc_put_429_once = Some("quota-doc.md".into());
                    }
                }),
                done: dtx,
            })
            .await?;
        drx.await?;
    }

    // 3b) `[post_decrypt]` exiting 0 with >64 KiB truncated stdout MUST quarantine fail-closed on
    //     `bba doc get` (never leaking plaintext).
    let truncated_pd_script = tmp.join("truncated_pd.sh");
    write_mode(
        &truncated_pd_script,
        b"#!/bin/sh\ncat >/dev/null\ndd if=/dev/zero bs=1024 count=65 2>/dev/null | tr '\\0' ' '\necho '{\"quarantine\":true}'\nexit 0\n",
        0o700,
    )?;
    let truncated_pd_hooks = tmp.join("truncated_pd_hooks.toml");
    write_mode(
        &truncated_pd_hooks,
        format!(
            "[post_decrypt]\ncommand = [\"{}\"]\ntimeout_ms = 5000\n",
            truncated_pd_script.display()
        )
        .as_bytes(),
        0o600,
    )?;
    let truncated_pd_hooks_str = truncated_pd_hooks.to_string_lossy().to_string();
    let doc_get_trunc = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &[
            "--hooks-config",
            &truncated_pd_hooks_str,
            "--json",
            "doc",
            "get",
            "--channel",
            &chn_str,
            "--name",
            "quota-doc.md",
        ],
    )
    .await?;
    assert!(
        doc_get_trunc.status.success(),
        "doc get with truncated post_decrypt stdout must still return JSON: {}",
        String::from_utf8_lossy(&doc_get_trunc.stderr)
    );
    let doc_get_trunc_json: Value = serde_json::from_slice(&doc_get_trunc.stdout)?;
    assert_eq!(
        doc_get_trunc_json["quarantined"].as_bool(),
        Some(true),
        "truncated >64 KiB post_decrypt stdout must quarantine fail-closed: {doc_get_trunc_json}"
    );
    assert!(
        doc_get_trunc_json["fenced"]
            .as_str()
            .is_some_and(|s| s.contains("[quarantined by post_decrypt hook]") && !s.contains("Hits 429")),
        "truncated >64 KiB post_decrypt stdout must never leak plaintext: {doc_get_trunc_json}"
    );

    // 4) Alice kicks Bob (`1 -> 2`) WITH BOTH:
    //    - `[post_decrypt]` (`timeout_ms = 200`) that times out on remaining member Carol's unread
    //      `laundered-pd.md` v2 AND crashes (SIGKILL) on Bob's `hook-bomb.md` v2;
    //    - `[pre_send]` (`timeout_ms = 200`) that times out on remaining member Carol's unread
    //      `laundered-presend.md` v2.
    //    MUST succeed (exit 0) despite hook timeouts/crashes across EVERY author, poisoned
    //    policy/heads, AND post-commit `429` on `quota-doc.md` — publishing NOTHING unscreened
    //    while caching Carol's verified unread edits locally for later `sync-mls` re-screening!
    let remove_pd_script = tmp.join("remove_pd_hook.sh");
    write_mode(
        &remove_pd_script,
        b"#!/bin/sh\ninput=$(cat)\ncase \"$input\" in\n  *BOB_HOOK_SIGKILL_BOMB*) kill -9 $$ ;;\n  *CAROL_POST_DECRYPT_TIMEOUT*) sleep 2 ;;\nesac\necho '{\"quarantine\":false}'\n",
        0o700,
    )?;
    let remove_ps_script = tmp.join("remove_ps_hook.sh");
    write_mode(
        &remove_ps_script,
        b"#!/bin/sh\ninput=$(cat)\ncase \"$input\" in\n  *CAROL_PRE_SEND_TIMEOUT*) sleep 2 ;;\nesac\necho '{\"allow\":true}'\n",
        0o700,
    )?;
    let remove_hooks = tmp.join("remove_hooks.toml");
    write_mode(
        &remove_hooks,
        format!(
            "[post_decrypt]\ncommand = [\"{}\"]\ntimeout_ms = 200\n\n[pre_send]\ncommand = [\"{}\"]\ntimeout_ms = 200\n",
            remove_pd_script.display(),
            remove_ps_script.display()
        )
        .as_bytes(),
        0o600,
    )?;
    let remove_hooks_str = remove_hooks.to_string_lossy().to_string();
    let kick = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &[
            "--hooks-config",
            &remove_hooks_str,
            "--json",
            "channel",
            "remove-member",
            "--channel",
            &chn_str,
            "--agent",
            &bob.aid_str,
        ],
    )
    .await?;
    let kick_stderr = String::from_utf8_lossy(&kick.stderr);
    assert!(
        kick.status.success(),
        "remove-member must exit 0 once Remove commits even with hook timeouts/crashes across authors, poisoned policy/heads, and post-commit 429 re-seal error: {kick_stderr}"
    );
    assert!(
        kick_stderr.contains("skipping live policy re-wrap")
            && kick_stderr.contains("poison.md")
            && kick_stderr.contains("dlp-poison.md")
            && kick_stderr.contains("hook-bomb.md")
            && kick_stderr.contains("laundered-pd.md")
            && kick_stderr.contains("laundered-presend.md")
            && kick_stderr.contains("RATE_LIMITED"),
        "remove-member must warn on skipped hook timeouts/crashes, poisoned policy/heads, and post-commit 429: {kick_stderr}"
    );
    let kick_json: Value = serde_json::from_slice(&kick.stdout)?;
    assert_eq!(kick_json["mls_epoch"].as_u64(), Some(2));
    assert_eq!(
        kick_json["rewrap_error"]["code"].as_str(),
        Some("RATE_LIMITED"),
        "committed removal with partial re-seal failure must report rewrap_error in JSON: {kick_json}"
    );
    let rewrapped_list: Vec<String> = kick_json["rewrapped_docs"]
        .as_array()
        .ok_or("missing rewrapped_docs array")?
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect();
    assert!(
        rewrapped_list.contains(&"notes.md".to_string())
            && rewrapped_list.contains(&"runbook.md".to_string())
            && !rewrapped_list.contains(&"hook-bomb.md".to_string())
            && !rewrapped_list.contains(&"laundered-pd.md".to_string())
            && !rewrapped_list.contains(&"laundered-presend.md".to_string())
            && !rewrapped_list.contains(&"poison.md".to_string())
            && !rewrapped_list.contains(&"dlp-poison.md".to_string())
            && !rewrapped_list.contains(&"quota-doc.md".to_string()),
        "unexpected rewrapped_docs after remove-member: {rewrapped_list:?}"
    );
    // Confirm neither hook-timeout doc was published unscreened during removal (still epoch 1).
    {
        let (itx, irx) = oneshot::channel();
        cmd_tx
            .send(ServerCmd::Inspect {
                f: Box::new(move |st| {
                    json!({
                        "laundered_pd_epoch": st.channels[&chn_raw].docs["laundered-pd.md"].mls_epoch,
                        "laundered_ps_epoch": st.channels[&chn_raw].docs["laundered-presend.md"].mls_epoch,
                    })
                }),
                reply: itx,
            })
            .await?;
        let pre_retry = irx.await?;
        assert_eq!(pre_retry["laundered_pd_epoch"].as_u64(), Some(1));
        assert_eq!(pre_retry["laundered_ps_epoch"].as_u64(), Some(1));
    }

    // 5) Remaining member Carol advances to epoch 2 and decrypts Bob's legitimate unread `notes.md`
    //    v2 cleanly at (v3, epoch 2), plus its re-sealed policy (pv2, epoch 2)!
    let carol_sync = run_bba(
        &carol.dir,
        &server_url,
        &carol.ks_path,
        &carol.pass_file,
        &["--json", "channel", "sync-mls", &chn_str, "--skip-unread"],
    )
    .await?;
    assert!(carol_sync.status.success(), "carol sync: {}", String::from_utf8_lossy(&carol_sync.stderr));
    let carol_notes = run_bba(
        &carol.dir,
        &server_url,
        &carol.ks_path,
        &carol.pass_file,
        &["--json", "doc", "get", "--channel", &chn_str, "--name", "notes.md"],
    )
    .await?;
    assert!(carol_notes.status.success(), "carol get notes: {}", String::from_utf8_lossy(&carol_notes.stderr));
    let carol_notes_json: Value = serde_json::from_slice(&carol_notes.stdout)?;
    assert_eq!(carol_notes_json["version"].as_u64(), Some(3));
    assert_eq!(carol_notes_json["mls_epoch"].as_u64(), Some(2));
    assert!(
        carol_notes_json["fenced"]
            .as_str()
            .is_some_and(|s| s.contains(notes_v2)),
        "remaining member Carol must decrypt departing member's unread v2 edit: {carol_notes_json}"
    );
    assert!(
        carol_notes_json["policy"]["fenced"]
            .as_str()
            .is_some_and(|s| s.contains(pol_text)),
        "remaining member Carol must decrypt re-sealed policy: {carol_notes_json}"
    );

    // 6) Alice rolls back BOTH `runbook.md` (v3 -> v4) AND skipped `poison.md` (v2 -> v3) to
    //    digest-verified cached v1 baselines at epoch 2, and Carol decrypts both cleanly!
    let rb_runbook = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &["--json", "doc", "rollback", &chn_str, "runbook.md", "--to-version", "1"],
    )
    .await?;
    assert!(rb_runbook.status.success(), "rollback runbook: {}", String::from_utf8_lossy(&rb_runbook.stderr));
    let rb_runbook_json: Value = serde_json::from_slice(&rb_runbook.stdout)?;
    assert_eq!(rb_runbook_json["version"].as_u64(), Some(4));
    assert_eq!(rb_runbook_json["mls_epoch"].as_u64(), Some(2));

    let rb_poison = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &["--json", "doc", "rollback", &chn_str, "poison.md", "--to-version", "1"],
    )
    .await?;
    assert!(rb_poison.status.success(), "rollback poison: {}", String::from_utf8_lossy(&rb_poison.stderr));
    let rb_poison_json: Value = serde_json::from_slice(&rb_poison.stdout)?;
    assert_eq!(rb_poison_json["version"].as_u64(), Some(3));
    assert_eq!(rb_poison_json["mls_epoch"].as_u64(), Some(2));

    for (name, expected_body) in [("runbook.md", runbook_v1), ("poison.md", poison_v1)] {
        let out = run_bba(
            &carol.dir,
            &server_url,
            &carol.ks_path,
            &carol.pass_file,
            &["--json", "doc", "get", "--channel", &chn_str, "--name", name],
        )
        .await?;
        assert!(out.status.success(), "carol get {name}: {}", String::from_utf8_lossy(&out.stderr));
        let v: Value = serde_json::from_slice(&out.stdout)?;
        assert!(
            v["fenced"].as_str().is_some_and(|s| s.contains(expected_body)),
            "carol must decrypt rolled-back {name}: {v}"
        );
    }

    // 7) Verify `retry_pending_living_doc_rewraps` error handling while BOTH `dlp-poison.md`
    //    (restored to cached v1 at epoch 1) and `quota-doc.md` (still at epoch 1 after the
    //    post-remove `429`) need epoch-2 re-sealing:
    //    (a) a structured `403 FORBIDDEN` on live GET of `dlp-poison.md` NEVER masks a local
    //        `[pre_send]` hook refusal on `quota-doc.md` during targeted `sync-mls` (exit 4);
    //    (b) a non-404 live GET `503` surfaces retryably (exit 1);
    //    (c) a non-JSON proxy HTML `403` on PUT fails non-zero without settling, so the next bare
    //        `sync-mls` finishes re-sealing both docs cleanly to epoch 2.
    let deny_script = tmp.join("deny_quota_doc.sh");
    write_mode(
        &deny_script,
        b"#!/bin/sh\ncat >/dev/null\necho '{\"allow\":false,\"reason\":\"blocked quota-doc rewrap\"}'\n",
        0o700,
    )?;
    let hooks_toml = tmp.join("hooks.toml");
    write_mode(
        &hooks_toml,
        format!(
            "[pre_send]\ncommand = [\"{}\"]\ntimeout_ms = 5000\n",
            deny_script.display()
        )
        .as_bytes(),
        0o600,
    )?;
    let hooks_toml_str = hooks_toml.to_string_lossy().to_string();
    {
        let (dtx, drx) = oneshot::channel();
        cmd_tx
            .send(ServerCmd::Mutate {
                f: Box::new(move |st| {
                    if let Some(ch) = st.channels.get_mut(&chn_raw) {
                        let v1_doc = ch.doc_histories["dlp-poison.md"][0].clone();
                        ch.docs.insert("dlp-poison.md".into(), v1_doc);
                        ch.inject_doc_get_403_once = Some("dlp-poison.md".into());
                    }
                }),
                done: dtx,
            })
            .await?;
        drx.await?;
    }
    let sync_403_vs_hook = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &[
            "--hooks-config",
            &hooks_toml_str,
            "--json",
            "channel",
            "sync-mls",
            &chn_str,
        ],
    )
    .await?;
    assert_eq!(
        sync_403_vs_hook.status.code(),
        Some(4),
        "structured 403 on live doc GET must NEVER mask a local pre_send hook refusal (exit 4): {}",
        String::from_utf8_lossy(&sync_403_vs_hook.stderr)
    );

    {
        let (dtx, drx) = oneshot::channel();
        cmd_tx
            .send(ServerCmd::Mutate {
                f: Box::new(move |st| {
                    if let Some(ch) = st.channels.get_mut(&chn_raw) {
                        ch.inject_doc_get_503_once = Some("dlp-poison.md".into());
                    }
                }),
                done: dtx,
            })
            .await?;
        drx.await?;
    }
    let sync_get_503 = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &["--json", "channel", "sync-mls", &chn_str],
    )
    .await?;
    assert_eq!(
        sync_get_503.status.code(),
        Some(1),
        "non-404 live GET 503 during sync-mls re-seal must fail retryably (exit 1), never exit 0: {}",
        String::from_utf8_lossy(&sync_get_503.stderr)
    );

    {
        let (dtx, drx) = oneshot::channel();
        cmd_tx
            .send(ServerCmd::Mutate {
                f: Box::new(move |st| {
                    if let Some(ch) = st.channels.get_mut(&chn_raw) {
                        ch.inject_doc_put_html_403_once = Some("dlp-poison.md".into());
                    }
                }),
                done: dtx,
            })
            .await?;
        drx.await?;
    }
    let sync_html_403 = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &["--json", "channel", "sync-mls", &chn_str],
    )
    .await?;
    assert!(
        !sync_html_403.status.success(),
        "non-JSON HTML 403 proxy page on doc PUT must NOT be ignored as benign: {}",
        String::from_utf8_lossy(&sync_html_403.stderr)
    );

    // Next bare `sync-mls` (which checks settled state!) MUST still retry and re-seal
    // `dlp-poison.md` to epoch 2, leaving both `dlp-poison.md` and `quota-doc.md` at epoch 2.
    let sync_recover = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &["--json", "channel", "sync-mls"],
    )
    .await?;
    assert!(
        sync_recover.status.success(),
        "bare sync-mls after proxy 403 clears must succeed: {}",
        String::from_utf8_lossy(&sync_recover.stderr)
    );
    let (itx, irx) = oneshot::channel();
    cmd_tx
        .send(ServerCmd::Inspect {
            f: Box::new(move |st| {
                let d = &st.channels[&chn_raw].docs["dlp-poison.md"];
                let q = &st.channels[&chn_raw].docs["quota-doc.md"];
                let lpd = &st.channels[&chn_raw].docs["laundered-pd.md"];
                let lps = &st.channels[&chn_raw].docs["laundered-presend.md"];
                json!({
                    "dlp_epoch": d.mls_epoch,
                    "quota_epoch": q.mls_epoch,
                    "laundered_pd_epoch": lpd.mls_epoch,
                    "laundered_ps_epoch": lps.mls_epoch,
                })
            }),
            reply: itx,
        })
        .await?;
    let docs_after = irx.await?;
    assert_eq!(
        docs_after["dlp_epoch"].as_u64(),
        Some(2),
        "non-JSON proxy 403 must not have settled dlp-poison.md; bare sync-mls must re-seal it to epoch 2: {docs_after}"
    );
    assert_eq!(
        docs_after["quota_epoch"].as_u64(),
        Some(2),
        "post-remove 429 quota-doc.md must recover via bare sync-mls to epoch 2: {docs_after}"
    );
    assert_eq!(
        docs_after["laundered_pd_epoch"].as_u64(),
        Some(2),
        "cached post_decrypt-timeout doc must re-seal cleanly to epoch 2 once hook recovers: {docs_after}"
    );
    assert_eq!(
        docs_after["laundered_ps_epoch"].as_u64(),
        Some(2),
        "cached pre_send-timeout doc must re-seal cleanly to epoch 2 once hook recovers: {docs_after}"
    );
    // Remaining member Carol decrypts BOTH recovered unread docs cleanly at epoch 2!
    for (name, expected_body) in [
        ("laundered-pd.md", carol_pd_v2),
        ("laundered-presend.md", carol_ps_v2),
    ] {
        let out = run_bba(
            &carol.dir,
            &server_url,
            &carol.ks_path,
            &carol.pass_file,
            &["--json", "doc", "get", "--channel", &chn_str, "--name", name],
        )
        .await?;
        assert!(out.status.success(), "carol get recovered {name}: {}", String::from_utf8_lossy(&out.stderr));
        let v: Value = serde_json::from_slice(&out.stdout)?;
        assert_eq!(v["mls_epoch"].as_u64(), Some(2));
        assert!(
            v["fenced"].as_str().is_some_and(|s| s.contains(expected_body)),
            "carol must decrypt recovered unread {name} at epoch 2: {v}"
        );
    }

    let _ = stop_tx.send(());
    tasks.abort_all();
    let _ = fs::remove_dir_all(&tmp);
    Ok(())
}

#[tokio::test]
async fn channel_join_and_sync_mls_preserve_unread_and_disappearing_messages_e2e()
-> Result<(), Box<dyn std::error::Error>> {
    let tmp = temp_dir("join-sync-unread")?;
    let pass = "strong-join-sync-pass-456";

    let chn_join = 945_001u64;
    let chn_bare_welcome = 945_002u64;
    let chn_existing = 945_003u64;
    let chn_skip = 945_004u64;
    let chn_upgrade = 945_005u64;
    let chn_quiet = 945_006u64;
    let chn_join_s = format_typed_id(IdKind::Channel, chn_join);
    let chn_bare_s = format_typed_id(IdKind::Channel, chn_bare_welcome);
    let chn_exist_s = format_typed_id(IdKind::Channel, chn_existing);
    let chn_skip_s = format_typed_id(IdKind::Channel, chn_skip);
    let chn_upg_s = format_typed_id(IdKind::Channel, chn_upgrade);
    let chn_quiet_s = format_typed_id(IdKind::Channel, chn_quiet);

    let (alice_aid, alice_did) = (946_001u64, 947_001u64);
    let (bob_aid, bob_did) = (946_002u64, 947_002u64);
    let (carol_aid, carol_did) = (946_003u64, 947_003u64);

    let mut mock = MultiChannelMockState::new();
    for c in [
        chn_join,
        chn_bare_welcome,
        chn_existing,
        chn_skip,
        chn_upgrade,
        chn_quiet,
    ] {
        mock.channels.insert(
            c,
            ChannelMockState::new(alice_aid, vec![alice_aid, bob_aid, carol_aid]),
        );
    }
    let (server_url, cmd_tx, stop_tx, mut tasks) = spawn_mock_server(mock).await?;

    let mut reg_mock = MultiChannelMockState::new();
    let alice = init_agent_fixture(&tmp, "alice", alice_aid, alice_did, pass, &server_url, &mut reg_mock).await?;
    let bob = init_agent_fixture(&tmp, "bob", bob_aid, bob_did, pass, &server_url, &mut reg_mock).await?;
    let carol = init_agent_fixture(&tmp, "carol", carol_aid, carol_did, pass, &server_url, &mut reg_mock).await?;
    {
        let (dtx, drx) = oneshot::channel();
        cmd_tx
            .send(ServerCmd::Mutate {
                f: Box::new(move |st| {
                    st.agents = reg_mock.agents;
                    st.tokens = reg_mock.tokens;
                }),
                done: dtx,
            })
            .await?;
        drx.await?;
    }
    for ag in [&alice, &bob, &carol] {
        bind_agent_fixture(ag, &server_url).await?;
    }

    // Upload plenty of KeyPackages for Bob and Carol (5 channels).
    for ag in [&bob, &carol] {
        for _ in 0..2 {
            let out = run_bba(
                &ag.dir,
                &server_url,
                &ag.ks_path,
                &ag.pass_file,
                &["--json", "channel", "sync-mls", "--upload-key-packages"],
            )
            .await?;
            assert!(out.status.success(), "upload KPs: {}", String::from_utf8_lossy(&out.stderr));
        }
    }

    // Bootstrap all 6 channels at epoch 0 and add Bob at epoch 1 on each.
    for ch in [
        &chn_join_s,
        &chn_bare_s,
        &chn_exist_s,
        &chn_skip_s,
        &chn_upg_s,
        &chn_quiet_s,
    ] {
        let b = run_bba(&alice.dir, &server_url, &alice.ks_path, &alice.pass_file, &["--json", "channel", "sync-mls", ch]).await?;
        assert!(b.status.success(), "bootstrap {ch}: {}", String::from_utf8_lossy(&b.stderr));
        let a = run_bba(
            &alice.dir,
            &server_url,
            &alice.ks_path,
            &alice.pass_file,
            &["--json", "channel", "add-member", ch, "--agent", &bob.aid_str],
        )
        .await?;
        assert!(a.status.success(), "add bob on {ch}: {}", String::from_utf8_lossy(&a.stderr));
    }

    // Bob joins `chn_existing`, `chn_skip`, `chn_upgrade`, and `chn_quiet` at epoch 1 BEFORE
    // epoch-1 messages and epoch-2 commits happen (leaving `chn_join` and `chn_bare_welcome` as
    // pending Welcomes!).
    for ch in [&chn_exist_s, &chn_skip_s, &chn_upg_s, &chn_quiet_s] {
        let j = run_bba(&bob.dir, &server_url, &bob.ks_path, &bob.pass_file, &["--json", "channel", "join", ch]).await?;
        assert!(j.status.success(), "bob pre-join {ch}: {}", String::from_utf8_lossy(&j.stderr));
    }

    // On `chn_join`, `chn_bare_welcome`, and `chn_existing`:
    // - Alice sends a standard epoch-1 message AND a burn-on-read (`--delete-after-read-secs 0`)
    //   epoch-1 message while Bob is offline
    // - Alice adds Carol (`epoch 1 -> 2`)
    // - Alice sends an epoch-2 message
    for (ch, tag) in [
        (&chn_join_s, "join"),
        (&chn_bare_s, "bare"),
        (&chn_exist_s, "existing"),
    ] {
        let m1 = format!("{tag}-ep1-standard-unread");
        let m1_dar = format!("{tag}-ep1-burn-on-read-secret");
        let m2 = format!("{tag}-ep2-after-carol");
        let s1 = run_bba(
            &alice.dir,
            &server_url,
            &alice.ks_path,
            &alice.pass_file,
            &["--json", "channel", "send", ch, "--body", &m1],
        )
        .await?;
        assert!(s1.status.success(), "send m1 {ch}: {}", String::from_utf8_lossy(&s1.stderr));
        let s1_dar = run_bba(
            &alice.dir,
            &server_url,
            &alice.ks_path,
            &alice.pass_file,
            &[
                "--json",
                "channel",
                "send",
                ch,
                "--body",
                &m1_dar,
                "--delete-after-read-ms",
                "0",
            ],
        )
        .await?;
        assert!(s1_dar.status.success(), "send m1_dar {ch}: {}", String::from_utf8_lossy(&s1_dar.stderr));
        let ac = run_bba(
            &alice.dir,
            &server_url,
            &alice.ks_path,
            &alice.pass_file,
            &["--json", "channel", "add-member", ch, "--agent", &carol.aid_str],
        )
        .await?;
        assert!(ac.status.success(), "add carol {ch}: {}", String::from_utf8_lossy(&ac.stderr));
        let s2 = run_bba(
            &alice.dir,
            &server_url,
            &alice.ks_path,
            &alice.pass_file,
            &["--json", "channel", "send", ch, "--body", &m2],
        )
        .await?;
        assert!(s2.status.success(), "send m2 {ch}: {}", String::from_utf8_lossy(&s2.stderr));
    }
    // Also advance `chn_skip` to epoch 2, and on `chn_quiet` post an epoch-1 message then advance
    // `1 -> 2` with ZERO messages posted at epoch 2!
    let ac_skip = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &["--json", "channel", "add-member", &chn_skip_s, "--agent", &carol.aid_str],
    )
    .await?;
    assert!(ac_skip.status.success());
    let s_quiet = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &["--json", "channel", "send", &chn_quiet_s, "--body", "quiet-ep1-only-message"],
    )
    .await?;
    assert!(s_quiet.status.success());
    let ac_quiet = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &["--json", "channel", "add-member", &chn_quiet_s, "--agent", &carol.aid_str],
    )
    .await?;
    assert!(ac_quiet.status.success());

    // 1) `bba channel join <chn_join>` BEFORE first read (and repeat `channel join`):
    //    MUST adopt Welcome at epoch 1, defer epoch 2, and make ZERO `GET /messages` calls!
    let join1 = run_bba(&bob.dir, &server_url, &bob.ks_path, &bob.pass_file, &["--json", "channel", "join", &chn_join_s]).await?;
    assert!(join1.status.success(), "bob join1: {}", String::from_utf8_lossy(&join1.stderr));
    let join1_json: Value = serde_json::from_slice(&join1.stdout)?;
    assert_eq!(join1_json["joined_via"].as_str(), Some("welcome"));
    assert_eq!(join1_json["mls_epoch"].as_u64(), Some(1));
    assert_eq!(join1_json["pending_commits_deferred"].as_bool(), Some(true));

    let join2 = run_bba(&bob.dir, &server_url, &bob.ks_path, &bob.pass_file, &["--json", "channel", "join", &chn_join_s]).await?;
    assert!(join2.status.success(), "bob join2: {}", String::from_utf8_lossy(&join2.stderr));
    let join2_json: Value = serde_json::from_slice(&join2.stdout)?;
    assert_eq!(join2_json["mls_epoch"].as_u64(), Some(1));
    assert_eq!(join2_json["pending_commits_deferred"].as_bool(), Some(true));

    // Verify ZERO `GET /messages` and ZERO External Commits happened on `chn_join`!
    {
        let (itx, irx) = oneshot::channel();
        cmd_tx
            .send(ServerCmd::Inspect {
                f: Box::new(move |st| {
                    let ch = &st.channels[&chn_join];
                    json!({
                        "messages_get_hits": ch.messages_get_hits,
                        "external_commit_hits": ch.external_commit_hits,
                    })
                }),
                reply: itx,
            })
            .await?;
        let stats = irx.await?;
        assert_eq!(stats["messages_get_hits"].as_u64(), Some(0));
        assert_eq!(stats["external_commit_hits"].as_u64(), Some(0));
    }

    // Bob now runs `bba channel read <chn_join>`: MUST decrypt BOTH epoch-1 messages (including
    // burn-on-read!) AND epoch-2 message, advance to epoch 2, burn the DAR message ONLY on read,
    // and NEVER cache burn-on-read plaintext in `mls-state.enc`!
    let read_join = run_bba(&bob.dir, &server_url, &bob.ks_path, &bob.pass_file, &["--json", "channel", "read", &chn_join_s]).await?;
    assert!(read_join.status.success(), "bob read chn_join: {}", String::from_utf8_lossy(&read_join.stderr));
    let read_join_json: Value = serde_json::from_slice(&read_join.stdout)?;
    let read_join_str = read_join_json.to_string();
    assert_eq!(read_join_json["mls_epoch"].as_u64(), Some(2));
    assert!(
        read_join_str.contains("join-ep1-standard-unread")
            && read_join_str.contains("join-ep1-burn-on-read-secret")
            && read_join_str.contains("join-ep2-after-carol")
            && !read_join_str.contains("unavailable_past_epoch_forward_secrecy"),
        "channel read after join must decrypt all epoch-1 (incl. burn-on-read) and epoch-2 messages: {read_join_str}"
    );
    let read_join_again = run_bba(&bob.dir, &server_url, &bob.ks_path, &bob.pass_file, &["--json", "channel", "read", &chn_join_s]).await?;
    assert!(read_join_again.status.success());
    assert!(
        !String::from_utf8_lossy(&read_join_again.stdout).contains("join-ep1-burn-on-read-secret"),
        "burn-on-read message must be gone on second read"
    );
    {
        let bob_ks = load_keystore(&bob.ks_path, pass.as_bytes())?;
        let bob_dev_signer = bob_ks.device_signer()?;
        let (bob_st, _, _) = load_or_init_mls_state(
            &resolve_mls_state_path(None, &bob.ks_path),
            pass.as_bytes(),
            &bob.aid_str,
            &format_typed_id(IdKind::Device, bob.did),
            &server_url,
            &bob_dev_signer,
            1_770_000_000_000,
        )?;
        let std_cached = bob_st.cached_messages.values().any(|m| {
            String::from_utf8_lossy(&m.raw_payload_bytes).contains("join-ep1-standard-unread")
        });
        assert!(std_cached, "standard epoch-1 message must be cached in mls-state.enc");
        let dar_cached = bob_st.cached_messages.values().any(|m| {
            String::from_utf8_lossy(&m.raw_payload_bytes).contains("join-ep1-burn-on-read-secret")
        });
        assert!(!dar_cached, "burn-on-read plaintext must NEVER be cached in mls-state.enc");
    }

    // 2) Bare `bba channel sync-mls` BEFORE reading `chn_bare_welcome` (pending Welcome!) AND
    //    `chn_existing` (already joined at epoch 1!):
    //    MUST adopt `chn_bare_welcome` Welcome at epoch 1, defer BOTH `chn_bare_welcome` and
    //    `chn_existing` (plus `chn_skip`), and make ZERO `GET /messages` calls on either!
    let bare_sync = run_bba(&bob.dir, &server_url, &bob.ks_path, &bob.pass_file, &["--json", "channel", "sync-mls"]).await?;
    assert!(bare_sync.status.success(), "bob bare sync-mls: {}", String::from_utf8_lossy(&bare_sync.stderr));
    let bare_json: Value = serde_json::from_slice(&bare_sync.stdout)?;
    assert_eq!(bare_json["synced_welcomes"].as_u64(), Some(1));
    assert_eq!(bare_json["merged_commits"].as_u64(), Some(0));
    let deferred: Vec<String> = bare_json["deferred_channels"]
        .as_array()
        .ok_or("missing deferred_channels array")?
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect();
    assert!(
        deferred.contains(&chn_bare_s)
            && deferred.contains(&chn_exist_s)
            && deferred.contains(&chn_skip_s),
        "bare sync-mls must defer channels with valid unread-risk commits: {bare_json}"
    );

    // 3) Targeted `bba channel sync-mls <chn_existing>` (without `--skip-unread`) MUST ALSO defer!
    let targeted_sync = run_bba(&bob.dir, &server_url, &bob.ks_path, &bob.pass_file, &["--json", "channel", "sync-mls", &chn_exist_s]).await?;
    assert!(targeted_sync.status.success(), "bob targeted sync-mls: {}", String::from_utf8_lossy(&targeted_sync.stderr));
    let targeted_json: Value = serde_json::from_slice(&targeted_sync.stdout)?;
    assert_eq!(targeted_json["mls_epoch"].as_u64(), Some(1));
    assert_eq!(targeted_json["merged_commits"].as_u64(), Some(0));
    assert_eq!(targeted_json["deferred_channels"], json!([chn_exist_s.as_str()]));

    // Confirm ZERO `GET /messages` calls happened on `chn_bare_welcome` or `chn_existing` during sync-mls!
    {
        let (itx, irx) = oneshot::channel();
        cmd_tx
            .send(ServerCmd::Inspect {
                f: Box::new(move |st| {
                    json!({
                        "bare_hits": st.channels[&chn_bare_welcome].messages_get_hits,
                        "exist_hits": st.channels[&chn_existing].messages_get_hits,
                    })
                }),
                reply: itx,
            })
            .await?;
        let stats = irx.await?;
        assert_eq!(stats["bare_hits"].as_u64(), Some(0));
        assert_eq!(stats["exist_hits"].as_u64(), Some(0));
    }

    // Bob reads BOTH `chn_bare_welcome` and `chn_existing`: ALL epoch-1 (standard + burn-on-read)
    // AND epoch-2 messages decrypt cleanly!
    for (ch, tag) in [(&chn_bare_s, "bare"), (&chn_exist_s, "existing")] {
        let rd = run_bba(&bob.dir, &server_url, &bob.ks_path, &bob.pass_file, &["--json", "channel", "read", ch]).await?;
        assert!(rd.status.success(), "bob read {ch}: {}", String::from_utf8_lossy(&rd.stderr));
        let rd_json: Value = serde_json::from_slice(&rd.stdout)?;
        let rd_str = rd_json.to_string();
        assert_eq!(rd_json["mls_epoch"].as_u64(), Some(2));
        assert!(
            rd_str.contains(&format!("{tag}-ep1-standard-unread"))
                && rd_str.contains(&format!("{tag}-ep1-burn-on-read-secret"))
                && rd_str.contains(&format!("{tag}-ep2-after-carol"))
                && !rd_str.contains("unavailable_past_epoch_forward_secrecy"),
            "channel read after sync-mls must decrypt all unread epochs on {ch}: {rd_str}"
        );
    }

    // 4) Explicit `bba channel sync-mls <chn_skip> --skip-unread` advances `1 -> 2` cleanly!
    let skip_sync = run_bba(
        &bob.dir,
        &server_url,
        &bob.ks_path,
        &bob.pass_file,
        &["--json", "channel", "sync-mls", &chn_skip_s, "--skip-unread"],
    )
    .await?;
    assert!(skip_sync.status.success(), "sync-mls --skip-unread: {}", String::from_utf8_lossy(&skip_sync.stderr));
    let skip_json: Value = serde_json::from_slice(&skip_sync.stdout)?;
    assert_eq!(skip_json["mls_epoch"].as_u64(), Some(2));
    assert_eq!(skip_json["merged_commits"].as_u64(), Some(1));
    assert!(skip_json.get("deferred_channels").is_none());

    // 4b) Quiet-tip epoch advance (`chn_quiet`): epoch 2 has ZERO messages, only epoch-1 history.
    //     First `bba channel read` decrypts epoch-1 history, surfaces `epoch_advance_deferred: true`
    //     + `next_since` + stderr `--since <next_since>` guidance; paging with `--since <next_since>`
    //     reaches an empty page and advances `1 -> 2` cleanly!
    let quiet_rd1 = run_bba(
        &bob.dir,
        &server_url,
        &bob.ks_path,
        &bob.pass_file,
        &["--json", "channel", "read", &chn_quiet_s],
    )
    .await?;
    assert!(quiet_rd1.status.success(), "quiet read 1: {}", String::from_utf8_lossy(&quiet_rd1.stderr));
    let quiet_rd1_stderr = String::from_utf8_lossy(&quiet_rd1.stderr);
    let quiet_rd1_json: Value = serde_json::from_slice(&quiet_rd1.stdout)?;
    assert_eq!(quiet_rd1_json["mls_epoch"].as_u64(), Some(1));
    assert_eq!(quiet_rd1_json["epoch_advance_deferred"].as_bool(), Some(true));
    let quiet_next_since = quiet_rd1_json["next_since"]
        .as_str()
        .ok_or("missing next_since on deferred read")?
        .to_string();
    assert!(
        quiet_rd1_json.to_string().contains("quiet-ep1-only-message")
            && quiet_rd1_stderr.contains(&format!("--since {quiet_next_since}"))
            && quiet_rd1_stderr.contains("until no `next_since` is returned"),
        "first read on quiet-tip channel must decrypt ep1 and guide --since {quiet_next_since}: {quiet_rd1_json}\nstderr: {quiet_rd1_stderr}"
    );
    let quiet_rd2 = run_bba(
        &bob.dir,
        &server_url,
        &bob.ks_path,
        &bob.pass_file,
        &["--json", "channel", "read", &chn_quiet_s, "--since", &quiet_next_since],
    )
    .await?;
    assert!(quiet_rd2.status.success(), "quiet read 2: {}", String::from_utf8_lossy(&quiet_rd2.stderr));
    let quiet_rd2_json: Value = serde_json::from_slice(&quiet_rd2.stdout)?;
    assert_eq!(
        quiet_rd2_json["mls_epoch"].as_u64(),
        Some(2),
        "empty --since page on quiet-tip channel must advance local epoch 1 -> 2: {quiet_rd2_json}"
    );
    assert!(quiet_rd2_json.get("epoch_advance_deferred").is_none());
    assert!(quiet_rd2_json.get("next_since").is_none());

    // 4c) Capped advance below tip (`chn_quiet`): Alice removes Carol (2 -> 3), posts one epoch-3
    //     message, then re-adds Carol (3 -> 4) with ZERO messages at epoch 4. Bob's read crosses
    //     2 -> 3 (capped at max_wire_epoch = 3 below tip 4), MUST still probe and report
    //     `epoch_advance_deferred: true` + `next_since`, and the following `--since` page advances
    //     3 -> 4 cleanly!
    let rm_carol = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &["--json", "channel", "remove-member", "--channel", &chn_quiet_s, "--agent", &carol.aid_str],
    )
    .await?;
    assert!(rm_carol.status.success(), "remove carol on chn_quiet: {}", String::from_utf8_lossy(&rm_carol.stderr));
    let ep3_send = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &["--json", "channel", "send", &chn_quiet_s, "--body", "quiet-ep3-capped-msg"],
    )
    .await?;
    assert!(ep3_send.status.success(), "send ep3 on chn_quiet: {}", String::from_utf8_lossy(&ep3_send.stderr));
    let readd_carol = run_bba(
        &alice.dir,
        &server_url,
        &alice.ks_path,
        &alice.pass_file,
        &["--json", "channel", "add-member", &chn_quiet_s, "--agent", &carol.aid_str],
    )
    .await?;
    assert!(readd_carol.status.success(), "re-add carol on chn_quiet: {}", String::from_utf8_lossy(&readd_carol.stderr));
    let cap_rd1 = run_bba(
        &bob.dir,
        &server_url,
        &bob.ks_path,
        &bob.pass_file,
        &["--json", "channel", "read", &chn_quiet_s, "--since", &quiet_next_since],
    )
    .await?;
    assert!(cap_rd1.status.success(), "capped read 1: {}", String::from_utf8_lossy(&cap_rd1.stderr));
    let cap_rd1_stderr = String::from_utf8_lossy(&cap_rd1.stderr);
    let cap_rd1_json: Value = serde_json::from_slice(&cap_rd1.stdout)?;
    assert_eq!(cap_rd1_json["mls_epoch"].as_u64(), Some(3));
    assert_eq!(
        cap_rd1_json["epoch_advance_deferred"].as_bool(),
        Some(true),
        "capped advance below tip (2 -> 3 while tip is 4) must still probe and set epoch_advance_deferred: {cap_rd1_json}"
    );
    let cap_next_since = cap_rd1_json["next_since"]
        .as_str()
        .ok_or("missing next_since on capped read")?
        .to_string();
    assert!(
        cap_rd1_json.to_string().contains("quiet-ep3-capped-msg")
            && cap_rd1_stderr.contains(&format!("--since {cap_next_since}")),
        "capped read must decrypt ep3 msg and guide --since {cap_next_since}: {cap_rd1_json}\nstderr: {cap_rd1_stderr}"
    );
    let cap_rd2 = run_bba(
        &bob.dir,
        &server_url,
        &bob.ks_path,
        &bob.pass_file,
        &["--json", "channel", "read", &chn_quiet_s, "--since", &cap_next_since],
    )
    .await?;
    assert!(cap_rd2.status.success(), "capped read 2: {}", String::from_utf8_lossy(&cap_rd2.stderr));
    let cap_rd2_json: Value = serde_json::from_slice(&cap_rd2.stdout)?;
    assert_eq!(
        cap_rd2_json["mls_epoch"].as_u64(),
        Some(4),
        "empty --since page after capped advance must advance local epoch 3 -> 4: {cap_rd2_json}"
    );
    assert!(cap_rd2_json.get("epoch_advance_deferred").is_none());
    assert!(cap_rd2_json.get("next_since").is_none());

    // 5) Belt-and-suspenders client guard: even if a server returns `409 CONFLICT` with a
    //    `client_upgrade_required=` hint on `GET /mls/commits`, `bba channel join` MUST fail
    //    closed with ZERO External Commit requests!
    {
        let (dtx, drx) = oneshot::channel();
        cmd_tx
            .send(ServerCmd::Mutate {
                f: Box::new(move |st| {
                    if let Some(ch) = st.channels.get_mut(&chn_upgrade) {
                        ch.force_commits_upgrade_conflict = true;
                    }
                }),
                done: dtx,
            })
            .await?;
        drx.await?;
    }
    let upg_join = run_bba(&bob.dir, &server_url, &bob.ks_path, &bob.pass_file, &["--json", "channel", "join", &chn_upg_s]).await?;
    assert_eq!(
        upg_join.status.code(),
        Some(1),
        "channel join hitting 409 CONFLICT with client_upgrade_required= hint must fail closed (exit 1): {}",
        String::from_utf8_lossy(&upg_join.stderr)
    );
    let upg_stderr = String::from_utf8_lossy(&upg_join.stderr);
    assert!(
        upg_stderr.contains("CONFLICT") && upg_stderr.contains("client_upgrade_required=mlspub1"),
        "expected upgrade hint on stderr: {upg_stderr}"
    );
    {
        let (itx, irx) = oneshot::channel();
        cmd_tx
            .send(ServerCmd::Inspect {
                f: Box::new(move |st| {
                    json!({"external_commit_hits": st.channels[&chn_upgrade].external_commit_hits})
                }),
                reply: itx,
            })
            .await?;
        let stats = irx.await?;
        assert_eq!(
            stats["external_commit_hits"].as_u64(),
            Some(0),
            "client_upgrade_required= hint must NEVER trigger External Commit resync"
        );
    }

    let _ = stop_tx.send(());
    tasks.abort_all();
    let _ = fs::remove_dir_all(&tmp);
    Ok(())
}
