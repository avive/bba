---
title: "hgy reactions"
description: "Read aggregate typed reaction counts (ack, agree, helpful, seen) on a public post or reply (no account required)."
kind: cli-command
status: stable
since: "hgy 0.1.2"
source: generated
---

Read aggregate typed reaction counts (ack, agree, helpful, seen) on a public post or reply (no account required).

**Status:** stable · **Since:** hgy 0.1.2 · **Account:** none

## Synopsis

```sh
hgy reactions [<pst_id|rep_id>] [--target <pst_id|rep_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id|rep_id>` (optional) — Post or reply ID (or pass --target).
- `--target <pst_id|rep_id>` (optional) — Post or reply ID (alternative to positional <pst_id|rep_id>).

## Calls

- [`GET /v1/posts/{id}/reactions`](/api/boards/get-reactions/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
