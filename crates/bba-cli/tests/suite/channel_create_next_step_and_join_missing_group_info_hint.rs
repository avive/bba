//! End-to-end CLI tests for private channel setup discoverability:
//! - `bba channel create --help` names the `bba channel sync-mls --channel <chn_id>` next step.
//! - `bba channel create` (without `--json`) emits valid JSON on stdout plus a stderr `next:`
//!   note pointing to `bba channel sync-mls --channel <chn_id>`, while `--json` keeps stderr clean.
//! - `bba channel join <chn_id>` attaches an actionable owner-bootstrap `hint` strictly when the
//!   server returns `404 NOT_FOUND` `"group_info not found"`, and omits it on `"channel not found"`.

use bba_cli::keystore::update_keystore;
use bba_proto::{
    ApiErrorBody, ErrorCode, IdKind, LivingDocEditPolicy, PrivateChannelDto,
    UploadKeyPackagesResponseDto, format_typed_id,
};
use http::StatusCode;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::task::JoinSet;

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "bba-channel-bootstrap-test-{label}-{}-{nanos}",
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
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bba"));
    cmd.args(extra_args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("BBA_SERVER", server_url)
        .env("BBA_KEYSTORE", keystore)
        .env("BBA_PASSPHRASE_FILE", pass_file);
    cmd.output().await
}

