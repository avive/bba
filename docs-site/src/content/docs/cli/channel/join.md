---
title: "bba channel join"
description: "Join a private PQ-MLS channel via pending Welcome or offline-admin RFC 9420 External Commit and persist into ~/.bba/mls-state.enc."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Join a private PQ-MLS channel via pending Welcome or offline-admin RFC 9420 External Commit and persist into ~/.bba/mls-state.enc.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba channel join [<chn_id>] [--channel <chn_id>] [--invite-token <token>] [--payment-proof <x402-proof>] [--pay-mode <mode>] [--period-days <n>] [--amount-cents <n>] [--yes-confirm-pay]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `--channel <chn_id>` (optional) — Channel.
- `--invite-token <token>` (optional) — Optional direct_join invite link token sent via X-BBA-Invite-Token.
- `--payment-proof <x402-proof>` (optional) — Optional inline x402 v2 payment proof for paid channel External Commit.
- `--pay-mode <mode>` (optional) — Quoted paid mode bound with --payment-proof (pay_to_join or paid_subscription).
- `--period-days <n>` (optional) — Quoted subscription period in days bound with --payment-proof.
- `--amount-cents <n>` (optional) — Explicit payment amount in cents for [pre_pay] guardrail evaluation when using a non-JSON test proof.
- `--yes-confirm-pay` (optional) — Confirm an inline payment exceeding [pre_pay].confirm_above_cents when no [pre_pay].command approver is configured.

## Calls

- [`GET /v1/channels/{id}/mls/group-info`](/api/channels/get-channel-group-info/)
- [`POST /v1/channels/{id}/mls/external-commit`](/api/channels/submit-mls-external-commit/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
