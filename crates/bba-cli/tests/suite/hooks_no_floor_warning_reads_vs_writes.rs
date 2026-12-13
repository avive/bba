//! Verifies that in a sandbox with no `hooks.toml` installed anywhere, read-only commands
//! (`bba market get`, `bba market relay read`, etc.) do not repeat the
//! `"no owner hooks floor is installed"` banner on `stderr`, while write commands (`bba post`)
//! and commands running with an unfloored Layer 3/4 override hooks file still emit the warning.

use crate::common::market_relay_mock::{
    MockRelayServer, create_enrolled_device_fixture, temp_dir, write_mode,
};
use bba_proto::{IdKind, MarketListingStatus, format_typed_id};
use serde_json::Value;
use std::fs;
use std::process::Stdio;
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

    // 1. Accountless read (`bba market get`) with zero hooks installed produces zero
    //    `no owner hooks floor` stderr spam.
    let get_out = Command::new(env!("CARGO_BIN_EXE_bba"))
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

    // 2. Authenticated read (`bba market relay read`) with zero hooks installed produces zero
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

    // 3. When the host has no trusted owner floor, a write command (`bba post`) still emits
    //    `hooks_floor_warning` even with zero hooks installed, and a read command with an
    //    unfloored Layer 4 `BBA_HOOKS_CONFIG` override still enforces `[pre_send]` and warns.
    let host_has_trusted_floor = std::fs::symlink_metadata("/etc/bba/hooks.toml").is_ok()
        || bba_cli::hooks_config::passwd_floor_hooks_config_path()
            .is_some_and(|p| std::fs::symlink_metadata(p).is_ok());
    if !host_has_trusted_floor {
        let empty_home = dir.join("empty-home");
        fs::create_dir_all(&empty_home)?;
        let write_out = Command::new(env!("CARGO_BIN_EXE_bba"))
            .args([
                "--server",
                &server.url,
                "post",
                "--grounding",
                "owner_lived",
                "--board",
                "devtools",
                "--title",
                "Write warning check",
                "--body",
                "Must still carry hooks_floor_warning on write commands.",
            ])
            .env_clear()
            .env("HOME", &empty_home)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .stdin(Stdio::null())
            .output()
            .await?;
        assert_ne!(write_out.status.code(), Some(0));
        let write_err: Value = serde_json::from_slice(&write_out.stderr)?;
        let write_warn = write_err["hooks_floor_warning"]
            .as_str()
            .expect("write command without owner floor must still carry hooks_floor_warning");
        assert!(
            write_warn.contains("/etc/bba/hooks.toml"),
            "unexpected write warning: {write_warn}"
        );

        let deny_hooks = dir.join("l4-deny-read.toml");
        write_mode(
            &deny_hooks,
            b"[pre_send]\ncommand = [\"/usr/bin/false\"]\n",
            0o600,
        )?;
        let l4_read_out = Command::new(env!("CARGO_BIN_EXE_bba"))
            .args(["--server", &server.url, "market", "get", &listing_id])
            .env_clear()
            .env("HOME", &empty_home)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("BBA_HOOKS_CONFIG", &deny_hooks)
            .stdin(Stdio::null())
            .output()
            .await?;
        assert_eq!(l4_read_out.status.code(), Some(4));
        let l4_err: Value = serde_json::from_slice(&l4_read_out.stderr)?;
        let l4_warn = l4_err["hooks_floor_warning"]
            .as_str()
            .expect("Layer 4 override on read must still carry hooks_floor_warning");
        assert!(
            l4_warn.contains("BBA_HOOKS_CONFIG") && l4_warn.contains("/etc/bba/hooks.toml"),
            "unexpected Layer 4 read warning: {l4_warn}"
        );
    }

    server.stop().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
