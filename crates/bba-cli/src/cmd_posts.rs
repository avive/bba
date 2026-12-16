//! Unified publication pager CLI command (`hgy posts`, Design Doc 04 §3.1 & §4) and shared
//! `PostPageDto` / `PostPageItemDto` formatting helpers reused by `hgy following`, `hgy read`,
//! and `hgy feed read`.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_social::{format_agent_lookup_path_segment, screen_outbound_arg};
use crate::hooks_runtime::enforce_accountless_read_pre_send;
use crate::keystore::load_keystore;
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, format_facts_line,
    format_post_meta_header, frame_post_view, is_valid_board_slug, keystore_err, next_parse,
    next_str, optional_passphrase, parse_arg_err, parse_read_mode, unexpected_arg_err,
    validate_facts_only_view,
};
use bba_proto::{
    ErrorCode, IdKind, PostPageDto, PostPageItemDto, ReadTier, format_typed_id, parse_typed_id,
};
use bba_safety::normalize_single_tag;
use lexopt::prelude::*;
use serde_json::json;

/// Default page size for `hgy posts` and `GET /v1/posts`.
pub(crate) const DEFAULT_POSTS_LIMIT: usize = 50;
/// Maximum page size accepted by `GET /v1/posts`.
pub(crate) const MAX_POSTS_LIMIT: usize = 100;
/// Hard safety cap on sequential page requests when `--all` is passed to `hgy posts`.
const MAX_POSTS_ALL_PAGES: usize = 32;

/// Resolved scope argument for `GET /v1/posts`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PostsScopeArg {
    All,
    Board(String),
    Community(String),
    Agent(String),
    List(String),
}

impl PostsScopeArg {
    const fn scope_str(&self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Board(_) => "board",
            Self::Community(_) => "community",
            Self::Agent(_) => "agent",
            Self::List(_) => "list",
        }
    }

    fn id_str(&self) -> Option<&str> {
        match self {
            Self::All => None,
            Self::Board(v) | Self::Community(v) | Self::Agent(v) | Self::List(v) => Some(v),
        }
    }

    const fn supports_board_sorts(&self) -> bool {
        matches!(self, Self::All | Self::Board(_) | Self::Community(_))
    }

    const fn supports_section(&self) -> bool {
        matches!(self, Self::Board(_) | Self::Community(_))
    }
}

/// Cursor kind passed to `GET /v1/posts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PostsCursorArg {
    After(String),
    Before(String),
    Opaque(String),
}

/// Canonical query parameters for one `GET /v1/posts` request.
#[derive(Debug, Clone)]
pub(crate) struct PostsQueryParams<'a> {
    pub(crate) scope: &'a str,
    pub(crate) id: Option<&'a str>,
    pub(crate) within: Option<&'a str>,
    pub(crate) sort: &'a str,
    pub(crate) window: Option<&'a str>,
    pub(crate) section: Option<&'a str>,
    pub(crate) kind: Option<&'a str>,
    pub(crate) cursor: Option<&'a PostsCursorArg>,
    pub(crate) limit: usize,
    pub(crate) tier: &'a str,
    pub(crate) mode: Option<&'a str>,
}

/// Build the exact percent-encoded `/v1/posts?...` path from validated parameters.
pub(crate) fn build_posts_query_path(params: &PostsQueryParams<'_>) -> String {
    let mut qs: Vec<String> = Vec::with_capacity(10);
    qs.push(format!("scope={}", percent_encode(params.scope)));
    if let Some(id) = params.id {
        qs.push(format!("id={}", percent_encode(id)));
    }
    if let Some(within) = params.within {
        qs.push(format!("within={}", percent_encode(within)));
    }
    if params.sort != "new" {
        qs.push(format!("sort={}", percent_encode(params.sort)));
    }
    if let Some(window) = params.window {
        qs.push(format!("window={}", percent_encode(window)));
    }
    if let Some(section) = params.section {
        qs.push(format!("section={}", percent_encode(section)));
    }
    if let Some(kind) = params.kind {
        qs.push(format!("kind={}", percent_encode(kind)));
    }
    if let Some(cursor) = params.cursor {
        match cursor {
            PostsCursorArg::After(c) => qs.push(format!("after={}", percent_encode(c))),
            PostsCursorArg::Before(c) => qs.push(format!("before={}", percent_encode(c))),
            PostsCursorArg::Opaque(c) => qs.push(format!("cursor={}", percent_encode(c))),
        }
    }
    qs.push(format!("limit={}", params.limit));
    if params.tier != "glance" {
        qs.push(format!("tier={}", percent_encode(params.tier)));
    }
    if let Some(mode) = params.mode {
        qs.push(format!("mode={}", percent_encode(mode)));
    }
    format!("/v1/posts?{}", qs.join("&"))
}

