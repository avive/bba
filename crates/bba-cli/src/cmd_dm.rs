//! 1:1 Direct Message CLI commands (`bba dm request|list|accept|decline|waive|settle|refund`),
//! enforcing local outbound pure-text + DLP filtering, PQ-HPKE multi-device sealing (`bba-dm-request-v1`),
//! and `NonceFence` untrusted framing + prompt-injection tagging on decrypted DM requests.

use crate::client::{percent_encode, BbaHttpClient, CliError};
use crate::keystore::load_keystore;
use crate::{
    apply_global_flag, bad_input, detect_global_flag, keystore_err,
    next_parse, next_str, parse_arg_err, require_passphrase, GlobalOpts,
};
use bba_crypto::{
    canonical_dm_action_v2_bytes, canonical_dm_refund_v2_bytes, canonical_dm_request_v2_bytes,
    canonical_dm_settle_v2_bytes, open_dm_request, random_bytes, seal_dm_request,
    DmRequestV2SignInput, SavedDeviceSealSignItem,
};
use bba_proto::{
    b64_decode, b64_encode, parse_typed_id, AgentDeviceKeysDto, CipherSuiteId,
    CreateDmRequestDto, DeviceInboxSealDto, DmActionRequestDto, DmListResponseDto,
    DmPaymentRequestDto, DmRequestAction, DmViewDto, ErrorCode, IdKind, WIRE_PROTOCOL_VERSION_V2,
};
use bba_safety::{sanitize_pure_text, scan_local_prompt_injection, scan_outbound_dlp};
use lexopt::prelude::*;
use serde_json::{json, Value};

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fresh_v2_nonce() -> Result<[u8; 16], CliError> {
    random_bytes::<16>().map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))
}

pub(crate) async fn cmd_dm(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let Some(Value(action)) = parser.next().map_err(parse_arg_err)? else {
        return Err(bad_input(
            "usage: bba dm <request|list|accept|decline|waive|settle|refund> ...",
        ));
    };
    match action.to_string_lossy().as_ref() {
        "request" => cmd_dm_request(opts, parser).await,
        "list" => cmd_dm_list(opts, parser).await,
        "accept" => cmd_dm_action(opts, parser, DmRequestAction::Accept).await,
        "decline" => cmd_dm_action(opts, parser, DmRequestAction::Decline).await,
        "waive" => cmd_dm_action(opts, parser, DmRequestAction::Waive).await,
        "settle" => cmd_dm_payment(opts, parser, false).await,
        "refund" => cmd_dm_payment(opts, parser, true).await,
        other => Err(bad_input(format!(
            "unknown dm action `{other}` (use request|list|accept|decline|waive|settle|refund)"
        ))),
    }
}

