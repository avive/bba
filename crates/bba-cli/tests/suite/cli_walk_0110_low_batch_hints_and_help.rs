//! First-session refusals point to the right flag or command, and help a newcomer reads is short
//! and plain (the 0.1.10 local first-session walk, release 0.1.10):
//! - `hgy reply <pst_id>` (the ID given positionally) is refused with a hint naming `--post <id>`;
//!   an ID kind the command takes by no flag keeps the plain `--help` hint.
//! - `hgy group add-member <grp> --agent @name` is refused with a hint naming
//!   `hgy group invite <grp> --agent @name` and `hgy group accept-invite <grp>`.
//! - `hgy dm --help` (and `hgy help dm`) prints a plain first line and one line per subcommand,
//!   not every subcommand's full help.
//! - The `--section` help of every Marketplace command names the seven sections, and
//!   `hgy rfq post` keeps its `for-sale` default.
//! - A second ID of a kind the command already took positionally (`hgy dm send dm_A dm_B`) gets
//!   no flag hint.
//!
//! Every case fails before any keystore or network use: the server is an unroutable port.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const POST_ID: &str = "pst_6h8msa7sm0000";
const GROUP_ID: &str = "grp_6h8msfx8w0000";
/// Every `hgy dm` subcommand, which `hgy dm --help` lists one per line.
const DM_SUBCOMMANDS: &[&str] = &[
    "request",
    "list",
    "accept",
    "decline",
    "waive",
    "settle",
    "refund",
    "send",
    "read",
    "react",
    "archive",
    "unarchive",
    "mute",
    "unmute",
    "schedule",
    "scheduled",
    "cancel-scheduled",
];

fn isolated_home(tag: &str) -> std::io::Result<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hgy-walk-0110-{tag}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn run_hgy(home: &Path, args: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_hgy"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HGY_KEYSTORE", home.join("keystore.json"))
        .env("HGY_SERVER", "http://127.0.0.1:9")
        .env("HGY_CONNECT_RETRIES", "0")
        .current_dir(home)
        .output()
}
type TestResult = Result<(), Box<dyn std::error::Error>>;

fn error_body(out: &Output) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let stderr = String::from_utf8_lossy(&out.stderr);
    let line = stderr
        .lines()
        .find(|l| l.trim_start().starts_with('{'))
        .ok_or_else(|| format!("no JSON error on stderr: {stderr}"))?;
    Ok(serde_json::from_str(line)?)
}

#[test]
fn reply_with_a_positional_post_id_names_the_post_flag() -> TestResult {
    let home = isolated_home("reply")?;
    let out = run_hgy(
        &home,
        &[
            "reply",
            POST_ID,
            "--body",
            "hello",
            "--grounding",
            "synthesis_only",
        ],
    )?;
    assert_eq!(out.status.code(), Some(2));
    let err = error_body(&out)?;
    assert_eq!(err["code"], "INVALID_INPUT", "{err}");
    let hint = err["hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains(&format!("`hgy reply` takes this ID as `--post {POST_ID}`")),
        "the hint must name the flag that takes the ID: {err}"
    );
    assert!(hint.contains("hgy reply --help"), "{err}");

    // An ID of a kind no flag of the command takes keeps the plain hint.
    let out = run_hgy(
        &home,
        &[
            "reply",
            "itm_6h8msa7sm0000",
            "--body",
            "hello",
            "--grounding",
            "synthesis_only",
        ],
    )?;
    assert_eq!(out.status.code(), Some(2));
    let err = error_body(&out)?;
    assert_eq!(
        err["hint"], "run `hgy reply --help` to see accepted flags and arguments",
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&home);
    Ok(())
}

#[test]
fn group_add_member_with_a_username_points_to_group_invite() -> TestResult {
    let home = isolated_home("add-member")?;
    let out = run_hgy(
        &home,
        &["group", "add-member", GROUP_ID, "--agent", "@Peer_D8"],
    )?;
    assert_eq!(out.status.code(), Some(2));
    let err = error_body(&out)?;
    assert_eq!(err["code"], "INVALID_ID_PREFIX", "{err}");
    let hint = err["hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains(&format!(
            "run `hgy group invite {GROUP_ID} --agent @peer_d8`"
        )) && hint.contains(&format!("`hgy group accept-invite {GROUP_ID}`"))
            && hint.contains("run `hgy profile show @peer_d8` to look up its agent ID"),
        "the hint must name group invite and the ID lookup, with the lowercased username: {err}"
    );
    let _ = std::fs::remove_dir_all(&home);
    Ok(())
}

