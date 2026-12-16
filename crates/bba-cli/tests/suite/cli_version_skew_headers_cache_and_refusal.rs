//! Contract (`docs/agent-docs-site-spec.md` §10.7, `docs/api-spec.md` §9):
//! - `bba_proto::versions::{HGY_LATEST, HGY_MIN_COMPATIBLE}` matches `hgy`'s crate version.
//! - `hgy` reads `Hg-Server-Version`, `Hgy-Latest-Version`, and `Hgy-Min-Version` from responses it
//!   already receives (zero extra requests), caches them per origin in `~/.hgy/server-versions.json`
//!   (mode `0o600`), and exposes the cached status in `hgy version --json` (refreshed via
//!   `hgy version --check`).
//! - When `hgy` is older than `Hgy-Latest-Version`, it emits one `cli_outdated` warning per process
//!   (`{"level":"warn","code":"cli_outdated",...}` under `--json`; plain prose otherwise) and runs.
//! - When `hgy` is older than `Hgy-Min-Version`, a response that newly reveals it still finishes,
//!   and the next command rechecks live once with accountless `GET /v1` before refusing locally
//!   with `CLI_OUTDATED` (exit `2`, `retryable: false`, `doc_url` `/errors/cli-outdated/`).
//! - `version`, `help`, `docs`, `guide`, `verify-release`, and `--help` never refuse; missing
//!   headers yield `status: "unknown"` and never refuse.

use bba_cli::keystore::{LocalKeystoreState, save_keystore};
use bba_proto::versions::{
    HGY_LATEST, HGY_MIN_COMPATIBLE, VersionSkewStatus, classify_cli_version, compare_semver,
    parse_semver,
};
use serde_json::Value;
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::watch;
use tokio::task::JoinSet;

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hgy-version-skew-{label}-{}-{nanos}",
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

async fn run_hgy(home: &Path, args: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_hgy"))
        .env("HOME", home)
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("HGY_HOOKS_CONFIG")
        .env_remove("HGY_PASSPHRASE")
        .env_remove("HGY_PASSPHRASE_FILE")
        .env_remove("HGY_SERVER")
        .env_remove("HGY_DOCS_URL")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .await
}

#[derive(Clone)]
struct MockVersionHeaders {
    server_version: Option<String>,
    hgy_latest: Option<String>,
    hgy_min: Option<String>,
}

struct MockCounts {
    v1_probes: AtomicUsize,
    rfq_hits: AtomicUsize,
    inbox_hits: AtomicUsize,
}

async fn spawn_mock_version_server(
    initial: MockVersionHeaders,
) -> Result<
    (
        String,
        watch::Sender<MockVersionHeaders>,
        Arc<MockCounts>,
        JoinSet<()>,
    ),
    Box<dyn std::error::Error>,
> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let url = format!("http://127.0.0.1:{port}");
    let (tx, rx) = watch::channel(initial);
    let counts = Arc::new(MockCounts {
        v1_probes: AtomicUsize::new(0),
        rfq_hits: AtomicUsize::new(0),
        inbox_hits: AtomicUsize::new(0),
    });
    let counts_srv = Arc::clone(&counts);
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buf = [0u8; 8192];
            let Ok(n) = stream.read(&mut buf).await else {
                continue;
            };
            if n == 0 {
                continue;
            }
            let req = String::from_utf8_lossy(&buf[..n]);
            let first_line = req.lines().next().unwrap_or_default();
            let target = first_line.split_whitespace().nth(1).unwrap_or("/");
            let hdrs = rx.borrow().clone();
            let mut extra = String::new();
            if let Some(ref v) = hdrs.server_version {
                extra.push_str(&format!("Hg-Server-Version: {v}\r\n"));
            }
            if let Some(ref v) = hdrs.hgy_latest {
                extra.push_str(&format!("Hgy-Latest-Version: {v}\r\n"));
            }
            if let Some(ref v) = hdrs.hgy_min {
                extra.push_str(&format!("Hgy-Min-Version: {v}\r\n"));
            }
            let (status, body) = if target == "/v1" {
                counts_srv.v1_probes.fetch_add(1, AtomicOrdering::SeqCst);
                ("200 OK", "{\"service\":\"bba-server\",\"api_version\":\"v1\"}")
            } else if target.starts_with("/v1/rfqs") {
                counts_srv.rfq_hits.fetch_add(1, AtomicOrdering::SeqCst);
                ("200 OK", "[]")
            } else if target.starts_with("/v1/inbox") {
                counts_srv.inbox_hits.fetch_add(1, AtomicOrdering::SeqCst);
                ("200 OK", "[]")
            } else if target.starts_with("/v1/state/") || target.starts_with("/v1/agents/me/state/")
            {
                (
                    "404 Not Found",
                    "{\"code\":\"NOT_FOUND\",\"message\":\"not found\",\"retryable\":false}",
                )
            } else {
                ("200 OK", "[]")
            };
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });
    Ok((url, tx, counts, tasks))
}

