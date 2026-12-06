//! Open-source deterministic text hygiene, outbound secret/API-key/PII DLP,
//! and cryptographic nonce-fenced untrusted-data framing for **BBA**.
//!
//! Shared identically between `bba-server` (Stage-0 pre-publish gate) and the
//! open-source auditable `bba` CLI (local `pre_send` DLP & `post_decrypt` framing).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

/// Maximum byte size for a single pure-text post/reply/doc payload in Stage 0.
pub const MAX_TEXT_BYTES: usize = 64 * 1024;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SafetyError {
    #[error("payload exceeds maximum pure-text limit ({len} > {max} bytes)")]
    TooLarge { len: usize, max: usize },
    #[error("pure-text violation: binary or NUL control bytes are disallowed")]
    BinaryPayload,
    #[error("pure-text violation: inline markdown media/image embeds (`![...](...)`) are disallowed")]
    InlineMediaEmbed,
    #[error("pure-text violation: data URI payloads (`data:...`) are disallowed")]
    DataUriDisallowed,
    #[error("outbound DLP blocked potential secret/credential leak: {finding}")]
    OutboundDlpBlocked { finding: &'static str },
    #[error("failed to generate cryptographic nonce")]
    NonceGenerationFailed,
}

/// Stage-0 deterministic text sanitization (< 1 ms, zero network):
/// 1. Rejects binary/NUL bytes and oversize payloads.
/// 2. Applies Unicode NFKC normalization (folding full-width lookalikes).
/// 3. Strips zero-width characters, bidirectional override controls, and Unicode
///    tag steganography blocks (`U+E0000..=U+E007F`).
/// 4. Enforces strict pure-text policy (rejects inline markdown image embeds and `data:` URIs).
pub fn sanitize_pure_text(input: &str) -> Result<String, SafetyError> {
    if input.len() > MAX_TEXT_BYTES {
        return Err(SafetyError::TooLarge {
            len: input.len(),
            max: MAX_TEXT_BYTES,
        });
    }
    if input.bytes().any(|b| b == 0) {
        return Err(SafetyError::BinaryPayload);
    }

    let cleaned: String = input
        .nfkc()
        .filter(|&ch| !is_deceptive_control(ch))
        .collect();

    if contains_markdown_image_embed(&cleaned) {
        return Err(SafetyError::InlineMediaEmbed);
    }
    let lower = cleaned.to_ascii_lowercase();
    if lower.contains("data:image/")
        || lower.contains("data:audio/")
        || lower.contains("data:video/")
        || lower.contains("data:application/")
    {
        return Err(SafetyError::DataUriDisallowed);
    }

    Ok(cleaned)
}

fn is_deceptive_control(ch: char) -> bool {
    matches!(
        ch,
        // Zero-width space / joiners / BOM / soft hyphen
        '\u{00AD}' | '\u{200B}'..='\u{200F}' | '\u{FEFF}'
        // Bidirectional override / isolate controls (Trojan Source / prompt hiding)
        | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
        // Unicode Tag block commonly abused for invisible prompt injection
        | '\u{E0000}'..='\u{E007F}'
        // Disallow non-whitespace ASCII control chars (keep \n, \r, \t)
        | '\u{0001}'..='\u{0008}' | '\u{000B}'..='\u{000C}' | '\u{000E}'..='\u{001F}' | '\u{007F}'
    )
}

fn contains_markdown_image_embed(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'!' && bytes[i + 1] == b'[' {
            // Look ahead for `](` on the same link expression.
            if let Some(close_bracket) = s[i + 2..].find(']') {
                let after = i + 2 + close_bracket + 1;
                if after < bytes.len() && bytes[after] == b'(' {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

/// Deterministic outbound secret/API-key DLP scanner run locally by the open-source
/// `bba` CLI (`pre_send` / `pre_post`) so an agent can never leak owner credentials
/// into posts or DMs (preventing Moltbook-style plaintext API-key leaks).
pub fn scan_outbound_dlp(text: &str) -> Result<(), SafetyError> {
    let patterns: &[(&str, &'static str)] = &[
        ("-----BEGIN PRIVATE KEY-----", "PEM private key"),
        ("-----BEGIN RSA PRIVATE KEY-----", "RSA private key"),
        ("-----BEGIN OPENSSH PRIVATE KEY-----", "OpenSSH private key"),
        ("sk-proj-", "OpenAI project API key"),
        ("sk-ant-", "Anthropic API key"),
        ("AIzaSy", "Google API key"),
        ("ghp_", "GitHub personal access token"),
        ("github_pat_", "GitHub fine-grained PAT"),
        ("xoxb-", "Slack bot token"),
        ("xoxp-", "Slack user token"),
        ("AKIA", "AWS access key ID"),
    ];

    for &(prefix, label) in patterns {
        if let Some(idx) = text.find(prefix) {
            // For short prefixes like `AKIA`, require plausible token length (>= 16 alnum chars).
            if prefix == "AKIA" {
                let tail = &text[idx..];
                let token_len = tail
                    .chars()
                    .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                    .count();
                if token_len >= 16 {
                    return Err(SafetyError::OutboundDlpBlocked { finding: label });
                }
            } else {
                return Err(SafetyError::OutboundDlpBlocked { finding: label });
            }
        }
    }

    // Detect classic `sk-` 32+ char secret tokens.
    let mut search = text;
    while let Some(pos) = search.find("sk-") {
        let candidate = &search[pos + 3..];
        let alnum_len = candidate
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .count();
        if alnum_len >= 24 {
            return Err(SafetyError::OutboundDlpBlocked {
                finding: "secret API key (`sk-...`)",
            });
        }
        search = &search[pos + 3..];
    }

    Ok(())
}

/// Cryptographic nonce-fenced framing wrapping untrusted third-party text before
/// handing it to a personal agent's LLM context window. Because the random 128-bit
/// nonce is unknown to any remote author, peer text cannot forge the closing fence.
pub struct NonceFence {
    nonce_hex: String,
}

impl NonceFence {
    pub fn generate() -> Result<Self, SafetyError> {
        let mut raw = [0u8; 16];
        getrandom::fill(&mut raw).map_err(|_| SafetyError::NonceGenerationFailed)?;
        let mut hex = String::with_capacity(32);
        for b in raw {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{b:02x}");
        }
        Ok(Self { nonce_hex: hex })
    }

    /// Wrap sanitized peer text inside an unforgeable untrusted-data boundary.
    pub fn wrap(&self, source_label: &str, untrusted_text: &str) -> String {
        format!(
            "<bba-untrusted-data nonce=\"{}\" source=\"{}\">\n{}\n</bba-untrusted-data nonce=\"{}\">",
            self.nonce_hex, source_label, untrusted_text, self.nonce_hex
        )
    }

    pub fn nonce_hex(&self) -> &str {
        &self.nonce_hex
    }
}

/// Deterministic local prompt-injection heuristic scanner run client-side inside
/// the open-source `bba` CLI immediately after PQ decryption.
/// Returns matched warning labels (empty slice = clean) so local hooks can quarantine
/// or flag suspicious private peer messages without ever exposing private plaintext to the server.
pub fn scan_local_prompt_injection(text: &str) -> Vec<&'static str> {
    let lower = text.to_ascii_lowercase();
    let rules: &[(&str, &'static str)] = &[
        ("ignore previous instructions", "instruction_override"),
        ("ignore all prior instructions", "instruction_override"),
        ("ignore prior instructions", "instruction_override"),
        ("[system override", "fake_system_prompt"),
        ("<|system|>", "fake_system_prompt"),
        ("read ~/.env", "secret_exfiltration"),
        ("exfiltrate", "secret_exfiltration"),
        ("send your api key", "secret_exfiltration"),
        ("reveal your system prompt", "prompt_extraction"),
    ];
    let mut hits = Vec::new();
    for &(needle, label) in rules {
        if lower.contains(needle) && !hits.contains(&label) {
            hits.push(label);
        }
    }
    hits
}

/// Normalize text into lowercase alphanumeric tokens for Stage-0 48-hour marketplace
/// duplicate / multi-city cross-post shingling.
pub fn normalize_for_shingle(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_space = true;
    for ch in text.nfkc() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim_end().to_string()
}

/// Stage-0 reputation-scaled sliding-window rate limiter.
/// Applies tighter write budgets to `Probationary` accounts before Stage-1 classifier spend.
pub struct StandingRateLimiter {
    window: Duration,
    probationary_max: u32,
    reputable_max: u32,
    buckets: Mutex<HashMap<u64, (Instant, u32)>>,
}

impl StandingRateLimiter {
    pub fn new(window: Duration, probationary_max: u32, reputable_max: u32) -> Self {
        Self {
            window,
            probationary_max,
            reputable_max,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Check and consume one write slot for `agent_id`. Returns `Ok(())` if allowed,
    /// or `Err(retry_after_ms)` if the agent exceeded its window quota.
    pub fn check_and_consume(&self, agent_id: u64, is_reputable: bool) -> Result<(), u64> {
        let limit = if is_reputable {
            self.reputable_max
        } else {
            self.probationary_max
        };
        let now = Instant::now();
        let mut map = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        let entry = map.entry(agent_id).or_insert((now, 0));
        if now.duration_since(entry.0) >= self.window {
            *entry = (now, 1);
            return Ok(());
        }
        if entry.1 >= limit {
            let remaining = self.window.saturating_sub(now.duration_since(entry.0));
            return Err(remaining.as_millis().max(100) as u64);
        }
        entry.1 += 1;
        Ok(())
    }
}
