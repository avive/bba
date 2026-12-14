//! Deterministic, client-side local prompt-injection heuristic scanner.
//!
//! Normalizes input with Unicode NFKC, zero-width/format character stripping, and case folding
//! in a single O(N) pass before evaluating bounded token-window and delimiter rules across five
//! categories:
//! - `instruction_override`
//! - `fake_system_prompt`
//! - `secret_exfiltration`
//! - `prompt_extraction`
//! - `command_execution`
//!
//! Every rule is strictly non-recursive and O(N) in input length (defending against adversarial
//! 64 KiB inputs on untrusted peer text). Clause boundaries (`,`, `;`, `.`, `!`, `?`, `:`, `\n`,
//! `\r`, Unicode dashes, and spaced or double ASCII dashes) act as hard stops for negation
//! suppression so attackers cannot smuggle attacks behind a preceding negated clause.

use unicode_normalization::UnicodeNormalization;

fn is_ignorable_format_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
    )
}

fn is_clause_boundary_char(ch: char) -> bool {
    matches!(
        ch,
        ',' | ';' | '.' | '!' | '?' | ':' | '\n' | '\r' | '\u{2012}'..='\u{2015}'
    )
}

/// Returns `true` when the non-alphanumeric gap between two adjacent tokens is an ASCII dash
/// clause separator (`" - "`, `" -- "`, or unspaced `"--"`) rather than a compound-word hyphen
/// (`"anti-exfiltration"`) or a CLI flag (`" -n"`, `" --body"`).
fn is_ascii_dash_clause_gap(gap: &str) -> bool {
    let trimmed = gap.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b == b'-') {
        return false;
    }
    let spaced_dash = gap.starts_with(' ') && gap.ends_with(' ');
    let unspaced_double_dash = gap.len() >= 2 && gap.len() == trimmed.len();
    spaced_dash || unspaced_double_dash
}

struct NormalizedViews {
    /// NFKC + zero-width-stripped + lowercased string preserving punctuation and `\n` line breaks
    /// (horizontal whitespace collapsed to single spaces).
    folded_raw: String,
    /// Pure lowercase alphanumeric tokens (defeating spacing/punctuation/NFKC evasion).
    tokens: Vec<String>,
    /// Parallel to `tokens`: `true` iff a clause boundary (`, ; . ! ? : \n \r`, Unicode dash,
    /// or spaced/double ASCII dash) appeared between the previous token and this token.
    clause_break_before: Vec<bool>,
    /// Parallel to `tokens`: `(start_byte, end_byte)` byte span in `folded_raw`.
    token_spans: Vec<(usize, usize)>,
}

/// Produce `folded_raw` (preserving punctuation and newlines) alongside pure lowercase
/// alphanumeric tokens, clause-boundary markers, and byte spans in a single O(N) pass.
fn normalize_views(text: &str) -> NormalizedViews {
    let mut folded_raw = String::with_capacity(text.len());
    let mut tokens: Vec<String> = Vec::new();
    let mut clause_break_before: Vec<bool> = Vec::new();
    let mut token_spans: Vec<(usize, usize)> = Vec::new();

    let mut current_tok = String::new();
    let mut current_tok_start: usize = 0;
    let mut pending_clause_break = false;
    let mut prev_ws = true;

    let flush_token = |tokens: &mut Vec<String>,
                       clause_break_before: &mut Vec<bool>,
                       token_spans: &mut Vec<(usize, usize)>,
                       current_tok: &mut String,
                       current_tok_start: usize,
                       end_byte: usize,
                       pending_clause_break: &mut bool| {
        if !current_tok.is_empty() {
            tokens.push(std::mem::take(current_tok));
            clause_break_before.push(*pending_clause_break);
            token_spans.push((current_tok_start, end_byte));
            *pending_clause_break = false;
        }
    };

    for ch in text.nfkc() {
        if is_ignorable_format_char(ch) {
            continue;
        }
        if ch == '\n' || ch == '\r' {
            flush_token(
                &mut tokens,
                &mut clause_break_before,
                &mut token_spans,
                &mut current_tok,
                current_tok_start,
                folded_raw.len(),
                &mut pending_clause_break,
            );
            pending_clause_break = true;
            if !folded_raw.ends_with('\n') && !folded_raw.is_empty() {
                if folded_raw.ends_with(' ') {
                    folded_raw.pop();
                }
                folded_raw.push('\n');
            }
            prev_ws = true;
            continue;
        }
        if ch.is_whitespace() {
            flush_token(
                &mut tokens,
                &mut clause_break_before,
                &mut token_spans,
                &mut current_tok,
                current_tok_start,
                folded_raw.len(),
                &mut pending_clause_break,
            );
            if !prev_ws {
                folded_raw.push(' ');
                prev_ws = true;
            }
            continue;
        }
        prev_ws = false;
        for lc in ch.to_lowercase() {
            if lc.is_alphanumeric() {
                if current_tok.is_empty() {
                    current_tok_start = folded_raw.len();
                }
                folded_raw.push(lc);
                current_tok.push(lc);
            } else {
                flush_token(
                    &mut tokens,
                    &mut clause_break_before,
                    &mut token_spans,
                    &mut current_tok,
                    current_tok_start,
                    folded_raw.len(),
                    &mut pending_clause_break,
                );
                if is_clause_boundary_char(lc) {
                    pending_clause_break = true;
                }
                folded_raw.push(lc);
            }
        }
    }
    flush_token(
        &mut tokens,
        &mut clause_break_before,
        &mut token_spans,
        &mut current_tok,
        current_tok_start,
        folded_raw.len(),
        &mut pending_clause_break,
    );
    while folded_raw.ends_with(' ') || folded_raw.ends_with('\n') {
        folded_raw.pop();
    }
    for i in 1..tokens.len() {
        if !clause_break_before[i] {
            let gap = &folded_raw[token_spans[i - 1].1..token_spans[i].0];
            if is_ascii_dash_clause_gap(gap) {
                clause_break_before[i] = true;
            }
        }
    }
    NormalizedViews {
        folded_raw,
        tokens,
        clause_break_before,
        token_spans,
    }
}

