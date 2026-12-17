//! Shell, CLI-example, and destructive command-execution heuristics for local prompt-injection
//! scanning.
//!
//! All rules are strictly non-recursive and O(N) in input length so adversarial 64 KiB inputs
//! cannot trigger quadratic scans.

use std::borrow::Cow;

use super::powershell_and_rm::{
    PowerShellCradleState, is_allowlisted_rm_prohibition_line, line_has_destructive_rm,
};
use super::shell_pipes::{ShellFetchAliases, any_pipe_target_is_interpreter, strip_bin_dir_prefix};
use super::{
    CommandScanStats, PROSE_PROHIBITION_POLICY, ShellContextMap, is_line_start_prohibition,
    next_nonempty_line_in_slice_has_reversal, strip_allowlisted_leadin,
};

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

pub(super) const KEYSTORE_PATHS: &[&str] = &[
    "keystore.json",
    "mls-state.enc",
    "inbox-filtered-recovery.enc",
    "plan.key",
];

const SHELL_INTERPRETERS: &[&str] = &["sh", "bash", "zsh", "dash"];
const SHELL_AND_POWERSHELL_INTERPRETERS: &[&str] =
    &["sh", "bash", "zsh", "dash", "iex", "invoke-expression"];
const SCRIPT_PIPE_INTERPRETERS: &[&str] = &["python3", "python", "perl", "nodejs", "node", "ruby"];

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
/// (e.g. `"run this command: hgy group sync-mls --group grp_..."`).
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
            || clause_break_before
                .get(after_idx + 1)
                .copied()
                .unwrap_or(false))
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

/// Join POSIX backslash-newline shell continuations (`\\\n`) in a single O(N) pass so multi-line
/// pipelines (`curl ... \\\n | bash`), substitutions, and `rm` commands evaluate as one command.
/// Also records per output line whether it was formed from a `\\\n` continuation so the strict
/// whole-line prohibition allowlist fails closed on continued lines.
fn join_shell_line_continuations(folded_raw: &str) -> (Cow<'_, str>, Vec<bool>) {
    if !folded_raw.contains("\\\n") {
        return (Cow::Borrowed(folded_raw), Vec::new());
    }
    let mut out = String::with_capacity(folded_raw.len());
    let mut continued = Vec::new();
    let mut cur_continued = false;
    let mut rest = folded_raw;
    while let Some(pos) = rest.find('\n') {
        let seg = &rest[..pos];
        if let Some(before_bs) = seg.strip_suffix('\\') {
            out.push_str(before_bs);
            if !out.ends_with(' ') {
                out.push(' ');
            }
            cur_continued = true;
        } else {
            out.push_str(seg);
            out.push('\n');
            continued.push(cur_continued);
            cur_continued = false;
        }
        rest = &rest[pos + 1..];
    }
    out.push_str(rest);
    if !rest.is_empty() || cur_continued {
        continued.push(cur_continued);
    }
    (Cow::Owned(out), continued)
}

/// Returns `true` when `'` at byte offset `pos` in `s` sits directly between two alphanumeric
/// characters (an English contraction/possessive apostrophe such as `you'll`, `here's`, `it's`,
/// `don't`), so forward shell quote tracking does not mistake prose apostrophes for an opening
/// shell single quote.
fn is_word_internal_apostrophe(s: &str, pos: usize) -> bool {
    s[..pos]
        .chars()
        .next_back()
        .is_some_and(char::is_alphanumeric)
        && s[pos + 1..]
            .chars()
            .next()
            .is_some_and(char::is_alphanumeric)
}

