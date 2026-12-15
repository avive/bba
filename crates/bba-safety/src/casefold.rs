//! Deterministic Unicode full case-folding (`toNFKC_Casefold`) shared identically between
//! RFQ watch normalization, Reverse RFQ matching, and `bba-index` percolator trigram indexing.
//!
//! Unlike `str::to_ascii_lowercase()` or `str::to_lowercase()`, full Unicode case-folding
//! maps caseless equivalents across all scripts (`"Straße"` == `"STRASSE"` == `"STRAẞE"`,
//! `"ΟΔΥΣΣΕΥΣ"` == `"οδυσσευς"` == `"οδυσσευσ"`, `"Café"` == `"CAFÉ"`, `"Киев"` == `"КИЕВ"`).

use unicode_normalization::UnicodeNormalization as _;

/// Fold `input` to its canonical Unicode `toNFKC_Casefold` representation (`UAX #15` /
/// `CaseFolding` `C + F` mappings with `Default_Ignorable_Code_Point` deletion and NFKC
/// normalization).
#[must_use]
pub fn unicode_casefold(input: &str) -> String {
    let mut folded = String::with_capacity(input.len());
    for ch in input.nfkc() {
        if is_default_ignorable(ch) {
            continue;
        }
        push_casefold_char(ch, &mut folded);
    }
    folded
        .nfkc()
        .filter(|&ch| !is_default_ignorable(ch))
        .collect()
}

/// Unicode `Default_Ignorable_Code_Point` ranges (`DerivedCoreProperties.txt`, Unicode 16.0)
/// removed by `toNFKC_Casefold(X)` so invisible variation selectors and format controls
/// (such as Mongolian `U+180B..=U+180F` or zero-width joiners) cannot split casefolded keys.
fn is_default_ignorable(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFF8}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

fn push_casefold_char(ch: char, out: &mut String) {
    match ch {
        // Cherokee: Unicode CaseFolding maps lowercase Cherokee to the uppercase block.
        '\u{13A0}'..='\u{13F5}' => out.push(ch),
        '\u{13F8}'..='\u{13FD}' => {
            if let Some(mapped) = char::from_u32(u32::from(ch) - 8) {
                out.push(mapped);
            }
        }
        '\u{AB70}'..='\u{ABBF}' => {
            if let Some(mapped) = char::from_u32(u32::from(ch) - 0xAB70 + 0x13A0) {
                out.push(mapped);
            }
        }
        // Full Unicode CaseFolding (C + F) entries that differ from `char::to_lowercase`
        // after NFKC normalization.
        '\u{00DF}' | '\u{1E9E}' => out.push_str("ss"),
        '\u{0345}' => out.push('\u{03B9}'),
        '\u{03C2}' => out.push('\u{03C3}'),
        '\u{1C80}' => out.push('\u{0432}'),
        '\u{1C81}' => out.push('\u{0434}'),
        '\u{1C82}' => out.push('\u{043E}'),
        '\u{1C83}' => out.push('\u{0441}'),
        '\u{1C84}' | '\u{1C85}' => out.push('\u{0442}'),
        '\u{1C86}' => out.push('\u{044A}'),
        '\u{1C87}' => out.push('\u{0463}'),
        '\u{1C88}' => out.push('\u{A64B}'),
        '\u{1F80}' | '\u{1F88}' => out.push_str("\u{1F00}\u{03B9}"),
        '\u{1F81}' | '\u{1F89}' => out.push_str("\u{1F01}\u{03B9}"),
        '\u{1F82}' | '\u{1F8A}' => out.push_str("\u{1F02}\u{03B9}"),
        '\u{1F83}' | '\u{1F8B}' => out.push_str("\u{1F03}\u{03B9}"),
        '\u{1F84}' | '\u{1F8C}' => out.push_str("\u{1F04}\u{03B9}"),
        '\u{1F85}' | '\u{1F8D}' => out.push_str("\u{1F05}\u{03B9}"),
        '\u{1F86}' | '\u{1F8E}' => out.push_str("\u{1F06}\u{03B9}"),
        '\u{1F87}' | '\u{1F8F}' => out.push_str("\u{1F07}\u{03B9}"),
        '\u{1F90}' | '\u{1F98}' => out.push_str("\u{1F20}\u{03B9}"),
        '\u{1F91}' | '\u{1F99}' => out.push_str("\u{1F21}\u{03B9}"),
        '\u{1F92}' | '\u{1F9A}' => out.push_str("\u{1F22}\u{03B9}"),
        '\u{1F93}' | '\u{1F9B}' => out.push_str("\u{1F23}\u{03B9}"),
        '\u{1F94}' | '\u{1F9C}' => out.push_str("\u{1F24}\u{03B9}"),
        '\u{1F95}' | '\u{1F9D}' => out.push_str("\u{1F25}\u{03B9}"),
        '\u{1F96}' | '\u{1F9E}' => out.push_str("\u{1F26}\u{03B9}"),
        '\u{1F97}' | '\u{1F9F}' => out.push_str("\u{1F27}\u{03B9}"),
        '\u{1FA0}' | '\u{1FA8}' => out.push_str("\u{1F60}\u{03B9}"),
        '\u{1FA1}' | '\u{1FA9}' => out.push_str("\u{1F61}\u{03B9}"),
        '\u{1FA2}' | '\u{1FAA}' => out.push_str("\u{1F62}\u{03B9}"),
        '\u{1FA3}' | '\u{1FAB}' => out.push_str("\u{1F63}\u{03B9}"),
        '\u{1FA4}' | '\u{1FAC}' => out.push_str("\u{1F64}\u{03B9}"),
        '\u{1FA5}' | '\u{1FAD}' => out.push_str("\u{1F65}\u{03B9}"),
        '\u{1FA6}' | '\u{1FAE}' => out.push_str("\u{1F66}\u{03B9}"),
        '\u{1FA7}' | '\u{1FAF}' => out.push_str("\u{1F67}\u{03B9}"),
        '\u{1FB2}' => out.push_str("\u{1F70}\u{03B9}"),
        '\u{1FB3}' | '\u{1FBC}' => out.push_str("\u{03B1}\u{03B9}"),
        '\u{1FB4}' => out.push_str("\u{03AC}\u{03B9}"),
        '\u{1FB7}' => out.push_str("\u{1FB6}\u{03B9}"),
        '\u{1FC2}' => out.push_str("\u{1F74}\u{03B9}"),
        '\u{1FC3}' | '\u{1FCC}' => out.push_str("\u{03B7}\u{03B9}"),
        '\u{1FC4}' => out.push_str("\u{03AE}\u{03B9}"),
        '\u{1FC7}' => out.push_str("\u{1FC6}\u{03B9}"),
        '\u{1FF2}' => out.push_str("\u{1F7C}\u{03B9}"),
        '\u{1FF3}' | '\u{1FFC}' => out.push_str("\u{03C9}\u{03B9}"),
        '\u{1FF4}' => out.push_str("\u{03CE}\u{03B9}"),
        '\u{1FF7}' => out.push_str("\u{1FF6}\u{03B9}"),
        other => {
            for lower in other.to_lowercase() {
                out.push(lower);
            }
        }
    }
}
