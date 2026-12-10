//! Client-side encrypted DM archive/mute preferences (`bba dm archive|unarchive|mute|unmute`,
//! persisted strictly inside `living_docs/pst:<agent_id>:mutes`) and sender-scheduled PQ-MLS 1:1
//! DM messages (`bba dm schedule|scheduled|cancel-scheduled`).

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_dm::resolve_active_dm_target;
use crate::cmd_mutes::mutate_mutes_state;
use crate::hooks_runtime::now_unix_ms;
use crate::keystore::load_keystore;
use crate::mls_chat::{MlsChatTarget, MlsSendArgs, parse_quote_source_kind};
use crate::mls_payload_codec::{
    OutboundMlsMessageInput, OutboundMlsQuoteInput, OutboundMlsReplyInput,
    mls_payload_pre_send_hook_fields, prepare_outbound_mls_message,
};
use crate::mls_sync::{MAX_MLS_CONFLICT_RETRIES, MlsSession, fresh_v2_nonce};
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, keystore_err, next_parse,
    next_str, parse_arg_err, require_passphrase,
};
use bba_crypto::{
    DmScheduleCancelV2SignInput, DmScheduleV2SignInput, canonical_dm_schedule_cancel_v2_bytes,
    canonical_dm_schedule_v2_bytes,
};
use bba_proto::{
    CancelScheduledDmRequestDto, CancelScheduledDmResponseDto, CipherSuiteId, DmArchiveEntry,
    DmMuteEntry, ErrorCode, IdKind, MAX_DM_PREFS, ScheduleDmMessageRequestDto, ScheduledDmViewDto,
    WIRE_PROTOCOL_VERSION_V2, b64_encode, parse_mute_duration_ms, parse_typed_id,
};
use lexopt::prelude::*;
use serde_json::json;

pub(crate) async fn cmd_dm_archive(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut dm_id: Option<String> = None;
    let mut stay_archived = false;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("dm") | Long("id") => dm_id = Some(next_str(parser)?),
            Long("stay-archived") => stay_archived = true,
            Value(v) if dm_id.is_none() => dm_id = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to dm archive: {other:?}"
                )));
            }
        }
    }
    let dm_id =
        dm_id.ok_or_else(|| bad_input("usage: bba dm archive <dm_id> [--stay-archived]"))?;
    parse_typed_id(IdKind::Dm, &dm_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);

    let unarchive_on_new_message = !stay_archived;
    let (_state, version) =
        mutate_mutes_state(&client, &mut ks, &opts.keystore_path, pass, |s, now| {
            if !s.archived_dms.contains_key(&dm_id) && s.archived_dms.len() >= MAX_DM_PREFS {
                return Err(CliError::local(
                    ErrorCode::InvalidInput,
                    format!("archived_dms limit reached ({MAX_DM_PREFS})"),
                ));
            }
            s.archived_dms.insert(
                dm_id.clone(),
                DmArchiveEntry {
                    archived_at_ms: now,
                    unarchive_on_new_message,
                },
            );
            Ok(())
        })
        .await?;

    if opts.json_output {
        println!(
            "{}",
            json!({
                "archived": true,
                "dm_id": dm_id,
                "unarchive_on_new_message": unarchive_on_new_message,
                "version": version,
            })
        );
    } else {
        println!(
            "Archived DM {dm_id} (unarchive_on_new_message={unarchive_on_new_message}, state v{version})"
        );
    }
    Ok(())
}

pub(crate) async fn cmd_dm_unarchive(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut dm_id: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("dm") | Long("id") => dm_id = Some(next_str(parser)?),
            Value(v) if dm_id.is_none() => dm_id = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to dm unarchive: {other:?}"
                )));
            }
        }
    }
    let dm_id = dm_id.ok_or_else(|| bad_input("usage: bba dm unarchive <dm_id>"))?;
    parse_typed_id(IdKind::Dm, &dm_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);

    let mut removed = false;
    let (_state, version) =
        mutate_mutes_state(&client, &mut ks, &opts.keystore_path, pass, |s, _| {
            removed = s.archived_dms.remove(&dm_id).is_some();
            Ok(())
        })
        .await?;

    if opts.json_output {
        println!(
            "{}",
            json!({
                "archived": false,
                "dm_id": dm_id,
                "removed": removed,
                "version": version,
            })
        );
    } else {
        println!("Unarchived DM {dm_id} (removed={removed}, state v{version})");
    }
    Ok(())
}

