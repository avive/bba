//! Shared Living Markdown Docs (including separate admin-signed `edit_instructions` policies)
//! and private `Saved Messages` self-inbox writes.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_doc_mls::{execute_doc_rollback, resolve_doc_key_and_session};
use crate::keystore::{LocalKeystoreState, load_keystore};
use crate::mls_state::{
    living_doc_envelope_b64_sha384, living_doc_envelope_sha384, resolve_mls_state_path,
};
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, frame_untrusted_field,
    keystore_err, next_parse, next_str, parse_arg_err, require_passphrase,
};
use bba_crypto::{
    HpkePublicKey, InboxSavedV2SignInput, LivingDocDeleteV2SignInput, PROTOCOL_VERSION, PqHpkeBox,
    SavedDeviceSealSignItem, aes256_gcm_open, aes256_gcm_seal, canonical_inbox_saved_v2_bytes,
    canonical_living_doc_delete_v2_bytes, canonical_living_doc_policy_bytes,
    canonical_living_doc_put_bytes, living_doc_aead_aad, living_doc_head_digest_sha384,
    living_doc_policy_aead_aad, random_bytes, saved_message_aead_aad, verify_ml_dsa_87,
};
use bba_proto::{
    AgentDeviceKeysDto, CipherSuiteId, DeleteLivingDocRequestDto, DeleteLivingDocResponseDto,
    DeviceInboxSealDto, ErrorCode, IdKind, LivingDocPolicyViewDto, LivingDocSummaryDto,
    LivingDocViewDto, PublicAgentDeviceKeyDto, PutLivingDocPolicyRequestDto,
    PutLivingDocRequestDto, SaveInboxMessageRequestDto, SavedInboxMessageResponseDto,
    WIRE_PROTOCOL_VERSION_V2, b64_decode, b64_encode, parse_typed_id,
};
use bba_safety::{sanitize_pure_text, scan_local_prompt_injection, scan_outbound_dlp};
use lexopt::prelude::*;
use serde_json::json;
use std::collections::HashSet;
use std::path::PathBuf;

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fresh_v2_nonce() -> Result<[u8; 16], CliError> {
    random_bytes::<16>().map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))
}

enum VerifiedPolicyEnvelope {
    Verified {
        text: String,
        warnings: Vec<String>,
        signer_device_revoked: bool,
        pure_text_valid: bool,
    },
    /// Legacy pre-upgrade `ldp:` record stored without `admin_device_id`; callers must not treat
    /// it as verified until an admin re-attests the policy with `hgy doc policy-put`.
    LegacyNeedsReattestation,
}

async fn verify_and_decrypt_policy_envelope(
    client: &BbaHttpClient,
    key: &[u8; 32],
    channel_raw: u64,
    doc_name: &str,
    pol: &LivingDocPolicyViewDto,
    ks: &mut LocalKeystoreState,
    opts: &GlobalOpts,
) -> Result<VerifiedPolicyEnvelope, CliError> {
    if pol.policy_version == 0 {
        return Err(CliError::local(
            ErrorCode::InvalidSignature,
            "living doc policy has invalid policy_version 0",
        ));
    }
    if parse_typed_id(IdKind::Device, &pol.admin_device_id).ok() == Some(0) {
        return Ok(VerifiedPolicyEnvelope::LegacyNeedsReattestation);
    }
    let pass = require_passphrase(opts)?;
    let keys: AgentDeviceKeysDto = client
        .authed_get_json(
            &format!("/v1/agents/{}/keys", percent_encode(&pol.admin_agent_id)),
            ks,
            &opts.keystore_path,
            pass,
        )
        .await
        .map_err(|mut e| {
            if e.parsed_from_api_error && e.body.code == ErrorCode::NotFound {
                CliError::local(
                    ErrorCode::InvalidSignature,
                    format!(
                        "admin device keys `{}` not found to verify living doc policy signature: {}",
                        pol.admin_agent_id, e.body.message
                    ),
                )
            } else {
                e.body.message = format!(
                    "failed to fetch admin device keys `{}` to verify living doc policy signature: {}",
                    pol.admin_agent_id, e.body.message
                );
                e
            }
        })?;
    let (signing_pk_b64, signer_device_revoked) = if let Some(active) = keys
        .active_devices
        .iter()
        .find(|d| d.device_id == pol.admin_device_id)
    {
        (active.signing_pubkey_b64.clone(), false)
    } else if let Some(revoked) = keys
        .revoked_devices
        .iter()
        .find(|d| d.device_id == pol.admin_device_id)
    {
        if pol.created_at_ms > revoked.revoked_at_ms {
            return Err(CliError::local(
                ErrorCode::InvalidSignature,
                format!(
                    "living doc policy created_at_ms ({}) post-dates signer device `{}` revocation ({})",
                    pol.created_at_ms, pol.admin_device_id, revoked.revoked_at_ms
                ),
            ));
        }
        (revoked.signing_pubkey_b64.clone(), true)
    } else {
        // Fallback to single-device key lookup for agents with >32 historical revocations.
        let dev_lookup: PublicAgentDeviceKeyDto = client
            .authed_get_json(
                &format!(
                    "/v1/agents/{}/devices/{}",
                    percent_encode(&pol.admin_agent_id),
                    percent_encode(&pol.admin_device_id)
                ),
                ks,
                &opts.keystore_path,
                pass,
            )
            .await
            .map_err(|mut e| {
                if e.parsed_from_api_error && e.body.code == ErrorCode::NotFound {
                    CliError::local(
                        ErrorCode::InvalidSignature,
                        format!(
                            "living doc policy signer device `{}` is not a registered device of `{}`",
                            pol.admin_device_id, pol.admin_agent_id
                        ),
                    )
                } else {
                    e.body.message = format!(
                        "failed to fetch device key `{}` for `{}` to verify living doc policy signature: {}",
                        pol.admin_device_id, pol.admin_agent_id, e.body.message
                    );
                    e
                }
            })?;
        if let Some(revoked_at_ms) = dev_lookup.revoked_at_ms {
            if pol.created_at_ms > revoked_at_ms {
                return Err(CliError::local(
                    ErrorCode::InvalidSignature,
                    format!(
                        "living doc policy created_at_ms ({}) post-dates signer device `{}` revocation ({})",
                        pol.created_at_ms, pol.admin_device_id, revoked_at_ms
                    ),
                ));
            }
            (dev_lookup.signing_pubkey_b64, true)
        } else {
            (dev_lookup.signing_pubkey_b64, false)
        }
    };
    let dev_pk = b64_decode(&signing_pk_b64).map_err(|_| {
        CliError::local(
            ErrorCode::InvalidSignature,
            "malformed admin signing_pubkey_b64 in profile response",
        )
    })?;
    let sig = b64_decode(&pol.admin_signature_b64).map_err(|_| {
        CliError::local(
            ErrorCode::InvalidSignature,
            "malformed admin_signature_b64 on living doc policy",
        )
    })?;
    let nonce_vec = b64_decode(&pol.nonce_b64)
        .map_err(|e| CliError::local(ErrorCode::InvalidInput, e.to_string()))?;
    let nonce: [u8; 12] = nonce_vec
        .try_into()
        .map_err(|_| CliError::local(ErrorCode::InvalidInput, "invalid policy nonce length"))?;
    let ct = b64_decode(&pol.ciphertext_b64)
        .map_err(|e| CliError::local(ErrorCode::InvalidInput, e.to_string()))?;
    if pol.signature_suite != CipherSuiteId::MlDsa87 {
        return Err(CliError::local(
            ErrorCode::InvalidSignature,
            format!(
                "unsupported living doc policy signature suite {:?}",
                pol.signature_suite
            ),
        ));
    }
    let sign_bytes = canonical_living_doc_policy_bytes(
        PROTOCOL_VERSION,
        pol.signature_suite,
        channel_raw,
        doc_name,
        pol.policy_version.saturating_sub(1),
        pol.mls_epoch,
        &nonce,
        &ct,
    );
    verify_ml_dsa_87(&dev_pk, &sign_bytes, &sig).map_err(|_| {
        CliError::local(
            ErrorCode::InvalidSignature,
            "living doc policy ML-DSA-87 admin signature verification failed",
        )
    })?;
    let aad = living_doc_policy_aead_aad(channel_raw, doc_name, pol.policy_version, pol.mls_epoch);
    let plain = aes256_gcm_open(key, &nonce, &aad, &ct).map_err(|e| {
        CliError::local(
            ErrorCode::InvalidInput,
            format!("failed to decrypt verified living doc policy: {e}"),
        )
    })?;
    let (text, pure_text_valid) = match std::str::from_utf8(&plain) {
        Ok(utf8_text) => match sanitize_pure_text(utf8_text) {
            Ok(clean) => (clean, true),
            Err(_) => (
                "[quarantined: living doc policy failed pure-text validation]".into(),
                false,
            ),
        },
        Err(_) => (
            "[quarantined: living doc policy failed pure-text validation]".into(),
            false,
        ),
    };
    let warnings = scan_local_prompt_injection(&text)
        .into_iter()
        .map(str::to_string)
        .collect();
    Ok(VerifiedPolicyEnvelope::Verified {
        text,
        warnings,
        signer_device_revoked,
        pure_text_valid,
    })
}

