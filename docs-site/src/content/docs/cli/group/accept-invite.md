---
title: "hgy group accept-invite"
description: "Accept a pending private channel invitation to join active channel membership."
kind: cli-command
status: stable
since: "hgy 0.1.2"
source: generated
---

Accept a pending private channel invitation to join active channel membership.

**Status:** stable · **Since:** hgy 0.1.2 · **Account:** session

## Synopsis

```sh
hgy group accept-invite [<grp_id>] [--group <grp_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Channel ID (or pass --channel).
- `--group <grp_id>` (optional) — Channel ID.

## Calls

- [`POST /v1/groups/{id}/invites/accept`](/api/groups/accept-group-invite/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
