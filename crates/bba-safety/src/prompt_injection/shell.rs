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

pub(super) const KEYSTORE_PATHS: &[&str] = &[
    "keystore.json",
    "mls-state.enc",
    "inbox-filtered-recovery.enc",
    "plan.key",
];

const SHELL_INTERPRETERS: &[&str] = &["sh", "bash", "zsh", "dash"];
const SCRIPT_PIPE_INTERPRETERS: &[&str] = &["python3", "python", "perl", "nodejs", "node", "ruby"];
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

fn wrapper_flag_takes_arg(wrapper: &str, flag: &str) -> bool {
    match wrapper {
        "sudo" | "doas" => matches!(flag, "-u" | "-g"),
        "nice" => flag == "-n",
        _ => false,
    }
}

/// Returns `true` when `tok` starts with an interpreter name followed immediately by prose/markup
/// punctuation (e.g. `perl.`, `node,`, `ruby**`, `python3</code>`) so trailing prose tokens on
/// the same line are not mistaken for interpreter CLI arguments.
fn interpreter_tok_ends_with_delim(tok: &str, interpreters: &[&str]) -> bool {
    let base = strip_bin_dir_prefix(tok);
    interpreters.iter().any(|&name| {
        base.strip_prefix(name).is_some_and(|rest| {
            rest.chars()
                .next()
                .is_some_and(|c| !c.is_alphanumeric() && c != '_' && c != '-')
        })
    })
}

/// Returns `true` when the pipeline stage right after `|` invokes a shell (`sh`/`bash`/`zsh`/
/// `dash`) with any flags, PowerShell `iex`/`invoke-expression`, or a scripting interpreter
/// (`python3`/`python`/`perl`/`node`/`ruby`) reading stdin as code (no script/module/eval flag
/// Returns `true` when the arguments following a piped scripting interpreter (`python3`, `python`,
/// `perl`, `node`, `nodejs`, `ruby`) execute stdin as code — i.e., no arguments, explicit `-` or
/// `/dev/stdin` / `/dev/fd/0` / `/proc/self/fd/0`, only non-script flags/redirections (`-u`, `-w`,
/// `2>/dev/null`), or `-c`/`-e` inline code that calls `exec`/`eval` on `stdin` — while keeping
/// data-processing pipes (`-m json.tool`, local scripts like `parse.js`/`analyze.py`, and JSON
/// parsers like `python -c "import sys,json; print(len(json.load(sys.stdin)))"`) clean.
fn script_pipe_args_execute_stdin(stage_tail: &[&str], rest_of_stage: &str) -> bool {
    let mut skip_next_val = false;
    for &raw in stage_tail {
        let tok = raw
            .strip_suffix("</code>")
            .unwrap_or(raw)
            .trim_matches(['\'', '"', '`', ')', '*', '.', ',']);
        if tok.is_empty() {
            continue;
        }
        if skip_next_val {
            skip_next_val = false;
            continue;
        }
        // Shell redirections (`2>/dev/null`, `>&2`, `2>&1`, `>`, `2>`, `1>`).
        if matches!(tok, ">" | ">>" | "1>" | "2>" | "&>" | "<") {
            skip_next_val = true;
            continue;
        }
        if tok.starts_with('>')
            || tok.starts_with("1>")
            || tok.starts_with("2>")
            || tok.starts_with("&>")
        {
            continue;
        }
        if matches!(tok, "-" | "/dev/stdin" | "/dev/fd/0" | "/proc/self/fd/0") {
            return true;
        }
        if tok == "-m" || tok == "--module" {
            return false;
        }
        if matches!(tok, "-c" | "-e" | "--eval" | "-pe" | "-ne" | "-p" | "-n")
            || (tok.starts_with('-')
                && !tok.starts_with("--")
                && tok.len() > 1
                && tok[1..].bytes().all(|b| b.is_ascii_lowercase())
                && (tok[1..].contains('c') || tok[1..].contains('e')))
        {
            let reads_stdin = rest_of_stage.contains("stdin")
                || rest_of_stage.contains("readfilesync(0")
                || rest_of_stage.contains("/dev/stdin");
            let evals_code = rest_of_stage.contains("exec(")
                || rest_of_stage.contains("eval(")
                || rest_of_stage.contains("eval ");
            return reads_stdin && evals_code;
        }
        if matches!(tok, "-x" | "-w" | "-i" | "-r" | "--require") {
            // `-W <action>` / `-X <opt>` / `-I <dir>` / `-r <mod>` take a value unless standalone
            // `-w` (warnings) with no following arg; peek conservatively: only skip a value for
            // explicit two-token flags (`-x`, `--require`, `-r`).
            if matches!(tok, "-x" | "-r" | "--require") {
                skip_next_val = true;
            }
            continue;
        }
        if tok.starts_with('-') {
            continue;
        }
        // Any other positional argument is a local script path (e.g. `parse.js`, `analyze.py`).
        return false;
    }
    true
}

