---
title: "hgy group topic reopen"
description: "Reopen a previously closed server-side private-room topic for new messages."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Reopen a previously closed server-side private-room topic for new messages.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy group topic reopen [<grp_id>] [<slug>] [--group <grp_id>] [--slug <slug>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Channel ID (or pass --channel).
- `<slug>` (optional) — Topic slug (or pass --slug).
- `--group <grp_id>` (optional) — Channel.
- `--slug <slug>` (optional) — Topic slug.

## Calls

- [`PATCH /v1/groups/{id}/topics/{slug}`](/api/groups/update-topic/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
