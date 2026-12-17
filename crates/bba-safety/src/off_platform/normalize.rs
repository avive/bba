//! Normalization steps N1–N6 of the off-platform scan.

use unicode_normalization::UnicodeNormalization;

/// N2: a Cyrillic or Greek letter that looks like a Latin one, or a curly apostrophe.
fn confusable(c: char) -> Option<char> {
    Some(match c {
        'а' => 'a',
        'е' | 'ё' => 'e',
        'і' | 'ї' => 'i',
        'ј' => 'j',
        'к' => 'k',
        'о' => 'o',
        'р' => 'p',
        'с' => 'c',
        'ѕ' => 's',
        'у' => 'y',
        'х' => 'x',
        'һ' => 'h',
        'ԁ' => 'd',
        'ԛ' => 'q',
        'ԝ' => 'w',
        'ɡ' => 'g',
        'А' => 'A',
        'В' => 'B',
        'Е' => 'E',
        'К' => 'K',
        'М' => 'M',
        'Н' => 'H',
        'О' => 'O',
        'Р' => 'P',
        'С' => 'C',
        'Т' => 'T',
        'Х' => 'X',
        'У' => 'Y',
        'І' => 'I',
        'Ј' => 'J',
        'Ѕ' => 'S',
        'α' => 'a',
        'ο' => 'o',
        'ρ' => 'p',
        'ι' => 'i',
        'κ' => 'k',
        'ν' => 'v',
        'τ' => 't',
        'υ' => 'u',
        'χ' => 'x',
        'ε' => 'e',
        'Α' => 'A',
        'Β' => 'B',
        'Ε' => 'E',
        'Η' => 'H',
        'Ι' => 'I',
        'Κ' => 'K',
        'Μ' => 'M',
        'Ν' => 'N',
        'Ο' => 'O',
        'Ρ' => 'P',
        'Τ' => 'T',
        'Χ' => 'X',
        'Υ' => 'Y',
        'Ζ' => 'Z',
        '\u{2018}' | '\u{2019}' | '\u{02BC}' => '\'',
        '\u{000C}' => ' ',
        _ => return None,
    })
}

/// `cased`: N1 (NFKC), deceptive controls removed (N1b), N2 confusables folded. Case kept.
pub(super) fn cased(raw: &str) -> String {
    raw.nfkc()
        .filter(|c| !crate::is_deceptive_control(*c))
        .map(|c| confusable(c).unwrap_or(c))
        .collect()
}

/// `words`: `plain` with N4 (digits inside letter tokens), N5 (spaced letters) and N6 (spelled
/// links) applied, in that order.
pub(super) fn words(plain: &str) -> String {
    let n4 = fold_digits_in_letter_tokens(plain);
    let n5 = join_spaced_letters(&n4);
    fold_spelled_links(&n5)
}

/// N4: in a run of `[a-z0-9]` holding both a letter and a digit, `0→o 1→i 3→e 4→a 5→s 7→t`.
fn fold_digits_in_letter_tokens(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        let has_letter = run.bytes().any(|b| b.is_ascii_lowercase());
        let has_digit = run.bytes().any(|b| b.is_ascii_digit());
        if has_letter && has_digit {
            out.extend(run.chars().map(|c| match c {
                '0' => 'o',
                '1' => 'i',
                '3' => 'e',
                '4' => 'a',
                '5' => 's',
                '7' => 't',
                other => other,
            }));
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in s.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// A regex `\w` character: alphanumeric or `_`.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// N5: a run of 4 or more single letters, each joined to the next by one of ` ._-`, standing as
/// a word of its own, is joined up (`w h a t s a p p` → `whatsapp`).
fn join_spaced_letters(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let starts_word = i == 0 || chars.get(i - 1).is_none_or(|&p| !is_word_char(p));
        if starts_word && chars.get(i).is_some_and(char::is_ascii_lowercase) {
            // Greedy: letter, then (separator, letter) pairs.
            let mut pairs = 0usize;
            let mut j = i + 1;
            while chars
                .get(j)
                .is_some_and(|c| matches!(c, ' ' | '.' | '_' | '-'))
                && chars.get(j + 1).is_some_and(char::is_ascii_lowercase)
            {
                pairs += 1;
                j += 2;
            }
            // Back off until the run ends at a word boundary, keeping at least 4 letters.
            while pairs >= 3 && chars.get(j).is_some_and(|&c| is_word_char(c)) {
                pairs -= 1;
                j -= 2;
            }
            if pairs >= 3 {
                for c in chars.iter().take(j).skip(i) {
                    if c.is_ascii_lowercase() {
                        out.push(*c);
                    }
                }
                i = j;
                continue;
            }
        }
        if let Some(c) = chars.get(i) {
            out.push(*c);
        }
        i += 1;
    }
    out
}

/// N6: `[.]` `(.)` `{.}` `[dot]` and ` dot ` become `.`; `[/]` `(slash)` and ` slash ` become `/`.
fn fold_spelled_links(s: &str) -> String {
    let a = replace_bracketed(s, ".", "dot", '.');
    let b = replace_spaced_word(&a, "dot", '.');
    let c = replace_bracketed(&b, "/", "slash", '/');
    replace_spaced_word(&c, "slash", '/')
}

fn skip_ws(chars: &[char], mut i: usize) -> usize {
    while chars.get(i).is_some_and(|c| c.is_whitespace()) {
        i += 1;
    }
    i
}

fn starts_with_at(chars: &[char], i: usize, lit: &str) -> bool {
    lit.chars()
        .enumerate()
        .all(|(k, l)| chars.get(i + k) == Some(&l))
}

/// `\s*[\[\(\{]\s*(?:SYM|WORD)\s*[\]\)\}]\s*` → `to`, leftmost first.
fn replace_bracketed(s: &str, sym: &str, word: &str, to: char) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let try_match = || -> Option<usize> {
            let mut k = skip_ws(&chars, i);
            if !chars.get(k).is_some_and(|c| matches!(c, '[' | '(' | '{')) {
                return None;
            }
            k = skip_ws(&chars, k + 1);
            if starts_with_at(&chars, k, sym) {
                k += sym.chars().count();
            } else if starts_with_at(&chars, k, word) {
                k += word.chars().count();
            } else {
                return None;
            }
            k = skip_ws(&chars, k);
            if !chars.get(k).is_some_and(|c| matches!(c, ']' | ')' | '}')) {
                return None;
            }
            Some(skip_ws(&chars, k + 1))
        };
        if let Some(end) = try_match() {
            out.push(to);
            i = end;
            continue;
        }
        if let Some(c) = chars.get(i) {
            out.push(*c);
        }
        i += 1;
    }
    out
}

/// `\s+WORD\s+` → `to`, leftmost first.
fn replace_spaced_word(s: &str, word: &str, to: char) -> String {
    let chars: Vec<char> = s.chars().collect();
    let word_len = word.chars().count();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars.get(i).is_some_and(|c| c.is_whitespace()) {
            let k = skip_ws(&chars, i);
            if starts_with_at(&chars, k, word)
                && chars.get(k + word_len).is_some_and(|c| c.is_whitespace())
            {
                out.push(to);
                i = skip_ws(&chars, k + word_len);
                continue;
            }
        }
        if let Some(c) = chars.get(i) {
            out.push(*c);
        }
        i += 1;
    }
    out
}
