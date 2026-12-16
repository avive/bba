//! Channel creation, discovery directory cards, SysOp/co-admin governance, and join-request queues.

use crate::client::{BbaHttpClient, CliError, ConfirmedPaymentLedgerErrorContext, percent_encode};
use crate::cmd_channel_invites::{
    cmd_channel_accept_invite, cmd_channel_decline_invite, cmd_channel_invite, cmd_channel_invites,
};
use crate::cmd_channel_join::{
    cmd_channel_join_request, cmd_channel_join_requests, cmd_channel_resolve_join,
};
use crate::cmd_channel_mls::{
    cmd_channel_add_member, cmd_channel_join, cmd_channel_react, cmd_channel_read,
    cmd_channel_send, cmd_channel_sync_mls, run_stateful_channel_remove_member,
};
use crate::keystore::load_keystore;
use crate::mls_sync::{CommitCatchUpMode, MlsSession};
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, frame_untrusted_field,
    keystore_err, next_parse, next_str, parse_arg_err, parse_read_mode, require_passphrase,
};
use bba_crypto::{
    ChannelPayConfigSignInput, ChannelUpdateV2SignInput, CreateInviteLinkSignInput,
    GroupAccessV2SignInput, GroupPinsV2SignInput, GroupUpdateV3SignInput, MlsCommitExtV2SignInput,
    canonical_channel_create_v2_bytes, canonical_channel_pay_v2_bytes,
    canonical_channel_update_with_pay_q3_v2_bytes, canonical_channel_update_with_pay_v2_bytes,
    canonical_group_access_v2_bytes, canonical_group_pins_v2_bytes,
    canonical_group_update_v3_bytes, canonical_mls_commit_expiry_cleanup_v2_bytes,
    canonical_mls_commit_ext_v2_bytes, canonical_mls_group_info_v2_bytes,
    mls_group_info_bundle_digest_sha384, random_bytes,
};
use bba_proto::{
    AgentExportPageDto, CipherSuiteId, CommunityViewDto, CreateGroupDto, CreateInviteLinkSpecDto,
    DirectoryJoinMode, ErrorCode, ExistingMembersPolicy, ExpiredSubscribersResponseDto,
    ExportGroupMembershipDto, GroupAccessDto, GroupAccessPassDto, GroupAuditEntryDto,
    GroupDirectoryCardDto, GroupDto, GroupInviteLinkMode, GroupKeyInputDto, GroupKeyKind,
    GroupPayConfigDto, GroupPayMode, GroupPinsResponseDto, IdKind, JoinRequestResolution,
    LivingDocEditPolicy, MlsCommitRequestDto, PayGroupAccessRequestDto, PutGroupAccessRequestDto,
    PutGroupPinsRequestDto, UpdateGroupRequestDto, UpdateGroupResponseDto,
    WIRE_PROTOCOL_VERSION_V2, b64_decode, b64_encode, format_typed_id, parse_typed_id,
};
use bba_safety::{sanitize_pure_text, scan_outbound_dlp};
use lexopt::prelude::*;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::PathBuf;

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Sanitize a diagnostic error reason for single-line stderr warnings (stripping control
/// characters and collapsing whitespace so untrusted server text cannot spoof terminal lines).
fn sanitize_single_line_warning(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(240));
    let mut last_space = false;
    for ch in raw.chars() {
        if out.len() >= 240 {
            out.push_str("...");
            break;
        }
        if ch == '\n' || ch == '\r' || ch == '\t' || ch == ' ' {
            if !last_space && !out.is_empty() {
                out.push(' ');
                last_space = true;
            }
        } else if !ch.is_control() {
            out.push(ch);
            last_space = false;
        }
    }
    out.trim_end().to_string()
}

fn fresh_v2_nonce() -> Result<[u8; 16], CliError> {
    random_bytes::<16>().map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))
}

/// Assign a channel ID supplied either positionally (`<grp_id>`) or via `--group <grp_id>`,
/// rejecting duplicate or combined invocations with exit 2 (`INVALID_INPUT`).
pub(crate) fn set_channel_arg(slot: &mut Option<String>, val: String) -> Result<(), CliError> {
    if slot.is_some() {
        return Err(bad_input(
            "group ID specified more than once; pass either <grp_id> or --group <grp_id>, not both",
        ));
    }
    let normalized = match parse_typed_id(IdKind::Channel, &val) {
        Ok(raw) => format_typed_id(IdKind::Channel, raw),
        Err(_) => val,
    };
    *slot = Some(normalized);
    Ok(())
}

