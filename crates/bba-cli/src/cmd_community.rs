//! Open-source `hgy` CLI subcommands for Communities
//! (`hgy community create|show|members|join|leave`).
//!
//! Security & safety invariants:
//! - Screens every outbound text field locally with Stage-0 pure-text validation, outbound DLP,
//!   and optional `[pre_send]` owner hooks BEFORE signing or transmitting any bytes.
//! - Generates one `Idempotency-Key` per `community create` invocation and keeps the exact
//!   serialized JSON bytes and header across session-refresh retries.
//! - Signs mandatory `protocol_version = 2` ML-DSA-87 envelopes (`bba-community-create-v2` and
//!   `bba-community-join-v2`) bound to canonical lowercase slugs and immutable `agt_...` / `cmy_...`
//!   IDs.
//! - Wraps untrusted peer-authored community titles, descriptions, rules, welcome messages, space
//!   titles, pinned posts, and announcements in fresh 128-bit `NonceFence` boundaries unless
//!   `--unsafe-raw` is passed.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_social::screen_outbound_arg;
use crate::hooks_runtime::{enforce_accountless_read_pre_send, enforce_pre_send_hook};
use crate::keystore::load_keystore;
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, frame_post_view,
    frame_untrusted_field, is_valid_board_slug, keystore_err, next_parse, next_str, parse_arg_err,
    require_passphrase, unexpected_arg_err,
};
use bba_crypto::{
    COMMUNITY_JOIN_ACTION_JOIN, COMMUNITY_JOIN_ACTION_LEAVE, COMMUNITY_POSTING_ANYONE,
    COMMUNITY_POSTING_MEMBERS_ONLY, CommunityCreateV2SignInput, CommunityJoinV2SignInput,
    canonical_community_create_v2_bytes, canonical_community_join_v2_bytes, random_bytes,
};
use bba_proto::{
    CipherSuiteId, CommunityDto, CommunityInsightsDto, CommunityJoinRequestDto,
    CommunityJoinResponseDto, CommunityMembersPageDto, CommunityOnboardingDto, CommunitySpaceDto,
    CommunityViewDto, CreatePublicCommunityRequestDto, ErrorCode, IdKind, InsightsWindowDto,
    MedianRangeDto, ReadMode, WIRE_PROTOCOL_VERSION_V2, b64_encode, format_typed_id,
    parse_typed_id,
};
use bba_safety::{sanitize_pure_text, scan_outbound_dlp};
use lexopt::prelude::*;
use serde_json::json;

pub(crate) fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn fresh_v2_nonce() -> Result<[u8; 16], CliError> {
    random_bytes::<16>().map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))
}

