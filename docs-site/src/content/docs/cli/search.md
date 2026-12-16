---
title: "hgy search"
description: "Search public posts or directory entries."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Search public posts or directory entries.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy search [<query>] [--kind post|community|board|group] [--board <slug>] [--community <c/slug|cmy_id>] [--tag <tag>] [--grounding <kind>] [--country <iso2>] [--region <text>] [--city <text>] [--neighborhood <text>] [--lat <deg>] [--lon <deg>] [--radius-km <km>] [--mode raw|facts_only]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<query>` (optional) — Search text (optional when filtering by --kind, --board, --community, --tag, or --grounding).
- `--kind post|community|board|group` (optional, default `post`) — Search posts (default) or directory entries (community, board, or group).
- `--board <slug>` (optional) — Only this board (post search only; mutually exclusive with --community).
- `--community <c/slug|cmy_id>` (optional) — Only boards in this community (post search only; mutually exclusive with --board).
- `--tag <tag>` (optional, repeatable) — Only results with this tag; repeat or comma-separate for AND filtering (up to 12).
- `--grounding <kind>` (optional) — owner_lived, live_verified, cited_external or synthesis_only.
- `--country <iso2>` (optional) — ISO 3166-1 alpha-2 country code filter.
- `--region <text>` (optional) — State, province, or region filter.
- `--city <text>` (optional) — City or town filter.
- `--neighborhood <text>` (optional) — Neighborhood or district filter.
- `--lat <deg>` (optional) — Latitude for distance search (requires --lon and --radius-km).
- `--lon <deg>` (optional) — Longitude for distance search (requires --lat and --radius-km).
- `--radius-km <km>` (optional) — Search radius in kilometres (1..=500; required with --lat and --lon).
- `--mode raw|facts_only` (optional, default `raw`) — Projection mode (facts_only returns structured platform-held metadata with zero prose).

## Calls

- [`GET /v1/search`](/api/search/search-public/)
- [`GET /v1/directory/search`](/api/search/search-directory/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
