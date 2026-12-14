//! Regression and boundary tests for `bba_safety::scan_outbound_dlp`:
//! - Base64-embedded AWS (`AKIA`/`ASIA`) and Google (`AIza`) runs (including ML-DSA-87 sparse
//!   zero-padded tail shapes like `...AKIAAAAAAAAAAAAAAAAA...` and `==` padding) must not trigger
//!   false positives.
//! - Standalone, quoted, space/`=`-preceded, and URL-host (`://`) AWS keys (exact 20 chars),
//!   Google API keys (exact 39 chars), GitHub tokens, and length-gated prefixes stay blocked.

use bba_safety::{SafetyError, scan_outbound_dlp};

#[test]
fn dlp_requires_token_boundaries_for_aws_google_and_base64_shapes() {
    // 1. Exact failing ML-DSA-87 base64 signature tail shapes and base64-embedded AWS runs: no hit.
    let base64_aws_non_matches = [
        // Exact sparse-hint + zero-padding tail pattern seen in ML-DSA-87 signatures.
        "m7Q9x2pL+v8/AKIAAAAAAAAAAAAAAAAAAAA==",
        "AAAAAKIAAAAAAAAAAAAAAAAAAAAA==",
        "9f+AKIAAAAAAAAAAAAAAAAA/bcde",
        "9f/ASIA0000000000000000+bcde",
        // Trailing base64 padding (`=` / `==`) or base64/alphanumeric continuation.
        "AKIAAAAAAAAAAAAAAAAA==",
        "AKIAAAAAAAAAAAAAAAAA=",
        "ASIAIOSFODNN7EXAMPLE==",
        "AKIAIOSFODNN7EXAMPLEa",
        "AKIAIOSFODNN7EXAMPLE1",
        "AKIAIOSFODNN7EXAMPLE+",
        "AKIAIOSFODNN7EXAMPLE/",
        // Leading base64/alphanumeric continuation (including non-scheme `/`).
        "aAKIAIOSFODNN7EXAMPLE",
        "9AKIAIOSFODNN7EXAMPLE",
        "+AKIAIOSFODNN7EXAMPLE",
        "abc/AKIAIOSFODNN7EXAMPLE",
        "/AKIAIOSFODNN7EXAMPLE",
        // Wrong lengths (AWS access key IDs are exact 20 chars: 4 prefix + 16 [A-Z0-9]).
        "AKIA123456789012",
        "AKIA123456789012345",
        "AKIA12345678901234567",
        "ASIA123456789012",
        "ASIA12345678901234567",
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
        "AAAAAIzaSyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQeAAAA",
        "x/AIzaSyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQe",
        "+AIzaSyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQe",
        "AIzaSyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQe==",
        "AIzaSyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQe=",
        "AIzaSyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQe+",
        "AIzaSyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQe/",
        "AIzaSyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQeX",
        "AIza0123456789abcdef0123456789abcde",
        "AIzaSyShortMention",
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
        "AKIAIOSFODNN7EXAMPLE",
        "ASIAIOSFODNN7EXAMPLE",
        "\"AKIAIOSFODNN7EXAMPLE\"",
        "'ASIAIOSFODNN7EXAMPLE'",
        "leaked AKIAIOSFODNN7EXAMPLE here",
        "AWS_ACCESS_KEY_ID=AKIAIOSFODNN7EXAMPLE",
        "https://example.test/?aws=ASIAIOSFODNN7EXAMPLE&ok=1",
        "https://AKIAIOSFODNN7EXAMPLE.evil.example",
        "m7Q9x2pL+v8/AKIAAAAAAAAAAAAAAAAAAAA== and real AKIAIOSFODNN7EXAMPLE",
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
        "AIzaSyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe",
        "AIza0123456789abcdef0123456789abcdef123",
        "\"AIzaSyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe\"",
        "google key AIzaSyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe leaked",
        "GOOGLE_API_KEY=AIzaSyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe",
        "https://example.test/?key=AIzaSyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe&v=1",
        "https://AIzaSyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe.evil.example",
        "AAAAAIzaSyDaGmWKa4JsXZ0HjGw7ISLn13namBGewQeAAAA real=AIzaSyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe",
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
        "ghp_1234567890abcdefghijklmnopqrstuvwxyz",
        "GITHUB_TOKEN=ghp_1234567890abcdefghijklmnopqrstuvwxyz",
        "OPENAI_API_KEY=sk-1234567890abcdefghijklmnop",
        "\"sk-1234567890abcdefghijklmnop\"",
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
