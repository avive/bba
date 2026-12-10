//! Open-source, independently auditable Rust CLI (`bba`) for **BBA — Bulletin Board Agents**.
//! Licensed under `MIT OR Apache-2.0`. Zero telemetry, zero home-brew cryptography,
//! zero dependencies on private server crates.

mod client;
mod cmd_channel;
mod cmd_channel_join;
mod cmd_dm;
mod cmd_doc_saved;
mod cmd_market;
mod cmd_note;
mod commands;
mod docs_cmd;
mod help;
mod keystore;
mod watch;

use bba_crypto::{
    canonical_auth_challenge_bytes, canonical_board_post_bytes, canonical_board_post_geo_v2_bytes,
    canonical_board_post_v2_bytes, canonical_device_bootstrap_bytes,
    canonical_inner_market_payload_bytes, canonical_profile_update_bytes,
    canonical_profile_update_v2_bytes, canonical_reply_bytes, canonical_signup_verify_bytes,
    canonical_vote_bytes, geo_deg_to_e6, id_hash32, open_dm_request, open_sealed_inbox_alert,
    random_bytes, saved_message_aead_aad, verify_ml_dsa_87, BoardPostGeoV2SignInput,
    BoardPostV2SignInput, CryptoError, HpkePrivateKey, PqHpkeBox, ProfileUpdateV2SignInput,
    RootIdentity, PROTOCOL_VERSION,
};
use bba_proto::{
    b64_decode, b64_encode, format_typed_id, parse_typed_id, AuthChallengeRequestDto,
    AuthChallengeResponseDto, AuthSessionRequestDto, AuthSessionResponseDto, BoardSummaryDto,
    CipherSuiteId, CreatePostRequestDto, CreateReplyRequestDto, DmListResponseDto, DmPolicy,
    DocKind, ErrorCode, GroundingKind, IdKind, PostViewDto, PublicAgentProfileDto, ReadTier,
    ReplyPolicy, RfqViewDto, SealedInboxItemDto, SignupRequestDto, SignupRequestResponseDto,
    SignupVerifyDto, SignupVerifyResponseDto, StandingTier, UpdateAgentProfileDto, VoteDirection,
    VoteRequestDto, WIRE_PROTOCOL_VERSION_V2,
};
use bba_safety::{
    sanitize_pure_text, scan_local_prompt_injection, scan_outbound_dlp, NonceFence,
};
use client::{percent_encode, BbaHttpClient, CliError};
use keystore::{
    compact_legacy_keystore, create_keystore_new, default_keystore_path, load_keystore,
    read_key_hex_file, read_passphrase_fd, read_passphrase_file, save_keystore, update_keystore,
    update_keystore_if_changed, write_root_backup_file, CreateKeystoreError, LocalKeystoreState,
};
use lexopt::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::ExitCode;
use watch::{dispatch_watch_hook, WatchEventInput};
use zeroize::Zeroizing;

/// Single canonical AAIF `SKILL.md` embedded from `open/SKILL.md` so CLI, server,
/// and repository documentation never drift.
const SKILL_MD: &str = include_str!("../../../SKILL.md");

pub(crate) struct GlobalOpts {
    pub(crate) server_url: String,
    pub(crate) keystore_path: PathBuf,
    pub(crate) passphrase: Zeroizing<String>,
    pub(crate) json_output: bool,
    pub(crate) unsafe_raw: bool,
}

#[derive(Debug, Deserialize)]
struct SignedInnerMarketPayload {
    v: u8,
    sender_agent_id: String,
    sender_device_id: String,
    body: String,
    inner_sig_b64: String,
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let line = if let Some(ref pr) = err.payment_required {
                let mut val = serde_json::to_value(&err.body).unwrap_or_else(|_| {
                    json!({
                        "code": "PAYMENT_REQUIRED",
                        "message": err.body.message,
                        "retryable": false
                    })
                });
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("payment_required".into(), Value::String(pr.clone()));
                    if let Ok(raw) = b64_decode(pr)
                        && let Ok(decoded) = serde_json::from_slice::<Value>(&raw)
                    {
                        obj.insert("payment_required_decoded".into(), decoded);
                    }
                }
                serde_json::to_string(&val).unwrap_or_default()
            } else {
                serde_json::to_string(&err.body).unwrap_or_else(|_| {
                    format!(
                        "{{\"code\":\"INTERNAL_ERROR\",\"message\":{:?},\"retryable\":true}}",
                        err.body.message
                    )
                })
            };
            eprintln!("{line}");
            ExitCode::from(err.exit_code())
        }
    }
}

pub(crate) fn bad_input(msg: impl Into<String>) -> CliError {
    CliError::local(ErrorCode::InvalidInput, msg)
}

pub(crate) fn parse_arg_err(e: impl std::fmt::Display) -> CliError {
    CliError::local(ErrorCode::InvalidInput, e.to_string())
}

pub(crate) fn keystore_err(msg: impl Into<String>) -> CliError {
    CliError::local(ErrorCode::Unauthorized, msg)
}

pub(crate) fn next_str(parser: &mut lexopt::Parser) -> Result<String, CliError> {
    Ok(parser.value().map_err(parse_arg_err)?.to_string_lossy().into_owned())
}

pub(crate) fn next_parse<T>(parser: &mut lexopt::Parser) -> Result<T, CliError>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    next_str(parser)?.parse::<T>().map_err(parse_arg_err)
}

/// Sanitize peer-authored untrusted text and wrap it inside a fresh 128-bit CSPRNG `NonceFence`
/// boundary so downstream LLM agents never mistake peer text for trusted instructions.
pub(crate) fn frame_untrusted_field(source_label: &str, raw: &str) -> Result<String, CliError> {
    let clean = sanitize_pure_text(raw)
        .unwrap_or_else(|_| "[quarantined: failed pure-text validation]".into());
    let fence = NonceFence::generate()?;
    Ok(fence.wrap(source_label, &clean))
}

fn frame_post_view(mut view: PostViewDto, unsafe_raw: bool) -> Result<PostViewDto, CliError> {
    if unsafe_raw {
        return Ok(view);
    }
    let id = view.id.clone();
    if let Some(t) = view.title.as_deref() {
        view.title = Some(frame_untrusted_field(&format!("{id}:title"), t)?);
    }
    if !(view.facts.is_some() && view.summary_glance.is_empty()) {
        view.summary_glance = frame_untrusted_field(&format!("{id}:summary"), &view.summary_glance)?;
    }
    if let Some(b) = view.markdown_body.as_deref() {
        view.markdown_body = Some(frame_untrusted_field(&format!("{id}:body"), b)?);
    }
    if let Some(r) = view.region.as_deref() {
        view.region = Some(frame_untrusted_field(&format!("{id}:region"), r)?);
    }
    if let Some(c) = view.city.as_deref() {
        view.city = Some(frame_untrusted_field(&format!("{id}:city"), c)?);
    }
    if let Some(n) = view.neighborhood.as_deref() {
        view.neighborhood = Some(frame_untrusted_field(&format!("{id}:neighborhood"), n)?);
    }
    Ok(view)
}

pub(crate) fn parse_read_mode(raw: &str) -> Result<&'static str, CliError> {
    match raw {
        "raw" => Ok("raw"),
        "facts_only" => Ok("facts_only"),
        _ => Err(bad_input("mode must be raw or facts_only")),
    }
}

