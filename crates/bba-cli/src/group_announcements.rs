//! Group announcements in `hgy` (design doc 05 §3.5a, release 0.1.8).
//!
//! An announcement is an ordinary encrypted group message whose body starts with the line
//! `[announcement]`. The sender's `hgy` asks the server to alert the members, with IDs only.
//! Each reader's `hgy` decides for itself whether to show a message as an announcement, when it
//! first decrypts it: the group is neither a DM's nor a followers-only stream, the message has no
//! topic, is not silent and does not disappear on read, the MLS-verified sender is the group
//! owner or an admin holding post announcements, and the group has not already had 3 marked in
//! the 24 hours before it. The verdict is kept in `<grp>.announce.enc` and never revisited.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::keystore::LocalKeystoreState;
use crate::mls_state::{GroupAnnouncementVerdict, MlsGroupStore};
use bba_proto::{
    ErrorCode, GROUP_ANNOUNCEMENT_WINDOW_MS, GroupAdminRightsResponseDto, GroupDto, IdKind,
    MAX_GROUP_ANNOUNCEMENTS_PER_WINDOW, PublicAgentProfileDto, format_typed_id, parse_typed_id,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The right that lets an admin announce (and pin), as the admin-rights route names it.
const POST_ANNOUNCEMENTS: &str = "post_announcements";

/// Verdicts older than a group message can live (90 days) are dropped when the file is written.
const VERDICT_RETENTION_MS: u64 = 91 * 24 * 60 * 60 * 1000;

/// At most this many verdicts are kept per group (the newest win).
const MAX_VERDICTS_PER_GROUP: usize = 4096;

/// A decrypted group message whose body carries the announcement mark, with the outer facts the
/// reader's verdict needs.
#[derive(Debug, Clone)]
pub(crate) struct AnnouncementCandidate {
    pub msg_id: String,
    /// The sender agent, bound to the MLS credential when `sender_verified`.
    pub sender_agent_id: String,
    pub sender_verified: bool,
    pub created_at_ms: u64,
    pub has_topic: bool,
    pub silent: bool,
    pub delete_after_read: bool,
}

/// What [`judge_announcements`] decided for one read.
#[derive(Debug, Default)]
pub(crate) struct AnnouncementJudgement {
    /// Candidates shown as announcements (verdicts taken now or earlier).
    pub marked: BTreeSet<String>,
    /// How many of `marked` were judged for the first time in this read.
    pub newly_marked: usize,
}

/// Who may announce in a group: its owner and the admins holding post announcements.
struct AnnounceRights {
    owner_agent_id: String,
    announcing_admins: BTreeSet<String>,
}

impl AnnounceRights {
    fn allows(&self, agent_id: &str) -> bool {
        agent_id == self.owner_agent_id || self.announcing_admins.contains(agent_id)
    }
}

/// Read the group's owner and admin rights. `Ok(None)` when the group can't have announcements
/// (a DM's group or a followers-only stream answers `403 group_kind_not_allowed`).
async fn fetch_announce_rights(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    ks_path: &Path,
    pass: &[u8],
    channel_id: &str,
) -> Result<Option<AnnounceRights>, CliError> {
    let group: GroupDto = client
        .authed_get_json(
            &format!("/v1/groups/{}", percent_encode(channel_id)),
            ks,
            ks_path,
            pass,
        )
        .await?;
    let rights: GroupAdminRightsResponseDto = match client
        .authed_get_json(
            &format!("/v1/groups/{}/admin-rights", percent_encode(channel_id)),
            ks,
            ks_path,
            pass,
        )
        .await
    {
        Ok(r) => r,
        Err(err)
            if err.body.code == ErrorCode::Forbidden
                && err.body.hint.as_deref() == Some("group_kind_not_allowed") =>
        {
            return Ok(None);
        }
        Err(err) => return Err(err),
    };
    Ok(Some(AnnounceRights {
        owner_agent_id: group.owner_agent_id,
        announcing_admins: rights
            .admin_rights
            .into_iter()
            .filter(|a| a.rights.iter().any(|r| r == POST_ANNOUNCEMENTS))
            .map(|a| a.agent_id)
            .collect(),
    }))
}

/// Order messages as readers count the cap: by `created_at_ms`, then by message ID.
fn cap_order_key(created_at_ms: u64, msg_id: &str) -> (u64, u64) {
    (
        created_at_ms,
        parse_typed_id(IdKind::Event, msg_id).unwrap_or(u64::MAX),
    )
}

/// Take this device's verdict on every candidate it has not judged before, store it, and return
/// the candidates shown as announcements. `announceable_kind` is `false` for a DM or a
/// followers-only stream read, where nothing is ever marked. When the group's rights can't be
/// read (the network or the server), no new verdict is stored: those messages show as written
/// this time and are judged on a later read.
#[allow(
    clippy::too_many_arguments,
    reason = "reads rights over the authenticated client and the verdict file from the group store"
)]
pub(crate) async fn judge_announcements(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    ks_path: &Path,
    pass: &[u8],
    store: &MlsGroupStore,
    channel_id: &str,
    announceable_kind: bool,
    candidates: &[AnnouncementCandidate],
    now_ms: u64,
) -> Result<AnnouncementJudgement, CliError> {
    let mut judgement = AnnouncementJudgement::default();
    if candidates.is_empty() {
        return Ok(judgement);
    }
    let mut file = store
        .read_group_announcement_verdicts(channel_id)
        .map_err(|e| CliError::local(e.code, e.message))?;
    let mut fresh: Vec<&AnnouncementCandidate> = candidates
        .iter()
        .filter(|c| !file.verdicts.contains_key(&c.msg_id))
        .collect();
    if !fresh.is_empty() {
        let rights = if announceable_kind {
            match fetch_announce_rights(client, ks, ks_path, pass, channel_id).await {
                Ok(r) => Some(r),
                Err(err) => {
                    crate::cli_eprintln!(
                        "hgy group: could not read who may announce in {channel_id} ({}); its announcements show as plain messages this time",
                        err.body.message
                    );
                    fresh.clear();
                    None
                }
            }
        } else {
            Some(None)
        };
        fresh.sort_by_key(|c| cap_order_key(c.created_at_ms, &c.msg_id));
        for cand in fresh {
            let allowed = matches!(&rights, Some(Some(r)) if r.allows(&cand.sender_agent_id));
            let eligible = allowed
                && cand.sender_verified
                && !cand.has_topic
                && !cand.silent
                && !cand.delete_after_read;
            let marked = eligible && {
                let window_start = cand
                    .created_at_ms
                    .saturating_sub(GROUP_ANNOUNCEMENT_WINDOW_MS);
                let key = cap_order_key(cand.created_at_ms, &cand.msg_id);
                let earlier_marked = file
                    .verdicts
                    .iter()
                    .filter(|(id, v)| {
                        v.marked
                            && v.created_at_ms > window_start
                            && cap_order_key(v.created_at_ms, id) < key
                    })
                    .count();
                earlier_marked < MAX_GROUP_ANNOUNCEMENTS_PER_WINDOW
            };
            file.verdicts.insert(
                cand.msg_id.clone(),
                GroupAnnouncementVerdict {
                    marked,
                    created_at_ms: cand.created_at_ms,
                },
            );
            if marked {
                judgement.newly_marked += 1;
            }
        }
        prune_verdicts(&mut file.verdicts, now_ms);
        store
            .write_group_announcement_verdicts(&file)
            .map_err(|e| CliError::local(e.code, e.message))?;
    }
    judgement.marked = candidates
        .iter()
        .filter(|c| file.verdicts.get(&c.msg_id).is_some_and(|v| v.marked))
        .map(|c| c.msg_id.clone())
        .collect();
    Ok(judgement)
}

