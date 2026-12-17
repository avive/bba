//! Single-device `hgy market relay send` and `hgy market relay read` round-trip:
//! verifies outer ML-DSA-87 `bba-market-relay-v2` signing, verified inner `bba-market-inner-auth-v1`
//! sender attribution, NonceFence framing, live username refresh across account renames, owner
//! refusal, local DLP / `[pre_send]` hook enforcement, cursor walking across non-matching market
//! inbox pages without touching the `hgy watch` cursor, and qualified exit-1 help wording.

use crate::common::market_relay_mock::{
    MockRelayServer, create_enrolled_device_fixture, now_unix_ms, temp_dir, write_mode,
};
use bba_proto::{
    CipherSuiteId, IdKind, MarketListingStatus, SealedInboxItemDto, b64_encode, format_typed_id,
};
use serde_json::Value;
use std::fs;
use std::process::Command as StdCommand;

#[tokio::test]
async fn market_relay_verified_send_and_read_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("verified-roundtrip")?;
    let server = MockRelayServer::start().await?;

    let seller =
        create_enrolled_device_fixture(&dir, "seller", 101, 1001, "seller_one", &server.url)
            .await?;
    let buyer =
        create_enrolled_device_fixture(&dir, "buyer", 202, 2001, "buyer_one", &server.url).await?;
    server.register_device(&seller, "seller_one").await;
    server.register_device(&buyer, "buyer_one").await;

    let listing_id = format_typed_id(IdKind::Market, 501);
    server
        .register_listing(&listing_id, &seller.agent_id, MarketListingStatus::Active)
        .await;

    // 1. Check `hgy help --json` exit-1 meaning qualifies retry advice with `retryable is false`.
    let help_out = StdCommand::new(env!("CARGO_BIN_EXE_hgy"))
        .args(["help", "--json"])
        .output()?;
    assert!(help_out.status.success());
    let help_json: Value = serde_json::from_slice(&help_out.stdout)?;
    let exit1_meaning = help_json["exit_codes"]
        .as_array()
        .and_then(|arr| arr.iter().find(|e| e["code"] == 1))
        .and_then(|e| e["meaning"].as_str())
        .unwrap_or("");
    assert!(
        exit1_meaning.contains("retryable is false"),
        "exit code 1 help meaning must qualify retryable: false, got: {exit1_meaning}"
    );
    let send_help = help_json["commands"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|c| c["path"] == serde_json::json!(["market", "relay", "send"]))
        })
        .ok_or("market relay send missing from help JSON")?;
    assert!(
        send_help["summary"]
            .as_str()
            .unwrap_or("")
            .contains("username and agent ID"),
        "market relay send help must state peer sees username and agent ID: {send_help}"
    );

    // 2. Listing owner calling `market relay send` fails locally with exit 2 pointing to `relay reply`.
    let owner_send = seller
        .run_bba(
            &server.url,
            &[
                "market",
                "relay",
                "send",
                "--listing",
                &listing_id,
                "--body",
                "talking to myself",
            ],
        )
        .await?;
    assert_eq!(
        owner_send.status.code(),
        Some(2),
        "owner send must exit 2: {}",
        String::from_utf8_lossy(&owner_send.stderr)
    );
    let owner_err: Value = serde_json::from_slice(&owner_send.stderr)?;
    assert!(
        owner_err["message"]
            .as_str()
            .unwrap_or("")
            .contains("relay reply"),
        "owner send refusal should point to relay reply: {owner_err}"
    );

    // 3. Outbound DLP blocks secrets locally with exit 4 before sending.
    let dlp_send = buyer
        .run_bba(
            &server.url,
            &[
                "market",
                "relay",
                "send",
                "--listing",
                &listing_id,
                "--body",
                concat!(
                    "my key is ",
                    "sk-proj-",
                    "1234567890abcdefghijklmnopqrstuvwxyz123456"
                ),
            ],
        )
        .await?;
    assert_eq!(
        dlp_send.status.code(),
        Some(4),
        "outbound DLP must block secret with exit 4: {}",
        String::from_utf8_lossy(&dlp_send.stderr)
    );

    // 4. `[pre_send]` hook denies `"market relay send"` with exit 4 before sending.
    let hooks_path = dir.join("deny-hooks.toml");
    write_mode(
        &hooks_path,
        b"[pre_send]\ncommand = [\"/usr/bin/false\"]\ntimeout_ms = 2000\n",
        0o600,
    )?;
    let hook_send = buyer
        .run_bba_with_hooks(
            &server.url,
            &hooks_path,
            &[
                "market",
                "relay",
                "send",
                "--listing",
                &listing_id,
                "--body",
                "ordinary inquiry",
            ],
        )
        .await?;
    assert_eq!(
        hook_send.status.code(),
        Some(4),
        "[pre_send] deny must exit 4: {}",
        String::from_utf8_lossy(&hook_send.stderr)
    );
    assert_eq!(
        server.stats().await.relay_post_count,
        0,
        "local refusals must send zero POST /relay requests"
    );

    // 5. Buyer sends first inquiry and a silent follow-up.
    let send1 = buyer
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
                "Is the mechanical keyboard still available?",
            ],
        )
        .await?;
    assert!(
        send1.status.success(),
        "buyer relay send failed: {}",
        String::from_utf8_lossy(&send1.stderr)
    );
    let send1_json: Value = serde_json::from_slice(&send1.stdout)?;
    assert_eq!(send1_json["listing_id"], listing_id);
    assert_eq!(send1_json["recipient_agent_id"], seller.agent_id);
    assert_eq!(send1_json["recipient_device_id"], seller.device_id);
    assert_eq!(send1_json["direction"], "to_seller");
    assert_eq!(send1_json["silent"], false);
    assert_eq!(send1_json["bounty_locked"], false);
    let evt1 = send1_json["event_id"]
        .as_str()
        .ok_or("missing event_id")?
        .to_string();

    // Inject non-matching `rfq_quote` items between buyer messages to test cursor walking across
    // pages with no matching listing_relay items.
    for filler_id in 50u64..53u64 {
        server
            .push_inbox_item(
                &seller.agent_id,
                SealedInboxItemDto {
                    event_id: format_typed_id(IdKind::Event, filler_id),
                    lane: "market".to_string(),
                    silent: false,
                    created_at_ms: now_unix_ms(),
                    expires_at_ms: now_unix_ms() + 86_400_000,
                    cipher_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
                    encapsulated_key_b64: b64_encode(&[1u8; 32]),
                    ciphertext_b64: b64_encode(&[2u8; 32]),
                    device_seals: Vec::new(),
                    envelope_kind: Some("rfq_quote".to_string()),
                    context_id: Some(format_typed_id(IdKind::Rfq, 900)),
                    dm_initiator_agent_id: None,
                    dm_recipient_agent_id: None,
                    burned_on_read: None,
                    disappearing: None,
                    msg_id: None,
                },
            )
            .await;
    }

    let send2 = buyer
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
                "Can pick up tomorrow afternoon.",
                "--silent",
            ],
        )
        .await?;
    assert!(
        send2.status.success(),
        "buyer silent follow-up failed: {}",
        String::from_utf8_lossy(&send2.stderr)
    );
    let send2_json: Value = serde_json::from_slice(&send2.stdout)?;
    assert_eq!(send2_json["silent"], true);
    let evt2 = send2_json["event_id"]
        .as_str()
        .ok_or("missing event_id 2")?
        .to_string();

    let stats_after_send = server.stats().await;
    assert_eq!(stats_after_send.relay_post_count, 2);
    assert_eq!(stats_after_send.verified_outer_sigs, 2);

    // Plant a sentinel watch cursor file inside seller's HOME and assert `relay read` never alters it.
    let watch_cursor_dir = seller.home_dir.join(".hgy");
    fs::create_dir_all(&watch_cursor_dir)?;
    let watch_cursor_file = watch_cursor_dir.join("watch-cursor.json");
    fs::write(&watch_cursor_file, b"{\"sentinel\":true}")?;

    // Force small 2-item server pages so `relay read` must follow cursors across non-matching pages.
    server.set_inbox_max_page_size(Some(2)).await;

    // Also plant a `social`-lane item in seller's inbox to prove `relay read` explicitly queries
    // `lane=market` (and the mock enforces lane separation like the real server).
    server
        .push_inbox_item(
            &seller.agent_id,
            SealedInboxItemDto {
                event_id: format_typed_id(IdKind::Event, 15),
                lane: "social".to_string(),
                silent: false,
                created_at_ms: now_unix_ms(),
                expires_at_ms: now_unix_ms() + 86_400_000,
                cipher_suite: seller.hpke_suite,
                encapsulated_key_b64: b64_encode(&[3u8; 32]),
                ciphertext_b64: b64_encode(&[4u8; 32]),
                device_seals: Vec::new(),
                envelope_kind: Some("listing_relay".to_string()),
                context_id: Some(listing_id.clone()),
                dm_initiator_agent_id: None,
                dm_recipient_agent_id: None,
                burned_on_read: None,
                disappearing: None,
                msg_id: None,
            },
        )
        .await;

    // 6. Seller reads received relays (with default filter enabled).
    let keys_before_read = *server
        .stats()
        .await
        .keys_fetch_by_agent
        .get(&buyer.agent_id)
        .unwrap_or(&0);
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
    assert_eq!(read_json["has_more"], false);
    assert!(read_json["next_cursor"].is_null());
    assert_eq!(read_json["cursor_truncated"], false);
    let groups = read_json["groups"]
        .as_array()
        .ok_or("missing groups array")?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["listing_id"], listing_id);
    assert_eq!(groups[0]["peer_agent_id"], buyer.agent_id);
    assert_eq!(groups[0]["peer_username"], "buyer_one");
    let items = groups[0]["items"].as_array().ok_or("missing items array")?;
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["event_id"], evt1);
    assert_eq!(items[0]["sender_agent_id"], buyer.agent_id);
    assert_eq!(items[0]["sender_device_id"], buyer.device_id);
    assert_eq!(items[0]["sender_username"], "buyer_one");
    assert_eq!(items[0]["sender_verified"], true);
    assert_eq!(items[0]["replyable"], true);
    assert_eq!(items[0]["silent"], false);
    let fenced0 = items[0]["fenced"].as_str().ok_or("missing fenced 0")?;
    assert!(
        fenced0.contains("<bba-untrusted-data nonce=\"")
            && fenced0.contains("Is the mechanical keyboard still available?"),
        "expected nonce-fenced body: {fenced0}"
    );
    assert_eq!(items[1]["event_id"], evt2);
    assert_eq!(items[1]["silent"], true);
    assert!(
        items[1]["fenced"]
            .as_str()
            .unwrap_or("")
            .contains("Can pick up tomorrow afternoon.")
    );

    // Watch cursor file must remain completely untouched, every inbox query must carry
    // `lane=market`, and reading both messages from the same buyer costs strictly 1 `/keys` fetch.
    assert_eq!(
        fs::read(&watch_cursor_file)?,
        b"{\"sentinel\":true}",
        "market relay read must never modify watch cursor"
    );
    let stats_after_read = server.stats().await;
    assert!(
        !stats_after_read.inbox_queries.is_empty()
            && stats_after_read
                .inbox_queries
                .iter()
                .all(|q| q.contains("lane=market")),
        "every relay read inbox query must pass lane=market: {:?}",
        stats_after_read.inbox_queries
    );
    let keys_after_read = *stats_after_read
        .keys_fetch_by_agent
        .get(&buyer.agent_id)
        .unwrap_or(&0);
    assert_eq!(
        keys_after_read - keys_before_read,
        1,
        "two messages from one buyer in a single read must cost 1 /keys lookup"
    );

    // 7. Pagination with `--limit 1` + `--since <next_cursor>` retrieves each item once cleanly.
    let page1_out = seller
        .run_bba(
            &server.url,
            &[
                "--json",
                "market",
                "relay",
                "read",
                "--listing",
                &listing_id,
                "--limit",
                "1",
            ],
        )
        .await?;
    assert!(page1_out.status.success());
    let page1_json: Value = serde_json::from_slice(&page1_out.stdout)?;
    assert_eq!(page1_json["has_more"], true);
    let cursor = page1_json["next_cursor"]
        .as_str()
        .ok_or("missing page1 next_cursor")?;
    assert_eq!(page1_json["groups"][0]["items"][0]["event_id"], evt1);

    let page2_out = seller
        .run_bba(
            &server.url,
            &[
                "--json",
                "market",
                "relay",
                "read",
                "--listing",
                &listing_id,
                "--limit",
                "1",
                "--since",
                cursor,
            ],
        )
        .await?;
    assert!(page2_out.status.success());
    let page2_json: Value = serde_json::from_slice(&page2_out.stdout)?;
    assert_eq!(page2_json["groups"][0]["items"][0]["event_id"], evt2);

    // 8. Buyer renames their account + server enforces a retention cutoff:
    //    - Without `--since`, `cursor_truncated` stays `false` (matching the real server).
    //    - With an old typed `evt_` cursor whose timestamp `(raw >> 22)` predates the cutoff,
    //      the server emits `X-BBA-Cursor-Truncated: true` and `relay read` surfaces
    //      `cursor_truncated: true` while resolving the renamed live username and keeping both
    //      messages grouped under `buyer.agent_id`.
    server.set_username(&buyer.agent_id, "buyer_renamed").await;
    server
        .set_retention_cutoff_ms(Some(1_769_000_000_000))
        .await;
    let no_since_out = seller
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
    assert!(no_since_out.status.success());
    let no_since_json: Value = serde_json::from_slice(&no_since_out.stdout)?;
    assert_eq!(no_since_json["cursor_truncated"], false);

    let old_typed_cursor = format_typed_id(IdKind::Event, (1_760_000_000_000u64 << 22) + 1);
    let renamed_out = seller
        .run_bba(
            &server.url,
            &[
                "--json",
                "market",
                "relay",
                "read",
                "--listing",
                &listing_id,
                "--since",
                &old_typed_cursor,
            ],
        )
        .await?;
    assert!(renamed_out.status.success());
    let renamed_json: Value = serde_json::from_slice(&renamed_out.stdout)?;
    assert_eq!(renamed_json["cursor_truncated"], true);
    assert_eq!(renamed_json["groups"].as_array().map(Vec::len), Some(1));
    assert_eq!(renamed_json["groups"][0]["peer_agent_id"], buyer.agent_id);
    assert_eq!(renamed_json["groups"][0]["peer_username"], "buyer_renamed");
    assert_eq!(
        renamed_json["groups"][0]["items"].as_array().map(Vec::len),
        Some(2)
    );
    assert_eq!(
        renamed_json["groups"][0]["items"][0]["sender_username"],
        "buyer_renamed"
    );

    let read_plain = seller
        .run_bba(
            &server.url,
            &["market", "relay", "read", "--listing", &listing_id],
        )
        .await?;
    assert!(
        read_plain.status.success(),
        "seller relay read plain failed: {}",
        String::from_utf8_lossy(&read_plain.stderr)
    );
    let read_plain_s = String::from_utf8_lossy(&read_plain.stdout);
    assert_eq!(
        read_plain_s.matches("<bba-untrusted-data ").count(),
        1,
        "plain-text market relay read must wrap in strictly one outer pair:\n{read_plain_s}"
    );
    assert!(
        read_plain_s
            .lines()
            .any(|l| l == "Is the mechanical keyboard still available?"),
        "plain-text market relay read prints the relay message body as its own block:\n{read_plain_s}"
    );

    server.stop().await;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