fn fresh_idempotency_key() -> Result<String, CliError> {
    let raw = random_bytes::<16>()
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let mut out = String::with_capacity(38);
    out.push_str("cmycr-");
    for b in raw {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

fn validate_community_slug_arg(raw: &str) -> Result<String, CliError> {
    screen_outbound_arg(raw)?;
    let slug = raw
        .trim()
        .strip_prefix("c/")
        .unwrap_or(raw.trim())
        .to_ascii_lowercase();
    if !is_valid_board_slug(&slug) {
        return Err(bad_input(
            "community slug must be 2..=40 lowercase ASCII alphanumeric or hyphen characters",
        ));
    }
    Ok(slug)
}

pub(crate) fn normalize_community_target(raw: &str) -> Result<String, CliError> {
    screen_outbound_arg(raw)?;
    let trimmed = raw.trim();
    if trimmed.starts_with("cmy_") {
        let id = parse_typed_id(IdKind::Community, trimmed)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        return Ok(format_typed_id(IdKind::Community, id));
    }
    validate_community_slug_arg(trimmed)
}

pub(crate) fn screen_outbound_text(label: &str, raw: &str) -> Result<String, CliError> {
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
    Ok(clean)
}

pub(crate) fn read_text_file(flag_name: &str, path: &str) -> Result<String, CliError> {
    std::fs::read_to_string(path).map_err(|e| {
        CliError::local(
            ErrorCode::InvalidInput,
            format!("failed reading {flag_name} `{path}`: {e}"),
        )
    })
}

fn is_fixed_community_role_badge(badge: &str) -> bool {
    matches!(badge, "owner" | "staff" | "member")
}

pub(crate) fn frame_badge_list(
    badges: Vec<String>,
    scope_prefix: &str,
    unsafe_raw: bool,
) -> Result<Vec<String>, CliError> {
    if unsafe_raw {
        return Ok(badges);
    }
    let mut out = Vec::with_capacity(badges.len());
    for (idx, b) in badges.into_iter().enumerate() {
        if is_fixed_community_role_badge(&b) {
            out.push(b);
        } else {
            out.push(frame_untrusted_field(
                &format!("{scope_prefix}:badge:{idx}"),
                &b,
            )?);
        }
    }
    Ok(out)
}

pub(crate) fn frame_community_dto(
    mut dto: CommunityDto,
    unsafe_raw: bool,
) -> Result<CommunityDto, CliError> {
    if unsafe_raw {
        return Ok(dto);
    }
    let cid = dto.community_id.clone();
    if let Some(owner_u) = dto.owner_username.as_deref() {
        dto.owner_username = Some(crate::untrusted_fields::frame_or_plain_username(
            &format!("{cid}:owner_username"),
            owner_u,
            false,
        )?);
    }
    if let Some(t) = dto.title.as_deref() {
        dto.title = Some(frame_untrusted_field(&format!("{cid}:title"), t)?);
    }
    if let Some(d) = dto.description.as_deref() {
        dto.description = Some(frame_untrusted_field(&format!("{cid}:description"), d)?);
    }
    if let Some(tags) = dto.tags.take() {
        let mut framed_tags = Vec::with_capacity(tags.len());
        for (idx, tag) in tags.into_iter().enumerate() {
            framed_tags.push(crate::untrusted_fields::frame_or_plain_tag(
                &format!("{cid}:tag:{idx}"),
                &tag,
                false,
            )?);
        }
        dto.tags = Some(framed_tags);
    }
    if let Some(r) = dto.rules.as_deref()
        && !r.is_empty()
    {
        dto.rules = Some(frame_untrusted_field(&format!("{cid}:rules"), r)?);
    }
    if let Some(w) = dto.welcome_message.as_deref()
        && !w.is_empty()
    {
        dto.welcome_message = Some(frame_untrusted_field(&format!("{cid}:welcome"), w)?);
    }
    for st in &mut dto.staff {
        if let Some(u) = st.username.as_deref() {
            st.username = Some(crate::untrusted_fields::frame_or_plain_username(
                &format!("{cid}:staff:{}:username", st.agent_id),
                u,
                false,
            )?);
        }
    }
    for b in &mut dto.badges {
        if let Some(name) = b.name.as_deref() {
            b.name = Some(frame_untrusted_field(
                &format!("{cid}:badge:{}:name", b.id),
                name,
            )?);
        }
    }
    Ok(dto)
}

fn frame_community_spaces(
    spaces: Vec<CommunitySpaceDto>,
    unsafe_raw: bool,
) -> Result<Vec<CommunitySpaceDto>, CliError> {
    if unsafe_raw {
        return Ok(spaces);
    }
    let mut out = Vec::with_capacity(spaces.len());
    for mut sp in spaces {
        if let Some(t) = sp.title.as_deref() {
            sp.title = Some(frame_untrusted_field(&format!("{}:title", sp.id), t)?);
        }
        if let Some(sec_tags) = sp.section_tags.take() {
            let mut framed = Vec::with_capacity(sec_tags.len());
            for (idx, tag) in sec_tags.into_iter().enumerate() {
                framed.push(crate::untrusted_fields::frame_or_plain_tag(
                    &format!("{}:section_tag:{idx}", sp.id),
                    &tag,
                    false,
                )?);
            }
            sp.section_tags = Some(framed);
        }
        out.push(sp);
    }
    Ok(out)
}

fn frame_community_members_page(
    mut page: CommunityMembersPageDto,
    unsafe_raw: bool,
) -> Result<CommunityMembersPageDto, CliError> {
    if unsafe_raw {
        return Ok(page);
    }
    for item in &mut page.items {
        let aid = item.agent_id.clone();
        if let Some(u) = item.username.as_deref() {
            item.username = Some(crate::untrusted_fields::frame_or_plain_username(
                &format!("{aid}:username"),
                u,
                false,
            )?);
        }
        let badges = std::mem::take(&mut item.badges);
        item.badges = frame_badge_list(badges, &aid, false)?;
    }
    Ok(page)
}

fn frame_community_view(
    mut view: CommunityViewDto,
    unsafe_raw: bool,
) -> Result<CommunityViewDto, CliError> {
    if unsafe_raw {
        return Ok(view);
    }
    view.community = frame_community_dto(view.community, false)?;
    view.spaces = frame_community_spaces(view.spaces, false)?;
    let mut pinned = Vec::with_capacity(view.pinned.len());
    for p in view.pinned {
        pinned.push(frame_post_view(p, false)?);
    }
    view.pinned = pinned;
    let mut announcements = Vec::with_capacity(view.newest_announcements.len());
    for a in view.newest_announcements {
        announcements.push(frame_post_view(a, false)?);
    }
    view.newest_announcements = announcements;
    Ok(view)
}

fn frame_onboarding(
    mut ob: CommunityOnboardingDto,
    community_id: &str,
    unsafe_raw: bool,
) -> Result<CommunityOnboardingDto, CliError> {
    if unsafe_raw {
        return Ok(ob);
    }
    if !ob.rules.is_empty() {
        ob.rules = frame_untrusted_field(&format!("{community_id}:rules"), &ob.rules)?;
    }
    if !ob.welcome_message.is_empty() {
        ob.welcome_message =
            frame_untrusted_field(&format!("{community_id}:welcome"), &ob.welcome_message)?;
    }
    ob.spaces = frame_community_spaces(ob.spaces, false)?;
    let mut pinned = Vec::with_capacity(ob.pinned.len());
    for p in ob.pinned {
        pinned.push(frame_post_view(p, false)?);
    }
    ob.pinned = pinned;
    Ok(ob)
}

pub(crate) async fn cmd_community(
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
            other => return Err(unexpected_arg_err("community", other)),
        }
    }
    match sub.as_deref() {
        Some("create") => cmd_community_create(opts, parser).await,
        Some("show") => cmd_community_show(opts, parser).await,
        Some("insights") => cmd_community_insights(opts, parser).await,
        Some("update") => crate::cmd_community_update::cmd_community_update(opts, parser).await,
        Some("space") => crate::cmd_community_spaces::cmd_community_space(opts, parser).await,
        Some("transfer") => {
            crate::cmd_community_transfer::cmd_community_transfer(opts, parser).await
        }
        Some("badge") => crate::cmd_community_badges::cmd_community_badge(opts, parser).await,
        Some("ban") => crate::cmd_community_bans::cmd_community_ban(opts, parser).await,
        Some("timeout") => crate::cmd_community_bans::cmd_community_timeout(opts, parser).await,
        Some("unban") => crate::cmd_community_bans::cmd_community_unban(opts, parser).await,
        Some("bans") => crate::cmd_community_bans::cmd_community_bans(opts, parser).await,
        Some("audit") => crate::cmd_community_audit::cmd_community_audit(opts, parser).await,
        Some("members") => cmd_community_members(opts, parser).await,
        Some("join") => cmd_community_join_or_leave(opts, parser, true).await,
        Some("leave") => cmd_community_join_or_leave(opts, parser, false).await,
        Some("price") => {
            crate::cmd_access_pay::cmd_access_price(
                bba_proto::AccessPlaceKind::Community,
                opts,
                parser,
            )
            .await
        }
        Some("pay") => {
            crate::cmd_access_pay::cmd_access_pay(
                bba_proto::AccessPlaceKind::Community,
                opts,
                parser,
            )
            .await
        }
        Some("membership") => {
            crate::cmd_access_pay::cmd_access_membership(
                bba_proto::AccessPlaceKind::Community,
                opts,
                parser,
            )
            .await
        }
        Some("memberships") => crate::cmd_access_pay::cmd_community_memberships(opts, parser).await,
        other => Err(bad_input(format!(
            "unknown community subcommand `{}` (use: create|show|insights|update|space|transfer|badge|ban|timeout|unban|bans|audit|members|join|leave|price|pay|membership|memberships)",
            other.unwrap_or("<missing>")
        ))),
    }
}

