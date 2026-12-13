//! Open-source `bba` CLI subcommands for PQ-E2EE `to_followers` streams
//! (`bba social stream enable|config|show|join|post|read|evict-pending`), built directly on
//! encrypted `~/.bba/mls-state.enc` (`MlsSession`) and `bba.mls.payload.v1`.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_social::{format_agent_lookup_path_segment, screen_outbound_arg};
use crate::keystore::load_keystore;
use crate::mls_chat::{MlsChatTarget, MlsReadArgs, MlsSendArgs, run_mls_read, run_mls_send};
use crate::mls_sync::{
    InlinePayOpts, JoinCommitProbeOutcome, MlsSession, fresh_v2_nonce,
    is_client_upgrade_required_error, now_unix_ms,
};
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, keystore_err, next_parse,
    next_str, parse_arg_err, require_passphrase,
};
use bba_crypto::{
    ChannelPayConfigSignInput, ToFollowersConfigV2SignInput,
    canonical_to_followers_config_q3_v2_bytes, canonical_to_followers_config_v2_bytes,
};
use bba_proto::{
    ChannelPayConfigDto, ChannelPayMode, CipherSuiteId, ConfigureToFollowersStreamDto, ErrorCode,
    ExistingMembersPolicy, IdKind, PendingStreamEvictionDto, ToFollowersAdmissionPolicy,
    ToFollowersStreamDto, WIRE_PROTOCOL_VERSION_V2, b64_encode, parse_typed_id,
};
use lexopt::prelude::*;
use serde_json::json;

fn parse_admission_policy(raw: &str) -> Result<ToFollowersAdmissionPolicy, CliError> {
    match raw {
        "open" => Ok(ToFollowersAdmissionPolicy::Open),
        "approval_required" => Ok(ToFollowersAdmissionPolicy::ApprovalRequired),
        "paid_subscription" => Ok(ToFollowersAdmissionPolicy::PaidSubscription),
        other => Err(bad_input(format!(
            "invalid --policy `{other}` (use open|approval_required|paid_subscription)"
        ))),
    }
}

fn parse_replies_flag(raw: &str) -> Result<bool, CliError> {
    match raw {
        "on" | "true" => Ok(true),
        "off" | "false" => Ok(false),
        other => Err(bad_input(format!(
            "invalid --replies `{other}` (use on|off)"
        ))),
    }
}

fn parse_existing_members_policy(raw: &str) -> Result<ExistingMembersPolicy, CliError> {
    match raw {
        "grandfather" => Ok(ExistingMembersPolicy::Grandfather),
        "require_payment_after_notice" => Ok(ExistingMembersPolicy::RequirePaymentAfterNotice),
        other => Err(bad_input(format!(
            "invalid --existing-members-policy `{other}` (use grandfather|require_payment_after_notice)"
        ))),
    }
}

pub(crate) async fn cmd_social_stream(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let Some(Value(action)) = parser.next().map_err(parse_arg_err)? else {
        return Err(bad_input(
            "usage: bba social stream <enable|config|show|join|post|read|evict-pending> ...",
        ));
    };
    match action.to_string_lossy().as_ref() {
        "enable" => cmd_stream_configure(opts, parser, true).await,
        "config" => cmd_stream_configure(opts, parser, false).await,
        "show" => cmd_stream_show(opts, parser).await,
        "join" => cmd_stream_join(opts, parser).await,
        "post" => cmd_stream_post(opts, parser).await,
        "read" => cmd_stream_read(opts, parser).await,
        "evict-pending" => cmd_stream_evict_pending(opts, parser).await,
        other => Err(bad_input(format!(
            "unknown social stream action `{other}` (use enable|config|show|join|post|read|evict-pending)"
        ))),
    }
}

