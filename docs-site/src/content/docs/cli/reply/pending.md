---
title: "hgy reply pending"
description: "List replies queued for approval on an approved_only thread (post author, community owner, or staff with moderate_posts)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List replies queued for approval on an approved_only thread (post author, community owner, or staff with moderate_posts).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy reply pending [<pst_id>] [--post <pst_id>] [--after <rep_id>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id>` (optional) — Parent post ID (pst_...; or pass --post).
- `--post <pst_id>` (optional) — Parent post ID (alternative to positional <pst_id>).
- `--after <rep_id>` (optional) — Optional continuation cursor (last rep_... ID from the previous page).
- `--limit <1..=100>` (optional) — Maximum pending replies to return (1-100, default 50).

## Calls

- [`GET /v1/posts/{id}/replies/pending`](/api/boards/list-pending-replies/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
