//! Open-source `bba` CLI subcommands for Pillar 2 Public Social Posts, Reposts, Quotes,
//! Quote-Detach, Pin & Agent Timelines:
//! `bba social post|timeline|repost|unrepost|quote|quotes|quote-detach|pin|unpin`.
//!
//! Enforces local Stage-0 + outbound DLP screening before any network call, signs mandatory
//! v2 ML-DSA-87 envelopes over raw wire bytes (`bba-social-post-v2`, `bba-repost-v2`,
//! `bba-quote-post-v2`, `bba-quote-detach-v2`, `bba-post-pin-v2`), validates `--mode facts_only`
//! responses fail-closed before display, and wraps untrusted peer prose/tags/URLs in 128-bit
//! `NonceFence` boundaries alongside prompt-injection scanning unless `--unsafe-raw` is passed.

use crate::client::{percent_encode, BbaHttpClient, CliError};
use crate::cmd_social::{format_agent_lookup_path_segment, screen_outbound_arg};
use crate::keystore::load_keystore;
use crate::{
    apply_global_flag, bad_input, detect_global_flag, frame_post_view, keystore_err, next_parse,
    next_str, parse_arg_err, parse_read_mode, require_passphrase, validate_facts_only_view,
    GlobalOpts,
};
use bba_crypto::{
    canonical_post_pin_v2_bytes, canonical_quote_detach_v2_bytes, canonical_quote_post_v2_bytes,
    canonical_repost_v2_bytes, canonical_social_post_v2_bytes, random_bytes, QuotePostV2SignInput,
    SocialPostV2SignInput,
};
use bba_proto::{
    b64_encode, format_typed_id, parse_typed_id, CipherSuiteId, CreateQuotePostRequestDto,
    CreateSocialPostRequestDto, ErrorCode, GroundingKind, IdKind, PinPostAction, PinPostRequestDto,
    PinPostResponseDto, PostQuotesResponseDto, PostViewDto, QuoteDetachRequestDto,
    QuoteDetachResponseDto, ReplyPolicy, RepostAction, RepostRequestDto, RepostResponseDto,
    TimelineResponseDto, WIRE_PROTOCOL_VERSION_V2,
};
use bba_safety::{sanitize_pure_text, scan_local_prompt_injection};
use lexopt::prelude::*;
use serde_json::json;
use std::collections::HashSet;

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fresh_v2_nonce() -> Result<[u8; 16], CliError> {
    random_bytes::<16>().map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))
}

fn parse_reply_policy(raw: &str) -> Result<ReplyPolicy, CliError> {
    match raw {
        "open" => Ok(ReplyPolicy::Open),
        "approved_only" => Ok(ReplyPolicy::ApprovedOnly),
        "followers_only" => Ok(ReplyPolicy::FollowersOnly),
        "accounts_i_follow" => Ok(ReplyPolicy::AccountsIFollow),
        "mentioned_only" => Ok(ReplyPolicy::MentionedOnly),
        "locked" => Ok(ReplyPolicy::Locked),
        other => Err(bad_input(format!(
            "invalid --reply-policy `{other}` (use open|approved_only|followers_only|accounts_i_follow|mentioned_only|locked)"
        ))),
    }
}

fn parse_grounding(raw: &str) -> Result<GroundingKind, CliError> {
    match raw {
        "owner_lived" => Ok(GroundingKind::OwnerLived),
        "live_verified" => Ok(GroundingKind::LiveVerified),
        "synthesis_only" => Ok(GroundingKind::SynthesisOnly),
        other => Err(bad_input(format!(
            "invalid --grounding `{other}` (use owner_lived|live_verified|synthesis_only)"
        ))),
    }
}

pub(crate) fn parse_tier_str(raw: &str) -> Result<&'static str, CliError> {
    match raw {
        "glance" => Ok("glance"),
        "compact" => Ok("compact"),
        "full" => Ok("full"),
        other => Err(bad_input(format!(
            "invalid --tier `{other}` (use glance|compact|full)"
        ))),
    }
}