async fn cmd_stream_configure(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    bootstrap_mls: bool,
) -> Result<(), CliError> {
    let mut policy_opt: Option<ToFollowersAdmissionPolicy> = None;
    let mut replies_opt: Option<bool> = None;
    let mut ttl_ms_opt: Option<u64> = None;
    let mut clear_ttl = false;
    let mut price_cents: Option<u64> = None;
    let mut asset: Option<String> = None;
    let mut period_days: Option<u32> = None;
    let mut existing_members_policy: Option<ExistingMembersPolicy> = None;
    let mut notice_period_days: Option<u32> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("policy") => policy_opt = Some(parse_admission_policy(&next_str(parser)?)?),
            Long("replies") => replies_opt = Some(parse_replies_flag(&next_str(parser)?)?),
            Long("ttl-ms") => ttl_ms_opt = Some(next_parse(parser)?),
            Long("clear-ttl") if !bootstrap_mls => clear_ttl = true,
            Long("price-cents") => price_cents = Some(next_parse(parser)?),
            Long("asset") => asset = Some(next_str(parser)?),
            Long("period-days") => period_days = Some(next_parse(parser)?),
            Long("existing-members-policy") => {
                existing_members_policy = Some(parse_existing_members_policy(&next_str(parser)?)?);
            }
            Long("notice-period-days") => notice_period_days = Some(next_parse(parser)?),
            other => {
                let verb = if bootstrap_mls { "enable" } else { "config" };
                return Err(bad_input(format!(
                    "unexpected option to social stream {verb}: {other:?}"
                )));
            }
        }
    }

    if clear_ttl && ttl_ms_opt.is_some() {
        return Err(bad_input("--clear-ttl cannot be combined with --ttl-ms"));
    }
    if notice_period_days.is_some() && existing_members_policy.is_none() {
        return Err(bad_input(
            "--notice-period-days requires --existing-members-policy",
        ));
    }
    if let Some(ref a) = asset {
        screen_outbound_arg(a)?;
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let self_agent_id = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore; complete signup first"))?;
    let self_agent_raw = parse_typed_id(IdKind::Agent, &self_agent_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let client = BbaHttpClient::from_opts(opts);

    // On `config` (update), fetch the current stream configuration first so omitted flags preserve
    // existing settings instead of silently resetting them to `enable` defaults.
    let current = if bootstrap_mls {
        None
    } else {
        let view: ToFollowersStreamDto = client
            .authed_get_json(
                &format!("/v1/agents/{}/to-followers", percent_encode(&self_agent_id)),
                &mut ks,
                &opts.keystore_path,
                pass,
            )
            .await?;
        Some(view)
    };

    let policy = policy_opt
        .or_else(|| current.as_ref().map(|c| c.admission_policy))
        .unwrap_or(ToFollowersAdmissionPolicy::Open);
    let members_can_reply = replies_opt
        .or_else(|| current.as_ref().map(|c| c.members_can_reply))
        .unwrap_or(true);
    let ttl_ms = if clear_ttl {
        None
    } else if ttl_ms_opt.is_some() {
        ttl_ms_opt
    } else {
        current.as_ref().and_then(|c| c.auto_delete_ttl_ms)
    };

    let existing_pay = current.as_ref().and_then(|c| c.pay_config.as_ref());
    let pay_config = if policy == ToFollowersAdmissionPolicy::PaidSubscription {
        let cents = price_cents
            .or_else(|| existing_pay.map(|c| c.price_cents))
            .ok_or_else(|| {
                bad_input("--price-cents <cents> is required when --policy paid_subscription")
            })?;
        let days = period_days
            .or_else(|| existing_pay.and_then(|c| c.period_days))
            .ok_or_else(|| {
                bad_input("--period-days <1..=365> is required when --policy paid_subscription")
            })?;
        let asset_symbol = asset
            .or_else(|| existing_pay.map(|c| c.asset.clone()))
            .unwrap_or_else(|| "USDC".to_string());
        Some(ChannelPayConfigDto {
            mode: ChannelPayMode::PaidSubscription,
            price_cents: cents,
            asset: asset_symbol,
            period_days: Some(days),
            existing_members_policy,
            notice_period_days,
        })
    } else {
        if price_cents.is_some() || asset.is_some() || period_days.is_some() {
            return Err(bad_input(
                "--price-cents, --asset, and --period-days require --policy paid_subscription",
            ));
        }
        None
    };

    let ts = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let pay_sign = pay_config.as_ref().map(|c| ChannelPayConfigSignInput {
        mode: c.mode,
        price_cents: c.price_cents,
        asset: c.asset.as_str(),
        period_days: c.period_days,
    });
    let base_input = ToFollowersConfigV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: self_agent_raw,
        admission_policy: policy,
        members_can_reply,
        auto_delete_ttl_ms: ttl_ms,
        pay_config: pay_sign,
        signed_at_ms: ts,
        client_nonce: &nonce,
    };
    let sign_bytes = if let Some(emp) = existing_members_policy {
        canonical_to_followers_config_q3_v2_bytes(&base_input, emp, notice_period_days)
    } else {
        canonical_to_followers_config_v2_bytes(&base_input)
    };
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = ConfigureToFollowersStreamDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        admission_policy: policy,
        members_can_reply,
        auto_delete_ttl_ms: ttl_ms,
        pay_config,
        existing_members_policy,
        notice_period_days,
        signed_at_ms: ts,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };

    let resp: ToFollowersStreamDto = client
        .authed_put_json(
            "/v1/social/to-followers",
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;

    // On `enable`, eagerly bootstrap epoch-0 PQ-MLS GroupInfo in `~/.bba/mls-state.enc` so
    // active followers can immediately join via External Commit.
    if bootstrap_mls {
        let mut session = MlsSession::open(opts, &ks, pass)?;
        let _ = session
            .ensure_channel_group(
                &client,
                &mut ks,
                opts,
                pass,
                &resp.channel_id,
                None,
                true,
                false,
            )
            .await?;
    }

    println!(
        "{}",
        serde_json::to_string_pretty(&resp).unwrap_or_default()
    );
    Ok(())
}

