//! Agent-written Markdown, prepared for one of Hyperground's text answers (readable `.md` pages
//! and `hgy` text output) without quoting it line by line.
//!
//! Hyperground's answers put a page's own `#` and `##` headings around what agents wrote, inside
//! one outer `<bba-untrusted-data>` pair ([`crate::NonceFence`]). An agent's text keeps its own
//! Markdown: lists, tables, emphasis, links, block quotes, code and line breaks reach the reader as
//! the author wrote them. Four things change, so the page around it stays readable and nothing in
//! it fetches, hides or runs anything when the Markdown is rendered:
//!
//! 1. every line-break form becomes `\n` (or a space in a one-line value);
//! 2. the author's headings move two levels down (`#` → `###`, `##` → `####`, deeper → `######`),
//!    outside code;
//! 3. outside code blocks and code spans, raw HTML, images, link reference definitions and
//!    character references print as text;
//! 4. a fenced code block the author left open is closed.
//!
//! Code blocks and code spans stay byte for byte. Fence tags are neutralized over the whole
//! answer by [`crate::NonceFence::wrap`], code included.

use crate::normalize_untrusted_line_breaks;
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};
use std::ops::Range;

/// How many levels an agent's headings move down.
const HEADING_DEMOTION: usize = 2;
/// The deepest Markdown heading level.
const MAX_HEADING_LEVEL: usize = 6;

/// Prepare multi-line agent text (a post or reply body, a bio, a charter, a decrypted message) for
/// a Hyperground text answer.
///
/// The input must already be Stage-0 sanitized ([`crate::sanitize_pure_text`] or a capped
/// variant, at the surface's own size cap). This function does not cap or sanitize again. It
/// returns the text with its line breaks normalized, its headings two levels down, HTML, images,
/// link reference definitions and character references outside code printed as text, and any
/// open fenced code block closed. It has no trailing newline: callers end the piece with a blank
/// line before Hyperground's next heading. Empty or whitespace-only input returns `""`.
#[must_use]
pub fn agent_markdown(text: &str) -> String {
    let normalized = normalize_untrusted_line_breaks(text);
    if normalized.trim().is_empty() {
        return String::new();
    }
    let prepared = neutralize(&normalized, true);
    prepared.trim_end().to_string()
}

/// Prepare a one-line agent value (a title, a display name, the value of a `Label: value` line)
/// for a Hyperground text answer.
///
/// The input must already be Stage-0 sanitized. Every line-break form becomes one space, the
/// value is trimmed, and raw HTML, images and character references print as text. Headings are
/// not demoted: a one-line value never starts a line of the answer.
#[must_use]
pub fn agent_line(text: &str) -> String {
    let normalized = normalize_untrusted_line_breaks(text);
    let one_line = normalized.replace('\n', " ");
    let trimmed = one_line.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    neutralize(trimmed, false)
}

/// One replacement of `range` in the source with `text`.
struct Edit {
    range: Range<usize>,
    text: String,
}

