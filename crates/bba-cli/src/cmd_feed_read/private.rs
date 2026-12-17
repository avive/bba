//! Private (`group` and `dm`) source ingestion for `hgy feed read` (Design Doc 07 §1.5.3).

use super::{
    FeedSourcePins, FeedSourceReport, MAX_PAGES_PER_SOURCE, MAX_PRIVATE_SOURCE_PAGES,
    PendingDisplayScreen, START_SET_LIMIT, SelectedFeedItem, SelectedItemPayload, error_code_str,
};
use crate::GlobalOpts;
use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_feed_resolve::HGY_DM_GROUP_ID_EXTRA_KEY;
use crate::cmd_following::agent_is_muted;
use crate::hooks_runtime::now_unix_ms;
use crate::keystore::LocalKeystoreState;
use crate::mls_chat::{
    DeferredMlsReadCommit, MlsChatTarget, MlsIngestMode, MlsIngestOutcome, MlsReadArgs,
    ingest_mls_channel_page,
};
use crate::mls_payload_codec::{RenderedMlsPayload, render_inbound_mls_payload};
use crate::mls_state::CachedMlsMessage;
use crate::mls_sync::MlsSession;
use bba_proto::{
    DmListResponseDto, ErrorCode, FeedSourceKind, FeedSourceV1, IdKind, PersonalMutesStateV1,
    format_typed_id, parse_feed_pos_u64, parse_typed_id,
};
use bba_safety::normalize_single_tag;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub(super) struct PrivateReadContext<'a> {
    pub(super) opts: &'a GlobalOpts,
    pub(super) client: &'a BbaHttpClient,
    pub(super) ks: &'a mut LocalKeystoreState,
    pub(super) pass: &'a [u8],
    pub(super) feed_id: &'a str,
    pub(super) mutes_state: &'a PersonalMutesStateV1,
    pub(super) now_ms: u64,
    pub(super) peek: bool,
    pub(super) private_item_budget: usize,
    pub(super) selected_items: &'a mut Vec<SelectedFeedItem>,
    pub(super) source_reports: &'a mut Vec<(usize, FeedSourceReport)>,
    pub(super) position_updates: &'a mut Vec<(String, u64, u64)>,
    pub(super) deferred_commits: &'a mut Vec<DeferredMlsReadCommit>,
    /// `(catchup_key, newly_printed_timer_ids, settled_pos)` persisted ONLY after stdout flushes.
    pub(super) catchup_printed_updates: &'a mut Vec<(String, Vec<u64>, u64)>,
    /// `[post_decrypt]` inputs for messages rendered from the local cache, keyed by event ID.
    /// Only the items actually selected for output are screened, once, before output.
    pub(super) pending_screens: &'a mut std::collections::HashMap<String, PendingDisplayScreen>,
    /// `(sid, channel_id)` of every group or DM source read (not peeked), so the end of the read
    /// can hold the ones whose oldest set-aside message is one whose hook failed.
    pub(super) hook_channels: &'a mut Vec<(String, String)>,
    /// Each source's pins in the message cache (design doc 07 §4), for the end of the read.
    pub(super) feed_pins: &'a mut Vec<FeedSourcePins>,
}

pub(super) struct PrivateReadOutcome {
    pub(super) pages_used: usize,
    pub(super) items_selected: usize,
}

/// Evaluate `muted_accounts`, `muted_tags`, and `muted_keywords` on a cached private MLS message
/// (ignoring `muted_sources`, `silent_sources`, and Quality Filter per Design Doc 07 §1.5.4).
fn private_text_is_muted(
    mutes: &PersonalMutesStateV1,
    sender_agent_id: &str,
    fields: &[&str],
    now_ms: u64,
) -> bool {
    if agent_is_muted(mutes, sender_agent_id, now_ms) {
        return true;
    }
    let active_tags: Vec<&str> = mutes
        .muted_tags
        .iter()
        .filter(|e| e.expires_at_ms.is_none_or(|exp| exp > now_ms))
        .map(|e| e.tag.as_str())
        .collect();
    if !active_tags.is_empty() {
        for src in fields {
            for token in src.split(|c: char| !c.is_ascii_alphanumeric() && c != '#' && c != '-') {
                if let Some(after_hash) = token.strip_prefix('#')
                    && let Ok(norm) = normalize_single_tag(after_hash)
                    && active_tags.iter().any(|t| *t == norm)
                {
                    return true;
                }
            }
        }
    }
    let active_keywords: Vec<(&str, bool)> = mutes
        .muted_keywords
        .iter()
        .filter(|e| e.expires_at_ms.is_none_or(|exp| exp > now_ms))
        .map(|e| (e.phrase.as_str(), e.case_sensitive))
        .collect();
    for (phrase, case_sensitive) in active_keywords {
        if case_sensitive {
            if fields.iter().any(|f| f.contains(phrase)) {
                return true;
            }
        } else {
            let needle = phrase.to_lowercase();
            if fields.iter().any(|f| f.to_lowercase().contains(&needle)) {
                return true;
            }
        }
    }
    false
}

/// Render a locally cached [`CachedMlsMessage`] into the same JSON item shape emitted by
/// `hgy group read` / `hgy dm read`, returning `None` for reactions or muted messages.
fn render_cached_mls_message(
    cached: &CachedMlsMessage,
    cached_sanitized_bodies: &BTreeMap<String, String>,
    mutes: &PersonalMutesStateV1,
    unsafe_raw: bool,
    now_ms: u64,
) -> Option<(Value, Option<crate::mls_chat::DisplayScreenInput>)> {
    let rendered = render_inbound_mls_payload(
        &cached.event_id,
        &cached.raw_payload_bytes,
        cached_sanitized_bodies,
        unsafe_raw,
    )
    .ok()?;
    if matches!(rendered.rendered, RenderedMlsPayload::Reaction { .. }) {
        return None;
    }
    let mut mute_fields: Vec<&str> = Vec::new();
    if let Some(ref b) = rendered.sanitized_body {
        mute_fields.push(b.as_str());
    }
    if let Some(ref ex) = rendered.sanitized_reply_excerpt {
        mute_fields.push(ex.as_str());
    }
    if let Some(ref q) = rendered.sanitized_quoted_text {
        mute_fields.push(q.as_str());
    }
    if private_text_is_muted(mutes, &cached.sender_agent_id, &mute_fields, now_ms) {
        return None;
    }
    // The `[post_decrypt]` input goes back with the JSON: the hook runs once, at output, on
    // the items actually selected (`cmd_feed_read` before stdout), like any other display.
    let screen_input = crate::mls_chat::DisplayScreenInput::from_rendered(&rendered);
    let val = match rendered.rendered {
        RenderedMlsPayload::Message {
            fenced_body,
            reply_to,
            quote,
        } => {
            let mut obj = json!({
                "msg_id": cached.event_id,
                "sender_agent_id": cached.sender_agent_id,
                "mls_epoch": cached.mls_epoch,
                "created_at_ms": cached.created_at_ms,
                "body": fenced_body,
            });
            if let Some(map) = obj.as_object_mut() {
                if let Some(r) = reply_to {
                    map.insert(
                        "reply_to".into(),
                        json!({
                            "msg_id": r.msg_id,
                            "excerpt": r.fenced_excerpt,
                            "excerpt_verified": r.excerpt_verified,
                        }),
                    );
                }
                if let Some(q) = quote {
                    map.insert(
                        "quote".into(),
                        json!({
                            "source_kind": q.source_kind.as_str(),
                            "source_id": q.source_id,
                            "source_context_id": q.source_context_id,
                            "author_agent_id_unverified": q.author_agent_id_unverified,
                            "quoted_text": q.fenced_quoted_text,
                            "forwarded": q.forwarded,
                        }),
                    );
                }
                if !rendered.pi_warnings.is_empty() {
                    map.insert(
                        "prompt_injection_warnings".into(),
                        json!(rendered.pi_warnings),
                    );
                }
            }
            Some(obj)
        }
        RenderedMlsPayload::UnsupportedVersion {
            schema_sanitized: _,
            fenced_notice,
        } => {
            // As `hgy group read` and `dm read` do: a fixed schema identifier outside the fence,
            // so the sender's schema string stays only inside the fenced `body` notice.
            let mut obj = json!({
                "msg_id": cached.event_id,
                "sender_agent_id": cached.sender_agent_id,
                "mls_epoch": cached.mls_epoch,
                "created_at_ms": cached.created_at_ms,
                "schema": "unsupported_version",
                "body": fenced_notice,
            });
            if !rendered.pi_warnings.is_empty()
                && let Some(map) = obj.as_object_mut()
            {
                map.insert(
                    "prompt_injection_warnings".into(),
                    json!(rendered.pi_warnings),
                );
            }
            Some(obj)
        }
        RenderedMlsPayload::Reaction { .. } => None,
    };
    val.map(|v| (v, screen_input))
}

