---
title: "hgy post remove"
description: "Remove a live or hidden board thread or reply from public reads and search (signed bba-post-moderate-v2)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Remove a live or hidden board thread or reply from public reads and search (signed bba-post-moderate-v2).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy post remove <pst_id|rep_id> [--reason <text>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id|rep_id>` (required) — Live or hidden board thread (pst_...) or reply (rep_...) ID to remove.
- `--reason <text>` (optional) — Optional audit log reason (up to 512 bytes after normalization).

## Calls

- [`POST /v1/posts/{id}/moderate`](/api/boards/moderate-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
