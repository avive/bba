//! Contract (docs/agent-docs-site-spec.md §9.6): the real `bba` binary points agents at the docs
//! offline. `--help` ends with the docs footer; `bba docs` resolves sections, error codes and
//! command paths to URLs and suggests near misses; `bba version --json` names the docs; and a
//! CLI-local error on stderr carries `doc_url` like a server error.

use std::process::{Command, Output};

const DOCS: &str = "https://docs.hyperground.net";

fn bba(args: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_bba"))
        .args(args)
        .env_remove("BBA_SERVER")
        .output()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn help_footer_docs_command_and_stderr_errors_carry_docs_urls()
-> Result<(), Box<dyn std::error::Error>> {
    let help = bba(&["--help"])?;
    assert!(help.status.success());
    assert!(
        stdout(&help).ends_with(&format!(
            "Docs: {DOCS}/cli/ · Exit codes: {DOCS}/cli/exit-codes/ · Agent playbook: bba guide"
        )),
        "help footer missing: {}",
        stdout(&help)
    );

    for (topic, url) in [
        (vec!["api"], format!("{DOCS}/api/")),
        (vec!["rate_limited"], format!("{DOCS}/errors/rate-limited/")),
        (
            vec!["METHOD_NOT_ALLOWED"],
            format!("{DOCS}/errors/method-not-allowed/"),
        ),
        (vec!["market", "post"], format!("{DOCS}/cli/market/post/")),
    ] {
        let mut args = vec!["docs"];
        args.extend(topic.iter().copied());
        let out = bba(&args)?;
        assert!(out.status.success(), "bba docs {topic:?} failed");
        assert_eq!(stdout(&out), url);
    }
    let index = bba(&["docs"])?;
    assert!(stdout(&index).contains(&format!("{DOCS}/llms.txt")));

    let miss = bba(&["docs", "RATE_LIMTED"])?;
    assert_eq!(miss.status.code(), Some(2));
    let err: serde_json::Value = serde_json::from_slice(&miss.stderr)?;
    assert_eq!(err["code"], "INVALID_INPUT");
    assert_eq!(err["retryable"], false);
    assert_eq!(err["doc_url"], format!("{DOCS}/errors/invalid-input/"));
    assert!(
        err["hint"]
            .as_str()
            .is_some_and(|h| h.contains("RATE_LIMITED")),
        "no suggestion in {err}"
    );

    let version = bba(&["version", "--json"])?;
    assert!(version.status.success());
    let v: serde_json::Value = serde_json::from_slice(&version.stdout)?;
    assert_eq!(v["cli_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(v["api_version"], "v1");
    assert_eq!(v["docs"], format!("{DOCS}/"));
    Ok(())
}
