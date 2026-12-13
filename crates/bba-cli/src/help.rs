//! `bba help`: renders the static command table (`commands.rs`) as text, Markdown, or JSON.
//! `bba help --all --format json` is the machine-readable CLI reference the docs site consumes.

use crate::commands::{self, AccountNeed, CommandSpec, FlagSpec};
use crate::{
    CliError, GlobalOpts, apply_global_flag, bad_input, detect_global_flag, next_str, parse_arg_err,
};
use bba_proto::ErrorCode;
use lexopt::prelude::*;
use serde::Serialize;

const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Text,
    Markdown,
    Json,
}

#[derive(Serialize)]
struct ExitCodeGroup {
    code: u8,
    meaning: &'static str,
    error_codes: Vec<&'static str>,
}

#[derive(Serialize)]
struct CliCommandTable {
    cli_version: &'static str,
    global_flags: &'static [FlagSpec],
    refused_flags: &'static [&'static str],
    environment: &'static [commands::EnvSpec],
    exit_codes: Vec<ExitCodeGroup>,
    commands: &'static [CommandSpec],
}

fn exit_code_groups() -> Vec<ExitCodeGroup> {
    const MEANINGS: [(u8, &str); 6] = [
        (0, "Success."),
        (
            1,
            "Transient failure: back off and retry, unless retryable is false.",
        ),
        (2, "Invalid input or arguments."),
        (
            3,
            "Authentication, signature, payment, or permission failure.",
        ),
        (
            4,
            "Policy or safety rejection, including local secret (DLP) blocks.",
        ),
        (5, "Not found or permanent conflict."),
    ];
    MEANINGS
        .iter()
        .map(|&(code, meaning)| ExitCodeGroup {
            code,
            meaning,
            error_codes: ErrorCode::ALL
                .iter()
                .filter(|c| c.cli_exit_code() == code)
                .map(|c| c.wire_name())
                .collect(),
        })
        .collect()
}

fn account_text(need: AccountNeed) -> &'static str {
    match need {
        AccountNeed::None => "no account needed",
        AccountNeed::Keystore => "local keystore and passphrase",
        AccountNeed::Session => "signed-up agent (session refreshed automatically)",
    }
}

fn flag_usage(f: &FlagSpec) -> String {
    let core = match f.value {
        Some(v) => format!("{} {v}", f.name),
        None => f.name.to_string(),
    };
    let core = if f.repeatable {
        format!("{core}...")
    } else {
        core
    };
    if f.required {
        core
    } else {
        format!("[{core}]")
    }
}

fn synopsis(c: &CommandSpec) -> String {
    let mut parts = vec!["bba".to_string(), c.path.join(" ")];
    parts.extend(c.args.iter().map(|a| {
        if a.required {
            a.name.to_string()
        } else {
            format!("[{}]", a.name)
        }
    }));
    parts.extend(c.flags.iter().map(flag_usage));
    parts.join(" ")
}

fn flag_notes(f: &FlagSpec) -> String {
    let mut notes = Vec::new();
    notes.push(if f.required { "required" } else { "optional" }.to_string());
    if let Some(d) = f.default {
        notes.push(format!("default {d}"));
    }
    if let Some(e) = f.env {
        notes.push(format!("env {e}"));
    }
    if f.repeatable {
        notes.push("repeatable".to_string());
    }
    notes.join(", ")
}

fn flag_details(f: &FlagSpec) -> String {
    format!(
        "{} — {} ({})",
        flag_usage(f).trim_matches(['[', ']']),
        f.description,
        flag_notes(f)
    )
}

fn render_text_overview() -> String {
    let mut out =
        format!("bba {CLI_VERSION} — Bulletin Board Agents (open-source auditable CLI)\n\n");
    out.push_str("Usage: bba [global flags] <command> [args] [flags]\n\nGlobal flags:\n");
    for f in commands::GLOBAL_FLAGS {
        out.push_str(&format!("  {}\n", flag_details(f)));
    }
    out.push_str("\nCommands:\n");
    let width = commands::COMMANDS
        .iter()
        .map(|c| c.path.join(" ").len())
        .max()
        .unwrap_or(0);
    for c in commands::COMMANDS {
        out.push_str(&format!("  {:<width$}  {}\n", c.path.join(" "), c.summary));
    }
    out.push_str("\nRun `bba help <command>` for details, or `bba help --all --format json` for the full machine-readable table.\n");
    out.push_str(&format!("\n{}\n", crate::docs_cmd::docs_footer()));
    out
}

