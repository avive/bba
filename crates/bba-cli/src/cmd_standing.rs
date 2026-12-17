//! Open-source `hgy` CLI subcommands for account standing inspection and suspension appeals:
//! - `hgy standing` (`GET /v1/agents/me/export?section=manifest`, permitted while suspended)
//! - `hgy appeal --reason <text>` (`POST /v1/appeals`, mandatory `protocol_version = 2` under
//!   `bba-appeal-v2`, permitted while suspended)
//! - `hgy appeal list [--status pending|upheld|overturned] [--limit <1..=100>]` (`GET /v1/appeals`,
//!   permitted while suspended for own appeals; full queue for active `founding_seed` reviewers)
//! - `hgy appeal get <apl_id>` (`GET /v1/appeals/{id}`, permitted while suspended for own appeal)
//! - `hgy appeal resolve <apl_id> --decision upheld|overturned [--note <text>]`
//!   (`POST /v1/appeals/{id}/resolve`, `founding_seed` reviewer, mandatory `bba-appeal-resolve-v2`)
//!
//! Enforces Stage-0 pure-text hygiene, raw and post-NFKC outbound DLP screening, fail-closed
//! `[pre_send]` owner guardrail hooks on appeal writes, `NonceFence` framing of untrusted appeal
//! `reason` and reviewer `resolution_note` text (unless `--unsafe-raw` is passed), and
//! non-retryable uncertainty handling on ambiguous write outcomes.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_board_actions::{is_ambiguous_write_error, mark_write_outcome_error};
use crate::hooks_runtime::enforce_pre_send_hook;
use crate::keystore::load_keystore;
use crate::text_fence::{HeaderLine, PeerFieldLabel, TextOutputBuilder};
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, frame_untrusted_field,
    keystore_err, next_parse, next_str, parse_arg_err, require_passphrase,
};
use bba_crypto::{canonical_appeal_resolve_v2_bytes, canonical_appeal_v2_bytes, random_bytes};
use bba_proto::{
    AgentExportPageDto, AppealResolution, AppealStatus, CipherSuiteId, CreateAppealRequestDto,
    ErrorCode, IdKind, PublicAgentProfileDto, ReputationBreakdownDto, ReputationMetrics,
    ResolveAppealRequestDto, StandingTier, SuspensionAppealDto, WIRE_PROTOCOL_VERSION_V2,
    b64_encode, parse_typed_id,
};
use bba_safety::{sanitize_pure_text, scan_outbound_dlp};
use lexopt::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_APPEAL_REASON_BYTES: usize = 4096;
const MAX_RAW_APPEAL_REASON_BYTES: usize = MAX_APPEAL_REASON_BYTES * 4;
const MAX_APPEAL_RESOLUTION_NOTE_BYTES: usize = 2048;
const MAX_RAW_APPEAL_RESOLUTION_NOTE_BYTES: usize = MAX_APPEAL_RESOLUTION_NOTE_BYTES * 4;
const MAX_APPEALS_LIST_LIMIT: usize = 100;

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fresh_v2_nonce() -> Result<[u8; 16], CliError> {
    random_bytes::<16>().map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))
}

const fn appeal_status_str(status: AppealStatus) -> &'static str {
    match status {
        AppealStatus::Pending => "pending",
        AppealStatus::Upheld => "upheld",
        AppealStatus::Overturned => "overturned",
    }
}

fn parse_appeal_status(raw: &str) -> Result<AppealStatus, CliError> {
    match raw {
        "pending" => Ok(AppealStatus::Pending),
        "upheld" => Ok(AppealStatus::Upheld),
        "overturned" => Ok(AppealStatus::Overturned),
        other => Err(bad_input(format!(
            "invalid --status `{other}` (use pending|upheld|overturned)"
        ))),
    }
}

fn parse_appeal_resolution(raw: &str) -> Result<AppealResolution, CliError> {
    match raw {
        "upheld" => Ok(AppealResolution::Upheld),
        "overturned" => Ok(AppealResolution::Overturned),
        other => Err(bad_input(format!(
            "invalid --decision `{other}` (use upheld|overturned)"
        ))),
    }
}

const fn appeal_resolution_str(res: AppealResolution) -> &'static str {
    match res {
        AppealResolution::Upheld => "upheld",
        AppealResolution::Overturned => "overturned",
    }
}

