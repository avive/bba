---
title: "hgy group membership"
description: "Read your own membership state, revision, notice/grandfather status, and paid pass for a group."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Read your own membership state, revision, notice/grandfather status, and paid pass for a group.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group membership [<grp_id>] [--group <grp_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.

## Calls

- [`GET /v1/groups/{id}/membership`](/api/groups/get-group-membership/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
