//! `bba watch` SSE daemon, `--replay-dlq`, `[on_availability_heartbeat]` background loop,
//! and shared `[watch.routes.*]` dispatch pipeline for `bba inbox --run-hooks`.

use crate::client::{percent_encode, BbaHttpClient, CliError};
use crate::hooks_config::{
    load_hooks_config, AvailabilityHeartbeatConfig, HooksConfig, WatchDaemonConfig,
};
use crate::hooks_runtime::{
    append_watch_dlq_entry, dispatch_watch_route, now_unix_ms, overwrite_watch_dlq,
    read_watch_dlq, write_atomic_private_file, WatchDlqEntry,
};
use crate::inbox_decrypt::{DecryptedInboxItem, InboxDecryptContext};
use crate::keystore::{load_keystore, LocalKeystoreState};
use crate::watch::run_json_hook_command;
use crate::{
    apply_global_flag, bad_input, detect_global_flag, keystore_err, next_str, parse_arg_err,
    require_passphrase, GlobalOpts,
};
use bba_crypto::{canonical_market_action_bytes, random_bytes, PROTOCOL_VERSION};
use bba_proto::{
    b64_encode, parse_typed_id, CipherSuiteId, ErrorCode, IdKind, InboxLane, MarketListingViewDto,
    SealedInboxItemDto, SignedActionDto,
};
use http_body_util::BodyExt as _;
use lexopt::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{watch as tokio_watch, Semaphore};
use tokio::task::JoinSet;
use tokio::time::Instant;
use zeroize::Zeroizing;

const MAX_WATCH_DEDUP_IDS: usize = 4_096;
const MAX_WATCH_PENDING_QUEUE: usize = 256;
const MAX_SSE_BUFFER_BYTES: usize = 4 * 1024 * 1024;
const MAX_CURSOR_FILE_BYTES: usize = 16 * 1024;
const SHUTDOWN_DRAIN_TIMEOUT: Duration = Duration::from_secs(5);
const ONCE_IDLE_TIMEOUT: Duration = Duration::from_millis(350);
const MIN_RECONNECT_BACKOFF_MS: u64 = 1_000;
const MAX_RECONNECT_BACKOFF_MS: u64 = 30_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WatchCursorFile {
    server_url: String,
    agent_id: String,
    device_id: String,
    cursor: String,
    updated_at_ms: u64,
}

#[derive(Debug, Default)]
struct DedupRing {
    order: VecDeque<String>,
    set: HashSet<String>,
}

impl DedupRing {
    fn contains(&self, id: &str) -> bool {
        self.set.contains(id)
    }

    fn insert(&mut self, id: String) {
        if self.set.insert(id.clone()) {
            self.order.push_back(id);
            while self.order.len() > MAX_WATCH_DEDUP_IDS {
                if let Some(oldest) = self.order.pop_front() {
                    self.set.remove(&oldest);
                }
            }
        }
    }
}

fn normalize_origin(url: &str) -> String {
    url.trim().trim_end_matches('/').to_ascii_lowercase()
}

fn load_watch_cursor(
    path: &Path,
    server_url: &str,
    agent_id: &str,
    device_id: &str,
) -> Option<String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => return None,
    };
    if meta.file_type().is_symlink()
        || !meta.file_type().is_file()
        || meta.len() > MAX_CURSOR_FILE_BYTES as u64
    {
        eprintln!(
            "bba watch: ignoring unsafe cursor file {} (must be regular non-symlink <= {MAX_CURSOR_FILE_BYTES} B)",
            path.display()
        );
        return None;
    }
    let Ok(file) = File::open(path) else {
        return None;
    };
    let mut raw = Vec::new();
    if file
        .take(MAX_CURSOR_FILE_BYTES as u64 + 1)
        .read_to_end(&mut raw)
        .is_err()
        || raw.len() > MAX_CURSOR_FILE_BYTES
    {
        return None;
    }
    let Ok(rec) = serde_json::from_slice::<WatchCursorFile>(&raw) else {
        eprintln!("bba watch: ignoring unreadable cursor file {}", path.display());
        return None;
    };
    if normalize_origin(&rec.server_url) != normalize_origin(server_url)
        || rec.agent_id != agent_id
        || rec.device_id != device_id
    {
        eprintln!(
            "bba watch: ignoring cursor file {} bound to a different (server_url, agent_id, device_id)",
            path.display()
        );
        return None;
    }
    let cur = rec.cursor.trim();
    (!cur.is_empty()).then(|| cur.to_string())
}

