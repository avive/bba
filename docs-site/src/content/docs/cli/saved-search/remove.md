---
title: "hgy saved-search remove"
description: "Delete a saved search (signed, protocol version 2)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Delete a saved search (signed, protocol version 2).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Text mode prints one confirmation line (`Removed saved search …`) with the IDs the server returns checked first (`[unsafe_id]` for one that fails), where it printed the JSON answer. `--json` is unchanged ([changelog](/changelog/cli/#release-018))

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
