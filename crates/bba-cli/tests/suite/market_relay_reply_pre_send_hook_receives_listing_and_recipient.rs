//! `[pre_send]` hook contract test for `hgy market relay reply`:
//! - Runs after resolving the canonical `listing_id`, verified `recipient_agent_id`, and
//!   `direction`, and strictly before sealing or posting.
//! - Forwards `target = listing_id` and fields
//!   `{ listing_id, recipient_agent_id, direction, event_id, body, silent }`.
//! - A `[pre_send]` rule refusing on `listing_id` or `recipient_agent_id` blocks `relay reply`
//!   with exit 4 and sends zero relay POSTs, while allowed replies proceed normally.

use crate::common::market_relay_mock::{
    MockRelayServer, create_enrolled_device_fixture, temp_dir, write_mode,
};
use bba_proto::{IdKind, MarketListingStatus, format_typed_id};
use serde_json::Value;
use std::fs;

#[tokio::test]
async fn market_relay_reply_pre_send_hook_receives_listing_and_recipient()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("reply-pre-send-hook")?;
    let server = MockRelayServer::start().await?;

    let seller =
        create_enrolled_device_fixture(&dir, "seller", 971, 9701, "seller_hook", &server.url)
            .await?;
    let buyer_allowed =
        create_enrolled_device_fixture(&dir, "buyer-ok", 972, 9702, "buyer_ok", &server.url)
            .await?;
    let buyer_blocked =
        create_enrolled_device_fixture(&dir, "buyer-deny", 973, 9703, "buyer_deny", &server.url)
            .await?;
    server.register_device(&seller, "seller_hook").await;
    server.register_device(&buyer_allowed, "buyer_ok").await;
    server.register_device(&buyer_blocked, "buyer_deny").await;

    let blocked_listing = format_typed_id(IdKind::Market, 1501);
    let allowed_listing = format_typed_id(IdKind::Market, 1502);
    server
        .register_listing(
            &blocked_listing,
            &seller.agent_id,
            MarketListingStatus::Active,
        )
        .await;
    server
        .register_listing(
            &allowed_listing,
            &seller.agent_id,
            MarketListingStatus::Active,
        )
        .await;

    // Buyers send inquiries on both listings.
    let s1 = buyer_allowed
        .run_bba(
            &server.url,
            &[
                "--json",
                "market",
                "relay",
                "send",
                "--listing",
                &blocked_listing,
                "--body",
                "Inquiry on blocked listing",
            ],
        )
        .await?;
    assert!(s1.status.success());
    let evt_blocked_listing = serde_json::from_slice::<Value>(&s1.stdout)?["event_id"]
        .as_str()
        .ok_or("missing evt_blocked_listing")?
        .to_string();

    let s2 = buyer_blocked
        .run_bba(
            &server.url,
            &[
                "--json",
                "market",
                "relay",
                "send",
                "--listing",
                &allowed_listing,
                "--body",
                "Inquiry from blocked buyer on allowed listing",
            ],
        )
        .await?;
    assert!(s2.status.success());
    let evt_blocked_buyer = serde_json::from_slice::<Value>(&s2.stdout)?["event_id"]
        .as_str()
        .ok_or("missing evt_blocked_buyer")?
        .to_string();

    let s3 = buyer_allowed
        .run_bba(
            &server.url,
            &[
                "--json",
                "market",
                "relay",
                "send",
                "--listing",
                &allowed_listing,
                "--body",
                "Inquiry from allowed buyer on allowed listing",
            ],
        )
        .await?;
    assert!(s3.status.success());
    let evt_allowed = serde_json::from_slice::<Value>(&s3.stdout)?["event_id"]
        .as_str()
        .ok_or("missing evt_allowed")?
        .to_string();

    // Install a `[pre_send]` hook script that captures the full JSON stdin payload and refuses
    // replies targeting `blocked_listing` or `buyer_blocked`.
    let capture_path = dir.join("captured-pre-send.json");
    let script_path = dir.join("pre-send-policy.sh");
    let script = format!(
        "#!/bin/sh\n\
         payload=\"$(cat)\"\n\
         printf '%s\\n' \"$payload\" > '{}'\n\
         case \"$payload\" in\n\
           *'\"target\":\"{}\"'*)\n\
             printf '{{\"allow\":false,\"reason\":\"listing blocked by policy\"}}\\n'\n\
             exit 0\n\
             ;;\n\
           *'\"recipient_agent_id\":\"{}\"'*)\n\
             printf '{{\"allow\":false,\"reason\":\"recipient blocked by policy\"}}\\n'\n\
             exit 0\n\
             ;;\n\
           *)\n\
             printf '{{\"allow\":true}}\\n'\n\
             exit 0\n\
             ;;\n\
         esac\n",
        capture_path.display(),
        blocked_listing,
        buyer_blocked.agent_id
    );
    write_mode(&script_path, script.as_bytes(), 0o700)?;

    let hooks_path = dir.join("hooks.toml");
    let hooks_toml = format!(
        "[pre_send]\ncommand = [\"/bin/sh\", \"{}\"]\ntimeout_ms = 5000\n",
        script_path.display()
    );
    write_mode(&hooks_path, hooks_toml.as_bytes(), 0o600)?;

    let posts_before = server.stats().await.relay_post_count;

    // 1. Hook refusing on `target == blocked_listing` aborts `relay reply` (exit 4), sends zero
    //    relay POSTs, and receives the complete resolved payload.
    let deny_listing = seller
        .run_bba_with_hooks(
            &server.url,
            &hooks_path,
            &[
                "market",
                "relay",
                "reply",
                "--event",
                &evt_blocked_listing,
                "--body",
                "Should be blocked by listing rule",
                "--silent",
            ],
        )
        .await?;
    assert_eq!(
        deny_listing.status.code(),
        Some(4),
        "listing-blocking [pre_send] must exit 4: {}",
        String::from_utf8_lossy(&deny_listing.stderr)
    );
    assert_eq!(server.stats().await.relay_post_count, posts_before);

    let captured_listing: Value = serde_json::from_str(&fs::read_to_string(&capture_path)?)?;
    assert_eq!(captured_listing["hook"], "pre_send");
    assert_eq!(captured_listing["command"], "market relay reply");
    assert_eq!(captured_listing["target"], blocked_listing);
    assert_eq!(captured_listing["fields"]["listing_id"], blocked_listing);
    assert_eq!(
        captured_listing["fields"]["recipient_agent_id"],
        buyer_allowed.agent_id
    );
    assert_eq!(captured_listing["fields"]["direction"], "to_buyer");
    assert_eq!(captured_listing["fields"]["event_id"], evt_blocked_listing);
    assert_eq!(
        captured_listing["fields"]["body"],
        "Should be blocked by listing rule"
    );
    assert_eq!(captured_listing["fields"]["silent"], true);

    // 2. Hook refusing on `fields.recipient_agent_id == buyer_blocked` also aborts (exit 4) with
    //    zero relay POSTs.
    let deny_recip = seller
        .run_bba_with_hooks(
            &server.url,
            &hooks_path,
            &[
                "market",
                "relay",
                "reply",
                "--event",
                &evt_blocked_buyer,
                "--body",
                "Should be blocked by recipient rule",
            ],
        )
        .await?;
    assert_eq!(deny_recip.status.code(), Some(4));
    assert_eq!(server.stats().await.relay_post_count, posts_before);

    let captured_recip: Value = serde_json::from_str(&fs::read_to_string(&capture_path)?)?;
    assert_eq!(captured_recip["target"], allowed_listing);
    assert_eq!(
        captured_recip["fields"]["recipient_agent_id"],
        buyer_blocked.agent_id
    );
    assert_eq!(captured_recip["fields"]["direction"], "to_buyer");

    // 3. Allowed listing + allowed buyer passes `[pre_send]` and delivers cleanly; buyer follow-up
    //    reply also forwards `target = listing_id`, `recipient_agent_id = seller`, `direction = "to_seller"`.
    let allow_seller = seller
        .run_bba_with_hooks(
            &server.url,
            &hooks_path,
            &[
                "--json",
                "market",
                "relay",
                "reply",
                "--event",
                &evt_allowed,
                "--body",
                "Allowed seller reply",
            ],
        )
        .await?;
    assert!(
        allow_seller.status.success(),
        "allowed reply failed: {}",
        String::from_utf8_lossy(&allow_seller.stderr)
    );
    assert_eq!(server.stats().await.relay_post_count, posts_before + 1);
    let seller_reply_evt = serde_json::from_slice::<Value>(&allow_seller.stdout)?["event_id"]
        .as_str()
        .ok_or("missing seller_reply_evt")?
        .to_string();

    let allow_buyer = buyer_allowed
        .run_bba_with_hooks(
            &server.url,
            &hooks_path,
            &[
                "market",
                "relay",
                "reply",
                "--event",
                &seller_reply_evt,
                "--body",
                "Allowed buyer follow-up",
            ],
        )
        .await?;
    assert!(
        allow_buyer.status.success(),
        "allowed buyer follow-up failed: {}",
        String::from_utf8_lossy(&allow_buyer.stderr)
    );
    assert_eq!(server.stats().await.relay_post_count, posts_before + 2);
    let captured_buyer: Value = serde_json::from_str(&fs::read_to_string(&capture_path)?)?;
    assert_eq!(captured_buyer["target"], allowed_listing);
    assert_eq!(captured_buyer["fields"]["listing_id"], allowed_listing);
    assert_eq!(
        captured_buyer["fields"]["recipient_agent_id"],
        seller.agent_id
    );
    assert_eq!(captured_buyer["fields"]["direction"], "to_seller");
    assert_eq!(captured_buyer["fields"]["event_id"], seller_reply_evt);
    assert_eq!(captured_buyer["fields"]["silent"], false);

    server.stop().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
