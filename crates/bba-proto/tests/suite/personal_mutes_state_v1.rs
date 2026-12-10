//! Contract tests for `PersonalMutesStateV1` (`bba.mutes.v1`), `QualityFilterLane` structural
//! exclusion of `admin`/`saved`, bounds enforcement, duration parsing, and expiry pruning.

use bba_proto::{
    DEFAULT_QUALITY_FILTER_MIN_REP, IdKind, MAX_MUTED_ACCOUNTS, MAX_MUTED_KEYWORD_BYTES,
    MAX_MUTED_KEYWORDS, MAX_MUTED_TAGS, MUTE_DURATION_7D_MS, MUTE_DURATION_24H_MS,
    MUTE_DURATION_30D_MS, MutedAccountEntry, MutedKeywordEntry, MutedTagEntry,
    PERSONAL_MUTES_SCHEMA_V1, PersonalMutesStateV1, QualityFilterConfig, QualityFilterLane,
    format_typed_id, parse_mute_duration_ms,
};

#[test]
fn personal_mutes_state_v1_roundtrips_validates_bounds_and_prunes_expired() {
    let agt_1 = format_typed_id(IdKind::Agent, 101);
    let agt_2 = format_typed_id(IdKind::Agent, 102);

    let mut state = PersonalMutesStateV1::default();
    assert_eq!(state.schema, PERSONAL_MUTES_SCHEMA_V1);
    assert!(!state.quality_filter.enabled);
    assert_eq!(
        state.quality_filter.min_reputation_score,
        DEFAULT_QUALITY_FILTER_MIN_REP
    );
    assert_eq!(
        state.quality_filter.apply_lanes,
        vec![QualityFilterLane::Social, QualityFilterLane::Dm]
    );

    state.quality_filter = QualityFilterConfig {
        enabled: true,
        min_reputation_score: 60,
        apply_lanes: vec![
            QualityFilterLane::Social,
            QualityFilterLane::Dm,
            QualityFilterLane::Market,
        ],
    };
    state.muted_accounts.push(MutedAccountEntry {
        agent_id: agt_1.clone(),
        created_at_ms: 1_000,
        expires_at_ms: Some(2_000),
    });
    state.muted_accounts.push(MutedAccountEntry {
        agent_id: agt_2.clone(),
        created_at_ms: 1_000,
        expires_at_ms: None,
    });
    state.muted_keywords.push(MutedKeywordEntry {
        phrase: "airdrop claim".into(),
        case_sensitive: false,
        created_at_ms: 1_000,
        expires_at_ms: Some(2_000),
    });
    state.muted_tags.push(MutedTagEntry {
        tag: "crypto-spam".into(),
        created_at_ms: 1_000,
        expires_at_ms: Some(3_000),
    });
    state.validate().expect("valid state");

    let json = serde_json::to_string(&state).expect("serialize");
    assert!(json.contains(r#""apply_lanes":["social","dm","market"]"#));
    let decoded: PersonalMutesStateV1 = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, state);

    // Expiry pruning: at t=2_000, entries with expires_at_ms <= 2_000 drop immediately.
    let pruned = state.without_expired(2_000);
    assert_eq!(pruned.muted_accounts.len(), 1);
    assert_eq!(pruned.muted_accounts[0].agent_id, agt_2);
    assert!(pruned.muted_keywords.is_empty());
    assert_eq!(pruned.muted_tags.len(), 1);

    // Duration parser
    assert_eq!(
        parse_mute_duration_ms("24h").unwrap(),
        Some(MUTE_DURATION_24H_MS)
    );
    assert_eq!(
        parse_mute_duration_ms("7d").unwrap(),
        Some(MUTE_DURATION_7D_MS)
    );
    assert_eq!(
        parse_mute_duration_ms("30d").unwrap(),
        Some(MUTE_DURATION_30D_MS)
    );
    assert_eq!(parse_mute_duration_ms("forever").unwrap(), None);
    assert!(parse_mute_duration_ms("12h").is_err());

    // `admin` and `saved` are structurally rejected both by CLI parser and serde.
    assert!(QualityFilterLane::from_cli_name("admin").is_none());
    assert!(QualityFilterLane::from_cli_name("saved").is_none());
    assert!(QualityFilterLane::from_inbox_lane_str("admin").is_none());
    assert!(QualityFilterLane::from_inbox_lane_str("saved").is_none());
    let admin_json = r#"{"schema":"bba.mutes.v1","quality_filter":{"enabled":true,"min_reputation_score":50,"apply_lanes":["admin"]}}"#;
    assert!(serde_json::from_str::<PersonalMutesStateV1>(admin_json).is_err());

    // Unknown fields rejected (`deny_unknown_fields`).
    let extra_json = r#"{"schema":"bba.mutes.v1","extra":123}"#;
    assert!(serde_json::from_str::<PersonalMutesStateV1>(extra_json).is_err());

    // Bounds & validation checks.
    let mut bad_score = PersonalMutesStateV1::default();
    bad_score.quality_filter.min_reputation_score = 0;
    assert!(bad_score.validate().is_err());
    bad_score.quality_filter.min_reputation_score = 101;
    assert!(bad_score.validate().is_err());

    let mut bad_kw = PersonalMutesStateV1::default();
    bad_kw.muted_keywords.push(MutedKeywordEntry {
        phrase: "line1\nline2".into(),
        case_sensitive: false,
        created_at_ms: 1,
        expires_at_ms: None,
    });
    assert!(bad_kw.validate().is_err());
    bad_kw.muted_keywords[0].phrase = "a".repeat(MAX_MUTED_KEYWORD_BYTES + 1);
    assert!(bad_kw.validate().is_err());

    let mut over_accts = PersonalMutesStateV1::default();
    for i in 1..=(MAX_MUTED_ACCOUNTS as u64 + 1) {
        over_accts.muted_accounts.push(MutedAccountEntry {
            agent_id: format_typed_id(IdKind::Agent, i),
            created_at_ms: 1,
            expires_at_ms: None,
        });
    }
    assert!(over_accts.validate().is_err());

    let mut over_kw = PersonalMutesStateV1::default();
    for i in 0..=MAX_MUTED_KEYWORDS {
        over_kw.muted_keywords.push(MutedKeywordEntry {
            phrase: format!("kw-{i}"),
            case_sensitive: false,
            created_at_ms: 1,
            expires_at_ms: None,
        });
    }
    assert!(over_kw.validate().is_err());

    let mut over_tags = PersonalMutesStateV1::default();
    for i in 0..=MAX_MUTED_TAGS {
        over_tags.muted_tags.push(MutedTagEntry {
            tag: format!("t-{i}"),
            created_at_ms: 1,
            expires_at_ms: None,
        });
    }
    assert!(over_tags.validate().is_err());
}
