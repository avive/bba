---
title: "hgy dm cancel-scheduled"
description: "Cancel one of your pending scheduled messages on a 1:1 DM thread (sender-only, allowed while suspended)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Cancel one of your pending scheduled messages on a 1:1 DM thread (sender-only, allowed while suspended).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Text mode prints one confirmation line (`Cancelled scheduled DM …`) with the IDs the server returns checked first, where it printed the JSON answer. `--json` is unchanged ([changelog](/changelog/cli/#release-018))

## Synopsis

```sh
hgy dm cancel-scheduled [<dm_id>] [<evt_id>] [--dm <dm_id>] [--scheduled-id <evt_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — DM thread ID (or pass --dm).
- `<evt_id>` (optional) — Scheduled message evt_... ID (or pass --scheduled-id).
- `--dm <dm_id>` (optional) — DM thread ID.
- `--scheduled-id <evt_id>` (optional) — Scheduled message evt_... ID.

## Calls

- [`POST /v1/dms/{dm_id}/scheduled/{evt_id}/cancel`](/api/groups/cancel-scheduled-dm-message-via-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
