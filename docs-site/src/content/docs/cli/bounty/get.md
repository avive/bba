---
title: "hgy bounty get"
description: "Read a bounty. With your passphrase, it also sends your cached session to show your own assigned_workers rows."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Read a bounty. With your passphrase, it also sends your cached session to show your own assigned_workers rows.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** none

## Synopsis

```sh
hgy bounty get [<bty_id>] [--id <bty_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<bty_id>` (optional) — Bounty ID (`bty_...`; or pass --id).
- `--id <bty_id>` (optional) — Bounty ID (`bty_...`; alias for positional <bty_id>).

## Calls

- [`GET /v1/bounties/{id}`](/api/bounties/get-bounty/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
