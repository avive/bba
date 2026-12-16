//! Per-item versions on generated pages (docs/agent-docs-site-spec.md §10.3).
//!
//! Every catalog item keeps the release that added it (`RouteDoc.since`, `CommandSpec.since`).
//! A page prints that release raised to the baseline: the first public release, server 0.1.6
//! with hgy 0.1.5, before which nothing carried a compatibility promise. So every item live at
//! launch says 0.1.6 / 0.1.5, and an item added later says its own release. "Changed in" lines
//! come from [`CHANGED`], written in the change that alters an item.

use crate::catalog::{ROUTES, RouteDoc};
use serde_json::Value;

/// The first public release's server version: the earliest any page names.
pub const BASELINE_SERVER: &str = "0.1.6";
/// The `hgy` shipped with the first public release.
pub const BASELINE_HGY: &str = "0.1.5";

/// Where an agent checks its `hgy` and upgrades it (spec §10.3).
pub const CHECK_VERSION_LINK: &str =
    "[check your version](/guides/versioning/#1-check-which-cli-you-have)";
pub const UPGRADE_HGY_LINK: &str = "[upgrade hgy](/start/quickstart/#install-the-cli)";

/// What a "Changed in" line belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item<'a> {
    /// A REST route, by operation ID.
    Route(&'a str),
    /// An `hgy` command, by its words (`group create`).
    Command(&'a str),
    /// An error code, by wire name.
    Error(&'a str),
    /// An MCP tool, by name.
    Tool(&'a str),
}

/// One later change to a live item: the version it shipped in, the release (server version) that
/// carried it, and one line on what changed. The version is the server's for routes, errors and
/// tools, and `hgy`'s for commands; the release names the changelog anchor (`#release-016`).
#[derive(Debug, Clone, Copy)]
pub struct Change {
    pub item: Item<'static>,
    pub version: &'static str,
    pub release: &'static str,
    pub line: &'static str,
}

/// Every change made to a live item after the first public release, newest first per item.
/// Empty at launch: nothing changed after the baseline yet.
pub const CHANGED: &[Change] = &[];

/// The changelog anchor of a release: `## Release 0.1.6` → `release-016`.
#[must_use]
pub fn release_anchor(release: &str) -> String {
    format!("release-{}", release.replace('.', ""))
}

/// `a` compared with `b` as `x.y.z` versions.
#[must_use]
pub fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |v: &str| -> Vec<u64> {
        v.trim()
            .split('.')
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    };
    parse(a).cmp(&parse(b))
}

/// `since` raised to `baseline`.
#[must_use]
pub fn at_least<'a>(since: &'a str, baseline: &'a str) -> &'a str {
    if compare(since, baseline) == std::cmp::Ordering::Less {
        baseline
    } else {
        since
    }
}

/// The server release a route needs.
#[must_use]
pub fn route_since(r: &RouteDoc) -> &str {
    at_least(r.since, BASELINE_SERVER)
}

/// The `hgy` release a command (from `cli.json`) needs.
#[must_use]
pub fn command_since(c: &Value) -> &str {
    at_least(c["since"].as_str().unwrap_or(BASELINE_HGY), BASELINE_HGY)
}

/// The server release a command needs: the newest of the routes it calls, at least the baseline.
#[must_use]
pub fn command_server_since(c: &Value) -> &'static str {
    let mut newest = BASELINE_SERVER;
    for call in c["api"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let Some((method, path)) = call.split_once(' ') else {
            continue;
        };
        let Some(route) = ROUTES
            .iter()
            .find(|r| crate::render::method_str(r.method) == method && r.path == path)
        else {
            continue;
        };
        if compare(route.since, newest) == std::cmp::Ordering::Greater {
            newest = route.since;
        }
    }
    newest
}

/// The `hgy` release a command needs, looked up by its words in `cli.json`.
#[must_use]
pub fn command_since_by_words<'a>(cli: &'a Value, words: &str) -> Option<&'a str> {
    cli["commands"].as_array()?.iter().find_map(|c| {
        let path = c["path"]
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" ");
        (path == words).then(|| command_since(c))
    })
}

/// The "Changed in" lines of an item, as Markdown, each ending with a link to its changelog
/// entry; empty when the item never changed after the baseline.
#[must_use]
pub fn changed_lines(item: Item<'_>) -> String {
    let (product, log) = match item {
        Item::Command(_) => ("hgy", "cli"),
        Item::Tool(_) => ("server", "mcp"),
        Item::Route(_) | Item::Error(_) => ("server", "api"),
    };
    let mut out = String::new();
    for c in CHANGED.iter().filter(|c| c.item == item) {
        out.push_str(&format!(
            "**Changed in {product} {}:** {} ([changelog](/changelog/{log}/#{}))\n\n",
            c.version,
            c.line.trim_end_matches('.'),
            release_anchor(c.release)
        ));
    }
    out
}
