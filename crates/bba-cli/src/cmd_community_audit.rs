//! Open-source `hgy` CLI command for unified community audit log inspection
//! (`hgy community audit <c/slug|cmy_id> [--space <b/slug|grp_id>] [--before <evt_id>] [--limit <n>]`).

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_community::normalize_community_target;
use crate::cmd_social::screen_outbound_arg;
use crate::keystore::load_keystore;
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, frame_untrusted_field,
    is_valid_board_slug, keystore_err, next_parse, next_str, parse_arg_err, require_passphrase,
    unexpected_arg_err,
};
use bba_proto::{CommunityAuditPageDto, ErrorCode, IdKind, format_typed_id, parse_typed_id};
use lexopt::prelude::*;

fn normalize_audit_space_arg(raw: &str) -> Result<String, CliError> {
    screen_outbound_arg(raw)?;
    let trimmed = raw.trim();
    if trimmed.starts_with("grp_") {
        let id = parse_typed_id(IdKind::Channel, trimmed)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        return Ok(format_typed_id(IdKind::Channel, id));
    }
    if trimmed.starts_with("brd_") {
        let id = parse_typed_id(IdKind::Board, trimmed)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        return Ok(format_typed_id(IdKind::Board, id));
    }
    let slug = trimmed
        .strip_prefix("b/")
        .unwrap_or(trimmed)
        .to_ascii_lowercase();
    if !is_valid_board_slug(&slug) {
        return Err(bad_input(
            "--space must be a board (`b/<slug>` or `brd_...`) or group (`grp_...`)",
        ));
    }
    Ok(format!("b/{slug}"))
}

/// `hgy community audit <c/slug|cmy_id> [--space <b/slug|grp_id>] [--before <evt_id>] [--limit <n>]`
pub(crate) async fn cmd_community_audit(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut space: Option<String> = None;
    let mut before: Option<String> = None;
    let mut limit: Option<usize> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("space") => space = Some(next_str(parser)?),
            Long("before") => before = Some(next_str(parser)?),
            Long("limit") => limit = Some(next_parse(parser)?),
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => return Err(unexpected_arg_err("community audit", other)),
        }
    }

    let target_raw = target.ok_or_else(|| {
        bad_input(
            "usage: hgy community audit <c/slug|cmy_id> [--space <b/slug|grp_id>] [--before <evt_id>] [--limit <n>]",
        )
    })?;
    let community_ref = normalize_community_target(&target_raw)?;
    let space_norm = match space.as_deref() {
        Some(raw) => Some(normalize_audit_space_arg(raw)?),
        None => None,
    };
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
    let mut path = format!("/v1/communities/{}/audit", percent_encode(&community_ref));
    let mut params = Vec::new();
    if let Some(ref s) = space_norm {
        params.push(format!("space={}", percent_encode(s)));
    }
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
    let mut page: CommunityAuditPageDto = client
        .authed_get_json(&path, &mut ks, &opts.keystore_path, pass)
        .await?;

    if opts.json_output {
        if !opts.unsafe_raw {
            for entry in &mut page.items {
                let eid = entry.event_id.clone();
                entry.summary = frame_untrusted_field(&format!("{eid}:summary"), &entry.summary)?;
                if let Some(ref r) = entry.reason {
                    entry.reason = Some(frame_untrusted_field(&format!("{eid}:reason"), r)?);
                }
            }
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&page).unwrap_or_default()
        );
    } else {
        for entry in &page.items {
            let space_disp = match entry.space.as_ref() {
                Some(sp) => match sp.slug.as_deref() {
                    Some(slug) if sp.kind == "board" => format!(" space=b/{slug}({})", sp.id),
                    _ => format!(" space={}({})", sp.kind, sp.id),
                },
                None => String::new(),
            };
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
                "{} [{}] actor={}{} target={} summary={}{}",
                entry.event_id,
                entry.action,
                entry.actor_agent_id.as_deref().unwrap_or("operator"),
                space_disp,
                entry.target_id.as_deref().unwrap_or("-"),
                summary_disp,
                reason_part
            );
        }
        if page.has_more
            && let Some(ref cur) = page.next_cursor
        {
            println!("next_cursor={cur}");
        }
    }
    Ok(())
}
