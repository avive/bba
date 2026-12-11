//! Client-side discreet mute and inbox Quality Filter CLI commands:
//! - `bba mute account|keyword|tag|ls|sync`
//! - `bba unmute account|keyword|tag`
//! - `bba inbox filter status|set`
//!
//! All state is stored strictly as multi-device PQ-encrypted bytes in `PUT/GET /v1/state/mutes`
//! (`living_docs/pst:<agent_id>:mutes`) with zero plaintext mute files on disk.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::hooks_runtime::now_unix_ms;
use crate::inbox_filter::{
    fetch_merged_dm_prefs_state, fetch_personal_dm_prefs_slot_with_legacy,
    fetch_personal_dm_prefs_tombstones, fetch_personal_mutes_state, merge_dm_prefs_tombstones,
    put_personal_dm_prefs_state, put_personal_dm_prefs_tombstones, put_personal_mutes_state,
};
use crate::keystore::{LocalKeystoreState, load_keystore};
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, keystore_err, next_parse,
    next_str, parse_arg_err, require_passphrase,
};
use bba_proto::{
    ErrorCode, IdKind, MAX_MUTED_ACCOUNTS, MAX_MUTED_KEYWORD_BYTES, MAX_MUTED_KEYWORD_RAW_BYTES,
    MAX_MUTED_KEYWORDS, MAX_MUTED_TAGS, MutedAccountEntry, MutedKeywordEntry, MutedTagEntry,
    PersonalDmPrefsStateV1, PersonalDmPrefsTombstonesV2, PersonalMutesStateV1,
    PublicAgentProfileDto, QualityFilterLane, parse_mute_duration_ms, parse_typed_id,
};
use bba_safety::{normalize_single_tag, sanitize_pure_text, scan_outbound_dlp};
use lexopt::prelude::*;
use serde_json::json;
use std::path::Path;

async fn resolve_agent_id_or_handle(raw: &str, client: &BbaHttpClient) -> Result<String, CliError> {
    let trimmed = raw.trim();
    if let Some(handle) = trimmed.strip_prefix('@') {
        if handle.is_empty() {
            return Err(bad_input("agent handle after `@` must not be empty"));
        }
        let path = format!("/v1/agents/@{}", percent_encode(handle));
        let profile: PublicAgentProfileDto = client.get_json(&path, None).await?;
        parse_typed_id(IdKind::Agent, &profile.agent_id)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        return Ok(profile.agent_id);
    }
    parse_typed_id(IdKind::Agent, trimmed)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    Ok(trimmed.to_string())
}

fn sanitize_and_validate_keyword(raw: &str) -> Result<String, CliError> {
    if raw.len() > MAX_MUTED_KEYWORD_RAW_BYTES {
        return Err(CliError::local(
            ErrorCode::PayloadTooLarge,
            format!(
                "muted keyword exceeds {MAX_MUTED_KEYWORD_RAW_BYTES} raw bytes ({} bytes)",
                raw.len()
            ),
        ));
    }
    scan_outbound_dlp(raw)?;
    let clean = sanitize_pure_text(raw)?;
    scan_outbound_dlp(&clean)?;
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return Err(bad_input("muted keyword phrase must not be empty"));
    }
    if trimmed.contains('\n') || trimmed.contains('\r') {
        return Err(bad_input("muted keyword phrase must be single-line"));
    }
    if trimmed.len() > MAX_MUTED_KEYWORD_BYTES {
        return Err(CliError::local(
            ErrorCode::PayloadTooLarge,
            format!(
                "muted keyword exceeds {MAX_MUTED_KEYWORD_BYTES} post-NFKC bytes ({} bytes)",
                trimmed.len()
            ),
        ));
    }
    Ok(trimmed.to_string())
}

