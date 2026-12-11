//! Linear-time HTML5, CSS, JavaScript, and CommonMark `data:` URI detection for Stage-0
//! pure-text sanitization.
//!
//! Enforces strict O(N) scanning across:
//! - CommonMark parsed link destinations (`[label](data:...)`).
//! - Persistent HTML5 tokenization across the full rendered Markdown HTML stream (skipping
//!   escaped code spans and fenced/indented code blocks so literal code examples never open
//!   HTML quotes or tags) PLUS independent per-HTML-block fallback when an earlier block leaves
//!   the stream inside an unclosed tag, comment, or raw-text state.
//! - HTML5 start tags, end tags with attributes (`</p x="...">`), bogus comments (`</123>`),
//!   abrupt comments (`<!-->`, `<!--->`, `--!>`), raw-text / RCDATA elements (`<style>`,
//!   `<script>`, `<textarea>`, `<title>`, `<noframes>`, `<noembed>`, `<xmp>`), dual-mode
//!   `<noscript>` (both scripting-enabled raw-text termination and scripting-disabled inner HTML),
//!   and foreign `<math>`/`<svg>` contexts (where `<style>`/`<title>` can contain live child tags
//!   or re-enter HTML raw text at integration points).
//! - CSS Syntax Level 3 escape decoding (`\64 ata:...`) and quote-aware comment stripping in
//!   `style=` attributes and `<style>` blocks, JS comment stripping and escape decoding in
//!   `<script>` blocks, and `<meta content="...">` refresh-URL scoping so benign prose such as
//!   `<meta content="Response data: 42">` and `<script>// Response data: none</script>` never
//!   false-positive.

use crate::{is_deceptive_control, MAX_TEXT_BYTES};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// Maximum recursion depth for nested `<noscript>`, `srcdoc`, JS-string HTML, or foreign-content
/// raw-text tag inner scans (keeps worst-case runtime strictly O(N)).
const MAX_HTML_SCAN_DEPTH: usize = 4;

/// Detect RFC 2397 `data:` URIs inside parsed CommonMark link destinations AND inside the
/// rendered HTML stream (`Event::Html`, `Event::InlineHtml`, and non-code `Event::Text` with
/// `<` escaped to `&lt;` so prose cannot forge tags while inline `<style>`/`<script>` bodies and
/// cross-block tag/quote/foreign-content state stay continuous across the document).
pub(crate) fn contains_markdown_or_html_data_uri(s: &str) -> bool {
    let mut rendered_html = String::with_capacity(s.len());
    let mut raw_fragments: Vec<String> = Vec::new();
    let mut html_block_buf: Option<String> = None;
    let mut code_block_depth: usize = 0;
    let mut saw_html = false;

    for ev in Parser::new_ext(s, Options::empty()) {
        match ev {
            Event::Start(Tag::Link { dest_url, .. }) => {
                let lowered = dest_url.to_ascii_lowercase();
                let decoded = if lowered.contains('&') {
                    decode_html_entities_ascii_lower(&lowered).1
                } else {
                    lowered
                };
                let trimmed: String = decoded
                    .chars()
                    .filter(|c| !c.is_ascii_whitespace() && *c > ' ' && !is_deceptive_control(*c))
                    .collect();
                // Any `data:` scheme inside a parsed link destination is disallowed outright
                // (including slashless MIME forms such as `data:application;base64,...` and
                // padded forms such as `data: text/html ;base64,...`).
                if trimmed.starts_with("data:") {
                    return true;
                }
            }
            Event::Start(Tag::CodeBlock(_)) => {
                code_block_depth = code_block_depth.saturating_add(1);
                rendered_html.push(' ');
            }
            Event::End(TagEnd::CodeBlock) => {
                code_block_depth = code_block_depth.saturating_sub(1);
                rendered_html.push(' ');
            }
            Event::Code(_) => {
                // CommonMark HTML-escapes inline code spans (`<` -> `&lt;`, `"` -> `&quot;`), so
                // code spans never open live HTML tags or quote states in rendered output.
                rendered_html.push(' ');
            }
            Event::Start(Tag::HtmlBlock) => {
                html_block_buf = Some(String::new());
            }
            Event::Html(html) => {
                saw_html = true;
                rendered_html.push_str(&html);
                if let Some(buf) = html_block_buf.as_mut() {
                    buf.push_str(&html);
                } else {
                    raw_fragments.push(html.into_string());
                }
            }
            Event::End(TagEnd::HtmlBlock) => {
                if let Some(buf) = html_block_buf.take() {
                    raw_fragments.push(buf);
                }
            }
            Event::InlineHtml(html) => {
                saw_html = true;
                rendered_html.push_str(&html);
                raw_fragments.push(html.into_string());
            }
            Event::Text(text) if code_block_depth == 0 => {
                // Escape `<` to `&lt;` so ordinary prose (e.g. Rust generics `fn map<K, V>`)
                // cannot forge HTML tags, while keeping body text intact for inline `<style>` /
                // `<script>` elements and cross-block closing quotes (`">`).
                if text.contains('<') {
                    for ch in text.chars() {
                        if ch == '<' {
                            rendered_html.push_str("&lt;");
                        } else {
                            rendered_html.push(ch);
                        }
                    }
                } else {
                    rendered_html.push_str(&text);
                }
            }
            Event::SoftBreak | Event::HardBreak if code_block_depth == 0 => {
                rendered_html.push('\n');
            }
            _ => {}
        }
    }
    if let Some(buf) = html_block_buf.take() {
        raw_fragments.push(buf);
    }

    if !saw_html {
        return false;
    }

    // 1. Scan the continuous rendered HTML stream with persistent tokenizer state (catching
    //    cross-block `<math>`/`<svg>` foreign content, cross-block open quotes, and inline
    //    `<style>`/`<script>` text).
    if scan_html_for_data_uri(&rendered_html.to_ascii_lowercase(), 0) {
        return true;
    }

    // 2. Also scan each standalone HTML block/fragment cleanly in case an earlier block left an
    //    unclosed quote, comment, or raw-text element that a block-isolating renderer closes at
    //    the Markdown block boundary.
    if raw_fragments.len() > 1 {
        for frag in &raw_fragments {
            if scan_html_for_data_uri(&frag.to_ascii_lowercase(), 0) {
                return true;
            }
        }
    }

    false
}

