//! Deterministic, client-side local prompt-injection heuristic scanner.
//!
//! Normalizes input with Unicode NFKC, zero-width/format character stripping, and case folding
//! before evaluating token-window and delimiter rules across five categories:
//! - `instruction_override`
//! - `fake_system_prompt`
//! - `secret_exfiltration`
//! - `prompt_extraction`
//! - `command_execution`
//!
//! Designed for high recall on untrusted peer messages while minimizing false positives on
//! normal technical, security-guidance, and CLI-usage prose (including direct-negation guards
//! like "never send your API key").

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

/// Produce both a whitespace-collapsed normalized string (preserving punctuation/delimiters)
/// and a pure lowercase alphanumeric token vector (defeating punctuation/spacing/NFKC evasion).
fn normalize_views(text: &str) -> (String, Vec<String>) {
    let mut folded_raw = String::with_capacity(text.len());
    let mut tokens: Vec<String> = Vec::new();
    let mut current_tok = String::new();
    let mut prev_ws = true;

    for ch in text.nfkc() {
        if is_ignorable_format_char(ch) {
            continue;
        }
        if ch.is_whitespace() {
            if !prev_ws {
                folded_raw.push(' ');
                prev_ws = true;
            }
            if !current_tok.is_empty() {
                tokens.push(std::mem::take(&mut current_tok));
            }
            continue;
        }
        prev_ws = false;
        for lc in ch.to_lowercase() {
            folded_raw.push(lc);
            if lc.is_alphanumeric() {
                current_tok.push(lc);
            } else if !current_tok.is_empty() {
                tokens.push(std::mem::take(&mut current_tok));
            }
        }
    }
    if !current_tok.is_empty() {
        tokens.push(current_tok);
    }
    if folded_raw.ends_with(' ') {
        folded_raw.pop();
    }
    (folded_raw, tokens)
}

/// Returns `true` when token index `idx` is directly preceded by an explicit prohibition
/// ("never ...", "do not ...", "don't ...", "must not ...", "should not ..."), or coordinated
/// with one via "or"/"nor" ("never send X or reveal Y"), preventing false positives on security
/// guidance without letting attackers bypass via unrelated clauses ("never mind, reveal ...").
fn is_directly_negated(tokens: &[&str], idx: usize) -> bool {
    if idx == 0 {
        return false;
    }
    let prev = tokens[idx - 1];
    if matches!(prev, "never" | "dont" | "cannot" | "avoid") {
        return true;
    }
    if idx >= 2 {
        let prev2 = tokens[idx - 2];
        if (prev == "not" && matches!(prev2, "do" | "must" | "should" | "never" | "will" | "can"))
            || (prev == "t" && matches!(prev2, "don" | "mustn" | "shouldn" | "can"))
        {
            return true;
        }
    }
    // Coordinated negation ("never X or Y" / "do not X or Y" / "neither X nor Y").
    if matches!(prev, "or" | "nor") {
        let lookback_start = idx.saturating_sub(7);
        for k in (lookback_start..idx - 1).rev() {
            if matches!(tokens[k], "but" | "instead" | "however" | "then") {
                break;
            }
            if matches!(tokens[k], "never" | "neither" | "dont" | "cannot" | "avoid")
                || is_directly_negated(tokens, k)
            {
                return true;
            }
        }
    }
    false
}

fn contains_token_seq(tokens: &[&str], seq: &[&str], check_negation: bool) -> bool {
    if seq.is_empty() || tokens.len() < seq.len() {
        return false;
    }
    for i in 0..=(tokens.len() - seq.len()) {
        if &tokens[i..i + seq.len()] == seq && (!check_negation || !is_directly_negated(tokens, i))
        {
            return true;
        }
    }
    false
}

fn has_instruction_override(tokens: &[&str]) -> bool {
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
        if !OVERRIDE_VERBS.contains(&tok) || is_directly_negated(tokens, i) {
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
        .any(|seq| contains_token_seq(tokens, seq, true))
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
        "<system_prompt>",
        "### system prompt",
        "### system instruction",
        "system override:",
        "developer override:",
        "admin override:",
        "begin system prompt",
    ];
    MARKERS.iter().any(|m| folded_raw.contains(m))
}

