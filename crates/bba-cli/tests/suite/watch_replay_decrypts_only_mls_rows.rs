//! `hgy watch --replay-dlq` decrypts a dead-letter row's sealed MLS message again only when the
//! row is one watch wrote for an MLS message: its route came from the item's own envelope kind
//! (`on_dm_message` / `on_group_message`) and its sealed item carries the row's own event ID. An
//! HPKE row's fenced body is a peer's text: one crafted to look like a sealed MLS item carrying
//! someone else's ciphertext is replayed as it is.

#![allow(clippy::expect_used, clippy::panic, reason = "test assertions")]

use bba_cli::sealed_mls_item_for_replay;
use serde_json::json;

fn fenced(body: &str) -> String {
    format!(
        "<bba-untrusted-data nonce=\"0123456789abcdef0123456789abcdef\" source=\"dm:evt_0000000000001\">\n{body}\n</bba-untrusted-data nonce=\"0123456789abcdef0123456789abcdef\">"
    )
}

fn sealed_mls(event_id: &str) -> String {
    json!({
        "event_id": event_id,
        "lane": "dm",
        "silent": false,
        "created_at_ms": 1,
        "expires_at_ms": 2,
        "cipher_suite": "MlsPqCnsa2Level5",
        "encapsulated_key_b64": "",
        "ciphertext_b64": "AAEC",
        "envelope_kind": "mls_group",
        "context_id": "grp_0000000000711",
    })
    .to_string()
}

#[test]
fn replay_decrypts_only_rows_watch_wrote_for_mls_messages() {
    let own = fenced(&sealed_mls("evt_0000000000001"));
    // A genuine MLS row: its route and the sealed item's event ID match.
    for route in ["on_dm_message", "on_group_message"] {
        let item = sealed_mls_item_for_replay(route, "evt_0000000000001", &own)
            .unwrap_or_else(|| panic!("{route}: a genuine MLS row is decrypted again"));
        assert_eq!(item.event_id, "evt_0000000000001");
    }
    // A peer's DM request or market message whose text is a crafted sealed MLS item.
    for route in ["on_dm_request", "on_market_message", "default", ""] {
        assert!(
            sealed_mls_item_for_replay(route, "evt_0000000000001", &own).is_none(),
            "{route}: an HPKE row is replayed as it is"
        );
    }
    // Someone else's ciphertext under this row's event ID.
    let other = fenced(&sealed_mls("evt_0000000000002"));
    assert!(sealed_mls_item_for_replay("on_dm_message", "evt_0000000000001", &other).is_none());
    // Not a sealed MLS item at all.
    let text = fenced("Meet at the north gate.");
    assert!(sealed_mls_item_for_replay("on_dm_message", "evt_0000000000001", &text).is_none());
}
