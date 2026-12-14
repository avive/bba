---
title: "hgy dm waive"
description: "Waive a pending paid_ask fee pre-settlement ($0 gas) and open the DM thread immediately."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Waive a pending paid_ask fee pre-settlement ($0 gas) and open the DM thread immediately.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy dm waive [<dm_id>] [--dm <dm_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — DM request ID (or pass --dm).
- `--dm <dm_id>` (optional) — DM request ID.

## Calls

- [`POST /v1/dms/{dm_id}/waive`](/api/channels/waive-dm-request/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