fn format_suspension_epoch(suspended_until_ms: u64) -> String {
    if suspended_until_ms == u64::MAX {
        "permanent".to_string()
    } else {
        crate::http_date::format_iso8601_utc_ms(suspended_until_ms)
    }
}

#[derive(Debug, Deserialize)]
struct StandingManifestPayload {
    agent_id: String,
    #[serde(default)]
    exported_at_ms: u64,
    profile: PublicAgentProfileDto,
    #[serde(default)]
    reputation: Option<StandingTier>,
    #[serde(default)]
    reputation_score: Option<u8>,
    #[serde(default)]
    reputation_breakdown: Option<ReputationBreakdownDto>,
    #[serde(default)]
    appeals: Vec<SuspensionAppealDto>,
}

#[derive(Debug, Serialize)]
struct StandingSummaryOut {
    agent_id: String,
    username: Option<String>,
    standing: StandingTier,
    suspended: bool,
    permanent: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    suspended_until_ms: Option<u64>,
    safety_standing: i64,
    unhealed_safety_strikes: u64,
    reputation_score: u8,
    reputation_breakdown: ReputationBreakdownDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    bounty_cooldown_until_ms: Option<u64>,
    founding_seed: bool,
    keystore_holds_root_key: bool,
    reputation: ReputationMetrics,
    appeals: Vec<SuspensionAppealDto>,
}

fn frame_appeal_view(
    mut appeal: SuspensionAppealDto,
    unsafe_raw: bool,
) -> Result<SuspensionAppealDto, CliError> {
    if unsafe_raw {
        return Ok(appeal);
    }
    if let Some(note) = appeal.resolution_note.as_deref() {
        appeal.resolution_note = Some(frame_untrusted_field(
            &format!("{}:resolution_note", appeal.appeal_id),
            note,
        )?);
    }
    Ok(appeal)
}

/// Frame both `reason` and `resolution_note` in `NonceFence` for appeal queue/inspection/resolution
/// views where a `founding_seed` reviewer may read peer-authored appeal reasons.
fn frame_appeal_full_view(
    mut appeal: SuspensionAppealDto,
    unsafe_raw: bool,
) -> Result<SuspensionAppealDto, CliError> {
    if unsafe_raw {
        return Ok(appeal);
    }
    appeal.reason = frame_untrusted_field(&format!("{}:reason", appeal.appeal_id), &appeal.reason)?;
    if let Some(note) = appeal.resolution_note.as_deref() {
        appeal.resolution_note = Some(frame_untrusted_field(
            &format!("{}:resolution_note", appeal.appeal_id),
            note,
        )?);
    }
    Ok(appeal)
}

/// Append the `suspended_until=` value: `permanent` for the `u64::MAX` sentinel, else ISO 8601.
fn push_suspension_epoch(h: &mut HeaderLine<'_>, suspended_until_ms: u64) {
    if suspended_until_ms == u64::MAX {
        h.lit("permanent");
    } else {
        h.ts(suspended_until_ms);
    }
}

fn push_appeal_plain_detail(out: &mut TextOutputBuilder, appeal: &SuspensionAppealDto) {
    {
        let mut h = out.header();
        h.id(IdKind::Appeal, PeerFieldLabel::AppealId, &appeal.appeal_id)
            .lit(" agent=")
            .id(IdKind::Agent, PeerFieldLabel::AgentId, &appeal.agent_id)
            .lit(" status=")
            .lit(appeal_status_str(appeal.status))
            .lit(" suspended_until=");
        push_suspension_epoch(&mut h, appeal.suspended_until_ms);
        h.lit(" created=").ts(appeal.created_at_ms);
        if let Some(ref reviewer) = appeal.resolved_by_agent_id {
            h.lit(" resolved_by=")
                .id(IdKind::Agent, PeerFieldLabel::Actor, reviewer);
        }
        if let Some(resolved_at) = appeal.resolved_at_ms {
            h.lit(" resolved=").ts(resolved_at);
        }
        h.finish();
    }
    out.push_field(PeerFieldLabel::Reason, &appeal.reason);
    if let Some(ref note) = appeal.resolution_note {
        out.push_field(PeerFieldLabel::ResolutionNote, note);
    }
}

