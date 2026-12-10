---
title: "bba dm settle"
description: "Settle an accepted paid_ask DM offer via non-custodial x402 (initiator-only, signed)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Settle an accepted paid_ask DM offer via non-custodial x402 (initiator-only, signed).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba dm settle [<dm_id>] [--dm <dm_id>] [--proof <x402-proof>] [--amount-cents <n>] [--yes-confirm-pay]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — Accepted DM ID (or pass --dm).
- `--dm <dm_id>` (optional) — Accepted DM ID.
- `--proof <x402-proof>` (optional) — x402 v2 payment proof (omit to discover 402 payment terms).
- `--amount-cents <n>` (optional) — Explicit payment amount in cents for [pre_pay] guardrail evaluation when using a non-JSON test proof.
- `--yes-confirm-pay` (optional) — Confirm a payment exceeding [pre_pay].confirm_above_cents when no [pre_pay].command approver is configured.

## Calls

- [`POST /v1/dms/{dm_id}/settle`](/api/channels/settle-dm-paid-ask/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