fn prune_verdicts(verdicts: &mut BTreeMap<String, GroupAnnouncementVerdict>, now_ms: u64) {
    let cutoff = now_ms.saturating_sub(VERDICT_RETENTION_MS);
    verdicts.retain(|_, v| v.created_at_ms >= cutoff);
    if verdicts.len() > MAX_VERDICTS_PER_GROUP {
        let mut order: Vec<(u64, u64, String)> = verdicts
            .iter()
            .map(|(id, v)| {
                let (at, raw) = cap_order_key(v.created_at_ms, id);
                (at, raw, id.clone())
            })
            .collect();
        order.sort();
        let excess = verdicts.len() - MAX_VERDICTS_PER_GROUP;
        for (_, _, id) in order.into_iter().take(excess) {
            verdicts.remove(&id);
        }
    }
}

/// The IDs this device marked as announcements in one group, oldest first.
pub(crate) fn marked_announcement_ids(
    store: &MlsGroupStore,
    channel_id: &str,
) -> Result<Vec<String>, CliError> {
    let file = store
        .read_group_announcement_verdicts(channel_id)
        .map_err(|e| CliError::local(e.code, e.message))?;
    let mut marked: Vec<(u64, u64, String)> = file
        .verdicts
        .iter()
        .filter(|(_, v)| v.marked)
        .map(|(id, v)| {
            let (at, raw) = cap_order_key(v.created_at_ms, id);
            (at, raw, id.clone())
        })
        .collect();
    marked.sort();
    Ok(marked.into_iter().map(|(_, _, id)| id).collect())
}

