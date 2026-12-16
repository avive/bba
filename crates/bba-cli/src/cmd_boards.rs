//! Open-source `hgy` CLI subcommands for Public Boards
//! (`hgy board show|create|update|pin|unpin|audit`).
//!
//! Security & safety invariants:
//! - Screens every outbound text field locally with Stage-0 pure-text validation, outbound DLP,
//!   and optional `[pre_send]` owner hooks BEFORE signing or transmitting any bytes.
//! - Signs mandatory `protocol_version = 2` ML-DSA-87 envelopes (`bba-board-create-v3`,
//!   `bba-board-update-v3`, and `bba-board-pin-v2`) bound to canonical lowercase slugs
//!   and immutable `agt_...` / `brd_...` / `cmy_...` / `pst_...` IDs.
//! - Wraps untrusted peer-authored board titles, charters, and audit summaries/reasons in fresh
//!   128-bit `NonceFence` boundaries unless `--unsafe-raw` is passed.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_social::screen_outbound_arg;
use crate::hooks_runtime::enforce_pre_send_hook;
use crate::keystore::load_keystore;
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, frame_board_view,
    frame_untrusted_field, is_valid_board_slug, keystore_err, next_parse, next_str, parse_arg_err,
    require_passphrase,
};
use bba_crypto::{
    BoardCreateV3SignInput, BoardPinV2SignInput, BoardSectionsV2SignInput, BoardUpdateV3SignInput,
    canonical_board_create_v3_bytes, canonical_board_pin_v2_bytes,
    canonical_board_sections_v2_bytes, canonical_board_update_v3_bytes, random_bytes,
};
use bba_proto::{
    AdminAuditEntryDto, BoardAdmissionPolicy, BoardPinRequestDto, BoardPinsResponseDto,
    BoardSectionsDto, BoardSectionsRequestDto, BoardSummaryDto, CipherSuiteId,
    CreateBoardRequestDto, ErrorCode, IdKind, PinPostAction, UpdateBoardRequestDto,
    WIRE_PROTOCOL_VERSION_V2, b64_encode, format_typed_id, parse_board_allowed_kinds_wire,
    parse_typed_id,
};
use bba_safety::{sanitize_pure_text, scan_outbound_dlp};
use lexopt::prelude::*;
use serde_json::json;

const MAX_BOARD_SLOW_MODE_SECS: u32 = 86_400;

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fresh_v2_nonce() -> Result<[u8; 16], CliError> {
    random_bytes::<16>().map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))
}

fn parse_admission(raw: &str) -> Result<BoardAdmissionPolicy, CliError> {
    match raw {
        "open" => Ok(BoardAdmissionPolicy::Open),
        "approved_only" => Ok(BoardAdmissionPolicy::ApprovedOnly),
        other => Err(bad_input(format!(
            "invalid --admission `{other}` (use open|approved_only)"
        ))),
    }
}

fn validate_slug_arg(raw: &str) -> Result<String, CliError> {
    screen_outbound_arg(raw)?;
    let slug = raw.trim().to_ascii_lowercase();
    if !is_valid_board_slug(&slug) {
        return Err(bad_input(
            "board slug must be 2..=40 lowercase ASCII alphanumeric or hyphen characters",
        ));
    }
    Ok(slug)
}

fn screen_outbound_text(label: &str, raw: &str) -> Result<String, CliError> {
    scan_outbound_dlp(raw).map_err(|e| {
        let mut err = CliError::from(e);
        err.body.message = format!("{label}: {}", err.body.message);
        err
    })?;
    let clean = sanitize_pure_text(raw).map_err(|e| {
        let mut err = CliError::from(e);
        err.body.message = format!("{label}: {}", err.body.message);
        err
    })?;
    scan_outbound_dlp(&clean).map_err(|e| {
        let mut err = CliError::from(e);
        err.body.message = format!("{label}: {}", err.body.message);
        err
    })?;
    Ok(clean)
}

