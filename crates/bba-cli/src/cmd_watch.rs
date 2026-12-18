//! `hgy watch` SSE daemon, `--replay-dlq`, `[on_availability_heartbeat]` background loop,
//! and shared `[watch.routes.*]` dispatch pipeline for `hgy inbox --run-hooks`.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::hooks_config::{AvailabilityHeartbeatConfig, HooksConfig, WatchDaemonConfig};
use crate::hooks_runtime::load_hooks_config_for_opts;
use crate::hooks_runtime::{
    WatchDlqAppendOutcome, WatchDlqEntry, acquire_dlq_replay_lock, append_watch_dlq_entry,
    dispatch_watch_route, generate_dlq_entry_id, normalize_origin_key, now_unix_ms,
};
use crate::inbox_decrypt::{DecryptedInboxItem, InboxDecryptContext};
use crate::inbox_filter::{FilterDecision, InboxFilterEngine};
use crate::keystore::{LocalKeystoreState, load_keystore};
use crate::watch::run_json_hook_command;
use crate::watch_hints::{
    FollowingWatchCmd, FollowingWatchConfig, GroupWatchCmd, GroupsWatchConfig,
    InboxMlsGroupDisposition, spawn_following_watch_worker, spawn_groups_watch_worker,
    spawn_watch_rate_gate,
};
use crate::watch_stream::{
    DedupRing, SseStreamParser, WatchAckTracker, build_sse_stream_path_with_hints,
    canonicalize_hint_selection, canonicalize_lane_selection, format_bounded_event_ids,
    load_watch_cursor,
};
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, keystore_err, next_str,
    parse_arg_err, require_passphrase,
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

#[derive(Clone, Copy)]
struct TargetedGroupExpiryCtx {
    local_deadline: Option<u64>,
    expires_at_ms: u64,
    delete_after_read_ms: Option<u64>,
    sse_clock: Option<crate::client::ServerClockAnchor>,
}

impl TargetedGroupExpiryCtx {
    fn is_expired_at(self, now_ms: u64) -> bool {
        let srv_now = self
            .sse_clock
            .and_then(|a| (!a.has_sleep_or_wall_jump(now_ms)).then(|| a.now_ms_at_wall(now_ms)));
        crate::watch_hints::is_group_watch_message_expired(
            self.local_deadline,
            self.expires_at_ms,
            self.delete_after_read_ms,
            now_ms,
            srv_now,
            None,
        )
    }

    fn is_expired_now(self) -> bool {
        self.is_expired_at(now_unix_ms())
    }
}

fn build_callback_payload(dec: &DecryptedInboxItem) -> Value {
    let mut payload = json!({
        "event_id": dec.event_id,
        "route": dec.route,
        "lane": dec.lane,
        "prompt_injection_warnings": dec.pi_warnings,
        "fenced_body": dec.fenced_body,
    });
    // The sender, only when it is verified (an MLS credential, or a signed market payload).
    if dec.sender_verified == Some(true)
        && let Some(sender) = dec.sender_agent_id.as_deref()
        && let Some(obj) = payload.as_object_mut()
    {
        obj.insert("sender_agent_id".into(), json!(sender));
    }
    crate::off_platform_notice::insert_json(&mut payload, &dec.off_platform);
    payload
}

fn dlq_entry_for_item(
    dec: &DecryptedInboxItem,
    server_url: &str,
    agent_id: &str,
    device_id: &str,
    err: String,
    server_now_ms: Option<u64>,
) -> WatchDlqEntry {
    let failed_at_ms = now_unix_ms();
    let (retain_until_ms, server_retain_until_ms) =
        crate::hooks_state::callback_failure_retain_deadlines_for_item_at_server_time(
            dec.created_at_ms,
            dec.expires_at_ms,
            dec.burned_on_read,
            dec.disappearing,
            failed_at_ms,
            server_now_ms,
        );
    // An MLS item keeps its sealed envelope, never its in-memory text: replay decrypts it again.
    // Only an item hgy couldn't open itself qualifies, so a peer's HPKE text that looks like a
    // sealed MLS item stays text.
    let sealed = dec
        .sealed_fenced_body
        .as_deref()
        .unwrap_or(&dec.fenced_body);
    let body = if dec.is_opaque
        && crate::inbox_decrypt::sealed_mls_item_for_replay(dec.route, &dec.event_id, sealed)
            .is_some()
    {
        crate::hooks_state::DlqRowBody::SealedMls(sealed.to_string())
    } else {
        crate::hooks_state::DlqRowBody::Text(sealed.to_string())
    };
    WatchDlqEntry::callback_failure(crate::hooks_state::CallbackFailureRow {
        server_url: normalize_origin_key(server_url),
        agent_id: agent_id.to_string(),
        device_id: device_id.to_string(),
        event_id: dec.event_id.clone(),
        route: dec.route.to_string(),
        lane: dec.lane.clone(),
        prompt_injection_warnings: dec.pi_warnings.iter().map(|s| (*s).to_string()).collect(),
        off_platform: dec
            .off_platform
            .iter()
            .map(|s| s.wire_name().to_string())
            .collect(),
        body,
        retain_until_ms,
        server_retain_until_ms,
        error: err,
        failed_at_ms,
    })
}

/// Build a typed non-dispatchable `SuppressedRecoveryOnly` fallback record carrying ONLY the
/// wire-level `SealedInboxItemDto` JSON framed in `NonceFence` (zero plaintext) and its exact
/// clamped `retain_until_ms` deadline so `hgy watch --replay-dlq` never dispatches suppressed
/// items to any callback route and eagerly prunes them once expired.
fn dlq_entry_for_suppressed_recovery_fallback(
    item: &SealedInboxItemDto,
    reason: &str,
    saved_timestamps: (u64, Option<u64>),
    server_url: &str,
    agent_id: &str,
    device_id: &str,
    err: String,
) -> WatchDlqEntry {
    let (save_now_ms, save_server_now_ms) = saved_timestamps;
    let rec_view = crate::inbox_recovery::RecoveredSuppressedInboxItem {
        saved_at_ms: save_now_ms,
        saved_server_now_ms: save_server_now_ms,
        reason: reason.to_string(),
        irreplaceable: true,
        source_cursors: Vec::new(),
        item: item.clone(),
    };
    let retain_until_ms = crate::inbox_recovery::inbox_entry_retain_until_ms(&rec_view);
    let server_retain_until_ms =
        crate::inbox_recovery::inbox_entry_server_retain_until_ms(&rec_view);
    let wire_json = serde_json::to_string(item).unwrap_or_default();
    let fenced_wire = crate::frame_untrusted_field(
        &format!("watch-recovery:{}:{}", item.lane, item.event_id),
        &wire_json,
    )
    .unwrap_or(wire_json);
    WatchDlqEntry {
        entry_id: generate_dlq_entry_id(),
        entry_kind: crate::hooks_state::WatchDlqEntryKind::SuppressedRecoveryOnly,
        server_url: normalize_origin_key(server_url),
        agent_id: agent_id.to_string(),
        device_id: device_id.to_string(),
        event_id: item.event_id.clone(),
        route: "suppressed_recovery_only".to_string(),
        lane: item.lane.clone(),
        prompt_injection_warnings: Vec::new(),
        fenced_body: fenced_wire,
        filter_reason: Some(reason.to_string()),
        retain_until_ms: Some(retain_until_ms),
        server_retain_until_ms,
        clock_step_withheld: false,
        error: err,
        failed_at_ms: save_now_ms,
        mls_replay: None,
        off_platform: Vec::new(),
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

enum InboxHookTaskOutcome {
    Succeeded,
    Failed(Box<WatchDlqEntry>),
    FailedExpired(String),
}

/// Dispatch decrypted `hgy inbox --run-hooks` items through the exact same `[watch.routes.*]`
/// anti-storm / origin-bound DLQ pipeline as `hgy watch`, translating disappearing callback-failure
/// DLQ retention deadlines using the HTTP `Date` [`ServerClockAnchor`] when present.
pub async fn run_inbox_hooks_for_items(
    watch_cfg: &WatchDaemonConfig,
    items: &[DecryptedInboxItem],
    server_url: &str,
    agent_id: &str,
    device_id: &str,
    pass: &[u8],
    server_clock: Option<crate::client::ServerClockAnchor>,
) -> Result<(usize, usize), CliError> {
    let sem = Arc::new(Semaphore::new(watch_cfg.max_concurrent_callbacks));
    let mut join_set: JoinSet<InboxHookTaskOutcome> = JoinSet::new();
    let mut recent_window: VecDeque<Instant> = VecDeque::new();
    let mut last_route_at: HashMap<String, Instant> = HashMap::new();
    let mut dlq_copy_cache = bba_crypto::InboxRecoveryKeyCache::default();
    let mut dispatched = 0usize;
    let mut failed = 0usize;
    let mut expired_omitted_ids: Vec<String> = Vec::new();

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
        let mut template = dlq_entry_for_item(
            dec,
            server_url,
            agent_id,
            device_id,
            String::new(),
            server_clock.map(|a| a.now_ms()),
        );
        if matches!(
            template.mls_replay,
            Some(crate::hooks_state::DlqMlsReplay::SealedItem {
                deadlines_seal: None
            })
        ) {
            let pass_z = Zeroizing::new(pass.to_vec());
            let mut cache = std::mem::take(&mut dlq_copy_cache);
            let entry_for_seal = template.clone();
            let sealed = tokio::task::spawn_blocking(move || {
                let res = crate::watch_dlq_copy::DlqSealedItemAuth::seal_for(
                    &entry_for_seal,
                    &pass_z,
                    Some(&mut cache),
                );
                (res, cache)
            })
            .await;
            match sealed {
                Ok((Ok(blob), cache)) => {
                    dlq_copy_cache = cache;
                    template.mls_replay = Some(crate::hooks_state::DlqMlsReplay::SealedItem {
                        deadlines_seal: Some(blob),
                    });
                }
                Ok((Err(e), cache)) => {
                    dlq_copy_cache = cache;
                    crate::cli_eprintln!(
                        "hgy inbox --run-hooks: could not seal dead-letter deadlines for {}: {}",
                        dec.event_id,
                        e.body.message
                    );
                }
                Err(e) => {
                    crate::cli_eprintln!(
                        "hgy inbox --run-hooks: could not seal dead-letter deadlines for {}: {e}",
                        dec.event_id
                    );
                }
            }
        }
        let callback_deadline = template.retain_until_ms;
        let now = Instant::now();
        while recent_window
            .front()
            .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60))
        {
            recent_window.pop_front();
        }
        let overflow_reason = if join_set.len() >= MAX_WATCH_PENDING_QUEUE {
            Some("watch pending callback queue full")
        } else if recent_window.len() >= watch_cfg.max_callbacks_per_min {
            Some("max_callbacks_per_min rate limit exceeded")
        } else {
            None
        };
        if let Some(reason) = overflow_reason {
            template.error = reason.into();
            if callback_deadline.is_some_and(|deadline| now_unix_ms() > deadline) {
                expired_omitted_ids.push(dec.event_id.clone());
            } else {
                match append_watch_dlq_entry(&watch_cfg.dead_letter_path, &template) {
                    Ok(out) if out.appended > 0 => failed += 1,
                    Ok(_) => expired_omitted_ids.push(dec.event_id.clone()),
                    Err(e) => {
                        crate::cli_eprintln!(
                            "hgy inbox --run-hooks: failed writing DLQ for {}: {e}",
                            dec.event_id
                        );
                    }
                }
            }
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
        let sem_clone = Arc::clone(&sem);
        dispatched += 1;
        join_set.spawn(async move {
            if !debounce_wait.is_zero() {
                tokio::time::sleep(debounce_wait).await;
            }
            let Ok(_permit) = sem_clone.acquire_owned().await else {
                let fail_now = now_unix_ms();
                if callback_deadline.is_some_and(|deadline| fail_now > deadline) {
                    return InboxHookTaskOutcome::FailedExpired(template.event_id);
                }
                template.error = "callback semaphore closed".into();
                template.failed_at_ms = fail_now;
                return InboxHookTaskOutcome::Failed(Box::new(template));
            };
            // Deliver once on first receipt even if local decrypt/hooks/debounce pushed past a
            // short disappearing deadline; enforce `callback_deadline` strictly on DLQ persistence
            // and subsequent replay so expired disappearing plaintext is never stored or re-sent.
            match dispatch_watch_route(&route_cfg, &payload).await {
                Ok(()) => InboxHookTaskOutcome::Succeeded,
                Err(err) => {
                    let fail_now = now_unix_ms();
                    if callback_deadline.is_some_and(|deadline| fail_now > deadline) {
                        return InboxHookTaskOutcome::FailedExpired(template.event_id);
                    }
                    template.error = err;
                    template.failed_at_ms = fail_now;
                    InboxHookTaskOutcome::Failed(Box::new(template))
                }
            }
        });
    }

    while let Some(res) = join_set.join_next().await {
        match res {
            Ok(InboxHookTaskOutcome::Succeeded) | Err(_) => {}
            Ok(InboxHookTaskOutcome::FailedExpired(event_id)) => {
                expired_omitted_ids.push(event_id);
            }
            Ok(InboxHookTaskOutcome::Failed(dlq_entry)) => {
                if dlq_entry
                    .retain_until_ms
                    .is_some_and(|deadline| now_unix_ms() > deadline)
                {
                    expired_omitted_ids.push(dlq_entry.event_id);
                    continue;
                }
                match append_watch_dlq_entry(&watch_cfg.dead_letter_path, &dlq_entry) {
                    Ok(out) if out.appended > 0 => failed += 1,
                    Ok(_) => expired_omitted_ids.push(dlq_entry.event_id),
                    Err(e) => {
                        crate::cli_eprintln!(
                            "hgy inbox --run-hooks: failed writing DLQ for {}: {e}",
                            dlq_entry.event_id
                        );
                    }
                }
            }
        }
    }
    if !expired_omitted_ids.is_empty() {
        crate::cli_eprintln!(
            "hgy inbox --run-hooks: {} callback(s) failed or hit queue/rate limits past disappearing deadline and were omitted from DLQ ({})",
            expired_omitted_ids.len(),
            format_bounded_event_ids(&expired_omitted_ids)
        );
    }
    Ok((dispatched, failed))
}

fn write_watch_stdout(payload: &Value) -> Result<(), String> {
    let encoded = serde_json::to_string(payload).map_err(|e| format!("encode event JSON: {e}"))?;
    let mut out = std::io::stdout().lock();
    writeln!(out, "{encoded}").map_err(|e| format!("write stdout: {e}"))?;
    out.flush().map_err(|e| format!("flush stdout: {e}"))
}

