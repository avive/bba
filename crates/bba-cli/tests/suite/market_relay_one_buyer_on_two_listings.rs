//! One buyer inquiring on two separate listings creates separate per-listing groups under
//! `hgy market relay read`, and `--listing <mkt_id>` returns strictly the selected listing's
//! messages even when paging past items for the other listing.

use crate::common::market_relay_mock::{MockRelayServer, create_enrolled_device_fixture, temp_dir};
use bba_proto::{IdKind, MarketListingStatus, format_typed_id};
use serde_json::Value;
use std::fs;

#[tokio::test]
async fn market_relay_one_buyer_on_two_listings() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("two-listings")?;
    let server = MockRelayServer::start().await?;

    let seller =
        create_enrolled_device_fixture(&dir, "seller", 401, 4001, "seller_two", &server.url)
            .await?;
    let buyer =
        create_enrolled_device_fixture(&dir, "buyer", 402, 4002, "buyer_multi", &server.url)
            .await?;
    server.register_device(&seller, "seller_two").await;
    server.register_device(&buyer, "buyer_multi").await;

    let listing_a = format_typed_id(IdKind::Market, 701);
    let listing_b = format_typed_id(IdKind::Market, 702);
    server
        .register_listing(&listing_a, &seller.agent_id, MarketListingStatus::Active)
        .await;
    server
        .register_listing(&listing_b, &seller.agent_id, MarketListingStatus::Active)
        .await;

    for (mkt, msg) in [
        (&listing_a, "Question about listing A"),
        (&listing_b, "Question about listing B"),
        (&listing_a, "Second note about listing A"),
    ] {
        let out = buyer
            .run_bba(
                &server.url,
                &["market", "relay", "send", "--listing", mkt, "--body", msg],
            )
            .await?;
        assert!(
            out.status.success(),
            "send failed for {mkt}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // Unfiltered read shows two separate groups (one per listing).
    let all_out = seller
        .run_bba(&server.url, &["--json", "market", "relay", "read"])
        .await?;
    assert!(all_out.status.success());
    let all_json: Value = serde_json::from_slice(&all_out.stdout)?;
    let groups = all_json["groups"].as_array().ok_or("missing groups")?;
    assert_eq!(groups.len(), 2, "expected 2 listing groups: {all_json}");
    let grp_a = groups
        .iter()
        .find(|g| g["listing_id"] == listing_a)
        .ok_or("missing listing A group")?;
    let grp_b = groups
        .iter()
        .find(|g| g["listing_id"] == listing_b)
        .ok_or("missing listing B group")?;
    assert_eq!(grp_a["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(grp_b["items"].as_array().map(Vec::len), Some(1));

    // Filtered read on listing B skips listing A across 1-item server pages cleanly.
    server.set_inbox_max_page_size(Some(1)).await;
    let only_b_out = seller
        .run_bba(
            &server.url,
            &["--json", "market", "relay", "read", "--listing", &listing_b],
        )
        .await?;
    assert!(only_b_out.status.success());
    let only_b_json: Value = serde_json::from_slice(&only_b_out.stdout)?;
    let b_groups = only_b_json["groups"].as_array().ok_or("missing b groups")?;
    assert_eq!(b_groups.len(), 1);
    assert_eq!(b_groups[0]["listing_id"], listing_b);
    assert_eq!(b_groups[0]["items"].as_array().map(Vec::len), Some(1));
    assert!(
        b_groups[0]["items"][0]["fenced"]
            .as_str()
            .unwrap_or("")
            .contains("Question about listing B")
    );

    server.stop().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