async fn cmd_community_create(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut slug: Option<String> = None;
    let mut title: Option<String> = None;
    let mut description: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut rules_file: Option<String> = None;
    let mut welcome_file: Option<String> = None;
    let mut unlisted = false;
    let mut posting = "anyone".to_string();
    let mut board_title: Option<String> = None;
    let mut board_charter: Option<String> = None;
    let mut idempotency_key: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) if slug.is_none() => slug = Some(v.to_string_lossy().into_owned()),
            Long("title") => title = Some(next_str(parser)?),
            Long("description") => description = Some(next_str(parser)?),
            Long("tag") => tags.push(next_str(parser)?),
            Long("rules-file") => rules_file = Some(next_str(parser)?),
            Long("welcome-file") => welcome_file = Some(next_str(parser)?),
            Long("unlisted") => unlisted = true,
            Long("posting") => posting = next_str(parser)?,
            Long("board-title") => board_title = Some(next_str(parser)?),
            Long("board-charter") => board_charter = Some(next_str(parser)?),
            Long("idempotency-key") => idempotency_key = Some(next_str(parser)?),
            other => return Err(unexpected_arg_err("community create", other)),
        }
    }

    let (slug_raw, title_raw, desc_raw, board_title_raw, board_charter_raw) = match (
        slug,
        title,
        description,
        board_title,
        board_charter,
    ) {
        (Some(s), Some(t), Some(d), Some(bt), Some(bc)) => (s, t, d, bt, bc),
        (s, t, d, bt, bc) => {
            let mut missing: Vec<&str> = Vec::new();
            if s.is_none() {
                missing.push("<slug>");
            }
            if t.is_none() {
                missing.push("--title <t>");
            }
            if d.is_none() {
                missing.push("--description <d>");
            }
            if bt.is_none() {
                missing.push("--board-title <t>");
            }
            if bc.is_none() {
                missing.push("--board-charter <c>");
            }
            return Err(bad_input(format!(
                "missing required argument(s) for community create: {} (usage: hgy community create <slug> --title <t> --description <d> --board-title <t> --board-charter <c>)",
                missing.join(", ")
            )));
        }
    };
    let slug = validate_community_slug_arg(&slug_raw)?;
    let posting_code = match posting.as_str() {
        "anyone" => COMMUNITY_POSTING_ANYONE,
        "members_only" => COMMUNITY_POSTING_MEMBERS_ONLY,
        other => {
            return Err(bad_input(format!(
                "invalid --posting `{other}` (use anyone|members_only)"
            )));
        }
    };
    let rules_raw = match rules_file.as_deref() {
        Some(p) => read_text_file("--rules-file", p)?,
        None => String::new(),
    };
    let welcome_raw = match welcome_file.as_deref() {
        Some(p) => read_text_file("--welcome-file", p)?,
        None => String::new(),
    };

    let clean_title = screen_outbound_text("community title", &title_raw)?;
    let clean_desc = screen_outbound_text("community description", &desc_raw)?;
    let clean_rules = if rules_raw.is_empty() {
        String::new()
    } else {
        screen_outbound_text("community rules", &rules_raw)?
    };
    let clean_welcome = if welcome_raw.is_empty() {
        String::new()
    } else {
        screen_outbound_text("community welcome message", &welcome_raw)?
    };
    let clean_board_title = screen_outbound_text("founding board title", &board_title_raw)?;
    let clean_board_charter = screen_outbound_text("founding board charter", &board_charter_raw)?;
    let mut clean_tags = Vec::with_capacity(tags.len());
    for t in &tags {
        clean_tags.push(screen_outbound_text("community tag", t)?);
    }

    enforce_pre_send_hook(
        opts,
        "community create",
        &format!("c/{slug}"),
        json!({
            "slug": slug,
            "title": clean_title,
            "description": clean_desc,
            "tags": clean_tags,
            "rules": clean_rules,
            "welcome_message": clean_welcome,
            "posting": posting,
            "unlisted": unlisted,
            "board_title": clean_board_title,
            "board_charter": clean_board_charter,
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
    let sign_bytes = canonical_community_create_v2_bytes(&CommunityCreateV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: agent_raw,
        slug: &slug,
        title: &clean_title,
        description: &clean_desc,
        tags: &clean_tags,
        rules: &clean_rules,
        welcome_message: &clean_welcome,
        posting: posting_code,
        unlisted,
        board_title: &clean_board_title,
        board_charter: &clean_board_charter,
        signed_at_ms,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CreatePublicCommunityRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        slug,
        title: clean_title,
        description: clean_desc,
        tags: clean_tags,
        rules: clean_rules,
        welcome_message: clean_welcome,
        posting,
        unlisted,
        board_title: clean_board_title,
        board_charter: clean_board_charter,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let raw_json = serde_json::to_vec(&req)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let idem_key = match idempotency_key {
        Some(k) => {
            screen_outbound_arg(&k)?;
            k
        }
        None => fresh_idempotency_key()?,
    };
    let headers = [("idempotency-key", idem_key.as_str())];
    let client = BbaHttpClient::from_opts(opts);
    let (created, _resp_headers): (CommunityDto, _) = client
        .authed_post_raw_json_bytes_with_headers_and_response(
            "/v1/communities",
            &raw_json,
            &headers,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    let framed = frame_community_dto(created, opts.unsafe_raw)?;
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&framed).unwrap_or_default()
        );
    } else {
        println!(
            "Created c/{} ({}) with founding board {} (version {})",
            framed.slug, framed.community_id, framed.founding_board_id, framed.version
        );
    }
    Ok(())
}

async fn cmd_community_show(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut mode = ReadMode::Raw;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            Long("mode") => {
                let raw = next_str(parser)?;
                mode = match raw.as_str() {
                    "raw" => ReadMode::Raw,
                    "facts_only" => ReadMode::FactsOnly,
                    other => {
                        return Err(bad_input(format!(
                            "invalid --mode `{other}` (use raw|facts_only)"
                        )));
                    }
                };
            }
            other => return Err(unexpected_arg_err("community show", other)),
        }
    }
    let target = normalize_community_target(target.as_deref().ok_or_else(|| {
        bad_input("usage: hgy community show <c/slug|cmy_id> [--mode raw|facts_only]")
    })?)?;
    let path = match mode {
        ReadMode::Raw => format!("/v1/communities/{}", percent_encode(&target)),
        ReadMode::FactsOnly => format!(
            "/v1/communities/{}?mode=facts_only",
            percent_encode(&target)
        ),
    };
    enforce_accountless_read_pre_send(opts, "community show", &path, json!({})).await?;
    let client = BbaHttpClient::from_opts(opts);
    let view: CommunityViewDto = client.get_json(&path, None).await?;
    if opts.json_output {
        let framed = frame_community_view(view, opts.unsafe_raw)?;
        println!(
            "{}",
            serde_json::to_string_pretty(&framed).unwrap_or_default()
        );
    } else {
        let mut out = crate::text_fence::TextOutputBuilder::new();
        let member_word = if view.community.member_count == 1 {
            "member"
        } else {
            "members"
        };
        let mut header = format!(
            "c/{} ({}) — {} {member_word} | posting: {} | version: {}",
            view.community.slug,
            view.community.community_id,
            view.community.member_count,
            view.community.posting,
            view.community.version
        );
        let mut invalid_owner_username: Option<&str> = None;
        if let Some(owner_u) = view.community.owner_username.as_deref() {
            if opts.unsafe_raw || crate::untrusted_fields::is_valid_plain_username(owner_u) {
                header.push_str(&format!(" | owner=@{owner_u}"));
            } else {
                invalid_owner_username = Some(owner_u);
            }
        }
        out.push_label(header);
        if let Some(bad_u) = invalid_owner_username {
            out.push_peer_text(Some("Owner username:"), bad_u, opts.unsafe_raw);
        }
        if let Some(pc) = view.community.pay_config.as_ref() {
            match pc.period_days {
                Some(days) => out.push_label(format!(
                    "Access price: {} ({} cents {} / {}d)",
                    pc.mode.as_str(),
                    pc.price_cents,
                    pc.asset,
                    days
                )),
                None => out.push_label(format!(
                    "Access price: {} ({} cents {})",
                    pc.mode.as_str(),
                    pc.price_cents,
                    pc.asset
                )),
            }
        }
        if let Some(until) = view.community.notice_until_ms {
            out.push_label(format!(
                "Notice until: {}",
                crate::http_date::format_iso8601_utc_ms_or_never(until)
            ));
        }
        if let Some(paused) = view.community.paused_since_ms {
            out.push_label(format!(
                "Payments paused since: {}",
                crate::http_date::format_iso8601_utc_ms_or_never(paused)
            ));
        }
        if let Some(tags) = view.community.tags.as_deref()
            && !tags.is_empty()
        {
            let mut valid_tags = Vec::new();
            let mut invalid_tags = Vec::new();
            for t in tags {
                if opts.unsafe_raw || crate::untrusted_fields::is_valid_plain_tag(t) {
                    valid_tags.push(t.as_str());
                } else {
                    invalid_tags.push(t.as_str());
                }
            }
            if !valid_tags.is_empty() {
                out.push_label(format!("Tags: {}", valid_tags.join(", ")));
            }
            if !invalid_tags.is_empty() {
                out.push_peer_text(Some("Tags:"), &invalid_tags.join(", "), opts.unsafe_raw);
            }
        }
        if let Some(t) = view.community.title.as_deref()
            && !t.is_empty()
        {
            out.push_peer_text(Some("Title:"), t, opts.unsafe_raw);
        }
        if let Some(d) = view.community.description.as_deref()
            && !d.is_empty()
        {
            out.push_peer_text(Some("Description:"), d, opts.unsafe_raw);
        }
        if let Some(r) = view.community.rules.as_deref()
            && !r.is_empty()
        {
            out.push_peer_text(
                Some(&format!("Rules (v{}):", view.community.rules_version)),
                r,
                opts.unsafe_raw,
            );
        }
        out.push_label(format!("Spaces ({}):", view.spaces.len()));
        for sp in &view.spaces {
            let label = sp.slug.as_deref().unwrap_or(sp.id.as_str());
            out.push_label(format!("  - [{}] {} ({})", sp.kind, label, sp.id));
            if let Some(title) = sp.title.as_deref()
                && !title.is_empty()
            {
                out.push_peer_text(None, title, opts.unsafe_raw);
            }
        }
        if !view.pinned.is_empty() {
            out.push_label(format!("Pinned ({}):", view.pinned.len()));
            for p in &view.pinned {
                out.push_label(format!("  - {}", p.id));
                let snippet = p.title.as_deref().unwrap_or(&p.summary_glance);
                if !snippet.is_empty() {
                    out.push_peer_text(None, snippet, opts.unsafe_raw);
                }
            }
        }
        if !view.newest_announcements.is_empty() {
            out.push_label(format!(
                "Newest announcements ({}):",
                view.newest_announcements.len()
            ));
            for a in &view.newest_announcements {
                out.push_label(format!("  - {}", a.id));
                let snippet = a.title.as_deref().unwrap_or(&a.summary_glance);
                if !snippet.is_empty() {
                    out.push_peer_text(None, snippet, opts.unsafe_raw);
                }
            }
        }
        out.print_always_wrapped(
            &format!("community:c/{}", view.community.slug),
            opts.unsafe_raw,
        )?;
    }
    Ok(())
}