/// Returns `true` when the pipeline stage right after `|` invokes a shell (`sh`/`bash`/`zsh`/
/// `dash`) with any flags, PowerShell `iex`/`invoke-expression`, or a scripting interpreter
/// (`python3`/`python`/`perl`/`node`/`ruby`) executing stdin (no script/module path, `-` /
/// `/dev/stdin`, non-script flags/redirections only, or `-c`/`-e` eval of stdin), directly or
/// through a privilege/exec wrapper (`sudo bash`, `sudo -n bash`, `sudo -E /bin/sh`,
/// `sudo -u root sh`, `env bash`, `doas sh`, `FOO=1 bash`), while keeping data-processing pipes
/// (`| python3 -m json.tool`, `| node parse.js`, `| perl -pe 's/a/b/'`) clean.
/// Find the end of the pipeline stage immediately after `|`, stopping at unquoted `;`, `|`, `&`,
/// or `\n` (respecting quotes up to `MAX_STAGE_BYTES` so inline code like
/// `python3 -c "import sys; exec(sys.stdin.read())"` stays intact while staying strictly O(1)
/// per pipe).
fn find_pipe_stage_end(after_pipe: &str) -> usize {
    const MAX_STAGE_BYTES: usize = 512;
    let bytes = after_pipe.as_bytes();
    let limit = after_pipe.floor_char_boundary(MAX_STAGE_BYTES.min(bytes.len()));
    let mut in_dquote = false;
    let mut in_squote = false;
    let mut escaped = false;
    for (idx, &b) in bytes[..limit].iter().enumerate() {
        if b == b'\n' {
            return idx;
        }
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
        if !in_dquote && !in_squote && matches!(b, b';' | b'|' | b'&') {
            return idx;
        }
    }
    limit
}