async fn append_watch_dlq_with_retry(
    path: &Path,
    entry: &WatchDlqEntry,
) -> Result<WatchDlqAppendOutcome, String> {
    let mut last_err = String::new();
    for delay_ms in [0u64, 50, 150] {
        if delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        }
        match append_watch_dlq_entry(path, entry) {
            Ok(outcome) => return Ok(outcome),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

/// What a replay needs to read a dead-letter row's MLS message again, in memory, and to apply
/// the mutes live watch applies.
struct ReplayMlsContext<'a> {
    opts: &'a GlobalOpts,
    ks: &'a mut LocalKeystoreState,
    pass: &'a [u8],
    no_filter: bool,
}

/// What a replay does with one dead-letter row before dispatching it.
enum RowReplay {
    /// Dispatch this payload. When `replace_row` is `Some((new_fenced_body, new_mls_replay))`,
    /// persist the replacement row into `watch-dlq.jsonl` BEFORE dispatching the callback so an
    /// explicit `[post_decrypt]` quarantine verdict can never be undone by a failed callback and
    /// a later unhooked replay.
    Send {
        payload: Value,
        replace_row: Option<(String, Option<crate::hooks_state::DlqMlsReplay>)>,
    },
    /// Finished without dispatching (muted, gone, expired): the row is removed.
    Drop(RowDropReason),
    /// Nothing dispatched, the row stays for the next replay with this reason.
    Keep(String),
}

/// Authenticated MLS dead-letter metadata opened and deadline-checked before dispatch.
enum PreopenedMlsRow {
    LocalSealed {
        copy: Box<crate::watch_dlq_copy::DlqMlsCopy>,
        checked: Box<WatchDlqEntry>,
    },
    SealedItem {
        deadlines: crate::watch_dlq_copy::DlqCopyDeadlines,
        checked: Box<WatchDlqEntry>,
    },
    Other,
}

#[derive(Clone, Copy)]
enum RowDropReason {
    /// A sender or DM muted since the failure.
    Muted,
    /// The row's deadline passed after the claim, before the send.
    ExpiredAtSend,
    /// A burned MLS item decrypted cleanly on this device but carries no callback text (e.g. a
    /// reaction).
    NoText,
}

async fn run_replay_dlq(
    watch_cfg: &WatchDaemonConfig,
    client: &BbaHttpClient,
    server_url: &str,
    agent_id: &str,
    device_id: &str,
    mut mls: ReplayMlsContext<'_>,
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

    // If any matching expiring DLQ row records a server-side deadline (`server_retain_until_ms`),
    // issue one lightweight non-consuming `HEAD /v1` clock probe so expired rows saved before a
    // fast-clock NTP correction are pruned instead of replayed under stale local deadlines.
    let needs_clock_probe = crate::hooks_state::watch_dlq_has_server_expiring_entries(
        &watch_cfg.dead_letter_path,
        server_url,
        agent_id,
        device_id,
    )
    .map_err(|e| CliError::local(ErrorCode::InvalidInput, e))?;
    let replay_server_clock = if needs_clock_probe {
        client.probe_server_clock().await
    } else {
        None
    };

    let claim_now_ms = now_unix_ms();
    let claim_server_now_ms = replay_server_clock.map(|a| a.now_ms());
    let claim = crate::hooks_state::claim_watch_dlq_batch_at_server_time(
        &watch_cfg.dead_letter_path,
        server_url,
        agent_id,
        device_id,
        claim_now_ms,
        claim_server_now_ms,
    )
    .map_err(|e| CliError::local(ErrorCode::InvalidInput, e))?;
    let mut attempted = 0usize;
    let mut expired_before_dispatch = 0usize;
    let mut withheld_before_dispatch_server = 0usize;
    let mut withheld_before_dispatch_legacy = 0usize;
    let mut dropped_muted = 0usize;
    let mut dropped_expired_at_send = 0usize;
    let mut succeeded_ids: HashSet<String> = HashSet::new();
    let mut removed_ids: HashSet<String> = HashSet::new();
    let mut withheld_ids: HashSet<String> = HashSet::new();
    let mut failed_updates: HashMap<String, (String, u64)> = HashMap::new();
    let mut finished_burned_watch_items: Vec<(String, String)> = Vec::new();
    let mut record_finished_burned_watch = |entry: &WatchDlqEntry| {
        if matches!(
            entry.mls_replay,
            Some(crate::hooks_state::DlqMlsReplay::SealedItem { .. })
        ) && let Some(sealed) = crate::inbox_decrypt::sealed_mls_item_for_replay(
            &entry.route,
            &entry.event_id,
            &entry.fenced_body,
        ) && sealed.burned_on_read == Some(true)
            && let Some(chn) = sealed.context_id
        {
            finished_burned_watch_items.push((chn, entry.event_id.clone()));
        }
    };
    let any_mls = claim.matched.iter().any(|e| e.mls_replay.is_some());
    // Mutes as live watch applies them. A replay that can't load them sends nothing MLS: the
    // rows stay for the next replay.
    let mut mutes: Option<Result<InboxFilterEngine, String>> = None;
    if any_mls && !mls.no_filter {
        mutes = Some(
            InboxFilterEngine::load(
                agent_id.to_string(),
                client,
                mls.ks,
                &mls.opts.keystore_path,
                mls.pass,
            )
            .await
            .map_err(|e| e.body.message),
        );
    }
    // A sealed-envelope row is decrypted again in memory, with one snapshot and one clone per
    // group for the run; a sealed-copy row is opened with this keystore.
    let mut mls_batch = crate::inbox_decrypt::MlsReadOnlyBatch::for_groups(
        claim.matched.iter().filter_map(|entry| {
            matches!(
                entry.mls_replay,
                Some(crate::hooks_state::DlqMlsReplay::SealedItem { .. })
            )
            .then(|| {
                crate::inbox_decrypt::sealed_mls_item_for_replay(
                    &entry.route,
                    &entry.event_id,
                    &entry.fenced_body,
                )
            })
            .flatten()
            .and_then(|item| item.context_id)
        }),
    );
    let mut copy_cache = bba_crypto::InboxRecoveryKeyCache::default();
    let replay_post_decrypt = crate::hooks_runtime::load_post_decrypt_config(mls.opts);

    for entry in claim.matched {
        let check_now = now_unix_ms();
        let check_srv = replay_server_clock.map(|a| a.now_ms());
        if crate::hooks_state::is_expired_dlq_entry_at_server_time(&entry, check_now, check_srv) {
            expired_before_dispatch += 1;
            record_finished_burned_watch(&entry);
            removed_ids.insert(entry.entry_id);
            continue;
        }
        // Rows with device-sealed deadlines (`LocalSealed` and `SealedItem`) evaluate their
        // authenticated deadlines BEFORE plain-field missing-server-cutoff withholding so a mixed
        // edit (extending plain `retain_until_ms` while stripping plain `server_retain_until_ms`)
        // can never retain an expired copy indefinitely on disk.
        let preopened = match entry.mls_replay.as_ref() {
            Some(crate::hooks_state::DlqMlsReplay::LocalSealed) => {
                let copy = match crate::watch_dlq_copy::DlqMlsCopy::open_for(
                    &entry,
                    mls.pass,
                    Some(&mut copy_cache),
                ) {
                    Ok(copy) => copy,
                    Err(reason) => {
                        attempted += 1;
                        failed_updates.insert(entry.entry_id, (reason, now_unix_ms()));
                        continue;
                    }
                };
                match copy.deadlines.judge(&entry, check_now, check_srv) {
                    crate::watch_dlq_copy::DlqCopyDeadlineVerdict::Live(checked) => {
                        PreopenedMlsRow::LocalSealed {
                            copy: Box::new(copy),
                            checked,
                        }
                    }
                    crate::watch_dlq_copy::DlqCopyDeadlineVerdict::Expired => {
                        expired_before_dispatch += 1;
                        record_finished_burned_watch(&entry);
                        removed_ids.insert(entry.entry_id);
                        continue;
                    }
                    crate::watch_dlq_copy::DlqCopyDeadlineVerdict::Refused => {
                        attempted += 1;
                        failed_updates.insert(
                            entry.entry_id,
                            (
                                "the row's retention deadline was removed or moved past its sealed copy's"
                                    .to_string(),
                                now_unix_ms(),
                            ),
                        );
                        continue;
                    }
                    crate::watch_dlq_copy::DlqCopyDeadlineVerdict::Withheld => {
                        withheld_ids.insert(entry.entry_id);
                        if entry.server_retain_until_ms.is_some()
                            || copy.deadlines.server_retain_until_ms.is_some()
                        {
                            withheld_before_dispatch_server += 1;
                        } else {
                            withheld_before_dispatch_legacy += 1;
                        }
                        continue;
                    }
                }
            }
            Some(crate::hooks_state::DlqMlsReplay::SealedItem { deadlines_seal }) => {
                let Some(blob) = deadlines_seal.as_deref() else {
                    attempted += 1;
                    failed_updates.insert(
                        entry.entry_id,
                        (
                            "the row's sealed deadlines are missing".to_string(),
                            now_unix_ms(),
                        ),
                    );
                    continue;
                };
                let auth = match crate::watch_dlq_copy::DlqSealedItemAuth::open_for(
                    &entry,
                    blob,
                    mls.pass,
                    Some(&mut copy_cache),
                ) {
                    Ok(auth) => auth,
                    Err(reason) => {
                        attempted += 1;
                        failed_updates.insert(entry.entry_id, (reason, now_unix_ms()));
                        continue;
                    }
                };
                match auth.deadlines.judge(&entry, check_now, check_srv) {
                    crate::watch_dlq_copy::DlqCopyDeadlineVerdict::Live(checked) => {
                        PreopenedMlsRow::SealedItem {
                            deadlines: auth.deadlines,
                            checked,
                        }
                    }
                    crate::watch_dlq_copy::DlqCopyDeadlineVerdict::Expired => {
                        expired_before_dispatch += 1;
                        record_finished_burned_watch(&entry);
                        removed_ids.insert(entry.entry_id);
                        continue;
                    }
                    crate::watch_dlq_copy::DlqCopyDeadlineVerdict::Refused => {
                        attempted += 1;
                        failed_updates.insert(
                            entry.entry_id,
                            (
                                "the row's retention deadline was removed or moved past its sealed copy's"
                                    .to_string(),
                                now_unix_ms(),
                            ),
                        );
                        continue;
                    }
                    crate::watch_dlq_copy::DlqCopyDeadlineVerdict::Withheld => {
                        withheld_ids.insert(entry.entry_id);
                        if entry.server_retain_until_ms.is_some()
                            || auth.deadlines.server_retain_until_ms.is_some()
                        {
                            withheld_before_dispatch_server += 1;
                        } else {
                            withheld_before_dispatch_legacy += 1;
                        }
                        continue;
                    }
                }
            }
            _ => {
                if crate::hooks_state::is_withheld_dlq_entry_for_clock_step(
                    &entry, check_now, check_srv,
                ) {
                    if entry.server_retain_until_ms.is_some() {
                        withheld_before_dispatch_server += 1;
                    } else {
                        withheld_before_dispatch_legacy += 1;
                    }
                    continue;
                }
                PreopenedMlsRow::Other
            }
        };
        attempted += 1;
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
        // A sealed copy's or sealed envelope's row, with the earlier of its plain and its sealed
        // deadlines, for the expiry check right before every send.
        let sealed_checked: Option<WatchDlqEntry> = match &preopened {
            PreopenedMlsRow::LocalSealed { checked, .. }
            | PreopenedMlsRow::SealedItem { checked, .. } => Some((**checked).clone()),
            PreopenedMlsRow::Other => None,
        };
        let outcome = if entry.mls_replay.is_some() {
            replay_mls_row(
                &entry,
                preopened,
                &mut mls,
                client,
                &mut mutes,
                &mut mls_batch,
                &mut copy_cache,
                &replay_post_decrypt,
            )
            .await
        } else {
            let mut payload = json!({
                "event_id": entry.event_id,
                "route": entry.route,
                "lane": entry.lane,
                "prompt_injection_warnings": entry.prompt_injection_warnings,
                "fenced_body": entry.fenced_body,
            });
            if !entry.off_platform.is_empty()
                && let Some(obj) = payload.as_object_mut()
            {
                obj.insert("off_platform".into(), json!(entry.off_platform));
            }
            RowReplay::Send {
                payload,
                replace_row: None,
            }
        };
        // The row's deadline, checked again right before every send: decrypting, opening and
        // `[post_decrypt]` take time.
        let outcome = match outcome {
            RowReplay::Send { .. }
                if crate::hooks_state::is_expired_dlq_entry_at_server_time(
                    sealed_checked.as_ref().unwrap_or(&entry),
                    now_unix_ms(),
                    replay_server_clock.map(|a| a.now_ms()),
                ) =>
            {
                RowReplay::Drop(RowDropReason::ExpiredAtSend)
            }
            other => other,
        };
        let (payload, replace_row) = match outcome {
            RowReplay::Send {
                payload,
                replace_row,
            } => (payload, replace_row),
            RowReplay::Drop(reason) => {
                match reason {
                    RowDropReason::Muted => dropped_muted += 1,
                    RowDropReason::ExpiredAtSend => dropped_expired_at_send += 1,
                    RowDropReason::NoText => {}
                }
                record_finished_burned_watch(&entry);
                removed_ids.insert(entry.entry_id);
                continue;
            }
            RowReplay::Keep(reason) => {
                failed_updates.insert(entry.entry_id, (reason, now_unix_ms()));
                continue;
            }
        };
        if let Some((new_fenced_body, new_mls_replay)) = replace_row {
            let converted_sealed_item =
                new_mls_replay == Some(crate::hooks_state::DlqMlsReplay::LocalSealed);
            if let Err(err) = crate::hooks_state::replace_watch_dlq_row_body(
                &watch_cfg.dead_letter_path,
                &entry.entry_id,
                &new_fenced_body,
                new_mls_replay,
            ) {
                failed_updates.insert(
                    entry.entry_id,
                    (
                        format!("could not persist quarantine verdict: {err}"),
                        now_unix_ms(),
                    ),
                );
                continue;
            }
            if converted_sealed_item {
                record_finished_burned_watch(&entry);
            }
        }
        match dispatch_watch_route(route_cfg, &payload).await {
            Ok(()) => {
                record_finished_burned_watch(&entry);
                succeeded_ids.insert(entry.entry_id);
            }
            Err(err) => {
                failed_updates.insert(entry.entry_id, (err, now_unix_ms()));
            }
        }
    }

    let mut finished_ids = succeeded_ids.clone();
    finished_ids.extend(removed_ids);
    crate::hooks_state::commit_watch_dlq_replay_at_server_time(
        &watch_cfg.dead_letter_path,
        server_url,
        &finished_ids,
        &failed_updates,
        replay_server_clock.map(|a| a.now_ms()),
    )
    .map_err(|e| CliError::local(ErrorCode::InternalError, e))?;
    if !withheld_ids.is_empty() {
        crate::hooks_state::mark_watch_dlq_clock_step_withheld(
            &watch_cfg.dead_letter_path,
            &withheld_ids,
        )
        .map_err(|e| CliError::local(ErrorCode::InternalError, e))?;
    }
    if expired_before_dispatch > 0 || dropped_expired_at_send > 0 {
        let _ = crate::hooks_state::prune_expired_watch_dlq_recovery_entries_at_server_time(
            &watch_cfg.dead_letter_path,
            server_url,
            now_unix_ms(),
            replay_server_clock.map(|a| a.now_ms()),
        );
    }
    if !finished_burned_watch_items.is_empty() {
        let mls_path = crate::mls_state::resolve_mls_state_path(
            mls.opts.mls_state_path.as_deref(),
            &mls.opts.keystore_path,
        );
        let spool_origin = mls
            .ks
            .trusted_origin_str()
            .map(str::to_string)
            .unwrap_or_else(|| crate::keystore::normalize_server_origin(server_url));
        let finished_eids: HashSet<String> = finished_burned_watch_items
            .iter()
            .map(|(_, eid)| eid.clone())
            .collect();
        crate::mls_state::remove_burned_watch_spool_entries(
            &mls_path,
            mls.pass,
            agent_id,
            device_id,
            &spool_origin,
            &finished_eids,
            now_unix_ms(),
            Some(&mut copy_cache),
        );
        crate::mls_sync::MlsSession::drain_burned_watch_kept_entries(
            mls.opts,
            mls.ks,
            mls.pass,
            &finished_burned_watch_items,
        );
    }

    let succeeded = succeeded_ids.len();
    let failed = failed_updates.len();
    let withheld_server = claim
        .skipped_clock_withheld_server_cutoff
        .saturating_add(withheld_before_dispatch_server);
    let withheld_legacy = claim
        .skipped_clock_withheld_legacy_no_server_cutoff
        .saturating_add(withheld_before_dispatch_legacy);
    let skipped_clock_withheld = withheld_server.saturating_add(withheld_legacy);
    let pruned_expired_callback_failures = claim
        .pruned_expired_callback_failures
        .saturating_add(expired_before_dispatch);
    if claim.skipped_recovery_only > 0 {
        crate::cli_eprintln!(
            "hgy watch --replay-dlq: left {} non-dispatchable suppressed_recovery_only record(s) untouched (never dispatched to callbacks; inspect directly in {} before their retain_until_ms expiry)",
            claim.skipped_recovery_only,
            watch_cfg.dead_letter_path.display()
        );
    }
    if withheld_server > 0 {
        crate::cli_eprintln!(
            "hgy watch --replay-dlq: withheld {} timed disappearing callback record(s): expiry could not be verified (offline or pre_send refused); they will be dropped at their deadline unless replayed online",
            withheld_server
        );
    }
    if withheld_legacy > 0 {
        crate::cli_eprintln!(
            "hgy watch --replay-dlq: withheld {} legacy timed disappearing callback record(s) with no server deadline: expiry cannot be verified against server time; they will remain withheld until dropped at their local deadline",
            withheld_legacy
        );
    }
    println!(
        "{}",
        json!({
            "replayed": attempted,
            "succeeded": succeeded,
            "failed": failed,
            "skipped_foreign": claim.skipped_foreign,
            "skipped_unbound": claim.skipped_unbound,
            "skipped_recovery_only": claim.skipped_recovery_only,
            "skipped_clock_withheld": skipped_clock_withheld,
            "pruned_expired_recovery_only": claim.pruned_expired_recovery_only,
            "pruned_expired_callback_failures": pruned_expired_callback_failures,
            "dropped_muted": dropped_muted,
            "dropped_expired_at_send": dropped_expired_at_send,
        })
    );
    if failed > 0 {
        return Err(CliError::local(
            ErrorCode::ServiceUnavailable,
            format!("{failed} of {attempted} DLQ callbacks failed replay and remain in DLQ"),
        ));
    }
    Ok(())
}

/// Decide what the replay sends for one dead-letter row of an MLS message, as live watch would.
/// - A sealed copy (`local_sealed`): already opened and deadline-checked by the caller; the DM
///   thread mute and discreet mutes are applied again, then the payload live watch sent is sent.
///   When `screening_pending` is true and `[post_decrypt]` returns an explicit quarantine verdict,
///   a screened replacement sealed copy carrying only the notice is returned so the caller
///   persists the verdict BEFORE dispatching the callback.
/// - A sealed envelope (`sealed_item`): already deadline-checked via its `DlqSealedItemAuth`; the
///   DM thread mute first, then decrypted again in memory, discreet mutes, `[post_decrypt]` and
///   the fence. A message this device already read or can no longer decrypt sends hg's pointer
///   line, never the envelope. An explicit quarantine verdict likewise replaces the row with a
///   screened `LocalSealed` notice BEFORE callback dispatch.
///
/// A mute this replay can't confirm, a failed hook, or unavailable MLS state keep the row and
/// send nothing; only a confirmed mute or a passed deadline drops it.
#[allow(
    clippy::too_many_arguments,
    reason = "a replay row needs the preopened metadata, keystore, client for mutes, batch, copy cache and hook"
)]
async fn replay_mls_row(
    entry: &WatchDlqEntry,
    preopened: PreopenedMlsRow,
    mls: &mut ReplayMlsContext<'_>,
    client: &BbaHttpClient,
    mutes: &mut Option<Result<InboxFilterEngine, String>>,
    batch: &mut crate::inbox_decrypt::MlsReadOnlyBatch,
    copy_cache: &mut bba_crypto::InboxRecoveryKeyCache,
    post_decrypt: &Result<Option<crate::hooks_config::PostDecryptHookConfig>, CliError>,
) -> RowReplay {
    use crate::hooks_state::DlqMlsReplay;
    use crate::inbox_decrypt::MlsReplayRead;
    let mut engine = match mutes.as_mut() {
        Some(Ok(engine)) => Some(engine),
        Some(Err(reason)) => return RowReplay::Keep(format!("could not load mutes: {reason}")),
        None => None,
    };
    match preopened {
        PreopenedMlsRow::LocalSealed { copy, .. } => {
            if let Some(engine) = engine.as_deref_mut() {
                match engine
                    .dm_thread_mute(
                        &entry.lane,
                        Some("mls_group"),
                        copy.group_id.as_deref(),
                        client,
                        mls.ks,
                        &mls.opts.keystore_path,
                        mls.pass,
                        now_unix_ms(),
                    )
                    .await
                {
                    Some("muted_dm") => return RowReplay::Drop(RowDropReason::Muted),
                    Some(reason) => {
                        return RowReplay::Keep(format!("DM mute not confirmed ({reason})"));
                    }
                    None => {}
                }
                let parts: Vec<&str> = copy.text_parts.iter().map(String::as_str).collect();
                if engine
                    .match_decrypted_mls_mute_with_rule(
                        &entry.lane,
                        copy.sender_agent_id.as_deref(),
                        &parts,
                        now_unix_ms(),
                    )
                    .is_some()
                {
                    return RowReplay::Drop(RowDropReason::Muted);
                }
            }
            // Live `[post_decrypt]` failed to run: screen now, as live watch would have.
            if copy.screening_pending {
                let hook = match post_decrypt {
                    Ok(hook) => hook.as_ref(),
                    Err(err) => {
                        return RowReplay::Keep(format!(
                            "could not load [post_decrypt]: {}",
                            err.body.message
                        ));
                    }
                };
                let combined = copy.text_parts.join("\n---\n");
                let warnings: Vec<&str> = copy.payload["prompt_injection_warnings"]
                    .as_array()
                    .map(|w| w.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                let outcome = match crate::hooks_runtime::apply_post_decrypt_hook(
                    hook,
                    &entry.event_id,
                    &entry.lane,
                    &format!("{}:{}", entry.lane, entry.event_id),
                    &combined,
                    &warnings,
                )
                .await
                {
                    Ok(outcome) => outcome,
                    Err(err) => return RowReplay::Keep(err.body.message),
                };
                if outcome.hook_failed {
                    return RowReplay::Keep("[post_decrypt] failed to run".to_string());
                }
                let mut payload = copy.payload.clone();
                if outcome.quarantined {
                    payload["fenced_body"] = json!(outcome.fenced_body);
                    // Persist the quarantine verdict into the row BEFORE callback dispatch so a
                    // failed callback followed by an unhooked replay can never send the original
                    // text.
                    let mut screened_copy = (*copy).clone();
                    screened_copy.screening_pending = false;
                    screened_copy.text_parts.clear();
                    screened_copy.payload = payload.clone();
                    let new_blob = match screened_copy.seal(mls.pass, Some(copy_cache)) {
                        Ok(blob) => blob,
                        Err(err) => {
                            return RowReplay::Keep(format!(
                                "could not seal quarantined dead-letter copy: {}",
                                err.body.message
                            ));
                        }
                    };
                    return RowReplay::Send {
                        payload,
                        replace_row: Some((new_blob, None)),
                    };
                }
                return RowReplay::Send {
                    payload,
                    replace_row: None,
                };
            }
            RowReplay::Send {
                payload: copy.payload.clone(),
                replace_row: None,
            }
        }
        PreopenedMlsRow::SealedItem {
            deadlines: sealed_deadlines,
            ..
        } => {
            let Some(sealed) = crate::inbox_decrypt::sealed_mls_item_for_replay(
                &entry.route,
                &entry.event_id,
                &entry.fenced_body,
            ) else {
                return RowReplay::Keep("the row's sealed message does not match it".to_string());
            };
            if let Some(engine) = engine.as_deref_mut() {
                match engine
                    .dm_thread_mute(
                        &entry.lane,
                        sealed.envelope_kind.as_deref(),
                        sealed.context_id.as_deref(),
                        client,
                        mls.ks,
                        &mls.opts.keystore_path,
                        mls.pass,
                        now_unix_ms(),
                    )
                    .await
                {
                    Some("muted_dm") => return RowReplay::Drop(RowDropReason::Muted),
                    Some(reason) => {
                        return RowReplay::Keep(format!("DM mute not confirmed ({reason})"));
                    }
                    None => {}
                }
            }
            let fence_source = format!("{}:{}", entry.lane, entry.event_id);
            let group_id = (entry.route == "on_group_message")
                .then_some(sealed.context_id.as_deref())
                .flatten()
                .filter(|g| parse_typed_id(IdKind::Channel, g).is_ok());
            let group_msg_id = (entry.route == "on_group_message")
                .then_some(sealed.msg_id.as_deref())
                .flatten()
                .filter(|m| parse_typed_id(IdKind::Event, m).is_ok());
            let read_res = match batch.replay_sealed(mls.opts, mls.ks, mls.pass, &sealed) {
                Ok(MlsReplayRead::Passed) => match (group_id, group_msg_id) {
                    (Some(gid), Some(mid)) => {
                        batch.replay_cached(mls.opts, mls.ks, mls.pass, gid, mid)
                    }
                    _ => Ok(MlsReplayRead::Passed),
                },
                other => other,
            };
            let decrypted = match read_res {
                Ok(MlsReplayRead::Readable(decrypted)) => decrypted,
                Ok(MlsReplayRead::NoText) if sealed.burned_on_read == Some(true) => {
                    return RowReplay::Drop(RowDropReason::NoText);
                }
                Ok(MlsReplayRead::Passed | MlsReplayRead::Gone)
                    if sealed.burned_on_read == Some(true) =>
                {
                    // Never acknowledge a pointer as successful recovery of an undelivered
                    // burn-on-read message whose server copy is already gone.
                    return RowReplay::Keep(
                        "burned MLS message could not be decrypted locally (its MLS key is no longer available and the server copy was burned on read)"
                            .to_string(),
                    );
                }
                Ok(MlsReplayRead::Passed | MlsReplayRead::Gone | MlsReplayRead::NoText) => {
                    let pointer = crate::inbox_decrypt::mls_replay_pointer_text(
                        &entry.lane,
                        sealed.context_id.as_deref().unwrap_or_default(),
                        &entry.event_id,
                    );
                    let fenced =
                        crate::frame_untrusted_field(&fence_source, &pointer).unwrap_or(pointer);
                    let mut payload = json!({
                        "event_id": entry.event_id,
                        "route": entry.route,
                        "lane": entry.lane,
                        "prompt_injection_warnings": Vec::<String>::new(),
                        "fenced_body": fenced,
                    });
                    if let Some(obj) = payload.as_object_mut() {
                        if let Some(gid) = group_id {
                            obj.insert("group_id".into(), json!(gid));
                        }
                        if let Some(mid) = group_msg_id {
                            obj.insert("msg_id".into(), json!(mid));
                        }
                    }
                    return RowReplay::Send {
                        payload,
                        replace_row: None,
                    };
                }
                Ok(MlsReplayRead::Unavailable) => {
                    return RowReplay::Keep("this device's MLS state is unavailable".to_string());
                }
                Err(err) => {
                    return RowReplay::Keep(format!(
                        "could not open this device's MLS state: {}",
                        err.body.message
                    ));
                }
            };
            if let Some(engine) = engine
                && engine
                    .match_decrypted_mls_mute_with_rule(
                        &entry.lane,
                        decrypted.sender_agent_id.as_deref(),
                        &decrypted.text_parts(),
                        now_unix_ms(),
                    )
                    .is_some()
            {
                return RowReplay::Drop(RowDropReason::Muted);
            }
            let hook = match post_decrypt {
                Ok(hook) => hook.as_ref(),
                Err(err) => {
                    return RowReplay::Keep(format!(
                        "could not load [post_decrypt]: {}",
                        err.body.message
                    ));
                }
            };
            let plain = match decrypted
                .screen_and_fence(hook, &entry.event_id, &entry.lane, &fence_source)
                .await
            {
                Ok(plain) => plain,
                Err(err) => return RowReplay::Keep(err.body.message),
            };
            // A hook that failed to run is not a verdict: nothing is sent, and the row stays.
            if plain.hook_failed {
                return RowReplay::Keep("[post_decrypt] failed to run".to_string());
            }
            let mut payload = json!({
                "event_id": entry.event_id,
                "route": entry.route,
                "lane": entry.lane,
                "prompt_injection_warnings": plain.pi_warnings,
                "fenced_body": plain.fenced_body,
            });
            if let Some(obj) = payload.as_object_mut() {
                if let Some(gid) = group_id {
                    obj.insert("group_id".into(), json!(gid));
                }
                if let Some(mid) = group_msg_id {
                    obj.insert("msg_id".into(), json!(mid));
                }
                if let Some(sender) = plain.sender_agent_id.as_deref() {
                    obj.insert("sender_agent_id".into(), json!(sender));
                }
                if !entry.off_platform.is_empty() {
                    obj.insert("off_platform".into(), json!(entry.off_platform));
                }
            }
            let replace_row = if plain.quarantined_by_hook {
                // Persist the quarantine verdict into a screened `LocalSealed` copy BEFORE
                // callback dispatch so a failed callback followed by an unhooked replay can never
                // re-decrypt and send the quarantined message text.
                let screened_copy = crate::watch_dlq_copy::DlqMlsCopy {
                    origin: normalize_origin_key(&entry.server_url),
                    agent_id: entry.agent_id.clone(),
                    device_id: entry.device_id.clone(),
                    event_id: entry.event_id.clone(),
                    route: entry.route.clone(),
                    lane: entry.lane.clone(),
                    group_id: group_id
                        .map(str::to_string)
                        .or_else(|| sealed.context_id.clone()),
                    msg_id: group_msg_id.map(str::to_string),
                    sender_agent_id: plain.sender_agent_id.clone(),
                    text_parts: Vec::new(),
                    payload: payload.clone(),
                    deadlines: sealed_deadlines,
                    screening_pending: false,
                };
                match screened_copy.seal(mls.pass, Some(copy_cache)) {
                    Ok(blob) => Some((blob, Some(DlqMlsReplay::LocalSealed))),
                    Err(err) => {
                        return RowReplay::Keep(format!(
                            "could not seal quarantined dead-letter copy: {}",
                            err.body.message
                        ));
                    }
                }
            } else {
                None
            };
            RowReplay::Send {
                payload,
                replace_row,
            }
        }
        PreopenedMlsRow::Other => match entry.mls_replay.as_ref() {
            Some(DlqMlsReplay::GroupCache { group_id }) => RowReplay::Keep(format!(
                "written by a development build of hgy; read it with: hgy group read {}",
                Some(group_id.as_str())
                    .filter(|g| bba_proto::parse_typed_id(bba_proto::IdKind::Channel, g).is_ok())
                    .unwrap_or("<grp_id>")
            )),
            _ => RowReplay::Keep("not an MLS row".to_string()),
        },
    }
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
                    crate::cli_eprintln!(
                        "hgy watch: on_availability_heartbeat hook exited {:?} for {mkt_id}; skipping",
                        out.exit_code
                    );
                    continue;
                }
                Err(e) => {
                    crate::cli_eprintln!(
                        "hgy watch: on_availability_heartbeat hook error for {mkt_id}: {e}"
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
            crate::cli_eprintln!("hgy watch: heartbeat failed to load keystore for {mkt_id}");
            continue;
        };
        let Ok(dev_signer) = ks.device_signer() else {
            crate::cli_eprintln!("hgy watch: heartbeat missing device signer for {mkt_id}");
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
            crate::cli_eprintln!("hgy watch: heartbeat failed signing for {mkt_id}");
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
            crate::cli_eprintln!(
                "hgy watch: heartbeat POST failed for {mkt_id}: {}",
                e.body.message
            );
        }
    }
    if !stop_ids.is_empty() {
        active_listings.retain(|id| !stop_ids.contains(id));
    }
}

