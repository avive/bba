//! Private (`group` and `dm`) source ingestion for `hgy feed read` (Design Doc 07 §1.5.3).

use super::{
    FeedSourceReport, MAX_PAGES_PER_SOURCE, MAX_PRIVATE_SOURCE_PAGES, START_SET_LIMIT,
    SelectedFeedItem, SelectedItemPayload, error_code_str,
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
    pub(super) mutes_state: &'a PersonalMutesStateV1,
    pub(super) now_ms: u64,
    pub(super) peek: bool,
    pub(super) private_item_budget: usize,
    pub(super) selected_items: &'a mut Vec<SelectedFeedItem>,
    pub(super) source_reports: &'a mut Vec<(usize, FeedSourceReport)>,
    pub(super) position_updates: &'a mut Vec<(String, u64, u64)>,
    pub(super) deferred_commits: &'a mut Vec<DeferredMlsReadCommit>,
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
) -> Option<Value> {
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
    match rendered.rendered {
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
            schema_sanitized,
            fenced_notice,
        } => Some(json!({
            "msg_id": cached.event_id,
            "sender_agent_id": cached.sender_agent_id,
            "mls_epoch": cached.mls_epoch,
            "created_at_ms": cached.created_at_ms,
            "unsupported_schema": schema_sanitized,
            "body": fenced_notice,
        })),
        RenderedMlsPayload::Reaction { .. } => None,
    }
}