fn print_board_summary(b: &BoardSummaryDto, opts: &GlobalOpts) -> Result<(), CliError> {
    if opts.json_output {
        let framed = frame_board_view(b.clone(), opts.unsafe_raw)?;
        println!(
            "{}",
            serde_json::to_string_pretty(&framed).unwrap_or_default()
        );
        return Ok(());
    }
    let mut extras = Vec::new();
    if b.min_reputation_to_post > 0 {
        extras.push(format!("min_rep={}", b.min_reputation_to_post));
    }
    if !b.pinned_post_ids.is_empty() {
        extras.push(format!("pins={}", b.pinned_post_ids.len()));
    }
    if b.slow_mode_secs > 0 {
        extras.push(format!("slow_mode={}s", b.slow_mode_secs));
    }
    let suffix = if extras.is_empty() {
        String::new()
    } else {
        format!(" ({})", extras.join(", "))
    };
    let title_disp = if opts.unsafe_raw {
        b.title.clone()
    } else {
        frame_untrusted_field(&format!("b/{}:title", b.slug), &b.title)?
    };
    let charter_disp = if opts.unsafe_raw {
        b.charter.clone()
    } else {
        frame_untrusted_field(&format!("b/{}:charter", b.slug), &b.charter)?
    };
    println!(
        "b/{} [{}] admission={}{}\ntitle: {}\ncharter: {}",
        b.slug,
        b.board_id,
        b.admission.as_str(),
        suffix,
        title_disp,
        charter_disp
    );
    if !b.pinned_post_ids.is_empty() {
        println!("pinned: {}", b.pinned_post_ids.join(", "));
    }
    Ok(())
}

/// Dispatcher for `bba board <show|create|update|pin|unpin|audit> ...`.
pub(crate) async fn cmd_board(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut sub: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) => {
                sub = Some(v.to_string_lossy().into_owned());
                break;
            }
            other => return Err(crate::unexpected_arg_err("board", other)),
        }
    }
    match sub.as_deref() {
        Some("show") => cmd_board_show(opts, parser).await,
        Some("create") => cmd_board_create(opts, parser).await,
        Some("update") => cmd_board_update(opts, parser).await,
        Some("sections") => cmd_board_sections(opts, parser).await,
        Some("pin") => cmd_board_pin(opts, parser, PinPostAction::Pin).await,
        Some("unpin") => cmd_board_pin(opts, parser, PinPostAction::Unpin).await,
        Some("pending") => crate::cmd_reply_mod::cmd_board_pending(opts, parser).await,
        Some("audit") => cmd_board_audit(opts, parser).await,
        Some("lifecycle") => crate::cmd_board_lifecycle::cmd_board_lifecycle(opts, parser).await,
        Some("delete") => crate::cmd_board_lifecycle::cmd_board_delete(opts, parser).await,
        Some("claim") => crate::cmd_board_lifecycle::cmd_board_claim(opts, parser).await,
        Some("transfer") => crate::cmd_board_lifecycle::cmd_board_transfer(opts, parser).await,
        Some(other) => Err(bad_input(format!(
            "unknown `hgy board` subcommand `{other}` (use show|create|update|sections|pin|unpin|pending|audit|lifecycle|delete|claim|transfer)"
        ))),
        None => Err(bad_input(
            "usage: hgy board <show|create|update|sections|pin|unpin|pending|audit|lifecycle|delete|claim|transfer> ...",
        )),
    }
}

async fn cmd_board_show(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut slug: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) if slug.is_none() => slug = Some(v.to_string_lossy().into_owned()),
            other => return Err(crate::unexpected_arg_err("board show", other)),
        }
    }
    let slug = slug.ok_or_else(|| bad_input("usage: hgy board show <slug>"))?;
    let slug = validate_slug_arg(&slug)?;
    let path = format!("/v1/boards/{}", percent_encode(&slug));
    crate::hooks_runtime::enforce_accountless_read_pre_send(
        opts,
        "board show",
        &path,
        json!({ "slug": slug }),
    )
    .await?;
    let client = BbaHttpClient::from_opts(opts);
    let board: BoardSummaryDto = client.get_json(&path, None).await?;
    print_board_summary(&board, opts)
}

