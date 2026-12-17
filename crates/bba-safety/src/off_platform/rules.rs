//! Rules R1–R3 and R5 of the off-platform scan (row 28 design, rule table A.4), and the cue
//! helpers they share with R4 (`payment.rs`).

use super::text::{Cue, Text};

// ---------- cues ----------

const ME_VERBS: &[&str] = &[
    "message", "msg", "dm", "pm", "text", "txt", "call", "ring", "ping", "reach", "contact",
    "find", "add", "hit", "write", "email", "e-mail", "mail", "follow", "join",
];
const MOVE_VERBS: &[&str] = &[
    "continue", "move", "moving", "switch", "talk", "chat", "meet", "i'm", "im",
];
const ON_OVER_VIA: &[&str] = &["on", "over", "via"];

/// Contact cue C.
fn contact_cues(t: &Text<'_>) -> Vec<Cue> {
    let patterns: &[&[&[&str]]] = &[
        &[ME_VERBS, &["me"]],
        &[&["talk", "chat"], &["to", "with"], &["me"]],
        &[MOVE_VERBS, ON_OVER_VIA],
        &[&["i"], &["am"], ON_OVER_VIA],
        &[&["let's"], &["talk", "chat", "continue"], ON_OVER_VIA],
        &[&["reach"], &["out"]],
    ];
    let mut out = Vec::new();
    for i in 0..t.len() {
        if let Some(end) = t.any_phrase(i, patterns) {
            out.push(t.cue(i, end));
            continue;
        }
        // `contact:` `contacts:` `contact info:`
        let label_end = if t.tok_is(i, &["contact", "contacts"]) {
            if t.phrase(i, &[&["contact"], &["info"]]).is_some() {
                t.colon_after(t.span(i + 1).1)
            } else {
                t.colon_after(t.span(i).1)
            }
        } else {
            None
        };
        if let Some(end) = label_end {
            out.push(Cue {
                start: t.span(i).0,
                end,
                first_tok: i,
            });
        }
    }
    out
}

/// One-token cues from `words` (plus their span).
pub(super) fn word_cues(t: &Text<'_>, words: &[&str]) -> Vec<Cue> {
    (0..t.len())
        .filter(|&i| t.tok_is(i, words))
        .map(|i| t.cue(i, i + 1))
        .collect()
}

/// Email label E: `email:` `e-mail:` `mail:`.
fn email_label_cues(t: &Text<'_>) -> Vec<Cue> {
    (0..t.len())
        .filter_map(|i| {
            if !t.tok_is(i, &["email", "e-mail", "mail"]) {
                return None;
            }
            t.colon_after(t.span(i).1).map(|end| Cue {
                start: t.span(i).0,
                end,
                first_tok: i,
            })
        })
        .collect()
}

/// The character before `byte` is not a letter, digit, `.`, `-` or `_`.
pub(super) fn link_left_ok(s: &str, byte: usize) -> bool {
    s.get(..byte)
        .and_then(|p| p.chars().next_back())
        .is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '.' | '-' | '_')))
}

pub(super) fn any_link(s: &str, links: &[&str]) -> bool {
    links
        .iter()
        .any(|l| s.match_indices(l).any(|(k, _)| link_left_ok(s, k)))
}

pub(super) fn prev_char(s: &str, byte: usize) -> Option<char> {
    s.get(..byte).and_then(|p| p.chars().next_back())
}

pub(super) fn next_char(s: &str, byte: usize) -> Option<char> {
    s.get(byte..).and_then(|r| r.chars().next())
}

// ---------- R1 messaging_app (words) ----------

