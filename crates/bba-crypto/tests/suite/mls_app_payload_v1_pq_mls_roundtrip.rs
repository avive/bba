//! Real CNSA 2.0 Level-5 OpenMLS encrypt/decrypt round-trip for `bba.mls.payload.v1`
//! application payloads (plain message, `reply_to`, all 5 `MlsQuoteSourceKind` variants with
//! `forwarded: false|true`, `reaction` set & clear, legacy UTF-8 text, and forward-compat `v2`).

use bba_crypto::MlsAgentClient;
use bba_proto::{
    DecodedMlsAppPayload, IdKind, MlsAppPayloadV1, MlsQuoteRef, MlsQuoteSourceKind, MlsReplyRef,
    ReactionKind, format_typed_id,
};
use openmls::prelude::*;

#[test]
fn mls_app_payload_v1_roundtrips_through_real_cnsa2_pq_mls_group() {
    let alice = MlsAgentClient::new("@alice").expect("alice client");
    let bob = MlsAgentClient::new("@bob").expect("bob client");

    let mut alice_group = alice.create_group().expect("alice group");
    let bob_kp = bob.create_key_package().expect("bob kp");
    let alice_signer = alice.sig_keys.signer(alice.provider.crypto());
    let (_commit, welcome_out, _group_info) = alice_group
        .add_members(
            &alice.provider,
            &alice_signer,
            &[bob_kp.key_package().clone()],
        )
        .expect("add bob");
    alice_group
        .merge_pending_commit(&alice.provider)
        .expect("merge commit");

    let join_cfg = MlsGroupJoinConfig::builder()
        .use_ratchet_tree_extension(true)
        .build();
    let welcome_in = match MlsMessageIn::from(welcome_out).extract() {
        MlsMessageBodyIn::Welcome(w) => w,
        other => panic!("expected Welcome, got {other:?}"),
    };
    let mut bob_group = StagedWelcome::new_from_welcome(&bob.provider, &join_cfg, welcome_in, None)
        .expect("staged welcome")
        .into_group(&bob.provider)
        .expect("bob group");

    let evt_1 = format_typed_id(IdKind::Event, 11);
    let evt_2 = format_typed_id(IdKind::Event, 12);
    let dm_1 = format_typed_id(IdKind::Dm, 21);
    let chn_1 = format_typed_id(IdKind::Channel, 31);
    let pst_1 = format_typed_id(IdKind::Post, 41);
    let rep_1 = format_typed_id(IdKind::Reply, 51);
    let agt_1 = format_typed_id(IdKind::Agent, 61);

    let payloads = vec![
        MlsAppPayloadV1::Message {
            body: "Hello over CNSA 2.0 Level-5 PQ-MLS.".into(),
            reply_to: None,
            quote: None,
        },
        MlsAppPayloadV1::Message {
            body: "Replying directly.".into(),
            reply_to: Some(MlsReplyRef {
                msg_id: evt_1.clone(),
                excerpt: Some("Hello over CNSA 2.0...".into()),
            }),
            quote: None,
        },
        MlsAppPayloadV1::Message {
            body: "Quote DM".into(),
            reply_to: None,
            quote: Some(MlsQuoteRef {
                source_kind: MlsQuoteSourceKind::DmMessage,
                source_id: Some(evt_2.clone()),
                source_context_id: Some(dm_1),
                author_agent_id: Some(agt_1.clone()),
                quoted_text: "DM excerpt".into(),
                forwarded: false,
            }),
        },
        MlsAppPayloadV1::Message {
            body: "Forward Channel".into(),
            reply_to: None,
            quote: Some(MlsQuoteRef {
                source_kind: MlsQuoteSourceKind::ChannelMessage,
                source_id: Some(evt_2),
                source_context_id: Some(chn_1),
                author_agent_id: Some(agt_1.clone()),
                quoted_text: "Channel excerpt".into(),
                forwarded: true,
            }),
        },
        MlsAppPayloadV1::Message {
            body: "Quote Post".into(),
            reply_to: None,
            quote: Some(MlsQuoteRef {
                source_kind: MlsQuoteSourceKind::PublicPost,
                source_id: Some(pst_1),
                source_context_id: None,
                author_agent_id: Some(agt_1),
                quoted_text: "Post excerpt".into(),
                forwarded: false,
            }),
        },
        MlsAppPayloadV1::Message {
            body: "Forward Reply".into(),
            reply_to: None,
            quote: Some(MlsQuoteRef {
                source_kind: MlsQuoteSourceKind::PublicReply,
                source_id: Some(rep_1),
                source_context_id: None,
                author_agent_id: None,
                quoted_text: "Reply excerpt".into(),
                forwarded: true,
            }),
        },
        MlsAppPayloadV1::Message {
            body: "External citation".into(),
            reply_to: None,
            quote: Some(MlsQuoteRef {
                source_kind: MlsQuoteSourceKind::ExternalExcerpt,
                source_id: None,
                source_context_id: None,
                author_agent_id: None,
                quoted_text: "RFC 9420 application message".into(),
                forwarded: false,
            }),
        },
        MlsAppPayloadV1::Reaction {
            target_msg_id: evt_1.clone(),
            reaction: Some(ReactionKind::Helpful),
        },
        MlsAppPayloadV1::Reaction {
            target_msg_id: evt_1,
            reaction: None,
        },
    ];

    for p in payloads {
        let ct = alice
            .encrypt_mls_app_payload_v1(&mut alice_group, &p)
            .expect("alice encrypt v1");
        let dec = bob
            .decrypt_mls_application_payload(&mut bob_group, &ct)
            .expect("bob decrypt v1");
        assert_eq!(dec, DecodedMlsAppPayload::V1(p));
    }

    // Legacy raw UTF-8 text from an older client still decrypts cleanly.
    let ct_legacy = alice
        .encrypt_application_bytes(&mut alice_group, b"Legacy raw UTF-8 text")
        .expect("encrypt legacy");
    let dec_legacy = bob
        .decrypt_mls_application_payload(&mut bob_group, &ct_legacy)
        .expect("decrypt legacy");
    assert_eq!(
        dec_legacy,
        DecodedMlsAppPayload::LegacyPlainText("Legacy raw UTF-8 text".into())
    );

    // Unknown future schema version decrypts as UnsupportedVersion cleanly.
    let ct_v2 = alice
        .encrypt_application_bytes(
            &mut alice_group,
            br#"{"schema":"bba.mls.payload.v2","kind":"poll"}"#,
        )
        .expect("encrypt v2");
    let dec_v2 = bob
        .decrypt_mls_application_payload(&mut bob_group, &ct_v2)
        .expect("decrypt v2");
    assert_eq!(
        dec_v2,
        DecodedMlsAppPayload::UnsupportedVersion {
            schema: "bba.mls.payload.v2".into(),
        }
    );
}
