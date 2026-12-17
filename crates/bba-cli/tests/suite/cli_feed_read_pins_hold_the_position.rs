//! `hgy feed read` never passes a cached message it pinned and did not show (design doc 07 §4,
//! Codex's HOLD on 8d351e23). A source's cached rows are selected and pinned in one hold of the
//! MLS state lock; a row that can't be pinned holds the source below it, and the read fetches
//! nothing past it (H1). A full pin set still shows, and so frees, the rows its own source pinned
//! (M7). A row an earlier read pinned and never showed holds the source even when this read
//! selects nothing new (H5). `feed mark-read` never passes a pinned row, and `feed remove` drops
//! the removed source's pins (M9). The fixture is the held-hook one: alice's group, bob's cache,
//! and a mock server.

use crate::cli_feed_read_failed_hook_keeps_message_for_retry::{
    FRESH_RAW, Fixture, HELD_RAW, Seed, item_message,
};
use serde_json::json;
use std::collections::BTreeSet;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// H1: `pos` 500, cached 501, every feed pin taken by another source, 502 fresh on the server and
/// a working hook. 501 can't be pinned, so it isn't shown, and the read doesn't fetch 502 either:
/// a fresh page past a held row would move the source past it. The source stays at 500, `behind`,
/// and 501 is still cached for a later read.
#[tokio::test]
async fn a_cached_row_the_pins_refuse_holds_the_source_and_no_fresh_page_passes_it() -> TestResult {
    let fx = Fixture::start(
        "refused-fresh",
        Seed::cached_held().with_full_pins().with_fresh(),
    )
    .await?;

    let (out, val) = fx.read(&fx.passing_hooks.clone(), "4").await?;
    assert!(
        item_message(&val, HELD_RAW).is_none(),
        "501 can't be pinned: {val}"
    );
    assert!(
        item_message(&val, FRESH_RAW).is_none(),
        "no fresh page is shown past the held 501: {val}"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("feed pins are full"), "{stderr}");
    let source = &val["sources"][0];
    assert_eq!(source["status"], json!("behind"), "{val}");
    assert_eq!(source["pos_after"], json!("500"), "{val}");
    let state = fx.held_state()?;
    assert!(state.cached && !state.pinned, "{state:?}");

    fx.stop().await;
    Ok(())
}

/// M7: the source itself holds all 64 pins (502..=565, left by a read that never flushed), and
/// 501, older, is cached but unpinned. 501 is refused, but the source's own pinned rows still
/// show and free their pins; the source stays below 501. The next read pins and shows 501.
#[tokio::test]
async fn a_full_pin_set_drains_its_own_rows_and_frees_room_for_the_refused_one() -> TestResult {
    let own: Vec<u64> = (502..=565).collect();
    let fx = Fixture::start(
        "own-pins-full",
        Seed {
            extra_cached: own.iter().map(|raw| (*raw, "OWN-PINNED")).collect(),
            pinned_for_source: own.clone(),
            ..Seed::cached_held()
        },
    )
    .await?;

    let (_, first) = fx.read(&fx.passing_hooks.clone(), "200").await?;
    let sources = &first["sources"];
    assert!(
        item_message(&first, HELD_RAW).is_none(),
        "501 is refused: {sources}"
    );
    assert!(
        item_message(&first, 502).is_some() && item_message(&first, 565).is_some(),
        "the source's own pinned rows still show: {sources}"
    );
    assert_eq!(sources[0]["status"], json!("behind"), "{sources}");
    assert_eq!(sources[0]["pos_after"], json!("500"), "{sources}");
    assert_eq!(
        fx.source_pins()?,
        BTreeSet::new(),
        "the rows shown with a passing screen are released"
    );

    // The 64-pin cap takes 501 and 502..=564 this time; 565 waits for the next read.
    let (_, second) = fx.read(&fx.passing_hooks.clone(), "200").await?;
    let sources = &second["sources"];
    assert!(
        item_message(&second, HELD_RAW).is_some(),
        "501 shows now: {sources}"
    );
    assert_eq!(sources[0]["pos_after"], json!("564"), "{sources}");
    assert_eq!(sources[0]["status"], json!("behind"), "{sources}");

    fx.stop().await;
    Ok(())
}

/// H5: a first read (`pos` 0) whose start set, the newest 20 cached rows (502..=521), doesn't
/// include 501, which an earlier read pinned for the source and never showed. The read selects
/// nothing new for 501, yet the source stays below it; the next read shows it.
#[tokio::test]
async fn a_pin_an_earlier_read_left_holds_the_source_when_nothing_new_is_selected() -> TestResult {
    let fx = Fixture::start(
        "start-leftover-pin",
        Seed {
            extra_cached: (502..=521).map(|raw| (raw, "START-ROW")).collect(),
            pinned_for_source: vec![HELD_RAW],
            pos: Some("0"),
            ..Seed::cached_held()
        },
    )
    .await?;

    let (_, first) = fx.read(&fx.passing_hooks.clone(), "50").await?;
    assert!(
        item_message(&first, 521).is_some(),
        "the start set shows: {first}"
    );
    assert!(item_message(&first, HELD_RAW).is_none(), "{first}");
    assert_eq!(first["sources"][0]["pos_after"], json!("500"), "{first}");
    assert_eq!(first["sources"][0]["status"], json!("behind"), "{first}");

    let (_, second) = fx.read(&fx.passing_hooks.clone(), "50").await?;
    assert!(
        item_message(&second, HELD_RAW).is_some(),
        "501 shows next: {second}"
    );

    fx.stop().await;
    Ok(())
}

/// M9: `feed mark-read` stops below a row the source pinned and has not shown (as it stops below a
/// set-aside message), and `feed remove` drops the removed source's pins.
#[tokio::test]
async fn mark_read_stops_below_a_pinned_row_and_remove_drops_the_sources_pins() -> TestResult {
    let fx = Fixture::start(
        "mark-read-remove",
        Seed {
            extra_cached: vec![(502, "PINNED-502"), (503, "AFTER-503")],
            pinned_for_source: vec![502],
            ..Seed::cached_held()
        },
    )
    .await?;

    let marked = fx.run(&["feed", "mark-read", "held"]).await?;
    assert_eq!(
        marked["feed"]["sources"][0]["pos"],
        json!("501"),
        "mark-read stops below the pinned 502: {marked}"
    );
    assert_eq!(fx.source_pins()?, BTreeSet::from([502]));

    let _ = fx
        .run(&["feed", "remove", "held", "d000000000000009"])
        .await?;
    assert_eq!(
        fx.source_pins()?,
        BTreeSet::new(),
        "the removed source's pins are dropped"
    );

    fx.stop().await;
    Ok(())
}