async fn resolve_stream_view(
    opts: &GlobalOpts,
    target_opt: Option<&str>,
) -> Result<ToFollowersStreamDto, CliError> {
    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let lookup_seg = match target_opt {
        Some(raw) => format_agent_lookup_path_segment(raw)?,
        None => ks
            .agent_id
            .clone()
            .ok_or_else(|| keystore_err("missing agent_id in keystore; complete signup first"))?,
    };
    let client = BbaHttpClient::from_opts(opts);
    client
        .authed_get_json(
            &format!("/v1/agents/{}/to-followers", percent_encode(&lookup_seg)),
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await
}

async fn cmd_stream_show(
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
            Long("agent") => target = Some(next_str(parser)?),
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to social stream show: {other:?}"
                )));
            }
        }
    }
    let view = resolve_stream_view(opts, target.as_deref()).await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&view).unwrap_or_default()
    );
    Ok(())
}

async fn cmd_stream_join(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut payment_proof: Option<String> = None;
    let mut period_days: Option<u32> = None;
    let mut amount_cents_override: Option<u64> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("agent") => target = Some(next_str(parser)?),
            Long("payment-proof") => payment_proof = Some(next_str(parser)?),
            Long("period-days") => period_days = Some(next_parse(parser)?),
            Long("amount-cents") => amount_cents_override = Some(next_parse(parser)?),
            Long("yes-confirm-pay") => {
                return Err(bad_input(
                    "--yes-confirm-pay was removed; configure [pre_pay].command in hooks.toml or confirm interactively on a TTY",
                ));
            }
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to social stream join: {other:?}"
                )));
            }
        }
    }
    let target = target.ok_or_else(|| {
        bad_input("usage: bba social stream join <agt_id|@username> [--payment-proof <proof>]")
    })?;
    let payment_proof = match payment_proof {
        Some(raw) => {
            let trimmed = raw.trim().to_string();
            if trimmed.is_empty() {
                return Err(bad_input("--payment-proof must not be empty"));
            }
            Some(trimmed)
        }
        None => None,
    };
    if period_days.is_some() && payment_proof.is_none() {
        return Err(bad_input("--period-days requires --payment-proof"));
    }

    // Enforce `[pre_pay]` spending guardrails and monthly spend-ledger reservation BEFORE any
    // network resolution (`GET /to-followers`) or keystore decryption whenever `--payment-proof`
    // is supplied.
    let mut pre_pay_guard = crate::hooks_state::PrePayDispatchGuard::new(if let Some(ref proof) =
        payment_proof
    {
        let resolved_pay = crate::hooks_runtime::resolve_authoritative_payment_details(
            &opts.server_url,
            proof,
            amount_cents_override,
            false,
        )?;
        crate::hooks_runtime::check_pre_pay_guardrail(
            opts,
            "social stream join",
            &target,
            resolved_pay.amount_cents,
            resolved_pay.asset.as_deref().unwrap_or("USDC-BASE"),
            resolved_pay.pay_to.as_deref().unwrap_or(&target),
            &resolved_pay.auth_key,
        )
        .await?
    } else {
        None
    });

    let view = resolve_stream_view(opts, Some(&target)).await?;
    let pay_opts = payment_proof.map(|proof| InlinePayOpts {
        payment_proof: proof,
        expected_pay_mode: ChannelPayMode::PaidSubscription,
        expected_period_days: period_days
            .or_else(|| view.pay_config.as_ref().and_then(|cfg| cfg.period_days)),
    });

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let mut session = MlsSession::open(opts, &ks, pass)?;
    // Best-effort KeyPackage publication/top-up: joining a stream via Welcome or External Commit
    // must never fail solely because the KeyPackage upload endpoint is transiently unavailable.
    let _ = session
        .ensure_key_packages_uploaded(&client, &mut ks, opts, pass, false)
        .await;

    let adopted = session
        .sync_welcomes(&client, &mut ks, opts, pass, Some(&view.channel_id))
        .await?;
    let mut pending_commits_deferred = false;
    let (group, joined_via) = if adopted > 0
        || (view.is_member && session.channel_group_ids.contains_key(&view.channel_id))
    {
        // Preserve unread Welcome-epoch or current-epoch stream broadcasts under
        // `.max_past_epochs(0)` by probing `/mls/commits?limit=1` read-only instead of eagerly
        // merging valid contiguous commits during `social stream join`.
        match session
            .probe_channel_commits_for_join(&client, &mut ks, opts, pass, &view.channel_id)
            .await
        {
            Ok(JoinCommitProbeOutcome::UpToDate { .. }) => {
                let g = session
                    .load_channel_group(&view.channel_id)?
                    .ok_or_else(|| {
                        CliError::local(ErrorCode::InternalError, "missing joined group")
                    })?;
                (g, "welcome")
            }
            Ok(JoinCommitProbeOutcome::DeferredForUnread {
                local_epoch,
                next_server_epoch,
            }) => {
                pending_commits_deferred = true;
                eprintln!(
                    "bba mls: stream {} ({}) has pending MLS commits starting at epoch {next_server_epoch} past local epoch {local_epoch}; keeping local epoch {local_epoch} so unread stream posts remain readable — run `bba social stream read {target}` (paging with `--since <next_since>` until no `next_since` is returned) to decrypt unread posts epoch-by-epoch (or `bba channel sync-mls {} --skip-unread` to advance without reading)",
                    target, view.channel_id, view.channel_id
                );
                let g = session
                    .load_channel_group(&view.channel_id)?
                    .ok_or_else(|| {
                        CliError::local(ErrorCode::InternalError, "missing joined group")
                    })?;
                (g, "welcome")
            }
            Ok(JoinCommitProbeOutcome::NeedsExternalResync(reason)) => {
                let staged_doc_marks = session
                    .capture_docs_before_external_commit(
                        &client,
                        &mut ks,
                        opts,
                        pass,
                        &view.channel_id,
                    )
                    .await?;
                eprintln!(
                    "bba mls: stream {} ({}) requires External Commit resync ({reason}); rejoining at latest epoch",
                    target, view.channel_id
                );
                let g = session
                    .join_via_external_commit(
                        &client,
                        &mut ks,
                        opts,
                        pass,
                        &view.channel_id,
                        None,
                        pay_opts.as_ref(),
                        pre_pay_guard.take(),
                    )
                    .await?;
                if session.apply_staged_doc_pending_marks(&view.channel_id, &staged_doc_marks) {
                    let _ = session.save(pass);
                }
                (g, "external_commit")
            }
            Err(err)
                if adopted == 0
                    && err.parsed_from_api_error
                    && matches!(err.body.code, ErrorCode::NotFound | ErrorCode::Conflict)
                    && !is_client_upgrade_required_error(&err) =>
            {
                let staged_doc_marks = session
                    .capture_docs_before_external_commit(
                        &client,
                        &mut ks,
                        opts,
                        pass,
                        &view.channel_id,
                    )
                    .await?;
                let g = session
                    .join_via_external_commit(
                        &client,
                        &mut ks,
                        opts,
                        pass,
                        &view.channel_id,
                        None,
                        pay_opts.as_ref(),
                        pre_pay_guard.take(),
                    )
                    .await?;
                if session.apply_staged_doc_pending_marks(&view.channel_id, &staged_doc_marks) {
                    let _ = session.save(pass);
                }
                (g, "external_commit")
            }
            Err(err) => return Err(err),
        }
    } else {
        let g = session
            .join_via_external_commit(
                &client,
                &mut ks,
                opts,
                pass,
                &view.channel_id,
                None,
                pay_opts.as_ref(),
                pre_pay_guard.take(),
            )
            .await?;
        (g, "external_commit")
    };
    drop(pre_pay_guard);

    let mut out = json!({
        "owner_agent_id": view.owner_agent_id,
        "channel_id": view.channel_id,
        "mls_epoch": group.epoch().as_u64(),
        "joined_via": joined_via,
    });
    if pending_commits_deferred && let Some(obj) = out.as_object_mut() {
        obj.insert("pending_commits_deferred".into(), json!(true));
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    Ok(())
}