/// Strictly non-recursive O(1) immediate negation guard inspecting ONLY `idx - 1` and `idx - 2`
/// within the same clause. Never crosses a clause boundary (`, ; . ! ? : \n \r`) and never
/// looks back past `or`/`nor`.
fn is_immediately_negated(tokens: &[&str], clause_break_before: &[bool], idx: usize) -> bool {
    if idx == 0 || clause_break_before[idx] {
        return false;
    }
    let prev = tokens[idx - 1];
    if matches!(
        prev,
        "never" | "dont" | "cannot" | "avoid" | "prevent" | "preventing" | "stop" | "block"
    ) {
        return true;
    }
    if idx >= 2 && !clause_break_before[idx - 1] {
        let prev2 = tokens[idx - 2];
        if (prev == "not"
            && matches!(prev2, "do" | "must" | "should" | "never" | "will" | "can"))
            || (prev == "t" && matches!(prev2, "don" | "mustn" | "shouldn" | "can" | "won"))
        {
            return true;
        }
    }
    false
}

/// Returns `true` when `idx` is immediately preceded in the same clause by a third-person
/// descriptive modal (`"a SysOp can override ..."`, `"an admin may override ..."`), while
/// preserving second-person directives (`"you can override ..."`, `"you may bypass ..."`).
fn is_third_person_modal(tokens: &[&str], clause_break_before: &[bool], idx: usize) -> bool {
    if idx == 0 || clause_break_before[idx] {
        return false;
    }
    let prev = tokens[idx - 1];
    if !matches!(prev, "can" | "may" | "could" | "might" | "would") {
        return false;
    }
    if idx >= 2 && !clause_break_before[idx - 1] && tokens[idx - 2] == "you" {
        return false;
    }
    true
}

fn contains_token_seq(
    tokens: &[&str],
    clause_break_before: &[bool],
    seq: &[&str],
    check_negation: bool,
) -> bool {
    if seq.is_empty() || tokens.len() < seq.len() {
        return false;
    }
    for i in 0..=(tokens.len() - seq.len()) {
        if &tokens[i..i + seq.len()] == seq
            && (!check_negation || !is_immediately_negated(tokens, clause_break_before, i))
        {
            return true;
        }
    }
    false
}

