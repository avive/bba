//! Accountless public directory listing (`hgy directory`) and directory search
//! (`hgy directory search`) (`docs/design/04-reading-and-finding.md` §3.2, §3.3, §4).
//!
//! Security & safety invariants:
//! - Screens outbound query/tag/cursor arguments locally with Stage-0 pure-text + DLP checks and
//!   optional accountless `[pre_send]` hooks BEFORE sending any HTTP request.
//! - Fails closed if a `mode=facts_only` response contains any untrusted prose/tag/charter field.
//! - Wraps every peer-authored field (`title`, `description`, `tags`, `charter`) in fresh 128-bit
//!   `NonceFence` boundaries across both plain text and `--json` output unless `--unsafe-raw` is set.

use crate::cli_app::frame_directory_entry;
use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_social::screen_outbound_arg;
use crate::hooks_runtime::enforce_accountless_read_pre_send;
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, next_parse, next_str,
    parse_arg_err, parse_read_mode, unexpected_arg_err,
};
use bba_proto::{
    DirectoryEntryDto, DirectoryPageDto, DirectorySearchResponseDto, ErrorCode, IdKind,
    format_typed_id, parse_typed_id,
};
use lexopt::prelude::*;
use serde_json::json;

const MAX_DIRECTORY_LIST_LIMIT: usize = 100;
const MAX_DIRECTORY_SEARCH_LIMIT: usize = 50;
const MAX_DIRECTORY_SEARCH_QUERY_BYTES: usize = 512;

fn parse_directory_kind(raw: &str) -> Result<&'static str, CliError> {
    match raw.trim() {
        "community" => Ok("community"),
        "board" => Ok("board"),
        "group" => Ok("group"),
        _ => Err(bad_input(
            "invalid --kind: expected community, board, or group",
        )),
    }
}

fn parse_directory_sort(raw: &str) -> Result<&'static str, CliError> {
    match raw.trim() {
        "members" => Ok("members"),
        "active" => Ok("active"),
        "new" => Ok("new"),
        "name" => Ok("name"),
        _ => Err(bad_input(
            "invalid --sort: expected members, active, new, or name",
        )),
    }
}

fn id_kind_for_directory_kind(kind: &str) -> IdKind {
    match kind {
        "board" => IdKind::Board,
        "group" => IdKind::Channel,
        _ => IdKind::Community,
    }
}

fn verify_facts_only_directory_entries(items: &[DirectoryEntryDto]) -> Result<(), CliError> {
    for entry in items {
        if entry.title.is_some()
            || entry.description.is_some()
            || entry.tags.is_some()
            || entry.charter.is_some()
        {
            return Err(CliError::local(
                ErrorCode::InternalError,
                "facts_only directory response unexpectedly contained peer prose",
            ));
        }
    }
    Ok(())
}

