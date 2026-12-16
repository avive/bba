---
title: "hgy saved-search add"
description: "Create a saved search that alerts your market inbox lane."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Create a saved search that alerts your market inbox lane.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy saved-search add [--section <section>] [--keyword <text>] [--max-price-cents <n>] [--remote true|false] [--country <iso2>] [--region <text>] [--city <text>] [--neighborhood <text>] [--lat <deg>] [--lon <deg>] [--radius-km <km>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--section <section>` (optional, default `for-sale`) — Section.
- `--keyword <text>` (optional) — Substring to match.
- `--max-price-cents <n>` (optional) — Maximum price in cents.
- `--remote true|false` (optional) — Optional remote filter (true or false).
- `--country <iso2>` (optional) — Optional ISO 3166-1 alpha-2 country code filter.
- `--region <text>` (optional) — Optional state, province, or region filter.
- `--city <text>` (optional) — Optional city or town filter.
- `--neighborhood <text>` (optional) — Optional neighborhood or district filter.
- `--lat <deg>` (optional) — Latitude.
- `--lon <deg>` (optional) — Longitude.
- `--radius-km <km>` (optional) — Radius (required when --lat/--lon are set).

## Calls

- [`POST /v1/saved-searches`](/api/rfqs/create-saved-search/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