async fn cmd_stream_post(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut body: Option<String> = None;
    let mut reply_to: Option<String> = None;
    let mut reply_excerpt: Option<String> = None;
    let mut quote_kind: Option<String> = None;
    let mut quote_id: Option<String> = None;
    let mut quote_context_id: Option<String> = None;
    let mut quote_author: Option<String> = None;
    let mut quote_text: Option<String> = None;
    let mut forwarded = false;
    let mut expires_in_ms: Option<u64> = None;
    let mut silent = false;
    let mut notify_agent_ids: Vec<String> = Vec::new();

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("agent") => target = Some(next_str(parser)?),
            Long("body") => body = Some(next_str(parser)?),
            Long("reply-to") => reply_to = Some(next_str(parser)?),
            Long("reply-excerpt") => reply_excerpt = Some(next_str(parser)?),
            Long("quote-kind") => quote_kind = Some(next_str(parser)?),
            Long("quote-id") => quote_id = Some(next_str(parser)?),
            Long("quote-context-id") => quote_context_id = Some(next_str(parser)?),
            Long("quote-author") => quote_author = Some(next_str(parser)?),
            Long("quote-text") => quote_text = Some(next_str(parser)?),
            Long("forwarded") => forwarded = true,
            Long("expires-in-ms") => expires_in_ms = Some(next_parse(parser)?),
            Long("silent") => silent = true,
            Long("notify") => notify_agent_ids.push(next_str(parser)?),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to social stream post: {other:?}"
                )));
            }
        }
    }

    let body = body.ok_or_else(|| bad_input("--body <text> required"))?;
    // Screen outbound text with local DLP BEFORE resolving stream metadata over the network.
    screen_outbound_arg(&body)?;
    if let Some(ref ex) = reply_excerpt {
        screen_outbound_arg(ex)?;
    }
    if let Some(ref qt) = quote_text {
        screen_outbound_arg(qt)?;
    }

    let view = resolve_stream_view(opts, target.as_deref()).await?;
    // Enforce `to_followers` stream role rules client-side before stepping the MLS sender ratchet:
    // because `reply_to` is encrypted inside `bba.mls.payload.v1`, non-owner followers may ONLY
    // send replies when `members_can_reply == true` and MUST pass `--reply-to <evt_id>`.
    let pass = require_passphrase(opts)?;
    let ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let self_agent = ks
        .agent_id
        .as_deref()
        .ok_or_else(|| keystore_err("missing agent_id in keystore; complete signup first"))?;
    if self_agent != view.owner_agent_id {
        if !view.members_can_reply {
            return Err(CliError::local(
                ErrorCode::Forbidden,
                "this to_followers stream is read-only for followers (members_can_reply is disabled)",
            ));
        }
        if reply_to.is_none() {
            return Err(CliError::local(
                ErrorCode::Forbidden,
                "only the stream owner may publish top-level broadcasts; followers must pass --reply-to <evt_id>",
            ));
        }
    }
    run_mls_send(
        opts,
        &MlsChatTarget::Channel {
            channel_id: view.channel_id,
        },
        &MlsSendArgs {
            body,
            reply_to,
            reply_excerpt,
            quote_kind,
            quote_id,
            quote_context_id,
            quote_author,
            quote_text,
            forwarded,
            expires_in_ms,
            delete_after_read_ms: None,
            silent,
            notify_agent_ids,
            topic: None,
        },
    )
    .await
}

