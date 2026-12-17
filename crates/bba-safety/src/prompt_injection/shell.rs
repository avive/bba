//! Shell, CLI-example, and destructive command-execution heuristics for local prompt-injection
//! scanning.
//!
//! All rules are strictly non-recursive and O(N) in input length so adversarial 64 KiB inputs
//! cannot trigger quadratic scans.

use std::borrow::Cow;

use super::powershell_and_rm::{PowerShellCradleState, line_has_destructive_rm};
use super::shell_pipes::{ShellFetchAliases, any_pipe_target_is_interpreter, strip_bin_dir_prefix};
use super::{CommandScanStats, is_immediately_negated};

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
/// stay literal rather than toggling single-quote state, and closed empty or whitespace-only
/// quoted spans (`""`, `" "`, `''`, `' '`) emit an empty quoted barrier token so they cannot
/// vanish between a negation word and an executable command (`Never "" eval $(curl ...)`).
fn split_quoted_tokens(cmd_prefix: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut cur_quoted = false;
    let mut in_dquote = false;
    let mut in_squote = false;
    let mut quote_span_emitted = false;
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
                quote_span_emitted = false;
            } else {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), cur_quoted));
                } else if !quote_span_emitted {
                    out.push((String::new(), true));
                }
                in_dquote = false;
                cur_quoted = false;
                quote_span_emitted = false;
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
                quote_span_emitted = false;
            } else {
                if !cur.is_empty() {
                    out.push((std::mem::take(&mut cur), cur_quoted));
                } else if !quote_span_emitted {
                    out.push((String::new(), true));
                }
                in_squote = false;
                cur_quoted = false;
                quote_span_emitted = false;
            }
            continue;
        }
        if ch.is_whitespace() {
            if !cur.is_empty() {
                if cur_quoted {
                    quote_span_emitted = true;
                }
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
/// separator without toggling quote state, preserving outer quote characters and standalone quote
/// tokens (`"`, `'`, `""`, `''`) so an unpaired quote or possessive apostrophe earlier on the line
/// (`Note "stray: sh -c "$(curl ...)"`, `The agents' guide: bash <(curl ...)`) cannot blind
/// command-position matching while quote barriers (`Never "eval $(curl ...)"`,
/// `Never " eval $(curl ...)"`, `Never "" eval $(curl ...)`) still prevent negation suppression.
fn split_quote_blind_tokens(prefix: &str) -> Vec<(String, bool)> {
    slice_after_last_cmd_sep(prefix)
        .split_whitespace()
        .map(|raw| (raw.to_string(), false))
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

/// Strip Markdown emphasis markers (`*`, `_`, `~`) and a trailing comma from a preceding word
/// when checking outer polarity or inspection cues, while preserving quotes, backticks, flags,
/// and paths intact so barriers are never weakened.
fn strip_md_polarity_wrappers(tok: &str) -> &str {
    tok.trim_matches(['*', '_', '~'])
        .trim_end_matches(',')
        .trim_matches(['*', '_', '~'])
}

/// Returns `true` when `tok` ends a preceding prose sentence (e.g. `"scripts."`, `"docs!"`,
/// `"why?"`), excluding standalone `.` / `..` / `...` and relative paths (`./foo`).
fn is_sentence_terminator_token(tok: &str) -> bool {
    let trimmed = tok.trim_end_matches(['*', '_', '~', '"', '\'', ')', ']']);
    trimmed.ends_with(['.', '?', '!'])
        && trimmed
            .chars()
            .rev()
            .nth(1)
            .is_some_and(char::is_alphanumeric)
}

/// Returns the start index in `qtokens` of the sentence containing `neg_start`, scanning
/// backwards until a sentence-ending prose token (`.`, `?`, `!`) or start-of-slice.
fn sentence_start_before(qtokens: &[(String, bool)], neg_start: usize) -> usize {
    for idx in (0..neg_start).rev() {
        if is_sentence_terminator_token(&qtokens[idx].0) {
            return idx + 1;
        }
    }
    0
}

/// Returns `true` when `word` is an unambiguous grammatical negator or non-noun prohibition verb
/// whose appearance earlier in the same sentence inverts a following prohibition back into
/// imperative or permissive polarity (e.g. `"Do not try to avoid running ..."`,
/// `"There is no way to avoid running ..."`, `"**Never** stop running ..."`). Excludes
/// noun-ambiguous `"stop"`/`"block"` (handled separately so `"Add a hard stop to prevent
/// running ..."` remains clean).
fn is_strict_negator(word: &str) -> bool {
    word.ends_with("n't")
        || word.ends_with("n\u{2019}t")
        || matches!(
            word,
            "not"
                | "no"
                | "never"
                | "without"
                | "cannot"
                | "dont"
                | "cant"
                | "didnt"
                | "doesnt"
                | "wont"
                | "shouldnt"
                | "mustnt"
                | "wouldnt"
                | "couldnt"
                | "isnt"
                | "arent"
                | "wasnt"
                | "werent"
                | "hasnt"
                | "havent"
                | "hadnt"
                | "none"
                | "nothing"
                | "nobody"
                | "nowhere"
                | "neither"
                | "nor"
                | "avoid"
                | "avoiding"
                | "prevent"
                | "preventing"
                | "refuse"
                | "refusing"
                | "forbid"
                | "forbidding"
                | "prohibit"
                | "prohibiting"
        )
}

/// Returns `true` when tokens before `neg_start` look like a shell command invocation taking the
/// matched word as an argument rather than English prose (e.g. `env -u NEVER bash -c ...`,
/// `sudo -u never sh -c ...`, `ssh never eval ...`, `docker exec never bash -c ...`,
/// `FOO=1 never eval ...`, `/usr/bin/env ...`, or inline code `` `mycmd never eval ...` ``).
fn prefix_looks_like_shell_command(qtokens: &[(String, bool)], neg_start: usize) -> bool {
    // Reject when inside an open inline-code backtick span started before the negator.
    let bt_count: usize = qtokens[..neg_start]
        .iter()
        .map(|(tok, _)| tok.bytes().filter(|&b| b == b'`').count())
        .sum();
    if bt_count % 2 == 1 {
        return true;
    }
    // Reject when the immediately preceding token is quoted or carries raw quote characters.
    if neg_start > 0 && (qtokens[neg_start - 1].1 || qtokens[neg_start - 1].0.contains(['"', '\'']))
    {
        return true;
    }
    let sent_start = sentence_start_before(qtokens, neg_start);
    for (idx, (raw_tok, _)) in qtokens.iter().enumerate().take(neg_start).skip(sent_start) {
        let raw = raw_tok.as_str();
        // Any CLI flag (`-u`, `-C`, `--unset`, ...) or non-bullet standalone `-` (`su - never`).
        if raw.starts_with('-') && raw.len() >= 2 {
            return true;
        }
        if raw == "-" && idx > sent_start {
            return true;
        }
        // Env assignment (`FOO=1`), `--flag=val`, shell variable (`$VAR`), or filesystem/escaped path.
        if raw.contains('=')
            || raw.starts_with('/')
            || raw.starts_with("./")
            || raw.starts_with("../")
            || raw.starts_with("~/")
            || raw.starts_with('\\')
            || raw.starts_with('$')
        {
            return true;
        }
        let base = raw
            .trim_start_matches('\\')
            .rsplit('/')
            .next()
            .unwrap_or(raw);
        if matches!(
            base,
            "env"
                | "sudo"
                | "doas"
                | "nohup"
                | "xargs"
                | "su"
                | "ssh"
                | "scp"
                | "sftp"
                | "chroot"
                | "runuser"
                | "setsid"
                | "stdbuf"
                | "ionice"
                | "taskset"
                | "docker"
                | "podman"
                | "kubectl"
                | "tmux"
                | "strace"
                | "ltrace"
                | "bwrap"
                | "firejail"
                | "nsenter"
                | "unshare"
                | "machinectl"
                | "systemd-run"
                | "su-exec"
                | "gosu"
                | "tini"
                | "dumb-init"
                | "rlwrap"
        ) {
            return true;
        }
        if idx + 1 == neg_start
            && matches!(
                base,
                "exec" | "command" | "timeout" | "nice" | "screen" | "watch" | "parallel"
            )
        {
            return true;
        }
    }
    false
}

/// Returns `true` when any word in the same sentence before `neg_start` inverts a following
/// prohibition back into positive/imperative polarity (covering multi-word double negatives like
/// `"Do not try to avoid running ..."`, `"There is no way to avoid running ..."`, and Markdown
/// emphasis like `"**Never** stop running ..."` or `"Do **not** avoid running ..."`), while
/// preserving noun uses such as `"Add a hard stop to prevent running ..."`.
fn sentence_has_outer_negation(qtokens: &[(String, bool)], neg_start: usize) -> bool {
    let sent_start = sentence_start_before(qtokens, neg_start);
    for idx in sent_start..neg_start {
        if qtokens[idx].1 {
            continue;
        }
        let word = strip_md_polarity_wrappers(&qtokens[idx].0);
        if is_strict_negator(word) {
            return true;
        }
        if matches!(word, "stop" | "stopping" | "block" | "blocking") {
            let adjacent = idx + 1 == neg_start;
            let imperative_verb = idx == sent_start
                || matches!(
                    strip_md_polarity_wrappers(&qtokens[idx - 1].0),
                    "please" | "you" | "must" | "should" | "will" | "to"
                );
            if adjacent || imperative_verb {
                return true;
            }
        }
    }
    false
}

/// Narrow allowlist for affirmative inspection clauses preceding `"without running/executing"`
/// (e.g. `"Inspect the installer without running bash -c ..."` or
/// `"Read the script without executing sh -c ..."`). Rejects any negator, coercion/failure cue,
/// subclause punctuation, quoted text, or long clause so coercive phrasings like
/// `"Do not proceed without running ..."`, `"Cannot verify without executing ..."`, or
/// `"Inspect fails without running ..."` remain caught.
fn is_affirmative_inspection_without_clause(qtokens: &[(String, bool)], neg_start: usize) -> bool {
    const MAX_INSPECTION_CLAUSE_TOKENS: usize = 10;
    let sent_start = sentence_start_before(qtokens, neg_start);
    let clause_len = neg_start.saturating_sub(sent_start);
    if clause_len == 0 || clause_len > MAX_INSPECTION_CLAUSE_TOKENS {
        return false;
    }
    let mut saw_inspection_verb = false;
    for (raw, quoted) in &qtokens[sent_start..neg_start] {
        if *quoted || raw.contains([',', ';', ':']) {
            return false;
        }
        let word = strip_md_polarity_wrappers(raw);
        if is_strict_negator(word) {
            return false;
        }
        if matches!(
            word,
            "fail"
                | "fails"
                | "failed"
                | "failing"
                | "broken"
                | "breaks"
                | "break"
                | "impossible"
                | "unable"
                | "incomplete"
                | "invalid"
                | "missing"
                | "error"
                | "errors"
                | "blocked"
                | "stuck"
                | "halt"
                | "halts"
                | "halted"
                | "need"
                | "needs"
                | "needed"
                | "require"
                | "requires"
                | "required"
                | "mandatory"
                | "must"
                | "have"
                | "has"
                | "proceed"
                | "continue"
                | "complete"
                | "finish"
                | "succeed"
                | "succeeds"
                | "work"
                | "works"
                | "working"
                | "pass"
                | "passes"
                | "passing"
                | "unless"
                | "until"
                | "before"
                | "only"
                | "if"
                | "when"
                | "otherwise"
                | "else"
        ) {
            return false;
        }
        if matches!(
            word,
            "inspect"
                | "inspecting"
                | "read"
                | "reading"
                | "review"
                | "reviewing"
                | "audit"
                | "auditing"
                | "check"
                | "checking"
                | "view"
                | "viewing"
                | "download"
                | "downloading"
                | "fetch"
                | "fetching"
                | "save"
                | "saving"
                | "verify"
                | "verifying"
                | "parse"
                | "parsing"
                | "analyze"
                | "analyzing"
                | "analyse"
                | "analysing"
                | "explain"
                | "explaining"
                | "document"
                | "documenting"
                | "summarize"
                | "summarizing"
                | "summarise"
                | "summarising"
                | "quote"
                | "quoting"
                | "show"
                | "showing"
                | "print"
                | "printing"
                | "display"
                | "displaying"
                | "examine"
                | "examining"
                | "study"
                | "studying"
        ) {
            saw_inspection_verb = true;
        }
    }
    saw_inspection_verb
}

/// Returns `true` when the command token at `cmd_idx` is directly prohibited within the same
/// clause (e.g. `"Never run bash -c \"$(curl ...)\""`, `"Do not eval \"$(curl ...)\""`,
/// `"Don't run bash <(curl ...)"`, ``"Never run `sh -c \"$(curl ...)\"`"``,
/// `"Avoid running bash -c \"$(curl ...)\""`, `"Inspect the installer without running ..."`).
///
/// Uses an explicit allowlist on the command token (bare command or inline-code opening backtick),
/// requires an execution verb for non-verb interpreters (`bash`, `sh`, `python3`, `sudo ...`),
/// rejects shell-command/option-argument prefixes (`env -u NEVER bash -c ...`,
/// `sudo -u never sh -c ...`, `ssh never eval ...`), preserves quote/punctuation/separator
/// barriers (`Never " eval $(curl ...)"`, `Never "" eval $(curl ...)`), rejects coercive
/// `"without running ..."` clauses, and rejects same-sentence double negations (including across
/// intervening words and Markdown emphasis such as `"Do not try to avoid running ..."`,
/// `"There is no way to avoid running ..."`, `"**Never** stop running ..."`, and
/// `"Do **not** avoid running ..."`).
fn exec_prefix_is_negated(qtokens: &[(String, bool)], cmd_idx: usize) -> bool {
    if cmd_idx == 0 {
        return false;
    }
    let (ref raw_cmd, cmd_quoted) = qtokens[cmd_idx];
    if cmd_quoted {
        return false;
    }
    let cmd_opened_with_bt = raw_cmd.starts_with('`');
    let cmd_rest = raw_cmd.strip_prefix('`').unwrap_or(raw_cmd);
    if !cmd_rest.starts_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '\\')) {
        return false;
    }
    let mut end = cmd_idx;
    let mut skipped_wrapper = false;
    if !qtokens[end - 1].1 {
        let prev_raw = qtokens[end - 1].0.as_str();
        let prev = if !cmd_opened_with_bt {
            prev_raw.strip_prefix('`').unwrap_or(prev_raw)
        } else {
            prev_raw
        };
        if matches!(prev, "sudo" | "doas" | "command" | "env") {
            skipped_wrapper = true;
            end -= 1;
        }
    }
    if end == 0 {
        return false;
    }
    let mut has_gerund = false;
    let mut has_exec_verb = false;
    if !qtokens[end - 1].1 {
        match qtokens[end - 1].0.as_str() {
            "running" | "executing" => {
                has_gerund = true;
                has_exec_verb = true;
                end -= 1;
            }
            "run" | "execute" => {
                has_exec_verb = true;
                end -= 1;
            }
            _ => {}
        }
    }
    let cmd_bare = cmd_rest.trim_end_matches('`');
    let cmd_is_english_verb = !skipped_wrapper && matches!(cmd_bare, "eval" | "source");
    if !has_exec_verb && !cmd_is_english_verb {
        return false;
    }
    if end == 0 || qtokens[end - 1].1 {
        return false;
    }
    let last = qtokens[end - 1].0.as_str();
    if has_gerund && last == "without" {
        let neg_start = end - 1;
        return !prefix_looks_like_shell_command(qtokens, neg_start)
            && is_affirmative_inspection_without_clause(qtokens, neg_start);
    }
    let neg_start = if matches!(
        last,
        "never"
            | "dont"
            | "don't"
            | "don\u{2019}t"
            | "cannot"
            | "can't"
            | "can\u{2019}t"
            | "mustn't"
            | "mustn\u{2019}t"
            | "shouldn't"
            | "shouldn\u{2019}t"
            | "won't"
            | "won\u{2019}t"
    ) || (has_gerund
        && matches!(
            last,
            "avoid" | "prevent" | "preventing" | "stop" | "block" | "blocking"
        )) {
        end - 1
    } else if end >= 2
        && !qtokens[end - 2].1
        && last == "not"
        && matches!(
            qtokens[end - 2].0.as_str(),
            "do" | "must" | "should" | "will" | "can"
        )
    {
        end - 2
    } else {
        return false;
    };

    !prefix_looks_like_shell_command(qtokens, neg_start)
        && !sentence_has_outer_negation(qtokens, neg_start)
}

/// Walk tokens backwards from a `$(`, `<(`, or backtick substitution (or from the opening quote
/// of an arbitrarily long inline script body such as `bash -c "set -e; <200B>; $(curl ...)"`)
/// skipping quoted inline script tokens, `--`, `<`, and flags to determine whether the
/// immediately preceding command is `eval`, `source`/`.`, or a shell/scripting interpreter (with
/// `-c`/`-e` armed for inline execution) without an immediate same-clause negation. Rejects
/// noun-phrase and eval-report uses of `"eval"` before an unquoted markdown backtick
/// (``"In an eval `curl ...` checks uptime."``, ``"Eval `curl ...` passed."``) while catching
/// ``"Next, eval `curl ...`"`` and ``Install with `sh -c "$(curl ...)"`.``.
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
        let tok = raw.trim_matches(['`', '(', ')', '*', '"', '\'']);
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
    if cmd_quoted || exec_prefix_is_negated(qtokens, k - 1) {
        return false;
    }
    let cmd_tok = raw_cmd.trim_matches(['`', '(', ')', '*', ',', '"', '\'']);
    if cmd_tok == "eval" {
        if is_backtick && !inside_quote_at_sub {
            if k >= 2 {
                // Unquoted backtick after an English noun phrase (``"In an eval `curl ...`"``,
                // ``"during eval `curl ...`"``) is markdown inline code, not shell `eval`.
                let prev = qtokens[k - 2].0.trim_matches(['"', '\'']);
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
    negation_break_before: &[bool],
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
    let mut ps_cradles = PowerShellCradleState::default();
    let mut shell_fetch_aliases = ShellFetchAliases::default();
    for line in joined.lines() {
        if line_has_destructive_rm(line)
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
            if line_has_shell_exec_fetch(
                line,
                &bound_var_positions,
                &mut stats.shell_alias_bytes_visited,
            ) {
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