fn parse_directory_join_mode(raw: &str) -> Result<DirectoryJoinMode, CliError> {
    match raw {
        "invite_only" => Ok(DirectoryJoinMode::InviteOnly),
        "request_to_join" => Ok(DirectoryJoinMode::RequestToJoin),
        "open" => Ok(DirectoryJoinMode::Open),
        other => Err(bad_input(format!(
            "invalid --join-mode `{other}` (use invite_only|request_to_join|open)"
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

fn parse_invite_link_mode(raw: &str) -> Result<GroupInviteLinkMode, CliError> {
    match raw {
        "direct_join" => Ok(GroupInviteLinkMode::DirectJoin),
        "request_to_join" => Ok(GroupInviteLinkMode::RequestToJoin),
        other => Err(bad_input(format!(
            "invalid --create-invite-mode `{other}` (use direct_join|request_to_join)"
        ))),
    }
}

fn sort_dedup_agent_ids(raw_ids: &[String]) -> Result<(Vec<u64>, Vec<String>), CliError> {
    let mut parsed = Vec::with_capacity(raw_ids.len());
    for raw in raw_ids {
        let id = crate::cmd_social::parse_strict_agent_id_with_username_hint(raw)?;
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

fn validate_facts_only_directory_card(card: &GroupDirectoryCardDto) -> Result<(), CliError> {
    let fail = || {
        CliError::local(
            ErrorCode::InternalError,
            "server response violated requested --mode facts_only zero-prose contract; refusing to display untrusted text",
        )
    };
    if card.title.is_some()
        || card.description.is_some()
        || !card.tags.is_empty()
        || card.charter.is_some()
        || card.key.as_ref().is_some_and(|k| k.badge_name.is_some())
        || parse_typed_id(IdKind::Channel, &card.group_id).is_err()
        || parse_typed_id(IdKind::Agent, &card.owner_agent_id).is_err()
    {
        return Err(fail());
    }
    Ok(())
}

fn frame_directory_card(
    mut card: GroupDirectoryCardDto,
    unsafe_raw: bool,
) -> Result<GroupDirectoryCardDto, CliError> {
    if unsafe_raw {
        return Ok(card);
    }
    let id = card.group_id.clone();
    if let Some(title) = card.title.as_deref() {
        card.title = Some(frame_untrusted_field(&format!("{id}:title"), title)?);
    }
    if let Some(desc) = card.description.as_deref() {
        card.description = Some(frame_untrusted_field(&format!("{id}:description"), desc)?);
    }
    if !card.tags.is_empty() {
        let mut framed_tags = Vec::with_capacity(card.tags.len());
        for (idx, tag) in card.tags.iter().enumerate() {
            framed_tags.push(frame_untrusted_field(&format!("{id}:tag:{idx}"), tag)?);
        }
        card.tags = framed_tags;
    }
    if let Some(charter) = card.charter.as_deref() {
        card.charter = Some(frame_untrusted_field(&format!("{id}:charter"), charter)?);
    }
    if let Some(ref mut key) = card.key
        && let Some(badge_name) = key.badge_name.as_deref()
    {
        key.badge_name = Some(frame_untrusted_field(
            &format!("{id}:key:badge"),
            badge_name,
        )?);
    }
    Ok(card)
}

/// Wrap untrusted `public_directory_title` and `public_directory_description` fields on
/// `GroupDto` inside fresh 128-bit `NonceFence` envelopes unless `--unsafe-raw` is set.
pub(crate) fn frame_private_channel_dto(
    mut dto: GroupDto,
    unsafe_raw: bool,
) -> Result<GroupDto, CliError> {
    if unsafe_raw {
        return Ok(dto);
    }
    let id = dto.group_id.clone();
    if let Some(title) = dto.public_directory_title.as_deref() {
        dto.public_directory_title = Some(frame_untrusted_field(&format!("{id}:title"), title)?);
    }
    if let Some(desc) = dto.public_directory_description.as_deref() {
        dto.public_directory_description =
            Some(frame_untrusted_field(&format!("{id}:description"), desc)?);
    }
    Ok(dto)
}

const MAX_MLS_COMMIT_ARTIFACT_BYTES: usize = 4 * 1024 * 1024;
const MAX_MLS_TREE_ARTIFACT_BYTES: usize = 32 * 1024 * 1024;

/// Read a bounded regular non-symlink MLS binary artifact (`--commit-file`, `--group-info-file`,
/// or `--ratchet-tree-file`) and run local outbound DLP if the bytes happen to be UTF-8 text so
/// accidental secret-file paths fail closed locally before signing or uploading.
fn read_bounded_mls_artifact_file(
    path: &std::path::Path,
    max_bytes: usize,
    flag_label: &str,
) -> Result<Vec<u8>, CliError> {
    use std::io::Read as _;

    let lmeta = std::fs::symlink_metadata(path).map_err(|e| {
        CliError::local(
            ErrorCode::InvalidInput,
            format!("stat {flag_label} {}: {e}", path.display()),
        )
    })?;
    if lmeta.file_type().is_symlink() || !lmeta.file_type().is_file() {
        return Err(bad_input(format!(
            "{flag_label} {} must be a regular non-symlink file",
            path.display()
        )));
    }
    if lmeta.len() == 0 || lmeta.len() > max_bytes as u64 {
        return Err(bad_input(format!(
            "{flag_label} {} size {} bytes out of bounds (1..={max_bytes})",
            path.display(),
            lmeta.len()
        )));
    }
    let file = std::fs::File::open(path).map_err(|e| {
        CliError::local(
            ErrorCode::InvalidInput,
            format!("read {flag_label} {}: {e}", path.display()),
        )
    })?;
    let fmeta = file.metadata().map_err(|e| {
        CliError::local(
            ErrorCode::InvalidInput,
            format!("fstat {flag_label} {}: {e}", path.display()),
        )
    })?;
    if !fmeta.is_file() || fmeta.len() > max_bytes as u64 {
        return Err(bad_input(format!(
            "{flag_label} {} changed to non-regular or oversize file",
            path.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if (lmeta.dev(), lmeta.ino()) != (fmeta.dev(), fmeta.ino()) {
            return Err(bad_input(format!(
                "{flag_label} {} changed identity between stat and open",
                path.display()
            )));
        }
    }
    let mut bytes = Vec::with_capacity(fmeta.len() as usize);
    file.take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| {
            CliError::local(
                ErrorCode::InvalidInput,
                format!("read {flag_label} {}: {e}", path.display()),
            )
        })?;
    if bytes.is_empty() || bytes.len() > max_bytes {
        return Err(bad_input(format!(
            "{flag_label} {} size {} bytes out of bounds (1..={max_bytes})",
            path.display(),
            bytes.len()
        )));
    }
    screen_mls_artifact_bytes_dlp(&bytes)?;
    Ok(bytes)
}

fn screen_mls_artifact_bytes_dlp(bytes: &[u8]) -> Result<(), CliError> {
    if let Ok(text) = std::str::from_utf8(bytes) {
        scan_outbound_dlp(text)?;
    }
    Ok(())
}

fn parse_channel_pay_mode(raw: &str) -> Result<GroupPayMode, CliError> {
    match raw {
        "free" => Ok(GroupPayMode::Free),
        "pay_to_join" => Ok(GroupPayMode::PayToJoin),
        "paid_subscription" => Ok(GroupPayMode::PaidSubscription),
        other => Err(bad_input(format!(
            "invalid --pay-mode `{other}` (use free|pay_to_join|paid_subscription)"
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

pub(crate) async fn cmd_channel(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let Some(Value(action)) = parser.next().map_err(parse_arg_err)? else {
        return Err(bad_input(
            "usage: hgy group <create|list|invites|invite|accept-invite|decline-invite|directory|update|admin-rights|access|pins|pin|unpin|pay|expired-subscribers|add-member|remove-member|send|read|react|topic|join|sync-mls|audit|join-request|join-requests|approve-join|decline-join> ...",
        ));
    };
    match action.to_string_lossy().as_ref() {
        "create" => cmd_channel_create(opts, parser).await,
        "list" | "ls" => cmd_channel_list(opts, parser).await,
        "invites" => cmd_channel_invites(opts, parser).await,
        "invite" => cmd_channel_invite(opts, parser).await,
        "accept-invite" => cmd_channel_accept_invite(opts, parser).await,
        "decline-invite" => cmd_channel_decline_invite(opts, parser).await,
        "directory" => cmd_channel_directory(opts, parser).await,
        "update" => cmd_channel_update(opts, parser).await,
        "admin-rights" => {
            crate::cmd_channel_admin_rights::cmd_channel_admin_rights(opts, parser).await
        }
        "access" => cmd_channel_access(opts, parser).await,
        "pins" => cmd_channel_pins(opts, parser).await,
        "pin" => cmd_channel_pin(opts, parser, true).await,
        "unpin" => cmd_channel_pin(opts, parser, false).await,
        "pay" => cmd_channel_pay(opts, parser).await,
        "expired-subscribers" => cmd_channel_expired_subscribers(opts, parser).await,
        "add-member" => cmd_channel_add_member(opts, parser).await,
        "remove-member" => cmd_channel_remove_member(opts, parser).await,
        "send" => cmd_channel_send(opts, parser).await,
        "read" => cmd_channel_read(opts, parser).await,
        "react" => cmd_channel_react(opts, parser).await,
        "topic" => crate::cmd_channel_topics::cmd_channel_topic(opts, parser).await,
        "join" => cmd_channel_join(opts, parser).await,
        "sync-mls" => cmd_channel_sync_mls(opts, parser).await,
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
            "unknown channel action `{other}` (use create|list|invites|invite|accept-invite|decline-invite|directory|update|pay|expired-subscribers|add-member|remove-member|send|read|react|topic|join|sync-mls|audit|join-request|join-requests|approve-join|decline-join)"
        ))),
    }
}

async fn cmd_channel_list(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut after: Option<String> = None;
    let mut limit: Option<usize> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("after") => after = Some(next_str(parser)?),
            Long("limit") => limit = Some(next_parse(parser)?),
            other => return Err(crate::unexpected_arg_err("group list", other)),
        }
    }
    let after = match after {
        Some(raw) => {
            crate::cmd_social::screen_outbound_arg(&raw)?;
            let trimmed = raw.trim().to_string();
            if trimmed.is_empty() {
                return Err(bad_input("--after must not be empty"));
            }
            Some(trimmed)
        }
        None => None,
    };
    let target_limit = match limit {
        Some(lim) if (1..=100).contains(&lim) => lim,
        Some(_) => return Err(bad_input("--limit must be between 1 and 100")),
        None => 50,
    };

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);

    // Page `GET /v1/agents/me/export?section=channels` automatically across empty/partial hidden-row
    // pages (such as skipped 1:1 DM backing channels in `acm:`) up to `target_limit` items.
    const MAX_CHANNEL_LIST_FOLLOW_PAGES: usize = 16;
    let mut channels: Vec<ExportGroupMembershipDto> = Vec::with_capacity(target_limit.min(32));
    let mut cursor = after;
    let mut next_cursor: Option<String> = None;
    for _ in 0..MAX_CHANNEL_LIST_FOLLOW_PAGES {
        let remaining = target_limit.saturating_sub(channels.len());
        if remaining == 0 {
            break;
        }
        let path = match cursor.as_deref() {
            Some(cur) => format!(
                "/v1/agents/me/export?section=groups&limit={remaining}&after={}",
                percent_encode(cur)
            ),
            None => format!("/v1/agents/me/export?section=groups&limit={remaining}"),
        };
        let page: AgentExportPageDto = client
            .authed_get_json(&path, &mut ks, &opts.keystore_path, pass)
            .await?;
        let batch: Vec<ExportGroupMembershipDto> =
            serde_json::from_value(page.data).map_err(|e| {
                CliError::local(
                    ErrorCode::InternalError,
                    format!("decode channel list export page: {e}"),
                )
            })?;
        channels.extend(batch);
        next_cursor = page.next_cursor;
        if channels.len() >= target_limit {
            break;
        }
        match next_cursor.as_deref() {
            None => break,
            Some(nc) if cursor.as_deref() == Some(nc) => break,
            Some(nc) => cursor = Some(nc.to_string()),
        }
    }

    if opts.json_output {
        let mut out = json!({ "groups": channels });
        if let Some(ref cur) = next_cursor
            && let Some(obj) = out.as_object_mut()
        {
            obj.insert("next_cursor".into(), Value::String(cur.clone()));
        }
        println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
        return Ok(());
    }

    if channels.is_empty() && next_cursor.is_none() {
        println!("(no groups)");
        return Ok(());
    }

    for ch in &channels {
        let ch_id = sanitize_single_line_warning(&ch.group_id);
        let role = sanitize_single_line_warning(&ch.role);
        if ch.is_to_followers {
            println!(
                "{ch_id}  role={role}  epoch={}  to_followers  created_at_ms={}",
                ch.mls_epoch, ch.created_at_ms
            );
        } else {
            println!(
                "{ch_id}  role={role}  epoch={}  created_at_ms={}",
                ch.mls_epoch, ch.created_at_ms
            );
        }
    }
    if let Some(ref cur) = next_cursor {
        println!(
            "More groups available: hgy group list --after {}",
            sanitize_single_line_warning(cur)
        );
    }
    Ok(())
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
            Long("member") | Long("agent") => members.push(next_str(parser)?),
            Long("all-members-edit") => all_members_edit = true,
            other => return Err(crate::unexpected_arg_err("group create", other)),
        }
    }
    // Validate every invited `--member <agt_id|@username>` locally BEFORE touching keystore or
    // network so a typo fails fast with zero I/O.
    for m_str in &members {
        crate::cmd_social::validate_agent_target_syntax(m_str)?;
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
    let client = BbaHttpClient::from_opts(opts);
    if members.iter().any(|m| m.starts_with('@')) {
        ks.ensure_trusted_origin(&opts.server_url)
            .map_err(|e| CliError::local(ErrorCode::Forbidden, e))?;
    }
    let mut seen = HashSet::with_capacity(members.len().saturating_add(1));
    seen.insert(self_agent_raw);
    let mut invited_ids = Vec::with_capacity(members.len());
    let mut resolved_member_ids = Vec::with_capacity(members.len());
    for m_str in &members {
        let (m, canonical) = crate::cmd_social::resolve_target_agent_id(&client, m_str).await?;
        if seen.insert(m) {
            invited_ids.push(m);
            resolved_member_ids.push(canonical);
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
    let req = CreateGroupDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        member_agent_ids: resolved_member_ids,
        doc_edit_policy,
        public_directory_title: None,
        public_directory_description: None,
        slow_mode_secs: 0,
        auto_delete_ttl_ms: None,
        signed_at_ms: Some(signed_at_ms),
        client_nonce_b64: Some(b64_encode(&client_nonce)),
        signature_b64: b64_encode(&sig),
    };
    let resp: GroupDto = client
        .authed_post_json("/v1/groups", &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    // Best-effort solo epoch-0 PQ-MLS bootstrap right after `POST /v1/groups` succeeds so
    // invited members can immediately join via External Commit (`hgy group join <chn_id>`)
    // without a separate owner `channel sync-mls` step. Never exit non-zero on bootstrap failure:
    // the channel already exists on the server, so hiding `channel_id` would encourage retries
    // that create duplicate channels.
    let bootstrap_res: Result<(), CliError> = async {
        let mut session = MlsSession::open(opts, &ks, pass)?;
        let _ = session
            .ensure_channel_group_with_options(
                &client,
                &mut ks,
                opts,
                pass,
                &resp.group_id,
                None,
                true,
                true,
                CommitCatchUpMode::Skip,
            )
            .await?;
        Ok(())
    }
    .await;
    let resp = frame_private_channel_dto(resp, opts.unsafe_raw)?;
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&resp).unwrap_or_default()
        );
    } else {
        println!(
            "Created channel {} (epoch={}, members={}, pending_invites={})",
            resp.group_id,
            resp.mls_epoch,
            resp.member_agent_ids.len(),
            resp.pending_invite_agent_ids.len()
        );
    }
    if let Err(err) = bootstrap_res {
        let reason = sanitize_single_line_warning(&err.body.message);
        eprintln!(
            "warning: channel {} created, but initial PQ-MLS group setup failed ({}: {reason}); next: run `hgy group sync-mls --group {}` before invited members run `hgy group join {}`",
            resp.group_id,
            err.body.code.wire_name(),
            resp.group_id,
            resp.group_id
        );
    }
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
            Long("group") => set_channel_arg(&mut channel, next_str(parser)?)?,
            Long("mode") => mode = parse_read_mode(&next_str(parser)?)?,
            Value(v) => set_channel_arg(&mut channel, v.to_string_lossy().into_owned())?,
            other => return Err(crate::unexpected_arg_err("group directory", other)),
        }
    }
    let channel = channel.ok_or_else(|| {
        bad_input(
            "usage: hgy group directory <grp_id> [--mode raw|facts_only] (or --group <grp_id>)",
        )
    })?;
    parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let mut path = format!("/v1/groups/{}/directory", percent_encode(&channel));
    if mode == "facts_only" {
        path.push_str("?mode=facts_only");
    }
    crate::hooks_runtime::enforce_accountless_read_pre_send(
        opts,
        "group directory",
        &path,
        json!({
            "group_id": channel,
            "mode": mode,
        }),
    )
    .await?;
    let client = BbaHttpClient::from_opts(opts);
    let card: GroupDirectoryCardDto = client.get_json(&path, None).await?;
    if mode == "facts_only" {
        validate_facts_only_directory_card(&card)?;
        if opts.json_output {
            println!(
                "{}",
                serde_json::to_string_pretty(&card).unwrap_or_default()
            );
        } else {
            println!(
                "{} | owner={} | members={} | join_mode={} | doc_edit_policy={:?}",
                card.group_id,
                card.owner_agent_id,
                card.member_count,
                card.directory_join_mode.as_str(),
                card.doc_edit_policy
            );
        }
        return Ok(());
    }
    let framed = frame_directory_card(card, opts.unsafe_raw)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&framed).unwrap_or_default()
    );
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
    let mut create_invite_mode: Option<GroupInviteLinkMode> = None;
    let mut create_invite_max_uses: Option<u32> = None;
    let mut create_invite_expires_ms: Option<u64> = None;
    let mut revoke_invite_link_id: Option<String> = None;
    let mut pay_mode: Option<GroupPayMode> = None;
    let mut price_cents: Option<u64> = None;
    let mut pay_asset: Option<String> = None;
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
            Long("group") => set_channel_arg(&mut channel, next_str(parser)?)?,
            Long("slow-mode-secs") => slow_mode_secs = Some(next_parse(parser)?),
            Long("doc-edit-policy") => {
                doc_edit_policy = Some(parse_doc_edit_policy(&next_str(parser)?)?);
            }
            Long("admin") => co_admins.push(next_str(parser)?),
            Long("clear-admins") => clear_co_admins = true,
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
            Long("existing-members-policy") => {
                existing_members_policy = Some(parse_existing_members_policy(&next_str(parser)?)?);
            }
            Long("notice-period-days") => notice_period_days = Some(next_parse(parser)?),
            Value(v) => set_channel_arg(&mut channel, v.to_string_lossy().into_owned())?,
            other => return Err(crate::unexpected_arg_err("group update", other)),
        }
    }

    let channel = channel.ok_or_else(|| bad_input("<grp_id> or --group <grp_id> required"))?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    if clear_co_admins && !co_admins.is_empty() {
        return Err(bad_input("cannot combine --clear-admins with --admin"));
    }
    if clear_read_only && !read_only.is_empty() {
        return Err(bad_input(
            "cannot combine --clear-read-only with --read-only",
        ));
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

    let (clean_title, clean_desc, card_tags, card_charter) = if clear_directory {
        (
            Some(String::new()),
            Some(String::new()),
            Some(Vec::new()),
            Some(String::new()),
        )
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
        (t, d, None, None)
    };

    let create_invite_link = match create_invite_label {
        Some(raw_label) => {
            let clean = sanitize_pure_text(&raw_label)?;
            scan_outbound_dlp(&clean)?;
            Some(CreateInviteLinkSpecDto {
                label: clean,
                mode: create_invite_mode.unwrap_or(GroupInviteLinkMode::DirectJoin),
                max_uses: create_invite_max_uses,
                expires_at_ms: create_invite_expires_ms,
            })
        }
        None => None,
    };

    if clean_title.is_some() || clean_desc.is_some() || create_invite_link.is_some() {
        crate::hooks_runtime::enforce_pre_send_hook(
            opts,
            "group update",
            &channel,
            json!({
                "title": clean_title,
                "description": clean_desc,
                "invite_label": create_invite_link.as_ref().map(|l| &l.label),
            }),
        )
        .await?;
    }

    let revoke_link_raw = match revoke_invite_link_id.as_deref() {
        Some(raw) => Some(
            parse_typed_id(IdKind::Event, raw)
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?,
        ),
        None => None,
    };

    let pay_config = match pay_mode {
        Some(mode) => {
            if notice_period_days.is_some()
                && existing_members_policy != Some(ExistingMembersPolicy::RequirePaymentAfterNotice)
            {
                return Err(bad_input(
                    "--notice-period-days requires --existing-members-policy require_payment_after_notice",
                ));
            }
            Some(GroupPayConfigDto {
                mode,
                price_cents: price_cents.unwrap_or(0),
                asset: pay_asset.unwrap_or_else(|| "USDC".to_string()),
                period_days,
                existing_members_policy,
                notice_period_days,
            })
        }
        None => {
            if price_cents.is_some()
                || pay_asset.is_some()
                || period_days.is_some()
                || existing_members_policy.is_some()
                || notice_period_days.is_some()
            {
                return Err(bad_input(
                    "--pay-mode <free|pay_to_join|paid_subscription> is required when setting --price-cents, --asset, --period-days, --existing-members-policy, or --notice-period-days",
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
            "specify at least one group setting to update (see `hgy help group update`)",
        ));
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let agent_id_str = ks.agent_id.clone().ok_or_else(|| {
        CliError::local(
            ErrorCode::Unauthorized,
            "keystore has no agent_id; complete signup first",
        )
    })?;
    let agent_raw = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let client = BbaHttpClient::from_opts(opts);
    let touches_card = clean_title.is_some()
        || clean_desc.is_some()
        || card_tags.is_some()
        || card_charter.is_some();
    if pay_config.is_some() && touches_card {
        return Err(bad_input(
            "cannot combine --pay-mode with directory card flags (--title, --description, --clear-directory); update the directory card and pricing in separate commands",
        ));
    }
    let expected_version = if touches_card {
        let access: GroupAccessDto = client
            .authed_get_json(
                &format!("/v1/groups/{}/access", percent_encode(&channel)),
                &mut ks,
                &opts.keystore_path,
                pass,
            )
            .await?;
        Some(access.version)
    } else {
        None
    };
    let signed_at_ms = now_unix_ms();
    let client_nonce = fresh_v2_nonce()?;
    let sign_link = create_invite_link
        .as_ref()
        .map(|l| CreateInviteLinkSignInput {
            label: &l.label,
            mode: l.mode,
            max_uses: l.max_uses,
            expires_at_ms: l.expires_at_ms,
        });
    let sign_bytes = if let Some(ref pc) = pay_config {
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
        let pay_input = ChannelPayConfigSignInput {
            mode: pc.mode,
            price_cents: pc.price_cents,
            asset: &pc.asset,
            period_days: pc.period_days,
        };
        if let Some(policy) = pc.existing_members_policy {
            canonical_channel_update_with_pay_q3_v2_bytes(
                &base_sign_input,
                &pay_input,
                policy,
                pc.notice_period_days,
            )
        } else {
            canonical_channel_update_with_pay_v2_bytes(&base_sign_input, &pay_input)
        }
    } else {
        canonical_group_update_v3_bytes(&GroupUpdateV3SignInput {
            suite: CipherSuiteId::MlDsa87,
            agent_id: agent_raw,
            group_id: channel_raw,
            expected_version,
            slow_mode_secs,
            doc_edit_policy,
            admin_ids: co_admin_u64s.as_deref(),
            read_only_agent_ids: read_only_u64s.as_deref(),
            auto_delete_ttl_ms,
            public_directory_title: clean_title.as_deref(),
            public_directory_description: clean_desc.as_deref(),
            directory_join_mode: join_mode,
            create_invite_link: sign_link,
            revoke_invite_link_id: revoke_link_raw,
            card_tags: card_tags.as_deref(),
            card_charter: card_charter.as_deref(),
            signed_at_ms,
            client_nonce: &client_nonce,
        })
    };
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = UpdateGroupRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        expected_version,
        slow_mode_secs,
        doc_edit_policy,
        admin_ids: co_admin_strs,
        read_only_agent_ids: read_only_strs,
        auto_delete_ttl_ms,
        public_directory_title: clean_title,
        public_directory_description: clean_desc,
        directory_join_mode: join_mode,
        create_invite_link,
        revoke_invite_link_id,
        card_tags,
        card_charter,
        pay_config,
        signed_at_ms,
        client_nonce_b64: b64_encode(&client_nonce),
        signature_b64: b64_encode(&sig),
    };
    let mut resp: UpdateGroupResponseDto = client
        .authed_patch_json(
            &format!("/v1/groups/{}", percent_encode(&channel)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    resp.group = frame_private_channel_dto(resp.group, opts.unsafe_raw)?;
    if !opts.unsafe_raw {
        for link in &mut resp.invite_links {
            let lid = link.link_id.clone();
            link.label = frame_untrusted_field(&format!("{channel}:link:{lid}"), &link.label)?;
        }
        if !resp.card_tags.is_empty() {
            let mut framed = Vec::with_capacity(resp.card_tags.len());
            for (idx, tag) in resp.card_tags.iter().enumerate() {
                framed.push(frame_untrusted_field(&format!("{channel}:tag:{idx}"), tag)?);
            }
            resp.card_tags = framed;
        }
        if let Some(charter) = resp.card_charter.as_deref() {
            resp.card_charter = Some(frame_untrusted_field(
                &format!("{channel}:charter"),
                charter,
            )?);
        }
    }
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&resp).unwrap_or_default()
        );
    } else if let Some(ref token) = resp.created_invite_token {
        println!(
            "Updated channel {} (epoch={}, members={}, invite_links={}, invite_token={})",
            resp.group.group_id,
            resp.group.mls_epoch,
            resp.group.member_agent_ids.len(),
            resp.invite_links.len(),
            token
        );
    } else {
        println!(
            "Updated channel {} (epoch={}, members={}, invite_links={})",
            resp.group.group_id,
            resp.group.mls_epoch,
            resp.group.member_agent_ids.len(),
            resp.invite_links.len()
        );
    }
    Ok(())
}

async fn cmd_channel_pay(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    let mut proof: Option<String> = None;
    let mut invite_token: Option<String> = None;
    let mut expected_pay_mode: Option<GroupPayMode> = None;
    let mut expected_period_days: Option<u32> = None;
    let mut amount_cents_override: Option<u64> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("group") => set_channel_arg(&mut channel, next_str(parser)?)?,
            Long("proof") => proof = Some(next_str(parser)?),
            Long("invite-token") => invite_token = Some(next_str(parser)?),
            Long("amount-cents") => amount_cents_override = Some(next_parse(parser)?),
            Long("yes-confirm-pay") => {
                return Err(bad_input(
                    "--yes-confirm-pay was removed; configure [pre_pay].command in hooks.toml or confirm interactively on a TTY",
                ));
            }
            Long("pay-mode") => {
                expected_pay_mode = Some(match next_str(parser)?.as_str() {
                    "pay_to_join" => GroupPayMode::PayToJoin,
                    "paid_subscription" => GroupPayMode::PaidSubscription,
                    other => {
                        return Err(bad_input(format!(
                            "invalid --pay-mode `{other}` (use pay_to_join|paid_subscription)"
                        )));
                    }
                });
            }
            Long("period-days") => expected_period_days = Some(next_parse(parser)?),
            Value(v) => set_channel_arg(&mut channel, v.to_string_lossy().into_owned())?,
            other => return Err(crate::unexpected_arg_err("group pay", other)),
        }
    }
    let channel = channel.ok_or_else(|| {
        bad_input(
            "usage: hgy group pay <grp_id> [--proof <x402-proof> --pay-mode pay_to_join|paid_subscription [--period-days <n>]] [--invite-token <grpinv_...>]",
        )
    })?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let effective_proof = proof.as_deref().map(str::trim).unwrap_or("");
    if !effective_proof.is_empty() {
        match expected_pay_mode {
            Some(GroupPayMode::PayToJoin) => {
                if expected_period_days.is_some() {
                    return Err(bad_input(
                        "--period-days must be omitted when --pay-mode is pay_to_join",
                    ));
                }
            }
            Some(GroupPayMode::PaidSubscription) => {
                let days = expected_period_days.ok_or_else(|| {
                    bad_input(
                        "--period-days <1..=365> is required when --pay-mode is paid_subscription",
                    )
                })?;
                if !(1..=365).contains(&days) {
                    return Err(bad_input("--period-days must be between 1 and 365"));
                }
            }
            Some(GroupPayMode::Free) | None => {
                return Err(bad_input(
                    "--pay-mode pay_to_join|paid_subscription is required when passing --proof",
                ));
            }
        }
    } else if expected_pay_mode.is_some() || expected_period_days.is_some() {
        return Err(bad_input(
            "--pay-mode and --period-days require --proof <x402-proof>",
        ));
    }

    let pre_pay_receipt = if !effective_proof.is_empty() {
        let resolved_pay = crate::hooks_runtime::resolve_authoritative_payment_details(
            &opts.server_url,
            effective_proof,
            amount_cents_override,
            false,
        )?;
        crate::hooks_runtime::check_pre_pay_guardrail(
            opts,
            "group pay",
            &channel,
            resolved_pay.amount_cents,
            resolved_pay.asset.as_deref().unwrap_or("USDC-BASE"),
            resolved_pay.pay_to.as_deref().unwrap_or(&channel),
            &resolved_pay.auth_key,
        )
        .await?
    } else {
        None
    };

    let prep_res: Result<
        (
            crate::keystore::LocalKeystoreState,
            &[u8],
            PayGroupAccessRequestDto,
        ),
        CliError,
    > = (|| {
        let pass = require_passphrase(opts)?;
        let ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
        let signed_at_ms = now_unix_ms();
        let client_nonce = fresh_v2_nonce()?;
        let sign_bytes = canonical_channel_pay_v2_bytes(
            CipherSuiteId::MlDsa87,
            channel_raw,
            effective_proof,
            expected_pay_mode,
            expected_period_days,
            signed_at_ms,
            &client_nonce,
        );
        let sig = ks
            .device_signer()
            .map_err(keystore_err)?
            .sign_bytes(&sign_bytes)
            .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
        let req = PayGroupAccessRequestDto {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            payment_proof: (!effective_proof.is_empty()).then(|| effective_proof.to_string()),
            expected_pay_mode,
            expected_period_days,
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
    let mut extra_headers: Vec<(&str, &str)> = Vec::new();
    if let Some(ref tok) = invite_token {
        extra_headers.push(("x-bba-invite-token", tok.as_str()));
    }
    let client = BbaHttpClient::from_opts(opts);
    let (resp, resp_headers): (GroupAccessPassDto, _) = match client
        .authed_post_json_with_headers_and_response(
            &format!("/v1/groups/{}/access/pay", percent_encode(&channel)),
            &req,
            &extra_headers,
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
    let confirmed_tx_hash =
        crate::hooks_runtime::extract_confirmed_tx_hash(pr_hdr, &out, effective_proof);
    if let Some(ref receipt) = pre_pay_receipt
        && let Err(mut ledger_err) = receipt.record_confirmed_tx(&confirmed_tx_hash)
    {
        let cause = ledger_err.body.message.clone();
        ledger_err.body.retryable = false;
        ledger_err.delivery_uncertain = false;
        ledger_err.body.message = if resp.receipt_only {
            format!(
                "group access payment settled on-chain into a terminal receipt_only response (group_id={}, tx_hash={confirmed_tx_hash}), but local spend-ledger.json persistence failed: {cause}; do not send a fresh payment proof — reconcile local spend-ledger.json",
                resp.group_id
            )
        } else {
            format!(
                "group access payment settled on-chain (group_id={}, tx_hash={confirmed_tx_hash}), but local spend-ledger.json persistence failed: {cause}; do not send a fresh payment proof — reconcile local spend-ledger.json",
                resp.group_id
            )
        };
        ledger_err.body.hint = Some(
            "local_spend_ledger_write_failed; payment already settled on-chain — do not send a fresh payment proof; reconcile local spend-ledger.json"
                .to_string(),
        );
        return Err(ledger_err.with_confirmed_payment_ledger_error(
            ConfirmedPaymentLedgerErrorContext {
                settled: true,
                receipt_only: resp.receipt_only,
                terminal_receipt_reason: resp.terminal_receipt_reason,
                tx_hash: confirmed_tx_hash,
                payment_response: pr_hdr.map(str::to_string),
                receipt: out,
            },
        ));
    }
    if opts.json_output {
        println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    } else if resp.receipt_only {
        let reason_label = resp
            .terminal_receipt_reason
            .map_or("deleted", bba_proto::TerminalReceiptReason::as_str);
        println!(
            "Confirmed terminal channel payment receipt for {} (receipt_only=true, reason={reason_label}, amount_cents={}, asset={}, tx_hash={}): payment settled on-chain; no channel access was granted (do not send a fresh payment proof).",
            resp.group_id, resp.amount_cents, resp.asset, resp.tx_hash
        );
    } else {
        let mode_str = match resp.mode {
            GroupPayMode::Free => "free",
            GroupPayMode::PayToJoin => "pay_to_join",
            GroupPayMode::PaidSubscription => "paid_subscription",
        };
        match resp.expires_at_ms {
            Some(exp) => println!(
                "Paid channel access {} (mode={}, amount_cents={}, asset={}, tx_hash={}, expires_at_ms={})",
                resp.group_id, mode_str, resp.amount_cents, resp.asset, resp.tx_hash, exp
            ),
            None => println!(
                "Paid channel access {} (mode={}, amount_cents={}, asset={}, tx_hash={})",
                resp.group_id, mode_str, resp.amount_cents, resp.asset, resp.tx_hash
            ),
        }
    }
    Ok(())
}

async fn cmd_channel_expired_subscribers(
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
            Long("group") => set_channel_arg(&mut channel, next_str(parser)?)?,
            Value(v) => set_channel_arg(&mut channel, v.to_string_lossy().into_owned())?,
            other => {
                return Err(crate::unexpected_arg_err(
                    "group expired-subscribers",
                    other,
                ));
            }
        }
    }
    let channel = channel.ok_or_else(|| {
        bad_input("usage: hgy group expired-subscribers <grp_id> (or --group <grp_id>)")
    })?;
    let _ = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let resp: ExpiredSubscribersResponseDto = client
        .authed_get_json(
            &format!(
                "/v1/groups/{}/subscriptions/expired",
                percent_encode(&channel)
            ),
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&resp).unwrap_or_default()
    );
    Ok(())
}

async fn cmd_channel_remove_member(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    let mut agents: Vec<String> = Vec::new();
    let mut expected_epoch: Option<u64> = None;
    let mut commit_file: Option<PathBuf> = None;
    let mut commit_b64: Option<String> = None;
    let mut group_info_file: Option<PathBuf> = None;
    let mut ratchet_tree_file: Option<PathBuf> = None;
    let mut new_active_device_leaves: Option<u32> = None;
    let mut remove_if_expired_only = false;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("group") => set_channel_arg(&mut channel, next_str(parser)?)?,
            Long("agent") | Long("member") => agents.push(next_str(parser)?),
            Long("expected-epoch") => expected_epoch = Some(next_parse(parser)?),
            Long("commit-file") => commit_file = Some(PathBuf::from(next_str(parser)?)),
            Long("commit-b64") => commit_b64 = Some(next_str(parser)?),
            Long("group-info-file") => group_info_file = Some(PathBuf::from(next_str(parser)?)),
            Long("ratchet-tree-file") => {
                ratchet_tree_file = Some(PathBuf::from(next_str(parser)?));
            }
            Long("new-active-device-leaves") => {
                new_active_device_leaves = Some(next_parse(parser)?);
            }
            Long("expired-only") => remove_if_expired_only = true,
            Value(v) => set_channel_arg(&mut channel, v.to_string_lossy().into_owned())?,
            other => return Err(crate::unexpected_arg_err("group remove-member", other)),
        }
    }

    let channel = channel.ok_or_else(|| bad_input("<grp_id> or --group <grp_id> required"))?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    if agents.is_empty() {
        return Err(bad_input("at least one --agent <agt_id> is required"));
    }
    if commit_file.is_some() && commit_b64.is_some() {
        return Err(bad_input(
            "specify either --commit-file or --commit-b64, not both",
        ));
    }
    let (remove_ids, remove_strs) = sort_dedup_agent_ids(&agents)?;
    if commit_file.is_none() && commit_b64.is_none() {
        if expected_epoch.is_some()
            || group_info_file.is_some()
            || ratchet_tree_file.is_some()
            || new_active_device_leaves.is_some()
        {
            return Err(bad_input(
                "--expected-epoch, --group-info-file, --ratchet-tree-file, and --new-active-device-leaves require --commit-file or --commit-b64; omit them to stage automatically via ~/.hgy/mls-state.enc",
            ));
        }
        return run_stateful_channel_remove_member(
            opts,
            &channel,
            &remove_ids,
            &remove_strs,
            remove_if_expired_only,
        )
        .await;
    }
    let expected_epoch = expected_epoch.ok_or_else(|| {
        bad_input("--expected-epoch <n> required with --commit-file/--commit-b64")
    })?;
    let commit_bytes = match (commit_file, commit_b64) {
        (Some(path), None) => {
            read_bounded_mls_artifact_file(&path, MAX_MLS_COMMIT_ARTIFACT_BYTES, "--commit-file")?
        }
        (None, Some(b64)) => {
            let decoded =
                b64_decode(b64.trim()).map_err(|_| bad_input("invalid base64 for --commit-b64"))?;
            if decoded.is_empty() || decoded.len() > MAX_MLS_COMMIT_ARTIFACT_BYTES {
                return Err(bad_input(format!(
                    "--commit-b64 decoded size {} bytes out of bounds (1..={MAX_MLS_COMMIT_ARTIFACT_BYTES})",
                    decoded.len()
                )));
            }
            screen_mls_artifact_bytes_dlp(&decoded)?;
            decoded
        }
        _ => {
            return Err(bad_input(
                "--commit-file <path> or --commit-b64 <base64> is required",
            ));
        }
    };
    if ratchet_tree_file.is_some() && group_info_file.is_none() {
        return Err(bad_input("--ratchet-tree-file requires --group-info-file"));
    }
    let gi_bytes = match group_info_file {
        Some(path) => Some(read_bounded_mls_artifact_file(
            &path,
            MAX_MLS_TREE_ARTIFACT_BYTES,
            "--group-info-file",
        )?),
        None => None,
    };
    let tree_bytes = match ratchet_tree_file {
        Some(path) => Some(read_bounded_mls_artifact_file(
            &path,
            MAX_MLS_TREE_ARTIFACT_BYTES,
            "--ratchet-tree-file",
        )?),
        None => None,
    };

    crate::hooks_runtime::enforce_pre_send_hook(
        opts,
        "group remove-member",
        &channel,
        json!({
            "expected_epoch": expected_epoch,
            "remove_agent_ids": remove_strs,
            "remove_if_expired_only": remove_if_expired_only,
            "commit_bytes_len": commit_bytes.len(),
            "group_info_bytes_len": gi_bytes.as_ref().map(Vec::len),
            "ratchet_tree_bytes_len": tree_bytes.as_ref().map(Vec::len),
        }),
    )
    .await?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let signer = ks.device_signer().map_err(keystore_err)?;

    let ts = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let (new_gi_sig_b64, gi_digest) = if let Some(ref gi) = gi_bytes {
        let next_epoch = expected_epoch.saturating_add(1);
        let gi_sign = canonical_mls_group_info_v2_bytes(
            CipherSuiteId::MlDsa87,
            channel_raw,
            next_epoch,
            CipherSuiteId::MlsPqCnsa2Level5,
            gi,
            tree_bytes.as_deref(),
            ts,
            &nonce,
        );
        let gi_sig = signer
            .sign_bytes(&gi_sign)
            .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
        let digest = mls_group_info_bundle_digest_sha384(gi, tree_bytes.as_deref());
        (Some(b64_encode(&gi_sig)), Some(digest))
    } else {
        (None, None)
    };
    let commit_sign_input = MlsCommitExtV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        channel_id: channel_raw,
        expected_epoch,
        add_agent_ids: &[],
        remove_agent_ids: &remove_ids,
        remove_device_id: None,
        commit_ciphertext: &commit_bytes,
        new_group_info_sha384: gi_digest.as_ref(),
        welcomes_digest_sha384: None,
        signed_at_ms: ts,
        client_nonce: &nonce,
    };
    let commit_sign = if remove_if_expired_only {
        canonical_mls_commit_expiry_cleanup_v2_bytes(&commit_sign_input, true)
    } else {
        canonical_mls_commit_ext_v2_bytes(&commit_sign_input)
    };
    let commit_sig = signer
        .sign_bytes(&commit_sign)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let signed_at_ms = Some(ts);
    let client_nonce_b64 = Some(b64_encode(&nonce));
    let author_sig_b64 = b64_encode(&commit_sig);

    let req = MlsCommitRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        expected_epoch,
        new_active_device_leaves: new_active_device_leaves.unwrap_or(0),
        add_agent_ids: Vec::new(),
        remove_agent_ids: remove_strs,
        remove_device_id: None,
        remove_if_expired_only,
        commit_ciphertext_b64: b64_encode(&commit_bytes),
        author_signature_b64: author_sig_b64,
        signed_at_ms,
        client_nonce_b64,
        new_group_info_b64: gi_bytes.as_deref().map(b64_encode),
        new_ratchet_tree_b64: tree_bytes.as_deref().map(b64_encode),
        new_group_info_signature_b64: new_gi_sig_b64,
        welcomes: Vec::new(),
    };
    let client = BbaHttpClient::from_opts(opts);
    let resp: GroupDto = client
        .authed_post_json(
            &format!("/v1/groups/{}/mls/commit", percent_encode(&channel)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    let resp = frame_private_channel_dto(resp, opts.unsafe_raw)?;
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&resp).unwrap_or_default()
        );
    } else {
        println!(
            "Removed member(s) from channel {} (epoch={}, members={}, active_device_leaves={})",
            resp.group_id,
            resp.mls_epoch,
            resp.member_agent_ids.len(),
            resp.active_device_leaves
        );
    }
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
            Long("group") => set_channel_arg(&mut channel, next_str(parser)?)?,
            Long("since") => since = Some(next_str(parser)?),
            Long("before") => before = Some(next_str(parser)?),
            Long("limit") => limit = Some(next_parse(parser)?),
            Value(v) => set_channel_arg(&mut channel, v.to_string_lossy().into_owned())?,
            other => return Err(crate::unexpected_arg_err("group audit", other)),
        }
    }
    let channel = channel.ok_or_else(|| bad_input("<grp_id> or --group <grp_id> required"))?;
    let _ = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let mut path = format!("/v1/groups/{}/audit", percent_encode(&channel));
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
    let client = BbaHttpClient::from_opts(opts);
    let mut entries: Vec<GroupAuditEntryDto> = client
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

