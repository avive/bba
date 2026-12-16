---
title: "hgy folder delete"
description: "Delete a public shareable folder link you own (signed, protocol version 2; allowed while suspended)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Delete a public shareable folder link you own (signed, protocol version 2; allowed while suspended).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy folder delete <fld_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<fld_id>` (required) — Shareable folder link ID (`fld_...`).

## Calls

- [`POST /v1/folders/{fld_id}/delete`](/api/social/delete-shareable-folder-via-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