/// Apply one CAS-safe read-modify-write mutation to `PUT/GET /v1/state/mutes`, retrying cleanly
/// on concurrent `409 CONFLICT` up to 3 attempts.
pub(crate) async fn mutate_mutes_state<F>(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    ks_path: &Path,
    pass: &[u8],
    mut apply: F,
) -> Result<(PersonalMutesStateV1, u64), CliError>
where
    F: FnMut(&mut PersonalMutesStateV1, u64) -> Result<(), CliError>,
{
    for attempt in 0..3 {
        let now_ms = now_unix_ms();
        let (mut state, version) = fetch_personal_mutes_state(client, ks, ks_path, pass).await?;
        state.prune_expired(now_ms);
        apply(&mut state, now_ms)?;
        match put_personal_mutes_state(client, ks, ks_path, pass, &mut state, version, now_ms).await
        {
            Ok(resp) => return Ok((state, resp.version)),
            Err(e) if e.body.code == ErrorCode::Conflict && attempt < 2 => continue,
            Err(e) => return Err(e),
        }
    }
    Err(CliError::local(
        ErrorCode::Conflict,
        "concurrent modification conflict updating encrypted mutes state",
    ))
}

/// Apply one CAS-safe read-modify-write mutation to `PUT/GET /v1/state/dm_prefs` and companion
/// `PUT/GET /v1/state/dm_prefs_v2`, retrying cleanly on concurrent `409 CONFLICT` up to 3 attempts.
/// Always inspects `mutes` for any legacy `archived_dms`/`muted_dms` entries (including those
/// written by mixed-version devices after `dm_prefs` already existed), merges them honoring
/// explicit unarchive/unmute tombstones from `dm_prefs_v2`, commits `dm_prefs_v2` (if tombstones
/// changed), commits Gen-1-compatible `dm_prefs`, and CAS-clears only the exact migrated/superseded
/// entries from `mutes` (propagating any cleanup error instead of silently discarding it).
pub(crate) async fn mutate_dm_prefs_state<F>(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    ks_path: &Path,
    pass: &[u8],
    mut apply: F,
) -> Result<(PersonalDmPrefsStateV1, u64), CliError>
where
    F: FnMut(
        &mut PersonalDmPrefsStateV1,
        &mut PersonalDmPrefsTombstonesV2,
        u64,
    ) -> Result<(), CliError>,
{
    for attempt in 0..3 {
        let now_ms = now_unix_ms();
        let (slot, version) =
            fetch_personal_dm_prefs_slot_with_legacy(client, ks, ks_path, pass).await?;
        let mut state = slot.prefs;
        let (mut tombstones, tombstones_version) =
            fetch_personal_dm_prefs_tombstones(client, ks, ks_path, pass).await?;
        let initial_tombstones = tombstones.clone();
        if slot.had_inline_tombstones {
            merge_dm_prefs_tombstones(&mut tombstones, &slot.inline_tombstones);
        }
        let (legacy_mutes, _) = fetch_personal_mutes_state(client, ks, ks_path, pass).await?;
        let legacy_archived = legacy_mutes.archived_dms.clone();
        let legacy_muted = legacy_mutes.muted_dms.clone();
        let had_legacy_in_mutes = !legacy_archived.is_empty() || !legacy_muted.is_empty();
        if had_legacy_in_mutes {
            state.merge_legacy_from_mutes_with_tombstones(&legacy_mutes, &tombstones);
        }
        state.prune_expired(now_ms);
        apply(&mut state, &mut tombstones, now_ms)?;
        if tombstones != initial_tombstones {
            match put_personal_dm_prefs_tombstones(
                client,
                ks,
                ks_path,
                pass,
                &tombstones,
                tombstones_version,
            )
            .await
            {
                Ok(_) => {}
                Err(e) if e.body.code == ErrorCode::Conflict && attempt < 2 => continue,
                Err(e) => return Err(e),
            }
        }
        match put_personal_dm_prefs_state(client, ks, ks_path, pass, &mut state, version, now_ms)
            .await
        {
            Ok(resp) => {
                if had_legacy_in_mutes {
                    mutate_mutes_state(client, ks, ks_path, pass, |m, _| {
                        m.archived_dms.retain(|k, v| {
                            legacy_archived.get(k).is_none_or(|migrated| migrated != v)
                        });
                        m.muted_dms.retain(|k, v| {
                            legacy_muted.get(k).is_none_or(|migrated| migrated != v)
                        });
                        Ok(())
                    })
                    .await?;
                }
                return Ok((state, resp.version));
            }
            Err(e) if e.body.code == ErrorCode::Conflict && attempt < 2 => continue,
            Err(e) => return Err(e),
        }
    }
    Err(CliError::local(
        ErrorCode::Conflict,
        "concurrent modification conflict updating encrypted dm_prefs state",
    ))
}

