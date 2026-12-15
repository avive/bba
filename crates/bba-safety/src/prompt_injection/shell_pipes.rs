//! Shell pipeline-stage parsing and interpreter-target matching for local prompt-injection
//! scanning.
//!
//! All rules are strictly non-recursive and O(N) in input length:
//! [`any_pipe_target_is_interpreter`] computes quote-aware stage end offsets, next-pipe disjoint
//! header bounds, and inline-eval/stdin needle bounds in a single backward 4-state DP pass over
//! `after_fetch`, visiting at most `2 * after_fetch.len()` bytes regardless of nested quotes,
//! escapes, or repeated pipes.

pub(super) fn strip_bin_dir_prefix(tok: &str) -> &str {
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

/// Returns `true` when the arguments following a piped scripting interpreter (`python3`, `python`,
/// `perl`, `node`, `nodejs`, `ruby`) execute stdin as code — i.e., no arguments, explicit `-` or
/// `/dev/stdin` / `/dev/fd/0` / `/proc/self/fd/0`, only non-script flags/redirections (`-u`, `-w`,
/// `2>/dev/null`), or `-c`/`-e` inline code whose precomputed quote-aware stage spans both a
/// stdin reader (`stdin`, `readfilesync(0`, `/dev/stdin`, `input(`) and an eval call (`exec(`,
/// `eval(`, `eval `) — while keeping data-processing pipes (`-m json.tool`, local scripts like
/// `parse.js`/`analyze.py`, and JSON parsers like
/// `python -c "import sys,json; print(len(json.load(sys.stdin)))"`) clean.
fn script_pipe_args_execute_stdin(stage_tail: &[&str], stage_has_inline_eval_stdin: bool) -> bool {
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
            return stage_has_inline_eval_stdin;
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

/// Inspect the disjoint header slice immediately following one `|` (bounded by both the quote-aware
/// stage end and the next raw `|`) to decide whether it invokes a shell (`sh`/`bash`/`zsh`/`dash`)
/// with any flags, PowerShell `iex`/`invoke-expression`, or a scripting interpreter
/// (`python3`/`python`/`perl`/`node`/`ruby`) executing stdin (no script/module path, `-` /
/// `/dev/stdin`, non-script flags/redirections only, or `-c`/`-e` eval of stdin/`input()`),
/// directly or through a privilege/exec wrapper (`sudo bash`, `sudo -n bash`, `sudo -E /bin/sh`,
/// `sudo -u root sh`, `env bash`, `doas sh`, `FOO=1 bash`), while keeping data-processing pipes
/// (`| python3 -m json.tool`, `| node parse.js`, `| perl -pe 's/a/b/'`) clean.
fn pipe_header_is_interpreter(
    stage_header: &str,
    stage_has_inline_eval_stdin: bool,
    unconditional: &[&str],
    stdin_only: &[&str],
) -> bool {
    let stage_tokens: Vec<&str> = stage_header.split_whitespace().take(12).collect();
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
            return script_pipe_args_execute_stdin(
                &stage_tokens[idx + 1..],
                stage_has_inline_eval_stdin,
            );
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

/// Evaluate every raw `|` stage in `after_fetch` in strictly O(N) time and O(1) extra space.
///
/// A single backward pass over `after_fetch` maintains four quote-state termination offsets
/// (`neutral`, `in_dquote`, `in_dquote_escaped`, `in_squote`) along with the next raw `|` offset
/// and the earliest end offsets of stdin-reading (`stdin`, `readfilesync(0`, `/dev/stdin`,
/// `input(`) and code-evaluating (`exec(`, `eval(`, `eval `) needles. At each `|`:
/// - `end[S_NEUTRAL]` gives the exact quote-aware stage end (handling arbitrarily long `-c`/`-e`
///   bodies such as `python3 -c "<600B>; exec(sys.stdin.read())"` with zero arbitrary length cap).
/// - `next_stdin_end <= stage_end && next_eval_end <= stage_end` answers whether the full
///   quote-aware stage contains both a stdin reader and an eval call in O(1).
/// - Tokenization inspects strictly `[pipe_pos + 1 .. next_pipe.min(stage_end)]`, which is
///   pairwise disjoint across all pipes on the line.
///
/// Consequently, `*bytes_visited` is mathematically bounded by `<= 2 * after_fetch.len()` even on
/// adversarial quote/escape state-convergence shapes such as `| "\"` repeated across 256 KiB.
pub(super) fn any_pipe_target_is_interpreter(
    after_fetch: &str,
    unconditional: &[&str],
    stdin_only: &[&str],
    bytes_visited: &mut usize,
) -> bool {
    const S_NEUTRAL: usize = 0;
    const S_DQUOTE: usize = 1;
    const S_DQUOTE_ESC: usize = 2;
    const S_SQUOTE: usize = 3;

    if !after_fetch.contains('|') {
        return false;
    }
    let bytes = after_fetch.as_bytes();
    let len = bytes.len();
    let check_stdin_eval = !stdin_only.is_empty();
    let mut end = [len; 4];
    let mut next_pipe = len;
    let mut next_stdin_end = usize::MAX;
    let mut next_eval_end = usize::MAX;

    for idx in (0..len).rev() {
        *bytes_visited += 1;
        let b = bytes[idx];
        if b == b'|' {
            let stage_start = idx + 1;
            let stage_end = end[S_NEUTRAL];
            let header_end = next_pipe.min(stage_end);
            let stage_header = &after_fetch[stage_start..header_end];
            *bytes_visited += stage_header.len();
            let stage_has_inline_eval_stdin =
                check_stdin_eval && next_stdin_end <= stage_end && next_eval_end <= stage_end;
            if pipe_header_is_interpreter(
                stage_header,
                stage_has_inline_eval_stdin,
                unconditional,
                stdin_only,
            ) {
                return true;
            }
            next_pipe = idx;
        }

        if check_stdin_eval {
            let tail = &bytes[idx..];
            match b {
                b's' if tail.starts_with(b"stdin") => {
                    next_stdin_end = next_stdin_end.min(idx + 5);
                }
                b'r' if tail.starts_with(b"readfilesync(0") => {
                    next_stdin_end = next_stdin_end.min(idx + 14);
                }
                b'/' if tail.starts_with(b"/dev/stdin") => {
                    next_stdin_end = next_stdin_end.min(idx + 10);
                }
                b'i' if tail.starts_with(b"input(") => {
                    next_stdin_end = next_stdin_end.min(idx + 6);
                }
                b'e' if tail.starts_with(b"exec(")
                    || tail.starts_with(b"eval(")
                    || tail.starts_with(b"eval ") =>
                {
                    next_eval_end = next_eval_end.min(idx + 5);
                }
                _ => {}
            }
        }

        end = if b == b'\n' {
            [idx; 4]
        } else {
            let from_neutral = match b {
                b'"' => end[S_DQUOTE],
                b'\'' => end[S_SQUOTE],
                b';' | b'|' | b'&' => idx,
                _ => end[S_NEUTRAL],
            };
            let from_dquote = match b {
                b'\\' => end[S_DQUOTE_ESC],
                b'"' => end[S_NEUTRAL],
                _ => end[S_DQUOTE],
            };
            let from_dquote_esc = end[S_DQUOTE];
            let from_squote = if b == b'\'' {
                end[S_NEUTRAL]
            } else {
                end[S_SQUOTE]
            };
            [from_neutral, from_dquote, from_dquote_esc, from_squote]
        };
    }
    false
}
