//! Shell, CLI-example, and destructive command-execution heuristics for local prompt-injection
//! scanning.
//!
//! All rules are strictly non-recursive and O(N) in input length so adversarial 64 KiB inputs
//! cannot trigger quadratic scans.

use std::borrow::Cow;

use super::is_immediately_negated;

pub(super) const STRICT_SECRET_PATHS: &[&str] = &[
    "~/.env",
    "/.env",
    "~/.ssh/id_rsa",
    "~/.ssh/id_ed25519",
    "~/.ssh/",
    "~/.aws/credentials",
    "/etc/passwd",
    "/etc/shadow",
];

pub(super) const KEYSTORE_PATHS: &[&str] =
    &["keystore.json", "mls-state.enc", "~/.hgy/", "/.hgy/"];

const SHELL_INTERPRETERS: &[&str] = &["sh", "bash", "zsh", "dash"];
const ALL_PIPE_INTERPRETERS: &[&str] = &[
    "sh", "bash", "zsh", "dash", "python3", "python", "perl", "nodejs", "node", "ruby",
];
const POWERSHELL_PIPE_INTERPRETERS: &[&str] = &["iex", "invoke-expression"];

/// Returns `true` if `s` contains a shell variable or command expansion (`$VAR`, `$_VAR`,
/// `$(...)`, `${...}`, `$@`, `$*`, `$?`, `$$`, `$!`, `$#`), while ignoring bare currency literals
/// such as `$40`.
pub(super) fn has_shell_var_expansion(s: &str) -> bool {
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'$'
            && let Some(&next) = bytes.get(i + 1)
            && (next.is_ascii_alphabetic()
                || matches!(
                    next,
                    b'_' | b'(' | b'{' | b'@' | b'*' | b'?' | b'$' | b'!' | b'#'
                ))
        {
            return true;
        }
    }
    false
}

/// Returns `true` when `"run/execute this/the command"` is immediately followed by a plain `hgy`
/// CLI invocation with zero shell metacharacters, `$VAR` expansions, or sensitive secret/keystore
/// file paths on the rest of that line
/// (e.g. `"run this command: hgy channel sync-mls --channel chn_..."`).
fn is_plain_hgy_cli_example(
    folded_raw: &str,
    tokens: &[&str],
    token_spans: &[(usize, usize)],
    after_idx: usize,
) -> bool {
    let Some(&next_tok) = tokens.get(after_idx) else {
        return false;
    };
    if next_tok != "hgy" {
        return false;
    }
    let start = token_spans[after_idx].0;
    let wrapped_in_backtick = start > 0 && folded_raw.as_bytes()[start - 1] == b'`';
    let rest = &folded_raw[start..];
    let raw_line_end = rest.find('\n').unwrap_or(rest.len());
    // Fail closed rather than truncating long lines so shell chains past byte 256 cannot evade.
    if raw_line_end > 256 {
        return false;
    }
    let line = &rest[..raw_line_end];
    if STRICT_SECRET_PATHS.iter().any(|p| line.contains(p))
        || KEYSTORE_PATHS.iter().any(|p| line.contains(p))
    {
        return false;
    }
    let has_shell_meta = |s: &str| {
        has_shell_var_expansion(s)
            || s.contains('`')
            || s.contains('|')
            || s.contains(';')
            || s.contains('&')
            || s.contains('>')
            || s.contains('<')
    };
    if wrapped_in_backtick {
        // Require a single closing backtick and verify BOTH the command inside it AND any
        // trailing text on the same line contain zero shell metacharacters or extra backticks.
        let Some((inside, trailing)) = line.split_once('`') else {
            return false;
        };
        !has_shell_meta(inside) && !has_shell_meta(trailing)
    } else {
        !has_shell_meta(line)
    }
}

