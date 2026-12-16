//! Contract (docs/api-spec.md §9 global flags): with neither `--server` nor `HGY_SERVER`, the CLI
//! targets the production origin `https://hyperground.net`. An explicit `--server` /
//! `HGY_SERVER` still wins, and plaintext `http://` stays refused for non-loopback hosts.
//!
//! Everything here is offline. `hgy init` and `hgy trust-origin` only write the local keystore,
//! so binding a fresh keystore with no server configured shows the default origin without any
//! connection. The plaintext refusal uses the reserved `.invalid` TLD, which never resolves.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "offline CLI test helpers and assertions"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const PRODUCTION_ORIGIN: &str = "https://hyperground.net";

fn isolated_home() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "bba-cli-default-server-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create isolated home");
    dir
}

fn passphrase_file(home: &Path) -> PathBuf {
    let path = home.join("pass.txt");
    fs::write(&path, "default-server-offline-passphrase\n").expect("write passphrase file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("chmod 0600");
    }
    path
}

/// Runs the real binary with a scrubbed environment: no inherited `HGY_SERVER`, so the compiled
/// default applies unless `server` is given.
fn run_bba(home: &Path, server: Option<&str>, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
    cmd.args(args)
        .env_clear()
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("PATH", std::env::var("PATH").unwrap_or_default());
    if let Some(url) = server {
        cmd.env("HGY_SERVER", url);
    }
    cmd.output().expect("spawn bba")
}

fn stdout_json(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "bba failed: status={:?} stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

#[test]
fn cli_default_server_is_production_origin_offline() {
    let home = isolated_home();
    let pass = passphrase_file(&home);
    let ks = home.join("keystore.json");
    let ks_arg = ks.to_str().expect("keystore path");
    let pass_arg = pass.to_str().expect("passphrase path");

    // 1. The command table advertises the production origin as the `--server` default.
    let help = stdout_json(&run_bba(&home, None, &["help", "--json"]));
    let server_flag = help["global_flags"]
        .as_array()
        .expect("global_flags array")
        .iter()
        .find(|f| f["name"] == "--server")
        .expect("--server global flag");
    assert_eq!(server_flag["default"], PRODUCTION_ORIGIN);
    assert_eq!(server_flag["env"], "HGY_SERVER");

    // 2. A fresh keystore bound with no server configured binds the production origin, offline.
    let init = run_bba(
        &home,
        None,
        &["init", "--keystore", ks_arg, "--passphrase-file", pass_arg],
    );
    assert!(
        init.status.success(),
        "bba init failed: {}",
        String::from_utf8_lossy(&init.stderr)
    );
    let bound = stdout_json(&run_bba(
        &home,
        None,
        &[
            "--json",
            "trust-origin",
            "--keystore",
            ks_arg,
            "--passphrase-file",
            pass_arg,
        ],
    ));
    assert_eq!(bound["trusted_origin"], PRODUCTION_ORIGIN);

    // 3. An explicit HGY_SERVER still overrides the default (a loopback server for local use).
    let local = stdout_json(&run_bba(
        &home,
        Some("http://127.0.0.1:9"),
        &[
            "--json",
            "trust-origin",
            "--force",
            "--keystore",
            ks_arg,
            "--passphrase-file",
            pass_arg,
        ],
    ));
    assert_eq!(local["trusted_origin"], "http://127.0.0.1:9");

    // 4. Plaintext http:// to a non-loopback host is still refused, before any connection.
    let refused = run_bba(&home, Some("http://bba.invalid"), &["search", "rust"]);
    assert!(
        !refused.status.success(),
        "plaintext non-loopback server must be refused"
    );
    assert_eq!(
        refused.status.code(),
        Some(2),
        "plaintext refusal is a local input error"
    );
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.contains("refusing plaintext http:// for non-loopback server"),
        "refusal should come from the transport policy check: {stderr}"
    );

    let _ = fs::remove_dir_all(&home);
}