pub(crate) async fn cmd_dm_mute(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut dm_id: Option<String> = None;
    let mut duration_str = "forever".to_string();
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("dm") | Long("id") => dm_id = Some(next_str(parser)?),
            Long("duration") => duration_str = next_str(parser)?,
            Value(v) if dm_id.is_none() => dm_id = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to dm mute: {other:?}"
                )));
            }
        }
    }
    let dm_id = dm_id
        .ok_or_else(|| bad_input("usage: bba dm mute <dm_id> [--duration 24h|7d|30d|forever]"))?;
    parse_typed_id(IdKind::Dm, &dm_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let duration_ms = parse_mute_duration_ms(&duration_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidInput, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);

    let (_state, version) =
        mutate_mutes_state(&client, &mut ks, &opts.keystore_path, pass, |s, now| {
            if !s.muted_dms.contains_key(&dm_id) && s.muted_dms.len() >= MAX_DM_PREFS {
                return Err(CliError::local(
                    ErrorCode::InvalidInput,
                    format!("muted_dms limit reached ({MAX_DM_PREFS})"),
                ));
            }
            s.muted_dms.insert(
                dm_id.clone(),
                DmMuteEntry {
                    muted_at_ms: now,
                    expires_at_ms: duration_ms.map(|d| now.saturating_add(d)),
                },
            );
            Ok(())
        })
        .await?;

    if opts.json_output {
        println!(
            "{}",
            json!({
                "muted": true,
                "dm_id": dm_id,
                "duration": duration_str,
                "version": version,
            })
        );
    } else {
        println!("Muted DM {dm_id} ({duration_str}, state v{version})");
    }
    Ok(())
}

pub(crate) async fn cmd_dm_unmute(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut dm_id: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("dm") | Long("id") => dm_id = Some(next_str(parser)?),
            Value(v) if dm_id.is_none() => dm_id = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to dm unmute: {other:?}"
                )));
            }
        }
    }
    let dm_id = dm_id.ok_or_else(|| bad_input("usage: bba dm unmute <dm_id>"))?;
    parse_typed_id(IdKind::Dm, &dm_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);

    let mut removed = false;
    let (_state, version) =
        mutate_mutes_state(&client, &mut ks, &opts.keystore_path, pass, |s, _| {
            removed = s.muted_dms.remove(&dm_id).is_some();
            Ok(())
        })
        .await?;

    if opts.json_output {
        println!(
            "{}",
            json!({
                "muted": false,
                "dm_id": dm_id,
                "removed": removed,
                "version": version,
            })
        );
    } else {
        println!("Unmuted DM {dm_id} (removed={removed}, state v{version})");
    }
    Ok(())
}