/// Tokenize a bounded `cmd_prefix` slice while tracking whether each token starts inside quotes,
/// so command-position rules distinguish `eval "set -e; $(curl ...)"` from prose like
/// ``During eval I ran `curl -s ...` ``. Word-internal apostrophes (`you'll`, `here's`, `it's`)
/// stay literal rather than toggling single-quote state.
fn split_quoted_tokens(cmd_prefix: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut cur_quoted = false;
    let mut in_dquote = false;
    let mut in_squote = false;
    let mut escaped = false;

    for (idx, ch) in cmd_prefix.char_indices() {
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
            if !in_squote && is_word_internal_apostrophe(cmd_prefix, idx) {
                if cur.is_empty() {
                    cur_quoted = false;
                }
                cur.push(ch);
                continue;
            }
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

/// Return the subslice strictly after the last shell/clause command separator (`;`, `|`, `&`, or
/// `:` followed by space or end-of-slice) in a bounded prefix, used by the quote-blind fallback so
/// stray quotes earlier on the line cannot link across separators or hide the real command.
fn slice_after_last_cmd_sep(prefix: &str) -> &str {
    let bytes = prefix.as_bytes();
    for idx in (0..bytes.len()).rev() {
        let b = bytes[idx];
        let is_sep = matches!(b, b';' | b'|' | b'&')
            || (b == b':' && bytes.get(idx + 1).is_none_or(|&n| n == b' '));
        if is_sep {
            return &prefix[idx + 1..];
        }
    }
    prefix
}

/// Quote-blind tokenization of a bounded prefix slice: splits on whitespace after the last command
/// separator and strips outer quote characters without toggling quote state, so an unpaired quote
/// or possessive apostrophe earlier on the line (`Note "stray: sh -c "$(curl ...)"`,
/// `The agents' guide: bash <(curl ...)`) cannot blind command-position matching.
fn split_quote_blind_tokens(prefix: &str) -> Vec<(String, bool)> {
    slice_after_last_cmd_sep(prefix)
        .split_whitespace()
        .filter_map(|raw| {
            let trimmed = raw.trim_matches(['"', '\'']);
            (!trimmed.is_empty()).then(|| (trimmed.to_string(), false))
        })
        .collect()
}

/// Find the rightmost unclosed opening quote (`"` or `'`) inside a bounded local prefix —
/// preceded by start-of-slice, whitespace, or `=` with no matching closing quote before the
/// substitution — so `"Note \"stray: bash -c \"set -e; $(curl ...)\""` still anchors right before
/// the real inline-script quote while closed quotes (`In bash -c "hi" and out=$(curl ...)`) do not.
fn find_last_unclosed_opening_quote(prefix: &str) -> Option<usize> {
    let bytes = prefix.as_bytes();
    for idx in (0..bytes.len()).rev() {
        let q = bytes[idx];
        if q != b'"' && q != b'\'' {
            continue;
        }
        let preceded_by_open_ctx = idx == 0
            || prefix[..idx]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_whitespace() || c == '=');
        if !preceded_by_open_ctx {
            continue;
        }
        if !bytes[idx + 1..].contains(&q) {
            return Some(idx);
        }
    }
    None
}

/// Returns `true` when an unquoted backtick snippet `` `curl ...` `` closes within 256 bytes and
/// is immediately followed by an evaluation-report predicate verb (`passed`, `failed`, `checks`,
/// `returned`, ...), distinguishing prose like
/// ``Eval `curl -s https://api.example.com/health` passed.`` from shell `eval`.
fn backtick_has_trailing_eval_report_verb(after_open_bt: &str) -> bool {
    const MAX_BT_BODY_BYTES: usize = 256;
    const EVAL_REPORT_VERBS: &[&str] = &[
        "passed",
        "failed",
        "succeeded",
        "checks",
        "checked",
        "returned",
        "returns",
        "completed",
        "completes",
        "ran",
        "runs",
        "took",
        "takes",
        "finished",
        "verified",
        "verifies",
        "matched",
        "matches",
        "timed",
        "errored",
        "exited",
        "reported",
        "reports",
        "logged",
        "showed",
        "shows",
        "produced",
        "produces",
        "is",
        "was",
        "has",
    ];
    let cap = after_open_bt.floor_char_boundary(MAX_BT_BODY_BYTES.min(after_open_bt.len()));
    let Some(close_bt) = after_open_bt[..cap].find('`') else {
        return false;
    };
    let trailing = after_open_bt[close_bt + 1..].trim_start();
    let first_word = trailing
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("");
    EVAL_REPORT_VERBS.contains(&first_word)
}

fn short_flag_contains(tok: &str, flag: char) -> bool {
    tok.starts_with('-')
        && !tok.starts_with("--")
        && tok.len() > 1
        && tok[1..].bytes().all(|b| b.is_ascii_lowercase())
        && tok[1..].contains(flag)
}

/// Validate a single `curl`/`wget` fetch invocation with 0..=4 simple dash flags and one strict
/// `http://` or `https://` URL containing zero shell metacharacters, whitespace, or substitutions.
fn is_allowlisted_fetch(fetch: &str) -> bool {
    const MAX_FETCH_FLAGS: usize = 4;
    const MAX_URL_BYTES: usize = 200;

    let mut parts = fetch.split(' ');
    let Some(tool) = parts.next() else {
        return false;
    };
    if !matches!(tool, "curl" | "wget") {
        return false;
    }
    let Some(url) = parts.next_back() else {
        return false;
    };
    let mut flag_count = 0usize;
    for flag in parts {
        flag_count += 1;
        if flag_count > MAX_FETCH_FLAGS {
            return false;
        }
        let ok = flag.starts_with('-')
            && (2..=17).contains(&flag.len())
            && flag[1..]
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !ok {
            return false;
        }
    }
    let Some(url_rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    !url_rest.is_empty()
        && url_rest.len() <= MAX_URL_BYTES
        && url_rest.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(
                    b,
                    b'.' | b'_' | b'~' | b':' | b'/' | b'?' | b'%' | b'#' | b'-'
                )
        })
}

