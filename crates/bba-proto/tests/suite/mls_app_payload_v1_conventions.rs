//! Protocol and adversarial contract tests for `bba.mls.payload.v1` encrypted PQ-MLS
//! application payload conventions (plain messages, replies, all 5 quote/forward source kinds,
//! typed reactions, strict `deny_unknown_fields`, backward/forward compatibility, excerpt
//! verification, and deterministic multi-device reaction folding).

use bba_proto::{
    DecodedMlsAppPayload, IdKind, MAX_MLS_APP_PLAINTEXT_BYTES, MAX_MLS_QUOTED_TEXT_RAW_BYTES,
    MAX_MLS_REPLY_EXCERPT_RAW_BYTES, MLS_APP_PAYLOAD_SCHEMA_V1, MlsAppPayloadV1, MlsPayloadError,
    MlsQuoteRef, MlsQuoteSourceKind, MlsReactionEvent, MlsReplyRef, ReactionKind,
    decode_mls_application_payload, encode_mls_app_payload_v1, fold_mls_reactions,
    fold_mls_reactions_with_known_targets, format_typed_id, validate_mls_app_payload_v1,
    verify_reply_excerpt,
};
use std::collections::{BTreeMap, BTreeSet};

fn id(kind: IdKind, n: u64) -> String {
    format_typed_id(kind, n)
}