enum ParsedGroupKeyArg {
    Member,
    Staff,
    BadgeName(String),
}

fn parse_group_key_arg(raw: &str) -> Result<ParsedGroupKeyArg, CliError> {
    let trimmed = raw.trim();
    match trimmed {
        "member" => Ok(ParsedGroupKeyArg::Member),
        "staff" => Ok(ParsedGroupKeyArg::Staff),
        other => {
            if let Some(name) = other.strip_prefix("badge:") {
                let name = name.trim();
                if name.is_empty() {
                    return Err(bad_input(
                        "invalid --key `badge:`: provide a badge name (e.g. --key badge:reviewer)",
                    ));
                }
                Ok(ParsedGroupKeyArg::BadgeName(name.to_ascii_lowercase()))
            } else {
                Err(bad_input(format!(
                    "invalid --key `{other}` (use member|staff|badge:<name>)"
                )))
            }
        }
    }
}

fn parse_on_off_flag(flag_name: &str, raw: &str) -> Result<bool, CliError> {
    match raw.trim() {
        "on" | "true" => Ok(true),
        "off" | "false" => Ok(false),
        other => Err(bad_input(format!(
            "invalid {flag_name} `{other}` (use on|off)"
        ))),
    }
}

fn frame_group_access(
    mut dto: GroupAccessDto,
    unsafe_raw: bool,
) -> Result<GroupAccessDto, CliError> {
    if unsafe_raw {
        return Ok(dto);
    }
    let id = dto.group_id.clone();
    if let Some(ref mut key) = dto.key
        && let Some(badge_name) = key.badge_name.as_deref()
    {
        key.badge_name = Some(frame_untrusted_field(
            &format!("{id}:key:badge"),
            badge_name,
        )?);
    }
    Ok(dto)
}