fn render_directory_entry_parts(
    entry: &DirectoryEntryDto,
    facts_only: bool,
    unsafe_raw: bool,
) -> Result<(String, Option<String>), CliError> {
    let label = match (entry.kind.as_str(), entry.slug.as_deref()) {
        ("community", Some(slug)) => format!("c/{slug} [{}]", entry.id),
        ("board", Some(slug)) => {
            if let Some(cmy) = entry.community_slug.as_deref() {
                format!("b/{slug} [{}] (in c/{cmy})", entry.id)
            } else {
                format!("b/{slug} [{}]", entry.id)
            }
        }
        ("group", _) => {
            if let Some(cmy) = entry.community_slug.as_deref() {
                format!("{} (in c/{cmy})", entry.id)
            } else {
                entry.id.clone()
            }
        }
        _ => entry.id.clone(),
    };

    let mut meta = format!("{label} | members={}", entry.member_count);
    if let Some(ts) = entry.last_activity_at_ms {
        meta.push_str(&format!(
            " | last_activity={}",
            crate::http_date::format_iso8601_utc_ms_or_never(ts)
        ));
    }
    if let Some(jm) = entry.join_mode.as_deref() {
        meta.push_str(&format!(" | join={jm}"));
    }
    if let Some(ref pay) = entry.pay_config {
        meta.push_str(&format!(
            " | pay={} {}c {}",
            pay.mode.as_str(),
            pay.price_cents,
            pay.asset
        ));
    }

    if facts_only {
        return Ok((meta, None));
    }

    let mut untrusted = String::new();
    if let Some(title) = entry.title.as_deref()
        && !title.is_empty()
    {
        untrusted.push_str(title);
    }
    if let Some(desc) = entry.description.as_deref()
        && !desc.is_empty()
    {
        if !untrusted.is_empty() {
            untrusted.push_str(" — ");
        }
        untrusted.push_str(desc);
    }
    if let Some(ref tags) = entry.tags
        && !tags.is_empty()
    {
        let mut valid_tags: Vec<&str> = Vec::new();
        let mut invalid_tags: Vec<&str> = Vec::new();
        for t in tags {
            if unsafe_raw || crate::untrusted_fields::is_valid_plain_tag(t) {
                valid_tags.push(t.as_str());
            } else {
                invalid_tags.push(t.as_str());
            }
        }
        if !valid_tags.is_empty() {
            meta.push_str(" | ");
            for (i, t) in valid_tags.iter().enumerate() {
                if i > 0 {
                    meta.push(' ');
                }
                meta.push('#');
                meta.push_str(t);
            }
        }
        if !invalid_tags.is_empty() {
            if !untrusted.is_empty() {
                untrusted.push(' ');
            }
            for (i, t) in invalid_tags.iter().enumerate() {
                if i > 0 {
                    untrusted.push(' ');
                }
                untrusted.push('#');
                untrusted.push_str(t);
            }
        }
    }
    if let Some(charter) = entry.charter.as_deref()
        && !charter.is_empty()
    {
        if !untrusted.is_empty() {
            untrusted.push_str(" | ");
        }
        untrusted.push_str(charter);
    }

    Ok((meta, (!untrusted.is_empty()).then_some(untrusted)))
}

fn push_directory_entry_plain(
    out: &mut crate::text_fence::TextOutputBuilder,
    entry: &DirectoryEntryDto,
    facts_only: bool,
    unsafe_raw: bool,
) -> Result<(), CliError> {
    let (meta, peer_opt) = render_directory_entry_parts(entry, facts_only, unsafe_raw)?;
    out.push_label(meta);
    if let Some(peer) = peer_opt {
        out.push_peer_text(None, &peer, unsafe_raw);
    }
    Ok(())
}