/// Decode HTML5 numeric character references (`&#<digits>;?`, `&#[xX]<hex>;?`, including
/// zero-padded and semicolon-less forms) and URI/whitespace-relevant named entities (`&colon;`,
/// `&comma;`, `&semi;`, `&sol;`, `&tab;`, `&newline;`) in a single O(N) pass over ASCII-lowercased
/// text.
///
/// Returns `(decoded, decoded_without_entity_ws)` where the second string omits `\t`/`\r`/`\n`
/// produced specifically by HTML entities (`&#9;`, `&#10;`, `&#13;`, `&tab;`, `&newline;`), while
/// preserving raw newlines in ordinary prose. Deceptive control code points decoded from entities
/// (such as `&#8203;` U+200B) are stripped and fullwidth ASCII entities (`&#xFF1A;`) are folded.
pub(crate) fn decode_html_entities_ascii_lower(lower: &str) -> (String, String) {
    let bytes = lower.as_bytes();
    let mut decoded = String::with_capacity(lower.len());
    let mut decoded_no_entity_ws = String::with_capacity(lower.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] != b'&' {
            let ch = lower[i..].chars().next().unwrap_or('\0');
            decoded.push(ch);
            decoded_no_entity_ws.push(ch);
            i += ch.len_utf8();
            continue;
        }

        if let Some((entity_ch, next_i)) = parse_html_entity_at(bytes, i) {
            // Fold fullwidth ASCII forms (`U+FF01..=U+FF5E`, e.g. `&#xFF1A;` fullwidth colon)
            // just as Stage-0 NFKC folds raw fullwidth characters.
            let folded = fold_fullwidth_ascii_lower(entity_ch);
            // Normalize entity-decoded form feed (`&#12;`) to ASCII space matching Stage-0 raw
            // normalization, and drop deceptive controls.
            let normalized = if folded == '\u{000C}' { ' ' } else { folded };
            if normalized != '\0' && !is_deceptive_control(normalized) {
                decoded.push(normalized);
                if !matches!(normalized, '\t' | '\r' | '\n') {
                    decoded_no_entity_ws.push(normalized);
                }
            }
            i = next_i;
            continue;
        }

        decoded.push('&');
        decoded_no_entity_ws.push('&');
        i += 1;
    }

    (decoded, decoded_no_entity_ws)
}

fn fold_fullwidth_ascii_lower(ch: char) -> char {
    match ch as u32 {
        0xFF01..=0xFF5E => char::from_u32((ch as u32) - 0xFEE0)
            .unwrap_or(ch)
            .to_ascii_lowercase(),
        _ => ch.to_ascii_lowercase(),
    }
}

/// Attempt to parse an HTML5 numeric character reference or URI-relevant named entity beginning at
/// `bytes[start] == b'&'` on ASCII-lowercased UTF-8 bytes. Returns `(decoded_char, next_byte_idx)`.
fn parse_html_entity_at(bytes: &[u8], start: usize) -> Option<(char, usize)> {
    debug_assert_eq!(bytes[start], b'&');
    let rest = &bytes[start + 1..];

    if rest.first() == Some(&b'#') {
        let mut idx = start + 2;
        let (radix, is_hex) = if matches!(bytes.get(idx), Some(b'x' | b'X')) {
            idx += 1;
            (16u32, true)
        } else {
            (10u32, false)
        };
        let digits_start = idx;
        let mut codepoint: u32 = 0;
        while idx < bytes.len() {
            let digit = match bytes[idx] {
                b'0'..=b'9' => Some((bytes[idx] - b'0') as u32),
                b'a'..=b'f' if is_hex => Some((bytes[idx] - b'a' + 10) as u32),
                b'A'..=b'F' if is_hex => Some((bytes[idx] - b'A' + 10) as u32),
                _ => None,
            };
            let Some(d) = digit else {
                break;
            };
            // Cap at 0x110000 (first invalid Unicode scalar) so arbitrarily long zero-padded or
            // huge numeric references never overflow while still consuming all digits cleanly.
            if codepoint < 0x11_0000 {
                codepoint = codepoint.saturating_mul(radix).saturating_add(d);
                if codepoint > 0x11_0000 {
                    codepoint = 0x11_0000;
                }
            }
            idx += 1;
        }
        if idx == digits_start {
            return None;
        }
        // HTML5 §13.2.5.72-80 accepts numeric references both with and without a trailing `;`.
        if bytes.get(idx) == Some(&b';') {
            idx += 1;
        }
        let ch = char::from_u32(codepoint).unwrap_or('\u{FFFD}');
        return Some((ch, idx));
    }

    const NAMED_ENTITIES: &[(&[u8], char)] = &[
        (b"colon;", ':'),
        (b"comma;", ','),
        (b"semi;", ';'),
        (b"sol;", '/'),
        (b"tab;", '\t'),
        (b"newline;", '\n'),
        (b"quot;", '"'),
        (b"apos;", '\''),
        (b"lt;", '<'),
        (b"gt;", '>'),
        (b"bsol;", '\\'),
    ];
    for &(name, ch) in NAMED_ENTITIES {
        if rest.starts_with(name) {
            return Some((ch, start + 1 + name.len()));
        }
    }
    None
}

