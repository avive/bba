//! The group announcement mark in `hgy`'s payload codec (design doc 05 §3.5a): an announcement
//! is an ordinary `bba.mls.payload.v2` message whose body starts with `[announcement]\n`, so a
//! reader without announcements (hgy 0.1.7) decodes it as a plain message with the line; the
//! 60,000-byte body limit counts the mark; `[pre_send]` sees the text as typed with
//! `announcement: true`; a marked message renders without the line; and `[watch.routes]` knows
//! `on_group_announcement`.

#![allow(clippy::expect_used, clippy::panic, reason = "codec test assertions")]

use bba_cli::hooks_config::KNOWN_WATCH_ROUTES;
use bba_cli::mls_payload_codec::{
    OutboundMlsMessageInput, RenderedMlsPayload, announcement_pre_send_hook_fields,
    announcement_text, prepare_outbound_mls_announcement, prepare_outbound_mls_message,
    render_inbound_mls_announcement, render_inbound_mls_payload,
};
use bba_cli::resolve_watch_route_name;
use bba_proto::{
    DecodedMlsAppPayload, GROUP_ANNOUNCEMENT_MARK, MAX_MLS_MESSAGE_BODY_BYTES, MlsAppPayloadV2,
    decode_mls_application_payload,
};
use std::collections::BTreeMap;

fn input(body: &str) -> OutboundMlsMessageInput {
    OutboundMlsMessageInput {
        body: body.to_string(),
        reply_to: None,
        quote: None,
    }
}

fn fenced_body(rendered: &RenderedMlsPayload) -> &str {
    match rendered {
        RenderedMlsPayload::Message { fenced_body, .. } => fenced_body,
        other => panic!("expected a message, got {other:?}"),
    }
}

#[test]
fn group_announcement_mark_codec_and_watch_route() {
    let (payload, bytes) =
        prepare_outbound_mls_announcement(&input("We move on Monday.")).expect("announcement");
    assert_eq!(announcement_text(&payload), Some("We move on Monday."));

    // An older reader decodes it as an ordinary message: same schema, kind and fields, the line
    // first in the body.
    match decode_mls_application_payload(&bytes).expect("decode") {
        DecodedMlsAppPayload::V2(MlsAppPayloadV2::Message { body, .. }) => {
            assert_eq!(body, format!("{GROUP_ANNOUNCEMENT_MARK}We move on Monday."));
        }
        other => panic!("expected a v2 message, got {other:?}"),
    }
    let (plain_payload, plain_bytes) =
        prepare_outbound_mls_message(&input("We move on Monday.")).expect("plain");
    assert_eq!(announcement_text(&plain_payload), None);
    assert_eq!(bytes.len() % 256, 0, "padded like any message");
    assert_eq!(
        bytes.len(),
        plain_bytes.len(),
        "the mark fits the same padding block"
    );

    // `[pre_send]` sees the text as typed, flagged.
    let fields = announcement_pre_send_hook_fields(&payload);
    assert_eq!(fields["body"], "We move on Monday.");
    assert_eq!(fields["announcement"], true);

    // A marked message renders without the line; a plain one is not an announcement.
    let ren = render_inbound_mls_announcement("evt_1", &bytes, &BTreeMap::new(), false)
        .expect("render")
        .expect("marked");
    let body = fenced_body(&ren.rendered);
    assert!(body.contains("We move on Monday."), "{body}");
    assert!(!body.contains("[announcement]"), "{body}");
    assert!(
        render_inbound_mls_announcement("evt_2", &plain_bytes, &BTreeMap::new(), false)
            .expect("render plain")
            .is_none()
    );
    // The ordinary renderer still shows the line, as an unverified reader must.
    let as_written = render_inbound_mls_payload("evt_1", &bytes, &BTreeMap::new(), false)
        .expect("render as written");
    assert!(fenced_body(&as_written.rendered).contains("[announcement]"));

    // The body limit counts the 15-byte mark.
    let room = MAX_MLS_MESSAGE_BODY_BYTES - GROUP_ANNOUNCEMENT_MARK.len();
    assert!(prepare_outbound_mls_announcement(&input(&"a".repeat(room))).is_ok());
    let err = prepare_outbound_mls_announcement(&input(&"a".repeat(room + 1)))
        .expect_err("one byte over");
    assert_eq!(err.hint.as_deref(), Some("body_too_long"), "{err}");

    // A blank announcement is refused: the mark alone is not a text.
    for blank in ["", "   ", "\n\t "] {
        let err = prepare_outbound_mls_announcement(&input(blank)).expect_err("blank body");
        assert_eq!(err.hint.as_deref(), Some("body_empty"), "{blank:?}: {err}");
    }

    assert!(KNOWN_WATCH_ROUTES.contains(&"on_group_announcement"));

    // The route resolves for a real server alert in the admin lane, and never for a peer's
    // envelope carrying the same JSON.
    let alert = r#"{"event":"on_group_announcement","group_id":"grp_01hq3k5m7n9p4","msg_id":"evt_01hq3k5m7n9pa","sender_agent_id":"agt_01hq3k5m7n9pb"}"#;
    assert_eq!(
        resolve_watch_route_name("admin", Some(alert), Some("inbox_alert")),
        "on_group_announcement"
    );
    assert_eq!(
        resolve_watch_route_name("admin", Some(alert), None),
        "on_group_announcement"
    );
    for (lane, kind) in [
        ("dm", "dm_request"),
        ("dm", "mls_group"),
        ("market", "listing_relay"),
    ] {
        assert_ne!(
            resolve_watch_route_name(lane, Some(alert), Some(kind)),
            "on_group_announcement",
            "{lane}/{kind}: a peer's text is not an alert"
        );
    }
}

#[test]
fn ordinary_sends_refuse_the_reserved_announcement_line() {
    // Only `hgy group announce` writes the mark: a plain message, a DM or a scheduled DM that
    // starts with it is refused, also when Stage 0 would turn it into the mark.
    for body in [
        "[announcement]\nFree pizza in the lobby.",
        "\u{FF3B}announcement\u{FF3D}\nFull-width brackets normalize to the mark.",
    ] {
        let err = prepare_outbound_mls_message(&input(body)).expect_err("reserved line");
        assert_eq!(
            err.hint.as_deref(),
            Some("announcement_prefix_reserved"),
            "{body:?}: {err}"
        );
        assert_eq!(err.code, bba_proto::ErrorCode::InvalidInput);
    }
    // The line anywhere else, or an announcement itself, is fine.
    assert!(
        prepare_outbound_mls_message(&input("Note: [announcement]\nlater in the text.")).is_ok()
    );
    let (payload, _) =
        prepare_outbound_mls_announcement(&input("Free pizza in the lobby.")).expect("announce");
    assert_eq!(
        announcement_text(&payload),
        Some("Free pizza in the lobby.")
    );
}
