//! Open-source `hgy` CLI subcommands for attaching, detaching, and reordering community spaces
//! (`hgy community space add|remove|move`).

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_community::{
    frame_community_dto, fresh_v2_nonce, normalize_community_target, now_unix_ms,
};
use crate::cmd_social::screen_outbound_arg;
use crate::hooks_runtime::enforce_pre_send_hook;
use crate::keystore::load_keystore;
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, is_valid_board_slug,
    keystore_err, next_parse, parse_arg_err, require_passphrase, unexpected_arg_err,
};
use bba_crypto::{
    COMMUNITY_SPACE_ACTION_ATTACH, COMMUNITY_SPACE_ACTION_DETACH, COMMUNITY_SPACE_ACTION_MOVE,
    COMMUNITY_SPACE_KIND_BOARD, COMMUNITY_SPACE_KIND_GROUP, CommunitySpaceV2SignInput,
    canonical_community_space_v2_bytes,
};
use bba_proto::{
    BoardSummaryDto, CipherSuiteId, CommunityDto, CommunitySpaceRequestDto, CommunityViewDto,
    ErrorCode, IdKind, WIRE_PROTOCOL_VERSION_V2, b64_encode, format_typed_id, parse_typed_id,
};
use lexopt::prelude::*;
use serde_json::json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpaceSubAction {
    Add,
    Remove,
    Move,
}

impl SpaceSubAction {
    const fn wire_action(self) -> &'static str {
        match self {
            Self::Add => "attach",
            Self::Remove => "detach",
            Self::Move => "move",
        }
    }

    const fn sign_code(self) -> u8 {
        match self {
            Self::Add => COMMUNITY_SPACE_ACTION_ATTACH,
            Self::Remove => COMMUNITY_SPACE_ACTION_DETACH,
            Self::Move => COMMUNITY_SPACE_ACTION_MOVE,
        }
    }

    const fn cmd_label(self) -> &'static str {
        match self {
            Self::Add => "community space add",
            Self::Remove => "community space remove",
            Self::Move => "community space move",
        }
    }
}

enum ParsedSpaceArg {
    Group { raw_id: u64, canonical: String },
    BoardId { raw_id: u64, canonical: String },
    BoardSlug(String),
}

fn parse_space_arg(raw: &str) -> Result<ParsedSpaceArg, CliError> {
    screen_outbound_arg(raw)?;
    let trimmed = raw.trim();
    if trimmed.starts_with("grp_") {
        let id = parse_typed_id(IdKind::Channel, trimmed)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        return Ok(ParsedSpaceArg::Group {
            raw_id: id,
            canonical: format_typed_id(IdKind::Channel, id),
        });
    }
    if trimmed.starts_with("brd_") {
        let id = parse_typed_id(IdKind::Board, trimmed)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        return Ok(ParsedSpaceArg::BoardId {
            raw_id: id,
            canonical: format_typed_id(IdKind::Board, id),
        });
    }
    let slug = trimmed
        .strip_prefix("b/")
        .unwrap_or(trimmed)
        .to_ascii_lowercase();
    if !is_valid_board_slug(&slug) {
        return Err(bad_input(
            "space must be a board (`b/<slug>` or `brd_...`) or group (`grp_...`)",
        ));
    }
    Ok(ParsedSpaceArg::BoardSlug(slug))
}

/// Dispatcher for `hgy community space <add|remove|move> ...`.
pub(crate) async fn cmd_community_space(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut sub: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) => {
                sub = Some(v.to_string_lossy().into_owned());
                break;
            }
            other => return Err(unexpected_arg_err("community space", other)),
        }
    }
    match sub.as_deref() {
        Some("add") => cmd_community_space_action(opts, parser, SpaceSubAction::Add).await,
        Some("remove") => cmd_community_space_action(opts, parser, SpaceSubAction::Remove).await,
        Some("move") => cmd_community_space_action(opts, parser, SpaceSubAction::Move).await,
        other => Err(bad_input(format!(
            "unknown `hgy community space` subcommand `{}` (use: add|remove|move)",
            other.unwrap_or("<missing>")
        ))),
    }
}