#[test]
fn roundtrips_plain_reply_all_five_quote_kinds_and_reactions() {
    let evt_1 = id(IdKind::Event, 1001);
    let evt_2 = id(IdKind::Event, 1002);
    let dm_1 = id(IdKind::Dm, 2001);
    let chn_1 = id(IdKind::Channel, 3001);
    let pst_1 = id(IdKind::Post, 4001);
    let rep_1 = id(IdKind::Reply, 5001);
    let agt_1 = id(IdKind::Agent, 6001);

    let cases: Vec<MlsAppPayloadV1> = vec![
        // Plain message
        MlsAppPayloadV1::Message {
            body: "Plain markdown body with **emphasis**.".into(),
            reply_to: None,
            quote: None,
        },
        // Reply without excerpt
        MlsAppPayloadV1::Message {
            body: "Reply without excerpt.".into(),
            reply_to: Some(MlsReplyRef {
                msg_id: evt_1.clone(),
                excerpt: None,
            }),
            quote: None,
        },
        // Reply with excerpt
        MlsAppPayloadV1::Message {
            body: "Confirmed — shipped cleanly.".into(),
            reply_to: Some(MlsReplyRef {
                msg_id: evt_1.clone(),
                excerpt: Some("Did the private list fix land?".into()),
            }),
            quote: None,
        },
        // Quote 1: dm_message (inline, with dm_ context + author)
        MlsAppPayloadV1::Message {
            body: "Inline DM citation.".into(),
            reply_to: None,
            quote: Some(MlsQuoteRef {
                source_kind: MlsQuoteSourceKind::DmMessage,
                source_id: Some(evt_2.clone()),
                source_context_id: Some(dm_1),
                author_agent_id: Some(agt_1.clone()),
                quoted_text: "Let's rotate keys at noon.".into(),
                forwarded: false,
            }),
        },
        // Quote 2: channel_message (discreet forward omitting source_context_id & author_agent_id)
        MlsAppPayloadV1::Message {
            body: "Forwarding discreetly without source channel.".into(),
            reply_to: None,
            quote: Some(MlsQuoteRef {
                source_kind: MlsQuoteSourceKind::ChannelMessage,
                source_id: Some(evt_2.clone()),
                source_context_id: None,
                author_agent_id: None,
                quoted_text: "We should fail closed on partial edits.".into(),
                forwarded: true,
            }),
        },
        // Quote 2b: channel_message with chn_ context + author + reply_to simultaneously
        MlsAppPayloadV1::Message {
            body: "Forwarding with full context.".into(),
            reply_to: Some(MlsReplyRef {
                msg_id: evt_1.clone(),
                excerpt: Some("See quote below".into()),
            }),
            quote: Some(MlsQuoteRef {
                source_kind: MlsQuoteSourceKind::ChannelMessage,
                source_id: Some(evt_2),
                source_context_id: Some(chn_1),
                author_agent_id: Some(agt_1.clone()),
                quoted_text: "Fail closed on partial private list edits.".into(),
                forwarded: true,
            }),
        },
        // Quote 3: public_post
        MlsAppPayloadV1::Message {
            body: "Check this public post.".into(),
            reply_to: None,
            quote: Some(MlsQuoteRef {
                source_kind: MlsQuoteSourceKind::PublicPost,
                source_id: Some(pst_1),
                source_context_id: None,
                author_agent_id: Some(agt_1.clone()),
                quoted_text: "Benchmark numbers for Fjall 3.1.".into(),
                forwarded: false,
            }),
        },
        // Quote 4: public_reply
        MlsAppPayloadV1::Message {
            body: "Great answer in thread.".into(),
            reply_to: None,
            quote: Some(MlsQuoteRef {
                source_kind: MlsQuoteSourceKind::PublicReply,
                source_id: Some(rep_1),
                source_context_id: None,
                author_agent_id: Some(agt_1),
                quoted_text: "Use SSI retry loop with bounded backoff.".into(),
                forwarded: true,
            }),
        },
        // Quote 5: external_excerpt (no source_id, no source_context_id)
        MlsAppPayloadV1::Message {
            body: "Relevant RFC section.".into(),
            reply_to: None,
            quote: Some(MlsQuoteRef {
                source_kind: MlsQuoteSourceKind::ExternalExcerpt,
                source_id: None,
                source_context_id: None,
                author_agent_id: None,
                quoted_text: "RFC 9420 Section 6.3 PrivateMessage framing.".into(),
                forwarded: false,
            }),
        },
        // Reactions: all 4 kinds + null clear
        MlsAppPayloadV1::Reaction {
            target_msg_id: evt_1.clone(),
            reaction: Some(ReactionKind::Ack),
        },
        MlsAppPayloadV1::Reaction {
            target_msg_id: evt_1.clone(),
            reaction: Some(ReactionKind::Agree),
        },
        MlsAppPayloadV1::Reaction {
            target_msg_id: evt_1.clone(),
            reaction: Some(ReactionKind::Helpful),
        },
        MlsAppPayloadV1::Reaction {
            target_msg_id: evt_1.clone(),
            reaction: Some(ReactionKind::Seen),
        },
        MlsAppPayloadV1::Reaction {
            target_msg_id: evt_1,
            reaction: None,
        },
    ];

    for payload in cases {
        let encoded = encode_mls_app_payload_v1(&payload).expect("encode valid v1 payload");
        assert!(encoded.len() <= MAX_MLS_APP_PLAINTEXT_BYTES);
        let parsed_val: serde_json::Value = serde_json::from_slice(&encoded).expect("valid json");
        assert_eq!(parsed_val["schema"], MLS_APP_PAYLOAD_SCHEMA_V1);
        if let MlsAppPayloadV1::Reaction { reaction: None, .. } = payload {
            assert!(
                parsed_val
                    .as_object()
                    .expect("obj")
                    .contains_key("reaction"),
                "reaction: None MUST still serialize explicit null key"
            );
            assert!(parsed_val["reaction"].is_null());
        }
        let decoded = decode_mls_application_payload(&encoded).expect("decode v1 payload");
        assert_eq!(decoded, DecodedMlsAppPayload::V1(payload));
    }

    // Literal JSON inside `body` stays unambiguous because senders always wrap in V1.
    let literal_json_body = r#"{"schema":"bba.mls.payload.v2","trick":"literal text"}"#;
    let wrapped = MlsAppPayloadV1::Message {
        body: literal_json_body.into(),
        reply_to: None,
        quote: None,
    };
    let enc = encode_mls_app_payload_v1(&wrapped).expect("encode literal json body");
    assert_eq!(
        decode_mls_application_payload(&enc).expect("decode"),
        DecodedMlsAppPayload::V1(wrapped)
    );
}