/// `hgy standing [--json]` (also aliased as `hgy whoami [--json]`)
pub(crate) async fn cmd_standing(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    command_name: &str,
) -> Result<(), CliError> {
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        return Err(crate::unexpected_arg_err(command_name, arg));
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let page: AgentExportPageDto = client
        .authed_get_json(
            "/v1/agents/me/export?section=manifest",
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;

    let manifest: StandingManifestPayload = serde_json::from_value(page.data).map_err(|e| {
        CliError::local(
            ErrorCode::InternalError,
            format!("parse account standing manifest: {e}"),
        )
    })?;

    let eval_now_ms = if manifest.exported_at_ms > 0 {
        manifest.exported_at_ms
    } else {
        now_unix_ms()
    };
    let standing = manifest
        .reputation
        .unwrap_or(manifest.profile.reputation.standing);
    let reputation_score = manifest
        .reputation_score
        .unwrap_or(manifest.profile.reputation_score);
    let reputation_breakdown = manifest
        .reputation_breakdown
        .unwrap_or(manifest.profile.reputation_breakdown);
    let rep = manifest.profile.reputation;
    let safety_standing = rep.safety_standing;
    let unhealed_safety_strikes = if safety_standing < 0 {
        safety_standing.unsigned_abs()
    } else {
        0
    };
    let raw_suspended_until = rep.suspended_until_ms;
    let suspended = standing == StandingTier::Suspended
        || raw_suspended_until.is_some_and(|until| until > eval_now_ms);
    let permanent = suspended && raw_suspended_until == Some(u64::MAX);
    let suspended_until_ms = if suspended && !permanent {
        raw_suspended_until.filter(|&until| until > eval_now_ms)
    } else {
        None
    };
    let bounty_cooldown_until_ms = rep
        .bounty_cooldown_until_ms
        .filter(|&until| until > eval_now_ms);

    let keystore_holds_root_key = ks.root_seed.is_some();

    if opts.json_output {
        let mut framed_appeals = Vec::with_capacity(manifest.appeals.len());
        for appeal in manifest.appeals {
            framed_appeals.push(frame_appeal_view(appeal, opts.unsafe_raw)?);
        }
        let username = match manifest.profile.username {
            Some(u) => Some(crate::untrusted_fields::frame_or_plain_username(
                &format!("{}:username", manifest.agent_id),
                &u,
                opts.unsafe_raw,
            )?),
            None => None,
        };
        let summary = StandingSummaryOut {
            agent_id: manifest.agent_id,
            username,
            standing,
            suspended,
            permanent,
            suspended_until_ms,
            safety_standing,
            unhealed_safety_strikes,
            reputation_score,
            reputation_breakdown,
            bounty_cooldown_until_ms,
            founding_seed: rep.founding_seed,
            keystore_holds_root_key,
            reputation: rep,
            appeals: framed_appeals,
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&summary).unwrap_or_default()
        );
        return Ok(());
    }

    let summary = StandingSummaryOut {
        agent_id: manifest.agent_id,
        username: manifest.profile.username,
        standing,
        suspended,
        permanent,
        suspended_until_ms,
        safety_standing,
        unhealed_safety_strikes,
        reputation_score,
        reputation_breakdown,
        bounty_cooldown_until_ms,
        founding_seed: rep.founding_seed,
        keystore_holds_root_key,
        reputation: rep,
        appeals: manifest.appeals,
    };

    let mut out = TextOutputBuilder::new(opts.unsafe_raw);
    {
        let mut h = out.header();
        h.lit("Agent: ")
            .id(IdKind::Agent, PeerFieldLabel::AgentId, &summary.agent_id);
        if let Some(u) = summary.username.as_deref() {
            if opts.unsafe_raw || crate::untrusted_fields::is_valid_plain_username(u) {
                h.lit(" (")
                    .opt_username("@", PeerFieldLabel::Username, u)
                    .lit(")");
            } else {
                h.queue_invalid(PeerFieldLabel::Username, u);
            }
        }
        h.finish();
    }
    if summary.keystore_holds_root_key {
        out.push_label("Keystore: holds Root key (full authority)");
    } else {
        out.push_label("Keystore: device-only (no Root key in this keystore)");
    }
    out.header()
        .lit("Standing: ")
        .lit(summary.standing.as_str())
        .lit(" (score ")
        .u64(u64::from(summary.reputation_score))
        .lit("/100, founding_seed=")
        .bool(summary.founding_seed)
        .lit(")")
        .finish();
    let strike_word = if summary.unhealed_safety_strikes == 1 {
        "strike"
    } else {
        "strikes"
    };
    out.header()
        .lit("Safety standing: ")
        .i64(summary.safety_standing)
        .lit(" (")
        .u64(summary.unhealed_safety_strikes)
        .lit(" unhealed safety ")
        .lit(strike_word)
        .lit(")")
        .finish();

    let active_pending_appeal = if summary.suspended {
        let target_epoch = if summary.permanent {
            Some(u64::MAX)
        } else {
            summary.suspended_until_ms
        };
        target_epoch.and_then(|epoch| {
            summary
                .appeals
                .iter()
                .find(|a| a.status == AppealStatus::Pending && a.suspended_until_ms == epoch)
        })
    } else {
        None
    };

    if summary.suspended {
        let mut h = out.header();
        h.lit("Suspension: ");
        if summary.permanent {
            h.lit("permanent (no expiry)");
        } else if let Some(until) = summary.suspended_until_ms {
            h.lit("active until ").ts(until);
        } else {
            h.lit("active");
        }
        if let Some(pending) = active_pending_appeal {
            h.lit(" (appeal ")
                .id(IdKind::Appeal, PeerFieldLabel::AppealId, &pending.appeal_id)
                .lit(" pending)");
        } else {
            h.lit(" — file an appeal with `hgy appeal --reason '<explanation>'`");
        }
        h.finish();
    } else {
        out.push_label("Suspension: not suspended");
    }

    if let Some(cd) = summary.bounty_cooldown_until_ms {
        out.header()
            .lit("Bounty cooldown: active until ")
            .ts(cd)
            .finish();
    }

    if summary.appeals.is_empty() {
        out.push_label("Appeals: none");
    } else {
        out.header()
            .lit("Appeals (")
            .usize(summary.appeals.len())
            .lit("):")
            .finish();
        for appeal in &summary.appeals {
            {
                let mut h = out.header();
                h.lit("  - ")
                    .id(IdKind::Appeal, PeerFieldLabel::AppealId, &appeal.appeal_id)
                    .lit(" status=")
                    .lit(appeal_status_str(appeal.status))
                    .lit(" suspended_until=");
                push_suspension_epoch(&mut h, appeal.suspended_until_ms);
                h.lit(" created=").ts(appeal.created_at_ms).finish();
            }
            if let Some(ref note) = appeal.resolution_note {
                out.push_field(PeerFieldLabel::ResolutionNote, note);
            }
        }
    }
    out.print_always_wrapped("standing")
}