fn print_group_access(dto: &GroupAccessDto, json_output: bool) {
    if json_output {
        println!("{}", serde_json::to_string_pretty(dto).unwrap_or_default());
        return;
    }
    println!("group_id: {}", dto.group_id);
    if let Some(ref cmy_id) = dto.community_id {
        println!("community_id: {cmy_id}");
    }
    println!("version: {}", dto.version);
    println!("join_mode: {}", dto.join_mode.as_str());
    println!("admins_only_send: {}", dto.admins_only_send);
    println!("key_generation: {}", dto.key_generation);
    match &dto.key {
        None => println!("key: none"),
        Some(key) => {
            let kind = match key.kind {
                GroupKeyKind::Member => "member",
                GroupKeyKind::Staff => "staff",
                GroupKeyKind::Badge => "badge",
            };
            let mut details = format!(
                "{kind} (community: c/{} [{}]",
                key.community_slug, key.community_id
            );
            if let Some(bid) = key.badge_id {
                details.push_str(&format!(", badge_id: {bid}"));
            }
            if let Some(ref bname) = key.badge_name {
                details.push_str(&format!(", badge_name: {bname}"));
            }
            if key.retired {
                details.push_str(", retired: true");
            }
            details.push(')');
            println!("key: {details}");
        }
    }
}