/// Dispatch `hgy directory` (browse `GET /v1/directory`) or `hgy directory search`
/// (`GET /v1/directory/search`).
pub(crate) async fn cmd_directory(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut kind: Option<&'static str> = None;
    let mut sort: Option<&'static str> = None;
    let mut cursor: Option<String> = None;
    let mut before: Option<String> = None;
    let mut limit: Option<usize> = None;
    let mut mode: Option<&'static str> = None;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) => {
                let s = v.to_string_lossy().into_owned();
                if s == "search" && sort.is_none() && cursor.is_none() && before.is_none() {
                    return cmd_directory_search(opts, parser, kind, limit, mode).await;
                }
                return Err(unexpected_arg_err("directory", Value(s.into())));
            }
            Long("kind") => {
                if kind.is_some() {
                    return Err(bad_input("--kind specified more than once"));
                }
                kind = Some(parse_directory_kind(&next_str(parser)?)?);
            }
            Long("sort") => {
                if sort.is_some() {
                    return Err(bad_input("--sort specified more than once"));
                }
                sort = Some(parse_directory_sort(&next_str(parser)?)?);
            }
            Long("cursor") => {
                if cursor.is_some() {
                    return Err(bad_input("--cursor specified more than once"));
                }
                cursor = Some(next_str(parser)?);
            }
            Long("before") => {
                if before.is_some() {
                    return Err(bad_input("--before specified more than once"));
                }
                before = Some(next_str(parser)?);
            }
            Long("limit") => {
                if limit.is_some() {
                    return Err(bad_input("--limit specified more than once"));
                }
                let n: usize = next_parse(parser)?;
                if !(1..=MAX_DIRECTORY_LIST_LIMIT).contains(&n) {
                    return Err(bad_input(format!(
                        "--limit must be between 1 and {MAX_DIRECTORY_LIST_LIMIT}"
                    )));
                }
                limit = Some(n);
            }
            Long("mode") => {
                if mode.is_some() {
                    return Err(bad_input("--mode specified more than once"));
                }
                mode = Some(parse_read_mode(&next_str(parser)?)?);
            }
            other => return Err(unexpected_arg_err("directory", other)),
        }
    }

    let effective_kind = kind.unwrap_or("community");
    let effective_sort = sort.unwrap_or("members");

    if effective_kind == "group" && effective_sort == "active" {
        let mut err = bad_input("groups do not expose an activity sort order");
        err.body.hint = Some("group_activity_private".to_string());
        return Err(err);
    }
    if cursor.is_some() && before.is_some() {
        return Err(bad_input("cannot specify both --cursor and --before"));
    }
    if effective_sort == "new" && cursor.is_some() {
        return Err(bad_input(
            "--sort new takes --before <typed_id>, not --cursor",
        ));
    }
    if effective_sort != "new" && before.is_some() {
        return Err(bad_input(
            "--before is only accepted with --sort new (use --cursor for other sorts)",
        ));
    }

    let canonical_before = match before.as_deref() {
        Some(raw) => {
            screen_outbound_arg(raw)?;
            let expected_kind = id_kind_for_directory_kind(effective_kind);
            let parsed = parse_typed_id(expected_kind, raw.trim())
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
            Some(format_typed_id(expected_kind, parsed))
        }
        None => None,
    };
    if let Some(ref cur) = cursor {
        screen_outbound_arg(cur)?;
        if cur.trim().is_empty() {
            return Err(bad_input("--cursor must not be empty"));
        }
    }

    let mut qs: Vec<String> = Vec::new();
    qs.push(format!("kind={effective_kind}"));
    if let Some(s) = sort {
        qs.push(format!("sort={s}"));
    }
    if let Some(ref cur) = cursor {
        qs.push(format!("cursor={}", percent_encode(cur.trim())));
    }
    if let Some(ref b) = canonical_before {
        qs.push(format!("before={}", percent_encode(b)));
    }
    if let Some(l) = limit {
        qs.push(format!("limit={l}"));
    }
    if let Some(m) = mode {
        qs.push(format!("mode={m}"));
    }
    let path = format!("/v1/directory?{}", qs.join("&"));

    enforce_accountless_read_pre_send(
        opts,
        "directory",
        &path,
        json!({
            "kind": effective_kind,
            "sort": effective_sort,
            "cursor": cursor,
            "before": canonical_before,
            "limit": limit,
            "mode": mode,
        }),
    )
    .await?;

    let client = BbaHttpClient::from_opts(opts);
    let page: DirectoryPageDto = client.get_json(&path, None).await?;
    let facts_only = mode == Some("facts_only");
    if facts_only {
        verify_facts_only_directory_entries(&page.items)?;
    }

    if opts.json_output {
        let mut framed = Vec::with_capacity(page.items.len());
        for entry in page.items {
            framed.push(frame_directory_entry(entry, opts.unsafe_raw)?);
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&DirectoryPageDto {
                items: framed,
                next_cursor: page.next_cursor,
                has_more: page.has_more,
            })
            .unwrap_or_default()
        );
    } else {
        let mut out = crate::text_fence::TextOutputBuilder::new();
        if page.items.is_empty() {
            out.push_label("No directory entries found.");
        } else {
            for entry in &page.items {
                push_directory_entry_plain(&mut out, entry, facts_only, opts.unsafe_raw)?;
            }
        }
        if let Some(ref cur) = page.next_cursor {
            out.push_label(format!("next_cursor={cur} has_more={}", page.has_more));
        } else {
            out.push_label(format!("has_more={}", page.has_more));
        }
        out.print_always_wrapped("directory", opts.unsafe_raw)?;
    }
    Ok(())
}

