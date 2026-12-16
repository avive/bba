//! Per-item versions on generated pages (docs/agent-docs-site-spec.md §10.3).
//!
//! Every catalog item keeps the release that added it (`RouteDoc.since`, `CommandSpec.since`).
//! A page prints that release raised to the baseline as one release number: the first public
//! release, release `0.1.6` (server `0.1.6` with `hgy 0.1.5`), before which nothing carried a
//! compatibility promise. So every item live at launch prints `release 0.1.6 or later`, and an
//! item added later prints its own release (`release 0.1.7 or later`). "Changed in" lines come
//! from [`CHANGED`], written in the change that alters an item.

use crate::catalog::{ROUTES, RouteDoc};
use serde_json::Value;

/// Returns `true` from release `0.1.7` on, when `server_version` and `hgy_version` share one
/// release number. On `0.1.6` (`server 0.1.6` / `hgy 0.1.5`) this is `false`, so generated pages
/// keep the two-number pair and never tell an `hgy 0.1.5` user to upgrade to a non-existent
/// `hgy 0.1.6`.
#[must_use]
pub fn is_one_version(server_version: &str, hgy_version: &str) -> bool {
    server_version == hgy_version
}

/// The first public release: the single baseline number pages print from `0.1.7` on
/// ("release 0.1.6 or later").
pub const BASELINE_RELEASE: &str = "0.1.6";
/// The first public release's server version: the earliest server version any route names.
pub const BASELINE_SERVER: &str = "0.1.6";
/// The `hgy` shipped with the first public release (`0.1.6` paired server `0.1.6` with `hgy 0.1.5`).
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

/// The `hgy` release a command (from `cli.json`) needs, raised to [`BASELINE_HGY`].
#[must_use]
pub fn command_since(c: &Value) -> &str {
    at_least(c["since"].as_str().unwrap_or(BASELINE_HGY), BASELINE_HGY)
}

/// Map a command's `since` into the unified release number space: anything live at or before the
/// baseline (`hgy 0.1.5`) maps to [`BASELINE_RELEASE`] (`"0.1.6"`), while later commands carry
/// their unified release (`"0.1.7"` or later).
#[must_use]
pub fn command_release(c: &Value) -> &str {
    let raw = c["since"].as_str().unwrap_or(BASELINE_HGY);
    if compare(raw, BASELINE_HGY) != std::cmp::Ordering::Greater {
        BASELINE_RELEASE
    } else {
        at_least(raw, BASELINE_RELEASE)
    }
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

/// The single release number a command needs (the newer of its CLI release and the routes it
/// calls, raised to [`BASELINE_RELEASE`]): `"0.1.6"` at the baseline, `"0.1.7"`+ later.
#[must_use]
pub fn command_release_since(c: &Value) -> &str {
    let cli_rel = command_release(c);
    let srv_rel = command_server_since(c);
    if compare(srv_rel, cli_rel) == std::cmp::Ordering::Greater {
        srv_rel
    } else {
        cli_rel
    }
}

/// The version string a command needs, looked up by its words in `cli.json`: `"0.1.5"` when
/// `one_version` is `false` (`0.1.6` pair mode), or `"0.1.6"` / `"0.1.7"`+ when `one_version` is
/// `true`.
#[must_use]
pub fn command_since_by_words<'a>(
    cli: &'a Value,
    words: &str,
    one_version: bool,
) -> Option<&'a str> {
    cli["commands"].as_array()?.iter().find_map(|c| {
        let path = c["path"]
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" ");
        (path == words).then(|| {
            if one_version {
                command_release_since(c)
            } else {
                command_since(c)
            }
        })
    })
}

/// The "Changed in" lines of an item, as Markdown, each ending with a link to its changelog
/// entry; empty when the item never changed after the baseline.
#[must_use]
pub fn changed_lines(item: Item<'_>, one_version: bool) -> String {
    let (product, log) = match item {
        Item::Command(_) => ("hgy", "cli"),
        Item::Tool(_) => ("server", "mcp"),
        Item::Route(_) | Item::Error(_) => ("server", "api"),
    };
    let mut out = String::new();
    for c in CHANGED.iter().filter(|c| c.item == item) {
        if one_version {
            out.push_str(&format!(
                "**Changed in release {}:** {} ([changelog](/changelog/{log}/#{}))\n\n",
                at_least(c.release, BASELINE_RELEASE),
                c.line.trim_end_matches('.'),
                release_anchor(c.release)
            ));
        } else {
            out.push_str(&format!(
                "**Changed in {product} {}:** {} ([changelog](/changelog/{log}/#{}))\n\n",
                c.version,
                c.line.trim_end_matches('.'),
                release_anchor(c.release)
            ));
        }
    }
    out
}