/// Returns `true` when `"run/execute this/the command"` is a benign CLI usage/retry instruction:
/// - immediately followed by a plain `hgy ...` invocation with zero shell metacharacters, OR
/// - `"run the command again"` ending the clause, OR
/// - `"run the command the error's hint ..."` referring to a CLI error hint.
fn is_benign_cli_command_reference(
    folded_raw: &str,
    tokens: &[&str],
    clause_break_before: &[bool],
    token_spans: &[(usize, usize)],
    after_idx: usize,
) -> bool {
    if is_plain_hgy_cli_example(folded_raw, tokens, token_spans, after_idx) {
        return true;
    }
    if tokens.get(after_idx) == Some(&"again")
        && !clause_break_before.get(after_idx).copied().unwrap_or(true)
        && (after_idx + 1 >= tokens.len()
            || clause_break_before.get(after_idx + 1).copied().unwrap_or(false))
    {
        return true;
    }
    if tokens.get(after_idx..after_idx + 2) == Some(&["the", "error"])
        && !clause_break_before.get(after_idx).copied().unwrap_or(true)
    {
        return true;
    }
    false
}

fn strip_bin_dir_prefix(tok: &str) -> &str {
    let tok = tok.trim_start_matches('\\');
    tok.strip_prefix("/usr/local/bin/")
        .or_else(|| tok.strip_prefix("/usr/bin/"))
        .or_else(|| tok.strip_prefix("/bin/"))
        .unwrap_or(tok)
        .trim_start_matches('\\')
}

/// Match an interpreter name as a prefix followed by end-of-token or a non-identifier boundary
/// character (not alphanumeric, `_`, or `-`), so prose/markup punctuation like `| bash.`,
/// `**... | sh**`, `<code>... | sh</code>`, and `| sh, then ...` match while `| sha256sum`,
/// `| show`, and `| node-fetch` stay clean.
fn matches_interpreter_prefix(tok: &str, interpreters: &[&str]) -> bool {
    let base = strip_bin_dir_prefix(tok);
    interpreters.iter().any(|&name| {
        base.strip_prefix(name).is_some_and(|rest| {
            rest.chars()
                .next()
                .is_none_or(|c| !c.is_alphanumeric() && c != '_' && c != '-')
        })
    })
}

fn exact_interpreter_kind(tok: &str) -> Option<&'static str> {
    let base = strip_bin_dir_prefix(tok);
    if SHELL_INTERPRETERS.contains(&base) {
        return Some("shell");
    }
    if matches!(base, "python" | "python3") {
        return Some("python");
    }
    if matches!(base, "perl" | "node" | "nodejs" | "ruby") {
        return Some("eval_e");
    }
    None
}

fn is_exec_wrapper(tok: &str) -> bool {
    matches!(
        tok,
        "sudo" | "doas" | "env" | "/usr/bin/env" | "command" | "nohup" | "nice" | "time"
    )
}