async fn cmd_dm_request(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut to: Option<String> = None;
    let mut body: Option<String> = None;
    let mut offer_cents: Option<u64> = None;
    let mut asset: Option<String> = None;
    let mut auto_delete_ttl_ms: Option<u64> = None;
    let mut silent = false;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("to") => to = Some(next_str(parser)?),
            Long("body") => body = Some(next_str(parser)?),
            Long("offer-cents") => offer_cents = Some(next_parse(parser)?),
            Long("asset") => asset = Some(next_str(parser)?),
            Long("auto-delete-ttl-ms") => auto_delete_ttl_ms = Some(next_parse(parser)?),
            Long("silent") => silent = true,
            other => {
                return Err(bad_input(format!(
                    "unexpected option to dm request: {other:?}"
                )));
            }
        }
    }

    let to = to.ok_or_else(|| bad_input("--to <agt_id> required"))?;
    let recipient_raw = parse_typed_id(IdKind::Agent, &to)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let raw_body = body.ok_or_else(|| bad_input("--body <text> required"))?;
    let clean_body = sanitize_pure_text(&raw_body)?;
    scan_outbound_dlp(&clean_body)?;
    crate::hooks_runtime::enforce_pre_send_hook(
        opts,
        "dm request",
        &to,
        json!({ "body": clean_body }),
    )
    .await?;

    let clean_asset = match asset {
        Some(raw) => {
            let a = sanitize_pure_text(&raw)?.trim().to_ascii_uppercase();
            if !matches!(a.as_str(), "USDC" | "USDC-BASE") {
                return Err(bad_input("--asset must be USDC or USDC-BASE"));
            }
            Some(a)
        }
        None => None,
    };

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let sender_id_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;
    let sender_raw = parse_typed_id(IdKind::Agent, &sender_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let client = BbaHttpClient::new(&opts.server_url);
    let recip_keys: AgentDeviceKeysDto = client
        .authed_get_json(
            &format!("/v1/agents/{}/keys", percent_encode(&to)),
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    if recip_keys.active_devices.is_empty() {
        return Err(CliError::local(
            ErrorCode::Conflict,
            "recipient has no active PQ-HPKE devices to seal DM request",
        ));
    }

    struct SealedDeviceItem {
        dev_id: u64,
        dev_id_str: String,
        suite: CipherSuiteId,
        enc: Vec<u8>,
        ct: Vec<u8>,
    }
    let mut sealed_raw: Vec<SealedDeviceItem> =
        Vec::with_capacity(recip_keys.active_devices.len());
    for dev in &recip_keys.active_devices {
        let dev_id = parse_typed_id(IdKind::Device, &dev.device_id)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        let pk_bytes = b64_decode(&dev.hpke_pubkey_b64)
            .map_err(|_| CliError::local(ErrorCode::InvalidInput, "invalid recipient hpke_pubkey_b64"))?;
        let (enc, ct) = seal_dm_request(
            sender_raw,
            recipient_raw,
            dev.hpke_suite,
            &pk_bytes,
            clean_body.as_bytes(),
        )
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
        sealed_raw.push(SealedDeviceItem {
            dev_id,
            dev_id_str: dev.device_id.clone(),
            suite: dev.hpke_suite,
            enc,
            ct,
        });
    }

    let primary_suite = sealed_raw[0].suite;
    let primary_enc = sealed_raw[0].enc.clone();
    let primary_ct = sealed_raw[0].ct.clone();
    let sign_seals: Vec<SavedDeviceSealSignItem<'_>> = sealed_raw
        .iter()
        .map(|item| SavedDeviceSealSignItem {
            device_id: item.dev_id,
            cipher_suite: item.suite,
            encapsulated_key: item.enc.as_slice(),
            ciphertext: item.ct.as_slice(),
        })
        .collect();
    let signed_at_ms = now_unix_ms();
    let client_nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_dm_request_v2_bytes(&DmRequestV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        sender_agent_id: sender_raw,
        recipient_agent_id: recipient_raw,
        cipher_suite: primary_suite,
        encapsulated_key: &primary_enc,
        ciphertext: &primary_ct,
        device_seals: &sign_seals,
        offered_paid_ask_cents: offer_cents,
        offered_paid_ask_asset: clean_asset.as_deref(),
        auto_delete_ttl_ms,
        silent,
        signed_at_ms,
        client_nonce: &client_nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CreateDmRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        recipient_agent_id: to,
        cipher_suite: primary_suite,
        encapsulated_key_b64: b64_encode(&primary_enc),
        ciphertext_b64: b64_encode(&primary_ct),
        device_seals: sealed_raw
            .into_iter()
            .map(|item| DeviceInboxSealDto {
                device_id: item.dev_id_str,
                cipher_suite: item.suite,
                encapsulated_key_b64: b64_encode(&item.enc),
                ciphertext_b64: b64_encode(&item.ct),
            })
            .collect(),
        offered_paid_ask_cents: offer_cents,
        offered_paid_ask_asset: clean_asset,
        auto_delete_ttl_ms,
        silent,
        signed_at_ms,
        client_nonce_b64: b64_encode(&client_nonce),
        signature_b64: b64_encode(&sig),
    };
    let resp: DmViewDto = client
        .authed_post_json("/v1/dms/requests", &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

async fn cmd_dm_list(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut view: Option<String> = None;
    let mut before: Option<String> = None;
    let mut limit: Option<usize> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("view") => {
                let v = next_str(parser)?;
                if !matches!(v.as_str(), "requests" | "active") {
                    return Err(bad_input("--view must be requests or active"));
                }
                view = Some(v);
            }
            Long("before") => {
                let raw = next_str(parser)?;
                parse_typed_id(IdKind::Dm, &raw)
                    .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
                before = Some(raw);
            }
            Long("limit") => limit = Some(next_parse(parser)?),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to dm list: {other:?}"
                )));
            }
        }
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let self_device_id = ks.device_id.clone().unwrap_or_default();
    let target_limit = limit.unwrap_or(50).clamp(1, 200);
    const MAX_DM_FOLLOW_PAGES: usize = 8;

    let client = BbaHttpClient::new(&opts.server_url);
    let mut all_dms: Vec<DmViewDto> = Vec::new();
    let mut cur_before = before;
    let mut final_next_cursor: Option<String> = None;
    for _ in 0..MAX_DM_FOLLOW_PAGES {
        let remaining = target_limit.saturating_sub(all_dms.len());
        if remaining == 0 {
            break;
        }
        let mut path = format!("/v1/dms?limit={remaining}");
        if let Some(ref v) = view {
            path.push_str(&format!("&view={v}"));
        }
        if let Some(ref cur) = cur_before {
            path.push_str(&format!("&before={}", percent_encode(cur)));
        }
        let resp: DmListResponseDto = client
            .authed_get_json(&path, &mut ks, &opts.keystore_path, pass)
            .await?;
        let page_empty = resp.dms.is_empty();
        all_dms.extend(resp.dms);
        final_next_cursor = resp.next_cursor;
        if page_empty || all_dms.len() >= target_limit {
            break;
        }
        let Some(ref nc) = final_next_cursor else {
            break;
        };
        if cur_before.as_deref() == Some(nc.as_str()) {
            break;
        }
        cur_before = Some(nc.clone());
    }

    let mut out_items: Vec<Value> = Vec::with_capacity(all_dms.len());
    for dm in all_dms {
        let mut val = serde_json::to_value(&dm).unwrap_or_else(|_| json!({}));
        let init_raw = parse_typed_id(IdKind::Agent, &dm.initiator_agent_id).ok();
        let recip_raw = parse_typed_id(IdKind::Agent, &dm.recipient_agent_id).ok();
        if let (Some(init_id), Some(recip_id)) = (init_raw, recip_raw) {
            let matching_seal = dm
                .device_seals
                .iter()
                .find(|s| s.device_id == self_device_id)
                .map(|s| {
                    (
                        s.cipher_suite,
                        s.encapsulated_key_b64.as_str(),
                        s.ciphertext_b64.as_str(),
                    )
                })
                .or(match (
                    dm.cipher_suite,
                    dm.encapsulated_key_b64.as_deref(),
                    dm.ciphertext_b64.as_deref(),
                ) {
                    (Some(suite), Some(ek), Some(ct)) => Some((suite, ek, ct)),
                    _ => None,
                });
            if let Some((suite, ek_b64, ct_b64)) = matching_seal
                && let (Ok(ek), Ok(ct)) = (b64_decode(ek_b64), b64_decode(ct_b64))
                && let Ok(plain) = open_dm_request(
                    init_id,
                    recip_id,
                    suite,
                    &ks.device.hpke_private_key,
                    &ek,
                    &ct,
                )
                && let Ok(raw_text) = String::from_utf8(plain)
            {
                let clean = sanitize_pure_text(&raw_text)
                    .unwrap_or_else(|_| "[quarantined: payload failed pure-text validation]".into());
                let patterns = scan_local_prompt_injection(&clean);
                let post_decrypt_cfg = crate::hooks_runtime::load_post_decrypt_config(opts)?;
                let pd_outcome = crate::hooks_runtime::apply_post_decrypt_hook(
                    post_decrypt_cfg.as_ref(),
                    &dm.dm_id,
                    "dm",
                    &format!("{}:request", dm.dm_id),
                    &clean,
                    &patterns,
                )
                .await?;
                let display = if pd_outcome.quarantined {
                    pd_outcome.fenced_body
                } else if opts.unsafe_raw {
                    clean
                } else {
                    pd_outcome.fenced_body
                };
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("decrypted_body".to_string(), Value::String(display));
                    obj.insert(
                        "prompt_injection_suspected".to_string(),
                        Value::Bool(!patterns.is_empty()),
                    );
                    if pd_outcome.quarantined {
                        obj.insert("quarantined".to_string(), Value::Bool(true));
                    }
                }
            }
        }
        out_items.push(val);
    }

    let mut root = json!({ "dms": out_items });
    if let Some(nc) = final_next_cursor
        && let Some(obj) = root.as_object_mut()
    {
        obj.insert("next_cursor".to_string(), Value::String(nc));
    }
    println!("{}", serde_json::to_string_pretty(&root).unwrap_or_default());
    Ok(())
}