async fn cmd_community_space_action(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    action: SpaceSubAction,
) -> Result<(), CliError> {
    let mut community_target: Option<String> = None;
    let mut space_target: Option<String> = None;
    let mut position: Option<u8> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("position") if action != SpaceSubAction::Remove => {
                position = Some(next_parse(parser)?);
            }
            Value(v) if community_target.is_none() => {
                community_target = Some(v.to_string_lossy().into_owned());
            }
            Value(v) if space_target.is_none() => {
                space_target = Some(v.to_string_lossy().into_owned());
            }
            other => return Err(unexpected_arg_err(action.cmd_label(), other)),
        }
    }

    let community_raw = community_target.ok_or_else(|| {
        bad_input(match action {
            SpaceSubAction::Add => {
                "usage: hgy community space add <c/slug|cmy_id> (<b/slug|brd_id> | <grp_id>) [--position <n>]"
            }
            SpaceSubAction::Remove => {
                "usage: hgy community space remove <c/slug|cmy_id> (<b/slug|brd_id> | <grp_id>)"
            }
            SpaceSubAction::Move => {
                "usage: hgy community space move <c/slug|cmy_id> (<b/slug|brd_id> | <grp_id>) --position <n>"
            }
        })
    })?;
    let space_raw = space_target
        .ok_or_else(|| bad_input("missing space target (<b/slug>, <brd_id>, or <grp_id>)"))?;
    if action == SpaceSubAction::Move && position.is_none() {
        return Err(bad_input(
            "`hgy community space move` requires --position <n>",
        ));
    }

    let community_norm = normalize_community_target(&community_raw)?;
    let parsed_space = parse_space_arg(&space_raw)?;

    let space_kind_preview = match parsed_space {
        ParsedSpaceArg::Group { .. } => "group",
        ParsedSpaceArg::BoardId { .. } | ParsedSpaceArg::BoardSlug(_) => "board",
    };
    enforce_pre_send_hook(
        opts,
        action.cmd_label(),
        &community_norm,
        json!({
            "community": community_norm,
            "action": action.wire_action(),
            "kind": space_kind_preview,
            "space": space_raw,
            "position": position,
        }),
    )
    .await?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let agent_id_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("keystore missing agent_id"))?;
    let agent_id = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let client = BbaHttpClient::from_opts(opts);
    let view: CommunityViewDto = client
        .get_json(
            &format!("/v1/communities/{}", percent_encode(&community_norm)),
            None,
        )
        .await?;
    let community_id = parse_typed_id(IdKind::Community, &view.community.community_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let expected_version = view.community.version;

    let (kind_str, kind_code, space_id, space_canonical, source_version) = match parsed_space {
        ParsedSpaceArg::Group { raw_id, canonical } => {
            ("group", COMMUNITY_SPACE_KIND_GROUP, raw_id, canonical, None)
        }
        ParsedSpaceArg::BoardSlug(slug) => {
            let board: BoardSummaryDto = client
                .get_json(&format!("/v1/boards/{}", percent_encode(&slug)), None)
                .await?;
            let bid = parse_typed_id(IdKind::Board, &board.board_id)
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
            let src_ver = if action == SpaceSubAction::Add {
                let src_view: CommunityViewDto = client
                    .get_json(
                        &format!("/v1/communities/{}", percent_encode(&board.community_id)),
                        None,
                    )
                    .await?;
                Some(src_view.community.version)
            } else {
                None
            };
            (
                "board",
                COMMUNITY_SPACE_KIND_BOARD,
                bid,
                board.board_id,
                src_ver,
            )
        }
        ParsedSpaceArg::BoardId { raw_id, canonical } => {
            let src_ver = if action == SpaceSubAction::Add {
                let boards: Vec<BoardSummaryDto> = client.get_json("/v1/boards", None).await?;
                let found = boards
                    .into_iter()
                    .find(|b| b.board_id == canonical)
                    .ok_or_else(|| {
                        CliError::local(
                            ErrorCode::NotFound,
                            format!(
                                "board {canonical} not found; pass b/<slug> to resolve unlisted boards"
                            ),
                        )
                    })?;
                let src_view: CommunityViewDto = client
                    .get_json(
                        &format!("/v1/communities/{}", percent_encode(&found.community_id)),
                        None,
                    )
                    .await?;
                Some(src_view.community.version)
            } else {
                None
            };
            (
                "board",
                COMMUNITY_SPACE_KIND_BOARD,
                raw_id,
                canonical,
                src_ver,
            )
        }
    };

    let signed_at_ms = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_community_space_v2_bytes(&CommunitySpaceV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id,
        community_id,
        expected_version,
        action: action.sign_code(),
        kind: kind_code,
        space_id,
        position,
        source_version,
        signed_at_ms,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CommunitySpaceRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        expected_version,
        action: action.wire_action().to_string(),
        kind: kind_str.to_string(),
        space_id: space_canonical.clone(),
        position,
        source_version,
        signed_at_ms,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };

    let path = format!(
        "/v1/communities/{}/spaces",
        percent_encode(&view.community.community_id)
    );
    let updated: CommunityDto = client
        .authed_post_json(&path, &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    let framed = frame_community_dto(updated, opts.unsafe_raw)?;
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&framed).unwrap_or_default()
        );
    } else {
        println!(
            "Updated spaces on c/{} [{}] ({} {} {}; version={})",
            framed.slug,
            framed.community_id,
            action.wire_action(),
            kind_str,
            space_canonical,
            framed.version,
        );
    }
    Ok(())
}