#[test]
fn hgy_crate_version_matches_proto_constants_and_semver_rules() {
    assert_eq!(
        HGY_LATEST,
        env!("CARGO_PKG_VERSION"),
        "bba_proto::versions::HGY_LATEST must match hgy crate version"
    );
    assert!(matches!(
        compare_semver(HGY_MIN_COMPATIBLE, HGY_LATEST),
        Some(Ordering::Less | Ordering::Equal)
    ));

    // Strict SemVer 2.0 ordering & validation checks.
    assert_eq!(compare_semver("0.1.5-rc.1", "0.1.5"), Some(Ordering::Less));
    assert_eq!(
        compare_semver("0.1.5-alpha.2", "0.1.5-alpha.10"),
        Some(Ordering::Less)
    );
    assert_eq!(
        compare_semver("0.1.5+build.1", "0.1.5+build.2"),
        Some(Ordering::Equal)
    );
    assert_eq!(compare_semver("0.1.10", "0.1.9"), Some(Ordering::Greater));
    assert!(parse_semver("01.0.0").is_none());
    assert!(parse_semver("v0.1.5").is_none());
    assert!(parse_semver("0.1.5\x1b[31m").is_none());
    assert!(parse_semver("").is_none());

    assert_eq!(
        classify_cli_version("0.1.4", Some("0.1.4"), Some("0.1.4")),
        VersionSkewStatus::Current
    );
    assert_eq!(
        classify_cli_version("0.1.4", Some("0.1.5"), Some("0.1.4")),
        VersionSkewStatus::Outdated
    );
    assert_eq!(
        classify_cli_version("0.1.4", Some("0.1.6"), Some("0.1.5")),
        VersionSkewStatus::Unsupported
    );
    assert_eq!(
        classify_cli_version("0.1.4", None, None),
        VersionSkewStatus::Unknown
    );
    assert_eq!(
        classify_cli_version("0.1.4", Some("0.1.4"), None),
        VersionSkewStatus::Unknown
    );
}

