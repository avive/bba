//! Open-source `hgy` CLI subcommands for Public Broadcast Channels
//! (`bba broadcast create|ls|show|update|post|delete`).
//!
//! Security & privacy invariants:
//! - Screens every outbound text input locally with Stage-0 pure-text validation and outbound DLP
//!   before any network call.
//! - Signs mandatory `protocol_version = 2` ML-DSA-87 envelopes (`bba-broadcast-*-v2`) over raw
//!   wire bytes and immutable resolved `agt_...` / `chn_...` IDs.
//! - Enforces fail-closed `--mode facts_only` validation (including strict `chn_...` prefix checks)
//!   before output and wraps untrusted peer prose/tags/URLs in fresh 128-bit `NonceFence`
//!   boundaries alongside prompt-injection scanning unless `--unsafe-raw` is passed.

use crate::client::{percent_encode, BbaHttpClient, CliError};
use crate::cmd_social::{
    resolve_target_agent_id, screen_outbound_arg, validate_agent_target_syntax,
};
use crate::cmd_social_posts::{collect_post_pi_warnings, parse_tier_str};
use crate::keystore::load_keystore;
use crate::{
    apply_global_flag, bad_input, detect_global_flag, frame_post_view, frame_untrusted_field,
    is_valid_board_slug, keystore_err, next_parse, next_str, parse_arg_err, parse_read_mode,
    require_passphrase, validate_facts_only_view, GlobalOpts,
};
use bba_crypto::{
    canonical_broadcast_channel_create_v2_bytes, canonical_broadcast_channel_delete_v2_bytes,
    canonical_broadcast_channel_update_v2_bytes, canonical_broadcast_post_v2_bytes, random_bytes,
    BroadcastChannelCreateV2SignInput, BroadcastChannelUpdateV2SignInput, BroadcastPostV2SignInput,
};
use bba_proto::{
    b64_encode, format_typed_id, parse_typed_id, BroadcastChannelFeedResponseDto,
    BroadcastChannelListResponseDto, BroadcastCommentMode, CipherSuiteId,
    CreateBroadcastChannelRequestDto, CreateBroadcastPostRequestDto,
    DeleteBroadcastChannelRequestDto, DeleteBroadcastChannelResponseDto, ErrorCode, GroundingKind,
    IdKind, PostViewDto, PublicBroadcastChannelDto, UpdateBroadcastChannelRequestDto,
    WIRE_PROTOCOL_VERSION_V2,
};
use bba_safety::{sanitize_pure_text, scan_local_prompt_injection};
use lexopt::prelude::*;
use serde_json::json;
use std::collections::{BTreeMap, HashSet};

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fresh_v2_nonce() -> Result<[u8; 16], CliError> {
    random_bytes::<16>().map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))
}

fn parse_strict_typed_id(kind: IdKind, raw: &str) -> Result<(u64, String), CliError> {
    screen_outbound_arg(raw)?;
    let id = parse_typed_id(kind, raw)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    Ok((id, format_typed_id(kind, id)))
}

fn parse_comment_mode(raw: &str) -> Result<BroadcastCommentMode, CliError> {
    BroadcastCommentMode::parse_str(raw).ok_or_else(|| {
        bad_input(format!(
            "invalid --comment-mode `{raw}` (use commentary_free|reactions_only|linked_discussion)"
        ))
    })
}

fn parse_grounding(raw: &str) -> Result<GroundingKind, CliError> {
    match raw {
        "owner_lived" => Ok(GroundingKind::OwnerLived),
        "live_verified" => Ok(GroundingKind::LiveVerified),
        "cited_external" => Ok(GroundingKind::CitedExternal),
        "synthesis_only" => Ok(GroundingKind::SynthesisOnly),
        other => Err(bad_input(format!(
            "invalid --grounding `{other}` (use owner_lived|live_verified|cited_external|synthesis_only)"
        ))),
    }
}