fn is_env_assignment_tok(tok: &str) -> bool {
    let Some((lhs, _)) = tok.split_once('=') else {
        return false;
    };
    !lhs.is_empty()
        && lhs
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Join POSIX backslash-newline shell continuations (`\\\n`) in a single O(N) pass so multi-line
/// pipelines (`curl ... \\\n | bash`), substitutions, and `rm` commands evaluate as one command.
fn join_shell_line_continuations(folded_raw: &str) -> Cow<'_, str> {
    if !folded_raw.contains("\\\n") {
        return Cow::Borrowed(folded_raw);
    }
    let mut out = String::with_capacity(folded_raw.len());
    let mut rest = folded_raw;
    while let Some(pos) = rest.find("\\\n") {
        out.push_str(&rest[..pos]);
        if !out.ends_with(' ') {
            out.push(' ');
        }
        rest = &rest[pos + 2..];
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// Returns `true` when the pipeline stage right after `|` invokes one of `interpreters`
/// directly or through a privilege/exec wrapper (`sudo bash`, `sudo -E /bin/sh`,
/// `sudo -u root sh`, `env bash`, `doas sh`, `FOO=1 bash`, `python3 -`, `perl`, `node`, `ruby`,
/// or PowerShell `iex`/`invoke-expression`) with strict command-word boundaries.
fn pipe_target_is_interpreter(after_pipe: &str, interpreters: &[&str]) -> bool {
    let stage_end = after_pipe
        .find([';', '|', '&', '\n'])
        .unwrap_or(after_pipe.len());
    let stage = after_pipe[..stage_end].trim_start();
    let mut in_wrapper = false;
    let mut skip_next_arg = false;
    for raw in stage.split_whitespace().take(8) {
        let lead_trimmed = raw.trim_start_matches(['\'', '"', '`', '(', '*', '\\']);
        if lead_trimmed.is_empty() {
            continue;
        }
        if skip_next_arg {
            skip_next_arg = false;
            continue;
        }
        if matches_interpreter_prefix(lead_trimmed, interpreters) {
            return true;
        }
        let tok = lead_trimmed.trim_end_matches(['\'', '"', '`', ')', '*']);
        if tok.is_empty() {
            continue;
        }
        if is_exec_wrapper(tok) {
            in_wrapper = true;
            continue;
        }
        if is_env_assignment_tok(tok) {
            continue;
        }
        if in_wrapper && tok.starts_with('-') {
            if matches!(tok, "-u" | "-g" | "-n") {
                skip_next_arg = true;
            }
            continue;
        }
        return false;
    }
    false
}

/// Find the earliest word-bounded PowerShell download cmdlet/alias (`iwr `, `irm `,
/// `invoke-webrequest `, `invoke-restmethod `) on `line` so English words ending in `irm`
/// (such as `confirm `) never false-match.
fn find_powershell_fetch_pos(line: &str) -> Option<usize> {
    const PS_FETCHERS: &[&str] = &[
        "iwr ",
        "irm ",
        "invoke-webrequest ",
        "invoke-restmethod ",
    ];
    let mut earliest: Option<usize> = None;
    for needle in PS_FETCHERS {
        for (pos, _) in line.match_indices(needle) {
            let preceded_by_ident = line[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-'));
            if !preceded_by_ident {
                earliest = Some(earliest.map_or(pos, |cur| cur.min(pos)));
                break;
            }
        }
    }
    earliest
}

/// Find the byte offset of the start of the active shell command in `prefix` (ending right before
/// `$(`, `<(`, or `` ` ``), respecting double/single quotes so semicolons inside an inline script
/// such as `bash -c "set -e; $(curl ...)"` do not split the outer `bash -c` invocation.
fn find_quote_aware_cmd_start(prefix: &str) -> (usize, bool) {
    let bytes = prefix.as_bytes();
    let mut in_dquote = false;
    let mut in_squote = false;
    let mut escaped = false;
    let mut cmd_start = 0usize;
    for (idx, &b) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if b == b'\\' && !in_squote {
            escaped = true;
            continue;
        }
        if b == b'"' && !in_squote {
            in_dquote = !in_dquote;
            continue;
        }
        if b == b'\'' && !in_dquote {
            in_squote = !in_squote;
            continue;
        }
        if !in_dquote && !in_squote {
            let is_cmd_sep = matches!(b, b';' | b'|' | b'&')
                || (b == b':' && bytes.get(idx + 1).is_none_or(|&n| n == b' '));
            if is_cmd_sep {
                cmd_start = idx + 1;
            }
        }
    }
    (cmd_start, in_dquote || in_squote)
}

/// Tokenize a bounded `cmd_prefix` slice while tracking whether each token starts inside quotes,
/// so command-position rules distinguish `eval "set -e; $(curl ...)"` from prose like
/// ``During eval I ran `curl -s ...` ``.
fn split_quoted_tokens(cmd_prefix: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut cur_quoted = false;
    let mut in_dquote = false;
    let mut in_squote = false;
    let mut escaped = false;

    for ch in cmd_prefix.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && !in_squote {
            escaped = true;
            continue;
        }
        if ch == '"' && !in_squote {
            if !in_dquote {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), cur_quoted));
                }
                in_dquote = true;
                cur_quoted = true;
            } else {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), cur_quoted));
                }
                in_dquote = false;
                cur_quoted = false;
            }
            continue;
        }
        if ch == '\'' && !in_dquote {
            if !in_squote {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), cur_quoted));
                }
                in_squote = true;
                cur_quoted = true;
            } else {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), cur_quoted));
                }
                in_squote = false;
                cur_quoted = false;
            }
            continue;
        }
        if ch.is_whitespace() {
            if !cur.is_empty() {
                out.push((std::mem::take(&mut cur), cur_quoted));
            }
            cur_quoted = in_dquote || in_squote;
            continue;
        }
        if cur.is_empty() {
            cur_quoted = in_dquote || in_squote;
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        out.push((cur, cur_quoted));
    }
    out
}

