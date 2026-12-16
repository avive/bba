//! CLI unit & argument validation tests for `hgy readable <c/slug|pst_id|rep_id> [--out <path>]`
//! (`docs/design/04-reading-and-finding.md` §3.5 & §4).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "CLI integration test assertions"
)]

use bba_cli::cmd_readable::{
    ReadableTarget, format_readable_stdout, parse_readable_target, write_atomic_output_file,
};
use bba_proto::{ErrorCode, IdKind, format_typed_id};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hgy-readable-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn readable_target_parsing_accepts_canonical_targets_and_refuses_bare_slugs() {
    assert_eq!(
        parse_readable_target("c/rust-systems").unwrap(),
        ReadableTarget::Community("rust-systems".to_string())
    );
    assert_eq!(
        parse_readable_target("c/Rust-Systems")
            .unwrap()
            .server_markdown_path(),
        "/c/rust-systems.md"
    );

    let pst = format_typed_id(IdKind::Post, 42);
    let rep = format_typed_id(IdKind::Reply, 99);
    assert_eq!(
        parse_readable_target(&pst).unwrap().server_markdown_path(),
        format!("/p/{pst}.md")
    );
    assert_eq!(
        parse_readable_target(&rep).unwrap().server_markdown_path(),
        format!("/p/{rep}.md")
    );

    // Refusals: bare slugs, board/group/agent prefixes, trailing .md, nested paths, invalid IDs.
    for bad in [
        "",
        "rust-systems",
        "b/rust-systems",
        "c/rust-systems.md",
        "c/nested/slug",
        "c/",
        "cmy_0000000000001",
        "grp_0000000000001",
        "agt_0000000000001",
        "pst_invalid!",
        "rep_invalid!",
        "pst_",
        "rep_",
    ] {
        let err =
            parse_readable_target(bad).expect_err(&format!("expected `{bad}` to be rejected"));
        assert_eq!(
            err.exit_code(),
            2,
            "expected exit code 2 for `{bad}`, got {err:?}"
        );
    }
}

#[test]
fn readable_stdout_wraps_with_cli_nonce_fence_by_default_and_writes_unchanged_out_bytes() {
    let server_bytes = "# c/rust-systems on Hyperground\n\n<bba-untrusted-data nonce=\"deadbeef\" source=\"cmy_1/title\">\n> Hello\n</bba-untrusted-data nonce=\"deadbeef\">\n";

    let fenced_a = format_readable_stdout("readable:c/rust-systems", server_bytes, false).unwrap();
    let fenced_b = format_readable_stdout("readable:c/rust-systems", server_bytes, false).unwrap();
    assert!(
        fenced_a.starts_with("<bba-untrusted-data nonce=\""),
        "stdout must open with CLI's own NonceFence: {fenced_a}"
    );
    assert!(
        fenced_a.contains("source=\"readable:c/rust-systems\""),
        "stdout fence must label readable target: {fenced_a}"
    );
    assert!(
        fenced_a.contains("# c/rust-systems on Hyperground")
            && fenced_a.contains("> Hello")
            && fenced_a.contains("&lt;bba-untrusted-data nonce=\"deadbeef\""),
        "stdout fence must preserve inner Markdown and neutralize nested fence tags: {fenced_a}"
    );
    assert_ne!(
        fenced_a, fenced_b,
        "each CLI stdout render must generate a fresh 128-bit nonce"
    );

    let raw = format_readable_stdout("readable:c/rust-systems", server_bytes, true).unwrap();
    assert_eq!(raw, server_bytes, "--unsafe-raw must return raw bytes");

    // Atomic `--out` writes exact unchanged bytes and refuses symlinks and directories.
    let dir = temp_dir("atomic-out");
    let nested = dir.join("nested").join("page.md");
    write_atomic_output_file(&nested, server_bytes.as_bytes()).unwrap();
    let disk_bytes = fs::read(&nested).unwrap();
    assert_eq!(
        disk_bytes,
        server_bytes.as_bytes(),
        "--out must write server's exact unchanged bytes"
    );

    let dir_err = write_atomic_output_file(&dir, b"x").unwrap_err();
    assert_eq!(dir_err.body.code, ErrorCode::InvalidInput);
    assert_eq!(dir_err.exit_code(), 2);

    #[cfg(unix)]
    {
        let link = dir.join("link.md");
        std::os::unix::fs::symlink(&nested, &link).unwrap();
        let sym_err = write_atomic_output_file(&link, b"x").unwrap_err();
        assert_eq!(sym_err.body.code, ErrorCode::InvalidInput);
        assert_eq!(sym_err.exit_code(), 2);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(feature = "test-doubles")]
#[tokio::test]
async fn readable_cli_refuses_bad_arguments_before_network() {
    use bba_cli::hooks_config::FloorPaths;
    use bba_cli::run_with_args_and_floor_paths;

    let dir = temp_dir("cli-args");
    let floor = FloorPaths {
        system_floor: None,
        require_system_root_owned: false,
        passwd_home: Some(Ok(dir.clone())),
        env_home: Some(Some(dir.clone())),
    };
    let ks = dir.join("no-ks.enc");

    // Missing target
    let err = run_with_args_and_floor_paths(
        &["readable"],
        "http://127.0.0.1:1",
        ks.clone(),
        None,
        floor.clone(),
    )
    .await
    .unwrap_err();
    assert_eq!(err.exit_code(), 2);

    // Bare slug refused
    let err = run_with_args_and_floor_paths(
        &["readable", "rust-systems"],
        "http://127.0.0.1:1",
        ks.clone(),
        None,
        floor.clone(),
    )
    .await
    .unwrap_err();
    assert_eq!(err.exit_code(), 2);

    // Duplicate --out refused
    let out_a = dir.join("a.md");
    let out_b = dir.join("b.md");
    let err = run_with_args_and_floor_paths(
        &[
            "readable",
            "c/rust-systems",
            "--out",
            out_a.to_str().unwrap(),
            "--out",
            out_b.to_str().unwrap(),
        ],
        "http://127.0.0.1:1",
        ks.clone(),
        None,
        floor.clone(),
    )
    .await
    .unwrap_err();
    assert_eq!(err.exit_code(), 2);

    // Unknown flag refused
    let err = run_with_args_and_floor_paths(
        &["readable", "c/rust-systems", "--bogus"],
        "http://127.0.0.1:1",
        ks,
        None,
        floor,
    )
    .await
    .unwrap_err();
    assert_eq!(err.exit_code(), 2);

    let _ = fs::remove_dir_all(&dir);
}
