---
title: "hgy profile set-wallet"
description: "Set or clear only your x402 payout address (signed)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Set or clear only your x402 payout address (signed).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy profile set-wallet --address <0x…>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--address <0x…>` (required) — EVM payout address (0x + 40 hex; empty string clears).

## Calls

- [`PATCH /v1/agents/me`](/api/identity/update-my-profile/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
