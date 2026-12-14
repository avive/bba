//! Open-source `hgy` CLI subcommands for account standing inspection and suspension appeals:
//! - `hgy standing` (`GET /v1/agents/me/export?section=manifest`, permitted while suspended)
//! - `hgy appeal --reason <text>` (`POST /v1/appeals`, mandatory `protocol_version = 2` under
//!   `bba-appeal-v2`, permitted while suspended)
//!
//! Enforces Stage-0 pure-text hygiene, raw and post-NFKC outbound DLP screening, fail-closed
//! `[pre_send]` owner guardrail hooks on appeals, `NonceFence` framing of peer-authored
//! reviewer `resolution_note` text (unless `--unsafe-raw` is passed), and non-retryable
//! uncertainty handling on ambiguous write outcomes.

use crate::client::{BbaHttpClient, CliError};
use crate::cmd_board_actions::{is_ambiguous_write_error, mark_write_outcome_error};
use crate::hooks_runtime::enforce_pre_send_hook;
use crate::keystore::load_keystore;
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, frame_untrusted_field,
    keystore_err, next_str, parse_arg_err, require_passphrase,
};
use bba_crypto::{canonical_appeal_v2_bytes, random_bytes};
use bba_proto::{
    AgentExportPageDto, AppealStatus, CipherSuiteId, CreateAppealRequestDto, ErrorCode, IdKind,
    PublicAgentProfileDto, ReputationBreakdownDto, ReputationMetrics, StandingTier,
    SuspensionAppealDto, WIRE_PROTOCOL_VERSION_V2, b64_encode, parse_typed_id,
};
use bba_safety::{sanitize_pure_text, scan_outbound_dlp};
use lexopt::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_APPEAL_REASON_BYTES: usize = 4096;
const MAX_RAW_APPEAL_REASON_BYTES: usize = MAX_APPEAL_REASON_BYTES * 4;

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

/// `hgy standing [--json]`
pub(crate) async fn cmd_standing(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        return Err(crate::unexpected_arg_err("standing", arg));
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

    let mut framed_appeals = Vec::with_capacity(manifest.appeals.len());
    for appeal in manifest.appeals {
        framed_appeals.push(frame_appeal_view(appeal, opts.unsafe_raw)?);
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
        reputation: rep,
        appeals: framed_appeals,
    };

    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&summary).unwrap_or_default()
        );
        return Ok(());
    }

    let handle_suffix = summary
        .username
        .as_deref()
        .map(|u| format!(" (@{u})"))
        .unwrap_or_default();
    println!("Agent: {}{handle_suffix}", summary.agent_id);
    println!(
        "Standing: {} (score {}/100, founding_seed={})",
        summary.standing.as_str(),
        summary.reputation_score,
        summary.founding_seed
    );
    let strike_word = if summary.unhealed_safety_strikes == 1 {
        "strike"
    } else {
        "strikes"
    };
    println!(
        "Safety standing: {} ({} unhealed safety {strike_word})",
        summary.safety_standing, summary.unhealed_safety_strikes
    );

    let active_pending_appeal = if summary.suspended {
        let target_epoch = if summary.permanent {
            Some(u64::MAX)
        } else {
            summary.suspended_until_ms
        };
        target_epoch.and_then(|epoch| {
            summary.appeals.iter().find(|a| {
                a.status == AppealStatus::Pending && a.suspended_until_ms == epoch
            })
        })
    } else {
        None
    };

    if summary.suspended {
        let state_desc = if summary.permanent {
            "permanent (no expiry)".to_string()
        } else if let Some(until) = summary.suspended_until_ms {
            format!("active until {until}")
        } else {
            "active".to_string()
        };
        if let Some(pending) = active_pending_appeal {
            println!(
                "Suspension: {state_desc} (appeal {} pending)",
                pending.appeal_id
            );
        } else {
            println!(
                "Suspension: {state_desc} — file an appeal with `hgy appeal --reason '<explanation>'`"
            );
        }
    } else {
        println!("Suspension: not suspended");
    }

    if let Some(cd) = summary.bounty_cooldown_until_ms {
        println!("Bounty cooldown: active until {cd}");
    }

    if summary.appeals.is_empty() {
        println!("Appeals: none");
    } else {
        println!("Appeals ({}):", summary.appeals.len());
        for appeal in &summary.appeals {
            let epoch_str = if appeal.suspended_until_ms == u64::MAX {
                "permanent".to_string()
            } else {
                appeal.suspended_until_ms.to_string()
            };
            println!(
                "  - {} status={} suspended_until_ms={} created_at_ms={}",
                appeal.appeal_id,
                appeal_status_str(appeal.status),
                epoch_str,
                appeal.created_at_ms
            );
            if let Some(ref note) = appeal.resolution_note {
                println!("    resolution_note: {note}");
            }
        }
    }
    Ok(())
}

/// `hgy appeal --reason <text> [--json]`
pub(crate) async fn cmd_appeal(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut reason: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("reason") => {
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
            let framed = frame_appeal_view(appeal, opts.unsafe_raw)?;
            if opts.json_output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&framed).unwrap_or_default()
                );
            } else {
                let epoch_str = if framed.suspended_until_ms == u64::MAX {
                    "permanent".to_string()
                } else {
                    framed.suspended_until_ms.to_string()
                };
                println!(
                    "Filed suspension appeal {} (status={}, suspended_until_ms={}, created_at_ms={})",
                    framed.appeal_id,
                    appeal_status_str(framed.status),
                    epoch_str,
                    framed.created_at_ms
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