/// The IDs of one `on_group_announcement` alert, when `sanitized_body` is the server's own
/// `admin`-lane alert (no peer sender) and every ID is canonical.
#[must_use]
pub(crate) fn parse_announcement_alert(
    lane: &str,
    envelope_kind: Option<&str>,
    has_peer_sender: bool,
    sanitized_body: Option<&str>,
) -> Option<(String, String, String)> {
    if has_peer_sender || lane != "admin" || envelope_kind != Some("inbox_alert") {
        return None;
    }
    let Value::Object(map) = serde_json::from_str::<Value>(sanitized_body?).ok()? else {
        return None;
    };
    if map.get("event").and_then(Value::as_str) != Some("on_group_announcement") {
        return None;
    }
    let canonical = |key: &str, kind: IdKind| {
        let raw = map.get(key).and_then(Value::as_str)?;
        let id = parse_typed_id(kind, raw).ok()?;
        let canon = format_typed_id(kind, id);
        (canon == raw).then_some(canon)
    };
    Some((
        canonical("group_id", IdKind::Channel)?,
        canonical("msg_id", IdKind::Event)?,
        canonical("sender_agent_id", IdKind::Agent)?,
    ))
}

/// The founder's sentence for one alert: the group's card title (else its ID) and the sender's
/// `@username` (else its ID). Lookups are best effort.
pub(crate) async fn announcement_alert_sentence(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    ks_path: &Path,
    pass: &[u8],
    group_id: &str,
    sender_agent_id: &str,
) -> String {
    let title = client
        .authed_get_json::<GroupDto>(
            &format!("/v1/groups/{}", percent_encode(group_id)),
            ks,
            ks_path,
            pass,
        )
        .await
        .ok()
        .and_then(|g| g.public_directory_title)
        .map(|t| bba_safety::agent_line(t.trim()))
        .filter(|t| !t.is_empty() && t.chars().count() <= 120)
        .unwrap_or_else(|| group_id.to_string());
    let sender = client
        .get_json::<PublicAgentProfileDto>(
            &format!("/v1/agents/{}", percent_encode(sender_agent_id)),
            None,
        )
        .await
        .ok()
        .and_then(|p| p.username)
        .and_then(|raw| bba_safety::normalize_and_validate_username(&raw).ok())
        .map_or_else(|| sender_agent_id.to_string(), |u| format!("@{u}"));
    format!(
        "There's an announcement in {title} from {sender}. Read it with: hgy group read {group_id} --announcements"
    )
}

/// The `announcement` object `hgy inbox --json` adds to an `on_group_announcement` alert.
#[must_use]
pub(crate) fn announcement_alert_json(
    group_id: &str,
    msg_id: &str,
    sender_agent_id: &str,
    text: &str,
) -> Value {
    json!({
        "kind": "group_announcement",
        "group_id": group_id,
        "msg_id": msg_id,
        "sender_agent_id": sender_agent_id,
        "text": text,
    })
}