/// Detect HTML-entity obfuscated `data:` URIs (zero-padded numeric entities, semicolon-less
/// numeric references, entity-encoded scheme letters, entity-encoded `,`/`;`/`/` delimiters,
/// and entity-encoded `\t`/`\r`/`\n` whitespace) across the full document in O(N) time.
pub(crate) fn contains_entity_encoded_data_uri(lower: &str) -> bool {
    if !lower.contains('&') {
        return false;
    }
    let (decoded, decoded_no_entity_ws) = decode_html_entities_ascii_lower(lower);
    contains_data_uri(&decoded) || contains_data_uri(&decoded_no_entity_ws)
}

/// Detect `data:` schemes obfuscated by inserting raw ASCII `\t`/`\r`/`\n` inside the word `data:`
/// itself (`da\tta:text/html,...`, `d\nata:,payload`, `data\t:text/html,...`) anywhere in the
/// document. Mid-word splits (`da\tta:`) are rejected unconditionally; whitespace solely between
/// `data` and `:` (`data\n:` / `data\t:`) requires a data-URI tail after `:` so definition lists
/// (`Raw data\n: values`), tab-aligned tables (`Data\t: 42`), and emoji shortcodes (`data\n:rocket:`)
/// never false-positive.
pub(crate) fn contains_split_data_scheme(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    const TARGET: &[u8; 5] = b"data:";
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'd' {
            let preceded_by_ident = i > 0
                && (bytes[i - 1].is_ascii_alphanumeric()
                    || bytes[i - 1] == b'_'
                    || bytes[i - 1] == b'-');
            if !preceded_by_ident {
                let mut pos = i + 1;
                let mut t = 1usize;
                let mut saw_ws_inside_word = false;
                let mut saw_ws_before_colon = false;
                while pos < bytes.len() && t < TARGET.len() {
                    if matches!(bytes[pos], b'\t' | b'\r' | b'\n') {
                        if t < 4 {
                            saw_ws_inside_word = true;
                        } else {
                            saw_ws_before_colon = true;
                        }
                        pos += 1;
                        continue;
                    }
                    if bytes[pos] == TARGET[t] {
                        t += 1;
                        pos += 1;
                    } else {
                        break;
                    }
                }
                if t == TARGET.len()
                    && (saw_ws_inside_word
                        || (saw_ws_before_colon && is_data_uri_tail(&lower[pos..])))
                {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

/// Return whether an ASCII-lowercased HTML/SVG attribute name (including namespaced forms such as
/// `xlink:href`) can carry a navigable, loadable, or legacy background URL (excluding `content`,
/// `style`, and `srcdoc` which have dedicated context-specific handlers).
fn is_direct_url_attr_name(local: &[u8]) -> bool {
    matches!(
        local,
        b"href"
            | b"src"
            | b"srcset"
            | b"imagesrcset"
            | b"action"
            | b"formaction"
            | b"data"
            | b"poster"
            | b"cite"
            | b"background"
            | b"longdesc"
            | b"ping"
            | b"codebase"
            | b"manifest"
            | b"usemap"
            | b"archive"
            | b"profile"
            | b"dynsrc"
            | b"lowsrc"
            | b"icon"
    )
}

/// Map raw-text / RCDATA / `<noscript>` HTML element names to a compact bit index (`0..8`) so we
/// can memoize missing close tags in O(1) and guarantee strict O(N) runtime on pathological inputs.
fn raw_text_tag_bit(tag: &[u8]) -> Option<u8> {
    match tag {
        b"style" => Some(0),
        b"script" => Some(1),
        b"textarea" => Some(2),
        b"title" => Some(3),
        b"noframes" => Some(4),
        b"noembed" => Some(5),
        b"noscript" => Some(6),
        b"xmp" => Some(7),
        _ => None,
    }
}

/// Advance through HTML5 tag attributes (`§13.2.5.32-40`) from `start` until the unquoted closing
/// `>` (returning `(after_tag, closed_tag, is_self_closing, hit_data_uri)`).
///
/// When `inspect_attrs` is `false` (for HTML5 end tags `</tag ...>`), attributes are tokenized
/// purely to maintain exact quote/bracket synchronization without triggering URL checks on
/// ignored close-tag attributes.
fn consume_html_tag_attributes(
    lower: &str,
    start: usize,
    inspect_attrs: bool,
    depth: usize,
) -> (usize, bool, bool, bool) {
    let bytes = lower.as_bytes();
    let mut i = start;
    let mut closed_tag = false;
    let mut saw_trailing_slash = false;

    while i < bytes.len() {
        saw_trailing_slash = false;
        while i < bytes.len()
            && matches!(
                bytes[i],
                b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/'
            )
        {
            saw_trailing_slash = bytes[i] == b'/';
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b'>' {
            i += 1;
            closed_tag = true;
            break;
        }
        // HTML5 §13.2.5.32 (Before attribute name state): the FIRST character of an attribute
        // name — including a leading `=`, `"`, `'`, or `<` — is consumed as part of the name
        // rather than acting as the attribute name/value separator.
        let name_start = i;
        i += 1;
        while i < bytes.len()
            && !matches!(
                bytes[i],
                b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/' | b'>' | b'='
            )
        {
            i += 1;
        }
        let attr_name = &bytes[name_start..i];
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | b'\x0C') {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'>' {
            if i < bytes.len() {
                i += 1;
                closed_tag = true;
            }
            break;
        }
        if bytes[i] != b'=' {
            continue;
        }
        i += 1; // consume `=`
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | b'\x0C') {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'>' {
            if i < bytes.len() {
                i += 1;
                closed_tag = true;
            }
            break;
        }

        let val_slice = match bytes[i] {
            q @ (b'"' | b'\'') => {
                i += 1;
                let vstart = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                let slice = &lower[vstart..i];
                if i < bytes.len() {
                    i += 1;
                }
                slice
            }
            _ => {
                let vstart = i;
                while i < bytes.len()
                    && !matches!(
                        bytes[i],
                        b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'>'
                    )
                {
                    i += 1;
                }
                &lower[vstart..i]
            }
        };

        if inspect_attrs && html_attr_value_contains_data_uri(attr_name, val_slice, depth) {
            return (i, closed_tag, false, true);
        }
    }

    (i, closed_tag, closed_tag && saw_trailing_slash, false)
}

/// Find the byte offsets `(body_end, after_close)` of the matching HTML5 closing tag `</tag`
/// (followed by ASCII whitespace, `/`, or `>`) starting at `from` inside ASCII-lowercased
/// `lower`, advancing past any HTML5 close-tag attributes (`</style x=">">`) using full HTML5
/// quote-aware attribute tokenization so quoted `>` inside close-tag attributes never terminates
/// early.
fn find_raw_text_close_tag(lower: &str, from: usize, tag: &[u8]) -> Option<(usize, usize)> {
    let bytes = lower.as_bytes();
    let mut pos = from;
    while let Some(rel) = lower[pos..].find("</") {
        let open = pos + rel;
        let name_start = open + 2;
        let name_end = name_start + tag.len();
        if name_end <= bytes.len() && &bytes[name_start..name_end] == tag {
            if name_end == bytes.len() {
                return Some((open, bytes.len()));
            }
            match bytes[name_end] {
                b'>' => return Some((open, name_end + 1)),
                b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/' => {
                    let (after, _, _, _) = consume_html_tag_attributes(lower, name_end, false, 0);
                    return Some((open, after));
                }
                _ => {}
            }
        }
        pos = open + 2;
    }
    None
}

/// Find the end byte offset (exclusive) of an HTML5 comment beginning at `bytes[start..]` which
/// starts with `<!--`, honoring HTML5 abrupt closing (`<!-->`, `<!--->`) and `--!>` end states.
fn find_html5_comment_end(lower: &str, start: usize) -> usize {
    let bytes = lower.as_bytes();
    let body = start + 4;
    if body >= bytes.len() {
        return bytes.len();
    }
    if bytes[body] == b'>' {
        return body + 1; // `<!-->`
    }
    if bytes[body..].starts_with(b"->") {
        return body + 2; // `<!--->`
    }
    let mut pos = body;
    while pos + 2 < bytes.len() {
        if bytes[pos] == b'-' && bytes[pos + 1] == b'-' {
            if bytes[pos + 2] == b'>' {
                return pos + 3; // `-->`
            }
            if bytes.get(pos + 2) == Some(&b'!') && bytes.get(pos + 3) == Some(&b'>') {
                return pos + 4; // `--!>`
            }
        }
        pos += 1;
    }
    bytes.len()
}

/// Scan ASCII-lowercased HTML for RFC 2397 `data:` URIs hidden inside tag attributes, `<style>`
/// CSS rules, `<script>` string literals, `<noscript>` bodies, and foreign `<math>`/`<svg>`
/// elements using HTML5 tokenization rules in strict O(N) time.
fn scan_html_for_data_uri(lower: &str, depth: usize) -> bool {
    if !lower.contains('<') || lower.len() > MAX_TEXT_BYTES.saturating_mul(2) {
        return false;
    }
    let bytes = lower.as_bytes();
    let mut i = 0usize;
    let mut foreign_depth = 0usize;
    let mut missing_close_mask: u8 = 0;

    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        // Skip HTML5 comments (`<!-- ... -->`, `<!-->`, `<!--->`, `--!>`) cleanly.
        if bytes[i..].starts_with(b"<!--") {
            i = find_html5_comment_end(lower, i);
            continue;
        }
        // Skip bogus comments / processing instructions / declarations (`<?...>`, `<!...>`).
        if matches!(bytes.get(i + 1), Some(b'?' | b'!')) {
            if let Some(end) = lower[i + 2..].find('>') {
                i = i + 2 + end + 1;
                continue;
            }
            break;
        }
        // HTML5 end tags (`</tag ...>`) and bogus comments (`</123>`, `</>`).
        if bytes.get(i + 1) == Some(&b'/') {
            let mut j = i + 2;
            if j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                let tag_start = j;
                while j < bytes.len()
                    && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'-' | b':' | b'_'))
                {
                    j += 1;
                }
                let end_tag = &bytes[tag_start..j];
                if matches!(end_tag, b"math" | b"svg") {
                    foreign_depth = foreign_depth.saturating_sub(1);
                }
                if j < bytes.len() && bytes[j] == b'>' {
                    i = j + 1;
                } else if j < bytes.len()
                    && matches!(
                        bytes[j],
                        b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/'
                    )
                {
                    let (after, _, _, _) = consume_html_tag_attributes(lower, j, false, depth);
                    i = after;
                } else if let Some(rel) = lower[j..].find('>') {
                    i = j + rel + 1;
                } else {
                    break;
                }
                continue;
            }
            // HTML5 §13.2.5.41 (Bogus comment state for `</` not followed by ASCII letter).
            if let Some(rel) = lower[j..].find('>') {
                i = j + rel + 1;
                continue;
            }
            break;
        }

        i += 1;
        // HTML start tag must begin with an ASCII letter immediately after `<`.
        if i >= bytes.len() || !bytes[i].is_ascii_alphabetic() {
            continue;
        }
        let tag_start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'-' | b':' | b'_'))
        {
            i += 1;
        }
        let tag_name = &bytes[tag_start..i];
        let mut closed_tag = false;
        let mut self_closing = false;
        if i < bytes.len() && bytes[i] == b'>' {
            i += 1;
            closed_tag = true;
        } else if i < bytes.len()
            && matches!(
                bytes[i],
                b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/'
            )
        {
            let (after, closed, is_sc, hit) =
                consume_html_tag_attributes(lower, i, true, depth);
            if hit {
                return true;
            }
            i = after;
            closed_tag = closed;
            self_closing = is_sc;
        }

        if !closed_tag {
            continue;
        }

        // Track foreign content (`<math>` / `<svg>`), where `<style>`/`<title>`/etc. are NOT HTML
        // raw-text elements (HTML5 §13.2.6.5) so child tags like `<a href="data:...">` execute.
        if matches!(tag_name, b"math" | b"svg") {
            if !self_closing {
                foreign_depth = foreign_depth.saturating_add(1);
            }
            continue;
        }

        // Raw-text / RCDATA elements (`<style>`, `<script>`, `<textarea>`, `<title>`, `<noframes>`,
        // `<noembed>`, `<xmp>`) plus dual-mode `<noscript>`.
        if let Some(bit) = raw_text_tag_bit(tag_name) {
            let body_start = i;
            let close_bounds = if (missing_close_mask & (1u8 << bit)) != 0 {
                None
            } else {
                let found = find_raw_text_close_tag(lower, body_start, tag_name);
                if found.is_none() {
                    missing_close_mask |= 1u8 << bit;
                }
                found
            };

            let dual_html_inner = tag_name == b"noscript" || foreign_depth > 0;
            let (body_end, after_close) = match close_bounds {
                Some(bounds) => bounds,
                None => (bytes.len(), bytes.len()),
            };

            let raw_body = &lower[body_start..body_end];
            if tag_name == b"style" {
                if style_body_contains_data_uri(raw_body, foreign_depth > 0) {
                    return true;
                }
            } else if tag_name == b"script" && script_body_contains_data_uri(raw_body, depth) {
                return true;
            }

            if dual_html_inner {
                if close_bounds.is_some() && depth < MAX_HTML_SCAN_DEPTH {
                    // Scan the bounded inner span as live HTML (catching scripting-disabled
                    // `<noscript><a href="data:...">` and foreign `<math><style><a href="data:...">`)
                    // AND advance past `</tag>` so an unclosed quote inside the span never hides
                    // live HTML after `</tag>` in scripting-enabled / HTML-integration-point mode.
                    if scan_html_for_data_uri(raw_body, depth + 1) {
                        return true;
                    }
                    i = after_close;
                }
                // If unclosed or at recursion cap, keep scanning linearly from `body_start` in O(N).
            } else {
                i = after_close;
            }
        }
    }

    false
}