const INVITE_LINKS: &[&str] = &[
    "t.me/",
    "telegram.me/",
    "telegram.dog/",
    "wa.me/",
    "wa.link/",
    "api.whatsapp.com/",
    "chat.whatsapp.com/",
    "signal.me/",
    "signal.group/",
    "discord.gg/",
    "discord.com/invite/",
    "discordapp.com/invite/",
    "line.me/",
    "m.me/",
    "ig.me/",
    "instagram.com/",
    "snapchat.com/add/",
    "u.wechat.com/",
    "invite.viber.com/",
    "join.skype.com/",
    "kik.me/",
];
const UNAMBIGUOUS_APPS: &[&str] = &[
    "telegram",
    "tg",
    "whatsapp",
    "wechat",
    "weixin",
    "viber",
    "kik",
    "snapchat",
    "skype",
    "instagram",
    "insta",
    "threema",
    "wickr",
    "imessage",
    "facetime",
];
const AMBIGUOUS_APPS: &[&str] = &[
    "signal",
    "line",
    "discord",
    "messenger",
    "ig",
    "wa",
    "snap",
    "session",
];
/// Label keywords that name an account: any value follows.
const ID_KEYWORDS: &[&str] = &["id", "handle", "username"];
/// Label keywords that name a number: a value of digits needs [`MIN_ID_DIGITS`].
const NUMBER_KEYWORDS: &[&str] = &["number", "no"];
/// The fewest digits a bare numeric value needs after an ambiguous name (`Discord ID 1234…`, but
/// not `Line no. 42`).
const MIN_ID_DIGITS: usize = 7;
/// The most characters of a label value looked at: handles and IDs are shorter, and a cap keeps
/// a long run of label-like text linear.
const MAX_LABEL_VALUE: usize = 64;

/// How a label names its value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keyword {
    None,
    Id,
    Number,
}

/// A label value: `@handle`, `+digit`, or a token `[a-z0-9][a-z0-9_.:#-]{2,}`.
enum LabelValue {
    Handle,
    Plus,
    Token {
        starts_with_letter: bool,
        has_mark: bool,
        digits: usize,
    },
}

fn parse_label_value(v: &str) -> Option<LabelValue> {
    if let Some(rest) = v.strip_prefix('@') {
        let n = rest
            .chars()
            .take(MAX_LABEL_VALUE)
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '.'))
            .count();
        return (n >= 2).then_some(LabelValue::Handle);
    }
    if let Some(rest) = v.strip_prefix('+') {
        return rest
            .trim_start()
            .starts_with(|c: char| c.is_ascii_digit())
            .then_some(LabelValue::Plus);
    }
    let first = v.chars().next()?;
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return None;
    }
    let body: String = v
        .chars()
        .take(MAX_LABEL_VALUE)
        .take_while(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '.' | ':' | '#' | '-')
        })
        .collect();
    (body.chars().count() >= 3).then(|| LabelValue::Token {
        starts_with_letter: first.is_ascii_lowercase(),
        has_mark: body.contains(|c: char| c.is_ascii_digit() || matches!(c, '_' | '.' | '#')),
        digits: body.chars().filter(char::is_ascii_digit).count(),
    })
}

/// Strip leading whitespace (at least one character) and then `word` standing alone.
fn strip_ws_word<'a>(s: &'a str, word: &str) -> Option<&'a str> {
    let trimmed = s.trim_start();
    if trimmed.len() == s.len() {
        return None;
    }
    let rest = trimmed.strip_prefix(word)?;
    (!rest.starts_with(|c: char| c.is_alphanumeric())).then_some(rest)
}