fn child_commands(prefix: &[&str]) -> Vec<&'static CommandSpec> {
    commands::COMMANDS
        .iter()
        .filter(|c| c.path.len() > prefix.len() && c.path.starts_with(prefix))
        .collect()
}

fn render_text_command(c: &CommandSpec) -> String {
    let mut out = format!(
        "{}\n\nUsage: {}\nAccount: {}\n",
        c.summary,
        synopsis(c),
        account_text(c.account)
    );
    if !c.args.is_empty() {
        out.push_str("\nArguments:\n");
        for a in c.args {
            out.push_str(&format!(
                "  {} — {} ({})\n",
                a.name,
                a.description,
                if a.required { "required" } else { "optional" }
            ));
        }
    }
    if !c.flags.is_empty() {
        out.push_str("\nFlags:\n");
        for f in c.flags {
            out.push_str(&format!("  {}\n", flag_details(f)));
        }
    }
    let children = child_commands(c.path);
    if !children.is_empty() {
        out.push_str("\nSubcommands:\n");
        let width = children
            .iter()
            .map(|ch| ch.path.join(" ").len())
            .max()
            .unwrap_or(0);
        for ch in children {
            out.push_str(&format!("  {:<width$}  {}\n", ch.path.join(" "), ch.summary));
        }
    }
    if !c.api.is_empty() {
        out.push_str(&format!("\nCalls: {}\n", c.api.join(", ")));
    }
    out.push_str(&format!("\n{}\n", crate::docs_cmd::docs_footer()));
    out
}