/// Returns `true` when `name` obeys the server's canonical living-doc identifier charset
/// (`1..=128` ASCII `[A-Za-z0-9._/-]`, no leading/trailing `/`, no `..`). Valid identifiers are
/// printed unfenced so agents can pass `doc_name` straight into `hgy doc get --name`; any
/// non-conforming value returned by an untrusted server is wrapped in a `NonceFence` unless
/// `--unsafe-raw` is set.
fn is_safe_doc_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('/')
        && !name.ends_with('/')
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-'))
}

async fn cmd_doc_list(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut positional_channel: Option<String> = None;
    let mut flag_channel: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("channel") => {
                if flag_channel.is_some() {
                    return Err(bad_input("--channel specified more than once"));
                }
                flag_channel = Some(next_str(parser)?);
            }
            Value(v) if positional_channel.is_none() => {
                positional_channel = Some(v.to_string_lossy().into_owned());
            }
            other => return Err(crate::unexpected_arg_err("doc ls", other)),
        }
    }

    let channel_id = match (positional_channel, flag_channel) {
        (Some(_), Some(_)) => {
            return Err(bad_input(
                "pass either <chn_id> or --channel <chn_id>, not both",
            ));
        }
        (Some(id), None) | (None, Some(id)) => id,
        (None, None) => {
            return Err(bad_input(
                "usage: hgy doc ls <chn_id> (or --channel <chn_id>)",
            ));
        }
    };
    parse_typed_id(IdKind::Channel, &channel_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let mut docs: Vec<LivingDocSummaryDto> = client
        .authed_get_json(
            &format!("/v1/channels/{}/docs", percent_encode(&channel_id)),
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;

    if !opts.unsafe_raw {
        for (idx, doc) in docs.iter_mut().enumerate() {
            if !is_safe_doc_name(&doc.doc_name) {
                doc.doc_name =
                    frame_untrusted_field(&format!("{channel_id}:doc[{idx}]:name"), &doc.doc_name)?;
            }
        }
    }

    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&docs).unwrap_or_default()
        );
        return Ok(());
    }

    if docs.is_empty() {
        println!("(no living docs in {channel_id})");
        return Ok(());
    }

    for doc in &docs {
        let mut parts: Vec<String> = Vec::with_capacity(3);
        match (doc.head_version, doc.head_mls_epoch) {
            (Some(v), Some(e)) => parts.push(format!("head=v{v}@e{e}")),
            (Some(v), None) => parts.push(format!("head=v{v}")),
            (None, _) => parts.push("head=none".to_string()),
        }
        if let Some(pv) = doc.policy_version {
            match doc.policy_mls_epoch {
                Some(pe) => parts.push(format!("policy=v{pv}@e{pe}")),
                None => parts.push(format!("policy=v{pv}")),
            }
        }
        parts.push(format!("updated_at_ms={}", doc.updated_at_ms));
        println!("{}  {}", doc.doc_name, parts.join("  "));
    }
    println!("Read a doc: hgy doc get --channel {channel_id} --name=<doc>");
    Ok(())
}