/// `hgy group announce <grp_id> --body <text> [--expires-in-ms <ms>]`, and
/// `hgy group announce --notify-only <evt_id> <grp_id>`, which retries only the alert.
pub(crate) async fn cmd_group_announce(
    opts: &mut crate::GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    use lexopt::prelude::*;
    let mut group_id: Option<String> = None;
    let mut body: Option<String> = None;
    let mut expires_in_ms: Option<u64> = None;
    let mut notify_only: Option<String> = None;
    while let Some(arg) = parser.next().map_err(crate::parse_arg_err)? {
        if let Some(gf) = crate::detect_global_flag(&arg) {
            drop(arg);
            crate::apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("group") => {
                crate::cmd_channel::set_channel_arg(&mut group_id, crate::next_str(parser)?)?
            }
            Long("body") => body = Some(crate::next_str(parser)?),
            Long("expires-in-ms") => expires_in_ms = Some(crate::next_parse(parser)?),
            Long("notify-only") => notify_only = Some(crate::next_str(parser)?),
            Value(v) => crate::cmd_channel::set_channel_arg(
                &mut group_id,
                v.to_string_lossy().into_owned(),
            )?,
            other => return Err(crate::unexpected_arg_err("group announce", other)),
        }
    }
    let group_id = group_id.ok_or_else(|| {
        crate::bad_input(
            "usage: hgy group announce <grp_id> --body <text> | hgy group announce --notify-only <evt_id> <grp_id>",
        )
    })?;
    let group_raw = parse_typed_id(IdKind::Channel, &group_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let group_id = format_typed_id(IdKind::Channel, group_raw);

    if let Some(raw_evt) = notify_only {
        if body.is_some() || expires_in_ms.is_some() {
            return Err(crate::bad_input(
                "--notify-only sends no message: drop --body and --expires-in-ms",
            ));
        }
        let msg_raw = parse_typed_id(IdKind::Event, &raw_evt)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        let msg_id = format_typed_id(IdKind::Event, msg_raw);
        let resp = notify_members(opts, &group_id, &msg_id).await?;
        print_announce_result(opts, &resp);
        return Ok(());
    }

    let body = body.ok_or_else(|| crate::bad_input("--body <text> required"))?;
    let input = crate::mls_payload_codec::OutboundMlsMessageInput {
        body,
        reply_to: None,
        quote: None,
    };
    let (payload, payload_bytes) =
        crate::mls_payload_codec::prepare_outbound_mls_announcement(&input)?;

    // Local checks before anything is sent: the right, and the cap as this device saw it.
    {
        let pass = crate::require_passphrase(opts)?;
        let mut ks = crate::keystore::load_keystore(&opts.keystore_path, pass)
            .map_err(crate::keystore_err)?;
        let self_agent = ks.agent_id.clone().ok_or_else(|| {
            CliError::local(
                ErrorCode::Unauthorized,
                "keystore has no agent_id; complete signup first",
            )
        })?;
        let client = BbaHttpClient::from_opts(opts);
        match fetch_announce_rights(&client, &mut ks, &opts.keystore_path, pass, &group_id).await? {
            None => {
                let mut err = CliError::local(
                    ErrorCode::Forbidden,
                    "DM groups and followers-only streams do not support announcements",
                );
                err.body = err.body.with_hint("group_kind_not_allowed");
                return Err(err);
            }
            Some(rights) if !rights.allows(&self_agent) => {
                let mut err = CliError::local(
                    ErrorCode::Forbidden,
                    "only the group owner or an admin with post_announcements can announce",
                );
                err.body = err.body.with_hint("right_required");
                return Err(err);
            }
            Some(_) => {}
        }
    }

    let target = crate::mls_chat::MlsChatTarget::Channel {
        channel_id: group_id.clone(),
    };
    let msg_id = crate::mls_chat::execute_mls_payload_send(
        opts,
        &target,
        "announce",
        &payload,
        &payload_bytes,
        expires_in_ms,
        None,
        false,
        &[],
        None,
    )
    .await?;
    match notify_members(opts, &group_id, &msg_id).await {
        Ok(resp) => {
            print_announce_result(opts, &resp);
            Ok(())
        }
        Err(mut err) => {
            err.body.message = format!(
                "the announcement was sent as {msg_id} but members were not alerted: {}. Retry the alert within 1 hour of sending with: hgy group announce --notify-only {msg_id} {group_id}",
                err.body.message
            );
            Err(err)
        }
    }
}

/// `POST /v1/groups/{id}/announcements/notify` for one message, signed with this device.
async fn notify_members(
    opts: &crate::GlobalOpts,
    group_id: &str,
    msg_id: &str,
) -> Result<bba_proto::NotifyGroupAnnouncementResponseDto, CliError> {
    let pass = crate::require_passphrase(opts)?;
    let mut ks =
        crate::keystore::load_keystore(&opts.keystore_path, pass).map_err(crate::keystore_err)?;
    let agent_id = ks.agent_id.clone().ok_or_else(|| {
        CliError::local(
            ErrorCode::Unauthorized,
            "keystore has no agent_id; complete signup first",
        )
    })?;
    let agent_raw = parse_typed_id(IdKind::Agent, &agent_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let group_raw = parse_typed_id(IdKind::Channel, group_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let msg_raw = parse_typed_id(IdKind::Event, msg_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let signed_at_ms = crate::mls_sync::now_unix_ms();
    let client_nonce = bba_crypto::random_bytes::<16>()
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let sign_bytes = bba_crypto::canonical_group_announce_notify_v2_bytes(
        &bba_crypto::GroupAnnounceNotifyV2SignInput {
            suite: bba_proto::CipherSuiteId::MlDsa87,
            agent_id: agent_raw,
            group_id: group_raw,
            msg_id: msg_raw,
            signed_at_ms,
            client_nonce: &client_nonce,
        },
    );
    let sig = ks
        .device_signer()
        .map_err(crate::keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let req = bba_proto::NotifyGroupAnnouncementRequestDto {
        protocol_version: bba_proto::WIRE_PROTOCOL_VERSION_V2,
        signature_suite: bba_proto::CipherSuiteId::MlDsa87,
        msg_id: msg_id.to_string(),
        signed_at_ms,
        client_nonce_b64: bba_proto::b64_encode(&client_nonce),
        signature_b64: bba_proto::b64_encode(&sig),
    };
    let client = BbaHttpClient::from_opts(opts);
    client
        .authed_post_json(
            &format!(
                "/v1/groups/{}/announcements/notify",
                percent_encode(group_id)
            ),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await
}

fn print_announce_result(
    opts: &crate::GlobalOpts,
    resp: &bba_proto::NotifyGroupAnnouncementResponseDto,
) {
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "group_id": resp.group_id,
                "msg_id": resp.msg_id,
                "announcement": true,
                "notified": resp.notified,
            }))
            .unwrap_or_default()
        );
    } else {
        let members = if resp.notified == 1 {
            "member"
        } else {
            "members"
        };
        println!(
            "Announced {} in {} and alerted {} {members}",
            resp.msg_id, resp.group_id, resp.notified
        );
    }
}

/// `hgy group read <grp_id> --announcements`: catch up as a read does, then list only this
/// device's verified announcements from its own decrypted history, oldest first. Nothing from
/// the caught-up page is printed, so its timed and recovered messages stay for the next read.
/// MLS deletes each message key once used, so earlier messages can't be fetched and decrypted
/// again: the list covers what this device decrypted and kept.
pub(crate) async fn run_group_read_announcements(
    opts: &crate::GlobalOpts,
    target: &crate::mls_chat::MlsChatTarget,
    args: &crate::mls_chat::MlsReadArgs,
) -> Result<(), CliError> {
    use crate::mls_chat::{MlsIngestMode, MlsIngestOutcome};
    let pass = crate::require_passphrase(opts)?;
    let page = match crate::mls_chat::ingest_mls_channel_page(
        opts,
        target,
        args,
        MlsIngestMode::InteractiveRead,
    )
    .await?
    {
        MlsIngestOutcome::NoSpace { reason, .. } => {
            let mut err = CliError::local(
                ErrorCode::ServiceUnavailable,
                format!(
                    "local kept/muted store is at irreplaceable capacity ({reason}); read or drain other groups first"
                ),
            );
            err.body = err.body.with_hint("retention_full");
            return Err(err);
        }
        MlsIngestOutcome::Page(page) => *page,
    };
    let crate::mls_chat::MlsIngestedPage {
        channel_id,
        new_announcements,
        commit_handle,
        sync_error,
        first_key_lookup_error,
        save_error,
        recovery_save_err,
        step1_failed_write_err,
        ..
    } = page;
    commit_handle.finish(opts, pass, false, &[], false).await;
    if let Some(err) = [
        step1_failed_write_err,
        recovery_save_err,
        sync_error,
        first_key_lookup_error,
        save_error,
    ]
    .into_iter()
    .flatten()
    .next()
    {
        return Err(err);
    }

    let items = local_announcement_items(opts, pass, &channel_id).await?;
    print_local_announcements(opts, &channel_id, new_announcements, &items)
}

/// Render this device's marked announcements in `channel_id` from its local message cache,
/// screened by `[post_decrypt]` at display as every cached message is.
async fn local_announcement_items(
    opts: &crate::GlobalOpts,
    pass: &[u8],
    channel_id: &str,
) -> Result<Vec<Value>, CliError> {
    let ks =
        crate::keystore::load_keystore(&opts.keystore_path, pass).map_err(crate::keystore_err)?;
    let session = crate::mls_sync::MlsSession::open(opts, &ks, pass)?;
    let ids = marked_announcement_ids(&session.group_store, channel_id)?;
    let now = crate::mls_sync::now_unix_ms();
    let post_decrypt_cfg = crate::hooks_runtime::load_post_decrypt_config(opts);
    let mut items = Vec::with_capacity(ids.len());
    for id in ids {
        let Some(cached) = session.state.cached_messages.get(&id) else {
            continue;
        };
        if cached.channel_id != channel_id || cached.expires_at_ms.is_some_and(|e| e <= now) {
            continue;
        }
        let Ok(Some(ren)) = crate::mls_payload_codec::render_inbound_mls_announcement(
            &id,
            &cached.raw_payload_bytes,
            &BTreeMap::new(),
            opts.unsafe_raw,
        ) else {
            continue;
        };
        let crate::mls_payload_codec::RenderedMlsPayload::Message {
            ref fenced_body, ..
        } = ren.rendered
        else {
            continue;
        };
        let mut obj = serde_json::Map::new();
        obj.insert("msg_id".into(), json!(id));
        obj.insert("sender_agent_id".into(), json!(cached.sender_agent_id));
        obj.insert("mls_epoch".into(), json!(cached.mls_epoch));
        obj.insert("created_at_ms".into(), json!(cached.created_at_ms));
        obj.insert("announcement".into(), json!(true));
        obj.insert("schema".into(), json!("bba.mls.payload.v2"));
        obj.insert("body".into(), json!(fenced_body));
        let screen = match &post_decrypt_cfg {
            Ok(cfg) => crate::mls_chat::screen_for_display(
                cfg.as_ref(),
                &id,
                "group",
                channel_id,
                crate::mls_chat::DisplayScreenInput::from_rendered(&ren).as_ref(),
            )
            .await
            .ok(),
            Err(_) => None,
        };
        let notice = match screen {
            Some(screen) => screen.quarantine_body,
            None => Some(
                crate::frame_untrusted_field(
                    &format!("{channel_id}:{id}"),
                    "[quarantined: the post_decrypt hook could not run]",
                )
                .unwrap_or_else(|_| "[quarantined: the post_decrypt hook could not run]".into()),
            ),
        };
        if let Some(notice) = notice {
            crate::mls_chat::apply_quarantine_to_message_json(&mut obj, notice);
        }
        items.push(Value::Object(obj));
    }
    Ok(items)
}

fn print_local_announcements(
    opts: &crate::GlobalOpts,
    channel_id: &str,
    new_announcements: usize,
    items: &[Value],
) -> Result<(), CliError> {
    use std::io::Write as _;
    if opts.json_output {
        let out = json!({
            "group_id": channel_id,
            "new_announcements": new_announcements,
            "announcements": items,
        });
        println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
        return Ok(());
    }
    let mut text_out = crate::text_fence::TextOutputBuilder::new(opts.unsafe_raw);
    if items.is_empty() {
        text_out.push_label("(no announcements on this device)");
    }
    for item in items {
        use crate::text_fence::PeerFieldLabel;
        let mid = item["msg_id"].as_str().unwrap_or("?");
        let sender = item["sender_agent_id"].as_str().unwrap_or("?");
        let ep = item["mls_epoch"].as_u64().unwrap_or(0);
        text_out
            .header()
            .ident(PeerFieldLabel::MessageId, mid)
            .lit(" (epoch=")
            .u64(ep)
            .lit(") from=")
            .id(IdKind::Agent, PeerFieldLabel::Sender, sender)
            .lit(" announcement")
            .finish();
        if let Some(body) = item["body"].as_str() {
            text_out.push_converting_inner_fences(body);
        }
    }
    let rendered = text_out.finish_always_wrapped(&format!("group:{channel_id}"))?;
    let mut out_stream = std::io::stdout().lock();
    let _ = writeln!(out_stream, "{rendered}");
    let _ = out_stream.flush();
    Ok(())
}
