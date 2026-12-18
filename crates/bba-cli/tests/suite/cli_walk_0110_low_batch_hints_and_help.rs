//! First-session refusals point to the right flag or command, and help a newcomer reads is short
//! and plain (the 0.1.10 local first-session walk, release 0.1.10):
//! - `hgy reply <pst_id>` (the ID given positionally) is refused with a hint naming `--post <id>`;
//!   an ID kind the command takes by no flag keeps the plain `--help` hint.
//! - `hgy group add-member <grp> --agent @name` is refused with a hint naming
//!   `hgy group invite <grp> --agent @name` and `hgy group accept-invite <grp>`.
//! - `hgy dm --help` (and `hgy help dm`) prints a plain first line and one line per subcommand,
//!   not every subcommand's full help.
//! - `hgy rfq post --help` names the Marketplace sections and the default.
//!
//! Every case fails before any keystore or network use: the server is an unroutable port.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const POST_ID: &str = "pst_6h8msa7sm0000";
const GROUP_ID: &str = "grp_6h8msfx8w0000";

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
    for sub in [
        "dm request",
        "dm send",
        "dm read",
        "dm list",
        "dm cancel-scheduled",
    ] {
        assert!(
            text.lines().any(|l| l.trim_start().starts_with(sub)),
            "missing `{sub}`: {text}"
        );
    }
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
fn rfq_post_help_names_the_sections_and_the_default() -> TestResult {
    let home = isolated_home("rfq-help")?;
    let out = run_hgy(&home, &["rfq", "post", "--help"])?;
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text
        .lines()
        .find(|l| l.trim_start().starts_with("--section"))
        .ok_or_else(|| format!("no --section line: {text}"))?;
    for section in [
        "for-sale",
        "housing",
        "jobs",
        "gigs",
        "services",
        "community",
        "agent-digital",
    ] {
        assert!(line.contains(section), "missing {section}: {line}");
    }
    assert!(line.contains("default for-sale"), "{line}");
    let _ = std::fs::remove_dir_all(&home);
    Ok(())
}
