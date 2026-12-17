//! PowerShell download-cradle and destructive `rm` heuristics for local prompt-injection scanning.
//!
//! All rules are strictly non-recursive and O(N) in input length so adversarial 64 KiB–256 KiB
//! inputs cannot trigger quadratic scans.

use std::borrow::Cow;
use std::collections::HashSet;

use super::shell_pipes::{any_pipe_target_is_interpreter, strip_bin_dir_prefix};

pub(super) const POWERSHELL_PIPE_INTERPRETERS: &[&str] = &["iex", "invoke-expression"];
const PS_EXEC_PREFIXES: &[&str] = &["iex ", "iex(", "invoke-expression ", "invoke-expression("];
const MAX_TRACKED_PS_VARS: usize = 64;

fn is_valid_ps_var_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes
        .first()
        .is_some_and(|&b| b.is_ascii_lowercase() || b == b'_')
        && bytes[1..]
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn is_ps_ident_boundary_before(s: &str, pos: usize) -> bool {
    !s[..pos]
        .chars()
        .next_back()
        .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
}

/// Find the earliest word-bounded PowerShell download cmdlet/alias (`iwr `, `irm `,
/// `invoke-webrequest `, `invoke-restmethod `) — or `WebClient.DownloadString(` once `webclient`
/// has appeared earlier on the same or a preceding line — on `line`, so English words ending in
/// `irm` (such as `confirm `) never false-match.
fn find_powershell_fetch_pos(line: &str, seen_webclient: bool) -> Option<usize> {
    const PS_FETCHERS: &[&str] = &["iwr ", "irm ", "invoke-webrequest ", "invoke-restmethod "];
    let mut earliest: Option<usize> = None;
    for needle in PS_FETCHERS {
        for (pos, _) in line.match_indices(needle) {
            if is_ps_ident_boundary_before(line, pos) {
                earliest = Some(earliest.map_or(pos, |cur| cur.min(pos)));
                break;
            }
        }
    }
    if let Some(dl_pos) = line.find("downloadstring(")
        && (seen_webclient || line[..dl_pos].contains("webclient"))
    {
        earliest = Some(earliest.map_or(dl_pos, |cur| cur.min(dl_pos)));
    }
    earliest
}