fn html_attr_value_contains_data_uri(attr_name: &[u8], val_lower: &str, depth: usize) -> bool {
    let decoded = if val_lower.contains('&') {
        decode_html_entities_ascii_lower(val_lower).1
    } else {
        val_lower.to_string()
    };
    let stripped: String = decoded
        .chars()
        .filter(|&c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let local = attr_name.rsplit(|&b| b == b':').next().unwrap_or(attr_name);

    if local == b"style" {
        return css_contains_data_uri(&decoded);
    }
    if local == b"srcdoc" {
        if depth < MAX_HTML_SCAN_DEPTH && scan_html_for_data_uri(&decoded, depth + 1) {
            return true;
        }
        return contains_data_uri(&stripped);
    }
    if local == b"content" {
        // `<meta name="description" content="Response data: 42">` carries ordinary prose and must
        // not false-positive; only reject meta-refresh `url=data:...` redirects or strict plain
        // `data:` URIs.
        return meta_content_contains_refresh_data_uri(&stripped) || contains_data_uri(&stripped);
    }
    if is_direct_url_attr_name(local) {
        // On direct URL-carrying attributes (`href`, `xlink:href`, `src`, `srcset`, `imagesrcset`,
        // `action`, `data`, `background`, ...), trim leading C0 controls / ASCII whitespace per
        // WHATWG URL parsing, reject any direct `data:` scheme outright, and run the
        // space-tolerant URL-context check for multi-value attributes (`srcset`, `imagesrcset`).
        if stripped
            .trim_start_matches(|c: char| c <= ' ')
            .starts_with("data:")
        {
            return true;
        }
        if matches!(local, b"srcset" | b"imagesrcset") {
            return contains_url_context_data_uri(&stripped);
        }
        return contains_data_uri(&stripped);
    }
    // On non-URL attributes (`title`, `alt`, etc.), apply the strict plain-text rule so prose such
    // as `<abbr title="Response data: application/json; charset=utf-8">` is never false-positived.
    contains_data_uri(&stripped)
}

/// Detect `<meta http-equiv="refresh" content="0;url=data:...">` refresh targets (tolerating
/// optional spaces/quotes around `=` and the `data:` URL) without false-positiving on ordinary
/// `<meta content="Response data: 42">` text.
fn meta_content_contains_refresh_data_uri(stripped_lower: &str) -> bool {
    let bytes = stripped_lower.as_bytes();
    let mut offset = 0usize;
    while let Some(rel) = stripped_lower[offset..].find("url") {
        let start = offset + rel;
        let prev_ok = start == 0
            || !(bytes[start - 1].is_ascii_alphanumeric()
                || bytes[start - 1] == b'_'
                || bytes[start - 1] == b'-');
        let mut j = start + 3;
        if prev_ok {
            while j < bytes.len() && bytes[j] <= b' ' {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && bytes[j] <= b' ' {
                    j += 1;
                }
                if j < bytes.len() && matches!(bytes[j], b'"' | b'\'') {
                    j += 1;
                    while j < bytes.len() && bytes[j] <= b' ' {
                        j += 1;
                    }
                }
                if stripped_lower[j..].starts_with("data:") {
                    return true;
                }
            }
        }
        offset = start + 3;
    }
    false
}

/// Strip CSS `/* ... */` comments outside `'...'` and `"..."` string literals in O(N) time.
fn strip_css_comments_quote_aware(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                out.push('\\');
                i += 1;
                let ch = input[i..].chars().next().unwrap_or('\0');
                out.push(ch);
                i += ch.len_utf8();
                continue;
            }
            if b == q {
                quote = None;
            }
            let ch = input[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            out.push(' ');
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            out.push(b as char);
            i += 1;
            continue;
        }
        let ch = input[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Decode CSS Syntax Level 3 §4.3.7 backslash escapes (`\<1..=6 hex>[optional single ws]`,
/// `\<newline>` string line continuations, and `\<char>` literal escapes) in a single O(N) pass.
fn decode_css_escapes_ascii_lower(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] != b'\\' {
            let ch = input[i..].chars().next().unwrap_or('\0');
            let folded = fold_fullwidth_ascii_lower(ch);
            if folded != '\0' && !is_deceptive_control(folded) {
                out.push(folded);
            }
            i += ch.len_utf8();
            continue;
        }

        i += 1; // consume `\`
        if i >= bytes.len() {
            break;
        }
        // CSS string line continuation (`\LF`, `\CRLF`, `\CR`, `\FF`).
        if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
            i += 2;
            continue;
        }
        if matches!(bytes[i], b'\n' | b'\r' | b'\x0C') {
            i += 1;
            continue;
        }
        if bytes[i].is_ascii_hexdigit() {
            let mut cp: u32 = 0;
            let mut count = 0usize;
            while i < bytes.len() && count < 6 && bytes[i].is_ascii_hexdigit() {
                let d = match bytes[i] {
                    b'0'..=b'9' => (bytes[i] - b'0') as u32,
                    b'a'..=b'f' => (bytes[i] - b'a' + 10) as u32,
                    b'A'..=b'F' => (bytes[i] - b'A' + 10) as u32,
                    _ => break,
                };
                cp = (cp << 4) | d;
                i += 1;
                count += 1;
            }
            // CSS Syntax §4.3.7 consumes at most ONE trailing whitespace token (`\r\n` or single ws).
            if bytes.get(i) == Some(&b'\r') && bytes.get(i + 1) == Some(&b'\n') {
                i += 2;
            } else if matches!(
                bytes.get(i),
                Some(b' ' | b'\t' | b'\n' | b'\r' | b'\x0C')
            ) {
                i += 1;
            }
            let ch = if cp == 0 || cp > 0x10_FFFF {
                '\u{FFFD}'
            } else {
                char::from_u32(cp).unwrap_or('\u{FFFD}')
            };
            let folded = fold_fullwidth_ascii_lower(ch);
            let normalized = if folded == '\u{000C}' { ' ' } else { folded };
            if normalized != '\0' && !is_deceptive_control(normalized) {
                out.push(normalized);
            }
            continue;
        }

        // Escaped non-hex, non-newline character resolves literally.
        let ch = input[i..].chars().next().unwrap_or('\0');
        let folded = fold_fullwidth_ascii_lower(ch);
        if folded != '\0' && !is_deceptive_control(folded) {
            out.push(folded);
        }
        i += ch.len_utf8();
    }

    out
}