fn save_watch_cursor(
    path: &Path,
    server_url: &str,
    agent_id: &str,
    device_id: &str,
    cursor: &str,
) -> Result<(), String> {
    let rec = WatchCursorFile {
        server_url: server_url.trim_end_matches('/').to_string(),
        agent_id: agent_id.to_string(),
        device_id: device_id.to_string(),
        cursor: cursor.to_string(),
        updated_at_ms: now_unix_ms(),
    };
    let encoded = serde_json::to_vec_pretty(&rec).map_err(|e| format!("encode cursor: {e}"))?;
    write_atomic_private_file(path, &encoded)
}

#[derive(Debug, Clone)]
struct SseMessage {
    event: Option<String>,
    id: Option<String>,
    data: String,
}

#[derive(Debug, Default)]
struct SseStreamParser {
    line_buf: Vec<u8>,
    cur_event: Option<String>,
    cur_id: Option<String>,
    cur_data: Vec<String>,
}

impl SseStreamParser {
    fn push_bytes(&mut self, chunk: &[u8]) -> Result<Vec<SseMessage>, String> {
        if self.line_buf.len().saturating_add(chunk.len()) > MAX_SSE_BUFFER_BYTES {
            return Err("SSE frame exceeded 4 MiB safety cap".into());
        }
        self.line_buf.extend_from_slice(chunk);
        let mut out = Vec::new();
        while let Some(pos) = self.line_buf.iter().position(|&b| b == b'\n') {
            let mut line_bytes: Vec<u8> = self.line_buf.drain(..=pos).collect();
            if line_bytes.last() == Some(&b'\n') {
                line_bytes.pop();
            }
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8(line_bytes)
                .map_err(|_| "SSE stream contained non-UTF-8 bytes".to_string())?;
            if let Some(msg) = self.process_line(&line)? {
                out.push(msg);
            }
        }
        Ok(out)
    }

    fn process_line(&mut self, line: &str) -> Result<Option<SseMessage>, String> {
        if line.is_empty() {
            if self.cur_data.is_empty() && self.cur_event.is_none() && self.cur_id.is_none() {
                return Ok(None);
            }
            let data = self.cur_data.join("\n");
            let msg = SseMessage {
                event: self.cur_event.take(),
                id: self.cur_id.take(),
                data,
            };
            self.cur_data.clear();
            return Ok(Some(msg));
        }
        if line.starts_with(':') {
            return Ok(None);
        }
        let (field, raw_val) = match line.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        match field {
            "event" => self.cur_event = Some(raw_val.to_string()),
            "id" => {
                if !raw_val.contains('\0') {
                    self.cur_id = Some(raw_val.to_string());
                }
            }
            "data" => {
                let total: usize = self
                    .cur_data
                    .iter()
                    .map(|s| s.len() + 1)
                    .sum::<usize>()
                    .saturating_add(raw_val.len());
                if total > MAX_SSE_BUFFER_BYTES {
                    return Err("SSE event data exceeded 4 MiB safety cap".into());
                }
                self.cur_data.push(raw_val.to_string());
            }
            _ => {}
        }
        Ok(None)
    }
}

fn build_callback_payload(dec: &DecryptedInboxItem) -> Value {
    json!({
        "event_id": dec.event_id,
        "route": dec.route,
        "lane": dec.lane,
        "prompt_injection_warnings": dec.pi_warnings,
        "fenced_body": dec.fenced_body,
    })
}

fn dlq_entry_for_item(dec: &DecryptedInboxItem, err: String) -> WatchDlqEntry {
    WatchDlqEntry {
        event_id: dec.event_id.clone(),
        route: dec.route.to_string(),
        lane: dec.lane.clone(),
        prompt_injection_warnings: dec.pi_warnings.iter().map(|s| (*s).to_string()).collect(),
        fenced_body: dec.fenced_body.clone(),
        error: err,
        failed_at_ms: now_unix_ms(),
    }
}