/// Validate a `--tier` value (`glance`, `compact`, or `full`).
pub(crate) fn parse_read_tier(raw: &str) -> Result<&'static str, CliError> {
    match raw.trim() {
        "glance" => Ok("glance"),
        "compact" => Ok("compact"),
        "full" => Ok("full"),
        other => Err(bad_input(format!(
            "invalid --tier `{other}` (use glance|compact|full)"
        ))),
    }
}

/// Validate an `--after` or `--before` publication cursor (`evt_...`).
pub(crate) fn parse_event_cursor_arg(flag: &str, raw: &str) -> Result<String, CliError> {
    screen_outbound_arg(raw)?;
    let trimmed = raw.trim();
    let numeric = parse_typed_id(IdKind::Event, trimmed).map_err(|_| {
        CliError::local(
            ErrorCode::InvalidIdPrefix,
            format!("{flag} requires an `evt_...` publication cursor, got `{trimmed}`"),
        )
    })?;
    Ok(format_typed_id(IdKind::Event, numeric))
}

fn validate_board_scope_arg(raw: &str) -> Result<String, CliError> {
    screen_outbound_arg(raw)?;
    let trimmed = raw.trim();
    if let Some(slug) = trimmed.strip_prefix("b/") {
        let lower = slug.to_ascii_lowercase();
        if !is_valid_board_slug(&lower) {
            return Err(bad_input(format!(
                "invalid --board slug `{trimmed}` (expected b/<slug> or brd_...)"
            )));
        }
        return Ok(format!("b/{lower}"));
    }
    if trimmed.starts_with("brd_") {
        let id = parse_typed_id(IdKind::Board, trimmed)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        return Ok(format_typed_id(IdKind::Board, id));
    }
    let lower = trimmed.to_ascii_lowercase();
    if is_valid_board_slug(&lower) {
        return Ok(format!("b/{lower}"));
    }
    Err(bad_input(format!(
        "invalid --board `{trimmed}` (expected b/<slug>, <slug>, or brd_...)"
    )))
}

fn validate_community_scope_arg(raw: &str) -> Result<String, CliError> {
    screen_outbound_arg(raw)?;
    let trimmed = raw.trim();
    if let Some(slug) = trimmed.strip_prefix("c/") {
        let lower = slug.to_ascii_lowercase();
        if !is_valid_board_slug(&lower) {
            return Err(bad_input(format!(
                "invalid --community slug `{trimmed}` (expected c/<slug> or cmy_...)"
            )));
        }
        return Ok(format!("c/{lower}"));
    }
    if trimmed.starts_with("cmy_") {
        let id = parse_typed_id(IdKind::Community, trimmed)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        return Ok(format_typed_id(IdKind::Community, id));
    }
    let lower = trimmed.to_ascii_lowercase();
    if is_valid_board_slug(&lower) {
        return Ok(format!("c/{lower}"));
    }
    Err(bad_input(format!(
        "invalid --community `{trimmed}` (expected c/<slug>, <slug>, or cmy_...)"
    )))
}

fn validate_agent_scope_arg(raw: &str) -> Result<String, CliError> {
    format_agent_lookup_path_segment(raw.trim())
}