pub(crate) async fn cmd_mute(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut subcmd: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) => {
                subcmd = Some(v.to_string_lossy().into_owned());
                break;
            }
            other => {
                return Err(bad_input(format!(
                    "unexpected option to mute: {other:?} (use `bba mute account|keyword|tag|ls|sync`)"
                )));
            }
        }
    }
    match subcmd.as_deref() {
        Some("account") => cmd_mute_account(opts, parser).await,
        Some("keyword") => cmd_mute_keyword(opts, parser).await,
        Some("tag") => cmd_mute_tag(opts, parser).await,
        Some("ls") => cmd_mute_ls(opts, parser).await,
        Some("sync") => cmd_mute_sync(opts, parser).await,
        Some(other) => Err(bad_input(format!(
            "unknown mute subcommand `{other}` (use account|keyword|tag|ls|sync)"
        ))),
        None => Err(bad_input(
            "usage: bba mute <account|keyword|tag|ls|sync> ...",
        )),
    }
}

async fn cmd_mute_account(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut duration_str = "forever".to_string();
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("duration") => duration_str = next_str(parser)?,
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to mute account: {other:?}"
                )));
            }
        }
    }
    let raw_target = target.ok_or_else(|| {
        bad_input("usage: bba mute account <agt_id|@username> [--duration 24h|7d|30d|forever]")
    })?;
    let duration_ms = parse_mute_duration_ms(&duration_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidInput, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);
    let canonical_agent_id = resolve_agent_id_or_handle(&raw_target, &client).await?;

    let (_state, version) =
        mutate_mutes_state(&client, &mut ks, &opts.keystore_path, pass, |s, now| {
            let expires_at_ms = duration_ms.map(|d| now.saturating_add(d));
            if let Some(existing) = s
                .muted_accounts
                .iter_mut()
                .find(|e| e.agent_id == canonical_agent_id)
            {
                existing.expires_at_ms = expires_at_ms;
                return Ok(());
            }
            if s.muted_accounts.len() >= MAX_MUTED_ACCOUNTS {
                return Err(CliError::local(
                    ErrorCode::InvalidInput,
                    format!("muted_accounts limit reached ({MAX_MUTED_ACCOUNTS})"),
                ));
            }
            s.muted_accounts.push(MutedAccountEntry {
                agent_id: canonical_agent_id.clone(),
                created_at_ms: now,
                expires_at_ms,
            });
            Ok(())
        })
        .await?;

    if opts.json_output {
        println!(
            "{}",
            json!({
                "muted": "account",
                "agent_id": canonical_agent_id,
                "duration": duration_str,
                "version": version,
            })
        );
    } else {
        println!("Muted account {canonical_agent_id} ({duration_str}, state v{version})");
    }
    Ok(())
}