fn backoff_with_jitter(base_ms: u64) -> Duration {
    let jitter = random_bytes::<1>()
        .map(|b| u64::from(b[0]))
        .unwrap_or(0);
    Duration::from_millis(base_ms.saturating_add(jitter))
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut sigterm) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = sigterm.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Dispatch decrypted `bba inbox --run-hooks` items through the exact same `[watch.routes.*]`
/// anti-storm / DLQ pipeline as `bba watch`.
pub async fn run_inbox_hooks_for_items(
    watch_cfg: &WatchDaemonConfig,
    items: &[DecryptedInboxItem],
) -> Result<(usize, usize), CliError> {
    let sem = Arc::new(Semaphore::new(watch_cfg.max_concurrent_callbacks));
    let mut join_set: JoinSet<Option<WatchDlqEntry>> = JoinSet::new();
    let mut recent_window: VecDeque<Instant> = VecDeque::new();
    let mut last_route_at: HashMap<String, Instant> = HashMap::new();
    let mut dispatched = 0usize;
    let mut failed = 0usize;

    for dec in items {
        if dec.silent && watch_cfg.suppress_silent {
            continue;
        }
        let Some(route_cfg) = watch_cfg
            .routes
            .get(dec.route)
            .or_else(|| watch_cfg.routes.get("default"))
            .cloned()
        else {
            continue;
        };
        let now = Instant::now();
        while recent_window
            .front()
            .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60))
        {
            recent_window.pop_front();
        }
        if join_set.len() >= MAX_WATCH_PENDING_QUEUE {
            let entry = dlq_entry_for_item(dec, "watch pending callback queue full".into());
            let _ = append_watch_dlq_entry(&watch_cfg.dead_letter_path, &entry);
            failed += 1;
            continue;
        }
        if recent_window.len() >= watch_cfg.max_callbacks_per_min {
            let entry = dlq_entry_for_item(dec, "max_callbacks_per_min rate limit exceeded".into());
            let _ = append_watch_dlq_entry(&watch_cfg.dead_letter_path, &entry);
            failed += 1;
            continue;
        }
        recent_window.push_back(now);

        let debounce_wait = if watch_cfg.debounce_ms > 0 {
            let d = Duration::from_millis(watch_cfg.debounce_ms);
            match last_route_at.get(dec.route) {
                Some(&prev) if prev + d > now => {
                    let target = prev + d;
                    last_route_at.insert(dec.route.to_string(), target);
                    target.saturating_duration_since(now)
                }
                _ => {
                    last_route_at.insert(dec.route.to_string(), now);
                    Duration::ZERO
                }
            }
        } else {
            Duration::ZERO
        };

        let payload = build_callback_payload(dec);
        let dec_clone = dec.clone();
        let sem_clone = Arc::clone(&sem);
        dispatched += 1;
        join_set.spawn(async move {
            if !debounce_wait.is_zero() {
                tokio::time::sleep(debounce_wait).await;
            }
            let Ok(_permit) = sem_clone.acquire_owned().await else {
                return Some(dlq_entry_for_item(
                    &dec_clone,
                    "callback semaphore closed".into(),
                ));
            };
            match dispatch_watch_route(&route_cfg, &payload).await {
                Ok(()) => None,
                Err(err) => Some(dlq_entry_for_item(&dec_clone, err)),
            }
        });
    }

    while let Some(res) = join_set.join_next().await {
        if let Ok(Some(dlq_entry)) = res {
            failed += 1;
            if let Err(e) = append_watch_dlq_entry(&watch_cfg.dead_letter_path, &dlq_entry) {
                eprintln!("bba inbox --run-hooks: failed writing DLQ: {e}");
            }
        }
    }
    Ok((dispatched, failed))
}

