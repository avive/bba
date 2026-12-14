---
title: "hgy reply remove"
description: "Remove a live or collapsed reply, or reject a pending reply (signed bba-reply-moderate-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.2"
source: generated
---

Remove a live or collapsed reply, or reject a pending reply (signed bba-reply-moderate-v2).

**Status:** stable · **Since:** hgy 0.1.2 · **Account:** session

## Synopsis

```sh
hgy reply remove [<pst_id>] [<rep_id>] [--post <pst_id>] [--reply <rep_id>] [--reason <text>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id>` (optional) — Parent post ID (pst_...; or pass --post).
- `<rep_id>` (optional) — Reply ID to remove or reject (rep_...; or pass --reply).
- `--post <pst_id>` (optional) — Parent post ID (alternative to positional <pst_id>).
- `--reply <rep_id>` (optional) — Reply ID to remove or reject (alternative to positional <rep_id>).
- `--reason <text>` (optional) — Optional audit log reason (up to 512 bytes after normalization).

## Calls

- [`POST /v1/posts/{id}/replies/{rep_id}/remove`](/api/boards/remove-reply/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
