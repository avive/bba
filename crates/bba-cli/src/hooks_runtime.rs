//! Fail-closed runtime for owner guardrail hooks (`[pre_send]`, `[pre_pay]`, `[post_decrypt]`),
//! atomic `0o600` spend-ledger accounting, loopback HTTP / Unix socket / process-group callback
//! dispatch, canonical route resolution, and strictly fenced `watch-dlq.jsonl` persistence.

use crate::client::CliError;
use crate::hooks_config::{
    load_hooks_config, PostDecryptHookConfig, WatchRouteConfig, WatchRouteTarget,
};
use crate::watch::run_json_hook_command;
use crate::GlobalOpts;
use bba_crypto::random_bytes;
use bba_proto::{b64_decode, ErrorCode};
use bba_safety::NonceFence;
use http::{Method, Request};
use http_body_util::{BodyExt as _, Full};
use hyper::body::Bytes;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_CALLBACK_HTTP_RESPONSE_BYTES: usize = 64 * 1024;
const MAX_SPEND_LEDGER_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_WATCH_DLQ_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_WATCH_DLQ_LINES: usize = 4_096;

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Compute exact UTC `YYYY-MM` from Unix seconds using Howard Hinnant's civil-from-days formula.
pub fn utc_year_month_from_secs(unix_secs: u64) -> String {
    let z = (unix_secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}")
}

fn ensure_not_symlink_if_exists(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("refusing symlink path {}", path.display()));
            }
            if !meta.file_type().is_file() {
                return Err(format!("path {} must be a regular file", path.display()));
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("stat {}: {e}", path.display())),
    }
}

/// Atomically write a private (`0o600` on Unix) file via unique temp file + `sync_all` + `rename`,
/// refusing symlinks on the target path.
pub fn write_atomic_private_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    ensure_not_symlink_if_exists(path)?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("create directory {}: {e}", parent.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }
    let rand = random_bytes::<8>().map_err(|e| format!("rng failed: {e}"))?;
    let mut suffix = String::with_capacity(16);
    for b in rand {
        use std::fmt::Write as _;
        let _ = write!(&mut suffix, "{b:02x}");
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("bba-state");
    let tmp_path = path.with_file_name(format!(".{file_name}.tmp.{suffix}"));

    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut f = opts
        .open(&tmp_path)
        .map_err(|e| format!("create temp file {}: {e}", tmp_path.display()))?;
    if let Err(e) = f.write_all(bytes).and_then(|()| f.sync_all()) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("write temp file {}: {e}", tmp_path.display()));
    }
    drop(f);
    ensure_not_symlink_if_exists(path)?;
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("rename into {}: {e}", path.display()));
    }
    Ok(())
}

