//! Contract tests for `PersonalMutesStateV1` (`bba.mutes.v1`), `QualityFilterLane` structural
//! exclusion of `admin`/`saved`, bounds enforcement, duration parsing, and expiry pruning.

use bba_proto::{
    DEFAULT_QUALITY_FILTER_MIN_REP, DmArchiveEntry, DmMuteEntry, IdKind, MAX_DM_PREFS,
    MAX_MUTED_ACCOUNTS, MAX_MUTED_KEYWORD_BYTES, MAX_MUTED_KEYWORDS, MAX_MUTED_TAGS,
    MUTE_DURATION_7D_MS, MUTE_DURATION_24H_MS, MUTE_DURATION_30D_MS, MutedAccountEntry,
    MutedKeywordEntry, MutedTagEntry, PERSONAL_DM_PREFS_SCHEMA_V1, PERSONAL_MUTES_SCHEMA_V1,
    PersonalDmPrefsStateV1, PersonalMutesStateV1, QualityFilterConfig, QualityFilterLane,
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
    // Mixed-version compatibility: empty `archived_dms` and `muted_dms` MUST be omitted from
    // `bba.mutes.v1` JSON so older devices using `#[serde(deny_unknown_fields)]` never fail!
    assert!(!json.contains("archived_dms"));
    assert!(!json.contains("muted_dms"));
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

    // `bba.mutes.v1` rejects DM preference fields (`archived_dms` / `muted_dms`) under `deny_unknown_fields`.
    let mutes_with_dm_fields = r#"{"schema":"bba.mutes.v1","archived_dms":{}}"#;
    assert!(serde_json::from_str::<PersonalMutesStateV1>(mutes_with_dm_fields).is_err());

    // Client-side DM archive + discreet DM mute roundtrip in dedicated `PersonalDmPrefsStateV1`
    // (`bba.dm_prefs.v1`), including pruning, prefix checks (`group_id`), caps, and strict unknown-field denial.
    let dm_1 = format_typed_id(IdKind::Dm, 501);
    let dm_2 = format_typed_id(IdKind::Dm, 502);
    let chn_1 = format_typed_id(IdKind::Channel, 701);
    let mut dm_prefs = PersonalDmPrefsStateV1::default();
    assert_eq!(dm_prefs.schema, PERSONAL_DM_PREFS_SCHEMA_V1);
    dm_prefs.archived_dms.insert(
        dm_1.clone(),
        DmArchiveEntry {
            archived_at_ms: 1_500,
            unarchive_on_new_message: true,
        },
    );
    dm_prefs.muted_dms.insert(
        dm_1.clone(),
        DmMuteEntry {
            muted_at_ms: 1_500,
            expires_at_ms: Some(2_000),
            group_id: Some(chn_1.clone()),
        },
    );
    dm_prefs.muted_dms.insert(
        dm_2.clone(),
        DmMuteEntry {
            muted_at_ms: 1_500,
            expires_at_ms: None,
            group_id: None,
        },
    );
    dm_prefs.validate().expect("valid dm prefs");
    let dm_json = serde_json::to_string(&dm_prefs).expect("serialize dm prefs");
    let dm_decoded: PersonalDmPrefsStateV1 =
        serde_json::from_str(&dm_json).expect("decode dm prefs");
    assert_eq!(dm_decoded, dm_prefs);
    let dm_pruned = dm_prefs.without_expired(2_000);
    assert_eq!(dm_pruned.archived_dms.len(), 1);
    assert_eq!(dm_pruned.muted_dms.len(), 1);
    assert!(dm_pruned.muted_dms.contains_key(&dm_2));

    let mut bad_dm_key = PersonalDmPrefsStateV1::default();
    bad_dm_key.archived_dms.insert(
        agt_1.clone(),
        DmArchiveEntry {
            archived_at_ms: 1,
            unarchive_on_new_message: true,
        },
    );
    assert!(bad_dm_key.validate().is_err());

    let mut bad_muted_dm_key = PersonalDmPrefsStateV1::default();
    bad_muted_dm_key.muted_dms.insert(
        agt_1.clone(),
        DmMuteEntry {
            muted_at_ms: 1,
            expires_at_ms: None,
            group_id: None,
        },
    );
    assert!(bad_muted_dm_key.validate().is_err());

    let mut bad_chn_id = PersonalDmPrefsStateV1::default();
    bad_chn_id.muted_dms.insert(
        dm_1.clone(),
        DmMuteEntry {
            muted_at_ms: 1,
            expires_at_ms: None,
            group_id: Some(agt_1),
        },
    );
    assert!(bad_chn_id.validate().is_err());

    let mut over_archived = PersonalDmPrefsStateV1::default();
    for i in 1..=(MAX_DM_PREFS as u64 + 1) {
        over_archived.archived_dms.insert(
            format_typed_id(IdKind::Dm, i),
            DmArchiveEntry {
                archived_at_ms: 1,
                unarchive_on_new_message: true,
            },
        );
    }
    assert!(over_archived.validate().is_err());

    let mut over_muted_dms = PersonalDmPrefsStateV1::default();
    for i in 1..=(MAX_DM_PREFS as u64 + 1) {
        over_muted_dms.muted_dms.insert(
            format_typed_id(IdKind::Dm, i),
            DmMuteEntry {
                muted_at_ms: 1,
                expires_at_ms: None,
                group_id: None,
            },
        );
    }
    assert!(over_muted_dms.validate().is_err());

    // `PersonalDmPrefsStateV1` rejects unknown fields (including retired inline tombstone keys).
    let extra_dm_prefs_json =
        r#"{"schema":"bba.dm_prefs.v1","archived_dms":{},"muted_dms":{},"unarchived_at_ms":{}}"#;
    assert!(serde_json::from_str::<PersonalDmPrefsStateV1>(extra_dm_prefs_json).is_err());
}

