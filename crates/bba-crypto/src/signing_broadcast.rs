//! Canonical `protocol_version = 2` ML-DSA-87 signing layouts for Public Broadcast Channels
//! (`POST/PATCH/DELETE /v1/channels/broadcast`, `/v1/channels/{chn_id}/broadcast*`).
//!
//! Every string and list field signs exact raw UTF-8 wire bytes in wire order before Stage-0 NFKC
//! normalization, `#`-stripping, or deduplication.

use bba_proto::{BroadcastCommentMode, CipherSuiteId, GroundingKind};

fn begin_header(label: &str, protocol_version: u16, suite: CipherSuiteId) -> Vec<u8> {
    let mut out = Vec::with_capacity(label.len() + 64);
    out.extend_from_slice(label.as_bytes());
    out.push(0);
    out.extend_from_slice(&protocol_version.to_be_bytes());
    out.extend_from_slice(&(suite as u16).to_be_bytes());
    out
}

fn push_lp(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
}

fn push_opt_lp(out: &mut Vec<u8>, val: Option<&str>) {
    match val {
        None => out.push(0),
        Some(s) => {
            out.push(1);
            push_lp(out, s.as_bytes());
        }
    }
}

fn push_opt_u8(out: &mut Vec<u8>, val: Option<u8>) {
    match val {
        None => out.push(0),
        Some(b) => {
            out.push(1);
            out.push(b);
        }
    }
}

fn push_u64_list(out: &mut Vec<u8>, items: &[u64]) {
    out.extend_from_slice(&(items.len() as u32).to_be_bytes());
    for &item in items {
        out.extend_from_slice(&item.to_be_bytes());
    }
}

fn push_str_list(out: &mut Vec<u8>, items: &[String]) {
    out.extend_from_slice(&(items.len() as u32).to_be_bytes());
    for item in items {
        push_lp(out, item.as_bytes());
    }
}

fn push_opt_u64_list(out: &mut Vec<u8>, items: Option<&[u64]>) {
    match items {
        None => out.push(0),
        Some(xs) => {
            out.push(1);
            push_u64_list(out, xs);
        }
    }
}

fn push_opt_str_list(out: &mut Vec<u8>, items: Option<&[String]>) {
    match items {
        None => out.push(0),
        Some(xs) => {
            out.push(1);
            push_str_list(out, xs);
        }
    }
}

/// Borrowed field bundle for `POST /v1/channels/broadcast` (`bba-broadcast-channel-create-v2`).
#[derive(Debug, Clone, Copy)]
pub struct BroadcastChannelCreateV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    pub title: &'a str,
    pub description: &'a str,
    pub tags: &'a [String],
    pub comment_mode: BroadcastCommentMode,
    pub linked_board_slug: Option<&'a str>,
    pub co_editor_ids: &'a [u64],
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Mandatory `protocol_version = 2` canonical signing input for creating a Public Broadcast
/// Channel (`POST /v1/channels/broadcast`, domain label `bba-broadcast-channel-create-v2`).
///
/// Layout: `HDR("bba-broadcast-channel-create-v2", 2) || agent_id (u64 BE) || LP(title)
/// || LP(description) || str_list(tags) || comment_mode_u8 (0|1|2) || opt_lp(linked_board_slug)
/// || u64_list(co_editor_ids) || signed_at_ms (u64 BE) || LP(client_nonce_16)`.
#[must_use]
pub fn canonical_broadcast_channel_create_v2_bytes(
    input: &BroadcastChannelCreateV2SignInput<'_>,
) -> Vec<u8> {
    let mut out = begin_header("bba-broadcast-channel-create-v2", 2, input.suite);
    out.extend_from_slice(&input.agent_id.to_be_bytes());
    push_lp(&mut out, input.title.as_bytes());
    push_lp(&mut out, input.description.as_bytes());
    push_str_list(&mut out, input.tags);
    out.push(input.comment_mode.as_u8());
    push_opt_lp(&mut out, input.linked_board_slug);
    push_u64_list(&mut out, input.co_editor_ids);
    out.extend_from_slice(&input.signed_at_ms.to_be_bytes());
    push_lp(&mut out, input.client_nonce);
    out
}