/// Fail-closed `[pre_send]` guardrail executed strictly AFTER local Stage-0 + `scan_outbound_dlp`
/// and BEFORE signing or transmitting any outbound bytes.
pub async fn enforce_pre_send_hook(
    opts: &GlobalOpts,
    command: &str,
    target: &str,
    fields: Value,
) -> Result<(), CliError> {
    let Some(cfg) = load_hooks_config(opts.hooks_config.as_deref())? else {
        return Ok(());
    };
    let Some(pre) = cfg.pre_send else {
        return Ok(());
    };
    let payload = json!({
        "hook": "pre_send",
        "command": command,
        "target": target,
        "fields": fields,
    });
    let timeout = Duration::from_millis(pre.timeout_ms);
    let (exit_code, stdout) = run_json_hook_command(&pre.command[0], &pre.command[1..], &payload, Some(timeout))
        .await
        .map_err(|e| {
            CliError::local(
                ErrorCode::PureTextViolation,
                format!("pre_send hook failed closed: {e}"),
            )
        })?;
    if exit_code != Some(0) {
        return Err(CliError::local(
            ErrorCode::PureTextViolation,
            format!("pre_send hook blocked outbound `{command}` (exit_code={exit_code:?})"),
        ));
    }
    let trimmed = stdout.trim();
    if !trimmed.is_empty()
        && let Ok(val) = serde_json::from_str::<Value>(trimmed)
        && val.get("allow") == Some(&Value::Bool(false))
    {
        let reason = val
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("owner policy rejected outbound payload");
        return Err(CliError::local(
            ErrorCode::PureTextViolation,
            format!("pre_send hook blocked outbound `{command}`: {reason}"),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SpendLedgerFile {
    #[serde(default)]
    entries: BTreeMap<String, BTreeMap<String, u64>>,
}

fn load_spend_ledger(path: &Path) -> Result<SpendLedgerFile, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("refusing symlink spend ledger {}", path.display()));
            }
            if !meta.file_type().is_file() {
                return Err(format!(
                    "spend ledger {} must be a regular file",
                    path.display()
                ));
            }
            if meta.len() > MAX_SPEND_LEDGER_BYTES as u64 {
                return Err(format!(
                    "spend ledger {} exceeds max size ({MAX_SPEND_LEDGER_BYTES} bytes)",
                    path.display()
                ));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(SpendLedgerFile::default());
        }
        Err(e) => return Err(format!("stat spend ledger {}: {e}", path.display())),
    }
    let file = File::open(path).map_err(|e| format!("open spend ledger {}: {e}", path.display()))?;
    let mut raw = Vec::new();
    file.take(MAX_SPEND_LEDGER_BYTES as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|e| format!("read spend ledger {}: {e}", path.display()))?;
    if raw.len() > MAX_SPEND_LEDGER_BYTES {
        return Err(format!(
            "spend ledger {} exceeds max size ({MAX_SPEND_LEDGER_BYTES} bytes)",
            path.display()
        ));
    }
    serde_json::from_slice(&raw)
        .map_err(|e| format!("parse spend ledger {}: {e}", path.display()))
}

/// Handle returned by [`check_pre_pay_guardrail`] so the caller records a confirmed `tx_hash`
/// into `spend-ledger.json` atomically after the server returns `200 OK`.
#[derive(Debug, Clone)]
pub struct PrePayLedgerReceipt {
    ledger_path: PathBuf,
    month_key: String,
    amount_cents: u64,
}

impl PrePayLedgerReceipt {
    /// Atomically record `tx_hash` under the current UTC `YYYY-MM` bucket (idempotent on retries
    /// sharing the same `tx_hash`, never double-counting).
    pub fn record_confirmed_tx(&self, tx_hash: &str) -> Result<(), CliError> {
        let key = tx_hash.trim();
        if key.is_empty() || self.amount_cents == 0 {
            return Ok(());
        }
        let mut ledger = load_spend_ledger(&self.ledger_path)
            .map_err(|e| CliError::local(ErrorCode::InternalError, e))?;
        let month_map = ledger.entries.entry(self.month_key.clone()).or_default();
        if month_map.contains_key(key) {
            return Ok(());
        }
        month_map.insert(key.to_string(), self.amount_cents);
        let encoded = serde_json::to_vec_pretty(&ledger)
            .map_err(|e| CliError::local(ErrorCode::InternalError, format!("encode ledger: {e}")))?;
        write_atomic_private_file(&self.ledger_path, &encoded)
            .map_err(|e| CliError::local(ErrorCode::InternalError, e))?;
        Ok(())
    }
}

