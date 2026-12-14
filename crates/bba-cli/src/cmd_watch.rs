//! `hgy watch` SSE daemon, `--replay-dlq`, `[on_availability_heartbeat]` background loop,
//! and shared `[watch.routes.*]` dispatch pipeline for `hgy inbox --run-hooks`.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::hooks_config::{AvailabilityHeartbeatConfig, HooksConfig, WatchDaemonConfig};
use crate::hooks_runtime::load_hooks_config_for_opts;
use crate::hooks_runtime::{
    WatchDlqEntry, acquire_dlq_replay_lock, append_watch_dlq_entry, claim_watch_dlq_batch,
    commit_watch_dlq_replay, dispatch_watch_route, generate_dlq_entry_id, normalize_origin_key,
    now_unix_ms,
};
use crate::inbox_decrypt::{DecryptedInboxItem, InboxDecryptContext};
use crate::inbox_filter::{FilterDecision, InboxFilterEngine};
use crate::keystore::{LocalKeystoreState, load_keystore};
use crate::watch::run_json_hook_command;
use crate::watch_stream::{
    DedupRing, SseStreamParser, WatchAckTracker, build_sse_stream_path,
    canonicalize_lane_selection, load_watch_cursor,
};
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, keystore_err, next_parse,
    next_str, parse_arg_err, require_passphrase,
};
use bba_crypto::{PROTOCOL_VERSION, canonical_market_action_bytes, random_bytes};
use bba_proto::{
    CipherSuiteId, ErrorCode, IdKind, InboxLane, MarketListingViewDto, SealedInboxItemDto,
    SignedActionDto, b64_encode, parse_typed_id,
};
use http_body_util::BodyExt as _;
use lexopt::prelude::*;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Semaphore, watch as tokio_watch};
use tokio::task::JoinSet;
use tokio::time::Instant;
use zeroize::Zeroizing;

const MAX_WATCH_PENDING_QUEUE: usize = 256;
const SHUTDOWN_DRAIN_TIMEOUT: Duration = Duration::from_secs(5);
const ONCE_IDLE_TIMEOUT: Duration = Duration::from_millis(350);
/// Steady-state SSE read-idle timeout (server emits keepalive comments every ~15s) so half-open
/// TCP sockets are detected and reconnected with `Last-Event-ID`.
const STREAM_READ_IDLE_TIMEOUT: Duration = Duration::from_secs(90);
const MIN_RECONNECT_BACKOFF_MS: u64 = 1_000;
const MAX_RECONNECT_BACKOFF_MS: u64 = 30_000;
/// Maximum bounded wait duration accepted by `hgy watch --wait-secs <n>`.
const MAX_WATCH_WAIT_SECS: u64 = 600;
/// `EX_TEMPFAIL` exit code returned when `hgy watch --wait-secs <n>` expires with no new events.
const WATCH_WAIT_TIMEOUT_EXIT_CODE: u8 = 75;

fn watch_wait_timeout_err(wait_secs: u64) -> CliError {
    let mut err = CliError::local(
        ErrorCode::ServiceUnavailable,
        format!("no new events in {wait_secs}s"),
    )
    .with_exit_code(WATCH_WAIT_TIMEOUT_EXIT_CODE);
    err.body.hint = Some("rerun `hgy watch --wait-secs ...` to keep waiting".to_string());
    err
}

