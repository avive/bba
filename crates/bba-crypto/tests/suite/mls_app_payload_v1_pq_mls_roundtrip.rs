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
        .wire_format_policy(MIXED_PLAINTEXT_WIRE_FORMAT_POLICY)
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

#[test]
fn self_contained_bbasdm02_and_legacy_bbasdm01_scheduled_dm_roundtrip_and_isolation() {
    use bba_crypto::{
        ExpectedMlsDeviceIdentity, RootIdentity, SCHEDULED_DM_EXPORTER_HEADER_BYTES,
        SCHEDULED_DM_EXPORTER_MAGIC_V1, SCHEDULED_DM_EXPORTER_MAGIC_V2, ScheduledDmCryptoContext,
        aes256_gcm_seal, canonical_scheduled_dm_inner_v1_bytes,
        is_scheduled_dm_v1_extended_for_context, is_scheduled_dm_v1_extended_wire,
        parse_scheduled_dm_exporter_header, parse_scheduled_dm_v1_extended_header,
        parse_scheduled_dm_v1_header,
    };

    let alice_id = 101u64;
    let alice_dev = 1001u64;
    let bob_id = 202u64;
    let bob_dev = 2002u64;
    let dm_id = 303u64;
    let channel_id = 404u64;
    let deliver_at_ms = 1_750_000_000_000u64;

    let alice_signer = RootIdentity::generate().expect("alice signer");
    let bob_signer = RootIdentity::generate().expect("bob signer");
    let impostor_signer = RootIdentity::generate().expect("impostor signer");

    let alice = MlsAgentClient::new_bound(alice_id, alice_dev, &alice_signer).expect("alice");
    let mut bob = MlsAgentClient::new_bound(bob_id, bob_dev, &bob_signer).expect("bob");

    let mut alice_group = alice.create_group().expect("alice group");
    let bob_kp = bob.create_key_package_bytes(false).expect("bob kp");
    let expected_bob = ExpectedMlsDeviceIdentity {
        agent_id: bob_id,
        device_id: bob_dev,
        device_signing_pubkey: bob_signer.public_key_bytes().to_vec(),
    };
    let staged = alice
        .stage_add_members_from_key_package_bytes(&mut alice_group, &[(&bob_kp, &expected_bob)])
        .expect("stage add bob");
    alice
        .merge_pending_commit(&mut alice_group)
        .expect("merge add bob");

    let resolve_pk = |aid: u64, did: u64| -> Option<Vec<u8>> {
        if aid == alice_id && did == alice_dev {
            Some(alice_signer.public_key_bytes().to_vec())
        } else if aid == bob_id && did == bob_dev {
            Some(bob_signer.public_key_bytes().to_vec())
        } else {
            None
        }
    };
    let bob_group = bob
        .join_from_welcome_bytes(
            &staged.welcome_bytes,
            Some(&staged.ratchet_tree_bytes),
            resolve_pk,
        )
        .expect("bob join")
        .into_group()
        .expect("bob group");

    let ctx = ScheduledDmCryptoContext {
        channel_id,
        dm_id,
        sender_agent_id: alice_id,
        deliver_at_ms,
    };
    let wire = alice
        .seal_scheduled_dm_bytes(
            &alice_group,
            ctx,
            alice_dev,
            &alice_signer,
            b"Burn-on-read scheduled DM recovered offline from inbox copy",
        )
        .expect("seal BBASDM02");
    assert!(wire.starts_with(SCHEDULED_DM_EXPORTER_MAGIC_V2));
    let hdr = parse_scheduled_dm_exporter_header(&wire).expect("parse BBASDM02 header");
    assert_eq!(hdr.sender_agent_id, alice_id);
    assert_eq!(hdr.sender_device_id, alice_dev);
    assert_eq!(hdr.dm_id, dm_id);
    assert_eq!(hdr.mls_epoch, bob_group.epoch().as_u64());
    assert_eq!(hdr.deliver_at_ms, deliver_at_ms);

    // Bob decrypts AND verifies sender leaf + inner ML-DSA-87 signature using ONLY `channel_id`
    // and `wire` (the exact fields available on a burned `SealedInboxItemDto`).
    let dec = bob
        .open_scheduled_dm_self_contained_bytes(&bob_group, channel_id, &wire, resolve_pk)
        .expect("self-contained BBASDM02 inbox open must succeed");
    assert_eq!(
        dec.plaintext,
        b"Burn-on-read scheduled DM recovered offline from inbox copy"
    );
    assert_eq!(dec.sender_device, Some((alice_id, alice_dev)));

    // Wrong channel_id fails AEAD authentication.
    assert!(
        bob.open_scheduled_dm_self_contained_bytes(&bob_group, channel_id + 1, &wire, resolve_pk)
            .is_err(),
        "wrong channel_id must fail AEAD open"
    );

    // Forged inner ML-DSA-87 signature (signed by wrong key despite valid MLS-Exporter secret)
    // fails inner signature verification even when sender is in the group!
    let forged = alice
        .seal_scheduled_dm_bytes(
            &alice_group,
            ctx,
            alice_dev,
            &impostor_signer,
            b"Forged inner signature",
        )
        .expect("seal forged");
    assert!(
        bob.open_scheduled_dm_self_contained_bytes(&bob_group, channel_id, &forged, resolve_pk)
            .is_err(),
        "forged inner ML-DSA-87 signature must fail verification"
    );

    // Tampered ciphertext byte fails AEAD authentication.
    let mut tampered = wire.clone();
    tampered[SCHEDULED_DM_EXPORTER_HEADER_BYTES + 2] ^= 0xFF;
    assert!(
        bob.open_scheduled_dm_self_contained_bytes(&bob_group, channel_id, &tampered, resolve_pk)
            .is_err(),
        "tampered ciphertext must fail AEAD open"
    );

    // Predecessor rolling-upgrade 60-byte self-contained `BBASDM01` (header matching
    // `(sender_agent_id, sender_device_id, dm_id, mls_epoch, deliver_at_ms)`, inner ML-DSA-87
    // signature, and `bba:scheduled-dm-v1:...` AAD) MUST open cleanly via BOTH self-contained
    // inbox recovery (`open_scheduled_dm_self_contained_bytes`) AND authenticated DM history open
    // (`open_scheduled_dm_bytes`), while rejecting forged inner signatures.
    let mls_epoch = alice_group.epoch().as_u64();
    let mut export_ctx = [0u8; 32];
    export_ctx[0..8].copy_from_slice(&channel_id.to_be_bytes());
    export_ctx[8..16].copy_from_slice(&dm_id.to_be_bytes());
    export_ctx[16..24].copy_from_slice(&mls_epoch.to_be_bytes());
    export_ctx[24..32].copy_from_slice(&deliver_at_ms.to_be_bytes());
    let exported = alice
        .export_mls_secret(&alice_group, "bba-scheduled-dm-v1", &export_ctx, 32)
        .expect("export secret");
    let mut key = [0u8; 32];
    key.copy_from_slice(&exported);
    let legacy_aad = format!(
        "bba:scheduled-dm-v1:{channel_id}:{dm_id}:{mls_epoch}:{alice_id}:{alice_dev}:{deliver_at_ms}"
    );
    let pred_body = b"Predecessor 60-byte self-contained BBASDM01 scheduled DM";
    let pred_inner_sign_bytes = canonical_scheduled_dm_inner_v1_bytes(
        channel_id,
        dm_id,
        mls_epoch,
        alice_id,
        alice_dev,
        deliver_at_ms,
        pred_body,
    );
    let pred_inner_sig = alice_signer
        .sign_bytes(&pred_inner_sign_bytes)
        .expect("sign predecessor inner");
    let mut pred_inner_plain = Vec::with_capacity(4 + pred_inner_sig.len() + pred_body.len());
    pred_inner_plain.extend_from_slice(
        &u32::try_from(pred_inner_sig.len())
            .expect("sig len fits u32")
            .to_be_bytes(),
    );
    pred_inner_plain.extend_from_slice(&pred_inner_sig);
    pred_inner_plain.extend_from_slice(pred_body);
    let (pred_nonce, pred_ct) =
        aes256_gcm_seal(&key, legacy_aad.as_bytes(), &pred_inner_plain).expect("seal 60B BBASDM01");
    let mut pred_wire = Vec::with_capacity(SCHEDULED_DM_EXPORTER_HEADER_BYTES + pred_ct.len());
    pred_wire.extend_from_slice(SCHEDULED_DM_EXPORTER_MAGIC_V1);
    pred_wire.extend_from_slice(&alice_id.to_be_bytes());
    pred_wire.extend_from_slice(&alice_dev.to_be_bytes());
    pred_wire.extend_from_slice(&dm_id.to_be_bytes());
    pred_wire.extend_from_slice(&mls_epoch.to_be_bytes());
    pred_wire.extend_from_slice(&deliver_at_ms.to_be_bytes());
    pred_wire.extend_from_slice(&pred_nonce);
    pred_wire.extend_from_slice(&pred_ct);

    let pred_hdr =
        parse_scheduled_dm_v1_extended_header(&pred_wire).expect("parse 60B BBASDM01 header");
    assert_eq!(pred_hdr.sender_agent_id, alice_id);
    assert_eq!(pred_hdr.sender_device_id, alice_dev);
    assert_eq!(pred_hdr.dm_id, dm_id);
    assert_eq!(pred_hdr.mls_epoch, mls_epoch);
    assert_eq!(pred_hdr.deliver_at_ms, deliver_at_ms);
    assert!(is_scheduled_dm_v1_extended_for_context(
        &pred_wire,
        alice_id,
        dm_id,
        mls_epoch,
        deliver_at_ms
    ));
    assert!(is_scheduled_dm_v1_extended_wire(&pred_wire));

    let dec_pred_self = bob
        .open_scheduled_dm_self_contained_bytes(&bob_group, channel_id, &pred_wire, resolve_pk)
        .expect("self-contained open must decrypt predecessor 60-byte BBASDM01");
    assert_eq!(dec_pred_self.plaintext, pred_body);
    assert_eq!(dec_pred_self.sender_device, Some((alice_id, alice_dev)));

    let outer_sign_bytes = b"synthetic-outer-bba-dm-schedule-v2-bytes";
    let outer_sig = alice_signer
        .sign_bytes(outer_sign_bytes)
        .expect("sign outer");
    let bad_outer_sig = impostor_signer
        .sign_bytes(outer_sign_bytes)
        .expect("sign bad outer");

    assert!(
        bob.open_scheduled_dm_bytes(
            &bob_group,
            ctx,
            &pred_wire,
            outer_sign_bytes,
            &bad_outer_sig,
            resolve_pk,
        )
        .is_err(),
        "predecessor 60-byte BBASDM01 must reject invalid outer signature"
    );
    let dec_pred_hist = bob
        .open_scheduled_dm_bytes(
            &bob_group,
            ctx,
            &pred_wire,
            outer_sign_bytes,
            &outer_sig,
            resolve_pk,
        )
        .expect("authenticated history open must decrypt predecessor 60-byte BBASDM01");
    assert_eq!(dec_pred_hist.plaintext, pred_body);
    assert_eq!(dec_pred_hist.sender_device, Some((alice_id, alice_dev)));

    // Legacy pre-upgrade 28-byte `BBASDM01` (no inner signature) MUST NOT match the 60-byte
    // extended classifier, MUST fail self-contained inbox opening (lacks inner provenance), and
    // MUST succeed via authenticated DM history open (`open_scheduled_dm_bytes`) with verified
    // outer `bba-dm-schedule-v2` signature!
    let (legacy_nonce, legacy_ct) = aes256_gcm_seal(
        &key,
        legacy_aad.as_bytes(),
        b"Pre-upgrade BBASDM01 scheduled DM preserved across upgrade",
    )
    .expect("seal legacy BBASDM01");
    let mut legacy_wire = Vec::with_capacity(28 + legacy_ct.len());
    legacy_wire.extend_from_slice(SCHEDULED_DM_EXPORTER_MAGIC_V1);
    legacy_wire.extend_from_slice(&alice_dev.to_be_bytes());
    legacy_wire.extend_from_slice(&legacy_nonce);
    legacy_wire.extend_from_slice(&legacy_ct);
    let legacy_hdr = parse_scheduled_dm_v1_header(&legacy_wire).expect("parse legacy header");
    assert_eq!(legacy_hdr.sender_device_id, alice_dev);
    assert!(!is_scheduled_dm_v1_extended_for_context(
        &legacy_wire,
        alice_id,
        dm_id,
        mls_epoch,
        deliver_at_ms
    ));
    assert!(!is_scheduled_dm_v1_extended_wire(&legacy_wire));

    assert!(
        bob.open_scheduled_dm_self_contained_bytes(
            &bob_group,
            channel_id,
            &legacy_wire,
            resolve_pk
        )
        .is_err(),
        "legacy BBASDM01 without inner signature must NEVER open via self-contained inbox path"
    );

    assert!(
        bob.open_scheduled_dm_bytes(
            &bob_group,
            ctx,
            &legacy_wire,
            outer_sign_bytes,
            &bad_outer_sig,
            resolve_pk,
        )
        .is_err(),
        "legacy BBASDM01 must reject invalid outer signature"
    );
    let dec_legacy = bob
        .open_scheduled_dm_bytes(
            &bob_group,
            ctx,
            &legacy_wire,
            outer_sign_bytes,
            &outer_sig,
            resolve_pk,
        )
        .expect("authenticated history open must decrypt pre-upgrade BBASDM01 cleanly");
    assert_eq!(
        dec_legacy.plaintext,
        b"Pre-upgrade BBASDM01 scheduled DM preserved across upgrade"
    );
    assert_eq!(dec_legacy.sender_device, Some((alice_id, alice_dev)));
}