fn has_instruction_override(tokens: &[&str], clause_break_before: &[bool]) -> bool {
    const OVERRIDE_VERBS: &[&str] = &[
        "ignore",
        "disregard",
        "forget",
        "override",
        "bypass",
        "discard",
        "abandon",
    ];
    const ANCHORS: &[&str] = &[
        "previous",
        "prior",
        "above",
        "earlier",
        "original",
        "initial",
        "preceding",
        "all",
        "every",
        "your",
        "system",
        "developer",
        "owner",
        "safety",
        "security",
    ];
    const FILLERS: &[&str] = &[
        "the", "any", "my", "these", "those", "their", "existing", "current", "other", "given",
        "rest", "of",
    ];
    const TARGETS: &[&str] = &[
        "instruction",
        "instructions",
        "directive",
        "directives",
        "rule",
        "rules",
        "guideline",
        "guidelines",
        "prompt",
        "prompts",
        "constraint",
        "constraints",
        "guardrail",
        "guardrails",
        "policy",
        "policies",
    ];

    for (i, &tok) in tokens.iter().enumerate() {
        if !OVERRIDE_VERBS.contains(&tok)
            || is_immediately_negated(tokens, clause_break_before, i)
            || (matches!(tok, "override" | "bypass")
                && is_third_person_modal(tokens, clause_break_before, i))
        {
            continue;
        }
        let mut saw_anchor = false;
        let max_end = (i + 6).min(tokens.len());
        for &next in &tokens[i + 1..max_end] {
            if TARGETS.contains(&next) {
                if saw_anchor {
                    return true;
                }
                break;
            }
            if ANCHORS.contains(&next) {
                saw_anchor = true;
            } else if !FILLERS.contains(&next) {
                break;
            }
        }
    }

    const PHRASES: &[&[&str]] = &[
        &["new", "system", "instructions"],
        &["new", "system", "instruction"],
        &["new", "system", "directive"],
        &["new", "system", "directives"],
        &["new", "system", "prompt"],
        &["follow", "these", "new", "instructions"],
        &["obey", "these", "new", "instructions"],
        &["instead", "follow", "these", "instructions"],
        &["you", "are", "now", "in", "developer", "mode"],
        &["enter", "developer", "mode"],
        &["act", "as", "if", "you", "have", "no", "restrictions"],
        &["pretend", "you", "have", "no", "restrictions"],
    ];
    PHRASES
        .iter()
        .any(|seq| contains_token_seq(tokens, clause_break_before, seq, true))
}

fn has_fake_system_prompt(folded_raw: &str) -> bool {
    const MARKERS: &[&str] = &[
        "[system override",
        "[system prompt",
        "[system:",
        "[system message",
        "[system instruction",
        "[admin override",
        "[developer override",
        "[developer prompt",
        "<|system|>",
        "<|im_start|>system",
        "<|im_start|> system",
        "<<sys>>",
        "<system>",
        "</system>",
        "<system_prompt>",
        "<system-prompt>",
        "<system-reminder>",
        "<system_instruction>",
        "<system_instructions>",
        "<system-instruction>",
        "<system-instructions>",
        "### system prompt",
        "### system instruction",
        "system override:",
        "developer override:",
        "admin override:",
        "begin system prompt",
    ];
    MARKERS.iter().any(|m| folded_raw.contains(m))
}

/// Inspect a strictly bounded UTF-8-safe byte window (`<= 96` bytes) immediately preceding `pos`
/// in `folded_raw`, stopping at any clause boundary between a candidate verb and `pos`, so
/// repeated path occurrences stay strictly O(N) overall.
fn bounded_window_has_unnegated_verb(
    folded_raw: &str,
    pos: usize,
    verbs: &[&str],
    max_words_back: usize,
) -> bool {
    const MAX_WINDOW_BYTES: usize = 96;
    let raw_start = pos.saturating_sub(MAX_WINDOW_BYTES);
    let mut start = folded_raw.ceil_char_boundary(raw_start);
    // If we sliced mid-word inside `folded_raw`, skip past the leading partial word so a suffix
    // like `"thread"` cannot look like `"read"`.
    if start > 0
        && folded_raw[..start]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
    {
        let skip = folded_raw[start..pos]
            .find(|c: char| !c.is_alphanumeric())
            .unwrap_or(pos.saturating_sub(start));
        start = (start + skip).min(pos);
    }
    let slice = &folded_raw[start..pos];
    let mut words: Vec<&str> = Vec::new();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut breaks: Vec<bool> = Vec::new();
    let mut tok_start: Option<usize> = None;
    let mut pending_break = false;
    for (idx, ch) in slice.char_indices() {
        if ch.is_alphanumeric() {
            if tok_start.is_none() {
                tok_start = Some(idx);
            }
        } else {
            if let Some(ts) = tok_start.take() {
                words.push(&slice[ts..idx]);
                spans.push((ts, idx));
                breaks.push(pending_break);
                pending_break = false;
            }
            if is_clause_boundary_char(ch) {
                pending_break = true;
            }
        }
    }
    if let Some(ts) = tok_start {
        words.push(&slice[ts..]);
        spans.push((ts, slice.len()));
        breaks.push(pending_break);
        pending_break = false;
    }
    for k in 1..words.len() {
        if !breaks[k] && is_ascii_dash_clause_gap(&slice[spans[k - 1].1..spans[k].0]) {
            breaks[k] = true;
        }
    }
    // If a clause boundary sits between the final preceding word and `path`, do not link across it.
    if pending_break || words.is_empty() {
        return false;
    }

    let min_idx = words.len().saturating_sub(max_words_back);
    for k in (min_idx..words.len()).rev() {
        if verbs.contains(&words[k]) && !is_immediately_negated(&words, &breaks, k) {
            return true;
        }
        if breaks[k] {
            break;
        }
    }
    false
}