async fn sleep_until_opt(deadline: Option<Instant>) {
    match deadline {
        Some(d) => tokio::time::sleep_until(d).await,
        None => std::future::pending::<()>().await,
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

fn dlq_entry_for_item(
    dec: &DecryptedInboxItem,
    server_url: &str,
    agent_id: &str,
    device_id: &str,
    err: String,
) -> WatchDlqEntry {
    WatchDlqEntry {
        entry_id: generate_dlq_entry_id(),
        server_url: normalize_origin_key(server_url),
        agent_id: agent_id.to_string(),
        device_id: device_id.to_string(),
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
    let jitter = random_bytes::<1>().map(|b| u64::from(b[0])).unwrap_or(0);
    Duration::from_millis(base_ms.saturating_add(jitter))
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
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

/// Dispatch decrypted `hgy inbox --run-hooks` items through the exact same `[watch.routes.*]`
/// anti-storm / origin-bound DLQ pipeline as `hgy watch`.
pub async fn run_inbox_hooks_for_items(
    watch_cfg: &WatchDaemonConfig,
    items: &[DecryptedInboxItem],
    server_url: &str,
    agent_id: &str,
    device_id: &str,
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
            let entry = dlq_entry_for_item(
                dec,
                server_url,
                agent_id,
                device_id,
                "watch pending callback queue full".into(),
            );
            let _ = append_watch_dlq_entry(&watch_cfg.dead_letter_path, &entry);
            failed += 1;
            continue;
        }
        if recent_window.len() >= watch_cfg.max_callbacks_per_min {
            let entry = dlq_entry_for_item(
                dec,
                server_url,
                agent_id,
                device_id,
                "max_callbacks_per_min rate limit exceeded".into(),
            );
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
        let origin_clone = server_url.to_string();
        let agent_clone = agent_id.to_string();
        let dev_clone = device_id.to_string();
        dispatched += 1;
        join_set.spawn(async move {
            if !debounce_wait.is_zero() {
                tokio::time::sleep(debounce_wait).await;
            }
            let Ok(_permit) = sem_clone.acquire_owned().await else {
                return Some(dlq_entry_for_item(
                    &dec_clone,
                    &origin_clone,
                    &agent_clone,
                    &dev_clone,
                    "callback semaphore closed".into(),
                ));
            };
            match dispatch_watch_route(&route_cfg, &payload).await {
                Ok(()) => None,
                Err(err) => Some(dlq_entry_for_item(
                    &dec_clone,
                    &origin_clone,
                    &agent_clone,
                    &dev_clone,
                    err,
                )),
            }
        });
    }

    while let Some(res) = join_set.join_next().await {
        if let Ok(Some(dlq_entry)) = res {
            failed += 1;
            if let Err(e) = append_watch_dlq_entry(&watch_cfg.dead_letter_path, &dlq_entry) {
                eprintln!("hgy inbox --run-hooks: failed writing DLQ: {e}");
            }
        }
    }
    Ok((dispatched, failed))
}

fn write_watch_stdout(payload: &Value) -> Result<(), String> {
    let encoded = serde_json::to_string(payload).map_err(|e| format!("encode event JSON: {e}"))?;
    let mut out = std::io::stdout().lock();
    writeln!(out, "{encoded}").map_err(|e| format!("write stdout: {e}"))?;
    out.flush().map_err(|e| format!("flush stdout: {e}"))
}

async fn append_watch_dlq_with_retry(path: &Path, entry: &WatchDlqEntry) -> Result<(), String> {
    let mut last_err = String::new();
    for delay_ms in [0u64, 50, 150] {
        if delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        }
        match append_watch_dlq_entry(path, entry) {
            Ok(()) => return Ok(()),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

async fn run_replay_dlq(
    watch_cfg: &WatchDaemonConfig,
    server_url: &str,
    agent_id: &str,
    device_id: &str,
) -> Result<(), CliError> {
    // Hold a dedicated interprocess replay lock across claim -> dispatch -> commit so overlapping
    // `hgy watch --replay-dlq` runs serialize cleanly and never double-dispatch identical entries,
    // while keeping the short-lived `.<dlq>.lock` free for live `hgy watch` appends.
    let replay_lock_path = watch_cfg.dead_letter_path.clone();
    let _replay_lock =
        tokio::task::spawn_blocking(move || acquire_dlq_replay_lock(&replay_lock_path))
            .await
            .map_err(|e| {
                CliError::local(
                    ErrorCode::InternalError,
                    format!("replay lock join error: {e}"),
                )
            })?
            .map_err(|e| CliError::local(ErrorCode::InvalidInput, e))?;

    let claim = claim_watch_dlq_batch(&watch_cfg.dead_letter_path, server_url, agent_id, device_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidInput, e))?;
    let total = claim.matched.len();
    let mut succeeded_ids: HashSet<String> = HashSet::new();
    let mut failed_updates: HashMap<String, (String, u64)> = HashMap::new();

    for entry in claim.matched {
        let Some(route_cfg) = watch_cfg
            .routes
            .get(&entry.route)
            .or_else(|| watch_cfg.routes.get("default"))
        else {
            failed_updates.insert(
                entry.entry_id,
                (
                    format!("no configured route target for `{}`", entry.route),
                    now_unix_ms(),
                ),
            );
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
            Ok(()) => {
                succeeded_ids.insert(entry.entry_id);
            }
            Err(err) => {
                failed_updates.insert(entry.entry_id, (err, now_unix_ms()));
            }
        }
    }

    commit_watch_dlq_replay(&watch_cfg.dead_letter_path, &succeeded_ids, &failed_updates)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e))?;

    let succeeded = succeeded_ids.len();
    let failed = failed_updates.len();
    println!(
        "{}",
        json!({
            "replayed": total,
            "succeeded": succeeded,
            "failed": failed,
            "skipped_foreign": claim.skipped_foreign,
            "skipped_unbound": claim.skipped_unbound,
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
    client: &BbaHttpClient,
    ks_path: &Path,
    pass: &[u8],
) {
    if active_listings.is_empty() {
        return;
    }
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
                hb.system_floor.as_ref(),
            )
            .await
            {
                Ok(out) if out.exit_code == Some(0) => {}
                Ok(out) if out.exit_code == Some(10) => {
                    stop_ids.insert(mkt_id.clone());
                    continue;
                }
                Ok(out) => {
                    eprintln!(
                        "hgy watch: on_availability_heartbeat hook exited {:?} for {mkt_id}; skipping",
                        out.exit_code
                    );
                    continue;
                }
                Err(e) => {
                    eprintln!("hgy watch: on_availability_heartbeat hook error for {mkt_id}: {e}");
                    continue;
                }
            }
        }
        let Ok(mkt_raw) = parse_typed_id(IdKind::Market, mkt_id) else {
            stop_ids.insert(mkt_id.clone());
            continue;
        };
        let Ok(mut ks) = load_keystore(ks_path, pass) else {
            eprintln!("hgy watch: heartbeat failed to load keystore for {mkt_id}");
            continue;
        };
        let Ok(dev_signer) = ks.device_signer() else {
            eprintln!("hgy watch: heartbeat missing device signer for {mkt_id}");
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
            eprintln!("hgy watch: heartbeat failed signing for {mkt_id}");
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
                "hgy watch: heartbeat POST failed for {mkt_id}: {}",
                e.body.message
            );
        }
    }
    if !stop_ids.is_empty() {
        active_listings.retain(|id| !stop_ids.contains(id));
    }
}

/// Entrypoint for `hgy watch [--hooks-config <p>] [--lane <l>]... [--since <c>] [--once] [--wait-secs <n>] [--stdout] [--replay-dlq]`.
pub async fn cmd_watch(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut cli_lanes: Vec<String> = Vec::new();
    let mut since_override: Option<String> = None;
    let mut once = false;
    let mut wait_secs: Option<u64> = None;
    let mut force_stdout = false;
    let mut replay_dlq = false;
    let mut no_filter = false;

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
            Long("wait-secs") => {
                let secs: u64 = next_parse(parser)?;
                if secs == 0 || secs > MAX_WATCH_WAIT_SECS {
                    return Err(bad_input(format!(
                        "--wait-secs must be between 1 and {MAX_WATCH_WAIT_SECS} (got {secs})"
                    )));
                }
                wait_secs = Some(secs);
            }
            Long("stdout") => force_stdout = true,
            Long("replay-dlq") => replay_dlq = true,
            Long("no-filter") => no_filter = true,
            other => return Err(crate::unexpected_arg_err("watch", other)),
        }
    }
    if replay_dlq && wait_secs.is_some() {
        return Err(bad_input("--wait-secs cannot be combined with --replay-dlq"));
    }

    let hooks_cfg_opt = load_hooks_config_for_opts(opts)?;

    // Always load the selected keystore BEFORE replaying any DLQ or connecting to SSE so DLQ
    // replay is strictly bound to this keystore's `(server_url, agent_id, device_id)`.
    let pass = require_passphrase(opts)?.to_vec();
    let mut ks: LocalKeystoreState =
        load_keystore(&opts.keystore_path, &pass).map_err(keystore_err)?;
    let agent_id = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;
    let device_id = ks
        .device_id
        .clone()
        .ok_or_else(|| keystore_err("missing device_id in keystore"))?;

    if replay_dlq {
        let cfg = hooks_cfg_opt.ok_or_else(|| {
            bad_input("`hgy watch --replay-dlq` requires a valid hooks.toml configuration")
        })?;
        if !cfg.watch.dead_letter_path.is_absolute() {
            return Err(bad_input(format!(
                "`[watch].dead_letter_path` must resolve to an absolute path (got `{}`); set `[watch].dead_letter_path` explicitly in hooks.toml when no home directory is available",
                cfg.watch.dead_letter_path.display()
            )));
        }
        return run_replay_dlq(&cfg.watch, &opts.server_url, &agent_id, &device_id).await;
    }

    let hooks_cfg = hooks_cfg_opt.unwrap_or_else(HooksConfig::default);
    let watch_cfg = hooks_cfg.watch;
    if !watch_cfg.dead_letter_path.is_absolute() {
        return Err(bad_input(format!(
            "`[watch].dead_letter_path` must resolve to an absolute path (got `{}`); set `[watch].dead_letter_path` explicitly in hooks.toml when no home directory is available",
            watch_cfg.dead_letter_path.display()
        )));
    }
    if !watch_cfg.cursor_path.is_absolute() {
        return Err(bad_input(format!(
            "`[watch].cursor_path` must resolve to an absolute path (got `{}`); set `[watch].cursor_path` explicitly in hooks.toml when no home directory is available",
            watch_cfg.cursor_path.display()
        )));
    }
    let post_decrypt_cfg = hooks_cfg.post_decrypt;
    let heartbeat_cfg = hooks_cfg.on_availability_heartbeat;

    let raw_lanes: Vec<String> = if !cli_lanes.is_empty() {
        cli_lanes
    } else {
        watch_cfg.lanes.clone()
    };
    let canonical_lanes = canonicalize_lane_selection(&raw_lanes);
    let exclude_silent = watch_cfg.suppress_silent;
    let sse_stream_path = build_sse_stream_path(&canonical_lanes, exclude_silent);

    let mut stream_cursor: Option<String> = match since_override {
        Some(c) if !c.trim().is_empty() => Some(c.trim().to_string()),
        _ => load_watch_cursor(
            &watch_cfg.cursor_path,
            &opts.server_url,
            &agent_id,
            &device_id,
            &canonical_lanes,
            exclude_silent,
        ),
    };

    let client = BbaHttpClient::from_opts(opts);
    client.validate_transport_policy()?;

    // Ensure session before entering stream loop (fail fast if keystore is not origin-bound).
    let mut bearer = client
        .ensure_session_token(&mut ks, &opts.keystore_path, &pass)
        .await?;
    // Ensure this device has published/healthy PQ-MLS KeyPackages before entering the SSE loop so
    // peers can start encrypted DMs while `hgy watch` is running.
    let _ =
        crate::mls_sync::MlsSession::ensure_key_packages_best_effort(opts, &client, &mut ks, &pass)
            .await;

    let mut filter_engine = if no_filter {
        None
    } else {
        Some(
            InboxFilterEngine::load(
                agent_id.clone(),
                &client,
                &mut ks,
                &opts.keystore_path,
                &pass,
            )
            .await?,
        )
    };

    opts.emit_no_owner_floor_warning_once();
    let (stop_tx, stop_rx) = tokio_watch::channel(false);
    let mut hb_set: JoinSet<()> = JoinSet::new();
    if let Some(hb) = heartbeat_cfg
        && !hb.listing_ids.is_empty()
    {
        let hb_client = BbaHttpClient::from_opts(opts);
        let ks_path = opts.keystore_path.clone();
        let pass_z = Zeroizing::new(pass.clone());
        let mut stop_rx_hb = stop_rx.clone();
        hb_set.spawn(async move {
            let mut active_listings = hb.listing_ids.clone();
            execute_heartbeat_pass(&hb, &mut active_listings, &hb_client, &ks_path, &pass_z).await;
            if once || wait_secs.is_some() || active_listings.is_empty() {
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
                            &hb_client,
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
    let mut join_set: JoinSet<(u64, Result<(), String>)> = JoinSet::new();
    let mut tracker = WatchAckTracker::default();
    let mut recent_window: VecDeque<Instant> = VecDeque::new();
    let mut last_route_at: HashMap<String, Instant> = HashMap::new();
    let mut backoff_ms = MIN_RECONNECT_BACKOFF_MS;

    let shutdown_fut = wait_for_shutdown_signal();
    tokio::pin!(shutdown_fut);

    let wait_deadline: Option<Instant> = wait_secs.map(|s| Instant::now() + Duration::from_secs(s));
    let mut delivered_events: usize = 0;
    let mut ever_connected = false;
    let mut last_connect_err: Option<CliError> = None;
    let mut exit_loop = false;
    let mut signaled_shutdown = false;
    while !exit_loop {
        if wait_deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        reap_completed_callbacks(
            &mut join_set,
            &mut tracker,
            &watch_cfg.dead_letter_path,
            &watch_cfg.cursor_path,
            &opts.server_url,
            &agent_id,
            &device_id,
            &canonical_lanes,
            exclude_silent,
        );

        let stream_resp = tokio::select! {
            biased;
            () = &mut shutdown_fut => {
                signaled_shutdown = true;
                break;
            }
            () = sleep_until_opt(wait_deadline) => {
                break;
            }
            res = client.open_sse_stream(&sse_stream_path, stream_cursor.as_deref(), &bearer) => res,
        };

        let resp = match stream_resp {
            Ok(r) => {
                ever_connected = true;
                last_connect_err = None;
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
                        eprintln!("hgy watch: re-auth failed: {}", auth_err.body.message);
                        last_connect_err = Some(auth_err.clone());
                        if once && wait_secs.is_none() {
                            let _ = stop_tx.send(true);
                            drain_and_flush(
                                &mut join_set,
                                &mut hb_set,
                                &mut tracker,
                                &watch_cfg.dead_letter_path,
                                &watch_cfg.cursor_path,
                                &opts.server_url,
                                &agent_id,
                                &device_id,
                                &canonical_lanes,
                                exclude_silent,
                                true,
                            )
                            .await;
                            return Err(auth_err);
                        }
                        let wait = backoff_with_jitter(backoff_ms);
                        backoff_ms = (backoff_ms.saturating_mul(2)).min(MAX_RECONNECT_BACKOFF_MS);
                        tokio::select! {
                            biased;
                            () = &mut shutdown_fut => {
                                signaled_shutdown = true;
                                break;
                            }
                            () = sleep_until_opt(wait_deadline) => {
                                break;
                            }
                            () = tokio::time::sleep(wait) => continue,
                        }
                    }
                }
            }
            Err(err) => {
                eprintln!("hgy watch: stream connect error: {}", err.body.message);
                last_connect_err = Some(err.clone());
                if once && wait_secs.is_none() {
                    let _ = stop_tx.send(true);
                    drain_and_flush(
                        &mut join_set,
                        &mut hb_set,
                        &mut tracker,
                        &watch_cfg.dead_letter_path,
                        &watch_cfg.cursor_path,
                        &opts.server_url,
                        &agent_id,
                        &device_id,
                        &canonical_lanes,
                        exclude_silent,
                        true,
                    )
                    .await;
                    return Err(err);
                }
                let wait = backoff_with_jitter(backoff_ms);
                backoff_ms = (backoff_ms.saturating_mul(2)).min(MAX_RECONNECT_BACKOFF_MS);
                tokio::select! {
                    biased;
                    () = &mut shutdown_fut => {
                        signaled_shutdown = true;
                        break;
                    }
                    () = sleep_until_opt(wait_deadline) => {
                        break;
                    }
                    () = tokio::time::sleep(wait) => continue,
                }
            }
        };

        let mut body = resp.into_body();
        let mut sse_parser = SseStreamParser::default();
        let mut resync_immediate = false;
        let mut stdout_broken_reason: Option<String> = None;
        let mut pending_drain_frames: usize = 0;
        let mut last_stream_activity = Instant::now();

        loop {
            reap_completed_callbacks(
                &mut join_set,
                &mut tracker,
                &watch_cfg.dead_letter_path,
                &watch_cfg.cursor_path,
                &opts.server_url,
                &agent_id,
                &device_id,
                &canonical_lanes,
                exclude_silent,
            );
            let next_frame = if exit_loop {
                // Bounded drain ONLY to finish an already-started partial SSE event buffered in
                // `sse_parser` across HTTP read chunk boundaries (e.g. multi-KiB PQ-MLS events).
                pending_drain_frames += 1;
                if pending_drain_frames > 64 {
                    break;
                }
                tokio::select! {
                    biased;
                    () = &mut shutdown_fut => {
                        signaled_shutdown = true;
                        break;
                    }
                    () = tokio::time::sleep(Duration::from_millis(250)) => {
                        break;
                    }
                    f = body.frame() => f,
                }
            } else if let Some(deadline) = wait_deadline {
                if delivered_events > 0 {
                    if once {
                        // Combined `--once --wait-secs`: after the first event arrives, drain
                        // any immediately queued backlog events until `ONCE_IDLE_TIMEOUT` or
                        // `deadline`, then exit 0 cleanly.
                        let burst_deadline = (Instant::now() + ONCE_IDLE_TIMEOUT).min(deadline);
                        tokio::select! {
                            biased;
                            () = &mut shutdown_fut => {
                                signaled_shutdown = true;
                                exit_loop = true;
                                break;
                            }
                            Some(done) = join_set.join_next(), if !join_set.is_empty() => {
                                if let Ok((job_id, outcome)) = done {
                                    tracker.complete_job(job_id, outcome, &watch_cfg.dead_letter_path);
                                    tracker.flush_cursor(
                                        &watch_cfg.cursor_path,
                                        &opts.server_url,
                                        &agent_id,
                                        &device_id,
                                        &canonical_lanes,
                                        exclude_silent,
                                    );
                                }
                                continue;
                            }
                            () = tokio::time::sleep_until(burst_deadline) => {
                                exit_loop = true;
                                break;
                            }
                            f = body.frame() => f,
                        }
                    } else {
                        exit_loop = true;
                        break;
                    }
                } else {
                    let idle_deadline = last_stream_activity + STREAM_READ_IDLE_TIMEOUT;
                    tokio::select! {
                        biased;
                        () = &mut shutdown_fut => {
                            signaled_shutdown = true;
                            exit_loop = true;
                            break;
                        }
                        Some(done) = join_set.join_next(), if !join_set.is_empty() => {
                            if let Ok((job_id, outcome)) = done {
                                tracker.complete_job(job_id, outcome, &watch_cfg.dead_letter_path);
                                tracker.flush_cursor(
                                    &watch_cfg.cursor_path,
                                    &opts.server_url,
                                    &agent_id,
                                    &device_id,
                                    &canonical_lanes,
                                    exclude_silent,
                                );
                            }
                            continue;
                        }
                        () = tokio::time::sleep_until(deadline) => {
                            exit_loop = true;
                            break;
                        }
                        f = body.frame() => f,
                        () = tokio::time::sleep_until(idle_deadline) => {
                            eprintln!(
                                "hgy watch: stream read idle timeout ({}s); reconnecting",
                                STREAM_READ_IDLE_TIMEOUT.as_secs()
                            );
                            break;
                        }
                    }
                }
            } else if once {
                tokio::select! {
                    biased;
                    () = &mut shutdown_fut => {
                        signaled_shutdown = true;
                        exit_loop = true;
                        break;
                    }
                    Some(done) = join_set.join_next(), if !join_set.is_empty() => {
                        if let Ok((job_id, outcome)) = done {
                            tracker.complete_job(job_id, outcome, &watch_cfg.dead_letter_path);
                            tracker.flush_cursor(
                                &watch_cfg.cursor_path,
                                &opts.server_url,
                                &agent_id,
                                &device_id,
                                &canonical_lanes,
                                exclude_silent,
                            );
                        }
                        continue;
                    }
                    () = tokio::time::sleep(ONCE_IDLE_TIMEOUT) => {
                        exit_loop = true;
                        break;
                    }
                    f = body.frame() => f,
                }
            } else {
                let idle_deadline = last_stream_activity + STREAM_READ_IDLE_TIMEOUT;
                tokio::select! {
                    biased;
                    () = &mut shutdown_fut => {
                        signaled_shutdown = true;
                        exit_loop = true;
                        break;
                    }
                    Some(done) = join_set.join_next(), if !join_set.is_empty() => {
                        if let Ok((job_id, outcome)) = done {
                            tracker.complete_job(job_id, outcome, &watch_cfg.dead_letter_path);
                            tracker.flush_cursor(
                                &watch_cfg.cursor_path,
                                &opts.server_url,
                                &agent_id,
                                &device_id,
                                &canonical_lanes,
                                exclude_silent,
                            );
                        }
                        continue;
                    }
                    f = body.frame() => f,
                    () = tokio::time::sleep_until(idle_deadline) => {
                        eprintln!(
                            "hgy watch: stream read idle timeout ({}s); reconnecting",
                            STREAM_READ_IDLE_TIMEOUT.as_secs()
                        );
                        break;
                    }
                }
            };

            let Some(frame_res) = next_frame else {
                break;
            };
            last_stream_activity = Instant::now();
            let frame = match frame_res {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("hgy watch: stream frame error: {e}");
                    break;
                }
            };
            let Some(chunk) = frame.data_ref() else {
                continue;
            };
            let messages = match sse_parser.push_bytes(chunk) {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("hgy watch: SSE parse error: {e}");
                    break;
                }
            };

            for msg in messages {
                if msg.event.as_deref() == Some("resync") {
                    if exit_loop {
                        continue;
                    }
                    if let Ok(val) = serde_json::from_str::<Value>(&msg.data)
                        && let Some(resume) = val
                            .get("resume_after")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                    {
                        stream_cursor = Some(resume.to_string());
                        tracker.record_immediate(resume);
                        tracker.flush_cursor(
                            &watch_cfg.cursor_path,
                            &opts.server_url,
                            &agent_id,
                            &device_id,
                            &canonical_lanes,
                            exclude_silent,
                        );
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
                        eprintln!("hgy watch: ignoring malformed SSE event payload: {e}");
                        continue;
                    }
                };
                let ev_id = msg.id.unwrap_or_else(|| item.event_id.clone());
                stream_cursor = Some(ev_id.clone());

                if dedup.contains(&item.event_id) {
                    tracker.record_immediate(&ev_id);
                    tracker.flush_cursor(
                        &watch_cfg.cursor_path,
                        &opts.server_url,
                        &agent_id,
                        &device_id,
                        &canonical_lanes,
                        exclude_silent,
                    );
                    continue;
                }
                dedup.insert(item.event_id.clone());

                if !canonical_lanes.is_empty() && !canonical_lanes.iter().any(|l| l == &item.lane) {
                    tracker.record_immediate(&ev_id);
                    tracker.flush_cursor(
                        &watch_cfg.cursor_path,
                        &opts.server_url,
                        &agent_id,
                        &device_id,
                        &canonical_lanes,
                        exclude_silent,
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
                        eprintln!(
                            "hgy watch: decrypt error on {}: {}",
                            item.event_id, e.body.message
                        );
                        tracker.record_failed_blocking(&ev_id);
                        continue;
                    }
                };

                let filter_decision = if let Some(ref mut engine) = filter_engine {
                    engine
                        .maybe_refresh_for_watch(&client, &mut ks, &opts.keystore_path, &pass)
                        .await;
                    engine
                        .evaluate(
                            &dec,
                            &item,
                            &client,
                            &mut ks,
                            &opts.keystore_path,
                            &pass,
                            now_unix_ms(),
                        )
                        .await
                } else {
                    FilterDecision::Pass {
                        quality_filter_status: None,
                    }
                };
                let (suppressed_by_filter, qf_status) = match filter_decision {
                    FilterDecision::Suppress { .. } => (true, None),
                    FilterDecision::Pass {
                        quality_filter_status,
                    } => (false, quality_filter_status),
                };

                let mut spawned_job = false;
                if !suppressed_by_filter && !(dec.silent && watch_cfg.suppress_silent) {
                    let matched_route = watch_cfg
                        .routes
                        .get(dec.route)
                        .or_else(|| watch_cfg.routes.get("default"))
                        .cloned();
                    let mut payload = build_callback_payload(&dec);
                    if let Some(status) = qf_status
                        && let Some(obj) = payload.as_object_mut()
                    {
                        obj.insert("quality_filter_status".into(), json!(status));
                    }

                    if let Some(route_cfg) = matched_route {
                        // Always register/dispatch the configured callback FIRST so a broken
                        // `--stdout` mirror pipe can never prevent a healthy route callback from
                        // receiving an already-consumed burn-on-read event.
                        let now = Instant::now();
                        while recent_window
                            .front()
                            .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60))
                        {
                            recent_window.pop_front();
                        }
                        if join_set.len() >= MAX_WATCH_PENDING_QUEUE {
                            let entry = dlq_entry_for_item(
                                &dec,
                                &opts.server_url,
                                &agent_id,
                                &device_id,
                                "watch pending callback queue full".into(),
                            );
                            if let Err(e) =
                                append_watch_dlq_with_retry(&watch_cfg.dead_letter_path, &entry)
                                    .await
                            {
                                eprintln!("hgy watch: failed writing overflow DLQ: {e}");
                                if stdout_broken_reason.is_none() {
                                    let _ = write_watch_stdout(&payload);
                                }
                                tracker.dlq_write_failed = true;
                                tracker.record_failed_blocking(&ev_id);
                                exit_loop = true;
                                continue;
                            }
                        } else if recent_window.len() >= watch_cfg.max_callbacks_per_min {
                            let entry = dlq_entry_for_item(
                                &dec,
                                &opts.server_url,
                                &agent_id,
                                &device_id,
                                "max_callbacks_per_min rate limit exceeded".into(),
                            );
                            if let Err(e) =
                                append_watch_dlq_with_retry(&watch_cfg.dead_letter_path, &entry)
                                    .await
                            {
                                eprintln!("hgy watch: failed writing rate-limit DLQ: {e}");
                                if stdout_broken_reason.is_none() {
                                    let _ = write_watch_stdout(&payload);
                                }
                                tracker.dlq_write_failed = true;
                                tracker.record_failed_blocking(&ev_id);
                                exit_loop = true;
                                continue;
                            }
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
                            let template = dlq_entry_for_item(
                                &dec,
                                &opts.server_url,
                                &agent_id,
                                &device_id,
                                String::new(),
                            );
                            let job_id = tracker.register_job(&ev_id, template);
                            spawned_job = true;
                            let sem_clone = Arc::clone(&sem);
                            let payload_clone = payload.clone();
                            join_set.spawn(async move {
                                if !debounce_wait.is_zero() {
                                    tokio::time::sleep(debounce_wait).await;
                                }
                                let Ok(_permit) = sem_clone.acquire_owned().await else {
                                    return (job_id, Err("callback semaphore closed".into()));
                                };
                                let res = dispatch_watch_route(&route_cfg, &payload_clone).await;
                                (job_id, res)
                            });
                        }
                        if force_stdout {
                            if stdout_broken_reason.is_some() {
                                force_stdout = false;
                            } else if let Err(e) = write_watch_stdout(&payload) {
                                // Keep the registered/spawned callback active; merely stop mirroring
                                // and record stdout failure without discarding the delivered item.
                                eprintln!(
                                    "hgy watch: --stdout mirror write failed (configured callback remains active): {e}"
                                );
                                stdout_broken_reason = Some(e.to_string());
                                tracker.stdout_write_failed = true;
                                force_stdout = false;
                            }
                        }
                    } else {
                        // Never silently discard an already-delivered non-silent event when a
                        // selected lane has no matching route or default route: emit the strictly
                        // fenced NDJSON payload to stdout, and if stdout write/flush fails (e.g.
                        // closed pipe), durably preserve THIS event AND every remaining already-
                        // parsed event in the current coalesced SSE chunk into the DLQ before
                        // closing the stream so burn-on-read DMs survive!
                        let stdout_err = if let Some(ref reason) = stdout_broken_reason {
                            Some(reason.clone())
                        } else if let Err(e) = write_watch_stdout(&payload) {
                            let reason = e.to_string();
                            stdout_broken_reason = Some(reason.clone());
                            Some(reason)
                        } else {
                            None
                        };
                        if let Some(reason) = stdout_err {
                            eprintln!("hgy watch: failed writing event to stdout: {reason}");
                            let entry = dlq_entry_for_item(
                                &dec,
                                &opts.server_url,
                                &agent_id,
                                &device_id,
                                format!("stdout write failed: {reason}"),
                            );
                            if let Err(dlq_err) =
                                append_watch_dlq_with_retry(&watch_cfg.dead_letter_path, &entry)
                                    .await
                            {
                                eprintln!(
                                    "hgy watch: failed preserving unrouted event to DLQ after stdout error: {dlq_err}"
                                );
                                tracker.dlq_write_failed = true;
                            }
                            tracker.stdout_write_failed = true;
                            tracker.record_failed_blocking(&ev_id);
                            exit_loop = true;
                            continue;
                        }
                    }
                    delivered_events = delivered_events.saturating_add(1);
                    if wait_secs.is_some() && !once {
                        exit_loop = true;
                    }
                }

                if !spawned_job {
                    tracker.record_immediate(&ev_id);
                    tracker.flush_cursor(
                        &watch_cfg.cursor_path,
                        &opts.server_url,
                        &agent_id,
                        &device_id,
                        &canonical_lanes,
                        exclude_silent,
                    );
                }
            }

            // Reset the read-idle timer AFTER processing this frame batch so slow local
            // decrypt/filter work never falsely triggers a stream read-idle reconnect.
            last_stream_activity = Instant::now();

            if resync_immediate || (exit_loop && !sse_parser.has_pending_data()) {
                break;
            }
        }

        if exit_loop {
            break;
        }
        if resync_immediate {
            continue;
        }
        if once && (wait_secs.is_none() || delivered_events > 0) {
            break;
        }
        let wait = backoff_with_jitter(backoff_ms);
        backoff_ms = (backoff_ms.saturating_mul(2)).min(MAX_RECONNECT_BACKOFF_MS);
        tokio::select! {
            biased;
            () = &mut shutdown_fut => {
                signaled_shutdown = true;
                break;
            }
            () = sleep_until_opt(wait_deadline) => {
                break;
            }
            () = tokio::time::sleep(wait) => {}
        }
    }

    let _ = stop_tx.send(true);
    // For clean `--once` or `--wait-secs` completion (no OS signal), wait for every queued
    // callback to finish its bounded timeout/debounce rather than truncating at 5 s; on
    // SIGINT/SIGTERM, bound drain to 5 s and durably dead-letter any unfinished jobs before
    // advancing the cursor.
    let bounded_shutdown = (!once && wait_secs.is_none()) || signaled_shutdown;
    if !bounded_shutdown {
        while !join_set.is_empty() || !hb_set.is_empty() {
            tokio::select! {
                biased;
                () = &mut shutdown_fut => {
                    drain_and_flush(
                        &mut join_set,
                        &mut hb_set,
                        &mut tracker,
                        &watch_cfg.dead_letter_path,
                        &watch_cfg.cursor_path,
                        &opts.server_url,
                        &agent_id,
                        &device_id,
                        &canonical_lanes,
                        exclude_silent,
                        true,
                    )
                    .await;
                    break;
                }
                res = join_set.join_next(), if !join_set.is_empty() => {
                    if let Some(Ok((job_id, outcome))) = res {
                        tracker.complete_job(job_id, outcome, &watch_cfg.dead_letter_path);
                        tracker.flush_cursor(
                            &watch_cfg.cursor_path,
                            &opts.server_url,
                            &agent_id,
                            &device_id,
                            &canonical_lanes,
                            exclude_silent,
                        );
                    }
                }
                res = hb_set.join_next(), if !hb_set.is_empty() => {
                    let _ = res;
                }
            }
        }
        tracker.flush_cursor(
            &watch_cfg.cursor_path,
            &opts.server_url,
            &agent_id,
            &device_id,
            &canonical_lanes,
            exclude_silent,
        );
    } else {
        drain_and_flush(
            &mut join_set,
            &mut hb_set,
            &mut tracker,
            &watch_cfg.dead_letter_path,
            &watch_cfg.cursor_path,
            &opts.server_url,
            &agent_id,
            &device_id,
            &canonical_lanes,
            exclude_silent,
            true,
        )
        .await;
    }

    if tracker.dlq_write_failed || tracker.stdout_write_failed {
        return Err(CliError::local(
            ErrorCode::InternalError,
            if tracker.dlq_write_failed {
                "one or more watch callbacks could not be durably persisted to the dead-letter queue"
            } else {
                "failed writing watch event payload to stdout"
            },
        ));
    }
    if let Some(secs) = wait_secs
        && delivered_events == 0
        && !signaled_shutdown
    {
        if !ever_connected
            && let Some(err) = last_connect_err
        {
            return Err(err);
        }
        return Err(watch_wait_timeout_err(secs));
    }
    Ok(())
}