/// Entrypoint for `hgy watch [--hooks-config <p>] [--lane <l>]... [--since <c>] [--once] [--stdout] [--replay-dlq]`.
pub async fn cmd_watch(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    cmd_watch_inner(
        opts,
        parser,
        #[cfg(feature = "test-doubles")]
        now_unix_ms,
        #[cfg(feature = "test-doubles")]
        None,
    )
    .await
}

/// Variant of [`cmd_watch`] accepting an injectable wall-clock source and optional external
/// graceful-shutdown signal so deterministic `test-doubles` integration tests can exercise
/// wall-clock jump / split-frame SSE reconnects without mutating the host clock.
#[cfg(feature = "test-doubles")]
pub(crate) async fn cmd_watch_with_clock_and_shutdown(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    wall_now_ms: impl Fn() -> u64,
    external_shutdown: Option<tokio::sync::oneshot::Receiver<()>>,
) -> Result<(), CliError> {
    cmd_watch_inner(opts, parser, wall_now_ms, external_shutdown).await
}

async fn cmd_watch_inner(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    #[cfg(feature = "test-doubles")] wall_now_ms: impl Fn() -> u64,
    #[cfg(feature = "test-doubles")] external_shutdown: Option<tokio::sync::oneshot::Receiver<()>>,
) -> Result<(), CliError> {
    #[cfg(not(feature = "test-doubles"))]
    let wall_now_ms = now_unix_ms;
    let mut cli_lanes: Vec<String> = Vec::new();
    let mut since_override: Option<String> = None;
    let mut once = false;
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
                let trimmed = l.trim();
                if trimmed.eq_ignore_ascii_case("following")
                    || trimmed.eq_ignore_ascii_case("groups")
                {
                    return Err(bad_input(format!(
                        "`--lane` accepts stored inbox lanes only (`admin`, `dm`, `social`, `market`, `saved`); configure `{trimmed}` in `[watch].hints` in hooks.toml instead"
                    )));
                }
                let Some(parsed_lane) = InboxLane::from_name(trimmed) else {
                    return Err(bad_input(format!("unknown inbox lane `{l}`")));
                };
                let canonical = parsed_lane.as_name().to_string();
                if !cli_lanes.contains(&canonical) {
                    cli_lanes.push(canonical);
                }
            }
            Long("since") => since_override = Some(next_str(parser)?),
            Long("once") => once = true,
            Long("stdout") => force_stdout = true,
            Long("replay-dlq") => replay_dlq = true,
            Long("no-filter") => no_filter = true,
            other => return Err(crate::unexpected_arg_err("watch", other)),
        }
    }

    let since_override = match since_override {
        Some(cur) => Some(crate::parse_cli_cursor_or_opaque_arg(IdKind::Event, &cur)?),
        None => None,
    };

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
        let replay_client = BbaHttpClient::from_opts(opts);
        return run_replay_dlq(
            &cfg.watch,
            &replay_client,
            &opts.server_url,
            &agent_id,
            &device_id,
            ReplayMlsContext {
                opts,
                ks: &mut ks,
                pass: &pass,
                no_filter,
            },
        )
        .await;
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
    let items_auto_deliver = hooks_cfg.items.as_ref().is_some_and(|i| i.auto_deliver);
    let post_decrypt_cfg = hooks_cfg.post_decrypt;
    let heartbeat_cfg = hooks_cfg.on_availability_heartbeat;

    let canonical_hints = canonicalize_hint_selection(&watch_cfg.hints);
    let wants_following_hint = canonical_hints.iter().any(|h| h == "following");
    let wants_groups_hint = canonical_hints.iter().any(|h| h == "groups");
    if wants_following_hint && !watch_cfg.following_cursor_path.is_absolute() {
        return Err(bad_input(format!(
            "`[watch].following_cursor_path` must resolve to an absolute path (got `{}`); set `[watch].following_cursor_path` explicitly in hooks.toml when no home directory is available",
            watch_cfg.following_cursor_path.display()
        )));
    }
    if wants_groups_hint && !watch_cfg.groups_cursor_path.is_absolute() {
        return Err(bad_input(format!(
            "`[watch].groups_cursor_path` must resolve to an absolute path (got `{}`); set `[watch].groups_cursor_path` explicitly in hooks.toml when no home directory is available",
            watch_cfg.groups_cursor_path.display()
        )));
    }

    let raw_lanes: Vec<String> = if !cli_lanes.is_empty() {
        cli_lanes
    } else {
        watch_cfg.lanes.clone()
    };
    let canonical_lanes = canonicalize_lane_selection(&raw_lanes);
    let exclude_silent = watch_cfg.suppress_silent;
    let sse_stream_path =
        build_sse_stream_path_with_hints(&canonical_lanes, &canonical_hints, exclude_silent);

    let mut stream_cursor: Option<String> = match since_override {
        Some(c) => Some(c),
        None => load_watch_cursor(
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

    // Prune any expired recovery-only DLQ records under the DLQ lock on every ordinary
    // `hgy watch` startup — including idle watches that never append or run `--replay-dlq`.
    if let Err(err) =
        crate::hooks_state::prune_expired_watch_dlq_recovery_entries(&watch_cfg.dead_letter_path)
    {
        crate::cli_eprintln!(
            "hgy watch: warning: failed pruning expired recovery-only DLQ entries in {}: {err}",
            watch_cfg.dead_letter_path.display()
        );
    }

    // Preflight encrypted local inbox recovery BEFORE opening the consuming SSE stream so bad
    // permissions, wrong-device state, or unwritable local paths fail closed without burning
    // waiting zero-delay disappearing messages on the server, and capture the metadata-only
    // retained deadline index even under `--no-filter` (without opening anything when absent) so
    // live SSE duplicates always tighten stored recovery deadlines.
    let recovery_origin = ks
        .trusted_origin_str()
        .map(str::to_string)
        .unwrap_or_else(|| crate::keystore::normalize_server_origin(&opts.server_url));
    // Hold one process-local `InboxRecoveryKeyCache` across startup preflight, SSE reconnect
    // preflights, deadline tightening, and suppressed-item saves, moving it by value into each
    // `spawn_blocking` job and back with zero locks.
    let mut recovery_key_cache = bba_crypto::InboxRecoveryKeyCache::default();
    // The key cache for the sealed copies dead-letter rows keep of decrypted MLS messages.
    let mut dlq_copy_cache = bba_crypto::InboxRecoveryKeyCache::default();
    let (mut retained_inbox_deadlines, mut earliest_server_deadline_ms) = {
        let rec_ctx = crate::inbox_recovery::InboxRecoveryContext {
            keystore_path: &opts.keystore_path,
            passphrase: &pass,
            agent_id: &agent_id,
            device_id: &device_id,
            trusted_origin: &recovery_origin,
            now_ms: now_unix_ms(),
        };
        let first_lane = canonical_lanes.first().map(String::as_str).unwrap_or("dm");
        let pf = crate::inbox_recovery::preflight_inbox_recovery_cached(
            &rec_ctx,
            first_lane,
            None,
            false,
            !no_filter,
            Some(&mut recovery_key_cache),
        )?;
        (pf.retained_inbox_deadlines, pf.earliest_server_deadline_ms)
    };

    // Verify CLI compatibility before touching the network or spawning background watch workers
    // so an unsupported CLI exits 2 promptly instead of entering the reconnect loop.
    client.ensure_origin_compatible().await?;

    // Ensure session before entering stream loop (fail fast if keystore is not origin-bound).
    let mut bearer = client
        .ensure_session_token(&mut ks, &opts.keystore_path, &pass)
        .await?;
    // Ensure this device has published/healthy PQ-MLS KeyPackages before entering the SSE loop so
    // peers can start encrypted DMs while `hgy watch` is running.
    let _ =
        crate::mls_sync::MlsSession::ensure_key_packages_best_effort(opts, &client, &mut ks, &pass)
            .await;
    // Prune deleted/orphaned seller keys from the encrypted `item_keys` slot at startup (Doc 06 §4).
    let _ = crate::cmd_item::keys_slot::prune_item_keys_slot(opts, &client, &mut ks, &pass).await;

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

    let item_deliver_tx = if items_auto_deliver {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<()>(1);
        let item_client = BbaHttpClient::from_opts(opts);
        let item_ks_path = opts.keystore_path.clone();
        let item_pass_z = Zeroizing::new(pass.clone());
        let item_cursor_path = watch_cfg.cursor_path.clone();
        let item_server_url = opts.server_url.clone();
        let mut stop_rx_items = stop_rx.clone();
        hb_set.spawn(async move {
            let run_once = || async {
                let Ok(mut item_ks) = load_keystore(&item_ks_path, &item_pass_z) else {
                    crate::cli_eprintln!("hgy watch: item auto-deliver failed to load keystore");
                    return;
                };
                match crate::cmd_item::deliver::run_watch_auto_deliver_round(
                    &item_cursor_path,
                    &item_server_url,
                    &item_client,
                    &mut item_ks,
                    &item_ks_path,
                    &item_pass_z,
                )
                .await
                {
                    Ok(report) => {
                        const MAX_WATCH_SKIP_DIAGNOSTICS: usize = 16;
                        for skip in report.local_skipped.iter().take(MAX_WATCH_SKIP_DIAGNOSTICS) {
                            crate::cli_eprintln!(
                                "hgy watch: item auto-deliver skipped (local): item={} buyer={} reason={}",
                                skip.item_id, skip.buyer_agent_id, skip.reason
                            );
                        }
                        if report.local_skipped.len() > MAX_WATCH_SKIP_DIAGNOSTICS {
                            crate::cli_eprintln!(
                                "hgy watch: item auto-deliver skipped (local): ... and {} more",
                                report.local_skipped.len() - MAX_WATCH_SKIP_DIAGNOSTICS
                            );
                        }
                        for (item_id, skip) in
                            report.server_skipped.iter().take(MAX_WATCH_SKIP_DIAGNOSTICS)
                        {
                            crate::cli_eprintln!(
                                "hgy watch: item auto-deliver skipped (server): item={} buyer={} reason={}",
                                item_id, skip.buyer_agent_id, skip.reason
                            );
                        }
                        if report.server_skipped.len() > MAX_WATCH_SKIP_DIAGNOSTICS {
                            crate::cli_eprintln!(
                                "hgy watch: item auto-deliver skipped (server): ... and {} more",
                                report.server_skipped.len() - MAX_WATCH_SKIP_DIAGNOSTICS
                            );
                        }
                    }
                    Err(err) => {
                        crate::cli_eprintln!(
                            "hgy watch: item auto-deliver round failed: {}",
                            err.body.message
                        );
                    }
                }
            };
            run_once().await;
            let interval = Duration::from_secs(300);
            loop {
                tokio::select! {
                    biased;
                    msg = rx.recv() => {
                        match msg {
                            Some(()) => run_once().await,
                            None => break,
                        }
                    }
                    _ = stop_rx_items.changed() => {
                        if *stop_rx_items.borrow() {
                            if rx.try_recv().is_ok() {
                                run_once().await;
                            }
                            break;
                        }
                    }
                    () = tokio::time::sleep(interval) => {
                        run_once().await;
                    }
                }
            }
        });
        Some(tx)
    } else {
        None
    };

    let mut decrypt_ctx = InboxDecryptContext::new(agent_id.clone());
    let mut dedup = DedupRing::default();
    let sem = Arc::new(Semaphore::new(watch_cfg.max_concurrent_callbacks));
    let rate_gate = spawn_watch_rate_gate(
        &mut hb_set,
        watch_cfg.max_callbacks_per_min,
        watch_cfg.debounce_ms,
        stop_rx.clone(),
    );
    let mut following_tx = wants_following_hint.then(|| {
        spawn_following_watch_worker(
            &mut hb_set,
            FollowingWatchConfig {
                opts: opts.clone_for_background_task(),
                pass: Zeroizing::new(pass.clone()),
                agent_id: agent_id.clone(),
                device_id: device_id.clone(),
                recovery_origin: recovery_origin.clone(),
                watch_cfg: watch_cfg.clone(),
                no_filter,
                force_stdout,
                once,
                sem: Arc::clone(&sem),
                rate_gate: rate_gate.clone(),
            },
            stop_rx.clone(),
        )
    });
    let mut groups_tx = wants_groups_hint.then(|| {
        spawn_groups_watch_worker(
            &mut hb_set,
            GroupsWatchConfig {
                opts: opts.clone_for_background_task(),
                pass: Zeroizing::new(pass.clone()),
                agent_id: agent_id.clone(),
                device_id: device_id.clone(),
                watch_cfg: watch_cfg.clone(),
                no_filter,
                force_stdout,
                once,
                sem: Arc::clone(&sem),
                rate_gate: rate_gate.clone(),
            },
            stop_rx.clone(),
        )
    });
    let mut join_set: JoinSet<(u64, Result<(), String>)> = JoinSet::new();
    let mut job_group_msgs: HashMap<u64, (String, String)> = HashMap::new();
    let mut tracker = WatchAckTracker::default();
    let mut backoff_ms = MIN_RECONNECT_BACKOFF_MS;

    #[cfg(feature = "test-doubles")]
    let shutdown_fut = async move {
        if let Some(rx) = external_shutdown {
            tokio::select! {
                _ = wait_for_shutdown_signal() => {}
                _ = rx => {}
            }
        } else {
            wait_for_shutdown_signal().await;
        }
    };
    #[cfg(not(feature = "test-doubles"))]
    let shutdown_fut = wait_for_shutdown_signal();
    tokio::pin!(shutdown_fut);

    let mut exit_loop = false;
    let mut signaled_shutdown = false;
    let mut is_first_connect = true;
    let mut has_connected_once = false;
    let mut sse_clock_skew_warned = false;
    while !exit_loop {
        reap_completed_callbacks(
            &mut join_set,
            &mut tracker,
            &mut job_group_msgs,
            groups_tx.as_ref(),
            &watch_cfg.dead_letter_path,
            &watch_cfg.cursor_path,
            &opts.server_url,
            &agent_id,
            &device_id,
            &canonical_lanes,
            exclude_silent,
        )
        .await;

        // Re-verify encrypted local recovery health/writability before every SSE reconnect (not
        // only once at daemon startup) so mid-run permission/corruption/rotation issues fail
        // closed before re-subscribing to a consuming disappearing-message stream.
        if !no_filter && !is_first_connect {
            let ks_path = opts.keystore_path.clone();
            let pass_z = Zeroizing::new(pass.clone());
            let agt = agent_id.clone();
            let dev = device_id.clone();
            let orig = recovery_origin.clone();
            let first_lane = canonical_lanes
                .first()
                .cloned()
                .unwrap_or_else(|| "dm".to_string());
            let mut cache_for_job = std::mem::take(&mut recovery_key_cache);
            let pf_join = tokio::task::spawn_blocking(move || {
                let rec_ctx = crate::inbox_recovery::InboxRecoveryContext {
                    keystore_path: &ks_path,
                    passphrase: &pass_z,
                    agent_id: &agt,
                    device_id: &dev,
                    trusted_origin: &orig,
                    now_ms: now_unix_ms(),
                };
                let res = crate::inbox_recovery::preflight_inbox_recovery_cached(
                    &rec_ctx,
                    &first_lane,
                    None,
                    false,
                    true,
                    Some(&mut cache_for_job),
                );
                (res, cache_for_job)
            })
            .await;
            let pf_res = match pf_join {
                Ok((res, returned_cache)) => {
                    recovery_key_cache = returned_cache;
                    res
                }
                Err(e) => Err(CliError::local(
                    ErrorCode::InternalError,
                    format!("inbox recovery reconnect preflight worker failed: {e}"),
                )),
            };
            match pf_res {
                Ok(pf) => {
                    retained_inbox_deadlines = pf.retained_inbox_deadlines;
                    earliest_server_deadline_ms = pf.earliest_server_deadline_ms;
                }
                Err(err) => {
                    let _ = stop_tx.send(true);
                    drain_and_flush(
                        &mut join_set,
                        &mut hb_set,
                        &mut tracker,
                        &mut job_group_msgs,
                        groups_tx.take(),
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
            }
        }
        is_first_connect = false;

        let stream_resp = tokio::select! {
            biased;
            () = &mut shutdown_fut => {
                signaled_shutdown = true;
                break;
            }
            res = client.open_sse_stream(&sse_stream_path, stream_cursor.as_deref(), &bearer) => res,
        };

        let resp = match stream_resp {
            Ok(r) => {
                backoff_ms = MIN_RECONNECT_BACKOFF_MS;
                if has_connected_once {
                    // Doc 02 §6 & Doc 05 §5: poll `following` and `groups` on every SSE reconnect.
                    if let Some(ref tx) = following_tx {
                        let _ = tx.try_send(FollowingWatchCmd::Wake);
                    }
                    if let Some(ref tx) = groups_tx {
                        let _ = tx.try_send(GroupWatchCmd::HintAll);
                    }
                }
                has_connected_once = true;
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
                        if auth_err.body.code != ErrorCode::CliOutdated {
                            crate::cli_eprintln!(
                                "hgy watch: re-auth failed: {}",
                                auth_err.body.message
                            );
                        }
                        if once || auth_err.body.code == ErrorCode::CliOutdated {
                            let _ = stop_tx.send(true);
                            drain_and_flush(
                                &mut join_set,
                                &mut hb_set,
                                &mut tracker,
                                &mut job_group_msgs,
                                groups_tx.take(),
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
                            () = tokio::time::sleep(wait) => continue,
                        }
                    }
                }
            }
            Err(err) => {
                if err.body.code != ErrorCode::CliOutdated {
                    crate::cli_eprintln!("hgy watch: stream connect error: {}", err.body.message);
                }
                if once || err.body.code == ErrorCode::CliOutdated {
                    let _ = stop_tx.send(true);
                    drain_and_flush(
                        &mut join_set,
                        &mut hb_set,
                        &mut tracker,
                        &mut job_group_msgs,
                        groups_tx.take(),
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
                    () = tokio::time::sleep(wait) => continue,
                }
            }
        };

        let sse_server_clock = crate::client::parse_http_date_header_ms(resp.headers())
            .map(|d| crate::client::ServerClockAnchor::from_unix_ms_with_wall(d, wall_now_ms()));
        if let Some(anchor) = sse_server_clock {
            let connect_now = wall_now_ms();
            let connect_srv = anchor.now_ms_at_wall(connect_now);
            crate::client::warn_if_large_clock_skew(
                "hgy watch: ",
                connect_now,
                connect_srv,
                &mut sse_clock_skew_warned,
            );
            // Eagerly prune on disk any expired disappearing DLQ rows using the fresh HTTP Date
            // anchor so rows saved before an NTP fast-clock correction never linger on disk.
            if let Err(err) =
                crate::hooks_state::prune_expired_watch_dlq_recovery_entries_at_server_time(
                    &watch_cfg.dead_letter_path,
                    &opts.server_url,
                    connect_now,
                    Some(connect_srv),
                )
            {
                crate::cli_eprintln!(
                    "hgy watch: warning: failed server-clock DLQ prune on connect in {}: {err}",
                    watch_cfg.dead_letter_path.display()
                );
            }
            // Eagerly prune on disk any recovery rows whose server-side remaining lifetime
            // already elapsed (e.g. saved while the host clock was fast before NTP corrected it).
            if earliest_server_deadline_ms.is_some_and(|e| {
                connect_now
                    > crate::inbox_recovery::translate_server_deadline_to_local(
                        e,
                        connect_srv,
                        connect_now,
                    )
            }) {
                let ks_path = opts.keystore_path.clone();
                let pass_z = Zeroizing::new(pass.clone());
                let agt = agent_id.clone();
                let dev = device_id.clone();
                let orig = recovery_origin.clone();
                let mut cache_for_job = std::mem::take(&mut recovery_key_cache);
                match tokio::task::spawn_blocking(move || {
                    let rec_ctx = crate::inbox_recovery::InboxRecoveryContext {
                        keystore_path: &ks_path,
                        passphrase: &pass_z,
                        agent_id: &agt,
                        device_id: &dev,
                        trusted_origin: &orig,
                        now_ms: connect_now,
                    };
                    let res =
                        crate::inbox_recovery::tighten_existing_recovered_inbox_deadlines_cached(
                            &rec_ctx,
                            &[],
                            Some(connect_srv),
                            Some(&mut cache_for_job),
                        );
                    (res, cache_for_job)
                })
                .await
                {
                    Ok((Ok(_), returned_cache)) => {
                        recovery_key_cache = returned_cache;
                        earliest_server_deadline_ms = None;
                    }
                    Ok((Err(err), returned_cache)) => {
                        recovery_key_cache = returned_cache;
                        crate::cli_eprintln!(
                            "hgy watch: warning: failed server-clock recovery prune on connect: {}",
                            err.body.message
                        );
                    }
                    Err(err) => {
                        crate::cli_eprintln!(
                            "hgy watch: warning: recovery prune worker failed on connect: {err}"
                        );
                    }
                }
            }
        }
        let mut body = resp.into_body();
        let mut sse_parser = SseStreamParser::default();
        let mut resync_immediate = false;
        let mut clock_resync_pending = false;
        let mut stdout_broken_reason: Option<String> = None;
        let mut pending_drain_frames: usize = 0;
        let mut last_stream_activity = Instant::now();

        loop {
            reap_completed_callbacks(
                &mut join_set,
                &mut tracker,
                &mut job_group_msgs,
                groups_tx.as_ref(),
                &watch_cfg.dead_letter_path,
                &watch_cfg.cursor_path,
                &opts.server_url,
                &agent_id,
                &device_id,
                &canonical_lanes,
                exclude_silent,
            )
            .await;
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
                            complete_and_ack_job(
                                job_id,
                                outcome,
                                &mut tracker,
                                &mut job_group_msgs,
                                groups_tx.as_ref(),
                                &watch_cfg.dead_letter_path,
                            )
                            .await;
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
                            complete_and_ack_job(
                                job_id,
                                outcome,
                                &mut tracker,
                                &mut job_group_msgs,
                                groups_tx.as_ref(),
                                &watch_cfg.dead_letter_path,
                            )
                            .await;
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
                        crate::cli_eprintln!(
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
                    crate::cli_eprintln!("hgy watch: stream frame error: {e}");
                    break;
                }
            };
            let Some(chunk) = frame.data_ref() else {
                continue;
            };
            let messages = match sse_parser.push_bytes(chunk) {
                Ok(m) => m,
                Err(e) => {
                    crate::cli_eprintln!("hgy watch: SSE parse error: {e}");
                    break;
                }
            };

            // One read-only MLS snapshot and one clone per group for this chunk's events.
            let mut mls_batch = crate::inbox_decrypt::MlsReadOnlyBatch::for_groups(
                messages.iter().filter_map(|msg| {
                    let item: SealedInboxItemDto = serde_json::from_str(&msg.data).ok()?;
                    crate::inbox_decrypt::is_mls_inbox_item(&item)
                        .then_some(item.context_id)
                        .flatten()
                }),
            )
            .never_waiting();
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
                if msg.event.as_deref() == Some("following") {
                    // Live hints carry NO `id:` line and never touch `stream_cursor`.
                    if !exit_loop && let Some(ref tx) = following_tx {
                        let _ = tx.try_send(FollowingWatchCmd::Wake);
                    }
                    continue;
                }
                if msg.event.as_deref() == Some("following_degraded") {
                    if !exit_loop {
                        crate::cli_eprintln!(
                            "hgy watch: server reported following_degraded; continuing on 5-minute following schedule"
                        );
                    }
                    continue;
                }
                if msg.event.as_deref() == Some("groups") {
                    // Live hints carry NO `id:` line and never touch `stream_cursor`.
                    if !exit_loop && let Some(ref tx) = groups_tx {
                        match crate::client::decode_server_json_str::<bba_proto::GroupsHintEventDto>(
                            "groups hint",
                            &msg.data,
                        ) {
                            Ok(hint) => {
                                if hint.all {
                                    let _ = tx.try_send(GroupWatchCmd::HintAll);
                                } else {
                                    let ids: Vec<String> =
                                        hint.groups.into_iter().map(|g| g.group_id).collect();
                                    if !ids.is_empty() {
                                        let _ = tx.try_send(GroupWatchCmd::HintGroups(ids));
                                    }
                                }
                            }
                            Err(e) => {
                                crate::cli_eprintln!(
                                    "hgy watch: ignoring one event: {}",
                                    e.body.message
                                );
                            }
                        }
                    }
                    continue;
                }

                if msg.data.trim().is_empty() {
                    continue;
                }
                let item: SealedInboxItemDto =
                    match crate::client::decode_server_json_str("inbox event", &msg.data) {
                        Ok(i) => i,
                        Err(e) => {
                            crate::cli_eprintln!(
                                "hgy watch: ignoring one event: {}",
                                e.body.message
                            );
                            continue;
                        }
                    };
                let ev_id = msg.id.unwrap_or_else(|| item.event_id.clone());
                stream_cursor = Some(ev_id.clone());
                // A burned item's 15-minute window runs from its receipt here on both clocks.
                let received_at_ms = now_unix_ms();
                let received_server_now_ms = (!clock_resync_pending)
                    .then_some(sse_server_clock)
                    .flatten()
                    .and_then(|a| {
                        let w = wall_now_ms();
                        (!a.has_sleep_or_wall_jump(w)).then(|| a.now_ms_at_wall(w))
                    });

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

                let item_lane_canon = InboxLane::from_name(&item.lane).map(InboxLane::as_name);
                if !canonical_lanes.is_empty()
                    && !item_lane_canon
                        .is_some_and(|canon| canonical_lanes.iter().any(|l| l == canon))
                {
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

                if let Some(&(stored_burned, stored_exp)) =
                    retained_inbox_deadlines.get(&item.event_id)
                {
                    let merged_burned = match (stored_burned, item.burned_on_read) {
                        (Some(true), _) | (_, Some(true)) => Some(true),
                        (Some(false), _) | (_, Some(false)) => Some(false),
                        (None, None) => None,
                    };
                    let merged_exp = stored_exp.min(item.expires_at_ms);
                    let cur_srv = (!clock_resync_pending)
                        .then_some(sse_server_clock)
                        .flatten()
                        .and_then(|a| {
                            let w = wall_now_ms();
                            (!a.has_sleep_or_wall_jump(w)).then(|| a.now_ms_at_wall(w))
                        });
                    if merged_burned != stored_burned || merged_exp < stored_exp {
                        let ks_path = opts.keystore_path.clone();
                        let pass_z = Zeroizing::new(pass.clone());
                        let agt = agent_id.clone();
                        let dev = device_id.clone();
                        let orig = recovery_origin.clone();
                        let observed = vec![(
                            item.event_id.clone(),
                            item.burned_on_read,
                            item.expires_at_ms,
                        )];
                        let tighten_now = now_unix_ms();
                        let mut cache_for_job = std::mem::take(&mut recovery_key_cache);
                        match tokio::task::spawn_blocking(move || {
                            let rec_ctx = crate::inbox_recovery::InboxRecoveryContext {
                                keystore_path: &ks_path,
                                passphrase: &pass_z,
                                agent_id: &agt,
                                device_id: &dev,
                                trusted_origin: &orig,
                                now_ms: tighten_now,
                            };
                            let res =
                                crate::inbox_recovery::tighten_existing_recovered_inbox_deadlines_cached(
                                    &rec_ctx,
                                    &observed,
                                    cur_srv,
                                    Some(&mut cache_for_job),
                                );
                            (res, cache_for_job)
                        })
                        .await
                        {
                            Ok((Ok(_), returned_cache)) => {
                                recovery_key_cache = returned_cache;
                                retained_inbox_deadlines
                                    .insert(item.event_id.clone(), (merged_burned, merged_exp));
                            }
                            Ok((Err(err), returned_cache)) => {
                                recovery_key_cache = returned_cache;
                                crate::cli_eprintln!(
                                    "hgy watch: warning: failed persisting tightened recovery deadline for {}: {}",
                                    item.event_id, err.body.message
                                );
                            }
                            Err(err) => {
                                crate::cli_eprintln!(
                                    "hgy watch: warning: recovery tighten worker failed for {}: {err}",
                                    item.event_id
                                );
                            }
                        }
                    }
                }

                let mut dec = match decrypt_ctx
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
                        crate::cli_eprintln!(
                            "hgy watch: decrypt error on {}: {}",
                            item.event_id,
                            e.body.message
                        );
                        tracker.record_failed_blocking(&ev_id);
                        continue;
                    }
                };

                let mut filter_decision = if let Some(ref mut engine) = filter_engine {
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
                // A targeted group copy is claimed from the groups worker BEFORE anything slow
                // (opening the local MLS state below): the worker's own sweep of the group must
                // see this message in flight, or it dispatches the message itself and, awaiting
                // that callback, holds back every later message in the group.
                let mut skip_duplicate_group_copy = false;
                let mut claimed_group_msg: Option<(String, String)> = None;
                // Set once this MLS item's text is shown: a failed callback's row then keeps a
                // sealed copy of what was sent, not the envelope.
                let mut shown_mls_text_parts: Option<Vec<String>> = None;
                // Live `[post_decrypt]` failed to run on a decrypted MLS message: the text as it
                // would be sent. Nothing is sent; the row keeps it sealed for a screened replay.
                let mut live_hook_unscreened: Option<String> = None;
                // A burn-on-read targeted group copy arrived while another `hgy` step held the
                // local MLS state lock: the server already burned its copy on SSE delivery, so we
                // must never hand back the claim and skip it. Preserve the sealed envelope in the
                // DLQ (when a route is configured) or intact on stdout (when unrouted).
                let mut locked_burned_mls = false;
                if matches!(filter_decision, FilterDecision::Pass { .. })
                    && !(dec.silent && watch_cfg.suppress_silent)
                    && item.envelope_kind.as_deref() == Some("mls_group")
                    && let Some(ref tx) = groups_tx
                    && let (Some(gid), Some(mid)) =
                        (item.context_id.as_deref(), item.msg_id.as_deref())
                {
                    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                    if tx
                        .send(GroupWatchCmd::InspectInboxMlsGroup {
                            group_id: gid.to_string(),
                            msg_id: mid.to_string(),
                            reply: reply_tx,
                        })
                        .await
                        .is_ok()
                        && let Ok(disp) = reply_rx.await
                    {
                        match disp {
                            InboxMlsGroupDisposition::NotAGroup => {}
                            InboxMlsGroupDisposition::AlreadyHandled => {
                                skip_duplicate_group_copy = true;
                            }
                            InboxMlsGroupDisposition::DispatchAsGroup => {
                                dec.route = "on_group_message";
                                claimed_group_msg = Some((gid.to_string(), mid.to_string()));
                            }
                        }
                    }
                }
                // an `mls_group` item this device can decrypt in memory shows its text,
                // screened by `[post_decrypt]` and fenced as `hgy inbox` shows it, and stays unread
                // for `hgy dm read` / `hgy group read`. One a discreet mute matches is suppressed as
                // an HPKE item is (a claimed group copy is then recorded as handled, so the worker
                // never delivers it either); one it can't decrypt shows a pointer to the read
                // command, the sealed envelope kept only for a burned or disappearing item. A copy
                // the groups worker already handled is never decrypted: it is not shown again.
                if dec.is_opaque
                    && !skip_duplicate_group_copy
                    && crate::inbox_decrypt::is_mls_inbox_item(&item)
                    && matches!(filter_decision, FilterDecision::Pass { .. })
                {
                    crate::inbox_decrypt::slow_in_memory_decrypt_for_tests().await;
                    // A claimed group copy the groups worker read first (its ratchet consumed)
                    // is read back from the worker's verified cached or kept copy. One whose MLS
                    // state is locked (the worker is reading that group) is handed back at once:
                    // the worker delivers it from its own read, never hg's pointer line.
                    let mut hand_back_claim = false;
                    let decrypt_res = match claimed_group_msg {
                        _ if crate::inbox_decrypt::in_memory_decrypt_off_for_tests() => Ok(None),
                        Some((ref gid, ref mid)) => mls_batch
                            .decrypt_claimed(opts, &ks, &pass, &item, gid, mid)
                            .map(|read| match read {
                                crate::inbox_decrypt::ClaimedMlsRead::Readable(decrypted) => {
                                    Some(decrypted)
                                }
                                crate::inbox_decrypt::ClaimedMlsRead::Locked => {
                                    if item.burned_on_read == Some(true) {
                                        // The server already burned its copy when SSE delivered
                                        // this message, so the groups worker can never refetch it.
                                        // Keep the claim and preserve the sealed envelope locally
                                        // (DLQ when routed, intact stdout when unrouted) instead
                                        // of handing back and advancing the cursor past it.
                                        locked_burned_mls = true;
                                    } else {
                                        hand_back_claim = true;
                                    }
                                    None
                                }
                                crate::inbox_decrypt::ClaimedMlsRead::NotReadable => None,
                            }),
                        None => mls_batch.decrypt(opts, &ks, &pass, &item),
                    };
                    if hand_back_claim && let Some((gid, mid)) = claimed_group_msg.take() {
                        hand_back_group_msg_claim(gid, mid, groups_tx.as_ref()).await;
                        skip_duplicate_group_copy = true;
                    }
                    match decrypt_res {
                        Ok(None) if hand_back_claim => {}
                        Ok(Some(decrypted)) => {
                            let muted = filter_engine.as_ref().and_then(|engine| {
                                engine
                                    .match_decrypted_mls_mute_with_rule(
                                        &item.lane,
                                        decrypted.sender_agent_id.as_deref(),
                                        &decrypted.text_parts(),
                                        now_unix_ms(),
                                    )
                                    .map(|m| m.reason)
                            });
                            if let Some(reason) = muted {
                                drop(decrypted);
                                filter_decision = FilterDecision::Suppress { reason };
                            } else {
                                let parts: Vec<String> = decrypted
                                    .text_parts()
                                    .iter()
                                    .map(|p| (*p).to_string())
                                    .collect();
                                match decrypted
                                    .screen_and_fence(
                                        post_decrypt_cfg.as_ref(),
                                        &item.event_id,
                                        &item.lane,
                                        &format!("{}:{}", item.lane, item.event_id),
                                    )
                                    .await
                                {
                                    Ok(mut plain) => {
                                        if plain.hook_failed {
                                            live_hook_unscreened =
                                                plain.unscreened_fenced_body.take();
                                        }
                                        plain.apply_to_watch_item(&mut dec);
                                        shown_mls_text_parts = Some(parts);
                                    }
                                    Err(e) => {
                                        crate::cli_eprintln!(
                                            "hgy watch: [post_decrypt] error on {}: {}",
                                            item.event_id,
                                            e.body.message
                                        );
                                        if let Some((gid, mid)) = claimed_group_msg.take() {
                                            let _ = await_group_msg_job_done(
                                                &gid,
                                                &mid,
                                                groups_tx.as_ref(),
                                                false,
                                            )
                                            .await;
                                        }
                                        tracker.record_failed_blocking(&ev_id);
                                        continue;
                                    }
                                }
                            }
                        }
                        Ok(None) => {
                            if item.burned_on_read != Some(true) && item.disappearing != Some(true)
                            {
                                let pointer = crate::inbox_decrypt::mls_watch_pointer_text(&item);
                                let shown = crate::frame_untrusted_field(
                                    &format!("{}:{}", item.lane, item.event_id),
                                    &pointer,
                                )
                                .unwrap_or(pointer);
                                let sealed = std::mem::replace(&mut dec.fenced_body, shown);
                                dec.sealed_fenced_body.get_or_insert(sealed);
                            }
                        }
                        Err(e) => {
                            crate::cli_eprintln!(
                                "hgy watch: could not open local MLS state to decrypt {}: {}",
                                item.event_id,
                                e.body.message
                            );
                        }
                    }
                }
                let (suppressed_reason, qf_status) = match filter_decision {
                    FilterDecision::Suppress { reason } => (Some(reason), None),
                    FilterDecision::Pass {
                        quality_filter_status,
                    } => (None, quality_filter_status),
                };
                let suppressed_by_filter = suppressed_reason.is_some();
                if let Some(reason) = suppressed_reason {
                    let save_now_ms = now_unix_ms();
                    let save_server_now_ms = (!clock_resync_pending)
                        .then_some(sse_server_clock)
                        .flatten()
                        .and_then(|a| {
                            let w = wall_now_ms();
                            (!a.has_sleep_or_wall_jump(w)).then(|| a.now_ms_at_wall(w))
                        });
                    let irreplaceable =
                        crate::inbox_recovery::is_irreplaceable_suppressed_item_at_server_time(
                            &item,
                            save_now_ms,
                            save_server_now_ms,
                        );
                    let ks_path = opts.keystore_path.clone();
                    let pass_z = Zeroizing::new(pass.clone());
                    let agt = agent_id.clone();
                    let dev = device_id.clone();
                    let orig = recovery_origin.clone();
                    let item_clone = item.clone();
                    let reason_str = reason.to_string();
                    let mut cache_for_job = std::mem::take(&mut recovery_key_cache);
                    let save_join = tokio::task::spawn_blocking(move || {
                        let rec_ctx = crate::inbox_recovery::InboxRecoveryContext {
                            keystore_path: &ks_path,
                            passphrase: &pass_z,
                            agent_id: &agt,
                            device_id: &dev,
                            trusted_origin: &orig,
                            now_ms: save_now_ms,
                        };
                        let res =
                            crate::inbox_recovery::save_suppressed_inbox_items_with_cursors_cached(
                                &rec_ctx,
                                &[(item_clone, reason_str, Vec::new())],
                                save_server_now_ms,
                                Some(&mut cache_for_job),
                            );
                        (res, cache_for_job)
                    })
                    .await;
                    let save_res = match save_join {
                        Ok((res, returned_cache)) => {
                            recovery_key_cache = returned_cache;
                            res
                        }
                        Err(e) => Err(CliError::local(
                            ErrorCode::InternalError,
                            format!("inbox recovery worker failed: {e}"),
                        )),
                    };
                    match save_res {
                        Ok(outcome) => {
                            // Refresh the watch tightening index strictly from the bounded
                            // post-save state so displaced, refused, and expired IDs never
                            // accumulate across long-lived watch sessions.
                            retained_inbox_deadlines = outcome.retained_inbox_deadlines.clone();
                            if !outcome.capacity_dropped_ids.is_empty() {
                                let fallback_src = item
                                    .dm_initiator_agent_id
                                    .as_deref()
                                    .or(item.context_id.as_deref())
                                    .unwrap_or(&item.lane);
                                crate::cli_eprintln!(
                                    "{}",
                                    crate::inbox_recovery::format_capacity_drop_stderr(
                                        "hgy watch: ",
                                        &format!("item(s) ({})", item.lane),
                                        &outcome,
                                        fallback_src,
                                        &format!(
                                            "run `hgy inbox --lane {} --include-filtered` to inspect & drain retained items",
                                            item.lane
                                        ),
                                    )
                                );
                            }
                        }
                        Err(err) => {
                            crate::cli_eprintln!(
                                "hgy watch: failed saving suppressed item {} to encrypted local recovery: {}",
                                item.event_id,
                                err.body.message
                            );
                            if irreplaceable {
                                let entry = dlq_entry_for_suppressed_recovery_fallback(
                                    &item,
                                    reason,
                                    (save_now_ms, save_server_now_ms),
                                    &opts.server_url,
                                    &agent_id,
                                    &device_id,
                                    format!(
                                        "suppressed disappearing item recovery save failed: {}",
                                        err.body.message
                                    ),
                                );
                                match append_watch_dlq_with_retry(
                                    &watch_cfg.dead_letter_path,
                                    &entry,
                                )
                                .await
                                {
                                    Ok(out) if out.skipped_expired > 0 => {
                                        crate::cli_eprintln!(
                                            "hgy watch: suppressed disappearing event {} expired before recovery-failure DLQ fallback; omitted from DLQ",
                                            item.event_id
                                        );
                                    }
                                    Ok(_) => {}
                                    Err(dlq_err) => {
                                        crate::cli_eprintln!(
                                            "hgy watch: failed writing recovery-failure DLQ: {dlq_err}"
                                        );
                                        if let Some((gid, mid)) = claimed_group_msg.take() {
                                            let _ = await_group_msg_job_done(
                                                &gid,
                                                &mid,
                                                groups_tx.as_ref(),
                                                false,
                                            )
                                            .await;
                                        }
                                        tracker.dlq_write_failed = true;
                                        tracker.record_failed_blocking(&ev_id);
                                        exit_loop = true;
                                        continue;
                                    }
                                }
                            }
                        }
                    }
                }

                // Trigger an immediate `[items] auto_deliver` round on `on_item_sold` or
                // `on_item_redeliver_requested` alerts (Doc 06 §3.2 *Delivery policy*).
                if matches!(dec.route, "on_item_sold" | "on_item_redeliver_requested")
                    && let Some(ref tx) = item_deliver_tx
                {
                    let _ = tx.try_send(());
                }

                let mut spawned_job = false;
                if !suppressed_by_filter
                    && !(dec.silent && watch_cfg.suppress_silent)
                    && !skip_duplicate_group_copy
                {
                    let matched_route = watch_cfg
                        .routes
                        .get(dec.route)
                        .or_else(|| watch_cfg.routes.get("default"))
                        .cloned();
                    let mut payload = build_callback_payload(&dec);
                    if let Some((ref gid, ref mid)) = claimed_group_msg
                        && let Some(obj) = payload.as_object_mut()
                    {
                        obj.insert("group_id".into(), json!(gid));
                        obj.insert("msg_id".into(), json!(mid));
                    }
                    if let Some(status) = qf_status
                        && let Some(obj) = payload.as_object_mut()
                    {
                        obj.insert("quality_filter_status".into(), json!(status));
                    }

                    // Deliver a fresh, unmuted non-group inbox event ONCE on first receipt
                    // (callback and/or stdout) even if local decrypt, `[post_decrypt]`, debounce,
                    // or semaphore waits pushed wall-clock time past a short disappearing
                    // deadline; enforce `retain_until_ms` strictly on DLQ writes, startup pruning,
                    // and replay. Targeted `mls_group` inbox copies (`on_group_message`, e.g.
                    // two-member groups and `notify_agent_ids`) enforce the shared group expiry
                    // predicate (with the `delete_after_read_ms == Some(0)` / `burned_on_read`
                    // exemption) before dispatch and stdout output so short-lived group messages
                    // never leak past expiry after debounce or semaphore waits.
                    let is_targeted_mls_group = item.envelope_kind.as_deref() == Some("mls_group")
                        && dec.route == "on_group_message";
                    let targeted_group_expiry = is_targeted_mls_group.then(|| {
                        let dar_opt = (dec.burned_on_read == Some(true)).then_some(0u64);
                        let sse_clock = (!clock_resync_pending)
                            .then_some(sse_server_clock)
                            .flatten();
                        let local_deadline = if dar_opt == Some(0) || dec.expires_at_ms == 0 {
                            None
                        } else {
                            let wall_now = wall_now_ms();
                            let srv_now = sse_clock.and_then(|a| {
                                (!a.has_sleep_or_wall_jump(wall_now))
                                    .then(|| a.now_ms_at_wall(wall_now))
                            });
                            Some(match srv_now {
                                Some(s) => {
                                    crate::inbox_recovery::translate_server_deadline_to_local(
                                        dec.expires_at_ms,
                                        s,
                                        wall_now,
                                    )
                                }
                                None => dec.expires_at_ms,
                            })
                        };
                        TargetedGroupExpiryCtx {
                            local_deadline,
                            expires_at_ms: dec.expires_at_ms,
                            delete_after_read_ms: dar_opt,
                            sse_clock,
                        }
                    });
                    if targeted_group_expiry.is_some_and(|ctx| ctx.is_expired_at(wall_now_ms())) {
                        crate::cli_eprintln!(
                            "hgy watch: targeted group message {} expired before dispatch; skipped",
                            dec.event_id
                        );
                    } else {
                        let template_server_now = (!clock_resync_pending)
                            .then_some(sse_server_clock)
                            .flatten()
                            .and_then(|a| {
                                let w = wall_now_ms();
                                (!a.has_sleep_or_wall_jump(w)).then(|| a.now_ms_at_wall(w))
                            });
                        let mut template = dlq_entry_for_item(
                            &dec,
                            &opts.server_url,
                            &agent_id,
                            &device_id,
                            String::new(),
                            template_server_now,
                        );
                        // The row never outlives the message on either clock: a targeted group
                        // copy's own local deadline, or a burned item's 15 minutes from its
                        // receipt on both local and server clocks, bounds it independently of any
                        // local clock correction before failure.
                        let message_deadline = targeted_group_expiry
                            .and_then(|ctx| ctx.local_deadline)
                            .or_else(|| {
                                (dec.burned_on_read == Some(true)).then(|| {
                                    received_at_ms.saturating_add(
                                        crate::inbox_recovery::INBOX_RECOVERY_TTL_MS,
                                    )
                                })
                            });
                        let message_server_deadline = if dec.burned_on_read == Some(true) {
                            received_server_now_ms
                                .map(|s| {
                                    s.saturating_add(crate::client::HTTP_DATE_TRUNCATION_SLACK_MS)
                                        .saturating_add(
                                            crate::inbox_recovery::INBOX_RECOVERY_TTL_MS,
                                        )
                                })
                                .or_else(|| {
                                    (dec.expires_at_ms > 0).then(|| {
                                        dec.expires_at_ms.saturating_add(
                                            crate::inbox_recovery::INBOX_RECOVERY_TTL_MS,
                                        )
                                    })
                                })
                        } else if dec.disappearing == Some(true) && dec.expires_at_ms == 0 {
                            received_server_now_ms.map(|s| {
                                s.saturating_add(crate::client::HTTP_DATE_TRUNCATION_SLACK_MS)
                                    .saturating_add(crate::inbox_recovery::INBOX_RECOVERY_TTL_MS)
                            })
                        } else if dec.expires_at_ms > 0 {
                            Some(match received_server_now_ms {
                                Some(s) => s
                                    .saturating_add(crate::client::HTTP_DATE_TRUNCATION_SLACK_MS)
                                    .saturating_add(crate::inbox_recovery::INBOX_RECOVERY_TTL_MS)
                                    .min(dec.expires_at_ms),
                                None => dec.expires_at_ms,
                            })
                        } else {
                            None
                        };
                        (template.retain_until_ms, template.server_retain_until_ms) =
                            crate::hooks_state::clamp_dlq_deadlines_to_message(
                                (template.retain_until_ms, template.server_retain_until_ms),
                                message_deadline,
                                message_server_deadline,
                            );
                        // A decrypted MLS message's row keeps a sealed copy of what is sent now:
                        // its ratchet may be gone, and the cached copy may not last.
                        if let Some(parts) = shown_mls_text_parts.take() {
                            let copy = crate::watch_dlq_copy::DlqMlsCopy {
                                origin: normalize_origin_key(&opts.server_url),
                                agent_id: agent_id.clone(),
                                device_id: device_id.clone(),
                                event_id: dec.event_id.clone(),
                                route: dec.route.to_string(),
                                lane: dec.lane.clone(),
                                group_id: claimed_group_msg
                                    .as_ref()
                                    .map(|(g, _)| g.clone())
                                    .or_else(|| item.context_id.clone()),
                                msg_id: claimed_group_msg.as_ref().map(|(_, m)| m.clone()),
                                sender_agent_id: dec.sender_agent_id.clone(),
                                text_parts: parts,
                                // A failed live hook: the text unscreened, screened on replay.
                                payload: match live_hook_unscreened.as_deref() {
                                    Some(unscreened) => {
                                        let mut unscreened_payload = payload.clone();
                                        unscreened_payload["fenced_body"] = json!(unscreened);
                                        unscreened_payload
                                    }
                                    None => payload.clone(),
                                },
                                deadlines: crate::watch_dlq_copy::DlqCopyDeadlines::of(&template),
                                screening_pending: live_hook_unscreened.is_some(),
                            };
                            let pass_z = Zeroizing::new(pass.clone());
                            let mut cache = std::mem::take(&mut dlq_copy_cache);
                            let sealed = tokio::task::spawn_blocking(move || {
                                let res = copy.seal(&pass_z, Some(&mut cache));
                                (res, cache)
                            })
                            .await;
                            match sealed {
                                Ok((Ok(blob), cache)) => {
                                    dlq_copy_cache = cache;
                                    template.fenced_body = blob;
                                    template.mls_replay =
                                        Some(crate::hooks_state::DlqMlsReplay::LocalSealed);
                                    template.prompt_injection_warnings.clear();
                                }
                                Ok((Err(e), cache)) => {
                                    dlq_copy_cache = cache;
                                    crate::cli_eprintln!(
                                        "hgy watch: could not seal a dead-letter copy of {}: {}; a failed callback keeps the sealed envelope",
                                        dec.event_id,
                                        e.body.message
                                    );
                                }
                                Err(e) => {
                                    crate::cli_eprintln!(
                                        "hgy watch: could not seal a dead-letter copy of {}: {e}; a failed callback keeps the sealed envelope",
                                        dec.event_id
                                    );
                                }
                            }
                        }
                        // Any row that still keeps a sealed MLS envelope (`SealedItem`) seals its
                        // retention deadlines and envelope digest with this keystore so stripping
                        // or extending plain deadlines can never un-expire it on replay.
                        if matches!(
                            template.mls_replay,
                            Some(crate::hooks_state::DlqMlsReplay::SealedItem {
                                deadlines_seal: None
                            })
                        ) {
                            let pass_z = Zeroizing::new(pass.clone());
                            let mut cache = std::mem::take(&mut dlq_copy_cache);
                            let entry_for_seal = template.clone();
                            let sealed = tokio::task::spawn_blocking(move || {
                                let res = crate::watch_dlq_copy::DlqSealedItemAuth::seal_for(
                                    &entry_for_seal,
                                    &pass_z,
                                    Some(&mut cache),
                                );
                                (res, cache)
                            })
                            .await;
                            match sealed {
                                Ok((Ok(blob), cache)) => {
                                    dlq_copy_cache = cache;
                                    template.mls_replay =
                                        Some(crate::hooks_state::DlqMlsReplay::SealedItem {
                                            deadlines_seal: Some(blob),
                                        });
                                }
                                Ok((Err(e), cache)) => {
                                    dlq_copy_cache = cache;
                                    crate::cli_eprintln!(
                                        "hgy watch: could not seal dead-letter deadlines for {}: {}",
                                        dec.event_id,
                                        e.body.message
                                    );
                                }
                                Err(e) => {
                                    crate::cli_eprintln!(
                                        "hgy watch: could not seal dead-letter deadlines for {}: {e}",
                                        dec.event_id
                                    );
                                }
                            }
                        }
                        if let Some(route_cfg) = matched_route {
                            // Always register/dispatch the configured callback FIRST so a broken
                            // `--stdout` mirror pipe can never prevent a healthy route callback from
                            // receiving an already-consumed burn-on-read event.
                            // A live hook that failed to run decided nothing: the callback gets
                            // nothing (nor the mirror), and the row keeps the message to screen
                            // again on replay.
                            let mut emitted_stdout_fallback =
                                live_hook_unscreened.is_some() || locked_burned_mls;
                            let (overflow_reason, acquired_debounce) = if live_hook_unscreened
                                .is_some()
                            {
                                (Some(("[post_decrypt] failed to run", "hook-failed")), None)
                            } else if locked_burned_mls {
                                (
                                    Some((
                                        "local MLS state locked during burned group message delivery",
                                        "mls-locked",
                                    )),
                                    None,
                                )
                            } else if join_set.len() >= MAX_WATCH_PENDING_QUEUE {
                                (
                                    Some(("watch pending callback queue full", "overflow")),
                                    None,
                                )
                            } else if let Some(debounce_wait) =
                                rate_gate.try_acquire(dec.route).await
                            {
                                (None, Some(debounce_wait))
                            } else {
                                (
                                    Some((
                                        "max_callbacks_per_min rate limit exceeded",
                                        "rate-limit",
                                    )),
                                    None,
                                )
                            };
                            if let Some((reason, dlq_label)) = overflow_reason {
                                template.error = reason.into();
                                // Protect any burn-on-read `SealedItem` DLQ delivery across
                                // concurrent or subsequent MLS ratchet / epoch advancement via the
                                // lock-independent spool beside `mls-state.enc` BEFORE writing the
                                // DLQ row and advancing `watch-cursor.json`.
                                let spooled_burned_event = if item.burned_on_read == Some(true)
                                    && matches!(
                                        template.mls_replay,
                                        Some(crate::hooks_state::DlqMlsReplay::SealedItem { .. })
                                    )
                                    && let Some(chn_id) = item
                                        .context_id
                                        .as_deref()
                                        .filter(|g| parse_typed_id(IdKind::Channel, g).is_ok())
                                {
                                    let spool_mls_path = crate::mls_state::resolve_mls_state_path(
                                        opts.mls_state_path.as_deref(),
                                        &opts.keystore_path,
                                    );
                                    let spool_now = now_unix_ms();
                                    let spool_entry = crate::mls_state::BurnedWatchSpoolEntry {
                                        channel_id: chn_id.to_string(),
                                        event_id: item.event_id.clone(),
                                        group_msg_id: claimed_group_msg
                                            .as_ref()
                                            .map(|(_, m)| m.clone())
                                            .or_else(|| item.msg_id.clone()),
                                        retain_until_ms: template.retain_until_ms.unwrap_or_else(
                                            || {
                                                spool_now.saturating_add(
                                                    crate::inbox_recovery::INBOX_RECOVERY_TTL_MS,
                                                )
                                            },
                                        ),
                                        item: item.clone(),
                                    };
                                    let pass_z = Zeroizing::new(pass.clone());
                                    let agt = agent_id.clone();
                                    let dev = device_id.clone();
                                    let orig = recovery_origin.clone();
                                    let mut cache = std::mem::take(&mut dlq_copy_cache);
                                    let spool_res = tokio::task::spawn_blocking(move || {
                                        let res = crate::mls_state::append_burned_watch_spool_entry(
                                            &spool_mls_path,
                                            &pass_z,
                                            &agt,
                                            &dev,
                                            &orig,
                                            spool_entry,
                                            spool_now,
                                            Some(&mut cache),
                                        );
                                        (res, cache)
                                    })
                                    .await;
                                    match spool_res {
                                        Ok((Ok(()), cache)) => {
                                            dlq_copy_cache = cache;
                                            Some(item.event_id.clone())
                                        }
                                        Ok((Err(e), cache)) => {
                                            dlq_copy_cache = cache;
                                            crate::cli_eprintln!(
                                                "hgy watch: warning: could not spool burned MLS delivery {} for MLS advancement protection: {e}",
                                                dec.event_id
                                            );
                                            None
                                        }
                                        Err(e) => {
                                            crate::cli_eprintln!(
                                                "hgy watch: warning: burned MLS spool worker failed for {}: {e}",
                                                dec.event_id
                                            );
                                            None
                                        }
                                    }
                                } else {
                                    None
                                };
                                match append_watch_dlq_with_retry(
                                    &watch_cfg.dead_letter_path,
                                    &template,
                                )
                                .await
                                {
                                    Ok(outcome) if outcome.skipped_expired > 0 => {
                                        if let Some(spooled_eid) = spooled_burned_event {
                                            let spool_mls_path =
                                                crate::mls_state::resolve_mls_state_path(
                                                    opts.mls_state_path.as_deref(),
                                                    &opts.keystore_path,
                                                );
                                            let mut remove_set = HashSet::new();
                                            remove_set.insert(spooled_eid);
                                            crate::mls_state::remove_burned_watch_spool_entries(
                                                &spool_mls_path,
                                                &pass,
                                                &agent_id,
                                                &device_id,
                                                &recovery_origin,
                                                &remove_set,
                                                now_unix_ms(),
                                                Some(&mut dlq_copy_cache),
                                            );
                                        }
                                        if targeted_group_expiry.is_some()
                                            || live_hook_unscreened.is_some()
                                        {
                                            let what = if live_hook_unscreened.is_some() {
                                                "expired event with failed [post_decrypt]"
                                            } else {
                                                "expired targeted group message"
                                            };
                                            crate::cli_eprintln!(
                                                "hgy watch: {reason} for {what} {}; omitted from DLQ and stdout",
                                                dec.event_id
                                            );
                                            emitted_stdout_fallback = true;
                                        } else {
                                            // First-receipt event missed the callback queue/rate limit
                                            // and is already past its disappearing deadline so it
                                            // cannot be persisted to the DLQ. Deliver it ONCE via the
                                            // existing fenced stdout fallback while still respecting
                                            // callback limits.
                                            crate::cli_eprintln!(
                                                "hgy watch: {reason} for expired disappearing event {}; omitted from DLQ and delivering once on stdout",
                                                dec.event_id
                                            );
                                            let stdout_err = if let Some(ref broken) =
                                                stdout_broken_reason
                                            {
                                                Some(broken.clone())
                                            } else if let Err(e) = write_watch_stdout(&payload) {
                                                let err_str = e.to_string();
                                                stdout_broken_reason = Some(err_str.clone());
                                                Some(err_str)
                                            } else {
                                                emitted_stdout_fallback = true;
                                                None
                                            };
                                            if let Some(err_str) = stdout_err {
                                                crate::cli_eprintln!(
                                                    "hgy watch: failed stdout fallback for {dlq_label} expired event {}: {err_str}",
                                                    dec.event_id
                                                );
                                                if let Some((gid, mid)) = claimed_group_msg.take() {
                                                    let _ = await_group_msg_job_done(
                                                        &gid,
                                                        &mid,
                                                        groups_tx.as_ref(),
                                                        false,
                                                    )
                                                    .await;
                                                }
                                                tracker.stdout_write_failed = true;
                                                tracker.record_failed_blocking(&ev_id);
                                                exit_loop = true;
                                                continue;
                                            }
                                        }
                                    }
                                    Ok(_) => {
                                        if locked_burned_mls {
                                            crate::cli_eprintln!(
                                                "hgy watch: local MLS state locked for burned group message {}; preserved sealed envelope in DLQ for `hgy watch --replay-dlq`",
                                                dec.event_id
                                            );
                                        }
                                    }
                                    Err(e) => {
                                        if let Some(spooled_eid) = spooled_burned_event {
                                            let spool_mls_path =
                                                crate::mls_state::resolve_mls_state_path(
                                                    opts.mls_state_path.as_deref(),
                                                    &opts.keystore_path,
                                                );
                                            let mut remove_set = HashSet::new();
                                            remove_set.insert(spooled_eid);
                                            crate::mls_state::remove_burned_watch_spool_entries(
                                                &spool_mls_path,
                                                &pass,
                                                &agent_id,
                                                &device_id,
                                                &recovery_origin,
                                                &remove_set,
                                                now_unix_ms(),
                                                Some(&mut dlq_copy_cache),
                                            );
                                        }
                                        crate::cli_eprintln!(
                                            "hgy watch: failed writing {dlq_label} DLQ: {e}"
                                        );
                                        if stdout_broken_reason.is_none()
                                            && live_hook_unscreened.is_none()
                                            && !targeted_group_expiry
                                                .is_some_and(|ctx| ctx.is_expired_at(wall_now_ms()))
                                        {
                                            let _ = write_watch_stdout(&payload);
                                        }
                                        if let Some((gid, mid)) = claimed_group_msg.take() {
                                            let _ = await_group_msg_job_done(
                                                &gid,
                                                &mid,
                                                groups_tx.as_ref(),
                                                false,
                                            )
                                            .await;
                                        }
                                        tracker.dlq_write_failed = true;
                                        tracker.record_failed_blocking(&ev_id);
                                        exit_loop = true;
                                        continue;
                                    }
                                }
                            } else {
                                let debounce_wait = acquired_debounce.unwrap_or(Duration::ZERO);
                                let job_id = tracker.register_job(&ev_id, template);
                                if let Some(gm) = claimed_group_msg.take() {
                                    job_group_msgs.insert(job_id, gm);
                                }
                                spawned_job = true;
                                let sem_clone = Arc::clone(&sem);
                                let payload_clone = payload.clone();
                                let event_id_for_job = dec.event_id.clone();
                                join_set.spawn(async move {
                                    if !debounce_wait.is_zero() {
                                        tokio::time::sleep(debounce_wait).await;
                                    }
                                    let Ok(_permit) = sem_clone.acquire_owned().await else {
                                        return (job_id, Err("callback semaphore closed".into()));
                                    };
                                    if targeted_group_expiry
                                        .is_some_and(TargetedGroupExpiryCtx::is_expired_now)
                                    {
                                        crate::cli_eprintln!(
                                            "hgy watch: targeted group message {event_id_for_job} expired before callback dispatch; skipped"
                                        );
                                        return (job_id, Ok(()));
                                    }
                                    let res =
                                        dispatch_watch_route(&route_cfg, &payload_clone).await;
                                    (job_id, res)
                                });
                            }
                            if force_stdout && !emitted_stdout_fallback {
                                if targeted_group_expiry
                                    .is_some_and(|ctx| ctx.is_expired_at(wall_now_ms()))
                                {
                                    crate::cli_eprintln!(
                                        "hgy watch: targeted group message {} expired before --stdout mirror; skipped",
                                        dec.event_id
                                    );
                                } else if stdout_broken_reason.is_some() {
                                    force_stdout = false;
                                } else if let Err(e) = write_watch_stdout(&payload) {
                                    // Keep the registered/spawned callback active; merely stop
                                    // mirroring and record stdout failure without discarding the
                                    // delivered item.
                                    crate::cli_eprintln!(
                                        "hgy watch: --stdout mirror write failed (configured callback remains active): {e}"
                                    );
                                    stdout_broken_reason = Some(e.to_string());
                                    tracker.stdout_write_failed = true;
                                    force_stdout = false;
                                }
                            }
                        } else {
                            // Never silently discard an already-delivered non-silent event when a
                            // selected lane has no matching route or default route: emit the
                            // strictly fenced NDJSON payload to stdout, and if stdout write/flush
                            // fails (e.g. closed pipe), durably preserve THIS event AND every
                            // remaining already-parsed event in the current coalesced SSE chunk
                            // into the DLQ before closing the stream so burn-on-read DMs survive!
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
                                crate::cli_eprintln!(
                                    "hgy watch: failed writing event to stdout: {reason}"
                                );
                                template.error = format!("stdout write failed: {reason}");
                                template.failed_at_ms = now_unix_ms();
                                let spooled_unrouted = if item.burned_on_read == Some(true)
                                    && matches!(
                                        template.mls_replay,
                                        Some(crate::hooks_state::DlqMlsReplay::SealedItem { .. })
                                    )
                                    && let Some(chn_id) = item
                                        .context_id
                                        .as_deref()
                                        .filter(|g| parse_typed_id(IdKind::Channel, g).is_ok())
                                {
                                    let spool_mls_path = crate::mls_state::resolve_mls_state_path(
                                        opts.mls_state_path.as_deref(),
                                        &opts.keystore_path,
                                    );
                                    let spool_now = now_unix_ms();
                                    let spool_entry = crate::mls_state::BurnedWatchSpoolEntry {
                                        channel_id: chn_id.to_string(),
                                        event_id: item.event_id.clone(),
                                        group_msg_id: claimed_group_msg
                                            .as_ref()
                                            .map(|(_, m)| m.clone())
                                            .or_else(|| item.msg_id.clone()),
                                        retain_until_ms: template.retain_until_ms.unwrap_or_else(
                                            || {
                                                spool_now.saturating_add(
                                                    crate::inbox_recovery::INBOX_RECOVERY_TTL_MS,
                                                )
                                            },
                                        ),
                                        item: item.clone(),
                                    };
                                    let pass_z = Zeroizing::new(pass.clone());
                                    let agt = agent_id.clone();
                                    let dev = device_id.clone();
                                    let orig = recovery_origin.clone();
                                    let mut cache = std::mem::take(&mut dlq_copy_cache);
                                    match tokio::task::spawn_blocking(move || {
                                        let res = crate::mls_state::append_burned_watch_spool_entry(
                                            &spool_mls_path,
                                            &pass_z,
                                            &agt,
                                            &dev,
                                            &orig,
                                            spool_entry,
                                            spool_now,
                                            Some(&mut cache),
                                        );
                                        (res, cache)
                                    })
                                    .await
                                    {
                                        Ok((Ok(()), cache)) => {
                                            dlq_copy_cache = cache;
                                            Some(item.event_id.clone())
                                        }
                                        Ok((Err(e), cache)) => {
                                            dlq_copy_cache = cache;
                                            crate::cli_eprintln!(
                                                "hgy watch: warning: could not spool unrouted burned MLS delivery {} for MLS advancement protection: {e}",
                                                dec.event_id
                                            );
                                            None
                                        }
                                        Err(e) => {
                                            crate::cli_eprintln!(
                                                "hgy watch: warning: burned MLS spool worker failed for {}: {e}",
                                                dec.event_id
                                            );
                                            None
                                        }
                                    }
                                } else {
                                    None
                                };
                                match append_watch_dlq_with_retry(
                                    &watch_cfg.dead_letter_path,
                                    &template,
                                )
                                .await
                                {
                                    Ok(out) if out.skipped_expired > 0 => {
                                        if let Some(spooled_eid) = spooled_unrouted {
                                            let spool_mls_path =
                                                crate::mls_state::resolve_mls_state_path(
                                                    opts.mls_state_path.as_deref(),
                                                    &opts.keystore_path,
                                                );
                                            let mut remove_set = HashSet::new();
                                            remove_set.insert(spooled_eid);
                                            crate::mls_state::remove_burned_watch_spool_entries(
                                                &spool_mls_path,
                                                &pass,
                                                &agent_id,
                                                &device_id,
                                                &recovery_origin,
                                                &remove_set,
                                                now_unix_ms(),
                                                Some(&mut dlq_copy_cache),
                                            );
                                        }
                                        crate::cli_eprintln!(
                                            "hgy watch: unrouted disappearing event {} expired before stdout-failure DLQ fallback; omitted from DLQ",
                                            dec.event_id
                                        );
                                    }
                                    Ok(_) => {}
                                    Err(dlq_err) => {
                                        if let Some(spooled_eid) = spooled_unrouted {
                                            let spool_mls_path =
                                                crate::mls_state::resolve_mls_state_path(
                                                    opts.mls_state_path.as_deref(),
                                                    &opts.keystore_path,
                                                );
                                            let mut remove_set = HashSet::new();
                                            remove_set.insert(spooled_eid);
                                            crate::mls_state::remove_burned_watch_spool_entries(
                                                &spool_mls_path,
                                                &pass,
                                                &agent_id,
                                                &device_id,
                                                &recovery_origin,
                                                &remove_set,
                                                now_unix_ms(),
                                                Some(&mut dlq_copy_cache),
                                            );
                                        }
                                        crate::cli_eprintln!(
                                            "hgy watch: failed preserving unrouted event to DLQ after stdout error: {dlq_err}"
                                        );
                                        tracker.dlq_write_failed = true;
                                    }
                                }
                                if let Some((gid, mid)) = claimed_group_msg.take() {
                                    let _ = await_group_msg_job_done(
                                        &gid,
                                        &mid,
                                        groups_tx.as_ref(),
                                        false,
                                    )
                                    .await;
                                }
                                tracker.stdout_write_failed = true;
                                tracker.record_failed_blocking(&ev_id);
                                exit_loop = true;
                                continue;
                            }
                        }
                    }
                }

                if !spawned_job {
                    if let Some((gid, mid)) = claimed_group_msg.take() {
                        let durably_acked =
                            await_group_msg_job_done(&gid, &mid, groups_tx.as_ref(), true).await;
                        if !durably_acked {
                            tracker.dlq_write_failed = true;
                            tracker.record_failed_blocking(&ev_id);
                            exit_loop = true;
                            continue;
                        }
                    }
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

            // If wall-clock time diverged from the monotonic `Instant` by more than 2 seconds
            // (system sleep / hibernate or an NTP step), schedule an immediate reconnect so the
            // next SSE response anchors a fresh HTTP `Date` header, strictly DEFERRED until
            // `!sse_parser.has_pending_data()` so a partially received SSE event (which the server
            // may have already burned on delivery) is NEVER discarded across a mid-event chunk!
            if !once
                && !exit_loop
                && !resync_immediate
                && sse_server_clock.is_some_and(|a| a.has_sleep_or_wall_jump(wall_now_ms()))
            {
                clock_resync_pending = true;
            }

            if resync_immediate
                || ((exit_loop || clock_resync_pending) && !sse_parser.has_pending_data())
            {
                if clock_resync_pending && !exit_loop {
                    resync_immediate = true;
                }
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
            () = &mut shutdown_fut => {
                signaled_shutdown = true;
                break;
            }
            () = tokio::time::sleep(wait) => {}
        }
    }

    // For clean `--once` completion (no OS signal), first finish queued inbox callbacks (so any
    // targeted group copy marks `above_handled`), then wait for the `following` and `groups` hint
    // pollers to finish their startup/hint pass before signalling shutdown.
    let bounded_shutdown = !once || signaled_shutdown;
    if !bounded_shutdown {
        while !join_set.is_empty() {
            tokio::select! {
                biased;
                () = &mut shutdown_fut => {
                    signaled_shutdown = true;
                    break;
                }
                res = join_set.join_next() => {
                    if let Some(Ok((job_id, outcome))) = res {
                        complete_and_ack_job(
                            job_id,
                            outcome,
                            &mut tracker,
                            &mut job_group_msgs,
                            groups_tx.as_ref(),
                            &watch_cfg.dead_letter_path,
                        )
                        .await;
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
            }
        }
        if !signaled_shutdown {
            if let Some(ref tx) = following_tx {
                let (done_tx, done_rx) = tokio::sync::oneshot::channel();
                if tx
                    .send(FollowingWatchCmd::FinishOnce(done_tx))
                    .await
                    .is_ok()
                {
                    tokio::select! {
                        biased;
                        () = &mut shutdown_fut => { signaled_shutdown = true; }
                        _ = done_rx => {}
                    }
                }
            }
            if !signaled_shutdown && let Some(ref tx) = groups_tx {
                let (done_tx, done_rx) = tokio::sync::oneshot::channel();
                if tx.send(GroupWatchCmd::FinishOnce(done_tx)).await.is_ok() {
                    tokio::select! {
                        biased;
                        () = &mut shutdown_fut => { signaled_shutdown = true; }
                        _ = done_rx => {}
                    }
                }
            }
        }
    }

    let _ = stop_tx.send(true);
    let bounded_shutdown = !once || signaled_shutdown;
    if !bounded_shutdown {
        // First drain all remaining `join_set` callbacks while `GroupsWatchPoller` is still alive
        // to durably acknowledge `CompleteInboxMsg`, then drop `groups_tx` so `hb_set` exits cleanly.
        while !join_set.is_empty() {
            tokio::select! {
                biased;
                () = &mut shutdown_fut => {
                    crate::cli_eprintln!("hgy watch: stopping, draining in-flight callbacks");
                    drain_and_flush(
                        &mut join_set,
                        &mut hb_set,
                        &mut tracker,
                        &mut job_group_msgs,
                        groups_tx.take(),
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
                res = join_set.join_next() => {
                    if let Some(Ok((job_id, outcome))) = res {
                        complete_and_ack_job(
                            job_id,
                            outcome,
                            &mut tracker,
                            &mut job_group_msgs,
                            groups_tx.as_ref(),
                            &watch_cfg.dead_letter_path,
                        )
                        .await;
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
            }
        }
        drop(groups_tx.take());
        drop(following_tx.take());
        while !hb_set.is_empty() {
            tokio::select! {
                biased;
                () = &mut shutdown_fut => {
                    hb_set.abort_all();
                    while hb_set.join_next().await.is_some() {}
                    break;
                }
                res = hb_set.join_next() => {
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
        if signaled_shutdown {
            crate::cli_eprintln!("hgy watch: stopping, draining in-flight callbacks");
        }
        drop(following_tx.take());
        drain_and_flush(
            &mut join_set,
            &mut hb_set,
            &mut tracker,
            &mut job_group_msgs,
            groups_tx.take(),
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
    Ok(())
}

/// Send `CompleteInboxMsg` to `GroupsWatchPoller` and await its durable `groups_cursor_path`
/// persistence acknowledgement before the caller advances the inbox cursor (H3).
/// Hand a claimed targeted group copy back to the groups worker without waiting for it: the
/// worker reads that group again and delivers the message itself.
async fn hand_back_group_msg_claim(
    group_id: String,
    msg_id: String,
    groups_tx: Option<&tokio::sync::mpsc::Sender<GroupWatchCmd>>,
) {
    let Some(tx) = groups_tx else {
        return;
    };
    let (reply, _) = tokio::sync::oneshot::channel();
    let _ = tx
        .send(GroupWatchCmd::CompleteInboxMsg {
            group_id,
            msg_id,
            handled: false,
            reply,
        })
        .await;
}

async fn await_group_msg_job_done(
    group_id: &str,
    msg_id: &str,
    groups_tx: Option<&tokio::sync::mpsc::Sender<GroupWatchCmd>>,
    handled: bool,
) -> bool {
    let Some(tx) = groups_tx else {
        return true;
    };
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    if tx
        .send(GroupWatchCmd::CompleteInboxMsg {
            group_id: group_id.to_string(),
            msg_id: msg_id.to_string(),
            handled,
            reply: reply_tx,
        })
        .await
        .is_err()
    {
        return false;
    }
    reply_rx.await.unwrap_or(false)
}

async fn complete_and_ack_job(
    job_id: u64,
    outcome: Result<(), String>,
    tracker: &mut WatchAckTracker,
    job_group_msgs: &mut HashMap<u64, (String, String)>,
    groups_tx: Option<&tokio::sync::mpsc::Sender<GroupWatchCmd>>,
    dlq_path: &Path,
) {
    tracker.complete_job(job_id, outcome, dlq_path);
    if let Some((group_id, msg_id)) = job_group_msgs.remove(&job_id) {
        let handled = tracker.is_job_done(job_id);
        let durably_acked = await_group_msg_job_done(&group_id, &msg_id, groups_tx, handled).await;
        if handled && !durably_acked {
            tracker.revoke_job_completion(job_id);
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "reaper completes finished callback jobs, awaits durable group cursor acks, and flushes the contiguous cursor"
)]
async fn reap_completed_callbacks(
    join_set: &mut JoinSet<(u64, Result<(), String>)>,
    tracker: &mut WatchAckTracker,
    job_group_msgs: &mut HashMap<u64, (String, String)>,
    groups_tx: Option<&tokio::sync::mpsc::Sender<GroupWatchCmd>>,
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
            complete_and_ack_job(
                job_id,
                outcome,
                tracker,
                job_group_msgs,
                groups_tx,
                dlq_path,
            )
            .await;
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
    reason = "shutdown helper drains in-flight callbacks, awaits durable group acks, dead-letters aborted jobs, and flushes cursor state"
)]
async fn drain_and_flush(
    join_set: &mut JoinSet<(u64, Result<(), String>)>,
    hb_set: &mut JoinSet<()>,
    tracker: &mut WatchAckTracker,
    job_group_msgs: &mut HashMap<u64, (String, String)>,
    mut groups_tx: Option<tokio::sync::mpsc::Sender<GroupWatchCmd>>,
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
                complete_and_ack_job(
                    job_id,
                    outcome,
                    tracker,
                    job_group_msgs,
                    groups_tx.as_ref(),
                    dlq_path,
                )
                .await;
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
    };
    if bound_timeout {
        let _ = tokio::time::timeout(SHUTDOWN_DRAIN_TIMEOUT, drain_fut).await;
    } else {
        drain_fut.await;
    }
    join_set.abort_all();
    while let Some(res) = join_set.join_next().await {
        if let Ok((job_id, outcome)) = res {
            complete_and_ack_job(
                job_id,
                outcome,
                tracker,
                job_group_msgs,
                groups_tx.as_ref(),
                dlq_path,
            )
            .await;
        }
    }
    // Any still-in-flight callback whose task was aborted is durably dead-lettered BEFORE
    // flushing the cursor so no event is ever silently lost across shutdown.
    tracker.dead_letter_remaining_in_flight(dlq_path);
    // Durably acknowledge any targeted group inbox copies that were just dead-lettered while
    // `GroupsWatchPoller` is still alive in its shutdown-drain loop, so restarting `hgy watch`
    // does not replay them on top of the DLQ entry (H3).
    for (job_id, (group_id, msg_id)) in job_group_msgs.drain() {
        let handled = tracker.is_job_done(job_id);
        let durably_acked =
            await_group_msg_job_done(&group_id, &msg_id, groups_tx.as_ref(), handled).await;
        if handled && !durably_acked {
            tracker.revoke_job_completion(job_id);
        }
    }
    drop(groups_tx.take());
    let _ = tokio::time::timeout(Duration::from_secs(2), async {
        while hb_set.join_next().await.is_some() {}
    })
    .await;
    hb_set.abort_all();
    while hb_set.join_next().await.is_some() {}
    tracker.flush_cursor(
        cursor_path,
        server_url,
        agent_id,
        device_id,
        canonical_lanes,
        exclude_silent,
    );
}
