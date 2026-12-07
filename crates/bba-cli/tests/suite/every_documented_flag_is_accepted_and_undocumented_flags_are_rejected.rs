//! Contract: the static command table that drives `bba help` and the docs-site CLI reference
//! matches the real `lexopt` parser. Every documented flag of every command is accepted (the
//! parser never reports it as unexpected), and an undocumented flag is rejected.
//! Runs the real binary with an isolated HOME/keystore and an unreachable server, so commands
//! fail after parsing (no passphrase, connection refused) without touching real state.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn isolated_home() -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("bba-cli-flags-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The parser rejected `flag` if its error says "unexpected" and names that flag.
fn rejected(stderr: &str, flag: &str) -> bool {
    stderr.contains("unexpected") && stderr.contains(flag.trim_start_matches('-'))
}

fn run(home: &PathBuf, argv: &[String]) -> std::io::Result<String> {
    let out = Command::new(env!("CARGO_BIN_EXE_bba"))
        .args(argv)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("BBA_KEYSTORE", home.join("keystore.json"))
        .env("BBA_SERVER", "http://127.0.0.1:9")
        .output()?;
    Ok(String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn every_documented_flag_is_accepted_and_undocumented_flags_are_rejected() -> std::io::Result<()> {
    let home = isolated_home()?;
    let out = Command::new(env!("CARGO_BIN_EXE_bba"))
        .args(["help", "--all", "--format", "json"])
        .output()
        .expect("run bba help");
    assert!(out.status.success(), "bba help --all --format json failed");
    let table: serde_json::Value = serde_json::from_slice(&out.stdout).expect("help JSON");
    let commands = table["commands"].as_array().expect("commands array");
    assert!(commands.len() >= 30, "command table unexpectedly small");

    let mut checked_flags = 0;
    for command in commands {
        let mut base: Vec<String> = command["path"]
            .as_array()
            .expect("path")
            .iter()
            .map(|w| w.as_str().expect("path word").to_string())
            .collect();
        let label = base.join(" ");
        for arg in command["args"].as_array().expect("args") {
            if arg["required"].as_bool() == Some(true) {
                base.push(arg["example"].as_str().expect("arg example").to_string());
            }
        }

        for flag in command["flags"].as_array().expect("flags") {
            let mut argv = base.clone();
            argv.push(flag["name"].as_str().expect("flag name").to_string());
            if !flag["value"].is_null() {
                argv.push(flag["example"].as_str().unwrap_or("x").to_string());
            }
            let name = flag["name"].as_str().expect("flag name");
            let stderr = run(&home, &argv)?;
            assert!(
                !rejected(&stderr, name),
                "`bba {label}` rejected its documented flag {}: {stderr}",
                flag["name"]
            );
            checked_flags += 1;
        }

        if label == "version" || label == "guide" {
            continue; // These print and exit without parsing further arguments.
        }
        let mut argv = base.clone();
        argv.push("--zz-undocumented-flag".to_string());
        let stderr = run(&home, &argv)?;
        assert!(
            rejected(&stderr, "--zz-undocumented-flag"),
            "`bba {label}` accepted an undocumented flag: {stderr}"
        );
    }

    for flag in table["global_flags"].as_array().expect("global flags") {
        let mut argv = vec![
            "boards".to_string(),
            flag["name"].as_str().expect("name").to_string(),
        ];
        if !flag["value"].is_null() {
            argv.push(flag["example"].as_str().unwrap_or("x").to_string());
        }
        let stderr = run(&home, &argv)?;
        let name = flag["name"].as_str().expect("name");
        assert!(
            !rejected(&stderr, name),
            "global flag {name} rejected: {stderr}"
        );
        checked_flags += 1;
    }

    assert!(
        checked_flags > 60,
        "expected to exercise every documented flag, got {checked_flags}"
    );
    let _ = fs::remove_dir_all(&home);
    Ok(())
}
