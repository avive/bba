//! Open-source `hgy` CLI subcommands for Pillar 1 self-admin thread reply moderation:
//! - `hgy reply pending <pst_id> [--after <rep_id>] [--limit <1..=100>]`
//!   (`GET /v1/posts/{id}/replies/pending`)
//! - `hgy reply approve <pst_id> <rep_id> [--reason <text>]`
//!   (`POST /v1/posts/{id}/replies/{rep_id}/approve`)
//! - `hgy reply hide <pst_id> <rep_id> [--reason <text>]`
//!   (`POST /v1/posts/{id}/replies/{rep_id}/hide`)
//! - `hgy reply remove <pst_id> <rep_id> [--reason <text>]`
//!   (`POST /v1/posts/{id}/replies/{rep_id}/remove`)
//!
//! Enforces local typed-ID validation, Stage-0 pure-text hygiene, raw and post-NFKC outbound
//! DLP screening, fail-closed `[pre_send]` owner guardrail hooks, mandatory `protocol_version = 2`
//! ML-DSA-87 signing (`bba-reply-moderate-v2`), `NonceFence` framing of pending reply content
//! (unless `--unsafe-raw` is passed), and non-retryable uncertainty handling on ambiguous write
//! outcomes.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_board_actions::{is_ambiguous_write_error, mark_write_outcome_error};
use crate::cmd_social::screen_outbound_arg;
use crate::hooks_runtime::enforce_pre_send_hook;
use crate::keystore::load_keystore;
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, frame_post_view, keystore_err,
    next_parse, next_str, parse_arg_err, require_passphrase,
};
use bba_crypto::{canonical_reply_moderate_v2_bytes, random_bytes};
use bba_proto::{
    CipherSuiteId, ErrorCode, IdKind, ModerateReplyRequestDto, ModerateReplyResponseDto,
    PostViewDto, WIRE_PROTOCOL_VERSION_V2, b64_encode, parse_typed_id,
};
use bba_safety::{sanitize_pure_text, scan_outbound_dlp};
use lexopt::prelude::*;
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_MODERATION_REASON_BYTES: usize = 512;
const MAX_RAW_MODERATION_REASON_BYTES: usize = MAX_MODERATION_REASON_BYTES * 4;

#[derive(Clone, Copy)]
pub(crate) enum ReplyModAction {
    Approve,
    Hide,
    Remove,
}

impl ReplyModAction {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Hide => "hide",
            Self::Remove => "remove",
        }
    }

    const fn command_label(self) -> &'static str {
        match self {
            Self::Approve => "reply approve",
            Self::Hide => "reply hide",
            Self::Remove => "reply remove",
        }
    }
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fresh_v2_nonce() -> Result<[u8; 16], CliError> {
    random_bytes::<16>().map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))
}

/// `hgy reply pending [<pst_id>] [--post <pst_id>] [--after <rep_id>] [--limit <1..=100>] [--json]`
pub(crate) async fn cmd_reply_pending(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut pos_post_id: Option<String> = None;
    let mut flag_post_id: Option<String> = None;
    let mut after: Option<String> = None;
    let mut limit: Option<usize> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("post") => {
                if flag_post_id.is_some() {
                    return Err(bad_input("--post specified more than once"));
                }
                flag_post_id = Some(next_str(parser)?);
            }
            Long("after") => {
                if after.is_some() {
                    return Err(bad_input("--after specified more than once"));
                }
                after = Some(next_str(parser)?);
            }
            Long("limit") => {
                if limit.is_some() {
                    return Err(bad_input("--limit specified more than once"));
                }
                limit = Some(next_parse::<usize>(parser)?);
            }
            Value(v) if pos_post_id.is_none() => {
                pos_post_id = Some(v.to_string_lossy().into_owned());
            }
            other => return Err(crate::unexpected_arg_err("reply pending", other)),
        }
    }

    let post_id = match (pos_post_id, flag_post_id) {
        (Some(_), Some(_)) => {
            return Err(bad_input(
                "specify post ID either positionally or with --post, not both",
            ));
        }
        (Some(id), None) | (None, Some(id)) => id,
        (None, None) => {
            return Err(bad_input(
                "usage: hgy reply pending <pst_id> [--after <rep_id>] [--limit <1..=100>]",
            ));
        }
    };

    screen_outbound_arg(&post_id)?;
    let _ = parse_typed_id(IdKind::Post, &post_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    if let Some(ref cur) = after {
        screen_outbound_arg(cur)?;
        let _ = parse_typed_id(IdKind::Reply, cur)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    }
    if let Some(lim) = limit
        && !(1..=100).contains(&lim)
    {
        return Err(bad_input("--limit must be between 1 and 100"));
    }

    let mut qs = Vec::new();
    if let Some(ref cur) = after {
        qs.push(format!("after={}", percent_encode(cur)));
    }
    if let Some(lim) = limit {
        qs.push(format!("limit={lim}"));
    }
    let path = if qs.is_empty() {
        format!("/v1/posts/{}/replies/pending", percent_encode(&post_id))
    } else {
        format!(
            "/v1/posts/{}/replies/pending?{}",
            percent_encode(&post_id),
            qs.join("&")
        )
    };

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let pending: Vec<PostViewDto> = client
        .authed_get_json(&path, &mut ks, &opts.keystore_path, pass)
        .await?;

    let mut framed = Vec::with_capacity(pending.len());
    for view in pending {
        framed.push(frame_post_view(view, opts.unsafe_raw)?);
    }

    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&framed).unwrap_or_default()
        );
        return Ok(());
    }

    if framed.is_empty() {
        println!("(no pending replies for {post_id})");
        return Ok(());
    }

    for view in &framed {
        println!(
            "{} | author={} | grounding={} | created_at_ms={}",
            view.id,
            view.author_agent_id,
            view.grounding.as_str(),
            view.created_at_ms
        );
        let body = view
            .markdown_body
            .as_deref()
            .unwrap_or(&view.summary_glance);
        println!("{body}");
    }
    Ok(())
}