/// R1.3: a label right after an app name (`tail` is the text after it).
fn has_label(tail: &str, unambiguous: bool) -> bool {
    let mut p = tail;
    if let Some(rest) = strip_ws_word(p, "me") {
        p = rest;
    }
    let q = p.trim_start();
    if q.starts_with('@') {
        return matches!(parse_label_value(q), Some(LabelValue::Handle));
    }
    let (keyword, rest) = if let Some(r) = q.strip_prefix([':', '=']) {
        (Keyword::None, r)
    } else if let Some(r) = ID_KEYWORDS
        .iter()
        .find_map(|kw| strip_ws_word(p, kw))
        .or_else(|| strip_ws_word(p, "user").and_then(|r| strip_ws_word(r, "name")))
    {
        (Keyword::Id, r)
    } else if let Some(r) = NUMBER_KEYWORDS.iter().find_map(|kw| strip_ws_word(p, kw)) {
        (Keyword::Number, r.strip_prefix('.').unwrap_or(r))
    } else {
        return false;
    };
    let rest = if keyword == Keyword::None {
        rest
    } else {
        let r = rest.trim_start();
        r.strip_prefix([':', '=']).unwrap_or(r)
    };
    match parse_label_value(rest.trim_start()) {
        Some(LabelValue::Handle | LabelValue::Plus) => true,
        // An ambiguous name needs a value that reads as an account: after `id`/`handle`/
        // `username` anything; after `number`/`no` a long run of digits; after `:` a token
        // that starts with a letter and holds a digit, `_`, `.` or `#`.
        Some(LabelValue::Token {
            starts_with_letter,
            has_mark,
            digits,
        }) => {
            unambiguous
                || match keyword {
                    Keyword::Id => true,
                    Keyword::Number => digits >= MIN_ID_DIGITS,
                    Keyword::None => starts_with_letter && has_mark,
                }
        }
        None => false,
    }
}

/// R1.5: `my <name> is <value>` (`tail` is the text after the name).
fn has_my_is(tail: &str, unambiguous: bool) -> bool {
    let mut p = tail;
    if let Some(r) = ["id", "handle", "username", "number"]
        .iter()
        .find_map(|kw| strip_ws_word(p, kw))
    {
        p = r;
    }
    let Some(rest) = strip_ws_word(p, "is") else {
        return false;
    };
    let rest = rest.trim_start();
    let rest = rest.strip_prefix(':').unwrap_or(rest).trim_start();
    match parse_label_value(rest) {
        Some(LabelValue::Handle | LabelValue::Plus) => true,
        // An ambiguous name: a long run of digits (`My Discord is 1234…`), or a token that
        // starts with a letter and holds a digit, `_`, `.` or `#`; never `my line is 42`.
        Some(LabelValue::Token {
            starts_with_letter,
            has_mark,
            digits,
        }) => {
            unambiguous
                || (!starts_with_letter && digits >= MIN_ID_DIGITS)
                || (starts_with_letter && has_mark)
        }
        None => false,
    }
}

pub(super) fn messaging_app(w: &Text<'_>) -> bool {
    if any_link(w.s, INVITE_LINKS) {
        return true;
    }
    let mut cues = contact_cues(w);
    Text::sort_cues(&mut cues);
    for i in 0..w.len() {
        let unambiguous = w.tok_is(i, UNAMBIGUOUS_APPS);
        if !unambiguous && !w.tok_is(i, AMBIGUOUS_APPS) {
            continue;
        }
        let (start, end) = w.span(i);
        // R1.2 name + contact cue
        if w.cue_near(&cues, (start, end), 24, 24) {
            return true;
        }
        let tail = w.s.get(end..).unwrap_or("");
        // R1.3 label
        if has_label(tail, unambiguous) {
            return true;
        }
        // R1.4 `<unambiguous name> me`
        if unambiguous && strip_ws_word(tail, "me").is_some() {
            return true;
        }
        // R1.5 `my <name> is <value>`
        if w.s.get(..start).is_some_and(|p| p.ends_with("my ")) && has_my_is(tail, unambiguous) {
            return true;
        }
    }
    false
}

// ---------- R2 email_address (plain) ----------

const SPELLED_TLDS: &[&str] = &[
    "com", "net", "org", "io", "me", "co", "ai", "dev", "app", "xyz", "info", "biz", "us", "uk",
    "de", "ru", "cn", "fr", "ch", "eu", "ca", "au", "in", "pm", "cc", "tv",
];

fn is_local_char(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'%' | b'+' | b'-')
}