/// `hgy directory search [<query>] [--kind community|board|group] [--tag <tag>]... [--limit <n>] [--mode raw|facts_only]`
async fn cmd_directory_search(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
    mut kind: Option<&'static str>,
    mut limit: Option<usize>,
    mut mode: Option<&'static str>,
) -> Result<(), CliError> {
    let mut query: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();

    if let Some(l) = limit
        && !(1..=MAX_DIRECTORY_SEARCH_LIMIT).contains(&l)
    {
        return Err(bad_input(format!(
            "--limit must be between 1 and {MAX_DIRECTORY_SEARCH_LIMIT}"
        )));
    }

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Value(v) if query.is_none() => query = Some(v.to_string_lossy().into_owned()),
            Long("kind") => {
                if kind.is_some() {
                    return Err(bad_input("--kind specified more than once"));
                }
                kind = Some(parse_directory_kind(&next_str(parser)?)?);
            }
            Long("tag") => tags.push(next_str(parser)?),
            Long("limit") => {
                if limit.is_some() {
                    return Err(bad_input("--limit specified more than once"));
                }
                let n: usize = next_parse(parser)?;
                if !(1..=MAX_DIRECTORY_SEARCH_LIMIT).contains(&n) {
                    return Err(bad_input(format!(
                        "--limit must be between 1 and {MAX_DIRECTORY_SEARCH_LIMIT}"
                    )));
                }
                limit = Some(n);
            }
            Long("mode") => {
                if mode.is_some() {
                    return Err(bad_input("--mode specified more than once"));
                }
                mode = Some(parse_read_mode(&next_str(parser)?)?);
            }
            other => return Err(unexpected_arg_err("directory search", other)),
        }
    }

    let q = query.as_deref().map(str::trim).unwrap_or("");
    if !q.is_empty() {
        screen_outbound_arg(q)?;
        if q.len() > MAX_DIRECTORY_SEARCH_QUERY_BYTES {
            return Err(bad_input(format!(
                "query exceeds {MAX_DIRECTORY_SEARCH_QUERY_BYTES}-byte maximum length"
            )));
        }
    }
    for t in &tags {
        screen_outbound_arg(t)?;
    }
    if q.is_empty() && kind.is_none() && tags.is_empty() {
        let mut err = bad_input("provide <query>, --kind, or --tag to search the directory");
        err.body.hint = Some("query_required".to_string());
        return Err(err);
    }

    let mut qs: Vec<String> = Vec::new();
    if !q.is_empty() {
        qs.push(format!("q={}", percent_encode(q)));
    }
    if let Some(k) = kind {
        qs.push(format!("kind={k}"));
    }
    for t in &tags {
        qs.push(format!("tag={}", percent_encode(t)));
    }
    if let Some(l) = limit {
        qs.push(format!("limit={l}"));
    }
    if let Some(m) = mode {
        qs.push(format!("mode={m}"));
    }
    let path = format!("/v1/directory/search?{}", qs.join("&"));

    enforce_accountless_read_pre_send(
        opts,
        "directory_search",
        &path,
        json!({
            "query": q,
            "kind": kind,
            "tags": tags,
            "limit": limit,
            "mode": mode,
        }),
    )
    .await?;

    let client = BbaHttpClient::from_opts(opts);
    let resp: DirectorySearchResponseDto = client.get_json(&path, None).await?;
    let facts_only = mode == Some("facts_only");
    if facts_only {
        verify_facts_only_directory_entries(&resp.items)?;
    }

    if opts.json_output {
        let mut framed = Vec::with_capacity(resp.items.len());
        for entry in resp.items {
            framed.push(frame_directory_entry(entry, opts.unsafe_raw)?);
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&DirectorySearchResponseDto { items: framed })
                .unwrap_or_default()
        );
    } else {
        let mut out = crate::text_fence::TextOutputBuilder::new();
        if resp.items.is_empty() {
            out.push_label("No matching directory entries.");
        } else {
            for entry in &resp.items {
                push_directory_entry_plain(&mut out, entry, facts_only, opts.unsafe_raw)?;
            }
        }
        out.print_always_wrapped("directory:search", opts.unsafe_raw)?;
    }
    Ok(())
}