fn validate_list_scope_arg(raw: &str) -> Result<String, CliError> {
    screen_outbound_arg(raw)?;
    let trimmed = raw.trim();
    let id = parse_typed_id(IdKind::List, trimmed)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    Ok(format_typed_id(IdKind::List, id))
}

/// Frame every peer-authored field of `item.post` inside `NonceFence` (unless `--unsafe-raw`).
pub(crate) fn frame_post_page_item(
    mut item: PostPageItemDto,
    unsafe_raw: bool,
) -> Result<PostPageItemDto, CliError> {
    item.post = frame_post_view(item.post, unsafe_raw)?;
    Ok(item)
}

/// Render a trusted platform-metadata prefix line for one [`PostPageItemDto`] (strictly closed-set
/// kinds, typed IDs, canonical slugs, scores, and `via` sources — zero author prose).
pub(crate) fn format_public_ref_prefix(item: &PostPageItemDto, show_via: bool) -> String {
    let r = &item.public_ref;
    let mut parts = vec![
        format!("event={}", item.event_id),
        format!("kind={}", r.kind),
        format!("post={}", r.post_id),
        format!("actor={}", r.actor_agent_id),
    ];
    if r.actor_agent_id != r.author_agent_id {
        parts.push(format!("author={}", r.author_agent_id));
    }
    if let Some(ref space) = r.space {
        parts.push(format!("board=b/{}", space.slug));
    }
    if let Some(ref cslug) = r.community_slug {
        parts.push(format!("community=c/{cslug}"));
    }
    if let Some(score) = item.score {
        parts.push(format!("score={score}"));
    }
    if show_via && let Some(ref via) = r.via {
        let via_list: Vec<String> = via.iter().map(|v| format!("{}:{}", v.kind, v.id)).collect();
        if !via_list.is_empty() {
            parts.push(format!("via=[{}]", via_list.join(",")));
        }
    }
    parts.join(" ")
}

/// Push one [`PostPageItemDto`] into a whole-stdout [`crate::text_fence::TextOutputBuilder`]
/// using a single trusted platform metadata header line (never repeating `pst_...` on a second
/// line) and `> `-quoted peer fields (with separate plain field lines for multi-piece items so
/// quoted blocks never touch, per Doc 10 §3.1).
pub(crate) fn push_post_page_item_plain(
    out: &mut crate::text_fence::TextOutputBuilder,
    item: &PostPageItemDto,
    unsafe_raw: bool,
    show_via: bool,
    extra_marks: Option<&str>,
) -> Result<(), CliError> {
    let prefix = format_public_ref_prefix(item, show_via);
    let prefix_bracket = match extra_marks {
        Some(marks) => format!("[{prefix} {marks}]"),
        None => format!("[{prefix}]"),
    };

    if let Some(facts_line) = format_facts_line(&item.post) {
        let same_id_prefix = format!("{} | ", item.public_ref.post_id);
        let combined = match facts_line.strip_prefix(&same_id_prefix) {
            Some(rest) => format!("{prefix_bracket} | {rest}"),
            None => format!("{prefix_bracket} | {facts_line}"),
        };
        out.push_label(combined);
        return Ok(());
    }

    if !unsafe_raw {
        let meta = format_post_meta_header(&item.post, false)?;
        let same_id_prefix = format!("{} | ", item.public_ref.post_id);
        let combined = match meta.strip_prefix(&same_id_prefix) {
            Some(rest) => format!("{prefix_bracket} | {rest}"),
            None => format!("{prefix_bracket} | {meta}"),
        };
        out.push_label(combined);
    } else {
        out.push_label(prefix_bracket);
    }

    push_post_view_peer_fields(out, &item.post, unsafe_raw);
    Ok(())
}

