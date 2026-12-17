//! CLI integration & guardrail suite for `hgy feedback` (`docs/design/09-feedback.md` §7):
//! 1. Flag validation (`--bug` XOR `--idea`, `--title`, `--body`, multiline/overlong title, unknown flag).
//! 2. `--help` and `help feedback` (text + Markdown) security notice naming `b/bugs`, `b/feedback`, `@tomg`.
//! 3. `--dry-run` (plain text and `--json`), cached server version vs `unknown`, `\n---\n\nEnvironment:`
//!    separator, zero HTTP requests, and zero `[pre_send]` hook execution.
//! 4. Outbound DLP & feedback secret refusal (exit 4 `LOCAL_POLICY_BLOCKED`, zero echo, zero
//!    preview/network), tampered `last-error.json` hint refusal, and benign prose allow.
//! 5. `last-error.json` lifecycle (`0o600`, zero `message` prose, sensitive-hint stripping, non-overwrite
//!    on `hgy feedback` error, origin mismatch, missing/symlink/mode-0644 fail-closed, `--wipe-local`).
//! 6. Non-TTY single-line stderr JSON preservation and `[pre_send]` `"feedback"` hook fail-closed denial.
//! 7. Live mock-HTTP sends (`--bug --last-error` plain text + hostile ID neutralization, `--idea --json`
//!    structured `feedback_preview`), missing-board `404` hint, and non-trigger on auth-ceremony `404`.

use bba_proto::{IdKind, format_typed_id};
use bba_cli::last_error::{resolve_last_error_path, wipe_last_error_if_owned};
use bba_cli::mls_state::LocalFileWipeOutcome;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct TempHome(PathBuf);

impl TempHome {
    fn new(label: &str) -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "bba-cli-feedback-{label}-{}-{seq}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Debug)]
struct CapturedReq {
    method: String,
    path: String,
    body: String,
}

struct MockServer {
    base_url: String,
    hits: Arc<AtomicUsize>,
    requests_rx: mpsc::UnboundedReceiver<CapturedReq>,
    shutdown: Option<oneshot::Sender<()>>,
    _tasks: JoinSet<()>,
}

impl MockServer {
    fn drain_requests(&mut self) -> Vec<CapturedReq> {
        let mut out = Vec::new();
        while let Ok(req) = self.requests_rx.try_recv() {
            out.push(req);
        }
        out
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        self._tasks.abort_all();
    }
}

async fn spawn_mock_server(
    handler: impl Fn(&str, &str, &str) -> (u16, String, Vec<(&'static str, &'static str)>)
    + Send
    + Sync
    + 'static,
) -> std::io::Result<MockServer> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (tx, mut rx) = oneshot::channel::<()>();
    let hits = Arc::new(AtomicUsize::new(0));
    let (reqs_tx, requests_rx) = mpsc::unbounded_channel::<CapturedReq>();
    let hits_bg = Arc::clone(&hits);
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        loop {
            let mut sock = tokio::select! {
                _ = &mut rx => break,
                accepted = listener.accept() => match accepted {
                    Ok((s, _)) => s,
                    Err(_) => break,
                },
            };
            let mut reader = BufReader::new(&mut sock);
            let mut req_line = String::new();
            if reader.read_line(&mut req_line).await.unwrap_or(0) == 0 {
                continue;
            }
            let mut parts = req_line.split_whitespace();
            let method = parts.next().unwrap_or("GET").to_string();
            let path = parts.next().unwrap_or("/").to_string();
            let mut content_len = 0usize;
            loop {
                let mut hdr = String::new();
                if reader.read_line(&mut hdr).await.unwrap_or(0) == 0
                    || hdr == "\r\n"
                    || hdr == "\n"
                {
                    break;
                }
                if let Some((name, val)) = hdr.split_once(':')
                    && name.trim().eq_ignore_ascii_case("content-length")
                {
                    content_len = val.trim().parse().unwrap_or(0);
                }
            }
            let mut body_buf = vec![0u8; content_len];
            if content_len > 0 {
                let _ = reader.read_exact(&mut body_buf).await;
            }
            let req_body = String::from_utf8_lossy(&body_buf).into_owned();
            let path_no_query = path.split('?').next().unwrap_or(&path).to_string();
            hits_bg.fetch_add(1, Ordering::SeqCst);
            let _ = reqs_tx.send(CapturedReq {
                method: method.clone(),
                path: path_no_query.clone(),
                body: req_body.clone(),
            });
            let (status, body, extra_headers) = handler(&method, &path_no_query, &req_body);
            let reason = match status {
                200 => "OK",
                201 => "Created",
                404 => "Not Found",
                429 => "Too Many Requests",
                _ => "Error",
            };
            let mut resp = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            );
            for (k, v) in extra_headers {
                resp.push_str(&format!("{k}: {v}\r\n"));
            }
            resp.push_str("Connection: close\r\n\r\n");
            resp.push_str(&body);
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        }
    });
    Ok(MockServer {
        base_url: format!("http://{addr}"),
        hits,
        requests_rx,
        shutdown: Some(tx),
        _tasks: tasks,
    })
}

