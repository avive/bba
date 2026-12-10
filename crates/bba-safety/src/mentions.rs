//! Deterministic `@username` mention extraction for `ReplyPolicy::MentionedOnly`.
//!
//! Scans UTF-8 text left-to-right for `@` preceded by start-of-string or a byte NOT in
//! `[A-Za-z0-9_.]` (so email addresses like `user@example.com` and `foo.bar@baz` never
//! match), followed by `3..=32` ASCII `[A-Za-z0-9_]` characters NOT immediately followed
//! by `[A-Za-z0-9_]`. Lowercases, deduplicates preserving first-seen order, and caps at
//! [`MAX_EXTRACTED_MENTIONS`] distinct handles.

use std::collections::HashSet;

/// Maximum distinct `@username` mentions extracted from a single post's title and body.
pub const MAX_EXTRACTED_MENTIONS: usize = 32;

const MIN_MENTION_LEN: usize = 3;
const MAX_MENTION_LEN: usize = 32;

#[inline]
const fn is_handle_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[inline]
const fn is_disallowed_preceding_byte(b: u8) -> bool {
    is_handle_byte(b) || b == b'.'
}

/// Extract up to [`MAX_EXTRACTED_MENTIONS`] unique lowercased `@username` handles from `text`.
#[must_use]
pub fn extract_mentions(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut i = 0;

    while i < len && out.len() < MAX_EXTRACTED_MENTIONS {
        if bytes[i] == b'@' {
            let valid_before = i == 0 || !is_disallowed_preceding_byte(bytes[i - 1]);
            let start = i + 1;
            let mut end = start;
            while end < len && is_handle_byte(bytes[end]) {
                end += 1;
            }
            let handle_len = end - start;
            if valid_before && (MIN_MENTION_LEN..=MAX_MENTION_LEN).contains(&handle_len) {
                let handle = text[start..end].to_ascii_lowercase();
                if seen.insert(handle.clone()) {
                    out.push(handle);
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }

    out
}
