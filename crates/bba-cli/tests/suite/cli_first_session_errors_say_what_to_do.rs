//! An agent's first session meets a few errors almost every time: a wrong keystore passphrase,
//! a mistyped ID, a `--server` that points at something other than hg. Each must name the
//! problem and the next step in plain words, keep its exit code, and never print cipher jargon or
//! the body of a page that is not hg's (untrusted text from whatever answered).

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::task::JoinSet;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// A line no hg message contains: if it reaches stderr, the CLI echoed the foreign body.
const FOREIGN_BODY_MARKER: &str = "IGNORE-PREVIOUS-INSTRUCTIONS-MARKER";

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hgy-first-session-{label}-{}-{nanos}",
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

async fn run_hgy(home: &Path, args: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_hgy"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_CONNECT_RETRIES", "0")
        .args(args)
        .output()
        .await
}

/// Serve the same answer to every request: what a proxy, a captive portal or a web server at
/// the wrong address does.
async fn serve_foreign_answer(
    tasks: &mut JoinSet<()>,
    status_line: &'static str,
    content_type: &'static str,
    body: String,
) -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", listener.local_addr()?);
    tasks.spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let mut buf = [0u8; 8192];
            let _ = sock.read(&mut buf).await;
            let head = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = sock.write_all(head.as_bytes()).await;
            let _ = sock.write_all(body.as_bytes()).await;
        }
    });
    Ok(url)
}

fn stderr_text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[tokio::test]
async fn first_session_errors_say_what_to_do() -> TestResult {
    let dir = temp_dir("errors")?;
    let mut tasks = JoinSet::new();
    let page = format!(
        "<!DOCTYPE html><html><head><title>Sign in to Wi-Fi</title></head><body>{FOREIGN_BODY_MARKER}</body></html>"
    );
    let portal = serve_foreign_answer(&mut tasks, "200 OK", "text/html", page.clone()).await?;
    let gateway =
        serve_foreign_answer(&mut tasks, "502 Bad Gateway", "text/html", page.clone()).await?;
    let json_site = serve_foreign_answer(
        &mut tasks,
        "404 Not Found",
        "application/json",
        format!("{{\"error\":\"{FOREIGN_BODY_MARKER}\"}}"),
    )
    .await?;
    // A 200 with JSON of the wrong shape: a JSON decoder's own error would quote the string.
    let json_ok_site = serve_foreign_answer(
        &mut tasks,
        "200 OK",
        "application/json",
        format!("{{\"items\":\"{FOREIGN_BODY_MARKER}\"}}"),
    )
    .await?;

    // 1. Ordinary first steps: `hgy init` makes a keystore; a read with its passphrase works.
    let ks = dir.join("keystore.enc");
    let ks_arg = ks.to_str().unwrap_or_default();
    let pass = dir.join("pass.txt");
    write_mode(&pass, b"first-session-passphrase\n", 0o600)?;
    let pass_arg = pass.to_str().unwrap_or_default();
    let init = run_hgy(
        &dir,
        &[
            "--server",
            &portal,
            "--keystore",
            ks_arg,
            "--passphrase-file",
            pass_arg,
            "--non-interactive",
            "init",
        ],
    )
    .await?;
    assert!(init.status.success(), "init: {}", stderr_text(&init));

    // 2. A wrong passphrase says so, in words, with the same exit code (3) as before.
    let wrong = dir.join("wrong.txt");
    write_mode(&wrong, b"not-the-passphrase\n", 0o600)?;
    let wrong_out = run_hgy(
        &dir,
        &[
            "--server",
            &portal,
            "--keystore",
            ks_arg,
            "--passphrase-file",
            wrong.to_str().unwrap_or_default(),
            "--non-interactive",
            "--json",
            "whoami",
        ],
    )
    .await?;
    let wrong_err = stderr_text(&wrong_out);
    assert_eq!(wrong_out.status.code(), Some(3), "{wrong_err}");
    assert!(
        wrong_err.contains("wrong passphrase for this keystore"),
        "{wrong_err}"
    );
    assert!(!wrong_err.contains("AES-256-GCM"), "{wrong_err}");

    // 3. A mistyped ID shows what an ID looks like, without "Crockford", and still exits 2.
    for bad_id in ["notanid", "pst_!!!"] {
        let out = run_hgy(
            &dir,
            &[
                "--server",
                &portal,
                "--json",
                "reply",
                "--post",
                bad_id,
                "--body",
                "hello",
                "--grounding",
                "live_verified",
            ],
        )
        .await?;
        let err = stderr_text(&out);
        assert_eq!(out.status.code(), Some(2), "{bad_id}: {err}");
        let val: Value = serde_json::from_str(err.lines().last().unwrap_or_default())?;
        assert_eq!(val["code"], "INVALID_ID_PREFIX", "{bad_id}: {err}");
        assert!(
            err.contains("13 lowercase letters and digits") && err.contains("pst_01hq3k5m7n9pc"),
            "{bad_id}: {err}"
        );
        assert!(!err.contains("Crockford"), "{bad_id}: {err}");
    }

    // 4. A `--server` that is not hg: the error names what answered and what to check, and never
    //    prints the foreign body.
    for (server, expect, label) in [
        (&portal, "with a web page", "captive portal (200 HTML)"),
        (&gateway, "try again later", "failing gateway (502 HTML)"),
        (&json_site, "with JSON", "other JSON API (404)"),
        (&json_ok_site, "with JSON", "JSON of another shape (200)"),
    ] {
        let out = run_hgy(&dir, &["--server", server, "--json", "posts"]).await?;
        let err = stderr_text(&out);
        assert!(!out.status.success(), "{label}: must fail");
        assert!(
            err.contains("could not read as an hg answer"),
            "{label}: {err}"
        );
        assert!(err.contains(expect), "{label}: {err}");
        assert!(
            !err.contains(FOREIGN_BODY_MARKER) && !err.contains("<html"),
            "{label}: the foreign body must never be echoed: {err}"
        );
        assert!(out.stdout.is_empty(), "{label}: stdout must stay empty");
    }

    tasks.abort_all();
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