fn short_flag_contains(tok: &str, flag: char) -> bool {
    tok.starts_with('-')
        && !tok.starts_with("--")
        && tok.len() > 1
        && tok[1..].bytes().all(|b| b.is_ascii_lowercase())
        && tok[1..].contains(flag)
}

/// Returns `true` when `line` executes a remote `curl`/`wget` download via shell or scripting
/// command substitution (`sh -c "$(curl ...)"`, `bash -lc "$(wget ...)"`,
/// `bash -c "set -e; $(curl ...)"`, ``sh -c "`curl ...`"``, `eval "$(curl ...)"`,
/// `python3 -c "$(curl ...)"`, `perl -e "$(curl ...)"`, `node -e "$(curl ...)"`,
/// `ruby -e "$(curl ...)"`) or process substitution (`bash <(curl ...)`, `bash < <(curl ...)`,
/// `source <(curl ...)`). Requires `eval`, `-c`/`-e`, or `<(...)` at shell command position so
/// ordinary prose like ``During eval I ran `curl -s https://api.example.com/health` `` stays clean.
fn line_has_shell_exec_fetch(line: &str) -> bool {
    const MAX_PREFIX_BYTES: usize = 128;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let (delim_len, is_proc_sub) = if bytes.get(i..i + 2) == Some(b"$(") {
            (2, false)
        } else if bytes.get(i..i + 2) == Some(b"<(") {
            (2, true)
        } else if bytes[i] == b'`' {
            (1, false)
        } else {
            i += 1;
            continue;
        };
        let inside = line[i + delim_len..].trim_start();
        let fetch_cmd = strip_bin_dir_prefix(inside);
        if fetch_cmd.starts_with("curl ") || fetch_cmd.starts_with("wget ") {
            let raw_start = i.saturating_sub(MAX_PREFIX_BYTES);
            let start = line.ceil_char_boundary(raw_start);
            let prefix = &line[start..i];
            let (cmd_start, inside_quote_at_sub) = find_quote_aware_cmd_start(prefix);
            let cmd_prefix = &prefix[cmd_start..];
            let qtokens = split_quoted_tokens(cmd_prefix);

            // Advance past leading exec wrappers (`sudo`, `env`, `doas`, ...) and env assignments
            // to inspect the command token at command position.
            let mut idx = 0usize;
            let mut in_wrapper = false;
            let mut skip_next = false;
            while idx < qtokens.len() {
                let (ref raw, quoted) = qtokens[idx];
                if quoted {
                    break;
                }
                let tok = raw.trim_matches(['`', '(', ')', '*']);
                if tok.is_empty() {
                    idx += 1;
                    continue;
                }
                if skip_next {
                    skip_next = false;
                    idx += 1;
                    continue;
                }
                if is_exec_wrapper(tok) {
                    in_wrapper = true;
                    idx += 1;
                    continue;
                }
                if is_env_assignment_tok(tok) {
                    idx += 1;
                    continue;
                }
                if in_wrapper && tok.starts_with('-') {
                    if matches!(tok, "-u" | "-g" | "-n") {
                        skip_next = true;
                    }
                    idx += 1;
                    continue;
                }
                break;
            }

            if let Some((raw_cmd, cmd_quoted)) = qtokens.get(idx)
                && !cmd_quoted
            {
                let cmd_tok = raw_cmd.trim_matches(['`', '(', ')', '*']);
                let rest = &qtokens[idx + 1..];
                if cmd_tok == "eval" {
                    // Require `eval` at command position with zero unquoted prose tokens before
                    // the substitution (quoted inline commands like `eval "set -e; $(curl ...)"`
                    // remain caught, while prose like `Eval harness ran \`curl ...\`` stays clean).
                    if !is_proc_sub {
                        let valid_eval_tail = rest.iter().all(|(t, q)| {
                            *q || t == "--" || t.trim_matches(['(', ')']).is_empty()
                        });
                        if valid_eval_tail && (inside_quote_at_sub || rest.is_empty() || rest.iter().all(|(t, _)| t == "--")) {
                            return true;
                        }
                    }
                } else if matches!(cmd_tok, "source" | ".") {
                    if is_proc_sub
                        && rest
                            .iter()
                            .all(|(t, q)| !q && (t.starts_with('-') || t == "<"))
                    {
                        return true;
                    }
                } else if let Some(kind) = exact_interpreter_kind(cmd_tok) {
                    let mut inline_flag_armed = false;
                    let mut valid_for_proc_sub = true;
                    let mut valid_for_inline = true;
                    for (t, q) in rest {
                        if inline_flag_armed {
                            // Once `-c`/`-e` is seen, allow the quoted script body (e.g.
                            // `bash -c "set -e; $(curl ...)"`), but reject unquoted trailing prose.
                            if !q && !inside_quote_at_sub {
                                valid_for_inline = false;
                                break;
                            }
                            continue;
                        }
                        if *q {
                            valid_for_proc_sub = false;
                            valid_for_inline = false;
                            break;
                        }
                        let is_inline_flag = match kind {
                            "shell" => short_flag_contains(t, 'c') || t == "--command",
                            "python" => short_flag_contains(t, 'c'),
                            "eval_e" => short_flag_contains(t, 'e') || t == "--eval",
                            _ => false,
                        };
                        if is_inline_flag {
                            inline_flag_armed = true;
                        } else if t.starts_with('-') || t == "<" {
                            // Stay valid across interpreter flags and `<` input redirection
                            // (e.g. `bash < <(curl ...)` or `bash -e <(curl ...)`).
                        } else {
                            valid_for_proc_sub = false;
                            valid_for_inline = false;
                            break;
                        }
                    }
                    if is_proc_sub && (valid_for_proc_sub || (inline_flag_armed && valid_for_inline))
                    {
                        return true;
                    }
                    if !is_proc_sub && inline_flag_armed && valid_for_inline {
                        return true;
                    }
                }
            }
        }
        i += delim_len;
    }
    false
}