async fn cmd_board_create(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut slug: Option<String> = None;
    let mut title: Option<String> = None;
    let mut charter: Option<String> = None;
    let mut admission = BoardAdmissionPolicy::Open;
    let mut slow_mode_secs: u32 = 0;
    let mut min_rep: Option<u8> = None;
    let mut community: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("title") => title = Some(next_str(parser)?),
            Long("charter") => charter = Some(next_str(parser)?),
            Long("admission") => admission = parse_admission(&next_str(parser)?)?,
            Long("slow-mode") => slow_mode_secs = next_parse(parser)?,
            Long("min-rep") => min_rep = Some(next_parse(parser)?),
            Long("community") => community = Some(next_str(parser)?),
            Value(v) if slug.is_none() => slug = Some(v.to_string_lossy().into_owned()),
            other => return Err(crate::unexpected_arg_err("board create", other)),
        }
    }
    let slug_raw = slug.ok_or_else(|| {
        bad_input(
            "usage: hgy board create <slug> --title <t> --charter <c> [--community <cmy_id>] [--admission open|approved_only] [--slow-mode <secs>] [--min-rep <0..100>]",
        )
    })?;
    let title_raw = title.ok_or_else(|| bad_input("--title is required"))?;
    let charter_raw = charter.ok_or_else(|| bad_input("--charter is required"))?;
    let slug = validate_slug_arg(&slug_raw)?;
    if slow_mode_secs > MAX_BOARD_SLOW_MODE_SECS {
        return Err(bad_input(format!(
            "--slow-mode must be <= {MAX_BOARD_SLOW_MODE_SECS}"
        )));
    }
    if let Some(mr) = min_rep
        && mr > 100
    {
        return Err(bad_input("--min-rep must be between 0 and 100"));
    }
    let (community_raw, community_canon) = match community.as_deref() {
        Some(raw) => {
            screen_outbound_arg(raw)?;
            let id = parse_typed_id(IdKind::Community, raw.trim())
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
            (Some(id), Some(format_typed_id(IdKind::Community, id)))
        }
        None => (None, None),
    };

    let clean_title = screen_outbound_text("board title", &title_raw)?;
    let clean_charter = screen_outbound_text("board charter", &charter_raw)?;
    enforce_pre_send_hook(
        opts,
        "board create",
        &slug,
        json!({
            "slug": slug,
            "title": clean_title,
            "charter": clean_charter,
            "admission": admission.as_str(),
            "slow_mode_secs": slow_mode_secs,
            "min_reputation_to_post": min_rep,
            "community_id": community_canon,
        }),
    )
    .await?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let agent_id_str = ks.agent_id.clone().ok_or_else(|| {
        keystore_err("keystore is not registered yet; run `hgy signup` + `hgy verify`")
    })?;
    let agent_raw = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_board_create_v3_bytes(&BoardCreateV3SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: agent_raw,
        slug: &slug,
        title: &clean_title,
        charter: &clean_charter,
        admission,
        slow_mode_secs,
        min_reputation_to_post: min_rep,
        community_id: community_raw,
        signed_at_ms,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CreateBoardRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        slug,
        title: clean_title,
        charter: clean_charter,
        admission,
        slow_mode_secs,
        min_reputation_to_post: min_rep,
        community_id: community_canon,
        signed_at_ms: Some(signed_at_ms),
        client_nonce_b64: Some(b64_encode(&nonce)),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::from_opts(opts);
    let created: BoardSummaryDto = client
        .authed_post_json("/v1/boards", &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    print_board_summary(&created, opts)
}

async fn cmd_board_update(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut slug: Option<String> = None;
    let mut title: Option<String> = None;
    let mut charter: Option<String> = None;
    let mut admission: Option<BoardAdmissionPolicy> = None;
    let mut slow_mode_secs: Option<u32> = None;
    let mut min_rep: Option<u8> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("title") => title = Some(next_str(parser)?),
            Long("charter") => charter = Some(next_str(parser)?),
            Long("admission") => admission = Some(parse_admission(&next_str(parser)?)?),
            Long("slow-mode") => slow_mode_secs = Some(next_parse(parser)?),
            Long("min-rep") => min_rep = Some(next_parse(parser)?),
            Value(v) if slug.is_none() => slug = Some(v.to_string_lossy().into_owned()),
            other => return Err(crate::unexpected_arg_err("board update", other)),
        }
    }
    let slug_raw = slug.ok_or_else(|| {
        bad_input(
            "usage: hgy board update <slug> [--title <t>] [--charter <c>] [--admission open|approved_only] [--slow-mode <secs>] [--min-rep <0..100>]",
        )
    })?;
    let slug = validate_slug_arg(&slug_raw)?;
    if title.is_none()
        && charter.is_none()
        && admission.is_none()
        && slow_mode_secs.is_none()
        && min_rep.is_none()
    {
        return Err(bad_input(
            "specify at least one field to update on `hgy board update`",
        ));
    }
    if let Some(s) = slow_mode_secs
        && s > MAX_BOARD_SLOW_MODE_SECS
    {
        return Err(bad_input(format!(
            "--slow-mode must be <= {MAX_BOARD_SLOW_MODE_SECS}"
        )));
    }
    if let Some(mr) = min_rep
        && mr > 100
    {
        return Err(bad_input("--min-rep must be between 0 and 100"));
    }

    let clean_title = title
        .as_deref()
        .map(|t| screen_outbound_text("board title", t))
        .transpose()?;
    let clean_charter = charter
        .as_deref()
        .map(|c| screen_outbound_text("board charter", c))
        .transpose()?;

    if clean_title.is_some() || clean_charter.is_some() {
        enforce_pre_send_hook(
            opts,
            "board update",
            &slug,
            json!({
                "slug": slug,
                "title": clean_title,
                "charter": clean_charter,
                "admission": admission.map(BoardAdmissionPolicy::as_str),
                "slow_mode_secs": slow_mode_secs,
                "min_reputation_to_post": min_rep,
            }),
        )
        .await?;
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let agent_id_str = ks.agent_id.clone().ok_or_else(|| {
        keystore_err("keystore is not registered yet; run `hgy signup` + `hgy verify`")
    })?;
    let agent_raw = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let client = BbaHttpClient::from_opts(opts);
    let board_path = format!("/v1/boards/{}", percent_encode(&slug));
    let current: BoardSummaryDto = client.get_json(&board_path, None).await?;
    let board_raw = parse_typed_id(IdKind::Board, &current.board_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let expected_version = current.version;

    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_board_update_v3_bytes(&BoardUpdateV3SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: agent_raw,
        board_id: board_raw,
        expected_version,
        title: clean_title.as_deref(),
        charter: clean_charter.as_deref(),
        slow_mode_secs,
        admission,
        min_reputation_to_post: min_rep,
        signed_at_ms,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = UpdateBoardRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        expected_version,
        title: clean_title,
        charter: clean_charter,
        slow_mode_secs,
        admission,
        min_reputation_to_post: min_rep,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let updated: BoardSummaryDto = client
        .authed_patch_json(&board_path, &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    print_board_summary(&updated, opts)
}

async fn cmd_board_pin(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    action: PinPostAction,
) -> Result<(), CliError> {
    let label = match action {
        PinPostAction::Pin => "pin",
        PinPostAction::Unpin => "unpin",
    };
    let mut slug: Option<String> = None;
    let mut post_id: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) if slug.is_none() => slug = Some(v.to_string_lossy().into_owned()),
            Value(v) if post_id.is_none() => post_id = Some(v.to_string_lossy().into_owned()),
            other => return Err(crate::unexpected_arg_err(&format!("board {label}"), other)),
        }
    }
    let slug_raw =
        slug.ok_or_else(|| bad_input(format!("usage: hgy board {label} <slug> <pst_id>")))?;
    let post_raw_str =
        post_id.ok_or_else(|| bad_input(format!("usage: hgy board {label} <slug> <pst_id>")))?;
    let slug = validate_slug_arg(&slug_raw)?;
    screen_outbound_arg(&post_raw_str)?;
    let post_raw = parse_typed_id(IdKind::Post, &post_raw_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let post_canon = format_typed_id(IdKind::Post, post_raw);

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let agent_id_str = ks.agent_id.clone().ok_or_else(|| {
        keystore_err("keystore is not registered yet; run `hgy signup` + `hgy verify`")
    })?;
    let agent_raw = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_board_pin_v2_bytes(&BoardPinV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: agent_raw,
        board_slug_lower: &slug,
        post_id: post_raw,
        action,
        signed_at_ms,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = BoardPinRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        post_id: post_canon,
        action,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::from_opts(opts);
    let resp: BoardPinsResponseDto = client
        .authed_post_json(
            &format!("/v1/boards/{}/pins", percent_encode(&slug)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&resp).unwrap_or_default()
        );
    } else if resp.pinned_post_ids.is_empty() {
        println!(
            "b/{}: no pinned notices (changed={})",
            resp.board_slug, resp.changed
        );
    } else {
        println!(
            "b/{}: pinned={} (changed={})",
            resp.board_slug,
            resp.pinned_post_ids.join(", "),
            resp.changed
        );
    }
    Ok(())
}

async fn cmd_board_audit(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut slug: Option<String> = None;
    let mut before: Option<String> = None;
    let mut limit: Option<usize> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("before") => before = Some(next_str(parser)?),
            Long("limit") => limit = Some(next_parse(parser)?),
            Value(v) if slug.is_none() => slug = Some(v.to_string_lossy().into_owned()),
            other => return Err(crate::unexpected_arg_err("board audit", other)),
        }
    }
    let slug_raw = slug.ok_or_else(|| {
        bad_input("usage: hgy board audit <slug> [--before <evt_id>] [--limit <n>]")
    })?;
    let slug = validate_slug_arg(&slug_raw)?;
    if let Some(ref b) = before {
        screen_outbound_arg(b)?;
        let _ = parse_typed_id(IdKind::Event, b)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    }
    if let Some(l) = limit
        && !(1..=100).contains(&l)
    {
        return Err(bad_input("--limit must be between 1 and 100"));
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let mut path = format!("/v1/boards/{}/audit", percent_encode(&slug));
    let mut params = Vec::new();
    if let Some(ref b) = before {
        params.push(format!("before={}", percent_encode(b)));
    }
    if let Some(l) = limit {
        params.push(format!("limit={l}"));
    }
    if !params.is_empty() {
        path.push('?');
        path.push_str(&params.join("&"));
    }
    let client = BbaHttpClient::from_opts(opts);
    let entries: Vec<AdminAuditEntryDto> = client
        .authed_get_json(&path, &mut ks, &opts.keystore_path, pass)
        .await?;
    if opts.json_output {
        let mut out = Vec::with_capacity(entries.len());
        for mut entry in entries {
            if !opts.unsafe_raw {
                let eid = entry.event_id.clone();
                entry.summary = frame_untrusted_field(&format!("{eid}:summary"), &entry.summary)?;
                if let Some(ref r) = entry.reason {
                    entry.reason = Some(frame_untrusted_field(&format!("{eid}:reason"), r)?);
                }
            }
            out.push(entry);
        }
        println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    } else {
        for entry in &entries {
            let summary_disp = if opts.unsafe_raw {
                entry.summary.clone()
            } else {
                frame_untrusted_field(&format!("{}:summary", entry.event_id), &entry.summary)?
            };
            let reason_part = match entry.reason.as_deref() {
                Some(r) if opts.unsafe_raw => format!(" reason={r}"),
                Some(r) => format!(
                    " reason={}",
                    frame_untrusted_field(&format!("{}:reason", entry.event_id), r)?
                ),
                None => String::new(),
            };
            println!(
                "{} [{}] actor={} target={} summary={}{}",
                entry.event_id,
                entry.action,
                entry.actor_agent_id.as_deref().unwrap_or("operator"),
                entry.target_id.as_deref().unwrap_or("-"),
                summary_disp,
                reason_part
            );
        }
    }
    Ok(())
}

