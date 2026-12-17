//! `hgy watch` dead-letter rows for MLS messages, and what this device keeps for them:
//! - every writer builds its row with `WatchDlqEntry::callback_failure`: an MLS item keeps its
//!   sealed envelope and a group message only a pointer, so a message's text never reaches the
//!   file; rows written before the change read in place and are replayed as written;
//! - a cached message a dead-letter row points at is pinned: neither Stage-2 trimming nor room
//!   eviction drops it, and the pin goes once no row points at it;
//! - a Unix-socket callback's failure keeps only the status, never the reply's own text.

#![allow(clippy::expect_used, clippy::panic, reason = "test assertions")]

use bba_cli::hooks_state::{
    CallbackFailureRow, DlqMlsReplay, DlqRowBody, WatchDlqEntry, WatchDlqEntryKind,
};
use bba_cli::mls_state::{CachedMlsMessage, LocalMlsStateV2, dead_letter_pin_key};
use bba_crypto::RootIdentity;
use bba_proto::{IdKind, format_typed_id};
use std::collections::BTreeSet;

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

    // A group message the groups worker read keeps only where to read it back.
    let group_id = format_typed_id(IdKind::Channel, 9401);
    let cached = row(DlqRowBody::GroupCache {
        group_id: group_id.clone(),
    });
    assert!(cached.fenced_body.is_empty(), "no text: {cached:?}");
    assert!(cached.prompt_injection_warnings.is_empty());
    assert_eq!(
        cached.group_cache_ref(),
        Some((group_id.as_str(), cached.event_id.as_str()))
    );
    let line = serde_json::to_string(&cached).expect("serialize");
    assert!(
        line.contains(r#""mls_replay":{"kind":"group_cache","group_id":"#),
        "{line}"
    );
    let back: WatchDlqEntry = serde_json::from_str(&line).expect("round trip");
    assert_eq!(back.mls_replay, cached.mls_replay);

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
fn stage_two_trimming_and_room_eviction_spare_dead_letter_pins() {
    let signer = RootIdentity::generate().expect("gen");
    let agent = format_typed_id(IdKind::Agent, 7303);
    let dev = format_typed_id(IdKind::Device, 8303);
    let group = format_typed_id(IdKind::Channel, 9501);
    let (mut state, _) =
        LocalMlsStateV2::init_fresh(&agent, &dev, "https://bbs.example", &signer).expect("init");
    let held = format_typed_id(IdKind::Event, 9601);
    let feed_held = format_typed_id(IdKind::Event, 9602);
    let loose = format_typed_id(IdKind::Event, 9603);
    for (i, id) in [&held, &feed_held, &loose].into_iter().enumerate() {
        state.record_cached_message(cached_message(&group, id, 1_000 + i as u64), 2_000);
    }
    let dlq_key = dead_letter_pin_key(&group);
    assert_eq!(dlq_key, format!("dlq|{group}"));
    let feed_key = format!("{group}|fed_1|src_1");
    let (pinned, refused) = state.pin_cached_for_feed(&dlq_key, std::slice::from_ref(&held));
    assert!(pinned.contains(&held) && refused.is_none());
    let (pinned, refused) = state.pin_cached_for_feed(&feed_key, std::slice::from_ref(&feed_held));
    assert!(pinned.contains(&feed_held) && refused.is_none());

    // Stage 2 trims every unpinned cached message, never a pinned one.
    let _ = state.evict_disposables_for_state_budget(usize::MAX);
    assert!(state.cached_messages.contains_key(&held), "dead-letter pin");
    assert!(state.cached_messages.contains_key(&feed_held), "feed pin");
    assert!(!state.cached_messages.contains_key(&loose), "unpinned");

    // A row still points at the held message: its pin stays.
    let referenced: BTreeSet<(String, String)> = [(group.clone(), held.clone())].into();
    assert!(!state.retain_dead_letter_pins(&referenced));
    assert!(state.feed_pins_for(&dlq_key).contains(&held));

    // No row points at it any more: the pin goes, and the feed's pin is untouched.
    assert!(state.retain_dead_letter_pins(&BTreeSet::new()));
    assert!(state.feed_pins_for(&dlq_key).is_empty());
    assert!(state.feed_pins_for(&feed_key).contains(&feed_held));
    let _ = state.evict_disposables_for_state_budget(usize::MAX);
    assert!(!state.cached_messages.contains_key(&held), "unpinned now");
    assert!(state.cached_messages.contains_key(&feed_held));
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
