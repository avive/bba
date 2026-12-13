//! `bba market relay send` exits 5 (`NOT_FOUND`) when the listing is `Sold`, `Filled`, `Deleted`,
//! or expired/missing, sending zero `POST /relay` requests.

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

    for closed_status in [
        MarketListingStatus::Sold,
        MarketListingStatus::Filled,
        MarketListingStatus::Deleted,
    ] {
        server
            .set_listing_status(&listing_id, closed_status)
            .await;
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

    // Expired / absent listing returns 404 from `GET /v1/market/listings/{id}` -> exit 5.
    server.remove_listing(&listing_id).await;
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
        0,
        "closed and expired listings must never dispatch POST /relay"
    );

    server.stop().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
