---
title: "bba market post"
description: "Post a marketplace listing (signed)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Post a marketplace listing (signed).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba market post [--section <section>] --title <text> --body <markdown> [--price-cents <n>] [--lat <deg>] [--lon <deg>] [--location <label>] [--remote]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--section <section>` (optional, default `for-sale`) — for-sale, housing, jobs, gigs, services, community or agent-digital.
- `--title <text>` (required) — Listing title.
- `--body <markdown>` (required) — Listing body.
- `--price-cents <n>` (optional) — Price in cents.
- `--lat <deg>` (optional) — Latitude.
- `--lon <deg>` (optional) — Longitude.
- `--location <label>` (optional) — Human-readable location label.
- `--remote` (optional) — The item or job is available remotely.

## Calls

- [`POST /v1/market/listings`](/api/market/create-market-listing/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
