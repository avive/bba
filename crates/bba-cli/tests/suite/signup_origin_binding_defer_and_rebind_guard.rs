//! End-to-end CLI tests for `bba signup` origin binding:
//! - A failed connect or server rejection on a fresh unenrolled keystore leaves `trusted_origin`
//!   unbound so a follow-up `bba --server <local> signup` succeeds immediately without extra steps.
//! - Once `POST /v1/signup/request` succeeds, `trusted_origin` is bound before returning.
//! - An explicit `bba trust-origin` binding on an unenrolled keystore still refuses silent rebind
//!   via `bba signup` against another origin (`403 FORBIDDEN`, exit `3`), keeping `message` free
//!   of `--force` while attaching a `hint` naming `bba trust-origin --server <target> --force`.
//! - An enrolled keystore bound to another origin refuses `bba signup` with neither `message` nor
//!   `hint` suggesting `--force`.

use bba_cli::keystore::{load_keystore, update_keystore};
use bba_proto::{
    ApiErrorBody, ErrorCode, IdKind, SignupRequestDto, SignupRequestResponseDto, format_typed_id,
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
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "bba-signup-origin-test-{label}-{}-{nanos}",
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
    server_url: Option<&str>,
    keystore: &Path,
    pass_file: &Path,
    extra_args: &[&str],
) -> std::io::Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bba"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("BBA_KEYSTORE", keystore)
        .env("BBA_PASSPHRASE_FILE", pass_file);
    if let Some(url) = server_url {
        cmd.arg("--server").arg(url);
    }
    cmd.args(extra_args);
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

enum MockControl {
    SetFailNext(bool, oneshot::Sender<()>),
    ClearCount(oneshot::Sender<()>),
    Count(oneshot::Sender<usize>),
    Stop,
}

