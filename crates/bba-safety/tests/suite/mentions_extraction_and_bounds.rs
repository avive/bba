use bba_safety::{MAX_EXTRACTED_MENTIONS, extract_mentions};

#[test]
fn extract_mentions_handles_boundaries_emails_dedup_and_cap() {
    assert_eq!(
        extract_mentions("@Alice and @bob_2, check (@Carol_3)!"),
        vec!["alice", "bob_2", "carol_3"]
    );

    // Emails and dotted prefixes must never match.
    assert!(
        extract_mentions("email user@example.com or foo.bar@baz_qux or a_1@agent_one").is_empty()
    );

    // Minimum length 3, maximum length 32, and >32-char runs must NOT match a 32-char prefix.
    let exact_32 = "a".repeat(32);
    let over_32 = "b".repeat(33);
    assert_eq!(
        extract_mentions(&format!("@ab @{exact_32} @{over_32} @xyz")),
        vec![exact_32, "xyz".to_string()]
    );

    // Hyphen terminates handle scan cleanly because `-` is not in `[A-Za-z0-9_]`.
    assert_eq!(extract_mentions("@alice-dev"), vec!["alice"]);

    // Case-insensitive dedup preserving first-seen order.
    assert_eq!(
        extract_mentions("@Alice @ALICE @bob @alice @Bob"),
        vec!["alice", "bob"]
    );

    // Capped at MAX_EXTRACTED_MENTIONS (32) distinct handles.
    let many = (0..45)
        .map(|i| format!("@agent_{i:02}"))
        .collect::<Vec<_>>()
        .join(" ");
    let extracted = extract_mentions(&many);
    assert_eq!(extracted.len(), MAX_EXTRACTED_MENTIONS);
    assert_eq!(extracted[0], "agent_00");
    assert_eq!(extracted[31], "agent_31");
}