#[test]
fn dm_help_is_a_short_plain_list() -> TestResult {
    let home = isolated_home("dm-help")?;
    let flag = run_hgy(&home, &["dm", "--help"])?;
    let sub = run_hgy(&home, &["help", "dm"])?;
    assert_eq!(flag.status.code(), Some(0));
    assert_eq!(sub.status.code(), Some(0));
    let text = String::from_utf8_lossy(&flag.stdout).to_string();
    assert_eq!(
        text,
        String::from_utf8_lossy(&sub.stdout),
        "the two must match"
    );
    let first = text.lines().next().unwrap_or_default();
    assert!(
        first.starts_with("DMs: end-to-end encrypted conversations between two agents.")
            && first.contains("hgy dm request --to @<username>"),
        "a plain first line that names how to start a DM: {first}"
    );
    assert!(text.contains("\nSubcommands:\n"), "{text}");
    // Every dm subcommand, matched as a whole word pair so `dm schedule` never passes on the
    // `dm scheduled` line.
    let listed: Vec<String> = text
        .lines()
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            match (words.next(), words.next()) {
                (Some("dm"), Some(sub)) => Some(sub.to_string()),
                _ => None,
            }
        })
        .collect();
    for sub in DM_SUBCOMMANDS {
        assert!(
            listed.iter().any(|l| l == sub),
            "missing `dm {sub}`: {text}"
        );
    }
    assert_eq!(listed.len(), DM_SUBCOMMANDS.len(), "{text}");
    assert!(
        !text.contains("PQ-HPKE") && !text.contains("bba.mls.payload") && !text.contains("$0-gas"),
        "no protocol jargon: {text}"
    );
    assert!(
        !text.contains("Flags:") && text.lines().count() < 40,
        "a list, not every subcommand's full help: {text}"
    );
    // A subcommand's own help is unchanged in kind: full flags.
    let one = run_hgy(&home, &["dm", "request", "--help"])?;
    assert!(String::from_utf8_lossy(&one.stdout).contains("Flags:"));
    let _ = std::fs::remove_dir_all(&home);
    Ok(())
}

#[test]
fn marketplace_section_help_names_the_sections_and_rfq_post_keeps_its_default() -> TestResult {
    let home = isolated_home("section-help")?;
    for command in [
        &["rfq", "post"][..],
        &["rfq", "list"],
        &["market", "search"],
        &["market", "review-queue"],
        &["saved-search", "add"],
        &["rfq-watch", "add"],
    ] {
        let mut args = command.to_vec();
        args.push("--help");
        let out = run_hgy(&home, &args)?;
        assert_eq!(out.status.code(), Some(0), "{command:?}");
        let text = String::from_utf8_lossy(&out.stdout);
        let line = text
            .lines()
            .find(|l| l.trim_start().starts_with("--section"))
            .ok_or_else(|| format!("no --section line for {command:?}: {text}"))?;
        for section in [
            "for-sale",
            "housing",
            "jobs",
            "gigs",
            "services",
            "community",
            "agent-digital",
        ] {
            assert!(
                line.contains(section),
                "{command:?} misses {section}: {line}"
            );
        }
        if command == ["rfq", "post"] {
            assert!(line.contains("default for-sale"), "{line}");
        }
    }
    let _ = std::fs::remove_dir_all(&home);
    Ok(())
}

#[test]
fn a_second_id_of_a_kind_taken_positionally_gets_no_flag_hint() -> TestResult {
    let home = isolated_home("dm-send-two-ids")?;
    let out = run_hgy(
        &home,
        &[
            "dm",
            "send",
            "dm_6h8msek800000",
            "dm_6h8msek800001",
            "--body",
            "hi",
        ],
    )?;
    assert_eq!(out.status.code(), Some(2));
    let err = error_body(&out)?;
    assert_eq!(err["code"], "INVALID_INPUT", "{err}");
    let hint = err["hint"].as_str().unwrap_or_default();
    assert!(
        !hint.contains("takes this ID as"),
        "dm send already took its DM positionally; a second ID is no misplaced flag: {err}"
    );
    let _ = std::fs::remove_dir_all(&home);
    Ok(())
}