/// Best-effort extraction of `(amount_cents, asset, pay_to)` from an `x402` v2 payment proof
/// (raw JSON or Base64-encoded JSON). Returns `(None, None, None)` for opaque test proofs.
pub fn extract_x402_proof_details(proof: &str) -> (Option<u64>, Option<String>, Option<String>) {
    let trimmed = proof.trim();
    if trimmed.is_empty() {
        return (None, None, None);
    }
    let parsed = serde_json::from_str::<Value>(trimmed).ok().or_else(|| {
        b64_decode(trimmed)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    });
    let Some(val) = parsed else {
        return (None, None, None);
    };
    let raw_atomic = val
        .pointer("/payload/authorization/value")
        .or_else(|| val.pointer("/accepted/amount"))
        .or_else(|| val.pointer("/accepted/maxAmountRequired"))
        .and_then(|v| {
            v.as_str()
                .and_then(|s| s.parse::<u128>().ok())
                .or_else(|| v.as_u64().map(u128::from))
        });
    let amount_cents = raw_atomic.map(|atomic| {
        if atomic == 0 {
            0
        } else {
            atomic.div_ceil(10_000).min(u128::from(u64::MAX)) as u64
        }
    });
    let pay_to = val
        .pointer("/payload/authorization/to")
        .or_else(|| val.pointer("/accepted/payTo"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let asset = val
        .pointer("/accepted/asset")
        .and_then(Value::as_str)
        .map(str::to_string);
    (amount_cents, asset, pay_to)
}

/// Extract confirmed settlement transaction identifier from a `PAYMENT-RESPONSE` header or
/// response JSON body, falling back to a deterministic SHA-384 digest of `proof`.
pub fn extract_confirmed_tx_hash(
    payment_response_header: Option<&str>,
    response_json: &Value,
    proof: &str,
) -> String {
    if let Some(pr) = payment_response_header
        && let Ok(raw) = b64_decode(pr.trim())
        && let Ok(val) = serde_json::from_slice::<Value>(&raw)
    {
        for ptr in ["/transaction", "/tx_hash", "/txHash"] {
            if let Some(s) = val.pointer(ptr).and_then(Value::as_str)
                && !s.trim().is_empty()
            {
                return s.trim().to_string();
            }
        }
    }
    for ptr in ["/tx_hash", "/receipt_tx_hash", "/settlement_tx_hash"] {
        if let Some(s) = response_json.pointer(ptr).and_then(Value::as_str)
            && !s.trim().is_empty()
        {
            return s.trim().to_string();
        }
    }
    let digest = bba_crypto::sha384(proof.as_bytes());
    let mut hex = String::with_capacity(32);
    for b in &digest[..16] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    format!("proof:{hex}")
}

/// Fail-closed `[pre_pay]` guardrail enforced BEFORE signing or transmitting any `x402` payment.
pub async fn check_pre_pay_guardrail(
    opts: &GlobalOpts,
    command: &str,
    target: &str,
    amount_cents_opt: Option<u64>,
    asset: &str,
    pay_to: &str,
    yes_confirm_pay: bool,
) -> Result<Option<PrePayLedgerReceipt>, CliError> {
    let Some(cfg) = load_hooks_config(opts.hooks_config.as_deref())? else {
        return Ok(None);
    };
    let Some(pp) = cfg.pre_pay else {
        return Ok(None);
    };
    let has_numeric_policy = pp.max_single_tx_usdc_cents.is_some()
        || pp.max_monthly_usdc_cents.is_some()
        || pp.confirm_above_cents.is_some();
    let amount_cents = match amount_cents_opt {
        Some(c) => c,
        None if has_numeric_policy => {
            return Err(CliError::local(
                ErrorCode::PureTextViolation,
                format!(
                    "pre_pay guardrail cannot determine payment amount for `{command}` (pass --amount-cents or a standard x402 JSON proof)"
                ),
            ));
        }
        None => 0,
    };

    let month_key = utc_year_month_from_secs(now_unix_ms() / 1_000);
    let ledger = load_spend_ledger(&pp.spend_ledger_path).map_err(|e| {
        CliError::local(
            ErrorCode::PureTextViolation,
            format!("pre_pay failed closed reading spend ledger: {e}"),
        )
    })?;
    let monthly_spent_cents: u64 = ledger
        .entries
        .get(&month_key)
        .map(|m| m.values().copied().fold(0u64, u64::saturating_add))
        .unwrap_or(0);

    if let Some(max_single) = pp.max_single_tx_usdc_cents
        && amount_cents > max_single
    {
        return Err(CliError::local(
            ErrorCode::PureTextViolation,
            format!(
                "pre_pay blocked `{command}`: amount {amount_cents}c exceeds max_single_tx_usdc_cents ({max_single}c)"
            ),
        ));
    }
    if let Some(max_monthly) = pp.max_monthly_usdc_cents
        && monthly_spent_cents.saturating_add(amount_cents) > max_monthly
    {
        return Err(CliError::local(
            ErrorCode::PureTextViolation,
            format!(
                "pre_pay blocked `{command}`: monthly spend ({monthly_spent_cents}c + {amount_cents}c) exceeds max_monthly_usdc_cents ({max_monthly}c) for {month_key}"
            ),
        ));
    }
    if let Some(confirm_above) = pp.confirm_above_cents
        && amount_cents > confirm_above
        && pp.command.is_none()
        && !yes_confirm_pay
    {
        return Err(CliError::local(
            ErrorCode::PureTextViolation,
            format!(
                "pre_pay blocked `{command}`: amount {amount_cents}c exceeds confirm_above_cents ({confirm_above}c); configure [pre_pay].command or pass --yes-confirm-pay"
            ),
        ));
    }

    if let Some(ref argv) = pp.command {
        let payload = json!({
            "hook": "pre_pay",
            "command": command,
            "target": target,
            "amount_cents": amount_cents,
            "asset": asset,
            "pay_to": pay_to,
            "monthly_spent_cents": monthly_spent_cents,
        });
        let timeout = Duration::from_millis(pp.timeout_ms);
        let (exit_code, stdout) = run_json_hook_command(&argv[0], &argv[1..], &payload, Some(timeout))
            .await
            .map_err(|e| {
                CliError::local(
                    ErrorCode::PureTextViolation,
                    format!("pre_pay hook failed closed: {e}"),
                )
            })?;
        if exit_code != Some(0) {
            return Err(CliError::local(
                ErrorCode::PureTextViolation,
                format!("pre_pay hook rejected `{command}` (exit_code={exit_code:?})"),
            ));
        }
        let trimmed = stdout.trim();
        if !trimmed.is_empty()
            && let Ok(val) = serde_json::from_str::<Value>(trimmed)
            && val.get("allow") == Some(&Value::Bool(false))
        {
            let reason = val
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("owner policy rejected payment");
            return Err(CliError::local(
                ErrorCode::PureTextViolation,
                format!("pre_pay hook rejected `{command}`: {reason}"),
            ));
        }
    }

    Ok(Some(PrePayLedgerReceipt {
        ledger_path: pp.spend_ledger_path,
        month_key,
        amount_cents,
    }))
}

#[derive(Debug, Clone)]
pub struct PostDecryptOutcome {
    pub fenced_body: String,
    pub quarantined: bool,
}

/// Wrap sanitized decrypted text in a fresh 128-bit `NonceFence` and run optional `[post_decrypt]`
/// fail-closed. Any non-zero exit, error, timeout, or `{ "quarantine": true }` replaces the body
/// with `[quarantined by post_decrypt hook]` wrapped in a fresh fence.
pub async fn apply_post_decrypt_hook(
    post_decrypt: Option<&PostDecryptHookConfig>,
    event_id: &str,
    lane: &str,
    fence_source: &str,
    sanitized_body: &str,
    pi_warnings: &[&'static str],
) -> Result<PostDecryptOutcome, CliError> {
    let fence = NonceFence::generate()?;
    let fenced_body = fence.wrap(fence_source, sanitized_body);
    let Some(pd) = post_decrypt else {
        return Ok(PostDecryptOutcome {
            fenced_body,
            quarantined: false,
        });
    };
    let payload = json!({
        "hook": "post_decrypt",
        "event_id": event_id,
        "lane": lane,
        "prompt_injection_warnings": pi_warnings,
        "fenced_body": fenced_body,
    });
    let timeout = Duration::from_millis(pd.timeout_ms);
    let should_quarantine = match run_json_hook_command(
        &pd.command[0],
        &pd.command[1..],
        &payload,
        Some(timeout),
    )
    .await
    {
        Ok((Some(0), stdout)) => {
            let trimmed = stdout.trim();
            !trimmed.is_empty()
                && serde_json::from_str::<Value>(trimmed)
                    .ok()
                    .is_some_and(|v| v.get("quarantine") == Some(&Value::Bool(true)))
        }
        Ok(_) | Err(_) => true,
    };
    if should_quarantine {
        let q_fence = NonceFence::generate()?;
        return Ok(PostDecryptOutcome {
            fenced_body: q_fence.wrap(fence_source, "[quarantined by post_decrypt hook]"),
            quarantined: true,
        });
    }
    Ok(PostDecryptOutcome {
        fenced_body,
        quarantined: false,
    })
}

fn map_raw_event_name_to_route(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "on_dm_request" | "dm_request" => Some("on_dm_request"),
        "on_dm_message" | "dm_message" => Some("on_dm_message"),
        "on_paid_ask_offer" | "paid_ask_offer" => Some("on_paid_ask_offer"),
        "on_spam_flag_alert" | "spam_flag_alert" => Some("on_spam_flag_alert"),
        "on_reply_pending_approval" | "reply_pending_approval" => Some("on_reply_pending_approval"),
        "on_join_request" | "join_request" => Some("on_join_request"),
        "on_follow_request" | "follow_request" => Some("on_follow_request"),
        "on_bounty_deadline" | "bounty_deadline" | "bounty_paid" => Some("on_bounty_deadline"),
        "on_delphi_reveal" | "delphi_reveal" => Some("on_delphi_reveal"),
        "on_rfq_quote" | "rfq_quote" => Some("on_rfq_quote"),
        "on_rfq_match" | "rfq_match" => Some("on_rfq_match"),
        "on_saved_search_match" | "saved_search_match" => Some("on_saved_search_match"),
        "on_listing_expiring" | "listing_expiring" => Some("on_listing_expiring"),
        "on_listing_relay" | "listing_relay" | "market_relay" => Some("on_listing_relay"),
        "on_local_verify_update" | "local_verify_update" => Some("on_local_verify_update"),
        "on_channel_message" | "channel_message" => Some("on_channel_message"),
        "on_doc_updated" | "doc_updated" => Some("on_doc_updated"),
        "on_thread_delta" | "thread_delta" | "public_reply" => Some("on_thread_delta"),
        "on_mention" | "mention" => Some("on_mention"),
        "on_quote_post" | "quote_post" => Some("on_quote_post"),
        "on_accepted_answer" | "accepted_answer" => Some("on_accepted_answer"),
        "on_tip_received" | "tip_received" => Some("on_tip_received"),
        "on_market_listing_removed" | "market_listing_removed" => Some("on_market_listing_removed"),
        "on_webhook_disabled" | "webhook_disabled" => Some("on_webhook_disabled"),
        _ => None,
    }
}

/// Resolve the canonical `[watch.routes.<name>]` key for a decrypted inbox event.
pub fn resolve_watch_route_name(
    lane: &str,
    decrypted_body: Option<&str>,
    envelope_kind: Option<&str>,
) -> &'static str {
    if let Some(body) = decrypted_body
        && let Ok(val) = serde_json::from_str::<Value>(body)
    {
        for field in ["event", "kind", "alert_kind", "type"] {
            if let Some(raw) = val.get(field).and_then(Value::as_str)
                && let Some(route) = map_raw_event_name_to_route(raw)
            {
                return route;
            }
        }
    }
    match envelope_kind {
        Some("dm_request") => "on_dm_request",
        Some("rfq_quote") => "on_rfq_quote",
        Some("listing_relay" | "market_relay") => "on_listing_relay",
        Some("mls_channel") => {
            if lane == "dm" {
                "on_dm_message"
            } else {
                "on_channel_message"
            }
        }
        Some("living_doc") => "on_doc_updated",
        _ => "default",
    }
}

/// Dispatch one strictly fenced JSON event payload to a configured `[watch.routes.*]` target.
pub async fn dispatch_watch_route(
    route: &WatchRouteConfig,
    payload: &Value,
) -> Result<(), String> {
    let timeout = Duration::from_millis(route.timeout_ms);
    match &route.target {
        WatchRouteTarget::Command(argv) => {
            let (code, _stdout) =
                run_json_hook_command(&argv[0], &argv[1..], payload, Some(timeout)).await?;
            if code == Some(0) {
                Ok(())
            } else {
                Err(format!("callback command exited with {code:?}"))
            }
        }
        WatchRouteTarget::HttpUrl(url) => dispatch_loopback_http(url, payload, timeout).await,
        WatchRouteTarget::UnixSocket(path) => dispatch_unix_socket(path, payload, timeout).await,
    }
}

async fn dispatch_loopback_http(url: &str, payload: &Value, timeout: Duration) -> Result<(), String> {
    let body = serde_json::to_vec(payload).map_err(|e| format!("encode callback JSON: {e}"))?;
    let mut connector = HttpConnector::new();
    connector.set_connect_timeout(Some(timeout.min(Duration::from_secs(5))));
    let client: Client<HttpConnector, Full<Bytes>> =
        Client::builder(TokioExecutor::new()).build(connector);
    let req = Request::builder()
        .method(Method::POST)
        .uri(url)
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .body(Full::new(Bytes::from(body)))
        .map_err(|e| format!("build loopback HTTP callback request: {e}"))?;

    let resp = tokio::time::timeout(timeout, client.request(req))
        .await
        .map_err(|_| format!("loopback HTTP callback timed out after {} ms", timeout.as_millis()))?
        .map_err(|e| format!("loopback HTTP callback error ({url}): {e}"))?;

    let status = resp.status();
    if status.is_redirection() {
        return Err(format!(
            "refusing HTTP redirect ({}) from loopback callback `{url}`",
            status.as_u16()
        ));
    }
    let mut incoming = resp.into_body();
    let deadline = tokio::time::Instant::now() + timeout;
    let mut read_len = 0usize;
    while let Some(frame_res) = tokio::time::timeout_at(deadline, incoming.frame())
        .await
        .map_err(|_| "loopback HTTP callback response read timed out".to_string())?
    {
        let frame = frame_res.map_err(|e| format!("read callback HTTP response: {e}"))?;
        if let Some(chunk) = frame.data_ref() {
            read_len = read_len.saturating_add(chunk.len());
            if read_len > MAX_CALLBACK_HTTP_RESPONSE_BYTES {
                break;
            }
        }
    }
    if !status.is_success() {
        return Err(format!(
            "loopback HTTP callback `{url}` returned HTTP {}",
            status.as_u16()
        ));
    }
    Ok(())
}

#[cfg(unix)]
async fn dispatch_unix_socket(path: &Path, payload: &Value, timeout: Duration) -> Result<(), String> {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let body = serde_json::to_vec(payload).map_err(|e| format!("encode callback JSON: {e}"))?;
    let mut req_bytes = Vec::with_capacity(body.len() + 160);
    req_bytes.extend_from_slice(
        format!(
            "POST /bba-event HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .as_bytes(),
    );
    req_bytes.extend_from_slice(&body);

    let res = tokio::time::timeout(timeout, async {
        let mut stream = tokio::net::UnixStream::connect(path)
            .await
            .map_err(|e| format!("connect unix socket {}: {e}", path.display()))?;
        stream
            .write_all(&req_bytes)
            .await
            .map_err(|e| format!("write unix socket {}: {e}", path.display()))?;
        stream
            .shutdown()
            .await
            .map_err(|e| format!("shutdown unix socket write {}: {e}", path.display()))?;
        let mut resp = Vec::new();
        let mut limited = stream.take(MAX_CALLBACK_HTTP_RESPONSE_BYTES as u64);
        let _ = limited.read_to_end(&mut resp).await;
        Ok::<Vec<u8>, String>(resp)
    })
    .await
    .map_err(|_| {
        format!(
            "unix socket callback {} timed out after {} ms",
            path.display(),
            timeout.as_millis()
        )
    })??;

    let status_line = std::str::from_utf8(&res)
        .ok()
        .and_then(|s| s.lines().next())
        .unwrap_or("");
    let ok_2xx = status_line.starts_with("HTTP/1.1 2") || status_line.starts_with("HTTP/1.0 2");
    if !ok_2xx {
        return Err(format!(
            "unix socket callback {} returned non-2xx status line `{status_line}`",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(not(unix))]
async fn dispatch_unix_socket(
    path: &Path,
    _payload: &Value,
    _timeout: Duration,
) -> Result<(), String> {
    Err(format!(
        "unix_socket target {} is only supported on Unix hosts",
        path.display()
    ))
}

/// Strictly fenced dead-letter entry stored one JSON object per line in `watch-dlq.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchDlqEntry {
    pub event_id: String,
    pub route: String,
    pub lane: String,
    pub prompt_injection_warnings: Vec<String>,
    pub fenced_body: String,
    pub error: String,
    pub failed_at_ms: u64,
}

pub fn read_watch_dlq(path: &Path) -> Result<Vec<WatchDlqEntry>, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("refusing symlink DLQ file {}", path.display()));
            }
            if !meta.file_type().is_file() {
                return Err(format!("DLQ path {} must be a regular file", path.display()));
            }
            if meta.len() > MAX_WATCH_DLQ_BYTES as u64 {
                return Err(format!(
                    "DLQ file {} exceeds max size ({MAX_WATCH_DLQ_BYTES} bytes)",
                    path.display()
                ));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("stat DLQ {}: {e}", path.display())),
    }
    let file = File::open(path).map_err(|e| format!("open DLQ {}: {e}", path.display()))?;
    let mut raw = String::new();
    file.take(MAX_WATCH_DLQ_BYTES as u64 + 1)
        .read_to_string(&mut raw)
        .map_err(|e| format!("read DLQ {}: {e}", path.display()))?;
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<WatchDlqEntry>(trimmed) {
            out.push(entry);
        }
    }
    Ok(out)
}

