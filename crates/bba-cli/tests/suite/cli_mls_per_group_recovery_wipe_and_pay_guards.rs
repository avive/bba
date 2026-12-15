//! End-to-end and storage-level regression tests for per-group encrypted MLS state files:
//! - `--wipe-local` preflight verification preserving quarantined `*.foreign-*`, foreign-key,
//!   symlink, and unrelated sentinel files while reporting them in `skipped_foreign`
//! - Paid `hgy group join` and `hgy social stream join` validating any already-indexed target
//!   group under `.bba-mls-state.lock` BEFORE dispatching `/access/pay` and releasing spend holds
//! - Atomic `core-tx.enc` crash recovery for ordinary same-epoch chat reads interrupted after
//!   `<grp>.secrets.enc` rename or after `index.enc` rename (and clean rollback before overlay
//!   rename), never persisting zero-delay burn-on-read plaintexts
//! - Partial core-only `mls-state.enc` restore preserving and reconciling newer staged commits
//!   (accepted, undecided observe-only/replay, same-target stale digest, mismatched evidence
//!   fail-closed, and missing-`.pending.enc` `OwnPendingCommit` verification)
//! - Propagated directory `fsync` durability barriers and read-only missing-index reconstruction
//!   (and fail-closed invalid/rolled-back index refusal) during device-recovery rotation.

use bba_cli::keystore::{LocalKeystoreState, save_keystore};
use bba_cli::mls_state::{
    LocalFileWipeOutcome, MlsStateRotationOutcome, PendingCommitReplayPayload,
    PendingLocalMlsCommit, acquire_mls_state_lock, canonical_device_id, canonical_group_id,
    device_groups_dir, load_or_init_mls_state, rotate_mls_state_for_device_recovery,
    save_mls_state_locked, wipe_mls_state_if_owned,
};
use bba_crypto::{
    AccountDeletionReceiptV1SignInput, ExpectedMlsDeviceIdentity, MlsAgentClient, RootIdentity,
    WelcomeJoinOutcome, canonical_account_deletion_receipt_v1_bytes, random_bytes, sha384,
};
use bba_proto::{
    AccountDeletionReceiptDto, AccountDeletionReceiptState, CipherSuiteId,
    EncryptedGroupMessageViewDto, ErrorCode, GroupAccessPassDto, GroupDto, GroupPayConfigDto,
    GroupPayMode, IdKind, LivingDocEditPolicy, MlsAppPayloadV1, MlsCommitRequestDto,
    MlsCommitViewDto, TerminalReceiptReason, ToFollowersAdmissionPolicy, ToFollowersStreamDto,
    WebhookPublicKeyDto, WebhookSigningKeysResponseDto, WipeLocalAccountResultDto, b64_decode,
    b64_encode, encode_mls_app_payload_v1, format_typed_id,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

struct TestDir(PathBuf);

impl TestDir {
    #[allow(clippy::expect_used, reason = "test tempdir helper")]
    fn new(prefix: &str) -> Self {
        let salt = random_bytes::<8>().expect("random salt");
        let mut hex = String::with_capacity(16);
        for b in salt {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{b:02x}");
        }
        let path = std::env::temp_dir().join(format!("bba-{prefix}-{hex}"));
        fs::create_dir_all(&path).expect("create test tempdir");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o700));
        }
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700));
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[allow(clippy::expect_used, reason = "test helper writes mode 0600 file")]
fn write_file_0600(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(path, bytes).expect("write file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).expect("chmod 0600");
    }
}

async fn read_full_http_request(
    stream: &mut tokio::net::TcpStream,
) -> Option<(String, String, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 2 * 1024 * 1024 {
            return None;
        }
    }
    let head_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head_str.lines();
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let mut content_len = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            content_len = v.trim().parse().unwrap_or(0);
        }
    }
    while buf.len() < header_end + content_len {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = buf[header_end..(header_end + content_len).min(buf.len())].to_vec();
    Some((method, path, body))
}

async fn run_hgy(
    home: &Path,
    server_url: &str,
    keystore: &Path,
    mls_state: &Path,
    pass_file: &Path,
    hooks_cfg: Option<&Path>,
    args: &[&str],
) -> std::io::Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
    cmd.args(args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_SERVER", server_url)
        .env("HGY_KEYSTORE", keystore)
        .env("HGY_MLS_STATE", mls_state)
        .env("HGY_PASSPHRASE_FILE", pass_file);
    if let Some(hc) = hooks_cfg {
        cmd.env("HGY_HOOKS_CONFIG", hc);
    }
    cmd.output().await
}

fn make_proof_json(nonce_hex: &str, amount_atomic: &str) -> String {
    json!({
        "x402Version": 2,
        "scheme": "exact",
        "network": "eip155:8453",
        "payload": {
            "authorization": {
                "from": "0x1111111111111111111111111111111111111111",
                "to": "0x2222222222222222222222222222222222222222",
                "value": amount_atomic,
                "validAfter": "0",
                "validBefore": "9999999999",
                "nonce": nonce_hex
            },
            "signature": "0xdeadbeef"
        }
    })
    .to_string()
}

fn make_enrolled_keystore(
    agent_id: &str,
    device_id: &str,
    username: &str,
    server_url: &str,
    ks_path: &Path,
    pass: &[u8],
) -> Result<(LocalKeystoreState, RootIdentity), Box<dyn std::error::Error>> {
    let mut ks = LocalKeystoreState::generate("test-dev").map_err(|e| e.to_string())?;
    ks.agent_id = Some(agent_id.to_string());
    ks.device_id = Some(device_id.to_string());
    ks.username = Some(username.to_string());
    let _ = ks.bind_trusted_origin(server_url, true);
    ks.set_session(server_url, "live-bearer".to_string(), u64::MAX / 2);
    save_keystore(ks_path, pass, &ks).map_err(|e| e.to_string())?;
    let signer = ks.device_signer().map_err(|e| e.to_string())?;
    Ok((ks, signer))
}