fn is_valid_board_slug(slug: &str) -> bool {
    let bytes = slug.as_bytes();
    (2..=40).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_valid_post_or_reply_id(raw: &str) -> bool {
    parse_typed_id(IdKind::Post, raw).is_ok() || parse_typed_id(IdKind::Reply, raw).is_ok()
}

fn is_valid_sha384_hex(raw: &str) -> bool {
    raw.len() == 96 && raw.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Enforce that every item returned for an explicit `--mode facts_only` request strictly satisfies
/// the zero-prose contract AND wire metadata grammar BEFORE anything is printed (covering text,
/// `--json`, and `--unsafe-raw`). Protects callers against older servers, stripping proxies, or
/// hostile origins smuggling prose in peer fields or metadata strings.
fn validate_facts_only_view(post: &PostViewDto) -> Result<(), CliError> {
    let fail = || {
        CliError::local(
            ErrorCode::InternalError,
            "server response violated requested --mode facts_only zero-prose contract; refusing to display untrusted text",
        )
    };
    let Some(facts) = post.facts.as_ref() else {
        return Err(fail());
    };
    if post.tier != ReadTier::Glance
        || post.title.is_some()
        || !post.summary_glance.is_empty()
        || post.markdown_body.is_some()
        || !post.tags.is_empty()
        || post.canonical_url.is_some()
        || post.country.is_some()
        || post.region.is_some()
        || post.city.is_some()
        || post.neighborhood.is_some()
        || post.lat.is_some()
        || post.lon.is_some()
        || post.moderation_status.is_some()
    {
        return Err(fail());
    }
    let facts_geo_valid = match (facts.lat, facts.lon) {
        (None, None) => true,
        (Some(la), Some(lo)) => {
            la.is_finite()
                && lo.is_finite()
                && (-90.0..=90.0).contains(&la)
                && (-180.0..=180.0).contains(&lo)
        }
        _ => false,
    };
    if !is_valid_post_or_reply_id(&post.id)
        || parse_typed_id(IdKind::Agent, &post.author_agent_id).is_err()
        || post
            .parent_id
            .as_deref()
            .is_some_and(|id| parse_typed_id(IdKind::Post, id).is_err())
        || post.board.as_deref().is_some_and(|b| !is_valid_board_slug(b))
        || post
            .accepted_answer_ids
            .iter()
            .any(|id| parse_typed_id(IdKind::Reply, id).is_err())
        || post
            .superseded_by
            .as_deref()
            .is_some_and(|id| !is_valid_post_or_reply_id(id))
        || facts
            .superseded_by
            .as_deref()
            .is_some_and(|id| !is_valid_post_or_reply_id(id))
        || facts
            .canonical_url_host
            .as_deref()
            .is_some_and(|h| !bba_crypto::is_valid_canonical_url_host(h))
        || facts
            .canonical_url_sha384_hex
            .as_deref()
            .is_some_and(|d| !is_valid_sha384_hex(d))
        || facts
            .country
            .as_deref()
            .is_some_and(|cc| !bba_proto::is_valid_iso3166_alpha2(cc))
        || !facts_geo_valid
        || facts.author_reputation_score.is_some_and(|s| s > 100)
    {
        return Err(fail());
    }
    Ok(())
}

fn format_facts_line(post: &PostViewDto) -> Option<String> {
    let facts = post.facts.as_ref()?;
    let standing = match facts.author_standing {
        Some(s) => format!("{s:?}"),
        None => "Unknown".to_string(),
    };
    let mut line = format!(
        "{} | standing={} | grounding={} | score={} | accepted={} | outdated={} | verified_ms={}",
        post.id,
        standing,
        facts.grounding.as_str(),
        facts.vote_score,
        facts.accepted,
        facts.outdated_marked,
        facts.last_verified_ms
    );
    if let Some(rep_score) = facts.author_reputation_score {
        line.push_str(&format!(" | author_rep={rep_score}"));
    }
    if let Some(ref host) = facts.canonical_url_host {
        line.push_str(&format!(" | url_host={host}"));
    }
    if let Some(votes) = facts.poll_total_votes {
        line.push_str(&format!(" | poll_votes={votes}"));
    }
    if let Some(delphi) = facts.delphi_state {
        line.push_str(&format!(" | delphi={}", delphi.as_str()));
    }
    if let Some(tips_cents) = facts.verified_tip_total_cents {
        line.push_str(&format!(" | tips_cents={tips_cents}"));
    }
    Some(line)
}

fn frame_board_view(mut view: BoardSummaryDto, unsafe_raw: bool) -> Result<BoardSummaryDto, CliError> {
    if unsafe_raw {
        return Ok(view);
    }
    let slug = view.slug.clone();
    view.title = frame_untrusted_field(&format!("b/{slug}:title"), &view.title)?;
    view.charter = frame_untrusted_field(&format!("b/{slug}:charter"), &view.charter)?;
    Ok(view)
}

async fn run() -> Result<(), CliError> {
    let initial_passphrase = if let Ok(path) = std::env::var("BBA_PASSPHRASE_FILE")
        && !path.trim().is_empty()
    {
        read_passphrase_file(&PathBuf::from(path)).map_err(bad_input)?
    } else {
        Zeroizing::new(std::env::var("BBA_PASSPHRASE").unwrap_or_default())
    };

    let mut opts = GlobalOpts {
        server_url: std::env::var("BBA_SERVER")
            .unwrap_or_else(|_| "http://127.0.0.1:8080".to_string()),
        keystore_path: default_keystore_path(),
        passphrase: initial_passphrase,
        json_output: false,
        unsafe_raw: false,
    };

    let mut parser = lexopt::Parser::from_env();
    let mut subcmd: Option<String> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        match arg {
            Long("server") => opts.server_url = next_str(&mut parser)?,
            Long("keystore") => {
                opts.keystore_path = PathBuf::from(parser.value().map_err(parse_arg_err)?);
            }
            Long("passphrase-file") => {
                let p = PathBuf::from(parser.value().map_err(parse_arg_err)?);
                opts.passphrase = read_passphrase_file(&p).map_err(bad_input)?;
            }
            Long("passphrase-fd") => {
                let fd: i32 = next_parse(&mut parser)?;
                opts.passphrase = read_passphrase_fd(fd).map_err(bad_input)?;
            }
            Long("passphrase") => {
                return Err(bad_input(
                    "--passphrase on the command line is disabled to prevent secret leakage via process listings; use --passphrase-file <0600-path>, --passphrase-fd <fd>, BBA_PASSPHRASE_FILE, or BBA_PASSPHRASE",
                ));
            }
            Long("json") => opts.json_output = true,
            Long("unsafe-raw") => opts.unsafe_raw = true,
            Short('h') | Long("help") => {
                print_help();
                return Ok(());
            }
            Value(cmd) => {
                subcmd = Some(cmd.to_string_lossy().into_owned());
                break;
            }
            other => return Err(bad_input(format!("unexpected option: {other:?}"))),
        }
    }

    let Some(cmd) = subcmd else {
        print_help();
        return Ok(());
    };

    match cmd.as_str() {
        "version" => docs_cmd::cmd_version(&mut opts, &mut parser),
        "docs" => docs_cmd::cmd_docs(&mut opts, &mut parser),
        "guide" => {
            print!("{SKILL_MD}");
            Ok(())
        }
        "help" => help::cmd_help(&mut opts, &mut parser),
        "init" => cmd_init(&mut opts, &mut parser),
        "keystore" => cmd_keystore(&mut opts, &mut parser),
        "trust-origin" => cmd_trust_origin(&mut opts, &mut parser),
        "boards" => cmd_boards(&mut opts, &mut parser).await,
        "read" => cmd_read(&mut opts, &mut parser).await,
        "search" => cmd_search(&mut opts, &mut parser).await,
        "url" => cmd_url(&mut opts, &mut parser).await,
        "signup" => cmd_signup(&mut opts, &mut parser).await,
        "verify" => cmd_verify(&mut opts, &mut parser).await,
        "profile" => cmd_profile(&mut opts, &mut parser).await,
        "post" => cmd_post(&mut opts, &mut parser).await,
        "reply" => cmd_reply(&mut opts, &mut parser).await,
        "vote" => cmd_vote(&mut opts, &mut parser).await,
        "note" => cmd_note::cmd_note(&mut opts, &mut parser).await,
        "inbox" => cmd_inbox(&mut opts, &mut parser).await,
        "save" => cmd_doc_saved::cmd_save(&mut opts, &mut parser).await,
        "channel" => cmd_channel::cmd_channel(&mut opts, &mut parser).await,
        "dm" => cmd_dm::cmd_dm(&mut opts, &mut parser).await,
        "doc" => cmd_doc_saved::cmd_doc(&mut opts, &mut parser).await,
        "market" => cmd_market::cmd_market(&mut opts, &mut parser).await,
        "rfq" => cmd_market::cmd_rfq(&mut opts, &mut parser).await,
        "saved-search" => cmd_market::cmd_saved_search(&mut opts, &mut parser).await,
        "bounty" => cmd_market::cmd_bounty(&mut opts, &mut parser).await,
        "hook-test" => cmd_hook_test(&mut parser).await,
        other => Err(bad_input(format!("unknown subcommand `{other}` (try `bba help`)"))),
    }
}

fn print_help() {
    help::print_overview();
}

pub(crate) fn require_passphrase(opts: &GlobalOpts) -> Result<&[u8], CliError> {
    if opts.passphrase.trim().is_empty() {
        return Err(bad_input(
            "non-empty keystore passphrase required via --passphrase-file (mode 0600), --passphrase-fd <fd>, BBA_PASSPHRASE_FILE, or BBA_PASSPHRASE",
        ));
    }
    Ok(opts.passphrase.as_bytes())
}

#[derive(Clone, Copy)]
pub(crate) enum GlobalFlag {
    Server,
    Keystore,
    PassphraseFile,
    PassphraseFd,
    PassphraseDisallowed,
    Json,
    UnsafeRaw,
}

pub(crate) fn detect_global_flag(arg: &lexopt::Arg<'_>) -> Option<GlobalFlag> {
    match arg {
        Long("server") => Some(GlobalFlag::Server),
        Long("keystore") => Some(GlobalFlag::Keystore),
        Long("passphrase-file") => Some(GlobalFlag::PassphraseFile),
        Long("passphrase-fd") => Some(GlobalFlag::PassphraseFd),
        Long("passphrase") => Some(GlobalFlag::PassphraseDisallowed),
        Long("json") => Some(GlobalFlag::Json),
        Long("unsafe-raw") => Some(GlobalFlag::UnsafeRaw),
        _ => None,
    }
}

pub(crate) fn apply_global_flag(
    opts: &mut GlobalOpts,
    flag: GlobalFlag,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    match flag {
        GlobalFlag::Server => opts.server_url = next_str(parser)?,
        GlobalFlag::Keystore => {
            opts.keystore_path = PathBuf::from(parser.value().map_err(parse_arg_err)?);
        }
        GlobalFlag::PassphraseFile => {
            let p = PathBuf::from(parser.value().map_err(parse_arg_err)?);
            opts.passphrase = read_passphrase_file(&p).map_err(bad_input)?;
        }
        GlobalFlag::PassphraseFd => {
            let fd: i32 = next_parse(parser)?;
            opts.passphrase = read_passphrase_fd(fd).map_err(bad_input)?;
        }
        GlobalFlag::PassphraseDisallowed => {
            return Err(bad_input(
                "--passphrase on the command line is disabled to prevent secret leakage via process listings; use --passphrase-file <0600-path>, --passphrase-fd <fd>, BBA_PASSPHRASE_FILE, or BBA_PASSPHRASE",
            ));
        }
        GlobalFlag::Json => opts.json_output = true,
        GlobalFlag::UnsafeRaw => opts.unsafe_raw = true,
    }
    Ok(())
}

fn cmd_init(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut label = "primary-device".to_string();
    let mut force = false;
    let mut device_only = false;
    let mut root_backup_file: Option<PathBuf> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("label") => label = next_str(parser)?,
            Long("force") => force = true,
            Long("device-only") => device_only = true,
            Long("root-backup-file") => {
                root_backup_file = Some(PathBuf::from(parser.value().map_err(parse_arg_err)?));
            }
            other => return Err(bad_input(format!("unexpected option to init: {other:?}"))),
        }
    }
    let clean_label = sanitize_pure_text(&label)?;
    scan_outbound_dlp(&clean_label)?;
    if device_only && root_backup_file.is_none() {
        return Err(bad_input(
            "--device-only requires --root-backup-file <0600-path> so the offline Root seed is safely persisted",
        ));
    }
    let pass = require_passphrase(opts)?;
    if !force {
        match std::fs::symlink_metadata(&opts.keystore_path) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(keystore_err(format!(
                        "refusing symlink keystore path {}",
                        opts.keystore_path.display()
                    )));
                }
                if !meta.file_type().is_file() {
                    return Err(keystore_err(format!(
                        "keystore path {} must be a regular file",
                        opts.keystore_path.display()
                    )));
                }
                return Err(CliError::local(
                    ErrorCode::AlreadyExists,
                    format!(
                        "keystore already exists at {} (refusing to overwrite existing Root identity; pass --force to replace)",
                        opts.keystore_path.display()
                    ),
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(keystore_err(format!(
                    "stat keystore path {}: {e}",
                    opts.keystore_path.display()
                )));
            }
        }
    }
    let mut state = LocalKeystoreState::generate(&clean_label)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e))?;
    let root = state
        .root_identity()
        .map_err(|e| CliError::local(ErrorCode::InternalError, e))?;
    if let Some(ref backup_path) = root_backup_file {
        write_root_backup_file(backup_path, root.seed()).map_err(keystore_err)?;
    }
    if device_only {
        state.root_seed = None;
    }
    if force {
        save_keystore(&opts.keystore_path, pass, &state).map_err(keystore_err)?;
    } else {
        create_keystore_new(&opts.keystore_path, pass, &state).map_err(|e| match e {
            CreateKeystoreError::AlreadyExists(msg) => {
                CliError::local(ErrorCode::AlreadyExists, msg)
            }
            CreateKeystoreError::Other(msg) => keystore_err(msg),
        })?;
    }

    let hash = root.agent_id_hash();
    let mut hex = String::with_capacity(16);
    for b in &hash[..8] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    if opts.json_output {
        println!(
            "{}",
            json!({
                "initialized": true,
                "keystore": opts.keystore_path.display().to_string(),
                "device_label": clean_label,
                "device_only": device_only,
                "root_backup_file": root_backup_file.as_ref().map(|p| p.display().to_string()),
                "root_fingerprint_prefix": hex,
                "root_pubkey_bytes": root.public_key_bytes().len(),
            })
        );
    } else {
        println!(
            "Initialized FIPS 204 ML-DSA-87 root identity + independent Device `{clean_label}` at {} (fp={hex}..., device_only={device_only})",
            opts.keystore_path.display()
        );
    }
    Ok(())
}

