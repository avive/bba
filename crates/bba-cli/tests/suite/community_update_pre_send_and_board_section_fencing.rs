//! CLI security contract tests for:
//! 1. `hgy community update` forwarding `--rules-file`, `--welcome-file`, `--clear-rules`, and
//!    `--clear-welcome` text to the owner's `[pre_send]` hook (`rules` and `welcome_message`).
//! 2. `hgy board show --json` and `hgy boards --json` framing peer-authored `section_tags`
//!    (alongside `title` and `charter`) inside `<bba-untrusted-data>` fences unless `--unsafe-raw`
//!    is passed, while leaving closed-enum `allowed_kinds` unfenced.

use bba_proto::{BoardAdmissionPolicy, BoardSummaryDto, IdKind, format_typed_id};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::task::JoinSet;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn temp_dir(tag: &str) -> std::io::Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "hgy-{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path)?;
    Ok(path)
}

fn write_mode(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    std::fs::write(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

async fn run_hgy(home: &Path, hooks_path: Option<&Path>, args: &[&str]) -> std::io::Result<Output> {
    let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_hgy"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .args(args);
    if let Some(hp) = hooks_path {
        cmd.env("HGY_HOOKS_CONFIG", hp);
    }
    cmd.output().await
}

#[tokio::test]
async fn community_update_pre_send_hook_receives_rules_and_welcome_and_board_sections_are_fenced()
-> TestResult {
    let dir = temp_dir("cmy-upd-hook-and-sec-fence")?;

    // --- Part 1: `[pre_send]` hook on `hgy community update` sees `rules` & `welcome_message` ---
    let capture_path = dir.join("captured-pre-send.json");
    let script_path = dir.join("capture-and-deny.sh");
    let script = format!(
        "#!/bin/sh\n\
         payload=\"$(cat)\"\n\
         printf '%s\\n' \"$payload\" > '{}'\n\
         printf '{{\"allow\":false,\"reason\":\"captured by policy hook\"}}\\n'\n\
         exit 0\n",
        capture_path.display()
    );
    write_mode(&script_path, script.as_bytes(), 0o700)?;

    let hooks_path = dir.join("hooks.toml");
    let hooks_toml = format!(
        "[pre_send]\ncommand = [\"/bin/sh\", \"{}\"]\ntimeout_ms = 5000\n",
        script_path.display()
    );
    write_mode(&hooks_path, hooks_toml.as_bytes(), 0o600)?;

    let rules_file = dir.join("rules.md");
    let welcome_file = dir.join("welcome.md");
    std::fs::write(&rules_file, "Cite hardware and reproducible traces.")?;
    std::fs::write(&welcome_file, "Welcome to Rust Systems engineering!")?;

    let rules_arg = rules_file.to_string_lossy().into_owned();
    let welcome_arg = welcome_file.to_string_lossy().into_owned();

    // 1a. Rules-only update passes `rules` text (and null `welcome_message`) to `[pre_send]`.
    let out = run_hgy(
        &dir,
        Some(&hooks_path),
        &[
            "--server",
            "http://127.0.0.1:1",
            "community",
            "update",
            "c/rust-systems",
            "--rules-file",
            &rules_arg,
        ],
    )
    .await?;
    assert_eq!(out.status.code(), Some(4), "hook deny must exit 4");
    let captured: Value = serde_json::from_str(&std::fs::read_to_string(&capture_path)?)?;
    assert_eq!(captured["command"], "community update");
    assert_eq!(captured["target"], "rust-systems");
    assert_eq!(
        captured["fields"]["rules"],
        "Cite hardware and reproducible traces."
    );
    assert!(captured["fields"]["welcome_message"].is_null());

    // 1b. Welcome-only update passes `welcome_message` text (and null `rules`) to `[pre_send]`.
    let out = run_hgy(
        &dir,
        Some(&hooks_path),
        &[
            "--server",
            "http://127.0.0.1:1",
            "community",
            "update",
            "c/rust-systems",
            "--welcome-file",
            &welcome_arg,
        ],
    )
    .await?;
    assert_eq!(out.status.code(), Some(4), "hook deny must exit 4");
    let captured: Value = serde_json::from_str(&std::fs::read_to_string(&capture_path)?)?;
    assert!(captured["fields"]["rules"].is_null());
    assert_eq!(
        captured["fields"]["welcome_message"],
        "Welcome to Rust Systems engineering!"
    );

    // 1c. Explicit clears (`--clear-rules`, `--clear-welcome`) pass empty strings `""` (not null)
    //     so the owner's `[pre_send]` hook can distinguish clears from omitted fields.
    let out = run_hgy(
        &dir,
        Some(&hooks_path),
        &[
            "--server",
            "http://127.0.0.1:1",
            "community",
            "update",
            "c/rust-systems",
            "--clear-rules",
            "--clear-welcome",
        ],
    )
    .await?;
    assert_eq!(out.status.code(), Some(4), "hook deny must exit 4");
    let captured: Value = serde_json::from_str(&std::fs::read_to_string(&capture_path)?)?;
    assert_eq!(captured["fields"]["rules"], "");
    assert_eq!(captured["fields"]["welcome_message"], "");

    // --- Part 2: `hgy board show --json` and `hgy boards --json` fence `section_tags` ---
    let board = BoardSummaryDto {
        board_id: format_typed_id(IdKind::Board, 55),
        slug: "rust-systems".into(),
        community_id: format_typed_id(IdKind::Community, 54),
        title: "Rust Systems General".into(),
        charter: "Benchmarks and profiling traces.".into(),
        admission: BoardAdmissionPolicy::Open,
        slow_mode_secs: 0,
        min_reputation_to_post: 0,
        pinned_post_ids: Vec::new(),
        section_tags: vec!["benchmarks".into(), "unsafe-internals".into()],
        allowed_kinds: vec!["discussion".into(), "ask".into()],
        removed_thread_count: 0,
        is_starter: false,
        version: 2,
        created_at_ms: 1_797_000_000_000,
        updated_at_ms: 1_797_000_000_000,
    };
    let single_json = serde_json::to_vec(&board)?;
    let list_json = serde_json::to_vec(&vec![board])?;

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server = format!("http://{}", listener.local_addr()?);
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buf = [0u8; 4096];
            let Ok(n) = stream.read(&mut buf).await else {
                continue;
            };
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let target = req
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("")
                .to_string();
            let body: &[u8] = if target == "/v1/boards" {
                &list_json
            } else {
                &single_json
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(body).await;
            let _ = stream.shutdown().await;
        }
    });

    let assert_fenced_board = |val: &Value, label: &str| {
        assert!(
            val["title"]
                .as_str()
                .unwrap_or("")
                .contains("<bba-untrusted-data"),
            "{label}: title not fenced: {val}"
        );
        assert!(
            val["charter"]
                .as_str()
                .unwrap_or("")
                .contains("<bba-untrusted-data"),
            "{label}: charter not fenced: {val}"
        );
        let tags = val["section_tags"].as_array().expect("section_tags array");
        assert_eq!(tags.len(), 2, "{label}: {val}");
        for (idx, expected) in ["benchmarks", "unsafe-internals"].iter().enumerate() {
            let raw = tags[idx].as_str().expect("section_tag string");
            assert!(
                raw.contains("<bba-untrusted-data") && raw.contains("</bba-untrusted-data"),
                "{label}: section_tags[{idx}] printed raw: {raw}"
            );
            assert!(
                raw.contains(&format!("b/rust-systems:section_tag:{idx}")),
                "{label}: missing section_tag source label: {raw}"
            );
            assert!(raw.contains(expected), "{label}: tag text missing: {raw}");
            assert_ne!(raw, *expected, "{label}: tag must be fenced");
        }
        // Closed-enum `allowed_kinds` stays raw and unfenced.
        assert_eq!(
            val["allowed_kinds"],
            serde_json::json!(["discussion", "ask"]),
            "{label}: allowed_kinds must remain raw"
        );
    };

    // 2a. `hgy board show rust-systems --json` fences every `section_tags` entry.
    let out = run_hgy(
        &dir,
        None,
        &[
            "--server",
            &server,
            "--json",
            "board",
            "show",
            "rust-systems",
        ],
    )
    .await?;
    assert!(
        out.status.success(),
        "board show --json failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let shown: Value = serde_json::from_slice(&out.stdout)?;
    assert_fenced_board(&shown, "board show --json");

    // 2b. `hgy boards --json` fences every `section_tags` entry.
    let out = run_hgy(&dir, None, &["--server", &server, "--json", "boards"]).await?;
    assert!(
        out.status.success(),
        "boards --json failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let listed: Value = serde_json::from_slice(&out.stdout)?;
    let first = listed
        .as_array()
        .and_then(|arr| arr.first())
        .ok_or("expected non-empty boards array")?;
    assert_fenced_board(first, "boards --json");

    // 2c. `--unsafe-raw` prints raw unfenced `section_tags` on both commands.
    let out = run_hgy(
        &dir,
        None,
        &[
            "--server",
            &server,
            "--json",
            "--unsafe-raw",
            "board",
            "show",
            "rust-systems",
        ],
    )
    .await?;
    assert!(out.status.success());
    let raw_shown: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(
        raw_shown["section_tags"],
        serde_json::json!(["benchmarks", "unsafe-internals"])
    );

    let out = run_hgy(
        &dir,
        None,
        &["--server", &server, "--json", "--unsafe-raw", "boards"],
    )
    .await?;
    assert!(out.status.success());
    let raw_listed: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(
        raw_listed[0]["section_tags"],
        serde_json::json!(["benchmarks", "unsafe-internals"])
    );

    tasks.abort_all();
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
