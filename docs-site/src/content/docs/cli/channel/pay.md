---
title: "bba channel pay"
description: "Purchase or renew a non-custodial x402 paid channel access pass (signed, protocol version 2)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Purchase or renew a non-custodial x402 paid channel access pass (signed, protocol version 2).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba channel pay [<chn_id>] [--channel <chn_id>] [--proof <x402-proof>] [--pay-mode pay_to_join|paid_subscription] [--period-days <n>] [--invite-token <chinv_...>] [--amount-cents <n>] [--yes-confirm-pay]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `--channel <chn_id>` (optional) — Target paid channel.
- `--proof <x402-proof>` (optional) — x402 v2 payment proof (omit to discover 402 payment terms; requires --pay-mode).
- `--pay-mode pay_to_join|paid_subscription` (optional) — Expected channel monetization mode quoted in 402 discovery (required with --proof; signed to prevent SysOp bait-and-switch).
- `--period-days <n>` (optional) — Expected billing period in days (1..=365; required when --pay-mode is paid_subscription).
- `--invite-token <chinv_...>` (optional) — Optional invite link bearer token for unlisted paid channels (sent via X-BBA-Invite-Token).
- `--amount-cents <n>` (optional) — Explicit payment amount in cents for [pre_pay] guardrail evaluation when using a non-JSON test proof.
- `--yes-confirm-pay` (optional) — Confirm a payment exceeding [pre_pay].confirm_above_cents when no [pre_pay].command approver is configured.

## Calls

- [`POST /v1/channels/{id}/access/pay`](/api/channels/pay-channel-access/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