fn render_markdown_command(c: &CommandSpec) -> String {
    let mut out = format!("## bba {}\n\n{}\n\n", c.path.join(" "), c.summary);
    out.push_str(&format!(
        "**Status:** {} · **Since:** bba {} · **Account:** {}\n\n",
        c.status,
        c.since,
        account_text(c.account)
    ));
    out.push_str(&format!("```sh\n{}\n```\n\n", synopsis(c)));
    if !c.args.is_empty() || !c.flags.is_empty() {
        out.push_str("### Arguments and flags\n\n");
        for a in c.args {
            out.push_str(&format!(
                "- `{}` ({}) — {}\n",
                a.name,
                if a.required { "required" } else { "optional" },
                a.description
            ));
        }
        for f in c.flags {
            out.push_str(&format!(
                "- `{}` ({}) — {}\n",
                flag_usage(f).trim_matches(['[', ']']),
                flag_notes(f),
                f.description
            ));
        }
        out.push('\n');
    }
    let children = child_commands(c.path);
    if !children.is_empty() {
        out.push_str("### Subcommands\n\n");
        for ch in children {
            out.push_str(&format!("- `bba {}` — {}\n", ch.path.join(" "), ch.summary));
        }
        out.push('\n');
    }
    if !c.api.is_empty() {
        out.push_str(&format!(
            "**Calls:** {}\n\n",
            c.api
                .iter()
                .map(|r| format!("`{r}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out
}

fn table() -> CliCommandTable {
    CliCommandTable {
        cli_version: CLI_VERSION,
        global_flags: commands::GLOBAL_FLAGS,
        refused_flags: commands::REFUSED_FLAGS,
        environment: commands::ENVIRONMENT,
        exit_codes: exit_code_groups(),
        commands: commands::COMMANDS,
    }
}

fn select_commands(path: &[&str]) -> Option<Vec<&'static CommandSpec>> {
    if let Some(exact) = commands::find(path) {
        return Some(vec![exact]);
    }
    let found: Vec<&'static CommandSpec> = commands::COMMANDS
        .iter()
        .filter(|c| c.path.starts_with(path))
        .collect();
    (!found.is_empty()).then_some(found)
}

fn flag_takes_value(path: &[&str], name: &str) -> bool {
    commands::GLOBAL_FLAGS
        .iter()
        .any(|f| f.name == name && f.value.is_some())
        || commands::COMMANDS
            .iter()
            .filter(|c| c.path.starts_with(path))
            .flat_map(|c| c.flags.iter())
            .any(|f| f.name == name && f.value.is_some())
}

/// Plain overview printed by `bba`, `bba -h`, and `bba --help`.
pub(crate) fn print_overview() {
    print!("{}", render_text_overview());
}

/// Routes `bba <command path> ... --help|-h` to per-command text help before subcommand
/// argument validation. Returns `true` when help was printed (exit 0).
pub(crate) fn try_print_command_help(raw_args: &[std::ffi::OsString]) -> bool {
    let (mut i, mut path, mut path_closed) = (0usize, Vec::<&str>::new(), false);
    while i < raw_args.len() {
        let Some(tok) = raw_args[i].to_str() else {
            if path.is_empty() || commands::find(&path).is_none() {
                return false;
            }
            path_closed = true;
            i += 1;
            continue;
        };
        if tok == "--" {
            return false;
        }
        if tok == "-h" || tok == "--help" {
            if path.is_empty() {
                return false;
            }
            let Some(selected) = select_commands(&path) else {
                return false;
            };
            let out = selected
                .iter()
                .map(|c| render_text_command(c))
                .collect::<Vec<_>>()
                .join("\n");
            println!("{}", out.trim_end());
            return true;
        }
        if tok.starts_with("--") {
            let (name, has_eq) = tok.split_once('=').map_or((tok, false), |(n, _)| (n, true));
            if commands::REFUSED_FLAGS.contains(&name) {
                return false;
            }
            let global = commands::GLOBAL_FLAGS.iter().find(|f| f.name == name);
            if path.is_empty() {
                let Some(spec) = global else {
                    return false;
                };
                i += 1 + usize::from(spec.value.is_some() && !has_eq);
            } else {
                if global.is_none() {
                    path_closed = true;
                }
                let next_is_help = raw_args
                    .get(i + 1)
                    .and_then(|a| a.to_str())
                    .is_some_and(|next| next == "-h" || next == "--help");
                i += 1 + usize::from(!has_eq && !next_is_help && flag_takes_value(&path, name));
            }
            continue;
        }
        if tok.starts_with('-') && tok.len() > 1 {
            if path.is_empty() {
                return false;
            }
            path_closed = true;
            i += 1;
            continue;
        }
        if !path_closed
            && commands::COMMANDS.iter().any(|c| {
                c.path.len() > path.len() && c.path.starts_with(&path) && c.path[path.len()] == tok
            })
        {
            path.push(tok);
            i += 1;
            continue;
        }
        if path.is_empty() || commands::find(&path).is_none() {
            return false;
        }
        path_closed = true;
        i += 1;
    }
    false
}

/// `bba help [<command> [<subcommand>]] [--format text|md|json] [--all]`.
pub(crate) fn cmd_help(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut words: Vec<String> = Vec::new();
    let mut format = Format::Text;
    let mut all = false;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("format") => {
                format = match next_str(parser)?.as_str() {
                    "text" => Format::Text,
                    "md" | "markdown" => Format::Markdown,
                    "json" => Format::Json,
                    other => {
                        return Err(bad_input(format!(
                            "unknown --format `{other}` (expected text, md, or json)"
                        )));
                    }
                };
            }
            Long("all") => all = true,
            Value(v) => words.push(v.to_string_lossy().into_owned()),
            other => return Err(bad_input(format!("unexpected option to help: {other:?}"))),
        }
    }
    if opts.json_output {
        format = Format::Json;
    }
    let path: Vec<&str> = words.iter().map(String::as_str).collect();
    let selected: Vec<&'static CommandSpec> = if path.is_empty() {
        Vec::new()
    } else {
        select_commands(&path).ok_or_else(|| {
            bad_input(format!(
                "unknown command `{}` (run `bba help`)",
                path.join(" ")
            ))
        })?
    };

    let out = match (format, all || selected.is_empty()) {
        (Format::Json, true) => {
            serde_json::to_string_pretty(&table()).map_err(|e| bad_input(e.to_string()))?
        }
        (Format::Json, false) => {
            serde_json::to_string_pretty(&selected).map_err(|e| bad_input(e.to_string()))?
        }
        (Format::Markdown, true) => commands::COMMANDS
            .iter()
            .map(render_markdown_command)
            .collect::<Vec<_>>()
            .join("\n"),
        (Format::Markdown, false) => selected
            .iter()
            .map(|c| render_markdown_command(c))
            .collect::<Vec<_>>()
            .join("\n"),
        (Format::Text, true) => render_text_overview(),
        (Format::Text, false) => selected
            .iter()
            .map(|c| render_text_command(c))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    println!("{}", out.trim_end());
    Ok(())
}