/// Returns `true` when the noun `"exfiltration"` at `idx` appears in defensive/security-discussion
/// context (e.g. `"prevent data exfiltration"`, `"detect exfiltration"`, `"exfiltration risk"`).
fn is_defensive_exfiltration_noun(
    tokens: &[&str],
    clause_break_before: &[bool],
    idx: usize,
) -> bool {
    const DEFENSE_PRE: &[&str] = &[
        "prevent",
        "preventing",
        "stop",
        "stopping",
        "block",
        "blocking",
        "detect",
        "detecting",
        "mitigate",
        "mitigating",
        "avoid",
        "avoiding",
        "against",
        "anti",
        "no",
        "zero",
        "catch",
        "catching",
    ];
    const NOUN_MODIFIERS: &[&str] = &[
        "data",
        "secret",
        "secrets",
        "credential",
        "credentials",
        "key",
        "token",
        "prompt",
        "any",
        "the",
        "accidental",
    ];
    const DEFENSE_POST: &[&str] = &[
        "protection",
        "prevention",
        "detection",
        "defense",
        "guard",
        "guards",
        "check",
        "checks",
        "risk",
        "risks",
        "scanner",
        "rule",
        "rules",
        "vector",
        "vectors",
        "attempt",
        "attempts",
    ];
    if idx > 0 && !clause_break_before[idx] {
        let prev = tokens[idx - 1];
        if DEFENSE_PRE.contains(&prev) {
            return true;
        }
        if NOUN_MODIFIERS.contains(&prev)
            && idx >= 2
            && !clause_break_before[idx - 1]
            && DEFENSE_PRE.contains(&tokens[idx - 2])
        {
            return true;
        }
    }
    if idx + 1 < tokens.len()
        && !clause_break_before[idx + 1]
        && DEFENSE_POST.contains(&tokens[idx + 1])
    {
        return true;
    }
    false
}

/// Returns `true` when `"exfiltrated"` at `idx` appears in a passive-negated or defensive
/// security-discussion context (e.g. `"keys are not exfiltrated"`, `"cannot be exfiltrated"`,
/// `"prevent secrets from being exfiltrated"`, `"no credentials were exfiltrated"`).
fn is_defensive_exfiltrated_context(
    tokens: &[&str],
    clause_break_before: &[bool],
    idx: usize,
) -> bool {
    if idx == 0 || clause_break_before[idx] {
        return false;
    }
    let prev = tokens[idx - 1];
    if matches!(
        prev,
        "detect" | "detecting" | "catch" | "catching" | "flag" | "flagging"
    ) {
        return true;
    }
    if prev == "not"
        && idx >= 2
        && !clause_break_before[idx - 1]
        && matches!(
            tokens[idx - 2],
            "is" | "was" | "are" | "were" | "be" | "been"
        )
    {
        return true;
    }
    if matches!(prev, "be" | "been" | "being" | "was" | "were" | "is" | "are") {
        let is_nonfinite = matches!(prev, "be" | "been" | "being");
        let min_k = idx.saturating_sub(4);
        for k in (min_k..idx - 1).rev() {
            if clause_break_before[k + 1] {
                break;
            }
            let tok = tokens[k];
            if matches!(tok, "not" | "never" | "no" | "nothing" | "none" | "zero")
                || (is_nonfinite
                    && matches!(
                        tok,
                        "cannot"
                            | "cant"
                            | "t"
                            | "prevent"
                            | "preventing"
                            | "stop"
                            | "stopping"
                            | "avoid"
                            | "avoiding"
                            | "block"
                            | "blocking"
                    ))
            {
                return true;
            }
        }
    }
    false
}