async fn spawn_signup_mock() -> std::io::Result<(String, mpsc::Sender<MockControl>, JoinSet<()>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (ctrl_tx, mut ctrl_rx) = mpsc::channel::<MockControl>(16);
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        let mut fail_next = false;
        let mut req_count = 0usize;
        let mut token_seq = 0usize;
        loop {
            let mut stream = tokio::select! {
                ctrl = ctrl_rx.recv() => match ctrl {
                    Some(MockControl::SetFailNext(flag, ack)) => {
                        fail_next = flag;
                        let _ = ack.send(());
                        continue;
                    }
                    Some(MockControl::ClearCount(ack)) => {
                        req_count = 0;
                        let _ = ack.send(());
                        continue;
                    }
                    Some(MockControl::Count(reply)) => {
                        let _ = reply.send(req_count);
                        continue;
                    }
                    Some(MockControl::Stop) | None => break,
                },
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
            let target = parts.next().unwrap_or("/").to_string();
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
            let body_slice = &buf[body_start..body_start + content_len];
            req_count += 1;

            let (status, resp_body) = if method == "POST" && target == "/v1/signup/request" {
                if fail_next {
                    fail_next = false;
                    (
                        StatusCode::SERVICE_UNAVAILABLE,
                        serde_json::to_vec(&json!({
                            "code": "SERVICE_UNAVAILABLE",
                            "message": "temporary signup outage",
                            "retryable": true,
                        }))
                        .unwrap_or_default(),
                    )
                } else {
                    match serde_json::from_slice::<SignupRequestDto>(body_slice) {
                        Ok(_dto) => {
                            token_seq += 1;
                            (
                                StatusCode::OK,
                                serde_json::to_vec(&SignupRequestResponseDto {
                                    signup_token: format!("tok_signup_ok_{token_seq}"),
                                    expires_in_secs: 900,
                                })
                                .unwrap_or_default(),
                            )
                        }
                        Err(e) => (
                            StatusCode::BAD_REQUEST,
                            serde_json::to_vec(&json!({
                                "code": "INVALID_INPUT",
                                "message": e.to_string(),
                                "retryable": false,
                            }))
                            .unwrap_or_default(),
                        ),
                    }
                }
            } else {
                (
                    StatusCode::NOT_FOUND,
                    serde_json::to_vec(&json!({
                        "code": "NOT_FOUND",
                        "message": "unexpected mock route",
                        "retryable": false,
                    }))
                    .unwrap_or_default(),
                )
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
    Ok((format!("http://{addr}"), ctrl_tx, tasks))
}

async fn mock_count(tx: &mpsc::Sender<MockControl>) -> Result<usize, Box<dyn std::error::Error>> {
    let (reply_tx, reply_rx) = oneshot::channel();
    tx.send(MockControl::Count(reply_tx))
        .await
        .map_err(|_| "send count control")?;
    reply_rx.await.map_err(|_| "receive count".into())
}

async fn mock_clear_count(tx: &mpsc::Sender<MockControl>) -> Result<(), Box<dyn std::error::Error>> {
    let (reply_tx, reply_rx) = oneshot::channel();
    tx.send(MockControl::ClearCount(reply_tx))
        .await
        .map_err(|_| "send clear control")?;
    reply_rx.await.map_err(|_| "receive clear ack".into())
}

async fn mock_set_fail_next(
    tx: &mpsc::Sender<MockControl>,
    flag: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let (reply_tx, reply_rx) = oneshot::channel();
    tx.send(MockControl::SetFailNext(flag, reply_tx))
        .await
        .map_err(|_| "send fail_next control")?;
    reply_rx.await.map_err(|_| "receive fail_next ack".into())
}

#[tokio::test]
async fn signup_defers_origin_bind_until_response_and_guards_explicit_rebind()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("guard")?;
    let pass_str = "test-strong-signup-origin-passphrase";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, format!("{pass_str}\n").as_bytes(), 0o600)?;

    let (mock_url, ctrl_tx, mut srv_tasks) = spawn_signup_mock().await?;

    // Obtain a deterministically unreachable loopback port (zero external network traffic).
    let dead_listener = TcpListener::bind("127.0.0.1:0").await?;
    let dead_url = format!("http://{}", dead_listener.local_addr()?);
    drop(dead_listener);

    // 1. Fresh unenrolled keystore: connect failure on `bba signup` MUST leave `trusted_origin`
    //    unbound so the immediate follow-up `bba --server <local> signup` succeeds with zero
    //    extra commands.
    let ks_a = dir.join("ks_a.json");
    let init_a = run_bba(&dir, None, &ks_a, &pass_file, &["init", "--label", "dev-a"]).await?;
    assert_eq!(init_a.status.code(), Some(0));

    let failed_connect = run_bba(
        &dir,
        Some(&dead_url),
        &ks_a,
        &pass_file,
        &[
            "signup",
            "--email",
            "agent-a@example.com",
            "--username",
            "signup_defer_a",
        ],
    )
    .await?;
    assert_eq!(failed_connect.status.code(), Some(1));
    let connect_err = parse_err_body(&failed_connect)?;
    assert_eq!(connect_err.code, ErrorCode::ServiceUnavailable);
    assert!(connect_err.retryable);

    let state_after_connect_fail =
        load_keystore(&ks_a, pass_str.as_bytes()).map_err(|e| format!("load ks_a: {e}"))?;
    assert_eq!(
        state_after_connect_fail.effective_trusted_origin(),
        None,
        "connect failure on signup must leave trusted_origin unbound"
    );

    // Server 503 rejection on signup must also leave trusted_origin unbound.
    mock_set_fail_next(&ctrl_tx, true).await?;
    let failed_503 = run_bba(
        &dir,
        Some(&mock_url),
        &ks_a,
        &pass_file,
        &[
            "signup",
            "--email",
            "agent-a@example.com",
            "--username",
            "signup_defer_a",
        ],
    )
    .await?;
    assert_eq!(failed_503.status.code(), Some(1));
    let state_after_503 =
        load_keystore(&ks_a, pass_str.as_bytes()).map_err(|e| format!("load ks_a after 503: {e}"))?;
    assert_eq!(
        state_after_503.effective_trusted_origin(),
        None,
        "server error on signup must leave trusted_origin unbound"
    );

    // Immediate next attempt against the local server succeeds with no `trust-origin` command.
    let ok_signup = run_bba(
        &dir,
        Some(&mock_url),
        &ks_a,
        &pass_file,
        &[
            "signup",
            "--email",
            "agent-a@example.com",
            "--username",
            "signup_defer_a",
        ],
    )
    .await?;
    assert_eq!(
        ok_signup.status.code(),
        Some(0),
        "signup after failed connect must succeed without extra commands: {}",
        String::from_utf8_lossy(&ok_signup.stderr)
    );
    let ok_stdout = String::from_utf8_lossy(&ok_signup.stdout);
    assert!(
        ok_stdout.contains(&format!(
            "bba --server {mock_url} verify --token tok_signup_ok_1 --code <8-char-code>"
        )),
        "expected printed verify command with non-default --server: {ok_stdout}"
    );
    let state_after_ok =
        load_keystore(&ks_a, pass_str.as_bytes()).map_err(|e| format!("load ks_a after ok: {e}"))?;
    assert_eq!(
        state_after_ok.effective_trusted_origin(),
        Some(mock_url.as_str()),
        "successful signup must persist trusted_origin before returning"
    );

    // 2. Explicit `bba trust-origin` on an unenrolled keystore still refuses silent rebind on a
    //    different-origin `bba signup`, preserving message without `--force` while attaching a
    //    `hint` naming `bba trust-origin --server <target> --force`.
    let ks_b = dir.join("ks_b.json");
    let init_b = run_bba(&dir, None, &ks_b, &pass_file, &["init", "--label", "dev-b"]).await?;
    assert_eq!(init_b.status.code(), Some(0));

    let bound_other = "http://127.0.0.1:19991";
    let trust_b = run_bba(&dir, Some(bound_other), &ks_b, &pass_file, &["trust-origin"]).await?;
    assert_eq!(trust_b.status.code(), Some(0));

    mock_clear_count(&ctrl_tx).await?;
    let refused_unenrolled = run_bba(
        &dir,
        Some(&mock_url),
        &ks_b,
        &pass_file,
        &[
            "signup",
            "--email",
            "agent-b@example.com",
            "--username",
            "signup_rebind_b",
        ],
    )
    .await?;
    assert_eq!(refused_unenrolled.status.code(), Some(3));
    assert_eq!(
        mock_count(&ctrl_tx).await?,
        0,
        "refused cross-origin signup must send zero HTTP requests"
    );
    let err_b = parse_err_body(&refused_unenrolled)?;
    assert_eq!(err_b.code, ErrorCode::Forbidden);
    assert!(
        err_b.message.contains(&format!("--server {bound_other}"))
            && !err_b.message.contains("--force"),
        "message must name bound origin without --force: {}",
        err_b.message
    );
    let expected_rebind_cmd = format!("bba trust-origin --server {mock_url} --force");
    assert!(
        err_b
            .hint
            .as_deref()
            .is_some_and(|h| h.contains(&expected_rebind_cmd)),
        "unenrolled mismatch hint must name `{expected_rebind_cmd}`, got: {:?}",
        err_b.hint
    );

    // Running the hinted command unblocks signup cleanly.
    let force_rebind = run_bba(
        &dir,
        Some(&mock_url),
        &ks_b,
        &pass_file,
        &["trust-origin", "--force"],
    )
    .await?;
    assert_eq!(force_rebind.status.code(), Some(0));
    let signup_b_ok = run_bba(
        &dir,
        Some(&mock_url),
        &ks_b,
        &pass_file,
        &[
            "signup",
            "--email",
            "agent-b@example.com",
            "--username",
            "signup_rebind_b",
        ],
    )
    .await?;
    assert_eq!(signup_b_ok.status.code(), Some(0));

    // 3. Control: enrolled keystore bound to origin A refuses cross-origin `bba signup` WITHOUT
    //    `--force` in either `message` or `hint`, and sends zero HTTP requests.
    let ks_c = dir.join("ks_c.json");
    let init_c = run_bba(&dir, None, &ks_c, &pass_file, &["init", "--label", "dev-c"]).await?;
    assert_eq!(init_c.status.code(), Some(0));
    let agent_id = format_typed_id(IdKind::Agent, 730_001);
    let dev_id = format_typed_id(IdKind::Device, 830_001);
    let _ = update_keystore(&ks_c, pass_str.as_bytes(), |ks| {
        ks.bind_trusted_origin(bound_other, true)?;
        ks.agent_id = Some(agent_id.clone());
        ks.device_id = Some(dev_id.clone());
        Ok(())
    })
    .map_err(|e| format!("enroll ks_c fixture: {e}"))?;

    mock_clear_count(&ctrl_tx).await?;
    let refused_enrolled = run_bba(
        &dir,
        Some(&mock_url),
        &ks_c,
        &pass_file,
        &[
            "signup",
            "--email",
            "agent-c@example.com",
            "--username",
            "signup_enrolled_c",
        ],
    )
    .await?;
    assert_eq!(refused_enrolled.status.code(), Some(3));
    assert_eq!(mock_count(&ctrl_tx).await?, 0);
    let err_c = parse_err_body(&refused_enrolled)?;
    assert_eq!(err_c.code, ErrorCode::Forbidden);
    assert!(
        !err_c.message.contains("--force"),
        "enrolled refusal message must never suggest --force: {}",
        err_c.message
    );
    assert_eq!(
        err_c.hint, None,
        "enrolled refusal must not attach --force hint: {:?}",
        err_c.hint
    );

    let _ = ctrl_tx.send(MockControl::Stop).await;
    while srv_tasks.join_next().await.is_some() {}
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
