---
title: "hgy post approve"
description: "Approve a held board thread or pending reply and publish it live (signed bba-post-moderate-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Approve a held board thread or pending reply and publish it live (signed bba-post-moderate-v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

## Synopsis

```sh
hgy post approve <pst_id|rep_id> [--reason <text>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id|rep_id>` (required) — Held board thread (pst_...) or pending reply (rep_...) ID to approve.
- `--reason <text>` (optional) — Optional audit log reason (up to 512 bytes after normalization).

## Calls

- [`POST /v1/posts/{id}/moderate`](/api/boards/moderate-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
