---
title: "hgy group join"
description: "Join a private PQ-MLS channel via pending Welcome or offline-admin RFC 9420 External Commit and persist into ~/.hgy/mls-state.enc."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Join a private PQ-MLS channel via pending Welcome or offline-admin RFC 9420 External Commit and persist into ~/.hgy/mls-state.enc.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy group join [<grp_id>] [--group <grp_id>] [--invite-token <token>] [--payment-proof <x402-proof>] [--pay-mode <mode>] [--period-days <n>] [--amount-cents <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Channel.
- `--invite-token <token>` (optional) — Optional direct_join invite link token sent via X-BBA-Invite-Token.
- `--payment-proof <x402-proof>` (optional) — Optional x402 v2 payment proof for paid channels (settles via /access/pay before joining).
- `--pay-mode <mode>` (optional) — Quoted paid mode bound with --payment-proof (pay_to_join or paid_subscription).
- `--period-days <n>` (optional) — Quoted subscription period in days bound with --payment-proof.
- `--amount-cents <n>` (optional) — Explicit payment amount in cents for [pre_pay] guardrail evaluation when using a non-JSON test proof.

## Calls

- [`POST /v1/groups/{id}/access/pay`](/api/groups/pay-group-access/)
- [`POST /v1/payments/direct/receipt-lookup`](/api/groups/lookup-direct-pay-receipt/)
- [`GET /v1/groups/{id}/mls/group-info`](/api/groups/get-group-info/)
- [`POST /v1/groups/{id}/mls/external-commit`](/api/groups/submit-mls-external-commit/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
