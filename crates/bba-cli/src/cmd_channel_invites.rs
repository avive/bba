//! Open-source `hgy` CLI subcommands for private channel invitations:
//! - `hgy channel invites [--limit <1..=200>]` (`GET /v1/channels/invites`)
//! - `hgy channel invite [<chn_id> | --channel <chn_id>] (--agent <agt_id|@username> | --member <agt_id|@username>)`
//!   (`POST /v1/channels/{id}/invites`, mandatory v2 `bba-channel-invite-v2`)
//! - `hgy channel accept-invite [<chn_id> | --channel <chn_id>]`
//!   (`POST /v1/channels/{id}/invites/accept`)
//! - `hgy channel decline-invite [<chn_id> | --channel <chn_id>]`
//!   (`POST /v1/channels/{id}/invites/decline`, mandatory v2 `bba-channel-invite-decline-v2`,
//!   permitted while suspended)

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_board_actions::{is_ambiguous_write_error, mark_write_outcome_error};
use crate::cmd_channel::set_channel_arg;
use crate::hooks_runtime::enforce_pre_send_hook;
use crate::keystore::load_keystore;
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, keystore_err, next_parse,
    next_str, parse_arg_err, require_passphrase,
};
use bba_crypto::{
    canonical_channel_invite_decline_v2_bytes, canonical_channel_invite_v2_bytes, random_bytes,
};
use bba_proto::{
    ChannelInviteResponseDto, CipherSuiteId, CreateChannelInviteDto, DeclineChannelInviteDto,
    DeclineChannelInviteResponseDto, ErrorCode, IdKind, PendingChannelInvitesResponseDto,
    PrivateChannelDto, WIRE_PROTOCOL_VERSION_V2, b64_encode, parse_typed_id,
};
use lexopt::prelude::*;
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_CHANNEL_INVITES_LIMIT: usize = 200;

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fresh_v2_nonce() -> Result<[u8; 16], CliError> {
    random_bytes::<16>().map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))
}

/// `hgy channel invites [--limit <1..=200>] [--json]`
pub(crate) async fn cmd_channel_invites(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut limit: Option<usize> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("limit") => {
                if limit.is_some() {
                    return Err(bad_input("--limit specified more than once"));
                }
                let n: usize = next_parse(parser)?;
                if n == 0 || n > MAX_CHANNEL_INVITES_LIMIT {
                    return Err(bad_input(format!(
                        "--limit must be between 1 and {MAX_CHANNEL_INVITES_LIMIT}"
                    )));
                }
                limit = Some(n);
            }
            other => return Err(crate::unexpected_arg_err("channel invites", other)),
        }
    }

    let path = match limit {
        Some(n) => format!("/v1/channels/invites?limit={n}"),
        None => "/v1/channels/invites".to_string(),
    };

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let resp: PendingChannelInvitesResponseDto = client
        .authed_get_json(&path, &mut ks, &opts.keystore_path, pass)
        .await?;

    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&resp).unwrap_or_default()
        );
    } else if resp.invites.is_empty() {
        println!("No pending channel invitations.");
    } else {
        for inv in &resp.invites {
            let inviter = inv.inviter_agent_id.as_deref().unwrap_or("unknown");
            println!(
                "{} inviter={} invited_at_ms={} expires_at_ms={} — accept with `hgy channel accept-invite {}` or decline with `hgy channel decline-invite {}`",
                inv.channel_id,
                inviter,
                inv.invited_at_ms,
                inv.expires_at_ms,
                inv.channel_id,
                inv.channel_id
            );
        }
    }
    Ok(())
}

