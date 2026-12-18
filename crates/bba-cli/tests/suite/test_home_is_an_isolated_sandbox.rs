//! Guard for the test HOME sandbox (`.config/nextest-test-home.sh`): no test may read or write the
//! developer's real home folder.
//!
//! nextest's `test-home` setup script gives each run a private `HOME` (and `XDG_*` dirs) holding a
//! `.hg-test-home` marker. These tests prove that the test process itself (in-process library code
//! such as `default_keystore_path`, which `BbaHttpClient` callers use) and every spawned `hgy`
//! inherit it, and that a spawned `hgy` that writes HOME state leaves the passwd home's `.hgy`
//! untouched. The passwd home is only inspected with metadata reads, never read or written.
//!
//! Run outside nextest (for example with the banned `cargo test`), these tests fail on purpose.

#![allow(clippy::expect_used, clippy::panic, reason = "guard test assertions")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const MARKER: &str = ".hg-test-home";

fn sandbox_home() -> PathBuf {
    let home = std::env::var_os("HOME").expect("HOME is set by the test-home setup script");
    let home = PathBuf::from(home);
    assert!(
        home.join(MARKER).is_file(),
        "HOME {} has no {MARKER} marker: run the tests with `cargo nextest run`, whose test-home \
         setup script gives every run a sandbox HOME",
        home.display()
    );
    home
}

fn passwd_home() -> PathBuf {
    bba_cli::hooks_config::os_passwd_home_dir_strict().expect("resolve the passwd home")
}

/// Name → (length, mtime) for every entry in `dir`, from metadata only.
fn metadata_snapshot(dir: &Path) -> BTreeMap<String, (u64, Option<SystemTime>)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return BTreeMap::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let meta = fs::symlink_metadata(entry.path()).ok()?;
            Some((
                entry.file_name().to_string_lossy().into_owned(),
                (meta.len(), meta.modified().ok()),
            ))
        })
        .collect()
}

#[test]
fn test_process_and_in_process_paths_use_the_sandbox_home() {
    let home = sandbox_home();
    let real = passwd_home();
    assert_ne!(
        fs::canonicalize(&home).expect("canonical sandbox"),
        fs::canonicalize(&real).unwrap_or(real.clone()),
        "the sandbox HOME must not be the passwd home"
    );
    for (var, sub) in [
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_CACHE_HOME", ".cache"),
        ("XDG_STATE_HOME", ".local/state"),
        ("XDG_DATA_HOME", ".local/share"),
    ] {
        assert_eq!(
            std::env::var_os(var).map(PathBuf::from),
            Some(home.join(sub)),
            "{var} must point inside the sandbox HOME"
        );
    }
    // Every variable `.config/nextest-test-home.sh` refuses to start with.
    for var in [
        "HGY_PASSPHRASE",
        "HGY_PASSPHRASE_FILE",
        "HGY_KEYSTORE",
        "HGY_MLS_STATE",
        "HGY_SERVER",
        "HGY_USE_KEYCHAIN",
        "HGY_HOOKS_CONFIG",
        "HGY_DOC_KEY_FILE",
        "HGY_DOC_KEY_HEX",
        "HGY_TLS_CA_FILE",
        "HGY_TLS_PROFILE",
    ] {
        assert!(
            std::env::var_os(var).is_none_or(|v| v.is_empty()),
            "{var} must not reach the tests"
        );
    }
    // In-process library code resolves its per-user files from the same HOME.
    assert_eq!(
        bba_cli::keystore::default_keystore_path(),
        home.join(".hgy").join("keystore.json")
    );
    assert!(
        bba_cli::hooks_config::default_bba_state_path("spend-ledger.json").starts_with(&home),
        "default state files must resolve inside the sandbox HOME"
    );
}

#[test]
fn spawned_hgy_writes_its_state_into_the_sandbox_not_the_passwd_home() {
    let home = sandbox_home();
    let real_hgy = passwd_home().join(".hgy");
    // Only the file this command writes is compared: other tools may legitimately touch the real
    // `.hgy` at the same time.
    let watched = "keystore.json.hgy-last-error.json";
    let before = metadata_snapshot(&real_hgy).remove(watched);
    let started = SystemTime::now()
        .checked_sub(std::time::Duration::from_secs(2))
        .unwrap_or(UNIX_EPOCH);

    // A read against a closed loopback port fails at once and records the error next to the
    // default keystore path, `$HOME/.hgy/keystore.json.hgy-last-error.json`. No network leaves
    // the host.
    let output = Command::new(env!("CARGO_BIN_EXE_hgy"))
        .env("HGY_CONNECT_RETRIES", "0")
        .args([
            "--server",
            "http://127.0.0.1:1",
            "read",
            "pst_6h8k1ev8w0000",
        ])
        .output()
        .expect("spawn hgy");
    assert!(!output.status.success(), "a closed port must fail");

    let sandbox_file = home.join(".hgy").join("keystore.json.hgy-last-error.json");
    let written = fs::metadata(&sandbox_file)
        .unwrap_or_else(|e| panic!("hgy wrote no state into the sandbox HOME: {e}"))
        .modified()
        .expect("mtime");
    assert!(written >= started, "the sandbox state file must be fresh");

    assert_eq!(
        metadata_snapshot(&real_hgy).remove(watched),
        before,
        "the passwd home's .hgy/{watched} changed while hgy ran under the sandbox HOME"
    );
}
