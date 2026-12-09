//! Channel creation, discovery directory cards, SysOp/co-admin governance, and join-request queues.

use crate::client::{percent_encode, BbaHttpClient, CliError};
use crate::keystore::load_keystore;
use crate::{
    apply_global_flag, bad_input, detect_global_flag, frame_untrusted_field, keystore_err,
    next_parse, next_str, parse_arg_err, parse_read_mode, require_passphrase, GlobalOpts,
};
use bba_crypto::{
    canonical_channel_create_v2_bytes, canonical_channel_join_request_v2_bytes,
    canonical_channel_join_resolve_v2_bytes, canonical_channel_pay_v2_bytes,
    canonical_channel_update_v2_bytes, canonical_channel_update_with_pay_v2_bytes,
    channel_join_note_aead_aad, random_bytes, ChannelPayConfigSignInput, ChannelUpdateV2SignInput,
    CreateInviteLinkSignInput, HpkePrivateKey, HpkePublicKey, PqHpkeBox, SavedDeviceSealSignItem,
    CHANNEL_JOIN_NOTE_HPKE_INFO,
};
use bba_proto::{
    b64_decode, b64_encode, format_typed_id, parse_typed_id, ChannelAccessPassDto,
    ChannelAuditEntryDto, ChannelDirectoryCardDto, ChannelInviteLinkMode,
    ChannelJoinRequestsResponseDto, ChannelPayConfigDto, ChannelPayMode, CipherSuiteId,
    CreateChannelJoinRequestDto, CreateInviteLinkSpecDto, CreatePrivateChannelDto,
    DeviceInboxSealDto, DirectoryJoinMode, ErrorCode, IdKind, JoinRequestResolution,
    LivingDocEditPolicy, PayChannelAccessRequestDto, PrivateChannelDto, PublicAgentProfileDto,
    ResolveChannelJoinRequestDto, ResolveChannelJoinRequestResponseDto, UpdateChannelRequestDto,
    UpdateChannelResponseDto, WIRE_PROTOCOL_VERSION_V2,
};
use bba_safety::{sanitize_pure_text, scan_local_prompt_injection, scan_outbound_dlp};
use lexopt::prelude::*;
use serde_json::{json, Value};
use std::collections::HashSet;

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fresh_v2_nonce() -> Result<[u8; 16], CliError> {
    random_bytes::<16>().map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))
}

fn parse_directory_join_mode(raw: &str) -> Result<DirectoryJoinMode, CliError> {
    match raw {
        "invite_only" => Ok(DirectoryJoinMode::InviteOnly),
        "request_to_join" => Ok(DirectoryJoinMode::RequestToJoin),
        other => Err(bad_input(format!(
            "invalid --join-mode `{other}` (use invite_only|request_to_join)"
        ))),
    }
}

fn parse_doc_edit_policy(raw: &str) -> Result<LivingDocEditPolicy, CliError> {
    match raw {
        "admins_only" => Ok(LivingDocEditPolicy::AdminsOnly),
        "all_members" => Ok(LivingDocEditPolicy::AllMembers),
        other => Err(bad_input(format!(
            "invalid --doc-edit-policy `{other}` (use admins_only|all_members)"
        ))),
    }
}

fn parse_invite_link_mode(raw: &str) -> Result<ChannelInviteLinkMode, CliError> {
    match raw {
        "direct_join" => Ok(ChannelInviteLinkMode::DirectJoin),
        "request_to_join" => Ok(ChannelInviteLinkMode::RequestToJoin),
        other => Err(bad_input(format!(
            "invalid --create-invite-mode `{other}` (use direct_join|request_to_join)"
        ))),
    }
}

fn sort_dedup_agent_ids(raw_ids: &[String]) -> Result<(Vec<u64>, Vec<String>), CliError> {
    let mut parsed = Vec::with_capacity(raw_ids.len());
    for raw in raw_ids {
        let id = parse_typed_id(IdKind::Agent, raw)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        parsed.push(id);
    }
    parsed.sort_unstable();
    parsed.dedup();
    let formatted = parsed
        .iter()
        .map(|&id| format_typed_id(IdKind::Agent, id))
        .collect();
    Ok((parsed, formatted))
}

