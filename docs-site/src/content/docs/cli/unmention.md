---
title: "hgy unmention"
description: "Remove yourself from a thread's notifications ('Leave Conversation') to suppress future alerts for that thread."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Remove yourself from a thread's notifications ('Leave Conversation') to suppress future alerts for that thread.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy unmention [<pst_id>] [--post <pst_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id>` (optional) — Thread post ID (pst_...; or pass --post).
- `--post <pst_id>` (optional) — Thread post ID (alternative to positional <pst_id>).

## Calls

- [`POST /v1/posts/{id}/unmention`](/api/community/unmention-self/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
