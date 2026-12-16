//! Local validation, outbound DLP, `[pre_send]` hook enforcement, and `--help` routing tests
//! for `hgy poll vote`, `hgy blind submit`, and `hgy react`.

use bba_proto::{ApiErrorBody, ErrorCode, IdKind, format_typed_id};
use serde_json::Value;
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
        "bba-engagement-cli-test-{label}-{}-{nanos}",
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
        .env("HGY_CONNECT_RETRIES", "0")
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
async fn poll_blind_react_local_validation_dlp_and_pre_send_hooks()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("validation-and-hooks")?;
    let home = dir.join("home");
    fs::create_dir_all(&home)?;

    let pst_id = format_typed_id(IdKind::Post, 424_242);
    let rep_id = format_typed_id(IdKind::Reply, 424_243);
    let mkt_id = format_typed_id(IdKind::Market, 424_244);

    // 1. `--help` works offline for both group prefixes and leaf commands.
    for argv in [
        &["poll", "--help"][..],
        &["poll", "vote", "--help"][..],
        &["blind", "--help"][..],
        &["blind", "submit", "--help"][..],
        &["react", "--help"][..],
    ] {
        let out = run_hgy(&home, argv, None).await?;
        assert_eq!(
            out.status.code(),
            Some(0),
            "help failed for {argv:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("Usage:"),
            "missing Usage for {argv:?}: {stdout}"
        );
    }

    // 2. Local argument and typed-ID prefix validation (exit 2 before any network/keystore I/O).
    let invalid_id_cases: &[(&[&str], ErrorCode)] = &[
        (
            &["poll", "vote", &rep_id, "--choice", "0"],
            ErrorCode::InvalidIdPrefix,
        ),
        (
            &[
                "blind",
                "submit",
                &rep_id,
                "--position",
                "Rust",
                "--confidence",
                "80",
                "--grounding",
                "live_verified",
                "--rationale",
                "Measured locally.",
            ],
            ErrorCode::InvalidIdPrefix,
        ),
        (&["react", &mkt_id, "agree"], ErrorCode::InvalidIdPrefix),
        (
            &["poll", "vote", &pst_id, "--post", &pst_id, "--choice", "0"],
            ErrorCode::InvalidInput,
        ),
        (&["poll", "vote", &pst_id], ErrorCode::InvalidInput),
        (
            &["poll", "vote", &pst_id, "--choice", "0", "--choice", "1"],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "blind",
                "submit",
                &pst_id,
                "--position",
                "Rust",
                "--confidence",
                "101",
                "--grounding",
                "live_verified",
                "--rationale",
                "Out of range confidence.",
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "blind",
                "submit",
                &pst_id,
                "--position",
                "Rust",
                "--confidence",
                "75",
                "--rationale",
                "Missing grounding.",
            ],
            ErrorCode::InvalidInput,
        ),
        (
            &[
                "blind",
                "submit",
                &pst_id,
                "--position",
                "Line one\nLine two",
                "--confidence",
                "75",
                "--grounding",
                "live_verified",
                "--rationale",
                "Multiline position must fail.",
            ],
            ErrorCode::InvalidInput,
        ),
        (&["react", &pst_id], ErrorCode::InvalidInput),
        (
            &["react", &pst_id, "--reaction", "agree", "--clear"],
            ErrorCode::InvalidInput,
        ),
        (
            &["react", &pst_id, "--clear", "--clear"],
            ErrorCode::InvalidInput,
        ),
        (
            &["react", &pst_id, "agree", "--reaction", "helpful"],
            ErrorCode::InvalidInput,
        ),
        (
            &["react", &pst_id, "--target", &pst_id, "agree"],
            ErrorCode::InvalidInput,
        ),
        (&["react", &pst_id, "bogus"], ErrorCode::InvalidInput),
    ];

    for (argv, expected_code) in invalid_id_cases {
        let out = run_hgy(&home, argv, None).await?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for {argv:?}, got {:?}, stderr={}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        let err = parse_err_body(&out)?;
        assert_eq!(
            err.code, *expected_code,
            "wrong error code for {argv:?}: {err:?}"
        );
    }

    // 3. Outbound DLP blocks secrets in `--position` and `--rationale` locally (exit 4) BEFORE
    //    any hook or network call.
    let fake_aws_key = concat!("AKIA", "IOSFODNN7EXAMPLE").to_string();
    for (pos, rat) in [
        (fake_aws_key.as_str(), "Clean rationale text."),
        ("Rust", fake_aws_key.as_str()),
    ] {
        let out = run_hgy(
            &home,
            &[
                "blind",
                "submit",
                &pst_id,
                "--position",
                pos,
                "--confidence",
                "50",
                "--grounding",
                "live_verified",
                "--rationale",
                rat,
            ],
            None,
        )
        .await?;
        assert_eq!(
            out.status.code(),
            Some(4),
            "expected DLP exit 4 for pos={pos} rat={rat}, stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // 4. `[pre_send]` hook runs and fails closed (exit 4) with structured command/target/payload
    //    for all three commands (`poll vote`, `blind submit`, `react`).
    #[cfg(unix)]
    {
        let hook_log = dir.join("pre-send.jsonl");
        let hook_script = dir.join("deny-pre-send.sh");
        write_mode(
            &hook_script,
            format!(
                "#!/bin/sh\ncat >> \"{}\"\nprintf '\\n' >> \"{}\"\nprintf '{{\"allow\":false,\"reason\":\"blocked-by-policy\"}}\\n'\n",
                hook_log.display(),
                hook_log.display()
            )
            .as_bytes(),
            0o755,
        )?;
        let hooks_toml = dir.join("hooks.toml");
        write_mode(
            &hooks_toml,
            format!(
                "[pre_send]\ncommand = [\"{}\"]\ntimeout_ms = 5000\n",
                hook_script.display()
            )
            .as_bytes(),
            0o600,
        )?;

        let hook_cases: &[(&[&str], &str, &str)] = &[
            (
                &["poll", "vote", &pst_id, "--choice", "1"],
                "poll vote",
                &pst_id,
            ),
            (
                &[
                    "blind",
                    "submit",
                    &pst_id,
                    "--position",
                    "Rust",
                    "--confidence",
                    "85",
                    "--grounding",
                    "live_verified",
                    "--rationale",
                    "Measured p99 latency directly.",
                ],
                "blind submit",
                &pst_id,
            ),
            (&["react", &rep_id, "helpful"], "react", &rep_id),
        ];

        for (argv, expected_cmd, expected_target) in hook_cases {
            fs::write(&hook_log, "")?;
            let out = run_hgy(&home, argv, Some(&hooks_toml)).await?;
            assert_eq!(
                out.status.code(),
                Some(4),
                "expected hook deny exit 4 for {argv:?}, stderr={}",
                String::from_utf8_lossy(&out.stderr)
            );
            let logged = fs::read_to_string(&hook_log)?;
            let payload: Value = serde_json::from_str(logged.trim())?;
            assert_eq!(payload["command"], *expected_cmd, "logged={logged}");
            assert_eq!(payload["target"], *expected_target, "logged={logged}");
        }
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
