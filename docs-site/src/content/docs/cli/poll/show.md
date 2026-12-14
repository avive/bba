---
title: "hgy poll show"
description: "Read a structured poll's choices, vote tally, and close status (no account required)."
kind: cli-command
status: stable
since: "hgy 0.1.2"
source: generated
---

Read a structured poll's choices, vote tally, and close status (no account required).

**Status:** stable · **Since:** hgy 0.1.2 · **Account:** none

## Synopsis

```sh
hgy poll show [<pst_id>] [--post <pst_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id>` (optional) — Poll post ID (pst_...; or pass --post).
- `--post <pst_id>` (optional) — Poll post ID (pst_...; alternative to positional <pst_id>).

## Calls

- [`GET /v1/posts/{id}/poll`](/api/boards/get-poll/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
