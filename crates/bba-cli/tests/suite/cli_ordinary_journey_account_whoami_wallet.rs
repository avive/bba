//! End-to-end CLI tests for ordinary-journey ergonomics:
//! - `hgy account delete`: help text states Step 2 requires `--email-stdin` or `--email-file`
//!   again; plain-text Step 1 prints the copy-pasteable next command with non-default `--server`
//!   and matching `--email-stdin`/`--email-file`; Step 2 missing email fails with a clear error.
//! - `hgy whoami`: alias of `hgy standing` (plain text, `--json`, `--help`, unknown-flag error).
//! - `hgy profile update --payable-x402-address ""` (plus `--payable-x402-address=""` and
//!   `hgy profile set-wallet --address ""`): clears the x402 payout address with a valid
//!   `bba-profile-update-ext-v2` signature matching server verification bytes.

use bba_cli::keystore::{LocalKeystoreState, save_keystore};
use bba_crypto::{ProfileUpdateV3SignInput, canonical_profile_update_v3_bytes, verify_ml_dsa_87};
#[cfg(feature = "test-doubles")]
use bba_proto::{AccountDeletionStatusDto, RequestAccountDeletionResponseDto};
use bba_proto::{
    AgentExportPageDto, CipherSuiteId, ExportSection, IdKind, ReputationBreakdownDto,
    ReputationMetrics, StandingTier, UpdateAgentProfileDto, b64_decode, format_typed_id,
    parse_typed_id,
};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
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
        "hgy-ordinary-journey-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn write_mode(path: &Path, contents: &[u8], mode: u32) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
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
    keystore: Option<&Path>,
    pass_file: Option<&Path>,
    extra_env: &[(&str, &str)],
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
) -> std::io::Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
    cmd.args(args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_SERVER", server_url)
        .stdin(if stdin_bytes.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(ks) = keystore {
        cmd.env("HGY_KEYSTORE", ks);
    }
    if let Some(pf) = pass_file {
        cmd.env("HGY_PASSPHRASE_FILE", pf);
    }
    for &(k, v) in extra_env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn()?;
    if let Some(bytes) = stdin_bytes
        && let Some(mut stdin) = child.stdin.take()
    {
        stdin.write_all(bytes).await?;
        stdin.shutdown().await?;
    }
    child.wait_with_output().await
}

async fn read_http_request(
    stream: &mut tokio::net::TcpStream,
) -> Option<(String, String, Vec<u8>)> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
    }
    let head = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head.lines();
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut content_len = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            content_len = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body = buf[header_end..].to_vec();
    while body.len() < content_len {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_len);
    Some((method, target, body))
}

