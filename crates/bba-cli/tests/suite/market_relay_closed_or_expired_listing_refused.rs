//! `bba market relay send` exits 5 (`NOT_FOUND`) when the listing is `Sold`, `Filled`, `Deleted`,
//! or expired/missing, sending zero `POST /relay` requests — and `bba market relay read` marks
//! previously received verified messages on closed or expired listings `"replyable": false` while
//! preserving verified sender identity.

use crate::common::market_relay_mock::{
    MockRelayServer, create_enrolled_device_fixture, temp_dir,
};
use bba_proto::{IdKind, MarketListingStatus, format_typed_id};
use serde_json::Value;
use std::fs;

#[tokio::test]
async fn market_relay_closed_or_expired_listing_refused() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = temp_dir("closed-expired")?;
    let server = MockRelayServer::start().await?;

    let seller =
        create_enrolled_device_fixture(&dir, "seller", 501, 5001, "seller_closed", &server.url)
            .await?;
    let buyer =
        create_enrolled_device_fixture(&dir, "buyer", 502, 5002, "buyer_closed", &server.url)
            .await?;
    server.register_device(&seller, "seller_closed").await;
    server.register_device(&buyer, "buyer_closed").await;

    let listing_id = format_typed_id(IdKind::Market, 801);
    server
        .register_listing(&listing_id, &seller.agent_id, MarketListingStatus::Active)
        .await;

    // Buyer sends one verified inquiry while the listing is Active -> seller read shows
    // `sender_verified: true` and `replyable: true`.
    let initial_send = buyer
        .run_bba(
            &server.url,
            &[
                "market",
                "relay",
                "send",
                "--listing",
                &listing_id,
                "--body",
                "Initial inquiry while active",
            ],
        )
        .await?;
    assert!(
        initial_send.status.success(),
        "active inquiry send failed: {}",
        String::from_utf8_lossy(&initial_send.stderr)
    );
    let read_active = seller
        .run_bba(&server.url, &["market", "relay", "read", "--listing", &listing_id])
        .await?;
    assert!(
        read_active.status.success(),
        "active relay read failed: {}",
        String::from_utf8_lossy(&read_active.stderr)
    );
    let active_json: Value = serde_json::from_slice(&read_active.stdout)?;
    assert_eq!(active_json["groups"][0]["items"][0]["sender_verified"], true);
    assert_eq!(active_json["groups"][0]["items"][0]["replyable"], true);
    assert_eq!(server.stats().await.relay_post_count, 1);

    for closed_status in [
        MarketListingStatus::Sold,
        MarketListingStatus::Filled,
        MarketListingStatus::Deleted,
    ] {
        server
            .set_listing_status(&listing_id, closed_status)
            .await;

        // `market relay read` must now report `replyable: false` while keeping `sender_verified: true`.
        let read_closed = seller
            .run_bba(&server.url, &["market", "relay", "read", "--listing", &listing_id])
            .await?;
        assert!(
            read_closed.status.success(),
            "relay read on closed listing ({closed_status:?}) failed: {}",
            String::from_utf8_lossy(&read_closed.stderr)
        );
        let closed_json: Value = serde_json::from_slice(&read_closed.stdout)?;
        let item = &closed_json["groups"][0]["items"][0];
        assert_eq!(item["sender_verified"], true);
        assert_eq!(item["sender_agent_id"], buyer.agent_id);
        assert_eq!(
            item["replyable"], false,
            "closed listing ({closed_status:?}) must mark old relay messages replyable=false: {closed_json}"
        );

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
                    "Still available?",
                ],
            )
            .await?;
        assert_eq!(
            out.status.code(),
            Some(5),
            "closed listing ({closed_status:?}) must exit 5: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let err: Value = serde_json::from_slice(&out.stderr)?;
        assert_eq!(err["code"], "NOT_FOUND");
    }

    // Expired / absent listing returns 404 from `GET /v1/market/listings/{id}` ->
    // `market relay read` marks `replyable: false` and `market relay send` exits 5.
    server.remove_listing(&listing_id).await;
    let read_expired = seller
        .run_bba(&server.url, &["market", "relay", "read", "--listing", &listing_id])
        .await?;
    assert!(
        read_expired.status.success(),
        "relay read on expired/missing listing failed: {}",
        String::from_utf8_lossy(&read_expired.stderr)
    );
    let expired_read_json: Value = serde_json::from_slice(&read_expired.stdout)?;
    assert_eq!(
        expired_read_json["groups"][0]["items"][0]["sender_verified"],
        true
    );
    assert_eq!(
        expired_read_json["groups"][0]["items"][0]["replyable"], false,
        "expired/missing listing must mark old relay messages replyable=false: {expired_read_json}"
    );

    let expired_out = buyer
        .run_bba(
            &server.url,
            &[
                "market",
                "relay",
                "send",
                "--listing",
                &listing_id,
                "--body",
                "Expired listing check",
            ],
        )
        .await?;
    assert_eq!(
        expired_out.status.code(),
        Some(5),
        "expired listing must exit 5: {}",
        String::from_utf8_lossy(&expired_out.stderr)
    );
    let err: Value = serde_json::from_slice(&expired_out.stderr)?;
    assert_eq!(err["code"], "NOT_FOUND");
    assert_eq!(
        server.stats().await.relay_post_count,
        1,
        "closed and expired listings must never dispatch additional POST /relay requests"
    );

    server.stop().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
