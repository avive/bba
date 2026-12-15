---
title: "hgy group expired-subscribers"
description: "List lapsed paid_subscription subscribers awaiting an MLS Remove key-cut commit (admins only)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

List lapsed paid_subscription subscribers awaiting an MLS Remove key-cut commit (admins only).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy group expired-subscribers [<grp_id>] [--group <grp_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Channel ID (or pass --channel).
- `--group <grp_id>` (optional) — Target paid_subscription channel.

## Calls

- [`GET /v1/groups/{id}/subscriptions/expired`](/api/groups/list-expired-group-subscribers/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