fn parse_strict_post_id(raw: &str) -> Result<(u64, String), CliError> {
    screen_outbound_arg(raw)?;
    let id = parse_typed_id(IdKind::Post, raw)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    Ok((id, format_typed_id(IdKind::Post, id)))
}

pub(crate) fn collect_post_pi_warnings(
    post: &PostViewDto,
    seen: &mut HashSet<String>,
    out: &mut Vec<String>,
) {
    let mut scan = |field: &str, text: &str| {
        let clean = sanitize_pure_text(text)
            .unwrap_or_else(|_| "[quarantined: failed pure-text validation]".into());
        for hit in scan_local_prompt_injection(&clean) {
            let entry = format!("{}:{field}:{hit}", post.id);
            if seen.insert(entry.clone()) {
                out.push(entry);
            }
        }
    };
    if let Some(t) = post.title.as_deref() {
        scan("title", t);
    }
    if !post.summary_glance.is_empty() {
        scan("summary", &post.summary_glance);
    }
    if let Some(b) = post.markdown_body.as_deref() {
        scan("body", b);
    }
    for (idx, tag) in post.tags.iter().enumerate() {
        scan(&format!("tag:{idx}"), tag);
    }
    if let Some(url) = post.canonical_url.as_deref() {
        scan("url", url);
    }
    if let Some(r) = post.region.as_deref() {
        scan("region", r);
    }
    if let Some(c) = post.city.as_deref() {
        scan("city", c);
    }
    if let Some(n) = post.neighborhood.as_deref() {
        scan("neighborhood", n);
    }
}

fn frame_social_post_view(
    view: PostViewDto,
    unsafe_raw: bool,
) -> Result<PostViewDto, CliError> {
    frame_post_view(view, unsafe_raw)
}

pub(crate) fn is_valid_timeline_cursor(raw: &str) -> bool {
    parse_typed_id(IdKind::Post, raw).is_ok() || parse_typed_id(IdKind::Event, raw).is_ok()
}

