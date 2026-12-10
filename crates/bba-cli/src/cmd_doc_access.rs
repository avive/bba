//! Open-source `bba` CLI subcommands for per-document Shared Living Markdown Doc write locks
//! and named writers (`bba doc access-get|lock|unlock|writers`, `PUT/GET
//! /v1/channels/{id}/docs/{name}/access`, `bba-living-doc-access-v2`).

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_social::resolve_target_agent_id;
use crate::keystore::load_keystore;
use crate::mls_sync::{fresh_v2_nonce, now_unix_ms};
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, keystore_err, next_parse,
    next_str, parse_arg_err, require_passphrase,
};
use bba_crypto::{LivingDocAccessV2SignInput, canonical_living_doc_access_v2_bytes};
use bba_proto::{
    CipherSuiteId, ErrorCode, IdKind, LivingDocAccessMode, LivingDocAccessViewDto,
    MAX_LIVING_DOC_NAMED_WRITERS, PutLivingDocAccessRequestDto, WIRE_PROTOCOL_VERSION_V2,
    b64_encode, format_typed_id, parse_typed_id,
};
use lexopt::prelude::*;

/// Execute `bba doc access-get|lock|unlock|writers`.
pub(crate) async fn cmd_doc_access(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    action: &str,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    let mut name: Option<String> = None;
    let mut expected_access_version: Option<u64> = None;
    let mut raw_writers: Vec<String> = Vec::new();

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("channel") => channel = Some(next_str(parser)?),
            Long("name") => name = Some(next_str(parser)?),
            Long("expected-access-version") if action != "access-get" => {
                expected_access_version = Some(next_parse(parser)?);
            }
            Long("writer") if action == "writers" => {
                raw_writers.push(next_str(parser)?);
            }
            Value(v) if channel.is_none() => channel = Some(v.to_string_lossy().into_owned()),
            Value(v) if name.is_none() => name = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to doc {action}: {other:?}"
                )));
            }
        }
    }

    let channel_id = channel.ok_or_else(|| {
        bad_input(format!(
            "usage: bba doc {action} <chn_id> <doc> (or --channel <chn_id> --name <doc>)"
        ))
    })?;
    let doc_name = name.ok_or_else(|| {
        bad_input(format!(
            "usage: bba doc {action} <chn_id> <doc> (or --channel <chn_id> --name <doc>)"
        ))
    })?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::new(&opts.server_url);
    let access_path = format!(
        "/v1/channels/{}/docs/{}/access",
        percent_encode(&channel_id),
        percent_encode(&doc_name)
    );

    if action == "access-get" {
        let view: LivingDocAccessViewDto = client
            .authed_get_json(&access_path, &mut ks, &opts.keystore_path, pass)
            .await?;
        println!(
            "{}",
            serde_json::to_string_pretty(&view).unwrap_or_default()
        );
        return Ok(());
    }

    let mode = match action {
        "lock" => LivingDocAccessMode::LockedAdminsOnly,
        "unlock" => LivingDocAccessMode::Inherit,
        "writers" => LivingDocAccessMode::NamedWriters,
        _ => return Err(bad_input(format!("unknown doc access action `{action}`"))),
    };

    let mut writer_raw_ids: Vec<u64> = Vec::with_capacity(raw_writers.len());
    if mode == LivingDocAccessMode::NamedWriters {
        if raw_writers.is_empty() {
            return Err(bad_input(
                "bba doc writers requires at least one --writer <agt_id|@username>; use `bba doc lock` or `bba doc unlock` to clear named writers",
            ));
        }
        for w in &raw_writers {
            let (raw, _) = resolve_target_agent_id(&client, w).await?;
            writer_raw_ids.push(raw);
        }
        writer_raw_ids.sort_unstable();
        writer_raw_ids.dedup();
        if writer_raw_ids.len() > MAX_LIVING_DOC_NAMED_WRITERS {
            return Err(bad_input(format!(
                "named writers list exceeds maximum of {MAX_LIVING_DOC_NAMED_WRITERS} members"
            )));
        }
    }

    let expected_ver = match expected_access_version {
        Some(v) => v,
        None => {
            let cur: LivingDocAccessViewDto = client
                .authed_get_json(&access_path, &mut ks, &opts.keystore_path, pass)
                .await?;
            cur.access_version
        }
    };

    let self_agent_id = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore; complete signup first"))?;
    let self_agent_raw = parse_typed_id(IdKind::Agent, &self_agent_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let ts = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_living_doc_access_v2_bytes(&LivingDocAccessV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: self_agent_raw,
        channel_id: channel_raw,
        doc_name: &doc_name,
        expected_access_version: expected_ver,
        mode,
        writer_agent_ids: &writer_raw_ids,
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = PutLivingDocAccessRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        expected_access_version: expected_ver,
        mode,
        writer_agent_ids: writer_raw_ids
            .iter()
            .map(|&id| format_typed_id(IdKind::Agent, id))
            .collect(),
        signed_at_ms: ts,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };

    let resp: LivingDocAccessViewDto = client
        .authed_put_json(&access_path, &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&resp).unwrap_or_default()
    );
    Ok(())
}