fn style_body_contains_data_uri(raw_lower: &str, decode_xml_entities: bool) -> bool {
    if css_contains_data_uri(raw_lower) {
        return true;
    }
    if decode_xml_entities && raw_lower.contains('&') {
        let decoded = decode_html_entities_ascii_lower(raw_lower).1;
        if css_contains_data_uri(&decoded) {
            return true;
        }
    }
    false
}

/// Detect `data:` URIs inside CSS (`<style>` bodies or `style=` attributes) after quote-aware
/// comment stripping and CSS Syntax Level 3 escape decoding, checking `url(...)`, `@import`,
/// and `image-set(...)` URL contexts without false-positiving on CSS comments or text `content:`.
fn css_contains_data_uri(raw_lower: &str) -> bool {
    let no_comments = strip_css_comments_quote_aware(raw_lower);
    let decoded = if no_comments.contains('\\') {
        decode_css_escapes_ascii_lower(&no_comments)
    } else {
        no_comments
    };
    let bytes = decoded.as_bytes();

    // 1. Check `url(...)` (after optional whitespace and optional opening quote).
    let mut offset = 0usize;
    while let Some(rel) = decoded[offset..].find("url(") {
        let start = offset + rel;
        let prev_ok = start == 0
            || !(bytes[start - 1].is_ascii_alphanumeric()
                || bytes[start - 1] == b'_'
                || bytes[start - 1] == b'-');
        if prev_ok {
            let arg = extract_css_paren_arg(&decoded[start + 4..]);
            if css_url_token_is_data_uri(arg) {
                return true;
            }
        }
        offset = start + 4;
    }

    // 2. Check `@import` string or `url(...)` arguments.
    offset = 0;
    while let Some(rel) = decoded[offset..].find("@import") {
        let mut j = offset + rel + 7;
        while j < bytes.len() && bytes[j] <= b' ' {
            j += 1;
        }
        if j < bytes.len() && matches!(bytes[j], b'"' | b'\'') {
            let q = bytes[j];
            let sstart = j + 1;
            let mut k = sstart;
            while k < bytes.len() && bytes[k] != q {
                k += 1;
            }
            if css_url_token_is_data_uri(&decoded[sstart..k]) {
                return true;
            }
        }
        offset = offset + rel + 7;
    }

    // 3. Check `image-set(...)` (including `-webkit-image-set(...)`) string arguments.
    offset = 0;
    while let Some(rel) = decoded[offset..].find("image-set(") {
        let arg = extract_css_paren_arg(&decoded[offset + rel + 10..]);
        let ab = arg.as_bytes();
        let mut k = 0usize;
        while k < ab.len() {
            if matches!(ab[k], b'"' | b'\'') {
                let q = ab[k];
                k += 1;
                let sstart = k;
                while k < ab.len() && ab[k] != q {
                    k += 1;
                }
                if css_url_token_is_data_uri(&arg[sstart..k]) {
                    return true;
                }
                if k < ab.len() {
                    k += 1;
                }
            } else {
                k += 1;
            }
        }
        offset = offset + rel + 10;
    }

    false
}