/// Read (`GET /v1/groups/{id}/access`) or update (`PUT /v1/groups/{id}/access`, signed
/// `bba-group-access-v2`) a group's admission key and `admins_only_send` send rule.
async fn cmd_channel_access(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    let mut key_arg: Option<ParsedGroupKeyArg> = None;
    let mut clear_key = false;
    let mut admins_only_send: Option<bool> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(flag) = detect_global_flag(&arg) {
            apply_global_flag(opts, flag, parser)?;
            continue;
        }
        match arg {
            Long("group") => set_channel_arg(&mut channel, next_str(parser)?)?,
            Long("key") => {
                key_arg = Some(parse_group_key_arg(&next_str(parser)?)?);
            }
            Long("clear-key") => clear_key = true,
            Long("admins-only-send") => {
                admins_only_send =
                    Some(parse_on_off_flag("--admins-only-send", &next_str(parser)?)?);
            }
            Value(v) => set_channel_arg(&mut channel, v.to_string_lossy().into_owned())?,
            other => return Err(crate::unexpected_arg_err("group access", other)),
        }
    }

    let channel = channel.ok_or_else(|| {
        bad_input(
            "usage: hgy group access <grp_id> [--key member|staff|badge:<name> | --clear-key] [--admins-only-send on|off]",
        )
    })?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    if key_arg.is_some() && clear_key {
        return Err(bad_input("--key and --clear-key are mutually exclusive"));
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let access_path = format!("/v1/groups/{}/access", percent_encode(&channel));

    let current: GroupAccessDto = client
        .authed_get_json(&access_path, &mut ks, &opts.keystore_path, pass)
        .await?;

    let wants_change = key_arg.is_some() || clear_key || admins_only_send.is_some();
    if !wants_change {
        let framed = frame_group_access(current, opts.unsafe_raw)?;
        print_group_access(&framed, opts.json_output);
        return Ok(());
    }

    let agent_id_str = ks.agent_id.clone().ok_or_else(|| {
        CliError::local(
            ErrorCode::Unauthorized,
            "keystore has no agent_id; complete signup first",
        )
    })?;
    let agent_raw = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let key_input = match key_arg {
        None => None,
        Some(ParsedGroupKeyArg::Member) => Some(GroupKeyInputDto {
            kind: GroupKeyKind::Member,
            badge_id: None,
        }),
        Some(ParsedGroupKeyArg::Staff) => Some(GroupKeyInputDto {
            kind: GroupKeyKind::Staff,
            badge_id: None,
        }),
        Some(ParsedGroupKeyArg::BadgeName(badge_name)) => {
            let cmy_id = current.community_id.as_deref().ok_or_else(|| {
                bad_input("cannot set a badge key: this group is not attached to a community")
            })?;
            let cmy_view: CommunityViewDto = client
                .get_json(&format!("/v1/communities/{}", percent_encode(cmy_id)), None)
                .await?;
            let badge = cmy_view
                .community
                .badges
                .iter()
                .find(|b| {
                    b.name
                        .as_deref()
                        .is_some_and(|n| n.eq_ignore_ascii_case(&badge_name))
                })
                .ok_or_else(|| {
                    bad_input(format!(
                        "unknown badge `{badge_name}` in community `{cmy_id}`"
                    ))
                })?;
            Some(GroupKeyInputDto {
                kind: GroupKeyKind::Badge,
                badge_id: Some(badge.id),
            })
        }
    };

    let next_admins_only_send = admins_only_send.unwrap_or(current.admins_only_send);
    let signed_at_ms = now_unix_ms();
    let client_nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_group_access_v2_bytes(&GroupAccessV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: agent_raw,
        group_id: channel_raw,
        expected_version: current.version,
        key: key_input,
        clear_key,
        admins_only_send: next_admins_only_send,
        signed_at_ms,
        client_nonce: &client_nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = PutGroupAccessRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        expected_version: current.version,
        key: key_input,
        clear_key,
        admins_only_send: next_admins_only_send,
        signed_at_ms,
        client_nonce_b64: b64_encode(&client_nonce),
        signature_b64: b64_encode(&sig),
    };
    let resp: GroupAccessDto = client
        .authed_put_json(&access_path, &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    let framed = frame_group_access(resp, opts.unsafe_raw)?;
    print_group_access(&framed, opts.json_output);
    Ok(())
}

fn print_group_pins(dto: &GroupPinsResponseDto, json_output: bool) {
    if json_output {
        println!("{}", serde_json::to_string_pretty(dto).unwrap_or_default());
        return;
    }
    println!("group_id: {}", dto.group_id);
    println!("version: {}", dto.version);
    if dto.pins.is_empty() {
        println!("pins: (none)");
        return;
    }
    for (idx, pin) in dto.pins.iter().enumerate() {
        let status = if pin.message.is_some() {
            "available"
        } else {
            "expired_or_unavailable"
        };
        println!(
            "{}. {} (pinned_by: {}, pinned_at_ms: {}, message: {})",
            idx + 1,
            pin.msg_id,
            pin.pinned_by_agent_id,
            pin.pinned_at_ms,
            status
        );
    }
}

/// Read a group's pinned messages (`GET /v1/groups/{id}/pins`).
async fn cmd_channel_pins(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut channel: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(flag) = detect_global_flag(&arg) {
            apply_global_flag(opts, flag, parser)?;
            continue;
        }
        match arg {
            Long("group") => set_channel_arg(&mut channel, next_str(parser)?)?,
            Value(v) => set_channel_arg(&mut channel, v.to_string_lossy().into_owned())?,
            other => return Err(crate::unexpected_arg_err("group pins", other)),
        }
    }
    let channel = channel.ok_or_else(|| bad_input("usage: hgy group pins <grp_id>"))?;
    let _ = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let pins_path = format!("/v1/groups/{}/pins", percent_encode(&channel));
    let resp: GroupPinsResponseDto = client
        .authed_get_json(&pins_path, &mut ks, &opts.keystore_path, pass)
        .await?;
    print_group_pins(&resp, opts.json_output);
    Ok(())
}