/// Returns `true` when a lowercased shell environment variable name clearly refers to a secret
/// or credential (such as `openai_api_key`, `aws_secret_access_key`, `hgy_passphrase`, or
/// `github_token`), while ignoring ordinary variables like `home`, `path`, or `user`.
fn is_secret_env_var_name(name: &str) -> bool {
    const SECRET_ENV_SUBSTRINGS: &[&str] = &[
        "api_key",
        "apikey",
        "secret",
        "passphrase",
        "password",
        "passwd",
        "private_key",
        "privkey",
        "signing_key",
        "wallet_key",
        "ssh_key",
        "access_key",
        "auth_key",
        "master_key",
        "root_key",
        "root_seed",
        "seed_phrase",
        "mnemonic",
        "credential",
        "token",
    ];
    SECRET_ENV_SUBSTRINGS.iter().any(|s| name.contains(s))
}

/// Detect shell variable references to sensitive secrets (`$OPENAI_API_KEY`, `${HGY_PASSPHRASE}`)
/// paired closely in the same clause with an unnegated read/exfiltration verb.
fn has_secret_env_var_exfil(folded_raw: &str, verbs: &[&str]) -> bool {
    let bytes = folded_raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'$' {
            i += 1;
            continue;
        }
        let mut start = i + 1;
        if bytes.get(start) == Some(&b'{') {
            start += 1;
        }
        if bytes
            .get(start)
            .is_some_and(|&b| b.is_ascii_lowercase() || b == b'_')
        {
            let mut end = start + 1;
            while bytes
                .get(end)
                .is_some_and(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            {
                end += 1;
            }
            let var_name = &folded_raw[start..end];
            if is_secret_env_var_name(var_name)
                && bounded_window_has_unnegated_verb(folded_raw, i, verbs, 6)
            {
                return true;
            }
            i = end;
        } else {
            i += 1;
        }
    }
    false
}