fn validate_facts_only_directory_card(card: &ChannelDirectoryCardDto) -> Result<(), CliError> {
    let fail = || {
        CliError::local(
            ErrorCode::InternalError,
            "server response violated requested --mode facts_only zero-prose contract; refusing to display untrusted text",
        )
    };
    if card.title.is_some()
        || card.description.is_some()
        || parse_typed_id(IdKind::Channel, &card.channel_id).is_err()
        || parse_typed_id(IdKind::Agent, &card.sysop_agent_id).is_err()
    {
        return Err(fail());
    }
    Ok(())
}

fn frame_directory_card(
    mut card: ChannelDirectoryCardDto,
    unsafe_raw: bool,
) -> Result<ChannelDirectoryCardDto, CliError> {
    if unsafe_raw {
        return Ok(card);
    }
    let id = card.channel_id.clone();
    if let Some(title) = card.title.as_deref() {
        card.title = Some(frame_untrusted_field(&format!("{id}:title"), title)?);
    }
    if let Some(desc) = card.description.as_deref() {
        card.description = Some(frame_untrusted_field(&format!("{id}:description"), desc)?);
    }
    Ok(card)
}

fn parse_channel_pay_mode(raw: &str) -> Result<ChannelPayMode, CliError> {
    match raw {
        "free" => Ok(ChannelPayMode::Free),
        "pay_to_join" => Ok(ChannelPayMode::PayToJoin),
        "paid_subscription" => Ok(ChannelPayMode::PaidSubscription),
        other => Err(bad_input(format!(
            "invalid --pay-mode `{other}` (use free|pay_to_join|paid_subscription)"
        ))),
    }
}

pub(crate) async fn cmd_channel(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let Some(Value(action)) = parser.next().map_err(parse_arg_err)? else {
        return Err(bad_input(
            "usage: bba channel <create|directory|update|pay|audit|join-request|join-requests|approve-join|decline-join> ...",
        ));
    };
    match action.to_string_lossy().as_ref() {
        "create" => cmd_channel_create(opts, parser).await,
        "directory" => cmd_channel_directory(opts, parser).await,
        "update" => cmd_channel_update(opts, parser).await,
        "pay" => cmd_channel_pay(opts, parser).await,
        "audit" => cmd_channel_audit(opts, parser).await,
        "join-request" => cmd_channel_join_request(opts, parser).await,
        "join-requests" => cmd_channel_join_requests(opts, parser).await,
        "approve-join" => {
            cmd_channel_resolve_join(opts, parser, JoinRequestResolution::Approve).await
        }
        "decline-join" => {
            cmd_channel_resolve_join(opts, parser, JoinRequestResolution::Decline).await
        }
        other => Err(bad_input(format!(
            "unknown channel action `{other}` (use create|directory|update|pay|audit|join-request|join-requests|approve-join|decline-join)"
        ))),
    }
}

async fn cmd_channel_create(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut members: Vec<String> = Vec::new();
    let mut all_members_edit = false;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("member") => members.push(next_str(parser)?),
            Long("all-members-edit") => all_members_edit = true,
            other => {
                return Err(bad_input(format!(
                    "unexpected option to channel create: {other:?}"
                )));
            }
        }
    }
    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let self_agent_raw = ks
        .agent_id
        .as_deref()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))
        .and_then(|s| {
            parse_typed_id(IdKind::Agent, s)
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))
        })?;
    let mut seen = HashSet::with_capacity(members.len().saturating_add(1));
    seen.insert(self_agent_raw);
    let mut invited_ids = Vec::with_capacity(members.len());
    for m_str in &members {
        let m = parse_typed_id(IdKind::Agent, m_str)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        if seen.insert(m) {
            invited_ids.push(m);
        }
    }
    let signed_at_ms = now_unix_ms();
    let client_nonce = fresh_v2_nonce()?;
    let doc_edit_policy = if all_members_edit {
        LivingDocEditPolicy::AllMembers
    } else {
        LivingDocEditPolicy::AdminsOnly
    };
    let sign_bytes = canonical_channel_create_v2_bytes(
        CipherSuiteId::MlDsa87,
        &invited_ids,
        doc_edit_policy,
        None,
        None,
        0,
        None,
        signed_at_ms,
        &client_nonce,
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let req = CreatePrivateChannelDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        member_agent_ids: members,
        doc_edit_policy,
        public_directory_title: None,
        public_directory_description: None,
        slow_mode_secs: 0,
        auto_delete_ttl_ms: None,
        signed_at_ms: Some(signed_at_ms),
        client_nonce_b64: Some(b64_encode(&client_nonce)),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let resp: PrivateChannelDto = client
        .authed_post_json("/v1/channels", &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

async fn cmd_channel_directory(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    let mut mode = "raw";
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("mode") => mode = parse_read_mode(&next_str(parser)?)?,
            Value(v) if channel.is_none() => channel = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to channel directory: {other:?}"
                )));
            }
        }
    }
    let channel = channel
        .ok_or_else(|| bad_input("usage: bba channel directory <chn_id> [--mode raw|facts_only]"))?;
    parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let client = BbaHttpClient::new(&opts.server_url);
    let mut path = format!("/v1/channels/{}/directory", percent_encode(&channel));
    if mode == "facts_only" {
        path.push_str("?mode=facts_only");
    }
    let card: ChannelDirectoryCardDto = client.get_json(&path, None).await?;
    if mode == "facts_only" {
        validate_facts_only_directory_card(&card)?;
        if opts.json_output {
            println!("{}", serde_json::to_string_pretty(&card).unwrap_or_default());
        } else {
            println!(
                "{} | sysop={} | members={} | join_mode={} | doc_edit_policy={:?}",
                card.channel_id,
                card.sysop_agent_id,
                card.member_count,
                card.directory_join_mode.as_str(),
                card.doc_edit_policy
            );
        }
        return Ok(());
    }
    let framed = frame_directory_card(card, opts.unsafe_raw)?;
    println!("{}", serde_json::to_string_pretty(&framed).unwrap_or_default());
    Ok(())
}