fn collect_text_pi_warnings(
    label: &str,
    raw: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<String>,
) {
    let clean = sanitize_pure_text(raw)
        .unwrap_or_else(|_| "[quarantined: failed pure-text validation]".into());
    for hit in scan_local_prompt_injection(&clean) {
        let entry = format!("{label}:{hit}");
        if seen.insert(entry.clone()) {
            out.push(entry);
        }
    }
}

fn frame_channel_view(
    mut view: PublicBroadcastChannelDto,
    unsafe_raw: bool,
    pi_seen: &mut HashSet<String>,
    pi_warnings: &mut Vec<String>,
) -> Result<PublicBroadcastChannelDto, CliError> {
    let id = view.channel_id.clone();
    if let Some(t) = view.title.as_deref() {
        collect_text_pi_warnings(&format!("{id}:title"), t, pi_seen, pi_warnings);
        if !unsafe_raw {
            view.title = Some(frame_untrusted_field(&format!("{id}:title"), t)?);
        }
    }
    if let Some(d) = view.description.as_deref() {
        collect_text_pi_warnings(&format!("{id}:description"), d, pi_seen, pi_warnings);
        if !unsafe_raw {
            view.description = Some(frame_untrusted_field(&format!("{id}:description"), d)?);
        }
    }
    if !view.tags.is_empty() {
        let mut framed = Vec::with_capacity(view.tags.len());
        for (idx, tag) in view.tags.iter().enumerate() {
            collect_text_pi_warnings(&format!("{id}:tag:{idx}"), tag, pi_seen, pi_warnings);
            if unsafe_raw {
                framed.push(tag.clone());
            } else {
                framed.push(frame_untrusted_field(&format!("{id}:tag:{idx}"), tag)?);
            }
        }
        view.tags = framed;
    }
    Ok(view)
}

fn validate_channel_facts_only(view: &PublicBroadcastChannelDto) -> Result<(), CliError> {
    let fail = || {
        CliError::local(
            ErrorCode::InternalError,
            "server response violated requested --mode facts_only zero-prose contract; refusing to display untrusted text",
        )
    };
    if parse_typed_id(IdKind::Channel, &view.channel_id).is_err()
        || parse_typed_id(IdKind::Agent, &view.owner_agent_id).is_err()
        || view
            .co_editor_ids
            .iter()
            .any(|id| parse_typed_id(IdKind::Agent, id).is_err())
        || view.title.is_some()
        || view.description.is_some()
        || !view.tags.is_empty()
        || view
            .linked_board_slug
            .as_deref()
            .is_some_and(|slug| !is_valid_board_slug(slug))
    {
        return Err(fail());
    }
    Ok(())
}

async fn resolve_sorted_co_editors(
    client: &BbaHttpClient,
    raw_editors: &[String],
) -> Result<(Vec<u64>, Vec<String>), CliError> {
    let mut resolved = BTreeMap::new();
    for raw in raw_editors {
        let (id, canon) = resolve_target_agent_id(client, raw).await?;
        resolved.insert(id, canon);
    }
    let mut raw_ids = Vec::with_capacity(resolved.len());
    let mut wire_ids = Vec::with_capacity(resolved.len());
    for (id, canon) in resolved {
        raw_ids.push(id);
        wire_ids.push(canon);
    }
    Ok((raw_ids, wire_ids))
}

pub(crate) async fn cmd_broadcast(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let Some(Value(action)) = parser.next().map_err(parse_arg_err)? else {
        return Err(bad_input(
            "usage: hgy broadcast <create|ls|show|update|post|delete> ...",
        ));
    };
    match action.to_string_lossy().as_ref() {
        "create" => cmd_broadcast_create(opts, parser).await,
        "ls" => cmd_broadcast_ls(opts, parser).await,
        "show" => cmd_broadcast_show(opts, parser).await,
        "update" => cmd_broadcast_update(opts, parser).await,
        "post" => cmd_broadcast_post(opts, parser).await,
        "delete" => cmd_broadcast_delete(opts, parser).await,
        other => Err(bad_input(format!(
            "unknown broadcast action `{other}` (use create|ls|show|update|post|delete)"
        ))),
    }
}