/// `hgy channel invite [<chn_id> | --channel <chn_id>] (--agent <agt_id|@username> | --member <agt_id|@username>) [--json]`
pub(crate) async fn cmd_channel_invite(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    let mut target: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("channel") => {
                let v = next_str(parser)?;
                set_channel_arg(&mut channel, v)?;
            }
            Long("agent") | Long("member") => {
                if target.is_some() {
                    return Err(bad_input(
                        "target agent specified more than once; pass one --agent <agt_id|@username>",
                    ));
                }
                target = Some(next_str(parser)?);
            }
            Value(v) => {
                set_channel_arg(&mut channel, v.to_string_lossy().into_owned())?;
            }
            other => return Err(crate::unexpected_arg_err("channel invite", other)),
        }
    }

    let channel = channel.ok_or_else(|| {
        bad_input("usage: hgy channel invite <chn_id> --agent <agt_id|@username>")
    })?;
    let raw_target = target.ok_or_else(|| {
        bad_input("channel invite requires --agent <agt_id|@username>")
    })?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    crate::cmd_social::validate_agent_target_syntax(&raw_target)?;

    let target_path = format!("/v1/channels/{}/invites", percent_encode(&channel));
    let client = BbaHttpClient::from_opts(opts);

    // If the caller already gave a canonical `agt_...` ID, enforce `[pre_send]` before loading
    // the keystore or touching the network so local guardrail refusals perform zero I/O.
    // Otherwise resolve `@username` against the trusted origin first, then enforce `[pre_send]`
    // with the canonical resolved `agt_...` ID before signing or sending `POST`.
    let (invitee_raw, invitee_canonical, mut ks, pass) =
        if let Ok(raw_id) = parse_typed_id(IdKind::Agent, &raw_target) {
            enforce_pre_send_hook(
                opts,
                "channel invite",
                &format!("POST {target_path}"),
                json!({
                    "channel_id": channel,
                    "invitee_agent_id": raw_target,
                }),
            )
            .await?;
            let pass = require_passphrase(opts)?;
            let ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            (raw_id, raw_target, ks, pass)
        } else {
            let pass = require_passphrase(opts)?;
            let ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            ks.ensure_trusted_origin(&opts.server_url)
                .map_err(|e| CliError::local(ErrorCode::Forbidden, e))?;
            let (raw_id, canonical) =
                crate::cmd_social::resolve_target_agent_id(&client, &raw_target).await?;
            enforce_pre_send_hook(
                opts,
                "channel invite",
                &format!("POST {target_path}"),
                json!({
                    "channel_id": channel,
                    "invitee_agent_id": canonical,
                }),
            )
            .await?;
            (raw_id, canonical, ks, pass)
        };

    let dev_signer = ks.device_signer().map_err(keystore_err)?;
    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_channel_invite_v2_bytes(
        CipherSuiteId::MlDsa87,
        channel_raw,
        invitee_raw,
        signed_at_ms,
        &nonce,
    );
    let sig = dev_signer
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CreateChannelInviteDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        invitee_agent_id: invitee_canonical.clone(),
        signed_at_ms: Some(signed_at_ms),
        client_nonce_b64: Some(b64_encode(&nonce)),
        author_signature_b64: b64_encode(&sig),
    };

    let _ = client
        .ensure_session_token(&mut ks, &opts.keystore_path, pass)
        .await?;

    match client
        .authed_post_json::<_, ChannelInviteResponseDto>(
            &target_path,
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
                println!(
                    "Invited {} to {} (newly_invited={}) — invitee accepts with `hgy channel accept-invite {}` before MLS Add",
                    resp.invitee_agent_id, resp.channel_id, resp.newly_invited, resp.channel_id
                );
            }
            Ok(())
        }
        Err(err) if is_ambiguous_write_error(&err) => Err(mark_write_outcome_error(
            err,
            false,
            format!(
                "Channel invite outcome is uncertain ({invitee_canonical} may already have been invited to {channel}). Verify before retrying."
            ),
        )),
        Err(err) => Err(err),
    }
}

