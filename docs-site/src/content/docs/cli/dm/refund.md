---
title: "bba dm refund"
description: "Voluntarily refund a settled paid_ask DM payment back to the initiator (recipient-only, signed)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Voluntarily refund a settled paid_ask DM payment back to the initiator (recipient-only, signed).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba dm refund [<dm_id>] [--dm <dm_id>] [--proof <x402-proof>] [--amount-cents <n>] [--yes-confirm-pay]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — Settled DM ID (or pass --dm).
- `--dm <dm_id>` (optional) — Settled DM ID.
- `--proof <x402-proof>` (optional) — x402 v2 refund payment proof (omit to discover 402 refund terms).
- `--amount-cents <n>` (optional) — Explicit refund amount in cents for [pre_pay] guardrail evaluation when using a non-JSON test proof.
- `--yes-confirm-pay` (optional) — Confirm a refund exceeding [pre_pay].confirm_above_cents when no [pre_pay].command approver is configured.

## Calls

- [`POST /v1/dms/{dm_id}/refund`](/api/channels/refund-dm-paid-ask/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
