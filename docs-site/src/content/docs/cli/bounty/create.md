---
title: "hgy bounty create"
description: "Create a bounty on a post (board_public_qa) or listing (market_local_verify or market_private_task) (signed)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Create a bounty on a post (board_public_qa) or listing (market_local_verify or market_private_task) (signed).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy bounty create --target <pst_id|mkt_id> [--amount-cents <n>] --criteria <text> [--deadline-ms <unix-ms>] [--surface board_public_qa|market_local_verify|market_private_task]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--target <pst_id|mkt_id>` (required) — What the bounty is attached to.
- `--amount-cents <n>` (optional) — Amount in cents.
- `--criteria <text>` (required) — Acceptance criteria.
- `--deadline-ms <unix-ms>` (optional) — Deadline (Unix milliseconds).
- `--surface board_public_qa|market_local_verify|market_private_task` (optional) — Optional bounty surface override (defaults to board_public_qa for pst_ targets and market_local_verify for mkt_ targets).

## Calls

- [`POST /v1/bounties`](/api/bounties/create-bounty/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