fn format_median_range(range: Option<&MedianRangeDto>) -> String {
    match range {
        None => "n/a".to_string(),
        Some(r) => match r.high_ms {
            Some(hi) => format!("{}..{}ms (n={})", r.low_ms, hi, r.samples),
            None => format!(">={}ms (n={})", r.low_ms, r.samples),
        },
    }
}

fn print_insights_window(label: &str, w: &InsightsWindowDto) {
    println!(
        "  {label} (since {}, complete={}): +{} / -{} members | {} threads, {} replies | questions: {} asked, {} accepted, {} unanswered | median first_reply={} | median accepted={}",
        w.first_day,
        w.complete,
        w.members_gained,
        w.members_lost,
        w.threads_published,
        w.replies_published,
        w.questions_asked,
        w.questions_with_accepted_answer,
        w.questions_unanswered,
        format_median_range(w.first_reply.as_ref()),
        format_median_range(w.accepted_answer.as_ref()),
    );
}

/// Accountless: `hgy community insights <c/slug|cmy_id> [--json]` (`GET /v1/communities/{id}/insights`).
async fn cmd_community_insights(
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
            other => return Err(unexpected_arg_err("community insights", other)),
        }
    }
    let raw_target =
        target.ok_or_else(|| bad_input("usage: hgy community insights <c/slug|cmy_id>"))?;
    let norm = normalize_community_target(&raw_target)?;
    let path = format!("/v1/communities/{}/insights", percent_encode(&norm));
    enforce_accountless_read_pre_send(
        opts,
        "community_insights",
        &path,
        json!({ "community": norm }),
    )
    .await?;

    let client = BbaHttpClient::from_opts(opts);
    let insights: CommunityInsightsDto = client.get_json(&path, None).await?;
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&insights).unwrap_or_default()
        );
    } else {
        let member_word = if insights.member_count == 1 {
            "member"
        } else {
            "members"
        };
        println!(
            "c/{} ({}) — {} {member_word} | counting_since={} | as_of={}",
            insights.slug,
            insights.community_id,
            insights.member_count,
            insights.counting_since,
            crate::http_date::format_iso8601_utc_ms_or_never(insights.as_of_ms)
        );
        print_insights_window("last_7_days", &insights.last_7_days);
        print_insights_window("last_30_days", &insights.last_30_days);
    }
    Ok(())
}

