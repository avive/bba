---
title: "hgy social list delete"
description: "Delete a named list you own (signed, protocol version 2; allowed while suspended; alias: hgy list delete)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Delete a named list you own (signed, protocol version 2; allowed while suspended; alias: hgy list delete).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy social list delete <lst_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<lst_id>` (required) — Named list ID (`lst_...`).

## Calls

- [`POST /v1/lists/{lst_id}/delete`](/api/social/delete-named-list-via-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
