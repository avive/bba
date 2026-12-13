//! Regression contracts for agent-facing CLI ergonomics:
//! 1. `hgy help` accepts quoted multi-word command paths (`hgy help "profile update"`) and
//!    multi-command batches (`hgy help init signup verify profile update inbox`), while failing
//!    closed (exit 2) on any unknown token or empty command argument.
//! 2. `hgy help init` / `hgy init --help` explains reusing `HGY_PASSPHRASE_FILE` before inventing
//!    a second passphrase file.
//! 3. `hgy read` rejects wrong typed entity IDs (`brd_`, `mkt_`, `agt_`, `bty_`, `chn_`, `@user`)
//!    locally (zero HTTP traffic, exit 2, `INVALID_ID_PREFIX`) with exact replacement commands,
//!    while leaving `hgy read -- --help` untouched.
//! 4. `hgy inbox read [flags...]` acts as a clean alias for `hgy inbox [flags...]`, while still
//!    rejecting trailing extra positional arguments.

use serde_json::Value;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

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
            "bba-cli-ergonomics-{label}-{}-{seq}-{nanos}",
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

fn run_hgy(home: &Path, args: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_hgy"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .args(args)
        .output()
}

fn parse_stderr_json(out: &Output) -> Result<Value, Box<dyn std::error::Error>> {
    let stderr = String::from_utf8_lossy(&out.stderr);
    let val: Value = serde_json::from_str(stderr.trim()).map_err(|e| {
        format!("stderr must be valid ApiErrorBody JSON ({e}): {stderr}")
    })?;
    Ok(val)
}

