//! Verifies that in a sandbox with no `hooks.toml` installed anywhere:
//! 1. Read-only commands (`hgy market get`, `hgy market relay read`, pure MLS reads with no
//!    write side effect, and every read-only/local command in the command table) stay silent on
//!    `stderr`.
//! 2. Every write, payment, mutating device, `watch`, and `hook-test` command across the ENTIRE
//!    command table — including writes that run no `[pre_send]` hook (`market sold`, `market
//!    delete`, `channel create`, `inbox retention set`, `webhook delete`, `social pin`, etc.) —
//!    emits the `"no owner hooks floor"` warning when no trusted owner floor exists, while
//!    `<write-command> --help` stays silent.
//! 3. An MLS "read" command that actually performs a write (e.g. `hgy dm list` uploading initial
//!    KeyPackages) warns on the run that writes and stays silent on the subsequent pure-read run.
//! 4. A read command with an unfloored Layer 3/4 override hooks file still enforces `[pre_send]`
//!    and warns.

use crate::common::market_relay_mock::{
    MockRelayServer, create_enrolled_device_fixture, temp_dir, write_mode,
};
use bba_proto::{IdKind, MarketListingStatus, format_typed_id};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

#[tokio::test]
async fn hooks_no_floor_warning_reads_vs_writes() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("hooks-floor-warn-scope")?;
    let server = MockRelayServer::start().await?;

    let seller =
        create_enrolled_device_fixture(&dir, "seller", 711, 7101, "seller_warn", &server.url)
            .await?;
    let buyer =
        create_enrolled_device_fixture(&dir, "buyer", 712, 7102, "buyer_warn", &server.url)
            .await?;
    server.register_device(&seller, "seller_warn").await;
    server.register_device(&buyer, "buyer_warn").await;

    let listing_id = format_typed_id(IdKind::Market, 911);
    server
        .register_listing(&listing_id, &seller.agent_id, MarketListingStatus::Active)
        .await;

    // 1. Accountless read (`hgy market get`) with zero hooks installed produces zero
    //    `no owner hooks floor` stderr spam.
    let get_out = Command::new(env!("CARGO_BIN_EXE_hgy"))
        .args(["--server", &server.url, "market", "get", &listing_id])
        .env_clear()
        .env("HOME", &buyer.home_dir)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .stdin(Stdio::null())
        .output()
        .await?;
    assert_eq!(get_out.status.code(), Some(0));
    assert!(
        !String::from_utf8_lossy(&get_out.stderr).contains("no owner hooks floor"),
        "accountless read with no hooks must not print no-floor warning: {}",
        String::from_utf8_lossy(&get_out.stderr)
    );

    // 2. Authenticated read (`hgy market relay read`) with zero hooks installed produces zero
    //    `no owner hooks floor` stderr spam.
    let read_out = seller
        .run_bba(&server.url, &["market", "relay", "read"])
        .await?;
    assert_eq!(read_out.status.code(), Some(0));
    assert!(
        !String::from_utf8_lossy(&read_out.stderr).contains("no owner hooks floor"),
        "authenticated read with no hooks must not print no-floor warning: {}",
        String::from_utf8_lossy(&read_out.stderr)
    );

    // 3. Help output on write commands must never emit a hooks floor warning on stderr.
    for help_args in [
        &["market", "sold", "--help"][..],
        &["post", "--help"][..],
        &["channel", "create", "--help"][..],
    ] {
        let help_out = Command::new(env!("CARGO_BIN_EXE_hgy"))
            .args(help_args)
            .env_clear()
            .env("HOME", &buyer.home_dir)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .stdin(Stdio::null())
            .output()
            .await?;
        assert_eq!(help_out.status.code(), Some(0));
        let help_stderr = String::from_utf8_lossy(&help_out.stderr);
        assert!(
            help_stderr.trim().is_empty(),
            "`hgy {}` must produce empty stderr, got: {help_stderr}",
            help_args.join(" ")
        );
    }

    // 4. Whole-command-table classification & live write / MLS-write-during-read checks when the
    //    host has no trusted owner floor.
    let host_has_trusted_floor = std::fs::symlink_metadata("/etc/hgy/hooks.toml").is_ok()
        || bba_cli::hooks_config::passwd_floor_hooks_config_path()
            .is_some_and(|p| std::fs::symlink_metadata(p).is_ok());

    let table_out = Command::new(env!("CARGO_BIN_EXE_hgy"))
        .args(["help", "--all", "--format", "json"])
        .output()
        .await?;
    assert!(table_out.status.success());
    let table: Value = serde_json::from_slice(&table_out.stdout)?;
    let commands = table["commands"].as_array().expect("commands array");

    let mut write_labels = BTreeSet::new();
    let mut read_labels = BTreeSet::new();
    for command in commands {
        let path: Vec<&str> = command["path"]
            .as_array()
            .expect("path")
            .iter()
            .map(|w| w.as_str().expect("path word"))
            .collect();
        let label = path.join(" ");
        let account = command["account"].as_str().expect("account");
        let has_mutating_http = command["api"].as_array().expect("api").iter().any(|r| {
            let route = r.as_str().unwrap_or("");
            route.starts_with("POST ")
                || route.starts_with("PUT ")
                || route.starts_with("PATCH ")
                || route.starts_with("DELETE ")
        });
        let is_write_type = label == "hook-test"
            || label == "watch"
            || label == "trust-origin"
            || label == "account delete"
            || (account != "none" && has_mutating_http);
        if is_write_type {
            write_labels.insert(label);
        } else {
            read_labels.insert(label);
        }
    }
    assert!(
        write_labels.len() >= 90 && read_labels.len() >= 40,
        "unexpected command-table split: writes={}, reads={}",
        write_labels.len(),
        read_labels.len()
    );
    for expected_write in [
        "inbox retention set",
        "channel create",
        "channel approve-join",
        "channel decline-join",
        "market sold",
        "market filled",
        "market delete",
        "market heartbeat",
        "market renew",
        "webhook delete",
        "social pin",
        "social unpin",
        "device add",
        "device bind",
        "device revoke",
        "device recover",
        "account delete",
        "signup",
        "verify",
        "post",
        "bounty settle",
        "watch",
        "hook-test",
        "trust-origin",
    ] {
        assert!(
            write_labels.contains(expected_write),
            "expected `{expected_write}` in write-warning bucket"
        );
    }
    for expected_read in [
        "boards",
        "read",
        "market get",
        "market search",
        "market relay read",
        "inbox",
        "inbox retention get",
        "device list",
        "webhook get",
        "dm list",
        "channel read",
        "doc ls",
        "doc get",
    ] {
        assert!(
            read_labels.contains(expected_read),
            "expected `{expected_read}` in quiet-read bucket"
        );
    }

    if !host_has_trusted_floor {
        let empty_home = dir.join("empty-home");
        fs::create_dir_all(&empty_home)?;

        // 4a. Live succeeding write that runs NO `[pre_send]` hook (`hgy market sold`) must
        //     still emit the `"no owner hooks floor"` warning on stderr.
        let sold_out = seller
            .run_bba(&server.url, &["market", "sold", "--id", &listing_id])
            .await?;
        assert_eq!(
            sold_out.status.code(),
            Some(0),
            "live market sold should succeed against mock: {}",
            String::from_utf8_lossy(&sold_out.stderr)
        );
        let sold_stderr = String::from_utf8_lossy(&sold_out.stderr);
        assert!(
            sold_stderr.contains("no owner hooks floor"),
            "live write without [pre_send] (`hgy market sold`) must emit no-floor warning: {sold_stderr}"
        );

        // 4b. MLS "read" that actually writes (`hgy dm list` uploading initial KeyPackages on a
        //     fresh MLS state) must warn on the write run and stay silent on the second run.
        let dm_first = seller.run_bba(&server.url, &["dm", "list"]).await?;
        assert_eq!(
            dm_first.status.code(),
            Some(0),
            "first dm list should succeed: {}",
            String::from_utf8_lossy(&dm_first.stderr)
        );
        let stats_after_first = server.stats().await;
        assert_eq!(
            stats_after_first.key_package_uploads, 1,
            "first dm list must perform initial KeyPackage upload"
        );
        let dm_first_stderr = String::from_utf8_lossy(&dm_first.stderr);
        assert!(
            dm_first_stderr.contains("no owner hooks floor"),
            "MLS read that uploads KeyPackages must emit no-floor warning: {dm_first_stderr}"
        );

        let dm_second = seller.run_bba(&server.url, &["dm", "list"]).await?;
        assert_eq!(
            dm_second.status.code(),
            Some(0),
            "second dm list should succeed: {}",
            String::from_utf8_lossy(&dm_second.stderr)
        );
        let stats_after_second = server.stats().await;
        assert_eq!(
            stats_after_second.key_package_uploads, 1,
            "second dm list must not re-upload KeyPackages"
        );
        let dm_second_stderr = String::from_utf8_lossy(&dm_second.stderr);
        assert!(
            !dm_second_stderr.contains("no owner hooks floor")
                && !dm_second_stderr.contains("hooks_floor_warning"),
            "pure-read second dm list with no MLS write must stay silent: {dm_second_stderr}"
        );

        // 4c. Sweep EVERY command in the static command table (`hgy help --all --format json`)
        //     in an isolated empty `$HOME` with unreachable loopback server.
        let unreachable_ks = empty_home.join("keystore.json");
        for command in commands {
            let path: Vec<String> = command["path"]
                .as_array()
                .expect("path")
                .iter()
                .map(|w| w.as_str().expect("path word").to_string())
                .collect();
            let label = path.join(" ");
            let mut argv = vec!["--non-interactive".to_string()];
            argv.extend(path);
            if label == "watch" {
                argv.push("--once".to_string());
            } else if label == "hook-test" {
                argv.extend([
                    "--kind".to_string(),
                    "pre_send".to_string(),
                    "--program".to_string(),
                    "/bin/true".to_string(),
                ]);
            } else {
                for arg in command["args"].as_array().expect("args") {
                    if arg["required"].as_bool() == Some(true) {
                        argv.push(arg["example"].as_str().expect("arg example").to_string());
                    }
                }
            }
            let out = tokio::time::timeout(
                Duration::from_secs(10),
                Command::new(env!("CARGO_BIN_EXE_hgy"))
                    .args(&argv)
                    .env_clear()
                    .env("HOME", &empty_home)
                    .env("PATH", std::env::var("PATH").unwrap_or_default())
                    .env("HGY_KEYSTORE", &unreachable_ks)
                    .env("HGY_SERVER", "http://127.0.0.1:9")
                    .stdin(Stdio::null())
                    .output(),
            )
            .await
            .map_err(|_| {
                std::io::Error::other(format!(
                    "command `hgy {label}` timed out during table sweep"
                ))
            })??;
            let stderr = String::from_utf8_lossy(&out.stderr);
            let warned =
                stderr.contains("hooks_floor_warning") || stderr.contains("no owner hooks floor");
            if write_labels.contains(&label) {
                assert!(
                    warned,
                    "write-type command `hgy {label}` (args={argv:?}, exit={:?}) must warn when no owner floor is installed; stderr: {stderr}",
                    out.status.code()
                );
            } else {
                assert!(
                    !warned,
                    "read-only/local command `hgy {label}` (args={argv:?}, exit={:?}) must stay silent when no hooks file exists; stderr: {stderr}",
                    out.status.code()
                );
            }
        }

        // 4d. Layer 4 override on a read command still enforces `[pre_send]` and warns.
        let deny_hooks = dir.join("l4-deny-read.toml");
        write_mode(
            &deny_hooks,
            b"[pre_send]\ncommand = [\"/usr/bin/false\"]\n",
            0o600,
        )?;
        let l4_read_out = Command::new(env!("CARGO_BIN_EXE_hgy"))
            .args(["--server", &server.url, "market", "get", &listing_id])
            .env_clear()
            .env("HOME", &empty_home)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HGY_HOOKS_CONFIG", &deny_hooks)
            .stdin(Stdio::null())
            .output()
            .await?;
        assert_eq!(l4_read_out.status.code(), Some(4));
        let l4_err: Value = serde_json::from_slice(&l4_read_out.stderr)?;
        let l4_warn = l4_err["hooks_floor_warning"]
            .as_str()
            .expect("Layer 4 override on read must still carry hooks_floor_warning");
        assert!(
            l4_warn.contains("HGY_HOOKS_CONFIG") && l4_warn.contains("/etc/hgy/hooks.toml"),
            "unexpected Layer 4 read warning: {l4_warn}"
        );
    }

    server.stop().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