/// `hgy reply <approve|hide|remove> [<pst_id>] [<rep_id>] [--post <pst_id>] [--reply <rep_id>] [--reason <text>] [--json]`
pub(crate) async fn cmd_reply_moderate(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    action: ReplyModAction,
) -> Result<(), CliError> {
    let label = action.command_label();
    let action_str = action.as_str();

    let mut pos_post_id: Option<String> = None;
    let mut pos_reply_id: Option<String> = None;
    let mut flag_post_id: Option<String> = None;
    let mut flag_reply_id: Option<String> = None;
    let mut reason: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("post") => {
                if flag_post_id.is_some() {
                    return Err(bad_input("--post specified more than once"));
                }
                flag_post_id = Some(next_str(parser)?);
            }
            Long("reply") => {
                if flag_reply_id.is_some() {
                    return Err(bad_input("--reply specified more than once"));
                }
                flag_reply_id = Some(next_str(parser)?);
            }
            Long("reason") => {
                if reason.is_some() {
                    return Err(bad_input("--reason specified more than once"));
                }
                reason = Some(next_str(parser)?);
            }
            Value(v) if pos_post_id.is_none() && flag_post_id.is_none() => {
                pos_post_id = Some(v.to_string_lossy().into_owned());
            }
            Value(v) if pos_reply_id.is_none() && flag_reply_id.is_none() => {
                pos_reply_id = Some(v.to_string_lossy().into_owned());
            }
            other => return Err(crate::unexpected_arg_err(label, other)),
        }
    }

    let post_id = match (pos_post_id, flag_post_id) {
        (Some(_), Some(_)) => {
            return Err(bad_input(
                "specify post ID either positionally or with --post, not both",
            ));
        }
        (Some(id), None) | (None, Some(id)) => id,
        (None, None) => {
            return Err(bad_input(format!(
                "usage: hgy {label} <pst_id> <rep_id> [--reason <text>]"
            )));
        }
    };
    let reply_id = match (pos_reply_id, flag_reply_id) {
        (Some(_), Some(_)) => {
            return Err(bad_input(
                "specify reply ID either positionally or with --reply, not both",
            ));
        }
        (Some(id), None) | (None, Some(id)) => id,
        (None, None) => {
            return Err(bad_input(format!(
                "usage: hgy {label} <pst_id> <rep_id> [--reason <text>]"
            )));
        }
    };

    screen_outbound_arg(&post_id)?;
    screen_outbound_arg(&reply_id)?;
    let post_raw = parse_typed_id(IdKind::Post, &post_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let reply_raw = parse_typed_id(IdKind::Reply, &reply_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let clean_reason = match reason {
        Some(raw) => {
            scan_outbound_dlp(&raw)?;
            if raw.len() > MAX_RAW_MODERATION_REASON_BYTES {
                return Err(bad_input(format!(
                    "--reason exceeds maximum pre-NFKC size of {MAX_RAW_MODERATION_REASON_BYTES} bytes"
                )));
            }
            let clean = sanitize_pure_text(&raw)?;
            let trimmed = clean.trim().to_string();
            scan_outbound_dlp(&trimmed)?;
            if trimmed.len() > MAX_MODERATION_REASON_BYTES {
                return Err(bad_input(format!(
                    "--reason must be at most {MAX_MODERATION_REASON_BYTES} bytes after normalization"
                )));
            }
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        }
        None => None,
    };

    enforce_pre_send_hook(
        opts,
        label,
        &reply_id,
        json!({
            "post_id": post_id,
            "reply_id": reply_id,
            "action": action_str,
            "reason": clean_reason,
        }),
    )
    .await?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let dev_signer = ks.device_signer().map_err(keystore_err)?;
    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_reply_moderate_v2_bytes(
        CipherSuiteId::MlDsa87,
        post_raw,
        reply_raw,
        action_str,
        clean_reason.as_deref(),
        signed_at_ms,
        &nonce,
    );
    let sig = dev_signer
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = ModerateReplyRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        reason: clean_reason,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };

    let client = BbaHttpClient::from_opts(opts);
    let _ = client
        .ensure_session_token(&mut ks, &opts.keystore_path, pass)
        .await?;

    let path = format!(
        "/v1/posts/{}/replies/{}/{action_str}",
        percent_encode(&post_id),
        percent_encode(&reply_id),
    );
    match client
        .authed_post_json::<_, ModerateReplyResponseDto>(
            &path,
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await
    {
        Ok(resp) => {
            if opts.json_output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&resp).unwrap_or_default()
                );
            } else {
                match action {
                    ReplyModAction::Approve => println!(
                        "Approved reply {} on {}",
                        resp.reply_id, resp.post_id
                    ),
                    ReplyModAction::Hide => println!(
                        "Hid reply {} on {}",
                        resp.reply_id, resp.post_id
                    ),
                    ReplyModAction::Remove => println!(
                        "Removed reply {} on {} (removed_count={})",
                        resp.reply_id, resp.post_id, resp.removed_count
                    ),
                }
            }
            Ok(())
        }
        Err(err) if is_ambiguous_write_error(&err) => Err(mark_write_outcome_error(
            err,
            false,
            format!(
                "Reply moderation ({action_str}) outcome for `{reply_id}` on `{post_id}` is uncertain. Inspect `hgy read {post_id} --tree` and `hgy reply pending {post_id}` before retrying."
            ),
        )),
        Err(err) => Err(err),
    }
}
