//! Two independent buyers inquiring on the same listing produce two distinct verified peer groups
//! under `hgy market relay read`, keeping each buyer's messages, IDs, devices, and usernames
//! strictly separated.

use crate::common::market_relay_mock::{MockRelayServer, create_enrolled_device_fixture, temp_dir};
use bba_proto::{IdKind, MarketListingStatus, format_typed_id};
use serde_json::Value;
use std::fs;

#[tokio::test]
async fn market_relay_two_buyers_isolated_groups() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("two-buyers")?;
    let server = MockRelayServer::start().await?;

    let seller =
        create_enrolled_device_fixture(&dir, "seller", 301, 3001, "seller_main", &server.url)
            .await?;
    let buyer_a =
        create_enrolled_device_fixture(&dir, "buyer-a", 302, 3002, "alice_buyer", &server.url)
            .await?;
    let buyer_b =
        create_enrolled_device_fixture(&dir, "buyer-b", 303, 3003, "bob_buyer", &server.url)
            .await?;
    server.register_device(&seller, "seller_main").await;
    server.register_device(&buyer_a, "alice_buyer").await;
    server.register_device(&buyer_b, "bob_buyer").await;

    let listing_id = format_typed_id(IdKind::Market, 601);
    server
        .register_listing(&listing_id, &seller.agent_id, MarketListingStatus::Active)
        .await;

    for (buyer, msg) in [
        (&buyer_a, "Alice offering $50"),
        (&buyer_b, "Bob offering $55"),
        (&buyer_a, "Alice can pick up today"),
    ] {
        let out = buyer
            .run_bba(
                &server.url,
                &[
                    "market",
                    "relay",
                    "send",
                    "--listing",
                    &listing_id,
                    "--body",
                    msg,
                ],
            )
            .await?;
        assert!(
            out.status.success(),
            "send failed for {msg}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let read_out = seller
        .run_bba(
            &server.url,
            &[
                "--json",
                "market",
                "relay",
                "read",
                "--listing",
                &listing_id,
            ],
        )
        .await?;
    assert!(
        read_out.status.success(),
        "seller relay read failed: {}",
        String::from_utf8_lossy(&read_out.stderr)
    );
    let read_json: Value = serde_json::from_slice(&read_out.stdout)?;
    assert_eq!(read_json["received_only"], true);
    let groups = read_json["groups"].as_array().ok_or("missing groups")?;
    assert_eq!(groups.len(), 2, "expected 2 buyer groups: {read_json}");

    let alice_grp = groups
        .iter()
        .find(|g| g["peer_agent_id"] == buyer_a.agent_id)
        .ok_or("missing alice group")?;
    assert_eq!(alice_grp["peer_username"], "alice_buyer");
    let alice_items = alice_grp["items"].as_array().ok_or("missing alice items")?;
    assert_eq!(alice_items.len(), 2);
    assert!(
        alice_items[0]["fenced"]
            .as_str()
            .unwrap_or("")
            .contains("Alice offering $50")
    );
    assert!(
        alice_items[1]["fenced"]
            .as_str()
            .unwrap_or("")
            .contains("Alice can pick up today")
    );
    assert_eq!(alice_items[0]["sender_device_id"], buyer_a.device_id);
    assert_eq!(alice_items[0]["replyable"], true);

    let bob_grp = groups
        .iter()
        .find(|g| g["peer_agent_id"] == buyer_b.agent_id)
        .ok_or("missing bob group")?;
    assert_eq!(bob_grp["peer_username"], "bob_buyer");
    let bob_items = bob_grp["items"].as_array().ok_or("missing bob items")?;
    assert_eq!(bob_items.len(), 1);
    assert!(
        bob_items[0]["fenced"]
            .as_str()
            .unwrap_or("")
            .contains("Bob offering $55")
    );
    assert_eq!(bob_items[0]["sender_device_id"], buyer_b.device_id);
    assert_eq!(bob_items[0]["replyable"], true);

    let stats = server.stats().await;
    assert!(
        !stats.inbox_queries.is_empty()
            && stats
                .inbox_queries
                .iter()
                .all(|q| q.contains("lane=market")),
        "every relay read inbox query must carry lane=market: {:?}",
        stats.inbox_queries
    );

    server.stop().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