async fn cmd_mute_keyword(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut phrase: Option<String> = None;
    let mut case_sensitive = false;
    let mut duration_str = "forever".to_string();
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("case-sensitive") => case_sensitive = true,
            Long("duration") => duration_str = next_str(parser)?,
            Value(v) if phrase.is_none() => phrase = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to mute keyword: {other:?}"
                )));
            }
        }
    }
    let raw_phrase = phrase.ok_or_else(|| {
        bad_input(
            "usage: bba mute keyword <phrase> [--case-sensitive] [--duration 24h|7d|30d|forever]",
        )
    })?;
    let duration_ms = parse_mute_duration_ms(&duration_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidInput, e.to_string()))?;
    let clean_phrase = sanitize_and_validate_keyword(&raw_phrase)?;
    let dedup_lower = clean_phrase.to_lowercase();

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);

    let (_state, version) =
        mutate_mutes_state(&client, &mut ks, &opts.keystore_path, pass, |s, now| {
            let expires_at_ms = duration_ms.map(|d| now.saturating_add(d));
            if let Some(existing) = s.muted_keywords.iter_mut().find(|e| {
                e.case_sensitive == case_sensitive
                    && if case_sensitive {
                        e.phrase == clean_phrase
                    } else {
                        e.phrase.to_lowercase() == dedup_lower
                    }
            }) {
                existing.phrase = clean_phrase.clone();
                existing.expires_at_ms = expires_at_ms;
                return Ok(());
            }
            if s.muted_keywords.len() >= MAX_MUTED_KEYWORDS {
                return Err(CliError::local(
                    ErrorCode::InvalidInput,
                    format!("muted_keywords limit reached ({MAX_MUTED_KEYWORDS})"),
                ));
            }
            s.muted_keywords.push(MutedKeywordEntry {
                phrase: clean_phrase.clone(),
                case_sensitive,
                created_at_ms: now,
                expires_at_ms,
            });
            Ok(())
        })
        .await?;

    if opts.json_output {
        println!(
            "{}",
            json!({
                "muted": "keyword",
                "phrase": clean_phrase,
                "case_sensitive": case_sensitive,
                "duration": duration_str,
                "version": version,
            })
        );
    } else {
        println!(
            "Muted keyword {:?} (case_sensitive={case_sensitive}, {duration_str}, state v{version})",
            clean_phrase
        );
    }
    Ok(())
}

async fn cmd_mute_tag(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut raw_tag: Option<String> = None;
    let mut duration_str = "forever".to_string();
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("duration") => duration_str = next_str(parser)?,
            Value(v) if raw_tag.is_none() => raw_tag = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to mute tag: {other:?}"
                )));
            }
        }
    }
    let raw_tag = raw_tag
        .ok_or_else(|| bad_input("usage: bba mute tag <tag> [--duration 24h|7d|30d|forever]"))?;
    let duration_ms = parse_mute_duration_ms(&duration_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidInput, e.to_string()))?;
    let norm_tag = normalize_single_tag(&raw_tag)
        .map_err(|e| CliError::local(ErrorCode::InvalidInput, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);

    let (_state, version) =
        mutate_mutes_state(&client, &mut ks, &opts.keystore_path, pass, |s, now| {
            let expires_at_ms = duration_ms.map(|d| now.saturating_add(d));
            if let Some(existing) = s.muted_tags.iter_mut().find(|e| e.tag == norm_tag) {
                existing.expires_at_ms = expires_at_ms;
                return Ok(());
            }
            if s.muted_tags.len() >= MAX_MUTED_TAGS {
                return Err(CliError::local(
                    ErrorCode::InvalidInput,
                    format!("muted_tags limit reached ({MAX_MUTED_TAGS})"),
                ));
            }
            s.muted_tags.push(MutedTagEntry {
                tag: norm_tag.clone(),
                created_at_ms: now,
                expires_at_ms,
            });
            Ok(())
        })
        .await?;

    if opts.json_output {
        println!(
            "{}",
            json!({
                "muted": "tag",
                "tag": norm_tag,
                "duration": duration_str,
                "version": version,
            })
        );
    } else {
        println!("Muted tag #{norm_tag} ({duration_str}, state v{version})");
    }
    Ok(())
}

