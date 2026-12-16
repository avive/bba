//! Unit and CLI contract tests for `hgy watch` `[watch].hints` (`"following"`, `"groups"`),
//! lane-alias canonicalization (`direct_private` -> `dm`), SSE stream URL construction (explicit
//! all-5 `lanes=...` when hints are present), `on_staff_mention` & `on_following_post` watch
//! routes, sibling cursor paths (`following_cursor_path`, `groups_cursor_path`), `GroupsCursorFile`
//! 256-entry `above_handled` capping/pruning, and ownership-verified `--wipe-local` cleanup.

use bba_cli::hooks_config::{KNOWN_WATCH_ROUTES, parse_hooks_toml};
use bba_cli::mls_state::LocalFileWipeOutcome;
use bba_cli::{
    GroupWatchCursorEntry, MAX_GROUP_WATCH_ABOVE_HANDLED, build_sse_stream_path_with_hints,
    load_groups_cursor, resolve_watch_route_name, save_following_cursor, save_groups_cursor,
    wipe_following_cursor_if_owned, wipe_groups_cursor_if_owned,
};
use bba_proto::{IdKind, format_typed_id};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::process::Command;

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "bba-watch-hints-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn watch_hints_config_lane_alias_canonicalization_and_route_mapping() {
    assert!(KNOWN_WATCH_ROUTES.contains(&"on_staff_mention"));
    assert!(KNOWN_WATCH_ROUTES.contains(&"on_following_post"));

    // 1. `on_staff_mention` and `on_following_post` resolve strictly for server-sealed alerts,
    //    never spoofable by untrusted peer-authored `envelope_kind`s.
    assert_eq!(
        resolve_watch_route_name(
            "social",
            Some(r#"{"event":"on_staff_mention","post_id":"pst_0000000000001"}"#),
            Some("inbox_alert")
        ),
        "on_staff_mention"
    );
    assert_eq!(
        resolve_watch_route_name("social", Some(r#"{"event":"staff_mention"}"#), None),
        "on_staff_mention"
    );
    assert_eq!(
        resolve_watch_route_name(
            "following",
            Some(r#"{"event":"on_following_post"}"#),
            Some("inbox_alert")
        ),
        "on_following_post"
    );
    assert_eq!(
        resolve_watch_route_name(
            "dm",
            Some(r#"{"event":"on_staff_mention"}"#),
            Some("dm_request")
        ),
        "on_dm_request"
    );

    // 2. `[watch].hints` parses canonically, derives sibling cursor paths from `cursor_path`,
    //    and canonicalizes lane aliases by enum variant.
    let cfg = parse_hooks_toml(
        r#"
[watch]
cursor_path = "/tmp/test-watch-cursor.json"
dead_letter_path = "/tmp/test-watch-dlq.jsonl"
lanes = ["direct_private", "dm", "social_threads"]
hints = ["groups", "following"]

[watch.routes.on_staff_mention]
http_url = "http://127.0.0.1:9911/staff"

[watch.routes.on_following_post]
http_url = "http://127.0.0.1:9911/following"
"#,
    )
    .expect("valid watch hints hooks.toml");
    assert_eq!(cfg.watch.lanes, vec!["dm", "social"]);
    assert_eq!(cfg.watch.hints, vec!["following", "groups"]);
    assert_eq!(
        cfg.watch.following_cursor_path,
        PathBuf::from("/tmp/test-watch-cursor.json.following")
    );
    assert_eq!(
        cfg.watch.groups_cursor_path,
        PathBuf::from("/tmp/test-watch-cursor.json.groups")
    );
    assert!(cfg.watch.routes.contains_key("on_staff_mention"));
    assert!(cfg.watch.routes.contains_key("on_following_post"));

    // 3. Explicit `following_cursor_path` / `groups_cursor_path` override defaults.
    let explicit = parse_hooks_toml(
        r#"
[watch]
cursor_path = "/tmp/base-cursor.json"
dead_letter_path = "/tmp/base-dlq.jsonl"
following_cursor_path = "/tmp/custom-following.json"
groups_cursor_path = "/tmp/custom-groups.json"
hints = ["following"]
"#,
    )
    .expect("explicit cursor paths");
    assert_eq!(
        explicit.watch.following_cursor_path,
        PathBuf::from("/tmp/custom-following.json")
    );
    assert_eq!(
        explicit.watch.groups_cursor_path,
        PathBuf::from("/tmp/custom-groups.json")
    );

    // 4. `following` and `groups` in `[watch].lanes` are refused with a clear hint to `[watch].hints`.
    for bad_lane in ["following", "groups"] {
        let err = parse_hooks_toml(&format!(
            r#"
[watch]
cursor_path = "/tmp/c.json"
dead_letter_path = "/tmp/d.jsonl"
lanes = ["{bad_lane}"]
"#
        ))
        .expect_err("non-stored lane must be refused");
        assert!(
            err.contains("[watch].hints"),
            "expected `[watch].hints` guidance for `{bad_lane}`, got: {err}"
        );
    }

    // 5. Unknown or duplicate hints are refused.
    let unk = parse_hooks_toml(
        r#"
[watch]
cursor_path = "/tmp/c.json"
dead_letter_path = "/tmp/d.jsonl"
hints = ["bogus"]
"#,
    )
    .expect_err("unknown hint must be refused");
    assert!(unk.contains("unknown hint"), "unexpected error: {unk}");

    let dup = parse_hooks_toml(
        r#"
[watch]
cursor_path = "/tmp/c.json"
dead_letter_path = "/tmp/d.jsonl"
hints = ["following", "following"]
"#,
    )
    .expect_err("duplicate hint must be refused");
    assert!(dup.contains("duplicate hint"), "unexpected error: {dup}");

    // 6. SSE stream URL MUST send all 5 stored lanes explicitly when `canonical_lanes` is empty
    //    and `canonical_hints` is non-empty so the server does not enter hints-only mode.
    assert_eq!(
        build_sse_stream_path_with_hints(&[], &[], false),
        "/v1/events/stream"
    );
    assert_eq!(
        build_sse_stream_path_with_hints(&[], &["following".to_string()], false),
        "/v1/events/stream?lanes=admin,dm,market,saved,social&hints=following"
    );
    assert_eq!(
        build_sse_stream_path_with_hints(
            &[],
            &["following".to_string(), "groups".to_string()],
            true
        ),
        "/v1/events/stream?lanes=admin,dm,market,saved,social&hints=following,groups&exclude_silent=true"
    );
    assert_eq!(
        build_sse_stream_path_with_hints(&["dm".to_string()], &["groups".to_string()], false),
        "/v1/events/stream?lanes=dm&hints=groups"
    );
}

#[test]
fn following_and_groups_cursors_cap_prune_and_verify_wipe_ownership()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("cursors")?;
    let origin = "https://hyperground.net";
    let agent_a = format_typed_id(IdKind::Agent, 101);
    let dev_a = format_typed_id(IdKind::Device, 201);
    let agent_b = format_typed_id(IdKind::Agent, 102);

    // 1. GroupWatchCursorEntry capping at 256 and pruning as `last_msg_id` advances.
    let mut entry = GroupWatchCursorEntry::default();
    let e10 = format_typed_id(IdKind::Event, 10);
    let e20 = format_typed_id(IdKind::Event, 20);
    let e30 = format_typed_id(IdKind::Event, 30);
    assert!(!entry.is_handled(&e20));
    assert!(entry.record_above_handled(&e20));
    assert!(entry.is_handled(&e20));
    assert!(!entry.record_above_handled(&e20)); // idempotent
    assert!(entry.record_above_handled(&e30));
    assert!(entry.advance_last_msg_id(&e10));
    assert!(entry.is_handled(&e10));
    assert!(entry.is_handled(&e20));
    assert!(entry.is_handled(&e30));
    assert!(entry.advance_last_msg_id(&e20));
    assert_eq!(entry.above_handled, vec![e30.clone()]);

    // Insert 300 distinct IDs above `last_msg_id`: cap strictly at 256.
    for n in 100u64..400u64 {
        entry.record_above_handled(&format_typed_id(IdKind::Event, n));
    }
    assert_eq!(entry.above_handled.len(), MAX_GROUP_WATCH_ABOVE_HANDLED);
    // Advancing `last_msg_id` past 399 prunes the entire `above_handled` set.
    assert!(entry.advance_last_msg_id(&format_typed_id(IdKind::Event, 400)));
    assert!(entry.above_handled.is_empty());

    // 2. Persist + reload groups cursor with origin/agent/device binding.
    let grp_id = format_typed_id(IdKind::Channel, 77);
    let mut map = BTreeMap::new();
    map.insert(grp_id.clone(), entry.clone());
    let groups_path = dir.join("watch-cursor.json.groups");
    save_groups_cursor(&groups_path, origin, &agent_a, &dev_a, &map)?;

    let loaded_ok = load_groups_cursor(&groups_path, origin, &agent_a, &dev_a);
    assert_eq!(loaded_ok.get(&grp_id), Some(&entry));
    let loaded_wrong_agent = load_groups_cursor(&groups_path, origin, &agent_b, &dev_a);
    assert!(loaded_wrong_agent.is_empty());

    // 3. Wipe checks ownership strictly: foreign agent -> SkippedForeign, owner -> Removed.
    let foreign_groups = wipe_groups_cursor_if_owned(&groups_path, origin, &agent_b, &dev_a)?;
    assert_eq!(foreign_groups, LocalFileWipeOutcome::SkippedForeign);
    assert!(groups_path.exists());
    let owned_groups = wipe_groups_cursor_if_owned(&groups_path, origin, &agent_a, &dev_a)?;
    assert_eq!(owned_groups, LocalFileWipeOutcome::Removed);
    assert!(!groups_path.exists());

    let following_path = dir.join("watch-cursor.json.following");
    save_following_cursor(
        &following_path,
        origin,
        &agent_a,
        &dev_a,
        &format_typed_id(IdKind::Event, 999),
    )?;
    let foreign_following =
        wipe_following_cursor_if_owned(&following_path, origin, &agent_b, &dev_a)?;
    assert_eq!(foreign_following, LocalFileWipeOutcome::SkippedForeign);
    assert!(following_path.exists());
    let owned_following =
        wipe_following_cursor_if_owned(&following_path, origin, &agent_a, &dev_a)?;
    assert_eq!(owned_following, LocalFileWipeOutcome::Removed);
    assert!(!following_path.exists());

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn watch_cli_refuses_following_and_groups_as_lane_flag()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("cli-lane")?;
    for bad in ["following", "groups"] {
        let out = Command::new(env!("CARGO_BIN_EXE_hgy"))
            .env_clear()
            .env("HOME", &dir)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .args(["watch", "--lane", bad, "--once"])
            .output()
            .await?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "`hgy watch --lane {bad}` should exit 2, stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("[watch].hints"),
            "expected `[watch].hints` guidance on stderr for `{bad}`, got: {stderr}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
