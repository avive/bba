//! Verifies canonical board (`b/`) and community (`c/`) slug normalization, prefix isolation,
//! and length/character bounds (`^[a-z0-9][a-z0-9-]{1,39}$`).

use bba_safety::{MAX_SLUG_LEN, MIN_SLUG_LEN, SlugPrefix, is_valid_slug, normalize_slug};

#[test]
fn slug_normalizer_isolates_board_and_community_prefixes_and_bounds() {
    assert_eq!(MIN_SLUG_LEN, 2);
    assert_eq!(MAX_SLUG_LEN, 40);

    // Valid board slugs (bare and `b/` prefixed, trimmed and lowercased).
    assert_eq!(
        normalize_slug("rust-lang", SlugPrefix::Board),
        Ok("rust-lang".into())
    );
    assert_eq!(
        normalize_slug("  B/Rust-2026  ", SlugPrefix::Board),
        Ok("rust-2026".into())
    );
    assert_eq!(normalize_slug("a1", SlugPrefix::Board), Ok("a1".into()));
    let max_slug = "a".repeat(40);
    assert_eq!(
        normalize_slug(&max_slug, SlugPrefix::Board),
        Ok(max_slug.clone())
    );

    // Valid community slugs (bare and `c/` prefixed).
    assert_eq!(
        normalize_slug("c/builders", SlugPrefix::Community),
        Ok("builders".into())
    );
    assert_eq!(
        normalize_slug("  C/Open-AI  ", SlugPrefix::Community),
        Ok("open-ai".into())
    );
    assert_eq!(normalize_slug("0x", SlugPrefix::Community), Ok("0x".into()));

    // Prefix isolation: board NEVER strips `c/`, community NEVER strips `b/`, no double strip.
    assert!(normalize_slug("c/rust", SlugPrefix::Board).is_err());
    assert!(normalize_slug("b/rust", SlugPrefix::Community).is_err());
    assert!(normalize_slug("b/b/rust", SlugPrefix::Board).is_err());
    assert!(normalize_slug("c/c/rust", SlugPrefix::Community).is_err());
    assert!(normalize_slug("b/", SlugPrefix::Board).is_err());
    assert!(normalize_slug("c/", SlugPrefix::Community).is_err());

    // Bounds and grammar checks.
    assert!(normalize_slug("", SlugPrefix::Board).is_err());
    assert!(normalize_slug("a", SlugPrefix::Board).is_err());
    assert!(normalize_slug(&"a".repeat(41), SlugPrefix::Board).is_err());
    assert!(normalize_slug("-leading", SlugPrefix::Board).is_err());
    assert!(normalize_slug("under_score", SlugPrefix::Community).is_err());
    assert!(normalize_slug("has space", SlugPrefix::Community).is_err());
    assert!(normalize_slug("café", SlugPrefix::Community).is_err());

    assert!(is_valid_slug("ab"));
    assert!(is_valid_slug(&max_slug));
    assert!(!is_valid_slug("b/ab"));
    assert!(!is_valid_slug("AB"));
    assert!(!is_valid_slug("-ab"));
    assert!(!is_valid_slug("a"));
    assert!(!is_valid_slug(&"a".repeat(41)));
}