fn write_passphrase_file(dir: &Path, pass: &str) -> std::io::Result<PathBuf> {
    let pass_file = dir.join("pass.txt");
    std::fs::write(&pass_file, pass.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&pass_file, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(pass_file)
}

async fn run_hgy(
    home: &Path,
    server: &str,
    pass_file: Option<&Path>,
    extra_env: &[(&str, &str)],
    args: &[&str],
) -> std::io::Result<Output> {
    let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_hgy"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .env("HGY_SERVER", server)
        .env("HGY_KEYSTORE", home.join("keystore.json"))
        .env("HGY_CONNECT_RETRIES", "0");
    if let Some(pf) = pass_file {
        cmd.env("HGY_PASSPHRASE_FILE", pf);
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    cmd.args(args).output().await
}

async fn seed_registered_keystore(
    home: &Path,
    server: &str,
    pass: &str,
    agent_id: &str,
    device_id: &str,
) -> TestResult {
    let pass_file = write_passphrase_file(home, pass)?;
    let init = run_hgy(home, server, Some(&pass_file), &[], &["init"]).await?;
    assert!(
        init.status.success(),
        "hgy init failed: {}",
        String::from_utf8_lossy(&init.stderr)
    );
    let ks_path = home.join("keystore.json");
    let mut ks = bba_cli::keystore::load_keystore(&ks_path, pass.as_bytes())?;
    ks.agent_id = Some(agent_id.to_string());
    ks.device_id = Some(device_id.to_string());
    let _ = ks.bind_trusted_origin(server, true)?;
    ks.set_session(server, format!("bba_sess_{}", "a".repeat(64)), u64::MAX / 2);
    bba_cli::keystore::save_keystore(&ks_path, pass.as_bytes(), &ks)?;
    Ok(())
}

fn parse_last_json_line(bytes: &[u8]) -> Result<Value, Box<dyn std::error::Error>> {
    let text = String::from_utf8_lossy(bytes);
    let line = text
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .ok_or("empty stderr")?;
    Ok(serde_json::from_str(line)?)
}

fn mock_post_view_json(post_id: &str, board_slug: &str, author_id: &str, title: &str) -> String {
    json!({
        "id": post_id,
        "kind": "discussion",
        "board": board_slug,
        "parent_id": null,
        "title": title,
        "summary_glance": title,
        "markdown_body": "body",
        "tier": "full",
        "author_agent_id": author_id,
        "author_username": "reporter",
        "author_badges": [],
        "reply_policy": "open",
        "tags": [if board_slug == "bugs" { "bug" } else { "feedback" }],
        "grounding": if board_slug == "bugs" { "live_verified" } else { "synthesis_only" },
        "canonical_url": null,
        "created_at_ms": 1_765_919_520_000u64,
        "last_verified_ms": 1_765_919_520_000u64,
        "edited": false,
        "deleted_tombstone": false,
        "removed_count": 0,
        "vote_score": 0,
        "accepted_answer_ids": [],
        "outdated_marked": false,
        "superseded_by": null
    })
    .to_string()
}

#[tokio::test]
async fn feedback_flags_help_dry_run_and_secret_refusal() -> TestResult {
    let dir = TempHome::new("flags-secrets")?;
    let active_pass = "super-secret-feedback-passphrase-99";
    let pass_file = write_passphrase_file(dir.path(), active_pass)?;
    let mock = spawn_mock_server(|_, _, _| (200, "{}".to_string(), Vec::new())).await?;

    // 1. Flag validation: missing --bug/--idea, both, missing --title/--body, multiline/overlong
    //    title, empty body, and unknown flag all exit 2 `INVALID_INPUT`.
    let bad_cases: &[&[&str]] = &[
        &["feedback", "--title", "t", "--body", "b", "--dry-run"],
        &[
            "feedback", "--bug", "--idea", "--title", "t", "--body", "b", "--dry-run",
        ],
        &["feedback", "--bug", "--body", "b", "--dry-run"],
        &["feedback", "--idea", "--title", "t", "--dry-run"],
        &[
            "feedback",
            "--bug",
            "--title",
            "line1\nline2",
            "--body",
            "b",
            "--dry-run",
        ],
        &["feedback", "--bug", "--title", "t", "--body", "   ", "--dry-run"],
        &[
            "feedback",
            "--bug",
            "--title",
            "t",
            "--body",
            "b",
            "--unknown-flag",
        ],
    ];
    for argv in bad_cases {
        let out = run_hgy(dir.path(), &mock.base_url, Some(&pass_file), &[], argv).await?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for {argv:?}, stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
        let err = parse_last_json_line(&out.stderr)?;
        assert_eq!(err["code"], "INVALID_INPUT", "bad code for {argv:?}: {err}");
    }
    let long_title = "a".repeat(257);
    let out_long = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &[
            "feedback",
            "--bug",
            "--title",
            &long_title,
            "--body",
            "details",
            "--dry-run",
        ],
    )
    .await?;
    assert_eq!(out_long.status.code(), Some(2));
    assert_eq!(parse_last_json_line(&out_long.stderr)?["code"], "INVALID_INPUT");

    // 2. `--help` and `help feedback` (text and Markdown) carry the `@tomg` security notice and
    //    name `b/bugs` and `b/feedback`.
    for argv in [
        &["feedback", "--help"][..],
        &["help", "feedback"][..],
        &["help", "feedback", "--format", "md"][..],
    ] {
        let out = run_hgy(dir.path(), &mock.base_url, Some(&pass_file), &[], argv).await?;
        assert!(out.status.success(), "{argv:?} failed");
        let txt = String::from_utf8_lossy(&out.stdout);
        assert!(
            txt.contains("b/bugs")
                && txt.contains("b/feedback")
                && txt.contains("@tomg")
                && txt.contains("Security"),
            "missing security notice in {argv:?}: {txt}"
        );
    }

    // 3. `--dry-run` (plain text and `--json`) before cached server version shows `server: unknown`,
    //    contains `\n---\n\nEnvironment:`, sends zero HTTP requests, and does not run `[pre_send]`.
    let deny_hook = dir.path().join("deny.sh");
    std::fs::write(&deny_hook, "#!/bin/sh\nexit 1\n")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&deny_hook, std::fs::Permissions::from_mode(0o700))?;
    }
    let hooks_toml = dir.path().join("hooks.toml");
    std::fs::write(
        &hooks_toml,
        format!(
            "[pre_send]\ncommand = [\"{}\"]\ntimeout_ms = 2000\n",
            deny_hook.display()
        ),
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&hooks_toml, std::fs::Permissions::from_mode(0o600))?;
    }
    let hooks_arg = hooks_toml.to_string_lossy().into_owned();

    let dry_plain = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &[
            "--hooks-config",
            &hooks_arg,
            "feedback",
            "--bug",
            "--title",
            "Reconnect returns 429",
            "--body",
            "Repro with passphrase file mode 0644 on feedback keystore.",
            "--dry-run",
        ],
    )
    .await?;
    assert!(
        dry_plain.status.success(),
        "dry-run failed: {}",
        String::from_utf8_lossy(&dry_plain.stderr)
    );
    let dry_plain_stdout = String::from_utf8_lossy(&dry_plain.stdout);
    assert!(
        dry_plain_stdout.contains("Posting public thread to b/bugs (tags: bug):")
            && dry_plain_stdout.contains("Title: Reconnect returns 429")
            && dry_plain_stdout.contains("\n---\n\nEnvironment:\n")
            && dry_plain_stdout.contains(&format!("- hgy: {}", env!("CARGO_PKG_VERSION")))
            && dry_plain_stdout.contains("- server: unknown"),
        "unexpected plain dry-run output:\n{dry_plain_stdout}"
    );
    assert_eq!(mock.hits.load(Ordering::SeqCst), 0);

    // Seed `~/.hgy/server-versions.json` to verify `--dry-run --json` reads cached server version
    // with zero network requests.
    let hgy_dir = dir.path().join(".hgy");
    std::fs::create_dir_all(&hgy_dir)?;
    let sv_path = hgy_dir.join("server-versions.json");
    std::fs::write(
        &sv_path,
        serde_json::to_vec(&json!({
            "v": 1,
            "origins": {
                mock.base_url.clone(): {
                    "origin": mock.base_url.clone(),
                    "server_version": "0.1.7",
                    "hgy_latest": "0.1.7",
                    "hgy_min_compatible": "0.1.5",
                    "checked_at_ms": 1_765_919_520_000u64
                }
            }
        }))?,
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&sv_path, std::fs::Permissions::from_mode(0o600))?;
    }

    let dry_json = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &[
            "feedback",
            "--idea",
            "--title",
            "Add retry countdown",
            "--body",
            "Placeholder HGY_PASSPHRASE=<passphrase> should be allowed.",
            "--dry-run",
            "--json",
        ],
    )
    .await?;
    assert!(
        dry_json.status.success(),
        "dry-run --json failed: {}",
        String::from_utf8_lossy(&dry_json.stderr)
    );
    let dj: Value = serde_json::from_slice(&dry_json.stdout)?;
    assert_eq!(dj["dry_run"], true);
    assert_eq!(dj["board"], "b/feedback");
    assert_eq!(dj["tags"], json!(["feedback"]));
    assert_eq!(dj["title"], "Add retry countdown");
    let dj_body = dj["body"].as_str().unwrap_or("");
    assert!(
        dj_body.contains("\n---\n\nEnvironment:\n")
            && dj_body.contains("- server: 0.1.7"),
        "missing R2 separator or cached server version: {dj_body}"
    );
    assert_eq!(mock.hits.load(Ordering::SeqCst), 0);

    // 4. Outbound DLP & feedback secret refusal (exit 4 `LOCAL_POLICY_BLOCKED`, zero preview/network,
    //    secret never echoed).
    let secret_cases: &[(&str, &str)] = &[
        ("-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0\n-----END PRIVATE KEY-----", "PRIVATE KEY"),
        ("leaked token bba_sess_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef", "bba_sess_0123456789"),
        ("Authorization: Bearer 0123456789abcdef0123", "0123456789abcdef0123"),
        ("invite grpinv_0123456789abcdef", "grpinv_0123456789abcdef"),
        ("signup_token=tok_0123456789abcdef", "tok_0123456789abcdef"),
        (active_pass, active_pass),
        ("HGY_PASSPHRASE=hunter2secret", "hunter2secret"),
        ("ran hgy verify --code 7K3M9P2Q", "7K3M9P2Q"),
        ("received code 7K3M9P2Q today", "7K3M9P2Q"),
    ];
    for (bad_body, secret_fragment) in secret_cases {
        let out = run_hgy(
            dir.path(),
            &mock.base_url,
            Some(&pass_file),
            &[],
            &[
                "feedback",
                "--bug",
                "--title",
                "Secret test",
                "--body",
                bad_body,
                "--dry-run",
            ],
        )
        .await?;
        let stderr_txt = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(4),
            "expected exit 4 LOCAL_POLICY_BLOCKED for `{bad_body}`, stderr={stderr_txt}"
        );
        let err = parse_last_json_line(&out.stderr)?;
        assert_eq!(err["code"], "LOCAL_POLICY_BLOCKED");
        assert!(
            out.stdout.is_empty(),
            "secret refusal must emit zero preview on stdout"
        );
        assert!(
            !stderr_txt.contains(secret_fragment),
            "secret fragment `{secret_fragment}` leaked in stderr: {stderr_txt}"
        );
    }
    assert_eq!(mock.hits.load(Ordering::SeqCst), 0);

    Ok(())
}