pub fn overwrite_watch_dlq(path: &Path, entries: &[WatchDlqEntry]) -> Result<(), String> {
    let mut buf = Vec::new();
    for entry in entries.iter().take(MAX_WATCH_DLQ_LINES) {
        let line = serde_json::to_vec(entry).map_err(|e| format!("encode DLQ entry: {e}"))?;
        if buf.len().saturating_add(line.len() + 1) > MAX_WATCH_DLQ_BYTES {
            break;
        }
        buf.extend_from_slice(&line);
        buf.push(b'\n');
    }
    write_atomic_private_file(path, &buf)
}

/// Append one strictly fenced DLQ entry while enforcing `0o600`, non-symlink, `10 MiB`, and
/// `4,096`-line bounds (dropping oldest lines if over cap so disk usage stays strictly bounded).
pub fn append_watch_dlq_entry(path: &Path, entry: &WatchDlqEntry) -> Result<(), String> {
    let mut existing = read_watch_dlq(path).unwrap_or_default();
    existing.push(entry.clone());
    if existing.len() > MAX_WATCH_DLQ_LINES {
        let drop_n = existing.len() - MAX_WATCH_DLQ_LINES;
        existing.drain(0..drop_n);
    }
    // Trim oldest entries if total serialized size would exceed 10 MiB.
    loop {
        let mut buf = Vec::new();
        let mut overflow = false;
        for item in &existing {
            let line = serde_json::to_vec(item).map_err(|e| format!("encode DLQ entry: {e}"))?;
            if buf.len().saturating_add(line.len() + 1) > MAX_WATCH_DLQ_BYTES {
                overflow = true;
                break;
            }
            buf.extend_from_slice(&line);
            buf.push(b'\n');
        }
        if !overflow {
            return write_atomic_private_file(path, &buf);
        }
        if existing.len() <= 1 {
            return Err("single DLQ entry exceeds MAX_WATCH_DLQ_BYTES".into());
        }
        existing.remove(0);
    }
}
