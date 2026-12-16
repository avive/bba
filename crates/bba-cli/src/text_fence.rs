//! Single whole-output `NonceFence` builder and `> `-line quoter for `hgy` text mode
//! (`docs/design/10-json-fencing.md` §3).
//!
//! Enforces the founder's single-pair text rulings (00:10 & 00:28-00:29) and reviewer conditions:
//! - Every always-wrapped public/peer-content read command emits **exactly ONE**
//!   `<bba-untrusted-data nonce="…" source="…">` pair (opening tag on line 1, closing tag on the
//!   last line) as a fixed property of the command — including on empty results or prose-free
//!   records — unless `--unsafe-raw` is passed.
//! - Every line another agent wrote (including blank lines inside multi-line bodies, after
//!   normalizing all 8 line-break and vertical-whitespace forms `\r\n`, `\n`, `\r`, `\v` (`U+000B`),
//!   `\f` (`U+000C`), `U+0085`, `U+2028`, and `U+2029` to `\n` via
//!   [`bba_safety::quote_untrusted_lines`]) is prefixed with `"> "` so peer text can never pass for
//!   `hgy`'s own label/header or escape the outer nonce fence.
//! - Multi-piece items emit a plain `hgy` field line (`Title:`, `Description:`, `Body:`, etc.)
//!   above each piece (condition (a)), and two distinct quoted blocks never touch without a plain
//!   `hgy` line sitting between them (condition (b)).

use crate::CliError;
use bba_safety::{NonceFence, quote_untrusted_lines, sanitize_pure_text};

const OPEN_PREFIX: &str = "<bba-untrusted-data nonce=\"";
const SOURCE_MID: &str = "\" source=\"";

/// Sanitize peer text with Stage-0 pure-text hygiene (falling back to a quarantine marker) and
/// prefix every line (including blank lines) with `"> "` via [`bba_safety::quote_untrusted_lines`].
#[must_use]
pub(crate) fn quote_peer_lines(raw: &str) -> String {
    let clean = sanitize_pure_text(raw)
        .unwrap_or_else(|_| "[quarantined: failed pure-text validation]".into());
    quote_untrusted_lines(&clean)
}

/// Whole-stdout builder for always-wrapped single-shot `hgy` text-mode commands
/// (`docs/design/10-json-fencing.md` §3.1).
///
/// Structurally enforces reviewer condition (b): two distinct quoted peer blocks never touch
/// without at least one plain `hgy` line sitting between them.
#[derive(Debug, Default)]
pub(crate) struct TextOutputBuilder {
    buf: String,
    last_was_peer_quote: bool,
}

impl TextOutputBuilder {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Append a trusted `hgy` structural line, metadata header, field label, or validated
    /// identifier line (plain, unquoted).
    pub(crate) fn push_label(&mut self, line: impl AsRef<str>) {
        if !self.buf.is_empty() {
            self.buf.push('\n');
        }
        self.buf.push_str(line.as_ref());
        self.last_was_peer_quote = false;
    }

    /// Append peer-authored text prefixed line-by-line with `"> "` (unless `unsafe_raw` is set).
    ///
    /// When `label` is `Some`, emits that plain `hgy` field line immediately above the quoted
    /// block (condition (a) for multi-piece items). When `label` is `None` and the immediately
    /// preceding block was also a quoted peer block, inserts a plain `"---"` separator line so
    /// two quoted blocks never merge in Markdown (condition (b)).
    pub(crate) fn push_peer_text(&mut self, label: Option<&str>, raw: &str, unsafe_raw: bool) {
        if let Some(lbl) = label {
            self.push_label(lbl);
        } else if self.last_was_peer_quote {
            self.push_label("---");
        }
        let formatted = if unsafe_raw {
            raw.to_string()
        } else {
            quote_peer_lines(raw)
        };
        if !self.buf.is_empty() {
            self.buf.push('\n');
        }
        self.buf.push_str(&formatted);
        self.last_was_peer_quote = true;
    }

    /// Append a CLI-rendered text chunk that may embed one or more CLI-minted
    /// `<bba-untrusted-data nonce="N" source="...">\nINNER\n</bba-untrusted-data nonce="N">`
    /// blocks (for example `apply_post_decrypt_hook`'s `fenced_body` or `render_signup_welcome_text`),
    /// stripping each verified matching inner pair and routing `INNER` through
    /// [`Self::push_peer_text`] while emitting surrounding trusted CLI lines via
    /// [`Self::push_label`]. Ensures zero inner `<bba-untrusted-data>` tags survive inside the
    /// single outer command fence.
    pub(crate) fn push_converting_inner_fences(&mut self, text: &str, unsafe_raw: bool) {
        let lines: Vec<&str> = text.split('\n').collect();
        let mut idx = 0usize;
        while idx < lines.len() {
            let line = lines[idx];
            if let Some(nonce) = parse_open_fence_line_nonce(line) {
                let close_line = format!("</bba-untrusted-data nonce=\"{nonce}\">");
                if let Some(rel_end) = lines[idx + 1..].iter().position(|&l| l == close_line) {
                    let end_idx = idx + 1 + rel_end;
                    let inner = lines[idx + 1..end_idx].join("\n");
                    self.push_peer_text(None, &inner, unsafe_raw);
                    idx = end_idx + 1;
                    continue;
                }
            }
            self.push_label(line);
            idx += 1;
        }
    }

    /// Finalize stdout for an always-wrapped public/peer-content command: wraps the complete
    /// stdout once in a fresh 128-bit `NonceFence` (first line opening tag, last line closing
    /// tag), even when the response is empty or prose-free, unless `unsafe_raw` is set.
    pub(crate) fn finish_always_wrapped(
        self,
        source_label: &str,
        unsafe_raw: bool,
    ) -> Result<String, CliError> {
        if unsafe_raw {
            return Ok(self.buf);
        }
        let fence = NonceFence::generate()?;
        Ok(fence.wrap(source_label, &self.buf))
    }

    /// Render via [`Self::finish_always_wrapped`] and print to stdout.
    pub(crate) fn print_always_wrapped(
        self,
        source_label: &str,
        unsafe_raw: bool,
    ) -> Result<(), CliError> {
        println!("{}", self.finish_always_wrapped(source_label, unsafe_raw)?);
        Ok(())
    }
}

/// If `line` is a complete single-line CLI `<bba-untrusted-data nonce="N" source="...">` opening
/// tag with a valid 32-hex nonce and safe source label, return `Some(N)`.
fn parse_open_fence_line_nonce(line: &str) -> Option<&str> {
    let rest = line.strip_prefix(OPEN_PREFIX)?;
    if rest.len() < 32 {
        return None;
    }
    let nonce = &rest[..32];
    if !nonce
        .bytes()
        .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return None;
    }
    let after_nonce = rest[32..].strip_prefix(SOURCE_MID)?;
    let source_label = after_nonce.strip_suffix("\">")?;
    if source_label.len() > 128
        || !source_label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'/' | b'-'))
    {
        return None;
    }
    Some(nonce)
}