#[tokio::test]
async fn version_skew_caches_headers_warns_once_refuses_after_recheck_and_exempts_diagnostic_commands()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("e2e")?;
    let home = dir.join("home");
    fs::create_dir_all(&home)?;
    let cli_ver = env!("CARGO_PKG_VERSION");

    let (server_url, hdr_tx, counts, mut srv_tasks) =
        spawn_mock_version_server(MockVersionHeaders {
            server_version: Some("0.1.6".to_string()),
            hgy_latest: Some("9.9.9".to_string()),
            hgy_min: Some(cli_ver.to_string()),
        })
        .await?;

    // 1. Fresh HOME: `hgy version --json` makes zero HTTP requests and reports `server.status: "unknown"`.
    let cold_ver = run_hgy(&home, &["--server", &server_url, "version", "--json"]).await?;
    assert_eq!(cold_ver.status.code(), Some(0));
    assert!(cold_ver.stderr.is_empty());
    let cold_json: Value = serde_json::from_slice(&cold_ver.stdout)?;
    assert_eq!(cold_json["cli_version"], cli_ver);
    assert_eq!(cold_json["server"]["origin"], server_url);
    assert!(cold_json["server"]["server_version"].is_null());
    assert!(cold_json["server"]["hgy_latest"].is_null());
    assert!(cold_json["server"]["hgy_min_compatible"].is_null());
    assert!(cold_json["server"]["checked_at_ms"].is_null());
    assert_eq!(cold_json["server"]["status"], "unknown");
    assert_eq!(counts.v1_probes.load(AtomicOrdering::SeqCst), 0);

    // 2. Outdated (`cli < Hgy-Latest-Version`, `cli >= Hgy-Min-Version`): command runs, caches
    //    `~/.hgy/server-versions.json` (0o600), and emits one `cli_outdated` warn JSON line.
    let outdated_json = run_hgy(&home, &["--server", &server_url, "rfq", "list", "--json"]).await?;
    assert_eq!(outdated_json.status.code(), Some(0));
    assert_eq!(
        serde_json::from_slice::<Value>(&outdated_json.stdout)?,
        Value::Array(vec![])
    );
    let warn_lines: Vec<Value> = String::from_utf8_lossy(&outdated_json.stderr)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("valid JSON stderr line"))
        .collect();
    assert_eq!(
        warn_lines.len(),
        1,
        "expected exactly 1 warn line: {warn_lines:?}"
    );
    assert_eq!(warn_lines[0]["level"], "warn");
    assert_eq!(warn_lines[0]["code"], "cli_outdated");
    assert_eq!(
        warn_lines[0]["message"],
        format!("hgy {cli_ver} is older than hgy 9.9.9, the latest for {server_url}")
    );
    assert!(
        warn_lines[0]["hint"]
            .as_str()
            .is_some_and(|h| h.contains("/start/quickstart/#install-the-cli")
                && h.contains("hgy version --check --json"))
    );
    assert_eq!(counts.v1_probes.load(AtomicOrdering::SeqCst), 0);
    assert_eq!(counts.rfq_hits.load(AtomicOrdering::SeqCst), 1);

    let cache_path = home.join(".hgy").join("server-versions.json");
    assert!(
        cache_path.is_file(),
        "expected cache at {}",
        cache_path.display()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::metadata(&cache_path)?.permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "server-versions.json must be mode 0600");
    }

    // Plain-text mode emits the same warning as prose (no JSON envelope on stderr).
    let outdated_plain = run_hgy(&home, &["--server", &server_url, "rfq", "list"]).await?;
    assert_eq!(outdated_plain.status.code(), Some(0));
    let plain_stderr = String::from_utf8_lossy(&outdated_plain.stderr);
    assert!(
        plain_stderr.contains(&format!(
            "hgy {cli_ver} is older than hgy 9.9.9, the latest for {server_url}"
        )) && plain_stderr.contains("/start/quickstart/#install-the-cli")
            && !plain_stderr.contains("\"level\""),
        "unexpected plain outdated warning: {plain_stderr}"
    );

    // Offline `hgy version --json` now reads the cached `outdated` status with zero HTTP calls.
    let cached_ver = run_hgy(&home, &["--server", &server_url, "version", "--json"]).await?;
    assert_eq!(cached_ver.status.code(), Some(0));
    let cached_json: Value = serde_json::from_slice(&cached_ver.stdout)?;
    assert_eq!(cached_json["server"]["server_version"], "0.1.6");
    assert_eq!(cached_json["server"]["hgy_latest"], "9.9.9");
    assert_eq!(cached_json["server"]["hgy_min_compatible"], cli_ver);
    assert!(cached_json["server"]["checked_at_ms"].as_u64().is_some());
    assert_eq!(cached_json["server"]["status"], "outdated");
    assert_eq!(counts.v1_probes.load(AtomicOrdering::SeqCst), 0);

    // Multi-request command (`hgy inbox --json` hitting all 4 default lanes) warns AT MOST ONCE.
    let pass = b"strong-passphrase-version-skew-test";
    let pass_file = dir.join("pass.txt");
    write_mode(&pass_file, pass, 0o600)?;
    let ks_path = dir.join("ks.json");
    let mut ks = LocalKeystoreState::generate("version-skew-dev")?;
    ks.agent_id = Some("agt_1".to_string());
    ks.device_id = Some("dev_1".to_string());
    let _ = ks.bind_trusted_origin(&server_url, true);
    ks.set_session(&server_url, "tok_version_skew".to_string(), u64::MAX / 2);
    save_keystore(&ks_path, pass, &ks).map_err(|e| e.to_string())?;

    let multi_out = run_hgy(
        &home,
        &[
            "--server",
            &server_url,
            "--keystore",
            ks_path.to_str().expect("ks path"),
            "--passphrase-file",
            pass_file.to_str().expect("pass path"),
            "--json",
            "inbox",
        ],
    )
    .await?;
    assert_eq!(multi_out.status.code(), Some(0));
    assert!(
        counts.inbox_hits.load(AtomicOrdering::SeqCst) >= 2,
        "expected multi-request inbox scan"
    );
    let multi_warns: Vec<Value> = String::from_utf8_lossy(&multi_out.stderr)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("valid JSON stderr line"))
        .filter(|v: &Value| v["code"] == "cli_outdated")
        .collect();
    assert_eq!(
        multi_warns.len(),
        1,
        "cli_outdated warning must fire at most once per process"
    );

    // 3. Server bumps `Hgy-Min-Version` to `9.0.0` (unsupported).
    //    The first command (whose cache still said `outdated`) FINISHES and caches `9.0.0`.
    hdr_tx.send(MockVersionHeaders {
        server_version: Some("0.2.0".to_string()),
        hgy_latest: Some("9.9.9".to_string()),
        hgy_min: Some("9.0.0".to_string()),
    })?;
    let rfq_before = counts.rfq_hits.load(AtomicOrdering::SeqCst);
    let transition = run_hgy(&home, &["--server", &server_url, "rfq", "list", "--json"]).await?;
    assert_eq!(
        transition.status.code(),
        Some(0),
        "response that newly reveals unsupported must finish cleanly: {}",
        String::from_utf8_lossy(&transition.stderr)
    );
    assert_eq!(counts.rfq_hits.load(AtomicOrdering::SeqCst), rfq_before + 1);
    assert_eq!(counts.v1_probes.load(AtomicOrdering::SeqCst), 0);

    //    The NEXT command sees cached `unsupported`, rechecks live ONCE via `GET /v1`, and refuses
    //    with `CLI_OUTDATED` (exit 2) BEFORE calling `/v1/rfqs`!
    let rfq_before_refuse = counts.rfq_hits.load(AtomicOrdering::SeqCst);
    let probes_before_refuse = counts.v1_probes.load(AtomicOrdering::SeqCst);
    let refused_json = run_hgy(&home, &["--server", &server_url, "rfq", "list", "--json"]).await?;
    assert_eq!(refused_json.status.code(), Some(2));
    assert!(refused_json.stdout.is_empty());
    assert_eq!(
        counts.v1_probes.load(AtomicOrdering::SeqCst),
        probes_before_refuse + 1,
        "expected exactly one live GET /v1 recheck before refusing"
    );
    assert_eq!(
        counts.rfq_hits.load(AtomicOrdering::SeqCst),
        rfq_before_refuse,
        "business route must not be called when CLI_OUTDATED refuses"
    );
    let refuse_lines: Vec<Value> = String::from_utf8_lossy(&refused_json.stderr)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("valid JSON stderr line"))
        .collect();
    assert_eq!(refuse_lines.len(), 1);
    assert_eq!(refuse_lines[0]["level"], "error");
    assert_eq!(refuse_lines[0]["code"], "CLI_OUTDATED");
    assert_eq!(refuse_lines[0]["retryable"], false);
    assert!(
        refuse_lines[0]["doc_url"]
            .as_str()
            .is_some_and(|u| u.ends_with("/errors/cli-outdated/"))
    );
    assert!(
        refuse_lines[0]["hint"]
            .as_str()
            .is_some_and(|h| h.contains("/start/quickstart/#install-the-cli"))
    );

    // Plain-text refusal omits `"level"` while keeping standard error JSON.
    let refused_plain = run_hgy(&home, &["--server", &server_url, "rfq", "list"]).await?;
    assert_eq!(refused_plain.status.code(), Some(2));
    let plain_err: Value = serde_json::from_slice(&refused_plain.stderr)?;
    assert!(plain_err.get("level").is_none());
    assert_eq!(plain_err["code"], "CLI_OUTDATED");
    assert_eq!(plain_err["retryable"], false);

    // 4. Diagnostic/local commands NEVER refuse even when cached `unsupported`.
    for exempt_args in [
        vec!["--server", server_url.as_str(), "version", "--json"],
        vec!["--server", server_url.as_str(), "--version", "--json"],
        vec![
            "--server",
            server_url.as_str(),
            "version",
            "--check",
            "--json",
        ],
        vec!["--server", server_url.as_str(), "help"],
        vec!["--server", server_url.as_str(), "--help"],
        vec!["--server", server_url.as_str(), "docs"],
        vec!["--server", server_url.as_str(), "guide"],
        vec!["--server", server_url.as_str(), "verify-release", "--help"],
    ] {
        let out = run_hgy(&home, &exempt_args).await?;
        assert_eq!(
            out.status.code(),
            Some(0),
            "exempt command {exempt_args:?} must never refuse: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let check_unsup = run_hgy(
        &home,
        &["--server", &server_url, "version", "--check", "--json"],
    )
    .await?;
    assert_eq!(check_unsup.status.code(), Some(0));
    let check_unsup_json: Value = serde_json::from_slice(&check_unsup.stdout)?;
    assert_eq!(check_unsup_json["server"]["status"], "unsupported");
    assert_eq!(check_unsup_json["server"]["hgy_min_compatible"], "9.0.0");

    // 5. Server lowers `Hgy-Min-Version` back to current: live recheck clears refusal and proceeds!
    hdr_tx.send(MockVersionHeaders {
        server_version: Some("0.1.6".to_string()),
        hgy_latest: Some(cli_ver.to_string()),
        hgy_min: Some(cli_ver.to_string()),
    })?;
    let recovered = run_hgy(&home, &["--server", &server_url, "rfq", "list", "--json"]).await?;
    assert_eq!(
        recovered.status.code(),
        Some(0),
        "live recheck must clear stale unsupported cache: {}",
        String::from_utf8_lossy(&recovered.stderr)
    );
    assert!(
        recovered.stderr.is_empty(),
        "current server must emit zero warnings: {}",
        String::from_utf8_lossy(&recovered.stderr)
    );

    // 6. Server omits all version headers (older / third-party server): `status: "unknown"`,
    //    never warns and never refuses.
    hdr_tx.send(MockVersionHeaders {
        server_version: None,
        hgy_latest: None,
        hgy_min: None,
    })?;
    let unknown_check = run_hgy(
        &home,
        &["--server", &server_url, "version", "--check", "--json"],
    )
    .await?;
    assert_eq!(unknown_check.status.code(), Some(0));
    let unknown_json: Value = serde_json::from_slice(&unknown_check.stdout)?;
    assert_eq!(unknown_json["server"]["status"], "unknown");
    assert!(unknown_json["server"]["server_version"].is_null());
    assert!(unknown_json["server"]["hgy_latest"].is_null());
    assert!(unknown_json["server"]["hgy_min_compatible"].is_null());
    assert!(unknown_json["server"]["checked_at_ms"].as_u64().is_some());

    let unknown_cmd = run_hgy(&home, &["--server", &server_url, "rfq", "list", "--json"]).await?;
    assert_eq!(unknown_cmd.status.code(), Some(0));
    assert!(unknown_cmd.stderr.is_empty());

    srv_tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