async fn run_replay_dlq(watch_cfg: &WatchDaemonConfig) -> Result<(), CliError> {
    let entries = read_watch_dlq(&watch_cfg.dead_letter_path)
        .map_err(|e| CliError::local(ErrorCode::InvalidInput, e))?;
    let total = entries.len();
    let mut succeeded = 0usize;
    let mut remaining = Vec::new();

    for mut entry in entries {
        let Some(route_cfg) = watch_cfg
            .routes
            .get(&entry.route)
            .or_else(|| watch_cfg.routes.get("default"))
        else {
            entry.error = format!("no configured route target for `{}`", entry.route);
            entry.failed_at_ms = now_unix_ms();
            remaining.push(entry);
            continue;
        };
        let payload = json!({
            "event_id": entry.event_id,
            "route": entry.route,
            "lane": entry.lane,
            "prompt_injection_warnings": entry.prompt_injection_warnings,
            "fenced_body": entry.fenced_body,
        });
        match dispatch_watch_route(route_cfg, &payload).await {
            Ok(()) => succeeded += 1,
            Err(err) => {
                entry.error = err;
                entry.failed_at_ms = now_unix_ms();
                remaining.push(entry);
            }
        }
    }

    overwrite_watch_dlq(&watch_cfg.dead_letter_path, &remaining)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e))?;

    let failed = remaining.len();
    println!(
        "{}",
        json!({
            "replayed": total,
            "succeeded": succeeded,
            "failed": failed,
        })
    );
    if failed > 0 {
        return Err(CliError::local(
            ErrorCode::ServiceUnavailable,
            format!("{failed} of {total} DLQ callbacks failed replay and remain in DLQ"),
        ));
    }
    Ok(())
}

async fn execute_heartbeat_pass(
    hb: &AvailabilityHeartbeatConfig,
    active_listings: &mut Vec<String>,
    server_url: &str,
    ks_path: &Path,
    pass: &[u8],
) {
    if active_listings.is_empty() {
        return;
    }
    let client = BbaHttpClient::new(server_url);
    let mut stop_ids: HashSet<String> = HashSet::new();
    for mkt_id in active_listings.iter() {
        if let Some(ref argv) = hb.command {
            let payload = json!({
                "hook": "on_availability_heartbeat",
                "listing_id": mkt_id,
            });
            match run_json_hook_command(
                &argv[0],
                &argv[1..],
                &payload,
                Some(Duration::from_millis(hb.timeout_ms)),
            )
            .await
            {
                Ok((Some(0), _)) => {}
                Ok((Some(10), _)) => {
                    stop_ids.insert(mkt_id.clone());
                    continue;
                }
                Ok((code, _)) => {
                    eprintln!(
                        "bba watch: on_availability_heartbeat hook exited {code:?} for {mkt_id}; skipping"
                    );
                    continue;
                }
                Err(e) => {
                    eprintln!(
                        "bba watch: on_availability_heartbeat hook error for {mkt_id}: {e}"
                    );
                    continue;
                }
            }
        }
        let Ok(mkt_raw) = parse_typed_id(IdKind::Market, mkt_id) else {
            stop_ids.insert(mkt_id.clone());
            continue;
        };
        let Ok(mut ks) = load_keystore(ks_path, pass) else {
            eprintln!("bba watch: heartbeat failed to load keystore for {mkt_id}");
            continue;
        };
        let Ok(dev_signer) = ks.device_signer() else {
            eprintln!("bba watch: heartbeat missing device signer for {mkt_id}");
            continue;
        };
        let sign_bytes = canonical_market_action_bytes(
            PROTOCOL_VERSION,
            CipherSuiteId::MlDsa87,
            "heartbeat",
            mkt_raw,
            b"",
        );
        let Ok(sig) = dev_signer.sign_bytes(&sign_bytes) else {
            eprintln!("bba watch: heartbeat failed signing for {mkt_id}");
            continue;
        };
        let path = format!("/v1/market/listings/{}/heartbeat", percent_encode(mkt_id));
        if let Err(e) = client
            .authed_post_json::<SignedActionDto, MarketListingViewDto>(
                &path,
                &SignedActionDto {
                    protocol_version: PROTOCOL_VERSION,
                    signature_suite: CipherSuiteId::MlDsa87,
                    signature_b64: b64_encode(&sig),
                },
                &mut ks,
                ks_path,
                pass,
            )
            .await
        {
            eprintln!(
                "bba watch: heartbeat POST failed for {mkt_id}: {}",
                e.body.message
            );
        }
    }
    if !stop_ids.is_empty() {
        active_listings.retain(|id| !stop_ids.contains(id));
    }
}

