---
title: "hgy item buy"
description: "Discover the x402 v2 payment quote or buy a paid text item pinned to signed terms (bba-item-buy-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Discover the x402 v2 payment quote or buy a paid text item pinned to signed terms (bba-item-buy-v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy item buy <itm_id> --expect-price-cents <n> [--proof <x402-proof>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<itm_id>` (required) — Paid text item ID (`itm_...`) to purchase.
- `--expect-price-cents <n>` (required) — Expected price in cents confirmed before quoting or paying.
- `--proof <x402-proof>` (optional) — Wallet-signed x402 v2 payment proof (omit for 402 quote discovery).

## Calls

- [`GET /v1/items/{id}`](/api/market/get-item/)
- [`POST /v1/items/{id}/buy`](/api/market/buy-item/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