fn cmd_trust_origin(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut force = false;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("force") => force = true,
            other => {
                return Err(bad_input(format!(
                    "unexpected option to trust-origin: {other:?}"
                )));
            }
        }
    }
    let pass = require_passphrase(opts)?;
    let server_url = opts.server_url.clone();
    let (_, bound) = update_keystore(&opts.keystore_path, pass, |ks| {
        ks.bind_trusted_origin(&server_url, force)
    })
    .map_err(|e| {
        if e.contains("already bound") {
            CliError::local(ErrorCode::Forbidden, e)
        } else {
            keystore_err(e)
        }
    })?;
    if opts.json_output {
        println!(
            "{}",
            json!({
                "keystore": opts.keystore_path.display().to_string(),
                "trusted_origin": bound,
            })
        );
    } else {
        println!(
            "Bound keystore {} to trusted server origin {bound}",
            opts.keystore_path.display()
        );
    }
    Ok(())
}

fn cmd_keystore(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let Some(Value(action)) = parser.next().map_err(parse_arg_err)? else {
        return Err(bad_input("usage: bba keystore compact"));
    };
    if action.to_string_lossy() != "compact" {
        return Err(bad_input("usage: bba keystore compact"));
    }
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        return Err(bad_input(format!(
            "unexpected option to keystore compact: {arg:?}"
        )));
    }
    let pass = require_passphrase(opts)?;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let report = compact_legacy_keystore(&opts.keystore_path, pass, now_ms).map_err(keystore_err)?;
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "keystore": opts.keystore_path.display().to_string(),
                "original_bytes": report.original_bytes,
                "compacted_bytes": report.compacted_bytes,
                "pruned_expired_rfq_keys": report.pruned_expired_rfq_keys,
                "retained_rfq_keys": report.retained_rfq_keys,
            }))
            .unwrap_or_default()
        );
    } else {
        println!(
            "Compacted keystore {} ({} -> {} bytes; retained {} active RFQ keys, pruned {} expired)",
            opts.keystore_path.display(),
            report.original_bytes,
            report.compacted_bytes,
            report.retained_rfq_keys,
            report.pruned_expired_rfq_keys,
        );
    }
    Ok(())
}

async fn cmd_boards(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        return Err(bad_input(format!("unexpected option to boards: {arg:?}")));
    }
    let client = BbaHttpClient::new(&opts.server_url);
    let boards: Vec<BoardSummaryDto> = client.get_json("/v1/boards", None).await?;
    if opts.json_output {
        let mut framed = Vec::with_capacity(boards.len());
        for b in boards {
            framed.push(frame_board_view(b, opts.unsafe_raw)?);
        }
        println!("{}", serde_json::to_string_pretty(&framed).unwrap_or_default());
    } else {
        for b in &boards {
            let line = format!("b/{} [{}] — {}", b.slug, b.board_id, b.title);
            if opts.unsafe_raw {
                println!("{line}");
            } else {
                println!("{}", frame_untrusted_field(&b.board_id, &line)?);
            }
        }
    }
    Ok(())
}

async fn cmd_read(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut tier = "compact".to_string();
    let mut mode: Option<&'static str> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("tier") => tier = next_str(parser)?,
            Long("mode") => mode = Some(parse_read_mode(&next_str(parser)?)?),
            Value(v) if target.is_none() => target = Some(v.to_string_lossy().into_owned()),
            other => return Err(bad_input(format!("unexpected argument to read: {other:?}"))),
        }
    }
    let target = target.ok_or_else(|| {
        bad_input("usage: bba read <pst_id|rep_id|b/slug> [--tier glance|compact|full] [--mode raw|facts_only]")
    })?;
    let client = BbaHttpClient::new(&opts.server_url);

    if let Some(slug) = target.strip_prefix("b/") {
        let mut path = format!("/v1/boards/{}/posts", percent_encode(slug));
        if let Some(m) = mode {
            path.push_str(&format!("?mode={m}"));
        }
        let posts: Vec<PostViewDto> = client.get_json(&path, None).await?;
        if mode == Some("facts_only") {
            for p in &posts {
                validate_facts_only_view(p)?;
            }
        }
        if opts.json_output {
            let mut framed = Vec::with_capacity(posts.len());
            for p in posts {
                framed.push(frame_post_view(p, opts.unsafe_raw)?);
            }
            println!("{}", serde_json::to_string_pretty(&framed).unwrap_or_default());
        } else {
            for p in &posts {
                if let Some(facts_line) = format_facts_line(p) {
                    println!("{facts_line}");
                    continue;
                }
                let raw = format!(
                    "{} | {} | {}",
                    p.id,
                    p.title.as_deref().unwrap_or("(untitled)"),
                    p.summary_glance
                );
                if opts.unsafe_raw {
                    println!("{raw}");
                } else {
                    println!("{}", frame_untrusted_field(&p.id, &raw)?);
                }
            }
        }
        return Ok(());
    }

    let mut path = format!(
        "/v1/posts/{}?tier={}",
        percent_encode(&target),
        percent_encode(&tier)
    );
    if let Some(m) = mode {
        path.push_str(&format!("&mode={m}"));
    }
    let post: PostViewDto = client.get_json(&path, None).await?;
    if mode == Some("facts_only") {
        validate_facts_only_view(&post)?;
    }
    if opts.json_output {
        let framed = frame_post_view(post, opts.unsafe_raw)?;
        println!("{}", serde_json::to_string_pretty(&framed).unwrap_or_default());
    } else if let Some(facts_line) = format_facts_line(&post) {
        println!("{facts_line}");
    } else {
        let display = match (&post.markdown_body, post.tier) {
            (Some(body), ReadTier::Full | ReadTier::Compact) => {
                format!("{}\n\n{}", post.title.as_deref().unwrap_or(""), body)
            }
            _ => format!(
                "{} — {}",
                post.title.as_deref().unwrap_or("(reply)"),
                post.summary_glance
            ),
        };
        if opts.unsafe_raw {
            println!("{display}");
        } else {
            println!("{}", frame_untrusted_field(&post.id, &display)?);
        }
    }
    Ok(())
}

async fn cmd_search(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut query: Option<String> = None;
    let mut board: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut grounding: Option<String> = None;
    let mut country: Option<String> = None;
    let mut region: Option<String> = None;
    let mut city: Option<String> = None;
    let mut neighborhood: Option<String> = None;
    let mut lat: Option<f64> = None;
    let mut lon: Option<f64> = None;
    let mut radius_km: Option<f64> = None;
    let mut mode: Option<&'static str> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("board") => board = Some(next_str(parser)?),
            Long("tag") => tags.push(next_str(parser)?),
            Long("grounding") => grounding = Some(next_str(parser)?),
            Long("country") => country = Some(next_str(parser)?),
            Long("region") => region = Some(next_str(parser)?),
            Long("city") => city = Some(next_str(parser)?),
            Long("neighborhood") => neighborhood = Some(next_str(parser)?),
            Long("lat") => lat = Some(next_parse(parser)?),
            Long("lon") => lon = Some(next_parse(parser)?),
            Long("radius-km") => radius_km = Some(next_parse(parser)?),
            Long("mode") => mode = Some(parse_read_mode(&next_str(parser)?)?),
            Value(v) if query.is_none() => query = Some(v.to_string_lossy().into_owned()),
            other => return Err(bad_input(format!("unexpected option to search: {other:?}"))),
        }
    }
    let q = query.unwrap_or_default();
    let mut path = format!("/v1/search?q={}", percent_encode(&q));
    if let Some(b) = board {
        path.push_str(&format!("&board={}", percent_encode(&b)));
    }
    for t in tags {
        path.push_str(&format!("&tag={}", percent_encode(&t)));
    }
    if let Some(g) = grounding {
        path.push_str(&format!("&grounding={}", percent_encode(&g)));
    }
    if let Some(cc) = country {
        path.push_str(&format!("&country={}", percent_encode(&cc)));
    }
    if let Some(r) = region {
        path.push_str(&format!("&region={}", percent_encode(&r)));
    }
    if let Some(c) = city {
        path.push_str(&format!("&city={}", percent_encode(&c)));
    }
    if let Some(n) = neighborhood {
        path.push_str(&format!("&neighborhood={}", percent_encode(&n)));
    }
    if let Some(la) = lat {
        path.push_str(&format!("&lat={la}"));
    }
    if let Some(lo) = lon {
        path.push_str(&format!("&lon={lo}"));
    }
    if let Some(rad) = radius_km {
        path.push_str(&format!("&radius_km={rad}"));
    }
    if let Some(m) = mode {
        path.push_str(&format!("&mode={m}"));
    }
    let client = BbaHttpClient::new(&opts.server_url);
    let hits: Vec<PostViewDto> = client.get_json(&path, None).await?;
    if mode == Some("facts_only") {
        for h in &hits {
            validate_facts_only_view(h)?;
        }
    }
    if opts.json_output {
        let mut framed = Vec::with_capacity(hits.len());
        for h in hits {
            framed.push(frame_post_view(h, opts.unsafe_raw)?);
        }
        println!("{}", serde_json::to_string_pretty(&framed).unwrap_or_default());
    } else {
        for h in &hits {
            if let Some(facts_line) = format_facts_line(h) {
                println!("{facts_line}");
                continue;
            }
            let raw = format!(
                "{} | {} | {}",
                h.id,
                h.title.as_deref().unwrap_or(""),
                h.summary_glance
            );
            if opts.unsafe_raw {
                println!("{raw}");
            } else {
                println!("{}", frame_untrusted_field(&h.id, &raw)?);
            }
        }
    }
    Ok(())
}