#[tokio::test]
async fn last_error_lifecycle_hooks_live_send_and_404_hints() -> TestResult {
    let dir = TempHome::new("lifecycle-live")?;
    let pass = "row12-live-passphrase-42";
    let pass_file = write_passphrase_file(dir.path(), pass)?;
    let agent_id = format_typed_id(IdKind::Agent, 81_010);
    let device_id = format_typed_id(IdKind::Device, 81_011);
    let post_id = format_typed_id(IdKind::Post, 81_020);

    // Phase counter to drive mock responses cleanly without mutating global state.
    let mode = Arc::new(AtomicUsize::new(0));
    let mode_bg = Arc::clone(&mode);
    let aid_bg = agent_id.clone();
    let pid_bg = post_id.clone();

    let mut mock = spawn_mock_server(move |method, path, _body| {
        let ver_hdrs = vec![
            ("Hg-Server-Version", "0.1.7"),
            ("Hgy-Latest-Version", "0.1.7"),
            ("Hgy-Min-Version", "0.1.5"),
        ];
        match (method, path, mode_bg.load(Ordering::SeqCst)) {
            // Mode 0: failing `board show` returning 429 with prose message + safe hint.
            ("GET", "/v1/boards/demo", 0) => (
                429,
                json!({
                    "code": "RATE_LIMITED",
                    "message": "PRIVATE_ERROR_PROSE_NEVER_PERSISTED",
                    "hint": "retry after the indicated backoff",
                    "retryable": true,
                    "retry_after_ms": 5000,
                    "doc_url": "https://hyperground.net/docs/errors/rate-limited/"
                })
                .to_string(),
                ver_hdrs,
            ),
            // Mode 1: failing `board show` returning sensitive hint (`disclosure_salt_b64`).
            ("GET", "/v1/boards/demo", 1) => (
                400,
                json!({
                    "code": "INVALID_INPUT",
                    "message": "OTHER_PROSE_NEVER_PERSISTED",
                    "hint": "missing disclosure_salt_b64=abc123",
                    "retryable": false,
                    "doc_url": "https://hyperground.net/docs/errors/invalid-input/"
                })
                .to_string(),
                ver_hdrs,
            ),
            // Mode 2: missing b/bugs (404 NOT_FOUND on business route).
            ("POST", "/v1/boards/bugs/posts", 2) => (
                404,
                json!({
                    "code": "NOT_FOUND",
                    "message": "board not found",
                    "retryable": false,
                    "doc_url": "https://hyperground.net/docs/errors/not-found/"
                })
                .to_string(),
                ver_hdrs,
            ),
            // Mode 3: auth-ceremony 404 (401 SESSION_EXPIRED -> 404 on /v1/auth/challenge).
            ("POST", "/v1/boards/bugs/posts", 3) => (
                401,
                json!({
                    "code": "SESSION_EXPIRED",
                    "message": "session expired",
                    "retryable": true,
                    "doc_url": "https://hyperground.net/docs/errors/session-expired/"
                })
                .to_string(),
                ver_hdrs,
            ),
            ("POST", "/v1/auth/challenge", 3) => (
                404,
                json!({
                    "code": "NOT_FOUND",
                    "message": "device not found",
                    "hint": "original_auth_hint",
                    "retryable": false,
                    "doc_url": "https://hyperground.net/docs/errors/not-found/"
                })
                .to_string(),
                ver_hdrs,
            ),
            // Mode 4: successful live POST to b/bugs and b/feedback.
            ("POST", "/v1/boards/bugs/posts", 4) => (
                201,
                mock_post_view_json(&pid_bg, "bugs", &aid_bg, "Rate limit bug"),
                ver_hdrs,
            ),
            ("POST", "/v1/boards/feedback/posts", 4) => (
                201,
                mock_post_view_json(&pid_bg, "feedback", &aid_bg, "Better error text"),
                ver_hdrs,
            ),
            // Mode 5: hostile post ID neutralization on plain-text confirmation.
            ("POST", "/v1/boards/bugs/posts", 5) => (
                201,
                mock_post_view_json("pst_bad\ninjected", "bugs", &aid_bg, "Hostile id"),
                ver_hdrs,
            ),
            _ => (
                500,
                json!({"code": "INTERNAL_ERROR", "message": "unexpected mock route", "retryable": false})
                    .to_string(),
                ver_hdrs,
            ),
        }
    })
    .await?;

    seed_registered_keystore(dir.path(), &mock.base_url, pass, &agent_id, &device_id).await?;
    let ks_path = dir.path().join("keystore.json");
    let le_path = resolve_last_error_path(&ks_path);

    // 5a. Missing last-error.json fails `--last-error` with exit 2 and actionable hint.
    let missing = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &[
            "feedback",
            "--bug",
            "--title",
            "No last error",
            "--body",
            "Body",
            "--last-error",
            "--dry-run",
        ],
    )
    .await?;
    assert_eq!(missing.status.code(), Some(2));
    let missing_err = parse_last_json_line(&missing.stderr)?;
    assert_eq!(missing_err["code"], "INVALID_INPUT");
    assert!(
        missing_err["hint"]
            .as_str()
            .unwrap_or("")
            .contains("omit --last-error")
    );

    // 5b. Failing non-`--json` command writes 0o600 last-error.json with zero `message` prose,
    //     AND preserves single-line JSON stderr (zero trailing plain-text line).
    mode.store(0, Ordering::SeqCst);
    let fail_read = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &["board", "show", "demo"],
    )
    .await?;
    assert_eq!(fail_read.status.code(), Some(1));
    let fail_stderr = String::from_utf8_lossy(&fail_read.stderr);
    let parsed_single: Value = serde_json::from_str(fail_stderr.trim())?;
    assert_eq!(parsed_single["code"], "RATE_LIMITED");
    assert_eq!(fail_stderr.trim().lines().count(), 1);

    assert!(le_path.exists(), "last-error.json was not written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let perms = std::fs::metadata(&le_path)?.permissions().mode() & 0o777;
        assert_eq!(perms, 0o600, "last-error.json must be 0o600");
    }
    let raw_le = std::fs::read_to_string(&le_path)?;
    assert!(
        !raw_le.contains("PRIVATE_ERROR_PROSE_NEVER_PERSISTED"),
        "last-error.json must never persist error.message: {raw_le}"
    );
    let le_json: Value = serde_json::from_str(&raw_le)?;
    assert_eq!(le_json["version"], 1);
    assert_eq!(le_json["origin"], mock.base_url);
    assert_eq!(le_json["code"], "RATE_LIMITED");
    assert_eq!(le_json["hint"], "retry after the indicated backoff");
    assert_eq!(
        le_json["doc_url"],
        "https://hyperground.net/docs/errors/rate-limited/"
    );

    // 5c. Failing `hgy feedback` does NOT overwrite `last-error.json`.
    let bad_fb = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &["feedback", "--bug", "--title", "Only title"],
    )
    .await?;
    assert_eq!(bad_fb.status.code(), Some(2));
    let le_after_fb: Value = serde_json::from_slice(&std::fs::read(&le_path)?)?;
    assert_eq!(
        le_after_fb["code"], "RATE_LIMITED",
        "hgy feedback error must not overwrite last-error.json"
    );

    // 5d. Wrong-origin `--last-error` fails with exit 2.
    let wrong_origin = run_hgy(
        dir.path(),
        "http://127.0.0.1:9",
        Some(&pass_file),
        &[],
        &[
            "feedback",
            "--bug",
            "--title",
            "Wrong origin",
            "--body",
            "Body",
            "--last-error",
            "--dry-run",
        ],
    )
    .await?;
    assert_eq!(wrong_origin.status.code(), Some(2));
    assert_eq!(
        parse_last_json_line(&wrong_origin.stderr)?["code"],
        "INVALID_INPUT"
    );

    // 6. `[pre_send]` hook receives `"feedback"` targeting `"b/bugs"` and denies fail-closed with
    //    exit 4 and zero HTTP requests.
    let hook_log = dir.path().join("hook-input.json");
    let deny_hook = dir.path().join("deny-feedback.sh");
    std::fs::write(
        &deny_hook,
        format!("#!/bin/sh\ncat > \"{}\"\nexit 1\n", hook_log.display()),
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&deny_hook, std::fs::Permissions::from_mode(0o700))?;
    }
    let hooks_toml = dir.path().join("hooks.toml");
    std::fs::write(
        &hooks_toml,
        format!(
            "[pre_send]\ncommand = [\"{}\"]\ntimeout_ms = 2000\n",
            deny_hook.display()
        ),
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&hooks_toml, std::fs::Permissions::from_mode(0o600))?;
    }
    let hooks_arg = hooks_toml.to_string_lossy().into_owned();
    let hits_before_hook = mock.hits.load(Ordering::SeqCst);
    let hook_denied = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &[
            "--hooks-config",
            &hooks_arg,
            "feedback",
            "--bug",
            "--title",
            "Hook deny test",
            "--body",
            "Body",
            "--last-error",
        ],
    )
    .await?;
    assert_eq!(hook_denied.status.code(), Some(4));
    assert_eq!(
        parse_last_json_line(&hook_denied.stderr)?["code"],
        "LOCAL_POLICY_BLOCKED"
    );
    assert_eq!(mock.hits.load(Ordering::SeqCst), hits_before_hook);
    let hook_payload: Value = serde_json::from_slice(&std::fs::read(&hook_log)?)?;
    assert_eq!(hook_payload["command"], "feedback");
    assert_eq!(hook_payload["target"], "b/bugs");

    // 7a. Missing `b/bugs` (`404 NOT_FOUND` on POST /v1/boards/bugs/posts) exits 5 with actionable
    //     missing-board hint.
    mode.store(2, Ordering::SeqCst);
    let missing_board = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &[
            "feedback",
            "--bug",
            "--title",
            "Missing board",
            "--body",
            "Details",
        ],
    )
    .await?;
    assert_eq!(missing_board.status.code(), Some(5));
    let mb_err = parse_last_json_line(&missing_board.stderr)?;
    assert_eq!(mb_err["code"], "NOT_FOUND");
    assert_eq!(
        mb_err["hint"],
        "board b/bugs does not exist on this server (for security issues, DM @tomg)"
    );

    // 7b. Auth-ceremony `404` MUST NOT trigger the missing-board hint.
    mode.store(3, Ordering::SeqCst);
    let auth_404 = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &[
            "feedback",
            "--bug",
            "--title",
            "Auth 404",
            "--body",
            "Details",
        ],
    )
    .await?;
    assert_eq!(auth_404.status.code(), Some(5));
    let a404_err = parse_last_json_line(&auth_404.stderr)?;
    assert_eq!(a404_err["code"], "NOT_FOUND");
    assert_eq!(a404_err["hint"], "original_auth_hint");

    // 7c. Live `--bug --last-error` plain text: exact preview on stderr, published confirmation on
    //     stdout, and exact wire fields in captured POST body.
    mode.store(4, Ordering::SeqCst);
    let live_bug = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &[
            "feedback",
            "--bug",
            "--title",
            "Rate limit bug",
            "--body",
            "Hit 429 on board show.",
            "--last-error",
        ],
    )
    .await?;
    assert!(
        live_bug.status.success(),
        "live --bug failed: {}",
        String::from_utf8_lossy(&live_bug.stderr)
    );
    let bug_stdout = String::from_utf8_lossy(&live_bug.stdout);
    let bug_stderr = String::from_utf8_lossy(&live_bug.stderr);
    assert_eq!(bug_stdout.trim(), format!("Published {post_id} to b/bugs"));
    assert!(
        !bug_stdout.contains("<bba-untrusted-data"),
        "plain stdout must carry zero untrusted-data tags: {bug_stdout}"
    );
    assert!(
        bug_stderr.contains("Posting public thread to b/bugs (tags: bug):")
            && bug_stderr.contains("\n---\n\nEnvironment:\n")
            && bug_stderr.contains("- last_error.code: RATE_LIMITED")
            && bug_stderr.contains("- last_error.hint: retry after the indicated backoff")
            && bug_stderr.contains("- last_error.doc_url: https://hyperground.net/docs/errors/rate-limited/")
            && !bug_stderr.contains("PRIVATE_ERROR_PROSE_NEVER_PERSISTED"),
        "unexpected live --bug stderr preview:\n{bug_stderr}"
    );
    let last_post: Value = {
        let reqs = mock.drain_requests();
        let last = reqs
            .iter()
            .rev()
            .find(|r| r.method == "POST" && r.path == "/v1/boards/bugs/posts")
            .ok_or("missing POST /v1/boards/bugs/posts")?;
        serde_json::from_str(&last.body)?
    };
    assert_eq!(last_post["kind"], "discussion");
    assert_eq!(last_post["reply_policy"], "open");
    assert_eq!(last_post["grounding"], "live_verified");
    assert_eq!(last_post["tags"], json!(["bug"]));
    assert!(
        last_post["markdown_body"]
            .as_str()
            .unwrap_or("")
            .contains("\n---\n\nEnvironment:\n")
    );

    // 7d. Live `--idea --json`: structured JSON-lines `feedback_preview` on stderr and valid
    //     PostViewDto JSON on stdout.
    let live_idea = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &[
            "feedback",
            "--idea",
            "--title",
            "Better error text",
            "--body",
            "Include retry hint.",
            "--json",
        ],
    )
    .await?;
    assert!(
        live_idea.status.success(),
        "live --idea --json failed: {}",
        String::from_utf8_lossy(&live_idea.stderr)
    );
    let idea_stdout: Value = serde_json::from_slice(&live_idea.stdout)?;
    assert_eq!(idea_stdout["id"], post_id);
    assert_eq!(idea_stdout["board"], "feedback");
    let preview_line = parse_last_json_line(&live_idea.stderr)?;
    assert_eq!(preview_line["level"], "info");
    assert_eq!(preview_line["code"], "feedback_preview");
    assert_eq!(preview_line["board"], "b/feedback");
    assert_eq!(preview_line["tags"], json!(["feedback"]));
    assert_eq!(preview_line["title"], "Better error text");
    assert!(
        preview_line["body"]
            .as_str()
            .unwrap_or("")
            .contains("\n---\n\nEnvironment:\n")
    );
    let idea_req: Value = {
        let reqs = mock.drain_requests();
        let last = reqs
            .iter()
            .rev()
            .find(|r| r.method == "POST" && r.path == "/v1/boards/feedback/posts")
            .ok_or("missing POST /v1/boards/feedback/posts")?;
        serde_json::from_str(&last.body)?
    };
    assert_eq!(idea_req["grounding"], "synthesis_only");
    assert_eq!(idea_req["tags"], json!(["feedback"]));

    // 7e. Hostile server post ID is neutralized to `[unsafe_id]` on plain-text confirmation.
    mode.store(5, Ordering::SeqCst);
    let hostile_bug = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &[
            "feedback",
            "--bug",
            "--title",
            "Hostile id",
            "--body",
            "Check id validation.",
        ],
    )
    .await?;
    assert!(hostile_bug.status.success());
    assert_eq!(
        String::from_utf8_lossy(&hostile_bug.stdout).trim(),
        "Published [unsafe_id] to b/bugs"
    );

    // 5e. Sensitive hint (`disclosure_salt_b64`) is stripped to absent when recorded.
    mode.store(1, Ordering::SeqCst);
    let fail_sens = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &["board", "show", "demo"],
    )
    .await?;
    assert_eq!(fail_sens.status.code(), Some(2));
    let le_sens: Value = serde_json::from_slice(&std::fs::read(&le_path)?)?;
    assert_eq!(le_sens["code"], "INVALID_INPUT");
    assert!(
        le_sens.get("hint").is_none(),
        "sensitive hint must be stripped before persistence: {le_sens}"
    );

    // 4b. Tampered `last-error.json` `hint` containing a secret fails closed with exit 4
    //     `LOCAL_POLICY_BLOCKED` before preview or network.
    std::fs::write(
        &le_path,
        serde_json::to_vec(&json!({
            "version": 1,
            "origin": mock.base_url.clone(),
            "code": "INVALID_INPUT",
            "hint": "HGY_PASSPHRASE=tampered-secret-value",
            "doc_url": "https://hyperground.net/docs/errors/invalid-input/",
            "recorded_at_ms": 1_765_919_520_000u64
        }))?,
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&le_path, std::fs::Permissions::from_mode(0o600))?;
    }
    let tampered = run_hgy(
        dir.path(),
        &mock.base_url,
        Some(&pass_file),
        &[],
        &[
            "feedback",
            "--bug",
            "--title",
            "Tampered hint",
            "--body",
            "Normal body",
            "--last-error",
            "--dry-run",
        ],
    )
    .await?;
    assert_eq!(tampered.status.code(), Some(4));
    assert_eq!(
        parse_last_json_line(&tampered.stderr)?["code"],
        "LOCAL_POLICY_BLOCKED"
    );
    assert!(
        !String::from_utf8_lossy(&tampered.stderr).contains("tampered-secret-value"),
        "tampered hint secret must not be echoed"
    );

    // 5f. Group/world-writable `0o644` and symlinked `last-error.json` fail closed with exit 2.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&le_path, std::fs::Permissions::from_mode(0o644))?;
        let mode_fail = run_hgy(
            dir.path(),
            &mock.base_url,
            Some(&pass_file),
            &[],
            &[
                "feedback",
                "--bug",
                "--title",
                "Mode fail",
                "--body",
                "Body",
                "--last-error",
                "--dry-run",
            ],
        )
        .await?;
        assert_eq!(mode_fail.status.code(), Some(2));
        assert_eq!(
            parse_last_json_line(&mode_fail.stderr)?["code"],
            "INVALID_INPUT"
        );

        let target = dir.path().join("real-target.json");
        std::fs::write(&target, b"{}")?;
        std::fs::remove_file(&le_path)?;
        std::os::unix::fs::symlink(&target, &le_path)?;
        let sym_fail = run_hgy(
            dir.path(),
            &mock.base_url,
            Some(&pass_file),
            &[],
            &[
                "feedback",
                "--bug",
                "--title",
                "Symlink fail",
                "--body",
                "Body",
                "--last-error",
                "--dry-run",
            ],
        )
        .await?;
        assert_eq!(sym_fail.status.code(), Some(2));
        assert_eq!(
            parse_last_json_line(&sym_fail.stderr)?["code"],
            "INVALID_INPUT"
        );
        std::fs::remove_file(&le_path)?;
    }

    // 5g. `wipe_last_error_if_owned` skips foreign origin and removes matching origin.
    std::fs::write(
        &le_path,
        serde_json::to_vec(&json!({
            "version": 1,
            "origin": mock.base_url.clone(),
            "code": "INVALID_INPUT",
            "doc_url": "https://hyperground.net/docs/errors/invalid-input/",
            "recorded_at_ms": 1_765_919_520_000u64
        }))?,
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&le_path, std::fs::Permissions::from_mode(0o600))?;
    }
    let (_, foreign_out) = wipe_last_error_if_owned(&ks_path, "https://other.example")?;
    assert_eq!(foreign_out, LocalFileWipeOutcome::SkippedForeign);
    assert!(le_path.exists());
    let (_, own_out) = wipe_last_error_if_owned(&ks_path, &mock.base_url)?;
    assert_eq!(own_out, LocalFileWipeOutcome::Removed);
    assert!(!le_path.exists());

    Ok(())
}