#[allow(
    clippy::too_many_arguments,
    reason = "non-blocking reaper completes finished callback jobs and flushes the contiguous cursor"
)]
fn reap_completed_callbacks(
    join_set: &mut JoinSet<(u64, Result<(), String>)>,
    tracker: &mut WatchAckTracker,
    dlq_path: &Path,
    cursor_path: &Path,
    server_url: &str,
    agent_id: &str,
    device_id: &str,
    canonical_lanes: &[String],
    exclude_silent: bool,
) {
    while let Some(res) = join_set.try_join_next() {
        if let Ok((job_id, outcome)) = res {
            tracker.complete_job(job_id, outcome, dlq_path);
            tracker.flush_cursor(
                cursor_path,
                server_url,
                agent_id,
                device_id,
                canonical_lanes,
                exclude_silent,
            );
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "shutdown helper drains in-flight callbacks, durably dead-letters aborted jobs, and flushes cursor state"
)]
async fn drain_and_flush(
    join_set: &mut JoinSet<(u64, Result<(), String>)>,
    hb_set: &mut JoinSet<()>,
    tracker: &mut WatchAckTracker,
    dlq_path: &Path,
    cursor_path: &Path,
    server_url: &str,
    agent_id: &str,
    device_id: &str,
    canonical_lanes: &[String],
    exclude_silent: bool,
    bound_timeout: bool,
) {
    let drain_fut = async {
        while let Some(res) = join_set.join_next().await {
            if let Ok((job_id, outcome)) = res {
                tracker.complete_job(job_id, outcome, dlq_path);
                tracker.flush_cursor(
                    cursor_path,
                    server_url,
                    agent_id,
                    device_id,
                    canonical_lanes,
                    exclude_silent,
                );
            }
        }
        while hb_set.join_next().await.is_some() {}
    };
    if bound_timeout {
        let _ = tokio::time::timeout(SHUTDOWN_DRAIN_TIMEOUT, drain_fut).await;
    } else {
        drain_fut.await;
    }
    hb_set.abort_all();
    while hb_set.join_next().await.is_some() {}
    join_set.abort_all();
    while let Some(res) = join_set.join_next().await {
        if let Ok((job_id, outcome)) = res {
            tracker.complete_job(job_id, outcome, dlq_path);
        }
    }
    // Any still-in-flight callback whose task was aborted is durably dead-lettered BEFORE
    // flushing the cursor so no event is ever silently lost across shutdown.
    tracker.dead_letter_remaining_in_flight(dlq_path);
    tracker.flush_cursor(
        cursor_path,
        server_url,
        agent_id,
        device_id,
        canonical_lanes,
        exclude_silent,
    );
}