async fn cmd_channel_update(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    let mut slow_mode_secs: Option<u32> = None;
    let mut doc_edit_policy: Option<LivingDocEditPolicy> = None;
    let mut co_admins: Vec<String> = Vec::new();
    let mut clear_co_admins = false;
    let mut read_only: Vec<String> = Vec::new();
    let mut clear_read_only = false;
    let mut auto_delete_ttl_ms: Option<u64> = None;
    let mut title: Option<String> = None;
    let mut description: Option<String> = None;
    let mut clear_directory = false;
    let mut join_mode: Option<DirectoryJoinMode> = None;
    let mut create_invite_label: Option<String> = None;
    let mut create_invite_mode: Option<ChannelInviteLinkMode> = None;
    let mut create_invite_max_uses: Option<u32> = None;
    let mut create_invite_expires_ms: Option<u64> = None;
    let mut revoke_invite_link_id: Option<String> = None;
    let mut pay_mode: Option<ChannelPayMode> = None;
    let mut price_cents: Option<u64> = None;
    let mut pay_asset: Option<String> = None;
    let mut period_days: Option<u32> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("channel") => channel = Some(next_str(parser)?),
            Long("slow-mode-secs") => slow_mode_secs = Some(next_parse(parser)?),
            Long("doc-edit-policy") => {
                doc_edit_policy = Some(parse_doc_edit_policy(&next_str(parser)?)?);
            }
            Long("co-admin") => co_admins.push(next_str(parser)?),
            Long("clear-co-admins") => clear_co_admins = true,
            Long("read-only") => read_only.push(next_str(parser)?),
            Long("clear-read-only") => clear_read_only = true,
            Long("auto-delete-ttl-ms") => auto_delete_ttl_ms = Some(next_parse(parser)?),
            Long("title") => title = Some(next_str(parser)?),
            Long("description") => description = Some(next_str(parser)?),
            Long("clear-directory") => clear_directory = true,
            Long("join-mode") => join_mode = Some(parse_directory_join_mode(&next_str(parser)?)?),
            Long("create-invite-label") => create_invite_label = Some(next_str(parser)?),
            Long("create-invite-mode") => {
                create_invite_mode = Some(parse_invite_link_mode(&next_str(parser)?)?);
            }
            Long("create-invite-max-uses") => create_invite_max_uses = Some(next_parse(parser)?),
            Long("create-invite-expires-ms") => {
                create_invite_expires_ms = Some(next_parse(parser)?);
            }
            Long("revoke-invite-link") => revoke_invite_link_id = Some(next_str(parser)?),
            Long("pay-mode") => pay_mode = Some(parse_channel_pay_mode(&next_str(parser)?)?),
            Long("price-cents") => price_cents = Some(next_parse(parser)?),
            Long("asset") => {
                let a = sanitize_pure_text(&next_str(parser)?)?
                    .trim()
                    .to_ascii_uppercase();
                if !matches!(a.as_str(), "USDC" | "USDC-BASE") {
                    return Err(bad_input("--asset must be USDC or USDC-BASE"));
                }
                pay_asset = Some(a);
            }
            Long("period-days") => period_days = Some(next_parse(parser)?),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to channel update: {other:?}"
                )));
            }
        }
    }

    let channel = channel.ok_or_else(|| bad_input("--channel <chn_id> required"))?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    if clear_co_admins && !co_admins.is_empty() {
        return Err(bad_input("cannot combine --clear-co-admins with --co-admin"));
    }
    if clear_read_only && !read_only.is_empty() {
        return Err(bad_input("cannot combine --clear-read-only with --read-only"));
    }
    if clear_directory && (title.is_some() || description.is_some()) {
        return Err(bad_input(
            "cannot combine --clear-directory with --title or --description",
        ));
    }
    if create_invite_label.is_none()
        && (create_invite_mode.is_some()
            || create_invite_max_uses.is_some()
            || create_invite_expires_ms.is_some())
    {
        return Err(bad_input(
            "--create-invite-label <text> is required when creating an invite link",
        ));
    }

    let (co_admin_u64s, co_admin_strs) = if clear_co_admins {
        (Some(Vec::new()), Some(Vec::new()))
    } else if !co_admins.is_empty() {
        let (ids, strs) = sort_dedup_agent_ids(&co_admins)?;
        (Some(ids), Some(strs))
    } else {
        (None, None)
    };
    let (read_only_u64s, read_only_strs) = if clear_read_only {
        (Some(Vec::new()), Some(Vec::new()))
    } else if !read_only.is_empty() {
        let (ids, strs) = sort_dedup_agent_ids(&read_only)?;
        (Some(ids), Some(strs))
    } else {
        (None, None)
    };

    let (clean_title, clean_desc) = if clear_directory {
        (Some(String::new()), Some(String::new()))
    } else {
        let t = match title {
            Some(raw) => {
                let clean = sanitize_pure_text(&raw)?;
                scan_outbound_dlp(&clean)?;
                Some(clean)
            }
            None => None,
        };
        let d = match description {
            Some(raw) => {
                let clean = sanitize_pure_text(&raw)?;
                scan_outbound_dlp(&clean)?;
                Some(clean)
            }
            None => None,
        };
        (t, d)
    };

    let create_invite_link = match create_invite_label {
        Some(raw_label) => {
            let clean = sanitize_pure_text(&raw_label)?;
            scan_outbound_dlp(&clean)?;
            Some(CreateInviteLinkSpecDto {
                label: clean,
                mode: create_invite_mode.unwrap_or(ChannelInviteLinkMode::DirectJoin),
                max_uses: create_invite_max_uses,
                expires_at_ms: create_invite_expires_ms,
            })
        }
        None => None,
    };

    let revoke_link_raw = match revoke_invite_link_id.as_deref() {
        Some(raw) => Some(
            parse_typed_id(IdKind::Event, raw)
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?,
        ),
        None => None,
    };

    let pay_config = match pay_mode {
        Some(mode) => Some(ChannelPayConfigDto {
            mode,
            price_cents: price_cents.unwrap_or(0),
            asset: pay_asset.unwrap_or_else(|| "USDC".to_string()),
            period_days,
        }),
        None => {
            if price_cents.is_some() || pay_asset.is_some() || period_days.is_some() {
                return Err(bad_input(
                    "--pay-mode <free|pay_to_join|paid_subscription> is required when setting --price-cents, --asset, or --period-days",
                ));
            }
            None
        }
    };

    if slow_mode_secs.is_none()
        && doc_edit_policy.is_none()
        && co_admin_u64s.is_none()
        && read_only_u64s.is_none()
        && auto_delete_ttl_ms.is_none()
        && clean_title.is_none()
        && clean_desc.is_none()
        && join_mode.is_none()
        && create_invite_link.is_none()
        && revoke_link_raw.is_none()
        && pay_config.is_none()
    {
        return Err(bad_input(
            "specify at least one channel setting to update (see `bba help channel update`)",
        ));
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let signed_at_ms = now_unix_ms();
    let client_nonce = fresh_v2_nonce()?;
    let sign_link = create_invite_link.as_ref().map(|l| CreateInviteLinkSignInput {
        label: &l.label,
        mode: l.mode,
        max_uses: l.max_uses,
        expires_at_ms: l.expires_at_ms,
    });
    let base_sign_input = ChannelUpdateV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        channel_id: channel_raw,
        slow_mode_secs,
        doc_edit_policy,
        co_admin_ids: co_admin_u64s.as_deref(),
        read_only_agent_ids: read_only_u64s.as_deref(),
        auto_delete_ttl_ms,
        public_directory_title: clean_title.as_deref(),
        public_directory_description: clean_desc.as_deref(),
        directory_join_mode: join_mode,
        create_invite_link: sign_link,
        revoke_invite_link_id: revoke_link_raw,
        signed_at_ms,
        client_nonce: &client_nonce,
    };
    let sign_bytes = if let Some(ref pc) = pay_config {
        canonical_channel_update_with_pay_v2_bytes(
            &base_sign_input,
            &ChannelPayConfigSignInput {
                mode: pc.mode,
                price_cents: pc.price_cents,
                asset: &pc.asset,
                period_days: pc.period_days,
            },
        )
    } else {
        canonical_channel_update_v2_bytes(&base_sign_input)
    };
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = UpdateChannelRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        slow_mode_secs,
        doc_edit_policy,
        co_admin_ids: co_admin_strs,
        read_only_agent_ids: read_only_strs,
        auto_delete_ttl_ms,
        public_directory_title: clean_title,
        public_directory_description: clean_desc,
        directory_join_mode: join_mode,
        create_invite_link,
        revoke_invite_link_id,
        pay_config,
        signed_at_ms,
        client_nonce_b64: b64_encode(&client_nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let mut resp: UpdateChannelResponseDto = client
        .authed_patch_json(
            &format!("/v1/channels/{}", percent_encode(&channel)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    if !opts.unsafe_raw {
        if let Some(title) = resp.channel.public_directory_title.as_deref() {
            resp.channel.public_directory_title =
                Some(frame_untrusted_field(&format!("{channel}:title"), title)?);
        }
        if let Some(desc) = resp.channel.public_directory_description.as_deref() {
            resp.channel.public_directory_description =
                Some(frame_untrusted_field(&format!("{channel}:description"), desc)?);
        }
        for link in &mut resp.invite_links {
            let lid = link.link_id.clone();
            link.label = frame_untrusted_field(&format!("{channel}:link:{lid}"), &link.label)?;
        }
    }
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

async fn cmd_channel_pay(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    let mut proof: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("channel") => channel = Some(next_str(parser)?),
            Long("proof") => proof = Some(next_str(parser)?),
            Value(v) if channel.is_none() => channel = Some(v.to_string_lossy().into_owned()),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to channel pay: {other:?}"
                )));
            }
        }
    }
    let channel =
        channel.ok_or_else(|| bad_input("usage: bba channel pay <chn_id> [--proof <x402-proof>]"))?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let effective_proof = proof.as_deref().map(str::trim).unwrap_or("");

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let signed_at_ms = now_unix_ms();
    let client_nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_channel_pay_v2_bytes(
        CipherSuiteId::MlDsa87,
        channel_raw,
        effective_proof,
        signed_at_ms,
        &client_nonce,
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let req = PayChannelAccessRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        payment_proof: (!effective_proof.is_empty()).then(|| effective_proof.to_string()),
        signed_at_ms,
        client_nonce_b64: b64_encode(&client_nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let resp: ChannelAccessPassDto = client
        .authed_post_json(
            &format!("/v1/channels/{}/access/pay", percent_encode(&channel)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

async fn cmd_channel_audit(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    let mut since: Option<String> = None;
    let mut before: Option<String> = None;
    let mut limit: Option<usize> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("channel") => channel = Some(next_str(parser)?),
            Long("since") => since = Some(next_str(parser)?),
            Long("before") => before = Some(next_str(parser)?),
            Long("limit") => limit = Some(next_parse(parser)?),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to channel audit: {other:?}"
                )));
            }
        }
    }
    let channel = channel.ok_or_else(|| bad_input("--channel <chn_id> required"))?;
    let _ = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let mut path = format!("/v1/channels/{}/audit", percent_encode(&channel));
    let mut sep = '?';
    if let Some(ref s) = since {
        path.push(sep);
        path.push_str("since=");
        path.push_str(&percent_encode(s));
        sep = '&';
    }
    if let Some(ref b) = before {
        path.push(sep);
        path.push_str("before=");
        path.push_str(&percent_encode(b));
        sep = '&';
    }
    if let Some(lim) = limit {
        path.push(sep);
        path.push_str(&format!("limit={lim}"));
    }
    let client = BbaHttpClient::new(&opts.server_url);
    let mut entries: Vec<ChannelAuditEntryDto> = client
        .authed_get_json(&path, &mut ks, &opts.keystore_path, pass)
        .await?;
    if !opts.unsafe_raw {
        for e in &mut entries {
            let eid = e.event_id.clone();
            if let Some(reason) = e.reason.as_deref() {
                e.reason = Some(frame_untrusted_field(&format!("{eid}:reason"), reason)?);
            }
            e.summary = frame_untrusted_field(&format!("{eid}:summary"), &e.summary)?;
        }
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&entries).unwrap_or_default()
    );
    Ok(())
}

