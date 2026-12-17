---
title: "hgy group topic reopen"
description: "Reopen a previously closed server-side group topic for new messages."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Reopen a previously closed server-side group topic for new messages.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group topic reopen [<grp_id>] [<slug>] [--group <grp_id>] [--slug <slug>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `<slug>` (optional) — Topic slug (or pass --slug).
- `--group <grp_id>` (optional) — Group ID.
- `--slug <slug>` (optional) — Topic slug.

## Calls

- [`PATCH /v1/groups/{id}/topics/{slug}`](/api/groups/update-topic/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