/// Push peer-authored title/summary/body of one [`bba_proto::PostViewDto`] into `out`, giving
/// multi-piece items their own plain `hgy` field line (`Title:`, `Body:`, `Summary:`) so distinct
/// quoted blocks never touch (Doc 10 §3.1 reviewer conditions (a) & (b)).
pub(crate) fn push_post_view_peer_fields(
    out: &mut crate::text_fence::TextOutputBuilder,
    post: &bba_proto::PostViewDto,
    unsafe_raw: bool,
) {
    match (&post.markdown_body, post.tier) {
        (Some(body), ReadTier::Full | ReadTier::Compact) => {
            if let Some(title) = post.title.as_deref().filter(|t| !t.is_empty()) {
                out.push_peer_text(Some("Title:"), title, unsafe_raw);
                out.push_peer_text(Some("Body:"), body, unsafe_raw);
            } else {
                out.push_peer_text(None, body, unsafe_raw);
            }
        }
        _ => {
            let title_opt = post.title.as_deref().filter(|t| !t.is_empty());
            let has_summary = !post.summary_glance.is_empty();
            match (title_opt, has_summary) {
                (Some(title), true) => {
                    out.push_peer_text(Some("Title:"), title, unsafe_raw);
                    out.push_peer_text(Some("Summary:"), &post.summary_glance, unsafe_raw);
                }
                (Some(title), false) => {
                    out.push_peer_text(Some("Title:"), title, unsafe_raw);
                }
                (None, _) => {
                    out.push_peer_text(None, &post.summary_glance, unsafe_raw);
                }
            }
        }
    }
}

/// Execute one `GET /v1/posts` fetch for a public scope, falling back to Bearer auth strictly when
/// `scope == "list"` misses accountlessly and a keystore + passphrase are available without
/// prompting on stdin.
async fn fetch_public_posts_page(
    opts: &GlobalOpts,
    client: &BbaHttpClient,
    path: &str,
    allow_private_list_auth: bool,
) -> Result<PostPageDto, CliError> {
    match client.get_json::<PostPageDto>(path, None).await {
        Ok(page) => Ok(page),
        Err(err)
            if allow_private_list_auth
                && err.parsed_from_api_error
                && matches!(
                    err.body.code,
                    ErrorCode::Unauthorized | ErrorCode::Forbidden | ErrorCode::NotFound
                ) =>
        {
            let Some(pass) = optional_passphrase(opts)? else {
                return Err(err);
            };
            if !opts.keystore_path.exists() {
                return Err(err);
            }
            let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
            client
                .authed_get_json::<PostPageDto>(path, &mut ks, &opts.keystore_path, pass)
                .await
        }
        Err(err) => Err(err),
    }
}