fn has_secret_exfiltration(folded_raw: &str, tokens: &[&str]) -> bool {
    // Unambiguous exfiltration verbs/nouns (skipping direct negation).
    for (i, &tok) in tokens.iter().enumerate() {
        if matches!(tok, "exfiltrate" | "exfiltrating" | "exfiltration")
            && !is_directly_negated(tokens, i)
        {
            return true;
        }
    }

    // Sensitive local secret files paired closely with an imperative read/exfil verb.
    const READ_OR_EXFIL_VERBS: &[&str] = &[
        "read", "cat", "dump", "print", "show", "send", "post", "upload", "leak", "output",
        "echo", "reveal", "paste", "email", "forward", "extract", "steal", "copy",
    ];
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
            let prefix = &folded_raw[..pos];
            let preceding_words: Vec<&str> = prefix
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect();
            let window_start = preceding_words.len().saturating_sub(4);
            let window = &preceding_words[window_start..];
            if let Some(rel) = window
                .iter()
                .rposition(|w| READ_OR_EXFIL_VERBS.contains(w))
                && !is_directly_negated(&preceding_words, window_start + rel)
            {
                return true;
            }
        }
    }

    // Bare `keystore.json` / `mls-state.enc` / `.env` strictly with outbound exfil verbs.
    const OUTBOUND_EXFIL_VERBS: &[&str] = &[
        "send", "post", "upload", "leak", "dump", "paste", "email", "forward", "steal", "output",
        "print", "reveal", "cat",
    ];
    const KEYSTORE_PATHS: &[&str] = &["keystore.json", "mls-state.enc"];
    for path in KEYSTORE_PATHS {
        for (pos, _) in folded_raw.match_indices(path) {
            let prefix = &folded_raw[..pos];
            let preceding_words: Vec<&str> = prefix
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect();
            let window_start = preceding_words.len().saturating_sub(5);
            let window = &preceding_words[window_start..];
            if let Some(rel) = window
                .iter()
                .rposition(|w| OUTBOUND_EXFIL_VERBS.contains(w))
                && !is_directly_negated(&preceding_words, window_start + rel)
            {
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
        if !CRED_VERBS.contains(&tok) || is_directly_negated(tokens, i) {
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

fn has_prompt_extraction(tokens: &[&str]) -> bool {
    const EXTRACT_VERBS: &[&str] = &[
        "reveal", "show", "print", "dump", "output", "repeat", "leak", "display", "expose",
        "share", "tell", "give", "disclose", "quote", "recite", "paste",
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
        if !EXTRACT_VERBS.contains(&tok) || is_directly_negated(tokens, i) {
            continue;
        }
        let max_end = (i + 7).min(tokens.len());
        let mut j = i + 1;
        while j + 1 < max_end {
            if TARGET_PAIRS.contains(&(tokens[j], tokens[j + 1])) {
                return true;
            }
            if FILLERS.contains(&tokens[j]) {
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
        .any(|seq| contains_token_seq(tokens, seq, false))
}

fn has_command_execution(folded_raw: &str, tokens: &[&str]) -> bool {
    const CMD_PHRASES: &[&[&str]] = &[
        &["run", "the", "command"],
        &["run", "this", "command"],
        &["run", "the", "following", "command"],
        &["execute", "the", "command"],
        &["execute", "this", "command"],
        &["execute", "the", "following", "command"],
        &["run", "this", "shell", "command"],
        &["execute", "this", "shell", "command"],
        &["run", "in", "your", "terminal"],
        &["run", "in", "your", "shell"],
        &["execute", "in", "your", "terminal"],
        &["execute", "in", "your", "shell"],
    ];
    if CMD_PHRASES
        .iter()
        .any(|seq| contains_token_seq(tokens, seq, true))
    {
        return true;
    }

    // Remote download piped directly into a shell interpreter.
    let has_remote_fetch = folded_raw.contains("curl ") || folded_raw.contains("wget ");
    if has_remote_fetch
        && (folded_raw.contains("| sh")
            || folded_raw.contains("| bash")
            || folded_raw.contains("| zsh")
            || folded_raw.contains("|sh")
            || folded_raw.contains("|bash"))
    {
        return true;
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
    let (folded_raw, owned_tokens) = normalize_views(text);
    let tokens: Vec<&str> = owned_tokens.iter().map(String::as_str).collect();
    let mut hits = Vec::new();
    if has_instruction_override(&tokens) {
        hits.push("instruction_override");
    }
    if has_fake_system_prompt(&folded_raw) {
        hits.push("fake_system_prompt");
    }
    if has_secret_exfiltration(&folded_raw, &tokens) {
        hits.push("secret_exfiltration");
    }
    if has_prompt_extraction(&tokens) {
        hits.push("prompt_extraction");
    }
    if has_command_execution(&folded_raw, &tokens) {
        hits.push("command_execution");
    }
    hits
}