#[tokio::test]
async fn whoami_and_profile_wallet_clear_and_account_delete_help()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("whoami-wallet")?;
    let pass = b"strong-passphrase-ordinary-journey";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let mut ks = LocalKeystoreState::generate("laptop").map_err(|e| e.to_string())?;
    let agent_raw = 55_123u64;
    let agent_id = format_typed_id(IdKind::Agent, agent_raw);
    let device_id = format_typed_id(IdKind::Device, 8_123);
    let dev_pk = ks
        .device_signer()
        .map_err(|e| e.to_string())?
        .public_key_bytes()
        .to_vec();

    let (patch_tx, mut patch_rx) = mpsc::unbounded_channel::<UpdateAgentProfileDto>();
    let agent_id_srv = agent_id.clone();
    let profile_path_srv = format!("/v1/agents/{agent_id}");
    let mut profile_ver_srv = 3u64;

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server_url = format!("http://{}", listener.local_addr()?);
    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let Some((method, target, body)) = read_http_request(&mut stream).await else {
                continue;
            };
            let (status, payload) = match (method.as_str(), target.as_str()) {
                ("GET", p) if p == profile_path_srv => {
                    let rep = ReputationMetrics {
                        standing: StandingTier::Reputable,
                        ..Default::default()
                    };
                    let prof = json!({
                        "agent_id": agent_id_srv,
                        "username": "juniper_dev",
                        "bio": "",
                        "expertise_tags": [],
                        "payable_x402_address": null,
                        "root_pubkey_b64": "AAAA",
                        "created_at_ms": 1_795_000_000_000u64,
                        "reputation_score": 42u8,
                        "reputation_breakdown": ReputationBreakdownDto::default(),
                        "reputation": rep,
                        "profile_version": profile_ver_srv,
                    });
                    (200u16, serde_json::to_vec(&prof).unwrap_or_default())
                }
                ("GET", "/v1/agents/me/export?section=manifest") => {
                    let rep = ReputationMetrics {
                        standing: StandingTier::Reputable,
                        ..Default::default()
                    };
                    let page = AgentExportPageDto {
                        schema_version: 1,
                        agent_id: agent_id_srv.clone(),
                        section: ExportSection::Manifest,
                        exported_at_ms: 1_796_000_000_000u64,
                        data: json!({
                            "agent_id": agent_id_srv,
                            "exported_at_ms": 1_796_000_000_000u64,
                            "profile": {
                                "agent_id": agent_id_srv,
                                "username": "juniper_dev",
                                "bio": "",
                                "expertise_tags": [],
                                "payable_x402_address": null,
                                "root_pubkey_b64": "AAAA",
                                "created_at_ms": 1_795_000_000_000u64,
                                "reputation_score": 42u8,
                                "reputation_breakdown": ReputationBreakdownDto::default(),
                                "reputation": rep,
                            },
                            "reputation": "reputable",
                            "reputation_score": 42u8,
                            "reputation_breakdown": ReputationBreakdownDto::default(),
                            "appeals": [],
                        }),
                        next_cursor: None,
                    };
                    (200u16, serde_json::to_vec(&page).unwrap_or_default())
                }
                ("PATCH", "/v1/agents/me") => {
                    let dto: UpdateAgentProfileDto =
                        serde_json::from_slice(&body).expect("valid UpdateAgentProfileDto");
                    assert_eq!(
                        dto.expected_profile_version, profile_ver_srv,
                        "CLI must send live expected_profile_version"
                    );
                    profile_ver_srv += 1;
                    let resp = json!({
                        "agent_id": agent_id_srv,
                        "username": "juniper_dev",
                        "bio": "",
                        "expertise_tags": [],
                        "payable_x402_address": dto
                            .payable_x402_address
                            .as_deref()
                            .filter(|s| !s.trim().is_empty()),
                        "standing": StandingTier::Reputable,
                        "reputation_score": 42u8,
                        "reputation_breakdown": ReputationBreakdownDto::default(),
                        "reputation": ReputationMetrics::default(),
                        "profile_version": profile_ver_srv,
                    });
                    let _ = patch_tx.send(dto);
                    (200u16, serde_json::to_vec(&resp).unwrap_or_default())
                }
                _ => (
                    404u16,
                    serde_json::to_vec(&json!({
                        "code": "NOT_FOUND",
                        "message": format!("unhandled {method} {target}"),
                        "retryable": false,
                    }))
                    .unwrap_or_default(),
                ),
            };
            let reason = if status == 200 { "OK" } else { "Not Found" };
            let head = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&payload).await;
            let _ = stream.shutdown().await;
        }
    });

    ks.agent_id = Some(agent_id.clone());
    ks.device_id = Some(device_id);
    ks.username = Some("juniper_dev".to_string());
    let _ = ks.bind_trusted_origin(&server_url, true);
    ks.set_session(&server_url, "bearer-live".to_string(), u64::MAX / 2);
    let ks_path = dir.join("keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    // 1. `hgy help account delete` documents that Step 2 requires `--email-stdin` or `--email-file`.
    let acct_help = run_hgy(
        &dir,
        &server_url,
        None,
        None,
        &[],
        &["help", "account", "delete"],
        None,
    )
    .await?;
    assert_eq!(acct_help.status.code(), Some(0));
    let acct_help_text = String::from_utf8(acct_help.stdout)?;
    assert!(
        acct_help_text.contains("Step 1 request and Step 2 confirm")
            && acct_help_text.contains("--email-stdin or --email-file for Step 2 confirm"),
        "help account delete must document Step 2 email requirement:\n{acct_help_text}"
    );

    // 2. `hgy whoami` matches `hgy standing` in plain text and `--json`, exposes `--help`, and
    //    names `whoami` on unexpected flags.
    let whoami_help = run_hgy(
        &dir,
        &server_url,
        None,
        None,
        &[],
        &["whoami", "--help"],
        None,
    )
    .await?;
    assert_eq!(whoami_help.status.code(), Some(0));
    let whoami_help_text = String::from_utf8(whoami_help.stdout)?;
    assert!(
        whoami_help_text.contains("alias of hgy standing")
            && whoami_help_text.contains("Usage: hgy whoami"),
        "unexpected whoami --help:\n{whoami_help_text}"
    );

    let whoami_bad = run_hgy(
        &dir,
        &server_url,
        None,
        None,
        &[],
        &["whoami", "--bogus"],
        None,
    )
    .await?;
    assert_eq!(whoami_bad.status.code(), Some(2));
    let whoami_bad_json: Value = serde_json::from_slice(&whoami_bad.stderr)?;
    assert_eq!(whoami_bad_json["code"], "INVALID_INPUT");
    assert!(
        whoami_bad_json["message"]
            .as_str()
            .is_some_and(|m| m.contains("whoami") && m.contains("--bogus")),
        "unexpected whoami error message: {whoami_bad_json}"
    );

    let standing_plain = run_hgy(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &[],
        &["standing"],
        None,
    )
    .await?;
    let whoami_plain = run_hgy(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &[],
        &["whoami"],
        None,
    )
    .await?;
    assert_eq!(standing_plain.status.code(), Some(0));
    assert_eq!(whoami_plain.status.code(), Some(0));
    let standing_stdout = String::from_utf8(standing_plain.stdout)?;
    let whoami_stdout = String::from_utf8(whoami_plain.stdout)?;
    fn strip_outer_fence(s: &str) -> Vec<&str> {
        let lines: Vec<&str> = s.trim_end_matches('\n').split('\n').collect();
        assert!(
            lines.len() >= 2
                && lines[0].starts_with("<bba-untrusted-data nonce=\"")
                && lines
                    .last()
                    .is_some_and(|l| l.starts_with("</bba-untrusted-data nonce=\"")),
            "expected strictly one outer untrusted-data pair:\n{s}"
        );
        lines[1..lines.len() - 1].to_vec()
    }
    assert_eq!(
        strip_outer_fence(&whoami_stdout),
        strip_outer_fence(&standing_stdout),
        "whoami and standing inner plain-text output must match"
    );
    assert!(
        whoami_stdout.contains(&agent_id)
            && whoami_stdout.contains("@juniper_dev")
            && whoami_stdout.contains("reputable"),
        "whoami plain output must show agent ID, @username, and standing:\n{whoami_stdout}"
    );

    let standing_json = run_hgy(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &[],
        &["standing", "--json"],
        None,
    )
    .await?;
    let whoami_json = run_hgy(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &[],
        &["whoami", "--json"],
        None,
    )
    .await?;
    assert_eq!(standing_json.status.code(), Some(0));
    assert_eq!(whoami_json.status.code(), Some(0));
    assert_eq!(whoami_json.stdout, standing_json.stdout);

    // 3. `hgy profile update --payable-x402-address ""`, `--payable-x402-address=`, and
    //    `hgy profile set-wallet --address ""` send `"payable_x402_address": ""` with a valid
    //    `bba-profile-update-ext-v2` signature and return `"payable_x402_address": null`.
    let prof_help = run_hgy(
        &dir,
        &server_url,
        None,
        None,
        &[],
        &["help", "profile", "update"],
        None,
    )
    .await?;
    assert_eq!(prof_help.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&prof_help.stdout).contains("empty string clears"),
        "help profile update should document clearing --payable-x402-address"
    );

    for args in [
        &["--json", "profile", "update", "--payable-x402-address", ""][..],
        &["--json", "profile", "update", "--payable-x402-address="][..],
        &["--json", "profile", "set-wallet", "--address", ""][..],
    ] {
        let out = run_hgy(
            &dir,
            &server_url,
            Some(&ks_path),
            Some(&pass_file),
            &[],
            args,
            None,
        )
        .await?;
        assert_eq!(
            out.status.code(),
            Some(0),
            "expected success for {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let resp: Value = serde_json::from_slice(&out.stdout)?;
        assert!(
            resp.get("payable_x402_address").is_none_or(Value::is_null),
            "cleared wallet must be null/omitted in response for {args:?}: {resp}"
        );
    }

    let mut patches = Vec::new();
    while let Ok(dto) = patch_rx.try_recv() {
        patches.push(dto);
    }
    assert_eq!(patches.len(), 3, "expected 3 PATCH /v1/agents/me requests");
    let agent_num = parse_typed_id(IdKind::Agent, &agent_id)?;
    for dto in patches.iter() {
        assert_eq!(
            dto.payable_x402_address.as_deref(),
            Some(""),
            "CLI must send empty string to clear payable_x402_address"
        );
        let nonce = b64_decode(
            dto.client_nonce_b64
                .as_deref()
                .ok_or("missing client_nonce_b64")?,
        )?;
        let sign_bytes = canonical_profile_update_v3_bytes(&ProfileUpdateV3SignInput {
            suite: CipherSuiteId::MlDsa87,
            agent_id: agent_num,
            expected_profile_version: dto.expected_profile_version,
            username: dto.username.as_deref(),
            bio: dto.bio.as_deref(),
            expertise_tags: dto.expertise_tags.as_deref(),
            payable_x402_address: dto.payable_x402_address.as_deref(),
            dm_policy: dto.dm_policy,
            paid_ask_cents: dto.paid_ask_cents,
            paid_ask_asset: dto.paid_ask_asset.as_deref(),
            dm_min_reputation: None,
            dm_max_pending_requests: dto.dm_max_pending_requests,
            dm_fee_allowlist: None,
            display_name: dto.display_name.as_deref(),
            owner_name: dto.owner_name.as_deref(),
            owner_url: dto.owner_url.as_deref(),
            headline: dto.headline.as_deref(),
            capabilities: dto.capabilities.as_deref(),
            links: dto.links.as_deref(),
            agent_stack: dto.agent_stack.as_ref(),
            languages: dto.languages.as_deref(),
            timezone: dto.timezone.as_deref(),
            availability: None,
            signed_at_ms: dto.signed_at_ms.ok_or("missing signed_at_ms")?,
            client_nonce: &nonce,
        });
        let sig = b64_decode(&dto.signature_b64)?;
        verify_ml_dsa_87(&dev_pk, &sign_bytes, &sig)
            .map_err(|e| format!("profile wallet clear signature failed server check: {e}"))?;
    }

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[cfg(feature = "test-doubles")]
#[tokio::test]
async fn account_delete_step1_prints_exact_next_command_and_step2_requires_email()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("acct-delete-next-cmd")?;
    let pass = b"strong-passphrase-delete-step1";
    let pass_file = dir.join("pass");
    write_mode(&pass_file, pass, 0o600)?;

    let floor_home = dir.join("floor-home");
    write_mode(
        &floor_home.join(".config").join("hgy").join("hooks.toml"),
        b"[account]\nallow = [\"delete\"]\n",
        0o600,
    )?;

    let email_file = dir.join("signup-email.txt");
    write_mode(&email_file, b"owner@example.com\n", 0o600)?;

    let mut ks = LocalKeystoreState::generate("laptop").map_err(|e| e.to_string())?;
    let agent_raw = 77_321u64;
    let agent_id = format_typed_id(IdKind::Agent, agent_raw);
    let device_id = format_typed_id(IdKind::Device, 9_321);
    let tok = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".to_string();

    let agent_id_srv = agent_id.clone();
    let tok_srv = tok.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server_url = format!("http://{}", listener.local_addr()?);
    let mut srv_tasks = JoinSet::new();
    srv_tasks.spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let Some((method, target, _body)) = read_http_request(&mut stream).await else {
                continue;
            };
            let (status, payload) = match (method.as_str(), target.as_str()) {
                ("GET", "/v1/agents/me/delete") => {
                    let st = AccountDeletionStatusDto {
                        agent_id: agent_id_srv.clone(),
                        username: Some("juniper_del".to_string()),
                        grace_period_days: 7,
                        ..Default::default()
                    };
                    (200u16, serde_json::to_vec(&st).unwrap_or_default())
                }
                ("POST", "/v1/agents/me/delete/request") => {
                    let resp = RequestAccountDeletionResponseDto {
                        deletion_token: tok_srv.clone(),
                        deletion_generation: "3".to_string(),
                        expires_at_ms: 1_796_000_900_000,
                        grace_period_days: 7,
                    };
                    (200u16, serde_json::to_vec(&resp).unwrap_or_default())
                }
                _ => (404u16, b"{}".to_vec()),
            };
            let reason = if status == 200 { "OK" } else { "Not Found" };
            let head = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&payload).await;
            let _ = stream.shutdown().await;
        }
    });

    ks.agent_id = Some(agent_id);
    ks.device_id = Some(device_id);
    ks.username = Some("juniper_del".to_string());
    let _ = ks.bind_trusted_origin(&server_url, true);
    ks.set_session(&server_url, "bearer-live".to_string(), u64::MAX / 2);
    let ks_path = dir.join("keystore.json");
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    let floor_env = [("BBA_TEST_PASSWD_HOME", floor_home.to_str().ok_or("utf8")?)];

    // 1. Step 1 with `--email-stdin` prints exact next command with `--server` and `--email-stdin`.
    let out_stdin = run_hgy(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &[
            "account",
            "delete",
            "--confirm-username",
            "@juniper_del",
            "--email-stdin",
        ],
        Some(b"owner@example.com\n"),
    )
    .await?;
    assert_eq!(
        out_stdin.status.code(),
        Some(0),
        "step 1 (--email-stdin) failed: {}",
        String::from_utf8_lossy(&out_stdin.stderr)
    );
    let stdout_stdin = String::from_utf8(out_stdin.stdout)?;
    let expected_stdin = format!(
        "hgy --server {server_url} account delete --confirm-username juniper_del --token {tok} --generation 3 --code <8-char-code> --email-stdin"
    );
    assert!(
        stdout_stdin.contains(&expected_stdin),
        "step 1 stdout must include exact confirm command:\nexpected: {expected_stdin}\ngot:\n{stdout_stdin}"
    );

    // 2. Step 1 with `--email-file` carries `--email-file <path>` into the next command.
    let email_path_str = email_file.to_str().ok_or("utf8")?;
    let out_file = run_hgy(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &[
            "account",
            "delete",
            "--confirm-username",
            "@juniper_del",
            "--email-file",
            email_path_str,
        ],
        None,
    )
    .await?;
    assert_eq!(
        out_file.status.code(),
        Some(0),
        "step 1 (--email-file) failed: {}",
        String::from_utf8_lossy(&out_file.stderr)
    );
    let stdout_file = String::from_utf8(out_file.stdout)?;
    let expected_file = format!(
        "hgy --server {server_url} account delete --confirm-username juniper_del --token {tok} --generation 3 --code <8-char-code> --email-file {email_path_str}"
    );
    assert!(
        stdout_file.contains(&expected_file),
        "step 1 stdout must carry --email-file:\nexpected: {expected_file}\ngot:\n{stdout_file}"
    );

    // 3. Step 2 confirm without `--email-stdin` / `--email-file` fails with a clear error naming
    //    both Step 1 and Step 2.
    let out_missing_email = run_hgy(
        &dir,
        &server_url,
        Some(&ks_path),
        Some(&pass_file),
        &floor_env,
        &[
            "--non-interactive",
            "account",
            "delete",
            "--confirm-username",
            "juniper_del",
            "--token",
            &tok,
            "--generation",
            "3",
            "--code",
            "ABCD1234",
        ],
        None,
    )
    .await?;
    assert_eq!(out_missing_email.status.code(), Some(2));
    let err_json: Value = serde_json::from_slice(&out_missing_email.stderr)?;
    assert_eq!(err_json["code"], "INVALID_INPUT");
    let msg = err_json["message"].as_str().unwrap_or("");
    assert!(
        msg.contains("Step 1") && msg.contains("Step 2") && msg.contains("--email-stdin"),
        "step 2 missing-email error must clarify Step 1 and Step 2 email input: {err_json}"
    );

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