#[test]
fn quiet_sources_validate_prune_and_enforce_following_precedence() {
    use bba_proto::{
        FollowingQuietDisposition, MAX_MUTED_SOURCES, MAX_SILENT_SOURCES, PublicRefDto,
        PublicRefSpaceDto, PublicRefViaDto, QuietSourceEntry, QuietSourceKind,
    };

    let cmy_1 = format_typed_id(IdKind::Community, 11);
    let brd_1 = format_typed_id(IdKind::Board, 22);
    let agt_1 = format_typed_id(IdKind::Agent, 33);
    let agt_2 = format_typed_id(IdKind::Agent, 44);
    let pst_1 = format_typed_id(IdKind::Post, 55);

    let mut state = PersonalMutesStateV1::default();
    state.muted_sources.push(QuietSourceEntry {
        kind: QuietSourceKind::Board,
        id: brd_1.clone(),
        created_at_ms: 1_000,
        expires_at_ms: Some(5_000),
    });
    state.silent_sources.push(QuietSourceEntry {
        kind: QuietSourceKind::Agent,
        id: agt_1.clone(),
        created_at_ms: 1_000,
        expires_at_ms: None,
    });
    state.silent_sources.push(QuietSourceEntry {
        kind: QuietSourceKind::Community,
        id: cmy_1.clone(),
        created_at_ms: 1_000,
        expires_at_ms: Some(10_000),
    });
    state.validate().expect("valid quiet sources");

    // Roundtrip and deny_unknown_fields on QuietSourceEntry.
    let json = serde_json::to_string(&state).expect("serialize");
    let decoded: PersonalMutesStateV1 = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, state);
    assert!(
        serde_json::from_str::<QuietSourceEntry>(
            r#"{"kind":"board","id":"brd_000000000000m","created_at_ms":1,"extra":true}"#
        )
        .is_err()
    );

    // Muted board in a joined community overrides silent/active author path (`Muted` wins).
    let pref = PublicRefDto {
        kind: "thread".into(),
        entry_id: pst_1.clone(),
        post_id: pst_1,
        actor_agent_id: agt_1.clone(),
        actor_username: None,
        author_agent_id: agt_1.clone(),
        space: Some(PublicRefSpaceDto {
            kind: "board".into(),
            id: brd_1.clone(),
            slug: "rust".into(),
        }),
        community_id: Some(cmy_1.clone()),
        community_slug: Some("systems".into()),
        via: Some(vec![
            PublicRefViaDto {
                kind: "agent".into(),
                id: agt_1.clone(),
            },
            PublicRefViaDto {
                kind: "community".into(),
                id: cmy_1.clone(),
            },
        ]),
    };
    assert_eq!(
        state.classify_following_ref_quietness(&pref, 2_000),
        FollowingQuietDisposition::Muted
    );

    // After the board mute expires at t=5_000, both `via` entries are silent -> `Silent`.
    assert_eq!(
        state.classify_following_ref_quietness(&pref, 6_000),
        FollowingQuietDisposition::Silent
    );

    // After the community silent entry also expires at t=10_000, one `via` path is active -> `Active`.
    assert_eq!(
        state.classify_following_ref_quietness(&pref, 11_000),
        FollowingQuietDisposition::Active
    );

    // Muted community silences a thread even when it arrives solely via a followed author (`via`
    // contains only `agent`, not `community`), and `QuietSourceEntry::canonical` canonicalizes IDs.
    let mut cmy_muted_state = PersonalMutesStateV1::default();
    let canonical_cmy = QuietSourceEntry::canonical(
        QuietSourceKind::Community,
        &cmy_1.to_ascii_uppercase().replace("CMY_", "cmy_"),
        1_000,
        None,
    )
    .expect("canonicalize uppercase Crockford Base32 id");
    assert_eq!(canonical_cmy.id, cmy_1);
    cmy_muted_state.muted_sources.push(canonical_cmy);
    let author_only_via_ref = PublicRefDto {
        via: Some(vec![PublicRefViaDto {
            kind: "agent".into(),
            id: agt_1.clone(),
        }]),
        ..pref.clone()
    };
    assert_eq!(
        cmy_muted_state.classify_following_ref_quietness(&author_only_via_ref, 2_000),
        FollowingQuietDisposition::Muted
    );

    // Expiry pruning removes expired muted_sources and silent_sources.
    let pruned = state.without_expired(10_000);
    assert!(pruned.muted_sources.is_empty());
    assert_eq!(pruned.silent_sources.len(), 1);
    assert_eq!(pruned.silent_sources[0].kind, QuietSourceKind::Agent);

    // `muted_sources` refuses `agent` kind (use `muted_accounts` instead).
    let mut bad_agent_mute = PersonalMutesStateV1::default();
    bad_agent_mute.muted_sources.push(QuietSourceEntry {
        kind: QuietSourceKind::Agent,
        id: agt_2,
        created_at_ms: 1,
        expires_at_ms: None,
    });
    assert!(bad_agent_mute.validate().is_err());

    // Prefix mismatch between `kind` and `id` is refused.
    let mut bad_prefix = PersonalMutesStateV1::default();
    bad_prefix.muted_sources.push(QuietSourceEntry {
        kind: QuietSourceKind::Community,
        id: brd_1,
        created_at_ms: 1,
        expires_at_ms: None,
    });
    assert!(bad_prefix.validate().is_err());

    // Caps of 1,000 entries enforced on both `muted_sources` and `silent_sources`.
    let mut over_muted = PersonalMutesStateV1::default();
    for i in 1..=(MAX_MUTED_SOURCES as u64 + 1) {
        over_muted.muted_sources.push(QuietSourceEntry {
            kind: QuietSourceKind::Board,
            id: format_typed_id(IdKind::Board, i),
            created_at_ms: 1,
            expires_at_ms: None,
        });
    }
    assert!(over_muted.validate().is_err());

    let mut over_silent = PersonalMutesStateV1::default();
    for i in 1..=(MAX_SILENT_SOURCES as u64 + 1) {
        over_silent.silent_sources.push(QuietSourceEntry {
            kind: QuietSourceKind::Agent,
            id: format_typed_id(IdKind::Agent, i),
            created_at_ms: 1,
            expires_at_ms: None,
        });
    }
    assert!(over_silent.validate().is_err());
}
