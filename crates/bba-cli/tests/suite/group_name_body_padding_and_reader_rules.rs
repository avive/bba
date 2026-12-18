//! A group's private name body and rules (design doc 16 §1.2, §2.3): every body is exactly 128
//! bytes so its ciphertext never shows the name's length; a reader takes the first line and drops
//! trailing spaces, so an unpadded body from an older `hgy doc put` reads the same; names are one
//! line of 1 to 64 bytes after NFKC.

use bba_cli::group_name::{
    DecodedGroupName, GROUP_NAME_BODY_BYTES, MAX_GROUP_NAME_BYTES, decode_group_name_body,
    encode_group_name_body, is_reserved_doc_name, validate_group_name,
};

#[test]
fn group_name_body_padding_and_reader_rules() {
    // A set name and "no name" both encode to exactly 128 bytes and round-trip.
    let named = encode_group_name_body(Some("Rome trip"));
    assert_eq!(named.len(), GROUP_NAME_BODY_BYTES);
    assert!(named.starts_with("Rome trip\n"));
    assert!(named["Rome trip\n".len()..].bytes().all(|b| b == b' '));
    assert_eq!(
        decode_group_name_body(&named),
        DecodedGroupName::Set("Rome trip".to_string())
    );
    let unnamed = encode_group_name_body(None);
    assert_eq!(unnamed.len(), GROUP_NAME_BODY_BYTES);
    assert_eq!(decode_group_name_body(&unnamed), DecodedGroupName::None);

    // The longest name still fits the fixed body.
    let longest = "a".repeat(MAX_GROUP_NAME_BYTES);
    assert_eq!(
        encode_group_name_body(Some(&longest)).len(),
        GROUP_NAME_BODY_BYTES
    );

    // An unpadded body (an older `hgy doc put`) reads the same; a body with more lines reads only
    // its first line; trailing spaces are dropped; an empty first line means no name.
    assert_eq!(
        decode_group_name_body("Rome trip"),
        DecodedGroupName::Set("Rome trip".to_string())
    );
    assert_eq!(
        decode_group_name_body("Rome trip   \nsecond line\nthird"),
        DecodedGroupName::Set("Rome trip".to_string())
    );
    assert_eq!(
        decode_group_name_body("\nnot a name"),
        DecodedGroupName::None
    );
    assert_eq!(decode_group_name_body(""), DecodedGroupName::None);
    // A first line over the limit, or with a control character, is unreadable.
    assert_eq!(
        decode_group_name_body(&"b".repeat(MAX_GROUP_NAME_BYTES + 1)),
        DecodedGroupName::Unreadable
    );
    assert_eq!(
        decode_group_name_body("tab\there"),
        DecodedGroupName::Unreadable
    );

    // 64 bytes after NFKC pass; 65 fail with the byte count named. NFKC folds fullwidth letters
    // to ASCII before the count.
    assert_eq!(
        validate_group_name(&"x".repeat(64)).unwrap(),
        "x".repeat(64)
    );
    let too_long = validate_group_name(&"x".repeat(65)).unwrap_err();
    assert_eq!(too_long.body.hint.as_deref(), Some("group_name_too_long"));
    assert!(
        too_long.body.message.contains("65"),
        "{}",
        too_long.body.message
    );
    let fullwidth = "\u{FF41}".repeat(64);
    assert_eq!(validate_group_name(&fullwidth).unwrap(), "a".repeat(64));

    // Trimmed, and refused when empty, multi-line or carrying a control character.
    assert_eq!(validate_group_name("  Rome trip  ").unwrap(), "Rome trip");
    for (raw, hint) in [
        ("", "group_name_empty"),
        ("   ", "group_name_empty"),
        ("line one\nline two", "group_name_multiline"),
        ("line one\rline two", "group_name_multiline"),
        ("bell\u{7}", "group_name_multiline"),
        ("next\u{85}line", "group_name_multiline"),
        ("para\u{2029}graph", "group_name_multiline"),
    ] {
        let err = validate_group_name(raw).unwrap_err();
        assert_eq!(err.body.hint.as_deref(), Some(hint), "{raw:?}");
    }

    // `.hg/…` names are reserved; others aren't.
    assert!(is_reserved_doc_name(".hg/group-name"));
    assert!(is_reserved_doc_name(".hg/anything"));
    assert!(!is_reserved_doc_name("README.md"));
    assert!(!is_reserved_doc_name("hg/notes"));
}