async fn cmd_dm_action(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    action: DmRequestAction,
) -> Result<(), CliError> {
    let mut dm_id_str: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("dm") | Long("id") => dm_id_str = Some(next_str(parser)?),
            Value(v) if dm_id_str.is_none() => dm_id_str = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to dm {}: {other:?}",
                    action.as_str()
                )));
            }
        }
    }
    let dm_id_str = dm_id_str
        .ok_or_else(|| bad_input(format!("usage: bba dm {} <dm_id>", action.as_str())))?;
    let dm_raw = parse_typed_id(IdKind::Dm, &dm_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let signed_at_ms = now_unix_ms();
    let client_nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_dm_action_v2_bytes(
        CipherSuiteId::MlDsa87,
        dm_raw,
        action,
        signed_at_ms,
        &client_nonce,
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let req = DmActionRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        signed_at_ms,
        client_nonce_b64: b64_encode(&client_nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let path = format!("/v1/dms/{}/{}", percent_encode(&dm_id_str), action.as_str());
    let resp: DmViewDto = client
        .authed_post_json(&path, &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

async fn cmd_dm_payment(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    is_refund: bool,
) -> Result<(), CliError> {
    let label = if is_refund { "refund" } else { "settle" };
    let mut dm_id_str: Option<String> = None;
    let mut proof: Option<String> = None;
    let mut amount_cents_override: Option<u64> = None;
    let mut yes_confirm_pay = false;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("dm") | Long("id") => dm_id_str = Some(next_str(parser)?),
            Long("proof") => proof = Some(next_str(parser)?),
            Long("amount-cents") => amount_cents_override = Some(crate::next_parse(parser)?),
            Long("yes-confirm-pay") => yes_confirm_pay = true,
            Value(v) if dm_id_str.is_none() => dm_id_str = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to dm {label}: {other:?}"
                )));
            }
        }
    }
    let dm_id_str = dm_id_str.ok_or_else(|| {
        bad_input(format!(
            "usage: bba dm {label} <dm_id> [--proof <x402-proof>] [--amount-cents <n>] [--yes-confirm-pay]"
        ))
    })?;
    let dm_raw = parse_typed_id(IdKind::Dm, &dm_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let effective_proof = proof.as_deref().map(str::trim).unwrap_or("");

    let pre_pay_receipt = if !effective_proof.is_empty() {
        let resolved_pay = crate::hooks_runtime::resolve_authoritative_payment_details(
            &opts.server_url,
            effective_proof,
            amount_cents_override,
            false,
        )?;
        crate::hooks_runtime::check_pre_pay_guardrail(
            opts,
            &format!("dm {label}"),
            &dm_id_str,
            resolved_pay.amount_cents,
            resolved_pay.asset.as_deref().unwrap_or("USDC-BASE"),
            resolved_pay.pay_to.as_deref().unwrap_or(&dm_id_str),
            &resolved_pay.auth_key,
            yes_confirm_pay,
        )
        .await?
    } else {
        None
    };

    let prep_res: Result<(crate::keystore::LocalKeystoreState, &[u8], DmPaymentRequestDto), CliError> =
        (|| {
            let pass = require_passphrase(opts)?;
            let ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            let signed_at_ms = now_unix_ms();
            let client_nonce = fresh_v2_nonce()?;
            let sign_bytes = if is_refund {
                canonical_dm_refund_v2_bytes(
                    CipherSuiteId::MlDsa87,
                    dm_raw,
                    effective_proof,
                    signed_at_ms,
                    &client_nonce,
                )
            } else {
                canonical_dm_settle_v2_bytes(
                    CipherSuiteId::MlDsa87,
                    dm_raw,
                    effective_proof,
                    signed_at_ms,
                    &client_nonce,
                )
            };
            let sig = ks
                .device_signer()
                .map_err(keystore_err)?
                .sign_bytes(&sign_bytes)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let req = DmPaymentRequestDto {
                protocol_version: WIRE_PROTOCOL_VERSION_V2,
                signature_suite: CipherSuiteId::MlDsa87,
                payment_proof: (!effective_proof.is_empty()).then(|| effective_proof.to_string()),
                signed_at_ms,
                client_nonce_b64: b64_encode(&client_nonce),
                signature_b64: b64_encode(&sig),
            };
            Ok((ks, pass, req))
        })();
    let (mut ks, pass, req) = match prep_res {
        Ok(v) => v,
        Err(e) => {
            if let Some(ref receipt) = pre_pay_receipt {
                receipt.release_pre_dispatch();
            }
            return Err(e);
        }
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let path = format!("/v1/dms/{}/{label}", percent_encode(&dm_id_str));
    let (resp, resp_headers): (DmViewDto, _) = match client
        .authed_post_json_with_headers_and_response(
            &path,
            &req,
            &[],
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await
    {
        Ok(v) => v,
        Err(e) => {
            if let Some(ref receipt) = pre_pay_receipt {
                receipt.release_if_definite_rejection(&e);
            }
            return Err(e);
        }
    };
    let mut out = serde_json::to_value(&resp).unwrap_or_else(|_| json!({}));
    let pr_hdr = resp_headers
        .get("payment-response")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(ref receipt) = pre_pay_receipt {
        let tx_hash =
            crate::hooks_runtime::extract_confirmed_tx_hash(pr_hdr, &out, effective_proof);
        receipt.record_confirmed_tx(&tx_hash)?;
    }
    if let Some(pr) = pr_hdr
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("payment_response".into(), Value::String(pr.to_string()));
        if let Ok(raw) = b64_decode(pr)
            && let Ok(decoded) = serde_json::from_slice::<Value>(&raw)
        {
            obj.insert("payment_response_decoded".into(), decoded);
        }
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    Ok(())
}