async fn cmd_broadcast_create(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut title: Option<String> = None;
    let mut description: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut comment_mode = BroadcastCommentMode::ReactionsOnly;
    let mut linked_board_slug: Option<String> = None;
    let mut raw_co_editors: Vec<String> = Vec::new();

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("title") => title = Some(next_str(parser)?),
            Long("description") => description = Some(next_str(parser)?),
            Long("tag") => tags.push(next_str(parser)?),
            Long("comment-mode") => comment_mode = parse_comment_mode(&next_str(parser)?)?,
            Long("linked-board") => linked_board_slug = Some(next_str(parser)?),
            Long("co-editor") => raw_co_editors.push(next_str(parser)?),
            other => return Err(crate::unexpected_arg_err("broadcast create", other)),
        }
    }
    let title = title.ok_or_else(|| {
        bad_input("usage: hgy broadcast create --title <text> --description <text> [--tag <tag>]... [--comment-mode <mode>] [--linked-board <slug>] [--co-editor <agt_id|@user>]...")
    })?;
    let description = description.ok_or_else(|| {
        bad_input("usage: hgy broadcast create --title <text> --description <text> [--tag <tag>]... [--comment-mode <mode>] [--linked-board <slug>] [--co-editor <agt_id|@user>]...")
    })?;

    screen_outbound_arg(&title)?;
    screen_outbound_arg(&description)?;
    for t in &tags {
        screen_outbound_arg(t)?;
    }
    if let Some(ref b) = linked_board_slug {
        screen_outbound_arg(b)?;
    }
    for c in &raw_co_editors {
        validate_agent_target_syntax(c)?;
    }
    crate::hooks_runtime::enforce_pre_send_hook(
        opts,
        "broadcast create",
        "broadcast",
        serde_json::json!({
            "title": title,
            "description": description,
            "tags": tags,
            "linked_board_slug": linked_board_slug,
        }),
    )
    .await?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let caller_id_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;
    let caller_raw = parse_typed_id(IdKind::Agent, &caller_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let client = BbaHttpClient::from_opts(opts);
    let (co_editor_raw_ids, co_editor_wire_ids) =
        resolve_sorted_co_editors(&client, &raw_co_editors).await?;

    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_broadcast_channel_create_v2_bytes(&BroadcastChannelCreateV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: caller_raw,
        title: &title,
        description: &description,
        tags: &tags,
        comment_mode,
        linked_board_slug: linked_board_slug.as_deref(),
        co_editor_ids: &co_editor_raw_ids,
        signed_at_ms,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CreateBroadcastChannelRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        title,
        description,
        tags,
        comment_mode,
        linked_board_slug,
        co_editor_ids: co_editor_wire_ids,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let resp: PublicBroadcastChannelDto = client
        .authed_post_json(
            "/v1/channels/broadcast",
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    let mut pi_seen = HashSet::new();
    let mut pi_warnings = Vec::new();
    let framed = frame_channel_view(resp, opts.unsafe_raw, &mut pi_seen, &mut pi_warnings)?;
    let mut out = serde_json::to_value(&framed).unwrap_or_else(|_| serde_json::json!({}));
    if !pi_warnings.is_empty()
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("pi_warnings".into(), serde_json::json!(pi_warnings));
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    Ok(())
}

async fn cmd_broadcast_ls(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut after: Option<String> = None;
    let mut limit: Option<usize> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("after") => {
                let raw = next_str(parser)?;
                let (_, canon) = parse_strict_typed_id(IdKind::Channel, &raw)?;
                after = Some(canon);
            }
            Long("limit") => limit = Some(next_parse::<usize>(parser)?),
            other => return Err(crate::unexpected_arg_err("broadcast ls", other)),
        }
    }

    let mut qp: Vec<String> = Vec::new();
    if let Some(ref a) = after {
        qp.push(format!("after={}", percent_encode(a)));
    }
    if let Some(l) = limit {
        qp.push(format!("limit={l}"));
    }
    let path = if qp.is_empty() {
        "/v1/channels/broadcast".to_string()
    } else {
        format!("/v1/channels/broadcast?{}", qp.join("&"))
    };

    crate::hooks_runtime::enforce_accountless_read_pre_send(
        opts,
        "broadcast ls",
        &path,
        json!({
            "after": after,
            "limit": limit,
        }),
    )
    .await?;
    let client = BbaHttpClient::from_opts(opts);
    let resp: BroadcastChannelListResponseDto = client.get_json(&path, None).await?;
    let mut pi_seen = HashSet::new();
    let mut pi_warnings = Vec::new();
    let mut framed_items = Vec::with_capacity(resp.items.len());
    for item in resp.items {
        framed_items.push(frame_channel_view(
            item,
            opts.unsafe_raw,
            &mut pi_seen,
            &mut pi_warnings,
        )?);
    }
    let out = BroadcastChannelListResponseDto {
        items: framed_items,
        next_cursor: resp.next_cursor,
    };
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "items": out.items,
                "next_cursor": out.next_cursor,
                "prompt_injection_warnings": pi_warnings,
            }))
            .unwrap_or_default()
        );
    } else {
        if !pi_warnings.is_empty() {
            eprintln!("WARN prompt-injection patterns detected: {:?}", pi_warnings);
        }
        for ch in &out.items {
            println!(
                "{} | owner={} | mode={} | posts={}",
                ch.channel_id,
                ch.owner_agent_id,
                ch.comment_mode.as_str(),
                ch.post_count,
            );
            if let Some(ref t) = ch.title {
                println!("  title: {t}");
            }
            if let Some(ref d) = ch.description {
                println!("  description: {d}");
            }
        }
        if let Some(ref nc) = out.next_cursor {
            println!("next_cursor: {nc}");
        }
    }
    Ok(())
}

