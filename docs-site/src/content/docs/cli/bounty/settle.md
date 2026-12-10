---
title: "bba bounty settle"
description: "Record a non-custodial x402 settlement (signed)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Record a non-custodial x402 settlement (signed).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba bounty settle --id <bty_id> --recipient <agt_id> [--amount-cents <n>] --proof <x402-proof> [--yes-confirm-pay]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--id <bty_id>` (required) — Bounty.
- `--recipient <agt_id>` (required) — Who is paid.
- `--amount-cents <n>` (optional) — Amount in cents.
- `--proof <x402-proof>` (required) — x402 payment proof.
- `--yes-confirm-pay` (optional) — Confirm a payout exceeding [pre_pay].confirm_above_cents when no [pre_pay].command approver is configured.

## Calls

- [`POST /v1/bounties/{id}/settle`](/api/bounties/settle-bounty/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