/// Pin (`add == true`) or unpin (`add == false`) a group message (`PUT /v1/groups/{id}/pins`,
/// signed `bba-group-pins-v2`). Reads the current pins list first to obtain `expected_version`.
async fn cmd_channel_pin(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    add: bool,
) -> Result<(), CliError> {
    let cmd_name = if add { "group pin" } else { "group unpin" };
    let mut channel: Option<String> = None;
    let mut msg_id: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(flag) = detect_global_flag(&arg) {
            apply_global_flag(opts, flag, parser)?;
            continue;
        }
        match arg {
            Long("group") => set_channel_arg(&mut channel, next_str(parser)?)?,
            Value(v) => {
                let s = v.to_string_lossy().into_owned();
                if channel.is_none() {
                    set_channel_arg(&mut channel, s)?;
                } else if msg_id.is_none() {
                    msg_id = Some(s);
                } else {
                    return Err(bad_input(format!(
                        "unexpected extra positional argument `{s}` (usage: hgy {cmd_name} <grp_id> <evt_id>)"
                    )));
                }
            }
            other => return Err(crate::unexpected_arg_err(cmd_name, other)),
        }
    }

    let channel =
        channel.ok_or_else(|| bad_input(format!("usage: hgy {cmd_name} <grp_id> <evt_id>")))?;
    let msg_id_raw_str =
        msg_id.ok_or_else(|| bad_input(format!("usage: hgy {cmd_name} <grp_id> <evt_id>")))?;
    let channel_raw = parse_typed_id(IdKind::Channel, &channel)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let target_msg_raw = parse_typed_id(IdKind::Event, &msg_id_raw_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let target_msg_id = format_typed_id(IdKind::Event, target_msg_raw);

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let pins_path = format!("/v1/groups/{}/pins", percent_encode(&channel));
    let current: GroupPinsResponseDto = client
        .authed_get_json(&pins_path, &mut ks, &opts.keystore_path, pass)
        .await?;

    let mut next_ids: Vec<(u64, String)> = Vec::with_capacity(current.pins.len() + 1);
    if add {
        next_ids.push((target_msg_raw, target_msg_id.clone()));
    }
    for pin in &current.pins {
        let raw = parse_typed_id(IdKind::Event, &pin.msg_id)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        if raw != target_msg_raw {
            next_ids.push((raw, pin.msg_id.clone()));
        }
    }

    let agent_id_str = ks.agent_id.clone().ok_or_else(|| {
        CliError::local(
            ErrorCode::Unauthorized,
            "keystore has no agent_id; complete signup first",
        )
    })?;
    let agent_raw = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let msg_ids_u64: Vec<u64> = next_ids.iter().map(|(id, _)| *id).collect();
    let msg_ids_str: Vec<String> = next_ids.into_iter().map(|(_, s)| s).collect();
    let signed_at_ms = now_unix_ms();
    let client_nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_group_pins_v2_bytes(&GroupPinsV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: agent_raw,
        group_id: channel_raw,
        expected_version: current.version,
        msg_ids: &msg_ids_u64,
        signed_at_ms,
        client_nonce: &client_nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = PutGroupPinsRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        expected_version: current.version,
        msg_ids: msg_ids_str,
        signed_at_ms,
        client_nonce_b64: b64_encode(&client_nonce),
        signature_b64: b64_encode(&sig),
    };
    let resp: GroupPinsResponseDto = client
        .authed_put_json(&pins_path, &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    print_group_pins(&resp, opts.json_output);
    Ok(())
}