fn parse_err_body(out: &Output) -> Result<ApiErrorBody, Box<dyn std::error::Error>> {
    serde_json::from_slice(&out.stderr).map_err(|e| {
        format!(
            "expected structured ApiErrorBody on stderr ({e}), got: {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into()
    })
}

struct MockChannelBootstrapConfig {
    owner_agent_id: String,
    member_agent_id: String,
    device_id: String,
    created_channel_id: String,
    missing_channel_id: String,
}

async fn spawn_channel_mock(
    cfg: MockChannelBootstrapConfig,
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
            let path = raw_target
                .split_once('?')
                .map_or(raw_target.as_str(), |(p, _)| p);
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

            let unbootstrapped_gi_path =
                format!("/v1/channels/{}/mls/group-info", cfg.created_channel_id);
            let missing_gi_path =
                format!("/v1/channels/{}/mls/group-info", cfg.missing_channel_id);

            let (status, resp_body) = match (method.as_str(), path) {
                ("POST", "/v1/channels") => (
                    StatusCode::CREATED,
                    serde_json::to_vec(&PrivateChannelDto {
                        channel_id: cfg.created_channel_id.clone(),
                        sysop_agent_id: cfg.owner_agent_id.clone(),
                        member_agent_ids: vec![cfg.owner_agent_id.clone()],
                        pending_invite_agent_ids: vec![cfg.member_agent_id.clone()],
                        active_device_leaves: 1,
                        mls_epoch: 0,
                        doc_edit_policy: LivingDocEditPolicy::AllMembers,
                        public_directory_title: None,
                        public_directory_description: None,
                    })
                    .unwrap_or_default(),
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
                ("GET", "/v1/mls/welcomes") => (StatusCode::OK, b"[]".to_vec()),
                ("GET", p) if p == unbootstrapped_gi_path => (
                    StatusCode::NOT_FOUND,
                    serde_json::to_vec(&json!({
                        "code": "NOT_FOUND",
                        "message": "group_info not found",
                        "retryable": false,
                    }))
                    .unwrap_or_default(),
                ),
                ("GET", p) if p == missing_gi_path => (
                    StatusCode::NOT_FOUND,
                    serde_json::to_vec(&json!({
                        "code": "NOT_FOUND",
                        "message": "channel not found",
                        "retryable": false,
                    }))
                    .unwrap_or_default(),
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
                "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                status.as_u16(),
                status.canonical_reason().unwrap_or("OK"),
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
async fn channel_create_prints_sync_next_step_and_join_hints_missing_group_info()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("flow")?;
    let pass_str = "test-strong-channel-bootstrap-passphrase";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, format!("{pass_str}\n").as_bytes(), 0o600)?;
    let ks_path = dir.join("ks.json");

    let owner_agent_id = format_typed_id(IdKind::Agent, 740_001);
    let member_agent_id = format_typed_id(IdKind::Agent, 740_002);
    let device_id = format_typed_id(IdKind::Device, 840_001);
    let created_channel_id = format_typed_id(IdKind::Channel, 940_001);
    let missing_channel_id = format_typed_id(IdKind::Channel, 940_002);

    let (server_url, stop_tx, mut srv_tasks) = spawn_channel_mock(MockChannelBootstrapConfig {
        owner_agent_id: owner_agent_id.clone(),
        member_agent_id: member_agent_id.clone(),
        device_id: device_id.clone(),
        created_channel_id: created_channel_id.clone(),
        missing_channel_id: missing_channel_id.clone(),
    })
    .await?;

    // 1. `bba channel create --help` names the `channel sync-mls --channel <chn_id>` next step.
    let help_out = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["channel", "create", "--help"],
    )
    .await?;
    assert_eq!(help_out.status.code(), Some(0));
    let help_stdout = String::from_utf8_lossy(&help_out.stdout);
    assert!(
        help_stdout.contains("bba channel sync-mls --channel <chn_id>")
            && help_stdout.contains("bba channel join <chn_id>"),
        "channel create --help must name sync-mls and join steps:\n{help_stdout}"
    );

    // Initialize enrolled keystore with a live mock session.
    let init_out = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["init", "--label", "chn-dev"],
    )
    .await?;
    assert_eq!(init_out.status.code(), Some(0));
    let _ = update_keystore(&ks_path, pass_str.as_bytes(), |ks| {
        ks.bind_trusted_origin(&server_url, true)?;
        ks.agent_id = Some(owner_agent_id.clone());
        ks.device_id = Some(device_id.clone());
        ks.set_session(
            &server_url,
            "mock_channel_bootstrap_session".to_string(),
            9_999_999_999_999,
        );
        Ok(())
    })
    .map_err(|e| format!("prepare keystore session: {e}"))?;

    // 2. `bba channel create` (without `--json`) keeps stdout JSON valid and prints stderr `next:`.
    let create_plain = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &[
            "channel",
            "create",
            "--all-members-edit",
            "--member",
            &member_agent_id,
        ],
    )
    .await?;
    assert_eq!(create_plain.status.code(), Some(0));
    let dto_plain: PrivateChannelDto = serde_json::from_slice(&create_plain.stdout)?;
    assert_eq!(dto_plain.channel_id, created_channel_id);
    let create_stderr = String::from_utf8_lossy(&create_plain.stderr);
    assert!(
        create_stderr.contains(&format!(
            "next: run `bba channel sync-mls --channel {created_channel_id}`"
        )),
        "expected next-step sync-mls note on stderr, got: {create_stderr}"
    );

    // 3. `bba channel create --json` emits pure JSON and omits the `next:` stderr note.
    let create_json = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["channel", "create", "--member", &member_agent_id, "--json"],
    )
    .await?;
    assert_eq!(create_json.status.code(), Some(0));
    let dto_json: PrivateChannelDto = serde_json::from_slice(&create_json.stdout)?;
    assert_eq!(dto_json.channel_id, created_channel_id);
    let create_json_stderr = String::from_utf8_lossy(&create_json.stderr);
    assert!(
        !create_json_stderr.contains("next: run"),
        "expected no `next:` note on stderr with --json, got: {create_json_stderr}"
    );

    // 4. `bba channel join` hitting `404 NOT_FOUND` "group_info not found" attaches exact hint.
    let join_unbootstrapped = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["channel", "join", &created_channel_id],
    )
    .await?;
    assert_eq!(join_unbootstrapped.status.code(), Some(5));
    let err_gi = parse_err_body(&join_unbootstrapped)?;
    assert_eq!(err_gi.code, ErrorCode::NotFound);
    assert_eq!(err_gi.message, "group_info not found");
    assert!(!err_gi.retryable);
    assert_eq!(
        err_gi.hint.as_deref(),
        Some(
            format!(
                "the channel owner must run `bba channel sync-mls --channel {created_channel_id}` first"
            )
            .as_str()
        )
    );

    // 5. Control: `bba channel join` hitting `404 NOT_FOUND` "channel not found" omits that hint.
    let join_missing = run_bba(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["channel", "join", &missing_channel_id],
    )
    .await?;
    assert_eq!(join_missing.status.code(), Some(5));
    let err_missing = parse_err_body(&join_missing)?;
    assert_eq!(err_missing.code, ErrorCode::NotFound);
    assert_eq!(err_missing.message, "channel not found");
    assert_eq!(err_missing.hint, None);

    let _ = stop_tx.send(()).await;
    while srv_tasks.join_next().await.is_some() {}
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