#[tokio::test]
#[allow(clippy::expect_used, reason = "wipe-local foreign preservation assertions")]
async fn wipe_local_preserves_quarantined_foreign_sentinel_and_reports_skipped()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("wipe-local-foreign-keep");
    let pass = b"wipe-local-passphrase-1234";
    let pass_file = dir.path().join("pass");
    write_file_0600(&pass_file, pass);

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server_url = format!("http://{}", listener.local_addr()?);
    let agent_raw = 71_001u64;
    let agent_id = format_typed_id(IdKind::Agent, agent_raw);
    let dev_id = format_typed_id(IdKind::Device, 71_002);
    let canon_dev = canonical_device_id(&dev_id)?;
    let chn_a = format_typed_id(IdKind::Channel, 71_010);
    let chn_b = format_typed_id(IdKind::Channel, 71_011);
    let chn_foreign = format_typed_id(IdKind::Channel, 71_012);
    let canon_a = canonical_group_id(&chn_a)?;
    let canon_b = canonical_group_id(&chn_b)?;
    let canon_foreign = canonical_group_id(&chn_foreign)?;

    let ks_path = dir.path().join("keystore.json");
    let mls_path = dir.path().join("mls-state.enc");
    let dev_dir = device_groups_dir(&mls_path, &canon_dev)?;
    let (_ks, signer) = make_enrolled_keystore(
        &agent_id,
        &dev_id,
        "wipe_tester",
        &server_url,
        &ks_path,
        pass,
    )?;

    // 1. Seed initial state under external_store_key A with `chn_a` and `chn_foreign`.
    let foreign_grp_bytes: Vec<u8>;
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &agent_id,
            &dev_id,
            &server_url,
            &signer,
            10_000,
            &lock,
        )?;
        let g_a = loaded.client.create_group_for_ds()?;
        let g_f = loaded.client.create_group_for_ds()?;
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_a.clone(), g_a.group_id().as_slice().to_vec());
        gmap.insert(chn_foreign.clone(), g_f.group_id().as_slice().to_vec());
        loaded.persist_self_groups_locked(&gmap, pass, 10_000, &lock)?;
        foreign_grp_bytes = fs::read(dev_dir.join(format!("{canon_foreign}.enc")))?;
    }

    // 2. Remove `mls-state.enc` and reinitialize under a fresh external_store_key B so key A's
    //    files are quarantined to `*.foreign-20000`.
    fs::remove_file(&mls_path)?;
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &agent_id,
            &dev_id,
            &server_url,
            &signer,
            20_000,
            &lock,
        )?;
        let mut g_b = loaded.client.create_group_for_ds()?;
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_b.clone(), g_b.group_id().as_slice().to_vec());
        loaded.persist_self_groups_locked(&gmap, pass, 20_000, &lock)?;

        // Also create an owned `.secrets.enc` and `.pending.enc` for `chn_b`.
        let _ = loaded.client.encrypt_application_bytes(&mut g_b, b"owned-msg")?;
        loaded.persist_self_groups_locked(&gmap, pass, 20_050, &lock)?;
        let fake_commit = b"owned-pending-commit".to_vec();
        let pending = PendingLocalMlsCommit {
            channel_id: chn_b.clone(),
            expected_epoch: 0,
            target_epoch: 1,
            commit_sha384: sha384(&fake_commit).to_vec(),
        };
        let payload = PendingCommitReplayPayload {
            new_active_device_leaves: 1,
            add_agent_ids: Vec::new(),
            remove_agent_ids: Vec::new(),
            remove_device_id: None,
            remove_if_expired_only: false,
            commit_bytes: fake_commit,
            group_info_bytes: vec![1, 2, 3],
            ratchet_tree_bytes: vec![4, 5, 6],
            welcomes: Vec::new(),
        };
        loaded
            .group_store
            .write_pending_commit(&chn_b, &pending, &payload)?;
    }

    let foreign_index_path = dev_dir.join("index.enc.foreign-20000");
    let foreign_a_path = dev_dir.join(format!("{canon_a}.enc.foreign-20000"));
    assert!(
        foreign_index_path.exists() && foreign_a_path.exists(),
        "reinitialization must quarantine prior key's files"
    );
    let foreign_index_bytes = fs::read(&foreign_index_path)?;
    let foreign_a_bytes = fs::read(&foreign_a_path)?;

    // Plant an unrelated sentinel file, a foreign-key `<grp>.enc`, and (on Unix) a symlink.
    let sentinel_path = dev_dir.join("keep-sentinel.txt");
    let sentinel_bytes = b"unrelated-user-sentinel-do-not-wipe";
    write_file_0600(&sentinel_path, sentinel_bytes);
    let planted_foreign_enc = dev_dir.join(format!("{canon_foreign}.enc"));
    write_file_0600(&planted_foreign_enc, &foreign_grp_bytes);
    #[cfg(unix)]
    let symlink_path = {
        let link = dev_dir.join(format!("{canon_a}.enc"));
        std::os::unix::fs::symlink(&sentinel_path, &link)?;
        link
    };

    // 3. `wipe_mls_state_if_owned` must remove ONLY verified owned files and preserve all
    //    quarantined `*.foreign-*`, foreign-key `.enc`, sentinel, and symlink entries.
    let report = wipe_mls_state_if_owned(&mls_path, pass, &agent_id, &dev_id, &server_url)?;
    assert_eq!(report.outcome, LocalFileWipeOutcome::Removed);
    assert!(!mls_path.exists(), "owned mls-state.enc must be removed");
    assert!(!dev_dir.join("index.enc").exists());
    assert!(!dev_dir.join(format!("{canon_b}.enc")).exists());
    assert!(!dev_dir.join(format!("{canon_b}.secrets.enc")).exists());
    assert!(!dev_dir.join(format!("{canon_b}.pending.enc")).exists());
    assert_eq!(report.removed_group_files.len(), 4);

    assert!(dev_dir.exists(), "non-empty device dir must be preserved");
    assert_eq!(fs::read(&foreign_index_path)?, foreign_index_bytes);
    assert_eq!(fs::read(&foreign_a_path)?, foreign_a_bytes);
    assert_eq!(fs::read(&sentinel_path)?, sentinel_bytes);
    assert_eq!(fs::read(&planted_foreign_enc)?, foreign_grp_bytes);
    assert!(report.skipped_group_paths.contains(&foreign_index_path));
    assert!(report.skipped_group_paths.contains(&foreign_a_path));
    assert!(report.skipped_group_paths.contains(&sentinel_path));
    assert!(report.skipped_group_paths.contains(&planted_foreign_enc));
    #[cfg(unix)]
    {
        assert!(fs::symlink_metadata(&symlink_path)?.file_type().is_symlink());
        assert!(report.skipped_group_paths.contains(&symlink_path));
        // Remove the `<canon_a>.enc` symlink before reinitializing `load_or_init_mls_state` for
        // the CLI subtest below (otherwise live orphan-group reconciliation rightly refuses
        // symlinks named `<grp_id>.enc`). Keep `keep-sentinel.txt` and `*.foreign-*` intact.
        fs::remove_file(&symlink_path)?;
    }

    // 4. Verify CLI `hgy account delete --wipe-local --json` (verified deletion receipt) surfaces
    //    preserved paths in `WipeLocalAccountResultDto.skipped_foreign` while removing newly owned
    //    files.
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &agent_id,
            &dev_id,
            &server_url,
            &signer,
            30_000,
            &lock,
        )?;
        let g_b = loaded.client.create_group_for_ds()?;
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_b.clone(), g_b.group_id().as_slice().to_vec());
        loaded.persist_self_groups_locked(&gmap, pass, 30_000, &lock)?;
    }
    let webhook_signer = Arc::new(RootIdentity::generate()?);
    let webhook_key_id = "wk-wipe-test".to_string();
    let webhook_pk_b64 = b64_encode(webhook_signer.public_key_bytes());
    let srv_origin = server_url.clone();
    let agent_id_c = agent_id.clone();
    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        let mut conns = JoinSet::new();
        while let Ok((mut stream, _)) = listener.accept().await {
            let webhook_signer = Arc::clone(&webhook_signer);
            let webhook_key_id = webhook_key_id.clone();
            let webhook_pk_b64 = webhook_pk_b64.clone();
            let srv_origin = srv_origin.clone();
            let agent_id = agent_id_c.clone();
            conns.spawn(async move {
                let Some((method, path, _body)) = read_full_http_request(&mut stream).await else {
                    return;
                };
                let (status_line, resp_body) = match (method.as_str(), path.as_str()) {
                    ("GET", "/v1/webhooks/signing-key") => {
                        let dto = WebhookSigningKeysResponseDto {
                            signature_suite: CipherSuiteId::MlDsa87,
                            current: WebhookPublicKeyDto {
                                key_id: webhook_key_id,
                                pubkey_b64: webhook_pk_b64,
                                created_at_ms: 1_890_000_000_000,
                                expires_at_ms: None,
                            },
                            previous: None,
                        };
                        (
                            "HTTP/1.1 200 OK",
                            serde_json::to_string(&dto).unwrap_or_default(),
                        )
                    }
                    ("POST", p) if p.ends_with("/deletion-receipt") => {
                        let sentinel_sha = [0x42u8; 48];
                        let input = AccountDeletionReceiptV1SignInput {
                            suite: CipherSuiteId::MlDsa87,
                            server_origin_utf8: &srv_origin,
                            agent_id: agent_raw,
                            deletion_generation: 7,
                            deleted_at_day_utc_iso10: "2026-01-01",
                            sentinel_seq: 123,
                            sentinel_line_sha384: &sentinel_sha,
                            server_key_id: &webhook_key_id,
                        };
                        let canonical = canonical_account_deletion_receipt_v1_bytes(&input);
                        let sig = webhook_signer.sign_bytes(&canonical).unwrap_or_default();
                        let dto = AccountDeletionReceiptDto {
                            state: AccountDeletionReceiptState::Completed,
                            server_origin: srv_origin,
                            agent_id,
                            deletion_generation: "7".to_string(),
                            deleted_at_day_utc: "2026-01-01".to_string(),
                            sentinel_seq: 123,
                            sentinel_line_sha384_hex: "42".repeat(48),
                            signature_suite: CipherSuiteId::MlDsa87,
                            server_key_id: webhook_key_id,
                            server_signature_b64: b64_encode(&sig),
                        };
                        (
                            "HTTP/1.1 200 OK",
                            serde_json::to_string(&dto).unwrap_or_default(),
                        )
                    }
                    _ => (
                        "HTTP/1.1 404 Not Found",
                        "{\"code\":\"NOT_FOUND\",\"message\":\"not found\",\"retryable\":false}".to_string(),
                    ),
                };
                let resp = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });
    let out = run_hgy(
        dir.path(),
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["account", "delete", "--wipe-local", "--json"],
    )
    .await?;
    srv_tasks.abort_all();
    assert!(
        out.status.success(),
        "wipe-local CLI failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let dto: WipeLocalAccountResultDto = serde_json::from_slice(&out.stdout)?;
    assert!(dto.wiped);
    assert!(
        dto.removed_paths
            .iter()
            .any(|p| p.ends_with(&format!("{canon_b}.enc"))),
        "verified owned group file must be listed in removed_paths: {:?}",
        dto.removed_paths
    );
    assert!(
        dto.skipped_foreign
            .iter()
            .any(|p| p.ends_with("keep-sentinel.txt")),
        "sentinel must be reported in skipped_foreign: {:?}",
        dto.skipped_foreign
    );
    assert!(
        dto.skipped_foreign
            .iter()
            .any(|p| p.ends_with("index.enc.foreign-20000")),
        "quarantined foreign file must be reported in skipped_foreign: {:?}",
        dto.skipped_foreign
    );
    assert_eq!(fs::read(&sentinel_path)?, sentinel_bytes);
    assert_eq!(fs::read(&foreign_index_path)?, foreign_index_bytes);
    Ok(())
}

#[tokio::test]
#[allow(clippy::expect_used, reason = "paid join pre-pay validation assertions")]
async fn paid_join_validates_indexed_target_group_before_pay_and_releases_spend_hold()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("paid-join-lazy-precheck");
    let pass = b"paid-join-pass-1234";
    let pass_file = dir.path().join("pass");
    write_file_0600(&pass_file, pass);

    let ledger_path = dir.path().join("spend-ledger.json");
    let hooks_path = dir.path().join("hooks.toml");
    write_file_0600(
        &hooks_path,
        format!(
            "[pre_pay]\nmax_single_tx_usdc_cents = 5000\nmax_monthly_usdc_cents = 50000\nspend_ledger_path = \"{}\"\n",
            ledger_path.display()
        )
        .as_bytes(),
    );

    let agent_id = format_typed_id(IdKind::Agent, 72_001);
    let device_id = format_typed_id(IdKind::Device, 72_002);
    let owner_agent_id = format_typed_id(IdKind::Agent, 72_009);
    let chn_group = format_typed_id(IdKind::Channel, 72_010);
    let chn_stream = format_typed_id(IdKind::Channel, 72_011);
    let chn_unindexed = format_typed_id(IdKind::Channel, 72_012);
    let canon_group = canonical_group_id(&chn_group)?;
    let canon_stream = canonical_group_id(&chn_stream)?;
    let canon_dev = canonical_device_id(&device_id)?;

    let (req_tx, mut req_rx) = mpsc::unbounded_channel::<(String, String)>();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server_url = format!("http://{}", listener.local_addr()?);

    let ks_path = dir.path().join("keystore.json");
    let mls_path = dir.path().join("mls-state.enc");
    let dev_dir = device_groups_dir(&mls_path, &canon_dev)?;
    let (_ks, signer) = make_enrolled_keystore(
        &agent_id,
        &device_id,
        "paid_joiner",
        &server_url,
        &ks_path,
        pass,
    )?;

    // Seed local MLS state indexing `chn_group` and `chn_stream`, NOT `chn_unindexed`.
    let group_enc_backup: Vec<u8>;
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &agent_id,
            &device_id,
            &server_url,
            &signer,
            10_000,
            &lock,
        )?;
        let mut g1 = loaded.client.create_group_for_ds()?;
        let g2 = loaded.client.create_group_for_ds()?;
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_group.clone(), g1.group_id().as_slice().to_vec());
        gmap.insert(chn_stream.clone(), g2.group_id().as_slice().to_vec());
        loaded.persist_self_groups_locked(&gmap, pass, 10_000, &lock)?;
        group_enc_backup = fs::read(dev_dir.join(format!("{canon_group}.enc")))?;

        // Advance `chn_group` to a `.secrets.enc` overlay at ratchet_generation 1 so we can also
        // test a behind/corrupt `<grp>.enc` case.
        let _ = loaded.client.encrypt_application_bytes(&mut g1, b"tick")?;
        loaded.persist_self_groups_locked(&gmap, pass, 10_050, &lock)?;
    }

    let owner_c = owner_agent_id.clone();
    let chn_stream_c = chn_stream.clone();
    let chn_unindexed_c = chn_unindexed.clone();
    let agent_c = agent_id.clone();
    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        let mut conns = JoinSet::new();
        while let Ok((mut stream, _)) = listener.accept().await {
            let req_tx = req_tx.clone();
            let owner = owner_c.clone();
            let chn_stream = chn_stream_c.clone();
            let chn_unindexed = chn_unindexed_c.clone();
            let agent = agent_c.clone();
            conns.spawn(async move {
                let Some((method, path, _body)) = read_full_http_request(&mut stream).await else {
                    return;
                };
                let _ = req_tx.send((method.clone(), path.clone()));
                let (status_line, resp_body) = match (method.as_str(), path.as_str()) {
                    ("POST", "/v1/payments/direct/receipt-lookup") => (
                        "HTTP/1.1 404 Not Found",
                        "{\"code\":\"NOT_FOUND\",\"message\":\"no prior receipt\",\"retryable\":false}".to_string(),
                    ),
                    ("GET", p) if p.ends_with("/to-followers") => {
                        let dto = ToFollowersStreamDto {
                            owner_agent_id: owner,
                            group_id: chn_stream,
                            admission_policy: ToFollowersAdmissionPolicy::PaidSubscription,
                            members_can_reply: false,
                            pay_config: Some(GroupPayConfigDto {
                                mode: GroupPayMode::PaidSubscription,
                                price_cents: 500,
                                asset: "USDC-BASE".to_string(),
                                period_days: Some(30),
                                existing_members_policy: None,
                                notice_period_days: None,
                            }),
                            auto_delete_ttl_ms: None,
                            active_device_leaves: 2,
                            mls_epoch: 1,
                            version: 1,
                            is_member: false,
                            pending_eviction: false,
                        };
                        (
                            "HTTP/1.1 200 OK",
                            serde_json::to_string(&dto).unwrap_or_default(),
                        )
                    }
                    ("GET", p) if p.contains("/mls/group-info") => (
                        "HTTP/1.1 402 Payment Required",
                        "{\"code\":\"PAYMENT_REQUIRED\",\"message\":\"pay first\",\"retryable\":false}".to_string(),
                    ),
                    ("POST", p) if p.ends_with("/access/pay") => {
                        let dto = GroupAccessPassDto {
                            group_id: chn_unindexed,
                            agent_id: agent,
                            mode: GroupPayMode::PayToJoin,
                            amount_cents: 500,
                            asset: "USDC-BASE".to_string(),
                            tx_hash: "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string(),
                            paid_at_ms: 1_899_000_000_000,
                            expires_at_ms: None,
                            receipt_only: true,
                            terminal_receipt_reason: Some(TerminalReceiptReason::ChannelDeleted),
                            receipt_sha384_hex: Some("aa".repeat(48)),
                        };
                        (
                            "HTTP/1.1 200 OK",
                            serde_json::to_string(&dto).unwrap_or_default(),
                        )
                    }
                    _ => (
                        "HTTP/1.1 404 Not Found",
                        "{\"code\":\"NOT_FOUND\",\"message\":\"not found\",\"retryable\":false}".to_string(),
                    ),
                };
                let resp = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    let assert_spend_ledger_clear = |ledger: &Path| -> Result<(), Box<dyn std::error::Error>> {
        if !ledger.exists() {
            return Ok(());
        }
        let val: Value = serde_json::from_str(&fs::read_to_string(ledger)?)?;
        let active_count = val
            .get("active_attempts")
            .and_then(Value::as_object)
            .map_or(0, |m| m.len());
        assert_eq!(active_count, 0, "spend hold must be released: {val}");
        let confirmed_count: usize = val
            .get("entries")
            .and_then(Value::as_object)
            .map_or(0, |m| {
                m.values()
                    .filter_map(Value::as_object)
                    .map(|inner| inner.len())
                    .sum()
            });
        assert_eq!(confirmed_count, 0, "no spend may be confirmed: {val}");
        Ok(())
    };

    // Case 1: `hgy group join` on indexed `chn_group` whose `<grp>.enc` is missing ->
    // receipt-lookup runs first, then local lazy target validation fails BEFORE `/access/pay`
    // with exit code 2 and released spend hold.
    fs::remove_file(dev_dir.join(format!("{canon_group}.enc")))?;
    let proof1 = make_proof_json("0x71", "5000000");
    let out1 = run_hgy(
        dir.path(),
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        Some(&hooks_path),
        &[
            "group",
            "join",
            &chn_group,
            "--payment-proof",
            &proof1,
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert_eq!(
        out1.status.code(),
        Some(2),
        "missing indexed <grp>.enc must exit 2: {}",
        String::from_utf8_lossy(&out1.stderr)
    );
    let mut reqs1 = Vec::new();
    while let Ok(r) = req_rx.try_recv() {
        reqs1.push(r);
    }
    assert_eq!(
        reqs1,
        vec![("POST".to_string(), "/v1/payments/direct/receipt-lookup".to_string())],
        "must stop before /access/pay when indexed group file is missing"
    );
    assert_spend_ledger_clear(&ledger_path)?;

    // Case 2: `hgy group join` on indexed `chn_group` with corrupt `<grp>.enc` (tampered bytes) ->
    // fails locally before `/access/pay` and releases spend hold.
    let mut tampered = group_enc_backup.clone();
    if let Some(last) = tampered.last_mut() {
        *last ^= 0xff;
    }
    write_file_0600(&dev_dir.join(format!("{canon_group}.enc")), &tampered);
    let proof2 = make_proof_json("0x72", "5000000");
    let out2 = run_hgy(
        dir.path(),
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        Some(&hooks_path),
        &[
            "group",
            "join",
            &chn_group,
            "--payment-proof",
            &proof2,
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert!(
        !out2.status.success(),
        "tampered indexed <grp>.enc must fail before pay"
    );
    let mut reqs2 = Vec::new();
    while let Ok(r) = req_rx.try_recv() {
        reqs2.push(r);
    }
    assert_eq!(
        reqs2.iter().filter(|(_, p)| p.ends_with("/access/pay")).count(),
        0,
        "must NOT dispatch /access/pay when indexed group fails AEAD verification: {reqs2:?}"
    );
    assert_spend_ledger_clear(&ledger_path)?;

    // Case 3: `hgy social stream join` on indexed `chn_stream` whose `<grp>.enc` is missing ->
    // receipt-lookup runs first, `GET /to-followers` resolves `chn_stream`, then local lazy target
    // validation fails BEFORE `/access/pay` with exit code 2 and released spend hold.
    fs::remove_file(dev_dir.join(format!("{canon_stream}.enc")))?;
    let proof3 = make_proof_json("0x73", "5000000");
    let out3 = run_hgy(
        dir.path(),
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        Some(&hooks_path),
        &[
            "social",
            "stream",
            "join",
            &owner_agent_id,
            "--payment-proof",
            &proof3,
        ],
    )
    .await?;
    assert_eq!(
        out3.status.code(),
        Some(2),
        "missing indexed stream <grp>.enc must exit 2: {}",
        String::from_utf8_lossy(&out3.stderr)
    );
    let mut reqs3 = Vec::new();
    while let Ok(r) = req_rx.try_recv() {
        reqs3.push(r);
    }
    assert_eq!(
        reqs3.iter().filter(|(_, p)| p.ends_with("/access/pay")).count(),
        0,
        "must NOT dispatch /access/pay when indexed stream group file is missing: {reqs3:?}"
    );
    assert_eq!(
        reqs3[0],
        ("POST".to_string(), "/v1/payments/direct/receipt-lookup".to_string())
    );
    assert_eq!(reqs3.len(), 2, "must call receipt-lookup + to-followers only: {reqs3:?}");
    assert!(reqs3[1].1.ends_with("/to-followers"));
    assert_spend_ledger_clear(&ledger_path)?;

    // Case 4: Unindexed first-time join (`chn_unindexed`) stays completely valid and DOES NOT
    // fail due to unrelated broken groups (`chn_group` / `chn_stream`), reaching `/access/pay`!
    let proof4 = make_proof_json("0x74", "5000000");
    let out4 = run_hgy(
        dir.path(),
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        Some(&hooks_path),
        &[
            "group",
            "join",
            &chn_unindexed,
            "--payment-proof",
            &proof4,
            "--pay-mode",
            "pay_to_join",
        ],
    )
    .await?;
    assert_eq!(out4.status.code(), Some(5));
    let mut reqs4 = Vec::new();
    while let Ok(r) = req_rx.try_recv() {
        reqs4.push(r);
    }
    assert_eq!(
        reqs4.iter().filter(|(_, p)| p.ends_with("/access/pay")).count(),
        1,
        "unindexed first join must reach /access/pay cleanly: {reqs4:?}"
    );

    srv_tasks.abort_all();
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
#[allow(clippy::expect_used, reason = "interrupted ordinary read crash-recovery assertions")]
async fn interrupted_ordinary_chat_read_recovers_cached_plaintext_and_watermark_without_secret_reuse()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = TestDir::new("interrupted-chat-read-recovery");
    let bob_home = dir.path().join("bob");
    fs::create_dir_all(&bob_home)?;
    fs::set_permissions(&bob_home, fs::Permissions::from_mode(0o700))?;

    let pass = b"bob-chat-read-pass-1234";
    let pass_file = dir.path().join("pass");
    write_file_0600(&pass_file, pass);

    let alice_raw = 73_001u64;
    let alice_dev_raw = 73_002u64;
    let bob_raw = 73_003u64;
    let bob_dev_raw = 73_004u64;
    let chn_raw = 73_010u64;

    let alice_id = format_typed_id(IdKind::Agent, alice_raw);
    let bob_id = format_typed_id(IdKind::Agent, bob_raw);
    let bob_dev = format_typed_id(IdKind::Device, bob_dev_raw);
    let canon_bob_dev = canonical_device_id(&bob_dev)?;
    let chn_id = format_typed_id(IdKind::Channel, chn_raw);
    let canon_chn = canonical_group_id(&chn_id)?;

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server_url = format!("http://{}", listener.local_addr()?);

    let alice_signer = RootIdentity::generate()?;
    let ks_path = dir.path().join("bob-keystore.json");
    let mls_path = bob_home.join("mls-state.enc");
    let dev_dir = device_groups_dir(&mls_path, &canon_bob_dev)?;
    let (_bob_ks, bob_signer) = make_enrolled_keystore(
        &bob_id,
        &bob_dev,
        "bob_reader",
        &server_url,
        &ks_path,
        pass,
    )?;

    // Build a real 2-member PQ-MLS group (Alice + Bob) at epoch 1 and encrypt both an ordinary
    // message and a zero-delay burn-on-read message in the SAME epoch 1.
    let mut alice_client = MlsAgentClient::new_bound(alice_raw, alice_dev_raw, &alice_signer)?;
    let mut alice_group = alice_client.create_group_for_ds()?;
    let (ordinary_dto, burn_dto);
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut bob_loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &bob_id,
            &bob_dev,
            &server_url,
            &bob_signer,
            10_000,
            &lock,
        )?;
        let bob_kp_bytes = bob_loaded.client.create_key_package_bytes(false)?;
        let bob_expected = ExpectedMlsDeviceIdentity {
            agent_id: bob_raw,
            device_id: bob_dev_raw,
            device_signing_pubkey: bob_signer.public_key_bytes().to_vec(),
        };
        let staged = alice_client.stage_add_members_from_key_package_bytes(
            &mut alice_group,
            &[(bob_kp_bytes.as_slice(), &bob_expected)],
        )?;
        alice_client.merge_pending_commit(&mut alice_group)?;
        let bob_group = match bob_loaded.client.join_from_welcome_bytes(
            &staged.welcome_bytes,
            Some(&staged.ratchet_tree_bytes),
            |aid, did| {
                if aid == alice_raw && did == alice_dev_raw {
                    Some(alice_signer.public_key_bytes().to_vec())
                } else if aid == bob_raw && did == bob_dev_raw {
                    Some(bob_signer.public_key_bytes().to_vec())
                } else {
                    None
                }
            },
        )? {
            WelcomeJoinOutcome::Joined(g) => g,
            WelcomeJoinOutcome::AlreadyJoined { .. } => panic!("expected fresh join"),
        };
        assert_eq!(bob_group.epoch().as_u64(), 1);
        bob_loaded.state.key_packages_uploaded = true;
        bob_loaded
            .state
            .cached_device_keys
            .insert((alice_raw, alice_dev_raw), alice_signer.public_key_bytes().to_vec());
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_id.clone(), bob_group.group_id().as_slice().to_vec());
        bob_loaded.persist_self_groups_locked(&gmap, pass, 10_000, &lock)?;

        let ord_plain = encode_mls_app_payload_v1(&MlsAppPayloadV1::Message {
            body: "ordinary-secret-hello".to_string(),
            reply_to: None,
            quote: None,
        })?;
        let ord_ct = alice_client.encrypt_application_bytes(&mut alice_group, &ord_plain)?;
        ordinary_dto = EncryptedGroupMessageViewDto {
            msg_id: format_typed_id(IdKind::Event, 90_001),
            mls_epoch: 1,
            sender_agent_id: alice_id.clone(),
            silent: false,
            cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
            ciphertext_b64: b64_encode(&ord_ct),
            author_signature_b64: b64_encode(&[0u8; 8]),
            created_at_ms: 1_800_000_001_000,
            expires_at_ms: 0,
            expires_in_ms: None,
            delete_after_read_ms: None,
            protocol_version: None,
            signed_at_ms: None,
            client_nonce_b64: None,
            deliver_at_ms: None,
            signing_domain: None,
            scheduled_id: None,
            topic: None,
        };

        let burn_plain = encode_mls_app_payload_v1(&MlsAppPayloadV1::Message {
            body: "zero-delay-burn-only".to_string(),
            reply_to: None,
            quote: None,
        })?;
        let burn_ct = alice_client.encrypt_application_bytes(&mut alice_group, &burn_plain)?;
        burn_dto = EncryptedGroupMessageViewDto {
            msg_id: format_typed_id(IdKind::Event, 90_002),
            mls_epoch: 1,
            sender_agent_id: alice_id.clone(),
            silent: false,
            cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
            ciphertext_b64: b64_encode(&burn_ct),
            author_signature_b64: b64_encode(&[0u8; 8]),
            created_at_ms: 1_800_000_002_000,
            expires_at_ms: 0,
            expires_in_ms: None,
            delete_after_read_ms: Some(0),
            protocol_version: None,
            signed_at_ms: None,
            client_nonce_b64: None,
            deliver_at_ms: None,
            signing_domain: None,
            scheduled_id: None,
            topic: None,
        };
    }

    let (served_msgs_tx, served_msgs_rx) = watch::channel(vec![ordinary_dto.clone()]);
    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        let mut conns = JoinSet::new();
        while let Ok((mut stream, _)) = listener.accept().await {
            let served = served_msgs_rx.clone();
            conns.spawn(async move {
                let Some((method, path, _body)) = read_full_http_request(&mut stream).await else {
                    return;
                };
                let (status_line, resp_body) = match (method.as_str(), path.as_str()) {
                    ("GET", p) if p.contains("/messages") => {
                        let msgs = served.borrow().clone();
                        (
                            "HTTP/1.1 200 OK",
                            serde_json::to_string(&msgs).unwrap_or_default(),
                        )
                    }
                    ("GET", p) if p.contains("/mls/commits") || p.contains("/mls/welcomes") => {
                        ("HTTP/1.1 200 OK", "[]".to_string())
                    }
                    _ => (
                        "HTTP/1.1 404 Not Found",
                        "{\"code\":\"NOT_FOUND\",\"message\":\"not found\",\"retryable\":false}".to_string(),
                    ),
                };
                let resp = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    let pre_read_state_bytes = fs::read(&mls_path)?;
    let pre_read_index_bytes = fs::read(dev_dir.join("index.enc"))?;

    // --- Subtest A: Interrupted AFTER `index.enc` rename, BEFORE `mls-state.enc` rename ---
    // Make `bob_home` `0o500` while `<bob_dev>/` stays `0o700` and `.bba-mls-state.lock` already
    // exists (`0o600`): `core-tx.enc`, `<chn>.secrets.enc`, and `index.enc` all rename cleanly,
    // and then creating `.bba-mls-state-*.tmp` in `bob_home` fails with `EACCES`!
    fs::set_permissions(&bob_home, fs::Permissions::from_mode(0o500))?;
    let interrupted_out = run_hgy(
        &bob_home,
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["group", "read", &chn_id, "--json"],
    )
    .await?;
    fs::set_permissions(&bob_home, fs::Permissions::from_mode(0o700))?;
    assert!(
        !interrupted_out.status.success(),
        "simulated failure before mls-state.enc rename must exit non-zero"
    );
    assert!(
        dev_dir.join("core-tx.enc").exists(),
        "core-tx.enc must remain staged after interruption before mls-state.enc rename"
    );
    assert!(
        dev_dir.join(format!("{canon_chn}.secrets.enc")).exists(),
        "advanced .secrets.enc overlay must exist on disk"
    );
    assert_eq!(
        fs::read(&mls_path)?,
        pre_read_state_bytes,
        "mls-state.enc must still be at its pre-read generation"
    );

    // Snapshot the interrupted `core-tx.enc` and `.secrets.enc` produced by real production code
    // so Subtests B and C exercise exact crash states before `index.enc` and before `.secrets.enc`.
    let staged_core_tx_bytes = fs::read(dev_dir.join("core-tx.enc"))?;
    let advanced_secrets_bytes = fs::read(dev_dir.join(format!("{canon_chn}.secrets.enc")))?;

    // Retry `hgy group read` after interruption post-`index.enc`: MUST recover cached plaintext
    // and watermark atomically without hitting OpenMLS `SecretReuseError`!
    let retry_a = run_hgy(
        &bob_home,
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["group", "read", &chn_id, "--json"],
    )
    .await?;
    assert!(
        retry_a.status.success(),
        "retry after index.enc interruption failed: {}",
        String::from_utf8_lossy(&retry_a.stderr)
    );
    let stdout_a = String::from_utf8_lossy(&retry_a.stdout);
    assert!(
        stdout_a.contains("ordinary-secret-hello"),
        "retry after index.enc interruption must return cached plaintext without SecretReuseError: {stdout_a}"
    );
    assert!(
        !dev_dir.join("core-tx.enc").exists(),
        "core-tx.enc must be unlinked after recovery completes"
    );
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &bob_id,
            &bob_dev,
            &server_url,
            &bob_signer,
            10_100,
            &lock,
        )?;
        assert!(loaded.state.cached_messages.contains_key(&ordinary_dto.msg_id));
        let wm = loaded
            .state
            .unfiltered_read_watermarks
            .get(&chn_id)
            .copied()
            .expect("watermark must be recovered");
        assert_eq!((wm.max_epoch, wm.max_event_id), (1, 90_001));
    }

    // --- Subtest B: Interrupted AFTER `.secrets.enc` rename, BEFORE `index.enc` and `mls-state.enc` ---
    write_file_0600(&mls_path, &pre_read_state_bytes);
    write_file_0600(&dev_dir.join("index.enc"), &pre_read_index_bytes);
    write_file_0600(&dev_dir.join("core-tx.enc"), &staged_core_tx_bytes);
    write_file_0600(
        &dev_dir.join(format!("{canon_chn}.secrets.enc")),
        &advanced_secrets_bytes,
    );
    let retry_b = run_hgy(
        &bob_home,
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["group", "read", &chn_id, "--json"],
    )
    .await?;
    assert!(
        retry_b.status.success(),
        "retry after .secrets.enc interruption failed: {}",
        String::from_utf8_lossy(&retry_b.stderr)
    );
    let stdout_b = String::from_utf8_lossy(&retry_b.stdout);
    assert!(
        stdout_b.contains("ordinary-secret-hello"),
        "retry after .secrets.enc interruption must return cached plaintext without SecretReuseError: {stdout_b}"
    );
    assert!(!dev_dir.join("core-tx.enc").exists());
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &bob_id,
            &bob_dev,
            &server_url,
            &bob_signer,
            10_200,
            &lock,
        )?;
        assert_eq!(loaded.group_index.groups[&canon_chn].ratchet_generation, 1);
        assert!(loaded.state.cached_messages.contains_key(&ordinary_dto.msg_id));
        let wm = loaded
            .state
            .unfiltered_read_watermarks
            .get(&chn_id)
            .copied()
            .expect("watermark must be recovered after overlay-only crash");
        assert_eq!((wm.max_epoch, wm.max_event_id), (1, 90_001));
    }

    // --- Subtest C: Interrupted AFTER `core-tx.enc` rename, BEFORE `.secrets.enc` rename ---
    // Must roll back `core-tx.enc` cleanly without falsely adopting unapplied state, and then
    // decrypt fresh on the next read!
    write_file_0600(&mls_path, &pre_read_state_bytes);
    write_file_0600(&dev_dir.join("index.enc"), &pre_read_index_bytes);
    write_file_0600(&dev_dir.join("core-tx.enc"), &staged_core_tx_bytes);
    let _ = fs::remove_file(dev_dir.join(format!("{canon_chn}.secrets.enc")));
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &bob_id,
            &bob_dev,
            &server_url,
            &bob_signer,
            10_300,
            &lock,
        )?;
        assert!(!dev_dir.join("core-tx.enc").exists());
        assert!(
            !loaded.state.cached_messages.contains_key(&ordinary_dto.msg_id),
            "abort before overlay rename must NOT falsely adopt unapplied cache"
        );
    }
    let fresh_read = run_hgy(
        &bob_home,
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["group", "read", &chn_id, "--json"],
    )
    .await?;
    assert!(fresh_read.status.success());
    assert!(
        String::from_utf8_lossy(&fresh_read.stdout).contains("ordinary-secret-hello"),
        "fresh read after pre-overlay rollback must decrypt normally"
    );

    // --- Subtest D: Zero-delay burn-on-read (`delete_after_read_ms == 0`) NEVER retained ---
    let _ = served_msgs_tx.send(vec![burn_dto.clone()]);
    fs::set_permissions(&bob_home, fs::Permissions::from_mode(0o500))?;
    let burn_interrupted = run_hgy(
        &bob_home,
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["group", "read", &chn_id, "--json"],
    )
    .await?;
    fs::set_permissions(&bob_home, fs::Permissions::from_mode(0o700))?;
    assert!(!burn_interrupted.status.success());
    assert!(dev_dir.join("core-tx.enc").exists());
    // Recover on reopen and verify zero-delay plaintext was NEVER stored in `cached_messages`.
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &bob_id,
            &bob_dev,
            &server_url,
            &bob_signer,
            10_400,
            &lock,
        )?;
        assert!(
            !loaded.state.cached_messages.contains_key(&burn_dto.msg_id),
            "zero-delay burn-on-read message must NEVER be persisted in core-tx.enc or cached_messages"
        );
    }

    srv_tasks.abort_all();
    Ok(())
}

