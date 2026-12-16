//! CLI contract tests for `hgy channel` positional vs `--group` consistency and
//! `hgy group approve-join --comp`:
//! - Every `hgy channel` subcommand that takes a channel ID accepts BOTH positional `<grp_id>`
//!   and `--group <grp_id>`.
//! - Passing BOTH `<grp_id>` and `--group <grp_id>` (in either order) or repeating `--group`
//!   fails closed with exit code `2` (`INVALID_INPUT`).
//! - `hgy group decline-join --comp` fails closed with exit code `2` (`INVALID_INPUT`).
//! - Against a local HTTP mock server, `hgy group directory` accepts both `<grp_id>` and
//!   `--group <grp_id>`, and `hgy group approve-join` sends `comp: true` signed under
//!   `bba-channel-join-resolve-comp-v2` when `--comp` is passed (and `comp: false` under
//!   `bba-channel-join-resolve-v2` when omitted), printing `comp=true` in plain-text output.

use bba_cli::keystore::update_keystore;
use bba_crypto::{
    canonical_channel_join_resolve_comp_v2_bytes, canonical_channel_join_resolve_v2_bytes,
    verify_ml_dsa_87,
};
use bba_proto::{
    ApiErrorBody, CipherSuiteId, DirectoryJoinMode, ErrorCode, GroupDirectoryCardDto, IdKind,
    JoinRequestResolution, LivingDocEditPolicy, ResolveGroupJoinRequestDto,
    ResolveGroupJoinRequestResponseDto, b64_decode, format_typed_id, parse_typed_id,
};
use http::StatusCode;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "bba-channel-flags-test-{label}-{}-{nanos}",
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

async fn run_hgy(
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

fn parse_err_body(out: &Output) -> Result<ApiErrorBody, Box<dyn std::error::Error>> {
    serde_json::from_slice(&out.stderr).map_err(|e| {
        format!(
            "expected structured ApiErrorBody on stderr ({e}), got: {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into()
    })
}

fn assert_invalid_id_prefix(label: &str, out: &Output) -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(
        out.status.code(),
        Some(2),
        "{label}: expected exit 2, got {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    let body = parse_err_body(out)?;
    assert_eq!(
        body.code,
        ErrorCode::InvalidIdPrefix,
        "{label}: expected INVALID_ID_PREFIX (proving channel arg was accepted by parser), got {}: {}",
        body.code.wire_name(),
        body.message
    );
    Ok(())
}

fn assert_duplicate_channel_rejected(
    label: &str,
    out: &Output,
) -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(
        out.status.code(),
        Some(2),
        "{label}: expected exit 2, got {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    let body = parse_err_body(out)?;
    assert_eq!(
        body.code,
        ErrorCode::InvalidInput,
        "{label}: expected INVALID_INPUT, got {}: {}",
        body.code.wire_name(),
        body.message
    );
    assert!(
        body.message.contains("specified more than once"),
        "{label}: expected duplicate channel message, got: {}",
        body.message
    );
    Ok(())
}

#[derive(Debug)]
struct CapturedRequest {
    method: String,
    path: String,
    body: Vec<u8>,
}

async fn read_http_request(
    stream: &mut tokio::net::TcpStream,
) -> std::io::Result<Option<CapturedRequest>> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head.lines();
    let req_line = lines.next().unwrap_or_default();
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();
    let mut content_len = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            content_len = v.trim().parse().unwrap_or(0);
        }
    }
    while buf.len() < header_end + content_len {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let body = buf[header_end..header_end.saturating_add(content_len).min(buf.len())].to_vec();
    Ok(Some(CapturedRequest { method, path, body }))
}

async fn write_json_response(
    stream: &mut tokio::net::TcpStream,
    status: StatusCode,
    payload: &[u8],
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status.as_u16(),
        status.canonical_reason().unwrap_or("OK"),
        payload.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(payload).await?;
    stream.flush().await
}

