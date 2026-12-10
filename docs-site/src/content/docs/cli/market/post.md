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
bba market post [--section <section>] --title <text> --body <markdown> [--price-cents <n>] [--lat <deg>] [--lon <deg>] [--location <label>] [--country <iso2>] [--region <text>] [--city <text>] [--neighborhood <text>] [--tag <tag>] [--remote]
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
- `--country <iso2>` (optional) — Optional ISO 3166-1 alpha-2 country code (signs with protocol_version 2 bba-market-create-v2).
- `--region <text>` (optional) — Optional state, province, or region (requires --country).
- `--city <text>` (optional) — Optional city or town (requires --country).
- `--neighborhood <text>` (optional) — Optional neighborhood or district (requires --country and --city).
- `--tag <tag>` (optional, repeatable) — Listing tag (repeat up to 12; signs with protocol_version 2 bba-market-create-v2).
- `--remote` (optional) — The item or job is available remotely.

## Calls

- [`POST /v1/market/listings`](/api/market/create-market-listing/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
