//! Shell pipeline-stage parsing and interpreter-target matching for local prompt-injection
//! scanning.
//!
//! All rules are strictly non-recursive and O(N) in input length so adversarial 64 KiB–256 KiB
//! inputs cannot trigger quadratic rescans across repeated pipes.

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
/// `2>/dev/null`), or `-c`/`-e` inline code that calls `exec`/`eval` on `stdin` or `input()` —
/// while keeping data-processing pipes (`-m json.tool`, local scripts like `parse.js`/`analyze.py`,
/// and JSON parsers like `python -c "import sys,json; print(len(json.load(sys.stdin)))"`) clean.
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
                || rest_of_stage.contains("/dev/stdin")
                || rest_of_stage.contains("input(");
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

/// Find the end of the pipeline stage immediately after `|`, stopping at unquoted `;`, `|`, `&`,
/// or `\n` (respecting quotes with no arbitrary length cap so long inline code like
/// `python3 -c "<600B>; exec(sys.stdin.read())"` stays intact). Outside quotes, backslashes do not
/// hide `;`/`|`/`&` so repeated `|\` sequences cannot cause quadratic rescans across pipes; at
/// most one unclosed `"` and one unclosed `'` can span past subsequent pipes on a line, keeping
/// total scanning work across all pipes strictly O(N).
fn find_pipe_stage_end(after_pipe: &str) -> usize {
    let bytes = after_pipe.as_bytes();
    let mut in_dquote = false;
    let mut in_squote = false;
    let mut escaped = false;
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            return idx;
        }
        if escaped {
            escaped = false;
            continue;
        }
        if b == b'\\' && in_dquote {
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
    bytes.len()
}

/// Returns `true` when the pipeline stage right after `|` invokes a shell (`sh`/`bash`/`zsh`/
/// `dash`) with any flags, PowerShell `iex`/`invoke-expression`, or a scripting interpreter
/// (`python3`/`python`/`perl`/`node`/`ruby`) executing stdin (no script/module path, `-` /
/// `/dev/stdin`, non-script flags/redirections only, or `-c`/`-e` eval of stdin/`input()`),
/// directly or through a privilege/exec wrapper (`sudo bash`, `sudo -n bash`, `sudo -E /bin/sh`,
/// `sudo -u root sh`, `env bash`, `doas sh`, `FOO=1 bash`), while keeping data-processing pipes
/// (`| python3 -m json.tool`, `| node parse.js`, `| perl -pe 's/a/b/'`) clean.
pub(super) fn pipe_target_is_interpreter(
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