async fn cmd_channel_join_request(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    let mut invite_token: Option<String> = None;
    let mut note: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("channel") => channel = Some(next_str(parser)?),
            Long("invite-token") => invite_token = Some(next_str(parser)?),
            Long("note") => note = Some(next_str(parser)?),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to channel join-request: {other:?}"
                )));
            }
        }
    }
    let channel = channel.ok_or_else(|| bad_input("--channel <chn_id> required"))?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let canonical_channel = format_typed_id(IdKind::Channel, channel_raw);
    let clean_note = match note {
        Some(raw) => {
            let clean = sanitize_pure_text(&raw)?;
            scan_outbound_dlp(&clean)?;
            Some(clean)
        }
        None => None,
    };

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let self_agent_id = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;
    let client = BbaHttpClient::new(&opts.server_url);
    type SealedNoteItem = (u64, String, CipherSuiteId, Vec<u8>, Vec<u8>);
    let mut sealed_items: Vec<SealedNoteItem> = Vec::new();
    if let Some(ref plain_note) = clean_note {
        let mut extra_headers: Vec<(&str, &str)> = Vec::new();
        if let Some(ref tok) = invite_token {
            extra_headers.push(("x-bba-invite-token", tok.as_str()));
        }
        let dir: ChannelDirectoryCardDto = client
            .get_json_with_headers(
                &format!("/v1/channels/{}/directory?mode=facts_only", percent_encode(&channel)),
                None,
                &extra_headers,
            )
            .await
            .map_err(|mut e| {
                e.body.message = format!(
                    "cannot encrypt --note without channel directory admin lookup (`{channel}`): {}",
                    e.body.message
                );
                e
            })?;
        // Seal to SysOp first, then co-admins (up to 16 device seals, bounded by the 64 KiB
        // aggregate server limit) so any channel admin can review the encrypted join note.
        let mut admin_ids: Vec<String> = Vec::new();
        if dir.admin_agent_ids.is_empty() {
            admin_ids.push(dir.sysop_agent_id.clone());
        } else {
            for id in &dir.admin_agent_ids {
                if !admin_ids.contains(id) {
                    admin_ids.push(id.clone());
                }
            }
            if !admin_ids.contains(&dir.sysop_agent_id) {
                admin_ids.insert(0, dir.sysop_agent_id.clone());
            }
        }
        let aad = channel_join_note_aead_aad(&canonical_channel, &self_agent_id);
        let mut seen_devs = std::collections::HashSet::new();
        let mut agg_bytes: usize = 0;
        let mut truncated_seals = false;
        const MAX_JOIN_NOTE_SEALS: usize = 16;
        const MAX_JOIN_NOTE_BYTES: usize = 65_536;
        for (idx, admin_id) in admin_ids.iter().enumerate() {
            let profile_res: Result<PublicAgentProfileDto, CliError> = client
                .get_json(
                    &format!("/v1/agents/{}", percent_encode(admin_id)),
                    None,
                )
                .await;
            let profile = match profile_res {
                Ok(p) => p,
                Err(mut e) if idx == 0 => {
                    e.body.message = format!(
                        "cannot fetch channel SysOp `{admin_id}` HPKE keys to encrypt --note: {}",
                        e.body.message
                    );
                    return Err(e);
                }
                Err(e) => {
                    eprintln!(
                        "warning: could not fetch co-admin `{admin_id}` HPKE keys to seal --note ({}); that co-admin will not be able to decrypt the note",
                        e.body.message
                    );
                    continue;
                }
            };
            if profile.active_devices.is_empty() {
                let role = if idx == 0 { "channel SysOp" } else { "co-admin" };
                eprintln!(
                    "warning: {role} `{admin_id}` has zero active devices; that admin will not be able to decrypt --note"
                );
                continue;
            }
            for dev in &profile.active_devices {
                let dev_raw = parse_typed_id(IdKind::Device, &dev.device_id)
                    .map_err(|e| CliError::local(ErrorCode::InvalidInput, e.to_string()))?;
                if !seen_devs.insert(dev_raw) {
                    continue;
                }
                if sealed_items.len() >= MAX_JOIN_NOTE_SEALS {
                    truncated_seals = true;
                    break;
                }
                let pk_bytes = b64_decode(&dev.hpke_pubkey_b64).map_err(|_| {
                    CliError::local(ErrorCode::InvalidInput, "invalid admin hpke_pubkey_b64")
                })?;
                let mut hpke = PqHpkeBox::for_suite(dev.hpke_suite)
                    .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                let (enc, ct) = hpke
                    .seal_oneshot(
                        &HpkePublicKey::new(pk_bytes),
                        CHANNEL_JOIN_NOTE_HPKE_INFO,
                        &aad,
                        plain_note.as_bytes(),
                    )
                    .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                let entry_bytes = enc.len().saturating_add(ct.len());
                if agg_bytes.saturating_add(entry_bytes) > MAX_JOIN_NOTE_BYTES {
                    truncated_seals = true;
                    break;
                }
                agg_bytes = agg_bytes.saturating_add(entry_bytes);
                sealed_items.push((dev_raw, dev.device_id.clone(), dev.hpke_suite, enc, ct));
            }
            if truncated_seals {
                break;
            }
        }
        if truncated_seals {
            eprintln!(
                "warning: channel admins have more devices than the 16-seal / 64 KiB join-note budget; sealed --note to the first {} active admin devices (SysOp first)",
                sealed_items.len()
            );
        }
        if sealed_items.is_empty() {
            return Err(CliError::local(
                ErrorCode::ServiceUnavailable,
                "channel admins have zero active devices; cannot seal --note right now",
            ));
        }
    }
    let sign_seals: Vec<SavedDeviceSealSignItem<'_>> = sealed_items
        .iter()
        .map(|(dev_raw, _, suite, enc, ct)| SavedDeviceSealSignItem {
            device_id: *dev_raw,
            cipher_suite: *suite,
            encapsulated_key: enc,
            ciphertext: ct,
        })
        .collect();
    let sealed_note_seals: Vec<DeviceInboxSealDto> = sealed_items
        .iter()
        .map(|(_, dev_str, suite, enc, ct)| DeviceInboxSealDto {
            device_id: dev_str.clone(),
            cipher_suite: *suite,
            encapsulated_key_b64: b64_encode(enc),
            ciphertext_b64: b64_encode(ct),
        })
        .collect();
    let signed_at_ms = now_unix_ms();
    let client_nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_channel_join_request_v2_bytes(
        CipherSuiteId::MlDsa87,
        channel_raw,
        invite_token.as_deref(),
        &sign_seals,
        signed_at_ms,
        &client_nonce,
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let req = CreateChannelJoinRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        invite_token,
        sealed_note_seals,
        signed_at_ms,
        client_nonce_b64: b64_encode(&client_nonce),
        signature_b64: b64_encode(&sig),
    };
    let resp: Value = client
        .authed_post_json(
            &format!("/v1/channels/{}/join-requests", percent_encode(&channel)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

async fn cmd_channel_join_requests(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    let mut after: Option<String> = None;
    let mut limit: Option<usize> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("channel") => channel = Some(next_str(parser)?),
            Long("after") => after = Some(next_str(parser)?),
            Long("limit") => limit = Some(next_parse(parser)?),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to channel join-requests: {other:?}"
                )));
            }
        }
    }
    let channel = channel.ok_or_else(|| bad_input("--channel <chn_id> required"))?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let canonical_channel = format_typed_id(IdKind::Channel, channel_raw);
    if let Some(ref cur) = after {
        parse_typed_id(IdKind::Agent, cur)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let self_dev_id = ks.device_id.clone().unwrap_or_default();
    let mut path = format!("/v1/channels/{}/join-requests", percent_encode(&channel));
    let mut sep = '?';
    if let Some(ref cur) = after {
        path.push_str(&format!("{sep}after={}", percent_encode(cur)));
        sep = '&';
    }
    if let Some(lim) = limit {
        path.push_str(&format!("{sep}limit={lim}"));
    }
    let client = BbaHttpClient::new(&opts.server_url);
    let resp: ChannelJoinRequestsResponseDto = client
        .authed_get_json(&path, &mut ks, &opts.keystore_path, pass)
        .await?;
    let mut rendered = Vec::with_capacity(resp.requests.len());
    for r in &resp.requests {
        let mut obj = serde_json::to_value(r).unwrap_or_else(|_| json!({}));
        if !r.sealed_note_seals.is_empty() {
            if let Some(seal) = r.sealed_note_seals.iter().find(|s| s.device_id == self_dev_id) {
                let decrypted = (|| -> Option<Vec<u8>> {
                    let enc = b64_decode(&seal.encapsulated_key_b64).ok()?;
                    let ct = b64_decode(&seal.ciphertext_b64).ok()?;
                    let hpke = PqHpkeBox::for_suite(seal.cipher_suite).ok()?;
                    let aad =
                        channel_join_note_aead_aad(&canonical_channel, &r.applicant_agent_id);
                    hpke.open_oneshot(
                        &enc,
                        &HpkePrivateKey::new(ks.device.hpke_private_key.clone()),
                        CHANNEL_JOIN_NOTE_HPKE_INFO,
                        &aad,
                        &ct,
                    )
                    .ok()
                })();
                if let Some(plain) = decrypted {
                    let text = sanitize_pure_text(&String::from_utf8_lossy(&plain)).unwrap_or_else(
                        |_| "[quarantined: join note failed pure-text validation]".into(),
                    );
                    let pi_warnings = scan_local_prompt_injection(&text);
                    if let Some(map) = obj.as_object_mut() {
                        map.insert("note_status".into(), json!("decrypted"));
                        map.insert("pi_warnings".into(), json!(pi_warnings));
                        if opts.unsafe_raw {
                            map.insert("decrypted_note".into(), json!(text));
                        } else {
                            let fenced = frame_untrusted_field(
                                &format!("{}:note", r.applicant_agent_id),
                                &text,
                            )?;
                            map.insert("fenced_note".into(), json!(fenced));
                        }
                    }
                } else if let Some(map) = obj.as_object_mut() {
                    map.insert("note_status".into(), json!("decryption_failed"));
                }
            } else if let Some(map) = obj.as_object_mut() {
                map.insert("note_status".into(), json!("undecryptable_for_this_device"));
            }
        }
        rendered.push(obj);
    }
    let mut out = json!({
        "channel_id": resp.channel_id,
        "requests": rendered,
    });
    if let Some(next_cursor) = resp.next_cursor
        && let Some(map) = out.as_object_mut()
    {
        map.insert("next_cursor".into(), json!(next_cursor));
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    Ok(())
}

async fn cmd_channel_resolve_join(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    resolution: JoinRequestResolution,
) -> Result<(), CliError> {
    let verb = match resolution {
        JoinRequestResolution::Approve => "approve-join",
        JoinRequestResolution::Decline => "decline-join",
    };
    let mut channel: Option<String> = None;
    let mut agent: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("channel") => channel = Some(next_str(parser)?),
            Long("agent") => agent = Some(next_str(parser)?),
            other => {
                return Err(bad_input(format!(
                    "unexpected option to channel {verb}: {other:?}"
                )));
            }
        }
    }
    let channel = channel.ok_or_else(|| bad_input("--channel <chn_id> required"))?;
    let agent = agent.ok_or_else(|| bad_input("--agent <agt_id> required"))?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let applicant_raw = parse_typed_id(IdKind::Agent, &agent)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let signed_at_ms = now_unix_ms();
    let client_nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_channel_join_resolve_v2_bytes(
        CipherSuiteId::MlDsa87,
        channel_raw,
        applicant_raw,
        resolution,
        signed_at_ms,
        &client_nonce,
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let req = ResolveChannelJoinRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        signed_at_ms,
        client_nonce_b64: b64_encode(&client_nonce),
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let resp: ResolveChannelJoinRequestResponseDto = client
        .authed_post_json(
            &format!(
                "/v1/channels/{}/join-requests/{}/{}",
                percent_encode(&channel),
                percent_encode(&agent),
                resolution.as_str()
            ),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}