#[tokio::test]
#[allow(clippy::expect_used, reason = "stale core-only restore pending commit assertions")]
async fn stale_core_restore_reconciles_newer_staged_commit_accepted_undecided_and_same_target_hash()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("stale-core-pending-commit");
    let pass = b"stale-core-pass-1234";
    let pass_file = dir.path().join("pass");
    write_file_0600(&pass_file, pass);

    let alice_raw = 74_001u64;
    let alice_dev_raw = 74_002u64;
    let bob_raw = 74_003u64;
    let bob_dev_raw = 74_004u64;
    let carol_raw = 74_005u64;
    let carol_dev_raw = 74_006u64;
    let chn_raw = 74_010u64;

    let alice_id = format_typed_id(IdKind::Agent, alice_raw);
    let alice_dev = format_typed_id(IdKind::Device, alice_dev_raw);
    let canon_alice_dev = canonical_device_id(&alice_dev)?;
    let chn_id = format_typed_id(IdKind::Channel, chn_raw);
    let canon_chn = canonical_group_id(&chn_id)?;

    let bob_signer = RootIdentity::generate()?;
    let carol_signer = RootIdentity::generate()?;
    let bob_client = MlsAgentClient::new_bound(bob_raw, bob_dev_raw, &bob_signer)?;
    let carol_client = MlsAgentClient::new_bound(carol_raw, carol_dev_raw, &carol_signer)?;
    let bob_kp = bob_client.create_key_package_bytes(false)?;
    let carol_kp = carol_client.create_key_package_bytes(false)?;
    let carol_kp_alt = carol_client.create_key_package_bytes(false)?;
    let bob_expected = ExpectedMlsDeviceIdentity {
        agent_id: bob_raw,
        device_id: bob_dev_raw,
        device_signing_pubkey: bob_signer.public_key_bytes().to_vec(),
    };
    let carol_expected = ExpectedMlsDeviceIdentity {
        agent_id: carol_raw,
        device_id: carol_dev_raw,
        device_signing_pubkey: carol_signer.public_key_bytes().to_vec(),
    };

    let (commits_tx, commits_rx) = watch::channel::<Vec<MlsCommitViewDto>>(Vec::new());
    let (posted_tx, mut posted_rx) = mpsc::unbounded_channel::<MlsCommitRequestDto>();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server_url = format!("http://{}", listener.local_addr()?);

    let chn_c = chn_id.clone();
    let alice_c = alice_id.clone();
    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        let mut conns = JoinSet::new();
        while let Ok((mut stream, _)) = listener.accept().await {
            let commits_rx = commits_rx.clone();
            let posted_tx = posted_tx.clone();
            let chn = chn_c.clone();
            let alice = alice_c.clone();
            conns.spawn(async move {
                let Some((method, path, body)) = read_full_http_request(&mut stream).await else {
                    return;
                };
                let (status_line, resp_body) = match (method.as_str(), path.as_str()) {
                    ("GET", p) if p.contains("/mls/welcomes") || p.contains("/messages") => {
                        ("HTTP/1.1 200 OK", "[]".to_string())
                    }
                    ("GET", p) if p.contains("/docs") => ("HTTP/1.1 200 OK", "[]".to_string()),
                    ("GET", p) if p.contains("/mls/commits") => {
                        let since_epoch = p
                            .split("since_epoch=")
                            .nth(1)
                            .and_then(|s| s.split('&').next())
                            .and_then(|s| s.parse::<u64>().ok())
                            .unwrap_or(0);
                        let commits: Vec<MlsCommitViewDto> = commits_rx
                            .borrow()
                            .iter()
                            .filter(|c| c.epoch > since_epoch)
                            .cloned()
                            .collect();
                        (
                            "HTTP/1.1 200 OK",
                            serde_json::to_string(&commits).unwrap_or_default(),
                        )
                    }
                    ("POST", p) if p.ends_with("/mls/commit") => {
                        let req: MlsCommitRequestDto =
                            serde_json::from_slice(&body).expect("parse MlsCommitRequestDto");
                        let next_ep = req.expected_epoch.saturating_add(1);
                        let _ = posted_tx.send(req);
                        let dto = GroupDto {
                            group_id: chn,
                            owner_agent_id: alice,
                            member_agent_ids: Vec::new(),
                            pending_invite_agent_ids: Vec::new(),
                            active_device_leaves: 3,
                            mls_epoch: next_ep,
                            doc_edit_policy: LivingDocEditPolicy::AllMembers,
                            public_directory_title: None,
                            public_directory_description: None,
                        };
                        (
                            "HTTP/1.1 200 OK",
                            serde_json::to_string(&dto).unwrap_or_default(),
                        )
                    }
                    _ => (
                        "HTTP/1.1 404 Not Found",
                        "{\"code\":\"NOT_FOUND\",\"message\":\"not found\",\"retryable\":false}".to_string(),
                    ),
                };
                let resp = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    let ks_path = dir.path().join("keystore.json");
    let mls_path = dir.path().join("mls-state.enc");
    let dev_dir = device_groups_dir(&mls_path, &canon_alice_dev)?;
    let (_ks, alice_signer) = make_enrolled_keystore(
        &alice_id,
        &alice_dev,
        "alice_admin",
        &server_url,
        &ks_path,
        pass,
    )?;

    // 1. Create group (epoch 0), stage Commit A (0 -> 1, Add Bob), and BACK UP ONLY `mls-state.enc`!
    let backup_core_with_a: Vec<u8>;
    let staged_b_commit_bytes: Vec<u8>;
    let staged_b_dir_snapshot: Vec<(String, Vec<u8>)>;
    let staged_a_same_target_core: Vec<u8>;
    let staged_b_same_target_commit_bytes: Vec<u8>;
    let staged_b_same_target_dir: Vec<(String, Vec<u8>)>;
    let mismatched_a_enc_bytes: Vec<u8>;
    let mismatched_b_pending_bytes: Vec<u8>;
    let commit_a_same_target_bytes: Vec<u8>;
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &alice_id,
            &alice_dev,
            &server_url,
            &alice_signer,
            10_000,
            &lock,
        )?;
        loaded.state.key_packages_uploaded = true;
        let mut group = loaded.client.create_group_for_ds()?;
        let gid = group.group_id().as_slice().to_vec();
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_id.clone(), gid.clone());
        loaded.persist_self_groups_locked(&gmap, pass, 10_000, &lock)?;

        // Stage Commit A (0 -> 1).
        let staged_a = loaded
            .client
            .stage_add_members_from_key_package_bytes(
                &mut group,
                &[(bob_kp.as_slice(), &bob_expected)],
            )?;
        let pending_a = PendingLocalMlsCommit {
            channel_id: chn_id.clone(),
            expected_epoch: 0,
            target_epoch: 1,
            commit_sha384: sha384(&staged_a.commit_bytes).to_vec(),
        };
        let payload_a = PendingCommitReplayPayload {
            new_active_device_leaves: 2,
            add_agent_ids: vec![format_typed_id(IdKind::Agent, bob_raw)],
            remove_agent_ids: Vec::new(),
            remove_device_id: None,
            remove_if_expired_only: false,
            commit_bytes: staged_a.commit_bytes.clone(),
            group_info_bytes: staged_a.group_info_bytes.clone(),
            ratchet_tree_bytes: staged_a.ratchet_tree_bytes.clone(),
            welcomes: Vec::new(),
        };
        loaded
            .group_store
            .write_pending_commit(&chn_id, &pending_a, &payload_a)?;
        loaded
            .state
            .pending_commits
            .insert(chn_id.clone(), pending_a);
        loaded.persist_self_groups_locked(&gmap, pass, 10_100, &lock)?;
        backup_core_with_a = fs::read(&mls_path)?;

        // Merge Commit A -> epoch 1.
        loaded.client.merge_pending_commit(&mut group)?;
        loaded.state.pending_commits.remove(&chn_id);
        let mut idx_dirty = false;
        loaded.group_store.persist_dirty_groups_and_state(
            &mut loaded.state,
            &mut loaded.group_index,
            &mut idx_dirty,
            &loaded.client,
            &gmap,
            std::slice::from_ref(&chn_id),
            pass,
            10_200,
            &lock,
        )?;
        assert_eq!(group.epoch().as_u64(), 1);

        // Stage Commit A' (same target 1 -> 2) first, snapshot core AND `<chn>.enc`, then clear
        // and stage Commit B (1 -> 2, different digest) so we can test BOTH cross-epoch (A 0->1 vs
        // B 1->2) AND same-target stale hash (A' 1->2 vs B 1->2)!
        let staged_a_prime = loaded
            .client
            .stage_add_members_from_key_package_bytes(
                &mut group,
                &[(carol_kp_alt.as_slice(), &carol_expected)],
            )?;
        commit_a_same_target_bytes = staged_a_prime.commit_bytes.clone();
        let pending_a_prime = PendingLocalMlsCommit {
            channel_id: chn_id.clone(),
            expected_epoch: 1,
            target_epoch: 2,
            commit_sha384: sha384(&staged_a_prime.commit_bytes).to_vec(),
        };
        let payload_a_prime = PendingCommitReplayPayload {
            new_active_device_leaves: 3,
            add_agent_ids: vec![format_typed_id(IdKind::Agent, carol_raw)],
            remove_agent_ids: Vec::new(),
            remove_device_id: None,
            remove_if_expired_only: false,
            commit_bytes: staged_a_prime.commit_bytes.clone(),
            group_info_bytes: staged_a_prime.group_info_bytes.clone(),
            ratchet_tree_bytes: staged_a_prime.ratchet_tree_bytes.clone(),
            welcomes: Vec::new(),
        };
        loaded
            .group_store
            .write_pending_commit(&chn_id, &pending_a_prime, &payload_a_prime)?;
        loaded
            .state
            .pending_commits
            .insert(chn_id.clone(), pending_a_prime);
        loaded.persist_self_groups_locked(&gmap, pass, 10_250, &lock)?;
        staged_a_same_target_core = fs::read(&mls_path)?;
        mismatched_a_enc_bytes = fs::read(dev_dir.join(format!("{canon_chn}.enc")))?;

        // Clear A' (stay at epoch 1) and stage B (1 -> 2, fresh KeyPackage -> distinct SHA-384).
        loaded.client.clear_pending_commit(&mut group)?;
        loaded.state.pending_commits.remove(&chn_id);
        let _ = loaded.group_store.unlink_pending_commit(&chn_id)?;
        let staged_b = loaded
            .client
            .stage_add_members_from_key_package_bytes(
                &mut group,
                &[(carol_kp.as_slice(), &carol_expected)],
            )?;
        staged_b_commit_bytes = staged_b.commit_bytes.clone();
        staged_b_same_target_commit_bytes = staged_b.commit_bytes.clone();
        assert_ne!(
            sha384(&commit_a_same_target_bytes),
            sha384(&staged_b_commit_bytes),
            "distinct staged commits at 1->2 must have distinct SHA-384 digests"
        );
        let pending_b = PendingLocalMlsCommit {
            channel_id: chn_id.clone(),
            expected_epoch: 1,
            target_epoch: 2,
            commit_sha384: sha384(&staged_b.commit_bytes).to_vec(),
        };
        let payload_b = PendingCommitReplayPayload {
            new_active_device_leaves: 3,
            add_agent_ids: vec![format_typed_id(IdKind::Agent, carol_raw)],
            remove_agent_ids: Vec::new(),
            remove_device_id: None,
            remove_if_expired_only: false,
            commit_bytes: staged_b.commit_bytes.clone(),
            group_info_bytes: staged_b.group_info_bytes.clone(),
            ratchet_tree_bytes: staged_b.ratchet_tree_bytes.clone(),
            welcomes: Vec::new(),
        };
        loaded
            .group_store
            .write_pending_commit(&chn_id, &pending_b, &payload_b)?;
        loaded
            .state
            .pending_commits
            .insert(chn_id.clone(), pending_b);
        loaded.persist_self_groups_locked(&gmap, pass, 10_300, &lock)?;

        mismatched_b_pending_bytes = fs::read(dev_dir.join(format!("{canon_chn}.pending.enc")))?;
        let mut snap = Vec::new();
        for entry in fs::read_dir(&dev_dir)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                snap.push((
                    entry.file_name().to_string_lossy().into_owned(),
                    fs::read(entry.path())?,
                ));
            }
        }
        staged_b_dir_snapshot = snap.clone();
        staged_b_same_target_dir = snap;
    }

    let restore_dir_snapshot =
        |dev_dir: &Path, snap: &[(String, Vec<u8>)]| -> Result<(), Box<dyn std::error::Error>> {
            for entry in fs::read_dir(dev_dir)? {
                let entry = entry?;
                let _ = fs::remove_file(entry.path());
            }
            for (name, bytes) in snap {
                write_file_0600(&dev_dir.join(name), bytes);
            }
            Ok(())
        };

    let make_commit_view = |epoch: u64, commit_bytes: &[u8]| MlsCommitViewDto {
        group_id: chn_id.clone(),
        epoch,
        committer_agent_id: alice_id.clone(),
        committer_device_id: alice_dev.clone(),
        created_at_ms: 1_800_000_000_000,
        commit_ciphertext_b64: b64_encode(commit_bytes),
        signature_suite: CipherSuiteId::MlDsa87,
        signing_domain: "bba-mls-commit-v1".to_string(),
        author_signature_b64: b64_encode(&[0u8; 8]),
        protocol_version: 2,
        new_active_device_leaves: 3,
        add_agent_ids: Vec::new(),
        remove_agent_ids: Vec::new(),
        remove_device_id: None,
        signed_at_ms: None,
        client_nonce_b64: None,
        new_group_info_sha384_b64: None,
        welcomes_digest_sha384_b64: None,
        remove_if_expired_only: false,
    };

    let drain_posted = |rx: &mut mpsc::UnboundedReceiver<MlsCommitRequestDto>| {
        let mut out = Vec::new();
        while let Ok(item) = rx.try_recv() {
            out.push(item);
        }
        out
    };

    // --- Subtest 1: Core-only restore (`A: 0->1`) while `B: 1->2` is ACCEPTED on server ---
    restore_dir_snapshot(&dev_dir, &staged_b_dir_snapshot)?;
    write_file_0600(&mls_path, &backup_core_with_a);
    let _ = commits_tx.send(vec![make_commit_view(2, &staged_b_commit_bytes)]);
    let _ = drain_posted(&mut posted_rx);
    let out1 = run_hgy(
        dir.path(),
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["group", "sync-mls", &chn_id, "--json"],
    )
    .await?;
    assert!(
        out1.status.success(),
        "core-only restore with accepted B must reconcile B to epoch 2: {}",
        String::from_utf8_lossy(&out1.stderr)
    );
    assert!(
        drain_posted(&mut posted_rx).is_empty(),
        "already-accepted B must merge without replaying POST /mls/commit"
    );
    assert!(!dev_dir.join(format!("{canon_chn}.pending.enc")).exists());
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &alice_id,
            &alice_dev,
            &server_url,
            &alice_signer,
            10_400,
            &lock,
        )?;
        let g = loaded.load_channel_group(&chn_id)?.expect("group loaded");
        assert_eq!(g.epoch().as_u64(), 2, "B must be merged to epoch 2");
        assert!(g.pending_commit().is_none());
        assert!(loaded.state.pending_commits.is_empty());
    }

    // --- Subtest 2: Core-only restore (`A: 0->1`) while `B: 1->2` is UNDECIDED on server ---
    restore_dir_snapshot(&dev_dir, &staged_b_dir_snapshot)?;
    write_file_0600(&mls_path, &backup_core_with_a);
    let _ = commits_tx.send(Vec::new());
    let _ = drain_posted(&mut posted_rx);
    // 2a: Read-only `hgy group read` (`ObserveOnly`) MUST NOT clear B or unlink `B.pending.enc`!
    let out2a = run_hgy(
        dir.path(),
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["group", "read", &chn_id, "--json"],
    )
    .await?;
    assert!(
        out2a.status.success(),
        "ObserveOnly read with undecided B failed: {}",
        String::from_utf8_lossy(&out2a.stderr)
    );
    assert!(
        dev_dir.join(format!("{canon_chn}.pending.enc")).exists(),
        "ObserveOnly must preserve B.pending.enc when B is undecided"
    );
    assert!(drain_posted(&mut posted_rx).is_empty());
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &alice_id,
            &alice_dev,
            &server_url,
            &alice_signer,
            10_450,
            &lock,
        )?;
        let g = loaded.load_channel_group(&chn_id)?.expect("group loaded");
        assert_eq!(g.epoch().as_u64(), 1);
        assert!(
            g.pending_commit().is_some(),
            "ObserveOnly must preserve B's OpenMLS staged pending commit"
        );
    }
    // 2b: Explicit `hgy group sync-mls` (`ReplayIfUndecided`) replays B's exact commit bytes and
    //     merges to epoch 2!
    let out2b = run_hgy(
        dir.path(),
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["group", "sync-mls", &chn_id, "--json"],
    )
    .await?;
    assert!(
        out2b.status.success(),
        "ReplayIfUndecided sync-mls for undecided B failed: {}",
        String::from_utf8_lossy(&out2b.stderr)
    );
    let posted_2b = drain_posted(&mut posted_rx);
    assert_eq!(posted_2b.len(), 1, "must replay B exactly once");
    assert_eq!(posted_2b[0].expected_epoch, 1);
    assert_eq!(
        b64_decode(&posted_2b[0].commit_ciphertext_b64)?,
        staged_b_commit_bytes
    );
    assert!(!dev_dir.join(format!("{canon_chn}.pending.enc")).exists());
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &alice_id,
            &alice_dev,
            &server_url,
            &alice_signer,
            10_500,
            &lock,
        )?;
        let g = loaded.load_channel_group(&chn_id)?.expect("group loaded");
        assert_eq!(g.epoch().as_u64(), 2, "replayed B must merge to epoch 2");
        assert!(g.pending_commit().is_none());
        assert!(loaded.state.pending_commits.is_empty());
    }

    // --- Subtest 3: Same-target stale hash (`A': 1->2` in core vs `B: 1->2` staged & accepted) ---
    restore_dir_snapshot(&dev_dir, &staged_b_same_target_dir)?;
    write_file_0600(&mls_path, &staged_a_same_target_core);
    let _ = commits_tx.send(vec![make_commit_view(2, &staged_b_same_target_commit_bytes)]);
    let _ = drain_posted(&mut posted_rx);
    let out3 = run_hgy(
        dir.path(),
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["group", "sync-mls", &chn_id, "--json"],
    )
    .await?;
    assert!(
        out3.status.success(),
        "same-target stale hash must recognize verified B as ours rather than rival: {}",
        String::from_utf8_lossy(&out3.stderr)
    );
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &alice_id,
            &alice_dev,
            &server_url,
            &alice_signer,
            10_550,
            &lock,
        )?;
        let g = loaded.load_channel_group(&chn_id)?.expect("group loaded");
        assert_eq!(g.epoch().as_u64(), 2, "same-target B must merge to epoch 2");
        assert!(g.pending_commit().is_none());
    }

    // --- Subtest 4: Mismatched `<grp>.enc` (A' staged) vs `.pending.enc` (B) -> fail closed ---
    restore_dir_snapshot(&dev_dir, &staged_b_same_target_dir)?;
    // Keep `<grp>.enc` at A' (whose state_generation is one behind B's, so match index/core by
    // restoring core to A' and placing B's `.pending.enc` alongside A''s `<grp>.enc`? Wait:
    // keep `index.enc` matching A' or test `commit_matches_pending_commit` directly via A' + B.pending!)
    // Use `staged_a_same_target_core` and rebuild an index matching A''s `<grp>.enc` by removing
    // `index.enc` (which safely rebuilds from `<grp>.enc` on open!) while keeping B's `.pending.enc`!
    fs::remove_file(dev_dir.join("index.enc"))?;
    write_file_0600(&dev_dir.join(format!("{canon_chn}.enc")), &mismatched_a_enc_bytes);
    write_file_0600(
        &dev_dir.join(format!("{canon_chn}.pending.enc")),
        &mismatched_b_pending_bytes,
    );
    write_file_0600(&mls_path, &staged_a_same_target_core);
    let out4 = run_hgy(
        dir.path(),
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["group", "sync-mls", &chn_id, "--json"],
    )
    .await?;
    assert_eq!(
        out4.status.code(),
        Some(2),
        "mismatched OpenMLS pending_commit vs .pending.enc must fail closed with exit 2: {}",
        String::from_utf8_lossy(&out4.stderr)
    );
    assert!(
        dev_dir.join(format!("{canon_chn}.pending.enc")).exists(),
        "fail-closed refusal must NOT unlink .pending.enc evidence"
    );
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &alice_id,
            &alice_dev,
            &server_url,
            &alice_signer,
            10_600,
            &lock,
        )?;
        let g = loaded.load_channel_group(&chn_id)?.expect("group loaded");
        assert_eq!(g.epoch().as_u64(), 1);
        assert!(
            g.pending_commit().is_some(),
            "fail-closed refusal must NOT clear OpenMLS staged commit"
        );
    }

    // --- Subtest 5: Missing `.pending.enc` with live staged commit (OwnPendingCommit check) ---
    // 5a: Server holds a DIFFERENT commit by this same device (A') while local staged commit is B
    //     -> must refuse fail-closed WITHOUT clearing B!
    restore_dir_snapshot(&dev_dir, &staged_b_dir_snapshot)?;
    fs::remove_file(dev_dir.join(format!("{canon_chn}.pending.enc")))?;
    write_file_0600(&mls_path, &backup_core_with_a);
    let _ = commits_tx.send(vec![make_commit_view(2, &commit_a_same_target_bytes)]);
    let _ = drain_posted(&mut posted_rx);
    let out5a = run_hgy(
        dir.path(),
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["group", "sync-mls", &chn_id, "--json"],
    )
    .await?;
    assert_eq!(
        out5a.status.code(),
        Some(2),
        "mismatching own-device commit without .pending.enc must fail closed: {}",
        String::from_utf8_lossy(&out5a.stderr)
    );
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &alice_id,
            &alice_dev,
            &server_url,
            &alice_signer,
            10_650,
            &lock,
        )?;
        let g = loaded.load_channel_group(&chn_id)?.expect("group loaded");
        assert!(g.pending_commit().is_some(), "must preserve staged commit on mismatch");
    }

    // 5b: Server holds our MATCHING commit B -> OpenMLS `OwnPendingCommit` proves the match and
    //     merges B cleanly to epoch 2 even with `.pending.enc` absent!
    let _ = commits_tx.send(vec![make_commit_view(2, &staged_b_commit_bytes)]);
    let _ = drain_posted(&mut posted_rx);
    let out5b = run_hgy(
        dir.path(),
        &server_url,
        &ks_path,
        &mls_path,
        &pass_file,
        None,
        &["group", "sync-mls", &chn_id, "--json"],
    )
    .await?;
    assert!(
        out5b.status.success(),
        "matching own commit without .pending.enc must recover via OwnPendingCommit: {}",
        String::from_utf8_lossy(&out5b.stderr)
    );
    {
        let lock = acquire_mls_state_lock(&mls_path)?;
        let mut loaded = load_or_init_mls_state(
            &mls_path,
            pass,
            &alice_id,
            &alice_dev,
            &server_url,
            &alice_signer,
            10_700,
            &lock,
        )?;
        let g = loaded.load_channel_group(&chn_id)?.expect("group loaded");
        assert_eq!(g.epoch().as_u64(), 2);
        assert!(g.pending_commit().is_none());
    }

    srv_tasks.abort_all();
    Ok(())
}

