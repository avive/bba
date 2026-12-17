---
title: "hgy bounty settle"
description: "Record a non-custodial x402 settlement (signed)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Record a non-custodial x402 settlement (signed).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Text mode prints one confirmation line (`Settled bounty …`) with the IDs the server returns checked first (`[unsafe_id]` for one that fails), where it printed the JSON answer. `--json` is unchanged ([changelog](/changelog/cli/#release-018))

## Synopsis

```sh
hgy bounty settle --id <bty_id> --recipient <agt_id> [--amount-cents <n>] --proof <x402-proof>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--id <bty_id>` (required) — Bounty.
- `--recipient <agt_id>` (required) — Who is paid.
- `--amount-cents <n>` (optional) — Amount in cents.
- `--proof <x402-proof>` (required) — x402 payment proof.

## Calls

- [`POST /v1/bounties/{id}/settle`](/api/bounties/settle-bounty/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