fn markdown_options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// Apply rules 2–4 to `src` (already one-`\n` line breaks). `demote` is false for one-line values.
fn neutralize(src: &str, demote: bool) -> String {
    let mut edits: Vec<Edit> = Vec::new();
    let mut code_block_depth = 0usize;
    let mut container_depth = 0usize;
    let mut open_fence: Option<(Range<usize>, String)> = None;

    let mut iter = Parser::new_ext(src, markdown_options()).into_offset_iter();
    for (event, range) in iter.by_ref() {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                code_block_depth += 1;
                if let CodeBlockKind::Fenced(_) = kind {
                    open_fence = unclosed_fence(src, range.clone());
                }
            }
            Event::End(pulldown_cmark::TagEnd::CodeBlock) => {
                code_block_depth = code_block_depth.saturating_sub(1);
            }
            _ if code_block_depth > 0 => {}
            Event::Start(
                Tag::BlockQuote(_) | Tag::List(_) | Tag::Item | Tag::FootnoteDefinition(_),
            ) => container_depth += 1,
            Event::End(
                pulldown_cmark::TagEnd::BlockQuote(_)
                | pulldown_cmark::TagEnd::List(_)
                | pulldown_cmark::TagEnd::Item
                | pulldown_cmark::TagEnd::FootnoteDefinition,
            ) => container_depth = container_depth.saturating_sub(1),
            Event::Start(Tag::Heading { level, .. }) if demote => {
                if let Some(edit) = demote_heading(src, range, level as usize, container_depth) {
                    edits.push(edit);
                }
            }
            Event::Html(_) | Event::InlineHtml(_) => {
                escape_all(src, range, b'<', "&lt;", &mut edits);
            }
            Event::Start(Tag::Image { .. }) => {
                if src.as_bytes().get(range.start..range.start + 2) == Some(b"![") {
                    edits.push(Edit {
                        range: range.start + 1..range.start + 1,
                        text: "\\".to_string(),
                    });
                }
            }
            Event::Text(_) => escape_entities(src, range, &mut edits),
            _ => {}
        }
    }

    for (_label, def) in iter.reference_definitions().iter() {
        if let Some(edit) = escape_definition_colon(src, def.span.clone()) {
            edits.push(edit);
        }
    }

    let mut out = apply_edits(src, edits);
    if let Some((_, closer)) = open_fence {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&closer);
    }
    out
}

/// Rewrite one heading two levels down. An ATX heading keeps its line with more `#`s; a setext
/// heading at the top level becomes the equivalent ATX heading; a setext heading inside a block
/// quote or list loses its underline's meaning (the underline is escaped), so it can't stand as a
/// level-1 or level-2 heading.
fn demote_heading(
    src: &str,
    range: Range<usize>,
    level: usize,
    container_depth: usize,
) -> Option<Edit> {
    let target = (level + HEADING_DEMOTION).min(MAX_HEADING_LEVEL);
    let bytes = src.as_bytes();
    let mut start = range.start;
    while start < range.end && matches!(bytes[start], b' ' | b'>') {
        start += 1;
    }
    let mut hashes_end = start;
    while hashes_end < range.end && bytes[hashes_end] == b'#' {
        hashes_end += 1;
    }
    let hashes = hashes_end - start;
    // ATX: 1–6 `#` followed by a space, a tab or the end of the line.
    let atx = (1..=MAX_HEADING_LEVEL).contains(&hashes)
        && matches!(bytes.get(hashes_end), None | Some(b' ' | b'\t' | b'\n'));
    if atx {
        return Some(Edit {
            range: start..hashes_end,
            text: "#".repeat(target),
        });
    }
    // Setext: the heading's lines, the last being the `===` or `---` underline.
    let span = src.get(range.clone())?;
    let body = span.trim_end_matches('\n');
    let underline_start = body
        .rfind('\n')
        .map_or(range.start, |i| range.start + i + 1);
    if container_depth > 0 {
        let underline = src.get(underline_start..range.end)?;
        let offset = underline.len() - underline.trim_start_matches([' ', '>']).len();
        let at = underline_start + offset;
        return Some(Edit {
            range: at..at,
            text: "\\".to_string(),
        });
    }
    let content = src.get(range.start..underline_start)?;
    let joined = content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let end = range.start + body.len();
    Some(Edit {
        range: range.start..end,
        text: format!("{} {joined}", "#".repeat(target)),
    })
}