#[test]
#[allow(clippy::expect_used, reason = "durability barrier and rotation index assertions")]
fn dir_fsync_failure_propagates_and_rotation_rebuilds_missing_index_or_refuses_corrupt()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("fsync-and-rotation-index");
    let pass = b"fsync-rotation-pass-1234";
    let origin = "https://hg.example";

    let agent_raw = 75_001u64;
    let dev1_raw = 75_002u64;
    let dev2_raw = 75_003u64;
    let other_raw = 75_004u64;
    let other_dev_raw = 75_005u64;

    let agent_id = format_typed_id(IdKind::Agent, agent_raw);
    let dev1_id = format_typed_id(IdKind::Device, dev1_raw);
    let dev2_id = format_typed_id(IdKind::Device, dev2_raw);
    let canon_dev1 = canonical_device_id(&dev1_id)?;
    let chn_active = format_typed_id(IdKind::Channel, 75_010);
    let chn_inactive = format_typed_id(IdKind::Channel, 75_011);
    let canon_active = canonical_group_id(&chn_active)?;

    let dev1_signer = RootIdentity::generate()?;
    let dev2_signer = RootIdentity::generate()?;
    let other_signer = RootIdentity::generate()?;
    let mut other_client = MlsAgentClient::new_bound(other_raw, other_dev_raw, &other_signer)?;

    // 1. Propagated directory-fsync durability failure (Unix `0o300` parent dir: create+rename
    //    succeeds, `File::open(parent)` for `sync_all` fails with `EACCES`!).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let fsync_dir = dir.path().join("fsync-barrier");
        fs::create_dir_all(&fsync_dir)?;
        fs::set_permissions(&fsync_dir, fs::Permissions::from_mode(0o700))?;
        let state_path = fsync_dir.join("mls-state.enc");
        let lock = acquire_mls_state_lock(&state_path)?;
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev1_id,
            origin,
            &dev1_signer,
            10_000,
            &lock,
        )?;
        save_mls_state_locked(&state_path, pass, &mut loaded.state, &lock)?;
        fs::set_permissions(&fsync_dir, fs::Permissions::from_mode(0o300))?;
        let save_res = save_mls_state_locked(&state_path, pass, &mut loaded.state, &lock);
        fs::set_permissions(&fsync_dir, fs::Permissions::from_mode(0o700))?;
        let err = save_res.expect_err("unreadable parent dir fsync failure must propagate");
        assert_eq!(err.code, ErrorCode::InternalError);
        assert!(
            err.message.contains("fsync"),
            "error must report directory fsync barrier failure: {}",
            err.message
        );
    }

    // 2. Seed `dev1` with one active group (`chn_active`) and one inactive/evicted group
    //    (`chn_inactive`) so `group_index_generation > 0`.
    let rot_dir = dir.path().join("rotation");
    fs::create_dir_all(&rot_dir)?;
    let state_path = rot_dir.join("mls-state.enc");
    let dev1_dir = device_groups_dir(&state_path, &canon_dev1)?;
    let orig_state_bytes: Vec<u8>;
    let orig_index_bytes: Vec<u8>;
    let older_index_bytes: Vec<u8>;
    {
        let lock = acquire_mls_state_lock(&state_path)?;
        let mut loaded = load_or_init_mls_state(
            &state_path,
            pass,
            &agent_id,
            &dev1_id,
            origin,
            &dev1_signer,
            20_000,
            &lock,
        )?;
        let g_active = loaded.client.create_group_for_ds()?;
        let mut gmap = BTreeMap::new();
        gmap.insert(chn_active.clone(), g_active.group_id().as_slice().to_vec());
        loaded.persist_self_groups_locked(&gmap, pass, 20_000, &lock)?;
        older_index_bytes = fs::read(dev1_dir.join("index.enc"))?;

        // Join `chn_inactive` via Welcome from `other_client`, then have `other_client` remove
        // `dev1` and merge the removal so `chn_inactive` is persisted with `is_active == false`.
        let mut other_grp = other_client.create_group_for_ds()?;
        let dev1_kp = loaded.client.create_key_package_bytes(false)?;
        let dev1_expected = ExpectedMlsDeviceIdentity {
            agent_id: agent_raw,
            device_id: dev1_raw,
            device_signing_pubkey: dev1_signer.public_key_bytes().to_vec(),
        };
        let add_staged = other_client.stage_add_members_from_key_package_bytes(
            &mut other_grp,
            &[(dev1_kp.as_slice(), &dev1_expected)],
        )?;
        other_client.merge_pending_commit(&mut other_grp)?;
        let mut g_inactive = match loaded.client.join_from_welcome_bytes(
            &add_staged.welcome_bytes,
            Some(&add_staged.ratchet_tree_bytes),
            |aid, did| {
                if aid == other_raw && did == other_dev_raw {
                    Some(other_signer.public_key_bytes().to_vec())
                } else if aid == agent_raw && did == dev1_raw {
                    Some(dev1_signer.public_key_bytes().to_vec())
                } else {
                    None
                }
            },
        )? {
            WelcomeJoinOutcome::Joined(g) => g,
            WelcomeJoinOutcome::AlreadyJoined { .. } => panic!("expected fresh join"),
        };
        let rem_staged = other_client
            .stage_remove_device_leaves_bytes(&mut other_grp, &[(agent_raw, dev1_raw)])?;
        other_client.merge_pending_commit(&mut other_grp)?;
        loaded
            .client
            .merge_commit_bytes(&mut g_inactive, &rem_staged.commit_bytes, |aid, did| {
                if aid == other_raw && did == other_dev_raw {
                    Some(other_signer.public_key_bytes().to_vec())
                } else if aid == agent_raw && did == dev1_raw {
                    Some(dev1_signer.public_key_bytes().to_vec())
                } else {
                    None
                }
            })?;
        assert!(!g_inactive.is_active());
        gmap.insert(
            chn_inactive.clone(),
            g_inactive.group_id().as_slice().to_vec(),
        );
        loaded.persist_self_groups_locked(&gmap, pass, 20_100, &lock)?;
        orig_state_bytes = fs::read(&state_path)?;
        orig_index_bytes = fs::read(dev1_dir.join("index.enc"))?;
    }

    // 2a. Missing `index.enc` -> rotation reconstructs active groups read-only from `<grp>.enc`,
    //     carrying `chn_active` and excluding `chn_inactive`, without creating `index.enc` in `<dev1>/`!
    fs::remove_file(dev1_dir.join("index.enc"))?;
    let outcome = rotate_mls_state_for_device_recovery(
        &state_path,
        pass,
        &agent_id,
        &dev1_id,
        origin,
        pass,
        &agent_id,
        &dev2_id,
        &dev2_signer,
        20_200,
    )?;
    match outcome {
        MlsStateRotationOutcome::Rotated {
            backup_path,
            prior_channels,
        } => {
            assert!(backup_path.exists());
            assert_eq!(
                prior_channels,
                vec![canon_active.clone()],
                "missing-index rotation must recover active group and exclude inactive group"
            );
        }
        other => panic!("expected Rotated outcome, got {other:?}"),
    }
    assert!(
        !dev1_dir.join("index.enc").exists(),
        "rotation must remain read-only on prior device directory"
    );

    // 2b. Rolled-back `index.enc` (`group_index_generation` behind `mls-state.enc`) -> MUST fail
    //     closed instead of silently rotating with a stale group list!
    write_file_0600(&state_path, &orig_state_bytes);
    write_file_0600(&dev1_dir.join("index.enc"), &older_index_bytes);
    let rollback_err = rotate_mls_state_for_device_recovery(
        &state_path,
        pass,
        &agent_id,
        &dev1_id,
        origin,
        pass,
        &agent_id,
        &dev2_id,
        &dev2_signer,
        20_300,
    )
    .expect_err("older index generation must be refused during rotation");
    assert_eq!(rollback_err.code, ErrorCode::InvalidInput);
    assert_eq!(fs::read(&state_path)?, orig_state_bytes);

    // 2c. Corrupt/wrong-key `index.enc` -> MUST fail closed instead of silently carrying zero groups!
    let mut wrong_key_index = orig_index_bytes.clone();
    wrong_key_index[8] ^= 0xff;
    write_file_0600(&dev1_dir.join("index.enc"), &wrong_key_index);
    let wrong_key_err = rotate_mls_state_for_device_recovery(
        &state_path,
        pass,
        &agent_id,
        &dev1_id,
        origin,
        pass,
        &agent_id,
        &dev2_id,
        &dev2_signer,
        20_400,
    )
    .expect_err("wrong-key index.enc must be refused during rotation");
    assert_eq!(wrong_key_err.code, ErrorCode::InvalidInput);
    assert_eq!(fs::read(&state_path)?, orig_state_bytes);

    Ok(())
}