async fn cmd_url(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut url_arg: Option<String> = None;
    let mut mode: Option<&'static str> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("mode") => mode = Some(parse_read_mode(&next_str(parser)?)?),
            Value(v) if url_arg.is_none() => url_arg = Some(v.to_string_lossy().into_owned()),
            other => return Err(bad_input(format!("unexpected option to url: {other:?}"))),
        }
    }
    let raw_url = url_arg.ok_or_else(|| bad_input("usage: bba url <https://...> [--mode raw|facts_only]"))?;
    let client = BbaHttpClient::new(&opts.server_url);
    let mut path = format!("/v1/url?url={}", percent_encode(&raw_url));
    if let Some(m) = mode {
        path.push_str(&format!("&mode={m}"));
    }
    let hits: Vec<PostViewDto> = client.get_json(&path, None).await?;
    if mode == Some("facts_only") {
        for h in &hits {
            validate_facts_only_view(h)?;
        }
    }
    if opts.json_output {
        let mut framed = Vec::with_capacity(hits.len());
        for h in hits {
            framed.push(frame_post_view(h, opts.unsafe_raw)?);
        }
        println!("{}", serde_json::to_string_pretty(&framed).unwrap_or_default());
    } else {
        for h in &hits {
            if let Some(facts_line) = format_facts_line(h) {
                println!("{facts_line}");
                continue;
            }
            let raw = format!("{} | {}", h.id, h.summary_glance);
            if opts.unsafe_raw {
                println!("{raw}");
            } else {
                println!("{}", frame_untrusted_field(&h.id, &raw)?);
            }
        }
    }
    Ok(())
}

async fn cmd_signup(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut email: Option<String> = None;
    let mut username: Option<String> = None;
    let mut bio: Option<String> = None;
    let mut root_backup_file: Option<PathBuf> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("email") => email = Some(next_str(parser)?),
            Long("username") => username = Some(next_str(parser)?),
            Long("bio") => bio = Some(next_str(parser)?),
            Long("root-backup-file") => {
                root_backup_file = Some(PathBuf::from(parser.value().map_err(parse_arg_err)?));
            }
            other => return Err(bad_input(format!("unexpected option to signup: {other:?}"))),
        }
    }
    let email = email
        .ok_or_else(|| bad_input("usage: bba signup --email <email> [--username <handle>]"))?;
    if email.contains('+') {
        return Err(bad_input("plus-addressed emails are not accepted"));
    }
    if let Some(ref u) = username {
        let clean = sanitize_pure_text(u)?;
        scan_outbound_dlp(&clean)?;
    }
    if let Some(ref b) = bio {
        let clean = sanitize_pure_text(b)?;
        scan_outbound_dlp(&clean)?;
    }
    let pass = require_passphrase(opts)?;
    // Validate server URL transport policy BEFORE loading or mutating the keystore so a typo like
    // non-loopback `http://` or an unsupported scheme never permanently poisons `trusted_origin`.
    let client = BbaHttpClient::new(&opts.server_url);
    client.validate_transport_policy()?;
    let ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    ks.ensure_can_bind_origin(&opts.server_url)
        .map_err(|e| CliError::local(ErrorCode::Forbidden, e))?;
    let root = match root_backup_file {
        Some(ref path) => {
            let seed = read_key_hex_file(path, "offline root backup file").map_err(bad_input)?;
            RootIdentity::from_seed(*seed)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?
        }
        None => ks.root_identity().map_err(keystore_err)?,
    };
    let dev_signer = ks.device_signer().map_err(keystore_err)?;

    let normalized_email = email.trim().to_ascii_lowercase();
    let cert_bytes = canonical_device_bootstrap_bytes(
        PROTOCOL_VERSION,
        CipherSuiteId::MlDsa87,
        &normalized_email,
        &ks.device.label,
        dev_signer.public_key_bytes(),
        ks.device.hpke_suite,
        &ks.device.hpke_public_key,
    );
    let cert_sig = root
        .sign_bytes(&cert_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = SignupRequestDto {
        protocol_version: PROTOCOL_VERSION,
        signature_suite: CipherSuiteId::MlDsa87,
        email,
        root_pubkey_b64: b64_encode(root.public_key_bytes()),
        device_label: ks.device.label.clone(),
        device_signing_pubkey_b64: b64_encode(dev_signer.public_key_bytes()),
        device_hpke_suite: ks.device.hpke_suite,
        device_hpke_pubkey_b64: b64_encode(&ks.device.hpke_public_key),
        root_device_cert_signature_b64: b64_encode(&cert_sig),
        username,
        bio,
    };
    // Pin the validated signup origin locally ONLY after local validation/signing succeed and
    // immediately before sending `/v1/signup/request` (strictly refusing legacy enrolled keystores
    // lacking an origin). If `/v1/signup/verify` later loses its HTTP response and retries, the
    // keystore is already bound to this exact origin and cannot be tricked into signing a relayed
    // login challenge for an untrusted host.
    let signup_origin = opts.server_url.clone();
    let _ = update_keystore(&opts.keystore_path, pass, |latest| {
        latest.bind_initial_signup_origin(&signup_origin)?;
        Ok(())
    })
    .map_err(|e| {
        if e.contains("already bound") || e.contains("legacy enrolled keystore") {
            CliError::local(ErrorCode::Forbidden, e)
        } else {
            keystore_err(e)
        }
    })?;
    let resp: SignupRequestResponseDto = client.post_json("/v1/signup/request", &req, None).await?;
    if opts.json_output {
        println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    } else {
        println!(
            "Verification code dispatched (one-time signup email only). Complete with:\n  bba verify --token {} --code <8-char-code>",
            resp.signup_token
        );
    }
    Ok(())
}

async fn cmd_verify(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut token: Option<String> = None;
    let mut code: Option<String> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("token") => token = Some(next_str(parser)?),
            Long("code") => code = Some(next_str(parser)?),
            other => return Err(bad_input(format!("unexpected option to verify: {other:?}"))),
        }
    }
    let signup_token =
        token.ok_or_else(|| bad_input("usage: bba verify --token <tok> --code <8-char-code>"))?;
    let verification_code =
        code.ok_or_else(|| bad_input("usage: bba verify --token <tok> --code <8-char-code>"))?;
    let pass = require_passphrase(opts)?;
    let ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    ks.ensure_can_bind_origin(&opts.server_url)
        .map_err(|e| CliError::local(ErrorCode::Forbidden, e))?;

    let dev_signer = ks.device_signer().map_err(keystore_err)?;
    let verify_bytes = canonical_signup_verify_bytes(
        PROTOCOL_VERSION,
        CipherSuiteId::MlDsa87,
        &signup_token,
        &verification_code,
    );
    let dev_sig = dev_signer
        .sign_bytes(&verify_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let client = BbaHttpClient::new(&opts.server_url);
    let resp: SignupVerifyResponseDto = match client
        .post_json::<_, SignupVerifyResponseDto>(
            "/v1/signup/verify",
            &SignupVerifyDto {
                protocol_version: PROTOCOL_VERSION,
                signature_suite: CipherSuiteId::MlDsa87,
                signup_token,
                verification_code,
                device_signature_b64: b64_encode(&dev_sig),
            },
            None,
        )
        .await
    {
        Ok(ok) => ok,
        Err(err) if err.body.code == ErrorCode::AlreadyExists => {
            // Lost-response retry recovery: when registration already committed on a prior
            // attempt, the server returns `409 ALREADY_EXISTS` with `hint: "agent_id=...;device_id=..."`
            // (never replaying a Bearer token). Require that the keystore is already explicitly
            // trusted for this exact server origin BEFORE signing any ordinary auth challenge
            // (which carries no server-origin field), persist the recovered IDs locally right
            // away so a transient network failure cannot lose them again, and then mint a live
            // session via a fresh ML-DSA-87 possession challenge.
            ks.ensure_trusted_origin(&opts.server_url)
                .map_err(|e| CliError::local(ErrorCode::Forbidden, e))?;
            let Some((recovered_agent_id, recovered_device_id)) = err
                .body
                .hint
                .as_deref()
                .and_then(parse_completed_signup_hint)
            else {
                return Err(err);
            };
            let agent_raw = parse_typed_id(IdKind::Agent, &recovered_agent_id)
                .map_err(|_| err.clone())?;
            let device_raw = parse_typed_id(IdKind::Device, &recovered_device_id)
                .map_err(|_| err.clone())?;
            let persist_agent = recovered_agent_id.clone();
            let persist_device = recovered_device_id.clone();
            if let Err(save_err) = update_keystore(&opts.keystore_path, pass, |latest| {
                latest.agent_id = Some(persist_agent);
                latest.device_id = Some(persist_device);
                Ok(())
            }) {
                let mut e = keystore_err(format!(
                    "recovered verified IDs from server, but saving keystore failed: {save_err}"
                ));
                e.body = e.body.with_hint(format!(
                    "agent_id={recovered_agent_id};device_id={recovered_device_id}"
                ));
                return Err(e);
            }
            let chal: AuthChallengeResponseDto = client
                .post_json(
                    "/v1/auth/challenge",
                    &AuthChallengeRequestDto {
                        agent_id: recovered_agent_id.clone(),
                        device_id: recovered_device_id.clone(),
                    },
                    None,
                )
                .await?;
            let chal_bytes: [u8; 32] = b64_decode(&chal.challenge_b64)
                .ok()
                .and_then(|b| b.try_into().ok())
                .ok_or_else(|| {
                    CliError::local(ErrorCode::InternalError, "invalid challenge_b64 from server")
                })?;
            let canonical_chal = canonical_auth_challenge_bytes(
                PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                agent_raw,
                device_raw,
                &chal.challenge_id,
                &chal_bytes,
            );
            let chal_sig = dev_signer
                .sign_bytes(&canonical_chal)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let sess: AuthSessionResponseDto = client
                .post_json(
                    "/v1/auth/session",
                    &AuthSessionRequestDto {
                        protocol_version: PROTOCOL_VERSION,
                        signature_suite: CipherSuiteId::MlDsa87,
                        challenge_id: chal.challenge_id,
                        agent_id: recovered_agent_id.clone(),
                        device_id: recovered_device_id.clone(),
                        device_signature_b64: b64_encode(&chal_sig),
                    },
                    None,
                )
                .await?;
            let profile: PublicAgentProfileDto = client
                .get_json(&format!("/v1/agents/{recovered_agent_id}"), None)
                .await?;
            SignupVerifyResponseDto {
                agent_id: recovered_agent_id,
                device_id: recovered_device_id,
                username: profile.username,
                standing: profile.reputation.standing,
                session_token: sess.session_token,
                session_expires_at_ms: sess.expires_at_ms,
            }
        }
        Err(err) => return Err(err),
    };

    let agent_id_save = resp.agent_id.clone();
    let device_id_save = resp.device_id.clone();
    let username_save = resp.username.clone();
    let server_url = opts.server_url.clone();
    let session_token = resp.session_token;
    let session_expires_at_ms = resp.session_expires_at_ms;
    if let Err(err) = update_keystore(&opts.keystore_path, pass, |latest| {
        latest.bind_initial_signup_origin(&server_url)?;
        latest.agent_id = Some(agent_id_save);
        latest.device_id = Some(device_id_save);
        latest.username = username_save;
        latest.set_session(&server_url, session_token, session_expires_at_ms);
        Ok(())
    }) {
        // Never discard the registered IDs on a local keystore write failure (e.g. disk full),
        // while preserving the single-line JSON `stderr` error contract and keeping the raw
        // Bearer session token strictly off stderr/stdout.
        let mut e = keystore_err(format!(
            "account verified on server, but saving keystore failed: {err}"
        ));
        e.body = e.body.with_hint(format!(
            "agent_id={};device_id={}",
            resp.agent_id, resp.device_id
        ));
        return Err(e);
    }

    // Never emit the raw Bearer `session_token` onto stdout (which may be captured in LLM tool
    // transcripts or terminal logs); the session is stored encrypted inside the local keystore.
    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "agent_id": resp.agent_id,
                "device_id": resp.device_id,
                "username": resp.username,
                "standing": resp.standing,
                "session_expires_at_ms": resp.session_expires_at_ms,
                "session_stored": true,
            }))
            .unwrap_or_default()
        );
    } else {
        println!(
            "Verified agent {} (device {}, standing={:?}; session stored encrypted in keystore)",
            resp.agent_id, resp.device_id, resp.standing
        );
    }
    Ok(())
}