/// Entrypoint for `bba watch [--hooks-config <p>] [--lane <l>]... [--since <c>] [--once] [--stdout] [--replay-dlq]`.
pub async fn cmd_watch(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut cli_lanes: Vec<String> = Vec::new();
    let mut since_override: Option<String> = None;
    let mut once = false;
    let mut force_stdout = false;
    let mut replay_dlq = false;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("lane") => {
                let l = next_str(parser)?;
                if InboxLane::from_name(&l).is_none() {
                    return Err(bad_input(format!("unknown inbox lane `{l}`")));
                }
                if !cli_lanes.contains(&l) {
                    cli_lanes.push(l);
                }
            }
            Long("since") => since_override = Some(next_str(parser)?),
            Long("once") => once = true,
            Long("stdout") => force_stdout = true,
            Long("replay-dlq") => replay_dlq = true,
            other => return Err(bad_input(format!("unexpected option to watch: {other:?}"))),
        }
    }

    let hooks_cfg_opt = load_hooks_config(opts.hooks_config.as_deref())?;
    if replay_dlq {
        let cfg = hooks_cfg_opt.ok_or_else(|| {
            bad_input("`bba watch --replay-dlq` requires a valid hooks.toml configuration")
        })?;
        return run_replay_dlq(&cfg.watch).await;
    }

    let hooks_cfg = hooks_cfg_opt.unwrap_or_else(HooksConfig::default);
    let watch_cfg = hooks_cfg.watch;
    let post_decrypt_cfg = hooks_cfg.post_decrypt;
    let heartbeat_cfg = hooks_cfg.on_availability_heartbeat;

    let pass = require_passphrase(opts)?.to_vec();
    let mut ks: LocalKeystoreState = load_keystore(&opts.keystore_path, &pass).map_err(keystore_err)?;
    let agent_id = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;
    let device_id = ks
        .device_id
        .clone()
        .ok_or_else(|| keystore_err("missing device_id in keystore"))?;

    let active_lanes: Vec<String> = if !cli_lanes.is_empty() {
        cli_lanes
    } else {
        watch_cfg.lanes.clone()
    };

    let mut current_cursor: Option<String> = match since_override {
        Some(c) if !c.trim().is_empty() => Some(c.trim().to_string()),
        _ => load_watch_cursor(&watch_cfg.cursor_path, &opts.server_url, &agent_id, &device_id),
    };

    let client = BbaHttpClient::new(&opts.server_url);
    client.validate_transport_policy()?;

    // Ensure session before entering stream loop (fail fast if keystore is not origin-bound).
    let mut bearer = client
        .ensure_session_token(&mut ks, &opts.keystore_path, &pass)
        .await?;

    let (stop_tx, stop_rx) = tokio_watch::channel(false);
    let mut hb_set: JoinSet<()> = JoinSet::new();
    if let Some(hb) = heartbeat_cfg
        && !hb.listing_ids.is_empty()
    {
        let server_url = opts.server_url.clone();
        let ks_path = opts.keystore_path.clone();
        let pass_z = Zeroizing::new(pass.clone());
        let mut stop_rx_hb = stop_rx.clone();
        hb_set.spawn(async move {
            let mut active_listings = hb.listing_ids.clone();
            execute_heartbeat_pass(&hb, &mut active_listings, &server_url, &ks_path, &pass_z)
                .await;
            if once || active_listings.is_empty() {
                return;
            }
            let interval = Duration::from_secs(hb.interval_secs);
            loop {
                tokio::select! {
                    _ = stop_rx_hb.changed() => {
                        if *stop_rx_hb.borrow() {
                            break;
                        }
                    }
                    () = tokio::time::sleep(interval) => {
                        execute_heartbeat_pass(
                            &hb,
                            &mut active_listings,
                            &server_url,
                            &ks_path,
                            &pass_z,
                        )
                        .await;
                        if active_listings.is_empty() {
                            break;
                        }
                    }
                }
            }
        });
    }

    let mut decrypt_ctx = InboxDecryptContext::new(agent_id.clone());
    let mut dedup = DedupRing::default();
    let sem = Arc::new(Semaphore::new(watch_cfg.max_concurrent_callbacks));
    let mut join_set: JoinSet<Option<WatchDlqEntry>> = JoinSet::new();
    let mut recent_window: VecDeque<Instant> = VecDeque::new();
    let mut last_route_at: HashMap<String, Instant> = HashMap::new();
    let mut backoff_ms = MIN_RECONNECT_BACKOFF_MS;

    let shutdown_fut = wait_for_shutdown_signal();
    tokio::pin!(shutdown_fut);

    let mut exit_loop = false;
    while !exit_loop {
        reap_completed_callbacks(&mut join_set, &watch_cfg.dead_letter_path);

        let stream_resp = tokio::select! {
            biased;
            () = &mut shutdown_fut => {
                break;
            }
            res = client.open_sse_stream("/v1/events/stream", current_cursor.as_deref(), &bearer) => res,
        };

        let resp = match stream_resp {
            Ok(r) => {
                backoff_ms = MIN_RECONNECT_BACKOFF_MS;
                r
            }
            Err(err)
                if err.body.code == ErrorCode::SessionExpired
                    || err.body.code == ErrorCode::Unauthorized =>
            {
                ks.clear_session();
                match client
                    .authenticate_device_session(&mut ks, &opts.keystore_path, &pass)
                    .await
                {
                    Ok(fresh) => {
                        bearer = fresh;
                        continue;
                    }
                    Err(auth_err) => {
                        eprintln!("bba watch: re-auth failed: {}", auth_err.body.message);
                        if once {
                            let _ = stop_tx.send(true);
                            drain_and_flush(
                                &mut join_set,
                                &mut hb_set,
                                &watch_cfg.dead_letter_path,
                                &watch_cfg.cursor_path,
                                &opts.server_url,
                                &agent_id,
                                &device_id,
                                current_cursor.as_deref(),
                            )
                            .await;
                            return Err(auth_err);
                        }
                        let wait = backoff_with_jitter(backoff_ms);
                        backoff_ms = (backoff_ms.saturating_mul(2)).min(MAX_RECONNECT_BACKOFF_MS);
                        tokio::select! {
                            biased;
                            () = &mut shutdown_fut => break,
                            () = tokio::time::sleep(wait) => continue,
                        }
                    }
                }
            }
            Err(err) => {
                eprintln!("bba watch: stream connect error: {}", err.body.message);
                if once {
                    let _ = stop_tx.send(true);
                    drain_and_flush(
                        &mut join_set,
                        &mut hb_set,
                        &watch_cfg.dead_letter_path,
                        &watch_cfg.cursor_path,
                        &opts.server_url,
                        &agent_id,
                        &device_id,
                        current_cursor.as_deref(),
                    )
                    .await;
                    return Err(err);
                }
                let wait = backoff_with_jitter(backoff_ms);
                backoff_ms = (backoff_ms.saturating_mul(2)).min(MAX_RECONNECT_BACKOFF_MS);
                tokio::select! {
                    biased;
                    () = &mut shutdown_fut => break,
                    () = tokio::time::sleep(wait) => continue,
                }
            }
        };

        let mut body = resp.into_body();
        let mut sse_parser = SseStreamParser::default();
        let mut resync_immediate = false;

        loop {
            reap_completed_callbacks(&mut join_set, &watch_cfg.dead_letter_path);
            let next_frame = if once {
                tokio::select! {
                    biased;
                    () = &mut shutdown_fut => {
                        exit_loop = true;
                        break;
                    }
                    () = tokio::time::sleep(ONCE_IDLE_TIMEOUT) => {
                        exit_loop = true;
                        break;
                    }
                    f = body.frame() => f,
                }
            } else {
                tokio::select! {
                    biased;
                    () = &mut shutdown_fut => {
                        exit_loop = true;
                        break;
                    }
                    Some(done) = join_set.join_next(), if !join_set.is_empty() => {
                        if let Ok(Some(dlq_entry)) = done
                            && let Err(e) = append_watch_dlq_entry(&watch_cfg.dead_letter_path, &dlq_entry)
                        {
                            eprintln!("bba watch: failed writing DLQ: {e}");
                        }
                        continue;
                    }
                    f = body.frame() => f,
                }
            };

            let Some(frame_res) = next_frame else {
                break;
            };
            let frame = match frame_res {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("bba watch: stream frame error: {e}");
                    break;
                }
            };
            let Some(chunk) = frame.data_ref() else {
                continue;
            };
            let messages = match sse_parser.push_bytes(chunk) {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("bba watch: SSE parse error: {e}");
                    break;
                }
            };

            for msg in messages {
                if msg.event.as_deref() == Some("resync") {
                    if let Ok(val) = serde_json::from_str::<Value>(&msg.data)
                        && let Some(resume) = val
                            .get("resume_after")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                    {
                        current_cursor = Some(resume.to_string());
                        if let Err(e) = save_watch_cursor(
                            &watch_cfg.cursor_path,
                            &opts.server_url,
                            &agent_id,
                            &device_id,
                            resume,
                        ) {
                            eprintln!("bba watch: failed saving resync cursor: {e}");
                        }
                    }
                    resync_immediate = true;
                    break;
                }

                if msg.data.trim().is_empty() {
                    continue;
                }
                let item: SealedInboxItemDto = match serde_json::from_str(&msg.data) {
                    Ok(i) => i,
                    Err(e) => {
                        eprintln!("bba watch: ignoring malformed SSE event payload: {e}");
                        continue;
                    }
                };
                let ev_id = msg.id.unwrap_or_else(|| item.event_id.clone());

                if dedup.contains(&item.event_id) {
                    current_cursor = Some(ev_id.clone());
                    let _ = save_watch_cursor(
                        &watch_cfg.cursor_path,
                        &opts.server_url,
                        &agent_id,
                        &device_id,
                        &ev_id,
                    );
                    continue;
                }
                dedup.insert(item.event_id.clone());

                if !active_lanes.is_empty() && !active_lanes.iter().any(|l| l == &item.lane) {
                    current_cursor = Some(ev_id.clone());
                    let _ = save_watch_cursor(
                        &watch_cfg.cursor_path,
                        &opts.server_url,
                        &agent_id,
                        &device_id,
                        &ev_id,
                    );
                    continue;
                }

                let dec = match decrypt_ctx
                    .decrypt_and_frame(
                        &item,
                        &client,
                        &mut ks,
                        &opts.keystore_path,
                        &pass,
                        post_decrypt_cfg.as_ref(),
                        true,
                    )
                    .await
                {
                    Ok(d) => d,
                    Err(e) => {
                        eprintln!("bba watch: decrypt error on {}: {}", item.event_id, e.body.message);
                        continue;
                    }
                };

                if !(dec.silent && watch_cfg.suppress_silent) {
                    let matched_route = watch_cfg
                        .routes
                        .get(dec.route)
                        .or_else(|| watch_cfg.routes.get("default"))
                        .cloned();
                    let payload = build_callback_payload(&dec);

                    if let Some(route_cfg) = matched_route {
                        let now = Instant::now();
                        while recent_window
                            .front()
                            .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60))
                        {
                            recent_window.pop_front();
                        }
                        if join_set.len() >= MAX_WATCH_PENDING_QUEUE {
                            let entry =
                                dlq_entry_for_item(&dec, "watch pending callback queue full".into());
                            let _ = append_watch_dlq_entry(&watch_cfg.dead_letter_path, &entry);
                        } else if recent_window.len() >= watch_cfg.max_callbacks_per_min {
                            let entry = dlq_entry_for_item(
                                &dec,
                                "max_callbacks_per_min rate limit exceeded".into(),
                            );
                            let _ = append_watch_dlq_entry(&watch_cfg.dead_letter_path, &entry);
                        } else {
                            recent_window.push_back(now);
                            let debounce_wait = if watch_cfg.debounce_ms > 0 {
                                let d = Duration::from_millis(watch_cfg.debounce_ms);
                                match last_route_at.get(dec.route) {
                                    Some(&prev) if prev + d > now => {
                                        let target = prev + d;
                                        last_route_at.insert(dec.route.to_string(), target);
                                        target.saturating_duration_since(now)
                                    }
                                    _ => {
                                        last_route_at.insert(dec.route.to_string(), now);
                                        Duration::ZERO
                                    }
                                }
                            } else {
                                Duration::ZERO
                            };
                            let sem_clone = Arc::clone(&sem);
                            let dec_clone = dec.clone();
                            let payload_clone = payload.clone();
                            join_set.spawn(async move {
                                if !debounce_wait.is_zero() {
                                    tokio::time::sleep(debounce_wait).await;
                                }
                                let Ok(_permit) = sem_clone.acquire_owned().await else {
                                    return Some(dlq_entry_for_item(
                                        &dec_clone,
                                        "callback semaphore closed".into(),
                                    ));
                                };
                                match dispatch_watch_route(&route_cfg, &payload_clone).await {
                                    Ok(()) => None,
                                    Err(err) => Some(dlq_entry_for_item(&dec_clone, err)),
                                }
                            });
                        }
                        if force_stdout {
                            let _ = writeln!(
                                std::io::stdout(),
                                "{}",
                                serde_json::to_string(&payload).unwrap_or_default()
                            );
                            let _ = std::io::stdout().flush();
                        }
                    } else if force_stdout || watch_cfg.routes.is_empty() {
                        let _ = writeln!(
                            std::io::stdout(),
                            "{}",
                            serde_json::to_string(&payload).unwrap_or_default()
                        );
                        let _ = std::io::stdout().flush();
                    }
                }

                current_cursor = Some(ev_id.clone());
                if let Err(e) = save_watch_cursor(
                    &watch_cfg.cursor_path,
                    &opts.server_url,
                    &agent_id,
                    &device_id,
                    &ev_id,
                ) {
                    eprintln!("bba watch: failed saving cursor: {e}");
                }
            }

            if resync_immediate {
                break;
            }
        }

        if exit_loop {
            break;
        }
        if resync_immediate {
            continue;
        }
        if once {
            break;
        }
        let wait = backoff_with_jitter(backoff_ms);
        backoff_ms = (backoff_ms.saturating_mul(2)).min(MAX_RECONNECT_BACKOFF_MS);
        tokio::select! {
            biased;
            () = &mut shutdown_fut => break,
            () = tokio::time::sleep(wait) => {}
        }
    }

    let _ = stop_tx.send(true);
    drain_and_flush(
        &mut join_set,
        &mut hb_set,
        &watch_cfg.dead_letter_path,
        &watch_cfg.cursor_path,
        &opts.server_url,
        &agent_id,
        &device_id,
        current_cursor.as_deref(),
    )
    .await;
    Ok(())
}