/// `local@domain.tld` spans in `s`.
fn email_spans(s: &str) -> Vec<(usize, usize)> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    for (at, _) in s.match_indices('@') {
        let mut start = at;
        while start > 0 && b.get(start - 1).copied().is_some_and(is_local_char) {
            start -= 1;
        }
        while start < at
            && !b
                .get(start)
                .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        {
            start += 1;
        }
        if start == at {
            continue;
        }
        let mut end = at + 1;
        while b.get(end).is_some_and(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'-')
        }) {
            end += 1;
        }
        let Some(domain) = s.get(at + 1..end) else {
            continue;
        };
        // The longest `label(.label)*.tld` prefix, with an alphabetic TLD of 2..=24.
        let labels: Vec<&str> = domain.split('.').collect();
        let mut best: Option<usize> = None;
        let mut offset = 0usize;
        for (j, label) in labels.iter().enumerate() {
            let label_ok = !label.is_empty();
            if !label_ok {
                break;
            }
            let tld_len = label
                .bytes()
                .take_while(u8::is_ascii_lowercase)
                .count()
                .min(24);
            if j >= 1 && tld_len >= 2 {
                best = Some(offset + tld_len);
            }
            if !label
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            {
                break;
            }
            offset += label.len() + 1;
        }
        if let Some(len) = best {
            out.push((start, at + 1 + len));
        }
    }
    out
}

/// Spelled-out email spans: local, `[at]`/`(at)`/`{at}`/` at `, domain, `[dot]`/`(dot)`/`{dot}`/
/// ` dot `/`.`, and a TLD from [`SPELLED_TLDS`].
fn spelled_email_spans(p: &Text<'_>) -> Vec<(usize, usize)> {
    let is_bracketed = |g: &str, open: bool| {
        let t = g.trim();
        if open {
            matches!(t, "[" | "(" | "{")
        } else {
            matches!(t, "]" | ")" | "}")
        }
    };
    let mut out = Vec::new();
    for i in 1..p.len() {
        if !p.tok_is(i, &["at"]) || p.tok(i - 1).chars().count() < 2 {
            continue;
        }
        let before_ok = p.ws_gap(i) || is_bracketed(p.gap_before(i), true);
        let domain = i + 1;
        if domain >= p.len() {
            continue;
        }
        let after_ok = p.ws_gap(domain) || is_bracketed(p.gap_before(domain), false);
        if !before_ok || !after_ok || p.tok(domain).chars().count() < 2 {
            continue;
        }
        // `.` straight after the domain, or a `dot` word.
        let gap = p.gap_before(domain + 1);
        let tld = if gap.trim() == "." {
            domain + 1
        } else if p.tok_is(domain + 1, &["dot"])
            && (p.ws_gap(domain + 1) || is_bracketed(p.gap_before(domain + 1), true))
            && (p.ws_gap(domain + 2) || is_bracketed(p.gap_before(domain + 2), false))
        {
            domain + 2
        } else {
            continue;
        };
        if p.tok_is(tld, SPELLED_TLDS) {
            out.push((p.span(i - 1).0, p.span(tld).1));
        }
    }
    out
}

pub(super) fn email_address(p: &Text<'_>) -> bool {
    let mut cues = contact_cues(p);
    cues.extend(email_label_cues(p));
    Text::sort_cues(&mut cues);
    email_spans(p.s)
        .into_iter()
        .chain(spelled_email_spans(p))
        .any(|span| p.cue_near(&cues, span, 24, 16))
}

// ---------- R3 phone_number (plain) ----------

const PHONE_WORDS: &[&str] = &[
    "call", "calls", "text", "txt", "sms", "ring", "dial", "whatsapp", "wa", "signal", "telegram",
    "tg", "viber", "imessage", "facetime", "wechat", "line",
];

/// R3's separators between the digits of a number: a space or tab, `.`, `-`, `(` or `)`. A line
/// break ends the number, as it ends a clause.
fn is_phone_sep(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'.' | b'-' | b'(' | b')')
}

/// From the digit at `i`, the digits joined by at most 3 separators: (digit count, end byte).
fn digit_run(b: &[u8], i: usize) -> (usize, usize) {
    let mut count = 1usize;
    let mut end = i + 1;
    loop {
        let mut k = end;
        let mut seps = 0;
        while seps < 3 && b.get(k).copied().is_some_and(is_phone_sep) {
            k += 1;
            seps += 1;
        }
        if b.get(k).is_some_and(u8::is_ascii_digit) {
            count += 1;
            end = k + 1;
        } else {
            return (count, end);
        }
    }
}