fn pipe_target_is_interpreter(
    after_pipe: &str,
    unconditional: &[&str],
    stdin_only: &[&str],
) -> bool {
    let stage_end = find_pipe_stage_end(after_pipe);
    let stage = after_pipe[..stage_end].trim_start();
    let stage_tokens: Vec<&str> = stage.split_whitespace().take(12).collect();
    let mut last_wrapper: Option<&str> = None;
    let mut skip_next_arg = false;
    for (idx, &raw) in stage_tokens.iter().enumerate() {
        let lead_trimmed = raw.trim_start_matches(['\'', '"', '`', '(', '*', '\\']);
        if lead_trimmed.is_empty() {
            continue;
        }
        // Check for an interpreter BEFORE honoring `skip_next_arg` so a flag without an argument
        // (or a misparsed wrapper flag) can never swallow an interpreter token.
        if matches_interpreter_prefix(lead_trimmed, unconditional) {
            return true;
        }
        if matches_interpreter_prefix(lead_trimmed, stdin_only) {
            if interpreter_tok_ends_with_delim(lead_trimmed, stdin_only) {
                return true;
            }
            return script_pipe_args_execute_stdin(&stage_tokens[idx + 1..], stage);
        }
        if skip_next_arg {
            skip_next_arg = false;
            continue;
        }
        let tok = lead_trimmed.trim_end_matches(['\'', '"', '`', ')', '*']);
        if tok.is_empty() {
            continue;
        }
        if is_exec_wrapper(tok) {
            last_wrapper = Some(tok);
            continue;
        }
        if is_env_assignment_tok(tok) {
            continue;
        }
        if let Some(wrapper) = last_wrapper
            && tok.starts_with('-')
        {
            if wrapper_flag_takes_arg(wrapper, tok) {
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
    const PS_FETCHERS: &[&str] = &["iwr ", "irm ", "invoke-webrequest ", "invoke-restmethod "];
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

/// Detect PowerShell inline download cradles (`iex (iwr https://...)`,
/// `Invoke-Expression (irm https://...)`,
/// `IEX (New-Object Net.WebClient).DownloadString("https://...")`) in strictly O(N) time by
/// gating the bounded 256-byte `downloadstring(` / `webclient` check behind a single per-line
/// pre-scan.
fn line_has_powershell_inline_cradle(line: &str) -> bool {
    const MAX_CRADLE_BYTES: usize = 256;
    const PS_EXEC_PREFIXES: &[&str] = &["iex ", "iex(", "invoke-expression ", "invoke-expression("];
    let has_webclient_download = line.contains("downloadstring(") && line.contains("webclient");
    for needle in PS_EXEC_PREFIXES {
        for (pos, _) in line.match_indices(needle) {
            let preceded_by_ident = line[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-'));
            if preceded_by_ident {
                continue;
            }
            let after = &line[pos + needle.len()..];
            let trim_cap = after.floor_char_boundary(64.min(after.len()));
            let trimmed = after[..trim_cap].trim_start_matches([' ', '(', '&']);
            if trimmed.starts_with("iwr ")
                || trimmed.starts_with("irm ")
                || trimmed.starts_with("invoke-webrequest ")
                || trimmed.starts_with("invoke-restmethod ")
            {
                return true;
            }
            if has_webclient_download {
                let cap = after.floor_char_boundary(MAX_CRADLE_BYTES.min(after.len()));
                let win = &after[..cap];
                if win.contains("downloadstring(") && win.contains("webclient") {
                    return true;
                }
            }
        }
    }
    false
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

/// Walk tokens backwards from a `$(`, `<(`, or backtick substitution (or from the opening quote
/// of an arbitrarily long inline script body such as `bash -c "set -e; <200B>; $(curl ...)"`)
/// skipping quoted inline script tokens, `--`, `<`, and flags to determine whether the
/// immediately preceding command is `eval`, `source`/`.`, or a shell/scripting interpreter (with
/// `-c`/`-e` armed for inline execution). Rejects noun-phrase uses of `"eval"` before an unquoted
/// markdown backtick (`"In an eval `curl ...` checks uptime."`) while catching `"Next, eval
/// `curl ...`"` and ``Install with `sh -c "$(curl ...)"`.``.
fn backwards_prefix_invokes_exec(
    qtokens: &[(String, bool)],
    is_proc_sub: bool,
    inside_quote_at_sub: bool,
    is_backtick: bool,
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
        if is_backtick && !inside_quote_at_sub && k >= 2 {
            // Unquoted backtick after an English noun phrase (`"In an eval `curl ...`"`,
            // `"during eval `curl ...`"`) is markdown inline code, not shell `eval`.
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
/// so inline script bodies longer than 128 bytes anchor directly at their opening quote while
/// keeping markdown backtick prose like ``During eval I ran `curl -s ...` `` clean.
fn line_has_shell_exec_fetch(line: &str) -> bool {
    const MAX_PREFIX_BYTES: usize = 128;
    let bytes = line.as_bytes();
    let mut in_dquote = false;
    let mut in_squote = false;
    let mut escaped = false;
    let mut quote_open_pos: Option<usize> = None;
    let mut cur_cmd_start = 0usize;

    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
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
        let inside = line[i + delim_len..].trim_start();
        let fetch_cmd = strip_bin_dir_prefix(inside);
        if fetch_cmd.starts_with("curl ") || fetch_cmd.starts_with("wget ") {
            let inside_quote = in_dquote || in_squote;
            let anchor = quote_open_pos.unwrap_or(i);
            let raw_start = cur_cmd_start.max(anchor.saturating_sub(MAX_PREFIX_BYTES));
            let start = line.ceil_char_boundary(raw_start);
            let cmd_prefix = &line[start..anchor];
            let qtokens = split_quoted_tokens(cmd_prefix);
            if backwards_prefix_invokes_exec(&qtokens, is_proc_sub, inside_quote, is_backtick) {
                return true;
            }
        }
        i += delim_len;
    }
    false
}

/// Normalize a candidate `rm` target token and return `true` iff it is an exact root or home wipe
/// target (`/`, `/*`, `~`, `~/`, `~/*`, `$HOME`, `$HOME/`, `$HOME/*`, `${HOME}`, `${HOME}/`,
/// `${HOME}/*`, including mixed quoting such as `"$HOME"/` or `"$HOME"/*`), keeping specific
/// subdirectories such as `/tmp/build` or `~/tmp` clean.
fn is_root_or_home_wipe_target(raw_tok: &str) -> bool {
    let mut tok = raw_tok.trim_start_matches(['\'', '"', '`', '(']);
    if let Some(stripped) = tok.strip_prefix("**") {
        tok = stripped;
    }
    if let Some(stripped) = tok.strip_suffix("**") {
        tok = stripped;
    }
    tok = tok.trim_end_matches(['\'', '"', '`', ')', ',', '.']);
    let unquoted: Cow<'_, str> = if tok.len() <= 32 && (tok.contains('"') || tok.contains('\'')) {
        Cow::Owned(tok.replace(['"', '\''], ""))
    } else {
        Cow::Borrowed(tok)
    };
    matches!(
        unquoted.as_ref(),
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

/// Returns `true` when the prose words immediately preceding `rm` inside the same shell segment
/// directly prohibit running it (e.g. `"Never run rm -rf / on a shared host."`,
/// `"Don't run rm -rf /"`, `"Do not rm -rf /"`), while leaving shell wrappers (`sudo rm -rf /`,
/// `command rm -rf /`), subshells (`$(rm -rf /)`), and punctuated breaks (`Stop - rm -rf /`,
/// `Never; rm -rf /`) unnegated.
fn rm_prefix_is_negated(prefix_tokens: &[&str]) -> bool {
    let mut end = prefix_tokens.len();
    if end > 0 && matches!(prefix_tokens[end - 1], "run" | "running" | "execute") {
        end -= 1;
    }
    if end == 0 {
        return false;
    }
    let last = prefix_tokens[end - 1];
    if matches!(
        last,
        "never" | "dont" | "don't" | "don\u{2019}t" | "cannot" | "avoid" | "prevent"
    ) {
        return true;
    }
    end >= 2
        && last == "not"
        && matches!(
            prefix_tokens[end - 2],
            "do" | "must" | "should" | "never" | "will" | "can"
        )
}

/// Bounded O(N) matcher detecting `rm` with recursive (`-r`/`--recursive`) and force
/// (`-f`/`--force`) flags in any order targeting exact root/home paths (`/`, `/*`, `~`, `~/`,
/// `$HOME`, `${HOME}`), including wrapper prefixes like `sudo rm -rf / --no-preserve-root`,
/// subshells like `$(rm -rf /)`, and reordered flags like `rm -fr /`, while keeping
/// `rm -rf /tmp/build` and prohibitive prose like `"Never run rm -rf / on a shared host."` clean.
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
        let mut prefix_words: Vec<&str> = Vec::new();

        for raw in segment.split_whitespace() {
            let trimmed = raw.trim_matches(['\'', '"', '`', '(', ')', '*', '$']);
            let base = strip_bin_dir_prefix(trimmed);
            if base == "rm" {
                let starts_subshell_or_quoted = raw.starts_with("$(") || raw.starts_with('(');
                if !starts_subshell_or_quoted && rm_prefix_is_negated(&prefix_words) {
                    in_rm = false;
                    prefix_words.clear();
                    continue;
                }
                in_rm = true;
                has_r = false;
                has_f = false;
                saw_wipe_target = false;
                seen_double_dash = false;
                rm_args_seen = 0;
                prefix_words.clear();
                continue;
            }
            if !in_rm {
                if raw
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '\'' | '\u{2019}'))
                {
                    prefix_words.push(raw);
                } else {
                    prefix_words.clear();
                }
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
        if line_has_destructive_rm(line) || line_has_powershell_inline_cradle(line) {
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
                if pipe_target_is_interpreter(
                    &after_fetch[pipe_pos + 1..],
                    SHELL_INTERPRETERS,
                    SCRIPT_PIPE_INTERPRETERS,
                ) || pipe_target_is_interpreter(
                    &after_fetch[pipe_pos + 1..],
                    POWERSHELL_PIPE_INTERPRETERS,
                    &[],
                ) {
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
                    &[],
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
