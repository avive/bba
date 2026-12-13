//! `hgy market relay send` exits 3 (`FORBIDDEN`) with zero automatic retries when a block exists
//! in either direction (buyer blocked seller OR seller blocked buyer), preserving the uniform
//! direction-neutral refusal message.

use crate::common::market_relay_mock::{
    MockRelayServer, create_enrolled_device_fixture, temp_dir,
};
use bba_proto::{IdKind, MarketListingStatus, format_typed_id};
use serde_json::Value;
use std::fs;

#[tokio::test]
async fn market_relay_blocked_in_either_direction_refused() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = temp_dir("blocked")?;
    let server = MockRelayServer::start().await?;

    let seller =
        create_enrolled_device_fixture(&dir, "seller", 601, 6001, "seller_blk", &server.url)
            .await?;
    let buyer_a =
        create_enrolled_device_fixture(&dir, "buyer-a", 602, 6002, "buyer_blk_a", &server.url)
            .await?;
    let buyer_b =
        create_enrolled_device_fixture(&dir, "buyer-b", 603, 6003, "buyer_blk_b", &server.url)
            .await?;
    server.register_device(&seller, "seller_blk").await;
    server.register_device(&buyer_a, "buyer_blk_a").await;
    server.register_device(&buyer_b, "buyer_blk_b").await;

    let listing_id = format_typed_id(IdKind::Market, 901);
    server
        .register_listing(&listing_id, &seller.agent_id, MarketListingStatus::Active)
        .await;

    // Direction 1: seller blocks buyer_a.
    server.add_block(&seller.agent_id, &buyer_a.agent_id).await;
    let out_a = buyer_a
        .run_bba(
            &server.url,
            &[
                "market",
                "relay",
                "send",
                "--listing",
                &listing_id,
                "--body",
                "Inquiry from buyer blocked by seller",
            ],
        )
        .await?;
    assert_eq!(
        out_a.status.code(),
        Some(3),
        "seller->buyer block must exit 3: {}",
        String::from_utf8_lossy(&out_a.stderr)
    );
    let err_a: Value = serde_json::from_slice(&out_a.stderr)?;
    assert_eq!(err_a["code"], "FORBIDDEN");

    // Direction 2: buyer_b blocks seller.
    server.add_block(&buyer_b.agent_id, &seller.agent_id).await;
    let out_b = buyer_b
        .run_bba(
            &server.url,
            &[
                "market",
                "relay",
                "send",
                "--listing",
                &listing_id,
                "--body",
                "Inquiry from buyer who blocked seller",
            ],
        )
        .await?;
    assert_eq!(
        out_b.status.code(),
        Some(3),
        "buyer->seller block must exit 3: {}",
        String::from_utf8_lossy(&out_b.stderr)
    );
    let err_b: Value = serde_json::from_slice(&out_b.stderr)?;
    assert_eq!(err_b["code"], "FORBIDDEN");

    // Both directions emit the exact same message without revealing who blocked whom, and zero retries.
    assert_eq!(err_a["message"], err_b["message"]);
    assert_eq!(server.stats().await.relay_post_count, 2);

    server.stop().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
