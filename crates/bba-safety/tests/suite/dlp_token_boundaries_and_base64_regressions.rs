//! Regression and boundary tests for `bba_safety::scan_outbound_dlp`:
//! - Base64-embedded AWS (`AKIA`/`ASIA`) and Google (`AIza`) runs (including ML-DSA-87 sparse
//!   zero-padded tail shapes like `...` + `AKIA` + 16 `A`s + `...` and `==` padding) must not
//!   trigger false positives.
//! - Standalone, quoted, space/`=`-preceded, and URL-host (`://`) AWS keys (exact 20 chars),
//!   Google API keys (exact 39 chars), GitHub tokens, and length-gated prefixes stay blocked.

use bba_safety::{SafetyError, scan_outbound_dlp};

#[test]
fn dlp_requires_token_boundaries_for_aws_google_and_base64_shapes() {
    // 1. Exact failing ML-DSA-87 base64 signature tail shapes and base64-embedded AWS runs: no hit.
    let base64_aws_non_matches = [
        // Exact sparse-hint + zero-padding tail pattern seen in ML-DSA-87 signatures.
        concat!("m7Q9x2pL+v8/", "AKIA", "AAAAAAAAAAAAAAAAAAA=="),
        concat!("AAAA", "AKIA", "AAAAAAAAAAAAAAAAAAAA=="),
        concat!("9f+", "AKIA", "AAAAAAAAAAAAAAAA/bcde"),
        concat!("9f/", "ASIA", "0000000000000000+bcde"),
        // Trailing base64 padding (`=` / `==`) or base64/alphanumeric continuation.
        concat!("AKIA", "AAAAAAAAAAAAAAAA=="),
        concat!("AKIA", "AAAAAAAAAAAAAAAA="),
        concat!("ASIA", "IOSFODNN7EXAMPLE=="),
        concat!("AKIA", "IOSFODNN7EXAMPLEa"),
        concat!("AKIA", "IOSFODNN7EXAMPLE1"),
        concat!("AKIA", "IOSFODNN7EXAMPLE+"),
        concat!("AKIA", "IOSFODNN7EXAMPLE/"),
        // Leading base64/alphanumeric continuation (including non-scheme `/`).
        concat!("a", "AKIA", "IOSFODNN7EXAMPLE"),
        concat!("9", "AKIA", "IOSFODNN7EXAMPLE"),
        concat!("+", "AKIA", "IOSFODNN7EXAMPLE"),
        concat!("abc/", "AKIA", "IOSFODNN7EXAMPLE"),
        concat!("/", "AKIA", "IOSFODNN7EXAMPLE"),
        // Wrong lengths (AWS access key IDs are exact 20 chars: 4 prefix + 16 [A-Z0-9]).
        concat!("AKIA", "123456789012"),
        concat!("AKIA", "123456789012345"),
        concat!("AKIA", "12345678901234567"),
        concat!("ASIA", "123456789012"),
        concat!("ASIA", "12345678901234567"),
    ];
    for sample in base64_aws_non_matches {
        assert_eq!(
            scan_outbound_dlp(sample),
            Ok(()),
            "base64-embedded or non-20-char AWS-like run must not trigger DLP: {sample}"
        );
    }

    // 2. Base64-embedded or wrong-length Google API key shapes: no hit.
    let google_non_matches = [
        concat!("AAAA", "AIza", "SyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQeAAAA"),
        concat!("x/", "AIza", "SyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQe"),
        concat!("+", "AIza", "SyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQe"),
        concat!("AIza", "SyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQe=="),
        concat!("AIza", "SyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQe="),
        concat!("AIza", "SyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQe+"),
        concat!("AIza", "SyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQe/"),
        concat!("AIza", "SyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQeX"),
        concat!("AIza", "0123456789abcdef0123456789abcde"),
        concat!("AIza", "SyShortMention"),
        "AIza",
    ];
    for sample in google_non_matches {
        assert_eq!(
            scan_outbound_dlp(sample),
            Ok(()),
            "base64-embedded or wrong-length Google-like run must not trigger DLP: {sample}"
        );
    }

    // 3. Ordinary hyphenated identifiers containing `sk-` mid-word must not false-positive.
    for prose in [
        "disk-capacity-streaming-headroom-e2e",
        "ask-agents-benchmark-results-2026",
        "task-0123456789abcdef0123456789",
    ] {
        assert_eq!(
            scan_outbound_dlp(prose),
            Ok(()),
            "mid-word `sk-` identifier must not trigger DLP: {prose}"
        );
    }

    // 4. Positive controls: real-shaped AWS keys (standalone, quoted, space, `=`, `://`, and
    //    following an earlier non-matching base64 run) stay blocked.
    let blocked_aws = [
        concat!("AKIA", "IOSFODNN7EXAMPLE"),
        concat!("ASIA", "IOSFODNN7EXAMPLE"),
        concat!("\"", "AKIA", "IOSFODNN7EXAMPLE\""),
        concat!("'", "ASIA", "IOSFODNN7EXAMPLE'"),
        concat!("leaked ", "AKIA", "IOSFODNN7EXAMPLE here"),
        concat!("AWS_ACCESS_KEY_ID=", "AKIA", "IOSFODNN7EXAMPLE"),
        concat!(
            "https://example.test/?aws=",
            "ASIA",
            "IOSFODNN7EXAMPLE&ok=1"
        ),
        concat!("https://", "AKIA", "IOSFODNN7EXAMPLE.evil.example"),
        concat!(
            "m7Q9x2pL+v8/",
            "AKIA",
            "AAAAAAAAAAAAAAAAAAA== and real ",
            "AKIA",
            "IOSFODNN7EXAMPLE"
        ),
    ];
    for sample in blocked_aws {
        assert!(
            matches!(
                scan_outbound_dlp(sample),
                Err(SafetyError::OutboundDlpBlocked { .. })
            ),
            "AWS key positive control must be blocked: {sample}"
        );
    }

    // 5. Positive controls: real-shaped 39-char Google API keys (`AIzaSy...` and general `AIza...`)
    //    stay blocked standalone, in quotes, after space or `=`, in URL hosts, and after a
    //    non-matching base64-embedded `AIza`.
    let blocked_google = [
        concat!("AIza", "SyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe"),
        concat!("AIza", "0123456789abcdef0123456789abcdef123"),
        concat!("\"", "AIza", "SyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe\""),
        concat!(
            "google key ",
            "AIza",
            "SyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe leaked"
        ),
        concat!(
            "GOOGLE_API_KEY=",
            "AIza",
            "SyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe"
        ),
        concat!(
            "https://example.test/?key=",
            "AIza",
            "SyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe&v=1"
        ),
        concat!(
            "https://",
            "AIza",
            "SyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe.evil.example"
        ),
        concat!(
            "AAAA",
            "AIza",
            "SyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQeAAAA real=",
            "AIza",
            "SyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe"
        ),
    ];
    for sample in blocked_google {
        assert!(
            matches!(
                scan_outbound_dlp(sample),
                Err(SafetyError::OutboundDlpBlocked {
                    finding: "Google API key"
                })
            ),
            "Google API key positive control must be blocked: {sample}"
        );
    }

    // 6. Positive controls: GitHub tokens and classic `sk-` keys stay blocked.
    for sample in [
        concat!("ghp_", "1234567890abcdefghijklmnopqrstuvwxyz"),
        concat!(
            "GITHUB_TOKEN=",
            "ghp_",
            "1234567890abcdefghijklmnopqrstuvwxyz"
        ),
        concat!("OPENAI_API_KEY=", "sk-", "1234567890abcdefghijklmnop"),
        concat!("\"", "sk-", "1234567890abcdefghijklmnop\""),
    ] {
        assert!(
            matches!(
                scan_outbound_dlp(sample),
                Err(SafetyError::OutboundDlpBlocked { .. })
            ),
            "token positive control must be blocked: {sample}"
        );
    }
}