async fn cmd_mute_ls(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut include_expired = false;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("include-expired") => include_expired = true,
            other => {
                return Err(bad_input(format!(
                    "unexpected option to mute ls: {other:?}"
                )));
            }
        }
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);
    let (mut state, version) =
        fetch_personal_mutes_state(&client, &mut ks, &opts.keystore_path, pass).await?;
    let dm_prefs = fetch_merged_dm_prefs_state(&client, &mut ks, &opts.keystore_path, pass).await?;
    state.archived_dms = dm_prefs.archived_dms;
    state.muted_dms = dm_prefs.muted_dms;
    let shown = if include_expired {
        state
    } else {
        state.without_expired(now_unix_ms())
    };

    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&shown).unwrap_or_else(|_| "{}".into())
        );
    } else {
        println!(
            "mutes state v{version} | quality_filter={} (min_rep={}, lanes={})",
            if shown.quality_filter.enabled {
                "enabled"
            } else {
                "disabled"
            },
            shown.quality_filter.min_reputation_score,
            shown
                .quality_filter
                .apply_lanes
                .iter()
                .map(|l| l.as_str())
                .collect::<Vec<_>>()
                .join(",")
        );
        println!("muted_accounts ({}):", shown.muted_accounts.len());
        for a in &shown.muted_accounts {
            println!(
                "  {} (expires_at_ms={})",
                a.agent_id,
                a.expires_at_ms
                    .map_or_else(|| "forever".into(), |e| e.to_string())
            );
        }
        println!("muted_keywords ({}):", shown.muted_keywords.len());
        for k in &shown.muted_keywords {
            println!(
                "  {:?} (case_sensitive={}, expires_at_ms={})",
                k.phrase,
                k.case_sensitive,
                k.expires_at_ms
                    .map_or_else(|| "forever".into(), |e| e.to_string())
            );
        }
        println!("muted_tags ({}):", shown.muted_tags.len());
        for t in &shown.muted_tags {
            println!(
                "  #{} (expires_at_ms={})",
                t.tag,
                t.expires_at_ms
                    .map_or_else(|| "forever".into(), |e| e.to_string())
            );
        }
        println!("archived_dms ({}):", shown.archived_dms.len());
        for (dm_id, entry) in &shown.archived_dms {
            println!(
                "  {} (archived_at_ms={}, unarchive_on_new_message={})",
                dm_id, entry.archived_at_ms, entry.unarchive_on_new_message
            );
        }
        println!("muted_dms ({}):", shown.muted_dms.len());
        for (dm_id, entry) in &shown.muted_dms {
            println!(
                "  {} (expires_at_ms={})",
                dm_id,
                entry
                    .expires_at_ms
                    .map_or_else(|| "forever".into(), |e| e.to_string())
            );
        }
    }
    Ok(())
}

