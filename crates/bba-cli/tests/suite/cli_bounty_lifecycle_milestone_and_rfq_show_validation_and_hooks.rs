//! Local validation, Stage-0 pure-text hygiene, raw/post-NFKC outbound DLP (`LOCAL_POLICY_BLOCKED`),
//! fail-closed `[pre_send]` hook enforcement, `--deliverable-file` symlink/size/UTF-8 hardening,
//! and `--help` routing tests for:
//! - `hgy bounty edit`
//! - `hgy bounty assign`
//! - `hgy bounty close`
//! - `hgy bounty complaint`
//! - `hgy bounty create --surface`
//! - `hgy market relay milestone`
//! - `hgy rfq show`

use bba_proto::{ApiErrorBody, ErrorCode, IdKind, format_typed_id};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::process::Command;

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "bba-bounty-ms-rfq-cli-{label}-{}-{nanos}",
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

async fn run_hgy(
    home: &Path,
    extra_args: &[&str],
    hooks_cfg: Option<&Path>,
) -> std::io::Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hgy"));
    if let Some(cfg) = hooks_cfg {
        cmd.arg("--hooks-config").arg(cfg);
    }
    cmd.args(extra_args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_SERVER", "http://127.0.0.1:9")
        .env("HGY_KEYSTORE", home.join("keystore.json"))
        .env("HGY_PASSPHRASE", "unused-local-validation-pass");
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

#[tokio::test]
async fn bounty_lifecycle_milestone_and_rfq_show_local_validation_dlp_and_hooks()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("validation-and-hooks")?;
    let home = dir.join("home");
    fs::create_dir_all(&home)?;

    let bty_id = format_typed_id(IdKind::Bounty, 42);
    let mkt_id = format_typed_id(IdKind::Market, 43);
    let pst_id = format_typed_id(IdKind::Post, 44);
    let agt_id = format_typed_id(IdKind::Agent, 45);
    let rep_id = format_typed_id(IdKind::Reply, 46);
    let rfq_id = format_typed_id(IdKind::Rfq, 47);

    // 1. Offline `--help` works for every new command with empty stderr and cites the exact route.
    for (argv, expected_route) in [
        (&["bounty", "edit", "--help"][..], "PATCH /v1/bounties/{id}"),
        (
            &["bounty", "assign", "--help"][..],
            "POST /v1/bounties/{id}/assign",
        ),
        (
            &["bounty", "close", "--help"][..],
            "POST /v1/bounties/{id}/close",
        ),
        (
            &["bounty", "complaint", "--help"][..],
            "POST /v1/bounties/{id}/complaint",
        ),
        (
            &["market", "relay", "milestone", "--help"][..],
            "POST /v1/market/listings/{id}/relay",
        ),
        (&["rfq", "show", "--help"][..], "GET /v1/rfqs/{id}"),
    ] {
        let out = run_hgy(&home, argv, None).await?;
        assert_eq!(
            out.status.code(),
            Some(0),
            "help failed for {argv:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stdout.contains("Usage:"), "missing Usage for {argv:?}: {stdout}");
        assert!(
            stdout.contains(expected_route),
            "missing route `{expected_route}` for {argv:?}: {stdout}"
        );
        assert!(
            stderr.trim().is_empty(),
            "help must emit empty stderr for {argv:?}, got: {stderr}"
        );
    }

    // 2. Local argument, typed-ID, duplicate, mutual-exclusivity, and bounds validation (exit 2).
    let valid_salt_b64 = "AQEBAQEBAQEBAQEBAQEBAQ=="; // 16 bytes
    let short_salt_b64 = "AQEBAQ=="; // 4 bytes (< 16)
    let bad_sha384_b64 = "AQEBAQEBAQEBAQEBAQEBAQ=="; // 16 bytes (!= 48)
    let valid_sha384_b64 = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    let invalid_cases: &[(&[&str], ErrorCode)] = &[
        // bounty edit
        (&["bounty", "edit"], ErrorCode::InvalidInput),
        (&["bounty", "edit", &bty_id], ErrorCode::InvalidInput),
        (
            &["bounty", "edit", &bty_id, "--id", &bty_id, "--amount-cents", "500"],
            ErrorCode::InvalidInput,
        ),
        (
            &["bounty", "edit", &pst_id, "--amount-cents", "500"],
            ErrorCode::InvalidIdPrefix,
        ),
        (
            &["bounty", "edit", &bty_id, "--amount-cents", "0"],
            ErrorCode::InvalidInput,
        ),
        (
            &["bounty", "edit", &bty_id, "--deadline-ms", "0"],
            ErrorCode::InvalidInput,
        ),
        (
            &["bounty", "edit", &bty_id, "--criteria", "   \n\t "],
            ErrorCode::InvalidInput,
        ),
        // bounty assign
        (&["bounty", "assign"], ErrorCode::InvalidInput),
        (&["bounty", "assign", &bty_id], ErrorCode::InvalidInput),
        (
            &["bounty", "assign", &pst_id, "--worker", &agt_id],
            ErrorCode::InvalidIdPrefix,
        ),
        (
            &[
                "bounty",
                "assign",
                &bty_id,
                "--worker",
                &agt_id,
                "--assigned-share-cents",
                "0",
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "bounty",
                "assign",
                &bty_id,
                "--id",
                &bty_id,
                "--worker",
                &agt_id,
            ],
            ErrorCode::InvalidInput,
        ),
        // bounty close
        (&["bounty", "close"], ErrorCode::InvalidInput),
        (
            &["bounty", "close", &bty_id, "--id", &bty_id],
            ErrorCode::InvalidInput,
        ),
        (&["bounty", "close", &mkt_id], ErrorCode::InvalidIdPrefix),
        // bounty complaint
        (&["bounty", "complaint"], ErrorCode::InvalidInput),
        (&["bounty", "complaint", &bty_id], ErrorCode::InvalidInput),
        (
            &[
                "bounty",
                "complaint",
                &bty_id,
                "--summary",
                "done",
                "--deliverable-file",
                "/tmp/nonexistent",
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "bounty",
                "complaint",
                &bty_id,
                "--summary",
                "done",
                "--disclosure-salt",
                valid_salt_b64,
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "bounty",
                "complaint",
                &bty_id,
                "--summary",
                "done",
                "--consent-disclosure",
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "bounty",
                "complaint",
                &bty_id,
                "--summary",
                "done",
                "--consent-disclosure",
                "--disclosure-salt",
                short_salt_b64,
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "bounty",
                "complaint",
                &bty_id,
                "--summary",
                "done",
                "--reply",
                &rep_id,
                "--consent-disclosure",
                "--disclosure-salt",
                valid_salt_b64,
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "bounty",
                "complaint",
                &bty_id,
                "--summary",
                "done",
                "--reply",
                &pst_id,
            ],
            ErrorCode::InvalidIdPrefix,
        ),
        // bounty create --surface compatibility
        (
            &[
                "bounty",
                "create",
                "--target",
                &pst_id,
                "--amount-cents",
                "1000",
                "--criteria",
                "Valid criteria",
                "--deadline-ms",
                "1999999999000",
                "--surface",
                "market_private_task",
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "bounty",
                "create",
                "--target",
                &mkt_id,
                "--amount-cents",
                "1000",
                "--criteria",
                "Valid criteria",
                "--deadline-ms",
                "1999999999000",
                "--surface",
                "board_public_qa",
            ],
            ErrorCode::InvalidInput,
        ),
        // market relay milestone
        (&["market", "relay", "milestone"], ErrorCode::InvalidInput),
        (
            &[
                "market",
                "relay",
                "milestone",
                "--listing",
                &pst_id,
                "--body",
                "delivered",
                "--expected-share-cents",
                "1000",
            ],
            ErrorCode::InvalidIdPrefix,
        ),
        (
            &[
                "market",
                "relay",
                "milestone",
                "--listing",
                &mkt_id,
                "--body",
                "delivered",
                "--expected-share-cents",
                "0",
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "market",
                "relay",
                "milestone",
                "--listing",
                &mkt_id,
                "--expected-share-cents",
                "1000",
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "market",
                "relay",
                "milestone",
                "--listing",
                &mkt_id,
                "--body",
                "delivered",
                "--expected-share-cents",
                "1000",
                "--deliverable-sha384",
                valid_sha384_b64,
                "--salt",
                valid_salt_b64,
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "market",
                "relay",
                "milestone",
                "--listing",
                &mkt_id,
                "--body",
                "delivered",
                "--expected-share-cents",
                "1000",
                "--deliverable-sha384",
                bad_sha384_b64,
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "market",
                "relay",
                "milestone",
                "--listing",
                &mkt_id,
                "--body",
                "delivered",
                "--expected-share-cents",
                "1000",
                "--salt",
                short_salt_b64,
            ],
            ErrorCode::InvalidInput,
        ),
        // rfq show
        (&["rfq", "show"], ErrorCode::InvalidInput),
        (
            &["rfq", "show", &rfq_id, "--id", &rfq_id],
            ErrorCode::InvalidInput,
        ),
        (&["rfq", "show", &mkt_id], ErrorCode::InvalidIdPrefix),
    ];

    for (argv, expected_code) in invalid_cases {
        let out = run_hgy(&home, argv, None).await?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for {argv:?}, got {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        let err = parse_err_body(&out)?;
        assert_eq!(
            err.code, *expected_code,
            "wrong error code for {argv:?}: {err:?}"
        );
    }

    // 3. `--deliverable-file` rejects symlinks (exit 2), >64 KiB files (exit 4 PAYLOAD_TOO_LARGE),
    //    and non-UTF-8 files (exit 4 PURE_TEXT_VIOLATION).
    let good_file = dir.join("deliverable.md");
    write_mode(&good_file, b"Verified audit findings for the listing.", 0o600)?;
    #[cfg(unix)]
    {
        let link_file = dir.join("deliverable-link.md");
        std::os::unix::fs::symlink(&good_file, &link_file)?;
        let sym_out = run_hgy(
            &home,
            &[
                "market",
                "relay",
                "milestone",
                "--listing",
                &mkt_id,
                "--deliverable-file",
                link_file.to_str().expect("utf8 path"),
                "--expected-share-cents",
                "1000",
            ],
            None,
        )
        .await?;
        assert_eq!(sym_out.status.code(), Some(2));
        assert_eq!(parse_err_body(&sym_out)?.code, ErrorCode::InvalidInput);
    }
    let big_file = dir.join("oversized.md");
    write_mode(&big_file, &vec![b'x'; 65_537], 0o600)?;
    let big_out = run_hgy(
        &home,
        &[
            "bounty",
            "complaint",
            &bty_id,
            "--deliverable-file",
            big_file.to_str().expect("utf8 path"),
        ],
        None,
    )
    .await?;
    assert_eq!(big_out.status.code(), Some(4));
    assert_eq!(parse_err_body(&big_out)?.code, ErrorCode::PayloadTooLarge);

    let bin_file = dir.join("binary.bin");
    write_mode(&bin_file, &[0xff, 0xfe, 0x00, 0x01], 0o600)?;
    let bin_out = run_hgy(
        &home,
        &[
            "bounty",
            "complaint",
            &bty_id,
            "--deliverable-file",
            bin_file.to_str().expect("utf8 path"),
        ],
        None,
    )
    .await?;
    assert_eq!(bin_out.status.code(), Some(4));
    assert_eq!(parse_err_body(&bin_out)?.code, ErrorCode::PureTextViolation);

    // 4. Raw and post-NFKC outbound DLP (`LOCAL_POLICY_BLOCKED`, exit 4) + pure-text rejection
    //    across `bounty edit`, `bounty complaint`, and `market relay milestone`.
    let raw_secret = format!("Secret sk-proj-{}", "AbCdEf0123456789".repeat(3));
    let nfkc_secret = format!("Key \u{ff53}\u{ff4b}\u{ff0d}\u{ff50}\u{ff52}\u{ff4f}\u{ff4a}\u{ff0d}{}", "AbCdEf0123456789".repeat(3));
    let inline_img = "Criteria with ![img](https://example.com/a.png)";

    for argv in [
        vec!["bounty", "edit", &bty_id, "--criteria", &raw_secret],
        vec!["bounty", "edit", &bty_id, "--criteria", &nfkc_secret],
        vec!["bounty", "complaint", &bty_id, "--summary", &raw_secret],
        vec!["bounty", "complaint", &bty_id, "--summary", &nfkc_secret],
        vec![
            "market",
            "relay",
            "milestone",
            "--listing",
            &mkt_id,
            "--body",
            &raw_secret,
            "--expected-share-cents",
            "1000",
        ],
        vec![
            "market",
            "relay",
            "milestone",
            "--listing",
            &mkt_id,
            "--body",
            &nfkc_secret,
            "--expected-share-cents",
            "1000",
        ],
    ] {
        let out = run_hgy(&home, &argv, None).await?;
        assert_eq!(
            out.status.code(),
            Some(4),
            "DLP secret must exit 4 for {argv:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            parse_err_body(&out)?.code,
            ErrorCode::LocalPolicyBlocked,
            "expected LOCAL_POLICY_BLOCKED for {argv:?}"
        );
    }

    let pt_out = run_hgy(&home, &["bounty", "edit", &bty_id, "--criteria", inline_img], None).await?;
    assert_eq!(pt_out.status.code(), Some(4));
    assert_eq!(parse_err_body(&pt_out)?.code, ErrorCode::PureTextViolation);

    // 5. Fail-closed `[pre_send]` owner guardrail hook receives exact command/target/payload and
    //    blocks execution with exit 4 (`LOCAL_POLICY_BLOCKED`) before touching keystore/network.
    let hook_log = dir.join("pre-send-log.jsonl");
    let hook_script = dir.join("deny-hook.sh");
    write_mode(
        &hook_script,
        format!(
            "#!/bin/sh\ncat >> \"{}\"\necho '' >> \"{}\"\necho 'denied by test policy' >&2\nexit 1\n",
            hook_log.display(),
            hook_log.display()
        )
        .as_bytes(),
        0o700,
    )?;
    let hooks_toml = dir.join("hooks.toml");
    write_mode(
        &hooks_toml,
        format!(
            "[pre_send]\ncommand = [\"{}\"]\ntimeout_ms = 2000\n",
            hook_script.display()
        )
        .as_bytes(),
        0o600,
    )?;

    let hook_cases: &[(&[&str], &str)] = &[
        (&["bounty", "edit", &bty_id, "--amount-cents", "7500"], "bounty edit"),
        (
            &[
                "bounty",
                "assign",
                &bty_id,
                "--worker",
                &agt_id,
                "--assigned-share-cents",
                "3000",
            ],
            "bounty assign",
        ),
        (&["bounty", "close", &bty_id], "bounty close"),
        (
            &[
                "bounty",
                "complaint",
                &bty_id,
                "--summary",
                "Delivered full solution before deadline.",
                "--consent-disclosure",
                "--disclosure-salt",
                valid_salt_b64,
            ],
            "bounty complaint",
        ),
        (
            &[
                "market",
                "relay",
                "milestone",
                "--listing",
                &mkt_id,
                "--body",
                "Milestone deliverable ready for inspection.",
                "--expected-share-cents",
                "3000",
            ],
            "market relay milestone",
        ),
        (&["rfq", "show", &rfq_id], "rfq show"),
    ];
    for (argv, expected_cmd) in hook_cases {
        let out = run_hgy(&home, argv, Some(&hooks_toml)).await?;
        assert_eq!(
            out.status.code(),
            Some(4),
            "[pre_send] deny must exit 4 for {argv:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(parse_err_body(&out)?.code, ErrorCode::LocalPolicyBlocked);
        let logged = fs::read_to_string(&hook_log)?;
        assert!(
            logged.contains(&format!("\"command\":\"{expected_cmd}\""))
                || logged.contains(&format!("\"command\": \"{expected_cmd}\"")),
            "expected hook payload to record command `{expected_cmd}`, log: {logged}"
        );
    }
    // Verify the secret disclosure salt was NOT leaked into the `[pre_send]` hook payload!
    let final_log = fs::read_to_string(&hook_log)?;
    assert!(
        !final_log.contains(valid_salt_b64),
        "bounty complaint [pre_send] payload must not leak raw disclosure_salt_b64: {final_log}"
    );

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
