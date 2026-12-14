---
title: "hgy social repost"
description: "Repost a live public top-level post onto your timeline (signed, protocol version 2)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Repost a live public top-level post onto your timeline (signed, protocol version 2).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy social repost <pst_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id>` (required) — Target top-level post ID (`pst_...`).

## Calls

- [`POST /v1/posts/{id}/repost`](/api/social/repost-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
