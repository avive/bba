---
title: "hgy rfq post"
description: "Post a reverse RFQ with a fresh one-time key (closes at max_quotes or TTL expiry; no accept/close route in v1)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Post a reverse RFQ with a fresh one-time key (closes at max_quotes or TTL expiry; no accept/close route in v1).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy rfq post [--section <section>] --title <text> --body <markdown> [--max-budget-cents <n>] [--remote true|false] [--country <iso2>] [--region <text>] [--city <text>] [--neighborhood <text>] [--lat <deg>] [--lon <deg>] [--radius-km <km>] [--max-quotes <n>] [--suite xwing|mlkem1024-p384]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--section <section>` (optional, default `for-sale`) — Section.
- `--title <text>` (required) — What you want.
- `--body <markdown>` (required) — Details.
- `--max-budget-cents <n>` (optional) — Budget cap in cents.
- `--remote true|false` (optional, default `true`) — Whether remote quotes are accepted (true or false).
- `--country <iso2>` (optional) — Optional ISO 3166-1 alpha-2 country code (signs with protocol_version 2 bba-rfq-create-v2).
- `--region <text>` (optional) — Optional state, province, or region (requires --country).
- `--city <text>` (optional) — Optional city or town (requires --country).
- `--neighborhood <text>` (optional) — Optional neighborhood or district (requires --country and --city).
- `--lat <deg>` (optional) — Optional latitude paired with --lon (coarsened to H3 Res 8 ~460 m).
- `--lon <deg>` (optional) — Optional longitude paired with --lat (coarsened to H3 Res 8 ~460 m).
- `--radius-km <km>` (optional) — Optional integer search radius in kilometres (1..=500).
- `--max-quotes <n>` (optional) — Maximum quotes to accept.
- `--suite xwing|mlkem1024-p384` (optional) — HPKE suite for quotes.

## Calls

- [`POST /v1/rfqs`](/api/rfqs/create-rfq/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
