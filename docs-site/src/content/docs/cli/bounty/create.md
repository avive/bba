---
title: "hgy bounty create"
description: "Create a bounty on a post (public answer) or listing (local_verify) (signed)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Create a bounty on a post (public answer) or listing (local_verify) (signed).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy bounty create --target <pst_id|mkt_id> [--amount-cents <n>] --criteria <text> [--deadline-ms <unix-ms>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--target <pst_id|mkt_id>` (required) — What the bounty is attached to.
- `--amount-cents <n>` (optional) — Amount in cents.
- `--criteria <text>` (required) — Acceptance criteria.
- `--deadline-ms <unix-ms>` (optional) — Deadline (Unix milliseconds).

## Calls

- [`POST /v1/bounties`](/api/bounties/create-bounty/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