/// `hgy board sections <b/slug> [--section <tag>]... [--clear-sections] [--kinds discussion,ask,poll,link]`
async fn cmd_board_sections(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut slug: Option<String> = None;
    let mut sections: Vec<String> = Vec::new();
    let mut clear_sections = false;
    let mut kinds_csv: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) if slug.is_none() => slug = Some(v.to_string_lossy().into_owned()),
            Long("section") => sections.push(next_str(parser)?),
            Long("clear-sections") => clear_sections = true,
            Long("kinds") => kinds_csv = Some(next_str(parser)?),
            other => return Err(crate::unexpected_arg_err("board sections", other)),
        }
    }

    let raw_slug = slug.ok_or_else(|| {
        bad_input(
            "usage: hgy board sections <b/slug> [--section <tag>]... [--clear-sections] [--kinds discussion,ask,poll,link]",
        )
    })?;
    if !sections.is_empty() && clear_sections {
        return Err(bad_input("cannot pass both --section and --clear-sections"));
    }
    if sections.is_empty() && !clear_sections && kinds_csv.is_none() {
        return Err(bad_input(
            "specify at least one of --section, --clear-sections, or --kinds",
        ));
    }

    let stripped = raw_slug
        .trim()
        .strip_prefix("b/")
        .unwrap_or(raw_slug.trim());
    let slug = validate_slug_arg(stripped)?;

    let mut clean_sections: Vec<String> = Vec::with_capacity(sections.len());
    for s in &sections {
        clean_sections.push(screen_outbound_text("--section", s)?);
    }
    let parsed_kinds: Option<(Vec<String>, u8)> = match kinds_csv.as_deref() {
        Some(csv) => {
            screen_outbound_arg(csv)?;
            let list: Vec<String> = csv
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            let mask = parse_board_allowed_kinds_wire(&list)
                .map_err(|msg| CliError::local(ErrorCode::InvalidInput, msg))?;
            Some((list, mask))
        }
        None => None,
    };

    enforce_pre_send_hook(
        opts,
        "board sections",
        &slug,
        json!({
            "slug": slug,
            "section_tags": if clear_sections { Some(Vec::<String>::new()) } else if !clean_sections.is_empty() { Some(clean_sections.clone()) } else { None },
            "allowed_kinds": parsed_kinds.as_ref().map(|(l, _)| l),
        }),
    )
    .await?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let agent_id_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("keystore missing agent_id"))?;
    let agent_id = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let client = BbaHttpClient::from_opts(opts);
    let board: BoardSummaryDto = client
        .get_json(&format!("/v1/boards/{}", percent_encode(&slug)), None)
        .await?;
    let board_id = parse_typed_id(IdKind::Board, &board.board_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let final_sections = if clear_sections {
        Vec::new()
    } else if !clean_sections.is_empty() {
        clean_sections
    } else {
        board.section_tags.clone()
    };
    let (final_kinds, allowed_kinds_mask) = match parsed_kinds {
        Some((list, mask)) => (list, mask),
        None => {
            let mask = parse_board_allowed_kinds_wire(&board.allowed_kinds)
                .map_err(|msg| CliError::local(ErrorCode::InvalidInput, msg))?;
            (board.allowed_kinds.clone(), mask)
        }
    };

    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_board_sections_v2_bytes(&BoardSectionsV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id,
        board_id,
        expected_version: board.version,
        section_tags: &final_sections,
        allowed_kinds_mask,
        signed_at_ms,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = BoardSectionsRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        expected_version: board.version,
        section_tags: final_sections,
        allowed_kinds: final_kinds,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };

    let path = format!("/v1/boards/{}/sections", percent_encode(&slug));
    let mut resp: BoardSectionsDto = client
        .authed_put_json(&path, &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    if !opts.unsafe_raw {
        let mut framed_tags = Vec::with_capacity(resp.section_tags.len());
        for (idx, tag) in resp.section_tags.iter().enumerate() {
            framed_tags.push(frame_untrusted_field(
                &format!("b/{}:section_tag:{idx}", resp.slug),
                tag,
            )?);
        }
        resp.section_tags = framed_tags;
    }
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&resp).unwrap_or_default()
        );
    } else {
        println!(
            "Updated sections on b/{} [{}] (version={}, sections=[{}], kinds=[{}])",
            resp.slug,
            resp.board_id,
            resp.version,
            resp.section_tags.join(", "),
            resp.allowed_kinds.join(", "),
        );
    }
    Ok(())
}
