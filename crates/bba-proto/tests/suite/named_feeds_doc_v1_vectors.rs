//! Contract & test-vector suite for [`NamedFeedsDocV1`], [`NamedFeedV1`], [`FeedSourceV1`],
//! trailing-space 4,096-byte padding, local limits, unknown-field preservation, future-version
//! read-only guards, and ID-bound CAS merge operations (Design Doc 07 §1.2–§1.6).

use bba_proto::{
    ErrorCode, FEED_DOC_PAD_BLOCK_BYTES, FeedMutationOp, FeedSourceKind, FeedSourceV1, IdKind,
    MAX_FEED_GONE_IDS, MAX_FEED_SHOWN_TIMERS_PER_SOURCE, MAX_FEEDS_DOC_PADDED_BYTES,
    MAX_FEEDS_PER_AGENT, MAX_SOURCES_PER_FEED, MAX_TOTAL_FEED_SHOWN_TIMERS, MAX_TOTAL_FEED_SOURCES,
    NAMED_FEEDS_FORMAT, NAMED_FEEDS_VERSION_V1, NamedFeedV1, NamedFeedsDocV1, NamedFeedsError,
    format_feed_hex_id, format_typed_id, is_valid_feed_hex_id, is_valid_feed_name,
    parse_feed_pos_u64,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Deterministic fixture document covering all six source kinds (`community`, `board`, `group`,
/// `dm`, `list`, `agent`), optional `label`, `"0"` and non-zero 64-bit decimal `pos`, `read_at`,
/// `gone`, and unknown third-party fields at root, feed, and source levels.
fn canonical_fixture_json() -> Result<String, serde_json::Error> {
    let cmy = format_typed_id(IdKind::Community, 1_001);
    let brd = format_typed_id(IdKind::Board, 2_002);
    let grp = format_typed_id(IdKind::Channel, 3_003);
    let dm = format_typed_id(IdKind::Dm, 4_004);
    let lst = format_typed_id(IdKind::List, 5_005);
    let agt = format_typed_id(IdKind::Agent, 6_006);
    serde_json::to_string(&json!({
        "format": "hg.feeds",
        "v": 1,
        "client_ext_root": "preserved-root",
        "feeds": [
            {
                "id": "9f3c0a51d2e47b68",
                "name": "rust",
                "client_ext_feed": 42,
                "sources": [
                    {
                        "sid": "0b7e12aa90c4d311",
                        "kind": "community",
                        "ref": cmy,
                        "label": "c/rust",
                        "pos": "7731093421965313",
                        "read_at": 1_765_811_000_000u64,
                        "client_ext_src": true
                    },
                    {
                        "sid": "51c08e2f7a9b3d40",
                        "kind": "board",
                        "ref": brd,
                        "label": "b/rust-help",
                        "pos": "7731090017800192",
                        "read_at": 1_765_811_000_000u64
                    },
                    {
                        "sid": "e2d4010203040506",
                        "kind": "group",
                        "ref": grp,
                        "pos": "0",
                        "read_at": 0
                    },
                    {
                        "sid": "7aa1010203040506",
                        "kind": "dm",
                        "ref": dm,
                        "pos": "7731088888000001",
                        "read_at": 1_765_811_000_000u64
                    },
                    {
                        "sid": "8bb2010203040506",
                        "kind": "list",
                        "ref": lst,
                        "pos": "0",
                        "read_at": 0
                    },
                    {
                        "sid": "9cc3010203040506",
                        "kind": "agent",
                        "ref": agt,
                        "label": "@ferris",
                        "pos": "18446744073709551615",
                        "read_at": 1_765_811_000_500u64
                    }
                ]
            }
        ],
        "gone": ["deadbeef01020304"]
    }))
}

#[test]
fn fixture_roundtrips_with_padding_and_unknown_fields_preserved() -> TestResult {
    let raw = canonical_fixture_json()?;
    let doc = NamedFeedsDocV1::parse_slot_bytes(raw.as_bytes())?;
    assert_eq!(doc.format, NAMED_FEEDS_FORMAT);
    assert_eq!(doc.v, NAMED_FEEDS_VERSION_V1);
    assert!(!doc.is_future_version());
    assert_eq!(doc.feeds.len(), 1);
    assert_eq!(doc.feeds[0].sources.len(), 6);
    assert_eq!(
        doc.extra.get("client_ext_root"),
        Some(&json!("preserved-root"))
    );
    assert_eq!(doc.feeds[0].extra.get("client_ext_feed"), Some(&json!(42)));
    assert_eq!(
        doc.feeds[0].sources[0].extra.get("client_ext_src"),
        Some(&json!(true))
    );
    assert_eq!(
        parse_feed_pos_u64(&doc.feeds[0].sources[5].pos),
        Ok(u64::MAX)
    );

    let padded = doc.encode_padded_bytes()?;
    assert_eq!(padded.len() % FEED_DOC_PAD_BLOCK_BYTES, 0);
    assert_eq!(padded.len(), FEED_DOC_PAD_BLOCK_BYTES);
    assert!(padded.ends_with(b"   "));

    let reparsed = NamedFeedsDocV1::parse_slot_bytes(&padded)?;
    assert_eq!(reparsed, doc);
    Ok(())
}

#[test]
fn foreign_slot_and_future_version_guards_match_spec() -> TestResult {
    for foreign in [
        b"{}".as_slice(),
        b"{\"format\":\"other\",\"v\":1}",
        b"{\"format\":\"hg.feeds\",\"v\":0}",
        b"[1,2,3]",
        b"not json",
    ] {
        let Err(err) = NamedFeedsDocV1::parse_slot_bytes(foreign) else {
            return Err("foreign payload must fail".into());
        };
        assert_eq!(err, NamedFeedsError::ForeignSlot);
        assert_eq!(err.error_code(), ErrorCode::Conflict);
        assert_eq!(err.hint(), Some("feeds_slot_foreign"));
    }

    // `v: 2` is readable, never writable.
    let v2_raw = br#"{"format":"hg.feeds","v":2,"feeds":[{"id":"9f3c0a51d2e47b68","name":"future","sources":[]}],"future_field":123}"#;
    let mut v2_doc = NamedFeedsDocV1::parse_slot_bytes(v2_raw)?;
    assert!(v2_doc.is_future_version());
    let Err(write_err) = v2_doc.encode_padded_bytes() else {
        return Err("v2 must refuse write".into());
    };
    assert_eq!(
        write_err,
        NamedFeedsError::UnsupportedFutureVersion { version: 2 }
    );
    assert_eq!(write_err.error_code(), ErrorCode::InvalidInput);
    assert_eq!(write_err.hint(), Some("upgrade_client"));

    let Err(op_err) = v2_doc.apply_op(&FeedMutationOp::RenameFeed {
        feed_id: "9f3c0a51d2e47b68".into(),
        new_name: "renamed".into(),
    }) else {
        return Err("v2 must refuse apply_op".into());
    };
    assert_eq!(
        op_err,
        NamedFeedsError::UnsupportedFutureVersion { version: 2 }
    );
    Ok(())
}

#[test]
fn name_id_pos_and_size_caps_are_enforced() -> TestResult {
    assert!(is_valid_feed_name("a"));
    assert!(is_valid_feed_name("rust-2026"));
    assert!(is_valid_feed_name(&"a".repeat(32)));
    for bad in [
        "",
        "-rust",
        "Rust",
        "rust_lang",
        "rust lang",
        &"a".repeat(33),
    ] {
        assert!(!is_valid_feed_name(bad), "expected invalid name: {bad}");
    }

    assert!(is_valid_feed_hex_id("0123456789abcdef"));
    assert!(!is_valid_feed_hex_id("0123456789ABCDEF"));
    assert!(!is_valid_feed_hex_id("0123456789abcde"));
    assert_eq!(
        format_feed_hex_id([0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef]),
        "0123456789abcdef"
    );

    assert_eq!(parse_feed_pos_u64("0"), Ok(0));
    assert!(parse_feed_pos_u64("00").is_err());
    assert!(parse_feed_pos_u64("-1").is_err());
    assert!(parse_feed_pos_u64("").is_err());

    // 33rd feed refused with FORBIDDEN / feed_cap.
    let mut doc = NamedFeedsDocV1::default();
    for i in 0..MAX_FEEDS_PER_AGENT {
        let id = format!("{:016x}", i + 1);
        assert!(doc.apply_op(&FeedMutationOp::CreateFeed {
            id,
            name: format!("feed-{i}"),
            initial_sources: Vec::new(),
        })?);
    }
    let before_33 = doc.clone();
    let Err(err_33) = doc.apply_op(&FeedMutationOp::CreateFeed {
        id: format!("{:016x}", 999),
        name: "feed-33".into(),
        initial_sources: Vec::new(),
    }) else {
        return Err("33rd feed must fail".into());
    };
    assert_eq!(err_33, NamedFeedsError::FeedCap);
    assert_eq!(err_33.error_code(), ErrorCode::Forbidden);
    assert_eq!(err_33.hint(), Some("feed_cap"));
    assert_eq!(
        doc, before_33,
        "rejected 33rd feed must leave in-memory document strictly unchanged"
    );

    // 33rd source in one feed refused with FORBIDDEN / feed_source_cap.
    let mut doc_src = NamedFeedsDocV1::default();
    let f0 = format!("{:016x}", 100);
    doc_src.apply_op(&FeedMutationOp::CreateFeed {
        id: f0.clone(),
        name: "one".into(),
        initial_sources: Vec::new(),
    })?;
    for s in 0..MAX_SOURCES_PER_FEED {
        let src = FeedSourceV1::new(
            format!("{:016x}", 1000 + s),
            FeedSourceKind::Board,
            format_typed_id(IdKind::Board, (s + 1) as u64),
            None,
        );
        doc_src.apply_op(&FeedMutationOp::AddSources {
            feed_id: f0.clone(),
            sources: vec![src],
        })?;
    }
    let before_s33 = doc_src.clone();
    let Err(err_s33) = doc_src.apply_op(&FeedMutationOp::AddSources {
        feed_id: f0.clone(),
        sources: vec![FeedSourceV1::new(
            format!("{:016x}", 1999),
            FeedSourceKind::Board,
            format_typed_id(IdKind::Board, 999),
            None,
        )],
    }) else {
        return Err("33rd source must fail".into());
    };
    assert_eq!(err_s33.error_code(), ErrorCode::Forbidden);
    assert_eq!(err_s33.hint(), Some("feed_source_cap"));
    assert_eq!(
        doc_src, before_s33,
        "rejected 33rd source must leave in-memory document strictly unchanged"
    );

    // 101st total source across multiple feeds refused with FORBIDDEN / feed_source_total_cap.
    let mut doc_tot = NamedFeedsDocV1::default();
    let mut added = 0usize;
    for fi in 0..4usize {
        let fid = format!("{:016x}", 500 + fi);
        doc_tot.apply_op(&FeedMutationOp::CreateFeed {
            id: fid.clone(),
            name: format!("bucket-{fi}"),
            initial_sources: Vec::new(),
        })?;
        let take = (MAX_TOTAL_FEED_SOURCES - added).min(MAX_SOURCES_PER_FEED);
        let mut batch = Vec::with_capacity(take);
        for j in 0..take {
            let n = added + j + 1;
            batch.push(FeedSourceV1::new(
                format!("{:016x}", 5000 + n),
                FeedSourceKind::Agent,
                format_typed_id(IdKind::Agent, n as u64),
                None,
            ));
        }
        if !batch.is_empty() {
            doc_tot.apply_op(&FeedMutationOp::AddSources {
                feed_id: fid,
                sources: batch,
            })?;
            added += take;
        }
    }
    assert_eq!(added, MAX_TOTAL_FEED_SOURCES);
    let Err(err_101) = doc_tot.apply_op(&FeedMutationOp::AddSources {
        feed_id: format!("{:016x}", 503),
        sources: vec![FeedSourceV1::new(
            format!("{:016x}", 9999),
            FeedSourceKind::Agent,
            format_typed_id(IdKind::Agent, 9999),
            None,
        )],
    }) else {
        return Err("101st total source must fail".into());
    };
    assert_eq!(err_101, NamedFeedsError::TotalSourceCap);
    assert_eq!(err_101.error_code(), ErrorCode::Forbidden);
    assert_eq!(err_101.hint(), Some("feed_source_total_cap"));

    // Source exceeding 1 KiB at widest 20-digit counters is refused with PAYLOAD_TOO_LARGE.
    let mut oversized_src = FeedSourceV1::new(
        format!("{:016x}", 7001),
        FeedSourceKind::Board,
        format_typed_id(IdKind::Board, 1),
        None,
    );
    oversized_src
        .extra
        .insert("blob".into(), json!("x".repeat(920)));
    let mut doc_big_src = NamedFeedsDocV1::default();
    let Err(err_big_src) = doc_big_src.apply_op(&FeedMutationOp::CreateFeed {
        id: format!("{:016x}", 7000),
        name: "oversize".into(),
        initial_sources: vec![oversized_src],
    }) else {
        return Err("oversized source must fail".into());
    };
    assert_eq!(err_big_src.error_code(), ErrorCode::PayloadTooLarge);

    // Feed header exceeding 512 B (excluding sources) is refused with PAYLOAD_TOO_LARGE.
    let mut doc_big_hdr = NamedFeedsDocV1::default();
    let mut big_feed = NamedFeedV1::new(format!("{:016x}", 8000), "bighdr".into(), Vec::new());
    big_feed.extra.insert("meta".into(), json!("y".repeat(500)));
    doc_big_hdr.feeds.push(big_feed);
    let Err(err_big_hdr) = doc_big_hdr.validate_for_write() else {
        return Err("oversized feed header must fail".into());
    };
    assert_eq!(err_big_hdr.error_code(), ErrorCode::PayloadTooLarge);
    Ok(())
}

#[test]
fn cas_merge_ops_are_idempotent_monotonic_and_respect_gone_tombstones() -> TestResult {
    let mut doc = NamedFeedsDocV1::default();
    let f1 = "1111111111111111".to_string();
    let s1 = "aaaaaaaaaaaaaaaa".to_string();
    let s2 = "bbbbbbbbbbbbbbbb".to_string();
    let brd1 = format_typed_id(IdKind::Board, 11);
    let brd2 = format_typed_id(IdKind::Board, 22);

    // Create + idempotent replay after lost response.
    let create_op = FeedMutationOp::CreateFeed {
        id: f1.clone(),
        name: "work".into(),
        initial_sources: vec![FeedSourceV1::new(
            s1.clone(),
            FeedSourceKind::Board,
            brd1.clone(),
            Some("b/work".into()),
        )],
    };
    assert!(doc.apply_op(&create_op)?);
    assert!(!doc.apply_op(&create_op)?);

    // Duplicate name with a different ID fails with ALREADY_EXISTS.
    let Err(dup_err) = doc.apply_op(&FeedMutationOp::CreateFeed {
        id: "2222222222222222".into(),
        name: "work".into(),
        initial_sources: Vec::new(),
    }) else {
        return Err("duplicate feed name must fail".into());
    };
    assert_eq!(dup_err.error_code(), ErrorCode::AlreadyExists);

    // Remove source records `sid` in `gone`; replayed add naming that `sid` does nothing.
    let add_s2 = FeedMutationOp::AddSources {
        feed_id: f1.clone(),
        sources: vec![FeedSourceV1::new(
            s2.clone(),
            FeedSourceKind::Board,
            brd2,
            None,
        )],
    };
    assert!(doc.apply_op(&add_s2)?);
    assert!(doc.apply_op(&FeedMutationOp::RemoveSources {
        feed_id: f1.clone(),
        sids: vec![s2.clone()],
    })?);
    assert!(doc.is_gone(&s2));
    assert!(!doc.apply_op(&add_s2)?);
    assert_eq!(doc.feeds[0].sources.len(), 1);

    // Position merge takes componentwise max and ignores unknown/removed `sid`s.
    assert!(doc.apply_op(&FeedMutationOp::UpdatePositions {
        feed_id: f1.clone(),
        updates: vec![(s1.clone(), 500, 10_000), (s2.clone(), 999, 20_000)],
        shown_timers: BTreeMap::new(),
    })?);
    assert_eq!(doc.feeds[0].sources[0].pos, "500");
    assert_eq!(doc.feeds[0].sources[0].read_at, 10_000);
    assert!(doc.apply_op(&FeedMutationOp::UpdatePositions {
        feed_id: f1.clone(),
        updates: vec![(s1.clone(), 300, 12_000)],
        shown_timers: BTreeMap::new(),
    })?);
    assert_eq!(doc.feeds[0].sources[0].pos, "500");
    assert_eq!(doc.feeds[0].sources[0].read_at, 12_000);

    // Delete feed pushes feed ID and source SIDs into `gone`; a lost-response retry of DeleteFeed
    // does NOT delete a new feed created later with the same name!
    assert!(doc.apply_op(&FeedMutationOp::DeleteFeed {
        feed_id: f1.clone()
    })?);
    assert!(doc.is_gone(&f1));
    assert!(doc.is_gone(&s1));
    let f2 = "3333333333333333".to_string();
    assert!(doc.apply_op(&FeedMutationOp::CreateFeed {
        id: f2.clone(),
        name: "work".into(),
        initial_sources: Vec::new(),
    })?);
    assert!(!doc.apply_op(&FeedMutationOp::DeleteFeed { feed_id: f1 })?);
    assert_eq!(doc.feeds.len(), 1);
    assert_eq!(doc.feeds[0].id, f2);

    // `gone` caps at 64 entries, keeping newest last.
    for i in 0..80u64 {
        doc.push_gone(format!("{i:016x}"));
    }
    assert_eq!(doc.gone.len(), MAX_FEED_GONE_IDS);
    assert_eq!(
        doc.gone.last().map(String::as_str),
        Some("000000000000004f")
    );
    assert!(!doc.is_gone("0000000000000000"));
    Ok(())
}

#[test]
fn shown_timers_sync_merge_prune_caps_and_doc_cap_shedding() -> TestResult {
    let mut doc = NamedFeedsDocV1::default();
    let f1 = "aaaa000000000001".to_string();
    let s1 = "bbbb000000000001".to_string();
    let s2 = "bbbb000000000002".to_string();
    let grp1 = format_typed_id(IdKind::Channel, 91_001);
    let grp2 = format_typed_id(IdKind::Channel, 91_002);

    assert!(doc.apply_op(&FeedMutationOp::CreateFeed {
        id: f1.clone(),
        name: "timers".into(),
        initial_sources: vec![
            FeedSourceV1::new(s1.clone(), FeedSourceKind::Group, grp1, None),
            FeedSourceV1::new(s2.clone(), FeedSourceKind::Group, grp2, None),
        ],
    })?);

    // Empty `shown_timers` is omitted from serialized JSON (zero wire change for idle docs).
    let idle_json = String::from_utf8(doc.encode_padded_bytes()?)?;
    assert!(!idle_json.contains("shown_timers"));

    // Device A records shown timers 402 and 405 while `pos` is still 0 (catching up).
    assert!(doc.apply_op(&FeedMutationOp::UpdatePositions {
        feed_id: f1.clone(),
        updates: vec![(s1.clone(), 0, 1_000)],
        shown_timers: BTreeMap::from([(s1.clone(), vec![405, 402])]),
    })?);
    assert_eq!(
        doc.shown_timers.get(&s1).map(Vec::as_slice),
        Some(&["402".to_string(), "405".to_string()][..])
    );
    assert_eq!(doc.shown_timer_ids_for(&s1, 0), BTreeSet::from([402, 405]));

    // Concurrent Device B records 408 and advances `pos` to 403 -> set union keeps 405, 408 and
    // prunes 402 (`<= 403`).
    assert!(doc.apply_op(&FeedMutationOp::UpdatePositions {
        feed_id: f1.clone(),
        updates: vec![(s1.clone(), 403, 1_100)],
        shown_timers: BTreeMap::from([(s1.clone(), vec![408, 402])]),
    })?);
    assert_eq!(
        doc.shown_timers.get(&s1).map(Vec::as_slice),
        Some(&["405".to_string(), "408".to_string()][..])
    );

    // Re-applying identical op is an idempotent no-op.
    assert!(!doc.apply_op(&FeedMutationOp::UpdatePositions {
        feed_id: f1.clone(),
        updates: vec![(s1.clone(), 403, 1_100)],
        shown_timers: BTreeMap::from([(s1.clone(), vec![408, 405])]),
    })?);

    // Advancing `pos` past 408 prunes `s1` completely and omits `shown_timers` again.
    assert!(doc.apply_op(&FeedMutationOp::UpdatePositions {
        feed_id: f1.clone(),
        updates: vec![(s1.clone(), 408, 1_200)],
        shown_timers: BTreeMap::new(),
    })?);
    assert!(doc.shown_timers.is_empty());

    // Per-source cap keeps newest 64 IDs; RemoveSources cleans its `shown_timers` entry; orphan
    // keys left by older clients are pruned on the next mutation.
    let many_ids: Vec<u64> = (1_000..1_080).collect();
    assert!(doc.apply_op(&FeedMutationOp::UpdatePositions {
        feed_id: f1.clone(),
        updates: vec![(s2.clone(), 0, 1_300)],
        shown_timers: BTreeMap::from([(s2.clone(), many_ids)]),
    })?);
    let kept_s2 = doc.shown_timers.get(&s2).ok_or("missing s2 shown_timers")?;
    assert_eq!(kept_s2.len(), MAX_FEED_SHOWN_TIMERS_PER_SOURCE);
    assert_eq!(kept_s2.first().map(String::as_str), Some("1016"));
    assert_eq!(kept_s2.last().map(String::as_str), Some("1079"));

    doc.shown_timers
        .insert("deadbeef00000099".into(), vec!["9999".into()]);
    assert!(doc.apply_op(&FeedMutationOp::RemoveSources {
        feed_id: f1.clone(),
        sids: vec![s2.clone()],
    })?);
    assert!(
        doc.shown_timers.is_empty(),
        "RemoveSources must drop removed source AND orphan shown_timers keys"
    );

    // Global cap (256 across sources) evicts oldest from the largest source bucket first.
    let mut cap_doc = NamedFeedsDocV1::default();
    let mut init_sources = Vec::new();
    for i in 0..5u64 {
        init_sources.push(FeedSourceV1::new(
            format!("cccc0000000000{i:02}"),
            FeedSourceKind::Group,
            format_typed_id(IdKind::Channel, 92_000 + i),
            None,
        ));
    }
    assert!(cap_doc.apply_op(&FeedMutationOp::CreateFeed {
        id: "aaaa000000000002".into(),
        name: "captest".into(),
        initial_sources: init_sources,
    })?);
    let mut big_timers = BTreeMap::new();
    for i in 0..5u64 {
        let sid = format!("cccc0000000000{i:02}");
        // 5 sources * 60 timers = 300 > MAX_TOTAL_FEED_SHOWN_TIMERS (256).
        let ids: Vec<u64> = (1..=60u64).map(|k| i * 1_000 + k).collect();
        big_timers.insert(sid, ids);
    }
    assert!(cap_doc.apply_op(&FeedMutationOp::UpdatePositions {
        feed_id: "aaaa000000000002".into(),
        updates: vec![("cccc000000000000".into(), 0, 2_000)],
        shown_timers: big_timers,
    })?);
    let total_kept: usize = cap_doc.shown_timers.values().map(Vec::len).sum();
    assert_eq!(total_kept, MAX_TOTAL_FEED_SHOWN_TIMERS);
    for ids in cap_doc.shown_timers.values() {
        // Fair largest-bucket-first eviction leaves 51..=52 per source instead of starving one.
        assert!(
            ids.len() >= 51 && ids.len() <= 52,
            "unfair eviction: {}",
            ids.len()
        );
    }

    // 128 KiB doc ceiling safety: even when top-level `extra` leaves almost no room below 128 KiB,
    // `shown_timers` sheds oldest entries instead of failing `UpdatePositions` with DocumentTooLarge.
    let mut tight_doc = NamedFeedsDocV1::default();
    let s_tight = "dddd000000000001".to_string();
    assert!(tight_doc.apply_op(&FeedMutationOp::CreateFeed {
        id: "aaaa000000000003".into(),
        name: "tight".into(),
        initial_sources: vec![FeedSourceV1::new(
            s_tight.clone(),
            FeedSourceKind::Group,
            format_typed_id(IdKind::Channel, 93_001),
            None,
        )],
    })?);
    tight_doc
        .extra
        .insert("large_third_party".into(), json!("x".repeat(130_500)));
    assert!(tight_doc.apply_op(&FeedMutationOp::UpdatePositions {
        feed_id: "aaaa000000000003".into(),
        updates: vec![(s_tight.clone(), 0, 3_000)],
        shown_timers: BTreeMap::from([(s_tight.clone(), (500..560).collect())]),
    })?);
    let tight_padded = tight_doc.encode_padded_bytes()?;
    assert!(tight_padded.len() <= MAX_FEEDS_DOC_PADDED_BYTES);
    Ok(())
}