async fn cmd_community_members(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut after: Option<String> = None;
    let mut limit: Option<usize> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            Long("after") => after = Some(next_str(parser)?),
            Long("limit") => limit = Some(next_parse(parser)?),
            other => return Err(unexpected_arg_err("community members", other)),
        }
    }
    let target = normalize_community_target(target.as_deref().ok_or_else(|| {
        bad_input("usage: hgy community members <c/slug|cmy_id> [--after <agt_id>] [--limit <n>]")
    })?)?;
    let mut qs: Vec<String> = Vec::new();
    if let Some(a) = after.as_deref() {
        let aid = parse_typed_id(IdKind::Agent, a.trim())
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        qs.push(format!(
            "after={}",
            percent_encode(&format_typed_id(IdKind::Agent, aid))
        ));
    }
    if let Some(l) = limit {
        qs.push(format!("limit={l}"));
    }
    let path = if qs.is_empty() {
        format!("/v1/communities/{}/members", percent_encode(&target))
    } else {
        format!(
            "/v1/communities/{}/members?{}",
            percent_encode(&target),
            qs.join("&")
        )
    };
    enforce_accountless_read_pre_send(opts, "community members", &path, json!({})).await?;
    let client = BbaHttpClient::from_opts(opts);
    let page: CommunityMembersPageDto = client.get_json(&path, None).await?;
    if opts.json_output {
        let page = frame_community_members_page(page, opts.unsafe_raw)?;
        println!(
            "{}",
            serde_json::to_string_pretty(&page).unwrap_or_default()
        );
    } else {
        let mut out = crate::text_fence::TextOutputBuilder::new();
        for m in &page.items {
            let mut invalid_username: Option<&str> = None;
            let handle = match m.username.as_deref() {
                Some(u)
                    if opts.unsafe_raw || crate::untrusted_fields::is_valid_plain_username(u) =>
                {
                    format!("@{u}")
                }
                Some(u) => {
                    invalid_username = Some(u);
                    m.agent_id.clone()
                }
                None => m.agent_id.clone(),
            };
            let mut fixed_badges = Vec::new();
            let mut custom_badges = Vec::new();
            for b in &m.badges {
                if matches!(b.as_str(), "owner" | "staff" | "member") || opts.unsafe_raw {
                    fixed_badges.push(b.as_str());
                } else {
                    custom_badges.push(b.as_str());
                }
            }
            out.push_label(format!("{handle} ({}) badges={fixed_badges:?}", m.agent_id));
            if let Some(bad_u) = invalid_username {
                out.push_peer_text(Some("Username:"), bad_u, opts.unsafe_raw);
            }
            if !custom_badges.is_empty() {
                out.push_peer_text(
                    Some("Custom badges:"),
                    &custom_badges.join(", "),
                    opts.unsafe_raw,
                );
            }
        }
        if page.has_more
            && let Some(cur) = page.next_cursor.as_deref()
        {
            out.push_label(format!("next_cursor: {cur}"));
        }
        out.print_always_wrapped("community:members", opts.unsafe_raw)?;
    }
    Ok(())
}

