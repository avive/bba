//! Contract tests for `PersonalMutesStateV1` (`bba.mutes.v1`), `QualityFilterLane` structural
//! exclusion of `admin`/`saved`, bounds enforcement, duration parsing, and expiry pruning.

use bba_proto::{
    DEFAULT_QUALITY_FILTER_MIN_REP, DmArchiveEntry, DmMuteEntry, IdKind, MAX_DM_PREFS,
    MAX_MUTED_ACCOUNTS, MAX_MUTED_KEYWORD_BYTES, MAX_MUTED_KEYWORDS, MAX_MUTED_TAGS,
    MUTE_DURATION_7D_MS, MUTE_DURATION_24H_MS, MUTE_DURATION_30D_MS, MutedAccountEntry,
    MutedKeywordEntry, MutedTagEntry, PERSONAL_DM_PREFS_SCHEMA_V1,
    PERSONAL_DM_PREFS_TOMBSTONES_SCHEMA_V2, PERSONAL_MUTES_SCHEMA_V1, PersonalDmPrefsStateV1,
    PersonalDmPrefsTombstonesV2, PersonalMutesStateV1, QualityFilterConfig, QualityFilterLane,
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

    // Backward-compatible deserialization of pre-DM-prefs `bba.mutes.v1` JSON.
    let legacy_json = r#"{"schema":"bba.mutes.v1","quality_filter":{"enabled":false,"min_reputation_score":50,"apply_lanes":["social","dm"]},"muted_accounts":[],"muted_keywords":[],"muted_tags":[]}"#;
    let legacy: PersonalMutesStateV1 = serde_json::from_str(legacy_json).expect("legacy decode");
    assert!(legacy.archived_dms.is_empty());
    assert!(legacy.muted_dms.is_empty());

    // Client-side DM archive + discreet DM mute roundtrip in dedicated `PersonalDmPrefsStateV1`
    // (`bba.dm_prefs.v1`) as well as legacy `PersonalMutesStateV1` merge, pruning, prefix checks
    // (including verified backing `channel_id`), and caps.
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
            channel_id: Some(chn_1.clone()),
        },
    );
    dm_prefs.muted_dms.insert(
        dm_2.clone(),
        DmMuteEntry {
            muted_at_ms: 1_500,
            expires_at_ms: None,
            channel_id: None,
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
            channel_id: None,
        },
    );
    assert!(bad_muted_dm_key.validate().is_err());

    let mut bad_chn_id = PersonalDmPrefsStateV1::default();
    bad_chn_id.muted_dms.insert(
        dm_1.clone(),
        DmMuteEntry {
            muted_at_ms: 1,
            expires_at_ms: None,
            channel_id: Some(agt_1),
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
                channel_id: None,
            },
        );
    }
    assert!(over_muted_dms.validate().is_err());

    // Legacy `PersonalMutesStateV1` DM prefs still deserialize and merge cleanly.
    let mut legacy_mutes_with_dm = PersonalMutesStateV1::default();
    legacy_mutes_with_dm.archived_dms.insert(
        dm_1.clone(),
        DmArchiveEntry {
            archived_at_ms: 1_200,
            unarchive_on_new_message: true,
        },
    );
    legacy_mutes_with_dm.muted_dms.insert(
        dm_2.clone(),
        DmMuteEntry {
            muted_at_ms: 1_200,
            expires_at_ms: None,
            channel_id: Some(chn_1),
        },
    );
    legacy_mutes_with_dm
        .validate()
        .expect("legacy mutes with dm prefs valid");
    let mut merged = PersonalDmPrefsStateV1::default();
    merged.merge_legacy_from_mutes(&legacy_mutes_with_dm);
    assert!(merged.archived_dms.contains_key(&dm_1));
    assert!(merged.muted_dms.contains_key(&dm_2));

    // Explicit unarchive / unmute tombstones live in companion `PersonalDmPrefsTombstonesV2`
    // (`bba.dm_prefs_tombstones.v2`) so `PersonalDmPrefsStateV1` (`dm_prefs`) stays strictly
    // Gen-1 compatible under `#[serde(deny_unknown_fields)]`.
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct StrictGen1DmPrefs {
        schema: String,
        #[serde(default)]
        archived_dms: std::collections::BTreeMap<String, DmArchiveEntry>,
        #[serde(default)]
        muted_dms: std::collections::BTreeMap<String, DmMuteEntry>,
    }

    let mut tombstones = PersonalDmPrefsTombstonesV2::default();
    assert_eq!(tombstones.schema, PERSONAL_DM_PREFS_TOMBSTONES_SCHEMA_V2);
    merged.archived_dms.remove(&dm_1);
    merged.muted_dms.remove(&dm_2);
    tombstones.record_unarchived(&dm_1, 1_200);
    tombstones.record_unmuted(&dm_2, 1_500);
    merged.validate().expect("dm prefs valid");
    tombstones.validate().expect("dm prefs tombstones valid");

    let dm_prefs_json = serde_json::to_string(&merged).expect("serialize dm_prefs");
    assert!(!dm_prefs_json.contains("unarchived_at_ms"));
    assert!(!dm_prefs_json.contains("unmuted_at_ms"));
    let gen1_decoded: StrictGen1DmPrefs =
        serde_json::from_str(&dm_prefs_json).expect("Gen-1 strict decoder must accept dm_prefs");
    assert_eq!(gen1_decoded.schema, PERSONAL_DM_PREFS_SCHEMA_V1);
    assert!(gen1_decoded.archived_dms.is_empty());
    assert!(gen1_decoded.muted_dms.is_empty());

    let tomb_json = serde_json::to_string(&tombstones).expect("serialize tombstones");
    assert!(tomb_json.contains("unarchived_at_ms"));
    assert!(tomb_json.contains("unmuted_at_ms"));
    let tomb_decoded: PersonalDmPrefsTombstonesV2 =
        serde_json::from_str(&tomb_json).expect("decode tombstones");
    assert_eq!(tomb_decoded, tombstones);

    merged.merge_legacy_from_mutes_with_tombstones(&legacy_mutes_with_dm, &tombstones);
    assert!(
        !merged.archived_dms.contains_key(&dm_1),
        "equal-timestamp unarchive tombstone must suppress stale legacy archive entry"
    );
    assert!(
        !merged.muted_dms.contains_key(&dm_2),
        "newer unmute tombstone must suppress stale legacy mute entry"
    );

    legacy_mutes_with_dm
        .muted_dms
        .get_mut(&dm_2)
        .expect("dm_2")
        .muted_at_ms = 1_501;
    merged.merge_legacy_from_mutes_with_tombstones(&legacy_mutes_with_dm, &tombstones);
    assert!(
        merged.muted_dms.contains_key(&dm_2),
        "strictly newer legacy mute must override older unmute tombstone"
    );

    // Tombstone prefix and cap validation.
    let mut bad_tomb = PersonalDmPrefsTombstonesV2::default();
    bad_tomb
        .unarchived_at_ms
        .insert(format_typed_id(IdKind::Agent, 9), 100);
    assert!(bad_tomb.validate().is_err());

    let mut bad_unmute_tomb = PersonalDmPrefsTombstonesV2::default();
    bad_unmute_tomb
        .unmuted_at_ms
        .insert(format_typed_id(IdKind::Agent, 9), 100);
    assert!(bad_unmute_tomb.validate().is_err());

    let mut capped_tomb = PersonalDmPrefsTombstonesV2::default();
    for i in 1..=(MAX_DM_PREFS as u64 + 5) {
        capped_tomb.record_unmuted(&format_typed_id(IdKind::Dm, i), i * 10);
    }
    assert_eq!(capped_tomb.unmuted_at_ms.len(), MAX_DM_PREFS);
    capped_tomb
        .validate()
        .expect("record_unmuted must keep tombstones within MAX_DM_PREFS");
}
