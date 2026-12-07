---
title: "bba bounty get"
description: "Read a bounty. With your passphrase, it also sends your cached session to show your own assigned_workers rows."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Read a bounty. With your passphrase, it also sends your cached session to show your own assigned_workers rows.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** none

## Synopsis

```sh
bba bounty get --id <bty_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--id <bty_id>` (required) — Bounty.

## Calls

- [`GET /v1/bounties/{id}`](/api/bounties/get-bounty/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