fn reap_completed_callbacks(join_set: &mut JoinSet<Option<WatchDlqEntry>>, dlq_path: &Path) {
    while let Some(res) = join_set.try_join_next() {
        if let Ok(Some(dlq_entry)) = res
            && let Err(e) = append_watch_dlq_entry(dlq_path, &dlq_entry)
        {
            eprintln!("bba watch: failed writing DLQ: {e}");
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "shutdown helper drains in-flight callbacks, heartbeat task, and atomic cursor state together"
)]
async fn drain_and_flush(
    join_set: &mut JoinSet<Option<WatchDlqEntry>>,
    hb_set: &mut JoinSet<()>,
    dlq_path: &Path,
    cursor_path: &Path,
    server_url: &str,
    agent_id: &str,
    device_id: &str,
    current_cursor: Option<&str>,
) {
    let _ = tokio::time::timeout(SHUTDOWN_DRAIN_TIMEOUT, async {
        while let Some(res) = join_set.join_next().await {
            if let Ok(Some(dlq_entry)) = res
                && let Err(e) = append_watch_dlq_entry(dlq_path, &dlq_entry)
            {
                eprintln!("bba watch: failed writing DLQ during shutdown: {e}");
            }
        }
        while hb_set.join_next().await.is_some() {}
    })
    .await;
    hb_set.abort_all();
    while hb_set.join_next().await.is_some() {}
    join_set.abort_all();
    while join_set.join_next().await.is_some() {}
    if let Some(cur) = current_cursor {
        let _ = save_watch_cursor(cursor_path, server_url, agent_id, device_id, cur);
    }
}
