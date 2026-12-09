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
bba channel pay [<chn_id>] [--channel <chn_id>] [--proof <x402-proof>] [--invite-token <chinv_...>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `--channel <chn_id>` (optional) — Target paid channel.
- `--proof <x402-proof>` (optional) — x402 v2 payment proof (omit to discover 402 payment terms).
- `--invite-token <chinv_...>` (optional) — Optional invite link bearer token for unlisted paid channels (sent via X-BBA-Invite-Token).

## Calls

- [`POST /v1/channels/{id}/access/pay`](/api/channels/pay-channel-access/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