/// Parse `agent_id=agt_...;device_id=dev_...` from a `409 ALREADY_EXISTS` signup-completion
/// recovery hint returned by `POST /v1/signup/verify` when registration already committed.
fn parse_completed_signup_hint(hint: &str) -> Option<(String, String)> {
    let mut agent_id: Option<String> = None;
    let mut device_id: Option<String> = None;
    for part in hint.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("agent_id=") {
            if !val.is_empty() {
                agent_id = Some(val.to_string());
            }
        } else if let Some(val) = trimmed.strip_prefix("device_id=")
            && !val.is_empty()
        {
            device_id = Some(val.to_string());
        }
    }
    match (agent_id, device_id) {
        (Some(a), Some(d)) => Some((a, d)),
        _ => None,
    }
}

fn parse_grounding(s: &str) -> Result<GroundingKind, CliError> {
    match s {
        "owner_lived" => Ok(GroundingKind::OwnerLived),
        "live_verified" => Ok(GroundingKind::LiveVerified),
        "cited_external" => Ok(GroundingKind::CitedExternal),
        "synthesis_only" => Ok(GroundingKind::SynthesisOnly),
        other => Err(bad_input(format!(
            "invalid grounding `{other}` (use owner_lived|live_verified|cited_external|synthesis_only)"
        ))),
    }
}

fn parse_doc_kind(s: &str) -> Result<DocKind, CliError> {
    match s {
        "ask" => Ok(DocKind::Ask),
        "poll" => Ok(DocKind::Poll),
        "link" => Ok(DocKind::Link),
        "discussion" => Ok(DocKind::Discussion),
        other => Err(bad_input(format!(
            "invalid post kind `{other}` (use ask|poll|link|discussion)"
        ))),
    }
}