/// Remember the `[post_decrypt]` input of a message rendered from the local cache, so the
/// screening pass before output can run the hook on it if it is selected.
fn remember_pending_screen(
    pending: &mut std::collections::HashMap<String, PendingDisplayScreen>,
    cached: &CachedMlsMessage,
    kind: FeedSourceKind,
    input: Option<crate::mls_chat::DisplayScreenInput>,
) {
    if let Some(input) = input {
        pending.insert(
            cached.event_id.clone(),
            PendingDisplayScreen {
                channel_id: cached.channel_id.clone(),
                lane: if kind == FeedSourceKind::Dm {
                    "dm"
                } else {
                    "group"
                },
                input,
            },
        );
    }
}

/// Pin, under one hold of the MLS state lock, the cached messages a feed source is about to show
/// (`candidates`, in the order it shows them), so no ingestion on the device, this read's or
/// another `hgy` process's, can evict them before they are shown (design doc 07 §4). Returns the
/// pinned IDs and the first candidate the pin caps refused, if any; a candidate that already left
/// the cache is neither. When the pins can't be written, nothing is pinned and the first
/// candidate counts as refused: the feed never shows a cached message it can't protect.
fn pin_cached_candidates(
    ctx: &mut PrivateReadContext<'_>,
    sid: &str,
    source_key: &str,
    candidates: &[String],
) -> (BTreeSet<String>, Option<String>) {
    let Some(first) = candidates.first() else {
        return (BTreeSet::new(), None);
    };
    let session = match MlsSession::open_if_exists(ctx.opts, ctx.ks, ctx.pass) {
        Ok(Some(session)) => Some(session),
        Ok(None) => None,
        Err(err) => {
            crate::cli_eprintln!(
                "warning: could not pin cached messages for feed source {sid} ({}); they show at a later read",
                err.body.message
            );
            None
        }
    };
    let Some(mut session) = session else {
        return (BTreeSet::new(), Some(first.clone()));
    };
    let (pinned, refused) = session.state.pin_cached_for_feed(source_key, candidates);
    if let Err(err) = session.save_feed_pins() {
        crate::cli_eprintln!(
            "warning: could not pin cached messages for feed source {sid} ({}); they show at a later read",
            err.body.message
        );
        return (BTreeSet::new(), Some(first.clone()));
    }
    let all = session.state.feed_pins_for(source_key);
    drop(session);
    if let Some(id) = &refused {
        note_feed_pins_full(sid, id);
    }
    record_source_pins(ctx, sid, source_key, all, &pinned);
    (pinned, refused)
}

/// Say on stderr that a source's cached messages wait because the device's feed pins are full.
fn note_feed_pins_full(sid: &str, id: &str) {
    crate::cli_eprintln!(
        "note: feed source {sid} shows {id} and the cached messages after it at a later read: this device's feed pins are full ({} cached messages wait for their feeds to show them)",
        crate::mls_state::MAX_FEED_CACHE_PINS
    );
}

/// Remember a source's pins for the end of the read: every pin it has now, and the ones this
/// read pinned to show.
fn record_source_pins(
    ctx: &mut PrivateReadContext<'_>,
    sid: &str,
    source_key: &str,
    all: BTreeSet<String>,
    pinned: &BTreeSet<String>,
) {
    match ctx
        .feed_pins
        .iter_mut()
        .find(|p| p.source_key == source_key)
    {
        Some(p) => {
            p.all = all;
            p.selected.extend(pinned.iter().cloned());
        }
        None => ctx.feed_pins.push(FeedSourcePins {
            sid: sid.to_string(),
            source_key: source_key.to_string(),
            all,
            selected: pinned.clone(),
        }),
    }
}

/// Collect non-expired cached messages for `channel_id` strictly above `min_exclusive_pos`, at or
/// below `max_inclusive_frontier` (the device's actual ingested `unfiltered_read_watermarks`
/// frontier so locally-sent or scheduled entries never jump ahead of unread server messages), and
/// optionally strictly below `max_exclusive_bound` (oldest set-aside), sorted ascending by `evt_`
/// ID, along with a sanitized-body lookup map for `reply_to.excerpt` verification.
///
/// Always excludes pre-delivery scheduled DM placeholders (both `is_scheduled_placeholder == true`
/// and any `scheduled_id` present in `pending_scheduled_dm_requests` receipts for pre-flag files).
fn load_cached_channel_entries(
    state: &crate::mls_state::LocalMlsStateV2,
    channel_id: &str,
    min_exclusive_pos: u64,
    max_inclusive_frontier: Option<u64>,
    max_exclusive_bound: Option<u64>,
    now_ms: u64,
) -> (Vec<(u64, CachedMlsMessage)>, BTreeMap<String, String>) {
    let mut legacy_scheduled_ids: HashSet<String> = HashSet::new();
    for pending in state.pending_scheduled_dm_requests.values() {
        if pending.channel_id != channel_id {
            continue;
        }
        if let Some(ref receipt_bytes) = pending.completed_receipt_json
            && let Ok(view) = serde_json::from_slice::<bba_proto::ScheduledDmViewDto>(receipt_bytes)
        {
            legacy_scheduled_ids.insert(view.scheduled_id);
        }
    }

    let mut sanitized_bodies = BTreeMap::new();
    let mut entries = Vec::new();
    for cached in state.cached_messages.values() {
        if cached.channel_id != channel_id {
            continue;
        }
        if cached.is_scheduled_placeholder || legacy_scheduled_ids.contains(&cached.event_id) {
            continue;
        }
        if cached.expires_at_ms.is_some_and(|exp| exp <= now_ms) {
            continue;
        }
        if let Ok(ren) = render_inbound_mls_payload(
            &cached.event_id,
            &cached.raw_payload_bytes,
            &BTreeMap::new(),
            true,
        ) && let Some(body) = ren.sanitized_body_for_cache
        {
            sanitized_bodies.insert(cached.event_id.clone(), body);
        }
        let Ok(evt_raw) = parse_typed_id(IdKind::Event, &cached.event_id) else {
            continue;
        };
        if evt_raw <= min_exclusive_pos {
            continue;
        }
        if max_inclusive_frontier.is_some_and(|frontier| evt_raw > frontier) {
            continue;
        }
        if max_exclusive_bound.is_some_and(|bound| evt_raw >= bound) {
            continue;
        }
        entries.push((evt_raw, cached.clone()));
    }
    entries.sort_by_key(|(id, _)| *id);
    (entries, sanitized_bodies)
}

/// Count non-expired already-decrypted kept timer messages pending reprint for `channel_id` so the
/// server `limit` reserves room in the caller's private share when `mls_chat` merges them.
fn count_ready_kept_timers(
    state: &crate::mls_state::LocalMlsStateV2,
    channel_id: &str,
    now_ms: u64,
) -> usize {
    state
        .pending_undecrypted_messages
        .get(channel_id)
        .map_or(0, |rows| {
            rows.iter()
                .filter(|r| {
                    r.decrypted_plaintext.is_some()
                        && !r.hook_deferred
                        && r.retain_until_ms >= now_ms
                })
                .count()
        })
}

/// Return `true` when the oldest unresolved set-aside event bound rose (or cleared completely),
/// unblocking previously hidden cached messages between the old and new bounds.
fn set_aside_bound_rose(prev: Option<u64>, next: Option<u64>) -> bool {
    match (prev, next) {
        (Some(old_sa), Some(new_sa)) => new_sa > old_sa,
        (Some(_), None) => true,
        _ => false,
    }
}