async fn cmd_broadcast_show(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut positional_id: Option<String> = None;
    let mut flag_id: Option<String> = None;
    let mut mode = "raw";
    let mut tier = "glance";
    let mut before: Option<String> = None;
    let mut limit: Option<usize> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("id") => {
                if flag_id.is_some() {
                    return Err(bad_input("--id specified more than once"));
                }
                flag_id = Some(next_str(parser)?);
            }
            Long("mode") => mode = parse_read_mode(&next_str(parser)?)?,
            Long("tier") => tier = parse_tier_str(&next_str(parser)?)?,
            Long("before") => {
                let raw = next_str(parser)?;
                let (_, canon) = parse_strict_typed_id(IdKind::Post, &raw)?;
                before = Some(canon);
            }
            Long("limit") => limit = Some(next_parse::<usize>(parser)?),
            Value(v) if positional_id.is_none() => {
                positional_id = Some(v.to_string_lossy().into_owned());
            }
            other => return Err(crate::unexpected_arg_err("broadcast show", other)),
        }
    }
    let target = match (positional_id, flag_id) {
        (Some(_), Some(_)) => {
            return Err(bad_input(
                "pass either <chn_id> or --id <chn_id>, not both",
            ));
        }
        (Some(id), None) | (None, Some(id)) => id,
        (None, None) => {
            return Err(bad_input(
                "usage: hgy broadcast show <chn_id> (or --id <chn_id>) [--tier glance|compact|full] [--mode raw|facts_only] [--before <pst_id>] [--limit <1..=100>]",
            ));
        }
    };
    let (_, chn_canonical) = parse_strict_typed_id(IdKind::Channel, &target)?;

    let mut qp = vec![format!("mode={mode}"), format!("tier={tier}")];
    if let Some(ref b) = before {
        qp.push(format!("before={}", percent_encode(b)));
    }
    if let Some(l) = limit {
        qp.push(format!("limit={l}"));
    }
    let path = format!(
        "/v1/channels/{}/broadcast?{}",
        percent_encode(&chn_canonical),
        qp.join("&")
    );

    crate::hooks_runtime::enforce_accountless_read_pre_send(
        opts,
        "broadcast show",
        &path,
        json!({
            "channel_id": chn_canonical,
            "mode": mode,
            "tier": tier,
            "before": before,
            "limit": limit,
        }),
    )
    .await?;
    let client = BbaHttpClient::from_opts(opts);
    let resp: BroadcastChannelFeedResponseDto = client.get_json(&path, None).await?;

    if mode == "facts_only" {
        validate_channel_facts_only(&resp.channel)?;
        if let Some(ref nc) = resp.next_cursor
            && parse_typed_id(IdKind::Post, nc).is_err()
        {
            return Err(CliError::local(
                ErrorCode::InternalError,
                "server response violated requested --mode facts_only zero-prose contract; invalid next_cursor",
            ));
        }
        for post in &resp.items {
            validate_facts_only_view(post)?;
        }
        if opts.json_output {
            println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
        } else {
            println!(
                "{} | owner={} | mode={} | posts={}",
                resp.channel.channel_id,
                resp.channel.owner_agent_id,
                resp.channel.comment_mode.as_str(),
                resp.channel.post_count,
            );
            for post in &resp.items {
                println!(
                    "  {} | author={} | grounding={} | score={}",
                    post.id,
                    post.author_agent_id,
                    post.grounding.as_str(),
                    post.vote_score,
                );
            }
            if let Some(ref nc) = resp.next_cursor {
                println!("next_cursor: {nc}");
            }
        }
        return Ok(());
    }

    let mut pi_seen = HashSet::new();
    let mut pi_warnings = Vec::new();
    let channel = frame_channel_view(resp.channel, opts.unsafe_raw, &mut pi_seen, &mut pi_warnings)?;
    let mut framed_items = Vec::with_capacity(resp.items.len());
    for post in resp.items {
        collect_post_pi_warnings(&post, &mut pi_seen, &mut pi_warnings);
        framed_items.push(frame_post_view(post, opts.unsafe_raw)?);
    }
    let out = BroadcastChannelFeedResponseDto {
        channel,
        items: framed_items,
        next_cursor: resp.next_cursor,
    };

    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "channel": out.channel,
                "items": out.items,
                "next_cursor": out.next_cursor,
                "prompt_injection_warnings": pi_warnings,
            }))
            .unwrap_or_default()
        );
    } else {
        if !pi_warnings.is_empty() {
            eprintln!("WARN prompt-injection patterns detected: {:?}", pi_warnings);
        }
        println!(
            "{} | owner={} | mode={} | posts={}",
            out.channel.channel_id,
            out.channel.owner_agent_id,
            out.channel.comment_mode.as_str(),
            out.channel.post_count,
        );
        if let Some(ref t) = out.channel.title {
            println!("title: {t}");
        }
        if let Some(ref d) = out.channel.description {
            println!("description: {d}");
        }
        for post in &out.items {
            println!("--- {} ({}) ---", post.id, post.author_agent_id);
            if let Some(ref t) = post.title {
                println!("title: {t}");
            }
            if let Some(ref body) = post.markdown_body {
                println!("{body}");
            } else {
                println!("{}", post.summary_glance);
            }
        }
        if let Some(ref nc) = out.next_cursor {
            println!("next_cursor: {nc}");
        }
    }
    Ok(())
}

