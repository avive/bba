//! Unit tests for RFC 9110 §5.6.7 IMF-fixdate HTTP `Date` response header parsing in
//! `hgy::client` (`parse_imf_fixdate_ms` and `parse_http_date_header_ms`).

use bba_cli::client::{
    HTTP_DATE_TRUNCATION_SLACK_MS, LARGE_CLOCK_SKEW_WARN_MS, ServerClockAnchor,
    parse_http_date_header_ms, parse_imf_fixdate_ms, warn_if_large_clock_skew,
};
use http::HeaderMap;
use http::header::{DATE, HeaderValue};

#[test]
fn http_date_header_imf_fixdate_parsing_and_rejection_matrix() {
    // Unix epoch origin.
    assert_eq!(
        parse_imf_fixdate_ms("Thu, 01 Jan 1970 00:00:00 GMT"),
        Some(0)
    );
    // Known reference timestamp: Mon, 14 Dec 2026 23:20:00 GMT.
    // 2026-12-14 is 20801 days after 1970-01-01; 20801 * 86400 + 23 * 3600 + 20 * 60 = 1_797_290_400.
    assert_eq!(
        parse_imf_fixdate_ms("Mon, 14 Dec 2026 23:20:00 GMT"),
        Some(1_797_290_400_000)
    );
    // Case-insensitive day/month/zone + UTC alias + single-digit day + leap second clamped to 59.
    assert_eq!(
        parse_imf_fixdate_ms("  mon, 14 dec 2026 23:59:60 utc  "),
        parse_imf_fixdate_ms("Mon, 14 Dec 2026 23:59:59 GMT")
    );
    assert_eq!(
        parse_imf_fixdate_ms("Fri, 6 Nov 1994 08:49:37 GMT"),
        Some(784_111_777_000)
    );
    // Optional missing day-name prefix still parses when remaining fields are valid.
    assert_eq!(
        parse_imf_fixdate_ms("01 Jan 1970 00:00:01 GMT"),
        Some(1_000)
    );
    // Leap-year boundaries: 2000 (divisible by 400 -> leap), 2024 (leap), 2026 (non-leap), 2100 (non-leap).
    assert!(parse_imf_fixdate_ms("Tue, 29 Feb 2000 12:00:00 GMT").is_some());
    assert!(parse_imf_fixdate_ms("Thu, 29 Feb 2024 12:00:00 GMT").is_some());
    assert_eq!(parse_imf_fixdate_ms("Sun, 29 Feb 2026 12:00:00 GMT"), None);
    assert_eq!(parse_imf_fixdate_ms("Mon, 29 Feb 2100 12:00:00 GMT"), None);

    // Malformed / out-of-range inputs must all return `None` (clean local-clock fallback).
    for bad in [
        "",
        "not a date",
        "Garbage, 14 Dec 2026 23:20:00 GMT",
        "Mon, 14, Dec 2026 23:20:00 GMT",
        "Mon, +14 Dec 2026 23:20:00 GMT",
        "Mon, 14 Dec +2026 23:20:00 GMT",
        "Mon, 14 Dec 2026 +1:20:00 GMT",
        "Mon, 14 Dec 2026 1:20:00 GMT",
        "Mon, 14 Dec 2026 23:2:00 GMT",
        "Mon, 14 Dec 2026 23:20:0 GMT",
        "Mon, 00 Dec 2026 23:20:00 GMT",
        "Mon, 32 Dec 2026 23:20:00 GMT",
        "Mon, 31 Apr 2026 23:20:00 GMT",
        "Mon, 14 Foo 2026 23:20:00 GMT",
        "Mon, 14 Dec 1969 23:59:59 GMT",
        "Mon, 14 Dec 26 23:20:00 GMT",
        "Mon, 14 Dec 2026 24:00:00 GMT",
        "Mon, 14 Dec 2026 23:60:00 GMT",
        "Mon, 14 Dec 2026 23:20:61 GMT",
        "Mon, 14 Dec 2026 23:20:00 PST",
        "Mon, 14 Dec 2026 23:20:00 GMT extra",
        "Mon, 14 Dec 2026 23:20:00:00 GMT",
    ] {
        assert_eq!(
            parse_imf_fixdate_ms(bad),
            None,
            "malformed HTTP Date {bad:?} must return None"
        );
    }

    // HeaderMap extraction: missing, malformed, and valid `Date` header.
    let mut headers = HeaderMap::new();
    assert_eq!(parse_http_date_header_ms(&headers), None);
    headers.insert(DATE, HeaderValue::from_static("bogus"));
    assert_eq!(parse_http_date_header_ms(&headers), None);
    headers.insert(
        DATE,
        HeaderValue::from_static("Mon, 14 Dec 2026 23:20:00 GMT"),
    );
    assert_eq!(
        parse_http_date_header_ms(&headers),
        Some(1_797_290_400_000)
    );
    let anchor = ServerClockAnchor::from_headers(&headers).expect("anchor from Date header");
    assert_eq!(anchor.base_date_ms(), 1_797_290_400_000);
    assert!(anchor.now_ms() >= 1_797_290_400_000);
    assert_eq!(HTTP_DATE_TRUNCATION_SLACK_MS, 999);
    assert_eq!(LARGE_CLOCK_SKEW_WARN_MS, 60_000);

    // One-time skew warning flips `warned` only when |local - server| > 60 s.
    let mut warned = false;
    warn_if_large_clock_skew("test: ", 1_000_000, 1_060_000, &mut warned);
    assert!(!warned, "exactly 60 s skew must not trigger large-skew warning");
    warn_if_large_clock_skew("test: ", 1_000_000, 1_060_001, &mut warned);
    assert!(warned, "> 60 s skew must flip warned once");
}
