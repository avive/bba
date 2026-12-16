---
title: "hgy saved-search remove"
description: "Delete a saved search (signed, protocol version 2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Delete a saved search (signed, protocol version 2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy saved-search remove --id <svd_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--id <svd_id>` (required) — Saved search.

## Calls

- [`POST /v1/saved-searches/{id}/delete`](/api/rfqs/delete-saved-search-via-post/)
- [`DELETE /v1/saved-searches/{id}`](/api/rfqs/delete-saved-search/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
