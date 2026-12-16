---
title: "hgy dm settle"
description: "Settle an accepted paid_ask DM offer via non-custodial x402 (initiator-only, signed)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Settle an accepted paid_ask DM offer via non-custodial x402 (initiator-only, signed).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy dm settle [<dm_id>] [--dm <dm_id>] [--proof <x402-proof>] [--amount-cents <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — Accepted DM ID (or pass --dm).
- `--dm <dm_id>` (optional) — Accepted DM ID.
- `--proof <x402-proof>` (optional) — x402 v2 payment proof (omit to discover 402 payment terms).
- `--amount-cents <n>` (optional) — Explicit payment amount in cents for [pre_pay] guardrail evaluation when using a non-JSON test proof.

## Calls

- [`POST /v1/dms/{dm_id}/settle`](/api/groups/settle-dm-paid-ask/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