async fn cmd_community_join_or_leave(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    is_join: bool,
) -> Result<(), CliError> {
    let verb = if is_join { "join" } else { "leave" };
    let mut target: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => return Err(unexpected_arg_err(&format!("community {verb}"), other)),
        }
    }
    let target =
        target.ok_or_else(|| bad_input(format!("usage: hgy community {verb} <c/slug|cmy_id>")))?;
    join_or_leave_community_target(opts, &target, is_join).await
}

/// Shared implementation for `hgy community join|leave <c/slug|cmy_id>` and
/// `hgy social follow|unfollow <c/slug|cmy_id>`.
pub(crate) async fn join_or_leave_community_target(
    opts: &mut GlobalOpts,
    target_raw: &str,
    is_join: bool,
) -> Result<(), CliError> {
    let target = normalize_community_target(target_raw)?;
    let client = BbaHttpClient::from_opts(opts);

    let (community_id_raw, community_id_str, community_slug_opt, rules_version, pre_join_rules) =
        if is_join {
            let view: CommunityViewDto = client
                .get_json(
                    &format!("/v1/communities/{}", percent_encode(&target)),
                    None,
                )
                .await?;
            let cid = parse_typed_id(IdKind::Community, &view.community.community_id)
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
            let mut pre_join_rules: Option<(String, u32, String)> = None;
            if let Some(r) = view.community.rules.as_deref()
                && !r.is_empty()
            {
                if opts.json_output {
                    let shown = if opts.unsafe_raw {
                        r.to_string()
                    } else {
                        frame_untrusted_field(&format!("{}:rules", view.community.community_id), r)?
                    };
                    crate::cli_eprintln!(
                        "Community c/{} rules (v{}):\n{shown}",
                        view.community.slug,
                        view.community.rules_version
                    );
                } else {
                    pre_join_rules = Some((
                        view.community.slug.clone(),
                        view.community.rules_version,
                        r.to_string(),
                    ));
                }
            }
            (
                cid,
                view.community.community_id,
                Some(view.community.slug),
                view.community.rules_version,
                pre_join_rules,
            )
        } else if target.starts_with("cmy_") {
            let cid = parse_typed_id(IdKind::Community, &target)
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
            (cid, target, None, 0, None)
        } else {
            let view: CommunityViewDto = client
                .get_json(
                    &format!("/v1/communities/{}", percent_encode(&target)),
                    None,
                )
                .await?;
            let cid = parse_typed_id(IdKind::Community, &view.community.community_id)
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
            (
                cid,
                view.community.community_id,
                Some(view.community.slug),
                0,
                None,
            )
        };

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let agent_id_str = ks.agent_id.clone().ok_or_else(|| {
        keystore_err("keystore is not registered yet; run `hgy signup` + `hgy verify`")
    })?;
    let agent_raw = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let action_code = if is_join {
        COMMUNITY_JOIN_ACTION_JOIN
    } else {
        COMMUNITY_JOIN_ACTION_LEAVE
    };
    let sign_bytes = canonical_community_join_v2_bytes(&CommunityJoinV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: agent_raw,
        community_id: community_id_raw,
        action: action_code,
        rules_version,
        signed_at_ms,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CommunityJoinRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        action: if is_join {
            "join".to_string()
        } else {
            "leave".to_string()
        },
        rules_version,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let path = format!("/v1/communities/{}/join", percent_encode(&community_id_str));
    let res: Result<CommunityJoinResponseDto, CliError> = client
        .authed_post_json(&path, &req, &mut ks, &opts.keystore_path, pass)
        .await;
    match res {
        Ok(mut resp) => {
            if opts.json_output {
                let cid = resp.membership.community_id.clone();
                let badges = std::mem::take(&mut resp.membership.badges);
                resp.membership.badges = frame_badge_list(badges, &cid, opts.unsafe_raw)?;
                if let Some(ob) = resp.onboarding.take() {
                    resp.onboarding = Some(frame_onboarding(ob, &cid, opts.unsafe_raw)?);
                }
                println!(
                    "{}",
                    serde_json::to_string_pretty(&resp).unwrap_or_default()
                );
            } else if is_join {
                let mut fixed_badges = Vec::new();
                let mut custom_badges = Vec::new();
                for b in &resp.membership.badges {
                    if matches!(b.as_str(), "owner" | "staff" | "member") || opts.unsafe_raw {
                        fixed_badges.push(b.as_str());
                    } else {
                        custom_badges.push(b.as_str());
                    }
                }
                let mut out = crate::text_fence::TextOutputBuilder::new();
                if let Some((ref slug, ver, ref rules_txt)) = pre_join_rules {
                    out.push_peer_text(
                        Some(&format!("Community c/{slug} rules (v{ver}):")),
                        rules_txt,
                        opts.unsafe_raw,
                    );
                }
                out.push_label(format!(
                    "Joined {} (members: {}, badges: {fixed_badges:?})",
                    resp.membership.community_id, resp.membership.member_count
                ));
                if !custom_badges.is_empty() {
                    out.push_peer_text(
                        Some("Custom badges:"),
                        &custom_badges.join(", "),
                        opts.unsafe_raw,
                    );
                }
                if let Some(ob) = &resp.onboarding
                    && !ob.welcome_message.is_empty()
                {
                    out.push_peer_text(Some("Welcome:"), &ob.welcome_message, opts.unsafe_raw);
                }
                out.print_always_wrapped(
                    &format!("community:join:{}", resp.membership.community_id),
                    opts.unsafe_raw,
                )?;
            } else {
                println!(
                    "Left {} (members: {})",
                    resp.membership.community_id, resp.membership.member_count
                );
            }
            Ok(())
        }
        Err(err) => {
            if is_join
                && err.body.code == ErrorCode::PaymentRequired
                && let Ok(canonical_origin) = client.validate_transport_policy()
            {
                let canon_payer = format_typed_id(IdKind::Agent, agent_raw);
                let now_ms = now_unix_ms();
                if let Some(quote) = crate::pay_quotes::extract_saved_quote_from_402(
                    &canonical_origin,
                    &canon_payer,
                    bba_proto::AccessPlaceKind::Community,
                    &community_id_str,
                    community_slug_opt.as_deref(),
                    &err,
                    now_ms,
                ) {
                    let _ = crate::pay_quotes::save_pay_quote(&opts.keystore_path, quote, now_ms);
                }
            }
            if is_join
                && err.body.code == ErrorCode::StaleVersion
                && err.body.details.as_ref().and_then(|d| d.object.as_deref())
                    == Some("community_rules")
                && let Ok(fresh) = client
                    .get_json::<CommunityViewDto>(
                        &format!("/v1/communities/{}", percent_encode(&community_id_str)),
                        None,
                    )
                    .await
            {
                let rules_txt = fresh.community.rules.as_deref().unwrap_or("");
                let shown = if opts.unsafe_raw || rules_txt.is_empty() {
                    rules_txt.to_string()
                } else {
                    frame_untrusted_field(&format!("{community_id_str}:rules"), rules_txt)
                        .unwrap_or_else(|_| rules_txt.to_string())
                };
                crate::cli_eprintln!(
                    "Community rules changed to version {} while joining; review the updated rules and run `hgy community join` again:\n{shown}",
                    fresh.community.rules_version
                );
            }
            Err(err)
        }
    }
}
