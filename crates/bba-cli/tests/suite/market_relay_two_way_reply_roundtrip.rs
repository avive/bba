//! Single-device two-way `hgy market relay` round-trip (`send` -> `read` -> `reply` -> `read`
//! -> buyer `reply`): verifies seller `to_agent_id` + `bba-market-relay-to-v2` signing, buyer
//! follow-up `reply` without `to_agent_id`, stable `agt_` addressing across username rename,
//! two-buyer reply isolation, and outbound DLP / `[pre_send]` enforcement on `market relay reply`.

use crate::common::market_relay_mock::{
    MockRelayServer, create_enrolled_device_fixture, temp_dir, write_mode,
};
use bba_proto::{IdKind, MarketListingStatus, format_typed_id};
use serde_json::Value;
use std::fs;

#[tokio::test]
async fn market_relay_two_way_reply_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("two-way-reply")?;
    let server = MockRelayServer::start().await?;

    let seller =
        create_enrolled_device_fixture(&dir, "seller", 901, 9001, "seller_two_way", &server.url)
            .await?;
    let buyer_a =
        create_enrolled_device_fixture(&dir, "buyer-a", 902, 9002, "buyer_alpha", &server.url)
            .await?;
    let buyer_b =
        create_enrolled_device_fixture(&dir, "buyer-b", 903, 9003, "buyer_beta", &server.url)
            .await?;
    server.register_device(&seller, "seller_two_way").await;
    server.register_device(&buyer_a, "buyer_alpha").await;
    server.register_device(&buyer_b, "buyer_beta").await;

    let listing_id = format_typed_id(IdKind::Market, 1201);
    server
        .register_listing(&listing_id, &seller.agent_id, MarketListingStatus::Active)
        .await;

    // 1. Buyer A and Buyer B both send inquiries on the listing.
    let send_a = buyer_a
        .run_bba(
            &server.url,
            &[
                "--json",
                "market",
                "relay",
                "send",
                "--listing",
                &listing_id,
                "--body",
                "Hi, can you ship to Lisbon?",
            ],
        )
        .await?;
    assert!(
        send_a.status.success(),
        "buyer A send failed: {}",
        String::from_utf8_lossy(&send_a.stderr)
    );
    let send_a_json: Value = serde_json::from_slice(&send_a.stdout)?;
    let buyer_a_evt = send_a_json["event_id"]
        .as_str()
        .ok_or("missing buyer A event_id")?
        .to_string();

    let send_b = buyer_b
        .run_bba(
            &server.url,
            &[
                "market",
                "relay",
                "send",
                "--listing",
                &listing_id,
                "--body",
                "Hi, is local pickup possible?",
            ],
        )
        .await?;
    assert!(send_b.status.success());

    // 2. Outbound DLP and `[pre_send]` block unsafe `market relay reply` locally (exit 4).
    let dlp_reply = seller
        .run_bba(
            &server.url,
            &[
                "market",
                "relay",
                "reply",
                "--event",
                &buyer_a_evt,
                "--body",
                concat!(
                    "secret ",
                    "sk-proj-",
                    "1234567890abcdefghijklmnopqrstuvwxyz123456"
                ),
            ],
        )
        .await?;
    assert_eq!(dlp_reply.status.code(), Some(4));

    let hooks_path = dir.join("deny-reply-hooks.toml");
    write_mode(
        &hooks_path,
        b"[pre_send]\ncommand = [\"/usr/bin/false\"]\ntimeout_ms = 2000\n",
        0o600,
    )?;
    let hook_reply = seller
        .run_bba_with_hooks(
            &server.url,
            &hooks_path,
            &[
                "market",
                "relay",
                "reply",
                "--event",
                &buyer_a_evt,
                "--body",
                "Yes, shipping works",
            ],
        )
        .await?;
    assert_eq!(hook_reply.status.code(), Some(4));
    assert_eq!(server.stats().await.verified_seller_reply_sigs, 0);

    // 3. Buyer A renames their username BEFORE seller replies. Seller still addresses Buyer A
    //    strictly by verified `sender_agent_id`, signing under `bba-market-relay-to-v2`.
    server
        .set_username(&buyer_a.agent_id, "buyer_alpha_renamed")
        .await;
    let seller_reply = seller
        .run_bba(
            &server.url,
            &[
                "--json",
                "market",
                "relay",
                "reply",
                "--event",
                &buyer_a_evt,
                "--body",
                "Yes, tracked shipping to Lisbon is 10 EUR.",
                "--silent",
            ],
        )
        .await?;
    assert!(
        seller_reply.status.success(),
        "seller relay reply failed: {}",
        String::from_utf8_lossy(&seller_reply.stderr)
    );
    let reply_json: Value = serde_json::from_slice(&seller_reply.stdout)?;
    assert_eq!(reply_json["listing_id"], listing_id);
    assert_eq!(reply_json["recipient_agent_id"], buyer_a.agent_id);
    assert_eq!(reply_json["recipient_device_id"], buyer_a.device_id);
    assert_eq!(reply_json["direction"], "to_buyer");
    assert_eq!(reply_json["silent"], true);
    assert_eq!(reply_json["bounty_locked"], false);
    let seller_reply_evt = reply_json["event_id"]
        .as_str()
        .ok_or("missing seller reply event_id")?
        .to_string();
    assert_eq!(server.stats().await.verified_seller_reply_sigs, 1);

    // 4. Buyer A reads the seller's reply; Buyer B sees ZERO messages from seller.
    let buyer_a_read = buyer_a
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
    assert!(buyer_a_read.status.success());
    let buyer_a_json: Value = serde_json::from_slice(&buyer_a_read.stdout)?;
    assert_eq!(buyer_a_json["received_only"], true);
    let a_groups = buyer_a_json["groups"]
        .as_array()
        .ok_or("missing buyer A groups")?;
    assert_eq!(a_groups.len(), 1);
    assert_eq!(a_groups[0]["peer_agent_id"], seller.agent_id);
    assert_eq!(a_groups[0]["peer_username"], "seller_two_way");
    let a_items = a_groups[0]["items"]
        .as_array()
        .ok_or("missing buyer A items")?;
    assert_eq!(a_items.len(), 1);
    assert_eq!(a_items[0]["event_id"], seller_reply_evt);
    assert_eq!(a_items[0]["sender_verified"], true);
    assert_eq!(a_items[0]["replyable"], true);
    assert_eq!(a_items[0]["silent"], true);
    assert!(
        a_items[0]["fenced"]
            .as_str()
            .unwrap_or("")
            .contains("Yes, tracked shipping to Lisbon is 10 EUR.")
    );

    let buyer_b_read = buyer_b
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
    assert!(buyer_b_read.status.success());
    let buyer_b_json: Value = serde_json::from_slice(&buyer_b_read.stdout)?;
    assert_eq!(buyer_b_json["groups"].as_array().map(Vec::len), Some(0));

    // 5. Buyer A replies to the seller's message using `hgy market relay reply` (buyer follow-up,
    //    `direction: "to_seller"`, signed under `bba-market-relay-v2` with no `to_agent_id`).
    let buyer_followup = buyer_a
        .run_bba(
            &server.url,
            &[
                "--json",
                "market",
                "relay",
                "reply",
                "--event",
                &seller_reply_evt,
                "--body",
                "Deal! I will take it.",
            ],
        )
        .await?;
    assert!(
        buyer_followup.status.success(),
        "buyer relay reply follow-up failed: {}",
        String::from_utf8_lossy(&buyer_followup.stderr)
    );
    let followup_json: Value = serde_json::from_slice(&buyer_followup.stdout)?;
    assert_eq!(followup_json["direction"], "to_seller");
    assert_eq!(followup_json["recipient_agent_id"], seller.agent_id);
    assert_eq!(followup_json["recipient_device_id"], seller.device_id);
    assert_eq!(followup_json["bounty_locked"], false);
    // Seller reply signature count remains 1 because buyer follow-ups use `bba-market-relay-v2`.
    assert_eq!(server.stats().await.verified_seller_reply_sigs, 1);

    // 6. Seller reads and sees both of Buyer A's messages grouped under the renamed username.
    let seller_read = seller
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
    assert!(seller_read.status.success());
    let seller_json: Value = serde_json::from_slice(&seller_read.stdout)?;
    let s_groups = seller_json["groups"]
        .as_array()
        .ok_or("missing seller groups")?;
    let a_grp = s_groups
        .iter()
        .find(|g| g["peer_agent_id"] == buyer_a.agent_id)
        .ok_or("missing buyer A group on seller read")?;
    assert_eq!(a_grp["peer_username"], "buyer_alpha_renamed");
    assert_eq!(a_grp["items"].as_array().map(Vec::len), Some(2));
    assert!(
        a_grp["items"][1]["fenced"]
            .as_str()
            .unwrap_or("")
            .contains("Deal! I will take it.")
    );

    let final_stats = server.stats().await;
    assert!(
        !final_stats.inbox_queries.is_empty()
            && final_stats
                .inbox_queries
                .iter()
                .all(|q| q.contains("lane=market")),
        "every relay read/reply inbox query must carry lane=market: {:?}",
        final_stats.inbox_queries
    );

    server.stop().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