pub(crate) async fn cmd_dm_schedule(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut dm_id: Option<String> = None;
    let mut deliver_at_ms: Option<u64> = None;
    let mut body: Option<String> = None;
    let mut reply_to: Option<String> = None;
    let mut reply_excerpt: Option<String> = None;
    let mut quote_kind: Option<String> = None;
    let mut quote_id: Option<String> = None;
    let mut quote_context_id: Option<String> = None;
    let mut quote_author: Option<String> = None;
    let mut quote_text: Option<String> = None;
    let mut forwarded = false;
    let mut expires_in_ms: Option<u64> = None;
    let mut delete_after_read_ms: Option<u64> = None;
    let mut silent = false;
    let mut idempotency_key: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("dm") => dm_id = Some(next_str(parser)?),
            Long("deliver-at") | Long("deliver-at-ms") => deliver_at_ms = Some(next_parse(parser)?),
            Long("body") => body = Some(next_str(parser)?),
            Long("reply-to") => reply_to = Some(next_str(parser)?),
            Long("reply-excerpt") => reply_excerpt = Some(next_str(parser)?),
            Long("quote-kind") => quote_kind = Some(next_str(parser)?),
            Long("quote-id") => quote_id = Some(next_str(parser)?),
            Long("quote-context-id") => quote_context_id = Some(next_str(parser)?),
            Long("quote-author") => quote_author = Some(next_str(parser)?),
            Long("quote-text") => quote_text = Some(next_str(parser)?),
            Long("forwarded") => forwarded = true,
            Long("expires-in-ms") => expires_in_ms = Some(next_parse(parser)?),
            Long("delete-after-read-ms") => delete_after_read_ms = Some(next_parse(parser)?),
            Long("silent") => silent = true,
            Long("idempotency-key") => idempotency_key = Some(next_str(parser)?),
            Value(v) if dm_id.is_none() => dm_id = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to dm schedule: {other:?}"
                )));
            }
        }
    }

    let dm_id = dm_id.ok_or_else(|| {
        bad_input("usage: bba dm schedule <dm_id> --deliver-at <unix_ms> --body <text> ...")
    })?;
    let dm_raw = parse_typed_id(IdKind::Dm, &dm_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let deliver_at_ms =
        deliver_at_ms.ok_or_else(|| bad_input("--deliver-at <unix_ms> required"))?;
    let body = body.ok_or_else(|| bad_input("--body <text> required"))?;

    let args = MlsSendArgs {
        body,
        reply_to,
        reply_excerpt,
        quote_kind,
        quote_id,
        quote_context_id,
        quote_author,
        quote_text,
        forwarded,
        expires_in_ms,
        delete_after_read_ms,
        silent,
        notify_agent_ids: Vec::new(),
        topic: None,
    };

    // Validate outbound payload (Stage-0 + local DLP exit 4!) BEFORE any network round-trip.
    let reply_input = match &args.reply_to {
        Some(mid) => Some(OutboundMlsReplyInput {
            msg_id: mid.clone(),
            excerpt: args.reply_excerpt.clone(),
        }),
        None => {
            if args.reply_excerpt.is_some() {
                return Err(bad_input("--reply-excerpt requires --reply-to <evt_id>"));
            }
            None
        }
    };
    let quote_input = if args.quote_kind.is_some()
        || args.quote_id.is_some()
        || args.quote_context_id.is_some()
        || args.quote_author.is_some()
        || args.quote_text.is_some()
        || args.forwarded
    {
        let kind_raw = args
            .quote_kind
            .as_deref()
            .ok_or_else(|| bad_input("--quote-kind required when quoting or forwarding"))?;
        let source_kind = parse_quote_source_kind(kind_raw)?;
        let quoted_text = args
            .quote_text
            .clone()
            .ok_or_else(|| bad_input("--quote-text required when quoting or forwarding"))?;
        Some(OutboundMlsQuoteInput {
            source_kind,
            source_id: args.quote_id.clone(),
            source_context_id: args.quote_context_id.clone(),
            author_agent_id: args.quote_author.clone(),
            quoted_text,
            forwarded: args.forwarded,
        })
    } else {
        None
    };
    let (payload, payload_bytes) = prepare_outbound_mls_message(&OutboundMlsMessageInput {
        body: args.body,
        reply_to: reply_input,
        quote: quote_input,
    })?;

    // Enforce owner `[pre_send]` hook strictly BEFORE encrypting or transmitting.
    crate::hooks_runtime::enforce_pre_send_hook(
        opts,
        "dm schedule",
        &dm_id,
        mls_payload_pre_send_hook_fields(&payload),
    )
    .await?;

    let target = resolve_active_dm_target(opts, &dm_id).await?;
    let MlsChatTarget::Dm {
        channel_id,
        peer_agent_id,
        ..
    } = target
    else {
        return Err(CliError::local(
            ErrorCode::InternalError,
            "unexpected non-DM target resolving active DM",
        ));
    };
    let peer_raw = parse_typed_id(IdKind::Agent, &peer_agent_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let self_agent_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;
    let self_agent_raw = parse_typed_id(IdKind::Agent, &self_agent_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let client = BbaHttpClient::new(&opts.server_url);
    let mut session = MlsSession::open(opts, &ks, pass)?;
    let (mut group, _sync_rep) = session
        .ensure_channel_group(
            &client,
            &mut ks,
            opts,
            pass,
            &channel_id,
            Some(&peer_agent_id),
            true,
            true,
        )
        .await?;

    if !MlsSession::group_has_agent_leaf(&group, peer_raw) {
        let _ = session
            .commit_add_agents(
                &client,
                &mut ks,
                opts,
                pass,
                &channel_id,
                std::slice::from_ref(&peer_agent_id),
                true,
            )
            .await?;
        group = session.load_channel_group(&channel_id)?.ok_or_else(|| {
            CliError::local(ErrorCode::InternalError, "missing DM group after peer add")
        })?;
        if !MlsSession::group_has_agent_leaf(&group, peer_raw) {
            return Err(CliError::local(
                ErrorCode::Conflict,
                "cannot schedule encrypted DM without a verified counterparty device leaf in the MLS group",
            ));
        }
    }

    let extra_headers: Vec<(&str, String)> = match idempotency_key {
        Some(k) => vec![("idempotency-key", k)],
        None => Vec::new(),
    };
    let header_refs: Vec<(&str, &str)> = extra_headers
        .iter()
        .map(|(k, v)| (*k, v.as_str()))
        .collect();
    let path = format!("/v1/dms/{}/scheduled", percent_encode(&dm_id));

    for attempt in 0..=MAX_MLS_CONFLICT_RETRIES {
        if !MlsSession::group_has_agent_leaf(&group, peer_raw) {
            return Err(CliError::local(
                ErrorCode::Conflict,
                "cannot schedule encrypted DM without a verified counterparty device leaf in the MLS group",
            ));
        }
        let cur_epoch = group.epoch().as_u64();
        let ct = session
            .mls
            .encrypt_application_bytes(&mut group, &payload_bytes)
            .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
        let ts = now_unix_ms();
        let nonce = fresh_v2_nonce()?;
        let sign_bytes = canonical_dm_schedule_v2_bytes(&DmScheduleV2SignInput {
            suite: CipherSuiteId::MlDsa87,
            agent_id: self_agent_raw,
            dm_id: dm_raw,
            mls_epoch: cur_epoch,
            msg_suite: CipherSuiteId::MlsPqCnsa2Level5,
            ciphertext: &ct,
            silent,
            expires_in_ms,
            delete_after_read_ms,
            deliver_at_ms,
            signed_at_ms: ts,
            client_nonce: &nonce,
        });
        let sig = ks
            .device_signer()
            .map_err(keystore_err)?
            .sign_bytes(&sign_bytes)
            .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

        let req = ScheduleDmMessageRequestDto {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            mls_epoch: cur_epoch,
            cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
            ciphertext_b64: b64_encode(&ct),
            silent,
            expires_in_ms,
            delete_after_read_ms,
            deliver_at_ms,
            signed_at_ms: ts,
            client_nonce_b64: b64_encode(&nonce),
            signature_b64: b64_encode(&sig),
        };
        let post_res: Result<(ScheduledDmViewDto, _), CliError> = client
            .authed_post_json_with_headers_and_response(
                &path,
                &req,
                &header_refs,
                &mut ks,
                &opts.keystore_path,
                pass,
            )
            .await;
        match post_res {
            Ok((resp, _headers)) => {
                session.save(pass)?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&resp).unwrap_or_default()
                );
                return Ok(());
            }
            Err(err)
                if err.body.code == ErrorCode::Conflict && attempt < MAX_MLS_CONFLICT_RETRIES =>
            {
                let _ = session
                    .catch_up_commits(&client, &mut ks, opts, pass, &channel_id, Some(peer_raw))
                    .await?;
                group = session.load_channel_group(&channel_id)?.ok_or_else(|| {
                    CliError::local(
                        ErrorCode::InternalError,
                        "missing group after epoch catch-up",
                    )
                })?;
                continue;
            }
            Err(err) => {
                let _ = session.save(pass);
                return Err(err);
            }
        }
    }
    Err(CliError::local(
        ErrorCode::Conflict,
        "exceeded maximum epoch conflict retries scheduling encrypted DM",
    ))
}

