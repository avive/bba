---
title: "hgy post hide"
description: "Hide a live board thread from lists and search, or collapse a live reply while keeping it readable (signed bba-post-moderate-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Hide a live board thread from lists and search, or collapse a live reply while keeping it readable (signed bba-post-moderate-v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy post hide <pst_id|rep_id> [--reason <text>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id|rep_id>` (required) — Live board thread (pst_...) or live reply (rep_...) ID to hide.
- `--reason <text>` (optional) — Optional audit log reason (up to 512 bytes after normalization).

## Calls

- [`POST /v1/posts/{id}/moderate`](/api/boards/moderate-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