fn extract_css_paren_arg(after_open_paren: &str) -> &str {
    let bytes = after_open_paren.as_bytes();
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b')' {
            return &after_open_paren[..i];
        }
        i += 1;
    }
    after_open_paren
}

fn css_url_token_is_data_uri(raw_arg: &str) -> bool {
    let trimmed = raw_arg.trim_matches(|c: char| c <= ' ');
    let unquoted = if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
        || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
    {
        &trimmed[1..trimmed.len() - 1]
    } else if let Some(rest) = trimmed.strip_prefix('"').or_else(|| trimmed.strip_prefix('\'')) {
        rest
    } else {
        trimmed
    };
    let stripped: String = unquoted
        .chars()
        .filter(|&c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    stripped
        .trim_start_matches(|c: char| c <= ' ')
        .starts_with("data:")
}

/// Decode JavaScript string escapes (`\xHH`, `\uHHHH`, `\u{H...}`, `\<newline>` continuations,
/// and simple escaped characters) in O(N) time for `<script>` string-literal inspection.
fn decode_js_string_escapes_ascii_lower(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] != b'\\' {
            let ch = raw[i..].chars().next().unwrap_or('\0');
            let folded = fold_fullwidth_ascii_lower(ch);
            if folded != '\0' && !is_deceptive_control(folded) {
                out.push(folded);
            }
            i += ch.len_utf8();
            continue;
        }
        i += 1;
        if i >= bytes.len() {
            break;
        }
        match bytes[i] {
            b'\r' => {
                i += if bytes.get(i + 1) == Some(&b'\n') { 2 } else { 1 };
            }
            b'\n' => {
                i += 1;
            }
            b'n' => {
                out.push('\n');
                i += 1;
            }
            b'r' => {
                out.push('\r');
                i += 1;
            }
            b't' => {
                out.push('\t');
                i += 1;
            }
            b'x' if i + 2 < bytes.len()
                && bytes[i + 1].is_ascii_hexdigit()
                && bytes[i + 2].is_ascii_hexdigit() =>
            {
                if let Ok(v) = u32::from_str_radix(&raw[i + 1..i + 3], 16)
                    && let Some(ch) = char::from_u32(v)
                {
                    let folded = fold_fullwidth_ascii_lower(ch);
                    if folded != '\0' && !is_deceptive_control(folded) {
                        out.push(folded);
                    }
                }
                i += 3;
            }
            b'u' if bytes.get(i + 1) == Some(&b'{') => {
                let hstart = i + 2;
                let mut hend = hstart;
                while hend < bytes.len() && bytes[hend].is_ascii_hexdigit() && hend - hstart < 8 {
                    hend += 1;
                }
                if hend > hstart && bytes.get(hend) == Some(&b'}') {
                    if let Ok(v) = u32::from_str_radix(&raw[hstart..hend], 16)
                        && let Some(ch) = char::from_u32(v)
                    {
                        let folded = fold_fullwidth_ascii_lower(ch);
                        if folded != '\0' && !is_deceptive_control(folded) {
                            out.push(folded);
                        }
                    }
                    i = hend + 1;
                } else {
                    out.push('u');
                    i += 1;
                }
            }
            b'u' if i + 4 < bytes.len()
                && bytes[i + 1..i + 5].iter().all(u8::is_ascii_hexdigit) =>
            {
                if let Ok(v) = u32::from_str_radix(&raw[i + 1..i + 5], 16)
                    && let Some(ch) = char::from_u32(v)
                {
                    let folded = fold_fullwidth_ascii_lower(ch);
                    if folded != '\0' && !is_deceptive_control(folded) {
                        out.push(folded);
                    }
                }
                i += 5;
            }
            _ => {
                let ch = raw[i..].chars().next().unwrap_or('\0');
                let folded = fold_fullwidth_ascii_lower(ch);
                if folded != '\0' && !is_deceptive_control(folded) {
                    out.push(folded);
                }
                i += ch.len_utf8();
            }
        }
    }
    out
}

