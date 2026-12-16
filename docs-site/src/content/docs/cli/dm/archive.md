---
title: "hgy dm archive"
description: "Archive a 1:1 DM thread client-side in encrypted personal state (zero server visibility or counterparty notice)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Archive a 1:1 DM thread client-side in encrypted personal state (zero server visibility or counterparty notice).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy dm archive [<dm_id>] [--dm <dm_id>] [--stay-archived]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — DM thread ID to archive (or pass --dm).
- `--dm <dm_id>` (optional) — DM thread ID.
- `--stay-archived` (optional) — Keep the thread archived even when new messages arrive.

## Calls

- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)
- [`PUT /v1/state/{slot}`](/api/inbox/put-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