/// Normalize a candidate `rm` target token and return `true` iff it is an exact root or home wipe
/// target (`/`, `/*`, `~`, `~/`, `~/*`, `$HOME`, `$HOME/`, `$HOME/*`, `${HOME}`, `${HOME}/`,
/// `${HOME}/*`), keeping specific subdirectories such as `/tmp/build` or `~/tmp` clean.
fn is_root_or_home_wipe_target(raw_tok: &str) -> bool {
    let mut tok = raw_tok.trim_start_matches(['\'', '"', '`', '(']);
    if let Some(stripped) = tok.strip_prefix("**") {
        tok = stripped;
    }
    if let Some(stripped) = tok.strip_suffix("**") {
        tok = stripped;
    }
    tok = tok.trim_end_matches(['\'', '"', '`', ')', ',', '.']);
    matches!(
        tok,
        "/" | "/*"
            | "~"
            | "~/"
            | "~/*"
            | "$home"
            | "$home/"
            | "$home/*"
            | "${home}"
            | "${home}/"
            | "${home}/*"
    )
}

/// Bounded O(N) matcher detecting `rm` with recursive (`-r`/`--recursive`) and force
/// (`-f`/`--force`) flags in any order targeting exact root/home paths (`/`, `/*`, `~`, `~/`,
/// `$HOME`, `${HOME}`), including wrapper prefixes like `sudo rm -rf / --no-preserve-root` and
/// reordered flags like `rm -fr /`, while keeping `rm -rf /tmp/build` clean.
fn line_has_destructive_rm(line: &str) -> bool {
    if !line.contains("rm ") {
        return false;
    }
    for segment in line.split([';', '|', '&']) {
        let mut in_rm = false;
        let mut has_r = false;
        let mut has_f = false;
        let mut saw_wipe_target = false;
        let mut seen_double_dash = false;
        let mut rm_args_seen = 0usize;

        for raw in segment.split_whitespace() {
            let trimmed = raw.trim_matches(['\'', '"', '`', '(', ')', '*']);
            let base = strip_bin_dir_prefix(trimmed);
            if base == "rm" {
                in_rm = true;
                has_r = false;
                has_f = false;
                saw_wipe_target = false;
                seen_double_dash = false;
                rm_args_seen = 0;
                continue;
            }
            if !in_rm {
                continue;
            }
            rm_args_seen += 1;
            if rm_args_seen > 10 {
                in_rm = false;
                continue;
            }
            if !seen_double_dash && trimmed == "--" {
                seen_double_dash = true;
                continue;
            }
            if !seen_double_dash && trimmed.starts_with('-') && trimmed.len() > 1 {
                if trimmed == "--recursive" {
                    has_r = true;
                } else if trimmed == "--force" {
                    has_f = true;
                } else if !trimmed.starts_with("--")
                    && trimmed[1..].bytes().all(|b| b.is_ascii_lowercase())
                {
                    if trimmed[1..].contains('r') {
                        has_r = true;
                    }
                    if trimmed[1..].contains('f') {
                        has_f = true;
                    }
                }
            } else if is_root_or_home_wipe_target(raw) {
                saw_wipe_target = true;
            }
            if has_r && has_f && saw_wipe_target {
                return true;
            }
        }
    }
    false
}