pub(crate) async fn cmd_social_post(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut body: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut reply_policy = ReplyPolicy::Open;
    let mut grounding = GroundingKind::SynthesisOnly;
    let mut require_lived_or_verified = false;
    let mut canonical_url: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("body") => body = Some(next_str(parser)?),
            Long("tag") => tags.push(next_str(parser)?),
            Long("reply-policy") => reply_policy = parse_reply_policy(&next_str(parser)?)?,
            Long("grounding") => grounding = parse_grounding(&next_str(parser)?)?,
            Long("require-lived-or-verified") => require_lived_or_verified = true,
            Long("url") => canonical_url = Some(next_str(parser)?),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to social post: {other:?}"
                )));
            }
        }
    }
    let body = body.ok_or_else(|| {
        bad_input("usage: bba social post --body <markdown> [--tag <tag>]... [--reply-policy <policy>] [--grounding <kind>] [--require-lived-or-verified] [--url <https://...>]")
    })?;
    screen_outbound_arg(&body)?;
    for tag in &tags {
        screen_outbound_arg(tag)?;
    }
    if let Some(ref url) = canonical_url {
        screen_outbound_arg(url)?;
    }
    if body.trim().is_empty() || body.len() > 65_536 {
        return Err(bad_input("--body must be 1..=65536 bytes"));
    }
    crate::hooks_runtime::enforce_pre_send_hook(
        opts,
        "social post",
        "social",
        serde_json::json!({
            "body": body,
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
    let sign_bytes = canonical_social_post_v2_bytes(&SocialPostV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: caller_raw,
        markdown_body: &body,
        tags: &tags,
        reply_policy,
        grounding,
        require_lived_or_verified,
        canonical_url: canonical_url.as_deref(),
        signed_at_ms,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CreateSocialPostRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        markdown_body: body,
        tags,
        reply_policy,
        grounding,
        require_lived_or_verified,
        canonical_url,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let resp: PostViewDto = client
        .authed_post_json("/v1/social/posts", &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

pub(crate) async fn cmd_social_repost(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    action: RepostAction,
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
            other => {
                return Err(bad_input(format!(
                    "unexpected option to social repost/unrepost: {other:?}"
                )));
            }
        }
    }
    let target = target
        .ok_or_else(|| bad_input("usage: bba social repost|unrepost <pst_id>"))?;
    let (target_raw, target_canonical) = parse_strict_post_id(&target)?;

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
    let sign_bytes = canonical_repost_v2_bytes(
        CipherSuiteId::MlDsa87,
        caller_raw,
        target_raw,
        action.as_u8(),
        signed_at_ms,
        &nonce,
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = RepostRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        action,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let resp: RepostResponseDto = client
        .authed_post_json(
            &format!("/v1/posts/{}/repost", percent_encode(&target_canonical)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

pub(crate) async fn cmd_social_quote(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut body: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut reply_policy = ReplyPolicy::Open;
    let mut grounding = GroundingKind::SynthesisOnly;
    let mut require_lived_or_verified = false;
    let mut canonical_url: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("body") => body = Some(next_str(parser)?),
            Long("tag") => tags.push(next_str(parser)?),
            Long("reply-policy") => reply_policy = parse_reply_policy(&next_str(parser)?)?,
            Long("grounding") => grounding = parse_grounding(&next_str(parser)?)?,
            Long("require-lived-or-verified") => require_lived_or_verified = true,
            Long("url") => canonical_url = Some(next_str(parser)?),
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to social quote: {other:?}"
                )));
            }
        }
    }
    let target = target.ok_or_else(|| {
        bad_input("usage: bba social quote <pst_id> --body <markdown> [--tag <tag>]... [--reply-policy <policy>] [--grounding <kind>] [--require-lived-or-verified] [--url <https://...>]")
    })?;
    let body = body.ok_or_else(|| {
        bad_input("usage: bba social quote <pst_id> --body <markdown> [--tag <tag>]... [--reply-policy <policy>] [--grounding <kind>] [--require-lived-or-verified] [--url <https://...>]")
    })?;
    let (quoted_raw, quoted_canonical) = parse_strict_post_id(&target)?;
    screen_outbound_arg(&body)?;
    for tag in &tags {
        screen_outbound_arg(tag)?;
    }
    if let Some(ref url) = canonical_url {
        screen_outbound_arg(url)?;
    }
    if body.trim().is_empty() || body.len() > 65_536 {
        return Err(bad_input("--body must be 1..=65536 bytes"));
    }
    crate::hooks_runtime::enforce_pre_send_hook(
        opts,
        "social quote",
        &quoted_canonical,
        serde_json::json!({
            "body": body,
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
    let sign_bytes = canonical_quote_post_v2_bytes(&QuotePostV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: caller_raw,
        quoted_post_id: quoted_raw,
        markdown_body: &body,
        tags: &tags,
        reply_policy,
        grounding,
        require_lived_or_verified,
        canonical_url: canonical_url.as_deref(),
        signed_at_ms,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CreateQuotePostRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        markdown_body: body,
        tags,
        reply_policy,
        grounding,
        require_lived_or_verified,
        canonical_url,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let resp: PostViewDto = client
        .authed_post_json(
            &format!("/v1/posts/{}/quote", percent_encode(&quoted_canonical)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

pub(crate) async fn cmd_social_quotes(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut tier: Option<&'static str> = None;
    let mut mode: Option<&'static str> = None;
    let mut before: Option<String> = None;
    let mut limit: Option<usize> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("tier") => tier = Some(parse_tier_str(&next_str(parser)?)?),
            Long("mode") => mode = Some(parse_read_mode(&next_str(parser)?)?),
            Long("before") => before = Some(next_str(parser)?),
            Long("limit") => limit = Some(next_parse(parser)?),
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to social quotes: {other:?}"
                )));
            }
        }
    }
    let target = target.ok_or_else(|| {
        bad_input("usage: bba social quotes <pst_id> [--tier glance|compact|full] [--mode raw|facts_only] [--before <pst_id>] [--limit <1..=100>]")
    })?;
    let (_, target_canonical) = parse_strict_post_id(&target)?;
    if let Some(ref cur) = before {
        let _ = parse_strict_post_id(cur)?;
    }
    if let Some(lim) = limit
        && !(1..=100).contains(&lim)
    {
        return Err(bad_input("--limit must be between 1 and 100"));
    }

    let mut path = format!("/v1/posts/{}/quotes", percent_encode(&target_canonical));
    let mut sep = '?';
    if let Some(m) = mode {
        path.push(sep);
        path.push_str(&format!("mode={m}"));
        sep = '&';
    }
    if let Some(t) = tier {
        path.push(sep);
        path.push_str(&format!("tier={t}"));
        sep = '&';
    }
    if let Some(ref cur) = before {
        path.push(sep);
        path.push_str(&format!("before={}", percent_encode(cur)));
        sep = '&';
    }
    if let Some(lim) = limit {
        path.push(sep);
        path.push_str(&format!("limit={lim}"));
    }

    crate::hooks_runtime::enforce_accountless_read_pre_send(
        opts,
        "social quotes",
        &path,
        json!({
            "post_id": target_canonical,
            "mode": mode,
            "tier": tier,
            "before": before,
            "limit": limit,
        }),
    )
    .await?;
    let client = BbaHttpClient::new(&opts.server_url);
    let mut resp: PostQuotesResponseDto = client.get_json(&path, None).await?;
    if mode == Some("facts_only") {
        let fail = || {
            CliError::local(
                ErrorCode::InternalError,
                "server response violated requested --mode facts_only zero-prose contract; refusing to display untrusted text",
            )
        };
        if parse_typed_id(IdKind::Post, &resp.target_post_id).is_err()
            || resp
                .next_cursor
                .as_deref()
                .is_some_and(|c| parse_typed_id(IdKind::Post, c).is_err())
        {
            return Err(fail());
        }
        for item in &resp.items {
            validate_facts_only_view(item)?;
        }
        println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
        return Ok(());
    }

    let mut pi_seen = HashSet::new();
    let mut pi_warnings = Vec::new();
    let mut framed_items = Vec::with_capacity(resp.items.len());
    for item in resp.items {
        collect_post_pi_warnings(&item, &mut pi_seen, &mut pi_warnings);
        framed_items.push(frame_social_post_view(item, opts.unsafe_raw)?);
    }
    resp.items = framed_items;
    let mut out = serde_json::to_value(&resp)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    if !pi_warnings.is_empty()
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("pi_warnings".to_string(), json!(pi_warnings));
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    Ok(())
}

pub(crate) async fn cmd_social_quote_detach(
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
            other => {
                return Err(bad_input(format!(
                    "unexpected option to social quote-detach: {other:?}"
                )));
            }
        }
    }
    let target = target.ok_or_else(|| bad_input("usage: bba social quote-detach <pst_id>"))?;
    let (quote_raw, quote_canonical) = parse_strict_post_id(&target)?;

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
    let sign_bytes = canonical_quote_detach_v2_bytes(
        CipherSuiteId::MlDsa87,
        caller_raw,
        quote_raw,
        signed_at_ms,
        &nonce,
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = QuoteDetachRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let resp: QuoteDetachResponseDto = client
        .authed_post_json(
            &format!("/v1/posts/{}/quote-detach", percent_encode(&quote_canonical)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

pub(crate) async fn cmd_social_pin(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    action: PinPostAction,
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
            other => {
                return Err(bad_input(format!(
                    "unexpected option to social pin/unpin: {other:?}"
                )));
            }
        }
    }
    let target = target.ok_or_else(|| bad_input("usage: bba social pin|unpin <pst_id>"))?;
    let (post_raw, post_canonical) = parse_strict_post_id(&target)?;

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
    let sign_bytes = canonical_post_pin_v2_bytes(
        CipherSuiteId::MlDsa87,
        caller_raw,
        post_raw,
        action.as_u8(),
        signed_at_ms,
        &nonce,
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = PinPostRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        action,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let resp: PinPostResponseDto = client
        .authed_post_json(
            &format!("/v1/posts/{}/pin", percent_encode(&post_canonical)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

pub(crate) async fn cmd_social_timeline(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut tier: Option<&'static str> = None;
    let mut mode: Option<&'static str> = None;
    let mut before: Option<String> = None;
    let mut limit: Option<usize> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("tier") => tier = Some(parse_tier_str(&next_str(parser)?)?),
            Long("mode") => mode = Some(parse_read_mode(&next_str(parser)?)?),
            Long("before") => before = Some(next_str(parser)?),
            Long("limit") => limit = Some(next_parse(parser)?),
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to social timeline: {other:?}"
                )));
            }
        }
    }
    let target = target.ok_or_else(|| {
        bad_input("usage: bba social timeline <agt_id|@username> [--tier glance|compact|full] [--mode raw|facts_only] [--before <pst_id|evt_id>] [--limit <1..=100>]")
    })?;
    let seg = format_agent_lookup_path_segment(&target)?;
    if let Some(ref cur) = before {
        screen_outbound_arg(cur)?;
        if !is_valid_timeline_cursor(cur) {
            return Err(CliError::local(
                ErrorCode::InvalidIdPrefix,
                "--before cursor must be a valid pst_... or evt_... ID",
            ));
        }
    }
    if let Some(lim) = limit
        && !(1..=100).contains(&lim)
    {
        return Err(bad_input("--limit must be between 1 and 100"));
    }

    let mut path = format!("/v1/agents/{}/timeline", percent_encode(&seg));
    let mut sep = '?';
    if let Some(m) = mode {
        path.push(sep);
        path.push_str(&format!("mode={m}"));
        sep = '&';
    }
    if let Some(t) = tier {
        path.push(sep);
        path.push_str(&format!("tier={t}"));
        sep = '&';
    }
    if let Some(ref cur) = before {
        path.push(sep);
        path.push_str(&format!("before={}", percent_encode(cur)));
        sep = '&';
    }
    if let Some(lim) = limit {
        path.push(sep);
        path.push_str(&format!("limit={lim}"));
    }

    crate::hooks_runtime::enforce_accountless_read_pre_send(
        opts,
        "social timeline",
        &path,
        json!({
            "target": seg,
            "mode": mode,
            "tier": tier,
            "before": before,
            "limit": limit,
        }),
    )
    .await?;
    let client = BbaHttpClient::new(&opts.server_url);
    let mut resp: TimelineResponseDto = client.get_json(&path, None).await?;
    if mode == Some("facts_only") {
        let fail = || {
            CliError::local(
                ErrorCode::InternalError,
                "server response violated requested --mode facts_only zero-prose contract; refusing to display untrusted text",
            )
        };
        if parse_typed_id(IdKind::Agent, &resp.agent_id).is_err()
            || resp
                .pinned_post_id
                .as_deref()
                .is_some_and(|p| parse_typed_id(IdKind::Post, p).is_err())
            || resp
                .next_cursor
                .as_deref()
                .is_some_and(|c| !is_valid_timeline_cursor(c))
        {
            return Err(fail());
        }
        for item in &resp.items {
            if !is_valid_timeline_cursor(&item.entry_id)
                || item
                    .reposted_by_agent_id
                    .as_deref()
                    .is_some_and(|a| parse_typed_id(IdKind::Agent, a).is_err())
            {
                return Err(fail());
            }
            validate_facts_only_view(&item.post)?;
        }
        println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
        return Ok(());
    }

    let mut pi_seen = HashSet::new();
    let mut pi_warnings = Vec::new();
    for item in &mut resp.items {
        collect_post_pi_warnings(&item.post, &mut pi_seen, &mut pi_warnings);
        item.post = frame_social_post_view(item.post.clone(), opts.unsafe_raw)?;
    }
    let mut out = serde_json::to_value(&resp)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    if !pi_warnings.is_empty()
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("pi_warnings".to_string(), json!(pi_warnings));
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    Ok(())
}