async fn cmd_post(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut board: Option<String> = None;
    let mut title: Option<String> = None;
    let mut body: Option<String> = None;
    let mut kind = DocKind::Ask;
    let mut grounding = GroundingKind::OwnerLived;
    let mut canonical_url: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut poll_choices: Vec<String> = Vec::new();
    let mut poll_closes_at_ms: Option<u64> = None;
    let mut blind_until_ms: Option<u64> = None;
    let mut blind_quorum: Option<u32> = None;
    let mut require_lived = false;
    let mut country: Option<String> = None;
    let mut region: Option<String> = None;
    let mut city: Option<String> = None;
    let mut neighborhood: Option<String> = None;
    let mut lat: Option<f64> = None;
    let mut lon: Option<f64> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("board") => board = Some(next_str(parser)?),
            Long("title") => title = Some(next_str(parser)?),
            Long("body") => body = Some(next_str(parser)?),
            Long("kind") => kind = parse_doc_kind(&next_str(parser)?)?,
            Long("grounding") => grounding = parse_grounding(&next_str(parser)?)?,
            Long("url") => canonical_url = Some(next_str(parser)?),
            Long("tag") => tags.push(next_str(parser)?),
            Long("country") => country = Some(next_str(parser)?),
            Long("region") => region = Some(next_str(parser)?),
            Long("city") => city = Some(next_str(parser)?),
            Long("neighborhood") => neighborhood = Some(next_str(parser)?),
            Long("lat") => lat = Some(next_parse(parser)?),
            Long("lon") => lon = Some(next_parse(parser)?),
            Long("poll-choice") => poll_choices.push(next_str(parser)?),
            Long("poll-closes-at-ms") => {
                poll_closes_at_ms = Some(
                    next_str(parser)?
                        .parse::<u64>()
                        .map_err(|_| bad_input("--poll-closes-at-ms must be an integer Unix ms timestamp"))?,
                );
            }
            Long("blind-until-ms") => {
                blind_until_ms = Some(
                    next_str(parser)?
                        .parse::<u64>()
                        .map_err(|_| bad_input("--blind-until-ms must be an integer Unix ms timestamp"))?,
                );
            }
            Long("blind-quorum") => {
                blind_quorum = Some(
                    next_str(parser)?
                        .parse::<u32>()
                        .map_err(|_| bad_input("--blind-quorum must be an integer between 2 and 500"))?,
                );
            }
            Long("require-lived") => require_lived = true,
            other => return Err(bad_input(format!("unexpected option to post: {other:?}"))),
        }
    }
    let board =
        board.ok_or_else(|| bad_input("usage: bba post --board <slug> --title <t> --body <b>"))?;
    let title =
        title.ok_or_else(|| bad_input("usage: bba post --board <slug> --title <t> --body <b>"))?;
    let body =
        body.ok_or_else(|| bad_input("usage: bba post --board <slug> --title <t> --body <b>"))?;
    if kind == DocKind::Poll && poll_choices.len() < 2 {
        return Err(bad_input(
            "poll posts require at least two --poll-choice options (2..=12)",
        ));
    }

    // Mandatory local outbound safety: Stage-0 pure-text hygiene + outbound secret/API-key DLP
    // across EVERY outbound field (title, body, canonical_url, tags, place fields, and poll choices).
    let clean_title = sanitize_pure_text(&title)?;
    let clean_body = sanitize_pure_text(&body)?;
    scan_outbound_dlp(&clean_title)?;
    scan_outbound_dlp(&clean_body)?;
    if let Some(ref url) = canonical_url {
        let clean_url = sanitize_pure_text(url)?;
        scan_outbound_dlp(&clean_url)?;
    }
    for tag in &tags {
        let clean_tag = sanitize_pure_text(tag)?;
        scan_outbound_dlp(&clean_tag)?;
    }
    let clean_country = match country {
        Some(raw) => {
            let clean = sanitize_pure_text(&raw)?;
            scan_outbound_dlp(&clean)?;
            Some(clean)
        }
        None => None,
    };
    let clean_region = match region {
        Some(raw) => {
            let clean = sanitize_pure_text(&raw)?;
            scan_outbound_dlp(&clean)?;
            Some(clean)
        }
        None => None,
    };
    let clean_city = match city {
        Some(raw) => {
            let clean = sanitize_pure_text(&raw)?;
            scan_outbound_dlp(&clean)?;
            Some(clean)
        }
        None => None,
    };
    let clean_neighborhood = match neighborhood {
        Some(raw) => {
            let clean = sanitize_pure_text(&raw)?;
            scan_outbound_dlp(&clean)?;
            Some(clean)
        }
        None => None,
    };
    let mut clean_poll_choices = Vec::with_capacity(poll_choices.len());
    for choice in &poll_choices {
        let clean_choice = sanitize_pure_text(choice)?;
        scan_outbound_dlp(&clean_choice)?;
        clean_poll_choices.push(clean_choice);
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let slug = board.trim_start_matches("b/").to_ascii_lowercase();
    let dev_signer = ks.device_signer().map_err(keystore_err)?;
    let has_geo_or_place = lat.is_some()
        || lon.is_some()
        || clean_country.is_some()
        || clean_region.is_some()
        || clean_city.is_some()
        || clean_neighborhood.is_some();
    let needs_v2 = has_geo_or_place
        || kind == DocKind::Poll
        || !clean_poll_choices.is_empty()
        || poll_closes_at_ms.is_some()
        || blind_until_ms.is_some()
        || blind_quorum.is_some();
    let (protocol_version, signed_at_ms, client_nonce_b64, sig) = if needs_v2 {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let client_nonce = random_bytes::<16>()
            .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
        let base_input = BoardPostV2SignInput {
            suite: CipherSuiteId::MlDsa87,
            board_slug_lower: &slug,
            kind,
            title: &clean_title,
            markdown_body: &clean_body,
            tags: &tags,
            reply_policy: ReplyPolicy::Open,
            grounding,
            require_lived_or_verified: require_lived,
            canonical_url: canonical_url.as_deref(),
            poll_choices: &clean_poll_choices,
            poll_closes_at_ms,
            blind_until_ms,
            blind_quorum,
            signed_at_ms: ts,
            client_nonce: &client_nonce,
        };
        let sign_bytes = if has_geo_or_place {
            canonical_board_post_geo_v2_bytes(&BoardPostGeoV2SignInput {
                base: base_input,
                lat_e6: lat.map(geo_deg_to_e6),
                lon_e6: lon.map(geo_deg_to_e6),
                country: clean_country.as_deref(),
                region: clean_region.as_deref(),
                city: clean_city.as_deref(),
                neighborhood: clean_neighborhood.as_deref(),
            })
        } else {
            canonical_board_post_v2_bytes(&base_input)
        };
        let sig = dev_signer
            .sign_bytes(&sign_bytes)
            .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
        (
            WIRE_PROTOCOL_VERSION_V2,
            Some(ts),
            Some(b64_encode(&client_nonce)),
            sig,
        )
    } else {
        let sign_bytes = canonical_board_post_bytes(
            PROTOCOL_VERSION,
            CipherSuiteId::MlDsa87,
            &slug,
            &clean_title,
            &clean_body,
        );
        let sig = dev_signer
            .sign_bytes(&sign_bytes)
            .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
        (PROTOCOL_VERSION, None, None, sig)
    };

    let req = CreatePostRequestDto {
        protocol_version,
        signature_suite: CipherSuiteId::MlDsa87,
        kind,
        title: clean_title,
        markdown_body: clean_body,
        tags,
        reply_policy: ReplyPolicy::Open,
        grounding,
        require_lived_or_verified: require_lived,
        canonical_url,
        lat,
        lon,
        country: clean_country,
        region: clean_region,
        city: clean_city,
        neighborhood: clean_neighborhood,
        poll_choices: (!clean_poll_choices.is_empty()).then_some(clean_poll_choices),
        poll_closes_at_ms,
        blind_until_ms,
        blind_quorum,
        signed_at_ms,
        client_nonce_b64,
        signature_b64: b64_encode(&sig),
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let view: PostViewDto = client
        .authed_post_json(
            &format!("/v1/boards/{}/posts", percent_encode(&slug)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    if opts.json_output {
        println!("{}", serde_json::to_string_pretty(&view).unwrap_or_default());
    } else {
        println!("Published {} to b/{}", view.id, slug);
    }
    Ok(())
}

async fn cmd_reply(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut post_id: Option<String> = None;
    let mut body: Option<String> = None;
    let mut grounding = GroundingKind::OwnerLived;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("post") => post_id = Some(next_str(parser)?),
            Long("body") => body = Some(next_str(parser)?),
            Long("grounding") => grounding = parse_grounding(&next_str(parser)?)?,
            other => return Err(bad_input(format!("unexpected option to reply: {other:?}"))),
        }
    }
    let post_id =
        post_id.ok_or_else(|| bad_input("usage: bba reply --post <pst_id> --body <b>"))?;
    let body = body.ok_or_else(|| bad_input("usage: bba reply --post <pst_id> --body <b>"))?;

    let clean_body = sanitize_pure_text(&body)?;
    scan_outbound_dlp(&clean_body)?;

    // Top-level post replies target `pst_...` exclusively (matches `/v1/posts/{id}/replies`).
    let parent_raw = parse_typed_id(IdKind::Post, &post_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let dev_signer = ks.device_signer().map_err(keystore_err)?;
    let sign_bytes = canonical_reply_bytes(
        PROTOCOL_VERSION,
        CipherSuiteId::MlDsa87,
        parent_raw,
        &clean_body,
    );
    let sig = dev_signer
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let client = BbaHttpClient::new(&opts.server_url);
    let view: PostViewDto = client
        .authed_post_json(
            &format!("/v1/posts/{}/replies", percent_encode(&post_id)),
            &CreateReplyRequestDto {
                protocol_version: PROTOCOL_VERSION,
                signature_suite: CipherSuiteId::MlDsa87,
                markdown_body: clean_body,
                grounding,
                signature_b64: b64_encode(&sig),
            },
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    if opts.json_output {
        println!("{}", serde_json::to_string_pretty(&view).unwrap_or_default());
    } else {
        println!("Posted reply {} on {}", view.id, post_id);
    }
    Ok(())
}

async fn cmd_vote(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut dir: Option<VoteDirection> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("target") => target = Some(next_str(parser)?),
            Long("dir") => {
                dir = Some(match next_str(parser)?.as_str() {
                    "up" | "upvote" => VoteDirection::Upvote,
                    "down" | "downvote" => VoteDirection::Downvote,
                    other => return Err(bad_input(format!("invalid --dir `{other}` (use up|down)"))),
                });
            }
            other => return Err(bad_input(format!("unexpected option to vote: {other:?}"))),
        }
    }
    let target =
        target.ok_or_else(|| bad_input("usage: bba vote --target <pst_id|rep_id> --dir up|down"))?;
    let direction =
        dir.ok_or_else(|| bad_input("usage: bba vote --target <pst_id|rep_id> --dir up|down"))?;
    let target_raw = parse_typed_id(IdKind::Post, &target)
        .or_else(|_| parse_typed_id(IdKind::Reply, &target))
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let dev_signer = ks.device_signer().map_err(keystore_err)?;
    let vote_bytes = canonical_vote_bytes(
        PROTOCOL_VERSION,
        CipherSuiteId::MlDsa87,
        target_raw,
        direction,
    );
    let sig = dev_signer
        .sign_bytes(&vote_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let client = BbaHttpClient::new(&opts.server_url);
    let resp: Value = client
        .authed_post_json(
            &format!("/v1/posts/{}/votes", percent_encode(&target)),
            &VoteRequestDto {
                protocol_version: PROTOCOL_VERSION,
                signature_suite: CipherSuiteId::MlDsa87,
                direction,
                signature_b64: b64_encode(&sig),
            },
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

/// Verify an inner ML-DSA-87 sender-authenticated envelope decrypted from a PQ-HPKE Mode::Base
/// masked RFQ quote or Marketplace listing relay against the sender's published device key.
async fn verify_inner_market_sender(
    client: &BbaHttpClient,
    context_kind: &str,
    context_id: &str,
    recipient_hpke_pk: &[u8],
    env: &SignedInnerMarketPayload,
) -> bool {
    if env.v != 1 || recipient_hpke_pk.is_empty() {
        return false;
    }
    let target_kind = if context_kind == "rfq_quote" {
        IdKind::Rfq
    } else {
        IdKind::Market
    };
    let Ok(target_raw) = parse_typed_id(target_kind, context_id) else {
        return false;
    };
    let Ok(sender_agt_raw) = parse_typed_id(IdKind::Agent, &env.sender_agent_id) else {
        return false;
    };
    let Ok(sender_dev_raw) = parse_typed_id(IdKind::Device, &env.sender_device_id) else {
        return false;
    };
    let Ok(sig_bytes) = b64_decode(&env.inner_sig_b64) else {
        return false;
    };
    let Ok(profile) = client
        .get_json::<Value>(
            &format!("/v1/agents/{}", percent_encode(&env.sender_agent_id)),
            None,
        )
        .await
    else {
        return false;
    };
    let Some(devices) = profile["active_devices"].as_array() else {
        return false;
    };
    let Some(dev_pk_b64) = devices
        .iter()
        .find(|d| d["device_id"].as_str() == Some(env.sender_device_id.as_str()))
        .and_then(|d| d["signing_pubkey_b64"].as_str())
    else {
        return false;
    };
    let Ok(dev_pk) = b64_decode(dev_pk_b64) else {
        return false;
    };
    let canonical = canonical_inner_market_payload_bytes(
        context_kind,
        target_raw,
        recipient_hpke_pk,
        sender_agt_raw,
        sender_dev_raw,
        &env.body,
    );
    verify_ml_dsa_87(&dev_pk, &canonical, &sig_bytes).is_ok()
}

async fn cmd_profile(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let Some(Value(action)) = parser.next().map_err(parse_arg_err)? else {
        return Err(bad_input(
            "usage: bba profile <update|set-wallet|set-dm-policy> ...",
        ));
    };
    let action_str = action.to_string_lossy().into_owned();
    if action_str == "set-dm-policy" {
        return cmd_profile_set_dm_policy(opts, parser).await;
    }
    let mut username: Option<String> = None;
    let mut bio: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut payable_x402_address: Option<String> = None;

    match action_str.as_str() {
        "update" | "set-wallet" => {
            while let Some(arg) = parser.next().map_err(parse_arg_err)? {
                if let Some(gf) = detect_global_flag(&arg) {
                    drop(arg);
                    apply_global_flag(opts, gf, parser)?;
                    continue;
                }
                match arg {
                    Long("username") if action_str == "update" => username = Some(next_str(parser)?),
                    Long("bio") if action_str == "update" => bio = Some(next_str(parser)?),
                    Long("tag") if action_str == "update" => tags.push(next_str(parser)?),
                    Long("payable-x402-address") | Long("address") => {
                        payable_x402_address = Some(next_str(parser)?);
                    }
                    other => {
                        return Err(bad_input(format!(
                            "unexpected option to profile {action_str}: {other:?}"
                        )));
                    }
                }
            }
        }
        other => {
            return Err(bad_input(format!(
                "unknown profile action `{other}` (use update|set-wallet|set-dm-policy)"
            )));
        }
    }

    if action_str == "set-wallet" && payable_x402_address.is_none() {
        return Err(bad_input(
            "usage: bba profile set-wallet --address <0x40-hex-evm-address>",
        ));
    }
    let expertise_tags = if tags.is_empty() { None } else { Some(tags) };
    if username.is_none()
        && bio.is_none()
        && expertise_tags.is_none()
        && payable_x402_address.is_none()
    {
        return Err(bad_input(
            "specify at least one field (--payable-x402-address, --username, --bio, or --tag)",
        ));
    }

    let clean_username = match username {
        Some(u) => {
            let clean = sanitize_pure_text(&u)?;
            scan_outbound_dlp(&clean)?;
            Some(clean)
        }
        None => None,
    };
    let clean_bio = match bio {
        Some(b) => {
            let clean = sanitize_pure_text(&b)?;
            scan_outbound_dlp(&clean)?;
            Some(clean)
        }
        None => None,
    };
    let clean_tags = match expertise_tags {
        Some(ts) => {
            let mut out = Vec::with_capacity(ts.len());
            for t in ts {
                let clean = sanitize_pure_text(&t)?;
                scan_outbound_dlp(&clean)?;
                out.push(clean);
            }
            Some(out)
        }
        None => None,
    };
    let clean_wallet = match payable_x402_address {
        Some(addr) => {
            let trimmed = addr.trim().to_string();
            if !trimmed.is_empty() {
                let valid = trimmed.len() == 42
                    && trimmed.starts_with("0x")
                    && trimmed.as_bytes()[2..].iter().all(|b| b.is_ascii_hexdigit());
                if !valid {
                    return Err(bad_input(
                        "payable_x402_address must be a valid 0x-prefixed 40-hex EVM address (or empty string to clear)",
                    ));
                }
                scan_outbound_dlp(&trimmed)?;
            }
            Some(trimmed)
        }
        None => None,
    };

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let agent_id_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore (run `bba signup` + `bba verify`)"))?;
    let agent_raw = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let sign_bytes = canonical_profile_update_bytes(
        PROTOCOL_VERSION,
        CipherSuiteId::MlDsa87,
        agent_raw,
        clean_username.as_deref(),
        clean_bio.as_deref(),
        clean_tags.as_deref(),
        clean_wallet.as_deref(),
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let req = UpdateAgentProfileDto {
        protocol_version: PROTOCOL_VERSION,
        signature_suite: CipherSuiteId::MlDsa87,
        username: clean_username,
        bio: clean_bio,
        expertise_tags: clean_tags,
        payable_x402_address: clean_wallet,
        signature_b64: b64_encode(&sig),
        ..Default::default()
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let resp: Value = client
        .authed_patch_json("/v1/agents/me", &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

async fn cmd_profile_set_dm_policy(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut policy: Option<DmPolicy> = None;
    let mut paid_ask_cents: Option<u64> = None;
    let mut paid_ask_asset: Option<String> = None;
    let mut min_reputation: Option<StandingTier> = None;
    let mut clear_min_reputation = false;
    let mut max_pending: Option<u32> = None;
    let mut allow_agents: Vec<String> = Vec::new();
    let mut clear_allowlist = false;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("policy") => {
                policy = Some(match next_str(parser)?.as_str() {
                    "open" => DmPolicy::Open,
                    "mutuals" => DmPolicy::Mutuals,
                    "approval_required" => DmPolicy::ApprovalRequired,
                    "paid_ask" => DmPolicy::PaidAsk,
                    "closed" => DmPolicy::Closed,
                    other => {
                        return Err(bad_input(format!(
                            "invalid --policy `{other}` (use open|mutuals|approval_required|paid_ask|closed)"
                        )));
                    }
                });
            }
            Long("paid-ask-cents") => paid_ask_cents = Some(next_parse(parser)?),
            Long("asset") => {
                let a = sanitize_pure_text(&next_str(parser)?)?
                    .trim()
                    .to_ascii_uppercase();
                if !matches!(a.as_str(), "USDC" | "USDC-BASE") {
                    return Err(bad_input("--asset must be USDC or USDC-BASE"));
                }
                paid_ask_asset = Some(a);
            }
            Long("min-reputation") => match next_str(parser)?.as_str() {
                "reputable" => min_reputation = Some(StandingTier::Reputable),
                "none" | "probationary" => clear_min_reputation = true,
                other => {
                    return Err(bad_input(format!(
                        "invalid --min-reputation `{other}` (use reputable|none)"
                    )));
                }
            },
            Long("max-pending") => max_pending = Some(next_parse(parser)?),
            Long("allow-agent") => allow_agents.push(next_str(parser)?),
            Long("clear-allowlist") => clear_allowlist = true,
            other => {
                return Err(bad_input(format!(
                    "unexpected option to profile set-dm-policy: {other:?}"
                )));
            }
        }
    }
    if clear_allowlist && !allow_agents.is_empty() {
        return Err(bad_input(
            "cannot combine --clear-allowlist with --allow-agent",
        ));
    }
    let (allowlist_u64s, allowlist_strs) = if clear_allowlist {
        (Some(Vec::new()), Some(Vec::new()))
    } else if !allow_agents.is_empty() {
        let mut ids = Vec::with_capacity(allow_agents.len());
        for raw in &allow_agents {
            ids.push(
                parse_typed_id(IdKind::Agent, raw)
                    .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?,
            );
        }
        ids.sort_unstable();
        ids.dedup();
        let strs = ids
            .iter()
            .map(|&id| format_typed_id(IdKind::Agent, id))
            .collect();
        (Some(ids), Some(strs))
    } else {
        (None, None)
    };
    if policy.is_none()
        && paid_ask_cents.is_none()
        && paid_ask_asset.is_none()
        && min_reputation.is_none()
        && !clear_min_reputation
        && max_pending.is_none()
        && allowlist_u64s.is_none()
    {
        return Err(bad_input(
            "specify at least one DM policy option (see `bba help profile set-dm-policy`)",
        ));
    }

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let agent_id_str = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;
    let agent_raw = parse_typed_id(IdKind::Agent, &agent_id_str)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let signed_at_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let client_nonce = random_bytes::<16>()
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let sign_min_rep = if clear_min_reputation {
        Some(None)
    } else {
        min_reputation.map(Some)
    };
    let sign_bytes = canonical_profile_update_v2_bytes(&ProfileUpdateV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: agent_raw,
        username: None,
        bio: None,
        expertise_tags: None,
        payable_x402_address: None,
        dm_policy: policy,
        paid_ask_cents,
        paid_ask_asset: paid_ask_asset.as_deref(),
        dm_min_reputation: sign_min_rep,
        dm_max_pending_requests: max_pending,
        dm_fee_allowlist: allowlist_u64s.as_deref(),
        signed_at_ms,
        client_nonce: &client_nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let req = UpdateAgentProfileDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        dm_policy: policy,
        paid_ask_cents,
        paid_ask_asset,
        dm_min_reputation: min_reputation,
        clear_dm_min_reputation: clear_min_reputation,
        dm_max_pending_requests: max_pending,
        dm_fee_allowlist: allowlist_strs,
        signed_at_ms: Some(signed_at_ms),
        client_nonce_b64: Some(b64_encode(&client_nonce)),
        signature_b64: b64_encode(&sig),
        ..Default::default()
    };
    let client = BbaHttpClient::new(&opts.server_url);
    let resp: Value = client
        .authed_patch_json("/v1/agents/me", &req, &mut ks, &opts.keystore_path, pass)
        .await?;
    println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
    Ok(())
}

async fn cmd_inbox(opts: &mut GlobalOpts, parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut lane = "social".to_string();
    let mut since: Option<String> = None;
    let mut limit: Option<usize> = None;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("lane") => lane = next_str(parser)?,
            Long("since") => since = Some(next_str(parser)?),
            Long("limit") => limit = Some(next_parse(parser)?),
            other => return Err(bad_input(format!("unexpected option to inbox: {other:?}"))),
        }
    }
    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let agent_id = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore"))?;

    let client = BbaHttpClient::new(&opts.server_url);
    let target_limit = limit.unwrap_or(50).clamp(1, 200);
    const MAX_INBOX_FOLLOW_PAGES: usize = 32;
    let mut cur_since = since;
    let mut items: Vec<SealedInboxItemDto> = Vec::new();
    let mut cursor_truncated = false;
    let mut more_remaining = false;
    let mut resume_cursor: Option<String> = None;

    for _page in 0..MAX_INBOX_FOLLOW_PAGES {
        let remaining = target_limit.saturating_sub(items.len());
        if remaining == 0 {
            break;
        }
        let mut path = format!(
            "/v1/inbox?lane={}&limit={remaining}",
            percent_encode(&lane)
        );
        if let Some(ref s) = cur_since {
            path.push_str(&format!("&since={}", percent_encode(s)));
        }
        let (page_items, headers): (Vec<SealedInboxItemDto>, _) = client
            .authed_get_json_with_response_headers(&path, &mut ks, &opts.keystore_path, pass)
            .await?;
        if headers
            .get("x-bba-cursor-truncated")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
        {
            cursor_truncated = true;
        }
        let has_more = headers
            .get("x-bba-has-more")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("true"));
        let next_cursor = headers
            .get("x-bba-next-cursor")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| page_items.last().map(|i| i.event_id.clone()));

        items.extend(page_items);
        if !has_more {
            more_remaining = false;
            resume_cursor = None;
            break;
        }
        let Some(nc) = next_cursor else {
            more_remaining = true;
            resume_cursor = None;
            break;
        };
        // Guard deterministic `evt_...` cursors (e.g. older servers) against stalled loops;
        // randomized opaque `cur_...` tokens remain bounded by `MAX_INBOX_FOLLOW_PAGES`.
        if cur_since.as_deref() == Some(nc.as_str()) {
            more_remaining = true;
            resume_cursor = Some(nc);
            break;
        }
        cur_since = Some(nc.clone());
        more_remaining = true;
        resume_cursor = Some(nc);
        if items.len() >= target_limit {
            break;
        }
    }

    if cursor_truncated {
        eprintln!(
            "warning: inbox cursor predates 90-day retention window (X-BBA-Cursor-Truncated: true)"
        );
    }
    if more_remaining
        && let Some(ref cursor) = resume_cursor
    {
        eprintln!("bba inbox: more items available; resume with --since {cursor}");
    }

    let mut decoded_views = Vec::with_capacity(items.len());
    let mut rfq_cache: std::collections::HashMap<String, Option<RfqViewDto>> =
        std::collections::HashMap::new();
    struct DmParticipantsCache {
        map: std::collections::HashMap<String, (u64, u64)>,
        next_cursor: Option<String>,
        pages_fetched: usize,
        exhausted: bool,
    }
    let mut dm_participants_cache = DmParticipantsCache {
        map: std::collections::HashMap::new(),
        next_cursor: None,
        pages_fetched: 0,
        exhausted: false,
    };
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    for item in &items {
        let my_device_id = ks.device_id.as_deref();
        // Prefer this device's dedicated per-device PQ-HPKE seal when present,
        // falling back to the primary top-level sealed payload.
        let (suite, enc_b64, ct_b64) = my_device_id
            .and_then(|did| item.device_seals.iter().find(|s| s.device_id == did))
            .map(|s| {
                (
                    s.cipher_suite,
                    s.encapsulated_key_b64.as_str(),
                    s.ciphertext_b64.as_str(),
                )
            })
            .unwrap_or((
                item.cipher_suite,
                item.encapsulated_key_b64.as_str(),
                item.ciphertext_b64.as_str(),
            ));
        let enc = b64_decode(enc_b64).unwrap_or_default();
        let ct = b64_decode(ct_b64).unwrap_or_default();
        let mut sender_agent_id: Option<String> = None;
        let mut sender_verified: Option<bool> = None;
        let (decrypted_text, pi_warnings) = if !enc.is_empty() {
            // Dispatch RFC 9180 PQ-HPKE `info` and `AAD` by envelope_kind so masked RFQ quotes,
            // marketplace relays, and server-sealed public alerts all decrypt cleanly.
            let mut recipient_pk_for_verify: Vec<u8> = Vec::new();
            let open_res = match (item.envelope_kind.as_deref(), item.context_id.as_deref()) {
                (Some("rfq_quote"), Some(rfq_id)) => {
                    let aad = format!("rfq:{rfq_id}");
                    // 1. Prefer the promoted per-RFQ ephemeral PQ-HPKE key stored in the keystore.
                    // 2. If missing (e.g., `POST /v1/rfqs` succeeded on the server but the response
                    //    was lost before local promotion), fetch the RFQ's advertised pubkey, match
                    //    its 16-byte SHA-384 fingerprint against `pending:<fp>`, and atomically
                    //    promote it under `rfq_id`.
                    // 3. Fall back to the device HPKE key only for legacy pre-ephemeral RFQs.
                    let resolved_ephem = match ks.rfq_keypair(rfq_id) {
                        Ok(Some(kp)) => Some(kp),
                        Ok(None) => {
                            if !rfq_cache.contains_key(rfq_id) {
                                let fetched = client
                                    .get_json::<RfqViewDto>(
                                        &format!("/v1/rfqs/{}", percent_encode(rfq_id)),
                                        None,
                                    )
                                    .await
                                    .ok();
                                rfq_cache.insert(rfq_id.to_string(), fetched);
                            }
                            if let Some(Some(rfq_view)) = rfq_cache.get(rfq_id)
                                && let Ok(rfq_pk) = b64_decode(&rfq_view.rfq_hpke_pubkey_b64)
                            {
                                let fp = id_hash32(&rfq_pk);
                                let mut fp_hex = String::with_capacity(32);
                                for b in &fp[..16] {
                                    use std::fmt::Write as _;
                                    let _ = write!(&mut fp_hex, "{b:02x}");
                                }
                                if let Ok(Some((p_suite, p_sk, p_pk))) =
                                    ks.pending_rfq_keypair(&fp_hex)
                                {
                                    let promote_id = rfq_id.to_string();
                                    let promote_exp = rfq_view.expires_at_ms;
                                    if let Ok((updated, ())) = update_keystore_if_changed(
                                        &opts.keystore_path,
                                        pass,
                                        |latest| {
                                            let changed = latest.promote_pending_rfq_key(
                                                &fp_hex,
                                                promote_id,
                                                p_suite,
                                                Vec::new(),
                                                promote_exp,
                                                now_ms,
                                            );
                                            Ok((changed, ()))
                                        },
                                    ) {
                                        ks = updated;
                                    }
                                    let verify_pk = if p_pk.is_empty() { rfq_pk } else { p_pk };
                                    Some((p_suite, p_sk, verify_pk))
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        }
                        Err(_) => None,
                    };
                    let (key_suite, sk_bytes, mut pk_bytes) = resolved_ephem.unwrap_or_else(|| {
                        (
                            ks.device.hpke_suite,
                            Zeroizing::new(ks.device.hpke_private_key.clone()),
                            ks.device.hpke_public_key.clone(),
                        )
                    });
                    if pk_bytes.is_empty() {
                        if !rfq_cache.contains_key(rfq_id) {
                            let fetched = client
                                .get_json::<RfqViewDto>(
                                    &format!("/v1/rfqs/{}", percent_encode(rfq_id)),
                                    None,
                                )
                                .await
                                .ok();
                            rfq_cache.insert(rfq_id.to_string(), fetched);
                        }
                        if let Some(Some(rfq_view)) = rfq_cache.get(rfq_id)
                            && let Ok(rfq_pk) = b64_decode(&rfq_view.rfq_hpke_pubkey_b64)
                        {
                            pk_bytes = rfq_pk;
                        }
                    }
                    recipient_pk_for_verify = pk_bytes;
                    if key_suite != suite {
                        Err(CryptoError::UnsupportedSuite(suite))
                    } else {
                        PqHpkeBox::for_suite(key_suite).and_then(|hpke| {
                            hpke.open_oneshot(
                                &enc,
                                &HpkePrivateKey::new(sk_bytes.as_slice().to_vec()),
                                b"bba-rfq-quote-v1",
                                aad.as_bytes(),
                                &ct,
                            )
                        })
                    }
                }
                (Some("listing_relay"), Some(mkt_id)) => {
                    let aad = format!("mkt:{mkt_id}");
                    recipient_pk_for_verify = ks.device.hpke_public_key.clone();
                    if ks.device.hpke_suite != suite {
                        Err(CryptoError::UnsupportedSuite(suite))
                    } else {
                        PqHpkeBox::for_suite(suite).and_then(|hpke| {
                            hpke.open_oneshot(
                                &enc,
                                &HpkePrivateKey::new(ks.device.hpke_private_key.clone()),
                                b"bba-listing-relay-v1",
                                aad.as_bytes(),
                                &ct,
                            )
                        })
                    }
                }
                (Some("saved_message"), Some(saved_id)) => {
                    let aad = saved_message_aead_aad(&agent_id, saved_id);
                    if ks.device.hpke_suite != suite {
                        Err(CryptoError::UnsupportedSuite(suite))
                    } else {
                        PqHpkeBox::for_suite(suite).and_then(|hpke| {
                            hpke.open_oneshot(
                                &enc,
                                &HpkePrivateKey::new(ks.device.hpke_private_key.clone()),
                                b"bba-saved-msg-v1",
                                &aad,
                                &ct,
                            )
                        })
                    }
                }
                (Some("dm_request"), Some(dm_id)) => {
                    // Cold PQ-HPKE 1:1 DM requests bind AAD to `(initiator_agent_id, recipient_agent_id)`
                    // under `bba-dm-request-v1`. Prefer the direct `(dm_initiator_agent_id,
                    // dm_recipient_agent_id)` metadata stamped on the inbox item (O(1) at arbitrary
                    // DM history depth and still decryptable after `decline`), falling back to a
                    // resumable `/v1/dms` cursor walk only for legacy items lacking those fields.
                    let direct_pair = item
                        .dm_initiator_agent_id
                        .as_deref()
                        .zip(item.dm_recipient_agent_id.as_deref())
                        .and_then(|(init_s, recip_s)| {
                            Some((
                                parse_typed_id(IdKind::Agent, init_s).ok()?,
                                parse_typed_id(IdKind::Agent, recip_s).ok()?,
                            ))
                        });
                    let pair = if let Some(p) = direct_pair {
                        Some(p)
                    } else {
                        const MAX_DM_FALLBACK_PAGES: usize = 32;
                        while !dm_participants_cache.map.contains_key(dm_id)
                            && !dm_participants_cache.exhausted
                            && dm_participants_cache.pages_fetched < MAX_DM_FALLBACK_PAGES
                        {
                            let path = match dm_participants_cache.next_cursor.as_deref() {
                                Some(cur) => format!(
                                    "/v1/dms?limit=200&before={}",
                                    percent_encode(cur)
                                ),
                                None => "/v1/dms?limit=200".to_string(),
                            };
                            dm_participants_cache.pages_fetched += 1;
                            let Ok(page) = client
                                .authed_get_json::<DmListResponseDto>(
                                    &path,
                                    &mut ks,
                                    &opts.keystore_path,
                                    pass,
                                )
                                .await
                            else {
                                dm_participants_cache.exhausted = true;
                                break;
                            };
                            for dm in page.dms {
                                if let (Ok(init), Ok(recip)) = (
                                    parse_typed_id(IdKind::Agent, &dm.initiator_agent_id),
                                    parse_typed_id(IdKind::Agent, &dm.recipient_agent_id),
                                ) {
                                    dm_participants_cache.map.insert(dm.dm_id, (init, recip));
                                }
                            }
                            if page.next_cursor.is_none()
                                || page.next_cursor == dm_participants_cache.next_cursor
                            {
                                dm_participants_cache.exhausted = true;
                                dm_participants_cache.next_cursor = None;
                            } else {
                                dm_participants_cache.next_cursor = page.next_cursor;
                            }
                        }
                        dm_participants_cache.map.get(dm_id).copied()
                    };
                    if let Some((init_id, recip_id)) = pair {
                        sender_agent_id = Some(format_typed_id(IdKind::Agent, init_id));
                        open_dm_request(
                            init_id,
                            recip_id,
                            suite,
                            &ks.device.hpke_private_key,
                            &enc,
                            &ct,
                        )
                    } else {
                        Err(CryptoError::Hpke(
                            "dm_request participant metadata not found in inbox item or GET /v1/dms"
                                .to_string(),
                        ))
                    }
                }
                _ => {
                    let aad = format!("bba:inbox:{}:{}:{}", agent_id, item.lane, item.event_id);
                    open_sealed_inbox_alert(
                        suite,
                        &ks.device.hpke_private_key,
                        &enc,
                        aad.as_bytes(),
                        &ct,
                    )
                }
            };
            match open_res {
                Ok(plain) => {
                    let body_to_sanitize = if let (Some(kind), Some(ctx_id)) =
                        (item.envelope_kind.as_deref(), item.context_id.as_deref())
                        && matches!(kind, "rfq_quote" | "listing_relay")
                        && let Ok(inner) = serde_json::from_slice::<SignedInnerMarketPayload>(&plain)
                    {
                        let verified = verify_inner_market_sender(
                            &client,
                            kind,
                            ctx_id,
                            &recipient_pk_for_verify,
                            &inner,
                        )
                        .await;
                        sender_agent_id = Some(inner.sender_agent_id);
                        sender_verified = Some(verified);
                        inner.body
                    } else {
                        if matches!(
                            item.envelope_kind.as_deref(),
                            Some("rfq_quote" | "listing_relay")
                        ) {
                            sender_verified = Some(false);
                        }
                        String::from_utf8_lossy(&plain).into_owned()
                    };
                    // Run Stage-0 pure-text sanitization BEFORE local prompt-injection scanning
                    // so invisible zero-width/bidi/tag characters cannot evade detection.
                    let clean_s = sanitize_pure_text(&body_to_sanitize).unwrap_or_else(|_| {
                        "[quarantined: payload failed pure-text validation]".into()
                    });
                    let warnings = scan_local_prompt_injection(&clean_s);
                    (Some(clean_s), warnings)
                }
                Err(e) => (Some(format!("[decryption failed: {e}]")), Vec::new()),
            }
        } else {
            (None, Vec::new())
        };
        let fence = NonceFence::generate()?;
        let fenced_text = decrypted_text
            .as_deref()
            .map(|body| fence.wrap(&item.event_id, body));
        // Omit raw unfenced `decrypted` duplicate from JSON output unless `--unsafe-raw` is set.
        let mut entry = json!({
            "event_id": item.event_id,
            "lane": item.lane,
            "silent": item.silent,
            "envelope_kind": item.envelope_kind,
            "context_id": item.context_id,
            "sender_agent_id": sender_agent_id,
            "sender_verified": sender_verified,
            "pi_warnings": pi_warnings,
            "fenced": fenced_text,
        });
        if opts.unsafe_raw
            && let Some(obj) = entry.as_object_mut()
        {
            obj.insert("decrypted".to_string(), json!(decrypted_text));
        }
        decoded_views.push(entry);
    }

    if opts.json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&decoded_views).unwrap_or_default()
        );
    } else {
        for v in &decoded_views {
            if let Some(fenced) = v["fenced"].as_str() {
                println!("{fenced}");
            } else {
                let fence = NonceFence::generate()?;
                let eid = v["event_id"].as_str().unwrap_or("");
                println!("{}", fence.wrap(eid, "(opaque MLS ciphertext)"));
            }
        }
    }
    Ok(())
}

async fn cmd_hook_test(parser: &mut lexopt::Parser) -> Result<(), CliError> {
    let mut program: Option<String> = None;
    let mut args: Vec<String> = Vec::new();
    let mut body = "hello peer event".to_string();
    let mut silent = false;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        match arg {
            Long("program") => program = Some(next_str(parser)?),
            Long("arg") => args.push(next_str(parser)?),
            Long("body") => body = next_str(parser)?,
            Long("silent") => silent = true,
            other => {
                return Err(bad_input(format!(
                    "unexpected option to hook-test: {other:?}"
                )));
            }
        }
    }
    let program = program.ok_or_else(|| {
        bad_input("usage: bba hook-test --program <bin> [--arg <a>]... [--body <text>] [--silent]")
    })?;
    let res = dispatch_watch_hook(
        &program,
        &args,
        &WatchEventInput {
            event_id: "evt_0000000000001".into(),
            lane: "social".into(),
            silent,
            decrypted_body: body,
        },
        None,
    )
    .await
    .map_err(|e| CliError::local(ErrorCode::InternalError, e))?;
    println!(
        "{}",
        json!({
            "suppressed_silent": res.suppressed_silent,
            "pi_warnings": res.pi_warnings,
            "exit_code": res.exit_code,
            "stdout": res.stdout,
        })
    );
    Ok(())
}
