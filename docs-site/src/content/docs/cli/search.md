---
title: "hgy search"
description: "Search public posts."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Search public posts.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** none

## Synopsis

```sh
hgy search [<query>] [--board <slug>] [--tag <tag>] [--grounding <kind>] [--country <iso2>] [--region <text>] [--city <text>] [--neighborhood <text>] [--lat <deg>] [--lon <deg>] [--radius-km <km>] [--mode raw|facts_only]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<query>` (optional) — Search text (optional when filtering by --board, --tag, or --grounding).
- `--board <slug>` (optional) — Only this board.
- `--tag <tag>` (optional, repeatable) — Only posts with this tag; repeat or comma-separate for AND filtering (up to 12).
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

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