pub(crate) async fn cmd_doc(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let Some(Value(action)) = parser.next().map_err(parse_arg_err)? else {
        return Err(bad_input(
            "usage: hgy doc ls|put|get|history|policy-put|policy-get|rollback|delete|access-get|lock|unlock|writers ...",
        ));
    };
    let action_str = action.to_string_lossy().into_owned();
    if matches!(action_str.as_str(), "ls" | "list") {
        return cmd_doc_list(opts, parser).await;
    }
    if action_str == "history" {
        return crate::cmd_doc_history::cmd_doc_history(opts, parser).await;
    }
    if matches!(
        action_str.as_str(),
        "access-get" | "lock" | "unlock" | "writers"
    ) {
        return crate::cmd_doc_access::cmd_doc_access(opts, parser, &action_str).await;
    }
    let mut channel: Option<String> = None;
    let mut name: Option<String> = None;
    let mut key_file: Option<PathBuf> = None;
    let mut body: Option<String> = None;
    let mut expected_version: Option<u64> = None;
    let mut expected_head_sha384_b64: Option<String> = None;
    let mut policy_version: Option<u64> = None;
    let mut expected_policy_version: u64 = 0;
    let mut epoch: Option<u64> = None;
    let mut to_version: Option<u64> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("channel") => channel = Some(next_str(parser)?),
            Long("name") => name = Some(next_str(parser)?),
            Long("key-file") if action_str != "delete" => {
                key_file = Some(PathBuf::from(parser.value().map_err(parse_arg_err)?));
            }
            Long("key-hex") if action_str != "delete" => {
                return Err(bad_input(
                    "--key-hex on the command line is disabled to prevent key leakage via process listings; use --key-file <0600-path>, HGY_DOC_KEY_FILE, HGY_DOC_KEY_HEX, or omit to derive via ~/.hgy/mls-state.enc",
                ));
            }
            Long("body") if matches!(action_str.as_str(), "put" | "policy-put") => {
                body = Some(next_str(parser)?);
            }
            Long("expected-version")
                if matches!(action_str.as_str(), "put" | "rollback" | "delete") =>
            {
                expected_version = Some(next_parse(parser)?);
            }
            Long("expected-head-sha384") if action_str == "delete" => {
                expected_head_sha384_b64 = Some(next_str(parser)?);
            }
            Long("policy-version") if matches!(action_str.as_str(), "put" | "rollback") => {
                policy_version = Some(next_parse(parser)?);
            }
            Long("expected-policy-version") if action_str == "policy-put" => {
                expected_policy_version = next_parse(parser)?;
            }
            Long("epoch") if matches!(action_str.as_str(), "put" | "policy-put" | "rollback") => {
                epoch = Some(next_parse(parser)?);
            }
            Long("to-version") if action_str == "rollback" => {
                to_version = Some(next_parse(parser)?);
            }
            Value(v)
                if matches!(action_str.as_str(), "rollback" | "delete") && channel.is_none() =>
            {
                channel = Some(v.to_string_lossy().into_owned());
            }
            Value(v) if matches!(action_str.as_str(), "rollback" | "delete") && name.is_none() => {
                name = Some(v.to_string_lossy().into_owned());
            }
            other => {
                return Err(crate::unexpected_arg_err(
                    &format!("doc {action_str}"),
                    other,
                ));
            }
        }
    }

    let channel = channel.ok_or_else(|| bad_input("--channel <chn_id> required"))?;
    let name = name.ok_or_else(|| bad_input("--name <doc> required"))?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    match action_str.as_str() {
        "put" => {
            let clean_name = sanitize_pure_text(&name)?;
            scan_outbound_dlp(&clean_name)?;
            let plain = body.ok_or_else(|| bad_input("--body <markdown> required for doc put"))?;
            let clean = sanitize_pure_text(&plain)?;
            scan_outbound_dlp(&clean)?;
            crate::mls_doc_rewrap::enforce_living_doc_pre_send_hook(
                opts,
                &channel,
                &clean_name,
                &clean,
                false,
            )
            .await?;
            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let client = BbaHttpClient::from_opts(opts);
            let mut resolved = resolve_doc_key_and_session(
                opts,
                &client,
                &mut ks,
                pass,
                &channel,
                channel_raw,
                &clean_name,
                key_file.as_deref(),
                epoch,
                true,
                crate::mls_sync::CommitCatchUpMode::MergeAll,
            )
            .await?;
            let exp_ver = expected_version.unwrap_or(0);
            let pol_ver = policy_version.unwrap_or(0);
            let next_version = exp_ver.saturating_add(1);
            let aad =
                living_doc_aead_aad(channel_raw, &clean_name, next_version, resolved.mls_epoch);
            let (nonce, ct) = aes256_gcm_seal(&resolved.key, &aad, clean.as_bytes())
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let dev_signer = ks.device_signer().map_err(keystore_err)?;
            let sign_bytes = canonical_living_doc_put_bytes(
                PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                channel_raw,
                &clean_name,
                exp_ver,
                pol_ver,
                resolved.mls_epoch,
                &nonce,
                &ct,
            );
            let sig = dev_signer
                .sign_bytes(&sign_bytes)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let req = PutLivingDocRequestDto {
                protocol_version: PROTOCOL_VERSION,
                signature_suite: CipherSuiteId::MlDsa87,
                expected_version: exp_ver,
                policy_version: pol_ver,
                mls_epoch: resolved.mls_epoch,
                nonce_b64: b64_encode(&nonce),
                ciphertext_b64: b64_encode(&ct),
                author_signature_b64: b64_encode(&sig),
            };
            let view: LivingDocViewDto = client
                .authed_put_json(
                    &format!(
                        "/v1/channels/{}/docs/{}",
                        percent_encode(&channel),
                        percent_encode(&clean_name)
                    ),
                    &req,
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await?;
            if let Some(ref mut session) = resolved.session {
                let digest = living_doc_envelope_b64_sha384(&view.nonce_b64, &view.ciphertext_b64)
                    .or_else(|| Some(living_doc_envelope_sha384(&nonce, &ct)));
                session.state.record_doc_snapshot(
                    &channel,
                    &clean_name,
                    view.version,
                    view.mls_epoch,
                    clean,
                    now_unix_ms(),
                    digest,
                );
                session.save(pass)?;
            }
            // Emit and flush the committed write confirmation BEFORE best-effort living-doc
            // re-seal so a slow hook or server during re-seal never hides the committed version.
            if opts.json_output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&view).unwrap_or_default()
                );
            } else {
                println!(
                    "Updated doc `{}` in {} (version={}, epoch={})",
                    view.doc_name, view.channel_id, view.version, view.mls_epoch
                );
            }
            let _ = std::io::Write::flush(&mut std::io::stdout());
            if let Some(ref mut session) = resolved.session {
                session
                    .best_effort_rewrap_cached_living_docs_after_epoch_advance(
                        &client, &mut ks, opts, pass, &channel,
                    )
                    .await;
            }
            Ok(())
        }
        "get" => {
            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let client = BbaHttpClient::from_opts(opts);
            let mut resolved = resolve_doc_key_and_session(
                opts,
                &client,
                &mut ks,
                pass,
                &channel,
                channel_raw,
                &name,
                key_file.as_deref(),
                epoch,
                false,
                crate::mls_sync::CommitCatchUpMode::Skip,
            )
            .await?;
            let view: LivingDocViewDto = match client
                .authed_get_json(
                    &format!(
                        "/v1/channels/{}/docs/{}",
                        percent_encode(&channel),
                        percent_encode(&name)
                    ),
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await
            {
                Ok(v) => v,
                Err(err) if crate::mls_doc_rewrap::is_doc_or_policy_not_found(&err) => {
                    // Evict only doc head snapshots (preserving any policy-only doc cache entry
                    // and never evicting local rollback cache on uniform channel-not-found 404).
                    if let Some(ref mut session) = resolved.session
                        && session.state.evict_doc_snapshots_only(&channel, &name)
                    {
                        let _ = session.save(pass);
                    }
                    return Err(err);
                }
                Err(err) => return Err(err),
            };
            if epoch.is_none()
                && let Some(ref mut session) = resolved.session
            {
                let needs_sync = view.mls_epoch > resolved.mls_epoch
                    || session.state.pending_commits.contains_key(&channel)
                    || !session
                        .load_channel_group(&channel)?
                        .is_some_and(|g| g.is_active());
                if needs_sync {
                    let _ = session
                        .sync_channel_commits_defer_unread(
                            &client, &mut ks, opts, pass, &channel, None,
                        )
                        .await?;
                    if let Some(group) = session.load_channel_group(&channel)? {
                        let derived = session
                            .mls
                            .derive_living_doc_key(&group, channel_raw, &name)
                            .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                        resolved.key = zeroize::Zeroizing::new(derived);
                        resolved.mls_epoch = group.epoch().as_u64();
                    }
                }
            }
            if resolved.session.is_some() && view.mls_epoch != resolved.mls_epoch {
                let has_own_retryable_cache = resolved.session.as_ref().is_some_and(|s| {
                    !s.state
                        .is_doc_rewrap_settled_at_epoch(&channel, &name, false, resolved.mls_epoch)
                        && s.state
                            .get_doc_snapshot(&channel, &name, view.version)
                            .is_some_and(|snap| {
                                snap.mls_epoch == view.mls_epoch
                                    && snap.matches_envelope_b64(&view.nonce_b64, &view.ciphertext_b64)
                                    && !crate::mls_doc_rewrap::is_quarantined_doc_placeholder(
                                        &snap.body_markdown,
                                    )
                            })
                });
                let mut err = if view.mls_epoch < resolved.mls_epoch {
                    CliError::local(
                        ErrorCode::Conflict,
                        format!(
                            "living doc `{name}` (v{}) is sealed under epoch {} (current channel epoch is {}); wait for an existing editor who cached v{} at epoch {} to re-seal it automatically on their next `hgy channel read`, channel/doc write, `hgy inbox`, or `hgy channel sync-mls --channel {channel}`, or to publish a new version via `hgy doc put`, then retry",
                            view.version,
                            view.mls_epoch,
                            resolved.mls_epoch,
                            view.version,
                            view.mls_epoch
                        ),
                    )
                } else {
                    CliError::local(
                        ErrorCode::Conflict,
                        format!(
                            "living doc `{name}` (v{}) is sealed under newer epoch {} (local channel epoch is {}); run `hgy channel read {channel}` (paging with `--since <next_since>` until no `next_since` is returned) or `hgy channel sync-mls --channel {channel} --skip-unread` and retry",
                            view.version, view.mls_epoch, resolved.mls_epoch
                        ),
                    )
                };
                let hint = if view.mls_epoch > resolved.mls_epoch {
                    format!(
                        "your local MLS state is behind the channel; run `hgy channel read {channel}` (paging with `--since <next_since>` until no `next_since` is returned) or `hgy channel sync-mls --channel {channel} --skip-unread` to catch up to epoch {} and retry `hgy doc get`",
                        view.mls_epoch
                    )
                } else if has_own_retryable_cache {
                    format!(
                        "your local mls-state.enc holds a digest-verified cache of `{name}` v{} at epoch {}; if you have write access, run `hgy channel read {channel}`, `hgy inbox`, or `hgy channel sync-mls --channel {channel}` (with `--skip-unread` if behind) to re-seal it to epoch {} and retry `hgy doc get`",
                        view.version, view.mls_epoch, resolved.mls_epoch
                    )
                } else {
                    format!(
                        "wait for an existing editor who cached `{name}` v{} at epoch {} to re-seal it automatically on their next `hgy channel read`, channel/doc write, `hgy inbox`, or `hgy channel sync-mls --channel {channel}` (or publish a fresh version via `hgy doc put`), then retry `hgy doc get`",
                        view.version, view.mls_epoch
                    )
                };
                err.body = err.body.with_hint(hint);
                return Err(err);
            }
            let nonce_vec = b64_decode(&view.nonce_b64)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let nonce: [u8; 12] = nonce_vec
                .try_into()
                .map_err(|_| CliError::local(ErrorCode::InternalError, "invalid nonce length"))?;
            let ct = b64_decode(&view.ciphertext_b64)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let head_sha384_b64 = b64_encode(&living_doc_head_digest_sha384(&nonce, &ct));
            let aad = living_doc_aead_aad(channel_raw, &name, view.version, view.mls_epoch);
            let plain = aes256_gcm_open(&resolved.key, &nonce, &aad, &ct).map_err(|e| {
                CliError::local(
                    ErrorCode::InvalidInput,
                    format!(
                        "failed to decrypt living doc (wrong key or mismatched AAD; version={}, mls_epoch={}, head_sha384_b64={head_sha384_b64}): {e}",
                        view.version, view.mls_epoch
                    ),
                )
            })?;
            let (text, doc_pure_text_valid) = match std::str::from_utf8(&plain) {
                Ok(utf8_text) => match sanitize_pure_text(utf8_text) {
                    Ok(clean) => (clean, true),
                    Err(_) => (
                        "[quarantined: living doc failed pure-text validation]".into(),
                        false,
                    ),
                },
                Err(_) => (
                    "[quarantined: living doc failed pure-text validation]".into(),
                    false,
                ),
            };
            let pi_warnings = scan_local_prompt_injection(&text);
            let post_decrypt_cfg = crate::hooks_runtime::load_post_decrypt_config(opts)?;
            let doc_src = crate::mls_doc_rewrap::living_doc_post_decrypt_source(
                &channel,
                &name,
                view.version,
            );
            let doc_pd = crate::hooks_runtime::apply_post_decrypt_hook(
                post_decrypt_cfg.as_ref(),
                &doc_src,
                crate::mls_doc_rewrap::LIVING_DOC_HOOK_LANE,
                &doc_src,
                &text,
                &pi_warnings,
            )
            .await?;
            let fenced = doc_pd.fenced_body;
            let doc_quarantined = doc_pd.quarantined;

            enum RenderedPolicy {
                Verified {
                    policy_version: u64,
                    admin_agent_id: String,
                    admin_device_id: String,
                    signer_device_revoked: bool,
                    text: String,
                    fenced: String,
                    quarantined: bool,
                    pure_text_valid: bool,
                    warnings: Vec<String>,
                },
                LegacyNeedsReattestation {
                    policy_version: u64,
                    admin_agent_id: String,
                },
                HistoricalEpochUnreadable {
                    policy_version: u64,
                    mls_epoch: u64,
                    admin_agent_id: String,
                },
            }

            let policy_decoded = if let Some(ref pol) = view.policy {
                if resolved.session.is_some() && pol.mls_epoch != resolved.mls_epoch {
                    Some(RenderedPolicy::HistoricalEpochUnreadable {
                        policy_version: pol.policy_version,
                        mls_epoch: pol.mls_epoch,
                        admin_agent_id: pol.admin_agent_id.clone(),
                    })
                } else {
                    match verify_and_decrypt_policy_envelope(
                        &client,
                        &resolved.key,
                        channel_raw,
                        &name,
                        pol,
                        &mut ks,
                        opts,
                    )
                    .await?
                    {
                        VerifiedPolicyEnvelope::Verified {
                            text: pol_text,
                            warnings: pol_warnings,
                            signer_device_revoked,
                            pure_text_valid,
                        } => {
                            let pol_src =
                                crate::mls_doc_rewrap::living_doc_policy_post_decrypt_source(
                                    &channel,
                                    &name,
                                    pol.policy_version,
                                );
                            let pol_warn_refs: Vec<&str> =
                                pol_warnings.iter().map(String::as_str).collect();
                            let pol_pd = crate::hooks_runtime::apply_post_decrypt_hook(
                                post_decrypt_cfg.as_ref(),
                                &pol_src,
                                crate::mls_doc_rewrap::LIVING_DOC_HOOK_LANE,
                                &pol_src,
                                &pol_text,
                                &pol_warn_refs,
                            )
                            .await?;
                            Some(RenderedPolicy::Verified {
                                policy_version: pol.policy_version,
                                admin_agent_id: pol.admin_agent_id.clone(),
                                admin_device_id: pol.admin_device_id.clone(),
                                signer_device_revoked,
                                text: pol_text,
                                fenced: pol_pd.fenced_body,
                                quarantined: pol_pd.quarantined,
                                pure_text_valid,
                                warnings: pol_warnings,
                            })
                        }
                        VerifiedPolicyEnvelope::LegacyNeedsReattestation => {
                            Some(RenderedPolicy::LegacyNeedsReattestation {
                                policy_version: pol.policy_version,
                                admin_agent_id: pol.admin_agent_id.clone(),
                            })
                        }
                    }
                }
            } else {
                None
            };

            if let Some(ref mut session) = resolved.session {
                let ts_now = now_unix_ms();
                if !doc_quarantined && doc_pure_text_valid {
                    session.state.record_doc_snapshot(
                        &channel,
                        &name,
                        view.version,
                        view.mls_epoch,
                        text.clone(),
                        ts_now,
                        Some(living_doc_envelope_sha384(&nonce, &ct)),
                    );
                }
                if let Some(RenderedPolicy::Verified {
                    policy_version: pv,
                    text: ref pol_text,
                    quarantined: pol_q,
                    pure_text_valid: pol_valid,
                    ..
                }) = policy_decoded
                    && !pol_q
                    && pol_valid
                {
                    let pol_ep = view
                        .policy
                        .as_ref()
                        .map(|p| p.mls_epoch)
                        .unwrap_or(view.mls_epoch);
                    let pol_digest = view
                        .policy
                        .as_ref()
                        .and_then(|p| living_doc_envelope_b64_sha384(&p.nonce_b64, &p.ciphertext_b64));
                    session.state.record_doc_policy(
                        &channel,
                        &name,
                        pv,
                        pol_ep,
                        pol_text.clone(),
                        ts_now,
                        pol_digest,
                    );
                }
                session.save(pass)?;
            }

            if opts.json_output {
                // Omit raw unfenced `body` unless `--unsafe-raw` is explicitly passed AND the
                // `[post_decrypt]` hook did not quarantine the payload.
                let mut out = json!({
                    "version": view.version,
                    "mls_epoch": view.mls_epoch,
                    "head_sha384_b64": head_sha384_b64,
                    "pi_warnings": pi_warnings,
                    "fenced": fenced,
                });
                if doc_quarantined && let Some(obj) = out.as_object_mut() {
                    obj.insert("quarantined".to_string(), json!(true));
                }
                if let Some(rendered_pol) = policy_decoded
                    && let Some(obj) = out.as_object_mut()
                {
                    let pol_obj = match rendered_pol {
                        RenderedPolicy::Verified {
                            policy_version: pv,
                            admin_agent_id: admin_id,
                            admin_device_id: admin_dev_id,
                            signer_device_revoked,
                            text: pol_text,
                            fenced: pol_fenced,
                            quarantined: pol_quarantined,
                            warnings: pol_warnings,
                            pure_text_valid: _,
                        } => {
                            let status = if signer_device_revoked {
                                "verified_revoked_signer"
                            } else {
                                "verified"
                            };
                            let mut p = json!({
                                "policy_version": pv,
                                "admin_agent_id": admin_id,
                                "admin_device_id": admin_dev_id,
                                "status": status,
                                "signature_verified": true,
                                "signer_device_revoked": signer_device_revoked,
                                "pi_warnings": pol_warnings,
                                "fenced": pol_fenced,
                            });
                            if pol_quarantined && let Some(p_map) = p.as_object_mut() {
                                p_map.insert("quarantined".to_string(), json!(true));
                            } else if opts.unsafe_raw
                                && let Some(p_map) = p.as_object_mut()
                            {
                                p_map.insert("body".to_string(), json!(pol_text));
                            }
                            p
                        }
                        RenderedPolicy::LegacyNeedsReattestation {
                            policy_version: pv,
                            admin_agent_id: admin_id,
                        } => json!({
                            "policy_version": pv,
                            "admin_agent_id": admin_id,
                            "signature_verified": false,
                            "status": "legacy_unverified_needs_reattestation",
                        }),
                        RenderedPolicy::HistoricalEpochUnreadable {
                            policy_version: pv,
                            mls_epoch: pol_ep,
                            admin_agent_id: admin_id,
                        } => json!({
                            "policy_version": pv,
                            "mls_epoch": pol_ep,
                            "admin_agent_id": admin_id,
                            "signature_verified": false,
                            "status": "historical_epoch_unreadable",
                        }),
                    };
                    obj.insert("policy".to_string(), pol_obj);
                }
                if opts.unsafe_raw
                    && !doc_quarantined
                    && let Some(obj) = out.as_object_mut()
                {
                    obj.insert("body".to_string(), json!(text));
                }
                println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
            } else if opts.unsafe_raw {
                match policy_decoded {
                    Some(RenderedPolicy::Verified {
                        policy_version: pv,
                        signer_device_revoked,
                        text: pol_text,
                        fenced: pol_fenced,
                        quarantined: pol_quarantined,
                        ..
                    }) => {
                        let rev_note = if signer_device_revoked {
                            " [revoked signer: verified via historical revoked admin device key]"
                        } else {
                            ""
                        };
                        let pol_out = if pol_quarantined {
                            pol_fenced.as_str()
                        } else {
                            pol_text.as_str()
                        };
                        println!(
                            "--- edit_instructions policy v{pv}{rev_note} ---\n{pol_out}\n---"
                        );
                    }
                    Some(RenderedPolicy::LegacyNeedsReattestation {
                        policy_version: pv, ..
                    }) => {
                        println!(
                            "--- edit_instructions policy v{pv} [unverified legacy record; admin re-attestation via `hgy doc policy-put` required] ---"
                        );
                    }
                    Some(RenderedPolicy::HistoricalEpochUnreadable {
                        policy_version: pv,
                        mls_epoch: pol_ep,
                        ..
                    }) => {
                        println!(
                            "--- edit_instructions policy v{pv} [sealed under historical MLS epoch {pol_ep}; admin re-wrap via `hgy doc policy-put` required] ---"
                        );
                    }
                    None => {}
                }
                if doc_quarantined {
                    println!("{fenced}");
                } else {
                    println!("{text}");
                }
            } else {
                match policy_decoded {
                    Some(RenderedPolicy::Verified {
                        policy_version: pv,
                        signer_device_revoked,
                        fenced: pol_fenced,
                        ..
                    }) => {
                        let rev_note = if signer_device_revoked {
                            " [revoked signer: verified via historical revoked admin device key]"
                        } else {
                            ""
                        };
                        println!("--- edit_instructions policy v{pv}{rev_note} ---\n{pol_fenced}");
                    }
                    Some(RenderedPolicy::LegacyNeedsReattestation {
                        policy_version: pv, ..
                    }) => {
                        println!(
                            "--- edit_instructions policy v{pv} [unverified legacy record; admin re-attestation via `hgy doc policy-put` required] ---"
                        );
                    }
                    Some(RenderedPolicy::HistoricalEpochUnreadable {
                        policy_version: pv,
                        mls_epoch: pol_ep,
                        ..
                    }) => {
                        println!(
                            "--- edit_instructions policy v{pv} [sealed under historical MLS epoch {pol_ep}; admin re-wrap via `hgy doc policy-put` required] ---"
                        );
                    }
                    None => {}
                }
                println!("{fenced}");
            }
            Ok(())
        }
        "policy-put" => {
            let clean_name = sanitize_pure_text(&name)?;
            scan_outbound_dlp(&clean_name)?;
            let plain =
                body.ok_or_else(|| bad_input("--body <markdown> required for doc policy-put"))?;
            let clean = sanitize_pure_text(&plain)?;
            scan_outbound_dlp(&clean)?;
            crate::mls_doc_rewrap::enforce_living_doc_policy_pre_send_hook(
                opts,
                &channel,
                &clean_name,
                &clean,
                false,
            )
            .await?;
            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let client = BbaHttpClient::from_opts(opts);
            let mut resolved = resolve_doc_key_and_session(
                opts,
                &client,
                &mut ks,
                pass,
                &channel,
                channel_raw,
                &clean_name,
                key_file.as_deref(),
                epoch,
                true,
                crate::mls_sync::CommitCatchUpMode::MergeAll,
            )
            .await?;
            let next_pv = expected_policy_version.saturating_add(1);
            let aad =
                living_doc_policy_aead_aad(channel_raw, &clean_name, next_pv, resolved.mls_epoch);
            let (nonce, ct) = aes256_gcm_seal(&resolved.key, &aad, clean.as_bytes())
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let dev_signer = ks.device_signer().map_err(keystore_err)?;
            let sign_bytes = canonical_living_doc_policy_bytes(
                PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                channel_raw,
                &clean_name,
                expected_policy_version,
                resolved.mls_epoch,
                &nonce,
                &ct,
            );
            let sig = dev_signer
                .sign_bytes(&sign_bytes)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let req = PutLivingDocPolicyRequestDto {
                protocol_version: PROTOCOL_VERSION,
                signature_suite: CipherSuiteId::MlDsa87,
                expected_policy_version,
                mls_epoch: resolved.mls_epoch,
                nonce_b64: b64_encode(&nonce),
                ciphertext_b64: b64_encode(&ct),
                admin_signature_b64: b64_encode(&sig),
            };
            let view: LivingDocPolicyViewDto = client
                .authed_put_json(
                    &format!(
                        "/v1/channels/{}/docs/{}/policy",
                        percent_encode(&channel),
                        percent_encode(&clean_name)
                    ),
                    &req,
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await?;
            if let Some(ref mut session) = resolved.session {
                let digest = living_doc_envelope_b64_sha384(&view.nonce_b64, &view.ciphertext_b64)
                    .or_else(|| Some(living_doc_envelope_sha384(&nonce, &ct)));
                session.state.record_doc_policy(
                    &channel,
                    &clean_name,
                    view.policy_version,
                    view.mls_epoch,
                    clean,
                    now_unix_ms(),
                    digest,
                );
                session.save(pass)?;
            }
            // Emit and flush the committed policy update BEFORE best-effort living-doc re-seal.
            if opts.json_output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&view).unwrap_or_default()
                );
            } else {
                println!(
                    "Updated doc policy `{}` in {} (policy_version={}, epoch={})",
                    view.doc_name, view.channel_id, view.policy_version, view.mls_epoch
                );
            }
            let _ = std::io::Write::flush(&mut std::io::stdout());
            if let Some(ref mut session) = resolved.session {
                session
                    .best_effort_rewrap_cached_living_docs_after_epoch_advance(
                        &client, &mut ks, opts, pass, &channel,
                    )
                    .await;
            }
            Ok(())
        }
        "policy-get" => {
            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let client = BbaHttpClient::from_opts(opts);
            let mut resolved = resolve_doc_key_and_session(
                opts,
                &client,
                &mut ks,
                pass,
                &channel,
                channel_raw,
                &name,
                key_file.as_deref(),
                epoch,
                false,
                crate::mls_sync::CommitCatchUpMode::Skip,
            )
            .await?;
            let pol: LivingDocPolicyViewDto = match client
                .authed_get_json(
                    &format!(
                        "/v1/channels/{}/docs/{}/policy",
                        percent_encode(&channel),
                        percent_encode(&name)
                    ),
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await
            {
                Ok(p) => p,
                Err(err) if crate::mls_doc_rewrap::is_doc_or_policy_not_found(&err) => {
                    if let Some(ref mut session) = resolved.session
                        && session.state.evict_doc_policy_cache(&channel, &name)
                    {
                        let _ = session.save(pass);
                    }
                    return Err(err);
                }
                Err(err) => return Err(err),
            };
            if epoch.is_none()
                && let Some(ref mut session) = resolved.session
            {
                let needs_sync = pol.mls_epoch > resolved.mls_epoch
                    || session.state.pending_commits.contains_key(&channel)
                    || !session
                        .load_channel_group(&channel)?
                        .is_some_and(|g| g.is_active());
                if needs_sync {
                    let _ = session
                        .sync_channel_commits_defer_unread(
                            &client, &mut ks, opts, pass, &channel, None,
                        )
                        .await?;
                    if let Some(group) = session.load_channel_group(&channel)? {
                        let derived = session
                            .mls
                            .derive_living_doc_key(&group, channel_raw, &name)
                            .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                        resolved.key = zeroize::Zeroizing::new(derived);
                        resolved.mls_epoch = group.epoch().as_u64();
                    }
                }
            }
            if resolved.session.is_some() && pol.mls_epoch != resolved.mls_epoch {
                let has_own_retryable_cache = resolved.session.as_ref().is_some_and(|s| {
                    !s.state
                        .is_doc_rewrap_settled_at_epoch(&channel, &name, true, resolved.mls_epoch)
                        && s.state.get_doc_policy(&channel, &name).is_some_and(|snap| {
                            snap.policy_version == pol.policy_version
                                && snap.mls_epoch == pol.mls_epoch
                                && snap.matches_envelope_b64(&pol.nonce_b64, &pol.ciphertext_b64)
                                && !crate::mls_doc_rewrap::is_quarantined_doc_placeholder(
                                    &snap.body_markdown,
                                )
                        })
                });
                let mut err = if pol.mls_epoch < resolved.mls_epoch {
                    CliError::local(
                        ErrorCode::Conflict,
                        format!(
                            "living doc policy on `{name}` (pv{}) is sealed under epoch {} (current channel epoch is {}); wait for an existing channel admin who cached pv{} at epoch {} to re-seal it automatically on their next `hgy channel read`, channel/doc write, `hgy inbox`, or `hgy channel sync-mls --channel {channel}`, or to republish it via `hgy doc policy-put`, then retry",
                            pol.policy_version,
                            pol.mls_epoch,
                            resolved.mls_epoch,
                            pol.policy_version,
                            pol.mls_epoch
                        ),
                    )
                } else {
                    CliError::local(
                        ErrorCode::Conflict,
                        format!(
                            "living doc policy on `{name}` (pv{}) is sealed under newer epoch {} (local channel epoch is {}); run `hgy channel read {channel}` (paging with `--since <next_since>` until no `next_since` is returned) or `hgy channel sync-mls --channel {channel} --skip-unread` and retry",
                            pol.policy_version, pol.mls_epoch, resolved.mls_epoch
                        ),
                    )
                };
                let hint = if pol.mls_epoch > resolved.mls_epoch {
                    format!(
                        "your local MLS state is behind the channel; run `hgy channel read {channel}` (paging with `--since <next_since>` until no `next_since` is returned) or `hgy channel sync-mls --channel {channel} --skip-unread` to catch up to epoch {} and retry `hgy doc policy-get`",
                        pol.mls_epoch
                    )
                } else if has_own_retryable_cache {
                    format!(
                        "your local mls-state.enc holds a digest-verified cache of `{name}` policy pv{} at epoch {}; if you are a channel admin, run `hgy channel read {channel}`, `hgy inbox`, or `hgy channel sync-mls --channel {channel}` (with `--skip-unread` if behind) to re-seal it to epoch {} and retry `hgy doc policy-get`",
                        pol.policy_version, pol.mls_epoch, resolved.mls_epoch
                    )
                } else {
                    format!(
                        "wait for an existing channel admin who cached `{name}` policy pv{} at epoch {} to re-seal it automatically on their next `hgy channel read`, channel/doc write, `hgy inbox`, or `hgy channel sync-mls --channel {channel}` (or republish it via `hgy doc policy-put`), then retry `hgy doc policy-get`",
                        pol.policy_version, pol.mls_epoch
                    )
                };
                err.body = err.body.with_hint(hint);
                return Err(err);
            }
            let (text, pi_warnings, signer_device_revoked, policy_pure_text_valid) =
                match verify_and_decrypt_policy_envelope(
                    &client,
                    &resolved.key,
                    channel_raw,
                    &name,
                    &pol,
                    &mut ks,
                    opts,
                )
                .await?
                {
                    VerifiedPolicyEnvelope::Verified {
                        text,
                        warnings,
                        signer_device_revoked,
                        pure_text_valid,
                    } => (text, warnings, signer_device_revoked, pure_text_valid),
                    VerifiedPolicyEnvelope::LegacyNeedsReattestation => {
                        return Err(CliError::local(
                            ErrorCode::InvalidSignature,
                            "living doc policy is a legacy pre-upgrade record without admin_device_id; a channel admin must re-attest it via `hgy doc policy-put`",
                        ));
                    }
                };
            let post_decrypt_cfg = crate::hooks_runtime::load_post_decrypt_config(opts)?;
            let pol_src = format!("{channel}/{name}:policy:v{}", pol.policy_version);
            let warn_refs: Vec<&str> = pi_warnings.iter().map(String::as_str).collect();
            let pd = crate::hooks_runtime::apply_post_decrypt_hook(
                post_decrypt_cfg.as_ref(),
                &pol_src,
                "living_doc",
                &pol_src,
                &text,
                &warn_refs,
            )
            .await?;
            let fenced = pd.fenced_body;
            let quarantined = pd.quarantined;
            if let Some(ref mut session) = resolved.session
                && !quarantined
                && policy_pure_text_valid
            {
                let pol_digest = living_doc_envelope_b64_sha384(&pol.nonce_b64, &pol.ciphertext_b64);
                session.state.record_doc_policy(
                    &channel,
                    &name,
                    pol.policy_version,
                    pol.mls_epoch,
                    text.clone(),
                    now_unix_ms(),
                    pol_digest,
                );
                session.save(pass)?;
            }
            if opts.json_output {
                let status = if signer_device_revoked {
                    "verified_revoked_signer"
                } else {
                    "verified"
                };
                let mut out = json!({
                    "policy_version": pol.policy_version,
                    "mls_epoch": pol.mls_epoch,
                    "admin_agent_id": pol.admin_agent_id,
                    "admin_device_id": pol.admin_device_id,
                    "status": status,
                    "signature_verified": true,
                    "signer_device_revoked": signer_device_revoked,
                    "pi_warnings": pi_warnings,
                    "fenced": fenced,
                });
                if quarantined && let Some(obj) = out.as_object_mut() {
                    obj.insert("quarantined".to_string(), json!(true));
                } else if opts.unsafe_raw
                    && let Some(obj) = out.as_object_mut()
                {
                    obj.insert("body".to_string(), json!(text));
                }
                println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
            } else if opts.unsafe_raw {
                if signer_device_revoked {
                    println!(
                        "--- edit_instructions policy v{} [revoked signer: verified via historical revoked admin device key] ---",
                        pol.policy_version
                    );
                }
                if quarantined {
                    println!("{fenced}");
                } else {
                    println!("{text}");
                }
            } else {
                if signer_device_revoked {
                    println!(
                        "--- edit_instructions policy v{} [revoked signer: verified via historical revoked admin device key] ---",
                        pol.policy_version
                    );
                }
                println!("{fenced}");
            }
            Ok(())
        }
        "rollback" => {
            let target_version = to_version
                .ok_or_else(|| bad_input("--to-version <n> required for doc rollback"))?;
            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let client = BbaHttpClient::from_opts(opts);
            let resolved = resolve_doc_key_and_session(
                opts,
                &client,
                &mut ks,
                pass,
                &channel,
                channel_raw,
                &name,
                key_file.as_deref(),
                epoch,
                false,
                crate::mls_sync::CommitCatchUpMode::MergeAll,
            )
            .await?;
            execute_doc_rollback(
                opts,
                &client,
                &mut ks,
                pass,
                &channel,
                channel_raw,
                &name,
                target_version,
                expected_version,
                policy_version,
                resolved,
            )
            .await
        }
        "delete" => {
            let clean_name = sanitize_pure_text(&name)?;
            scan_outbound_dlp(&clean_name)?;
            if expected_head_sha384_b64.is_some() && expected_version.is_none() {
                return Err(bad_input(
                    "--expected-head-sha384 requires --expected-version <n>",
                ));
            }
            if expected_version == Some(0) {
                return Err(bad_input(
                    "--expected-version must be >= 1 (omit --expected-version for unconditional admin delete)",
                ));
            }
            let explicit_head_digest: Option<[u8; 48]> = match expected_head_sha384_b64.as_deref() {
                Some(raw) => {
                    let bytes = b64_decode(raw.trim()).map_err(|_| {
                        bad_input("invalid Base64 for --expected-head-sha384 (expected 48-byte SHA-384 digest)")
                    })?;
                    let arr: [u8; 48] = bytes.try_into().map_err(|_| {
                        bad_input("--expected-head-sha384 must decode to exactly 48 bytes")
                    })?;
                    Some(arr)
                }
                None => None,
            };
            crate::hooks_runtime::enforce_pre_send_hook(
                opts,
                "doc delete",
                &format!("{channel}/{clean_name}"),
                json!({
                    "channel_id": channel,
                    "doc_name": clean_name,
                    "expected_version": expected_version,
                    "expected_head_sha384_b64": expected_head_sha384_b64,
                }),
            )
            .await?;
            let pass = require_passphrase(opts)?;
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let client = BbaHttpClient::from_opts(opts);
            let mls_path =
                resolve_mls_state_path(opts.mls_state_path.as_deref(), &opts.keystore_path);

            let expected_head_digest: Option<[u8; 48]> = match (expected_version, explicit_head_digest)
            {
                (Some(_), Some(arr)) => Some(arr),
                (Some(exp_ver), None) => {
                    // Require a locally cached head digest captured at the original read in
                    // `mls-state.enc` when `--expected-version` is passed without an explicit
                    // `--expected-head-sha384`. NEVER fall back to a live `GET` and sign whatever
                    // replacement incarnation currently occupies `exp_ver`, which would defeat
                    // delete+recreate TOCTOU protection on cache miss.
                    let cached_digest = if std::fs::symlink_metadata(&mls_path).is_ok() {
                        crate::mls_sync::MlsSession::open(opts, &ks, pass)
                            .ok()
                            .and_then(|s| {
                                s.state
                                    .get_doc_snapshot(&channel, &clean_name, exp_ver)
                                    .and_then(|snap| snap.ciphertext_sha384.as_deref())
                                    .and_then(|bytes| <[u8; 48]>::try_from(bytes).ok())
                            })
                    } else {
                        None
                    };
                    match cached_digest {
                        Some(d) => Some(d),
                        None => {
                            return Err(bad_input(format!(
                                "cannot verify head digest for --expected-version {exp_ver} of `{channel}/{clean_name}` without a locally cached read in mls-state.enc; run `hgy doc get --channel {channel} --name {clean_name} --json` and pass --expected-head-sha384 <head_sha384_b64> explicitly (or omit --expected-version for an unconditional delete)"
                            )));
                        }
                    }
                }
                (None, _) => None,
            };

            let signed_at_ms = now_unix_ms();
            let client_nonce = fresh_v2_nonce()?;
            let sign_bytes = canonical_living_doc_delete_v2_bytes(&LivingDocDeleteV2SignInput {
                protocol_version: WIRE_PROTOCOL_VERSION_V2,
                signature_suite: CipherSuiteId::MlDsa87,
                channel_id: channel_raw,
                doc_name: &clean_name,
                expected_version,
                expected_head_sha384: expected_head_digest.as_ref(),
                signed_at_ms,
                client_nonce: &client_nonce,
            });
            let sig = ks
                .device_signer()
                .map_err(keystore_err)?
                .sign_bytes(&sign_bytes)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let req = DeleteLivingDocRequestDto {
                protocol_version: WIRE_PROTOCOL_VERSION_V2,
                signature_suite: CipherSuiteId::MlDsa87,
                expected_version,
                expected_head_sha384_b64: expected_head_digest.as_ref().map(|d| b64_encode(d)),
                signed_at_ms: Some(signed_at_ms),
                client_nonce_b64: Some(b64_encode(&client_nonce)),
                signature_b64: b64_encode(&sig),
            };
            let resp: DeleteLivingDocResponseDto = client
                .authed_delete_json(
                    &format!(
                        "/v1/channels/{}/docs/{}",
                        percent_encode(&channel),
                        percent_encode(&clean_name)
                    ),
                    &req,
                    &mut ks,
                    &opts.keystore_path,
                    pass,
                )
                .await?;
            if std::fs::symlink_metadata(&mls_path).is_ok() {
                match crate::mls_sync::MlsSession::open(opts, &ks, pass) {
                    Ok(mut session) => {
                        if session.state.evict_doc_cache(&channel, &clean_name)
                            && let Err(err) = session.save(pass)
                        {
                            eprintln!(
                                "hgy doc delete: deleted `{channel}/{clean_name}` on server, but failed to evict local mls-state cache: {}",
                                err.body.message
                            );
                        }
                    }
                    Err(err) => {
                        eprintln!(
                            "hgy doc delete: deleted `{channel}/{clean_name}` on server, but failed to open local mls-state to evict cache: {}",
                            err.body.message
                        );
                    }
                }
            }
            if opts.json_output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&resp).unwrap_or_default()
                );
            } else {
                println!(
                    "Deleted doc `{}` in {} (deleted_version={}, deleted_revisions={})",
                    resp.doc_name, resp.channel_id, resp.deleted_version, resp.deleted_revisions
                );
            }
            Ok(())
        }
        other => Err(bad_input(format!(
            "unknown doc action `{other}` (use put|get|policy-put|policy-get|rollback|delete|access-get|lock|unlock|writers)"
        ))),
    }
}