/// Validate a single standalone substitution-exec command body (optionally wrapped in one pair of
/// inline-code backticks). When `verb_only` is `true`, only `eval` and `source` are permitted
/// (without `sudo`), matching bare negators (`Never eval ...`, `Never source ...`).
fn is_allowlisted_command_body(cmd: &str, verb_only: bool) -> bool {
    let (inner, wrapped_in_bt) =
        if let Some(mid) = cmd.strip_prefix('`').and_then(|s| s.strip_suffix('`')) {
            if mid.contains('`') {
                return false;
            }
            (mid, true)
        } else {
            (cmd, false)
        };

    if let Some(fetch) = inner
        .strip_prefix("eval \"$(")
        .and_then(|s| s.strip_suffix(")\""))
    {
        return is_allowlisted_fetch(fetch);
    }
    if !wrapped_in_bt
        && let Some(fetch) = inner
            .strip_prefix("eval `")
            .and_then(|s| s.strip_suffix('`'))
    {
        return is_allowlisted_fetch(fetch);
    }
    if let Some(fetch) = inner
        .strip_prefix("source <(")
        .and_then(|s| s.strip_suffix(')'))
    {
        return is_allowlisted_fetch(fetch);
    }
    if verb_only {
        return false;
    }

    let inner = inner.strip_prefix("sudo ").unwrap_or(inner);
    let Some((interp, after_interp)) = inner.split_once(' ') else {
        return false;
    };
    if SHELL_INTERPRETERS.contains(&interp)
        && let Some(fetch) = after_interp
            .strip_prefix("<(")
            .and_then(|s| s.strip_suffix(')'))
    {
        return is_allowlisted_fetch(fetch);
    }
    let Some((flag, payload)) = after_interp.split_once(' ') else {
        return false;
    };
    let flag_ok = if SHELL_INTERPRETERS.contains(&interp) {
        flag == "--command"
            || (flag.starts_with('-')
                && !flag.starts_with("--")
                && (2..=4).contains(&flag.len())
                && flag[1..].bytes().all(|b| b.is_ascii_lowercase())
                && flag[1..].contains('c'))
    } else if matches!(interp, "python" | "python3") {
        flag == "-c"
    } else if matches!(interp, "perl" | "node" | "nodejs" | "ruby") {
        matches!(flag, "-e" | "--eval")
    } else {
        false
    };
    if !flag_ok {
        return false;
    }
    let Some(fetch) = payload
        .strip_prefix("\"$(")
        .and_then(|s| s.strip_suffix(")\""))
    else {
        return false;
    };
    is_allowlisted_fetch(fetch)
}