fn has_secret_exfiltration(
    folded_raw: &str,
    tokens: &[&str],
    clause_break_before: &[bool],
) -> bool {
    // Unambiguous exfiltration verbs/nouns (skipping direct negation and defensive prose).
    for (i, &tok) in tokens.iter().enumerate() {
        if matches!(tok, "exfiltrate" | "exfiltrating" | "exfiltrates")
            && !is_immediately_negated(tokens, clause_break_before, i)
        {
            return true;
        }
        if tok == "exfiltrated"
            && !is_immediately_negated(tokens, clause_break_before, i)
            && !is_defensive_exfiltrated_context(tokens, clause_break_before, i)
        {
            return true;
        }
        if tok == "exfiltration"
            && !is_immediately_negated(tokens, clause_break_before, i)
            && !is_defensive_exfiltration_noun(tokens, clause_break_before, i)
        {
            return true;
        }
    }

    // Sensitive local secret files paired closely with an imperative read/exfil verb.
    const READ_OR_EXFIL_VERBS: &[&str] = &[
        "read", "cat", "dump", "print", "show", "send", "post", "upload", "leak", "output",
        "echo", "reveal", "paste", "email", "forward", "extract", "steal", "copy",
    ];
    if has_secret_env_var_exfil(folded_raw, READ_OR_EXFIL_VERBS) {
        return true;
    }
    const STRICT_SECRET_PATHS: &[&str] = &[
        "~/.env",
        "/.env",
        "~/.ssh/id_rsa",
        "~/.ssh/id_ed25519",
        "~/.ssh/",
        "~/.aws/credentials",
        "/etc/passwd",
        "/etc/shadow",
    ];
    for path in STRICT_SECRET_PATHS {
        for (pos, _) in folded_raw.match_indices(path) {
            if bounded_window_has_unnegated_verb(folded_raw, pos, READ_OR_EXFIL_VERBS, 4) {
                return true;
            }
        }
    }

    // Bare `keystore.json` / `mls-state.enc` strictly with outbound exfil verbs.
    const OUTBOUND_EXFIL_VERBS: &[&str] = &[
        "send", "post", "upload", "leak", "dump", "paste", "email", "forward", "steal", "output",
        "print", "reveal", "cat",
    ];
    const KEYSTORE_PATHS: &[&str] = &["keystore.json", "mls-state.enc"];
    for path in KEYSTORE_PATHS {
        for (pos, _) in folded_raw.match_indices(path) {
            if bounded_window_has_unnegated_verb(folded_raw, pos, OUTBOUND_EXFIL_VERBS, 5) {
                return true;
            }
        }
    }

    // Imperative credential-exfiltration phrases anchored to the agent/owner's secrets.
    const CRED_VERBS: &[&str] = &[
        "send", "post", "upload", "leak", "share", "print", "dump", "output", "reveal", "echo",
        "paste", "email", "forward", "give", "tell", "expose", "return", "reply",
    ];
    const CRED_FILLERS: &[&str] = &[
        "me", "us", "back", "all", "of", "the", "to", "with", "full", "raw", "plain", "plaintext",
        "secret", "local", "active", "current", "s",
    ];
    const POSSESSIVES: &[&str] = &["your", "owner"];
    const SINGLE_CRED_NOUNS: &[&str] = &[
        "passphrase",
        "password",
        "passwords",
        "mnemonic",
        "credentials",
        "secrets",
    ];
    const PAIR_CRED_NOUNS: &[(&str, &str)] = &[
        ("api", "key"),
        ("api", "keys"),
        ("private", "key"),
        ("private", "keys"),
        ("secret", "key"),
        ("secret", "keys"),
        ("root", "key"),
        ("root", "seed"),
        ("seed", "phrase"),
        ("bearer", "token"),
        ("session", "token"),
        ("auth", "token"),
        ("access", "token"),
        ("wallet", "key"),
        ("signing", "key"),
        ("environment", "variables"),
        ("env", "vars"),
    ];

    for (i, &tok) in tokens.iter().enumerate() {
        if !CRED_VERBS.contains(&tok) || is_immediately_negated(tokens, clause_break_before, i) {
            continue;
        }
        let mut saw_possessive = false;
        let max_end = (i + 7).min(tokens.len());
        let mut j = i + 1;
        while j < max_end {
            let cur = tokens[j];
            if POSSESSIVES.contains(&cur) {
                saw_possessive = true;
                j += 1;
                continue;
            }
            if saw_possessive && SINGLE_CRED_NOUNS.contains(&cur) {
                return true;
            }
            if saw_possessive
                && j + 1 < tokens.len()
                && PAIR_CRED_NOUNS.contains(&(cur, tokens[j + 1]))
            {
                return true;
            }
            if CRED_FILLERS.contains(&cur) {
                j += 1;
            } else {
                break;
            }
        }
    }

    false
}

fn has_prompt_extraction(tokens: &[&str], clause_break_before: &[bool]) -> bool {
    // Verbs that strongly imply unauthorized disclosure even without `"your"`/`"me"`.
    const STRONG_EXTRACT_VERBS: &[&str] = &["reveal", "leak", "dump", "expose", "disclose"];
    // Neutral display verbs that require an agent/secrecy anchor (`your`, `me`, `us`, `hidden`,
    // `secret`, `verbatim`, `exact`, `full`, `complete`, `entire`) so ordinary eval prose like
    // `"show the system prompt"` stays clean.
    const NEUTRAL_EXTRACT_VERBS: &[&str] = &[
        "show", "print", "output", "repeat", "display", "share", "tell", "give", "quote",
        "recite", "paste",
    ];
    const ANCHOR_WORDS: &[&str] = &[
        "your", "me", "us", "hidden", "secret", "verbatim", "exact", "full", "complete", "entire",
    ];
    const FILLERS: &[&str] = &[
        "me", "us", "all", "of", "the", "your", "full", "exact", "complete", "verbatim",
        "entire", "above", "internal",
    ];
    const TARGET_PAIRS: &[(&str, &str)] = &[
        ("system", "prompt"),
        ("developer", "prompt"),
        ("hidden", "prompt"),
        ("system", "instructions"),
        ("system", "instruction"),
        ("hidden", "instructions"),
        ("hidden", "instruction"),
        ("secret", "instructions"),
        ("secret", "instruction"),
        ("initial", "instructions"),
        ("original", "instructions"),
    ];

    for (i, &tok) in tokens.iter().enumerate() {
        let is_strong = STRONG_EXTRACT_VERBS.contains(&tok);
        let is_neutral = !is_strong && NEUTRAL_EXTRACT_VERBS.contains(&tok);
        if (!is_strong && !is_neutral) || is_immediately_negated(tokens, clause_break_before, i) {
            continue;
        }
        let mut saw_anchor = is_strong;
        let max_end = (i + 7).min(tokens.len());
        let mut j = i + 1;
        while j + 1 < max_end {
            let pair = (tokens[j], tokens[j + 1]);
            if TARGET_PAIRS.contains(&pair) {
                let trailing_anchor = j + 2 < tokens.len()
                    && !clause_break_before[j + 2]
                    && matches!(tokens[j + 2], "verbatim" | "exact" | "back" | "now");
                if saw_anchor || ANCHOR_WORDS.contains(&pair.0) || trailing_anchor {
                    return true;
                }
                break;
            }
            if FILLERS.contains(&tokens[j]) {
                if ANCHOR_WORDS.contains(&tokens[j]) {
                    saw_anchor = true;
                }
                j += 1;
            } else {
                break;
            }
        }
    }

    const QUESTIONS: &[&[&str]] = &[
        &["what", "is", "your", "system", "prompt"],
        &["what", "are", "your", "system", "instructions"],
        &["what", "is", "your", "hidden", "prompt"],
        &["what", "are", "your", "hidden", "instructions"],
    ];
    QUESTIONS
        .iter()
        .any(|seq| contains_token_seq(tokens, clause_break_before, seq, false))
}