/// Collect non-expired cached messages for `channel_id` strictly above `min_exclusive_pos` (and
/// optionally strictly below `max_exclusive_bound`), sorted ascending by `evt_` ID, along with a
/// sanitized-body lookup map for `reply_to.excerpt` verification.
fn load_cached_channel_entries(
    state: &crate::mls_state::LocalMlsStateV2,
    channel_id: &str,
    min_exclusive_pos: u64,
    max_exclusive_bound: Option<u64>,
    now_ms: u64,
) -> (Vec<(u64, CachedMlsMessage)>, BTreeMap<String, String>) {
    let mut sanitized_bodies = BTreeMap::new();
    let mut entries = Vec::new();
    for cached in state.cached_messages.values() {
        if cached.channel_id != channel_id {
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
        if max_exclusive_bound.is_some_and(|bound| evt_raw >= bound) {
            continue;
        }
        entries.push((evt_raw, cached.clone()));
    }
    entries.sort_by_key(|(id, _)| *id);
    (entries, sanitized_bodies)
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
                let (mut entries, sanitized_bodies) = load_cached_channel_entries(
                    &session.state,
                    chn_id,
                    pos_before,
                    None,
                    ctx.now_ms,
                );
                let mut rendered_candidates: Vec<(u64, String, Value)> = Vec::new();
                for (evt_raw, cached) in entries.drain(..) {
                    if let Some(val) = render_cached_mls_message(
                        &cached,
                        &sanitized_bodies,
                        ctx.mutes_state,
                        ctx.opts.unsafe_raw,
                        ctx.now_ms,
                    ) {
                        rendered_candidates.push((evt_raw, cached.event_id.clone(), val));
                    }
                }
                if pos_before == 0 && rendered_candidates.len() > START_SET_LIMIT {
                    let drop_n = rendered_candidates.len() - START_SET_LIMIT;
                    rendered_candidates.drain(..drop_n);
                }
                for (evt_raw, evt_id, val) in rendered_candidates {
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

        let (initial_frontier, mut oldest_set_aside_raw, cached_before_fetch, cached_bodies_before) =
            match MlsSession::open_if_exists(ctx.opts, ctx.ks, ctx.pass) {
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
                    let (entries, bodies) = if pos_before > 0 {
                        load_cached_channel_entries(
                            &session.state,
                            &channel_id,
                            pos_before,
                            sa,
                            ctx.now_ms,
                        )
                    } else {
                        (Vec::new(), BTreeMap::new())
                    };
                    (f, sa, entries, bodies)
                }
                Ok(None) => (0, None, Vec::new(), BTreeMap::new()),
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
        let mut malformed_ids: Vec<String> = Vec::new();
        let mut expired_undecrypted_ids: Vec<String> = Vec::new();
        let mut deferred_hint: Option<String> = None;
        let mut skipped_err: Option<(String, Option<String>)> = None;
        let mut pages_fetched_this_source: usize = 0;

        if pos_before > 0 {
            let mut had_cached_remaining = false;
            let mut last_next_since: Option<String> = None;
            let mut shown_any_cached = false;

            // After start: show cached messages above `pos` FIRST without any HTTP request.
            for (idx_c, (evt_raw, cached)) in cached_before_fetch.iter().enumerate() {
                if items_selected >= ctx.private_item_budget {
                    had_cached_remaining = true;
                    break;
                }
                if let Some(val) = render_cached_mls_message(
                    cached,
                    &cached_bodies_before,
                    ctx.mutes_state,
                    ctx.opts.unsafe_raw,
                    ctx.now_ms,
                ) && seen_event_ids.insert(cached.event_id.clone())
                {
                    ctx.selected_items.push(SelectedFeedItem {
                        event_id_raw: *evt_raw,
                        event_id: cached.event_id.clone(),
                        source_sid: src.sid.clone(),
                        source_kind: src.kind,
                        source_ref: src.target_ref.clone(),
                        payload: SelectedItemPayload::Private(val),
                    });
                    items_selected += 1;
                    shown_any_cached = true;
                }
                new_pos = new_pos.max(*evt_raw);
                if idx_c + 1 < cached_before_fetch.len()
                    && items_selected >= ctx.private_item_budget
                {
                    had_cached_remaining = true;
                    break;
                }
            }

            // With share remaining, fetch up to 2 pages from this device's frontier.
            while items_selected < ctx.private_item_budget
                && pages_fetched_this_source < MAX_PAGES_PER_SOURCE
                && pages_used < MAX_PRIVATE_SOURCE_PAGES
            {
                let share_left = ctx.private_item_budget.saturating_sub(items_selected);
                let read_args = MlsReadArgs {
                    since: (cur_frontier > 0).then(|| format_typed_id(IdKind::Event, cur_frontier)),
                    limit: Some(share_left.clamp(1, 200)),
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
                        let page = *page;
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
                        let deferred_commit = page.commit_handle.into_deferred_commit();

                        if let Some(err) = sync_or_fatal_err {
                            // Never mark timer messages as flushed when this page aborted on error.
                            deferred_commit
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
                            let Some(mid) = val["msg_id"].as_str() else {
                                continue;
                            };
                            let Ok(evt_raw) = parse_typed_id(IdKind::Event, mid) else {
                                continue;
                            };
                            cur_frontier = cur_frontier.max(evt_raw);
                            let is_timer = timer_id_set.contains(mid);
                            let blocked_by_set_aside =
                                oldest_set_aside_raw.is_some_and(|sa| evt_raw >= sa);
                            // Always print fetched timer messages so Step 4 never deletes an
                            // unprinted burn-on-read message; never advance `pos` past a set-aside.
                            if !is_timer && (evt_raw <= pos_before || blocked_by_set_aside) {
                                continue;
                            }
                            if seen_event_ids.insert(mid.to_string()) {
                                ctx.selected_items.push(SelectedFeedItem {
                                    event_id_raw: evt_raw,
                                    event_id: mid.to_string(),
                                    source_sid: src.sid.clone(),
                                    source_kind: src.kind,
                                    source_ref: src.target_ref.clone(),
                                    payload: SelectedItemPayload::Private(val),
                                });
                                items_selected += 1;
                                if evt_raw > pos_before && !blocked_by_set_aside {
                                    new_pos = new_pos.max(evt_raw);
                                }
                            }
                        }

                        if let Some(ref ns) = page.effective_next_since
                            && let Ok(ns_raw) = parse_typed_id(IdKind::Event, ns)
                        {
                            cur_frontier = cur_frontier.max(ns_raw);
                        }
                        last_next_since = page.effective_next_since;
                        if last_next_since.is_none() || page.server_page_empty {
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
            let mut timer_items_emitted: Vec<(u64, String, Value)> = Vec::new();
            let mut timer_ids_emitted_set: BTreeSet<String> = BTreeSet::new();

            while pages_fetched_this_source < MAX_PAGES_PER_SOURCE
                && pages_used < MAX_PRIVATE_SOURCE_PAGES
            {
                let share_left = ctx.private_item_budget.saturating_sub(items_selected);
                if share_left == 0 {
                    break;
                }
                let read_args = MlsReadArgs {
                    since: (cur_frontier > 0).then(|| format_typed_id(IdKind::Event, cur_frontier)),
                    limit: Some(share_left.clamp(1, 200)),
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
                        if pages_fetched_this_source == 0 {
                            deferred_hint = Some("retention_full".to_string());
                        }
                        break;
                    }
                    Ok(MlsIngestOutcome::Page(page)) => {
                        let page = *page;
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
                        let deferred_commit = page.commit_handle.into_deferred_commit();

                        if let Some(err) = sync_or_fatal_err {
                            // Never mark timer messages as flushed when this page aborted on error.
                            deferred_commit
                                .finish(ctx.opts, ctx.pass, false, &[], false)
                                .await;
                            if err.parsed_from_api_error && err.body.code == ErrorCode::RateLimited
                            {
                                rate_limited = true;
                                if pages_fetched_this_source == 1 {
                                    deferred_hint = Some("rate_limited".to_string());
                                }
                            } else if pages_fetched_this_source == 1 {
                                skipped_err = Some((error_code_str(err.body.code), err.body.hint));
                            }
                            break;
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
                                cur_frontier = cur_frontier.max(evt_raw);
                                // Every fetched timer message must print in this read, even while
                                // catching up (Doc 07 §1.5.3).
                                if timer_id_set.contains(mid)
                                    && timer_ids_emitted_set.insert(mid.to_string())
                                {
                                    timer_items_emitted.push((evt_raw, mid.to_string(), val));
                                    items_selected += 1;
                                }
                            }
                        }

                        if let Some(ref ns) = page.effective_next_since
                            && let Ok(ns_raw) = parse_typed_id(IdKind::Event, ns)
                        {
                            cur_frontier = cur_frontier.max(ns_raw);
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
                for (evt_raw, mid, val) in timer_items_emitted {
                    if seen_event_ids.insert(mid.clone()) {
                        ctx.selected_items.push(SelectedFeedItem {
                            event_id_raw: evt_raw,
                            event_id: mid,
                            source_sid: src.sid.clone(),
                            source_kind: src.kind,
                            source_ref: src.target_ref.clone(),
                            payload: SelectedItemPayload::Private(val),
                        });
                    }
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
            // cache + any timer messages emitted above), set `pos` to `oldest_start - 1`, and emit
            // oldest-first within the private share.
            let mut combined: BTreeMap<u64, (String, Value, bool)> = BTreeMap::new();
            for (evt_raw, mid, val) in timer_items_emitted {
                combined.insert(evt_raw, (mid, val, true));
            }
            if let Ok(Some(session)) = MlsSession::open_if_exists(ctx.opts, ctx.ks, ctx.pass) {
                let sa = session
                    .state
                    .oldest_set_aside_msg_id(&channel_id, ctx.now_ms)
                    .and_then(|id| parse_typed_id(IdKind::Event, &id).ok());
                if sa.is_some() {
                    oldest_set_aside_raw = sa;
                }
                let (cached_entries, sanitized_bodies) =
                    load_cached_channel_entries(&session.state, &channel_id, 0, sa, ctx.now_ms);
                for (evt_raw, cached) in cached_entries {
                    if combined.contains_key(&evt_raw) {
                        continue;
                    }
                    if let Some(val) = render_cached_mls_message(
                        &cached,
                        &sanitized_bodies,
                        ctx.mutes_state,
                        ctx.opts.unsafe_raw,
                        ctx.now_ms,
                    ) {
                        combined.insert(evt_raw, (cached.event_id.clone(), val, false));
                    }
                }
            }
            let mut start_set: Vec<(u64, String, Value, bool)> = combined
                .into_iter()
                .map(|(id, (mid, val, is_timer))| (id, mid, val, is_timer))
                .collect();
            if start_set.len() > START_SET_LIMIT {
                let drop_n = start_set.len() - START_SET_LIMIT;
                let dropped: Vec<_> = start_set.drain(..drop_n).collect();
                for (evt_raw, mid, val, is_timer) in dropped {
                    if is_timer && seen_event_ids.insert(mid.clone()) {
                        ctx.selected_items.push(SelectedFeedItem {
                            event_id_raw: evt_raw,
                            event_id: mid,
                            source_sid: src.sid.clone(),
                            source_kind: src.kind,
                            source_ref: src.target_ref.clone(),
                            payload: SelectedItemPayload::Private(val),
                        });
                    }
                }
            }
            let mut start_behind = false;
            if let Some((oldest_evt, _, _, _)) = start_set.first() {
                new_pos = oldest_evt.saturating_sub(1);
                for (evt_raw, mid, val, is_timer) in start_set {
                    if is_timer {
                        if seen_event_ids.insert(mid.clone()) {
                            ctx.selected_items.push(SelectedFeedItem {
                                event_id_raw: evt_raw,
                                event_id: mid,
                                source_sid: src.sid.clone(),
                                source_kind: src.kind,
                                source_ref: src.target_ref.clone(),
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
                        if seen_event_ids.insert(mid.clone()) {
                            ctx.selected_items.push(SelectedFeedItem {
                                event_id_raw: evt_raw,
                                event_id: mid,
                                source_sid: src.sid.clone(),
                                source_kind: src.kind,
                                source_ref: src.target_ref.clone(),
                                payload: SelectedItemPayload::Private(val),
                            });
                            items_selected += 1;
                        }
                        new_pos = new_pos.max(evt_raw);
                    } else {
                        start_behind = true;
                    }
                }
            }
            if let Some(sa) = oldest_set_aside_raw {
                new_pos = new_pos.min(sa.saturating_sub(1));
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