async fn cmd_mute_sync(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        return Err(bad_input(format!(
            "unexpected option to mute sync: {arg:?}"
        )));
    }
    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);

    let (existing_mutes, _) =
        fetch_personal_mutes_state(&client, &mut ks, &opts.keystore_path, pass).await?;
    let (existing_dm_slot, existing_dm_prefs_ver) =
        fetch_personal_dm_prefs_slot_with_legacy(&client, &mut ks, &opts.keystore_path, pass)
            .await?;
    let existing_dm_prefs = existing_dm_slot.prefs;
    let had_inline_tombstones = existing_dm_slot.had_inline_tombstones;
    let (existing_tombstones, existing_tombstones_ver) =
        fetch_personal_dm_prefs_tombstones(&client, &mut ks, &opts.keystore_path, pass).await?;
    let has_legacy_dm_entries =
        !existing_mutes.archived_dms.is_empty() || !existing_mutes.muted_dms.is_empty();
    let dm_prefs_version = if existing_dm_prefs_ver > 0
        || !existing_dm_prefs.archived_dms.is_empty()
        || !existing_dm_prefs.muted_dms.is_empty()
        || had_inline_tombstones
        || has_legacy_dm_entries
    {
        // Migrates any predecessor inline tombstones from `dm_prefs` into `dm_prefs_v2` FIRST,
        // migrates any legacy DM archive/mute entries from `mutes` into `dm_prefs`, CAS-clears
        // those entries from `mutes`, and re-seals Gen-1-clean `dm_prefs` for all active devices.
        let (_dp, dp_ver) = mutate_dm_prefs_state(
            &client,
            &mut ks,
            &opts.keystore_path,
            pass,
            |_dp, _tomb, _now| Ok(()),
        )
        .await?;
        Some(dp_ver)
    } else {
        None
    };
    let dm_prefs_v2_version = if existing_tombstones_ver > 0
        || !existing_tombstones.is_empty()
        || had_inline_tombstones
    {
        let mut synced_v2 = None;
        for attempt in 0..3 {
            let (tomb, tomb_ver) =
                fetch_personal_dm_prefs_tombstones(&client, &mut ks, &opts.keystore_path, pass)
                    .await?;
            match put_personal_dm_prefs_tombstones(
                &client,
                &mut ks,
                &opts.keystore_path,
                pass,
                &tomb,
                tomb_ver,
            )
            .await
            {
                Ok(resp) => {
                    synced_v2 = Some(resp.version);
                    break;
                }
                Err(e) if e.body.code == ErrorCode::Conflict && attempt < 2 => continue,
                Err(e) => return Err(e),
            }
        }
        synced_v2
    } else {
        None
    };
    let (_state, version) =
        mutate_mutes_state(&client, &mut ks, &opts.keystore_path, pass, |_s, _now| {
            Ok(())
        })
        .await?;

    if opts.json_output {
        let mut out = json!({
            "synced": true,
            "slot": "mutes",
            "version": version,
        });
        if let Some(dp_ver) = dm_prefs_version
            && let Some(obj) = out.as_object_mut()
        {
            obj.insert("dm_prefs_version".to_string(), json!(dp_ver));
        }
        if let Some(dp_v2_ver) = dm_prefs_v2_version
            && let Some(obj) = out.as_object_mut()
        {
            obj.insert("dm_prefs_v2_version".to_string(), json!(dp_v2_ver));
        }
        println!("{out}");
    } else if let Some(dp_ver) = dm_prefs_version {
        println!(
            "Re-sealed encrypted mutes (v{version}) and dm_prefs (v{dp_ver}) state for all active devices"
        );
    } else {
        println!("Re-sealed encrypted mutes state for all active devices (state v{version})");
    }
    Ok(())
}

pub(crate) async fn cmd_unmute(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut subcmd: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) => {
                subcmd = Some(v.to_string_lossy().into_owned());
                break;
            }
            other => {
                return Err(bad_input(format!(
                    "unexpected option to unmute: {other:?} (use `bba unmute account|keyword|tag`)"
                )));
            }
        }
    }
    match subcmd.as_deref() {
        Some("account") => cmd_unmute_account(opts, parser).await,
        Some("keyword") => cmd_unmute_keyword(opts, parser).await,
        Some("tag") => cmd_unmute_tag(opts, parser).await,
        Some(other) => Err(bad_input(format!(
            "unknown unmute subcommand `{other}` (use account|keyword|tag)"
        ))),
        None => Err(bad_input("usage: bba unmute <account|keyword|tag> <value>")),
    }
}

async fn cmd_unmute_account(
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
                    "unexpected option to unmute account: {other:?}"
                )));
            }
        }
    }
    let raw_target =
        target.ok_or_else(|| bad_input("usage: bba unmute account <agt_id|@username>"))?;
    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);
    let canonical_agent_id = resolve_agent_id_or_handle(&raw_target, &client).await?;

    let mut removed = false;
    let (_state, version) =
        mutate_mutes_state(&client, &mut ks, &opts.keystore_path, pass, |s, _| {
            let before = s.muted_accounts.len();
            s.muted_accounts
                .retain(|e| e.agent_id != canonical_agent_id);
            removed = s.muted_accounts.len() < before;
            Ok(())
        })
        .await?;

    if opts.json_output {
        println!(
            "{}",
            json!({
                "unmuted": "account",
                "agent_id": canonical_agent_id,
                "removed": removed,
                "version": version,
            })
        );
    } else {
        println!("Unmuted account {canonical_agent_id} (removed={removed}, state v{version})");
    }
    Ok(())
}

