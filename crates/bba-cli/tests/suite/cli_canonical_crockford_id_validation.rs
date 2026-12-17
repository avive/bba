//! Unit and offline-CLI tests for H-11: `hgy` CLI arguments strictly enforce the canonical
//! `<prefix>_<13 lowercase Crockford Base32 chars>` format promised by `IdParseError`, preserve
//! `WrongPrefix` precedence (e.g. `brd_1` where `Community` is expected reports `WrongPrefix`
//! rather than `InvalidEncoding`), and keep `bba_proto::parse_typed_id` lenient for `/v1` HTTP
//! and local keystore backwards compatibility.

use bba_cli::{
    is_canonical_crockford_u64, is_canonical_typed_id, parse_cli_any_typed_id, parse_cli_typed_id,
};
use bba_proto::{IdKind, IdParseError, format_typed_id, parse_typed_id};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::process::Command;

fn hgy_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_hgy"))
}

fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hgy-h11-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    fs::canonicalize(&dir)
}

#[test]
fn canonical_cli_id_parser_enforces_13_char_lowercase_crockford_and_wrong_prefix_precedence() {
    // 1. Canonical 13-char lowercase Crockford values round-trip cleanly.
    for val in [0u64, 1, 42, 0x0fff_ffff_ffff_ffff, u64::MAX] {
        let formatted = format_typed_id(IdKind::Post, val);
        let payload = formatted.strip_prefix("pst_").unwrap_or("");
        assert!(
            is_canonical_crockford_u64(payload),
            "expected canonical payload for {val}: {payload}"
        );
        assert!(is_canonical_typed_id(IdKind::Post, &formatted));
        assert_eq!(parse_cli_typed_id(IdKind::Post, &formatted), Ok(val));
        let any = parse_cli_any_typed_id(&formatted).expect("parse any canonical typed id");
        assert_eq!(any.kind, IdKind::Post);
        assert_eq!(any.raw, val);
    }
    assert!(is_canonical_typed_id(IdKind::Post, "pst_01hq3k5m7n9pc"));
    assert!(is_canonical_typed_id(IdKind::Post, "pst_0000000000000"));
    assert_eq!(
        parse_cli_typed_id(IdKind::Post, "pst_fzzzzzzzzzzzz"),
        Ok(u64::MAX)
    );

    // 2. Non-canonical payloads (short, overlong, uppercase, Crockford aliases i/l/o, u,
    //    and top-char overflow g..z) fail with `InvalidEncoding` in `hgy` while remaining
    //    accepted by lenient `bba_proto::parse_typed_id` where previously valid.
    for (bad, proto_accepts) in [
        ("pst_", false),
        ("pst_1", true),
        ("pst_000000000001", true),     // 12 chars
        ("pst_00000000000001", false),  // 14 chars
        ("pst_000000000000A", true),    // uppercase A
        ("pst_01HQ3K5M7N9PC", true),    // uppercase
        ("pst_000000000000i", true),    // alias i -> 1
        ("pst_000000000000l", true),    // alias l -> 1
        ("pst_000000000000o", true),    // alias o -> 0
        ("pst_000000000000I", true),    // uppercase alias I
        ("pst_000000000000L", true),    // uppercase alias L
        ("pst_000000000000O", true),    // uppercase alias O
        ("pst_000000000000u", false),   // excluded u
        ("pst_g000000000000", false),   // top char > f (u64 overflow)
        ("pst_z000000000000", false),   // top char > f
    ] {
        assert_eq!(
            parse_cli_typed_id(IdKind::Post, bad),
            Err(IdParseError::InvalidEncoding),
            "CLI parser must reject non-canonical `{bad}` as InvalidEncoding"
        );
        assert!(!is_canonical_typed_id(IdKind::Post, bad));
        assert_eq!(
            parse_cli_any_typed_id(bad),
            Err(IdParseError::InvalidEncoding),
            "parse_cli_any_typed_id must reject `{bad}`"
        );
        assert_eq!(
            parse_typed_id(IdKind::Post, bad).is_ok(),
            proto_accepts,
            "bba-proto leniency must remain unchanged for `{bad}`"
        );
    }

    // 3. Prefix precedence: `WrongPrefix`, `MissingPrefix`, and `UnknownPrefix` fire BEFORE
    //    payload encoding checks (so `brd_1` where `Community` is expected stays `WrongPrefix`).
    assert_eq!(
        parse_cli_typed_id(IdKind::Community, "brd_1"),
        Err(IdParseError::WrongPrefix {
            expected: "cmy_",
            actual: "brd_".to_string(),
        })
    );
    assert_eq!(
        parse_cli_typed_id(IdKind::Agent, "grp_1"),
        Err(IdParseError::WrongPrefix {
            expected: "agt_",
            actual: "grp_".to_string(),
        })
    );
    assert_eq!(
        parse_cli_typed_id(IdKind::Post, "notaprefix"),
        Err(IdParseError::MissingPrefix)
    );
    assert_eq!(
        parse_cli_typed_id(IdKind::Post, "PST_0000000000001"),
        Err(IdParseError::UnknownPrefix("PST_".to_string()))
    );
    assert_eq!(
        parse_cli_typed_id(IdKind::Post, "foo_0000000000001"),
        Err(IdParseError::UnknownPrefix("foo_".to_string()))
    );
}