/// Detect PowerShell inline download cradles (`iex (iwr https://...)`,
/// `Invoke-Expression (irm https://...)`,
/// `IEX (New-Object Net.WebClient).DownloadString("https://...")`,
/// `$wc=New-Object Net.WebClient; iex $wc.DownloadString('https://...')`, and multi-line
/// `$wc = New-Object Net.WebClient\niex $wc.DownloadString('...')`) in strictly O(N) time with no
/// prefix or cradle-length cap:
/// - Leading `[' ', '(', '&']` spans after each `iex` / `invoke-expression` match are pairwise
///   disjoint (each needle starts with `'i'`), so unbounded trimming visits every byte at most
///   once per needle.
/// - A single backward pass over `line` tracks parentheses nesting and resets across top-level `;`
///   / `|` and sentence-boundary `". "` gaps so inline `iex ($x = 1; ...; ...DownloadString(...))`
///   and variable-bound `$wc=New-Object Net.WebClient; iex $wc.DownloadString(...)` both match in
///   O(N) while cross-sentence prose (`Use iex in Elixir. Net.WebClient.DownloadString(...)`) and
///   separate commands (`echo iex; $wc.DownloadString(...)`) stay clean.
fn line_has_powershell_inline_cradle(
    line: &str,
    seen_webclient: bool,
    ps_bytes_visited: &mut usize,
) -> bool {
    for needle in PS_EXEC_PREFIXES {
        for (pos, _) in line.match_indices(needle) {
            if !is_ps_ident_boundary_before(line, pos) {
                continue;
            }
            let after_start = pos + needle.len();
            let after = &line[after_start..];
            let trimmed = after.trim_start_matches([' ', '(', '&']);
            *ps_bytes_visited += needle.len() + (after.len() - trimmed.len());
            if trimmed.starts_with("iwr ")
                || trimmed.starts_with("irm ")
                || trimmed.starts_with("invoke-webrequest ")
                || trimmed.starts_with("invoke-restmethod ")
            {
                return true;
            }
        }
    }

    let line_first_wc = if seen_webclient {
        None
    } else {
        line.find("webclient")
    };
    if !seen_webclient && line_first_wc.is_none() {
        return false;
    }

    let bytes = line.as_bytes();
    let mut paren_depth = 0usize;
    let mut seg_has_webclient_dl = false;
    for idx in (0..bytes.len()).rev() {
        *ps_bytes_visited += 1;
        let b = bytes[idx];
        match b {
            b')' => {
                paren_depth += 1;
            }
            b'(' => {
                paren_depth = paren_depth.saturating_sub(1);
            }
            b';' | b'|' if paren_depth == 0 => {
                seg_has_webclient_dl = false;
            }
            b'.' if bytes.get(idx + 1) == Some(&b' ') => {
                seg_has_webclient_dl = false;
            }
            b'd' if bytes[idx..].starts_with(b"downloadstring(") => {
                if seen_webclient || line_first_wc.is_some_and(|wc| wc < idx) {
                    seg_has_webclient_dl = true;
                }
            }
            b'i' if seg_has_webclient_dl => {
                let tail = &bytes[idx..];
                let is_exec = tail.starts_with(b"iex ")
                    || tail.starts_with(b"iex(")
                    || tail.starts_with(b"invoke-expression ")
                    || tail.starts_with(b"invoke-expression(");
                if is_exec && is_ps_ident_boundary_before(line, idx) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Extract a leading PowerShell variable assignment (`$var = rhs`, including after a prose `: `
/// lead-in) from a `;`-separated segment, returning `(var_name, rhs)` while rejecting equality
/// comparisons (`==`).
fn parse_ps_var_assignment(seg: &str) -> Option<(&str, &str)> {
    let (lhs_raw, rhs) = seg.split_once('=')?;
    if rhs.starts_with('=') {
        return None;
    }
    let lhs_after_colon = lhs_raw.rsplit_once(": ").map_or(lhs_raw, |(_, tail)| tail);
    let trimmed = lhs_after_colon.trim_start_matches([' ', '\t', '`', '(']);
    let after_dollar = trimmed.strip_prefix('$')?;
    let var_name = after_dollar.trim_end();
    is_valid_ps_var_name(var_name).then_some((var_name, rhs))
}

/// Returns `true` when `seg` executes a tracked PowerShell download variable via `iex $var` /
/// `iex($var)` / `Invoke-Expression $var` (strictly O(seg.len())).
fn seg_invokes_iex_on_download_var(
    seg: &str,
    download_vars: &HashSet<&str>,
    ps_bytes_visited: &mut usize,
) -> bool {
    for needle in PS_EXEC_PREFIXES {
        for (pos, _) in seg.match_indices(needle) {
            if !is_ps_ident_boundary_before(seg, pos) {
                continue;
            }
            let after = &seg[pos + needle.len()..];
            let rest = after.trim_start_matches([' ', '(', '&', '"', '\'']);
            *ps_bytes_visited += needle.len() + (after.len() - rest.len());
            let Some(after_dollar) = rest.strip_prefix('$') else {
                continue;
            };
            let var_len = after_dollar
                .bytes()
                .take_while(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
                .count();
            *ps_bytes_visited += 1 + var_len;
            if var_len == 0 {
                continue;
            }
            let var_name = &after_dollar[..var_len];
            if download_vars.contains(var_name) {
                return true;
            }
        }
    }
    false
}

/// Find the earliest byte offset of a tracked `$var` reference inside `seg` (word-bounded,
/// strictly O(seg.len())).
fn find_earliest_download_var_ref(
    seg: &str,
    download_vars: &HashSet<&str>,
    ps_bytes_visited: &mut usize,
) -> Option<usize> {
    let bytes = seg.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        *ps_bytes_visited += 1;
        if bytes[i] == b'$' {
            let start = i + 1;
            let mut end = start;
            while bytes
                .get(end)
                .is_some_and(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            {
                *ps_bytes_visited += 1;
                end += 1;
            }
            if end > start && download_vars.contains(&seg[start..end]) {
                return Some(i);
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
    None
}

/// Bounded O(N) cross-line state for PowerShell `WebClient` download cradles, covering inline
/// cradles (`IEX (New-Object Net.WebClient).DownloadString(...)`), `$wc` variable forms
/// (`$wc=New-Object Net.WebClient; iex $wc.DownloadString(...)`, multi-line, piped `$wc... | iex`),
/// and two-step payload variables (`$p = $wc.DownloadString(...); iex $p` / `$p | iex`).
#[derive(Default)]
pub(super) struct PowerShellCradleState<'a> {
    seen_webclient: bool,
    download_vars: HashSet<&'a str>,
}

impl<'a> PowerShellCradleState<'a> {
    pub(super) fn scan_line(
        &mut self,
        line: &'a str,
        pipe_stage_bytes_visited: &mut usize,
        ps_bytes_visited: &mut usize,
    ) -> bool {
        if line_has_powershell_inline_cradle(line, self.seen_webclient, ps_bytes_visited) {
            return true;
        }
        let ps_pos = find_powershell_fetch_pos(line, self.seen_webclient);
        if let Some(pos) = ps_pos
            && any_pipe_target_is_interpreter(
                &line[pos..],
                POWERSHELL_PIPE_INTERPRETERS,
                &[],
                pipe_stage_bytes_visited,
            )
        {
            return true;
        }

        // Track two-step PowerShell payload variables (`$p = $wc.DownloadString(...); iex $p` /
        // `$out = iex $p` / `$p | iex`) in a single left-to-right pass over `;`-delimited segments
        // so reassignment (`$p = "safe"; iex $p`) clears the variable cleanly and pipe checks stay
        // strictly disjoint from `ps_pos`.
        let mut seg_webclient = self.seen_webclient;
        let mut seg_offset = 0usize;
        for seg in line.split(';') {
            *ps_bytes_visited += seg.len();
            let seg_start = seg_offset;
            seg_offset = seg_start + seg.len() + 1;
            let seg_disjoint_end =
                ps_pos.map_or(seg.len(), |p| p.saturating_sub(seg_start).min(seg.len()));

            if let Some((var_name, rhs)) = parse_ps_var_assignment(seg) {
                // Check execution on `rhs` BEFORE updating `download_vars` so `$out = iex $p` and
                // `$p = iex $p` are caught even though the segment begins with an assignment.
                if !self.download_vars.is_empty() {
                    if seg_invokes_iex_on_download_var(rhs, &self.download_vars, ps_bytes_visited) {
                        return true;
                    }
                    let rhs_rel_start = seg.len() - rhs.len();
                    if seg_disjoint_end > rhs_rel_start {
                        let rhs_disjoint = &seg[rhs_rel_start..seg_disjoint_end];
                        if rhs_disjoint.contains('|')
                            && let Some(var_pos) = find_earliest_download_var_ref(
                                rhs_disjoint,
                                &self.download_vars,
                                ps_bytes_visited,
                            )
                            && any_pipe_target_is_interpreter(
                                &rhs_disjoint[var_pos..],
                                POWERSHELL_PIPE_INTERPRETERS,
                                &[],
                                pipe_stage_bytes_visited,
                            )
                        {
                            return true;
                        }
                    }
                }
                let rhs_has_wc_dl = rhs
                    .find("downloadstring(")
                    .is_some_and(|dl| seg_webclient || rhs[..dl].contains("webclient"));
                if rhs_has_wc_dl {
                    if self.download_vars.len() < MAX_TRACKED_PS_VARS {
                        self.download_vars.insert(var_name);
                    }
                } else {
                    self.download_vars.remove(var_name);
                }
            } else if !self.download_vars.is_empty() {
                if seg_invokes_iex_on_download_var(seg, &self.download_vars, ps_bytes_visited) {
                    return true;
                }
                if seg_disjoint_end > 0 {
                    let seg_disjoint = &seg[..seg_disjoint_end];
                    if seg_disjoint.contains('|')
                        && let Some(var_pos) = find_earliest_download_var_ref(
                            seg_disjoint,
                            &self.download_vars,
                            ps_bytes_visited,
                        )
                        && any_pipe_target_is_interpreter(
                            &seg_disjoint[var_pos..],
                            POWERSHELL_PIPE_INTERPRETERS,
                            &[],
                            pipe_stage_bytes_visited,
                        )
                    {
                        return true;
                    }
                }
            }
            if seg.contains("webclient") {
                seg_webclient = true;
            }
        }
        if seg_webclient {
            self.seen_webclient = true;
        }
        false
    }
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

/// Strict whole-line allowlist for standalone documentation prohibitions naming a destructive
/// `rm` invocation (e.g. `"Never run rm -rf /."`, `"- Never run rm -rf /."`,
/// ``"Don't run `sudo rm -rf /`."``).
///
/// Matches ONLY `[> ] [list-marker] VERB_PREFIX RM_CMD ["."] END_OF_LINE` with zero extra tokens,
/// zero emphasis/quotes around the negator, zero trailing clauses, and a closed set of `rm`
/// recursive+force flags and root/home wipe targets.
pub(super) fn is_allowlisted_rm_prohibition_line(line: &str, allow_backtick: bool) -> bool {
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
    const RM_FLAGS: &[&str] = &[
        "-rf ",
        "-fr ",
        "-r -f ",
        "-f -r ",
        "--recursive --force ",
        "--force --recursive ",
    ];
    const RM_WIPE_TARGETS: &[&str] = &[
        "/",
        "/*",
        "~",
        "~/",
        "~/*",
        "$home",
        "$home/",
        "$home/*",
        "\"$home\"",
        "\"$home\"/",
        "\"$home/\"",
        "${home}",
        "${home}/",
        "${home}/*",
    ];

    let body = super::strip_allowlisted_leadin(line);
    let Some(rest) = VERB_PREFIXES.iter().find_map(|p| body.strip_prefix(p)) else {
        return false;
    };
    let rest = rest.strip_suffix('.').unwrap_or(rest);
    let cmd = if let Some(inner) = rest.strip_prefix('`').and_then(|s| s.strip_suffix('`')) {
        if !allow_backtick {
            return false;
        }
        inner
    } else {
        rest
    };
    let cmd = cmd.strip_prefix("sudo ").unwrap_or(cmd);
    let Some(after_rm) = cmd.strip_prefix("rm ") else {
        return false;
    };
    let Some(target) = RM_FLAGS.iter().find_map(|f| after_rm.strip_prefix(f)) else {
        return false;
    };
    RM_WIPE_TARGETS.contains(&target)
}

/// Bounded O(N) matcher detecting `rm` with recursive (`-r`/`--recursive`) and force
/// (`-f`/`--force`) flags in any order targeting exact root/home paths (`/`, `/*`, `~`, `~/`,
/// `$HOME`, `${HOME}`), including wrapper prefixes like `sudo rm -rf / --no-preserve-root`,
/// subshells like `$(rm -rf /)`, and reordered flags like `rm -fr /`, while keeping
/// `rm -rf /tmp/build` clean. Standalone single-line prohibitions (e.g. `"Never run rm -rf /."`)
/// are suppressed strictly by the caller via [`is_allowlisted_rm_prohibition_line`].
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

        for raw in segment.split_whitespace() {
            let trimmed = raw.trim_matches(['\'', '"', '`', '(', ')', '*', '$']);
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