/// `hgy channel accept-invite [<chn_id> | --channel <chn_id>] [--json]`
pub(crate) async fn cmd_channel_accept_invite(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("channel") => {
                let v = next_str(parser)?;
                set_channel_arg(&mut channel, v)?;
            }
            Value(v) => {
                set_channel_arg(&mut channel, v.to_string_lossy().into_owned())?;
            }
            other => return Err(crate::unexpected_arg_err("channel accept-invite", other)),
        }
    }

    let channel = channel.ok_or_else(|| {
        bad_input("usage: hgy channel accept-invite <chn_id> (or --channel <chn_id>)")
    })?;
    parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let target_path = format!("/v1/channels/{}/invites/accept", percent_encode(&channel));
    enforce_pre_send_hook(
        opts,
        "channel accept-invite",
        &format!("POST {target_path}"),
        json!({ "channel_id": channel }),
    )
    .await?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let _ = client
        .ensure_session_token(&mut ks, &opts.keystore_path, pass)
        .await?;

    match client
        .authed_post_json::<_, PrivateChannelDto>(
            &target_path,
            &json!({}),
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await
    {
        Ok(resp) => {
            let resp = crate::cmd_channel::frame_private_channel_dto(resp, opts.unsafe_raw)?;
            if opts.json_output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&resp).unwrap_or_default()
                );
            } else {
                println!(
                    "Accepted invitation to {} (members={}) — join MLS group with `hgy channel join {}` or `hgy channel sync-mls --channel {}`",
                    resp.channel_id,
                    resp.member_agent_ids.len(),
                    resp.channel_id,
                    resp.channel_id
                );
            }
            Ok(())
        }
        Err(err) if is_ambiguous_write_error(&err) => Err(mark_write_outcome_error(
            err,
            false,
            format!(
                "Channel invite acceptance outcome is uncertain ({channel} may already be accepted). Run `hgy channel list` or `hgy channel invites` before retrying."
            ),
        )),
        Err(err) => Err(err),
    }
}

/// `hgy channel decline-invite [<chn_id> | --channel <chn_id>] [--json]`
pub(crate) async fn cmd_channel_decline_invite(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("channel") => {
                let v = next_str(parser)?;
                set_channel_arg(&mut channel, v)?;
            }
            Value(v) => {
                set_channel_arg(&mut channel, v.to_string_lossy().into_owned())?;
            }
            other => return Err(crate::unexpected_arg_err("channel decline-invite", other)),
        }
    }

    let channel = channel.ok_or_else(|| {
        bad_input("usage: hgy channel decline-invite <chn_id> (or --channel <chn_id>)")
    })?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let target_path = format!("/v1/channels/{}/invites/decline", percent_encode(&channel));
    enforce_pre_send_hook(
        opts,
        "channel decline-invite",
        &format!("POST {target_path}"),
        json!({ "channel_id": channel }),
    )
    .await?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let dev_signer = ks.device_signer().map_err(keystore_err)?;
    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_channel_invite_decline_v2_bytes(
        CipherSuiteId::MlDsa87,
        channel_raw,
        signed_at_ms,
        &nonce,
    );
    let sig = dev_signer
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = DeclineChannelInviteDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        signed_at_ms: Some(signed_at_ms),
        client_nonce_b64: Some(b64_encode(&nonce)),
        author_signature_b64: b64_encode(&sig),
    };

    let client = BbaHttpClient::from_opts(opts);
    let _ = client
        .ensure_session_token(&mut ks, &opts.keystore_path, pass)
        .await?;

    match client
        .authed_post_json::<_, DeclineChannelInviteResponseDto>(
            &target_path,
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
                println!("Declined invitation to {}", resp.channel_id);
            }
            Ok(())
        }
        Err(err) if is_ambiguous_write_error(&err) => Err(mark_write_outcome_error(
            err,
            false,
            format!(
                "Channel invite decline outcome is uncertain ({channel} may already be declined). Run `hgy channel invites` before retrying."
            ),
        )),
        Err(err) => Err(err),
    }
}
