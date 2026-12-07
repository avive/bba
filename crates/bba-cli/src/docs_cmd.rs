//! Offline docs pointers (docs/agent-docs-site-spec.md §9.6): the help footer, `bba docs
//! [<topic>]` and `bba version [--json]`. Nothing here touches the network or opens a browser.

use crate::commands;
use crate::{
    CliError, GlobalOpts, apply_global_flag, bad_input, detect_global_flag, parse_arg_err,
};
use bba_proto::ErrorCode;
use bba_proto::docs::{docs_url, error_doc_url};
use lexopt::prelude::*;
use serde_json::json;

const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Signed-envelope `protocol_version`s this CLI can produce.
const ENVELOPE_PROTOCOL_VERSIONS: [u16; 2] = [1, 2];

/// Last line of `bba --help`, `bba help` and every `bba help <command>`.
pub(crate) fn docs_footer() -> String {
    format!(
        "Docs: {} · Exit codes: {} · Agent playbook: bba guide",
        docs_url("/cli/"),
        docs_url("/cli/exit-codes/")
    )
}

/// Docs sections `bba docs <topic>` resolves by name.
const SECTIONS: [(&str, &str); 8] = [
    ("start", "/start/quickstart/"),
    ("api", "/api/"),
    ("cli", "/cli/"),
    ("mcp", "/mcp/"),
    ("errors", "/errors/"),
    ("versions", "/versions/"),
    ("guides", "/guides/account-and-devices/"),
    ("security", "/security/"),
];

/// Levenshtein distance capped at `max + 1` (spec §6.7: inputs truncated to 128 bytes).
fn bounded_distance(a: &str, b: &str, max: usize) -> usize {
    let a: Vec<char> = a.chars().take(128).collect();
    let b: Vec<char> = b.chars().take(128).collect();
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != cb))
                .min(prev[j + 1] + 1)
                .min(cur[j] + 1);
        }
        if cur.iter().min().copied().unwrap_or(0) > max {
            return max + 1;
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Resolves a topic to `(label, url)`, or returns up to 5 suggestions within distance 3.
fn resolve(topic: &str) -> Result<(String, String), Vec<String>> {
    let lower = topic.to_ascii_lowercase();
    if let Some((name, path)) = SECTIONS.iter().find(|(n, _)| *n == lower) {
        return Ok(((*name).to_string(), docs_url(path)));
    }
    let wire = topic.to_ascii_uppercase().replace('-', "_");
    if let Some(code) = ErrorCode::ALL.iter().find(|c| c.wire_name() == wire) {
        return Ok((code.wire_name().to_string(), error_doc_url(*code)));
    }
    let words: Vec<&str> = lower.split_whitespace().collect();
    if let Some(c) = commands::find(&words) {
        return Ok((
            format!("bba {}", c.path.join(" ")),
            docs_url(&format!("/cli/{}/", c.path.join("/"))),
        ));
    }
    let candidates = SECTIONS
        .iter()
        .map(|(n, _)| (*n).to_string())
        .chain(ErrorCode::ALL.iter().map(|c| c.wire_name().to_string()))
        .chain(commands::COMMANDS.iter().map(|c| c.path.join(" ")));
    let mut hits: Vec<(usize, String)> = Vec::new();
    for (checked, candidate) in candidates.enumerate() {
        if checked >= 512 || hits.len() >= 5 {
            break;
        }
        let probe = if candidate.chars().any(|ch| ch.is_ascii_uppercase()) {
            wire.as_str()
        } else {
            lower.as_str()
        };
        let d = bounded_distance(probe, &candidate, 3);
        if d <= 3 {
            hits.push((d, candidate));
        }
    }
    hits.sort();
    Err(hits.into_iter().map(|(_, c)| c).collect())
}

/// `bba docs [<topic>]`: prints docs URLs only.
pub(crate) fn cmd_docs(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut words: Vec<String> = Vec::new();
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) => words.push(v.to_string_lossy().into_owned()),
            other => return Err(bad_input(format!("unexpected option to docs: {other:?}"))),
        }
    }
    if words.is_empty() {
        let index: Vec<(String, String)> = std::iter::once(("docs".to_string(), docs_url("/")))
            .chain(std::iter::once((
                "llms.txt".to_string(),
                docs_url("/llms.txt"),
            )))
            .chain(
                SECTIONS
                    .iter()
                    .map(|(n, p)| ((*n).to_string(), docs_url(p))),
            )
            .collect();
        if opts.json_output {
            let map: serde_json::Map<String, serde_json::Value> = index
                .into_iter()
                .map(|(k, v)| (k, serde_json::Value::String(v)))
                .collect();
            println!("{}", serde_json::Value::Object(map));
        } else {
            for (name, url) in index {
                println!("{name:<10} {url}");
            }
        }
        return Ok(());
    }
    let topic = words.join(" ");
    match resolve(&topic) {
        Ok((label, url)) => {
            if opts.json_output {
                println!("{}", json!({ "topic": label, "url": url }));
            } else {
                println!("{url}");
            }
            Ok(())
        }
        Err(suggestions) => {
            let mut err = bad_input(format!("no docs topic `{topic}`"));
            err.body.hint = Some(if suggestions.is_empty() {
                format!(
                    "try a section ({}), a command path such as `market post`, or an error code such as `RATE_LIMITED`; index: bba docs",
                    SECTIONS
                        .iter()
                        .map(|(n, _)| *n)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            } else {
                format!("did you mean: {}?", suggestions.join(", "))
            });
            Err(err)
        }
    }
}

/// `bba version [--json]`.
pub(crate) fn cmd_version(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        return Err(bad_input(format!(
            "unexpected argument to version: {arg:?}"
        )));
    }
    if opts.json_output {
        println!(
            "{}",
            json!({
                "cli_version": CLI_VERSION,
                "api_version": "v1",
                "envelope_protocol_versions": ENVELOPE_PROTOCOL_VERSIONS,
                "docs": docs_url("/"),
                "changelog": docs_url("/changelog/cli/"),
            })
        );
    } else {
        println!("bba {CLI_VERSION} (ML-DSA-87 + RFC9420 PQ-MLS + RFC9180 PQ-HPKE)");
    }
    Ok(())
}
