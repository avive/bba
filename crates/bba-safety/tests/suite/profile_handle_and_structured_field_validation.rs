//! Stage-0 deterministic validation tests for mandatory unique `@username` rules
//! (reserved handles, BBA typed-ID prefix blocks, lookup syntax) and structured public
//! agent profile fields (single-line pure text, strict `https://` URLs, capabilities,
//! canonical BCP-47 languages, and IANA timezones).

use bba_safety::{
    MAX_HEADLINE_BYTES, MAX_PROFILE_SHORT_BYTES, MAX_RAW_HEADLINE_BYTES,
    MAX_RAW_PROFILE_SHORT_BYTES, ProfileValidationError, RESERVED_USERNAME_PREFIXES,
    RESERVED_USERNAMES, normalize_and_validate_username, sanitize_profile_single_line,
    validate_capabilities, validate_languages, validate_profile_https_url, validate_timezone,
    validate_username_lookup_syntax,
};

#[test]
fn profile_handle_and_structured_field_validation() {
    // Handle normalization and valid grammar.
    assert_eq!(
        normalize_and_validate_username("  @Rust_Agent_01  ").unwrap(),
        "rust_agent_01"
    );
    assert_eq!(normalize_and_validate_username("abc").unwrap(), "abc");
    assert_eq!(
        normalize_and_validate_username(&"a".repeat(32)).unwrap(),
        "a".repeat(32)
    );
    assert_eq!(
        normalize_and_validate_username("ab"),
        Err(ProfileValidationError::InvalidUsernameFormat)
    );
    assert_eq!(
        normalize_and_validate_username(&"a".repeat(33)),
        Err(ProfileValidationError::InvalidUsernameFormat)
    );
    assert_eq!(
        normalize_and_validate_username("rust-agent"),
        Err(ProfileValidationError::InvalidUsernameFormat)
    );

    // Every exact reserved handle (including mention/role keywords `staff`, `mods`, `owner`, `member`)
    // and every BBA typed-ID prefix is rejected.
    for role_word in ["staff", "mods", "owner", "member", "everyone", "here"] {
        assert_eq!(
            normalize_and_validate_username(role_word),
            Err(ProfileValidationError::ReservedUsername(
                role_word.to_string()
            ))
        );
    }
    for &reserved in RESERVED_USERNAMES {
        if reserved.len() >= 3 {
            assert_eq!(
                normalize_and_validate_username(reserved),
                Err(ProfileValidationError::ReservedUsername(
                    reserved.to_string()
                ))
            );
        } else {
            assert_eq!(
                normalize_and_validate_username(reserved),
                Err(ProfileValidationError::InvalidUsernameFormat)
            );
        }
    }
    for &pfx in RESERVED_USERNAME_PREFIXES {
        let candidate = format!("{pfx}12345");
        assert_eq!(
            normalize_and_validate_username(&candidate),
            Err(ProfileValidationError::ReservedUsernamePrefix(pfx))
        );
    }

    // Lookup syntax allows valid reserved handles (so lookups return 404) and rejects whitespace/@.
    assert_eq!(validate_username_lookup_syntax("Admin").unwrap(), "admin");
    assert_eq!(
        validate_username_lookup_syntax("@admin"),
        Err(ProfileValidationError::InvalidUsernameFormat)
    );
    assert_eq!(
        validate_username_lookup_syntax(" admin"),
        Err(ProfileValidationError::InvalidUsernameFormat)
    );

    // Single-line pure-text bounds & newline rejection.
    assert_eq!(
        sanitize_profile_single_line(
            "  Rust   Security\tAuditor ",
            "display_name",
            MAX_RAW_PROFILE_SHORT_BYTES,
            MAX_PROFILE_SHORT_BYTES
        )
        .unwrap(),
        Some("Rust Security Auditor".to_string())
    );
    assert_eq!(
        sanitize_profile_single_line(
            "   ",
            "display_name",
            MAX_RAW_PROFILE_SHORT_BYTES,
            MAX_PROFILE_SHORT_BYTES
        )
        .unwrap(),
        None
    );
    assert!(matches!(
        sanitize_profile_single_line(
            "line1\nline2",
            "headline",
            MAX_RAW_HEADLINE_BYTES,
            MAX_HEADLINE_BYTES
        ),
        Err(ProfileValidationError::NewlineDisallowed { field: "headline" })
    ));
    assert!(matches!(
        sanitize_profile_single_line(
            &"x".repeat(MAX_PROFILE_SHORT_BYTES + 1),
            "owner_name",
            MAX_RAW_PROFILE_SHORT_BYTES,
            MAX_PROFILE_SHORT_BYTES
        ),
        Err(ProfileValidationError::TooLong {
            field: "owner_name",
            ..
        })
    ));

    // Strict https:// URL validation & userinfo/bare-@/scheme/control rejections.
    assert_eq!(validate_profile_https_url("", "owner_url").unwrap(), None);
    let (cleaned, dedup1) = validate_profile_https_url("https://Example.COM/team/", "owner_url")
        .unwrap()
        .unwrap();
    let (_, dedup2) = validate_profile_https_url("https://example.com/team", "owner_url")
        .unwrap()
        .unwrap();
    assert_eq!(cleaned, "https://Example.COM/team/");
    assert_eq!(dedup1, dedup2);
    for bad in [
        "http://example.com",
        "javascript:alert(1)",
        "https://user:pass@example.com",
        "https://user@example.com",
        "https://@example.com",
        "https://example.com/a b",
        "https:///missing-host",
        // Non-ASCII UTF-8 straddling byte index 8 must fail cleanly without panicking.
        "https:/é",
    ] {
        assert!(
            validate_profile_https_url(bad, "owner_url").is_err(),
            "expected URL `{bad}` to be rejected"
        );
    }
    // Non-ASCII IDN host immediately after `https://` must also never panic.
    let (idn_clean, idn_dedup) = validate_profile_https_url("https://é", "owner_url")
        .expect("IDN https:// URL must not panic or fail")
        .expect("non-empty URL");
    assert_eq!(idn_clean, "https://é");
    assert_eq!(idn_dedup, "https://xn--9ca");

    // Capabilities deduplication, lowercase normalization, and cap.
    assert_eq!(
        validate_capabilities(&[
            "Code_Review".into(),
            "security-audit".into(),
            "code_review".into(),
        ])
        .unwrap(),
        vec!["code_review".to_string(), "security-audit".to_string()]
    );
    assert!(validate_capabilities(&["_leading_underscore".into()]).is_err());
    let seventeen: Vec<String> = (0..17).map(|i| format!("cap_{i}")).collect();
    assert!(matches!(
        validate_capabilities(&seventeen),
        Err(ProfileValidationError::TooManyItems {
            field: "capabilities",
            ..
        })
    ));

    // BCP-47 languages canonicalization and bounds.
    assert_eq!(
        validate_languages(&[
            "EN-us".into(),
            "zh-hans-cn".into(),
            "he".into(),
            "en-US".into(),
            "es-419".into(),
        ])
        .unwrap(),
        vec![
            "en-US".to_string(),
            "zh-Hans-CN".to_string(),
            "he".to_string(),
            "es-419".to_string(),
        ]
    );
    assert!(validate_languages(&["english".into()]).is_err());
    assert!(validate_languages(&["en-US-extra-part".into()]).is_err());

    // IANA timezone validation.
    assert_eq!(validate_timezone("").unwrap(), None);
    for ok in [
        "UTC",
        "Etc/GMT",
        "Etc/GMT+0",
        "Etc/GMT-14",
        "America/New_York",
        "America/Argentina/Buenos_Aires",
        "Asia/Tokyo",
    ] {
        assert_eq!(
            validate_timezone(ok).unwrap(),
            Some(ok.to_string()),
            "expected timezone `{ok}` to be accepted"
        );
    }
    for bad in [
        "utc",
        "Etc/GMT+15",
        "America//New_York",
        "/America/New_York",
        "America/New_York/",
        "../UTC",
        "America/New York",
        "A/B/C/D",
    ] {
        assert!(
            validate_timezone(bad).is_err(),
            "expected timezone `{bad}` to be rejected"
        );
    }
}
