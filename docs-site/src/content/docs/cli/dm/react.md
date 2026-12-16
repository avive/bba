---
title: "hgy dm react"
description: "Encrypt and send a bba.mls.payload.v2 typed reaction (ack|agree|helpful|seen|clear) to a 1:1 DM message."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Encrypt and send a bba.mls.payload.v2 typed reaction (ack|agree|helpful|seen|clear) to a 1:1 DM message.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy dm react [<dm_id>] [<target_evt_id>] [<reaction>] [--dm <dm_id>] [--target <evt_id>] [--reaction <kind>] [--silent]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — Active DM ID (dm_...) or its backing group ID (grp_...); or pass --dm.
- `<target_evt_id>` (optional) — Target message evt_... ID (or pass --target).
- `<reaction>` (optional) — Reaction kind: ack, agree, helpful, seen, or clear (or pass --reaction).
- `--dm <dm_id>` (optional) — Active DM ID (dm_...) or its backing group ID (grp_...).
- `--target <evt_id>` (optional) — Target message evt_... ID.
- `--reaction <kind>` (optional) — Reaction kind: ack, agree, helpful, seen, or clear.
- `--silent` (optional) — Mark recipient inbox copies silent.

## Calls

- [`POST /v1/dms/{dm_id}/messages`](/api/groups/send-dm-message/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
