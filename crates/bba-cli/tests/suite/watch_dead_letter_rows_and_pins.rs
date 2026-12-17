//! `hgy watch` dead-letter rows for MLS messages, and what this device keeps for them:
//! - every writer builds its row with `WatchDlqEntry::callback_failure`: an MLS item keeps its
//!   sealed envelope or this device's sealed copy, so a message's text never reaches the file in
//!   the clear; rows written before the change, and a development build's group-cache rows, read
//!   in place;
//! - a sealed copy opens only with this keystore and only for the row it names (origin, agent,
//!   device, event, route, lane);
//! - a sealed copy's own deadlines bound its row: a plain deadline removed or moved later is
//!   refused, a tightened one is honored, and past the sealed deadline the row is dropped;
//! - a row's deadlines start at its message's own clock (a burned message's receipt, a local
//!   delete-after-read deadline), not when the callback failed;
//! - Stage-2 trimming spares a message a feed pinned;
//! - a Unix-socket callback's failure keeps only the status, never the reply's own text.

#![allow(clippy::expect_used, clippy::panic, reason = "test assertions")]

use bba_cli::hooks_state::{
    CallbackFailureRow, DlqMlsReplay, DlqRowBody, WatchDlqEntry, WatchDlqEntryKind,
    callback_failure_retain_deadlines_for_item_at_server_time, clamp_dlq_deadlines_to_message,
    normalize_origin_key,
};
use bba_cli::inbox_recovery::INBOX_RECOVERY_TTL_MS;
use bba_cli::mls_state::{CachedMlsMessage, LocalMlsStateV2};
use bba_cli::watch_dlq_copy::{DlqCopyDeadlineVerdict, DlqCopyDeadlines, DlqMlsCopy};
use bba_crypto::{InboxRecoveryKeyCache, RootIdentity};
use bba_proto::{IdKind, format_typed_id};

fn row(body: DlqRowBody) -> WatchDlqEntry {
    WatchDlqEntry::callback_failure(CallbackFailureRow {
        server_url: "https://bbs.example".to_string(),
        agent_id: format_typed_id(IdKind::Agent, 7301),
        device_id: format_typed_id(IdKind::Device, 8301),
        event_id: format_typed_id(IdKind::Event, 9301),
        route: "on_group_message".to_string(),
        lane: "group".to_string(),
        prompt_injection_warnings: vec!["instruction_override".to_string()],
        off_platform: vec!["messaging_app".to_string()],
        body,
        retain_until_ms: None,
        server_retain_until_ms: None,
        error: "callback command exited with Some(1)".to_string(),
        failed_at_ms: 1_000,
    })
}