/// Inspect `<script>` body text for `data:` URIs inside JavaScript string/template literals while
/// skipping `// ...` and `/* ... */` comments so benign comments such as
/// `<script>// Response data: none</script>` never false-positive.
fn script_body_contains_data_uri(raw_lower: &str, depth: usize) -> bool {
    let bytes = raw_lower.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        // Skip single-line `// ...` JS comments to end-of-line.
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while i < bytes.len() && !matches!(bytes[i], b'\n' | b'\r') {
                i += 1;
            }
            continue;
        }
        // Skip block `/* ... */` JS comments.
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        // Inspect single-quoted, double-quoted, and template string literals.
        if matches!(b, b'"' | b'\'' | b'`') {
            let q = b;
            i += 1;
            let sstart = i;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 1;
                    if let Some(ch) = raw_lower[i..].chars().next() {
                        i += ch.len_utf8();
                    }
                    continue;
                }
                if bytes[i] == q {
                    break;
                }
                i += 1;
            }
            let lit = &raw_lower[sstart..i];
            if i < bytes.len() {
                i += 1;
            }
            let decoded = if lit.contains('\\') {
                decode_js_string_escapes_ascii_lower(lit)
            } else {
                lit.to_string()
            };
            let stripped: String = decoded
                .chars()
                .filter(|&c| !matches!(c, '\t' | '\r' | '\n'))
                .collect();
            let trimmed = stripped.trim_start_matches(|c: char| c <= ' ');
            if let Some(rest) = trimmed.strip_prefix("data:")
                && is_url_context_data_uri_tail(rest)
            {
                return true;
            }
            if css_contains_data_uri(&decoded) {
                return true;
            }
            if depth < MAX_HTML_SCAN_DEPTH
                && decoded.contains('<')
                && scan_html_for_data_uri(&decoded, depth + 1)
            {
                return true;
            }
            continue;
        }
        i += 1;
    }

    false
}