fn phone_spans(s: &str) -> Vec<(usize, usize)> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let Some(&c) = b.get(i) else { break };
        let prev = prev_char(s, i);
        if c == b'+' && prev.is_none_or(|p| !p.is_alphanumeric()) {
            let mut k = i + 1;
            while b.get(k).is_some_and(|c| matches!(c, b' ' | b'\t')) {
                k += 1;
            }
            if b.get(k).is_some_and(u8::is_ascii_digit) {
                let (count, end) = digit_run(b, k);
                if (8..=15).contains(&count) {
                    out.push((i, end));
                }
                i = end;
                continue;
            }
        }
        let starts_local =
            (c == b'(' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) || c.is_ascii_digit();
        if starts_local && prev.is_none_or(|p| !p.is_alphanumeric() && p != '+') {
            let first_digit = if c == b'(' { i + 1 } else { i };
            let (count, end) = digit_run(b, first_digit);
            if (10..=15).contains(&count) {
                out.push((i, end));
            }
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

pub(super) fn phone_number(p: &Text<'_>) -> bool {
    let mut cues = word_cues(p, PHONE_WORDS);
    cues.extend(contact_cues(p));
    Text::sort_cues(&mut cues);
    phone_spans(p.s)
        .into_iter()
        .any(|span| p.cue_near(&cues, span, 16, 8))
}

// ---------- R5 off_hg (plain) ----------

const LEAVE_VERBS: &[&[&[&str]]] = &[
    &[&["take", "do"], &["this", "it"]],
    &[&[
        "pay", "paying", "paid", "deal", "trade", "talk", "chat", "continue", "move", "moving",
        "transact", "finish", "complete", "go", "meet", "buy", "sell",
    ]],
];
const LEAVE_TARGETS: &[&[&[&str]]] = &[
    &[&["the", "this"], &["platform", "app", "site"]],
    &[&["hg", "hyperground", "hgy"]],
];

pub(super) fn off_hg(p: &Text<'_>) -> bool {
    let is_filler_tok = |t: &str| {
        t.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '\'' | '$'))
    };
    for i in 0..p.len() {
        // `<verb> [up to 4 words] outside|off [of] <target>`
        if let Some(after_verb) = p.any_phrase(i, LEAVE_VERBS) {
            for skip in 0..=4usize {
                let k = after_verb + skip;
                if k >= p.len() || !p.ws_gap(k) {
                    break;
                }
                if skip > 0 && !is_filler_tok(p.tok(k - 1)) {
                    break;
                }
                if p.tok_is(k, &["outside", "off"]) {
                    let mut t = k + 1;
                    if p.phrase(t, &[&["of"]]).is_some() && p.ws_gap(t) {
                        t += 1;
                    }
                    if t < p.len()
                        && p.ws_gap(t)
                        && p.any_phrase(t, LEAVE_TARGETS).is_some()
                        && !p.governed(i)
                    {
                        return true;
                    }
                }
            }
        }
        // `skip|avoid|bypass|go around [the] hg|hgy|x402|hyperground|platform`
        let avoid_end = p
            .any_phrase(
                i,
                &[&[&["skip", "avoid", "bypass"]], &[&["go"], &["around"]]],
            )
            .and_then(|e| {
                let t = if p.tok_is(e, &["the"]) && p.ws_gap(e) {
                    e + 1
                } else {
                    e
                };
                (t < p.len()
                    && p.ws_gap(t)
                    && p.tok_is(t, &["hg", "hgy", "x402", "hyperground", "platform"]))
                .then_some(t)
            });
        // `cheaper than hg|hgy|x402`
        let cheaper = p.phrase(i, &[&["cheaper"], &["than"], &["hg", "hgy", "x402"]]);
        if (avoid_end.is_some() || cheaper.is_some()) && !p.governed(i) {
            return true;
        }
    }
    false
}