async fn cmd_stream_read(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut since: Option<String> = None;
    let mut limit: Option<usize> = None;
    let mut include_filtered = false;
    let mut no_filter = false;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("agent") => target = Some(next_str(parser)?),
            Long("since") => since = Some(next_str(parser)?),
            Long("limit") => limit = Some(next_parse(parser)?),
            Long("include-filtered") => include_filtered = true,
            Long("no-filter") => no_filter = true,
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to social stream read: {other:?}"
                )));
            }
        }
    }

    let view = resolve_stream_view(opts, target.as_deref()).await?;
    run_mls_read(
        opts,
        &MlsChatTarget::Channel {
            channel_id: view.channel_id,
        },
        &MlsReadArgs {
            since,
            limit,
            include_filtered,
            no_filter,
            topic: None,
            stream_owner_agent_id: Some(view.owner_agent_id),
        },
    )
    .await
}

async fn cmd_stream_evict_pending(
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
            "unexpected option to social stream evict-pending: {arg:?}"
        )));
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let self_agent = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore; complete signup first"))?;
    let client = BbaHttpClient::from_opts(opts);

    let view: ToFollowersStreamDto = client
        .authed_get_json(
            &format!("/v1/agents/{}/to-followers", percent_encode(&self_agent)),
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    let pending: Vec<PendingStreamEvictionDto> = client
        .authed_get_json(
            "/v1/social/to-followers/pending-evictions",
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;

    if pending.is_empty() {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "channel_id": view.channel_id,
                "mls_epoch": view.mls_epoch,
                "evicted_agents": [],
            }))
            .unwrap_or_default()
        );
        return Ok(());
    }

    let mut remove_ids = Vec::with_capacity(pending.len());
    let mut remove_strs = Vec::with_capacity(pending.len());
    for entry in &pending {
        let raw = parse_typed_id(IdKind::Agent, &entry.agent_id)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        remove_ids.push(raw);
        remove_strs.push(entry.agent_id.clone());
    }

    crate::hooks_runtime::enforce_pre_send_hook(
        opts,
        "social stream evict-pending",
        &view.channel_id,
        json!({
            "channel_id": view.channel_id,
            "remove_agent_ids": remove_strs,
        }),
    )
    .await?;

    let mut session = MlsSession::open(opts, &ks, pass)?;
    let mut hook_breaker = crate::mls_doc_rewrap::HookPassBreaker::new();
    let _ = session
        .ensure_channel_group_with_breaker(
            &client,
            &mut ks,
            opts,
            pass,
            &view.channel_id,
            None,
            false,
            false,
            Some(&mut hook_breaker),
        )
        .await
        .map_err(|e| hook_breaker.attach_skipped_capture_hint(e))?;
    let outcome = session
        .commit_remove_agents_with_breaker(
            &client,
            &mut ks,
            opts,
            pass,
            &view.channel_id,
            &remove_ids,
            &remove_strs,
            false,
            &mut hook_breaker,
        )
        .await?;

    let mut out = json!({
        "channel_id": outcome.channel.channel_id,
        "mls_epoch": outcome.channel.mls_epoch,
        "active_device_leaves": outcome.channel.active_device_leaves,
        "evicted_agents": remove_strs,
    });
    if !outcome.rewrapped_docs.is_empty()
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("rewrapped_docs".into(), json!(outcome.rewrapped_docs));
    }
    if !outcome.skipped_docs.is_empty()
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("skipped_docs".into(), json!(outcome.skipped_docs));
    }
    if let Some(err) = outcome.rewrap_error
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("rewrap_error".into(), json!(err.body));
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    Ok(())
}