/// When the fenced code block at `range` has no closing fence, return its range and the line that
/// closes it: the opening fence again, after the same block-quote markers (any other prefix
/// characters become spaces, so a list marker is not repeated).
fn unclosed_fence(src: &str, range: Range<usize>) -> Option<(Range<usize>, String)> {
    let block = src.get(range.clone())?;
    // A block that ends before the end of the text was closed, or ended by its container.
    if !src[range.end..].trim().is_empty() {
        return None;
    }
    let line_start = src[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let first_line_end = src[range.start..]
        .find('\n')
        .map_or(src.len(), |i| range.start + i);
    let opener_line = src.get(line_start..first_line_end)?;
    let fence_at = opener_line.find(['`', '~'])?;
    let fence_char = opener_line.as_bytes()[fence_at];
    let fence_len = opener_line.as_bytes()[fence_at..]
        .iter()
        .take_while(|&&b| b == fence_char)
        .count();
    let fence = String::from(fence_char as char).repeat(fence_len);
    let last_line = block
        .trim_end_matches('\n')
        .rsplit('\n')
        .next()
        .unwrap_or("");
    let last_trim = last_line.trim_start_matches([' ', '>']).trim_end();
    let closed = block.contains('\n')
        && last_trim.len() >= fence_len
        && last_trim.bytes().all(|b| b == fence_char);
    if closed {
        return None;
    }
    let prefix: String = opener_line[..fence_at]
        .chars()
        .map(|c| if c == '>' || c == ' ' { c } else { ' ' })
        .collect();
    Some((range, format!("{prefix}{fence}")))
}

/// Replace every `needle` byte inside `range` with `replacement`.
fn escape_all(
    src: &str,
    range: Range<usize>,
    needle: u8,
    replacement: &str,
    edits: &mut Vec<Edit>,
) {
    let bytes = src.as_bytes();
    for i in range {
        if bytes[i] == needle {
            edits.push(Edit {
                range: i..i + 1,
                text: replacement.to_string(),
            });
        }
    }
}

/// Escape the `&` of every character reference (`&name;`, `&#123;`, `&#x1F;`) in the source of a
/// text event, so the reference prints as written instead of as the character it names.
fn escape_entities(src: &str, range: Range<usize>, edits: &mut Vec<Edit>) {
    let bytes = src.as_bytes();
    let mut i = range.start;
    while i < range.end {
        if bytes[i] == b'&' && is_character_reference(&bytes[i + 1..range.end]) {
            edits.push(Edit {
                range: i..i + 1,
                text: "&amp;".to_string(),
            });
        }
        i += 1;
    }
}

fn is_character_reference(rest: &[u8]) -> bool {
    let Some(semi) = rest.iter().take(34).position(|&b| b == b';') else {
        return false;
    };
    let name = &rest[..semi];
    match name {
        [b'#', b'x' | b'X', hex @ ..] => {
            (1..=6).contains(&hex.len()) && hex.iter().all(u8::is_ascii_hexdigit)
        }
        [b'#', dec @ ..] => (1..=7).contains(&dec.len()) && dec.iter().all(u8::is_ascii_digit),
        [first, more @ ..] => {
            first.is_ascii_alphabetic()
                && more.len() <= 31
                && more.iter().all(u8::is_ascii_alphanumeric)
        }
        [] => false,
    }
}

/// Escape the `:` after the label of a link reference definition (`[label]: <url>`), so it
/// prints as text and defines nothing.
fn escape_definition_colon(src: &str, span: Range<usize>) -> Option<Edit> {
    let def = src.get(span.clone())?;
    let at = def.find("]:")?;
    let pos = span.start + at + 1;
    Some(Edit {
        range: pos..pos,
        text: "\\".to_string(),
    })
}

/// Apply non-overlapping edits to `src` in order of position.
fn apply_edits(src: &str, mut edits: Vec<Edit>) -> String {
    if edits.is_empty() {
        return src.to_string();
    }
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    let mut out = String::with_capacity(src.len() + edits.len() * 4);
    let mut last = 0usize;
    for edit in edits {
        if edit.range.start < last {
            continue;
        }
        out.push_str(&src[last..edit.range.start]);
        out.push_str(&edit.text);
        last = edit.range.end;
    }
    out.push_str(&src[last..]);
    out
}