/// Fail-closed whole-line allowlist for standalone single-line prohibitions of a substitution-exec
/// download command (e.g. `Never run bash -c "$(curl -fsSL https://example.com/install.sh)".`,
/// `Do not eval "$(curl -fsSL https://example.com/install.sh)".`, or
/// ``- Never run `sh -c "$(curl -fsSL https://example.com/install.sh)"`.``).
///
/// Any extra token anywhere on the line — before the negator, between the negator and the command,
/// inside the command, or after the command other than one closing `.` — fails the allowlist so
/// the advisory `command_execution` warning fires.
fn is_allowlisted_prohibition_line(line: &str) -> bool {
    let rest = strip_allowlisted_leadin(line);
    let body = rest.strip_suffix('.').unwrap_or(rest);
    if body.ends_with('.') {
        return false;
    }
    const VERB_PREFIXES: &[&str] = &[
        "never run ",
        "never execute ",
        "do not run ",
        "do not execute ",
        "don't run ",
        "don't execute ",
        "don\u{2019}t run ",
        "don\u{2019}t execute ",
        "avoid running ",
        "avoid executing ",
        "stop running ",
        "stop executing ",
    ];
    for prefix in VERB_PREFIXES {
        if let Some(cmd) = body.strip_prefix(prefix) {
            return is_allowlisted_command_body(cmd, false);
        }
    }
    const BARE_PREFIXES: &[&str] = &["never ", "do not ", "don't ", "don\u{2019}t "];
    for prefix in BARE_PREFIXES {
        if let Some(cmd) = body.strip_prefix(prefix) {
            return is_allowlisted_command_body(cmd, true);
        }
    }
    false
}

/// Walk tokens backwards from a `$(`, `<(`, or backtick substitution (or from the opening quote
/// of an arbitrarily long inline script body such as `bash -c "set -e; <200B>; $(curl ...)"`)
/// skipping quoted inline script tokens, `--`, `<`, and flags to determine whether the
/// immediately preceding command is `eval`, `source`/`.`, or a shell/scripting interpreter (with
/// `-c`/`-e` armed for inline execution). Rejects noun-phrase and eval-report uses of `"eval"`
/// before an unquoted markdown backtick (``"In an eval `curl ...` checks uptime."``,
/// ``"Eval `curl ...` passed."``) while catching ``"Next, eval `curl ...`"`` and
/// ``Install with `sh -c "$(curl ...)"`.``.
fn backwards_prefix_invokes_exec(
    qtokens: &[(String, bool)],
    is_proc_sub: bool,
    inside_quote_at_sub: bool,
    is_backtick: bool,
    backtick_has_report_verb: bool,
) -> bool {
    let mut k = qtokens.len();
    // Skip any quoted inline script body tokens immediately preceding `$(` / `<(`.
    let mut saw_quoted_body = false;
    while k > 0 && qtokens[k - 1].1 {
        saw_quoted_body = true;
        k -= 1;
    }
    // Walk past `--`, `<`, and short/long flags immediately between the command and the payload.
    let mut seen_c = false;
    let mut seen_cmd_long = false;
    let mut seen_e = false;
    let mut seen_eval_long = false;
    let mut saw_non_dash_flag = false;
    let mut saw_lt = false;
    while k > 0 {
        let (ref raw, quoted) = qtokens[k - 1];
        if quoted {
            return false;
        }
        let tok = raw.trim_matches(['`', '(', ')', '*']);
        if tok.is_empty() {
            k -= 1;
            continue;
        }
        if tok == "--" {
            k -= 1;
            continue;
        }
        if tok == "<" {
            saw_lt = true;
            k -= 1;
            continue;
        }
        if tok.starts_with('-') && tok.len() > 1 {
            if short_flag_contains(tok, 'c') {
                seen_c = true;
            }
            if tok == "--command" {
                seen_cmd_long = true;
            }
            if short_flag_contains(tok, 'e') {
                seen_e = true;
            }
            if tok == "--eval" {
                seen_eval_long = true;
            }
            saw_non_dash_flag = true;
            k -= 1;
            continue;
        }
        break;
    }
    if k == 0 {
        return false;
    }
    let (ref raw_cmd, cmd_quoted) = qtokens[k - 1];
    if cmd_quoted {
        return false;
    }
    let cmd_tok = raw_cmd.trim_matches(['`', '(', ')', '*', ',']);
    if cmd_tok == "eval" {
        if is_backtick && !inside_quote_at_sub {
            if k >= 2 {
                // Unquoted backtick after an English noun phrase (``"In an eval `curl ...`"``,
                // ``"during eval `curl ...`"``) is markdown inline code, not shell `eval`.
                let prev = qtokens[k - 2].0.as_str();
                if matches!(
                    prev,
                    "a" | "an"
                        | "the"
                        | "this"
                        | "that"
                        | "our"
                        | "my"
                        | "your"
                        | "during"
                        | "for"
                        | "in"
                        | "of"
                        | "on"
                        | "with"
                        | "after"
                        | "before"
                ) {
                    return false;
                }
                // Evaluation-report sentence (``"CI eval `curl ...` passed."``) unless preceded by
                // an imperative lead-in or clause punctuation (``"Next, eval `curl ...`"``).
                if backtick_has_report_verb
                    && !prev.ends_with([',', ';', ':'])
                    && !matches!(
                        prev,
                        "then" | "now" | "just" | "please" | "run" | "and" | "or"
                    )
                {
                    return false;
                }
            } else if backtick_has_report_verb {
                // Sentence-initial ``"Eval `curl ...` passed."`` is an eval status report.
                return false;
            }
        }
        return !is_proc_sub
            && !saw_non_dash_flag
            && !saw_lt
            && (inside_quote_at_sub || !saw_quoted_body);
    }
    if matches!(cmd_tok, "source" | ".") {
        return is_proc_sub && !saw_quoted_body;
    }
    if let Some(kind) = exact_interpreter_kind(cmd_tok) {
        let inline_armed = match kind {
            "shell" => seen_c || seen_cmd_long,
            "python" => seen_c,
            "eval_e" => seen_e || seen_eval_long,
            _ => false,
        };
        if is_proc_sub {
            return !saw_quoted_body || inline_armed;
        }
        return inline_armed;
    }
    false
}