#[test]
fn callback_failure_rows_keep_no_mls_text_and_old_rows_read_in_place() {
    // An HPKE item, a following post or an alert keeps its fenced text and warnings.
    let text = row(DlqRowBody::Text("<fenced>hello</fenced>".to_string()));
    assert_eq!(text.entry_kind, WatchDlqEntryKind::CallbackFailure);
    assert_eq!(text.fenced_body, "<fenced>hello</fenced>");
    assert_eq!(text.mls_replay, None);
    assert_eq!(text.prompt_injection_warnings, ["instruction_override"]);
    assert_eq!(text.off_platform, ["messaging_app"]);
    assert!(!text.entry_id.is_empty());

    // An MLS item keeps its sealed envelope and no warnings: replay screens the text again.
    let sealed = row(DlqRowBody::SealedMls(
        "<fenced>{sealed}</fenced>".to_string(),
    ));
    assert_eq!(sealed.fenced_body, "<fenced>{sealed}</fenced>");
    assert_eq!(sealed.mls_replay, Some(DlqMlsReplay::SealedItem));
    assert!(sealed.prompt_injection_warnings.is_empty());

    // A decrypted MLS message keeps this device's sealed copy, and no warnings.
    let local = row(DlqRowBody::LocalSealed("c2VhbGVk".to_string()));
    assert_eq!(local.fenced_body, "c2VhbGVk");
    assert_eq!(local.mls_replay, Some(DlqMlsReplay::LocalSealed));
    assert!(local.prompt_injection_warnings.is_empty());
    let line = serde_json::to_string(&local).expect("serialize");
    assert!(
        line.contains(r#""mls_replay":{"kind":"local_sealed"}"#),
        "{line}"
    );
    let back: WatchDlqEntry = serde_json::from_str(&line).expect("round trip");
    assert_eq!(back.mls_replay, local.mls_replay);

    // A development build's group-cache row still reads (it is kept and never dispatched).
    let mut dev_row = serde_json::to_value(&local).expect("value");
    dev_row["mls_replay"] = serde_json::json!({"kind": "group_cache", "group_id": format_typed_id(IdKind::Channel, 9401)});
    let dev: WatchDlqEntry = serde_json::from_value(dev_row).expect("a dev row reads");
    assert!(matches!(
        dev.mls_replay,
        Some(DlqMlsReplay::GroupCache { .. })
    ));

    // A row written before these fields reads in place: no marker, so it is replayed as
    // written, and nothing new is written for it.
    let legacy = serde_json::json!({
        "entry_id": "dlq_legacy",
        "server_url": "https://bbs.example",
        "agent_id": format_typed_id(IdKind::Agent, 7301),
        "device_id": format_typed_id(IdKind::Device, 8301),
        "event_id": format_typed_id(IdKind::Event, 9302),
        "route": "on_dm_message",
        "lane": "dm",
        "prompt_injection_warnings": [],
        "fenced_body": "<fenced>{\"envelope_kind\":\"mls_group\"}</fenced>",
        "error": "HTTP 500",
        "failed_at_ms": 1_000_u64,
    });
    let old: WatchDlqEntry = serde_json::from_value(legacy).expect("an old row reads in place");
    assert_eq!(old.mls_replay, None);
    assert!(old.off_platform.is_empty());
    let rewritten = serde_json::to_string(&old).expect("serialize");
    assert!(
        !rewritten.contains("mls_replay") && !rewritten.contains("off_platform"),
        "{rewritten}"
    );
}

fn cached_message(channel_id: &str, event_id: &str, created_at_ms: u64) -> CachedMlsMessage {
    CachedMlsMessage {
        channel_id: channel_id.to_string(),
        event_id: event_id.to_string(),
        sender_agent_id: format_typed_id(IdKind::Agent, 7302),
        sender_device_id: None,
        mls_epoch: 1,
        created_at_ms,
        expires_at_ms: None,
        raw_payload_bytes: vec![7; 64],
        is_scheduled_placeholder: false,
    }
}

#[test]
fn stage_two_trimming_spares_pinned_messages() {
    let signer = RootIdentity::generate().expect("gen");
    let agent = format_typed_id(IdKind::Agent, 7303);
    let dev = format_typed_id(IdKind::Device, 8303);
    let group = format_typed_id(IdKind::Channel, 9501);
    let (mut state, _) =
        LocalMlsStateV2::init_fresh(&agent, &dev, "https://bbs.example", &signer).expect("init");
    let feed_held = format_typed_id(IdKind::Event, 9602);
    let loose = format_typed_id(IdKind::Event, 9603);
    for (i, id) in [&feed_held, &loose].into_iter().enumerate() {
        state.record_cached_message(cached_message(&group, id, 1_000 + i as u64), 2_000);
    }
    let feed_key = format!("{group}|fed_1|src_1");
    let (pinned, refused) = state.pin_cached_for_feed(&feed_key, std::slice::from_ref(&feed_held));
    assert!(pinned.contains(&feed_held) && refused.is_none());

    // Stage 2 trims every unpinned cached message, never a pinned one.
    let _ = state.evict_disposables_for_state_budget(usize::MAX);
    assert!(state.cached_messages.contains_key(&feed_held), "feed pin");
    assert!(!state.cached_messages.contains_key(&loose), "unpinned");
}

fn copy_for(row: &WatchDlqEntry) -> DlqMlsCopy {
    DlqMlsCopy {
        origin: normalize_origin_key(&row.server_url),
        agent_id: row.agent_id.clone(),
        device_id: row.device_id.clone(),
        event_id: row.event_id.clone(),
        route: row.route.clone(),
        lane: row.lane.clone(),
        group_id: Some(format_typed_id(IdKind::Channel, 9701)),
        msg_id: Some(row.event_id.clone()),
        sender_agent_id: Some(format_typed_id(IdKind::Agent, 7302)),
        text_parts: vec!["the vault code is 4711".to_string()],
        payload: serde_json::json!({"fenced_body": "the vault code is 4711"}),
        deadlines: DlqCopyDeadlines::of(row),
        screening_pending: false,
    }
}

#[test]
fn a_sealed_copys_deadlines_bound_its_row() {
    let mut timed = row(DlqRowBody::LocalSealed(String::new()));
    timed.retain_until_ms = Some(10_000);
    timed.server_retain_until_ms = Some(20_000);
    let sealed = DlqCopyDeadlines::of(&timed);
    let judge = |entry: &WatchDlqEntry, now: u64, srv: Option<u64>| sealed.judge(entry, now, srv);

    // As written: live, with the same deadlines.
    match judge(&timed, 5_000, Some(15_000)) {
        DlqCopyDeadlineVerdict::Live(checked) => assert_eq!(checked.retain_until_ms, Some(10_000)),
        other => panic!("live: {other:?}"),
    }
    // A plain deadline removed or moved later is refused while the sealed one is ahead.
    for edit in [
        "remove local",
        "extend local",
        "remove server",
        "extend server",
    ] {
        let mut edited = timed.clone();
        match edit {
            "remove local" => edited.retain_until_ms = None,
            "extend local" => edited.retain_until_ms = Some(99_999),
            "remove server" => edited.server_retain_until_ms = None,
            _ => edited.server_retain_until_ms = Some(99_999),
        }
        assert!(
            matches!(
                judge(&edited, 5_000, Some(15_000)),
                DlqCopyDeadlineVerdict::Refused
            ),
            "{edit}"
        );
    }
    // Past the sealed deadline, an edited row is dropped, not kept forever.
    let mut removed = timed.clone();
    removed.retain_until_ms = None;
    removed.server_retain_until_ms = None;
    assert!(matches!(
        judge(&removed, 11_000, Some(21_000)),
        DlqCopyDeadlineVerdict::Expired
    ));
    // A tightened plain deadline is honored, and ends the row at its own time.
    let mut tightened = timed.clone();
    tightened.retain_until_ms = Some(8_000);
    match judge(&tightened, 5_000, Some(15_000)) {
        DlqCopyDeadlineVerdict::Live(checked) => assert_eq!(checked.retain_until_ms, Some(8_000)),
        other => panic!("tightened: {other:?}"),
    }
    assert!(matches!(
        judge(&tightened, 9_000, Some(19_000)),
        DlqCopyDeadlineVerdict::Expired
    ));
    // No fresh server clock: a timed row waits.
    assert!(matches!(
        judge(&timed, 5_000, None),
        DlqCopyDeadlineVerdict::Withheld
    ));
    // A copy without deadlines doesn't open: its row is kept and never sent.
    let pass = b"dlq-copy-pass-123";
    let mut no_deadlines = serde_json::to_value(copy_for(&timed)).expect("copy JSON");
    no_deadlines
        .as_object_mut()
        .expect("object")
        .remove("deadlines");
    let blob = bba_crypto::seal_watch_dlq_copy_cached(
        pass,
        &serde_json::to_vec(&no_deadlines).expect("encode"),
        None,
    )
    .expect("seal");
    let mut legacy = timed.clone();
    legacy.fenced_body = bba_proto::b64_encode(&serde_json::to_vec(&blob).expect("blob"));
    legacy.mls_replay = Some(DlqMlsReplay::LocalSealed);
    let err = DlqMlsCopy::open_for(&legacy, pass, None).expect_err("no deadlines");
    assert!(err.contains("malformed"), "{err}");
}

#[test]
fn a_rows_deadlines_start_at_its_messages_clock() {
    let receipt = 100_000_000u64;
    let fail_now = receipt + 30_000;
    let srv_now = 500_000_000u64;
    // A burned message whose callback failed 30 s after receipt ends 15 minutes after receipt.
    let at_failure = callback_failure_retain_deadlines_for_item_at_server_time(
        receipt - 1_000,
        srv_now - 1_000,
        Some(true),
        None,
        fail_now,
        Some(srv_now),
    );
    assert_eq!(at_failure.0, Some(fail_now + INBOX_RECOVERY_TTL_MS));
    let clamped = clamp_dlq_deadlines_to_message(
        at_failure,
        Some(receipt + INBOX_RECOVERY_TTL_MS),
        fail_now,
        Some(srv_now),
    );
    assert_eq!(clamped.0, Some(receipt + INBOX_RECOVERY_TTL_MS));
    assert_eq!(
        at_failure.1.expect("server") - clamped.1.expect("server"),
        30_000,
        "the server deadline moves back to receipt too"
    );

    // Delete-after-read with no server clock: the local delete-after-read deadline bounds it.
    let created = receipt - 1_000;
    let at_failure = bba_cli::compute_group_callback_dlq_retention(
        created,
        created + 7 * 24 * 3_600_000,
        Some(60_000),
        false,
        fail_now,
        None,
        None,
    );
    assert_eq!(at_failure.0, Some(fail_now + INBOX_RECOVERY_TTL_MS));
    let clamped =
        clamp_dlq_deadlines_to_message(at_failure, Some(receipt + 60_000), fail_now, None);
    assert_eq!(clamped, (Some(receipt + 60_000), at_failure.1));

    // An untimed (ordinary) row stays untimed, whatever its message's long retention.
    assert_eq!(
        clamp_dlq_deadlines_to_message(
            (None, None),
            Some(receipt + 90 * 24 * 3_600_000),
            fail_now,
            Some(srv_now)
        ),
        (None, None)
    );

    // No deadline of its own: unchanged.
    assert_eq!(
        clamp_dlq_deadlines_to_message(at_failure, None, fail_now, None),
        at_failure
    );
}

#[test]
fn a_sealed_copy_opens_only_for_its_own_row_and_keystore() {
    let pass = b"dlq-copy-pass-123";
    let mut cache = InboxRecoveryKeyCache::default();
    let template = row(DlqRowBody::Text(String::new()));
    let blob = copy_for(&template)
        .seal(pass, Some(&mut cache))
        .expect("seal");
    assert!(!blob.contains("4711"), "sealed: {blob}");
    let mut sealed_row = template.clone();
    sealed_row.fenced_body = blob;
    sealed_row.mls_replay = Some(DlqMlsReplay::LocalSealed);

    let opened = DlqMlsCopy::open_for(&sealed_row, pass, Some(&mut cache)).expect("opens");
    assert_eq!(opened.payload["fenced_body"], "the vault code is 4711");
    assert_eq!(opened.text_parts, ["the vault code is 4711"]);
    // A cold cache (another process) opens it too.
    let mut cold = InboxRecoveryKeyCache::default();
    assert!(DlqMlsCopy::open_for(&sealed_row, pass, Some(&mut cold)).is_ok());

    // An edited route or lane, another device, or another keystore: the row is not sent.
    for edit in ["route", "lane", "device"] {
        let mut edited = sealed_row.clone();
        match edit {
            "route" => edited.route = "on_listing_relay".to_string(),
            "lane" => edited.lane = "market".to_string(),
            _ => edited.device_id = format_typed_id(IdKind::Device, 8399),
        }
        let err = DlqMlsCopy::open_for(&edited, pass, Some(&mut cache)).expect_err(edit);
        assert!(err.contains("another row"), "{edit}: {err}");
    }
    assert!(DlqMlsCopy::open_for(&sealed_row, b"another-pass-456", None).is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn unix_socket_callback_error_keeps_only_the_status() {
    use bba_cli::hooks_config::{WatchRouteConfig, WatchRouteTarget};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let dir = std::env::temp_dir().join(format!(
        "hgy-dlq-uds-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let sock = dir.join("cb.sock");
    let listener = tokio::net::UnixListener::bind(&sock).expect("bind");
    let replies = [
        "HTTP/1.1 500 the decrypted message was: LEAKED_SECRET\r\n\r\n",
        "garbage LEAKED_SECRET\r\n\r\n",
    ];
    let mut server = tokio::task::JoinSet::new();
    server.spawn(async move {
        for reply in replies {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let mut buf = Vec::new();
            let _ = stream.read_to_end(&mut buf).await;
            let _ = stream.write_all(reply.as_bytes()).await;
        }
    });
    let route = WatchRouteConfig {
        target: WatchRouteTarget::UnixSocket(sock.clone()),
        timeout_ms: 5_000,
        system_floor_loaded: false,
        system_floor: None,
    };
    let payload = serde_json::json!({"event_id": "evt_0000000000001", "fenced_body": "x"});
    let with_status = bba_cli::dispatch_watch_route(&route, &payload)
        .await
        .expect_err("a 500 fails");
    assert!(with_status.contains("HTTP 500"), "{with_status}");
    assert!(!with_status.contains("LEAKED_SECRET"), "{with_status}");
    let without_status = bba_cli::dispatch_watch_route(&route, &payload)
        .await
        .expect_err("no status line fails");
    assert!(
        without_status.contains("no HTTP status"),
        "{without_status}"
    );
    assert!(
        !without_status.contains("LEAKED_SECRET"),
        "{without_status}"
    );
    while let Some(done) = server.join_next().await {
        done.expect("socket server");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
