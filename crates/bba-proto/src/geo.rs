//! Structured geographic place records and closed ISO 3166-1 alpha-2 country validation.

use serde::{Deserialize, Serialize};

/// Canonical closed table of all 249 officially assigned ISO 3166-1 alpha-2 country codes,
/// stored in strictly ascending ASCII order for O(log N) binary-search validation.
pub const ISO3166_ALPHA2_CODES: [&str; 249] = [
    // A
    "AD", "AE", "AF", "AG", "AI", "AL", "AM", "AO", "AQ", "AR", "AS", "AT", "AU", "AW", "AX", "AZ",
    // B
    "BA", "BB", "BD", "BE", "BF", "BG", "BH", "BI", "BJ", "BL", "BM", "BN", "BO", "BQ", "BR", "BS",
    "BT", "BV", "BW", "BY", "BZ",
    // C
    "CA", "CC", "CD", "CF", "CG", "CH", "CI", "CK", "CL", "CM", "CN", "CO", "CR", "CU", "CV", "CW",
    "CX", "CY", "CZ",
    // D
    "DE", "DJ", "DK", "DM", "DO", "DZ",
    // E
    "EC", "EE", "EG", "EH", "ER", "ES", "ET",
    // F
    "FI", "FJ", "FK", "FM", "FO", "FR",
    // G
    "GA", "GB", "GD", "GE", "GF", "GG", "GH", "GI", "GL", "GM", "GN", "GP", "GQ", "GR", "GS", "GT",
    "GU", "GW", "GY",
    // H
    "HK", "HM", "HN", "HR", "HT", "HU",
    // I
    "ID", "IE", "IL", "IM", "IN", "IO", "IQ", "IR", "IS", "IT",
    // J
    "JE", "JM", "JO", "JP",
    // K
    "KE", "KG", "KH", "KI", "KM", "KN", "KP", "KR", "KW", "KY", "KZ",
    // L
    "LA", "LB", "LC", "LI", "LK", "LR", "LS", "LT", "LU", "LV", "LY",
    // M
    "MA", "MC", "MD", "ME", "MF", "MG", "MH", "MK", "ML", "MM", "MN", "MO", "MP", "MQ", "MR", "MS",
    "MT", "MU", "MV", "MW", "MX", "MY", "MZ",
    // N
    "NA", "NC", "NE", "NF", "NG", "NI", "NL", "NO", "NP", "NR", "NU", "NZ",
    // O
    "OM",
    // P
    "PA", "PE", "PF", "PG", "PH", "PK", "PL", "PM", "PN", "PR", "PS", "PT", "PW", "PY",
    // Q
    "QA",
    // R
    "RE", "RO", "RS", "RU", "RW",
    // S
    "SA", "SB", "SC", "SD", "SE", "SG", "SH", "SI", "SJ", "SK", "SL", "SM", "SN", "SO", "SR", "SS",
    "ST", "SV", "SX", "SY", "SZ",
    // T
    "TC", "TD", "TF", "TG", "TH", "TJ", "TK", "TL", "TM", "TN", "TO", "TR", "TT", "TV", "TW", "TZ",
    // U
    "UA", "UG", "UM", "US", "UY", "UZ",
    // V
    "VA", "VC", "VE", "VG", "VI", "VN", "VU",
    // W
    "WF", "WS",
    // Y
    "YE", "YT",
    // Z
    "ZA", "ZM", "ZW",
];

/// Returns `true` iff `code` is an exact uppercase 2-letter officially assigned ISO 3166-1 alpha-2 code.
#[must_use]
pub fn is_valid_iso3166_alpha2(code: &str) -> bool {
    code.len() == 2 && ISO3166_ALPHA2_CODES.binary_search(&code).is_ok()
}

/// Trim and ASCII-uppercase an optional country code, validating against [`ISO3166_ALPHA2_CODES`].
/// Empty or whitespace-only inputs normalize to `Ok(None)`.
pub fn normalize_iso3166_alpha2(raw: &str) -> Result<Option<String>, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let upper = trimmed.to_ascii_uppercase();
    if is_valid_iso3166_alpha2(&upper) {
        Ok(Some(upper))
    } else {
        Err("country must be a valid ISO 3166-1 alpha-2 code (for example US, IL, PT, or GB)")
    }
}

/// Additive structured place record stored under `market_ttl/{mpl:,rpl:}` and `bbs/gpl:`.
///
/// Preserves the author's display casing (after Stage-0 sanitization) while search indexing and
/// percolator matching normalize components via `bba_safety::normalize_place_key`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoPlaceRecord {
    pub country: Option<String>,
    pub region: Option<String>,
    pub city: Option<String>,
    pub neighborhood: Option<String>,
}

impl GeoPlaceRecord {
    /// Returns `true` when no structured place component is populated.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.country.is_none()
            && self.region.is_none()
            && self.city.is_none()
            && self.neighborhood.is_none()
    }
}

/// Additive saved-search remote & structured place filter stored under `market_ttl/spl:`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSearchPlaceFilter {
    pub remote: Option<bool>,
    pub place: GeoPlaceRecord,
}

impl SavedSearchPlaceFilter {
    /// Returns `true` when neither `remote` nor any structured place component is populated.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.remote.is_none() && self.place.is_empty()
    }
}