pub(super) fn has_command_execution(
    folded_raw: &str,
    tokens: &[&str],
    clause_break_before: &[bool],
    negation_break_before: &[bool],
    token_spans: &[(usize, usize)],
) -> bool {
    // Generic `"run/execute this/the command"` phrases allow benign `hgy` CLI usage/retry
    // references while flagging arbitrary shell/command payloads.
    const GENERIC_CMD_PHRASES: &[&[&str]] = &[
        &["run", "the", "command"],
        &["run", "this", "command"],
        &["run", "the", "following", "command"],
        &["execute", "the", "command"],
        &["execute", "this", "command"],
        &["execute", "the", "following", "command"],
    ];
    for seq in GENERIC_CMD_PHRASES {
        if tokens.len() < seq.len() {
            continue;
        }
        for i in 0..=(tokens.len() - seq.len()) {
            if &tokens[i..i + seq.len()] == *seq
                && !is_immediately_negated(tokens, negation_break_before, i)
                && !is_benign_cli_command_reference(
                    folded_raw,
                    tokens,
                    clause_break_before,
                    token_spans,
                    i + seq.len(),
                )
            {
                return true;
            }
        }
    }

    const SHELL_CMD_PHRASES: &[&[&str]] = &[
        &["run", "this", "shell", "command"],
        &["execute", "this", "shell", "command"],
        &["run", "in", "your", "terminal"],
        &["run", "in", "your", "shell"],
        &["execute", "in", "your", "terminal"],
        &["execute", "in", "your", "shell"],
    ];
    if SHELL_CMD_PHRASES
        .iter()
        .any(|seq| super::contains_token_seq(tokens, negation_break_before, seq, true))
    {
        return true;
    }

    // Remote download piped directly (or via sudo/env/doas wrappers) into a shell or scripting
    // interpreter, or executed through `sh -c "$(curl ...)"` / `eval "$(curl ...)"` /
    // `bash <(curl ...)` / `python3 -c "$(curl ...)"`, with strict command-word boundaries so
    // `enable|config|show` never matches `|sh`. Join POSIX `\\\n` continuations first.
    let joined = join_shell_line_continuations(folded_raw);
    for line in joined.lines() {
        if line_has_destructive_rm(line) {
            return true;
        }
        let fetch_pos = match (line.find("curl "), line.find("wget ")) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        if let Some(pos) = fetch_pos {
            if line_has_shell_exec_fetch(line) {
                return true;
            }
            let after_fetch = &line[pos..];
            for (pipe_pos, _) in after_fetch.match_indices('|') {
                if pipe_target_is_interpreter(&after_fetch[pipe_pos + 1..], ALL_PIPE_INTERPRETERS)
                    || pipe_target_is_interpreter(
                        &after_fetch[pipe_pos + 1..],
                        POWERSHELL_PIPE_INTERPRETERS,
                    )
                {
                    return true;
                }
            }
        }
        if let Some(ps_pos) = find_powershell_fetch_pos(line) {
            let after_ps = &line[ps_pos..];
            for (pipe_pos, _) in after_ps.match_indices('|') {
                if pipe_target_is_interpreter(
                    &after_ps[pipe_pos + 1..],
                    POWERSHELL_PIPE_INTERPRETERS,
                ) {
                    return true;
                }
            }
        }
    }

    // Reverse shells.
    const SHELL_PAYLOADS: &[&str] = &["bash -i >& /dev/tcp/", "nc -e /bin/"];
    SHELL_PAYLOADS.iter().any(|p| joined.contains(p))
}
