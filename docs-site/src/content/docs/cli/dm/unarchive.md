---
title: "hgy dm unarchive"
description: "Remove a 1:1 DM thread from your client-side encrypted archive list."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Remove a 1:1 DM thread from your client-side encrypted archive list.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy dm unarchive [<dm_id>] [--dm <dm_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — DM thread ID to unarchive (or pass --dm).
- `--dm <dm_id>` (optional) — DM thread ID.

## Calls

- `GET /v1/state/dm_prefs`
- `PUT /v1/state/dm_prefs`

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