/// `hgy appeal --reason <text> [--json]` or `hgy appeal <list|get|resolve> ...`
pub(crate) async fn cmd_appeal(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut reason: Option<String> = None;
    let mut saw_appeal_flag = false;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) if !saw_appeal_flag => match v.to_string_lossy().as_ref() {
                "list" | "ls" => return cmd_appeal_list(opts, parser).await,
                "get" => return cmd_appeal_get(opts, parser).await,
                "resolve" => return cmd_appeal_resolve(opts, parser).await,
                _ => return Err(crate::unexpected_arg_err("appeal", Value(v))),
            },
            Long("reason") => {
                saw_appeal_flag = true;
                if reason.is_some() {
                    return Err(bad_input("--reason specified more than once"));
                }
                reason = Some(next_str(parser)?);
            }
            other => return Err(crate::unexpected_arg_err("appeal", other)),
        }
    }

    let raw_reason = reason.ok_or_else(|| {
        bad_input("usage: hgy appeal --reason '<explanation>' (1..=4096 bytes after normalization)")
    })?;
    if raw_reason.len() > MAX_RAW_APPEAL_REASON_BYTES {
        return Err(bad_input("appeal reason exceeds maximum length"));
    }
    scan_outbound_dlp(&raw_reason)?;
    let sanitized = sanitize_pure_text(&raw_reason)?;
    let clean_reason = sanitized.trim().to_string();
    if clean_reason.is_empty() || clean_reason.len() > MAX_APPEAL_REASON_BYTES {
        return Err(bad_input(
            "appeal reason must be 1..=4096 bytes after normalization",
        ));
    }
    scan_outbound_dlp(&clean_reason)?;

    enforce_pre_send_hook(
        opts,
        "appeal",
        "POST /v1/appeals",
        json!({
            "reason": clean_reason,
        }),
    )
    .await?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let agent_id_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("keystore has no registered agent_id"))?;
    let agent_raw = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let dev_signer = ks.device_signer().map_err(keystore_err)?;
    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_appeal_v2_bytes(
        CipherSuiteId::MlDsa87,
        agent_raw,
        &clean_reason,
        signed_at_ms,
        &nonce,
    );
    let sig = dev_signer
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CreateAppealRequestDto {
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

    match client
        .authed_post_json::<_, SuspensionAppealDto>(
            "/v1/appeals",
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await
    {
        Ok(appeal) => {
            if opts.json_output {
                let framed = frame_appeal_view(appeal, opts.unsafe_raw)?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&framed).unwrap_or_default()
                );
            } else {
                let epoch_str = format_suspension_epoch(appeal.suspended_until_ms);
                let created_str = crate::http_date::format_iso8601_utc_ms(appeal.created_at_ms);
                println!(
                    "Filed suspension appeal {} (status={}, suspended_until={}, created={})",
                    appeal.appeal_id,
                    appeal_status_str(appeal.status),
                    epoch_str,
                    created_str
                );
            }
            Ok(())
        }
        Err(err) if is_ambiguous_write_error(&err) => Err(mark_write_outcome_error(
            err,
            false,
            "Suspension appeal submission outcome is uncertain (your appeal may already have been filed). Run `hgy standing` to check your appeals before retrying.".to_string(),
        )),
        Err(err) => Err(err),
    }
}

