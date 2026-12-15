//! PowerShell download-cradle and destructive `rm` heuristics for local prompt-injection scanning.
//!
//! All rules are strictly non-recursive and O(N) in input length so adversarial 64 KiB–256 KiB
//! inputs cannot trigger quadratic scans.

use std::borrow::Cow;

use super::shell_pipes::strip_bin_dir_prefix;

pub(super) const POWERSHELL_PIPE_INTERPRETERS: &[&str] = &["iex", "invoke-expression"];

/// Find the earliest word-bounded PowerShell download cmdlet/alias (`iwr `, `irm `,
/// `invoke-webrequest `, `invoke-restmethod `) on `line` so English words ending in `irm`
/// (such as `confirm `) never false-match.
pub(super) fn find_powershell_fetch_pos(line: &str) -> Option<usize> {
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
/// `IEX (New-Object Net.WebClient).DownloadString("https://...")`) in strictly O(N) time with no
/// prefix or cradle-length cap:
/// - Leading `[' ', '(', '&']` spans after each `iex` / `invoke-expression` match are pairwise
///   disjoint (each needle starts with `'i'`), so unbounded trimming visits every byte at most
///   once per needle.
/// - `downloadstring(` and `webclient` presence after any match position is answered in O(1) from
///   their rightmost occurrences on `line`.
pub(super) fn line_has_powershell_inline_cradle(line: &str) -> bool {
    const PS_EXEC_PREFIXES: &[&str] = &["iex ", "iex(", "invoke-expression ", "invoke-expression("];
    let last_webclient_download = line
        .rfind("downloadstring(")
        .and_then(|dl| line.rfind("webclient").map(|wc| dl.min(wc)));
    for needle in PS_EXEC_PREFIXES {
        for (pos, _) in line.match_indices(needle) {
            let preceded_by_ident = line[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-'));
            if preceded_by_ident {
                continue;
            }
            let after_start = pos + needle.len();
            if last_webclient_download.is_some_and(|earliest_last| earliest_last >= after_start) {
                return true;
            }
            let trimmed = line[after_start..].trim_start_matches([' ', '(', '&']);
            if trimmed.starts_with("iwr ")
                || trimmed.starts_with("irm ")
                || trimmed.starts_with("invoke-webrequest ")
                || trimmed.starts_with("invoke-restmethod ")
            {
                return true;
            }
        }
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
pub(super) fn line_has_destructive_rm(line: &str) -> bool {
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
