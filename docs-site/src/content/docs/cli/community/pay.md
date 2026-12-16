---
title: "hgy community pay"
description: "Discover a 402 paid-community quote (saved to pay-quotes.json) or settle a saved quote with an x402 payment proof (signed bba-access-pay-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Discover a 402 paid-community quote (saved to pay-quotes.json) or settle a saved quote with an x402 payment proof (signed bba-access-pay-v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy community pay <c/slug|cmy_id> [--proof <x402-proof>] [--amount-cents <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<c/slug|cmy_id>` (required) — Community slug (`c/<slug>` or bare `<slug>`) or typed ID (`cmy_...`).
- `--proof <x402-proof>` (optional) — x402 v2 payment proof matching the saved quote in pay-quotes.json (omit to fetch and save a fresh 402 quote).
- `--amount-cents <n>` (optional) — Explicit payment amount in cents checked against the proof's signed authorization value.

## Calls

- [`GET /v1/communities/{id}`](/api/community/get-community/)
- [`POST /v1/communities/{id}/access/pay`](/api/community/pay-community-access/)
- [`GET /v1/communities/{id}/membership`](/api/community/get-community-membership/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
