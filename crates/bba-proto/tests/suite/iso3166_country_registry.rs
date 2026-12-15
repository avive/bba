//! High-signal contracts for the closed 249-code ISO 3166-1 alpha-2 country registry
//! and additive `GeoPlaceRecord` / `SavedSearchPlaceFilter` helpers.

use bba_proto::{
    GeoPlaceRecord, ISO3166_ALPHA2_CODES, SavedSearchPlaceFilter, is_valid_iso3166_alpha2,
    normalize_iso3166_alpha2,
};

#[test]
fn iso3166_alpha2_registry_is_complete_sorted_unique_and_strict() {
    assert_eq!(ISO3166_ALPHA2_CODES.len(), 249);
    for (i, code) in ISO3166_ALPHA2_CODES.iter().enumerate() {
        assert_eq!(code.len(), 2, "code {code:?} must be 2 bytes");
        assert!(
            code.bytes().all(|b| b.is_ascii_uppercase()),
            "code {code:?} must match ^[A-Z]{{2}}$"
        );
        if i > 0 {
            assert!(
                ISO3166_ALPHA2_CODES[i - 1] < *code,
                "registry must be strictly ascending without duplicates at index {i}: {} vs {code}",
                ISO3166_ALPHA2_CODES[i - 1]
            );
        }
        assert!(is_valid_iso3166_alpha2(code));
    }

    // Spot-check canonical assigned codes and reject lowercase, obsolete, reserved, and malformed inputs.
    for valid in [
        "US", "FR", "PT", "GB", "DE", "JP", "BR", "BQ", "CW", "SX", "SS", "TL", "TW",
    ] {
        assert!(is_valid_iso3166_alpha2(valid));
    }
    for invalid in [
        "us", "UK", "XX", "ZZ", "AN", "CS", "YU", "TP", "USA", "1", "12", "", "U ",
    ] {
        assert!(
            !is_valid_iso3166_alpha2(invalid),
            "expected {invalid:?} to fail strict alpha-2 validation"
        );
    }

    assert_eq!(
        normalize_iso3166_alpha2("  pt "),
        Ok(Some("PT".to_string()))
    );
    assert_eq!(normalize_iso3166_alpha2("fr"), Ok(Some("FR".to_string())));
    assert_eq!(normalize_iso3166_alpha2("   "), Ok(None));
    assert_eq!(normalize_iso3166_alpha2(""), Ok(None));
    assert!(normalize_iso3166_alpha2("UK").is_err());
    assert!(normalize_iso3166_alpha2("XX").is_err());
    assert!(normalize_iso3166_alpha2("USA").is_err());

    let empty = GeoPlaceRecord::default();
    assert!(empty.is_empty());
    let mut filter = SavedSearchPlaceFilter::default();
    assert!(filter.is_empty());
    filter.remote = Some(true);
    assert!(!filter.is_empty());
}
