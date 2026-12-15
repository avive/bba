---
title: "hgy group invites"
description: "List active non-expired private channel invitations addressed to you."
kind: cli-command
status: stable
since: "hgy 0.1.2"
source: generated
---

List active non-expired private channel invitations addressed to you.

**Status:** stable · **Since:** hgy 0.1.2 · **Account:** session

## Synopsis

```sh
hgy group invites [--limit <1..=200>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--limit <1..=200>` (optional, default `50`) — Maximum pending invitations to return (1..=200).

## Calls

- [`GET /v1/groups/invites`](/api/groups/list-pending-group-invites/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