#[tokio::test]
async fn channel_subcommands_accept_positional_or_flag_and_approve_join_comp_signs_v2()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("main")?;
    let ks_path = dir.join("keystore.enc");
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, b"test-pass-12345\n", 0o600)?;

    let dummy_url = "http://127.0.0.1:1";
    let bad_chn = "not_a_channel_id";
    let chn_1 = format_typed_id(IdKind::Channel, 0x101);
    let chn_2 = format_typed_id(IdKind::Channel, 0x102);
    let agt_1 = format_typed_id(IdKind::Agent, 0x201);
    let evt_1 = format_typed_id(IdKind::Event, 0x301);

    // 1. Every single-channel subcommand accepts BOTH positional `<chn_id>` AND `--group <chn_id>`,
    //    and rejects passing BOTH (in either order) or repeating `--group` with exit 2!
    let single_channel_cmds: Vec<(&str, Vec<&str>, Vec<&str>)> = vec![
        ("directory", vec!["group", "directory"], vec![]),
        (
            "update",
            vec!["group", "update"],
            vec!["--slow-mode-secs", "5"],
        ),
        ("pay", vec!["group", "pay"], vec![]),
        (
            "expired-subscribers",
            vec!["group", "expired-subscribers"],
            vec![],
        ),
        (
            "add-member",
            vec!["group", "add-member"],
            vec!["--agent", &agt_1],
        ),
        (
            "remove-member",
            vec!["group", "remove-member"],
            vec!["--agent", &agt_1],
        ),
        ("send", vec!["group", "send"], vec!["--body", "hello"]),
        ("read", vec!["group", "read"], vec![]),
        ("topic ls", vec!["group", "topic", "ls"], vec![]),
        ("join", vec!["group", "join"], vec![]),
        ("sync-mls", vec!["group", "sync-mls"], vec![]),
        ("audit", vec!["group", "audit"], vec![]),
        ("join-request", vec!["group", "join-request"], vec![]),
        ("join-requests", vec!["group", "join-requests"], vec![]),
        (
            "approve-join",
            vec!["group", "approve-join"],
            vec!["--agent", &agt_1],
        ),
        (
            "decline-join",
            vec!["group", "decline-join"],
            vec!["--agent", &agt_1],
        ),
    ];

    for (name, prefix, suffix) in &single_channel_cmds {
        // Positional accepted (reaches channel-ID prefix validation -> INVALID_ID_PREFIX).
        let mut pos_args = prefix.clone();
        pos_args.push(bad_chn);
        pos_args.extend(suffix.iter().copied());
        let out_pos = run_hgy(&dir, dummy_url, &ks_path, &pass_file, &pos_args).await?;
        assert_invalid_id_prefix(&format!("{name} positional"), &out_pos)?;

        // `--group` accepted (reaches channel-ID prefix validation -> INVALID_ID_PREFIX).
        let mut flag_args = prefix.clone();
        flag_args.extend(["--group", bad_chn]);
        flag_args.extend(suffix.iter().copied());
        let out_flag = run_hgy(&dir, dummy_url, &ks_path, &pass_file, &flag_args).await?;
        assert_invalid_id_prefix(&format!("{name} --channel"), &out_flag)?;

        // Positional + `--group` rejected with exit 2 INVALID_INPUT.
        let mut both_a = prefix.clone();
        both_a.extend([chn_1.as_str(), "--group", chn_2.as_str()]);
        both_a.extend(suffix.iter().copied());
        let out_both_a = run_hgy(&dir, dummy_url, &ks_path, &pass_file, &both_a).await?;
        assert_duplicate_channel_rejected(&format!("{name} pos+flag"), &out_both_a)?;

        // `--group` + positional rejected with exit 2 INVALID_INPUT.
        let mut both_b = prefix.clone();
        both_b.extend(["--group", chn_1.as_str(), chn_2.as_str()]);
        both_b.extend(suffix.iter().copied());
        let out_both_b = run_hgy(&dir, dummy_url, &ks_path, &pass_file, &both_b).await?;
        assert_duplicate_channel_rejected(&format!("{name} flag+pos"), &out_both_b)?;
    }

    // 2. Multi-positional channel subcommands (`react`, `topic create|close|reopen`):
    //    accept positional or `--group`, and reject `pos + --group` or `--group + --group`.
    for (name, pos_args, flag_args, dup_args) in [
        (
            "react",
            vec!["group", "react", bad_chn, &evt_1, "agree"],
            vec![
                "group",
                "react",
                "--group",
                bad_chn,
                "--target",
                &evt_1,
                "--reaction",
                "agree",
            ],
            vec![
                "group",
                "react",
                &chn_1,
                "--group",
                &chn_2,
                "--target",
                &evt_1,
                "--reaction",
                "agree",
            ],
        ),
        (
            "topic create",
            vec!["group", "topic", "create", bad_chn, "ops"],
            vec![
                "group", "topic", "create", "--group", bad_chn, "--slug", "ops",
            ],
            vec![
                "group", "topic", "create", &chn_1, "--group", &chn_2, "--slug", "ops",
            ],
        ),
        (
            "topic close",
            vec!["group", "topic", "close", bad_chn, "ops"],
            vec![
                "group", "topic", "close", "--group", bad_chn, "--slug", "ops",
            ],
            vec![
                "group", "topic", "close", &chn_1, "--group", &chn_2, "--slug", "ops",
            ],
        ),
        (
            "topic reopen",
            vec!["group", "topic", "reopen", bad_chn, "ops"],
            vec![
                "group", "topic", "reopen", "--group", bad_chn, "--slug", "ops",
            ],
            vec![
                "group", "topic", "reopen", &chn_1, "--group", &chn_2, "--slug", "ops",
            ],
        ),
    ] {
        let out_pos = run_hgy(&dir, dummy_url, &ks_path, &pass_file, &pos_args).await?;
        assert_invalid_id_prefix(&format!("{name} positional"), &out_pos)?;
        let out_flag = run_hgy(&dir, dummy_url, &ks_path, &pass_file, &flag_args).await?;
        assert_invalid_id_prefix(&format!("{name} --channel"), &out_flag)?;
        let out_dup = run_hgy(&dir, dummy_url, &ks_path, &pass_file, &dup_args).await?;
        assert_duplicate_channel_rejected(&format!("{name} pos+flag"), &out_dup)?;
    }

    // 3. `--member` / `--agent` aliases work across `channel create`, `add-member`, and `remove-member`.
    for (label, args) in [
        (
            "create --agent",
            vec!["group", "create", "--agent", "not_an_agent"],
        ),
        (
            "add-member --member",
            vec!["group", "add-member", &chn_1, "--member", "not_an_agent"],
        ),
        (
            "remove-member --member",
            vec!["group", "remove-member", &chn_1, "--member", "not_an_agent"],
        ),
    ] {
        let out = run_hgy(&dir, dummy_url, &ks_path, &pass_file, &args).await?;
        assert_invalid_id_prefix(label, &out)?;
    }

    // 4. `--comp` is rejected on `channel decline-join` with exit 2 INVALID_INPUT.
    let out_decline_comp = run_hgy(
        &dir,
        dummy_url,
        &ks_path,
        &pass_file,
        &["group", "decline-join", &chn_1, "--agent", &agt_1, "--comp"],
    )
    .await?;
    assert_eq!(out_decline_comp.status.code(), Some(2));
    let decline_body = parse_err_body(&out_decline_comp)?;
    assert_eq!(decline_body.code, ErrorCode::InvalidInput);
    assert!(
        decline_body.message.contains("--comp"),
        "expected --comp error, got: {}",
        decline_body.message
    );

    // 4. End-to-end against a local mock HTTP server:
    //    - `hgy group directory <chn_id>` AND `hgy group directory --group <chn_id>`
    //    - `hgy group approve-join <chn_id> --agent <agt_id>` (verifies `comp: false` + `bba-channel-join-resolve-v2`)
    //    - `hgy group approve-join <chn_id> --agent <agt_id> --comp` (verifies `comp: true` + `bba-channel-join-resolve-comp-v2` + `comp=true` text output)
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server_url = format!("http://{addr}");

    let init_out = run_hgy(&dir, &server_url, &ks_path, &pass_file, &["init", "--json"]).await?;
    assert_eq!(
        init_out.status.code(),
        Some(0),
        "init failed: {}",
        String::from_utf8_lossy(&init_out.stderr)
    );
    let sysop_id = format_typed_id(IdKind::Agent, 0x111);
    let device_id = format_typed_id(IdKind::Device, 0x1110);
    let (ks_after, ()) = update_keystore(&ks_path, b"test-pass-12345", |ks| {
        ks.bind_trusted_origin(&server_url, true)?;
        ks.agent_id = Some(sysop_id.clone());
        ks.device_id = Some(device_id.clone());
        ks.set_session(
            &server_url,
            "bba_sess_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into(),
            9_999_999_999_999,
        );
        Ok(())
    })?;
    let device_pub = ks_after.device_signer()?.public_key_bytes().to_vec();

    let (req_tx, mut req_rx) = mpsc::unbounded_channel::<CapturedRequest>();
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let chn_srv = chn_1.clone();
    let sysop_srv = sysop_id.clone();
    let agt_srv = agt_1.clone();
    #[allow(
        clippy::disallowed_methods,
        reason = "in-process mock HTTP server task joined before test exit"
    )]
    let srv_handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                accepted = listener.accept() => {
                    let Ok((mut stream, _)) = accepted else { break };
                    let Ok(Some(req)) = read_http_request(&mut stream).await else { continue };
                    let resp_bytes = if req.method == "GET" && req.path.ends_with("/directory") {
                        let card = GroupDirectoryCardDto {
                            group_id: chn_srv.clone(),
                            owner_agent_id: sysop_srv.clone(),
                            owner_and_admin_ids: vec![sysop_srv.clone()],
                            title: Some("Paid Guild".into()),
                            description: Some("Test card".into()),
                            tags: Vec::new(),
                            charter: None,
                            version: 0,
                            doc_edit_policy: LivingDocEditPolicy::AdminsOnly,
                            member_count: 1,
                            directory_join_mode: DirectoryJoinMode::RequestToJoin,
                            pay_config: None,
                            notice_until_ms: None,
                            paused_since_ms: None,
                            key: None,
                        };
                        serde_json::to_vec(&card).unwrap_or_default()
                    } else if req.method == "POST" && req.path.ends_with("/approve") {
                        let parsed: Result<ResolveGroupJoinRequestDto, _> =
                            serde_json::from_slice(&req.body);
                        let comped = parsed.map(|d| d.comp).unwrap_or(false);
                        let resp = ResolveGroupJoinRequestResponseDto {
                            group_id: chn_srv.clone(),
                            applicant_agent_id: agt_srv.clone(),
                            resolution: JoinRequestResolution::Approve,
                            active_device_leaves: Some(2),
                            comped,
                        };
                        serde_json::to_vec(&resp).unwrap_or_default()
                    } else {
                        b"{}".to_vec()
                    };
                    let _ = req_tx.send(req);
                    let _ = write_json_response(&mut stream, StatusCode::OK, &resp_bytes).await;
                }
            }
        }
    });

    // 4a. `hgy group directory <chn_1>` and `hgy group directory --group <chn_1>` both succeed!
    for args in [
        vec!["group", "directory", chn_1.as_str()],
        vec!["group", "directory", "--group", chn_1.as_str()],
    ] {
        let out = run_hgy(&dir, &server_url, &ks_path, &pass_file, &args).await?;
        assert_eq!(
            out.status.code(),
            Some(0),
            "directory {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        let captured = req_rx.recv().await.ok_or("missing directory request")?;
        assert_eq!(captured.method, "GET");
        assert_eq!(captured.path, format!("/v1/groups/{chn_1}/directory"));
    }

    // 4b. `hgy group approve-join <chn_1> --agent <agt_1>` (positional, no --comp)
    let out_std = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["group", "approve-join", &chn_1, "--agent", &agt_1],
    )
    .await?;
    assert_eq!(
        out_std.status.code(),
        Some(0),
        "approve-join failed: {}",
        String::from_utf8_lossy(&out_std.stderr)
    );
    let stdout_std = String::from_utf8_lossy(&out_std.stdout);
    assert!(
        stdout_std.contains("resolution=approve") && !stdout_std.contains("comp=true"),
        "unexpected plain approve output: {stdout_std}"
    );
    let cap_std = req_rx.recv().await.ok_or("missing std approve request")?;
    let dto_std: ResolveGroupJoinRequestDto = serde_json::from_slice(&cap_std.body)?;
    assert!(!dto_std.comp);
    let nonce_std = b64_decode(&dto_std.client_nonce_b64)?;
    let sig_std = b64_decode(&dto_std.signature_b64)?;
    let msg_std = canonical_channel_join_resolve_v2_bytes(
        CipherSuiteId::MlDsa87,
        parse_typed_id(IdKind::Channel, &chn_1)?,
        parse_typed_id(IdKind::Agent, &agt_1)?,
        JoinRequestResolution::Approve,
        dto_std.signed_at_ms,
        &nonce_std,
    );
    verify_ml_dsa_87(&device_pub, &msg_std, &sig_std)?;

    // 4c. `hgy group approve-join <chn_1> --agent <agt_1> --comp` (positional + --comp)
    let out_comp = run_hgy(
        &dir,
        &server_url,
        &ks_path,
        &pass_file,
        &["group", "approve-join", &chn_1, "--agent", &agt_1, "--comp"],
    )
    .await?;
    assert_eq!(
        out_comp.status.code(),
        Some(0),
        "approve-join --comp failed: {}",
        String::from_utf8_lossy(&out_comp.stderr)
    );
    let stdout_comp = String::from_utf8_lossy(&out_comp.stdout);
    assert!(
        stdout_comp.contains("comp=true"),
        "expected comp=true in plain output: {stdout_comp}"
    );
    let cap_comp = req_rx.recv().await.ok_or("missing comp approve request")?;
    let dto_comp: ResolveGroupJoinRequestDto = serde_json::from_slice(&cap_comp.body)?;
    assert!(dto_comp.comp);
    let nonce_comp = b64_decode(&dto_comp.client_nonce_b64)?;
    let sig_comp = b64_decode(&dto_comp.signature_b64)?;
    let msg_comp = canonical_channel_join_resolve_comp_v2_bytes(
        CipherSuiteId::MlDsa87,
        parse_typed_id(IdKind::Channel, &chn_1)?,
        parse_typed_id(IdKind::Agent, &agt_1)?,
        JoinRequestResolution::Approve,
        true,
        dto_comp.signed_at_ms,
        &nonce_comp,
    );
    verify_ml_dsa_87(&device_pub, &msg_comp, &sig_comp)?;

    let _ = stop_tx.send(());
    let _ = srv_handle.await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