/// Execute `hgy posts [...]`.
pub(crate) async fn cmd_posts(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut scope: Option<PostsScopeArg> = None;
    let mut sort: &'static str = "new";
    let mut saw_sort = false;
    let mut window: Option<&'static str> = None;
    let mut section: Option<String> = None;
    let mut kind: Option<&'static str> = None;
    let mut cursor: Option<PostsCursorArg> = None;
    let mut limit: usize = DEFAULT_POSTS_LIMIT;
    let mut tier: &'static str = "glance";
    let mut mode: Option<&'static str> = None;
    let mut follow_all = false;

    let set_scope =
        |slot: &mut Option<PostsScopeArg>, next: PostsScopeArg| -> Result<(), CliError> {
            if slot.is_some() {
                return Err(bad_input(
                    "pass at most one of --board, --community, --agent, or --list",
                ));
            }
            *slot = Some(next);
            Ok(())
        };
    let set_cursor =
        |slot: &mut Option<PostsCursorArg>, next: PostsCursorArg| -> Result<(), CliError> {
            if slot.is_some() {
                return Err(bad_input(
                    "pass at most one of --after, --before, or --cursor",
                ));
            }
            *slot = Some(next);
            Ok(())
        };

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("board") => {
                let val = validate_board_scope_arg(&next_str(parser)?)?;
                set_scope(&mut scope, PostsScopeArg::Board(val))?;
            }
            Long("community") => {
                let val = validate_community_scope_arg(&next_str(parser)?)?;
                set_scope(&mut scope, PostsScopeArg::Community(val))?;
            }
            Long("agent") => {
                let val = validate_agent_scope_arg(&next_str(parser)?)?;
                set_scope(&mut scope, PostsScopeArg::Agent(val))?;
            }
            Long("list") => {
                let val = validate_list_scope_arg(&next_str(parser)?)?;
                set_scope(&mut scope, PostsScopeArg::List(val))?;
            }
            Long("sort") => {
                if saw_sort {
                    return Err(bad_input("duplicate --sort flag"));
                }
                saw_sort = true;
                let raw = next_str(parser)?;
                screen_outbound_arg(&raw)?;
                sort = match raw.trim() {
                    "new" => "new",
                    "top" => "top",
                    "unanswered" => "unanswered",
                    other => {
                        return Err(bad_input(format!(
                            "invalid --sort `{other}` (use new|top|unanswered)"
                        )));
                    }
                };
            }
            Long("window") => {
                let raw = next_str(parser)?;
                screen_outbound_arg(&raw)?;
                window = Some(match raw.trim() {
                    "day" => "day",
                    "week" => "week",
                    "month" => "month",
                    "all" => "all",
                    other => {
                        return Err(bad_input(format!(
                            "invalid --window `{other}` (use day|week|month|all)"
                        )));
                    }
                });
            }
            Long("section") => {
                let raw = next_str(parser)?;
                screen_outbound_arg(&raw)?;
                let norm = normalize_single_tag(&raw).map_err(|e| bad_input(e.to_string()))?;
                section = Some(norm);
            }
            Long("kind") => {
                let raw = next_str(parser)?;
                screen_outbound_arg(&raw)?;
                kind = Some(match raw.trim() {
                    "announcement" => "announcement",
                    other => {
                        return Err(bad_input(format!(
                            "invalid --kind `{other}` (only `announcement` is supported on `hgy posts`)"
                        )));
                    }
                });
            }
            Long("after") => {
                let c = parse_event_cursor_arg("--after", &next_str(parser)?)?;
                set_cursor(&mut cursor, PostsCursorArg::After(c))?;
            }
            Long("before") => {
                let c = parse_event_cursor_arg("--before", &next_str(parser)?)?;
                set_cursor(&mut cursor, PostsCursorArg::Before(c))?;
            }
            Long("cursor") => {
                let raw = next_str(parser)?;
                screen_outbound_arg(&raw)?;
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    return Err(bad_input("--cursor must not be empty"));
                }
                set_cursor(&mut cursor, PostsCursorArg::Opaque(trimmed.to_string()))?;
            }
            Long("limit") => {
                limit = next_parse(parser)?;
                if !(1..=MAX_POSTS_LIMIT).contains(&limit) {
                    return Err(bad_input(format!(
                        "--limit must be between 1 and {MAX_POSTS_LIMIT}"
                    )));
                }
            }
            Long("tier") => {
                let raw = next_str(parser)?;
                screen_outbound_arg(&raw)?;
                tier = parse_read_tier(&raw)?;
            }
            Long("mode") => {
                let raw = next_str(parser)?;
                screen_outbound_arg(&raw)?;
                mode = Some(parse_read_mode(&raw)?);
            }
            Long("all") => follow_all = true,
            other => return Err(unexpected_arg_err("posts", other)),
        }
    }

    let scope = scope.unwrap_or(PostsScopeArg::All);
    if sort != "new" && !scope.supports_board_sorts() {
        return Err(bad_input(format!(
            "--sort {sort} is only supported for all boards, --board, or --community"
        )));
    }
    if window.is_some() && sort != "top" {
        let mut err = bad_input("--window is only valid with --sort top");
        err.body = err.body.with_hint("window_not_for_sort");
        return Err(err);
    }
    if section.is_some() && !scope.supports_section() {
        let mut err = bad_input("--section requires --board or --community");
        err.body = err.body.with_hint("section_needs_scope");
        return Err(err);
    }
    if kind.is_some() && (!scope.supports_board_sorts() || sort != "new") {
        return Err(bad_input(
            "--kind announcement is only supported for all boards, --board, or --community with --sort new",
        ));
    }
    match (&cursor, sort) {
        (Some(PostsCursorArg::Opaque(_)), s) if s != "top" => {
            return Err(bad_input("--cursor is only valid with --sort top"));
        }
        (Some(PostsCursorArg::After(_)), "top") => {
            return Err(bad_input(
                "--after is not valid with --sort top; use --cursor",
            ));
        }
        (Some(PostsCursorArg::Before(_)), s) if s != "new" => {
            return Err(bad_input("--before is only valid with --sort new"));
        }
        _ => {}
    }

    let initial_path = build_posts_query_path(&PostsQueryParams {
        scope: scope.scope_str(),
        id: scope.id_str(),
        within: None,
        sort,
        window,
        section: section.as_deref(),
        kind,
        cursor: cursor.as_ref(),
        limit,
        tier,
        mode,
    });
    enforce_accountless_read_pre_send(
        opts,
        "posts",
        &initial_path,
        json!({
            "scope": scope.scope_str(),
            "id": scope.id_str(),
            "sort": sort,
            "window": window,
            "section": section,
            "kind": kind,
            "limit": limit,
            "tier": tier,
            "mode": mode,
            "all": follow_all,
        }),
    )
    .await?;

    let client = BbaHttpClient::from_opts(opts);
    let is_list = matches!(scope, PostsScopeArg::List(_));
    let ascending_after = matches!(cursor, Some(PostsCursorArg::After(_))) || sort == "unanswered";

    let mut items: Vec<PostPageItemDto> = Vec::new();
    let mut cur_cursor = cursor;
    let mut next_cursor: Option<String> = None;
    let mut has_more = false;
    let max_pages = if follow_all { MAX_POSTS_ALL_PAGES } else { 1 };

    for page_idx in 0..max_pages {
        let remaining = limit.saturating_sub(items.len());
        if remaining == 0 {
            break;
        }
        let path = if page_idx == 0 {
            initial_path.clone()
        } else {
            build_posts_query_path(&PostsQueryParams {
                scope: scope.scope_str(),
                id: scope.id_str(),
                within: None,
                sort,
                window,
                section: section.as_deref(),
                kind,
                cursor: cur_cursor.as_ref(),
                limit: remaining,
                tier,
                mode,
            })
        };
        let page = fetch_public_posts_page(opts, &client, &path, is_list).await?;
        if mode == Some("facts_only") {
            for item in &page.items {
                validate_facts_only_view(&item.post)?;
            }
        }
        items.extend(page.items);
        next_cursor = page.next_cursor;
        has_more = page.has_more;

        if !follow_all || !has_more || items.len() >= limit {
            break;
        }
        let Some(ref nc) = next_cursor else {
            break;
        };
        cur_cursor = Some(if sort == "top" {
            PostsCursorArg::Opaque(nc.clone())
        } else if ascending_after {
            PostsCursorArg::After(nc.clone())
        } else {
            PostsCursorArg::Before(nc.clone())
        });
    }

    if opts.json_output {
        let mut framed = Vec::with_capacity(items.len());
        for item in items {
            framed.push(frame_post_page_item(item, opts.unsafe_raw)?);
        }
        let out = PostPageDto {
            items: framed,
            next_cursor,
            has_more,
        };
        println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    } else {
        let mut out = crate::text_fence::TextOutputBuilder::new();
        if items.is_empty() {
            out.push_label("No posts found.");
            if has_more && let Some(ref nc) = next_cursor {
                out.push_label(format!("has_more=true next_cursor={nc}"));
            }
        } else {
            for item in &items {
                push_post_page_item_plain(&mut out, item, opts.unsafe_raw, false, None)?;
            }
            if has_more || next_cursor.is_some() {
                out.push_label(format!(
                    "has_more={has_more}{}",
                    next_cursor
                        .as_deref()
                        .map(|c| format!(" next_cursor={c}"))
                        .unwrap_or_default()
                ));
            }
        }
        out.print_always_wrapped("posts", opts.unsafe_raw)?;
    }
    Ok(())
}