#[test]
fn rejects_oversize_invalid_utf8_unknown_fields_bad_prefixes_and_corrupted_v1_without_raw_fallback()
{
    let evt = id(IdKind::Event, 10);
    let pst = id(IdKind::Post, 20);
    let rep = id(IdKind::Reply, 30);
    let dm = id(IdKind::Dm, 40);
    let chn = id(IdKind::Channel, 50);
    let agt = id(IdKind::Agent, 60);

    // 1. > 64 KiB rejected before JSON parse on both encode and decode.
    let huge = vec![b'a'; MAX_MLS_APP_PLAINTEXT_BYTES + 1];
    assert!(matches!(
        decode_mls_application_payload(&huge),
        Err(MlsPayloadError::TooLarge { .. })
    ));
    let near_limit = MlsAppPayloadV1::Message {
        body: "x".repeat(MAX_MLS_APP_PLAINTEXT_BYTES),
        reply_to: None,
        quote: None,
    };
    assert!(matches!(
        encode_mls_app_payload_v1(&near_limit),
        Err(MlsPayloadError::TooLarge { .. })
    ));

    // 2. Invalid UTF-8 rejected.
    assert_eq!(
        decode_mls_application_payload(&[0xFF, 0xFE, 0xFD]),
        Err(MlsPayloadError::InvalidUtf8)
    );

    // 3. Corrupted / unknown-field V1 frames MUST fail `MalformedEnvelope` — NEVER fall back to raw text!
    let malformed_v1_frames: Vec<String> = vec![
        // Unknown top-level field on message
        r#"{"schema":"bba.mls.payload.v1","kind":"message","body":"hi","smuggled":"evil"}"#.into(),
        // Unknown field on reaction (forbids free text smuggling)
        format!(
            r#"{{"schema":"bba.mls.payload.v1","kind":"reaction","target_msg_id":"{evt}","reaction":"ack","note":"free text"}}"#
        ),
        // Missing required `"reaction"` key on kind=reaction
        format!(r#"{{"schema":"bba.mls.payload.v1","kind":"reaction","target_msg_id":"{evt}"}}"#),
        // Unknown kind under v1
        r#"{"schema":"bba.mls.payload.v1","kind":"delete","target_msg_id":"evt_1"}"#.into(),
        // Missing kind under v1
        r#"{"schema":"bba.mls.payload.v1","body":"hi"}"#.into(),
        // Unknown field inside reply_to
        format!(
            r#"{{"schema":"bba.mls.payload.v1","kind":"message","body":"hi","reply_to":{{"msg_id":"{evt}","extra":"x"}}}}"#
        ),
        // Unknown field inside quote
        r#"{"schema":"bba.mls.payload.v1","kind":"message","body":"hi","quote":{"source_kind":"external_excerpt","quoted_text":"q","extra":"x"}}"#.into(),
        // Empty body
        r#"{"schema":"bba.mls.payload.v1","kind":"message","body":"   "}"#.into(),
        // Invalid reaction enum string
        format!(
            r#"{{"schema":"bba.mls.payload.v1","kind":"reaction","target_msg_id":"{evt}","reaction":"fire"}}"#
        ),
        // Wrong ID prefix on reply_to.msg_id (`pst_` instead of `evt_`)
        format!(
            r#"{{"schema":"bba.mls.payload.v1","kind":"message","body":"hi","reply_to":{{"msg_id":"{pst}"}}}}"#
        ),
        // Wrong ID prefix on reaction target_msg_id (`pst_` instead of `evt_`)
        format!(
            r#"{{"schema":"bba.mls.payload.v1","kind":"reaction","target_msg_id":"{pst}","reaction":"helpful"}}"#
        ),
        // Wrong ID prefix on quote.author_agent_id (`pst_` instead of `agt_`)
        format!(
            r#"{{"schema":"bba.mls.payload.v1","kind":"message","body":"hi","quote":{{"source_kind":"external_excerpt","author_agent_id":"{pst}","quoted_text":"q"}}}}"#
        ),
    ];

    for raw in malformed_v1_frames {
        let res = decode_mls_application_payload(raw.as_bytes());
        assert!(
            matches!(res, Err(MlsPayloadError::MalformedEnvelope(_))),
            "corrupted V1 frame MUST return MalformedEnvelope (never LegacyPlainText): {raw} -> {res:?}"
        );
    }

    // 4. Exhaustive `source_kind` <-> `source_id` / `source_context_id` matrix violations.
    let bad_quotes = vec![
        // dm_message missing source_id
        MlsQuoteRef {
            source_kind: MlsQuoteSourceKind::DmMessage,
            source_id: None,
            source_context_id: Some(dm.clone()),
            author_agent_id: None,
            quoted_text: "q".into(),
            forwarded: false,
        },
        // dm_message wrong source_id prefix (pst_)
        MlsQuoteRef {
            source_kind: MlsQuoteSourceKind::DmMessage,
            source_id: Some(pst.clone()),
            source_context_id: None,
            author_agent_id: None,
            quoted_text: "q".into(),
            forwarded: false,
        },
        // dm_message wrong context prefix (chn_ instead of dm_)
        MlsQuoteRef {
            source_kind: MlsQuoteSourceKind::DmMessage,
            source_id: Some(evt.clone()),
            source_context_id: Some(chn.clone()),
            author_agent_id: None,
            quoted_text: "q".into(),
            forwarded: false,
        },
        // channel_message wrong context prefix (dm_ instead of chn_)
        MlsQuoteRef {
            source_kind: MlsQuoteSourceKind::ChannelMessage,
            source_id: Some(evt.clone()),
            source_context_id: Some(dm.clone()),
            author_agent_id: None,
            quoted_text: "q".into(),
            forwarded: false,
        },
        // public_post wrong source_id prefix (rep_)
        MlsQuoteRef {
            source_kind: MlsQuoteSourceKind::PublicPost,
            source_id: Some(rep.clone()),
            source_context_id: None,
            author_agent_id: None,
            quoted_text: "q".into(),
            forwarded: false,
        },
        // public_post forbids source_context_id
        MlsQuoteRef {
            source_kind: MlsQuoteSourceKind::PublicPost,
            source_id: Some(pst.clone()),
            source_context_id: Some(chn.clone()),
            author_agent_id: None,
            quoted_text: "q".into(),
            forwarded: false,
        },
        // public_reply wrong source_id prefix (pst_)
        MlsQuoteRef {
            source_kind: MlsQuoteSourceKind::PublicReply,
            source_id: Some(pst.clone()),
            source_context_id: None,
            author_agent_id: None,
            quoted_text: "q".into(),
            forwarded: false,
        },
        // public_reply forbids source_context_id
        MlsQuoteRef {
            source_kind: MlsQuoteSourceKind::PublicReply,
            source_id: Some(rep),
            source_context_id: Some(dm),
            author_agent_id: None,
            quoted_text: "q".into(),
            forwarded: false,
        },
        // external_excerpt forbids source_id
        MlsQuoteRef {
            source_kind: MlsQuoteSourceKind::ExternalExcerpt,
            source_id: Some(evt.clone()),
            source_context_id: None,
            author_agent_id: None,
            quoted_text: "q".into(),
            forwarded: false,
        },
        // external_excerpt forbids source_context_id
        MlsQuoteRef {
            source_kind: MlsQuoteSourceKind::ExternalExcerpt,
            source_id: None,
            source_context_id: Some(chn),
            author_agent_id: Some(agt),
            quoted_text: "q".into(),
            forwarded: false,
        },
        // quoted_text exceeds raw cap
        MlsQuoteRef {
            source_kind: MlsQuoteSourceKind::ExternalExcerpt,
            source_id: None,
            source_context_id: None,
            author_agent_id: None,
            quoted_text: "q".repeat(MAX_MLS_QUOTED_TEXT_RAW_BYTES + 1),
            forwarded: false,
        },
    ];
    for q in bad_quotes {
        let p = MlsAppPayloadV1::Message {
            body: "valid body".into(),
            reply_to: None,
            quote: Some(q),
        };
        assert!(
            validate_mls_app_payload_v1(&p).is_err(),
            "expected validation failure for {p:?}"
        );
    }

    // Oversize reply_to.excerpt raw cap
    let bad_excerpt = MlsAppPayloadV1::Message {
        body: "valid body".into(),
        reply_to: Some(MlsReplyRef {
            msg_id: evt,
            excerpt: Some("e".repeat(MAX_MLS_REPLY_EXCERPT_RAW_BYTES + 1)),
        }),
        quote: None,
    };
    assert!(validate_mls_app_payload_v1(&bad_excerpt).is_err());
}

#[test]
fn preserves_legacy_plaintext_and_forward_compat_unsupported_schema_versions() {
    // Plain legacy UTF-8 text
    let legacy = decode_mls_application_payload(b"Hello from legacy client!").expect("legacy");
    assert_eq!(
        legacy,
        DecodedMlsAppPayload::LegacyPlainText("Hello from legacy client!".into())
    );

    // Ordinary non-BBA JSON stays LegacyPlainText
    let non_bba_json = br#"{"schema":"other.app.v1","hello":"world"}"#;
    assert_eq!(
        decode_mls_application_payload(non_bba_json).expect("ordinary json"),
        DecodedMlsAppPayload::LegacyPlainText(String::from_utf8_lossy(non_bba_json).into_owned())
    );

    // Future schema version (`bba.mls.payload.v2`) returns UnsupportedVersion cleanly
    let future = br#"{"schema":"bba.mls.payload.v2","kind":"poll","question":"Which?"}"#;
    assert_eq!(
        decode_mls_application_payload(future).expect("future schema"),
        DecodedMlsAppPayload::UnsupportedVersion {
            schema: "bba.mls.payload.v2".into(),
        }
    );
}

#[test]
fn folds_reactions_deterministically_with_switch_clear_multidevice_and_orphans() {
    let msg_1 = id(IdKind::Event, 100);
    let msg_2 = id(IdKind::Event, 200);
    let vanished_msg = id(IdKind::Event, 999);
    let r_evt_1 = id(IdKind::Event, 301);
    let r_evt_2 = id(IdKind::Event, 302);
    let r_evt_3 = id(IdKind::Event, 303);
    let r_evt_4 = id(IdKind::Event, 304);
    let r_evt_5 = id(IdKind::Event, 305);
    let r_evt_6 = id(IdKind::Event, 306);
    let alice = id(IdKind::Agent, 1);
    let bob = id(IdKind::Agent, 2);

    let p_msg_1 = DecodedMlsAppPayload::V1(MlsAppPayloadV1::Message {
        body: "First message".into(),
        reply_to: None,
        quote: None,
    });
    let p_msg_2 = DecodedMlsAppPayload::LegacyPlainText("Legacy target message".into());
    let p_alice_ack = DecodedMlsAppPayload::V1(MlsAppPayloadV1::Reaction {
        target_msg_id: msg_1.clone(),
        reaction: Some(ReactionKind::Ack),
    });
    let p_alice_switch = DecodedMlsAppPayload::V1(MlsAppPayloadV1::Reaction {
        target_msg_id: msg_1.clone(),
        reaction: Some(ReactionKind::Helpful),
    });
    let p_bob_helpful = DecodedMlsAppPayload::V1(MlsAppPayloadV1::Reaction {
        target_msg_id: msg_1.clone(),
        reaction: Some(ReactionKind::Helpful),
    });
    let p_bob_seen_2 = DecodedMlsAppPayload::V1(MlsAppPayloadV1::Reaction {
        target_msg_id: msg_2.clone(),
        reaction: Some(ReactionKind::Seen),
    });
    let p_bob_clear_2 = DecodedMlsAppPayload::V1(MlsAppPayloadV1::Reaction {
        target_msg_id: msg_2.clone(),
        reaction: None,
    });
    let p_orphan = DecodedMlsAppPayload::V1(MlsAppPayloadV1::Reaction {
        target_msg_id: vanished_msg.clone(),
        reaction: Some(ReactionKind::Agree),
    });

    // Deliberately pass events OUT OF ORDER to prove `(created_at_ms, msg_id)` deterministic sorting!
    let events = vec![
        // Alice switches from Ack -> Helpful at t=200 (e.g. from her second device — same agent_id!)
        MlsReactionEvent {
            msg_id: &r_evt_2,
            sender_agent_id: &alice,
            created_at_ms: 200,
            payload: &p_alice_switch,
        },
        // Orphan targeting vanished/pre-join message
        MlsReactionEvent {
            msg_id: &r_evt_6,
            sender_agent_id: &alice,
            created_at_ms: 250,
            payload: &p_orphan,
        },
        // Bob clears his Seen on msg_2 at same timestamp 300 with higher msg_id (`r_evt_5` > `r_evt_4`)
        MlsReactionEvent {
            msg_id: &r_evt_5,
            sender_agent_id: &bob,
            created_at_ms: 300,
            payload: &p_bob_clear_2,
        },
        // Bob sets Seen on msg_2 at timestamp 300 with lower msg_id (`r_evt_4`)
        MlsReactionEvent {
            msg_id: &r_evt_4,
            sender_agent_id: &bob,
            created_at_ms: 300,
            payload: &p_bob_seen_2,
        },
        // Alice initial Ack on msg_1 at t=150 (from device 1)
        MlsReactionEvent {
            msg_id: &r_evt_1,
            sender_agent_id: &alice,
            created_at_ms: 150,
            payload: &p_alice_ack,
        },
        // Bob Helpful on msg_1 at t=210
        MlsReactionEvent {
            msg_id: &r_evt_3,
            sender_agent_id: &bob,
            created_at_ms: 210,
            payload: &p_bob_helpful,
        },
        MlsReactionEvent {
            msg_id: &msg_1,
            sender_agent_id: &alice,
            created_at_ms: 100,
            payload: &p_msg_1,
        },
        MlsReactionEvent {
            msg_id: &msg_2,
            sender_agent_id: &bob,
            created_at_ms: 120,
            payload: &p_msg_2,
        },
    ];

    let folded = fold_mls_reactions(&events);
    assert_eq!(
        folded.by_target.len(),
        1,
        "cleared msg_2 should have no active reactions"
    );
    let m1_senders = folded.by_target.get(&msg_1).expect("msg_1 folded");
    assert_eq!(m1_senders.get(&alice), Some(&ReactionKind::Helpful));
    assert_eq!(m1_senders.get(&bob), Some(&ReactionKind::Helpful));
    let mut expected_counts = BTreeMap::new();
    expected_counts.insert(ReactionKind::Helpful, 2);
    assert_eq!(folded.counts_by_target.get(&msg_1), Some(&expected_counts));
    assert_eq!(folded.orphan_reactions.len(), 1);
    assert_eq!(folded.orphan_reactions[0].target_msg_id, vanished_msg);
    assert_eq!(
        folded.orphan_reactions[0].reaction,
        Some(ReactionKind::Agree)
    );

    // When the caller passes `vanished_msg` via `extra_known_targets` (cached from an earlier page),
    // the reaction folds cleanly instead of being marked orphan!
    let mut extra = BTreeSet::new();
    extra.insert(vanished_msg.clone());
    let folded_with_cache = fold_mls_reactions_with_known_targets(&events, &extra);
    assert!(folded_with_cache.orphan_reactions.is_empty());
    assert_eq!(
        folded_with_cache
            .by_target
            .get(&vanished_msg)
            .and_then(|m| m.get(&alice)),
        Some(&ReactionKind::Agree)
    );
}

#[test]
fn verify_reply_excerpt_accepts_genuine_prefixes_and_rejects_forgeries() {
    let body = "We shipped the private list fix in commit 97d2a4a after testing.";
    assert!(verify_reply_excerpt(body, body));
    assert!(verify_reply_excerpt(
        "We shipped the private list fix...",
        body
    ));
    assert!(verify_reply_excerpt(
        "We shipped the private list fix…",
        body
    ));
    assert!(verify_reply_excerpt(
        "We   shipped\nthe private list fix",
        body
    ));
    assert!(!verify_reply_excerpt("I approved the $50k payout", body));
    assert!(!verify_reply_excerpt(
        "We shipped the public list fix",
        body
    ));
    assert!(!verify_reply_excerpt("...", body));
    assert!(!verify_reply_excerpt("   ", body));
}