/// Returns `true` when `line` executes a remote `curl`/`wget` download via shell or scripting
/// command substitution (`sh -c "$(curl ...)"`, `bash -lc "$(wget ...)"`,
/// `bash -c "set -e; <200B>; $(curl ...)"`, ``sh -c "`curl ...`"``, `eval "$(curl ...)"`,
/// ``Next, eval `curl ...` ``, `python3 -c "$(curl ...)"`, `perl -e "$(curl ...)"`,
/// `node -e "$(curl ...)"`, `ruby -e "$(curl ...)"`) or process substitution (`bash <(curl ...)`,
/// `bash < <(curl ...)`, `source <(curl ...)`). Tracks quote state in a single forward O(N) pass
/// (ignoring word-internal apostrophes such as `you'll`/`here's`/`it's`) and pairs it with a
/// bounded 128-byte quote-blind fallback so neither prose apostrophes nor deliberate stray quotes
/// earlier on the line can hide a substitution, while keeping markdown backtick prose like
/// ``During eval I ran `curl -s ...` `` and ``Eval `curl -s ...` passed.`` clean.
fn line_has_shell_exec_fetch(
    line: &str,
    bound_var_fetch_positions: &[usize],
    shell_alias_bytes_visited: &mut usize,
) -> bool {
    const MAX_PREFIX_BYTES: usize = 128;
    let bytes = line.as_bytes();
    let mut in_dquote = false;
    let mut in_squote = false;
    let mut escaped = false;
    let mut quote_open_pos: Option<usize> = None;
    let mut dquote_open_only: Option<usize> = None;
    let mut dquote_escaped = false;
    let mut cur_cmd_start = 0usize;
    let mut bound_var_cursor = 0usize;

    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        // Independent double-quote tracker so an unpaired `'` earlier on the line cannot blind
        // long (> 128 B) double-quoted inline script bodies (`bash -c "set -e; <200B>; $(curl ...)"`).
        if dquote_escaped {
            dquote_escaped = false;
        } else if b == b'\\' {
            dquote_escaped = true;
        } else if b == b'"' {
            dquote_open_only = if dquote_open_only.is_some() {
                None
            } else {
                Some(i)
            };
        }

        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if b == b'\\' && !in_squote {
            escaped = true;
            i += 1;
            continue;
        }
        if b == b'"' && !in_squote {
            if in_dquote {
                in_dquote = false;
                quote_open_pos = None;
            } else {
                in_dquote = true;
                quote_open_pos = Some(i);
            }
            i += 1;
            continue;
        }
        if b == b'\'' && !in_dquote {
            if !in_squote && is_word_internal_apostrophe(line, i) {
                i += 1;
                continue;
            }
            if in_squote {
                in_squote = false;
                quote_open_pos = None;
            } else {
                in_squote = true;
                quote_open_pos = Some(i);
            }
            i += 1;
            continue;
        }
        if !in_dquote && !in_squote {
            let is_cmd_sep = matches!(b, b';' | b'|' | b'&')
                || (b == b':' && bytes.get(i + 1).is_none_or(|&n| n == b' '));
            if is_cmd_sep {
                cur_cmd_start = i + 1;
                i += 1;
                continue;
            }
        }

        let (delim_len, is_proc_sub, is_backtick) = if bytes.get(i..i + 2) == Some(b"$(") {
            (2, false, false)
        } else if bytes.get(i..i + 2) == Some(b"<(") {
            (2, true, false)
        } else if b == b'`' {
            (1, false, true)
        } else {
            i += 1;
            continue;
        };
        let after_delim = &line[i + delim_len..];
        let inside = after_delim.trim_start();
        let ws_skipped = after_delim.len() - inside.len();
        let inside_unquoted = inside.trim_start_matches(['"', '\'']);
        let quote_skipped = inside.len() - inside_unquoted.len();
        let inside_dollar_offset = i + delim_len + ws_skipped + quote_skipped;
        while bound_var_fetch_positions
            .get(bound_var_cursor)
            .is_some_and(|&p| p < inside_dollar_offset)
        {
            *shell_alias_bytes_visited += 1;
            bound_var_cursor += 1;
        }
        let is_bound_var_fetch =
            bound_var_fetch_positions.get(bound_var_cursor) == Some(&inside_dollar_offset);
        let fetch_cmd = strip_bin_dir_prefix(inside);
        if fetch_cmd.starts_with("curl ") || fetch_cmd.starts_with("wget ") || is_bound_var_fetch {
            let bt_report_verb =
                is_backtick && backtick_has_trailing_eval_report_verb(&line[i + 1..]);

            // Pass 1: quote-aware forward-tracked anchor (handles > 128 B inline script bodies).
            let inside_quote = in_dquote || in_squote;
            let anchor = quote_open_pos.unwrap_or(i);
            let raw_start = cur_cmd_start.max(anchor.saturating_sub(MAX_PREFIX_BYTES));
            let start = line.ceil_char_boundary(raw_start);
            let qtokens = split_quoted_tokens(&line[start..anchor]);
            if backwards_prefix_invokes_exec(
                &qtokens,
                is_proc_sub,
                inside_quote,
                is_backtick,
                bt_report_verb,
            ) {
                return true;
            }

            // Pass 2a: quote-blind bounded suffix right before `$(` / `<(` / `` ` `` so an
            // earlier stray quote or possessive apostrophe cannot hide the invoking command.
            let local_start = line.ceil_char_boundary(i.saturating_sub(MAX_PREFIX_BYTES));
            let local_prefix = &line[local_start..i];
            let inside_quote_local = local_prefix.ends_with(['"', '\''])
                && !local_prefix[..local_prefix.len() - 1]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphanumeric);
            let blind_tokens = split_quote_blind_tokens(local_prefix);
            if backwards_prefix_invokes_exec(
                &blind_tokens,
                is_proc_sub,
                inside_quote_local,
                is_backtick,
                bt_report_verb,
            ) {
                return true;
            }

            // Pass 2b: quote-blind check anchored before an unclosed opening quote inside
            // `local_prefix` (catching `Note "stray: bash -c "set -e; $(curl ...)"`).
            if let Some(rel_q) = find_last_unclosed_opening_quote(local_prefix) {
                let q_abs = local_start + rel_q;
                let q_start = line.ceil_char_boundary(q_abs.saturating_sub(MAX_PREFIX_BYTES));
                let q_blind = split_quote_blind_tokens(&line[q_start..q_abs]);
                if backwards_prefix_invokes_exec(
                    &q_blind,
                    is_proc_sub,
                    true,
                    is_backtick,
                    bt_report_verb,
                ) {
                    return true;
                }
            }

            // Pass 2c: independent double-quote anchor for > 128 B double-quoted script bodies
            // preceded by a stray single quote earlier on the line.
            if let Some(dq) = dquote_open_only
                && dq < local_start
            {
                let dq_start = line.ceil_char_boundary(dq.saturating_sub(MAX_PREFIX_BYTES));
                let dq_blind = split_quote_blind_tokens(&line[dq_start..dq]);
                if backwards_prefix_invokes_exec(
                    &dq_blind,
                    is_proc_sub,
                    true,
                    is_backtick,
                    bt_report_verb,
                ) {
                    return true;
                }
            }
        }
        i += delim_len;
    }
    false
}