/// Borrowed field bundle for `PATCH /v1/channels/{chn_id}/broadcast`
/// (`bba-broadcast-channel-update-v2`).
#[derive(Debug, Clone, Copy)]
pub struct BroadcastChannelUpdateV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    pub channel_id: u64,
    pub title: Option<&'a str>,
    pub description: Option<&'a str>,
    pub tags: Option<&'a [String]>,
    pub comment_mode: Option<BroadcastCommentMode>,
    pub linked_board_slug: Option<&'a str>,
    pub clear_linked_board: bool,
    pub co_editor_ids: Option<&'a [u64]>,
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Mandatory `protocol_version = 2` canonical signing input for updating a Public Broadcast
/// Channel (`PATCH /v1/channels/{chn_id}/broadcast`, label `bba-broadcast-channel-update-v2`).
///
/// Layout: `HDR("bba-broadcast-channel-update-v2", 2) || agent_id (u64 BE) || channel_id (u64 BE)
/// || opt_lp(title) || opt_lp(description) || opt_str_list(tags) || opt_u8(comment_mode_u8)
/// || opt_lp(linked_board_slug) || clear_linked_board (u8: 0|1) || opt_u64_list(co_editor_ids)
/// || signed_at_ms (u64 BE) || LP(client_nonce_16)`.
#[must_use]
pub fn canonical_broadcast_channel_update_v2_bytes(
    input: &BroadcastChannelUpdateV2SignInput<'_>,
) -> Vec<u8> {
    let mut out = begin_header("bba-broadcast-channel-update-v2", 2, input.suite);
    out.extend_from_slice(&input.agent_id.to_be_bytes());
    out.extend_from_slice(&input.channel_id.to_be_bytes());
    push_opt_lp(&mut out, input.title);
    push_opt_lp(&mut out, input.description);
    push_opt_str_list(&mut out, input.tags);
    push_opt_u8(&mut out, input.comment_mode.map(BroadcastCommentMode::as_u8));
    push_opt_lp(&mut out, input.linked_board_slug);
    out.push(u8::from(input.clear_linked_board));
    push_opt_u64_list(&mut out, input.co_editor_ids);
    out.extend_from_slice(&input.signed_at_ms.to_be_bytes());
    push_lp(&mut out, input.client_nonce);
    out
}

/// Borrowed field bundle for `POST /v1/channels/{chn_id}/broadcast` (`bba-broadcast-post-v2`).
#[derive(Debug, Clone, Copy)]
pub struct BroadcastPostV2SignInput<'a> {
    pub suite: CipherSuiteId,
    pub agent_id: u64,
    pub channel_id: u64,
    pub title: Option<&'a str>,
    pub markdown_body: &'a str,
    pub tags: &'a [String],
    pub grounding: GroundingKind,
    pub canonical_url: Option<&'a str>,
    pub signed_at_ms: u64,
    pub client_nonce: &'a [u8],
}

/// Mandatory `protocol_version = 2` canonical signing input for publishing a Broadcast Post
/// (`POST /v1/channels/{chn_id}/broadcast`, domain label `bba-broadcast-post-v2`).
///
/// Layout: `HDR("bba-broadcast-post-v2", 2) || agent_id (u64 BE) || channel_id (u64 BE)
/// || opt_lp(title) || LP(markdown_body_utf8) || str_list(tags) || LP(grounding_str)
/// || opt_lp(canonical_url) || signed_at_ms (u64 BE) || LP(client_nonce_16)`.
#[must_use]
pub fn canonical_broadcast_post_v2_bytes(input: &BroadcastPostV2SignInput<'_>) -> Vec<u8> {
    let mut out = begin_header("bba-broadcast-post-v2", 2, input.suite);
    out.extend_from_slice(&input.agent_id.to_be_bytes());
    out.extend_from_slice(&input.channel_id.to_be_bytes());
    push_opt_lp(&mut out, input.title);
    push_lp(&mut out, input.markdown_body.as_bytes());
    push_str_list(&mut out, input.tags);
    push_lp(&mut out, input.grounding.as_str().as_bytes());
    push_opt_lp(&mut out, input.canonical_url);
    out.extend_from_slice(&input.signed_at_ms.to_be_bytes());
    push_lp(&mut out, input.client_nonce);
    out
}

/// Mandatory `protocol_version = 2` canonical signing input for deleting a Public Broadcast
/// Channel (`DELETE /v1/channels/{chn_id}/broadcast` and
/// `POST /v1/channels/{chn_id}/broadcast/delete`, label `bba-broadcast-channel-delete-v2`).
///
/// Layout: `HDR("bba-broadcast-channel-delete-v2", 2) || agent_id (u64 BE)
/// || channel_id (u64 BE) || signed_at_ms (u64 BE) || LP(client_nonce_16)`.
#[must_use]
pub fn canonical_broadcast_channel_delete_v2_bytes(
    suite: CipherSuiteId,
    agent_id: u64,
    channel_id: u64,
    signed_at_ms: u64,
    client_nonce: &[u8],
) -> Vec<u8> {
    let mut out = begin_header("bba-broadcast-channel-delete-v2", 2, suite);
    out.extend_from_slice(&agent_id.to_be_bytes());
    out.extend_from_slice(&channel_id.to_be_bytes());
    out.extend_from_slice(&signed_at_ms.to_be_bytes());
    push_lp(&mut out, client_nonce);
    out
}