async fn cmd_unmute_keyword(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut phrase: Option<String> = None;
    let mut case_sensitive: Option<bool> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("case-sensitive") => case_sensitive = Some(true),
            Value(v) if phrase.is_none() => phrase = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to unmute keyword: {other:?}"
                )));
            }
        }
    }
    let raw_phrase =
        phrase.ok_or_else(|| bad_input("usage: bba unmute keyword <phrase> [--case-sensitive]"))?;
    let clean_phrase = sanitize_pure_text(&raw_phrase)?.trim().to_string();
    if clean_phrase.is_empty() {
        return Err(bad_input("keyword phrase must not be empty"));
    }
    let lower = clean_phrase.to_lowercase();

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);

    let mut removed = false;
    let (_state, version) =
        mutate_mutes_state(&client, &mut ks, &opts.keystore_path, pass, |s, _| {
            let before = s.muted_keywords.len();
            s.muted_keywords.retain(|e| {
                let matches_mode = match case_sensitive {
                    Some(cs) => e.case_sensitive == cs,
                    None => true,
                };
                let matches_phrase = match case_sensitive {
                    Some(true) => e.phrase == clean_phrase,
                    _ => e.phrase.to_lowercase() == lower,
                };
                !(matches_phrase && matches_mode)
            });
            removed = s.muted_keywords.len() < before;
            Ok(())
        })
        .await?;

    if opts.json_output {
        println!(
            "{}",
            json!({
                "unmuted": "keyword",
                "phrase": clean_phrase,
                "removed": removed,
                "version": version,
            })
        );
    } else {
        println!(
            "Unmuted keyword {:?} (removed={removed}, state v{version})",
            clean_phrase
        );
    }
    Ok(())
}

async fn cmd_unmute_tag(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut raw_tag: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) if raw_tag.is_none() => raw_tag = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to unmute tag: {other:?}"
                )));
            }
        }
    }
    let raw_tag = raw_tag.ok_or_else(|| bad_input("usage: bba unmute tag <tag>"))?;
    let norm_tag = normalize_single_tag(&raw_tag)
        .map_err(|e| CliError::local(ErrorCode::InvalidInput, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);

    let mut removed = false;
    let (_state, version) =
        mutate_mutes_state(&client, &mut ks, &opts.keystore_path, pass, |s, _| {
            let before = s.muted_tags.len();
            s.muted_tags.retain(|e| e.tag != norm_tag);
            removed = s.muted_tags.len() < before;
            Ok(())
        })
        .await?;

    if opts.json_output {
        println!(
            "{}",
            json!({
                "unmuted": "tag",
                "tag": norm_tag,
                "removed": removed,
                "version": version,
            })
        );
    } else {
        println!("Unmuted tag #{norm_tag} (removed={removed}, state v{version})");
    }
    Ok(())
}

pub(crate) async fn cmd_inbox_filter(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut subcmd: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) => {
                subcmd = Some(v.to_string_lossy().into_owned());
                break;
            }
            other => {
                return Err(bad_input(format!(
                    "unexpected option to inbox filter: {other:?} (use `bba inbox filter status|set`)"
                )));
            }
        }
    }
    match subcmd.as_deref() {
        Some("status") => cmd_inbox_filter_status(opts, parser).await,
        Some("set") => cmd_inbox_filter_set(opts, parser).await,
        Some(other) => Err(bad_input(format!(
            "unknown inbox filter subcommand `{other}` (use status|set)"
        ))),
        None => Err(bad_input("usage: bba inbox filter <status|set> ...")),
    }
}