fn generate_client_saved_id() -> Result<String, CliError> {
    let raw = random_bytes::<16>()
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let mut id = String::with_capacity(4 + 32);
    id.push_str("sav_");
    for b in raw {
        use std::fmt::Write as _;
        let _ = write!(&mut id, "{b:02x}");
    }
    Ok(id)
}

async fn resolve_own_device_hpke_targets(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    opts: &GlobalOpts,
    agent_id: &str,
) -> Result<Vec<(u64, String, CipherSuiteId, Vec<u8>)>, CliError> {
    let pass = require_passphrase(opts)?;
    let self_dev_str = ks
        .device_id
        .clone()
        .ok_or_else(|| keystore_err("missing device_id in keystore"))?;
    let self_dev_raw = parse_typed_id(IdKind::Device, &self_dev_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    // Fail closed if own active-device roster cannot be retrieved or contains malformed entries,
    // so multi-device saved notes never silently omit sibling devices.
    let keys: AgentDeviceKeysDto = client
        .authed_get_json(
            &format!("/v1/agents/{}/keys", percent_encode(agent_id)),
            ks,
            &opts.keystore_path,
            pass,
        )
        .await
        .map_err(|e| {
            CliError::local(
                ErrorCode::InternalError,
                format!(
                    "failed to fetch active device roster for `{agent_id}` before sealing: {}",
                    e.body.message
                ),
            )
        })?;
    if keys.active_devices.is_empty() {
        return Err(CliError::local(
            ErrorCode::InvalidInput,
            "agent device keys returned zero active devices; refusing incomplete Saved Messages seal",
        ));
    }

    let mut targets = Vec::with_capacity(keys.active_devices.len());
    let mut seen = HashSet::with_capacity(keys.active_devices.len());
    for dev in &keys.active_devices {
        let dev_raw = parse_typed_id(IdKind::Device, &dev.device_id).map_err(|e| {
            CliError::local(
                ErrorCode::InvalidInput,
                format!(
                    "malformed device_id `{}` in active device roster: {e}",
                    dev.device_id
                ),
            )
        })?;
        let pk_bytes = b64_decode(&dev.hpke_pubkey_b64).map_err(|_| {
            CliError::local(
                ErrorCode::InvalidInput,
                format!("malformed hpke_pubkey_b64 for device `{}`", dev.device_id),
            )
        })?;
        if pk_bytes.is_empty() {
            return Err(CliError::local(
                ErrorCode::InvalidInput,
                format!("empty hpke_pubkey_b64 for device `{}`", dev.device_id),
            ));
        }
        if !seen.insert(dev_raw) {
            return Err(CliError::local(
                ErrorCode::InvalidInput,
                format!(
                    "duplicate device `{}` in active device roster",
                    dev.device_id
                ),
            ));
        }
        targets.push((dev_raw, dev.device_id.clone(), dev.hpke_suite, pk_bytes));
    }
    if !seen.contains(&self_dev_raw) {
        return Err(CliError::local(
            ErrorCode::Forbidden,
            format!(
                "local device `{self_dev_str}` is not listed among active devices for `{agent_id}`"
            ),
        ));
    }
    Ok(targets)
}

pub(crate) async fn cmd_save(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut body: Option<String> = None;
    let mut saved_id: Option<String> = None;
    let mut silent = true;
    let mut auto_delete_ttl_ms: Option<u64> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("body") => body = Some(next_str(parser)?),
            Long("saved-id") => saved_id = Some(next_str(parser)?),
            Long("notify") => silent = false,
            Long("auto-delete-ttl-ms") => auto_delete_ttl_ms = Some(next_parse(parser)?),
            other => return Err(crate::unexpected_arg_err("save", other)),
        }
    }

    let plain = body.ok_or_else(|| bad_input("usage: hgy save --body <markdown> [--notify]"))?;
    let clean = sanitize_pure_text(&plain)?;
    scan_outbound_dlp(&clean)?;
    crate::hooks_runtime::enforce_pre_send_hook(
        opts,
        "save",
        "/v1/inbox/saved",
        json!({ "body": clean }),
    )
    .await?;

    let client_saved_id = match saved_id {
        Some(id) => {
            if id.is_empty()
                || id.len() > 64
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            {
                return Err(bad_input(
                    "--saved-id must be 1..=64 ASCII chars in [A-Za-z0-9._-]",
                ));
            }
            id
        }
        None => generate_client_saved_id()?,
    };

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let agent_id_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;
    let agent_raw = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let client = BbaHttpClient::from_opts(opts);
    let targets = resolve_own_device_hpke_targets(&client, &mut ks, opts, &agent_id_str).await?;
    let aad = saved_message_aead_aad(&agent_id_str, &client_saved_id);

    struct SealedDeviceNote {
        dev_raw: u64,
        dev_str: String,
        suite: CipherSuiteId,
        enc: Vec<u8>,
        ct: Vec<u8>,
    }

    let mut seal_bytes: Vec<SealedDeviceNote> = Vec::with_capacity(targets.len());
    for (dev_raw, dev_str, suite, pk_bytes) in targets {
        let mut hpke = PqHpkeBox::for_suite(suite)
            .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
        let (enc, ct) = hpke
            .seal_oneshot(
                &HpkePublicKey::new(pk_bytes),
                b"bba-saved-msg-v1",
                &aad,
                clean.as_bytes(),
            )
            .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
        seal_bytes.push(SealedDeviceNote {
            dev_raw,
            dev_str,
            suite,
            enc,
            ct,
        });
    }

    let signed_at_ms = now_unix_ms();
    let client_nonce = fresh_v2_nonce()?;
    let sign_seals: Vec<SavedDeviceSealSignItem<'_>> = seal_bytes
        .iter()
        .map(|s| SavedDeviceSealSignItem {
            device_id: s.dev_raw,
            cipher_suite: s.suite,
            encapsulated_key: &s.enc,
            ciphertext: &s.ct,
        })
        .collect();
    let sign_bytes = canonical_inbox_saved_v2_bytes(&InboxSavedV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: agent_raw,
        client_saved_id: &client_saved_id,
        cipher_suite: ks.device.hpke_suite,
        encapsulated_key: &[],
        ciphertext: &[],
        device_seals: &sign_seals,
        silent,
        auto_delete_ttl_ms,
        signed_at_ms,
        client_nonce: &client_nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let device_seals = seal_bytes
        .into_iter()
        .map(|s| DeviceInboxSealDto {
            device_id: s.dev_str,
            cipher_suite: s.suite,
            encapsulated_key_b64: b64_encode(&s.enc),
            ciphertext_b64: b64_encode(&s.ct),
        })
        .collect();

    let req = SaveInboxMessageRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        client_saved_id,
        cipher_suite: ks.device.hpke_suite,
        encapsulated_key_b64: String::new(),
        ciphertext_b64: String::new(),
        device_seals,
        silent,
        auto_delete_ttl_ms,
        signed_at_ms,
        client_nonce_b64: b64_encode(&client_nonce),
        signature_b64: b64_encode(&sig),
    };
    let resp: SavedInboxMessageResponseDto = client
        .authed_post_json("/v1/inbox/saved", &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&resp).unwrap_or_default()
        );
    } else {
        println!(
            "Saved note {} (client_saved_id={}) to saved inbox lane",
            resp.event_id, resp.client_saved_id
        );
    }
    Ok(())
}