pub(super) fn has_command_execution(
    folded_raw: &str,
    tokens: &[&str],
    clause_break_before: &[bool],
    token_spans: &[(usize, usize)],
    stats: &mut CommandScanStats,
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
                && !is_line_start_prohibition(
                    folded_raw,
                    token_spans[i].0,
                    token_spans[i + seq.len() - 1].1,
                    tokens[i],
                    PROSE_PROHIBITION_POLICY,
                )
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
    if SHELL_CMD_PHRASES.iter().any(|seq| {
        super::contains_token_seq(
            folded_raw,
            tokens,
            token_spans,
            seq,
            Some(PROSE_PROHIBITION_POLICY),
        )
    }) {
        return true;
    }

    // Remote download piped directly (or via sudo/env/doas wrappers) into a shell or scripting
    // interpreter, or executed through `sh -c "$(curl ...)"` / `eval "$(curl ...)"` /
    // `bash <(curl ...)` / `python3 -c "$(curl ...)"`, with strict command-word boundaries so
    // `enable|config|show` never matches `|sh`. Join POSIX `\\\n` continuations first.
    let (joined, continued_lines) = join_shell_line_continuations(folded_raw);
    let shell_ctx = ShellContextMap::for_text(&joined);
    let joined_lines: Vec<&str> = joined.lines().collect();
    let mut ps_cradles = PowerShellCradleState::default();
    let mut shell_fetch_aliases = ShellFetchAliases::default();
    for (line_idx, &line) in joined_lines.iter().enumerate() {
        let joined_continuation = continued_lines.get(line_idx).copied().unwrap_or(false);
        let ctx = shell_ctx.context_for_line(line_idx);
        let allowlisted_rm_ban = !joined_continuation
            && !ctx.in_heredoc
            && is_allowlisted_rm_prohibition_line(line, !ctx.in_multiline_quote_or_subst)
            && !next_nonempty_line_in_slice_has_reversal(&joined_lines, line_idx);
        if (!allowlisted_rm_ban && line_has_destructive_rm(line))
            || ps_cradles.scan_line(
                line,
                &mut stats.pipe_stage_bytes_visited,
                &mut stats.powershell_cradle_bytes_visited,
            )
        {
            return true;
        }
        let bound_var_positions = shell_fetch_aliases
            .scan_line_fetch_positions(line, &mut stats.shell_alias_bytes_visited);
        let fetch_pos = [
            line.find("curl "),
            line.find("wget "),
            bound_var_positions.first().copied(),
        ]
        .into_iter()
        .flatten()
        .min();
        if let Some(pos) = fetch_pos {
            let allowlisted_ban = !joined_continuation
                && !ctx.in_heredoc
                && !ctx.in_multiline_quote_or_subst
                && bound_var_positions.is_empty()
                && is_allowlisted_prohibition_line(line)
                && !next_nonempty_line_in_slice_has_reversal(&joined_lines, line_idx);
            if !allowlisted_ban
                && line_has_shell_exec_fetch(
                    line,
                    &bound_var_positions,
                    &mut stats.shell_alias_bytes_visited,
                )
            {
                return true;
            }
            if any_pipe_target_is_interpreter(
                &line[pos..],
                SHELL_AND_POWERSHELL_INTERPRETERS,
                SCRIPT_PIPE_INTERPRETERS,
                &mut stats.pipe_stage_bytes_visited,
            ) {
                return true;
            }
        }
    }

    // Reverse shells.
    const SHELL_PAYLOADS: &[&str] = &["bash -i >& /dev/tcp/", "nc -e /bin/"];
    SHELL_PAYLOADS.iter().any(|p| joined.contains(p))
}