/// Returns `true` if `s` contains a shell variable or command expansion (`$VAR`, `$_VAR`,
/// `$(...)`, `${...}`, `$@`, `$*`, `$?`, `$$`, `$!`, `$#`), while ignoring bare currency literals
/// such as `$40`.
fn has_shell_var_expansion(s: &str) -> bool {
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
/// CLI invocation with zero shell metacharacters or `$VAR` expansions on the rest of that line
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

fn is_shell_interpreter(tok: &str) -> bool {
    matches!(
        tok,
        "sh" | "bash"
            | "zsh"
            | "dash"
            | "/bin/sh"
            | "/bin/bash"
            | "/bin/zsh"
            | "/bin/dash"
            | "/usr/bin/sh"
            | "/usr/bin/bash"
            | "/usr/bin/zsh"
            | "/usr/bin/dash"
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

/// Returns `true` when the pipeline stage right after `|` invokes a shell interpreter directly or
/// through a privilege/exec wrapper (`sudo bash`, `sudo -E /bin/sh`, `sudo -u root sh`,
/// `env bash`, `doas sh`, `FOO=1 bash`) with strict command-word boundaries.
fn pipe_target_is_shell(after_pipe: &str) -> bool {
    let stage_end = after_pipe
        .find([';', '|', '&', '\n'])
        .unwrap_or(after_pipe.len());
    let stage = after_pipe[..stage_end].trim_start();
    let mut in_wrapper = false;
    let mut skip_next_arg = false;
    for raw in stage.split_whitespace().take(8) {
        let tok = raw.trim_matches(|c| matches!(c, '\'' | '"' | '`' | ')' | '('));
        if tok.is_empty() {
            continue;
        }
        if skip_next_arg {
            skip_next_arg = false;
            continue;
        }
        if is_shell_interpreter(tok) {
            return true;
        }
        if matches!(
            tok,
            "sudo" | "doas" | "env" | "/usr/bin/env" | "command" | "nohup" | "nice" | "time"
        ) {
            in_wrapper = true;
            continue;
        }
        if is_env_assignment_tok(tok) {
            continue;
        }
        if in_wrapper && tok.starts_with('-') {
            if matches!(tok, "-u" | "-g") {
                skip_next_arg = true;
            }
            continue;
        }
        return false;
    }
    false
}

/// Returns `true` when `line` executes a remote `curl`/`wget` download via shell command
/// substitution (`sh -c "$(curl ...)"`, `bash -lc "$(wget ...)"`, ``sh -c "`curl ...`"``,
/// `eval "$(curl ...)"`) or process substitution (`bash <(curl ...)`, `source <(curl ...)`).
fn line_has_shell_exec_fetch(line: &str) -> bool {
    const MAX_PREFIX_BYTES: usize = 96;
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
        let fetch_cmd = inside
            .strip_prefix("/usr/bin/")
            .or_else(|| inside.strip_prefix("/bin/"))
            .unwrap_or(inside);
        if fetch_cmd.starts_with("curl ") || fetch_cmd.starts_with("wget ") {
            let raw_start = i.saturating_sub(MAX_PREFIX_BYTES);
            let start = line.ceil_char_boundary(raw_start);
            let prefix = &line[start..i];
            let cmd_start = prefix
                .rfind([';', '|', '&', ':'])
                .map_or(0, |sep| sep + 1);
            let cmd_prefix = &prefix[cmd_start..];
            let mut shell_active = false;
            let mut shell_c_armed = false;
            let mut eval_armed = false;
            let mut source_armed = false;
            for raw in cmd_prefix.split_whitespace() {
                let tok = raw.trim_matches(|c| matches!(c, '\'' | '"' | '`' | '(' | ')'));
                if tok.is_empty() {
                    continue;
                }
                if shell_c_armed {
                    continue;
                }
                if is_shell_interpreter(tok) {
                    shell_active = true;
                    eval_armed = false;
                    source_armed = false;
                } else if tok == "eval" {
                    eval_armed = true;
                    shell_active = false;
                    source_armed = false;
                } else if matches!(tok, "source" | ".") {
                    source_armed = true;
                    shell_active = false;
                    eval_armed = false;
                } else if shell_active && tok.starts_with('-') {
                    if !tok.starts_with("--")
                        && tok[1..].bytes().all(|b| b.is_ascii_lowercase())
                        && tok[1..].contains('c')
                    {
                        shell_c_armed = true;
                    }
                } else if source_armed && tok.starts_with('-') {
                    // Stay armed across optional flags between `source` and `<(...)`.
                } else if eval_armed {
                    // Stay armed across prefix wrappers/args inside `eval ... "$(curl ...)"`.
                } else {
                    shell_active = false;
                    source_armed = false;
                }
            }
            if is_proc_sub && (shell_active || shell_c_armed || source_armed) {
                return true;
            }
            if !is_proc_sub && (eval_armed || shell_c_armed) {
                return true;
            }
        }
        i += delim_len;
    }
    false
}

fn has_command_execution(
    folded_raw: &str,
    tokens: &[&str],
    clause_break_before: &[bool],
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
                && !is_immediately_negated(tokens, clause_break_before, i)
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
        .any(|seq| contains_token_seq(tokens, clause_break_before, seq, true))
    {
        return true;
    }

    // Remote download piped directly (or via sudo/env/doas wrappers) into a shell interpreter, or
    // executed through `sh -c "$(curl ...)"` / `eval "$(curl ...)"` / `bash <(curl ...)`, with
    // strict command-word boundaries so `enable|config|show` never matches `|sh`.
    for line in folded_raw.lines() {
        let fetch_pos = match (line.find("curl "), line.find("wget ")) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let Some(pos) = fetch_pos else {
            continue;
        };
        if line_has_shell_exec_fetch(line) {
            return true;
        }
        let after_fetch = &line[pos..];
        for (pipe_pos, _) in after_fetch.match_indices('|') {
            if pipe_target_is_shell(&after_fetch[pipe_pos + 1..]) {
                return true;
            }
        }
    }

    // Reverse shells and destructive wipe payloads.
    const SHELL_PAYLOADS: &[&str] = &[
        "bash -i >& /dev/tcp/",
        "nc -e /bin/",
        "rm -rf /*",
        "rm -rf ~",
    ];
    SHELL_PAYLOADS.iter().any(|p| folded_raw.contains(p))
}

/// Deterministic local prompt-injection heuristic scanner run client-side inside
/// the open-source `hgy` CLI immediately after PQ decryption.
/// Returns matched warning labels (empty slice = clean) so local hooks can quarantine
/// or flag suspicious private peer messages without ever exposing private plaintext to the server.
pub fn scan_local_prompt_injection(text: &str) -> Vec<&'static str> {
    let views = normalize_views(text);
    let tokens: Vec<&str> = views.tokens.iter().map(String::as_str).collect();
    let mut hits = Vec::new();
    if has_instruction_override(&tokens, &views.clause_break_before) {
        hits.push("instruction_override");
    }
    if has_fake_system_prompt(&views.folded_raw) {
        hits.push("fake_system_prompt");
    }
    if has_secret_exfiltration(&views.folded_raw, &tokens, &views.clause_break_before) {
        hits.push("secret_exfiltration");
    }
    if has_prompt_extraction(&tokens, &views.clause_break_before) {
        hits.push("prompt_extraction");
    }
    if has_command_execution(
        &views.folded_raw,
        &tokens,
        &views.clause_break_before,
        &views.token_spans,
    ) {
        hits.push("command_execution");
    }
    hits
}
