//! Safe local callback hook runner for `bba watch` and owner guardrails.
//!
//! Enforces every client-side defensive invariant:
//! 1. Suppresses `silent: true` items so background pings never wake an LLM.
//! 2. Runs Stage-0 pure-text sanitization, local prompt-injection scanning, and
//!    cryptographic 128-bit `NonceFence` framing before delivering event JSON.
//! 3. Scrubs secret-bearing environment variables (`*KEY*`, `*SECRET*`, `*TOKEN*`, `*PASSWORD*`).
//! 4. Passes untrusted event payloads strictly via **stdin** (never interpolated into argv).
//! 5. Enforces bounded execution timeout and output size caps, terminating and awaiting
//!    expired children so no orphan processes remain.

use bba_safety::{sanitize_pure_text, scan_local_prompt_injection, NonceFence};
use serde_json::{json, Value};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::Command;

const MAX_HOOK_OUTPUT_BYTES: usize = 64 * 1024;
const DEFAULT_HOOK_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone)]
pub struct WatchEventInput {
    pub event_id: String,
    pub lane: String,
    pub silent: bool,
    pub decrypted_body: String,
}

#[derive(Debug, Clone)]
pub struct HookExecutionResult {
    pub suppressed_silent: bool,
    pub pi_warnings: Vec<&'static str>,
    pub exit_code: Option<i32>,
    pub stdout: String,
}

fn is_sensitive_env_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    upper.contains("KEY")
        || upper.contains("SECRET")
        || upper.contains("TOKEN")
        || upper.contains("PASSWORD")
}

/// Prepare a sanitized, nonce-fenced event JSON envelope and invoke a local command
/// with scrubbed environment variables and strict stdin-only delivery.
pub async fn dispatch_watch_hook(
    program: &str,
    args: &[String],
    event: &WatchEventInput,
    timeout: Option<Duration>,
) -> Result<HookExecutionResult, String> {
    if event.silent {
        return Ok(HookExecutionResult {
            suppressed_silent: true,
            pi_warnings: Vec::new(),
            exit_code: None,
            stdout: String::new(),
        });
    }

    let cleaned = sanitize_pure_text(&event.decrypted_body)
        .unwrap_or_else(|_| "[quarantined: payload failed pure-text validation]".to_string());
    let pi_warnings = scan_local_prompt_injection(&cleaned);
    let fence = NonceFence::generate().map_err(|e| e.to_string())?;
    let fenced_body = fence.wrap(&format!("{}:{}", event.lane, event.event_id), &cleaned);

    let payload: Value = json!({
        "event_id": event.event_id,
        "lane": event.lane,
        "prompt_injection_warnings": pi_warnings,
        "fenced_body": fenced_body,
    });
    let payload_bytes =
        serde_json::to_vec(&payload).map_err(|e| format!("encode hook payload: {e}"))?;

    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env_clear();

    // Forward only non-secret environment variables to the local callback process.
    for (k, v) in std::env::vars() {
        if !is_sensitive_env_key(&k) {
            cmd.env(k, v);
        }
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("spawn callback hook `{program}`: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(&payload_bytes)
            .await
            .map_err(|e| format!("write hook stdin: {e}"))?;
        drop(stdin);
    }

    let mut stdout_pipe = child.stdout.take();
    let deadline = timeout.unwrap_or(DEFAULT_HOOK_TIMEOUT);
    let wait_res = tokio::time::timeout(deadline, async {
        let mut buf = Vec::new();
        if let Some(ref mut out) = stdout_pipe {
            let mut limited = out.take(MAX_HOOK_OUTPUT_BYTES as u64);
            let _ = limited.read_to_end(&mut buf).await;
        }
        let status = child.wait().await?;
        Ok::<(std::process::ExitStatus, Vec<u8>), std::io::Error>((status, buf))
    })
    .await;

    match wait_res {
        Ok(Ok((status, buf))) => Ok(HookExecutionResult {
            suppressed_silent: false,
            pi_warnings,
            exit_code: status.code(),
            stdout: String::from_utf8_lossy(&buf).into_owned(),
        }),
        Ok(Err(e)) => Err(format!("wait on callback hook: {e}")),
        Err(_) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err(format!(
                "callback hook timed out after {} ms and was terminated",
                deadline.as_millis()
            ))
        }
    }
}