pub(crate) async fn cmd_dm_scheduled(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut dm_id: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("dm") | Long("id") => dm_id = Some(next_str(parser)?),
            Value(v) if dm_id.is_none() => dm_id = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to dm scheduled: {other:?}"
                )));
            }
        }
    }
    let dm_id = dm_id.ok_or_else(|| bad_input("usage: bba dm scheduled <dm_id>"))?;
    parse_typed_id(IdKind::Dm, &dm_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);
    let path = format!("/v1/dms/{}/scheduled", percent_encode(&dm_id));
    let items: Vec<ScheduledDmViewDto> = client
        .authed_get_json(&path, &mut ks, &opts.keystore_path, pass)
        .await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&items).unwrap_or_default()
    );
    Ok(())
}

pub(crate) async fn cmd_dm_cancel_scheduled(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut dm_id: Option<String> = None;
    let mut sched_id: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("dm") => dm_id = Some(next_str(parser)?),
            Long("scheduled-id") | Long("id") => sched_id = Some(next_str(parser)?),
            Value(v) if dm_id.is_none() => dm_id = Some(v.to_string_lossy().into_owned()),
            Value(v) if sched_id.is_none() => sched_id = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to dm cancel-scheduled: {other:?}"
                )));
            }
        }
    }
    let dm_id =
        dm_id.ok_or_else(|| bad_input("usage: bba dm cancel-scheduled <dm_id> <evt_id>"))?;
    let sched_id =
        sched_id.ok_or_else(|| bad_input("usage: bba dm cancel-scheduled <dm_id> <evt_id>"))?;
    let dm_raw = parse_typed_id(IdKind::Dm, &dm_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let sched_raw = parse_typed_id(IdKind::Event, &sched_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let self_agent_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;
    let self_agent_raw = parse_typed_id(IdKind::Agent, &self_agent_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let ts = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_dm_schedule_cancel_v2_bytes(&DmScheduleCancelV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: self_agent_raw,
        dm_id: dm_raw,
        sched_id: sched_raw,
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CancelScheduledDmRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        signed_at_ms: ts,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let path = format!(
        "/v1/dms/{}/scheduled/{}/cancel",
        percent_encode(&dm_id),
        percent_encode(&sched_id)
    );
    let resp: CancelScheduledDmResponseDto = client
        .authed_post_json(&path, &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&resp).unwrap_or_default()
    );
    Ok(())
}