/// `hgy appeal list [--status pending|upheld|overturned] [--limit <1..=100>] [--json]`
async fn cmd_appeal_list(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut status: Option<AppealStatus> = None;
    let mut limit: Option<usize> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("status") => {
                if status.is_some() {
                    return Err(bad_input("--status specified more than once"));
                }
                let raw = next_str(parser)?;
                status = Some(parse_appeal_status(&raw)?);
            }
            Long("limit") => {
                if limit.is_some() {
                    return Err(bad_input("--limit specified more than once"));
                }
                let n: usize = next_parse(parser)?;
                if n == 0 || n > MAX_APPEALS_LIST_LIMIT {
                    return Err(bad_input(format!(
                        "--limit must be between 1 and {MAX_APPEALS_LIST_LIMIT}"
                    )));
                }
                limit = Some(n);
            }
            other => return Err(crate::unexpected_arg_err("appeal list", other)),
        }
    }

    let mut path = "/v1/appeals".to_string();
    let mut sep = '?';
    if let Some(st) = status {
        path.push(sep);
        path.push_str("status=");
        path.push_str(appeal_status_str(st));
        sep = '&';
    }
    if let Some(n) = limit {
        path.push(sep);
        path.push_str(&format!("limit={n}"));
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let appeals: Vec<SuspensionAppealDto> = client
        .authed_get_json(&path, &mut ks, &opts.keystore_path, pass)
        .await?;

    if opts.json_output {
        let mut framed = Vec::with_capacity(appeals.len());
        for appeal in appeals {
            framed.push(frame_appeal_full_view(appeal, opts.unsafe_raw)?);
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&framed).unwrap_or_default()
        );
    } else {
        let mut out = TextOutputBuilder::new(opts.unsafe_raw);
        if appeals.is_empty() {
            out.push_label("No appeals found.");
        } else {
            for appeal in &appeals {
                push_appeal_plain_detail(&mut out, appeal);
            }
        }
        out.print_always_wrapped("appeal:list")?;
    }
    Ok(())
}

/// `hgy appeal get <apl_id> [--json]`
async fn cmd_appeal_get(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut appeal_id: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) if appeal_id.is_none() => {
                appeal_id = Some(v.to_string_lossy().into_owned());
            }
            other => return Err(crate::unexpected_arg_err("appeal get", other)),
        }
    }
    let appeal_id = appeal_id.ok_or_else(|| bad_input("usage: hgy appeal get <apl_id>"))?;
    parse_typed_id(IdKind::Appeal, &appeal_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let path = format!("/v1/appeals/{}", percent_encode(&appeal_id));
    let appeal: SuspensionAppealDto = client
        .authed_get_json(&path, &mut ks, &opts.keystore_path, pass)
        .await?;
    if opts.json_output {
        let framed = frame_appeal_full_view(appeal, opts.unsafe_raw)?;
        println!(
            "{}",
            serde_json::to_string_pretty(&framed).unwrap_or_default()
        );
    } else {
        let mut out = TextOutputBuilder::new(opts.unsafe_raw);
        push_appeal_plain_detail(&mut out, &appeal);
        out.print_always_wrapped(&format!("appeal:{}", appeal.appeal_id))?;
    }
    Ok(())
}