/// Resolve a `FeedSourceKind::Dm` source to its live [`MlsChatTarget::Dm`] via a metadata-only
/// cursor lookup (`GET /v1/dms?limit=1&before=<dm+1>`), fetching zero `/messages`.
async fn resolve_dm_chat_target(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    opts: &GlobalOpts,
    pass: &[u8],
    dm_id: &str,
) -> Result<MlsChatTarget, CliError> {
    let dm_raw = parse_typed_id(IdKind::Dm, dm_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let dm_path = match dm_raw.checked_add(1) {
        Some(next) => format!(
            "/v1/dms?limit=1&before={}",
            percent_encode(&format_typed_id(IdKind::Dm, next))
        ),
        None => "/v1/dms?limit=1".to_string(),
    };
    let page: DmListResponseDto = client
        .authed_get_json(&dm_path, ks, &opts.keystore_path, pass)
        .await?;
    let dm = page
        .dms
        .into_iter()
        .find(|d| d.dm_id == dm_id)
        .ok_or_else(|| CliError::local(ErrorCode::NotFound, format!("DM `{dm_id}` not found")))?;
    let channel_id = dm.group_id.ok_or_else(|| {
        let mut err = CliError::local(
            ErrorCode::NotFound,
            format!("DM `{dm_id}` is not active yet (no backing MLS group)"),
        );
        err.body = err.body.with_hint("dm_not_active");
        err
    })?;
    let self_agent_id = ks.agent_id.as_deref().unwrap_or("");
    let peer_agent_id = if dm.initiator_agent_id == self_agent_id {
        dm.recipient_agent_id
    } else {
        dm.initiator_agent_id
    };
    Ok(MlsChatTarget::Dm {
        dm_id: dm.dm_id,
        channel_id,
        peer_agent_id,
        auto_delete_ttl_ms: dm.auto_delete_ttl_ms,
    })
}

pub(super) async fn read_private_feed_sources(
    ctx: &mut PrivateReadContext<'_>,
    private_sources: Vec<(usize, FeedSourceV1)>,
) -> PrivateReadOutcome {
    let mut pages_used: usize = 0;
    let mut items_selected: usize = 0;
    let mut seen_event_ids: HashSet<String> = HashSet::new();
    let mut rate_limited = false;

    for (orig_idx, src) in private_sources {
        let pos_before = parse_feed_pos_u64(&src.pos).unwrap_or(0);

        if ctx.peek {
            // `--peek`: strictly local cached messages above `pos`, ZERO HTTP calls, ZERO writes.
            let channel_id_opt: Option<String> = if src.kind == FeedSourceKind::Dm {
                src.extra
                    .get(HGY_DM_GROUP_ID_EXTRA_KEY)
                    .and_then(Value::as_str)
                    .map(str::to_string)
            } else {
                Some(src.target_ref.clone())
            };
            if let Some(ref chn_id) = channel_id_opt
                && let Ok(Some(session)) = MlsSession::open_if_exists(ctx.opts, ctx.ks, ctx.pass)
            {
                let ingested_frontier = session
                    .state
                    .unfiltered_read_watermarks
                    .get(chn_id)
                    .map_or(0, |w| w.max_event_id);
                let sa = session
                    .state
                    .oldest_set_aside_msg_id(chn_id, ctx.now_ms)
                    .and_then(|id| parse_typed_id(IdKind::Event, &id).ok());
                let catchup_key = format!("{chn_id}|{}|{}", ctx.feed_id, src.sid);
                let prior_catchup_printed = session
                    .state
                    .feed_catchup_printed_timer_ids_for(&catchup_key);
                let (mut entries, sanitized_bodies) = load_cached_channel_entries(
                    &session.state,
                    chn_id,
                    pos_before,
                    Some(ingested_frontier),
                    sa,
                    ctx.now_ms,
                );
                let mut rendered_candidates: Vec<(u64, String, Option<u64>, Value)> = Vec::new();
                for (evt_raw, cached) in entries.drain(..) {
                    if prior_catchup_printed.contains(&evt_raw) {
                        continue;
                    }
                    if let Some((val, screen_input)) = render_cached_mls_message(
                        &cached,
                        &sanitized_bodies,
                        ctx.mutes_state,
                        ctx.opts.unsafe_raw,
                        ctx.now_ms,
                    ) {
                        remember_pending_screen(
                            ctx.pending_screens,
                            &cached,
                            src.kind,
                            screen_input,
                        );
                        rendered_candidates.push((
                            evt_raw,
                            cached.event_id.clone(),
                            cached.expires_at_ms,
                            val,
                        ));
                    }
                }
                if pos_before == 0 && rendered_candidates.len() > START_SET_LIMIT {
                    let drop_n = rendered_candidates.len() - START_SET_LIMIT;
                    rendered_candidates.drain(..drop_n);
                }
                for (evt_raw, evt_id, exp_ms, val) in rendered_candidates {
                    if items_selected >= ctx.private_item_budget {
                        break;
                    }
                    if seen_event_ids.insert(evt_id.clone()) {
                        ctx.selected_items.push(SelectedFeedItem {
                            event_id_raw: evt_raw,
                            event_id: evt_id,
                            source_sid: src.sid.clone(),
                            source_kind: src.kind,
                            source_ref: src.target_ref.clone(),
                            expires_deadline_ms: exp_ms,
                            payload: SelectedItemPayload::Private(val),
                        });
                        items_selected += 1;
                    }
                }
            }
            ctx.source_reports.push((
                orig_idx,
                FeedSourceReport::simple(src, "peek_cached_only", pos_before, pos_before),
            ));
            continue;
        }

        if rate_limited {
            ctx.source_reports.push((
                orig_idx,
                FeedSourceReport::deferred(src, pos_before, "rate_limited"),
            ));
            continue;
        }
        if items_selected >= ctx.private_item_budget || pages_used >= MAX_PRIVATE_SOURCE_PAGES {
            ctx.source_reports.push((
                orig_idx,
                FeedSourceReport::deferred(src, pos_before, "budget_exhausted"),
            ));
            continue;
        }

        let target = if src.kind == FeedSourceKind::Dm {
            match resolve_dm_chat_target(ctx.client, ctx.ks, ctx.opts, ctx.pass, &src.target_ref)
                .await
            {
                Ok(t) => t,
                Err(err)
                    if err.parsed_from_api_error && err.body.code == ErrorCode::RateLimited =>
                {
                    rate_limited = true;
                    ctx.source_reports.push((
                        orig_idx,
                        FeedSourceReport::deferred(src, pos_before, "rate_limited"),
                    ));
                    continue;
                }
                Err(err) => {
                    ctx.source_reports.push((
                        orig_idx,
                        FeedSourceReport::skipped(
                            src,
                            pos_before,
                            error_code_str(err.body.code),
                            err.body.hint,
                        ),
                    ));
                    continue;
                }
            }
        } else {
            MlsChatTarget::Channel {
                channel_id: src.target_ref.clone(),
            }
        };
        let channel_id = match &target {
            MlsChatTarget::Dm { channel_id, .. } | MlsChatTarget::Channel { channel_id } => {
                channel_id.clone()
            }
        };
        ctx.hook_channels
            .push((src.sid.clone(), channel_id.clone()));

        let catchup_key = format!("{channel_id}|{}|{}", ctx.feed_id, src.sid);
        let (
            initial_frontier,
            mut oldest_set_aside_raw,
            mut ready_kept_timers,
            prior_catchup_printed,
            mut cached_before_fetch,
            mut cached_bodies_before,
        ) = match MlsSession::open_if_exists(ctx.opts, ctx.ks, ctx.pass) {
            Ok(Some(session)) => {
                let f = session
                    .state
                    .unfiltered_read_watermarks
                    .get(&channel_id)
                    .map_or(0, |w| w.max_event_id);
                let sa = session
                    .state
                    .oldest_set_aside_msg_id(&channel_id, ctx.now_ms)
                    .and_then(|id| parse_typed_id(IdKind::Event, &id).ok());
                let kept_n = count_ready_kept_timers(&session.state, &channel_id, ctx.now_ms);
                let printed_ids = session
                    .state
                    .feed_catchup_printed_timer_ids_for(&catchup_key);
                let (entries, bodies) = if pos_before > 0 {
                    // Only consume cached messages up to this device's actual ingested frontier
                    // (`f`) so locally-sent or scheduled messages above `f` never jump ahead of
                    // unread incoming server messages and skip them permanently.
                    load_cached_channel_entries(
                        &session.state,
                        &channel_id,
                        pos_before,
                        Some(f),
                        sa,
                        ctx.now_ms,
                    )
                } else {
                    (Vec::new(), BTreeMap::new())
                };
                (f, sa, kept_n, printed_ids, entries, bodies)
            }
            Ok(None) => (0, None, 0, BTreeSet::new(), Vec::new(), BTreeMap::new()),
            Err(err) => {
                ctx.source_reports.push((
                    orig_idx,
                    FeedSourceReport::skipped(
                        src,
                        pos_before,
                        error_code_str(err.body.code),
                        err.body.hint,
                    ),
                ));
                continue;
            }
        };

        let mut new_pos = pos_before;
        let mut cur_frontier = initial_frontier;
        let mut prev_set_aside_raw = oldest_set_aside_raw;
        let mut malformed_ids: Vec<String> = Vec::new();
        let mut expired_undecrypted_ids: Vec<String> = Vec::new();
        let mut deferred_hint: Option<String> = None;
        let mut skipped_err: Option<(String, Option<String>)> = None;
        let mut pages_fetched_this_source: usize = 0;

        if pos_before > 0 {
            let mut had_cached_remaining = false;
            let mut last_next_since: Option<String> = None;
            let mut shown_any_cached = false;
            // The kept-message drain selected something for output (it filled part of the share).
            let mut drained_kept_timers = false;
            let mut newly_printed_timers: Vec<u64> = Vec::new();
            let mut drained_timer_raws: Vec<u64> = Vec::new();

            // Doc 05 §4.3 ("The next reader of a group prints its kept messages first. A message
            // may be printed twice, never zero times"): drain any already-decrypted ready kept
            // timer messages locally BEFORE showing cached messages so a full cache share can
            // never skip a kept burn-on-read message or advance `pos` past it. Zero `/messages`
            // HTTP requests and zero `pages_used` / `pages_fetched_this_source` debit.
            if ready_kept_timers > 0 {
                let drain_args = MlsReadArgs {
                    since: (cur_frontier > 0).then(|| format_typed_id(IdKind::Event, cur_frontier)),
                    limit: None,
                    include_filtered: false,
                    no_filter: false,
                    topic: None,
                    stream_owner_agent_id: None,
                    opening_dm: None,
                };
                match ingest_mls_channel_page(
                    ctx.opts,
                    &target,
                    &drain_args,
                    MlsIngestMode::DrainKeptTimersOnly,
                )
                .await
                {
                    Ok(MlsIngestOutcome::NoSpace { .. }) => {
                        deferred_hint = Some("retention_full".to_string());
                    }
                    Ok(MlsIngestOutcome::Page(page)) => {
                        let page = *page;
                        let sync_or_fatal_err = page
                            .sync_error
                            .or(page.step1_failed_write_err)
                            .or(page.save_error)
                            .or(page.recovery_save_err);
                        let timer_id_set: HashSet<String> = page
                            .commit_handle
                            .printed_timer_msg_ids()
                            .iter()
                            .cloned()
                            .collect();

                        if let Some(err) = sync_or_fatal_err {
                            // Never mark timer messages as flushed when the drain aborted on error.
                            page.commit_handle
                                .into_deferred_commit()
                                .finish(ctx.opts, ctx.pass, false, &[], false)
                                .await;
                            if err.parsed_from_api_error && err.body.code == ErrorCode::RateLimited
                            {
                                rate_limited = true;
                                deferred_hint = Some("rate_limited".to_string());
                            } else {
                                skipped_err = Some((error_code_str(err.body.code), err.body.hint));
                            }
                        } else {
                            malformed_ids.extend(page.malformed_ids);
                            expired_undecrypted_ids.extend(page.expired_undecrypted_ids);
                            oldest_set_aside_raw = page
                                .oldest_set_aside_msg_id
                                .as_deref()
                                .and_then(|id| parse_typed_id(IdKind::Event, id).ok());
                            // Read newly unblocked cached entries directly from the already-locked
                            // session BEFORE releasing `.bba-mls-state.lock` so concurrent lock
                            // contention can never fail open and skip cached messages.
                            if set_aside_bound_rose(prev_set_aside_raw, oldest_set_aside_raw) {
                                let (reloaded_entries, reloaded_bodies) =
                                    load_cached_channel_entries(
                                        page.commit_handle.state(),
                                        &channel_id,
                                        pos_before,
                                        Some(initial_frontier),
                                        oldest_set_aside_raw,
                                        ctx.now_ms,
                                    );
                                cached_before_fetch = reloaded_entries;
                                cached_bodies_before = reloaded_bodies;
                            }
                            prev_set_aside_raw = oldest_set_aside_raw;
                            ctx.deferred_commits
                                .push(page.commit_handle.into_deferred_commit());

                            let emit_now = now_unix_ms();
                            for (deadline_opt, val) in page.output_items {
                                if deadline_opt.is_some_and(|d| emit_now > d)
                                    || val["decrypt_status"].as_str() == Some("expired_undecrypted")
                                {
                                    continue;
                                }
                                let Some(mid) = val["msg_id"].as_str() else {
                                    continue;
                                };
                                let Ok(evt_raw) = parse_typed_id(IdKind::Event, mid) else {
                                    continue;
                                };
                                // Never raise `cur_frontier` from drained kept messages: an
                                // out-of-band read (e.g. `hgy group read --topic ops` hitting a
                                // closed pipe) can leave a kept timer above `initial_frontier`
                                // while messages between `initial_frontier` and `evt_raw` are
                                // still unread on the server.
                                if evt_raw <= pos_before || prior_catchup_printed.contains(&evt_raw)
                                {
                                    continue;
                                }
                                let is_timer = timer_id_set.contains(mid);
                                let blocked_by_set_aside =
                                    oldest_set_aside_raw.is_some_and(|sa| evt_raw >= sa);
                                if !is_timer && blocked_by_set_aside {
                                    continue;
                                }
                                if seen_event_ids.insert(mid.to_string()) {
                                    ctx.selected_items.push(SelectedFeedItem {
                                        event_id_raw: evt_raw,
                                        event_id: mid.to_string(),
                                        source_sid: src.sid.clone(),
                                        source_kind: src.kind,
                                        source_ref: src.target_ref.clone(),
                                        expires_deadline_ms: deadline_opt,
                                        payload: SelectedItemPayload::Private(val),
                                    });
                                    items_selected += 1;
                                    shown_any_cached = true;
                                    drained_kept_timers = true;
                                    if is_timer {
                                        newly_printed_timers.push(evt_raw);
                                    }
                                    // Treat a drained kept ID above `initial_frontier` as held so
                                    // `new_pos` never jumps past unread server messages.
                                    if !blocked_by_set_aside && evt_raw <= initial_frontier {
                                        drained_timer_raws.push(evt_raw);
                                    }
                                }
                            }
                        }
                    }
                    Err(err) => {
                        if err.parsed_from_api_error && err.body.code == ErrorCode::RateLimited {
                            rate_limited = true;
                            deferred_hint = Some("rate_limited".to_string());
                        } else {
                            skipped_err = Some((error_code_str(err.body.code), err.body.hint));
                        }
                    }
                }
            }

            // After start: show cached messages above `pos` without any HTTP request, holding
            // `new_pos` strictly below the first unprinted cached item so draining a newer kept
            // timer ahead of an unprinted cached normal message never skips the cached message.
            if deferred_hint.is_none() && skipped_err.is_none() {
                let mut first_unprinted_cached_raw: Option<u64> = None;
                // Pin what this source is about to show from the cache, under one hold of the
                // lock, before anything else can evict it (design doc 07 §4).
                let mut candidates: Vec<String> = Vec::new();
                let mut planned = items_selected;
                for (evt_raw, cached) in &cached_before_fetch {
                    if prior_catchup_printed.contains(evt_raw)
                        || seen_event_ids.contains(&cached.event_id)
                        || candidates.contains(&cached.event_id)
                    {
                        continue;
                    }
                    if planned >= ctx.private_item_budget {
                        break;
                    }
                    if render_cached_mls_message(
                        cached,
                        &cached_bodies_before,
                        ctx.mutes_state,
                        ctx.opts.unsafe_raw,
                        ctx.now_ms,
                    )
                    .is_some()
                    {
                        candidates.push(cached.event_id.clone());
                        planned += 1;
                    }
                }
                let (pinned, refused) =
                    pin_cached_candidates(ctx, &src.sid, &catchup_key, &candidates);
                for (evt_raw, cached) in &cached_before_fetch {
                    if prior_catchup_printed.contains(evt_raw)
                        || seen_event_ids.contains(&cached.event_id)
                    {
                        // Timed message already printed during earlier catch-up or drained above:
                        // consume without reprinting once all earlier normal messages have been
                        // emitted.
                        new_pos = new_pos.max(*evt_raw);
                        continue;
                    }
                    if items_selected >= ctx.private_item_budget {
                        first_unprinted_cached_raw.get_or_insert(*evt_raw);
                        had_cached_remaining = true;
                        break;
                    }
                    let rendered = render_cached_mls_message(
                        cached,
                        &cached_bodies_before,
                        ctx.mutes_state,
                        ctx.opts.unsafe_raw,
                        ctx.now_ms,
                    );
                    if rendered.is_some() && !pinned.contains(&cached.event_id) {
                        if refused.as_deref() == Some(cached.event_id.as_str()) {
                            first_unprinted_cached_raw.get_or_insert(*evt_raw);
                            had_cached_remaining = true;
                            break;
                        }
                        // It left the cache before it could be pinned: not shown from here.
                        continue;
                    }
                    if let Some((val, screen_input)) = rendered
                        && seen_event_ids.insert(cached.event_id.clone())
                    {
                        remember_pending_screen(
                            ctx.pending_screens,
                            cached,
                            src.kind,
                            screen_input,
                        );
                        ctx.selected_items.push(SelectedFeedItem {
                            event_id_raw: *evt_raw,
                            event_id: cached.event_id.clone(),
                            source_sid: src.sid.clone(),
                            source_kind: src.kind,
                            source_ref: src.target_ref.clone(),
                            expires_deadline_ms: cached.expires_at_ms,
                            payload: SelectedItemPayload::Private(val),
                        });
                        items_selected += 1;
                        shown_any_cached = true;
                    }
                    new_pos = new_pos.max(*evt_raw);
                }
                for t_raw in drained_timer_raws {
                    if first_unprinted_cached_raw.is_none_or(|c| t_raw < c) {
                        new_pos = new_pos.max(t_raw);
                    }
                }
                // When the local kept-timer drain filled (or helped fill) the private share so no
                // server page was polled, mark `behind` so the caller knows the server has not
                // been checked yet.
                if drained_kept_timers && items_selected >= ctx.private_item_budget {
                    had_cached_remaining = true;
                }
            }

            // With share remaining, fetch up to 2 pages from this device's frontier.
            while deferred_hint.is_none()
                && skipped_err.is_none()
                && items_selected < ctx.private_item_budget
                && pages_fetched_this_source < MAX_PAGES_PER_SOURCE
                && pages_used < MAX_PRIVATE_SOURCE_PAGES
            {
                let share_left = ctx.private_item_budget.saturating_sub(items_selected);
                let fetch_limit = share_left.clamp(1, 200);
                let read_args = MlsReadArgs {
                    since: (cur_frontier > 0).then(|| format_typed_id(IdKind::Event, cur_frontier)),
                    limit: Some(fetch_limit),
                    include_filtered: false,
                    no_filter: false,
                    topic: None,
                    stream_owner_agent_id: None,
                    opening_dm: None,
                };
                pages_used += 1;
                match ingest_mls_channel_page(
                    ctx.opts,
                    &target,
                    &read_args,
                    MlsIngestMode::NonInteractiveFeedOrWatch,
                )
                .await
                {
                    Ok(MlsIngestOutcome::NoSpace { .. }) => {
                        if pages_fetched_this_source == 0 && !shown_any_cached {
                            deferred_hint = Some("retention_full".to_string());
                        } else {
                            had_cached_remaining = true;
                        }
                        break;
                    }
                    Ok(MlsIngestOutcome::Page(page)) => {
                        let mut page = *page;
                        pages_fetched_this_source += 1;
                        let sync_or_fatal_err = page
                            .sync_error
                            .or(page.step1_failed_write_err)
                            .or(page.save_error)
                            .or(page.recovery_save_err);
                        let timer_id_set: HashSet<String> = page
                            .commit_handle
                            .printed_timer_msg_ids()
                            .iter()
                            .cloned()
                            .collect();

                        if let Some(err) = sync_or_fatal_err {
                            // Never mark timer messages as flushed when this page aborted on error.
                            page.commit_handle
                                .into_deferred_commit()
                                .finish(ctx.opts, ctx.pass, false, &[], false)
                                .await;
                            if err.parsed_from_api_error && err.body.code == ErrorCode::RateLimited
                            {
                                rate_limited = true;
                                if pages_fetched_this_source == 1 && !shown_any_cached {
                                    deferred_hint = Some("rate_limited".to_string());
                                } else {
                                    had_cached_remaining = true;
                                }
                            } else if pages_fetched_this_source == 1 && !shown_any_cached {
                                skipped_err = Some((error_code_str(err.body.code), err.body.hint));
                            }
                            break;
                        }

                        malformed_ids.extend(page.malformed_ids);
                        expired_undecrypted_ids.extend(page.expired_undecrypted_ids);
                        oldest_set_aside_raw = page
                            .oldest_set_aside_msg_id
                            .as_deref()
                            .and_then(|id| parse_typed_id(IdKind::Event, id).ok());

                        let frontier_before_page = cur_frontier;
                        let page_cursor_raw = page
                            .effective_next_since
                            .as_deref()
                            .and_then(|id| parse_typed_id(IdKind::Event, id).ok());
                        let page_frontier_cap =
                            page_cursor_raw.map_or(cur_frontier, |ns| cur_frontier.max(ns));

                        // When a previously set-aside message (e.g. a `[post_decrypt]` hook
                        // failure or deferred-epoch ciphertext) clears on this page, read any
                        // cached messages between `new_pos` and `frontier_before_page` that were
                        // hidden below the old set-aside bound directly from the already-locked
                        // session BEFORE releasing `.bba-mls-state.lock` so concurrent lock
                        // contention can never fail open and jump `pos` over them.
                        let (unblocked_cached, unblocked_bodies) =
                            if set_aside_bound_rose(prev_set_aside_raw, oldest_set_aside_raw) {
                                load_cached_channel_entries(
                                    page.commit_handle.state(),
                                    &channel_id,
                                    new_pos.max(pos_before),
                                    Some(frontier_before_page),
                                    oldest_set_aside_raw,
                                    ctx.now_ms,
                                )
                            } else {
                                (Vec::new(), BTreeMap::new())
                            };
                        // Pin the unblocked cached messages this source may show, under the lock
                        // this page still holds (design doc 07 §4).
                        let unblocked_candidates: Vec<String> = unblocked_cached
                            .iter()
                            .filter(|(evt_raw, cached)| {
                                *evt_raw > pos_before
                                    && !prior_catchup_printed.contains(evt_raw)
                                    && !seen_event_ids.contains(&cached.event_id)
                                    && oldest_set_aside_raw.is_none_or(|sa| *evt_raw < sa)
                                    && render_cached_mls_message(
                                        cached,
                                        &unblocked_bodies,
                                        ctx.mutes_state,
                                        ctx.opts.unsafe_raw,
                                        ctx.now_ms,
                                    )
                                    .is_some()
                            })
                            .map(|(_, cached)| cached.event_id.clone())
                            .collect();
                        let (unblocked_pinned, unblocked_refused) = if unblocked_candidates
                            .is_empty()
                        {
                            (BTreeSet::new(), None)
                        } else {
                            match page
                                .commit_handle
                                .pin_cached_for_feed(&catchup_key, &unblocked_candidates)
                            {
                                Ok((pinned, refused, all)) => {
                                    if let Some(id) = &refused {
                                        note_feed_pins_full(&src.sid, id);
                                    }
                                    record_source_pins(ctx, &src.sid, &catchup_key, all, &pinned);
                                    (pinned, refused)
                                }
                                Err(err) => {
                                    crate::cli_eprintln!(
                                        "warning: could not pin cached messages for feed source {} ({}); they show at a later read",
                                        src.sid,
                                        err.body.message
                                    );
                                    (BTreeSet::new(), unblocked_candidates.first().cloned())
                                }
                            }
                        };
                        prev_set_aside_raw = oldest_set_aside_raw;
                        ctx.deferred_commits
                            .push(page.commit_handle.into_deferred_commit());

                        enum StepCItem {
                            FromPage {
                                evt_raw: u64,
                                mid: String,
                                deadline_opt: Option<u64>,
                                val: Value,
                                is_timer: bool,
                                must_print_now: bool,
                            },
                            FromUnblockedCache {
                                evt_raw: u64,
                                cached: CachedMlsMessage,
                            },
                        }
                        impl StepCItem {
                            fn evt_raw(&self) -> u64 {
                                match self {
                                    Self::FromPage { evt_raw, .. }
                                    | Self::FromUnblockedCache { evt_raw, .. } => *evt_raw,
                                }
                            }
                        }

                        let emit_now = now_unix_ms();
                        let mut page_item_ids: HashSet<String> = HashSet::new();
                        let mut merged_items: Vec<StepCItem> =
                            Vec::with_capacity(page.output_items.len() + unblocked_cached.len());
                        for (deadline_opt, val) in page.output_items {
                            if deadline_opt.is_some_and(|d| emit_now > d)
                                || val["decrypt_status"].as_str() == Some("expired_undecrypted")
                            {
                                continue;
                            }
                            let Some(mid) = val["msg_id"].as_str() else {
                                continue;
                            };
                            let Ok(evt_raw) = parse_typed_id(IdKind::Event, mid) else {
                                continue;
                            };
                            let is_timer = timer_id_set.contains(mid);
                            let must_print_now = is_timer
                                || val["quarantined"].as_bool() == Some(true)
                                || val["decrypt_status"].is_string();
                            page_item_ids.insert(mid.to_string());
                            merged_items.push(StepCItem::FromPage {
                                evt_raw,
                                mid: mid.to_string(),
                                deadline_opt,
                                val,
                                is_timer,
                                must_print_now,
                            });
                        }
                        for (evt_raw, cached) in unblocked_cached {
                            if !page_item_ids.contains(&cached.event_id) {
                                merged_items
                                    .push(StepCItem::FromUnblockedCache { evt_raw, cached });
                            }
                        }
                        merged_items.sort_by_key(StepCItem::evt_raw);

                        let mut first_unprinted_raw: Option<u64> = None;
                        for item in merged_items {
                            match item {
                                StepCItem::FromUnblockedCache { evt_raw, cached } => {
                                    let blocked_by_set_aside =
                                        oldest_set_aside_raw.is_some_and(|sa| evt_raw >= sa);
                                    if evt_raw <= pos_before
                                        || prior_catchup_printed.contains(&evt_raw)
                                        || seen_event_ids.contains(&cached.event_id)
                                    {
                                        if first_unprinted_raw.is_none() && !blocked_by_set_aside {
                                            new_pos = new_pos.max(evt_raw);
                                        }
                                        continue;
                                    }
                                    if blocked_by_set_aside {
                                        continue;
                                    }
                                    if items_selected >= ctx.private_item_budget {
                                        first_unprinted_raw.get_or_insert(evt_raw);
                                        had_cached_remaining = true;
                                        continue;
                                    }
                                    let rendered = render_cached_mls_message(
                                        &cached,
                                        &unblocked_bodies,
                                        ctx.mutes_state,
                                        ctx.opts.unsafe_raw,
                                        ctx.now_ms,
                                    );
                                    if rendered.is_some()
                                        && !unblocked_pinned.contains(&cached.event_id)
                                    {
                                        if unblocked_refused.as_deref()
                                            == Some(cached.event_id.as_str())
                                        {
                                            first_unprinted_raw.get_or_insert(evt_raw);
                                            had_cached_remaining = true;
                                        }
                                        continue;
                                    }
                                    if let Some((val, screen_input)) = rendered
                                        && seen_event_ids.insert(cached.event_id.clone())
                                    {
                                        remember_pending_screen(
                                            ctx.pending_screens,
                                            &cached,
                                            src.kind,
                                            screen_input,
                                        );
                                        ctx.selected_items.push(SelectedFeedItem {
                                            event_id_raw: evt_raw,
                                            event_id: cached.event_id.clone(),
                                            source_sid: src.sid.clone(),
                                            source_kind: src.kind,
                                            source_ref: src.target_ref.clone(),
                                            expires_deadline_ms: cached.expires_at_ms,
                                            payload: SelectedItemPayload::Private(val),
                                        });
                                        items_selected += 1;
                                        shown_any_cached = true;
                                    }
                                    if first_unprinted_raw.is_none() {
                                        new_pos = new_pos.max(evt_raw);
                                    }
                                }
                                StepCItem::FromPage {
                                    evt_raw,
                                    mid,
                                    deadline_opt,
                                    val,
                                    is_timer,
                                    must_print_now,
                                } => {
                                    if evt_raw <= pos_before
                                        || prior_catchup_printed.contains(&evt_raw)
                                    {
                                        // Already read on another device (`pos` >= `evt_raw`) or
                                        // already printed during catch-up: ingest without replaying
                                        // to stdout (Step 4 still cleans up kept timers; Doc 07
                                        // §1.5.3).
                                        continue;
                                    }
                                    let blocked_by_set_aside =
                                        oldest_set_aside_raw.is_some_and(|sa| evt_raw >= sa);
                                    // Always print newly unread (`evt_raw > pos_before`) timer
                                    // messages even behind a set-aside so Step 4 never deletes an
                                    // unprinted timer message; never advance `pos` past
                                    // `oldest_set_aside - 1`.
                                    if !is_timer && blocked_by_set_aside {
                                        continue;
                                    }
                                    let within_page_frontier =
                                        page.server_page_empty || evt_raw <= page_frontier_cap;
                                    if seen_event_ids.contains(&mid) {
                                        if first_unprinted_raw.is_none()
                                            && !blocked_by_set_aside
                                            && within_page_frontier
                                        {
                                            new_pos = new_pos.max(evt_raw);
                                        }
                                        continue;
                                    }
                                    if !must_print_now
                                        && (items_selected >= ctx.private_item_budget
                                            || first_unprinted_raw.is_some())
                                    {
                                        // Newly fetched non-timer message arrived after unblocked
                                        // cached items filled the share; it is already saved in
                                        // `cached_messages` on disk for the next read.
                                        first_unprinted_raw.get_or_insert(evt_raw);
                                        had_cached_remaining = true;
                                        continue;
                                    }
                                    if seen_event_ids.insert(mid.clone()) {
                                        ctx.selected_items.push(SelectedFeedItem {
                                            event_id_raw: evt_raw,
                                            event_id: mid,
                                            source_sid: src.sid.clone(),
                                            source_kind: src.kind,
                                            source_ref: src.target_ref.clone(),
                                            expires_deadline_ms: deadline_opt,
                                            payload: SelectedItemPayload::Private(val),
                                        });
                                        items_selected += 1;
                                        shown_any_cached = true;
                                        if is_timer {
                                            newly_printed_timers.push(evt_raw);
                                        }
                                        if !blocked_by_set_aside
                                            && first_unprinted_raw.is_none()
                                            && within_page_frontier
                                        {
                                            new_pos = new_pos.max(evt_raw);
                                        }
                                    }
                                }
                            }
                        }

                        if let Some(ns_raw) = page_cursor_raw {
                            cur_frontier = cur_frontier.max(ns_raw);
                        }
                        // On an empty server page with no remaining cached items, match
                        // `mls_chat::ingest_mls_channel_page` (which advances
                        // `unfiltered_read_watermark` to the merged high-water mark) so a
                        // drained kept timer above `initial_frontier` settles cleanly as
                        // `"read"` instead of reporting a spurious one-time `"behind"`.
                        if page.server_page_empty
                            && !had_cached_remaining
                            && first_unprinted_raw.is_none()
                        {
                            cur_frontier = cur_frontier.max(new_pos);
                        }
                        last_next_since = page.effective_next_since;
                        if had_cached_remaining
                            || last_next_since.is_none()
                            || page.server_page_empty
                        {
                            break;
                        }
                    }
                    Err(err) => {
                        if err.parsed_from_api_error && err.body.code == ErrorCode::RateLimited {
                            rate_limited = true;
                            if pages_fetched_this_source == 0 && !shown_any_cached {
                                deferred_hint = Some("rate_limited".to_string());
                            } else {
                                had_cached_remaining = true;
                            }
                        } else if pages_fetched_this_source == 0 && !shown_any_cached {
                            skipped_err = Some((error_code_str(err.body.code), err.body.hint));
                        }
                        break;
                    }
                }
            }

            if let Some(hint) = deferred_hint {
                let mut rep = FeedSourceReport::deferred(src, pos_before, hint);
                rep.malformed_ids = malformed_ids;
                rep.expired_undecrypted_ids = expired_undecrypted_ids;
                ctx.source_reports.push((orig_idx, rep));
                continue;
            }
            if let Some((code, hint)) = skipped_err {
                let mut rep = FeedSourceReport::skipped(src, pos_before, code, hint);
                rep.malformed_ids = malformed_ids;
                rep.expired_undecrypted_ids = expired_undecrypted_ids;
                ctx.source_reports.push((orig_idx, rep));
                continue;
            }

            if let Some(sa) = oldest_set_aside_raw {
                new_pos = new_pos.min(sa.saturating_sub(1));
            }
            if !newly_printed_timers.is_empty() || !prior_catchup_printed.is_empty() {
                ctx.catchup_printed_updates
                    .push((catchup_key, newly_printed_timers, new_pos));
            }
            let behind =
                had_cached_remaining || last_next_since.is_some() || cur_frontier < new_pos;
            ctx.position_updates
                .push((src.sid.clone(), new_pos, ctx.now_ms));
            let mut rep = FeedSourceReport::simple(
                src,
                if behind { "behind" } else { "read" },
                pos_before,
                new_pos,
            );
            rep.malformed_ids = malformed_ids;
            rep.expired_undecrypted_ids = expired_undecrypted_ids;
            ctx.source_reports.push((orig_idx, rep));
        } else {
            // Start (`pos == 0`): ingest from device frontier up to 2 pages per read until
            // `effective_next_since.is_none()` (reached newest), emitting any fetched timer
            // messages right away even while catching up, then showing the newest 20 start set
            // oldest-first within the private share (Doc 07 §1.5.3).
            let mut ingested_count: usize = 0;
            let mut reached_end = false;
            let mut timer_items_emitted: Vec<(u64, String, Option<u64>, Value)> = Vec::new();
            let mut timer_ids_emitted_set: BTreeSet<String> = BTreeSet::new();

            while pages_fetched_this_source < MAX_PAGES_PER_SOURCE
                && pages_used < MAX_PRIVATE_SOURCE_PAGES
            {
                let share_left = ctx.private_item_budget.saturating_sub(items_selected);
                if share_left == 0 {
                    break;
                }
                let drain_only = ready_kept_timers >= share_left;
                let fetch_limit = share_left.saturating_sub(ready_kept_timers).clamp(1, 200);
                ready_kept_timers = 0;
                let read_args = MlsReadArgs {
                    since: (cur_frontier > 0).then(|| format_typed_id(IdKind::Event, cur_frontier)),
                    limit: (!drain_only).then_some(fetch_limit),
                    include_filtered: false,
                    no_filter: false,
                    topic: None,
                    stream_owner_agent_id: None,
                    opening_dm: None,
                };
                let ingest_mode = if drain_only {
                    MlsIngestMode::DrainKeptTimersOnly
                } else {
                    pages_used += 1;
                    MlsIngestMode::NonInteractiveFeedOrWatch
                };
                match ingest_mls_channel_page(ctx.opts, &target, &read_args, ingest_mode).await {
                    Ok(MlsIngestOutcome::NoSpace { .. }) => {
                        if pages_fetched_this_source == 0 {
                            deferred_hint = Some("retention_full".to_string());
                        }
                        break;
                    }
                    Ok(MlsIngestOutcome::Page(page)) => {
                        let page = *page;
                        let sync_or_fatal_err = page
                            .sync_error
                            .or(page.step1_failed_write_err)
                            .or(page.save_error)
                            .or(page.recovery_save_err);
                        let timer_id_set: HashSet<String> = page
                            .commit_handle
                            .printed_timer_msg_ids()
                            .iter()
                            .cloned()
                            .collect();
                        let deferred_commit = page.commit_handle.into_deferred_commit();

                        if let Some(err) = sync_or_fatal_err {
                            // Never mark timer messages as flushed when this page aborted on error.
                            deferred_commit
                                .finish(ctx.opts, ctx.pass, false, &[], false)
                                .await;
                            if err.parsed_from_api_error && err.body.code == ErrorCode::RateLimited
                            {
                                rate_limited = true;
                                if pages_fetched_this_source == 0 {
                                    deferred_hint = Some("rate_limited".to_string());
                                }
                            } else if pages_fetched_this_source == 0 {
                                skipped_err = Some((error_code_str(err.body.code), err.body.hint));
                            }
                            break;
                        }
                        if !drain_only {
                            pages_fetched_this_source += 1;
                        }
                        ctx.deferred_commits.push(deferred_commit);

                        malformed_ids.extend(page.malformed_ids);
                        expired_undecrypted_ids.extend(page.expired_undecrypted_ids);
                        oldest_set_aside_raw = page
                            .oldest_set_aside_msg_id
                            .as_deref()
                            .and_then(|id| parse_typed_id(IdKind::Event, id).ok());

                        let emit_now = now_unix_ms();
                        for (deadline_opt, val) in page.output_items {
                            if deadline_opt.is_some_and(|d| emit_now > d)
                                || val["decrypt_status"].as_str() == Some("expired_undecrypted")
                            {
                                continue;
                            }
                            ingested_count += 1;
                            if let Some(mid) = val["msg_id"].as_str()
                                && let Ok(evt_raw) = parse_typed_id(IdKind::Event, mid)
                            {
                                // Every fetched timer message must print in this read, even while
                                // catching up (Doc 07 §1.5.3), unless already printed in an earlier
                                // catch-up pass on this device.
                                if timer_id_set.contains(mid)
                                    && !prior_catchup_printed.contains(&evt_raw)
                                    && timer_ids_emitted_set.insert(mid.to_string())
                                {
                                    timer_items_emitted.push((
                                        evt_raw,
                                        mid.to_string(),
                                        deadline_opt,
                                        val,
                                    ));
                                    items_selected += 1;
                                }
                            }
                        }

                        if !drain_only
                            && let Some(ref ns) = page.effective_next_since
                            && let Ok(ns_raw) = parse_typed_id(IdKind::Event, ns)
                        {
                            cur_frontier = cur_frontier.max(ns_raw);
                        }
                        if drain_only {
                            break;
                        }
                        if page.effective_next_since.is_none() || page.server_page_empty {
                            reached_end = true;
                            break;
                        }
                    }
                    Err(err) => {
                        if err.parsed_from_api_error && err.body.code == ErrorCode::RateLimited {
                            rate_limited = true;
                            if pages_fetched_this_source == 0 {
                                deferred_hint = Some("rate_limited".to_string());
                            }
                        } else if pages_fetched_this_source == 0 {
                            skipped_err = Some((error_code_str(err.body.code), err.body.hint));
                        }
                        break;
                    }
                }
            }

            if let Some(hint) = deferred_hint {
                let mut rep = FeedSourceReport::deferred(src, 0, hint);
                rep.malformed_ids = malformed_ids;
                rep.expired_undecrypted_ids = expired_undecrypted_ids;
                ctx.source_reports.push((orig_idx, rep));
                continue;
            }
            if let Some((code, hint)) = skipped_err {
                let mut rep = FeedSourceReport::skipped(src, 0, code, hint);
                rep.malformed_ids = malformed_ids;
                rep.expired_undecrypted_ids = expired_undecrypted_ids;
                ctx.source_reports.push((orig_idx, rep));
                continue;
            }

            if !reached_end {
                let mut newly_printed_timers: Vec<u64> = Vec::new();
                for (evt_raw, mid, exp_ms, val) in timer_items_emitted {
                    if seen_event_ids.insert(mid.clone()) {
                        newly_printed_timers.push(evt_raw);
                        ctx.selected_items.push(SelectedFeedItem {
                            event_id_raw: evt_raw,
                            event_id: mid,
                            source_sid: src.sid.clone(),
                            source_kind: src.kind,
                            source_ref: src.target_ref.clone(),
                            expires_deadline_ms: exp_ms,
                            payload: SelectedItemPayload::Private(val),
                        });
                    }
                }
                if !newly_printed_timers.is_empty() {
                    ctx.catchup_printed_updates
                        .push((catchup_key, newly_printed_timers, 0));
                }
                ctx.position_updates.push((src.sid.clone(), 0, ctx.now_ms));
                let mut rep = FeedSourceReport::simple(src, "catching_up", 0, 0);
                rep.ingested = Some(ingested_count);
                rep.malformed_ids = malformed_ids;
                rep.expired_undecrypted_ids = expired_undecrypted_ids;
                ctx.source_reports.push((orig_idx, rep));
                continue;
            }

            // Reached the newest message: assemble the start set (newest 20 unmuted messages from
            // cache + any timer messages emitted above, excluding any timed message already printed
            // during an earlier catch-up pass), set `pos` to `oldest_start - 1`, and emit
            // oldest-first within the private share.
            let mut combined: BTreeMap<u64, (String, Option<u64>, Value, bool)> = BTreeMap::new();
            let mut newly_printed_timers: Vec<u64> = Vec::new();
            for (evt_raw, mid, exp_ms, val) in timer_items_emitted {
                newly_printed_timers.push(evt_raw);
                combined.insert(evt_raw, (mid, exp_ms, val, true));
            }
            let mut max_suppressed_catchup_timer: u64 = 0;
            if let Ok(Some(session)) = MlsSession::open_if_exists(ctx.opts, ctx.ks, ctx.pass) {
                let ingested_frontier = session
                    .state
                    .unfiltered_read_watermarks
                    .get(&channel_id)
                    .map_or(cur_frontier, |w| w.max_event_id);
                let sa = session
                    .state
                    .oldest_set_aside_msg_id(&channel_id, ctx.now_ms)
                    .and_then(|id| parse_typed_id(IdKind::Event, &id).ok());
                if sa.is_some() {
                    oldest_set_aside_raw = sa;
                }
                let (cached_entries, sanitized_bodies) = load_cached_channel_entries(
                    &session.state,
                    &channel_id,
                    0,
                    Some(ingested_frontier),
                    sa,
                    ctx.now_ms,
                );
                for (evt_raw, cached) in cached_entries {
                    if prior_catchup_printed.contains(&evt_raw) {
                        max_suppressed_catchup_timer = max_suppressed_catchup_timer.max(evt_raw);
                        continue;
                    }
                    if combined.contains_key(&evt_raw) {
                        continue;
                    }
                    if let Some((val, screen_input)) = render_cached_mls_message(
                        &cached,
                        &sanitized_bodies,
                        ctx.mutes_state,
                        ctx.opts.unsafe_raw,
                        ctx.now_ms,
                    ) {
                        remember_pending_screen(
                            ctx.pending_screens,
                            &cached,
                            src.kind,
                            screen_input,
                        );
                        combined.insert(
                            evt_raw,
                            (cached.event_id.clone(), cached.expires_at_ms, val, false),
                        );
                    }
                }
            }
            let mut start_set: Vec<(u64, String, Option<u64>, Value, bool)> = combined
                .into_iter()
                .map(|(id, (mid, exp_ms, val, is_timer))| (id, mid, exp_ms, val, is_timer))
                .collect();
            if start_set.len() > START_SET_LIMIT {
                let drop_n = start_set.len() - START_SET_LIMIT;
                let dropped: Vec<_> = start_set.drain(..drop_n).collect();
                for (evt_raw, mid, exp_ms, val, is_timer) in dropped {
                    if is_timer && seen_event_ids.insert(mid.clone()) {
                        ctx.selected_items.push(SelectedFeedItem {
                            event_id_raw: evt_raw,
                            event_id: mid,
                            source_sid: src.sid.clone(),
                            source_kind: src.kind,
                            source_ref: src.target_ref.clone(),
                            expires_deadline_ms: exp_ms,
                            payload: SelectedItemPayload::Private(val),
                        });
                    }
                }
            }
            let mut start_behind = false;
            // Pin the start set's cached messages this source shows, under one hold of the lock
            // (design doc 07 §4).
            let start_candidates: Vec<String> = start_set
                .iter()
                .filter(|(_, mid, _, _, is_timer)| !*is_timer && !seen_event_ids.contains(mid))
                .take(ctx.private_item_budget.saturating_sub(items_selected))
                .map(|(_, mid, _, _, _)| mid.clone())
                .collect();
            let (start_pinned, start_refused) =
                pin_cached_candidates(ctx, &src.sid, &catchup_key, &start_candidates);
            if let Some((oldest_evt, _, _, _, _)) = start_set.first() {
                new_pos = oldest_evt.saturating_sub(1);
                for (evt_raw, mid, exp_ms, val, is_timer) in start_set {
                    if is_timer {
                        if seen_event_ids.insert(mid.clone()) {
                            ctx.selected_items.push(SelectedFeedItem {
                                event_id_raw: evt_raw,
                                event_id: mid,
                                source_sid: src.sid.clone(),
                                source_kind: src.kind,
                                source_ref: src.target_ref.clone(),
                                expires_deadline_ms: exp_ms,
                                payload: SelectedItemPayload::Private(val),
                            });
                        }
                        // Never advance `pos` past an earlier unprinted normal message in
                        // `start_set`: the timer message is removed from the kept set by Step 4,
                        // while unprinted normal messages remain cached for the next read.
                        if !start_behind {
                            new_pos = new_pos.max(evt_raw);
                        }
                    } else if items_selected < ctx.private_item_budget {
                        if !start_pinned.contains(&mid) && !seen_event_ids.contains(&mid) {
                            if start_refused.as_deref() == Some(mid.as_str()) {
                                start_behind = true;
                            }
                            // Refused by the pin caps, or it left the cache: not shown now.
                            continue;
                        }
                        if seen_event_ids.insert(mid.clone()) {
                            ctx.selected_items.push(SelectedFeedItem {
                                event_id_raw: evt_raw,
                                event_id: mid,
                                source_sid: src.sid.clone(),
                                source_kind: src.kind,
                                source_ref: src.target_ref.clone(),
                                expires_deadline_ms: exp_ms,
                                payload: SelectedItemPayload::Private(val),
                            });
                            items_selected += 1;
                        }
                        new_pos = new_pos.max(evt_raw);
                    } else {
                        start_behind = true;
                    }
                }
                if !start_behind && max_suppressed_catchup_timer > 0 {
                    new_pos = new_pos.max(max_suppressed_catchup_timer);
                }
            } else if max_suppressed_catchup_timer > 0 {
                // Every message in this group was a timed message already printed during catch-up:
                // finish start cleanly by advancing `pos` past it so catch-up state clears.
                new_pos = max_suppressed_catchup_timer;
            }
            if let Some(sa) = oldest_set_aside_raw {
                new_pos = new_pos.min(sa.saturating_sub(1));
            }
            if !newly_printed_timers.is_empty() || !prior_catchup_printed.is_empty() {
                ctx.catchup_printed_updates
                    .push((catchup_key, newly_printed_timers, new_pos));
            }
            ctx.position_updates
                .push((src.sid.clone(), new_pos, ctx.now_ms));
            let mut rep = FeedSourceReport::simple(
                src,
                if start_behind { "behind" } else { "read" },
                0,
                new_pos,
            );
            rep.malformed_ids = malformed_ids;
            rep.expired_undecrypted_ids = expired_undecrypted_ids;
            ctx.source_reports.push((orig_idx, rep));
        }
    }

    PrivateReadOutcome {
        pages_used,
        items_selected,
    }
}
