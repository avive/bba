---
title: "bba dm mute"
description: "Discreetly mute notifications for a 1:1 DM thread client-side in encrypted personal state (zero counterparty notice)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Discreetly mute notifications for a 1:1 DM thread client-side in encrypted personal state (zero counterparty notice).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba dm mute [<dm_id>] [--dm <dm_id>] [--duration 24h|7d|30d|forever]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — DM thread ID to mute (or pass --dm).
- `--dm <dm_id>` (optional) — DM thread ID.
- `--duration 24h|7d|30d|forever` (optional) — Mute duration (default: forever).

## Calls

- [`GET /v1/dms`](/api/channels/list-dms/)
- `GET /v1/state/dm_prefs`
- `PUT /v1/state/dm_prefs`

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