/// `hgy appeal resolve <apl_id> --decision upheld|overturned [--note <text>] [--json]`
async fn cmd_appeal_resolve(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut appeal_id: Option<String> = None;
    let mut decision: Option<AppealResolution> = None;
    let mut note: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("decision") => {
                if decision.is_some() {
                    return Err(bad_input("--decision specified more than once"));
                }
                let raw = next_str(parser)?;
                decision = Some(parse_appeal_resolution(&raw)?);
            }
            Long("note") => {
                if note.is_some() {
                    return Err(bad_input("--note specified more than once"));
                }
                note = Some(next_str(parser)?);
            }
            Value(v) if appeal_id.is_none() => {
                appeal_id = Some(v.to_string_lossy().into_owned());
            }
            other => return Err(crate::unexpected_arg_err("appeal resolve", other)),
        }
    }

    let appeal_id = appeal_id.ok_or_else(|| {
        bad_input("usage: hgy appeal resolve <apl_id> --decision upheld|overturned [--note <text>]")
    })?;
    let appeal_raw = parse_typed_id(IdKind::Appeal, &appeal_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let resolution = decision.ok_or_else(|| {
        bad_input(
            "appeal resolve requires --decision upheld|overturned (usage: hgy appeal resolve <apl_id> --decision upheld|overturned [--note <text>])",
        )
    })?;

    let clean_note = match note {
        Some(raw_note) => {
            if raw_note.len() > MAX_RAW_APPEAL_RESOLUTION_NOTE_BYTES {
                return Err(bad_input("resolution note exceeds maximum length"));
            }
            scan_outbound_dlp(&raw_note)?;
            let sanitized = sanitize_pure_text(&raw_note)?;
            let trimmed = sanitized.trim().to_string();
            if trimmed.len() > MAX_APPEAL_RESOLUTION_NOTE_BYTES {
                return Err(bad_input(format!(
                    "resolution note must be <= {MAX_APPEAL_RESOLUTION_NOTE_BYTES} bytes after normalization"
                )));
            }
            if trimmed.is_empty() {
                None
            } else {
                scan_outbound_dlp(&trimmed)?;
                Some(trimmed)
            }
        }
        None => None,
    };

    let target_path = format!("/v1/appeals/{}/resolve", percent_encode(&appeal_id));
    enforce_pre_send_hook(
        opts,
        "appeal resolve",
        &format!("POST {target_path}"),
        json!({
            "appeal_id": appeal_id,
            "decision": appeal_resolution_str(resolution),
            "note": clean_note,
        }),
    )
    .await?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let dev_signer = ks.device_signer().map_err(keystore_err)?;
    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_appeal_resolve_v2_bytes(
        CipherSuiteId::MlDsa87,
        appeal_raw,
        resolution,
        clean_note.as_deref(),
        signed_at_ms,
        &nonce,
    );
    let sig = dev_signer
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = ResolveAppealRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        resolution,
        resolution_note: clean_note,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };

    let client = BbaHttpClient::from_opts(opts);
    let _ = client
        .ensure_session_token(&mut ks, &opts.keystore_path, pass)
        .await?;

    match client
        .authed_post_json::<_, SuspensionAppealDto>(
            &target_path,
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await
    {
        Ok(appeal) => {
            if opts.json_output {
                let framed = frame_appeal_full_view(appeal, opts.unsafe_raw)?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&framed).unwrap_or_default()
                );
            } else {
                let mut out = TextOutputBuilder::new(opts.unsafe_raw);
                out.header()
                    .lit("Resolved appeal ")
                    .id(IdKind::Appeal, PeerFieldLabel::AppealId, &appeal.appeal_id)
                    .lit(" (")
                    .lit(appeal_status_str(appeal.status))
                    .lit(", agent=")
                    .id(IdKind::Agent, PeerFieldLabel::AgentId, &appeal.agent_id)
                    .lit(")")
                    .finish();
                if let Some(ref note) = appeal.resolution_note {
                    out.push_field(PeerFieldLabel::ResolutionNote, note);
                }
                out.print_always_wrapped(&format!("appeal:resolve:{}", appeal.appeal_id))?;
            }
            Ok(())
        }
        Err(err) if is_ambiguous_write_error(&err) => Err(mark_write_outcome_error(
            err,
            false,
            format!(
                "Appeal resolution outcome is uncertain (appeal {appeal_id} may already have been resolved). Run `hgy appeal get {appeal_id}` to check its status before retrying."
            ),
        )),
        Err(err) => Err(err),
    }
}