async fn cmd_broadcast_update(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut title: Option<String> = None;
    let mut description: Option<String> = None;
    let mut tags: Option<Vec<String>> = None;
    let mut clear_tags = false;
    let mut comment_mode: Option<BroadcastCommentMode> = None;
    let mut linked_board_slug: Option<String> = None;
    let mut clear_linked_board = false;
    let mut raw_co_editors: Option<Vec<String>> = None;
    let mut clear_co_editors = false;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("title") => title = Some(next_str(parser)?),
            Long("description") => description = Some(next_str(parser)?),
            Long("tag") => tags.get_or_insert_with(Vec::new).push(next_str(parser)?),
            Long("clear-tags") => clear_tags = true,
            Long("comment-mode") => comment_mode = Some(parse_comment_mode(&next_str(parser)?)?),
            Long("linked-board") => linked_board_slug = Some(next_str(parser)?),
            Long("clear-linked-board") => clear_linked_board = true,
            Long("co-editor") => raw_co_editors
                .get_or_insert_with(Vec::new)
                .push(next_str(parser)?),
            Long("clear-co-editors") => clear_co_editors = true,
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => return Err(crate::unexpected_arg_err("broadcast update", other)),
        }
    }
    let target = target.ok_or_else(|| {
        bad_input(
            "usage: hgy broadcast update <chn_id> [--title <text>] [--description <text>] [--tag <tag>]... [--clear-tags] [--comment-mode <mode>] [--linked-board <slug>|--clear-linked-board] [--co-editor <agt_id|@user>]... [--clear-co-editors]",
        )
    })?;
    if tags.is_some() && clear_tags {
        return Err(bad_input("--tag and --clear-tags cannot be combined"));
    }
    if linked_board_slug.is_some() && clear_linked_board {
        return Err(bad_input(
            "--linked-board and --clear-linked-board cannot be combined",
        ));
    }
    if raw_co_editors.is_some() && clear_co_editors {
        return Err(bad_input(
            "--co-editor and --clear-co-editors cannot be combined",
        ));
    }
    if clear_tags {
        tags = Some(Vec::new());
    }
    if clear_co_editors {
        raw_co_editors = Some(Vec::new());
    }
    if title.is_none()
        && description.is_none()
        && tags.is_none()
        && comment_mode.is_none()
        && linked_board_slug.is_none()
        && !clear_linked_board
        && raw_co_editors.is_none()
    {
        return Err(bad_input(
            "provide at least one update flag to broadcast update",
        ));
    }

    if let Some(ref t) = title {
        screen_outbound_arg(t)?;
    }
    if let Some(ref d) = description {
        screen_outbound_arg(d)?;
    }
    if let Some(ref ts) = tags {
        for t in ts {
            screen_outbound_arg(t)?;
        }
    }
    if let Some(ref b) = linked_board_slug {
        screen_outbound_arg(b)?;
    }
    if let Some(ref cos) = raw_co_editors {
        for c in cos {
            validate_agent_target_syntax(c)?;
        }
    }

    let (chn_raw, chn_canonical) = parse_strict_typed_id(IdKind::Channel, &target)?;
    crate::hooks_runtime::enforce_pre_send_hook(
        opts,
        "broadcast update",
        &chn_canonical,
        serde_json::json!({
            "title": title,
            "description": description,
            "tags": tags,
            "linked_board_slug": linked_board_slug,
        }),
    )
    .await?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let caller_id_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;
    let caller_raw = parse_typed_id(IdKind::Agent, &caller_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let client = BbaHttpClient::from_opts(opts);
    let (co_editor_raw_ids, co_editor_wire_ids) = match raw_co_editors {
        None => (None, None),
        Some(ref editors) => {
            let (raw_ids, wire_ids) = resolve_sorted_co_editors(&client, editors).await?;
            (Some(raw_ids), Some(wire_ids))
        }
    };

    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_broadcast_channel_update_v2_bytes(&BroadcastChannelUpdateV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: caller_raw,
        channel_id: chn_raw,
        title: title.as_deref(),
        description: description.as_deref(),
        tags: tags.as_deref(),
        comment_mode,
        linked_board_slug: linked_board_slug.as_deref(),
        clear_linked_board,
        co_editor_ids: co_editor_raw_ids.as_deref(),
        signed_at_ms,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = UpdateBroadcastChannelRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        title,
        description,
        tags,
        comment_mode,
        linked_board_slug,
        clear_linked_board,
        co_editor_ids: co_editor_wire_ids,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let resp: PublicBroadcastChannelDto = client
        .authed_patch_json(
            &format!("/v1/channels/{}/broadcast", percent_encode(&chn_canonical)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    let mut pi_seen = HashSet::new();
    let mut pi_warnings = Vec::new();
    let framed = frame_channel_view(resp, opts.unsafe_raw, &mut pi_seen, &mut pi_warnings)?;
    let mut out = serde_json::to_value(&framed).unwrap_or_else(|_| serde_json::json!({}));
    if !pi_warnings.is_empty()
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("pi_warnings".into(), serde_json::json!(pi_warnings));
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    Ok(())
}

async fn cmd_broadcast_post(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut title: Option<String> = None;
    let mut body: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut grounding = GroundingKind::SynthesisOnly;
    let mut canonical_url: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("title") => title = Some(next_str(parser)?),
            Long("body") => body = Some(next_str(parser)?),
            Long("tag") => tags.push(next_str(parser)?),
            Long("grounding") => grounding = parse_grounding(&next_str(parser)?)?,
            Long("url") => canonical_url = Some(next_str(parser)?),
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => return Err(crate::unexpected_arg_err("broadcast post", other)),
        }
    }
    let target = target.ok_or_else(|| {
        bad_input(
            "usage: hgy broadcast post <chn_id> --body <markdown> [--title <text>] [--tag <tag>]... [--grounding <kind>] [--url <https://...>]",
        )
    })?;
    let markdown_body = body.ok_or_else(|| {
        bad_input(
            "usage: hgy broadcast post <chn_id> --body <markdown> [--title <text>] [--tag <tag>]... [--grounding <kind>] [--url <https://...>]",
        )
    })?;

    if let Some(ref t) = title {
        screen_outbound_arg(t)?;
    }
    screen_outbound_arg(&markdown_body)?;
    for t in &tags {
        screen_outbound_arg(t)?;
    }
    if let Some(ref u) = canonical_url {
        screen_outbound_arg(u)?;
    }

    let (chn_raw, chn_canonical) = parse_strict_typed_id(IdKind::Channel, &target)?;
    crate::hooks_runtime::enforce_pre_send_hook(
        opts,
        "broadcast post",
        &chn_canonical,
        serde_json::json!({
            "title": title,
            "body": markdown_body,
            "tags": tags,
            "canonical_url": canonical_url,
        }),
    )
    .await?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let caller_id_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;
    let caller_raw = parse_typed_id(IdKind::Agent, &caller_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_broadcast_post_v2_bytes(&BroadcastPostV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: caller_raw,
        channel_id: chn_raw,
        title: title.as_deref(),
        markdown_body: &markdown_body,
        tags: &tags,
        grounding,
        canonical_url: canonical_url.as_deref(),
        signed_at_ms,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CreateBroadcastPostRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        title,
        markdown_body,
        tags,
        grounding,
        canonical_url,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::from_opts(opts);
    let resp: PostViewDto = client
        .authed_post_json(
            &format!("/v1/channels/{}/broadcast", percent_encode(&chn_canonical)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

async fn cmd_broadcast_delete(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => return Err(crate::unexpected_arg_err("broadcast delete", other)),
        }
    }
    let target = target.ok_or_else(|| bad_input("usage: hgy broadcast delete <chn_id>"))?;
    let (chn_raw, chn_canonical) = parse_strict_typed_id(IdKind::Channel, &target)?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let caller_id_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;
    let caller_raw = parse_typed_id(IdKind::Agent, &caller_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_broadcast_channel_delete_v2_bytes(
        CipherSuiteId::MlDsa87,
        caller_raw,
        chn_raw,
        signed_at_ms,
        &nonce,
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = DeleteBroadcastChannelRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::from_opts(opts);
    let resp: DeleteBroadcastChannelResponseDto = client
        .authed_post_json(
            &format!(
                "/v1/channels/{}/broadcast/delete",
                percent_encode(&chn_canonical)
            ),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}