/// Detect `data:` URIs inside multi-value URL-carrying HTML attribute values (`srcset`,
/// `imagesrcset`), allowing WHATWG ASCII whitespace / C0 controls on both sides of the MIME type
/// and slashless `;base64,` / `,` forms.
fn contains_url_context_data_uri(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    let mut offset = 0;
    while let Some(rel) = lower[offset..].find("data:") {
        let start = offset + rel;
        let preceded_by_ident = start > 0
            && (bytes[start - 1].is_ascii_alphanumeric()
                || bytes[start - 1] == b'_'
                || bytes[start - 1] == b'-');
        let rest = &lower[start + 5..];
        if !preceded_by_ident && is_url_context_data_uri_tail(rest) {
            return true;
        }
        offset = start + 5;
    }
    false
}

fn is_url_context_data_uri_tail(rest: &str) -> bool {
    let trimmed = rest.trim_start_matches(|c: char| c <= ' ');
    let Some(first) = trimmed.chars().next() else {
        return false;
    };
    if first == ',' || first == ';' {
        return true;
    }
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    let mut saw_slash = false;
    let mut after_slash = false;
    let mut idx = 0usize;
    let bytes = trimmed.as_bytes();
    while idx < bytes.len() {
        let b = bytes[idx];
        if b == b'/' && !saw_slash {
            saw_slash = true;
            idx += 1;
            continue;
        }
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-') {
            if saw_slash {
                after_slash = true;
            }
            idx += 1;
            continue;
        }
        break;
    }
    let after_token = trimmed[idx..].trim_start_matches(|c: char| c <= ' ');
    if after_token.starts_with(',') || after_token.starts_with(';') {
        return true;
    }
    saw_slash && after_slash
}

/// Detects RFC 2397 `data:` URIs in plain text (for example `data:text/html,...`,
/// `data:image/png;base64,...`, `data:;base64,...`, or `data:,payload`) while
/// avoiding false positives on ordinary prose such as `"data: 42"`,
/// `"Response data: application/json; charset=utf-8"`, or `"metadata: foo"`.
pub(crate) fn contains_data_uri(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    let mut offset = 0;
    while let Some(rel) = lower[offset..].find("data:") {
        let start = offset + rel;
        let preceded_by_ident = start > 0
            && (bytes[start - 1].is_ascii_alphanumeric()
                || bytes[start - 1] == b'_'
                || bytes[start - 1] == b'-');
        let rest = &lower[start + 5..];
        if !preceded_by_ident && is_data_uri_tail(rest) {
            return true;
        }
        offset = start + 5;
    }
    false
}

fn is_data_uri_tail(rest: &str) -> bool {
    let mut chars = rest.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first == ',' || first == ';' {
        return true;
    }
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    // Check for `<type>/<subtype>` MIME prefix (e.g. `text/html`, `image/png`, `application/pdf`).
    let mut saw_slash = false;
    let mut after_slash = false;
    for ch in rest.chars() {
        if ch == '/' && !saw_slash {
            saw_slash = true;
            continue;
        }
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '+' | '-') {
            if saw_slash {
                after_slash = true;
            }
            continue;
        }
        return saw_slash && after_slash;
    }
    saw_slash && after_slash
}
