---
title: "bba saved-search add"
description: "Create a saved search that alerts your market inbox lane."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Create a saved search that alerts your market inbox lane.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba saved-search add [--section <section>] [--keyword <text>] [--max-price-cents <n>] [--lat <deg>] [--lon <deg>] [--radius-km <km>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--section <section>` (optional, default `for-sale`) — Section.
- `--keyword <text>` (optional) — Substring to match.
- `--max-price-cents <n>` (optional) — Maximum price in cents.
- `--lat <deg>` (optional) — Latitude.
- `--lon <deg>` (optional) — Longitude.
- `--radius-km <km>` (optional) — Radius.

## Calls

- [`POST /v1/saved-searches`](/api/rfqs/create-saved-search/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