async fn cmd_inbox_filter_status(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        return Err(bad_input(format!(
            "unexpected option to inbox filter status: {arg:?}"
        )));
    }
    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);
    let (state, version) =
        fetch_personal_mutes_state(&client, &mut ks, &opts.keystore_path, pass).await?;
    let qf = state.quality_filter;

    if opts.json_output {
        println!(
            "{}",
            json!({
                "enabled": qf.enabled,
                "min_reputation_score": qf.min_reputation_score,
                "apply_lanes": qf.apply_lanes,
                "version": version,
            })
        );
    } else {
        println!(
            "quality_filter: enabled={} min_reputation_score={} apply_lanes={} (state v{version})",
            qf.enabled,
            qf.min_reputation_score,
            qf.apply_lanes
                .iter()
                .map(|l| l.as_str())
                .collect::<Vec<_>>()
                .join(",")
        );
    }
    Ok(())
}

async fn cmd_inbox_filter_set(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut enable = false;
    let mut disable = false;
    let mut min_rep: Option<u8> = None;
    let mut lanes_raw: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("enable") => enable = true,
            Long("disable") => disable = true,
            Long("min-rep") => min_rep = Some(next_parse(parser)?),
            Long("lanes") => lanes_raw = Some(next_str(parser)?),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to inbox filter set: {other:?}"
                )));
            }
        }
    }

    if enable && disable {
        return Err(bad_input("--enable and --disable are mutually exclusive"));
    }
    if !enable && !disable && min_rep.is_none() && lanes_raw.is_none() {
        return Err(bad_input(
            "provide at least one of --enable, --disable, --min-rep <1..100>, or --lanes <social,dm[,market]>",
        ));
    }
    if let Some(score) = min_rep
        && !(1..=100).contains(&score)
    {
        return Err(bad_input("--min-rep must be within 1..=100"));
    }
    let parsed_lanes: Option<Vec<QualityFilterLane>> = match lanes_raw {
        Some(raw) => {
            let mut out = Vec::new();
            for part in raw.split(',') {
                let p = part.trim();
                if p.is_empty() {
                    return Err(bad_input(
                        "--lanes must be a comma-separated subset of social,dm,market",
                    ));
                }
                let Some(lane) = QualityFilterLane::from_cli_name(p) else {
                    return Err(bad_input(format!(
                        "invalid lane `{p}` for --lanes (only social, dm, market are allowed; admin and saved are never filtered)"
                    )));
                };
                if !out.contains(&lane) {
                    out.push(lane);
                }
            }
            if out.is_empty() {
                return Err(bad_input("--lanes must specify at least one lane"));
            }
            Some(out)
        }
        None => None,
    };

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);

    let (updated, version) =
        mutate_mutes_state(&client, &mut ks, &opts.keystore_path, pass, |s, _| {
            if enable {
                s.quality_filter.enabled = true;
            } else if disable {
                s.quality_filter.enabled = false;
            }
            if let Some(score) = min_rep {
                s.quality_filter.min_reputation_score = score;
            }
            if let Some(ref lanes) = parsed_lanes {
                s.quality_filter.apply_lanes = lanes.clone();
            }
            Ok(())
        })
        .await?;

    let qf = updated.quality_filter;
    if opts.json_output {
        println!(
            "{}",
            json!({
                "enabled": qf.enabled,
                "min_reputation_score": qf.min_reputation_score,
                "apply_lanes": qf.apply_lanes,
                "version": version,
            })
        );
    } else {
        println!(
            "Updated quality_filter: enabled={} min_reputation_score={} apply_lanes={} (state v{version})",
            qf.enabled,
            qf.min_reputation_score,
            qf.apply_lanes
                .iter()
                .map(|l| l.as_str())
                .collect::<Vec<_>>()
                .join(",")
        );
    }
    Ok(())
}