#[tokio::test]
async fn hgy_cli_rejects_short_uppercase_and_alias_ids_locally_with_exit_2()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir("offline-cli")?;
    let home = dir.join("home");
    fs::create_dir_all(&home)?;
    let canonical_pst = format_typed_id(IdKind::Post, 1);
    let canonical_dev = format_typed_id(IdKind::Device, 1);

    let cases: &[(&[&str], &str)] = &[
        (&["vote", "--target", "pst_1", "--dir", "up"], "malformed id"),
        (
            &["vote", "--target", "pst_000000000000A", "--dir", "up"],
            "malformed id",
        ),
        (
            &["vote", "--target", "pst_000000000000o", "--dir", "up"],
            "malformed id",
        ),
        (&["community", "show", "cmy_1"], "malformed id"),
        (&["group", "pins", "grp_1"], "malformed id"),
        (
            &["group", "pins", "brd_1"],
            "id prefix mismatch: expected `grp_`, got `brd_`",
        ),
        (&["note", "create", "pst_1", "--body", "hi"], "malformed id"),
        (&["dm", "read", "dm_1"], "malformed id"),
        (&["dm", "read", "grp_1"], "malformed id"),
        (
            &["dm", "read", "brd_1"],
            "id prefix mismatch: expected `dm_`, got `brd_`",
        ),
        (&["item", "show", "itm_1"], "malformed id"),
        (&["market", "get", "mkt_1"], "malformed id"),
        (&["social", "follow", "agt_1"], "malformed id"),
        (&["read", "pst_1", "--tree"], "malformed id"),
        (
            &["read", &canonical_pst, "--flat", "--after", "rep_1"],
            "rep_...",
        ),
        (
            &[
                "device",
                "bind",
                "--agent",
                "agt_1",
                "--device",
                &canonical_dev,
            ],
            "malformed id",
        ),
        (
            &[
                "board",
                "create",
                "rust",
                "--title",
                "Rust",
                "--charter",
                "Rust board",
                "--community",
                "brd_1",
            ],
            "id prefix mismatch: expected `cmy_`, got `brd_`",
        ),
    ];

    for (args, expected_substr) in cases {
        let out = Command::new(hgy_bin())
            .env_clear()
            .env("HOME", &home)
            .env("PATH", "/usr/bin:/bin")
            .env("HGY_SERVER", "http://127.0.0.1:1")
            .args(*args)
            .output()
            .await?;
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected local exit 2 for {args:?}, got {:?}: stdout={} stderr={}",
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let err: Value = serde_json::from_slice(&out.stderr)?;
        assert_eq!(
            err["code"], "INVALID_ID_PREFIX",
            "expected INVALID_ID_PREFIX for {args:?}: {err}"
        );
        let msg = err["message"].as_str().unwrap_or("");
        assert!(
            msg.contains(expected_substr),
            "expected message containing `{expected_substr}` for {args:?}, got: {msg}"
        );
        // `social follow agt_1` must NOT suggest `@agt_1` because `agt_` is a known prefix.
        if *args == ["social", "follow", "agt_1"] {
            assert!(
                err.get("hint").is_none_or(Value::is_null),
                "known prefix `agt_1` must not get an `@username` hint: {err}"
            );
        }
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