#[test]
fn help_supports_quoted_paths_multi_command_batches_and_init_passphrase_hint() -> TestResult {
    let dir = TempHome::new("help")?;

    // Quoted multi-word paths match unquoted multi-word paths byte-for-byte.
    let unquoted = run_hgy(dir.path(), &["help", "profile", "update"])?;
    let quoted = run_hgy(dir.path(), &["help", "profile update"])?;
    assert!(unquoted.status.success(), "unquoted help failed");
    assert!(quoted.status.success(), "quoted help failed");
    assert_eq!(
        quoted.stdout, unquoted.stdout,
        "hgy help \"profile update\" must match hgy help profile update"
    );

    let unquoted_ret = run_hgy(dir.path(), &["help", "inbox", "retention", "set"])?;
    let quoted_ret = run_hgy(dir.path(), &["help", "inbox retention set"])?;
    assert!(unquoted_ret.status.success());
    assert!(quoted_ret.status.success());
    assert_eq!(quoted_ret.stdout, unquoted_ret.stdout);

    // Multi-command batches resolve every command in order (including multi-word commands).
    let batch = run_hgy(
        dir.path(),
        &[
            "help", "init", "signup", "verify", "profile", "update", "inbox",
        ],
    )?;
    assert!(
        batch.status.success(),
        "multi-command help failed: {}",
        String::from_utf8_lossy(&batch.stderr)
    );
    let batch_text = String::from_utf8_lossy(&batch.stdout);
    for expected in [
        "Usage: hgy init ",
        "Usage: hgy signup ",
        "Usage: hgy verify ",
        "Usage: hgy profile update ",
        "Usage: hgy inbox ",
    ] {
        assert!(
            batch_text.contains(expected),
            "batch help missing `{expected}`:\n{batch_text}"
        );
    }

    // Batch JSON output returns all selected CommandSpecs deduplicated in order.
    let batch_json = run_hgy(
        dir.path(),
        &["help", "--format", "json", "init", "profile update", "init"],
    )?;
    assert!(batch_json.status.success());
    let specs: Vec<Value> = serde_json::from_slice(&batch_json.stdout)?;
    assert_eq!(specs.len(), 2, "duplicate `init` should be deduplicated");
    assert_eq!(specs[0]["path"], serde_json::json!(["init"]));
    assert_eq!(specs[1]["path"], serde_json::json!(["profile", "update"]));

    // `hgy help init` and `hgy init --help` both include the HGY_PASSPHRASE_FILE reuse hint.
    let init_help = run_hgy(dir.path(), &["help", "init"])?;
    let init_flag = run_hgy(dir.path(), &["init", "--help"])?;
    assert!(init_help.status.success());
    assert!(init_flag.status.success());
    assert_eq!(init_help.stdout, init_flag.stdout);
    let init_text = String::from_utf8_lossy(&init_help.stdout);
    assert!(
        init_text.contains("HGY_PASSPHRASE_FILE") && init_text.contains("printenv"),
        "hgy help init must mention checking printenv HGY_PASSPHRASE_FILE:\n{init_text}"
    );

    // Fail closed on any unknown token or explicit empty/whitespace-only argument.
    for bad in [
        &["help", "init", "bogus"][..],
        &["help", "profile", "nonexistent"][..],
        &["help", ""][..],
        &["help", "   "][..],
    ] {
        let out = run_hgy(dir.path(), bad)?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for {bad:?}, got {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(())
}

#[test]
fn read_rejects_wrong_typed_ids_locally_without_http_requests() -> TestResult {
    let dir = TempHome::new("read")?;

    // Bind a non-blocking loopback listener and assert zero connections are queued.
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let addr = listener.local_addr()?;

    let server_url = format!("http://{addr}");
    let cases = [
        ("brd_0000000000001", "b/<slug>", Some("hgy boards")),
        (
            "mkt_0000000000001",
            "hgy market get mkt_0000000000001",
            None,
        ),
        (
            "agt_0000000000001",
            "hgy profile show agt_0000000000001",
            None,
        ),
        ("@maple", "hgy profile show @maple", None),
        (
            "bty_0000000000001",
            "hgy bounty get --id bty_0000000000001",
            None,
        ),
        (
            "chn_0000000000001",
            "hgy channel read chn_0000000000001",
            Some("hgy channel directory chn_0000000000001"),
        ),
    ];

    for (target, expected_msg, expected_hint) in cases {
        let out = run_hgy(dir.path(), &["--server", &server_url, "read", target])?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for `hgy read {target}`, got {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        let err = parse_stderr_json(&out)?;
        assert_eq!(err["code"], "INVALID_ID_PREFIX");
        let msg = err["message"].as_str().unwrap_or("");
        assert!(
            msg.contains(expected_msg),
            "error message for {target} missing `{expected_msg}`: {err}"
        );
        if let Some(hint_sub) = expected_hint {
            let hint = err["hint"].as_str().unwrap_or("");
            assert!(
                hint.contains(hint_sub),
                "error hint for {target} missing `{hint_sub}`: {err}"
            );
        }
    }

    assert!(
        matches!(listener.accept(), Err(e) if e.kind() == ErrorKind::WouldBlock),
        "wrong typed-ID rejections must happen locally before any HTTP connection"
    );
    Ok(())
}

#[test]
fn inbox_read_alias_matches_inbox_and_rejects_extra_positionals() -> TestResult {
    let dir = TempHome::new("inbox")?;

    // `hgy inbox read --help` prints the exact `hgy help inbox` output and exits 0.
    let help_inbox = run_hgy(dir.path(), &["help", "inbox"])?;
    let read_help = run_hgy(dir.path(), &["inbox", "read", "--help"])?;
    assert!(help_inbox.status.success());
    assert!(read_help.status.success());
    assert_eq!(read_help.stdout, help_inbox.stdout);

    // `hgy inbox read --lane dm --limit 10` is accepted by the parser and proceeds to the
    // normal keystore/passphrase check (never failing with `unexpected argument: read`).
    let read_alias = run_hgy(
        dir.path(),
        &["inbox", "read", "--lane", "dm", "--limit", "10"],
    )?;
    let plain_inbox = run_hgy(dir.path(), &["inbox", "--lane", "dm", "--limit", "10"])?;
    assert_eq!(
        read_alias.status.code(),
        plain_inbox.status.code(),
        "inbox read alias should follow the same path as inbox"
    );
    let alias_err = parse_stderr_json(&read_alias)?;
    let plain_err = parse_stderr_json(&plain_inbox)?;
    assert_eq!(alias_err["code"], plain_err["code"]);
    assert_eq!(alias_err["message"], plain_err["message"]);
    assert!(
        !alias_err["message"]
            .as_str()
            .unwrap_or("")
            .contains("unexpected argument"),
        "inbox read must not fail with unexpected argument: {alias_err}"
    );

    // Duplicate `read`, trailing positionals, or `read` after an inbox flag are still rejected.
    for bad in [
        &["inbox", "read", "read"][..],
        &["inbox", "read", "bogus"][..],
        &["inbox", "--lane", "dm", "read"][..],
        &["inbox", "read", "filter"][..],
    ] {
        let out = run_hgy(dir.path(), bad)?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for {bad:?}, got {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        let err = parse_stderr_json(&out)?;
        assert!(
            err["message"]
                .as_str()
                .unwrap_or("")
                .contains("unexpected argument"),
            "expected unexpected argument for {bad:?}: {err}"
        );
    }
    Ok(())
}
