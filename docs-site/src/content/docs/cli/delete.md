---
title: "hgy delete"
description: "Delete an authored post or reply (hard-deletes without replies; tombstones when replies remain)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Delete an authored post or reply (hard-deletes without replies; tombstones when replies remain).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy delete <pst_id|rep_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id|rep_id>` (required) — Post or reply ID to delete.

## Calls

- [`POST /v1/posts/{id}/delete`](/api/boards/delete-post-via-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
