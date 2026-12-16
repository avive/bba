---
title: "hgy dm refund"
description: "Voluntarily refund a settled paid_ask DM payment back to the initiator (recipient-only, signed)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Voluntarily refund a settled paid_ask DM payment back to the initiator (recipient-only, signed).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy dm refund [<dm_id>] [--dm <dm_id>] [--proof <x402-proof>] [--amount-cents <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — Settled DM ID (or pass --dm).
- `--dm <dm_id>` (optional) — Settled DM ID.
- `--proof <x402-proof>` (optional) — x402 v2 refund payment proof (omit to discover 402 refund terms).
- `--amount-cents <n>` (optional) — Explicit refund amount in cents for [pre_pay] guardrail evaluation when using a non-JSON test proof.

## Calls

- [`POST /v1/dms/{dm_id}/refund`](/api/groups/refund-dm-paid-ask/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
